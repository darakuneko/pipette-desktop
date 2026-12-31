// SPDX-License-Identifier: GPL-2.0-or-later
//! The requests of the Data window, and its scan of Drive. A request that
//! fails leaves everything as it was. The files the user chooses are read and
//! written off the window's thread.

use crate::state::pending_writes;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{AppContext as _, AsyncApp, Context, PathPromptOptions};
use pipette_entry_store::sanitize_filename;
use pipette_fs::write_user_file;
use pipette_hub::posts::{delete_post, patch_post};
use pipette_js_json::Value;
use pipette_keyboard_data::favorite_transfer::{
    build_favorite_export, plan_favorite_import, read_favorite_export_file,
};
use pipette_keyboard_data::file_export::{ConnectedProtocols, keymap_c_of_file, vial_gui_of_file};
use pipette_keyboard_data::load_file::{keymap_c_table_for_file, vial_gui_table_for_file};
use pipette_keyboard_data::vil_file::{VilFile, is_vil_file};
use pipette_keyboard_stores::{
    StoreContext, delete_favorite, delete_snapshot, import_favorites, list_snapshots, load_snapshot,
    read_favorites_for_export, rename_favorite,
};
use pipette_services::Services;
use pipette_sync::codec::EnvelopeCrypto;
use pipette_sync::local_data::{
    collect_export_categories, export_default_filename, export_text, import_local_data,
};
use pipette_sync::reset::targets::{KeyboardTargets, LocalResetTargets, SyncResetTargets};
use pipette_sync::scan::{SyncDataScanResult, scan_remote_data};
use pipette_sync::trash::manual::{TrashEnv, delete_trash, restore_trash};

use super::DataModel;
use super::stores::favorite_type;
use super::typing::{self, Days};
use crate::data::model::{CloudTarget, Scan};
use crate::data::{DataAnswer, DataRequest, SaveFormat};
use crate::pdf::{self, KeymapSheet};
use crate::picker::entries::EntryKind;
use crate::state::hub::layouts::LayoutPost;
use crate::state::hub::outcome;
use crate::state::hub::replace::HubLink;
use crate::state::settings_sync;

/// The protocol a favorites export is written with, and what a save that
/// names none is read with (`FALLBACK_VIAL_PROTOCOL`).
const FALLBACK_VIAL_PROTOCOL: i32 = 6;
/// The VIA protocol of a save that names none.
const FALLBACK_VIA_PROTOCOL: f64 = 12.;
const TRASH_NOT_FOUND: &str = "sync.trash.notFound";

fn scan_of(found: SyncDataScanResult) -> Scan {
    let names = found
        .keyboard_names
        .into_iter()
        .filter_map(|(uid, name)| Some((uid, name.as_str()?.to_owned())))
        .collect();
    Scan {
        keyboards: found.keyboards,
        names,
        favorites: !found.favorites.is_empty(),
        i18n_packs: found.has_i18n_data,
        theme_packs: found.has_themes_data,
        key_labels: found.key_labels,
        typing_test_texts: found.typing_test_texts,
        typing_keyboards: found.typing_keyboards,
        undecryptable: found
            .undecryptable
            .into_iter()
            .map(|file| (file.file_id, file.sync_unit.unwrap_or(file.file_name)))
            .collect(),
    }
}

/// What Drive holds; `None` when it could not be looked at.
pub(super) async fn scan(services: Arc<Services>) -> Option<Scan> {
    let own_hash = services.units.own_hash().ok();
    let found =
        scan_remote_data(&services.preflight, &EnvelopeCrypto, &services.stores, own_hash.as_deref()).await;
    match found {
        Ok(found) => Some(scan_of(found)),
        Err(err) => {
            log::warn!("[sync] Drive could not be looked at: {err}");
            None
        }
    }
}

fn now_ms() -> i64 {
    pipette_time::now_ms()
}

/// Where a file dialog starts.
fn start_dir() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// Asks for a file to open; `None` when none was chosen.
async fn choose(cx: &mut AsyncApp) -> Result<Option<PathBuf>, String> {
    let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
    match cx.update(|cx| cx.prompt_for_paths(options)).await {
        Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
        Ok(Err(err)) => Err(err.to_string()),
        Err(err) => Err(err.to_string()),
    }
}

