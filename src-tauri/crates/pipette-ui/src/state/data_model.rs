// SPDX-License-Identifier: GPL-2.0-or-later
//! What the Data window shows and does (useDataNavTree.ts and the pages of
//! data-modal/), on the stores and the sync services.
//!
//! It belongs to no window: a delete, restore or import that was asked for
//! runs to its end when the window closes, and the next window reads what it
//! left. Deletes and restores on Google Drive are given the ids and targets
//! the user confirmed, and the services act on nothing else.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription};
use pipette_hub::posts::{delete_post, update_post, upload_post};
use pipette_keyboard_stores::StoreContext;
use pipette_services::Services;
use pipette_services::events::Event;
use pipette_sync::scope::SyncScope;
use pipette_sync_runtime::SyncDirection;

mod requests;
mod stores;
mod typing;

use super::app_state;
use super::hub::favorites::{FALLBACK_VIAL_PROTOCOL, FavoriteAction, ask_upload};
use super::hub::outcome;
use super::hub::replace::HubLink;
use super::hub::{self, HubModel};
use super::settings_sync::{self, SyncModel};
use crate::data::model::{Keyboard, NavPath, Scan};
use crate::data::{Content, DataAnswer, DataRequest, PostAsk};
use crate::picker::entries::EntryKind;
use crate::settings::sync::StoredPassword;

/// The error of a download that left no keyboard.
const NOTHING_DOWNLOADED: &str = "Downloaded data not found locally";

/// What became of what the window `origin` asked for.
pub enum DataOutcome {
    Answered {
        origin: u64,
        number: u64,
        answer: DataAnswer,
    },
    /// The keyboard is now stored here: show its page.
    Downloaded {
        origin: u64,
        uid: String,
        name: String,
    },
}

struct Held(Entity<DataModel>);

impl Global for Held {}

pub struct DataModel {
    pub(super) services: Arc<Services>,
    pub(super) stores: StoreContext,
    stored: Vec<Keyboard>,
    scan: Option<Scan>,
    scanning: bool,
    /// Goes up to drop a scan still running.
    scan_number: u64,
    /// The one scan of this time the sync is on has been started.
    scanned: bool,
    downloading: Option<String>,
    download_errors: Vec<(String, String)>,
    page: Option<NavPath>,
    content: Content,
    /// Goes up to drop a page's content still being read.
    content_number: u64,
    /// The favorites were downloaded for this window once in this run.
    favorites_synced: bool,
    /// A window waits for the sync state to download the favorites.
    favorites_wanted: bool,
    stored_number: u64,
    /// The keyboards with typing records here.
    typing: Vec<Keyboard>,
    typing_number: u64,
    /// The other devices of the keyboards asked for.
    devices: Vec<(String, Vec<String>)>,
    devices_asked: HashSet<String>,
    /// Goes up to drop devices still being read.
    devices_number: u64,
    /// The Hub posts the saves here link.
    linked: HashSet<String>,
    linked_number: u64,
    hub: Entity<HubModel>,
    /// The Hub's last change of the favorites that was read.
    posted: u64,
    sync: Entity<SyncModel>,
    _sync: [Subscription; 2],
}

impl EventEmitter<DataOutcome> for DataModel {}

/// The one [`DataModel`] of the app.
pub fn model(cx: &mut App) -> Entity<DataModel> {
    if let Some(held) = cx.try_global::<Held>() {
        return held.0.clone();
    }
    let sync = settings_sync::model(cx);
    let services = Arc::clone(&app_state(cx).backend().services);
    let hub = hub::model(cx);
    let model = cx.new(|cx| {
        let observe = [
            cx.observe(&sync, |this: &mut DataModel, _, cx| this.follow_sync(cx)),
            cx.observe(&hub, |this: &mut DataModel, _, cx| this.follow_hub(cx)),
        ];
        let posted = hub.read(cx).favorites_changed();
        DataModel {
            stores: services.stores.clone(),
            services,
            stored: Vec::new(),
            scan: None,
            scanning: false,
            scan_number: 0,
            scanned: false,
            downloading: None,
            download_errors: Vec::new(),
            page: None,
            content: Content::None,
            content_number: 0,
            favorites_synced: false,
            favorites_wanted: false,
            stored_number: 0,
            typing: Vec::new(),
            typing_number: 0,
            devices: Vec::new(),
            devices_asked: HashSet::new(),
            devices_number: 0,
            linked: HashSet::new(),
            linked_number: 0,
            hub,
            posted,
            sync: sync.clone(),
            _sync: observe,
        }
    });
    cx.set_global(Held(model.clone()));
    model
}

