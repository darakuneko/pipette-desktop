// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test values of a settings file: its config, a paused run and
//! saved results (`device-prefs-validate.ts`,
//! `typing-test-result-sanitize.ts`, `weak-spot-settings.ts`). A malformed
//! field is dropped by itself where the rest can be trusted without it.

use pipette_js_json::{Object, Value};

use crate::js;

const ROMAJI_STYLES: [&str; 13] =
    ["hepburn", "kunrei", "c", "q", "digraph", "xSmall", "lSmall", "w", "v", "f", "ye", "xn", "nApos"];

/// The options of each Weak Spot Training field, in field order. A string
/// option is the field's "no limit" value.
const WEAK_SPOT_FIELDS: [(&str, &[f64], Option<&str>); 8] = [
    ("missThreshold", &[1.0, 2.0, 3.0, 5.0, 10.0], None),
    ("slownessRatio", &[1.2, 1.5, 2.0, 2.5, 3.0], None),
    ("stallRate", &[0.1, 0.2, 0.3, 0.4, 0.5], None),
    ("stallMultiple", &[1.5, 2.0, 2.5, 3.0, 4.0], None),
    ("minTimingSamples", &[5.0, 10.0, 15.0, 25.0, 50.0], None),
    ("missWindow", &[10.0, 25.0, 50.0, 100.0], Some("all")),
    ("decayHalfLifeDays", &[7.0, 14.0, 30.0], Some("none")),
    ("biasRatio", &[0.2, 0.4, 0.6, 0.8, 1.0], None),
];

fn is_string(value: Option<&Value>, expected: &str) -> bool {
    js::string(value).is_some_and(|s| *s == *expected)
}

fn non_empty_string(value: Option<&Value>) -> Option<Value> {
    js::string(value).filter(|s| !s.is_empty()).map(|s| Value::String(s.clone()))
}

fn finite_positive_int(value: Option<&Value>) -> Option<f64> {
    js::number(value).filter(|n| js::is_integer(*n) && *n > 0.0)
}

fn non_neg_int(value: Option<&Value>) -> Option<f64> {
    js::number(value).filter(|n| js::is_integer(*n) && *n >= 0.0)
}

fn finite(value: Option<&Value>) -> Option<f64> {
    js::number(value).filter(|n| n.is_finite())
}

/// `object`, or `None` when it has no property.
fn non_empty(object: Object) -> Option<Value> {
    (!object.is_empty()).then(|| Value::Object(object))
}

fn romaji_styles(value: Option<&Value>) -> impl Iterator<Item = &str> {
    js::array(value)
        .into_iter()
        .flatten()
        .filter_map(|s| js::string(Some(s)).and_then(|s| s.as_str()))
        .filter(|s| ROMAJI_STYLES.contains(s))
}

/// `config.romaji`, the fields of the Romaji Settings window.
fn romaji_detail(raw: Option<&Value>) -> Option<Value> {
    let o = js::record(raw)?;
    let mut result = Object::new();
    if let Some(case) = o.get("caseStyle")
        && ["lower", "capital", "upper"].iter().any(|c| is_string(Some(case), c))
    {
        result.insert("caseStyle", case.clone());
    }
    // Hepburn is the implicit base of the guide, so it is not kept there.
    let guide: Vec<Value> =
        romaji_styles(o.get("guideStyles")).filter(|s| *s != "hepburn").map(js::text).collect();
    if !guide.is_empty() {
        result.insert("guideStyles", Value::Array(guide));
    }
    let mut disabled: Vec<&str> = romaji_styles(o.get("disabledStyles")).collect();
    // One base system stays enabled.
    if disabled.contains(&"hepburn") {
        disabled.retain(|s| *s != "kunrei");
    }
    if !disabled.is_empty() {
        result.insert("disabledStyles", Value::Array(disabled.into_iter().map(js::text).collect()));
    }
    // Older configs name the line count `guideWordCount`.
    let line_count =
        |key: &str| js::number(o.get(key)).filter(|n| js::is_integer(*n) && (0.0..=3.0).contains(n));
    if let Some(count) = line_count("guideLineCount").or_else(|| line_count("guideWordCount")) {
        result.insert("guideLineCount", js::num(count));
    }
    if let Some(enter) = js::boolean(o.get("lineEndEnter")) {
        result.insert("lineEndEnter", Value::Bool(enter));
    }
    if is_string(o.get("inputMethod"), "kana") {
        result.insert("inputMethod", js::text("kana"));
    }
    non_empty(result)
}

