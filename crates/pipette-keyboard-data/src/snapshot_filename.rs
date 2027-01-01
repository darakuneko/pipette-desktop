// SPDX-License-Identifier: GPL-2.0-or-later
//! Snapshot file names (`src/shared/snapshot-filename.ts`). The names are
//! built by the snapshot store; this adds what a list shows.

pub use pipette_keyboard_stores::{
    MAX_SNAPSHOT_DEVICE_NAME_BYTES, build_snapshot_filename, cap_snapshot_device_name,
};

const SNAPSHOT_FILE_EXTENSION: &str = ".pipette";

/// The name shown for a snapshot without a label: the stored name without
/// the `_{id}` part.
pub fn snapshot_filename_for_display(filename: &str, id: &str) -> String {
    let suffix = format!("_{id}{SNAPSHOT_FILE_EXTENSION}");
    match filename.strip_suffix(&suffix) {
        Some(stem) if !id.is_empty() => format!("{stem}{SNAPSHOT_FILE_EXTENSION}"),
        _ => filename.to_owned(),
    }
}
