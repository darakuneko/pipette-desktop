// SPDX-License-Identifier: GPL-2.0-or-later
//! Above the view: the tabs, the chip that sums up the filters and the
//! filters of the shown tab. Drawing it reads only what
//! [`HeaderView::show`] was last given.

use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    App, Context, EventEmitter, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    prelude::*,
};
use pipette_analyze::export::{GRANULARITY_OPTIONS, WPM_MIN_SAMPLE_OPTIONS};
use pipette_analyze::filters::{AnalysisTab, Granularity, WpmFilters, WpmViewMode};
use pipette_analyze::labels::FilterConditionLabels;

use crate::assets::IconName;
use crate::components::{
    Checkbox, Icon, RemStyled as _, Select, SelectOption, SelectOptions, Tooltip, focus_ring, keyed_focus,
};
use crate::i18n::Translate as _;
use crate::metrics::{
    ICON_SM, ICON_XS, LINE_SM, LINE_XS, RADIUS_LG, RADIUS_MD, TEXT_SM, TEXT_XS, rem, space,
};
use crate::theme::ActivePalette as _;

/// The tabs in the order of the web app, grouped as overview, speed,
/// habits, load and layout.
const TABS: [AnalysisTab; 10] = [
    AnalysisTab::Summary,
    AnalysisTab::Wpm,
    AnalysisTab::Interval,
    AnalysisTab::Activity,
    AnalysisTab::ByApp,
    AnalysisTab::KeyHeatmap,
    AnalysisTab::Ergonomics,
    AnalysisTab::Bigrams,
    AnalysisTab::Layer,
    AnalysisTab::LayoutComparison,
];

/// What the header shows.
#[derive(Clone, Default, PartialEq)]
pub struct HeaderState {
    /// Whether a keyboard is shown: without one there are only the chip.
    pub selected: bool,
    pub tab: AnalysisTab,
    pub chip: Option<FilterConditionLabels>,
    /// While the filters are not read yet or the data syncs.
    pub busy: bool,
    pub wpm: Option<WpmFilters>,
    pub show_benchmark: bool,
}

pub enum HeaderEvent {
    Tab(AnalysisTab),
    OpenFilters,
    WpmViewMode(WpmViewMode),
    MinSample(f64),
    ShowBenchmark(bool),
    Granularity(Granularity),
}

pub struct HeaderView {
    state: HeaderState,
}

impl EventEmitter<HeaderEvent> for HeaderView {}

impl HeaderView {
    pub fn new() -> Self {
        Self { state: HeaderState::default() }
    }

    pub fn show(&mut self, state: HeaderState, cx: &mut Context<Self>) {
        if self.state != state {
            self.state = state;
            cx.notify();
        }
    }

