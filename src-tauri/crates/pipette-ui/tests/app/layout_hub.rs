// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub posts of saved layouts, from the Save tab and the Data window, on
//! a Hub in memory.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{ElementId, TestAppContext};
use pipette_hub::fake::{FakeHub, Fault, LoggedRequest};
use pipette_js_json::Value;
use pipette_keyboard_stores::{list_snapshots, save_snapshot, set_snapshot_hub_post_id};
use pipette_ui::i18n::Translate as _;
use pipette_ui::state::app_state;
use pipette_ui::state::hub::replace::HubLink;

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
    rig.press(cx, "secondary-a");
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
    rig.press(cx, "secondary-a");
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
    // A post the layout does not link is not taken off the Hub through it.
    assert!(!rig.exists(cx, name(&part("remove", &id))));
    click(&rig, cx, &format!("layout-entry-delete-{id}"));
    click(&rig, cx, &format!("layout-entry-delete-confirm-{id}"));
    rig.wait(cx, "the save to go", |rig, cx| saves(rig, cx).is_empty());
    rig.settled(cx);
    assert!(asked(&hub, "files.delete").is_empty());

    // Updating it, which cannot make it private, links it to the layout.
    let id = save(&rig, cx, "work");
    click(&rig, cx, &part("update", &id));
    wait_for(&rig, cx, "upload-confirm-visibility-public");
    assert!(!rig.exists(cx, name("upload-confirm-visibility-private")));
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result", &id), "hub.updateSuccess");
    assert!(!saves(&rig, cx)[0].2.is_empty());
    wait_for(&rig, cx, &part("remove", &id));

    // From then on it switches, and the public post goes.
    click(&rig, cx, &part("update", &id));
    click(&rig, cx, "upload-confirm-visibility-private");
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("badge", &id), "hub.private.badgePrivate");
    says(&rig, cx, &part("result", &id), "hub.updateSuccess");
    assert_eq!(asked(&hub, "files.delete").len(), 1);
}

/// A switch to private that leaves the public post on the Hub says so: the
/// post cannot be deleted, or another layout links it too.
#[gpui_kit::test]
fn a_public_post_left_behind_by_a_switch_is_told(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "one");
    click(&rig, cx, &part("upload", &id));
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result", &id), "hub.uploadSuccess");
    let post = saves(&rig, cx)[0].2.clone();
    let switch = |rig: &Rig, cx: &mut TestAppContext| {
        click(rig, cx, &part("update", &id));
        click(rig, cx, "upload-confirm-visibility-private");
        click(rig, cx, "upload-confirm-submit");
    };

    // The Hub does not delete: the layout stays public and the new post goes.
    hub.inject(Fault::new(500, 1).only("files.delete"));
    switch(&rig, cx);
    says(&rig, cx, &part("result", &id), "hub.updateFailed");
    says(&rig, cx, &part("badge", &id), "hub.private.badgePublic");
    assert_eq!(saves(&rig, cx)[0].2, post);
    assert_eq!(asked(&hub, "private.delete").len(), 1);

    // Another layout links the post: it stays, and that is said.
    let other = save(&rig, cx, "two");
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    set_snapshot_hub_post_id(&stores, &uid, &other, Some(&post)).unwrap();
    switch(&rig, cx);
    says(&rig, cx, &part("result", &id), "hub.publicPostLeft");
    says(&rig, cx, &part("badge", &id), "hub.private.badgePrivate");
    assert_eq!(asked(&hub, "files.delete").len(), 1);
}

