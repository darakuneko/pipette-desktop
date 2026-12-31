// SPDX-License-Identifier: GPL-2.0-or-later
//! The keycode pickers where the keymap editor puts them, for looking at them
//! and timing them.
//!
//! `cargo run -p pipette-ui --example picker -- [--theme light|dark]
//! [--scene <name>] [--zoom <percent>] [--bench]`
//!
//! scripts/picker-screenshots.sh saves the screenshots under a virtual X
//! server.

mod bench;
mod scenes;

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, Entity, InputEvent, IntoElement, Keystroke, Modifiers, MouseMoveEvent, Render,
    Window, WindowBounds, WindowOptions, div, point, px, size,
};
use pipette_layout::MatrixPos;
use pipette_ui::app;
use pipette_ui::assets::Assets;
use pipette_ui::components::RemStyled as _;
use pipette_ui::keyboard::Slot;
use pipette_ui::metrics::{RADIUS, rem};
use pipette_ui::picker::categories::ViewType;
use pipette_ui::picker::pack_state::PackTab;
use pipette_ui::picker::{
    Field, FieldEditor, FieldEditorProps, KeyPopover, KeyPopoverProps, KeyboardTab, KeymapPackTabs,
    LayerPicker, ModifierPicker, Picker,
};
use pipette_ui::theme::{self, ActivePalette as _, ColorScheme, ThemeSelection};
use pipette_ui::zoom;

/// The window of the React app's screenshots, and the virtual screen of the
/// screenshot script.
const SIZE: (f32, f32) = (1440., 1024.);
/// Where the keymap editor puts its picker in that window.
const PICKER: (f32, f32, f32, f32) = (200., 341., 1224., 632.);
/// The key the popover edits.
const KEY: (f32, f32, f32, f32) = (317., 35., 50., 50.);

pub struct Example {
    pub picker: Option<Entity<Picker>>,
    pub popover: Option<Entity<KeyPopover>>,
    fields: Option<Entity<FieldEditor>>,
    pack_tabs: bool,
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let place = |x: f32, y: f32, width: f32, height: f32| {
            div().absolute().left(rem(x)).top(rem(y)).w(rem(width)).h(rem(height)).flex().flex_col()
        };
        let (x, y, width, height) = PICKER;
        let key = self.popover.is_some().then(|| {
            let (x, y, width, height) = KEY;
            place(x, y, width, height)
                .items_center()
                .justify_center()
                .rounded(RADIUS)
                .bg(palette.accent)
                .text_color(palette.content_inverse)
                .text_size(rem(12.))
                .child("Esc")
        });
        let extras = self.pack_tabs.then(|| {
            div()
                .absolute()
                .left(rem(290.))
                .top(rem(16.))
                .flex()
                .items_start()
                .child(
                    div()
                        .w(rem(560.))
                        .h(rem(300.))
                        .rounded(rem(12.))
                        .border_rem(2.)
                        .border_color(palette.edge_subtle)
                        .bg(palette.surface_alt),
                )
                .child(KeymapPackTabs::new(PackTab::Pack, "Colemak 改配列"))
                .child(
                    div()
                        .ml(rem(32.))
                        .flex()
                        .flex_col()
                        .gap(rem(16.))
                        .child(ModifierPicker::new("mods", "Trigger mods", 0x22).horizontal())
                        .child(LayerPicker::new("layers", "Layers", 0x0005)),
                )
        });
        div()
            .size_full()
            .relative()
            .bg(palette.surface)
            .text_color(palette.content)
            .children(key)
            .children(extras)
            .children(self.fields.clone().map(|fields| place(220., 24., 1000., 900.).child(fields)))
            .children(self.picker.clone().map(|picker| place(x, y, width, height).child(picker)))
            .children(self.popover.clone())
    }
}

fn key_bounds() -> Bounds<gpui_kit::Pixels> {
    Bounds::new(point(px(KEY.0), px(KEY.1)), size(px(KEY.2), px(KEY.3)))
}

fn example(scene: &str, window: &mut Window, cx: &mut Context<Example>) -> Example {
    let view = match scene {
        "iso" => ViewType::Iso,
        "jis" => ViewType::Jis,
        "list" => ViewType::List,
        _ => ViewType::Ansi,
    };
    let mut example = Example { picker: None, popover: None, fields: None, pack_tabs: scene == "packtabs" };
    if scene == "field" {
        let table = scenes::table();
        let fields = [("On tap", "KC_A"), ("On hold", "LCTL_T(KC_B)"), ("On double tap", "KC_NO")]
            .map(|(label, name)| Field { label: label.into(), value: table.deserialize(name) });
        let mut picker = scenes::picker_props(view);
        picker.view_selectable = false;
        picker.show_hint = false;
        picker.multi_select = false;
        picker.reorderable = false;
        let props = FieldEditorProps {
            entry: "example".into(),
            fields: fields.to_vec(),
            picker,
            quick_select: false,
            picker_height: 560.,
        };
        example.fields = Some(cx.new(|cx| FieldEditor::new("fields", props, window, cx)));
        return example;
    }
    let mut props = scenes::picker_props(view);
    {
        let tab = cx.new(|cx| KeyboardTab::new(scenes::keyboard_tab_props(), window, cx));
        props.keyboard_tab = Some(tab.into());
    }
    if scene != "packtabs" {
        example.picker = Some(cx.new(|cx| Picker::new("picker", props, window, cx)));
    }
    if scene.starts_with("popover") {
        let table = scenes::table();
        let code = match scene {
            "popover-lt" => table.deserialize("LT1(KC_ESCAPE)"),
            "popover-mt" => table.deserialize("LCTL_T(KC_A)"),
            _ => table.deserialize("KC_ESCAPE"),
        };
        let mut props = KeyPopoverProps::new(table, key_bounds(), code);
        props.layers = 4;
        props.current_layer = Some(0);
        props.previous = Some(4);
        props.layer_names = Arc::new(vec!["Base".to_owned()]);
        example.popover = Some(cx.new(|cx| KeyPopover::new("popover", props, window, cx)));
    }
    example
}

