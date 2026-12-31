//! DYNO-native visual-field renderer.
//!
//! Builds images from seeded multi-scale numeric fields and a material/light
//! response. No external models, APIs, raster assets, or hand-drawn shape lists.
//! This is a native procedural renderer, not a learned semantic image model.
use crate::{
    finish_image, FieldConfig, GeneratedImage, ImageQuality, NumericField, MAX_IMAGE_EDGE,
    MAX_IMAGE_PIXELS,
};

pub const MAX_NATIVE_PROMPT_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeImageError {
    EmptyPrompt,
    PromptTooLong,
    InvalidDimensions,
    Field,
}

impl std::fmt::Display for NativeImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for NativeImageError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeImageReport {
    pub image: GeneratedImage,
    pub prompt_seed: u64,
    pub field_samples: u64,
    pub renderer: &'static str,
}

impl NativeImageReport {
    pub fn encode_bmp(&self) -> Result<Vec<u8>, crate::GenerationError> {
        self.image.encode_bmp()
    }
}

/// Renders any non-empty prompt into a deterministic multi-field image.
/// Prompt bytes affect independent field seeds, palette, domain and lighting.
pub fn render_native_image(
    prompt: &str,
    width: u32,
    height: u32,
    seed: u64,
) -> Result<NativeImageReport, NativeImageError> {
    if prompt.trim().is_empty() {
        return Err(NativeImageError::EmptyPrompt);
    }
    if prompt.len() > MAX_NATIVE_PROMPT_BYTES {
        return Err(NativeImageError::PromptTooLong);
    }
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or(NativeImageError::InvalidDimensions)?;
    if width == 0
        || height == 0
        || width > MAX_IMAGE_EDGE
        || height > MAX_IMAGE_EDGE
        || pixels > MAX_IMAGE_PIXELS
    {
        return Err(NativeImageError::InvalidDimensions);
    }

    let prompt_seed = prompt.bytes().fold(seed ^ 0xD1_0B_0A_01, |hash, byte| {
        (hash ^ byte as u64).wrapping_mul(0x100000001b3)
    });
    let config = FieldConfig::new(7, 3, 0.54, 1.0).map_err(|_| NativeImageError::Field)?;
    let fields = [
        NumericField::with_config(mix(prompt_seed, 0), config)
            .map_err(|_| NativeImageError::Field)?,
        NumericField::with_config(mix(prompt_seed, 1), config)
            .map_err(|_| NativeImageError::Field)?,
        NumericField::with_config(mix(prompt_seed, 2), config)
            .map_err(|_| NativeImageError::Field)?,
        NumericField::with_config(mix(prompt_seed, 3), config)
            .map_err(|_| NativeImageError::Field)?,
    ];

    let mut rgb = vec![0; pixels * 3];
    let aspect = width as f64 / height as f64;
    let light = [
        0.25 + unit(mix(prompt_seed, 11)) * 0.5,
        0.18 + unit(mix(prompt_seed, 12)) * 0.45,
        0.35 + unit(mix(prompt_seed, 13)) * 0.5,
    ];
    let palette_a = [
        0.12 + unit(mix(prompt_seed, 21)) * 0.28,
        0.16 + unit(mix(prompt_seed, 22)) * 0.30,
        0.24 + unit(mix(prompt_seed, 23)) * 0.36,
    ];
    let palette_b = [
        0.52 + unit(mix(prompt_seed, 31)) * 0.42,
        0.42 + unit(mix(prompt_seed, 32)) * 0.40,
        0.35 + unit(mix(prompt_seed, 33)) * 0.40,
    ];

    for y in 0..height {
        for x in 0..width {
            let u = x as f64 / (width - 1).max(1) as f64;
            let v = y as f64 / (height - 1).max(1) as f64;
            let point = [u, v, 0.37 + 0.13 * (u * 3.1 + v * 2.7).sin()];
            let a = fields[0]
                .sample(point)
                .map_err(|_| NativeImageError::Field)?;
            let b = fields[1]
                .sample(point)
                .map_err(|_| NativeImageError::Field)?;
            let c = fields[2]
                .sample(point)
                .map_err(|_| NativeImageError::Field)?;
            let d = fields[3]
                .sample(point)
                .map_err(|_| NativeImageError::Field)?;

            let warped =
                (a.potential * 0.55 + b.potential * 0.30 + c.potential * 0.15).clamp(-1.0, 1.0);
            let ridge = (1.0 - (warped.abs() * 2.0 - 0.55).abs()).clamp(0.0, 1.0);
            let detail = (d.potential * 0.5 + 0.5).powf(2.2);
            let nx = (u - 0.5) * aspect;
            let ny = v - 0.5;
            let radial = (nx * nx + ny * ny).sqrt();
            let horizon = (0.52 + a.potential * 0.13 + b.potential * 0.035).clamp(0.25, 0.78);
            let atmosphere = (1.0 - (v - horizon).abs() * 1.35).clamp(0.0, 1.0);
            let contour =
                (ridge * 0.52 + detail * 0.22 + atmosphere * 0.18 + (1.0 - radial.min(1.0)) * 0.08)
                    .clamp(0.0, 1.0);
            let normal = [a.gradient[0], a.gradient[1], 0.35 + c.gradient[2].abs()];
            let diffuse = (0.42
                + (normal[0] * light[0] + normal[1] * light[1] + normal[2] * light[2]).abs()
                    * 0.22)
                .clamp(0.0, 1.0);
            let specular = (1.0 - (b.potential - 0.28).abs() * 2.4)
                .clamp(0.0, 1.0)
                .powf(7.0)
                * 0.18;

            let mut color = [0u8; 3];
            for channel in 0..3 {
                let base = palette_a[channel] * (1.0 - contour) + palette_b[channel] * contour;
                let haze = [0.62, 0.72, 0.84][channel] * atmosphere * 0.22;
                let value =
                    (base * diffuse + haze + specular + c.potential * 0.012).clamp(0.0, 1.0);
                color[channel] = (value.powf(0.82) * 255.0).round() as u8;
            }
            let index = (y as usize * width as usize + x as usize) * 3;
            rgb[index..index + 3].copy_from_slice(&color);
        }
    }

    let mut image = GeneratedImage { width, height, rgb };
    finish_image(
        &mut image,
        ImageQuality {
            seed: prompt_seed,
            ..ImageQuality::default()
        },
    )
    .map_err(|_| NativeImageError::Field)?;

    Ok(NativeImageReport {
        image,
        prompt_seed,
        field_samples: pixels as u64 * 4,
        renderer: "DYNO-NATIVE-MULTIFIELD-PBR",
    })
}

