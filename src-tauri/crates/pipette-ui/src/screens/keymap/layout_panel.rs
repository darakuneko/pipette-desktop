// SPDX-License-Identifier: GPL-2.0-or-later
//! The Menu panel below its button (KeycodesOverlayPanel.tsx): the layout
//! options, and of the settings tab the keyboard's zoom, Auto Move, the layer
//! hover preview, Quick Select, the View Matrix and the lock. Its other rows
//! and the Save tab are not built yet.

use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div,
};
use pipette_js_json::Value;
use pipette_session::{Keyboard, Mode};

use crate::components::{
    Button, ButtonVariant, Checkbox, NumberEvent, NumberInput, NumberState, RemStyled as _, Select,
    SelectKind, SelectOption, TabBar, TabStyle, ToggleRow, new_number_state,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_LG, TEXT_SM, TEXT_XS, space};
use crate::state::{app_state, layout_options};
use crate::theme::{ActivePalette as _, color::with_alpha};
use crate::zoom::{ZOOM_FACTOR_MAX, ZOOM_FACTOR_MIN};

/// What a row of the panel opens.
pub(super) enum LayoutPanelEvent {
    OpenPreviewSettings,
    OpenViewMatrix,
}

pub(super) struct LayoutPanel {
    tab: SharedString,
    zoom: Entity<NumberState>,
    scroll: ScrollHandle,
    _subscriptions: [Subscription; 4],
}

impl EventEmitter<LayoutPanelEvent> for LayoutPanel {}

/// The zoom the panel shows: the keyboard's own, else the app's.
fn shown_zoom(cx: &gpui_kit::App) -> i64 {
    let state = app_state(cx);
    let snapshot = state.session.read(cx).snapshot();
    let own = snapshot.settings.as_ref().and_then(|s| s.prefs.key_editor_zoom);
    let app = state.config.read(cx).number("zoomFactor");
    own.or(app).map_or(100, |z| z.round() as i64)
}

