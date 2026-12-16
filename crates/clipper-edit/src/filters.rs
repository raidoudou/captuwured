//! FFmpeg filter graphs of the precise export and of the preview proxy. Every
//! size handed to the encoder is even, and every crop stays inside the image.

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

/// `filter` (one of [`video_filter_to`]'s) giving `width` × `height`
/// pictures: a scale goes before its SAR and pixel-format tail. Nothing
/// changes when its pictures already have that size (`from`).
pub fn scaled_to(filter: &str, from: (u32, u32), width: u32, height: u32) -> String {
    if from == (width, height) {
        return filter.to_string();
    }
    match filter.strip_suffix(TAIL) {
        Some(head) => format!("{head}scale={width}:{height},{TAIL}"),
        None => format!("{filter},scale={width}:{height},{TAIL}"),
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
    format!(
        "{},palettegen=stats_mode=full",
        gif_pictures(base, width, height, fps)
    )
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
    format!(
        "[in]{}[gif_v];[gif_v][{GIF_PALETTE_INPUT}]paletteuse=dither=bayer:bayer_scale=4",
        gif_pictures(base, width, height, fps)
    )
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
fn vertical_frame(center_x: f64, width: u32, height: u32) -> Rect {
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
