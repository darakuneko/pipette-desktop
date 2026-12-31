// SPDX-License-Identifier: GPL-2.0-or-later
//! The picker's "Keyboard" tab (LayoutPickerContent.tsx, useLayoutPicker.tsx):
//! a keyboard drawn to pick keycodes from, the connected one, another one
//! read from a device, or a saved file.
//!
//! The owner keeps an `Entity<KeyboardTab>`, passes it to the picker as its
//! keyboard tab, gives it the lists and keymaps in [`KeyboardTabProps`] and
//! does what [`KeyboardTabEvent`]s ask. The view reads no device or store.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement, Render, Role,
    SharedString, Subscription, TestSupportExt as _, Window, div,
};
use pipette_keycodes::KeycodeTable;
use pipette_layout::{KleKey, MatrixPos};

use super::bubbles::KeycodeBubble;
use super::labels::KeyLabels;
use crate::assets::IconName;
use crate::components::{IconButton, RemStyled as _, Tooltip};
use crate::i18n::{Args, Translate as _};
use crate::keyboard::{
    ClickModifiers, KeyLegend, KeyMarks, KeyboardEvent, KeyboardOptions, KeyboardProps, KeyboardView, Slot,
    keyboard,
};
use crate::metrics::{
    ICON_SM, LINE_SM, LINE_XS, RADIUS, RADIUS_LG, RADIUS_MD, RADIUS_XL, TEXT_SM, TEXT_XS, rem, space,
};
use crate::theme::{ActivePalette as _, color::with_alpha};

mod board;
mod browse;

pub const MIN_SCALE: f64 = 0.3;
pub const MAX_SCALE: f64 = 2.;

/// A connected keyboard to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceRow {
    pub id: SharedString,
    pub name: SharedString,
    /// The keyboard the editor shows.
    pub connected: bool,
}

/// A keyboard with saved keymaps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredRow {
    pub uid: SharedString,
    pub name: SharedString,
}

/// A saved keymap of one keyboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryRow {
    pub id: SharedString,
    pub label: SharedString,
    pub saved_at: SharedString,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Probe {
    #[default]
    Idle,
    Probing,
    Error,
}

/// A keyboard's keys and keycodes.
#[derive(Clone, Debug, Default)]
pub struct KeymapPreview {
    /// The keys shown under the layout options.
    pub keys: Arc<[KleKey]>,
    /// The keycodes by layer and key.
    pub codes: Arc<HashMap<(u32, Slot), i64>>,
    pub layers: u32,
    pub layer_names: Arc<Vec<String>>,
    /// The file's or device's name, shown after the layer's.
    pub name: Option<SharedString>,
    /// The order multi-selection counts keys in.
    pub order: Arc<[MatrixPos]>,
}