/// `config.weakSpot`: each field must be one of its options.
fn weak_spot_detail(raw: Option<&Value>) -> Option<Value> {
    let o = js::record(raw)?;
    let mut result = Object::new();
    for (key, options, word) in WEAK_SPOT_FIELDS {
        if let Some(value) = o.get(key) {
            let offered = js::number(Some(value)).is_some_and(|n| options.contains(&n))
                || word.is_some_and(|w| is_string(Some(value), w));
            if offered {
                result.insert(key, value.clone());
            }
        }
    }
    non_empty(result)
}

/// A typing test config with the fields its mode has.
pub(super) fn config(raw: Option<&Value>) -> Option<Value> {
    let o = js::record(raw)?;
    let boolean = |key: &str| js::boolean(o.get(key)).map(Value::Bool);
    let romaji_input = boolean("romajiInput");
    let romaji = romaji_detail(o.get("romaji"));
    let weak_spot_mode = boolean("weakSpotTrainingMode");
    let weak_spot = weak_spot_detail(o.get("weakSpot"));
    let mode = js::string(o.get("mode"))?.as_str()?;
    let mode_value = Some(js::text(mode));
    let result = match mode {
        "words" | "time" => {
            let length_key = if mode == "words" { "wordCount" } else { "duration" };
            let length = finite_positive_int(o.get(length_key))?;
            js::object([
                ("mode", mode_value),
                (length_key, Some(js::num(length))),
                ("punctuation", Some(boolean("punctuation")?)),
                ("numbers", Some(boolean("numbers")?)),
                ("weakSpotTrainingMode", weak_spot_mode),
                ("romajiInput", romaji_input),
                ("romaji", romaji),
                ("weakSpot", weak_spot),
            ])
        }
        "quote" => {
            let length = o
                .get("quoteLength")
                .filter(|v| ["short", "medium", "long", "all"].iter().any(|l| is_string(Some(v), l)))?;
            js::object([("mode", mode_value), ("quoteLength", Some(length.clone()))])
        }
        "fileImport" => js::object([
            ("mode", mode_value),
            ("textId", Some(non_empty_string(o.get("textId"))?)),
            ("romajiInput", romaji_input),
            ("romaji", romaji),
        ]),
        "tatoeba" => {
            let language = non_empty_string(o.get("language"))?;
            let pattern = if is_string(o.get("pattern"), "time") { "time" } else { "lines" };
            let number =
                |key: &str, default: f64| Some(js::num(finite_positive_int(o.get(key)).unwrap_or(default)));
            js::object([
                ("mode", mode_value),
                ("language", Some(language)),
                ("pattern", Some(js::text(pattern))),
                ("lineCount", number("lineCount", 5.0)),
                ("duration", number("duration", 30.0)),
                ("romajiInput", romaji_input),
                ("romaji", romaji),
            ])
        }
        _ => return None,
    };
    Some(Value::Object(result))
}

/// Whether `config`'s mode is one whose config is restored on leaving an
/// imported or Tatoeba text.
pub(super) fn monkeytype_config(raw: Option<&Value>) -> Option<Value> {
    config(raw)
        .filter(|c| ["words", "time", "quote"].iter().any(|m| is_string(js::property(Some(c), "mode"), m)))
}

