// SPDX-License-Identifier: GPL-2.0-or-later
//! The keys of the virtual keyboard, held from outside for the end-to-end
//! tests (the Tauri app's `dev_virtual_device_*` commands). Only a build with
//! the development tools has this, and it listens only when
//! `PIPETTE_DEV_VIRTUAL_CONTROL` names a socket to make.
//!
//! One JSON object per line: `{"press":[row,col]}`, `{"release":[row,col]}`,
//! `{"releaseAll":true}`, `{"unlockCounterMax":n}`; `{}` changes nothing.
//! Each is answered with `{"ok":true,"unlocked":bool}`.

use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};

use pipette_hid::VirtualDeviceController;
use pipette_js_json::Value;

const SOCKET_VARIABLE: &str = "PIPETTE_DEV_VIRTUAL_CONTROL";

pub(super) fn listen(controller: VirtualDeviceController) {
    let Some(path) = std::env::var_os(SOCKET_VARIABLE) else { return };
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(err) => {
            log::error!("The virtual keyboard cannot be controlled: {err}");
            return;
        }
    };
    let spawned = std::thread::Builder::new().name("virtual-control".to_owned()).spawn(move || {
        for stream in listener.incoming().flatten() {
            serve(stream, &controller);
        }
    });
    if let Err(err) = spawned {
        log::error!("The virtual keyboard cannot be controlled: {err}");
    }
}

/// The position of `[row, col]`.
fn position(value: &Value) -> Option<(i32, i32)> {
    let Value::Array(items) = value else { return None };
    let number = |value: &Value| match value {
        Value::Number(n) => Some(*n as i32),
        _ => None,
    };
    Some((number(items.first()?)?, number(items.get(1)?)?))
}

fn apply(line: &str, controller: &VirtualDeviceController) -> Option<()> {
    let value = pipette_js_json::parse(line).ok()?;
    for (key, argument) in value.as_object()?.iter() {
        match key.as_str()? {
            "press" => {
                let (row, col) = position(argument)?;
                controller.press_key(row, col);
            }
            "release" => {
                let (row, col) = position(argument)?;
                controller.release_key(row, col);
            }
            "releaseAll" => controller.release_all(),
            "unlockCounterMax" => match argument {
                Value::Number(n) => controller.set_unlock_counter_max(*n as i32),
                _ => return None,
            },
            _ => return None,
        }
    }
    Some(())
}

fn serve(stream: UnixStream, controller: &VirtualDeviceController) {
    let Ok(mut reply) = stream.try_clone() else { return };
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        let ok = apply(&line, controller).is_some();
        let unlocked = controller.get_state().unlocked;
        if writeln!(reply, r#"{{"ok":{ok},"unlocked":{unlocked}}}"#).is_err() {
            return;
        }
    }
}
