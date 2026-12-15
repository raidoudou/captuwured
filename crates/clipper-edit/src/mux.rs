//! Writing of a copy: a file of the container asked for, written as
//! `<name>.<extension>.part`, renamed once complete. The name is reserved at creation (` (2)`, ` (3)`… when taken);
//! a copy that is not finished leaves no file, and a finished one never
//! replaces a file.

use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use clipper_core::library::reserve_path;
use clipper_core::mux::{StreamParams, add_stream};
use clipper_library::rename_no_replace;
use ffmpeg_next::format::context::Output;
use ffmpeg_next::{Dictionary, Packet, Rational, format};

use crate::EditError;
use crate::model::Container;
use crate::source::{failed, invalid};

/// `FILE_SHARE_READ | FILE_SHARE_WRITE`, without `FILE_SHARE_DELETE`.
const SHARE_READ_WRITE: u32 = 0x1 | 0x2;

/// How many other names [`Writer::finish`] tries when the name of the copy
/// is taken while it is written, before it gives up.
const RENAME_TRIES: u32 = 100;

/// The file of a copy being written.
///
/// Dropped without [`Writer::finish`] (error, cancellation), it deletes its
/// `.part` file.
pub struct Writer {
    /// `None` once closed.
    output: Option<Output>,
    /// A handle on the `.part` file that does not share the right to delete
    /// it, held from the reservation of the name to the rename: nobody (the
    /// library rescan, which deletes the old `.part` files of the app) can
    /// delete or rename the file of a copy that is still being written,
    /// whatever FFmpeg does with its own handles (the faststart pass reopens
    /// the file).
    guard: Option<File>,
    /// The name asked for, without number.
    asked_path: PathBuf,
    final_path: PathBuf,
    part_path: PathBuf,
    /// Time base of each stream, as the muxer set it.
    time_bases: Vec<Rational>,
    finished: bool,
}

impl Writer {
    /// Starts the file at `path` (or ` (2)`, ` (3)`… when the name is taken)
    /// in `container`, whatever the extension of `path`, with `streams`, in
    /// this order. `faststart`: the `moov` box is moved to the start of the
    /// file by [`Writer::finish`] (the file is written twice); only an MP4
    /// or an M4A has one.
    pub fn create(
        path: &Path,
        streams: &[StreamParams],
        container: Container,
        faststart: bool,
    ) -> Result<Writer, EditError> {
        clipper_core::init()?;
        let (final_path, part_path) = reserve_path(path)?;
        // From here on, dropping the writer deletes the `.part`.
        let mut writer = Writer {
            output: None,
            guard: None,
            asked_path: path.to_path_buf(),
            final_path,
            part_path,
            time_bases: Vec::new(),
            finished: false,
        };
        writer.guard = Some(
            OpenOptions::new()
                .read(true)
                .share_mode(SHARE_READ_WRITE)
                .open(&writer.part_path)?,
        );
        // The muxer by its name: the `.part` extension says nothing, and an
        // M4A is written by the MP4 muxer.
        let output = format::output_as(&writer.part_path, container.muxer()).map_err(|e| {
            EditError::Ffmpeg(format!("cannot create {}: {e}", writer.part_path.display()))
        })?;
        let output = writer.output.insert(output);
        let mp4 = matches!(container, Container::Mp4 | Container::M4a);
        for params in streams {
            add_stream(output, params)?;
        }
        if !mp4 {
            // For every container that is not an MP4 (Matroska, WebM, GIF).
            // `add_stream` gives HEVC the `hvc1` tag an MP4 needs: an MP4 tag
            // means nothing in the other containers, whose muxer chooses
            // (Matroska takes the tag as it is, but nothing says the others
            // do).
            // And Matroska and WebM count in ms: without the frame rate of
            // the stream, written apart, players would guess it from rounded
            // timestamps (30.3 i/s for 30, 62.5 for 60).
            // SAFETY: `streams` holds `nb_streams` valid streams, each with
            // its parameters, while `output` lives; these fields are the
            // caller's to set until the header is written.
            unsafe {
                let context = output.as_mut_ptr();
                for index in 0..(*context).nb_streams as usize {
                    let stream = *(*context).streams.add(index);
                    let parameters = (*stream).codecpar;
                    (*parameters).codec_tag = 0;
                    let rate = (*parameters).framerate;
                    if rate.num > 0 && rate.den > 0 {
                        (*stream).avg_frame_rate = rate;
                    }
                }
            }
        }
        let mut options = Dictionary::new();
        if faststart && mp4 {
            options.set("movflags", "+faststart");
        }
        if container == Container::Gif {
            // Played again and again, for ever.
            options.set("loop", "0");
        }
        output
            .write_header_with(options)
            .map_err(failed("cannot start the copy"))?;
        writer.time_bases = output.streams().map(|stream| stream.time_base()).collect();
        Ok(writer)
    }

