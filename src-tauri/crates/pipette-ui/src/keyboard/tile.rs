// SPDX-License-Identifier: GPL-2.0-or-later
//! The keycode tile of the pickers (KeycodeButton and SplitKey). Hundreds are
//! shown at once, so a tile is one element with its legend painted from a
//! shared cache of shaped lines, and all tiles of a grid share one handler.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, ClickEvent, ElementId, Font, FontWeight, Global, InteractiveElement as _, IntoElement,
    LineLayout, ParentElement as _, Pixels, Rems, RenderOnce, Rgba, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, TextRun, Window, WindowId, black,
    canvas, div, point,
};

use super::data::ClickModifiers;
use crate::components::{RemStyled as _, child_id};
use crate::metrics::{KEY_SIZE, RADIUS, TEXT_2XS, rem, space};
use crate::theme::color::with_alpha;
use crate::theme::{ActivePalette as _, Palette};

/// The line height of a tile's legend (`leading-tight`).
const LINE_HEIGHT: f32 = 1.25;
/// The shaped legends kept; the cache starts over when it outgrows this.
const CACHED_LABELS: usize = 4096;

/// A half of a split tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileHalf {
    /// The top half.
    Shifted,
    /// The bottom half.
    Base,
}

/// What a tile reports. `half` is `None` for a tile that is not split.
#[derive(Clone, Debug, PartialEq)]
pub enum TileEvent {
    Click {
        half: Option<TileHalf>,
        modifiers: ClickModifiers,
    },
    /// Follows the second `Click` of a double click: both on this tile and
    /// half.
    DoubleClick {
        half: Option<TileHalf>,
    },
    /// `bounds` are the tile's (or half's) in the window, for a bubble.
    HoverStart {
        half: Option<TileHalf>,
        bounds: Bounds<Pixels>,
    },
    /// The pointer left the tile or half. It comes before the `HoverStart`
    /// of the one it went to.
    HoverEnd {
        half: Option<TileHalf>,
    },
}

/// The events of every tile of a picker, with the id of the tile.
pub type TileHandler = Rc<dyn Fn(&ElementId, &TileEvent, &mut Window, &mut App)>;

/// The state of a tile, or of one half of a split tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TileState {
    pub selected: bool,
    pub highlighted: bool,
    /// The legend is the one of an active key label layout.
    pub remapped: bool,
}

impl TileState {
    fn text(self, palette: &Palette) -> Rgba {
        if self.selected || self.highlighted {
            palette.accent
        } else if self.remapped {
            palette.key_label_remap
        } else {
            palette.picker_item_text
        }
    }

    fn fill(self, palette: &Palette) -> Option<Rgba> {
        if self.selected {
            Some(with_alpha(palette.accent, 0.2))
        } else if self.highlighted {
            Some(with_alpha(palette.accent, 0.1))
        } else {
            None
        }
    }
}

enum Legend {
    /// Up to four lines: a column, or two by two.
    One {
        label: SharedString,
        state: TileState,
    },
    Split {
        shifted: (SharedString, TileState),
        base: (SharedString, TileState),
    },
}

/// A keycode button of a picker.
#[derive(IntoElement)]
pub struct KeycodeTile {
    id: ElementId,
    legend: Legend,
    width: Rems,
    height: Rems,
    handler: Option<TileHandler>,
}

impl KeycodeTile {
    /// A tile showing `label`, whose lines are separated by `\n`.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let legend = Legend::One { label: label.into(), state: TileState::default() };
        Self { id: id.into(), legend, width: KEY_SIZE, height: KEY_SIZE, handler: None }
    }

    /// A tile of a key and its shifted keycode, each a button of its own.
    pub fn split(
        id: impl Into<ElementId>,
        shifted: impl Into<SharedString>,
        base: impl Into<SharedString>,
    ) -> Self {
        let half = |label: SharedString| (label, TileState::default());
        let legend = Legend::Split { shifted: half(shifted.into()), base: half(base.into()) };
        Self { id: id.into(), legend, width: KEY_SIZE, height: KEY_SIZE, handler: None }
    }

    /// The state of the tile, or of both halves.
    pub fn state(mut self, state: TileState) -> Self {
        match &mut self.legend {
            Legend::One { state: own, .. } => *own = state,
            Legend::Split { shifted, base } => {
                shifted.1 = state;
                base.1 = state;
            }
        }
        self
    }

    /// The state of one half of a split tile.
    pub fn half_state(mut self, half: TileHalf, state: TileState) -> Self {
        if let Legend::Split { shifted, base } = &mut self.legend {
            match half {
                TileHalf::Shifted => shifted.1 = state,
                TileHalf::Base => base.1 = state,
            }
        }
        self
    }

    pub fn size(mut self, width: Rems, height: Rems) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    pub fn on_event(mut self, handler: TileHandler) -> Self {
        self.handler = Some(handler);
        self
    }
}

