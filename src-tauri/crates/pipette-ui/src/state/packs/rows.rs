// SPDX-License-Identifier: GPL-2.0-or-later
//! The rows of a pack window, as its store lists them, and the order a Name
//! sort and an import put them in.

use std::sync::LazyLock;

use pipette_entry_store::{INDEX_FILE_NAME, IndexFile, read_index_file};
use pipette_js_json::{Object, Value};
use pipette_keyboard_stores::{QWERTY_ENTRY_ID, StoreContext, list_key_labels};
use pipette_keycodes::KeycodeTable;
use pipette_pack_stores::i18n::{self as language_packs, BUILTIN_ENGLISH_PACK_ID, I18N_PACKS};
use pipette_pack_stores::theme::{self as theme_packs, THEME_PACKS};

use super::{Message, PackKind};
use crate::data::model::by_name;
use crate::state::settings_sync::dates;

/// The name of the built-in English pack when english.json has none.
const ENGLISH: &str = "English";
const PIPETTE: &str = "pipette";

/// One installed pack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackRow {
    pub id: String,
    pub name: String,
    pub author: String,
    /// When the Hub last changed it, to the minute; empty for a pack that
    /// never came from or went to the Hub.
    pub updated: String,
    /// The version shown: a theme pack's own, or the version of English a
    /// language pack covers in full.
    pub version: String,
    /// The built-in English pack or the built-in QWERTY labels, which stay.
    pub builtin: bool,
    /// A language pack that covers every text of English.
    pub complete: bool,
    /// Key labels that can rewrite the keymap.
    pub writable: bool,
    /// The post of the pack on the Hub.
    pub post: Option<String>,
    /// The Hub's time of it, as stored.
    pub hub_updated_at: Option<String>,
}

/// English's own name and version, as the built-in row shows them.
fn english_header() -> (String, String) {
    static HEADER: LazyLock<(String, String)> = LazyLock::new(|| {
        let text = |key: &str| {
            let body = pipette_i18n::english_pack_body().as_object();
            body.and_then(|body| body.get(key)).and_then(Value::as_str).map(str::to_owned)
        };
        (text("name").unwrap_or_else(|| ENGLISH.to_owned()), text("version").unwrap_or_default())
    });
    HEADER.clone()
}

/// The time the English texts of this build were last changed.
fn built() -> String {
    env!("PIPETTE_ENGLISH_MODIFIED_MS").parse().ok().map(dates::minutes_of).unwrap_or_default()
}

/// The row of the built-in English pack.
pub(super) fn english_row() -> PackRow {
    let (name, version) = english_header();
    PackRow {
        id: BUILTIN_ENGLISH_PACK_ID.to_owned(),
        name,
        version,
        updated: built(),
        author: PIPETTE.to_owned(),
        builtin: true,
        complete: true,
        ..PackRow::default()
    }
}

fn text(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// What the three stores' metas share.
fn row(meta: &pipette_entry_store::Entry) -> Option<PackRow> {
    let id = meta.id()?.as_str()?.to_owned();
    let updated = meta.get("hubUpdatedAt").and_then(Value::as_str).filter(|time| !time.is_empty());
    let minutes = |time: &str| {
        pipette_notification::date_parse_ms(time).map_or_else(|| time.to_owned(), dates::minutes_of)
    };
    let post = meta.get("hubPostId").and_then(Value::as_str).filter(|post| !post.is_empty());
    Some(PackRow {
        id,
        name: text(meta.get("name")),
        author: text(meta.get("uploaderName")),
        updated: updated.map(minutes).unwrap_or_default(),
        post: post.map(str::to_owned),
        hub_updated_at: updated.map(str::to_owned),
        ..PackRow::default()
    })
}

fn languages(stores: &StoreContext) -> Result<Vec<PackRow>, Message> {
    let metas = language_packs::list_metas(stores).map_err(|err| Message::Text(err.message))?;
    let base = pipette_i18n::base_revision();
    Ok(metas
        .iter()
        .filter_map(|meta| {
            let found = row(meta)?;
            if found.id == BUILTIN_ENGLISH_PACK_ID {
                // Its stored meta holds a placeholder.
                return Some(english_row());
            }
            let matched = text(meta.get("matchedBaseVersion"));
            Some(PackRow { complete: matched == base, version: matched, ..found })
        })
        .collect())
}

fn themes(stores: &StoreContext) -> Result<Vec<PackRow>, Message> {
    let metas = theme_packs::list_metas(stores).map_err(|err| Message::Text(err.message))?;
    Ok(metas
        .iter()
        .filter_map(|meta| Some(PackRow { version: text(meta.get("version")), ..row(meta)? }))
        .collect())
}

fn key_labels(stores: &StoreContext) -> Result<Vec<PackRow>, Message> {
    let entries = list_key_labels(stores, false).map_err(|err| Message::Text(err.to_string()))?;
    let table = KeycodeTable::new(6);
    Ok(entries
        .iter()
        .filter_map(|entry| {
            let found = row(entry)?;
            let builtin = found.id == QWERTY_ENTRY_ID;
            let writable = !builtin
                && crate::state::labels::read(stores, &table, &found.id)
                    .is_some_and(|pack| pack.writable().is_some());
            Some(PackRow { builtin, writable, ..found })
        })
        .collect())
}

fn holds(key: &'static str) -> impl FnOnce(&Object) -> bool {
    move |root| matches!(root.get(key), Some(Value::Array(_)))
}

/// Why the list of `kind` cannot be used, when it cannot: a file that is no
/// list or cannot be read is listed by the stores as if it were empty.
pub(crate) fn problem(stores: &StoreContext, kind: PackKind) -> Option<String> {
    let (path, key) = match kind {
        PackKind::Language => (I18N_PACKS.index_path(stores), "metas"),
        PackKind::Theme => (THEME_PACKS.index_path(stores), "metas"),
        PackKind::KeyLabels => (stores.sync_dir().join("key-labels").join(INDEX_FILE_NAME), "entries"),
    };
    let why = match read_index_file(&path, holds(key)) {
        Ok(IndexFile::Missing | IndexFile::Index(_)) => return None,
        Ok(IndexFile::Invalid) => "it is damaged".to_owned(),
        Err(err) => err.to_string(),
    };
    Some(format!("Error: the saved list {} cannot be used: {why}", path.display()))
}

/// The installed packs of `kind`, in the store's order.
pub(super) fn list(stores: &StoreContext, kind: PackKind) -> Result<Vec<PackRow>, Message> {
    match kind {
        PackKind::Language => languages(stores),
        PackKind::Theme => themes(stores),
        PackKind::KeyLabels => key_labels(stores),
    }
}

/// The order of the list, and what the Name button shows of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
    /// Arranged by hand, or in neither order.
    #[default]
    Free,
}