#[derive(Clone)]
pub struct KeyboardTabProps {
    pub table: Arc<KeycodeTable>,
    pub devices: Arc<Vec<DeviceRow>>,
    pub probe: Probe,
    pub stored: Arc<Vec<StoredRow>>,
    pub entries: Arc<Vec<EntryRow>>,
    pub load_error: Option<SharedString>,
    /// The keyboard the editor shows.
    pub current: KeymapPreview,
    /// A read device or a loaded file.
    pub loaded: Option<KeymapPreview>,
    /// The editor's zoom, 1 = 100%.
    pub scale: f64,
    /// The zoom kept for the loaded keyboard.
    pub loaded_scale: Option<f64>,
    /// The selected places of the keys' order.
    pub selected: Arc<BTreeSet<usize>>,
    pub labels: Option<Arc<KeyLabels>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum KeyboardTabEvent {
    /// The device list, to be kept up to date while it is shown.
    DeviceListShown(bool),
    /// The source changed: a loaded keymap is to be dropped.
    ShowDevices,
    ShowFiles,
    /// Read the device; the connected one needs no reading, only to drop a
    /// loaded keymap.
    SelectDevice(SharedString),
    OpenStored(SharedString),
    CloseStored,
    LoadEntry(SharedString),
    LoadFile,
    DismissError,
    LayerChanged,
    /// `index` is the key's place in the order, `numbers` the keycodes of the
    /// shown layer in that order.
    KeyClicked {
        code: i64,
        index: Option<usize>,
        ctrl: bool,
        shift: bool,
        numbers: Arc<[i64]>,
    },
    /// Zooms the editor's keyboard.
    ScaleBy(f64),
    /// Sets the loaded keyboard's zoom.
    LoadedScale(f64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Device,
    File,
}

pub struct KeyboardTab {
    props: KeyboardTabProps,
    source: Source,
    browsing_devices: bool,
    /// The saved keyboard whose keymaps are listed.
    stored: Option<SharedString>,
    layer: u32,
    board: Entity<KeyboardView>,
    bubble: Entity<KeycodeBubble>,
    /// The zoom field while it is typed into.
    zoom: Option<(Entity<InputState>, Subscription)>,
    /// Takes the focus of a zoom field that was dropped.
    focus: FocusHandle,
    /// On screen in the picker.
    shown: bool,
    listed: bool,
    _events: Subscription,
}

impl EventEmitter<KeyboardTabEvent> for KeyboardTab {}

fn legend(table: &KeycodeTable, labels: Option<&KeyLabels>, slot: Slot, code: i64) -> (KeyLegend, bool) {
    let name = table.serialize(code);
    let shown = labels.map_or(name.as_str(), |labels| labels.remap(&name));
    let legend = match slot {
        Slot::Key(_) => KeyLegend::key(table, shown, None, None),
        Slot::Encoder(_) => KeyLegend::encoder(table, shown),
    };
    (legend, shown != name)
}

impl KeyboardTab {
    pub fn new(props: KeyboardTabProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let drawn = Self::draw_props(&props, 0, props.scale);
        let board = cx.new(|cx| KeyboardView::new("picker-board", drawn, window, cx));
        let events = cx.subscribe_in(&board, window, |this, _, event, window, cx| {
            this.on_board(event, window, cx);
        });
        Self {
            props,
            source: Source::Device,
            browsing_devices: true,
            stored: None,
            layer: 0,
            board,
            bubble: cx.new(|_| KeycodeBubble::new("picker-board-bubble")),
            zoom: None,
            focus: cx.focus_handle(),
            shown: false,
            listed: false,
            _events: events,
        }
    }

    pub fn props(&self) -> &KeyboardTabProps {
        &self.props
    }

    pub fn board(&self) -> &Entity<KeyboardView> {
        &self.board
    }

    pub fn layer(&self) -> u32 {
        self.layer
    }

    /// Whether the picker shows the tab: the owner passes on
    /// [`super::PickerEvent::KeyboardTabShown`].
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.shown = shown;
        self.report_list(cx);
    }

    pub fn set_props(&mut self, props: KeyboardTabProps, window: &mut Window, cx: &mut Context<Self>) {
        let preview_changed = match (&self.props.loaded, &props.loaded) {
            (Some(a), Some(b)) => !Arc::ptr_eq(&a.codes, &b.codes),
            (None, None) => false,
            _ => true,
        };
        if preview_changed {
            self.layer = 0;
        }
        self.props = props;
        self.redraw(window, cx);
    }

    fn preview(&self) -> &KeymapPreview {
        self.props.loaded.as_ref().unwrap_or(&self.props.current)
    }

    /// The zoom in effect.
    pub fn scale(&self) -> f64 {
        match &self.props.loaded {
            Some(_) => self.props.loaded_scale.unwrap_or(self.props.scale),
            None => self.props.scale,
        }
    }

    fn browsing(&self) -> bool {
        match self.source {
            Source::Device => self.browsing_devices,
            Source::File => self.props.loaded.is_none(),
        }
    }

    fn report_list(&mut self, cx: &mut Context<Self>) {
        let listed = self.shown && self.source == Source::Device && self.browsing_devices;
        if listed != self.listed {
            self.listed = listed;
            cx.emit(KeyboardTabEvent::DeviceListShown(listed));
        }
    }

    fn numbers(&self, layer: u32) -> Vec<i64> {
        let preview = self.preview();
        preview
            .order
            .iter()
            .map(|pos| preview.codes.get(&(layer, Slot::Key(*pos))).copied().unwrap_or(0))
            .collect()
    }

    fn draw_props(props: &KeyboardTabProps, layer: u32, scale: f64) -> KeyboardProps {
        let preview = props.loaded.as_ref().unwrap_or(&props.current);
        let mut legends = HashMap::new();
        let mut remapped = HashSet::new();
        for (&(at, slot), &code) in preview.codes.iter() {
            if at != layer {
                continue;
            }
            let (text, changed) = legend(&props.table, props.labels.as_deref(), slot, code);
            legends.insert(slot, text);
            if changed {
                remapped.insert(slot);
            }
        }
        let selected: HashSet<Slot> = props
            .selected
            .iter()
            .filter_map(|index| preview.order.get(*index))
            .map(|pos| Slot::Key(*pos))
            .collect();
        KeyboardProps {
            keys: preview.keys.clone(),
            legends: Arc::new(legends),
            scale,
            marks: KeyMarks {
                multi_selected: Arc::new(selected),
                remapped: Arc::new(remapped),
                ..KeyMarks::default()
            },
            wires: None,
            options: KeyboardOptions { picker: true, ..KeyboardOptions::default() },
        }
    }

    fn redraw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let drawn = Self::draw_props(&self.props, self.layer, self.scale());
        self.board.update(cx, |board, cx| board.set_props(drawn, window, cx));
        cx.notify();
    }