/// Asks where to save `content` as `name` and writes it there. A dialog
/// closed without a path writes nothing.
async fn save_as(cx: &mut AsyncApp, name: String, content: Vec<u8>) -> Result<(), String> {
    let writes = cx.update(|cx| pending_writes(cx));
    let chosen = cx.update(|cx| cx.prompt_for_new_path(&start_dir(), Some(&name)));
    match chosen.await {
        // The dialog has asked before a file that exists is taken.
        Ok(Ok(Some(path))) => writes
            .spawn(cx.background_executor(), async move { write_user_file(&path, &content) })
            .await
            .map_err(|err| err.to_string()),
        Ok(Ok(None)) => Ok(()),
        Ok(Err(err)) => Err(err.to_string()),
        Err(err) => Err(err.to_string()),
    }
}

/// Makes a file with `build` and saves it where the user chooses.
fn export(
    model: &mut DataModel,
    origin: u64,
    number: u64,
    build: impl FnOnce(&StoreContext) -> Result<(String, Vec<u8>), String> + Send + 'static,
    cx: &mut Context<DataModel>,
) {
    let stores = model.stores.clone();
    cx.spawn(async move |this, cx| {
        let built = cx.background_spawn(async move { build(&stores) }).await;
        let written = match built {
            Ok((name, content)) => save_as(cx, name, content).await,
            Err(err) => Err(err),
        };
        if let Err(err) = &written {
            log::warn!("[data] the file could not be written: {err}");
        }
        let _ = this.update(cx, |this, cx| {
            this.answer(origin, number, DataAnswer::Done(written.map_err(Some)), cx);
        });
    })
    .detach();
}

fn favorites_file(
    stores: &StoreContext,
    kind: EntryKind,
    id: Option<&str>,
) -> Result<(String, Vec<u8>), String> {
    let ty = favorite_type(kind);
    let bodies = read_favorites_for_export(stores, ty, id).map_err(|err| err.to_string())?;
    let file = build_favorite_export(ty, f64::from(FALLBACK_VIAL_PROTOCOL), &bodies, id.is_some(), now_ms())
        .map_err(|err| err.to_string())?;
    Ok((file.default_filename, file.content.into_bytes()))
}

fn save_file(
    stores: &StoreContext,
    uid: &str,
    id: &str,
    format: SaveFormat,
    device: &str,
) -> Result<(String, Vec<u8>), String> {
    let text = load_snapshot(stores, uid, id).map_err(|err| err.to_string())?;
    let value = pipette_js_json::parse(&text).map_err(|err| err.to_string())?;
    if !is_vil_file(&value) {
        return Err("not a saved layout".to_owned());
    }
    let file = VilFile::from_value(value).map_err(|err| err.to_string())?;
    let definition: Option<&Value> = None;
    let name = |suffix: &str| format!("{}{suffix}", sanitize_filename(device));
    match format {
        SaveFormat::Vil => {
            let table = vial_gui_table_for_file(&file, definition, FALLBACK_VIAL_PROTOCOL)
                .map_err(|err| err.to_string())?;
            let connected = ConnectedProtocols {
                vial_protocol: f64::from(FALLBACK_VIAL_PROTOCOL),
                via_protocol: FALLBACK_VIA_PROTOCOL,
            };
            let content =
                vial_gui_of_file(&file, definition, connected, &table).map_err(|e| e.to_string())?;
            Ok((name(".vil"), content.into_bytes()))
        }
        SaveFormat::KeymapC => {
            let table = keymap_c_table_for_file(&file, definition, FALLBACK_VIAL_PROTOCOL)
                .map_err(|err| err.to_string())?;
            let content = keymap_c_of_file(&file, definition, &table).map_err(|err| err.to_string())?;
            Ok((name("_keymap.c"), content.into_bytes()))
        }
        SaveFormat::Pdf => {
            // Only a save that holds its own definition can be drawn.
            let sheet = KeymapSheet::of_file(&file, definition, FALLBACK_VIAL_PROTOCOL, device)
                .map_err(|err| err.to_string())?;
            Ok((name(".pdf"), pdf::keymap(&sheet, &pdf::stamp_now()).to_bytes()))
        }
    }
}

/// The Hub post of the save `id` of the keyboard `uid`, named `device`; only
/// a save that holds its own definition has one.
pub(super) fn layout_post(
    stores: &StoreContext,
    uid: &str,
    id: &str,
    device: &str,
) -> Result<LayoutPost, String> {
    let entries = list_snapshots(stores, uid).map_err(|err| err.to_string())?;
    let entry = entries.iter().find(|e| e.id().is_some_and(|have| have.to_string_lossy() == id));
    let label = entry.and_then(|e| e.get("label")).and_then(Value::as_str).unwrap_or_default();
    let text = load_snapshot(stores, uid, id).map_err(|err| err.to_string())?;
    let value = pipette_js_json::parse(&text).map_err(|err| err.to_string())?;
    let file = VilFile::from_value(value).map_err(|err| err.to_string())?;
    if file.is_v1() || file.definition().is_none() {
        return Err("the save has no definition of its own".to_owned());
    }
    let written = |format| {
        let (_, bytes) = save_file(stores, uid, id, format, device)?;
        String::from_utf8(bytes).map_err(|err| err.to_string())
    };
    let (vil, keymap_c) = (written(SaveFormat::Vil)?, written(SaveFormat::KeymapC)?);
    let sheet =
        KeymapSheet::of_file(&file, None, FALLBACK_VIAL_PROTOCOL, device).map_err(|err| err.to_string())?;
    LayoutPost::new(&file, vil, keymap_c, &sheet, label, device)
}

