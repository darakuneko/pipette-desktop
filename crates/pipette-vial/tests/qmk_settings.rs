// SPDX-License-Identifier: GPL-2.0-or-later
// Trimming a QMK setting response to the setting's width.

use pipette_vial::normalize_qmk_setting_data;
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    data: Vec<u8>,
    cases: Vec<Case>,
    short: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    qsid: u16,
    data: Option<Vec<u8>>,
    expected: Vec<u8>,
}

#[test]
fn trims_every_qsid_to_the_recorded_width() {
    let fixture: Fixture = serde_json::from_str(include_str!("fixtures/qmk-normalize.json")).unwrap();
    for case in fixture.cases.iter().chain(&fixture.short) {
        let data = case.data.as_ref().unwrap_or(&fixture.data);
        assert_eq!(normalize_qmk_setting_data(case.qsid, data), case.expected, "qsid {}", case.qsid);
    }
}
