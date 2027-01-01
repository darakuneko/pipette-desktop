// SPDX-License-Identifier: GPL-2.0-or-later
//! The lighting dialog (`AppModals.tsx`, `RGBConfigurator.tsx`): the QMK
//! backlight and underglow, or VialRGB, as the keyboard's definition names
//! them. Every change is written at once and shown on the keyboard; Save
//! stores what it shows, and Revert writes back what was last stored, or what
//! it showed when the dialog was opened.

mod color;
mod effects;
mod form;
mod picker;

use std::sync::Arc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, EventEmitter, Subscription, Window};
use pipette_session::{Keyboard, LightingChange, Snapshot};
use pipette_vial::Lighting;

use color::Hsv;
use picker::{PickerBounds, PickerMode};

use crate::components::{
    ConfirmAction, SelectOption, SelectOptions, SliderEvent, SliderState, new_slider_state,
};
use crate::state::app_state;
use crate::state::lighting_writer::{LightingEvent, LightingWriter};

/// The dialog asks to be closed.
pub(super) struct Closed;

/// The lighting the keyboard has, from its definition.
#[derive(Clone, Copy)]
struct Has {
    backlight: bool,
    rgblight: bool,
    vialrgb: bool,
}

fn has(keyboard: &Keyboard) -> Has {
    let definition = keyboard.data.definition.as_ref().and_then(|d| d.as_object());
    let kind = definition.and_then(|d| d.get("lighting")).and_then(|v| v.as_str()).unwrap_or_default();
    Has {
        backlight: matches!(kind, "qmk_backlight" | "qmk_backlight_rgblight"),
        rgblight: matches!(kind, "qmk_rgblight" | "qmk_backlight_rgblight"),
        vialrgb: kind == "vialrgb" && keyboard.lighting.vialrgb_version == Some(1),
    }
}

/// A slider of the dialog.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bar {
    Backlight,
    RgblightSpeed,
    RgblightBrightness,
    VialRgbSpeed,
    VialRgbBrightness,
}

impl Bar {
    fn value(self, lighting: &Lighting) -> u8 {
        match self {
            Self::Backlight => lighting.backlight_brightness,
            Self::RgblightSpeed => lighting.rgblight_effect_speed,
            Self::RgblightBrightness => lighting.rgblight_brightness,
            Self::VialRgbSpeed => lighting.vialrgb_speed,
            Self::VialRgbBrightness => lighting.vialrgb_val,
        }
    }

    fn change(self, value: u8) -> LightingChange {
        match self {
            Self::Backlight => LightingChange::BacklightBrightness(value),
            Self::RgblightSpeed => LightingChange::RgblightEffectSpeed(value),
            Self::RgblightBrightness => LightingChange::RgblightBrightness(value),
            Self::VialRgbSpeed => LightingChange::VialRgbSpeed(value),
            Self::VialRgbBrightness => LightingChange::VialRgbBrightness(value),
        }
    }
}

/// The writes that bring `has` of a keyboard showing anything back to
/// `saved`, in the order of the web app's.
fn restoring(has: Has, saved: &Lighting) -> Vec<LightingChange> {
    let mut changes = Vec::new();
    if has.backlight {
        changes.push(LightingChange::BacklightBrightness(saved.backlight_brightness));
        changes.push(LightingChange::BacklightEffect(saved.backlight_effect));
    }
    if has.rgblight {
        changes.push(LightingChange::RgblightEffect(saved.rgblight_effect));
        changes.push(LightingChange::RgblightBrightness(saved.rgblight_brightness));
        changes.push(LightingChange::RgblightEffectSpeed(saved.rgblight_effect_speed));
        changes.push(LightingChange::RgblightColor { hue: saved.rgblight_hue, sat: saved.rgblight_sat });
    }
    if has.vialrgb {
        changes.push(LightingChange::VialRgb {
            mode: saved.vialrgb_mode,
            speed: saved.vialrgb_speed,
            hue: saved.vialrgb_hue,
            sat: saved.vialrgb_sat,
            val: saved.vialrgb_val,
        });
    }
    changes
}

