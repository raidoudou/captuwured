//! Edits of a screenshot: a crop, blur zones, a look, a size and overlays
//! ([`ImageEditState`]), made into one FFmpeg filter graph ([`image_filter`])
//! the picture goes through once, and written as a copy beside the
//! screenshot ([`export_edited_image`]). The screenshot itself is only read.
//!
//! The graph works on opaque RGB from end to end: crop, blur zones, size,
//! look, overlay layer, then `format=rgb24`. The copy is a PNG (written as
//! the screenshots are), a JPEG or a WebP (encoded as [`crate::export_image`]
//! does).

use std::path::{Path, PathBuf};

use clipper_core::screenshot::{BgraImage, decode_png, png_size, write_png_rows};
use ffmpeg_next::format::Pixel;
use ffmpeg_next::{Rational, ffi, frame};
use serde::{Deserialize, Serialize};

use crate::EditError;
use crate::filters::OVERLAY_INPUT;
use crate::image::{ImageFormat, encode_picture, write_free};
use crate::look::{LOOK_INPUT, LookValues, look_filter};
use crate::model::{FormatKind, MAX_OVERLAYS, Overlay, Rect, check_look_name};
use crate::plan::export_stem;
use crate::source::invalid;
use crate::video::{Filter, overlay_layer};

/// Version of [`ImageEditState`].
pub const IMAGE_EDIT_VERSION: u32 = 1;

/// Largest width or height of an edited copy. A copy as large as allowed
/// (16 384 × 16 384) is the largest picture a PNG is decoded from.
pub const MAX_IMAGE_SIDE: u32 = 16_384;

/// Most blur zones of an edit.
pub const MAX_BLUR_ZONES: usize = 16;

/// Smallest radius of the blur of a zone: what is under a small zone must
/// not be readable either.
const MIN_BLUR_RADIUS: u32 = 8;

/// Largest radius `avgblur` takes.
const MAX_BLUR_RADIUS: u32 = 1024;

/// How the picture is sized: Lanczos, every colour sample kept (a screenshot
/// has sharp, saturated edges: the scaler must not halve its chroma).
const SCALE_FLAGS: &str = "lanczos+accurate_rnd+full_chroma_int+full_chroma_inp";

/// What follows the enlargement of [`ImageScale::Double`]: `cas` works on
/// planar pictures.
const DOUBLE_SHARPEN: &str = "format=gbrp,cas=strength=0.4";

/// What follows a reduction (½, ⅓, ¼): Lanczos softens a little what it
/// shrinks, the most on an enlarged capture brought back to the screen's
/// size; a light `cas` gives that crispness back.
const REDUCE_SHARPEN: &str = "format=gbrp,cas=strength=0.25";

/// How the graph ends, and what it works on: opaque packed RGB.
const RGB: &str = "format=rgb24";

/// What identifies the version of the screenshot an edit was made on, and
/// its size: the crop and the blur zones are in its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageStamp {
    pub bytes: u64,
    pub mtime_ms: i64,
    pub width: u32,
    pub height: u32,
}

/// The size of the copy, from the size of the (cropped) screenshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageScale {
    #[default]
    Original,
    /// A capture enlarged ×2, at the size of its screen.
    Half,
    /// A capture enlarged ×3, at the size of its screen.
    Third,
    /// A capture enlarged ×4, at the size of its screen.
    Quarter,
    /// Twice as large (Lanczos), then sharpened.
    Double,
}

/// The picture format of the copy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageOutput {
    #[default]
    Png,
    Jpeg,
    Webp,
}

impl ImageOutput {
    /// Extension of the files of this format, without the dot.
    pub fn extension(self) -> &'static str {
        match self.format() {
            None => "png",
            Some(format) => format.extension(),
        }
    }

    /// The format FFmpeg encodes; `None` for a PNG, which it does not.
    fn format(self) -> Option<ImageFormat> {
        match self {
            ImageOutput::Png => None,
            ImageOutput::Jpeg => Some(ImageFormat::Jpeg),
            ImageOutput::Webp => Some(ImageFormat::Webp),
        }
    }

    /// Largest width or height of a copy in this format.
    fn max_side(self) -> u32 {
        match self.format() {
            None => MAX_IMAGE_SIDE,
            Some(format) => format.max_side().min(MAX_IMAGE_SIDE),
        }
    }
}

/// The edits of a screenshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageEditState {
    /// [`IMAGE_EDIT_VERSION`].
    pub version: u32,
    pub source: ImageStamp,
    /// The part of the screenshot that is kept, in its pixels; `None`: all.
    #[serde(default)]
    pub crop: Option<Rect>,
    /// The zones blurred, in pixels of the screenshot (not of the crop);
    /// at most [`MAX_BLUR_ZONES`].
    #[serde(default)]
    pub blurs: Vec<Rect>,
    #[serde(default)]
    pub look: LookValues,
    /// The look the sliders come from, for the editor to show; not used by
    /// the export.
    #[serde(default)]
    pub look_name: Option<String>,
    /// What the overlay layer shows (drawn by the page): at most
    /// [`MAX_OVERLAYS`].
    #[serde(default)]
    pub overlays: Vec<Overlay>,
    #[serde(default)]
    pub scale: ImageScale,
    #[serde(default)]
    pub output: ImageOutput,
}

impl ImageEditState {
    /// The edit that changes nothing of the screenshot `source`.
    pub fn new(source: ImageStamp) -> ImageEditState {
        ImageEditState {
            version: IMAGE_EDIT_VERSION,
            source,
            crop: None,
            blurs: Vec::new(),
            look: LookValues::default(),
            look_name: None,
            overlays: Vec::new(),
            scale: ImageScale::Original,
            output: ImageOutput::Png,
        }
    }

    /// `Ok` when the edit can be carried out: its version, a screenshot and
    /// a crop that are not empty, at most [`MAX_BLUR_ZONES`] blur zones, a
    /// look in its ranges, overlays that can be drawn. The size of the copy
    /// is checked by [`image_output_size`].
    pub fn validate(&self) -> Result<(), EditError> {
        if self.version != IMAGE_EDIT_VERSION {
            return Err(invalid(format!(
                "unknown version {} of a screenshot edit",
                self.version
            )));
        }
        if self.source.width == 0 || self.source.height == 0 {
            return Err(invalid("the screenshot is empty"));
        }
        if let Some(crop) = self.crop
            && (crop.w == 0 || crop.h == 0)
        {
            return Err(invalid("the crop is empty"));
        }
        if self.blurs.len() > MAX_BLUR_ZONES {
            return Err(invalid(format!(
                "{} blur zones, at most {MAX_BLUR_ZONES}",
                self.blurs.len()
            )));
        }
        self.look
            .validate()
            .map_err(|e| invalid(format!("look: {e}")))?;
        check_look_name(self.look_name.as_deref())?;
        if self.overlays.len() > MAX_OVERLAYS {
            return Err(invalid(format!(
                "{} overlays, at most {MAX_OVERLAYS}",
                self.overlays.len()
            )));
        }
        self.overlays.iter().try_for_each(Overlay::validate)
    }

    /// The part of the screenshot that is kept: the crop brought inside it
    /// (one pixel at least), or all of it.
    fn area(&self) -> Rect {
        let (width, height) = (self.source.width.max(1), self.source.height.max(1));
        let Some(crop) = self.crop else {
            return Rect {
                x: 0,
                y: 0,
                w: width,
                h: height,
            };
        };
        let (x, y) = (crop.x.min(width - 1), crop.y.min(height - 1));
        Rect {
            x,
            y,
            w: crop.w.clamp(1, width - x),
            h: crop.h.clamp(1, height - y),
        }
    }

