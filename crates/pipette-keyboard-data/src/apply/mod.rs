// SPDX-License-Identifier: GPL-2.0-or-later
//! Applying a keyboard file to a keyboard, as a list of writes, the writes
//! that undo them, and the state they leave.
//!
//! The state starts from the keyboard's and takes from the file only the
//! positions, entries and settings the keyboard has. What the file does not
//! mention stays. What it mentions and cannot be written is reported.

mod layout_file;
mod macros;
mod report;

use std::collections::HashSet;

use pipette_js_json::{JsString, Value};
use pipette_keycodes::KeycodeTable;
use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};

use crate::entries::{
    alt_repeat_key_entry, combo_entry, key_override_entry, keyboard_keycode, raw_alt_repeat_key_entry,
    raw_combo_entry, raw_key_override_entry, raw_tap_dance_entry, tap_dance_entry,
};
use crate::favorite_types::FavoriteType;
use crate::js;
use crate::keyboard_data::KeyboardData;
use crate::vil_compat::{setting_width, uid_differs};
use crate::vil_file::VilFile;
use crate::vil_macros::VilDataError;
use crate::vil_protocol::{known_protocol, vil_for_keyboard};

pub use layout_file::LayoutFile;
pub(crate) use macros::macros_with_dropped_text;
pub use report::{Place, SkipReason, Skipped};

/// One write to the keyboard, in the protocol's widths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceWrite {
    Keycode { layer: u8, row: u8, col: u8, keycode: u16 },
    Encoder { layer: u8, index: u8, direction: u8, keycode: u16 },
    MacroBuffer(Vec<u8>),
    LayoutOptions(u32),
    TapDance { index: u8, entry: TapDanceEntry },
    Combo { index: u8, entry: ComboEntry },
    KeyOverride { index: u8, entry: KeyOverrideEntry },
    AltRepeatKey { index: u8, entry: AltRepeatKeyEntry },
    QmkSetting { qsid: u16, data: Vec<u8> },
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    /// A part of the file cannot be read.
    #[error(transparent)]
    Data(#[from] VilDataError),
    /// The macros and the 0 that ends them are longer than the keyboard's
    /// buffer.
    #[error("The macros need {needed} bytes and the keyboard holds {size}")]
    MacrosTooLong { needed: usize, size: usize },
}

/// What applying a file does.
#[derive(Clone, Debug, PartialEq)]
pub struct ApplyPlan {
    /// Empty for a dummy or a file.
    pub writes: Vec<DeviceWrite>,
    /// The writes to make when one of `writes` fails: the value the keyboard
    /// had at every place `writes` changes.
    pub rollback: Vec<DeviceWrite>,
    /// What of the file is not written.
    pub skipped: Vec<Skipped>,
    /// Macros written without the text characters a macro cannot type.
    pub text_left_out: Vec<usize>,
    /// The state once every write succeeded.
    pub state: KeyboardData,
    /// The layer names to save, when the file has any.
    pub layer_names: Option<Vec<JsString>>,
    /// The file does not say a Vial protocol a keyboard reports: its numbers
    /// were taken as the keyboard's.
    pub unknown_protocol: bool,
    /// The file is of a keyboard with another `uid`.
    pub other_keyboard: bool,
}

/// Whether the keyboard must be unlocked before an apply. To be asked before
/// the plan is made: unlocking reads the keyboard anew.
pub fn needs_unlock(current: &KeyboardData) -> bool {
    !current.is_dummy && current.unlocked != Some(true)
}

/// The writes and the ones that undo them, in step.
#[derive(Default)]
struct Writes {
    writes: Vec<DeviceWrite>,
    rollback: Vec<DeviceWrite>,
}

impl Writes {
    fn push(&mut self, write: DeviceWrite, undo: DeviceWrite) {
        self.writes.push(write);
        self.rollback.push(undo);
    }
}

