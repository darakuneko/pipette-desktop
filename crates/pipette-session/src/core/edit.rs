// SPDX-License-Identifier: GPL-2.0-or-later
//! Writing to the open keyboard: the gate every write goes through and the
//! setters that are not about single keys (`useKeyboardSetters.ts`).

use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::entries::{
    alt_repeat_key_value, combo_value, key_override_value, tap_dance_value,
};
use pipette_keyboard_data::macros::{buffer_from_bytes, buffer_to_bytes, pad_macro_buffer, storable_macro};
use pipette_vial::{
    AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, Protocol, ProtocolError, TapDanceEntry,
    normalize_qmk_setting_data,
};

use super::Core;
use super::link::Link;
use super::unlock::Needs;
use crate::settings::SettingsChange;
use crate::ticket::Reply;

/// Why a command on the keyboard did nothing, or did not finish.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("No keyboard is open")]
    NotConnected,
    /// The command was made for another connection than the open one.
    #[error("The keyboard has been changed")]
    ConnectionChanged,
    /// The step an undo or redo was asked for is not on its stack any more,
    /// or one of its places has been written past the history since.
    #[error("The edit history has changed")]
    HistoryChanged,
    #[error("Unlock cancelled")]
    UnlockCancelled,
    #[error("The unlock state could not be read")]
    UnlockStatusUnknown,
    #[error("{0}")]
    Device(String),
    #[error("Not a keycode of the keyboard")]
    InvalidKeycode,
    /// The keyboard has no such key, encoder, layer, entry or setting.
    #[error("No such place on the keyboard")]
    NoSuchPlace,
    /// The open keyboard does not offer this.
    #[error("Not supported by the open keyboard")]
    NotSupported,
    /// Locking while recording would ask for the unlock again at once.
    #[error("Recording is on")]
    RecordArmed,
    #[error("The write was stopped")]
    Stopped,
}

impl EditError {
    pub(crate) fn device(error: impl std::fmt::Display) -> Self {
        Self::Device(error.to_string())
    }
}

pub type EditResult<T = ()> = Result<T, EditError>;

/// A bulk key write that did not finish. `applied` keys, from the start of
/// the list, reached the keyboard and are shown.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{cause}")]
pub struct BulkWriteError {
    pub applied: usize,
    pub cause: EditError,
}

/// The changes of an undo, redo, swap or rewrite that reached the keyboard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchResult {
    pub landed: Vec<crate::history::Change>,
    pub error: Option<EditError>,
}

impl BatchResult {
    pub(crate) fn failed(error: EditError) -> Self {
        Self { landed: Vec::new(), error: Some(error) }
    }
}

/// What writing several entries did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntriesResult {
    /// The indexes of the entries the keyboard took, in the order written.
    pub written: Vec<usize>,
    /// Why the writing stopped; the entries after the one that failed are
    /// not written.
    pub error: Option<EditError>,
}

/// A combo, tap dance, key override or alt repeat key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicEntry {
    TapDance(TapDanceEntry),
    Combo(ComboEntry),
    KeyOverride(KeyOverrideEntry),
    AltRepeatKey(AltRepeatKeyEntry),
}

impl DynamicEntry {
    fn keycodes(&self) -> Vec<u16> {
        match self {
            Self::TapDance(e) => vec![e.on_tap, e.on_hold, e.on_double_tap, e.on_tap_hold],
            Self::Combo(e) => vec![e.key1, e.key2, e.key3, e.key4, e.output],
            Self::KeyOverride(e) => vec![e.trigger_key, e.replacement_key],
            Self::AltRepeatKey(e) => vec![e.last_key, e.alt_key],
        }
    }
}

impl Core {
    /// Runs `job` when its turn comes: at once, or after the writes waiting
    /// for an unlock. It is given an error instead when it will not be made.
    pub(crate) fn submit_write(&mut self, job: impl FnOnce(&mut Core, EditResult) + Send + 'static) {
        self.submit_unlocked(|_| Needs::Send, false, job);
    }

