// SPDX-License-Identifier: GPL-2.0-or-later
//! The application without its windows: the connection to a keyboard, every
//! edit of it and their undo history, the unlock, the matrix poll, the
//! typing record and the keyboard's settings.
//!
//! One owner thread ([`spawn`]) runs the device work in order. A user
//! interface holds a [`SessionHandle`]: its methods send a command and return
//! a [`Ticket`], and [`SessionHandle::subscribe`] delivers an immutable
//! [`Snapshot`] after every change. Nothing here draws, and everything
//! outside (the keyboard, the files, the app config, the cloud sync, the
//! analytics and the clock) is given as an argument ([`SessionDeps`]).

mod apply_prompt;
mod auto_advance;
mod auto_lock;
mod clock;
mod core;
mod handle;
mod history;
mod keyboard;
mod ports;
mod recording;
mod restore;
pub mod services_adapter;
mod settings;
mod shared;
mod snapshot;
mod ticket;
mod typing_run;

pub use crate::core::{
    Applied, ApplyError, BatchResult, BulkWriteError, DEVICE_POLL_INTERVAL_MS, DynamicEntry, EditError,
    EditResult, EncoderWrite, EntriesResult, KeyWrite, LightingChange, MATRIX_POLL_INTERVAL_MS,
    MAX_FAILED_REQUESTS, SessionDeps, SetKeysOptions, SyncReadiness,
};
pub use apply_prompt::{Confirmed, Finished, KeymapApplyPrompt, PendingApply, QWERTY_LAYOUT_ID};
pub use auto_advance::{
    AfterPick, PopoverStep, SelectionEpoch, after_pick, after_popover_confirm, next_advance_key,
    paste_targets, resolve_keycode, selectable_keys, sort_by_view_matrix, view_position,
};
pub use auto_lock::{AutoLock, AutoLockInputs};
pub use clock::{Clock, ManualClock, SystemClock};
pub use handle::{Driver, KeyboardCommands, SessionHandle, spawn};
pub use history::{
    BatchOrder, Change, Direction, Entry, History, MaskPart, Step, changes_in_order, keycode_at_place,
    order_batch, still_holds,
};
pub use keyboard::{Capabilities, Keyboard, Mode, Slot};
pub use pipette_vial::ProbeResult;
pub use ports::{
    AppSettings, CloudSync, Device, DevicePort, DownloadScope, KeyboardFiles, SettingsText, SyncDone,
    SyncOutcome, TypingRecorder, WriteOutcome,
};
pub use recording::{KeystrokeCounter, RecordTarget};
pub use restore::{LastDevice, SESSION_RESTORE_TIMEOUT_MS, SessionRestore};
pub use settings::{
    AnalyzeUpdate, KeyQueue, KeyboardSettings, MAX_PATCH_ATTEMPTS, NewFileDefaults, PatchError, ReloadHold,
    SettingsChange, app_defaults, patch_settings_file, read_settings_values,
};
pub use snapshot::{
    ConnectStage, Connection, ConnectionError, FileView, HistoryView, MatrixSample, MatrixView,
    RecordingView, Snapshot, TypingMode, UnlockPrompt,
};
pub use ticket::{Closed, Reply, Ticket, ticket};
pub use typing_run::TypingRun;
