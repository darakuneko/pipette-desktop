// SPDX-License-Identifier: GPL-2.0-or-later
//! The macro buffer of an apply: the keyboard's whole buffer, holding the
//! file's macros, empty ones after them, and the keyboard's own where one of
//! the file's is left out.

use std::collections::HashSet;

use pipette_js_json::Value;
use pipette_keycodes::KeycodeTable;

use crate::js;
use crate::keyboard_data::KeyboardData;
use crate::macros::{buffer_to_bytes, macro_actions_from_value, serialize_macro, split_macro_buffer};
use crate::vial_gui_dialect::without_invalid_macro_text;
use crate::vil_file::VilFile;

use super::report::{Place, SkipReason, Skipped};
use super::{ApplyError, DeviceWrite, Writes};

/// The macros of `file` whose text outside printable ASCII is not in its
/// bytes: the editor saved it, and the buffer holds the macro without it.
/// Bytes read from a keyboard hold such text and lose nothing.
pub(crate) fn macros_with_dropped_text(file: &VilFile, table: &KeycodeTable) -> Vec<usize> {
    let Some(named) = file.macro_json() else { return Vec::new() };
    let protocol = file.vial_protocol().unwrap_or(6.0);
    let segments = split_macro_buffer(&file.macros(), usize::MAX);
    let is_other_text = |action: &Value| {
        js::array(Some(action)).is_some_and(|parts| {
            js::string(parts.first()).is_some_and(|tag| *tag == *"text")
                && js::string(parts.get(1)).is_some_and(|text| !crate::macros::is_valid_macro_text(text))
        })
    };
    named
        .iter()
        .enumerate()
        .filter(|(index, actions)| {
            let Some(actions) = js::array(Some(actions)) else { return false };
            if !actions.iter().any(is_other_text) {
                return false;
            }
            let rest = actions.iter().filter(|a| !is_other_text(a)).cloned().collect();
            let rest = macro_actions_from_value(&Value::Array(rest), table).unwrap_or_default();
            let held = segments.get(*index).map(Vec::as_slice).unwrap_or_default();
            serialize_macro(&rest, protocol) == held
        })
        .map(|(index, _)| index)
        .collect()
}

/// Segments ended by 0, up to the last one that is not empty.
fn joined(segments: &[Vec<f64>]) -> Vec<f64> {
    let used = segments.iter().rposition(|s| !s.is_empty()).map_or(0, |last| last + 1);
    let mut buffer = Vec::new();
    for segment in &segments[..used] {
        buffer.extend_from_slice(segment);
        buffer.push(0.0);
    }
    buffer
}

/// Puts `current`'s macro at each index of `kept`.
fn keep_current(segments: &mut Vec<Vec<f64>>, current: &[Vec<f64>], kept: &[usize]) {
    for &index in kept {
        if segments.len() <= index {
            segments.resize(index + 1, Vec::new());
        }
        segments[index] = current.get(index).cloned().unwrap_or_default();
    }
}

/// Plans the macros of `vil`, `source` converted for the keyboard. `lost` are
/// the places not to take from it.
#[allow(clippy::too_many_arguments)]
pub(super) fn plan_macros(
    source: &VilFile,
    vil: &VilFile,
    current: &KeyboardData,
    table: &KeycodeTable,
    lost: &HashSet<Place>,
    state: &mut KeyboardData,
    writes: &mut Writes,
    skipped: &mut Vec<Skipped>,
) -> Result<(), ApplyError> {
    let bytes = vil.macros();
    if bytes.is_empty() {
        return Ok(());
    }
    // Bytes after the named macros are left over from earlier ones.
    let mut segments = split_macro_buffer(&bytes, usize::MAX);
    if let Some(named) = vil.macro_json() {
        segments.truncate(named.len());
    }
    let mut kept: Vec<usize> = lost
        .iter()
        .filter_map(|place| match place {
            Place::Macro { index } => Some(*index),
            _ => None,
        })
        .collect();
    kept.sort_unstable();

    if current.is_dummy {
        if kept.is_empty() {
            state.macro_buffer = bytes;
            state.parsed_macros = vil.macro_json().map(|list| {
                let parsed = list.iter().map(|m| {
                    let typed = without_invalid_macro_text(m).0;
                    macro_actions_from_value(&typed, table).unwrap_or_default()
                });
                parsed.collect()
            });
        } else {
            let own = split_macro_buffer(&current.macro_buffer, usize::MAX);
            keep_current(&mut segments, &own, &kept);
            let mut buffer = joined(&segments);
            buffer.resize(buffer.len().max(current.macro_buffer.len()), 0.0);
            state.macro_buffer = buffer;
            state.parsed_macros = None;
        }
        return Ok(());
    }

    let size = current.macro_buffer_size;
    if current.macro_buffer.len() < size {
        skipped.push(Skipped::new(Place::MacroBuffer, SkipReason::CurrentUnknown));
        return Ok(());
    }
    let count = current.macro_count;
    for (index, segment) in segments.iter().enumerate().skip(count) {
        if !segment.is_empty() && !lost.contains(&Place::Macro { index }) {
            skipped.push(Skipped::new(Place::Macro { index }, SkipReason::NotOnKeyboard));
        }
    }
    segments.truncate(count);
    kept.retain(|&index| index < count);
    let own = split_macro_buffer(&current.macro_buffer, count);
    keep_current(&mut segments, &own, &kept);

    // The last byte of the buffer must stay 0, or the firmware plays no macro.
    let mut buffer = joined(&segments);
    if buffer.len() > size {
        // A buffer read from a keyboard can be full without a final 0: its
        // numbers fit, and only that 0 does not.
        let own = source.macros();
        let unterminated = own.len() <= size && own.last().is_some_and(|&last| last != 0.0);
        if unterminated && buffer.len() == size + 1 {
            skipped.push(Skipped::new(Place::MacroBuffer, SkipReason::Unterminated));
            return Ok(());
        }
        return Err(ApplyError::MacrosTooLong { needed: buffer.len(), size });
    }
    buffer.resize(size, 0.0);
    if size > 0 {
        let new = buffer_to_bytes(&buffer);
        state.macro_buffer = crate::macros::buffer_from_bytes(&new);
        state.parsed_macros = None;
        writes.push(
            DeviceWrite::MacroBuffer(new),
            DeviceWrite::MacroBuffer(buffer_to_bytes(&current.macro_buffer[..size])),
        );
    }
    Ok(())
}
