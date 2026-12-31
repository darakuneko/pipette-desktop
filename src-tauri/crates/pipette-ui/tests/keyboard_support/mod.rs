// SPDX-License-Identifier: GPL-2.0-or-later
//! A keyboard widget in a headless window, a layout with the awkward shapes,
//! and the pointer's events.

#![allow(dead_code)] // each test file uses a part of it

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, Entity, KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, TestAppContext, Window, div, point, px,
};
use pipette_layout::geometry::{key_face_rect, key_rotation};
use pipette_layout::{EncoderPos, KleKey, MatrixPos, parse_kle};
use pipette_ui::keyboard::{
    ClickModifiers, KeyLegend, KeyboardEvent, KeyboardProps, KeyboardView, Part, Slot, keyboard,
};

use crate::common::{Fixture, Host, open_sized};

/// Three plain keys, two encoder directions, an ISO enter and a turned pair.
const LAYOUT: &str = r#"[
  ["0,0", "0,1", "0,2", {"x": 0.5}, "0,0\n\n\n\n\n\n\n\n\ne", "0,1\n\n\n\n\n\n\n\n\ne"],
  [{"x": 4.25, "w": 1.25, "h": 2, "w2": 1.5, "h2": 1, "x2": -0.25}, "1,4"],
  [{"r": 30, "rx": 1, "ry": 2.5}, "2,0", {"w": 1.5}, "2,1"]
]"#;

pub const PLAIN: Slot = key(0, 0);
pub const SECOND: Slot = key(0, 1);
pub const MASKED: Slot = key(0, 2);
pub const ISO: Slot = key(1, 4);
pub const TURNED: Slot = key(2, 0);
pub const TURNED_WIDE: Slot = key(2, 1);
pub const CW: Slot = encoder(0, 0);
pub const CCW: Slot = encoder(0, 1);

pub const fn key(row: u32, col: u32) -> Slot {
    Slot::Key(MatrixPos { row, col })
}

pub const fn encoder(index: u32, direction: u8) -> Slot {
    Slot::Encoder(EncoderPos { index, direction })
}

pub fn keys(kle: &str) -> Arc<[KleKey]> {
    let value = pipette_js_json::parse(kle).expect("JSON");
    let pipette_js_json::Value::Array(rows) = value else { panic!("rows") };
    parse_kle(&rows).expect("KLE").keys.into()
}

pub fn set(slots: &[Slot]) -> Arc<HashSet<Slot>> {
    Arc::new(slots.iter().copied().collect())
}

pub fn legends() -> Arc<HashMap<Slot, KeyLegend>> {
    let masked = KeyLegend { outer: "LT 1".into(), inner: "Space".into(), masked: true };
    Arc::new(HashMap::from([
        (PLAIN, KeyLegend::plain("Esc")),
        (SECOND, KeyLegend::plain("!\n1")),
        (MASKED, masked.clone()),
        (ISO, KeyLegend::plain("Enter")),
        (TURNED, KeyLegend::plain("変換")),
        (TURNED_WIDE, masked.clone()),
        (CW, KeyLegend::plain("Vol+")),
        (CCW, masked),
    ]))
}

pub fn props() -> KeyboardProps {
    let mut props = KeyboardProps { keys: keys(LAYOUT), legends: legends(), ..KeyboardProps::default() };
    props.options.drag_swap = true;
    props.options.label = "Keymap".into();
    props
}

pub struct Screen {
    props: KeyboardProps,
    pub view: Option<Entity<KeyboardView>>,
    pub events: Vec<KeyboardEvent>,
    /// Where the keyboard's pane is, and how tall it is before it clips.
    pub left: f32,
    pub height: f32,
    /// Whether the keyboard is drawn at all.
    pub shown: bool,
    /// A panel over the keys right of the first column, as a popover is.
    pub covered: bool,
    /// The keys that reach the app around the keyboard, as "ctrl-z".
    pub typed: Vec<String>,
}

/// The widget's top left corner in the window.
pub const ORIGIN: f32 = 40.;

/// A keystroke as "ctrl-shift-z".
fn typed(keystroke: &Keystroke) -> String {
    let held = keystroke.modifiers;
    let names = [(held.control, "ctrl-"), (held.alt, "alt-"), (held.shift, "shift-")];
    let held: String = names.into_iter().filter(|(on, _)| *on).map(|(_, name)| name).collect();
    held + &keystroke.key
}

