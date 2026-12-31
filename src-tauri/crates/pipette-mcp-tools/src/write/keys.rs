// SPDX-License-Identifier: GPL-2.0-or-later
//! `set_keys`, `set_layer_name` and `set_finger_assignment`.

use std::collections::HashSet;

use pipette_analyze::filters::finger_assignments_from_value;
use pipette_js_json::{Object, Value as Js};
use pipette_layout::ergonomics::{FINGER_LIST, FingerType};
use pipette_session::{KeyWrite, Keyboard};
use serde_json::{Map, Value, json};

use super::{Act, Before, Plan, Planned, summary};
use crate::args::{Args, required_int};
use crate::json::from_js;
use crate::keycodes::{parse_keycode, qmk_id};
use crate::ports::{ApprovalRequest, Changed, KeyChange, Section, SectionTitle, ValueChange};
use crate::{McpTools, Result};

const MAX_KEY_CHANGES: usize = 1024;
const MAX_LAYER_NAME: usize = 64;

/// A key of a request: layer, row and column.
type Place = (u8, u8, u8);

fn key_at(keyboard: &Keyboard, (layer, row, col): Place) -> Option<i64> {
    keyboard.keycode(layer, row, col)
}

fn parse_changes(raw: Option<&Value>, keyboard: &Keyboard) -> Result<Vec<KeyWrite>> {
    let raw = raw.and_then(Value::as_array).filter(|a| !a.is_empty() && a.len() <= MAX_KEY_CHANGES);
    let raw = raw.ok_or_else(|| {
        format!("changes must be a list of 1 to {MAX_KEY_CHANGES} {{layer, row, col, keycode}}")
    })?;
    let mut seen = HashSet::new();
    raw.iter()
        .enumerate()
        .map(|(i, entry)| {
            let at = format!("changes[{i}]");
            let entry =
                entry.as_object().ok_or_else(|| format!("{at} must be {{layer, row, col, keycode}}"))?;
            let fields: Args = entry.iter().map(|(k, v)| (format!("{at}.{k}"), v.clone())).collect();
            let number = |name: &str, max: u32| {
                let n = required_int(&fields, &format!("{at}.{name}"), i64::from(max))?;
                u8::try_from(n).map_err(|_| format!("{at}.{name} must be an integer from 0 to 255"))
            };
            let layer = number("layer", keyboard.layers())?;
            let row = number("row", keyboard.rows())?;
            let col = number("col", keyboard.cols())?;
            if keyboard.keycode(layer, row, col).is_none() {
                return Err(format!("{at}: the keyboard has no key at layer {layer}, row {row}, col {col}"));
            }
            if !seen.insert((layer, row, col)) {
                return Err(format!("{at}: the same key is listed twice"));
            }
            let id = fields.get(&format!("{at}.keycode"));
            let keycode = parse_keycode(id, &keyboard.table, &format!("{at}.keycode"))?;
            Ok(KeyWrite { layer, row, col, keycode })
        })
        .collect()
}

pub(crate) fn set_keys(args: &Args, keyboard: &Keyboard) -> Result<Plan> {
    let listed = parse_changes(args.get("changes"), keyboard)?;
    let places: Vec<Place> = listed.iter().map(|w| (w.layer, w.row, w.col)).collect();
    let writes: Vec<KeyWrite> = listed
        .into_iter()
        .filter(|w| key_at(keyboard, (w.layer, w.row, w.col)) != Some(i64::from(w.keycode)))
        .collect();
    // Every listed key, also those already holding their keycode: the request
    // stands only while none of them has moved.
    let (before, seen) = Planned(keyboard).before(move |keyboard| {
        let codes: Vec<Option<i64>> = places.iter().map(|&p| key_at(keyboard, p)).collect();
        json!(codes).to_string()
    });
    let keys: Vec<KeyChange> = writes
        .iter()
        .map(|w| KeyChange {
            layer: u32::from(w.layer),
            row: u32::from(w.row),
            col: u32::from(w.col),
            before: qmk_id(&keyboard.table, key_at(keyboard, (w.layer, w.row, w.col)).unwrap_or(0)),
            after: qmk_id(&keyboard.table, w.keycode),
        })
        .collect();
    let unlock = writes.iter().any(|w| keyboard.table.is_reset_keycode(w.keycode));
    Ok(Plan {
        has_changes: !writes.is_empty(),
        summary: summary(json!({ "keys": &keys })),
        request: ApprovalRequest {
            tool: "set_keys",
            keys: Some(keys),
            sections: None,
            backup: true,
            caution: None,
        },
        before,
        seen,
        unlock,
        act: Act::Keys(writes),
    })
}

fn section(title: SectionTitle, changes: Vec<ValueChange>) -> Option<Vec<Section>> {
    Some(vec![Section { title, changes }])
}

