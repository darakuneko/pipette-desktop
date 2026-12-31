// SPDX-License-Identifier: GPL-2.0-or-later
//! What a pack window does with the Hub (the hooks of the pack modals):
//! the search, the downloads, what is done with the posts of installed
//! packs, how old those are and the preview of a theme.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, AsyncApp, Context, Task, WeakEntity};

use super::requests::{HubItem, Target};
use super::{Badge, Failure, Feedback, Message, Notice, PackKind, PackRow, PacksModel, choice_of, rows};
use crate::data::model::by_name;
use crate::state::app_state;
use crate::theme::ThemePack;

/// How long after the last key a search starts.
const DEBOUNCE: Duration = Duration::from_millis(300);
/// The shortest text searched for.
const SHORTEST: usize = 2;
/// How long the Hub's times of the installed packs are good for.
pub(super) const FRESH_FOR: Duration = Duration::from_secs(5 * 60);
/// Between two posts an import updates, for the Hub's limit on requests.
pub(super) const BETWEEN_PUSHES: Duration = Duration::from_millis(1100);

/// The search of the Hub tab.
#[derive(Default)]
pub struct Search {
    results: Vec<HubItem>,
    /// What an empty search found, shown again under the shortest text.
    newest: Vec<HubItem>,
    searched: bool,
    searching: bool,
    /// The number of the last search: an older answer is dropped.
    asked: u64,
    debounce: Option<Task<()>>,
}

impl Search {
    pub fn results(&self) -> &[HubItem] {
        &self.results
    }

    pub fn searched(&self) -> bool {
        self.searched
    }

    pub fn searching(&self) -> bool {
        self.searching
    }
}

/// The theme shown from the Hub without being installed.
#[derive(Default)]
pub(super) struct Preview {
    post: Option<String>,
    /// The post whose colours are being fetched. It is not an act on an
    /// installed pack, so it holds none of those up.
    loading: Option<String>,
    seen: HashMap<String, Arc<ThemePack>>,
    asked: u64,
}

pub(super) fn end_preview(preview: &mut Preview, cx: &mut App) {
    preview.asked += 1;
    preview.loading = None;
    if preview.post.take().is_some() {
        let appearance = app_state(cx).appearance.clone();
        appearance.update(cx, |appearance, cx| appearance.end_preview(cx));
    }
}

impl PacksModel {
    pub fn search_state(&self) -> &Search {
        &self.search
    }

    /// Whether the post `item` is installed: by its post, else by its name.
    pub fn installed(&self, item: &HubItem) -> bool {
        let same = |row: &PackRow| row.post.as_deref() == Some(item.post.as_str());
        let name = item.name.trim().to_lowercase();
        self.rows.iter().any(same) || self.rows.iter().any(|row| row.name.trim().to_lowercase() == name)
    }

    /// Whether the account may change the post of `row`: one with no post, or
    /// its own.
    pub fn is_own(&self, row: &PackRow, cx: &App) -> bool {
        row.post.is_none() || self.account.read(cx).display_name() == Some(row.author.as_str())
    }

    pub fn can_write(&self, cx: &App) -> bool {
        self.account.read(cx).can_write(cx)
    }

    /// The address of the Hub.
    pub fn origin(&self, cx: &App) -> String {
        self.account.read(cx).origin()
    }

    /// The theme post previewed.
    pub fn previewing(&self) -> Option<&str> {
        self.preview.post.as_deref()
    }

    /// The theme post whose preview is on its way.
    pub fn loading_preview(&self) -> Option<&str> {
        self.preview.loading.as_deref()
    }

    pub(super) fn target(&self, cx: &App) -> Target {
        Target { hub: self.account.read(cx).hub(), stores: self.stores.clone(), kind: self.kind }
    }

