// SPDX-License-Identifier: GPL-2.0-or-later
//! The account on the Pipette Hub (useHubState.ts): whether the Hub is on,
//! signed in and answering, the name posts are shown under, and what keeps
//! it from being used. The requests are those of `pipette-hub`, on the Hub
//! the services hold; they run off the main thread.

pub mod analyze;
pub mod confirm;
mod errors;
pub mod favorites;
pub mod layouts;
pub mod replace;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription};
use pipette_hub::account;
use pipette_hub::posts::{self, MyPostsParams};
use pipette_hub::token::{
    HUB_ERROR_ACCOUNT_DEACTIVATED, HUB_ERROR_DISPLAY_NAME_CONFLICT, HUB_ERROR_RATE_LIMITED,
};
use pipette_js_json::{Object, Value};
use pipette_services::Services;
use pipette_services::hub::Hub;
use pipette_session::Mode;

pub use errors::localized;

use super::app_state;
use super::config::ConfigModel;
use super::packs::{Message, PackKind};
use super::session::SessionModel;
use super::settings_sync::{self, SyncModel};

/// The fields of a `{success, ...}` answer, or why it failed.
pub(super) fn outcome(answer: Value) -> Result<Object, String> {
    let object = answer.as_object().cloned().unwrap_or_default();
    if object.get("success") == Some(&Value::Bool(true)) {
        return Ok(object);
    }
    let error = object.get("error").and_then(Value::as_str);
    Err(error.unwrap_or_default().to_owned())
}

/// The `display_name` of the answer's `user`; `None` when it has no user.
fn user_name(answer: &Object) -> Option<Option<String>> {
    let user = answer.get("user")?.as_object()?;
    Some(user.get("display_name").and_then(Value::as_str).map(str::to_owned))
}

/// A page of the account's posts: the Hub's first, unless told otherwise.
async fn my_posts(hub: &Hub, params: MyPostsParams) -> Result<Object, String> {
    outcome(posts::fetch_my_posts(hub.token(), params).await)
}

/// One of the account's posts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyPost {
    pub id: String,
    pub title: String,
    pub keyboard: String,
    pub created_at: String,
    /// What was posted (`post_type`); empty when the Hub does not say.
    pub kind: String,
}

/// The posts of an answer of [`my_posts`].
fn posts_of(answer: &Object) -> Vec<MyPost> {
    let post = |value: &Value| {
        let object = value.as_object()?;
        let text = |key: &str| object.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let id = object.get("id")?.as_str()?.to_owned();
        Some(MyPost {
            id,
            title: text("title"),
            keyboard: text("keyboard_name"),
            created_at: text("created_at"),
            kind: text("post_type"),
        })
    };
    let Some(Value::Array(listed)) = answer.get("posts") else { return Vec::new() };
    listed.iter().filter_map(post).collect()
}

/// How many posts a page holds once one was renamed or deleted
/// (`DEFAULT_PER_PAGE`).
const PER_PAGE: f64 = 10.;

/// The address of the Hub's page `route/post` under `origin`.
pub fn page_address(origin: &str, route: &str, post: &str) -> String {
    // As `encodeURIComponent` writes it.
    let id: String = post
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect();
    format!("{}/{route}/{id}", origin.trim_end_matches('/'))
}

fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// What a change of the display name came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameSaved(pub Result<(), String>);

/// The Hub's times of the posts of one kind of installed packs.
#[derive(Default)]
struct Checked {
    at: Option<Instant>,
    asking: bool,
    /// Each post asked about, with its time; `None` for one that is gone.
    times: HashMap<String, Option<String>>,
}

#[derive(Default)]
struct Account {
    /// The Hub has answered for this account.
    connected: bool,
    display_name: Option<String>,
    /// The name of a new account is taken by another.
    conflict: bool,
    deactivated: bool,
    posts: Vec<MyPost>,
}

struct Held(Entity<HubModel>);

