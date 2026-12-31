// SPDX-License-Identifier: GPL-2.0-or-later
//! The index tabs beside the keymap while a Key Label pack simulates a
//! rewrite, and the pack tab's Apply button (KeymapPackTabs.tsx). Which tab
//! is chosen: [`super::pack_state::PackTabState`].

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, FontWeight, IntoElement, RenderOnce, Role, SharedString, TestSupportExt as _, Window, div,
};

use super::pack_state::PackTab;
use super::vertical_text::vertical_text;
use crate::components::{Button, ButtonVariant, RemStyled as _};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS_MD, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

type ApplyHandler = Rc<dyn Fn(&mut Window, &mut App)>;
type ChangeHandler = Rc<dyn Fn(PackTab, &mut Window, &mut App)>;

/// Put to the right of the keymap pane, over its border.
#[derive(IntoElement)]
pub struct KeymapPackTabs {
    active: PackTab,
    pack_name: SharedString,
    on_change: Option<ChangeHandler>,
}

impl KeymapPackTabs {
    pub fn new(active: PackTab, pack_name: impl Into<SharedString>) -> Self {
        Self { active, pack_name: pack_name.into(), on_change: None }
    }

    pub fn on_change(mut self, handler: impl Fn(PackTab, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for KeymapPackTabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let base = cx.t("keyLabels.qwertyDefaultShort");
        let tabs = [
            ("keymap-pack-tab-base", PackTab::Base, base),
            ("keymap-pack-tab-simulation", PackTab::Pack, self.pack_name.clone()),
        ];
        let buttons: Vec<_> = tabs
            .into_iter()
            .map(|(id, tab, label)| {
                let active = self.active == tab;
                let content = palette.content;
                let on_change = self.on_change.clone();
                let accent = palette.accent;
                // The label is shaped in the button's text style.
                let text = window.with_text_style(
                    Some(gpui_kit::TextStyleRefinement {
                        font_size: Some(TEXT_XS.into()),
                        line_height: Some(LINE_XS.into()),
                        font_weight: Some(FontWeight::MEDIUM),
                        ..Default::default()
                    }),
                    |window| vertical_text(label.clone(), window, cx),
                );
                div()
                    .id(id)
                    .role(Role::Tab)
                    .aria_label(label.clone())
                    .aria_selected(active)
                    .tab_index(0)
                    .cursor_pointer()
                    .flex()
                    .w(space(7.))
                    // Over the pane's own border, so that there is one line.
                    .ml(rem(-2.))
                    .items_center()
                    .justify_center()
                    .px(space(1.))
                    .py(space(2.))
                    .rounded_tr(RADIUS_MD)
                    .rounded_br(RADIUS_MD)
                    .border_top_rem(2.)
                    .border_bottom_rem(2.)
                    .border_r(rem(2.))
                    .border_color(palette.edge_subtle)
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .font_weight(FontWeight::MEDIUM)
                    .map(|this| {
                        if active {
                            this.bg(palette.surface_alt).text_color(accent)
                        } else {
                            this.bg(palette.surface_dim)
                                .text_color(palette.content_secondary)
                                .hover(move |style| style.text_color(content))
                        }
                    })
                    .focus(|style| style.border_color(accent))
                    .child(text)
                    .on_click(move |_, window, cx| {
                        if let Some(on_change) = &on_change {
                            on_change(tab, window, cx);
                        }
                    })
                    .test_support()
            })
            .collect();
        div()
            .id("keymap-pack-tabs")
            .test_support()
            .role(Role::TabList)
            .aria_label(cx.t("keyLabels.keymapApply.tabsLabel"))
            .flex()
            .flex_col()
            .flex_none()
            .items_start()
            .w(space(7.))
            // Below the pane's round corner.
            .pt(space(3.))
            .children(buttons)
    }
}

/// The Apply button of the simulation tab, with the note of a partial failure.
#[derive(IntoElement)]
pub struct KeymapPackApplyButton {
    busy: bool,
    failed: bool,
    on_apply: ApplyHandler,
}

impl KeymapPackApplyButton {
    pub fn new(on_apply: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { busy: false, failed: false, on_apply: Rc::new(on_apply) }
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn failed(mut self, failed: bool) -> Self {
        self.failed = failed;
        self
    }
}

impl RenderOnce for KeymapPackApplyButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let danger = cx.palette().danger;
        let error = self.failed.then(|| {
            let text = cx.t("keyLabels.keymapApply.errorPartial");
            div()
                .id("keymap-apply-error")
                .test_support()
                .role(Role::Status)
                .aria_label(text.clone())
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(danger)
                .child(text)
        });
        let on_apply = self.on_apply;
        div()
            .flex()
            .items_center()
            .gap(space(2.))
            .child(
                Button::new("keymap-pack-apply-button", cx.t("common.apply"))
                    .variant(ButtonVariant::PrimaryFooter)
                    .disabled(self.busy)
                    .on_click(move |_, window, cx| on_apply(window, cx)),
            )
            .children(error)
    }
}
