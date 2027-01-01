// SPDX-License-Identifier: GPL-2.0-or-later
//! The romaji spellings are exactly the ones of mozc's own table.
//!
//! `fixtures/mozc-romanji-hiragana.tsv` is a copy of mozc's
//! `src/data/preedit/romanji-hiragana.tsv` (its licence is
//! `fixtures/mozc-LICENSE`). mozc's table decides what is accepted: a spelling
//! that is right on paper but that mozc types as another kana (`ji` for ぢ) is
//! not.
//!
//! A row is `input \t output \t pending`. Rows that output っ and leave a
//! letter pending (`kk`) double a consonant. Symbols and `www` are left out,
//! since the words typed are kana.

use std::collections::{BTreeMap, BTreeSet};

use pipette_js_json::JsString;
use pipette_typing_test::romaji::KANA_TABLE;
use pipette_typing_test::romaji::engine::{RomajiAccept, RomajiMatcher};

const TABLE: &str = include_str!("fixtures/mozc-romanji-hiragana.tsv");

#[derive(Default)]
struct Mozc {
    kana: BTreeMap<String, BTreeSet<&'static str>>,
    /// What types っ by itself (`xtu`).
    small_tsu: BTreeSet<&'static str>,
    /// The input of a doubled consonant and what it leaves pending.
    doubled: BTreeMap<&'static str, &'static str>,
    n: BTreeSet<&'static str>,
}

/// Katakana as hiragana; the table writes ヵ and ヶ so.
fn hiragana(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).expect("hiragana"),
            _ => c,
        })
        .collect()
}

fn mozc() -> Mozc {
    let mut mozc = Mozc::default();
    for line in TABLE.lines().filter(|line| !line.trim().is_empty()) {
        let mut columns = line.split('\t');
        let input = columns.next().expect("an input");
        let output = hiragana(columns.next().expect("an output"));
        let pending = columns.next().filter(|pending| !pending.is_empty());
        match (output.as_str(), pending) {
            ("っ", Some(pending)) => {
                mozc.doubled.insert(input, pending);
            }
            ("っ", None) => {
                mozc.small_tsu.insert(input);
            }
            ("ん", _) => {
                mozc.n.insert(input);
            }
            (kana, None) if kana.chars().all(|c| matches!(c, 'ぁ'..='ゖ' | 'ー')) => {
                mozc.kana.entry(output).or_default().insert(input);
            }
            _ => {}
        }
    }
    mozc
}

/// Whether typing `keys` completes `word`.
fn completes(word: &str, keys: &str) -> bool {
    let mut matcher = RomajiMatcher::new(&JsString::from(word), None);
    keys.chars().all(|c| matcher.accept(&c.to_string()) != RomajiAccept::Reject) && matcher.is_complete()
}

#[test]
fn the_kana_have_the_spellings_of_mozc_and_no_others() {
    let mozc = mozc();
    assert!(mozc.kana.len() > 150, "{}", mozc.kana.len());
    let ours: BTreeMap<String, BTreeSet<&str>> = KANA_TABLE
        .iter()
        .map(|(kana, spellings)| ((*kana).to_owned(), spellings.iter().copied().collect()))
        .collect();
    assert_eq!(ours, mozc.kana);
}

#[test]
fn every_input_of_mozc_types_its_kana() {
    let mozc = mozc();
    let kana =
        mozc.kana.iter().flat_map(|(kana, inputs)| inputs.iter().map(move |input| (kana.as_str(), *input)));
    let small_tsu = mozc.small_tsu.iter().map(|input| ("っ", *input));
    let n = mozc.n.iter().map(|input| ("ん", *input));
    let refused: Vec<_> =
        kana.chain(small_tsu).chain(n).filter(|(kana, input)| !completes(kana, input)).collect();
    assert_eq!(refused, []);
}

/// っ and ん are spelled by rules of the matcher and not by the table, so
/// every short run of letters is tried.
#[test]
fn small_tsu_and_n_have_no_spelling_mozc_does_not_know() {
    let mozc = mozc();
    let letters: Vec<char> = ('a'..='z').chain(['\'']).collect();
    let mut typed = vec![String::new()];
    for length in 1..=4 {
        typed = typed
            .iter()
            .flat_map(|start| letters.iter().map(move |letter| format!("{start}{letter}")))
            // The letters a spelling of the two starts with in mozc.
            .filter(|keys| length > 1 || ["x", "l", "n", "t"].contains(&keys.as_str()))
            .collect();
        for keys in &typed {
            assert_eq!(completes("っ", keys), mozc.small_tsu.contains(keys.as_str()), "っ typed as {keys}");
            assert_eq!(completes("ん", keys), mozc.n.contains(keys.as_str()), "ん typed as {keys}");
        }
    }
}

#[test]
fn every_doubled_consonant_of_mozc_types_a_small_tsu() {
    let mozc = mozc();
    assert!(mozc.doubled.len() > 15, "{}", mozc.doubled.len());
    for (input, pending) in &mozc.doubled {
        let (spelling, kana) = mozc
            .kana
            .iter()
            .flat_map(|(kana, inputs)| inputs.iter().map(move |input| (*input, kana)))
            .filter(|(spelling, _)| spelling.starts_with(pending))
            .min_by_key(|(spelling, _)| (spelling.len(), *spelling))
            .unwrap_or_else(|| panic!("no kana starts with {pending}"));
        let doubling = input.strip_suffix(pending).expect("the input ends with what it leaves");
        let (word, keys) = (format!("っ{kana}"), format!("{doubling}{spelling}"));
        assert!(completes(&word, &keys), "{word} typed as {keys}");
    }
}
