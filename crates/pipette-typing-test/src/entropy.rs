// SPDX-License-Identifier: GPL-2.0-or-later
//! Where randomness comes from, so that a recorded sequence of draws gives
//! the same words again.

/// The random sources of a run.
pub trait Entropy {
    /// `Math.random()`: a number from 0 up to, not including, 1.
    fn random(&mut self) -> f64;

    /// `crypto.randomUUID()`: the id of a new run.
    fn run_id(&mut self) -> String;
}

/// A random integer from `min` to `max`, both included, from one draw.
pub fn random_int(entropy: &mut dyn Entropy, min: f64, max: f64) -> f64 {
    (entropy.random() * (max - min + 1.0)).floor() + min
}

/// A random index below `len` from one draw. `len` must not be 0.
pub(crate) fn random_index(entropy: &mut dyn Entropy, len: usize) -> usize {
    (random_int(entropy, 0.0, len as f64 - 1.0) as usize).min(len.saturating_sub(1))
}

/// The version 4 UUID text of 16 random bytes, as `crypto.randomUUID()`
/// writes it.
pub fn uuid_v4(mut bytes: [u8; 16]) -> String {
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let mut out = String::with_capacity(36);
    for (i, byte) in bytes.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0x0f), 16).unwrap_or('0'));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uuid_carries_its_version_and_variant() {
        assert_eq!(uuid_v4([0; 16]), "00000000-0000-4000-8000-000000000000");
        assert_eq!(uuid_v4([0xff; 16]), "ffffffff-ffff-4fff-bfff-ffffffffffff");
    }
}
