// SPDX-License-Identifier: GPL-2.0-or-later
//! The system's random numbers for the words and the ids of runs.

use pipette_typing_test::entropy::{Entropy, uuid_v4};

/// Draws from the system. Where it gives none, a counter keeps the runs
/// apart, so that results and logs still have ids of their own.
#[derive(Debug, Default)]
pub struct SystemEntropy {
    fallback: u64,
}

impl SystemEntropy {
    fn bytes(&mut self) -> [u8; 16] {
        let mut bytes = [0; 16];
        if let Err(err) = getrandom::fill(&mut bytes) {
            log::warn!("[typing-test] the system gave no random bytes: {err}");
            self.fallback = self.fallback.wrapping_add(1);
            let nanos = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos());
            bytes = (nanos ^ u128::from(self.fallback) << 64).to_le_bytes();
        }
        bytes
    }
}

impl Entropy for SystemEntropy {
    fn random(&mut self) -> f64 {
        let bytes = self.bytes();
        let mut low = [0; 8];
        low.copy_from_slice(&bytes[..8]);
        // 53 bits, the precision of an `f64`.
        (u64::from_le_bytes(low) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn run_id(&mut self) -> String {
        uuid_v4(self.bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_are_below_one_and_ids_differ() {
        let mut entropy = SystemEntropy::default();
        assert!((0..100).map(|_| entropy.random()).all(|n| (0.0..1.0).contains(&n)));
        assert_ne!(entropy.run_id(), entropy.run_id());
    }
}
