// SPDX-License-Identifier: GPL-2.0-or-later
//! The posts of saved Analyze conditions (useAnalyzeFilterStore.ts): upload,
//! update, remove, and what deleting a condition does to its post. The post
//! is made by `pipette_hub::analytics` from the typing records; its
//! thumbnail and layout inputs are made here. One action at a time, off the
//! main thread; its outcome is shown for a moment.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use gpui_kit::{App, Context, Entity};
use pipette_analyze::layout_comparison::{
    BUILTIN_QWERTY_LAYOUT_ID, BUILTIN_QWERTY_LAYOUT_NAME, LAYOUT_COMPARISON_PHASE_1_METRICS,
};
use pipette_hub::analytics::{AnalyticsPosts, TypingAnalyticsSource};
use pipette_js_json::{JsString, Object, Value};
use pipette_keyboard_stores::{
    StoreContext, list_analyze_filters, list_key_labels, set_analyze_filter_hub_post_id,
    set_analyze_filter_hub_private,
};
use pipette_services::hub::Hub;
use pipette_typing_analytics::TypingAnalytics;
use pipette_typing_analytics::keymap_snapshots::get_keymap_snapshot_for_range;

use super::confirm::{self, Upload, Visibility};
use super::favorites::{Done, Failure, link_of, replacement};
use super::replace::{Entries, HubLink, Linked, Posts as _, PrivateLink, is_unlinked, replace_link};
use super::{HubModel, localized, outcome};
use crate::analyze::comparison_layout;
use crate::pdf::analyze_card;
use crate::state::packs::Message;

/// How long the outcome of an action is shown.
const RESULT_SHOWN: Duration = Duration::from_secs(4);

/// The layouts a post compares, over a period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComparisonRequest {
    pub from_ms: i64,
    pub to_ms: i64,
    pub source: String,
    pub targets: Vec<String>,
}

/// What a condition's post is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalyzePost {
    pub title: String,
    pub product_name: String,
    pub vendor_id: i64,
    pub product_id: i64,
    /// `("row,col", finger)`.
    pub fingers: Vec<(String, String)>,
    pub categories: Vec<String>,
    pub app_data_apps: Vec<String>,
    /// The layouts to compare; `None` without a target.
    pub comparison: Option<ComparisonRequest>,
    /// The period and the devices, as the thumbnail says them.
    pub range_label: String,
    pub device_label: String,
}

/// What can be done with a condition's post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnalyzeAction {
    /// A new post, or with `shown`, the link that was asked about, the update
    /// of the one the condition links.
    Publish {
        post: Box<AnalyzePost>,
        upload: Upload,
        shown: Option<HubLink>,
    },
    Remove,
}

/// How the last action ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalyzeResult {
    /// The condition it was on.
    pub entry: String,
    pub failed: bool,
    pub message: Message,
}

/// What the rows of saved conditions show of the Hub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnalyzeRows {
    pub origin: String,
    /// The condition an action is running on.
    pub busy: Option<String>,
    pub result: Option<AnalyzeResult>,
    /// Goes up when an action ended and the lists are to be read again.
    pub ended: u64,
}

#[derive(Default)]
pub(super) struct AnalyzePosts {
    busy: Option<String>,
    result: Option<AnalyzeResult>,
    ended: u64,
    /// Counts the results, so that a timer clears only its own.
    shown: u64,
}

/// The saved conditions of one keyboard, as [`replace_link`] sees them.
struct Conditions {
    stores: StoreContext,
    uid: String,
}

impl Entries for Conditions {
    fn list(&self) -> Option<Vec<Linked>> {
        let entries = list_analyze_filters(&self.stores, &self.uid)
            .inspect_err(|err| log::warn!("[hub] the saved conditions could not be listed: {err}"))
            .ok()?;
        let linked = |entry: &pipette_entry_store::Entry| {
            let link = link_of(entry);
            Some(Linked { id: entry.id()?.to_string_lossy().into_owned(), own: link.clone(), shown: link })
        };
        Some(entries.iter().filter_map(linked).collect())
    }

