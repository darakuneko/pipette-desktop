// SPDX-License-Identifier: GPL-2.0-or-later
//! The blocking report exchange the protocol runs over, and the delay it uses
//! between attempts.

use std::ops::Deref;
use std::sync::Arc;
use std::time::Duration;

use pipette_hid::{HidError, HidService};
use pipette_protocol::Report;

/// One open keyboard. Calls block and are answered in the order made.
pub trait Transport {
    /// Sends one report (at most 32 bytes, zero-padded) and waits for the
    /// 32-byte response.
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError>;
}

impl Transport for HidService {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        HidService::send_receive(self, data)
    }
}

impl<T: Transport + ?Sized> Transport for &T {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        (**self).send_receive(data)
    }
}

impl<T: Transport + ?Sized> Transport for Arc<T> {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        (**self).send_receive(data)
    }
}

/// The probe handle of a [`HidService`] (`&HidService` or
/// `Arc<HidService>`), closed on drop.
pub struct ProbeHandle<S: Deref<Target = HidService>> {
    service: S,
    id: u32,
}

impl<S: Deref<Target = HidService>> ProbeHandle<S> {
    /// See [`HidService::probe_open`].
    pub fn open(
        service: S,
        vendor_id: u16,
        product_id: u16,
        serial_number: Option<&str>,
    ) -> Result<Self, HidError> {
        let id = service.probe_open(vendor_id, product_id, serial_number)?;
        Ok(Self { service, id })
    }
}

impl<S: Deref<Target = HidService>> Transport for ProbeHandle<S> {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        self.service.probe_send_receive(self.id, data)
    }
}

impl<S: Deref<Target = HidService>> Drop for ProbeHandle<S> {
    fn drop(&mut self) {
        self.service.probe_close(self.id);
    }
}

/// The delay between attempts. Any `Fn(Duration)` closure is one, so tests do
/// not wait.
pub trait Sleeper: Send + Sync {
    fn sleep(&self, duration: Duration);
}

/// Blocks the calling thread.
#[derive(Clone, Copy, Debug, Default)]
pub struct ThreadSleeper;

impl Sleeper for ThreadSleeper {
    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

impl<F: Fn(Duration) + Send + Sync> Sleeper for F {
    fn sleep(&self, duration: Duration) {
        self(duration);
    }
}
