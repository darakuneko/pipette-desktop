// SPDX-License-Identifier: GPL-2.0-or-later
//! The Key tab: the wrapper mode, layer and modifier rows, the search box and
//! its results.

use super::super::one_line;
use super::*;

impl KeyPopover {
    /// A small choice button: a mode, a layer or a modifier.
    pub(super) fn chip(
        id: String,
        label: SharedString,
        active: bool,
        disabled: bool,
        cx: &App,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let palette = cx.palette();
        let hover = palette.edge;
        let (fill, text) = if active {
            (palette.accent, palette.content_inverse)
        } else if disabled {
            (palette.surface_dim, palette.content_muted)
        } else {
            (palette.surface_dim, palette.content_secondary)
        };
        let accent = palette.accent;
        div()
            .id(ElementId::Name(id.into()))
            .role(Role::Button)
            .aria_label(label.clone())
            .rounded(RADIUS)
            .px(space(2.))
            .py(space(0.5))
            .border_rem(1.)
            .border_color(with_alpha(accent, 0.))
            .font_weight(FontWeight::MEDIUM)
            .bg(fill)
            .text_color(text)
            .when(!disabled, |this| {
                this.cursor_pointer().tab_index(0).focus_visible(|s| s.border_color(accent))
            })
            .when(disabled, |this| this.cursor_not_allowed())
            .when(!active && !disabled, |this| this.hover(move |style| style.bg(hover)))
            .child(label)
    }

    pub(super) fn section(cx: &App) -> gpui_kit::Div {
        div().px(space(3.)).border_bottom_rem(1.).border_color(cx.palette().edge_subtle)
    }

