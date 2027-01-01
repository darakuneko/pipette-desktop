// SPDX-License-Identifier: GPL-2.0-or-later
//! A keyboard's keycodes and headless windows showing the pickers.

#![allow(dead_code)] // each test file uses a part of it

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, EventEmitter, TestAppContext, Window, div};
use pipette_keycodes::{KeyboardContext, KeycodeTable};
use pipette_ui::picker::{Picker, PickerEvent, PickerProps};

use super::common::recorded_catalog;
pub use super::common::{Fixture, Host, init, open_sized};

/// A Vial 6 keyboard with four layers, macros and tap dances.
pub fn table() -> Arc<KeycodeTable> {
    let features = ["caps_word", "layer_lock", "persistent_default_layer", "repeat_key"];
    let keyboard = KeyboardContext {
        vial_protocol: 6,
        layers: 4,
        macro_count: 16,
        tap_dance_count: 32,
        custom_keycodes: None,
        midi: String::new(),
        supported_features: features.iter().map(|f| (*f).to_owned()).collect::<HashSet<_>>(),
    };
    Arc::new(KeycodeTable::for_keyboard(&keyboard).expect("the keycodes are known"))
}

/// What a view reported.
pub type Events<E> = Rc<RefCell<Vec<E>>>;

pub struct Shown<V, E> {
    pub view: Option<Entity<V>>,
    pub events: Events<E>,
    build: fn(&mut Window, &mut gpui_kit::App) -> Entity<V>,
    size: (f32, f32),
}

fn draw<V: gpui_kit::Render + EventEmitter<E>, E: Clone + 'static>(
    state: &mut Shown<V, E>,
    window: &mut Window,
    cx: &mut Context<Host<Shown<V, E>>>,
) -> gpui_kit::AnyElement {
    if state.view.is_none() {
        let view = (state.build)(window, cx);
        let events = state.events.clone();
        cx.subscribe(&view, move |_, _, event: &E, _| events.borrow_mut().push(event.clone())).detach();
        state.view = Some(view);
    }
    let (width, height) = state.size;
    div()
        .w(gpui_kit::px(width))
        .h(gpui_kit::px(height))
        .flex()
        .flex_col()
        .children(state.view.clone())
        .into_any_element()
}

/// A window of `size` showing what `build` makes, in the recorded English.
pub fn show<V: gpui_kit::Render + EventEmitter<E>, E: Clone + 'static>(
    cx: &mut TestAppContext,
    size: (f32, f32),
    build: fn(&mut Window, &mut gpui_kit::App) -> Entity<V>,
) -> Fixture<Shown<V, E>> {
    init(cx);
    cx.update(|cx| pipette_ui::i18n::set_catalog(recorded_catalog(), cx));
    let state = Shown { view: None, events: Rc::default(), build, size };
    let ui = open_sized(cx, size, state, draw::<V, E>);
    // The panes measure their width in the first frame and draw again.
    ui.frame(cx);
    ui
}

impl<V: 'static, E: Clone + 'static> Fixture<Shown<V, E>> {
    pub fn view(&self, cx: &mut TestAppContext) -> Entity<V> {
        self.read(cx, |state| state.view.clone().expect("the view was built"))
    }

    pub fn take(&self, cx: &mut TestAppContext) -> Vec<E> {
        self.read(cx, |state| state.events.borrow_mut().drain(..).collect())
    }

    /// Changes the view and draws again.
    pub fn change(&self, cx: &mut TestAppContext, change: impl FnOnce(&mut V, &mut Window, &mut Context<V>)) {
        let view = self.view(cx);
        self.with(cx, |window, cx| view.update(cx, |view, cx| change(view, window, cx)));
        self.frame(cx);
        self.frame(cx);
    }
}

impl<V: 'static, E: Clone + 'static> Fixture<Shown<V, E>> {
    /// Clicks the element `id`, whose name is made while the test runs.
    pub fn press_id(&self, cx: &mut TestAppContext, id: &str) {
        let id = gpui_kit::ElementId::Name(id.to_owned().into());
        self.with(cx, |window, cx| {
            gpui_kit::test::TestWindowExt::click(window, id, cx);
        });
        self.frame(cx);
    }

    pub fn has(&self, cx: &mut TestAppContext, id: &str) -> bool {
        let id = gpui_kit::ElementId::Name(id.to_owned().into());
        self.with(cx, |window, _| gpui_kit::test::TestWindowExt::try_find(window, id).is_some())
    }

    pub fn label_of(&self, cx: &mut TestAppContext, id: &str) -> Option<String> {
        let id = gpui_kit::ElementId::Name(id.to_owned().into());
        self.with(cx, |window, _| {
            gpui_kit::test::TestWindowExt::try_find(window, id)
                .and_then(|found| found.label().map(str::to_owned))
        })
    }

    pub fn hover_id(&self, cx: &mut TestAppContext, id: &str) {
        let id = gpui_kit::ElementId::Name(id.to_owned().into());
        self.with(cx, |window, cx| gpui_kit::test::TestWindowExt::hover(window, id, cx));
        self.frame(cx);
    }

    pub fn type_text(&self, cx: &mut TestAppContext, text: &str) {
        self.with(cx, |window, cx| gpui_kit::test::TestWindowExt::input(window, text, cx));
        self.frame(cx);
    }
}

pub type PickerUi = Fixture<Shown<Picker, PickerEvent>>;

/// The keymap editor's picker with every extra, in an ANSI view.
pub fn editor_props() -> PickerProps {
    let mut props = PickerProps::new(table());
    props.view_selectable = true;
    props.show_hint = true;
    props.multi_select = true;
    props.reorderable = true;
    props
}
