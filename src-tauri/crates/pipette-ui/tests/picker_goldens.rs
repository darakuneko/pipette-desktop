// SPDX-License-Identifier: GPL-2.0-or-later
//! The pickers' logic against what the renderer's components show and report
//! for several keyboards on both protocols (tests/fixtures/picker-*.json,
//! recorded by scripts/port-goldens/pipette-ui-picker.ts).

mod common;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use common::recorded_catalog;
use pipette_i18n::{Args, Catalog};
use pipette_keycodes::{CustomKeycode, KeyboardContext, Keycode, KeycodeTable};
use pipette_ui::picker::categories::ViewType;
use pipette_ui::picker::content::{ContentOptions, Face, Tile, tab_content, visible_tabs};
use pipette_ui::picker::entries::{
    AltRepeatKeyEntry, ComboEntry, Entries, EntryKind, KeyOverrideEntry, MacroAction, TapDanceEntry,
    entry_tile, hover_content, macro_fit_lines,
};
use pipette_ui::picker::labels::KeyLabels;
use pipette_ui::picker::masked::{MaskPart, MaskedSelection};
use pipette_ui::picker::placement::{Area, Layout, Measurement, Step, place_beside, rows_per_column, step};
use pipette_ui::picker::popover_model::{PopoverModel, PopoverSettings};
use pipette_ui::picker::popover_rules::{CodeField, Effect, MOD_NAMES, Mode, RIGHT_BIT, initial_query};
use pipette_ui::picker::search::{SearchScope, search, search_index};
use pipette_ui::picker::tab_order::{move_visible, project_visible, resolve_full_order};
use serde_json::{Value, json};

const KEYBOARDS: [&str; 4] = ["v6", "v5", "big6", "custom5"];

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("the fixture is recorded");
    serde_json::from_str(&text).expect("the fixture is JSON")
}

fn list(value: &Value) -> &[Value] {
    value.as_array().expect("a list")
}

fn number(value: &Value) -> i64 {
    value.as_i64().expect("a whole number")
}

fn float(value: &Value) -> f64 {
    value.as_f64().expect("a number")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a string")
}

fn flag(value: &Value) -> bool {
    value.as_bool().unwrap_or(false)
}

fn table(data: &Value) -> KeycodeTable {
    let board = &data["keyboard"];
    let custom = board["customKeycodes"].as_array().map(|list| {
        list.iter()
            .map(|c| {
                let field = |name: &str| c[name].as_str().map(str::to_owned);
                CustomKeycode { name: field("name"), title: field("title"), short_name: field("shortName") }
            })
            .collect()
    });
    let features: HashSet<String> =
        list(&board["supportedFeatures"]).iter().map(|f| text(f).to_owned()).collect();
    KeycodeTable::for_keyboard(&KeyboardContext {
        vial_protocol: number(&board["vialProtocol"]) as i32,
        layers: number(&board["layers"]) as u32,
        macro_count: number(&board["macroCount"]) as u32,
        tap_dance_count: number(&board["tapDanceCount"]) as u32,
        custom_keycodes: custom,
        midi: text(&board["midi"]).to_owned(),
        supported_features: features,
    })
    .expect("the keyboard's keycodes are known")
}

fn labels(data: &Value) -> KeyLabels {
    let map = |value: &Value| -> HashMap<String, String> {
        let object = value.as_object().expect("an object");
        object.iter().map(|(key, value)| (key.clone(), text(value).to_owned())).collect()
    };
    KeyLabels { map: map(&data["labels"]["map"]), composite: map(&data["labels"]["composite"]) }
}

// ---------- The picker's tabs ----------

fn lines(label: &str) -> String {
    label.split('\n').take(4).collect::<Vec<_>>().join("\n")
}

fn tile_json(tile: &Tile) -> Value {
    match tile {
        Tile::One(face) => json!({"label": lines(&face.label), "remap": face.remapped}),
        Tile::Split { base, shifted } => json!({
            "shifted": shifted.label, "base": base.label,
            "shiftedRemap": shifted.remapped, "baseRemap": base.remapped,
        }),
    }
}

fn grid_json(tiles: &[Tile]) -> Value {
    Value::Array(tiles.iter().map(tile_json).collect())
}

