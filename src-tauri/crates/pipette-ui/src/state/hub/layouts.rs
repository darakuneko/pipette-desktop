// SPDX-License-Identifier: GPL-2.0-or-later
//! The posts of saved layouts (useHubState.ts): upload, update, remove, the
//! post of a title without a layout here, and what overwriting, renaming and
//! deleting a layout does to its post. One action at a time. The files of a
//! post are made and the requests sent off the main thread.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use gpui_kit::{App, Context, Entity};
use pipette_hub::posts::{self, KeymapPostParams, patch_post};
use pipette_hub::private::upload_private_post;
use pipette_js_json::{Object, Value};
use pipette_keyboard_data::vil_file::VilFile;
use pipette_keyboard_stores::{
    StoreContext, list_snapshots, set_snapshot_hub_post_id, set_snapshot_hub_private,
};
use pipette_services::hub::Hub;

use super::confirm::{self, Upload, Visibility};
use super::favorites::{Done, Failure, link_of};
use super::replace::{Entries, HubLink, Linked, Posts as _, PrivateLink, is_unlinked, replace_link};
use super::{HubModel, MyPost, outcome};
use crate::pdf::{self, KeymapSheet};
use crate::state::app_state;
use crate::state::packs::Message;

/// The files and names of a layout's post.
pub struct LayoutPost {
    title: String,
    keyboard_name: String,
    vil_json: String,
    pipette_json: String,
    keymap_c: String,
    pdf_base64: String,
    thumbnail_base64: String,
}

impl LayoutPost {
    /// The post of the saved layout `file` of the keyboard `device`, labelled
    /// `label`, with its `.vil` and `keymap.c` texts and what its PDF is
    /// drawn from (buildHubPostPayload).
    pub fn new(
        file: &VilFile,
        vil_json: String,
        keymap_c: String,
        sheet: &KeymapSheet,
        label: &str,
        device: &str,
    ) -> Result<Self, String> {
        let document = pdf::keymap(sheet, &pdf::stamp_now());
        let thumbnail = document.thumbnail().map_err(|err| err.to_string())?;
        Ok(Self {
            title: if label.is_empty() { device } else { label }.to_owned(),
            keyboard_name: device.to_owned(),
            vil_json,
            pipette_json: file.to_json_pretty(),
            keymap_c,
            pdf_base64: STANDARD.encode(document.to_bytes()),
            thumbnail_base64: STANDARD.encode(thumbnail),
        })
    }

    pub(in crate::state) fn params(&self) -> KeymapPostParams<'_> {
        KeymapPostParams {
            title: Some(&self.title),
            keyboard_name: Some(&self.keyboard_name),
            vil_json: Some(&self.vil_json),
            pipette_json: Some(&self.pipette_json),
            keymap_c: Some(&self.keymap_c),
            pdf_base64: Some(&self.pdf_base64),
            thumbnail_base64: Some(&self.thumbnail_base64),
        }
    }
}

/// Makes the post of the saved layout an action is on; it reads files.
pub type MakePost = Arc<dyn Fn() -> Result<LayoutPost, String> + Send + Sync>;

/// A saved layout an action is on.
#[derive(Clone)]
pub struct LayoutTarget {
    pub stores: StoreContext,
    pub uid: String,
    pub id: String,
    pub post: MakePost,
}

/// What can be done with a saved layout's post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutAction {
    Upload(Upload),
    /// Writes the post again, or replaces it when its visibility asks for a
    /// new one.
    Update(Upload),
    Remove,
    /// Deletes the post of the layout's title and uploads a new one.
    Reupload(String),
    /// Deletes the post of the layout's title.
    DeleteOrphan(String),
    /// Writes the post again after the layout was overwritten.
    Push(String),
    /// Gives the post the label the layout now has.
    Rename {
        post: String,
        label: String,
    },
}

/// How the last action ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutResult {
    /// The layout it was on.
    pub entry: String,
    pub failed: bool,
    pub message: Message,
}

