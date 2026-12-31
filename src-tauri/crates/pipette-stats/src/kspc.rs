// SPDX-License-Identifier: GPL-2.0-or-later
//! KSPC: keystrokes per confirmed character.

/// `keystrokes / chars`, `None` where the pair cannot make a ratio.
pub fn compute_kspc(keystrokes: f64, chars: f64) -> Option<f64> {
    if !keystrokes.is_finite() || !chars.is_finite() || keystrokes < 0.0 || chars <= 0.0 {
        return None;
    }
    Some(keystrokes / chars)
}

/// Two decimal places.
pub fn format_kspc(value: f64) -> String {
    crate::js::to_fixed(value, 2)
}