fn draw(screen: &mut Screen, window: &mut Window, cx: &mut Context<Host<Screen>>) -> gpui_kit::AnyElement {
    let view = match &screen.view {
        Some(view) => view.clone(),
        None => {
            let props = screen.props.clone();
            let view = cx.new(|cx| KeyboardView::new("kb", props, window, cx));
            cx.subscribe(&view, |host, _, event: &KeyboardEvent, _| host.state.events.push(event.clone()))
                .detach();
            screen.view = Some(view.clone());
            view
        }
    };
    let pane = div()
        .absolute()
        .left(px(screen.left))
        .top(px(ORIGIN))
        .h(px(screen.height))
        .w(px(700.))
        .overflow_hidden();
    let panel = div().occlude().absolute().left(px(94.)).top(px(0.)).w(px(300.)).h(px(600.));
    div()
        .size_full()
        .relative()
        .on_key_down(cx.listener(|host, event: &KeyDownEvent, _, _| {
            host.state.typed.push(typed(&event.keystroke));
        }))
        .children(screen.shown.then(|| pane.child(keyboard(&view, window, cx))))
        .children(screen.covered.then_some(panel))
        .into_any_element()
}

pub struct Kb {
    pub ui: Fixture<Screen>,
}

impl Kb {
    pub fn open(cx: &mut TestAppContext, props: KeyboardProps) -> Self {
        let screen = Screen {
            props,
            view: None,
            events: Vec::new(),
            left: ORIGIN,
            height: 620.,
            shown: true,
            covered: false,
            typed: Vec::new(),
        };
        Self { ui: open_sized(cx, (900., 700.), screen, draw) }
    }

    /// Changes what is around the keyboard and draws again.
    pub fn change(&self, cx: &mut TestAppContext, change: impl FnOnce(&mut Screen)) {
        self.ui.host.update(cx, |host, cx| {
            change(&mut host.state);
            cx.notify();
        });
        self.ui.frame(cx);
    }

    /// The index of a key's shape, and its bounds in the window.
    pub fn shape(&self, cx: &mut TestAppContext, slot: Slot) -> (usize, Bounds<Pixels>) {
        self.read(cx, |view| {
            let shape = view.scene().find(slot).expect("a key");
            (shape, view.shape_bounds(shape).expect("drawn"))
        })
    }

    pub fn clicked(&self, cx: &mut TestAppContext, slot: Slot, part: Part) -> KeyboardEvent {
        self.clicked_with(cx, slot, part, ClickModifiers::default())
    }

    pub fn clicked_with(
        &self,
        cx: &mut TestAppContext,
        slot: Slot,
        part: Part,
        modifiers: ClickModifiers,
    ) -> KeyboardEvent {
        let (shape, bounds) = self.shape(cx, slot);
        KeyboardEvent::Click { slot, shape, part, modifiers, bounds }
    }

    pub fn hover_start(&self, cx: &mut TestAppContext, slot: Slot, part: Part) -> KeyboardEvent {
        let (shape, bounds) = self.shape(cx, slot);
        KeyboardEvent::HoverStart { slot, shape, part, bounds }
    }

    pub fn double_clicked(&self, cx: &mut TestAppContext, slot: Slot, part: Part) -> KeyboardEvent {
        let (shape, bounds) = self.shape(cx, slot);
        KeyboardEvent::DoubleClick { slot, shape, part, bounds }
    }

    /// Draws what changed and replays the cached rest, as the app does.
    pub fn draw_changes(&self, cx: &mut TestAppContext) {
        self.ui.with(cx, |window, cx| window.draw(cx).clear(cx));
    }

    /// Moves to a key, then presses there and moves to another with the button
    /// held.
    pub fn drag(&self, cx: &mut TestAppContext, from: Slot, to: Slot) -> Point<Pixels> {
        let (a, b) = (self.at(cx, from, Part::Outer), self.at(cx, to, Part::Outer));
        self.move_to(cx, a, None);
        self.down(cx, a, MouseButton::Left);
        self.move_to(cx, b, Some(MouseButton::Left));
        b
    }

    pub fn view(&self, cx: &mut TestAppContext) -> Entity<KeyboardView> {
        self.ui.read(cx, |screen| screen.view.clone()).expect("drawn")
    }

    pub fn read<R>(&self, cx: &mut TestAppContext, read: impl FnOnce(&KeyboardView) -> R) -> R {
        let view = self.view(cx);
        view.read_with(cx, |view, _| read(view))
    }

    /// The events since the last call.
    pub fn events(&self, cx: &mut TestAppContext) -> Vec<KeyboardEvent> {
        self.ui.host.update(cx, |host, _| std::mem::take(&mut host.state.events))
    }

