// SPDX-License-Identifier: GPL-2.0-or-later
//! The entry dialogs in headless windows: picking into their fields, their
//! settings, Clear, Revert and Save, the unlock a Save waits for, closing, and
//! entries that change from outside.

mod common;
mod picker_support;

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, Entity, TestAppContext, Window, point, px};
use picker_support::{Fixture, Shown, show, table};
use pipette_layout::MatrixPos;
use pipette_ui::editors::model::Entry;
use pipette_ui::editors::{EntryDialog, EntryDialogEvent, EntryDialogProps};
use pipette_ui::keyboard::Slot;
use pipette_ui::picker::PickerProps;
use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};

type Ui = Fixture<Shown<EntryDialog, EntryDialogEvent>>;

fn code(name: &str) -> u16 {
    u16::try_from(table().deserialize(name)).expect("a keycode")
}

fn props(entry: Entry) -> EntryDialogProps {
    EntryDialogProps {
        session: 1,
        index: 3,
        entry,
        picker: PickerProps::new(table()),
        quick_select: false,
        unlocked: true,
        dummy: false,
        favorites: None,
    }
}

fn combo() -> Entry {
    Entry::Combo(ComboEntry { key1: code("KC_A"), ..ComboEntry::default() })
}

fn key_override() -> Entry {
    Entry::KeyOverride(KeyOverrideEntry { layers: 0xffff, ..Default::default() })
}

const TAP: TapDanceEntry =
    TapDanceEntry { on_tap: 4, on_hold: 0, on_double_tap: 0, on_tap_hold: 0, tapping_term: 200 };

fn dialog(props: EntryDialogProps, window: &mut Window, cx: &mut App) -> Entity<EntryDialog> {
    cx.new(|cx| EntryDialog::new(props, window, cx))
}

macro_rules! open {
    ($cx:expr, $props:expr) => {{
        let ui: Ui = show($cx, (1400., 1000.), |window, cx| dialog($props, window, cx));
        ui.with($cx, |window, _| window.activate_window());
        ui.frame($cx);
        ui
    }};
}

fn draft(cx: &mut TestAppContext, ui: &Ui) -> Entry {
    let view = ui.view(cx);
    ui.with(cx, |_, cx| view.read(cx).draft().entry())
}

fn selected(cx: &mut TestAppContext, ui: &Ui) -> Option<usize> {
    let view = ui.view(cx);
    ui.with(cx, |_, cx| view.read(cx).fields().read(cx).selected())
}

fn give(cx: &mut TestAppContext, ui: &Ui, change: impl FnOnce(&mut EntryDialogProps)) {
    ui.change(cx, |dialog, window, cx| {
        let mut props = dialog.props().clone();
        change(&mut props);
        dialog.set_props(props, window, cx);
    });
}

/// The events other than the notes of a changed entry.
fn asked(cx: &mut TestAppContext, ui: &Ui) -> Vec<EntryDialogEvent> {
    ui.take(cx).into_iter().filter(|event| *event != EntryDialogEvent::Changed).collect()
}

/// Clicks the key of the field `field`.
fn click_field(cx: &mut TestAppContext, ui: &Ui, field: usize) {
    let view = ui.view(cx);
    ui.with(cx, |window, cx| {
        let fields = view.read(cx).fields().clone();
        let field = fields.read(cx).field(field).expect("the field").clone();
        let bounds =
            field.read(cx).key().read(cx).key_bounds(Slot::Key(MatrixPos::new(0, 0))).expect("the key");
        let position = bounds.center();
        let button = gpui_kit::MouseButton::Left;
        let modifiers = gpui_kit::Modifiers::default();
        let moved = gpui_kit::MouseMoveEvent { position, pressed_button: None, modifiers };
        window.dispatch_event(gpui_kit::InputEvent::to_platform_input(moved), cx);
        window.render_frame(cx);
        let down =
            gpui_kit::MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false };
        window.dispatch_event(gpui_kit::InputEvent::to_platform_input(down), cx);
        let up = gpui_kit::MouseUpEvent { button, position, modifiers, click_count: 1 };
        window.dispatch_event(gpui_kit::InputEvent::to_platform_input(up), cx);
    });
    ui.frame(cx);
    ui.frame(cx);
}

