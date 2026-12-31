// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings panel beside the test (TypingTestPaneSettingsPanel.tsx and
//! TypingTestSettingsBar.tsx). It draws from a model the screen keeps up to
//! date, so that typing does not draw it again.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, SharedString, Styled as _, TestSupportExt as _, WeakEntity,
    Window, div, prelude::*,
};
use pipette_i18n::Args;
use pipette_typing_test::config::{
    Mode, QuoteLength, TATOEBA_LINE_OPTIONS, TIME_DURATION_OPTIONS, TatoebaPattern, TypingTestConfig,
    WORD_COUNT_OPTIONS, font_options,
};
use pipette_typing_test::history::BaselineKind;
use pipette_typing_test::romaji::input::{is_romaji_capable, is_romaji_input_enabled};
use pipette_typing_test::weak_spot::profile::{WeakSpotGateInfo, WeakSpotStatus};

use super::config_ops::Pattern;
use super::screen::TypingScreen;
use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, RemStyled as _, Select, SelectKind, SelectOption, SelectOptions, ToggleRow,
    Tooltip, child_id,
};
use crate::i18n::Translate as _;
use crate::metrics::{
    ICON_SM, LINE_SM, LINE_XS, RADIUS_LG, RADIUS_MD, RADIUS_XL, TEXT_SM, TEXT_XS, rem, space,
};
use crate::theme::ActivePalette as _;

/// The widths of the open panel (`w-72`) and of the collapsed rail.
pub(super) const PANEL_WIDTH: f32 = 288.;
pub(super) const RAIL_WIDTH: f32 = 50.;

/// Everything the panel shows.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PanelModel {
    pub config: TypingTestConfig,
    pub language: String,
    pub loading: bool,
    /// The name of the imported text in play.
    pub text_name: Option<String>,
    pub text_romaji_capable: bool,
    /// The layers' names, numbered where unnamed.
    pub layers: Vec<SharedString>,
    pub base_layer: u32,
    pub lines: u32,
    pub font_size: u32,
    pub comparison: BaselineKind,
    pub weak_spot: WeakSpotGateInfo,
    pub save_unnamed: bool,
    pub show_controls: bool,
    pub show_stats: bool,
    pub show_keymap: bool,
    pub open: bool,
}

impl PanelModel {
    pub(super) fn romaji_capable(&self) -> bool {
        is_romaji_capable(&self.config, &self.language, Some(self.text_romaji_capable))
    }
}

/// An `h-8` button of a choice (`optionButtonClass`).
pub(super) fn option_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
) -> Button {
    let variant = if active { ButtonVariant::ToggleActive } else { ButtonVariant::ToggleInactive };
    let button = Button::new(id, label)
        .variant(variant)
        .pressed(active)
        .h(rem(32.))
        .px(rem(10.))
        .rounded(RADIUS_MD)
        .items_center()
        .justify_center();
    if active { button.font_weight(FontWeight::SEMIBOLD) } else { button }
}

type Act = Rc<dyn Fn(&mut TypingScreen, &mut Window, &mut Context<TypingScreen>)>;

pub(super) struct SettingsPanel {
    screen: WeakEntity<TypingScreen>,
    model: PanelModel,
    layers: SelectOptions,
    lines: SelectOptions,
    fonts: SelectOptions,
    /// Wider than any column, so that each select fills its own: its text
    /// gives way, which leaves the arrow at the right edge.
    sizer: SelectOptions,
    scroll: ScrollHandle,
    /// How many times the model changed, for tests.
    pub(super) updates: usize,
}

fn numbered(numbers: impl Iterator<Item = u32>) -> SelectOptions {
    SelectOptions::new(numbers.map(|n| SelectOption::new(n.to_string(), n.to_string())).collect())
}

fn layer_options(layers: &[SharedString]) -> SelectOptions {
    let options = layers.iter().enumerate().map(|(at, name)| SelectOption::new(at.to_string(), name.clone()));
    SelectOptions::new(options.collect())
}

impl SettingsPanel {
    pub(super) fn new(screen: WeakEntity<TypingScreen>, model: PanelModel) -> Self {
        Self {
            screen,
            layers: layer_options(&model.layers),
            lines: numbered(1..=10),
            fonts: numbered(font_options().map(|n| n as u32)),
            sizer: SelectOptions::new(vec![SelectOption::new("", "0".repeat(40))]),
            scroll: ScrollHandle::new(),
            updates: 0,
            model,
        }
    }

