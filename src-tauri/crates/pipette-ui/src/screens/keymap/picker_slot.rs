// SPDX-License-Identifier: GPL-2.0-or-later
//! The keycode picker below the keymap, joined to the editor: what the user
//! does in it goes to [`EditorModel`](crate::state::EditorModel). A picked
//! tile goes to the selected key; Ctrl or Shift clicks with nothing selected
//! pick tiles to paste. A key of the Keyboard tab goes to the selected key;
//! with nothing selected, or with Ctrl or Shift, it is picked to paste.

use std::collections::BTreeSet;
use std::sync::Arc;

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, TestSupportExt as _, Window, div,
};
use pipette_js_json::Value;
use pipette_session::{Keyboard, KeyboardSettings, ReloadHold, Snapshot};

use super::picker_props::Source;
use crate::keyboard::ClickModifiers;
use crate::picker::{DeviceRow, KeyboardTab, KeyboardTabEvent, Picker, PickerEvent};
use crate::state::{Selected, app_state};

pub(super) struct PickerSlot {
    joined: Option<Joined>,
    _subscriptions: Vec<Subscription>,
}

/// The views of one connection and what they were last given.
struct Joined {
    picker: Entity<Picker>,
    keyboard_tab: Entity<KeyboardTab>,
    generation: u64,
    given: Given,
    _subscriptions: [Subscription; 2],
}

/// What the views' data depends on, so that they are given it again only when
/// it changed.
struct Given {
    keyboard: Arc<Keyboard>,
    settings: Option<Arc<KeyboardSettings>>,
    selected: Option<Selected>,
    picked: BTreeSet<usize>,
    layer: u8,
    layout: String,
    labels: u64,
    scale: f64,
}

impl Given {
    fn same(&self, other: &Self) -> bool {
        let same_settings = match (&self.settings, &other.settings) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        Arc::ptr_eq(&self.keyboard, &other.keyboard)
            && same_settings
            && self.selected == other.selected
            && self.picked == other.picked
            && self.layer == other.layer
            && self.layout == other.layout
            && self.labels == other.labels
            && self.scale == other.scale
    }
}

