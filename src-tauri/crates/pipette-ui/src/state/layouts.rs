// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard's saved layouts and its files (`useLayoutStore.ts`,
//! `useFileIO.ts`, `useSideloadJson.ts`): save, load, rename and delete,
//! import and export, and a sideloaded definition. What a file would leave
//! out, and what the Tauri app asks about, is confirmed before anything is
//! written.

use std::collections::VecDeque;
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity, Subscription};
use pipette_entry_store::Entry;
use pipette_js_json::Value;
use pipette_keyboard_data::apply::Skipped;
use pipette_keyboard_data::vil_file::{MigrationContext, VilFile, is_vil_file};
use pipette_keyboard_data::{LayoutFile, VILFILE_CURRENT_VERSION};
use pipette_keyboard_stores::{
    KEYBOARD_META_SYNC_UNIT, MAX_SNAPSHOTS_PER_KEYBOARD, SnapshotError, StoreContext, delete_snapshot,
    list_snapshots, load_snapshot, rename_snapshot, save_snapshot, set_snapshot_hub_post_id,
    snapshots_sync_unit, update_snapshot,
};
use pipette_session::{Applied, ApplyError, Keyboard, Mode, Snapshot};

use super::session::SessionModel;

mod files;

/// The uid of a keyboard whose firmware sets none.
const EMPTY_UID: &str = "0x0";

/// A saved layout as listed.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedEntry {
    pub id: String,
    pub label: String,
    /// The `savedAt` text of the store.
    pub saved_at: String,
    pub vil_version: Option<f64>,
    pub hub_post_id: Option<String>,
}

impl SavedEntry {
    fn of(entry: &Entry) -> Option<Self> {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            id: entry.id()?.to_string_lossy().into_owned(),
            label: text("label").unwrap_or_default(),
            saved_at: text("savedAt").unwrap_or_default(),
            vil_version: match entry.get("vilVersion") {
                Some(Value::Number(n)) => Some(*n),
                _ => None,
            },
            hub_post_id: text("hubPostId").filter(|id| !id.is_empty()),
        })
    }
}

/// Which file a layout is exported as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportAs {
    Vil,
    KeymapC,
}

impl ExportAs {
    /// The end of the suggested file name.
    fn suffix(self) -> &'static str {
        match self {
            Self::Vil => ".vil",
            Self::KeymapC => "_keymap.c",
        }
    }

    fn error(self) -> &'static str {
        match self {
            Self::Vil => "error.saveFailed",
            Self::KeymapC => "error.exportKeymapCFailed",
        }
    }
}

/// Something to confirm before a file is applied.
#[derive(Clone, Debug, PartialEq)]
pub enum Question {
    /// The file is of another keyboard.
    OtherKeyboard,
    /// These macros lose the characters a macro cannot type.
    MacroText(Vec<usize>),
    /// These places of the file are not written.
    Skipped(Vec<Skipped>),
}

/// Why a file is applied.
#[derive(Clone, Debug)]
enum After {
    Import,
    /// A saved layout with this label.
    Load(String),
}

/// A file waiting for its questions to be answered.
struct Pending {
    file: LayoutFile,
    after: After,
    questions: VecDeque<Question>,
    generation: u64,
}

/// The errors shown under the editor, each closed on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Errors {
    pub file: Option<&'static str>,
    pub sideload: Option<&'static str>,
    pub store: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorSource {
    File,
    Sideload,
    Store,
}

pub struct LayoutsModel {
    session: Entity<SessionModel>,
    stores: StoreContext,
    generation: u64,
    uid: Option<String>,
    entries: Arc<[SavedEntry]>,
    loading: bool,
    /// Counts the list requests, so that an older answer is dropped.
    listing: u64,
    saving: bool,
    /// A file is being chosen, read or applied.
    busy: bool,
    importing: bool,
    imported: bool,
    errors: Errors,
    loaded_label: String,
    pending: Option<Pending>,
    saved: u64,
    exported: u64,
    synced: u64,
    _observe: Subscription,
}

fn device_name(snapshot: &Snapshot) -> String {
    let name = snapshot.connection.device().map(|d| d.info.product_name.clone()).unwrap_or_default();
    if name.is_empty() { "keyboard".to_owned() } else { name }
}

