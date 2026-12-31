// SPDX-License-Identifier: GPL-2.0-or-later
//! The keycode picker below the keymap, joined to the editor: what the user
//! does in it goes to [`EditorModel`](crate::state::EditorModel). A picked
//! tile goes to the selected key; Ctrl or Shift clicks with nothing selected
//! pick tiles to paste. A key of the Keyboard tab goes to the selected key;
//! with nothing selected, or with Ctrl or Shift, it is picked to paste.

use std::collections::BTreeSet;
use std::sync::Arc;

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, TestSupportExt as _, Window, div,
};
use pipette_js_json::Value;
use pipette_keycodes::{get_tap_dance_index, is_tap_dance_keycode};
use pipette_session::{Device, Keyboard, KeyboardSettings, ReloadHold, Snapshot};

use super::browse::Browse;
use super::dialogs::DialogRequest;
use super::footers::footers;
use super::picker_props::Source;
use crate::keyboard::ClickModifiers;
use crate::picker::entries::EntryKind;
use crate::picker::{DeviceRow, KeyboardTab, KeyboardTabEvent, Picker, PickerEvent};
use crate::state::{Selected, app_state};

pub(super) struct PickerSlot {
    joined: Option<Joined>,
    pub(super) browse: Browse,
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
    browsed: u64,
    /// The keymap on screen is a pack's simulation: nothing is picked.
    read_only: bool,
    devices: Arc<Vec<Device>>,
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
            && self.browsed == other.browsed
            && self.read_only == other.read_only
            && Arc::ptr_eq(&self.devices, &other.devices)
    }
}

impl EventEmitter<DialogRequest> for PickerSlot {}

impl PickerSlot {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = app_state(cx);
        let (session, editor, labels) = (state.session.clone(), state.editor.clone(), state.labels.clone());
        let layouts = state.layouts.clone();
        let subscriptions = vec![
            cx.observe_in(&layouts, window, |this, _, window, cx| this.follow_synced(window, cx)),
            cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&editor, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&labels, window, |this, _, window, cx| this.follow(window, cx)),
        ];
        let mut this = Self { joined: None, browse: Browse::default(), _subscriptions: subscriptions };
        this.follow(window, cx);
        this
    }

    fn drop_views(&mut self, cx: &mut Context<Self>) {
        // What was browsed belonged to the keyboard before.
        self.browse = Browse::default();
        if let Some(joined) = self.joined.take() {
            joined.keyboard_tab.update(cx, |tab, cx| tab.set_shown(false, cx));
            // The tab's last word is not heard once its views are gone.
            follow_devices(false, cx);
            cx.notify();
        }
    }

    pub(super) fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            settings: edited.settings(cx),
            selected: edited.selected(),
            picked: edited.picked().collect(),
            layer: edited.layer(),
            layout,
            labels: labels.read(cx).revision(),
            scale: edited.keymap_scale(cx),
            browsed: self.browse.revision,
            read_only: edited.pack_read_only(),
            devices: Arc::clone(&snapshot.devices),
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
        let devices = device_rows(&snapshot);
        let (mut picker_props, mut tab_props) = (source.picker(given.layer), source.keyboard_tab(devices));
        picker_props.footers = footers(&given.keyboard, mode, cx.entity().downgrade());
        picker_props.multi_select &= !given.read_only;
        let browse = &self.browse;
        tab_props.probe = browse.probe;
        tab_props.stored = browse.stored.clone();
        tab_props.entries = browse.entries.clone();
        tab_props.load_error = browse.error.clone();
        tab_props.loaded = browse.loaded.as_ref().map(|loaded| loaded.preview.clone());
        tab_props.loaded_scale = browse.loaded.as_ref().and_then(|loaded| loaded.scale);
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
                    cx.subscribe_in(
                        &keyboard_tab,
                        window,
                        |this, _, event: &KeyboardTabEvent, window, cx| {
                            this.tab_event(event, window, cx);
                        },
                    ),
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
        let picks = matches!(event, PickerEvent::Picked(_) | PickerEvent::MultiSelect { .. });
        if picks && editor.read(cx).pack_read_only() {
            return;
        }
        match event {
            PickerEvent::Picked(keycode) => {
                let table = &joined.given.keyboard.table;
                let code = table.deserialize(&keycode.qmk_id);
                // With nothing selected, a macro or tap dance tile opens its
                // editor.
                if editor.read(cx).selected().is_none() {
                    editor.update(cx, |editor, cx| editor.clear_picked(cx));
                    if is_tap_dance_keycode(code) {
                        let index = usize::try_from(get_tap_dance_index(code)).unwrap_or(usize::MAX);
                        cx.emit(DialogRequest::Entry(EntryKind::TapDance, index));
                    } else if let Some(index) = table.macro_index(code) {
                        cx.emit(DialogRequest::Entry(EntryKind::Macro, index as usize));
                    }
                } else if let Ok(code) = u16::try_from(code) {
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
            &PickerEvent::OpenEntry { kind, index } => cx.emit(DialogRequest::Entry(kind, index)),
            // A double click has already assigned with its clicks.
            PickerEvent::DoublePicked(_) | PickerEvent::Confirm | PickerEvent::Close => {}
        }
    }

    fn tab_event(&mut self, event: &KeyboardTabEvent, window: &mut Window, cx: &mut Context<Self>) {
        let editor = app_state(cx).editor.clone();
        match *event {
            KeyboardTabEvent::ShowFiles => self.show_files(true, window, cx),
            KeyboardTabEvent::ShowDevices => self.show_files(false, window, cx),
            KeyboardTabEvent::SelectDevice(ref id) => self.device_chosen(id, window, cx),
            KeyboardTabEvent::OpenStored(ref uid) => self.open_stored(Some(uid), window, cx),
            KeyboardTabEvent::CloseStored => self.open_stored(None, window, cx),
            KeyboardTabEvent::LoadEntry(ref id) => self.load_entry(id, window, cx),
            KeyboardTabEvent::LoadFile => self.load_file(window, cx),
            KeyboardTabEvent::DismissError => self.dismiss_error(window, cx),
            KeyboardTabEvent::LoadedScale(scale) => self.set_loaded_scale(scale, window, cx),
            KeyboardTabEvent::KeyClicked { .. } if editor.read(cx).pack_read_only() => {}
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
            KeyboardTabEvent::DeviceListShown(shown) => follow_devices(shown, cx),
        }
    }
}

/// Has the session read the device list again and again, for a list on screen.
fn follow_devices(on: bool, cx: &mut gpui_kit::App) {
    app_state(cx).session.read(cx).handle().set_device_list_active(on);
}

/// The id a row of the device list has for `device`.
pub(super) fn device_key(device: &Device) -> SharedString {
    device.path.to_string_lossy().into_owned().into()
}

/// Whether `device` is the keyboard on screen.
pub(super) fn is_connected(snapshot: &Snapshot, device: &Device) -> bool {
    snapshot.connection.device().is_some_and(|open| {
        open.path == device.path
            && open.info.vendor_id == device.info.vendor_id
            && open.info.product_id == device.info.product_id
            && open.info.serial_number == device.info.serial_number
    })
}

fn device_rows(snapshot: &Snapshot) -> Vec<DeviceRow> {
    snapshot
        .devices
        .iter()
        .map(|device| {
            let info = &device.info;
            let name = if info.product_name.is_empty() {
                format!("{:x}:{:x}", info.vendor_id, info.product_id)
            } else {
                info.product_name.clone()
            };
            DeviceRow { id: device_key(device), name: name.into(), connected: is_connected(snapshot, device) }
        })
        .collect()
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
