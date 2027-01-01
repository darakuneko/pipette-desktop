// SPDX-License-Identifier: GPL-2.0-or-later
//! Text with letter spacing (`tracking-*`), which GPUI has none of: a row of
//! one element for each character, spaced apart. For short, single-line
//! texts; it takes the font and colour of its parent.

use gpui_kit::{Div, ParentElement as _, Rems, SharedString, Styled as _, div};

pub(super) fn tracked(text: &str, spacing: Rems) -> Div {
    div().flex().gap(spacing).children(text.chars().map(|character| {
        // A space alone in an element would take no room.
        let character = if character == ' ' { '\u{a0}' } else { character };
        div().child(SharedString::from(character.to_string()))
    }))
}
