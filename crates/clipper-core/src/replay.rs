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

/// How far ahead of the newest picture a clip keeps the sound (an encoder
/// gives its pictures a few frames late). Farther, it is not of this moment:
/// the PC woke up, and the sound goes on before the pictures do.
const MAX_AUDIO_LEAD_US: i64 = 2_000_000;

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
    /// Sequence number of the video packet (monotonic across pushes).
    seq: u64,
    pts: i64,
}

/// In-memory ring of encoded packets whose video always starts on a keyframe.
///
/// Video and audio are stored separately, so audio is kept by pts whatever
/// its arrival order relative to video (AMF adds several frames of latency,
/// so audio usually arrives first). Eviction drops whole video GOPs from the
/// front, as long as the remaining video still covers at least
/// `max_duration_us`, then drops audio older than the new head keyframe.
#[derive(Debug)]
pub struct ReplayBuffer {
    max_duration_us: i64,
    /// Video packets in decode order; `video[0]` is a keyframe.
    video: VecDeque<EncodedPacket>,
    /// Audio packets in push order (non-decreasing dts per track).
    audio: VecDeque<EncodedPacket>,
    /// Video keyframes currently in `video`, oldest first.
    keyframes: VecDeque<Keyframe>,
    /// Sequence number of `video[0]`.
    head_seq: u64,
    /// Sequence number given to the next pushed video packet.
    next_seq: u64,
    bytes: usize,
    /// Largest video pts in the buffer.
    newest_video_pts: i64,
    /// Largest audio pts in the buffer.
    newest_audio_pts: i64,
}

impl ReplayBuffer {
    pub fn new(max_duration_us: i64) -> Self {
        Self {
            max_duration_us,
            video: VecDeque::new(),
            audio: VecDeque::new(),
            keyframes: VecDeque::new(),
            head_seq: 0,
            next_seq: 0,
            bytes: 0,
            newest_video_pts: 0,
            newest_audio_pts: 0,
        }
    }

    /// Empties the buffer; what it held is returned, as a buffer.
    pub fn take(&mut self) -> ReplayBuffer {
        let empty = ReplayBuffer::new(self.max_duration_us);
        std::mem::replace(self, empty)
    }

    /// Appends a packet, then evicts what falls out of the max duration.
    ///
    /// Video packets arriving before the first keyframe are dropped: they
    /// could not be decoded. Audio is always kept until eviction.
    pub fn push(&mut self, p: EncodedPacket) {
        match p.stream {
            StreamKind::Video => self.push_video(p),
            StreamKind::Audio(_) => {
                self.newest_audio_pts = if self.audio.is_empty() {
                    p.pts
                } else {
                    self.newest_audio_pts.max(p.pts)
                };
                self.bytes += p.data.len();
                self.audio.push_back(p);
                if self.keyframes.is_empty() {
                    // No video yet: bound the audio to the max duration.
                    self.trim_audio(self.newest_audio_pts - self.max_duration_us);
                }
            }
        }
    }

