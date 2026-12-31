// SPDX-License-Identifier: GPL-2.0-or-later
//! The pieces the editors' dialogs share and the picker's surroundings in
//! headless windows: keycode fields with their picker and popover, the bit
//! mask boxes, the Key Label pack tabs and the Keyboard tab.

mod common;
mod picker_support;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use common::part;
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Context, ElementId, EventEmitter, TestAppContext, Window, div, point, px};
use picker_support::{Fixture, Shown, show, table};
use pipette_layout::{KeyPosition, KleKey, MatrixPos};
use pipette_ui::keyboard::Slot;
use pipette_ui::picker::pack_state::{PackTab, PackTabState};
use pipette_ui::picker::{
    DeviceRow, Field, FieldEditor, FieldEditorEvent, FieldEditorProps, KeyboardTab, KeyboardTabEvent,
    KeyboardTabProps, KeymapPackTabs, KeymapPreview, LayerPicker, ModifierPicker, PickerProps, Probe,
    StoredRow,
};

type Editor = Fixture<Shown<FieldEditor, FieldEditorEvent>>;

/// The fields of an entry: its identity and the keycodes of its two fields.
fn entry_props(entry: &'static str, names: [&str; 2], quick_select: bool) -> FieldEditorProps {
    let table = table();
    let fields = ["On tap", "On hold"]
        .into_iter()
        .zip(names)
        .map(|(label, name)| Field { label: label.into(), value: table.deserialize(name) })
        .collect();
    let picker = PickerProps::new(table);
    FieldEditorProps { entry: entry.into(), fields, picker, quick_select, picker_height: 520. }
}

fn fields(quick_select: bool, window: &mut Window, cx: &mut gpui_kit::App) -> gpui_kit::Entity<FieldEditor> {
    let props = entry_props("first", ["KC_A", "LCTL_T(KC_B)"], quick_select);
    cx.new(|cx| FieldEditor::new("fields", props, window, cx))
}

fn editor(cx: &mut TestAppContext) -> Editor {
    show(cx, (1200., 900.), |window, cx| fields(false, window, cx))
}

fn selected(cx: &mut TestAppContext, ui: &Editor) -> Option<usize> {
    let view = ui.view(cx);
    ui.with(cx, |_, cx| view.read(cx).selected())
}

fn code(name: &str) -> i64 {
    table().deserialize(name)
}

/// Clicks a point of the key of a field: `down` is the fraction of its height.
fn click_field(cx: &mut TestAppContext, ui: &Editor, field: usize, down: f32, count: usize) {
    let view = ui.view(cx);
    ui.with(cx, |window, cx| {
        let field = view.read(cx).field(field).expect("the field").clone();
        let bounds =
            field.read(cx).key().read(cx).key_bounds(Slot::Key(MatrixPos::new(0, 0))).expect("the key");
        let at = point(bounds.center().x, bounds.top() + bounds.size.height * down);
        for click in 1..=count {
            let button = gpui_kit::MouseButton::Left;
            let modifiers = gpui_kit::Modifiers::default();
            let moved = gpui_kit::MouseMoveEvent { position: at, pressed_button: None, modifiers };
            window.dispatch_event(gpui_kit::InputEvent::to_platform_input(moved), cx);
            window.render_frame(cx);
            let down = gpui_kit::MouseDownEvent {
                button,
                position: at,
                modifiers,
                click_count: click,
                first_mouse: false,
            };
            window.dispatch_event(gpui_kit::InputEvent::to_platform_input(down), cx);
            let up = gpui_kit::MouseUpEvent { button, position: at, modifiers, click_count: click };
            window.dispatch_event(gpui_kit::InputEvent::to_platform_input(up), cx);
        }
    });
    ui.frame(cx);
    ui.frame(cx);
}