/// What the rows of saved layouts show of the Hub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutRows {
    /// Posts can be written: there is a display name.
    pub can_write: bool,
    pub origin: String,
    /// The layout an action is running on.
    pub busy: Option<String>,
    pub result: Option<LayoutResult>,
    /// The account's posts of the connected keyboard.
    pub keyboard_posts: Vec<MyPost>,
    /// The account's posts, a page of them.
    pub my_posts: Vec<MyPost>,
}

impl LayoutRows {
    /// The link a saved layout shows: its own, or else the public post of its
    /// label.
    pub fn shown(&self, label: &str, own: Option<&HubLink>) -> Option<HubLink> {
        shown_link(&self.keyboard_posts, label, own)
    }

    /// The post of the label and keyboard of a layout that shows none.
    pub fn orphan(&self, label: &str, device: &str) -> Option<&MyPost> {
        self.my_posts.iter().find(|post| post.title == label && post.keyboard == device)
    }
}

fn shown_link(posts: &[MyPost], label: &str, own: Option<&HubLink>) -> Option<HubLink> {
    own.cloned().or_else(|| {
        posts.iter().find(|post| post.title == label).map(|post| HubLink::Public(post.id.clone()))
    })
}

/// The action running, the outcome of the last one and the posts of the
/// connected keyboard.
#[derive(Default)]
pub(super) struct LayoutPosts {
    busy: Option<String>,
    result: Option<LayoutResult>,
    /// Goes up when an action ended and the lists are to be read again.
    ended: u64,
    /// The name of the connected keyboard.
    pub(super) keyboard: Option<String>,
    pub(super) posts: Vec<MyPost>,
    /// Counts the list requests, so that an older answer is dropped.
    pub(super) listing: u64,
}

/// The saved layouts of one keyboard, as [`replace_link`] sees them.
struct Layouts {
    stores: StoreContext,
    uid: String,
    /// The posts of the keyboard, for the layouts without a link.
    posts: Vec<MyPost>,
}

impl Layouts {
    fn read(&self) -> Option<Vec<(String, String, Option<HubLink>)>> {
        let entries = list_snapshots(&self.stores, &self.uid)
            .inspect_err(|err| log::warn!("[hub] the saved layouts could not be listed: {err}"))
            .ok()?;
        let layout = |entry: &pipette_entry_store::Entry| {
            let label = entry.get("label").and_then(Value::as_str).unwrap_or_default().to_owned();
            Some((entry.id()?.to_string_lossy().into_owned(), label, link_of(entry)))
        };
        Some(entries.iter().filter_map(layout).collect())
    }

    fn unlink(&self, id: &str, link: &HubLink) {
        let cleared = match link {
            HubLink::Public(_) => set_snapshot_hub_post_id(&self.stores, &self.uid, id, None),
            HubLink::Private(_) => set_snapshot_hub_private(&self.stores, &self.uid, id, None),
        };
        if let Err(err) = cleared {
            log::warn!("[hub] the link of a removed post could not be cleared: {err}");
        }
    }
}

impl Entries for Layouts {
    fn list(&self) -> Option<Vec<Linked>> {
        let linked = |(id, label, own): (String, String, Option<HubLink>)| {
            let shown = shown_link(&self.posts, &label, own.as_ref());
            Linked { id, own, shown }
        };
        Some(self.read()?.into_iter().map(linked).collect())
    }

    fn link(&self, id: &str, link: &HubLink) -> bool {
        let set = match link {
            HubLink::Public(post) => set_snapshot_hub_post_id(&self.stores, &self.uid, id, Some(post)),
            HubLink::Private(link) => {
                let mut value = Object::new();
                value.insert("id", Value::from(link.id.as_str()));
                value.insert("url", Value::from(link.url.as_str()));
                value.insert("expiresAt", link.expires_at.as_deref().map_or(Value::Null, Value::from));
                set_snapshot_hub_private(&self.stores, &self.uid, id, Some(Value::Object(value)))
            }
        };
        set.inspect_err(|err| log::warn!("[hub] the link of a post could not be recorded: {err}")).is_ok()
    }
}

/// One saved layout on its way to the Hub.
struct Job {
    hub: Arc<Hub>,
    layouts: Layouts,
    id: String,
    post: MakePost,
}

