// SPDX-License-Identifier: GPL-2.0-or-later
//! What the tools ask of the application around them: the user's approval of
//! a change, the file the user saves an export to, and the notices of what
//! they wrote. Also the cancellation of a call.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pipette_session::Keyboard;
use serde::Serialize;
use tokio::sync::Notify;
use tokio::time::Instant;

/// What a port answers later.
pub type Answer<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyChange {
    pub layer: u32,
    pub row: u32,
    pub col: u32,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValueChange {
    pub label: String,
    pub before: String,
    pub after: String,
}

/// The group of a section; its translation key is under
/// `mcp.approval.section`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SectionTitle {
    LayerNames,
    Fingers,
    Encoders,
    TapDance,
    Combo,
    KeyOverride,
    AltRepeatKey,
    Macros,
    QmkSettings,
    LayoutOptions,
    LayoutKeys,
    Lighting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Section {
    pub title: SectionTitle,
    pub changes: Vec<ValueChange>,
}

/// A caution shown above the buttons, a key under `mcp.approval.caution`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Caution {
    TappingTerm,
}

/// What a write would change. Every list holds only what changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApprovalRequest {
    pub tool: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<KeyChange>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sections: Option<Vec<Section>>,
    /// A backup is saved before the write.
    pub backup: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caution: Option<Caution>,
}

/// How a request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// By the user, or by auto approval.
    Approved,
    Rejected,
    /// A newer request took its place.
    Superseded,
    /// The keyboard went away.
    Disconnected,
    /// The caller stopped waiting.
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Vil,
    Pdf,
    KeymapC,
}

/// A keymap to save to a file the user chooses.
#[derive(Debug)]
pub struct Export {
    pub format: ExportFormat,
    /// Without an extension.
    pub file_name: String,
    /// The file's text; `None` for a PDF, which is drawn from `keyboard`.
    pub text: Option<String>,
    pub keyboard: Arc<Keyboard>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exported {
    Saved(Option<String>),
    /// The user closed the dialog.
    Cancelled,
    Failed(String),
}

/// What a tool wrote that a view may be showing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    /// The settings file of a keyboard, as after a sync merge.
    Settings(String),
    /// The saved layouts of a keyboard.
    Snapshots(String),
    PracticeTexts,
    /// The lighting of the open keyboard was saved on it.
    Lighting,
}

/// The application around the tools. No method may wait for the main thread:
/// the tools run on the services' runtime.
pub trait AppPort: Send + Sync {
    /// Shows `request`, a change of the keyboard named `keyboard`, and
    /// resolves with how it ended. With auto approval it resolves at once
    /// and the request shows as being written. When `cancel` is cancelled
    /// the request is taken down.
    fn approve(&self, request: ApprovalRequest, keyboard: String, cancel: Cancel) -> Answer<Outcome>;

    /// The approved request ended, written or failed.
    fn approval_done(&self);

    /// Brings the window up and saves the export where the user chooses.
    fn export(&self, export: Export) -> Answer<Exported>;

    fn changed(&self, changed: Changed);

    /// Whether the application began to quit: nothing may be written then.
    fn quitting(&self) -> bool;
}

#[derive(Default)]
struct Flag {
    set: AtomicBool,
    told: Notify,
}

/// Whether the caller of a call stopped waiting, or its time ran out.
#[derive(Clone, Default)]
pub struct Cancel {
    flags: Vec<Arc<Flag>>,
    deadline: Option<Instant>,
}

impl Cancel {
    pub fn new() -> Self {
        Self { flags: vec![Arc::default()], deadline: None }
    }

    /// Cancels this and what was made from it.
    pub fn cancel(&self) {
        if let Some(own) = self.flags.last() {
            own.set.store(true, Ordering::SeqCst);
            own.told.notify_waiters();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.flags.iter().any(|f| f.set.load(Ordering::SeqCst))
            || self.deadline.is_some_and(|at| Instant::now() >= at)
    }

    /// One that is cancelled with this one, and can be cancelled alone.
    pub fn child(&self) -> Self {
        let mut child = self.clone();
        child.flags.push(Arc::default());
        child
    }

    /// One that is also cancelled after `time`.
    pub(crate) fn within(&self, time: Duration) -> Self {
        let at = Instant::now() + time;
        Self { flags: self.flags.clone(), deadline: Some(self.deadline.map_or(at, |d| d.min(at))) }
    }

    /// Resolves once cancelled.
    pub async fn cancelled(&self) {
        // Looked at again at intervals, which also covers the deadline and
        // the flags this one was made from.
        while !self.is_cancelled() {
            match self.flags.last() {
                Some(own) => {
                    drop(tokio::time::timeout(Duration::from_millis(50), own.told.notified()).await);
                }
                None => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    }
}
