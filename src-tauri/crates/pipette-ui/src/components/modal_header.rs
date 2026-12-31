// SPDX-License-Identifier: GPL-2.0-or-later
//! A modal's title row with its close button (ModalCloseButton.tsx).

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ElementId, FocusHandle, FontWeight, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div,
};

use super::{IconButton, RemStyled as _};
use crate::assets::IconName;
use crate::i18n::Translate as _;
use crate::metrics::{ICON_LG, LINE_BASE, LINE_LG, TEXT_BASE, TEXT_LG, space};
use crate::theme::ActivePalette as _;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModalHeaderStyle {
    /// Above a tab bar: the settings modal.
    #[default]
    Tabbed,
    /// Over a border: the pack modals.
    Divided,
    /// Inside a padded panel: confirmation dialogs.
    Plain,
}

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ModalHeader {
    title: SharedString,
    close_id: ElementId,
    close_focus: Option<FocusHandle>,
    style: ModalHeaderStyle,
    closable: bool,
    on_close: CloseHandler,
}

impl ModalHeader {
    pub fn new(
        title: impl Into<SharedString>,
        close_id: impl Into<ElementId>,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            close_id: close_id.into(),
            close_focus: None,
            style: ModalHeaderStyle::default(),
            closable: true,
            on_close: Rc::new(on_close),
        }
    }

    pub fn style(mut self, style: ModalHeaderStyle) -> Self {
        self.style = style;
        self
    }

    /// Leaves the close button out, while the modal must stay open.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// The close button's focus handle, for a modal that starts the focus
    /// there ([`super::Modal::initial_focus`]).
    pub fn close_focus(mut self, focus: &FocusHandle) -> Self {
        self.close_focus = Some(focus.clone());
        self
    }
}

impl RenderOnce for ModalHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let on_close = self.on_close;
        let mut close = IconButton::new(self.close_id, IconName::X, cx.t("common.close"))
            .size(ICON_LG)
            .on_click(move |_, window, cx| on_close(window, cx));
        if let Some(focus) = &self.close_focus {
            close = close.track_focus(focus);
        }
        let title = div().min_w_0().truncate().text_color(palette.content).child(self.title);
        let row = div().flex().flex_shrink_0().items_center().justify_between().gap(space(2.));
        match self.style {
            ModalHeaderStyle::Tabbed => row
                .px(space(5.))
                .pt(space(4.))
                .child(title.text_size(TEXT_LG).line_height(LINE_LG).font_weight(FontWeight::BOLD)),
            ModalHeaderStyle::Divided => {
                row.px(space(4.)).py(space(3.)).border_bottom_rem(1.).border_color(palette.edge).child(
                    title.text_size(TEXT_BASE).line_height(LINE_BASE).font_weight(FontWeight::SEMIBOLD),
                )
            }
            ModalHeaderStyle::Plain => row
                .mb(space(4.))
                .child(title.text_size(TEXT_LG).line_height(LINE_LG).font_weight(FontWeight::SEMIBOLD)),
        }
        .when(self.closable, |row| row.child(close))
    }
}
