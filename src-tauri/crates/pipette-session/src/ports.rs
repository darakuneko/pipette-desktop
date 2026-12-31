// SPDX-License-Identifier: GPL-2.0-or-later
//! What the session needs from outside: the keyboard, the settings files, the
//! app config, the cloud sync and the typing recorder. None of them may call
//! back into the session synchronously.

use std::path::Path;

use pipette_hid::{HIDRAW_CLASS_DIR, HidError, HidService, Interface, device_place};
use pipette_js_json::Value;
use pipette_protocol::Report;

/// One listed keyboard. Two of one model differ only in their path.
pub type Device = Interface;

/// The HID side. Calls block. [`HidService`] is the application's.
pub trait DevicePort: Send + Sync {
    fn list_devices(&self) -> Result<Vec<Device>, HidError>;
    /// Closes what is open, then opens exactly `device`; `false` when it is
    /// gone.
    fn open_device(&self, device: &Device) -> Result<bool, HidError>;
    fn close_device(&self);
    /// False once the open device has gone.
    fn is_device_open(&self) -> Result<bool, HidError>;
    /// One exchange. After each timeout `again` is asked, with the attempts
    /// made, whether to send once more.
    fn send_receive(&self, data: &[u8], again: &mut dyn FnMut(u32) -> bool) -> Result<Report, HidError>;
    /// Sends without waiting for the answer.
    fn send(&self, data: &[u8]) -> Result<(), HidError>;
    /// Looks, without sending or waiting, whether a keyboard that was asked to
    /// catch up has answered; `true` when the answer was found just now.
    fn caught_up(&self) -> bool;
    fn probe_open(&self, device: &Device) -> Result<u32, HidError>;
    fn probe_send_receive(&self, id: u32, data: &[u8]) -> Result<Report, HidError>;
    fn probe_close(&self, id: u32);
    /// Where `device` is plugged in, when the system tells it. The device is
    /// not opened.
    fn place(&self, device: &Device) -> Option<String>;
}

impl DevicePort for HidService {
    fn list_devices(&self) -> Result<Vec<Device>, HidError> {
        self.list_interfaces()
    }

    fn open_device(&self, device: &Device) -> Result<bool, HidError> {
        self.open_interface(device)
    }

    fn close_device(&self) {
        HidService::close_device(self);
    }

    fn is_device_open(&self) -> Result<bool, HidError> {
        HidService::is_device_open(self)
    }

    fn send_receive(&self, data: &[u8], again: &mut dyn FnMut(u32) -> bool) -> Result<Report, HidError> {
        self.send_receive_while(data, again)
    }

    fn send(&self, data: &[u8]) -> Result<(), HidError> {
        HidService::send(self, data)
    }

    fn caught_up(&self) -> bool {
        HidService::caught_up(self)
    }

    fn probe_open(&self, device: &Device) -> Result<u32, HidError> {
        self.probe_open_interface(device)
    }

    fn probe_send_receive(&self, id: u32, data: &[u8]) -> Result<Report, HidError> {
        HidService::probe_send_receive(self, id, data)
    }

    fn probe_close(&self, id: u32) {
        HidService::probe_close(self, id);
    }

    fn place(&self, device: &Device) -> Option<String> {
        device_place(Path::new(HIDRAW_CLASS_DIR), &device.path)
    }
}

/// A settings file as read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsText {
    /// `None` when there is no readable file.
    pub content: Option<String>,
    /// What a write of a text built from this read names.
    pub etag: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteOutcome {
    Written,
    /// The file changed since the read; nothing was written.
    Conflict,
}

/// The files kept per keyboard.
pub trait KeyboardFiles: Send + Sync {
    fn read_settings(&self, uid: &str) -> Result<SettingsText, String>;
    fn write_settings(&self, uid: &str, content: &str, etag: &str) -> Result<WriteOutcome, String>;
    /// Creates the keyboard's directory, which alone marks it as stored here.
    fn ensure_dir(&self, uid: &str) -> Result<(), String>;
    /// Names a keyboard from its USB product name, when it has no name.
    fn name_if_missing(&self, uid: &str, product_name: &str);
}

/// The app config.
pub trait AppSettings: Send + Sync {
    fn get(&self, key: &str) -> Option<Value>;
    fn set(&self, key: &str, value: Value) -> Result<(), String>;
}

/// What a connect-time download covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadScope {
    /// The favorites and everything of one keyboard.
    FavoritesAndKeyboard(String),
    /// The language and theme packs.
    Packs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncOutcome {
    Completed,
    /// Some units failed.
    Partial,
    /// Another pass was running, or there were no credentials.
    Skipped,
    /// The pass failed.
    Failed,
}

/// Given the outcome of a pass, from any thread. Dropping it unused counts as
/// [`SyncOutcome::Failed`].
pub type SyncDone = Box<dyn FnOnce(SyncOutcome) + Send>;

pub trait CloudSync: Send + Sync {
    /// Starts a download and returns at once.
    fn download(&self, scope: DownloadScope, done: SyncDone);
}

/// The typing analytics. Events and flushes are applied in the order of the
/// calls, and no call blocks on them.
pub trait TypingRecorder: Send + Sync {
    /// One analytics event, with its keyboard.
    fn event(&self, event: Value);
    /// Closes the keyboard's sessions and writes them.
    fn flush(&self, uid: &str);
    /// The layout and keymap at the start of a record session.
    fn keymap_snapshot(&self, snapshot: Value);
}
