//! Offline prompt-to-video built from DYNO's own prompt scene renderer.
//! Produces bounded animated GIFs with deterministic camera and scene motion.
use crate::{
    encode_gif_frames, generate_image_from_prompt, GeneratedImage, GenerationError,
    ImagePromptError, NumericField, MAX_VIDEO_EDGE, MAX_VIDEO_FRAMES,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoGenerationError {
    Prompt(ImagePromptError),
    Generation(GenerationError),
    InvalidVideoSpec,
}
impl std::fmt::Display for VideoGenerationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for VideoGenerationError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoGenerationReport {
    pub width: u32,
    pub height: u32,
    pub frame_count: usize,
    pub fps: u8,
    pub duration_ms: u32,
    pub gif: Vec<u8>,
}

pub fn generate_video_from_prompt(
    field: &NumericField,
    prompt: &str,
    width: u32,
    height: u32,
    frame_count: usize,
    fps: u8,
) -> Result<VideoGenerationReport, VideoGenerationError> {
    if width == 0
        || height == 0
        || width > MAX_VIDEO_EDGE
        || height > MAX_VIDEO_EDGE
        || (width as usize)
            .checked_mul(height as usize)
            .map_or(true, |pixels| pixels > (MAX_VIDEO_EDGE * MAX_VIDEO_EDGE) as usize)
        || !(2..=MAX_VIDEO_FRAMES).contains(&frame_count)
        || fps == 0
        || fps > 30
    {
        return Err(VideoGenerationError::InvalidVideoSpec);
    }

    let scene = generate_image_from_prompt(field, prompt, width, height)
        .map_err(VideoGenerationError::Prompt)?;
    let lower = prompt.to_lowercase();
    let has_water = [
        "lake", "river", "ocean", "sea", "water", "झील", "नदी", "समुद्र", "पानी",
    ]
    .iter()
    .any(|term| lower.contains(term));
    let has_night = ["night", "moon", "stars", "रात", "चाँद", "चांद", "तारे"]
        .iter()
        .any(|term| lower.contains(term));

    let mut frames = Vec::with_capacity(frame_count);
    for frame_index in 0..frame_count {
        let phase = frame_index as f64 / (frame_count - 1) as f64;
        frames.push(animate_frame(
            &scene.image,
            phase,
            has_water,
            has_night,
        ));
    }
    let gif = encode_gif_frames(&frames, fps).map_err(VideoGenerationError::Generation)?;
    Ok(VideoGenerationReport {
        width,
        height,
        frame_count,
        fps,
        duration_ms: ((frame_count as u32) * 1_000) / fps as u32,
        gif,
    })
}

fn animate_frame(
    source: &GeneratedImage,
    phase: f64,
    has_water: bool,
    has_night: bool,
) -> GeneratedImage {
    let width = source.width;
    let height = source.height;
    let mut rgb = vec![0; source.rgb.len()];
    let wave_phase = phase * std::f64::consts::TAU;
    let zoom = 1.0 + 0.018 * (wave_phase).sin();
    let pan_x = (phase * std::f64::consts::TAU).sin() * width as f64 * 0.008;
    let pan_y = (phase * std::f64::consts::TAU).cos() * height as f64 * 0.004;
    let horizon = (height as f64 * 0.57) as i32;

    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let mut source_x = ((x as f64 - width as f64 / 2.0) / zoom
                + width as f64 / 2.0
                - pan_x)
                .round() as i32;
            let source_y = ((y as f64 - height as f64 / 2.0) / zoom
                + height as f64 / 2.0
                - pan_y)
                .round() as i32;

            if has_water && y > horizon {
                let depth = (y - horizon) as f64 / (height - horizon).max(1) as f64;
                let ripple = (y as f64 * 0.19 + wave_phase * 1.7).sin()
                    * (1.0 + depth * 2.8);
                source_x += ripple.round() as i32;
            }
            source_x = source_x.clamp(0, width as i32 - 1);
            let sy = source_y.clamp(0, height as i32 - 1);
            let src = (sy as usize * width as usize + source_x as usize) * 3;
            let dst = (y as usize * width as usize + x as usize) * 3;
            let pulse = if has_night {
                0.96 + 0.04 * (wave_phase * 2.0).sin()
            } else {
                0.985 + 0.015 * (wave_phase).sin()
            };
            for channel in 0..3 {
                rgb[dst + channel] =
                    (source.rgb[src + channel] as f64 * pulse).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    GeneratedImage { width, height, rgb }
}
