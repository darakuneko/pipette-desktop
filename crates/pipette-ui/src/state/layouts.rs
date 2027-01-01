// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard's saved layouts and its files (`useLayoutStore.ts`,
//! `useFileIO.ts`, `useSideloadJson.ts`): save, load, rename and delete,
//! import and export, and a sideloaded definition. What a file would leave
//! out, and what the Tauri app asks about, is confirmed before anything is
//! written.

use crate::state::pending_writes;
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity, Subscription};
use pipette_entry_store::Entry;
use pipette_js_json::Value;
use pipette_keyboard_data::apply::Skipped;
use pipette_keyboard_data::vil_file::{MigrationContext, VilFile, is_vil_file};
use pipette_keyboard_data::{LayoutFile, VILFILE_CURRENT_VERSION};
use pipette_keyboard_stores::{
    KEYBOARD_META_SYNC_UNIT, SnapshotError, StoreContext, delete_snapshot, linked_hub_posts, list_snapshots,
    load_snapshot, rename_snapshot, replace_snapshot, save_snapshot, update_snapshot,
};
use pipette_session::{Applied, ApplyError, Keyboard, Mode, Snapshot};

use super::hub;
use super::hub::favorites::link_of;
use super::hub::layouts::{LayoutAction, Taken};
use super::hub::replace::HubLink;
use super::session::SessionModel;

mod files;
mod migrate;

/// Called with each step of reading or writing a file, on the thread that
/// takes it.
pub type FileWatcher = Arc<dyn Fn(&'static str) + Send + Sync>;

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
    /// The post recorded on it, public or private.
    pub link: Option<HubLink>,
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
            link: link_of(entry),
        })
    }
}

/// The post id of a public link.
fn public(link: Option<HubLink>) -> Option<String> {
    match link {
        Some(HubLink::Public(post)) => Some(post),
        _ => None,
    }
}

/// Which file a layout is exported as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportAs {
    Vil,
    KeymapC,
    Pdf,
}

impl ExportAs {
    /// The end of the suggested file name.
    fn suffix(self) -> &'static str {
        match self {
            Self::Vil => ".vil",
            Self::KeymapC => "_keymap.c",
            Self::Pdf => ".pdf",
        }
    }

    fn error(self) -> &'static str {
        match self {
            Self::Vil => "error.saveFailed",
            Self::KeymapC => "error.exportKeymapCFailed",
            Self::Pdf => "error.exportPdfFailed",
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
    /// The file names no Vial protocol: its numbers are taken as this
    /// keyboard's.
    UnknownProtocol,
}

/// Why a file is applied.
#[derive(Clone, Debug)]
enum After {
    Import,
    /// A saved layout with this label.
    Load(String),
}

/// A saved layout of the format before, to be rewritten once its load is
/// confirmed.
struct Migration {
    uid: String,
    id: String,
    /// The text that was read.
    from: String,
    to: String,
}

