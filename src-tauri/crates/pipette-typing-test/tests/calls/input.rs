// SPDX-License-Identifier: GPL-2.0-or-later
//! Run state, input methods, word supply and the matrix helpers.

use std::collections::{BTreeMap, BTreeSet};

use pipette_js_json::{JsString, Value};
use pipette_typing_test::config::{
    Quote, QuoteLength, RomajiCaseStyle, TypingTestConfig, clamp_display_lines, clamp_font_size,
};
use pipette_typing_test::expected_char::{
    derive_expected_char, derive_kana_correct_override, derive_mistake_key,
};
use pipette_typing_test::ime::to_inserted_text;
use pipette_typing_test::kana_input::*;
use pipette_typing_test::key::PhysicalKey;
use pipette_typing_test::matrix::char_map::*;
use pipette_typing_test::matrix::layers::*;
use pipette_typing_test::memory::{TypingTestMemory, build_memory_snapshot, build_restored_state};
use pipette_typing_test::romaji::engine::{canonical_romaji, canonical_romaji_segments};
use pipette_typing_test::romaji::input::*;
use pipette_typing_test::run_state::*;
use pipette_typing_test::view_model::*;
use pipette_typing_test::words::generator::{inject_numbers, inject_punctuation};
use pipette_typing_test::words::library::TextLibrary;
use pipette_typing_test::words::quote::{quote_to_words, select_quote};
use pipette_typing_test::words::supply::WordsForConfig;
use pipette_typing_test::words::tatoeba::{TATOEBA_SENTENCE_COUNT, TatoebaPack, tatoeba_run};
use pipette_typing_test::words::weighting::*;

use crate::common::*;
use crate::{Call, SKIP, list, map_entries, num, obj, opt, size};

pub fn config(v: &Value) -> TypingTestConfig {
    TypingTestConfig::from_value(v).expect("config")
}

pub fn state(v: &Value) -> TypingTestState {
    TypingTestState::from_value(v).unwrap_or_else(|| panic!("state {}", pipette_js_json::stringify(v)))
}

fn capable(v: &Value) -> Option<bool> {
    (*v != Value::Null).then(|| boolean(v))
}

fn physical(v: &Value) -> Option<PhysicalKey> {
    v.as_str().map(|c| PhysicalKey::from_code(c).unwrap_or(PhysicalKey::Unidentified))
}

fn string(v: Option<JsString>) -> Value {
    v.map_or(Value::Null, Value::String)
}

fn strings_value(items: Vec<JsString>) -> Value {
    list(items, Value::String)
}

pub fn keymap(v: &Value) -> BTreeMap<(u32, u32, u32), u16> {
    map_entries(v)
        .map(|(k, code)| {
            let mut parts = text(k).split(',').map(|p| p.parse::<u32>().expect("position"));
            let mut next = || parts.next().expect("position");
            ((next(), next(), next()), number(code) as u16)
        })
        .collect()
}

fn matrix_set(v: &Value) -> BTreeSet<MatrixKey> {
    array(v)
        .iter()
        .map(|k| {
            let (row, col) = text(k).split_once(',').expect("row,col");
            (row.parse().expect("row"), col.parse().expect("col"))
        })
        .collect()
}

pub fn stroke(s: &KanaStroke) -> Value {
    obj([("code", s.key.code().into()), ("shift", s.shift.into())])
}

fn unit(u: &KanaUnit) -> Value {
    let strokes = u.strokes.as_ref().map_or(Value::Null, |s| list(s, stroke));
    let mut out = obj([("char", Value::String(u.char.clone())), ("needsShift", u.needs_shift.into())]);
    if let Value::Object(o) = &mut out {
        o.insert("strokes", strokes);
    }
    out
}

