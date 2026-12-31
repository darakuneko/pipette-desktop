// SPDX-License-Identifier: GPL-2.0-or-later
//! The Japanese input settings (RomajiSettingsModal.tsx).

use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use pipette_typing_test::config::{RomajiCaseStyle, RomajiStyle, TypingTestConfig};
use pipette_typing_test::romaji::BASE_STYLES;
use pipette_typing_test::romaji::input::{JapaneseInputMethod, resolve_japanese_input_method};

use super::config_ops::{base_clicked, change_romaji, guide_base, input_method_config, toggled};
use super::panel::option_button;
use super::screen::TypingScreen;
use crate::components::{Button, Modal, ModalHeader, ModalHeaderStyle, ToggleRow, Tooltip};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, MODAL_LG, TEXT_SM, TEXT_XS, space};
use crate::theme::ActivePalette as _;

/// The order the input methods are offered in.
const METHODS: [JapaneseInputMethod; 3] =
    [JapaneseInputMethod::Romaji, JapaneseInputMethod::Kana, JapaneseInputMethod::Direct];

const CASES: [RomajiCaseStyle; 3] =
    [RomajiCaseStyle::Upper, RomajiCaseStyle::Capital, RomajiCaseStyle::Lower];

/// The spelling families beside the base systems.
const OPTIONS: [RomajiStyle; 11] = [
    RomajiStyle::C,
    RomajiStyle::Q,
    RomajiStyle::Digraph,
    RomajiStyle::XSmall,
    RomajiStyle::LSmall,
    RomajiStyle::W,
    RomajiStyle::V,
    RomajiStyle::F,
    RomajiStyle::Ye,
    RomajiStyle::Xn,
    RomajiStyle::NApos,
];

/// The columns of a style grid.
const COLUMNS: u16 = 4;

/// `button` applying `config` when clicked.
fn applies(button: Button, screen: &Entity<TypingScreen>, config: Option<TypingTestConfig>) -> Button {
    let screen = screen.clone();
    button.on_click(move |_, _, cx| {
        if let Some(config) = config.clone() {
            screen.update(cx, |screen, cx| screen.apply_config(config, cx));
        }
    })
}

fn caption(text: SharedString, cx: &App) -> gpui_kit::Div {
    div().text_size(TEXT_SM).line_height(LINE_SM).text_color(cx.palette().content_muted).child(text)
}

fn hint(text: SharedString, cx: &App) -> gpui_kit::Div {
    div().text_size(TEXT_XS).line_height(LINE_XS).text_color(cx.palette().content_muted).child(text)
}

fn section(label: SharedString, cx: &App) -> gpui_kit::Div {
    div().flex().flex_col().gap(space(1.5)).child(caption(label, cx))
}

fn choices() -> gpui_kit::Div {
    div().flex().flex_wrap().gap(space(1.))
}

/// A grid of style buttons, each with its spellings in a tooltip.
fn styles(
    id: &'static str,
    offered: &[RomajiStyle],
    on: impl Fn(RomajiStyle) -> bool,
    next: impl Fn(RomajiStyle) -> Option<TypingTestConfig>,
    screen: &Entity<TypingScreen>,
    cx: &App,
) -> gpui_kit::Div {
    let buttons = offered.iter().map(|&style| {
        let name = style.as_str();
        let label = cx.t(&format!("editor.typingTest.romajiSettings.style.{name}"));
        let tip = cx.t(&format!("editor.typingTest.romajiSettings.styleTip.{name}"));
        let button = option_button((id, style as usize), label, on(style)).w_full();
        Tooltip::new((gpui_kit::ElementId::from(id), name), tip, applies(button, screen, next(style)))
            .w_full()
    });
    div().grid().grid_cols(COLUMNS).gap(space(1.)).children(buttons)
}

