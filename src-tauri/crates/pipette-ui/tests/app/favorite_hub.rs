// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub posts of saved favorites, from the favorites column and the Data
//! window, and the Data window's page of the account's posts, on a Hub in
//! memory.

use std::sync::Arc;

use gpui_kit::{ElementId, TestAppContext};
use pipette_hub::fake::{FakeHub, Fault, LoggedRequest};
use pipette_js_json::Value;
use pipette_keyboard_data::favorite_transfer::favorite_body;
use pipette_keyboard_stores::{
    FavoriteType, StoreContext, delete_favorite, list_favorites, save_favorite, set_favorite_hub_post_id,
};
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

fn stores(cx: &mut TestAppContext) -> StoreContext {
    cx.update(|cx| app_state(cx).backend().services.stores.clone())
}

fn translated(cx: &mut TestAppContext, key: &str) -> String {
    cx.update(|cx| cx.t(key).to_string())
}

fn asked(hub: &FakeHub, route: &str) -> Vec<LoggedRequest> {
    hub.requests().into_iter().filter(|request| request.op == Some(route)).collect()
}

fn wait_for(rig: &Rig, cx: &mut TestAppContext, id: &str) {
    let id = name(id);
    rig.wait(cx, "the element", |rig, cx| rig.exists(cx, id.clone()));
}

fn wait_gone(rig: &Rig, cx: &mut TestAppContext, id: &str) {
    let id = name(id);
    rig.wait(cx, "the element to go", |rig, cx| !rig.exists(cx, id.clone()));
}

fn click(rig: &Rig, cx: &mut TestAppContext, id: &str) {
    wait_for(rig, cx, id);
    rig.click(cx, name(id));
}

/// Waits until `id` says the text of `key`.
fn says(rig: &Rig, cx: &mut TestAppContext, id: &str, key: &str) {
    let want = translated(cx, key);
    wait_for(rig, cx, id);
    let id = name(id);
    rig.wait(cx, "the text", |rig, cx| rig.exists(cx, id.clone()) && rig.label(cx, id.clone()) == want);
}

/// `(label, hubPostId, hubPrivate's id)` of the only tap dance favorite.
fn linked(cx: &mut TestAppContext) -> (String, String, String) {
    let entries = list_favorites(&stores(cx), FavoriteType::TapDance).unwrap();
    let entry = &entries[0];
    let text = |value: Option<&Value>| value.and_then(Value::as_str).unwrap_or_default().to_owned();
    let private = entry.get("hubPrivate").and_then(Value::as_object).and_then(|link| link.get("id"));
    (text(entry.get("label")), text(entry.get("hubPostId")), text(private))
}

