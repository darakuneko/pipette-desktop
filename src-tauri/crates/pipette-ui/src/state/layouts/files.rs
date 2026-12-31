// SPDX-License-Identifier: GPL-2.0-or-later
//! The files of the saved layouts (`useFileIO.ts`, `useEntryOperations.ts`,
//! `useSideloadJson.ts`): import, export and a sideloaded definition, each
//! through a dialog of the system.

use crate::state::pending_writes;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, PathPromptOptions};
use pipette_entry_store::sanitize_filename;
use pipette_fs::write_user_file;
use pipette_js_json::Value;
use pipette_keyboard_data::file_export::{ConnectedProtocols, keymap_c_of_file, vial_gui_of_file};
use pipette_keyboard_data::vil_file::{VilFile, is_keyboard_definition};
use pipette_keyboard_data::{keymap_c_table_for_file, read_layout_file, vial_gui_table_for_file};
use pipette_keyboard_stores::{StoreContext, list_snapshots, load_snapshot};
use pipette_layout::{KeyboardDefinition, decode_layout_options, parse_layout_labels};
use pipette_session::Keyboard;

use super::{After, ExportAs, LayoutsModel, device_name, parse_entry};
use crate::pdf::{self, KeymapSheet, LayoutSheet};
use crate::state::hub;
use crate::state::hub::favorites::link_of;
use crate::state::hub::layouts::{LayoutAction, LayoutPost, LayoutTarget, MakePost};
use crate::state::hub::replace::HubLink;

/// The suggested name of an exported file, as the Tauri app's dialog has it.
fn file_name(name: &str, export: ExportAs) -> String {
    format!("{}{}", sanitize_filename(name), export.suffix())
}

/// Where a file dialog starts.
fn start_dir() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// The text of a file, each invalid sequence replaced, as the Tauri app reads
/// it.
fn read_text(path: &std::path::Path) -> std::io::Result<String> {
    Ok(String::from_utf8_lossy(&std::fs::read(path)?).into_owned())
}

/// The keymap of the open keyboard as `export` writes it.
fn export_bytes(keyboard: &Keyboard, device: &str, export: ExportAs) -> Result<Vec<u8>, String> {
    let text = match export {
        ExportAs::Vil => keyboard.data.serialize_vial_gui(&keyboard.table).map_err(|e| e.to_string())?,
        ExportAs::KeymapC => keyboard.data.keymap_c(&keyboard.table).map_err(|e| e.to_string())?,
        ExportAs::Pdf => {
            let sheet =
                KeymapSheet::of_keyboard(&keyboard.data, &keyboard.layout.keys, &keyboard.table, device);
            return Ok(pdf::keymap(&sheet, &pdf::stamp_now()).to_bytes());
        }
    };
    Ok(text.into_bytes())
}

/// The bytes of a saved layout of `device` exported as `export`.
fn export_entry_bytes(
    file: &VilFile,
    keyboard: &Keyboard,
    device: &str,
    export: ExportAs,
) -> Result<Vec<u8>, String> {
    let definition = keyboard.data.definition.as_ref();
    let protocol = keyboard.data.vial_protocol as i32;
    match export {
        ExportAs::Vil => {
            let table = vial_gui_table_for_file(file, definition, protocol).map_err(|e| e.to_string())?;
            let connected = ConnectedProtocols {
                vial_protocol: keyboard.data.vial_protocol,
                via_protocol: keyboard.data.via_protocol,
            };
            let text = vial_gui_of_file(file, definition, connected, &table).map_err(|e| e.to_string())?;
            Ok(text.into_bytes())
        }
        ExportAs::KeymapC => {
            let table = keymap_c_table_for_file(file, definition, protocol).map_err(|e| e.to_string())?;
            let text = keymap_c_of_file(file, definition, &table).map_err(|e| e.to_string())?;
            Ok(text.into_bytes())
        }
        ExportAs::Pdf => {
            let sheet =
                KeymapSheet::of_file(file, definition, protocol, device).map_err(|e| e.to_string())?;
            Ok(pdf::keymap(&sheet, &pdf::stamp_now()).to_bytes())
        }
    }
}

/// The post of the saved layout `id`, made from its file as it is: one of the
/// format before is brought to this one, in memory only.
pub(super) fn entry_post(
    stores: &StoreContext,
    uid: &str,
    id: &str,
    keyboard: &Keyboard,
    device: &str,
) -> Result<LayoutPost, String> {
    let entries = list_snapshots(stores, uid).map_err(|e| e.to_string())?;
    let entry = entries.iter().find(|e| e.id().is_some_and(|have| have.to_string_lossy() == id));
    let label = entry.and_then(|e| e.get("label")).and_then(Value::as_str).unwrap_or_default();
    let text = load_snapshot(stores, uid, id).map_err(|e| e.to_string())?;
    let (mut file, _) = parse_entry(&text, keyboard).ok_or("not a saved layout")?;
    backfill_settings(&mut file, keyboard);
    let written = |export| {
        let bytes = export_entry_bytes(&file, keyboard, device, export)?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    };
    let (vil, keymap_c) = (written(ExportAs::Vil)?, written(ExportAs::KeymapC)?);
    let protocol = keyboard.data.vial_protocol as i32;
    let sheet = KeymapSheet::of_file(&file, keyboard.data.definition.as_ref(), protocol, device)
        .map_err(|e| e.to_string())?;
    LayoutPost::new(&file, vil, keymap_c, &sheet, label, device)
}