#[gpui_kit::test]
fn a_field_is_picked_into_with_the_picker_and_left_by_a_double_click(cx: &mut TestAppContext) {
    let ui = editor(cx);
    click_field(cx, &ui, 0, 0.5, 1);
    assert_eq!(selected(cx, &ui), Some(0));
    assert_eq!(ui.take(cx), [FieldEditorEvent::SelectionChanged(Some(0))]);
    ui.press_id(cx, "pick-KC_Q");
    assert_eq!(ui.take(cx), [FieldEditorEvent::Changed { field: 0, code: code("KC_Q") }]);
    assert_eq!(selected(cx, &ui), Some(0));
    ui.press(cx, "enter");
    assert_eq!(ui.take(cx), [FieldEditorEvent::SelectionChanged(None)]);
    assert_eq!(selected(cx, &ui), None);
}

#[gpui_kit::test]
fn closing_the_picker_puts_the_value_back(cx: &mut TestAppContext) {
    let ui = editor(cx);
    click_field(cx, &ui, 0, 0.5, 1);
    ui.press_id(cx, "pick-KC_Q");
    ui.take(cx);
    ui.press_id(cx, "tabbed-keycodes-close");
    assert_eq!(
        ui.take(cx),
        [
            FieldEditorEvent::Changed { field: 0, code: code("KC_A") },
            FieldEditorEvent::SelectionChanged(None),
        ]
    );
}

#[gpui_kit::test]
fn the_parts_of_a_masked_field_are_picked_on_their_own(cx: &mut TestAppContext) {
    let ui = editor(cx);
    // The inner part: only basic keycodes are offered.
    click_field(cx, &ui, 1, 0.75, 1);
    assert_eq!(selected(cx, &ui), Some(1));
    assert!(!ui.has(cx, "picker-tab-layers"));
    ui.press_id(cx, "pick-KC_Z");
    assert_eq!(ui.take(cx).last(), Some(&FieldEditorEvent::Changed { field: 1, code: code("LCTL_T(KC_Z)") }));
    // The outer part offers every keycode again.
    click_field(cx, &ui, 1, 0.15, 1);
    assert!(ui.has(cx, "picker-tab-layers"));
}

#[gpui_kit::test]
fn a_double_click_on_a_selected_field_opens_the_popover(cx: &mut TestAppContext) {
    let ui = editor(cx);
    click_field(cx, &ui, 0, 0.5, 1);
    ui.advance(cx, Duration::from_millis(300));
    click_field(cx, &ui, 0, 0.5, 2);
    ui.advance(cx, Duration::from_millis(300));
    assert!(ui.has(cx, "fields-popover-1") || ui.has(cx, "popover-search-input"));
    ui.take(cx);
    // Escape closes the popover and keeps the field.
    ui.press(cx, "escape");
    assert!(!ui.has(cx, "popover-search-input"));
    assert_eq!(selected(cx, &ui), Some(0));
}

#[gpui_kit::test]
fn another_entry_starts_afresh_and_keeps_its_own_values(cx: &mut TestAppContext) {
    let ui = editor(cx);
    click_field(cx, &ui, 0, 0.5, 1);
    ui.press_id(cx, "pick-KC_Q");
    ui.take(cx);
    ui.change(cx, |editor, window, cx| {
        editor.set_props(entry_props("second", ["KC_X", "KC_Y"], false), window, cx);
    });
    assert_eq!(selected(cx, &ui), None);
    assert!(!ui.has(cx, "tabbed-keycodes-close"));
    assert_eq!(ui.take(cx), [FieldEditorEvent::SelectionChanged(None)]);
}

#[gpui_kit::test]
fn new_values_of_the_same_entry_keep_the_selection(cx: &mut TestAppContext) {
    let ui = editor(cx);
    click_field(cx, &ui, 0, 0.5, 1);
    ui.change(cx, |editor, window, cx| {
        editor.set_props(entry_props("first", ["KC_Q", "KC_Y"], false), window, cx);
    });
    assert_eq!(selected(cx, &ui), Some(0));
}

#[gpui_kit::test]
fn a_click_still_waiting_does_not_select_after_the_picker_closed(cx: &mut TestAppContext) {
    let ui = editor(cx);
    click_field(cx, &ui, 0, 0.5, 1);
    ui.advance(cx, Duration::from_millis(400));
    // A click on the selected field waits for a second one.
    click_field(cx, &ui, 0, 0.5, 1);
    ui.press_id(cx, "tabbed-keycodes-close");
    ui.take(cx);
    ui.advance(cx, Duration::from_millis(300));
    assert_eq!(selected(cx, &ui), None);
    assert_eq!(ui.take(cx), []);
}

