//! Screenshots: one-shot capture of a monitor or a window, PNG encoding,
//! atomic saving into the library, clipboard copy.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11DeviceContext};

use crate::CoreError;
use crate::capture::{CaptureSession, CaptureTarget, CapturedFrame};
use crate::clipboard;
use crate::d3d;
use crate::library::{local_now, media_file_name, reserve_path};
use crate::readback::StagedFrame;

/// A CPU image, BGRA 8 bits per channel, rows packed (no padding):
/// `data.len() == width × height × 4`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BgraImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// A screenshot written to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotInfo {
    /// Actual path (may carry a ` (n)` suffix).
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

/// Encodes `image` as a PNG, 8-bit RGB: alpha is dropped (a transparent
/// pixel keeps its colour). Fast compression: screenshots are saved while
/// playing.
pub fn encode_png(image: &BgraImage) -> Result<Vec<u8>, CoreError> {
    check_layout(image)?;
    let rgb: Vec<u8> = image
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[b, g, r, _]| [r, g, b])
        .collect();
    let mut png = Vec::with_capacity(rgb.len() / 2);
    let mut encoder = png::Encoder::new(&mut png, image.width, image.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let png_error = |e: png::EncodingError| CoreError::Screenshot(format!("PNG encoding: {e}"));
    let mut writer = encoder.write_header().map_err(png_error)?;
    writer.write_image_data(&rgb).map_err(png_error)?;
    writer.finish().map_err(png_error)?;
    Ok(png)
}

/// Writes into `out` a PNG, 8-bit RGB, of the `width` × `height` picture
/// whose `rows` come from top to bottom, each of `width` × 3 bytes (red,
/// green, blue). Compressed as [`encode_png`] does. The picture is written
/// row after row: nothing of its size is kept in memory, whatever it is.
pub fn write_png_rows<'a>(
    out: impl std::io::Write,
    width: u32,
    height: u32,
    rows: impl IntoIterator<Item = &'a [u8]>,
) -> Result<(), CoreError> {
    use std::io::Write as _;
    let png_error = |e: png::EncodingError| CoreError::Screenshot(format!("PNG encoding: {e}"));
    let layout = |what: String| CoreError::Screenshot(format!("PNG encoding: {what}"));
    if width == 0 || height == 0 {
        return Err(layout("the picture is empty".into()));
    }
    let mut encoder = png::Encoder::new(out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(png_error)?;
    let mut stream = writer.stream_writer().map_err(png_error)?;
    let row_len = width as usize * 3;
    let mut written = 0u32;
    for row in rows {
        if row.len() != row_len || written == height {
            return Err(layout(format!(
                "row {written} of {} bytes, the picture has {height} rows of {row_len}",
                row.len()
            )));
        }
        stream.write_all(row).map_err(|e| layout(e.to_string()))?;
        written += 1;
    }
    if written != height {
        return Err(layout(format!("{written} rows, the picture has {height}")));
    }
    stream.finish().map_err(png_error)?;
    writer.finish().map_err(png_error)
}

/// Most pixels of a PNG file that [`decode_png`] reads: 16 384 × 16 384,
/// 1 GiB once decoded. No screen comes near (an 8K one has 33 million).
pub const MAX_PNG_PIXELS: u64 = 1 << 28;

/// (width, height) of the PNG file whose bytes are `png`, read in its
/// `IHDR` chunk (always the first); `None` when the bytes do not start as a
/// PNG file does.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    if png.get(..8)? != SIGNATURE || png.get(12..16)? != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(png.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(png.get(20..24)?.try_into().ok()?);
    Some((width, height))
}

/// Bytes of a `width` × `height` picture decoded as BGRA; `None` when it
/// has more than [`MAX_PNG_PIXELS`] pixels: [`decode_png`] refuses it.
pub fn bgra_len(width: u32, height: u32) -> Option<usize> {
    let pixels = u64::from(width).checked_mul(u64::from(height))?;
    if pixels > MAX_PNG_PIXELS {
        return None;
    }
    usize::try_from(pixels.checked_mul(4)?).ok()
}

