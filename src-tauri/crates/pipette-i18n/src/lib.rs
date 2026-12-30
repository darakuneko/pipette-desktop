// SPDX-License-Identifier: GPL-2.0-or-later
//! The UI texts of the app, resolved as the renderer's i18next instance
//! (src/renderer/i18n) resolves them.
//!
//! A [`Catalog`] is the built-in English (english.json, embedded) with at
//! most one language pack laid over it. A key is looked up in the pack first
//! and then in English. A pack declares no language, so the plural form is
//! the same for every catalog: `_one` when the count is 1, `_other`
//! otherwise, after `_zero` when the count is 0.
//!
//! - [`Catalog::t`]: a message, with `{{name}}` placeholders and `$t(key)`
//!   references resolved;
//! - [`Catalog::t_list`]: a message that is a list of texts;
//! - [`Catalog::rich`]: a message split at the tags of named components;
//! - [`compute_coverage`] and friends: how much of English a pack covers.
//!
//! These are the forms english.json and the sample packs use. A reference
//! takes no options, and a placeholder no format.
//!
//! A pack is checked before it is installed by
//! `pipette_pack_stores::i18n_validate::validate_pack`, not here. That check
//! does not bound the length of a message or what it expands to, so this
//! crate does: see [`MAX_MESSAGE_BYTES`].

use std::sync::LazyLock;

use pipette_js_json::{Object, Value};

mod args;
mod coverage;
mod interpolate;
mod js;
mod rich;
mod translate;

pub use args::{Arg, Args};
pub use coverage::{
    CoverageResult, DEFAULT_SAMPLE_LIMIT, build_subset_from_keys, compute_coverage, compute_coverage_sample,
    flatten_translations, strip_meta_keys,
};
pub use rich::Span;
pub use translate::{Catalog, MAX_MESSAGE_BYTES};

const ENGLISH_JSON: &str = include_str!("../../../../src/renderer/i18n/locales/english.json");

/// english.json as it is, with its `name` and `version`.
static ENGLISH_BODY: LazyLock<Value> = LazyLock::new(|| {
    // A test parses the embedded file.
    pipette_js_json::parse(ENGLISH_JSON).unwrap_or_else(|_| Value::Object(Object::new()))
});

/// The English translations: the body without its `name` and `version`.
static ENGLISH: LazyLock<Object> = LazyLock::new(|| {
    let Value::Object(body) = &*ENGLISH_BODY else { return Object::new() };
    body.iter()
        .filter(|(key, _)| !matches!(key.as_str(), Some("name" | "version")))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
});

/// The built-in English pack, the baseline of every coverage
/// (`ENGLISH_PACK_BODY`).
pub fn english_pack_body() -> &'static Value {
    &ENGLISH_BODY
}

/// The `version` of english.json (`BASE_REVISION`): a pack that covered
/// every key of an older one is measured again.
pub fn base_revision() -> &'static str {
    ENGLISH_BODY.as_object().and_then(|body| body.get("version")).and_then(Value::as_str).unwrap_or("0.0.0")
}

#[cfg(test)]
mod tests;
