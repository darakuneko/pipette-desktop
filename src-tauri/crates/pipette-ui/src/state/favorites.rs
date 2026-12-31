// SPDX-License-Identifier: GPL-2.0-or-later
//! The favorites of one kind of entry, beside the dialog that edits one
//! (`useFavoriteStore.ts`, `use-favorite-entries.ts`): save the edited entry,
//! give a saved one to the dialog, rename, delete, export and import. A saved
//! entry only ever reaches the dialog's draft, never the keyboard. The store
//! and the files are read and written off the window's thread.

use crate::state::pending_writes;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, PathPromptOptions, Subscription};
use pipette_fs::write_user_file;
use pipette_js_json::Value;
use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::entries::{
    alt_repeat_key_entry, alt_repeat_key_value, combo_entry, combo_value, key_override_entry,
    key_override_value, tap_dance_entry, tap_dance_value,
};
use pipette_keyboard_data::favorite_data::{is_favorite_data_file, is_valid_fav_data};
use pipette_keyboard_data::favorite_transfer::{
    ExportFile, build_current_favorite_export, build_favorite_export, favorite_body,
    favorite_data_for_current, plan_favorite_import, read_favorite_export_file,
};
use pipette_keyboard_data::macros::{macro_actions_to_value, normalize_macro_actions, parse_macro_input};
use pipette_keyboard_stores::{
    FavoriteType, StoreContext, delete_favorite, import_favorites, list_favorites, load_favorite,
    read_favorites_for_export, rename_favorite, save_favorite,
};
use pipette_keycodes::KeycodeTable;

use super::hub::favorites::{FALLBACK_VIAL_PROTOCOL, HubRows, link_of};
use super::hub::replace::HubLink;
use super::hub::{self, HubModel};
use super::{FileWatcher, LayoutsModel, app_state};
use crate::editors::model::Entry;

/// A saved favorite as listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Favorite {
    pub id: String,
    pub label: String,
    /// The `savedAt` text of the store.
    pub saved_at: String,
    /// Its post on the Hub.
    pub link: Option<HubLink>,
}

/// What the dialog edits, as a favorite holds it.
#[derive(Clone, Debug, PartialEq)]
pub enum FavoriteValue {
    Entry(Entry),
    Macro(Vec<MacroAction>),
}

/// A saved or imported favorite to put into the dialog's draft.
pub struct Loaded(pub FavoriteValue);

pub struct FavoritesModel {
    ty: FavoriteType,
    stores: StoreContext,
    files: FileWatcher,
    /// The keyboard the dialog edits: its keycodes and its protocol.
    table: Arc<KeycodeTable>,
    vial_protocol: i32,
    /// What Save and Export take; `None` while the draft is not one to keep.
    current: Option<FavoriteValue>,
    /// Which draft the dialog shows: what was asked for another one is not
    /// given to it.
    target: usize,
    entries: Arc<[Favorite]>,
    /// Counts the list requests, so that an older answer is dropped.
    listing: u64,
    saving: bool,
    /// An export or import is on its way.
    transferring: bool,
    error: Option<&'static str>,
    /// Entries imported and skipped by the last import.
    imported: Option<(usize, usize)>,
    /// Count the saves, and the exports and imports of the edited entry, that
    /// went through.
    saved: u64,
    exported_current: u64,
    imported_current: u64,
    synced: u64,
    hub: Entity<HubModel>,
    /// The Hub's last change of the favorites that was read.
    posted: u64,
    _observe: [Subscription; 2],
}

impl EventEmitter<Loaded> for FavoritesModel {}

fn kind_of(value: &FavoriteValue) -> FavoriteType {
    match value {
        FavoriteValue::Entry(Entry::TapDance(_)) => FavoriteType::TapDance,
        FavoriteValue::Entry(Entry::Combo(_)) => FavoriteType::Combo,
        FavoriteValue::Entry(Entry::KeyOverride(_)) => FavoriteType::KeyOverride,
        FavoriteValue::Entry(Entry::AltRepeatKey(_)) => FavoriteType::AltRepeatKey,
        FavoriteValue::Macro(_) => FavoriteType::Macro,
    }
}

