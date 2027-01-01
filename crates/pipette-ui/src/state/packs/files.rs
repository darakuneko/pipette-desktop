// SPDX-License-Identifier: GPL-2.0-or-later
//! What a pack window does with files and with Drive: import, export, the
//! template of the missing keys, the coverage of the installed language
//! packs and Pull from Cloud. A file that fails its checks changes nothing.

use crate::state::pending_writes;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, PathPromptOptions};
use pipette_fs::write_user_file;
use pipette_js_json::{JsString, Object, Value};
use pipette_keyboard_stores::{StoreContext, export_key_label, import_key_label_files};
use pipette_pack_stores::i18n::{self as language_packs, BUILTIN_ENGLISH_PACK_ID, SavePackInput};
use pipette_pack_stores::theme::{self as theme_packs, SaveThemeInput};
use pipette_pack_stores::{Field, ImportFileRead, i18n_validate::validate_pack, read_import_file};
use pipette_sync::execute::SyncExecuteResult;
use pipette_sync::preflight::PreflightError;
use pipette_sync::scope::SyncScope;
use pipette_sync_runtime::SyncDirection;

use super::{
    Badge, Failure, Feedback, Message, Notice, PackKind, PackRow, PacksModel, SortDirection, choice_of,
    reorder_stored, rows, set_config,
};
use crate::state::{APP_VERSION, app_state};

/// The keys a language pack does not translate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingKeys {
    pub name: String,
    pub keys: Vec<String>,
}

/// A file to write where the user chooses.
struct ExportFile {
    name: String,
    content: String,
}

/// What an import saved, in the order of the files.
#[derive(Default)]
struct Imported {
    saved: Vec<rows::Named>,
    /// The file of each saved entry, in their order.
    files: Vec<String>,
    failures: Vec<Failure>,
    /// The new order could not be written.
    unordered: Option<Message>,
}

impl Imported {
    /// The saved entries once each, a later file over an earlier one.
    fn entries(&self) -> Vec<rows::Named> {
        let mut entries: Vec<rows::Named> = Vec::new();
        for entry in &self.saved {
            entries.retain(|(id, _)| *id != entry.0);
            entries.push(entry.clone());
        }
        entries
    }
}

fn start_dir() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn pretty(value: &Value) -> String {
    pipette_js_json::stringify_with_gap(value, "  ")
}

fn file_name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

pub(super) fn saved_meta(meta: &pipette_entry_store::Entry) -> rows::Named {
    let id = meta.id().map(|id| id.to_string_lossy().into_owned()).unwrap_or_default();
    let name = meta.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    (id, name)
}

/// The text of a chosen file as JSON; `invalid` for one that is not.
fn read_json(path: &Path, invalid: &str) -> Result<Value, Message> {
    match read_import_file(path) {
        ImportFileRead::Text { text, .. } => pipette_js_json::parse(&text).map_err(|_| Message::key(invalid)),
        ImportFileRead::Failed(err) => Err(Message::Text(err)),
    }
}

/// Checks a language pack, measures what it covers and saves it.
fn import_language(stores: &StoreContext, path: &Path) -> Result<rows::Named, Message> {
    let pack = read_json(path, "i18n.errorInvalidJson")?;
    let check = validate_pack(Some(&pack));
    if let Some(error) = check.errors.first() {
        return Err(Message::Text(error.to_string_lossy().into_owned()));
    }
    if !check.dangerous_keys.is_empty() {
        return Err(Message::key("i18n.preview.dangerousWarning"));
    }
    Ok(saved_meta(&language_packs::save_pack(stores, measured_input(pack))?))
}