/// The numbers of an `"a,b,c"` key.
pub(crate) fn position(key: &JsString) -> Option<[u32; 3]> {
    let key = key.to_string_lossy();
    let mut parts = key.split(',').map(|part| {
        let n = js::string_to_number(part);
        (!part.is_empty() && js::is_integer(n) && (0.0..=f64::from(u32::MAX)).contains(&n))
            .then_some(n as u32)
    });
    let position = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(position)
}

/// The place of an entry of a keyboard file.
pub(crate) fn entry_place(ty: FavoriteType, index: usize) -> Place {
    match ty {
        FavoriteType::TapDance => Place::TapDance { index },
        FavoriteType::Combo => Place::Combo { index },
        FavoriteType::KeyOverride => Place::KeyOverride { index },
        FavoriteType::AltRepeatKey => Place::AltRepeatKey { index },
        FavoriteType::Macro => Place::Macro { index },
    }
}

/// -1 marks a position a file does not have.
fn is_absent(value: &Value) -> bool {
    *value == js::num(-1.0)
}

struct Planner<'a> {
    current: &'a KeyboardData,
    table: &'a KeycodeTable,
    /// Places not to take from the file.
    excluded: HashSet<Place>,
    state: KeyboardData,
    writes: Writes,
    skipped: Vec<Skipped>,
}

