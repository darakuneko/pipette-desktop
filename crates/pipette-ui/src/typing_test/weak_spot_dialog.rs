// SPDX-License-Identifier: GPL-2.0-or-later
//! The Weak Spot Training settings (WeakSpotSettingsModal.tsx).

use gpui_kit::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};
use pipette_i18n::Args;
use pipette_typing_test::config::{
    DecayHalfLife, MAX_TYPING_TEST_RESULTS, MissWindow, TypingTestConfig, WeakSpotDetailSettings,
};
use pipette_typing_test::weak_spot::profile::{WeakSpotGateInfo, WeakSpotStatus};
use pipette_typing_test::weak_spot::settings::{
    BIAS_RATIO_OPTIONS, DECAY_HALF_LIFE_OPTIONS, MIN_TIMING_SAMPLES_OPTIONS, MISS_THRESHOLD_OPTIONS,
    MISS_WINDOW_OPTIONS, SLOWNESS_RATIO_OPTIONS, STALL_MULTIPLE_OPTIONS, STALL_RATE_OPTIONS,
    resolve_weak_spot_settings,
};

use super::config_ops::change_weak_spot;
use super::panel::option_button;
use super::screen::TypingScreen;
use crate::components::{Button, Modal, ModalHeader, ModalHeaderStyle, RemStyled as _, ToggleRow};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, MODAL_LG, RADIUS_LG, TEXT_SM, TEXT_XS, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

type Change = Box<dyn Fn(&mut WeakSpotDetailSettings)>;

/// A choice of one setting: its text, whether it is the one, and what
/// choosing it does.
struct Choice {
    text: SharedString,
    active: bool,
    change: Change,
}

/// One numeric setting: the options, the value in effect and its field. A
/// `scale` of 100 shows a fraction as a percentage.
fn numbers(
    options: &[f64],
    value: f64,
    scale: f64,
    set: fn(&mut WeakSpotDetailSettings, f64),
) -> Vec<Choice> {
    options
        .iter()
        .map(|&option| Choice {
            text: if scale == 1. { option } else { (option * scale).round() }.to_string().into(),
            active: option == value,
            change: Box::new(move |detail| set(detail, option)),
        })
        .collect()
}

struct Row<'a> {
    config: &'a TypingTestConfig,
    screen: Entity<TypingScreen>,
}

impl Row<'_> {
    fn render(&self, id: &'static str, label: &str, choices: Vec<Choice>, cx: &App) -> gpui_kit::Div {
        let buttons = choices.into_iter().enumerate().map(|(at, choice)| {
            let next = change_weak_spot(self.config, |detail| (choice.change)(detail));
            let screen = self.screen.clone();
            option_button((id, at), choice.text, choice.active).on_click(move |_, _, cx| {
                if let Some(next) = next.clone() {
                    screen.update(cx, |screen, cx| screen.apply_config(next, cx));
                }
            })
        });
        div()
            .flex()
            .flex_col()
            .gap(space(1.))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(cx.palette().content_muted)
                    .child(cx.t(label)),
            )
            .child(div().flex().flex_wrap().gap(space(1.)).children(buttons))
    }
}

fn heading(text: SharedString, cx: &App) -> gpui_kit::Div {
    div().flex().flex_col().gap(space(3.)).child(
        div()
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.palette().content)
            .child(text),
    )
}

fn grid() -> gpui_kit::Div {
    div().grid().grid_cols(2).gap_x(space(6.)).gap_y(space(3.))
}

