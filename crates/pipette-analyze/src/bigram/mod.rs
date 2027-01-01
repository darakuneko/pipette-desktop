// SPDX-License-Identifier: GPL-2.0-or-later
//! The Bigrams tab: key pairs and triples ranked by count and interval,
//! their finger pairs, hand-usage classes and word position, and the
//! key-pair matrix.

mod classes;
mod entry;
mod finger;
mod labels;
mod matrix;
mod view;

pub use classes::*;
pub use entry::*;
pub use finger::*;
pub use labels::*;
pub use matrix::*;
pub use view::*;