#[test]
fn tabs_and_tiles_match() {
    let catalog = recorded_catalog();
    let t = |key: &str| catalog.t(key, &Args::new());
    for name in KEYBOARDS {
        let data = fixture(&format!("picker-{name}.json"));
        let table = table(&data);
        let labels = labels(&data);
        for picker in list(&data["pickers"]) {
            let recorded = &picker["options"];
            let view = ViewType::from_id(text(&recorded["view"])).expect("a view");
            let options = ContentOptions {
                table: &table,
                mask_only: flag(&recorded["maskOnly"]),
                lm_mode: flag(&recorded["lmMode"]),
                split: text(&recorded["split"]) == "split",
                view,
                labels: flag(&recorded["labels"]).then_some(&labels),
            };
            let context = format!("{name} {recorded}");
            let tabs = visible_tabs(&options);
            let ids: Vec<&str> = tabs.iter().map(|tab| tab.id).collect();
            let expected: Vec<&str> = list(&picker["tabs"]).iter().map(|tab| text(&tab["id"])).collect();
            assert_eq!(ids, expected, "{context}");
            for (tab, expected) in tabs.iter().zip(list(&picker["tabs"])) {
                assert_eq!(t(tab.label_key), text(&expected["name"]), "{context} {}", tab.id);
            }
            for (tab, at) in tabs.iter().zip(list(&picker["contents"])) {
                let expected = &data["tabContents"][number(at) as usize];
                assert_eq!(expected["id"], tab.id, "{context}");
                let context = format!("{context} tab {}", tab.id);
                let content = tab_content(&options, tab.id, float(&recorded["width"]));
                let keyboard = content.keyboard.as_ref().map(|keyboard| {
                    let cells = keyboard.cells.iter().map(|cell| {
                        let key = &keyboard.layout.keys[cell.key];
                        let clip = key.outline.map(|outline| {
                            let points: Vec<String> = outline
                                .iter()
                                .map(|(x, y)| format!("{:.1}% {:.1}%", x * 100., y * 100.))
                                .collect();
                            format!("polygon({})", points.join(", "))
                        });
                        json!({
                            "row": key.row + 1, "rowSpan": key.row_span,
                            "col": key.column + 1, "colSpan": key.column_span,
                            "clip": clip, "tile": cell.tile.as_ref().map(tile_json),
                        })
                    });
                    Value::Array(cells.collect())
                });
                assert_eq!(keyboard.unwrap_or(Value::Null), expected["keyboard"], "{context}: keyboard");
                let rows: Vec<Value> = content
                    .rows
                    .iter()
                    .map(|row| {
                        let blocks = row.iter().map(|block| {
                            let sections: Vec<Value> = block.sections.iter().map(|s| grid_json(s)).collect();
                            json!({"heading": t(block.label_key), "sections": sections})
                        });
                        Value::Array(blocks.collect())
                    })
                    .collect();
                assert_eq!(Value::Array(rows), expected["rows"], "{context}: rows");
                assert_eq!(grid_json(&content.flat), expected["flat"], "{context}: flat");
                if flag(&recorded["order"]) {
                    let indices: Vec<usize> =
                        content.tiles().flat_map(Tile::faces).map(|face: &Face| face.index).collect();
                    assert_eq!(json!(indices), expected["order"]["indices"], "{context}: indices");
                    if !indices.is_empty() {
                        assert_eq!(json!(content.numbers), expected["order"]["numbers"], "{context}");
                    }
                }
            }
        }
    }
}

// ---------- The search ----------

fn results_json(table: &KeycodeTable, scope: &SearchScope, query: &str) -> Value {
    let _ = table;
    let index = search_index(scope);
    let rows = search(&index, query).into_iter().map(|at| {
        let entry = &index[at];
        json!({
            "id": entry.keycode.qmk_id, "label": entry.label,
            "remap": entry.remapped, "detail": entry.detail,
        })
    });
    Value::Array(rows.collect())
}

#[test]
fn search_results_match() {
    let catalog = recorded_catalog();
    for name in KEYBOARDS {
        let data = fixture(&format!("picker-{name}.json"));
        let table = table(&data);
        let labels = labels(&data);
        for case in list(&data["search"]) {
            let recorded = &case["scope"];
            let current = number(&recorded["currentKeycode"]);
            let mask_only = flag(&recorded["maskOnly"]);
            let lm_mode = mask_only && table.is_lm_keycode(current);
            let basic_only =
                mask_only || recorded["modMask"].as_i64().unwrap_or(0) > 0 || flag(&recorded["basicKeyOnly"]);
            let scope = SearchScope {
                table: &table,
                catalog: &catalog,
                labels: flag(&recorded["labels"]).then_some(&labels),
                lm_mode,
                basic_only,
            };
            for query in list(&case["queries"]) {
                let typed = text(&query["query"]);
                let got = results_json(&table, &scope, typed);
                assert_eq!(got, query["results"], "{name} {recorded} {typed:?}");
            }
        }
        for case in list(&data["initialQueries"]) {
            let got = if flag(&case["emptyInitial"]) {
                String::new()
            } else {
                initial_query(
                    &table,
                    number(&case["code"]),
                    flag(&case["maskOnly"]),
                    case["modMask"].as_i64().unwrap_or(0),
                    flag(&case["basicKeyOnly"]),
                )
            };
            assert_eq!(got, text(&case["query"]), "{name} {case}");
        }
    }
}

