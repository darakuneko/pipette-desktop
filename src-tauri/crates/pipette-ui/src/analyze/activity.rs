// SPDX-License-Identifier: GPL-2.0-or-later
//! The Activity tab: the grid of weekdays and hours, the lengths of the
//! sessions, or the calendar of days.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, linear_color_stop,
    linear_gradient,
};
use pipette_analyze::SummaryItem;
use pipette_analyze::activity::{
    ACTIVITY_CELL_COUNT, ACTIVITY_DOW_COUNT, ACTIVITY_HOUR_COUNT, activity_legend_high, activity_peak,
    build_activity_grid, cell_appearance, cell_title, keystrokes_items, wpm_cell_items,
};
use pipette_analyze::calendar::{
    CalendarCell, CalendarInput, build_calendar_grid, calendar_cell_tooltip, calendar_items,
    calendar_navigation, calendar_window, month_label_texts,
};
use pipette_analyze::chart::{Axis, Tooltip};
use pipette_analyze::color::{Color, Token};
use pipette_analyze::filters::{ActivityMetric, ActivityView};
use pipette_analyze::sessions::{build_session_histogram, session_bars, session_items};
use pipette_analyze::streak::shift_local_month;
use pipette_stats::wpm::format_wpm;
use pipette_stats::{js, locale};

