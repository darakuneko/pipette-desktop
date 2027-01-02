// SPDX-License-Identifier: GPL-2.0-or-later
//! Above the view: the tabs, the chip that sums up the filters and the
//! filters of the shown tab. Drawing it reads only what
//! [`HeaderView::show`] was last given.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::{A11yDisabledExt as _, Button as BaseButton, ElementExt as _};
use gpui_kit::{
    App, Bounds, Context, EventEmitter, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    Window, div, prelude::*,
};
use pipette_analyze::export::{GRANULARITY_OPTIONS, WPM_MIN_SAMPLE_OPTIONS};
use pipette_analyze::filters::{
    ActivityMetric, ActivityView, AnalysisTab, AnalyzeFilters, CalendarNormalization, DistributionSection,
    ErgonomicsViewMode, IntervalUnit, IntervalViewMode, LearningPeriod, WpmViewMode,
};
use pipette_analyze::labels::FilterConditionLabels;
use pipette_analyze::layout_comparison::layout_options;

use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, Checkbox, Icon, IconButton, RemStyled as _, Select, SelectOption, SelectOptions,
    Tooltip, focus_ring, keyed_focus,
};
use crate::i18n::Translate as _;
use crate::metrics::{
    ICON_SM, ICON_XS, LINE_SM, LINE_XS, RADIUS_LG, RADIUS_MD, TEXT_SM, TEXT_XS, rem, space,
};
use crate::theme::ActivePalette as _;

/// The tabs in the order shown, grouped as overview, speed, habits, load and
/// layout.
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

/// Which part a [`HeaderView`] draws. They are views of their own, so that
/// the panel of the saved conditions can open between them, over the filters
/// and not over the tabs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HeaderPart {
    Tabs,
    Filters,
}

/// What the header shows.
#[derive(Clone, Default, PartialEq)]
pub struct HeaderState {
    /// Whether a keyboard is shown: without one there are only the chip.
    pub selected: bool,
    pub tab: AnalysisTab,
    pub chip: Option<FilterConditionLabels>,
    /// While the filters are not read yet or the data syncs.
    pub busy: bool,
    /// The saved choices the tab's selects show.
    pub filters: Option<AnalyzeFilters>,
    pub show_benchmark: bool,
    /// The shown section of the interval distribution, and the offered ones.
    pub section: DistributionSection,
    pub sections: Vec<DistributionSection>,
    /// The id and name of every stored key label layout.
    pub layouts: Vec<(String, String)>,
    /// Whether the finger assignment can be opened from the tab.
    pub fingers: bool,
    /// Whether the saved conditions are shown.
    pub store_open: bool,
    /// The run whose timeline the typing test can open.
    pub run: Option<String>,
}

pub enum HeaderEvent {
    /// Opens or closes the saved conditions.
    ToggleStore,
    /// Asks the typing test for the run's keystroke timeline.
    OpenRunTimeline(String),
    /// Opens the finger assignment dialog.
    Fingers,
    Tab(AnalysisTab),
    OpenFilters,
    ShowBenchmark(bool),
    /// A change of the filters.
    Edit(Rc<dyn Fn(&mut AnalyzeFilters)>),
}

