// SPDX-License-Identifier: GPL-2.0-or-later
//! Romaji input: the spelling matcher and the key handling built on it.

pub mod engine;
pub mod input;
mod tables;

pub use tables::{BASE_STYLES, KANA_TABLE, PUNCTUATION_TABLE, SPELLING_STYLES};