fn parse_unit(v: &Value) -> KanaUnit {
    let strokes = match get(v, "strokes") {
        Value::Array(items) => Some(
            items
                .iter()
                .map(|s| KanaStroke {
                    key: physical(get(s, "code")).expect("code"),
                    shift: boolean(get(s, "shift")),
                })
                .collect(),
        ),
        _ => None,
    };
    KanaUnit { char: js(get(v, "char")), strokes, needs_shift: boolean(get(v, "needsShift")) }
}

fn words_for_config(v: &Value) -> WordsForConfig {
    WordsForConfig {
        words: strings(get(v, "words")),
        quote: Quote::from_value(get(v, "quote")),
        line_breaks: array(get(v, "lineBreaks")).iter().map(|n| number(n) as usize).collect(),
        line_indents: strings(get(v, "lineIndents")),
        romaji_capable: boolean(get(v, "romajiCapable")),
        last_raw_word: opt_js(get(v, "lastRawWord")),
    }
}

/// The state after `step` on a copy of the first argument.
fn advance(call: &mut Call<'_>, step: impl FnOnce(&mut TypingTestState, &mut RunContext<'_>)) -> Value {
    let mut s = state(call.arg(0));
    let (clocks, library) = (call.clocks(), TextLibrary::new());
    step(&mut s, &mut RunContext::new(clocks, &library, &mut call.entropy));
    s.to_value()
}

