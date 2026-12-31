// SPDX-License-Identifier: GPL-2.0-or-later
//! The Ergonomics, Bigrams, Layer and Layout Comparison tabs.

mod analyze_support;

use analyze_support::{Fixture, Stub, open, open_with};
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use pipette_ui::analyze::Query;

fn with_pairs(cx: &mut TestAppContext) -> Fixture {
    open_with(cx, Stub { pairs: true.into(), ..Stub::default() })
}

/// The label of row `index` under `table`.
fn row(fixture: &Fixture, cx: &mut TestAppContext, table: &'static str, index: usize) -> String {
    fixture.with(cx, |window, _| {
        let row = window.within(table).find(("analyze-bigrams-row", index));
        row.label().unwrap_or_default().to_owned()
    })
}

#[gpui_kit::test]
fn ergonomics_reads_every_layer_and_draws_the_four_charts(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-ergonomics");
    let layers = |q: &Query| matches!(q, Query::LayerHeat { .. });
    assert_eq!(fixture.stub.asked(layers), 2);
    for id in ["hand", "finger", "row", "row-pyramid"] {
        assert!(fixture.exists(cx, gpui_kit::SharedString::from(format!("analyze-ergonomics-{id}"))), "{id}");
    }
}

#[gpui_kit::test]
fn the_learning_view_reads_the_days_and_shows_the_trend(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-ergonomics");
    fixture.choose(cx, "analyze-filter-ergonomics-view-mode", &["down", "enter"]);
    assert_eq!(fixture.stub.asked(|q| matches!(q, Query::MatrixDays { .. })), 1);
    assert!(fixture.exists(cx, "analyze-ergonomics-learning-chart"));
    let cards = fixture.label(cx, "analyze-ergonomics-learning-cards");
    assert!(cards.starts_with("Latest score: "), "{cards}");
    assert!(fixture.exists(cx, "analyze-filter-ergonomics-period"));
}

#[gpui_kit::test]
fn bigrams_rank_the_pairs_and_sort_by_a_column(cx: &mut TestAppContext) {
    let fixture = with_pairs(cx);
    fixture.click(cx, "analyze-tab-bigrams");
    let first = row(&fixture, cx, "analyze-bigrams-top-ranking", 0);
    assert!(first.ends_with("40, 180 ms, 20 ms, 25.0%"), "{first}");
    fixture.click(cx, "analyze-bigrams-top-sort-count");
    let first = row(&fixture, cx, "analyze-bigrams-top-ranking", 0);
    assert!(first.contains(", 10, 120 ms"), "{first}");
    assert!(fixture.exists(cx, "analyze-bigrams-finger-bars"));
    assert!(fixture.exists(cx, "analyze-bigrams-classes-table"));
}

#[gpui_kit::test]
fn triples_have_the_two_rankings_only_and_are_saved(cx: &mut TestAppContext) {
    let fixture = with_pairs(cx);
    fixture.click(cx, "analyze-tab-bigrams");
    fixture.click(cx, "analyze-bigrams-gram-toggle-3");
    let triples = |q: &Query| matches!(q, Query::Bigrams { trigram: true, .. });
    assert_eq!(fixture.stub.asked(triples), 1);
    assert!(fixture.exists(cx, "analyze-bigrams-slow-ranking"));
    assert!(!fixture.exists(cx, "analyze-bigrams-classes-table"));
    let written = pipette_js_json::stringify(&fixture.stub.last_written());
    assert!(written.contains(r#""gram":3"#), "{written}");
}

#[gpui_kit::test]
fn a_typed_threshold_leaves_out_faster_pairs(cx: &mut TestAppContext) {
    let fixture = with_pairs(cx);
    fixture.click(cx, "analyze-tab-bigrams");
    fixture.click(cx, "analyze-bigrams-slow-threshold-input");
    for key in ["secondary-a", "9", "0", "0", "enter"] {
        fixture.with(cx, |window, cx| window.press(key, cx));
    }
    fixture.frame(cx);
    let written = pipette_js_json::stringify(&fixture.stub.last_written());
    assert!(written.contains(r#""pairIntervalThresholdMs":900"#), "{written}");
    assert!(!fixture.exists(cx, "analyze-bigrams-slow-ranking"));
}

#[gpui_kit::test]
fn a_period_without_pairs_says_so(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-bigrams");
    assert!(fixture.exists(cx, "analyze-bigrams-empty"));
}

#[gpui_kit::test]
fn layer_shows_the_keystrokes_and_the_activations(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-layer");
    assert!(fixture.exists(cx, "analyze-layer-keystrokes-chart"));
    // The keymap has no layer key.
    assert_eq!(
        fixture.label(cx, "analyze-layer-activations-empty"),
        "No layer-op keys pressed in this range."
    );
    assert!(fixture.exists(cx, "analyze-filter-layer-base-layer"));
}

#[gpui_kit::test]
fn a_comparison_waits_for_a_target(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-layoutComparison");
    assert!(fixture.exists(cx, "analyze-layout-comparison-no-target"));
    let compared = |q: &Query| matches!(q, Query::Comparison { .. });
    assert_eq!(fixture.stub.asked(compared), 0);
    // Past "no target" to the first stored layout.
    fixture.choose(cx, "analyze-layout-comparison-target-select", &["down", "enter"]);
    assert_eq!(fixture.stub.asked(compared), 1);
    assert!(fixture.exists(cx, "analyze-layout-comparison-heatmap-diff"));
    assert!(fixture.exists(cx, "analyze-layout-comparison-finger-chart"));
    let first = fixture.label(cx, ("analyze-layout-comparison-row", 0_usize));
    assert!(first.ends_with("60.0%, 40.0%"), "{first}");
}

/// The rankings of the other n-gram start from their own order.
#[gpui_kit::test]
fn a_change_of_gram_gives_up_the_chosen_sort(cx: &mut TestAppContext) {
    let fixture = with_pairs(cx);
    fixture.click(cx, "analyze-tab-bigrams");
    let default = row(&fixture, cx, "analyze-bigrams-top-ranking", 0);
    fixture.click(cx, "analyze-bigrams-top-sort-count");
    assert_ne!(row(&fixture, cx, "analyze-bigrams-top-ranking", 0), default);
    fixture.click(cx, "analyze-bigrams-gram-toggle-3");
    fixture.click(cx, "analyze-bigrams-gram-toggle-2");
    assert_eq!(row(&fixture, cx, "analyze-bigrams-top-ranking", 0), default);
}
