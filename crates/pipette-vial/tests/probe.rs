// SPDX-License-Identifier: GPL-2.0-or-later
// The probe sequence against the reports and results of probe-sequence.ts
// (scripts/port-goldens/pipette-vial.ts).

mod common;

use common::{Exchange, Replay};
use pipette_vial::{Definition, ProbeGeometry, run_probe_sequence};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Case {
    name: String,
    geometry: Option<RecordedGeometry>,
    result: Option<Value>,
    error: Option<String>,
    exchanges: Vec<Exchange>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordedGeometry {
    rows: u32,
    cols: u32,
    encoder_indices: Vec<u8>,
}

#[test]
fn probes_each_recorded_keyboard_like_the_typescript_sequence() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/probe.json")).unwrap();
    for case in cases {
        let replay = Replay::new(case.exchanges);
        let geometry = |_: &Definition| {
            let g = case.geometry.as_ref().expect("recorded geometry");
            Ok(ProbeGeometry { rows: g.rows, cols: g.cols, encoder_indices: g.encoder_indices.clone() })
        };
        match run_probe_sequence(&replay, &geometry) {
            Ok(r) => {
                // encoderLayout is an object: compare in key order.
                let encoders: Vec<[u32; 4]> = r
                    .encoders
                    .iter()
                    .flat_map(|(&(layer, index), pair)| {
                        [0, 1].map(|d| [layer.into(), index.into(), d, pair[d as usize].into()])
                    })
                    .collect();
                let actual = json!({
                    "uid": r.uid,
                    "name": r.name,
                    "vialProtocol": r.vial_protocol,
                    "layers": r.layers,
                    "rows": r.rows,
                    "cols": r.cols,
                    "keymap": r.keymap,
                    "encoders": encoders,
                    "encoderCount": r.encoder_count,
                    "layoutOptions": r.layout_options,
                });
                let mut expected = case.result.unwrap_or_else(|| panic!("{}: expected an error", case.name));
                if let Some(list) = expected["encoders"].as_array_mut() {
                    list.sort_by_key(|e| (e[0].as_u64(), e[1].as_u64(), e[2].as_u64()));
                }
                assert_eq!(actual, expected, "{}", case.name);
            }
            Err(error) => assert_eq!(Some(error.to_string()), case.error, "{}", case.name),
        }
        replay.assert_used_up(&case.name);
    }
}
