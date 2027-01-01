// SPDX-License-Identifier: GPL-2.0-or-later
//! The Tools tab (SettingsToolsTab.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, IntoElement, SharedString, TestSupportExt as _, Window, div};

use super::super::model::{AUTO_LOCK_MINUTES, HISTORY_SIZES, Write, toggle_tray_resident};
use super::parts::{label, row, text_sm, text_xs};
use super::{SettingsDialog, SettingsEvent, mcp};
use crate::components::{Button, ButtonVariant, NumberInput, Select, SelectOption, ToggleRow};
use crate::i18n::{Args, Translate as _};
use crate::metrics::space;
use crate::theme::ActivePalette as _;

/// The id of the built-in QWERTY layout, whose name is a text of the app.
const QWERTY: &str = "qwerty";
/// The themes that are not packs.
const THEMES: [&str; 3] = ["system", "light", "dark"];

type Cx<'a> = Context<'a, SettingsDialog>;

/// A switch that writes what `writes` says of the settings.
fn switch(
    id: &'static str,
    name: &str,
    on: bool,
    cx: &mut Cx,
    writes: impl Fn(&SettingsDialog, bool) -> Vec<Write> + 'static,
) -> ToggleRow {
    let entity = cx.entity();
    ToggleRow::new(id, cx.t(name), on).on_change(move |next, _, cx| {
        entity.update(cx, |this, cx| {
            let writes = writes(this, next);
            this.set_config(writes, cx);
        });
    })
}

fn flag_switch(id: &'static str, name: &str, key: &'static str, on: bool, cx: &mut Cx) -> ToggleRow {
    switch(id, name, on, cx, move |_, next| vec![(key, next.into())])
}

/// A row with a list: the name (and what it means) and the choices.
fn choice(
    ids: (&'static str, &'static str),
    name: SharedString,
    description: Option<SharedString>,
    options: Vec<SelectOption>,
    value: SharedString,
    cx: &mut Cx,
    write: impl Fn(&str) -> Write + 'static,
) -> AnyElement {
    let palette = cx.palette();
    let entity = cx.entity();
    let select = Select::new(ids.1, name.clone(), options, value).on_change(move |value, _, cx| {
        let write = write(value);
        entity.update(cx, |this, cx| this.set_config(vec![write], cx));
    });
    row(ids.0, cx)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(space(0.5))
                .child(label(name, palette.content))
                .children(description.map(|text| text_xs().text_color(palette.content_muted).child(text))),
        )
        .child(div().flex_shrink_0().child(select))
        .into_any_element()
}

/// A row opening one of the pack windows, with the active pack's name.
fn pack_row(
    ids: (&'static str, &'static str),
    name: SharedString,
    active: Option<(&'static str, SharedString)>,
    button: SharedString,
    event: SettingsEvent,
    enabled: bool,
    cx: &mut Cx,
) -> AnyElement {
    let palette = cx.palette();
    let open = cx.listener(move |_, _, _, cx| cx.emit(event.clone()));
    row(ids.0, cx)
        .child(label(name, palette.content_secondary))
        .child(
            div()
                .flex()
                .items_center()
                .gap(space(2.))
                .children(active.map(|(id, name)| {
                    text_sm().id(id).test_support().text_color(palette.content).child(name)
                }))
                .child(
                    Button::new(ids.1, button)
                        .variant(ButtonVariant::PackToolbar)
                        .disabled(!enabled)
                        .px(space(2.5))
                        .on_click(open),
                ),
        )
        .into_any_element()
}

fn zoom_row(this: &SettingsDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    row("settings-zoom-factor-row", cx)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(space(0.5))
                .child(label(cx.t("settings.zoomLevel"), palette.content_secondary))
                .child(text_xs().text_color(palette.content_muted).child(cx.t("settings.zoomLevelWarning"))),
        )
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(space(1.5))
                .child(NumberInput::new("settings-zoom-factor-input", &this.zoom, cx.t("settings.zoomLevel")))
                .child(text_sm().text_color(palette.content_muted).child("%")),
        )
        .into_any_element()
}

fn general(this: &mut SettingsDialog, cx: &mut Cx) -> Vec<AnyElement> {
    let config = this.props.config.clone();
    let packs = this.props.features.pack_windows;
    let theme_name: SharedString = if THEMES.contains(&this.props.theme.as_str()) {
        cx.t(&format!("theme.{}", this.props.theme))
    } else {
        this.props.theme_pack_name.clone().unwrap_or_else(|| this.props.theme.clone()).into()
    };
    let mut rows = vec![
        pack_row(
            ("settings-language-row", "settings-language-packs-button"),
            cx.t("i18n.manageRow"),
            Some(("settings-language-active-name", this.props.language_name.clone().into())),
            cx.t("i18n.edit"),
            SettingsEvent::OpenLanguagePacks,
            packs,
            cx,
        ),
        pack_row(
            ("settings-key-labels-row", "settings-key-labels-button"),
            cx.t("keyLabels.manageRow"),
            None,
            cx.t("keyLabels.edit"),
            SettingsEvent::OpenKeyLabels,
            packs,
            cx,
        ),
        pack_row(
            ("settings-theme-packs-row", "settings-theme-packs-button"),
            cx.t("themePacks.manageRow"),
            Some(("settings-theme-pack-active-name", theme_name)),
            cx.t("i18n.edit"),
            SettingsEvent::OpenThemePacks,
            packs,
            cx,
        ),
        zoom_row(this, cx),
        flag_switch("settings-auto-launch-row", "settings.autoLaunch", "autoLaunch", config.auto_launch, cx)
            .description(cx.t("settings.autoLaunchDescription"))
            .into_any_element(),
        switch("settings-tray-resident-row", "settings.trayResident", config.tray_resident, cx, |this, _| {
            toggle_tray_resident(&this.props.config)
        })
        .description(cx.t("settings.trayResidentDescription"))
        .into_any_element(),
        flag_switch(
            "settings-restore-last-session-row",
            "settings.restoreLastSession",
            "restoreLastSession",
            config.restore_last_session,
            cx,
        )
        .description(cx.t("settings.restoreLastSessionDescription"))
        .into_any_element(),
        flag_switch(
            "settings-start-in-tray-row",
            "settings.startInTray",
            "startInTray",
            config.start_in_tray,
            cx,
        )
        .description(cx.t("settings.startInTrayDescription"))
        .disabled(!config.tray_resident)
        .into_any_element(),
    ];
    rows.extend(mcp::view(this, cx));
    let mut debug =
        flag_switch("settings-debug-mode-row", "settings.debugMode", "debugMode", config.debug_mode, cx)
            .description(cx.t("settings.debugModeDescription"));
    if config.debug_mode
        && let Some(path) = &this.props.log_dir
    {
        debug =
            debug.detail(cx.t_args("settings.debugModeLogPath", &Args::new().with("path", path.as_str())));
    }
    rows.push(debug.into_any_element());
    rows
}

