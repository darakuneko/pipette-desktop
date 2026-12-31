// SPDX-License-Identifier: GPL-2.0-or-later
//! The Data window's owner: gives it what the data model holds and passes on
//! what it asks.

use std::collections::HashSet;

use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, EventEmitter, IntoElement, Render, Subscription, Window};

use super::{Closed, next_origin};
use crate::data::model::NavPath;
use crate::data::{DataDialog, DataEvent, DataProps, Features, HubPost, HubPosts};
use crate::state::data_model::{self, DataModel, DataOutcome};
use crate::state::hub::MyPost;
use crate::state::settings_sync::{self, dates};

/// Where a window was: its open page and the open groups of its tree.
pub(in crate::screens) type Place = (Option<NavPath>, HashSet<String>);

pub(in crate::screens) struct DataHost {
    origin: u64,
    dialog: Entity<DataDialog>,
    data: Entity<DataModel>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Closed> for DataHost {}

/// The account's posts that no save here links, while the Hub is on and
/// signed in.
fn hub_posts(data: &DataModel, cx: &App) -> Option<HubPosts> {
    let hub = data.hub().read(cx);
    if !hub.enabled(cx) || !hub.authenticated(cx) {
        return None;
    }
    let post = |post: &MyPost| HubPost {
        id: post.id.clone(),
        title: post.title.clone(),
        keyboard: post.keyboard.clone(),
        date: dates::seconds(&post.created_at),
    };
    let unlinked = hub.my_posts().iter().filter(|post| !data.linked_posts().contains(&post.id));
    Some(HubPosts { posts: unlinked.map(post).collect(), origin: hub.origin() })
}

fn props(data: &Entity<DataModel>, cx: &App) -> DataProps {
    let data = data.read(cx);
    DataProps {
        hub: data.hub().read(cx).favorite_rows(cx),
        hub_posts: hub_posts(data, cx),
        stored: data.stored().to_vec(),
        sync_enabled: data.sync_enabled(cx),
        scanning: data.scanning(),
        scan: data.scan().cloned(),
        downloading: data.downloading().map(str::to_owned),
        download_errors: data.download_errors().to_vec(),
        content: data.content().clone(),
        features: Features { pdf_export: true },
        typing: data.typing_keyboards().to_vec(),
        devices: data.devices().to_vec(),
    }
}

impl DataHost {
    pub(in crate::screens) fn new(place: Place, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let data = data_model::model(cx);
        data.update(cx, |data, cx| data.open(cx));
        let initial = props(&data, cx);
        let dialog = cx.new(|_| DataDialog::new(initial));
        let sync = settings_sync::model(cx);
        let subscriptions = vec![
            cx.subscribe(&dialog, Self::asked),
            cx.subscribe_in(&data, window, |this, _, outcome: &DataOutcome, window, cx| {
                this.tell(outcome, window, cx);
            }),
            cx.observe_in(&data, window, |this, _, window, cx| this.give(window, cx)),
            cx.observe_in(&sync, window, |this, _, window, cx| this.give(window, cx)),
        ];
        dialog.update(cx, |dialog, cx| dialog.resume(place, cx));
        Self { origin: next_origin(), dialog, data, _subscriptions: subscriptions }
    }

    pub(in crate::screens) fn place(&self, cx: &App) -> Place {
        self.dialog.read(cx).place()
    }

    fn give(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let props = props(&self.data, cx);
        self.dialog.update(cx, |dialog, cx| dialog.set_props(props, window, cx));
    }

    fn tell(&mut self, outcome: &DataOutcome, window: &mut Window, cx: &mut Context<Self>) {
        match outcome {
            DataOutcome::Answered { origin, number, answer } if *origin == self.origin => {
                // The state first, then the answer.
                self.give(window, cx);
                let (number, answer) = (*number, answer.clone());
                self.dialog.update(cx, |dialog, cx| dialog.answer(number, answer, cx));
            }
            DataOutcome::Downloaded { origin, uid, name } if *origin == self.origin => {
                self.give(window, cx);
                let page = NavPath::Keyboard { uid: uid.clone(), name: name.clone() };
                self.dialog.update(cx, |dialog, cx| dialog.open(page, cx));
            }
            DataOutcome::Answered { .. } | DataOutcome::Downloaded { .. } => {}
        }
    }

    fn asked(&mut self, _: Entity<DataDialog>, event: &DataEvent, cx: &mut Context<Self>) {
        match event {
            DataEvent::Close => cx.emit(Closed),
            DataEvent::ScanSync => self.data.update(cx, |data, cx| data.scan_drive(cx)),
            DataEvent::Open(page) => {
                let page = page.clone();
                self.data.update(cx, |data, cx| data.show(page, cx));
            }
            DataEvent::LayoutPost { uid, name, id, ask } => {
                let (uid, name, id, ask) = (uid.clone(), name.clone(), id.clone(), *ask);
                self.data.update(cx, |data, cx| data.layout_post(uid, name, id, ask, cx));
            }
            DataEvent::FavoritePost { kind, id, ask } => {
                let (kind, id, ask) = (*kind, id.clone(), *ask);
                self.data.update(cx, |data, cx| data.favorite_post(kind, id, ask, cx));
            }
            DataEvent::ShowDevices(uid) => {
                let uid = uid.clone();
                self.data.update(cx, |data, cx| data.show_devices(uid, cx));
            }
            DataEvent::DownloadKeyboard(uid) => {
                let (origin, uid) = (self.origin, uid.clone());
                self.data.update(cx, |data, cx| data.download(origin, uid, cx));
            }
            DataEvent::Request { number, request } => {
                let (origin, number, request) = (self.origin, *number, request.clone());
                self.data.update(cx, |data, cx| data.request(origin, number, request, cx));
            }
        }
    }
}

impl Render for DataHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.dialog.clone()
    }
}