    /// The blur zones as the graph draws them: what each has inside `area`
    /// (the crop), in pixels of that area. A zone wholly outside is left
    /// out.
    fn zones(&self, area: Rect) -> Vec<Rect> {
        let inside = |zone: &Rect| {
            let left = zone.x.max(area.x);
            let top = zone.y.max(area.y);
            let right = zone.x.saturating_add(zone.w).min(area.x + area.w);
            let bottom = zone.y.saturating_add(zone.h).min(area.y + area.h);
            (left < right && top < bottom).then(|| Rect {
                x: left - area.x,
                y: top - area.y,
                w: right - left,
                h: bottom - top,
            })
        };
        self.blurs.iter().filter_map(inside).collect()
    }

    /// The size of the copy of a picture of `width` × `height` (the crop),
    /// whatever the largest allowed: a side too large for a `u32` is
    /// `u32::MAX`.
    fn scaled(&self, width: u32, height: u32) -> (u32, u32) {
        // Rounded, one pixel at least: exact for a capture enlarged by as
        // much.
        let divided = |side: u32, by: u32| ((side + by / 2) / by).max(1);
        let size = |by: u32| (divided(width, by), divided(height, by));
        match self.scale {
            ImageScale::Original => (width, height),
            ImageScale::Half => size(2),
            ImageScale::Third => size(3),
            ImageScale::Quarter => size(4),
            ImageScale::Double => (width.saturating_mul(2), height.saturating_mul(2)),
        }
    }
}

/// The size of the copy of `state`: its crop, sized. A copy with a side
/// larger than [`MAX_IMAGE_SIDE`] (or than its format allows) is refused
/// ([`EditError::TooLarge`]).
pub fn image_output_size(state: &ImageEditState) -> Result<(u32, u32), EditError> {
    if state.source.width == 0 || state.source.height == 0 {
        return Err(invalid("the screenshot is empty"));
    }
    let area = state.area();
    let (width, height) = state.scaled(area.w, area.h);
    let max = state.output.max_side();
    if width > max || height > max {
        return Err(EditError::TooLarge { width, height, max });
    }
    Ok((width, height))
}

/// The filter graph of `state`, from the screenshot (`in`, opaque RGB) to
/// the picture of the copy (`rgb24`): crop, blur zones, size, look, overlay
/// layer. With overlays, the layer enters by a second input,
/// [`OVERLAY_INPUT`].
pub fn image_filter(state: &ImageEditState) -> String {
    graph(state, !state.overlays.is_empty(), None)
}

/// Radius of the blur of a `width` × `height` zone, in pixels of the
/// screenshot, for a copy sized `scale`: an eighth of the zone, and never
/// less than [`MIN_BLUR_RADIUS`] pixels of the screenshot nor of the copy
/// (a copy at a quarter of the screenshot blurs at least 32 of its pixels).
fn blur_radius(width: u32, height: u32, scale: ImageScale) -> u32 {
    let shrink = match scale {
        ImageScale::Original | ImageScale::Double => 1,
        ImageScale::Half => 2,
        ImageScale::Third => 3,
        ImageScale::Quarter => 4,
    };
    let eighth = (f64::from(width.min(height)) / 8.0).round() as u32;
    eighth.clamp(MIN_BLUR_RADIUS * shrink, MAX_BLUR_RADIUS)
}

/// [`image_filter`], with the overlay layer drawn (`layer`) or not, and,
/// for a preview, the picture sized `fit` instead of the size of the copy
/// (in one step: a picture to enlarge is not enlarged to be reduced).
fn graph(state: &ImageEditState, layer: bool, fit: Option<(u32, u32)>) -> String {
    /// Adds `filter` to the chain `spec` ends with.
    fn then(spec: &mut String, filter: &str) {
        if !spec.ends_with(']') {
            spec.push(',');
        }
        spec.push_str(filter);
    }
    let area = state.area();
    let mut spec = String::from("[in]");
    if (area.w, area.h) != (state.source.width, state.source.height) {
        let crop = format!("crop={}:{}:{}:{}", area.w, area.h, area.x, area.y);
        then(&mut spec, &crop);
    }
    // Each zone is cut out of the picture, blurred (`avgblur` twice: the
    // LGPL match of a box blur run twice) and drawn back at its place: its
    // pixels are replaced (it is opaque), the others are left as they are.
    for (i, zone) in state.zones(area).into_iter().enumerate() {
        let radius = blur_radius(zone.w, zone.h, state.scale);
        then(&mut spec, &format!("split=2[blur{i}_under][blur{i}_zone]"));
        spec.push_str(&format!(
            ";[blur{i}_zone]crop={}:{}:{}:{},format=gbrp,avgblur=sizeX={radius},avgblur=sizeX={radius}[blur{i}_over];[blur{i}_under][blur{i}_over]overlay={}:{}:format=rgb",
            zone.w, zone.h, zone.x, zone.y, zone.x, zone.y
        ));
    }
    let (width, height) = fit.unwrap_or_else(|| state.scaled(area.w, area.h));
    if (width, height) != (area.w, area.h) {
        let scale = format!("scale={width}:{height}:flags={SCALE_FLAGS}");
        then(&mut spec, &scale);
        match state.scale {
            ImageScale::Double if fit.is_none() => then(&mut spec, DOUBLE_SHARPEN),
            ImageScale::Half | ImageScale::Third | ImageScale::Quarter => {
                then(&mut spec, REDUCE_SHARPEN)
            }
            _ => {}
        }
    }
    if let Some(look) = look_filter(&state.look) {
        then(&mut spec, &format!("{LOOK_INPUT},{look}"));
    }
    if layer {
        // Over packed RGB without alpha: the picture stays opaque.
        if !spec.ends_with(']') {
            spec.push_str(&format!(",{RGB}[ovl_under];[ovl_under]"));
        }
        spec.push_str(&format!("[{OVERLAY_INPUT}]overlay=0:0:format=rgb"));
    }
    then(&mut spec, RGB);
    spec
}

/// `image` as an opaque RGB picture for the graph: its alpha is dropped (a
/// transparent pixel keeps its colour, as in the PNG of a screenshot).
fn rgb_picture(image: &BgraImage) -> Result<frame::Video, EditError> {
    let (width, height) = (image.width, image.height);
    let row = width as usize * 4;
    if width == 0 || height == 0 || image.data.len() != row * height as usize {
        return Err(invalid("the picture is empty"));
    }
    let mut picture = frame::Video::new(Pixel::RGB24, width, height);
    let stride = picture.stride(0);
    let plane = picture.data_mut(0);
    for (y, line) in image.data.chunks_exact(row).enumerate() {
        let out = &mut plane[y * stride..][..width as usize * 3];
        for (rgb, bgra) in out
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(line.as_chunks::<4>().0)
        {
            *rgb = [bgra[2], bgra[1], bgra[0]];
        }
    }
    picture.set_pts(Some(0));
    Ok(picture)
}

/// The screenshot `source` decoded, as the opaque RGB picture the graph
/// takes. It must have the size its edit was made on: the crop and the blur
/// zones are in its pixels.
fn decode_source(source: &Path, state: &ImageEditState) -> Result<frame::Video, EditError> {
    let png = std::fs::read(source)?;
    let stamped = (state.source.width, state.source.height);
    // On the header first: nothing is decoded of a file that changed.
    if let Some((width, height)) = png_size(&png)
        && (width, height) != stamped
    {
        return Err(changed(state, width, height));
    }
    let image = decode_png(&png)?;
    drop(png);
    if (image.width, image.height) != stamped {
        return Err(changed(state, image.width, image.height));
    }
    rgb_picture(&image)
}