pub(crate) fn set_layer_name(args: &Args, keyboard: &Keyboard) -> Result<Plan> {
    let layer = required_int(args, "layer", i64::from(keyboard.layers()))?;
    let layer = usize::try_from(layer).map_err(|_| "layer is required".to_owned())?;
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| name.encode_utf16().count() <= MAX_LAYER_NAME)
        .ok_or_else(|| format!("name must be a string of at most {MAX_LAYER_NAME} characters"))?
        .to_owned();
    let (before, seen) =
        Planned(keyboard).before(move |k| k.layer_names().get(layer).cloned().unwrap_or_default());
    let change = ValueChange { label: layer.to_string(), before: seen.clone(), after: name.clone() };
    Ok(Plan {
        has_changes: seen != name,
        request: ApprovalRequest {
            tool: "set_layer_name",
            keys: None,
            sections: section(SectionTitle::LayerNames, vec![change]),
            backup: false,
            caution: None,
        },
        before,
        seen,
        unlock: false,
        summary: summary(json!({ "layer": layer, "name": &name })),
        act: Act::LayerName { layer, name },
    })
}

/// `"row,col"` as numbers.
fn position(key: &str) -> Option<(u32, u32)> {
    let digits = |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok());
    let (row, col) = key.split_once(',')?;
    Some((digits(row)??, digits(col)??))
}

fn parse_assignments(raw: Option<&Value>, keyboard: &Keyboard) -> Result<Vec<(String, Option<FingerType>)>> {
    let raw = raw.and_then(Value::as_object).filter(|o| !o.is_empty());
    let raw = raw.ok_or("assignments must be an object of \"row,col\": finger or null")?;
    let positions: HashSet<(u32, u32)> =
        keyboard.layout.keys.iter().filter_map(|k| k.matrix_pos()).map(|p| (p.row, p.col)).collect();
    raw.iter()
        .map(|(key, finger)| {
            let pos = position(key).filter(|p| positions.contains(p)).ok_or_else(|| {
                format!("assignments: {key} is not the \"row,col\" of a key of this keyboard")
            })?;
            let finger = match finger {
                Value::Null => None,
                _ => {
                    let named = FINGER_LIST.iter().find(|f| finger.as_str() == Some(f.as_str()));
                    let list = FINGER_LIST.map(FingerType::as_str).join(", ");
                    Some(
                        *named
                            .ok_or_else(|| format!("assignments[\"{key}\"] must be one of {list} or null"))?,
                    )
                }
            };
            Ok((pipette_layout::pos_key(pos.0, pos.1), finger))
        })
        .collect()
}

/// The finger assignments a settings file holds, as an object.
fn stored_fingers(settings: &Object) -> Object {
    let analyze = settings.get("analyze").and_then(Js::as_object);
    let stored = finger_assignments_from_value(analyze.and_then(|a| a.get("fingerAssignments")));
    stored.iter().map(|(pos, f)| (pos.as_str(), Js::from(f.as_str()))).collect()
}

pub(crate) fn set_finger_assignment(args: &Args, keyboard: &Keyboard, settings: &Object) -> Result<Plan> {
    let wanted = parse_assignments(args.get("assignments"), keyboard)?;
    let current = stored_fingers(settings);
    let mut next: Map<String, Value> = match from_js(&Js::Object(current.clone())) {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    let mut changes = Vec::new();
    for (key, finger) in wanted {
        let before = current.get(&key).and_then(Js::as_str);
        let finger = finger.map(FingerType::as_str);
        if before == finger {
            continue;
        }
        match finger {
            Some(finger) => next.insert(key.clone(), finger.into()),
            None => next.remove(&key),
        };
        changes.push(ValueChange {
            label: key,
            before: before.unwrap_or_default().to_owned(),
            after: finger.unwrap_or_default().to_owned(),
        });
    }
    let assignments = next.iter().filter_map(|(k, v)| Some((k.as_str(), Js::from(v.as_str()?)))).collect();
    Ok(Plan {
        has_changes: !changes.is_empty(),
        request: ApprovalRequest {
            tool: "set_finger_assignment",
            keys: None,
            sections: section(SectionTitle::Fingers, changes),
            backup: false,
            caution: None,
        },
        before: Before::Fingers,
        // The read `next` was built from is the one later reads compare with.
        seen: pipette_js_json::stringify(&Js::Object(current)),
        unlock: false,
        summary: summary(json!({ "fingerAssignments": next })),
        act: Act::Fingers(assignments),
    })
}

impl McpTools {
    pub(crate) fn finger_fingerprint(&self, uid: &str) -> Result<String> {
        Ok(pipette_js_json::stringify(&Js::Object(stored_fingers(&self.settings(uid)?))))
    }

    pub(crate) async fn save_fingers(&self, uid: &str, assignments: Object) -> Result<()> {
        let fingers: Object = [("fingerAssignments", Js::Object(assignments))].into_iter().collect();
        let patch: Object = [("analyze", Js::Object(fingers))].into_iter().collect();
        let saved = self.session.patch_settings(uid, patch).await;
        let failed = |why: String| format!("the finger assignments could not be saved ({why})");
        saved.map_err(|e| failed(e.to_string()))?.map_err(|e| failed(e.to_string()))?;
        // An open Analyze view reads the settings again, so that its next
        // edit does not write the old fingers back.
        self.app.changed(Changed::Settings(uid.to_owned()));
        Ok(())
    }
}
