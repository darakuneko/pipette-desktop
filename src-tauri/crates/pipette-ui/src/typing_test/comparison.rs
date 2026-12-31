// SPDX-License-Identifier: GPL-2.0-or-later
//! The comparison baseline dialog (ComparisonToggle.tsx) and the change of a
//! figure against the baseline.

use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, WeakEntity, Window, div, prelude::*,
};
use pipette_stats::zone::LocalZone;
use pipette_typing_test::history::{BaselineKind, ComparisonBaseline};
use pipette_typing_test::results::TypingTestResult;

use super::screen::TypingScreen;
use crate::components::{
    Button, ButtonVariant, Modal, ModalHeader, ModalHeaderStyle, RemStyled as _, RowList,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_MD, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The most results offered to pin.
const MAX_PINNABLE: usize = 100;
const ROW_HEIGHT: f32 = 28.;

/// `YYYY-MM-DD HH:mm:ss` in the local zone.
pub(super) fn format_date(result: &TypingTestResult, zone: &LocalZone) -> String {
    match result.date_ms().and_then(|ms| zone.parts(ms)) {
        Some(p) => format!("{} {:02}:{:02}:{:02}", p.date(), p.hour, p.minute, p.second),
        None => result.date().to_owned(),
    }
}

/// The arrow and difference of `current` against `baseline`, and whether it
/// is ahead.
pub(super) fn delta(current: f64, baseline: f64, suffix: &str) -> (String, Option<bool>) {
    let diff = current - baseline;
    let (arrow, sign, ahead) = if diff > 0. {
        ("▲", "+", Some(true))
    } else if diff < 0. {
        ("▼", "", Some(false))
    } else {
        ("", "", None)
    };
    (format!("{arrow}{sign}{diff}{suffix}"), ahead)
}

/// The most recent results first, up to the number offered.
pub(super) fn pinnable(mut pool: Vec<TypingTestResult>) -> Vec<TypingTestResult> {
    pool.sort_by(|a, b| b.date_ms().unwrap_or(0.).total_cmp(&a.date_ms().unwrap_or(0.)));
    pool.truncate(MAX_PINNABLE);
    pool
}

pub(super) struct ComparisonDialog {
    screen: WeakEntity<TypingScreen>,
    /// The condition the choice is remembered for.
    condition: String,
    kind: BaselineKind,
    pinned: Option<String>,
    pool: Rc<Vec<TypingTestResult>>,
}

/// The kinds in the order they are listed, Off last.
const SHOWN: [BaselineKind; 5] = [
    BaselineKind::Previous,
    BaselineKind::Best,
    BaselineKind::Average,
    BaselineKind::Pinned,
    BaselineKind::Off,
];

impl ComparisonDialog {
    pub(super) fn new(
        screen: WeakEntity<TypingScreen>,
        condition: String,
        baseline: ComparisonBaseline,
        pool: Vec<TypingTestResult>,
    ) -> Self {
        Self {
            screen,
            condition,
            kind: baseline.kind,
            pinned: baseline.pinned_date,
            pool: Rc::new(pinnable(pool)),
        }
    }

    /// The results of the condition, once every keyboard's have been read.
    pub(super) fn set_pool(&mut self, pool: Vec<TypingTestResult>, cx: &mut Context<Self>) {
        self.pool = Rc::new(pinnable(pool));
        cx.notify();
    }

    fn close(screen: &WeakEntity<TypingScreen>) -> impl Fn(&mut Window, &mut gpui_kit::App) + use<> {
        let screen = screen.clone();
        move |window, cx| {
            let _ = screen.update(cx, |screen, cx| screen.close_dialog(window, cx));
        }
    }

    fn can_save(&self) -> bool {
        self.kind != BaselineKind::Pinned || self.pinned.is_some()
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_save() {
            return;
        }
        let pinned_date = self.pinned.clone().filter(|_| self.kind == BaselineKind::Pinned);
        let baseline = ComparisonBaseline { kind: self.kind, pinned_date };
        let condition = self.condition.clone();
        let _ = self.screen.update(cx, |screen, cx| {
            screen.set_baseline(condition, baseline, cx);
            screen.close_dialog(window, cx);
        });
    }

    fn kinds(&self, cx: &mut Context<Self>) -> Vec<gpui_kit::AnyElement> {
        let palette = cx.palette();
        SHOWN
            .iter()
            .map(|&kind| {
                let chosen = self.kind == kind;
                let dot = div()
                    .size(rem(14.))
                    .flex_shrink_0()
                    .rounded_full()
                    .border_rem(1.)
                    .border_color(if chosen { palette.accent } else { palette.edge_strong })
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(chosen.then(|| div().size(rem(8.)).rounded_full().bg(palette.accent)));
                div()
                    .id(("typing-compare-kind", kind as usize))
                    .test_support()
                    .role(gpui_kit::Role::RadioButton)
                    .aria_toggled(if chosen {
                        gpui_kit::accesskit::Toggled::True
                    } else {
                        gpui_kit::accesskit::Toggled::False
                    })
                    .flex()
                    .items_center()
                    .gap(space(2.))
                    .rounded(RADIUS_MD)
                    .px(space(2.))
                    .py(space(1.5))
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(if chosen { palette.content } else { palette.content_secondary })
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.surface_dim))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.kind = kind;
                        cx.notify();
                    }))
                    .child(dot)
                    .child(cx.t(&format!("editor.typingTest.compare.{}", kind.as_str())))
                    .into_any_element()
            })
            .collect()
    }

    /// The results to pin one of.
    fn table(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let frame = div()
            .flex()
            .flex_col()
            .mt(space(1.))
            .rounded(RADIUS_MD)
            .border_rem(1.)
            .border_color(palette.edge)
            .text_size(TEXT_XS)
            .line_height(LINE_XS);
        if self.pool.is_empty() {
            return frame.child(
                div()
                    .px(space(2.))
                    .py(space(2.))
                    .text_color(palette.content_muted)
                    .child(cx.t("editor.typingTest.compare.noResults")),
            );
        }
        fn cells(
            name: SharedString,
            keyboard: SharedString,
            time: SharedString,
            wpm: SharedString,
            mono: SharedString,
        ) -> gpui_kit::Div {
            div()
                .flex()
                .items_center()
                .size_full()
                .child(div().flex_1().min_w_0().px(space(2.)).truncate().child(name))
                .child(div().w(rem(144.)).px(space(2.)).truncate().child(keyboard))
                .child(div().w(rem(176.)).px(space(2.)).font_family(mono.clone()).child(time))
                .child(div().w(rem(56.)).px(space(2.)).flex().justify_end().font_family(mono).child(wpm))
        }
        let mono = cx.theme().mono_font_family.clone();
        let head = cells(
            cx.t("editor.typingTest.compare.colName"),
            cx.t("editor.typingTest.compare.colKeyboard"),
            cx.t("editor.typingTest.compare.colTime"),
            cx.t("editor.typingTest.wpm"),
            cx.theme().font_family.clone(),
        )
        .h(rem(ROW_HEIGHT))
        .flex_shrink_0()
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.content_muted);
        let zone = LocalZone::system();
        let unnamed = cx.t("editor.typingTest.history.unnamed");
        let pool = Rc::clone(&self.pool);
        let pinned = self.pinned.clone();
        let dialog = cx.entity();
        let rows = pool.len();
        let list = RowList::new(
            "typing-compare-results",
            cx.t("editor.typingTest.compare.title"),
            rows,
            rem(ROW_HEIGHT),
            move |at, _, cx| {
                let Some(result) = pool.get(at) else { return div().into_any_element() };
                let palette = cx.palette();
                let date = result.date().to_owned();
                let chosen = pinned.as_deref() == Some(date.as_str());
                let name = result
                    .name()
                    .filter(|n| !n.is_empty())
                    .map_or_else(|| unnamed.clone(), |n| n.to_owned().into());
                let keyboard = result
                    .get("keyboardName")
                    .and_then(pipette_js_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let dialog = dialog.clone();
                cells(
                    name,
                    keyboard.into(),
                    format_date(result, &zone).into(),
                    result.wpm().to_string().into(),
                    mono.clone(),
                )
                .id(("typing-compare-pin", at))
                .test_support()
                .border_top_rem(1.)
                .border_color(with_alpha(palette.edge, 0.5))
                .cursor_pointer()
                .when(chosen, |row| {
                    row.bg(with_alpha(palette.accent, 0.1))
                        .text_color(palette.accent)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!chosen, |row| row.hover(|style| style.bg(palette.surface_dim)))
                .on_click(move |_, _, cx| {
                    let date = date.clone();
                    dialog.update(cx, |this, cx| {
                        this.pinned = Some(date);
                        cx.notify();
                    });
                })
                .into_any_element()
            },
        )
        .gap(rem(0.));
        let height = (rows as f32 * ROW_HEIGHT).min(196.) + ROW_HEIGHT;
        frame.h(rem(height + 2.)).child(head).child(list)
    }
}

