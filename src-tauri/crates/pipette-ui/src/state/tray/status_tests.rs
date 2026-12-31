// SPDX-License-Identifier: GPL-2.0-or-later
//! The tray's texts against the recorded golden.

use serde_json::{Value, json};

use super::*;

fn golden() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/resident/tray.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn status(name: Option<&str>, recording: bool, count: f64, kpm: f64) -> TrayStatus {
    TrayStatus { keyboard_name: name.map(str::to_owned), recording, count, kpm }
}

/// The rows as the golden records them: `{label, click}` for Show and Quit,
/// `{label, enabled: false}` for the info rows, `{type: "separator"}`.
fn as_template(rows: &[MenuRow]) -> Value {
    rows.iter()
        .map(|row| match (row.kind, row.id.as_str()) {
            (RowKind::Separator, _) => json!({"type": "separator"}),
            (RowKind::Normal, SHOW | QUIT) => json!({"label": row.label, "click": true}),
            (RowKind::Normal, _) => json!({"label": row.label, "enabled": row.enabled}),
        })
        .collect()
}

#[test]
fn numbers_format_as_the_golden_records() {
    let golden = golden();
    let table = golden["formatCount"].as_array().unwrap();
    assert!(table.len() > 200);
    for entry in table {
        let value = entry["value"].as_f64().unwrap();
        assert_eq!(format_count(value), entry["text"].as_str().unwrap(), "{value:e}");
    }
}

/// Every status the golden records reads as it did there: the tooltip and the
/// menu of each valid one.
#[test]
fn the_statuses_give_the_golden_tooltips_and_menus() {
    let golden = golden();
    let mut checked = 0;
    for scenario in golden["scenarios"].as_array().unwrap() {
        for step in scenario["steps"].as_array().unwrap() {
            let update = &step["action"]["trayStatusUpdate"];
            let (Some(recording), Some(count), Some(kpm)) =
                (update["recording"].as_bool(), update["count"].as_f64(), update["kpm"].as_f64())
            else {
                continue;
            };
            let next = status(update["keyboardName"].as_str(), recording, count, kpm);
            let calls = step["calls"].as_array().unwrap();
            let find = |call: &str| calls.iter().find(|c| c["call"] == call).map(|c| &c["args"][1]);
            let (Some(tooltip), Some(menu)) = (find("tray.setToolTip"), find("tray.setContextMenu")) else {
                continue;
            };
            assert_eq!(tooltip, &json!(next.tooltip()), "{next:?}");
            assert_eq!(menu, &as_template(&next.menu_rows()), "{next:?}");
            checked += 1;
        }
    }
    assert!(checked > 10, "{checked}");
}

#[test]
fn an_empty_name_shows_no_name_but_keeps_the_rec_rows() {
    let rec = status(Some(""), true, 10.0, 2.0);
    assert_eq!(rec.tooltip(), "Pipette");
    let labels: Vec<_> = rec.menu_rows().into_iter().map(|row| row.label).collect();
    assert_eq!(labels, ["Show", "", "Recording", "Cnt: 10", "KPM: 2", "", "Quit"]);
}

#[test]
fn a_tooltip_is_cut_on_a_character_boundary() {
    assert_eq!(truncate_utf16("Pipette", 127), "Pipette");
    assert_eq!(truncate_utf16("a🎹b", 2), "a");
    assert_eq!(truncate_utf16("a🎹b", 3), "a🎹");
}
