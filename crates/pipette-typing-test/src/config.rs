// SPDX-License-Identifier: GPL-2.0-or-later
//! The configuration of a test (`TypingTestConfig`) and the limits of the
//! display settings.

use pipette_js_json::{JsString, Value};

use crate::js;
use crate::value::{self, ObjectBuilder};

/// An enum with the string each variant has in JSON.
macro_rules! string_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal,)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vmeta])* $variant,)*
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant,)*];

            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)*
                }
            }

            pub fn parse(text: &str) -> Option<Self> {
                match text {
                    $($text => Some($name::$variant),)*
                    _ => None,
                }
            }
        }
    };
}
pub(crate) use string_enum;

string_enum!(QuoteLength {
    Short => "short",
    Medium => "medium",
    Long => "long",
    All => "all",
});

string_enum!(TatoebaPattern {
    Lines => "lines",
    Time => "time",
});

string_enum!(
    /// The case the romaji guide is shown in.
    RomajiCaseStyle {
        Lower => "lower",
        Capital => "capital",
        Upper => "upper",
    }
);

string_enum!(
    /// A family of alternate romaji spellings.
    RomajiStyle {
        Hepburn => "hepburn",
        Kunrei => "kunrei",
        C => "c",
        Q => "q",
        Digraph => "digraph",
        XSmall => "xSmall",
        LSmall => "lSmall",
        W => "w",
        V => "v",
        F => "f",
        Ye => "ye",
        Xn => "xn",
        NApos => "nApos",
    }
);

string_enum!(
    /// The engine that judges a kana pack's keys when it is on.
    InputMethod {
        Romaji => "romaji",
        Kana => "kana",
    }
);

/// The Romaji Settings of a config. An unset field means the default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RomajiDetailSettings {
    pub case_style: Option<RomajiCaseStyle>,
    pub guide_styles: Option<Vec<RomajiStyle>>,
    pub disabled_styles: Option<Vec<RomajiStyle>>,
    pub guide_line_count: Option<f64>,
    pub line_end_enter: Option<bool>,
    pub input_method: Option<InputMethod>,
}

impl RomajiDetailSettings {
    pub fn from_value(value: &Value) -> Self {
        let styles = |key| {
            value::get_array(value, key)
                .map(|items| items.iter().filter_map(Value::as_str).filter_map(RomajiStyle::parse).collect())
        };
        Self {
            case_style: value::get_str(value, "caseStyle").and_then(RomajiCaseStyle::parse),
            guide_styles: styles("guideStyles"),
            disabled_styles: styles("disabledStyles"),
            guide_line_count: value::get_f64(value, "guideLineCount"),
            line_end_enter: value::get_bool(value, "lineEndEnter"),
            input_method: value::get_str(value, "inputMethod").and_then(InputMethod::parse),
        }
    }

    pub fn to_value(&self) -> Value {
        let styles = |styles: &Option<Vec<RomajiStyle>>| {
            styles.as_ref().map(|s| Value::Array(s.iter().map(|s| Value::from(s.as_str())).collect()))
        };
        ObjectBuilder::new()
            .opt("caseStyle", self.case_style.map(|s| Value::from(s.as_str())))
            .opt("guideStyles", styles(&self.guide_styles))
            .opt("disabledStyles", styles(&self.disabled_styles))
            .opt_number("guideLineCount", self.guide_line_count)
            .opt("lineEndEnter", self.line_end_enter)
            .opt("inputMethod", self.input_method.map(|m| Value::from(m.as_str())))
            .build()
    }
}

/// How many of the newest results Weak Spot Training reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MissWindow {
    All,
    Rows(f64),
}

/// The half-life of a miss in days, or no decay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DecayHalfLife {
    None,
    Days(f64),
}

impl MissWindow {
    pub fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Number(n) => Some(MissWindow::Rows(*n)),
            _ => (value.as_str() == Some("all")).then_some(MissWindow::All),
        }
    }

    pub fn to_value(self) -> Value {
        match self {
            MissWindow::All => Value::from("all"),
            MissWindow::Rows(n) => Value::Number(n),
        }
    }
}

impl DecayHalfLife {
    pub fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Number(n) => Some(DecayHalfLife::Days(*n)),
            _ => (value.as_str() == Some("none")).then_some(DecayHalfLife::None),
        }
    }

    pub fn to_value(self) -> Value {
        match self {
            DecayHalfLife::None => Value::from("none"),
            DecayHalfLife::Days(n) => Value::Number(n),
        }
    }
}

/// The Weak Spot Settings of a config. An unset field means the default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WeakSpotDetailSettings {
    pub miss_threshold: Option<f64>,
    pub slowness_ratio: Option<f64>,
    pub stall_rate: Option<f64>,
    pub stall_multiple: Option<f64>,
    pub min_timing_samples: Option<f64>,
    pub miss_window: Option<MissWindow>,
    pub decay_half_life_days: Option<DecayHalfLife>,
    pub bias_ratio: Option<f64>,
}

