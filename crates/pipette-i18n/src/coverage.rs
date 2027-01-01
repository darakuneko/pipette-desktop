// SPDX-License-Identifier: GPL-2.0-or-later
//! How much of English a language pack covers (src/shared/i18n/coverage.ts).

use std::collections::HashSet;

use pipette_js_json::{JsString, Object, Value};

/// How many missing and excess keys the app shows of a coverage.
pub const DEFAULT_SAMPLE_LIMIT: usize = 200;

const MAX_DEPTH: usize = 16;
/// The longest `path.to.key` that is listed, in UTF-16 units; a pack can
/// write a key of any length over any number of others. english.json's
/// longest is under 100.
const MAX_PATH_UNITS: usize = 1024;
/// The most all the listed paths of one body add up to, in UTF-16 units.
const MAX_FLATTENED_UNITS: usize = 1024 * 1024;
const RESERVED_TOP_LEVEL_KEYS: [&str; 2] = ["name", "version"];
const DANGEROUS_KEYS: [&str; 3] = ["__proto__", "constructor", "prototype"];

/// The names every JavaScript object answers `in` for. A pack key of one of
/// these names is not listed as excess.
const OBJECT_MEMBERS: [&str; 12] = [
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

/// `CoverageResult`.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverageResult {
    pub total_keys: usize,
    pub covered_keys: usize,
    /// Sorted. A sample is cut at its limit; the counts are not.
    pub missing_keys: Vec<String>,
    pub excess_keys: Vec<String>,
    /// `covered_keys / total_keys`, 1 for an empty baseline.
    pub coverage_ratio: f64,
}

fn named(key: &JsString, names: &[&str]) -> bool {
    key.as_str().is_some_and(|key| names.contains(&key))
}

/// The walk of a body: the path of the node at hand and what is listed.
#[derive(Default)]
struct Flatten {
    out: Object,
    path: Vec<u16>,
    listed: usize,
}

impl Flatten {
    fn list(&mut self, text: Value) {
        let listed = self.listed + self.path.len();
        if listed <= MAX_FLATTENED_UNITS {
            self.listed = listed;
            self.out.insert(JsString::from_utf16(self.path.clone()), text);
        }
    }

    fn visit(&mut self, node: &Value, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        match node {
            Value::String(_) => self.list(node.clone()),
            // A list is one key, its texts joined.
            Value::Array(items) => {
                let mut units = Vec::new();
                let texts = items.iter().filter_map(|item| match item {
                    Value::String(text) => Some(text),
                    _ => None,
                });
                for (i, text) in texts.enumerate() {
                    if i > 0 {
                        units.push(u16::from(b'\n'));
                    }
                    units.extend(text.utf16_units());
                }
                self.list(Value::String(JsString::from_utf16(units)));
            }
            Value::Object(object) => self.entries(object, depth),
            _ => {}
        }
    }

    fn entries(&mut self, object: &Object, depth: usize) {
        for (key, value) in object.iter() {
            if named(key, &DANGEROUS_KEYS) || (depth == 0 && named(key, &RESERVED_TOP_LEVEL_KEYS)) {
                continue;
            }
            let parent = self.path.len();
            if depth > 0 {
                self.path.push(u16::from(b'.'));
            }
            self.path.extend(key.utf16_units());
            // Every path below is longer still.
            if self.path.len() <= MAX_PATH_UNITS {
                self.visit(value, depth + 1);
            }
            self.path.truncate(parent);
        }
    }
}

/// The translations of a pack body as `path.to.key` → text
/// (`flattenTranslations`). The `name` and `version` of the body are not
/// among them, nor is a path longer than any key of the app.
pub fn flatten_translations(body: &Value) -> Object {
    let mut flatten = Flatten::default();
    if let Value::Object(object) = body {
        flatten.entries(object, 0);
    }
    flatten.out
}

/// `keys` in JavaScript's default sort order, the first `limit` of them.
fn sample(mut keys: Vec<&JsString>, limit: usize) -> Vec<String> {
    keys.sort_by_cached_key(|key| key.utf16_units());
    keys.into_iter().take(limit).map(|key| key.to_string_lossy().into_owned()).collect()
}

/// Which keys of `base` the pack has (`computeCoverage`), with every missing
/// and excess key: what a template of the missing keys is built from.
pub fn compute_coverage(pack: &Value, base: &Value) -> CoverageResult {
    compute_coverage_sample(pack, base, usize::MAX)
}

/// [`compute_coverage`] with at most `limit` keys in each list, to show:
/// [`DEFAULT_SAMPLE_LIMIT`] is what the app shows.
pub fn compute_coverage_sample(pack: &Value, base: &Value, limit: usize) -> CoverageResult {
    let base = flatten_translations(base);
    let pack = flatten_translations(pack);
    let pack_keys: HashSet<&JsString> = pack.keys().collect();
    let base_keys: HashSet<&JsString> = base.keys().collect();

    let missing: Vec<&JsString> = base.keys().filter(|key| !pack_keys.contains(*key)).collect();
    let excess: Vec<&JsString> =
        pack.keys().filter(|key| !base_keys.contains(*key) && !named(key, &OBJECT_MEMBERS)).collect();

    let total_keys = base.len();
    let covered_keys = total_keys - missing.len();
    // Key counts are far below 2^52.
    #[allow(clippy::cast_precision_loss)]
    let coverage_ratio = if total_keys == 0 { 1.0 } else { covered_keys as f64 / total_keys as f64 };
    CoverageResult {
        total_keys,
        covered_keys,
        missing_keys: sample(missing, limit),
        excess_keys: sample(excess, limit),
        coverage_ratio,
    }
}

/// The part of `base` under the dot-separated `key_paths`
/// (`buildSubsetFromKeys`): the file of missing keys a translator fills in.
pub fn build_subset_from_keys<S: AsRef<str>>(base: &Value, key_paths: &[S]) -> Object {
    let mut out = Object::new();
    let Value::Object(base) = base else { return out };
    for path in key_paths {
        let segments: Vec<&str> = path.as_ref().split('.').collect();
        if segments.first().is_some_and(|first| RESERVED_TOP_LEVEL_KEYS.contains(first)) {
            continue;
        }
        if segments.iter().any(|segment| DANGEROUS_KEYS.contains(segment)) {
            continue;
        }
        let Some((first, rest)) = segments.split_first() else { continue };
        let source = rest.iter().try_fold(base.get(first), |node, segment| match node {
            Some(Value::Object(object)) => Some(object.get(segment)),
            _ => None,
        });
        if let Some(value) = source.flatten() {
            put(&mut out, &segments, value);
        }
    }
    out
}

/// Sets the value at `segments`, making the objects on the way.
fn put(into: &mut Object, segments: &[&str], value: &Value) {
    match segments {
        [] => {}
        [last] => {
            into.insert(*last, value.clone());
        }
        [first, rest @ ..] => {
            let mut next = match into.get(first) {
                Some(Value::Object(object)) => object.clone(),
                _ => Object::new(),
            };
            put(&mut next, rest, value);
            into.insert(*first, Value::Object(next));
        }
    }
}

/// The translation tree of a pack body, without its `name` and `version`
/// (`stripMetaKeys`).
pub fn strip_meta_keys(pack: &Value) -> Object {
    let Value::Object(pack) = pack else { return Object::new() };
    pack.iter()
        .filter(|(key, _)| !named(key, &RESERVED_TOP_LEVEL_KEYS) && !named(key, &DANGEROUS_KEYS))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}