    fn on_board(&mut self, event: &KeyboardEvent, window: &mut Window, cx: &mut Context<Self>) {
        match *event {
            KeyboardEvent::Click { slot, modifiers, .. } => {
                let ClickModifiers { ctrl, shift } = modifiers;
                let preview = self.preview();
                // Encoders are not picked from.
                let Slot::Key(pos) = slot else { return };
                let Some(&code) = preview.codes.get(&(self.layer, slot)) else { return };
                let index = preview.order.iter().position(|have| *have == pos);
                let numbers = self.numbers(self.layer).into();
                cx.emit(KeyboardTabEvent::KeyClicked { code, index, ctrl, shift, numbers });
            }
            KeyboardEvent::HoverStart { slot, bounds, .. } => {
                let Some(&code) = self.preview().codes.get(&(self.layer, slot)) else { return };
                let name = self.props.table.serialize(code);
                let labels = self.props.labels.as_deref();
                let shown = labels.map_or(name.as_str(), |labels| labels.remap(&name)).to_owned();
                self.bubble.update(cx, |bubble, cx| bubble.show(shown, None, bounds, window, cx));
            }
            KeyboardEvent::HoverEnd => self.bubble.update(cx, KeycodeBubble::hide),
            _ => {}
        }
    }

    fn set_layer(&mut self, layer: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.layer = layer;
        cx.emit(KeyboardTabEvent::LayerChanged);
        self.redraw(window, cx);
    }

    fn select_source(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        self.source = source;
        self.layer = 0;
        self.stored = None;
        self.browsing_devices = source == Source::Device;
        self.zoom = None;
        cx.emit(match source {
            Source::Device => KeyboardTabEvent::ShowDevices,
            Source::File => KeyboardTabEvent::ShowFiles,
        });
        self.report_list(cx);
        self.redraw(window, cx);
    }

    fn select_device(&mut self, device: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.browsing_devices = false;
        self.layer = 0;
        cx.emit(KeyboardTabEvent::SelectDevice(device));
        self.report_list(cx);
        self.redraw(window, cx);
    }

    fn zoom_by(&mut self, delta: f64, cx: &mut Context<Self>) {
        if delta == 0. {
            return;
        }
        if self.props.loaded.is_some() {
            let next = ((self.scale() + delta).clamp(MIN_SCALE, MAX_SCALE) * 10.).round() / 10.;
            cx.emit(KeyboardTabEvent::LoadedScale(next));
        } else {
            cx.emit(KeyboardTabEvent::ScaleBy(delta));
        }
    }

    /// Drops the zoom field without applying it.
    pub(super) fn cancel_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The subscription goes first, so that the blur applies nothing.
        self.zoom = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn edit_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx));
        let text = format!("{}", (self.scale() * 100.).round());
        input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
        });
        let events = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => {
                let typed = input.read(cx).value();
                this.zoom = None;
                if let Ok(percent) = typed.trim().parse::<i64>() {
                    let next = (percent as f64 / 100.).clamp(MIN_SCALE, MAX_SCALE);
                    let next = (next * 10.).round() / 10.;
                    this.zoom_by(next - this.scale(), cx);
                }
                cx.notify();
            }
            _ => {}
        });
        self.zoom = Some((input, events));
        cx.notify();
    }
}

impl Render for KeyboardTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let main = if self.source == Source::Device && self.browsing_devices {
            self.device_list(cx)
        } else if self.source == Source::File && self.props.loaded.is_none() {
            self.file_list(cx)
        } else {
            self.board_pane(window, cx)
        };
        div()
            .id("picker-keyboard-tab")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                div().flex().flex_1().min_h_0().items_center().justify_center().overflow_hidden().child(main),
            )
            .child(self.bottom_bar(cx))
            .child(self.bubble.clone())
    }
}
