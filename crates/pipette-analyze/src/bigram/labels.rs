// SPDX-License-Identifier: GPL-2.0-or-later
//! The names of a pair's keys, from the snapshot's own keycode names where it
//! has them.

use std::collections::HashMap;

use pipette_keycodes::KeycodeTable;

use super::parse_ngram_codes;
use crate::snapshot::snapshot_code_label;

/// Recorded keycode names by number (`build_snapshot_qmk_by_code`).
pub type QmkByCode = HashMap<i64, String>;

/// `A → H` for each id, the id itself when it cannot be read. A code the
/// snapshot does not name is named under `vial_protocol`.
pub fn bigram_pair_labels<'a>(
    table: &KeycodeTable,
    ngram_ids: impl IntoIterator<Item = &'a str>,
    qmk_by_code: Option<&QmkByCode>,
    vial_protocol: Option<i32>,
) -> Vec<String> {
    let recorded = table.with_protocol(vial_protocol);
    ngram_ids
        .into_iter()
        .map(|id| {
            let Some(codes) = parse_ngram_codes(id) else { return id.to_owned() };
            codes
                .iter()
                .map(|code| match qmk_by_code.and_then(|m| m.get(code)) {
                    Some(qmk_id) => snapshot_code_label(table, qmk_id),
                    None => recorded.code_to_label(*code),
                })
                .collect::<Vec<_>>()
                .join(" → ")
        })
        .collect()
}
