// SPDX-License-Identifier: GPL-2.0-or-later
//! Recent years, repeats, sequences of characters, walks over the keys and
//! separators.

use super::{Kind, Match};
use crate::data::{Data, Graph};
use crate::text;

/// `/19\d\d|200\d|201\d|202\d/g`.
pub fn recent_years(password: &[u16]) -> Vec<Match> {
    let mut matches = Vec::new();
    let mut at = 0;
    while at + 4 <= password.len() {
        let part = &password[at..at + 4];
        let digits = part.iter().all(|unit| text::is_digit(*unit));
        let year = digits && (1900..2030).contains(&text::number(part));
        if year {
            matches.push(Match { i: at, j: at + 3, kind: Kind::RecentYear });
            at += 4;
        } else {
            at += 1;
        }
    }
    matches
}

/// How often the `len` units at `at` repeat in a row, counting the first.
fn repeats_at(password: &[u16], at: usize, len: usize) -> usize {
    let part = &password[at..at + len];
    password[at..].chunks_exact(len).take_while(|chunk| *chunk == part).count()
}

/// The length and count of a repeat starting at `at`, of the lengths in the
/// order `lengths` gives them (`/(.+)\1+/`, or `/(.+?)\1+/`).
fn repeat_at(password: &[u16], at: usize, lengths: impl Iterator<Item = usize>) -> Option<(usize, usize)> {
    let line = password[at..].iter().position(|unit| text::is_line_end(*unit)).unwrap_or(password.len() - at);
    lengths
        .filter(|len| *len <= line)
        .map(|len| (len, repeats_at(password, at, len)))
        .find(|(_, count)| *count >= 2)
}

/// Parts written twice or more in a row; `guesses` rates the repeated part.
pub fn repeats(password: &[u16], mut guesses: impl FnMut(&[u16]) -> f64) -> Vec<Match> {
    let mut matches = Vec::new();
    let mut at = 0;
    while at < password.len() {
        let half = (password.len() - at) / 2;
        let Some((lazy_len, lazy_count)) = repeat_at(password, at, 1..=half) else {
            at += 1;
            continue;
        };
        let (greedy_len, greedy_count) =
            repeat_at(password, at, (1..=half).rev()).unwrap_or((lazy_len, lazy_count));
        let (base, total) = if greedy_len * greedy_count > lazy_len * lazy_count {
            // The longer one's part may itself be a repeat.
            let total = greedy_len * greedy_count;
            let whole = &password[at..at + total];
            let shortest = (1..=total / 2)
                .find(|len| total % len == 0 && whole.chunks(*len).all(|chunk| chunk == &whole[..*len]))
                .unwrap_or(greedy_len);
            (shortest, total)
        } else {
            (lazy_len, lazy_len * lazy_count)
        };
        let base_guesses = guesses(&password[at..at + base]);
        let kind = Kind::Repeat { single: base == 1, base_guesses, count: total / base };
        matches.push(Match { i: at, j: at + total - 1, kind });
        at += total;
    }
    matches
}

/// Runs of characters whose codes step evenly.
pub fn sequences(password: &[u16]) -> Vec<Match> {
    let mut matches = Vec::new();
    if password.len() < 2 {
        return matches;
    }
    let step = |k: usize| i32::from(password[k]) - i32::from(password[k - 1]);
    let mut take = |i: usize, j: usize, delta: i32| {
        if (j - i > 1 || delta.abs() == 1) && (1..=5).contains(&delta.abs()) {
            matches.push(Match { i, j, kind: Kind::Sequence { ascending: delta > 0 } });
        }
    };
    let mut start = 0;
    let mut delta = step(1);
    for k in 2..password.len() {
        if step(k) != delta {
            take(start, k - 1, delta);
            start = k - 1;
            delta = step(k);
        }
    }
    take(start, password.len() - 1, delta);
    matches
}

/// Walks over a keyboard's neighbouring keys, of three or more.
fn walks(password: &[u16], index: usize, graph: &Graph, matches: &mut Vec<Match>) {
    let keypad = graph.name.contains("keypad");
    let mut i = 0;
    while i + 1 < password.len() {
        let mut j = i + 1;
        let mut last = None;
        let mut turns = 0;
        let mut shifted = u32::from(
            !keypad && text::is_one_of(password[i], "~!@#$%^&*()_+QWERTYUIOP{}|ASDFGHJKL:\"ZXCVBNM<>?"),
        );
        while let Some(current) = password.get(j) {
            let around = graph.keys.get(&password[j - 1]);
            let next = around.into_iter().flatten().enumerate().find_map(|(direction, key)| {
                let place = key.as_ref()?.iter().position(|unit| unit == current)?;
                Some((direction, place))
            });
            let Some((direction, place)) = next else { break };
            // The second character of a key is the shifted one.
            if place == 1 {
                shifted += 1;
            }
            if last != Some(direction) {
                turns += 1;
                last = Some(direction);
            }
            j += 1;
        }
        if j - i > 2 {
            matches.push(Match { i, j: j - 1, kind: Kind::Spatial { graph: index, turns, shifted } });
        }
        i = j;
    }
}

pub fn spatial(data: &Data, password: &[u16]) -> Vec<Match> {
    let mut matches = Vec::new();
    for (index, graph) in data.graphs.iter().enumerate() {
        walks(password, index, graph, &mut matches);
    }
    matches.sort_by_key(|m| (m.i, m.j));
    matches
}

/// The separator used most, twice or more.
pub fn separators(password: &[u16]) -> Vec<Match> {
    // In the order of their first use, which decides between equals. A
    // backslash is none of them, as the checker's expression reads it.
    let mut used: Vec<(u16, usize)> = Vec::new();
    for &unit in password.iter().filter(|unit| text::is_one_of(**unit, " ,;:|/_.-")) {
        match used.iter_mut().find(|(have, _)| *have == unit) {
            Some((_, count)) => *count += 1,
            None => used.push((unit, 1)),
        }
    }
    used.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let Some(&(separator, count)) = used.first() else { return Vec::new() };
    let mut matches = Vec::new();
    // The checker builds a regular expression with the separator as written:
    // `|` then matches nothing, and `.` any character.
    if count < 2 || separator == u16::from(b'|') {
        return matches;
    }
    let any = separator == u16::from(b'.');
    let is_separator = |unit: u16| if any { !text::is_line_end(unit) } else { unit == separator };
    let mut at = 0;
    while at + 1 < password.len() {
        let before = password[at];
        let found = before != separator
            && before != 0x0a
            && is_separator(password[at + 1])
            && !password.get(at + 2).is_some_and(|after| is_separator(*after));
        if found {
            matches.push(Match { i: at + 1, j: at + 1, kind: Kind::Separator });
            at += 2;
        } else {
            at += 1;
        }
    }
    matches
}
