// SPDX-License-Identifier: GPL-2.0-or-later
//! The modifier and layer bit masks of the Key Override and Alt Repeat Key
//! editors (ModifierPicker.tsx, LayerPicker.tsx).

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, ElementId, FontWeight, IntoElement, RenderOnce, Role, SharedString, TestSupportExt as _, Window, div,
};

use super::entries::{LAYER_MASK_COUNT, MODIFIER_NAMES};
use crate::components::{Checkbox, child_id};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

type ChangeHandler = Rc<dyn Fn(u32, &mut Window, &mut App)>;

/// The label column of the horizontal form (`min-w-modifier`).
const LABEL_WIDTH: f32 = 140.;

/// `count` boxes of `value`'s bits in rows of `columns`.
fn boxes(
    id: &ElementId,
    value: u32,
    names: &[SharedString],
    columns: usize,
    gap_x: f32,
    on_change: &Option<ChangeHandler>,
) -> gpui_kit::Div {
    let rows = names.chunks(columns).enumerate().map(|(row, names)| {
        let cells = names.iter().enumerate().map(|(column, name)| {
            let bit = row * columns + column;
            let on_change = on_change.clone();
            let checkbox =
                Checkbox::new(child_id(id, format!("bit-{bit}")), name.clone(), value & (1 << bit) != 0)
                    .on_change(move |_, window, cx| {
                        if let Some(on_change) = &on_change {
                            on_change(value ^ (1 << bit), window, cx);
                        }
                    });
            // Cells of one width, so that the columns are aligned.
            div().flex().flex_1().min_w_0().child(checkbox)
        });
        div().flex().gap(space(gap_x)).children(cells)
    });
    div().flex().flex_col().gap(space(1.)).children(rows.collect::<Vec<_>>())
}

fn heading(label: &SharedString) -> gpui_kit::Div {
    div().text_size(TEXT_SM).line_height(LINE_SM).font_weight(FontWeight::MEDIUM).child(label.clone())
}

/// The eight modifiers as boxes.
#[derive(IntoElement)]
pub struct ModifierPicker {
    id: ElementId,
    label: SharedString,
    value: u8,
    horizontal: bool,
    on_change: Option<ChangeHandler>,
}

impl ModifierPicker {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, value: u8) -> Self {
        Self { id: id.into(), label: label.into(), value, horizontal: false, on_change: None }
    }

    /// The label beside the boxes.
    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(u8, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(move |value, window, cx| handler(value as u8, window, cx)));
        self
    }
}

impl RenderOnce for ModifierPicker {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let names: Vec<SharedString> = MODIFIER_NAMES.into_iter().map(SharedString::from).collect();
        let grid = boxes(&self.id, self.value.into(), &names, 4, 4., &self.on_change).w(rem(292.));
        let root = div().id(self.id.clone()).test_support().role(Role::Group).aria_label(self.label.clone());
        if self.horizontal {
            root.flex()
                .items_start()
                .gap(space(3.))
                .child(heading(&self.label).min_w(rem(LABEL_WIDTH)).pt(space(0.5)))
                .child(grid)
        } else {
            root.child(heading(&self.label).mb(space(1.))).child(grid)
        }
    }
}

/// The sixteen layers of a mask as boxes, with buttons for all and none.
#[derive(IntoElement)]
pub struct LayerPicker {
    id: ElementId,
    label: SharedString,
    value: u16,
    horizontal: bool,
    on_change: Option<ChangeHandler>,
}

impl LayerPicker {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, value: u16) -> Self {
        Self { id: id.into(), label: label.into(), value, horizontal: false, on_change: None }
    }

    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(u16, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(move |value, window, cx| handler(value as u16, window, cx)));
        self
    }
}

impl RenderOnce for LayerPicker {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let names: Vec<SharedString> = (0..LAYER_MASK_COUNT).map(|bit| bit.to_string().into()).collect();
        let grid = boxes(&self.id, self.value.into(), &names, 8, 3., &self.on_change).w(rem(400.));
        let button = |name: &'static str, label: SharedString, value: u32| {
            let on_change = self.on_change.clone();
            let hover = palette.surface_raised;
            div()
                .id(child_id(&self.id, name))
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .tab_index(0)
                .cursor_pointer()
                .rounded(RADIUS)
                .bg(palette.surface_dim)
                .px(space(2.))
                .py(space(0.5))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .hover(move |style| style.bg(hover))
                .child(label)
                .on_click(move |_, window, cx| {
                    if let Some(on_change) = &on_change {
                        on_change(value, window, cx);
                    }
                })
        };
        let buttons = div()
            .flex()
            .gap(space(2.))
            .child(button("all", cx.t("editor.keyOverride.enableAll"), 0xffff))
            .child(button("none", cx.t("editor.keyOverride.disableAll"), 0));
        let root = div().id(self.id.clone()).test_support().role(Role::Group).aria_label(self.label.clone());
        if self.horizontal {
            root.flex()
                .items_start()
                .gap(space(3.))
                .child(heading(&self.label).min_w(rem(LABEL_WIDTH)).pt(space(0.5)))
                .child(div().flex().flex_col().gap(space(1.)).child(grid).child(buttons))
        } else {
            root.child(
                div()
                    .mb(space(1.))
                    .flex()
                    .items_center()
                    .gap(space(3.))
                    .child(heading(&self.label))
                    .child(buttons),
            )
            .child(grid)
        }
    }
}
