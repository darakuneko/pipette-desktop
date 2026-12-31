// SPDX-License-Identifier: GPL-2.0-or-later
//! What files and saved layouts show outside the Menu: the errors under the
//! editor (AppErrorBanner.tsx), each closed on its own, and the questions
//! before a file is applied. A stored list of packs or labels that cannot be
//! used is told with them.

use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Styled as _, div,
};
use pipette_keyboard_data::apply::{Place, Skipped};

use crate::components::{Banner, BannerTone, Button, ButtonVariant, ERROR_DISMISS, Modal};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, MODAL_SM, TEXT_SM, space};
use crate::state::packs::PackKind;
use crate::state::{ErrorSource, Question, app_state};
use crate::theme::ActivePalette as _;

/// The places a question names before it ends with an ellipsis.
const NAMED_PLACES: usize = 10;

/// The stored lists that cannot be used, each until it is closed.
fn list_banners(cx: &App) -> impl Iterator<Item = AnyElement> {
    let state = app_state(cx);
    let (appearance, labels) = (state.appearance.read(cx), state.labels.read(cx));
    [
        ("list-error-language", PackKind::Language, appearance.language_problem()),
        ("list-error-theme", PackKind::Theme, appearance.theme_problem()),
        ("list-error-key-labels", PackKind::KeyLabels, labels.problem()),
    ]
    .into_iter()
    .filter_map(|(id, kind, problem)| {
        let text = problem.unread()?.to_owned();
        let banner = Banner::new(id, BannerTone::Error, text).on_dismiss(move |_, cx| {
            let state = app_state(cx);
            let (appearance, labels) = (state.appearance.clone(), state.labels.clone());
            match kind {
                PackKind::KeyLabels => labels.update(cx, |labels, cx| labels.dismiss_problem(cx)),
                PackKind::Language | PackKind::Theme => {
                    appearance.update(cx, |appearance, cx| appearance.dismiss_problem(kind, cx));
                }
            }
        });
        Some(banner.into_any_element())
    })
}

pub(super) fn error_banners(cx: &App) -> Vec<AnyElement> {
    let errors = app_state(cx).layouts.read(cx).errors();
    [
        ("file-io-error-banner", ErrorSource::File, errors.file),
        ("sideload-error-banner", ErrorSource::Sideload, errors.sideload),
        ("layout-store-error-banner", ErrorSource::Store, errors.store),
    ]
    .into_iter()
    .filter_map(|(id, source, key)| {
        let banner = Banner::new(id, BannerTone::Error, cx.t(key?)).dismiss_after(ERROR_DISMISS).on_dismiss(
            move |_, cx| {
                let layouts = app_state(cx).layouts.clone();
                layouts.update(cx, |layouts, cx| layouts.dismiss(source, cx));
            },
        );
        Some(banner.into_any_element())
    })
    .chain(list_banners(cx))
    .collect()
}

/// A place a file does not bring over, as named in the question.
fn place(place: &Place, cx: &App) -> String {
    let layer = |layer: u32| cx.t_args("editor.keymap.layerN", &Args::new().with("n", f64::from(layer)));
    let entry =
        |key: &str, index: usize| cx.t_args(key, &Args::new().with("index", index as f64)).to_string();
    match place {
        &Place::Key { layer: n, row, col } => format!("{} [{row},{col}]", layer(n)),
        &Place::Encoder { layer: n, index, direction } => {
            format!("{} Enc {index} {}", layer(n), if direction == 0 { "CW" } else { "CCW" })
        }
        Place::LayoutOptions => cx.t("editorSettings.tabLayout").to_string(),
        Place::MacroBuffer => cx.t("editor.macro.title").to_string(),
        &Place::Macro { index } => entry("editor.macro.editTitle", index),
        &Place::TapDance { index } => entry("editor.tapDance.editTitle", index),
        &Place::Combo { index } => entry("editor.combo.editTitle", index),
        &Place::KeyOverride { index } => entry("editor.keyOverride.editTitle", index),
        &Place::AltRepeatKey { index } => entry("editor.altRepeatKey.editTitle", index),
        Place::QmkSetting { qsid } => format!("QSID {qsid}"),
        &Place::LayerName { layer: n } => layer(u32::try_from(n).unwrap_or(u32::MAX)).to_string(),
        Place::FileKey { key } => key.clone(),
    }
}

fn places(skipped: &[Skipped], cx: &App) -> String {
    let mut named: Vec<String> = skipped.iter().take(NAMED_PLACES).map(|s| place(&s.place, cx)).collect();
    if skipped.len() > NAMED_PLACES {
        named.push("\u{2026}".to_owned());
    }
    named.join(", ")
}

fn text_of(question: &Question, cx: &App) -> SharedString {
    match question {
        Question::OtherKeyboard => cx.t("fileIO.uidMismatchConfirm"),
        Question::UnknownProtocol => cx.t("fileIO.unknownProtocolConfirm"),
        Question::MacroText(macros) => {
            let names: Vec<String> = macros.iter().map(|index| format!("M{index}")).collect();
            cx.t_args("fileIO.macroTextConfirm", &Args::new().with("macros", names.join(", ")))
        }
        Question::Skipped(skipped) => {
            cx.t_args("fileIO.skippedConfirm", &Args::new().with("places", places(skipped, cx)))
        }
    }
}

fn answer(yes: bool, cx: &mut App) {
    let layouts = app_state(cx).layouts.clone();
    layouts.update(cx, |layouts, cx| layouts.answer(yes, cx));
}

/// The question before a file is applied.
pub(super) fn file_question(cx: &App) -> Option<AnyElement> {
    let text = text_of(app_state(cx).layouts.read(cx).question()?, cx);
    let buttons = div()
        .mt(space(6.))
        .flex()
        .justify_end()
        .gap(space(2.))
        .child(
            Button::new("file-question-cancel", cx.t("common.cancel"))
                .variant(ButtonVariant::Secondary)
                .on_click(|_, _, cx| answer(false, cx)),
        )
        .child(
            Button::new("file-question-confirm", cx.t("common.confirmLoad"))
                .variant(ButtonVariant::Primary)
                .on_click(|_, _, cx| answer(true, cx)),
        );
    let body = div()
        .id("file-question-text")
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .text_color(cx.palette().content)
        .child(text.clone());
    let modal = Modal::new("file-question", text)
        .width(MODAL_SM)
        .p(space(6.))
        .on_close(|_, cx| answer(false, cx))
        .child(body)
        .child(buttons);
    Some(modal.into_any_element())
}