/// The picture of the PNG file whose bytes are `png`, 8 bits a channel:
/// palettes, transparency keys and 16-bit channels are converted, greys are
/// spread over the three colours, a picture without alpha is opaque.
///
/// A picture of more than [`MAX_PNG_PIXELS`] pixels is refused on what its
/// header says, before any room is made for it: a file is not to be
/// believed when it asks for gigabytes.
pub fn decode_png(png: &[u8]) -> Result<BgraImage, CoreError> {
    let failed = |e: &dyn std::fmt::Display| CoreError::Screenshot(format!("PNG decoding: {e}"));
    let too_large = |width: u32, height: u32| CoreError::PngTooLarge { width, height };
    // The header first, before the decoder makes anything of it.
    if let Some((width, height)) = png_size(png)
        && bgra_len(width, height).is_none()
    {
        return Err(too_large(width, height));
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    // 8 bits a channel, palettes and transparency keys expanded.
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| failed(&e))?;
    // The size the decoder read, were it not the one found above.
    let (width, height) = reader.info().size();
    let len = bgra_len(width, height).ok_or_else(|| too_large(width, height))?;
    let size = reader
        .output_buffer_size()
        .filter(|&size| size <= len)
        .ok_or_else(|| too_large(width, height))?;
    // No memory for it is an error like another, not the end of the process.
    let no_memory = |_| CoreError::OutOfMemory { width, height };
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(size).map_err(no_memory)?;
    pixels.resize(size, 0);
    let info = reader.next_frame(&mut pixels).map_err(|e| failed(&e))?;
    pixels.truncate(info.buffer_size());
    let mut data: Vec<u8> = Vec::new();
    data.try_reserve_exact(len).map_err(no_memory)?;
    match info.color_type {
        png::ColorType::Rgb => data.extend(
            pixels
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0], 255]),
        ),
        png::ColorType::Rgba => data.extend(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0], p[3]]),
        ),
        png::ColorType::Grayscale => data.extend(pixels.iter().flat_map(|&g| [g, g, g, 255])),
        png::ColorType::GrayscaleAlpha => data.extend(
            pixels
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[0], p[0], p[1]]),
        ),
        other => return Err(failed(&format!("unsupported colour type {other:?}"))),
    }
    Ok(BgraImage {
        width: info.width,
        height: info.height,
        data,
    })
}

/// Writes `png` (a `width` × `height` image) to
/// `dir\<name_prefix> YYYY-MM-DD HH-MM-SS.png` (local time, ` (2)`… if the
/// name is taken), through a `.part` file renamed once complete. `dir` must
/// exist. On error no `.part` file is left behind.
pub fn save_png(
    png: &[u8],
    width: u32,
    height: u32,
    dir: &Path,
    name_prefix: &str,
) -> Result<ScreenshotInfo, CoreError> {
    save_png_at(png, width, height, dir, name_prefix, &local_now())
}

/// [`save_png`] dated `t`.
pub(crate) fn save_png_at(
    png: &[u8],
    width: u32,
    height: u32,
    dir: &Path,
    name_prefix: &str,
    t: &SYSTEMTIME,
) -> Result<ScreenshotInfo, CoreError> {
    let path = dir.join(media_file_name(name_prefix, t, "png"));
    let (final_path, part_path) = reserve_path(&path)?;
    let result = std::fs::write(&part_path, png)
        .and_then(|()| std::fs::rename(&part_path, &final_path))
        .map(|()| ScreenshotInfo {
            path: final_path,
            width,
            height,
            bytes: png.len() as u64,
        });
    if result.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    Ok(result?)
}

/// Most frames per second a [`FrameGrabber`] asks Windows for.
const GRAB_FPS: u32 = 60;
/// How often [`FrameGrabber::grab`] looks for a new frame.
const GRAB_POLL: Duration = Duration::from_millis(5);
/// How long [`capture_once`] waits for a frame.
const CAPTURE_ONCE_TIMEOUT: Duration = Duration::from_secs(2);

/// A capture of a monitor or a window kept only to take images of it, on
/// its own D3D11 device, apart from any recorder. The cursor is never
/// drawn, on a monitor either.
pub struct FrameGrabber {
    // Field order is drop order: the capture goes before the device it uses.
    capture: CaptureSession,
    context: ID3D11DeviceContext,
    device: ID3D11Device,
}

impl FrameGrabber {
    /// Starts capturing `target`.
    pub fn start(target: CaptureTarget) -> Result<Self, CoreError> {
        let (device, context) = d3d::create_device()?;
        let capture = CaptureSession::start_with_cursor(target, &device, GRAB_FPS, false)?;
        Ok(Self {
            capture,
            context,
            device,
        })
    }

