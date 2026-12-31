// SPDX-License-Identifier: GPL-2.0-or-later
//! The files of the saved layouts (`useFileIO.ts`, `useEntryOperations.ts`,
//! `useSideloadJson.ts`): import, export and a sideloaded definition, each
//! through a dialog of the system.

use std::path::PathBuf;

use gpui_kit::{Context, PathPromptOptions};
use pipette_entry_store::sanitize_filename;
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

/// Gives a file without QMK settings the keyboard's; returns whether it did.
fn backfill_settings(file: &mut VilFile, keyboard: &Keyboard) -> bool {
    let empty = |value: Option<&Value>| value.and_then(Value::as_object).is_none_or(|o| o.is_empty());
    let values = &keyboard.data.qmk_settings_values;
    if !empty(file.get("qmkSettings")) || values.is_empty() {
        return false;
    }
    file.set("qmkSettings", Value::Object(values.clone()));
    true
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
        self.errors.file = None;
        let generation = self.generation;
        self.choose(cx, move |this, path, cx| {
            if this.generation != generation {
                return;
            }
            let protocol = Some(keyboard.data.vial_protocol as i32);
            let file = path.and_then(|path| {
                let Some(path) = path else { return Ok(None) };
                let text = read_text(&path).map_err(|e| e.to_string())?;
                read_layout_file(&text, protocol, &keyboard.table).map(Some).map_err(|e| e.to_string())
            });
            match file {
                Ok(Some(file)) => this.propose(file, After::Import, cx),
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
        self.choose(cx, move |this, path, cx| {
            if this.generation != generation {
                return;
            }
            this.busy = false;
            let text = path
                .and_then(|path| path.map(|path| read_text(&path).map_err(|e| e.to_string())).transpose());
            match text {
                Ok(Some(text)) => match pipette_js_json::parse(&text) {
                    Ok(value) if is_keyboard_definition(&value) => this.apply_definition(text, cx),
                    Ok(_) => this.errors.sideload = Some("error.sideloadInvalidDefinition"),
                    Err(err) => {
                        log::error!("The definition could not be read: {err}");
                        this.errors.sideload = Some("error.sideloadFailed");
                    }
                },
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

    /// Shows an open dialog for one file; `None` when it was closed without.
    fn choose(
        &mut self,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<Option<PathBuf>, String>, &mut Context<Self>) + 'static,
    ) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(err)) => Err(err.to_string()),
                Err(err) => Err(err.to_string()),
            };
            let _ = this.update(cx, |this, cx| done(this, path, cx));
        })
        .detach();
    }

    /// Asks where to save `text` as `name` and writes it there.
    fn write_chosen(&mut self, name: &str, text: String, failed: &'static str, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_new_path(&start_dir(), Some(name));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let written = match chosen.await {
                // The dialog has asked before a file that exists is taken.
                Ok(Ok(Some(path))) => std::fs::write(&path, text).map(|()| true).map_err(|e| e.to_string()),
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
        let (id, read_uid) = (id.to_owned(), uid.clone());
        let read_id = id.clone();
        self.store(
            cx,
            move |stores| load_snapshot(stores, &read_uid, &read_id),
            move |this, text, cx| {
                if this.generation != generation {
                    return;
                }
                let parsed = text.ok().and_then(|text| parse_entry(&text, &keyboard));
                let Some((mut file, mut changed)) = parsed else {
                    log::warn!("The saved layout could not be read for its export");
                    this.busy = false;
                    return;
                };
                changed |= backfill_settings(&mut file, &keyboard);
                if changed {
                    this.rewrite_entry(uid, id, &file, cx);
                }
                match export_entry_text(&file, &keyboard, export) {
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
