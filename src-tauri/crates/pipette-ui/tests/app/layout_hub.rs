// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub posts of saved layouts, from the Save tab and the Data window, on
//! a Hub in memory.

use std::sync::Arc;

use gpui_kit::{ElementId, TestAppContext};
use pipette_hub::fake::{FakeHub, Fault, LoggedRequest};
use pipette_js_json::Value;
use pipette_keyboard_stores::list_snapshots;
use pipette_ui::i18n::Translate as _;
use pipette_ui::state::app_state;

use crate::rig::{Rig, start_online};

const ALICE: &str = "alice@example.com";
const ON: &str = r#"{"hubEnabled": true}"#;

fn name(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

fn hub_with_alice() -> Arc<FakeHub> {
    let hub = Arc::new(FakeHub::new());
    hub.set_user(ALICE, Some("Alice"), None);
    hub
}

fn asked(hub: &FakeHub, route: &str) -> Vec<LoggedRequest> {
    hub.requests().into_iter().filter(|request| request.op == Some(route)).collect()
}

fn wait_for(rig: &Rig, cx: &mut TestAppContext, id: &str) {
    let (what, id) = (id.to_owned(), name(id));
    rig.wait(cx, &what, |rig, cx| rig.exists(cx, id.clone()));
}

fn click(rig: &Rig, cx: &mut TestAppContext, id: &str) {
    wait_for(rig, cx, id);
    rig.click(cx, name(id));
}

/// Waits until `id` says the text of `key`.
fn says(rig: &Rig, cx: &mut TestAppContext, id: &str, key: &str) {
    let want = cx.update(|cx| cx.t(key).to_string());
    wait_for(rig, cx, id);
    let id = name(id);
    rig.wait(cx, "the text", |rig, cx| rig.exists(cx, id.clone()) && rig.label(cx, id.clone()) == want);
}

/// `(id, label, hubPostId, hubPrivate's id)` of the saves of the connected
/// keyboard, newest first.
fn saves(rig: &Rig, cx: &mut TestAppContext) -> Vec<(String, String, String, String)> {
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    saves_of(cx, &uid)
}

fn saves_of(cx: &mut TestAppContext, uid: &str) -> Vec<(String, String, String, String)> {
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let text = |value: Option<&Value>| value.and_then(Value::as_str).unwrap_or_default().to_owned();
    list_snapshots(&stores, uid)
        .unwrap()
        .iter()
        .map(|entry| {
            let private = entry.get("hubPrivate").and_then(Value::as_object).and_then(|link| link.get("id"));
            let id = entry.id().unwrap().to_string_lossy().into_owned();
            (id, text(entry.get("label")), text(entry.get("hubPostId")), text(private))
        })
        .collect()
}

/// Saves the keymap as `label` from the Save tab, confirming an overwrite,
/// and gives the new save's id.
fn save(rig: &Rig, cx: &mut TestAppContext, label: &str) -> String {
    let before: Vec<String> = saves(rig, cx).into_iter().map(|save| save.0).collect();
    click(rig, cx, "layout-store-save-input");
    rig.press(cx, "ctrl-a");
    rig.type_text(cx, label);
    click(rig, cx, "layout-store-save-submit");
    if rig.exists(cx, "layout-store-overwrite-confirm") {
        rig.click(cx, "layout-store-overwrite-confirm");
    }
    let mut id = String::new();
    rig.wait(cx, "the save", |rig, cx| {
        let new = saves(rig, cx).into_iter().find(|save| !before.contains(&save.0));
        id = new.map(|save| save.0).unwrap_or_default();
        !id.is_empty() && rig.exists(cx, name(&format!("layout-entry-card-{id}")))
    });
    id
}

fn open_save_tab(rig: &Rig, cx: &mut TestAppContext) {
    rig.connect(cx);
    rig.open_menu(cx);
    click(rig, cx, "overlay-tabs-tab-data");
    wait_for(rig, cx, "overlay-data-panel");
}

fn part(part: &str, id: &str) -> String {
    format!("layout-store-hub-{part}-{id}")
}

#[gpui_kit::test]
fn a_layout_is_posted_and_its_post_follows_it(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "one");

    click(&rig, cx, &part("upload", &id));
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result", &id), "hub.uploadSuccess");
    says(&rig, cx, &part("badge", &id), "hub.private.badgePublic");
    let created = asked(&hub, "files.create");
    assert_eq!(created.len(), 1);
    let body = String::from_utf8_lossy(created[0].body.as_deref().unwrap_or_default()).into_owned();
    assert!(
        body.contains("Virtual Keyboard") && body.contains("%PDF-") && body.contains(".jpg"),
        "the files"
    );
    let post = saves(&rig, cx)[0].2.clone();
    assert!(!post.is_empty());

    // The name goes to the post.
    click(&rig, cx, &format!("layout-entry-label-{id}"));
    rig.press(cx, "ctrl-a");
    rig.type_text(cx, "two");
    rig.press(cx, "enter");
    says(&rig, cx, &part("result", &id), "hub.hubSynced");
    assert_eq!(asked(&hub, "files.patch").len(), 1);

    // An overwrite keeps the post and writes it again.
    let id = save(&rig, cx, "two");
    says(&rig, cx, &part("result", &id), "hub.updateSuccess");
    assert_eq!(asked(&hub, "files.update").len(), 1);
    assert_eq!(saves(&rig, cx)[0].2, post);

    // Made private: a new post, and the public one goes.
    click(&rig, cx, &part("update", &id));
    click(&rig, cx, "upload-confirm-visibility-private");
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result", &id), "hub.updateSuccess");
    says(&rig, cx, &part("badge", &id), "hub.private.badgePrivate");
    let (_, _, public, private) = saves(&rig, cx)[0].clone();
    assert!(public.is_empty() && !private.is_empty());
    assert_eq!((asked(&hub, "private.create").len(), asked(&hub, "files.delete").len()), (1, 1));

    click(&rig, cx, &part("remove", &id));
    click(&rig, cx, &part("remove-confirm", &id));
    says(&rig, cx, &part("result", &id), "hub.removeSuccess");
    says(&rig, cx, &part("badge", &id), "hub.pipetteHub");
    assert_eq!(asked(&hub, "private.delete").len(), 1);

    // A deleted layout takes its post with it.
    click(&rig, cx, &part("upload", &id));
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result", &id), "hub.uploadSuccess");
    click(&rig, cx, &format!("layout-entry-delete-{id}"));
    click(&rig, cx, &format!("layout-entry-delete-confirm-{id}"));
    rig.wait(cx, "the post to go", |_, _| asked(&hub, "files.delete").len() == 2);
    assert!(saves(&rig, cx).is_empty());
}

