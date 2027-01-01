// SPDX-License-Identifier: GPL-2.0-or-later
//! The posts of saved favorites (use-hub-favorite-handlers.ts): upload,
//! update, remove and the rename of a post with its favorite. One at a time,
//! for the favorites column and the Data window alike. The requests and the
//! store's files are off the main thread.

use std::sync::Arc;

use gpui_kit::{App, Context, Entity};
use pipette_hub::favorite;
use pipette_hub::posts::patch_post;
use pipette_js_json::{Object, Value};
use pipette_keyboard_data::favorite_transfer::favorite_hub_export;
use pipette_keyboard_stores::{
    FavoriteType, StoreContext, list_favorites, set_favorite_hub_post_id, set_favorite_hub_private,
};
use pipette_services::hub::Hub;

use super::confirm::{self, Upload, Visibility};
use super::replace::{Entries, HubLink, Linked, Posts as _, PrivateLink, Replaced, replace_link};
use super::{HubModel, now_ms, outcome};
use crate::state::packs::Message;

/// The Vial protocol a post is written with when no keyboard is connected.
pub const FALLBACK_VIAL_PROTOCOL: u32 = 6;

/// What can be done with a saved favorite's post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FavoriteAction {
    Upload(Upload),
    /// Writes the post again, or replaces it when its visibility asks for a
    /// new one. `shown` is the link that was asked about.
    Update {
        upload: Upload,
        shown: HubLink,
    },
    Remove,
}

/// How the last action ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FavoriteResult {
    /// The favorite it was on.
    pub entry: String,
    pub failed: bool,
    pub message: Message,
}

/// What the rows of saved favorites show of the Hub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HubRows {
    /// Posts can be written: there is a display name.
    pub can_write: bool,
    pub origin: String,
    /// The favorite an action is running on.
    pub busy: Option<String>,
    pub result: Option<FavoriteResult>,
}

/// The action running and the outcome of the last one.
#[derive(Default)]
pub(super) struct FavoritePosts {
    busy: Option<String>,
    result: Option<FavoriteResult>,
    /// Goes up when an action ended and the lists are to be read again.
    ended: u64,
}

/// The text of a failure: the Hub's own words, or `fallback`.
pub(super) struct Failure {
    pub(super) error: String,
    pub(super) fallback: &'static str,
}

pub(super) type Done = Result<&'static str, Failure>;

/// What an action that replaced a post answers: `done`, what is told of a
/// public post left behind, or `failed`.
pub(super) fn replacement(replaced: Replaced, done: &'static str, failed: &'static str) -> Done {
    let failure = |fallback| Err(Failure { error: String::new(), fallback });
    match replaced {
        Replaced::Done => Ok(done),
        Replaced::PublicLeft => failure("hub.publicPostLeft"),
        Replaced::Failed => failure(failed),
    }
}

/// The post a favorite's entry links.
pub fn link_of(entry: &pipette_entry_store::Entry) -> Option<HubLink> {
    let text = |object: &Object, key: &str| object.get(key).and_then(Value::as_str).map(str::to_owned);
    if let Some(link) = entry.get("hubPrivate").and_then(Value::as_object) {
        return Some(HubLink::Private(PrivateLink {
            id: text(link, "id").unwrap_or_default(),
            url: text(link, "url").unwrap_or_default(),
            expires_at: text(link, "expiresAt"),
        }));
    }
    let post = entry.get("hubPostId").and_then(Value::as_str).filter(|post| !post.is_empty())?;
    Some(HubLink::Public(post.to_owned()))
}

/// The favorites of one kind, as [`replace_link`] sees them.
struct Favorites {
    stores: StoreContext,
    ty: FavoriteType,
}

impl Entries for Favorites {
    fn list(&self) -> Option<Vec<Linked>> {
        let entries = list_favorites(&self.stores, self.ty)
            .inspect_err(|err| log::warn!("[hub] the favorites could not be listed: {err}"))
            .ok()?;
        let linked = |entry: &pipette_entry_store::Entry| {
            let link = link_of(entry);
            Some(Linked { id: entry.id()?.to_string_lossy().into_owned(), own: link.clone(), shown: link })
        };
        Some(entries.iter().filter_map(linked).collect())
    }

    fn link(&self, id: &str, link: &HubLink) -> bool {
        let set = match link {
            HubLink::Public(post) => set_favorite_hub_post_id(&self.stores, self.ty, id, Some(post)),
            HubLink::Private(link) => {
                let mut value = Object::new();
                value.insert("id", Value::from(link.id.as_str()));
                value.insert("url", Value::from(link.url.as_str()));
                value.insert("expiresAt", link.expires_at.as_deref().map_or(Value::Null, Value::from));
                set_favorite_hub_private(&self.stores, self.ty, id, Some(Value::Object(value)))
            }
        };
        set.inspect_err(|err| log::warn!("[hub] the link of a post could not be recorded: {err}")).is_ok()
    }
}

