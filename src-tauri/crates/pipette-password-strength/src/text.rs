// SPDX-License-Identifier: GPL-2.0-or-later
//! UTF-16 text as JavaScript's strings and regular expressions treat it.

/// `text.toLowerCase()`: halves of a surrogate pair on their own stay.
pub fn lower(text: &[u16]) -> Vec<u16> {
    if text.iter().all(|unit| *unit < 0x80) {
        return text
            .iter()
            .map(|unit| if (0x41..=0x5a).contains(unit) { unit + 0x20 } else { *unit })
            .collect();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut Vec<u16>| {
        out.extend(run.to_lowercase().encode_utf16());
        run.clear();
    };
    for unit in char::decode_utf16(text.iter().copied()) {
        match unit {
            Ok(c) => run.push(c),
            Err(lone) => {
                flush(&mut run, &mut out);
                out.push(lone.unpaired_surrogate());
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// `text.slice(from, to)`, cut to the text.
pub fn slice(text: &[u16], from: usize, to: usize) -> &[u16] {
    let to = to.min(text.len());
    &text[from.min(to)..to]
}

/// `[A-Z\xbf-\xdf]`.
pub fn is_upper(unit: u16) -> bool {
    matches!(unit, 0x41..=0x5a | 0xbf..=0xdf)
}

/// `[a-z\xdf-\xff]`.
pub fn is_lower(unit: u16) -> bool {
    matches!(unit, 0x61..=0x7a | 0xdf..=0xff)
}

/// `[A-Za-z\xbf-\xdf]` without regard to case, which also takes the small
/// accented letters.
pub fn is_letter(unit: u16) -> bool {
    matches!(unit, 0x41..=0x5a | 0x61..=0x7a | 0xbf..=0xf6 | 0xf8..=0xfe)
}

pub fn is_digit(unit: u16) -> bool {
    (0x30..=0x39).contains(&unit)
}

/// The number a run of digits stands for.
pub fn number(digits: &[u16]) -> i64 {
    digits.iter().fold(0, |n, unit| n * 10 + i64::from(unit.wrapping_sub(0x30)))
}

/// What `.` of a regular expression does not take.
pub fn is_line_end(unit: u16) -> bool {
    matches!(unit, 0x0a | 0x0d | 0x2028 | 0x2029)
}

/// `\s`.
pub fn is_space(unit: u16) -> bool {
    matches!(
        unit,
        0x09..=0x0d | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff
    )
}

/// Whether `unit` is one of the ASCII characters of `set`.
pub fn is_one_of(unit: u16, set: &str) -> bool {
    set.bytes().any(|byte| u16::from(byte) == unit)
}
