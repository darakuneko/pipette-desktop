// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings of the layer hover preview, per keyboard: on or off, the dwell
//! before a preview shows, and switching to the previewed layer once it has
//! stayed. A number is saved when Enter is pressed or the field is left.

use std::ops::RangeInclusive;

use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FontWeight, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use pipette_js_json::Value;

use crate::components::{
    Modal, ModalHeader, ModalHeaderStyle, NumberEvent, NumberInput, NumberState, RemStyled as _, ToggleRow,
    new_number_state,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, MODAL_SM, RADIUS_LG, TEXT_SM, TEXT_XS, space};
use crate::state::app_state;
use crate::theme::{ActivePalette as _, color::with_alpha};

const DELAY_KEY: &str = "layerHoverPreviewDelayMs";
const SWITCH_AFTER_KEY: &str = "layerHoverAutoSwitchMs";
/// The dwells that can be set before a preview shows, in milliseconds.
const DELAY_RANGE: RangeInclusive<i64> = 0..=2000;
/// The times that can be set before a preview switches to its layer, in
/// milliseconds.
const SWITCH_AFTER_RANGE: RangeInclusive<i64> = 300..=5000;

/// The dialog asks to be closed.
pub(super) struct Closed;

/// The keyboard's saved values.
struct Saved {
    enabled: bool,
    delay: i64,
    auto_switch: bool,
    switch_after: i64,
}

fn saved(cx: &App) -> Saved {
    let settings = app_state(cx).editor.read(cx).settings(cx);
    settings.map_or(Saved { enabled: true, delay: 300, auto_switch: false, switch_after: 1000 }, |s| Saved {
        enabled: s.prefs.layer_hover_preview,
        delay: s.prefs.layer_hover_preview_delay_ms as i64,
        auto_switch: s.prefs.layer_hover_auto_switch,
        switch_after: s.prefs.layer_hover_auto_switch_ms as i64,
    })
}

fn save(key: &'static str, value: Value, cx: &mut App) {
    let editor = app_state(cx).editor.clone();
    editor.update(cx, |editor, cx| editor.save_setting(key, value, cx));
}

pub(super) struct PreviewDialog {
    delay: Entity<NumberState>,
    switch_after: Entity<NumberState>,
    _subscriptions: [Subscription; 4],
}

impl EventEmitter<Closed> for PreviewDialog {}

impl PreviewDialog {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let values = saved(cx);
        let delay = new_number_state(window, cx, values.delay, DELAY_RANGE);
        let switch_after = new_number_state(window, cx, values.switch_after, SWITCH_AFTER_RANGE);
        let session = app_state(cx).session.clone();
        let commit = |key: &'static str| {
            move |_: &mut Self, _, event: &NumberEvent, cx: &mut Context<Self>| {
                if let NumberEvent::Commit(value) = *event {
                    save(key, Value::Number(value as f64), cx);
                }
            }
        };
        let subscriptions = [
            cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&app_state(cx).editor.clone(), window, |this, _, window, cx| {
                this.follow(window, cx);
            }),
            cx.subscribe(&delay, commit(DELAY_KEY)),
            cx.subscribe(&switch_after, commit(SWITCH_AFTER_KEY)),
        ];
        Self { delay, switch_after, _subscriptions: subscriptions }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let values = saved(cx);
        for (state, value) in [(&self.delay, values.delay), (&self.switch_after, values.switch_after)] {
            state.update(cx, |state, cx| {
                if state.value() != value {
                    state.set_value(value, window, cx);
                }
            });
        }
        cx.notify();
    }

    fn milliseconds(
        id: &'static str,
        label: SharedString,
        state: &Entity<NumberState>,
        disabled: bool,
        cx: &App,
    ) -> AnyElement {
        let palette = cx.palette();
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(4.))
            .px(space(4.))
            .py(space(3.))
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(with_alpha(palette.surface, 0.2))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .font_weight(FontWeight::MEDIUM)
                    .child(label.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space(1.5))
                    .child(NumberInput::new(id, state, label).disabled(disabled))
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .line_height(LINE_XS)
                            .text_color(palette.content_muted)
                            .child(cx.t("editorSettings.layerPreview.ms")),
                    ),
            )
            .into_any_element()
    }
}

impl Render for PreviewDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let values = saved(cx);
        let title = cx.t("editorSettings.layerHoverPreview");
        let close = cx.entity().downgrade();
        let dismiss = close.clone();
        let header = ModalHeader::new(title.clone(), "layer-preview-settings-close", move |_, cx| {
            close.update(cx, |_, cx| cx.emit(Closed)).ok();
        })
        .style(ModalHeaderStyle::Tabbed);
        let header = div().pb(space(3.)).border_bottom_rem(1.).border_color(cx.palette().edge).child(header);
        let enabled = ToggleRow::new(
            "layer-preview-enabled",
            cx.t("editorSettings.layerPreview.enabled"),
            values.enabled,
        )
        .on_change(|on, _, cx| save("layerHoverPreview", Value::Bool(on), cx));
        let auto_switch = ToggleRow::new(
            "layer-preview-auto-switch",
            cx.t("editorSettings.layerPreview.autoSwitch"),
            values.auto_switch,
        )
        .description(cx.t("editorSettings.layerPreview.autoSwitchHint"))
        .disabled(!values.enabled)
        .on_change(|on, _, cx| save("layerHoverAutoSwitch", Value::Bool(on), cx));
        let delay = Self::milliseconds(
            "layer-preview-delay",
            cx.t("editorSettings.layerPreview.delay"),
            &self.delay,
            !values.enabled,
            cx,
        );
        let switch_after = Self::milliseconds(
            "layer-preview-auto-switch-delay",
            cx.t("editorSettings.layerPreview.autoSwitchDelay"),
            &self.switch_after,
            !values.enabled || !values.auto_switch,
            cx,
        );
        Modal::new("layer-preview-settings", title)
            .width(MODAL_SM)
            .on_close(move |_, cx| {
                dismiss.update(cx, |_, cx| cx.emit(Closed)).ok();
            })
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(space(2.))
                    .px(space(5.))
                    .py(space(4.))
                    .child(enabled)
                    .child(delay)
                    .child(auto_switch)
                    .child(switch_after),
            )
    }
}