/// Picks `key` into the field `field` and finishes it.
fn pick(cx: &mut TestAppContext, ui: &Ui, field: usize, key: &str) {
    click_field(cx, ui, field);
    ui.press_id(cx, &format!("pick-{key}"));
    ui.press(cx, "enter");
    assert_eq!(selected(cx, ui), None);
}

#[gpui_kit::test]
fn a_picked_key_is_saved_with_the_index(cx: &mut TestAppContext) {
    let ui = open!(cx, props(combo()));
    assert_eq!(ui.label_of(cx, "combo-modal").as_deref(), Some("Combo - 3"));
    ui.press_id(cx, "combo-modal-save");
    assert_eq!(asked(cx, &ui), []);
    pick(cx, &ui, 4, "KC_B");
    ui.press_id(cx, "combo-modal-save");
    let written = Entry::Combo(ComboEntry { key1: code("KC_A"), output: code("KC_B"), ..Default::default() });
    assert_eq!(asked(cx, &ui), [EntryDialogEvent::Save { index: 3, entry: written }]);
}

#[gpui_kit::test]
fn escape_leaves_the_field_first_and_the_dialog_next(cx: &mut TestAppContext) {
    let ui = open!(cx, props(combo()));
    click_field(cx, &ui, 0);
    // Only the field and the picker are left.
    assert!(!ui.has(cx, "combo-modal-close"));
    assert!(!ui.has(cx, "combo-modal-save"));
    ui.press_id(cx, "pick-KC_Q");
    ui.press(cx, "escape");
    assert_eq!(selected(cx, &ui), None);
    assert_eq!(draft(cx, &ui), combo());
    assert_eq!(asked(cx, &ui), []);
    assert!(ui.has(cx, "combo-modal-save"));
    ui.press(cx, "escape");
    assert_eq!(asked(cx, &ui), [EntryDialogEvent::Close]);
}

#[gpui_kit::test]
fn the_close_button_and_the_backdrop_close(cx: &mut TestAppContext) {
    let ui = open!(cx, props(combo()));
    ui.press_id(cx, "combo-modal-close");
    assert_eq!(asked(cx, &ui), [EntryDialogEvent::Close]);
    ui.with(cx, |window, cx| {
        window.click_at(
            pipette_ui::components::child_id(&"combo-modal".into(), "backdrop"),
            point(px(5.), px(5.)),
            cx,
        );
    });
    ui.frame(cx);
    assert_eq!(asked(cx, &ui), [EntryDialogEvent::Close]);
}

#[gpui_kit::test]
fn a_key_override_is_switched_on_only_when_configured(cx: &mut TestAppContext) {
    let entry = key_override();
    let ui = open!(cx, props(key_override()));
    ui.press_id(cx, "ko-enabled");
    assert_eq!(draft(cx, &ui).enabled(), Some(false));
    pick(cx, &ui, 0, "KC_A");
    ui.press_id(cx, "ko-enabled");
    assert_eq!(draft(cx, &ui).enabled(), Some(true));
    ui.press_id(cx, "ko-modal-clear");
    assert_eq!(draft(cx, &ui).enabled(), Some(true));
    ui.press_id(cx, "ko-modal-clear");
    assert_eq!(draft(cx, &ui), entry);
}