impl Global for Held {}

pub struct HubModel {
    services: Arc<Services>,
    hub: Arc<Hub>,
    config: Entity<ConfigModel>,
    sync: Entity<SyncModel>,
    account: Account,
    /// Kept here so that a window opened again does not ask again at once.
    checked: HashMap<PackKind, Checked>,
    favorites: favorites::FavoritePosts,
    layouts: layouts::LayoutPosts,
    analyze: analyze::AnalyzePosts,
    session: Entity<SessionModel>,
    /// Whether the Hub was on and signed in when last looked at.
    usable: (bool, bool),
    /// Goes up when the account may have changed, so that what was asked for
    /// the earlier one is dropped.
    generation: u64,
    _follow: [Subscription; 3],
}

impl EventEmitter<NameSaved> for HubModel {}

/// The one [`HubModel`] of the app.
pub fn model(cx: &mut App) -> Entity<HubModel> {
    if let Some(held) = cx.try_global::<Held>() {
        return held.0.clone();
    }
    let sync = settings_sync::model(cx);
    if !sync.read(cx).loaded() {
        sync.update(cx, |sync, cx| sync.open(cx));
    }
    let state = app_state(cx);
    let services = Arc::clone(&state.backend().services);
    let config = state.config.clone();
    let session = state.session.clone();
    let model = cx.new(|cx| {
        let follow = [
            cx.observe(&sync, |this: &mut HubModel, _, cx| this.follow(cx)),
            cx.observe(&config, |this: &mut HubModel, _, cx| this.follow(cx)),
            cx.observe(&session, |this: &mut HubModel, _, cx| this.follow_keyboard(cx)),
        ];
        let mut this = HubModel {
            hub: Arc::clone(&services.hub),
            services,
            config,
            sync,
            account: Account::default(),
            checked: HashMap::new(),
            favorites: favorites::FavoritePosts::default(),
            layouts: layouts::LayoutPosts::default(),
            analyze: analyze::AnalyzePosts::default(),
            session,
            usable: (false, false),
            generation: 0,
            _follow: follow,
        };
        this.follow_keyboard(cx);
        this.follow(cx);
        this
    });
    cx.set_global(Held(model.clone()));
    model
}

impl HubModel {
    pub fn enabled(&self, cx: &App) -> bool {
        self.config.read(cx).flag("hubEnabled")
    }

    pub fn authenticated(&self, cx: &App) -> bool {
        self.sync.read(cx).data(cx).authenticated
    }

    /// On, signed in and answering.
    pub fn ready(&self, cx: &App) -> bool {
        self.enabled(cx) && self.authenticated(cx) && self.account.connected
    }

    /// Whether the Hub answers, as the status bar tells it: nothing while
    /// signed out.
    pub fn status(&self, cx: &App) -> Option<bool> {
        self.authenticated(cx).then_some(self.account.connected)
    }

    /// Whether posts can be written: they are shown under a display name.
    pub fn can_write(&self, cx: &App) -> bool {
        let named = self.account.display_name.as_deref().is_some_and(|name| !name.trim().is_empty());
        self.ready(cx) && named
    }

    pub fn display_name(&self) -> Option<&str> {
        self.account.display_name.as_deref()
    }

    pub fn conflict(&self) -> bool {
        self.account.conflict
    }

    pub fn deactivated(&self) -> bool {
        self.account.deactivated
    }

    pub fn my_posts(&self) -> &[MyPost] {
        &self.account.posts
    }

    /// Asks for the posts again, after one was changed.
    pub fn refresh_posts(&mut self, cx: &mut Context<Self>) {
        self.refresh_keyboard_posts(cx);
        let hub = self.hub();
        let params = MyPostsParams { page: Some(1.), per_page: Some(PER_PAGE) };
        self.ask(cx, async move { my_posts(&hub, params).await }, |this, posts, _| this.answered(posts));
    }

