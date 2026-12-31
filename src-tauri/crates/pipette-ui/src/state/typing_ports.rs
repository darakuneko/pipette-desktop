// SPDX-License-Identifier: GPL-2.0-or-later
//! What the typing test screen is given in the app: the session and the
//! services behind its ports.
//!
//! Everything a run leaves is handed to the session's queue of the keyboard's
//! file writes, in the order it comes. The quit waits for that queue, so what
//! was handed over before the quit began is written by its deadline.

use crate::state::PendingWrites;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::App;
use pipette_js_json::{JsString, Object, Value};
use pipette_keyboard_data::{DevicePrefsDefaults, validate_ipc_prefs};
use pipette_keyboard_stores::{StoreContext, typing_text_response};
use pipette_services::Services;
use pipette_session::{AnalyzeUpdate, SessionHandle, SettingsChange};
use pipette_typing_analytics::Recorder;
use pipette_typing_analytics::queries::{Context, Query};
use pipette_typing_test::config::MAX_TYPING_TEST_RESULTS;
use pipette_typing_test::heatmap::{HeatmapCell, HeatmapCells};
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::RunKeystrokeLog;

use super::app_state;
use crate::typing_test::{Answer, SystemEntropy, TypingPorts, TypingServices, TypingStore};

/// The app config key of the recording consent, which a run log needs.
pub(crate) const CONSENT_KEY: &str = "typingRecordingConsentAccepted";

/// The ports of a screen on the open keyboard.
pub(crate) fn ports(cx: &App) -> TypingPorts {
    let state = app_state(cx);
    let backend = state.backend();
    let session = state.session.read(cx).handle().clone();
    let services = Arc::clone(&backend.services);
    let store = SessionStore {
        session: session.clone(),
        stores: services.stores.clone(),
        config: Arc::clone(&backend.config),
    };
    let clock = session.clock();
    TypingPorts {
        store: Arc::new(store),
        settings: Arc::new(session.clone()),
        services: Arc::new(AppServices { services, writes: backend.writes().clone() }),
        recorder: backend.recorder(),
        clock,
        entropy: Box::new(SystemEntropy::default()),
        session: Some(session),
    }
}

struct SessionStore {
    session: SessionHandle,
    stores: StoreContext,
    config: Arc<pipette_app_config::AppConfigStore>,
}

/// The date of a stored result.
fn date_of(result: &Value) -> Option<&str> {
    result.as_object().and_then(|result| result.get("date")).and_then(Value::as_str)
}

impl SessionStore {
    fn patch(&self, uid: &str, key: &str, value: Value) {
        let mut fields = Object::new();
        fields.insert(key, value);
        // The session logs a write that fails.
        drop(self.session.patch_settings(uid, fields));
    }

    /// Changes the stored results of `uid`. `change` runs on what is shown
    /// and again on the file, so it must give the same list from the same.
    fn results(&self, uid: &str, change: impl Fn(&mut Vec<Value>) + Send + Sync + 'static) {
        let update = AnalyzeUpdate::new(move |stored| {
            let mut results = match stored {
                Some(Value::Array(results)) => results.clone(),
                _ => Vec::new(),
            };
            change(&mut results);
            Some(Value::Array(results))
        });
        let change = SettingsChange::Field { key: "typingTestResults", update };
        drop(self.session.change_settings(uid, change));
    }
}

impl TypingStore for SessionStore {
    fn save_result(&self, uid: &str, result: &TypingTestResult) {
        let value = result.to_value();
        let date = result.date().to_owned();
        self.results(uid, move |results| {
            results.retain(|r| date_of(r) != Some(date.as_str()));
            results.insert(0, value.clone());
            results.truncate(MAX_TYPING_TEST_RESULTS);
        });
    }

    fn rename_result(&self, uid: &str, date: &str, name: &str) {
        let (date, name) = (date.to_owned(), name.to_owned());
        self.results(uid, move |results| {
            for result in results.iter_mut().filter(|r| date_of(r) == Some(date.as_str())) {
                if let Value::Object(result) = result {
                    if name.is_empty() {
                        result.remove("name");
                    } else {
                        result.insert("name", Value::from(name.as_str()));
                    }
                }
            }
        });
    }

