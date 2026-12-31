// SPDX-License-Identifier: GPL-2.0-or-later
//! The gojuon initial of a name, for the Aozora catalog's author filter:
//! katakana, without dakuten, small kana as full size.

use unicode_normalization::UnicodeNormalization;

use crate::kana_script::to_katakana;

/// The rows of the grid and the kana of their columns.
pub const KANA_ROW_COLUMNS: [(char, &str); 10] = [
    ('ア', "アイウエオ"),
    ('カ', "カキクケコ"),
    ('サ', "サシスセソ"),
    ('タ', "タチツテト"),
    ('ナ', "ナニヌネノ"),
    ('ハ', "ハヒフヘホ"),
    ('マ', "マミムメモ"),
    ('ヤ', "ヤユヨ"),
    ('ラ', "ラリルレロ"),
    ('ワ', "ワ"),
];

/// The row header of a column kana.
pub fn kana_row_of(column: char) -> Option<char> {
    KANA_ROW_COLUMNS.iter().find(|(_, columns)| columns.contains(column)).map(|&(row, _)| row)
}

fn small_to_full(c: char) -> Option<char> {
    Some(match c {
        'ァ' => 'ア',
        'ィ' => 'イ',
        'ゥ' => 'ウ',
        'ェ' => 'エ',
        'ォ' => 'オ',
        'ヵ' => 'カ',
        'ヶ' => 'ケ',
        'ッ' => 'ツ',
        'ャ' => 'ヤ',
        'ュ' => 'ユ',
        'ョ' => 'ヨ',
        'ヮ' => 'ワ',
        _ => return None,
    })
}

/// The column kana of the first character that is not a space, `None` when
/// it is not on the grid.
pub fn normalize_kana_initial(text: &str) -> Option<char> {
    let first = text
        .chars()
        .find(|&c| !u16::try_from(u32::from(c)).is_ok_and(pipette_entry_store::is_js_whitespace))?;
    let katakana = to_katakana(first);
    let folded = small_to_full(katakana).or_else(|| std::iter::once(katakana).nfd().next())?;
    kana_row_of(folded).is_some().then_some(folded)
}