    pub(super) fn model(&self) -> &PanelModel {
        &self.model
    }

    pub(super) fn set_model(&mut self, model: PanelModel, cx: &mut Context<Self>) {
        if self.model == model {
            return;
        }
        if self.model.layers != model.layers {
            self.layers = layer_options(&model.layers);
        }
        self.model = model;
        self.updates += 1;
        cx.notify();
    }

    /// A click handler doing `act` on the screen.
    fn on(&self, act: Act) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let screen = self.screen.clone();
        move |_, window, cx| {
            // Gone only while the screen closes.
            let _ = screen.update(cx, |screen, cx| {
                act(screen, window, cx);
                screen.keep_keys(window, cx);
            });
        }
    }

    fn choice(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        active: bool,
        config: TypingTestConfig,
    ) -> Button {
        let act: Act = Rc::new(move |screen, _, cx| screen.apply_config(config.clone(), cx));
        option_button(id, label, active).flex_1().on_click(self.on(act))
    }

    fn label(text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
        div()
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(cx.palette().content_muted)
            .child(text.into())
    }

    fn group(label: SharedString, cx: &App) -> gpui_kit::Div {
        div().flex().flex_col().w_full().gap(space(1.)).child(Self::label(label, cx))
    }

    fn section(title: SharedString, cx: &App) -> gpui_kit::Div {
        let palette = cx.palette();
        div().flex().flex_col().w_full().gap(space(2.)).child(
            div()
                .w_full()
                .pb(space(1.))
                .border_bottom_rem(1.)
                .border_color(palette.edge)
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.content_muted)
                .child(SharedString::from(title.to_uppercase())),
        )
    }

    /// The data source and its chooser.
    fn source(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let model = &self.model;
        let (kind, name) = match &model.config.mode {
            Mode::FileImport { .. } => (
                "editor.typingTest.language.tabFileImport",
                model
                    .text_name
                    .clone()
                    .unwrap_or_else(|| cx.t("editor.typingTest.language.fileImportText").to_string()),
            ),
            Mode::Tatoeba { language, .. } => {
                ("editor.typingTest.language.tabTatoeba", language.replace('_', " "))
            }
            _ => ("editor.typingTest.language.tabMonkeytype", model.language.replace('_', " ")),
        };
        let name: SharedString =
            if model.loading { cx.t("editor.typingTest.language.loadingLanguage") } else { name.into() };
        let heading = format!("{}({})", cx.t("editor.typingTest.modeLabel"), cx.t(kind));
        let act: Act = Rc::new(|screen, window, cx| screen.open_language(window, cx));
        let button = Button::new("typing-language", name.clone())
            .variant(ButtonVariant::ToggleInactive)
            .disabled(model.loading)
            .w_full()
            .h(rem(32.))
            .px(rem(10.))
            .rounded(RADIUS_MD)
            .items_center()
            .whitespace_nowrap()
            .overflow_hidden()
            .on_click(self.on(act));
        Self::group(heading.into(), cx).child(Tooltip::new("typing-language-tip", name, button).w_full())
    }

    /// Base layer, lines and font side by side.
    fn display(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let model = &self.model;
        let screen = &self.screen;
        let sizer = &self.sizer;
        let select = |id: &'static str,
                      label: SharedString,
                      options: &SelectOptions,
                      value: u32,
                      act: fn(&mut TypingScreen, u32, &mut Context<TypingScreen>)| {
            let screen = screen.clone();
            let select = Select::new(id, label.clone(), options.clone(), value.to_string())
                .kind(SelectKind::Form)
                .sized_by(sizer.clone())
                .on_change(move |chosen, window, cx| {
                    let Ok(number) = chosen.parse() else { return };
                    let _ = screen.update(cx, |screen, cx| {
                        act(screen, number, cx);
                        screen.keep_keys(window, cx);
                    });
                });
            div().flex_1().min_w_0().child(Self::group(label, cx).child(select))
        };
        div()
            .flex()
            .w_full()
            .gap(space(2.))
            .children((model.layers.len() > 1).then(|| {
                select(
                    "typing-base-layer",
                    cx.t("editor.typingTest.baseLayer"),
                    &self.layers,
                    model.base_layer,
                    TypingScreen::set_base_layer,
                )
            }))
            .child(select(
                "typing-lines",
                cx.t("editor.typingTest.lines"),
                &self.lines,
                model.lines,
                TypingScreen::set_lines,
            ))
            .child(select(
                "typing-font",
                cx.t("editor.typingTest.fontSize"),
                &self.fonts,
                model.font_size,
                TypingScreen::set_font_size,
            ))
    }

    fn row(buttons: impl IntoIterator<Item = Button>) -> gpui_kit::Div {
        div().flex().w_full().items_center().gap(space(1.)).children(buttons)
    }

    /// The patterns in their tray.
    fn tray(buttons: impl IntoIterator<Item = Button>, cx: &App) -> impl IntoElement {
        let palette = cx.palette();
        Self::row(buttons)
            .h(rem(32.))
            .px(space(1.))
            .rounded(RADIUS_LG)
            .bg(crate::theme::color::with_alpha(palette.surface_alt, 0.5))
    }

    /// Pattern, units, options and Japanese input.
    fn bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let model = &self.model;
        let config = &model.config;
        let mut bar = div().flex().flex_col().w_full().gap(space(3.));
        let number = |mode: Mode| TypingTestConfig { mode, ..config.clone() };
        match &config.mode {
            Mode::Words { .. } | Mode::Time { .. } | Mode::Quote { .. } => {
                let current = Pattern::of(config);
                let patterns = Pattern::ALL.map(|pattern| {
                    let act: Act = Rc::new(move |screen, _, cx| screen.switch_pattern(pattern, cx));
                    let label = cx.t(&format!("editor.typingTest.mode.{}", pattern.name()));
                    let id = ("typing-pattern", pattern as usize);
                    option_button(id, label, current == Some(pattern)).flex_1().on_click(self.on(act))
                });
                bar = bar.child(
                    Self::group(cx.t("editor.typingTest.pattern"), cx).child(Self::tray(patterns, cx)),
                );
            }
            Mode::Tatoeba { language, pattern, line_count, duration } => {
                let with = |pattern: TatoebaPattern| Mode::Tatoeba {
                    language: language.clone(),
                    pattern,
                    line_count: *line_count,
                    duration: *duration,
                };
                let patterns = [
                    ("typing-pattern-lines", TatoebaPattern::Lines, "editor.typingTest.mode.lines"),
                    ("typing-pattern-time", TatoebaPattern::Time, "editor.typingTest.mode.time"),
                ]
                .map(|(id, choice, key)| {
                    self.choice(id, cx.t(key), *pattern == choice, number(with(choice)))
                });
                bar = bar.child(
                    Self::group(cx.t("editor.typingTest.pattern"), cx).child(Self::tray(patterns, cx)),
                );
            }
            Mode::FileImport { .. } => {}
        }
        let units = |id: &'static str, options: &[u32], current: f64, make: &dyn Fn(f64) -> Mode| {
            Self::row(options.iter().map(|&n| {
                self.choice(
                    (id, n as usize),
                    n.to_string(),
                    current == f64::from(n),
                    number(make(f64::from(n))),
                )
            }))
        };
        let units = match &config.mode {
            Mode::Words { word_count } => Some((
                "editor.typingTest.unitsWords",
                units("typing-words-count", &WORD_COUNT_OPTIONS, *word_count, &|n| Mode::Words {
                    word_count: n,
                }),
            )),
            Mode::Time { duration } => Some((
                "editor.typingTest.unitsSec",
                units("typing-duration", &TIME_DURATION_OPTIONS, *duration, &|n| Mode::Time { duration: n }),
            )),
            Mode::Quote { quote_length } => {
                let lengths = QuoteLength::ALL.iter().enumerate().map(|(at, &length)| {
                    let label = cx.t(&format!("editor.typingTest.quoteLength.{}", length.as_str()));
                    let next = number(Mode::Quote { quote_length: length });
                    self.choice(("typing-quote", at), label, *quote_length == length, next)
                });
                Some(("editor.typingTest.units", Self::row(lengths)))
            }
            Mode::Tatoeba { language, pattern, line_count, duration } => Some(match pattern {
                TatoebaPattern::Lines => (
                    "editor.typingTest.unitsLines",
                    units("typing-tatoeba-lines", &TATOEBA_LINE_OPTIONS, *line_count, &|n| Mode::Tatoeba {
                        language: language.clone(),
                        pattern: *pattern,
                        line_count: n,
                        duration: *duration,
                    }),
                ),
                TatoebaPattern::Time => (
                    "editor.typingTest.unitsSec",
                    units("typing-tatoeba-seconds", &TIME_DURATION_OPTIONS, *duration, &|n| Mode::Tatoeba {
                        language: language.clone(),
                        pattern: *pattern,
                        line_count: *line_count,
                        duration: n,
                    }),
                ),
            }),
            Mode::FileImport { .. } => None,
        };
        if let Some((label, row)) = units {
            bar = bar.child(Self::group(cx.t(label), cx).child(row));
        }
        let extras = config.has_weak_spot_fields();
        let japanese = model.romaji_capable() && !matches!(config.mode, Mode::Quote { .. });
        if extras || japanese {
            let mut options = Self::group(cx.t("editor.typingTest.optionLabel"), cx);
            if extras {
                let punctuation = TypingTestConfig { punctuation: !config.punctuation, ..config.clone() };
                let numbers = TypingTestConfig { numbers: !config.numbers, ..config.clone() };
                options = options.child(Self::row([
                    self.choice(
                        "typing-punctuation",
                        cx.t("editor.typingTest.punctuation"),
                        config.punctuation,
                        punctuation,
                    ),
                    self.choice("typing-numbers", cx.t("editor.typingTest.numbers"), config.numbers, numbers),
                ]));
            }
            if japanese {
                let act: Act = Rc::new(|screen, _, cx| screen.open_romaji(cx));
                let label = cx.t("editor.typingTest.japaneseInputToggle");
                options = options.child(
                    option_button("typing-japanese", label, is_romaji_input_enabled(config))
                        .w_full()
                        .on_click(self.on(act)),
                );
            }
            bar = bar.child(options);
        }
        bar
    }

    fn data(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let model = &self.model;
        let palette = cx.palette();
        let compare = format!(
            "{} - {}",
            cx.t("editor.typingTest.compare.button"),
            cx.t(&format!("editor.typingTest.compare.{}", model.comparison.as_str()))
        );
        let act: Act = Rc::new(|screen, window, cx| screen.open_comparison(window, cx));
        let compare = option_button("typing-comparison", compare, model.comparison != BaselineKind::Off)
            .w_full()
            .on_click(self.on(act));
        let act: Act = Rc::new(|screen, _, cx| screen.open_weak_spot(cx));
        let weak = option_button(
            "typing-weak-spot",
            cx.t("editor.typingTest.weakSpotTraining"),
            model.config.is_weak_spot_training_active(),
        )
        .w_full()
        .on_click(self.on(act));
        let status = weak_spot_status(&model.weak_spot, cx).map(|text| {
            div()
                .id("typing-weak-spot-status")
                .test_support()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
                .child(text)
        });
        let screen = self.screen.clone();
        let save = ToggleRow::new(
            "typing-save-unnamed",
            cx.t("editor.typingTest.saveUnnamedToggle"),
            model.save_unnamed,
        )
        .hint(cx.t(if model.save_unnamed {
            "editor.typingTest.disableSaveUnnamed"
        } else {
            "editor.typingTest.enableSaveUnnamed"
        }))
        .on_change(move |on, window, cx| {
            let _ = screen.update(cx, |screen, cx| {
                screen.set_save_unnamed(on, cx);
                screen.keep_keys(window, cx);
            });
        });
        let act: Act = Rc::new(|screen, _, cx| screen.open_history(cx));
        let history = option_button("typing-history-open", cx.t("editor.typingTest.history.title"), false)
            .w_full()
            .on_click(self.on(act));
        Self::section(cx.t("editor.typingTest.section.data"), cx)
            .child(history)
            .child(compare)
            .child(weak)
            .children(status)
            .child(save)
    }

    fn view_switches(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let model = &self.model;
        let row = |id: &'static str,
                   label: &str,
                   on: bool,
                   hide: &str,
                   show: &str,
                   act: fn(&mut TypingScreen, bool, &mut Context<TypingScreen>)| {
            let screen = self.screen.clone();
            ToggleRow::new(id, cx.t(label), on).hint(cx.t(if on { hide } else { show })).on_change(
                move |on, window, cx| {
                    let _ = screen.update(cx, |screen, cx| {
                        act(screen, on, cx);
                        screen.keep_keys(window, cx);
                    });
                },
            )
        };
        let controls = row(
            "typing-show-controls",
            "editor.typingTest.controlsToggle",
            model.show_controls,
            "editor.typingTest.hideControls",
            "editor.typingTest.showControls",
            TypingScreen::set_show_controls,
        );
        let stats = row(
            "typing-show-stats",
            "editor.typingTest.statsToggle",
            model.show_stats,
            "editor.typingTest.hideStats",
            "editor.typingTest.showStats",
            TypingScreen::set_show_stats,
        );
        let keymap = row(
            "typing-show-keymap",
            "editor.typingTest.keymapToggle",
            model.show_keymap,
            "editor.typingTest.hideKeymap",
            "editor.typingTest.showKeymap",
            TypingScreen::set_show_keymap,
        );
        Self::section(cx.t("editor.typingTest.section.view"), cx).child(controls).child(stats).child(keymap)
    }

    /// The collapse and expand toggle at the bottom.
    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.open;
        let (icon, label) = if open {
            (IconName::ChevronsLeft, "editor.typingTest.collapseSettings")
        } else {
            (IconName::ChevronsRight, "editor.typingTest.expandSettings")
        };
        let label = cx.t(label);
        let act: Act = Rc::new(move |screen, _, cx| screen.set_panel_open(!open, cx));
        let button = Button::icon_only("typing-panel-toggle", icon, label.clone())
            .variant(ButtonVariant::ToolbarInactive)
            .icon_size(ICON_SM)
            .border_rem(0.)
            .p(space(1.))
            .rounded(RADIUS_MD)
            .on_click(self.on(act));
        div()
            .flex()
            .flex_shrink_0()
            .mt_auto()
            .p(space(2.))
            .border_top_rem(1.)
            .border_color(cx.palette().edge)
            .child(Tooltip::new(child_id(&"typing-panel".into(), "toggle-tip"), label, button))
    }
}