pub(super) struct LightingDialog {
    has: Has,
    writer: Entity<LightingWriter>,
    /// What was asked for last: the keyboard shows it once the writer is idle.
    shown: Lighting,
    saved: Lighting,
    /// What a save on its way stores.
    saving: Option<Lighting>,
    /// A write failed since the writer was last idle.
    failed: bool,
    sliders: Vec<(Bar, Entity<SliderState>)>,
    rgblight_effects: SelectOptions,
    vialrgb_effects: SelectOptions,
    mode: PickerMode,
    bounds: PickerBounds,
    hex: Entity<InputState>,
    /// The hex field holds what is being typed.
    typing: bool,
    revert: ConfirmAction,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Closed> for LightingDialog {}

impl LightingDialog {
    pub(super) fn new(
        snapshot: Arc<Snapshot>,
        keyboard: &Keyboard,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let has = has(keyboard);
        let shown = keyboard.lighting.clone();
        let session = app_state(cx).session.read(cx).handle().clone();
        let writer = cx.new(|_| LightingWriter::new(session, snapshot));
        let mut subscriptions = vec![cx.subscribe_in(&writer, window, Self::written)];
        let mut bars = Vec::new();
        if has.backlight {
            bars.push((Bar::Backlight, 255));
        }
        if has.rgblight {
            bars.extend([(Bar::RgblightSpeed, 255), (Bar::RgblightBrightness, 255)]);
        }
        if has.vialrgb {
            bars.extend([(Bar::VialRgbSpeed, 255), (Bar::VialRgbBrightness, shown.vialrgb_max_brightness)]);
        }
        let sliders: Vec<_> = bars
            .into_iter()
            .map(|(bar, max)| {
                let state = new_slider_state(cx, f32::from(bar.value(&shown)), 0., f32::from(max));
                subscriptions.push(cx.subscribe(
                    &state,
                    move |this: &mut Self, _, event: &SliderEvent, cx| {
                        if let SliderEvent::Change(value) = event {
                            // The slider's steps are whole and within a byte.
                            this.write(bar.change(value.end() as u8), cx);
                        }
                    },
                ));
                (bar, state)
            })
            .collect();
        let rgblight_effects = effects::RGBLIGHT
            .iter()
            .enumerate()
            .map(|(index, (name, _))| SelectOption::new(index.to_string(), *name))
            .collect();
        let vialrgb_effects = effects::VIALRGB
            .iter()
            .enumerate()
            .filter(|(index, _)| shown.vialrgb_supported.iter().any(|&id| usize::from(id) == *index))
            .map(|(index, name)| SelectOption::new(index.to_string(), *name))
            .collect();
        let hex = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.subscribe_in(&hex, window, |this, _, event: &InputEvent, window, cx| {
            match event {
                // Not sent for the values set here.
                InputEvent::Change => this.typing = true,
                InputEvent::PressEnter { .. } => {
                    this.commit_hex(window, cx);
                    window.blur(cx);
                }
                InputEvent::Blur => this.commit_hex(window, cx),
                InputEvent::Focus => {}
            }
        }));
        let mut this = Self {
            has,
            writer,
            saved: shown.clone(),
            shown,
            saving: None,
            failed: false,
            sliders,
            rgblight_effects: SelectOptions::new(rgblight_effects),
            vialrgb_effects: SelectOptions::new(vialrgb_effects),
            mode: PickerMode::default(),
            bounds: PickerBounds::default(),
            hex,
            typing: false,
            revert: ConfirmAction::default(),
            _subscriptions: subscriptions,
        };
        this.show_values(window, cx);
        this
    }

    /// Takes the keyboard's lighting, unless writes are still on their way.
    pub(super) fn follow(&mut self, keyboard: &Keyboard, window: &mut Window, cx: &mut Context<Self>) {
        if self.writer.read(cx).idle() && self.shown != keyboard.lighting {
            self.shown = keyboard.lighting.clone();
            self.show_values(window, cx);
        }
    }

