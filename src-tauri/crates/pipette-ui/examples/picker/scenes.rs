// SPDX-License-Identifier: GPL-2.0-or-later
//! The data the example shows: a keyboard like the virtual one, with macros,
//! tap dances and combos.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{App, Window, div};
use pipette_keycodes::{KeyboardContext, KeycodeTable};
use pipette_layout::{KeyPosition, KleKey, MatrixPos};
use pipette_ui::components::{Button, ButtonVariant};
use pipette_ui::keyboard::Slot;
use pipette_ui::metrics::{LINE_XS, TEXT_XS, space};
use pipette_ui::picker::categories::ViewType;
use pipette_ui::picker::entries::{ComboEntry, KeyOverrideEntry, MacroAction, TapDanceEntry};
use pipette_ui::picker::{DeviceRow, Footer, KeyboardTabProps, KeymapPreview, PickerProps, Probe, StoredRow};
use pipette_ui::theme::ActivePalette as _;

pub fn table() -> Arc<KeycodeTable> {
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

fn footer() -> Footer {
    Rc::new(|_: &mut Window, cx: &mut App| {
        div()
            .flex()
            .items_center()
            .gap(space(2.))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .child(div().text_color(cx.palette().content_muted).child("Settings:"))
            .child(Button::new("edit-json", "Edit JSON").variant(ButtonVariant::Secondary))
            .into_any_element()
    })
}

pub fn picker_props(view: ViewType) -> PickerProps {
    let mut props = PickerProps::new(table());
    props.view = view;
    props.view_selectable = true;
    props.show_hint = true;
    props.multi_select = true;
    props.reorderable = true;
    props.entry_hover = true;
    let mut macros = vec![Vec::new(); 16];
    macros[0] = vec![MacroAction::Text("Hello".into())];
    macros[1] = vec![MacroAction::Tap(vec![4])];
    macros[2] =
        (0..9).flat_map(|i| [MacroAction::Down(vec![0xe1]), MacroAction::Delay(f64::from(i * 10))]).collect();
    props.entries.macros = Some(macros.into());
    let empty = TapDanceEntry { on_tap: 0, on_hold: 0, on_double_tap: 0, on_tap_hold: 0, tapping_term: 200 };
    let mut tap_dance = vec![empty; 32];
    tap_dance[0] = TapDanceEntry { on_tap: 4, on_hold: 0xe0, ..empty };
    props.entries.tap_dance = Some(tap_dance.into());
    let none = ComboEntry { key1: 0, key2: 0, key3: 0, key4: 0, output: 0 };
    let mut combo = vec![none; 32];
    combo[0] = ComboEntry { key1: 4, key2: 5, output: 0x29, ..none };
    props.entries.combo = Some(combo.into());
    let off = KeyOverrideEntry {
        trigger_key: 0,
        replacement_key: 0,
        layers: 0xffff,
        trigger_mods: 0,
        negative_mods: 0,
        suppressed_mods: 0,
        options: 3,
        enabled: false,
    };
    let mut overrides = vec![off; 32];
    overrides[0] =
        KeyOverrideEntry { trigger_key: 0x2a, replacement_key: 0x4c, trigger_mods: 2, enabled: true, ..off };
    overrides[1] = KeyOverrideEntry { trigger_key: 4, replacement_key: 5, ..off };
    props.entries.key_override = Some(overrides.into());
    props.footers = Rc::new(HashMap::from([("macro", footer()), ("tapDance", footer())]));
    props
}

fn preview() -> KeymapPreview {
    let mut keys = Vec::new();
    let mut codes = HashMap::new();
    let mut order = Vec::new();
    let names = [
        ["KC_ESCAPE", "KC_Q", "KC_W", "KC_E", "KC_R", "KC_T", "KC_Y", "KC_U", "KC_I", "KC_O", "KC_P"],
        ["KC_TAB", "KC_A", "KC_S", "KC_D", "KC_F", "KC_G", "KC_H", "KC_J", "KC_K", "KC_L", "KC_ENTER"],
        [
            "KC_LSHIFT",
            "KC_Z",
            "KC_X",
            "KC_C",
            "KC_V",
            "KC_B",
            "KC_N",
            "KC_M",
            "MO(1)",
            "LT1(KC_SPACE)",
            "TD(0)",
        ],
    ];
    let table = table();
    for (row, line) in names.iter().enumerate() {
        for (col, name) in line.iter().enumerate() {
            let pos = MatrixPos::new(row as u32, col as u32);
            keys.push(KleKey {
                x: col as f64,
                y: row as f64,
                position: KeyPosition::Switch(Some(pos)),
                ..KleKey::default()
            });
            codes.insert((0, Slot::Key(pos)), table.deserialize(name));
            order.push(pos);
        }
    }
    KeymapPreview {
        keys: keys.into(),
        codes: Arc::new(codes),
        layers: 4,
        layer_names: Arc::new(vec!["Base".to_owned()]),
        name: None,
        order: order.into(),
    }
}

pub fn keyboard_tab_props() -> KeyboardTabProps {
    let row = |id: &str, name: &str, connected| DeviceRow {
        id: id.to_owned().into(),
        name: name.to_owned().into(),
        connected,
    };
    KeyboardTabProps {
        table: table(),
        devices: Arc::new(vec![row("a", "Virtual Keyboard", true), row("b", "Another Keyboard", false)]),
        probe: Probe::Idle,
        stored: Arc::new(vec![StoredRow { uid: "u".into(), name: "Saved Keyboard".into() }]),
        entries: Arc::default(),
        load_error: None,
        current: preview(),
        loaded: None,
        scale: 1.,
        loaded_scale: None,
        selected: Arc::default(),
        labels: None,
    }
}
