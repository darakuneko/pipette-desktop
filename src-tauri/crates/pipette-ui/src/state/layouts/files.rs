// SPDX-License-Identifier: GPL-2.0-or-later
//! The files of the saved layouts (`useFileIO.ts`, `useEntryOperations.ts`,
//! `useSideloadJson.ts`): import, export and a sideloaded definition, each
//! through a dialog of the system.

use std::path::PathBuf;

use gpui_kit::{AppContext as _, Context, PathPromptOptions};
use pipette_entry_store::sanitize_filename;
use pipette_fs::write_user_file;
use pipette_js_json::Value;
use pipette_keyboard_data::file_export::{ConnectedProtocols, keymap_c_of_file, vial_gui_of_file};
use pipette_keyboard_data::vil_file::{VilFile, is_keyboard_definition};
use pipette_keyboard_data::{keymap_c_table_for_file, read_layout_file, vial_gui_table_for_file};
use pipette_keyboard_stores::load_snapshot;
use pipette_session::Keyboard;

use super::{After, ExportAs, LayoutsModel, device_name, parse_entry};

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

/// The bytes of a saved layout exported as `export`.
fn export_entry_text(file: &VilFile, keyboard: &Keyboard, export: ExportAs) -> Result<String, String> {
    let definition = keyboard.data.definition.as_ref();
    let protocol = keyboard.data.vial_protocol as i32;
    match export {
        ExportAs::Vil => {
            let table = vial_gui_table_for_file(file, definition, protocol).map_err(|e| e.to_string())?;
            let connected = ConnectedProtocols {
                vial_protocol: keyboard.data.vial_protocol,
                via_protocol: keyboard.data.via_protocol,
            };
            vial_gui_of_file(file, definition, connected, &table).map_err(|e| e.to_string())
        }
        ExportAs::KeymapC => {
            let table = keymap_c_table_for_file(file, definition, protocol).map_err(|e| e.to_string())?;
            keymap_c_of_file(file, definition, &table).map_err(|e| e.to_string())
        }
    }
}

/// Gives a file without QMK settings the keyboard's.
fn backfill_settings(file: &mut VilFile, keyboard: &Keyboard) {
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

    /// Asks where to save `text` as `name` and writes it there.
    fn write_chosen(&mut self, name: &str, text: String, failed: &'static str, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_new_path(&start_dir(), Some(name));
        let generation = self.generation;
        let steps = self.file_watcher();
        cx.spawn(async move |this, cx| {
            let written = match chosen.await {
                // The dialog has asked before a file that exists is taken.
                Ok(Ok(Some(path))) => {
                    let write = move || {
                        steps("write");
                        write_user_file(&path, text.as_bytes()).map(|()| true).map_err(|e| e.to_string())
                    };
                    cx.background_spawn(async move { write() }).await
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

    /// Saves the JSON of a kind's entries to a file the user chooses.
    pub fn export_json(&mut self, name: &str, text: String, cx: &mut Context<Self>) {
        if !self.busy {
            self.busy = true;
            self.write_chosen(&sanitize_filename(name), text, "error.saveFailed", cx);
        }
    }

    /// Saves the keymap on screen to a file the user chooses.
    pub fn export(&mut self, export: ExportAs, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        let Some(keyboard) = snapshot.keyboard.clone() else { return };
        if self.busy {
            return;
        }
        let text = match export {
            ExportAs::Vil => keyboard.data.serialize_vial_gui(&keyboard.table).map_err(|e| e.to_string()),
            ExportAs::KeymapC => keyboard.data.keymap_c(&keyboard.table).map_err(|e| e.to_string()),
        };
        self.errors.file = None;
        match text {
            Ok(text) => {
                self.busy = true;
                self.write_chosen(&file_name(&device_name(&snapshot), export), text, export.error(), cx);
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
        let name = file_name(&format!("{}_{label}", device_name(&snapshot)), export);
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
                export_entry_text(&file, &keyboard, export)
            },
            move |this, text, cx| {
                if this.generation != generation {
                    return;
                }
                match text {
                    Ok(text) => this.write_chosen(&name, text, export.error(), cx),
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
