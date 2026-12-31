// SPDX-License-Identifier: GPL-2.0-or-later
//! The Code tab, the layer sidebar and the undo and redo rows.

use super::*;

impl KeyPopover {
    pub(super) fn code_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let field = self.code_field();
        let typed = self.hex.read(cx).value();
        let allowed = self.props.raw_allowed.clone();
        let state = field.state(&self.props.table, &typed, allowed.as_deref());
        let mono = cx.theme().mono_font_family.clone();
        let label = cx.t_args("editor.keymap.keyPopover.hexLabel", &Args::new().with("range", field.range()));
        let input = Input::new(&self.hex).id("popover-hex-input").aria_label(label.clone());
        let input = gpui_kit::Styled::h(input, rem(34.))
            .flex_1()
            .px(space(2.5))
            .py(space(1.5))
            .rounded(RADIUS)
            .border_rem(1.)
            .bg(palette.surface)
            .font_family(mono.clone())
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(palette.content);
        let line = |text: SharedString| div().text_color(palette.content_secondary).child(text);
        let name = state.name.clone().map(|name| {
            line(cx.t_args("editor.keymap.keyPopover.qmkLabel", &Args::new().with("value", name)))
        });
        let note = if state.refused {
            Some((palette.danger, "editor.keymap.keyPopover.macroCodeUnsupported"))
        } else {
            state.unnamed.then_some((palette.warning, "editor.keymap.keyPopover.unnamedCode"))
        };
        let note = note.map(|(color, key)| {
            let text = cx.t(key);
            div()
                .id("popover-code-note")
                .role(Role::Status)
                .aria_label(text.clone())
                .text_color(color)
                .child(text)
                .test_support()
        });
        let apply = cx.listener(|this, _, _, cx| this.apply_code(cx));
        div()
            .flex()
            .flex_col()
            .gap(space(3.))
            .child(
                div().child(div().mb(space(1.)).child(line(label))).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(space(1.))
                        .child(
                            div()
                                .font_family(mono)
                                .text_size(TEXT_SM)
                                .line_height(LINE_SM)
                                .text_color(palette.content_muted)
                                .child("0x"),
                        )
                        .child(input),
                ),
            )
            .children(name)
            .children(note)
            .child(
                div().flex().justify_end().child(
                    Button::new("popover-code-apply", cx.t("common.apply"))
                        .variant(ButtonVariant::Primary)
                        .disabled(!state.can_apply)
                        .on_click(move |event, window, cx| apply(event, window, cx)),
                ),
            )
            .into_any_element()
    }

    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let hover = palette.surface_dim;
        let buttons: Vec<_> = (0..self.props.layers)
            .map(|layer| {
                let active = self.props.current_layer == Some(layer);
                let name = self.props.layer_names.get(layer as usize).cloned().unwrap_or_default();
                let button = div()
                    .id(ElementId::Name(format!("popover-layer-{layer}").into()))
                    .role(Role::Button)
                    .aria_label(SharedString::from(layer.to_string()))
                    .aria_selected(active)
                    .tab_index(0)
                    .cursor_pointer()
                    .flex()
                    .w(space(8.))
                    .flex_shrink_0()
                    .justify_center()
                    .py(space(1.5))
                    .rounded(RADIUS_MD)
                    .border_rem(1.)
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
                    .child(SharedString::from(layer.to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.props.current_layer != Some(layer) {
                            cx.emit(PopoverEvent::Layer(layer));
                        }
                    }))
                    .test_support()
                    .into_any_element();
                let tip = ElementId::Name(format!("popover-layer-tip-{layer}").into());
                let disabled = name.is_empty();
                Tooltip::new(tip, name, button).side(TipSide::Right).disabled(disabled)
            })
            .collect();
        div()
            .id("popover-layer-sidebar")
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(rem(SIDEBAR_WIDTH))
            .flex()
            .flex_col()
            .gap(space(1.))
            .p(space(2.))
            .overflow_y_scroll()
            .border_r(rem(1.))
            .border_color(palette.edge_subtle)
            .children(buttons)
            .test_support()
            .into_any_element()
    }

    pub(super) fn history(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (previous, next) = (self.props.previous, self.props.next);
        if previous.is_none() && next.is_none() {
            return None;
        }
        let palette = cx.palette();
        let (hover, content) = (palette.surface_dim, palette.content);
        let row = |id: &'static str,
                   icon: IconName,
                   label: SharedString,
                   code: i64,
                   event: PopoverEvent,
                   cx: &mut Context<Self>| {
            let name = SharedString::from(self.props.table.serialize(code));
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(SharedString::from(format!("{label} {name}")))
                .tab_index(0)
                .cursor_pointer()
                .flex()
                .w_full()
                .items_center()
                .gap(space(2.))
                .rounded(RADIUS)
                .px(space(2.))
                .py(space(1.))
                .text_color(palette.content_secondary)
                .hover(move |style| style.bg(hover).text_color(content))
                .child(Icon::new(icon).size(ICON_SM))
                .child(label)
                .child(
                    div()
                        .ml_auto()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(palette.content_muted)
                        .child(name),
                )
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(event.clone())))
                .test_support()
        };
        let undo = previous.map(|code| {
            let label = cx.t("editor.keymap.keyPopover.undo");
            row("popover-undo", IconName::Undo2, label, code, PopoverEvent::Undo, cx)
        });
        let redo = next.map(|code| {
            let label = cx.t("editor.keymap.keyPopover.redo");
            row("popover-redo", IconName::Redo2, label, code, PopoverEvent::Redo, cx)
        });
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(space(0.5))
                .px(space(3.))
                .py(space(1.5))
                .border_top_rem(1.)
                .border_color(palette.edge_subtle)
                .children(undo)
                .children(redo)
                .into_any_element(),
        )
    }
}