/// What the services told on their own: a merge that rewrote files the window
/// lists.
pub(super) fn service_event(event: &Event, cx: &mut App) {
    let Event::SyncUnitApplied { sync_unit } = event else { return };
    let Some(model) = cx.try_global::<Held>().map(|held| held.0.clone()) else { return };
    model.update(cx, |this, cx| this.sync_applied(sync_unit, cx));
}

fn affects_stored_keyboards(unit: &str) -> bool {
    unit == "meta/keyboard-names" || (unit.starts_with("keyboards/") && unit.ends_with("/snapshots"))
}

fn affects_page(unit: &str, page: &NavPath) -> bool {
    match page {
        NavPath::Keyboard { uid, .. } => unit == format!("keyboards/{uid}/snapshots"),
        NavPath::Favorites(_) => unit.starts_with("favorites/"),
        _ => false,
    }
}

impl DataModel {
    pub fn stored(&self) -> &[Keyboard] {
        &self.stored
    }

    pub fn scan(&self) -> Option<&Scan> {
        self.scan.as_ref()
    }

    pub fn scanning(&self) -> bool {
        self.scanning
    }

    pub fn downloading(&self) -> Option<&str> {
        self.downloading.as_deref()
    }

    pub fn download_errors(&self) -> &[(String, String)] {
        &self.download_errors
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    pub fn linked_posts(&self) -> &HashSet<String> {
        &self.linked
    }

    pub fn hub(&self) -> &Entity<HubModel> {
        &self.hub
    }

    /// An action on a post ended, or what is shown of the Hub changed.
    fn follow_hub(&mut self, cx: &mut Context<Self>) {
        let posted = self.hub.read(cx).favorites_changed();
        if posted != self.posted {
            self.posted = posted;
            if matches!(self.page, Some(NavPath::Favorites(_))) {
                self.reread(cx);
            }
        }
        cx.notify();
    }

    /// Reads which posts the saves of the stored keyboards link.
    fn refresh_linked(&mut self, cx: &mut Context<Self>) {
        self.linked_number += 1;
        let number = self.linked_number;
        let uids = self.stored.iter().map(|keyboard| keyboard.uid.clone()).collect();
        self.run(cx, stores::linked_posts(self.stores.clone(), uids), move |this, linked, cx| {
            if this.linked_number == number {
                this.linked = linked;
                cx.notify();
            }
        });
    }

    /// The link of the saved favorite `id` of the open page.
    fn favorite_link(&self, id: &str) -> Option<&hub::replace::HubLink> {
        let Content::Favorites { entries, .. } = &self.content else { return None };
        entries.iter().find(|row| row.id == id)?.link.as_ref()
    }

    /// Does what was asked of the post of the save `id` of `uid`, named
    /// `name`. As in the shipped app, an upload records no link on the save
    /// and a removal leaves the one it had; the outcome is only logged.
    pub fn layout_post(
        &mut self,
        uid: String,
        name: String,
        id: String,
        ask: PostAsk,
        cx: &mut Context<Self>,
    ) {
        let Content::Saves { entries: Some(entries), .. } = &self.content else { return };
        let post = entries.iter().find(|row| row.id == id).and_then(|row| match &row.link {
            Some(HubLink::Public(post)) => Some(post.clone()),
            _ => None,
        });
        // Update and Remove work on a public post only.
        if ask != PostAsk::Upload && post.is_none() {
            return;
        }
        let hub = self.hub.read(cx).hub();
        let stores = self.stores.clone();
        let work = async move {
            let token = hub.token();
            if ask == PostAsk::Remove {
                return outcome(delete_post(token, post.as_deref()).await).map(drop);
            }
            let made = tokio::task::spawn_blocking(move || requests::layout_post(&stores, &uid, &id, &name));
            let made = made.await.map_err(|err| err.to_string())??;
            let answer = match post.as_deref() {
                Some(post) if ask == PostAsk::Update => update_post(token, Some(post), made.params()).await,
                _ => upload_post(token, made.params()).await,
            };
            outcome(answer).map(drop)
        };
        self.run(cx, work, |this, result, cx| {
            if let Err(err) = result {
                log::warn!("[hub] the post of a save could not be changed: {err}");
            }
            this.reread(cx);
        });
    }

    /// Does what was asked of the post of the saved favorite `id`.
    pub fn favorite_post(&mut self, kind: EntryKind, id: String, ask: PostAsk, cx: &mut Context<Self>) {
        // The protocol of the keyboard that is open, if one is.
        let keyboard = app_state(cx).session.read(cx).snapshot().keyboard.clone();
        let protocol = keyboard
            .and_then(|keyboard| u32::try_from(keyboard.data.vial_protocol as i32).ok())
            .unwrap_or(FALLBACK_VIAL_PROTOCOL);
        let (ty, hub) = (stores::favorite_type(kind), self.hub.clone());
        match ask {
            PostAsk::Upload => ask_upload(hub, ty, id, protocol, None, cx),
            PostAsk::Update => {
                if let Some(link) = self.favorite_link(&id).cloned() {
                    ask_upload(hub, ty, id, protocol, Some(&link), cx);
                }
            }
            PostAsk::Remove => {
                hub.update(cx, |hub, cx| hub.run_favorite(ty, &id, protocol, FavoriteAction::Remove, cx));
            }
        }
    }

    pub fn typing_keyboards(&self) -> &[Keyboard] {
        &self.typing
    }

    pub fn devices(&self) -> &[(String, Vec<String>)] {
        &self.devices
    }

    /// Reads the keyboards with typing records again.
    pub(super) fn refresh_typing(&mut self, cx: &mut Context<Self>) {
        self.typing_number += 1;
        let number = self.typing_number;
        let services = Arc::clone(&self.services);
        self.run(cx, typing::keyboards(services), move |this, typing, cx| {
            if this.typing_number == number {
                this.typing = typing;
                cx.notify();
            }
        });
    }

    fn forget_devices(&mut self) {
        self.devices.clear();
        self.devices_asked.clear();
        self.devices_number += 1;
    }

    /// Reads the other devices of `uid`, once for each window.
    pub fn show_devices(&mut self, uid: String, cx: &mut Context<Self>) {
        if !self.devices_asked.insert(uid.clone()) {
            return;
        }
        let number = self.devices_number;
        let services = Arc::clone(&self.services);
        let work = typing::devices(services, uid.clone());
        self.run(cx, work, move |this, hashes, cx| {
            if this.devices_number == number {
                this.devices.push((uid, hashes));
                cx.notify();
            }
        });
    }

    /// Signed in, with a password that can be read.
    pub fn sync_enabled(&self, cx: &App) -> bool {
        let data = self.sync.read(cx).data(cx);
        data.authenticated && data.password == StoredPassword::Readable
    }

    /// The Data window opened: reads the keyboards and the sync state, and
    /// downloads the favorites once when auto sync is on.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.page = None;
        self.content = Content::None;
        self.content_number += 1;
        self.download_errors.clear();
        self.forget_devices();
        self.refresh_stored(cx);
        self.refresh_typing(cx);
        self.favorites_wanted = !self.favorites_synced;
        // A scan of an earlier window is made again.
        self.scan = None;
        self.scanning = false;
        self.scan_number += 1;
        self.scanned = false;
        self.sync.update(cx, |sync, cx| sync.open(cx));
        self.follow_sync(cx);
    }

