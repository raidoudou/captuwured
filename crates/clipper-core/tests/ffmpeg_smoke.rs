use clipper_core::encode::Backend;
use clipper_core::settings::Codec;

#[test]
fn ffmpeg_initializes_and_has_the_encoders_of_every_card() {
    clipper_core::init().unwrap();
    for backend in [Backend::Amf, Backend::Nvenc, Backend::MediaFoundation] {
        for codec in [Codec::Hevc, Codec::H264, Codec::Av1] {
            let name = backend.encoder_name(codec);
            assert!(
                ffmpeg_next::encoder::find_by_name(name).is_some(),
                "{name} missing"
            );
        }
    }
    assert!(ffmpeg_next::encoder::find_by_name("mpeg4").is_some()); // encodeur logiciel des tests
}

/// The export formats of the editor: Opus (WebM audio), WebP and GIF encoders, and the
/// Matroska, WebM and GIF containers next to MP4.
#[test]
fn ffmpeg_has_the_export_formats() {
    clipper_core::init().unwrap();
    for name in ["libopus", "libwebp", "gif"] {
        assert!(
            ffmpeg_next::encoder::find_by_name(name).is_some(),
            "encoder {name} missing"
        );
    }
    let temp = tempfile::tempdir().unwrap();
    for (muxer, file) in [
        ("matroska", "out.mkv"),
        ("webm", "out.webm"),
        ("gif", "out.gif"),
    ] {
        let path = temp.path().join(file);
        assert!(
            ffmpeg_next::format::output_as(&path, muxer).is_ok(),
            "muxer {muxer} missing"
        );
    }
}

mod post_processing {
    use ffmpeg_next::format::{Pixel, Sample, sample};
    use ffmpeg_next::{ChannelLayout, filter, frame};

    const RATE: usize = 48_000;

    /// A configured graph `in` -> `spec` -> `out`, with `source` (`buffer` or `abuffer`)
    /// fed as `args` say.
    fn graph(source: &str, sink: &str, args: &str, spec: &str) -> filter::Graph {
        clipper_core::init().unwrap();
        let find = |name: &str| filter::find(name).unwrap_or_else(|| panic!("{name} missing"));
        let mut graph = filter::Graph::new();
        graph.add(&find(source), "in", args).unwrap();
        graph.add(&find(sink), "out", "").unwrap();
        graph
            .output("in", 0)
            .and_then(|parser| parser.input("out", 0))
            .and_then(|parser| parser.parse(spec))
            .unwrap_or_else(|e| panic!("cannot parse {spec:?}: {e}"));
        graph
            .validate()
            .unwrap_or_else(|e| panic!("cannot configure {spec:?}: {e}"));
        graph
    }

    /// One 64x64 yuv420p picture, a luma ramp with grey chroma, through `spec`.
    fn picture_through(spec: &str) -> frame::Video {
        picture_at(spec, 0)
    }

    /// The same picture, shown at `pts` thirtieths of a second.
    fn picture_at(spec: &str, pts: i64) -> frame::Video {
        let mut graph = graph(
            "buffer",
            "buffersink",
            "video_size=64x64:pix_fmt=yuv420p:time_base=1/30:pixel_aspect=1/1",
            spec,
        );
        let mut picture = frame::Video::new(Pixel::YUV420P, 64, 64);
        let stride = picture.stride(0);
        for (y, row) in picture.data_mut(0).chunks_mut(stride).enumerate() {
            for (x, sample) in row.iter_mut().enumerate() {
                *sample = (60 + x + y) as u8;
            }
        }
        picture.data_mut(1).fill(128);
        picture.data_mut(2).fill(128);
        picture.set_pts(Some(pts));
        let mut input = graph.get("in").unwrap();
        input.source().add(&picture).unwrap();
        input.source().flush().unwrap();
        let mut out = frame::Video::empty();
        graph
            .get("out")
            .unwrap()
            .sink()
            .frame(&mut out)
            .unwrap_or_else(|e| panic!("no picture out of {spec:?}: {e}"));
        out
    }

    /// The mean of the luma of a yuv420p picture.
    fn mean_luma(picture: &frame::Video) -> f64 {
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        let sum: u64 = picture
            .data(0)
            .chunks(picture.stride(0))
            .take(height)
            .flat_map(|row| &row[..width])
            .map(|&sample| u64::from(sample))
            .sum();
        sum as f64 / (width * height) as f64
    }

    /// Every look filter of the post-processing takes a picture, with the options the
    /// editor writes, and gives one of the same size. They work in other pixel formats
    /// than the clip's: the graph converts by itself (`scale`).
    #[test]
    fn the_look_filters_run() {
        let specs = [
            "exposure=exposure=0.5",
            "colorlevels=rimin=0.05:gimin=0.05:bimin=0.05:rimax=0.95:gimax=0.95:bimax=0.95",
            "colorlevels=romin=0.05:gomin=0.05:bomin=0.05:romax=0.95:gomax=0.95:bomax=0.95",
            "huesaturation=saturation=0.2",
            "vibrance=intensity=0.3",
            "colortemperature=temperature=8500",
            "cas=strength=0.3",
            "vignette=angle=0.549779",
            "noise=alls=5:allf=t+u",
        ];
        for spec in specs {
            let out = picture_through(&format!("{spec},format=yuv420p"));
            assert_eq!((out.width(), out.height()), (64, 64), "{spec}");
        }
        // All of them in the order of the editor, in one graph.
        let out = picture_through(&format!("{},format=yuv420p", specs.join(",")));
        assert_eq!((out.width(), out.height()), (64, 64));
    }

