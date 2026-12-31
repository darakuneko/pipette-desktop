// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved layouts of the format before, brought to this one once their
//! keyboard has connected (`useSnapshotMigration.ts`), and their Hub posts
//! written again.

use crate::state::pending_writes;
use std::sync::Arc;

use gpui_kit::{AppContext as _, Context, Subscription};
use pipette_js_json::Value;
use pipette_keyboard_data::vil_file::VILFILE_CURRENT_VERSION;
use pipette_keyboard_stores::{StoreContext, list_snapshots, load_snapshot, update_snapshot};
use pipette_session::{Connection, Keyboard, Mode, Snapshot};

use super::files::{backfill_settings, entry_post};
use super::{EMPTY_UID, LayoutsModel, device_name, parse_entry};
use crate::state::hub;
use crate::state::hub::favorites::link_of;
use crate::state::hub::layouts::{LayoutAction, LayoutTarget, MakePost};
use crate::state::hub::replace::HubLink;

#[derive(Default)]
pub(super) struct Upgrades {
    /// The keyboard whose layouts were looked at last.
    checked: Option<String>,
    /// The layout being upgraded, from 1, and how many there are.
    progress: Option<(usize, usize)>,
    /// Posts of upgraded layouts still to be written again, by post id.
    posts: Vec<(LayoutTarget, String)>,
    /// Watches for the Hub to take the next one.
    hub: Option<Subscription>,
}

/// A saved layout of the format before.
struct Old {
    id: String,
    /// Its public post.
    post: Option<String>,
}

fn old_layouts(stores: &StoreContext, uid: &str) -> Vec<Old> {
    let entries = match list_snapshots(stores, uid) {
        Ok(entries) => entries,
        Err(err) => {
            log::warn!("[layouts] the saved layouts could not be listed: {err}");
            return Vec::new();
        }
    };
    let current = f64::from(VILFILE_CURRENT_VERSION);
    entries
        .iter()
        .filter(|entry| !matches!(entry.get("vilVersion"), Some(Value::Number(n)) if *n >= current))
        .filter_map(|entry| {
            let post = match link_of(entry) {
                Some(HubLink::Public(post)) => Some(post),
                _ => None,
            };
            Some(Old { id: entry.id()?.to_string_lossy().into_owned(), post })
        })
        .collect()
}

/// Writes the layout `id` in the current format, unless it changed or went
/// away since it was read. Returns whether it did.
fn upgrade(stores: &StoreContext, uid: &str, id: &str, keyboard: &Keyboard) -> bool {
    let Ok(text) = load_snapshot(stores, uid, id) else { return false };
    let Some((mut file, true)) = parse_entry(&text, keyboard) else { return false };
    backfill_settings(&mut file, keyboard);
    let version = Some(f64::from(VILFILE_CURRENT_VERSION));
    update_snapshot(stores, uid, id, &file.to_json_pretty(), version, Some(&text))
        .inspect_err(|err| log::warn!("[layouts] a layout could not be upgraded: {err}"))
        .is_ok()
}

impl LayoutsModel {
    /// The layout being upgraded, from 1, and how many there are.
    pub fn upgrading(&self) -> Option<(usize, usize)> {
        self.upgrades.progress
    }

    /// Upgrades the saved layouts of the connected keyboard, once its connect
    /// and the download of its files are over.
    pub(super) fn upgrade_old(&mut self, snapshot: &Snapshot, cx: &mut Context<Self>) {
        let device = matches!(snapshot.connection, Connection::Connected { mode: Mode::Device, .. });
        let Some(keyboard) = snapshot.keyboard.clone().filter(|_| device && !snapshot.syncing) else {
            return;
        };
        let uid = keyboard.uid();
        let known = !uid.is_empty() && uid != EMPTY_UID && keyboard.data.definition.is_some();
        if !known || self.upgrades.progress.is_some() || self.upgrades.checked.as_ref() == Some(&uid) {
            return;
        }
        self.upgrades.checked = Some(uid.clone());
        let (stores, name) = (self.stores.clone(), device_name(snapshot));
        let writes = pending_writes(cx);
        cx.spawn(async move |this, cx| {
            let (from, of) = (stores.clone(), uid.clone());
            let old = cx.background_spawn(async move { old_layouts(&from, &of) }).await;
            let total = old.len();
            let (mut done, mut posts) = (0, Vec::new());
            for layout in old {
                let shown = this.update(cx, |this, cx| {
                    this.upgrades.progress = Some((done + 1, total));
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
                let (to, of, id, keyboard_of) =
                    (stores.clone(), uid.clone(), layout.id.clone(), Arc::clone(&keyboard));
                let upgraded = writes
                    .spawn(cx.background_executor(), async move { upgrade(&to, &of, &id, &keyboard_of) });
                if !upgraded.await {
                    continue;
                }
                done += 1;
                if let Some(post) = layout.post {
                    let (of_stores, of, id) = (stores.clone(), uid.clone(), layout.id.clone());
                    let (keyboard, name) = (Arc::clone(&keyboard), name.clone());
                    let make: MakePost = Arc::new(move || entry_post(&of_stores, &of, &id, &keyboard, &name));
                    let target =
                        LayoutTarget { stores: stores.clone(), uid: uid.clone(), id: layout.id, post: make };
                    posts.push((target, post));
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.upgrades.progress = None;
                if done > 0 {
                    this.refresh(cx);
                }
                if !posts.is_empty() {
                    this.write_posts(posts, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Writes the posts of upgraded layouts, one at a time, as the Hub can
    /// take them.
    fn write_posts(&mut self, posts: Vec<(LayoutTarget, String)>, cx: &mut Context<Self>) {
        self.upgrades.posts.extend(posts);
        let hub = hub::model(cx);
        self.upgrades.hub = Some(cx.observe(&hub, |this, _, cx| this.write_next_post(cx)));
        self.write_next_post(cx);
    }

    fn write_next_post(&mut self, cx: &mut Context<Self>) {
        let hub = hub::model(cx);
        let ready = hub.read(cx).layout_rows(cx).is_some_and(|rows| rows.can_write && rows.busy.is_none());
        if !ready {
            return;
        }
        let Some((target, post)) = self.upgrades.posts.pop() else {
            self.upgrades.hub = None;
            return;
        };
        hub.update(cx, |hub, cx| hub.run_layout(target, LayoutAction::Push(post), cx));
    }
}