/// Why no favorites came in.
enum Failed {
    Dialog(String),
    File(String),
}

/// The favorites of an export file, saved; what was saved before a failure
/// stays.
fn import_from(stores: &StoreContext, path: &PathBuf) -> Result<(usize, usize), String> {
    let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
    let file = read_favorite_export_file(&String::from_utf8_lossy(&bytes)).map_err(|e| e.to_string())?;
    let plan = plan_favorite_import(&file);
    let (mut imported, mut skipped) = (0, plan.skipped);
    for batch in plan.batches {
        let counts = import_favorites(stores, batch.ty, &batch.entries).map_err(|err| err.to_string())?;
        imported += counts.imported;
        skipped += counts.skipped;
    }
    match plan.failure {
        Some(err) => Err(err.to_string()),
        None => Ok((imported, skipped)),
    }
}

fn import_favorites_file(model: &mut DataModel, origin: u64, number: u64, cx: &mut Context<DataModel>) {
    let stores = model.stores.clone();
    let writes = pending_writes(cx);
    cx.spawn(async move |this, cx| {
        let result = match choose(cx).await {
            Ok(Some(path)) => {
                let import =
                    writes.spawn(cx.background_executor(), async move { import_from(&stores, &path) });
                import.await.map(Some).map_err(Failed::File)
            }
            Ok(None) => Ok(None),
            Err(err) => Err(Failed::Dialog(err)),
        };
        let answer = match result {
            Ok(imported) => DataAnswer::Imported(imported),
            Err(Failed::Dialog(err)) => {
                log::warn!("[data] no file could be asked for: {err}");
                DataAnswer::Done(Err(None))
            }
            Err(Failed::File(err)) => {
                log::warn!("[data] the favorites could not be imported: {err}");
                DataAnswer::Imported(Some((0, 0)))
            }
        };
        let _ = this.update(cx, |this, cx| this.answer(origin, number, answer, cx));
    })
    .detach();
}

fn import_app_data(stores: &StoreContext, path: &PathBuf) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
    let file = pipette_js_json::parse(&String::from_utf8_lossy(&bytes)).map_err(|err| err.to_string())?;
    let units = import_local_data(stores, &file).map_err(|err| err.to_string())?;
    for unit in units {
        stores.notify(&unit);
    }
    Ok(())
}

fn import_data(model: &mut DataModel, origin: u64, number: u64, cx: &mut Context<DataModel>) {
    let stores = model.stores.clone();
    let writes = pending_writes(cx);
    cx.spawn(async move |this, cx| {
        let result = match choose(cx).await {
            Ok(Some(path)) => {
                let import =
                    writes.spawn(cx.background_executor(), async move { import_app_data(&stores, &path) });
                Some(import.await)
            }
            Ok(None) => None,
            Err(err) => Some(Err(err)),
        };
        let _ = this.update(cx, |this, cx| {
            this.answer(origin, number, DataAnswer::DataImported(result), cx);
        });
    })
    .detach();
}

fn export_data(model: &mut DataModel, origin: u64, number: u64, cx: &mut Context<DataModel>) {
    export(
        model,
        origin,
        number,
        |stores| {
            let categories = collect_export_categories(stores).map_err(|err| err.to_string())?;
            Ok((export_default_filename(now_ms()), export_text(categories, now_ms()).into_bytes()))
        },
        cx,
    );
}

fn cloud_reset(target: CloudTarget) -> SyncResetTargets {
    SyncResetTargets {
        keyboards: KeyboardTargets::None,
        favorites: target == CloudTarget::Favorites,
        i18n_packs: target == CloudTarget::I18nPacks,
        theme_packs: target == CloudTarget::ThemePacks,
        key_labels: target == CloudTarget::KeyLabels,
        typing_test_texts: target == CloudTarget::TypingTestTexts,
    }
}

/// A change of this machine's stores.
fn store_change(
    model: &mut DataModel,
    origin: u64,
    number: u64,
    change: impl FnOnce(&StoreContext) -> Result<(), String> + Send + 'static,
    cx: &mut Context<DataModel>,
) {
    store_change_then(model, origin, number, change, |_| {}, cx);
}

