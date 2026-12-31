// SPDX-License-Identifier: GPL-2.0-or-later
//! The rules of the stored typing test configs, `typingTestConfig` and
//! `typingTestMonkeytypeConfig` (`src/shared/typing-test-config-rules.ts`).
//! The app rebuilds a config from the keys it knows and leaves a key out to
//! clear it, so these rules tell a cleared key from one it could not read.

use pipette_js_json::Value;

use super::rule::Rule;
use crate::js;

pub(crate) const ROMAJI_STYLES: [&str; 13] =
    ["hepburn", "kunrei", "c", "q", "digraph", "xSmall", "lSmall", "w", "v", "f", "ye", "xn", "nApos"];
pub(crate) const ROMAJI_CASE_STYLES: [&str; 3] = ["lower", "capital", "upper"];

/// The options of each Weak Spot Training field, in field order. A string
/// option is the field's "no limit" value.
pub(crate) const WEAK_SPOT_FIELDS: [(&str, &[f64], Option<&str>); 8] = [
    ("missThreshold", &[1.0, 2.0, 3.0, 5.0, 10.0], None),
    ("slownessRatio", &[1.2, 1.5, 2.0, 2.5, 3.0], None),
    ("stallRate", &[0.1, 0.2, 0.3, 0.4, 0.5], None),
    ("stallMultiple", &[1.5, 2.0, 2.5, 3.0, 4.0], None),
    ("minTimingSamples", &[5.0, 10.0, 15.0, 25.0, 50.0], None),
    ("missWindow", &[10.0, 25.0, 50.0, 100.0], Some("all")),
    ("decayHalfLifeDays", &[7.0, 14.0, 30.0], Some("none")),
    ("biasRatio", &[0.2, 0.4, 0.6, 0.8, 1.0], None),
];

/// Whether `value` is one of the options of the Weak Spot field `name`.
pub(crate) fn weak_spot_offers(name: &str, value: &Value) -> bool {
    WEAK_SPOT_FIELDS.iter().any(|&(field, options, word)| {
        field == name
            && (js::number(Some(value)).is_some_and(|n| options.contains(&n))
                || word.is_some_and(|w| is_one_of(value, &[w])))
    })
}

fn is_one_of(value: &Value, options: &[&str]) -> bool {
    js::string(Some(value)).and_then(|s| s.as_str()).is_some_and(|s| options.contains(&s))
}

fn anything(_: &Value) -> bool {
    true
}

fn boolean(value: &Value) -> bool {
    matches!(value, Value::Bool(_))
}

fn romaji_style(value: &Value) -> bool {
    is_one_of(value, &ROMAJI_STYLES)
}

use Rule::{Field, List, Section};

const ROMAJI: &[(&str, Rule)] = &[
    ("caseStyle", Field(|v| is_one_of(v, &ROMAJI_CASE_STYLES))),
    ("guideStyles", List(romaji_style)),
    ("disabledStyles", List(romaji_style)),
    (
        "guideLineCount",
        Field(|v| js::number(Some(v)).is_some_and(|n| js::is_integer(n) && (0.0..=3.0).contains(&n))),
    ),
    ("lineEndEnter", Field(boolean)),
    ("inputMethod", Field(|v| is_one_of(v, &["romaji", "kana"]))),
    // Names older configs use. The app reads the first where `guideLineCount`
    // is missing, so clearing that has to clear it too.
    ("guideWordCount", Field(anything)),
    ("fontSize", Field(anything)),
];

const WEAK_SPOT: &[(&str, Rule)] = &[
    ("missThreshold", Field(|v| weak_spot_offers("missThreshold", v))),
    ("slownessRatio", Field(|v| weak_spot_offers("slownessRatio", v))),
    ("stallRate", Field(|v| weak_spot_offers("stallRate", v))),
    ("stallMultiple", Field(|v| weak_spot_offers("stallMultiple", v))),
    ("minTimingSamples", Field(|v| weak_spot_offers("minTimingSamples", v))),
    ("missWindow", Field(|v| weak_spot_offers("missWindow", v))),
    ("decayHalfLifeDays", Field(|v| weak_spot_offers("decayHalfLifeDays", v))),
    ("biasRatio", Field(|v| weak_spot_offers("biasRatio", v))),
];

/// Every key of any mode's config. An invalid value the rules let through
/// makes the app refuse the whole config, so the next one replaces it.
pub(super) const CONFIG: &[(&str, Rule)] = &[
    ("mode", Field(anything)),
    ("wordCount", Field(anything)),
    ("duration", Field(anything)),
    ("punctuation", Field(anything)),
    ("numbers", Field(anything)),
    ("quoteLength", Field(anything)),
    ("textId", Field(anything)),
    ("language", Field(anything)),
    ("pattern", Field(anything)),
    ("lineCount", Field(anything)),
    ("weakSpotTrainingMode", Field(boolean)),
    ("romajiInput", Field(boolean)),
    ("romaji", Section(ROMAJI)),
    ("weakSpot", Section(WEAK_SPOT)),
];
