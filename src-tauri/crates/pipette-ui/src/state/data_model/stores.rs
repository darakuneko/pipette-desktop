// SPDX-License-Identifier: GPL-2.0-or-later
//! What the Data window's pages read: the stored keyboards, the favorites, a
//! keyboard's saves and the Trash on Google Drive. Each runs on the services'
//! runtime.

use std::collections::HashSet;
use std::sync::Arc;

use pipette_entry_store::Entry;
use pipette_js_json::Value;
use pipette_keyboard_stores::{
    FavoriteType, StoreContext, list_favorites, list_snapshots, list_stored_keyboards,
};
use pipette_services::Services;
use pipette_sync::trash::manual::{SyncTrashFile, TrashEnv, list_trash_files};

use super::typing;
use crate::data::model::{Keyboard, NavPath};
use crate::data::{Content, FavoriteRow, SaveRow, TrashRow};
use crate::picker::entries::EntryKind;
use crate::state::hub::favorites::link_of;
use crate::state::settings_sync::dates;

pub(super) fn favorite_type(kind: EntryKind) -> FavoriteType {
    match kind {
        EntryKind::TapDance => FavoriteType::TapDance,
        EntryKind::Macro => FavoriteType::Macro,
        EntryKind::Combo => FavoriteType::Combo,
        EntryKind::KeyOverride => FavoriteType::KeyOverride,
        EntryKind::AltRepeatKey => FavoriteType::AltRepeatKey,
    }
}

/// The stored keyboards; `None` when they could not be listed.
pub(super) async fn keyboards(stores: StoreContext) -> Option<Vec<Keyboard>> {
    let listed = tokio::task::spawn_blocking(move || list_stored_keyboards(&stores)).await;
    let listed = match listed.ok()? {
        Ok(listed) => listed,
        Err(err) => {
            log::warn!("The stored keyboards could not be listed: {err}");
            return None;
        }
    };
    let keyboard = |stored: pipette_keyboard_stores::StoredKeyboard| {
        let name = stored.name.as_str().map_or_else(|| stored.uid.clone(), str::to_owned);
        Keyboard { uid: stored.uid, name }
    };
    Some(listed.into_iter().map(keyboard).collect())
}

/// The Hub posts the saves of the keyboards `uids` link.
pub(super) async fn linked_posts(stores: StoreContext, uids: Vec<String>) -> HashSet<String> {
    let read = move || {
        let saves = |uid: &String| {
            list_snapshots(&stores, uid)
                .inspect_err(|err| log::warn!("The saved layouts could not be listed: {err}"))
                .unwrap_or_default()
        };
        let post = |entry: &Entry| Some(text(entry, "hubPostId")).filter(|post| !post.is_empty());
        uids.iter().flat_map(saves).filter_map(|entry| post(&entry)).collect()
    };
    tokio::task::spawn_blocking(read).await.unwrap_or_default()
}

/// What `page` shows before it has been read.
pub(super) fn unread(page: &NavPath) -> Content {
    match page {
        NavPath::Keyboard { uid, .. } => Content::Saves { uid: uid.clone(), entries: None },
        NavPath::Trash => Content::Trash { entries: None, error: None },
        NavPath::Typing { uid, .. } => unread_typing(uid, None),
        NavPath::DeviceTyping { uid, hash, .. } => unread_typing(uid, Some(hash.clone())),
        NavPath::Favorites(_) | NavPath::Application | NavPath::CloudData | NavPath::Hub { .. } => {
            Content::None
        }
    }
}

fn unread_typing(uid: &str, hash: Option<String>) -> Content {
    Content::Typing { uid: uid.to_owned(), hash, days: None, zone: String::new(), unlock: String::new() }
}

fn text(entry: &Entry, key: &str) -> String {
    entry.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn id_of(entry: &Entry) -> Option<String> {
    Some(entry.id()?.to_string_lossy().into_owned())
}

fn favorite_row(entry: &Entry) -> Option<FavoriteRow> {
    Some(FavoriteRow {
        id: id_of(entry)?,
        label: text(entry, "label"),
        date: dates::seconds(&text(entry, "savedAt")),
        link: link_of(entry),
    })
}

fn save_row(entry: &Entry) -> Option<SaveRow> {
    let version = match entry.get("vilVersion") {
        Some(Value::Number(n)) => Some(*n as u32),
        _ => None,
    };
    Some(SaveRow {
        id: id_of(entry)?,
        label: text(entry, "label"),
        date: dates::seconds(&text(entry, "savedAt")),
        version,
        link: link_of(entry),
    })
}

fn trash_row(file: SyncTrashFile) -> TrashRow {
    TrashRow {
        id: file.file_id,
        label: file.sync_unit.unwrap_or(file.original_name),
        updated: dates::minutes_of(file.updated_at),
        expires: dates::minutes_of(file.expires_at),
        restorable: file.restorable,
    }
}

async fn trash(services: &Services, before: Content) -> Content {
    let units = Arc::clone(&services.units);
    let own_hash = move || units.own_hash().map_err(|err| err.to_string());
    let env =
        TrashEnv { preflight: &services.preflight, own_hash: &own_hash, now_ms: pipette_time::now_ms() };
    match list_trash_files(&env).await {
        Ok(files) => {
            Content::Trash { entries: Some(files.into_iter().map(trash_row).collect()), error: None }
        }
        Err(err) => {
            // The files listed before stay.
            let entries = match before {
                Content::Trash { entries, .. } => entries,
                _ => None,
            };
            Content::Trash { entries, error: Some(err.to_string()) }
        }
    }
}

fn read(stores: &StoreContext, page: &NavPath) -> Content {
    match page {
        NavPath::Favorites(kind) => {
            let entries = list_favorites(stores, favorite_type(*kind)).unwrap_or_else(|err| {
                log::warn!("The favorites could not be listed: {err}");
                Vec::new()
            });
            Content::Favorites { kind: *kind, entries: entries.iter().filter_map(favorite_row).collect() }
        }
        NavPath::Keyboard { uid, .. } => {
            let entries = list_snapshots(stores, uid).unwrap_or_else(|err| {
                log::warn!("The saved layouts could not be listed: {err}");
                Vec::new()
            });
            Content::Saves { uid: uid.clone(), entries: Some(entries.iter().filter_map(save_row).collect()) }
        }
        NavPath::Application
        | NavPath::Hub { .. }
        | NavPath::CloudData
        | NavPath::Trash
        | NavPath::Typing { .. }
        | NavPath::DeviceTyping { .. } => Content::None,
    }
}

/// What `page` shows; `before` is what it showed.
pub(super) async fn content(
    services: Arc<Services>,
    stores: StoreContext,
    page: NavPath,
    before: Content,
) -> Content {
    match &page {
        NavPath::Trash => return trash(&services, before).await,
        NavPath::Typing { uid, .. } => return typing::content(services, uid.clone(), None).await,
        NavPath::DeviceTyping { uid, hash, .. } => {
            return typing::content(services, uid.clone(), Some(hash.clone())).await;
        }
        _ => {}
    }
    match tokio::task::spawn_blocking(move || read(&stores, &page)).await {
        Ok(content) => content,
        Err(err) => {
            log::error!("[data] the page could not be read: {err}");
            before
        }
    }
}
