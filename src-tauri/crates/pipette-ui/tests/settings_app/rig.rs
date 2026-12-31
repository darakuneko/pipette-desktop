// SPDX-License-Identifier: GPL-2.0-or-later
//! The app set up as the program sets it up, on a temporary userData
//! directory, with a Drive, a key store, a token endpoint and a notice server
//! that are all in memory.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::test::{ElementSnapshot, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, ElementId, ScrollDelta, TestAppContext, Window, point, px,
};
use pipette_app_config::AppConfigStore;
use pipette_net::{HttpError, HttpReply, HttpRequest};
use pipette_secret_store::MemoryKeystore;
use pipette_services::owner::UserDataLock;
use pipette_services::test_support::Fakes;
use pipette_services::{Services, sync};
use pipette_ui::state::settings_notices::{self, NoticeSource};
use pipette_ui::state::{self, Backend, BackendDeps, FRAME, app_state};
use tempfile::TempDir;

use crate::drive::Drive;
use crate::os::{self, Answer, Asked};
use crate::wire::{Plug, service};

const WAIT: Duration = Duration::from_secs(60);
/// An id_token whose `sub` is `me`.
const ID_TOKEN: &str = "x.eyJzdWIiOiJtZSJ9.x";

/// What outlives a run of the app: Google Drive and this machine's key store.
#[derive(Clone)]
pub struct World {
    pub drive: Arc<Drive>,
    pub keystore: Arc<MemoryKeystore>,
}

impl World {
    pub fn new() -> Self {
        Self { drive: Arc::new(Drive::new()), keystore: Arc::new(MemoryKeystore::default()) }
    }
}

/// The token endpoint: every request gets new tokens of `me`.
fn token_endpoint(_: HttpRequest) -> Result<HttpReply, HttpError> {
    let body =
        format!(r#"{{"access_token":"a","refresh_token":"r","expires_in":3600,"id_token":"{ID_TOKEN}"}}"#);
    Ok(HttpReply { status: 200, retry_after: None, content_type: None, body: body.into_bytes() })
}

fn fakes(world: &World) -> Fakes {
    let mut auth = sync::auth_config(
        "http://127.0.0.1:9/auth".to_owned(),
        "http://127.0.0.1:9/token".to_owned(),
        Arc::new(token_endpoint),
    );
    auth.hub_test_account = Arc::new(|| None);
    Fakes { keystore: Arc::clone(&world.keystore) as _, auth, drive: Arc::clone(&world.drive) as _ }
}

pub struct Rig {
    pub dir: TempDir,
    pub world: World,
    window: Option<AnyWindowHandle>,
}

/// Starts the app on a fresh userData directory with `config` in its
/// `config.json` (empty for the defaults), and opens the window.
pub fn start(cx: &mut TestAppContext, config: &str) -> Rig {
    let dir = TempDir::new().unwrap();
    if !config.is_empty() {
        std::fs::write(dir.path().join("config.json"), config).unwrap();
    }
    start_in(cx, dir, World::new())
}

/// Starts the app on `dir`, as the next launch does.
pub fn start_in(cx: &mut TestAppContext, dir: TempDir, world: World) -> Rig {
    // The session and the services answer from threads of their own.
    cx.executor().allow_parking();
    let user_data = dir.path().to_path_buf();
    let lock = UserDataLock::take(&user_data).unwrap();
    let config = Arc::new(AppConfigStore::open(&user_data));
    let hid = service(&Plug::new());
    let deps = BackendDeps { user_data, lock, config, hid };
    let fakes = fakes(&world);
    let (backend, received) =
        Backend::start_with(deps, move |deps| Services::with_fakes(deps, fakes)).unwrap();
    let asked = std::rc::Rc::new(Asked::default());
    asked.answer.set(Answer::Shown);
    let hooks = os::hooks(&asked, backend.inbound());
    cx.update(|cx| {
        pipette_ui::app::init(cx);
        state::init(backend, received, hooks, cx);
        // Offline until a test gives the notices.
        set_notices(cx, Err(()));
    });
    cx.run_until_parked();
    let mut rig = Rig { dir, world, window: None };
    rig.open_window(cx);
    rig
}

/// What the notice server answers: the body, or no network.
pub fn set_notices(cx: &mut App, answer: Result<&'static str, ()>) {
    let requester = move |_: HttpRequest| match answer {
        Ok(body) => Ok(HttpReply {
            status: 200,
            retry_after: None,
            content_type: Some("application/json".to_owned()),
            body: body.as_bytes().to_vec(),
        }),
        Err(()) => Err(HttpError::Network("offline".to_owned())),
    };
    let source = NoticeSource { url: "http://127.0.0.1:9/".to_owned(), requester: Arc::new(requester) };
    settings_notices::model(cx).update(cx, |model, _| model.set_source(source));
}

/// The value of `name` in the query of `url`.
fn query(url: &str, name: &str) -> String {
    let (_, query) = url.split_once('?').expect("a query");
    let value = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
        .expect("the value");
    let mut bytes = value.bytes();
    let mut decoded = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let hex = [bytes.next().unwrap(), bytes.next().unwrap()];
            decoded.push(u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap());
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).unwrap()
}

