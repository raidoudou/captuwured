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
