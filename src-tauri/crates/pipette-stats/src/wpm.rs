// SPDX-License-Identifier: GPL-2.0-or-later
//! Words per minute: five keystrokes to a word, over active typing time.

use crate::EMPTY_STAT_VALUE;

pub fn compute_wpm(keystrokes: f64, active_ms: f64) -> f64 {
    if active_ms <= 0.0 || keystrokes <= 0.0 {
        return 0.0;
    }
    (keystrokes / 5.0) * 60_000.0 / active_ms
}

/// Whether a bucket or cell counts toward the peak and lowest WPM.
pub fn is_wpm_qualified(keystrokes: f64, active_ms: f64, wpm: f64, min_active_ms: f64) -> bool {
    active_ms >= min_active_ms && keystrokes > 0.0 && wpm > 0.0
}

/// One decimal place.
pub fn format_wpm(value: f64) -> String {
    if !value.is_finite() {
        return EMPTY_STAT_VALUE.to_owned();
    }
    crate::js::to_fixed(value, 1)
}
