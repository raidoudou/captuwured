//! Export of a screenshot in another picture format: the PNG stays the
//! original, a JPEG or WebP copy is written beside it.

use std::path::{Path, PathBuf};

use clipper_core::library::reserve_path;
use clipper_core::screenshot::{BgraImage, bgra_len, decode_png, png_size};
use ffmpeg_next::format::Pixel;
use ffmpeg_next::software::scaling;
use ffmpeg_next::{self as ff, Dictionary, Packet, Rational, codec, color, ffi, format, frame};
use serde::{Deserialize, Serialize};

use crate::EditError;
use crate::mux::rename_to_free_name;
use crate::source::{failed, invalid};

/// `qscale` of the JPEG copy: about 95 %.
const JPEG_QSCALE: i32 = 2;

/// `quality` of the WebP copy (lossy), out of 100.
const WEBP_QUALITY: &str = "90";

/// The picture formats a screenshot can be exported to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    Jpeg,
    Webp,
}

impl ImageFormat {
    /// Extension of the files of this format, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
        }
    }

    /// Largest width or height of a picture of this format.
    pub(crate) fn max_side(self) -> u32 {
        match self {
            ImageFormat::Jpeg => 65_500,
            ImageFormat::Webp => 16_383,
        }
    }
}

/// Writes the picture of the PNG file `source` in `format`, beside it:
/// `<stem of the source>.<extension>`, or ` (2)`, ` (3)`… when the name is
/// taken. Returns the path written. The file is written as `.part` and
/// renamed once complete; no file is ever replaced, and an export that fails
/// leaves no file. `source` is only read.
pub fn export_image(source: &Path, format: ImageFormat) -> Result<PathBuf, EditError> {
    clipper_core::init()?;
    let png = std::fs::read(source)?;
    // Told by the header, before anything is decoded or any room made for
    // it: a picture too large for the format, or too large to decode.
    let max = format.max_side();
    if let Some((width, height)) = png_size(&png)
        && (width > max || height > max || bgra_len(width, height).is_none())
    {
        return Err(EditError::TooLarge { width, height, max });
    }
    let image = decode_png(&png)?;
    drop(png);
    let encoded = encode(&image, format)?;
    drop(image);

    let asked = source.with_extension(format.extension());
    write_free(&asked, |part| encoded.write(part))
}

