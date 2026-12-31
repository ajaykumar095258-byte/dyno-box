use dyno_box::{
    generate_html_app, generate_obj_heightfield, render_gif, render_image, render_wav, AudioSpec,
    GenerationError, NumericField,
};
#[test]
fn field_image_is_deterministic_and_encodes_bmp() {
    let field = NumericField::new(77);
    let a = render_image(&field, 24, 16, 0.2).unwrap();
    let b = render_image(&field, 24, 16, 0.2).unwrap();
    assert_eq!(a, b);
    let bmp = a.encode_bmp().unwrap();
    assert_eq!(&bmp[..2], b"BM");
    assert_eq!(u32::from_le_bytes(bmp[18..22].try_into().unwrap()), 24);
}
#[test]
fn image_dimensions_are_bounded() {
    assert_eq!(
        render_image(&NumericField::new(1), 0, 10, 0.0),
        Err(GenerationError::InvalidDimensions)
    );
    assert!(render_image(&NumericField::new(1), 1025, 10, 0.0).is_err());
}
#[test]
fn wav_has_valid_pcm_container_and_expected_length() {
    let wav = render_wav(
        &NumericField::new(8),
        AudioSpec {
            sample_rate: 8_000,
            duration_ms: 100,
            base_frequency_hz: 440.0,
            amplitude: 0.4,
        },
    )
    .unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[36..40], b"data");
    assert_eq!(wav.len(), 44 + 1_600);
}
#[test]
fn gif_contains_header_frames_and_trailer() {
    let gif = render_gif(&NumericField::new(2), 12, 12, 3, 10).unwrap();
    assert_eq!(&gif[..6], b"GIF89a");
    assert_eq!(*gif.last().unwrap(), 0x3B);
    assert!(gif.windows(2).filter(|w| *w == [0x2C, 0]).count() >= 3);
}
#[test]
fn obj_mesh_and_html_app_are_exportable_and_escaped() {
    let obj = generate_obj_heightfield(&NumericField::new(9), 4, 3, 2.0).unwrap();
    assert!(obj.contains("v "));
    assert!(obj.contains("f "));
    let html = generate_html_app("<DYNO>", "Offline & original").unwrap();
    assert!(html.contains("&lt;DYNO&gt;"));
    assert!(html.contains("Offline &amp; original"));
}
#[test]
fn audio_and_mesh_limits_are_checked() {
    assert_eq!(
        render_wav(
            &NumericField::new(1),
            AudioSpec {
                sample_rate: 7_999,
                duration_ms: 100,
                base_frequency_hz: 440.0,
                amplitude: 1.0
            }
        ),
        Err(GenerationError::InvalidAudioSpec)
    );
    assert_eq!(
        generate_obj_heightfield(&NumericField::new(1), 129, 4, 1.0),
        Err(GenerationError::InvalidMeshSpec)
    );
}
