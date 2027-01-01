// SPDX-License-Identifier: GPL-2.0-or-later
//! `t()`: the lookup of a key in the pack and in English, its plural form,
//! and the `$t(key)` references of the message (i18next's `Translator`).

use std::borrow::Cow;
use std::sync::Arc;

use pipette_js_json::{Object, Value};

use crate::args::{Arg, Args};
use crate::interpolate::{Expansion, MAX_NEST_DEPTH, MAX_REFERENCES, interpolate};
use crate::{ENGLISH, js, strip_meta_keys};

const BUILTIN_ENGLISH: &str = "builtin:en";
/// The only namespace the catalogs have.
const NAMESPACE: &str = "translation";

/// The longest message a language pack can set, in bytes; a longer one is
/// left to English. The longest of english.json and the sample packs is
/// under 600.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024;

/// The built-in English, alone or under a language pack. It does not change:
/// another language is another catalog.
#[derive(Clone, Debug)]
pub struct Catalog {
    language: String,
    pack: Option<Arc<Object>>,
    /// Looked up before the built-in English.
    base: Option<Arc<Object>>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self::english()
    }
}

/// The messages left out of a pack for their length.
#[derive(Default)]
struct TooLong {
    count: usize,
    first: Option<String>,
}

/// `value` without the messages over [`MAX_MESSAGE_BYTES`]. One in a list
/// becomes `null`, so that the others keep their places.
fn bounded(value: &Value, path: &mut Vec<String>, too_long: &mut TooLong) -> Option<Value> {
    match value {
        Value::String(text) if text.to_string_lossy().len() > MAX_MESSAGE_BYTES => {
            too_long.count += 1;
            // The keys are the pack's, so the log takes only their start.
            too_long.first.get_or_insert_with(|| path.join(".").chars().take(200).collect());
            None
        }
        Value::Array(items) => {
            let mut bounded_item = |(i, item): (usize, &Value)| {
                path.push(i.to_string());
                let item = bounded(item, path, too_long).unwrap_or(Value::Null);
                path.pop();
                item
            };
            Some(Value::Array(items.iter().enumerate().map(&mut bounded_item).collect()))
        }
        Value::Object(object) => Some(Value::Object(bounded_entries(object, path, too_long))),
        other => Some(other.clone()),
    }
}

fn bounded_entries(object: &Object, path: &mut Vec<String>, too_long: &mut TooLong) -> Object {
    let mut out = Object::with_capacity(object.len());
    for (key, value) in object.iter() {
        path.push(key.to_string_lossy().into_owned());
        if let Some(value) = bounded(value, path, too_long) {
            out.insert(key.clone(), value);
        }
        path.pop();
    }
    out
}

/// A value a lookup found that stands for a translation; `null` does not.
fn is_valid(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        // A number out of range is stored as `null`.
        Some(Value::Number(n)) => n.is_finite(),
        Some(_) => true,
    }
}

/// An own property of an object or an array.
fn child<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(object) => object.get(key),
        Value::Array(items) => {
            let index: usize = key.parse().ok()?;
            (index.to_string() == key).then(|| items.get(index)).flatten()
        }
        _ => None,
    }
}

/// The value at the dot-separated path `key`.
fn walk<'a>(tree: &'a Object, key: &str) -> Option<&'a Value> {
    let mut parts = key.split('.');
    let mut value = tree.get(parts.next()?)?;
    for part in parts {
        value = child(value, part)?;
    }
    Some(value)
}

/// The `$t(name)` references of a message as `(start, end, name)`. A name
/// holds none of `(),"'`: the forms with options are not references.
fn references(text: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let start = from + text[from..].find("$t(")?;
            let body = start + 3;
            from = body;
            // The next `$t(` holds a `(`, so no text is searched twice.
            let ends_name = |c| matches!(c, '(' | ')' | ',' | '"' | '\'');
            let Some(len) = text[body..].find(ends_name) else { continue };
            if text[body + len..].starts_with(')') {
                from = body + len + 1;
                return Some((start, from, &text[body..body + len]));
            }
        }
    })
}

