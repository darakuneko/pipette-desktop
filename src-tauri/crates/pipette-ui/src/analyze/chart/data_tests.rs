// SPDX-License-Identifier: GPL-2.0-or-later

use std::sync::Arc;

use pipette_analyze::chart::{Axis, Tooltip};
use pipette_analyze::color::{Color, Token};

use super::*;

fn series(values: &[Option<f64>], kind: SeriesKind) -> Series {
    Series {
        key: "a".into(),
        name: "A".into(),
        description: None,
        color: Color::Token(Token::Accent),
        side: Side::Left,
        kind,
        values: values.to_vec(),
        hidden: false,
    }
}

fn line(connect_gaps: bool) -> SeriesKind {
    SeriesKind::Line { width: 2., dashed: false, dots: None, connect_gaps }
}

fn bars(stacked: bool) -> SeriesKind {
    SeriesKind::Bars { fills: Vec::new(), stacked }
}

fn chart(x: XAxis, xs: &[f64], series: Vec<Series>) -> ChartData {
    ChartData {
        ground: Ground::default(),
        x,
        xs: xs.to_vec(),
        left: YAxis::new(Axis::fixed(0., 100.), |v| format!("{v}")),
        right: None,
        series,
        references: Vec::new(),
        legend: false,
        tooltip: Arc::new(|_| Tooltip::default()),
    }
}

fn values(xs: &[f64], series: Vec<Series>) -> ChartData {
    let axis = Axis::fixed(xs[0], xs[xs.len() - 1]);
    chart(XAxis::Values { axis, ticks: Vec::new() }, xs, series)
}

fn bands(count: usize, series: Vec<Series>) -> ChartData {
    let names = (0..count).map(|i| i.to_string().into()).collect();
    let xs: Vec<f64> = (0..count).map(|i| i as f64).collect();
    chart(XAxis::Bands { names, every: 1 }, &xs, series)
}

const PLOT: Plot = Plot { left: 70., top: 10., width: 200., height: 100. };

#[test]
fn the_plot_leaves_room_for_the_axes() {
    let mut data = bands(2, Vec::new());
    assert_eq!(data.plot(290., 140.), PLOT);
    data.right = Some(YAxis::new(Axis::fixed(0., 1.), |v| format!("{v}")));
    assert_eq!(data.plot(330., 140.), PLOT);
}

#[test]
fn the_pointer_finds_the_nearest_time() {
    let data = values(&[0., 10., 100.], Vec::new());
    let at = |x: f32| data.row_at(&PLOT, x, 50.);
    assert_eq!(at(70.), Some(0));
    assert_eq!(at(70. + 2. * 5.1), Some(1));
    assert_eq!(at(70. + 2. * 54.), Some(1));
    assert_eq!(at(70. + 2. * 56.), Some(2));
    assert_eq!(at(270.), Some(2));
    assert_eq!(at(69.), None);
    assert_eq!(at(271.), None);
    assert_eq!(data.row_at(&PLOT, 100., 111.), None);
}

#[test]
fn the_pointer_finds_the_band_under_it() {
    let data = bands(4, Vec::new());
    let at = |x: f32| data.row_at(&PLOT, x, 50.);
    assert_eq!([at(70.), at(119.), at(121.), at(270.)], [Some(0), Some(0), Some(1), Some(3)]);
    assert_eq!(data.x_of_row(&PLOT, 1), 145.);
}

#[test]
fn bars_stand_side_by_side_or_on_each_other() {
    let two = |stacked| vec![series(&[Some(50.)], bars(stacked)), series(&[Some(25.)], bars(stacked))];
    let grouped = bands(1, two(false)).bars(&PLOT);
    assert_eq!(grouped.len(), 2);
    assert_eq!((grouped[0].left, grouped[0].width, grouped[0].top), (90., 80., 60.));
    assert_eq!((grouped[1].left, grouped[1].top, grouped[1].bottom), (170., 85., 110.));
    let stacked = bands(1, two(true)).bars(&PLOT);
    assert_eq!((stacked[0].left, stacked[0].width), (90., 160.));
    assert_eq!((stacked[1].left, stacked[1].top, stacked[1].bottom), (90., 35., 60.));
}

#[test]
fn a_hidden_series_has_no_bar() {
    let mut hidden = series(&[Some(50.)], bars(false));
    hidden.hidden = true;
    assert!(bands(1, vec![hidden]).bars(&PLOT).is_empty());
}

#[test]
fn a_line_breaks_at_a_gap_unless_it_bridges_it() {
    let points = [Some(0.), None, Some(100.)];
    let broken = values(&[0., 1., 2.], vec![series(&points, line(false))]);
    assert_eq!(broken.runs(&PLOT, &broken.series[0]), [vec![(70., 110.)], vec![(270., 10.)]]);
    let bridged = values(&[0., 1., 2.], vec![series(&points, line(true))]);
    assert_eq!(bridged.runs(&PLOT, &bridged.series[0]), [vec![(70., 110.), (270., 10.)]]);
}

#[test]
fn ticks_too_close_to_the_one_above_are_dropped() {
    let mut data = bands(1, Vec::new());
    data.left = YAxis::new(Axis::fixed(0., 100.), |v| format!("{v}"));
    let all = data.shown_ticks(&Plot { height: 400., ..PLOT }, Side::Left);
    assert_eq!(all.len(), data.left.axis.ticks.len());
    // 25 of 100 pixels apart is room enough, 10 are not.
    let some = data.shown_ticks(&Plot { height: 40., ..PLOT }, Side::Left);
    assert_eq!(some, [4, 2, 0]);
}

#[test]
fn a_log_axis_spreads_decades_evenly() {
    let axis = Axis::log([1., 100.]).expect("values");
    assert_eq!(PLOT.y(&axis, 1.), 110.);
    assert_eq!(PLOT.y(&axis, 10.), 60.);
    assert_eq!(PLOT.y(&axis, 100.), 10.);
}