/// The values of a select, each with the last part of its text's key.
type Choices<T> = Vec<(T, &'static str)>;

/// Every value of a filter choice, named as it is stored.
fn named<T: Copy>(all: &[T], name: fn(T) -> &'static str) -> Choices<T> {
    all.iter().map(|&value| (value, name(value))).collect()
}

pub struct HeaderView {
    part: HeaderPart,
    state: HeaderState,
    /// Where the button of the saved conditions is drawn.
    toggle: Rc<Cell<Bounds<Pixels>>>,
}

impl EventEmitter<HeaderEvent> for HeaderView {}

impl HeaderView {
    pub fn new(part: HeaderPart, toggle: Rc<Cell<Bounds<Pixels>>>) -> Self {
        Self { part, state: HeaderState::default(), toggle }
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
        let tabs = div()
            .id("analyze-tabs")
            .test_support()
            .role(Role::TabList)
            .aria_label(cx.t("analyze.tablistLabel"))
            .flex()
            // Scrolls where the tabs do not fit, as in the split view.
            .min_w_0()
            .overflow_x_scroll()
            .gap(space(1.))
            .children(tabs);
        let open = self.state.store_open;
        let bounds = Rc::clone(&self.toggle);
        let store = IconButton::new(
            "analyze-filter-store-toggle",
            IconName::SlidersHorizontal,
            cx.t("analyzeFilterStore.title"),
        )
        .expanded(open)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(HeaderEvent::ToggleStore)));
        let store = div()
            .flex_shrink_0()
            .rounded(RADIUS_MD)
            .when(open, |this| this.bg(palette.surface))
            .on_prepaint(move |drawn, _, _| bounds.set(drawn))
            .child(store);
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(2.))
            .rounded(RADIUS_LG)
            .bg(palette.surface_dim)
            .p(space(1.))
            .child(tabs)
            .child(store)
    }

    /// The one line that names what is filtered, and opens the filters. While
    /// the page reads (`busy`) it takes no click: there is nothing to edit
    /// until the keyboard's filters are read.
    fn chip(&self, labels: &FilterConditionLabels, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let busy = self.state.busy;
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
            .when(!busy, |chip| {
                chip.cursor_pointer()
                    .hover(|style| style.bg(palette.surface_dim))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(HeaderEvent::OpenFilters)))
            })
            .focus_visible(|style| style.border_color(palette.accent))
            .child(Icon::new(IconName::Funnel).size(ICON_SM).color(palette.content_muted));
        for (index, segment) in segments.into_iter().enumerate() {
            if index > 0 {
                chip = chip.child(div().text_color(palette.content_muted).child("·"));
            }
            chip = chip.child(
                div().min_w_0().max_w(rem(288.)).truncate().child(SharedString::from(segment.clone())),
            );
        }
        let chip = chip
            .child(Icon::new(IconName::ChevronDown).size(ICON_XS).color(palette.content_muted))
            .a11y_disabled(busy);
        // The trigger is a box that gets narrower with the pane.
        let trigger = div().id("analyze-filter-chip-trigger").flex().min_w_0().child(chip);
        div().flex().min_w_0().child(Tooltip::new("analyze-filter-chip-tooltip", all, trigger))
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

    /// A select over `options`, whose texts are `{prefix}.{key}`, or the key
    /// itself without a prefix.
    fn select<T: Clone + PartialEq + 'static>(
        &self,
        (id, label): (&'static str, &str),
        options: Choices<T>,
        prefix: &str,
        value: T,
        set: fn(&mut AnalyzeFilters, T),
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let label = cx.t(label);
        let named: Vec<SelectOption> = options
            .iter()
            .map(|(_, key)| {
                let text = if prefix.is_empty() { cx.t(key) } else { cx.t(&format!("{prefix}.{key}")) };
                SelectOption::new(*key, text)
            })
            .collect();
        let current = options.iter().find(|(v, _)| *v == value).map_or("", |(_, key)| key);
        let view = cx.entity();
        let select = Select::new(id, label.clone(), SelectOptions::new(named), current).on_change(
            move |picked: &SharedString, _, cx| {
                if let Some((value, _)) = options.iter().find(|(_, key)| *key == picked.as_ref()) {
                    let value = value.clone();
                    let edit: Rc<dyn Fn(&mut AnalyzeFilters)> =
                        Rc::new(move |filters| set(filters, value.clone()));
                    view.update(cx, |_, cx| cx.emit(HeaderEvent::Edit(edit)));
                }
            },
        );
        Self::labelled(label, select, cx)
    }

    fn benchmark(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let label = cx.t("analyze.benchmark.referenceLineLabel");
        let view = cx.entity();
        let toggle = Checkbox::new(
            "analyze-filter-benchmark-toggle",
            cx.t("analyze.benchmark.toggleAria"),
            self.state.show_benchmark,
        )
        .hide_label()
        .native()
        .on_change(move |on, _, cx| view.update(cx, |_, cx| cx.emit(HeaderEvent::ShowBenchmark(on))));
        Self::labelled(label, toggle, cx)
    }

    fn min_sample(
        &self,
        id: &'static str,
        filters: &AnalyzeFilters,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        self.select(
            (id, "analyze.filters.wpmMinSample"),
            WPM_MIN_SAMPLE_OPTIONS.to_vec(),
            "analyze.filters.wpmMinSampleOption",
            filters.wpm.min_active_ms,
            |f, ms| f.wpm.min_active_ms = ms,
            cx,
        )
    }

    fn granularity(&self, filters: &AnalyzeFilters, cx: &mut Context<Self>) -> gpui_kit::Div {
        self.select(
            ("analyze-filter-granularity", "analyze.filters.granularity"),
            GRANULARITY_OPTIONS.to_vec(),
            "analyze.filters.granularityOption",
            filters.wpm.granularity,
            |f, width| f.wpm.granularity = width,
            cx,
        )
    }

    fn wpm_filters(&self, filters: &AnalyzeFilters, cx: &mut Context<Self>) -> Vec<gpui_kit::Div> {
        let time_series = filters.wpm.view_mode == WpmViewMode::TimeSeries;
        let mut row = vec![
            self.select(
                ("analyze-filter-wpm-view-mode", "analyze.filters.wpmViewMode"),
                named(WpmViewMode::ALL, WpmViewMode::as_str),
                "analyze.filters.wpmViewModeOption",
                filters.wpm.view_mode,
                |f, mode| f.wpm.view_mode = mode,
                cx,
            ),
            self.min_sample("analyze-filter-wpm-min-sample", filters, cx),
        ];
        if time_series {
            row.push(self.benchmark(cx));
            row.push(self.granularity(filters, cx));
        }
        row
    }

    fn activity_filters(&self, filters: &AnalyzeFilters, cx: &mut Context<Self>) -> Vec<gpui_kit::Div> {
        let calendar = filters.activity.view == ActivityView::Calendar;
        let mut row = vec![self.select(
            ("analyze-filter-activity-view", "analyze.filters.activityView"),
            named(ActivityView::ALL, ActivityView::as_str),
            "analyze.filters.activityViewOption",
            filters.activity.view,
            |f, view| f.activity.view = view,
            cx,
        )];
        if calendar {
            let months = [(1, "1"), (3, "3"), (6, "6"), (12, "12")].to_vec();
            row.push(self.select(
                ("analyze-filter-calendar-range", "analyze.filters.calendarRange"),
                months,
                "analyze.filters.calendarRangeOption",
                filters.activity.calendar.months_to_show,
                |f, months| f.activity.calendar.months_to_show = months,
                cx,
            ));
        }
        row.push(self.select(
            ("analyze-filter-activity-metric", "analyze.filters.activityMetric"),
            named(ActivityMetric::ALL, ActivityMetric::as_str),
            "analyze.filters.activityMetricOption",
            filters.activity.metric,
            |f, metric| f.activity.metric = metric,
            cx,
        ));
        if !calendar && filters.activity.metric == ActivityMetric::Wpm {
            row.push(self.min_sample("analyze-filter-activity-min-sample", filters, cx));
        }
        if calendar {
            row.push(self.select(
                ("analyze-filter-calendar-normalization", "analyze.filters.calendarNormalization"),
                named(CalendarNormalization::ALL, CalendarNormalization::as_str),
                "analyze.filters.calendarNormalizationOption",
                filters.activity.calendar.normalization,
                |f, normalization| f.activity.calendar.normalization = normalization,
                cx,
            ));
        }
        row
    }

    fn ergonomics_filters(&self, filters: &AnalyzeFilters, cx: &mut Context<Self>) -> Vec<gpui_kit::Div> {
        let mut row = vec![self.select(
            ("analyze-filter-ergonomics-view-mode", "analyze.filters.ergonomicsViewMode"),
            named(ErgonomicsViewMode::ALL, ErgonomicsViewMode::as_str),
            "analyze.filters.ergonomicsViewModeOption",
            filters.ergonomics.view_mode,
            |f, mode| f.ergonomics.view_mode = mode,
            cx,
        )];
        if filters.ergonomics.view_mode == ErgonomicsViewMode::Learning {
            row.push(self.select(
                ("analyze-filter-ergonomics-period", "analyze.filters.ergonomicsPeriod"),
                named(LearningPeriod::ALL, LearningPeriod::as_str),
                "analyze.filters.ergonomicsPeriodOption",
                filters.ergonomics.period,
                |f, period| f.ergonomics.period = period,
                cx,
            ));
        }
        row
    }

    /// A select of key label layouts; `none` offers no layout under that
    /// name.
    fn layout_select(
        &self,
        (id, label): (&'static str, &str),
        layouts: Vec<(String, String)>,
        none: Option<SharedString>,
        value: Option<&str>,
        set: fn(&mut AnalyzeFilters, Option<String>),
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        /// The value of the choice of no layout.
        const NONE: &str = "__none__";
        let label = cx.t(label);
        let options = none
            .map(|name| SelectOption::new(NONE, name))
            .into_iter()
            .chain(layouts.into_iter().map(|(id, name)| SelectOption::new(id, name)))
            .collect();
        let value = value.unwrap_or(NONE).to_owned();
        let view = cx.entity();
        let select = Select::new(id, label.clone(), SelectOptions::new(options), value).on_change(
            move |picked: &SharedString, _, cx| {
                let picked = (picked.as_ref() != NONE).then(|| picked.to_string());
                let edit: Rc<dyn Fn(&mut AnalyzeFilters)> =
                    Rc::new(move |filters| set(filters, picked.clone()));
                view.update(cx, |_, cx| cx.emit(HeaderEvent::Edit(edit)));
            },
        );
        Self::labelled(label, select, cx)
    }

    fn layout_filters(&self, filters: &AnalyzeFilters, cx: &mut Context<Self>) -> Vec<gpui_kit::Div> {
        let chosen = &filters.layout_comparison;
        let source = chosen.source_layout_id.as_str();
        let layouts = layout_options(&self.state.layouts, Some(source), false);
        let targets = layouts.iter().filter(|(id, _)| id != source).cloned().collect();
        let from = self.layout_select(
            ("analyze-layout-comparison-source-select", "analyze.layoutComparison.sourceLabel"),
            layouts,
            None,
            Some(source),
            |f, id| {
                if let Some(id) = id {
                    f.layout_comparison.source_layout_id = id;
                }
            },
            cx,
        );
        let none = cx.t("analyze.layoutComparison.noTargetOption");
        let to = self.layout_select(
            ("analyze-layout-comparison-target-select", "analyze.layoutComparison.targetLabel"),
            targets,
            Some(none),
            chosen.target_layout_id.as_deref(),
            |f, id| f.layout_comparison.target_layout_id = id,
            cx,
        );
        vec![from, to]
    }

    fn interval_filters(&self, filters: &AnalyzeFilters, cx: &mut Context<Self>) -> Vec<gpui_kit::Div> {
        let time_series = filters.interval.view_mode == IntervalViewMode::TimeSeries;
        let mut row = vec![self.select(
            ("analyze-filter-interval-view-mode", "analyze.filters.intervalViewMode"),
            named(IntervalViewMode::ALL, IntervalViewMode::as_str),
            "analyze.filters.intervalViewModeOption",
            filters.interval.view_mode,
            |f, mode| f.interval.view_mode = mode,
            cx,
        )];
        if !time_series {
            let sections = self
                .state
                .sections
                .iter()
                .map(|&section| {
                    let key = match section {
                        DistributionSection::Interval => "analyze.interval.distribution.sectionTitle",
                        DistributionSection::Duration => "analyze.duration.sectionTitle",
                        DistributionSection::TappingTerm => "analyze.tappingTerm.sectionTitle",
                    };
                    (section, key)
                })
                .collect();
            row.push(self.select(
                (
                    "analyze-filter-interval-distribution-section",
                    "analyze.filters.intervalDistributionSection",
                ),
                sections,
                "",
                self.state.section,
                |f, section| f.interval.distribution_section = section,
                cx,
            ));
        }
        row.push(self.select(
            ("analyze-filter-unit", "analyze.filters.unit"),
            named(IntervalUnit::ALL, IntervalUnit::as_str),
            "analyze.filters.unitOption",
            filters.interval.unit,
            |f, unit| f.interval.unit = unit,
            cx,
        ));
        if time_series {
            row.push(self.benchmark(cx));
            row.push(self.granularity(filters, cx));
        }
        row
    }
}

