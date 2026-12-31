// SPDX-License-Identifier: GPL-2.0-or-later
//! How strong a new sync password is. The user interface offers to save one
//! from a score of 4; the sync itself takes any. The rating takes long enough,
//! the first time most of all, to leave the main thread
//! ([`Services::rate_password`](crate::Services::rate_password)).

pub use pipette_password_strength::{PasswordStrength, password_strength};
