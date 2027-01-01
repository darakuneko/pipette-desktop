// SPDX-License-Identifier: GPL-2.0-or-later
//! Where a device is plugged in. Linux numbers the hidraw nodes, the paths
//! hidapi lists, in the order devices appear; the place stays the same for a
//! keyboard left in its port.

use std::ffi::CStr;
use std::fs;
use std::path::Path;

/// Where Linux keeps what it tells about each hidraw node.
pub const HIDRAW_CLASS_DIR: &str = "/sys/class/hidraw";

/// The `HID_PHYS` of the device listed at `path`, read from its `uevent`
/// under `class_dir` ([`HIDRAW_CLASS_DIR`]); `None` for a path that is not a
/// hidraw node, as on other systems, and when nothing tells it. Over
/// Bluetooth it names the adapter, so two keyboards can share one. Only the
/// sysfs file is read: the device is not opened.
pub fn device_place(class_dir: &Path, path: &CStr) -> Option<String> {
    let node = path.to_str().ok()?.strip_prefix("/dev/")?;
    let number = node.strip_prefix("hidraw")?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let uevent = fs::read_to_string(class_dir.join(node).join("device/uevent")).ok()?;
    let place = uevent.lines().find_map(|line| line.strip_prefix("HID_PHYS="))?;
    (!place.is_empty()).then(|| place.to_owned())
}