pub fn dispatch(name: &str, call: &mut Call<'_>) -> Option<Value> {
    let a: Vec<Value> = (0..6).map(|i| call.arg(i).clone()).collect();
    Some(match name {
        "isSubmitKey" => is_submit_key(text(&a[0])).into(),
        "handleChar" => advance(call, |s, _| s.handle_char(&js(&a[1]))),
        "handleBackspace" => advance(call, |s, _| s.handle_backspace()),
        "tryFinishLastWord" => {
            let mut s = state(&a[0]);
            if s.try_finish_last_word(call.mono) { s.to_value() } else { Value::Null }
        }
        "advanceAfterWord" | "handleSpace" => {
            // A refill samples the word list cached in that test, which is
            // not recorded; the whole runs cover refills.
            if !call.entropy.random.is_empty() || config(&a[1]).is_time_bounded() {
                return Some(SKIP.into());
            }
            let config = config(&a[1]);
            let language = text(&a[2]).to_owned();
            if name == "handleSpace" {
                advance(call, |s, ctx| s.handle_space(&config, &language, ctx))
            } else {
                advance(call, |s, ctx| s.advance_after_word(&config, &language, ctx))
            }
        }
        "computeWordCharCounts" => {
            let c = compute_word_char_counts(&js(&a[0]), &js(&a[1]));
            obj([("correct", num(c.correct)), ("incorrect", num(c.incorrect))])
        }

        "isRomajiCapable" => is_romaji_capable(&config(&a[0]), text(&a[1]), capable(&a[2])).into(),
        "isRomajiInputEnabled" => is_romaji_input_enabled(&config(&a[0])).into(),
        "isKanaInputSelected" => is_kana_input_selected(&config(&a[0])).into(),
        "resolveJapaneseInputMethod" => resolve_japanese_input_method(&config(&a[0])).as_str().into(),
        "isRomajiInputActive" => is_romaji_input_active(&config(&a[0]), text(&a[1]), capable(&a[2])).into(),
        "carryRomajiFields" => {
            let mut into = TypingTestConfig::default();
            carry_romaji_fields(&config(&a[0]), &mut into);
            obj([
                ("romajiInput", opt(into.romaji_input)),
                ("romaji", into.romaji.map_or(Value::Null, |r| r.to_value())),
            ])
        }
        "isLineEndEnterRequired" => is_line_end_enter_required(&config(&a[0])).into(),
        "processRomajiKeyEvent" => {
            let config = config(&a[2]);
            if config.is_time_bounded() {
                return Some(SKIP.into());
            }
            advance(call, |s, ctx| process_romaji_key(s, text(&a[1]), &config, text(&a[3]), ctx))
        }
        "buildRomajiWordsTable" => build_romaji_words_table(&config(&a[0]), text(&a[1]), &state(&a[2]))
            .map_or(Value::Null, |words| strings_value(words.to_vec())),
        "buildRomajiGuideProgress" => build_romaji_guide_progress(&config(&a[0]), text(&a[1]), &state(&a[2]))
            .map_or(Value::Null, |p| {
                obj([
                    ("typed", Value::String(p.typed)),
                    ("remaining", Value::String(p.remaining)),
                    ("kanaCompleted", size(p.kana_completed)),
                    ("lineCount", num(p.line_count)),
                    ("showRow", p.show_row.into()),
                    ("nextWordDue", opt(p.next_word_due.then_some(true))),
                ])
            }),
        // Called only while romaji input judges the run, which the language
        // of the kana packs makes it do.
        "romajiNextExpectedChar" => {
            let key = a[2].as_str();
            string(derive_expected_char(&state(&a[0]), &config(&a[1]), "japanese_hiragana", key))
        }
        "currentRomajiMistakeKey" => {
            string(derive_mistake_key(&state(&a[0]), &config(&a[1]), "japanese_hiragana", None))
        }
        "canonicalRomaji" => canonical_romaji(&js(&a[0])).into(),
        "canonicalRomajiSegments" => list(canonical_romaji_segments(&js(&a[0])), Value::from),

        "strokeMatches" => stroke_matches(
            KanaStroke {
                key: physical(get(&a[0], "code")).expect("code"),
                shift: boolean(get(&a[0], "shift")),
            },
            physical(&a[1]),
            boolean(&a[2]),
        )
        .into(),
        "strokesForKana" => {
            let mut chars = text(&a[0]).chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => strokes_for_kana(c).map_or(Value::Null, |s| list(&s, stroke)),
                _ => Value::Null,
            }
        }
        "kanaStrokes" => {
            let units = kana_units_for_word(&js(&a[0]));
            list(units.iter().filter_map(|u| u.strokes.as_deref()).flatten(), stroke)
        }
        "kanaUnitsForWord" => list(&kana_units_for_word(&js(&a[0])), unit),
        "tryAcceptStroke" => {
            let status = try_accept_stroke(
                &parse_unit(&a[0]),
                boolean(&a[1]),
                physical(&a[2]),
                boolean(&a[3]),
                text(&a[4]),
            );
            obj([("status", status.as_str().into())])
        }
        "isKanaInputActive" => is_kana_input_active(&config(&a[0]), text(&a[1]), capable(&a[2])).into(),
        "processKanaKeyEvent" => {
            let config = config(&a[4]);
            if config.is_time_bounded() {
                return Some(SKIP.into());
            }
            advance(call, |s, ctx| {
                let code = physical(&a[2]);
                process_kana_key(s, text(&a[1]), code, boolean(&a[3]), &config, text(&a[5]), ctx);
            })
        }
        "buildKanaWordsTable" => build_kana_words_table(&config(&a[0]), text(&a[1]), &state(&a[2]))
            .map_or(Value::Null, |words| list(words.to_vec(), |w| list(&w, unit))),
        "buildKanaGuideProgress" => {
            let table: Option<Vec<Vec<KanaUnit>>> = (a[3] != Value::Null)
                .then(|| array(&a[3]).iter().map(|w| array(w).iter().map(parse_unit).collect()).collect());
            build_kana_guide_progress(&config(&a[0]), text(&a[1]), &state(&a[2]), table.as_deref()).map_or(
                Value::Null,
                |p| {
                    let words = table.clone().unwrap_or_default().into();
                    obj([
                        ("remaining", list(KanaGuide::new(p, words).remaining(), unit)),
                        ("kanaCompleted", size(p.kana_completed)),
                        ("lineCount", num(p.line_count)),
                        ("showRow", p.show_row.into()),
                    ])
                },
            )
        }
        "kanaNextExpectedChar" => {
            string(kana_next_expected_char(&js(&a[0]), number(&a[1]) as usize, boolean(&a[2])))
        }
        "currentKanaMistakeKey" => string(current_kana_mistake_key(&js(&a[0]), number(&a[1]) as usize)),
        "kanaStrokeCorrect" => {
            opt(kana_stroke_correct(&state(&a[0]), text(&a[1]), physical(&a[2]), boolean(&a[3])))
        }
        "isKanaPhysicalPositionKeycode" => {
            is_kana_physical_position_keycode(call.table, number(&a[0]) as u16).into()
        }
        "deriveExpectedChar" => {
            string(derive_expected_char(&state(&a[0]), &config(&a[1]), text(&a[2]), a[3].as_str()))
        }
        "deriveMistakeKey" => string(derive_mistake_key(&state(&a[0]), &config(&a[1]), text(&a[2]), None)),
        "deriveKanaCorrectOverride" => opt(derive_kana_correct_override(
            &state(&a[0]),
            &config(&a[1]),
            text(&a[2]),
            text(&a[3]),
            physical(&a[4]),
            boolean(&a[5]),
        )),

        "wordWeakSpotScore" => {
            let profile = WeakSpotBiasProfile::from_value(&a[1]).expect("profile");
            num(word_weak_spot_score(&js(&a[0]), &profile))
        }
        "pickWeightedIndex" => {
            let weights: Vec<f64> = array(&a[0]).iter().map(number).collect();
            size(pick_weighted_index(&weights, number(&a[1]), &mut call.entropy))
        }
        "injectPunctuation" => strings_value(inject_punctuation(&strings(&a[0]), &mut call.entropy)),
        "injectNumbers" => strings_value(inject_numbers(&strings(&a[0]), &mut call.entropy)),
        "selectQuote" => {
            let length = QuoteLength::parse(text(&a[0])).expect("length");
            select_quote(length, &mut call.entropy).to_value()
        }
        "quoteToWords" => strings_value(quote_to_words(&Quote::from_value(&a[0]).expect("quote"))),
        "tatoebaRun" => {
            let pack = TatoebaPack::from_value(&a[0]).expect("pack");
            let count = opt_number(&a[1]).map_or(TATOEBA_SENTENCE_COUNT, |n| n as usize);
            let run = tatoeba_run(&pack, count, &mut call.entropy);
            obj([
                ("words", strings_value(run.words)),
                ("lineBreaks", list(run.line_breaks, size)),
                ("quote", run.quote.to_value()),
            ])
        }

        "extractSwitchLayer" => opt(extract_switch_layer(call.table, number(&a[0]) as u16).map(f64::from)),
        "resolveEffectiveCodeWithLayer" => {
            let layers: Vec<u32> = array(&a[3]).iter().map(|n| number(n) as u32).collect();
            resolve_effective_code_with_layer(
                number(&a[0]) as u32,
                number(&a[1]) as u32,
                &keymap(&a[2]),
                &layers,
                number(&a[4]) as u32,
            )
            .map_or(Value::Null, |(code, layer)| obj([("code", num(code)), ("layer", num(layer))]))
        }
        "matrixFrameEdges" => list(matrix_frame_edges(&matrix_set(&a[0]), &matrix_set(&a[1])), |e| {
            let (row, col) = e.key;
            obj([
                ("key", format!("{row},{col}").into()),
                ("row", num(row)),
                ("col", num(col)),
                ("isPress", e.is_press.into()),
            ])
        }),
        "extractMOLayer" => opt(extract_mo_layer(number(&a[0]) as u16).map(f64::from)),
        "extractLTLayer" => opt(extract_lt_layer(number(&a[0]) as u16).map(f64::from)),
        "extractLMLayer" => opt(extract_lm_layer(call.table, number(&a[0]) as u16).map(f64::from)),
        "isTapKeycode" => is_tap_keycode(number(&a[0]) as u16).into(),
        "producesChar" => produces_char(call.table, number(&a[0]) as u16).into(),
        "resolveCharFromKeycode" => char_result(resolve_char_from_keycode(call.table, number(&a[0]) as u16)),
        // Only the TypeScript tests use these two.
        "isShiftKeycode" | "resolveCharFromMatrix" => SKIP.into(),

        "toInsertedText" => string(to_inserted_text(text(&a[0]), a[1].as_str())),
        "groupByOffsetTop" => {
            let tops: Vec<f64> = array(&a[0]).iter().map(number).collect();
            list(group_by_offset_top(&tops), |row| list(row, size))
        }
        "logicalWindowHeight" => {
            let bottoms: Vec<f64> = array(&a[0]).iter().map(number).collect();
            num(logical_window_height(&bottoms, number(&a[1]) as usize, number(&a[2])))
        }
        "groupIntoLines" => {
            let breaks: Vec<usize> = array(&a[1]).iter().map(|n| number(n) as usize).collect();
            list(group_into_lines(array(&a[0]).len(), &breaks), |row| list(row, size))
        }
        "rowIndexForWord" => {
            let lines: Vec<Vec<usize>> = array(&a[0])
                .iter()
                .map(|row| array(row).iter().map(|n| number(n) as usize).collect())
                .collect();
            size(row_index_for_word(&lines, number(&a[1]) as usize))
        }

        "buildMemorySnapshot" => {
            build_memory_snapshot(&state(&a[0]), &config(&a[1]), call.clocks()).map_or(Value::Null, |m| {
                // The save time is read with a clock of its own.
                let saved_at = get(call.result, "savedAt").as_str().unwrap_or_default().to_owned();
                TypingTestMemory { saved_at, ..m }.to_value()
            })
        }
        "buildRestoredState" => {
            let memory = TypingTestMemory::from_value(&a[0]).expect("memory");
            // A new id is random: take the recorded one.
            let id = get(call.result, "runId").as_str().unwrap_or_default().to_owned();
            build_restored_state(&memory, boolean(&a[1]), words_for_config(&a[2]), call.clocks(), || id)
                .to_value()
        }

        "isTimeBoundedRun" => config(&a[0]).is_time_bounded().into(),
        "runDurationSeconds" => crate::opt_num(config(&a[0]).run_duration_seconds()),
        "isWeakSpotTrainingActive" => config(&a[0]).is_weak_spot_training_active().into(),
        "hasWeakSpotFields" => config(&a[0]).has_weak_spot_fields().into(),
        "applyRomajiCaseStyle" => {
            let g = &a[0];
            let style = a[1].as_str().and_then(RomajiCaseStyle::parse);
            let progress = RomajiProgress {
                typed: js(get(g, "typed")),
                remaining: js(get(g, "remaining")),
                kana_completed: number(get(g, "kanaCompleted")) as usize,
                line_count: number(get(g, "lineCount")),
                show_row: boolean(get(g, "showRow")),
                next_word_due: boolean(get(g, "nextWordDue")),
            };
            let words = strings(get(g, "words")).iter().map(|w| cased_word(w, style)).collect();
            let guide = RomajiGuide::new(progress, words, style);
            obj([
                ("typed", Value::String(guide.typed)),
                ("remaining", Value::String(guide.remaining)),
                ("kanaCompleted", size(guide.kana_completed)),
                ("words", strings_value(guide.words.to_vec())),
                ("lineCount", num(guide.line_count)),
                ("showRow", guide.show_row.into()),
                ("nextWordDue", opt(guide.next_word_due.then_some(true))),
            ])
        }
        "clampDisplayLines" => num(clamp_display_lines(number(&a[0]))),
        "clampFontSize" => num(clamp_font_size(number(&a[0]))),
        _ => return None,
    })
}

fn char_result(result: Option<CharResult>) -> Value {
    match result {
        None => Value::Null,
        Some(CharResult::Char(c)) => obj([("kind", "char".into()), ("char", c.into())]),
        Some(CharResult::Action(a)) => obj([("kind", "action".into()), ("action", a.as_str().into())]),
    }
}
