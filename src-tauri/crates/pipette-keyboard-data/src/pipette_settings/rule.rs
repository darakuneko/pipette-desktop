// SPDX-License-Identifier: GPL-2.0-or-later
//! The shape of a settings file as a tree of rules (`src/shared/
//! settings-rules.ts`). A value, or an entry of a collection, that does not
//! follow its rule is judged by itself: a read leaves only it out, and a write
//! keeps it in the file.

use pipette_js_json::{JsString, Object, Value};

pub(crate) enum Rule {
    /// The value as a whole.
    Field(fn(&Value) -> bool),
    /// `null`, or an object whose named properties each follow their rule.
    /// Other properties are not judged.
    Section(&'static [(&'static str, Rule)]),
    /// An array whose items say by their place what they belong to; an
    /// invalid one reads as `""`.
    Items(fn(&Value) -> bool),
    /// `null`, or an array without fixed places.
    List(fn(&Value) -> bool),
    /// `null`, or an object used as a map.
    Map(fn(&JsString, &Value) -> bool),
    /// `null`, or an array of records identified by `date`, whose `name` the
    /// user can clear.
    Records(fn(&Value) -> bool),
}

/// The value of the property `key`.
pub(crate) fn entry<'a>(object: &'a Object, key: &JsString) -> Option<&'a Value> {
    match key.as_str() {
        Some(key) => object.get(key),
        None => object.iter().find(|(held, _)| *held == key).map(|(_, value)| value),
    }
}

pub(crate) fn rule_of<'a>(fields: &'a [(&str, Rule)], key: &JsString) -> Option<&'a Rule> {
    fields.iter().find(|(name, _)| *key == **name).map(|(_, rule)| rule)
}

fn count(items: &[Value], item: &Value) -> usize {
    items.iter().filter(|held| *held == item).count()
}

/// `next` with the items of `stored` that `is_unread` picks put back, each at
/// its place where `next` is long enough.
fn put_back<T: Clone>(stored: &[T], next: Vec<T>, is_unread: impl Fn(&T) -> bool) -> Vec<T> {
    let mut out = Vec::with_capacity(next.len());
    let mut next = next.into_iter();
    for (at, item) in stored.iter().enumerate() {
        if !is_unread(item) {
            continue;
        }
        while out.len() < at {
            let Some(given) = next.next() else { break };
            out.push(given);
        }
        out.push(item.clone());
    }
    out.extend(next);
    out
}

/// `next` without the invalid items that are `stored` ones given back, so that
/// putting those back does not double them.
fn without_given_back(stored: &[Value], next: Vec<Value>, check: fn(&Value) -> bool) -> Vec<Value> {
    let mut held: Vec<&Value> = stored.iter().filter(|item| !check(item)).collect();
    next.into_iter()
        .filter(|item| {
            if check(item) {
                return true;
            }
            match held.iter().position(|held| *held == item) {
                Some(at) => {
                    held.swap_remove(at);
                    false
                }
                None => true,
            }
        })
        .collect()
}

/// A record as `next` rewrites it: what `next` leaves out stays, also inside a
/// nested object both have. A left-out `name` is one the user cleared.
fn keep_record_keys(stored: &Object, next: &Object) -> Object {
    let mut out = next.clone();
    for (key, value) in stored.iter() {
        match entry(next, key) {
            None => {
                if *key != *"name" {
                    out.insert(key.clone(), value.clone());
                }
            }
            Some(Value::Object(given)) => {
                if let Value::Object(value) = value {
                    let mut nested = given.clone();
                    for (inner, value) in value.iter() {
                        if entry(given, inner).is_none() {
                            nested.insert(inner.clone(), value.clone());
                        }
                    }
                    out.insert(key.clone(), Value::Object(nested));
                }
            }
            Some(_) => {}
        }
    }
    out
}