#[gpui_kit::test]
fn revert_takes_two_presses_and_clear_disarms_it(cx: &mut TestAppContext) {
    let ui = open!(cx, props(combo()));
    pick(cx, &ui, 1, "KC_B");
    let edited = draft(cx, &ui);
    ui.press_id(cx, "combo-modal-revert");
    ui.press_id(cx, "combo-modal-clear");
    ui.press_id(cx, "combo-modal-revert");
    assert_eq!(draft(cx, &ui), edited);
    ui.press_id(cx, "combo-modal-revert");
    assert_eq!(draft(cx, &ui), combo());
}

#[gpui_kit::test]
fn the_tapping_term_follows_the_typing(cx: &mut TestAppContext) {
    let tap = TAP;
    let ui = open!(cx, props(Entry::TapDance(TAP)));
    ui.press_id(cx, "td-tapping-term");
    for (typed, term) in [("250", 250), ("20000", 10_000), ("7", 7)] {
        ui.press(cx, "secondary-a");
        ui.type_text(cx, typed);
        assert_eq!(draft(cx, &ui), Entry::TapDance(TapDanceEntry { tapping_term: term, ..tap }), "{typed}");
    }
    ui.press(cx, "secondary-a");
    ui.press(cx, "backspace");
    assert_eq!(draft(cx, &ui), Entry::TapDance(TapDanceEntry { tapping_term: 0, ..tap }));
    ui.press_id(cx, "td-modal-revert");
    ui.press_id(cx, "td-modal-revert");
    assert_eq!(draft(cx, &ui), Entry::TapDance(tap));
    let value = ui.find(cx, "td-tapping-term").value().map(str::to_owned);
    assert_eq!(value.as_deref(), Some("200"));
}

#[gpui_kit::test]
fn a_save_that_resets_the_keyboard_waits_for_the_unlock(cx: &mut TestAppContext) {
    let ui: Ui = show(cx, (1400., 1000.), |window, cx| {
        let locked = EntryDialogProps { unlocked: false, ..props(combo()) };
        dialog(locked, window, cx)
    });
    ui.change(cx, |dialog, window, cx| {
        let mut entry = dialog.draft().entry();
        entry.set_code(1, code("QK_BOOT"));
        dialog.load(entry, window, cx);
    });
    ui.take(cx);
    ui.press_id(cx, "combo-modal-save");
    assert_eq!(asked(cx, &ui), [EntryDialogEvent::UnlockRequired]);
    give(cx, &ui, |props| props.unlocked = true);
    let written = draft(cx, &ui);
    assert_eq!(asked(cx, &ui), [EntryDialogEvent::Save { index: 3, entry: written }]);
    // Once only.
    give(cx, &ui, |props| props.unlocked = false);
    give(cx, &ui, |props| props.unlocked = true);
    assert_eq!(asked(cx, &ui), []);
}

// Input kept over the change would be saved over it later.
#[gpui_kit::test]
fn an_entry_changed_outside_replaces_the_input(cx: &mut TestAppContext) {
    let ui = open!(cx, props(combo()));
    let outside = |key| Entry::Combo(ComboEntry { key1: code(key), ..Default::default() });
    give(cx, &ui, |props| props.entry = outside("KC_X"));
    assert_eq!(draft(cx, &ui), outside("KC_X"));
    pick(cx, &ui, 1, "KC_B");
    give(cx, &ui, |props| props.entry = outside("KC_Y"));
    assert_eq!(draft(cx, &ui), outside("KC_Y"));
    asked(cx, &ui);
    ui.press_id(cx, "combo-modal-save");
    assert_eq!(asked(cx, &ui), []);
    // Another entry starts afresh.
    pick(cx, &ui, 1, "KC_B");
    give(cx, &ui, |props| {
        props.index = 4;
        props.entry = outside("KC_Z");
    });
    assert_eq!(draft(cx, &ui), outside("KC_Z"));
}

