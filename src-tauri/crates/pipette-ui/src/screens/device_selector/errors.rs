// SPDX-License-Identifier: GPL-2.0-or-later
//! The errors of the session on the device list, and the boxes over the tabs
//! that close by themselves (DismissibleError.tsx).

use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, TestSupportExt as _, div,
};
use pipette_session::ConnectionError;

use super::DeviceSelector;
use crate::assets::IconName;
use crate::components::{ERROR_DISMISS, IconButton, IconButtonTone};
use crate::i18n::Translate as _;
use crate::metrics::{ICON_SM, LINE_SM, RADIUS_LG, TEXT_SM, space};
use crate::state::app_state;
use crate::theme::{ActivePalette as _, color::with_alpha};

/// Where an error of the session is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ErrorPlace {
    /// Over the tabs, about the file.
    File,
    /// Over the tabs, about the device.
    Device,
    /// Under the list.
    Warning,
}

pub(super) fn place_of(error: ConnectionError) -> Option<ErrorPlace> {
    Some(match error {
        ConnectionError::DeviceListFailed | ConnectionError::DeviceOpenFailed => ErrorPlace::Device,
        ConnectionError::NotVialCompatible | ConnectionError::DeviceLoadFailed => ErrorPlace::Warning,
        ConnectionError::SideloadInvalidDefinition
        | ConnectionError::SideloadFailed
        | ConnectionError::LoadFailed
        | ConnectionError::VilV1NotSupported => ErrorPlace::File,
        ConnectionError::Busy | ConnectionError::Cancelled => return None,
    })
}

/// A message that leaves by itself.
#[derive(Default)]
pub(super) struct Dismissal {
    message: Option<SharedString>,
    _timer: Option<Task<()>>,
}

impl DeviceSelector {
    /// An error box over the tabs that closes by itself.
    pub(super) fn error_box(
        &mut self,
        id: &'static str,
        place: ErrorPlace,
        message: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let timer = match place {
            ErrorPlace::Device => &mut self.dismiss_device,
            _ => &mut self.dismiss_file,
        };
        if timer.message != message {
            timer.message = message.clone();
            timer._timer = message.is_some().then(|| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(ERROR_DISMISS).await;
                    let _ = this.update(cx, |this, cx| this.dismiss(place, cx));
                })
            });
        }
        let message = message?;
        let palette = cx.palette();
        let close =
            IconButton::new(ElementId::Name(format!("{id}-close").into()), IconName::X, cx.t("common.close"))
                .size(ICON_SM)
                .tone(IconButtonTone::Danger)
                .on_click(cx.listener(move |this, _, _, cx| this.dismiss(place, cx)));
        Some(
            div()
                .id(id)
                .test_support()
                .role(Role::Alert)
                .aria_label(message.clone())
                .mb(space(4.))
                .p(space(3.))
                .rounded(RADIUS_LG)
                .bg(with_alpha(palette.danger, 0.1))
                .text_color(palette.danger)
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .flex()
                .items_start()
                .justify_between()
                .gap(space(2.))
                .child(div().flex_1().min_w_0().child(message))
                .child(close)
                .into_any_element(),
        )
    }

    pub(super) fn dismiss(&mut self, place: ErrorPlace, cx: &mut Context<Self>) {
        if place == ErrorPlace::File {
            self.file_error = None;
        }
        let session = app_state(cx).session.read(cx);
        if session.snapshot().error.and_then(place_of) == Some(place) {
            session.handle().clear_error();
        }
        cx.notify();
    }
}