/// [`store_change`], with `after` run when the change was made.
fn store_change_then(
    model: &mut DataModel,
    origin: u64,
    number: u64,
    change: impl FnOnce(&StoreContext) -> Result<(), String> + Send + 'static,
    after: impl FnOnce(&mut Context<DataModel>) + 'static,
    cx: &mut Context<DataModel>,
) {
    let stores = model.stores.clone();
    let changed = pending_writes(cx)
        .spawn_on(&model.services, async move { tokio::task::spawn_blocking(move || change(&stores)).await });
    let work = async move {
        match changed.await.and_then(|changed| changed) {
            Ok(result) => result,
            Err(err) => Err(err.to_string()),
        }
    };
    model.run(cx, work, move |this, result, cx| {
        match &result {
            Ok(()) => after(cx),
            Err(err) => log::warn!("[data] the change could not be made: {err}"),
        }
        this.answer(origin, number, DataAnswer::Done(result.map_err(|_| None)), cx);
    });
}

/// A change of one of the account's posts, after which they are asked for
/// again.
fn post_change<T: Send + 'static>(
    model: &mut DataModel,
    origin: u64,
    number: u64,
    change: impl Future<Output = Result<T, String>> + Send + 'static,
    cx: &mut Context<DataModel>,
) {
    model.run(cx, change, move |this, result, cx| {
        let answer = match result {
            Ok(_) => {
                this.hub().clone().update(cx, |hub, cx| hub.refresh_posts(cx));
                Ok(())
            }
            Err(err) => {
                log::warn!("[hub] the post could not be changed: {err}");
                Err(Some(err))
            }
        };
        DataModel::tell(origin, number, DataAnswer::Done(answer), cx);
    });
}

/// A change the sync services make, here or on Drive; its failure is shown.
fn service_change(
    model: &mut DataModel,
    origin: u64,
    number: u64,
    change: impl Future<Output = Result<(), String>> + Send + 'static,
    cx: &mut Context<DataModel>,
) {
    model.run(cx, change, move |this, result, cx| {
        this.answer(origin, number, DataAnswer::Done(result.map_err(Some)), cx);
    });
}

async fn trash_change(services: Arc<Services>, id: String, restore: bool) -> Result<(), String> {
    let units = Arc::clone(&services.units);
    let own_hash = move || units.own_hash().map_err(|err| err.to_string());
    let env = TrashEnv { preflight: &services.preflight, own_hash: &own_hash, now_ms: now_ms() };
    if restore {
        return restore_trash(&env, &id).await.map_err(|err| err.to_string());
    }
    let done = delete_trash(&env, std::slice::from_ref(&id)).await.map_err(|err| err.to_string())?;
    // A file that is no longer in the Trash is left alone.
    if done.skipped.contains(&id) { Err(TRASH_NOT_FOUND.to_owned()) } else { Ok(()) }
}

fn reset_app_settings(model: &mut DataModel, origin: u64, number: u64, cx: &mut Context<DataModel>) {
    let resets = Arc::clone(&model.services.resets);
    let work = async move {
        let targets = LocalResetTargets {
            keyboards: false,
            favorites: false,
            app_settings: true,
            i18n_packs: false,
            theme_packs: false,
        };
        resets.reset_local_targets(&targets).await.map_err(|err| err.to_string())
    };
    model.run(cx, work, move |this, result, cx| {
        // The reset signed the account out; a refused one did nothing.
        if result.is_ok() {
            let sync = settings_sync::model(cx);
            sync.update(cx, |sync, cx| sync.reset_after_app_settings(cx));
        }
        this.answer(origin, number, DataAnswer::Done(result.map_err(Some)), cx);
    });
}

/// A delete of typing records. A refused one changes nothing.
fn delete_typing(
    model: &mut DataModel,
    (origin, number): (u64, u64),
    (uid, hash): (String, Option<String>),
    days: Days,
    cx: &mut Context<DataModel>,
) {
    // Taken at the press that confirmed, before any wait.
    let cutoff = model.services.analytics.now_ms();
    let work = typing::delete(Arc::clone(&model.services), uid, hash, days, cutoff);
    model.run(cx, work, move |this, result, cx| match result {
        Ok(()) => {
            this.refresh_typing(cx);
            this.answer(origin, number, DataAnswer::Done(Ok(())), cx);
        }
        Err(err) => DataModel::tell(origin, number, DataAnswer::Done(Err(Some(err))), cx),
    });
}