/// The save of a language pack that passed its checks, with what it covers
/// of English.
pub(super) fn measured_input(pack: Value) -> SavePackInput {
    let measured = pipette_i18n::compute_coverage(&pack, pipette_i18n::english_pack_body());
    let mut coverage = Object::new();
    coverage.insert("totalKeys", (measured.total_keys as f64).into());
    coverage.insert("coveredKeys", (measured.covered_keys as f64).into());
    let matched = if measured.covered_keys == measured.total_keys {
        Field::Set(JsString::from(pipette_i18n::base_revision()))
    } else {
        Field::Clear
    };
    SavePackInput {
        pack: Some(pack),
        enabled: Some(true),
        app_version_at_import: Some(JsString::from(APP_VERSION)),
        matched_base_version: matched,
        coverage: Field::Set(coverage),
        dangerous_key_count: Field::Set(0.),
        ..SavePackInput::default()
    }
}

/// Saves a theme pack, which the store checks before it writes.
fn import_theme(stores: &StoreContext, path: &Path) -> Result<rows::Named, Message> {
    let pack = read_json(path, "themePacks.parseError")?;
    let input = SaveThemeInput { pack: Some(pack), ..SaveThemeInput::default() };
    Ok(saved_meta(&theme_packs::save_pack(stores, input)?))
}

fn rejection(value: &Value) -> Option<Failure> {
    let object = value.as_object()?;
    let text = |key: &str| object.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let reason = match text("errorCode").as_str() {
        "DUPLICATE_NAME" => Message::key("keyLabels.errorDuplicate"),
        "INVALID_FILE" => Message::key("keyLabels.errorImportFailed"),
        "INVALID_NAME" => Message::key("keyLabels.errorInvalidName"),
        _ => Message::Text(text("error")),
    };
    Some(Failure { file: text("fileName"), reason })
}

fn import_files(stores: &StoreContext, kind: PackKind, paths: &[PathBuf]) -> Imported {
    let mut imported = Imported::default();
    let import = match kind {
        PackKind::Language => import_language,
        PackKind::Theme => import_theme,
        PackKind::KeyLabels => {
            let answer = import_key_label_files(stores, paths);
            let list = |key: &str| match answer.get(key) {
                Some(Value::Array(items)) => items.clone(),
                _ => Vec::new(),
            };
            imported.files = list("imported")
                .iter()
                .filter_map(|item| item.as_object()?.get("fileName")?.as_str().map(str::to_owned))
                .collect();
            imported.saved = list("imported")
                .iter()
                .filter_map(|item| {
                    let meta = item.as_object()?.get("meta")?.as_object()?;
                    let text =
                        |key: &str| meta.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
                    Some((text("id"), text("name")))
                })
                .collect();
            imported.failures = list("rejections").iter().filter_map(rejection).collect();
            return imported;
        }
    };
    for path in paths {
        match import(stores, path) {
            Ok(entry) => {
                imported.files.push(file_name_of(path));
                imported.saved.push(entry);
            }
            Err(reason) => imported.failures.push(Failure { file: file_name_of(path), reason }),
        }
    }
    imported
}

/// Saves the chosen files, then puts the new packs where the sort of the
/// list as it was wants them.
fn import_all(
    stores: &StoreContext,
    kind: PackKind,
    paths: &[PathBuf],
    before: &[PackRow],
    sort: SortDirection,
) -> Imported {
    let mut imported = import_files(stores, kind, paths);
    let added: Vec<rows::Named> =
        imported.entries().into_iter().filter(|(id, _)| !before.iter().any(|row| row.id == *id)).collect();
    if let Some(order) = rows::with_inserted(before, &added, sort) {
        imported.unordered = reorder_stored(stores, kind, &order).err();
    }
    imported
}

fn export_file(stores: &StoreContext, kind: PackKind, id: &str) -> Result<ExportFile, Message> {
    let pack = |prefix: &str, fallback: &str, name: Option<Value>, content: String| {
        let name = name.as_ref().and_then(Value::as_str).unwrap_or_default();
        let stem = pipette_entry_store::safe_filename(name, fallback);
        ExportFile { name: format!("{prefix}-{stem}.json"), content }
    };
    let id = JsString::from(id);
    Ok(match kind {
        PackKind::Language if id.as_str() == Some(BUILTIN_ENGLISH_PACK_ID) => {
            let english = pipette_i18n::english_pack_body();
            let name = english.as_object().and_then(|body| body.get("name")).cloned();
            pack("i18n-packs", "English", name, pretty(english))
        }
        PackKind::Language => {
            let (name, content) = language_packs::export_text(stores, &id)?;
            pack("i18n-packs", "language-pack", name, content)
        }
        PackKind::Theme => {
            let (name, content) = theme_packs::export_text(stores, &id)?;
            pack("theme-packs", "theme-pack", name, content)
        }
        PackKind::KeyLabels => {
            let export = export_key_label(stores, &id)?;
            ExportFile { name: export.default_name, content: export.content }
        }
    })
}

