// SPDX-License-Identifier: GPL-2.0-or-later
//! What a modal does with content larger than its room, and that it looks the
//! same wherever in the tree it is drawn.

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyElement, Context, FocusHandle, ScrollDelta, SharedString, TestAppContext, TestSupportExt as _, Window,
    div, point, px,
};

use crate::common::{Host, init, open, open_sized};
use pipette_ui::components::{
    Button, ChangeEntity as _, ConfirmButton, Modal, ModalBody, ModalFooter, ModalHeader, ModalHeight,
    Select, SelectOption,
};
use pipette_ui::components::{TabBar, TabPanel, Tooltip};
use pipette_ui::metrics::{MODAL_SM, space};
use pipette_ui::shell::StatusBar;
use pipette_ui::zoom;

#[derive(Default)]
struct S {
    tab: SharedString,
    /// Tabs over a `TabPanel` instead of a `ModalBody`.
    tabbed: bool,
    bare: bool,
    in_status_bar: bool,
    focus: Option<FocusHandle>,
}

type Cx<'a> = Context<'a, Host<S>>;

fn rows(n: usize) -> impl Iterator<Item = gpui_kit::Div> {
    (0..n).map(|i| div().h(px(20.)).flex_shrink_0().child(format!("r{i}")))
}

fn tall(s: &mut S, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let close = s.focus.get_or_insert_with(|| cx.focus_handle()).clone();
    let host = cx.entity();
    let modal = Modal::new("m", "M")
        .initial_focus(&close)
        .child(ModalHeader::new("Title", "m-close", |_, _| {}).close_focus(&close));
    let top = div().id("top").test_support().h(px(20.)).flex_shrink_0().child("top");
    let modal = if s.bare {
        // Rows straight in the modal: the whole panel scrolls.
        modal.child(top).children(rows(100)).child(ModalFooter::new().child(Button::new("save", "Save")))
    } else if s.tabbed {
        modal
            .child(TabBar::new("t", s.tab.clone()).tab("0", "A").tab("1", "B").on_change(
                move |tab, _, cx| {
                    let tab = tab.clone();
                    host.change(cx, |host, _| host.state.tab = tab)
                },
            ))
            .child(TabPanel::new("panel", s.tab.clone(), "Panel").child(top).children(rows(100)))
            .child(ModalFooter::new().divided().child(Button::new("save", "Save")))
    } else {
        modal
            .child(ModalBody::new("body").child(top).children(rows(100)))
            .child(ModalFooter::new().child(Button::new("save", "Save")))
    };
    div().size_full().child(modal).into_any_element()
}

fn scroll(ui: &crate::common::Fixture<S>, cx: &mut TestAppContext, id: gpui_kit::ElementId, by: f32) {
    ui.with(cx, |window, cx| window.scroll(id, ScrollDelta::Pixels(point(px(0.), px(by))), cx));
    ui.frame(cx);
}

#[gpui_kit::test]
fn a_body_scrolls_between_its_header_and_footer(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), tall);
    assert!(ui.focused(cx, "m-close"), "the initial focus");
    let panel = ui.find(cx, "m").bounds();
    assert_eq!(panel.size.height, px(540.), "90% of the window");
    let save = ui.find(cx, "save").bounds();
    assert!(save.bottom() <= panel.bottom(), "{save:?} {panel:?}");
    let top = ui.find(cx, "top").bounds().top();
    scroll(&ui, cx, "body".into(), -300.);
    assert_eq!(ui.find(cx, "top").bounds().top(), top - px(300.));
    assert_eq!(ui.find(cx, "save").bounds(), save, "the footer stays");
}

#[gpui_kit::test]
fn tall_content_without_a_body_is_reachable(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S { bare: true, ..S::default() }, tall);
    let panel = ui.find(cx, "m").bounds();
    assert!(ui.find(cx, "save").bounds().top() > panel.bottom());
    scroll(&ui, cx, crate::common::part("m", "content"), -5000.);
    let save = ui.find(cx, "save").bounds();
    assert!(save.bottom() <= panel.bottom(), "{save:?} {panel:?}");
}

#[gpui_kit::test]
fn each_tab_keeps_its_scroll_position(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S { tabbed: true, tab: "0".into(), ..S::default() }, tall);
    let start = ui.find(cx, "top").bounds().top();
    scroll(&ui, cx, "panel".into(), -300.);
    assert_eq!(ui.find(cx, "top").bounds().top(), start - px(300.));
    ui.click(cx, "t-tab-1");
    assert_eq!(ui.find(cx, "top").bounds().top(), start, "another tab starts at its top");
    ui.click(cx, "t-tab-0");
    assert_eq!(ui.find(cx, "top").bounds().top(), start - px(300.));
}

