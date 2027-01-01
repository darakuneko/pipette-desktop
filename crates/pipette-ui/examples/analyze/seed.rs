// SPDX-License-Identifier: GPL-2.0-or-later
//! Three years of typing data for one keyboard, written as the day files the
//! analytics cache is built from, with a keymap snapshot.

use std::fmt::Write as _;
use std::path::Path;

use pipette_typing_analytics::jsonl::paths::device_day_jsonl_path;
use pipette_typing_analytics::keymap_snapshots::snapshot_dir;

pub const UID: &str = "bench-keyboard";
const DAY: i64 = 86_400_000;
const DAYS: i64 = 3 * 365;
/// Minutes of typing a day.
const MINUTES: i64 = 150;

/// A number that looks random and is the same every time.
fn noise(seed: i64, spread: i64) -> i64 {
    let mixed = seed.wrapping_mul(2_654_435_761).rotate_left(17) ^ seed;
    mixed.rem_euclid(spread)
}

fn row(out: &mut String, kind: &str, id: &str, at: i64, payload: &str) {
    let _ = writeln!(out, r#"{{"id":"{id}","kind":"{kind}","updated_at":{at},"payload":{payload}}}"#);
}

fn day_rows(hash: &str, day: i64, scope: &str, now: i64) -> String {
    let mut out = String::new();
    let head = format!(
        r#"{{"id":"{scope}","machineHash":"{hash}","osPlatform":"linux","osRelease":"6.17","osArch":"x64","keyboardUid":"{UID}","keyboardVendorId":1,"keyboardProductId":2,"keyboardProductName":"Bench 48"}}"#
    );
    row(&mut out, "scope", scope, day * DAY, &head);
    for session in 0..3 {
        let start = day * DAY + (1 + session * 4) * 3_600_000 + noise(day + session, 30) * 60_000;
        if start < now {
            let end = (start + MINUTES / 3 * 60_000).min(now);
            let payload =
                format!(r#"{{"id":"{day}-{session}","scopeId":"{scope}","startMs":{start},"endMs":{end}}}"#);
            row(&mut out, "session", &format!("{day}-{session}"), end, &payload);
        }
        for index in 0..MINUTES / 3 {
            let at = start + index * 60_000;
            if at >= now {
                continue;
            }
            let seed = at / 60_000;
            let app = ["Code", "Slack", "Firefox"][noise(seed / 30, 3) as usize];
            // Slowly faster over the years.
            let keys = 120 + (day % 1000) / 10 + noise(seed, 120);
            let stats = format!(
                r#"{{"scopeId":"{scope}","minuteTs":{at},"keystrokes":{keys},"activeMs":{},"intervalAvgMs":180,"intervalMinMs":40,"intervalP25Ms":90,"intervalP50Ms":150,"intervalP75Ms":230,"intervalMaxMs":900,"appName":"{app}"}}"#,
                40_000 + noise(seed + 1, 20_000)
            );
            row(&mut out, "minute-stats", &format!("{scope}|{at}"), at, &stats);
            for cell in 0..6 {
                let n = noise(seed + cell, 48);
                // One of the cells is Backspace.
                let (r, c, code) = if cell == 0 { (0, 11, 42) } else { (n / 12, n % 12, 4 + n % 26) };
                let count = if cell == 0 { 1 + noise(seed, 6) } else { keys / 6 };
                // Held around 100 ms, a few presses longer.
                let held = format!("[0,{},{},{},1,0,0,0]", count / 4, count / 2, count / 4);
                let presses = count / 4 + count / 2 + count / 4 + 1;
                let matrix = format!(
                    r#"{{"scopeId":"{scope}","minuteTs":{at},"row":{r},"col":{c},"layer":0,"keycode":{code},"count":{count},"tapCount":{count},"holdCount":0,"dh":{held},"ds":{},"dq":{},"appName":"{app}"}}"#,
                    presses * 100,
                    presses * 10_400
                );
                row(&mut out, "matrix-minute", &format!("{scope}|{at}|{r}|{c}|{cell}"), at, &matrix);
            }
            let pairs: Vec<String> = (0..10)
                .map(|pair| {
                    let (a, b) = (4 + noise(seed + pair, 26), 4 + noise(seed * 3 + pair, 26));
                    let mut hist = [0; 8];
                    hist[noise(seed + pair, 8) as usize] = 3;
                    let hist = hist.map(|n| n.to_string()).join(",");
                    format!(r#""{a}_{b}":{{"c":3,"h":[{hist}],"oc":{},"on":3}}"#, noise(seed + pair, 2))
                })
                .collect();
            let bigrams = format!(
                r#"{{"scopeId":"{scope}","minuteTs":{at},"bigrams":{{{}}},"appName":"{app}"}}"#,
                pairs.join(",")
            );
            row(&mut out, "bigram-minute", &format!("{scope}|{at}|b"), at, &bigrams);
            let triples: Vec<String> = (0..4)
                .map(|n| {
                    let (a, b) = (4 + noise(seed + n, 8), 4 + noise(seed * 5 + n, 8));
                    format!(r#""{a}_{b}_{a}":{{"c":2,"h":[0,0,1,1,0,0,0,0]}}"#)
                })
                .collect();
            let trigrams = format!(
                r#"{{"scopeId":"{scope}","minuteTs":{at},"trigrams":{{{}}},"appName":"{app}"}}"#,
                triples.join(",")
            );
            row(&mut out, "trigram-minute", &format!("{scope}|{at}|t"), at, &trigrams);
        }
    }
    out
}

/// A keymap of four rows of twelve letters, saved `saved_at`.
fn snapshot(hash: &str, saved_at: i64) -> String {
    let mut letters: Vec<String> =
        (0..48u8).map(|i| format!("\"KC_{}\"", char::from(b'A' + i % 26))).collect();
    // A tap-hold key, for the tapping term advisor.
    letters[1] = "\"LSFT_T(KC_B)\"".to_owned();
    // A layer key, for the activations.
    letters[36] = "\"TG(1)\"".to_owned();
    let rows: Vec<String> = letters.chunks(12).map(|row| format!("[{}]", row.join(","))).collect();
    let keymap = rows.join(",");
    let keys: Vec<String> = (0..48)
        .map(|i| {
            format!(
                r#"{{"x":{},"y":{},"width":1,"height":1,"row":{},"col":{}}}"#,
                i % 12,
                i / 12,
                i / 12,
                i % 12
            )
        })
        .collect();
    format!(
        r#"{{"uid":"{UID}","machineHash":"{hash}","productName":"Bench 48","savedAt":{saved_at},"layers":2,"matrix":{{"rows":4,"cols":12}},"keymap":[[{keymap}],[{keymap}]],"layout":{{"keys":[{}]}}}}"#,
        keys.join(",")
    )
}

/// Writes the files under `user_data` for the device `hash`, up to `now`.
pub fn write(user_data: &Path, hash: &str, now: i64) -> std::io::Result<()> {
    let scope = format!("{hash}|linux|6.17|x64|{UID}|1|2|Bench 48");
    let today = now / DAY;
    for day in today - DAYS + 1..=today {
        let date = pipette_time::iso_8601_millis(day * DAY);
        let path = device_day_jsonl_path(user_data, UID, hash, &date[..10]);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, day_rows(hash, day, &scope, now))?;
    }
    let saved_at = (today - DAYS) * DAY;
    if let Some(dir) = snapshot_dir(user_data, UID, hash) {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(format!("{saved_at}.json")), snapshot(hash, saved_at))?;
    }
    Ok(())
}
