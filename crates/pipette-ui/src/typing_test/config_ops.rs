// SPDX-License-Identifier: GPL-2.0-or-later
//! The configs the settings panel and its dialogs make
//! (TypingTestSettingsBar.tsx, RomajiSettingsModal.tsx,
//! WeakSpotSettingsModal.tsx).

use pipette_typing_test::config::{
    InputMethod, Mode, QuoteLength, RomajiCaseStyle, RomajiDetailSettings, RomajiStyle, TatoebaPattern,
    TypingTestConfig, WeakSpotDetailSettings,
};
use pipette_typing_test::romaji::BASE_STYLES;
use pipette_typing_test::romaji::input::{JapaneseInputMethod, carry_romaji_fields, is_romaji_input_enabled};
use pipette_typing_test::weak_spot::settings::prune_weak_spot_settings;

const DEFAULT_WORD_COUNT: f64 = 30.0;
const DEFAULT_DURATION: f64 = 30.0;
const DEFAULT_LINE_COUNT: f64 = 5.0;

/// The words, time and quote patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    Words,
    Time,
    Quote,
}

impl Pattern {
    pub const ALL: [Self; 3] = [Self::Words, Self::Time, Self::Quote];

    pub fn name(self) -> &'static str {
        match self {
            Self::Words => "words",
            Self::Time => "time",
            Self::Quote => "quote",
        }
    }

    pub fn of(config: &TypingTestConfig) -> Option<Self> {
        match config.mode {
            Mode::Words { .. } => Some(Self::Words),
            Mode::Time { .. } => Some(Self::Time),
            Mode::Quote { .. } => Some(Self::Quote),
            _ => None,
        }
    }
}

/// The toggles kept while a mode without them is chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct Toggles {
    punctuation: bool,
    numbers: bool,
    weak_spot_mode: bool,
    weak_spot: Option<WeakSpotDetailSettings>,
    romaji_input: bool,
    romaji: Option<RomajiDetailSettings>,
}

impl Default for Toggles {
    fn default() -> Self {
        Self {
            punctuation: false,
            numbers: false,
            weak_spot_mode: false,
            weak_spot: None,
            romaji_input: true,
            romaji: None,
        }
    }
}

impl Toggles {
    /// Takes over what `config` has of them.
    pub fn remember(&mut self, config: &TypingTestConfig) {
        if matches!(config.mode, Mode::Quote { .. }) {
            return;
        }
        self.romaji_input = is_romaji_input_enabled(config);
        self.romaji.clone_from(&config.romaji);
        if config.has_weak_spot_fields() {
            self.punctuation = config.punctuation;
            self.numbers = config.numbers;
            self.weak_spot_mode = config.weak_spot_training_mode == Some(true);
            self.weak_spot.clone_from(&config.weak_spot);
        }
    }

    /// The config of `pattern`, keeping the size of `current` where it is of
    /// that pattern.
    pub fn switch(&self, current: &TypingTestConfig, pattern: Pattern) -> TypingTestConfig {
        let mode = match (pattern, &current.mode) {
            (Pattern::Words, Mode::Words { word_count }) => Mode::Words { word_count: *word_count },
            (Pattern::Words, _) => Mode::Words { word_count: DEFAULT_WORD_COUNT },
            (Pattern::Time, Mode::Time { duration }) => Mode::Time { duration: *duration },
            (Pattern::Time, _) => Mode::Time { duration: DEFAULT_DURATION },
            (Pattern::Quote, Mode::Quote { quote_length }) => Mode::Quote { quote_length: *quote_length },
            (Pattern::Quote, _) => Mode::Quote { quote_length: QuoteLength::Medium },
        };
        let mut config = TypingTestConfig::new(mode);
        if pattern != Pattern::Quote {
            config.punctuation = self.punctuation;
            config.numbers = self.numbers;
            config.weak_spot_training_mode = Some(self.weak_spot_mode);
            config.weak_spot.clone_from(&self.weak_spot);
            config.romaji_input = Some(self.romaji_input);
            config.romaji.clone_from(&self.romaji);
        }
        config
    }
}

