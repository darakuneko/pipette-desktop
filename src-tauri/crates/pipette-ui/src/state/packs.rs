// SPDX-License-Identifier: GPL-2.0-or-later
//! What a pack window holds: the installed language packs, theme packs or
//! key labels, and what is done with them (the hooks of
//! components/i18n-packs, theme-packs and key-labels, without the Hub). The
//! stores are read and written off the main thread; once one of them
//! changed, the app reads its packs again, whether the window is still open
//! or not.

mod files;
mod online;
mod requests;
mod rows;

use crate::state::pending_writes;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Subscription, Task};
use pipette_js_json::{JsString, Value};
use pipette_keyboard_stores::{
    KeyLabelError, StoreContext, delete_key_label, rename_key_label, reorder_key_labels,
};
use pipette_pack_stores::{PackError, i18n as language_packs, theme as theme_packs};

pub use files::MissingKeys;
pub use online::Search;
pub use requests::HubItem;
pub use rows::{PackRow, SortDirection};

/// A stored list that cannot be used, until the user has read so.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListProblem {
    text: Option<String>,
    dismissed: bool,
}

impl ListProblem {
    pub(super) fn of(stores: &StoreContext, kind: PackKind) -> Self {
        Self { text: rows::problem(stores, kind), dismissed: false }
    }

    /// Looks again; a problem that is still the same stays read.
    pub(super) fn follow(&mut self, stores: &StoreContext, kind: PackKind) {
        let text = rows::problem(stores, kind);
        if text != self.text {
            *self = Self { text, dismissed: false };
        }
    }

    pub(super) fn dismiss(&mut self) {
        self.dismissed = true;
    }

    /// Whether the list cannot be used.
    pub fn exists(&self) -> bool {
        self.text.is_some()
    }

    /// What to tell the user, while they have not closed it.
    pub fn unread(&self) -> Option<&str> {
        self.text.as_deref().filter(|_| !self.dismissed)
    }
}

use super::hub::{self, HubModel};
use super::{BUILTIN_LANGUAGE, FileWatcher, app_state};

/// How long the toolbar says what was imported.
const FEEDBACK: Duration = Duration::from_secs(5);
/// How long an error under a row stays.
const ERROR_BADGE: Duration = Duration::from_secs(10);
const PACK_PREFIX: &str = "pack:";
const SYSTEM_THEME: &str = "system";

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum PackKind {
    Language,
    Theme,
    KeyLabels,
}

/// A text to show: a key of the app's texts, or what a store answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Key(String),
    Text(String),
}

impl Message {
    fn key(key: &str) -> Self {
        Self::Key(key.to_owned())
    }
}

impl From<PackError> for Message {
    fn from(err: PackError) -> Self {
        Self::Text(err.message)
    }
}

impl From<KeyLabelError> for Message {
    fn from(err: KeyLabelError) -> Self {
        match err.code() {
            "DUPLICATE_NAME" => Self::key("keyLabels.errorDuplicate"),
            "INVALID_FILE" => Self::key("keyLabels.errorImportFailed"),
            "INVALID_NAME" => Self::key("keyLabels.errorInvalidName"),
            _ => Self::Text(err.to_string()),
        }
    }
}

/// One file of an import that was not saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub file: String,
    pub reason: Message,
}

/// The error over the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    One(Message),
    /// The files an import did not save, and those it saved whose post it
    /// could not update.
    Import {
        not_saved: Vec<Failure>,
        not_synced: Vec<Failure>,
    },
}

/// What the toolbar says after an import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Feedback {
    Imported(String),
    Updated(String),
    /// An import of two files or more.
    Summary {
        success: usize,
        failure: usize,
    },
}

/// What a row says under its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Badge {
    /// The key of what was done.
    Done(String),
    Error(Message),
}

pub struct PacksModel {
    kind: PackKind,
    stores: StoreContext,
    files: FileWatcher,
    rows: Vec<PackRow>,
    /// Why the stored list cannot be used.
    unusable: Option<String>,
    loaded: bool,
    /// Decided by the list as it was first read, then by what was done.
    sort: SortDirection,
    sorting: bool,
    notice: Option<Notice>,
    feedback: Option<Feedback>,
    badges: Vec<(String, Badge)>,
    /// The row something is being done with.
    pending: Option<String>,
    /// The posts being installed.
    downloading: HashSet<String>,
    importing: bool,
    pulling: bool,
    account: Entity<HubModel>,
    search: Search,
    preview: online::Preview,
    /// The row to scroll to.
    reveal: Option<String>,
    /// The number of the last list asked for: an older one that comes later
    /// is dropped.
    asked: u64,
    feedback_timer: Option<Task<()>>,
    badge_timer: Option<Task<()>>,
    _follow: [Subscription; 2],
}