    fn push_video(&mut self, p: EncodedPacket) {
        if self.keyframes.is_empty() {
            if !p.keyframe {
                return;
            }
            self.head_seq = self.next_seq;
            self.newest_video_pts = p.pts;
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.newest_video_pts = self.newest_video_pts.max(p.pts);
        if p.keyframe {
            self.keyframes.push_back(Keyframe { seq, pts: p.pts });
        }
        self.bytes += p.data.len();
        self.video.push_back(p);
        self.evict();
    }

    /// Drops the oldest GOP while the video from the next keyframe onwards
    /// still covers `max_duration_us`, then the audio before the head keyframe.
    fn evict(&mut self) {
        while let Some(&next) = self.keyframes.get(1) {
            if self.newest_video_pts - next.pts < self.max_duration_us {
                break;
            }
            while self.head_seq < next.seq {
                let p = self
                    .video
                    .pop_front()
                    .expect("keyframe seq is inside the buffer");
                self.bytes -= p.data.len();
                self.head_seq += 1;
            }
            self.keyframes.pop_front();
        }
        if let Some(head) = self.keyframes.front() {
            self.trim_audio(head.pts);
        }
    }

    /// Drops audio from the front while its pts is before `cutoff_pts`.
    fn trim_audio(&mut self, cutoff_pts: i64) {
        while self.audio.front().is_some_and(|p| p.pts < cutoff_pts) {
            let p = self.audio.pop_front().expect("front exists");
            self.bytes -= p.data.len();
        }
    }

    /// Copies the packets of the last `last_us` microseconds (cheap: payloads
    /// are reference counted), merged in dts order (video first on ties).
    ///
    /// Starts at the latest video keyframe with `pts <= newest_video_pts - last_us`,
    /// or at the first keyframe if the buffer is shorter. Audio packets are kept
    /// if their pts is at or after that keyframe, whatever their arrival order,
    /// and no more than [`MAX_AUDIO_LEAD_US`] after the newest picture.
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

        let from = usize::try_from(start.seq - self.head_seq).expect("buffer index fits usize");
        let mut video = self.video.range(from..).peekable();
        // Tracks are pushed independently (each in dts order), so the audio
        // queue is only sorted per track: sort it by dts first. The sort is
        // stable, which keeps each track's own order.
        let end = self.newest_video_pts.saturating_add(MAX_AUDIO_LEAD_US);
        let mut audio: Vec<&EncodedPacket> = self
            .audio
            .iter()
            .filter(|p| p.pts >= start.pts && p.pts <= end)
            .collect();
        audio.sort_by_key(|p| p.dts);
        let mut audio = audio.into_iter().peekable();
        let mut out = Vec::with_capacity(self.video.len() - from + audio.len());
        loop {
            let take_video = match (video.peek(), audio.peek()) {
                (Some(v), Some(a)) => v.dts <= a.dts,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };
            let next = if take_video {
                video.next()
            } else {
                audio.next()
            };
            out.push(next.expect("peeked").clone());
        }
        out
    }