    /// Reads the first frame that is whole ([`CapturedFrame::complete`])
    /// and that `accept` validates, looking at the latest frame every 5 ms
    /// for at most `timeout`. `accept` may be asked about the same frame
    /// more than once.
    ///
    /// Fails with [`CoreError::TargetClosed`] if the target goes away, and
    /// with [`CoreError::Screenshot`] when the time is up: `no frame
    /// captured yet`, or `no complete frame` if frames came but none was
    /// whole and accepted.
    pub fn grab(
        &self,
        timeout: Duration,
        accept: impl FnMut(&CapturedFrame) -> bool,
    ) -> Result<BgraImage, CoreError> {
        match self.find(timeout, accept)? {
            Found::Frame(frame) => StagedFrame::stage(&self.device, &self.context, &frame)?.read(),
            Found::OnlyRefused => Err(CoreError::Screenshot(NO_COMPLETE_FRAME.into())),
            Found::Nothing => Err(CoreError::Screenshot(NO_FRAME.into())),
        }
    }

    /// Like [`grab`](Self::grab), but only queues the GPU copy of the frame
    /// (no wait): the pixels are read later, with [`StagedFrame::read`].
    /// `Ok(None)` when the time is up without a whole, accepted frame.
    pub fn stage(
        &self,
        timeout: Duration,
        accept: impl FnMut(&CapturedFrame) -> bool,
    ) -> Result<Option<StagedFrame>, CoreError> {
        match self.find(timeout, accept)? {
            Found::Frame(frame) => {
                StagedFrame::stage(&self.device, &self.context, &frame).map(Some)
            }
            Found::OnlyRefused | Found::Nothing => Ok(None),
        }
    }

    /// Waits like [`grab`](Self::grab) for a whole frame that `accept`
    /// validates, without reading it. Returns whether it came in time.
    pub fn wait(
        &self,
        timeout: Duration,
        accept: impl FnMut(&CapturedFrame) -> bool,
    ) -> Result<bool, CoreError> {
        Ok(matches!(self.find(timeout, accept)?, Found::Frame(_)))
    }

    fn find(
        &self,
        timeout: Duration,
        mut accept: impl FnMut(&CapturedFrame) -> bool,
    ) -> Result<Found, CoreError> {
        let deadline = Instant::now() + timeout;
        let mut seen = false;
        loop {
            if self.capture.is_closed() {
                return Err(CoreError::TargetClosed);
            }
            if let Some(e) = self.capture.error() {
                return Err(e);
            }
            if let Some(frame) = self.capture.latest() {
                seen = true;
                if frame.complete && accept(&frame) {
                    return Ok(Found::Frame(frame));
                }
            }
            if Instant::now() >= deadline {
                return Ok(if seen {
                    Found::OnlyRefused
                } else {
                    Found::Nothing
                });
            }
            std::thread::sleep(GRAB_POLL);
        }
    }
}

/// What a [`FrameGrabber`] found in the time it was given.
enum Found {
    /// A whole frame, accepted.
    Frame(CapturedFrame),
    /// Frames, but none whole and accepted.
    OnlyRefused,
    /// No frame at all.
    Nothing,
}

/// What a screenshot fails with when no frame was captured in time.
pub(crate) const NO_FRAME: &str = "no frame captured yet";
/// What a screenshot fails with when the only frames captured in time were
/// partial (the target was just enlarged) or refused.
pub(crate) const NO_COMPLETE_FRAME: &str = "no complete frame";

/// Takes one image of `target` as it is now, without the cursor: starts a
/// capture, reads its first whole frame (waiting at most 2 s) and stops.
pub fn capture_once(target: CaptureTarget) -> Result<BgraImage, CoreError> {
    FrameGrabber::start(target)?.grab(CAPTURE_ONCE_TIMEOUT, |_| true)
}

/// Puts the screenshot on the clipboard: see [`clipboard::copy_image`].
pub fn copy_to_clipboard(image: &BgraImage, png: &[u8]) -> Result<(), CoreError> {
    clipboard::copy_image(image, png).map_err(|e| match e {
        CoreError::Clipboard(message) => CoreError::Screenshot(format!("clipboard: {message}")),
        other => other,
    })
}

