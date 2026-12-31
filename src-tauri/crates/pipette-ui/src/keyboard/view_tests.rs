// SPDX-License-Identifier: GPL-2.0-or-later
//! What a screen reader's buttons do: headless windows cannot send their
//! actions, so the method behind them is called.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::Root;
use gpui_kit::{AppContext as _, TestAppContext, px, size};
use pipette_layout::{KleKey, MatrixPos};

use super::{KeyboardEvent, KeyboardProps, KeyboardView, Part, Slot};

#[gpui_kit::test]
fn each_button_clicks_or_double_clicks_its_part(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let props = KeyboardProps { keys: Arc::from(vec![KleKey::default()]), ..KeyboardProps::default() };
    let events = Rc::new(RefCell::new(Vec::new()));
    let mut keyboard = None;
    cx.open_window(size(px(300.), px(200.)), |window, cx| {
        let view = cx.new(|cx| KeyboardView::new("kb", props, window, cx));
        let seen = events.clone();
        cx.subscribe(&view, move |_, _, event: &KeyboardEvent, _| seen.borrow_mut().push(event.clone()))
            .detach();
        keyboard = Some(view.clone());
        Root::new(view, window, cx)
    });
    let keyboard = keyboard.expect("the window was built");
    let slot = Slot::Key(MatrixPos::new(0, 0));
    keyboard.update(cx, |view, cx| {
        view.press_node((0, slot), Part::Inner, false, cx);
        view.press_node((0, slot), Part::Outer, true, cx);
        // A button made for a key that has given its place to another.
        view.press_node((0, Slot::Key(MatrixPos::new(1, 0))), Part::Outer, true, cx);
    });
    let done: Vec<_> = events
        .borrow()
        .iter()
        .cloned()
        .map(|event| match event {
            KeyboardEvent::Click { slot, part, .. } => ("click", slot, part),
            KeyboardEvent::DoubleClick { slot, part, .. } => ("double", slot, part),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(done, [("click", slot, Part::Inner), ("double", slot, Part::Outer)]);
}
