//! DYNO-native time-varying numeric-field video renderer.
//!
//! Frames are sampled from one continuous 3D field at successive time coordinates.
//! This produces genuine per-frame field evolution, not a camera pan over one image.
//! The output is a short GIF preview; it is not a semantic story/video model.
use crate::{
    encode_gif_frames, finish_image, render_image, GeneratedImage, GenerationError, ImageQuality,
    NumericField, MAX_VIDEO_EDGE,
    MAX_VIDEO_FRAMES,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeVideoReport {
    pub gif: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub frame_count: usize,
    pub fps: u8,
    pub duration_ms: u64,
    pub renderer: &'static str,
}

pub fn render_native_video(
    prompt: &str,
    width: u32,
    height: u32,
    frames: usize,
    fps: u8,
    seed: u64,
) -> Result<NativeVideoReport, GenerationError> {
    if prompt.trim().is_empty() || prompt.len() > 4096 {
        return Err(GenerationError::InvalidVideoSpec);
    }
    if width == 0
        || height == 0
        || width > MAX_VIDEO_EDGE
        || height > MAX_VIDEO_EDGE
        || (width as usize).saturating_mul(height as usize)
            > (MAX_VIDEO_EDGE * MAX_VIDEO_EDGE) as usize
        || !(2..=MAX_VIDEO_FRAMES).contains(&frames)
        || !(1..=30).contains(&fps)
    {
        return Err(GenerationError::InvalidVideoSpec);
    }

    let prompt_seed = prompt.bytes().fold(seed ^ 0xD1_0B_0A_01, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    let field = NumericField::new(prompt_seed);
    let mut images: Vec<GeneratedImage> = Vec::with_capacity(frames);
    for frame in 0..frames {
        // Time is the third field coordinate; wrapping at one creates a seamless loop.
        let phase = frame as f64 / frames as f64;
        let mut image = render_image(&field, width, height, phase)?;
        finish_image(
            &mut image,
            ImageQuality {
                seed: prompt_seed ^ (frame as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
                ..ImageQuality::default()
            },
        )
        .map_err(|_| GenerationError::Field)?;
        images.push(image);
    }
    let gif = encode_gif_frames(&images, fps)?;
    Ok(NativeVideoReport {
        gif,
        width,
        height,
        frame_count: frames,
        fps,
        duration_ms: (frames as u64 * 1000) / fps as u64,
        renderer: "DYNO-NATIVE-TIME-VARYING-FIELD",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_video_has_real_distinct_time_samples() {
        let a = render_native_video("violet ocean", 48, 32, 8, 8, 3).unwrap();
        assert_eq!(a.frame_count, 8);
        assert_eq!(a.duration_ms, 1000);
        assert!(a.gif.starts_with(b"GIF89a"));
        assert_eq!(a.gif.last(), Some(&0x3b));
        let field = NumericField::new(3);
        let first = render_image(&field, 48, 32, 0.0).unwrap();
        let later = render_image(&field, 48, 32, 0.5).unwrap();
        assert_ne!(first.rgb, later.rgb);
    }

    #[test]
    fn invalid_video_specs_are_rejected() {
        assert!(render_native_video("x", 0, 32, 8, 8, 1).is_err());
        assert!(render_native_video("x", 32, 32, 1, 8, 1).is_err());
        assert!(render_native_video(" ", 32, 32, 8, 8, 1).is_err());
    }
}
