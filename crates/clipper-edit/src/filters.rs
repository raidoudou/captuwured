//! FFmpeg filter graphs of the precise export and of the preview proxy. Every
//! size handed to the encoder is even, and every crop stays inside the image.

use crate::look::{LOOK_INPUT, number};
use crate::model::{Format, Rect};
use crate::plan::GIF_FPS;

/// Size of the vertical formats.
pub const VERTICAL_WIDTH: u32 = 1080;
pub const VERTICAL_HEIGHT: u32 = 1920;

/// Widest preview proxy.
pub const PROXY_MAX_WIDTH: u32 = 1280;

/// `n` rounded down to an even number.
pub fn even(n: u32) -> u32 {
    n & !1
}

/// Background of the blurred vertical layout `out_w` × `out_h`: the image
/// filling a quarter of it (270 × 480 for 1080 × 1920), blurred (`avgblur`
/// twice, radius 10 at that size: the LGPL match of `boxblur=10:2`), enlarged
/// to the whole; over it, the image `out_w` wide, centred vertically.
fn vertical_blur(out_w: u32, out_h: u32) -> String {
    let (bg_w, bg_h) = (even(out_w / 4).max(2), even(out_h / 4).max(2));
    let radius = ((f64::from(bg_w) * 10.0 / 270.0).round() as u32).max(1);
    format!(
        "split=2[bg][fg];[bg]scale={bg_w}:{bg_h}:force_original_aspect_ratio=increase,crop={bg_w}:{bg_h},avgblur=sizeX={radius},avgblur=sizeX={radius},scale={out_w}:{out_h},setsar=1[b];[fg]scale={out_w}:-2,setsar=1[f];[b][f]overlay=0:(H-h)/2,format=nv12"
    )
}

const TAIL: &str = "setsar=1,format=nv12";

/// Video filter turning a `width` × `height` source image into the NV12 image
/// of the export, for `format`; a vertical one is 1080 × 1920.
pub fn video_filter(format: &Format, width: u32, height: u32) -> String {
    video_filter_to(format, width, height, (VERTICAL_WIDTH, VERTICAL_HEIGHT))
}

/// [`video_filter`], a vertical image being `vertical` (`(width, height)`,
/// made even) instead of 1080 × 1920: a user preset's.
pub fn video_filter_to(format: &Format, width: u32, height: u32, vertical: (u32, u32)) -> String {
    let (out_w, out_h) = (even(vertical.0).max(2), even(vertical.1).max(2));
    match *format {
        Format::Original { crop } => {
            let full = Rect {
                x: 0,
                y: 0,
                w: width,
                h: height,
            };
            let area = fit_crop(crop.unwrap_or(full), width, height);
            if area == full {
                TAIL.to_string()
            } else {
                format!("{},{TAIL}", crop_filter(area))
            }
        }
        Format::VerticalCrop { center_x } => {
            let area = vertical_frame(center_x, width, height);
            format!("{},scale={out_w}:{out_h},{TAIL}", crop_filter(area))
        }
        Format::VerticalBlur => vertical_blur(out_w, out_h),
    }
}

/// The filter of a vertical frame that moves, `vertical` as in
/// [`video_filter_to`]: each picture comes already cut (`ExportPlan::moves`).
pub fn moving_filter(vertical: (u32, u32)) -> String {
    let (out_w, out_h) = (even(vertical.0).max(2), even(vertical.1).max(2));
    format!("scale={out_w}:{out_h},{TAIL}")
}

/// `filter` (one of [`video_filter_to`]'s) giving `width` × `height`
/// pictures: a scale goes before its SAR and pixel-format tail. Nothing
/// changes when its pictures already have that size (`from`).
pub fn scaled_to(filter: &str, from: (u32, u32), width: u32, height: u32) -> String {
    if from == (width, height) {
        return filter.to_string();
    }
    scaled(filter, &format!("scale={width}:{height}"))
}

/// [`scaled_to`] with the Lanczos scaler, as a GIF is sized: for a GIF whose
/// pictures get a look or a fade, which they get at the size of the GIF.
pub fn lanczos_scaled_to(filter: &str, from: (u32, u32), width: u32, height: u32) -> String {
    if from == (width, height) {
        return filter.to_string();
    }
    scaled(filter, &format!("scale={width}:{height}:flags=lanczos"))
}

/// `filter` with `scale` before its SAR and pixel-format tail.
fn scaled(filter: &str, scale: &str) -> String {
    match filter.strip_suffix(TAIL) {
        Some(head) => format!("{head}{scale},{TAIL}"),
        None => format!("{filter},{scale},{TAIL}"),
    }
}

