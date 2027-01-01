// SPDX-License-Identifier: GPL-2.0-or-later
//! The app set up as the program sets it up, on a temporary userData
//! directory and the virtual keyboard. Nothing leaves the machine: the key
//! store and Drive are in memory, and the sign-in and Hub requests are
//! refused.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::test::{ElementSnapshot, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, ElementId, Entity, Modifiers, Pixels, Point, ScrollDelta,
    TestAppContext, Window, point, px, size,
};
use pipette_app_config::AppConfigStore;
use pipette_drive::fake::InMemoryDrive;
use pipette_hub::IdTokenSource;
use pipette_hub::fake::FakeHub;
use pipette_layout::MatrixPos;
use pipette_net::{HttpError, HttpRequest, HttpRequester};
use pipette_secret_store::MemoryKeystore;
use pipette_services::owner::UserDataLock;
use pipette_services::test_support::{FakeHubAccess, Fakes};
use pipette_services::{Services, sync};
use pipette_session::Snapshot;
use pipette_ui::keyboard::{KeyboardView, Part, Slot};
use pipette_ui::screens::{KeymapPane, RootView};
use pipette_ui::state::{self, Backend, BackendDeps, FRAME, Inbound, app_state};
use tempfile::TempDir;

use crate::os::{self, Answer, Asked};
use crate::wire::{Plug, service};
use tokio::sync::mpsc::UnboundedSender;

const WAIT: Duration = Duration::from_secs(30);
/// How long a session stays unchanged once a restore is over.
#[cfg(unix)]
const SETTLED: Duration = Duration::from_millis(500);

pub struct Rig {
    pub dir: TempDir,
    pub plug: Arc<Plug>,
    /// What the app asked of the tray and the sign-in entry.
    pub os: Rc<Asked>,
    /// Sends what would come from outside the main thread.
    pub inbound: UnboundedSender<Inbound>,
    window: Option<(AnyWindowHandle, Option<Entity<RootView>>)>,
}

/// Starts the app on a fresh userData directory with `config` in its
/// `config.json` (empty for the defaults), and opens the window.
pub fn start(cx: &mut TestAppContext, config: &str) -> Rig {
    let dir = TempDir::new().unwrap();
    if !config.is_empty() {
        std::fs::write(dir.path().join("config.json"), config).unwrap();
    }
    start_in(cx, dir, Plug::new())
}

/// Starts the app on `dir`, as the next launch does.
pub fn start_in(cx: &mut TestAppContext, dir: TempDir, plug: Arc<Plug>) -> Rig {
    let mut rig = launch(cx, dir, plug, Answer::Shown, |_| {});
    rig.open_window(cx);
    rig
}

