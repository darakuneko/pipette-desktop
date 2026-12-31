// SPDX-License-Identifier: GPL-2.0-or-later
//! How strong a password is, rated as the app's checker rates it: a port of
//! zxcvbn-ts 4 with its common and English word lists and keyboard graphs
//! (data/NOTICE). The same password gets the same guesses, score and feedback
//! in the same year.
//!
//! The word lists are read at the first rating, which takes a while: rate off
//! the main thread. A password is read as the checker reads it, as UTF-16, so
//! that characters outside the basic plane count twice. It is neither logged
//! nor printed, and no type here that holds a part of it can be printed.

mod data;
mod feedback;
mod matching;
mod scoring;
mod text;

use std::time::{SystemTime, UNIX_EPOCH};

/// Only this much of a password is rated, in UTF-16 units.
pub const RATED_UNITS: usize = 256;

/// `PasswordStrength` of src/shared/types/sync.ts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordStrength {
    /// From 0 to 4.
    pub score: u8,
    /// The warning, then the suggestions, in English.
    pub feedback: Vec<String>,
}

/// A rating and the number of guesses it is of.
#[derive(Clone, Debug, PartialEq)]
pub struct Rating {
    pub strength: PasswordStrength,
    pub guesses: f64,
}

/// The strength of `password`; an empty one scores 0, with no feedback.
pub fn password_strength(password: &str) -> PasswordStrength {
    rate(password, current_year()).strength
}

/// [`password_strength`] with the guesses, as rated in `year`: recent years
/// and dates are judged by their distance from it.
pub fn rate(password: &str, year: i64) -> Rating {
    if password.is_empty() {
        return Rating { strength: PasswordStrength::default(), guesses: 1. };
    }
    let units: Vec<u16> = password.encode_utf16().take(RATED_UNITS).collect();
    let data = data::data();
    let matches = matching::omnimatch(data, &units, year);
    let (guesses, sequence) = scoring::most_guessable(data, &units, matches, year);
    let score = scoring::score(guesses);
    let feedback = feedback::feedback(data, score, &units, &sequence, year);
    Rating { strength: PasswordStrength { score, feedback }, guesses }
}

/// The year of the clock, in UTC.
fn current_year() -> i64 {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    year_of_day(i64::try_from(seconds / 86_400).unwrap_or(0))
}

/// The year of the day `days` after 1970-01-01.
fn year_of_day(days: i64) -> i64 {
    // Counted from 0000-03-01, so that a leap day ends its year.
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // January and February belong to the next year here.
    year_of_era + era * 400 + i64::from(of_year >= 306)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_the_year_of_a_day() {
        // The days of 1970-01-01, 1970-12-31, 1971-01-01, 2024-02-29,
        // 2026-12-31 and 2027-01-01.
        for (days, year) in
            [(0, 1970), (364, 1970), (365, 1971), (19_782, 2024), (20_818, 2026), (20_819, 2027)]
        {
            assert_eq!(year_of_day(days), year, "{days}");
        }
    }
}
