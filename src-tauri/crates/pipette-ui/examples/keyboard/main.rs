// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard widget on several boards and in its states, for looking at it
//! and timing it.
//!
//! `cargo run -p pipette-ui --example keyboard -- [--theme light|dark]
//! [--scene virtual|iso|split|encoders|states|wires|tiles|drag|focus] [--zoom <percent>] [--bench]`
//!
//! scripts/keyboard-screenshots.sh saves the screenshots under a virtual X
//! server.

mod bench;
mod layouts;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Context, Entity, InputEvent, IntoElement, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, Render, SharedString, StyleRefinement, Window, WindowBounds,
    WindowOptions, div, point, px, size,
};
use pipette_layout::{EncoderPos, MatrixPos};
use pipette_ui::app;
use pipette_ui::assets::Assets;
use pipette_ui::components::{RemStyled as _, cached_view};
use pipette_ui::keyboard::{
    Fill, Flash, Heatmap, HeatmapCell, KeyboardProps, KeyboardView, KeycodeTile, Part, Slot, TileHalf,
    TileState, chart_series_color, keyboard,
};
use pipette_ui::metrics::{LINE_XS, RADIUS_XL, TEXT_XS, rem, space};
use pipette_ui::theme::{self, ActivePalette as _, ColorScheme, ThemeSelection};
use pipette_ui::zoom;

/// The window of the React app's screenshots, and the virtual screen of the
/// screenshot script.
const SIZE: (f32, f32) = (1440., 1024.);

struct Board {
    view: Entity<KeyboardView>,
    caption: SharedString,
}

struct Example {
    boards: Vec<Board>,
    tiles: bool,
    /// The tiles being timed, in place of everything else.
    wall: Option<Entity<bench::TileWall>>,
    /// The boards are not drawn, to time showing them again.
    hidden: bool,
}

const fn key(row: u32, col: u32) -> Slot {
    Slot::Key(MatrixPos { row, col })
}

fn set(slots: &[Slot]) -> Arc<HashSet<Slot>> {
    Arc::new(slots.iter().copied().collect())
}

/// A flash that stays at full strength.
fn held_flash(slots: &[Slot], cx: &App) -> Flash {
    let started_at = cx.background_executor().now() + Duration::from_secs(3600);
    Flash { slots: set(slots), started_at }
}

/// The virtual keyboard with every state on some key, and with the heatmap.
fn states(cx: &App) -> Vec<(KeyboardProps, &'static str)> {
    let mut marked = layouts::virtual_keyboard();
    let marks = &mut marked.marks;
    marks.selected = Some(key(0, 1));
    marks.multi_selected = set(&[key(0, 2), key(0, 3)]);
    marks.pressed = set(&[key(0, 4)]);
    marks.highlighted = set(&[key(0, 5)]);
    marks.ever_pressed = set(&[key(0, 6)]);
    marks.remapped = set(&[key(0, 7), key(4, 4)]);
    marks.dimmed = set(&[key(0, 8)]);
    marks.flash = Some(held_flash(&[key(0, 9), key(4, 6)], cx));
    let finger = |index| Fill::Hsl(chart_series_color(index, 8., ColorScheme::Light));
    marks.fills = Arc::new(HashMap::from([
        (key(0, 10), Fill::Duplicate),
        (key(0, 11), finger(1.)),
        (key(0, 12), finger(5.)),
    ]));
    let mut inner = layouts::virtual_keyboard();
    inner.marks.selected = Some(key(4, 4));
    inner.marks.selected_mask_part = true;

    let mut heat = layouts::virtual_keyboard();
    let cells: HashMap<MatrixPos, HeatmapCell> = (0..5)
        .flat_map(|row| (0..14).map(move |col| (row, col)))
        .map(|(row, col)| {
            let total = f64::from(row * 14 + col);
            (MatrixPos::new(row, col), HeatmapCell { total, tap: total / 2., hold: 69. - total })
        })
        .collect();
    heat.marks.heatmap = Some(Arc::new(Heatmap { cells, max_total: 69., max_tap: 34.5, max_hold: 69. }));
    vec![
        (marked, "selected, multi, pressed, highlighted, ever pressed, remapped, dimmed, flash, fills"),
        (inner, "inner rectangle selected"),
        (heat, "heatmap"),
    ]
}