/// Checks that `data` holds exactly `width × height` BGRA pixels, at least one.
pub(crate) fn check_layout(image: &BgraImage) -> Result<(), CoreError> {
    if image.width == 0 || image.height == 0 {
        return Err(CoreError::Screenshot(format!(
            "empty image ({}x{})",
            image.width, image.height
        )));
    }
    // DIB sizes are i32: no screen comes near.
    let fits = i32::try_from(image.width).is_ok() && i32::try_from(image.height).is_ok();
    let expected = (image.width as usize)
        .checked_mul(image.height as usize)
        .and_then(|n| n.checked_mul(4));
    if !fits || expected != Some(image.data.len()) {
        return Err(CoreError::Screenshot(format!(
            "{}x{} image with {} bytes of BGRA data",
            image.width,
            image.height,
            image.data.len()
        )));
    }
    Ok(())
}

/// Size of `BITMAPINFOHEADER`.
const DIB_HEADER_LEN: usize = 40;

/// `image` (already checked) as a packed DIB: a `BITMAPINFOHEADER`
/// (24 bits, `BI_RGB`, positive height = bottom-up), then the BGR rows from
/// the bottom one up, each padded to a multiple of 4 bytes.
pub(crate) fn dib_bytes(image: &BgraImage) -> Vec<u8> {
    let (width, height) = (image.width as usize, image.height as usize);
    let stride = (width * 3 + 3) & !3;
    let pixels_len = stride * height;
    let mut dib = Vec::with_capacity(DIB_HEADER_LEN + pixels_len);
    dib.extend_from_slice(&(DIB_HEADER_LEN as u32).to_le_bytes()); // biSize
    dib.extend_from_slice(&(image.width as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&(image.height as i32).to_le_bytes()); // biHeight
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&24u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    dib.extend_from_slice(&(pixels_len as u32).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant
    let padding = stride - width * 3;
    for row in image.data.chunks_exact(width * 4).rev() {
        for &[b, g, r, _] in row.as_chunks::<4>().0 {
            dib.extend_from_slice(&[b, g, r]);
        }
        dib.extend(std::iter::repeat_n(0, padding));
    }
    dib
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// 3×2 BGRA image; the last pixel is fully transparent.
    fn sample() -> BgraImage {
        #[rustfmt::skip]
        let data = vec![
            // B, G, R, A
            0, 0, 255, 255,    0, 255, 0, 255,    255, 0, 0, 255,
            10, 20, 30, 255,   200, 100, 50, 128, 1, 2, 3, 0,
        ];
        BgraImage {
            width: 3,
            height: 2,
            data,
        }
    }

    fn decode(png: &[u8]) -> (png::OutputInfo, Vec<u8>) {
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        buf.truncate(info.buffer_size());
        (info, buf)
    }

    #[test]
    fn png_is_8_bit_rgb_with_the_same_colours() {
        let png = encode_png(&sample()).unwrap();
        let (info, rgb) = decode(&png);
        assert_eq!((info.width, info.height), (3, 2));
        assert_eq!(info.color_type, png::ColorType::Rgb);
        assert_eq!(info.bit_depth, png::BitDepth::Eight);
        #[rustfmt::skip]
        assert_eq!(rgb, [
            255, 0, 0,   0, 255, 0,     0, 0, 255,
            30, 20, 10,  50, 100, 200,  3, 2, 1, // alpha 0 keeps its colour
        ]);
    }

    #[test]
    fn rows_are_written_as_the_png_of_the_whole_picture() {
        #[rustfmt::skip]
        let rgb: [u8; 18] = [
            255, 0, 0,   0, 255, 0,     0, 0, 255,
            30, 20, 10,  50, 100, 200,  3, 2, 1,
        ];
        let mut png = Vec::new();
        write_png_rows(&mut png, 3, 2, rgb.chunks(9)).unwrap();
        // The same picture as the whole one (its bytes are packed otherwise).
        let (info, pixels) = decode(&png);
        let (whole_info, whole) = decode(&encode_png(&sample()).unwrap());
        assert_eq!((info.width, info.height), (3, 2));
        assert_eq!(info.color_type, whole_info.color_type);
        assert_eq!(info.bit_depth, whole_info.bit_depth);
        assert_eq!(pixels, rgb);
        assert_eq!(pixels, whole);

        // A row of another length, a row too many or too few: refused.
        let refused = |rows: Vec<&[u8]>| {
            let error = write_png_rows(Vec::new(), 3, 2, rows).unwrap_err();
            assert!(matches!(error, CoreError::Screenshot(_)), "{error}");
        };
        refused(vec![&rgb[..9], &rgb[9..17]]);
        refused(vec![&rgb[..9]]);
        refused(vec![&rgb[..9], &rgb[9..], &rgb[..9]]);
        assert!(write_png_rows(Vec::new(), 0, 2, std::iter::empty()).is_err());
    }

    #[test]
    fn a_png_is_decoded_back_to_bgra() {
        let png = encode_png(&sample()).unwrap();
        let image = decode_png(&png).unwrap();
        assert_eq!((image.width, image.height), (3, 2));
        #[rustfmt::skip]
        assert_eq!(image.data, [
            // B, G, R, A: the PNG of a screenshot has no alpha, all is opaque.
            0, 0, 255, 255,    0, 255, 0, 255,    255, 0, 0, 255,
            10, 20, 30, 255,   200, 100, 50, 255, 1, 2, 3, 255,
        ]);
        assert!(matches!(
            decode_png(b"not a PNG"),
            Err(CoreError::Screenshot(_))
        ));
        assert!(matches!(
            decode_png(&png[..png.len() / 2]),
            Err(CoreError::Screenshot(_))
        ));
    }

    /// The start of a PNG file whose header claims `width` × `height`
    /// pixels (8-bit RGBA): a valid header, checksum included, and the
    /// start of the picture data, empty. A decoder believes the header and
    /// gets as far as wanting the room for the pixels.
    fn png_header(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
        let mut header = [8, 6, 0, 0, 0].to_vec();
        header.splice(0..0, [width.to_be_bytes(), height.to_be_bytes()].concat());
        for (kind, data) in [(b"IHDR", header), (b"IDAT", Vec::new())] {
            bytes.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let start = bytes.len();
            bytes.extend_from_slice(kind);
            bytes.extend_from_slice(&data);
            // CRC-32 of the chunk type and data.
            let mut crc = u32::MAX;
            for &byte in &bytes[start..] {
                crc ^= u32::from(byte);
                for _ in 0..8 {
                    crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
                }
            }
            bytes.extend_from_slice(&(!crc).to_be_bytes());
        }
        bytes
    }

    #[test]
    fn a_png_claiming_a_huge_size_is_refused_before_anything_is_allocated() {
        // 40 GB of pixels if the header were believed.
        for (width, height) in [(100_000, 100_000), (u32::MAX, u32::MAX), (60_000, 60_000)] {
            match decode_png(&png_header(width, height)) {
                Err(CoreError::PngTooLarge {
                    width: w,
                    height: h,
                }) => {
                    assert_eq!((w, h), (width, height));
                }
                other => panic!("{width}x{height}: {other:?}"),
            }
        }
        // A size that is allowed is still decoded: here the data is missing,
        // an unreadable file, not one too large.
        match decode_png(&png_header(64, 64)) {
            Err(CoreError::Screenshot(message)) => {
                assert!(!message.contains("too large"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_size_of_a_png_is_read_in_its_header_and_bounded() {
        assert_eq!(png_size(&png_header(100_000, 7)), Some((100_000, 7)));
        assert_eq!(png_size(&encode_png(&sample()).unwrap()), Some((3, 2)));
        assert_eq!(png_size(b"not a PNG"), None);
        assert_eq!(png_size(&png_header(3, 2)[..20]), None);

        assert_eq!(bgra_len(3, 2), Some(24));
        assert_eq!(bgra_len(0, 9), Some(0));
        // The limit is a count of pixels, whatever the shape.
        assert_eq!(bgra_len(16_384, 16_384), Some(1 << 30));
        assert_eq!(bgra_len(65_500, 4_098), Some(65_500 * 4_098 * 4));
        assert_eq!(bgra_len(16_385, 16_384), None);
        assert_eq!(bgra_len(100_000, 100_000), None);
        // No overflow, on any size a header can give.
        assert_eq!(bgra_len(u32::MAX, u32::MAX), None);
        assert_eq!(bgra_len(u32::MAX, 1), None);
    }

    #[test]
    fn png_rejects_data_of_the_wrong_length() {
        let mut image = sample();
        image.data.pop();
        assert!(matches!(encode_png(&image), Err(CoreError::Screenshot(_))));
        let empty = BgraImage {
            width: 0,
            height: 0,
            data: Vec::new(),
        };
        assert!(matches!(encode_png(&empty), Err(CoreError::Screenshot(_))));
    }

    fn march_7() -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: 2026,
            wMonth: 3,
            wDay: 7,
            wHour: 9,
            wMinute: 4,
            wSecond: 5,
            ..Default::default()
        }
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn two_screenshots_in_the_same_second_get_distinct_names() {
        let dir = tempfile::tempdir().unwrap();
        let png = encode_png(&sample()).unwrap();
        let first = save_png_at(&png, 3, 2, dir.path(), "Star Citizen", &march_7()).unwrap();
        let second = save_png_at(&png, 3, 2, dir.path(), "Star Citizen", &march_7()).unwrap();
        assert_eq!(
            first,
            ScreenshotInfo {
                path: dir.path().join("Star Citizen 2026-03-07 09-04-05.png"),
                width: 3,
                height: 2,
                bytes: png.len() as u64,
            }
        );
        assert!(second.path.to_string_lossy().ends_with(" (2).png"));
        assert_eq!(std::fs::read(&second.path).unwrap(), png);
        assert_eq!(
            files_in(dir.path()),
            [
                "Star Citizen 2026-03-07 09-04-05 (2).png",
                "Star Citizen 2026-03-07 09-04-05.png"
            ]
        );
    }

    #[test]
    fn save_png_uses_the_current_time() {
        let dir = tempfile::tempdir().unwrap();
        let png = encode_png(&sample()).unwrap();
        let before = local_now().wYear;
        let info = save_png(&png, 3, 2, dir.path(), "Bureau").unwrap();
        let after = local_now().wYear;
        let name = info
            .path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        // Either year: the save may straddle New Year.
        assert!(
            [before, after]
                .iter()
                .any(|year| name.starts_with(&format!("Bureau {year}-"))),
            "{name}"
        );
        assert!(name.ends_with(".png"), "{name}");
    }

    #[test]
    fn a_missing_folder_fails_without_leaving_a_part_file() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let png = encode_png(&sample()).unwrap();
        assert!(save_png_at(&png, 3, 2, &missing, "Jeu", &march_7()).is_err());
        assert!(files_in(dir.path()).is_empty());
    }

    #[test]
    fn the_dib_is_24_bit_bottom_up_with_aligned_rows() {
        let dib = dib_bytes(&sample());
        let u32_at = |i: usize| u32::from_le_bytes(dib[i..i + 4].try_into().unwrap());
        let u16_at = |i: usize| u16::from_le_bytes(dib[i..i + 2].try_into().unwrap());
        assert_eq!(u32_at(0), 40); // biSize
        assert_eq!(u32_at(4), 3); // biWidth
        assert_eq!(u32_at(8), 2); // biHeight > 0: bottom-up
        assert_eq!(u16_at(12), 1); // biPlanes
        assert_eq!(u16_at(14), 24); // biBitCount
        assert_eq!(u32_at(16), 0); // BI_RGB
        // 3 px × 3 bytes = 9, padded to 12.
        assert_eq!(u32_at(20), 24); // biSizeImage
        assert_eq!(dib.len(), 40 + 24);
        #[rustfmt::skip]
        assert_eq!(&dib[40..], [
            // bottom row first, BGR
            10, 20, 30,  200, 100, 50,  1, 2, 3,   0, 0, 0,
            0, 0, 255,   0, 255, 0,     255, 0, 0, 0, 0, 0,
        ]);
    }

    #[test]
    #[ignore = "needs desktop"]
    fn clipboard_holds_dib_and_png() {
        use windows::Win32::System::DataExchange::{
            IsClipboardFormatAvailable, RegisterClipboardFormatW,
        };
        use windows::Win32::System::Ole::CF_DIB;
        use windows::core::w;

        use crate::clipboard::testing::{Reading, lock};

        let _lock = lock();
        let image = sample();
        let png = encode_png(&image).unwrap();
        copy_to_clipboard(&image, &png).unwrap();

        // SAFETY: no precondition (static string, plain queries).
        let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        assert_ne!(png_format, 0);
        // SAFETY: as above.
        unsafe {
            IsClipboardFormatAvailable(CF_DIB.0 as u32).expect("CF_DIB present");
            IsClipboardFormatAvailable(png_format).expect("PNG present");
        }
        let clipboard = Reading::open();
        let header = clipboard.bytes(CF_DIB.0 as u32);
        let width = i32::from_le_bytes(header[4..8].try_into().unwrap());
        let height = i32::from_le_bytes(header[8..12].try_into().unwrap());
        assert_eq!((width, height), (3, 2));
        assert_eq!(clipboard.bytes(png_format)[..png.len()], png);
    }
}
