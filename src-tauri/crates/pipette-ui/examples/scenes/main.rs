// SPDX-License-Identifier: GPL-2.0-or-later
//! The app on a keyboard in memory that shows what the program on the plain
//! virtual keyboard does not, for the screenshot script. `PIPETTE_SCENE`
//! picks it: `layout` (a keyboard with layout options), `protocol` (firmware
//! that is too old), `error` (a keyboard that cannot be opened),
//! `connecting` (one that answers slowly), `tester` (keys held, for the Key
//! Tester), `unrestored` (a keyboard pulled out while a layout is loaded),
//! `packs` (installed packs of every kind), `lists` (the same with lists
//! that are damaged) or `hub` (packs, some of them on a Hub in memory the app
//! is signed in to). It needs
//! `PIPETTE_USER_DATA_DIR`, as the program does.

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../../tests/app/wire.rs"]
#[allow(dead_code)]
mod wire;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use pipette_app_config::AppConfigStore;
use pipette_drive::fake::InMemoryDrive;
use pipette_entry_store::IdGen;
use pipette_hub::IdTokenSource;
use pipette_hub::fake::{FakeHub, PackKind};
use pipette_js_json::Value;
use pipette_keyboard_data::favorite_transfer::favorite_body;
use pipette_keyboard_stores::{
    FavoriteType, StoreContext, save_favorite, set_favorite_hub_post_id, set_favorite_hub_private,
};
use pipette_net::{HttpError, HttpRequest, HttpRequester};
use pipette_pack_stores::{Field, i18n as language_packs, theme as theme_packs};
use pipette_secret_store::MemoryKeystore;
use pipette_services::owner::{OtherDirectory, UserDataLock};
use pipette_services::test_support::{FakeHubAccess, Fakes};
use pipette_services::{Services, ServicesDeps, sync};
use pipette_ui::assets::Assets;
use pipette_ui::data_dir::{USER_DATA_DIR_VAR, require_user_data_dir};
use pipette_ui::state::os::{OsHooks, TrayPort};
use pipette_ui::state::tray::status::TrayStatus;
use pipette_ui::state::{self, Backend, BackendDeps, app_state};

/// A keyboard definition with layout options.
const WITH_OPTIONS: &str = include_str!("../../../../../e2e-tauri/fixtures/e2e_test_001.json");

struct NoTray;

impl TrayPort for NoTray {
    fn show(&mut self, _: u64, _: &TrayStatus) {}

    fn update(&mut self, _: &TrayStatus) {}

    fn remove(&mut self) {}
}

/// Installs sample packs, and a language pack that translates little.
fn install_packs(user_data: &Path) {
    let stores = pipette_services::stores::context(user_data, Arc::new(|_| {}));
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sample-packs");
    let read = |path: &str| {
        let text = std::fs::read_to_string(samples.join(path)).expect("a sample pack");
        pipette_js_json::parse(&text).expect("JSON")
    };
    let partial = r#"{"name":"Partial","version":"0.1.0","common":{"cancel":"Stop"}}"#;
    let partial = pipette_js_json::parse(partial).expect("JSON");
    for pack in [read("i18n/i18n-packs-Japanese.json"), partial] {
        let input = language_packs::SavePackInput { pack: Some(pack), ..Default::default() };
        language_packs::save_pack(&stores, input).expect("a language pack");
    }
    for name in ["kanagawa-wave", "solarized-light"] {
        let pack = Some(read(&format!("themes/{name}.json")));
        let input = theme_packs::SaveThemeInput { pack, ..Default::default() };
        theme_packs::save_pack(&stores, input).expect("a theme pack");
    }
    let labels =
        ["onishi", "japanese_qwerty_kana"].map(|name| samples.join(format!("key-labels/{name}.json")));
    pipette_keyboard_stores::import_key_label_files(&stores, &labels);
}

/// A Hub in memory with posts, and packs here that are linked to some.
fn hub_with_posts(user_data: &Path) -> Arc<FakeHub> {
    let hub = Arc::new(FakeHub::new());
    hub.set_user("alice@example.com", Some("Alice"), None);
    let stores = pipette_services::stores::context(user_data, Arc::new(|_| {}));
    let export = |name: &str| {
        let text = format!(
            r#"{{"version":1,"kind":"i18n","exportedAt":"2026-01-01T00:00:00.000Z",
                "pack":{{"name":"{name}","version":"0.1.0","common":{{"cancel":"Stop"}}}}}}"#
        );
        pipette_js_json::parse(&text).expect("JSON")
    };
    let post = |owner: &str, name: &str| {
        let answer = hub.seed_pack(PackKind::I18n, owner, &export(name), None);
        let id = answer.as_object().and_then(|post| post.get("id")).and_then(Value::as_str);
        id.expect("an id").to_owned()
    };
    for name in ["French", "German"] {
        post("bob@example.com", name);
    }
    for (name, owner) in [("Mine", "alice@example.com"), ("Theirs", "bob@example.com")] {
        let linked = post(owner, name);
        let pack = format!(r#"{{"name":"{name}","version":"0.1.0"}}"#);
        let uploader = if owner.starts_with("alice") { "Alice" } else { "bob" };
        let input = language_packs::SavePackInput {
            pack: Some(pipette_js_json::parse(&pack).expect("JSON")),
            hub_post_id: Field::Set(linked.as_str().into()),
            hub_updated_at: Field::Set("2000-01-01T00:00:00.000Z".into()),
            uploader_name: Field::Set(uploader.into()),
            ..Default::default()
        };
        language_packs::save_pack(&stores, input).expect("a language pack");
    }
    saved_favorites(&stores, &hub);
    for title in ["Work", "Gaming"] {
        hub.seed_post("alice@example.com", title, Some("GPK60-63R"), None);
    }
    hub
}