    fn written(
        &mut self,
        _: &Entity<LightingWriter>,
        event: &LightingEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            LightingEvent::Saved => {
                if let Some(saved) = self.saving.take() {
                    self.saved = saved;
                }
            }
            LightingEvent::Failed => {
                self.failed = true;
                self.saving = None;
            }
            LightingEvent::Idle => {
                if std::mem::take(&mut self.failed) {
                    let snapshot = Arc::clone(app_state(cx).session.read(cx).snapshot());
                    if let Some(keyboard) = snapshot.keyboard.as_ref() {
                        self.shown = keyboard.lighting.clone();
                        self.show_values(window, cx);
                    }
                }
            }
        }
        cx.notify();
    }

    /// Brings the sliders and the hex field in line with what is shown.
    fn show_values(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (bar, state) in &self.sliders {
            let value = f32::from(bar.value(&self.shown));
            state.update(cx, |state, cx| {
                if state.value().end() != value {
                    state.set_value(value, window, cx);
                }
            });
        }
        self.show_hex(window, cx);
        cx.notify();
    }

    fn show_hex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.typing
            && let Some(color) = self.color()
        {
            let hex = color.hex();
            self.hex.update(cx, |input, cx| {
                if input.value() != hex {
                    input.set_value(hex, window, cx);
                }
            });
        }
    }

    /// Shows `change` and writes it.
    fn write(&mut self, change: LightingChange, cx: &mut Context<Self>) {
        self.shown = change.applied(&self.shown);
        self.writer.update(cx, |writer, cx| writer.change(change, cx));
        cx.notify();
    }

    fn write_all(
        &mut self,
        changes: impl IntoIterator<Item = LightingChange>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for change in changes {
            self.write(change, cx);
        }
        self.show_values(window, cx);
    }

    /// The colour the picker edits.
    fn color(&self) -> Option<Hsv> {
        let shown = &self.shown;
        if self.has.vialrgb {
            Some(Hsv::new(shown.vialrgb_hue, shown.vialrgb_sat, shown.vialrgb_val))
        } else if self.has.rgblight {
            Some(Hsv::new(shown.rgblight_hue, shown.rgblight_sat, shown.rgblight_brightness))
        } else {
            None
        }
    }

    /// Takes a whole colour from the palette or the hex field.
    fn pick(&mut self, color: Hsv, window: &mut Window, cx: &mut Context<Self>) {
        let Hsv { hue, sat, val } = color;
        if self.has.vialrgb {
            self.write_all([LightingChange::VialRgbHsv { hue, sat, val }], window, cx);
        } else {
            let color = LightingChange::RgblightColor { hue, sat };
            self.write_all([color, LightingChange::RgblightBrightness(val)], window, cx);
        }
    }

    fn pick_saturation_value(&mut self, sat: u8, val: u8, window: &mut Window, cx: &mut Context<Self>) {
        let Some(color) = self.color() else { return };
        if (color.sat, color.val) != (sat, val) {
            self.pick(Hsv::new(color.hue, sat, val), window, cx);
        }
    }

    fn pick_hue_value(&mut self, hue: u8, window: &mut Window, cx: &mut Context<Self>) {
        let Some(color) = self.color() else { return };
        if color.hue == hue {
            return;
        }
        let change = if self.has.vialrgb {
            LightingChange::VialRgbColor { hue, sat: color.sat }
        } else {
            LightingChange::RgblightColor { hue, sat: color.sat }
        };
        self.write_all([change], window, cx);
    }

    fn commit_hex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.typing) {
            return;
        }
        let typed = self.hex.read(cx).value();
        match Hsv::from_hex(&typed) {
            Some(color) if self.color().is_some_and(|shown| shown.hex() != color.hex()) => {
                self.pick(color, window, cx);
            }
            _ => self.show_hex(window, cx),
        }
    }

    fn cancel_hex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typing = false;
        self.show_hex(window, cx);
        window.blur(cx);
    }

    fn dirty(&self) -> bool {
        self.shown != self.saved
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.dirty() {
            return;
        }
        self.saving = Some(self.shown.clone());
        self.writer.update(cx, |writer, cx| writer.save(cx));
    }

    fn press_revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.revert.trigger() {
            let changes = restoring(self.has, &self.saved);
            self.write_all(changes, window, cx);
        }
        cx.notify();
    }
}