/// What goes before the fades: the `fade` filter takes the black of a YUV
/// picture for the one of the limited range, whatever its range is, so a
/// full-range picture is first made limited (its black would be a dark
/// grey), after a look too (FFmpeg chooses what its last filter gives).
/// Nothing is converted when the pictures are limited already, or RGB.
pub const FADE_INPUT: &str = "format=color_ranges=tv";

/// What an export does to its pictures once they have their size: a look
/// and fades from and to black.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Finish<'a> {
    /// The filters of the look ([`crate::look_filter`]); `None`: neutral.
    pub look: Option<&'a str>,
    /// Length of the fade from black at the start, in ms; 0: none.
    pub fade_in_ms: u32,
    /// Length of the fade to black at the end, in ms; 0: none.
    pub fade_out_ms: u32,
    /// Length of the copy, in ms: where the fade to black ends.
    pub duration_ms: u64,
    /// Frame rate of the copy, `(numerator, denominator)`: the fade to
    /// black ends on its last picture.
    pub fps: (i32, i32),
}

impl Finish<'_> {
    /// Whether the pictures are changed at all.
    pub fn changes(&self) -> bool {
        self.look.is_some() || self.fade_in_ms > 0 || self.fade_out_ms > 0
    }

    /// The filters: the look (in float RGB, see [`LOOK_INPUT`]), then the
    /// fades (see [`FADE_INPUT`]). Their times are those of the copy (the graph counts its
    /// pictures in slots of the copy); a fade is never longer than the copy.
    fn chain(&self) -> Option<String> {
        let seconds = |ms: u64| number(ms as f64 / 1000.0);
        let mut chain = Vec::new();
        if let Some(look) = self.look {
            chain.push(format!("{LOOK_INPUT},{look}"));
        }
        let fade_in = u64::from(self.fade_in_ms).min(self.duration_ms);
        let fade_out = u64::from(self.fade_out_ms).min(self.duration_ms);
        if fade_in > 0 || fade_out > 0 {
            chain.push(FADE_INPUT.to_string());
        }
        if fade_in > 0 {
            chain.push(format!("fade=t=in:st=0:d={}", seconds(fade_in)));
        }
        if fade_out > 0 {
            chain.push(self.fade_out(fade_out));
        }
        (!chain.is_empty()).then(|| chain.join(","))
    }
}

impl Finish<'_> {
    /// The fade to black of `fade_ms`, which ends in black on the last
    /// picture of the copy. `fade` counts in whole pictures: it starts on
    /// the picture nearest to its start and lasts its length rounded to
    /// pictures, the last of which is the first black one. Its start is
    /// therefore the time of the picture that many pictures before the
    /// last one of the copy (not the length of the copy less the fade: the
    /// last picture would be a step or two short of black). A fade as long
    /// as the copy or longer starts at once, and is as long as what
    /// separates the first picture from the last.
    fn fade_out(&self, fade_ms: u64) -> String {
        let (num, den) = self.fps;
        if num <= 0 || den <= 0 {
            // No rate known: the fade ends with the copy.
            return format!(
                "fade=t=out:st={}:d={}",
                number((self.duration_ms - fade_ms) as f64 / 1000.0),
                number(fade_ms as f64 / 1000.0)
            );
        }
        let (num, den) = (num as u128, den as u128 * 1000);
        // Pictures of the copy and of the fade, both rounded as FFmpeg
        // does (a half goes up), one at least.
        let pictures = ((u128::from(self.duration_ms) * num + den / 2) / den).max(1);
        let fading = ((u128::from(fade_ms) * num + den / 2) / den).max(1);
        let fps = f64::from(self.fps.0) / f64::from(self.fps.1);
        if fading + 1 > pictures {
            let length = (pictures - 1).max(1) as f64 / fps;
            return format!("fade=t=out:st=0:d={}", number(length));
        }
        let start = (pictures - 1 - fading) as f64 / fps;
        format!(
            "fade=t=out:st={}:d={}",
            number(start),
            number(fade_ms as f64 / 1000.0)
        )
    }
}

/// `filter` (one of [`video_filter_to`]'s, scaled or not) with the look and
/// the fades of `finish`: after everything that gives the pictures their
/// size, before the SAR and pixel-format tail.
pub fn finished(filter: &str, finish: &Finish) -> String {
    let Some(chain) = finish.chain() else {
        return filter.to_string();
    };
    for tail in [TAIL, "format=nv12"] {
        if let Some(head) = filter.strip_suffix(tail) {
            return format!("{head}{chain},{tail}");
        }
    }
    if filter.is_empty() {
        chain
    } else {
        format!("{filter},{chain}")
    }
}