/// Ids in the order they are asked for: `scene-1`, `scene-2`, ...
#[derive(Default)]
struct SceneIds(AtomicU32);

impl IdGen for SceneIds {
    fn new_id(&self) -> String {
        format!("scene-{}", self.0.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

/// Tap dance favorites: one without a post, one public, one private.
fn saved_favorites(stores: &StoreContext, hub: &FakeHub) {
    let stores = stores.clone().with_ids(Arc::new(SceneIds::default()));
    let data =
        pipette_js_json::parse(r#"{"onTap":4,"onHold":5,"onDoubleTap":0,"onTapHold":0,"tappingTerm":200}"#)
            .expect("JSON");
    let body = favorite_body(FavoriteType::TapDance, &data);
    for label in ["Window switcher", "Copy and paste", "Home row"] {
        save_favorite(&stores, FavoriteType::TapDance, &body, label).expect("a favorite");
    }
    let public = hub.seed_post("alice@example.com", "Copy and paste", None, None);
    let public = public.as_object().and_then(|post| post.get("id")).and_then(Value::as_str);
    set_favorite_hub_post_id(&stores, FavoriteType::TapDance, "scene-2", public).expect("the link");
    let private = pipette_js_json::parse(
        r#"{"id":"p","url":"/private/post/p?token=t","expiresAt":"2027-03-01T00:00:00.000Z"}"#,
    )
    .expect("JSON");
    set_favorite_hub_private(&stores, FavoriteType::TapDance, "scene-1", Some(private)).expect("the link");
}

/// The services signed in as alice, with `hub` for the Hub and everything
/// else that leaves the machine refused or in memory.
fn on_hub(deps: ServicesDeps, hub: Arc<FakeHub>) -> Result<Services, OtherDirectory> {
    let refused: Arc<dyn HttpRequester> =
        Arc::new(|_: HttpRequest| Err(HttpError::Refused("a scene".to_owned())));
    let mut auth = sync::auth_config(
        "http://127.0.0.1:9/auth".to_owned(),
        "http://127.0.0.1:9/token".to_owned(),
        refused,
    );
    auth.hub_test_account = Arc::new(|| Some("alice@example.com".to_owned()));
    let fakes =
        Fakes { keystore: Arc::new(MemoryKeystore::default()), auth, drive: Arc::new(InMemoryDrive::new()) };
    let id_tokens: Arc<dyn IdTokenSource> = Arc::new(|| Some("test:alice@example.com".to_owned()));
    Services::with_fake_hub(deps, fakes, FakeHubAccess { requester: hub, id_tokens })
}

fn main() {
    let user_data = require_user_data_dir(std::env::var_os(USER_DATA_DIR_VAR)).expect("a userData directory");
    let scene = std::env::var("PIPETTE_SCENE").expect("PIPETTE_SCENE");
    let lock = UserDataLock::take(&user_data).expect("the directory is free");
    if scene == "packs" {
        install_packs(&user_data);
    }
    if scene == "lists" {
        install_packs(&user_data);
        for folder in ["i18n", "themes", "key-labels"] {
            let index = user_data.join("sync").join(folder).join("index.json");
            std::fs::write(index, "not json").expect("the list is damaged");
        }
    }
    let hub = (scene == "hub").then(|| {
        install_packs(&user_data);
        std::fs::write(user_data.join("config.json"), r#"{"hubEnabled": true}"#).expect("the config");
        hub_with_posts(&user_data)
    });
    let config = Arc::new(AppConfigStore::open(&user_data));
    let plug = wire::Plug::new();
    match scene.as_str() {
        "protocol" => plug.set_fault(wire::Fault::OldProtocol),
        "error" => plug.set_fault(wire::Fault::NoOpen),
        "connecting" => plug.set_delay(Duration::from_millis(150)),
        "tester" => {
            plug.hold_unlock_keys();
            plug.press(2, 3);
        }
        "unrestored" => {
            plug.hold_unlock_keys();
            // After the one key the script assigns, in the middle of the load.
            plug.unplug_after(5);
        }
        _ => {}
    }
    let hid = wire::service(&plug);
    let deps = BackendDeps { user_data, lock, config, hid };
    let (backend, inbound) = match hub {
        Some(hub) => Backend::start_with(deps, |deps| on_hub(deps, hub)),
        None => Backend::start(deps),
    }
    .expect("the backend starts");
    // The script ends a scene with SIGTERM, which then quits as the program does.
    backend.listen_for_termination();
    let os = OsHooks {
        tray: Box::new(NoTray),
        autostart: Box::new(|_| {}),
        visibility: std::rc::Rc::new(|_| None),
        leaves_full_screen_to_hide: false,
    };
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        pipette_ui::app::init(cx);
        state::init(backend, inbound, os, cx);
        state::open_first_window(cx);
        if scene == "layout" {
            drop(app_state(cx).session.read(cx).handle().open_dummy(WITH_OPTIONS.to_owned()));
        }
    });
}