/// The screenshot is not of the size its edit was made on.
fn changed(state: &ImageEditState, width: u32, height: u32) -> EditError {
    invalid(format!(
        "the screenshot is {width}x{height}, its edit was made on {}x{}",
        state.source.width, state.source.height
    ))
}

/// What tells a file from another, and from itself once written again.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileKey {
    path: PathBuf,
    bytes: u64,
    modified: Option<std::time::SystemTime>,
}

impl FileKey {
    fn of(path: &Path) -> Result<FileKey, EditError> {
        let meta = std::fs::metadata(path)?;
        Ok(FileKey {
            path: path.to_path_buf(),
            bytes: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

/// A screenshot decoded, kept between two previews of it: decoding the PNG
/// of an enlarged capture takes far longer than its filters.
struct Kept {
    key: FileKey,
    picture: frame::Video,
}

/// Where the screenshot last previewed is kept.
type KeptSlot = std::sync::Mutex<Option<Kept>>;

/// The screenshot last previewed ([`preview_edited_image`]), until another
/// is, or [`forget_preview_source`].
static KEPT: KeptSlot = std::sync::Mutex::new(None);

/// Largest decoded screenshot kept between two previews, in bytes; a larger
/// one is decoded again at each preview.
const MAX_KEPT_BYTES: usize = 512 * 1024 * 1024;

/// Another reference to the pixels of `picture`, not a copy of them: a
/// graph takes the picture it is given, and leaves alone the pixels that
/// are referred to twice.
fn share(picture: &frame::Video) -> Result<frame::Video, EditError> {
    let mut shared = frame::Video::empty();
    // SAFETY: both are valid frames, `shared` empty; `picture` was made by
    // `frame::Video::new`, whose buffers are counted references.
    let ret = unsafe { ffi::av_frame_ref(shared.as_mut_ptr(), picture.as_ptr()) };
    if ret < 0 {
        return Err(EditError::Ffmpeg("cannot share the picture".into()));
    }
    Ok(shared)
}

/// The screenshot `source` decoded for a preview: the picture kept in
/// `slot` when it is of this file as it is now, else decoded (and kept, up
/// to [`MAX_KEPT_BYTES`]; the one kept before is dropped first).
fn preview_source(
    slot: &KeptSlot,
    source: &Path,
    state: &ImageEditState,
) -> Result<frame::Video, EditError> {
    let key = FileKey::of(source)?;
    let mut kept = slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(have) = kept.as_ref().filter(|have| have.key == key) {
        let (width, height) = (have.picture.width(), have.picture.height());
        if (width, height) != (state.source.width, state.source.height) {
            return Err(changed(state, width, height));
        }
        return share(&have.picture);
    }
    *kept = None;
    let picture = decode_source(source, state)?;
    if picture.stride(0) * picture.height() as usize > MAX_KEPT_BYTES {
        return Ok(picture);
    }
    let shared = share(&picture)?;
    *kept = Some(Kept { key, picture });
    Ok(shared)
}

/// Drops the screenshot `source` kept between two previews, when it is the
/// one kept: its editor is closed.
pub fn forget_preview_source(source: &Path) {
    let mut kept = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if kept.as_ref().is_some_and(|kept| kept.key.path == source) {
        *kept = None;
    }
}

/// `picture` (a screenshot decoded, taken) through the graph `spec`, which
/// must give an `rgb24` picture of `size`; `layer` is the overlay layer of
/// a `spec` that has one.
fn render(
    mut picture: frame::Video,
    spec: &str,
    layer: Option<&frame::Video>,
    size: (u32, u32),
) -> Result<frame::Video, EditError> {
    let stills: Vec<(&str, &frame::Video)> = layer
        .map(|layer| (OVERLAY_INPUT, layer))
        .into_iter()
        .collect();
    // One picture: the rate only names its slot.
    let mut filter = Filter::build(&picture, Rational(1, 1), spec, &stills)?;
    if (filter.width, filter.height) != size {
        return Err(invalid(format!(
            "the filters give {}x{} pictures, the copy is {}x{}",
            filter.width, filter.height, size.0, size.1
        )));
    }
    filter.push(&mut picture)?;
    drop(picture);
    filter.finish()?;
    let mut filtered = frame::Video::empty();
    if !filter.pull(&mut filtered)? {
        return Err(invalid("the filters gave no picture"));
    }
    if filtered.format() != Pixel::RGB24 {
        return Err(invalid(format!(
            "the filters gave a {:?} picture",
            filtered.format()
        )));
    }
    Ok(filtered)
}

/// Writes the `rgb24` `picture` as a PNG at `path`, row after row: no other
/// copy of the picture is made, however large it is.
fn write_png_file(picture: &frame::Video, path: &Path) -> Result<(), EditError> {
    use std::io::Write as _;
    let (width, height) = (picture.width(), picture.height());
    let stride = picture.stride(0);
    let plane = picture.data(0);
    let rows = (0..height as usize).map(|y| &plane[y * stride..][..width as usize * 3]);
    let mut file = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?);
    write_png_rows(&mut file, width, height, rows)?;
    Ok(file.flush()?)
}

/// Writes the copy of the PNG screenshot `source` edited as `state` says,
/// beside it: `<stem> (<edited>).<extension>`, or ` (2)`, ` (3)`… when the
/// name is taken (`edited` is the word of the language in use; the copy of a
/// copy is named after the original, as a clip's). Returns the path written.
/// `overlay` is the overlay layer the page drew: needed when the edit has
/// overlays ([`EditError::OverlayMissing`]), and refused unless exactly the
/// size of the copy ([`EditError::OverlaySize`]); not read when the edit has
/// none. The file is written as `.part` and renamed once complete; no file
/// is ever replaced, and an export that fails leaves no file.
pub fn export_edited_image(
    source: &Path,
    state: &ImageEditState,
    overlay: Option<&Path>,
    edited: &str,
) -> Result<PathBuf, EditError> {
    clipper_core::init()?;
    state.validate()?;
    // Before anything is read: a copy too large, a stale overlay layer.
    let (width, height) = image_output_size(state)?;
    let layer = match (state.overlays.is_empty(), overlay) {
        (true, _) => None,
        (false, None) => return Err(EditError::OverlayMissing { width, height }),
        (false, Some(path)) => Some(overlay_layer(path, width, height)?),
    };
    let spec = graph(state, layer.is_some(), None);
    let picture = render(
        decode_source(source, state)?,
        &spec,
        layer.as_ref(),
        (width, height),
    )?;
    drop(layer);

    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let name = format!(
        "{}.{}",
        export_stem(&stem, FormatKind::Original, edited),
        state.output.extension()
    );
    let asked = source.with_file_name(name);
    match state.output.format() {
        None => write_free(&asked, |part| write_png_file(&picture, part)),
        Some(format) => {
            let encoded = encode_picture(&picture, format)?;
            drop(picture);
            write_free(&asked, |part| encoded.write(part))
        }
    }
}

/// Writes at `out` (replaced) a JPEG of what the copy of `source` edited as
/// `state` says will look like, at most `max_width` wide, without its
/// overlays (the editor draws them itself). Written as `.part`, then
/// renamed. The screenshot decoded is kept for the next preview of it
/// ([`forget_preview_source`] drops it).
pub fn preview_edited_image(
    source: &Path,
    state: &ImageEditState,
    max_width: u32,
    out: &Path,
) -> Result<(), EditError> {
    clipper_core::init()?;
    state.validate()?;
    let (width, height) = image_output_size(state)?;
    let max_width = max_width.max(1);
    let fit = (width > max_width).then(|| {
        let scaled =
            (u64::from(height) * u64::from(max_width) + u64::from(width) / 2) / u64::from(width);
        (max_width, (scaled as u32).max(1))
    });
    let spec = graph(state, false, fit);
    let picture = render(
        preview_source(&KEPT, source, state)?,
        &spec,
        None,
        fit.unwrap_or((width, height)),
    )?;
    let encoded = encode_picture(&picture, ImageFormat::Jpeg)?;
    drop(picture);

    let mut part = out.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let written = encoded
        .write(&part)
        .and_then(|()| Ok(std::fs::rename(&part, out)?));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OverlayContent;
    use crate::image::tests::{files_in, mean_rgb, probe, write_png};
    use clipper_core::screenshot::encode_png;

    /// The stamp of a `width` × `height` screenshot.
    fn stamp(width: u32, height: u32) -> ImageStamp {
        ImageStamp {
            bytes: 0,
            mtime_ms: 0,
            width,
            height,
        }
    }

    fn state(width: u32, height: u32) -> ImageEditState {
        ImageEditState::new(stamp(width, height))
    }

    fn rect(x: u32, y: u32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    /// A `width` × `height` picture with detail everywhere: squares of 4
    /// pixels, red or not, over two gradients.
    fn pattern(width: u32, height: u32) -> BgraImage {
        let mut data = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let red = if (x / 4 + y / 4) % 2 == 0 { 255 } else { 0 };
                data.extend([(x * 7 % 256) as u8, (y * 5 % 256) as u8, red, 255]);
            }
        }
        BgraImage {
            width,
            height,
            data,
        }
    }

    /// Writes [`pattern`] as a PNG at `path`.
    fn write_pattern(path: &Path, width: u32, height: u32) -> BgraImage {
        let image = pattern(width, height);
        std::fs::write(path, encode_png(&image).unwrap()).unwrap();
        image
    }

    fn read(path: &Path) -> BgraImage {
        decode_png(&std::fs::read(path).unwrap()).unwrap()
    }

    /// (B, G, R) of the pixel of `image` at (`x`, `y`).
    fn at(image: &BgraImage, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * image.width + x) * 4) as usize;
        [image.data[i], image.data[i + 1], image.data[i + 2]]
    }