// ---------- The popover's wrapper modes ----------

fn mode_named(name: &str) -> Mode {
    Mode::BUTTONS.into_iter().find(|(_, id, _)| *id == name).expect("a mode").0
}

/// What the popover's view would show of `model`.
fn popover_state(model: &PopoverModel, table: &KeycodeTable, catalog: &Catalog) -> Value {
    let mode = model.mode();
    let active =
        Mode::BUTTONS.into_iter().find(|(m, _, _)| model.mode_buttons() && *m == mode).map(|(_, id, _)| id);
    let strip = mode.has_modifiers();
    let mask = model.mod_mask(table);
    let right_side = mask & RIGHT_BIT != 0;
    let (mut mods, mut disabled) = (Vec::new(), Vec::new());
    for right in [false, true] {
        for (bit, name) in MOD_NAMES.iter().enumerate() {
            if !strip {
                continue;
            }
            let label = format!("{}{name}", if right { "R" } else { "L" });
            if right == right_side && mask & (1 << bit) != 0 {
                mods.push(label.clone());
            }
            if mask & 0x0f != 0 && right != right_side {
                disabled.push(label);
            }
        }
    }
    let (query, suppressed) = model.query().map_or((None, false), |(q, s)| (Some(q.to_owned()), s));
    let results = match &query {
        Some(query) if !suppressed => {
            let scope = SearchScope {
                table,
                catalog,
                labels: None,
                lm_mode: model.searches_lm_mods(table),
                basic_only: model.basic_only(table),
            };
            search(&search_index(&scope), query).len()
        }
        _ => 0,
    };
    let hint = suppressed && query.as_deref().is_some_and(|q| !q.trim().is_empty());
    json!({
        "mode": active, "mods": mods, "disabled": disabled,
        "layer": mode.has_layer().then(|| model.layer()),
        "query": query, "results": results, "hint": hint,
        "modeButtons": model.mode_buttons(), "current": model.current(),
    })
}

