// SPDX-License-Identifier: GPL-2.0-or-later
//! What the services tell the user interface on their own, and the sink a
//! shell receives it through. Each event has the name and payload of its
//! `IpcChannels` entry (src/shared/ipc/channels.ts), which a WebView shell
//! forwards as they are; a native shell matches on the variants.

use pipette_sync::format::SyncFormatStatus;
use pipette_sync_runtime::{SyncDirection, SyncProgress, SyncStatus};
use serde::Serialize;

/// `IpcChannels.SYNC_PENDING_STATUS`: whether any sync unit is pending.
pub const SYNC_PENDING_STATUS: &str = "sync:pending-status";

/// `IpcChannels.SYNC_FORMAT_STATUS_CHANGED`: the sync-format status of the
/// update banner changed (`None` once forgotten).
pub const SYNC_FORMAT_STATUS_CHANGED: &str = "sync:format-status-changed";

/// `IpcChannels.SYNC_PROGRESS`: a sync pass's progress (`SyncProgress`).
pub const SYNC_PROGRESS: &str = "sync:progress";

/// `IpcChannels.SYNC_UNIT_APPLIED`: a sync merge rewrote a unit's local
/// files (`{ syncUnit }`).
pub const SYNC_UNIT_APPLIED: &str = "sync:unit-applied";

/// `IpcChannels.I18N_PACK_CHANGED`: the language packs changed outside the
/// page's own calls.
pub const I18N_PACK_CHANGED: &str = "i18n-pack:changed";

/// `IpcChannels.THEME_PACK_CHANGED`: a theme pack was imported, renamed,
/// reordered, deleted or linked to the Hub.
pub const THEME_PACK_CHANGED: &str = "theme-pack:changed";

/// One event of the services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Whether any sync unit is pending, after a change of the pending units.
    SyncPendingStatus(bool),
    /// The sync-format status of the update banner changed; `None` once
    /// forgotten.
    SyncFormatStatusChanged(Option<SyncFormatStatus>),
    /// A sync pass's progress, the preflight's blocked reports included.
    SyncProgress(SyncProgress),
    /// A sync merge rewrote the local files of a unit.
    SyncUnitApplied { sync_unit: String },
    /// The language packs changed outside the user interface's own calls.
    I18nPackChanged,
    /// The theme packs changed.
    ThemePackChanged,
}

impl Event {
    /// The `IpcChannels` name of the event.
    pub fn name(&self) -> &'static str {
        match self {
            Self::SyncPendingStatus(_) => SYNC_PENDING_STATUS,
            Self::SyncFormatStatusChanged(_) => SYNC_FORMAT_STATUS_CHANGED,
            Self::SyncProgress(_) => SYNC_PROGRESS,
            Self::SyncUnitApplied { .. } => SYNC_UNIT_APPLIED,
            Self::I18nPackChanged => I18N_PACK_CHANGED,
            Self::ThemePackChanged => THEME_PACK_CHANGED,
        }
    }

    /// The payload of the event's channel, serialized as the page reads it.
    pub fn payload(&self) -> Payload<'_> {
        match self {
            Self::SyncPendingStatus(pending) => Payload::Pending(*pending),
            Self::SyncFormatStatusChanged(status) => Payload::FormatStatus(*status),
            Self::SyncProgress(progress) => Payload::Progress(ProgressPayload::from(progress)),
            Self::SyncUnitApplied { sync_unit } => Payload::UnitApplied(UnitApplied { sync_unit }),
            Self::I18nPackChanged | Self::ThemePackChanged => Payload::Empty(()),
        }
    }
}

/// Where the services send their events. Called from any thread, so an
/// implementation hands the event on rather than doing work in place.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: Event);
}

/// The payload of an [`Event`]; it serializes as its content alone.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Payload<'a> {
    Pending(bool),
    FormatStatus(Option<SyncFormatStatus>),
    Progress(ProgressPayload<'a>),
    UnitApplied(UnitApplied<'a>),
    /// `null`.
    Empty(()),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitApplied<'a> {
    sync_unit: &'a str,
}

/// `SyncProgress` of src/shared/types/sync.ts; the absent fields are left
/// out.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressPayload<'a> {
    direction: &'static str,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sync_unit: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failed_units: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
}

fn direction_name(direction: SyncDirection) -> &'static str {
    match direction {
        SyncDirection::Upload => "upload",
        SyncDirection::Download => "download",
    }
}

impl<'a> From<&'a SyncProgress> for ProgressPayload<'a> {
    fn from(p: &'a SyncProgress) -> Self {
        let status = match p.status {
            SyncStatus::Idle => "idle",
            SyncStatus::Syncing => "syncing",
            SyncStatus::Error => "error",
            SyncStatus::Success => "success",
            SyncStatus::Partial => "partial",
        };
        Self {
            direction: direction_name(p.direction),
            status,
            message: p.message.as_deref(),
            sync_unit: p.sync_unit.as_deref(),
            current: p.current,
            total: p.total,
            failed_units: p.failed_units.as_deref(),
            reason: p.reason.map(|reason| reason.as_str()),
        }
    }
}

#[cfg(test)]
mod tests {
    use pipette_sync_runtime::SyncCredentialFailureReason;
    use serde_json::json;

    use super::*;

    #[test]
    fn sends_progress_in_the_shape_of_sync_progress() {
        let progress = SyncProgress {
            message: Some("sync.readiness.decryptFailed".into()),
            reason: Some(SyncCredentialFailureReason::DecryptFailed),
            ..SyncProgress::new(SyncDirection::Download, SyncStatus::Error)
        };
        assert_eq!(
            serde_json::to_value(ProgressPayload::from(&progress)).unwrap(),
            json!({ "direction": "download", "status": "error", "message": "sync.readiness.decryptFailed", "reason": "decryptFailed" })
        );
        let unit = SyncProgress {
            sync_unit: Some("favorites/macro".into()),
            current: Some(1),
            total: Some(3),
            failed_units: Some(vec!["x".into()]),
            ..SyncProgress::new(SyncDirection::Upload, SyncStatus::Partial)
        };
        assert_eq!(
            serde_json::to_value(ProgressPayload::from(&unit)).unwrap(),
            json!({ "direction": "upload", "status": "partial", "syncUnit": "favorites/macro", "current": 1, "total": 3, "failedUnits": ["x"] })
        );
    }

    #[test]
    fn each_event_has_the_name_and_payload_of_its_channel() {
        let progress = SyncProgress::new(SyncDirection::Upload, SyncStatus::Syncing);
        for (event, name, payload) in [
            (Event::SyncPendingStatus(true), "sync:pending-status", "true"),
            (Event::SyncFormatStatusChanged(None), "sync:format-status-changed", "null"),
            (Event::SyncProgress(progress), "sync:progress", r#"{"direction":"upload","status":"syncing"}"#),
            (
                Event::SyncUnitApplied { sync_unit: "favorites/macro".into() },
                "sync:unit-applied",
                r#"{"syncUnit":"favorites/macro"}"#,
            ),
            (Event::I18nPackChanged, "i18n-pack:changed", "null"),
            (Event::ThemePackChanged, "theme-pack:changed", "null"),
        ] {
            assert_eq!(event.name(), name);
            assert_eq!(serde_json::to_string(&event.payload()).unwrap(), payload, "{name}");
        }
    }
}