#[gpui_kit::test]
fn enter_after_a_modifier_of_the_popover_leaves_the_field_selected(cx: &mut TestAppContext) {
    let ui = editor(cx);
    click_field(cx, &ui, 0, 0.5, 1);
    ui.advance(cx, Duration::from_millis(400));
    click_field(cx, &ui, 0, 0.5, 2);
    ui.advance(cx, Duration::from_millis(300));
    ui.press_id(cx, "popover-mode-mod-tap");
    ui.press_id(cx, "mod-LCtl");
    ui.press(cx, "enter");
    assert_eq!(selected(cx, &ui), Some(0));
    assert!(ui.has(cx, "popover-mode-lt"));
}

struct Boxes {
    mods: u8,
    layers: u16,
    tab: PackTab,
}

#[derive(Clone)]
struct Changed;

impl EventEmitter<Changed> for Boxes {}

impl gpui_kit::Render for Boxes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let (layers_of, tabs_of) = (this.clone(), this.clone());
        div()
            .flex()
            .flex_col()
            .child(ModifierPicker::new("mods", "Mods", self.mods).horizontal().on_change(move |v, _, cx| {
                this.update(cx, |this, cx| {
                    this.mods = v;
                    cx.notify();
                })
            }))
            .child(LayerPicker::new("layers", "Layers", self.layers).on_change(move |v, _, cx| {
                layers_of.update(cx, |this, cx| {
                    this.layers = v;
                    cx.notify();
                })
            }))
            .child(KeymapPackTabs::new(self.tab, "Colemak").on_change(move |tab, _, cx| {
                tabs_of.update(cx, |this, cx| {
                    this.tab = tab;
                    cx.notify();
                })
            }))
    }
}

#[gpui_kit::test]
fn mask_boxes_and_pack_tabs_report_the_new_value(cx: &mut TestAppContext) {
    let ui: Fixture<Shown<Boxes, Changed>> =
        show(cx, (800., 600.), |_, cx| cx.new(|_| Boxes { mods: 0, layers: 0, tab: PackTab::Base }));
    let click = |cx: &mut TestAppContext, id: ElementId| {
        ui.with(cx, |window, cx| window.click(id, cx));
        ui.frame(cx);
    };
    let view = ui.view(cx);
    click(cx, part("mods", "bit-5"));
    click(cx, part("layers", "bit-2"));
    let read = |cx: &mut TestAppContext| {
        ui.with(cx, |_, cx| {
            let this = view.read(cx);
            (this.mods, this.layers, this.tab)
        })
    };
    assert_eq!(read(cx), (0x20, 4, PackTab::Base));
    click(cx, part("layers", "all"));
    assert_eq!(read(cx).1, 0xffff);
    ui.press_id(cx, "keymap-pack-tab-simulation");
    assert_eq!(read(cx).2, PackTab::Pack);
    // The vertical tab is narrow and as tall as its turned label.
    let tab = ui.find(cx, "keymap-pack-tab-simulation").bounds();
    assert_eq!(tab.size.width, px(28.));
    assert!(tab.size.height > px(40.));
}

#[test]
fn only_the_users_own_layout_pick_opens_the_pack_tab() {
    let mut state = PackTabState::new("qwerty");
    // Restored settings leave the tab alone.
    assert!(!state.layout_changed("colemak"));
    assert_eq!(state.tab(), PackTab::Base);
    assert!(!state.user_picked("dvorak", true));
    assert!(state.layout_changed("dvorak"));
    assert_eq!(state.tab(), PackTab::Pack);
    assert!(state.read_only(true));
    assert!(state.reset());
    // Picking the shown layout again opens it at once.
    assert!(state.user_picked("dvorak", true));
    assert_eq!(state.tab(), PackTab::Pack);
    assert!(!state.layout_changed("dvorak"));
}

type Tab = Fixture<Shown<KeyboardTab, KeyboardTabEvent>>;