    fn tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let tabs: Vec<_> = TABS
            .iter()
            .map(|&tab| {
                let id = gpui_kit::ElementId::Name(format!("analyze-tab-{}", tab.as_str()).into());
                let focus = keyed_focus(&id, window, cx);
                let active = tab == self.state.tab;
                let name = cx.t(&format!("analyze.analysisTab.{}", tab.as_str()));
                let content = palette.content_secondary;
                BaseButton::new(id)
                    .track_focus(&focus)
                    .role(Role::Tab)
                    .accessibility_label(name.clone())
                    .aria_selected(active)
                    .relative()
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .rounded(RADIUS_MD)
                    .px(space(3.))
                    .py(space(1.5))
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .font_weight(FontWeight::MEDIUM)
                    .map(|this| match active {
                        true => this.bg(palette.surface).text_color(palette.content),
                        false => this
                            .text_color(palette.content_muted)
                            .hover(move |style| style.text_color(content)),
                    })
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(HeaderEvent::Tab(tab))))
                    .child(name)
                    .children(focus_ring(&focus, 6., window, cx))
            })
            .collect();
        div()
            .id("analyze-tabs")
            .test_support()
            .role(Role::TabList)
            .aria_label(cx.t("analyze.tablistLabel"))
            .flex()
            .flex_shrink_0()
            .gap(space(1.))
            .rounded(RADIUS_LG)
            .bg(palette.surface_dim)
            .p(space(1.))
            .children(tabs)
    }

    fn chip(&self, labels: &FilterConditionLabels, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let segments =
            [&labels.keyboard_label, &labels.device_label, &labels.source_label, &labels.period_label];
        let all = segments.map(String::as_str).join(" · ");
        let read_out = format!("{}: {all}", cx.t("analyze.filters.chipAriaLabel"));
        let mut chip = div()
            .id("analyze-filter-chip")
            .test_support()
            .role(Role::Button)
            .aria_label(read_out)
            .tab_index(0)
            .flex()
            .min_w_0()
            .items_center()
            .gap(space(1.5))
            .rounded(RADIUS_MD)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface)
            .px(space(2.5))
            .py(space(1.5))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content)
            .cursor_pointer()
            .hover(|style| style.bg(palette.surface_dim))
            .focus_visible(|style| style.border_color(palette.accent))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(HeaderEvent::OpenFilters)))
            .child(Icon::new(IconName::Funnel).size(ICON_SM).color(palette.content_muted));
        for (index, segment) in segments.into_iter().enumerate() {
            if index > 0 {
                chip = chip.child(div().text_color(palette.content_muted).child("·"));
            }
            chip = chip.child(
                div().min_w_0().max_w(rem(288.)).truncate().child(SharedString::from(segment.clone())),
            );
        }
        let chip = chip.child(Icon::new(IconName::ChevronDown).size(ICON_XS).color(palette.content_muted));
        div().flex().min_w_0().child(Tooltip::new(
            "analyze-filter-chip-tooltip",
            all,
            chip.into_any_element(),
        ))
    }

    fn labelled(label: SharedString, control: impl IntoElement, cx: &App) -> gpui_kit::Div {
        div()
            .flex()
            .items_center()
            .gap(space(3.))
            .text_size(TEXT_XS)
            .text_color(cx.palette().content_muted)
            .child(label)
            .child(control)
    }

    /// A select over `options` of values named by their keys.
    fn select<T: Copy + PartialEq + 'static>(
        &self,
        (id, label): (&'static str, &str),
        options: &[(T, &'static str)],
        prefix: &str,
        value: T,
        event: fn(T) -> HeaderEvent,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let label = cx.t(label);
        let named: Vec<SelectOption> = options
            .iter()
            .map(|(_, key)| SelectOption::new(*key, cx.t(&format!("{prefix}.{key}"))))
            .collect();
        let current = options.iter().find(|(v, _)| *v == value).map_or("", |(_, key)| key);
        let values = options.to_vec();
        let view = cx.entity();
        let select = Select::new(id, label.clone(), SelectOptions::new(named), current).on_change(
            move |picked: &SharedString, _, cx| {
                if let Some((value, _)) = values.iter().find(|(_, key)| *key == picked.as_ref()) {
                    let value = *value;
                    view.update(cx, |_, cx| cx.emit(event(value)));
                }
            },
        );
        Self::labelled(label, select, cx)
    }

    fn wpm_filters(&self, wpm: &WpmFilters, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let modes: Vec<(WpmViewMode, &'static str)> =
            WpmViewMode::ALL.iter().map(|&mode| (mode, mode.as_str())).collect();
        let time_series = wpm.view_mode == WpmViewMode::TimeSeries;
        let mode = self.select(
            ("analyze-filter-wpm-view-mode", "analyze.filters.wpmViewMode"),
            &modes,
            "analyze.filters.wpmViewModeOption",
            wpm.view_mode,
            HeaderEvent::WpmViewMode,
            cx,
        );
        let sample = self.select(
            ("analyze-filter-wpm-min-sample", "analyze.filters.wpmMinSample"),
            &WPM_MIN_SAMPLE_OPTIONS,
            "analyze.filters.wpmMinSampleOption",
            wpm.min_active_ms,
            HeaderEvent::MinSample,
            cx,
        );
        let benchmark = time_series.then(|| {
            let label = cx.t("analyze.benchmark.referenceLineLabel");
            let view = cx.entity();
            let toggle = Checkbox::new(
                "analyze-filter-benchmark-toggle",
                cx.t("analyze.benchmark.toggleAria"),
                self.state.show_benchmark,
            )
            .hide_label()
            .on_change(move |on, _, cx| view.update(cx, |_, cx| cx.emit(HeaderEvent::ShowBenchmark(on))));
            Self::labelled(label, toggle, cx)
        });
        let granularity = time_series.then(|| {
            self.select(
                ("analyze-filter-granularity", "analyze.filters.granularity"),
                &GRANULARITY_OPTIONS,
                "analyze.filters.granularityOption",
                wpm.granularity,
                HeaderEvent::Granularity,
                cx,
            )
        });
        div()
            .flex()
            .items_center()
            .gap(space(3.))
            .child(mode)
            .child(sample)
            .children(benchmark)
            .children(granularity)
    }
}

impl Render for HeaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let tabs = self.state.selected.then(|| self.tabs(window, cx));
        let chip = self.state.chip.clone().map(|labels| self.chip(&labels, cx));
        let row = self.state.wpm.clone().map(|wpm| self.wpm_filters(&wpm, cx));
        div().flex().flex_col().flex_shrink_0().gap(space(3.)).children(tabs).child(
            div()
                .id("analyze-filters")
                .test_support()
                .flex()
                .flex_col()
                .gap(space(2.))
                .pb(space(3.))
                .border_bottom_rem(1.)
                .border_color(palette.edge)
                .when(self.state.busy, |this| this.opacity(0.6))
                .children(chip)
                .children(row),
        )
    }
}