#[test]
fn popover_flows_match() {
    let catalog = recorded_catalog();
    let mut flows = 0;
    for name in ["v6", "v5"] {
        let data = fixture(&format!("picker-{name}.json"));
        let table = table(&data);
        for flow in list(&data["flows"]) {
            flows += 1;
            let recorded = &flow["settings"];
            let settings = PopoverSettings {
                mask_only: flag(&recorded["maskOnly"]),
                quick_select: flag(&recorded["quickSelect"]),
                close_on_select: flag(&recorded["closeOnSelect"]),
                takes_mod_mask: flag(&recorded["takesModMask"]),
                ..PopoverSettings::default()
            };
            let start = number(&flow["start"]);
            let layer_codes = [start, table.deserialize("LT1(KC_B)"), table.deserialize("KC_C")];
            let confirm = flag(&recorded["confirm"]);
            let mut model = PopoverModel::new(&table, start, settings);
            for (i, entry) in list(&flow["steps"]).iter().enumerate() {
                let step = &entry["step"];
                let context = format!("{name} {recorded} start {start} step {i} {step}");
                let effects = if step.is_null() {
                    Vec::new()
                } else {
                    let arg = &step[1];
                    match text(&step[0]) {
                        "mode" if model.tab() == Default::default() && model.mode_buttons() => {
                            model.press_mode(&table, mode_named(text(arg)))
                        }
                        "mod" if model.mode().has_modifiers() => {
                            let button = text(arg);
                            let bit = MOD_NAMES.iter().position(|m| button.ends_with(m)).expect("a modifier");
                            let right = button.starts_with('R');
                            // A button of the other hand is disabled.
                            let mask = model.mod_mask(&table);
                            if mask & 0x0f != 0 && right != (mask & RIGHT_BIT != 0) {
                                Vec::new()
                            } else {
                                model.press_modifier(&table, bit, right)
                            }
                        }
                        "layer" if model.mode().has_layer() => model.press_layer(&table, number(arg)),
                        "side" => {
                            let layer = number(arg) as usize;
                            let code = layer_codes.get(layer).copied().unwrap_or(0);
                            // The shown layer's button does nothing.
                            if model.current() != code {
                                model.show_layer(&table, code);
                            }
                            Vec::new()
                        }
                        "hint" => {
                            let shown = model.query().is_some_and(|(q, s)| s && !q.trim().is_empty());
                            if shown { model.confirm() } else { Vec::new() }
                        }
                        "block" => {
                            model.settings.writes_blocked = number(arg) != 0;
                            Vec::new()
                        }
                        "query" => {
                            model.type_query(text(arg));
                            Vec::new()
                        }
                        "pick" => {
                            let scope = SearchScope {
                                table: &table,
                                catalog: &catalog,
                                labels: None,
                                lm_mode: model.searches_lm_mods(&table),
                                basic_only: model.basic_only(&table),
                            };
                            let index = search_index(&scope);
                            let query = model.query().filter(|(_, s)| !s).map(|(q, _)| q.to_owned());
                            let found = query.and_then(|query| {
                                search(&index, &query)
                                    .into_iter()
                                    .find(|at| index[*at].keycode.qmk_id == text(arg))
                            });
                            match found {
                                Some(at) => model.pick(&table, &index[at].keycode),
                                None => Vec::new(),
                            }
                        }
                        "enter" => model.confirm(),
                        _ => Vec::new(),
                    }
                };
                let calls: Vec<Value> = effects
                    .into_iter()
                    .map(|effect| match effect {
                        Effect::Select(keycode) => json!(["select", keycode.qmk_id]),
                        Effect::Raw { code, advance } => {
                            model.set_current(&table, code);
                            json!(["raw", code, advance])
                        }
                        Effect::ModMask(mask) => json!(["modMask", mask]),
                        Effect::Confirm => json!([if confirm { "confirm" } else { "close" }]),
                        Effect::ResetSearch => json!(["reset"]),
                    })
                    .collect();
                model.sync_search(&table);
                assert_eq!(Value::Array(calls), entry["calls"], "{context}: calls");
                assert_eq!(popover_state(&model, &table, &catalog), entry["state"], "{context}: state");
            }
        }
    }
    assert!(flows > 20, "{flows}");
}

#[test]
fn code_tab_matches() {
    let catalog = recorded_catalog();
    let t = |key: &str, args: Args| catalog.t(key, &args);
    for name in KEYBOARDS {
        let data = fixture(&format!("picker-{name}.json"));
        let table = table(&data);
        for case in list(&data["codes"]) {
            let current = number(&case["current"]);
            let field = CodeField::new(&table, current, flag(&case["maskOnly"]));
            assert_eq!(field.initial(), text(&case["initial"]), "{name} {current}");
            let limit = |value: i64| value < 0x100;
            let allowed: Option<&dyn Fn(i64) -> bool> =
                if flag(&case["limited"]) { Some(&limit) } else { None };
            for tried in list(&case["tried"]) {
                let typed = text(&tried["text"]);
                // The input holds at most as many characters as its digits.
                if typed.len() > field.digits {
                    continue;
                }
                let state = field.state(&table, typed, allowed);
                let mut texts =
                    vec![t("editor.keymap.keyPopover.hexLabel", Args::new().with("range", field.range()))];
                if let Some(label) = &state.name {
                    let args = Args::new().with("value", label.as_str());
                    texts.push(t("editor.keymap.keyPopover.qmkLabel", args));
                }
                if state.refused {
                    texts.push(t("editor.keymap.keyPopover.macroCodeUnsupported", Args::new()));
                } else if state.unnamed {
                    texts.push(t("editor.keymap.keyPopover.unnamedCode", Args::new()));
                }
                let applied = state.code.filter(|_| state.can_apply);
                let got = json!({"texts": texts, "canApply": state.can_apply, "applied": applied});
                let expected = json!({
                    "texts": tried["texts"], "canApply": tried["canApply"], "applied": tried["applied"],
                });
                assert_eq!(got, expected, "{name} {current} {case:.0} {typed:?}", case = 0);
            }
        }
    }
}

