//! Replay buffer: a ring of encoded packets covering the last N seconds.
//!
//! All timestamps are in microseconds (common time base 1/1_000_000).

use std::collections::VecDeque;

use bytes::Bytes;

/// Stream an encoded packet belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Video,
    /// Audio track index (wired in by the audio plan).
    Audio(u8),
}

/// One encoded packet. Timestamps are in microseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedPacket {
    pub stream: StreamKind,
    pub data: Bytes,
    pub pts: i64,
    pub dts: i64,
    pub duration: i64,
    pub keyframe: bool,
}

/// Position of a video keyframe in the buffer.
#[derive(Debug, Clone, Copy)]
struct Keyframe {
    /// Sequence number of the packet (monotonic across pushes).
    seq: u64,
    pts: i64,
}

/// In-memory ring of encoded packets that always starts on a video keyframe.
///
/// Eviction drops whole GOPs from the front, as long as the remaining video
/// still covers at least `max_duration_us`.
#[derive(Debug)]
pub struct ReplayBuffer {
    max_duration_us: i64,
    packets: VecDeque<EncodedPacket>,
    /// Video keyframes currently in `packets`, oldest first.
    keyframes: VecDeque<Keyframe>,
    /// Sequence number of `packets[0]`.
    head_seq: u64,
    /// Sequence number given to the next pushed packet.
    next_seq: u64,
    bytes: usize,
    /// Largest video pts in the buffer.
    newest_video_pts: i64,
}

impl ReplayBuffer {
    pub fn new(max_duration_us: i64) -> Self {
        Self {
            max_duration_us,
            packets: VecDeque::new(),
            keyframes: VecDeque::new(),
            head_seq: 0,
            next_seq: 0,
            bytes: 0,
            newest_video_pts: 0,
        }
    }

    /// Appends a packet, then evicts old GOPs beyond the max duration.
    ///
    /// Packets arriving before the first video keyframe are dropped: they
    /// could not be decoded, and the buffer must start on a keyframe.
    pub fn push(&mut self, p: EncodedPacket) {
        let is_video = p.stream == StreamKind::Video;
        let is_keyframe = is_video && p.keyframe;
        if self.keyframes.is_empty() && !is_keyframe {
            return;
        }

        let seq = self.next_seq;
        self.next_seq += 1;
        if self.packets.is_empty() {
            self.head_seq = seq;
            self.newest_video_pts = p.pts;
        }
        if is_video {
            self.newest_video_pts = self.newest_video_pts.max(p.pts);
        }
        if is_keyframe {
            self.keyframes.push_back(Keyframe { seq, pts: p.pts });
        }
        self.bytes += p.data.len();
        self.packets.push_back(p);

        if is_video {
            self.evict();
        }
    }

    /// Drops the oldest GOP while the video from the next keyframe onwards
    /// still covers `max_duration_us`.
    fn evict(&mut self) {
        while let Some(&next) = self.keyframes.get(1) {
            if self.newest_video_pts - next.pts < self.max_duration_us {
                break;
            }
            while self.head_seq < next.seq {
                let p = self
                    .packets
                    .pop_front()
                    .expect("keyframe seq is inside the buffer");
                self.bytes -= p.data.len();
                self.head_seq += 1;
            }
            self.keyframes.pop_front();
        }
    }

    /// Copies the packets of the last `last_us` microseconds (cheap: payloads
    /// are reference counted).
    ///
    /// Starts at the latest video keyframe with `pts <= newest_video_pts - last_us`,
    /// or at the first keyframe if the buffer is shorter. Audio packets are kept
    /// only if their pts is at or after that keyframe.
    pub fn snapshot(&self, last_us: i64) -> Vec<EncodedPacket> {
        let Some(&first) = self.keyframes.front() else {
            return Vec::new();
        };
        let threshold = self.newest_video_pts.saturating_sub(last_us);
        let start = self
            .keyframes
            .iter()
            .rev()
            .find(|k| k.pts <= threshold)
            .copied()
            .unwrap_or(first);

        let skip = usize::try_from(start.seq - self.head_seq).expect("buffer index fits usize");
        self.packets
            .iter()
            .skip(skip)
            .filter(|p| p.stream == StreamKind::Video || p.pts >= start.pts)
            .cloned()
            .collect()
    }

    /// Empties the buffer (e.g. after an encoder reset).
    pub fn clear(&mut self) {
        self.packets.clear();
        self.keyframes.clear();
        self.head_seq = self.next_seq;
        self.bytes = 0;
        self.newest_video_pts = 0;
    }

    /// Total payload size of the buffered packets.
    pub fn len_bytes(&self) -> usize {
        self.bytes
    }

