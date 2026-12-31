// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved order of the picker's tabs
//! (src/renderer/components/keycodes/keycode-tab-order.ts). The saved value
//! holds every tab the saving client knew, including hidden ones and those of
//! a newer version; the bar shows the ones offered now.

use std::collections::HashSet;

use super::categories::TABS;

/// The id of the "Keyboard" tab after the categories.
pub const KEYBOARD_TAB: &str = "keyboard";

pub fn default_order() -> Vec<String> {
    TABS.iter().map(|tab| tab.id).chain([KEYBOARD_TAB]).map(str::to_owned).collect()
}

/// The saved order without repeats, followed by every tab it lacks.
pub fn resolve_full_order(saved: Option<&[String]>) -> Vec<String> {
    let mut seen = HashSet::new();
    let saved = saved.unwrap_or_default().iter().cloned();
    saved.chain(default_order()).filter(|id| seen.insert(id.clone())).collect()
}

/// `visible` sorted by the places in `full`; ids `full` lacks keep their
/// order after the others.
pub fn project_visible<S: AsRef<str>>(visible: &[S], full: &[String]) -> Vec<String> {
    let mut ranked: Vec<(usize, &str)> = visible
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let id = id.as_ref();
            (full.iter().position(|have| have == id).unwrap_or(full.len() + i), id)
        })
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, id)| id.to_owned()).collect()
}

/// `full` with `from` moved to the place `to` among the visible tabs. Hidden
/// and unknown ids keep their places.
pub fn move_visible(full: &[String], visible: &[String], from: &str, to: usize) -> Vec<String> {
    let Some(at) = visible.iter().position(|id| id == from) else { return full.to_vec() };
    if at == to || to >= visible.len() || !full.iter().any(|id| id == from) {
        return full.to_vec();
    }
    let mut next = visible.to_vec();
    let moved = next.remove(at);
    next.insert(to, moved);
    let known: HashSet<&String> = full.iter().collect();
    let queue: Vec<String> = next.into_iter().filter(|id| known.contains(id)).collect();
    let placed: HashSet<&String> = queue.iter().collect();
    let mut queued = queue.iter();
    full.iter()
        .map(|id| match placed.contains(id) {
            true => queued.next().unwrap_or(id).clone(),
            false => id.clone(),
        })
        .collect()
}
