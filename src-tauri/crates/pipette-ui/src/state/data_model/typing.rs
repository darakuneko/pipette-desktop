// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing records of the Data window: the keyboards typed on, the days of
//! this computer and of the other devices, their deletion, export and import
//! (TypingAnalyticsContent.tsx and the typing branches of useDataNavTree.ts).

use crate::state::pending_writes;
use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{Context, PathPromptOptions};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use pipette_services::Services;
use pipette_stats::LocalZone;
use pipette_typing_analytics::device_delete::DeviceDays;
use pipette_typing_analytics::import_export::{CloudHasFile, export_typing_data_for_keyboard};
use pipette_typing_analytics::jsonl::paths::list_device_days;
use pipette_typing_analytics::reset_lock::{DELETE_BUSY_MESSAGE, IMPORT_BUSY_MESSAGE};
use pipette_typing_analytics::{DeleteScope, ResetKeyboards};
use pipette_typing_analytics_db::ScopeFilters;

use super::DataModel;
use crate::data::model::{Keyboard, zone_label};
use crate::data::{Content, DataAnswer, DayRow, TypingImport};

/// The keyboards with typing records here.
pub(super) async fn keyboards(services: Arc<Services>) -> Vec<Keyboard> {
    let listed = async {
        let ready = services.analytics.ready().await.map_err(|err| err.to_string())?;
        let rows = ready.db.call(|db| db.keyboards_with_typing_data()).await;
        rows.map_err(|err| err.to_string())?.map_err(|err| err.to_string())
    };
    match listed.await {
        Ok(rows) => rows
            .into_iter()
            .map(|row| {
                let name = Some(row.product_name).filter(|name| !name.is_empty());
                Keyboard { name: name.unwrap_or_else(|| row.uid.clone()), uid: row.uid }
            })
            .collect(),
        Err(err) => {
            log::warn!("[data] the typing records could not be listed: {err}");
            Vec::new()
        }
    }
}

/// The other devices with days of `uid`, in the cache or on Drive; none when
/// either could not be read.
pub(super) async fn devices(services: Arc<Services>, uid: String) -> Vec<String> {
    let cached = async {
        let ready = services.analytics.ready().await.map_err(|err| err.to_string())?;
        let (own, keyboard) = (ready.machine_hash.clone(), uid.clone());
        let rows = ready.db.call(move |db| db.remote_device_infos(&keyboard, &own)).await;
        rows.map_err(|err| err.to_string())?.map_err(|err| err.to_string())
    };
    let cloud =
        async { services.remote_typing.list_remote_typing_hashes(&uid).await.map_err(|err| err.to_string()) };
    match tokio::join!(cached, cloud) {
        (Ok(cached), Ok(cloud)) => {
            let hashes: BTreeSet<String> =
                cached.into_iter().map(|device| device.machine_hash).chain(cloud).collect();
            hashes.into_iter().collect()
        }
        (cached, cloud) => {
            for err in [cached.err(), cloud.err()].into_iter().flatten() {
                log::warn!("[data] the devices could not be listed: {err}");
            }
            Vec::new()
        }
    }
}

/// Downloads the days Drive holds of a device that are not here. Both lists
/// are of UTC days. A failure leaves what is here to be listed.
async fn fetch_missing_days(services: &Services, uid: &str, hash: &str) {
    let cloud = match services.remote_typing.list_remote_typing_days(uid, hash).await {
        Ok(cloud) => cloud,
        Err(err) => {
            log::warn!("[data] the days on Drive could not be listed: {err}");
            return;
        }
    };
    let user_data = services.analytics.user_data().to_path_buf();
    let (keyboard, device) = (uid.to_owned(), hash.to_owned());
    let listed = tokio::task::spawn_blocking(move || list_device_days(&user_data, &keyboard, &device)).await;
    let local: HashSet<String> = listed.unwrap_or_default().into_iter().collect();
    for day in cloud.iter().filter(|day| !local.contains(*day)) {
        if let Err(err) = services.remote_typing.fetch_remote_typing_day(uid, hash, day).await {
            log::warn!("[data] a day could not be downloaded: {err}");
            return;
        }
    }
}