/// Gives a file without QMK settings the keyboard's.
pub(super) fn backfill_settings(file: &mut VilFile, keyboard: &Keyboard) {
    let empty = |value: Option<&Value>| value.and_then(Value::as_object).is_none_or(|o| o.is_empty());
    let values = &keyboard.data.qmk_settings_values;
    // A partial set would leave the rest out of the file for good.
    let all = keyboard.data.supported_qsids.iter().all(|&q| values.contains_key(&(q as u16).to_string()));
    if empty(file.get("qmkSettings")) && !values.is_empty() && all {
        file.set("qmkSettings", Value::Object(values.clone()));
    }
}

impl LayoutsModel {
    /// Asks for a `.vil` or `.pipette` file and applies it.
    pub fn import(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        let Some(keyboard) = snapshot.keyboard.clone() else { return };
        if self.busy {
            return;
        }
        self.busy = true;
        self.imported = false;
        self.errors.file = None;
        let generation = self.generation;
        let steps = self.file_watcher();
        let work = move |path: PathBuf| {
            steps("read");
            let text = read_text(&path).map_err(|e| e.to_string())?;
            steps("parse");
            let protocol = Some(keyboard.data.vial_protocol as i32);
            read_layout_file(&text, protocol, &keyboard.table).map_err(|e| e.to_string())
        };
        self.choose(cx, work, move |this, file, cx| {
            if this.generation != generation {
                return;
            }
            match file {
                Ok(Some(file)) => this.propose(file, After::Import, None, cx),
                Ok(None) => this.busy = false,
                Err(err) => {
                    log::error!("The file could not be read: {err}");
                    this.busy = false;
                    this.errors.file = Some("error.loadFailed");
                }
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Asks for a definition and gives the connected keyboard its layout.
    pub fn sideload(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.errors.sideload = None;
        let generation = self.generation;
        let steps = self.file_watcher();
        // The text, or `None` when it is JSON of something else.
        let work = move |path: PathBuf| {
            steps("read");
            let text = read_text(&path).map_err(|e| e.to_string())?;
            steps("parse");
            let value = pipette_js_json::parse(&text).map_err(|e| e.to_string())?;
            Ok(is_keyboard_definition(&value).then_some(text))
        };
        self.choose(cx, work, move |this, read, cx| {
            if this.generation != generation {
                return;
            }
            this.busy = false;
            match read {
                Ok(Some(Some(text))) => this.apply_definition(text, cx),
                Ok(Some(None)) => this.errors.sideload = Some("error.sideloadInvalidDefinition"),
                Ok(None) => {}
                Err(err) => {
                    log::error!("The definition could not be read: {err}");
                    this.errors.sideload = Some("error.sideloadFailed");
                }
            }
            cx.notify();
        });
        cx.notify();
    }

    fn apply_definition(&mut self, text: String, cx: &mut Context<Self>) {
        let ticket = self.session.read(cx).commands().sideload_definition(text);
        cx.spawn(async move |this, cx| {
            let result = ticket.await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(Err(err)) = result {
                    this.errors.sideload = err.key();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Shows an open dialog for one file and runs `work` on it off the main
    /// thread; `None` when the dialog was closed without a file.
    fn choose<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(PathBuf) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<Option<T>, String>, &mut Context<Self>) + 'static,
    ) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(err)) => Err(err.to_string()),
                Err(err) => Err(err.to_string()),
            };
            let read = match path {
                Ok(Some(path)) => cx.background_spawn(async move { work(path).map(Some) }).await,
                Ok(None) => Ok(None),
                Err(err) => Err(err),
            };
            let _ = this.update(cx, |this, cx| done(this, read, cx));
        })
        .detach();
    }

    /// Asks where to save `bytes` as `name` and writes them there.
    fn write_chosen(&mut self, name: &str, bytes: Vec<u8>, failed: &'static str, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_new_path(&start_dir(), Some(name));
        let generation = self.generation;
        let steps = self.file_watcher();
        let writes = pending_writes(cx);
        cx.spawn(async move |this, cx| {
            let written = match chosen.await {
                // The dialog has asked before a file that exists is taken.
                Ok(Ok(Some(path))) => {
                    let write = move || {
                        steps("write");
                        write_user_file(&path, &bytes).map(|()| true).map_err(|e| e.to_string())
                    };
                    writes.spawn(cx.background_executor(), async move { write() }).await
                }
                Ok(Ok(None)) => Ok(false),
                Ok(Err(err)) => Err(err.to_string()),
                Err(err) => Err(err.to_string()),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                if this.generation != generation {
                    return;
                }
                match written {
                    Ok(true) => this.exported += 1,
                    Ok(false) => {}
                    Err(err) => {
                        log::error!("The file could not be written: {err}");
                        this.errors.file = Some(failed);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The saved layout `id` as an action on its post takes it.
    pub fn hub_target(&self, id: &str, cx: &App) -> Option<LayoutTarget> {
        let snapshot = self.snapshot(cx);
        let (keyboard, uid) = (snapshot.keyboard.clone()?, self.uid.clone()?);
        let device = device_name(&snapshot);
        let (stores, of, entry) = (self.stores.clone(), uid.clone(), id.to_owned());
        let post: MakePost = Arc::new(move || entry_post(&stores, &of, &entry, &keyboard, &device));
        Some(LayoutTarget { stores: self.stores.clone(), uid, id: id.to_owned(), post })
    }

    /// Writes the post of a layout that was overwritten, `entry` being the
    /// new one.
    pub(super) fn push_post(&mut self, entry: &pipette_entry_store::Entry, cx: &mut Context<Self>) {
        // A private post is not uploaded again here.
        let Some(HubLink::Public(post)) = link_of(entry) else { return };
        let Some(target) = entry.id().and_then(|id| self.hub_target(&id.to_string_lossy(), cx)) else {
            return;
        };
        let hub = hub::model(cx);
        if hub.read(cx).ready(cx) {
            hub.update(cx, |hub, cx| hub.run_layout(target, LayoutAction::Push(post), cx));
        }
    }

    /// Saves the outlines of the keyboard's layout options to a PDF the user
    /// chooses: each choice of each option with `all`, else as they are.
    pub fn export_layout_pdf(&mut self, all: bool, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        let Some(keyboard) = snapshot.keyboard.clone() else { return };
        if self.busy {
            return;
        }
        let device = device_name(&snapshot);
        let definition = keyboard.data.definition.clone().map(KeyboardDefinition::from_value);
        let labels = definition.as_ref().and_then(KeyboardDefinition::layout_labels);
        let packed = keyboard.data.layout_options as i64;
        let sheet = LayoutSheet {
            device_name: device.clone(),
            keys: keyboard.layout.keys.clone(),
            options: parse_layout_labels(labels),
            values: labels.map_or_else(Default::default, |labels| decode_layout_options(packed, labels)),
        };
        let stamp = pdf::stamp_now();
        let (document, suffix) = if all {
            (pdf::layout_all(&sheet, &stamp), "all")
        } else {
            (pdf::layout_current(&sheet, &stamp), "current")
        };
        self.busy = true;
        let name = file_name(&format!("{device}_layout_{suffix}"), ExportAs::Pdf);
        self.write_chosen(&name, document.to_bytes(), ExportAs::Pdf.error(), cx);
        cx.notify();
    }

    /// Saves the JSON of a kind's entries to a file the user chooses.
    pub fn export_json(&mut self, name: &str, text: String, cx: &mut Context<Self>) {
        if !self.busy {
            self.busy = true;
            self.write_chosen(&sanitize_filename(name), text.into_bytes(), "error.saveFailed", cx);
        }
    }

    /// Saves the keymap on screen to a file the user chooses.
    pub fn export(&mut self, export: ExportAs, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        let Some(keyboard) = snapshot.keyboard.clone() else { return };
        if self.busy {
            return;
        }
        let device = device_name(&snapshot);
        let bytes = export_bytes(&keyboard, &device, export);
        self.errors.file = None;
        match bytes {
            Ok(bytes) => {
                self.busy = true;
                self.write_chosen(&file_name(&device, export), bytes, export.error(), cx);
            }
            Err(err) => {
                log::error!("The keymap could not be exported: {err}");
                self.errors.file = Some(export.error());
            }
        }
        cx.notify();
    }

    /// Saves the saved layout `id` to a file the user chooses.
    pub fn export_entry(&mut self, id: &str, export: ExportAs, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        let (Some(keyboard), Some(uid)) = (snapshot.keyboard.clone(), self.uid.clone()) else { return };
        if self.busy {
            return;
        }
        self.busy = true;
        let label = self.entries.iter().find(|e| e.id == id).map(|e| e.label.clone());
        let label = label.filter(|l| !l.is_empty()).unwrap_or_else(|| id.to_owned());
        let device = device_name(&snapshot);
        let name = file_name(&format!("{device}_{label}"), export);
        let generation = self.generation;
        let id = id.to_owned();
        let steps = self.file_watcher();
        // Made from the saved layout, which stays as it is.
        self.store(
            cx,
            move |stores| {
                let text = load_snapshot(stores, &uid, &id).map_err(|e| e.to_string())?;
                steps("parse");
                let (mut file, _) = parse_entry(&text, &keyboard).ok_or("not a saved layout")?;
                backfill_settings(&mut file, &keyboard);
                export_entry_bytes(&file, &keyboard, &device, export)
            },
            move |this, bytes, cx| {
                if this.generation != generation {
                    return;
                }
                match bytes {
                    Ok(bytes) => this.write_chosen(&name, bytes, export.error(), cx),
                    Err(err) => {
                        log::warn!("The saved layout could not be exported: {err}");
                        this.busy = false;
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }
}