impl Planner<'_> {
    fn skip(&mut self, place: Place, reason: SkipReason) {
        self.skipped.push(Skipped::new(place, reason));
    }

    /// The keycodes of the keymap or of the encoders.
    fn keycodes(&mut self, vil: &VilFile, property: &str) -> Result<(), ApplyError> {
        let encoder = property == "encoderLayout";
        for (key, value) in js::entries(vil.get(property)).ok_or(VilDataError::Keycode)? {
            let Some([a, b, c]) = position(&key) else {
                let key = key.to_string_lossy().into_owned();
                self.skip(Place::FileKey { key }, SkipReason::NotOnKeyboard);
                continue;
            };
            let place = if encoder {
                Place::Encoder { layer: a, index: b, direction: c }
            } else {
                Place::Key { layer: a, row: b, col: c }
            };
            if self.excluded.contains(&place) || is_absent(&value) {
                continue;
            }
            let current = self.current;
            let has = a < current.layers
                && if encoder {
                    b < current.encoder_count && c < 2
                } else {
                    f64::from(b) < current.rows && f64::from(c) < current.cols
                };
            let (Ok(x), Ok(y), Ok(z), true) = (u8::try_from(a), u8::try_from(b), u8::try_from(c), has) else {
                self.skip(place, SkipReason::NotOnKeyboard);
                continue;
            };
            let key = format!("{a},{b},{c}");
            if !current.is_dummy {
                let Some(keycode) = keyboard_keycode(Some(&value), self.table) else {
                    self.skip(place, SkipReason::NoSuchKeycode);
                    continue;
                };
                let held = if encoder { &current.encoder_layout } else { &current.keymap };
                let Some(held) = held.get(&key) else {
                    self.skip(place, SkipReason::CurrentUnknown);
                    continue;
                };
                let undo = js::to_word(Some(held));
                let write = |keycode| {
                    if encoder {
                        DeviceWrite::Encoder { layer: x, index: y, direction: z, keycode }
                    } else {
                        DeviceWrite::Keycode { layer: x, row: y, col: z, keycode }
                    }
                };
                self.writes.push(write(keycode), write(undo));
            }
            let record = if encoder { &mut self.state.encoder_layout } else { &mut self.state.keymap };
            record.insert(key, value);
        }
        Ok(())
    }

    fn layout_options(&mut self, vil: &VilFile) {
        let value = js::to_number(vil.get("layoutOptions"));
        // A negative number is the one of a state that never read them.
        if self.excluded.contains(&Place::LayoutOptions) || value < 0.0 {
            return;
        }
        if !js::is_integer(value) || value > f64::from(u32::MAX) {
            self.skip(Place::LayoutOptions, SkipReason::InvalidValue);
            return;
        }
        if !self.current.is_dummy {
            let held = self.current.layout_options;
            if held < 0.0 {
                self.skip(Place::LayoutOptions, SkipReason::CurrentUnknown);
                return;
            }
            self.writes.push(
                DeviceWrite::LayoutOptions(js::to_uint32(value)),
                DeviceWrite::LayoutOptions(js::to_uint32(held)),
            );
        }
        self.state.layout_options = value;
    }

    /// The entries of one list. `entry` reads one as it is written, `raw` one
    /// the keyboard holds.
    #[allow(clippy::too_many_arguments)]
    fn entries<E>(
        &mut self,
        vil: &VilFile,
        property: &str,
        place: fn(usize) -> Place,
        list: fn(&mut KeyboardData) -> &mut Vec<Value>,
        held: &[Value],
        entry: fn(&Value, &KeycodeTable) -> Result<Option<E>, VilDataError>,
        raw: fn(&Value) -> Result<E, VilDataError>,
        write: fn(u8, E) -> DeviceWrite,
    ) -> Result<(), ApplyError> {
        let entries = js::array(vil.get(property)).ok_or(VilDataError::Entry)?;
        for (i, value) in entries.iter().enumerate() {
            let place = place(i);
            if self.excluded.contains(&place) {
                continue;
            }
            if !self.current.is_dummy {
                let (Ok(index), Some(held)) = (u8::try_from(i), held.get(i)) else {
                    self.skip(place, SkipReason::NotOnKeyboard);
                    continue;
                };
                let Some(new) = entry(value, self.table)? else {
                    self.skip(place, SkipReason::NoSuchKeycode);
                    continue;
                };
                self.writes.push(write(index, new), write(index, raw(held)?));
            }
            // A dummy has no keyboard to limit its entries.
            let list = list(&mut self.state);
            match list.get_mut(i) {
                Some(slot) => *slot = value.clone(),
                None => list.push(value.clone()),
            }
        }
        Ok(())
    }

    fn qmk_settings(&mut self, vil: &VilFile) -> Result<(), ApplyError> {
        for (key, mut data) in js::entries(vil.get("qmkSettings")).ok_or(VilDataError::Entry)? {
            let number = js::string_to_number(&key.to_string_lossy());
            if !js::is_integer(number) || !(0.0..=65535.0).contains(&number) {
                let key = key.to_string_lossy().into_owned();
                self.skip(Place::FileKey { key }, SkipReason::NotOnKeyboard);
                continue;
            }
            let qsid = number as u16;
            let place = Place::QmkSetting { qsid };
            if self.excluded.contains(&place) {
                continue;
            }
            if data == Value::Null {
                return Err(VilDataError::Entry.into());
            }
            if !self.current.is_dummy {
                if !self.current.supported_qsids.contains(&number) {
                    self.skip(place, SkipReason::NotOnKeyboard);
                    continue;
                }
                let held = self.current.qmk_settings_values.get(&qsid.to_string());
                let Some(held) = held else {
                    self.skip(place, SkipReason::CurrentUnknown);
                    continue;
                };
                let bytes = |value: &Value| -> Vec<u8> {
                    let length = js::length(Some(value)).unwrap_or(0).min(pipette_vial::MSG_LEN - 4);
                    (0..length)
                        .map(|i| js::to_byte(js::to_number(js::element(Some(value), i).as_ref())))
                        .collect()
                };
                let mut new = bytes(&data);
                if new.is_empty() {
                    self.skip(place, SkipReason::InvalidValue);
                    continue;
                }
                // A file can hold only as many bytes as the number needs, too
                // few for a reader of the setting.
                let width = setting_width(&qsid.to_string());
                if new.len() < width {
                    if let Value::Array(numbers) = &mut data {
                        numbers.resize(width, js::num(0.0));
                    }
                    new.resize(width, 0);
                }
                let undo = DeviceWrite::QmkSetting { qsid, data: bytes(held) };
                self.writes.push(DeviceWrite::QmkSetting { qsid, data: new }, undo);
            }
            self.state.qmk_settings_values.insert(key, data);
        }
        Ok(())
    }

    /// The names to save: the file's, and the current one for a layer it does
    /// not name.
    fn layer_names(&mut self, vil: &VilFile) -> Option<Vec<JsString>> {
        let names = vil.layer_names().filter(|names| !names.is_empty())?;
        let layers = self.current.layers as usize;
        for (layer, name) in names.iter().enumerate().skip(layers) {
            if js::string(Some(name)).is_some_and(|n| !n.is_empty()) {
                self.skip(Place::LayerName { layer }, SkipReason::NotOnKeyboard);
            }
        }
        let names: Vec<JsString> = (0..layers)
            .map(|i| {
                let named = js::string(names.get(i)).or_else(|| self.current.layer_names.get(i));
                named.cloned().unwrap_or_else(|| "".into())
            })
            .collect();
        self.state.layer_names.clone_from(&names);
        Some(names)
    }
}

