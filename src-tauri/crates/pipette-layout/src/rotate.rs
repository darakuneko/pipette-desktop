// SPDX-License-Identifier: GPL-2.0-or-later

/// Rotates (px, py) by `angle` degrees around (cx, cy).
pub fn rotate_point(px: f64, py: f64, angle: f64, cx: f64, cy: f64) -> (f64, f64) {
    let rad = (angle * std::f64::consts::PI) / 180.0;
    let (sin, cos) = rad.sin_cos();
    let dx = px - cx;
    let dy = py - cy;
    (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
}