/// Another keyboard of the model links the post of a title: a layout of the
/// same title here neither shows, writes nor deletes it.
#[gpui_kit::test]
fn a_post_another_keyboard_links_is_left_alone(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let seeded = hub.seed_post(ALICE, "Default", Some("Virtual Keyboard"), None);
    let post =
        seeded.as_object().and_then(|post| post.get("id")).and_then(|id| id.as_str()).unwrap().to_owned();
    let rig = start_online(cx, ON, &hub, ALICE);
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let twin = save_snapshot(&stores, "0xTWIN", "{}", "Virtual Keyboard", "Default", Some(2.)).unwrap();
    let twin = twin.id().unwrap().to_string_lossy().into_owned();
    set_snapshot_hub_post_id(&stores, "0xTWIN", &twin, Some(&post)).unwrap();
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "Default");
    says(&rig, cx, &part("badge", &id), "hub.pipetteHub");
    wait_for(&rig, cx, &part("upload", &id));

    let id = save(&rig, cx, "Default");
    click(&rig, cx, &format!("layout-entry-label-{id}"));
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "Renamed");
    rig.press(cx, "enter");
    rig.wait(cx, "the name", |rig, cx| saves(rig, cx).iter().any(|save| save.1 == "Renamed"));
    click(&rig, cx, &format!("layout-entry-delete-{id}"));
    click(&rig, cx, &format!("layout-entry-delete-confirm-{id}"));
    rig.wait(cx, "the save to go", |rig, cx| saves(rig, cx).is_empty());
    rig.settled(cx);
    for route in ["files.update", "files.patch", "files.delete"] {
        assert!(asked(&hub, route).is_empty(), "{route}");
    }
    assert_eq!(saves_of(cx, "0xTWIN")[0].2, post);

    // A post that two layouts link stays when one of them goes.
    let id = save(&rig, cx, "mine");
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    set_snapshot_hub_post_id(&stores, &uid, &id, Some(&post)).unwrap();
    cx.update(|cx| app_state(cx).layouts.clone().update(cx, |layouts, cx| layouts.refresh(cx)));
    wait_for(&rig, cx, &part("remove", &id));
    click(&rig, cx, &format!("layout-entry-delete-{id}"));
    click(&rig, cx, &format!("layout-entry-delete-confirm-{id}"));
    rig.wait(cx, "the save to go", |rig, cx| saves(rig, cx).is_empty());
    rig.settled(cx);
    assert!(asked(&hub, "files.delete").is_empty());
}

/// A post of a layout's title that the list of the keyboard's posts does not
/// give is offered to be uploaded over or deleted.
#[gpui_kit::test]
fn a_post_the_keyboard_list_misses_is_uploaded_again_or_deleted(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    for title in ["one", "two"] {
        hub.seed_post(ALICE, title, Some("Virtual Keyboard"), None);
    }
    hub.inject(Fault::new(500, 100).only("files.meKeyboard"));
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let (one, two) = (save(&rig, cx, "one"), save(&rig, cx, "two"));

    // Upload again: the old post goes, and the new one is recorded.
    click(&rig, cx, &part("reupload", &one));
    says(&rig, cx, &part("result", &one), "hub.uploadSuccess");
    // The new post is up before the old one goes.
    let order: Vec<_> = hub.requests().iter().filter_map(|r| r.op).collect();
    let at = |route: &str| order.iter().position(|op| *op == route);
    assert!(at("files.create") < at("files.delete"), "{order:?}");
    assert_eq!((asked(&hub, "files.delete").len(), asked(&hub, "files.create").len()), (1, 1));
    let linked = |rig: &Rig, cx: &mut TestAppContext, id: &str| {
        saves(rig, cx).into_iter().find(|save| save.0 == id).map(|save| save.2).unwrap_or_default()
    };
    assert!(!linked(&rig, cx, &one).is_empty());

    // Delete: the post goes, and the layout can be uploaded.
    click(&rig, cx, &part("delete-orphan", &two));
    wait_for(&rig, cx, &part("upload", &two));
    assert_eq!((asked(&hub, "files.delete").len(), asked(&hub, "files.create").len()), (2, 1));
    assert!(linked(&rig, cx, &two).is_empty());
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

/// The id of the post `seeded`.
fn id_of(seeded: &Value) -> String {
    seeded.as_object().and_then(|post| post.get("id")).and_then(Value::as_str).unwrap().to_owned()
}

/// Has a layout of another keyboard link `post`, as a sync brings it in.
fn link_on_twin(cx: &mut TestAppContext, post: &str) {
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let twin = save_snapshot(&stores, "0xTWIN", "{}", "Virtual Keyboard", "twin", Some(2.)).unwrap();
    let twin = twin.id().unwrap().to_string_lossy().into_owned();
    set_snapshot_hub_post_id(&stores, "0xTWIN", &twin, Some(post)).unwrap();
}

/// What writes to a post.
const WRITES: [&str; 4] = ["files.create", "files.update", "files.patch", "files.delete"];

fn written(hub: &FakeHub) -> Vec<&'static str> {
    hub.requests().iter().filter_map(|r| r.op).filter(|op| WRITES.contains(op)).collect()
}

#[gpui_kit::test]
fn an_orphaned_post_linked_meanwhile_is_not_deleted_or_replaced(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let posts =
        ["one", "two"].map(|title| id_of(&hub.seed_post(ALICE, title, Some("Virtual Keyboard"), None)));
    hub.inject(Fault::new(500, 100).only("files.meKeyboard"));
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let (one, two) = (save(&rig, cx, "one"), save(&rig, cx, "two"));
    wait_for(&rig, cx, &part("delete-orphan", &one));
    wait_for(&rig, cx, &part("reupload", &two));
    for post in &posts {
        link_on_twin(cx, post);
    }

    click(&rig, cx, &part("delete-orphan", &one));
    says(&rig, cx, &part("result", &one), "hub.removeFailed");
    // The lists are read again: the post is no longer offered.
    wait_for(&rig, cx, &part("upload", &one));
    assert!(written(&hub).is_empty(), "{:?}", written(&hub));

    // The other row may still offer it; asking changes nothing.
    if rig.exists(cx, name(&part("reupload", &two))) {
        click(&rig, cx, &part("reupload", &two));
        says(&rig, cx, &part("result", &two), "hub.uploadFailed");
    }
    wait_for(&rig, cx, &part("upload", &two));
    assert!(written(&hub).is_empty(), "{:?}", written(&hub));
}

