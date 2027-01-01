// SPDX-License-Identifier: GPL-2.0-or-later
//! The notices across the window: the warnings of AppBanners.tsx and
//! SyncUpdateBanner.tsx, and the errors of DismissibleError.tsx, which close
//! by themselves.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, TestSupportExt as _, Window, div,
    prelude::*,
};

use super::{IconButton, IconButtonTone, RemStyled as _, child_id};
use crate::assets::IconName;
use crate::i18n::Translate as _;
use crate::metrics::{ICON_SM, LINE_SM, LINE_XS, TEXT_SM, TEXT_XS, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// How long an error stays.
pub const ERROR_DISMISS: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BannerTone {
    #[default]
    Warning,
    Danger,
    /// The smaller line under the editor for a failed operation.
    Error,
}

type DismissHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Banner {
    id: ElementId,
    tone: BannerTone,
    message: SharedString,
    children: Vec<AnyElement>,
    on_dismiss: Option<DismissHandler>,
    dismiss_after: Option<Duration>,
}

impl Banner {
    pub fn new(id: impl Into<ElementId>, tone: BannerTone, message: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            tone,
            message: message.into(),
            children: Vec::new(),
            on_dismiss: None,
            dismiss_after: None,
        }
    }

    /// Adds a close button, the `close` part ([`super::child_id`]).
    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }

    /// Dismisses by itself this long after the message appeared; see
    /// [`ERROR_DISMISS`].
    pub fn dismiss_after(mut self, after: Duration) -> Self {
        self.dismiss_after = Some(after);
        self
    }
}

/// Elements at the right end, before the close button.
impl ParentElement for Banner {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

struct Timer {
    message: SharedString,
    handler: DismissHandler,
    task: Option<Task<()>>,
}

impl RenderOnce for Banner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        if let (Some(after), Some(handler)) = (self.dismiss_after, self.on_dismiss.clone()) {
            let timer = window.use_keyed_state(child_id(&self.id, "timer"), cx, |_, _| Timer {
                message: SharedString::default(),
                handler: handler.clone(),
                task: None,
            });
            timer.update(cx, |timer, cx| {
                timer.handler = handler;
                // A new message starts the time again; a redraw does not.
                if timer.task.is_none() || timer.message != self.message {
                    timer.message = self.message.clone();
                    let window_handle = window.window_handle();
                    timer.task = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(after).await;
                        let Ok(handler) = this.update(cx, |this, _| this.handler.clone()) else {
                            return;
                        };
                        window_handle.update(cx, |_, window, cx| handler(window, cx)).ok();
                    }));
                }
            });
        }

        let (color, role) = match self.tone {
            BannerTone::Warning => (palette.warning, Role::Status),
            BannerTone::Danger => (palette.danger, Role::Status),
            BannerTone::Error => (palette.danger, Role::Alert),
        };
        let tone = self.tone;
        let close_id = child_id(&self.id, "close");
        let close_label = cx.t("common.close");
        let close_tone =
            if tone == BannerTone::Warning { IconButtonTone::Warning } else { IconButtonTone::Danger };
        let close = self.on_dismiss.map(|handler| {
            IconButton::new(close_id, IconName::X, close_label)
                .size(ICON_SM)
                .tone(close_tone)
                .on_click(move |_, window, cx| handler(window, cx))
        });
        let trailing = !self.children.is_empty() || close.is_some();

        div()
            .id(self.id)
            .test_support()
            .role(role)
            .aria_label(self.message.clone())
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(2.))
            .px(space(4.))
            .bg(with_alpha(color, 0.1))
            .text_color(color)
            .map(|this| {
                if tone == BannerTone::Error {
                    this.py(space(1.5)).items_start().text_size(TEXT_XS).line_height(LINE_XS)
                } else {
                    this.py(space(2.))
                        .border_bottom_rem(1.)
                        .border_color(with_alpha(color, 0.3))
                        .text_size(TEXT_SM)
                        .line_height(LINE_SM)
                }
            })
            .child(div().flex_1().min_w_0().child(self.message))
            .when(trailing, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(space(2.))
                        .children(self.children)
                        .children(close),
                )
            })
    }
}