#[test]
fn masked_fields_match() {
    for name in KEYBOARDS {
        let data = fixture(&format!("picker-{name}.json"));
        let table = table(&data);
        let mods = table.available_lm_mods();
        for case in list(&data["masked"]) {
            let quick = flag(&case["quickSelect"]);
            let mut selection = MaskedSelection::for_field(&table, case["initialValue"].as_i64());
            for (i, expected) in list(&case["steps"]).iter().enumerate() {
                let pick = text(&expected["pick"]);
                let keycode: &Arc<Keycode> = table
                    .find_keycode(pick)
                    .or_else(|| mods.iter().find(|kc| kc.qmk_id == pick))
                    .expect("a keycode");
                let update = if flag(&expected["double"]) {
                    selection.double_click(&table, keycode)
                } else {
                    selection.click(&table, keycode, quick)
                };
                let part = selection.part().map(|part| match part {
                    MaskPart::Outer => "outer",
                    MaskPart::Inner => "inner",
                });
                let got = json!({
                    "pick": pick, "double": expected["double"], "update": update.code,
                    "commit": update.commit, "maskOnly": selection.mask_only(&table),
                    "lmMode": selection.lm_mode(&table), "part": part,
                });
                assert_eq!(&got, expected, "{name} {case:.0} step {i}", case = 0);
            }
        }
    }
}

// ---------- Entries ----------

fn code16(value: &Value) -> u16 {
    u16::try_from(number(value)).expect("a keycode")
}

fn byte(value: &Value) -> u8 {
    u8::try_from(number(value)).expect("a byte")
}

fn entries(data: &Value) -> Entries {
    let recorded = &data["entries"];
    let each = |name: &str| list(&recorded[name]).iter();
    let macros: Vec<Vec<MacroAction>> = each("macro")
        .map(|actions| {
            list(actions)
                .iter()
                .map(|a| {
                    let codes = || list(&a["keycodes"]).iter().map(number).collect();
                    match text(&a["type"]) {
                        "text" => MacroAction::Text(text(&a["text"]).into()),
                        "tap" => MacroAction::Tap(codes()),
                        "down" => MacroAction::Down(codes()),
                        "up" => MacroAction::Up(codes()),
                        _ => MacroAction::Delay(float(&a["delay"])),
                    }
                })
                .collect()
        })
        .collect();
    let tap_dance: Vec<TapDanceEntry> = each("tapDance")
        .map(|e| TapDanceEntry {
            on_tap: code16(&e["onTap"]),
            on_hold: code16(&e["onHold"]),
            on_double_tap: code16(&e["onDoubleTap"]),
            on_tap_hold: code16(&e["onTapHold"]),
            tapping_term: code16(&e["tappingTerm"]),
        })
        .collect();
    let combo: Vec<ComboEntry> = each("combo")
        .map(|e| ComboEntry {
            key1: code16(&e["key1"]),
            key2: code16(&e["key2"]),
            key3: code16(&e["key3"]),
            key4: code16(&e["key4"]),
            output: code16(&e["output"]),
        })
        .collect();
    let key_override: Vec<KeyOverrideEntry> = each("keyOverride")
        .map(|e| KeyOverrideEntry {
            trigger_key: code16(&e["triggerKey"]),
            replacement_key: code16(&e["replacementKey"]),
            layers: code16(&e["layers"]),
            trigger_mods: byte(&e["triggerMods"]),
            negative_mods: byte(&e["negativeMods"]),
            suppressed_mods: byte(&e["suppressedMods"]),
            options: byte(&e["options"]),
            enabled: flag(&e["enabled"]),
        })
        .collect();
    let alt_repeat_key: Vec<AltRepeatKeyEntry> = each("altRepeatKey")
        .map(|e| AltRepeatKeyEntry {
            last_key: code16(&e["lastKey"]),
            alt_key: code16(&e["altKey"]),
            allowed_mods: byte(&e["allowedMods"]),
            options: byte(&e["options"]),
            enabled: flag(&e["enabled"]),
        })
        .collect();
    Entries {
        macros: Some(macros.into()),
        tap_dance: Some(tap_dance.into()),
        combo: Some(combo.into()),
        key_override: Some(key_override.into()),
        alt_repeat_key: Some(alt_repeat_key.into()),
    }
}

fn kind_named(name: &str) -> EntryKind {
    EntryKind::of_tab(name).expect("an entry kind")
}

