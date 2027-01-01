// SPDX-License-Identifier: GPL-2.0-or-later
//! The account on the Hub and the Hub side of the pack windows, on a Hub in
//! memory.

use std::sync::Arc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, ElementId, ScrollDelta, TestAppContext, point, px};
use pipette_hub::fake::{FakeHub, Fault, LoggedRequest, PackKind};
use pipette_js_json::Value;
use pipette_keyboard_stores::{StoreContext, list_key_labels};
use pipette_pack_stores::Field;
use pipette_pack_stores::{i18n as language_packs, theme as theme_packs};
use pipette_ui::i18n::Translate as _;
use pipette_ui::state::packs::{PackKind as Packs, PacksModel};
use pipette_ui::state::{self, app_state};
use pipette_ui::theme::{self, ThemeSelection};

use crate::rig::{Rig, start, start_online};

const ALICE: &str = "alice@example.com";
const BOB: &str = "bob@example.com";
const ON: &str = r#"{"hubEnabled": true}"#;

fn name(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

fn hub_with_alice() -> Arc<FakeHub> {
    let hub = Arc::new(FakeHub::new());
    hub.set_user(ALICE, Some("Alice"), None);
    hub
}

fn json(text: &str) -> Value {
    pipette_js_json::parse(text).unwrap()
}

fn sample(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sample-packs");
    std::fs::read_to_string(root.join(path)).unwrap()
}

/// The export of a language pack named `name`, as the Hub holds it.
fn language_export(name: &str, version: &str) -> Value {
    json(&format!(
        r#"{{"version":1,"kind":"i18n","exportedAt":"2026-01-01T00:00:00.000Z",
            "pack":{{"name":"{name}","version":"{version}","common":{{"cancel":"Stop {version}"}}}}}}"#
    ))
}

fn id_of(value: &Value) -> String {
    value.as_object().unwrap().get("id").and_then(Value::as_str).unwrap().to_owned()
}

fn stores(cx: &mut TestAppContext) -> StoreContext {
    cx.update(|cx| app_state(cx).backend().services.stores.clone())
}

/// `(id, name, hubPostId)` of the live entries.
fn entries(metas: &[pipette_entry_store::Entry]) -> Vec<(String, String, String)> {
    let text = |meta: &pipette_entry_store::Entry, key: &str| {
        meta.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
    };
    metas.iter().map(|meta| (text(meta, "id"), text(meta, "name"), text(meta, "hubPostId"))).collect()
}

fn languages(cx: &mut TestAppContext) -> Vec<(String, String, String)> {
    let mut found = entries(&language_packs::list_metas(&stores(cx)).unwrap());
    found.retain(|(id, ..)| id != language_packs::BUILTIN_ENGLISH_PACK_ID);
    found
}

fn themes(cx: &mut TestAppContext) -> Vec<(String, String, String)> {
    entries(&theme_packs::list_metas(&stores(cx)).unwrap())
}

fn labels(cx: &mut TestAppContext) -> Vec<(String, String, String)> {
    let mut found = entries(&list_key_labels(&stores(cx), false).unwrap());
    found.retain(|(id, ..)| id != "qwerty");
    found
}

fn config(cx: &mut TestAppContext, key: &str) -> Option<String> {
    cx.update(|cx| app_state(cx).config.read(cx).text(key).map(str::to_owned))
}

fn hub_on(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| app_state(cx).config.read(cx).flag("hubEnabled"))
}

fn translated(cx: &mut TestAppContext, key: &str) -> String {
    cx.update(|cx| cx.t(key).to_string())
}

/// The requests of `route` the Hub got.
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

/// Clicks the element once it takes clicks: a row takes none while its post is
/// being changed, and the Hub is not turned on before the sign-in is known.
fn click(rig: &Rig, cx: &mut TestAppContext, id: &str) {
    let id = name(id);
    rig.wait(cx, "the element to take a click", |rig, cx| {
        rig.exists(cx, id.clone()) && rig.find(cx, id.clone()).disabled() != Some(true)
    });
    rig.click(cx, id);
}

fn replace_text(rig: &Rig, cx: &mut TestAppContext, id: &str, text: &str) {
    click(rig, cx, id);
    rig.press(cx, "secondary-a");
    rig.type_text(cx, text);
}

