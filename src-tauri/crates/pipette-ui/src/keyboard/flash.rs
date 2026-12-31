// SPDX-License-Identifier: GPL-2.0-or-later
//! The timing of the changed-key flash: the `key-flash` keyframes of
//! src/renderer/style.css.

use std::time::Duration;

/// The whole flash.
pub const FLASH_DURATION: Duration = Duration::from_millis(700);
/// How long it stays opaque before fading.
pub const FLASH_HOLD: Duration = Duration::from_millis(500);

/// CSS `ease-out`, `cubic-bezier(0, 0, 0.58, 1)`, at `x` from 0 to 1.
fn ease_out(x: f32) -> f32 {
    let bezier = |p1: f32, p2: f32, t: f32| {
        let u = 1. - t;
        3. * u * u * t * p1 + 3. * u * t * t * p2 + t * t * t
    };
    // Bisection for the curve parameter at x; the x curve only grows.
    let (mut low, mut high) = (0_f32, 1_f32);
    for _ in 0..20 {
        let mid = (low + high) / 2.;
        if bezier(0., 0.58, mid) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    bezier(0., 1., (low + high) / 2.)
}

/// The overlay's opacity `elapsed` after the change; `None` once it is over.
pub fn flash_opacity(elapsed: Duration) -> Option<f32> {
    if elapsed >= FLASH_DURATION {
        return None;
    }
    let Some(fading) = elapsed.checked_sub(FLASH_HOLD) else {
        return Some(1.);
    };
    Some(1. - ease_out(fading.as_secs_f32() / (FLASH_DURATION - FLASH_HOLD).as_secs_f32()))
}