#[test]
fn entry_tiles_and_bubbles_match() {
    let catalog = recorded_catalog();
    for name in KEYBOARDS {
        let data = fixture(&format!("picker-{name}.json"));
        let table = table(&data);
        let entries = entries(&data);
        for grid in list(&data["tiles"]) {
            let kind = kind_named(text(&grid["kind"]));
            let fit = macro_fit_lines(float(&grid["width"]));
            let count = entries.count(kind).expect("tiles");
            assert_eq!(count, list(&grid["tiles"]).len(), "{name} {kind:?}");
            for (i, expected) in list(&grid["tiles"]).iter().enumerate() {
                let tile = entry_tile(&table, &entries, kind, i, fit);
                let more = (tile.more > 0).then(|| {
                    let args = Args::new().with("count", tile.more as f64);
                    catalog.t("keycodes.macroMoreActions", &args)
                });
                let lines: Vec<Value> = tile.lines.iter().map(|(a, b)| json!([a, b])).collect();
                let got = json!({
                    "name": tile.name, "configured": tile.configured, "enabled": tile.enabled,
                    "lines": lines, "more": more,
                });
                assert_eq!(&got, expected, "{name} {kind:?} {i} width {}", grid["width"]);
            }
        }
        for case in list(&data["hover"]) {
            let kind = kind_named(text(&case["kind"]));
            let index = number(&case["index"]) as usize;
            let got = hover_content(&catalog, &table, &entries, kind, index).map(|content| {
                let rows: Vec<Value> =
                    content.rows.iter().map(|(a, b)| json!({"label": a, "value": b})).collect();
                let layout = if content.table { "table" } else { "prefix" };
                json!({"title": content.title, "layout": layout, "rows": rows})
            });
            assert_eq!(got.unwrap_or(Value::Null), case["content"], "{name} {kind:?} {index}");
        }
    }
}

// ---------- Placement and tab order ----------

fn area(value: &Value) -> Area {
    Area { left: float(&value[0]), top: float(&value[1]), width: float(&value[2]), height: float(&value[3]) }
}

fn pair(value: &Value) -> (f64, f64) {
    (float(&value[0]), float(&value[1]))
}

#[test]
fn bubble_placement_matches() {
    let data = fixture("picker-pure.json");
    for case in list(&data["places"]) {
        let got = place_beside(area(&case["anchor"]), pair(&case["size"]), pair(&case["viewport"]));
        let expected = &case["placed"];
        match got {
            None => assert!(expected.is_null(), "{case}"),
            Some((top, left, side)) => {
                assert_eq!(format!("{side:?}").to_lowercase(), text(&expected["side"]), "{case}");
                assert_eq!((top, left), (float(&expected["top"]), float(&expected["left"])), "{case}");
            }
        }
    }
    for case in list(&data["steps"]) {
        let anchor = area(&case["anchor"]);
        let window = pair(&case["viewport"]);
        let rows = number(&case["rows"]) as usize;
        let (row_height, column_width) = (float(&case["rowHeight"]), float(&case["columnWidth"]));
        let chrome = float(&case["chrome"]);
        let mut layout = Layout::default();
        let done = loop {
            let list_height = rows_per_column(rows, layout.columns) as f64 * row_height;
            let bubble = (column_width * layout.columns as f64, (list_height + chrome).min(window.1 - 16.));
            let measured = Measurement {
                anchor,
                bubble,
                list_height,
                chrome,
                window,
                table_rows: flag(&case["table"]).then_some(rows),
            };
            match step(layout, &measured) {
                Step::Again(next) => layout = next,
                Step::Done { columns, top, left } => break (columns, top, left),
            }
        };
        let expected =
            (number(&case["columns"]) as usize, float(&case["pos"]["top"]), float(&case["pos"]["left"]));
        assert_eq!(done, expected, "{case}");
    }
}

#[test]
fn tab_order_matches() {
    let data = fixture("picker-pure.json");
    let strings = |value: &Value| -> Vec<String> { list(value).iter().map(|v| text(v).to_owned()).collect() };
    for case in list(&data["orders"]) {
        let saved = (!case["saved"].is_null()).then(|| strings(&case["saved"]));
        let visible = strings(&case["visible"]);
        let full = resolve_full_order(saved.as_deref());
        assert_eq!(full, strings(&case["full"]), "{case}");
        let projected = project_visible(&visible, &full);
        assert_eq!(projected, strings(&case["projected"]), "{case}");
        // A place before the first tab is no move.
        let Ok(to) = usize::try_from(number(&case["to"])) else {
            assert_eq!(full, strings(&case["moved"]), "{case}");
            continue;
        };
        let moved = move_visible(&full, &projected, text(&case["from"]), to);
        assert_eq!(moved, strings(&case["moved"]), "{case}");
    }
}