/// Video filter of the preview proxy: at most [`PROXY_MAX_WIDTH`] wide.
pub fn proxy_filter(width: u32) -> String {
    if width > PROXY_MAX_WIDTH {
        format!("scale={PROXY_MAX_WIDTH}:-2,{TAIL}")
    } else {
        TAIL.to_string()
    }
}

/// Name of the input of an [`overlaid`] graph that takes the overlay layer
/// (one transparent picture of the size of the copy, drawn by the page).
pub const OVERLAY_INPUT: &str = "ovl";

/// The pictures of `chain` (its first filter takes the pictures of the
/// clip, `in`) with the overlay layer drawn over them: a still picture,
/// kept over every one (`overlay` repeats the last picture of its second
/// input). The output of the overlay is left open.
fn over(chain: &str) -> String {
    let chain = chain.strip_suffix(',').unwrap_or(chain);
    let overlay = "overlay=0:0:format=auto";
    if chain.is_empty() {
        format!("[in][{OVERLAY_INPUT}]{overlay}")
    } else {
        format!("[in]{chain}[ovl_under];[ovl_under][{OVERLAY_INPUT}]{overlay}")
    }
}

/// `filter` (one of [`finished`]'s) with its fades taken out, and its fades
/// ([`FADE_INPUT`] and the `fade` filters, which [`finished`] puts last
/// before the tail), if any.
fn without_fades(filter: &str) -> (String, Option<String>) {
    let Some(at) = filter.rfind(FADE_INPUT) else {
        return (filter.to_string(), None);
    };
    let before = &filter[..at];
    let before = before.strip_suffix(',').unwrap_or(before);
    let rest = &filter[at..];
    for tail in [TAIL, "format=nv12"] {
        if let Some(fades) = rest.strip_suffix(tail) {
            let fades = fades.strip_suffix(',').unwrap_or(fades);
            let sep = if before.is_empty() { "" } else { "," };
            return (format!("{before}{sep}{tail}"), Some(fades.to_string()));
        }
    }
    (before.to_string(), Some(rest.to_string()))
}

/// `filter` (one of the plan, [`finished`]: at the size of the copy, with
/// its look and fades) with the overlay layer drawn over its pictures, after
/// the look and before the fades (the layer fades to and from black with
/// the picture) and the SAR and pixel-format tail. The layer enters by a
/// second input, [`OVERLAY_INPUT`].
pub fn overlaid(filter: &str) -> String {
    let (filter, fades) = without_fades(filter);
    let fades = fades.map(|fades| format!(",{fades}")).unwrap_or_default();
    for tail in [TAIL, "format=nv12"] {
        if let Some(head) = filter.strip_suffix(tail) {
            return format!("{}{fades},{tail}", over(head));
        }
    }
    format!("{}{fades}", over(&filter))
}

/// What goes before the fades of a GIF once its overlay layer is drawn: its
/// pictures are RGB with an alpha channel there, and a fade to black on
/// packed RGBA fades the alpha too (the GIF would end transparent, not
/// black). Opaque RGB has no range to set, its black is 0.
const GIF_FADE_INPUT: &str = "format=rgb24";

/// The pictures of a GIF (see [`gif_pictures`]) with the overlay layer drawn
/// over them once they have the rate and the size of the GIF, then the
/// fades of `base`: the layer fades to and from black with the picture.
fn gif_overlaid(base: &str, width: u32, height: u32, fps: (i32, i32)) -> String {
    let (base, fades) = without_fades(base);
    let pictures = over(&gif_pictures(&base, width, height, fps));
    match fades {
        Some(fades) => {
            let fades = fades.strip_prefix(FADE_INPUT).unwrap_or(&fades);
            format!("{pictures},{GIF_FADE_INPUT}{fades}")
        }
        None => pictures,
    }
}

/// Name of the input of [`gif_filter_at`] that takes the palette.
pub const GIF_PALETTE_INPUT: &str = "pal";