impl Render for HeaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.part == HeaderPart::Tabs {
            // Without a keyboard there are no tabs.
            let tabs = self.state.selected.then(|| self.tabs(window, cx));
            return div().flex().flex_col().flex_shrink_0().children(tabs);
        }
        let palette = cx.palette();
        let chip = self.state.chip.clone().map(|labels| self.chip(&labels, cx));
        let filters = self.state.filters.clone().filter(|_| self.state.selected);
        let controls = filters.map(|filters| match self.state.tab {
            AnalysisTab::Wpm => self.wpm_filters(&filters, cx),
            AnalysisTab::Activity => self.activity_filters(&filters, cx),
            AnalysisTab::Interval => self.interval_filters(&filters, cx),
            AnalysisTab::Ergonomics => self.ergonomics_filters(&filters, cx),
            AnalysisTab::LayoutComparison => self.layout_filters(&filters, cx),
            _ => Vec::new(),
        });
        let fingers = (self.state.fingers && self.state.selected).then(|| {
            Button::new("analyze-finger-assignment-open", cx.t("analyze.fingerAssignment.button"))
                .variant(ButtonVariant::OutlineXs)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(HeaderEvent::Fingers)))
        });
        let controls = controls.unwrap_or_default();
        let row = (!controls.is_empty() || fingers.is_some()).then(|| {
            let controls = div().flex().items_center().gap(space(3.)).children(controls);
            let fingers = fingers.map(|button| div().ml_auto().flex_shrink_0().child(button));
            div()
                .id("analyze-filter-row")
                .flex()
                .w_full()
                .items_center()
                .overflow_x_scroll()
                .child(controls)
                .children(fingers)
        });
        div().flex().flex_col().flex_shrink_0().child(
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
                .children(chip.map(|chip| {
                    let run = self.state.run.clone().filter(|_| self.state.selected).map(|run_id| {
                        Button::new("analyze-open-run-timeline", cx.t("analyze.filters.openRunTimeline"))
                            .icon(IconName::ChartNoAxesGantt)
                            .variant(ButtonVariant::OutlineXs)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(HeaderEvent::OpenRunTimeline(run_id.clone()));
                            }))
                    });
                    div().flex().min_w_0().items_center().gap(space(2.)).child(chip).children(run)
                }))
                .children(row),
        )
    }
}