    /// The address of the Hub, for the links to it.
    pub fn origin(&self) -> String {
        account::origin(self.hub.http())
    }

    /// The Hub the requests go to.
    pub(super) fn hub(&self) -> Arc<Hub> {
        Arc::clone(&self.hub)
    }

    /// Takes the name of the keyboard that is open, and asks for its posts
    /// when it is another one.
    fn follow_keyboard(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.session.read(cx).snapshot();
        let connection = &snapshot.connection;
        // A dummy or a file has no posts of its own.
        let name = (connection.mode() == Some(Mode::Device) && snapshot.keyboard.is_some())
            .then(|| connection.device().map(|device| device.info.product_name.clone()))
            .flatten()
            .filter(|name| !name.is_empty());
        if name == self.layouts.keyboard {
            return;
        }
        self.layouts.keyboard = name;
        self.layouts.posts.clear();
        self.refresh_keyboard_posts(cx);
        cx.notify();
    }

    /// Asks for the posts of the open keyboard.
    fn refresh_keyboard_posts(&mut self, cx: &mut Context<Self>) {
        self.layouts.listing += 1;
        let listing = self.layouts.listing;
        let usable = self.usable == (true, true);
        let Some(name) = self.layouts.keyboard.clone().filter(|_| usable) else {
            self.layouts.posts.clear();
            return;
        };
        let hub = self.hub();
        let work = async move { outcome(posts::fetch_my_keyboard_posts(hub.token(), Some(&name)).await) };
        self.ask(cx, work, move |this, answer, _| {
            if this.layouts.listing == listing {
                this.layouts.posts = answer.ok().as_ref().map(posts_of).unwrap_or_default();
            }
        });
    }

