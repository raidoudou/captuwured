//! The recorder's common clock: microseconds since its origin, for video and
//! audio alike.
//!
//! Video frames are timed with [`Instant`], WASAPI dates audio packets with
//! QPC positions in 100 ns units. Both read the same performance counter, so
//! the origin is taken once on each scale, at the same moment, and every
//! timestamp is expressed relative to it.

use std::time::Instant;

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// The recorder's time origin, on the [`Instant`] and QPC scales.
#[derive(Debug, Clone)]
pub struct Clock {
    epoch: Instant,
    /// The origin as a QPC position in 100 ns units (WASAPI's unit).
    epoch_qpc_100ns: i128,
}

impl Clock {
    /// A clock whose origin is now.
    pub fn start() -> Clock {
        // The counter is read on both sides of `Instant::now()` and the two
        // readings averaged, so the scales agree to well under a microsecond.
        let before = qpc();
        let epoch = Instant::now();
        let after = qpc();
        let counter = (i128::from(before) + i128::from(after)) / 2;
        Clock {
            epoch,
            epoch_qpc_100ns: counter * 10_000_000 / i128::from(qpc_frequency()),
        }
    }

    /// The origin, as an [`Instant`].
    pub fn epoch_instant(&self) -> Instant {
        self.epoch
    }

    /// Microseconds from the origin to `t` (negative before the origin).
    pub fn instant_to_us(&self, t: Instant) -> i64 {
        match t.checked_duration_since(self.epoch) {
            Some(after) => saturate(after.as_micros() as i128),
            None => saturate(-(self.epoch.duration_since(t).as_micros() as i128)),
        }
    }

    /// Microseconds from the origin to a QPC position in 100 ns units
    /// (`QPC × 10⁷ / frequency`, as WASAPI gives it); negative before the
    /// origin.
    pub fn qpc_100ns_to_us(&self, qpc_100ns: u64) -> i64 {
        saturate((i128::from(qpc_100ns) - self.epoch_qpc_100ns).div_euclid(10))
    }

    /// Microseconds from the origin to now.
    pub fn now_us(&self) -> i64 {
        self.instant_to_us(Instant::now())
    }
}

fn saturate(us: i128) -> i64 {
    us.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

fn qpc() -> i64 {
    let mut counter = 0;
    // SAFETY: the pointer is valid for the call. QPC cannot fail on
    // Windows XP and later.
    let _ = unsafe { QueryPerformanceCounter(&mut counter) };
    counter
}

fn qpc_frequency() -> i64 {
    let mut frequency = 0;
    // SAFETY: as above.
    let _ = unsafe { QueryPerformanceFrequency(&mut frequency) };
    // Never 0 on Windows XP and later; guard the division anyway.
    frequency.max(1)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// The current QPC position in 100 ns units, as WASAPI would give it.
    fn qpc_now_100ns() -> u64 {
        let mut counter = 0;
        let mut frequency = 0;
        // SAFETY: both pointers are valid for the calls.
        unsafe {
            QueryPerformanceCounter(&mut counter).unwrap();
            QueryPerformanceFrequency(&mut frequency).unwrap();
        }
        (i128::from(counter) * 10_000_000 / i128::from(frequency)) as u64
    }

    #[test]
    fn the_origin_is_zero() {
        let clock = Clock::start();
        assert_eq!(clock.instant_to_us(clock.epoch_instant()), 0);
    }

    #[test]
    fn instants_are_microseconds_from_the_origin() {
        let clock = Clock::start();
        let t = clock.epoch_instant() + Duration::from_millis(1500);
        assert_eq!(clock.instant_to_us(t), 1_500_000);
    }

    #[test]
    fn qpc_positions_match_instants() {
        let clock = Clock::start();
        std::thread::sleep(Duration::from_millis(20));
        let from_qpc = clock.qpc_100ns_to_us(qpc_now_100ns());
        let from_instant = clock.now_us();
        assert!(
            (from_qpc - from_instant).abs() <= 2_000,
            "qpc {from_qpc} µs, instant {from_instant} µs"
        );
        assert!(from_instant >= 20_000);
    }

    #[test]
    fn positions_before_the_origin_are_negative() {
        let before = qpc_now_100ns();
        std::thread::sleep(Duration::from_millis(5));
        let clock = Clock::start();
        assert!(clock.qpc_100ns_to_us(before) <= -5_000);
        assert!(clock.qpc_100ns_to_us(0) < 0);
        if let Some(t) = clock.epoch_instant().checked_sub(Duration::from_millis(5)) {
            assert_eq!(clock.instant_to_us(t), -5_000);
        }
    }
}