/// Clicks `id` in the Settings window's Data tab, scrolled to where it is.
fn click_in_settings(rig: &Rig, cx: &mut TestAppContext, id: &str) {
    wait_for(rig, cx, id);
    let shown = name(id);
    for _ in 0..40 {
        let target = shown.clone();
        if rig.with(cx, |window, _| window.try_find(target).is_some_and(|e| e.visible())) {
            break;
        }
        rig.with(cx, |window, cx| {
            let down = ScrollDelta::Pixels(point(px(0.), px(-80.)));
            window.scroll(name("settings-panel"), down, cx);
        });
        rig.frame(cx);
    }
    click(rig, cx, id);
}

fn open_data_tab(rig: &Rig, cx: &mut TestAppContext) {
    click(rig, cx, "settings-button");
    click(rig, cx, "settings-tab-data");
    wait_for(rig, cx, "pipette-hub-title");
}

fn name_field(rig: &Rig, cx: &mut TestAppContext) -> String {
    rig.find(cx, "hub-display-name-input").value().unwrap_or_default().to_owned()
}

#[gpui_kit::test]
fn the_hub_is_turned_on_and_the_account_named(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    hub.set_user(BOB, Some("Bob"), None);
    let rig = start_online(cx, "", &hub, ALICE);
    open_data_tab(&rig, cx);
    assert!(!hub_on(cx));
    click_in_settings(&rig, cx, "hub-enable-toggle");
    assert!(hub_on(cx));
    rig.wait(cx, "the name", |rig, cx| {
        rig.exists(cx, "hub-display-name-input") && name_field(rig, cx) == "Alice"
    });

    click_in_settings(&rig, cx, "hub-display-name-input");
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "Carol");
    click_in_settings(&rig, cx, "hub-display-name-save");
    wait_for(&rig, cx, "hub-display-name-saved");
    assert_eq!(asked(&hub, "auth.patchMe").len(), 1);
    assert_eq!(name_field(&rig, cx), "Carol");

    // A name another account has is refused.
    click_in_settings(&rig, cx, "hub-display-name-input");
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "Bob");
    click_in_settings(&rig, cx, "hub-display-name-save");
    wait_for(&rig, cx, "hub-display-name-error");
    let taken = translated(cx, "hub.displayNameTaken");
    assert_eq!(rig.label(cx, "hub-display-name-error"), taken);

    // Disable asks first.
    click_in_settings(&rig, cx, "hub-enable-toggle");
    click_in_settings(&rig, cx, "hub-disconnect-cancel");
    assert!(hub_on(cx));
    click_in_settings(&rig, cx, "hub-enable-toggle");
    click_in_settings(&rig, cx, "hub-disconnect-confirm");
    assert!(!hub_on(cx));
    wait_gone(&rig, cx, "hub-display-name-input");
}

#[gpui_kit::test]
fn a_name_taken_at_the_first_sign_in_is_replaced(cx: &mut TestAppContext) {
    // The new account would take the name of its address.
    let hub = Arc::new(FakeHub::new());
    hub.set_user(BOB, Some("alice"), None);
    let rig = start_online(cx, ON, &hub, ALICE);
    open_data_tab(&rig, cx);
    wait_for(&rig, cx, "hub-auth-conflict-warning");
    click_in_settings(&rig, cx, "hub-display-name-input");
    rig.type_text(cx, "Alice2");
    click_in_settings(&rig, cx, "hub-display-name-save");
    wait_gone(&rig, cx, "hub-auth-conflict-warning");
    rig.wait(cx, "the name", |rig, cx| name_field(rig, cx) == "Alice2");
}

#[gpui_kit::test]
fn a_deactivated_account_is_told(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    hub.set_user(ALICE, Some("Alice"), Some(false));
    let rig = start_online(cx, ON, &hub, ALICE);
    open_data_tab(&rig, cx);
    wait_for(&rig, cx, "hub-account-deactivated-warning");
}

/// Opens a pack window from the device list.
fn open_window(rig: &Rig, cx: &mut TestAppContext, window: &str) {
    let open = match window {
        "language-packs" => pipette_ui::screens::open_language_packs,
        "theme-packs" => pipette_ui::screens::open_theme_packs,
        _ => pipette_ui::screens::open_key_labels,
    };
    rig.with(cx, open);
    wait_for(rig, cx, &format!("{window}-list"));
}