fn mix(seed: u64, lane: u64) -> u64 {
    let mut value = seed ^ lane.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    value ^= value >> 30;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn unit(value: u64) -> f64 {
    (value >> 11) as f64 / ((1u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arbitrary_prompts_render_without_scene_vocabulary() {
        let image = render_native_image("a glass city under violet rain", 48, 32, 9).unwrap();
        assert_eq!((image.image.width, image.image.height), (48, 32));
        assert_eq!(image.image.rgb.len(), 48 * 32 * 3);
        assert_eq!(image.renderer, "DYNO-NATIVE-MULTIFIELD-PBR");
    }

    #[test]
    fn prompt_and_seed_change_the_field_image() {
        let first = render_native_image("floating crystal city", 40, 30, 1).unwrap();
        let second = render_native_image("floating crystal city", 40, 30, 2).unwrap();
        let third = render_native_image("quiet red desert", 40, 30, 1).unwrap();
        assert_ne!(first.image.rgb, second.image.rgb);
        assert_ne!(first.image.rgb, third.image.rgb);
    }

    #[test]
    fn output_is_repeatable_and_non_flat() {
        let first = render_native_image("aurora over a dark ocean", 64, 40, 7).unwrap();
        let second = render_native_image("aurora over a dark ocean", 64, 40, 7).unwrap();
        assert_eq!(first.image, second.image);
        assert_ne!(first.image.rgb.iter().min(), first.image.rgb.iter().max());
    }

    #[test]
    fn invalid_requests_are_rejected() {
        assert_eq!(
            render_native_image(" ", 8, 8, 1).unwrap_err(),
            NativeImageError::EmptyPrompt
        );
        assert_eq!(
            render_native_image("x", 0, 8, 1).unwrap_err(),
            NativeImageError::InvalidDimensions
        );
    }
}