    /// Writes `packet`, whose timestamps are in `time_base`, to the stream
    /// `stream` (index in the `streams` of [`Writer::create`]). The packets
    /// of all the streams must come in dts order, more or less: the muxer
    /// holds them back until it can interleave them.
    pub fn write(
        &mut self,
        stream: usize,
        mut packet: Packet,
        time_base: Rational,
    ) -> Result<(), EditError> {
        let out_time_base = *self
            .time_bases
            .get(stream)
            .ok_or_else(|| invalid(format!("the copy has no stream {stream}")))?;
        let output = self
            .output
            .as_mut()
            .ok_or_else(|| invalid("the copy is closed"))?;
        packet.set_stream(stream);
        packet.rescale_ts(time_base, out_time_base);
        packet.set_position(-1);
        packet
            .write_interleaved(output)
            .map_err(failed("cannot write the copy"))
    }

    /// Ends the file and gives it its name. Returns the path of the copy:
    /// the one reserved at creation, or, when a file took that name while
    /// the copy was written, the next free one (` (2)`, ` (3)`…). No file is
    /// ever replaced.
    pub fn finish(mut self) -> Result<PathBuf, EditError> {
        let mut output = self
            .output
            .take()
            .ok_or_else(|| invalid("the copy is closed"))?;
        // With faststart, the whole file is rewritten here.
        output
            .write_trailer()
            .map_err(failed("cannot finish the copy"))?;
        // A file must be closed to be renamed.
        drop(output);
        self.guard = None;
        let final_path = std::mem::take(&mut self.final_path);
        let final_path = rename_to_free_name(&self.part_path, &self.asked_path, final_path)?;
        self.finished = true;
        Ok(final_path)
    }
}

/// Renames the `.part` file `part_path` to `final_path`, or, as long as a
/// file has that name (`std::fs::rename` would replace it), to the next free
/// name after `asked_path` (` (2)`, ` (3)`…). Returns the name given. On
/// error the `.part` file is still there.
pub(crate) fn rename_to_free_name(
    part_path: &Path,
    asked_path: &Path,
    mut final_path: PathBuf,
) -> Result<PathBuf, EditError> {
    // The empty `.part` that reserves the new name while it is taken.
    let mut reserved: Option<PathBuf> = None;
    let mut tries = 0;
    let renamed = loop {
        match rename_no_replace(part_path, &final_path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists && tries < RENAME_TRIES => {
                tries += 1;
                if let Some(old) = reserved.take() {
                    let _ = std::fs::remove_file(old);
                }
                match reserve_path(asked_path) {
                    Ok((free_path, free_part)) => {
                        final_path = free_path;
                        reserved = Some(free_part);
                    }
                    Err(e) => break Err(e.into()),
                }
            }
            Ok(()) => break Ok(()),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                break Err(EditError::Io(std::io::Error::new(
                    ErrorKind::AlreadyExists,
                    format!(
                        "no free name for {}: every name tried was taken meanwhile",
                        asked_path.display()
                    ),
                )));
            }
            Err(e) => break Err(e.into()),
        }
    };
    if let Some(reserved) = reserved {
        let _ = std::fs::remove_file(reserved);
    }
    renamed.map(|()| final_path)
}

impl Drop for Writer {
    fn drop(&mut self) {
        // Closed first: an open file cannot be deleted.
        self.output = None;
        self.guard = None;
        if !self.finished {
            let _ = std::fs::remove_file(&self.part_path);
        }
    }
}