fn close(rig: &Rig, cx: &mut TestAppContext) {
    rig.press(cx, "escape");
}

#[gpui_kit::test]
fn a_language_is_found_downloaded_and_synced(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let french = language_export("French", "0.1.0");
    let french = id_of(&hub.seed_pack(PackKind::I18n, BOB, &french, None));
    hub.seed_pack(PackKind::I18n, BOB, &language_export("German", "0.1.0"), None);
    let rig = start_online(cx, ON, &hub, ALICE);
    open_window(&rig, cx, "language-packs");

    click(&rig, cx, "language-packs-tab-hub");
    let row = format!("language-packs-hub-row-{french}");
    wait_for(&rig, cx, &row);
    // Two letters search, after a pause; one shows the newest again.
    replace_text(&rig, cx, "language-packs-search-input", "Ger");
    wait_gone(&rig, cx, &row);
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "G");
    wait_for(&rig, cx, &row);

    click(&rig, cx, &format!("language-packs-hub-download-{french}"));
    // The store has the pack before the app has the answer that chooses it.
    rig.wait(cx, "the pack to be chosen", |_, cx| {
        config(cx, "language").is_some_and(|language| language.starts_with("pack:"))
    });
    let (id, _, post) = languages(cx).remove(0);
    assert_eq!(post, french);
    assert_eq!(config(cx, "language"), Some(format!("pack:{id}")));
    wait_for(&rig, cx, &format!("language-packs-hub-installed-{french}"));

    click(&rig, cx, "language-packs-tab-installed");
    wait_for(&rig, cx, &format!("language-packs-row-{id}"));
    // Another account's post: it can be opened and synced, not changed.
    assert!(rig.exists(cx, name(&format!("language-packs-open-{id}"))));
    assert!(!rig.exists(cx, name(&format!("language-packs-update-{id}"))));
    click(&rig, cx, &format!("language-packs-sync-{id}"));
    let result = format!("language-packs-result-{id}");
    wait_for(&rig, cx, &result);
    assert_eq!(rig.label(cx, name(&result)), translated(cx, "common.synced"));
    // The Hub is asked once about the posts, not at every list.
    assert_eq!(asked(&hub, "i18n.timestamps").len(), 1);
}

/// Clicks `id` and then `close` without letting anything else run, so that
/// what the first click started is not answered before the window is gone.
fn click_and_close(rig: &Rig, cx: &mut TestAppContext, id: &str, close: &str) {
    wait_for(rig, cx, id);
    let (id, close) = (name(id), name(close));
    let window = cx.update(|cx| state::main_window(cx)).expect("a window");
    let clicked = cx.update_window(window, |_, window, cx| {
        window.click(id, cx);
        window.click(close, cx);
    });
    clicked.expect("the window is open");
}

#[gpui_kit::test]
fn a_downloaded_language_is_chosen_after_the_window_is_closed(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let french = id_of(&hub.seed_pack(PackKind::I18n, BOB, &language_export("French", "0.1.0"), None));
    let rig = start_online(cx, ON, &hub, ALICE);
    open_window(&rig, cx, "language-packs");
    click(&rig, cx, "language-packs-tab-hub");

    let download = format!("language-packs-hub-download-{french}");
    click_and_close(&rig, cx, &download, "language-packs-modal-close");

    rig.wait(cx, "the pack to be chosen", |_, cx| {
        let found = languages(cx);
        found.first().is_some_and(|(id, ..)| config(cx, "language") == Some(format!("pack:{id}")))
    });
}

#[gpui_kit::test]
fn a_delete_goes_on_after_the_window_is_closed(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    let pack = json(&sample("themes/kanagawa-wave.json"));
    let input = theme_packs::SaveThemeInput { pack: Some(pack), ..Default::default() };
    let meta = theme_packs::save_pack(&stores(cx), input).unwrap();
    let id = meta.id().unwrap().to_string_lossy().into_owned();
    open_window(&rig, cx, "theme-packs");
    click(&rig, cx, &format!("theme-packs-upload-{id}"));
    rig.wait(cx, "the link", |_, cx| !themes(cx)[0].2.is_empty());
    wait_for(&rig, cx, &format!("theme-packs-remove-{id}"));

    click(&rig, cx, &format!("theme-packs-delete-{id}"));
    let confirm = format!("theme-packs-confirm-delete-{id}");
    click_and_close(&rig, cx, &confirm, "theme-packs-close");

    rig.wait(cx, "the delete", |_, cx| themes(cx).is_empty());
    assert_eq!(asked(&hub, "theme.delete").len(), 1);
}