impl WeakSpotDetailSettings {
    pub fn from_value(value: &Value) -> Self {
        Self {
            miss_threshold: value::get_f64(value, "missThreshold"),
            slowness_ratio: value::get_f64(value, "slownessRatio"),
            stall_rate: value::get_f64(value, "stallRate"),
            stall_multiple: value::get_f64(value, "stallMultiple"),
            min_timing_samples: value::get_f64(value, "minTimingSamples"),
            miss_window: value::get(value, "missWindow").and_then(MissWindow::from_value),
            decay_half_life_days: value::get(value, "decayHalfLifeDays").and_then(DecayHalfLife::from_value),
            bias_ratio: value::get_f64(value, "biasRatio"),
        }
    }

    pub fn to_value(&self) -> Value {
        ObjectBuilder::new()
            .opt_number("missThreshold", self.miss_threshold)
            .opt_number("slownessRatio", self.slowness_ratio)
            .opt_number("stallRate", self.stall_rate)
            .opt_number("stallMultiple", self.stall_multiple)
            .opt_number("minTimingSamples", self.min_timing_samples)
            .opt("missWindow", self.miss_window.map(MissWindow::to_value))
            .opt("decayHalfLifeDays", self.decay_half_life_days.map(DecayHalfLife::to_value))
            .opt_number("biasRatio", self.bias_ratio)
            .build()
    }
}

/// What a test plays, with the fields only that mode has.
#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    Words { word_count: f64 },
    Time { duration: f64 },
    Quote { quote_length: QuoteLength },
    FileImport { text_id: String },
    Tatoeba { language: String, pattern: TatoebaPattern, line_count: f64, duration: f64 },
}

impl Mode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Words { .. } => "words",
            Mode::Time { .. } => "time",
            Mode::Quote { .. } => "quote",
            Mode::FileImport { .. } => "fileImport",
            Mode::Tatoeba { .. } => "tatoeba",
        }
    }
}

/// A test configuration. `punctuation`, `numbers` and the weak spot fields
/// only count in words and time mode, and the romaji fields in every mode
/// but quote; the other modes leave them out of the JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct TypingTestConfig {
    pub mode: Mode,
    pub punctuation: bool,
    pub numbers: bool,
    pub weak_spot_training_mode: Option<bool>,
    pub weak_spot: Option<WeakSpotDetailSettings>,
    pub romaji_input: Option<bool>,
    pub romaji: Option<RomajiDetailSettings>,
}

impl Default for TypingTestConfig {
    /// The default config.
    fn default() -> Self {
        Self::new(Mode::Words { word_count: 30.0 })
    }
}

impl TypingTestConfig {
    /// A config with every toggle unset.
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            punctuation: false,
            numbers: false,
            weak_spot_training_mode: None,
            weak_spot: None,
            romaji_input: None,
            romaji: None,
        }
    }

    /// `hasWeakSpotFields`: words and time, the modes that sample words.
    pub fn has_weak_spot_fields(&self) -> bool {
        matches!(self.mode, Mode::Words { .. } | Mode::Time { .. })
    }

    pub fn is_time_bounded(&self) -> bool {
        match &self.mode {
            Mode::Time { .. } => true,
            Mode::Tatoeba { pattern, .. } => *pattern == TatoebaPattern::Time,
            _ => false,
        }
    }

    /// The seconds of a time-bounded run.
    pub fn run_duration_seconds(&self) -> Option<f64> {
        match &self.mode {
            Mode::Time { duration } => Some(*duration),
            Mode::Tatoeba { pattern: TatoebaPattern::Time, duration, .. } => Some(*duration),
            _ => None,
        }
    }

    pub fn is_weak_spot_training_active(&self) -> bool {
        self.has_weak_spot_fields() && self.weak_spot_training_mode == Some(true)
    }

    /// The config of a JSON value, or `None` when the mode is not one. The
    /// word and line counts are limited, so that a damaged settings file
    /// cannot ask for more words than there is memory for.
    pub fn from_value(value: &Value) -> Option<Self> {
        let number = |key| value::get_f64(value, key).unwrap_or(0.0);
        let text = |key| value::get_str(value, key).unwrap_or_default().to_owned();
        let count = |key, max: f64| number(key).clamp(0.0, max);
        let mode = match value::get_str(value, "mode")? {
            "words" => Mode::Words { word_count: count("wordCount", MAX_WORD_COUNT) },
            "time" => Mode::Time { duration: number("duration") },
            "quote" => Mode::Quote {
                quote_length: value::get_str(value, "quoteLength")
                    .and_then(QuoteLength::parse)
                    .unwrap_or(QuoteLength::All),
            },
            "fileImport" => Mode::FileImport { text_id: text("textId") },
            "tatoeba" => Mode::Tatoeba {
                language: text("language"),
                pattern: value::get_str(value, "pattern")
                    .and_then(TatoebaPattern::parse)
                    .unwrap_or(TatoebaPattern::Lines),
                line_count: count("lineCount", MAX_LINE_COUNT),
                duration: number("duration"),
            },
            _ => return None,
        };
        let mut config = Self::new(mode);
        if config.has_weak_spot_fields() {
            config.punctuation = value::get_bool(value, "punctuation").unwrap_or(false);
            config.numbers = value::get_bool(value, "numbers").unwrap_or(false);
            config.weak_spot_training_mode = value::get_bool(value, "weakSpotTrainingMode");
            config.weak_spot = value::get(value, "weakSpot").map(WeakSpotDetailSettings::from_value);
        }
        if !matches!(config.mode, Mode::Quote { .. }) {
            config.romaji_input = value::get_bool(value, "romajiInput");
            config.romaji = value::get(value, "romaji").map(RomajiDetailSettings::from_value);
        }
        Some(config)
    }

    pub fn to_value(&self) -> Value {
        let out = ObjectBuilder::new().set("mode", self.mode.as_str());
        let out = match &self.mode {
            Mode::Words { word_count } => out.number("wordCount", *word_count),
            Mode::Time { duration } => out.number("duration", *duration),
            Mode::Quote { quote_length } => out.set("quoteLength", quote_length.as_str()),
            Mode::FileImport { text_id } => out.set("textId", text_id.as_str()),
            Mode::Tatoeba { language, pattern, line_count, duration } => out
                .set("language", language.as_str())
                .set("pattern", pattern.as_str())
                .number("lineCount", *line_count)
                .number("duration", *duration),
        };
        let out = if self.has_weak_spot_fields() {
            out.set("punctuation", self.punctuation)
                .set("numbers", self.numbers)
                .opt("weakSpotTrainingMode", self.weak_spot_training_mode)
                .opt("weakSpot", self.weak_spot.as_ref().map(WeakSpotDetailSettings::to_value))
        } else {
            out
        };
        if matches!(self.mode, Mode::Quote { .. }) {
            return out.build();
        }
        out.opt("romajiInput", self.romaji_input)
            .opt("romaji", self.romaji.as_ref().map(RomajiDetailSettings::to_value))
            .build()
    }
}

