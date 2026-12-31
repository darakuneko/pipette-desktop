// SPDX-License-Identifier: GPL-2.0-or-later
//! `set_lighting`: the backlight, RGB light or VialRGB values, for the groups
//! the keyboard's lighting type has (as the lighting editor offers them),
//! written and then saved on the keyboard. Lighting is not part of a keyboard
//! file, so no backup is saved; the answer gives the previous values instead.

use pipette_keyboard_data::lighting_effects::RGBLIGHT;
use pipette_session::{Keyboard, LightingChange};
use pipette_vial::Lighting;
use serde_json::{Map, Value, json};

use super::{Act, Plan, Planned, summary};
use crate::Result;
use crate::args::{Args, optional_bool, optional_int};
use crate::device::lighting_kind;
use crate::ports::{ApprovalRequest, Section, SectionTitle, ValueChange};

/// A lighting value the keyboard holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    BacklightBrightness,
    BacklightEffect,
    RgblightBrightness,
    RgblightEffect,
    RgblightEffectSpeed,
    RgblightHue,
    RgblightSat,
    VialRgbMode,
    VialRgbSpeed,
    VialRgbHue,
    VialRgbSat,
    VialRgbVal,
}

/// Every value: a request is refused when any of them changed while it
/// waited, so the values it did not set are written back as they were read.
const FIELDS: [Field; 12] = [
    Field::BacklightBrightness,
    Field::BacklightEffect,
    Field::RgblightBrightness,
    Field::RgblightEffect,
    Field::RgblightEffectSpeed,
    Field::RgblightHue,
    Field::RgblightSat,
    Field::VialRgbMode,
    Field::VialRgbSpeed,
    Field::VialRgbHue,
    Field::VialRgbSat,
    Field::VialRgbVal,
];

impl Field {
    fn of(self, lighting: &Lighting) -> u16 {
        match self {
            Self::BacklightBrightness => lighting.backlight_brightness.into(),
            Self::BacklightEffect => lighting.backlight_effect.into(),
            Self::RgblightBrightness => lighting.rgblight_brightness.into(),
            Self::RgblightEffect => lighting.rgblight_effect.into(),
            Self::RgblightEffectSpeed => lighting.rgblight_effect_speed.into(),
            Self::RgblightHue => lighting.rgblight_hue.into(),
            Self::RgblightSat => lighting.rgblight_sat.into(),
            Self::VialRgbMode => lighting.vialrgb_mode,
            Self::VialRgbSpeed => lighting.vialrgb_speed.into(),
            Self::VialRgbHue => lighting.vialrgb_hue.into(),
            Self::VialRgbSat => lighting.vialrgb_sat.into(),
            Self::VialRgbVal => lighting.vialrgb_val.into(),
        }
    }
}

struct Wanted {
    label: &'static str,
    field: Field,
    value: u16,
}

/// The argument group `name`, its fields named `name.field`.
fn group(args: &Args, name: &str) -> Result<Option<Args>> {
    match args.get(name).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(Value::Object(fields)) => {
            Ok(Some(fields.iter().map(|(k, v)| (format!("{name}.{k}"), v.clone())).collect()))
        }
        Some(_) => Err(format!("{name} must be an object")),
    }
}

/// The values the arguments change, checked against what the keyboard's
/// lighting type has.
fn parse(args: &Args, keyboard: &Keyboard) -> Result<Vec<Wanted>> {
    let kind = lighting_kind(keyboard);
    let backlight = group(args, "backlight")?;
    let rgblight = group(args, "rgblight")?;
    let vialrgb = group(args, "vialrgb")?;
    if backlight.is_some() && !kind.backlight {
        return Err("this keyboard has no backlight (see get_lighting)".into());
    }
    if rgblight.is_some() && !kind.rgblight {
        return Err("this keyboard has no RGB light (see get_lighting)".into());
    }
    if vialrgb.is_some() && !kind.vialrgb {
        return Err("this keyboard has no VialRGB (see get_lighting)".into());
    }
    let mut wanted = Vec::new();
    let mut add = |label: &'static str, field: Field, value: Option<i64>| {
        if let Some(value) = value.and_then(|v| u16::try_from(v).ok()) {
            wanted.push(Wanted { label, field, value });
        }
    };
    let byte = |args: &Args, name: &str| optional_int(args, name, 0, 255);
    if let Some(args) = &backlight {
        let brightness = byte(args, "backlight.brightness")?;
        add("backlight.brightness", Field::BacklightBrightness, brightness);
        let breathing = optional_bool(args, "backlight.breathing")?;
        add("backlight.breathing", Field::BacklightEffect, breathing.map(i64::from));
    }
    if let Some(args) = &rgblight {
        add("rgblight.brightness", Field::RgblightBrightness, byte(args, "rgblight.brightness")?);
        let effect = byte(args, "rgblight.effect")?;
        if let Some(effect) = effect
            && effect >= RGBLIGHT.len() as i64
        {
            return Err(format!("rgblight.effect {effect} is not an RGB light effect"));
        }
        add("rgblight.effect", Field::RgblightEffect, effect);
        add("rgblight.effect_speed", Field::RgblightEffectSpeed, byte(args, "rgblight.effect_speed")?);
        add("rgblight.hue", Field::RgblightHue, byte(args, "rgblight.hue")?);
        add("rgblight.saturation", Field::RgblightSat, byte(args, "rgblight.saturation")?);
    }
    if let Some(args) = &vialrgb {
        let mode = optional_int(args, "vialrgb.mode", 0, 0xffff)?;
        let supported = &keyboard.lighting.vialrgb_supported;
        if let Some(mode) = mode
            && !supported.iter().any(|&m| i64::from(m) == mode)
        {
            return Err(format!(
                "vialrgb.mode {mode} is not one of this keyboard's modes (see get_lighting)"
            ));
        }
        add("vialrgb.mode", Field::VialRgbMode, mode);
        add("vialrgb.speed", Field::VialRgbSpeed, byte(args, "vialrgb.speed")?);
        add("vialrgb.hue", Field::VialRgbHue, byte(args, "vialrgb.hue")?);
        add("vialrgb.saturation", Field::VialRgbSat, byte(args, "vialrgb.saturation")?);
        let max = i64::from(keyboard.lighting.vialrgb_max_brightness);
        let brightness = optional_int(args, "vialrgb.brightness", 0, max)?;
        add("vialrgb.brightness", Field::VialRgbVal, brightness);
    }
    if wanted.is_empty() {
        return Err("give at least one lighting value (see get_lighting)".into());
    }
    Ok(wanted)
}

