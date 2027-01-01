// SPDX-License-Identifier: GPL-2.0-or-later
//! The `{{name}}` placeholders of a message (i18next's `Interpolator`, with
//! `escapeValue: false` and `skipOnVariables`), and what one call may expand.

use std::borrow::Cow;

use crate::args::{Arg, Args};
use crate::js;

/// How deep references may nest.
pub(crate) const MAX_NEST_DEPTH: u32 = 32;
/// How many references one call resolves.
pub(crate) const MAX_REFERENCES: u32 = 1000;
/// How many placeholders one call replaces.
const MAX_REPLACEMENTS: u32 = 1000;
/// How many bytes one call brings into messages: each message a reference
/// reads and each value a placeholder writes, at every depth together.
pub(crate) const MAX_EXPANSION_BYTES: usize = 256 * 1024;

/// What one call of `t` has expanded so far. A language pack can write
/// references that never end and messages that multiply, so everything is
/// counted against these limits before it is copied. What does not fit is
/// left as it is written, which also bounds the text there is to search.
pub(crate) struct Expansion {
    pub depth: u32,
    pub references: u32,
    replacements: u32,
    bytes: usize,
}

impl Expansion {
    pub(crate) fn new() -> Self {
        Self { depth: 0, references: 0, replacements: 0, bytes: MAX_EXPANSION_BYTES }
    }

    /// Whether `len` more bytes fit; they count as brought in if they do.
    pub(crate) fn take(&mut self, len: usize) -> bool {
        let Some(left) = self.bytes.checked_sub(len) else { return false };
        self.bytes = left;
        true
    }
}

/// The first `{{...}}` at or after `from`, as `(start, end)` of the match;
/// the name between them is at least one character, without a line break.
fn find(text: &str, from: usize, prefix: &str) -> Option<(usize, usize)> {
    let mut from = from;
    'open: while let Some(found) = text.get(from..).and_then(|rest| rest.find(prefix)) {
        let start = from + found;
        let body = start + prefix.len();
        for (offset, c) in text[body..].char_indices() {
            if js::is_line_terminator(c) {
                // No `{{` before this line break can close either.
                from = body + offset;
                continue 'open;
            }
            let close = body + offset + c.len_utf8();
            if text[close..].starts_with("}}") {
                return Some((start, close + 2));
            }
        }
        break;
    }
    None
}

/// The text of the placeholder `name`. A format after a comma (`{{n,
/// number}}`) leaves the value as it is: the app's language ids are not
/// locales, so every built-in formatter of i18next refuses them.
///
/// `None` leaves the placeholder as it is; a name that is given without a
/// value writes nothing.
fn value<'a>(name: &str, args: &'a Args) -> Option<Cow<'a, str>> {
    let unformatted = name.split_once(',').map_or(name, |(name, _)| js::trim(name));
    args.get(unformatted).and_then(Arg::text).or_else(|| args.get(name).map(|_| Cow::Borrowed("")))
}

/// Replaces the placeholders of `message`.
///
/// Each replacement takes the first occurrence of the placeholder's text,
/// which may be one that an earlier value brought in.
pub(crate) fn interpolate(message: &str, args: &Args, expansion: &mut Expansion) -> String {
    let mut out = message.to_owned();
    if !out.contains("{{") {
        return out;
    }
    // `{{- name}}` first: it is the form that asks for no escaping.
    for prefix in ["{{-", "{{"] {
        let mut from = 0;
        while expansion.replacements < MAX_REPLACEMENTS {
            let Some((start, end)) = find(&out, from, prefix) else { break };
            from = end;
            let Some(value) = value(js::trim(&out[start + prefix.len()..end - 2]), args) else { continue };
            if !expansion.take(value.len()) {
                continue;
            }
            expansion.replacements += 1;
            let at = out[..end].find(&out[start..end]).unwrap_or(start);
            out.replace_range(at..at + (end - start), &value);
            from = start + value.len();
            while from < out.len() && !out.is_char_boundary(from) {
                from += 1;
            }
        }
    }
    out
}