/// A paused run. The counts of keystrokes are kept all together or not at
/// all.
pub(super) fn memory(raw: Option<&Value>) -> Option<Value> {
    let o = js::record(raw)?;
    let text_id = non_empty_string(o.get("textId"))?;
    let index = finite(o.get("currentWordIndex")).filter(|n| *n >= 0.0)?;
    let input = js::string(o.get("currentInput"))?.clone();
    let correct = js::number(o.get("correctChars"))?;
    let incorrect = js::number(o.get("incorrectChars"))?;
    let elapsed = finite(o.get("elapsedMs")).filter(|n| *n >= 0.0)?;
    let results = js::array(o.get("wordResults"))?;
    let is_word = |w: &Value| {
        let get = |key: &str| js::property(Some(w), key);
        js::string(get("word")).is_some()
            && js::string(get("typed")).is_some()
            && js::boolean(get("correct")).is_some()
    };
    if !results.iter().all(is_word) {
        return None;
    }
    let history = js::array(o.get("wpmHistory"))
        .into_iter()
        .flatten()
        .filter(|n| matches!(n, Value::Number(_)))
        .cloned()
        .collect();
    let counts = non_neg_int(o.get("totalKeystrokes"))
        .zip(non_neg_int(o.get("confirmedChars")))
        .zip(js::boolean(o.get("kspcUncomputable")));
    let saved_at = js::string(o.get("savedAt"))
        .map_or_else(|| js::text("1970-01-01T00:00:00.000Z"), |s| Value::String(s.clone()));
    Some(Value::Object(js::object([
        ("textId", Some(text_id)),
        ("currentWordIndex", Some(js::num(index))),
        ("currentInput", Some(Value::String(input))),
        ("romajiKeystrokes", js::string(o.get("romajiKeystrokes")).cloned().map(Value::String)),
        ("wordResults", Some(Value::Array(results.clone()))),
        ("correctChars", Some(js::num(correct))),
        ("incorrectChars", Some(js::num(incorrect))),
        ("elapsedMs", Some(js::num(elapsed))),
        ("wpmHistory", Some(Value::Array(history))),
        ("totalKeystrokes", counts.map(|((total, _), _)| js::num(total))),
        ("confirmedChars", counts.map(|((_, confirmed), _)| js::num(confirmed))),
        ("kspcUncomputable", counts.map(|(_, uncomputable)| Value::Bool(uncomputable))),
        ("savedAt", Some(saved_at)),
    ])))
}

/// Whether `item` is a saved result at all.
fn is_result(item: &Object) -> bool {
    js::string(item.get("date")).is_some()
        && js::number(item.get("wpm")).is_some()
        && js::number(item.get("accuracy")).is_some()
}

fn mistakes(raw: Option<&Value>) -> Option<Value> {
    let o = js::record(raw)?;
    if !o.iter().all(|(_, v)| finite(Some(v)).is_some()) {
        return None;
    }
    non_empty(o.clone())
}

/// The snapshot of the training settings a run used, kept whole or not at
/// all.
fn weak_spot_snapshot(raw: Option<&Value>) -> Option<Value> {
    let o = js::record(raw)?;
    let mut result = Object::new();
    for (key, _, word) in WEAK_SPOT_FIELDS {
        let value = o
            .get(key)
            .filter(|v| finite(Some(v)).is_some() || word.is_some_and(|w| is_string(Some(v), w)))?;
        result.insert(key, value.clone());
    }
    Some(Value::Object(result))
}

/// `result` without its malformed optional fields.
fn sanitize_result(result: &Object) -> Object {
    let mut out = result.clone();
    let mut keep = |key: &str, value: Option<Value>| match value {
        Some(value) => {
            out.insert(key, value);
        }
        None => {
            out.remove(key);
        }
    };
    keep("mistakes", mistakes(result.get("mistakes")));

    let kspc = non_neg_int(result.get("kspcKeystrokes"))
        .zip(non_neg_int(result.get("kspcChars")).filter(|n| *n > 0.0));
    keep("kspcKeystrokes", kspc.map(|(k, _)| js::num(k)));
    keep("kspcChars", kspc.map(|(_, c)| js::num(c)));

    let hold = finite(result.get("holdSumMs"))
        .filter(|n| *n >= 0.0)
        .zip(non_neg_int(result.get("holdSamples")).filter(|n| *n > 0.0));
    keep("holdSumMs", hold.map(|(s, _)| js::num(s)));
    keep("holdSamples", hold.map(|(_, n)| js::num(n)));

    let errors = ["errorSubstitutions", "errorOmissions", "errorInsertions", "errorTargetChars"];
    let counts: Vec<f64> = errors.iter().filter_map(|key| non_neg_int(result.get(key))).collect();
    let complete = counts.len() == errors.len() && counts.last().is_some_and(|n| *n > 0.0);
    for (i, key) in errors.iter().enumerate() {
        keep(key, counts.get(i).filter(|_| complete).map(|&n| js::num(n)));
    }

    let training = js::boolean(result.get("weakSpotTrainingMode")) == Some(true);
    keep("weakSpotTrainingMode", training.then_some(Value::Bool(true)));
    let settings = weak_spot_snapshot(result.get("weakSpotSettings")).filter(|_| training);
    keep("weakSpotSettings", settings);
    out
}

/// The saved results of `raw`, without the entries that are not results.
pub(super) fn results(raw: Option<&Value>) -> Vec<Value> {
    js::array(raw)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|item| is_result(item))
        .map(|item| Value::Object(sanitize_result(item)))
        .collect()
}
