// SPDX-License-Identifier: GPL-2.0-or-later
//! The ratings beside what the app's checker (zxcvbn-ts) answered for the same
//! made-up passwords (tests/fixtures, written by
//! scripts/port-goldens/pipette-password-strength.ts).

#![allow(clippy::unwrap_used)] // a recording that does not read fails the test

use std::time::{Duration, Instant};

use pipette_password_strength::{PasswordStrength, password_strength, rate};
use serde_json::Value;

/// The year the samples were rated in, their scores and their guesses.
fn ratings() -> (i64, Vec<(u8, f64, &'static str)>) {
    let mut lines = include_str!("fixtures/ratings.tsv").split('\n');
    let year = lines.next().unwrap().parse().unwrap();
    let samples = lines
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut fields = line.splitn(3, '\t');
            let score = fields.next().unwrap().parse().unwrap();
            let guesses = fields.next().unwrap().parse().unwrap();
            (score, guesses, fields.next().unwrap())
        })
        .collect();
    (year, samples)
}

#[test]
fn every_sample_is_rated_as_the_checker_rates_it() {
    let (year, samples) = ratings();
    assert!(samples.len() > 3000, "{}", samples.len());
    let differences: Vec<String> = samples
        .iter()
        .filter_map(|&(score, guesses, password)| {
            let rating = rate(password, year);
            let close = (rating.guesses - guesses).abs() <= guesses * 1e-8;
            (rating.strength.score != score || !close).then(|| {
                format!(
                    "{password:?}: {score} of {guesses}, not {} of {}",
                    rating.strength.score, rating.guesses
                )
            })
        })
        .collect();
    assert!(
        differences.is_empty(),
        "{} differ: {:#?}",
        differences.len(),
        &differences[..differences.len().min(20)]
    );
}

#[test]
fn the_feedback_is_the_checkers() {
    let (year, _) = ratings();
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixtures/feedback.json")).unwrap();
    for case in cases {
        let password = case["password"].as_str().unwrap();
        let strength = rate(password, year).strength;
        let recorded: Vec<&str> =
            case["feedback"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect();
        assert_eq!(u64::from(strength.score), case["score"].as_u64().unwrap(), "{password:?}");
        assert_eq!(strength.feedback, recorded, "{password:?}");
    }
}

#[test]
fn an_empty_password_scores_nothing_and_says_nothing() {
    assert_eq!(password_strength(""), PasswordStrength::default());
}

/// Passwords whose substitutions and repeats make the most work. The limit is
/// for an optimized build.
#[test]
fn the_worst_passwords_are_rated_quickly() {
    password_strength("read the lists");
    for worst in [
        "@4$5!1|7+0".repeat(26),
        "4@8({[<369!1|70$5+%2".repeat(13),
        r"/\\/\\|_|^^uu\\/\\/|)|<()><".repeat(10),
        format!("{}b", "a".repeat(255)),
        "ab".repeat(128),
        "aab".repeat(86),
        "1".repeat(256),
    ] {
        let started = Instant::now();
        password_strength(&worst);
        let took = started.elapsed();
        println!("{} units: {took:?}", worst.len());
        let limit = if cfg!(debug_assertions) { 5000 } else { 500 };
        assert!(took < Duration::from_millis(limit), "{worst:?} took {took:?}");
    }
}