    fn delete_result(&self, uid: &str, date: &str) {
        let date = date.to_owned();
        self.results(uid, move |results| results.retain(|r| date_of(r) != Some(date.as_str())));
    }

    fn save_run_log(&self, uid: &str, log: &RunKeystrokeLog) {
        let value = log.to_value();
        let stores = self.stores.clone();
        let config = Arc::clone(&self.config);
        let owned = uid.to_owned();
        drop(self.session.store_write(uid.to_owned(), move || {
            let consent = matches!(config.get(CONSENT_KEY), Ok(Some(Value::Bool(true))));
            if let Err(err) = pipette_keyboard_stores::save_run_log(&stores, &owned, Some(&value), consent) {
                log::warn!("[typing-test] a run log of {owned} could not be saved: {err}");
            }
        }));
    }

    fn save_memory(&self, uid: &str, memory: &TypingTestMemory) {
        self.patch(uid, "typingTestMemory", memory.to_value());
    }

    fn clear_memory(&self, uid: &str) {
        self.patch(uid, "typingTestMemory", Value::Null);
    }
}

struct AppServices {
    services: Arc<Services>,
    writes: PendingWrites,
}

fn parsed(text: &str) -> Value {
    pipette_js_json::parse(text).unwrap_or(Value::Null)
}

impl AppServices {
    /// Runs `work` on the services' runtime; `lost` answers when it could
    /// not run to its end.
    fn run<T: Send + 'static>(&self, work: impl Future<Output = T> + Send + 'static, lost: T) -> Answer<T> {
        let task = self.services.spawn(work);
        Box::pin(async move { task.await.unwrap_or(lost) })
    }

    /// Runs file work off the runtime's own threads.
    fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Services) -> T + Send + 'static,
        lost: impl FnOnce() -> T + Send + 'static,
    ) -> Answer<T> {
        let services = Arc::clone(&self.services);
        let task =
            self.services.spawn(async move { tokio::task::spawn_blocking(move || work(&services)).await });
        Box::pin(async move {
            match task.await {
                Ok(Ok(value)) => value,
                _ => lost(),
            }
        })
    }

    /// The answer of an operation of the text store, as its JSON object.
    fn text_answer(
        &self,
        work: impl FnOnce(&Services) -> Result<Option<Value>, pipette_keyboard_stores::TypingTextError>
        + Send
        + 'static,
    ) -> Answer<Value> {
        self.blocking(move |services| parsed(&typing_text_response(work(services))), || Value::Null)
    }
}

/// The product names the typing analytics recorded, by keyboard.
async fn recorded_names(services: &Services) -> Vec<(String, String)> {
    let Ok(ready) = services.analytics.ready().await else { return Vec::new() };
    let user_data = services.analytics.user_data().to_path_buf();
    let own_hash = ready.machine_hash.clone();
    let answer = ready
        .db
        .call(move |db| {
            let context = Context {
                db,
                user_data: &user_data,
                own_hash: &own_hash,
                os_platform: "",
                os_release: "",
                recorder: None,
            };
            Query::ListKeyboards.answer(&[], &context)
        })
        .await;
    let Ok(Ok(text)) = answer else { return Vec::new() };
    let Value::Array(keyboards) = parsed(&text) else { return Vec::new() };
    let named = |keyboard: &Value| {
        let field = |key| keyboard.as_object().and_then(|k| k.get(key)).and_then(Value::as_str);
        Some((field("uid")?.to_owned(), field("productName")?.to_owned()))
    };
    keyboards.iter().filter_map(named).collect()
}