fn defaults(this: &SettingsDialog, cx: &mut Cx) -> Vec<AnyElement> {
    let config = this.props.config.clone();
    let views = ["ansi", "iso", "jis", "list"]
        .into_iter()
        .zip([
            "settings.basicViewTypeAnsi",
            "settings.basicViewTypeIso",
            "settings.basicViewTypeJis",
            "settings.basicViewTypeList",
        ])
        .map(|(id, key)| SelectOption::new(id, cx.t(key)))
        .collect();
    let layouts = this
        .props
        .layouts
        .iter()
        .map(|(id, name)| {
            let name: SharedString =
                if id == QWERTY { cx.t("keyLabels.qwertyDefaultName") } else { name.clone().into() };
            SelectOption::new(id.clone(), name)
        })
        .collect();
    let sizes = HISTORY_SIZES.iter().map(|n| SelectOption::new(n.to_string(), n.to_string())).collect();
    vec![
        choice(
            ("settings-default-basic-view-type-row", "settings-default-basic-view-type-selector"),
            cx.t("editorSettings.basicViewType"),
            None,
            views,
            config.basic_view_type.clone().into(),
            cx,
            |value| ("defaultBasicViewType", value.into()),
        ),
        choice(
            ("settings-default-layout-row", "settings-default-layout-selector"),
            cx.t("settings.defaultLayout"),
            None,
            layouts,
            config.default_layout.clone().into(),
            cx,
            |value| ("defaultKeyboardLayout", value.into()),
        ),
        flag_switch(
            "settings-default-auto-advance-row",
            "settings.defaultAutoAdvance",
            "defaultAutoAdvance",
            config.auto_advance,
            cx,
        )
        .into_any_element(),
        switch(
            "settings-default-split-key-mode-row",
            "settings.defaultSplitKeyMode",
            config.split_keys,
            cx,
            |_, split| vec![("defaultSplitKeyMode", if split { "split" } else { "flat" }.into())],
        )
        .into_any_element(),
        flag_switch(
            "settings-default-quick-select-row",
            "settings.defaultQuickSelect",
            "defaultQuickSelect",
            config.quick_select,
            cx,
        )
        .into_any_element(),
        flag_switch(
            "settings-default-layer-panel-open-row",
            "settings.defaultLayerPanelOpen",
            "defaultLayerPanelOpen",
            config.layer_panel_open,
            cx,
        )
        .into_any_element(),
        choice(
            ("settings-max-keymap-history-row", "settings-max-keymap-history-selector"),
            cx.t("settings.maxKeymapHistory"),
            None,
            sizes,
            config.max_keymap_history.to_string().into(),
            cx,
            |value| ("maxKeymapHistory", f64::from(value.parse::<u32>().unwrap_or(100)).into()),
        ),
    ]
}

fn security(this: &SettingsDialog, cx: &mut Cx) -> AnyElement {
    let minutes = AUTO_LOCK_MINUTES
        .iter()
        .map(|m| {
            let name = cx.t_args("settings.autoLockMinutes", &Args::new().with("minutes", f64::from(*m)));
            SelectOption::new(m.to_string(), name)
        })
        .collect();
    choice(
        ("settings-auto-lock-time-row", "settings-auto-lock-time-selector"),
        cx.t("settings.autoLockTime"),
        Some(cx.t("settings.autoLockDescription")),
        minutes,
        this.props.config.auto_lock_minutes.to_string().into(),
        cx,
        |value| ("autoLockTime", f64::from(value.parse::<u32>().unwrap_or(10)).into()),
    )
}

pub(super) fn view(this: &mut SettingsDialog, _: &mut Window, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let grid = |rows: Vec<AnyElement>| div().grid().grid_cols(2).gap(space(3.)).children(rows);
    let title = |text: SharedString| {
        text_sm()
            .mb(space(1.))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(palette.content_secondary)
            .child(text)
    };
    let general = general(this, cx);
    let defaults = defaults(this, cx);
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(space(6.))
        .pt(space(4.))
        .child(grid(general))
        .child(div().flex().flex_col().child(title(cx.t("settings.defaults"))).child(grid(defaults)))
        .child(div().flex().flex_col().child(title(cx.t("settings.security"))).child(security(this, cx)))
        .into_any_element()
}