/// Starts the app on `dir` with its models built only once the session has
/// restored the last keyboard, as a restore that wins against the app's start.
#[cfg(unix)]
pub fn start_restored(cx: &mut TestAppContext, dir: TempDir, plug: Arc<Plug>) -> Rig {
    // Restored, and nothing has changed for a while: no later change would
    // tell the models of the keyboard.
    let restored = |backend: &Backend| {
        let deadline = Instant::now() + WAIT;
        let (mut revision, mut since) = (0, Instant::now());
        loop {
            let snapshot = backend.session.snapshot();
            if snapshot.revision != revision {
                (revision, since) = (snapshot.revision, Instant::now());
            } else if snapshot.settings.is_some() && since.elapsed() >= SETTLED {
                break;
            }
            assert!(Instant::now() < deadline, "the last keyboard was not restored");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let mut rig = launch_with(cx, dir, plug, Answer::Shown, None, restored, |_| {});
    rig.open_window(cx);
    rig
}

/// Starts the app as the program does, with the first window opened or not
/// as the config says, and a tray that answers `answer`.
pub fn start_as_program(cx: &mut TestAppContext, config: &str, answer: Answer) -> Rig {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("config.json"), config).unwrap();
    launch_program(cx, dir, Plug::new(), answer)
}

/// Starts the app on `dir` as the program does.
pub fn launch_program(cx: &mut TestAppContext, dir: TempDir, plug: Arc<Plug>, answer: Answer) -> Rig {
    launch(cx, dir, plug, answer, state::open_first_window)
}

/// Starts the app without opening a window, as a launch whose window fails.
pub fn start_without_window(cx: &mut TestAppContext) -> Rig {
    let dir = TempDir::new().unwrap();
    launch(cx, dir, Plug::new(), Answer::Shown, |_| {})
}

/// What stands for Google's sign-in and Drive, and for the key store.
fn offline() -> Fakes {
    let refused: Arc<dyn HttpRequester> =
        Arc::new(|_: HttpRequest| Err(HttpError::Refused("a test".to_owned())));
    let mut auth = sync::auth_config(
        "http://127.0.0.1:9/auth".to_owned(),
        "http://127.0.0.1:9/token".to_owned(),
        refused,
    );
    auth.hub_test_account = Arc::new(|| None);
    Fakes { keystore: Arc::new(MemoryKeystore::default()), auth, drive: Arc::new(InMemoryDrive::new()) }
}

/// A Hub in memory and the account signed in to it.
struct Online {
    hub: Arc<FakeHub>,
    email: &'static str,
}

/// Starts the app with `config` in its `config.json`, signed in as `email`
/// with every Hub request going to `hub`.
pub fn start_online(cx: &mut TestAppContext, config: &str, hub: &Arc<FakeHub>, email: &'static str) -> Rig {
    let dir = TempDir::new().unwrap();
    if !config.is_empty() {
        std::fs::write(dir.path().join("config.json"), config).unwrap();
    }
    let online = Online { hub: Arc::clone(hub), email };
    let mut rig = launch_with(cx, dir, Plug::new(), Answer::Shown, Some(online), |_| {}, |_| {});
    rig.open_window(cx);
    rig
}

/// Sets the app up, and runs `then` before anything from outside the main
/// thread is taken in.
fn launch(
    cx: &mut TestAppContext,
    dir: TempDir,
    plug: Arc<Plug>,
    answer: Answer,
    then: impl FnOnce(&mut App),
) -> Rig {
    launch_with(cx, dir, plug, answer, None, |_| {}, then)
}

fn launch_with(
    cx: &mut TestAppContext,
    dir: TempDir,
    plug: Arc<Plug>,
    answer: Answer,
    online: Option<Online>,
    ready: impl FnOnce(&Backend),
    then: impl FnOnce(&mut App),
) -> Rig {
    // The session and the services answer from threads of their own.
    cx.executor().allow_parking();
    let user_data = dir.path().to_path_buf();
    let lock = UserDataLock::take(&user_data).unwrap();
    let config = Arc::new(AppConfigStore::open(&user_data));
    let hid = service(&plug);
    let deps = BackendDeps { user_data, lock, config, hid };
    let (backend, received) = Backend::start_with(deps, |deps| match online {
        None => Services::with_fakes(deps, offline()),
        Some(online) => {
            let mut fakes = offline();
            let email = online.email.to_owned();
            fakes.auth.hub_test_account = Arc::new(move || Some(email.clone()));
            let token = format!("test:{}", online.email);
            let id_tokens: Arc<dyn IdTokenSource> = Arc::new(move || Some(token.clone()));
            Services::with_fake_hub(deps, fakes, FakeHubAccess { requester: online.hub, id_tokens })
        }
    })
    .unwrap();
    ready(&backend);
    let asked = Rc::new(Asked::default());
    asked.answer.set(answer);
    let inbound = backend.inbound();
    let hooks = os::hooks(&asked, inbound.clone());
    cx.update(|cx| {
        pipette_ui::app::init(cx);
        state::init(backend, received, hooks, cx);
        then(cx);
    });
    cx.run_until_parked();
    Rig { dir, plug, os: asked, inbound, window: None }
}

impl Rig {
    pub fn user_data(&self) -> &Path {
        self.dir.path()
    }

    pub fn open_window(&mut self, cx: &mut TestAppContext) {
        let opened = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&opened);
        cx.update(|cx| {
            let task = state::open_main_window(cx);
            cx.spawn(async move |_| *slot.borrow_mut() = Some(task.await.map_err(|e| e.to_string())))
                .detach();
        });
        cx.run_until_parked();
        let (window, root) =
            opened.borrow_mut().take().expect("the window task ended").expect("the window opened");
        self.window = Some((window, Some(root)));
        self.frame(cx);
    }

    pub fn close_window(&mut self, cx: &mut TestAppContext) {
        let (window, _) = self.window.take().expect("a window");
        cx.update_window(window, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
    }

    fn handle(&self) -> AnyWindowHandle {
        self.window.as_ref().expect("a window").0
    }

    pub fn has_window(&self) -> bool {
        self.window.is_some()
    }

    pub fn with<R>(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = cx.update_window(self.handle(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        result
    }

    /// Follows the window the app opened on its own.
    pub fn adopt_window(&mut self, cx: &mut TestAppContext) {
        let handle = cx.update(|cx| state::main_window(cx)).expect("the app opened a window");
        self.window = Some((handle, None));
        self.frame(cx);
    }

    /// Closes the window the app opened, as its close button does.
    pub fn close_app_window(&mut self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        let handle = cx.update(|cx| state::main_window(cx)).expect("a window is open");
        cx.update_window(handle, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.window = None;
    }

    pub fn frame(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        // A frame may close the window.
        for _ in 0..2 {
            let Some((handle, _)) = &self.window else { return };
            let handle = *handle;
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

    pub fn snapshot(&self, cx: &mut TestAppContext) -> Arc<Snapshot> {
        cx.update(|cx| Arc::clone(app_state(cx).session.read(cx).snapshot()))
    }

    pub fn exists(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) -> bool {
        let id = id.into();
        self.with(cx, |window, _| window.try_find(id).is_some())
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

    /// Scrolls `id` sideways by `by` pixels, negative towards the right end.
    pub fn scroll_sideways(&self, cx: &mut TestAppContext, id: impl Into<ElementId>, by: f32) {
        let id = id.into();
        self.with(cx, |window, cx| window.scroll(id, ScrollDelta::Pixels(point(px(by), px(0.))), cx));
        self.frame(cx);
    }

    /// Makes the window `width` by `height`.
    pub fn resize(&self, cx: &mut TestAppContext, width: f32, height: f32) {
        let (window, _) = self.window.as_ref().expect("a window");
        cx.simulate_window_resize(*window, size(px(width), px(height)));
        self.frame(cx);
    }

    /// Takes the window out of the front and brings it back.
    pub fn leave_and_come_back(&self, cx: &mut TestAppContext) {
        let (window, _) = self.window.as_ref().expect("a window");
        gpui_kit::VisualTestContext::from_window(*window, cx).deactivate_window();
        cx.update_window(*window, |_, window, _| window.activate_window()).expect("the window is open");
        self.frame(cx);
    }

    /// Moves the focus with Tab until the focus ring is around `id`.
    pub fn tab_to(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) {
        let id = id.into();
        for _ in 0..200 {
            self.press(cx, "tab");
            if !self.exists(cx, "focus-ring") {
                continue;
            }
            let ring = self.find(cx, "focus-ring").bounds();
            let control = self.find(cx, id.clone()).bounds();
            if ring.contains(&control.center()) && ring.size.width < control.size.width + px(8.) {
                return;
            }
        }
        panic!("Tab never showed a ring around {id}");
    }

    pub fn press(&self, cx: &mut TestAppContext, key: &str) {
        self.with(cx, |window, cx| window.press(key, cx));
        self.frame(cx);
    }

    pub fn type_text(&self, cx: &mut TestAppContext, text: &str) {
        self.with(cx, |window, cx| window.input(text, cx));
        self.frame(cx);
    }

    /// The window's view.
    pub fn root(&self) -> Entity<RootView> {
        let (_, root) = self.window.as_ref().expect("a window");
        root.clone().expect("the window was opened by the rig")
    }

    /// The keymap pane and its keyboard.
    pub fn keymap(&self, cx: &mut TestAppContext) -> (Entity<KeymapPane>, Entity<KeyboardView>) {
        let (_, root) = self.window.as_ref().expect("a window");
        let root = root.clone().expect("the window was opened by the rig");
        cx.update(|cx| {
            let pane = root.read(cx).keymap().clone();
            let board = pane.read(cx).board().clone();
            (pane, board)
        })
    }

    fn board(&self, cx: &mut TestAppContext) -> Entity<KeyboardView> {
        let (_, root) = self.window.as_ref().expect("a window");
        let root = root.clone().expect("the window was opened by the rig");
        cx.update(|cx| root.read(cx).keymap().read(cx).board().clone())
    }

    /// Where the outer part of a key is drawn on the keymap.
    pub fn key_at(&self, cx: &mut TestAppContext, row: u32, col: u32) -> Point<Pixels> {
        let board = self.board(cx);
        let slot = Slot::Key(MatrixPos::new(row, col));
        cx.update(|cx| board.read(cx).part_position(slot, Part::Outer).expect("the key is drawn"))
    }

    /// Moves the pointer to `at` without a button.
    pub fn hover_point(&self, cx: &mut TestAppContext, at: Point<Pixels>) {
        self.with(cx, |window, cx| {
            use gpui_kit::{InputEvent as _, MouseMoveEvent};
            let moved =
                MouseMoveEvent { position: at, pressed_button: None, modifiers: Modifiers::default() };
            window.dispatch_event(moved.to_platform_input(), cx);
        });
        self.frame(cx);
    }

    /// Opens the Menu, unless it is open.
    pub fn open_menu(&self, cx: &mut TestAppContext) {
        if !self.exists(cx, "overlay-tabs") {
            self.click(cx, "menu-button");
        }
    }

    /// Opens the Menu on its settings tab.
    pub fn open_settings(&self, cx: &mut TestAppContext) {
        self.open_menu(cx);
        self.click(cx, "overlay-tabs-tab-tools");
    }

    /// Answers the open dialog with `path`.
    pub fn choose_file(&self, cx: &mut TestAppContext, path: PathBuf) {
        cx.simulate_path_prompt_response(move |_| Some(vec![path]));
        cx.run_until_parked();
        self.frame(cx);
    }

    /// Closes the save dialog without a place, and answers where it started.
    pub fn close_save_dialog(&self, cx: &mut TestAppContext) -> PathBuf {
        self.wait(cx, "the save dialog", |_, cx| cx.did_prompt_for_new_path());
        let mut started = PathBuf::new();
        cx.simulate_new_path_selection(|folder| {
            started = folder.to_path_buf();
            None
        });
        cx.run_until_parked();
        self.frame(cx);
        started
    }

    /// Answers the save dialog with `path`.
    pub fn save_as(&self, cx: &mut TestAppContext, path: PathBuf) {
        cx.simulate_new_path_selection(move |_| Some(path));
        cx.run_until_parked();
        self.frame(cx);
    }

    pub fn click_point(&self, cx: &mut TestAppContext, at: Point<Pixels>, modifiers: Modifiers) {
        self.with(cx, |window, cx| {
            use gpui_kit::{InputEvent as _, MouseButton, MouseDownEvent, MouseUpEvent};
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers,
                click_count: 1,
                first_mouse: false,
            };
            window.dispatch_event(down.to_platform_input(), cx);
            window.render_frame(cx);
            let up = MouseUpEvent { button: MouseButton::Left, position: at, modifiers, click_count: 1 };
            window.dispatch_event(up.to_platform_input(), cx);
        });
        self.frame(cx);
    }

    pub fn click_key(&self, cx: &mut TestAppContext, row: u32, col: u32) {
        let at = self.key_at(cx, row, col);
        self.click_point(cx, at, Modifiers::default());
    }

    /// Double clicks a part of a key, which opens the key popover.
    pub fn double_click_key(&self, cx: &mut TestAppContext, row: u32, col: u32, part: Part) {
        let board = self.board(cx);
        let slot = Slot::Key(MatrixPos::new(row, col));
        let at = cx.update(|cx| board.read(cx).part_position(slot, part).expect("the key is drawn"));
        self.with(cx, |window, cx| {
            use gpui_kit::{InputEvent as _, MouseButton, MouseDownEvent, MouseUpEvent};
            for click_count in [1, 2] {
                let down = MouseDownEvent {
                    button: MouseButton::Left,
                    position: at,
                    modifiers: Modifiers::default(),
                    click_count,
                    first_mouse: false,
                };
                window.dispatch_event(down.to_platform_input(), cx);
                window.render_frame(cx);
                let up = MouseUpEvent {
                    button: MouseButton::Left,
                    position: at,
                    modifiers: Modifiers::default(),
                    click_count,
                };
                window.dispatch_event(up.to_platform_input(), cx);
                window.render_frame(cx);
            }
        });
        self.frame(cx);
    }

    pub fn drag_keys(&self, cx: &mut TestAppContext, from: (u32, u32), to: (u32, u32)) {
        let from = self.key_at(cx, from.0, from.1);
        let to = self.key_at(cx, to.0, to.1);
        self.with(cx, |window, cx| window.drag(from, to, cx));
        self.frame(cx);
    }

    /// Connects the virtual keyboard from the device list.
    pub fn connect(&self, cx: &mut TestAppContext) {
        self.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
        self.click(cx, ("device-button", 0usize));
        self.wait(cx, "the keymap", |rig, cx| {
            let snapshot = rig.snapshot(cx);
            snapshot.keyboard.is_some() && snapshot.settings.is_some() && rig.exists(cx, "primary-pane")
        });
    }

    /// Unlocks by holding the unlock keys while the prompt polls.
    pub fn unlock(&self, cx: &mut TestAppContext) {
        self.plug.hold_unlock_keys();
        self.wait(cx, "the unlock", |rig, cx| {
            let snapshot = rig.snapshot(cx);
            snapshot.unlock.is_none() && snapshot.keyboard.as_ref().is_some_and(|k| k.unlocked())
        });
        self.plug.release(0, 0);
        self.plug.release(0, 1);
    }

    /// Turns REC on for the keyboard `uid` and unlocks it.
    pub fn record(&self, cx: &mut TestAppContext, uid: &str) {
        let uid = uid.to_owned();
        cx.update(|cx| {
            let session = app_state(cx).session.read(cx).handle().clone();
            let mut patch = pipette_js_json::Object::new();
            patch.insert("typingRecordEnabled", pipette_js_json::Value::Bool(true));
            drop(session.patch_settings(&uid, patch));
        });
        // Recording a locked keyboard asks for the unlock.
        self.wait(cx, "the unlock prompt", |rig, cx| rig.exists(cx, "unlock-dialog"));
        self.unlock(cx);
        self.wait(cx, "the recording", |rig, cx| rig.snapshot(cx).recording.recording);
    }

    /// Presses a key long enough for the recorder to see it.
    pub fn tap(&self, cx: &mut TestAppContext, row: i32, col: i32) {
        let before = self.snapshot(cx).recording.keystrokes;
        self.plug.press(row, col);
        self.wait(cx, "the press", |rig, cx| rig.snapshot(cx).recording.keystrokes > before);
        std::thread::sleep(Duration::from_millis(40));
        self.plug.release(row, col);
        std::thread::sleep(Duration::from_millis(60));
    }

    /// The userData directory copied for a next launch of this test: the lock
    /// on a directory lasts as long as the process.
    pub fn copy_user_data(&self) -> TempDir {
        let next = TempDir::new().unwrap();
        copy(self.user_data(), next.path());
        next
    }

    pub fn settled(&self, cx: &mut TestAppContext) {
        self.wait(cx, "the writes", |_, cx| cx.update(|cx| app_state(cx).editor.read(cx).settled()));
    }

    /// The settings file of the connected keyboard.
    pub fn settings_file(&self, uid: &str) -> PathBuf {
        self.user_data().join("sync/keyboards").join(uid).join("pipette_settings.json")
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
        // Not the MCP socket either, which is the running app's.
        } else if entry.file_type().is_ok_and(|kind| kind.is_file())
            && !made_anew(&entry.file_name().to_string_lossy())
        {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