    fn link(&self, id: &str, link: &HubLink) -> bool {
        let set = match link {
            HubLink::Public(post) => set_analyze_filter_hub_post_id(&self.stores, &self.uid, id, Some(post)),
            HubLink::Private(link) => {
                let mut value = Object::new();
                value.insert("id", Value::from(link.id.as_str()));
                value.insert("url", Value::from(link.url.as_str()));
                value.insert("expiresAt", link.expires_at.as_deref().map_or(Value::Null, Value::from));
                set_analyze_filter_hub_private(&self.stores, &self.uid, id, Some(Value::Object(value)))
            }
        };
        set.inspect_err(|err| log::warn!("[hub] the link of a post could not be recorded: {err}")).is_ok()
    }
}

impl Conditions {
    fn link_of(&self, id: &str) -> Option<Option<HubLink>> {
        self.list()?.into_iter().find(|entry| entry.id == id).map(|entry| entry.own)
    }

    fn unlink(&self, id: &str, link: &HubLink) {
        let cleared = match link {
            HubLink::Public(_) => set_analyze_filter_hub_post_id(&self.stores, &self.uid, id, None),
            HubLink::Private(_) => set_analyze_filter_hub_private(&self.stores, &self.uid, id, None),
        };
        if let Err(err) = cleared {
            log::warn!("[hub] the link of a removed post could not be cleared: {err}");
        }
    }
}

/// The layouts and key geometry of a post's Layout Comparison
/// (`resolveLayoutComparisonInputs`): `None` without a keymap snapshot of the
/// period, the source layout or a second one.
fn comparison_inputs(
    stores: &StoreContext,
    analytics_data: &std::path::Path,
    own: &str,
    uid: &str,
    wanted: &ComparisonRequest,
) -> Option<Value> {
    let (from, to) = (wanted.from_ms as f64, wanted.to_ms as f64);
    let snapshot = get_keymap_snapshot_for_range(analytics_data, uid, own, from, to)
        .inspect_err(|err| log::warn!("[hub] the keymap of the period could not be read: {err}"))
        .ok()?;
    if matches!(snapshot, Value::Null) {
        return None;
    }
    let keys = snapshot.as_object()?.get("layout").and_then(Value::as_object).and_then(|l| l.get("keys"));
    let keys = match keys {
        Some(Value::Array(keys)) => Value::Array(keys.clone()),
        _ => Value::Array(Vec::new()),
    };
    let names: Vec<(String, String)> = list_key_labels(stores, false)
        .inspect_err(|err| log::warn!("[hub] the key labels could not be listed: {err}"))
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| {
            let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_owned);
            Some((text("id")?, text("name")?))
        })
        .collect();
    let named = |id: &str| {
        let mut layout = comparison_layout(stores, id)?.as_object()?.clone();
        let name = if id == BUILTIN_QWERTY_LAYOUT_ID {
            Some(BUILTIN_QWERTY_LAYOUT_NAME)
        } else {
            names.iter().find(|(have, _)| have == id).map(|(_, name)| name.as_str())
        };
        if let Some(name) = name {
            layout.insert("name", Value::from(name));
        }
        Some(Value::Object(layout))
    };
    let source = comparison_layout(stores, &wanted.source)?;
    let targets: Vec<Value> =
        std::iter::once(&wanted.source).chain(&wanted.targets).filter_map(|id| named(id)).collect();
    if targets.len() < 2 {
        return None;
    }
    let metrics = LAYOUT_COMPARISON_PHASE_1_METRICS.iter().map(|&metric| Value::from(metric)).collect();
    let mut inputs = Object::new();
    inputs.insert("source", source);
    inputs.insert("targets", Value::Array(targets));
    inputs.insert("metrics", Value::Array(metrics));
    inputs.insert("kleKeys", keys);
    Some(Value::Object(inputs))
}