impl Job {
    async fn make(&self, fallback: &'static str) -> Result<LayoutPost, Failure> {
        let make = Arc::clone(&self.post);
        let made = tokio::task::spawn_blocking(move || make()).await.map_err(|err| err.to_string());
        made.and_then(|made| made).map_err(|err| {
            log::warn!("[hub] the files of a post could not be made: {err}");
            Failure { error: String::new(), fallback }
        })
    }

    /// Uploads a new post; `None` when the Hub did not say which.
    async fn create(&self, upload: Upload, fallback: &'static str) -> Result<Option<HubLink>, Failure> {
        let post = self.make(fallback).await?;
        let fail = |error| Failure { error, fallback };
        let token = self.hub.token();
        let Upload::Private { days } = upload else {
            let answer = outcome(posts::upload_post(token, post.params()).await).map_err(fail)?;
            return Ok(answer.get("postId").and_then(Value::as_str).map(|id| HubLink::Public(id.to_owned())));
        };
        let answer = upload_private_post(token, post.params(), Some(f64::from(days))).await;
        let answer = outcome(answer).map_err(fail)?;
        let text = |key: &str| answer.get(key).and_then(Value::as_str).map(str::to_owned);
        Ok(Some(HubLink::Private(PrivateLink {
            id: text("id").unwrap_or_default(),
            url: text("url").unwrap_or_default(),
            expires_at: text("expiresAt"),
        })))
    }

    async fn upload(&self, upload: Upload) -> Done {
        if let Some(link) = self.create(upload, "hub.uploadFailed").await? {
            self.layouts.link(&self.id, &link);
        }
        Ok("hub.uploadSuccess")
    }

    /// Writes the post `post` again.
    async fn push(&self, post: &str) -> Done {
        let fallback = "hub.updateFailed";
        let made = self.make(fallback).await?;
        let answer = posts::update_post(self.hub.token(), Some(post), made.params()).await;
        outcome(answer).map_err(|error| Failure { error, fallback })?;
        Ok("hub.updateSuccess")
    }

    async fn update(&self, current: &HubLink, upload: Upload) -> Done {
        // A public post that stays public keeps its address.
        if let (HubLink::Public(post), Upload::Public) = (current, upload) {
            return self.push(post).await;
        }
        let fallback = "hub.updateFailed";
        // Uploaded first, so that a failed upload leaves the entry as it was.
        let Some(next) = self.create(upload, fallback).await? else { return Ok("hub.updateSuccess") };
        if replace_link(self.hub.token(), &self.layouts, &self.id, Some(current), &next).await {
            Ok("hub.updateSuccess")
        } else {
            Err(Failure { error: String::new(), fallback })
        }
    }

    async fn remove(&self, current: &HubLink) -> Done {
        if !self.hub.token().delete(current).await {
            return Err(Failure { error: String::new(), fallback: "hub.removeFailed" });
        }
        self.layouts.unlink(&self.id, current);
        Ok("hub.removeSuccess")
    }

    /// `None` when the layout is gone, or has no post to work on.
    async fn run(self, action: LayoutAction) -> Option<Done> {
        let entries = self.layouts.read()?;
        let (_, label, own) = entries.into_iter().find(|(id, ..)| *id == self.id)?;
        let current = shown_link(&self.layouts.posts, &label, own.as_ref());
        Some(match action {
            LayoutAction::Upload(upload) => self.upload(upload).await,
            LayoutAction::Update(upload) => self.update(&current?, upload).await,
            LayoutAction::Remove => self.remove(&current?).await,
            LayoutAction::Reupload(orphan) => {
                // It goes before the new one; a failure leaves it there.
                self.hub.token().delete(&HubLink::Public(orphan)).await;
                self.upload(Upload::Public).await
            }
            LayoutAction::DeleteOrphan(orphan) => {
                if self.hub.token().delete(&HubLink::Public(orphan)).await {
                    Ok("hub.removeSuccess")
                } else {
                    Err(Failure { error: String::new(), fallback: "hub.removeFailed" })
                }
            }
            LayoutAction::Push(post) => self.push(&post).await,
            LayoutAction::Rename { post, label } => {
                let answer = patch_post(self.hub.token(), Some(&post), Some(&label)).await;
                let fail = |error| Failure { error, fallback: "hub.renameFailed" };
                outcome(answer).map(|_| "hub.hubSynced").map_err(fail)
            }
        })
    }
}