/// Writes a file as `asked`, or ` (2)`, ` (3)`… when the name is taken:
/// `write` writes it at the `.part` path it is given, renamed once complete.
/// Returns the path written. No file is ever replaced, and a failure leaves
/// no file.
pub(crate) fn write_free(
    asked: &Path,
    write: impl FnOnce(&Path) -> Result<(), EditError>,
) -> Result<PathBuf, EditError> {
    let (final_path, part_path) = reserve_path(asked)?;
    let written =
        write(&part_path).and_then(|()| rename_to_free_name(&part_path, asked, final_path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    written
}

/// A picture encoded, not yet written.
pub(crate) enum Encoded {
    /// A whole JPEG file.
    Jpeg(Vec<u8>),
    /// A WebP picture and the parameters of its encoder: the `webp` muxer
    /// makes the file of it.
    Webp(Packet, codec::Parameters),
}

impl Encoded {
    /// Writes the file at `path`, replacing it.
    pub(crate) fn write(self, path: &Path) -> Result<(), EditError> {
        match self {
            Encoded::Jpeg(jpeg) => Ok(std::fs::write(path, jpeg)?),
            Encoded::Webp(mut packet, parameters) => {
                let mut output = format::output_as(path, "webp").map_err(|e| {
                    EditError::Ffmpeg(format!("cannot create {}: {e}", path.display()))
                })?;
                output
                    .add_stream(codec::Id::None)
                    .map_err(failed("cannot start the WebP file"))?
                    .set_parameters(parameters);
                output
                    .write_header()
                    .map_err(failed("cannot start the WebP file"))?;
                packet.set_stream(0);
                packet.set_pts(Some(0));
                packet.set_dts(Some(0));
                packet.set_position(-1);
                packet
                    .write(&mut output)
                    .map_err(failed("cannot write the WebP file"))?;
                // The muxer writes the picture and the size of the file here.
                output
                    .write_trailer()
                    .map_err(failed("cannot finish the WebP file"))
            }
        }
    }
}

/// The colour range of the pictures of `format`.
fn range_of(format: ImageFormat) -> color::Range {
    match format {
        ImageFormat::Jpeg => color::Range::JPEG,
        ImageFormat::Webp => color::Range::MPEG,
    }
}

/// Encodes `image` in `format`.
pub(crate) fn encode(image: &BgraImage, format: ImageFormat) -> Result<Encoded, EditError> {
    encode_yuv(yuv420(image, range_of(format))?, format)
}

/// Encodes in `format` the packed RGB or BGRA `picture` (the alpha is
/// dropped), without a copy of it in another layout.
pub(crate) fn encode_picture(
    picture: &frame::Video,
    format: ImageFormat,
) -> Result<Encoded, EditError> {
    encode_yuv(yuv420_of(picture, range_of(format))?, format)
}

/// Encodes in `format` the 4:2:0 `picture` ([`yuv420_of`]) of its range.
pub(crate) fn encode_yuv(mut picture: frame::Video, format: ImageFormat) -> Result<Encoded, EditError> {
    let (name, what) = match format {
        ImageFormat::Jpeg => ("mjpeg", "cannot encode the JPEG"),
        ImageFormat::Webp => ("libwebp", "cannot encode the WebP"),
    };
    let range = range_of(format);
    let codec = ff::encoder::find_by_name(name)
        .ok_or_else(|| EditError::Ffmpeg(format!("no {name} encoder in FFmpeg")))?;
    let mut encoder = codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .map_err(failed(what))?;
    encoder.set_width(picture.width());
    encoder.set_height(picture.height());
    encoder.set_format(picture.format());
    encoder.set_color_range(range);
    encoder.set_time_base(Rational(1, 25));
    let mut options = Dictionary::new();
    match format {
        ImageFormat::Jpeg => {
            let quality = JPEG_QSCALE * ffi::FF_QP2LAMBDA;
            encoder.set_flags(codec::Flags::QSCALE);
            encoder.set_global_quality(quality);
            picture.set_quality(quality as usize);
        }
        ImageFormat::Webp => options.set("quality", WEBP_QUALITY),
    }
    let mut encoder = encoder.open_with(options).map_err(failed(what))?;

    picture.set_pts(Some(0));
    encoder.send_frame(&picture).map_err(failed(what))?;
    encoder.send_eof().map_err(failed(what))?;
    let mut packet = Packet::empty();
    encoder.receive_packet(&mut packet).map_err(failed(what))?;
    if packet.data().is_none_or(<[u8]>::is_empty) {
        return Err(EditError::Ffmpeg(format!(
            "{what}: the encoder gave nothing"
        )));
    }
    Ok(match format {
        ImageFormat::Jpeg => Encoded::Jpeg(packet.data().unwrap_or_default().to_vec()),
        ImageFormat::Webp => Encoded::Webp(packet, codec::Parameters::from(&encoder)),
    })
}

/// `image` as a 4:2:0 picture of the same size, BT.601 (the colours of JPEG
/// and of WebP), full range (`YUVJ420P`) for [`color::Range::JPEG`], limited
/// range (`YUV420P`) otherwise. The alpha is dropped.
fn yuv420(image: &BgraImage, range: color::Range) -> Result<frame::Video, EditError> {
    let (width, height) = (image.width, image.height);
    let row = width as usize * 4;
    if width == 0 || height == 0 || image.data.len() != row * height as usize {
        return Err(invalid("the picture is empty"));
    }
    let mut bgra = frame::Video::new(Pixel::BGRA, width, height);
    let stride = bgra.stride(0);
    let plane = bgra.data_mut(0);
    for (y, line) in image.data.chunks_exact(row).enumerate() {
        plane[y * stride..y * stride + row].copy_from_slice(line);
    }
    yuv420_of(&bgra, range)
}

/// [`yuv420`] of a packed RGB or BGRA `picture`.
fn yuv420_of(source: &frame::Video, range: color::Range) -> Result<frame::Video, EditError> {
    let (width, height) = (source.width(), source.height());
    if width == 0 || height == 0 {
        return Err(invalid("the picture is empty"));
    }
    let what = "cannot convert the colours of the picture";
    let mut scaler = scaling::Context::get(
        source.format(),
        width,
        height,
        // Not YUVJ420P: swscale warns about that deprecated name. The range
        // is asked for below instead.
        Pixel::YUV420P,
        width,
        height,
        scaling::Flags::BICUBIC | scaling::Flags::ACCURATE_RND | scaling::Flags::FULL_CHR_H_INP,
    )
    .map_err(failed(what))?;
    let full = range == color::Range::JPEG;
    // SAFETY: the context is valid, and the table is static data of swscale.
    let set = unsafe {
        let bt601 = ffi::sws_getCoefficients(ffi::SWS_CS_ITU601);
        ffi::sws_setColorspaceDetails(
            scaler.as_mut_ptr(),
            bt601,
            // RGB is full range.
            1,
            bt601,
            i32::from(full),
            0,
            1 << 16,
            1 << 16,
        )
    };
    if set < 0 {
        return Err(EditError::Ffmpeg(what.into()));
    }
    let mut picture = frame::Video::empty();
    scaler.run(source, &mut picture).map_err(failed(what))?;
    if full {
        // Same layout, full range: the name the MJPEG encoder expects.
        picture.set_format(Pixel::YUVJ420P);
    }
    picture.set_color_range(range);
    picture.set_color_space(color::Space::BT470BG);
    Ok(picture)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::process::Command;

    use clipper_core::screenshot::encode_png;

    use super::*;

    /// Writes a `width`×`height` PNG of one colour (B, G, R) at `path`.
    pub(crate) fn write_png(path: &Path, width: u32, height: u32, bgr: [u8; 3]) {
        let image = BgraImage {
            width,
            height,
            data: [bgr[0], bgr[1], bgr[2], 255].repeat((width * height) as usize),
        };
        std::fs::write(path, encode_png(&image).unwrap()).unwrap();
    }

    /// `codec,width,height` of the picture at `path`, as ffprobe reads it.
    pub(crate) fn probe(path: &Path) -> String {
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0"])
            .args(["-show_entries", "stream=codec_name,width,height"])
            .args(["-of", "csv=p=0"])
            .arg(path)
            .output()
            .expect("failed to run ffprobe (is it on PATH?)");
        assert!(
            out.status.success(),
            "ffprobe failed on {}: {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// Mean (R, G, B) of the picture at `path`, as the full ffmpeg decodes it.
    pub(crate) fn mean_rgb(path: &Path) -> [f64; 3] {
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .output()
            .expect("failed to run ffmpeg (is it on PATH?)");
        assert!(
            out.status.success(),
            "ffmpeg failed on {}: {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        let pixels = out.stdout.as_chunks::<3>().0;
        assert!(!pixels.is_empty());
        let mut sum = [0.0; 3];
        for pixel in pixels {
            for (total, &value) in sum.iter_mut().zip(pixel) {
                *total += f64::from(value);
            }
        }
        sum.map(|total| total / pixels.len() as f64)
    }

    pub(crate) fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_png_becomes_a_jpeg_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_png(&png, 64, 48, [128, 128, 128]);
        let original = std::fs::read(&png).unwrap();

        let jpeg = export_image(&png, ImageFormat::Jpeg).unwrap();
        assert_eq!(jpeg, dir.path().join("x.jpg"));
        let written = std::fs::read(&jpeg).unwrap();
        assert_eq!(written[..3], [0xff, 0xd8, 0xff], "a JPEG file");
        assert_eq!(probe(&jpeg), "mjpeg,64,48");
        // The PNG stays, untouched, and no `.part` is left.
        assert_eq!(std::fs::read(&png).unwrap(), original);
        assert_eq!(files_in(dir.path()), ["x.jpg", "x.png"]);
    }

    #[test]
    fn a_png_becomes_a_webp_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_png(&png, 64, 48, [128, 128, 128]);

        let webp = export_image(&png, ImageFormat::Webp).unwrap();
        assert_eq!(webp, dir.path().join("x.webp"));
        let written = std::fs::read(&webp).unwrap();
        assert_eq!(&written[..4], b"RIFF");
        assert_eq!(&written[8..12], b"WEBP");
        // The size the RIFF header gives is the one of the file.
        let riff = u32::from_le_bytes(written[4..8].try_into().unwrap());
        assert_eq!(riff as usize + 8, written.len());
        assert_eq!(probe(&webp), "webp,64,48");
        assert_eq!(files_in(dir.path()), ["x.png", "x.webp"]);
    }

    #[test]
    fn a_taken_name_is_numbered() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_png(&png, 64, 48, [128, 128, 128]);
        std::fs::write(dir.path().join("x.jpg"), b"taken").unwrap();

        let jpeg = export_image(&png, ImageFormat::Jpeg).unwrap();
        assert_eq!(jpeg, dir.path().join("x (2).jpg"));
        assert_eq!(std::fs::read(dir.path().join("x.jpg")).unwrap(), b"taken");
        // The other format has its own names.
        let webp = export_image(&png, ImageFormat::Webp).unwrap();
        assert_eq!(webp, dir.path().join("x.webp"));
        assert_eq!(
            files_in(dir.path()),
            ["x (2).jpg", "x.jpg", "x.png", "x.webp"]
        );
    }

    #[test]
    fn a_missing_source_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("absent.png");
        assert!(matches!(
            export_image(&missing, ImageFormat::Jpeg),
            Err(EditError::Io(_))
        ));
        assert!(matches!(
            export_image(&missing, ImageFormat::Webp),
            Err(EditError::Io(_))
        ));
        assert!(files_in(dir.path()).is_empty());
    }

    #[test]
    fn a_file_that_is_not_a_png_is_an_error_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("x.png");
        std::fs::write(&text, b"not a PNG").unwrap();
        assert!(matches!(
            export_image(&text, ImageFormat::Jpeg),
            Err(EditError::Core(_))
        ));
        assert_eq!(files_in(dir.path()), ["x.png"]);
    }

    #[test]
    fn a_picture_too_large_for_the_format_is_refused_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        // A real PNG one pixel wider than a WebP may be.
        write_png(&png, 16_384, 1, [128, 128, 128]);
        assert!(matches!(
            export_image(&png, ImageFormat::Webp),
            Err(EditError::TooLarge {
                width: 16_384,
                height: 1,
                max: 16_383
            })
        ));
        assert_eq!(files_in(dir.path()), ["x.png"]);
    }

    #[test]
    fn a_picture_too_large_to_decode_is_too_large_not_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        // Only a header: 100 000 x 100 000 pixels, never decoded.
        let mut bytes = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&100_000u32.to_be_bytes());
        bytes.extend_from_slice(&100_000u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        std::fs::write(&png, &bytes).unwrap();
        for format in [ImageFormat::Jpeg, ImageFormat::Webp] {
            assert!(
                matches!(
                    export_image(&png, format),
                    Err(EditError::TooLarge {
                        width: 100_000,
                        height: 100_000,
                        ..
                    })
                ),
                "{format:?}"
            );
        }
        assert_eq!(files_in(dir.path()), ["x.png"]);
        assert_eq!(png_size(b"not a PNG"), None);
        assert_eq!(png_size(&bytes), Some((100_000, 100_000)));

        // Sides a JPEG may have, but 14 GB of pixels: refused by the header
        // too, never allocated.
        bytes[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&60_000u32.to_be_bytes());
        // With its checksum and the start of the picture data, so that a
        // decoder would believe the header and want the room for the pixels.
        let mut crc = u32::MAX;
        for &byte in &bytes[12..29] {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
            }
        }
        bytes[29..33].copy_from_slice(&(!crc).to_be_bytes());
        bytes.extend_from_slice(&[0, 0, 0, 0, b'I', b'D', b'A', b'T', 0x35, 0xaf, 0x06, 0x1e]);
        std::fs::write(&png, &bytes).unwrap();
        assert!(matches!(
            export_image(&png, ImageFormat::Jpeg),
            Err(EditError::TooLarge {
                width: 60_000,
                height: 60_000,
                max: 65_500
            })
        ));
        assert_eq!(files_in(dir.path()), ["x.png"]);
    }

    #[test]
    fn the_colours_and_an_odd_size_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("Game 1.5.png");
        // B, G, R.
        write_png(&png, 63, 47, [30, 60, 200]);
        for (format, name, probed) in [
            (ImageFormat::Jpeg, "Game 1.5.jpg", "mjpeg,63,47"),
            (ImageFormat::Webp, "Game 1.5.webp", "webp,63,47"),
        ] {
            let path = export_image(&png, format).unwrap();
            assert_eq!(path, dir.path().join(name));
            assert_eq!(probe(&path), probed);
            let [r, g, b] = mean_rgb(&path);
            assert!(
                (r - 200.0).abs() < 4.0 && (g - 60.0).abs() < 4.0 && (b - 30.0).abs() < 4.0,
                "{format:?}: ({r:.1}, {g:.1}, {b:.1})"
            );
        }
    }

    #[test]
    fn the_formats_have_their_extension_and_their_name() {
        assert_eq!(ImageFormat::Jpeg.extension(), "jpg");
        assert_eq!(ImageFormat::Webp.extension(), "webp");
        assert_eq!(
            serde_json::to_string(&[ImageFormat::Jpeg, ImageFormat::Webp]).unwrap(),
            r#"["jpeg","webp"]"#
        );
        assert_eq!(
            serde_json::from_str::<ImageFormat>(r#""webp""#).unwrap(),
            ImageFormat::Webp
        );
    }
}
