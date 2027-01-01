// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading the open keyboard anew, by the code of the connect: after a write
//! it did not answer, which it may still have made, and after its path was
//! opened again, where another keyboard of the model may be by now.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use pipette_vial::{LoadEvent, LoadPhase, load_keyboard};

use super::link::Policy;
use super::{Core, EditError, protocol_of, quiet_wait};
use crate::keyboard::{Keyboard, geometry};
use crate::ports::Device;

/// Whether everything a write can change is the same on both.
fn same_contents(held: &Keyboard, read: &Keyboard) -> bool {
    let (held_data, read_data) = (&held.data, &read.data);
    held_data.keymap == read_data.keymap
        && held_data.encoder_layout == read_data.encoder_layout
        && held_data.layout_options == read_data.layout_options
        // A macro write may be shorter than the whole buffer.
        && read_data.macro_buffer.starts_with(&held_data.macro_buffer)
        && held_data.tap_dance_entries == read_data.tap_dance_entries
        && held_data.combo_entries == read_data.combo_entries
        && held_data.key_override_entries == read_data.key_override_entries
        && held_data.alt_repeat_key_entries == read_data.alt_repeat_key_entries
        && held_data.supported_qsids == read_data.supported_qsids
        && held_data.qmk_settings_values == read_data.qmk_settings_values
        && held.lighting == read.lighting
}

impl Core {
    /// Reads the keyboard anew when what is held may no longer be on it, once
    /// it answers and takes commands.
    pub(super) fn settle_contents(&mut self) {
        let due = (self.reopened || self.shared.unconfirmed.load(Ordering::SeqCst))
            && self.live()
            && !self.handle_closed
            && !self.unlock.prompting()
            && self.shared.silent.load(Ordering::SeqCst) == 0
            && self.mono() >= self.reload_at
            && !self.shared.aborting();
        // The lock may have been carried out late too, or an unlock sequence
        // started: in one, every other request comes back unchanged.
        if !due || !self.read_lock_state() || self.in_sequence() {
            return;
        }
        if self.reopened {
            if !self.compare_reopened() {
                self.reopen_later();
            }
        } else if let Some(device) = self.connected_device().cloned() {
            self.reload(&device, false);
        }
    }

    /// Reads the keyboard at the path opened again before anything is written
    /// to it. `false` when it could not be read.
    pub(super) fn compare_reopened(&mut self) -> bool {
        self.reopened = false;
        match self.connected_device().cloned() {
            Some(device) => self.reload(&device, true),
            None => true,
        }
    }

    /// Takes what the keyboard holds now. When it is something else and the
    /// keyboard may have been `replaced`, what was asked of the one before and
    /// its history are dropped. `false` when it could not be read whole.
    fn reload(&mut self, device: &Device, replaced: bool) -> bool {
        let Some(mut read) = self.read_anew(device) else {
            log::warn!("{} could not be read anew", device.info.product_name);
            self.reload_tries += 1;
            self.reload_at = self.mono() + quiet_wait(self.reload_tries);
            return false;
        };
        self.reload_tries = 0;
        self.shared.unconfirmed.store(false, Ordering::SeqCst);
        let Some(held) = self.keyboard.as_deref() else { return true };
        if same_contents(held, &read) {
            return true;
        }
        read.data.layer_names.clone_from(&held.data.layer_names);
        if replaced {
            log::warn!("The keyboard at the path holds something else");
            self.begin_connection();
            self.abandon(&EditError::ConnectionChanged);
            self.history.clear();
            let now = self.deps.clock.now_ms();
            self.recording.reset(self.deps.recorder.as_ref(), now);
        }
        self.keyboard = Some(Arc::new(read));
        self.matrix.forget_snapshot();
        self.dirty = true;
        true
    }

    /// The keyboard as it is now, shown as being read meanwhile. `None` when
    /// part of it cannot be read, which would be shown as empty, or it is not
    /// the open one.
    fn read_anew(&mut self, device: &Device) -> Option<Keyboard> {
        let protocol = protocol_of(&self.deps, &self.shared, Policy::Read);
        self.reading = Some(LoadPhase::Protocol);
        self.publish_now();
        let loaded = load_keyboard(&protocol, &geometry, &mut |event| {
            if let LoadEvent::Phase(phase) = event {
                self.reading = Some(phase);
                self.publish_now();
            }
        });
        self.reading = None;
        self.dirty = true;
        let loaded = loaded.inspect_err(|err| log::warn!("{}: {err}", device.info.product_name)).ok()?;
        let held = self.keyboard.as_deref()?;
        if loaded.connection_warning.is_some() && loaded.connection_warning != held.connection_warning {
            return None;
        }
        let mut keyboard = Keyboard::from_loaded(&loaded).ok()?;
        if keyboard.uid() != held.uid() {
            return None;
        }
        if let Some(definition) = &held.sideloaded {
            keyboard.apply_definition(definition).ok()?;
        }
        Some(keyboard)
    }
}