/// What both passes of a GIF do to the pictures of the plan: `base` (its
/// video filter) without its NV12 end, then the rate and the size. The two
/// passes must see the very same pictures: the palette of the first is the
/// one of the pictures of the second.
fn gif_pictures(base: &str, width: u32, height: u32, fps: (i32, i32)) -> String {
    // One scaler does the size and the RGB: no NV12 in between.
    let head = base.strip_suffix("format=nv12").unwrap_or(base);
    let head = head.strip_suffix(',').unwrap_or(head);
    let sep = if head.is_empty() { "" } else { "," };
    let rate = match fps {
        (num, 1) => num.to_string(),
        (num, den) => format!("{num}/{den}"),
    };
    format!("{head}{sep}fps={rate},scale={width}:{height}:flags=lanczos")
}

/// First pass of an animated GIF, `width` × `height`, 15 pictures per
/// second: see [`gif_palette_filter_at`].
pub fn gif_palette_filter(base: &str, width: u32, height: u32) -> String {
    gif_palette_filter_at(base, width, height, (GIF_FPS, 1))
}

/// First pass of an animated GIF at `fps` pictures per second
/// (`(numerator, denominator)`: the rate of a clip slower than a GIF): the
/// pictures of the GIF go through `palettegen`, which counts their colours
/// and keeps none of them. One picture comes out, after the last one: the
/// 256 colours of the whole GIF (16 × 16).
pub fn gif_palette_filter_at(base: &str, width: u32, height: u32, fps: (i32, i32)) -> String {
    gif_palette_filter_over(base, width, height, fps, false)
}

/// [`gif_palette_filter_at`], the overlay layer drawn over the pictures
/// once they have the rate and the size of the GIF when `overlay` (see
/// [`overlaid`]): the palette has its colours. The fades of `base` then go
/// after the layer, which fades with the picture.
pub fn gif_palette_filter_over(
    base: &str,
    width: u32,
    height: u32,
    fps: (i32, i32),
    overlay: bool,
) -> String {
    let pictures = if overlay {
        gif_overlaid(base, width, height, fps)
    } else {
        gif_pictures(base, width, height, fps)
    };
    format!("{pictures},palettegen=stats_mode=full")
}

/// Second pass of an animated GIF, `width` × `height`, 15 pictures per
/// second: see [`gif_filter_at`].
pub fn gif_filter(base: &str, width: u32, height: u32) -> String {
    gif_filter_at(base, width, height, (GIF_FPS, 1))
}

/// Second pass of an animated GIF at `fps` pictures per second: the same
/// pictures as in [`gif_palette_filter_at`], drawn with the palette that
/// pass gave (`paletteuse`), which enters the graph by a second input,
/// [`GIF_PALETTE_INPUT`]; the pictures enter by `in`. They come out in
/// `pal8`, one by one: none waits for the ones after it.
pub fn gif_filter_at(base: &str, width: u32, height: u32, fps: (i32, i32)) -> String {
    gif_filter_over(base, width, height, fps, false)
}

/// [`gif_filter_at`], the overlay layer drawn over the pictures as in
/// [`gif_palette_filter_over`] when `overlay`.
pub fn gif_filter_over(
    base: &str,
    width: u32,
    height: u32,
    fps: (i32, i32),
    overlay: bool,
) -> String {
    let pictures = if overlay {
        gif_overlaid(base, width, height, fps)
    } else {
        format!("[in]{}", gif_pictures(base, width, height, fps))
    };
    format!("{pictures}[gif_v];[gif_v][{GIF_PALETTE_INPUT}]paletteuse=dither=bayer:bayer_scale=4")
}

fn crop_filter(area: Rect) -> String {
    format!("crop={}:{}:{}:{}", area.w, area.h, area.x, area.y)
}

/// `crop` brought inside a `width` × `height` image, on even coordinates and
/// sizes (at least 2 × 2).
pub fn fit_crop(crop: Rect, width: u32, height: u32) -> Rect {
    fn axis(pos: u32, size: u32, image: u32) -> (u32, u32) {
        let image = even(image).max(2);
        let pos = even(pos.min(image - 2));
        let size = even(size.min(image - pos)).max(2);
        (pos, size)
    }
    let (x, w) = axis(crop.x, crop.w, width);
    let (y, h) = axis(crop.y, crop.h, height);
    Rect { x, y, w, h }
}

