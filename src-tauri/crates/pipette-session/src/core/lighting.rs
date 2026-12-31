// SPDX-License-Identifier: GPL-2.0-or-later
//! The lighting setters and saving them in the keyboard
//! (`useKeyboardLighting.ts`).

use pipette_vial::{
    Lighting, Protocol, ProtocolError, QMK_BACKLIGHT_BRIGHTNESS, QMK_BACKLIGHT_EFFECT,
    QMK_RGBLIGHT_BRIGHTNESS, QMK_RGBLIGHT_COLOR, QMK_RGBLIGHT_EFFECT, QMK_RGBLIGHT_EFFECT_SPEED,
};

use super::link::Link;
use super::{Core, EditError, EditResult};
use crate::ticket::Reply;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightingChange {
    BacklightBrightness(u8),
    BacklightEffect(u8),
    RgblightBrightness(u8),
    RgblightEffect(u8),
    RgblightEffectSpeed(u8),
    RgblightColor {
        hue: u8,
        sat: u8,
    },
    VialRgbMode(u16),
    VialRgbSpeed(u8),
    VialRgbColor {
        hue: u8,
        sat: u8,
    },
    VialRgbBrightness(u8),
    VialRgbHsv {
        hue: u8,
        sat: u8,
        val: u8,
    },
    /// Every VialRGB value in one write.
    VialRgb {
        mode: u16,
        speed: u8,
        hue: u8,
        sat: u8,
        val: u8,
    },
}

impl LightingChange {
    /// `lighting` as it is once this change is written, for a view to show
    /// before the keyboard has answered.
    pub fn applied(self, lighting: &Lighting) -> Lighting {
        changed(lighting, self).0
    }
}

/// The one request a change takes.
enum Write {
    Value(u8, u8),
    Color(u8, u8),
    VialRgb,
}

/// `lighting` as it is after `change`, and what says so to the keyboard.
/// VialRGB brightness is kept at the keyboard's maximum: the firmware caps it
/// in a lit mode.
fn changed(lighting: &Lighting, change: LightingChange) -> (Lighting, Write) {
    let mut new = lighting.clone();
    let write = match change {
        LightingChange::BacklightBrightness(v) => {
            new.backlight_brightness = v;
            Write::Value(QMK_BACKLIGHT_BRIGHTNESS, v)
        }
        LightingChange::BacklightEffect(v) => {
            new.backlight_effect = v;
            Write::Value(QMK_BACKLIGHT_EFFECT, v)
        }
        LightingChange::RgblightBrightness(v) => {
            new.rgblight_brightness = v;
            Write::Value(QMK_RGBLIGHT_BRIGHTNESS, v)
        }
        LightingChange::RgblightEffect(v) => {
            new.rgblight_effect = v;
            Write::Value(QMK_RGBLIGHT_EFFECT, v)
        }
        LightingChange::RgblightEffectSpeed(v) => {
            new.rgblight_effect_speed = v;
            Write::Value(QMK_RGBLIGHT_EFFECT_SPEED, v)
        }
        LightingChange::RgblightColor { hue, sat } => {
            (new.rgblight_hue, new.rgblight_sat) = (hue, sat);
            Write::Color(hue, sat)
        }
        LightingChange::VialRgbMode(mode) => {
            new.vialrgb_mode = mode;
            Write::VialRgb
        }
        LightingChange::VialRgbSpeed(speed) => {
            new.vialrgb_speed = speed;
            Write::VialRgb
        }
        LightingChange::VialRgbColor { hue, sat } => {
            (new.vialrgb_hue, new.vialrgb_sat) = (hue, sat);
            Write::VialRgb
        }
        LightingChange::VialRgbBrightness(val) => {
            new.vialrgb_val = val;
            Write::VialRgb
        }
        LightingChange::VialRgbHsv { hue, sat, val } => {
            (new.vialrgb_hue, new.vialrgb_sat, new.vialrgb_val) = (hue, sat, val);
            Write::VialRgb
        }
        LightingChange::VialRgb { mode, speed, hue, sat, val } => {
            (new.vialrgb_mode, new.vialrgb_speed) = (mode, speed);
            (new.vialrgb_hue, new.vialrgb_sat, new.vialrgb_val) = (hue, sat, val);
            Write::VialRgb
        }
    };
    if matches!(write, Write::VialRgb) {
        new.vialrgb_val = new.vialrgb_val.min(new.vialrgb_max_brightness);
    }
    (new, write)
}

fn send(protocol: &Protocol<Link>, lighting: &Lighting, write: &Write) -> Result<(), ProtocolError> {
    match *write {
        Write::Value(id, v) => protocol.set_lighting_value(id, &[v]),
        Write::Color(hue, sat) => protocol.set_lighting_value(QMK_RGBLIGHT_COLOR, &[hue, sat]),
        Write::VialRgb => protocol.set_vialrgb_mode(
            lighting.vialrgb_mode,
            lighting.vialrgb_speed,
            lighting.vialrgb_hue,
            lighting.vialrgb_sat,
            lighting.vialrgb_val,
        ),
    }
}

impl Core {
    pub(crate) fn set_lighting(&mut self, change: LightingChange, reply: Reply<EditResult>) {
        self.submit_write(move |core, gate| {
            let result = gate.and_then(|()| {
                let keyboard = core.keyboard.as_ref().ok_or(EditError::NotConnected)?;
                let (lighting, write) = changed(&keyboard.lighting, change);
                core.send(|p| send(p, &lighting, &write))?;
                core.keyboard_mut().ok_or(EditError::NotConnected)?.lighting = lighting;
                core.edited();
                Ok(())
            });
            reply.send(result);
        });
    }

    /// Stores the current lighting in the keyboard.
    pub(crate) fn save_lighting(&mut self, reply: Reply<EditResult>) {
        self.submit_write(move |core, gate| {
            reply.send(gate.and_then(|()| core.send(Protocol::save_lighting)));
        });
    }
}