/// The line under the Weak Spot button.
fn weak_spot_status(gate: &WeakSpotGateInfo, cx: &App) -> Option<SharedString> {
    if !gate.applicable {
        return None;
    }
    match gate.status {
        WeakSpotStatus::NoWeakSpots => Some(cx.t("editor.typingTest.weakSpotSettings.statusNoWeakSpots")),
        WeakSpotStatus::Active => {
            let tokens: Vec<String> =
                gate.top_weak_tokens.iter().flatten().map(|t| t.to_string_lossy().into_owned()).collect();
            if tokens.is_empty() {
                return Some(cx.t("editor.typingTest.weakSpotSettings.statusActiveNoTokens"));
            }
            let count = gate.weak_token_count.unwrap_or(tokens.len());
            let mut text = tokens.join(&cx.t("editor.typingTest.weakSpotSettings.tokenJoin"));
            if count > tokens.len() {
                let extra = Args::new().with("extra", count - tokens.len());
                text.push_str(&cx.t_args("editor.typingTest.weakSpotSettings.tokenOverflow", &extra));
            }
            let args = Args::new().with("tokenCount", count).with("tokens", text.as_str());
            Some(cx.t_args("editor.typingTest.weakSpotSettings.statusActive", &args))
        }
        WeakSpotStatus::Unavailable => None,
    }
}

impl Render for SettingsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let mut panel = div()
            .id("typing-settings-panel")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .rounded(RADIUS_XL)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.picker_bg);
        if self.model.open {
            // The Japanese input of an imported text shows only once it is
            // known to be all kana.
            let bar: Option<AnyElement> = (!matches!(self.model.config.mode, Mode::FileImport { .. })
                || self.model.romaji_capable())
            .then(|| self.bar(cx).into_any_element());
            let settings = Self::section(cx.t("editor.typingTest.section.settings"), cx)
                .child(self.source(cx))
                .child(self.display(cx))
                .children(bar);
            panel = panel.child(
                div()
                    .id("typing-settings-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .gap(space(4.))
                    .p(space(3.))
                    .child(settings)
                    .child(self.data(cx))
                    .child(self.view_switches(cx)),
            );
        }
        panel.child(self.rail(cx))
    }
}