/// The key without its namespace, and the namespace. A `:` in a key splits a
/// namespace off, unless the key holds a reference.
fn split_namespace(key: &str) -> (String, &str) {
    match key.split_once(':') {
        Some((namespace, rest)) if references(key).next().is_none() => (rest.replace(':', "."), namespace),
        _ => (key.to_owned(), NAMESPACE),
    }
}

/// The key a lookup ran for, what it found, and the exact key, plural suffix
/// included, that held it.
struct Found<'a> {
    key: String,
    value: Option<&'a Value>,
    used: String,
}

/// The text of a key before anything in it is resolved.
struct Written<'a> {
    text: Cow<'a, str>,
    /// Cleared for the text that says a key holds no message, which has
    /// nothing to resolve.
    expands: bool,
}

impl Catalog {
    /// The built-in English.
    pub fn english() -> Self {
        Self { language: BUILTIN_ENGLISH.to_owned(), pack: None, base: None }
    }

    /// English under the pack `id`, whose body is `body` as
    /// `pipette_js_json::parse` reads it. A message of the pack over
    /// [`MAX_MESSAGE_BYTES`] is left out.
    pub fn with_pack(id: &str, body: &Value) -> Self {
        let mut too_long = TooLong::default();
        let tree = bounded_entries(&strip_meta_keys(body), &mut Vec::new(), &mut too_long);
        if let Some(first) = &too_long.first {
            log::warn!(
                "language pack {id}: {} messages over {MAX_MESSAGE_BYTES} bytes are left to English, \
                 the first of them {first}",
                too_long.count
            );
        }
        Self::over_english(id, tree)
    }

    fn over_english(id: &str, tree: Object) -> Self {
        Self { language: format!("pack:{id}"), pack: Some(Arc::new(tree)), base: None }
    }

    /// The same catalog with the English of `body` over the built-in one,
    /// which still answers for a key `body` lacks. Tests that compare with
    /// recorded texts put the English those were recorded from here, so that
    /// a change of english.json leaves them be.
    #[must_use]
    pub fn with_base(self, body: &Value) -> Self {
        Self { base: Some(Arc::new(strip_meta_keys(body))), ..self }
    }

    /// A catalog that keeps every message of the pack, for the limits of the
    /// expansion itself.
    #[cfg(test)]
    pub(crate) fn unbounded(id: &str, body: &Value) -> Self {
        Self::over_english(id, strip_meta_keys(body))
    }

    /// `builtin:en` or `pack:{id}`: the language id of the app's settings.
    pub fn language(&self) -> &str {
        &self.language
    }

    /// The message of `key` with `args` in it. A key no catalog has is
    /// returned as it is, or as the `defaultValue` of `args`.
    pub fn t(&self, key: &str, args: &Args) -> String {
        self.message(key, args, &mut Expansion::new())
    }

    /// The messages of a key that is a list (`returnObjects: true`); `None`
    /// for a key that is not one. Each item falls back to English on its
    /// own, up to the length of the pack's list.
    pub fn t_list(&self, key: &str, args: &Args) -> Option<Vec<String>> {
        let found = self.find(key, args);
        let Some(Value::Array(items)) = found.value else { return None };
        let mut expansion = Expansion::new();
        let messages = items.iter().enumerate().map(|(i, item)| {
            let item_key = format!("{}.{i}", found.used);
            let message = self.message(&item_key, args, &mut expansion);
            // An item no lookup finds is written as the list holds it.
            match item {
                _ if message != item_key => message,
                Value::Null => String::new(),
                item => pipette_js_json::js_string(Some(item)),
            }
        });
        Some(messages.collect())
    }