/// The config playing the imported text `text_id`.
pub fn import_config(current: &TypingTestConfig, text_id: &str) -> TypingTestConfig {
    let mut config = TypingTestConfig::new(Mode::FileImport { text_id: text_id.to_owned() });
    carry_romaji_fields(current, &mut config);
    config
}

/// The config playing the sentence pack `language`, with the pattern and
/// units of `current` where that plays sentences too.
pub fn tatoeba_config(current: &TypingTestConfig, language: &str) -> TypingTestConfig {
    let (pattern, line_count, duration) = match current.mode {
        Mode::Tatoeba { pattern, line_count, duration, .. } => (pattern, line_count, duration),
        _ => (TatoebaPattern::Lines, DEFAULT_LINE_COUNT, DEFAULT_DURATION),
    };
    let mode = Mode::Tatoeba { language: language.to_owned(), pattern, line_count, duration };
    let mut config = TypingTestConfig::new(mode);
    carry_romaji_fields(current, &mut config);
    config
}

/// Only what differs from the default is stored.
fn pruned(mut detail: RomajiDetailSettings) -> Option<RomajiDetailSettings> {
    detail.case_style = detail.case_style.filter(|s| *s != RomajiCaseStyle::Lower);
    detail.guide_styles = detail.guide_styles.filter(|s| !s.is_empty());
    detail.disabled_styles = detail.disabled_styles.filter(|s| !s.is_empty());
    detail.guide_line_count = detail.guide_line_count.filter(|n| *n != 1.0);
    detail.line_end_enter = detail.line_end_enter.filter(|on| !on);
    detail.input_method = detail.input_method.filter(|m| *m != InputMethod::Romaji);
    (detail != RomajiDetailSettings::default()).then_some(detail)
}

/// `config` with its romaji settings changed.
pub fn change_romaji(
    config: &TypingTestConfig,
    change: impl FnOnce(&mut RomajiDetailSettings),
) -> TypingTestConfig {
    let mut detail = config.romaji.clone().unwrap_or_default();
    change(&mut detail);
    TypingTestConfig { romaji: pruned(detail), ..config.clone() }
}

/// `config` typing Japanese with `method`.
pub fn input_method_config(config: &TypingTestConfig, method: JapaneseInputMethod) -> TypingTestConfig {
    let kana = (method == JapaneseInputMethod::Kana).then_some(InputMethod::Kana);
    let mut next = change_romaji(config, |detail| detail.input_method = kana);
    next.romaji_input = Some(method != JapaneseInputMethod::Direct);
    next
}

/// `styles` with `style` taken out or put in.
pub fn toggled(styles: Option<&[RomajiStyle]>, style: RomajiStyle) -> Vec<RomajiStyle> {
    let mut styles = styles.unwrap_or_default().to_vec();
    match styles.iter().position(|s| *s == style) {
        Some(at) => {
            styles.remove(at);
        }
        None => styles.push(style),
    }
    styles
}

/// The turned-off styles after a click on the base system `style`: with both
/// on only that one stays, an off one comes back, and the only one on stays.
pub fn base_clicked(disabled: Option<&[RomajiStyle]>, style: RomajiStyle) -> Option<Vec<RomajiStyle>> {
    let other = BASE_STYLES.into_iter().find(|s| *s != style)?;
    let mut styles = disabled.unwrap_or_default().to_vec();
    if let Some(at) = styles.iter().position(|s| *s == style) {
        styles.remove(at);
    } else if !styles.contains(&other) {
        styles.push(other);
    } else {
        return None;
    }
    Some(styles)
}

