// SPDX-License-Identifier: GPL-2.0-or-later
//! Days written as numbers, with or without separators.

use super::{Kind, Match};
use crate::text;

const FIRST_YEAR: i64 = 1000;
const LAST_YEAR: i64 = 2050;

/// Where a date of 4 to 8 digits without separators can be cut.
fn splits(length: usize) -> &'static [(usize, usize)] {
    match length {
        4 => &[(1, 2), (2, 3)],
        5 => &[(1, 3), (2, 3), (2, 4)],
        6 => &[(1, 2), (2, 4), (4, 5)],
        7 => &[(1, 3), (2, 3), (4, 5), (4, 6)],
        8 => &[(2, 4), (4, 6)],
        _ => &[],
    }
}

fn day_month(pair: [i64; 2]) -> bool {
    [pair, [pair[1], pair[0]]].iter().any(|[day, month]| (1..=31).contains(day) && (1..=12).contains(month))
}

/// The year of three numbers read as a date, if they can be one.
fn year_of(numbers: [i64; 3]) -> Option<i64> {
    let [first, middle, last] = numbers;
    if middle > 31 || middle <= 0 {
        return None;
    }
    let out_of_range = |n: &i64| (*n > 99 && *n < FIRST_YEAR) || *n > LAST_YEAR;
    if numbers.iter().any(out_of_range)
        || numbers.iter().filter(|n| **n > 31).count() >= 2
        || numbers.iter().all(|n| *n > 12)
        || numbers.iter().filter(|n| **n <= 0).count() >= 2
    {
        return None;
    }
    let years = [(last, [first, middle]), (first, [middle, last])];
    // A year of four digits decides alone.
    if let Some((year, rest)) = years.iter().find(|(year, _)| (FIRST_YEAR..=LAST_YEAR).contains(year)) {
        return day_month(*rest).then_some(*year);
    }
    years.iter().find(|(_, rest)| day_month(*rest)).map(|(year, _)| match *year {
        100.. => *year,
        51..=99 => year + 1900,
        _ => year + 2000,
    })
}

fn without_separator(password: &[u16], year: i64, matches: &mut Vec<Match>) {
    let n = password.len();
    for i in 0..=n.abs_diff(4) {
        for j in i + 3..=i + 7 {
            if j >= n {
                break;
            }
            let token = &password[i..=j];
            if !token.iter().all(|unit| text::is_digit(*unit)) {
                continue;
            }
            let candidates = splits(token.len()).iter().filter_map(|&(k, l)| {
                year_of([text::number(&token[..k]), text::number(&token[k..l]), text::number(&token[l..])])
            });
            // The year nearest to now takes the fewest guesses; the first of
            // equals.
            if let Some(found) = candidates.min_by_key(|found| (found - year).abs()) {
                matches.push(Match { i, j, kind: Kind::Date { year: found, separated: false } });
            }
        }
    }
}

/// `/^(\d{1,4})([\s/\\_.-])(\d{1,2})\2(\d{1,4})$/`.
fn separated(token: &[u16]) -> Option<[i64; 3]> {
    let digits = |from: &[u16]| from.iter().take_while(|unit| text::is_digit(**unit)).count();
    let first = digits(token);
    let separator = *token.get(first)?;
    if !(1..=4).contains(&first) || !(text::is_space(separator) || text::is_one_of(separator, "/\\_.-")) {
        return None;
    }
    let rest = &token[first + 1..];
    let middle = digits(rest);
    if !(1..=2).contains(&middle) || rest.get(middle) != Some(&separator) {
        return None;
    }
    let last = &rest[middle + 1..];
    if !(1..=4).contains(&last.len()) || digits(last) != last.len() {
        return None;
    }
    Some([text::number(&token[..first]), text::number(&rest[..middle]), text::number(last)])
}

fn with_separator(password: &[u16], matches: &mut Vec<Match>) {
    let n = password.len();
    for i in 0..=n.abs_diff(6) {
        for j in i + 5..=i + 9 {
            if j >= n {
                break;
            }
            if let Some(year) = separated(&password[i..=j]).and_then(year_of) {
                matches.push(Match { i, j, kind: Kind::Date { year, separated: true } });
            }
        }
    }
}

/// The dates of `password`, without those inside a longer one.
pub fn matches(password: &[u16], year: i64) -> Vec<Match> {
    let mut found = Vec::new();
    without_separator(password, year, &mut found);
    with_separator(password, &mut found);
    let inside: Vec<bool> = found
        .iter()
        .enumerate()
        .map(|(at, m)| found.iter().enumerate().any(|(other, o)| other != at && o.i <= m.i && o.j >= m.j))
        .collect();
    let mut inside = inside.into_iter();
    found.retain(|_| !inside.next().unwrap_or(false));
    found.sort_by_key(|m| (m.i, m.j));
    found
}