impl EventEmitter<MissingKeys> for PacksModel {}

/// The stores of `kind` changed: the app lists its packs again and reads the
/// ones it uses again.
fn store_changed(kind: PackKind, cx: &mut App) {
    let state = app_state(cx);
    let (appearance, labels) = (state.appearance.clone(), state.labels.clone());
    match kind {
        PackKind::Language | PackKind::Theme => {
            appearance.update(cx, |appearance, cx| appearance.packs_changed(cx));
        }
        PackKind::KeyLabels => labels.update(cx, |labels, cx| labels.reload(cx)),
    }
}

fn set_config(key: &str, value: &str, cx: &mut App) {
    let config = app_state(cx).config.clone();
    config.update(cx, |config, cx| config.set(key, Value::from(value), cx));
}

/// The config key and value that choose the pack `id` of `kind`; key labels
/// are chosen per keyboard, not here.
fn choice_of(kind: PackKind, id: &str) -> Option<(&'static str, String)> {
    match kind {
        PackKind::Language if id == language_packs::BUILTIN_ENGLISH_PACK_ID => {
            Some(("language", BUILTIN_LANGUAGE.to_owned()))
        }
        PackKind::Language => Some(("language", format!("{PACK_PREFIX}{id}"))),
        PackKind::Theme => Some(("theme", format!("{PACK_PREFIX}{id}"))),
        PackKind::KeyLabels => None,
    }
}

fn reorder_stored(stores: &StoreContext, kind: PackKind, ids: &[String]) -> Result<(), Message> {
    let ids: Vec<JsString> = ids.iter().map(|id| JsString::from(id.as_str())).collect();
    match kind {
        PackKind::Language => language_packs::reorder_active(stores, &ids)?,
        PackKind::Theme => theme_packs::reorder_active(stores, &ids)?,
        PackKind::KeyLabels => reorder_key_labels(stores, &ids)?,
    }
    Ok(())
}

impl PacksModel {
    pub fn new(kind: PackKind, cx: &mut App) -> Entity<Self> {
        let state = app_state(cx);
        let (appearance, labels, layouts) =
            (state.appearance.clone(), state.labels.clone(), state.layouts.clone());
        let stores = state.backend().services.stores.clone();
        let account = hub::model(cx);
        cx.new(|cx| {
            // A change from elsewhere (the sync) reaches the app's lists.
            let follow = match kind {
                PackKind::Language | PackKind::Theme => {
                    cx.observe(&appearance, |this: &mut Self, _, cx| this.refresh(cx))
                }
                PackKind::KeyLabels => cx.observe(&labels, |this: &mut Self, _, cx| this.refresh(cx)),
            };
            let follow = [follow, cx.observe(&account, |_, _, cx| cx.notify())];
            // A preview goes with the window.
            cx.on_release(|this: &mut Self, cx| online::end_preview(&mut this.preview, cx)).detach();
            let mut this = Self {
                account,
                search: Search::default(),
                preview: online::Preview::default(),
                kind,
                stores,
                files: layouts.read(cx).file_watcher(),
                rows: Vec::new(),
                unusable: None,
                loaded: false,
                sort: SortDirection::Free,
                sorting: false,
                notice: None,
                feedback: None,
                badges: Vec::new(),
                pending: None,
                downloading: HashSet::new(),
                importing: false,
                pulling: false,
                reveal: None,
                asked: 0,
                feedback_timer: None,
                badge_timer: None,
                _follow: follow,
            };
            this.refresh(cx);
            if kind == PackKind::Language {
                this.measure_coverage(cx);
            }
            this
        })
    }

    pub fn kind(&self) -> PackKind {
        self.kind
    }

    pub fn rows(&self) -> &[PackRow] {
        &self.rows
    }

