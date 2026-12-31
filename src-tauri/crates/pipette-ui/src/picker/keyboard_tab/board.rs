// SPDX-License-Identifier: GPL-2.0-or-later
//! The drawn keyboard and the bar below it: sources, zoom and layers.

use gpui_kit::component::input::Escape;

use super::super::one_line;
use super::*;

impl KeyboardTab {
    pub(super) fn board_pane(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let preview = self.preview();
        let named = preview.layer_names.get(self.layer as usize).filter(|name| !name.is_empty());
        let mut label = match named {
            Some(name) => name.clone(),
            None => {
                cx.t_args("editor.keymap.layerN", &Args::new().with("n", f64::from(self.layer))).to_string()
            }
        };
        if let Some(name) = preview.name.as_ref().filter(|_| self.props.loaded.is_some()) {
            label = format!("{label} \u{2014} {name}");
        }
        let label = SharedString::from(label);
        div()
            .flex_none()
            .px(space(5.))
            .pt(space(3.))
            .pb(space(2.))
            .rounded(RADIUS_XL)
            .border_rem(2.)
            .border_color(palette.edge_subtle)
            .bg(palette.surface_alt)
            .child(keyboard(&self.board, window, cx))
            .child(
                div()
                    .id("picker-layer-label")
                    .test_support()
                    .role(Role::Label)
                    .aria_label(label.clone())
                    .px(rem(5.))
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(palette.content_muted)
                    .child(label),
            )
    }

    pub(super) fn zoom_button(
        &self,
        id: &'static str,
        icon: IconName,
        key: &str,
        delta: f64,
        cx: &mut Context<Self>,
    ) -> Tooltip {
        let label = cx.t(key);
        let scale = self.scale();
        let disabled = if delta < 0. { scale <= MIN_SCALE } else { scale >= MAX_SCALE };
        let this = cx.entity().downgrade();
        let button = IconButton::new(id, icon, label.clone()).size(ICON_SM).disabled(disabled).on_click(
            move |_, _, cx| {
                cx.stop_propagation();
                this.update(cx, |this, cx| this.zoom_by(delta, cx)).ok();
            },
        );
        Tooltip::new(SharedString::from(format!("{id}-tip")), label, button)
    }

    pub(super) fn scale_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let size = rem(34.);
        match &self.zoom {
            Some((input, _)) => {
                let input =
                    Input::new(input).id("picker-scale-input").aria_label(cx.t("editor.keymap.zoomIn"));
                let input = gpui_kit::Styled::h(input, size)
                    .w(size)
                    .px(space(0.5))
                    .rounded(RADIUS_MD)
                    .border_rem(1.)
                    .text_size(TEXT_XS)
                    .text_color(palette.content);
                // Before the input and a dialog around the tab see the key.
                div()
                    .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                        cx.stop_propagation();
                        this.cancel_zoom(window, cx);
                    }))
                    .child(input)
                    .into_any_element()
            }
            None => {
                let value = SharedString::from(format!("{}", (self.scale() * 100.).round()));
                let content = palette.content;
                div()
                    .id("picker-scale")
                    .role(Role::Button)
                    .aria_label(value.clone())
                    .tab_index(0)
                    .cursor_pointer()
                    .flex()
                    .size(size)
                    .items_center()
                    .justify_center()
                    .rounded(RADIUS_MD)
                    .border_rem(1.)
                    .border_color(palette.edge)
                    .text_size(TEXT_XS)
                    .line_height(TEXT_XS)
                    .text_color(palette.content_secondary)
                    .hover(move |style| style.text_color(content))
                    .child(value)
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.edit_zoom(window, cx);
                    }))
                    .test_support()
                    .into_any_element()
            }
        }
    }

    pub(super) fn bottom_bar(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let browsing = self.browsing();
        let devices = if self.source == Source::Device && !self.browsing_devices {
            cx.t("editor.keymap.pickerBackToDevices")
        } else {
            cx.t("editor.keymap.pickerSourceDevice")
        };
        let files = if self.source == Source::File && self.props.loaded.is_some() {
            cx.t("editor.keymap.pickerBackToFiles")
        } else {
            cx.t("editor.keymap.pickerSourceFile")
        };
        let source_button =
            |id: &'static str, label: SharedString, source: Source, cx: &mut Context<Self>| {
                let active = self.source == source;
                let (hover, content) = (with_alpha(palette.surface_dim, 0.5), palette.content);
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .aria_selected(active)
                    .tab_index(0)
                    .cursor_pointer()
                    .rounded(RADIUS_MD)
                    .px(space(2.5))
                    .py(space(1.))
                    .font_weight(FontWeight::MEDIUM)
                    .map(|this| {
                        if active {
                            this.bg(palette.surface_dim).text_color(palette.content)
                        } else {
                            this.text_color(palette.content_muted)
                                .hover(move |style| style.bg(hover).text_color(content))
                        }
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.select_source(source, window, cx);
                    }))
                    .test_support()
            };
        let sources = div()
            .flex()
            .items_center()
            .gap(space(1.))
            .child(source_button("picker-source-device", devices, Source::Device, cx))
            .child(source_button("picker-source-file", files, Source::File, cx));
        let zoom = (!browsing).then(|| {
            let out =
                self.zoom_button("picker-zoom-out", IconName::ZoomOut, "editor.keymap.zoomOut", -0.1, cx);
            let field = self.scale_field(cx);
            let into = self.zoom_button("picker-zoom-in", IconName::ZoomIn, "editor.keymap.zoomIn", 0.1, cx);
            div().flex().items_center().gap(space(1.)).child(out).child(field).child(into)
        });
        let layers = (!browsing).then(|| {
            let preview = self.preview();
            let buttons: Vec<_> = (0..preview.layers)
                .map(|layer| {
                    let name = preview.layer_names.get(layer as usize).map(|n| n.trim()).unwrap_or_default();
                    let label = if name.is_empty() {
                        SharedString::from(layer.to_string())
                    } else {
                        SharedString::from(name.to_owned())
                    };
                    let active = self.layer == layer;
                    let hover = palette.surface_dim;
                    let button = div()
                        .id(SharedString::from(format!("picker-layer-{layer}")))
                        .role(Role::Button)
                        .aria_label(label.clone())
                        .aria_selected(active)
                        .tab_index(0)
                        .cursor_pointer()
                        .min_w(space(7.))
                        .max_w(space(20.))
                        .flex_shrink_0()
                        .map(one_line)
                        .text_center()
                        .rounded(RADIUS_MD)
                        .border_rem(1.)
                        .px(space(1.5))
                        .py(space(1.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .map(|this| {
                            if active {
                                this.border_color(palette.accent)
                                    .bg(palette.accent)
                                    .text_color(palette.content_inverse)
                            } else {
                                this.border_color(palette.edge)
                                    .bg(with_alpha(palette.surface, 0.2))
                                    .text_color(palette.content_muted)
                                    .hover(move |style| style.bg(hover))
                            }
                        })
                        .child(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.set_layer(layer, window, cx);
                        }))
                        .test_support()
                        .into_any_element();
                    let tip = SharedString::from(format!("picker-layer-tip-{layer}"));
                    Tooltip::new(tip, name.to_owned(), button).disabled(name.is_empty())
                })
                .collect();
            div()
                .id("picker-layers")
                .flex()
                .min_w_0()
                .items_center()
                .gap(space(1.))
                .overflow_x_scroll()
                .children(buttons)
        });
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(2.))
            .px(space(2.))
            .pb(space(1.))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .rounded(RADIUS)
            .child(sources)
            .children(zoom)
            .child(div().flex().min_w_0().justify_end().children(layers))
    }
}