/// The fixed 9:16 frame of [`Format::VerticalCrop`]: the full height, centred
/// on `center_x` (0 to 1) across the width and kept inside the image. On an
/// image narrower than 9:16, the full width, centred vertically.
pub(crate) fn vertical_frame(center_x: f64, width: u32, height: u32) -> Rect {
    let (width, height) = (even(width).max(2), even(height).max(2));
    let w = even((u64::from(height) * 9 / 16) as u32).max(2);
    if w > width {
        let h = even((u64::from(width) * 16 / 9) as u32).min(height);
        return Rect {
            x: 0,
            y: even((height - h) / 2),
            w: width,
            h,
        };
    }
    let center_x = if center_x.is_finite() {
        center_x.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let left = (center_x * f64::from(width) - f64::from(w) / 2.0).floor();
    let x = left.clamp(0.0, f64::from(width - w)) as u32;
    Rect {
        x: even(x),
        y: 0,
        w,
        h: height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crop_width(filter: &str) -> u32 {
        let size = filter.strip_prefix("crop=").unwrap();
        size.split(':').next().unwrap().parse().unwrap()
    }

    #[test]
    fn video_filters() {
        assert_eq!(
            video_filter(&Format::Original { crop: None }, 3440, 1440),
            "setsar=1,format=nv12"
        );
        let crop = Rect {
            x: 101,
            y: 51,
            w: 1001,
            h: 701,
        };
        assert_eq!(
            video_filter(&Format::Original { crop: Some(crop) }, 1920, 1080),
            "crop=1000:700:100:50,setsar=1,format=nv12"
        );
        let vertical = |center_x| Format::VerticalCrop { center_x };
        assert_eq!(
            video_filter(&vertical(0.5), 3440, 1440),
            "crop=810:1440:1314:0,scale=1080:1920,setsar=1,format=nv12"
        );
        assert_eq!(
            video_filter(&vertical(0.5), 1920, 1080),
            "crop=606:1080:656:0,scale=1080:1920,setsar=1,format=nv12"
        );
        assert_eq!(
            video_filter(&vertical(0.0), 1920, 1080),
            "crop=606:1080:0:0,scale=1080:1920,setsar=1,format=nv12"
        );
        assert_eq!(
            video_filter(&vertical(1.0), 1920, 1080),
            "crop=606:1080:1314:0,scale=1080:1920,setsar=1,format=nv12"
        );
        for (width, height) in [(2560, 1080), (1280, 720)] {
            let filter = video_filter(&vertical(0.5), width, height);
            assert_eq!(crop_width(&filter), even(height * 9 / 16), "{filter}");
        }
        assert_eq!(
            video_filter(&Format::VerticalBlur, 3440, 1440),
            "split=2[bg][fg];[bg]scale=270:480:force_original_aspect_ratio=increase,crop=270:480,avgblur=sizeX=10,avgblur=sizeX=10,scale=1080:1920,setsar=1[b];[fg]scale=1080:-2,setsar=1[f];[b][f]overlay=0:(H-h)/2,format=nv12"
        );
        assert_eq!(proxy_filter(3440), "scale=1280:-2,setsar=1,format=nv12");
        assert_eq!(proxy_filter(1280), "setsar=1,format=nv12");
    }

    #[test]
    fn a_filter_is_scaled_before_its_tail() {
        assert_eq!(
            scaled_to("setsar=1,format=nv12", (3440, 1440), 3456, 1440),
            "scale=3456:1440,setsar=1,format=nv12"
        );
        assert_eq!(
            scaled_to(
                "crop=640:360:0:0,setsar=1,format=nv12",
                (640, 360),
                640,
                352
            ),
            "crop=640:360:0:0,scale=640:352,setsar=1,format=nv12"
        );
        assert_eq!(
            scaled_to("setsar=1,format=nv12", (1280, 720), 1280, 720),
            "setsar=1,format=nv12"
        );
    }

    #[test]
    fn the_look_and_fades_come_after_the_size_and_before_the_tail() {
        let finish = Finish {
            look: Some("exposure=exposure=0.5"),
            fade_in_ms: 500,
            fade_out_ms: 1000,
            duration_ms: 13_000,
            fps: (30, 1),
        };
        // 390 pictures: the fade to black starts on the picture 359, 30
        // pictures before the last one, which is black.
        let effects = format!(
            "{LOOK_INPUT},exposure=exposure=0.5,{FADE_INPUT},fade=t=in:st=0:d=0.5,fade=t=out:st=11.966667:d=1"
        );
        let vertical = video_filter(&Format::VerticalCrop { center_x: 0.5 }, 3440, 1440);
        assert_eq!(
            finished(&vertical, &finish),
            format!("crop=810:1440:1314:0,scale=1080:1920,{effects},setsar=1,format=nv12")
        );
        // After the scale of a WebM or of a GIF as well.
        let webm = scaled_to("setsar=1,format=nv12", (3440, 1440), 3456, 1440);
        assert_eq!(
            finished(&webm, &finish),
            format!("scale=3456:1440,{effects},setsar=1,format=nv12")
        );
        let gif = lanczos_scaled_to(
            "crop=1720:720:0:0,setsar=1,format=nv12",
            (1720, 720),
            1146,
            480,
        );
        assert_eq!(
            finished(&gif, &finish),
            format!(
                "crop=1720:720:0:0,scale=1146:480:flags=lanczos,{effects},setsar=1,format=nv12"
            )
        );
        assert_eq!(
            lanczos_scaled_to("setsar=1,format=nv12", (640, 360), 640, 360),
            "setsar=1,format=nv12"
        );
        // Nothing but the tail before them, and the blurred layout, whose
        // tail is the pixel format alone.
        assert_eq!(
            finished("setsar=1,format=nv12", &finish),
            format!("{effects},setsar=1,format=nv12")
        );
        let blur = finished(&video_filter(&Format::VerticalBlur, 3440, 1440), &finish);
        assert!(
            blur.ends_with(&format!("[b][f]overlay=0:(H-h)/2,{effects},format=nv12")),
            "{blur}"
        );
        assert_eq!(finished("", &finish), effects);
        assert_eq!(finished("null", &finish), format!("null,{effects}"));

        // Each alone; times in seconds, to the millisecond.
        let only = |finish: Finish| finished("setsar=1,format=nv12", &finish);
        assert_eq!(
            only(Finish {
                look: Some("cas=strength=0.3"),
                ..Finish::default()
            }),
            format!("{LOOK_INPUT},cas=strength=0.3,setsar=1,format=nv12")
        );
        assert_eq!(
            only(Finish {
                fade_in_ms: 250,
                duration_ms: 90_300,
                fps: (60, 1),
                ..Finish::default()
            }),
            format!("{FADE_INPUT},fade=t=in:st=0:d=0.25,setsar=1,format=nv12")
        );
        assert_eq!(
            only(Finish {
                fade_out_ms: 2000,
                duration_ms: 90_300,
                fps: (60, 1),
                ..Finish::default()
            }),
            // 5418 pictures; from the picture 5297.
            format!("{FADE_INPUT},fade=t=out:st=88.283333:d=2,setsar=1,format=nv12")
        );
        // A rate that is not a whole number; no rate known: the fade ends
        // with the copy.
        assert_eq!(
            only(Finish {
                fade_out_ms: 250,
                duration_ms: 10_000,
                fps: (30_000, 1_001),
                ..Finish::default()
            }),
            // 300 pictures; 7 of fade, from the picture 292.
            format!("{FADE_INPUT},fade=t=out:st=9.743067:d=0.25,setsar=1,format=nv12")
        );
        assert_eq!(
            only(Finish {
                fade_out_ms: 2000,
                duration_ms: 90_300,
                ..Finish::default()
            }),
            format!("{FADE_INPUT},fade=t=out:st=88.3:d=2,setsar=1,format=nv12")
        );
        // Nothing asked: nothing changes.
        let nothing = Finish {
            duration_ms: 90_300,
            ..Finish::default()
        };
        assert!(!nothing.changes());
        assert!(finish.changes());
        assert_eq!(finished(&vertical, &nothing), vertical);
        // A copy shorter than its fades: they last as long as it does.
        assert_eq!(
            only(Finish {
                fade_in_ms: 1000,
                fade_out_ms: 2000,
                duration_ms: 600,
                fps: (30, 1),
                ..Finish::default()
            }),
            // 18 pictures: 17 steps from the first to the last.
            format!(
                "{FADE_INPUT},fade=t=in:st=0:d=0.6,fade=t=out:st=0:d=0.566667,setsar=1,format=nv12"
            )
        );
    }

    #[test]
    fn a_gif_is_filtered_in_two_passes() {
        let base = video_filter(&Format::Original { crop: None }, 1280, 720);
        // Pass 1: one palette for the whole GIF, and no picture kept.
        let palette = gif_palette_filter(&base, 852, 480);
        assert_eq!(
            palette,
            "setsar=1,fps=15,scale=852:480:flags=lanczos,palettegen=stats_mode=full"
        );
        assert!(!palette.contains("paletteuse"), "{palette}");
        assert!(!palette.contains("split"), "{palette}");
        // Pass 2: the same pictures, drawn with the palette given.
        let filter = gif_filter(&base, 852, 480);
        assert_eq!(
            filter,
            "[in]setsar=1,fps=15,scale=852:480:flags=lanczos[gif_v];[gif_v][pal]paletteuse=dither=bayer:bayer_scale=4"
        );
        assert!(!filter.contains("palettegen"), "{filter}");
        // Not a palette per picture.
        assert!(!filter.contains("new=1"), "{filter}");
        assert!(!palette.contains("single"), "{palette}");
        // Both passes filter the same pictures.
        let pictures = "setsar=1,fps=15,scale=852:480:flags=lanczos";
        assert!(palette.starts_with(pictures), "{palette}");
        assert!(filter.starts_with(&format!("[in]{pictures}[")), "{filter}");

        // The pictures are not made NV12 on their way to the palette, and
        // the filter of the plan is kept: its crop, its vertical layout.
        assert!(!filter.contains("nv12"), "{filter}");
        assert!(!palette.contains("nv12"), "{palette}");
        let crop = Rect {
            x: 100,
            y: 50,
            w: 1000,
            h: 700,
        };
        let base = video_filter(&Format::Original { crop: Some(crop) }, 1920, 1080);
        assert!(
            gif_filter(&base, 684, 480)
                .starts_with("[in]crop=1000:700:100:50,setsar=1,fps=15,scale=684:480:"),
            "{base}"
        );
        assert!(
            gif_palette_filter(&base, 684, 480)
                .starts_with("crop=1000:700:100:50,setsar=1,fps=15,scale=684:480:"),
            "{base}"
        );
        let base = video_filter_to(&Format::VerticalBlur, 1920, 1080, (270, 480));
        let filter = gif_filter(&base, 270, 480);
        assert!(filter.starts_with("[in]split=2[bg][fg];"), "{filter}");
        assert!(
            filter.contains(
                "[b][f]overlay=0:(H-h)/2,fps=15,scale=270:480:flags=lanczos[gif_v];[gif_v][pal]paletteuse="
            ),
            "{filter}"
        );
        assert!(
            gif_palette_filter(&base, 270, 480).ends_with(
                "[b][f]overlay=0:(H-h)/2,fps=15,scale=270:480:flags=lanczos,palettegen=stats_mode=full"
            ),
            "{base}"
        );
        // A clip slower than a GIF keeps its rate, in both passes: no
        // picture is repeated.
        for slow in [
            gif_filter_at("setsar=1,format=nv12", 640, 360, (10, 1)),
            gif_palette_filter_at("setsar=1,format=nv12", 640, 360, (10, 1)),
        ] {
            assert!(slow.contains(",fps=10,"), "{slow}");
        }
        for slow in [
            gif_filter_at("setsar=1,format=nv12", 640, 360, (10_000, 1_001)),
            gif_palette_filter_at("setsar=1,format=nv12", 640, 360, (10_000, 1_001)),
        ] {
            assert!(slow.contains(",fps=10000/1001,"), "{slow}");
        }
        // Without a filter before it.
        assert!(gif_filter("", 640, 360).starts_with("[in]fps=15,scale=640:360:"));
        assert!(gif_filter("format=nv12", 640, 360).starts_with("[in]fps=15,scale=640:360:"));
        assert!(gif_palette_filter("", 640, 360).starts_with("fps=15,scale=640:360:"));
        assert!(gif_palette_filter("format=nv12", 640, 360).starts_with("fps=15,scale=640:360:"));
    }

    #[test]
    fn the_overlay_comes_after_the_look_and_before_the_tail() {
        let over = "[ovl_under];[ovl_under][ovl]overlay=0:0:format=auto";
        // Nothing before the tail: the layer goes straight over the input.
        assert_eq!(
            overlaid("setsar=1,format=nv12"),
            "[in][ovl]overlay=0:0:format=auto,setsar=1,format=nv12"
        );
        // After the crop and the look, before the fades (the layer fades to
        // black with the picture).
        let finish = Finish {
            look: Some("exposure=exposure=0.5"),
            fade_in_ms: 500,
            duration_ms: 4_000,
            fps: (30, 1),
            ..Finish::default()
        };
        let crop = Rect {
            x: 100,
            y: 50,
            w: 640,
            h: 360,
        };
        let filter = finished(
            &video_filter(&Format::Original { crop: Some(crop) }, 1280, 720),
            &finish,
        );
        assert_eq!(
            overlaid(&filter),
            format!(
                "[in]crop=640:360:100:50,{LOOK_INPUT},exposure=exposure=0.5{over},{FADE_INPUT},fade=t=in:st=0:d=0.5,setsar=1,format=nv12"
            )
        );
        // Fades without a look: the layer straight over the input, then the
        // fades.
        let fades = Finish {
            look: None,
            ..finish
        };
        assert_eq!(
            overlaid(&finished("setsar=1,format=nv12", &fades)),
            format!(
                "[in][ovl]overlay=0:0:format=auto,{FADE_INPUT},fade=t=in:st=0:d=0.5,setsar=1,format=nv12"
            )
        );
        // The blurred layout: its own labels are kept, its tail too.
        let blur = overlaid(&video_filter(&Format::VerticalBlur, 1280, 720));
        assert!(blur.starts_with("[in]split=2[bg][fg];"), "{blur}");
        assert!(
            blur.ends_with(&format!("[b][f]overlay=0:(H-h)/2{over},format=nv12")),
            "{blur}"
        );
        // With a look and fades: the layer between them.
        let blur = overlaid(&finished(
            &video_filter(&Format::VerticalBlur, 1280, 720),
            &finish,
        ));
        assert!(blur.starts_with("[in]split=2[bg][fg];"), "{blur}");
        assert!(
            blur.ends_with(&format!(
                "[b][f]overlay=0:(H-h)/2,{LOOK_INPUT},exposure=exposure=0.5{over},{FADE_INPUT},fade=t=in:st=0:d=0.5,format=nv12"
            )),
            "{blur}"
        );
        // No tail: the layer is the end.
        assert_eq!(overlaid("null"), format!("[in]null{over}"));

        // A GIF: over its pictures once they have their rate and size, in
        // both passes (the palette has the colours of the layer), the fades
        // after the layer.
        let base = finished("setsar=1,format=nv12", &finish);
        let pictures = format!(
            "{LOOK_INPUT},exposure=exposure=0.5,setsar=1,fps=15,scale=640:360:flags=lanczos"
        );
        let fade = format!("{GIF_FADE_INPUT},fade=t=in:st=0:d=0.5");
        assert_eq!(
            gif_palette_filter_over(&base, 640, 360, (15, 1), true),
            format!("[in]{pictures}{over},{fade},palettegen=stats_mode=full")
        );
        assert_eq!(
            gif_filter_over(&base, 640, 360, (15, 1), true),
            format!(
                "[in]{pictures}{over},{fade}[gif_v];[gif_v][pal]paletteuse=dither=bayer:bayer_scale=4"
            )
        );
        // A GIF without a fade: the layer is the end of its pictures.
        let base = finished(
            "setsar=1,format=nv12",
            &Finish {
                fade_in_ms: 0,
                ..finish
            },
        );
        assert_eq!(
            gif_palette_filter_over(&base, 640, 360, (15, 1), true),
            format!("[in]{pictures}{over},palettegen=stats_mode=full")
        );
        let base = finished("setsar=1,format=nv12", &finish);
        // Without a layer: as before.
        assert_eq!(
            gif_palette_filter_over(&base, 640, 360, (15, 1), false),
            gif_palette_filter_at(&base, 640, 360, (15, 1))
        );
        assert_eq!(
            gif_filter_over(&base, 640, 360, (15, 1), false),
            gif_filter_at(&base, 640, 360, (15, 1))
        );
    }

    #[test]
    fn every_size_is_even_and_inside_the_image() {
        assert_eq!((even(0), even(1), even(2), even(607)), (0, 0, 2, 606));
        // An odd source is cropped to even sizes even without a crop asked.
        assert_eq!(
            video_filter(&Format::Original { crop: None }, 1281, 721),
            "crop=1280:720:0:0,setsar=1,format=nv12"
        );
        // A crop past the edges is brought back inside.
        let crop = Rect {
            x: 1900,
            y: 1070,
            w: 500,
            h: 500,
        };
        let fitted = fit_crop(crop, 1920, 1080);
        assert_eq!(
            fitted,
            Rect {
                x: 1900,
                y: 1070,
                w: 20,
                h: 10
            }
        );
        let fitted = fit_crop(
            Rect {
                x: 5000,
                y: 5000,
                w: 1,
                h: 1,
            },
            1920,
            1080,
        );
        assert_eq!(
            fitted,
            Rect {
                x: 1918,
                y: 1078,
                w: 2,
                h: 2
            }
        );
        // A source narrower than 9:16: the frame takes all the width and is
        // centred vertically.
        assert_eq!(
            video_filter(&Format::VerticalCrop { center_x: 0.5 }, 720, 1600),
            "crop=720:1280:0:160,scale=1080:1920,setsar=1,format=nv12"
        );
    }
}