impl LayoutPanel {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let range = i64::from(ZOOM_FACTOR_MIN)..=i64::from(ZOOM_FACTOR_MAX);
        let value = shown_zoom(cx);
        let zoom = new_number_state(window, cx, value, range);
        let state = app_state(cx);
        let (session, config, editor) = (state.session.clone(), state.config.clone(), state.editor.clone());
        let subscriptions = [
            cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&config, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe(&editor, |_, _, cx| cx.notify()),
            cx.subscribe(&zoom, |_, _, event: &NumberEvent, cx| {
                if let NumberEvent::Commit(value) = *event {
                    let editor = app_state(cx).editor.clone();
                    let percent = u32::try_from(value).unwrap_or(ZOOM_FACTOR_MIN);
                    editor.update(cx, |editor, cx| editor.set_key_editor_zoom(percent, cx));
                }
            }),
        ];
        Self { tab: "layout".into(), zoom, scroll: ScrollHandle::new(), _subscriptions: subscriptions }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = shown_zoom(cx);
        self.zoom.update(cx, |zoom, cx| {
            if zoom.value() != value {
                zoom.set_value(value, window, cx);
            }
        });
        cx.notify();
    }

    fn row(cx: &gpui_kit::App) -> gpui_kit::Div {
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
    }

    fn label(text: SharedString, cx: &gpui_kit::App) -> gpui_kit::Div {
        div()
            .min_w_0()
            .truncate()
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .font_weight(FontWeight::MEDIUM)
            .text_color(cx.palette().content)
            .child(text)
    }

    fn options_tab(&self, keyboard: &Keyboard, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let values = app_state(cx).editor.read(cx).layout_values(keyboard);
        let options = layout_options(keyboard);
        // Every select is as wide as the widest choice of any of them.
        let choices_of_all: Vec<SelectOption> = options
            .iter()
            .filter(|option| option.labels.len() > 2)
            .flat_map(|option| option.labels.iter().skip(1))
            .map(|label| SelectOption::new(label.clone(), label.clone()))
            .collect();
        options
            .into_iter()
            .map(|option| {
                let index = option.index;
                let value = values.get(&index).copied().unwrap_or(0);
                let name: SharedString = option.labels.first().cloned().unwrap_or_default().into();
                let set = move |value: u32, cx: &mut gpui_kit::App| {
                    let editor = app_state(cx).editor.clone();
                    editor.update(cx, |editor, cx| editor.set_layout_option(index, value, cx));
                };
                if option.labels.len() <= 2 {
                    let checked = value == 1;
                    let next = u32::from(!checked);
                    Self::row(cx)
                        .id(("layout-option", index as usize))
                        .test_support()
                        .cursor_pointer()
                        .on_click(move |_, _, cx| set(next, cx))
                        .child(Self::label(name.clone(), cx))
                        .child(
                            div()
                                .id(("layout-option-box", index as usize))
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(
                                    Checkbox::new(("layout-check", index as usize), name, checked)
                                        .hide_label()
                                        .native()
                                        .on_change(move |on, _, cx| set(u32::from(on), cx)),
                                ),
                        )
                        .into_any_element()
                } else {
                    let choices: Vec<SelectOption> = option
                        .labels
                        .iter()
                        .skip(1)
                        .enumerate()
                        .map(|(i, label)| SelectOption::new(i.to_string(), label.clone()))
                        .collect();
                    let select = Select::new(
                        ("layout-select-option", index as usize),
                        name.clone(),
                        choices,
                        value.to_string(),
                    )
                    .kind(SelectKind::Panel)
                    .sized_by(choices_of_all.clone())
                    .on_change(move |chosen, _, cx| {
                        if let Ok(value) = chosen.parse() {
                            set(value, cx);
                        }
                    });
                    Self::row(cx).child(Self::label(name, cx)).child(select).into_any_element()
                }
            })
            .collect()
    }

    /// A row with an Edit button that shows whether its setting is on
    /// (OverlaySettingsCard.tsx).
    fn card(
        id: &'static str,
        label: SharedString,
        on: bool,
        opens: fn() -> LayoutPanelEvent,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let edit = cx.t("common.edit");
        let state = cx.t(if on { "common.on" } else { "common.off" });
        let button = Button::new(id, edit.clone())
            .aria_label(format!("{edit} ({state})"))
            .variant(if on { ButtonVariant::AccentOutlineXs } else { ButtonVariant::OutlineXs })
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(opens())));
        Self::row(cx).child(Self::label(label, cx)).child(button).into_any_element()
    }

    fn tools_tab(&self, keyboard: &Keyboard, mode: Mode, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let palette = cx.palette();
        let state = app_state(cx);
        let editor = state.editor.clone();
        let auto_advance = editor.read(cx).auto_advance(cx);
        let status_known = keyboard.unlock_status_known();
        let unlocked = keyboard.unlocked();
        let zoom = Self::row(cx)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(space(0.5))
                    .child(Self::label(cx.t("editorSettings.keyEditorZoom"), cx))
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .line_height(LINE_XS)
                            .text_color(palette.content_muted)
                            .child(cx.t("settings.zoomLevelWarning")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space(1.5))
                    .child(NumberInput::new(
                        "key-editor-zoom",
                        &self.zoom,
                        cx.t("editorSettings.keyEditorZoom"),
                    ))
                    .child(div().text_size(TEXT_XS).text_color(palette.content_muted).child("%")),
            )
            .into_any_element();
        let toggle = editor.clone();
        let auto = ToggleRow::new("auto-advance-row", cx.t("editor.autoAdvance"), auto_advance)
            .on_change(move |on, _, cx| {
                toggle.update(cx, |editor, cx| editor.set_auto_advance(on, cx));
            })
            .into_any_element();
        let mut rows = vec![zoom, auto];
        let settings = state.session.read(cx).snapshot().settings.clone();
        if let Some(settings) = settings {
            let prefs = &settings.prefs;
            let (preview, quick_select, wires) =
                (prefs.layer_hover_preview, prefs.quick_select, prefs.view_matrix_wires);
            rows.push(Self::card(
                "overlay-layer-hover-preview-edit",
                cx.t("editorSettings.layerHoverPreview"),
                preview,
                || LayoutPanelEvent::OpenPreviewSettings,
                cx,
            ));
            let save = editor.clone();
            rows.push(
                ToggleRow::new("quick-select-row", cx.t("editorSettings.quickSelect"), quick_select)
                    .on_change(move |on, _, cx| {
                        save.update(cx, |editor, cx| editor.save_setting("quickSelect", Value::Bool(on), cx));
                    })
                    .into_any_element(),
            );
            rows.push(Self::card(
                "overlay-view-matrix-edit",
                cx.t("editor.viewMatrix.label"),
                wires,
                || LayoutPanelEvent::OpenViewMatrix,
                cx,
            ));
        }
        if mode == Mode::Device {
            let lock = editor.clone();
            let text = cx.t(if unlocked { "security.lock" } else { "security.unlock" });
            let button = Button::new("lock-button", text)
                .variant(ButtonVariant::OutlineXs)
                .disabled(!unlocked && !status_known)
                .on_click(move |_, _, cx| {
                    lock.update(cx, |editor, cx| {
                        if unlocked {
                            editor.lock(cx);
                        } else {
                            editor.request_unlock(cx);
                        }
                    });
                });
            rows.push(
                Self::row(cx)
                    .child(Self::label(cx.t("settings.security"), cx))
                    .child(button)
                    .into_any_element(),
            );
        }
        rows
    }
}

impl Render for LayoutPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = app_state(cx).session.read(cx).snapshot().clone();
        let (Some(keyboard), Some(mode)) = (snapshot.keyboard.clone(), snapshot.connection.mode()) else {
            return div();
        };
        let has_options = !layout_options(&keyboard).is_empty();
        let tab = if has_options { self.tab.clone() } else { "tools".into() };
        let tabs = has_options.then(|| {
            TabBar::new("overlay-tabs", tab.clone())
                .style(TabStyle::Overlay)
                .tab("layout", cx.t("editorSettings.tabLayout"))
                .tab("tools", cx.t("editorSettings.tabTools"))
                .on_change(cx.listener(|this, tab: &SharedString, _, cx| {
                    this.tab = tab.clone();
                    cx.notify();
                }))
        });
        let rows = if tab == "layout" {
            self.options_tab(&keyboard, cx)
        } else {
            self.tools_tab(&keyboard, mode, cx)
        };
        div().flex().flex_col().size_full().children(tabs).child(
            div()
                .id("overlay-panel-content")
                .test_support()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(div().flex().flex_col().gap(space(2.)).px(space(4.)).py(space(3.)).children(rows)),
        )
    }
}