    /// The part `area` of `image`.
    fn part(image: &BgraImage, area: Rect) -> BgraImage {
        let mut data = Vec::new();
        for y in area.y..area.y + area.h {
            let start = ((y * image.width + area.x) * 4) as usize;
            data.extend_from_slice(&image.data[start..start + (area.w * 4) as usize]);
        }
        BgraImage {
            width: area.w,
            height: area.h,
            data,
        }
    }

    /// The pixels of `a` that are not those of `b` (same size).
    fn changed(a: &BgraImage, b: &BgraImage) -> Vec<(u32, u32)> {
        assert_eq!((a.width, a.height), (b.width, b.height));
        let mut pixels = Vec::new();
        for y in 0..a.height {
            for x in 0..a.width {
                if at(a, x, y) != at(b, x, y) {
                    pixels.push((x, y));
                }
            }
        }
        pixels
    }

    /// A transparent overlay layer of `width` × `height` whose top-left
    /// quarter is opaque green, written as a PNG (RGBA) at `path`.
    fn write_layer(path: &Path, width: u32, height: u32) {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let alpha = if x < width / 2 && y < height / 2 {
                    255
                } else {
                    0
                };
                rgba.extend([0, 255, 0, alpha]);
            }
        }
        std::fs::write(path, rgba_png(width, height, &rgba)).unwrap();
    }

    /// `rgba` (`width` × `height`, rows packed) as a PNG file with its alpha,
    /// not compressed: no crate here writes one (`encode_png` drops the
    /// alpha).
    fn rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
        fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let start = png.len();
            png.extend_from_slice(kind);
            png.extend_from_slice(data);
            let mut crc = u32::MAX;
            for &byte in &png[start..] {
                crc ^= u32::from(byte);
                for _ in 0..8 {
                    crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
                }
            }
            png.extend_from_slice(&(!crc).to_be_bytes());
        }
        // Each row after its filter byte (0: none).
        let mut rows = Vec::new();
        for row in rgba.chunks_exact(width as usize * 4) {
            rows.push(0);
            rows.extend_from_slice(row);
        }
        // A zlib stream of stored blocks, then its Adler-32.
        let mut zlib = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = rows.chunks(65_535).collect();
        for (i, block) in blocks.iter().enumerate() {
            let length = block.len() as u16;
            zlib.push(u8::from(i + 1 == blocks.len()));
            zlib.extend_from_slice(&length.to_le_bytes());
            zlib.extend_from_slice(&(!length).to_le_bytes());
            zlib.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in &rows {
            a = (a + u32::from(byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());

        let mut png = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
        let mut header = Vec::new();
        header.extend_from_slice(&width.to_be_bytes());
        header.extend_from_slice(&height.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut png, b"IHDR", &header);
        chunk(&mut png, b"IDAT", &zlib);
        chunk(&mut png, b"IEND", &[]);
        png
    }

    fn text_overlay() -> Overlay {
        Overlay {
            content: OverlayContent::GameDate,
            x: 0.5,
            y: 0.5,
            width: 0.5,
            opacity: 1.0,
        }
    }

    #[test]
    fn a_neutral_state_exports_the_same_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        // An odd size: nothing of a PNG needs an even one.
        let image = write_pattern(&png, 201, 119);
        let original = std::fs::read(&png).unwrap();

        let copy = export_edited_image(&png, &state(201, 119), None, "edited").unwrap();
        assert_eq!(copy, dir.path().join("x (edited).png"));
        assert_eq!(read(&copy), image);
        // The screenshot stays, untouched, and no `.part` is left.
        assert_eq!(std::fs::read(&png).unwrap(), original);
        assert_eq!(files_in(dir.path()), ["x (edited).png", "x.png"]);
    }

    #[test]
    fn the_stamp_must_be_the_size_of_the_screenshot() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_pattern(&png, 64, 48);
        assert!(matches!(
            export_edited_image(&png, &state(48, 64), None, "edited"),
            Err(EditError::Invalid(_))
        ));
        assert_eq!(files_in(dir.path()), ["x.png"]);
    }

    #[test]
    fn a_crop_keeps_its_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        let image = write_pattern(&png, 200, 120);
        let mut edit = state(200, 120);
        edit.crop = Some(rect(31, 17, 101, 55));
        assert_eq!(image_output_size(&edit).unwrap(), (101, 55));
        let copy = export_edited_image(&png, &edit, None, "edited").unwrap();
        assert_eq!(read(&copy), part(&image, rect(31, 17, 101, 55)));

        // A crop that goes out of the screenshot is brought inside.
        edit.crop = Some(rect(150, 100, 500, 500));
        assert_eq!(image_output_size(&edit).unwrap(), (50, 20));
        let copy = export_edited_image(&png, &edit, None, "edited").unwrap();
        assert_eq!(read(&copy), part(&image, rect(150, 100, 50, 20)));
    }

    /// Review Focus 5: a capture enlarged ×4 comes back to the size of its
    /// screen, whatever the parity of that size.
    #[test]
    fn quarter_of_a_x4_capture_is_its_screen_size() {
        let mut edit = state(13_760, 5_760);
        edit.scale = ImageScale::Quarter;
        assert_eq!(image_output_size(&edit).unwrap(), (3_440, 1_440));
        for (scale, size) in [
            (ImageScale::Original, (13_760, 5_760)),
            (ImageScale::Half, (6_880, 2_880)),
            (ImageScale::Third, (4_587, 1_920)),
        ] {
            edit.scale = scale;
            assert_eq!(image_output_size(&edit).unwrap(), size, "{scale:?}");
        }

        // A real one, of an odd screen size: 101 × 61, enlarged ×4.
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_png(&png, 404, 244, [30, 60, 200]);
        let mut edit = state(404, 244);
        edit.scale = ImageScale::Quarter;
        let copy = export_edited_image(&png, &edit, None, "edited").unwrap();
        let image = read(&copy);
        assert_eq!((image.width, image.height), (101, 61));
        for (x, y) in [(0, 0), (50, 30), (100, 60)] {
            let [b, g, r] = at(&image, x, y);
            assert!(
                b.abs_diff(30) <= 2 && g.abs_diff(60) <= 2 && r.abs_diff(200) <= 2,
                "({b}, {g}, {r}) at {x},{y}"
            );
        }

        // The size is the crop's, sized.
        edit.crop = Some(rect(0, 0, 200, 100));
        edit.scale = ImageScale::Half;
        assert_eq!(image_output_size(&edit).unwrap(), (100, 50));
        let copy = export_edited_image(&png, &edit, None, "edited").unwrap();
        let image = read(&copy);
        assert_eq!((image.width, image.height), (100, 50));
    }

    /// Review Focus 5: an enlarged capture is not doubled beyond 16 384
    /// pixels a side; refused before anything is decoded.
    #[test]
    fn double_beyond_16384_is_refused() {
        let mut edit = state(13_760, 5_760);
        edit.scale = ImageScale::Double;
        assert!(matches!(
            image_output_size(&edit),
            Err(EditError::TooLarge {
                width: 27_520,
                height: 11_520,
                max: 16_384
            })
        ));
        // The largest that is not.
        let mut largest = state(8_192, 8_192);
        largest.scale = ImageScale::Double;
        assert_eq!(image_output_size(&largest).unwrap(), (16_384, 16_384));
        // A WebP has one pixel less a side.
        largest.output = ImageOutput::Webp;
        assert!(matches!(
            image_output_size(&largest),
            Err(EditError::TooLarge { max: 16_383, .. })
        ));
        // A crop makes room.
        edit.crop = Some(rect(0, 0, 8_000, 5_760));
        assert_eq!(image_output_size(&edit).unwrap(), (16_000, 11_520));
        edit.crop = None;

        // The export says the same on the header alone: this file has no
        // picture to decode.
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        let mut bytes = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&13_760u32.to_be_bytes());
        bytes.extend_from_slice(&5_760u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
        std::fs::write(&png, &bytes).unwrap();
        assert!(matches!(
            export_edited_image(&png, &edit, None, "edited"),
            Err(EditError::TooLarge {
                width: 27_520,
                height: 11_520,
                max: 16_384
            })
        ));
        let preview = dir.path().join("preview.jpg");
        assert!(matches!(
            preview_edited_image(&png, &edit, 1280, &preview),
            Err(EditError::TooLarge { .. })
        ));
        assert_eq!(files_in(dir.path()), ["x.png"]);
    }

    #[test]
    fn double_is_twice_the_size_and_keeps_the_colours() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_png(&png, 63, 47, [30, 60, 200]);
        let mut edit = state(63, 47);
        edit.scale = ImageScale::Double;
        assert!(image_filter(&edit).ends_with(&format!(
            "scale=126:94:flags={SCALE_FLAGS},{DOUBLE_SHARPEN},{RGB}"
        )));
        let copy = export_edited_image(&png, &edit, None, "edited").unwrap();
        let image = read(&copy);
        assert_eq!((image.width, image.height), (126, 94));
        for (x, y) in [(0, 0), (63, 47), (125, 93)] {
            let [b, g, r] = at(&image, x, y);
            assert!(
                b.abs_diff(30) <= 2 && g.abs_diff(60) <= 2 && r.abs_diff(200) <= 2,
                "({b}, {g}, {r}) at {x},{y}"
            );
        }
    }

    #[test]
    fn a_blur_zone_changes_only_its_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        let image = write_pattern(&png, 200, 120);
        let zone = rect(41, 30, 64, 47);
        let mut edit = state(200, 120);
        edit.blurs = vec![zone];
        let copy = read(&export_edited_image(&png, &edit, None, "edited").unwrap());

        let pixels = changed(&copy, &image);
        assert!(
            pixels.iter().all(|&(x, y)| {
                (zone.x..zone.x + zone.w).contains(&x) && (zone.y..zone.y + zone.h).contains(&y)
            }),
            "a pixel outside the zone changed"
        );
        // Nearly every pixel of the zone changed, and its squares are gone:
        // two neighbours of the pattern (red 0 and 255) are now alike.
        assert!(pixels.len() > (zone.w * zone.h * 9 / 10) as usize);
        let (left, right) = (at(&copy, 70, 50), at(&copy, 74, 50));
        assert!(left[2].abs_diff(right[2]) < 40, "{left:?} {right:?}");
        assert!((60..200).contains(&left[2]), "{left:?}");

        // Two zones, one of them tiny: each at its place.
        let tiny = rect(150, 90, 3, 2);
        edit.blurs = vec![zone, tiny];
        let both = read(&export_edited_image(&png, &edit, None, "edited").unwrap());
        assert_eq!(part(&both, zone), part(&copy, zone));
        let pixels = changed(&both, &copy);
        assert!(!pixels.is_empty());
        assert!(
            pixels.iter().all(|&(x, y)| {
                (tiny.x..tiny.x + tiny.w).contains(&x) && (tiny.y..tiny.y + tiny.h).contains(&y)
            }),
            "{pixels:?}"
        );
    }

    #[test]
    fn blur_zones_are_clipped_to_the_crop() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_pattern(&png, 200, 120);
        let crop = rect(50, 20, 100, 80);
        let mut edit = state(200, 120);
        edit.crop = Some(crop);
        let plain = read(&export_edited_image(&png, &edit, None, "edited").unwrap());

        // A zone (in pixels of the screenshot) over the top-left corner of
        // the crop, one wholly outside it, one out of the screenshot.
        edit.blurs = vec![
            rect(20, 10, 60, 40),
            rect(0, 0, 40, 15),
            rect(500, 500, 10, 10),
        ];
        assert_eq!(image_output_size(&edit).unwrap(), (100, 80));
        let blurred = read(&export_edited_image(&png, &edit, None, "edited").unwrap());
        assert_eq!((blurred.width, blurred.height), (100, 80));
        let pixels = changed(&blurred, &plain);
        // What is left of the first zone: 30 × 30 at the corner of the copy.
        assert!(pixels.len() > 30 * 30 * 9 / 10, "{}", pixels.len());
        assert!(pixels.iter().all(|&(x, y)| x < 30 && y < 30));
        // In the graph too: one zone, at the corner.
        let filter = image_filter(&edit);
        assert_eq!(filter.matches("avgblur").count(), 2, "{filter}");
        assert!(filter.contains("crop=30:30:0:0,"), "{filter}");
        assert!(filter.contains("overlay=0:0:"), "{filter}");
    }

    #[test]
    fn seventeen_blur_zones_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_pattern(&png, 200, 120);
        let mut edit = state(200, 120);
        edit.blurs = (0..17).map(|i| rect(i * 10, 10, 8, 8)).collect();
        assert!(matches!(edit.validate(), Err(EditError::Invalid(_))));
        assert!(matches!(
            export_edited_image(&png, &edit, None, "edited"),
            Err(EditError::Invalid(_))
        ));
        assert!(matches!(
            preview_edited_image(&png, &edit, 1280, &dir.path().join("preview.jpg")),
            Err(EditError::Invalid(_))
        ));
        assert_eq!(files_in(dir.path()), ["x.png"]);

        // Sixteen are not.
        edit.blurs.pop();
        edit.validate().unwrap();
        let copy = export_edited_image(&png, &edit, None, "edited").unwrap();
        assert_eq!(image_filter(&edit).matches("avgblur").count(), 32);
        assert_eq!((read(&copy).width, read(&copy).height), (200, 120));
    }

    #[test]
    fn the_copy_is_named_edited_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("Game 1.5.png");
        write_pattern(&png, 64, 48);
        let original = std::fs::read(&png).unwrap();
        let edit = state(64, 48);

        let first = export_edited_image(&png, &edit, None, "edited").unwrap();
        assert_eq!(first, dir.path().join("Game 1.5 (edited).png"));
        let first_bytes = std::fs::read(&first).unwrap();
        let second = export_edited_image(&png, &edit, None, "edited").unwrap();
        assert_eq!(second, dir.path().join("Game 1.5 (edited) (2).png"));
        // The word of the language in use; none is the English one.
        let french = export_edited_image(&png, &edit, None, "édité").unwrap();
        assert_eq!(french, dir.path().join("Game 1.5 (édité).png"));
        let third = export_edited_image(&png, &edit, None, "").unwrap();
        assert_eq!(third, dir.path().join("Game 1.5 (edited) (3).png"));
        // The copy of a copy is named after the original.
        let mut of_copy = edit.clone();
        of_copy.output = ImageOutput::Jpeg;
        let jpeg = export_edited_image(&second, &of_copy, None, "edited").unwrap();
        assert_eq!(jpeg, dir.path().join("Game 1.5 (edited).jpg"));

        assert_eq!(std::fs::read(&png).unwrap(), original);
        assert_eq!(std::fs::read(&first).unwrap(), first_bytes);
        assert_eq!(
            files_in(dir.path()),
            [
                "Game 1.5 (edited) (2).png",
                "Game 1.5 (edited) (3).png",
                "Game 1.5 (edited).jpg",
                "Game 1.5 (edited).png",
                "Game 1.5 (édité).png",
                "Game 1.5.png",
            ]
        );
    }

    #[test]
    fn jpeg_and_webp_outputs_decode() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        // B, G, R.
        write_png(&png, 126, 94, [30, 60, 200]);
        let mut edit = state(126, 94);
        // An odd size.
        edit.crop = Some(rect(10, 10, 63, 47));
        for (output, name, probed) in [
            (ImageOutput::Jpeg, "x (edited).jpg", "mjpeg,63,47"),
            (ImageOutput::Webp, "x (edited).webp", "webp,63,47"),
        ] {
            edit.output = output;
            let path = export_edited_image(&png, &edit, None, "edited").unwrap();
            assert_eq!(path, dir.path().join(name));
            assert_eq!(probe(&path), probed);
            let [r, g, b] = mean_rgb(&path);
            assert!(
                (r - 200.0).abs() < 4.0 && (g - 60.0).abs() < 4.0 && (b - 30.0).abs() < 4.0,
                "{output:?}: ({r:.1}, {g:.1}, {b:.1})"
            );
        }
        assert_eq!(
            files_in(dir.path()),
            ["x (edited).jpg", "x (edited).webp", "x.png"]
        );
    }

    #[test]
    fn the_preview_is_at_most_max_width() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_png(&png, 400, 200, [30, 60, 200]);
        let out = dir.path().join("preview.jpg");
        let mut edit = state(400, 200);

        preview_edited_image(&png, &edit, 160, &out).unwrap();
        assert_eq!(probe(&out), "mjpeg,160,80");
        let [r, g, b] = mean_rgb(&out);
        assert!(
            (r - 200.0).abs() < 4.0 && (g - 60.0).abs() < 4.0 && (b - 30.0).abs() < 4.0,
            "({r:.1}, {g:.1}, {b:.1})"
        );
        // A narrower picture keeps its size; the file is replaced.
        preview_edited_image(&png, &edit, 1280, &out).unwrap();
        assert_eq!(probe(&out), "mjpeg,400,200");
        // The size previewed is the one of the copy: crop and scale.
        edit.crop = Some(rect(0, 0, 300, 100));
        edit.scale = ImageScale::Double;
        preview_edited_image(&png, &edit, 1280, &out).unwrap();
        assert_eq!(probe(&out), "mjpeg,600,200");
        preview_edited_image(&png, &edit, 150, &out).unwrap();
        assert_eq!(probe(&out), "mjpeg,150,50");
        // Overlays are not drawn, and need no layer; the look is applied.
        edit.overlays = vec![text_overlay()];
        edit.look.saturation = -1.0;
        preview_edited_image(&png, &edit, 150, &out).unwrap();
        // Saturation −1: grey (the luma of (200, 60, 30) is about 88).
        let [r, g, b] = mean_rgb(&out);
        for c in [r, g, b] {
            assert!((c - 88.0).abs() < 5.0, "({r}, {g}, {b})");
        }
        assert_eq!(files_in(dir.path()), ["preview.jpg", "x.png"]);
    }

    #[test]
    fn a_screenshot_is_decoded_once_for_its_previews() {
        clipper_core::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        let source = write_pattern(&png, 64, 48);
        let slot = KeptSlot::new(None);
        let edit = state(64, 48);
        let pixels = |picture: &frame::Video| picture.data(0).as_ptr();

        let first = preview_source(&slot, &png, &edit).unwrap();
        let kept = pixels(&slot.lock().unwrap().as_ref().unwrap().picture);
        // The picture given is the one kept, not a copy of it.
        assert_eq!(pixels(&first), kept);
        // Through a graph that changes every pixel: the one kept is left as
        // it was, and given again without decoding.
        let mut dark = edit.clone();
        dark.look.exposure = -2.0;
        let spec = graph(&dark, false, None);
        let filtered = render(first, &spec, None, (64, 48)).unwrap();
        assert_ne!(
            filtered.data(0)[..3],
            [source.data[2], source.data[1], source.data[0]]
        );
        let again = preview_source(&slot, &png, &edit).unwrap();
        assert_eq!(pixels(&again), kept);
        assert_eq!(
            again.data(0)[..3],
            [source.data[2], source.data[1], source.data[0]]
        );
        drop(again);

        // An edit made on another size is refused, kept or not.
        assert!(matches!(
            preview_source(&slot, &png, &state(32, 48)),
            Err(EditError::Invalid(_))
        ));

        // The file written again: decoded again, and that one is kept.
        let other = dir.path().join("y.png");
        write_pattern(&other, 32, 16);
        std::fs::copy(&other, &png).unwrap();
        let changed = preview_source(&slot, &png, &state(32, 16)).unwrap();
        assert_eq!((changed.width(), changed.height()), (32, 16));
        let key = slot.lock().unwrap().as_ref().unwrap().key.clone();
        assert_eq!(key, FileKey::of(&png).unwrap());

        // Another file takes its place; a file that is gone keeps nothing.
        preview_source(&slot, &other, &state(32, 16)).unwrap();
        assert_eq!(slot.lock().unwrap().as_ref().unwrap().key.path, other);
        std::fs::remove_file(&other).unwrap();
        assert!(preview_source(&slot, &other, &state(32, 16)).is_err());
        std::fs::remove_file(&png).unwrap();
        assert!(preview_source(&slot, &png, &state(32, 16)).is_err());
    }

    #[test]
    fn the_previews_of_one_screenshot_are_the_same_whatever_came_between() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_pattern(&png, 320, 180);
        let plain = state(320, 180);
        let mut edited = plain.clone();
        edited.crop = Some(rect(40, 20, 160, 90));
        edited.look.contrast = 0.6;
        edited.blurs = vec![rect(60, 30, 64, 32)];
        let preview = |edit: &ImageEditState, name: &str| {
            let out = dir.path().join(name);
            preview_edited_image(&png, edit, 1280, &out).unwrap();
            std::fs::read(out).unwrap()
        };
        let first = preview(&plain, "a.jpg");
        let other = preview(&edited, "b.jpg");
        assert_ne!(first, other);
        assert_eq!(preview(&plain, "c.jpg"), first);
        assert_eq!(preview(&edited, "d.jpg"), other);
        // Forgotten: decoded again, the same picture.
        forget_preview_source(&png);
        assert_eq!(preview(&plain, "e.jpg"), first);
    }

    #[test]
    fn a_look_changes_the_colours_of_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_png(&png, 64, 48, [30, 60, 200]);
        let mut edit = state(64, 48);
        edit.look.saturation = -1.0;
        let copy = read(&export_edited_image(&png, &edit, None, "edited").unwrap());
        assert_eq!((copy.width, copy.height), (64, 48));
        // No colour left anywhere: grey, the luma of (200, 60, 30).
        for (x, y) in [(0, 0), (32, 24), (63, 47)] {
            let [b, g, r] = at(&copy, x, y);
            for c in [b, g, r] {
                assert!(c.abs_diff(88) <= 3, "({b}, {g}, {r}) at {x},{y}");
            }
        }
    }

    /// The saturation slider on real pixels: −1 is grey (the luma of
    /// Rec. 709, as the CSS preview's `saturate(0)`), −0.5 halfway there,
    /// +0.5 more colour: the chroma follows 1 + s, on every colour.
    #[test]
    fn saturation_goes_linearly_to_grey() {
        let dir = tempfile::tempdir().unwrap();
        for rgb in [
            [200u8, 60, 30],
            [30, 200, 60],
            [60, 30, 200],
            [160, 144, 128],
        ] {
            let [r, g, b] = rgb.map(f64::from);
            let png = dir.path().join(format!("{r}-{g}-{b}.png"));
            write_png(&png, 16, 16, [rgb[2], rgb[1], rgb[0]]);
            let grey = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            for s in [-1.0, -0.5, 0.5] {
                let mut edit = state(16, 16);
                edit.look.saturation = s;
                let path = export_edited_image(&png, &edit, None, "edited").unwrap();
                let [ob, og, or] = at(&read(&path), 8, 8).map(f64::from);
                std::fs::remove_file(&path).unwrap();
                let want = [r, g, b].map(|c| (grey + (1.0 + s) * (c - grey)).clamp(0.0, 255.0));
                for (got, wanted) in [or, og, ob].into_iter().zip(want) {
                    assert!(
                        (got - wanted).abs() <= 3.0,
                        "{rgb:?} at {s}: ({or}, {og}, {ob}), want {want:?}"
                    );
                }
            }
        }
    }

    /// Every slider moved, on a screenshot: FFmpeg takes each filter of the
    /// look from and to the RGB of the graph, at every size.
    #[test]
    fn a_look_with_every_slider_runs() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        write_pattern(&png, 201, 119);
        let mut edit = state(201, 119);
        edit.look = LookValues {
            exposure: 0.25,
            contrast: 0.2,
            saturation: -0.1,
            vibrance: 0.3,
            temperature: 5500.0,
            sharpness: 0.3,
            vignette: 0.35,
            grain: 0.15,
        };
        edit.blurs = vec![rect(10, 10, 50, 50)];
        for (scale, size) in [
            (ImageScale::Original, (201, 119)),
            (ImageScale::Third, (67, 40)),
            (ImageScale::Double, (402, 238)),
        ] {
            edit.scale = scale;
            let copy = read(&export_edited_image(&png, &edit, None, "edited").unwrap());
            assert_eq!((copy.width, copy.height), size, "{scale:?}");
        }
    }

    /// Sizing keeps every colour sample: beside a sharp edge between two
    /// saturated colours, each stays itself.
    #[test]
    fn sizing_keeps_saturated_edges() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        let (width, height) = (160u32, 80u32);
        let mut data = Vec::new();
        for _ in 0..height {
            for x in 0..width {
                // Red on the left, blue on the right (B, G, R, A).
                data.extend(if x < width / 2 {
                    [0, 0, 255, 255]
                } else {
                    [255, 0, 0, 255]
                });
            }
        }
        let image = BgraImage {
            width,
            height,
            data,
        };
        std::fs::write(&png, encode_png(&image).unwrap()).unwrap();
        let mut edit = state(width, height);
        for (scale, edge) in [(ImageScale::Half, 40), (ImageScale::Double, 160)] {
            edit.scale = scale;
            let copy = read(&export_edited_image(&png, &edit, None, "edited").unwrap());
            let (red, blue) = (at(&copy, edge - 4, 20), at(&copy, edge + 3, 20));
            assert!(
                red[2] >= 245 && red[0] <= 10 && red[1] <= 10,
                "{scale:?}: {red:?}"
            );
            assert!(
                blue[0] >= 245 && blue[2] <= 10 && blue[1] <= 10,
                "{scale:?}: {blue:?}"
            );
        }
    }

    /// Review Focus 1: the layer is drawn over the copy at its size, after
    /// the look; a layer of another size, or none, is refused, never
    /// stretched.
    #[test]
    fn the_overlay_layer_is_drawn_or_refused() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path().join("shots");
        std::fs::create_dir(&shots).unwrap();
        let png = shots.join("x.png");
        write_png(&png, 200, 120, [30, 60, 200]);
        let layer = dir.path().join("layer.png");
        let mut edit = state(200, 120);
        edit.crop = Some(rect(0, 0, 100, 60));
        edit.look.saturation = -1.0;
        edit.overlays = vec![text_overlay()];

        // Drawn for the whole screenshot: stale now that it is cropped.
        write_layer(&layer, 200, 120);
        assert!(matches!(
            export_edited_image(&png, &edit, Some(&layer), "edited"),
            Err(EditError::OverlaySize {
                layer_width: 200,
                layer_height: 120,
                width: 100,
                height: 60
            })
        ));
        assert!(matches!(
            export_edited_image(&png, &edit, None, "edited"),
            Err(EditError::OverlayMissing {
                width: 100,
                height: 60
            })
        ));
        assert_eq!(files_in(&shots), ["x.png"]);

        write_layer(&layer, 100, 60);
        let copy = read(&export_edited_image(&png, &edit, Some(&layer), "edited").unwrap());
        assert_eq!((copy.width, copy.height), (100, 60));
        // Green where the layer is opaque (the look came before it: it took
        // none of that green), the colours of the look elsewhere; the copy
        // is opaque.
        assert_eq!(at(&copy, 10, 10), [0, 255, 0]);
        let [b, g, r] = at(&copy, 80, 40);
        assert!(r < 170 && g > 68 && b > 45, "({b}, {g}, {r})");
        assert!(copy.data.as_chunks::<4>().0.iter().all(|p| p[3] == 255));

        // Twice as large, so is the layer to give.
        edit.scale = ImageScale::Double;
        assert!(matches!(
            export_edited_image(&png, &edit, Some(&layer), "edited"),
            Err(EditError::OverlaySize {
                width: 200,
                height: 120,
                ..
            })
        ));
        // Without overlays, a layer left from before is not drawn.
        edit.overlays.clear();
        let copy = read(&export_edited_image(&png, &edit, Some(&layer), "edited").unwrap());
        let [b, g, r] = at(&copy, 10, 10);
        assert!(r < 170 && g > 68 && g < 120 && b > 45, "({b}, {g}, {r})");
    }

    #[test]
    fn the_blur_is_never_under_8_pixels_of_the_copy() {
        // In pixels of the screenshot: an eighth of the zone, 8 at least.
        assert_eq!(blur_radius(40, 40, ImageScale::Original), 8);
        assert_eq!(blur_radius(800, 400, ImageScale::Original), 50);
        // A copy smaller than the screenshot: 8 pixels of the copy at least
        // (a small zone of a ×4 capture copied at a quarter stays unreadable).
        assert_eq!(blur_radius(40, 40, ImageScale::Half), 16);
        assert_eq!(blur_radius(40, 40, ImageScale::Third), 24);
        assert_eq!(blur_radius(40, 40, ImageScale::Quarter), 32);
        assert_eq!(blur_radius(800, 400, ImageScale::Half), 50);
        // Enlarged: already more than 8 pixels of the copy.
        assert_eq!(blur_radius(40, 40, ImageScale::Double), 8);
        // Never beyond what `avgblur` takes.
        assert_eq!(blur_radius(20_000, 20_000, ImageScale::Quarter), 1024);

        // A zone smaller than its radius runs, and is blurred.
        let temp = tempfile::tempdir().unwrap();
        let png = temp.path().join("shot.png");
        write_pattern(&png, 160, 160);
        let mut edit = state(160, 160);
        edit.scale = ImageScale::Quarter;
        edit.blurs = vec![rect(40, 40, 40, 40)];
        let copy = read(&export_edited_image(&png, &edit, None, "edited").unwrap());
        assert_eq!((copy.width, copy.height), (40, 40));
        let mut plain = state(160, 160);
        plain.scale = ImageScale::Quarter;
        let unblurred = read(&export_edited_image(&png, &plain, None, "edited").unwrap());
        assert!(!changed(&copy, &unblurred).is_empty());
    }

    #[test]
    fn the_graph_comes_in_order() {
        assert_eq!(image_filter(&state(200, 120)), "[in]format=rgb24");

        let mut edit = state(200, 120);
        edit.crop = Some(rect(50, 20, 100, 80));
        edit.blurs = vec![rect(60, 30, 16, 24), rect(0, 0, 200, 120)];
        edit.scale = ImageScale::Half;
        edit.look.saturation = -1.0;
        edit.overlays = vec![text_overlay()];
        let look = look_filter(&edit.look).unwrap();
        assert_eq!(
            image_filter(&edit),
            format!(
                "[in]crop=100:80:50:20,\
                 split=2[blur0_under][blur0_zone];\
                 [blur0_zone]crop=16:24:10:10,format=gbrp,avgblur=sizeX=16,avgblur=sizeX=16[blur0_over];\
                 [blur0_under][blur0_over]overlay=10:10:format=rgb,\
                 split=2[blur1_under][blur1_zone];\
                 [blur1_zone]crop=100:80:0:0,format=gbrp,avgblur=sizeX=16,avgblur=sizeX=16[blur1_over];\
                 [blur1_under][blur1_over]overlay=0:0:format=rgb,\
                 scale=50:40:flags={SCALE_FLAGS},{REDUCE_SHARPEN},\
                 {LOOK_INPUT},{look},format=rgb24\
                 [ovl_under];[ovl_under][{OVERLAY_INPUT}]overlay=0:0:format=rgb,format=rgb24"
            )
        );
    }

    /// A reduced copy (an enlarged capture brought back to the screen's
    /// size) gets a light sharpening after the Lanczos; Original and a crop
    /// alone are left as they are, ×2 keeps its own.
    #[test]
    fn a_reduced_copy_is_lightly_sharpened() {
        for scale in [ImageScale::Half, ImageScale::Third, ImageScale::Quarter] {
            let mut edit = state(240, 120);
            edit.scale = scale;
            let spec = image_filter(&edit);
            assert!(
                spec.ends_with(&format!(
                    "flags={SCALE_FLAGS},{REDUCE_SHARPEN},format=rgb24"
                )),
                "{scale:?}: {spec}"
            );
        }
        let mut edit = state(240, 120);
        edit.crop = Some(rect(0, 0, 120, 60));
        assert!(!image_filter(&edit).contains("cas="));
        edit.scale = ImageScale::Double;
        let spec = image_filter(&edit);
        assert!(
            spec.contains(DOUBLE_SHARPEN) && !spec.contains(REDUCE_SHARPEN),
            "{spec}"
        );
    }

    #[test]
    fn an_edit_that_cannot_be_carried_out_is_refused() {
        state(200, 120).validate().unwrap();
        let refused = |change: fn(&mut ImageEditState)| {
            let mut edit = state(200, 120);
            change(&mut edit);
            matches!(edit.validate(), Err(EditError::Invalid(_)))
        };
        assert!(refused(|edit| edit.version = 2));
        assert!(refused(|edit| edit.source.width = 0));
        assert!(refused(|edit| edit.crop = Some(rect(0, 0, 0, 10))));
        assert!(refused(|edit| edit.look.exposure = 3.0));
        assert!(refused(|edit| edit.look.grain = f64::NAN));
        assert!(refused(|edit| {
            edit.overlays = vec![text_overlay(); MAX_OVERLAYS + 1]
        }));
        assert!(refused(|edit| {
            edit.overlays = vec![Overlay {
                opacity: 2.0,
                ..text_overlay()
            }]
        }));
    }

    #[test]
    fn json_round_trip_and_field_names() {
        let mut edit = state(200, 120);
        edit.crop = Some(rect(1, 2, 3, 4));
        edit.blurs = vec![rect(5, 6, 7, 8)];
        edit.look_name = Some("Vivid".into());
        edit.scale = ImageScale::Quarter;
        edit.output = ImageOutput::Webp;
        let json = serde_json::to_value(&edit).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(
            json["source"],
            serde_json::json!({ "bytes": 0, "mtime_ms": 0, "width": 200, "height": 120 })
        );
        assert_eq!(
            json["crop"],
            serde_json::json!({ "x": 1, "y": 2, "w": 3, "h": 4 })
        );
        assert_eq!(json["blurs"][0]["w"], 7);
        assert_eq!(json["look_name"], "Vivid");
        assert_eq!(json["scale"], "quarter");
        assert_eq!(json["output"], "webp");
        assert_eq!(
            serde_json::from_value::<ImageEditState>(json).unwrap(),
            edit
        );
        assert_eq!(
            serde_json::to_string(&[
                ImageScale::Original,
                ImageScale::Half,
                ImageScale::Third,
                ImageScale::Quarter,
                ImageScale::Double
            ])
            .unwrap(),
            r#"["original","half","third","quarter","double"]"#
        );
        assert_eq!(
            serde_json::to_string(&[ImageOutput::Png, ImageOutput::Jpeg, ImageOutput::Webp])
                .unwrap(),
            r#"["png","jpeg","webp"]"#
        );
        // Only the version and the stamp are needed.
        let bare: ImageEditState = serde_json::from_str(
            r#"{"version":1,"source":{"bytes":0,"mtime_ms":0,"width":200,"height":120}}"#,
        )
        .unwrap();
        assert_eq!(bare, state(200, 120));
    }
}