/// Does `request`, the `number`th of the window `origin`, and answers it.
pub(super) fn run(
    model: &mut DataModel,
    origin: u64,
    number: u64,
    request: DataRequest,
    cx: &mut Context<DataModel>,
) {
    match request {
        DataRequest::RenameFavorite { kind, id, label } => {
            // A public post takes the name with its favorite.
            let post = match model.favorite_link(&id) {
                Some(HubLink::Public(post)) => Some((model.hub().clone(), post.clone())),
                _ => None,
            };
            let (renamed, to) = (id.clone(), label.clone());
            let change = move |stores: &StoreContext| {
                rename_favorite(stores, favorite_type(kind), &renamed, &to).map_err(|err| err.to_string())
            };
            let after = move |cx: &mut Context<DataModel>| {
                if let Some((hub, post)) = post {
                    hub.update(cx, |hub, cx| hub.rename_favorite_post(&id, &post, &label, cx));
                }
            };
            store_change_then(model, origin, number, change, after, cx);
        }
        DataRequest::RenamePost { post, title } => {
            let hub = model.hub().read(cx).hub();
            let work = async move { outcome(patch_post(hub.token(), Some(&post), Some(&title)).await) };
            post_change(model, origin, number, work, cx);
        }
        DataRequest::DeletePost(post) => {
            let hub = model.hub().read(cx).hub();
            let work = async move { outcome(delete_post(hub.token(), Some(&post)).await) };
            post_change(model, origin, number, work, cx);
        }
        DataRequest::DeleteFavorite { kind, id } => {
            let change = move |stores: &StoreContext| {
                delete_favorite(stores, favorite_type(kind), &id).map_err(|err| err.to_string())
            };
            store_change(model, origin, number, change, cx);
        }
        DataRequest::DeleteSave { uid, id } => {
            let change = move |stores: &StoreContext| {
                delete_snapshot(stores, &uid, &id).map_err(|err| err.to_string())
            };
            store_change(model, origin, number, change, cx);
        }
        DataRequest::ExportFavorite { kind, id } => {
            export(model, origin, number, move |stores| favorites_file(stores, kind, Some(&id)), cx);
        }
        DataRequest::ExportFavorites(kind) => {
            export(model, origin, number, move |stores| favorites_file(stores, kind, None), cx);
        }
        DataRequest::ImportFavorites(_) => import_favorites_file(model, origin, number, cx),
        DataRequest::ExportSave { uid, id, format } => {
            let name = model.stored().iter().find(|keyboard| keyboard.uid == uid);
            let device = name.map_or_else(|| uid.clone(), |keyboard| keyboard.name.clone());
            export(model, origin, number, move |stores| save_file(stores, &uid, &id, format, &device), cx);
        }
        DataRequest::DeleteKeyboard(uid) => {
            let resets = Arc::clone(&model.services.resets);
            let change = async move { resets.reset_keyboard_data(&uid).await.map_err(|err| err.to_string()) };
            service_change(model, origin, number, change, cx);
        }
        DataRequest::ResetCloud(target) => {
            let resets = Arc::clone(&model.services.resets);
            let targets = cloud_reset(target);
            let change =
                async move { resets.reset_sync_targets(&targets).await.map_err(|err| err.to_string()) };
            service_change(model, origin, number, change, cx);
        }
        DataRequest::DeleteCloudFile(id) => {
            let resets = Arc::clone(&model.services.resets);
            let change = async move {
                resets.delete_files(std::slice::from_ref(&id)).await.map_err(|err| err.to_string())
            };
            service_change(model, origin, number, change, cx);
        }
        DataRequest::RestoreTrash(id) => {
            let change = trash_change(Arc::clone(&model.services), id, true);
            service_change(model, origin, number, change, cx);
        }
        DataRequest::DeleteTrash(id) => {
            let change = trash_change(Arc::clone(&model.services), id, false);
            service_change(model, origin, number, change, cx);
        }
        DataRequest::ImportData => import_data(model, origin, number, cx),
        DataRequest::ExportData => export_data(model, origin, number, cx),
        DataRequest::ResetAppSettings => reset_app_settings(model, origin, number, cx),
        DataRequest::DeleteTypingDays { uid, hash, dates } => {
            delete_typing(model, (origin, number), (uid, hash), Days::Chosen(dates), cx);
        }
        DataRequest::DeleteAllTyping { uid, hash } => {
            delete_typing(model, (origin, number), (uid, hash), Days::All, cx);
        }
        DataRequest::ExportTyping { uid, dates } => {
            typing::export(model, (origin, number), uid, dates, cx);
        }
        DataRequest::ImportTyping => typing::import(model, (origin, number), cx),
    }
}
