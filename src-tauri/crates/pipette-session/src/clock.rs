// SPDX-License-Identifier: GPL-2.0-or-later
//! The time the session reads.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub trait Clock: Send + Sync {
    /// Milliseconds since the epoch: the time of recorded events and saved
    /// files.
    fn now_ms(&self) -> u64;

    /// A time that only goes forward and counts the time the computer sleeps,
    /// for deadlines and the elapsed times of a typing test.
    fn monotonic_ms(&self) -> u64 {
        self.now_ms()
    }
}

/// A monotonic clock that keeps counting while the computer sleeps, which
/// `std::time::Instant` does not on every system.
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod awake_or_asleep {
    use rustix::time::{ClockId, clock_gettime};

    /// `CLOCK_BOOTTIME` is Linux's monotonic clock that also counts the time
    /// suspended (clock_gettime(2)).
    #[cfg(target_os = "linux")]
    const CLOCK: ClockId = ClockId::Boottime;
    /// macOS's `CLOCK_MONOTONIC` goes on while the system is asleep, unlike
    /// its `CLOCK_UPTIME_RAW` (clock_gettime(3)).
    #[cfg(target_os = "macos")]
    const CLOCK: ClockId = ClockId::Monotonic;

    #[derive(Debug)]
    pub(super) struct Since(u64);

    fn read_ms() -> u64 {
        let time = clock_gettime(CLOCK);
        let seconds = u64::try_from(time.tv_sec).unwrap_or(0);
        let nanos = u64::try_from(time.tv_nsec).unwrap_or(0);
        seconds.saturating_mul(1000).saturating_add(nanos / 1_000_000)
    }

    impl Since {
        pub(super) fn now() -> Self {
            Self(read_ms())
        }

        pub(super) fn elapsed_ms(&self) -> u64 {
            read_ms().saturating_sub(self.0)
        }
    }
}

/// On Windows `Instant` reads `QueryPerformanceCounter`, which counts the
/// time the machine is in a sleep state.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod awake_or_asleep {
    use std::time::Instant;

    #[derive(Debug)]
    pub(super) struct Since(Instant);

    impl Since {
        pub(super) fn now() -> Self {
            Self(Instant::now())
        }

        pub(super) fn elapsed_ms(&self) -> u64 {
            u64::try_from(self.0.elapsed().as_millis()).unwrap_or(u64::MAX)
        }
    }
}

/// The system's clocks.
#[derive(Debug)]
pub struct SystemClock {
    started: awake_or_asleep::Since,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self { started: awake_or_asleep::Since::now() }
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    }

    fn monotonic_ms(&self) -> u64 {
        self.started.elapsed_ms()
    }
}

/// A clock that moves only when told to.
#[derive(Debug, Default)]
pub struct ManualClock(AtomicU64);

impl ManualClock {
    pub fn new(now_ms: u64) -> Self {
        Self(AtomicU64::new(now_ms))
    }

    pub fn advance(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_system_clock_starts_near_zero_and_goes_forward() {
        let clock = SystemClock::default();
        let first = clock.monotonic_ms();
        assert!(first < 1_000, "{first}");
        thread::sleep(Duration::from_millis(20));
        assert!(clock.monotonic_ms() >= first + 19);
    }
}
