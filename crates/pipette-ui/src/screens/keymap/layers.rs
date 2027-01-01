// SPDX-License-Identifier: GPL-2.0-or-later
//! The list of layers with their names (LayerListPanel.tsx): a number
//! switches to the layer and previews it under the pointer, a click on the
//! name renames it in place.

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, AppContext as _, Context, ElementId, Entity, EventEmitter,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Rems, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    ease_in_out,
};

use super::shows::Shows;
use super::toolbar::COLUMN_WIDTH;
use crate::assets::IconName;
use crate::components::{Confirmed, IconButton, NameInput, RemStyled as _, Tooltip};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{ICON_SM, LINE_XS, RADIUS_MD, RADIUS_XL, TEXT_XS, rem, space};
use crate::state::app_state;
use crate::theme::{ActivePalette as _, color::with_alpha};

/// How long the list takes to fold or open (`duration-200`).
const FOLD: Duration = Duration::from_millis(200);

/// The room the list takes, which slides when it is folded or opened.
#[derive(Default)]
pub(super) struct Fold {
    open: Option<bool>,
    /// How often it was folded or opened while shown.
    turns: u64,
}

impl Fold {
    /// `list` in the room it has this frame. The list itself is drawn at the
    /// width it is going to.
    pub(super) fn frame(&mut self, open: bool, list: AnyElement) -> AnyElement {
        if self.open.replace(open).is_some_and(|was| was != open) {
            self.turns += 1;
        }
        let (from, to) = if open { (COLUMN_WIDTH, WIDTH) } else { (WIDTH, COLUMN_WIDTH) };
        let frame = div()
            .id("layer-panel-frame")
            .test_support()
            .flex()
            .flex_none()
            .h_full()
            .overflow_hidden()
            .child(list);
        if self.turns == 0 {
            return frame.w(rem(to)).into_any_element();
        }
        let slide = Animation::new(FOLD).with_easing(ease_in_out);
        frame
            .with_animation(("layer-fold", self.turns), slide, move |frame, delta| {
                frame.w(rem(from + (to - from) * delta))
            })
            .into_any_element()
    }

    /// The width the list is drawn at.
    pub(super) fn list_width(open: bool) -> Rems {
        rem(if open { WIDTH } else { COLUMN_WIDTH })
    }
}

/// The longest layer name.
const MAX_NAME_LENGTH: usize = 32;
const WIDTH: f32 = 176.;

/// The pointer on the layer numbers.
pub(super) enum LayerPanelEvent {
    Hover(u8),
    HoverEnd,
}

struct Rename {
    layer: usize,
    input: Entity<InputState>,
    _events: Subscription,
}

pub(super) struct LayerPanel {
    /// What was last drawn of the session.
    shows: Shows,
    rename: Option<Rename>,
    renamed: Confirmed<usize>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<LayerPanelEvent> for LayerPanel {}

/// The names shown for the layers: the keyboard's, or "Layer N".
pub(super) fn layer_label(names: &[String], layer: usize, cx: &gpui_kit::App) -> SharedString {
    match names.get(layer).filter(|name| !name.is_empty()) {
        Some(name) => name.clone().into(),
        None => cx.t_args("editor.keymap.layerN", &Args::new().with("n", layer as f64)),
    }
}

impl LayerPanel {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let state = app_state(cx);
        let (session, editor) = (state.session.clone(), state.editor.clone());
        let subscriptions = [
            cx.observe(&session, |this: &mut Self, session, cx| {
                let shows = Shows::of(session.read(cx).snapshot());
                if shows != this.shows {
                    this.shows = shows;
                    cx.notify();
                }
            }),
            cx.observe(&editor, |_, _, cx| cx.notify()),
        ];
        Self {
            rename: None,
            renamed: Confirmed::default(),
            shows: Shows::default(),
            _subscriptions: subscriptions,
        }
    }

    fn start_rename(&mut self, layer: usize, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let label = cx.t_args("editor.keymap.layerN", &Args::new().with("n", layer as f64));
        let name = name.to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name).placeholder(label));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit(cx),
            _ => {}
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.rename = Some(Rename { layer, input, _events: events });
        cx.emit(LayerPanelEvent::HoverEnd);
        cx.notify();
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.take() else { return };
        let typed = rename.input.read(cx).value();
        let name: String = typed.trim().chars().take(MAX_NAME_LENGTH).collect();
        let state = app_state(cx);
        let current = state
            .session
            .read(cx)
            .snapshot()
            .keyboard
            .as_ref()
            .and_then(|k| k.layer_names().get(rename.layer).cloned())
            .unwrap_or_default();
        if name != current {
            let editor = state.editor.clone();
            editor.update(cx, |editor, cx| editor.set_layer_name(rename.layer, name, cx));
            self.renamed.mark(rename.layer, cx);
        }
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.rename = None;
        cx.notify();
    }
}

