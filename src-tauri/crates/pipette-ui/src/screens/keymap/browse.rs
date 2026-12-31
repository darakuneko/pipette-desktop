// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved side of the picker's Keyboard tab (`useLayoutPicker.tsx`): the
//! stored keyboards, their saved layouts, and the layout or file shown to
//! pick keycodes from. Nothing of it is written to the keyboard.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{AppContext as _, Context, PathPromptOptions, SharedString, Window};
use pipette_js_json::Value;
use pipette_keyboard_data::vil_file::{VilFile, derive_layer_count, is_vil_file};
use pipette_keyboard_data::vil_protocol::vil_for_keyboard;
use pipette_keyboard_stores::{
    StoreContext, list_snapshots, list_stored_keyboards, load_snapshot, read_pipette_settings,
};
use pipette_layout::{
    EncoderPos, KeyboardDefinition, parse_definition_layout, parse_layout_labels, unpack_layout_options,
    visible_keys,
};
use pipette_session::{Keyboard, selectable_keys, sort_by_view_matrix};

use super::picker_slot::PickerSlot;
use crate::i18n::Translate as _;
use crate::keyboard::Slot;
use crate::picker::{EntryRow, KeymapPreview, StoredRow};
use crate::state::app_state;

/// What the Keyboard tab shows besides the connected keyboard.
#[derive(Default)]
pub(super) struct Browse {
    pub(super) stored: Arc<Vec<StoredRow>>,
    /// The stored keyboard whose layouts are listed.
    stored_uid: Option<String>,
    pub(super) entries: Arc<Vec<EntryRow>>,
    pub(super) loaded: Option<Loaded>,
    pub(super) error: Option<SharedString>,
    /// Whether the File source is shown, so its lists are kept up to date.
    files_shown: bool,
    /// Counts the requests, so that an older answer is dropped.
    request: u64,
    /// The syncs seen ([`crate::state::LayoutsModel::synced`]).
    synced: u64,
    /// Counts the changes, for the views to be given them.
    pub(super) revision: u64,
}

/// A saved layout or a file on screen.
pub(super) struct Loaded {
    pub(super) preview: KeymapPreview,
    uid: Option<String>,
    /// The zoom kept for that keyboard.
    pub(super) scale: Option<f64>,
}

/// The keymap of a `.pipette` file's text, read as the keycodes of the
/// keyboard on screen.
fn preview(text: &str, keyboard: &Keyboard) -> Result<(KeymapPreview, Option<String>), &'static str> {
    let failed = "error.loadFailed";
    let value = pipette_js_json::parse(text).map_err(|_| failed)?;
    if !is_vil_file(&value) {
        return Err(failed);
    }
    let file = VilFile::from_value(value).map_err(|_| failed)?;
    if file.is_v1() || file.definition().is_none() {
        return Err("error.vilV1NotSupported");
    }
    let (file, _) =
        vil_for_keyboard(&file, keyboard.data.vial_protocol, &keyboard.table).map_err(|_| failed)?;
    let definition = KeyboardDefinition::from_value(file.definition().cloned().ok_or(failed)?);
    let layout = parse_definition_layout(&definition).map_err(|_| failed)?.layout.ok_or(failed)?;
    let options = parse_layout_labels(definition.layout_labels());
    let number = |value: Option<&Value>| match value {
        Some(Value::Number(n)) => *n as i64,
        _ => 0,
    };
    let chosen = unpack_layout_options(number(file.get("layoutOptions")), &options);
    let keys: Arc<[_]> = visible_keys(&layout.keys, &chosen).into();
    let keymap = file.get("keymap").and_then(Value::as_object);
    let encoders = file.get("encoderLayout").and_then(Value::as_object);
    let layers = derive_layer_count(file.get("keymap").unwrap_or(&Value::Null)) as u32;
    let mut codes = HashMap::new();
    for layer in 0..layers {
        for slot in keys.iter().filter_map(Slot::of) {
            let code = match slot {
                Slot::Key(pos) => keymap.and_then(|m| m.get(&format!("{layer},{},{}", pos.row, pos.col))),
                Slot::Encoder(EncoderPos { index, direction, .. }) => {
                    encoders.and_then(|m| m.get(&format!("{layer},{index},{direction}")))
                }
            };
            codes.insert((layer, slot), number(code));
        }
    }
    let names: Vec<String> = file
        .layer_names()
        .map(|names| names.iter().map(|n| n.as_str().map(str::to_owned).unwrap_or_default()).collect())
        .unwrap_or_default();
    // A file has no View Matrix of its own here: its keys are in matrix order.
    let order = sort_by_view_matrix(&selectable_keys(&layout.keys, &chosen), None);
    let name = definition.name().map(str::to_owned).unwrap_or_else(|| "File".to_owned());
    let uid = file.uid();
    let preview = KeymapPreview {
        keys,
        codes: Arc::new(codes),
        layers,
        layer_names: Arc::new(names),
        name: Some(name.into()),
        order: order.into(),
    };
    Ok((preview, Some(uid).filter(|uid| !uid.is_empty())))
}