use super::chart::{Category, ChartData, HeatCell, HeatGridData, HeatHeight, HeatShape, YAxis, heat_grid};
use super::model::{Format, Input};
use super::pane::{PaneEvent, PaneView, message};
use super::stat;
use super::text::t;
use crate::assets::IconName;
use crate::components::IconButton;
use crate::i18n::Translate as _;
use crate::metrics::{RADIUS, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

/// The faintest paint of a day with something.
const MIN_OPACITY: f64 = 0.08;
/// The height of a day's cell, its gap included.
const DAY: f32 = 83.;
/// The width the grid's proportions are worked out for.
const GRID_WIDTH: f32 = 1376.;

const GRID_SHAPE: HeatShape =
    HeatShape { row_names: 30., column_names: 18., gap: 2., square: true, names_left: false };
const CALENDAR_SHAPE: HeatShape =
    HeatShape { row_names: 32., column_names: 16., gap: 3., square: false, names_left: true };

pub enum ActivityModel {
    Grid {
        /// `None` without typing to show.
        grid: Option<Arc<HeatGridData>>,
        /// The name of the grid for assistive technology.
        name: SharedString,
        high: SharedString,
        items: Vec<SummaryItem>,
    },
    Sessions {
        chart: Option<Arc<ChartData>>,
        items: Vec<SummaryItem>,
    },
    Calendar {
        grid: Arc<HeatGridData>,
        high: SharedString,
        items: Vec<SummaryItem>,
        /// Whether there is data before and after the shown months.
        previous: bool,
        next: bool,
    },
}

pub fn build(input: &Input, format: &Format) -> ActivityModel {
    if input.activity.view == ActivityView::Calendar {
        calendar(input, format)
    } else if input.activity.metric == ActivityMetric::Sessions {
        sessions(input, format)
    } else {
        grid(input, format)
    }
}

fn dow_names(format: &Format) -> Vec<SharedString> {
    (0..ACTIVITY_DOW_COUNT).map(|d| t(&format.catalog, &format!("analyze.activity.dow.{d}"))).collect()
}

fn text_tooltip(text: String) -> Tooltip {
    Tooltip { header: Some(text), rows: Vec::new(), footer: None }
}

fn grid(input: &Input, format: &Format) -> ActivityModel {
    let Format { catalog, zone, locale, .. } = format;
    let metric = input.activity.metric;
    let wpm = metric == ActivityMetric::Wpm;
    let grid = build_activity_grid(zone, input.rows.minutes(), input.range, input.wpm.min_active_ms);
    let peak = activity_peak(&grid, metric);
    let items = match wpm {
        true => wpm_cell_items(catalog, &grid.wpm_summary),
        false => keystrokes_items(catalog, *locale, &grid.keystrokes_summary),
    };
    let name = if wpm { "analyze.activity.tableLabelWpm" } else { "analyze.activity.tableLabel" };
    let name = t(catalog, name);
    let high = activity_legend_high(catalog, *locale, metric, peak).into();
    if peak <= 0. || grid.cells.len() != ACTIVITY_CELL_COUNT {
        return ActivityModel::Grid { grid: None, name, high, items };
    }
    let cells = grid
        .cells
        .iter()
        .map(|cell| {
            let paint = cell_appearance(cell, metric, peak);
            Some(HeatCell {
                color: paint.color,
                opacity: paint.opacity as f32,
                saturation: paint.saturation as f32,
            })
        })
        .collect();
    let column_names = (0..ACTIVITY_HOUR_COUNT)
        .map(|h| if h % 3 == 0 { format!("{h:02}").into() } else { SharedString::default() })
        .collect();
    let total = grid.keystrokes_summary.total_keystrokes;
    let (words, locale, shown) = (catalog.clone(), *locale, grid.cells);
    let data = HeatGridData {
        columns: ACTIVITY_HOUR_COUNT,
        cells,
        row_names: dow_names(format),
        column_names,
        shape: GRID_SHAPE,
        tooltip: Arc::new(move |index| {
            shown.get(index).map_or_else(Tooltip::default, |cell| {
                text_tooltip(cell_title(&words, locale, cell, metric, total))
            })
        }),
    };
    ActivityModel::Grid { grid: Some(Arc::new(data)), name, high, items }
}

fn sessions(input: &Input, format: &Format) -> ActivityModel {
    let histogram = build_session_histogram(input.rows.sessions());
    if histogram.summary.session_count == 0. {
        return ActivityModel::Sessions { chart: None, items: Vec::new() };
    }
    let categories: Vec<Category> = session_bars(&format.catalog, format.locale, &histogram)
        .into_iter()
        .map(|b| Category {
            name: b.label.into(),
            value: b.count,
            color: Color::Token(Token::Accent),
            tooltip: b.tooltip,
        })
        .collect();
    let axis =
        Axis::from_zero(categories.iter().map(|c| c.value), false).unwrap_or_else(|| Axis::fixed(0., 1.));
    let chart = ChartData::categories(categories, YAxis::new(axis, js::number), 1);
    let items = session_items(format.locale, &histogram.summary);
    ActivityModel::Sessions { chart: Some(Arc::new(chart)), items }
}

/// The paint of a day: grey without anything, else as its share of the peak.
fn day_cell(cell: &CalendarCell) -> HeatCell {
    let (color, opacity) = match cell.qualified {
        true => (Token::Accent, cell.intensity.max(MIN_OPACITY)),
        false => (Token::SurfaceDim, 1.),
    };
    HeatCell { color: Color::Token(color), opacity: opacity as f32, saturation: 1. }
}

fn calendar(input: &Input, format: &Format) -> ActivityModel {
    let Format { catalog, zone, locale, .. } = format;
    let (locale, metric) = (*locale, input.activity.metric);
    let filters = &input.activity.calendar;
    let now = zone.date_parse(&format!("{}T00:00:00", input.today));
    let window = calendar_window(zone, filters.months_to_show, &filters.end_month_iso, now);
    let grid = build_calendar_grid(
        zone,
        &CalendarInput {
            daily: input.rows.daily(),
            sessions: input.rows.sessions(),
            date_from_iso: &window.date_from_iso,
            date_to_iso: &window.date_to_iso,
            value_metric: metric,
            normalization: filters.normalization,
        },
    );
    let (previous, next) =
        calendar_navigation(zone, input.rows.daily(), &window, &filters.end_month_iso, now);
    let columns = grid.week_count as usize;
    let mut cells = vec![None; columns * ACTIVITY_DOW_COUNT];
    // The days by their place in the grid, for the tooltips.
    let mut days: Vec<Option<CalendarCell>> = vec![None; cells.len()];
    for day in grid.cells() {
        let at = day.dow as usize * columns + day.week_index as usize;
        if let (Some(cell), Some(kept)) = (cells.get_mut(at), days.get_mut(at)) {
            *cell = Some(day_cell(day));
            *kept = Some(day.clone());
        }
    }
    let mut column_names = vec![SharedString::default(); columns];
    for (label, text) in grid.month_labels.iter().zip(month_label_texts(catalog, &grid.month_labels)) {
        if let Some(name) = column_names.get_mut(label.week_index as usize) {
            *name = text.into();
        }
    }
    let peak = grid.summary.peak_value;
    let high = match metric {
        ActivityMetric::Wpm => {
            catalog_args(catalog, "analyze.activity.legendHighWpm", "wpm", format_wpm(peak))
        }
        _ => {
            let count = locale::number(locale, js::round(peak));
            catalog_args(catalog, "analyze.activity.legendHigh", "count", count)
        }
    };
    let words = catalog.clone();
    let data = HeatGridData {
        columns,
        cells,
        row_names: dow_names(format),
        column_names,
        shape: CALENDAR_SHAPE,
        tooltip: Arc::new(move |index| {
            days.get(index).and_then(Option::as_ref).map_or_else(Tooltip::default, |day| {
                text_tooltip(calendar_cell_tooltip(&words, locale, day, metric))
            })
        }),
    };
    let items = calendar_items(catalog, locale, &grid.summary);
    ActivityModel::Calendar { grid: Arc::new(data), high, items, previous, next }
}

fn catalog_args(catalog: &pipette_i18n::Catalog, key: &str, name: &str, value: String) -> SharedString {
    catalog.t(key, &pipette_i18n::Args::new().with(name, value)).into()
}

/// The colour ramp under a grid, from nothing to `high`.
fn ramp(high: SharedString, cx: &Context<PaneView>) -> impl IntoElement + use<> {
    let palette = cx.palette();
    let low = cx.t("analyze.activity.legendLow");
    let gradient = linear_gradient(
        90.,
        linear_color_stop(palette.surface_dim, 0.),
        linear_color_stop(palette.accent, 1.),
    );
    div()
        .id("analyze-activity-ramp")
        .test_support()
        .aria_label(format!("{low} – {high}"))
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(space(2.))
        .pt(space(1.))
        .text_size(TEXT_XS)
        .text_color(palette.content_muted)
        .child(low)
        .child(div().flex_1().h(rem(8.)).rounded(RADIUS).bg(gradient))
        .child(high)
}

impl PaneView {
    /// Moves the calendar by `months`.
    fn shift_calendar(&mut self, months: i64, cx: &mut Context<Self>) {
        let zone = self.zone.clone();
        cx.emit(PaneEvent::edit(move |filters| {
            let calendar = &mut filters.activity.calendar;
            calendar.end_month_iso = shift_local_month(&zone, &calendar.end_month_iso, months);
        }));
    }

    fn calendar_arrow(
        &self,
        id: &'static str,
        icon: IconName,
        name: &str,
        (enabled, months): (bool, i64),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        IconButton::new(id, icon, cx.t(name))
            .disabled(!enabled)
            .on_click(cx.listener(move |this, _, _, cx| this.shift_calendar(months, cx)))
    }

    pub(super) fn activity(&self, model: &ActivityModel, cx: &mut Context<Self>) -> AnyElement {
        let column = div().flex().flex_col().gap(space(2.));
        match model {
            ActivityModel::Grid { grid: None, .. } | ActivityModel::Sessions { chart: None, .. } => {
                message("analyze-activity-empty", cx.t("analyze.noData"), cx)
            }
            ActivityModel::Grid { grid: Some(data), name, high, items } => {
                let height = HeatHeight::Ratio(data.ratio(GRID_WIDTH));
                let grid = div()
                    .id("analyze-activity-table")
                    .test_support()
                    .role(Role::Table)
                    .aria_label(name.clone())
                    .flex_shrink_0()
                    .child(heat_grid("analyze-activity-grid".into(), data, height, &self.tip));
                column
                    .child(grid)
                    .child(ramp(high.clone(), cx))
                    .child(stat::grid("analyze-activity-summary", items, None, cx))
                    .into_any_element()
            }
            ActivityModel::Sessions { chart: Some(data), items } => column
                .size_full()
                .child(div().flex_1().min_h(rem(320.)).child(self.chart(
                    "analyze-activity-sessions",
                    data,
                    cx,
                )))
                .child(stat::grid("analyze-activity-summary", items, None, cx))
                .into_any_element(),
            ActivityModel::Calendar { grid, high, items, previous, next } => {
                let height = HeatHeight::Fixed(CALENDAR_SHAPE.column_names + DAY * ACTIVITY_DOW_COUNT as f32);
                let before = self.calendar_arrow(
                    "analyze-activity-calendar-prev",
                    IconName::ChevronLeft,
                    "analyze.filters.calendarRangePrev",
                    (*previous, -1),
                    cx,
                );
                let after = self.calendar_arrow(
                    "analyze-activity-calendar-next",
                    IconName::ChevronRight,
                    "analyze.filters.calendarRangeNext",
                    (*next, 1),
                    cx,
                );
                let months = div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap(space(2.))
                    .child(before)
                    .child(div().flex_1().min_w_0().child(heat_grid(
                        "analyze-activity-calendar".into(),
                        grid,
                        height,
                        &self.tip,
                    )))
                    .child(after);
                let cards = (!items.is_empty())
                    .then(|| stat::grid("analyze-activity-calendar-summary", items, None, cx));
                column
                    .gap(space(3.))
                    .child(months)
                    .child(ramp(high.clone(), cx))
                    .children(cards)
                    .into_any_element()
            }
        }
    }
}