/// The file of a saved layout's text; one of the format before is given the
/// keyboard's definition and protocol.
fn parse_entry(text: &str, keyboard: &Keyboard) -> Option<(VilFile, bool)> {
    let value = pipette_js_json::parse(text).ok()?;
    if !is_vil_file(&value) {
        return None;
    }
    let file = VilFile::from_value(value).ok()?;
    let Some(definition) = keyboard.data.definition.clone().filter(|_| file.is_v1()) else {
        return Some((file, false));
    };
    let context = MigrationContext {
        definition: Some(definition),
        via_protocol: Some(keyboard.data.via_protocol),
        vial_protocol: Some(keyboard.data.vial_protocol),
        feature_flags: Some(keyboard.data.feature_flags),
    };
    Some((file.migrate_to_v2(&context), true))
}

impl LayoutsModel {
    pub fn new(session: Entity<SessionModel>, stores: StoreContext, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let observe = cx.observe(&session, |this: &mut Self, _, cx| this.follow(cx));
            Self {
                session,
                stores,
                generation: 0,
                uid: None,
                entries: Arc::default(),
                loading: false,
                listing: 0,
                saving: false,
                busy: false,
                importing: false,
                imported: false,
                errors: Errors::default(),
                loaded_label: String::new(),
                pending: None,
                saved: 0,
                exported: 0,
                synced: 0,
                _observe: observe,
            }
        })
    }

    pub fn entries(&self) -> &Arc<[SavedEntry]> {
        &self.entries
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn saving(&self) -> bool {
        self.saving
    }

    /// Whether a file is being chosen, read or applied: no other one starts.
    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn importing(&self) -> bool {
        self.importing
    }

    /// The last import went through, until another layout is loaded.
    pub fn imported(&self) -> bool {
        self.imported
    }

    pub fn errors(&self) -> Errors {
        self.errors
    }

    pub fn dismiss(&mut self, source: ErrorSource, cx: &mut Context<Self>) {
        match source {
            ErrorSource::File => self.errors.file = None,
            ErrorSource::Sideload => self.errors.sideload = None,
            ErrorSource::Store => self.errors.store = None,
        }
        cx.notify();
    }

    /// The label of the saved layout last loaded.
    pub fn loaded_label(&self) -> &str {
        &self.loaded_label
    }

    /// Counts the saves that went through.
    pub fn saved(&self) -> u64 {
        self.saved
    }

    /// Counts the exports that went through.
    pub fn exported(&self) -> u64 {
        self.exported
    }

    /// What to confirm before the waiting file is applied.
    pub fn question(&self) -> Option<&Question> {
        self.pending.as_ref().and_then(|p| p.questions.front())
    }

    fn snapshot(&self, cx: &App) -> Arc<Snapshot> {
        Arc::clone(self.session.read(cx).snapshot())
    }

    /// Another keyboard starts with nothing of the last one.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        let uid = snapshot.keyboard.as_ref().map(|k| k.uid());
        if snapshot.generation == self.generation && uid == self.uid {
            return;
        }
        self.generation = snapshot.generation;
        self.uid = uid;
        self.entries = Arc::default();
        self.loading = false;
        self.listing += 1;
        self.imported = false;
        self.errors = Errors::default();
        self.loaded_label.clear();
        self.pending = None;
        self.busy = false;
        self.importing = false;
        self.refresh(cx);
        cx.notify();
    }

    /// A sync brought changes of `unit`.
    pub fn sync_applied(&mut self, unit: &str, cx: &mut Context<Self>) {
        if self.uid.as_deref().is_some_and(|uid| snapshots_sync_unit(uid) == unit) {
            self.refresh(cx);
        }
        // The stored keyboards or their saved layouts may have changed.
        if unit == KEYBOARD_META_SYNC_UNIT || unit.starts_with("keyboards/") {
            self.synced += 1;
            cx.notify();
        }
    }

    /// Counts the syncs that changed a stored keyboard.
    pub fn synced(&self) -> u64 {
        self.synced
    }

    /// Runs `op` on the stores off the main thread.
    fn store<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        op: impl FnOnce(&StoreContext) -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let stores = self.stores.clone();
        let task = cx.background_spawn(async move { op(&stores) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| done(this, result, cx));
        })
        .detach();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.uid.clone() else { return };
        self.listing += 1;
        let request = self.listing;
        self.loading = self.entries.is_empty();
        self.store(
            cx,
            move |stores| list_snapshots(stores, &uid),
            move |this, listed, cx| {
                if this.listing != request {
                    return;
                }
                this.loading = false;
                match listed {
                    Ok(entries) => this.entries = entries.iter().filter_map(SavedEntry::of).collect(),
                    Err(err) => log::warn!("The saved layouts could not be listed: {err}"),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Saves the keymap as `label`; with `overwrite` it takes that entry's
    /// place, keeping its Hub post.
    pub fn save(&mut self, label: &str, overwrite: Option<String>, cx: &mut Context<Self>) {
        let label = label.trim().to_owned();
        let snapshot = self.snapshot(cx);
        let (Some(keyboard), Some(uid)) = (snapshot.keyboard.clone(), self.uid.clone()) else { return };
        if self.saving || label.is_empty() {
            return;
        }
        let json = keyboard.data.serialize(&keyboard.table).to_json_pretty();
        let name = device_name(&snapshot);
        let old = overwrite.as_ref().and_then(|id| self.entries.iter().find(|e| &e.id == id));
        let post = old.and_then(|e| e.hub_post_id.clone());
        // At the limit the old entry has to go first; else it stays until the
        // new one is written.
        let full = self.entries.len() >= MAX_SNAPSHOTS_PER_KEYBOARD;
        let activity = snapshot.activity;
        self.saving = true;
        self.errors.store = None;
        cx.notify();
        let generation = self.generation;
        self.store(
            cx,
            move |stores| -> Result<(), SnapshotError> {
                if let Some(old) = overwrite.as_deref().filter(|_| full) {
                    delete_snapshot(stores, &uid, old)?;
                }
                let version = Some(f64::from(VILFILE_CURRENT_VERSION));
                let entry = save_snapshot(stores, &uid, &json, &name, &label, version)?;
                if let Some(old) = overwrite.as_deref().filter(|_| !full) {
                    delete_snapshot(stores, &uid, old)?;
                }
                if let (Some(post), Some(id)) = (post, entry.id()) {
                    set_snapshot_hub_post_id(stores, &uid, &id.to_string_lossy(), Some(&post))?;
                }
                Ok(())
            },
            move |this, result, cx| {
                this.saving = false;
                if this.generation == generation {
                    match result {
                        Ok(()) => {
                            this.saved += 1;
                            // What changed while the file was written is not
                            // in it.
                            if this.snapshot(cx).activity == activity {
                                this.session.read(cx).commands().mark_file_saved();
                            }
                        }
                        Err(err) => {
                            log::error!("The layout could not be saved: {err}");
                            this.errors.store = Some(match err {
                                SnapshotError::MaxEntries => "layoutStore.maxEntriesReached",
                                _ => "layoutStore.saveFailed",
                            });
                        }
                    }
                }
                this.refresh(cx);
            },
        );
    }

    pub fn rename(&mut self, id: &str, label: &str, cx: &mut Context<Self>) {
        let Some(uid) = self.uid.clone() else { return };
        let (id, label) = (id.to_owned(), label.to_owned());
        self.errors.store = None;
        self.store(
            cx,
            move |stores| rename_snapshot(stores, &uid, &id, &label),
            |this, result, cx| {
                if let Err(err) = result {
                    log::error!("The layout could not be renamed: {err}");
                }
                this.refresh(cx);
            },
        );
    }

    pub fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(uid) = self.uid.clone() else { return };
        let id = id.to_owned();
        self.errors.store = None;
        self.store(
            cx,
            move |stores| delete_snapshot(stores, &uid, &id),
            |this, result, cx| {
                if let Err(err) = result {
                    log::error!("The layout could not be deleted: {err}");
                }
                this.refresh(cx);
            },
        );
    }

    /// Loads the saved layout `id` onto the keyboard.
    pub fn load(&mut self, id: &str, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        let (Some(keyboard), Some(uid)) = (snapshot.keyboard.clone(), self.uid.clone()) else { return };
        if self.busy {
            return;
        }
        let label = self.entries.iter().find(|e| e.id == id).map(|e| e.label.clone()).unwrap_or_default();
        self.busy = true;
        self.errors.store = None;
        let (id, generation) = (id.to_owned(), self.generation);
        let (read_uid, read_id) = (uid.clone(), id.clone());
        self.store(
            cx,
            move |stores| load_snapshot(stores, &read_uid, &read_id),
            move |this, text, cx| {
                if this.generation != generation {
                    return;
                }
                let Some((file, migrated)) = text.ok().and_then(|text| parse_entry(&text, &keyboard)) else {
                    this.busy = false;
                    this.errors.store = Some("layoutStore.loadFailed");
                    cx.notify();
                    return;
                };
                if migrated {
                    this.rewrite_entry(uid, id, &file, cx);
                }
                this.propose(LayoutFile::from(file), After::Load(label), cx);
            },
        );
        cx.notify();
    }

    /// Writes a saved layout brought to the current format over its file.
    fn rewrite_entry(&mut self, uid: String, id: String, file: &VilFile, cx: &mut Context<Self>) {
        let json = file.to_json_pretty();
        let version = Some(f64::from(VILFILE_CURRENT_VERSION));
        self.store(
            cx,
            move |stores| update_snapshot(stores, &uid, &id, &json, version, None),
            |_, result, _| {
                if let Err(err) = result {
                    log::warn!("The layout could not be brought to the current format: {err}");
                }
            },
        );
    }

    /// Asks the keyboard what the file would leave out, and applies it at once
    /// when there is nothing to confirm.
    fn propose(&mut self, file: LayoutFile, after: After, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        let ticket = self.session.read(cx).handle().on(&snapshot).preview_file(file.clone());
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let preview = ticket.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match preview {
                    Ok(Ok(preview)) => {
                        let questions = this.questions(&preview, &after);
                        let pending = Pending { file, after, questions, generation };
                        if pending.questions.is_empty() {
                            this.apply(pending, cx);
                        } else {
                            this.pending = Some(pending);
                        }
                    }
                    Ok(Err(err)) => this.failed(&after, &err),
                    Err(_) => this.busy = false,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn questions(&self, preview: &Applied, after: &After) -> VecDeque<Question> {
        let mut questions = VecDeque::new();
        // A saved layout is this keyboard's.
        if matches!(after, After::Import) && preview.other_keyboard && self.uid.as_deref() != Some(EMPTY_UID)
        {
            questions.push_back(Question::OtherKeyboard);
        }
        if !preview.text_left_out.is_empty() {
            questions.push_back(Question::MacroText(preview.text_left_out.clone()));
        }
        if !preview.skipped.is_empty() {
            questions.push_back(Question::Skipped(preview.skipped.clone()));
        }
        questions
    }

    /// The answer to [`Self::question`].
    pub fn answer(&mut self, yes: bool, cx: &mut Context<Self>) {
        let Some(mut pending) = self.pending.take() else { return };
        if !yes || pending.generation != self.generation {
            self.busy = false;
        } else {
            pending.questions.pop_front();
            if pending.questions.is_empty() {
                self.apply(pending, cx);
            } else {
                self.pending = Some(pending);
            }
        }
        cx.notify();
    }

    fn apply(&mut self, pending: Pending, cx: &mut Context<Self>) {
        let Pending { file, after, generation, .. } = pending;
        self.importing = matches!(after, After::Import);
        let snapshot = self.snapshot(cx);
        let ticket = self.session.read(cx).handle().on(&snapshot).apply_file(file);
        cx.spawn(async move |this, cx| {
            let applied = ticket.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.busy = false;
                this.importing = false;
                match applied {
                    Ok(Ok(_)) => match &after {
                        After::Import => this.imported = true,
                        After::Load(label) => {
                            this.loaded_label = label.clone();
                            this.imported = false;
                        }
                    },
                    Ok(Err(err)) => this.failed(&after, &err),
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn failed(&mut self, after: &After, err: &ApplyError) {
        log::error!("The file could not be applied: {err}");
        self.busy = false;
        self.importing = false;
        match after {
            After::Import => self.errors.file = Some(err.key()),
            After::Load(_) => self.errors.store = Some(err.key()),
        }
    }
}

/// Whether the mode keeps saved layouts: a definition alone has none.
pub fn keeps_layouts(mode: Mode) -> bool {
    mode != Mode::Dummy
}