    /// Runs `work` on the services' runtime, has the app read the stores
    /// again, then gives the outcome to `done`. The model is held until then:
    /// what follows an answer (using a downloaded language, deleting a pack
    /// whose post is gone) happens after the window is closed too.
    pub(super) fn request<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let running = app_state(cx).backend().services.spawn(work);
        let (model, kind) = (cx.entity(), self.kind);
        cx.spawn(async move |_: WeakEntity<Self>, cx: &mut AsyncApp| match running.await {
            Ok(answer) => {
                cx.update(|cx| super::store_changed(kind, cx));
                model.update(cx, |this, cx| {
                    this.refresh(cx);
                    done(this, answer, cx);
                    cx.notify();
                });
            }
            Err(err) => log::error!("[hub] a request ended without an answer: {err}"),
        })
        .detach();
        cx.notify();
    }

    /// The Hub tab is shown: lists the newest posts unless that was done.
    pub fn show_hub(&mut self, cx: &mut Context<Self>) {
        if !self.search.searched && !self.search.searching {
            self.run_search(String::new(), cx);
        }
    }

    /// The search box holds `text`.
    pub fn typed(&mut self, text: &str, cx: &mut Context<Self>) {
        let query = text.trim().to_owned();
        if query.encode_utf16().count() < SHORTEST {
            self.search.debounce = None;
            if !self.search.newest.is_empty() {
                self.search.results.clone_from(&self.search.newest);
                cx.notify();
            }
            return;
        }
        self.search.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let _ = this.update(cx, |this, cx| this.run_search(query, cx));
        }));
    }

    /// Searches for `query` now.
    pub fn run_search(&mut self, query: String, cx: &mut Context<Self>) {
        self.search.asked += 1;
        let asked = self.search.asked;
        self.search.searching = true;
        self.notice = None;
        let target = self.target(cx);
        let running = app_state(cx).backend().services.spawn(async move {
            let found = target.search(&query).await;
            (query, found)
        });
        cx.spawn(async move |this, cx| {
            let Ok((query, found)) = running.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.search.asked != asked {
                    return;
                }
                this.search.searching = false;
                match found {
                    Ok(mut found) => {
                        found.sort_by(|a, b| by_name(&a.name, &b.name));
                        if query.is_empty() {
                            this.search.newest.clone_from(&found);
                        }
                        this.search.results = found;
                        this.search.searched = true;
                    }
                    Err(err) => {
                        // The key labels do not ask again by themselves.
                        if this.kind == PackKind::KeyLabels {
                            this.search.searched = true;
                            this.search.results.clear();
                        }
                        this.notice = Some(Notice::One(err));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Whether a new request about a row may start; clears what the last one
    /// said.
    fn start_on(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        if self.importing || self.pending.is_some() {
            return false;
        }
        self.notice = None;
        self.set_badges(Vec::new(), cx);
        self.pending = Some(id.to_owned());
        true
    }

    /// Says how a request about the row `id` went.
    fn answered(&mut self, id: String, done: Result<&str, Message>, cx: &mut Context<Self>) {
        self.pending = None;
        let badge = match done {
            Ok(key) => Badge::Done(key.to_owned()),
            Err(err) => Badge::Error(err),
        };
        self.set_badges(vec![(id, badge)], cx);
    }

    /// Posts the installed pack `id`.
    pub fn upload(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.start_on(id, cx) {
            return;
        }
        let (target, id) = (self.target(cx), id.to_owned());
        let row = id.clone();
        self.request(cx, async move { target.upload(&id).await }, move |this, done, cx| {
            this.answered(row, done.map(|()| "hub.uploadSuccess"), cx);
        });
    }

    /// Replaces the post of the installed pack `id` with it.
    pub fn update_post(&mut self, id: &str, post: &str, cx: &mut Context<Self>) {
        if !self.start_on(id, cx) {
            return;
        }
        let (target, id, post) = (self.target(cx), id.to_owned(), post.to_owned());
        let row = id.clone();
        self.request(cx, async move { target.push(&id, &post).await }, move |this, done, cx| {
            this.answered(row, done.map(|()| "hub.updateSuccess"), cx);
        });
    }

    /// Takes the post of the installed pack `id` off the Hub.
    pub fn remove_post(&mut self, id: &str, post: &str, cx: &mut Context<Self>) {
        if !self.start_on(id, cx) {
            return;
        }
        let (target, id, post) = (self.target(cx), id.to_owned(), post.to_owned());
        let row = id.clone();
        self.request(cx, async move { target.remove(&id, &post).await }, move |this, done, cx| {
            this.answered(row, done.map(|()| "hub.removeSuccess"), cx);
        });
    }

    /// Brings the installed pack `id` up to its post.
    pub fn sync_post(&mut self, id: &str, post: &str, cx: &mut Context<Self>) {
        if !self.start_on(id, cx) {
            return;
        }
        let (target, id, post) = (self.target(cx), id.to_owned(), post.to_owned());
        let (row, kind) = (id.clone(), self.kind);
        let work = async move { target.sync(&id, &post).await };
        self.request(cx, work, move |this, done, cx| {
            let key = if kind == PackKind::KeyLabels { "hub.syncSuccess" } else { "common.synced" };
            this.answered(row, done.map(|()| key), cx);
        });
    }

    /// Whether the post `post` is being installed.
    pub fn downloading(&self, post: &str) -> bool {
        self.downloading.contains(post)
    }

    /// Installs the post `post`. Other posts can be asked for meanwhile.
    pub fn download(&mut self, post: &str, cx: &mut Context<Self>) {
        if self.importing || !self.downloading.insert(post.to_owned()) {
            return;
        }
        self.notice = None;
        self.set_badges(Vec::new(), cx);
        let (target, post) = (self.target(cx), post.to_owned());
        let asked = post.clone();
        // The list the new pack takes its place in.
        let (before, sort, kind) = (self.rows.clone(), self.sort, self.kind);
        let work = async move {
            let saved = target.download(&post, None).await?;
            let new = !before.iter().any(|row| row.id == saved.0);
            let order = new.then(|| rows::with_inserted(&before, std::slice::from_ref(&saved), sort));
            let unordered = match order.flatten() {
                Some(order) => super::reorder_stored(&target.stores, target.kind, &order).err(),
                None => None,
            };
            Ok((saved, new, unordered))
        };
        self.request(cx, work, move |this, done: Result<_, Message>, cx| {
            this.downloading.remove(&asked);
            let ((id, name), new, unordered) = match done {
                Ok(done) => done,
                Err(err) => {
                    this.notice = Some(Notice::One(err));
                    return;
                }
            };
            // A downloaded language is used at once.
            if kind == PackKind::Language
                && let Some((key, value)) = choice_of(kind, &id)
            {
                super::set_config(key, &value, cx);
            }
            if kind != PackKind::Theme {
                let saved = Badge::Done("common.saved".to_owned());
                this.set_badges(vec![(id.clone(), saved)], cx);
            }
            let feedback = if new { Feedback::Imported(name) } else { Feedback::Updated(name) };
            this.set_feedback(feedback, cx);
            this.reveal = Some(id);
            this.notice = unordered.map(Notice::One);
        });
    }

    /// Updates the posts of the packs an import saved over, one after the
    /// other; answered with their failures.
    pub(super) fn push_imported(&mut self, linked: Vec<(String, String, String)>, cx: &mut Context<Self>) {
        if linked.is_empty() {
            return;
        }
        self.importing = true;
        let target = self.target(cx);
        let work = async move {
            let mut outcomes = Vec::new();
            for (at, (id, post, file)) in linked.into_iter().enumerate() {
                if at > 0 {
                    tokio::time::sleep(BETWEEN_PUSHES).await;
                }
                outcomes.push((id.clone(), file, target.push(&id, &post).await));
            }
            outcomes
        };
        self.request(cx, work, |this, outcomes, cx| {
            this.importing = false;
            let mut badges = std::mem::take(&mut this.badges);
            let mut failures = Vec::new();
            for (id, file, outcome) in outcomes {
                match outcome {
                    Ok(()) => {
                        badges.retain(|(row, _)| *row != id);
                        badges.push((id, Badge::Done("common.synced".to_owned())));
                    }
                    Err(reason) => failures.push(Failure { file, reason }),
                }
            }
            this.set_badges(badges, cx);
            if !failures.is_empty() {
                let not_saved = match this.notice.take() {
                    Some(Notice::Import { not_saved, .. }) => not_saved,
                    _ => Vec::new(),
                };
                this.notice = Some(Notice::Import { not_saved, not_synced: failures });
            }
        });
    }

    /// Asks the Hub when it last changed the posts of the installed packs,
    /// unless that is recent.
    pub(super) fn check_freshness(&mut self, cx: &mut Context<Self>) {
        let posts: Vec<String> =
            self.rows.iter().filter(|row| !row.builtin).filter_map(|r| r.post.clone()).collect();
        let kind = self.kind;
        if posts.is_empty() || self.account.update(cx, |account, _| !account.take_check(kind, FRESH_FOR)) {
            return;
        }
        let target = self.target(cx);
        let asked = posts.clone();
        let running = app_state(cx).backend().services.spawn(async move { target.timestamps(&asked).await });
        let account = self.account.clone();
        cx.spawn(async move |_, cx| {
            let found = running.await;
            account.update(cx, |account, cx| match found {
                Ok(Ok(found)) => account.checked(kind, &posts, found, cx),
                // Asked again the next time.
                _ => account.check_failed(kind),
            });
        })
        .detach();
    }

    /// What the Hub says of the post of `row`: `None` before it was asked,
    /// `Some(None)` when the post is gone, else its time.
    pub fn hub_time<'a>(&self, row: &PackRow, cx: &'a App) -> Option<Option<&'a str>> {
        let post = row.post.as_deref()?;
        self.account.read(cx).checked_time(self.kind, post)
    }

    /// Shows the colors of the theme post `post`, or goes back when it is
    /// the one shown.
    pub fn preview(&mut self, post: &str, cx: &mut Context<Self>) {
        if self.preview.post.as_deref() == Some(post) {
            end_preview(&mut self.preview, cx);
            cx.notify();
            return;
        }
        if let Some(pack) = self.preview.seen.get(post).cloned() {
            self.show_preview(post.to_owned(), pack, cx);
            return;
        }
        self.preview.asked += 1;
        let asked = self.preview.asked;
        self.preview.loading = Some(post.to_owned());
        let (target, post) = (self.target(cx), post.to_owned());
        let running = app_state(cx).backend().services.spawn(async move {
            let pack = target.theme(&post).await;
            (post, pack)
        });
        cx.spawn(async move |this, cx| {
            let Ok((post, pack)) = running.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.preview.asked != asked {
                    return;
                }
                this.preview.loading = None;
                if let Some(pack) = pack {
                    let pack = Arc::new(pack);
                    this.preview.seen.insert(post.clone(), Arc::clone(&pack));
                    this.show_preview(post, pack, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn show_preview(&mut self, post: String, pack: Arc<ThemePack>, cx: &mut Context<Self>) {
        self.preview.post = Some(post);
        let appearance = app_state(cx).appearance.clone();
        appearance.update(cx, |appearance, cx| appearance.preview(pack, cx));
        cx.notify();
    }

    /// Leaves the preview, as leaving the Hub tab does.
    pub fn stop_preview(&mut self, cx: &mut Context<Self>) {
        end_preview(&mut self.preview, cx);
        cx.notify();
    }
}
