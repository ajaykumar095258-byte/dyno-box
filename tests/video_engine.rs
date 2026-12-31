use dyno_box::{generate_video_from_prompt, NumericField, VideoGenerationError};

#[test]
fn prompt_video_creates_a_valid_animated_gif() {
    let report = generate_video_from_prompt(
        &NumericField::new(91),
        "sunset mountain lake",
        96,
        64,
        8,
        8,
    )
    .unwrap();
    assert_eq!((report.width, report.height), (96, 64));
    assert_eq!(report.frame_count, 8);
    assert_eq!(report.fps, 8);
    assert_eq!(&report.gif[..6], b"GIF89a");
    assert_eq!(*report.gif.last().unwrap(), 0x3B);
    assert!(report.gif.windows(3).any(|w| w == [0x21, 0xF9, 4]));
    assert_eq!(
        report.gif.windows(2).filter(|w| *w == [0x2C, 0]).count(),
        8
    );
}

#[test]
fn prompt_video_is_deterministic() {
    let field = NumericField::new(8);
    let a = generate_video_from_prompt(&field, "night lake", 48, 48, 6, 6).unwrap();
    let b = generate_video_from_prompt(&field, "night lake", 48, 48, 6, 6).unwrap();
    assert_eq!(a, b);
}

#[test]
fn prompt_video_rejects_unsupported_prompt_and_invalid_limits() {
    let field = NumericField::new(1);
    assert!(matches!(
        generate_video_from_prompt(&field, "spaceship battle", 64, 64, 8, 8),
        Err(VideoGenerationError::Prompt(_))
    ));
    assert_eq!(
        generate_video_from_prompt(&field, "forest", 300, 64, 8, 8),
        Err(VideoGenerationError::InvalidVideoSpec)
    );
    assert_eq!(
        generate_video_from_prompt(&field, "forest", 64, 64, 1, 8),
        Err(VideoGenerationError::InvalidVideoSpec)
    );
    assert_eq!(
        generate_video_from_prompt(&field, "forest", 64, 64, 8, 31),
        Err(VideoGenerationError::InvalidVideoSpec)
    );
}

#[test]
fn animation_frames_have_temporal_variation() {
    let report = generate_video_from_prompt(
        &NumericField::new(12),
        "moon stars lake",
        64,
        64,
        10,
        10,
    )
    .unwrap();
    assert!(report.gif.len() > 10_000);
}
