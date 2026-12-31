// SPDX-License-Identifier: GPL-2.0-or-later
//! `toLocaleString()` and `toLocaleDateString()`.
//!
//! The web app calls both without a locale, so the webview's default, the
//! operating system's locale, decides the output whatever language the app
//! shows. [`Locale`] holds the formats of the common locales; any other
//! reads as `en-US`.

use crate::{LocalZone, js};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    EnUs,
    /// `en-US-u-va-posix`: the webview's locale under `C.UTF-8`, which
    /// groups no digits.
    EnUsPosix,
    EnGb,
    JaJp,
    ZhCn,
    KoKr,
    DeDe,
    FrFr,
    EsEs,
    ItIt,
    PtBr,
    RuRu,
}

struct NumberFormat {
    group: &'static str,
    decimal: &'static str,
    /// The fewest digits left of the first separator.
    min_grouping: usize,
}

impl Locale {
    /// The locale of a POSIX or BCP 47 tag (`ja_JP.UTF-8`, `ja-JP`, `ja`).
    pub fn from_tag(tag: &str) -> Self {
        // `C` and `POSIX` on their own read as `en-US`; with a character set
        // the webview keeps the POSIX form.
        if tag.starts_with("C.") {
            return Self::EnUsPosix;
        }
        let tag = tag.split(['.', '@']).next().unwrap_or("");
        let mut parts = tag.split(['-', '_']);
        let language = parts.next().unwrap_or("").to_ascii_lowercase();
        let region = parts.next_back().unwrap_or("").to_ascii_uppercase();
        match (language.as_str(), region.as_str()) {
            ("en", "GB") => Self::EnGb,
            ("ja", _) => Self::JaJp,
            ("zh", "CN") => Self::ZhCn,
            ("ko", _) => Self::KoKr,
            ("de", "" | "DE") => Self::DeDe,
            ("fr", "" | "FR") => Self::FrFr,
            ("es", "" | "ES") => Self::EsEs,
            ("it", "" | "IT") => Self::ItIt,
            ("pt", "BR") => Self::PtBr,
            ("ru", _) => Self::RuRu,
            _ => Self::EnUs,
        }
    }

    fn numbers(self) -> NumberFormat {
        let format = |group, decimal, min_grouping| NumberFormat { group, decimal, min_grouping };
        match self {
            Self::EnUs | Self::EnGb | Self::JaJp | Self::ZhCn | Self::KoKr => format(",", ".", 1),
            Self::EnUsPosix => format("", ".", 1),
            Self::DeDe | Self::PtBr => format(".", ",", 1),
            Self::EsEs | Self::ItIt => format(".", ",", 2),
            Self::FrFr => format("\u{202f}", ",", 1),
            Self::RuRu => format("\u{a0}", ",", 1),
        }
    }
}

/// `n.toLocaleString()`: grouped digits and at most three decimals.
pub fn number(locale: Locale, n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_owned();
    }
    let sign = if n.is_sign_negative() { "-" } else { "" };
    if n.is_infinite() {
        return format!("{sign}∞");
    }
    let (integer, fraction) = round_to_three(n.abs());
    let format = locale.numbers();
    let mut out = String::from(sign);
    let grouped = integer.len() >= 3 + format.min_grouping;
    for (i, digit) in integer.chars().enumerate() {
        if grouped && i > 0 && (integer.len() - i) % 3 == 0 {
            out.push_str(format.group);
        }
        out.push(digit);
    }
    if !fraction.is_empty() {
        out.push_str(format.decimal);
        out.push_str(&fraction);
    }
    out
}

/// The digits of `n` (not negative) before and after the point, rounded to
/// three decimals on its shortest decimal form, halves up.
fn round_to_three(n: f64) -> (String, String) {
    // `Display` writes the shortest digits that read back as `n`, never in
    // exponential form.
    let text = format!("{n}");
    let (integer, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut digits: Vec<u8> = integer.bytes().chain(fraction.bytes().chain(*b"000").take(3)).collect();
    if fraction.as_bytes().get(3).is_some_and(|&d| d >= b'5') {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let at = digits.len() - 3;
    let ascii = |d: &[u8]| d.iter().map(|&b| char::from(b)).collect::<String>();
    let fraction = ascii(&digits[at..]);
    (ascii(&digits[..at]), fraction.trim_end_matches('0').to_owned())
}

/// `Math.round(n).toLocaleString()`.
pub fn rounded(locale: Locale, n: f64) -> String {
    number(locale, js::round(n))
}

/// `new Date(ms).toLocaleDateString()`.
pub fn date(locale: Locale, zone: &LocalZone, ms: f64) -> String {
    let Some(p) = zone.parts(ms) else { return "Invalid Date".to_owned() };
    let (y, m, d) = (p.year, p.month, p.day);
    match locale {
        Locale::EnUs | Locale::EnUsPosix => format!("{m}/{d}/{y}"),
        Locale::EnGb | Locale::FrFr | Locale::ItIt | Locale::PtBr => format!("{d:02}/{m:02}/{y}"),
        Locale::JaJp | Locale::ZhCn => format!("{y}/{m}/{d}"),
        Locale::KoKr => format!("{y}. {m}. {d}."),
        Locale::DeDe => format!("{d}.{m}.{y}"),
        Locale::EsEs => format!("{d}/{m}/{y}"),
        Locale::RuRu => format!("{d:02}.{m:02}.{y}"),
    }
}