    /// [`Core::submit_write`] for a write whose needs are what `needs` says at
    /// its turn.
    pub(crate) fn submit_unlocked(
        &mut self,
        needs: impl Fn(&Core) -> Needs + Send + 'static,
        macro_warning: bool,
        job: impl FnOnce(&mut Core, EditResult) + Send + 'static,
    ) {
        match self.mode() {
            None => job(self, Err(EditError::NotConnected)),
            Some(_) if !self.live() => job(self, Ok(())),
            Some(_) if self.shared.aborting() => job(self, Err(EditError::NotConnected)),
            Some(_) => self.enqueue(needs, macro_warning, job),
        }
    }

    /// Sends to a connected keyboard; a file or a dummy has nothing to send
    /// to.
    pub(crate) fn send(&self, call: impl FnOnce(&Protocol<Link>) -> Result<(), ProtocolError>) -> EditResult {
        if !self.live() {
            return Ok(());
        }
        call(&self.protocol).map_err(EditError::device)
    }

    pub(crate) fn any_reset(&self, keycodes: impl IntoIterator<Item = i64>) -> bool {
        let Some(keyboard) = &self.keyboard else { return false };
        keycodes.into_iter().any(|code| keyboard.table.is_reset_keycode(code))
    }

    pub(crate) fn edited(&mut self) {
        self.activity += 1;
        self.dirty = true;
    }

    pub(crate) fn set_layout_options(&mut self, options: u32, reply: Reply<EditResult>) {
        self.submit_write(move |core, gate| {
            let result = gate.and_then(|()| {
                core.send(|p| p.set_layout_options(options))?;
                let keyboard = core.keyboard_mut().ok_or(EditError::NotConnected)?;
                keyboard.data.layout_options = f64::from(options);
                core.edited();
                Ok(())
            });
            reply.send(result);
        });
    }

    /// Writes the whole macro buffer. A failure writes back what the keyboard
    /// held. A locked keyboard would drop the write without saying so, so it
    /// is unlocked first.
    pub(crate) fn set_macros(
        &mut self,
        buffer: Vec<u8>,
        parsed: Option<Vec<Vec<MacroAction>>>,
        reply: Reply<EditResult>,
    ) {
        self.submit_unlocked(
            |_| Needs::Unlock,
            true,
            move |core, gate| {
                let result = gate.and_then(|()| core.write_macros(&buffer, parsed));
                reply.send(result);
            },
        );
    }

    fn write_macros(&mut self, buffer: &[u8], parsed: Option<Vec<Vec<MacroAction>>>) -> EditResult {
        let keyboard = self.keyboard.as_ref().ok_or(EditError::NotConnected)?;
        let previous = keyboard.data.macro_buffer.clone();
        let size = keyboard.data.macro_buffer_size;
        if let Err(err) = self.send(|p| p.set_macro_buffer(buffer)) {
            if size > 0 {
                let restored = buffer_to_bytes(&pad_macro_buffer(&previous, size));
                if let Err(write_back) = self.send(|p| p.set_macro_buffer(&restored)) {
                    log::error!("The macro buffer could not be written back: {write_back}");
                }
            }
            return Err(err);
        }
        let keyboard = self.keyboard_mut().ok_or(EditError::NotConnected)?;
        let protocol = keyboard.data.vial_protocol;
        keyboard.data.macro_buffer = buffer_from_bytes(buffer);
        keyboard.data.parsed_macros =
            parsed.map(|macros| macros.iter().map(|m| storable_macro(m, protocol)).collect());
        self.edited();
        Ok(())
    }

    pub(crate) fn set_entry(&mut self, index: usize, entry: DynamicEntry, reply: Reply<EditResult>) {
        let needs =
            move |core: &Core| Needs::unlock_if(core.any_reset(entry.keycodes().into_iter().map(i64::from)));
        self.submit_unlocked(needs, false, move |core, gate| {
            let result = gate.and_then(|()| core.write_entry(index, entry));
            reply.send(result);
        });
    }