/// The file a translator fills in: the English texts of `keys`.
fn template(name: &str, keys: &[String]) -> ExportFile {
    let mut body = Object::new();
    // Not the pack's own name, which an import would save over.
    body.insert("name", Value::from(format!("{name} (template)").as_str()));
    body.insert("version", "0.0.0".into());
    let subset = pipette_i18n::build_subset_from_keys(pipette_i18n::english_pack_body(), keys);
    for (key, value) in subset.iter() {
        body.insert(key.clone(), value.clone());
    }
    let stem = pipette_entry_store::safe_filename(&format!("{name}-missing"), "pack");
    ExportFile { name: format!("i18n-packs-{stem}.json"), content: pretty(&Value::Object(body)) }
}

/// The installed language packs measured against an older English that cover
/// all of this one.
fn measure(stores: &StoreContext) -> bool {
    let base = pipette_i18n::base_revision();
    let Ok(metas) = language_packs::list_metas(stores) else { return false };
    let stale = metas.iter().filter(|meta| {
        let matched = meta.get("matchedBaseVersion").and_then(Value::as_str);
        meta.id().is_some_and(|id| id.as_str() != Some(BUILTIN_ENGLISH_PACK_ID)) && matched != Some(base)
    });
    let mut written = false;
    for id in stale.filter_map(|meta| meta.id()) {
        let Ok(record) = language_packs::get_pack(stores, id) else { continue };
        let body_clock = record
            .get("meta")
            .and_then(Value::as_object)
            .and_then(|meta| meta.get("clocks"))
            .and_then(Value::as_object)
            .and_then(|clocks| clocks.get("body"));
        let (Some(Value::String(clock)), Some(pack)) = (body_clock, record.get("pack")) else { continue };
        let measured = pipette_i18n::compute_coverage(pack, pipette_i18n::english_pack_body());
        if measured.covered_keys != measured.total_keys {
            continue;
        }
        let values = language_packs::CoverageValues {
            matched_base_version: JsString::from(base),
            total_keys: measured.total_keys as f64,
            covered_keys: measured.covered_keys as f64,
            measured_body_clock: clock.clone(),
        };
        written |= language_packs::refresh_coverage(stores, id, values).is_ok();
    }
    written
}

/// Why a pull from Drive did not happen, or `None` when it did.
fn pull_failure(result: Result<SyncExecuteResult, PreflightError>) -> Option<Message> {
    let reason = match result {
        Ok(SyncExecuteResult::Completed) => return None,
        Ok(SyncExecuteResult::Partial(_)) => return Some(Message::key("sync.pullError.partial")),
        Ok(SyncExecuteResult::Skipped(reason)) => reason.as_str(),
        Err(PreflightError::Credential(reason)) => reason.as_str(),
        Err(err) => return Some(Message::Text(err.to_string())),
    };
    Some(match reason {
        "updateRequired" => Message::key("sync.updateRequired"),
        "blockedByOtherDevice" | "blockedLocal" => Message::Key(format!("sync.passwordChange.{reason}")),
        _ => Message::Key(format!("sync.pullError.{reason}")),
    })
}

