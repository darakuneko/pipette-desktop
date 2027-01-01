// SPDX-License-Identifier: GPL-2.0-or-later
//! Macros, tap dances, combos, key overrides and alt repeat keys as the
//! picker's square tiles and the hover bubble show them (TileGrids.tsx,
//! hover-entry.ts, hover-entry-content.ts, entry-flag-names.ts,
//! macro-action-format.ts).

use std::sync::Arc;

use pipette_i18n::{Args, Catalog};
use pipette_js_json::Value;
pub use pipette_keyboard_data::MacroAction;
use pipette_keycodes::KeycodeTable;
pub use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    Macro,
    TapDance,
    Combo,
    KeyOverride,
    AltRepeatKey,
}

impl EntryKind {
    pub const ALL: [EntryKind; 5] = [
        EntryKind::Macro,
        EntryKind::TapDance,
        EntryKind::Combo,
        EntryKind::KeyOverride,
        EntryKind::AltRepeatKey,
    ];

    /// The picker tab whose tiles show the kind.
    pub const fn tab(self) -> &'static str {
        match self {
            Self::Macro => "macro",
            Self::TapDance => "tapDance",
            Self::Combo => "combo",
            Self::KeyOverride => "keyOverride",
            Self::AltRepeatKey => "altRepeatKey",
        }
    }

    pub fn of_tab(tab: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.tab() == tab)
    }

    /// The start of a tile's element id, followed by its index.
    pub const fn tile_prefix(self) -> &'static str {
        match self {
            Self::Macro => "macro-tile",
            Self::TapDance => "td-tile",
            Self::Combo => "combo-tile",
            Self::KeyOverride => "ko-tile",
            Self::AltRepeatKey => "arep-tile",
        }
    }
}

/// The keyboard's entries. A kind that is `None` has no tiles; its tab shows
/// its keycodes only.
#[derive(Clone, Debug, Default)]
pub struct Entries {
    pub macros: Option<Arc<[Vec<MacroAction>]>>,
    pub tap_dance: Option<Arc<[TapDanceEntry]>>,
    pub combo: Option<Arc<[ComboEntry]>>,
    pub key_override: Option<Arc<[KeyOverrideEntry]>>,
    pub alt_repeat_key: Option<Arc<[AltRepeatKeyEntry]>>,
}

fn some<T>(list: &Option<Arc<[T]>>) -> Option<&[T]> {
    list.as_deref().filter(|list| !list.is_empty())
}

pub fn tap_dance_configured(e: &TapDanceEntry) -> bool {
    e.on_tap != 0 || e.on_hold != 0 || e.on_double_tap != 0 || e.on_tap_hold != 0
}

pub fn combo_configured(e: &ComboEntry) -> bool {
    e.key1 != 0 || e.key2 != 0
}

/// A disabled entry that still has keys counts as configured.
pub fn key_override_configured(e: &KeyOverrideEntry) -> bool {
    e.enabled || e.trigger_key != 0 || e.replacement_key != 0
}

/// A disabled entry that still has keys counts as configured.
pub fn alt_repeat_key_configured(e: &AltRepeatKeyEntry) -> bool {
    e.enabled || e.last_key != 0 || e.alt_key != 0
}

impl Entries {
    /// How many tiles the kind has; `None` without tiles.
    pub fn count(&self, kind: EntryKind) -> Option<usize> {
        match kind {
            // A keyboard without macros still replaces the keycodes.
            EntryKind::Macro => self.macros.as_ref().map(|list| list.len()),
            EntryKind::TapDance => some(&self.tap_dance).map(<[_]>::len),
            EntryKind::Combo => some(&self.combo).map(<[_]>::len),
            EntryKind::KeyOverride => some(&self.key_override).map(<[_]>::len),
            EntryKind::AltRepeatKey => some(&self.alt_repeat_key).map(<[_]>::len),
        }
    }

    /// Whether the entry exists and has something to show.
    pub fn configured(&self, kind: EntryKind, index: usize) -> bool {
        match kind {
            EntryKind::Macro => {
                self.macros.as_ref().and_then(|list| list.get(index)).is_some_and(|m| !m.is_empty())
            }
            EntryKind::TapDance => {
                some(&self.tap_dance).and_then(|list| list.get(index)).is_some_and(tap_dance_configured)
            }
            EntryKind::Combo => {
                some(&self.combo).and_then(|list| list.get(index)).is_some_and(combo_configured)
            }
            EntryKind::KeyOverride => {
                some(&self.key_override).and_then(|list| list.get(index)).is_some_and(key_override_configured)
            }
            EntryKind::AltRepeatKey => some(&self.alt_repeat_key)
                .and_then(|list| list.get(index))
                .is_some_and(alt_repeat_key_configured),
        }
    }
}

const MACRO_PREFIXES: [&str; 5] = ["Tx", "T", "D", "U", "W"];

pub fn macro_prefix(action: &MacroAction) -> &'static str {
    let at = match action {
        MacroAction::Text(_) => 0,
        MacroAction::Tap(_) => 1,
        MacroAction::Down(_) => 2,
        MacroAction::Up(_) => 3,
        MacroAction::Delay(_) => 4,
    };
    MACRO_PREFIXES[at]
}