impl Favorites {
    /// Takes the link of the favorite `id` away.
    fn unlink(&self, id: &str, link: &HubLink) {
        let cleared = match link {
            HubLink::Public(_) => set_favorite_hub_post_id(&self.stores, self.ty, id, None),
            HubLink::Private(_) => set_favorite_hub_private(&self.stores, self.ty, id, None),
        };
        if let Err(err) = cleared {
            log::warn!("[hub] the link of a removed post could not be cleared: {err}");
        }
    }

    /// The label and link of the favorite `id`.
    fn find(&self, id: &str) -> Option<(String, Option<HubLink>)> {
        let entries = list_favorites(&self.stores, self.ty)
            .inspect_err(|err| log::warn!("[hub] the favorites could not be listed: {err}"))
            .ok()?;
        let entry =
            entries.iter().find(|entry| entry.id().is_some_and(|have| have.to_string_lossy() == id))?;
        let label = entry.get("label").and_then(Value::as_str).unwrap_or_default().to_owned();
        Some((label, link_of(entry)))
    }
}

/// One favorite on its way to the Hub.
struct Post {
    hub: Arc<Hub>,
    store: Favorites,
    id: String,
    label: String,
    protocol: u32,
}

impl Post {
    /// The handler's parameters and the export JSON of the favorite, checked
    /// in the order the shipped app checks them.
    fn prepare(&self, post: Option<&str>, days: Option<u32>) -> Result<(Value, String), String> {
        let ty = self.store.ty;
        let title = if self.label.is_empty() { ty.name() } else { &self.label };
        let mut params = Object::new();
        params.insert("type", Value::from(ty.name()));
        params.insert("entryId", Value::from(self.id.as_str()));
        params.insert("title", Value::from(title));
        params.insert("vialProtocol", Value::Number(f64::from(self.protocol)));
        if let Some(post) = post {
            params.insert("postId", Value::from(post));
        }
        if let Some(days) = days {
            params.insert("expiresInDays", Value::Number(f64::from(days)));
        }
        let params = Value::Object(params);
        favorite::check_post(Some(&params)).map_err(|err| err.message)?;
        let dir = self.store.stores.sync_dir();
        let (kind, id) = (Value::from(ty.name()), Value::from(self.id.as_str()));
        let entry = favorite::read_entry(&dir, Some(&kind), Some(&id))?;
        let entry = entry.as_object().cloned().unwrap_or_default();
        let body = entry.get("body").and_then(Value::as_str).unwrap_or_default();
        let protocol = f64::from(self.protocol);
        let (label, saved_at) = (entry.get("label"), entry.get("savedAt"));
        let json = favorite_hub_export(ty, protocol, label, saved_at, body, now_ms())
            .map_err(|err| err.to_string())?;
        Ok((params, json))
    }

    /// Uploads a new post; `None` when the Hub did not say which.
    async fn create(&self, upload: Upload) -> Result<Option<HubLink>, String> {
        let days = match upload {
            Upload::Public => None,
            Upload::Private { days } => Some(days),
        };
        let (params, json) = self.prepare(None, days)?;
        let token = self.hub.token();
        if upload == Upload::Public {
            let answer = outcome(favorite::upload(token, Some(&params), &json).await)?;
            return Ok(answer
                .get("postId")
                .and_then(Value::as_str)
                .map(|post| HubLink::Public(post.to_owned())));
        }
        let answer = outcome(favorite::upload_private(token, Some(&params), &json).await)?;
        let text = |key: &str| answer.get(key).and_then(Value::as_str).map(str::to_owned);
        Ok(Some(HubLink::Private(PrivateLink {
            id: text("id").unwrap_or_default(),
            url: text("url").unwrap_or_default(),
            expires_at: text("expiresAt"),
        })))
    }

    /// Uploads a post for the favorite; one that the favorite does not come to
    /// link, having gone meanwhile, is deleted again.
    async fn upload(&self, upload: Upload) -> Done {
        let fallback = "hub.uploadFailed";
        let fail = |error| Failure { error, fallback };
        let Some(link) = self.create(upload).await.map_err(fail)? else { return Ok("hub.uploadSuccess") };
        let replaced = replace_link(self.hub.token(), &self.store, &self.id, None, &link).await;
        replacement(replaced, "hub.uploadSuccess", fallback)
    }

    async fn update(&self, current: &HubLink, upload: Upload) -> Done {
        let fail = |error| Failure { error, fallback: "hub.updateFailed" };
        // A public post that stays public keeps its address.
        if let (HubLink::Public(post), Upload::Public) = (current, upload) {
            let (params, json) = self.prepare(Some(post), None).map_err(fail)?;
            outcome(favorite::update(self.hub.token(), Some(&params), &json).await).map_err(fail)?;
            return Ok("hub.updateSuccess");
        }
        // Uploaded first, so that a failed upload leaves the entry as it was.
        let Some(next) = self.create(upload).await.map_err(fail)? else { return Ok("hub.updateSuccess") };
        let replaced = replace_link(self.hub.token(), &self.store, &self.id, Some(current), &next).await;
        replacement(replaced, "hub.updateSuccess", "hub.updateFailed")
    }

