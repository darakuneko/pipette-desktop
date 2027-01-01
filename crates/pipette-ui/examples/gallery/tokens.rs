// SPDX-License-Identifier: GPL-2.0-or-later
//! The scene of the colours and the sizes. Each sample carries the name the
//! code uses.

use gpui_kit::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Rems, Rgba,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use pipette_ui::components::RemStyled as _;
use pipette_ui::metrics::*;
use pipette_ui::theme::{ActivePalette as _, Palette};

use super::Gallery;
use super::scenes::{row, section};

const SPACES: [(&str, Rems); 5] = [
    ("SPACE_XS", SPACE_XS),
    ("SPACE_SM", SPACE_SM),
    ("SPACE_MD", SPACE_MD),
    ("SPACE_LG", SPACE_LG),
    ("SPACE_XL", SPACE_XL),
];

/// Each size with the line height set for it.
const TEXTS: [(&str, Rems, Option<Rems>); 8] = [
    ("TEXT_3XS", TEXT_3XS, None),
    ("TEXT_2XS", TEXT_2XS, None),
    ("TEXT_XS", TEXT_XS, Some(LINE_XS)),
    ("TEXT_SM", TEXT_SM, Some(LINE_SM)),
    ("TEXT_HEADING_MD", TEXT_HEADING_MD, None),
    ("TEXT_BASE", TEXT_BASE, Some(LINE_BASE)),
    ("TEXT_LG", TEXT_LG, Some(LINE_LG)),
    ("TEXT_XL", TEXT_XL, Some(LINE_XL)),
];

const RADII: [(&str, Rems); 5] = [
    ("RADIUS", RADIUS),
    ("RADIUS_MD", RADIUS_MD),
    ("RADIUS_LG", RADIUS_LG),
    ("RADIUS_XL", RADIUS_XL),
    ("RADIUS_2XL", RADIUS_2XL),
];

const SQUARES: [(&str, Rems); 6] = [
    ("ICON_XS", ICON_XS),
    ("ICON_SM", ICON_SM),
    ("ICON_MD", ICON_MD),
    ("ICON_XL", ICON_XL),
    ("ICON_LG", ICON_LG),
    ("KEY_SIZE", KEY_SIZE),
];

const WIDTHS: [(&str, Rems); 20] = [
    ("DATA_SIDEBAR_WIDTH", DATA_SIDEBAR_WIDTH),
    ("COLOR_PICKER_WIDTH", COLOR_PICKER_WIDTH),
    ("TOOLTIP_NARROW_WIDTH", TOOLTIP_NARROW_WIDTH),
    ("TOOLTIP_MAX_WIDTH", TOOLTIP_MAX_WIDTH),
    ("MODAL_SM", MODAL_SM),
    ("MACRO_EDITOR_WIDTH", MACRO_EDITOR_WIDTH),
    ("MODAL_TYPING", MODAL_TYPING),
    ("MODAL_APP", MODAL_APP),
    ("MODAL_NOTIFY", MODAL_NOTIFY),
    ("MODAL_MD", MODAL_MD),
    ("MODAL_GOAL", MODAL_GOAL),
    ("MODAL_LG", MODAL_LG),
    ("MODAL_DATA", MODAL_DATA),
    ("MODAL_WIDE", MODAL_WIDE),
    ("MODAL_XL", MODAL_XL),
    ("MODAL_EDITOR", MODAL_EDITOR),
    ("MODAL_2XL", MODAL_2XL),
    ("MODAL_3XL", MODAL_3XL),
    ("MODAL_DATA_MAX_HEIGHT (height)", MODAL_DATA_MAX_HEIGHT),
    ("MODAL_SETTINGS_MAX_HEIGHT (height)", MODAL_SETTINGS_MAX_HEIGHT),
];

/// How much smaller than real the widths are drawn.
const WIDTH_SCALE: f32 = 5.;