    /// Asks the Hub about the account when it came to be on and signed in,
    /// and forgets the account when it no longer is.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let usable = (self.enabled(cx), self.authenticated(cx));
        if usable == self.usable {
            return;
        }
        // A sign-out also forgets that the account was deactivated.
        if !usable.1 {
            self.account = Account::default();
        }
        self.usable = usable;
        self.generation += 1;
        self.account.connected = false;
        if usable == (true, true) {
            self.connect(cx);
        }
        self.refresh_keyboard_posts(cx);
        cx.notify();
    }

    /// Runs `work` on the services' runtime and takes its outcome here,
    /// unless the account changed meanwhile.
    fn ask<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let generation = self.generation;
        let running = self.services.spawn(work);
        cx.spawn(async move |this, cx| match running.await {
            Ok(answer) => {
                let _ = this.update(cx, |this, cx| {
                    if this.generation == generation {
                        done(this, answer, cx);
                        cx.notify();
                    }
                });
            }
            Err(err) => log::error!("[hub] a request ended without an answer: {err}"),
        })
        .detach();
    }

    /// Looks whether the Hub answers for the account, then for its name.
    fn connect(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub();
        let work = async move {
            let posts = my_posts(&hub, MyPostsParams::default()).await;
            let user = outcome(account::fetch_auth_me(hub.token()).await);
            (posts, user)
        };
        self.ask(cx, work, |this, (posts, user), _| {
            this.answered(posts);
            if let Some(name) = user.ok().as_ref().and_then(user_name) {
                this.account.display_name = name;
            }
        });
    }

    /// Takes how the Hub answered for the account.
    fn answered(&mut self, posts: Result<Object, String>) {
        match posts {
            Ok(answer) => {
                self.account.posts = posts_of(&answer);
                self.account.connected = true;
                self.account.conflict = false;
                self.account.deactivated = false;
            }
            Err(error) => {
                self.account.connected = false;
                self.account.posts.clear();
                match error.as_str() {
                    HUB_ERROR_DISPLAY_NAME_CONFLICT => self.account.conflict = true,
                    HUB_ERROR_ACCOUNT_DEACTIVATED => self.account.deactivated = true,
                    _ => {}
                }
            }
        }
    }

    /// Changes the display name; answered with [`NameSaved`].
    pub fn save_name(&mut self, name: &str, cx: &mut Context<Self>) {
        let (hub, name) = (self.hub(), name.to_owned());
        let work = async move { outcome(account::patch_auth_me(hub.token(), Some(&name)).await) };
        self.ask(cx, work, |this, answer, cx| {
            let saved = answer.and_then(|answer| {
                this.account.display_name = user_name(&answer).ok_or_else(String::new)?;
                Ok(())
            });
            cx.emit(NameSaved(saved));
        });
    }

    /// Signs in to the Hub under `name` after the account's own name was
    /// taken; answered with [`NameSaved`].
    pub fn resolve_conflict(&mut self, name: &str, cx: &mut Context<Self>) {
        let (hub, name) = (self.hub(), name.to_owned());
        let work = async move {
            account::set_auth_display_name(hub.token(), Some(&name));
            let user = outcome(account::fetch_auth_me(hub.token()).await);
            // While the name is still set: a token asked for without it
            // would meet the same conflict.
            let posts = match &user {
                Ok(_) => Some(my_posts(&hub, MyPostsParams::default()).await),
                Err(_) => None,
            };
            account::set_auth_display_name(hub.token(), None);
            (user, posts)
        };
        self.ask(cx, work, |this, (user, posts), cx| match user {
            Ok(user) => {
                if let Some(name) = user_name(&user) {
                    this.account.conflict = false;
                    this.account.display_name = name;
                }
                if let Some(posts) = posts {
                    this.answered(posts);
                }
                cx.emit(NameSaved(Ok(())));
            }
            Err(err) => cx.emit(NameSaved(Err(err))),
        });
    }

    /// Whether the posts of `kind` are to be asked about now: not while they
    /// are being, nor within `fresh_for` of the last answer.
    pub(super) fn take_check(&mut self, kind: PackKind, fresh_for: Duration) -> bool {
        let checked = self.checked.entry(kind).or_default();
        if checked.asking || checked.at.is_some_and(|at| at.elapsed() < fresh_for) {
            return false;
        }
        checked.asking = true;
        true
    }

    pub(super) fn check_failed(&mut self, kind: PackKind) {
        self.checked.entry(kind).or_default().asking = false;
    }

    /// The Hub answered about `posts` with the times `found`.
    pub(super) fn checked(
        &mut self,
        kind: PackKind,
        posts: &[String],
        found: Vec<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let found: HashMap<String, String> = found.into_iter().collect();
        let checked = self.checked.entry(kind).or_default();
        checked.asking = false;
        checked.at = Some(Instant::now());
        checked.times = posts.iter().map(|post| (post.clone(), found.get(post).cloned())).collect();
        cx.notify();
    }

    pub(super) fn checked_time(&self, kind: PackKind, post: &str) -> Option<Option<&str>> {
        self.checked.get(&kind)?.times.get(post).map(Option::as_deref)
    }

    /// What a failed action on a post is told as (hub-result-error.ts): the
    /// Hub's own words, or `fallback`. A deactivated account is taken note of.
    pub(super) fn result_message(&mut self, error: &str, fallback: &str, cx: &mut Context<Self>) -> Message {
        match error {
            HUB_ERROR_ACCOUNT_DEACTIVATED => {
                self.mark_deactivated(cx);
                Message::Key("hub.accountDeactivated".to_owned())
            }
            HUB_ERROR_RATE_LIMITED => Message::Key("hub.rateLimited".to_owned()),
            "" => Message::Key(fallback.to_owned()),
            text => Message::Text(text.to_owned()),
        }
    }

    /// An action found the account deactivated.
    pub fn mark_deactivated(&mut self, cx: &mut Context<Self>) {
        self.account.connected = false;
        self.account.deactivated = true;
        self.account.posts.clear();
        cx.notify();
    }
}