    /// Writes the entries in order, asking for one unlock for all of them,
    /// and stops at the first that fails.
    pub(crate) fn set_entries(&mut self, entries: Vec<(usize, DynamicEntry)>, reply: Reply<EntriesResult>) {
        let keycodes: Vec<i64> =
            entries.iter().flat_map(|(_, entry)| entry.keycodes()).map(i64::from).collect();
        let needs = move |core: &Core| Needs::unlock_if(core.any_reset(keycodes.iter().copied()));
        self.submit_unlocked(needs, false, move |core, gate| {
            let mut result = EntriesResult { written: Vec::new(), error: gate.err() };
            for (index, entry) in entries {
                if result.error.is_some() {
                    break;
                }
                match core.write_entry(index, entry) {
                    Ok(()) => result.written.push(index),
                    Err(err) => result.error = Some(err),
                }
            }
            reply.send(result);
        });
    }

    fn write_entry(&mut self, index: usize, entry: DynamicEntry) -> EditResult {
        let keyboard = self.keyboard.as_ref().ok_or(EditError::NotConnected)?;
        let data = &keyboard.data;
        let entries = match entry {
            DynamicEntry::TapDance(_) => &data.tap_dance_entries,
            DynamicEntry::Combo(_) => &data.combo_entries,
            DynamicEntry::KeyOverride(_) => &data.key_override_entries,
            DynamicEntry::AltRepeatKey(_) => &data.alt_repeat_key_entries,
        };
        let at = u8::try_from(index).ok().filter(|_| index < entries.len()).ok_or(EditError::NoSuchPlace)?;
        self.send(|p| match entry {
            DynamicEntry::TapDance(e) => p.set_tap_dance(at, &e),
            DynamicEntry::Combo(e) => p.set_combo(at, &e),
            DynamicEntry::KeyOverride(e) => p.set_key_override(at, &e),
            DynamicEntry::AltRepeatKey(e) => p.set_alt_repeat_key(at, &e),
        })?;
        let data = &mut self.keyboard_mut().ok_or(EditError::NotConnected)?.data;
        match entry {
            DynamicEntry::TapDance(e) => data.tap_dance_entries[index] = tap_dance_value(&e),
            DynamicEntry::Combo(e) => data.combo_entries[index] = combo_value(&e),
            DynamicEntry::KeyOverride(e) => data.key_override_entries[index] = key_override_value(&e),
            DynamicEntry::AltRepeatKey(e) => data.alt_repeat_key_entries[index] = alt_repeat_key_value(&e),
        }
        self.edited();
        Ok(())
    }

    /// Names a layer. A connected keyboard's name is saved with its settings,
    /// that layer alone; a file's names are the file's.
    pub(crate) fn set_layer_name(&mut self, layer: usize, name: String, reply: Reply<EditResult>) {
        self.submit_write(move |core, gate| {
            let result = gate.and_then(|()| core.name_layer(layer, &name));
            reply.send(result);
        });
    }

    fn name_layer(&mut self, layer: usize, name: &str) -> EditResult {
        let keyboard = self.keyboard.as_ref().ok_or(EditError::NotConnected)?;
        let layers = keyboard.layers() as usize;
        if layer >= layers {
            return Err(EditError::NoSuchPlace);
        }
        let uid = keyboard.uid();
        if self.live() && self.settings().is_some_and(|s| s.uid == uid) {
            self.change_settings(&uid, SettingsChange::LayerName { layer, name: name.into(), layers });
        }
        let keyboard = self.keyboard_mut().ok_or(EditError::NotConnected)?;
        keyboard.data.layer_names.resize(layers, "".into());
        keyboard.data.layer_names[layer] = name.into();
        self.edited();
        Ok(())
    }

    fn store_qmk(&mut self, qsid: u16, data: &[u8]) -> EditResult {
        let keyboard = self.keyboard_mut().ok_or(EditError::NotConnected)?;
        keyboard.data.set_file_qmk_setting(qsid, data);
        self.edited();
        Ok(())
    }

    fn get_qmk(&self, qsid: u16) -> EditResult<Vec<u8>> {
        let data = self.protocol.qmk_settings_get(qsid).map_err(EditError::device)?;
        Ok(normalize_qmk_setting_data(qsid, &data))
    }