/// The handlers' parameters of `post` of the condition `id` of `uid`.
fn params(comparison: Option<Value>, uid: &str, id: &str, post: &AnalyzePost) -> Result<Value, String> {
    let card = analyze_card(&post.product_name, &post.range_label, 0, &post.device_label)
        .map_err(|err| err.to_string())?;
    let texts = |list: &[String]| Value::Array(list.iter().map(|t| Value::from(t.as_str())).collect());
    let mut keyboard = Object::new();
    keyboard.insert("productName", Value::from(post.product_name.as_str()));
    keyboard.insert("vendorId", Value::Number(post.vendor_id as f64));
    keyboard.insert("productId", Value::Number(post.product_id as f64));
    let fingers: Object = post
        .fingers
        .iter()
        .map(|(at, finger)| (JsString::from(at.as_str()), Value::from(finger.as_str())))
        .collect();
    let mut params = Object::new();
    params.insert("uid", Value::from(uid));
    params.insert("entryId", Value::from(id));
    params.insert("title", Value::from(post.title.as_str()));
    params.insert("thumbnailBase64", Value::from(STANDARD.encode(card)));
    params.insert("keyboard", Value::Object(keyboard));
    params.insert("fingerOverrides", Value::Object(fingers));
    params.insert("layoutComparisonInputs", comparison.unwrap_or(Value::Null));
    params.insert("categories", texts(&post.categories));
    params.insert("appDataApps", texts(&post.app_data_apps));
    Ok(Value::Object(params))
}

/// One condition on its way to the Hub.
struct Job {
    hub: Arc<Hub>,
    analytics: Arc<TypingAnalytics>,
    conditions: Conditions,
    id: String,
}

impl Job {
    async fn params(&self, post: AnalyzePost) -> Result<Value, String> {
        let ready = self.analytics.ready().await.map_err(|err| err.to_string())?;
        let own = ready.machine_hash.clone();
        let data = self.analytics.user_data().to_path_buf();
        let (stores, uid, id) =
            (self.conditions.stores.clone(), self.conditions.uid.clone(), self.id.clone());
        let made = tokio::task::spawn_blocking(move || {
            let wanted = post.comparison.clone();
            let comparison = wanted.and_then(|wanted| comparison_inputs(&stores, &data, &own, &uid, &wanted));
            params(comparison, &uid, &id, &post)
        });
        made.await.map_err(|err| err.to_string())?
    }

    /// Sends `params` as a new post, or over `update`.
    async fn send(&self, params: &Value, visibility: Upload, update: Option<&str>) -> Result<Object, String> {
        let source = TypingAnalyticsSource(Arc::clone(&self.analytics));
        let stores = &self.conditions.stores;
        let posts = AnalyticsPosts { token: self.hub.token(), store: stores, source: &source };
        let mut params = params.as_object().cloned().unwrap_or_default();
        if let Some(post) = update {
            params.insert("postId", Value::from(post));
        }
        if let Upload::Private { days } = visibility {
            params.insert("expiresInDays", Value::Number(f64::from(days)));
        }
        let params = Value::Object(params);
        let answer = match (visibility, update) {
            (Upload::Private { .. }, _) => posts.upload_private(&params).await,
            (Upload::Public, Some(_)) => posts.update(&params).await,
            (Upload::Public, None) => posts.upload(&params).await,
        };
        outcome(answer)
    }

    /// The link a successful `answer` of [`Self::send`] gives.
    fn linked(answer: &Object, visibility: Upload) -> Option<HubLink> {
        let text = |key: &str| answer.get(key).and_then(Value::as_str).map(str::to_owned);
        match visibility {
            Upload::Public => text("postId").map(HubLink::Public),
            Upload::Private { .. } => Some(HubLink::Private(PrivateLink {
                id: text("id").unwrap_or_default(),
                url: text("url").unwrap_or_default(),
                expires_at: text("expiresAt"),
            })),
        }
    }

    async fn publish(&self, post: AnalyzePost, visibility: Upload, current: Option<HubLink>) -> Done {
        let fallback = if current.is_some() { "hub.updateFailed" } else { "hub.uploadFailed" };
        let fail = move |error| Failure { error, fallback };
        let params = self.params(post).await.map_err(fail)?;
        // A public post that stays public keeps its address.
        if let (Some(HubLink::Public(post)), Upload::Public) = (&current, visibility) {
            self.send(&params, visibility, Some(post)).await.map_err(fail)?;
            return Ok("hub.updateSuccess");
        }
        let answer = self.send(&params, visibility, None).await.map_err(fail)?;
        let next = Self::linked(&answer, visibility);
        let Some(next) = next else { return Err(fail(String::new())) };
        let done = if current.is_some() { "hub.updateSuccess" } else { "hub.uploadSuccess" };
        // A new public post is linked by the handler, which does not tell when
        // it could not: a post the condition does not come to link is deleted.
        let replaced =
            replace_link(self.hub.token(), &self.conditions, &self.id, current.as_ref(), &next).await;
        replacement(replaced, done, fallback)
    }