/// The shaped lines of one legend.
type Lines = Rc<[Arc<LineLayout>]>;

/// Shaped legends by label, size and font.
#[derive(Default)]
struct Labels(HashMap<(SharedString, u32, Font), Lines>);

impl Global for Labels {}

/// The shaped lines of a legend, at most four.
fn shaped(label: &SharedString, size: Pixels, window: &mut Window, cx: &mut App) -> Lines {
    let font = Font { weight: FontWeight::NORMAL, ..window.text_style().font() };
    let key = (label.clone(), size.as_f32().to_bits(), font.clone());
    if let Some(lines) = cx.try_global::<Labels>().and_then(|labels| labels.0.get(&key)) {
        return lines.clone();
    }
    let lines: Lines = label
        .split('\n')
        .take(4)
        .map(|line| {
            let run = TextRun {
                len: line.len(),
                font: font.clone(),
                color: black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let text = SharedString::from(line.to_owned());
            window.text_system().layout_line(text, size, &[run], None)
        })
        .collect();
    let labels = cx.default_global::<Labels>();
    if labels.0.len() >= CACHED_LABELS {
        labels.0.clear();
    }
    labels.0.insert(key, lines.clone());
    lines
}

/// The legend of a tile as an element filling its box. Lines are centred and
/// never wrapped or cut.
fn legend_canvas(label: SharedString, color: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let size = TEXT_2XS.to_pixels(window.rem_size());
            let lines = shaped(&label, size, window, cx);
            let height = size * LINE_HEIGHT;
            let count = lines.len();
            for (i, line) in lines.iter().enumerate() {
                // Four lines take the quadrants, fewer are stacked.
                let center = if count == 4 {
                    let at = |second: bool| if second { 0.75 } else { 0.25 };
                    bounds.origin + point(bounds.size.width * at(i % 2 == 1), bounds.size.height * at(i > 1))
                } else {
                    let top = bounds.center().y - height * count as f32 / 2.;
                    point(bounds.center().x, top + height * (i as f32 + 0.5))
                };
                let baseline = center.y + (line.ascent - line.descent) * 0.5;
                let origin = point(center.x - line.width * 0.5, baseline);
                for run in &line.runs {
                    for glyph in run.glyphs.iter() {
                        let at = origin + glyph.position;
                        // A glyph that cannot be rasterised is left out.
                        let _ = if glyph.is_emoji {
                            window.paint_emoji(at, run.font_id, glyph.id, line.font_size)
                        } else {
                            window.paint_glyph(at, run.font_id, glyph.id, line.font_size, color.into())
                        };
                    }
                }
            }
        },
    )
    .size_full()
}

/// A tile, or a half of one.
#[derive(Clone, PartialEq)]
struct Target {
    tile: ElementId,
    half: Option<TileHalf>,
}

/// What the pointer did last on the tiles of each window: tiles report their
/// hover in the order GPUI finds it, which need not end one before the next
/// begins.
#[derive(Default)]
struct Pointed {
    hovered: HashMap<WindowId, (Target, TileHandler)>,
    clicked: HashMap<WindowId, Target>,
}

impl Global for Pointed {}

fn hover_tile(
    target: Target,
    hovered: bool,
    bounds: Bounds<Pixels>,
    handler: &TileHandler,
    window: &mut Window,
    cx: &mut App,
) {
    let id = window.window_handle().window_id();
    let pointed = cx.default_global::<Pointed>();
    if hovered {
        let previous = pointed.hovered.insert(id, (target.clone(), handler.clone()));
        if let Some((previous, handler)) = previous {
            handler(&previous.tile, &TileEvent::HoverEnd { half: previous.half }, window, cx);
        }
        handler(&target.tile, &TileEvent::HoverStart { half: target.half, bounds }, window, cx);
    } else if pointed.hovered.get(&id).is_some_and(|(current, _)| *current == target) {
        pointed.hovered.remove(&id);
        handler(&target.tile, &TileEvent::HoverEnd { half: target.half }, window, cx);
    }
}

fn click_tile(target: Target, event: &ClickEvent, handler: &TileHandler, window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let repeated =
        cx.default_global::<Pointed>().clicked.insert(id, target.clone()).as_ref() == Some(&target);
    let modifiers = ClickModifiers::from(event.modifiers());
    let half = target.half;
    handler(&target.tile, &TileEvent::Click { half, modifiers }, window, cx);
    if event.click_count() == 2 && repeated {
        handler(&target.tile, &TileEvent::DoubleClick { half }, window, cx);
    }
}

