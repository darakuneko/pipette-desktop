// SPDX-License-Identifier: GPL-2.0-or-later
//! The buttons under the picker's tabs (`use-keymap-tab-footer.tsx`): the
//! JSON editors, and the QMK settings and lighting dialogs, which are not built
//! yet, so their buttons take no click.

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{AnyElement, App, IntoElement, ParentElement as _, Styled as _, WeakEntity, div};
use pipette_keyboard_data::qmk_settings::QMK_SETTINGS_TABS;
use pipette_session::{Keyboard, Mode};

use super::dialogs::DialogRequest;
use super::picker_slot::PickerSlot;
use crate::components::{Button, ButtonVariant};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, TEXT_XS, space};
use crate::picker::Footer;
use crate::picker::entries::EntryKind;
use crate::theme::{ActivePalette as _, color::with_alpha};

#[derive(Clone, Copy)]
enum Action {
    Json(EntryKind),
    /// A dialog that is not built.
    Unbuilt,
}

#[derive(Clone, Copy)]
struct Entry {
    id: &'static str,
    label: &'static str,
    action: Action,
}

/// Whether the keyboard reports a setting of the QMK settings tab `name`.
fn has_settings(keyboard: &Keyboard, mode: Mode, name: &str) -> bool {
    mode == Mode::Device
        && QMK_SETTINGS_TABS
            .iter()
            .filter(|tab| tab.name == name)
            .any(|tab| tab.fields.iter().any(|f| keyboard.data.supported_qsids.contains(&f64::from(f.qsid))))
}

/// The buttons of each tab of this keyboard.
fn entries(keyboard: &Keyboard, mode: Mode) -> Vec<(&'static str, Entry)> {
    let capabilities = keyboard.capabilities(mode);
    let counts = keyboard.dynamic_counts;
    let json = |id, kind| Entry { id, label: "editor.tapDance.editJson", action: Action::Json(kind) };
    let settings = |id, label| Entry { id, label, action: Action::Unbuilt };
    let all = [
        (
            "tapDance",
            capabilities.tap_dance && counts.tap_dance > 0,
            json("tap-dance-json-editor-btn", EntryKind::TapDance),
        ),
        (
            "tapDance",
            has_settings(keyboard, mode, "Tap-Hold"),
            settings("tap-hold-settings-btn", "editor.keymap.tapHoldLabel"),
        ),
        (
            "system",
            has_settings(keyboard, mode, "Mouse keys"),
            settings("mouse-keys-settings-btn", "editor.keymap.mouseKeysLabel"),
        ),
        (
            "modifiers",
            has_settings(keyboard, mode, "Grave Escape"),
            settings("grave-escape-settings-btn", "editor.keymap.graveEscapeLabel"),
        ),
        (
            "modifiers",
            has_settings(keyboard, mode, "One Shot Keys"),
            settings("one-shot-keys-settings-btn", "editor.keymap.oneShotKeysLabel"),
        ),
        (
            "behavior",
            has_settings(keyboard, mode, "Magic"),
            settings("magic-settings-btn", "editor.keymap.magicLabel"),
        ),
        (
            "behavior",
            has_settings(keyboard, mode, "Auto Shift"),
            settings("auto-shift-settings-btn", "editor.keymap.autoShiftLabel"),
        ),
        (
            "macro",
            capabilities.macros && keyboard.data.macro_count > 0,
            json("macro-json-editor-btn", EntryKind::Macro),
        ),
        ("combo", capabilities.combo && counts.combo > 0, json("combo-json-editor-btn", EntryKind::Combo)),
        (
            "combo",
            has_settings(keyboard, mode, "Combo"),
            settings("combo-settings-btn", "common.configuration"),
        ),
        (
            "keyOverride",
            capabilities.key_override && counts.key_override > 0,
            json("ko-json-editor-btn", EntryKind::KeyOverride),
        ),
        (
            "altRepeatKey",
            capabilities.alt_repeat_key && counts.alt_repeat_key > 0,
            json("ark-json-editor-btn", EntryKind::AltRepeatKey),
        ),
        ("lighting", capabilities.lighting, settings("lighting-settings-btn", "common.configuration")),
    ];
    all.into_iter().filter_map(|(tab, shown, entry)| shown.then_some((tab, entry))).collect()
}

fn row(entries: &[Entry], owner: &WeakEntity<PickerSlot>, cx: &mut App) -> AnyElement {
    let palette = cx.palette();
    let label = div()
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .text_color(with_alpha(palette.content_secondary, 0.7))
        .child(cx.t("common.settingsLabel"));
    let buttons = entries.iter().map(|entry| {
        let button = Button::new(entry.id, cx.t(entry.label)).variant(ButtonVariant::FooterAction);
        match entry.action {
            Action::Unbuilt => button.disabled(true),
            Action::Json(kind) => {
                let owner = owner.clone();
                button.on_click(move |_, _, cx| {
                    owner.update(cx, |_, cx| cx.emit(DialogRequest::Json(kind))).ok();
                })
            }
        }
    });
    div().flex().items_center().gap(space(2.)).child(label).children(buttons).into_any_element()
}

/// The footer of each tab with buttons, for the picker.
pub(super) fn footers(
    keyboard: &Keyboard,
    mode: Mode,
    owner: WeakEntity<PickerSlot>,
) -> Rc<HashMap<&'static str, Footer>> {
    let mut tabs: HashMap<&'static str, Vec<Entry>> = HashMap::new();
    for (tab, entry) in entries(keyboard, mode) {
        tabs.entry(tab).or_default().push(entry);
    }
    let footers = tabs.into_iter().map(|(tab, entries)| {
        let owner = owner.clone();
        let footer: Footer = Rc::new(move |_, cx| row(&entries, &owner, cx));
        (tab, footer)
    });
    Rc::new(footers.collect())
}
