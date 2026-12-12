//! Continuous audio timeline: places timestamped capture chunks on a gapless
//! 48 kHz stereo stream.
//!
//! WASAPI hands over chunks of samples with a QPC timestamp, but a loopback
//! delivers nothing while its process is silent, and the sound card clock
//! drifts slightly against QPC. The timeline turns that into a continuous
//! stream in step with the video clock:
//!
//! - positions are counted in frames (one frame = one sample per channel) on an
//!   absolute grid from the recorder origin (time 0), with integer math, so a
//!   long session accumulates no rounding error and every timeline, whenever it
//!   was created, cuts frames at the same instants: pulling several timelines to
//!   the same time yields the same number of frames, ready to be mixed;
//! - each `push` is laid right after the previous one unless its timestamp is
//!   more than [`MAX_DRIFT_US`] away from that expected position, in which case
//!   the timeline re-anchors on the timestamp (gap → silence, overlap → the
//!   incoming samples for frames already covered are dropped);
//! - `pull_until` hands out the stream up to a time, silence where nothing
//!   arrived; samples that arrive later for a period already pulled are dropped.

use super::{CHANNELS, SAMPLE_RATE};

/// Largest gap between a chunk's timestamp and its expected position that is
/// absorbed without re-anchoring (20 ms).
pub const MAX_DRIFT_US: i64 = 20_000;

/// Converts a duration in µs into frames at [`SAMPLE_RATE`], rounded to the
/// nearest frame (halves round up).
fn us_to_frames(us: i64) -> i64 {
    (us * RATE + 500_000).div_euclid(1_000_000)
}

const RATE: i64 = SAMPLE_RATE as i64;

/// One audio source placed on a continuous 48 kHz stereo timeline.
pub struct AudioTimeline {
    /// Frame (absolute grid) where the next pushed sample is expected.
    next: i64,
    /// Absolute frame up to which `pull_until` has handed samples out
    /// (= current position).
    pulled: i64,
    /// Interleaved samples of frames `pulled .. pulled + buf.len() / CHANNELS`.
    buf: Vec<f32>,
}

impl AudioTimeline {
    /// Creates an empty timeline starting at `start_us` (µs, recorder clock),
    /// rounded to the nearest frame of the absolute grid.
    pub fn new(start_us: i64) -> Self {
        let start_frame = us_to_frames(start_us);
        Self {
            next: start_frame,
            pulled: start_frame,
            buf: Vec::new(),
        }
    }

    /// End (exclusive frame) of what is already decided: pulled or buffered.
    fn covered(&self) -> i64 {
        self.pulled + (self.buf.len() / CHANNELS) as i64
    }

    /// Places a chunk of interleaved stereo samples whose first frame was
    /// captured at `at_us`.
    ///
    /// `interleaved.len()` must be a multiple of [`CHANNELS`]: a half frame has
    /// no meaning. This is checked by a `debug_assert!`; in release builds a
    /// trailing half frame is ignored.
    pub fn push(&mut self, interleaved: &[f32], at_us: i64) {
        debug_assert!(
            interleaved.len().is_multiple_of(CHANNELS),
            "audio chunks must hold whole stereo frames (got {} samples)",
            interleaved.len()
        );
        let frames = interleaved.len() / CHANNELS;
        // Offset between the timestamp and the expected position, scaled by
        // 1e6 × RATE to stay exact in integers.
        let offset = at_us * RATE - self.next * 1_000_000;
        let pos = if offset.abs() > MAX_DRIFT_US * RATE {
            let anchor = us_to_frames(at_us);
            tracing::debug!(
                "audio timeline re-anchored by {} frames at {at_us} µs",
                anchor - self.next
            );
            anchor
        } else {
            self.next
        };
        self.next = pos + frames as i64;

        let covered = self.covered();
        if pos > covered {
            // Gap: silence up to the chunk.
            let len = self.buf.len() + (pos - covered) as usize * CHANNELS;
            self.buf.resize(len, 0.0);
        }
        // Frames already covered (overlap, or a period already pulled) are dropped.
        let skip = (covered - pos).clamp(0, frames as i64) as usize;
        self.buf
            .extend_from_slice(&interleaved[skip * CHANNELS..frames * CHANNELS]);
    }

