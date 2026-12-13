//! Upload rate limit, shared between the thread that sends and the one that
//! decides (the share queue follows the running game), and changed while a
//! body is going out.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Largest block read from a body at once: the cap is applied block by block.
pub(crate) const BLOCK: usize = 64 * 1024;

/// Longest sleep between two looks at the cancel flag and at the rate.
const SLICE: Duration = Duration::from_millis(50);

/// How often a paused upload looks again.
const PAUSE_POLL: Duration = Duration::from_millis(20);

/// Rate cap and pause of the uploads. Every body sent with a
/// [`Control`](crate::Control) follows it, changes included, within 100 ms.
#[derive(Debug, Default)]
pub struct Throttle {
    /// Bytes per second; 0 means unlimited.
    rate_bytes_per_s: AtomicU64,
    paused: AtomicBool,
}

impl Throttle {
    /// An unlimited, running throttle.
    pub fn new() -> Arc<Throttle> {
        Arc::new(Throttle::default())
    }

    /// Caps the rate at `bytes_per_s`; 0 lifts the cap.
    pub fn set_rate(&self, bytes_per_s: u64) {
        self.rate_bytes_per_s.store(bytes_per_s, Ordering::Relaxed);
    }

    /// Holds (or releases) the bodies being sent. A held body still answers a
    /// cancel.
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    /// The cap in bytes per second; 0 means unlimited.
    pub fn rate(&self) -> u64 {
        self.rate_bytes_per_s.load(Ordering::Relaxed)
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
}

/// Pacing of one body against a [`Throttle`].
///
/// It keeps a debt in bytes: every block sent adds to it, time pays it off at
/// the current rate, and the next block waits until nothing is owed. A rate
/// changed half way applies to what is still owed.
pub(crate) struct Pacer {
    /// Bytes sent that time has not paid for yet. Negative after a late
    /// wake-up, down to one block: the next wait is shorter by as much, so the
    /// average holds the cap.
    debt: f64,
    /// When the debt was last brought up to date; `None` before the first block.
    last: Option<Instant>,
}

impl Pacer {
    pub(crate) fn new() -> Pacer {
        Pacer {
            debt: 0.0,
            last: None,
        }
    }

    /// Blocks until the next block may go. `false`: cancelled meanwhile.
    pub(crate) fn wait(&mut self, cancel: &AtomicBool, throttle: &Throttle) -> bool {
        loop {
            if cancel.load(Ordering::SeqCst) {
                return false;
            }
            let now = Instant::now();
            if throttle.paused() {
                // A pause pays nothing off.
                self.last = Some(now);
                std::thread::sleep(PAUSE_POLL);
                continue;
            }
            let rate = throttle.rate();
            if rate == 0 {
                self.debt = 0.0;
                self.last = Some(now);
                return true;
            }
            let rate = rate as f64;
            let paid = self
                .last
                .map_or(0.0, |last| now.duration_since(last).as_secs_f64() * rate);
            self.last = Some(now);
            self.debt = (self.debt - paid).max(-(BLOCK as f64));
            if self.debt <= 0.0 {
                return true;
            }
            std::thread::sleep(Duration::from_secs_f64(self.debt / rate).min(SLICE));
        }
    }

    /// Records `bytes` sent.
    pub(crate) fn sent(&mut self, bytes: usize) {
        self.debt += bytes as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unlimited_pacer_never_waits() {
        let cancel = AtomicBool::new(false);
        let throttle = Throttle::new();
        let mut pacer = Pacer::new();
        let start = Instant::now();
        for _ in 0..1000 {
            assert!(pacer.wait(&cancel, &throttle));
            pacer.sent(BLOCK);
        }
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn a_slow_sender_earns_no_burst() {
        // One second idle at 64 KiB/s must not let more than the one-block
        // credit through at once.
        let cancel = AtomicBool::new(false);
        let throttle = Throttle::new();
        throttle.set_rate(BLOCK as u64);
        let mut pacer = Pacer::new();
        assert!(pacer.wait(&cancel, &throttle));
        pacer.sent(1);
        std::thread::sleep(Duration::from_millis(1000));
        let start = Instant::now();
        for _ in 0..3 {
            assert!(pacer.wait(&cancel, &throttle));
            pacer.sent(BLOCK / 4);
        }
        // Quarter-second pieces: these three ride on the one-block credit.
        assert!(start.elapsed() < Duration::from_millis(100));
        for _ in 0..4 {
            assert!(pacer.wait(&cancel, &throttle));
            pacer.sent(BLOCK / 4);
        }
        assert!(start.elapsed() >= Duration::from_millis(400));
    }

    #[test]
    fn a_cancel_ends_the_wait() {
        let cancel = AtomicBool::new(false);
        let throttle = Throttle::new();
        throttle.set_paused(true);
        let mut pacer = Pacer::new();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                cancel.store(true, Ordering::SeqCst);
            });
            let start = Instant::now();
            assert!(!pacer.wait(&cancel, &throttle));
            assert!(start.elapsed() < Duration::from_millis(300));
        });
    }
}
