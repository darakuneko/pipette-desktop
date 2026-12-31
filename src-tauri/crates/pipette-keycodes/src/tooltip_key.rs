// SPDX-License-Identifier: GPL-2.0-or-later
//! i18n keys of keycode tooltips. Language pack keys may hold only word
//! characters and `-`, so names like `LSFT_T(kc)` are rewritten.

/// The namespace of the keys.
pub const KEYCODE_TOOLTIP_NS: &str = "keycodeTooltip";

/// Turns each run of other than ASCII letters, digits and `_` into `_`, and
/// drops trailing `_` (`LSFT_T(kc)` to `LSFT_T_kc`).
pub fn sanitize_qmk_id_for_key(qmk_id: &str) -> String {
    let mut out = String::with_capacity(qmk_id.len());
    let mut in_run = false;
    for c in qmk_id.chars() {
        let word = c.is_ascii_alphanumeric() || c == '_';
        if word {
            out.push(c);
        } else if !in_run {
            out.push('_');
        }
        in_run = !word;
    }
    out.truncate(out.trim_end_matches('_').len());
    out
}

/// The key of a keycode's fixed tooltip text (`keycodeTooltip.KC_A`).
pub fn keycode_tooltip_key(qmk_id: &str) -> String {
    format!("{KEYCODE_TOOLTIP_NS}.{}", sanitize_qmk_id_for_key(qmk_id))
}
