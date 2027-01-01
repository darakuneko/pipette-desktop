// SPDX-License-Identifier: GPL-2.0-or-later
//! The tools this server declares. Each is answered by the app (its kinds
//! are pipette_mcp_wire::TOOLS); a tool is added with one entry here and
//! one there.

use std::sync::Arc;

use rmcp::model::{JsonObject, Tool, ToolAnnotations};

pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    /// The JSON Schema of the arguments, an object schema.
    pub input_schema: &'static str,
}

const NO_ARGUMENTS: &str = r#"{"type":"object","properties":{},"additionalProperties":false}"#;

/// The argument schemas share these properties; each macro gives one
/// property as a JSON text fragment.
macro_rules! uid_prop {
    () => {
        r#""uid":{"type":"string","description":"The keyboard's uid (see list_keyboards). Default: the keyboard shown in Pipette's keymap editor."}"#
    };
}
macro_rules! range_prop {
    ($default:literal) => {
        concat!(
            r#""range":{"description":"The period: 7d, 30d, 90d or all, or {since, until} local dates (YYYY-MM-DD, both inclusive; until defaults to today). Default: "#,
            $default,
            r#".","oneOf":[{"type":"string","enum":["7d","30d","90d","all"]},{"type":"object","properties":{"since":{"type":"string","pattern":"^\\d{4}-\\d{2}-\\d{2}$"},"until":{"type":"string","pattern":"^\\d{4}-\\d{2}-\\d{2}$"}},"required":["since"],"additionalProperties":false}]}"#
        )
    };
}
macro_rules! scope_prop {
    () => {
        r#""device_scope":{"type":"string","enum":["all","own"],"description":"all: typing from every synced computer (default); own: this computer only."}"#
    };
}
macro_rules! limit_prop {
    ($default:literal, $max:literal) => {
        concat!(
            r#""limit":{"type":"integer","minimum":1,"maximum":"#,
            $max,
            r#","description":"How many entries each ranked list returns (default "#,
            $default,
            r#")."}"#
        )
    };
}
macro_rules! layer_prop {
    ($what:literal) => {
        concat!(r#""layer":{"type":"integer","minimum":0,"maximum":31,"description":""#, $what, r#""}"#)
    };
}
macro_rules! object_schema {
    ($first:expr $(, $rest:expr)* $(,)?) => {
        concat!(r#"{"type":"object","properties":{"#, $first, $(",", $rest,)* r#"},"additionalProperties":false}"#)
    };
    ($first:expr $(, $rest:expr)* ; $required:expr) => {
        concat!(
            r#"{"type":"object","properties":{"#, $first, $(",", $rest,)*
            r#"},"required":["#, $required, r#"],"additionalProperties":false}"#
        )
    };
}
macro_rules! index_prop {
    () => {
        r#""index":{"type":"integer","minimum":0,"description":"The entry's index (see get_dynamic_entries)."}"#
    };
}

const UID_ONLY: &str = object_schema!(uid_prop!());
const ANALYTICS: &str = object_schema!(uid_prop!(), range_prop!("30d"), scope_prop!());

pub const TOOLS: &[ToolDef] = &[
    ToolDef {
        name: "ping",
        description: "Checks that Pipette is running with its MCP integration on and answering. Returns { pong: true }.",
        input_schema: NO_ARGUMENTS,
    },
    ToolDef {
        name: "list_keyboards",
        description: "Lists the keyboards that have typing data: { keyboards: [{ uid, name }] }. Use a uid to read the analytics of a keyboard whose keymap Pipette is not showing.",
        input_schema: NO_ARGUMENTS,
    },
    ToolDef {
        name: "get_status",
        description: "The keyboard whose keymap Pipette is showing (selected from Pipette's device list): name, uid, Vial protocol, layer count, matrix size, and whether it is locked (null while unknown). The other keyboard tools act on this keyboard. Returns { shown: false } when no keyboard's keymap is shown; a keyboard only listed on the device selection screen is not included.",
        input_schema: NO_ARGUMENTS,
    },
    ToolDef {
        name: "get_keymap",
        description: "The keymap of the keyboard shown in Pipette's keymap editor. keys lists the physical keys once ({ row, col, x, y, w } in key units, the current layout options applied, encoders left out); each layer's keycodes is a list of QMK ids in the same order as keys. Also the layer names.",
        input_schema: object_schema!(layer_prop!("Only this layer. Default: every layer.")),
    },
    ToolDef {
        name: "get_dynamic_entries",
        description: "The tap dance, combo, key override and alt repeat key entries of the keyboard shown in Pipette's keymap editor, keycodes as QMK ids, with the entry counts the firmware supports. Mods and options are the firmware's bit masks.",
        input_schema: NO_ARGUMENTS,
    },
    ToolDef {
        name: "get_macros",
        description: "The macros of the keyboard shown in Pipette's keymap editor, in the .vil text form: each macro a list of actions [\"text\", \"...\"], [\"tap\"|\"down\"|\"up\", \"KC_...\", ...] or [\"delay\", ms].",
        input_schema: NO_ARGUMENTS,
    },
    ToolDef {
        name: "get_qmk_settings",
        description: "The QMK settings that the keyboard shown in Pipette's keymap editor supports (TAPPING_TERM, Magic, mouse keys, ...): { tab, title, qsid, value } with min and max for numbers, bit for flags.",
        input_schema: NO_ARGUMENTS,
    },
    ToolDef {
        name: "get_lighting",
        description: "The lighting type and current values of the keyboard shown in Pipette's keymap editor (backlight, RGB light or VialRGB with its supported modes).",
        input_schema: NO_ARGUMENTS,
    },
    ToolDef {
        name: "get_encoders",
        description: "The encoder keycodes per layer (cw, ccw as QMK ids) of the keyboard shown in Pipette's keymap editor.",
        input_schema: NO_ARGUMENTS,
    },
    ToolDef {
        name: "get_layout_options",
        description: "The layout options (split space, ISO enter, ...) of the keyboard shown in Pipette's keymap editor and the chosen value of each.",
        input_schema: NO_ARGUMENTS,
    },
    ToolDef {
        name: "get_typing_summary",
        description: "Typing totals for a period: keystrokes, active minutes, active days, WPM, backspace percent, sessions (count, total and average minutes) and peaks. Aggregates only: no app names, typing-test runs or raw keystrokes.",
        input_schema: ANALYTICS,
    },
    ToolDef {
        name: "get_wpm_trend",
        description: "WPM and keystrokes per day or per week (weeks start on Monday). At most 120 points, the latest kept (truncated says so). Default range: 90d.",
        input_schema: object_schema!(
            uid_prop!(),
            range_prop!("90d"),
            scope_prop!(),
            r#""granularity":{"type":"string","enum":["day","week"],"description":"Default: day."}"#,
        ),
    },
    ToolDef {
        name: "get_key_heatmap",
        description: "Keystrokes per key and layer, placed with the keymap recorded for the period: per layer the total and the most pressed keys { row, col, keycode, count, tap, hold }, top 30 by default (at most 200).",
        input_schema: object_schema!(
            uid_prop!(),
            range_prop!("30d"),
            scope_prop!(),
            layer_prop!("Only this layer. Default: every layer with keystrokes."),
            limit_prop!("30", "200"),
        ),
    },
    ToolDef {
        name: "get_bigram_stats",
        description: "Key pairs typed in a row: the most frequent and the slowest (at least 20 samples), each with the two keycodes, the fingers typing them, the count and the average interval in ms. Top 20 each by default (at most 100).",
        input_schema: object_schema!(
            uid_prop!(),
            range_prop!("30d"),
            scope_prop!(),
            limit_prop!("20", "100")
        ),
    },
    ToolDef {
        name: "get_ergonomics",
        description: "Share of keystrokes per finger, hand and row (number, top, home, bottom, thumb, function), with the user's finger assignments, and the same-finger bigram rate with its count per finger.",
        input_schema: ANALYTICS,
    },
    ToolDef {
        name: "get_layer_usage",
        description: "Per layer: its name, the keystrokes typed on it, and how often keys that switch to it (MO, LT held, TG, ...) were pressed.",
        input_schema: ANALYTICS,
    },
    ToolDef {
        name: "get_tapping_term_analysis",
        description: "Reads how long the tap-hold keys (LT, mod-tap, ...) were held, on this computer only, and gives a verdict on TAPPING_TERM: ok, canLower (with suggestedMs), nearTerm or unknown (with the reason). The current term is read from the keyboard shown in Pipette's keymap editor; otherwise QMK's 200 ms is assumed. This is an estimate from typing data, not a safety guarantee.",
        input_schema: object_schema!(uid_prop!(), range_prop!("30d")),
    },
    ToolDef {
        name: "get_rollover",
        description: "The share of measured key-to-key transitions where the next key went down before the previous one came up, and how many minutes were measured.",
        input_schema: ANALYTICS,
    },
    ToolDef {
        name: "get_typing_profile",
        description: "Labels for the last 30 days: speed (slow, medium, fast), hand balance, same-finger bigram rate and fatigue (WPM drop over the day); unknown when there is too little data. No recommendations.",
        input_schema: object_schema!(uid_prop!(), scope_prop!()),
    },
    ToolDef {
        name: "get_weekly_report",
        description: "The last 7 days against the 7 before: keystrokes, active minutes, active days and WPM, with the change in percent and the trend of each.",
        input_schema: object_schema!(uid_prop!(), scope_prop!()),
    },
    ToolDef {
        name: "get_streak_goal",
        description: "The daily keystroke goal (days in a row and keystrokes per day), the current cycle's progress, the longest streak, and the 5 latest achievements with their count.",
        input_schema: object_schema!(uid_prop!(), scope_prop!()),
    },
    ToolDef {
        name: "compare_layouts",
        description: "Replays the recorded base-layer (layer 0) typing on a candidate base layer and compares it with the current one: placed keystrokes, skip rate, finger load, hand balance, row distribution and home row stay. changes are the candidate's keys that differ from the recorded keymap; a key whose character is moved away and not placed again is skipped. A candidate that leaves one character on two keys, or changes a key that types no character or repeats an earlier key's keycode, is refused.",
        input_schema: object_schema!(
            uid_prop!(),
            range_prop!("30d"),
            scope_prop!(),
            r#""changes":{"type":"array","minItems":1,"maxItems":512,"description":"Candidate keys on layer 0.","items":{"type":"object","properties":{"row":{"type":"integer","minimum":0},"col":{"type":"integer","minimum":0},"keycode":{"type":"string","description":"A QMK id such as KC_A."}},"required":["row","col","keycode"],"additionalProperties":false}}"#,
        ),
    },
    ToolDef {
        name: "list_snapshots",
        description: "The keymap snapshots the user saved for a keyboard: { id, label, savedAt }.",
        input_schema: UID_ONLY,
    },
    ToolDef {
        name: "diff_snapshot",
        description: "The keys whose keycode differs between a saved snapshot and the keyboard shown in Pipette's keymap editor: { layer, row, col, snapshot, current } as QMK ids, at most 300 listed (differenceCount gives the total).",
        input_schema: r#"{"type":"object","properties":{"id":{"type":"string","description":"The snapshot's id (see list_snapshots)."}},"required":["id"],"additionalProperties":false}"#,
    },
    ToolDef {
        name: "list_backups",
        description: "The backups Pipette saved before each MCP change to a keyboard: { id, label, savedAt }, newest first. They are stored only on this computer, not synced, and only the latest 10 are kept. Restore one with restore_snapshot (source backup).",
        input_schema: UID_ONLY,
    },
    ToolDef {
        name: "set_keys",
        description: "Changes keys in the keymap of the keyboard shown in Pipette's keymap editor. Pipette shows the change (old and new keycode per key) and waits for the user's approval unless auto-approve is on; a rejected change is an error. A backup is saved first (see list_backups). QK_BOOT and other reset keycodes need the keyboard unlocked, which Pipette asks the user to do. Keys already holding the keycode are left out; when nothing changes, it returns changed: false without asking.",
        input_schema: r#"{"type":"object","properties":{"changes":{"type":"array","minItems":1,"maxItems":1024,"items":{"type":"object","properties":{"layer":{"type":"integer","minimum":0,"maximum":31},"row":{"type":"integer","minimum":0},"col":{"type":"integer","minimum":0},"keycode":{"type":"string","description":"A QMK id such as KC_A, LT(1,KC_SPC) or MO(2)."}},"required":["layer","row","col","keycode"],"additionalProperties":false}}},"required":["changes"],"additionalProperties":false}"#,
    },
    ToolDef {
        name: "save_snapshot",
        description: "Saves the current keymap and settings of the keyboard shown in Pipette's keymap editor as a named snapshot in Pipette's snapshot list (synced like the ones the user saves). No approval is asked. Fails when the keyboard already has the maximum number of snapshots.",
        input_schema: r#"{"type":"object","properties":{"label":{"type":"string","minLength":1,"maxLength":200}},"required":["label"],"additionalProperties":false}"#,
    },
    ToolDef {
        name: "restore_snapshot",
        description: "Writes a saved snapshot (list_snapshots) or a backup (list_backups) back to the keyboard shown in Pipette's keymap editor: keymap, encoders, tap dance, combos, key overrides, alt repeat keys, macros, layout options and QMK settings. Pipette shows the differences and waits for the user's approval unless auto-approve is on, then asks the user to unlock the keyboard. A backup of the current state is saved first.",
        input_schema: r#"{"type":"object","properties":{"id":{"type":"string"},"source":{"type":"string","enum":["snapshot","backup"],"description":"Default: snapshot."}},"required":["id"],"additionalProperties":false}"#,
    },
    ToolDef {
        name: "set_layer_name",
        description: "Renames a layer of the keyboard shown in Pipette's keymap editor (an empty name clears it). Waits for the user's approval unless auto-approve is on.",
        input_schema: r#"{"type":"object","properties":{"layer":{"type":"integer","minimum":0,"maximum":31},"name":{"type":"string","maxLength":64}},"required":["layer","name"],"additionalProperties":false}"#,
    },
    ToolDef {
        name: "set_finger_assignment",
        description: "Sets which finger types a key of the keyboard shown in Pipette's keymap editor, for the ergonomics analytics. Keys are \"row,col\"; null puts a key back to the finger Pipette estimates. Fingers: left-pinky, left-ring, left-middle, left-index, left-thumb, right-thumb, right-index, right-middle, right-ring, right-pinky. Waits for the user's approval unless auto-approve is on.",
        input_schema: r#"{"type":"object","properties":{"assignments":{"type":"object","minProperties":1,"propertyNames":{"pattern":"^\\d+,\\d+$"},"additionalProperties":{"oneOf":[{"type":"null"},{"type":"string","enum":["left-pinky","left-ring","left-middle","left-index","left-thumb","right-thumb","right-index","right-middle","right-ring","right-pinky"]}]}}},"required":["assignments"],"additionalProperties":false}"#,
    },
    ToolDef {
        name: "set_combo",
        description: "Sets a combo entry of the keyboard shown in Pipette's keymap editor: up to 4 keys pressed together give output. An empty keys list with output KC_NO clears it. Pipette shows the entry before and after and waits for the user's approval unless auto-approve is on; a backup is saved first. QK_BOOT needs the keyboard unlocked, which Pipette asks the user to do. See get_dynamic_entries for the entry count.",
        input_schema: object_schema!(
            index_prop!(),
            r#""keys":{"type":"array","maxItems":4,"items":{"type":"string"},"description":"QMK ids such as KC_J."}"#,
            r#""output":{"type":"string","description":"A QMK id."}"#;
            r#""index","keys","output""#
        ),
    },
    ToolDef {
        name: "set_tap_dance",
        description: "Sets a tap dance entry of the keyboard shown in Pipette's keymap editor: the keycodes for tap, hold, double tap and tap then hold (KC_NO for none) and its tapping term in ms. That tapping term is this entry's own (not TAPPING_TERM); a value taken from get_tapping_term_analysis is an estimate from typing data, not a safety guarantee. Pipette shows the entry before and after and waits for the user's approval unless auto-approve is on; a backup is saved first. QK_BOOT needs the keyboard unlocked.",
        input_schema: object_schema!(
            index_prop!(),
            r#""on_tap":{"type":"string"},"on_hold":{"type":"string"},"on_double_tap":{"type":"string"},"on_tap_hold":{"type":"string"}"#,
            r#""tapping_term":{"type":"integer","minimum":0,"maximum":10000}"#;
            r#""index","on_tap","on_hold","on_double_tap","on_tap_hold","tapping_term""#
        ),
    },
    ToolDef {
        name: "set_key_override",
        description: "Sets a key override entry of the keyboard shown in Pipette's keymap editor, with the fields get_dynamic_entries returns: trigger_key and replacement_key (QMK ids), layers (bit mask, bit n = layer n), trigger_mods, negative_mods and suppressed_mods (8-bit mod masks), options (the firmware's bits: 1 activation on trigger down, 2 on required mod down, 4 on negative mod up, 8 one shot, 16 no reregister, 32 no unregister on other key down) and enabled. Waits for the user's approval unless auto-approve is on; a backup is saved first. QK_BOOT needs the keyboard unlocked.",
        input_schema: object_schema!(
            index_prop!(),
            r#""trigger_key":{"type":"string"},"replacement_key":{"type":"string"}"#,
            r#""layers":{"type":"integer","minimum":0,"maximum":65535}"#,
            r#""trigger_mods":{"type":"integer","minimum":0,"maximum":255},"negative_mods":{"type":"integer","minimum":0,"maximum":255},"suppressed_mods":{"type":"integer","minimum":0,"maximum":255}"#,
            r#""options":{"type":"integer","minimum":0,"maximum":63},"enabled":{"type":"boolean"}"#;
            r#""index","trigger_key","replacement_key","layers","trigger_mods","negative_mods","suppressed_mods","options","enabled""#
        ),
    },
    ToolDef {
        name: "set_alt_repeat_key",
        description: "Sets an alt repeat key entry of the keyboard shown in Pipette's keymap editor: after last_key, the Alt Repeat key sends alt_key. allowed_mods is an 8-bit mod mask; options are the firmware's bits (1 default to this alt key, 2 bidirectional, 4 ignore mod handedness). Waits for the user's approval unless auto-approve is on; a backup is saved first. QK_BOOT needs the keyboard unlocked.",
        input_schema: object_schema!(
            index_prop!(),
            r#""last_key":{"type":"string"},"alt_key":{"type":"string"}"#,
            r#""allowed_mods":{"type":"integer","minimum":0,"maximum":255},"options":{"type":"integer","minimum":0,"maximum":7},"enabled":{"type":"boolean"}"#;
            r#""index","last_key","alt_key","allowed_mods","options","enabled""#
        ),
    },
    ToolDef {
        name: "set_macro",
        description: "Replaces one macro of the keyboard shown in Pipette's keymap editor. actions uses the form get_macros returns: [\"text\", \"...\"] (printable ASCII), [\"tap\"|\"down\"|\"up\", \"KC_...\", ...] or [\"delay\", ms] (0 to 64000). All macros together must fit the keyboard's macro memory (get_macros gives bufferSize). Pipette shows the old and new macro and waits for the user's approval unless auto-approve is on, then always asks the user to unlock the keyboard, as Vial requires for macros. A backup is saved first.",
        input_schema: object_schema!(
            r#""index":{"type":"integer","minimum":0,"description":"The macro's index (see get_macros)."}"#,
            r#""actions":{"type":"array","maxItems":256,"items":{"type":"array","minItems":1}}"#;
            r#""index","actions""#
        ),
    },
    ToolDef {
        name: "set_qmk_setting",
        description: "Sets one QMK setting the keyboard shown in Pipette's keymap editor supports (see get_qmk_settings), named by qsid (with bit for a flag that shares its qsid with others) or by its title; a title that repeats needs qsid and bit. value is true or false for a flag, or an integer within the setting's min and max. Waits for the user's approval unless auto-approve is on; a backup is saved first. A tapping term value from get_tapping_term_analysis is an estimate from typing data, not a safety guarantee: say so to the user.",
        input_schema: object_schema!(
            r#""qsid":{"type":"integer","minimum":0},"bit":{"type":"integer","minimum":0,"maximum":31}"#,
            r#""name":{"type":"string","description":"The setting's title, or tab/title. Some titles repeat within a tab (Permissive Hold and Retro Tapping in Tap-Hold): name those by qsid and bit."}"#,
            r#""value":{"oneOf":[{"type":"boolean"},{"type":"integer","minimum":0}]}"#;
            r#""value""#
        ),
    },
    ToolDef {
        name: "set_lighting",
        description: "Sets lighting values of the keyboard shown in Pipette's keymap editor and saves them on it. Give only the group its lighting type has (get_lighting): backlight {brightness 0-255, breathing}, rgblight {brightness, effect, effect_speed, hue, saturation, each 0-255} or vialrgb {mode (one of its supported modes), speed, hue, saturation 0-255, brightness up to its maxBrightness}; leave out the fields to keep. Waits for the user's approval unless auto-approve is on. Lighting is not in Pipette's backups: the answer gives the previous values (previous) to set them back.",
        input_schema: object_schema!(
            r#""backlight":{"type":"object","properties":{"brightness":{"type":"integer","minimum":0,"maximum":255},"breathing":{"type":"boolean"}},"additionalProperties":false}"#,
            r#""rgblight":{"type":"object","properties":{"brightness":{"type":"integer","minimum":0,"maximum":255},"effect":{"type":"integer","minimum":0,"maximum":255},"effect_speed":{"type":"integer","minimum":0,"maximum":255},"hue":{"type":"integer","minimum":0,"maximum":255},"saturation":{"type":"integer","minimum":0,"maximum":255}},"additionalProperties":false}"#,
            r#""vialrgb":{"type":"object","properties":{"mode":{"type":"integer","minimum":0,"maximum":65535},"speed":{"type":"integer","minimum":0,"maximum":255},"hue":{"type":"integer","minimum":0,"maximum":255},"saturation":{"type":"integer","minimum":0,"maximum":255},"brightness":{"type":"integer","minimum":0,"maximum":255}},"additionalProperties":false}"#,
        ),
    },
    ToolDef {
        name: "set_encoder",
        description: "Sets the keycode an encoder of the keyboard shown in Pipette's keymap editor sends on a layer when turned cw or ccw (see get_encoders). Waits for the user's approval unless auto-approve is on; a backup is saved first. QK_BOOT needs the keyboard unlocked.",
        input_schema: object_schema!(
            layer_prop!("The layer."),
            r#""index":{"type":"integer","minimum":0,"description":"The encoder's index."}"#,
            r#""direction":{"type":"string","enum":["cw","ccw"]}"#,
            r#""keycode":{"type":"string","description":"A QMK id such as KC_VOLU."}"#;
            r#""layer","index","direction","keycode""#
        ),
    },
    ToolDef {
        name: "set_layout_options",
        description: "Chooses a layout option of the keyboard shown in Pipette's keymap editor (see get_layout_options): value true or false for an on/off option, or the index of a choice. This changes which physical keys the keymap shows; Pipette lists the keys that appear or go away and waits for the user's approval unless auto-approve is on. A backup is saved first.",
        input_schema: object_schema!(
            r#""option":{"description":"The option's index or name.","oneOf":[{"type":"integer","minimum":0},{"type":"string"}]}"#,
            r#""value":{"oneOf":[{"type":"boolean"},{"type":"integer","minimum":0}]}"#;
            r#""option","value""#
        ),
    },
    ToolDef {
        name: "save_practice_text",
        description: "Saves a text for Pipette's typing test (Typing Test > Text), synced like the texts the user imports. No approval is asked. The same limits as an imported file apply: at most 5 MB, and only the first 5000 words are kept. A name another text already has is refused.",
        input_schema: object_schema!(
            r#""name":{"type":"string","minLength":1,"maxLength":200}"#,
            r#""text":{"type":"string","minLength":1}"#;
            r#""name","text""#
        ),
    },
    ToolDef {
        name: "export_keymap",
        description: "Opens Pipette's save dialog to export the keyboard shown in Pipette's keymap editor: vil (Pipette's keyboard file), pdf (a printable keymap) or c (QMK keymap.c). The user picks where to save. Returns { saved: true, path } or { saved: false } when the user cancels.",
        input_schema: object_schema!(
            r#""format":{"type":"string","enum":["vil","pdf","c"]}"#;
            r#""format""#
        ),
    },
];

pub fn find(name: &str) -> Option<&'static ToolDef> {
    TOOLS.iter().find(|tool| tool.name == name)
}

/// The declarations as the MCP client lists them.
pub fn list() -> Vec<Tool> {
    TOOLS
        .iter()
        .map(|def| {
            let schema: JsonObject = serde_json::from_str(def.input_schema).unwrap_or_default();
            let read_only = pipette_mcp_wire::tool_kind(def.name) == Some(pipette_mcp_wire::ToolKind::Read);
            Tool::new(def.name, def.description, Arc::new(schema))
                .with_annotations(ToolAnnotations::new().read_only(read_only).open_world(false))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_are_the_ones_the_bridge_forwards() {
        let mut ours: Vec<&str> = TOOLS.iter().map(|tool| tool.name).collect();
        let mut bridge: Vec<&str> = pipette_mcp_wire::TOOLS.iter().map(|(name, _)| *name).collect();
        ours.sort_unstable();
        bridge.sort_unstable();
        assert_eq!(ours, bridge);
    }

    #[test]
    fn every_schema_is_an_object_schema() {
        for tool in TOOLS {
            let schema: serde_json::Value = serde_json::from_str(tool.input_schema).expect(tool.name);
            assert_eq!(schema["type"], "object", "{}", tool.name);
        }
    }

    #[test]
    fn the_tapping_term_tool_states_its_caveat() {
        let tool = find("get_tapping_term_analysis").expect("declared");
        assert!(tool.description.contains("not a safety guarantee"));
    }

    #[test]
    fn the_tapping_term_writer_states_the_caveat_and_writes_name_their_required_fields() {
        let tool = find("set_qmk_setting").expect("declared");
        assert!(tool.description.contains("not a safety guarantee"));
        let schema: serde_json::Value =
            serde_json::from_str(find("set_combo").expect("declared").input_schema).unwrap();
        assert_eq!(schema["required"], serde_json::json!(["index", "keys", "output"]));
    }

    #[test]
    fn the_shared_range_property_is_valid_json() {
        let schema: serde_json::Value = serde_json::from_str(ANALYTICS).expect("json");
        assert_eq!(schema["properties"]["range"]["oneOf"][1]["required"][0], "since");
        assert_eq!(schema["properties"]["device_scope"]["enum"][1], "own");
    }
}