/// The records `next` gives, each with what the stored record of its date has
/// besides. Records that share a date cannot be told apart.
fn rewritten_records(stored: &[Value], next: &[Value], check: fn(&Value) -> bool) -> Vec<Value> {
    let records: Vec<&Object> =
        stored.iter().filter(|item| check(item)).filter_map(Value::as_object).collect();
    let held = |date: &Value| {
        let mut same = records.iter().filter(|record| record.get("date") == Some(date));
        match (same.next(), same.next()) {
            (Some(record), None) => Some(*record),
            _ => None,
        }
    };
    next.iter()
        .map(|item| {
            let record = item.as_object();
            match (record, record.and_then(|r| r.get("date")).and_then(held)) {
                (Some(record), Some(before)) => Value::Object(keep_record_keys(before, record)),
                _ => item.clone(),
            }
        })
        .collect()
}

impl Rule {
    /// Whether `value` follows the rule all through.
    pub(crate) fn accepts(&self, value: &Value) -> bool {
        match self {
            Rule::Field(check) => check(value),
            Rule::Items(check) => matches!(value, Value::Array(items) if items.iter().all(check)),
            _ if *value == Value::Null => true,
            Rule::Section(fields) => value.as_object().is_some_and(|object| {
                object.iter().all(|(key, value)| rule_of(fields, key).is_none_or(|r| r.accepts(value)))
            }),
            Rule::List(check) | Rule::Records(check) => {
                matches!(value, Value::Array(items) if items.iter().all(check))
            }
            Rule::Map(check) => {
                value.as_object().is_some_and(|o| o.iter().all(|(key, value)| check(key, value)))
            }
        }
    }

    /// `value` without what does not follow the rule. `None` when nothing of
    /// the value can be read.
    pub(crate) fn readable(&self, value: &Value) -> Option<Value> {
        match (self, value) {
            (Rule::Field(check), value) => check(value).then(|| value.clone()),
            (Rule::Items(check), Value::Array(items)) => Some(Value::Array(
                items.iter().map(|i| if check(i) { i.clone() } else { Value::from("") }).collect(),
            )),
            (Rule::Items(_), _) => None,
            (_, Value::Null) => Some(Value::Null),
            (Rule::Section(fields), Value::Object(object)) => {
                Some(Value::Object(readable_object(object, fields)))
            }
            (Rule::List(check) | Rule::Records(check), Value::Array(items)) => {
                Some(Value::Array(items.iter().filter(|item| check(item)).cloned().collect()))
            }
            (Rule::Map(check), Value::Object(object)) => {
                let kept = object.iter().filter(|(key, value)| check(key, value));
                Some(Value::Object(kept.map(|(k, v)| (k.clone(), v.clone())).collect()))
            }
            _ => None,
        }
    }

    /// What of a stored value a reader cannot see, `None` for nothing.
    pub(crate) fn unread(&self, stored: &Value) -> Option<Value> {
        if self.readable(stored).is_none() {
            return Some(stored.clone());
        }
        let nothing = match self {
            Rule::Field(_) => return None,
            Rule::Section(_) | Rule::Map(_) => Value::Object(Object::new()),
            Rule::Items(_) | Rule::List(_) | Rule::Records(_) => Value::Array(Vec::new()),
        };
        match self.keep_unread(Some(stored), nothing, None) {
            Value::Object(rest) if !rest.is_empty() => Some(Value::Object(rest)),
            Value::Array(rest) if !rest.is_empty() => Some(Value::Array(rest)),
            _ => None,
        }
    }

