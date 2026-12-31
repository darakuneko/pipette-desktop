// SPDX-License-Identifier: GPL-2.0-or-later
//! The guesses each reading takes, and the sequence of readings covering the
//! password that takes the fewest.

use std::collections::BTreeMap;

use crate::data::Data;
use crate::matching::{Kind, Match, Word};
use crate::text;

/// A guesser tries a sequence of fewer parts first: each part more costs at
/// least this.
const BEFORE_A_LONGER_SEQUENCE: f64 = 10_000.;

/// `nCk` as the checker computes it.
fn choose(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.;
    }
    (1..=k).fold(1., |ways, i| ways * (n - i + 1) as f64 / i as f64)
}

fn factorial(n: usize) -> f64 {
    (2..=n).fold(1., |product, i| product * i as f64)
}

/// The ways to pick which of the characters are the rarer form, `some` being
/// of one form and `other` of the other.
fn mixtures(some: usize, other: usize) -> f64 {
    (1..=some.min(other)).map(|i| choose(some + other, i)).sum()
}

/// What the capitals of a word add.
fn capitals(token: &[u16]) -> f64 {
    let letters: Vec<u16> = token.iter().copied().filter(|unit| text::is_letter(*unit)).collect();
    if letters.is_empty()
        || !letters.iter().any(|unit| text::is_upper(*unit))
        || text::lower(&letters) == letters
    {
        return 1.;
    }
    let upper = |unit: &u16| text::is_upper(*unit);
    let all_but = |part: &[u16]| !part.iter().any(upper);
    // A capital first or last, or capitals throughout, are what people do.
    let first = letters.len() > 1 && upper(&letters[0]) && all_but(&letters[1..]);
    let last =
        letters.len() > 1 && upper(&letters[letters.len() - 1]) && all_but(&letters[..letters.len() - 1]);
    if first || last || !letters.iter().any(|unit| text::is_lower(*unit)) {
        return 2.;
    }
    let uppers = letters.iter().filter(|unit| upper(unit)).count();
    let lowers = letters.iter().filter(|unit| text::is_lower(**unit)).count();
    mixtures(uppers, lowers)
}

fn occurrences(text: &[u16], part: &[u16]) -> usize {
    let mut count = 0;
    let mut at = 0;
    while at + part.len() <= text.len() {
        if &text[at..at + part.len()] == part {
            count += 1;
            at += part.len();
        } else {
            at += 1;
        }
    }
    count
}

/// What the substitutions of a word add.
fn substitutions(token: &[u16], word: &Word) -> f64 {
    let Some(substitutions) = &word.substitutions else { return 1. };
    let token = text::lower(token);
    substitutions.iter().fold(1., |ways, (letter, written)| {
        let substituted = occurrences(&token, written);
        let plain = occurrences(&token, &[*letter]);
        ways * if substituted == 0 || plain == 0 { 2. } else { mixtures(plain, substituted) }
    })
}

fn walk_guesses(data: &Data, graph: usize, length: usize, turns: u32, shifted: u32) -> f64 {
    let Some(graph) = data.graphs.get(graph) else { return 0. };
    let starts = graph.keys.len() as f64;
    let turns = turns as usize;
    let mut guesses = 0.;
    for i in 2..=length {
        for j in 1..=turns.min(i - 1) {
            guesses += choose(i - 1, j - 1) * starts * graph.average_degree.powf(j as f64);
        }
    }
    let shifted = shifted as usize;
    if shifted > 0 {
        let unshifted = length.saturating_sub(shifted);
        guesses *= if unshifted == 0 { 2. } else { mixtures(shifted, unshifted) };
    }
    // `Math.round` of a number that is not negative.
    guesses.round()
}

/// The guesses `m` takes in a password of `password`'s length.
pub fn guesses(data: &Data, password: &[u16], m: &Match, year: i64) -> f64 {
    let length = m.len();
    let token = text::slice(password, m.i, m.j + 1);
    let from_now = |found: i64| (found - year).abs().max(21) as f64;
    let estimate = match &m.kind {
        Kind::Bruteforce => {
            let guesses = 10f64.powf(length as f64).min(f64::MAX);
            guesses.max(if length == 1 { 11. } else { 51. })
        }
        Kind::Dictionary(word) => {
            let reversed = if word.reversed { 2. } else { 1. };
            f64::from(word.rank) * capitals(token) * substitutions(token, word) * reversed
        }
        Kind::RecentYear => from_now(text::number(token)),
        Kind::Date { year: found, separated } => from_now(*found) * 365. * if *separated { 4. } else { 1. },
        Kind::Repeat { base_guesses, count, .. } => base_guesses * *count as f64,
        Kind::Sequence { ascending } => {
            let first = token.first().copied().unwrap_or_default();
            let start = if text::is_one_of(first, "aAzZ019") {
                4.
            } else if text::is_digit(first) {
                10.
            } else {
                26.
            };
            start * if *ascending { 1. } else { 2. } * length as f64
        }
        Kind::Spatial { graph, turns, shifted } => walk_guesses(data, *graph, length, *turns, *shifted),
        Kind::Separator => 10.,
        Kind::WordSequence { words, .. } => factorial(*words) * 2f64.powf(*words as f64 - 2.),
    };
    // A part of the password costs at least this.
    let least = match length {
        _ if length >= password.len() => 1.,
        1 => 10.,
        _ => 50.,
    };
    estimate.max(least)
}

