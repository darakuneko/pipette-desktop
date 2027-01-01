// SPDX-License-Identifier: GPL-2.0-or-later
//! The texts of english.json that are looked up by keys built from data:
//! every key the data asks for is there, and the namespaces the data owns
//! hold no key it does not ask for.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeSet, HashSet};

use pipette_i18n::{Catalog, english_pack_body, flatten_translations};
use pipette_js_json::{Object, Value};
use pipette_keyboard_data::qmk_settings::QMK_SETTINGS_TABS;
use pipette_keycodes::{Category, KeyboardContext, KeycodeTable};
use pipette_sync_runtime::SyncCredentialFailureReason;
use pipette_ui::picker::labels::tooltip_text;

/// english.json by dotted key.
fn english() -> Object {
    flatten_translations(english_pack_body())
}

fn text<'a>(english: &'a Object, key: &str) -> Option<&'a str> {
    english.get(key).and_then(Value::as_str)
}

/// The keys under `namespace` that `used` does not name.
fn orphans(english: &Object, namespace: &str, used: &BTreeSet<String>) -> Vec<String> {
    let prefix = format!("{namespace}.");
    english
        .keys()
        .map(|key| key.to_string_lossy().into_owned())
        .filter(|key| key.starts_with(&prefix) && !used.contains(key))
        .collect()
}

#[test]
fn every_keycode_tooltip_is_an_english_text() {
    // A keyboard with each family of keycodes.
    let keyboard = KeyboardContext {
        vial_protocol: 6,
        layers: 16,
        macro_count: 4,
        tap_dance_count: 4,
        custom_keycodes: None,
        midi: "advanced".to_owned(),
        supported_features: HashSet::new(),
    };
    let table = KeycodeTable::for_keyboard(&keyboard).unwrap();
    let english = english();
    let catalog = Catalog::english();
    let mut used = BTreeSet::new();
    let mut wrong = BTreeSet::new();
    for keycode in Category::ALL_CATEGORIES.iter().flat_map(|&category| table.keycodes(category)) {
        let Some(tooltip) = keycode.tooltip.as_deref() else { continue };
        let Some(key) = keycode.tooltip_key.as_deref() else {
            wrong.insert(format!("{}: a tooltip without a key", keycode.qmk_id));
            continue;
        };
        used.insert(key.to_owned());
        // Without the key the app shows `tooltip` itself, so look first.
        if text(&english, key).is_none() {
            wrong.insert(format!("{}: english.json has no {key}", keycode.qmk_id));
        } else if tooltip_text(&catalog, keycode).as_deref() != Some(tooltip) {
            wrong.insert(format!("{}: {key} is not {tooltip:?}", keycode.qmk_id));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(!used.is_empty());
    assert_eq!(orphans(&english, "keycodeTooltip", &used), Vec::<String>::new());
}

#[test]
fn every_qmk_settings_field_is_named_by_its_english_text() {
    let english = english();
    let mut used = BTreeSet::new();
    let mut wrong = Vec::new();
    for field in QMK_SETTINGS_TABS.iter().flat_map(|tab| tab.fields) {
        let key = field.i18n_key();
        if text(&english, &key) != Some(field.title) {
            wrong.push(format!("{key} is not {:?}", field.title));
        }
        assert!(used.insert(key.clone()), "two fields have the key {key}");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(!used.is_empty());
    assert_eq!(orphans(&english, "qmkSettingsField", &used), Vec::<String>::new());
}

/// The reason after `reason`, from `None` through every one of them. A new
/// reason does not compile until it has its place here.
fn next_reason(reason: Option<SyncCredentialFailureReason>) -> Option<SyncCredentialFailureReason> {
    use SyncCredentialFailureReason as Reason;
    match reason {
        None => Some(Reason::Unauthenticated),
        Some(Reason::Unauthenticated) => Some(Reason::NoPasswordFile),
        Some(Reason::NoPasswordFile) => Some(Reason::DecryptFailed),
        Some(Reason::DecryptFailed) => Some(Reason::KeystoreUnavailable),
        Some(Reason::KeystoreUnavailable) => Some(Reason::RemoteCheckFailed),
        Some(Reason::RemoteCheckFailed) => None,
    }
}

#[test]
fn every_sync_credential_failure_has_an_english_text() {
    let english = english();
    let mut missing = Vec::new();
    for reason in std::iter::successors(next_reason(None), |&reason| next_reason(Some(reason))) {
        // The sync's status and the password form name the same reasons.
        for namespace in ["readiness", "changePasswordError"] {
            let key = format!("sync.{namespace}.{}", reason.as_str());
            if text(&english, &key).is_none_or(str::is_empty) {
                missing.push(key);
            }
        }
    }
    assert!(missing.is_empty(), "english.json has no text for {missing:#?}");
}

/// A key the packs lack shows in English.
#[test]
fn the_bundled_packs_have_every_english_text() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sample-packs/i18n");
    let mut packs = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let pack = pipette_js_json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let version = pack.as_object().and_then(|pack| pack.get("version")).and_then(Value::as_str);
        assert_eq!(version, Some(pipette_i18n::base_revision()), "{path:?}");
        let texts = flatten_translations(&pack);
        let missing: Vec<_> =
            english().keys().filter(|key| texts.get(&key.to_string_lossy()).is_none()).cloned().collect();
        assert!(missing.is_empty(), "{path:?} lacks {missing:?}");
        packs += 1;
    }
    assert!(packs >= 4, "{packs}");
}