/// The post shown when the question was asked is the one acted on: not
/// another of its title, once it is linked elsewhere.
#[gpui_kit::test]
fn an_update_of_a_post_found_by_title_acts_on_the_post_that_was_shown(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    for _ in 0..2 {
        hub.seed_post(ALICE, "work", Some("Virtual Keyboard"), None);
    }
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "work");
    wait_for(&rig, cx, &part("update", &id));
    let shown = cx.update(|cx| {
        let linked = app_state(cx).layouts.clone();
        let hub = pipette_ui::state::hub::model(cx);
        match hub.read(cx).layout_link("work", None, linked.read(cx).linked()) {
            Some(HubLink::Public(post)) => post,
            other => panic!("no post is shown: {other:?}"),
        }
    });
    click(&rig, cx, &part("update", &id));
    wait_for(&rig, cx, "upload-confirm-submit");
    link_on_twin(cx, &shown);
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result", &id), "hub.updateFailed");
    assert!(written(&hub).is_empty(), "{:?}", written(&hub));
    assert!(saves(&rig, cx)[0].2.is_empty());
}

/// A layout that was linked while the question about its first upload was
/// open is not uploaded a second time.
#[gpui_kit::test]
fn an_upload_of_a_layout_linked_meanwhile_is_refused(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let post = id_of(&hub.seed_post(ALICE, "elsewhere", Some("Virtual Keyboard"), None));
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "one");
    click(&rig, cx, &part("upload", &id));
    wait_for(&rig, cx, "upload-confirm-submit");
    let uid = rig.snapshot(cx).keyboard.as_ref().unwrap().uid();
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    set_snapshot_hub_post_id(&stores, &uid, &id, Some(&post)).unwrap();
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result", &id), "hub.uploadFailed");
    assert!(written(&hub).is_empty(), "{:?}", written(&hub));
    assert_eq!(saves(&rig, cx)[0].2, post);
}

/// An upload waits out a 429, and the layout goes meanwhile: the post that
/// nothing links is deleted again.
#[gpui_kit::test]
fn a_post_of_a_layout_deleted_during_its_upload_is_deleted_again(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "one");
    click(&rig, cx, &part("upload", &id));
    wait_for(&rig, cx, "upload-confirm-submit");
    let wait = Fault { retry_after: Some("2".to_owned()), ..Fault::new(429, 1).only("files.create") };
    hub.inject(wait);
    click(&rig, cx, "upload-confirm-submit");
    rig.wait(cx, "the upload", |_, _| !asked(&hub, "files.create").is_empty());
    click(&rig, cx, &format!("layout-entry-delete-{id}"));
    click(&rig, cx, &format!("layout-entry-delete-confirm-{id}"));
    rig.wait(cx, "the save to go", |rig, cx| saves(rig, cx).is_empty());
    // The 429's wait is in real time.
    std::thread::sleep(Duration::from_secs(3));
    rig.wait(cx, "the post to be deleted", |_, _| !asked(&hub, "files.delete").is_empty());
}

/// The list of the keyboard whose layout links a post is damaged: nothing is
/// known of it, so no post is taken by its title.
#[gpui_kit::test]
fn a_damaged_list_of_another_keyboard_leaves_posts_alone(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let post = id_of(&hub.seed_post(ALICE, "Default", Some("Virtual Keyboard"), None));
    let rig = start_online(cx, ON, &hub, ALICE);
    link_on_twin(cx, &post);
    std::fs::write(rig.user_data().join("sync/keyboards/0xTWIN/snapshots/index.json"), "").unwrap();
    open_save_tab(&rig, cx);
    let id = save(&rig, cx, "Default");
    wait_for(&rig, cx, &part("upload", &id));
    let id = save(&rig, cx, "Default");
    click(&rig, cx, &format!("layout-entry-delete-{id}"));
    click(&rig, cx, &format!("layout-entry-delete-confirm-{id}"));
    rig.wait(cx, "the save to go", |rig, cx| saves(rig, cx).is_empty());
    rig.settled(cx);
    assert!(written(&hub).is_empty(), "{:?}", written(&hub));
}
