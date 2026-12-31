// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub posts of saved Analyze conditions, on a Hub in memory: keys are
//! typed with the recording on, a condition of them is saved and posted.

use std::sync::Arc;

use gpui_kit::{ElementId, TestAppContext};
use pipette_hub::fake::{FakeHub, Fault, LoggedRequest};
use pipette_js_json::Value;
use pipette_keyboard_stores::{
    KeyLabelSave, delete_analyze_filter, list_analyze_filters, save_key_label, set_analyze_filter_hub_post_id,
};
use pipette_ui::i18n::Translate as _;
use pipette_ui::state::app_state;

use crate::rig::{Rig, start_online};

const ALICE: &str = "alice@example.com";
const CONFIG: &str = r#"{"hubEnabled": true, "typingRecordingConsentAccepted": true}"#;

fn name(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

fn asked(hub: &FakeHub, route: &str) -> Vec<LoggedRequest> {
    hub.requests().into_iter().filter(|request| request.op == Some(route)).collect()
}

/// Clicks the element once it is shown and takes clicks: the panel's buttons
/// are off until the page has read the keyboard's conditions.
fn click(rig: &Rig, cx: &mut TestAppContext, id: &str) {
    let (what, id) = (id.to_owned(), name(id));
    rig.wait(cx, &what, |rig, cx| {
        rig.exists(cx, id.clone()) && rig.find(cx, id.clone()).disabled() != Some(true)
    });
    rig.click(cx, id);
}

fn says(rig: &Rig, cx: &mut TestAppContext, id: &str, key: &str) {
    let want = cx.update(|cx| cx.t(key).to_string());
    let (what, id) = (id.to_owned(), name(id));
    rig.wait(cx, &what, |rig, cx| rig.exists(cx, id.clone()) && rig.label(cx, id.clone()) == want);
}

/// Answers the question of how the post is to be shown.
fn choose(rig: &Rig, cx: &mut TestAppContext, visibility: &str) {
    click(rig, cx, &format!("upload-confirm-visibility-{visibility}"));
    click(rig, cx, "upload-confirm-submit");
}

/// `(id, hubPostId, hubPrivate's id)` of the conditions of `uid`.
fn conditions(cx: &mut TestAppContext, uid: &str) -> Vec<(String, String, String)> {
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let text = |value: Option<&Value>| value.and_then(Value::as_str).unwrap_or_default().to_owned();
    list_analyze_filters(&stores, uid)
        .unwrap()
        .iter()
        .map(|entry| {
            let private = entry.get("hubPrivate").and_then(Value::as_object).and_then(|link| link.get("id"));
            let id = entry.id().unwrap().to_string_lossy().into_owned();
            (id, text(entry.get("hubPostId")), text(private))
        })
        .collect()
}

/// Dates the keymap the recording kept an hour back, as that of a keyboard
/// recorded for a while: a period starts no earlier than its keymap.
fn age_keymap(rig: &Rig, uid: &str) {
    let dir = rig.user_data().join("typing-analytics/keymaps").join(uid);
    let device = std::fs::read_dir(dir).unwrap().next().unwrap().unwrap().path();
    let kept = std::fs::read_dir(&device).unwrap().next().unwrap().unwrap().path();
    let saved: i64 = kept.file_stem().unwrap().to_str().unwrap().parse().unwrap();
    let earlier = saved - 3_600_000;
    let text = std::fs::read_to_string(&kept).unwrap();
    let text = text.replace(&saved.to_string(), &earlier.to_string());
    std::fs::write(device.join(format!("{earlier}.json")), text).unwrap();
    std::fs::remove_file(kept).unwrap();
}

/// Adds the record of a minute of 200 presses of this computer: the Hub
/// takes no post of fewer than 100.
fn record_enough(rig: &Rig, cx: &mut TestAppContext, uid: &str) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let (minute, uid) = ((now / 60_000 - 2) * 60_000, uid.to_owned());
    let seeded = cx.update(|cx| {
        let services = &app_state(cx).backend().services;
        let analytics = Arc::clone(&services.analytics);
        services.spawn(async move {
            let ready = analytics.ready().await.unwrap();
            let hash = ready.machine_hash.clone();
            let scope = format!("{hash}|linux|6|x64|{uid}|1|2|Virtual Keyboard");
            let row = |kind: &str, id: &str, payload: String| {
                format!(r#"{{"id":"{id}","kind":"{kind}","updated_at":{minute},"payload":{payload}}}"#)
            };
            let rows = [
                row(
                    "scope",
                    &scope,
                    format!(
                        r#"{{"id":"{scope}","machineHash":"{hash}","osPlatform":"linux","osRelease":"6","osArch":"x64","keyboardUid":"{uid}","keyboardVendorId":1,"keyboardProductId":2,"keyboardProductName":"Virtual Keyboard"}}"#
                    ),
                ),
                row(
                    "minute-stats",
                    &format!("{scope}|{minute}"),
                    format!(
                        r#"{{"scopeId":"{scope}","minuteTs":{minute},"keystrokes":200,"activeMs":50000,"intervalAvgMs":180,"intervalMinMs":40,"intervalP25Ms":90,"intervalP50Ms":150,"intervalP75Ms":230,"intervalMaxMs":900,"appName":"Editor"}}"#
                    ),
                ),
                row(
                    "minute-stats",
                    &format!("{scope}|{}", minute - 60_000),
                    format!(
                        r#"{{"scopeId":"{scope}","minuteTs":{},"keystrokes":20,"activeMs":5000,"intervalAvgMs":180,"intervalMinMs":40,"intervalP25Ms":90,"intervalP50Ms":150,"intervalP75Ms":230,"intervalMaxMs":900,"appName":"Chat"}}"#,
                        minute - 60_000
                    ),
                ),
                row(
                    "minute-stats",
                    &format!("{scope}|{}", minute - 120_000),
                    format!(
                        r#"{{"scopeId":"{scope}","minuteTs":{},"keystrokes":20,"activeMs":5000,"intervalAvgMs":180,"intervalMinMs":40,"intervalP25Ms":90,"intervalP50Ms":150,"intervalP75Ms":230,"intervalMaxMs":900,"appName":"Mail"}}"#,
                        minute - 120_000
                    ),
                ),
                row(
                    "matrix-minute",
                    &format!("{scope}|{minute}|0|2"),
                    format!(
                        r#"{{"scopeId":"{scope}","minuteTs":{minute},"row":0,"col":2,"layer":0,"keycode":4,"count":200,"tapCount":200,"holdCount":0}}"#
                    ),
                ),
            ];
            let text = rows.join("\n");
            ready.db.call(move |db| db.apply_day_jsonl(&text).map(|_| ())).await.unwrap().unwrap();
        })
    });
    rig.wait(cx, "the record", |_, _| seeded.is_finished());
}

/// A connected keyboard with typed keys, the Analyze page over it and a saved
/// condition; gives the keyboard's uid and the condition's id.
fn saved_condition(rig: &Rig, cx: &mut TestAppContext, hub: &FakeHub) -> (String, String) {
    rig.connect(cx);
    let uid = rig.snapshot(cx).keyboard.as_ref().expect("a keyboard").uid();
    rig.record(cx, &uid);
    rig.tap(cx, 0, 2);
    rig.tap(cx, 0, 3);
    age_keymap(rig, &uid);
    record_enough(rig, cx, &uid);
    // The minute being typed is written now.
    let flush = cx.update(|cx| {
        let services = &app_state(cx).backend().services;
        services.spawn(services.recorder.flush_for_uid(&uid))
    });
    rig.wait(cx, "the typed keys to be written", |_, _| flush.is_finished());
    rig.wait(cx, "the Hub account", |_, _| !asked(hub, "auth.me").is_empty());
    rig.click(cx, "status-analyze-button");
    click(rig, cx, "analyze-filter-store-toggle");
    click(rig, cx, "analyze-filter-store-save-input");
    rig.type_text(cx, "Week");
    click(rig, cx, "analyze-filter-store-save-submit");
    let mut id = String::new();
    rig.wait(cx, "the condition", |rig, cx| {
        id = conditions(cx, &uid).first().map(|c| c.0.clone()).unwrap_or_default();
        !id.is_empty() && rig.exists(cx, name(&format!("analyze-filter-store-entry-{id}")))
    });
    (uid, id)
}

#[gpui_kit::test]
fn a_condition_is_posted_updated_and_removed(cx: &mut TestAppContext) {
    let hub = Arc::new(FakeHub::new());
    hub.set_user(ALICE, Some("Alice"), None);
    let rig = start_online(cx, CONFIG, &hub, ALICE);
    let (uid, id) = saved_condition(&rig, cx, &hub);
    let part = |part: &str| format!("analyze-filter-store-hub-{part}-{id}");

    // A refused upload is told in the dialog and on the row, which stays
    // unlinked.
    hub.inject(Fault::new(500, 1).only("files.create"));
    click(&rig, cx, &part("upload"));
    rig.wait(cx, "the upload dialog", |rig, cx| rig.exists(cx, "analyze-export-modal"));
    click(&rig, cx, "analyze-export-confirm");
    choose(&rig, cx, "public");
    rig.wait(cx, "the refusal", |rig, cx| rig.exists(cx, "analyze-export-upload-result"));
    assert_eq!(conditions(cx, &uid)[0].1, "");

    // The same dialog sends it again and closes.
    click(&rig, cx, "analyze-export-confirm");
    choose(&rig, cx, "public");
    rig.wait(cx, "the post", |rig, cx| {
        !conditions(cx, &uid)[0].1.is_empty() && !rig.exists(cx, "analyze-export-modal")
    });
    let post = conditions(cx, &uid)[0].1.clone();
    let sent = asked(&hub, "files.create");
    let body = String::from_utf8_lossy(sent[1].body.as_deref().unwrap_or_default());
    assert!(body.contains("Week") && body.contains(".json") && body.contains(".jpg"), "{body}");
    assert!(body.contains("\"keystrokes\""), "{body}");

    // Update keeps the post.
    click(&rig, cx, "analyze-filter-store-toggle");
    click(&rig, cx, &part("update"));
    click(&rig, cx, "analyze-export-confirm");
    choose(&rig, cx, "public");
    rig.wait(cx, "the update", |rig, cx| {
        !asked(&hub, "files.update").is_empty() && !rig.exists(cx, "analyze-export-modal")
    });
    assert_eq!(conditions(cx, &uid)[0].1, post);

    // Removing asks, and leaves the row to upload again.
    click(&rig, cx, "analyze-filter-store-toggle");
    click(&rig, cx, &part("remove"));
    click(&rig, cx, &part("remove-confirm"));
    says(&rig, cx, &part("result"), "hub.removeSuccess");
    assert_eq!(conditions(cx, &uid)[0].1, "");
    rig.wait(cx, "the upload button", |rig, cx| rig.exists(cx, name(&part("upload"))));
}

#[gpui_kit::test]
fn a_private_post_goes_with_its_deleted_condition(cx: &mut TestAppContext) {
    let hub = Arc::new(FakeHub::new());
    hub.set_user(ALICE, Some("Alice"), None);
    let rig = start_online(cx, CONFIG, &hub, ALICE);
    let (uid, id) = saved_condition(&rig, cx, &hub);

    click(&rig, cx, &format!("analyze-filter-store-hub-upload-{id}"));
    click(&rig, cx, "analyze-export-confirm");
    choose(&rig, cx, "private");
    rig.wait(cx, "the private post", |rig, cx| {
        !conditions(cx, &uid)[0].2.is_empty() && !rig.exists(cx, "analyze-export-modal")
    });

    click(&rig, cx, "analyze-filter-store-toggle");
    click(&rig, cx, &format!("analyze-filter-store-delete-{id}"));
    click(&rig, cx, &format!("analyze-filter-store-delete-confirm-{id}"));
    rig.wait(cx, "the post's removal", |_, _| !asked(&hub, "private.delete").is_empty());
    assert!(conditions(cx, &uid).is_empty());
}

#[gpui_kit::test]
fn an_upload_compares_the_picked_layouts_and_breaks_down_the_picked_apps(cx: &mut TestAppContext) {
    let hub = Arc::new(FakeHub::new());
    hub.set_user(ALICE, Some("Alice"), None);
    let rig = start_online(cx, CONFIG, &hub, ALICE);
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let label = KeyLabelSave {
        id: Some("swapped".into()),
        name: "Swapped".into(),
        uploader_name: None,
        map: pipette_js_json::parse(r#"{"KC_A":"B","KC_B":"A"}"#).unwrap(),
        composite_labels: None,
        keymap_applicable: false,
        hub_post_id: None,
        hub_updated_at: None,
        keep_current_name: false,
    };
    save_key_label(&stores, &label).unwrap();
    let (uid, id) = saved_condition(&rig, cx, &hub);

    click(&rig, cx, &format!("analyze-filter-store-hub-upload-{id}"));
    click(&rig, cx, "analyze-export-target");
    click(&rig, cx, "analyze-export-target-swapped");
    // A press outside an open picker closes it and does no more.
    click(&rig, cx, "analyze-export-target");
    click(&rig, cx, "analyze-export-apps");
    click(&rig, cx, "analyze-export-app-Chat");
    click(&rig, cx, "analyze-export-apps");
    click(&rig, cx, "analyze-export-confirm");
    choose(&rig, cx, "public");
    rig.wait(cx, "the post", |_, cx| !conditions(cx, &uid)[0].1.is_empty());
    let sent = asked(&hub, "files.create");
    let body = String::from_utf8_lossy(sent[0].body.as_deref().unwrap_or_default());
    assert!(body.contains("\"Swapped\""), "{body}");
    // The breakdowns are those of the apps still picked.
    let apps = &body[body.find(r#""appData":"#).expect("the breakdowns of the apps")..];
    assert!(apps.contains(r#""Editor":{"#) && apps.contains(r#""Mail":{"#), "{apps}");
    assert!(!apps.contains(r#""Chat":{"#), "{apps}");
}

/// As for a favorite: the post asked about is the one updated.
#[gpui_kit::test]
fn an_update_of_a_condition_whose_link_changed_meanwhile_is_refused(cx: &mut TestAppContext) {
    let hub = Arc::new(FakeHub::new());
    hub.set_user(ALICE, Some("Alice"), None);
    let other = hub.seed_post(ALICE, "other", None, None);
    let other = other.as_object().and_then(|post| post.get("id")).and_then(Value::as_str).unwrap().to_owned();
    let rig = start_online(cx, CONFIG, &hub, ALICE);
    let (uid, id) = saved_condition(&rig, cx, &hub);
    let part = |part: &str| format!("analyze-filter-store-hub-{part}-{id}");
    click(&rig, cx, &part("upload"));
    click(&rig, cx, "analyze-export-confirm");
    choose(&rig, cx, "public");
    rig.wait(cx, "the post", |rig, cx| {
        !conditions(cx, &uid)[0].1.is_empty() && !rig.exists(cx, "analyze-export-modal")
    });

    click(&rig, cx, "analyze-filter-store-toggle");
    click(&rig, cx, &part("update"));
    click(&rig, cx, "analyze-export-confirm");
    wait_for_dialog(&rig, cx);
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    set_analyze_filter_hub_post_id(&stores, &uid, &id, Some(&other)).unwrap();
    choose(&rig, cx, "public");
    rig.wait(cx, "the refusal", |rig, cx| rig.exists(cx, "analyze-export-upload-result"));
    assert!(asked(&hub, "files.update").is_empty());
    assert_eq!(conditions(cx, &uid)[0].1, other);
}

fn wait_for_dialog(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the question", |rig, cx| rig.exists(cx, "upload-confirm-submit"));
}

/// As for a layout: an upload that waits out a 429 while its condition goes
/// leaves no post behind.
#[gpui_kit::test]
fn a_post_of_a_condition_deleted_during_its_upload_is_deleted_again(cx: &mut TestAppContext) {
    let hub = Arc::new(FakeHub::new());
    hub.set_user(ALICE, Some("Alice"), None);
    let rig = start_online(cx, CONFIG, &hub, ALICE);
    let (uid, id) = saved_condition(&rig, cx, &hub);
    click(&rig, cx, &format!("analyze-filter-store-hub-upload-{id}"));
    click(&rig, cx, "analyze-export-confirm");
    wait_for_dialog(&rig, cx);
    let wait = Fault { retry_after: Some("2".to_owned()), ..Fault::new(429, 1).only("files.create") };
    hub.inject(wait);
    choose(&rig, cx, "public");
    rig.wait(cx, "the upload", |_, _| !asked(&hub, "files.create").is_empty());
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    delete_analyze_filter(&stores, &uid, &id).unwrap();
    // The 429's wait is in real time.
    std::thread::sleep(std::time::Duration::from_secs(3));
    rig.wait(cx, "the post to be deleted", |_, _| !asked(&hub, "files.delete").is_empty());
}
