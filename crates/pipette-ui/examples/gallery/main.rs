// SPDX-License-Identifier: GPL-2.0-or-later
//! Every colour, size and component of the app in one window, for looking at
//! them. `tests/ui/gallery.rs` checks that none is left out.
//!
//! `cargo run -p pipette-ui --features gallery --example gallery -- [--theme light|dark|<pack file>]
//! [--scene controls|forms|overlays|modal|stack|tokens] [--lang <pack file>]
//! [--zoom <percent>] [--title-bar] [--keys "tab down"] [--hover <x>,<y>]`
//!
//! `--keys` presses the keys and `--hover` moves the pointer once the window
//! is up, which opens a list, a popover or a bubble for a screenshot.

mod scenes;
mod tokens;

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, InputEvent as _, KeyUpEvent, Keystroke, MouseMoveEvent,
    OperatingSystem, Pixels, Point, SharedString, TaskExt as _, Window, WindowBounds, WindowOptions, point,
    px, size,
};
use pipette_ui::app;
use pipette_ui::assets::Assets;
use pipette_ui::components::{
    ConfirmAction, HoverBubble, NumberState, PopoverAlign, PopoverSide, SelectOption, SelectOptions,
    SliderState, new_input_state, new_number_state, new_slider_state, new_textarea_state,
};
use pipette_ui::i18n::{self, Catalog};
use pipette_ui::shell::{TitleBarMode, set_title_bar_mode};
use pipette_ui::theme::{self, ThemePack, ThemeSelection};
use pipette_ui::zoom;

/// The window, and the virtual screen of the screenshot script.
const SIZE: (f32, f32) = (1280., 900.);

#[derive(Clone, Copy, PartialEq)]
pub enum Scene {
    Controls,
    Forms,
    Overlays,
    Modal,
    Stack,
    Tokens,
}

/// What the scenes show, kept by the window's view.
pub struct Gallery {
    scene: Scene,
    input: Entity<InputState>,
    filled: Entity<InputState>,
    number: Entity<NumberState>,
    slider: Entity<SliderState>,
    textarea: Entity<TextareaState>,
    bubble: Entity<HoverBubble>,
    views: SelectOptions,
    layouts: SelectOptions,
    many: SelectOptions,
    tab: SharedString,
    picker_tab: SharedString,
    pack_tab: SharedString,
    overlay_tab: SharedString,
    on: bool,
    checked: bool,
    group_open: bool,
    choice: SharedString,
    language: SharedString,
    confirm: ConfirmAction,
    popover: Option<(PopoverSide, PopoverAlign)>,
}

impl Gallery {
    fn new(scene: Scene, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = new_input_state(window, cx);
        let filled = new_input_state(window, cx);
        filled.update(cx, |state, cx| state.set_value("Layer 0", window, cx));
        let textarea = new_textarea_state(window, cx, 4);
        textarea.update(cx, |state, cx| {
            state.set_value("[\n  [\"tap\", \"KC_A\"],\n  [\"delay\", 10]\n]", window, cx)
        });
        let names = |options: Vec<SelectOption>| SelectOptions::new(options);
        Self {
            scene,
            input,
            filled,
            number: new_number_state(window, cx, 100, 50..=200),
            slider: new_slider_state(cx, 96., 0., 255.),
            textarea,
            bubble: cx.new(|_| HoverBubble::new("bubble")),
            views: names(vec![
                SelectOption::new("ansi", "ANSI"),
                SelectOption::new("iso", "ISO"),
                SelectOption::new("jis", "JIS"),
            ]),
            layouts: names(vec![
                SelectOption::new("qwerty", "QWERTY"),
                SelectOption::new("dvorak", "Dvorak").tag("Write", true),
                SelectOption::new("french", "French").tag("View", false),
            ]),
            many: names((0..300).map(|i| SelectOption::new(i.to_string(), format!("Option {i}"))).collect()),
            tab: "tools".into(),
            picker_tab: "basic".into(),
            pack_tab: "installed".into(),
            overlay_tab: "keys".into(),
            on: true,
            checked: true,
            group_open: true,
            choice: "ansi".into(),
            language: "qwerty".into(),
            confirm: ConfirmAction::default(),
            popover: None,
        }
    }
}

