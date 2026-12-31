// SPDX-License-Identifier: GPL-2.0-or-later
//! `restore_snapshot`: a snapshot or a backup written back to the keyboard.
//! The request covers what applying a file writes: keymap, encoders, macros,
//! layout options, the dynamic entries, the QMK settings the keyboard supports
//! and the layer names.

use pipette_js_json::{Object, Value as Js};
use pipette_keyboard_data::VilFile;
use pipette_keyboard_data::macros::{pad_macro_buffer, split_macro_buffer};
use pipette_keyboard_data::vil_file::MigrationContext;
use pipette_keyboard_data::vil_protocol::vil_for_keyboard;
use pipette_keyboard_stores::load_snapshot;
use pipette_keycodes::KeycodeTable;
use pipette_services::mcp::backups;
use pipette_session::Keyboard;
use serde_json::{Value, json};

use super::{Act, Plan, Planned, summary};
use crate::args::{Args, optional_string};
use crate::ports::{ApprovalRequest, KeyChange, Section, SectionTitle, ValueChange};
use crate::shown::Shown;
use crate::{McpTools, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Snapshot,
    Backup,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Self::Snapshot => "snapshot",
            Self::Backup => "backup",
        }
    }

    pub(crate) fn macros_too_large(self, size: usize) -> String {
        format!(
            "the macros of the {} do not fit in the {size} bytes this keyboard has for them; nothing was written",
            self.name()
        )
    }
}

/// The fields applying a file writes, as one comparable string.
fn fingerprint(file: &VilFile) -> String {
    const FIELDS: [&str; 10] = [
        "keymap",
        "encoderLayout",
        "macros",
        "layoutOptions",
        "tapDance",
        "combo",
        "keyOverride",
        "altRepeatKey",
        "qmkSettings",
        "layerNames",
    ];
    let fields: Object = FIELDS.iter().filter_map(|&key| Some((key, file.get(key)?.clone()))).collect();
    pipette_js_json::stringify(&Js::Object(fields))
}

fn device_fingerprint(keyboard: &Keyboard) -> String {
    fingerprint(&keyboard.data.serialize(&keyboard.table))
}

fn object<'a>(file: &'a VilFile, key: &str) -> Option<&'a Object> {
    file.get(key).and_then(Js::as_object)
}

fn list<'a>(file: &'a VilFile, key: &str) -> Option<&'a [Js]> {
    match file.get(key) {
        Some(Js::Array(items)) => Some(items),
        _ => None,
    }
}

fn number(value: &Js) -> Option<f64> {
    match value {
        Js::Number(n) => Some(*n),
        _ => None,
    }
}

/// The macros of `file` as the keyboard's whole buffer and the named macros,
/// or `None` when they do not fit. The firmware plays no macro at all while
/// the last byte of the buffer is not 0, and an unwritten tail keeps old
/// macros that a key can still play. Empty macros stand for a file that leaves
/// the keyboard's macros alone.
fn limit_macros(file: &VilFile, keyboard: &Keyboard) -> Option<(Vec<f64>, Option<Vec<Js>>)> {
    let (count, size) = (keyboard.data.macro_count, keyboard.data.macro_buffer_size);
    let buffer = file.macros();
    // An empty list names no macros, whatever the bytes hold.
    let named = file.macro_json().filter(|m| !m.is_empty());
    if buffer.is_empty() || count == 0 || size == 0 {
        return Some((Vec::new(), None));
    }
    // The bytes may go on after the last macro of the file's keyboard, as a
    // buffer read from a keyboard does; the named macros tell how many it had.
    let held = count.min(named.map_or(count, Vec::len));
    let used: Vec<f64> = split_macro_buffer(&buffer, held)
        .into_iter()
        .flat_map(|mut m| {
            m.push(0.0);
            m
        })
        .collect();
    // The macros after the last one with content need no bytes of their own.
    let length = used.iter().rposition(|&b| b != 0.0).map_or(0, |i| i + 1);
    if length >= size {
        return None;
    }
    let named = named
        .map(|named| (0..count).map(|i| named.get(i).cloned().unwrap_or(Js::Array(Vec::new()))).collect());
    Some((pad_macro_buffer(&used[..length], size), named))
}

/// The entries of `record` at the positions `held` has. -1 marks an encoder
/// the file's keyboard did not have.
fn at_positions_of(record: Option<&Object>, held: &Object) -> Js {
    let kept: Object = record
        .into_iter()
        .flat_map(|record| record.iter())
        .filter(|(key, code)| number(code) != Some(-1.0) && held.get(&key.to_string_lossy()).is_some())
        .map(|(key, code)| (key.clone(), code.clone()))
        .collect();
    Js::Object(kept)
}