    /// The looks change the picture as their name says.
    #[test]
    fn exposure_brightens_and_fade_starts_black() {
        let plain = mean_luma(&picture_through("format=yuv420p"));
        let brighter = mean_luma(&picture_through("exposure=exposure=1,format=yuv420p"));
        assert!(brighter > plain + 10.0, "{plain} then {brighter}");
        let faded = mean_luma(&picture_through("fade=t=in:st=0:d=0.5,format=yuv420p"));
        assert!(faded < 20.0, "the first picture of a fade in is black: {faded}");
        // A fade out of half a second from 1 s: whole before it and at its
        // first picture, half-way to black (16) in its middle, black from
        // its last picture on.
        let out = "fade=t=out:st=1:d=0.5,format=yuv420p";
        for pts in [0, 29, 30] {
            let kept = mean_luma(&picture_at(out, pts));
            assert!((kept - plain).abs() < 1.0, "picture {pts}: {plain} then {kept}");
        }
        let middle = mean_luma(&picture_at(out, 37));
        let wanted = 16.0 + (plain - 16.0) * (1.0 - 7.0 / 15.0);
        assert!((middle - wanted).abs() < 2.0, "picture 37: {middle}, not {wanted}");
        let (before, after) = (mean_luma(&picture_at(out, 36)), mean_luma(&picture_at(out, 38)));
        assert!(before > middle && middle > after, "{before}, {middle}, {after}");
        for pts in [45, 46, 90] {
            let black = mean_luma(&picture_at(out, pts));
            assert!((black - 16.0).abs() < 1.0, "picture {pts}: {black}");
        }
    }

    /// `seconds` of a 1 kHz tone of `amplitude` on both channels, through `spec`:
    /// the frames that come out.
    fn tone_through(spec: &str, seconds: usize, amplitude: f32) -> Vec<frame::Audio> {
        let mut graph = graph(
            "abuffer",
            "abuffersink",
            &format!("time_base=1/{RATE}:sample_rate={RATE}:sample_fmt=fltp:channel_layout=stereo"),
            spec,
        );
        const BLOCK: usize = 4_800;
        let mut input = graph.get("in").unwrap();
        for block in 0..seconds * RATE / BLOCK {
            let mut tone =
                frame::Audio::new(Sample::F32(sample::Type::Planar), BLOCK, ChannelLayout::STEREO);
            tone.set_rate(RATE as u32);
            tone.set_pts(Some((block * BLOCK) as i64));
            for channel in 0..2 {
                for (i, sample) in tone.plane_mut::<f32>(channel).iter_mut().enumerate() {
                    let t = (block * BLOCK + i) as f32 / RATE as f32;
                    *sample = amplitude * (std::f32::consts::TAU * 1000.0 * t).sin();
                }
            }
            input.source().add(&tone).unwrap();
        }
        input.source().flush().unwrap();
        let mut frames = Vec::new();
        let mut sink = graph.get("out").unwrap();
        loop {
            let mut out = frame::Audio::empty();
            if sink.sink().frame(&mut out).is_err() {
                break;
            }
            frames.push(out);
        }
        frames
    }

    /// `ebur128` measures the integrated loudness of a tone, and its true peak (which
    /// needs swresample): a stereo 1 kHz sine of amplitude 0.1 is at -20 LUFS, -20 dBTP.
    #[test]
    fn ebur128_measures_a_tone() {
        let frames = tone_through("ebur128=metadata=1:peak=true", 3, 0.1);
        let last = frames.last().expect("ebur128 gives the sound back");
        let metadata = last.metadata();
        let value = |key: &str| -> f64 {
            metadata
                .get(key)
                .unwrap_or_else(|| panic!("{key} missing"))
                .parse()
                .unwrap()
        };
        let loudness = value("lavfi.r128.I");
        assert!((loudness + 20.0).abs() < 1.0, "integrated loudness {loudness}");
        for key in ["lavfi.r128.true_peaks_ch0", "lavfi.r128.true_peaks_ch1"] {
            let peak = 20.0 * value(key).log10();
            assert!((peak + 20.0).abs() < 1.0, "{key}: {peak} dBTP");
        }
    }

    /// `atempo` changes the speed and keeps the pitch: twice as fast is half as long,
    /// and the chains of the editor reach the speeds out of its 0.5..2 range.
    #[test]
    fn atempo_changes_the_length() {
        for (spec, speed) in [
            ("atempo=2", 2.0),
            ("atempo=0.5", 0.5),
            ("atempo=0.5,atempo=0.5", 0.25),
            ("atempo=2,atempo=1.5", 3.0),
            ("atempo=2,atempo=2", 4.0),
        ] {
            let samples: usize = tone_through(spec, 2, 0.1).iter().map(|f| f.samples()).sum();
            let expected = 2.0 * RATE as f64 / speed;
            assert!(
                (samples as f64 - expected).abs() < expected * 0.05,
                "{spec}: {samples} samples, about {expected} expected"
            );
        }
    }
}