fn boards(scene: &str, cx: &App) -> Vec<(KeyboardProps, &'static str)> {
    match scene {
        "iso" => vec![(layouts::iso(), "ISO with a stepped caps lock")],
        "split" => vec![(layouts::split(), "Rotated split")],
        "encoders" => {
            let mut props = layouts::encoders();
            props.marks.selected = Some(Slot::Encoder(EncoderPos::new(0, 1)));
            let mut inner = layouts::encoders();
            inner.marks.selected = Some(Slot::Encoder(EncoderPos::new(1, 0)));
            inner.marks.selected_mask_part = true;
            inner.marks.flash = Some(held_flash(&[Slot::Encoder(EncoderPos::new(0, 0))], cx));
            vec![(props, "Encoders"), (inner, "inner part selected, one flashing")]
        }
        "states" => states(cx),
        "wires" => {
            let mut props = layouts::virtual_keyboard();
            props.wires = Some(Arc::default());
            vec![(props, "Layer 0")]
        }
        "tiles" => Vec::new(),
        _ => vec![(layouts::virtual_keyboard(), "Layer 0")],
    }
}

impl Example {
    fn new(scene: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let boards = boards(scene, cx)
            .into_iter()
            .enumerate()
            .map(|(i, (props, caption))| {
                let view = cx.new(|cx| KeyboardView::new(("board", i), props, window, cx));
                Board { view, caption: caption.into() }
            })
            .collect();
        Self { boards, tiles: scene == "tiles", wall: None, hidden: false }
    }

    /// The pane the keymap editor puts a keyboard in.
    fn pane(board: &Board, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        div()
            .flex_none()
            .px(space(5.))
            .pt(space(3.))
            .pb(space(2.))
            .rounded(RADIUS_XL)
            .border_rem(2.)
            .border_color(palette.edge_subtle)
            .bg(palette.surface_alt)
            .child(keyboard(&board.view, window, cx))
            .child(
                div()
                    .px(rem(5.))
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(palette.content_muted)
                    .child(board.caption.clone()),
            )
    }

    /// Rows of the basic tab's tiles, and their states.
    fn picker() -> AnyElement {
        let handler = Rc::new(|_: &_, _: &_, _: &mut Window, _: &mut App| {});
        let row =
            |labels: &[&'static str], state: TileState| {
                let handler = handler.clone();
                div().flex().gap(space(1.)).children(labels.iter().map(move |label| {
                    KeycodeTile::new(*label, *label).state(state).on_event(handler.clone())
                }))
            };
        let selected = TileState { selected: true, ..TileState::default() };
        let highlighted = TileState { highlighted: true, ..TileState::default() };
        let remapped = TileState { remapped: true, ..TileState::default() };
        let split = |id: &'static str, shifted: &'static str, base: &'static str| {
            KeycodeTile::split(id, shifted, base)
        };
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(space(1.))
            .p(space(2.))
            .child(row(&["Esc", "F1", "F2", "Print\nScreen", "Scroll\nLock", "Pause"], TileState::default()))
            .child(row(&["カタカナ\nひらがな", "変換", "無変換", "INT1", "LANG1", "▽"], TileState::default()))
            .child(row(&["A", "1\n2\n3\n4", "SET\nCOLOR\nLAYER0"], TileState::default()))
            .child(row(&["Selected"], selected))
            .child(row(&["Marked"], highlighted))
            .child(row(&["Remap"], remapped))
            .child(
                div()
                    .flex()
                    .gap(space(1.))
                    .child(split("tilde", "~", "`"))
                    .child(split("bang", "!", "1"))
                    .child(split("sel", "@", "2").state(selected))
                    .child(split("half", "#", "3").half_state(TileHalf::Base, highlighted))
                    .child(split("map", "$", "4").half_state(TileHalf::Shifted, remapped))
                    .child(KeycodeTile::new("space", "Space").size(rem(300.), rem(44.))),
            )
            .into_any_element()
    }
}

impl Render for Example {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let surface = cx.palette().surface;
        div()
            .size_full()
            .bg(surface)
            .text_color(cx.palette().content)
            .flex()
            .flex_col()
            .items_center()
            .gap(space(4.))
            .pt(space(4.))
            .children(
                self.wall
                    .clone()
                    .map(|wall| cached_view(&wall, StyleRefinement::default().size_full(), window)),
            )
            .children(self.boards.iter().filter(|_| !self.hidden).map(|board| Self::pane(board, window, cx)))
            .children(self.tiles.then(Self::picker))
    }
}

