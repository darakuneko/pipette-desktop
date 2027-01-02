// SPDX-License-Identifier: GPL-2.0-or-later
//! The stat cards: four to a row, each with its label, value and a line of
//! context, and a description on hover.

use gpui_kit::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, prelude::*,
};
use pipette_analyze::SummaryItem;

use crate::components::{RemStyled as _, Tooltip, TooltipAlign};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{RADIUS_MD, TEXT_2XS, TEXT_LG, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

pub const COLUMNS: u16 = 4;

fn card(item: &SummaryItem, value: Option<AnyElement>, column: u16, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let label = cx.t(item.label_key);
    let id = SharedString::from(format!("analyze-stat-{}", item.label_key));
    let unit = item.unit.clone().unwrap_or_default();
    let read_out = match &value {
        Some(_) => label.to_string(),
        None => format!("{label}: {} {unit}", item.value).trim_end().to_owned(),
    };
    let context = item.context.clone().unwrap_or_default();
    let context_lines = context.split('\n').map(|line| {
        // A card without a context keeps the height of one with a line.
        let line = if line.is_empty() { "\u{a0}" } else { line };
        div().child(SharedString::from(line.to_owned()))
    });

    let shown = value.unwrap_or_else(|| {
        div()
            .flex()
            .items_baseline()
            .gap(space(1.))
            .child(
                div()
                    .id(SharedString::from(format!("{id}-value")))
                    .test_support()
                    // Breaks between words where the card is narrow.
                    .min_w_0()
                    .text_size(TEXT_LG)
                    .line_height(rem(28.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.content)
                    .child(SharedString::from(item.value.clone())),
            )
            .when(!unit.is_empty(), |this| {
                this.child(
                    div().flex_shrink_0().text_size(TEXT_XS).text_color(palette.content_muted).child(unit),
                )
            })
            .into_any_element()
    });

    let body = div()
        .id(id.clone())
        .test_support()
        .role(Role::Group)
        .aria_label(read_out)
        .flex()
        .flex_col()
        .gap(rem(2.))
        .size_full()
        .rounded(RADIUS_MD)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(palette.surface)
        .px(space(3.))
        .py(space(2.))
        .child(
            div()
                .text_size(TEXT_2XS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.content_muted)
                .child(SharedString::from(label.to_uppercase())),
        )
        .child(shown)
        .child(div().text_size(TEXT_2XS).text_color(palette.content_muted).children(context_lines));

    let Some(key) = item.description_key else { return body.into_any_element() };
    let mut args = Args::new();
    for (name, value) in &item.description_params {
        args = args.with(*name, value.clone());
    }
    let align = match column {
        0 => TooltipAlign::Start,
        c if c == COLUMNS - 1 => TooltipAlign::End,
        _ => TooltipAlign::Center,
    };
    // The trigger is a plain element, which takes the description itself.
    let trigger = div().id(SharedString::from(format!("{id}-trigger"))).flex_1().min_w_0().child(body);
    Tooltip::new(SharedString::from(format!("{id}-tooltip")), cx.t_args(key, &args), trigger)
        .align(align)
        .size_full()
        .into_any_element()
}

/// The cards of `items`. `editor`, as the last card's value, takes its
/// place.
pub fn grid(
    id: &'static str,
    items: &[SummaryItem],
    editor: Option<AnyElement>,
    cx: &App,
) -> impl IntoElement + use<> {
    let mut editor = editor;
    let last = items.len().saturating_sub(1);
    let cards: Vec<AnyElement> = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let value = (index == last).then(|| editor.take()).flatten();
            card(item, value, (index % usize::from(COLUMNS)) as u16, cx)
        })
        .collect();
    div().id(id).test_support().grid().grid_cols(COLUMNS).gap(space(2.)).flex_shrink_0().children(cards)
}
