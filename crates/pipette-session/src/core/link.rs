// SPDX-License-Identifier: GPL-2.0-or-later
//! The protocol's transports: the main connection, with how long each kind of
//! request waits for the keyboard, and a probe of another keyboard.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use pipette_hid::HidError;
use pipette_protocol::Report;
use pipette_vial::Transport;

use crate::clock::Clock;
use crate::ports::{Device, DevicePort};
use crate::shared::Shared;

/// How a request treats a keyboard that does not answer, and a disconnect
/// or quit asked for meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Policy {
    /// A write of the user's: retried while nobody has given up. After that
    /// each request is sent once, and after one of those fails, none.
    Edit,
    /// Polls, and the lock on the way out: sent once, whatever was asked.
    Once,
    /// Reading a keyboard: not sent at all once given up on.
    Read,
}

/// The open keyboard.
pub(crate) struct Link {
    device: Arc<dyn DevicePort>,
    shared: Arc<Shared>,
    clock: Arc<dyn Clock>,
    policy: Policy,
}

impl Link {
    pub(crate) fn new(
        device: Arc<dyn DevicePort>,
        shared: Arc<Shared>,
        clock: Arc<dyn Clock>,
        policy: Policy,
    ) -> Self {
        Self { device, shared, clock, policy }
    }
}

impl Transport for Link {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        let shared = &self.shared;
        let given_up = match self.policy {
            Policy::Edit => shared.cut.load(Ordering::SeqCst),
            Policy::Once => false,
            Policy::Read => shared.aborting(),
        };
        if given_up {
            return Err(HidError::NotOpen);
        }
        let result = self.device.send_receive(data, &mut |_| {
            if self.policy == Policy::Once || shared.aborting() {
                return false;
            }
            shared.set_not_responding(true);
            true
        });
        shared.set_not_responding(false);
        match &result {
            Ok(_) => {
                shared.silent.store(0, Ordering::SeqCst);
                shared.broken.store(0, Ordering::SeqCst);
                shared.last_answer.store(self.clock.monotonic_ms(), Ordering::SeqCst);
            }
            Err(err) => {
                match err {
                    HidError::ReadTimeout => {
                        shared.silent.fetch_add(1, Ordering::SeqCst);
                        shared.silences.fetch_add(1, Ordering::SeqCst);
                        if self.policy == Policy::Edit {
                            shared.unconfirmed.store(true, Ordering::SeqCst);
                        }
                    }
                    HidError::NotOpen => {}
                    _ => drop(shared.broken.fetch_add(1, Ordering::SeqCst)),
                }
                if self.policy == Policy::Edit && shared.aborting() {
                    shared.cut.store(true, Ordering::SeqCst);
                }
            }
        }
        result
    }
}

/// The probe handle, closed on drop.
pub(crate) struct ProbeLink {
    device: Arc<dyn DevicePort>,
    shared: Arc<Shared>,
    id: u32,
}

impl ProbeLink {
    pub(crate) fn open(
        device: Arc<dyn DevicePort>,
        shared: Arc<Shared>,
        target: &Device,
    ) -> Result<Self, HidError> {
        let id = device.probe_open(target)?;
        Ok(Self { device, shared, id })
    }
}

impl Transport for ProbeLink {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        if self.shared.aborting() {
            return Err(HidError::NotOpen);
        }
        self.device.probe_send_receive(self.id, data)
    }
}

impl Drop for ProbeLink {
    fn drop(&mut self) {
        self.device.probe_close(self.id);
    }
}