fn move_to(id: &'static str, window: &mut Window, cx: &mut App) {
    let Some(found) = gpui_kit::test::TestWindowExt::try_find(window, id) else {
        eprintln!("no element {id}");
        return;
    };
    let event = MouseMoveEvent {
        position: found.bounds().center(),
        pressed_button: None,
        modifiers: Modifiers::default(),
    };
    window.dispatch_event(event.to_platform_input(), cx);
}

pub fn type_key(key: &'static str, window: &mut Window, cx: &mut App) {
    let key = Keystroke::parse(key).expect("a keystroke").with_simulated_ime();
    window.dispatch_keystroke(key, cx);
}

/// Brings the scene to the state its screenshot shows.
fn act(scene: &str, example: &Entity<Example>, window: &mut Window, cx: &mut App) {
    // The virtual server's pointer rests in the middle of the screen: move it
    // out of the way, so that no tile is hovered.
    let away = MouseMoveEvent {
        position: point(px(4.), px(1000.)),
        pressed_button: None,
        modifiers: Modifiers::default(),
    };
    window.dispatch_event(away.to_platform_input(), cx);
    let draw = |window: &mut Window, cx: &mut App| {
        window.refresh();
        window.draw(cx).clear(cx);
    };
    let picker = example.read(cx).picker.clone();
    let tab = match scene {
        "layers" => Some("layers"),
        "modifiers" => Some("modifiers"),
        "system" => Some("system"),
        "macro" | "entrybubble" => Some("macro"),
        "tapdance" => Some("tapDance"),
        "combo" => Some("combo"),
        "keyoverride" => Some("keyOverride"),
        "behavior" => Some("behavior"),
        _ if scene.starts_with("keyboard") => Some("keyboard"),
        _ => None,
    };
    if let (Some(tab), Some(picker)) = (tab, picker) {
        picker.update(cx, |picker, cx| picker.select_tab(tab, cx));
    }
    draw(window, cx);
    draw(window, cx);
    match scene {
        "bubble" => move_to("pick-KC_ENTER", window, cx),
        "entrybubble" => move_to("macro-tile-2", window, cx),
        "reorder" => {
            gpui_kit::test::TestWindowExt::click(window, "picker-tab-layers", cx);
            window.dispatch_keystroke(Keystroke::parse("shift-f10").expect("a keystroke"), cx);
        }
        "keyboard-board" => {
            gpui_kit::test::TestWindowExt::click(window, "picker-device-a", cx);
        }
        "popover-code" => gpui_kit::test::TestWindowExt::click(window, "popover-tab-code", cx),
        "field" => {
            let fields = example.read(cx).fields.clone();
            let field = fields.and_then(|fields| fields.read(cx).field(1).cloned());
            if let Some(field) = field {
                let key = field.read(cx).key().clone();
                let slot = Slot::Key(MatrixPos::new(0, 0));
                if let Some(bounds) = key.read(cx).key_bounds(slot) {
                    let at = point(bounds.center().x, bounds.top() + bounds.size.height * 0.75);
                    click_at(at, window, cx);
                }
            }
        }
        _ => {}
    }
    draw(window, cx);
}

fn click_at(at: gpui_kit::Point<gpui_kit::Pixels>, window: &mut Window, cx: &mut App) {
    let button = gpui_kit::MouseButton::Left;
    let modifiers = Modifiers::default();
    let moved = MouseMoveEvent { position: at, pressed_button: None, modifiers };
    window.dispatch_event(moved.to_platform_input(), cx);
    window.draw(cx).clear(cx);
    let down =
        gpui_kit::MouseDownEvent { button, position: at, modifiers, click_count: 1, first_mouse: false };
    window.dispatch_event(down.to_platform_input(), cx);
    let up = gpui_kit::MouseUpEvent { button, position: at, modifiers, click_count: 1 };
    window.dispatch_event(up.to_platform_input(), cx);
}

struct Options {
    scene: String,
    theme: ColorScheme,
    zoom: u32,
    bench: bool,
}

fn options() -> Result<Options, String> {
    let mut options = Options { scene: "basic".into(), theme: ColorScheme::Light, zoom: 100, bench: false };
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
        let scene = if options.bench { "bench".to_owned() } else { options.scene.clone() };
        let bench = options.bench;
        let built = scene.clone();
        let opened =
            app::open_window(window_options, cx, move |window, cx| cx.new(|cx| example(&built, window, cx)));
        cx.spawn(async move |cx| {
            let (window, view) = opened.await?;
            // Let the window get its size and draw once.
            cx.background_executor().timer(Duration::from_millis(500)).await;
            if bench {
                bench::run(window, view, cx).await?;
                cx.update(|cx| cx.quit());
                return Ok(());
            }
            window.update(cx, |_, window, cx| {
                window.draw(cx).clear(cx);
                act(&scene, &view, window, cx);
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
