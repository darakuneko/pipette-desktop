// SPDX-License-Identifier: GPL-2.0-or-later
//! The recording dialog of the status bar (TypingRecordModal.tsx) and the
//! consent the first recording asks for (TypingRecordingConsentModal.tsx).

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, TestSupportExt as _, Window, div, prelude::*,
};
use pipette_js_json::{Object, Value};

use crate::components::{
    Button, ButtonVariant, ListSide, Modal, ModalHeader, ModalHeaderStyle, RemStyled as _, Select,
    SelectKind, SelectOption, SelectOptions,
};
use crate::i18n::{Args, Translate as _, catalog};
use crate::metrics::{LINE_SM, MODAL_TYPING, TEXT_SM, space};
use crate::state::{CONSENT_KEY, app_state};
use crate::theme::ActivePalette as _;

/// `TYPING_HEATMAP_WINDOW_OPTIONS`, in minutes.
const HEATMAP_WINDOWS: [u32; 15] = [1, 2, 3, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60];

pub(super) struct RecordDialog {
    open: bool,
    consent: bool,
    _subscriptions: [Subscription; 2],
}

fn record_enabled(cx: &gpui_kit::App) -> bool {
    let snapshot = app_state(cx).session.read(cx).handle().snapshot();
    snapshot.settings.as_ref().is_some_and(|s| s.prefs.typing_record_enabled)
}

fn set_record(on: bool, cx: &mut gpui_kit::App) {
    let session = app_state(cx).session.read(cx).handle().clone();
    let Some(uid) = session.snapshot().settings.as_ref().map(|s| s.uid.clone()) else { return };
    let mut patch = Object::new();
    patch.insert("typingRecordEnabled", Value::Bool(on));
    // The session logs a write that fails.
    drop(session.patch_settings(&uid, patch));
}

fn set_config(key: &'static str, value: Value, cx: &mut gpui_kit::App) {
    let config = app_state(cx).config.clone();
    config.update(cx, |config, cx| config.set(key, value, cx));
}

/// A row of the dialog that is switched on or off; a disabled one does
/// nothing.
fn row(id: &'static str, label: SharedString, on: bool, disabled: bool) -> Button {
    let variant = if on && !disabled { ButtonVariant::ToggleActive } else { ButtonVariant::ToggleInactive };
    Button::new(id, label)
        .variant(variant)
        .pressed(on)
        .disabled(disabled)
        .w_full()
        .justify_center()
        .px(space(2.))
        .py(space(1.))
        .when(disabled, |button| button.opacity(0.6))
}