/// Every keyboard's saved results, each with its `keyboardName`
/// (`pipetteSettingsListAllTypingResults` in src/tauri-shim).
async fn pooled_results(services: Arc<Services>) -> Vec<Value> {
    let stores = services.stores.clone();
    let read =
        tokio::task::spawn_blocking(move || pipette_keyboard_stores::read_all_pipette_settings(&stores));
    let Ok(Ok(files)) = read.await else { return Vec::new() };
    // Only the results are taken, which no app-wide value changes.
    let defaults = DevicePrefsDefaults {
        keyboard_layout: "qwerty".into(),
        auto_advance: true,
        layer_panel_open: true,
        basic_view_type: "ansi".to_owned(),
        split_key_mode: "split".to_owned(),
        quick_select: false,
    };
    let mut names = None;
    let mut pooled = Vec::new();
    for file in files {
        let Some(prefs) = validate_ipc_prefs(Some(&parsed(&file.content)), &defaults) else { continue };
        if prefs.typing_test_results.is_empty() {
            continue;
        }
        let name = match file.name.as_str() {
            Some(name) => name.to_owned(),
            None => {
                if names.is_none() {
                    names = Some(recorded_names(&services).await);
                }
                let recorded =
                    names.iter().flatten().find(|(uid, name)| *uid == file.uid && !name.is_empty());
                recorded.map_or_else(|| file.uid.clone(), |(_, name)| name.clone())
            }
        };
        for mut result in prefs.typing_test_results {
            if let Value::Object(result) = &mut result {
                result.insert("keyboardName", Value::from(name.as_str()));
            }
            pooled.push(result);
        }
    }
    pooled
}

/// The heatmap's answer as cells by `"row,col"`.
fn cells(answer: &str) -> HeatmapCells {
    let Value::Object(object) = parsed(answer) else { return HeatmapCells::new() };
    let number = |cell: &Object, key: &str| match cell.get(key) {
        Some(Value::Number(n)) => *n,
        _ => 0.,
    };
    object
        .iter()
        .filter_map(|(position, cell)| {
            let cell = cell.as_object()?;
            let counts = HeatmapCell {
                total: number(cell, "total"),
                tap: number(cell, "tap"),
                hold: number(cell, "hold"),
            };
            Some((position.to_string_lossy().into_owned(), counts))
        })
        .collect()
}

async fn heatmap(
    services: Arc<Services>,
    uid: String,
    layer: u32,
    since_ms: f64,
) -> Result<HeatmapCells, ()> {
    let ready = services.analytics.ready().await.map_err(|_| ())?;
    let user_data = services.analytics.user_data().to_path_buf();
    let own_hash = ready.machine_hash.clone();
    let recorder: Arc<Recorder> = Arc::clone(&services.recorder);
    let args = [Value::from(uid.as_str()), Value::Number(layer.into()), Value::Number(since_ms)];
    let answer = ready
        .db
        .call(move |db| {
            let context = Context {
                db,
                user_data: &user_data,
                own_hash: &own_hash,
                os_platform: "",
                os_release: "",
                recorder: Some(&recorder),
            };
            Query::GetMatrixHeatmap.answer(&args, &context)
        })
        .await;
    match answer {
        Ok(Ok(text)) => Ok(cells(&text)),
        _ => Err(()),
    }
}

impl TypingServices for AppServices {
    fn packs(&self, provider: &'static str) -> Answer<Result<Vec<Value>, ()>> {
        let services = Arc::clone(&self.services);
        self.run(async move { services.datasets.list(Some(provider)).await.map_err(drop) }, Err(()))
    }

    fn pack(&self, provider: &'static str, name: String) -> Answer<Result<Option<Value>, ()>> {
        let services = Arc::clone(&self.services);
        self.run(
            async move {
                let text = services.datasets.get(&name, Some(provider)).await.map_err(drop)?;
                Ok(text.map(|text| parsed(&text)))
            },
            Err(()),
        )
    }

    fn download_pack(&self, provider: &'static str, name: String) -> Answer<bool> {
        let services = Arc::clone(&self.services);
        self.run(async move { services.datasets.download(&name, Some(provider)).await.is_ok() }, false)
    }

    fn delete_pack(&self, provider: &'static str, name: String) -> Answer<bool> {
        let services = Arc::clone(&self.services);
        self.run(async move { services.datasets.delete(&name, Some(provider)).await.is_ok() }, false)
    }