#[gpui_kit::test]
fn a_name_kept_by_closing_the_window_reaches_the_post(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    let pack = json(&sample("i18n/i18n-packs-Japanese.json"));
    let input = language_packs::SavePackInput { pack: Some(pack), ..Default::default() };
    let meta = language_packs::save_pack(&stores(cx), input).unwrap();
    let id = meta.id().unwrap().to_string_lossy().into_owned();
    open_window(&rig, cx, "language-packs");
    click(&rig, cx, &format!("language-packs-upload-{id}"));
    rig.wait(cx, "the link", |_, cx| !languages(cx)[0].2.is_empty());
    wait_for(&rig, cx, &format!("language-packs-update-{id}"));

    replace_text(&rig, cx, &format!("language-packs-name-{id}"), "Mine");
    rig.click(cx, name("language-packs-modal-close"));

    rig.wait(cx, "the update", |_, _| asked(&hub, "i18n.update").len() == 1);
    assert_eq!(languages(cx)[0].1, "Mine");
}

#[gpui_kit::test]
fn a_preview_ends_with_a_window_that_is_still_waiting(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let wave = json(&sample("themes/kanagawa-wave.json"));
    let post = id_of(&hub.seed_pack(PackKind::Theme, BOB, &wave, None));
    let rig = start_online(cx, ON, &hub, ALICE);
    open_window(&rig, cx, "theme-packs");
    click(&rig, cx, "theme-packs-tab-hub");
    click(&rig, cx, &format!("theme-packs-hub-preview-{post}"));
    rig.wait(cx, "the colors", |_, cx| {
        cx.update(|cx| matches!(theme::selection(cx), ThemeSelection::Pack { .. }))
    });

    click_and_close(&rig, cx, &format!("theme-packs-hub-download-{post}"), "theme-packs-close");

    // Still waiting for the download, and the colors are back already.
    cx.update(|cx| assert_eq!(theme::selection(cx), &ThemeSelection::System));
    rig.wait(cx, "the pack", |_, cx| themes(cx).len() == 1);
    assert!(!rig.exists(cx, name("theme-packs-list")));
}

#[gpui_kit::test]
fn a_second_download_does_not_wait_for_the_first(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let seed = |name: &str| id_of(&hub.seed_pack(PackKind::I18n, BOB, &language_export(name, "0.1.0"), None));
    let (french, german) = (seed("French"), seed("German"));
    let rig = start_online(cx, ON, &hub, ALICE);
    open_window(&rig, cx, "language-packs");
    click(&rig, cx, "language-packs-tab-hub");
    wait_for(&rig, cx, &format!("language-packs-hub-row-{french}"));
    wait_for(&rig, cx, &format!("language-packs-hub-row-{german}"));

    let download = |post: &str| name(&format!("language-packs-hub-download-{post}"));
    let (first, second) = (download(&french), download(&german));
    rig.with(cx, |window, cx| {
        window.click(first, cx);
        window.click(second, cx);
    });

    // Both are installed, and one of the two is in use.
    rig.wait(cx, "both packs, one chosen", |_, cx| {
        let chosen = config(cx, "language");
        let found = languages(cx);
        found.len() == 2 && found.iter().any(|(id, ..)| chosen == Some(format!("pack:{id}")))
    });
    for post in [&french, &german] {
        wait_for(&rig, cx, &format!("language-packs-hub-installed-{post}"));
    }
}