/// The part of `file`, already in the keyboard's protocol, that the keyboard
/// has room for; `None` when its macros do not fit.
fn limit(file: &VilFile, keyboard: &Keyboard) -> Option<VilFile> {
    let (macros, named) = limit_macros(file, keyboard)?;
    let data = &keyboard.data;
    let mut out = file.clone();
    out.set("macros", Js::Array(macros.into_iter().map(Js::Number).collect()));
    // Without named macros the file's are not compared.
    out.set("macroJson", named.map_or(Js::Null, Js::Array));
    out.set("keymap", at_positions_of(object(file, "keymap"), &data.keymap));
    out.set("encoderLayout", at_positions_of(object(file, "encoderLayout"), &data.encoder_layout));
    for (key, held) in [
        ("tapDance", data.tap_dance_entries.len()),
        ("combo", data.combo_entries.len()),
        ("keyOverride", data.key_override_entries.len()),
        ("altRepeatKey", data.alt_repeat_key_entries.len()),
    ] {
        let entries = list(file, key).unwrap_or_default();
        out.set(key, Js::Array(entries.iter().take(held).cloned().collect()));
    }
    // A write of an unsupported setting fails, which would abort the rest of
    // the restore.
    let settings: Object = object(file, "qmkSettings")
        .into_iter()
        .flat_map(|settings| settings.iter())
        .filter_map(|(key, value)| {
            let qsid: u16 = key.to_string_lossy().parse().ok()?;
            if !data.supported_qsids.contains(&f64::from(qsid)) {
                return None;
            }
            // Snapshots exist that hold only as many bytes as the number
            // needs, too few for a reader of the setting.
            let mut bytes = match value {
                Js::Array(bytes) => bytes.clone(),
                _ => Vec::new(),
            };
            let width = pipette_vial::qmk_setting_width(qsid);
            if bytes.len() < width {
                bytes.resize(width, Js::Number(0.0));
            }
            Some((key.clone(), Js::Array(bytes)))
        })
        .collect();
    out.set("qmkSettings", Js::Object(settings));
    Some(out)
}

fn text(value: Option<&Js>) -> String {
    value.map(pipette_js_json::stringify).unwrap_or_default()
}

/// The QMK ids of a record's keycodes under the file's protocol, in the
/// record's order.
fn ids(record: Option<&Object>, file: &VilFile, table: &KeycodeTable) -> Vec<(String, String)> {
    let table = table.with_protocol(file.vial_protocol().map(|p| p as i32));
    record
        .into_iter()
        .flat_map(|record| record.iter())
        .filter_map(|(key, code)| {
            Some((key.to_string_lossy().into_owned(), table.serialize(number(code)? as i64)))
        })
        .collect()
}

fn id_changes(key: &str, current: &VilFile, target: &VilFile, table: &KeycodeTable) -> Vec<ValueChange> {
    let now: std::collections::HashMap<String, String> =
        ids(object(current, key), current, table).into_iter().collect();
    ids(object(target, key), target, table)
        .into_iter()
        .filter_map(|(label, after)| {
            let before = now.get(&label).filter(|&before| *before != after)?.clone();
            Some(ValueChange { label, before, after })
        })
        .collect()
}

fn list_changes(current: &[Js], target: &[Js]) -> Vec<ValueChange> {
    (0..current.len().max(target.len()))
        .filter_map(|i| {
            let (before, after) = (text(current.get(i)), text(target.get(i)));
            (i < target.len() && before != after).then(|| ValueChange { label: i.to_string(), before, after })
        })
        .collect()
}

/// Over the current layer count; as when a file is applied, a layer the file
/// has no name for keeps its own.
fn layer_name_changes(current: &VilFile, target: &VilFile) -> Vec<ValueChange> {
    let after = target.layer_names();
    let string = |v: &Js| v.as_str().map(str::to_owned).unwrap_or_default();
    current
        .layer_names()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, name)| {
            let name = string(name);
            let after = after.and_then(|a| a.get(i)).map_or_else(|| name.clone(), string);
            (name != after).then(|| ValueChange { label: i.to_string(), before: name, after })
        })
        .collect()
}

fn macro_changes(current: &VilFile, target: &VilFile) -> Vec<ValueChange> {
    if let (Some(current), Some(target)) = (current.macro_json(), target.macro_json()) {
        return list_changes(current, target);
    }
    let (now, then) = (text(current.get("macros")), text(target.get("macros")));
    if target.macros().is_empty() || now == then {
        return Vec::new();
    }
    vec![ValueChange { label: "*".into(), before: now, after: then }]
}

fn joined(value: Option<&Js>) -> String {
    match value {
        Some(Js::Array(items)) => items.iter().map(pipette_js_json::stringify).collect::<Vec<_>>().join(","),
        _ => String::new(),
    }
}

fn qmk_changes(current: &VilFile, target: &VilFile) -> Vec<ValueChange> {
    let now = object(current, "qmkSettings");
    object(target, "qmkSettings")
        .into_iter()
        .flat_map(|settings| settings.iter())
        .filter_map(|(key, value)| {
            let label = key.to_string_lossy().into_owned();
            let before = joined(now.and_then(|n| n.get(&label)));
            let after = joined(Some(value));
            (before != after).then_some(ValueChange { label, before, after })
        })
        .collect()
}

