// SPDX-License-Identifier: GPL-2.0-or-later
//! One Lucide icon.

use std::time::Duration;

use gpui_kit::{
    App, IntoElement, Rems, RenderOnce, Rgba, SharedString, Styled as _, TimedTransformation, Transformation,
    Window, percentage, prelude::*, svg,
};

use crate::assets::IconName;
use crate::metrics::ICON_MD;

/// One turn of a spinner.
const TURN: Duration = Duration::from_secs(1);

/// An icon, drawn in one colour.
#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: Rems,
    color: Option<Rgba>,
    group_hover: Option<(SharedString, Rgba)>,
    spinning: bool,
}

impl Icon {
    pub fn new(name: IconName) -> Self {
        Self { name, size: ICON_MD, color: None, group_hover: None, spinning: false }
    }

    pub fn size(mut self, size: Rems) -> Self {
        self.size = size;
        self
    }

    /// Without it the icon takes the surrounding text colour.
    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }

    /// The colour while the pointer is on the element of the group `group`.
    pub fn group_hover_color(mut self, group: impl Into<SharedString>, color: Rgba) -> Self {
        self.group_hover = Some((group.into(), color));
        self
    }

    /// Turns the icon once a second. The turn is applied as the frame is
    /// presented: no view renders again for it.
    pub fn spinning(mut self) -> Self {
        self.spinning = true;
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let color = self.color.map_or_else(|| window.text_style().color, Into::into);
        svg()
            .path(self.name.path())
            .size(self.size)
            .flex_shrink_0()
            .text_color(color)
            .when_some(self.group_hover, |this, (group, color)| {
                this.group_hover(group, |style| style.text_color(color))
            })
            .when(self.spinning, |this| {
                this.with_timed_transformation(
                    TimedTransformation::new(TURN)
                        .from(Transformation::rotate(percentage(0.)))
                        .to(Transformation::rotate(percentage(1.))),
                )
            })
    }
}