#[gpui_kit::test]
fn a_newer_post_and_a_removed_one_are_marked(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let french = language_export("French", "0.2.0");
    let french = id_of(&hub.seed_pack(PackKind::I18n, BOB, &french, None));
    let rig = start_online(cx, "", &hub, ALICE);
    let save = |cx: &mut TestAppContext, name: &str, post: &str| {
        let input = language_packs::SavePackInput {
            pack: Some(json(&format!(r#"{{"name":"{name}","version":"0.1.0"}}"#))),
            hub_post_id: Field::Set(post.into()),
            hub_updated_at: Field::Set("2000-01-01T00:00:00.000Z".into()),
            ..Default::default()
        };
        let meta = language_packs::save_pack(&stores(cx), input).unwrap();
        meta.id().unwrap().to_string_lossy().into_owned()
    };
    let older = save(cx, "French", &french);
    let gone = save(cx, "Gone", "no-such-post");
    open_window(&rig, cx, "language-packs");
    wait_for(&rig, cx, &format!("language-packs-update-available-{older}"));
    let removed = translated(cx, "keyLabels.hubRemoved");
    assert_eq!(rig.label(cx, name(&format!("language-packs-timestamp-{gone}"))), removed);
}

#[gpui_kit::test]
fn an_installed_language_is_posted_updated_renamed_and_removed(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    let pack = json(&sample("i18n/i18n-packs-Japanese.json"));
    let input = language_packs::SavePackInput { pack: Some(pack), ..Default::default() };
    let meta = language_packs::save_pack(&stores(cx), input).unwrap();
    let id = meta.id().unwrap().to_string_lossy().into_owned();
    open_window(&rig, cx, "language-packs");

    click(&rig, cx, &format!("language-packs-upload-{id}"));
    rig.wait(cx, "the link", |_, cx| !languages(cx)[0].2.is_empty());
    let post = languages(cx)[0].2.clone();
    assert_eq!(asked(&hub, "i18n.create").len(), 1);

    click(&rig, cx, &format!("language-packs-update-{id}"));
    rig.wait(cx, "the update", |_, _| asked(&hub, "i18n.update").len() == 1);
    assert!(asked(&hub, "i18n.update")[0].path.ends_with(&post));

    // The post follows a new name.
    wait_for(&rig, cx, &format!("language-packs-update-{id}"));
    replace_text(&rig, cx, &format!("language-packs-name-{id}"), "Mine");
    rig.press(cx, "enter");
    rig.wait(cx, "the second update", |_, _| asked(&hub, "i18n.update").len() == 2);

    click(&rig, cx, &format!("language-packs-remove-{id}"));
    click(&rig, cx, &format!("language-packs-confirm-remove-{id}"));
    rig.wait(cx, "the unlink", |_, cx| languages(cx)[0].2.is_empty());
    assert_eq!(asked(&hub, "i18n.delete").len(), 1);
    // The pack itself stays.
    assert_eq!(languages(cx)[0].1, "Mine");
}

#[gpui_kit::test]
fn deleting_an_own_posted_pack_deletes_the_post_first(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    let pack = json(&sample("themes/kanagawa-wave.json"));
    let input = theme_packs::SaveThemeInput { pack: Some(pack), ..Default::default() };
    let meta = theme_packs::save_pack(&stores(cx), input).unwrap();
    let id = meta.id().unwrap().to_string_lossy().into_owned();
    open_window(&rig, cx, "theme-packs");
    click(&rig, cx, &format!("theme-packs-upload-{id}"));
    rig.wait(cx, "the link", |_, cx| !themes(cx)[0].2.is_empty());
    wait_for(&rig, cx, &format!("theme-packs-remove-{id}"));

    // The Hub refuses: the pack stays.
    hub.inject(Fault::new(500, 1).only("theme.delete"));
    click(&rig, cx, &format!("theme-packs-delete-{id}"));
    click(&rig, cx, &format!("theme-packs-confirm-delete-{id}"));
    wait_for(&rig, cx, "theme-packs-error");
    assert_eq!(themes(cx).len(), 1);

    click(&rig, cx, &format!("theme-packs-delete-{id}"));
    click(&rig, cx, &format!("theme-packs-confirm-delete-{id}"));
    rig.wait(cx, "the delete", |_, cx| themes(cx).is_empty());
    assert_eq!(asked(&hub, "theme.delete").len(), 2);
}

#[gpui_kit::test]
fn a_theme_is_previewed_and_downloaded(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let wave = json(&sample("themes/kanagawa-wave.json"));
    let post = id_of(&hub.seed_pack(PackKind::Theme, BOB, &wave, None));
    let rig = start_online(cx, ON, &hub, ALICE);
    open_window(&rig, cx, "theme-packs");
    click(&rig, cx, "theme-packs-tab-hub");
    let preview = format!("theme-packs-hub-preview-{post}");
    click(&rig, cx, &preview);
    rig.wait(cx, "the colors", |_, cx| {
        cx.update(|cx| matches!(theme::selection(cx), ThemeSelection::Pack { .. }))
    });
    // Packs that change meanwhile leave the preview on screen.
    cx.update(|cx| {
        let appearance = app_state(cx).appearance.clone();
        appearance.update(cx, |appearance, cx| appearance.packs_changed(cx));
        assert!(matches!(theme::selection(cx), ThemeSelection::Pack { .. }));
    });
    // Leaving the tab goes back.
    click(&rig, cx, "theme-packs-tab-installed");
    cx.update(|cx| assert_eq!(theme::selection(cx), &ThemeSelection::System));
    click(&rig, cx, "theme-packs-tab-hub");
    click(&rig, cx, &preview);
    cx.update(|cx| assert!(matches!(theme::selection(cx), ThemeSelection::Pack { .. })));
    // So does closing the window.
    close(&rig, cx);
    rig.wait(cx, "the chosen theme", |_, cx| cx.update(|cx| theme::selection(cx) == &ThemeSelection::System));
    assert!(themes(cx).is_empty());

    open_window(&rig, cx, "theme-packs");
    click(&rig, cx, "theme-packs-tab-hub");
    click(&rig, cx, &format!("theme-packs-hub-download-{post}"));
    rig.wait(cx, "the pack", |_, cx| themes(cx).len() == 1);
    assert_eq!(themes(cx)[0].2, post);
}

#[gpui_kit::test]
fn an_import_over_a_posted_pack_updates_the_post(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    let pack = json(&sample("themes/kanagawa-wave.json"));
    let input = theme_packs::SaveThemeInput { pack: Some(pack), ..Default::default() };
    let meta = theme_packs::save_pack(&stores(cx), input).unwrap();
    let id = meta.id().unwrap().to_string_lossy().into_owned();
    open_window(&rig, cx, "theme-packs");
    click(&rig, cx, &format!("theme-packs-upload-{id}"));
    rig.wait(cx, "the link", |_, cx| !themes(cx)[0].2.is_empty());

    let file = rig.user_data().join("again.json");
    std::fs::write(&file, sample("themes/kanagawa-wave.json")).unwrap();
    click(&rig, cx, "theme-packs-import-button");
    cx.simulate_path_prompt_response(move |_| Some(vec![file]));
    rig.wait(cx, "the update", |_, _| asked(&hub, "theme.update").len() == 1);
    let result = format!("theme-packs-result-{id}");
    let synced = translated(cx, "common.synced");
    rig.wait(cx, "the badge", |rig, cx| {
        rig.exists(cx, name(&result)) && rig.label(cx, name(&result)) == synced
    });
}

#[gpui_kit::test]
fn key_labels_are_found_downloaded_and_posted(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let map = json(r#"{"KC_A":"Q"}"#);
    let post = id_of(&hub.seed_key_label(BOB, "Theirs", map, None, false, None));
    let rig = start_online(cx, ON, &hub, ALICE);
    let file = rig.user_data().join("mine.json");
    std::fs::write(&file, r#"{"name":"Mine","map":{"KC_B":"Q"}}"#).unwrap();
    pipette_keyboard_stores::import_key_label_files(&stores(cx), &[file]);
    let mine = labels(cx)[0].0.clone();
    open_window(&rig, cx, "key-labels");

    click(&rig, cx, "key-labels-tab-hub");
    click(&rig, cx, &format!("key-labels-download-{post}"));
    rig.wait(cx, "the label", |_, cx| labels(cx).len() == 2);
    click(&rig, cx, "key-labels-tab-installed");

    click(&rig, cx, &format!("key-labels-upload-{mine}"));
    rig.wait(cx, "the link", |_, cx| labels(cx).iter().any(|(id, _, post)| *id == mine && !post.is_empty()));
    assert_eq!(asked(&hub, "keyLabels.create").len(), 1);
    // Another account's label is not renamed, and is synced.
    let theirs = labels(cx).into_iter().find(|(_, n, _)| n == "Theirs").unwrap().0;
    click(&rig, cx, &format!("key-labels-sync-{theirs}"));
    let result = format!("key-labels-result-{theirs}");
    wait_for(&rig, cx, &result);
    assert_eq!(rig.label(cx, name(&result)), translated(cx, "hub.syncSuccess"));

    click(&rig, cx, &format!("key-labels-remove-{mine}"));
    click(&rig, cx, &format!("key-labels-confirm-remove-{mine}"));
    rig.wait(cx, "the unlink", |_, cx| labels(cx).iter().any(|(id, _, post)| *id == mine && post.is_empty()));
}

#[gpui_kit::test]
fn a_search_that_fails_is_told(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    hub.inject(Fault::new(500, 1).only("i18n.list"));
    let rig = start_online(cx, "", &hub, ALICE);
    open_window(&rig, cx, "language-packs");
    click(&rig, cx, "language-packs-tab-hub");
    wait_for(&rig, cx, "language-packs-error");
    // The hint and its link are there before a search has found anything.
    assert!(rig.exists(cx, name("language-packs-hub-initial-link")));
}

/// Signed in, the status bar tells whether the Hub answers: it does not
/// while it is switched off.
#[gpui_kit::test]
fn the_status_bar_tells_whether_the_hub_answers(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, r#"{"hubEnabled": true}"#, &hub, ALICE);
    rig.connect(cx);
    let told = |rig: &Rig, cx: &mut TestAppContext, key: &str| {
        let want = translated(cx, key);
        rig.wait(cx, key, |rig, cx| {
            rig.exists(cx, name("hub-status")) && rig.label(cx, name("hub-status")) == want
        });
    };
    told(&rig, cx, "hub.hubConnected");
    cx.update(|cx| {
        let config = app_state(cx).config.clone();
        config.update(cx, |config, cx| config.set("hubEnabled", Value::Bool(false), cx));
    });
    told(&rig, cx, "hub.hubDisconnected");
}

#[gpui_kit::test]
fn the_status_bar_says_nothing_of_the_hub_while_signed_out(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"hubEnabled": true}"#);
    rig.connect(cx);
    assert!(!rig.exists(cx, name("hub-status")));
}

/// A failed search of the key labels says why, as the Hub's answer does.
#[gpui_kit::test]
fn a_label_search_that_fails_says_why(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    hub.inject(Fault::new(500, 1).only("keyLabels.list"));
    let rig = start_online(cx, "", &hub, ALICE);
    open_window(&rig, cx, "key-labels");
    click(&rig, cx, "key-labels-tab-hub");
    wait_for(&rig, cx, "key-labels-error");
    let told = rig.label(cx, name("key-labels-error"));
    assert!(told.contains("500"), "{told}");
}

#[gpui_kit::test]
fn a_label_never_installed_is_named_by_the_hub(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let map = json(r#"{"KC_A":"Q"}"#);
    let post = id_of(&hub.seed_key_label(BOB, "Theirs", map, None, false, None));
    let rig = start_online(cx, "", &hub, ALICE);
    rig.connect(cx);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.set_keyboard_layout(&post, cx));
    });
    rig.wait(cx, "the layout", |rig, cx| {
        let settings = rig.snapshot(cx).settings.clone();
        settings.is_some_and(|s| s.prefs.keyboard_layout.to_string_lossy() == post.as_str())
    });
    click(&rig, cx, "disconnect-button");
    rig.connect(cx);
    wait_for(&rig, cx, "missing-key-label-dialog");
    assert_eq!(asked(&hub, "keyLabels.get").len(), 1);
}

/// A preview left before its answer came holds no other act up.
#[gpui_kit::test]
fn a_theme_preview_left_before_its_answer_holds_nothing_up(cx: &mut TestAppContext) {
    let hub = hub_with_alice();
    let rig = start_online(cx, ON, &hub, ALICE);
    rig.connect(cx);
    let model = cx.update(|cx| PacksModel::new(Packs::Theme, cx));
    rig.wait(cx, "the list", |_, cx| cx.update(|cx| model.read(cx).loaded()));
    model.update(cx, |model, cx| {
        model.preview("some-post", cx);
        model.stop_preview(cx);
    });
    rig.settled(cx);
    assert_eq!(model.update(cx, |model, _| model.pending().map(str::to_owned)), None);
}