impl PickerSlot {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = app_state(cx);
        let (session, editor, labels) = (state.session.clone(), state.editor.clone(), state.labels.clone());
        let subscriptions = vec![
            cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&editor, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&labels, window, |this, _, window, cx| this.follow(window, cx)),
        ];
        let mut this = Self { joined: None, _subscriptions: subscriptions };
        this.follow(window, cx);
        this
    }

    fn drop_views(&mut self, cx: &mut Context<Self>) {
        if let Some(joined) = self.joined.take() {
            joined.keyboard_tab.update(cx, |tab, cx| tab.set_shown(false, cx));
            cx.notify();
        }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = app_state(cx);
        let (session, editor, labels) = (state.session.clone(), state.editor.clone(), state.labels.clone());
        let config = state.config.clone();
        let snapshot: Arc<Snapshot> = Arc::clone(session.read(cx).snapshot());
        let (Some(keyboard), Some(mode)) = (snapshot.keyboard.clone(), snapshot.connection.mode()) else {
            self.drop_views(cx);
            return;
        };
        if self.joined.as_ref().is_some_and(|joined| joined.generation != snapshot.generation) {
            self.drop_views(cx);
        }
        let layout = snapshot.settings.as_ref().map_or_else(
            || editor.read(cx).local_layout().to_owned(),
            |s| s.prefs.keyboard_layout.to_string_lossy().into_owned(),
        );
        let pack = labels.update(cx, |labels, _| labels.pack(&layout));
        let edited = editor.read(cx);
        let given = Given {
            keyboard,
            settings: snapshot.settings.clone(),
            selected: edited.selected(),
            picked: edited.picked().collect(),
            layer: edited.layer(),
            layout,
            labels: labels.read(cx).revision(),
            scale: edited.keymap_scale(cx),
        };
        if self.joined.as_ref().is_some_and(|joined| joined.given.same(&given)) {
            return;
        }
        let config = config.read(cx);
        let source = Source {
            keyboard: &given.keyboard,
            mode,
            settings: given.settings.as_deref(),
            selected: given.selected,
            picked: &given.picked,
            labels: pack.as_deref(),
            scale: given.scale,
            default_view: config.text("defaultBasicViewType").unwrap_or("ansi"),
            default_split: config.text("defaultSplitKeyMode").unwrap_or("split"),
        };
        let device = snapshot.connection.device().map(|device| DeviceRow {
            id: device.path.to_string_lossy().into_owned().into(),
            name: device.info.product_name.clone().into(),
            connected: true,
        });
        let (mut picker_props, tab_props) = (source.picker(given.layer), source.keyboard_tab(device));
        match &mut self.joined {
            Some(joined) => {
                picker_props.keyboard_tab = Some(joined.keyboard_tab.clone().into());
                joined.picker.update(cx, |picker, cx| picker.set_props(picker_props, cx));
                joined.keyboard_tab.update(cx, |tab, cx| tab.set_props(tab_props, window, cx));
                joined.given = given;
            }
            None => {
                let keyboard_tab = cx.new(|cx| KeyboardTab::new(tab_props, window, cx));
                picker_props.keyboard_tab = Some(keyboard_tab.clone().into());
                let picker = cx.new(|cx| Picker::new("picker", picker_props, window, cx));
                // What is still open when the picker goes, which it can no
                // longer send.
                let tab = keyboard_tab.downgrade();
                Picker::report_release(&picker, cx, move |event, cx| match event {
                    PickerEvent::ReorderModeChanged(on) => hold_reorder(on, cx),
                    PickerEvent::KeyboardTabShown(shown) => {
                        tab.update(cx, |tab, cx| tab.set_shown(shown, cx)).ok();
                    }
                    _ => {}
                });
                let subscriptions = [
                    cx.subscribe(&picker, |this, _, event: &PickerEvent, cx| this.picker_event(event, cx)),
                    cx.subscribe(&keyboard_tab, |this, _, event: &KeyboardTabEvent, cx| {
                        this.tab_event(event, cx);
                    }),
                ];
                self.joined = Some(Joined {
                    picker,
                    keyboard_tab,
                    generation: snapshot.generation,
                    given,
                    _subscriptions: subscriptions,
                });
            }
        }
        cx.notify();
    }

    fn picker_event(&mut self, event: &PickerEvent, cx: &mut Context<Self>) {
        let Some(joined) = &self.joined else { return };
        let editor = app_state(cx).editor.clone();
        match event {
            PickerEvent::Picked(keycode) => {
                let code = joined.given.keyboard.table.deserialize(&keycode.qmk_id);
                if let Ok(code) = u16::try_from(code) {
                    editor.update(cx, |editor, cx| editor.assign(code, cx));
                }
            }
            &PickerEvent::MultiSelect { index, ctrl, shift, ref numbers, .. } => {
                let modifiers = ClickModifiers { shift, ctrl };
                let order = keycodes(numbers);
                editor.update(cx, |editor, cx| editor.picked_click(index, &order, modifiers, cx));
            }
            PickerEvent::Background => editor.update(cx, |editor, cx| editor.deselect(cx)),
            PickerEvent::TabChanged => editor.update(cx, |editor, cx| editor.clear_picked(cx)),
            &PickerEvent::KeyboardTabShown(shown) => {
                joined.keyboard_tab.update(cx, |tab, cx| tab.set_shown(shown, cx));
            }
            PickerEvent::ViewChanged(view) => {
                let value = Value::from(view.id());
                editor.update(cx, |editor, cx| editor.save_setting("basicViewType", value, cx));
            }
            PickerEvent::TabOrderChanged(order) => {
                let value = order.as_ref().map_or(Value::Null, |order| {
                    Value::Array(order.iter().map(|id| Value::from(id.as_str())).collect())
                });
                editor.update(cx, |editor, cx| editor.save_setting("keycodeTabOrder", value, cx));
            }
            &PickerEvent::ReorderModeChanged(on) => hold_reorder(on, cx),
            // A double click has already assigned with its clicks, and the
            // entry editors are not joined here.
            PickerEvent::DoublePicked(_)
            | PickerEvent::Confirm
            | PickerEvent::Close
            | PickerEvent::OpenEntry { .. } => {}
        }
    }

    fn tab_event(&mut self, event: &KeyboardTabEvent, cx: &mut Context<Self>) {
        let editor = app_state(cx).editor.clone();
        match *event {
            KeyboardTabEvent::KeyClicked { code, index, ctrl, shift, ref numbers } => {
                let pick = ctrl || shift || editor.read(cx).selected().is_none();
                match (index.filter(|_| pick), u16::try_from(code)) {
                    (Some(index), _) => {
                        let modifiers = ClickModifiers { shift, ctrl };
                        let order = keycodes(numbers);
                        editor.update(cx, |editor, cx| editor.picked_click(index, &order, modifiers, cx));
                    }
                    (None, Ok(code)) if !ctrl && !shift => {
                        editor.update(cx, |editor, cx| editor.assign(code, cx));
                    }
                    (None, _) => {}
                }
            }
            KeyboardTabEvent::LayerChanged => editor.update(cx, |editor, cx| editor.clear_picked(cx)),
            KeyboardTabEvent::ScaleBy(by) => editor.update(cx, |editor, cx| {
                let scale = editor.keymap_scale(cx);
                editor.set_keymap_scale(scale + by, cx);
            }),
            // Only the connected keyboard is offered: other devices and saved
            // files are not read.
            _ => {}
        }
    }
}

/// Keeps a synced tab order from replacing the one being arranged.
fn hold_reorder(on: bool, cx: &mut gpui_kit::App) {
    let session = app_state(cx).session.read(cx).handle().clone();
    session.set_reload_hold(ReloadHold::KeycodeTabOrder, on);
}

fn keycodes(numbers: &[i64]) -> Vec<u16> {
    numbers.iter().map(|&code| u16::try_from(code).unwrap_or(0)).collect()
}

impl Render for PickerSlot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("picker-slot")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .children(self.joined.as_ref().map(|joined| joined.picker.clone()))
    }
}