/// The local days of this computer's records, or of the device `hash`'s,
/// newest first.
async fn days(services: &Services, uid: &str, hash: Option<&str>) -> Result<Vec<DayRow>, String> {
    let ready = services.analytics.ready().await.map_err(|err| err.to_string())?;
    let hash = hash.map_or_else(|| ready.machine_hash.clone(), str::to_owned);
    let uid = uid.to_owned();
    let rows = ready.db.call(move |db| db.daily_summaries(&uid, Some(&hash), &ScopeFilters::default())).await;
    let rows = rows.map_err(|err| err.to_string())?.map_err(|err| err.to_string())?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            Some(DayRow { date: row.date?, keystrokes: row.keystrokes, active_ms: row.active_ms })
        })
        .collect())
}

/// The time zone at the start of the newest listed day, or now.
fn zone_of(days: &[DayRow]) -> String {
    let zone = TimeZone::system();
    let start = days.first().and_then(|day| {
        let mut parts = day.date.split('-').map(str::parse::<i64>);
        let (year, month, day) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
        pipette_time::local_date_ms(year, month - 1, day)
    });
    let at = Timestamp::from_millisecond(start.unwrap_or_else(pipette_time::now_ms)).unwrap_or_default();
    zone_label(zone.iana_name(), zone.to_offset(at).seconds() / 60)
}

/// The next UTC midnight in local time, when today's day can be imported:
/// `MM/DD, hh:mm AM`.
fn unlock_label(now_ms: i64) -> String {
    const DAY_MS: i64 = 86_400_000;
    let next = (now_ms.div_euclid(DAY_MS) + 1) * DAY_MS;
    let Some(parts) = LocalZone::system().parts(next as f64) else { return String::new() };
    let half = if parts.hour < 12 { "AM" } else { "PM" };
    let hour = match parts.hour % 12 {
        0 => 12,
        hour => hour,
    };
    format!("{:02}/{:02}, {hour:02}:{:02} {half}", parts.month, parts.day, parts.minute)
}

/// A page of typing days.
pub(super) async fn content(services: Arc<Services>, uid: String, hash: Option<String>) -> Content {
    if let Some(hash) = &hash {
        fetch_missing_days(&services, &uid, hash).await;
    }
    let days = days(&services, &uid, hash.as_deref()).await.unwrap_or_else(|err| {
        log::warn!("[data] the typing days could not be read: {err}");
        Vec::new()
    });
    let zone = zone_of(&days);
    let unlock = unlock_label(pipette_time::now_ms());
    Content::Typing { uid, hash, days: Some(days), zone, unlock }
}

/// Which days a delete takes.
pub(super) enum Days {
    Chosen(Vec<String>),
    All,
}

/// Deletes days of this computer, or hides those of the device `hash`,
/// holding the sync lock. What is typed after `cutoff`, the time of the
/// confirmation, stays.
pub(super) async fn delete(
    services: Arc<Services>,
    uid: String,
    hash: Option<String>,
    days: Days,
    cutoff: i64,
) -> Result<(), String> {
    let ops = Arc::clone(&services.data_ops);
    let keyboards = ResetKeyboards::Uids(vec![uid.clone()]);
    let work = async move {
        let done = match (hash, days) {
            (None, Days::Chosen(dates)) => ops.delete_local_days(&uid, &dates, cutoff).await.map(drop),
            (None, Days::All) => ops.delete_all_for_keyboard(&uid, cutoff, DeleteScope::Own).await.map(drop),
            (Some(hash), days) => {
                let days = match days {
                    Days::Chosen(dates) => DeviceDays::Local(dates),
                    Days::All => DeviceDays::All,
                };
                ops.delete_device_data(&uid, &hash, days, cutoff).await
            }
        };
        done.map_err(|err| err.to_string())
    };
    services
        .sync_runtime
        .with_reset_lock_when_free(&keyboards, DELETE_BUSY_MESSAGE, work)
        .await
        .map_err(|busy| busy.to_string())?
}

/// Copies the days `dates` of this computer's records into `destination`.
async fn export_days(
    services: &Services,
    uid: String,
    dates: Vec<String>,
    destination: PathBuf,
) -> Result<u64, String> {
    let analytics = Arc::clone(&services.analytics);
    let written = tokio::task::spawn_blocking(move || {
        let hash = analytics.machine_hash().map_err(|err| err.to_string())?;
        let days: HashSet<String> = dates.into_iter().collect();
        export_typing_data_for_keyboard(analytics.user_data(), &uid, &hash, &destination, &days)
            .map_err(|err| err.to_string())
    });
    written.await.map_err(|err| err.to_string())?
}

