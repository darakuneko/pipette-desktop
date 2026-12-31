// SPDX-License-Identifier: GPL-2.0-or-later
//! The analytics tools. Every read is narrowed by device and time only: the
//! tools answer for all typing and never name an app, a typing material or a
//! run.

mod compare;
mod keys;
mod volume;

use pipette_analyze::filters::{FingerAssignments, finger_assignments_from_value};
use pipette_analyze::snapshot::KeymapSnapshot;
use pipette_keycodes::KeycodeTable;
use pipette_stats::RangeMs;
use pipette_typing_analytics::keymap_snapshots::get_keymap_snapshot_for_range;
use pipette_typing_analytics_db::ScopeFilters;
use serde_json::{Map, Value, json};

use crate::args::{self, Args, as_args};
use crate::{McpTools, Result};

/// Which devices' typing a read takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Devices {
    /// Every synced computer.
    All,
    /// This computer only.
    Own,
}

impl Devices {
    fn parse(args: &Args) -> Result<Self> {
        match args.get("device_scope").filter(|v| !v.is_null()) {
            None => Ok(Self::All),
            Some(v) if v == "all" => Ok(Self::All),
            Some(v) if v == "own" => Ok(Self::Own),
            Some(_) => Err("device_scope must be all or own".into()),
        }
    }

    pub(crate) fn hash(self, own: &str) -> Option<&str> {
        (self == Self::Own).then_some(own)
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Own => "own",
        }
    }
}

/// The keyboard, devices and period of a call.
#[derive(Debug, Clone)]
pub(crate) struct Period {
    pub args: Args,
    pub uid: String,
    pub devices: Devices,
    pub range: RangeMs,
}

fn iso(ms: f64) -> String {
    pipette_time::iso_8601_millis(ms as i64)
}

impl Period {
    /// The answer's description of the query, to which `rest` is added.
    pub(crate) fn describe(&self, rest: Value) -> Value {
        let mut out = Map::new();
        out.insert("uid".into(), self.uid.clone().into());
        out.insert("from".into(), iso(self.range.from_ms).into());
        out.insert("to".into(), iso(self.range.to_ms).into());
        out.insert("deviceScope".into(), self.devices.name().into());
        if let Value::Object(rest) = rest {
            out.extend(rest);
        }
        Value::Object(out)
    }
}

/// The reads pass no filter.
pub(crate) fn unfiltered() -> ScopeFilters {
    ScopeFilters::default()
}

impl McpTools {
    fn period(&self, args: &Value, default_range: &str) -> Result<Period> {
        let args = as_args(args)?;
        let uid = self.uid(&args)?;
        let range = args::range(&args, &self.zone, self.now(), default_range)?;
        let devices = Devices::parse(&args)?;
        Ok(Period { args, uid, devices, range })
    }

    /// The keyboard and device scope of the tools that read their own
    /// window.
    fn uid_and_devices(&self, args: &Value) -> Result<(String, Devices)> {
        let args = as_args(args)?;
        Ok((self.uid(&args)?, Devices::parse(&args)?))
    }

    /// The table the recorded keycodes are read with: the shown keyboard's,
    /// else the one without a keyboard.
    fn keycode_table(&self) -> KeycodeTable {
        self.shown().map_or_else(KeycodeTable::default, |s| s.keyboard.table.clone())
    }

    /// The keymap snapshot recorded for the period: the keycodes and layout
    /// the counts were typed on; `None` when none was.
    async fn keymap_snapshot(&self, period: &Period) -> Result<Option<KeymapSnapshot>> {
        let user_data = self.services.analytics.user_data().to_path_buf();
        let (uid, range) = (period.uid.clone(), period.range);
        self.analytics(move |_, own| {
            let value = get_keymap_snapshot_for_range(&user_data, &uid, own, range.from_ms, range.to_ms)
                .map_err(|e| e.to_string())?;
            Ok(KeymapSnapshot::from_value(&value))
        })
        .await
    }

    async fn required_snapshot(&self, period: &Period) -> Result<KeymapSnapshot> {
        self.keymap_snapshot(period).await?.ok_or_else(|| {
            "No keymap was recorded for this keyboard in the range, so per-key data has no layout.".into()
        })
    }

    /// The user's finger assignments of the keyboard (Analyze settings).
    fn finger_overrides(&self, uid: &str) -> Result<FingerAssignments> {
        let settings = self.settings(uid)?;
        let analyze = settings.get("analyze").and_then(pipette_js_json::Value::as_object);
        Ok(finger_assignments_from_value(analyze.and_then(|a| a.get("fingerAssignments"))))
    }

    pub(crate) async fn list_keyboards(&self) -> Result<Value> {
        let keyboards =
            self.analytics(|db, _| db.keyboards_with_typing_data().map_err(|e| e.to_string())).await?;
        let keyboards: Vec<Value> =
            keyboards.iter().map(|k| json!({ "uid": k.uid, "name": k.product_name })).collect();
        Ok(json!({ "keyboards": keyboards }))
    }
}
