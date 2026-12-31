// SPDX-License-Identifier: GPL-2.0-or-later
//! The public Hub posts the saved entries link, and when that cannot be known.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::fs;

use common::Harness;
use pipette_keyboard_stores::{
    FavoriteType, linked_hub_posts, save_analyze_filter, save_favorite, save_snapshot,
    set_analyze_filter_hub_post_id, set_favorite_hub_post_id, set_snapshot_hub_post_id,
};

fn entry_id(entry: &pipette_entry_store::Entry) -> String {
    entry.id().unwrap().to_string_lossy().into_owned()
}

fn posts(h: &Harness) -> Option<Vec<(Option<String>, String)>> {
    let mut posts = linked_hub_posts(&h.ctx)?;
    posts.sort();
    Some(posts)
}

#[test]
fn the_links_of_layouts_conditions_and_favorites_are_listed() {
    let h = Harness::new();
    assert_eq!(posts(&h), Some(Vec::new()));

    let layout = save_snapshot(&h.ctx, "0xA", "{}", "Board", "one", Some(2.)).unwrap();
    set_snapshot_hub_post_id(&h.ctx, "0xA", &entry_id(&layout), Some("layout")).unwrap();
    let condition = save_analyze_filter(&h.ctx, "0xB", "{}", "week", None).unwrap();
    set_analyze_filter_hub_post_id(&h.ctx, "0xB", &entry_id(&condition), Some("condition")).unwrap();
    let favorite = save_favorite(&h.ctx, FavoriteType::Macro, r#"{"type":"macro","data":[]}"#, "m").unwrap();
    set_favorite_hub_post_id(&h.ctx, FavoriteType::Macro, &entry_id(&favorite), Some("favorite")).unwrap();

    let want = vec![
        (None, "condition".to_owned()),
        (None, "favorite".to_owned()),
        (Some("0xA".to_owned()), "layout".to_owned()),
    ];
    assert_eq!(posts(&h), Some(want));
}

#[test]
fn an_index_that_cannot_be_read_or_is_damaged_is_not_taken_for_empty() {
    for index in [
        "sync/keyboards/0xA/snapshots/index.json",
        "sync/keyboards/0xA/analyze_filters/index.json",
        "sync/favorites/macro/index.json",
    ] {
        // Not JSON, then an index of another keyboard or type, then not a file
        // at all.
        for damaged in [Some("{not json"), Some(r#"{"uid":"other","type":"other","entries":[]}"#), None] {
            let h = Harness::new();
            let path = h.user_data().join(index);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            match damaged {
                Some(text) => fs::write(&path, text).unwrap(),
                None => fs::create_dir(&path).unwrap(),
            }
            assert_eq!(posts(&h), None, "{index}: {damaged:?}");
        }
    }
}