    /// Empties the buffer (e.g. after an encoder reset).
    pub fn clear(&mut self) {
        self.video.clear();
        self.audio.clear();
        self.keyframes.clear();
        self.head_seq = self.next_seq;
        self.bytes = 0;
        self.newest_video_pts = 0;
        self.newest_audio_pts = 0;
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
    /// Audio reaches the buffer 50 ms behind video.
    const AUDIO_LAGS: i64 = -50_000;
    /// Audio reaches the buffer 100 ms ahead of video (real case: AMF latency).
    const AUDIO_LEADS: i64 = 100_000;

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

    /// Same video with Audio(0) packets interleaved. Before each video frame,
    /// every audio packet with `pts <= video pts + audio_lead_us` is pushed
    /// (negative lead = audio arrives late). Returns the pts of every audio packet pushed.
    fn feed_video_and_audio(rb: &mut ReplayBuffer, frames: i64, audio_lead_us: i64) -> Vec<i64> {
        let mut audio_pts = Vec::new();
        let mut next_audio = 0;
        for i in 0..frames {
            let v = video(i);
            while next_audio <= v.pts + audio_lead_us {
                rb.push(audio(next_audio));
                audio_pts.push(next_audio);
                next_audio += AUDIO_FRAME_US;
            }
            rb.push(v);
        }
        audio_pts
    }

    /// Checks a snapshot: starts on a video keyframe, contains exactly the
    /// pushed audio with `pts >= start`, and is ordered by dts (muxable).
    fn assert_audio_window(s: &[EncodedPacket], pushed_audio: Vec<i64>) {
        assert_eq!(s[0].stream, StreamKind::Video);
        assert!(s[0].keyframe);
        let start = s[0].pts;
        let snap_audio: Vec<i64> = s
            .iter()
            .filter(|p| p.stream == StreamKind::Audio(0))
            .map(|p| p.pts)
            .collect();
        let expected: Vec<i64> = pushed_audio
            .into_iter()
            .filter(|&pts| pts >= start)
            .collect();
        assert!(!expected.is_empty());
        assert_eq!(snap_audio, expected);
        assert!(s.windows(2).all(|w| w[0].dts <= w[1].dts));
    }

    #[test]
    fn the_sound_of_after_a_sleep_is_not_in_the_clip() {
        let mut rb = ReplayBuffer::new(120_000_000);
        let pushed = feed_video_and_audio(&mut rb, 60 * 5, AUDIO_LEADS);
        // The sound wakes up first, three hours later.
        for i in 0..10 {
            rb.push(audio(3 * 3_600_000_000 + i * AUDIO_FRAME_US));
        }
        assert_audio_window(&rb.snapshot(120_000_000), pushed);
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
        let audio_pts = feed_video_and_audio(&mut rb, 60 * 20, AUDIO_LAGS);
        let s = rb.snapshot(5_000_000);
        let start = s[0].pts;
        assert_audio_window(&s, audio_pts);
        // Video is complete from the keyframe to the newest frame.
        let video_count = s.iter().filter(|p| p.stream == StreamKind::Video).count() as i64;
        assert_eq!(video_count, 60 * 20 - start / FRAME_US);
    }

    #[test]
    fn snapshot_includes_audio_pushed_ahead_of_video() {
        let mut rb = ReplayBuffer::new(120_000_000);
        let audio_pts = feed_video_and_audio(&mut rb, 60 * 20, AUDIO_LEADS);
        let s = rb.snapshot(5_000_000);
        assert!(s[0].pts > 0);
        assert_audio_window(&s, audio_pts);
    }

    #[test]
    fn audio_pushed_before_first_keyframe_is_kept() {
        let mut rb = ReplayBuffer::new(120_000_000);
        let audio_pts = feed_video_and_audio(&mut rb, 60 * 3, AUDIO_LEADS);
        let s = rb.snapshot(i64::MAX);
        assert_eq!(s[0].pts, 0);
        assert_audio_window(&s, audio_pts);
    }

    #[test]
    fn eviction_keeps_audio_after_cut_point() {
        for lead in [AUDIO_LAGS, AUDIO_LEADS] {
            let mut rb = ReplayBuffer::new(10_000_000);
            let audio_pts = feed_video_and_audio(&mut rb, 60 * 30, lead);
            let s = rb.snapshot(i64::MAX);
            assert!(s[0].pts > 0, "eviction happened");
            assert_audio_window(&s, audio_pts);
        }
    }

    #[test]
    fn snapshot_keeps_every_audio_track() {
        // Three tracks with distinct offsets: one arriving ahead of the
        // video, one behind, one in step (pts shifted so packets of
        // different tracks interleave rather than tie).
        const TRACKS: [(u8, i64, i64); 3] =
            [(0, AUDIO_LEADS, 0), (1, AUDIO_LAGS, 7_000), (2, 0, 13_000)];
        let mut rb = ReplayBuffer::new(10_000_000);
        let mut pushed: [Vec<i64>; 3] = Default::default();
        let mut next = [0i64; 3];
        for i in 0..60 * 30 {
            let v = video(i);
            for (track, lead, offset) in TRACKS {
                let t = usize::from(track);
                while next[t] + offset <= v.pts + lead {
                    let pts = next[t] + offset;
                    let mut a = audio(pts);
                    a.stream = StreamKind::Audio(track);
                    rb.push(a);
                    pushed[t].push(pts);
                    next[t] += AUDIO_FRAME_US;
                }
            }
            rb.push(v);
        }
        for last_us in [5_000_000, i64::MAX] {
            let s = rb.snapshot(last_us);
            assert_eq!(s[0].stream, StreamKind::Video);
            assert!(s[0].keyframe);
            let start = s[0].pts;
            assert!(start > 0, "eviction happened");
            assert!(s.windows(2).all(|w| w[0].dts <= w[1].dts));
            for (track, _, _) in TRACKS {
                let got: Vec<i64> = s
                    .iter()
                    .filter(|p| p.stream == StreamKind::Audio(track))
                    .map(|p| p.pts)
                    .collect();
                let expected: Vec<i64> = pushed[usize::from(track)]
                    .iter()
                    .copied()
                    .filter(|&pts| pts >= start)
                    .collect();
                assert!(!expected.is_empty(), "track {track}");
                assert_eq!(got, expected, "track {track}, last_us {last_us}");
                // No audio before the starting keyframe (Review Focus 5).
                assert!(got[0] >= start);
            }
        }
    }

    #[test]
    fn clear_empties() {
        let mut rb = ReplayBuffer::new(120_000_000);
        feed_video_and_audio(&mut rb, 60 * 3, AUDIO_LAGS);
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