    /// `None` when the condition is gone, or has nothing to remove.
    async fn run(self, action: AnalyzeAction) -> Option<Done> {
        let current = self.conditions.link_of(&self.id)?;
        match action {
            // Nothing is sent when what was asked about has changed meanwhile.
            AnalyzeAction::Publish { shown, .. } if shown != current => {
                let fallback = if shown.is_some() { "hub.updateFailed" } else { "hub.uploadFailed" };
                Some(Err(Failure { error: String::new(), fallback }))
            }
            AnalyzeAction::Publish { post, upload, .. } => Some(self.publish(*post, upload, current).await),
            AnalyzeAction::Remove => {
                let current = current?;
                if !self.hub.token().delete(&current).await {
                    return Some(Err(Failure { error: String::new(), fallback: "hub.removeFailed" }));
                }
                self.conditions.unlink(&self.id, &current);
                Some(Ok("hub.removeSuccess"))
            }
        }
    }
}

/// Asks how the post of `post` of the condition `id` of `uid` is to be
/// shown, then sends it: a new one, or with `current` the update of the one it
/// links.
pub fn ask_analyze_upload(
    hub: Entity<HubModel>,
    uid: String,
    id: String,
    post: Box<AnalyzePost>,
    current: Option<&HubLink>,
    cx: &mut App,
) {
    let shown = current.cloned();
    let current = current.map(|link| match link {
        HubLink::Public(_) => Visibility::Public,
        HubLink::Private(_) => Visibility::Private,
    });
    let reply = move |upload, cx: &mut App| {
        let action = AnalyzeAction::Publish { post, upload, shown };
        hub.update(cx, |hub, cx| hub.run_analyze(uid, id, action, cx));
    };
    confirm::model(cx).update(cx, |confirm, cx| confirm.ask(current, reply, cx));
}

impl HubModel {
    /// What the rows of saved conditions show.
    pub fn analyze_rows(&self) -> AnalyzeRows {
        AnalyzeRows {
            origin: self.origin(),
            busy: self.analyze.busy.clone(),
            result: self.analyze.result.clone(),
            ended: self.analyze.ended,
        }
    }

    /// Does `action` with the condition `id` of `uid`. Ignored while another
    /// action on a condition runs.
    pub fn run_analyze(&mut self, uid: String, id: String, action: AnalyzeAction, cx: &mut Context<Self>) {
        if self.analyze.busy.is_some() {
            return;
        }
        let conditions = Conditions { stores: self.services.stores.clone(), uid };
        let analytics = Arc::clone(&self.services.analytics);
        let job = Job { hub: self.hub(), analytics, conditions, id: id.clone() };
        self.analyze.busy = Some(id.clone());
        self.analyze.result = None;
        let running = self.services.spawn(job.run(action));
        cx.spawn(async move |this, cx| {
            let done = running.await.unwrap_or_else(|err| {
                log::error!("[hub] a condition's action ended without an outcome: {err}");
                None
            });
            let shown = this.update(cx, |this, cx| {
                this.analyze.busy = None;
                this.analyze.ended += 1;
                this.analyze.shown += 1;
                this.analyze.result = done.map(|done| match done {
                    Ok(key) => {
                        AnalyzeResult { entry: id, failed: false, message: Message::Key(key.to_owned()) }
                    }
                    Err(Failure { error, fallback }) => {
                        let message =
                            localized(Some(&error).filter(|e| !e.is_empty()).map(String::as_str), fallback);
                        AnalyzeResult { entry: id, failed: true, message }
                    }
                });
                cx.notify();
                this.analyze.shown
            });
            let Ok(shown) = shown else { return };
            cx.background_executor().timer(RESULT_SHOWN).await;
            let _ = this.update(cx, |this, cx| {
                if this.analyze.shown == shown {
                    this.analyze.result = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Deletes the post `link` of a condition that was deleted, unless
    /// another one of `uid` links it.
    pub fn drop_analyze_post(&mut self, uid: String, link: HubLink, cx: &mut Context<Self>) {
        let hub = self.hub();
        let conditions = Conditions { stores: self.services.stores.clone(), uid };
        let work = async move { is_unlinked(&link, &conditions) && hub.token().delete(&link).await };
        self.ask(cx, work, |_, _, _| {});
    }
}