/// One line for a macro action, in full.
pub fn macro_label(table: &KeycodeTable, action: &MacroAction) -> String {
    match action {
        MacroAction::Text(text) => text.to_string_lossy().into_owned(),
        MacroAction::Delay(delay) => {
            format!("{}ms", pipette_js_json::js_string(Some(&Value::Number(*delay))))
        }
        MacroAction::Tap(codes) | MacroAction::Down(codes) | MacroAction::Up(codes) => {
            let labels: Vec<String> = codes.iter().map(|code| table.code_to_label(*code)).collect();
            labels.join(" ")
        }
    }
}

/// The most macro actions a tile lists.
pub const MAX_TILE_ACTIONS: usize = 6;
/// The tiles of a row.
pub const TILE_COLUMNS: usize = 12;
pub const TILE_GAP: f64 = 4.;

/// The macro lines that fit a square tile in a grid `width` design pixels
/// wide (`useMacroFitLines`).
pub fn macro_fit_lines(width: f64) -> usize {
    let tile = (width - TILE_GAP * (TILE_COLUMNS - 1) as f64) / TILE_COLUMNS as f64;
    // Border, padding and the space under the index label.
    let content = tile - 2. - 4. - 12. - 4.;
    let lines = (content / 12.375).floor();
    (lines.max(1.) as usize).min(MAX_TILE_ACTIONS)
}

/// What a square tile says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryTile {
    /// The name in the corner.
    pub name: String,
    pub configured: bool,
    /// `false` for a configured entry that is turned off.
    pub enabled: bool,
    /// Prefix and value; none for an entry that is not configured.
    pub lines: Vec<(String, String)>,
    /// The macro actions left out.
    pub more: usize,
}

/// The tile of an entry. `fit` is [`macro_fit_lines`] of the grid.
pub fn entry_tile(
    table: &KeycodeTable,
    entries: &Entries,
    kind: EntryKind,
    index: usize,
    fit: usize,
) -> EntryTile {
    let configured = entries.configured(kind, index);
    let name = match kind {
        EntryKind::Macro => format!("M{index}"),
        EntryKind::TapDance => format!("TD({index})"),
        _ => index.to_string(),
    };
    let mut tile = EntryTile { name, configured, enabled: true, lines: Vec::new(), more: 0 };
    if !configured {
        return tile;
    }
    let keys = |fields: &[(&str, u16)]| {
        fields
            .iter()
            .map(|(prefix, code)| {
                let value = if *code != 0 { table.code_to_label(*code) } else { String::new() };
                ((*prefix).to_owned(), value)
            })
            .collect::<Vec<_>>()
    };
    match kind {
        EntryKind::Macro => {
            let actions =
                entries.macros.as_deref().and_then(|list| list.get(index)).map_or(&[][..], Vec::as_slice);
            let shown = if actions.len() <= fit { actions.len() } else { fit.saturating_sub(1) };
            tile.more = actions.len() - shown;
            tile.lines = actions[..shown]
                .iter()
                .map(|action| (macro_prefix(action).to_owned(), macro_label(table, action)))
                .collect();
        }
        EntryKind::TapDance => {
            if let Some(e) = some(&entries.tap_dance).and_then(|list| list.get(index)) {
                tile.lines = keys(&[
                    ("T", e.on_tap),
                    ("H", e.on_hold),
                    ("DT", e.on_double_tap),
                    ("TH", e.on_tap_hold),
                ]);
            }
        }
        EntryKind::Combo => {
            if let Some(e) = some(&entries.combo).and_then(|list| list.get(index)) {
                tile.lines =
                    keys(&[("K1", e.key1), ("K2", e.key2), ("K3", e.key3), ("K4", e.key4), ("O", e.output)]);
            }
        }
        EntryKind::KeyOverride => {
            if let Some(e) = some(&entries.key_override).and_then(|list| list.get(index)) {
                tile.enabled = e.enabled;
                tile.lines = keys(&[("T", e.trigger_key), ("R", e.replacement_key)]);
            }
        }
        EntryKind::AltRepeatKey => {
            if let Some(e) = some(&entries.alt_repeat_key).and_then(|list| list.get(index)) {
                tile.enabled = e.enabled;
                tile.lines = keys(&[("L", e.last_key), ("A", e.alt_key)]);
            }
        }
    }
    tile
}

/// Modifier names by bit, low bit first.
pub const MODIFIER_NAMES: [&str; 8] = ["LCtrl", "LShift", "LAlt", "LGui", "RCtrl", "RShift", "RAlt", "RGui"];
/// Layers a key override's layer mask can hold.
pub const LAYER_MASK_COUNT: u32 = 16;

/// The option names by bit, low bit first.
pub const KEY_OVERRIDE_OPTIONS: [&str; 6] = [
    "ActivationTriggerDown",
    "ActivationRequired",
    "ActivationNegativeModUp",
    "OneShot",
    "NoReregister",
    "NoUnregisterOnOther",
];
pub const ALT_REPEAT_KEY_OPTIONS: [&str; 3] = ["DefaultToThisAltKey", "Bidirectional", "IgnoreModHandedness"];