impl RecordDialog {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let state = app_state(cx);
        let (session, config) = (state.session.clone(), state.config.clone());
        let subscriptions = [
            cx.observe(&session, |this: &mut Self, session, cx| {
                // Gone with its keyboard.
                if session.read(cx).snapshot().keyboard.is_none() {
                    this.open = false;
                    this.consent = false;
                }
                cx.notify();
            }),
            cx.observe(&config, |_, _, cx| cx.notify()),
        ];
        Self { open: false, consent: false, _subscriptions: subscriptions }
    }

    pub(super) fn open(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        self.consent = false;
        cx.notify();
    }

    /// Stopping asks nothing; the first start asks for the consent.
    fn toggle_record(&mut self, cx: &mut Context<Self>) {
        if record_enabled(cx) {
            set_record(false, cx);
        } else if app_state(cx).config.read(cx).flag(CONSENT_KEY) {
            set_record(true, cx);
        } else {
            self.consent = true;
        }
        cx.notify();
    }

    fn accept(&mut self, cx: &mut Context<Self>) {
        set_config(CONSENT_KEY, Value::Bool(true), cx);
        self.consent = false;
        set_record(true, cx);
        cx.notify();
    }

    fn body(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let on = record_enabled(cx);
        let config = app_state(cx).config.read(cx);
        let resident = config.flag("trayResident");
        let in_tray = config.flag("startInTray");
        // On unless switched off.
        let monitor = config.value("typingMonitorAppEnabled") != Some(&Value::Bool(false));
        let window = config.number("typingHeatmapWindowMin").map_or(5, |minutes| minutes as u32);
        let record = row(
            "typing-record-toggle",
            cx.t(if on { "editor.typingTest.recordStop" } else { "editor.typingTest.recordStart" }),
            on,
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| this.toggle_record(cx)));
        let monitor_label = cx.t("editor.typingTest.monitorApp.label");
        let monitor = row("monitor-app-toggle", monitor_label, monitor, !on).on_click(move |_, _, cx| {
            set_config("typingMonitorAppEnabled", Value::Bool(!monitor), cx);
        });
        let tray = row("typing-tray-resident-toggle", cx.t("settings.trayResident"), resident, false)
            .on_click(move |_, _, cx| {
                set_config("trayResident", Value::Bool(!resident), cx);
                // A hidden window with no tray icon to open it from could
                // not be reached.
                if resident && in_tray {
                    set_config("startInTray", Value::Bool(false), cx);
                }
            });
        let start = row("typing-start-in-tray-toggle", cx.t("settings.startInTray"), in_tray, !resident)
            .on_click(move |_, _, cx| set_config("startInTray", Value::Bool(!in_tray), cx));
        let options = HEATMAP_WINDOWS
            .iter()
            .map(|&minutes| {
                let args = Args::new().with("minutes", minutes);
                let name = cx.t_args("editor.typingTest.heatmapWindowOption", &args);
                SelectOption::new(minutes.to_string(), name)
            })
            .collect();
        let label = cx.t("editor.typingTest.heatmapWindow");
        let select = Select::new(
            "heatmap-window-select",
            label.clone(),
            SelectOptions::new(options),
            window.to_string(),
        )
        .kind(SelectKind::Footer)
        .opens(ListSide::Below)
        .on_change(|value, _, cx| {
            if let Ok(minutes) = value.parse::<u32>() {
                set_config("typingHeatmapWindowMin", Value::Number(minutes.into()), cx);
            }
        });
        let heatmap = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(space(2.))
            .pt(space(1.))
            .child(div().text_color(palette.content_muted).child(label))
            .child(select);
        div()
            .flex()
            .flex_col()
            .gap(space(2.))
            .px(space(5.))
            .py(space(4.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(palette.content)
            .child(record)
            .child(monitor)
            .child(tray)
            .child(start)
            .child(heatmap)
    }

    fn consent_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let title = cx.t("editor.typingTest.consent.title");
        let dialog = cx.entity();
        let cancel = move || {
            let dialog = dialog.clone();
            move |_: &mut Window, cx: &mut gpui_kit::App| {
                dialog.update(cx, |this, cx| {
                    this.consent = false;
                    cx.notify();
                });
            }
        };
        let section = |heading: &str, items: &str, cx: &Context<Self>| {
            let lines = catalog(cx).t_list(items, &Args::new()).unwrap_or_default();
            div()
                .flex()
                .flex_col()
                .child(div().mb(space(2.)).font_weight(FontWeight::SEMIBOLD).child(cx.t(heading)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(space(1.))
                        .ml(space(1.))
                        .text_color(palette.content_secondary)
                        .children(lines.into_iter().map(|line| {
                            div()
                                .flex()
                                .gap(space(2.))
                                .child(div().flex_shrink_0().child("•"))
                                .child(div().min_w_0().child(line))
                        })),
                )
        };
        let collected = section(
            "editor.typingTest.consent.collectedHeading",
            "editor.typingTest.consent.collectedItems",
            cx,
        );
        let kept_out = section(
            "editor.typingTest.consent.notCollectedHeading",
            "editor.typingTest.consent.notCollectedItems",
            cx,
        );
        let footer = div()
            .flex()
            .justify_end()
            .gap(space(2.))
            .px(space(4.))
            .py(space(3.))
            .border_top_rem(1.)
            .border_color(palette.edge)
            .child({
                let cancel = cancel();
                Button::new("typing-consent-cancel", cx.t("common.cancel"))
                    .on_click(move |_, window, cx| cancel(window, cx))
            })
            .child(
                Button::new("typing-consent-accept", cx.t("editor.typingTest.consent.accept"))
                    .variant(ButtonVariant::AccentOutline)
                    .on_click(cx.listener(|this, _, _, cx| this.accept(cx))),
            );
        Modal::new("typing-consent", title.clone())
            .width(MODAL_TYPING)
            .on_close(cancel())
            .child(ModalHeader::new(title, "typing-consent-close", cancel()).style(ModalHeaderStyle::Divided))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(space(4.))
                    .px(space(5.))
                    .py(space(4.))
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content)
                    .child(collected)
                    .child(kept_out),
            )
            .child(footer)
            .into_any_element()
    }
}

impl Render for RecordDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div();
        }
        let title = cx.t("editor.typingTest.recordModalTitle");
        let dialog = cx.entity();
        let close = move || {
            let dialog = dialog.clone();
            move |_: &mut Window, cx: &mut gpui_kit::App| dialog.update(cx, Self::close)
        };
        let consent = self.consent.then(|| self.consent_modal(cx));
        let modal = Modal::new("typing-record", title.clone())
            .width(MODAL_TYPING)
            .on_close(close())
            .child(ModalHeader::new(title, "typing-record-close", close()).style(ModalHeaderStyle::Divided))
            .child(div().id("typing-record-body").child(self.body(cx)).test_support());
        div().child(modal).children(consent)
    }
}
