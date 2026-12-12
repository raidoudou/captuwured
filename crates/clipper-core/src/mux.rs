//! Clip writing: muxes encoded packets into an MP4 file, atomically.
//!
//! The clip is written to `<final>.part` and renamed once complete. The
//! `.part` file is created exclusively before muxing, which reserves the
//! final name: concurrent saves to the same path pick distinct names and
//! never overwrite an existing clip.

use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ffmpeg_next::{Packet, Rational, codec, format};

use crate::CoreError;
use crate::replay::{EncodedPacket, StreamKind};

/// Time base of [`EncodedPacket`] timestamps.
const MICROS: Rational = Rational(1, 1_000_000);
/// MP4 track time base for video (the usual 90 kHz clock).
const VIDEO_TIME_BASE: Rational = Rational(1, 90_000);
/// MP4 sample entry FourCC for HEVC with out-of-band parameter sets.
const HVC1_TAG: u32 = u32::from_le_bytes(*b"hvc1");

/// Codec parameters of one stream, copied from the opened encoder (extradata included).
#[derive(Clone)]
pub struct StreamParams {
    pub kind: StreamKind,
    pub parameters: codec::Parameters,
    /// Track title (MP4 `title` metadata), e.g. `Mix`. `None`: no title.
    pub title: Option<String>,
    /// Whether the track carries the "default" disposition.
    pub default: bool,
}

/// A clip written to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipInfo {
    /// Actual path of the clip (may carry a ` (n)` suffix, see [`write_clip`]).
    pub path: PathBuf,
    pub duration_us: i64,
    pub bytes: u64,
    /// Smallest dts of the packets written, on the recorder clock (µs),
    /// before rebasing: time 0 of the clip.
    pub start_us: i64,
}

/// Writes `packets` (µs timestamps, non-decreasing dts) as an MP4 clip at `path`.
///
/// Timestamps are rebased so the clip starts at 0. If `path` already exists,
/// ` (2)`, ` (3)`… is appended to the file stem; the returned [`ClipInfo`]
/// holds the path actually written. On error no `.part` file is left behind.
/// An empty `packets` slice is rejected with [`CoreError::NothingToSave`].
///
/// The `moov` atom is written at the end of the file (no faststart): moving
/// it to the front would rewrite the whole `mdat` and break the < 1 s save
/// target. Local clips are read with random access; the share copy is
/// faststart.
pub fn write_clip(
    path: &Path,
    streams: &[StreamParams],
    packets: &[EncodedPacket],
) -> Result<ClipInfo, CoreError> {
    if packets.is_empty() {
        return Err(CoreError::NothingToSave);
    }
    crate::init()?;
    let (final_path, part_path) = reserve_path(path)?;
    let start_us = packets.iter().map(|p| p.dts).min().unwrap_or(0);
    let result = mux(&part_path, streams, packets, start_us).and_then(|duration_us| {
        std::fs::rename(&part_path, &final_path)?;
        let bytes = std::fs::metadata(&final_path)?.len();
        Ok(ClipInfo {
            path: final_path,
            duration_us,
            bytes,
            start_us,
        })
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    result
}

/// Picks the first free name among `path`, `stem (2).ext`, `stem (3).ext`…
/// and reserves it by exclusively creating its `.part` file.
fn reserve_path(path: &Path) -> Result<(PathBuf, PathBuf), CoreError> {
    for n in 1u32.. {
        let candidate = numbered(path, n);
        if candidate.exists() {
            continue;
        }
        let part = part_path(&candidate);
        match OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(_) => {
                // Another writer may have renamed its `.part` onto `candidate`
                // between our existence check and the reservation.
                if candidate.exists() {
                    let _ = std::fs::remove_file(&part);
                    continue;
                }
                return Ok((candidate, part));
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    unreachable!("ran out of clip names")
}

/// `dir/stem.ext` for `n == 1`, `dir/stem (n).ext` otherwise.
fn numbered(path: &Path, n: u32) -> PathBuf {
    if n == 1 {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = match path.extension() {
        Some(ext) => format!("{stem} ({n}).{}", ext.to_string_lossy()),
        None => format!("{stem} ({n})"),
    };
    path.with_file_name(name)
}

fn part_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// Muxes the packets into an MP4 at `part`, timestamps rebased so `origin`
/// (the smallest dts) is 0. Returns the clip duration in µs.
fn mux(
    part: &Path,
    streams: &[StreamParams],
    packets: &[EncodedPacket],
    origin: i64,
) -> Result<i64, CoreError> {
    let mut octx = format::output_as(part, "mp4")?;

    for params in streams {
        let mut stream = octx.add_stream(codec::Id::None)?;
        stream.set_parameters(params.parameters.clone());
        if let Some(title) = &params.title {
            // `title` is what players list; the MP4 muxer writes
            // `handler_name` as the track's `hdlr` name, shown by the rest.
            let mut metadata = ffmpeg_next::Dictionary::new();
            metadata.set("title", title);
            metadata.set("handler_name", title);
            stream.set_metadata(metadata);
        }
        // SAFETY: the stream is valid while `octx` lives. Only the flagged
        // tracks are "default", so players start with the Mix track alone.
        unsafe {
            let st = stream.as_mut_ptr();
            let default = ffmpeg_next::ffi::AV_DISPOSITION_DEFAULT;
            if params.default {
                (*st).disposition |= default;
            } else {
                (*st).disposition &= !default;
            }
        }
        let time_base = match params.kind {
            StreamKind::Video => VIDEO_TIME_BASE,
            StreamKind::Audio(_) => {
                // SAFETY: the stream's codecpar is valid while `octx` lives.
                let rate = unsafe { (*stream.parameters().as_ptr()).sample_rate };
                if rate > 0 {
                    Rational(1, rate)
                } else {
                    VIDEO_TIME_BASE
                }
            }
        };
        stream.set_time_base(time_base);
        // SAFETY: as above. The encoder's codec tag may not suit MP4; let
        // the muxer choose it, except for HEVC where it would pick `hev1`:
        // `hvc1` is the tag Apple players and most browsers require.
        unsafe {
            let par = (*stream.as_mut_ptr()).codecpar;
            (*par).codec_tag = if (*par).codec_id == ffmpeg_next::ffi::AVCodecID::AV_CODEC_ID_HEVC {
                HVC1_TAG
            } else {
                0
            };
        }
    }

    // Deliberately no `movflags=+faststart`: it would re-copy the whole file
    // in `write_trailer` (~750 MB for a 2 min clip), breaking the < 1 s save.
    octx.write_header()?;

    let time_bases: Vec<Rational> = octx.streams().map(|s| s.time_base()).collect();
    let mut end = 0;
    for p in packets {
        let index = streams
            .iter()
            .position(|s| s.kind == p.stream)
            .ok_or(ffmpeg_next::Error::StreamNotFound)?;
        let (pts, dts) = (p.pts - origin, p.dts - origin);
        end = end.max(pts + p.duration);

        let mut pkt = Packet::copy(&p.data);
        pkt.set_stream(index);
        pkt.set_pts(Some(pts));
        pkt.set_dts(Some(dts));
        pkt.set_duration(p.duration);
        if p.keyframe {
            pkt.set_flags(codec::packet::Flags::KEY);
        }
        pkt.rescale_ts(MICROS, time_bases[index]);
        pkt.write_interleaved(&mut octx)?;
    }
    octx.write_trailer()?;
    Ok(end)
}