    pub fn unusable(&self) -> Option<&str> {
        self.unusable.as_deref()
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn sort(&self) -> SortDirection {
        self.sort
    }

    pub fn sorting(&self) -> bool {
        self.sorting
    }

    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    pub fn feedback(&self) -> Option<&Feedback> {
        self.feedback.as_ref()
    }

    pub fn badge(&self, id: &str) -> Option<&Badge> {
        self.badges.iter().find(|(row, _)| row == id).map(|(_, badge)| badge)
    }

    pub fn pending(&self) -> Option<&str> {
        self.pending.as_deref()
    }

    pub fn importing(&self) -> bool {
        self.importing
    }

    pub fn pulling(&self) -> bool {
        self.pulling
    }

    pub fn dismiss_notice(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
    }

    /// Lists the store again.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.asked += 1;
        let asked = self.asked;
        let (stores, kind, files) = (self.stores.clone(), self.kind, Arc::clone(&self.files));
        cx.spawn(async move |this, cx| {
            let listed = cx
                .background_spawn(async move {
                    files("list");
                    (rows::list(&stores, kind), rows::problem(&stores, kind))
                })
                .await;
            let (listed, unusable) = listed;
            let _ = this.update(cx, |this, cx| {
                if this.asked != asked {
                    return;
                }
                this.unusable = unusable;
                match listed {
                    Ok(rows) => {
                        if !this.loaded {
                            this.sort = rows::sort_of(&rows);
                        }
                        this.rows = rows;
                        this.loaded = true;
                        this.check_freshness(cx);
                    }
                    Err(err) => {
                        // English is there whatever the store says.
                        this.rows = match kind {
                            PackKind::Language => vec![rows::english_row()],
                            PackKind::Theme | PackKind::KeyLabels => Vec::new(),
                        };
                        this.notice = Some(Notice::One(err));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs `work` on the stores off the main thread, has the app read them
    /// again, then gives the outcome to `done`.
    fn change<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&StoreContext) -> T + Send + 'static,
        then: impl FnOnce(&T, &mut App) + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let (stores, kind, files) = (self.stores.clone(), self.kind, Arc::clone(&self.files));
        // Handed over at once: see pending_writes.rs.
        let stored = pending_writes(cx).spawn(cx.background_executor(), async move {
            files("store");
            work(&stores)
        });
        // Held, so that what follows the write happens after the window is
        // closed too.
        let model = cx.entity();
        cx.spawn(async move |_, cx| {
            let outcome = stored.await;
            cx.update(|cx| {
                store_changed(kind, cx);
                then(&outcome, cx);
            });
            model.update(cx, |this, cx| {
                this.refresh(cx);
                done(this, outcome, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Shows `badge` under the row `id`; an error goes after a while.
    fn set_badges(&mut self, badges: Vec<(String, Badge)>, cx: &mut Context<Self>) {
        let failed = badges.iter().any(|(_, badge)| matches!(badge, Badge::Error(_)));
        self.badges = badges;
        self.badge_timer = failed.then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ERROR_BADGE).await;
                let _ = this.update(cx, |this, cx| {
                    this.badges.retain(|(_, badge)| !matches!(badge, Badge::Error(_)));
                    cx.notify();
                });
            })
        });
        cx.notify();
    }

    /// Applies the next Name sort: ascending first, then the other way round.
    pub fn toggle_sort(&mut self, cx: &mut Context<Self>) {
        // An order written from a list that cannot be used would replace it.
        if self.sorting || self.importing || self.unusable.is_some() {
            return;
        }
        self.sort = match self.sort {
            SortDirection::Ascending => SortDirection::Descending,
            SortDirection::Descending | SortDirection::Free => SortDirection::Ascending,
        };
        self.sorting = true;
        let ids = rows::sorted(&self.rows, self.sort);
        let kind = self.kind;
        self.change(
            cx,
            move |stores| reorder_stored(stores, kind, &ids),
            |_, _| {},
            |this, done, _| {
                this.sorting = false;
                if let Err(err) = done {
                    this.notice = Some(Notice::One(err));
                }
            },
        );
    }

    /// Stores the order the rows were dragged into.
    pub fn reorder(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        if self.unusable.is_some() {
            return;
        }
        // Shown at once, so the rows do not jump back while it is written.
        let before = self.rows.clone();
        self.rows.sort_by_key(|row| ids.iter().position(|id| *id == row.id).unwrap_or(ids.len()));
        if before == self.rows {
            cx.notify();
            return;
        }
        let kind = self.kind;
        self.change(
            cx,
            move |stores| reorder_stored(stores, kind, &ids),
            |_, _| {},
            |this, done, _| match done {
                Ok(()) => this.sort = SortDirection::Free,
                Err(err) => {
                    this.rows = before;
                    this.notice = Some(Notice::One(err));
                }
            },
        );
    }

    /// Gives the pack `id` the name `name`; the app keeps using it under
    /// that name.
    pub fn rename(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        if self.importing {
            return;
        }
        self.notice = None;
        self.pending = Some(id.to_owned());
        let kind = self.kind;
        let row = id.to_owned();
        let post = self.rows.iter().find(|found| found.id == id).and_then(|found| found.post.clone());
        let (id, name) = (JsString::from(id), JsString::from(name));
        self.change(
            cx,
            move |stores| -> Result<(), Message> {
                match kind {
                    PackKind::Language => {
                        language_packs::rename_pack(stores, &id, &name)?;
                    }
                    PackKind::Theme => {
                        theme_packs::rename_pack(stores, &id, &name)?;
                    }
                    PackKind::KeyLabels => {
                        rename_key_label(stores, &id, &name)?;
                    }
                }
                Ok(())
            },
            |_, _| {},
            move |this, done, cx| {
                this.pending = None;
                match done {
                    // The post follows the new name.
                    Ok(()) => {
                        if let Some(post) = post {
                            this.push_renamed(row, post, cx);
                        }
                    }
                    Err(err) => this.notice = Some(Notice::One(err)),
                }
            },
        );
    }

    fn push_renamed(&mut self, id: String, post: String, cx: &mut Context<Self>) {
        self.pending = Some(id.clone());
        let target = self.target(cx);
        let row = id.clone();
        self.request(cx, async move { target.push(&id, &post).await }, move |this, done, cx| {
            this.pending = None;
            match done {
                Ok(()) => this.set_badges(vec![(row, Badge::Done("common.synced".to_owned()))], cx),
                Err(err) => this.notice = Some(Notice::One(err)),
            }
        });
    }

    /// Deletes the pack `id`, and before it its post when that is the
    /// account's own: a post that stayed could not be removed any more.
    pub fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.importing || self.pending.is_some() {
            return;
        }
        self.notice = None;
        self.set_badges(Vec::new(), cx);
        self.pending = Some(id.to_owned());
        let own = self.rows.iter().find(|row| row.id == id).filter(|row| self.is_own(row, cx));
        let Some(post) = own.and_then(|row| row.post.clone()) else {
            self.delete_stored(id, cx);
            return;
        };
        let (target, id) = (self.target(cx), id.to_owned());
        let row = id.clone();
        self.request(cx, async move { target.remove(&id, &post).await }, move |this, done, cx| match done {
            Ok(()) => this.delete_stored(&row, cx),
            Err(err) => {
                this.pending = None;
                this.fail_row(row, err, cx);
            }
        });
    }

    /// Deletes the pack `id` here. A language or theme in use goes back to
    /// English or to the system's colours.
    fn delete_stored(&mut self, id: &str, cx: &mut Context<Self>) {
        let kind = self.kind;
        let (row, gone) = (id.to_owned(), JsString::from(id));
        let chosen = choice_of(kind, id);
        self.change(
            cx,
            move |stores| -> Result<(), Message> {
                match kind {
                    PackKind::Language => language_packs::delete_pack(stores, &gone)?,
                    PackKind::Theme => theme_packs::delete_pack(stores, &gone)?,
                    PackKind::KeyLabels => delete_key_label(stores, &gone)?,
                }
                Ok(())
            },
            move |done, cx| {
                let Some((key, value)) = chosen.filter(|_| done.is_ok()) else { return };
                let config = app_state(cx).config.read(cx);
                if config.text(key) == Some(value.as_str()) {
                    let fallback = if key == "theme" { SYSTEM_THEME } else { BUILTIN_LANGUAGE };
                    set_config(key, fallback, cx);
                }
            },
            move |this, done, cx| {
                this.pending = None;
                if let Err(err) = done {
                    this.fail_row(row, err, cx);
                }
            },
        );
    }

    /// Where an error about one row goes: the theme window has it over the
    /// list, the others under the row.
    fn fail_row(&mut self, id: String, err: Message, cx: &mut Context<Self>) {
        match self.kind {
            PackKind::Theme => self.notice = Some(Notice::One(err)),
            PackKind::Language | PackKind::KeyLabels => {
                self.set_badges(vec![(id, Badge::Error(err))], cx);
            }
        }
    }

    fn set_feedback(&mut self, feedback: Feedback, cx: &mut Context<Self>) {
        // A summary stays until the next import; a name goes by itself.
        let goes = !matches!(feedback, Feedback::Summary { .. });
        self.feedback = Some(feedback);
        self.feedback_timer = goes.then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(FEEDBACK).await;
                let _ = this.update(cx, |this, cx| {
                    this.feedback = None;
                    cx.notify();
                });
            })
        });
    }
}