/// The guide styles with `base` as the base system it shows.
pub fn guide_base(guide: Option<&[RomajiStyle]>, base: RomajiStyle) -> Vec<RomajiStyle> {
    let mut styles: Vec<RomajiStyle> =
        guide.unwrap_or_default().iter().copied().filter(|s| *s != RomajiStyle::Kunrei).collect();
    if base == RomajiStyle::Kunrei {
        styles.push(RomajiStyle::Kunrei);
    }
    styles
}

/// `config` with a weak spot setting changed, `None` when nothing changes:
/// the same config would start a new run.
pub fn change_weak_spot(
    config: &TypingTestConfig,
    change: impl FnOnce(&mut WeakSpotDetailSettings),
) -> Option<TypingTestConfig> {
    if !config.has_weak_spot_fields() {
        return None;
    }
    let mut detail = config.weak_spot.clone().unwrap_or_default();
    change(&mut detail);
    let weak_spot = prune_weak_spot_settings(&detail);
    (weak_spot != config.weak_spot).then(|| TypingTestConfig { weak_spot, ..config.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> TypingTestConfig {
        let mut config = TypingTestConfig::new(Mode::Words { word_count: 60.0 });
        config.punctuation = true;
        config.romaji_input = Some(false);
        config
    }

    #[test]
    fn the_toggles_come_back_after_quote() {
        let mut toggles = Toggles::default();
        toggles.remember(&words());
        let quote = toggles.switch(&words(), Pattern::Quote);
        assert_eq!(quote, TypingTestConfig::new(Mode::Quote { quote_length: QuoteLength::Medium }));
        toggles.remember(&quote);
        let time = toggles.switch(&quote, Pattern::Time);
        assert_eq!(time.mode, Mode::Time { duration: 30.0 });
        assert!(time.punctuation);
        assert_eq!(time.romaji_input, Some(false));
        assert_eq!(toggles.switch(&words(), Pattern::Words).mode, words().mode);
    }

    #[test]
    fn a_romaji_setting_at_its_default_is_not_stored() {
        let config = change_romaji(&words(), |d| {
            d.case_style = Some(RomajiCaseStyle::Lower);
            d.guide_line_count = Some(1.0);
            d.line_end_enter = Some(true);
        });
        assert_eq!(config.romaji, None);
        let config = change_romaji(&words(), |d| d.line_end_enter = Some(false));
        assert_eq!(config.romaji.as_ref().and_then(|d| d.line_end_enter), Some(false));
        let kana = input_method_config(&config, JapaneseInputMethod::Kana);
        assert_eq!(kana.romaji_input, Some(true));
        let romaji = input_method_config(&kana, JapaneseInputMethod::Romaji);
        assert_eq!(romaji.romaji.as_ref().and_then(|d| d.input_method), None);
    }

    #[test]
    fn one_base_system_stays_on() {
        let (hepburn, kunrei) = (RomajiStyle::Hepburn, RomajiStyle::Kunrei);
        assert_eq!(base_clicked(None, kunrei), Some(vec![hepburn]));
        assert_eq!(base_clicked(Some(&[hepburn]), kunrei), None);
        assert_eq!(base_clicked(Some(&[hepburn]), hepburn), Some(Vec::new()));
        assert_eq!(guide_base(Some(&[kunrei, RomajiStyle::C]), hepburn), [RomajiStyle::C]);
    }

    #[test]
    fn an_imported_text_and_a_sentence_pack_keep_the_japanese_input() {
        let import = import_config(&words(), "t");
        assert_eq!(import.romaji_input, Some(false));
        let tatoeba = tatoeba_config(&import, "jpn");
        let mode = Mode::Tatoeba {
            language: "jpn".into(),
            pattern: TatoebaPattern::Lines,
            line_count: 5.0,
            duration: 30.0,
        };
        assert_eq!((tatoeba.mode, tatoeba.romaji_input), (mode, Some(false)));
    }

    #[test]
    fn the_same_weak_spot_value_changes_nothing() {
        assert_eq!(change_weak_spot(&words(), |_| {}), None);
        assert!(change_weak_spot(&words(), |d| d.bias_ratio = Some(1.0)).is_some());
    }
}