/// Saves a tap dance favorite labelled `label`, and gives its id.
fn saved(cx: &mut TestAppContext, label: &str) -> String {
    let data =
        pipette_js_json::parse(r#"{"onTap":4,"onHold":5,"onDoubleTap":0,"onTapHold":0,"tappingTerm":200}"#)
            .unwrap();
    let stores = stores(cx);
    save_favorite(&stores, FavoriteType::TapDance, &favorite_body(FavoriteType::TapDance, &data), label)
        .unwrap();
    let entries = list_favorites(&stores, FavoriteType::TapDance).unwrap();
    entries[0].id().unwrap().to_string_lossy().into_owned()
}

fn open_column(rig: &Rig, cx: &mut TestAppContext) {
    rig.connect(cx);
    click(rig, cx, "picker-tab-tapDance");
    click(rig, cx, "td-tile-0");
    wait_for(rig, cx, "favorite-store-content");
}

/// Opens the Data window on the favorites of the tap dances.
fn open_data_favorites(rig: &Rig, cx: &mut TestAppContext) {
    click(rig, cx, "data-button");
    open_page(rig, cx, &["nav-local", "nav-local-favorites"], "nav-fav-tapDance");
}

/// Opens the groups of the tree down to `page`, and the page.
fn open_page(rig: &Rig, cx: &mut TestAppContext, groups: &[&str], page: &str) {
    for (at, group) in groups.iter().enumerate() {
        let next = groups.get(at + 1).copied().unwrap_or(page);
        wait_for(rig, cx, group);
        if !rig.exists(cx, name(next)) {
            rig.click(cx, name(group));
        }
    }
    click(rig, cx, page);
}

#[gpui_kit::test]
fn a_favorite_is_uploaded_made_private_and_removed(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    let id = saved(cx, "home row");
    open_column(&rig, cx);
    let part = |name: &str| format!("fav-hub-{name}-{id}");

    // Public: asked first, and nothing is sent when the question is closed.
    click(&rig, cx, &part("upload-btn"));
    wait_for(&rig, cx, "upload-confirm-visibility-public");
    click(&rig, cx, "upload-confirm-cancel");
    wait_gone(&rig, cx, "upload-confirm-submit");
    assert!(asked(&hub, "files.create").is_empty());
    click(&rig, cx, &part("upload-btn"));
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result"), "hub.uploadSuccess");
    says(&rig, cx, &part("badge"), "hub.private.badgePublic");
    let (_, post, private) = linked(cx);
    assert!(!post.is_empty() && private.is_empty());

    // The favorite's new name goes to the post.
    click(&rig, cx, &format!("favorite-label-{id}"));
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "thumbs");
    rig.press(cx, "enter");
    says(&rig, cx, &part("result"), "hub.hubSynced");
    assert_eq!(asked(&hub, "files.patch").len(), 1);

    // Public to private makes a new post and deletes the old one.
    click(&rig, cx, &part("update-btn"));
    wait_for(&rig, cx, "upload-confirm-visibility-private");
    assert!(!rig.exists(cx, "upload-confirm-warning"));
    click(&rig, cx, "upload-confirm-visibility-private");
    wait_for(&rig, cx, "upload-confirm-warning");
    wait_for(&rig, cx, "upload-confirm-expiry-select");
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result"), "hub.updateSuccess");
    says(&rig, cx, &part("badge"), "hub.private.badgePrivate");
    wait_for(&rig, cx, &part("expiry"));
    let (_, post_after, private) = linked(cx);
    assert!(post_after.is_empty() && !private.is_empty());
    assert_eq!(asked(&hub, "private.create").len(), 1);
    assert_eq!(asked(&hub, "files.delete").len(), 1);

    // Removing asks for a second press.
    click(&rig, cx, &part("remove-btn"));
    click(&rig, cx, &part("remove-cancel"));
    wait_gone(&rig, cx, &part("remove-confirm"));
    assert!(asked(&hub, "private.delete").is_empty());
    click(&rig, cx, &part("remove-btn"));
    click(&rig, cx, &part("remove-confirm"));
    says(&rig, cx, &part("result"), "hub.removeSuccess");
    says(&rig, cx, &part("badge"), "hub.pipetteHub");
    let (_, post, private) = linked(cx);
    assert!(post.is_empty() && private.is_empty());
    assert_eq!(asked(&hub, "private.delete").len(), 1);
}

#[gpui_kit::test]
fn a_refused_upload_leaves_the_favorite_unlinked(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    let id = saved(cx, "home row");
    open_column(&rig, cx);
    let part = |name: &str| format!("fav-hub-{name}-{id}");
    click(&rig, cx, &part("upload-btn"));
    hub.inject(Fault { only: Some("files.create".to_owned()), ..Fault::new(429, 9) });
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result"), "hub.rateLimited");
    assert_eq!(linked(cx), ("home row".to_owned(), String::new(), String::new()));
}

#[gpui_kit::test]
fn no_row_shows_while_the_hub_is_off(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, "", &hub, ALICE);
    let id = saved(cx, "home row");
    open_column(&rig, cx);
    wait_for(&rig, cx, &format!("favorite-card-{id}"));
    assert!(!rig.exists(cx, name(&format!("fav-hub-actions-{id}"))));
}