impl PacksModel {
    /// Asks for files to import and saves each on its own.
    pub fn import(&mut self, cx: &mut Context<Self>) {
        if self.importing {
            return;
        }
        self.importing = true;
        self.notice = None;
        self.feedback = None;
        self.feedback_timer = None;
        self.set_badges(Vec::new(), cx);
        let (stores, kind, files) = (self.stores.clone(), self.kind, Arc::clone(&self.files));
        // What the list was when the files were asked for.
        let (before, sort) = (self.rows.clone(), self.sort);
        let options = PathPromptOptions { files: true, directories: false, multiple: true, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        let writes = pending_writes(cx);
        // Held, so that the posts are updated after the window is closed too.
        let model = cx.entity();
        cx.spawn(async move |_, cx| {
            let paths = match chosen.await {
                Ok(Ok(paths)) => Ok(paths.filter(|paths| !paths.is_empty())),
                Ok(Err(err)) => Err(err.to_string()),
                Err(err) => Err(err.to_string()),
            };
            let paths = match paths {
                Ok(Some(paths)) => paths,
                other => {
                    model.update(cx, |this, cx| {
                        this.importing = false;
                        if let Err(err) = other {
                            this.notice = Some(Notice::One(Message::Text(err)));
                        }
                        cx.notify();
                    });
                    return;
                }
            };
            let count = paths.len();
            let was = before.clone();
            let import = writes.spawn(cx.background_executor(), async move {
                files("import");
                import_all(&stores, kind, &paths, &was, sort)
            });
            let imported = import.await;
            cx.update(|cx| {
                super::store_changed(kind, cx);
                // The one pack imported is the one to use.
                if let [(id, _)] = imported.saved.as_slice()
                    && let Some((key, value)) = choice_of(kind, id)
                {
                    set_config(key, &value, cx);
                }
            });
            model.update(cx, |this, cx| this.imported(imported, count, &before, cx));
        })
        .detach();
        cx.notify();
    }

    fn imported(&mut self, imported: Imported, count: usize, before: &[PackRow], cx: &mut Context<Self>) {
        self.importing = false;
        let entries = imported.entries();
        let saved = |id: &String| (id.clone(), Badge::Done("common.saved".to_owned()));
        self.set_badges(entries.iter().map(|(id, _)| saved(id)).collect(), cx);
        // The posts of packs saved over are updated to match; a later file
        // over an earlier one counts.
        let linked: Vec<(String, String, String)> = entries
            .iter()
            .filter_map(|(id, _)| {
                let post = before.iter().find(|row| row.id == *id)?.post.clone()?;
                let at = imported.saved.iter().rposition(|(saved, _)| saved == id)?;
                Some((id.clone(), post, imported.files.get(at).cloned().unwrap_or_default()))
            })
            .collect();
        let (success, failure) = (imported.saved.len(), imported.failures.len());
        if success + failure >= 2 {
            self.set_feedback(Feedback::Summary { success, failure }, cx);
        } else if let Some((id, name)) = entries.last() {
            let updated = before.iter().any(|row| row.id == *id);
            let name = name.clone();
            let feedback = if updated { Feedback::Updated(name) } else { Feedback::Imported(name) };
            self.set_feedback(feedback, cx);
        }
        // A single file shows its row.
        self.reveal = entries.last().filter(|_| count <= 1).map(|(id, _)| id.clone());
        if !imported.failures.is_empty() {
            self.notice = Some(Notice::Import { not_saved: imported.failures, not_synced: Vec::new() });
        } else if let Some(err) = imported.unordered {
            self.notice = Some(Notice::One(err));
        }
        self.push_imported(linked, cx);
        self.refresh(cx);
        cx.notify();
    }

    /// Writes what `build` makes where the user chooses, and gives `failed`
    /// why it could not be.
    fn write_export(
        &mut self,
        cx: &mut Context<Self>,
        build: impl FnOnce(&StoreContext) -> Result<ExportFile, Message> + Send + 'static,
        failed: impl FnOnce(&mut Self, Message, &mut Context<Self>) + 'static,
    ) {
        let (stores, files) = (self.stores.clone(), Arc::clone(&self.files));
        let writes = pending_writes(cx);
        cx.spawn(async move |this, cx| {
            let built = cx.background_spawn(async move { build(&stores) }).await;
            let written = match built {
                Ok(file) => {
                    let chosen = cx.update(|cx| cx.prompt_for_new_path(&start_dir(), Some(&file.name)));
                    match chosen.await {
                        Ok(Ok(Some(path))) => {
                            let write = move || {
                                files("write");
                                write_user_file(&path, file.content.as_bytes())
                                    .map_err(|err| Message::Text(err.to_string()))
                            };
                            writes.spawn(cx.background_executor(), async move { write() }).await
                        }
                        Ok(Ok(None)) => Ok(()),
                        Ok(Err(err)) => Err(Message::Text(err.to_string())),
                        Err(err) => Err(Message::Text(err.to_string())),
                    }
                }
                Err(err) => Err(err),
            };
            let _ = this.update(cx, |this, cx| {
                this.pending = None;
                if let Err(err) = written {
                    failed(this, err, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Exports the pack `id`.
    pub fn export(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.importing || self.pending.is_some() {
            return;
        }
        self.notice = None;
        self.pending = Some(id.to_owned());
        let kind = self.kind;
        let (row, exported) = (id.to_owned(), id.to_owned());
        self.write_export(
            cx,
            move |stores| export_file(stores, kind, &exported),
            move |this, err, cx| this.fail_row(row, err, cx),
        );
    }

    /// Exports the English texts a pack is missing.
    pub fn export_template(&mut self, missing: MissingKeys, cx: &mut Context<Self>) {
        self.write_export(
            cx,
            move |_| Ok(template(&missing.name, &missing.keys)),
            |this, err, cx| {
                this.notice = Some(Notice::One(err));
                cx.notify();
            },
        );
    }

    /// Reads which keys the language pack `id` is missing and emits them.
    pub fn missing_keys(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.importing || self.pending.is_some() {
            return;
        }
        self.notice = None;
        self.pending = Some(id.to_owned());
        let stores = self.stores.clone();
        let id = JsString::from(id);
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move {
                    let record = language_packs::get_pack(&stores, &id)?;
                    let Some(pack) = record.get("pack") else {
                        return Err(Message::key("i18n.errorGeneric"));
                    };
                    let name = record
                        .get("meta")
                        .and_then(Value::as_object)
                        .and_then(|meta| meta.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let coverage = pipette_i18n::compute_coverage(pack, pipette_i18n::english_pack_body());
                    Ok(MissingKeys { name, keys: coverage.missing_keys })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.pending = None;
                match found {
                    Ok(missing) => cx.emit(missing),
                    Err(err) => this.notice = Some(Notice::One(err)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Measures the installed language packs against this English.
    pub(super) fn measure_coverage(&mut self, cx: &mut Context<Self>) {
        let stores = self.stores.clone();
        cx.spawn(async move |this, cx| {
            if cx.background_spawn(async move { measure(&stores) }).await {
                let _ = this.update(cx, |this, cx| this.refresh(cx));
            }
        })
        .detach();
    }

    /// Downloads the language and theme packs on Drive.
    pub fn pull(&mut self, cx: &mut Context<Self>) {
        if self.pulling || self.importing {
            return;
        }
        self.pulling = true;
        self.notice = None;
        let services = Arc::clone(&app_state(cx).backend().services);
        let executor = Arc::clone(&services.executor);
        let running = services.spawn(async move {
            let result = executor.execute_sync(SyncDirection::Download, &SyncScope::Packs).await;
            if result.is_ok() {
                executor.hooks().start_polling_if_auto_sync();
            }
            result
        });
        let kind = self.kind;
        cx.spawn(async move |this, cx| {
            let failure = match running.await {
                Ok(result) => pull_failure(result),
                Err(err) => Some(Message::Text(err.to_string())),
            };
            cx.update(|cx: &mut App| super::store_changed(kind, cx));
            let _ = this.update(cx, |this, cx| {
                this.pulling = false;
                this.notice = failure.map(Notice::One);
                this.refresh(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The row an import asks to be shown, once.
    pub fn take_reveal(&mut self) -> Option<String> {
        self.reveal.take()
    }
}
