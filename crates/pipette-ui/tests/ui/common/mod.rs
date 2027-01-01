// SPDX-License-Identifier: GPL-2.0-or-later
//! Headless windows on GPUI Kit's root, showing a test's own state.

#![allow(dead_code)] // each test file uses a part of it

use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, Render, TestAppContext, Window,
    WindowHandle, px, size,
};
use pipette_i18n::Catalog;

/// The id of the part `name` of the component `id`.
pub fn part(id: &'static str, name: &'static str) -> gpui_kit::ElementId {
    pipette_ui::components::child_id(&id.into(), name)
}

type Draw<S> = fn(&mut S, &mut Window, &mut Context<Host<S>>) -> AnyElement;

pub struct Host<S> {
    pub state: S,
    pub renders: usize,
    draw: Draw<S>,
}

impl<S: 'static> Render for Host<S> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        (self.draw)(&mut self.state, window, cx)
    }
}

pub struct Fixture<S> {
    pub window: WindowHandle<Root>,
    pub host: Entity<Host<S>>,
}

/// The English the recorded texts were made from (the copy of pipette-i18n's
/// tests), which a change of english.json leaves as it is.
pub fn recorded_catalog() -> Catalog {
    let english = include_str!("../../../../pipette-i18n/tests/fixtures/english.json");
    Catalog::english().with_base(&pipette_js_json::parse(english).expect("the recorded English"))
}

/// Sets the app up as the program does.
pub fn init(cx: &mut TestAppContext) {
    cx.update(pipette_ui::app::init);
}

/// An 800 by 600 window showing `draw(state)`, drawn once.
pub fn open<S: 'static>(cx: &mut TestAppContext, state: S, draw: Draw<S>) -> Fixture<S> {
    open_sized(cx, (800., 600.), state, draw)
}

pub fn open_sized<S: 'static>(
    cx: &mut TestAppContext,
    (width, height): (f32, f32),
    state: S,
    draw: Draw<S>,
) -> Fixture<S> {
    let mut host = None;
    let window = cx.open_window(size(px(width), px(height)), |window, cx| {
        let view = cx.new(|_| Host { state, renders: 0, draw });
        host = Some(view.clone());
        Root::new(view, window, cx)
    });
    let fixture = Fixture { window, host: host.expect("the window was built") };
    fixture.frame(cx);
    fixture
}

impl<S: 'static> Fixture<S> {
    /// Runs `act` on the window, then lets everything it caused happen.
    pub fn with<R>(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = cx
            .update_window(self.window.into(), |_, window, cx| act(window, cx))
            .expect("the window is open");
        cx.run_until_parked();
        result
    }

    pub fn frame(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        self.with(cx, |window, cx| window.render_frame(cx));
        // Focus moved while drawing takes a second frame to show.
        self.with(cx, |window, cx| window.render_frame(cx));
    }

    pub fn click(&self, cx: &mut TestAppContext, id: &'static str) {
        self.with(cx, |window, cx| window.click(id, cx));
        self.frame(cx);
    }

    pub fn press(&self, cx: &mut TestAppContext, key: &str) {
        self.with(cx, |window, cx| window.press(key, cx));
        self.frame(cx);
    }

    pub fn hover(&self, cx: &mut TestAppContext, id: &'static str) {
        self.with(cx, |window, cx| window.hover(id, cx));
        self.frame(cx);
    }

    pub fn advance(&self, cx: &mut TestAppContext, by: Duration) {
        cx.executor().advance_clock(by);
        self.frame(cx);
    }

    pub fn find(&self, cx: &mut TestAppContext, id: &'static str) -> gpui_kit::test::ElementSnapshot {
        self.with(cx, |window, _| window.find(id))
    }

    pub fn exists(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        self.with(cx, |window, _| window.try_find(id).is_some())
    }

    pub fn focused(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        self.find(cx, id).focused() == Some(true)
    }

    /// Clicks the part `name` of the component `id`.
    pub fn click_part(&self, cx: &mut TestAppContext, id: &'static str, name: &'static str) {
        self.with(cx, |window, cx| window.click(part(id, name), cx));
        self.frame(cx);
    }

    pub fn find_part(
        &self,
        cx: &mut TestAppContext,
        id: &'static str,
        name: &'static str,
    ) -> Option<gpui_kit::test::ElementSnapshot> {
        self.with(cx, |window, _| window.try_find(part(id, name)))
    }

    pub fn read<R>(&self, cx: &mut TestAppContext, read: impl FnOnce(&S) -> R) -> R {
        self.host.read_with(cx, |host, _| read(&host.state))
    }
}
