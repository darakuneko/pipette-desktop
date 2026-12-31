// SPDX-License-Identifier: GPL-2.0-or-later
//! `set_qmk_setting`: one QMK setting the keyboard supports, named by qsid
//! (and bit, for a flag sharing its qsid) or by its title, checked against the
//! setting's type and range as the QMK settings editor offers them.
//!
//! The Tapping Term is where a suggestion of `get_tapping_term_analysis`
//! lands: its approval shows that the value is an estimate from typing data.

use pipette_keyboard_data::qmk_settings::{
    QMK_SETTINGS_TABS, QSID_TAPPING_TERM, QmkFieldKind, QmkSettingsField,
};
use pipette_session::Keyboard;
use serde_json::{Value, json};

use super::{Act, Plan, Planned, summary};
use crate::Result;
use crate::args::{Args, integer, optional_int, optional_string};
use crate::device::{setting_bytes, setting_value};
use crate::ports::{ApprovalRequest, Caution, Section, SectionTitle, ValueChange};

type Setting = (&'static str, &'static QmkSettingsField);

fn describe(&(tab, field): &Setting) -> String {
    let bit = if field.kind == QmkFieldKind::Boolean {
        format!(", bit {}", field.bit.unwrap_or(0))
    } else {
        String::new()
    };
    format!("{tab}/{} (qsid {}{bit})", field.title, field.qsid)
}

/// The setting the arguments name, among those the keyboard supports.
fn find(args: &Args, keyboard: &Keyboard) -> Result<Setting> {
    let name = optional_string(args, "name")?;
    let qsid = optional_int(args, "qsid", 0, 0xffff)?;
    let bit = optional_int(args, "bit", 0, 31)?;
    if name.is_none() == qsid.is_none() {
        return Err("give either qsid or name".into());
    }
    let wanted = name.map(|n| n.trim().to_lowercase());
    let matches: Vec<Setting> = QMK_SETTINGS_TABS
        .iter()
        .flat_map(|tab| tab.fields.iter().map(move |field| (tab.name, field)))
        .filter(|(_, field)| keyboard.data.supported_qsids.contains(&f64::from(field.qsid)))
        .filter(|(tab, field)| match &wanted {
            Some(wanted) => {
                field.title.to_lowercase() == *wanted
                    || format!("{tab}/{}", field.title).to_lowercase() == *wanted
            }
            None => {
                qsid == Some(i64::from(field.qsid))
                    && bit.is_none_or(|bit| i64::from(field.bit.unwrap_or(0)) == bit)
            }
        })
        .collect();
    match matches.as_slice() {
        [] => Err("this keyboard has no such QMK setting (see get_qmk_settings)".into()),
        [one] => Ok(*one),
        many => {
            let list: Vec<String> = many.iter().map(describe).collect();
            Err(format!("more than one setting matches: {}", list.join("; ")))
        }
    }
}

/// The raw value with `field` set to `value`, refused for a value outside its
/// type or range.
fn apply(raw: u64, field: &QmkSettingsField, value: Option<&Value>) -> Result<u64> {
    let title = field.title;
    if field.kind == QmkFieldKind::Boolean {
        let Some(Value::Bool(on)) = value else { return Err(format!("{title} takes true or false")) };
        let mask = 1u64 << field.bit.unwrap_or(0);
        return Ok(if *on { raw | mask } else { raw & !mask });
    }
    let width = u32::from(field.width.unwrap_or(1));
    let min = f64::from(field.min.unwrap_or(0));
    let max = field.max.map_or_else(|| 2f64.powi(8 * width as i32) - 1.0, f64::from);
    value
        .filter(|v| v.is_number())
        .and_then(integer)
        .filter(|&n| n >= min && n <= max)
        .map(|n| n as u64)
        .ok_or_else(|| format!("{title} takes an integer from {min} to {max}"))
}

fn shown(field: &QmkSettingsField, raw: u64) -> String {
    if field.kind == QmkFieldKind::Boolean {
        ((raw >> field.bit.unwrap_or(0)) % 2 == 1).to_string()
    } else {
        raw.to_string()
    }
}

pub(crate) fn set_qmk_setting(args: &Args, keyboard: &Keyboard) -> Result<Plan> {
    let (tab, field) = find(args, keyboard)?;
    let qsid = field.qsid;
    let width = field.width.unwrap_or(1);
    let bytes = setting_bytes(keyboard, qsid)
        .ok_or_else(|| format!("the value of {} has not been read from the keyboard yet", field.title))?;
    let raw = setting_value(&bytes, width);
    let value = args.get("value");
    let next = apply(raw, field, value)?;
    let data: Vec<u8> = (0..width).map(|i| (next >> (8 * u32::from(i.min(7)))) as u8).collect();
    let label = format!("{tab}/{}", field.title);
    let (before, seen) = Planned(keyboard).before(move |k| {
        setting_bytes(k, qsid).map_or_else(|| "null".into(), |bytes| json!(bytes).to_string())
    });
    let change = ValueChange { label: label.clone(), before: shown(field, raw), after: shown(field, next) };
    let answered = match value {
        Some(value) if field.kind == QmkFieldKind::Boolean => value.clone(),
        _ => next.into(),
    };
    Ok(Plan {
        has_changes: next != raw,
        request: ApprovalRequest {
            tool: "set_qmk_setting",
            keys: None,
            sections: Some(vec![Section { title: SectionTitle::QmkSettings, changes: vec![change] }]),
            backup: true,
            caution: (qsid == QSID_TAPPING_TERM).then_some(Caution::TappingTerm),
        },
        before,
        seen,
        unlock: false,
        summary: summary(json!({ "setting": label, "qsid": qsid, "value": answered })),
        act: Act::Qmk { qsid, data },
    })
}