#[gpui_kit::test]
fn the_data_window_uploads_and_renames_a_favorite(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    let id = saved(cx, "home row");
    open_data_favorites(&rig, cx);
    let part = |name: &str| format!("fav-hub-{name}-{id}");
    click(&rig, cx, &part("upload-btn"));
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result"), "hub.uploadSuccess");
    says(&rig, cx, &part("badge"), "hub.private.badgePublic");

    click(&rig, cx, &format!("data-modal-fav-entry-label-{id}"));
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "thumbs");
    rig.press(cx, "enter");
    says(&rig, cx, &part("result"), "hub.hubSynced");
    assert_eq!(asked(&hub, "files.patch").len(), 1);
    assert_eq!(linked(cx).0, "thumbs");
}

#[gpui_kit::test]
fn the_accounts_posts_are_renamed_and_deleted(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let seeded = |title: &str| {
        let post = hub.seed_post(ALICE, title, Some("Board"), None);
        post.as_object().unwrap().get("id").and_then(Value::as_str).unwrap().to_owned()
    };
    let (first, second) = (seeded("Work"), seeded("Home"));
    let rig = start_online(cx, ON, &hub, ALICE);
    click(&rig, cx, "data-button");
    open_page(&rig, cx, &["nav-hub", "nav-hub-keyboards"], "nav-hub-kb-Board");
    wait_for(&rig, cx, &format!("hub-post-{first}"));
    wait_for(&rig, cx, &format!("hub-post-{second}"));

    click(&rig, cx, &format!("hub-title-{first}"));
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "Office");
    rig.press(cx, "enter");
    says(&rig, cx, &format!("hub-title-{first}"), "Office");
    assert_eq!(asked(&hub, "files.patch").len(), 1);

    hub.inject(Fault { only: Some("files.delete".to_owned()), ..Fault::new(500, 1) });
    click(&rig, cx, &format!("hub-delete-{second}"));
    click(&rig, cx, &format!("hub-confirm-delete-{second}"));
    says(&rig, cx, &format!("hub-error-{second}"), "hub.deleteFailed");
    click(&rig, cx, &format!("hub-confirm-delete-{second}"));
    wait_gone(&rig, cx, &format!("hub-post-{second}"));
    wait_for(&rig, cx, &format!("hub-post-{first}"));
}

/// The post whose update was asked about is the one updated: a link that
/// changed while the question was open stops it.
#[gpui_kit::test]
fn an_update_of_a_favorite_whose_link_changed_meanwhile_is_refused(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let other = hub.seed_post(ALICE, "other", None, None);
    let other = other.as_object().and_then(|post| post.get("id")).and_then(Value::as_str).unwrap().to_owned();
    let rig = start_online(cx, ON, &hub, ALICE);
    let id = saved(cx, "home row");
    open_column(&rig, cx);
    let part = |name: &str| format!("fav-hub-{name}-{id}");
    click(&rig, cx, &part("upload-btn"));
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result"), "hub.uploadSuccess");

    click(&rig, cx, &part("update-btn"));
    wait_for(&rig, cx, "upload-confirm-submit");
    set_favorite_hub_post_id(&stores(cx), FavoriteType::TapDance, &id, Some(&other)).unwrap();
    click(&rig, cx, "upload-confirm-submit");
    says(&rig, cx, &part("result"), "hub.updateFailed");
    assert!(asked(&hub, "files.update").is_empty());
    assert_eq!(linked(cx).1, other);
}

/// As for a layout: an upload that waits out a 429 while its favorite goes
/// leaves no post behind.
#[gpui_kit::test]
fn a_post_of_a_favorite_deleted_during_its_upload_is_deleted_again(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    let id = saved(cx, "home row");
    open_column(&rig, cx);
    click(&rig, cx, &format!("fav-hub-upload-btn-{id}"));
    wait_for(&rig, cx, "upload-confirm-submit");
    let wait = Fault { retry_after: Some("2".to_owned()), ..Fault::new(429, 1).only("files.create") };
    hub.inject(wait);
    click(&rig, cx, "upload-confirm-submit");
    rig.wait(cx, "the upload", |_, _| !asked(&hub, "files.create").is_empty());
    delete_favorite(&stores(cx), FavoriteType::TapDance, &id).unwrap();
    // The 429's wait is in real time.
    std::thread::sleep(std::time::Duration::from_secs(3));
    rig.wait(cx, "the post to be deleted", |_, _| !asked(&hub, "files.delete").is_empty());
}