/// The value of `data`, the data of a `ty` favorite, on a keyboard of `table`;
/// `None` when it is not one, or names a key the keyboard has not.
fn value_of(ty: FavoriteType, data: &Value, table: &KeycodeTable, protocol: i32) -> Option<FavoriteValue> {
    if !is_valid_fav_data(ty, data) {
        return None;
    }
    let entry = match ty {
        FavoriteType::Macro => {
            let text = pipette_js_json::stringify(data);
            return parse_macro_input(&text, protocol, table).map(FavoriteValue::Macro);
        }
        FavoriteType::TapDance => tap_dance_entry(data, table).ok()?.map(Entry::TapDance),
        FavoriteType::Combo => combo_entry(data, table).ok()?.map(Entry::Combo),
        FavoriteType::KeyOverride => key_override_entry(data, table).ok()?.map(Entry::KeyOverride),
        FavoriteType::AltRepeatKey => alt_repeat_key_entry(data, table).ok()?.map(Entry::AltRepeatKey),
    };
    entry.map(FavoriteValue::Entry)
}

fn listed(stores: &StoreContext, ty: FavoriteType) -> Option<Vec<Favorite>> {
    let entries = list_favorites(stores, ty)
        .inspect_err(|err| log::warn!("The favorites could not be listed: {err}"))
        .ok()?;
    let favorite = |entry: &pipette_entry_store::Entry| {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        Some(Favorite {
            id: entry.id()?.to_string_lossy().into_owned(),
            label: text("label"),
            saved_at: text("savedAt"),
            link: link_of(entry),
        })
    };
    Some(entries.iter().filter_map(favorite).collect())
}

fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// Where a file dialog starts.
fn start_dir() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

impl FavoritesModel {
    pub fn new(ty: FavoriteType, table: Arc<KeycodeTable>, vial_protocol: i32, cx: &mut App) -> Entity<Self> {
        let state = app_state(cx);
        let layouts = state.layouts.clone();
        let stores = state.backend().services.stores.clone();
        let hub = hub::model(cx);
        cx.new(|cx| {
            let files = layouts.read(cx).file_watcher();
            let synced = layouts.read(cx).favorites_synced();
            let observe = [cx.observe(&layouts, Self::follow_sync), cx.observe(&hub, Self::follow_hub)];
            let posted = hub.read(cx).favorites_changed();
            let mut model = Self {
                ty,
                stores,
                files,
                table,
                vial_protocol,
                current: None,
                target: 0,
                entries: Arc::default(),
                listing: 0,
                saving: false,
                transferring: false,
                error: None,
                imported: None,
                saved: 0,
                exported_current: 0,
                imported_current: 0,
                synced,
                hub,
                posted,
                _observe: observe,
            };
            model.refresh(cx);
            model
        })
    }

    pub fn entries(&self) -> &Arc<[Favorite]> {
        &self.entries
    }

    pub fn saving(&self) -> bool {
        self.saving
    }

    pub fn transferring(&self) -> bool {
        self.transferring
    }