fn preview() -> KeymapPreview {
    let keys: Vec<KleKey> = (0..3)
        .map(|col| KleKey {
            x: f64::from(col),
            position: KeyPosition::Switch(Some(MatrixPos::new(0, col))),
            ..KleKey::default()
        })
        .collect();
    let codes: HashMap<(u32, Slot), i64> = (0..2)
        .flat_map(|layer| (0..3).map(move |col| (layer, col)))
        .map(|(layer, col)| ((layer, Slot::Key(MatrixPos::new(0, col))), i64::from(4 + layer * 3 + col)))
        .collect();
    KeymapPreview {
        keys: keys.into(),
        codes: Arc::new(codes),
        layers: 2,
        layer_names: Arc::default(),
        name: None,
        order: (0..3).map(|col| MatrixPos::new(0, col)).collect::<Vec<_>>().into(),
    }
}

fn tab_props() -> KeyboardTabProps {
    let row = |id: &'static str, connected| DeviceRow { id: id.into(), name: id.into(), connected };
    KeyboardTabProps {
        table: table(),
        devices: Arc::new(vec![row("here", true), row("other", false)]),
        probe: Probe::Idle,
        stored: Arc::new(vec![StoredRow { uid: "u1".into(), name: "Saved".into() }]),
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

fn keyboard_tab(cx: &mut TestAppContext) -> Tab {
    show(cx, (900., 500.), |window, cx| cx.new(|cx| KeyboardTab::new(tab_props(), window, cx)))
}

#[gpui_kit::test]
fn a_key_of_the_chosen_keyboard_is_picked_on_the_shown_layer(cx: &mut TestAppContext) {
    let ui = keyboard_tab(cx);
    ui.change(cx, |tab, _, cx| tab.set_shown(true, cx));
    assert_eq!(ui.take(cx), [KeyboardTabEvent::DeviceListShown(true)]);
    ui.press_id(cx, "picker-device-here");
    assert_eq!(
        ui.take(cx),
        [KeyboardTabEvent::SelectDevice("here".into()), KeyboardTabEvent::DeviceListShown(false)]
    );
    ui.press_id(cx, "picker-layer-1");
    let view = ui.view(cx);
    ui.with(cx, |window, cx| {
        let board = view.read(cx).board().clone();
        let bounds = board.read(cx).key_bounds(Slot::Key(MatrixPos::new(0, 2))).expect("a key");
        let origin = window.find("picker-board").bounds().origin;
        window.click_at("picker-board", bounds.center() - origin, cx);
    });
    ui.frame(cx);
    let events = ui.take(cx);
    let [KeyboardTabEvent::LayerChanged, KeyboardTabEvent::KeyClicked { code, index, numbers, ctrl, .. }] =
        events.as_slice()
    else {
        panic!("{events:?}");
    };
    assert_eq!((*code, *index, *ctrl), (9, Some(2), false));
    assert_eq!(numbers.as_ref(), [7, 8, 9]);
}

#[gpui_kit::test]
fn escape_leaves_the_zoom_field_without_applying_it(cx: &mut TestAppContext) {
    let ui = keyboard_tab(cx);
    ui.with(cx, |window, _| window.activate_window());
    ui.press_id(cx, "picker-device-here");
    ui.press_id(cx, "picker-scale");
    ui.press(cx, "secondary-a");
    ui.type_text(cx, "150");
    ui.take(cx);
    ui.press(cx, "escape");
    assert!(!ui.has(cx, "picker-scale-input"));
    ui.press_id(cx, "picker-layer-1");
    assert_eq!(ui.take(cx), [KeyboardTabEvent::LayerChanged]);
}

#[gpui_kit::test]
fn files_list_saved_keyboards_and_load_a_file(cx: &mut TestAppContext) {
    let ui = keyboard_tab(cx);
    ui.press_id(cx, "picker-source-file");
    ui.press_id(cx, "picker-stored-u1");
    ui.press_id(cx, "picker-stored-back");
    ui.press_id(cx, "picker-load-file");
    assert_eq!(
        ui.take(cx),
        [
            KeyboardTabEvent::ShowFiles,
            KeyboardTabEvent::OpenStored("u1".into()),
            KeyboardTabEvent::CloseStored,
            KeyboardTabEvent::LoadFile,
        ]
    );
}