struct Options {
    scene: Scene,
    theme: String,
    language: Option<String>,
    zoom: u32,
    title_bar: bool,
    keys: Vec<Keystroke>,
    hover: Option<Point<Pixels>>,
}

fn options() -> Result<Options, String> {
    let mut options = Options {
        scene: Scene::Controls,
        theme: "light".into(),
        language: None,
        zoom: 100,
        title_bar: false,
        keys: Vec::new(),
        hover: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--title-bar" {
            options.title_bar = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--scene" => {
                options.scene = match value.as_str() {
                    "controls" => Scene::Controls,
                    "forms" => Scene::Forms,
                    "overlays" => Scene::Overlays,
                    "modal" => Scene::Modal,
                    "stack" => Scene::Stack,
                    "tokens" => Scene::Tokens,
                    _ => return Err(format!("unknown scene {value}")),
                }
            }
            "--theme" => options.theme = value,
            "--lang" => options.language = Some(value),
            "--zoom" => options.zoom = value.parse().map_err(|_| format!("not a percentage: {value}"))?,
            "--keys" => {
                for key in value.split_whitespace() {
                    let key = Keystroke::parse_with_os(key, OperatingSystem::Linux)
                        .map_err(|_| format!("not a key: {key}"))?;
                    options.keys.push(key);
                }
            }
            "--hover" => {
                let parsed =
                    value.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
                let (x, y): (f32, f32) = parsed.ok_or_else(|| format!("not a point: {value}"))?;
                options.hover = Some(point(px(x), px(y)));
            }
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(options)
}

fn apply(options: &Options, cx: &mut App) -> Result<(), String> {
    let read = |path: &str| std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"));
    let selection = match options.theme.as_str() {
        "light" => ThemeSelection::Light,
        "dark" => ThemeSelection::Dark,
        path => {
            let pack = ThemePack::from_json(&read(path)?).map_err(|error| error.to_string())?;
            ThemeSelection::Pack { id: path.to_owned(), pack: Arc::new(pack) }
        }
    };
    theme::set_selection(selection, cx);
    if let Some(path) = &options.language {
        let body = pipette_js_json::parse(&read(path)?).map_err(|error| error.to_string())?;
        i18n::set_catalog(Catalog::with_pack("gallery", &body), cx);
    }
    zoom::set_zoom_factor(options.zoom, cx);
    if options.title_bar {
        set_title_bar_mode(TitleBarMode::Always, cx);
    }
    Ok(())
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
        if let Err(message) = apply(&options, cx) {
            eprintln!("{message}");
            std::process::exit(2);
        }
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(SIZE.0), px(SIZE.1)));
        let window_options =
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        let scene = options.scene;
        let keys = options.keys.clone();
        let hover = options.hover;
        let opened = app::open_window(window_options, cx, move |window, cx| {
            cx.new(|cx| Gallery::new(scene, window, cx))
        });
        cx.spawn(async move |cx| {
            let (window, _) = opened.await?;
            for keystroke in keys {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                window.update(cx, |_, window, cx| {
                    window.dispatch_keystroke(keystroke.clone(), cx);
                    // Buttons act when the key comes up.
                    window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
                })?;
            }
            if let Some(position) = hover {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let moved = MouseMoveEvent { position, pressed_button: None, modifiers: Default::default() };
                window.update(cx, |_, window, cx| {
                    window.dispatch_event(moved.to_platform_input(), cx);
                })?;
            }
            gpui_kit::Result::<()>::Ok(())
        })
        .detach_and_log_err(cx);
    });
}