    /// The value to store when a writer replaces `stored` by `next`: what the
    /// writer could not read stays. A writer that fills in defaults passes
    /// them as `fallback`, so that a default it shows for an unreadable value
    /// does not replace that value.
    pub(crate) fn keep_unread(&self, stored: Option<&Value>, next: Value, fallback: Option<&Value>) -> Value {
        let Some(stored) = stored else { return next };
        if fallback == Some(&next) && self.readable(stored).is_none() {
            return stored.clone();
        }
        match (self, stored, next) {
            (Rule::Section(fields), Value::Object(stored), Value::Object(next)) => {
                let shown = fallback.and_then(Value::as_object);
                let mut out = Object::new();
                for (key, value) in next.iter() {
                    let value = match rule_of(fields, key) {
                        Some(rule) => {
                            let shown = shown.and_then(|shown| entry(shown, key));
                            rule.keep_unread(entry(stored, key), value.clone(), shown)
                        }
                        None => value.clone(),
                    };
                    out.insert(key.clone(), value);
                }
                // A readable known property that `next` leaves out is cleared.
                for (key, value) in stored.iter().filter(|(key, _)| entry(&next, key).is_none()) {
                    let rest = match rule_of(fields, key) {
                        Some(rule) => rule.unread(value),
                        None => Some(value.clone()),
                    };
                    if let Some(rest) = rest {
                        out.insert(key.clone(), rest);
                    }
                }
                Value::Object(out)
            }
            (Rule::Items(check), Value::Array(stored), Value::Array(next)) => {
                let kept = next.into_iter().enumerate().map(|(at, item)| match stored.get(at) {
                    Some(held) if item == Value::from("") && !check(held) => held.clone(),
                    _ => item,
                });
                Value::Array(kept.collect())
            }
            (Rule::List(check), Value::Array(stored), Value::Array(next)) => {
                let next = without_given_back(stored, next, *check);
                Value::Array(put_back(stored, next, |item| !check(item)))
            }
            (Rule::Records(check), Value::Array(stored), Value::Array(next)) => {
                let next = without_given_back(stored, rewritten_records(stored, &next, *check), *check);
                Value::Array(put_back(stored, next, |item| !check(item)))
            }
            (Rule::Map(check), Value::Object(stored), Value::Object(next)) => {
                let pairs = |o: &Object| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect::<Vec<_>>();
                let is_unread =
                    |(key, value): &(JsString, Value)| !check(key, value) && entry(&next, key).is_none();
                Value::Object(put_back(&pairs(stored), pairs(&next), is_unread).into_iter().collect())
            }
            (_, _, next) => next,
        }
    }

    /// What stays of a value patched with `null`: the entries of a collection
    /// that cannot be read, since a writer sends `null` also when the last
    /// entry it shows is removed.
    pub(crate) fn cleared(&self, stored: Option<&Value>) -> Option<Value> {
        match self {
            Rule::List(_) | Rule::Map(_) => stored.and_then(|stored| self.unread(stored)),
            _ => None,
        }
    }

    /// Whether everything in `after` that does not follow the rule is what
    /// `before` holds at the same place: a change brings in nothing wrong.
    pub(crate) fn accepts_change(&self, before: Option<&Value>, after: &Value) -> bool {
        if self.accepts(after) || before == Some(after) {
            return true;
        }
        match (self, after) {
            (Rule::Section(fields), Value::Object(after)) => {
                let before = before.and_then(Value::as_object);
                after.iter().all(|(key, value)| {
                    let held = before.and_then(|b| entry(b, key));
                    rule_of(fields, key).is_none_or(|rule| rule.accepts_change(held, value))
                })
            }
            (Rule::Items(check), Value::Array(items)) => items.iter().enumerate().all(|(i, item)| {
                let held = match before {
                    Some(Value::Array(before)) => before.get(i),
                    _ => None,
                };
                check(item) || held == Some(item)
            }),
            (Rule::List(check) | Rule::Records(check), Value::Array(items)) => {
                let held = match before {
                    Some(Value::Array(before)) => before.as_slice(),
                    _ => &[],
                };
                items.iter().all(|item| check(item) || count(items, item) <= count(held, item))
            }
            (Rule::Map(check), Value::Object(after)) => {
                let before = before.and_then(Value::as_object);
                after.iter().all(|(key, value)| {
                    check(key, value) || before.and_then(|b| entry(b, key)) == Some(value)
                })
            }
            _ => false,
        }
    }
}

/// `object` with each property that has a rule as that rule reads it.
pub(crate) fn readable_object(object: &Object, fields: &[(&str, Rule)]) -> Object {
    let mut out = Object::new();
    for (key, value) in object.iter() {
        match rule_of(fields, key) {
            Some(rule) => {
                if let Some(value) = rule.readable(value) {
                    out.insert(key.clone(), value);
                }
            }
            None => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    out
}
