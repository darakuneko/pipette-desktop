// SPDX-License-Identifier: GPL-2.0-or-later
//! The CSV of the Layout Comparison category.

use pipette_i18n::Catalog;
use pipette_layout::ergonomics::{FINGER_LIST, HandType};

use super::{CsvBundleEntry, entry, number, text};
use crate::ergonomics::ROW_ORDER;
use crate::layout_comparison::TargetResult;
use crate::text::tr;

/// One row per target and figure; `name_of` names a layout, its id without
/// one. Empty when a layout map could not be loaded.
pub fn build_layout_comparison_csv(
    catalog: &Catalog,
    targets: &[TargetResult],
    name_of: impl Fn(&str) -> Option<String>,
) -> CsvBundleEntry {
    let mut rows = Vec::new();
    for t in targets {
        let name = name_of(&t.layout_id).unwrap_or_else(|| t.layout_id.clone());
        let mut push = |metric: &str, key: &str, label: String, value: f64| {
            rows.push(vec![
                text(&t.layout_id),
                text(&name),
                text(metric),
                text(key),
                text(&label),
                number(value),
            ]);
        };
        push("totals", "totalEvents", String::new(), t.total_events);
        push("totals", "skippedEvents", String::new(), t.skipped_events);
        push("totals", "skipRate", String::new(), t.skip_rate);
        if let Some(load) = &t.finger_load {
            for finger in FINGER_LIST {
                let id = finger.as_str();
                let Some(&value) = load.get(id) else { continue };
                push("fingerLoad", id, tr(catalog, &format!("analyze.ergonomics.finger.{id}")), value);
            }
        }
        if let Some((left, right)) = t.hand_balance {
            for (hand, value) in [(HandType::Left, left), (HandType::Right, right)] {
                let id = hand.as_str();
                push("handBalance", id, tr(catalog, &format!("analyze.ergonomics.hand.{id}")), value);
            }
        }
        if let Some(shares) = &t.row_dist {
            for row in ROW_ORDER {
                let id = row.as_str();
                let Some(&value) = shares.get(id) else { continue };
                push("rowDist", id, tr(catalog, &format!("analyze.ergonomics.rowCategory.{id}")), value);
            }
        }
        if let Some(share) = t.home_row_stay {
            push("homeRowStay", "share", String::new(), share);
        }
    }
    entry(
        "analyze-layout-comparison",
        &["layout_id", "layout_label", "metric", "key", "label", "value"],
        &rows,
    )
}
