// SPDX-License-Identifier: GPL-2.0-or-later
//! The display strings of a key label layout (`"?\n6"`, `"Ç    ~"`) and the
//! maps between keys and characters they give.
//!
//! The line after `\n`, or the whole string without one, is the base label,
//! optionally followed by four spaces and the AltGr label; the line before
//! `\n` is the shift label. A layout only holds the keys that differ from
//! QWERTY.

use indexmap::IndexMap;

use crate::data::static_keycodes::STATIC_KEYCODES;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedLayoutEntry {
    pub base: String,
    pub shift: Option<String>,
    pub altgr: Option<String>,
}

const ALTGR_SEPARATOR: &str = "    ";

fn split_altgr(line: &str) -> (&str, Option<&str>) {
    match line.split_once(ALTGR_SEPARATOR) {
        Some((main, altgr)) => (main, Some(altgr)),
        None => (line, None),
    }
}

/// One display string split into base, shift and AltGr labels.
pub fn parse_layout_entry(raw: &str) -> ParsedLayoutEntry {
    let mut lines = raw.split('\n');
    let first = lines.next().unwrap_or_default();
    let (base_line, shift_line) = match lines.next() {
        Some(second) => (second, Some(first)),
        None => (first, None),
    };
    let (base, altgr) = split_altgr(base_line);
    ParsedLayoutEntry {
        base: base.to_string(),
        shift: shift_line.map(|line| split_altgr(line).0.to_string()),
        altgr: altgr.map(str::to_string),
    }
}

pub fn first_code_point(s: &str) -> Option<char> {
    s.chars().next()
}

/// Key to labels: the characters of QWERTY, with the layout's `map` on top.
pub fn forward_map(map: &IndexMap<String, String>) -> IndexMap<String, ParsedLayoutEntry> {
    let mut forward: IndexMap<String, ParsedLayoutEntry> = STATIC_KEYCODES
        .iter()
        .filter_map(|def| {
            let entry =
                ParsedLayoutEntry { base: def.printable?.to_string(), ..ParsedLayoutEntry::default() };
            Some((def.qmk_id.to_string(), entry))
        })
        .collect();
    for (qmk_id, raw) in map {
        forward.insert(qmk_id.clone(), parse_layout_entry(raw));
    }
    forward
}

/// Lowercased first base character to key; the first key of a character wins.
pub fn reverse_map(map: &IndexMap<String, String>) -> IndexMap<String, String> {
    let mut reverse = IndexMap::new();
    for (qmk_id, entry) in forward_map(map) {
        if let Some(c) = first_code_point(&entry.base) {
            reverse.entry(c.to_string().to_lowercase()).or_insert(qmk_id);
        }
    }
    reverse
}
