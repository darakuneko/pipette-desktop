// SPDX-License-Identifier: GPL-2.0-or-later
//! The unlock prompt (UnlockDialog.tsx): the keys to hold on a drawing of
//! the keyboard and how far the unlock is. It ends by unlocking or by the
//! keyboard going away, never by Escape or a click outside.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::{
    AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Styled as _, Subscription, TestSupportExt as _, Window, div, relative,
};
use pipette_layout::{MatrixPos, visible_keys};
use pipette_session::{Snapshot, UnlockPrompt};

use crate::components::Modal;
use crate::i18n::{Args, Translate as _};
use crate::keyboard::{KeyboardProps, KeyboardView, Slot, keyboard};
use crate::metrics::{LINE_LG, LINE_SM, LINE_XS, MODAL_MD, RADIUS, TEXT_LG, TEXT_SM, TEXT_XS, space};
use crate::state::{app_state, layout_values, unlock_keys_view};
use crate::theme::ActivePalette as _;

/// The drawing's keymap scale.
const SCALE: f64 = 0.5;

pub(super) struct UnlockDialog {
    board: Entity<KeyboardView>,
    missing: Vec<(u8, u8)>,
    _session: Subscription,
}

fn props(snapshot: &Snapshot, prompt: &UnlockPrompt) -> (KeyboardProps, Vec<(u8, u8)>) {
    let mut props = KeyboardProps { scale: SCALE, ..KeyboardProps::default() };
    props.options.read_only = true;
    props.options.keyboard_access = false;
    let Some(layout) = &prompt.layout else { return (props, Vec::new()) };
    let options = snapshot.keyboard.as_ref().map(|k| layout_values(k)).unwrap_or_default();
    let view = unlock_keys_view(&layout.keys, &prompt.keys, &options);
    props.keys = visible_keys(&layout.keys, &view.options).into();
    let highlighted: HashSet<Slot> =
        prompt.keys.iter().map(|&(row, col)| Slot::Key(MatrixPos::new(row.into(), col.into()))).collect();
    props.marks.highlighted = Arc::new(highlighted);
    (props, view.missing)
}

impl UnlockDialog {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let board = cx.new(|cx| KeyboardView::new("unlock-keyboard", KeyboardProps::default(), window, cx));
        let session = app_state(cx).session.clone();
        let session = cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx));
        let mut this = Self { board, missing: Vec::new(), _session: session };
        this.follow(window, cx);
        this
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let snapshot = Arc::clone(app_state(cx).session.read(cx).snapshot());
        if let Some(prompt) = &snapshot.unlock {
            let (mut next, missing) = props(&snapshot, prompt);
            next.options.label = cx.t("unlock.title");
            self.missing = missing;
            self.board.update(cx, |board, cx| board.set_props(next, window, cx));
        }
        cx.notify();
    }
}

impl Render for UnlockDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = Arc::clone(app_state(cx).session.read(cx).snapshot());
        let Some(prompt) = &snapshot.unlock else { return div() };
        let palette = cx.palette();
        let (progress, total) = (prompt.progress, prompt.total);
        let total_text = if total > 0 { total.to_string() } else { "?".to_owned() };
        let args = Args::new().with("current", f64::from(progress)).with("total", total_text);
        let fraction = if total > 0 { f32::from(progress) / f32::from(total) } else { 0. };
        let small = |text: gpui_kit::SharedString| div().text_size(TEXT_XS).line_height(LINE_XS).child(text);
        let missing = (!self.missing.is_empty()).then(|| {
            let positions =
                self.missing.iter().map(|(r, c)| format!("({r}, {c})")).collect::<Vec<_>>().join(", ");
            let text = cx.t_args("unlock.missingKeys", &Args::new().with("positions", positions));
            small(text).id("unlock-missing-keys").test_support().mt(space(4.)).text_color(palette.warning)
        });
        let warning = prompt.macro_warning.then(|| {
            small(cx.t("editor.macro.unlockClickAgain"))
                .id("macro-unlock-warning")
                .test_support()
                .mt(space(4.))
                .text_color(palette.content_muted)
        });
        let size = self.board.read(cx).size(window);
        let drawing = div()
            .id("unlock-drawing")
            .mb(space(4.))
            .flex()
            .justify_center()
            .overflow_hidden()
            .h(size.height)
            .child(keyboard(&self.board, window, cx));
        let content = Modal::new("unlock-dialog", cx.t("unlock.title"))
            .width(MODAL_MD)
            .ignore_backdrop()
            .p(space(6.))
            .child(
                div()
                    .mb(space(4.))
                    .text_size(TEXT_LG)
                    .line_height(LINE_LG)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(cx.t("unlock.title")),
            )
            .child(
                div()
                    .mb(space(4.))
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content_secondary)
                    .child(cx.t("unlock.instructions")),
            )
            .child(drawing)
            .child(
                div()
                    .id("unlock-progress")
                    .test_support()
                    .mb(space(2.))
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content_secondary)
                    .child(cx.t_args("unlock.progress", &args)),
            )
            .child(
                div()
                    .mb(space(4.))
                    .h(space(2.))
                    .w_full()
                    .overflow_hidden()
                    .rounded(RADIUS)
                    .bg(palette.surface_dim)
                    .child(div().h_full().w(relative(fraction)).bg(palette.accent)),
            )
            .child(small(cx.t("unlock.hint")).text_color(palette.content_muted))
            .children(missing)
            .children(warning);
        div().child(content)
    }
}