/// A quote of the bundled list, or the shell an imported text or a tatoeba
/// batch is shown under.
#[derive(Debug, Clone, PartialEq)]
pub struct Quote {
    pub id: f64,
    pub text: JsString,
    pub source: JsString,
    pub length: f64,
}

impl Quote {
    /// The shell of the words of a text, as its source label.
    pub(crate) fn shell(words: &[JsString], source: JsString) -> Self {
        let text = js::join(words, " ");
        let length = js::len(&text) as f64;
        Self { id: 0.0, text, source, length }
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        Some(Self {
            id: value::get_f64(value, "id")?,
            text: value::get_string(value, "text")?,
            source: value::get_string(value, "source")?,
            length: value::get_f64(value, "length")?,
        })
    }

    pub fn to_value(&self) -> Value {
        ObjectBuilder::new()
            .number("id", self.id)
            .string("text", &self.text)
            .string("source", &self.source)
            .number("length", self.length)
            .build()
    }
}

pub const WORD_COUNT_OPTIONS: [u32; 4] = [15, 30, 60, 120];
pub const TIME_DURATION_OPTIONS: [u32; 4] = [15, 30, 60, 120];
pub const TATOEBA_LINE_OPTIONS: [u32; 4] = [5, 10, 20, 40];
pub const DEFAULT_LANGUAGE: &str = "english";
/// The most words and tatoeba sentences a config read from a file asks for:
/// more than any test needs, and few enough to build.
pub const MAX_WORD_COUNT: f64 = 10_000.0;
pub const MAX_LINE_COUNT: f64 = 1_000.0;

/// The word languages the romaji and kana engines type.
pub const ROMAJI_INPUT_LANGUAGES: [&str; 2] = ["japanese_hiragana", "japanese_katakana"];

pub const DISPLAY_LINES_MIN: f64 = 1.0;
pub const DISPLAY_LINES_MAX: f64 = 10.0;
pub const DEFAULT_DISPLAY_LINES: f64 = 4.0;
pub const FONT_SIZE_MIN: f64 = 14.0;
pub const FONT_SIZE_MAX: f64 = 48.0;
pub const FONT_SIZE_STEP: f64 = 2.0;
pub const DEFAULT_FONT_SIZE: f64 = 24.0;
/// The number of saved results that are kept.
pub const MAX_TYPING_TEST_RESULTS: usize = 500;

/// Every font size that can be picked.
pub fn font_options() -> impl Iterator<Item = f64> {
    let count = ((FONT_SIZE_MAX - FONT_SIZE_MIN) / FONT_SIZE_STEP) as usize + 1;
    (0..count).map(|i| FONT_SIZE_MIN + i as f64 * FONT_SIZE_STEP)
}

pub fn clamp_display_lines(n: f64) -> f64 {
    js::min(DISPLAY_LINES_MAX, js::max(DISPLAY_LINES_MIN, js::round(n)))
}

pub fn clamp_font_size(px: f64) -> f64 {
    let snapped = js::round(px / FONT_SIZE_STEP) * FONT_SIZE_STEP;
    js::min(FONT_SIZE_MAX, js::max(FONT_SIZE_MIN, snapped))
}
