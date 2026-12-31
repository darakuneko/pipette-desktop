// SPDX-License-Identifier: GPL-2.0-or-later
//! The readings of parts of a password: every match of every pattern, sorted
//! by where it starts and ends.

mod date;
mod dictionary;
mod patterns;

use crate::data::Data;
use crate::scoring;

/// A part of a password read as one thing; `i` and `j` are its first and last
/// UTF-16 unit.
pub struct Match {
    pub i: usize,
    pub j: usize,
    pub kind: Kind,
}

pub enum Kind {
    Dictionary(Word),
    Spatial {
        graph: usize,
        turns: u32,
        shifted: u32,
    },
    /// `count` repeats of a part that takes `base_guesses`.
    Repeat {
        single: bool,
        base_guesses: f64,
        count: usize,
    },
    Sequence {
        ascending: bool,
    },
    RecentYear,
    Date {
        year: i64,
        separated: bool,
    },
    Separator,
    WordSequence {
        words: usize,
        ascending: bool,
    },
    Bruteforce,
}

/// A part found in a word list.
pub struct Word {
    pub list: u8,
    pub rank: u32,
    pub reversed: bool,
    /// The substitutions undone to find it, as `(letter, written)`.
    pub substitutions: Option<Vec<(u16, Vec<u16>)>>,
}

impl Match {
    /// The units the match covers.
    pub fn len(&self) -> usize {
        self.j - self.i + 1
    }
}

/// Every reading of `password`, in the checker's order of equals.
pub fn omnimatch(data: &Data, password: &[u16], year: i64) -> Vec<Match> {
    let mut matches = date::matches(password, year);
    let substituted = dictionary::substituted(data, password);
    matches.extend(dictionary::plain(data, password, false));
    matches.extend(dictionary::unsubstituted(data, password, &substituted, false));
    matches.extend(dictionary::reversed(data, password, false));
    matches.extend(patterns::recent_years(password));
    matches.extend(patterns::repeats(password, |base| {
        let inner = omnimatch(data, base, year);
        scoring::most_guessable(data, base, inner, year).0
    }));
    matches.extend(patterns::sequences(password));
    matches.extend(patterns::spatial(data, password));
    matches.extend(patterns::separators(password));
    matches.extend(dictionary::word_sequences(data, password, &substituted));
    matches.sort_by_key(|m| (m.i, m.j));
    matches
}
