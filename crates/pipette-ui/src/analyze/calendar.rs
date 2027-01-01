// SPDX-License-Identifier: GPL-2.0-or-later
//! The month grid of the period picker (react-day-picker in range mode): the
//! days from the range's start to its end are marked, and a day picked
//! outside the start moves one end.

use std::rc::Rc;

use gpui_kit::{
    App, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, prelude::*,
};
use pipette_stats::{LocalZone, RangeMs};

use crate::assets::IconName;
use crate::components::IconButton;
use crate::metrics::{RADIUS_MD, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
/// The side of a day's cell.
const DAY: f32 = 32.;

/// A month shown by the grid; `month` counts from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Month {
    pub year: i64,
    pub month: i64,
}

impl Month {
    pub fn of(zone: &LocalZone, ms: f64) -> Self {
        zone.parts(ms).map_or(Self { year: 1970, month: 1 }, |p| Self { year: p.year, month: p.month })
    }

    pub fn add(self, months: i64) -> Self {
        let index = self.year * 12 + self.month - 1 + months;
        Self { year: index.div_euclid(12), month: index.rem_euclid(12) + 1 }
    }
}

/// One day of the grid: its local midnight and day of the month.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Day {
    pub ms: f64,
    pub number: i64,
    /// Whether it belongs to the shown month.
    pub within: bool,
}

/// The weeks of `month`, Sunday first, filled up with the neighbours' days.
pub fn weeks(zone: &LocalZone, month: Month) -> Vec<[Day; 7]> {
    let first = zone.time_ms(month.year, month.month - 1, 1, 0, 0);
    let lead = zone.parts(first).map_or(0, |p| p.weekday);
    let day = |offset: i64| {
        let ms = zone.time_ms(month.year, month.month - 1, 1 + offset - lead, 0, 0);
        let parts = zone.parts(ms);
        Day { ms, number: parts.map_or(0, |p| p.day), within: parts.is_some_and(|p| p.month == month.month) }
    };
    let last = month.add(1);
    let after = zone.time_ms(last.year, last.month - 1, 1, 0, 0);
    let mut weeks = Vec::new();
    let mut offset = 0;
    while weeks.len() < 6 && day(offset).ms < after {
        weeks.push(std::array::from_fn(|i| day(offset + i as i64)));
        offset += 7;
    }
    weeks
}

/// The first and last day of the range after `day` is picked: before the
/// start it becomes the start, otherwise the end.
pub fn pick(zone: &LocalZone, range: RangeMs, day: f64) -> (f64, f64) {
    let (from, to) = (zone.day_start_ms(range.from_ms), zone.day_start_ms(range.to_ms));
    if day < from { (day, to) } else { (from, day) }
}

pub type PickDay = Rc<dyn Fn(f64, &mut Window, &mut App)>;
pub type ShowMonth = Rc<dyn Fn(Month, &mut Window, &mut App)>;

/// The grid of `month`. Days outside `selectable` (first and last local
/// midnight) cannot be picked.
pub fn grid(
    zone: &LocalZone,
    month: Month,
    range: RangeMs,
    selectable: (Option<f64>, f64),
    on_pick: PickDay,
    on_month: ShowMonth,
    cx: &App,
) -> impl IntoElement + use<> {
    let palette = cx.palette();
    let (from, to) = (zone.day_start_ms(range.from_ms), zone.day_start_ms(range.to_ms));
    let arrow = |id: &'static str, icon, name: &'static str, by: i64| {
        let on_month = Rc::clone(&on_month);
        IconButton::new(id, icon, name).on_click(move |_, window, cx| on_month(month.add(by), window, cx))
    };
    let title = format!("{} {}", MONTHS[(month.month - 1).clamp(0, 11) as usize], month.year);
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .child(arrow("analyze-calendar-previous", IconName::ChevronLeft, "Go to the previous month", -1))
        .child(div().text_size(TEXT_SM).font_weight(FontWeight::MEDIUM).child(SharedString::from(title)))
        .child(arrow("analyze-calendar-next", IconName::ChevronRight, "Go to the next month", 1));
    let names = div().flex().children(WEEKDAYS.map(|name| {
        div()
            .w(rem(DAY))
            .flex()
            .justify_center()
            .text_size(TEXT_XS)
            .text_color(palette.content_muted)
            .child(name)
    }));
    let rows = weeks(zone, month).into_iter().map(|week| {
        div().flex().children(week.map(|day| {
            let enabled = selectable.0.is_none_or(|first| day.ms >= first) && day.ms <= selectable.1;
            let end = day.ms == from || day.ms == to;
            let inside = day.ms > from && day.ms < to;
            let on_pick = Rc::clone(&on_pick);
            let ms = day.ms;
            // A neighbour month's day is drawn once, in its own month's grid.
            let suffix = if day.within { "" } else { "-outside" };
            let id = SharedString::from(format!("analyze-day-{}{suffix}", ms as i64));
            div()
                .id(id)
                .test_support()
                .role(Role::Button)
                .aria_selected(end || inside)
                .w(rem(DAY))
                .h(rem(DAY))
                .flex()
                .items_center()
                .justify_center()
                .text_size(TEXT_XS)
                .when(!day.within || !enabled, |this| this.text_color(palette.content_muted))
                .when(!enabled, |this| this.opacity(0.5))
                .when(inside, |this| this.bg(with_alpha(palette.accent, 0.15)))
                .when(end, |this| {
                    this.rounded(RADIUS_MD).bg(palette.accent).text_color(palette.content_inverse)
                })
                .when(enabled, |this| {
                    this.tab_index(0).cursor_pointer().on_click(move |_, window, cx| on_pick(ms, window, cx))
                })
                .child(SharedString::from(day.number.to_string()))
        }))
    });
    div().flex().flex_col().gap(space(1.)).child(header).child(names).children(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_starts_in_its_sunday_week() {
        let zone = LocalZone::utc();
        let grid = weeks(&zone, Month { year: 2026, month: 10 });
        assert_eq!(grid.len(), 5);
        assert_eq!((grid[0][0].number, grid[0][0].within), (27, false));
        assert_eq!((grid[0][4].number, grid[0][4].within), (1, true));
        assert_eq!((grid[4][6].number, grid[4][6].within), (31, true));
        assert_eq!(Month { year: 2026, month: 12 }.add(1), Month { year: 2027, month: 1 });
        assert_eq!(Month { year: 2027, month: 1 }.add(-1), Month { year: 2026, month: 12 });
    }

    #[test]
    fn a_picked_day_moves_one_end() {
        let zone = LocalZone::utc();
        let day = |d: i64| zone.time_ms(2026, 9, d, 0, 0);
        let range = RangeMs::new(day(10) + 3_600_000., day(20) + 7_200_000.);
        assert_eq!(pick(&zone, range, day(5)), (day(5), day(20)));
        assert_eq!(pick(&zone, range, day(15)), (day(10), day(15)));
        assert_eq!(pick(&zone, range, day(25)), (day(10), day(25)));
    }
}
