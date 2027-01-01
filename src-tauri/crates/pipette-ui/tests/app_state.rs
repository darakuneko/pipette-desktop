// SPDX-License-Identifier: GPL-2.0-or-later
//! Language, theme and zoom reaching the open windows, the window's frame, and
//! the state staying while no window is open.

mod common;

use std::sync::Arc;

use gpui_kit::component::theme::Theme;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Role, TestAppContext, Window, div, px};

use common::{Host, init, open};
use gpui_kit::component::input::{InputState, TextareaState};
use pipette_ui::components::{
    Button, Modal, TextArea, TextInput, Toggle, new_input_state, new_textarea_state,
};
use pipette_ui::i18n::{self, Catalog, Translate as _};
use pipette_ui::metrics::MODAL_SM;
use pipette_ui::shell::{StatusBar, TitleBarMode, WindowShell, set_title_bar_mode};
use pipette_ui::theme::{self, ActivePalette as _, ColorScheme, Palette, ThemePack, ThemeSelection};
use pipette_ui::zoom;

struct Screen {
    modal: bool,
}

fn screen(state: &mut Screen, _: &mut Window, cx: &mut Context<Host<Screen>>) -> gpui_kit::AnyElement {
    WindowShell::new("Pipette")
        .status_bar(StatusBar::new("status-bar").left("Keyboard").right("Ready"))
        .child(div().flex().child(Button::new("close-label", cx.t("common.close"))))
        .child(div().flex().child(Toggle::new("switch", "Switch", false)))
        .children(state.modal.then(|| Modal::new("dialog", "Dialog").width(MODAL_SM).child("body")))
        .into_any_element()
}

/// The Japanese pack as the test expects its texts: pipette-i18n's copy.
fn japanese() -> Catalog {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../pipette-i18n/tests/fixtures/sample-packs/i18n/i18n-packs-Japanese.json"
    );
    let text = std::fs::read_to_string(path).expect("the Japanese pack");
    Catalog::with_pack("japanese", &pipette_js_json::parse(&text).expect("JSON"))
}

#[gpui_kit::test]
fn a_change_of_language_redraws_the_open_window(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Screen { modal: false }, screen);
    assert_eq!(ui.find(cx, "close-label").label(), Some("Close"));
    let renders = ui.host.read_with(cx, |host, _| host.renders);

    cx.update(|cx| i18n::set_catalog(japanese(), cx));
    cx.run_until_parked();
    assert!(ui.host.read_with(cx, |host, _| host.renders) > renders, "no redraw");
    assert_eq!(ui.find(cx, "close-label").label(), Some("閉じる"));
}

#[gpui_kit::test]
fn the_theme_follows_the_choice_and_keeps_the_kit_in_step(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Screen { modal: false }, screen);
    let check = |cx: &mut TestAppContext, palette: Palette, dark: bool| {
        cx.update(|cx| {
            assert_eq!(cx.palette(), palette);
            let kit = Theme::global(cx);
            assert_eq!(kit.is_dark(), dark);
            assert_eq!(kit.background, palette.surface.into());
            assert_eq!(kit.input, palette.edge.into());
            assert_eq!(kit.ring, palette.accent.into());
            assert_eq!(kit.popover, palette.surface_raised.into());
            assert_eq!(kit.scrollbar_thumb, palette.edge_strong.into());
            assert!(!kit.focus_ring);
        });
    };
    check(cx, Palette::builtin(ColorScheme::Light), false);

    let renders = ui.host.read_with(cx, |host, _| host.renders);
    cx.update(|cx| theme::set_selection(ThemeSelection::Dark, cx));
    cx.run_until_parked();
    assert!(ui.host.read_with(cx, |host, _| host.renders) > renders, "no redraw");
    check(cx, Palette::builtin(ColorScheme::Dark), true);

    // The system's scheme counts only while following it.
    cx.update(|cx| theme::set_system_scheme(ColorScheme::Light, cx));
    check(cx, Palette::builtin(ColorScheme::Dark), true);
    cx.update(|cx| theme::set_selection(ThemeSelection::System, cx));
    check(cx, Palette::builtin(ColorScheme::Light), false);
    cx.update(|cx| theme::set_system_scheme(ColorScheme::Dark, cx));
    check(cx, Palette::builtin(ColorScheme::Dark), true);

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../sample-packs/themes/solarized-light.json");
    let pack = ThemePack::from_json(&std::fs::read_to_string(path).expect("a pack")).expect("valid");
    let palette = pack.palette();
    cx.update(|cx| {
        theme::set_selection(ThemeSelection::Pack { id: "solarized".into(), pack: Arc::new(pack) }, cx)
    });
    check(cx, palette, false);
}