#[gpui_kit::test]
fn a_post_of_the_layouts_title_is_shown_on_it(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    hub.seed_post(ALICE, "work", Some("Virtual Keyboard"), None);
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "work");
    says(&rig, cx, &part("badge", &id), "hub.private.badgePublic");
    wait_for(&rig, cx, &part("update", &id));
    assert!(saves(&rig, cx)[0].2.is_empty(), "shown, not recorded");
}

#[gpui_kit::test]
fn a_refused_upload_is_told_and_leaves_the_layout_unlinked(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "one");
    click(&rig, cx, &part("upload", &id));
    hub.inject(Fault { only: Some("files.create".to_owned()), ..Fault::new(429, 9) });
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result", &id), "hub.rateLimited");
    assert_eq!(saves(&rig, cx)[0].2, "");
}

#[gpui_kit::test]
fn the_data_window_posts_a_save_without_recording_it(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "one");
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    click(&rig, cx, "disconnect-button");
    click(&rig, cx, "data-button");
    for node in ["nav-local".to_owned(), "nav-local-keyboards".to_owned(), format!("nav-kb-{uid}")] {
        click(&rig, cx, &node);
    }
    click(&rig, cx, &part("upload", &id));
    rig.wait(cx, "the post", |_, _| asked(&hub, "files.create").len() == 1);
    // As the shipped app does.
    assert_eq!(saves_of(cx, &uid)[0].2, "");
    wait_for(&rig, cx, &part("upload", &id));
}