/// Presses on a key and moves to another, so that the drag is on screen.
fn start_drag(view: &Entity<KeyboardView>, window: &mut Window, cx: &mut App) {
    let at = |slot, cx: &App| view.read(cx).part_position(slot, Part::Outer).expect("a key");
    let (from, to) = (at(key(1, 1), cx), at(key(2, 4), cx));
    let modifiers = Modifiers::default();
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: from,
        modifiers,
        click_count: 1,
        first_mouse: false,
    };
    window.dispatch_event(down.to_platform_input(), cx);
    let pressed_button = Some(MouseButton::Left);
    let moved = MouseMoveEvent { position: to, pressed_button, modifiers };
    window.dispatch_event(moved.to_platform_input(), cx);
}

/// Focuses the keyboard with Tab and moves the cursor, so that its ring is on
/// screen.
fn move_cursor(window: &mut Window, cx: &mut App) {
    for key in ["tab", "right", "down"] {
        let key = Keystroke::parse(key).expect("a keystroke");
        window.dispatch_keystroke(key, cx);
        window.draw(cx).clear(cx);
    }
}

struct Options {
    scene: String,
    theme: ColorScheme,
    zoom: u32,
    bench: bool,
}

fn options() -> Result<Options, String> {
    let mut options = Options { scene: "virtual".into(), theme: ColorScheme::Light, zoom: 100, bench: false };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--bench" {
            options.bench = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} takes a value"))?;
        match flag.as_str() {
            "--scene" => options.scene = value,
            "--theme" if value == "dark" => options.theme = ColorScheme::Dark,
            "--theme" => options.theme = ColorScheme::Light,
            "--zoom" => options.zoom = value.parse().map_err(|_| "--zoom takes a number".to_owned())?,
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(options)
}

fn main() {
    let options = match options() {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        app::init(cx);
        let selection = match options.theme {
            ColorScheme::Light => ThemeSelection::Light,
            ColorScheme::Dark => ThemeSelection::Dark,
        };
        theme::set_selection(selection, cx);
        zoom::set_zoom_factor(options.zoom, cx);
        let window_bounds = Bounds::new(point(px(0.), px(0.)), size(px(SIZE.0), px(SIZE.1)));
        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(window_bounds)),
            ..app::window_options(cx)
        };
        let scene = if options.bench { "virtual".to_owned() } else { options.scene.clone() };
        let (bench, drag, focus) = (options.bench, options.scene == "drag", options.scene == "focus");
        let opened = app::open_window(window_options, cx, move |window, cx| {
            cx.new(|cx| Example::new(&scene, window, cx))
        });
        cx.spawn(async move |cx| {
            let (window, example) = opened.await?;
            // Let the window get its size and draw once; a timing also waits
            // for the fonts of turned legends to be loaded, as they are by
            // the time a keyboard is connected.
            cx.background_executor().timer(Duration::from_millis(if bench { 3000 } else { 500 })).await;
            window.update(cx, |_, window, cx| {
                window.draw(cx).clear(cx);
                let view = example.read(cx).boards.first().map(|board| board.view.clone());
                if let Some(view) = view {
                    if bench {
                        bench::run_turned(&view, window, cx, |shown, _, cx| {
                            example.update(cx, |example, cx| {
                                example.hidden = !shown;
                                cx.notify();
                            });
                        });
                        bench::run(&view, window, cx);
                        let wall = cx.new(|_| bench::TileWall(300));
                        example.update(cx, |example, cx| {
                            example.boards.clear();
                            example.wall = Some(wall.clone());
                            cx.notify();
                        });
                        bench::run_tiles(&wall, 300, window, cx);
                        cx.quit();
                    } else if drag {
                        start_drag(&view, window, cx);
                    } else if focus {
                        move_cursor(window, cx);
                    }
                }
            })?;
            // A frame presented before the window was on screen is lost, and
            // nothing asks for it again: present a few more.
            for _ in 0..4 {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                window.update(cx, |_, window, _| window.refresh())?;
            }
            gpui_kit::Result::<()>::Ok(())
        })
        .detach_and_log_err(cx);
    });
}