/// An id and its name.
pub(super) type Named = (String, String);

fn named(rows: &[PackRow]) -> Vec<Named> {
    rows.iter().map(|row| (row.id.clone(), row.name.clone())).collect()
}

fn ordered(direction: SortDirection, a: &str, b: &str) -> std::cmp::Ordering {
    let order = by_name(a, b);
    if direction == SortDirection::Descending { order.reverse() } else { order }
}

/// The ids of `rows` sorted by name.
pub(super) fn sorted(rows: &[PackRow], direction: SortDirection) -> Vec<String> {
    let mut names = named(rows);
    names.sort_by(|a, b| ordered(direction, &a.1, &b.1));
    names.into_iter().map(|(id, _)| id).collect()
}

/// Which sort `rows` are in; a list of names that are all equal is ascending.
pub(super) fn sort_of(rows: &[PackRow]) -> SortDirection {
    if rows.len() <= 1 {
        return SortDirection::Free;
    }
    let ids: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
    [SortDirection::Ascending, SortDirection::Descending]
        .into_iter()
        .find(|direction| sorted(rows, *direction) == ids)
        .unwrap_or_default()
}

/// The order with the new entries `added` at their sorted places among
/// `before` and each other; `None` when the store's own order (at the end) is
/// the one wanted.
pub(super) fn with_inserted(
    before: &[PackRow],
    added: &[Named],
    direction: SortDirection,
) -> Option<Vec<String>> {
    if direction == SortDirection::Free || added.is_empty() {
        return None;
    }
    let mut list = named(before);
    for entry in added {
        let at = list.iter().position(|other| ordered(direction, &entry.1, &other.1).is_lt());
        list.insert(at.unwrap_or(list.len()), entry.clone());
    }
    Some(list.into_iter().map(|(id, _)| id).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(names: &[&str]) -> Vec<PackRow> {
        names
            .iter()
            .map(|name| PackRow { id: format!("id-{name}"), name: (*name).to_owned(), ..PackRow::default() })
            .collect()
    }

    #[test]
    fn the_sort_of_a_list() {
        assert_eq!(sort_of(&rows(&["a", "B", "c"])), SortDirection::Ascending);
        assert_eq!(sort_of(&rows(&["c", "B", "a"])), SortDirection::Descending);
        assert_eq!(sort_of(&rows(&["b", "a", "c"])), SortDirection::Free);
        assert_eq!(sort_of(&rows(&["a"])), SortDirection::Free);
        assert_eq!(sort_of(&rows(&["a", "A"])), SortDirection::Ascending);
    }

    #[test]
    fn new_entries_take_their_sorted_places() {
        let before = rows(&["b", "d"]);
        let added = [("id-e".to_owned(), "e".to_owned()), ("id-a".to_owned(), "a".to_owned())];
        let order = with_inserted(&before, &added, SortDirection::Ascending).expect("an order");
        assert_eq!(order, ["id-a", "id-b", "id-d", "id-e"]);
        assert_eq!(with_inserted(&before, &added, SortDirection::Free), None);
        assert_eq!(with_inserted(&before, &[], SortDirection::Ascending), None);
    }
}