fn set_names(mask: u32, names: &[&str]) -> Vec<String> {
    let set = names.iter().enumerate().filter(|(bit, _)| mask & (1 << bit) != 0);
    set.map(|(_, name)| (*name).to_owned()).collect()
}

/// What the hover bubble shows for an entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoverContent {
    pub title: String,
    /// A field name column and a value column; else a short action letter
    /// before each value (macros).
    pub table: bool,
    pub rows: Vec<(String, String)>,
}

/// `None` for an entry that is missing or not configured.
pub fn hover_content(
    catalog: &Catalog,
    table: &KeycodeTable,
    entries: &Entries,
    kind: EntryKind,
    index: usize,
) -> Option<HoverContent> {
    if !entries.configured(kind, index) {
        return None;
    }
    let t = |key: &str| catalog.t(key, &Args::new());
    let title = |key: &str| catalog.t(key, &Args::new().with("index", index as f64));
    let none = t("editor.hoverDetails.none");
    let key = |code: u16| if code != 0 { table.code_to_label(code) } else { none.clone() };
    let list = |items: Vec<String>, separator: &str| {
        if items.is_empty() { none.clone() } else { items.join(separator) }
    };
    let on_off = |on: bool| t(if on { "editor.hoverDetails.on" } else { "editor.hoverDetails.off" });
    let row = |label: &str, value: String| (t(label), value);
    let content = match kind {
        EntryKind::Macro => {
            let actions = entries.macros.as_deref()?.get(index)?;
            let rows = actions.iter();
            HoverContent {
                title: format!("M{index}"),
                table: false,
                rows: rows.map(|a| (macro_prefix(a).to_owned(), macro_label(table, a))).collect(),
            }
        }
        EntryKind::TapDance => {
            let e = entries.tap_dance.as_deref()?.get(index)?;
            HoverContent {
                title: title("editor.tapDance.editTitle"),
                table: true,
                rows: vec![
                    row("editor.tapDance.onTap", key(e.on_tap)),
                    row("editor.tapDance.onHold", key(e.on_hold)),
                    row("editor.tapDance.onDoubleTap", key(e.on_double_tap)),
                    row("editor.tapDance.onTapHold", key(e.on_tap_hold)),
                    row("editor.tapDance.tappingTerm", e.tapping_term.to_string()),
                ],
            }
        }
        EntryKind::Combo => {
            let e = entries.combo.as_deref()?.get(index)?;
            let mut rows: Vec<(String, String)> = [e.key1, e.key2, e.key3, e.key4]
                .into_iter()
                .enumerate()
                .map(|(i, code)| {
                    let args = Args::new().with("number", (i + 1) as f64);
                    (catalog.t("editor.combo.key", &args), key(code))
                })
                .collect();
            rows.push(row("editor.combo.output", key(e.output)));
            HoverContent { title: title("editor.combo.editTitle"), table: true, rows }
        }
        EntryKind::KeyOverride => {
            let e = entries.key_override.as_deref()?.get(index)?;
            let layers = (0..LAYER_MASK_COUNT).filter(|bit| u32::from(e.layers) & (1 << bit) != 0);
            let mods = |mask: u8| list(set_names(mask.into(), &MODIFIER_NAMES), " ");
            HoverContent {
                title: title("editor.keyOverride.editTitle"),
                table: true,
                rows: vec![
                    row("editor.keyOverride.enabled", on_off(e.enabled)),
                    row("editor.keyOverride.triggerKey", key(e.trigger_key)),
                    row("editor.keyOverride.replacementKey", key(e.replacement_key)),
                    row("editor.keyOverride.layers", list(layers.map(|l| l.to_string()).collect(), ", ")),
                    row("editor.keyOverride.triggerMods", mods(e.trigger_mods)),
                    row("editor.keyOverride.negativeMods", mods(e.negative_mods)),
                    row("editor.keyOverride.suppressedMods", mods(e.suppressed_mods)),
                    row(
                        "editor.keyOverride.options",
                        list(set_names(e.options.into(), &KEY_OVERRIDE_OPTIONS), ", "),
                    ),
                ],
            }
        }
        EntryKind::AltRepeatKey => {
            let e = entries.alt_repeat_key.as_deref()?.get(index)?;
            HoverContent {
                title: title("editor.altRepeatKey.editTitle"),
                table: true,
                rows: vec![
                    row("editor.altRepeatKey.enabled", on_off(e.enabled)),
                    row("editor.altRepeatKey.lastKey", key(e.last_key)),
                    row("editor.altRepeatKey.altKey", key(e.alt_key)),
                    row(
                        "editor.altRepeatKey.allowedMods",
                        list(set_names(e.allowed_mods.into(), &MODIFIER_NAMES), " "),
                    ),
                    row(
                        "editor.altRepeatKey.options",
                        list(set_names(e.options.into(), &ALT_REPEAT_KEY_OPTIONS), ", "),
                    ),
                ],
            }
        }
    };
    Some(content)
}
