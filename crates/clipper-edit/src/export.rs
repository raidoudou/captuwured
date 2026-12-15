//! Export of a copy: the one entry point of the exports.
//!
//! Fast: the video packets of the kept parts are copied as they are, each
//! part from its keyframe, their timestamps shifted so that the parts follow
//! each other; the sound is rendered apart ([`crate::render_audio`]) and
//! written between them, in dts order.
//!
//! Precise: the pictures of the kept parts are decoded, filtered and encoded
//! again (`video.rs`); the sound is the same.

use std::ffi::c_int;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use clipper_core::mux::StreamParams;
use clipper_core::replay::{EncodedPacket, StreamKind};
use ffmpeg_next::format::context::Input;
use ffmpeg_next::{self as ff, Packet, Rescale, codec, ffi};

use crate::audio::{audio_streams, render_audio_with};
use crate::mux::Writer;
use crate::source::{MICROS, VideoStream, failed, invalid, open, video_stream};
use crate::video::export_precise;
use crate::{EditError, ExportPlan, Quality, SourceInfo};

/// Share of the progress of a fast export that is the rendering of the
/// sound, when there is some: copying the video is only reading and writing.
const FAST_AUDIO_SHARE: f32 = 0.8;

/// Exports the copy `plan` describes of the clip at `source` (analysed as
/// `info`) into `out_dir`, as `<plan.file_stem>.<extension of
/// plan.container>` (` (2)`, ` (3)`… when the name is taken). Returns the
/// path of the copy.
///
/// The source is only read. The copy is written as `.part` and renamed at
/// the end: an export that fails or is cancelled leaves no file.
/// `progress` is told how far the export is, from 0 to 1, never going back;
/// `cancel` is checked at every packet, and ends the export with
/// [`EditError::Cancelled`].
pub fn export(
    source: &Path,
    info: &SourceInfo,
    plan: &ExportPlan,
    out_dir: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<PathBuf, EditError> {
    match plan.quality {
        Quality::Fast => export_fast(source, info, plan, out_dir, cancel, progress),
        Quality::Precise => export_precise(source, info, plan, out_dir, cancel, progress),
    }
}

pub(crate) fn cancelled(cancel: &AtomicBool) -> Result<(), EditError> {
    if cancel.load(Ordering::Relaxed) {
        Err(EditError::Cancelled)
    } else {
        Ok(())
    }
}

/// The path asked for the copy `plan` describes, in `out_dir`: its name
/// with the extension of its container.
pub(crate) fn out_path(out_dir: &Path, plan: &ExportPlan) -> PathBuf {
    out_dir.join(format!("{}.{}", plan.file_stem, plan.container.extension()))
}

fn export_fast(
    source: &Path,
    info: &SourceInfo,
    plan: &ExportPlan,
    out_dir: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<PathBuf, EditError> {
    if info.has_b_frames {
        return Err(invalid("a clip with B-frames has no fast export"));
    }
    if !plan.has_video {
        return Err(invalid("a copy without video has no fast export"));
    }
    cancelled(cancel)?;
    let mut input = open(source)?;
    let video = video_stream(&input)?;
    progress(0.0);
    cancelled(cancel)?;

    // The sound first: it is what takes time, and nothing is written yet.
    let audio_share = if plan.audio.is_empty() {
        0.0
    } else {
        FAST_AUDIO_SHARE
    };
    let audio = render_audio_with(source, plan, cancel, &mut |done| {
        progress(done * audio_share)
    })?;

    let mut streams = vec![StreamParams {
        kind: StreamKind::Video,
        parameters: video.parameters.clone(),
        title: None,
        default: true,
    }];
    streams.extend(audio_streams(plan)?);
    let path = out_path(out_dir, plan);
    let mut writer = Writer::create(&path, &streams, plan.container, plan.faststart)?;
    let mut sound = Sound::new(&audio, 1);

    keep_only(&mut input, video.index);
    let total_us: i64 = plan.segments_us.iter().map(|(from, to)| to - from).sum();
    let first_keyframe_us = info.keyframes_us.first().copied().unwrap_or(0);
    // Where the part being copied starts in the copy.
    let mut offset_us = 0i64;
    for &(from_us, to_us) in &plan.segments_us {
        seek(&mut input, &video, from_us.rescale(MICROS, video.time_base))?;
        // What is added to the timestamps of the part, known at its first
        // packet: that packet is shown where the part starts in the copy
        // (later by as much as it is after the start of the part). Not
        // computed from `from_us` in the time base of the stream: in a time
        // base finer than the µs that is not the timestamp of the packet,
        // and the copy would start a few ticks before 0.
        let mut shift: Option<i64> = None;
        loop {
            cancelled(cancel)?;
            // A new packet each time: the writer takes it.
            let mut packet = Packet::empty();
            match packet.read(&mut input) {
                Ok(()) => {}
                Err(ff::Error::Eof) => break,
                Err(e) => return Err(failed("cannot read the clip")(e)),
            }
            if packet.stream() != video.index {
                continue;
            }
            let Some(pts) = packet.pts().or(packet.dts()) else {
                continue;
            };
            // The time the analysis gives this picture.
            let pts_us = pts.rescale(video.time_base, MICROS).max(0);
            if pts_us >= to_us {
                break;
            }
            if pts_us < from_us {
                continue;
            }
            let shift = if let Some(shift) = shift {
                shift
            } else {
                if !packet.is_key() {
                    // Pictures before the first keyframe of the clip cannot
                    // be decoded: not copied. Anywhere else, the plan is not
                    // one of this file.
                    if pts_us < first_keyframe_us {
                        continue;
                    }
                    return Err(invalid(format!(
                        "the part at {from_us} µs does not start on a keyframe"
                    )));
                }
                let at_us = offset_us + (pts_us - from_us);
                *shift.insert(at_us.rescale(MICROS, video.time_base) - pts)
            };
            let dts = packet.dts().unwrap_or(pts);
            packet.set_pts(Some(pts + shift));
            packet.set_dts(Some(dts + shift));
            let at_us = offset_us + (pts_us - from_us);
            sound.write_until(&mut writer, (dts + shift).rescale(video.time_base, MICROS))?;
            writer.write(0, packet, video.time_base)?;
            if total_us > 0 {
                let copied = (at_us as f64 / total_us as f64).clamp(0.0, 1.0) as f32;
                progress(audio_share + (1.0 - audio_share) * copied);
            }
        }
        offset_us += to_us - from_us;
    }
    sound.write_until(&mut writer, i64::MAX)?;
    cancelled(cancel)?;
    let path = writer.finish()?;
    progress(1.0);
    Ok(path)
}

/// Makes the demuxer skip every stream but `keep`.
fn keep_only(input: &mut Input, keep: usize) {
    // SAFETY: `streams` holds `nb_streams` valid streams while `input` lives,
    // and `discard` is a field the caller of libavformat may set at any time.
    unsafe {
        let context = input.as_mut_ptr();
        for index in 0..(*context).nb_streams as usize {
            let stream = *(*context).streams.add(index);
            (*stream).discard = if index == keep {
                ffi::AVDiscard::AVDISCARD_DEFAULT
            } else {
                ffi::AVDiscard::AVDISCARD_ALL
            };
        }
    }
}

/// Moves the reading to the keyframe at `timestamp` (time base of the video
/// stream), or the one before.
fn seek(input: &mut Input, video: &VideoStream, timestamp: i64) -> Result<(), EditError> {
    let stream = c_int::try_from(video.index).map_err(|_| invalid("stream index out of range"))?;
    // SAFETY: the context is valid while `input` lives.
    let sought = unsafe {
        ffi::av_seek_frame(
            input.as_mut_ptr(),
            stream,
            timestamp,
            ffi::AVSEEK_FLAG_BACKWARD,
        )
    };
    if sought < 0 {
        return Err(failed("cannot seek in the clip")(ff::Error::from(sought)));
    }
    Ok(())
}

/// The rendered sound of a copy, written between its pictures.
pub(crate) struct Sound<'a> {
    /// `(stream of the copy, packet)`, in dts order.
    packets: Vec<(usize, &'a EncodedPacket)>,
    next: usize,
}

impl<'a> Sound<'a> {
    /// `tracks`: the packets of each audio track of the copy, whose streams
    /// follow each other from `first_stream` (1 after a video, 0 without).
    pub(crate) fn new(tracks: &'a [Vec<EncodedPacket>], first_stream: usize) -> Sound<'a> {
        let mut packets: Vec<(usize, &EncodedPacket)> = tracks
            .iter()
            .enumerate()
            .flat_map(|(track, packets)| {
                packets
                    .iter()
                    .map(move |packet| (first_stream + track, packet))
            })
            .collect();
        // Stable: each track keeps its order.
        packets.sort_by_key(|(_, packet)| packet.dts);
        Sound { packets, next: 0 }
    }

    /// Writes the packets up to `dts_us` (included).
    pub(crate) fn write_until(
        &mut self,
        writer: &mut Writer,
        dts_us: i64,
    ) -> Result<(), EditError> {
        while let Some(&(_, encoded)) = self.packets.get(self.next) {
            if encoded.dts > dts_us {
                break;
            }
            self.write_next(writer)?;
        }
        Ok(())
    }

    /// Writes all the packets left, `cancel` checked at each of them;
    /// `progress` is told how much of the sound is written, from 0 to 1.
    pub(crate) fn write_all(
        &mut self,
        writer: &mut Writer,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<(), EditError> {
        while self.next < self.packets.len() {
            cancelled(cancel)?;
            self.write_next(writer)?;
            progress(self.next as f32 / self.packets.len() as f32);
        }
        Ok(())
    }

    /// Writes the next packet, if one is left.
    fn write_next(&mut self, writer: &mut Writer) -> Result<(), EditError> {
        let Some(&(stream, encoded)) = self.packets.get(self.next) else {
            return Ok(());
        };
        let mut packet = Packet::copy(&encoded.data);
        packet.set_pts(Some(encoded.pts));
        packet.set_dts(Some(encoded.dts));
        packet.set_duration(encoded.duration);
        if encoded.keyframe {
            packet.set_flags(codec::packet::Flags::KEY);
        }
        writer.write(stream, packet, MICROS)?;
        self.next += 1;
        Ok(())
    }
}