    fn follow_sync(&mut self, cx: &mut Context<Self>) {
        if !self.sync.read(cx).loaded() {
            return;
        }
        if !self.sync_enabled(cx) {
            // What was read from Drive may be of the account signed out of.
            if !self.devices_asked.is_empty() {
                self.forget_devices();
                cx.notify();
            }
            if self.scanned || self.scan.is_some() || self.scanning {
                self.scanned = false;
                self.scanning = false;
                self.scan = None;
                self.scan_number += 1;
                cx.notify();
            }
            return;
        }
        if self.favorites_wanted {
            self.favorites_wanted = false;
            if self.sync.read(cx).data(cx).auto_sync {
                self.download_favorites(cx);
            }
        }
        if !self.scanned {
            self.scanned = true;
            self.scan_drive(cx);
        }
    }

    fn download_favorites(&mut self, cx: &mut Context<Self>) {
        self.favorites_synced = true;
        let executor = Arc::clone(&self.services.executor);
        self.run(
            cx,
            async move {
                let synced = executor.execute_sync(SyncDirection::Download, &SyncScope::Favorites).await;
                if synced.is_ok() {
                    executor.hooks().start_polling_if_auto_sync();
                }
                synced.map(drop).map_err(|err| err.to_string())
            },
            |this, synced, cx| {
                if let Err(err) = synced {
                    log::warn!("[sync] the favorites could not be downloaded: {err}");
                    this.favorites_synced = false;
                }
                this.reread(cx);
            },
        );
    }

    /// Looks at what Drive holds.
    pub fn scan_drive(&mut self, cx: &mut Context<Self>) {
        self.scan_number += 1;
        let number = self.scan_number;
        self.scanning = true;
        let services = Arc::clone(&self.services);
        self.run(cx, requests::scan(services), move |this, scan, cx| {
            if this.scan_number != number {
                return;
            }
            this.scan = scan;
            this.scanning = false;
            cx.notify();
        });
        cx.notify();
    }

    /// Shows `page`: reads what it holds.
    pub fn show(&mut self, page: NavPath, cx: &mut Context<Self>) {
        let same = self.page.as_ref().is_some_and(|open| open.same_page(&page));
        if !same {
            self.content = stores::unread(&page);
        }
        self.page = Some(page);
        self.reread(cx);
        cx.notify();
    }

