// SPDX-License-Identifier: GPL-2.0-or-later
//! The key popover's search (src/renderer/components/keycodes/PopoverTabKey.tsx):
//! every keycode that can be picked there, the words it is found by and the
//! order of the results.

use std::sync::Arc;

use pipette_i18n::Catalog;
use pipette_keycodes::{Keycode, KeycodeTable};

use super::categories::TABS;
use super::labels::{KeyLabels, tooltip_text};

/// The most results listed.
pub const MAX_RESULTS: usize = 50;

#[derive(Clone, Debug)]
pub struct SearchEntry {
    pub keycode: Arc<Keycode>,
    /// The legend on one line, the Key Label pack's where it has one.
    pub label: String,
    pub remapped: bool,
    pub detail: String,
    /// The words the entry is found by, lowercase.
    words: Vec<String>,
    text: String,
}

/// What the search offers.
#[derive(Clone, Copy, Debug)]
pub struct SearchScope<'a> {
    pub table: &'a KeycodeTable,
    pub catalog: &'a Catalog,
    pub labels: Option<&'a KeyLabels>,
    /// The modifiers of an `LM` key.
    pub lm_mode: bool,
    /// Only basic keycodes.
    pub basic_only: bool,
}

/// A name without its prefix up to the first underscore; a parenthesised
/// argument is not looked into.
pub(super) fn strip_prefix(id: &str) -> &str {
    let name = id.find('(').map_or(id, |at| &id[..at]);
    name.find('_').map_or(id, |at| &id[at + 1..])
}

/// A label of several lines on one.
pub(super) fn flatten(label: &str) -> String {
    let lines: Vec<&str> = label.split('\n').map(str::trim).filter(|line| !line.is_empty()).collect();
    lines.join(" ")
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.is_empty())
}

fn entry(scope: &SearchScope, keycode: &Arc<Keycode>) -> SearchEntry {
    let tooltip = tooltip_text(scope.catalog, keycode);
    let english = keycode.tooltip.as_deref();
    let translated = tooltip.as_deref().filter(|text| Some(*text) != english);
    let display = if scope.lm_mode {
        None
    } else {
        scope.labels.and_then(|labels| labels.display(scope.table, &keycode.qmk_id))
    };
    let mut parts: Vec<&str> = Vec::new();
    parts.push(strip_prefix(&keycode.qmk_id));
    parts.push(&keycode.label);
    if !scope.lm_mode {
        parts.extend(keycode.alias.iter().map(|alias| strip_prefix(alias)));
    }
    parts.extend(english);
    parts.extend(translated);
    parts.retain(|part| !part.is_empty());
    let mut words: Vec<String> = parts.into_iter().map(str::to_lowercase).collect();

    let mut detail: Vec<String> = vec![keycode.qmk_id.to_string()];
    detail.extend(non_empty(tooltip.as_deref()).map(str::to_owned));
    if !scope.lm_mode {
        detail.extend(keycode.alias.iter().skip(1).filter(|a| !a.is_empty()).map(ToString::to_string));
    }
    // The key's own legend stays findable and recognisable under a remap.
    if let Some(display) = &display {
        detail.push(flatten(&keycode.label));
        let lines = display.split('\n').map(str::trim).filter(|line| !line.is_empty());
        words.extend(lines.map(str::to_lowercase));
    }
    detail.retain(|part| !part.is_empty());

    SearchEntry {
        keycode: Arc::clone(keycode),
        label: flatten(display.as_deref().unwrap_or(&keycode.label)),
        remapped: display.is_some(),
        detail: detail.join(" \u{b7} "),
        text: words.join(" "),
        words,
    }
}

/// Every keycode the search looks through, tab by tab.
pub fn search_index(scope: &SearchScope) -> Vec<SearchEntry> {
    if scope.lm_mode {
        return scope.table.available_lm_mods().iter().map(|kc| entry(scope, kc)).collect();
    }
    TABS.iter()
        .flat_map(|tab| tab.keycodes(scope.table))
        .filter(|kc| !kc.hidden && !(scope.basic_only && !scope.table.is_basic(&kc.qmk_id)))
        .map(|kc| entry(scope, kc))
        .collect()
}

/// The entries holding `query`, those with a word equal to it first, at most
/// [`MAX_RESULTS`]. Indices into `index`.
pub fn search(index: &[SearchEntry], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let (mut exact, mut partial) = (Vec::new(), Vec::new());
    for (i, entry) in index.iter().enumerate() {
        if !entry.text.contains(&query) {
            continue;
        }
        if entry.words.contains(&query) { exact.push(i) } else { partial.push(i) }
    }
    exact.extend(partial);
    exact.truncate(MAX_RESULTS);
    exact
}