/// The best sequence of a given length covering the password up to a unit.
#[derive(Clone, Copy)]
struct Step {
    /// What it is weighed by.
    total: f64,
    /// The product of its guesses.
    product: f64,
    /// Its last match, in the matches seen.
    last: usize,
}

struct Search {
    seen: Vec<(Match, f64)>,
    /// For each end, the steps by sequence length.
    best: Vec<BTreeMap<usize, Step>>,
}

impl Search {
    /// Takes the sequence of `length` matches ending in `seen[last]` if no
    /// shorter one is as good.
    fn update(&mut self, last: usize, length: usize) {
        let (m, guesses) = &self.seen[last];
        let (i, end) = (m.i, m.j);
        let mut product = *guesses;
        if length > 1 {
            let Some(before) = i.checked_sub(1).and_then(|at| self.best[at].get(&(length - 1))) else {
                return;
            };
            product *= before.product;
        }
        let total = factorial(length) * product + BEFORE_A_LONGER_SEQUENCE.powf(length as f64 - 1.);
        if !self.best[end].range(..=length).any(|(_, step)| step.total <= total) {
            self.best[end].insert(length, Step { total, product, last });
        }
    }
}

/// The fewest guesses for `password` and the matches that take them.
pub fn most_guessable(data: &Data, password: &[u16], matches: Vec<Match>, year: i64) -> (f64, Vec<Match>) {
    let n = password.len();
    if n == 0 {
        return (1., Vec::new());
    }
    let mut ending: Vec<Vec<Match>> = (0..n).map(|_| Vec::new()).collect();
    for m in matches {
        if let Some(list) = ending.get_mut(m.j) {
            list.push(m);
        }
    }
    let mut search = Search { seen: Vec::new(), best: vec![BTreeMap::new(); n] };
    let see = |search: &mut Search, m: Match| {
        let estimate = guesses(data, password, &m, year);
        search.seen.push((m, estimate));
        search.seen.len() - 1
    };
    for (k, mut list) in ending.into_iter().enumerate() {
        list.sort_by_key(|m| m.i);
        for m in list {
            let i = m.i;
            let last = see(&mut search, m);
            if i == 0 {
                search.update(last, 1);
            } else {
                let lengths: Vec<usize> = search.best[i - 1].keys().copied().collect();
                for length in lengths {
                    search.update(last, length + 1);
                }
            }
        }
        // A stretch read as nothing in particular, from each start.
        for i in 0..=k {
            let last = see(&mut search, Match { i, j: k, kind: Kind::Bruteforce });
            if i == 0 {
                search.update(last, 1);
                continue;
            }
            // Two such stretches in a row are worse than one.
            let lengths: Vec<usize> = search.best[i - 1]
                .iter()
                .filter(|(_, step)| !matches!(search.seen[step.last].0.kind, Kind::Bruteforce))
                .map(|(length, _)| *length)
                .collect();
            for length in lengths {
                search.update(last, length + 1);
            }
        }
    }

    let mut chosen: Option<(usize, Step)> = None;
    for (&length, &step) in &search.best[n - 1] {
        if chosen.is_none_or(|(_, best)| step.total < best.total) {
            chosen = Some((length, step));
        }
    }
    let Some((mut length, step)) = chosen else { return (f64::MAX, Vec::new()) };
    let mut order = Vec::new();
    let mut last = Some(step.last);
    while let Some(at) = last {
        order.push(at);
        let i = search.seen[at].0.i;
        length -= 1;
        last = i.checked_sub(1).and_then(|end| search.best[end].get(&length)).map(|step| step.last);
    }
    let mut seen: Vec<Option<Match>> = search.seen.into_iter().map(|(m, _)| Some(m)).collect();
    let sequence = order.iter().rev().filter_map(|&at| seen[at].take()).collect();
    (step.total, sequence)
}

/// The score of a number of guesses, from 0 to 4.
pub fn score(guesses: f64) -> u8 {
    let above = [1e3, 1e6, 1e8, 1e10].into_iter().filter(|limit| guesses >= limit + 5.).count();
    u8::try_from(above).unwrap_or(4)
}