    /// Video pts span from the first keyframe to the newest video packet.
    pub fn span_us(&self) -> i64 {
        self.keyframes
            .front()
            .map_or(0, |k| self.newest_video_pts - k.pts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME_US: i64 = 16_667;
    const GOP: i64 = 60;
    const AUDIO_FRAME_US: i64 = 21_333;
    /// Audio packets reach the buffer this late relative to video.
    const AUDIO_LAG_US: i64 = 50_000;

    fn video(i: i64) -> EncodedPacket {
        EncodedPacket {
            stream: StreamKind::Video,
            data: Bytes::from(vec![0u8; 100]),
            pts: i * FRAME_US,
            dts: i * FRAME_US,
            duration: FRAME_US,
            keyframe: i % GOP == 0,
        }
    }

    fn audio(pts: i64) -> EncodedPacket {
        EncodedPacket {
            stream: StreamKind::Audio(0),
            data: Bytes::from(vec![1u8; 10]),
            pts,
            dts: pts,
            duration: AUDIO_FRAME_US,
            keyframe: true,
        }
    }

    /// Video at 60 fps, keyframe every 60 frames.
    fn feed_video(rb: &mut ReplayBuffer, frames: i64) {
        for i in 0..frames {
            rb.push(video(i));
        }
    }

    /// Same video, with Audio(0) packets interleaved, pushed `AUDIO_LAG_US` late.
    /// Returns the pts of every audio packet pushed.
    fn feed_video_and_audio(rb: &mut ReplayBuffer, frames: i64) -> Vec<i64> {
        let mut audio_pts = Vec::new();
        let mut next_audio = 0;
        for i in 0..frames {
            let v = video(i);
            while next_audio + AUDIO_LAG_US <= v.pts {
                rb.push(audio(next_audio));
                audio_pts.push(next_audio);
                next_audio += AUDIO_FRAME_US;
            }
            rb.push(v);
        }
        audio_pts
    }

    #[test]
    fn evicts_to_max_duration_on_keyframe_boundary() {
        let mut rb = ReplayBuffer::new(10_000_000);
        feed_video(&mut rb, 60 * 30); // 30 s
        assert!(rb.span_us() <= 11_000_000 && rb.span_us() >= 10_000_000);
        assert!(rb.snapshot(i64::MAX)[0].keyframe);
    }

    #[test]
    fn snapshot_starts_on_keyframe_at_or_before_window() {
        let mut rb = ReplayBuffer::new(120_000_000);
        feed_video(&mut rb, 60 * 20);
        let s = rb.snapshot(5_000_000);
        assert!(s[0].keyframe);
        let span = s.last().unwrap().pts - s[0].pts;
        assert!((5_000_000..6_000_000).contains(&span));
    }

    #[test]
    fn snapshot_shorter_buffer_returns_everything() {
        // Review Focus: save requested right after start.
        let mut rb = ReplayBuffer::new(120_000_000);
        feed_video(&mut rb, 60 * 3);
        assert_eq!(rb.snapshot(120_000_000).len(), 180);
    }

    #[test]
    fn snapshot_includes_audio_after_start() {
        let mut rb = ReplayBuffer::new(120_000_000);
        let audio_pts = feed_video_and_audio(&mut rb, 60 * 20);
        let s = rb.snapshot(5_000_000);

        assert_eq!(s[0].stream, StreamKind::Video);
        assert!(s[0].keyframe);
        let start = s[0].pts;

        let snap_audio: Vec<i64> = s
            .iter()
            .filter(|p| p.stream == StreamKind::Audio(0))
            .map(|p| p.pts)
            .collect();
        // No audio from before the first keyframe...
        assert!(snap_audio.iter().all(|&pts| pts >= start));
        // ...but every audio packet from that point on is kept.
        let expected: Vec<i64> = audio_pts.into_iter().filter(|&pts| pts >= start).collect();
        assert!(!expected.is_empty());
        assert_eq!(snap_audio, expected);
        // Video is complete from the keyframe to the newest frame.
        let video_count = s.iter().filter(|p| p.stream == StreamKind::Video).count() as i64;
        assert_eq!(video_count, 60 * 20 - start / FRAME_US);
    }

    #[test]
    fn eviction_keeps_audio_after_cut_point() {
        let mut rb = ReplayBuffer::new(10_000_000);
        feed_video_and_audio(&mut rb, 60 * 30);
        let s = rb.snapshot(i64::MAX);
        assert!(s[0].keyframe && s[0].stream == StreamKind::Video);
        assert!(s.iter().any(|p| p.stream == StreamKind::Audio(0)));
        assert!(s.iter().all(|p| p.pts >= s[0].pts));
    }

    #[test]
    fn clear_empties() {
        let mut rb = ReplayBuffer::new(120_000_000);
        feed_video_and_audio(&mut rb, 60 * 3);
        assert!(rb.len_bytes() > 0);
        rb.clear();
        assert_eq!(rb.len_bytes(), 0);
        assert_eq!(rb.span_us(), 0);
        assert!(rb.snapshot(i64::MAX).is_empty());
        // Still usable after clear (encoder reset on resolution change).
        feed_video(&mut rb, 60);
        assert_eq!(rb.snapshot(i64::MAX).len(), 60);
        assert_eq!(rb.len_bytes(), 60 * 100);
    }
}