#[gpui_kit::test]
fn what_is_typed_while_the_save_is_written_stays(cx: &mut TestAppContext) {
    let ui = open!(cx, props(combo()));
    pick(cx, &ui, 1, "KC_B");
    let written = draft(cx, &ui);
    asked(cx, &ui);
    ui.press_id(cx, "combo-modal-save");
    assert_eq!(asked(cx, &ui), [EntryDialogEvent::Save { index: 3, entry: written }]);
    pick(cx, &ui, 0, "KC_C");
    let typed = draft(cx, &ui);
    give(cx, &ui, |props| props.entry = written);
    assert_eq!(draft(cx, &ui), typed);
}

#[gpui_kit::test]
fn a_change_from_outside_gives_up_a_save_waiting_for_the_unlock(cx: &mut TestAppContext) {
    let ui = open!(cx, EntryDialogProps { unlocked: false, ..props(combo()) });
    ui.change(cx, |dialog, window, cx| {
        let mut entry = dialog.draft().entry();
        entry.set_code(1, code("QK_BOOT"));
        dialog.load(entry, window, cx);
    });
    asked(cx, &ui);
    ui.press_id(cx, "combo-modal-save");
    assert_eq!(asked(cx, &ui), [EntryDialogEvent::UnlockRequired]);
    give(cx, &ui, |props| props.entry = Entry::Combo(ComboEntry::default()));
    asked(cx, &ui);
    give(cx, &ui, |props| props.unlocked = true);
    assert_eq!(asked(cx, &ui), []);
}

#[gpui_kit::test]
fn a_selected_field_is_left_when_the_entry_is_followed(cx: &mut TestAppContext) {
    let ui = open!(cx, props(combo()));
    click_field(cx, &ui, 0);
    ui.advance(cx, Duration::from_millis(100));
    give(cx, &ui, |props| props.entry = Entry::Combo(ComboEntry::default()));
    assert_eq!(selected(cx, &ui), None);
    assert_eq!(draft(cx, &ui), Entry::Combo(ComboEntry::default()));
}

#[gpui_kit::test]
fn a_dialog_of_a_file_keeps_no_tap_dance_favorites(cx: &mut TestAppContext) {
    let ui: Ui = show(cx, (1400., 1000.), |window, cx| {
        let favorites = cx.new(|_| gpui_kit::EmptyView).into();
        let entry = Entry::AltRepeatKey(AltRepeatKeyEntry::default());
        dialog(EntryDialogProps { favorites: Some(favorites), ..props(entry) }, window, cx)
    });
    assert!(ui.has(cx, "ar-enabled"));
}

#[gpui_kit::test]
fn escape_closes_the_popover_alone(cx: &mut TestAppContext) {
    let ui = open!(cx, props(combo()));
    click_field(cx, &ui, 0);
    ui.advance(cx, Duration::from_millis(400));
    // The second click of a double click on the selected field.
    let view = ui.view(cx);
    ui.with(cx, |window, cx| {
        let fields = view.read(cx).fields().clone();
        let field = fields.read(cx).field(0).expect("the field").clone();
        let bounds =
            field.read(cx).key().read(cx).key_bounds(Slot::Key(MatrixPos::new(0, 0))).expect("the key");
        let position = bounds.center();
        let button = gpui_kit::MouseButton::Left;
        let modifiers = gpui_kit::Modifiers::default();
        for click_count in 1..=2 {
            let down =
                gpui_kit::MouseDownEvent { button, position, modifiers, click_count, first_mouse: false };
            window.dispatch_event(gpui_kit::InputEvent::to_platform_input(down), cx);
            let up = gpui_kit::MouseUpEvent { button, position, modifiers, click_count };
            window.dispatch_event(gpui_kit::InputEvent::to_platform_input(up), cx);
        }
    });
    ui.frame(cx);
    ui.frame(cx);
    assert!(ui.has(cx, "popover-search-input"));
    ui.press(cx, "escape");
    assert!(!ui.has(cx, "popover-search-input"));
    assert_eq!(selected(cx, &ui), Some(0));
    assert_eq!(asked(cx, &ui), []);
}