    /// Reads the open page again.
    pub(super) fn reread(&mut self, cx: &mut Context<Self>) {
        self.content_number += 1;
        let number = self.content_number;
        let Some(page) = self.page.clone() else { return };
        let before = self.content.clone();
        let stores = self.stores.clone();
        let services = Arc::clone(&self.services);
        self.run(cx, stores::content(services, stores, page, before), move |this, content, cx| {
            if this.content_number == number {
                this.content = content;
                cx.notify();
            }
        });
    }

    pub(super) fn refresh_stored(&mut self, cx: &mut Context<Self>) {
        self.stored_number += 1;
        let number = self.stored_number;
        let stores = self.stores.clone();
        self.run(cx, stores::keyboards(stores), move |this, stored, cx| {
            if this.stored_number == number
                && let Some(stored) = stored
            {
                this.stored = stored;
                this.refresh_linked(cx);
                cx.notify();
            }
        });
    }

    /// Downloads the keyboard `uid`, one at a time: a second sync asked for
    /// while one runs is skipped and would leave nothing.
    pub fn download(&mut self, origin: u64, uid: String, cx: &mut Context<Self>) {
        if self.downloading.is_some() {
            return;
        }
        self.downloading = Some(uid.clone());
        self.download_errors.retain(|(failed, _)| *failed != uid);
        let executor = Arc::clone(&self.services.executor);
        let stores = self.stores.clone();
        let wanted = uid.clone();
        let work = async move {
            let scope = SyncScope::Keyboard(wanted);
            let synced = executor.execute_sync(SyncDirection::Download, &scope).await;
            if synced.is_ok() {
                executor.hooks().start_polling_if_auto_sync();
            }
            let stored = stores::keyboards(stores).await;
            (synced.map(drop).map_err(|err| err.to_string()), stored)
        };
        self.run(cx, work, move |this, (synced, stored), cx| {
            this.downloading = None;
            if let Some(stored) = stored {
                this.stored = stored;
                this.refresh_linked(cx);
            }
            let found = this.stored.iter().find(|keyboard| keyboard.uid == uid);
            match (synced, found) {
                (Ok(()), Some(keyboard)) => {
                    let name = keyboard.name.clone();
                    cx.emit(DataOutcome::Downloaded { origin, uid, name });
                }
                (Ok(()), None) => this.download_errors.push((uid, NOTHING_DOWNLOADED.to_owned())),
                (Err(err), _) => this.download_errors.push((uid, err)),
            }
            cx.notify();
        });
        cx.notify();
    }

    fn sync_applied(&mut self, unit: &str, cx: &mut Context<Self>) {
        if affects_stored_keyboards(unit) {
            self.refresh_stored(cx);
        }
        if self.page.as_ref().is_some_and(|page| affects_page(unit, page)) {
            self.reread(cx);
        }
    }

    /// Does `request`, the `number`th of the window `origin`.
    pub fn request(&mut self, origin: u64, number: u64, request: DataRequest, cx: &mut Context<Self>) {
        requests::run(self, origin, number, request, cx);
    }

    /// Answers a request that changed nothing that is listed.
    pub(super) fn tell(origin: u64, number: u64, answer: DataAnswer, cx: &mut Context<Self>) {
        cx.emit(DataOutcome::Answered { origin, number, answer });
    }

    /// Reads what a request may have changed, then answers it.
    pub(super) fn answer(&mut self, origin: u64, number: u64, answer: DataAnswer, cx: &mut Context<Self>) {
        self.content_number += 1;
        let content_number = self.content_number;
        self.stored_number += 1;
        let stored_number = self.stored_number;
        let page = self.page.clone();
        let before = self.content.clone();
        let stores = self.stores.clone();
        let services = Arc::clone(&self.services);
        let work = async move {
            let stored = stores::keyboards(stores.clone()).await;
            let content = match page {
                // A page of Drive is read again when the window asks for it.
                Some(NavPath::Trash) | None => None,
                Some(page) => Some(stores::content(services, stores, page, before).await),
            };
            (stored, content)
        };
        self.run(cx, work, move |this, (stored, content), cx| {
            if this.stored_number == stored_number
                && let Some(stored) = stored
            {
                this.stored = stored;
                this.refresh_linked(cx);
            }
            if this.content_number == content_number
                && let Some(content) = content
            {
                this.content = content;
            }
            cx.notify();
            cx.emit(DataOutcome::Answered { origin, number, answer });
        });
    }

    /// Runs `work` on the services' runtime and takes its outcome here.
    pub(super) fn run<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let running = self.services.spawn(work);
        cx.spawn(async move |this, cx| match running.await {
            Ok(outcome) => {
                let _ = this.update(cx, |this, cx| done(this, outcome, cx));
            }
            Err(err) => log::error!("[data] a request ended without an outcome: {err}"),
        })
        .detach();
    }
}