impl Render for ComparisonDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let title = cx.t("editor.typingTest.compare.title");
        let kinds = self.kinds(cx);
        let table = (self.kind == BaselineKind::Pinned).then(|| self.table(cx));
        let dialog = cx.entity();
        let save = Button::new("typing-compare-save", cx.t("common.save"))
            .variant(ButtonVariant::Primary)
            .disabled(!self.can_save())
            .on_click(move |_, window, cx| dialog.update(cx, |this, cx| this.save(window, cx)));
        let cancel = {
            let close = Self::close(&self.screen);
            Button::new("typing-compare-cancel", cx.t("common.cancel"))
                .on_click(move |_, window, cx| close(window, cx))
        };
        Modal::new("typing-compare", title.clone())
            .width(rem(768.))
            .on_close(Self::close(&self.screen))
            .child(
                ModalHeader::new(title, "typing-compare-close", Self::close(&self.screen))
                    .style(ModalHeaderStyle::Divided),
            )
            .child(
                div().flex().flex_col().min_h_0().gap(space(1.)).p(space(4.)).children(kinds).children(table),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(space(2.))
                    .px(space(4.))
                    .py(space(3.))
                    .border_top_rem(1.)
                    .border_color(palette.edge)
                    .child(cancel)
                    .child(save),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::delta;

    #[test]
    fn a_difference_says_which_way() {
        assert_eq!(delta(50., 40., ""), ("▲+10".to_owned(), Some(true)));
        assert_eq!(delta(40., 50., "%"), ("▼-10%".to_owned(), Some(false)));
        assert_eq!(delta(5., 5., ""), ("0".to_owned(), None));
    }
}