/// The keymap zoom a stored keyboard's settings keep.
fn saved_scale(stores: &StoreContext, uid: &str) -> Option<f64> {
    let file = read_pipette_settings(stores, uid).ok()?;
    let value = pipette_js_json::parse(file.content.as_deref()?).ok()?;
    match value.as_object()?.get("keymapScale") {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

impl PickerSlot {
    /// Runs `op` on the stores off the main thread; the answer is dropped when
    /// another request was made or the keyboard changed meanwhile.
    fn ask_stores<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        op: impl FnOnce(&StoreContext) -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let stores = app_state(cx).backend().services.stores.clone();
        let generation = app_state(cx).session.read(cx).snapshot().generation;
        let request = self.browse.request;
        let task = cx.background_spawn(async move { op(&stores) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let now = app_state(cx).session.read(cx).snapshot().generation;
                if this.browse.request == request && now == generation {
                    done(this, result, window, cx);
                }
            });
        })
        .detach();
    }

    /// Gives the views what changed.
    fn browsed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browse.revision += 1;
        self.follow(window, cx);
    }

    fn list_stored(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_stores(window, cx, list_stored_keyboards, |this, listed, window, cx| {
            match listed {
                Ok(list) => {
                    this.browse.stored = Arc::new(
                        list.into_iter()
                            .map(|k| {
                                let name = k.name.as_str().unwrap_or(&k.uid).to_owned();
                                StoredRow { uid: k.uid.into(), name: name.into() }
                            })
                            .collect(),
                    );
                }
                Err(err) => log::warn!("The stored keyboards could not be listed: {err}"),
            }
            this.browsed(window, cx);
        });
    }

    fn list_entries(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(uid) = self.browse.stored_uid.clone() else { return };
        self.ask_stores(
            window,
            cx,
            move |stores| list_snapshots(stores, &uid),
            |this, listed, window, cx| {
                match listed {
                    Ok(entries) => {
                        let text = |entry: &pipette_entry_store::Entry, key: &str| {
                            entry.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
                        };
                        this.browse.entries = Arc::new(
                            entries
                                .iter()
                                // The format before has no definition to draw.
                                .filter(
                                    |e| !matches!(e.get("vilVersion"), Some(Value::Number(n)) if *n == 1.),
                                )
                                .filter_map(|e| {
                                    let id = e.id()?.to_string_lossy().into_owned();
                                    Some(EntryRow {
                                        id: id.into(),
                                        label: text(e, "label").into(),
                                        saved_at: super::save_tab::date(&text(e, "savedAt")).into(),
                                    })
                                })
                                .collect(),
                        );
                    }
                    Err(err) => log::warn!("The saved layouts could not be listed: {err}"),
                }
                this.browsed(window, cx);
            },
        );
    }

    /// Shows the keymap of the text `read` gives, with the zoom its keyboard
    /// keeps; `read` and the parse run off the main thread.
    fn show_read(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        read: impl FnOnce(&StoreContext, &dyn Fn(&'static str)) -> Result<String, String> + Send + 'static,
    ) {
        let Some(keyboard) = app_state(cx).session.read(cx).snapshot().keyboard.clone() else { return };
        let steps = app_state(cx).layouts.read(cx).file_watcher();
        self.ask_stores(
            window,
            cx,
            move |stores| {
                let text = read(stores, &*steps).map_err(|err| {
                    log::warn!("The saved layout could not be read: {err}");
                    "error.loadFailed"
                })?;
                steps("parse");
                let (preview, uid) = preview(&text, &keyboard)?;
                let scale = uid.as_deref().and_then(|uid| saved_scale(stores, uid));
                Ok::<_, &'static str>(Loaded { preview, uid, scale })
            },
            |this, shown, window, cx| {
                match shown {
                    Ok(loaded) => {
                        this.browse.loaded = Some(loaded);
                        let editor = app_state(cx).editor.clone();
                        editor.update(cx, |editor, cx| editor.clear_picked(cx));
                    }
                    Err(key) => this.browse.error = Some(cx.t(key)),
                }
                this.browsed(window, cx);
            },
        );
    }

    fn drop_loaded(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browse.request += 1;
        if self.browse.loaded.take().is_some() {
            let editor = app_state(cx).editor.clone();
            editor.update(cx, |editor, cx| editor.clear_picked(cx));
        }
        self.browse.error = None;
        self.browsed(window, cx);
    }

    pub(super) fn show_files(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_loaded(window, cx);
        self.browse.files_shown = shown;
        self.browse.stored_uid = None;
        self.browse.entries = Arc::default();
        if shown {
            self.list_stored(window, cx);
        }
    }

    pub(super) fn open_stored(
        &mut self,
        uid: Option<&SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.browse.request += 1;
        self.browse.stored_uid = uid.map(ToString::to_string);
        self.browse.entries = Arc::default();
        self.browse.error = None;
        self.list_entries(window, cx);
        self.browsed(window, cx);
    }

    pub(super) fn load_entry(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(uid) = self.browse.stored_uid.clone() else { return };
        let id = id.to_string();
        self.browse.error = None;
        self.show_read(window, cx, move |stores, _| {
            load_snapshot(stores, &uid, &id).map_err(|e| e.to_string())
        });
    }

    pub(super) fn load_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browse.error = None;
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        let request = self.browse.request;
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.browse.request != request {
                    return;
                }
                let path = match chosen {
                    Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                    Ok(Err(err)) => Err(err.to_string()),
                    Err(err) => Err(err.to_string()),
                };
                match path {
                    Ok(Some(path)) => this.show_read(window, cx, move |_, steps| {
                        steps("read");
                        std::fs::read(&path)
                            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                            .map_err(|e| e.to_string())
                    }),
                    Ok(None) => {}
                    Err(err) => {
                        log::warn!("The file could not be chosen: {err}");
                        this.browse.error = Some(cx.t("error.loadFailed"));
                        this.browsed(window, cx);
                    }
                }
            });
        })
        .detach();
        self.browsed(window, cx);
    }

    pub(super) fn dismiss_error(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browse.error = None;
        self.browsed(window, cx);
    }

    pub(super) fn device_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_loaded(window, cx);
    }

    /// The zoom of the keyboard shown, kept in its settings.
    pub(super) fn set_loaded_scale(&mut self, scale: f64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(loaded) = &mut self.browse.loaded else { return };
        loaded.scale = Some(scale);
        if let Some(uid) = loaded.uid.clone() {
            let mut patch = pipette_js_json::Object::new();
            patch.insert("keymapScale", Value::Number(scale));
            let ticket = app_state(cx).session.read(cx).handle().patch_settings(&uid, patch);
            cx.background_spawn(async move {
                if let Ok(Err(err)) = ticket.await {
                    log::warn!("The keyboard's zoom could not be saved: {err}");
                }
            })
            .detach();
        }
        self.browsed(window, cx);
    }

    /// Lists again after a sync.
    pub(super) fn follow_synced(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let synced = app_state(cx).layouts.read(cx).synced();
        if synced == self.browse.synced {
            return;
        }
        self.browse.synced = synced;
        if self.browse.files_shown {
            self.list_stored(window, cx);
            self.list_entries(window, cx);
        }
    }
}