    pub fn set_props(&self, cx: &mut TestAppContext, change: impl FnOnce(&mut KeyboardProps)) {
        let view = self.view(cx);
        self.ui.with(cx, |window, cx| {
            view.update(cx, |view, cx| {
                let mut props = view.props().clone();
                change(&mut props);
                view.set_props(props, window, cx);
            });
        });
        self.ui.frame(cx);
    }

    /// The window position of a part of a key, from the layout's own
    /// geometry: independent of the widget's scene.
    pub fn at(&self, cx: &mut TestAppContext, slot: Slot, part: Part) -> Point<Pixels> {
        let zoom = self.ui.with(cx, |window, _| window.rem_size().as_f32() / 16.);
        self.read(cx, |view| {
            let key = view.props().keys.iter().find(|key| Slot::of(key) == Some(slot)).expect("a key");
            let scale = view.props().scale;
            let face = key_face_rect(key, scale);
            let masked = view.props().legends.get(&slot).is_some_and(|legend| legend.masked);
            // The top of a tap/hold key is its outer part, the bottom its
            // inner one.
            let down = match (masked, part) {
                (true, Part::Outer) => 0.2,
                (true, Part::Inner) => 0.7,
                _ => 0.5,
            };
            let local = if key.is_encoder() {
                let circle = pipette_layout::geometry::encoder_face_shape(key, scale);
                let down = match (masked, part) {
                    (true, Part::Outer) => -0.5,
                    (true, Part::Inner) => 0.35,
                    _ => 0.,
                };
                (circle.cx, circle.cy + circle.r * down)
            } else {
                (face.x + face.w / 2., face.y + face.h * down)
            };
            let drawn = key_rotation(key, scale).map_or(local, |rotation| rotation.apply(local));
            to_window(view, drawn, zoom)
        })
    }

    pub fn dispatch(&self, cx: &mut TestAppContext, event: impl gpui_kit::InputEvent) {
        let event = event.to_platform_input();
        self.ui.with(cx, |window, cx| {
            window.dispatch_event(event, cx);
        });
        self.ui.frame(cx);
    }

    pub fn move_to(&self, cx: &mut TestAppContext, position: Point<Pixels>, pressed: Option<MouseButton>) {
        let modifiers = Modifiers::default();
        self.dispatch(cx, MouseMoveEvent { position, pressed_button: pressed, modifiers });
    }

    pub fn down(&self, cx: &mut TestAppContext, position: Point<Pixels>, button: MouseButton) {
        self.down_with(cx, position, button, Modifiers::default(), 1);
    }

    pub fn down_with(
        &self,
        cx: &mut TestAppContext,
        position: Point<Pixels>,
        button: MouseButton,
        modifiers: Modifiers,
        click_count: usize,
    ) {
        self.dispatch(cx, MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    }

    pub fn up(&self, cx: &mut TestAppContext, position: Point<Pixels>, button: MouseButton) {
        self.up_with(cx, position, button, Modifiers::default(), 1);
    }

    pub fn up_with(
        &self,
        cx: &mut TestAppContext,
        position: Point<Pixels>,
        button: MouseButton,
        modifiers: Modifiers,
        click_count: usize,
    ) {
        self.dispatch(cx, MouseUpEvent { button, position, modifiers, click_count });
    }

    pub fn click(&self, cx: &mut TestAppContext, position: Point<Pixels>) {
        self.move_to(cx, position, None);
        self.down(cx, position, MouseButton::Left);
        self.up(cx, position, MouseButton::Left);
    }
}

/// A point of the drawing in window coordinates.
pub fn to_window(view: &KeyboardView, (x, y): (f64, f64), zoom: f32) -> Point<Pixels> {
    let bounds = view.scene().bounds;
    point(px(ORIGIN + (x - bounds.origin_x) as f32 * zoom), px(ORIGIN + (y - bounds.origin_y) as f32 * zoom))
}

pub fn background() -> KeyboardEvent {
    KeyboardEvent::BackgroundClick { modifiers: ClickModifiers::default() }
}

/// The events that name what was done, without presses and hover.
pub fn acts(events: Vec<KeyboardEvent>) -> Vec<KeyboardEvent> {
    events
        .into_iter()
        .filter(|event| {
            !matches!(
                event,
                KeyboardEvent::Press { .. } | KeyboardEvent::HoverStart { .. } | KeyboardEvent::HoverEnd
            )
        })
        .collect()
}

pub fn contains(bounds: Bounds<Pixels>, at: Point<Pixels>) -> bool {
    bounds.contains(&at)
}