/// Whether Drive holds the data file of an export file's name (`<unit>.jsonl`
/// there, `<unit>.enc` on Drive).
fn cloud_has_file(names: Option<HashSet<String>>) -> Option<CloudHasFile> {
    let names = names?;
    Some(Arc::new(move |name: &str| {
        let drive_name =
            name.strip_suffix(".jsonl").map_or_else(|| name.to_owned(), |unit| format!("{unit}.enc"));
        names.contains(&drive_name)
    }))
}

/// Imports the day files `paths`. Drive is listed once for all of them, so a
/// file whose day this computer has uploaded and removed is still taken; a
/// failed listing fails the import.
async fn import_files(services: Arc<Services>, paths: Vec<PathBuf>) -> Result<TypingImport, String> {
    let ops = Arc::clone(&services.data_ops);
    let remote = Arc::clone(&services.remote_typing);
    let import = async move {
        let names = remote.remote_data_file_names().await.map_err(|err| err.to_string())?;
        let done = ops.import_typing_files(paths, cloud_has_file(names)).await;
        done.map_err(|err| err.to_string())
    };
    let done = services
        .sync_runtime
        .with_reset_lock_when_free(&ResetKeyboards::All, IMPORT_BUSY_MESSAGE, import)
        .await
        .map_err(|busy| busy.to_string())??;
    Ok(TypingImport {
        imported: done.imported,
        rejected: done.rejections.iter().map(|(_, reason)| reason.as_str().to_owned()).collect(),
    })
}

/// Asks for a folder and exports into it.
pub(super) fn export(
    model: &mut DataModel,
    (origin, number): (u64, u64),
    uid: String,
    dates: Vec<String>,
    cx: &mut Context<DataModel>,
) {
    let services = Arc::clone(&model.services);
    let writes = pending_writes(cx);
    let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
    let chosen = cx.prompt_for_paths(options);
    cx.spawn(async move |this, cx| {
        let answer = match chosen.await {
            Ok(Ok(paths)) => match paths.and_then(|paths| paths.into_iter().next()) {
                None => DataAnswer::TypingExported(None),
                Some(destination) => {
                    let running = services.spawn(writes.track({
                        let services = Arc::clone(&services);
                        async move { export_days(&services, uid, dates, destination).await }
                    }));
                    match running.await.map_err(|err| err.to_string()) {
                        Ok(Ok(written)) => DataAnswer::TypingExported(Some(written)),
                        Ok(Err(err)) | Err(err) => DataAnswer::Done(Err(Some(err))),
                    }
                }
            },
            Ok(Err(err)) => DataAnswer::Done(Err(Some(err.to_string()))),
            Err(err) => DataAnswer::Done(Err(Some(err.to_string()))),
        };
        let _ = this.update(cx, |_, cx| DataModel::tell(origin, number, answer, cx));
    })
    .detach();
}

/// Asks for day files and imports them.
pub(super) fn import(model: &mut DataModel, (origin, number): (u64, u64), cx: &mut Context<DataModel>) {
    let services = Arc::clone(&model.services);
    let writes = pending_writes(cx);
    let options = PathPromptOptions { files: true, directories: false, multiple: true, prompt: None };
    let chosen = cx.prompt_for_paths(options);
    cx.spawn(async move |this, cx| {
        let paths = match chosen.await {
            Ok(Ok(paths)) => Ok(paths.unwrap_or_default()),
            Ok(Err(err)) => Err(err.to_string()),
            Err(err) => Err(err.to_string()),
        };
        let result = match paths {
            Ok(paths) if paths.is_empty() => None,
            Ok(paths) => {
                let import = writes.track(import_files(Arc::clone(&services), paths));
                let running = services.spawn(import);
                Some(running.await.map_err(|err| err.to_string()).and_then(|done| done))
            }
            Err(err) => Some(Err(err)),
        };
        let written = matches!(&result, Some(Ok(done)) if done.imported > 0);
        let answer = DataAnswer::TypingImported(result);
        let _ = this.update(cx, |this, cx| {
            // Only an import that wrote changes what is listed.
            if written {
                this.refresh_typing(cx);
                this.answer(origin, number, answer, cx);
            } else {
                DataModel::tell(origin, number, answer, cx);
            }
        });
    })
    .detach();
}