    /// Looks `raw_key` up: in the pack, then in English, and in each the
    /// `_zero` form, the plural form and the key itself.
    fn find(&self, raw_key: &str, args: &Args) -> Found<'_> {
        let (key, namespace) = split_namespace(raw_key);
        let mut candidates = vec![key.clone()];
        if let Some(Arg::Number(count)) = args.get("count") {
            candidates.push(format!("{key}{}", if *count == 1.0 { "_one" } else { "_other" }));
            if *count == 0.0 {
                candidates.push(format!("{key}_zero"));
            }
        }
        let mut value = None;
        let mut used = key.clone();
        for tree in [self.pack.as_deref(), self.base.as_deref(), Some(&*ENGLISH)].into_iter().flatten() {
            if is_valid(value) {
                break;
            }
            // The most specific form first; an empty key ends the search.
            for candidate in candidates.iter().rev().take_while(|c| !c.is_empty()) {
                if is_valid(value) {
                    break;
                }
                used.clone_from(candidate);
                value = (namespace == NAMESPACE).then(|| walk(tree, candidate)).flatten();
            }
        }
        Found { key, value, used }
    }

    /// The message of a key the caller asked for.
    fn message(&self, raw_key: &str, args: &Args, expansion: &mut Expansion) -> String {
        let written = self.written(raw_key, args, args.get("defaultValue"));
        if !written.expands {
            return written.text.into_owned();
        }
        self.expand(&written.text, raw_key, args, None, expansion)
    }

    fn written<'a>(&'a self, raw_key: &str, args: &Args, default: Option<&'a Arg>) -> Written<'a> {
        let Found { key, value, .. } = self.find(raw_key, args);
        let text = match value.filter(|value| is_valid(Some(value))) {
            Some(Value::Object(_) | Value::Array(_)) => {
                let text = format!("key '{key} ({})' returned an object instead of string.", self.language);
                return Written { text: text.into(), expands: false };
            }
            Some(Value::String(text)) => text.to_string_lossy(),
            Some(other) => pipette_js_json::js_string(Some(other)).into(),
            None => default.and_then(Arg::text).unwrap_or_else(|| key.into()),
        };
        Written { text, expands: true }
    }

    /// The placeholders, then the references of a message. `parent` is the
    /// key whose message holds the reference to this one.
    fn expand(
        &self,
        message: &str,
        raw_key: &str,
        args: &Args,
        parent: Option<&str>,
        expansion: &mut Expansion,
    ) -> String {
        let before = references(message).count();
        let out = interpolate(message, args, expansion);
        // A value that brought a reference in leaves them all unresolved.
        let after = references(&out).count();
        if after == 0 || after > before {
            return out;
        }
        self.resolve_references(out, raw_key, args, parent, expansion)
    }

    /// Replaces each reference with the message of its key, which is not
    /// searched again.
    fn resolve_references(
        &self,
        message: String,
        raw_key: &str,
        args: &Args,
        parent: Option<&str>,
        expansion: &mut Expansion,
    ) -> String {
        let mut out = String::new();
        let mut copied = 0;
        for (start, end, name) in references(&message) {
            if expansion.references >= MAX_REFERENCES {
                break;
            }
            let key = js::trim(name);
            // A reference back to the message that asked for this one ends
            // there, as does one past the depth limit.
            let value = if parent == Some(key) || expansion.depth >= MAX_NEST_DEPTH {
                String::new()
            } else {
                let written = self.written(key, args, None);
                // What does not fit stays as the reference.
                if !expansion.take(written.text.len()) {
                    continue;
                }
                expansion.references += 1;
                if written.expands {
                    expansion.depth += 1;
                    let value = self.expand(&written.text, key, args, Some(raw_key), expansion);
                    expansion.depth -= 1;
                    value
                } else {
                    written.text.into_owned()
                }
            };
            out.push_str(&message[copied..start]);
            out.push_str(&value);
            copied = end;
        }
        out.push_str(&message[copied..]);
        out
    }
}