    fn update_available(&self, provider: &'static str) -> Answer<bool> {
        let services = Arc::clone(&self.services);
        self.run(
            async move {
                let check = services.datasets.check(Some(provider)).await;
                check.is_ok_and(|check| check.update_available)
            },
            false,
        )
    }

    fn update_dataset(&self, provider: &'static str) -> Answer<bool> {
        let services = Arc::clone(&self.services);
        self.run(
            async move {
                let update = services.datasets.update(Some(provider)).await;
                update.is_ok_and(|update| update.changed)
            },
            false,
        )
    }

    fn texts(&self) -> Answer<Result<Vec<Value>, ()>> {
        self.blocking(
            |services| {
                let entries = services.typing_texts.list(&services.stores, false).map_err(drop)?;
                Ok(entries.into_iter().map(Value::from).collect())
            },
            || Err(()),
        )
    }

    fn text(&self, id: String) -> Answer<Result<Option<Value>, ()>> {
        self.blocking(
            move |services| match services.typing_texts.get(&services.stores, &JsString::from(id.as_str())) {
                Ok(record) => Ok(Some(Value::Object(record))),
                Err(err) if err.code() == "NOT_FOUND" => Ok(None),
                Err(err) => {
                    log::warn!("[typing-test] the text {id} could not be read: {err}");
                    Err(())
                }
            },
            || Err(()),
        )
    }

    fn delete_text(&self, id: String) -> Answer<bool> {
        self.blocking(
            move |services| {
                services.typing_texts.delete(&services.stores, &JsString::from(id.as_str())).is_ok()
            },
            || false,
        )
    }

    fn import_text(&self, path: PathBuf) -> Answer<Value> {
        self.text_answer(move |services| {
            Ok(Some(services.typing_texts.import_file(&services.stores, &path)?.into()))
        })
    }

    fn confirm_import(&self) -> Answer<Value> {
        self.text_answer(|services| Ok(Some(services.typing_texts.confirm_import(&services.stores)?.into())))
    }

    fn import_aozora(&self, work_id: String) -> Answer<Value> {
        let services = Arc::clone(&self.services);
        self.run(
            async move {
                let answer = pipette_typing_datasets::import_aozora_work(
                    &services.datasets,
                    &services.stores,
                    &services.typing_texts,
                    Some(&work_id),
                )
                .await;
                answer.map_or(Value::Null, |text| parsed(&text))
            },
            Value::Null,
        )
    }

    fn all_results(&self) -> Answer<Vec<Value>> {
        self.run(pooled_results(Arc::clone(&self.services)), Vec::new())
    }

    fn run_log_ids(&self, uid: String) -> Answer<Result<Vec<String>, ()>> {
        self.blocking(
            move |services| {
                let entries = pipette_keyboard_stores::list_run_logs(&services.stores, &uid).map_err(drop)?;
                Ok(entries
                    .iter()
                    .filter_map(|e| e.id().map(|id| id.to_string_lossy().into_owned()))
                    .collect())
            },
            || Err(()),
        )
    }

    fn run_log(&self, uid: String, run_id: String) -> Answer<Result<Option<Value>, ()>> {
        self.blocking(
            move |services| match pipette_keyboard_stores::get_run_log(&services.stores, &uid, &run_id) {
                Ok(log) => Ok(Some(log)),
                Err(err) => {
                    log::warn!("[typing-test] the run log {run_id} of {uid} could not be read: {err}");
                    Ok(None)
                }
            },
            || Err(()),
        )
    }

    fn export_csv(&self, path: PathBuf, content: String) -> Answer<bool> {
        let task = self.writes.spawn_on(&self.services, async move {
            tokio::task::spawn_blocking(move || {
                pipette_fs::write_file_atomic(&path, content.as_bytes()).is_ok()
            })
            .await
        });
        Box::pin(async move { matches!(task.await, Ok(Ok(true))) })
    }

    fn matrix_heatmap(&self, uid: String, layer: u32, since_ms: f64) -> Answer<Result<HeatmapCells, ()>> {
        self.run(heatmap(Arc::clone(&self.services), uid, layer, since_ms), Err(()))
    }
}
