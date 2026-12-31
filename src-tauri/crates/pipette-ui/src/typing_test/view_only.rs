// SPDX-License-Identifier: GPL-2.0-or-later
//! The view only mode (the view only parts of TypingTestPane.tsx and
//! TypingTestPaneViewOnlyMenu.tsx): the keyboard alone, fitted to the room it
//! has, with a menu a click opens. The window's size, opacity and place above
//! other windows are the application's.

use std::rc::Rc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
};
use pipette_i18n::Args;

use super::screen::{TypingScreen, TypingScreenEvent};
use super::zoomed::Zoomed;
use crate::components::{
    Button, ButtonVariant, RemStyled as _, Select, SelectKind, SelectOption, SelectOptions,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS_LG, RADIUS_XL, REM_PX, TEXT_2XS, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The narrowest card of the keyboard (`min-w-keyboard-pane`).
const CARD_MIN_WIDTH: f32 = 280.;
/// The space kept around the keyboard, in design pixels.
const MARGIN: f32 = 20.;
/// What the keymap's card adds around the drawing.
const CARD_WIDTH: f32 = 44.;
const CARD_HEIGHT: f32 = 42.;
/// The heatmap legend under the card.
const LEGEND_HEIGHT: f32 = 20.;
const MIN_FIT: f32 = 0.05;

impl TypingScreen {
    /// How much larger or smaller than designed the card with the keyboard is
    /// drawn to fill the room.
    fn fit(&self, window: &Window, cx: &gpui_kit::App) -> f32 {
        let Some(room) = self.board_room.get() else { return 1. };
        let zoom = window.rem_size().as_f32() / REM_PX;
        let drawn = self.board.read(cx).size(window);
        let legend = if self.heat.shown().is_some() { LEGEND_HEIGHT } else { 0. };
        let card = |length: gpui_kit::Pixels, around: f32| length.as_f32() + around * zoom;
        let free = |length: gpui_kit::Pixels| (length.as_f32() - 2. * MARGIN * zoom).max(0.);
        let across = free(room.size.width) / card(drawn.width, CARD_WIDTH);
        let down = free(room.size.height) / card(drawn.height, CARD_HEIGHT + legend);
        across.min(down).max(MIN_FIT)
    }

    /// The keyboard in its card, all of it measured in rem so that it can be
    /// drawn at another size.
    fn zoomable_card(&self, cx: &Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        div()
            .flex()
            .flex_col()
            .items_center()
            .min_w(rem(CARD_MIN_WIDTH))
            .rounded(RADIUS_XL)
            .border_rem(2.)
            .border_color(palette.edge_subtle)
            .bg(palette.surface_alt)
            .px(space(5.))
            .pt(space(3.))
            .pb(space(2.))
            // Not the cached drawing, which is laid out at the window's size.
            .child(self.board.clone())
            .child(
                div()
                    .w_full()
                    .px(rem(5.))
                    .text_size(TEXT_XS)
                    .line_height(TEXT_XS)
                    .text_color(palette.content_muted)
                    .child(self.layer_label.clone()),
            )
    }

    fn set_menu(&mut self, open: bool, cx: &mut Context<Self>) {
        self.menu_open = open;
        cx.notify();
    }

    fn view_only_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.menu_open && event.keystroke.key == "escape" {
            cx.stop_propagation();
            self.set_menu(false, cx);
        }
    }

    fn menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let screen = cx.entity();
        let layers = (self.layers.len() > 1).then(|| {
            let options = SelectOptions::new(
                self.layers
                    .iter()
                    .enumerate()
                    .map(|(ix, name)| SelectOption::new(ix.to_string(), name.clone()))
                    .collect(),
            );
            let base = super::ports::lock(&self.host).base_layer();
            let screen = screen.clone();
            let select = Select::new(
                "typing-view-base-layer",
                cx.t("editor.typingTest.baseLayer"),
                options,
                base.to_string(),
            )
            .kind(SelectKind::Footer)
            .on_change(move |chosen, _, cx| {
                let Ok(layer) = chosen.parse() else { return };
                screen.update(cx, |screen, cx| screen.set_base_layer(layer, cx));
            });
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(space(1.))
                .child(
                    div().text_color(palette.content_muted).child(cx.t("editor.typingTest.baseLayerShort")),
                )
                .child(select)
        });
        let analyze = {
            let screen = screen.clone();
            Button::new("typing-view-analyze", cx.t("app.analyzeTab"))
                .variant(ButtonVariant::ToggleInactive)
                .disabled(!self.analyze_available)
                .justify_center()
                .on_click(move |_, _, cx| {
                    screen.update(cx, |this, cx| {
                        this.set_menu(false, cx);
                        cx.emit(TypingScreenEvent::ViewAnalytics);
                    });
                })
        };
        let exit = {
            let screen = screen.clone();
            Button::new("typing-view-exit", cx.t("editor.typingTest.exitViewOnly"))
                .variant(ButtonVariant::StatusBarDanger)
                .justify_center()
                .on_click(move |_, _, cx| {
                    screen.update(cx, |this, cx| {
                        this.set_menu(false, cx);
                        cx.emit(TypingScreenEvent::ExitViewOnly);
                    });
                })
        };
        div()
            .id("typing-view-menu")
            .absolute()
            .bottom_0()
            .right_0()
            .occlude()
            .flex()
            .flex_col()
            .gap(space(1.5))
            .rounded_tl(RADIUS_LG)
            .bg(with_alpha(palette.surface_alt, 0.95))
            .px(space(3.))
            .pt(space(3.))
            .pb(space(2.))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .shadow_lg()
            .children(layers)
            .child(analyze)
            .child(exit)
            .test_support()
            .into_any_element()
    }

    pub(super) fn view_only(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let recording = self.options.host.recording_active;
        let hint = (!self.menu_open && (self.pointer_over || recording)).then(|| {
            let (key, color) = if self.pointer_over {
                ("editor.typingTest.closeHint", palette.content_muted)
            } else {
                ("editor.typingTest.recordingIndicator", palette.accent)
            };
            div()
                .id("typing-view-hint")
                .absolute()
                .bottom_0()
                .w_full()
                .flex()
                .justify_center()
                .py(space(1.))
                .text_size(TEXT_2XS)
                .text_color(color)
                .child(cx.t(key))
                .test_support()
        });
        let legend = self.heat.shown().is_some().then(|| {
            let minutes = Args::new().with("minutes", self.heat.window_min());
            div()
                .id("typing-heatmap-legend")
                .mt(space(1.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
                .child(cx.t_args("editor.typingTest.heatmap.legend", &minutes))
                .test_support()
        });
        let keyboard = self.board_props.is_some().then(|| {
            let card = div()
                .id("typing-keymap")
                .flex()
                .flex_col()
                .items_center()
                .child(self.zoomable_card(cx))
                .children(legend)
                .test_support();
            Zoomed::new(self.fit(window, cx), card)
        });
        let menu = self.menu_open.then(|| self.menu(cx));
        // Over the keyboard, which takes no pointer of its own here.
        let overlay = div()
            .id("typing-view-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .cursor_pointer()
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.pointer_over = *over;
                cx.notify();
            }))
            .on_click(cx.listener(|this, _, _, cx| this.set_menu(!this.menu_open, cx)));
        let room = Rc::clone(&self.board_room);
        let screen = cx.entity_id();
        div()
            .id("typing-view-only")
            .key_context(super::KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::view_only_key))
            .relative()
            .size_full()
            .overflow_hidden()
            .on_prepaint(move |bounds, _, cx| {
                if room.replace(Some(bounds)).map(|was| was.size) != Some(bounds.size) {
                    cx.notify(screen);
                }
            })
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .children(keyboard)
            .child(overlay)
            .children(hint)
            .children(menu)
            .test_support()
            .into_any_element()
    }
}