/// Asks how the layout `target` is to be uploaded, then does it: a new post,
/// or with `current` the update of the one it shows.
pub fn ask_layout_upload(
    hub: Entity<HubModel>,
    target: LayoutTarget,
    current: Option<&HubLink>,
    cx: &mut App,
) {
    let current = current.map(|link| match link {
        HubLink::Public(_) => Visibility::Public,
        HubLink::Private(_) => Visibility::Private,
    });
    let reply = move |upload, cx: &mut App| {
        let action = match current {
            Some(_) => LayoutAction::Update(upload),
            None => LayoutAction::Upload(upload),
        };
        hub.update(cx, |hub, cx| hub.run_layout(target, action, cx));
    };
    confirm::model(cx).update(cx, |confirm, cx| confirm.ask(current, reply, cx));
}

impl HubModel {
    /// What the rows of saved layouts show; `None` while the Hub is not on,
    /// signed in and answering.
    pub fn layout_rows(&self, cx: &App) -> Option<LayoutRows> {
        self.ready(cx).then(|| LayoutRows {
            can_write: self.can_write(cx),
            origin: self.origin(),
            busy: self.layouts.busy.clone(),
            result: self.layouts.result.clone(),
            keyboard_posts: self.layouts.posts.clone(),
            my_posts: self.my_posts().to_vec(),
        })
    }

    /// Goes up when the saved layouts are to be read again.
    pub fn layouts_changed(&self) -> u64 {
        self.layouts.ended
    }

    /// Does `action` with the saved layout `target`. Ignored while another
    /// action on a layout runs.
    pub fn run_layout(&mut self, target: LayoutTarget, action: LayoutAction, cx: &mut Context<Self>) {
        if self.layouts.busy.is_some() {
            return;
        }
        let LayoutTarget { stores, uid, id, post } = target;
        let layouts = Layouts { stores, uid, posts: self.layouts.posts.clone() };
        let job = Job { hub: self.hub(), layouts, id: id.clone(), post };
        let refreshes_anyway = matches!(action, LayoutAction::DeleteOrphan(_));
        self.layouts.busy = Some(id.clone());
        self.layouts.result = None;
        let running = self.services.spawn(job.run(action));
        cx.spawn(async move |this, cx| {
            let done = running.await.unwrap_or_else(|err| {
                log::error!("[hub] a layout's action ended without an outcome: {err}");
                None
            });
            let _ = this.update(cx, |this, cx| {
                this.layouts.busy = None;
                this.layouts.ended += 1;
                if refreshes_anyway || matches!(done, Some(Ok(_))) {
                    this.refresh_posts(cx);
                }
                this.layouts.result = done.map(|done| match done {
                    Ok(key) => {
                        LayoutResult { entry: id, failed: false, message: Message::Key(key.to_owned()) }
                    }
                    Err(Failure { error, fallback }) => {
                        let message = this.result_message(&error, fallback, cx);
                        LayoutResult { entry: id, failed: true, message }
                    }
                });
                app_state(cx).layouts.clone().update(cx, |layouts, cx| layouts.refresh(cx));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The link a saved layout of the connected keyboard shows.
    pub fn layout_link(&self, label: &str, own: Option<&HubLink>) -> Option<HubLink> {
        shown_link(&self.layouts.posts, label, own)
    }

    /// Deletes the post `link` of a layout that was deleted, unless another
    /// one of `uid` shows it.
    pub fn drop_layout_post(
        &mut self,
        stores: StoreContext,
        uid: String,
        link: HubLink,
        cx: &mut Context<Self>,
    ) {
        let hub = self.hub();
        let layouts = Layouts { stores, uid, posts: self.layouts.posts.clone() };
        let public = matches!(link, HubLink::Public(_));
        let work = async move { is_unlinked(&link, &layouts) && hub.token().delete(&link).await };
        self.ask(cx, work, move |this, deleted, cx| {
            if deleted && public {
                this.refresh_posts(cx);
            }
        });
    }
}
