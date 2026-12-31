// SPDX-License-Identifier: GPL-2.0-or-later
//! The public Hub posts that saved entries link: the saved layouts and Analyze
//! conditions of every stored keyboard, and the favorites. A post found by
//! its title is free to be taken for an entry only when it is none of these.

use std::path::Path;

use pipette_entry_store::{Entry, EntryStore, is_safe_path_segment};
use pipette_js_json::Value;

use crate::StoreContext;
use crate::favorites::{FavoriteType, known_favorites};
use crate::keyboard_index::known_entries;

/// The posts the live entries of `entries` link.
fn links(entries: Vec<Entry>) -> impl Iterator<Item = String> {
    entries.into_iter().filter(|entry| !entry.is_deleted()).filter_map(|entry| {
        let post = entry.get("hubPostId").and_then(Value::as_str)?;
        (!post.is_empty()).then(|| post.to_owned())
    })
}

/// The uids of the folders under `dir`; `None` when they cannot be listed.
fn keyboards(dir: &Path) -> Option<Vec<String>> {
    let listed = match std::fs::read_dir(dir) {
        Ok(listed) => listed,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut uids = Vec::new();
    for folder in listed {
        let folder = folder.ok()?;
        let uid = folder.file_name().to_string_lossy().into_owned();
        if folder.path().is_dir() && is_safe_path_segment(&uid) {
            uids.push(uid);
        }
    }
    Some(uids)
}

/// Every public post a saved entry links, with the keyboard of the layout that
/// links it (`None` for a condition or a favorite). `None` when it cannot be
/// known: a list cannot be read, or is damaged.
pub fn linked_hub_posts(ctx: &StoreContext) -> Option<Vec<(Option<String>, String)>> {
    let dir = ctx.sync_dir().join("keyboards");
    let mut linked = Vec::new();
    for uid in keyboards(&dir)? {
        let folder = dir.join(&uid);
        let layouts = known_entries(EntryStore::Snapshots, &folder.join("snapshots"), &uid)?;
        linked.extend(links(layouts).map(|post| (Some(uid.clone()), post)));
        let conditions = known_entries(EntryStore::AnalyzeFilters, &folder.join("analyze_filters"), &uid)?;
        linked.extend(links(conditions).map(|post| (None, post)));
    }
    for ty in FavoriteType::ALL {
        linked.extend(links(known_favorites(ctx, ty)?).map(|post| (None, post)));
    }
    Some(linked)
}