    pub(super) fn mode_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chips: Vec<_> = Mode::BUTTONS
            .into_iter()
            .map(|(mode, id, key)| {
                let active = self.model.mode() == mode;
                Self::chip(format!("popover-mode-{id}"), cx.t(key), active, false, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let table = this.props.table.clone();
                        let effects = this.model.press_mode(&table, mode);
                        this.send(effects, cx);
                    }))
                    .test_support()
            })
            .collect();
        Self::section(cx).flex().gap(space(1.)).py(space(1.5)).children(chips).into_any_element()
    }

    pub(super) fn layer_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chips: Vec<_> = (0..self.props.layers)
            .map(|layer| {
                let active = self.model.layer() == i64::from(layer);
                let label = SharedString::from(layer.to_string());
                Self::chip(format!("layer-btn-{layer}"), label, active, false, cx)
                    .aria_selected(active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let table = this.props.table.clone();
                        let effects = this.model.press_layer(&table, i64::from(layer));
                        this.send(effects, cx);
                    }))
                    .test_support()
            })
            .collect();
        Self::section(cx)
            .py(space(2.))
            .child(
                div()
                    .mb(space(1.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.palette().content_secondary)
                    .child(cx.t("editor.keymap.keyPopover.layerLabel")),
            )
            .child(div().flex().flex_wrap().gap(space(1.)).children(chips))
            .into_any_element()
    }

    pub(super) fn modifier_rows(&self, cx: &mut Context<Self>) -> AnyElement {
        let mask = self.model.mod_mask(&self.props.table);
        let right_side = mask & RIGHT_BIT != 0;
        let any = mask & 0x0f != 0;
        // The groups are named as in the React strip, which has no text keys.
        let rows: Vec<_> =
            [(false, "popover-mods-left", "Left modifiers"), (true, "popover-mods-right", "Right modifiers")]
                .into_iter()
                .map(|(right, id, name)| {
                    let disabled = any && right != right_side;
                    let chips: Vec<_> = MOD_NAMES
                        .iter()
                        .enumerate()
                        .map(|(bit, key)| {
                            let active = right == right_side && mask & (1 << bit) != 0;
                            let label = format!("{}{key}", if right { "R" } else { "L" });
                            let pressed = if active { Toggled::True } else { Toggled::False };
                            Self::chip(format!("mod-{label}"), label.into(), active, disabled, cx)
                                .aria_toggled(pressed)
                                .when(!disabled, |this| {
                                    this.on_click(cx.listener(move |this, _, _, cx| {
                                        let table = this.props.table.clone();
                                        let effects = this.model.press_modifier(&table, bit, right);
                                        this.send(effects, cx);
                                    }))
                                })
                                .test_support()
                                .a11y_disabled(disabled)
                        })
                        .collect();
                    div()
                        .id(id)
                        .role(Role::Group)
                        .aria_label(name)
                        .flex()
                        .gap(space(1.))
                        .children(chips)
                        .test_support()
                })
                .collect();
        Self::section(cx).flex().flex_col().gap(space(1.)).py(space(2.)).children(rows).into_any_element()
    }

    pub(super) fn result(&mut self, entry: &SearchEntry, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let hover = palette.surface_dim;
        let accent = palette.accent;
        let keycode = entry.keycode.clone();
        let detail = SharedString::from(entry.detail.clone());
        let label = SharedString::from(entry.label.clone());
        let name = SharedString::from(format!("{label} {detail}"));
        let id = ElementId::Name(format!("popover-result-{}", entry.keycode.qmk_id).into());
        let mono = cx.theme().mono_font_family.clone();
        let bubble = self.bubble.clone();
        let area = Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let (measure, hovered_area) = (area.clone(), area.clone());
        let hovered_detail = detail.clone();
        // The layout says whether the text was cut.
        let text = StyledText::new(detail);
        let layout = text.layout().clone();
        self.details.insert(entry.keycode.qmk_id.to_string(), layout.clone());
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name)
            .tab_index(0)
            .cursor_pointer()
            .flex()
            .flex_shrink_0()
            .w_full()
            .items_center()
            .gap(space(2.))
            .rounded(RADIUS)
            .px(space(2.))
            .py(space(1.5))
            .border_rem(1.)
            .border_color(with_alpha(accent, 0.))
            .focus(|style| style.border_color(accent))
            .hover(move |style| style.bg(hover))
            .child(
                div()
                    .flex_none()
                    .min_w(space(15.))
                    .font_family(mono)
                    .font_weight(FontWeight::MEDIUM)
                    .when(entry.remapped, |this| this.text_color(palette.key_label_remap))
                    .child(label),
            )
            .child(
                one_line(div())
                    .id("detail")
                    .min_w_0()
                    .text_color(palette.content_secondary)
                    .on_prepaint(move |bounds, _, _| measure.set(bounds))
                    .on_hover(move |hovered, window, cx| {
                        let cut = *hovered && layout.text() != *hovered_detail;
                        bubble.update(cx, |bubble, cx| {
                            if cut {
                                let text = hovered_detail.clone();
                                bubble.show_detail(text, hovered_area.get(), window, cx);
                            } else {
                                bubble.hide(cx);
                            }
                        });
                    })
                    .child(text),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.bubble.update(cx, KeycodeBubble::hide);
                let table = this.props.table.clone();
                let effects = this.model.pick(&table, &keycode);
                window.focus(&this.focus, cx);
                this.send(effects, cx);
            }))
            .test_support()
            .into_any_element()
    }

    pub(super) fn results_list(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.details.clear();
        let Some((query, picked)) = self.model.query().map(|(q, p)| (q.to_owned(), p)) else {
            return Vec::new();
        };
        let entries = self.search_entries(cx);
        let found = if picked { Vec::new() } else { search(&entries, &query) };
        if !found.is_empty() {
            return found.into_iter().map(|at| self.result(&entries[at], cx)).collect();
        }
        if query.trim().is_empty() {
            return Vec::new();
        }
        let palette = cx.palette();
        let note = div()
            .w_full()
            .rounded(RADIUS)
            .px(space(2.))
            .py(space(3.))
            .text_center()
            .text_color(palette.content_muted);
        let args = Args::new().with("key", query);
        let selected = cx.t_args("editor.keymap.keyPopover.keySelected", &args);
        let element = if picked {
            let hover = palette.surface_dim;
            let close = cx.t("editor.keymap.keyPopover.clickToClose");
            note.id("popover-close-hint")
                .role(Role::Button)
                .aria_label(SharedString::from(format!("{selected} {close}")))
                .tab_index(0)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(selected)
                .child(div().mt(space(1.)).text_color(palette.accent).child(close))
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .test_support()
                .into_any_element()
        } else {
            note.child(cx.t("editor.keymap.keyPopover.noResults")).into_any_element()
        };
        vec![element]
    }

    pub(super) fn search_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let placeholder = cx.t("editor.keymap.keyPopover.searchPlaceholder");
        if self.placeholder != placeholder {
            self.placeholder = placeholder.clone();
            let text = placeholder.clone();
            self.search.update(cx, |input, cx| input.set_placeholder(text, window, cx));
        }
        let input = Input::new(&self.search).id("popover-search-input").aria_label(placeholder);
        gpui_kit::Styled::h(input, rem(34.))
            .px(space(2.5))
            .py(space(1.5))
            .rounded(RADIUS)
            .border_rem(1.)
            .bg(palette.surface)
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(palette.content)
            .into_any_element()
    }
}