/// One write per value or pair (hue with saturation) that changes, VialRGB
/// in one write, in the order of the fields.
fn changes(changed: &[&Wanted], lighting: &Lighting) -> Vec<LightingChange> {
    let has = |fields: &[Field]| changed.iter().any(|w| fields.contains(&w.field));
    let get = |field: Field| {
        changed.iter().find(|w| w.field == field).map_or_else(|| field.of(lighting), |w| w.value)
    };
    let byte = |field: Field| u8::try_from(get(field)).unwrap_or(u8::MAX);
    let mut out = Vec::new();
    if has(&[Field::BacklightBrightness]) {
        out.push(LightingChange::BacklightBrightness(byte(Field::BacklightBrightness)));
    }
    if has(&[Field::BacklightEffect]) {
        out.push(LightingChange::BacklightEffect(byte(Field::BacklightEffect)));
    }
    if has(&[Field::RgblightBrightness]) {
        out.push(LightingChange::RgblightBrightness(byte(Field::RgblightBrightness)));
    }
    if has(&[Field::RgblightEffect]) {
        out.push(LightingChange::RgblightEffect(byte(Field::RgblightEffect)));
    }
    if has(&[Field::RgblightEffectSpeed]) {
        out.push(LightingChange::RgblightEffectSpeed(byte(Field::RgblightEffectSpeed)));
    }
    if has(&[Field::RgblightHue, Field::RgblightSat]) {
        let (hue, sat) = (byte(Field::RgblightHue), byte(Field::RgblightSat));
        out.push(LightingChange::RgblightColor { hue, sat });
    }
    if has(&[
        Field::VialRgbMode,
        Field::VialRgbSpeed,
        Field::VialRgbHue,
        Field::VialRgbSat,
        Field::VialRgbVal,
    ]) {
        out.push(LightingChange::VialRgb {
            mode: get(Field::VialRgbMode),
            speed: byte(Field::VialRgbSpeed),
            hue: byte(Field::VialRgbHue),
            sat: byte(Field::VialRgbSat),
            val: byte(Field::VialRgbVal),
        });
    }
    out
}

fn fingerprint(keyboard: &Keyboard) -> String {
    let values: Vec<u16> = FIELDS.iter().map(|f| f.of(&keyboard.lighting)).collect();
    json!(values).to_string()
}

pub(crate) fn set_lighting(args: &Args, keyboard: &Keyboard) -> Result<Plan> {
    let wanted = parse(args, keyboard)?;
    let lighting = &keyboard.lighting;
    let changed: Vec<&Wanted> = wanted.iter().filter(|w| w.field.of(lighting) != w.value).collect();
    let listed: Vec<ValueChange> = changed
        .iter()
        .map(|w| ValueChange {
            label: w.label.to_owned(),
            before: w.field.of(lighting).to_string(),
            after: w.value.to_string(),
        })
        .collect();
    let values = |value: &dyn Fn(&Wanted) -> u16| -> Map<String, Value> {
        wanted.iter().map(|w| (w.label.to_owned(), value(w).into())).collect()
    };
    let asked = values(&|w| w.value);
    let previous = values(&|w| w.field.of(lighting));
    let (before, seen) = Planned(keyboard).before(fingerprint);
    Ok(Plan {
        has_changes: !changed.is_empty(),
        request: ApprovalRequest {
            tool: "set_lighting",
            keys: None,
            sections: Some(vec![Section { title: SectionTitle::Lighting, changes: listed }]),
            backup: false,
            caution: None,
        },
        before,
        seen,
        unlock: false,
        summary: summary(json!({ "lighting": asked, "previous": previous })),
        act: Act::Lighting(changes(&changed, lighting)),
    })
}
