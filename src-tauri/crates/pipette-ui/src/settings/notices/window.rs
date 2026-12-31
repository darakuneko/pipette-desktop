// SPDX-License-Identifier: GPL-2.0-or-later
//! The window of the notices not seen yet (NotificationModal.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{App, Context, EventEmitter, IntoElement, Render, Window, div};

use super::{ListStyle, Notice, notice_list, scrolling_body};
use crate::components::{Modal, ModalHeader, ModalHeaderStyle, ModalHeight};
use crate::i18n::Translate as _;
use crate::metrics::{MODAL_NOTIFY, space};
use crate::theme::ActivePalette as _;

/// The owner closes the window and remembers what it showed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeEvent {
    Close,
}

pub struct NoticeDialog {
    notices: Vec<Notice>,
}

impl EventEmitter<NoticeEvent> for NoticeDialog {}

impl NoticeDialog {
    pub fn new(notices: Vec<Notice>) -> Self {
        Self { notices }
    }
}

impl Render for NoticeDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = cx.t("notification.title");
        let entity = cx.entity();
        let close = move |_: &mut Window, cx: &mut App| {
            entity.update(cx, |_, cx| cx.emit(NoticeEvent::Close));
        };
        let header_close = close.clone();
        Modal::new("notification-modal", title.clone())
            .width(MODAL_NOTIFY)
            .height(ModalHeight::Content)
            .bg(cx.palette().surface_alt)
            .p(space(6.))
            .child(
                ModalHeader::new(title, "notification-modal-close", move |window, cx| {
                    header_close(window, cx)
                })
                .style(ModalHeaderStyle::Plain),
            )
            .child(scrolling_body("notification-list", window).child(
                div().flex().flex_col().gap(space(4.)).children(notice_list(
                    &self.notices,
                    ListStyle::Window,
                    cx,
                )),
            ))
            .on_close(close)
    }
}
