#[test]
fn ffmpeg_initializes_and_has_amf_encoders() {
    clipper_core::init().unwrap();
    for name in ["hevc_amf", "h264_amf", "av1_amf"] {
        assert!(
            ffmpeg_next::encoder::find_by_name(name).is_some(),
            "{name} missing"
        );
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
