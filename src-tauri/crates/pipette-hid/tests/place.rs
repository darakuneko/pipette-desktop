// SPDX-License-Identifier: GPL-2.0-or-later
//! Where a hidraw device is plugged in, read from a sysfs-like directory.

#![allow(clippy::unwrap_used)]

use std::ffi::CString;
use std::fs;
use std::path::Path;

use pipette_hid::device_place;

/// A class directory with the `uevent` of `node` holding `uevent`.
fn class(node: &str, uevent: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let device = dir.path().join(node).join("device");
    fs::create_dir_all(&device).unwrap();
    fs::write(device.join("uevent"), uevent).unwrap();
    dir
}

fn place(dir: &Path, path: &str) -> Option<String> {
    device_place(dir, &CString::new(path).unwrap())
}

#[test]
fn the_place_is_the_hid_phys_of_the_node() {
    let dir = class(
        "hidraw3",
        "DRIVER=hid-generic\nHID_ID=0003:00005049:00000001\nHID_PHYS=usb-0000:00:14.0-2/input1\nHID_UNIQ=\n",
    );
    assert_eq!(place(dir.path(), "/dev/hidraw3").as_deref(), Some("usb-0000:00:14.0-2/input1"));
    assert_eq!(place(dir.path(), "/dev/hidraw4"), None);
}

#[test]
fn a_node_that_tells_no_place_has_none() {
    for uevent in ["", "HID_UNIQ=x\n", "HID_PHYS=\n"] {
        assert_eq!(place(class("hidraw0", uevent).path(), "/dev/hidraw0"), None, "{uevent:?}");
    }
}

#[test]
fn only_a_hidraw_node_is_looked_up() {
    let dir = class("hidraw0", "HID_PHYS=here\n");
    for path in [
        "pipette:virtual-device",
        "DevSrvsID:4294970000",
        "/dev/hidraw-probe",
        "/dev/hidraw",
        "hidraw0",
        "/tmp/hidraw0",
    ] {
        assert_eq!(place(dir.path(), path), None, "{path}");
    }
}