    async fn remove(&self, current: &HubLink) -> Done {
        if !self.hub.token().delete(current).await {
            return Err(Failure { error: String::new(), fallback: "hub.removeFailed" });
        }
        self.store.unlink(&self.id, current);
        Ok("hub.removeSuccess")
    }

    /// `None` when the favorite is gone, or has no post to work on.
    async fn run(mut self, action: FavoriteAction) -> Option<Done> {
        let (label, current) = self.store.find(&self.id)?;
        self.label = label;
        // Nothing is sent when what was asked about has changed meanwhile.
        let changed = |fallback| Some(Err(Failure { error: String::new(), fallback }));
        match action {
            FavoriteAction::Upload(upload) => match current {
                Some(_) => changed("hub.uploadFailed"),
                None => Some(self.upload(upload).await),
            },
            FavoriteAction::Update { upload, shown } if current.as_ref() == Some(&shown) => {
                Some(self.update(&shown, upload).await)
            }
            FavoriteAction::Update { .. } => changed("hub.updateFailed"),
            FavoriteAction::Remove => Some(self.remove(&current?).await),
        }
    }
}

/// Asks how the favorite `id` is to be uploaded, then does it: a new post, or
/// with `current` the update of the one it links.
pub fn ask_upload(
    hub: Entity<HubModel>,
    ty: FavoriteType,
    id: String,
    protocol: u32,
    current: Option<&HubLink>,
    cx: &mut App,
) {
    let shown = current.cloned();
    let current = current.map(|link| match link {
        HubLink::Public(_) => Visibility::Public,
        HubLink::Private(_) => Visibility::Private,
    });
    let reply = move |upload, cx: &mut App| {
        let action = match shown {
            Some(shown) => FavoriteAction::Update { upload, shown },
            None => FavoriteAction::Upload(upload),
        };
        hub.update(cx, |hub, cx| hub.run_favorite(ty, &id, protocol, action, cx));
    };
    confirm::model(cx).update(cx, |confirm, cx| confirm.ask(current, reply, cx));
}

impl HubModel {
    /// What the rows of saved favorites show; `None` while the Hub is not on,
    /// signed in and answering, when they show nothing of it.
    pub fn favorite_rows(&self, cx: &App) -> Option<HubRows> {
        self.ready(cx).then(|| HubRows {
            can_write: self.can_write(cx),
            origin: self.origin(),
            busy: self.favorites.busy.clone(),
            result: self.favorites.result.clone(),
        })
    }

    /// Goes up when the favorites are to be read again.
    pub fn favorites_changed(&self) -> u64 {
        self.favorites.ended
    }

    /// Does `action` with the favorite `id`, written with the Vial protocol
    /// `protocol`. Ignored while another action runs.
    pub fn run_favorite(
        &mut self,
        ty: FavoriteType,
        id: &str,
        protocol: u32,
        action: FavoriteAction,
        cx: &mut Context<Self>,
    ) {
        let store = Favorites { stores: self.services.stores.clone(), ty };
        let post = Post { hub: self.hub(), store, id: id.to_owned(), label: String::new(), protocol };
        self.act(id, post.run(action), cx);
    }

    /// Gives the post `post` the label its favorite `id` now has.
    pub fn rename_favorite_post(&mut self, id: &str, post: &str, label: &str, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        let (hub, post, label) = (self.hub(), post.to_owned(), label.to_owned());
        let work = async move {
            let answer = patch_post(hub.token(), Some(&post), Some(&label)).await;
            let fail = |error| Failure { error, fallback: "hub.renameFailed" };
            Some(outcome(answer).map(|_| "hub.hubSynced").map_err(fail))
        };
        self.act(id, work, cx);
    }

    fn act(
        &mut self,
        id: &str,
        work: impl Future<Output = Option<Done>> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.favorites.busy.is_some() {
            return;
        }
        let entry = id.to_owned();
        self.favorites.busy = Some(entry.clone());
        self.favorites.result = None;
        let running = self.services.spawn(work);
        cx.spawn(async move |this, cx| {
            let done = running.await.unwrap_or_else(|err| {
                log::error!("[hub] a favorite's action ended without an outcome: {err}");
                None
            });
            let _ = this.update(cx, |this, cx| {
                this.favorites.busy = None;
                this.favorites.ended += 1;
                this.favorites.result = done.map(|done| match done {
                    Ok(key) => FavoriteResult { entry, failed: false, message: Message::Key(key.to_owned()) },
                    Err(Failure { error, fallback }) => {
                        let message = this.result_message(&error, fallback, cx);
                        FavoriteResult { entry, failed: true, message }
                    }
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
