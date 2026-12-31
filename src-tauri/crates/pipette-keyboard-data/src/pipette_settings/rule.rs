// SPDX-License-Identifier: GPL-2.0-or-later
//! The shape of a settings file, as a tree of rules. One field that does not
//! follow its rule is judged by itself: it does not spoil the fields around
//! it.

use pipette_js_json::{Object, Value};

pub(crate) enum Rule {
    /// The value as a whole follows the check.
    Field(fn(&Value) -> bool),
    /// `null`, or an object whose named properties each follow their rule.
    /// Other properties are not judged.
    Section(&'static [(&'static str, Rule)]),
    /// An array whose items each follow the check.
    Items(fn(&Value) -> bool),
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
        }
    }

    /// `value` without what does not follow the rule: a property is left out,
    /// an item of an array reads as `""`, which keeps the others in place.
    /// `None` when nothing of the value can be read.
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