/// What the settings in effect do.
fn description(config: &TypingTestConfig, cx: &App) -> gpui_kit::Div {
    let palette = cx.palette();
    let settings =
        resolve_weak_spot_settings(config.weak_spot.as_ref().filter(|_| config.has_weak_spot_fields()));
    let detection = settings.detection;
    let scoring = detection.scoring;
    let line = |text: SharedString| {
        div().text_size(TEXT_XS).line_height(LINE_XS).text_color(palette.content_secondary).child(text)
    };
    let main = Args::new()
        .with("missThreshold", scoring.miss_threshold)
        .with("minTimingSamples", scoring.min_timing_samples)
        .with("slownessRatio", scoring.slowness_ratio)
        .with("stallMultiple", scoring.stall_multiple)
        .with("stallRatePercent", (scoring.stall_rate * 100.).round());
    let window = match detection.miss_window {
        MissWindow::All => cx.t("editor.typingTest.weakSpotSettings.windowDescriptionAll"),
        MissWindow::Rows(count) => cx.t_args(
            "editor.typingTest.weakSpotSettings.windowDescription",
            &Args::new().with("count", count),
        ),
    };
    let decay = match detection.decay_half_life_days {
        DecayHalfLife::None => None,
        DecayHalfLife::Days(days) => Some(
            cx.t_args("editor.typingTest.weakSpotSettings.decayDescription", &Args::new().with("days", days)),
        ),
    };
    let bias = Args::new().with("percent", (settings.bias_ratio * 100.).round());
    let retention = Args::new().with("max", MAX_TYPING_TEST_RESULTS);
    div()
        .flex()
        .flex_col()
        .gap(space(2.))
        .rounded(RADIUS_LG)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(with_alpha(palette.surface, 0.2))
        .p(space(3.))
        .child(line(cx.t_args("editor.typingTest.weakSpotSettings.description", &main)))
        .child(line(window))
        .children(decay.map(line))
        .child(line(cx.t_args("editor.typingTest.weakSpotSettings.biasDescription", &bias)))
        .child(
            line(cx.t_args("editor.typingTest.weakSpotSettings.historyRetentionNote", &retention))
                .text_color(palette.content_muted),
        )
}

fn detail_rows(row: &Row<'_>, config: &TypingTestConfig, cx: &App) -> gpui_kit::Div {
    let settings = resolve_weak_spot_settings(config.weak_spot.as_ref());
    let detection = settings.detection;
    let scoring = detection.scoring;
    let detections = grid()
        .child(row.render(
            "typing-weak-miss",
            "editor.typingTest.weakSpotSettings.missThresholdLabel",
            numbers(&MISS_THRESHOLD_OPTIONS, scoring.miss_threshold, 1., |d, v| d.miss_threshold = Some(v)),
            cx,
        ))
        .child(row.render(
            "typing-weak-slowness",
            "editor.typingTest.weakSpotSettings.slownessRatioLabel",
            numbers(&SLOWNESS_RATIO_OPTIONS, scoring.slowness_ratio, 1., |d, v| d.slowness_ratio = Some(v)),
            cx,
        ))
        .child(row.render(
            "typing-weak-stall-rate",
            "editor.typingTest.weakSpotSettings.stallRateLabel",
            numbers(&STALL_RATE_OPTIONS, scoring.stall_rate, 100., |d, v| d.stall_rate = Some(v)),
            cx,
        ))
        .child(row.render(
            "typing-weak-stall-multiple",
            "editor.typingTest.weakSpotSettings.stallMultipleLabel",
            numbers(&STALL_MULTIPLE_OPTIONS, scoring.stall_multiple, 1., |d, v| d.stall_multiple = Some(v)),
            cx,
        ))
        .child(row.render(
            "typing-weak-samples",
            "editor.typingTest.weakSpotSettings.minTimingSamplesLabel",
            numbers(&MIN_TIMING_SAMPLES_OPTIONS, scoring.min_timing_samples, 1., |d, v| {
                d.min_timing_samples = Some(v)
            }),
            cx,
        ));
    let windows = MISS_WINDOW_OPTIONS.iter().map(|&option| Choice {
        text: match option {
            MissWindow::All => cx.t("editor.typingTest.weakSpotSettings.missWindowAll"),
            MissWindow::Rows(rows) => rows.to_string().into(),
        },
        active: option == detection.miss_window,
        change: Box::new(move |d| d.miss_window = Some(option)),
    });
    let decays = DECAY_HALF_LIFE_OPTIONS.iter().map(|&option| Choice {
        text: match option {
            DecayHalfLife::None => cx.t("editor.typingTest.weakSpotSettings.decayNone"),
            DecayHalfLife::Days(days) => days.to_string().into(),
        },
        active: option == detection.decay_half_life_days,
        change: Box::new(move |d| d.decay_half_life_days = Some(option)),
    });
    let reset = change_weak_spot(config, |detail| *detail = WeakSpotDetailSettings::default());
    let screen = row.screen.clone();
    let reset = Button::new("typing-weak-reset", cx.t("editor.typingTest.weakSpotSettings.resetButton"))
        .variant(crate::components::ButtonVariant::ToggleInactive)
        .on_click(move |_, _, cx| {
            if let Some(next) = reset.clone() {
                screen.update(cx, |screen, cx| screen.apply_config(next, cx));
            }
        });
    div()
        .flex()
        .flex_col()
        .gap(space(4.))
        .child(heading(cx.t("editor.typingTest.weakSpotSettings.sectionDetection"), cx).child(detections))
        .child(
            heading(cx.t("editor.typingTest.weakSpotSettings.sectionWindow"), cx).child(
                grid()
                    .child(row.render(
                        "typing-weak-window",
                        "editor.typingTest.weakSpotSettings.missWindowLabel",
                        windows.collect(),
                        cx,
                    ))
                    .child(row.render(
                        "typing-weak-decay",
                        "editor.typingTest.weakSpotSettings.decayLabel",
                        decays.collect(),
                        cx,
                    )),
            ),
        )
        .child(heading(cx.t("editor.typingTest.weakSpotSettings.sectionSampling"), cx).child(grid().child(
            row.render(
                "typing-weak-bias",
                "editor.typingTest.weakSpotSettings.biasRatioLabel",
                numbers(&BIAS_RATIO_OPTIONS, settings.bias_ratio, 100., |d, v| d.bias_ratio = Some(v)),
                cx,
            ),
        )))
        .child(div().flex().child(reset))
}

