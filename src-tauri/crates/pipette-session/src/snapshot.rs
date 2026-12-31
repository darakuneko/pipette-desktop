// SPDX-License-Identifier: GPL-2.0-or-later
//! What a user interface sees of the session: an immutable value, shared as
//! `Arc<Snapshot>`, with a revision that goes up with every change.

use std::collections::BTreeSet;
use std::sync::Arc;

use pipette_layout::KeyboardLayout;
use pipette_vial::LoadPhase;

use crate::history::Entry;
use crate::keyboard::{Keyboard, Mode};
use crate::ports::Device;
use crate::settings::KeyboardSettings;

/// Why opening a keyboard or a file failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConnectionError {
    #[error("The device list could not be read")]
    DeviceListFailed,
    #[error("The device could not be opened")]
    DeviceOpenFailed,
    #[error("The keyboard is not Vial compatible")]
    NotVialCompatible,
    #[error("The keyboard could not be read")]
    DeviceLoadFailed,
    #[error("The definition is not a keyboard definition")]
    SideloadInvalidDefinition,
    #[error("The definition could not be read")]
    SideloadFailed,
    #[error("The file could not be loaded")]
    LoadFailed,
    #[error("This file format is not supported")]
    VilV1NotSupported,
    /// Another keyboard or file is open or being opened.
    #[error("A keyboard is already open")]
    Busy,
    /// Disconnected, unplugged or quitting before it was open.
    #[error("Opening was cancelled")]
    Cancelled,
}

impl ConnectionError {
    /// The translation key of the errors a user is shown.
    pub fn key(self) -> Option<&'static str> {
        Some(match self {
            Self::DeviceListFailed => "error.deviceListFailed",
            Self::DeviceOpenFailed => "error.deviceOpenFailed",
            Self::NotVialCompatible => "error.notVialCompatible",
            Self::DeviceLoadFailed => "error.deviceLoadFailed",
            Self::SideloadInvalidDefinition => "error.sideloadInvalidDefinition",
            Self::SideloadFailed => "error.sideloadFailed",
            Self::LoadFailed => "error.loadFailed",
            Self::VilV1NotSupported => "error.vilV1NotSupported",
            Self::Busy | Self::Cancelled => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectStage {
    Opening,
    /// The keyboard was left in an unlock sequence, which has to be finished
    /// before it can be read.
    Unlocking,
    Loading(LoadPhase),
    /// Waiting for the keyboard's files and the favorites from the cloud.
    Syncing,
    /// The first download of the language and theme packs.
    PullingPacks,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Disconnected,
    Connecting {
        device: Device,
        stage: ConnectStage,
    },
    Connected {
        device: Device,
        mode: Mode,
    },
    /// The user's disconnect is locking and closing the keyboard.
    Disconnecting {
        device: Device,
    },
}

impl Connection {
    pub fn device(&self) -> Option<&Device> {
        match self {
            Self::Disconnected => None,
            Self::Connecting { device, .. }
            | Self::Connected { device, .. }
            | Self::Disconnecting { device } => Some(device),
        }
    }

    pub fn mode(&self) -> Option<Mode> {
        match self {
            Self::Connected { mode, .. } => Some(*mode),
            _ => None,
        }
    }
}

/// The unlock prompt while it is open. It ends by unlocking or by the
/// keyboard going away.
#[derive(Clone, Debug)]
pub struct UnlockPrompt {
    /// The keyboard to draw the positions on; `None` when its definition
    /// could not be read.
    pub layout: Option<Arc<KeyboardLayout>>,
    /// The (row, col) positions to hold.
    pub keys: Vec<(u8, u8)>,
    /// Opened to edit a macro.
    pub macro_warning: bool,
    /// Ticks done out of `total`; `total` is 0 before the first answer.
    pub progress: u8,
    pub total: u8,
}

/// A typing test or the compact typing view, which watch the matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypingMode {
    Test,
    View,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatrixView {
    pub tester: bool,
    pub typing: Option<TypingMode>,
    /// The keys down, while the tester or a typing mode is on.
    pub pressed: BTreeSet<(u32, u32)>,
    /// Every key seen down since the tester was entered.
    pub ever_pressed: BTreeSet<(u32, u32)>,
}

/// One poll of the matrix, as [`crate::SessionHandle::subscribe_matrix`]
/// gives it.
#[derive(Clone, Debug)]
pub struct MatrixSample {
    /// When it was read, on the wall clock.
    pub at_ms: u64,
    /// The connection it is of ([`Snapshot::generation`]).
    pub generation: u64,
    pub pressed: Arc<BTreeSet<(u32, u32)>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecordingView {
    /// Recording a connected keyboard: what the tray shows.
    pub recording: bool,
    pub keystrokes: u64,
    pub keystrokes_per_minute: u64,
    /// In a typing mode: the base layer, or a higher one a held key switched
    /// to.
    pub active_layer: u32,
}

/// The tops of the undo and redo stacks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryView {
    pub undo: Option<Arc<Entry>>,
    pub redo: Option<Arc<Entry>>,
}

/// An opened `.pipette` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileView {
    pub label: String,
    /// Edited since it was opened or saved.
    pub unsaved: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub revision: u64,
    /// Goes up with every connect and every file or definition opened.
    pub generation: u64,
    pub devices: Arc<Vec<Device>>,
    pub connection: Connection,
    /// A request is being retried because the keyboard does not answer.
    pub not_responding: bool,
    pub error: Option<ConnectionError>,
    /// A cloud download for the connected keyboard is running.
    pub syncing: bool,
    /// The open keyboard is being read anew: the part being read.
    pub reading: Option<LoadPhase>,
    pub keyboard: Option<Arc<Keyboard>>,
    pub settings: Option<Arc<KeyboardSettings>>,
    pub unlock: Option<Arc<UnlockPrompt>>,
    pub matrix: Arc<MatrixView>,
    pub history: HistoryView,
    pub recording: RecordingView,
    /// Changes when a file was applied, or an apply failed without being
    /// rolled back.
    pub restore_seq: u64,
    /// Counts the edits.
    pub activity: u64,
    pub file: Option<FileView>,
}

impl Snapshot {
    /// The typing mode the keyboard was last left in, to be entered once
    /// after it is opened ([`crate::SessionHandle::set_typing_mode`] asks for
    /// the unlock it needs). `None` while the unlock status of a locked
    /// keyboard is not known, so that nothing is asked for in vain.
    pub fn typing_mode_to_restore(&self) -> Option<TypingMode> {
        let keyboard = self.keyboard.as_ref()?;
        let settings = self.settings.as_ref()?;
        if self.connection.mode() != Some(Mode::Device) || !keyboard.unlock_status_known() {
            return None;
        }
        match settings.prefs.view_mode {
            "typingTest" => Some(TypingMode::Test),
            "typingView" => Some(TypingMode::View),
            _ => None,
        }
    }
}