/// A file waiting for its questions to be answered.
struct Pending {
    file: LayoutFile,
    after: After,
    migration: Option<Migration>,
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
    /// The public posts that saved layouts of any keyboard link, as read
    /// with the list; `None` until then and when they cannot be read.
    linked: Option<Arc<HashSet<String>>>,
    loading: bool,
    /// Counts the list requests, so that an older answer is dropped.
    listing: u64,
    saving: bool,
    /// A file is being chosen, read or applied.
    busy: bool,
    importing: bool,
    imported: bool,
    errors: Errors,
    /// Where it is reported that a keyboard may be partly written; it stays
    /// when the keyboard is gone.
    unrestored: Option<ErrorSource>,
    files: FileWatcher,
    loaded_label: String,
    pending: Option<Pending>,
    saved: u64,
    exported: u64,
    synced: u64,
    /// Counts the syncs that changed favorites.
    favorites_synced: u64,
    upgrades: migrate::Upgrades,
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
                linked: None,
                loading: false,
                listing: 0,
                saving: false,
                busy: false,
                importing: false,
                imported: false,
                errors: Errors::default(),
                unrestored: None,
                files: Arc::new(|_| {}),
                loaded_label: String::new(),
                pending: None,
                saved: 0,
                exported: 0,
                synced: 0,
                favorites_synced: 0,
                upgrades: migrate::Upgrades::default(),
                _observe: observe,
            }
        })
    }

    pub fn entries(&self) -> &Arc<[SavedEntry]> {
        &self.entries
    }

    /// See [`Taken`].
    pub fn linked(&self) -> Taken<'_> {
        self.linked.as_deref()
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
        let mut errors = self.errors;
        let unrestored = Some("error.applyNotRolledBack");
        match self.unrestored {
            Some(ErrorSource::File) => errors.file = unrestored,
            Some(ErrorSource::Store) => errors.store = unrestored,
            Some(ErrorSource::Sideload) | None => {}
        }
        errors
    }

    /// Watches the steps of the files that are read and written.
    pub fn watch_files(&mut self, watcher: FileWatcher) {
        self.files = watcher;
    }

    pub fn file_watcher(&self) -> FileWatcher {
        Arc::clone(&self.files)
    }

    pub fn dismiss(&mut self, source: ErrorSource, cx: &mut Context<Self>) {
        if self.unrestored == Some(source) {
            self.unrestored = None;
        }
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
        self.upgrade_old(&snapshot, cx);
        let uid = snapshot.keyboard.as_ref().map(|k| k.uid());
        if snapshot.generation == self.generation && uid == self.uid {
            return;
        }
        self.generation = snapshot.generation;
        self.uid = uid;
        self.entries = Arc::default();
        self.linked = None;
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
        if unit.starts_with("favorites/") {
            // A favorite may link another post now.
            self.refresh(cx);
            self.favorites_synced += 1;
            cx.notify();
        }
        // The stored keyboards or their saved layouts may have changed.
        if unit == KEYBOARD_META_SYNC_UNIT || unit.starts_with("keyboards/") {
            // Another keyboard may link other posts now.
            self.refresh(cx);
            self.synced += 1;
            cx.notify();
        }
    }

    pub fn favorites_synced(&self) -> u64 {
        self.favorites_synced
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
        let task = pending_writes(cx).spawn(cx.background_executor(), async move { op(&stores) });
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
            move |stores| (list_snapshots(stores, &uid), linked_hub_posts(stores)),
            move |this, (listed, linked), cx| {
                if this.listing != request {
                    return;
                }
                this.loading = false;
                this.linked =
                    linked.map(|linked| Arc::new(linked.into_iter().map(|(_, post)| post).collect()));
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
        let hub = hub::model(cx);
        let old = overwrite.as_ref().and_then(|id| self.entries.iter().find(|e| &e.id == id));
        // The public post the replaced layout shows; the new one keeps the
        // link recorded on it, and takes this one when there is none.
        let post =
            old.and_then(|e| public(hub.read(cx).layout_link(&e.label, e.link.as_ref(), self.linked())));
        let activity = snapshot.activity;
        self.saving = true;
        self.errors.store = None;
        cx.notify();
        let generation = self.generation;
        let overwrites = overwrite.is_some();
        self.store(
            cx,
            move |stores| -> Result<Entry, SnapshotError> {
                let version = Some(f64::from(VILFILE_CURRENT_VERSION));
                let saved = match overwrite.as_deref() {
                    Some(old) => {
                        replace_snapshot(stores, &uid, old, &json, &name, &label, version, post.as_deref())
                    }
                    None => save_snapshot(stores, &uid, &json, &name, &label, version),
                };
                match saved {
                    // The layout is stored; only its keyboard's name is not.
                    Err(SnapshotError::Meta(unnamed)) => {
                        log::warn!("The keyboard's name could not be saved: {}", unnamed.error);
                        Ok(unnamed.entry)
                    }
                    saved => saved,
                }
            },
            move |this, result, cx| {
                this.saving = false;
                if this.generation == generation {
                    match result {
                        Ok(entry) => {
                            this.saved += 1;
                            if overwrites {
                                this.push_post(&entry, cx);
                            }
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
        let hub = hub::model(cx);
        let shown = self.entries.iter().find(|e| e.id == id);
        let post =
            shown.and_then(|e| public(hub.read(cx).layout_link(&e.label, e.link.as_ref(), self.linked())));
        let target = post.as_ref().and_then(|_| self.hub_target(&id, cx));
        self.errors.store = None;
        self.store(
            cx,
            move |stores| rename_snapshot(stores, &uid, &id, &label).map(|()| label),
            move |this, result, cx| {
                match result {
                    // The post takes the layout's new name.
                    Ok(label) => {
                        if let (Some(post), Some(target)) = (post, target)
                            && hub.read(cx).ready(cx)
                        {
                            let action = LayoutAction::Rename { post, label };
                            hub.update(cx, |hub, cx| hub.run_layout(target, action, cx));
                        }
                    }
                    Err(err) => log::error!("The layout could not be renamed: {err}"),
                }
                this.refresh(cx);
            },
        );
    }

    pub fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(uid) = self.uid.clone() else { return };
        let id = id.to_owned();
        let hub = hub::model(cx);
        // Only a post the layout itself links goes with it.
        let link = self.entries.iter().find(|e| e.id == id).and_then(|e| e.link.clone());
        let (stores, keyboard) = (self.stores.clone(), uid.clone());
        self.errors.store = None;
        self.store(
            cx,
            move |stores| delete_snapshot(stores, &uid, &id),
            move |this, result, cx| {
                match result {
                    // Its post goes after it, and only while the Hub answers.
                    Ok(()) => {
                        if let Some(link) = link
                            && hub.read(cx).ready(cx)
                        {
                            hub.update(cx, |hub, cx| hub.drop_layout_post(stores, keyboard, link, cx));
                        }
                    }
                    Err(err) => log::error!("The layout could not be deleted: {err}"),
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
        let steps = self.file_watcher();
        self.store(
            cx,
            move |stores| {
                let text = load_snapshot(stores, &read_uid, &read_id).ok()?;
                steps("parse");
                let (file, migrated) = parse_entry(&text, &keyboard)?;
                let migration =
                    migrated.then(|| Migration { uid, id, to: file.to_json_pretty(), from: text });
                Some((LayoutFile::from(file), migration))
            },
            move |this, read, cx| {
                if this.generation != generation {
                    return;
                }
                let Some((file, migration)) = read else {
                    this.busy = false;
                    this.errors.store = Some("layoutStore.loadFailed");
                    cx.notify();
                    return;
                };
                this.propose(file, After::Load(label), migration, cx);
            },
        );
        cx.notify();
    }

    /// Writes a saved layout brought to the current format over the text it
    /// was read as, which leaves a newer one, or a deleted one, alone.
    fn rewrite_entry(&mut self, migration: Migration, cx: &mut Context<Self>) {
        let Migration { uid, id, from, to } = migration;
        let version = Some(f64::from(VILFILE_CURRENT_VERSION));
        self.store(
            cx,
            move |stores| update_snapshot(stores, &uid, &id, &to, version, Some(&from)),
            |this, result, cx| {
                if let Err(err) = result {
                    log::warn!("The layout could not be brought to the current format: {err}");
                }
                this.refresh(cx);
            },
        );
    }

    /// Asks the keyboard what the file would leave out, and applies it at once
    /// when there is nothing to confirm.
    fn propose(
        &mut self,
        file: LayoutFile,
        after: After,
        migration: Option<Migration>,
        cx: &mut Context<Self>,
    ) {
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
                        let pending = Pending { file, after, migration, questions, generation };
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
        if preview.unknown_protocol {
            questions.push_back(Question::UnknownProtocol);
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
        let Pending { file, after, migration, generation, .. } = pending;
        if let Some(migration) = migration {
            self.rewrite_entry(migration, cx);
        }
        self.importing = matches!(after, After::Import);
        let snapshot = self.snapshot(cx);
        let ticket = self.session.read(cx).handle().on(&snapshot).apply_file(file);
        cx.spawn(async move |this, cx| {
            let applied = ticket.await;
            let _ = this.update(cx, |this, cx| {
                // Reported even when the keyboard it happened on is gone.
                if let Ok(Err(err @ ApplyError::NotRolledBack(_))) = &applied {
                    log::error!("The file could not be applied: {err}");
                    this.unrestored = Some(match after {
                        After::Import => ErrorSource::File,
                        After::Load(_) => ErrorSource::Store,
                    });
                    cx.notify();
                }
                if this.generation != generation {
                    return;
                }
                this.busy = false;
                this.importing = false;
                match applied {
                    Ok(Ok(_)) => {
                        this.unrestored = None;
                        match &after {
                            After::Import => this.imported = true,
                            After::Load(label) => {
                                this.loaded_label = label.clone();
                                this.imported = false;
                            }
                        }
                    }
                    Ok(Err(ApplyError::NotRolledBack(_))) | Err(_) => {}
                    Ok(Err(err)) => this.failed(&after, &err),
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