pub(super) fn render(
    config: &TypingTestConfig,
    scroll: &ScrollHandle,
    cx: &mut Context<TypingScreen>,
) -> AnyElement {
    let screen = cx.entity();
    let method = resolve_japanese_input_method(config);
    let detail = config.romaji.clone().unwrap_or_default();
    let title = cx.t("editor.typingTest.romajiSettings.title");
    let close = {
        let screen = screen.clone();
        move |window: &mut gpui_kit::Window, cx: &mut App| {
            screen.update(cx, |screen, cx| screen.close_dialog(window, cx));
        }
    };
    let methods = METHODS.iter().enumerate().map(|(at, &value)| {
        let label = cx.t(&format!("editor.typingTest.romajiSettings.inputMethod.{}", value.as_str()));
        let button = option_button(("typing-method", at), label, method == value);
        applies(button, &screen, Some(input_method_config(config, value)))
    });
    let mut body = div()
        .id("typing-romaji-body")
        .flex()
        .flex_col()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .gap(space(4.))
        .p(space(4.))
        .child(
            section(cx.t("editor.typingTest.romajiSettings.inputMethodLabel"), cx)
                .child(choices().children(methods)),
        );
    if method != JapaneseInputMethod::Direct {
        let line_end = detail.line_end_enter != Some(false);
        let next = change_romaji(config, |d| d.line_end_enter = Some(!line_end));
        let entity = screen.clone();
        body = body.child(
            ToggleRow::new(
                "typing-line-end-enter",
                cx.t("editor.typingTest.romajiSettings.lineEndEnterLabel"),
                line_end,
            )
            .hint(cx.t("editor.typingTest.romajiSettings.lineEndEnterHint"))
            .on_change(move |_, _, cx| {
                let next = next.clone();
                entity.update(cx, |screen, cx| screen.apply_config(next, cx));
            }),
        );
    }
    if method == JapaneseInputMethod::Romaji {
        let shown = detail.case_style.unwrap_or(RomajiCaseStyle::Lower);
        let cases = CASES.iter().enumerate().map(|(at, &value)| {
            let label = cx.t(&format!("editor.typingTest.romajiSettings.case.{}", value.as_str()));
            let button = option_button(("typing-case", at), label, shown == value);
            applies(button, &screen, Some(change_romaji(config, |d| d.case_style = Some(value))))
        });
        body = body.child(
            section(cx.t("editor.typingTest.romajiSettings.caseLabel"), cx).child(choices().children(cases)),
        );
    }
    if method != JapaneseInputMethod::Direct {
        let count = detail.guide_line_count.unwrap_or(1.0);
        let counts = (0..=3_usize).map(|n| {
            let button = option_button(("typing-guide-lines", n), n.to_string(), count == n as f64);
            applies(button, &screen, Some(change_romaji(config, |d| d.guide_line_count = Some(n as f64))))
        });
        body = body.child(
            section(cx.t("editor.typingTest.romajiSettings.guideLinesLabel"), cx)
                .child(choices().children(counts)),
        );
    }
    if method == JapaneseInputMethod::Romaji {
        let guide = detail.guide_styles.clone().unwrap_or_default();
        let base =
            if guide.contains(&RomajiStyle::Kunrei) { RomajiStyle::Kunrei } else { RomajiStyle::Hepburn };
        let shows = |style| {
            change_romaji(config, |d| {
                d.guide_styles = Some(toggled(d.guide_styles.as_deref(), style));
            })
        };
        body = body.child(
            section(cx.t("editor.typingTest.romajiSettings.guideLabel"), cx)
                .child(styles(
                    "typing-guide-base",
                    &BASE_STYLES,
                    |style| base == style,
                    |style| {
                        Some(change_romaji(config, |d| {
                            d.guide_styles = Some(guide_base(d.guide_styles.as_deref(), style));
                        }))
                    },
                    &screen,
                    cx,
                ))
                .child(
                    styles(
                        "typing-guide-style",
                        &OPTIONS,
                        |s| guide.contains(&s),
                        |s| Some(shows(s)),
                        &screen,
                        cx,
                    )
                    .mt(space(3.)),
                )
                .child(hint(cx.t("editor.typingTest.romajiSettings.guideHint"), cx)),
        );
        let disabled = detail.disabled_styles.clone().unwrap_or_default();
        let base_click = |style| {
            let next =
                base_clicked(config.romaji.as_ref().and_then(|d| d.disabled_styles.as_deref()), style)?;
            Some(change_romaji(config, |d| d.disabled_styles = Some(next)))
        };
        let accepts = |style| {
            Some(change_romaji(config, |d| {
                d.disabled_styles = Some(toggled(d.disabled_styles.as_deref(), style));
            }))
        };
        body = body.child(
            section(cx.t("editor.typingTest.romajiSettings.inputLabel"), cx)
                .child(styles(
                    "typing-accept-base",
                    &BASE_STYLES,
                    |s| !disabled.contains(&s),
                    base_click,
                    &screen,
                    cx,
                ))
                .child(
                    styles("typing-accept-style", &OPTIONS, |s| !disabled.contains(&s), accepts, &screen, cx)
                        .mt(space(3.)),
                )
                .child(hint(cx.t("editor.typingTest.romajiSettings.inputHint"), cx)),
        );
    }
    Modal::new("typing-romaji", title.clone())
        .width(MODAL_LG)
        .on_close(close.clone())
        .child(ModalHeader::new(title, "typing-romaji-close", close).style(ModalHeaderStyle::Divided))
        .child(body)
        .into_any_element()
}