const LONG: &str = "This text is long enough that it has to wrap inside a small modal and the modal must show \
                    every word of it to the user.";

fn inherit(s: &mut S, _: &mut Window, _: &mut Cx) -> AnyElement {
    let modal = Modal::new("m", "M").width(MODAL_SM).child(div().id("text").test_support().child(LONG));
    if s.in_status_bar {
        div().size_full().child(StatusBar::new("bar").left(modal)).into_any_element()
    } else {
        div().size_full().child(modal).into_any_element()
    }
}

#[gpui_kit::test]
fn a_modal_drawn_in_the_status_bar_looks_the_same(cx: &mut TestAppContext) {
    let size = |cx: &mut TestAppContext, in_status_bar| {
        init(cx);
        let ui = open(cx, S { in_status_bar, ..S::default() }, inherit);
        ui.find(cx, "text").bounds().size
    };
    let free = size(cx, false);
    assert!(free.width <= px(440.) && free.height > px(30.), "{free:?}");
    assert_eq!(size(cx, true), free);
}

fn bubbles(_: &mut S, _: &mut Window, _: &mut Cx) -> AnyElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .justify_end()
        .child(Tooltip::new("free", LONG, Button::new("free-button", "F")))
        .child(StatusBar::new("bar").left(Tooltip::new("bar-tip", LONG, Button::new("bar-button", "T"))))
        .child(div().truncate().w(px(100.)).child(Tooltip::new("cut", LONG, Button::new("cut-button", "C"))))
        .into_any_element()
}

#[gpui_kit::test]
fn a_tooltip_takes_no_text_style_from_around_it(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, S::default(), bubbles);
    let size = |cx: &mut TestAppContext, id| {
        ui.hover(cx, id);
        ui.advance(cx, Duration::from_millis(300));
        ui.find_part(cx, id, "bubble").expect("open").bounds().size
    };
    let free = size(cx, "free");
    assert!(free.width <= px(384.) && free.height > px(30.), "{free:?}");
    assert_eq!(size(cx, "bar-tip"), free);
    assert_eq!(size(cx, "cut"), free);
}

fn wide(_: &mut S, _: &mut Window, _: &mut Cx) -> AnyElement {
    let long = "キーボードレイアウトの表示名とその詳しい説明がとても長い場合の項目";
    let options = vec![SelectOption::new("a", "A"), SelectOption::new("b", long)];
    let title = "とても長い日本語の見出し".repeat(3);
    let tabs = ["タップダンス", "マクロ設定", "コンボ", "キーオーバーライド", "リピートキー"]
        .iter()
        .enumerate()
        .fold(TabBar::new("tabs", "t0"), |bar, (i, label)| bar.tab(format!("t{i}"), *label));
    let row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(space(4.))
        .px(space(4.))
        .child(div().id("label").test_support().flex_shrink_0().child("キーボードの配列"))
        .child(Select::new("select", "S", options, "a"));
    let buttons = div()
        .flex()
        .gap(space(2.))
        .child(ConfirmButton::new(
            "confirm",
            "設定をすべて初期状態に戻す",
            "本当に設定をすべて初期状態に戻しますか？元に戻せません",
            true,
        ))
        .child(Button::new("discard", "保存せずに閉じる"))
        .child(Button::new("keep", "保存して続ける"));
    div()
        .size_full()
        .child(
            Modal::new("m", "M")
                .width(MODAL_SM)
                .height(ModalHeight::Content)
                .child(ModalHeader::new(title, "close", |_, _| {}))
                .child(tabs)
                .child(row)
                .child(buttons),
        )
        .into_any_element()
}

#[gpui_kit::test]
fn long_texts_stay_inside_the_modal_at_any_zoom(cx: &mut TestAppContext) {
    for percent in [50, 100, 200] {
        init(cx);
        cx.update(|cx| zoom::set_zoom_factor(percent, cx));
        let ui = open_sized(cx, (1280., 1024.), S::default(), wide);
        let panel = ui.find(cx, "m").bounds();
        for id in ["close", "tabs-tab-t0", "tabs-tab-t4", "label", "select", "confirm", "discard", "keep"] {
            let bounds = ui.find(cx, id).bounds();
            assert!(bounds.right() <= panel.right() + px(0.5), "{percent}% {id}: {bounds:?} {panel:?}");
            assert!(bounds.size.width > px(0.), "{percent}% {id}");
        }
    }
}