    pub fn error(&self) -> Option<&'static str> {
        self.error
    }

    pub fn imported(&self) -> Option<(usize, usize)> {
        self.imported
    }

    pub fn saved(&self) -> u64 {
        self.saved
    }

    pub fn exported_current(&self) -> u64 {
        self.exported_current
    }

    pub fn imported_current(&self) -> u64 {
        self.imported_current
    }

    pub fn can_save(&self) -> bool {
        self.current.is_some()
    }

    /// Takes the edited entry of the dialog, `None` while it is not one to
    /// keep.
    pub fn set_current(&mut self, current: Option<FavoriteValue>, cx: &mut Context<Self>) {
        let current = current.filter(|value| kind_of(value) == self.ty);
        if self.current != current {
            self.current = current;
            cx.notify();
        }
    }

    /// The dialog shows the draft `target`, as another macro.
    pub fn set_target(&mut self, target: usize) {
        self.target = target;
    }

    fn follow_sync(&mut self, layouts: Entity<LayoutsModel>, cx: &mut Context<Self>) {
        let synced = layouts.read(cx).favorites_synced();
        if synced != self.synced {
            self.synced = synced;
            self.refresh(cx);
        }
    }

    /// An action on a post ended, or what the rows show of the Hub changed.
    fn follow_hub(&mut self, hub: Entity<HubModel>, cx: &mut Context<Self>) {
        let posted = hub.read(cx).favorites_changed();
        if posted != self.posted {
            self.posted = posted;
            self.refresh(cx);
        }
        cx.notify();
    }

    /// What the rows show of the Hub, if anything.
    pub fn hub_rows(&self, cx: &App) -> Option<HubRows> {
        self.hub.read(cx).favorite_rows(cx)
    }

    /// The Vial protocol of the keyboard the dialog edits.
    pub fn vial_protocol(&self) -> u32 {
        u32::try_from(self.vial_protocol).unwrap_or(FALLBACK_VIAL_PROTOCOL)
    }

    pub fn ty(&self) -> FavoriteType {
        self.ty
    }

    pub fn hub(&self) -> Entity<HubModel> {
        self.hub.clone()
    }

    /// Runs `op` on the stores off the main thread.
    fn store<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        op: impl FnOnce(&StoreContext) -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let stores = self.stores.clone();
        let task = pending_writes(cx).spawn(cx.background_executor(), async move { op(&stores) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| done(this, result, cx));
        })
        .detach();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.listing += 1;
        let (request, ty) = (self.listing, self.ty);
        self.store(
            cx,
            move |stores| listed(stores, ty),
            move |this, entries, cx| {
                if this.listing == request
                    && let Some(entries) = entries
                {
                    this.entries = entries.into();
                    cx.notify();
                }
            },
        );
    }

    fn fail(&mut self, key: &'static str, err: &dyn std::fmt::Display, cx: &mut Context<Self>) {
        log::error!("A favorite operation failed: {err}");
        self.error = Some(key);
        cx.notify();
    }

    fn body(&self, value: &FavoriteValue) -> String {
        let data = match value {
            FavoriteValue::Entry(Entry::TapDance(e)) => tap_dance_value(e),
            FavoriteValue::Entry(Entry::Combo(e)) => combo_value(e),
            FavoriteValue::Entry(Entry::KeyOverride(e)) => key_override_value(e),
            FavoriteValue::Entry(Entry::AltRepeatKey(e)) => alt_repeat_key_value(e),
            FavoriteValue::Macro(actions) => {
                macro_actions_to_value(&normalize_macro_actions(actions), &self.table)
            }
        };
        favorite_body(self.ty, &data)
    }

    /// Saves the edited entry as `label`.
    pub fn save(&mut self, label: &str, cx: &mut Context<Self>) {
        let label = label.trim().to_owned();
        let Some(current) = &self.current else { return };
        if self.saving || label.is_empty() {
            return;
        }
        let (body, ty) = (self.body(current), self.ty);
        self.saving = true;
        self.error = None;
        self.store(
            cx,
            move |stores| save_favorite(stores, ty, &body, &label).map(drop),
            |this, result, cx| {
                this.saving = false;
                match result {
                    Ok(()) => this.saved += 1,
                    Err(err) => this.fail("favoriteStore.saveFailed", &err, cx),
                }
                this.refresh(cx);
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Reads the saved favorite `id` and gives it to the dialog.
    pub fn load(&mut self, id: &str, cx: &mut Context<Self>) {
        let (id, ty) = (id.to_owned(), self.ty);
        let (table, protocol) = (Arc::clone(&self.table), self.vial_protocol);
        let target = self.target;
        self.error = None;
        self.store(
            cx,
            move |stores| -> Result<FavoriteValue, String> {
                let text = load_favorite(stores, ty, &id).map_err(|e| e.to_string())?;
                let file = pipette_js_json::parse(&text).map_err(|e| e.to_string())?;
                let data = file.as_object().filter(|_| is_favorite_data_file(&file, ty));
                let data = data.and_then(|o| o.get("data")).ok_or("not a favorite of this kind")?;
                value_of(ty, data, &table, protocol).ok_or_else(|| "keys the keyboard has not".into())
            },
            move |this, value, cx| match value {
                Ok(value) if this.target == target => cx.emit(Loaded(value)),
                Ok(_) => {}
                Err(err) => this.fail("favoriteStore.loadFailed", &err, cx),
            },
        );
        cx.notify();
    }

    /// Gives the favorite `id` the label `label`, and its public post with
    /// it.
    pub fn rename(&mut self, id: &str, label: &str, cx: &mut Context<Self>) {
        let (id, label, ty) = (id.to_owned(), label.to_owned(), self.ty);
        let post = self.entries.iter().find(|entry| entry.id == id).and_then(|entry| match &entry.link {
            Some(HubLink::Public(post)) => Some(post.clone()),
            _ => None,
        });
        self.error = None;
        let (renamed, to) = (id.clone(), label.clone());
        self.store(
            cx,
            move |stores| rename_favorite(stores, ty, &renamed, &to),
            move |this, result, cx| {
                match result {
                    Ok(()) => {
                        if let Some(post) = &post {
                            this.hub.update(cx, |hub, cx| hub.rename_favorite_post(&id, post, &label, cx));
                        }
                    }
                    Err(err) => this.fail("favoriteStore.saveFailed", &err, cx),
                }
                this.refresh(cx);
            },
        );
    }

    pub fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        let (id, ty) = (id.to_owned(), self.ty);
        self.error = None;
        self.store(
            cx,
            move |stores| delete_favorite(stores, ty, &id),
            |this, result, cx| {
                if let Err(err) = result {
                    this.fail("favoriteStore.saveFailed", &err, cx);
                }
                this.refresh(cx);
            },
        );
    }

    // ---------- Files ----------

    /// Exports the edited entry.
    pub fn export_current(&mut self, cx: &mut Context<Self>) {
        let Some(current) = &self.current else { return };
        let (body, ty, protocol) = (self.body(current), self.ty, f64::from(self.vial_protocol));
        self.export(cx, true, move |_| {
            build_current_favorite_export(ty, protocol, &body, now_ms()).map_err(|e| e.to_string())
        });
    }

    /// Exports the saved favorite `id`, or all of them.
    pub fn export_saved(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let (ty, protocol) = (self.ty, f64::from(self.vial_protocol));
        self.export(cx, false, move |stores| {
            let bodies = read_favorites_for_export(stores, ty, id.as_deref()).map_err(|e| e.to_string())?;
            build_favorite_export(ty, protocol, &bodies, id.is_some(), now_ms()).map_err(|e| e.to_string())
        });
    }

    /// Makes an export file off the main thread and writes it where the user
    /// chooses.
    fn export(
        &mut self,
        cx: &mut Context<Self>,
        current: bool,
        build: impl FnOnce(&StoreContext) -> Result<ExportFile, String> + Send + 'static,
    ) {
        if self.transferring {
            return;
        }
        self.transferring = true;
        self.error = None;
        let stores = self.stores.clone();
        let files = Arc::clone(&self.files);
        let writes = pending_writes(cx);
        cx.spawn(async move |this, cx| {
            let built = cx.background_spawn(async move { build(&stores) }).await;
            let written = match built {
                Ok(file) => {
                    let chosen =
                        cx.update(|cx| cx.prompt_for_new_path(&start_dir(), Some(&file.default_filename)));
                    match chosen.await {
                        // The dialog has asked before a file that exists is taken.
                        Ok(Ok(Some(path))) => {
                            let write = move || {
                                files("write");
                                write_user_file(&path, file.content.as_bytes())
                                    .map(|()| true)
                                    .map_err(|e| e.to_string())
                            };
                            writes.spawn(cx.background_executor(), async move { write() }).await
                        }
                        Ok(Ok(None)) => Ok(false),
                        Ok(Err(err)) => Err(err.to_string()),
                        Err(err) => Err(err.to_string()),
                    }
                }
                Err(err) => Err(err),
            };
            let _ = this.update(cx, |this, cx| {
                this.transferring = false;
                match written {
                    Ok(true) if current => this.exported_current += 1,
                    Ok(_) => {}
                    Err(err) => this.fail("favoriteStore.exportFailed", &err, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Asks for an export file and runs `work` on its text off the main
    /// thread; `done` gets `None` when the dialog was closed without a file.
    fn open<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&StoreContext, &str) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<Option<T>, String>, &mut Context<Self>) + 'static,
    ) {
        if self.transferring {
            return;
        }
        self.transferring = true;
        self.error = None;
        let stores = self.stores.clone();
        let files = Arc::clone(&self.files);
        let writes = pending_writes(cx);
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(err)) => Err(err.to_string()),
                Err(err) => Err(err.to_string()),
            };
            let result = match path {
                Ok(Some(path)) => {
                    let read = move || {
                        files("read");
                        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                        work(&stores, &String::from_utf8_lossy(&bytes)).map(Some)
                    };
                    writes.spawn(cx.background_executor(), async move { read() }).await
                }
                Ok(None) => Ok(None),
                Err(err) => Err(err),
            };
            let _ = this.update(cx, |this, cx| {
                this.transferring = false;
                done(this, result, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Puts the first favorite of this kind of a chosen export file into the
    /// dialog.
    pub fn import_current(&mut self, cx: &mut Context<Self>) {
        let (ty, protocol) = (self.ty, self.vial_protocol);
        let table = Arc::clone(&self.table);
        let target = self.target;
        self.open(
            cx,
            move |_, raw| {
                let file = read_favorite_export_file(raw).map_err(|e| e.to_string())?;
                let data = favorite_data_for_current(ty, &file).map_err(|e| e.to_string())?;
                value_of(ty, &data, &table, protocol).ok_or_else(|| "keys the keyboard has not".into())
            },
            move |this, value, cx| match value {
                Ok(Some(value)) if this.target == target => {
                    this.imported_current += 1;
                    cx.emit(Loaded(value));
                }
                Ok(_) => {}
                Err(err) => this.fail("favoriteStore.importFailed", &err, cx),
            },
        );
    }

    /// Saves every favorite of a chosen export file, of whatever kinds.
    pub fn import_all(&mut self, cx: &mut Context<Self>) {
        if self.transferring {
            return;
        }
        self.imported = None;
        self.open(
            cx,
            |stores, raw| {
                let file = read_favorite_export_file(raw).map_err(|e| e.to_string())?;
                let plan = plan_favorite_import(&file);
                let (mut imported, mut skipped) = (0, plan.skipped);
                for batch in plan.batches {
                    let counts =
                        import_favorites(stores, batch.ty, &batch.entries).map_err(|e| e.to_string())?;
                    imported += counts.imported;
                    skipped += counts.skipped;
                }
                match plan.failure {
                    Some(err) => Err(err.to_string()),
                    None => Ok((imported, skipped)),
                }
            },
            |this, result, cx| {
                match result {
                    Ok(counts) => this.imported = counts,
                    Err(err) => this.fail("favoriteStore.importFailed", &err, cx),
                }
                // What was imported before a failure is there.
                this.refresh(cx);
            },
        );
    }
}