/// A focusable button with its events; `half` names it within its tile.
fn button(
    element_id: ElementId,
    tile: &ElementId,
    half: Option<TileHalf>,
    label: &SharedString,
    handler: Option<&TileHandler>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let name = SharedString::from(label.replace('\n', " "));
    let root = div().id(element_id).tab_index(0).role(Role::Button).aria_label(name).cursor_pointer();
    let Some(handler) = handler.cloned() else { return root };
    // Where the button was last drawn, for the hover event.
    let area = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let measure = {
        let area = area.clone();
        // Over the button's transparent 1px border too.
        let out = rem(-1.);
        canvas(move |bounds, _, _| area.set(bounds), |_, (), _, _| {})
            .absolute()
            .top(out)
            .right(out)
            .bottom(out)
            .left(out)
    };
    let target = Target { tile: tile.clone(), half };
    let (clicked, click) = (target.clone(), handler.clone());
    root.relative()
        .child(measure)
        .on_click(move |event: &ClickEvent, window, cx| {
            click_tile(clicked.clone(), event, &click, window, cx);
        })
        .on_hover(move |hovered, window, cx| {
            hover_tile(target.clone(), *hovered, area.get(), &handler, window, cx);
        })
}

impl RenderOnce for KeycodeTile {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let pressed = with_alpha(palette.accent, 0.2);
        let handler = self.handler.as_ref();
        match self.legend {
            Legend::One { label, state } => {
                let fill = state.fill(&palette).unwrap_or(palette.picker_item_bg);
                button(self.id.clone(), &self.id, None, &label, handler)
                    .flex_none()
                    .w(self.width)
                    .h(self.height)
                    .p(space(1.))
                    .rounded(RADIUS)
                    .border_rem(1.)
                    .border_color(with_alpha(palette.accent, 0.))
                    .bg(fill)
                    .when(!state.selected, |tile| tile.hover(|style| style.bg(palette.picker_item_hover)))
                    .active(|style| style.bg(pressed))
                    .focus(|style| style.border_color(palette.accent))
                    .child(legend_canvas(label, state.text(&palette)))
                    .test_support()
                    .into_any_element()
            }
            Legend::Split { shifted, base } => {
                let any_selected = shifted.1.selected || base.1.selected;
                let any_highlighted = shifted.1.highlighted || base.1.highlighted;
                let border = if any_selected {
                    palette.accent
                } else if any_highlighted {
                    with_alpha(palette.accent, 0.5)
                } else {
                    palette.picker_item_border
                };
                let half = |half: TileHalf, (label, state): (SharedString, TileState)| {
                    let name = match half {
                        TileHalf::Shifted => "shifted",
                        TileHalf::Base => "base",
                    };
                    let inner = rem(3.);
                    button(child_id(&self.id, name), &self.id, Some(half), &label, handler)
                        .flex_1()
                        .border_rem(1.)
                        .border_color(with_alpha(palette.accent, 0.))
                        .map(|tile| match half {
                            TileHalf::Shifted => tile.rounded_tl(inner).rounded_tr(inner),
                            TileHalf::Base => tile.rounded_bl(inner).rounded_br(inner),
                        })
                        .when_some(state.fill(&palette), |tile, fill| tile.bg(fill))
                        .hover(|style| style.bg(palette.picker_item_hover))
                        .focus(|style| style.border_color(palette.accent))
                        .child(legend_canvas(label, state.text(&palette)))
                        .test_support()
                };
                div()
                    .id(self.id.clone())
                    .test_support()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .w(self.width)
                    .h(self.height)
                    .rounded(RADIUS)
                    .border_rem(1.)
                    .border_color(border)
                    .when(!any_selected && !any_highlighted, |tile| tile.bg(palette.picker_item_bg))
                    .child(half(TileHalf::Shifted, shifted))
                    .child(half(TileHalf::Base, base))
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Context, FontFeatures, Render, TestAppContext, px, size};

    use super::*;

    struct Tiles(usize);

    impl Render for Tiles {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let step = self.0;
            div()
                .when(step == 1, |tiles| tiles.italic())
                .when(step == 2, |tiles| tiles.font_features(FontFeatures::disable_ligatures()))
                .child(KeycodeTile::new("a", "A"))
        }
    }

    #[gpui_kit::test]
    fn legends_are_shaped_once_for_each_font(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let mut tiles = None;
        let window = cx.open_window(size(px(300.), px(200.)), |window, cx| {
            let view = cx.new(|_| Tiles(0));
            tiles = Some(view.clone());
            Root::new(view, window, cx)
        });
        let tiles = tiles.expect("the window was built");
        let mut shaped = Vec::new();
        for step in [0, 0, 1, 2] {
            tiles.update(cx, |tiles, cx| {
                tiles.0 = step;
                cx.notify();
            });
            cx.update_window(window.into(), |_, window, cx| window.render_frame(cx)).expect("open");
            shaped.push(cx.update(|cx| cx.global::<Labels>().0.len()));
        }
        assert_eq!(shaped, [1, 1, 2, 3]);
    }
}