/// What writing `target` over `current` changes.
fn request(current: &VilFile, target: &VilFile, table: &KeycodeTable) -> ApprovalRequest {
    let entries = |key: &str| {
        list_changes(list(current, key).unwrap_or_default(), list(target, key).unwrap_or_default())
    };
    let (now, then) = (text(current.get("layoutOptions")), text(target.get("layoutOptions")));
    let layout = (now != then)
        .then(|| ValueChange { label: String::new(), before: now, after: then })
        .into_iter()
        .collect();
    let groups = [
        (SectionTitle::LayerNames, layer_name_changes(current, target)),
        (SectionTitle::Encoders, id_changes("encoderLayout", current, target, table)),
        (SectionTitle::TapDance, entries("tapDance")),
        (SectionTitle::Combo, entries("combo")),
        (SectionTitle::KeyOverride, entries("keyOverride")),
        (SectionTitle::AltRepeatKey, entries("altRepeatKey")),
        (SectionTitle::Macros, macro_changes(current, target)),
        (SectionTitle::QmkSettings, qmk_changes(current, target)),
        (SectionTitle::LayoutOptions, layout),
    ];
    let keys = id_changes("keymap", current, target, table)
        .into_iter()
        .filter_map(|change| {
            let mut parts = change.label.split(',').map(|n| n.parse::<u32>().ok());
            let (layer, row, col) = (parts.next()??, parts.next()??, parts.next()??);
            Some(KeyChange { layer, row, col, before: change.before, after: change.after })
        })
        .collect();
    let sections = groups
        .into_iter()
        .filter(|(_, changes)| !changes.is_empty())
        .map(|(title, changes)| Section { title, changes })
        .collect();
    ApprovalRequest {
        tool: "restore_snapshot",
        keys: Some(keys),
        sections: Some(sections),
        backup: true,
        caution: None,
    }
}

/// The plan of restoring the file `text` of the saved copy `id`.
pub(crate) fn restore(id: &str, source: Source, text: &str, keyboard: &Keyboard) -> Result<Plan> {
    let unreadable = || format!("{} {id} is not a keyboard file Pipette can restore", source.name());
    let mut target = VilFile::parse(text).map_err(|_| unreadable())?;
    let current = keyboard.data.serialize(&keyboard.table);
    let size = keyboard.data.macro_buffer_size;
    if target.is_v1() && keyboard.data.definition.is_some() {
        let number = |key: &str| current.get(key).and_then(number);
        target = target.migrate_to_v2(&MigrationContext {
            definition: keyboard.data.definition.clone(),
            via_protocol: number("viaProtocol"),
            vial_protocol: number("vialProtocol"),
            feature_flags: number("featureFlags"),
        });
    }
    // As applying writes them, so that the request shows what is written.
    let (target, _) =
        vil_for_keyboard(&target, keyboard.data.vial_protocol, &keyboard.table).map_err(|_| unreadable())?;
    let written = limit(&target, keyboard).ok_or_else(|| source.macros_too_large(size))?;
    // Limited too, so that the same macros in a shorter buffer are no change.
    let held = limit(&current, keyboard);
    let request = request(held.as_ref().unwrap_or(&current), &written, &keyboard.table);
    let (before, seen) = Planned(keyboard).before(device_fingerprint);
    let keys = request.keys.as_ref().map_or(0, Vec::len);
    let sections: Vec<SectionTitle> =
        request.sections.iter().flatten().map(|section| section.title).collect();
    Ok(Plan {
        has_changes: keys > 0 || !sections.is_empty(),
        summary: summary(json!({ "id": id, "source": source.name(), "keys": keys, "sections": sections })),
        request,
        before,
        seen,
        unlock: true,
        act: Act::Restore { file: Box::new(target), source },
    })
}

impl McpTools {
    pub(crate) async fn restore_plan(&self, args: &Args, shown: &Shown) -> Result<Plan> {
        let id = optional_string(args, "id")?.ok_or("id is required (see list_snapshots or list_backups)")?;
        let source = match args.get("source").filter(|v| !v.is_null()) {
            None => Source::Snapshot,
            Some(Value::String(s)) if s == "snapshot" => Source::Snapshot,
            Some(Value::String(s)) if s == "backup" => Source::Backup,
            Some(_) => return Err("source must be snapshot or backup".into()),
        };
        let text = match source {
            Source::Snapshot => {
                load_snapshot(&self.services.stores, &shown.uid, &id).map_err(|e| e.to_string())?
            }
            Source::Backup => {
                let user_data = self.services.analytics.user_data().to_path_buf();
                let answer = backups::answer_load(user_data, shown.uid.clone(), id.clone()).await;
                answer.data.filter(|_| answer.success).ok_or_else(|| {
                    answer.error.unwrap_or_else(|| format!("backup {id} was not found for this keyboard"))
                })?
            }
        };
        restore(&id, source, &text, &shown.keyboard)
    }
}
