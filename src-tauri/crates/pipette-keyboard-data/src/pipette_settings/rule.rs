// SPDX-License-Identifier: GPL-2.0-or-later
//! The shape of a settings file, as a tree of rules. One field, or one entry
//! of a collection, that does not follow its rule is judged by itself: it does
//! not spoil what is around it.

use pipette_js_json::{JsString, Object, Value};

pub(crate) enum Rule {
    /// The value as a whole follows the check.
    Field(fn(&Value) -> bool),
    /// `null`, or an object whose named properties each follow their rule.
    /// Other properties are not judged.
    Section(&'static [(&'static str, Rule)]),
    /// An array whose items each follow the check. An item's place says what
    /// it belongs to.
    Items(fn(&Value) -> bool),
    /// `null`, or an array whose items each follow the check, in no fixed
    /// places.
    List(fn(&Value) -> bool),
    /// `null`, or an object whose entries each follow the check.
    Map(fn(&JsString, &Value) -> bool),
}

fn count(items: &[Value], item: &Value) -> usize {
    items.iter().filter(|held| *held == item).count()
}

fn entry<'a>(object: &'a Object, key: &JsString) -> Option<&'a Value> {
    object.iter().find(|(held, _)| *held == key).map(|(_, value)| value)
}

impl Rule {
    /// Whether `value` follows the rule all through.
    pub(crate) fn accepts(&self, value: &Value) -> bool {
        match self {
            Rule::Field(check) => check(value),
            Rule::Section(fields) => match value {
                Value::Null => true,
                Value::Object(object) => {
                    fields.iter().all(|(key, rule)| object.get(key).is_none_or(|value| rule.accepts(value)))
                }
                _ => false,
            },
            Rule::Items(check) => matches!(value, Value::Array(items) if items.iter().all(check)),
            Rule::List(check) => match value {
                Value::Null => true,
                Value::Array(items) => items.iter().all(check),
                _ => false,
            },
            Rule::Map(check) => match value {
                Value::Null => true,
                Value::Object(object) => object.iter().all(|(key, value)| check(key, value)),
                _ => false,
            },
        }
    }

    /// `value` without what does not follow the rule: a property or an entry
    /// is left out, and one of [`Rule::Items`] reads as `""`, which keeps the
    /// others in place. `None` when nothing of the value can be read.
    pub(crate) fn readable(&self, value: &Value) -> Option<Value> {
        match self {
            Rule::Field(check) => check(value).then(|| value.clone()),
            Rule::Section(fields) => match value {
                Value::Null => Some(Value::Null),
                Value::Object(object) => Some(Value::Object(readable_object(object, fields))),
                _ => None,
            },
            Rule::Items(check) => match value {
                Value::Array(items) => Some(Value::Array(
                    items
                        .iter()
                        .map(|item| if check(item) { item.clone() } else { Value::from("") })
                        .collect(),
                )),
                _ => None,
            },
            Rule::List(check) => match value {
                Value::Null => Some(Value::Null),
                Value::Array(items) => {
                    Some(Value::Array(items.iter().filter(|item| check(item)).cloned().collect()))
                }
                _ => None,
            },
            Rule::Map(check) => match value {
                Value::Null => Some(Value::Null),
                Value::Object(object) => {
                    let kept = object.iter().filter(|(key, value)| check(key, value));
                    Some(Value::Object(kept.map(|(k, v)| (k.clone(), v.clone())).collect()))
                }
                _ => None,
            },
        }
    }

    /// Puts into `after`, a new value made from `before`, the entries of a
    /// collection that cannot be read: they read as absent, so a writer that
    /// leaves them out does not mean to remove them. Each keeps its place
    /// where it can.
    pub(crate) fn keep_unread(&self, before: &Value, after: &mut Value) {
        match (self, before, after) {
            (Rule::Section(fields), Value::Object(before), Value::Object(after)) => {
                let kept = after.iter().map(|(key, value)| {
                    let mut value = value.clone();
                    let rule = fields.iter().find(|(name, _)| *key == **name);
                    if let (Some((_, rule)), Some(held)) = (rule, entry(before, key)) {
                        rule.keep_unread(held, &mut value);
                    }
                    (key.clone(), value)
                });
                *after = kept.collect();
            }
            (Rule::List(check), Value::Array(before), Value::Array(after)) => {
                for (at, item) in before.iter().enumerate() {
                    if !check(item) && count(after, item) < count(&before[..=at], item) {
                        after.insert(at.min(after.len()), item.clone());
                    }
                }
            }
            (Rule::Map(check), Value::Object(before), Value::Object(after)) => {
                let mut entries: Vec<_> = after.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                for (at, (key, value)) in before.iter().enumerate() {
                    if !check(key, value) && entry(after, key).is_none() {
                        entries.insert(at.min(entries.len()), (key.clone(), value.clone()));
                    }
                }
                *after = entries.into_iter().collect();
            }
            _ => {}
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
                fields.iter().all(|(key, rule)| {
                    after
                        .get(key)
                        .is_none_or(|value| rule.accepts_change(before.and_then(|b| b.get(key)), value))
                })
            }
            (Rule::Items(check), Value::Array(items)) => items.iter().enumerate().all(|(i, item)| {
                let held = match before {
                    Some(Value::Array(before)) => before.get(i),
                    _ => None,
                };
                check(item) || held == Some(item)
            }),
            (Rule::List(check), Value::Array(items)) => {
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
        match fields.iter().find(|(name, _)| *key == **name) {
            Some((_, rule)) => {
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