/// The plan of applying `source` to the keyboard `current`, whose keycodes are
/// `table`. An error means nothing is to be written.
pub fn plan_apply_vil_file(
    source: &LayoutFile,
    current: &KeyboardData,
    table: &KeycodeTable,
) -> Result<ApplyPlan, ApplyError> {
    let (vil, converted) = vil_for_keyboard(&source.file, current.vial_protocol, table)?;

    let mut lost = source.lost.clone();
    lost.extend(converted);
    let mut excluded: HashSet<Place> = source.unmentioned.iter().cloned().collect();
    let mut skipped = Vec::new();
    for loss in lost {
        if excluded.insert(loss.place.clone()) {
            skipped.push(loss);
        }
    }

    let mut plan =
        Planner { current, table, excluded, state: current.clone(), writes: Writes::default(), skipped };
    plan.keycodes(&vil, "keymap")?;
    plan.keycodes(&vil, "encoderLayout")?;
    macros::plan_macros(
        &source.file,
        &vil,
        current,
        table,
        &plan.excluded,
        &mut plan.state,
        &mut plan.writes,
        &mut plan.skipped,
    )?;
    plan.layout_options(&vil);
    plan.entries(
        &vil,
        "tapDance",
        |index| Place::TapDance { index },
        |s| &mut s.tap_dance_entries,
        &current.tap_dance_entries,
        tap_dance_entry,
        raw_tap_dance_entry,
        |index, entry| DeviceWrite::TapDance { index, entry },
    )?;
    plan.entries(
        &vil,
        "combo",
        |index| Place::Combo { index },
        |s| &mut s.combo_entries,
        &current.combo_entries,
        combo_entry,
        raw_combo_entry,
        |index, entry| DeviceWrite::Combo { index, entry },
    )?;
    plan.entries(
        &vil,
        "keyOverride",
        |index| Place::KeyOverride { index },
        |s| &mut s.key_override_entries,
        &current.key_override_entries,
        key_override_entry,
        raw_key_override_entry,
        |index, entry| DeviceWrite::KeyOverride { index, entry },
    )?;
    plan.entries(
        &vil,
        "altRepeatKey",
        |index| Place::AltRepeatKey { index },
        |s| &mut s.alt_repeat_key_entries,
        &current.alt_repeat_key_entries,
        alt_repeat_key_entry,
        raw_alt_repeat_key_entry,
        |index, entry| DeviceWrite::AltRepeatKey { index, entry },
    )?;
    plan.qmk_settings(&vil)?;
    let layer_names = plan.layer_names(&vil);

    let mut text_left_out = source.text_left_out.clone();
    text_left_out.extend(macros::macros_with_dropped_text(&source.file, table));
    text_left_out.sort_unstable();
    text_left_out.dedup();
    text_left_out.retain(|&index| !plan.excluded.contains(&Place::Macro { index }));

    let uid = current.uid.to_string_lossy();
    let other_keyboard = uid != "0x0" && uid_differs(&source.file.uid(), &uid).unwrap_or(true);
    Ok(ApplyPlan {
        writes: plan.writes.writes,
        rollback: plan.writes.rollback,
        skipped: plan.skipped,
        text_left_out,
        state: plan.state,
        layer_names,
        unknown_protocol: known_protocol(&source.file).is_none(),
        other_keyboard,
    })
}