impl Render for LayerPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let state = app_state(cx);
        let snapshot = state.session.read(cx).snapshot().clone();
        let editor = state.editor.clone();
        let current = usize::from(editor.read(cx).layer());
        let open = editor.read(cx).layer_panel_open(cx);
        let Some(keyboard) = snapshot.keyboard.clone() else { return div() };
        let names = keyboard.layer_names();
        let renamable = snapshot.connection.mode().is_some_and(|m| keyboard.capabilities(m).edit_keymap);

        let rows = (0..keyboard.layers() as usize).map(|layer| {
            let active = layer == current;
            let switch = editor.clone();
            let number = div()
                .id(("layer-num", layer))
                .test_support()
                .role(gpui_kit::Role::Button)
                .aria_label(layer.to_string())
                .aria_selected(active)
                .flex_shrink_0()
                .w(space(8.))
                .flex()
                .items_center()
                .justify_center()
                .py(space(1.5))
                .rounded(RADIUS_MD)
                .border_rem(1.)
                .cursor_pointer()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .map(|this| {
                    if active {
                        this.border_color(palette.accent)
                            .bg(palette.accent)
                            .text_color(palette.content_inverse)
                    } else {
                        this.border_color(palette.edge)
                            .bg(with_alpha(palette.surface, 0.2))
                            .text_color(palette.content_muted)
                            .hover(move |style| style.bg(palette.surface_dim))
                    }
                })
                .on_click(move |_, _, cx| {
                    let layer = u8::try_from(layer).unwrap_or(u8::MAX);
                    switch.update(cx, |editor, cx| editor.set_layer(layer, cx));
                })
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if let Ok(layer) = u8::try_from(layer)
                        && *hovered
                        && this.rename.is_none()
                    {
                        cx.emit(LayerPanelEvent::Hover(layer));
                    }
                }))
                .child(layer.to_string());

            let editing = self.rename.as_ref().filter(|r| r.layer == layer && open);
            let label = layer_label(&names, layer, cx);
            let name = names.get(layer).cloned().unwrap_or_default();
            let content = match editing {
                Some(rename) => div()
                    .w_full()
                    .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            window.prevent_default();
                            this.cancel(cx);
                        }
                    }))
                    .child(NameInput::new(("layer-name-input", layer), &rename.input, label.clone()).small()),
                None => div()
                    .truncate()
                    .text_color(if active { palette.content } else { palette.content_secondary })
                    .child(label.clone()),
            };
            let name_box = div()
                .id(("layer-name", layer))
                .test_support()
                .aria_label(label)
                .relative()
                .flex_1()
                .min_w_0()
                .px(space(3.))
                .py(space(1.5))
                .rounded(RADIUS_MD)
                .border_rem(1.)
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .map(|this| {
                    if active {
                        this.border_color(with_alpha(palette.accent, 0.5))
                            .bg(with_alpha(palette.accent, 0.05))
                    } else {
                        this.border_color(palette.edge)
                            .bg(with_alpha(palette.surface, 0.2))
                            .hover(move |style| style.border_color(with_alpha(palette.content_muted, 0.3)))
                    }
                })
                .when(renamable && editing.is_none(), |this| {
                    this.role(gpui_kit::Role::Button).cursor_pointer().on_click(
                        cx.listener(move |this, _, window, cx| this.start_rename(layer, &name, window, cx)),
                    )
                })
                .on_hover(cx.listener(|_, hovered: &bool, _, cx| {
                    if *hovered {
                        cx.emit(LayerPanelEvent::HoverEnd);
                    }
                }))
                .child(content)
                .children(self.renamed.frame(&layer, RADIUS_MD, cx));
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(space(1.5))
                .child(number)
                .when(open, |row| row.child(name_box))
        });
        let rows: Vec<_> = rows.collect();

        let toggle_label =
            cx.t(if open { "editor.keymap.collapseLayers" } else { "editor.keymap.expandLayers" });
        let toggle_editor = editor.clone();
        let icon = if open { IconName::ChevronsLeft } else { IconName::ChevronsRight };
        let id = if open { "layer-panel-collapse" } else { "layer-panel-expand" };
        let toggle =
            IconButton::new(id, icon, toggle_label.clone()).size(ICON_SM).on_click(move |_, _, cx| {
                toggle_editor.update(cx, |editor, cx| editor.set_layer_panel_open(!open, cx));
            });
        let width = Fold::list_width(open);
        div()
            .flex_shrink_0()
            .h_full()
            .w(width)
            .flex()
            .flex_col()
            .p(space(2.))
            .rounded(RADIUS_XL)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.picker_bg)
            .child(
                div()
                    .id(ElementId::Name("layer-list".into()))
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .id("layer-rows")
                            .flex()
                            .flex_col()
                            .gap(space(1.))
                            .pb(space(1.))
                            .on_hover(cx.listener(|_, hovered: &bool, _, cx| {
                                if !*hovered {
                                    cx.emit(LayerPanelEvent::HoverEnd);
                                }
                            }))
                            .children(rows),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .child(
                        div()
                            .border_top_rem(1.)
                            .border_color(palette.edge)
                            .when(!open, |line| line.max_w(space(8.))),
                    )
                    .child(div().flex().pt(space(2.)).child(Tooltip::new(
                        "layer-panel-toggle-tip",
                        toggle_label,
                        toggle,
                    ))),
            )
    }
}