    fn fetch_qmk(&mut self, qsid: u16) -> EditResult<Vec<u8>> {
        let data = self.get_qmk(qsid)?;
        self.store_qmk(qsid, &data)?;
        Ok(data)
    }

    /// The value to merge a change into: read twice, as a wrong one would be
    /// written back with the change.
    fn fetch_qmk_to_merge(&mut self, qsid: u16) -> EditResult<Vec<u8>> {
        let data = self.get_qmk(qsid)?;
        if self.get_qmk(qsid)? != data {
            return Err(EditError::Device("The setting was read differently twice".to_owned()));
        }
        self.store_qmk(qsid, &data)?;
        Ok(data)
    }

    /// The value of a QMK setting, read again from a connected keyboard.
    pub(crate) fn read_qmk_setting(&mut self, qsid: u16, reply: Reply<EditResult<Vec<u8>>>) {
        self.submit_write(move |core, gate| {
            let result = gate.and_then(|()| {
                if core.live() {
                    return core.fetch_qmk(qsid);
                }
                let keyboard = core.keyboard.as_ref().ok_or(EditError::NotConnected)?;
                Ok(keyboard.data.file_qmk_setting(qsid))
            });
            reply.send(result);
        });
    }

    pub(crate) fn set_qmk_setting(&mut self, qsid: u16, data: Vec<u8>, reply: Reply<EditResult>) {
        self.submit_write(move |core, gate| {
            let result = gate.and_then(|()| {
                core.send(|p| p.qmk_settings_set(qsid, &data))?;
                core.store_qmk(qsid, &normalize_qmk_setting_data(qsid, &data))
            });
            reply.send(result);
        });
    }

    /// Writes the bits `mask` takes of `data` over what the setting holds now,
    /// so that a change made meanwhile to its other bits stays. Answers with
    /// what was written.
    pub(crate) fn change_qmk_setting(
        &mut self,
        qsid: u16,
        data: Vec<u8>,
        mask: Vec<u8>,
        reply: Reply<EditResult<Vec<u8>>>,
    ) {
        self.submit_write(move |core, gate| {
            let result = gate.and_then(|()| {
                let present = if core.live() {
                    core.fetch_qmk_to_merge(qsid)?
                } else {
                    let keyboard = core.keyboard.as_ref().ok_or(EditError::NotConnected)?;
                    keyboard.data.file_qmk_setting(qsid)
                };
                let merged: Vec<u8> = data
                    .iter()
                    .enumerate()
                    .map(|(at, &byte)| {
                        let was = present.get(at).copied().unwrap_or(0);
                        let taken = mask.get(at).copied().unwrap_or(0);
                        (was & !taken) | (byte & taken)
                    })
                    .collect();
                core.send(|p| p.qmk_settings_set(qsid, &merged))?;
                core.store_qmk(qsid, &normalize_qmk_setting_data(qsid, &merged))?;
                Ok(merged)
            });
            reply.send(result);
        });
    }

    /// Resets the keyboard's settings to their defaults, or a file's to what
    /// it was opened with.
    pub(crate) fn reset_qmk_settings(&mut self, reply: Reply<EditResult>) {
        self.submit_write(move |core, gate| {
            let result = gate.and_then(|()| core.reset_qmk());
            reply.send(result);
        });
    }

    fn reset_qmk(&mut self) -> EditResult {
        if !self.live() {
            let baseline = self.file.as_ref().map(|f| f.qmk_baseline.clone()).unwrap_or_default();
            self.keyboard_mut().ok_or(EditError::NotConnected)?.data.qmk_settings_values = baseline;
            self.edited();
            return Ok(());
        }
        self.send(Protocol::qmk_settings_reset)?;
        let keyboard = self.keyboard.as_ref().ok_or(EditError::NotConnected)?;
        let supported: Vec<u16> = keyboard.data.supported_qsids.iter().map(|&q| q as u16).collect();
        for qsid in supported {
            self.fetch_qmk(qsid)?;
        }
        self.edited();
        Ok(())
    }
}
