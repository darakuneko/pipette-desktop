// SPDX-License-Identifier: GPL-2.0-or-later
//! The entry dialogs and the macro dialog over an empty window, for looking at
//! them.
//!
//! `cargo run -p pipette-ui --example editors -- [--theme light|dark]
//! [--scene <name>] [--zoom <percent>]`
//!
//! scripts/picker-screenshots.sh saves the screenshots under a virtual X
//! server.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, Entity, InputEvent, IntoElement, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Render, Window, WindowBounds, WindowOptions, div, point, px, size,
};
use pipette_keycodes::{KeyboardContext, KeycodeTable};
use pipette_layout::MatrixPos;
use pipette_ui::app;
use pipette_ui::assets::Assets;
use pipette_ui::editors::json::model::Held;
use pipette_ui::editors::json::{JsonDialog, JsonDialogProps};
use pipette_ui::editors::macros::session::Place;
use pipette_ui::editors::macros::{MacroDialog, MacroDialogProps};
use pipette_ui::editors::model::Entry;
use pipette_ui::editors::{EntryDialog, EntryDialogProps};
use pipette_ui::keyboard::Slot;
use pipette_ui::picker::PickerProps;
use pipette_ui::picker::entries::EntryKind;
use pipette_ui::theme::{self, ActivePalette as _, ColorScheme, ThemeSelection};
use pipette_ui::zoom;
use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};

/// The window of the React app's screenshots, and the virtual screen of the
/// screenshot script.
const SIZE: (f32, f32) = (1440., 1024.);

enum Dialog {
    Entry(Entity<EntryDialog>),
    Macro(Entity<MacroDialog>),
    Json(Entity<JsonDialog>),
}

struct Example {
    dialog: Dialog,
    scene: String,
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = match &self.dialog {
            Dialog::Entry(dialog) => dialog.clone().into_any_element(),
            Dialog::Macro(dialog) => dialog.clone().into_any_element(),
            Dialog::Json(dialog) => dialog.clone().into_any_element(),
        };
        div().size_full().bg(cx.palette().surface).child(dialog)
    }
}

fn table() -> Arc<KeycodeTable> {
    let features = ["caps_word", "layer_lock", "persistent_default_layer", "repeat_key"];
    let keyboard = KeyboardContext {
        vial_protocol: 6,
        layers: 4,
        macro_count: 16,
        tap_dance_count: 32,
        custom_keycodes: None,
        midi: String::new(),
        supported_features: features.iter().map(|f| (*f).to_owned()).collect::<HashSet<_>>(),
    };
    Arc::new(KeycodeTable::for_keyboard(&keyboard).expect("the keycodes are known"))
}

/// The entry of each scene, as the React app's screenshots have them.
fn entry(scene: &str, table: &KeycodeTable) -> Entry {
    let code = |name: &str| u16::try_from(table.deserialize(name)).unwrap_or(0);
    match scene.split('-').next() {
        Some("combo") => Entry::Combo(ComboEntry {
            key1: code("KC_J"),
            key2: code("KC_K"),
            output: code("KC_ESCAPE"),
            ..ComboEntry::default()
        }),
        Some("ko") => Entry::KeyOverride(KeyOverrideEntry {
            trigger_key: code("KC_BSPACE"),
            replacement_key: code("KC_DELETE"),
            layers: 0xffff,
            trigger_mods: 2,
            suppressed_mods: 2,
            options: 7,
            enabled: true,
            ..KeyOverrideEntry::default()
        }),
        Some("ar") => Entry::AltRepeatKey(AltRepeatKeyEntry {
            last_key: code("KC_A"),
            alt_key: code("KC_B"),
            options: 1,
            enabled: true,
            ..AltRepeatKeyEntry::default()
        }),
        _ => Entry::TapDance(TapDanceEntry {
            on_tap: code("KC_ESCAPE"),
            on_hold: code("LCTL_T(KC_A)"),
            tapping_term: 200,
            ..TapDanceEntry::default()
        }),
    }
}

/// Brings the scene to the state its screenshot shows.
fn act(example: &Entity<Example>, window: &mut Window, cx: &mut App) {
    let scene = example.read(cx).scene.clone();
    let field = match &example.read(cx).dialog {
        Dialog::Entry(dialog) if scene.ends_with("-field") => {
            dialog.read(cx).fields().read(cx).field(0).cloned()
        }
        Dialog::Macro(dialog) if scene == "macro-edit" => {
            dialog.read(cx).field(Place { action: 0, key: 0 }).cloned()
        }
        _ => None,
    };
    if let Some(field) = field {
        let key = field.read(cx).key().clone();
        if let Some(bounds) = key.read(cx).key_bounds(Slot::Key(MatrixPos::new(0, 0))) {
            click(bounds.center(), window, cx);
        }
    }
    let button = match scene.as_str() {
        "macro-record" => Some("macro-record"),
        "macro-text" => Some("macro-text-editor-btn"),
        _ => None,
    };
    if let Some(button) = button {
        window.draw(cx).clear(cx);
        gpui_kit::test::TestWindowExt::click(window, button, cx);
    }
}

