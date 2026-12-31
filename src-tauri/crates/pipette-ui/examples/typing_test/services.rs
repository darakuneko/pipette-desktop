// SPDX-License-Identifier: GPL-2.0-or-later
//! Word lists, texts and results of the example, held in the program.

use std::path::PathBuf;

use pipette_js_json::Value;
use pipette_typing_test::heatmap::{HeatmapCell, HeatmapCells};
use pipette_ui::typing_test::{Answer, TypingServices};

use crate::data::RUN_LOG;

fn json(text: &str) -> Value {
    pipette_js_json::parse(text).unwrap_or(Value::Null)
}

fn ready<T: Send + 'static>(value: T) -> Answer<T> {
    Box::pin(std::future::ready(value))
}

const PACKS: [&str; 4] = [
    r#"{"name":"english","wordCount":200,"status":"bundled"}"#,
    r#"{"name":"japanese_hiragana","wordCount":5,"status":"downloaded"}"#,
    r#"{"name":"french","wordCount":200,"status":"not-downloaded"}"#,
    r#"{"name":"arabic","wordCount":200,"status":"not-downloaded","rightToLeft":true}"#,
];

const WORKS: [&str; 2] = [
    r#"{"name":"127","title":"羅生門","author":"芥川 竜之介","authorKana":"あくたがわ","wordCount":6200}"#,
    r#"{"name":"789","title":"吾輩は猫である","author":"夏目 漱石","authorKana":"なつめ","wordCount":374000}"#,
];

const TEXTS: [&str; 2] = [
    r#"{"id":"a","name":"Practice","wordCount":120,"lineCount":12}"#,
    r#"{"id":"b","name":"ことわざ","wordCount":30,"lineCount":30,"romajiCapable":true}"#,
];

const RESULT: &str = r#"{"date":"2026-03-01T09:30:00.000Z","wpm":82,"accuracy":96,"wordCount":30,
    "correctChars":140,"incorrectChars":6,"durationSeconds":22,"mode":"words","mode2":30,
    "language":"english","keyboardName":"Example","name":"Warm up"}"#;

pub struct Held;

impl TypingServices for Held {
    fn packs(&self, provider: &'static str) -> Answer<Result<Vec<Value>, ()>> {
        let list: &[&str] = if provider == "aozora" { &WORKS } else { &PACKS };
        ready(Ok(list.iter().map(|p| json(p)).collect()))
    }

    fn pack(&self, _: &'static str, _: String) -> Answer<Result<Option<Value>, ()>> {
        ready(Ok(None))
    }

    fn download_pack(&self, _: &'static str, _: String) -> Answer<bool> {
        ready(true)
    }

    fn delete_pack(&self, _: &'static str, _: String) -> Answer<bool> {
        ready(true)
    }

    fn update_available(&self, provider: &'static str) -> Answer<bool> {
        ready(provider == "monkeytype")
    }

    fn update_dataset(&self, _: &'static str) -> Answer<bool> {
        ready(true)
    }

    fn texts(&self) -> Answer<Result<Vec<Value>, ()>> {
        ready(Ok(TEXTS.iter().map(|t| json(t)).collect()))
    }

    fn text(&self, _: String) -> Answer<Result<Option<Value>, ()>> {
        ready(Ok(None))
    }

    fn delete_text(&self, _: String) -> Answer<bool> {
        ready(true)
    }

    fn import_text(&self, _: PathBuf) -> Answer<Value> {
        ready(json(r#"{"success":false,"error":"cancelled"}"#))
    }

    fn confirm_import(&self) -> Answer<Value> {
        ready(json(r#"{"success":true}"#))
    }

    fn import_aozora(&self, _: String) -> Answer<Value> {
        ready(json(r#"{"success":false,"errorCode":"DOWNLOAD_FAILED"}"#))
    }

    fn all_results(&self) -> Answer<Vec<Value>> {
        ready(vec![json(RESULT)])
    }

    fn run_log_ids(&self, _: String) -> Answer<Result<Vec<String>, ()>> {
        ready(Ok(vec!["run-0".to_owned(), "run-1".to_owned()]))
    }

    fn run_log(&self, _: String, _: String) -> Answer<Result<Option<Value>, ()>> {
        ready(Ok(Some(json(RUN_LOG))))
    }

    fn export_csv(&self, path: PathBuf, _: String) -> Answer<bool> {
        println!("EXPORT {}", path.display());
        ready(true)
    }

    fn matrix_heatmap(&self, _: String, _: u32, _: f64) -> Answer<Result<HeatmapCells, ()>> {
        let cell = |total| HeatmapCell { total, tap: 0., hold: 0. };
        let cells = (0..10).map(|col| (format!("1,{col}"), cell(f64::from(col * col + 1))));
        ready(Ok(cells.collect()))
    }
}