pub(super) fn render(
    config: &TypingTestConfig,
    gate: &WeakSpotGateInfo,
    scroll: &ScrollHandle,
    cx: &mut Context<TypingScreen>,
) -> AnyElement {
    let screen = cx.entity();
    let applicable = config.has_weak_spot_fields();
    let on = config.is_weak_spot_training_active();
    // Turning it off stays possible when a change takes the weak spots away.
    let disabled = !applicable || !on && gate.status != WeakSpotStatus::Active;
    let toggled =
        applicable.then(|| TypingTestConfig { weak_spot_training_mode: Some(!on), ..config.clone() });
    let entity = screen.clone();
    let toggle = ToggleRow::new("typing-weak-enable", cx.t("editor.typingTest.weakSpotTraining"), on)
        .disabled(disabled)
        .on_change(move |_, _, cx| {
            if let Some(next) = toggled.clone() {
                entity.update(cx, |screen, cx| screen.apply_config(next, cx));
            }
        });
    let title = cx.t("editor.typingTest.weakSpotSettings.title");
    let close = {
        let screen = screen.clone();
        move |window: &mut gpui_kit::Window, cx: &mut App| {
            screen.update(cx, |screen, cx| screen.close_dialog(window, cx));
        }
    };
    let palette = cx.palette();
    let mut body = div()
        .id("typing-weak-body")
        .test_support()
        .flex()
        .flex_col()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .gap(space(4.))
        .p(space(4.))
        .child(description(config, cx))
        .child(toggle);
    body = if applicable {
        body.child(detail_rows(&Row { config, screen }, config, cx))
    } else {
        body.child(
            div()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
                .child(cx.t("editor.typingTest.weakSpotSettings.notApplicableNote")),
        )
    };
    Modal::new("typing-weak", title.clone())
        .width(MODAL_LG)
        .on_close(close.clone())
        .child(ModalHeader::new(title, "typing-weak-close", close).style(ModalHeaderStyle::Divided))
        .child(body)
        .into_any_element()
}
