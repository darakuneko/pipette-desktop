// SPDX-License-Identifier: GPL-2.0-or-later
//! Words of the lists: as written, reversed, with substitutions undone, and
//! runs of words that follow each other.

use std::cmp::Ordering;
use std::collections::HashSet;

use super::{Kind, Match, Word};
use crate::data::{Data, Entry, Node};
use crate::text;

/// How many ways of undoing the substitutions are tried.
const MOST_SUBSTITUTED: usize = 100;

/// Calls `found` with each part of the `len` units of `lowered` that a list
/// has, and its place there.
fn lookup(
    data: &Data,
    lowered: &[u16],
    len: usize,
    sequences_only: bool,
    mut found: impl FnMut(usize, usize, &[u16], Entry),
) {
    for i in 0..len {
        for j in i..len.min(i + data.longest) {
            let part = text::slice(lowered, i, j + 1);
            let Some(entries) = data.words.get(part) else { continue };
            for &entry in entries {
                let list = &data.lists[usize::from(entry.list)];
                if j - i < list.longest && (!sequences_only || list.word_sequence) {
                    found(i, j, part, entry);
                }
            }
        }
    }
}

fn word(entry: Entry) -> Word {
    Word { list: entry.list, rank: entry.rank, reversed: false, substitutions: None }
}

pub fn plain(data: &Data, password: &[u16], sequences_only: bool) -> Vec<Match> {
    let mut matches = Vec::new();
    lookup(data, &text::lower(password), password.len(), sequences_only, |i, j, _, entry| {
        matches.push(Match { i, j, kind: Kind::Dictionary(word(entry)) });
    });
    matches
}

/// Words written backwards.
pub fn reversed(data: &Data, password: &[u16], sequences_only: bool) -> Vec<Match> {
    let backwards: Vec<u16> = password.iter().rev().copied().collect();
    let n = password.len();
    let mut matches = Vec::new();
    lookup(data, &text::lower(&backwards), n, sequences_only, |i, j, _, entry| {
        let kind = Kind::Dictionary(Word { reversed: true, ..word(entry) });
        matches.push(Match { i: n - 1 - j, j: n - 1 - i, kind });
    });
    matches
}

/// A password with substitutions undone, and each one that was: the letter,
/// what was written for it and where the letter is.
pub struct Substituted {
    units: Vec<u16>,
    changes: Vec<(usize, u16, Vec<u16>)>,
}

/// The ways of undoing the substitutions in `password`.
struct Undo<'a> {
    root: &'a Node,
    password: &'a [u16],
    /// Only where every possible substitution is undone, or only where some
    /// are left.
    full: bool,
    buffer: Vec<u16>,
    changes: Vec<(usize, u16, Vec<u16>)>,
    found: Vec<Substituted>,
}

impl Undo<'_> {
    /// `last` is the substitute undone before, `run` how often in a row.
    fn walk(&mut self, index: usize, all_so_far: bool, last: &[u16], run: u32) {
        if self.found.len() >= MOST_SUBSTITUTED {
            return;
        }
        if index == self.password.len() {
            if self.full == all_so_far {
                self.found.push(Substituted { units: self.buffer.clone(), changes: self.changes.clone() });
            }
            return;
        }
        // The substitutes that start here, the longest first.
        let mut nodes = Vec::new();
        let mut node = self.root;
        for (at, unit) in self.password.iter().enumerate().skip(index) {
            let Some(next) = node.children.get(unit) else { break };
            node = next;
            nodes.push((at + 1, node));
        }
        let mut substituted = false;
        for &(end, node) in nodes.iter().rev() {
            if node.letters.is_empty() {
                continue;
            }
            let written = &self.password[index..end];
            // Not a fourth of the same in a row.
            if last == written && run >= 3 {
                continue;
            }
            substituted = true;
            for &letter in &node.letters {
                self.changes.push((self.buffer.len(), letter, written.to_vec()));
                self.buffer.push(letter);
                let next_run = if last == written { run + 1 } else { 1 };
                self.walk(end, all_so_far, written, next_run);
                self.buffer.pop();
                self.changes.pop();
                if self.found.len() >= MOST_SUBSTITUTED {
                    return;
                }
            }
        }
        if !self.full || !substituted {
            self.buffer.push(self.password[index]);
            self.walk(index + 1, all_so_far && !substituted, last, run);
            self.buffer.pop();
        }
    }
}