fn click(position: gpui_kit::Point<gpui_kit::Pixels>, window: &mut Window, cx: &mut App) {
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    let moved = MouseMoveEvent { position, pressed_button: None, modifiers };
    window.dispatch_event(moved.to_platform_input(), cx);
    window.draw(cx).clear(cx);
    let down = MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false };
    window.dispatch_event(down.to_platform_input(), cx);
    let up = MouseUpEvent { button, position, modifiers, click_count: 1 };
    window.dispatch_event(up.to_platform_input(), cx);
}

/// A tap, a text and a delay.
fn macro_props(table: Arc<KeycodeTable>, favorites: gpui_kit::AnyView) -> MacroDialogProps {
    let buffer = [1., 1., 4., b'h'.into(), b'i'.into(), 1., 4., 101., 1., 0., 0.];
    MacroDialogProps {
        session: 1,
        index: 0,
        count: 16,
        buffer_size: 900,
        vial_protocol: 6,
        buffer: Arc::from(buffer),
        picker: PickerProps::new(table),
        layers: 4,
        quick_select: false,
        auto_advance: false,
        unlocked: true,
        dummy: false,
        favorites: Some(favorites),
    }
}

fn main() {
    let mut scene = String::from("tapdance");
    let (mut scheme, mut factor) = (ColorScheme::Light, 100);
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().unwrap_or_default();
        match flag.as_str() {
            "--scene" => scene = value,
            "--theme" if value == "dark" => scheme = ColorScheme::Dark,
            "--theme" => {}
            "--zoom" => factor = value.parse().unwrap_or(100),
            _ => {
                eprintln!("unknown option {flag}");
                std::process::exit(2);
            }
        }
    }
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        app::init(cx);
        let selection = match scheme {
            ColorScheme::Light => ThemeSelection::Light,
            ColorScheme::Dark => ThemeSelection::Dark,
        };
        theme::set_selection(selection, cx);
        zoom::set_zoom_factor(factor, cx);
        let window_bounds = Bounds::new(point(px(0.), px(0.)), size(px(SIZE.0), px(SIZE.1)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(window_bounds)),
            ..app::window_options(cx)
        };
        let opened = app::open_window(options, cx, move |window, cx| {
            let table = table();
            // Keeps the room of the favorites column.
            let favorites: gpui_kit::AnyView = cx.new(|_| gpui_kit::EmptyView).into();
            if scene == "json" {
                let held = Held::Entries(vec![entry("tapdance", &table); 8]);
                let props = JsonDialogProps {
                    session: 1,
                    kind: EntryKind::TapDance,
                    held,
                    table,
                    vial_protocol: 6,
                    unlocked: true,
                };
                let dialog = Dialog::Json(cx.new(|cx| JsonDialog::new(props, window, cx)));
                return cx.new(|_| Example { dialog, scene });
            }
            if scene.starts_with("macro") {
                let props = macro_props(table, favorites);
                let dialog = Dialog::Macro(cx.new(|cx| MacroDialog::new(props, window, cx)));
                return cx.new(|_| Example { dialog, scene });
            }
            let props = EntryDialogProps {
                session: 1,
                index: 0,
                entry: entry(&scene, &table),
                picker: PickerProps::new(table),
                quick_select: false,
                unlocked: true,
                dummy: false,
                favorites: Some(favorites),
            };
            let dialog = cx.new(|cx| EntryDialog::new(props, window, cx));
            cx.new(|_| Example { dialog: Dialog::Entry(dialog), scene })
        });
        cx.spawn(async move |cx| {
            let (window, example) = opened.await?;
            // Let the window get its size and draw once.
            cx.background_executor().timer(Duration::from_millis(500)).await;
            window.update(cx, |_, window, cx| {
                window.draw(cx).clear(cx);
                act(&example, window, cx);
            })?;
            // A frame presented before the window was on screen is lost, and
            // nothing asks for it again: present a few more.
            for _ in 0..4 {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                window.update(cx, |_, window, _| window.refresh())?;
            }
            gpui_kit::Result::<()>::Ok(())
        })
        .detach_and_log_err(cx);
    });
}
