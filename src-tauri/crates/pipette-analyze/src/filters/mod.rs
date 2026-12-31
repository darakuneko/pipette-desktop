// SPDX-License-Identifier: GPL-2.0-or-later
//! The filter state of an Analyze pane (`analyze-filters.ts` and
//! `useAnalyzeFilters.ts`): its choices, their defaults, the normalization of
//! the scopes, reading it from a settings file or a saved condition and
//! writing it back. `pipette-keyboard-data` checks what a settings file may
//! hold.

use std::collections::HashSet;

mod pane;
mod payload;
mod state;
mod write_back;

pub use pane::*;
pub use payload::*;
pub use state::*;

/// A choice stored as a string.
macro_rules! choice {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $text:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
        pub enum $name {
            #[default]
            $($variant,)+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            /// The stored form, also the last part of the option's i18n key.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }

            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|c| c.as_str() == name)
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }
    };
}

choice! {
    /// The tabs of a pane; the first is the one it opens on.
    AnalysisTab {
        Summary = "summary",
        Wpm = "wpm",
        Interval = "interval",
        Activity = "activity",
        KeyHeatmap = "keyHeatmap",
        Ergonomics = "ergonomics",
        Bigrams = "bigrams",
        LayoutComparison = "layoutComparison",
        Layer = "layer",
        ByApp = "byApp",
    }
}

choice! {
    /// Which of the two exclusive minute tags the filter row drives.
    FilterDimension { App = "app", TypingTest = "typingTest", }
}

choice! { HeatmapNormalization { Absolute = "absolute", PerHour = "perHour", ShareOfTotal = "shareOfTotal", } }
choice! { HeatmapMode { Count = "count", Speed = "speed", Duration = "duration", } }
choice! { AggregateMode { Cell = "cell", Char = "char", } }
choice! { KeyGroupFilter { All = "all", Char = "char", Modifier = "modifier", LayerOp = "layerOp", } }
choice! { WpmViewMode { TimeSeries = "timeSeries", TimeOfDay = "timeOfDay", } }
choice! { IntervalUnit { Sec = "sec", Ms = "ms", } }
choice! { IntervalViewMode { TimeSeries = "timeSeries", Distribution = "distribution", } }
choice! {
    /// The section the interval distribution shows, left to right.
    DistributionSection { Interval = "interval", Duration = "duration", TappingTerm = "tappingTerm", }
}
choice! { ActivityMetric { Keystrokes = "keystrokes", Wpm = "wpm", Sessions = "sessions", } }
choice! { ActivityView { Grid = "grid", Calendar = "calendar", } }
choice! {
    CalendarNormalization {
        Absolute = "absolute",
        ShareOfWeekly = "shareOfWeekly",
        ShareOfTotal = "shareOfTotal",
    }
}
choice! { LayerViewMode { Keystrokes = "keystrokes", Activations = "activations", } }
choice! { ErgonomicsViewMode { Snapshot = "snapshot", Learning = "learning", } }
choice! { LearningPeriod { Week = "week", Month = "month", } }

/// The month counts the activity calendar offers.
pub const ACTIVITY_CALENDAR_MONTHS_TO_SHOW: [u32; 4] = [1, 3, 6, 12];

/// Whose data a chart shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum DeviceScope {
    #[default]
    Own,
    All,
    /// Another device's machine hash.
    Hash(String),
}

/// The most device scopes a filter holds.
pub const MAX_DEVICE_SCOPES: usize = 1;

const HASH_PREFIX: &str = "hash:";

impl DeviceScope {
    /// `own`, `all` or `hash:<machine hash>`.
    pub fn select_value(&self) -> String {
        match self {
            Self::Own => "own".to_owned(),
            Self::All => "all".to_owned(),
            Self::Hash(hash) => format!("{HASH_PREFIX}{hash}"),
        }
    }

    pub fn from_select_value(value: &str) -> Option<Self> {
        match value {
            "own" => Some(Self::Own),
            "all" => Some(Self::All),
            _ => value
                .strip_prefix(HASH_PREFIX)
                .filter(|hash| !hash.is_empty())
                .map(|hash| Self::Hash(hash.to_owned())),
        }
    }
}

impl serde::Serialize for DeviceScope {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        match self {
            Self::Own => serializer.serialize_str("own"),
            Self::All => serializer.serialize_str("all"),
            Self::Hash(hash) => {
                let mut s = serializer.serialize_struct("HashDeviceScope", 2)?;
                s.serialize_field("kind", "hash")?;
                s.serialize_field("machineHash", hash)?;
                s.end()
            }
        }
    }
}

/// The scope charts that show one device use.
pub fn primary_device_scope(scopes: &[DeviceScope]) -> DeviceScope {
    scopes.first().cloned().unwrap_or_default()
}

/// At least one scope, no repeats, `all` alone, at most
/// [`MAX_DEVICE_SCOPES`].
pub fn normalize_device_scopes(input: &[DeviceScope]) -> Vec<DeviceScope> {
    if input.is_empty() {
        return vec![DeviceScope::Own];
    }
    if input.contains(&DeviceScope::All) {
        return vec![DeviceScope::All];
    }
    let mut unique: Vec<DeviceScope> = Vec::new();
    for scope in input {
        if unique.len() < MAX_DEVICE_SCOPES && !unique.contains(scope) {
            unique.push(scope.clone());
        }
    }
    unique
}

/// Trimmed names without blanks or repeats, in their order.
pub fn normalize_app_scopes<S: AsRef<str>>(input: &[S]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for name in input {
        // `String.prototype.trim` also strips a byte order mark.
        let trimmed =
            name.as_ref().trim_matches(|c: char| c.is_whitespace() && c != '\u{85}' || c == '\u{feff}');
        if !trimmed.is_empty() && seen.insert(trimmed) {
            out.push(trimmed.to_owned());
        }
    }
    out
}

/// The interval distribution reads this device only: the all-devices query
/// already merges the quartiles.
pub fn distribution_forces_own_device(view_mode: IntervalViewMode) -> bool {
    view_mode == IntervalViewMode::Distribution
}