pub fn substituted(data: &Data, password: &[u16]) -> Vec<Substituted> {
    let mut undo = Undo {
        root: &data.substitutions,
        password,
        full: true,
        buffer: Vec::new(),
        changes: Vec::new(),
        found: Vec::new(),
    };
    undo.walk(0, true, &[], 0);
    undo.full = false;
    undo.walk(0, true, &[], 0);
    undo.found
}

/// Words found once substitutions are undone; `substituted` are
/// [`substituted`]'s ways.
pub fn unsubstituted(
    data: &Data,
    password: &[u16],
    substituted: &[Substituted],
    sequences_only: bool,
) -> Vec<Match> {
    let mut matches: Vec<Match> = Vec::new();
    let mut seen = HashSet::new();
    let mut whole = false;
    for way in substituted {
        if whole {
            break;
        }
        let n = way.units.len();
        lookup(data, &text::lower(&way.units), n, sequences_only, |i, j, part, entry| {
            whole = whole || (i == 0 && j + 1 == password.len());
            // Where the part is in the password itself.
            let longer = |changes: &mut dyn Iterator<Item = &(usize, u16, Vec<u16>)>| -> usize {
                changes.map(|(_, _, written)| written.len() - 1).sum()
            };
            let from = i + longer(&mut way.changes.iter().filter(|(at, ..)| *at < i));
            let used = || way.changes.iter().filter(move |(at, ..)| *at >= i && *at <= j);
            let to = from + (j - i) + longer(&mut used());
            let written = text::slice(password, from, to + 1);
            let mut subs: Vec<(u16, Vec<u16>)> = Vec::new();
            let mut shown = Vec::new();
            for (_, letter, substitute) in used() {
                if !subs.iter().any(|(l, s)| l == letter && s == substitute) {
                    subs.push((*letter, substitute.clone()));
                    shown.push((substitute.clone(), *letter));
                }
            }
            let key = (from, to, entry.list, entry.rank, part.to_vec(), shown);
            // Only parts that hold a substitution.
            if written.len() > 1 && text::lower(written) != part && seen.insert(key) {
                let kind = Kind::Dictionary(Word { substitutions: Some(subs), ..word(entry) });
                matches.push(Match { i: from, j: to, kind });
            }
        });
    }
    matches
}

/// Runs of two or more words of the lists of words that follow each other.
pub fn word_sequences(data: &Data, password: &[u16], substituted: &[Substituted]) -> Vec<Match> {
    let mut found = plain(data, password, true);
    found.extend(unsubstituted(data, password, substituted, true));
    found.extend(reversed(data, password, true));
    found.sort_by(|a, b| {
        let (Kind::Dictionary(one), Kind::Dictionary(other)) = (&a.kind, &b.kind) else {
            return Ordering::Equal;
        };
        (a.i, a.j, one.reversed, one.substitutions.is_some(), one.rank).cmp(&(
            b.i,
            b.j,
            other.reversed,
            other.substitutions.is_some(),
            other.rank,
        ))
    });
    // The words that do not overlap, the earlier ones first.
    let mut words: Vec<&Match> = Vec::new();
    for m in &found {
        if words.last().is_none_or(|last| m.i > last.j) {
            words.push(m);
        }
    }

    let mut matches = Vec::new();
    for start in 0..words.len() {
        let mut run = vec![words[start]];
        for &next in &words[start + 1..] {
            let last = run[run.len() - 1];
            if follows(password, last.j + 1, next.i) {
                run.push(next);
            } else {
                matches.extend(sequence(&run));
                run = vec![next];
            }
        }
        matches.extend(sequence(&run));
    }
    matches
}

/// Whether what is between two words joins them: nothing, a separator or one
/// capital.
fn follows(password: &[u16], from: usize, to: usize) -> bool {
    match text::slice(password, from, to) {
        [] => true,
        [unit] => {
            let one = String::from_utf16_lossy(&[*unit]);
            text::is_one_of(*unit, " -_.") || (one == one.to_uppercase() && one != one.to_lowercase())
        }
        _ => false,
    }
}

fn sequence(run: &[&Match]) -> Option<Match> {
    let [first, .., last] = run else { return None };
    let ranks = run.iter().filter_map(|m| match &m.kind {
        Kind::Dictionary(word) => Some(word.rank),
        _ => None,
    });
    let ascending = ranks.clone().zip(ranks.skip(1)).all(|(one, next)| next >= one);
    Some(Match { i: first.i, j: last.j, kind: Kind::WordSequence { words: run.len(), ascending } })
}
