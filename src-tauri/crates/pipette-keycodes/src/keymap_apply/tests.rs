// SPDX-License-Identifier: GPL-2.0-or-later
//! Rewriting with tables that [`build_keymap_rewrite_table`] does not make:
//! composites it does not understand stay as they are.

#![allow(clippy::unwrap_used)]

use indexmap::IndexMap;

use super::{KeymapRewriteTable, rewrite_numeric_keycode};

#[path = "../../tests/common/mod.rs"]
mod common;

use common::{array, assert_blocks, int, parse, text};

#[test]
fn hand_made_tables() {
    let recorded = parse(include_str!("../../tests/fixtures/keymap.json"));
    for context in array(&recorded["keymap"]) {
        let keycodes = common::table(&context["protocol"], &context["keyboard"]);
        for case in array(&context["hand"]) {
            let pairs: IndexMap<String, String> = array(&case["table"])
                .iter()
                .map(|pair| (text(&pair[0]).to_string(), text(&pair[1]).to_string()))
                .collect();
            let table = KeymapRewriteTable(pairs);
            let rewrite = |code| rewrite_numeric_keycode(&keycodes, code, &table);
            let at = format!("{}: {table:?}", text(&context["context"]));
            for row in array(&case["rewrite"]["samples"]) {
                let code = int(&row[0]);
                assert_eq!(rewrite(code), int(&row[1]), "{at}: code {code:#x}");
            }
            assert_blocks(&case["rewrite"]["blocks"], &at, |code| rewrite(code).to_string());
        }
    }
}