const ELEVATIONS: [(&str, Elevation); 3] = [
    ("Elevation::Tooltip", Elevation::Tooltip),
    ("Elevation::Dropdown", Elevation::Dropdown),
    ("Elevation::Modal", Elevation::Modal),
];

/// A colour as the design writes it: `#rrggbb`, with the alpha behind it where
/// it is not opaque.
fn hex(color: Rgba) -> String {
    let byte = |part: f32| (part * 255.).round() as u8;
    let solid = format!("#{:02x}{:02x}{:02x}", byte(color.r), byte(color.g), byte(color.b));
    if color.a < 1. { format!("{solid} {:.0}%", color.a * 100.) } else { solid }
}

fn design_px(size: Rems) -> f32 {
    size.0 * REM_PX
}

impl Gallery {
    pub fn tokens(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let note = |text: String| div().text_size(TEXT_2XS).text_color(palette.content_secondary).child(text);
        let named = |name: &str, size: Rems| note(format!("{name} {}", design_px(size)));
        let sample = || div().flex().flex_col().items_start().gap(space(1.));

        let colors = Palette::NAMES.iter().filter_map(|name| Some((*name, palette.get(name)?)));
        let colors = section("Colours", cx).child(row().w_full().children(colors.map(|(name, color)| {
            sample()
                .w(space(36.))
                .child(
                    div()
                        .w_full()
                        .h(space(7.))
                        .rounded(RADIUS)
                        .border_rem(1.)
                        .border_color(palette.edge)
                        .bg(color),
                )
                .child(note(format!("{name} {}", hex(color))))
        })));

        let texts = section("Text", cx).children(TEXTS.map(|(name, size, line)| {
            let text = match line {
                Some(line) => format!("{name} {} / {}", design_px(size), design_px(line)),
                None => format!("{name} {}", design_px(size)),
            };
            div().text_size(size).line_height(line.unwrap_or(size * 1.5)).child(
                div()
                    .flex()
                    .gap(space(4.))
                    .child(text)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Keymap 123")),
            )
        }));

        let fill = |size: Rems| div().w(size).h(space(3.)).bg(palette.accent);
        let spaces = section("Spacing", cx)
            .children(SPACES.map(|(name, size)| row().child(fill(size)).child(named(name, size))));
        let radii = section("Corners", cx).child(row().children(RADII.map(|(name, size)| {
            sample()
                .child(
                    div()
                        .w(space(20.))
                        .h(space(10.))
                        .rounded(size)
                        .border_rem(1.)
                        .border_color(palette.edge_strong)
                        .bg(palette.surface_alt),
                )
                .child(named(name, size))
        })));
        let squares = section("Icon and key sizes", cx).child(row().items_end().children(SQUARES.map(
            |(name, size)| sample().child(div().size(size).bg(palette.accent)).child(named(name, size)),
        )));
        let elevations = section("Shadows", cx).child(row().gap(space(6.)).children(ELEVATIONS.map(
            |(name, elevation)| {
                div()
                    .p(space(3.))
                    .rounded(RADIUS_LG)
                    .border_rem(1.)
                    .border_color(palette.edge)
                    .bg(palette.surface_raised)
                    .shadow(elevation.shadows(window))
                    .child(note(name.to_owned()))
            },
        )));
        let widths = section("Widths, at a fifth", cx).children(
            WIDTHS.map(|(name, size)| row().child(fill(size * (1. / WIDTH_SCALE))).child(named(name, size))),
        );

        div().id("tokens").flex_1().min_h_0().overflow_y_scroll().child(
            div().flex().flex_col().gap(space(4.)).p(space(4.)).child(colors).child(
                div()
                    .flex()
                    .gap(space(10.))
                    .child(div().flex().flex_col().gap(space(4.)).child(texts).child(radii).child(squares))
                    .child(div().flex().flex_col().gap(space(4.)).child(spaces).child(elevations))
                    .child(widths),
            ),
        )
    }
}
