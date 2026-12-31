// SPDX-License-Identifier: GPL-2.0-or-later
//! Connecting the last used keyboard once at launch
//! (`useSessionRestore.ts`).

use pipette_js_json::{Object, Value};

use crate::ports::Device;

/// How long the last keyboard is looked for.
pub const SESSION_RESTORE_TIMEOUT_MS: u64 = 10_000;

/// `lastDevice` of the app config.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    /// Never empty.
    pub serial_number: Option<String>,
    /// The path it was listed at, which tells apart keyboards of one model.
    pub path: Option<String>,
    /// Where it was plugged in, which chooses before the path does: Linux
    /// numbers its paths anew at each start.
    pub place: Option<String>,
}

fn path_of(device: &Device) -> String {
    device.path.to_string_lossy().into_owned()
}

impl LastDevice {
    pub fn of(device: &Device, place: Option<String>) -> Self {
        let serial = Some(device.info.serial_number.clone()).filter(|s| !s.is_empty());
        Self {
            vendor_id: device.info.vendor_id,
            product_id: device.info.product_id,
            serial_number: serial,
            path: Some(path_of(device)).filter(|p| !p.is_empty()),
            place: place.filter(|p| !p.is_empty()),
        }
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        let id = |key: &str| match object.get(key) {
            Some(Value::Number(n)) if n.fract() == 0.0 && (0.0..=65535.0).contains(n) => Some(*n as u16),
            _ => None,
        };
        let text =
            |key: &str| object.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
        Some(Self {
            vendor_id: id("vendorId")?,
            product_id: id("productId")?,
            serial_number: text("serialNumber"),
            path: text("path"),
            place: text("place"),
        })
    }

    pub fn to_value(&self) -> Value {
        let mut object = Object::new();
        object.insert("vendorId", Value::Number(f64::from(self.vendor_id)));
        object.insert("productId", Value::Number(f64::from(self.product_id)));
        if let Some(serial) = &self.serial_number {
            object.insert("serialNumber", Value::from(serial.as_str()));
        }
        if let Some(path) = &self.path {
            object.insert("path", Value::from(path.as_str()));
        }
        if let Some(place) = &self.place {
            object.insert("place", Value::from(place.as_str()));
        }
        Value::Object(object)
    }

    /// The device with these ids, and this serial number when one is stored.
    /// Of several, another keyboard of the model is not taken for it: where
    /// the remembered one and the listed ones have a place, only a sole one at
    /// that place (over Bluetooth two can report the same one), else only the
    /// one at the remembered path. `place_of` tells where a device is.
    pub fn find<'a>(
        &self,
        devices: &'a [Device],
        place_of: &dyn Fn(&Device) -> Option<String>,
    ) -> Option<&'a Device> {
        let matching: Vec<&Device> = devices
            .iter()
            .filter(|d| {
                d.info.vendor_id == self.vendor_id
                    && d.info.product_id == self.product_id
                    && self.serial_number.as_ref().is_none_or(|s| *s == d.info.serial_number)
            })
            .collect();
        if let [only] = matching[..] {
            return Some(only);
        }
        if let Some(place) = &self.place {
            let places: Vec<Option<String>> = matching.iter().map(|d| place_of(d)).collect();
            if places.iter().any(Option::is_some) {
                let mut there = matching.iter().zip(&places).filter(|(_, at)| at.as_ref() == Some(place));
                return match (there.next(), there.next()) {
                    (Some((only, _)), None) => Some(*only),
                    _ => None,
                };
            }
        }
        matching.into_iter().find(|d| self.path.as_deref() == Some(path_of(d).as_str()))
    }
}

/// Decided once, from the settings as they were at launch.
#[derive(Debug)]
pub struct SessionRestore {
    target: Option<LastDevice>,
    deadline_ms: u64,
}

impl SessionRestore {
    pub fn new(enabled: bool, last: Option<LastDevice>, now_ms: u64) -> Self {
        Self { target: last.filter(|_| enabled), deadline_ms: now_ms + SESSION_RESTORE_TIMEOUT_MS }
    }

    /// The device to connect, at most once.
    pub fn on_devices(
        &mut self,
        devices: &[Device],
        now_ms: u64,
        place_of: &dyn Fn(&Device) -> Option<String>,
    ) -> Option<Device> {
        if now_ms >= self.deadline_ms {
            self.target = None;
        }
        let found = self.target.as_ref()?.find(devices, place_of)?.clone();
        self.target = None;
        Some(found)
    }

    /// Puts the deadline off by time in which nothing looked for devices:
    /// the computer slept.
    pub fn postpone(&mut self, ms: u64) {
        self.deadline_ms = self.deadline_ms.saturating_add(ms);
    }

    /// Something was opened by hand.
    pub fn give_up(&mut self) {
        self.target = None;
    }
}
