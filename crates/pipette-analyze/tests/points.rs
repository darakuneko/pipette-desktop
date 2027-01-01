// SPDX-License-Identifier: GPL-2.0-or-later
//! The lookup of the point a time points at, against a search of every point.
//! No recording covers it: the earlier app leaves this to its chart library.

use pipette_analyze::chart::{Axis, AxisScale, nearest_point};

#[test]
fn the_nearest_point_is_found() {
    let points = [0.0, 10.0, 11.0, 30.0, 30.0, 100.0];
    for tenth in -200..1200 {
        let ms = f64::from(tenth) / 10.0;
        // The first of the closest, as the lookup keeps the earlier one.
        let mut best = 0;
        for (i, point) in points.iter().enumerate() {
            if (point - ms).abs() < (points[best] - ms).abs() {
                best = i;
            }
        }
        let found = nearest_point(&points, |p| *p, ms).map(|i| points[i]);
        assert_eq!(found, Some(points[best]), "{ms}");
    }
    assert_eq!(nearest_point(&[] as &[f64], |p| *p, 1.0), None);
}

#[test]
fn positions_run_from_one_end_to_the_other() {
    let linear = Axis::fixed(-5.0, 15.0);
    assert_eq!(linear.scale, AxisScale::Linear);
    assert_eq!([linear.position(-5.0), linear.position(5.0), linear.position(15.0)], [0.0, 0.5, 1.0]);
    assert_eq!(linear.value_at(0.25), 0.0);
    let log = Axis::log([1.0, 100.0]);
    assert_eq!(log.as_ref().map(|a| a.scale), Some(AxisScale::Log));
    assert_eq!(log.as_ref().map(|a| (a.position(10.0), a.value_at(1.0))), Some((0.5, 100.0)));
    assert_eq!(Axis::fixed(3.0, 3.0).position(3.0), 0.5);
}