#[gpui_kit::test]
fn the_zoom_scales_every_size(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Screen { modal: true }, screen);
    let sizes = |cx: &mut TestAppContext| {
        ui.frame(cx);
        let rem = ui.with(cx, |window, _| window.rem_size());
        let button = ui.find(cx, "close-label").bounds().size;
        let toggle = ui.find(cx, "switch").bounds().size.width;
        let modal = ui.find(cx, "dialog").bounds().size.width;
        (rem, button.height, toggle, modal)
    };
    assert_eq!(sizes(cx), (px(16.), px(34.), px(36.), px(440.)));
    cx.update(|cx| zoom::set_zoom_factor(150, cx));
    assert_eq!(sizes(cx), (px(24.), px(51.), px(54.), px(660.)));
    cx.update(|cx| zoom::set_zoom_factor(10, cx));
    assert_eq!(cx.update(|cx| zoom::zoom_factor(cx)), 50);
    assert_eq!(sizes(cx), (px(8.), px(17.), px(18.), px(220.)));
    cx.update(|cx| zoom::set_zoom_factor(999, cx));
    assert_eq!(cx.update(|cx| zoom::zoom_factor(cx)), 200);
}

#[gpui_kit::test]
fn the_state_stays_while_no_window_is_open(cx: &mut TestAppContext) {
    init(cx);
    let first = open(cx, Screen { modal: false }, screen);
    cx.update(|cx| {
        theme::set_selection(ThemeSelection::Dark, cx);
        i18n::set_catalog(japanese(), cx);
        zoom::set_zoom_factor(150, cx);
    });
    first.with(cx, |window, _| window.remove_window());
    assert!(cx.windows().is_empty());

    let again = open(cx, Screen { modal: false }, screen);
    assert_eq!(again.find(cx, "close-label").label(), Some("閉じる"));
    assert_eq!(again.with(cx, |window, _| window.rem_size()), px(24.));
    cx.update(|cx| assert_eq!(cx.palette(), Palette::builtin(ColorScheme::Dark)));
}

#[gpui_kit::test]
fn the_title_bar_is_drawn_only_without_a_system_one(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Screen { modal: false }, screen);
    assert!(!ui.exists(cx, "title-bar"));
    assert_eq!(ui.find(cx, "status-bar").role(), Some(Role::Footer));
    assert_eq!(ui.find(cx, "status-bar").bounds().bottom(), px(600.));

    cx.update(|cx| set_title_bar_mode(TitleBarMode::Always, cx));
    ui.frame(cx);
    let bar = ui.find(cx, "title-bar");
    assert_eq!((bar.role(), bar.label()), (Some(Role::TitleBar), Some("Pipette")));
    assert_eq!(bar.bounds().size.height, px(34.));
    assert_eq!(ui.find(cx, "window-content").bounds().top(), bar.bounds().bottom());
    assert_eq!(ui.find(cx, "title-bar-close").label(), Some("Close"));
    assert_eq!(ui.find(cx, "title-bar-minimize").label(), Some("Minimize"));
    assert_eq!(ui.find(cx, "title-bar-maximize").label(), Some("Maximize"));

    // An open modal leaves the title bar uncovered.
    ui.host.update(cx, |host, cx| {
        host.state.modal = true;
        cx.notify();
    });
    ui.frame(cx);
    let backdrop = ui.find_part(cx, "dialog", "backdrop").expect("open").bounds();
    assert_eq!(backdrop.top(), bar.bounds().bottom());

    ui.with(cx, |window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.click("title-bar-close", cx);
    });
    assert!(cx.windows().is_empty());
}

#[derive(Default)]
struct Fields {
    input: Option<Entity<InputState>>,
    text: Option<Entity<TextareaState>>,
}

fn fields(state: &mut Fields, window: &mut Window, cx: &mut Context<Host<Fields>>) -> gpui_kit::AnyElement {
    let input = state.input.get_or_insert_with(|| new_input_state(window, cx)).clone();
    let text = state.text.get_or_insert_with(|| new_textarea_state(window, cx, 2)).clone();
    div()
        .child(TextInput::new("name", &input, "Name").placeholder(cx.t("common.close")))
        .child(TextArea::new("text", &text, "Text").placeholder(cx.t("common.close")))
        .into_any_element()
}

#[gpui_kit::test]
fn placeholders_follow_the_language(cx: &mut TestAppContext) {
    init(cx);
    let ui = open(cx, Fields::default(), fields);
    // The single-line field reports its placeholder; the textarea is read
    // from its state.
    let shown = |cx: &mut TestAppContext| {
        let text = ui.read(cx, |s| s.text.clone()).expect("made while drawing");
        let area = cx.update(|cx| text.read(cx).presentation().placeholder().to_string());
        (ui.find(cx, "name").placeholder().map(str::to_owned), area)
    };
    assert_eq!(shown(cx), (Some("Close".to_owned()), "Close".to_owned()));
    cx.update(|cx| i18n::set_catalog(japanese(), cx));
    ui.frame(cx);
    assert_eq!(shown(cx), (Some("閉じる".to_owned()), "閉じる".to_owned()));
}
