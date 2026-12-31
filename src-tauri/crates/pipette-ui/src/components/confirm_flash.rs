// SPDX-License-Identifier: GPL-2.0-or-later
//! The frame that lights once around a box whose name was changed
//! (`.confirm-flash`).

use std::time::{Duration, Instant};

use gpui_kit::{
    Animation, AnimationExt as _, App, InteractiveElement as _, IntoElement, Rems, Styled as _,
    TestSupportExt as _, div, ease_out_quint,
};

use super::RemStyled as _;
use crate::metrics::rem;
use crate::theme::ActivePalette as _;

/// How long the frame shows.
const LASTS: Duration = Duration::from_millis(1200);

/// The box last marked, if any.
pub(crate) struct Confirmed<K> {
    last: Option<(K, Instant)>,
    /// Tells one flash from the one before.
    count: u64,
}

impl<K> Default for Confirmed<K> {
    fn default() -> Self {
        Self { last: None, count: 0 }
    }
}

impl<K: PartialEq> Confirmed<K> {
    pub(crate) fn mark(&mut self, key: K, cx: &App) {
        self.count += 1;
        self.last = Some((key, cx.background_executor().now()));
    }

    /// The frame to lay over `key`'s box, which must be `relative`, while it
    /// lights.
    pub(crate) fn frame(&self, key: &K, radius: Rems, cx: &App) -> Option<impl IntoElement + use<K>> {
        let (of, at) = self.last.as_ref()?;
        let lit = of == key && cx.background_executor().now().saturating_duration_since(*at) < LASTS;
        let accent = cx.palette().accent;
        lit.then(|| {
            div()
                .id("confirm-flash")
                .test_support()
                .absolute()
                .top(rem(-1.))
                .right(rem(-1.))
                .bottom(rem(-1.))
                .left(rem(-1.))
                .rounded(radius)
                .border_rem(1.)
                .border_color(accent)
                .with_animation(
                    ("confirm-flash", self.count),
                    Animation::new(LASTS).with_easing(ease_out_quint()),
                    |frame, delta| frame.opacity(1. - delta),
                )
        })
    }
}
