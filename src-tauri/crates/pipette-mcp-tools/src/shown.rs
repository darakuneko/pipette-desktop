// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard whose keymap Pipette is showing: the connected one. An opened
//! file or a definition alone does not count.

use std::sync::Arc;

use pipette_session::{Connection, Keyboard, Mode, Snapshot};

use crate::Result;

/// The uid of a keyboard that was never read.
const EMPTY_UID: &str = "0x0";

pub(crate) const NO_KEYBOARD: &str = "No keyboard's keymap is shown in Pipette. Select a keyboard from the device list in Pipette to show its keymap.";

#[derive(Clone)]
pub(crate) struct Shown {
    pub snapshot: Arc<Snapshot>,
    pub keyboard: Arc<Keyboard>,
    /// The USB product name.
    pub device_name: String,
    pub uid: String,
}

pub(crate) fn shown(snapshot: Arc<Snapshot>) -> Option<Shown> {
    let Connection::Connected { device, mode: Mode::Device } = &snapshot.connection else { return None };
    let device_name = device.info.product_name.clone();
    let keyboard = Arc::clone(snapshot.keyboard.as_ref()?);
    let uid = keyboard.uid();
    (uid != EMPTY_UID).then_some(Shown { snapshot, keyboard, device_name, uid })
}

pub(crate) fn require(shown: Option<Shown>) -> Result<Shown> {
    shown.ok_or_else(|| NO_KEYBOARD.to_owned())
}