    /// Returns the interleaved samples from the current position up to `until_us`
    /// (exactly `round(until_us → frames) − position` frames, silence where
    /// nothing arrived) and moves the position there. Returns an empty Vec when
    /// `until_us` is not past the current position.
    pub fn pull_until(&mut self, until_us: i64) -> Vec<f32> {
        let target = us_to_frames(until_us);
        if target <= self.pulled {
            return Vec::new();
        }
        let len = (target - self.pulled) as usize * CHANNELS;
        self.pulled = target;
        if self.buf.len() > len {
            let out = self.buf[..len].to_vec();
            self.buf.drain(..len);
            out
        } else {
            let mut out = std::mem::take(&mut self.buf);
            out.resize(len, 0.0);
            out
        }
    }

    /// Frame where the next pushed sample is expected.
    #[cfg(test)]
    fn next_frame(&self) -> i64 {
        self.next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAMES_PER_MS: usize = SAMPLE_RATE as usize / 1000;

    /// `frames` stereo frames of non-zero, distinct values starting at `seed`.
    fn signal(frames: usize, seed: usize) -> Vec<f32> {
        (0..frames * CHANNELS)
            .map(|i| 1.0 + ((seed + i) % 10_000) as f32 / 10_000.0)
            .collect()
    }

    fn silence(frames: usize) -> Vec<f32> {
        vec![0.0; frames * CHANNELS]
    }

    #[test]
    fn rounding_of_us_to_frames() {
        assert_eq!(us_to_frames(0), 0);
        assert_eq!(us_to_frames(1_000_000), 48_000);
        assert_eq!(us_to_frames(10_010), 480); // 480.48
        assert_eq!(us_to_frames(20_011), 961); // 960.528
        assert_eq!(us_to_frames(-10_010), -480);
    }

    #[test]
    fn continuous_stream_comes_out_unchanged() {
        let mut tl = AudioTimeline::new(0);
        let mut expected = Vec::new();
        for k in 0..10 {
            let chunk = signal(10 * FRAMES_PER_MS, k * 7919);
            // Timestamps jitter by a few ms, well under the re-anchor threshold.
            let jitter = [0, 3_000, -4_000, 1_500, -2_000][k % 5];
            tl.push(&chunk, k as i64 * 10_000 + jitter);
            expected.extend_from_slice(&chunk);
        }
        assert_eq!(tl.pull_until(100_000), expected);
    }

    #[test]
    fn gap_of_500_ms_becomes_24000_frames_of_silence() {
        let mut tl = AudioTimeline::new(1_000_000);
        let a = signal(4_800, 1);
        let b = signal(4_800, 2);
        tl.push(&a, 1_000_000);
        tl.push(&b, 1_600_000); // a ends at 1.1 s: 500 ms gap
        let out = tl.pull_until(1_700_000);
        let mut expected = a.clone();
        expected.extend_from_slice(&silence(24_000));
        expected.extend_from_slice(&b);
        assert_eq!(out, expected);
    }

    #[test]
    fn overlap_of_30_ms_is_not_duplicated() {
        let mut tl = AudioTimeline::new(0);
        let a = signal(4_800, 1);
        let b = signal(4_800, 2);
        tl.push(&a, 0);
        tl.push(&b, 70_000); // expected at 100 ms: 30 ms (1440 frames) overlap
        let out = tl.pull_until(170_000);
        let mut expected = a.clone();
        expected.extend_from_slice(&b[1_440 * CHANNELS..]);
        assert_eq!(out, expected);
    }

    #[test]
    fn small_offsets_do_not_re_anchor() {
        let mut tl = AudioTimeline::new(0);
        let a = signal(4_800, 1);
        let b = signal(4_800, 2);
        tl.push(&a, 0);
        tl.push(&b, 119_000); // 19 ms late: still laid right after a
        let mut expected = a.clone();
        expected.extend_from_slice(&b);
        assert_eq!(tl.pull_until(200_000), expected);
    }

    #[test]
    fn no_push_gives_silence_of_the_right_length() {
        let mut tl = AudioTimeline::new(5_000_000);
        assert_eq!(tl.pull_until(6_000_000), silence(48_000));
        assert_eq!(tl.pull_until(6_010_010), silence(480));
        // round(1020.011 ms) = 48961 frames; 48480 already pulled.
        assert_eq!(tl.pull_until(6_020_011), silence(481));
        assert!(tl.pull_until(6_000_000).is_empty());
        assert!(tl.pull_until(6_020_011).is_empty());
        assert!(tl.pull_until(0).is_empty());
    }

    #[test]
    fn late_samples_for_a_pulled_period_are_dropped() {
        let mut tl = AudioTimeline::new(0);
        let a = signal(4_800, 1);
        tl.push(&a, 0);
        let mut expected = a.clone();
        expected.extend_from_slice(&silence(4_800));
        assert_eq!(tl.pull_until(200_000), expected);

        // Arrives in sequence (expected at 100 ms) but 0–200 ms is already out:
        // the first 100 ms are dropped, the last 50 ms land at 200 ms.
        let b = signal(7_200, 2);
        tl.push(&b, 100_000);
        assert_eq!(tl.pull_until(250_000), b[4_800 * CHANNELS..].to_vec());

        // Entirely inside the pulled period: dropped.
        tl.push(&signal(2_400, 3), 200_000);
        assert_eq!(tl.pull_until(300_000), silence(2_400));
    }

    /// Source clock 0.1 % fast over one hour: the source delivers 48 048 frames
    /// per real second, timestamped with the true (QPC) time.
    #[test]
    fn drift_of_0_1_percent_over_one_hour_stays_within_20_ms() {
        const SOURCE_RATE: i64 = 48_048;
        const CHUNK: usize = 4_800; // ≈ 99.9 ms of real time
        let chunk = signal(CHUNK, 0);
        let mut tl = AudioTimeline::new(0);
        let mut delivered: i64 = 0; // source frames so far
        let mut pulled_frames: i64 = 0;
        let mut re_anchors = 0;
        let mut max_offset_us: i64 = 0;
        loop {
            // True time of the chunk's first frame, in µs.
            let at_us = delivered * 1_000_000 / SOURCE_RATE;
            if at_us >= 3_600_000_000 {
                break;
            }
            let before = tl.next_frame();
            tl.push(&chunk, at_us);
            let placed = tl.next_frame() - CHUNK as i64;

            // Offset between where the chunk landed and when it was captured.
            let dev_before = at_us * 48_000 - before * 1_000_000;
            let offset_us = (placed * 1_000_000 - at_us * 48_000).abs() / 48_000;
            if dev_before.abs() > MAX_DRIFT_US * 48_000 {
                assert_eq!(placed, us_to_frames(at_us), "re-anchor on the timestamp");
                re_anchors += 1;
            } else {
                assert_eq!(placed, before, "no jump while under 20 ms");
            }
            assert!(
                offset_us <= MAX_DRIFT_US,
                "offset {offset_us} µs at {at_us} µs"
            );
            max_offset_us = max_offset_us.max(offset_us);

            delivered += CHUNK as i64;
            let out = tl.pull_until(at_us - 100_000);
            pulled_frames += (out.len() / CHANNELS) as i64;
            assert_eq!(pulled_frames, us_to_frames(at_us - 100_000).max(0));
        }
        // 1 ms of drift per second: a re-anchor about every 20 s.
        assert!((170..=185).contains(&re_anchors), "{re_anchors} re-anchors");
        assert!(max_offset_us >= 19_000, "max offset {max_offset_us} µs");
    }

    /// Timelines created at different times share one frame grid (frames from
    /// the recorder origin), so pulling them to the same time always yields the
    /// same number of frames and their outputs can be mixed sample for sample.
    #[test]
    fn timelines_with_different_starts_pull_the_same_lengths() {
        let mut a = AudioTimeline::new(0);
        let mut b = AudioTimeline::new(10);
        // Created later, at an arbitrary offset: first pull it to where the
        // others are, then they must stay in lockstep.
        let mut c = AudioTimeline::new(123_457);
        let mut until = 0;
        let mut synced_c = false;
        for step in 0..2_000 {
            until += 10_010 + (step % 7) * 3;
            let (la, lb) = (a.pull_until(until).len(), b.pull_until(until).len());
            assert_eq!(la, lb, "a/b at {until} µs");
            if until >= 123_457 {
                let lc = c.pull_until(until).len();
                if synced_c {
                    assert_eq!(la, lc, "a/c at {until} µs");
                }
                synced_c = true;
            }
        }
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "whole stereo frames")]
    fn half_frame_is_rejected_in_debug() {
        AudioTimeline::new(0).push(&[0.1, 0.2, 0.3], 0);
    }
}