/// The redirect of the browser after the user agreed on the sign-in page.
fn agree(url: &str) {
    let redirect = query(url, "redirect_uri");
    let state = query(url, "state");
    let address = redirect.trim_start_matches("http://").split('/').next().unwrap().to_owned();
    let mut stream = TcpStream::connect(address).unwrap();
    let request = format!("GET /?code=abc&state={state} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
}

impl Rig {
    pub fn user_data(&self) -> &Path {
        self.dir.path()
    }

    pub fn open_window(&mut self, cx: &mut TestAppContext) {
        cx.update(|cx| state::open_main_window(cx).detach());
        cx.run_until_parked();
        self.window = cx.update(|cx| state::main_window(cx));
        assert!(self.window.is_some(), "the window opened");
        self.frame(cx);
    }

    pub fn close_window(&mut self, cx: &mut TestAppContext) {
        let window = self.window.take().expect("a window");
        cx.update_window(window, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
    }

    pub fn with<R>(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let window = self.window.expect("a window");
        let result = cx.update_window(window, |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        result
    }

    pub fn frame(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        for _ in 0..2 {
            let Some(handle) = self.window else { return };
            if !cx.update(|cx| cx.windows().contains(&handle)) {
                return;
            }
            self.with(cx, |window, cx| window.render_frame(cx));
        }
    }

    /// Lets the app run until `done`, giving its threads time to answer.
    pub fn wait(
        &self,
        cx: &mut TestAppContext,
        what: &str,
        mut done: impl FnMut(&Rig, &mut TestAppContext) -> bool,
    ) {
        let until = Instant::now() + WAIT;
        loop {
            cx.run_until_parked();
            cx.executor().advance_clock(FRAME);
            self.frame(cx);
            if done(self, cx) {
                return;
            }
            assert!(Instant::now() < until, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn exists(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) -> bool {
        let id = id.into();
        self.with(cx, |window, _| window.try_find(id).is_some())
    }

    pub fn wait_for(&self, cx: &mut TestAppContext, id: &'static str) {
        self.wait(cx, id, |rig, cx| rig.exists(cx, id));
    }

    pub fn find(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) -> ElementSnapshot {
        let id = id.into();
        self.with(cx, |window, _| window.find(id))
    }

    pub fn label(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) -> String {
        self.find(cx, id).label().unwrap_or_default().to_owned()
    }

    pub fn click(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) {
        let id = id.into();
        self.with(cx, |window, cx| window.click(id, cx));
        self.frame(cx);
    }

    /// Scrolls the panel `panel` until `id` can be pressed, and presses it.
    pub fn click_in(&self, cx: &mut TestAppContext, panel: &'static str, id: impl Into<ElementId>) {
        let id = id.into();
        for _ in 0..40 {
            let wanted = id.clone();
            let shown = self.with(cx, |window, _| window.try_find(wanted).is_some_and(|e| e.visible()));
            if shown {
                break;
            }
            self.with(cx, |window, cx| {
                window.scroll(panel, ScrollDelta::Pixels(point(px(0.), px(-80.))), cx);
            });
            self.frame(cx);
        }
        self.click(cx, id);
    }

    pub fn type_text(&self, cx: &mut TestAppContext, text: &str) {
        self.with(cx, |window, cx| window.input(text, cx));
        self.frame(cx);
    }

    /// Opens the Settings window on its Data tab.
    pub fn open_sync_settings(&self, cx: &mut TestAppContext) {
        self.click(cx, "settings-button");
        self.click(cx, "settings-tab-data");
    }

    /// Signs in through the fake browser, on the open Data tab.
    pub fn sign_in(&self, cx: &mut TestAppContext) {
        self.wait_for(cx, "sync-sign-in");
        self.click(cx, "sync-sign-in");
        self.wait(cx, "the sign-in page", |_, cx| cx.opened_url().is_some());
        agree(&cx.opened_url().unwrap());
        self.wait_for(cx, "sync-auth-status");
    }

    /// Types `password` into the form and saves it.
    pub fn save_password(&self, cx: &mut TestAppContext, password: &str) {
        self.wait_for(cx, "sync-password-input");
        self.click_in(cx, "settings-panel", "sync-password-input");
        self.type_text(cx, password);
        self.wait(cx, "the rating", |rig, cx| rig.exists(cx, "sync-password-strength"));
        self.click_in(cx, "settings-panel", "sync-password-save");
    }

    /// The stored sync password, read as the services read it.
    pub fn stored_password(&self, cx: &mut TestAppContext) -> Option<String> {
        cx.update(|cx| {
            let backend = app_state(cx).backend();
            let secrets = Arc::clone(&backend.services.secrets.secrets);
            backend
                .block_on(async move {
                    secrets.retrieve_string(pipette_secret_store::SecretKind::SyncPassword).await
                })
                .unwrap()
                .ok()
                .map(|password| password.to_string())
        })
    }

    pub fn config(&self) -> serde_json::Value {
        let text = std::fs::read_to_string(self.user_data().join("config.json")).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// The userData directory copied for a next launch of this test: the lock
    /// on a directory lasts as long as the process.
    pub fn copy_user_data(&self) -> TempDir {
        let next = TempDir::new().unwrap();
        copy(self.user_data(), next.path());
        next
    }
}

/// Whether a next launch does without the file `name`: what the running app
/// holds (Windows refuses to copy what is locked) and makes anew. The typing
/// records' database is built again from the day files when its sync state is
/// missing, so both go together.
fn made_anew(name: &str) -> bool {
    name == "owner.lock" || name == "sync_state.json" || name.starts_with("typing-analytics.db")
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else if entry.path().is_file() && !made_anew(&entry.file_name().to_string_lossy()) {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
