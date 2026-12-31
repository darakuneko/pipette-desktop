// SPDX-License-Identifier: GPL-2.0-or-later
//! Opening a `.pipette` file or a definition alone, and replacing the
//! definition of a connected keyboard with a sideloaded one.

use std::ffi::CString;
use std::sync::Arc;

use pipette_hid::{DeviceInfo, DeviceType};
use pipette_keyboard_data::load_pipette_file;
use pipette_keyboard_data::vil_file::{VilFile, is_keyboard_definition, is_vil_file};
use pipette_vial::{Definition, load_dummy};

use super::{Conn, Core, OpenFile};
use crate::keyboard::{Keyboard, Mode, geometry};
use crate::ports::Device;
use crate::snapshot::ConnectionError;
use crate::ticket::Reply;

const DUMMY_NAME: &str = "Dummy_Keyboard";

type OpenReply = Reply<Result<(), ConnectionError>>;

fn pseudo_device(name: String) -> Device {
    Device {
        info: DeviceInfo {
            vendor_id: 0,
            product_id: 0,
            product_name: name,
            serial_number: String::new(),
            device_type: DeviceType::Vial,
        },
        path: CString::default(),
    }
}

fn definition_of(text: &str) -> Result<Definition, ConnectionError> {
    let definition = Definition::from_json(text.to_owned()).map_err(|_| ConnectionError::SideloadFailed)?;
    if !is_keyboard_definition(&definition.value) {
        return Err(ConnectionError::SideloadInvalidDefinition);
    }
    Ok(definition)
}

fn file_of(text: &str) -> Result<VilFile, ConnectionError> {
    let value = pipette_js_json::parse(text).map_err(|_| ConnectionError::LoadFailed)?;
    if !is_vil_file(&value) {
        return Err(ConnectionError::VilV1NotSupported);
    }
    let vil = VilFile::from_value(value).map_err(|_| ConnectionError::VilV1NotSupported)?;
    if vil.is_v1() {
        return Err(ConnectionError::VilV1NotSupported);
    }
    Ok(vil)
}

impl Core {
    fn answer_open(&mut self, result: Result<(), ConnectionError>, reply: OpenReply) {
        self.error = result.err().filter(|e| e.key().is_some());
        self.dirty = true;
        reply.send(result);
    }

    fn open_pseudo(&mut self, keyboard: Keyboard, mode: Mode, name: String) {
        self.restore.give_up();
        self.begin_connection();
        self.keyboard = Some(Arc::new(keyboard));
        self.conn = Conn::Open { device: pseudo_device(name), mode };
        self.history.clear();
    }

    /// Opens a `.pipette` file's text. `name` is used when its definition has
    /// none; `label` is what the file is shown as.
    pub(crate) fn open_file(&mut self, text: &str, name: &str, label: &str, reply: OpenReply) {
        if !matches!(self.conn, Conn::Idle) {
            reply.send(Err(ConnectionError::Busy));
            return;
        }
        let opened = file_of(text).and_then(|vil| {
            let loaded = load_pipette_file(&vil).map_err(|err| {
                log::error!("Opening a file failed: {err}");
                ConnectionError::LoadFailed
            })?;
            let keyboard = Keyboard::from_file(loaded).map_err(|_| ConnectionError::LoadFailed)?;
            let named = keyboard.data.definition.as_ref().and_then(|d| d.as_object()?.get("name")?.as_str());
            let name = named.unwrap_or(name).to_owned();
            Ok((keyboard, name))
        });
        let result = opened.map(|(keyboard, name)| {
            let uid = keyboard.uid();
            let qmk_baseline = keyboard.data.qmk_settings_values.clone();
            self.open_pseudo(keyboard, Mode::PipetteFile, name);
            self.file =
                Some(OpenFile { label: label.to_owned(), saved_activity: self.activity, qmk_baseline });
            if !uid.is_empty() {
                self.apply_settings(&uid);
            }
        });
        self.answer_open(result, reply);
    }

    /// Opens a blank keyboard from a definition's JSON text.
    pub(crate) fn open_dummy(&mut self, text: &str, reply: OpenReply) {
        if !matches!(self.conn, Conn::Idle) {
            reply.send(Err(ConnectionError::Busy));
            return;
        }
        let result = definition_of(text).and_then(|definition| {
            let loaded = load_dummy(definition, &geometry).map_err(|_| ConnectionError::SideloadFailed)?;
            let keyboard = Keyboard::from_loaded(&loaded).map_err(|_| ConnectionError::SideloadFailed)?;
            self.open_pseudo(keyboard, Mode::Dummy, DUMMY_NAME.to_owned());
            Ok(())
        });
        self.answer_open(result, reply);
    }

    /// Shows the open keyboard with another definition's matrix and layout.
    pub(crate) fn sideload_definition(&mut self, text: &str, reply: OpenReply) {
        if !self.live() {
            reply.send(Err(ConnectionError::Cancelled));
            return;
        }
        let result = definition_of(text).and_then(|definition| {
            let keyboard = self.keyboard_mut().ok_or(ConnectionError::Cancelled)?;
            keyboard.apply_definition(&definition.value).map_err(|_| ConnectionError::SideloadFailed)
        });
        self.answer_open(result, reply);
    }

    /// The open file's current state has been saved.
    pub(crate) fn mark_file_saved(&mut self) {
        if let Some(file) = &mut self.file {
            file.saved_activity = self.activity;
            self.dirty = true;
        }
    }
}
