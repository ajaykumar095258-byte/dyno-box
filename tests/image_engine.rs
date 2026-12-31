use dyno_box::{
    generate_image_from_prompt, ImagePromptError, ImageScene, ImageStyle, NumericField,
};
#[test]
fn english_prompt_creates_a_composed_sunset_landscape() {
    let result =
        generate_image_from_prompt(&NumericField::new(12), "sunset mountain lake", 192, 128)
            .unwrap();
    assert_eq!(result.scene, ImageScene::Sunset);
    assert!(result.detected_elements.contains(&"mountains"));
    assert!(result.detected_elements.contains(&"water"));
    assert_eq!(result.image.rgb.len(), 192 * 128 * 3);
    assert_eq!(&result.encode_bmp().unwrap()[..2], b"BM");
}
#[test]
fn hindi_prompt_creates_a_night_scene() {
    let result =
        generate_image_from_prompt(&NumericField::new(12), "रात में चाँद और पहाड़", 128, 128).unwrap();
    assert_eq!(result.scene, ImageScene::Night);
    assert!(result.detected_elements.contains(&"moon"));
}
#[test]
fn style_words_change_composition_palette() {
    let field = NumericField::new(88);
    let natural = generate_image_from_prompt(&field, "forest", 96, 96).unwrap();
    let dream = generate_image_from_prompt(&field, "dream forest", 96, 96).unwrap();
    assert_eq!(dream.style, ImageStyle::Dreamlike);
    assert_ne!(natural.image.rgb, dream.image.rgb);
}
#[test]
fn same_prompt_and_seed_are_deterministic() {
    let field = NumericField::new(3);
    let a = generate_image_from_prompt(&field, "house beside lake", 96, 80).unwrap();
    let b = generate_image_from_prompt(&field, "house beside lake", 96, 80).unwrap();
    assert_eq!(a, b);
}
#[test]
fn invalid_and_unknown_prompts_are_rejected() {
    let field = NumericField::new(1);
    assert_eq!(
        generate_image_from_prompt(&field, " ", 64, 64),
        Err(ImagePromptError::EmptyPrompt)
    );
    assert_eq!(
        generate_image_from_prompt(&field, "quantum computer", 64, 64),
        Err(ImagePromptError::UnsupportedPrompt)
    );
    assert_eq!(
        generate_image_from_prompt(&field, "mountain", 0, 64),
        Err(ImagePromptError::InvalidDimensions)
    );
    assert_eq!(
        generate_image_from_prompt(&field, &"x".repeat(1025), 64, 64),
        Err(ImagePromptError::PromptTooLong)
    );
}
