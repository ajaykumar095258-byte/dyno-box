//! Dependency-free finishing pipeline for DYNO-generated RGB images.
//!
//! These operations improve tonal range, color separation and local detail on
//! images rendered by DYNO. They do not invent semantic content or replace a
//! trained image-generation model.

use crate::GeneratedImage;

pub const MAX_QUALITY_IMAGE_PIXELS: usize = 16_777_216;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageQuality {
    /// Exposure multiplier in stops, bounded to avoid destructive output.
    pub exposure_stops: f32,
    /// Contrast multiplier around middle gray.
    pub contrast: f32,
    /// Saturation multiplier.
    pub saturation: f32,
    /// Display gamma correction.
    pub gamma: f32,
    /// Unsharp-mask amount in [0, 2].
    pub sharpening: f32,
    /// Edge darkening in [0, 1].
    pub vignette: f32,
    /// Deterministic subtle grain in [0, 1].
    pub grain: f32,
    /// Stable seed for the grain pattern.
    pub seed: u64,
}
impl Default for ImageQuality {
    fn default() -> Self {
        Self {
            exposure_stops: 0.0,
            contrast: 1.08,
            saturation: 1.04,
            gamma: 1.0,
            sharpening: 0.28,
            vignette: 0.08,
            grain: 0.008,
            seed: 0xD1_0B_0A_01,
        }
    }
}
impl ImageQuality {
    pub fn validate(self) -> Result<Self, ImageQualityError> {
        if !self.exposure_stops.is_finite()
            || !(-4.0..=4.0).contains(&self.exposure_stops)
            || !self.contrast.is_finite()
            || !(0.0..=3.0).contains(&self.contrast)
            || !self.saturation.is_finite()
            || !(0.0..=3.0).contains(&self.saturation)
            || !self.gamma.is_finite()
            || !(0.1..=4.0).contains(&self.gamma)
            || !self.sharpening.is_finite()
            || !(0.0..=2.0).contains(&self.sharpening)
            || !self.vignette.is_finite()
            || !(0.0..=1.0).contains(&self.vignette)
            || !self.grain.is_finite()
            || !(0.0..=1.0).contains(&self.grain)
        {
            return Err(ImageQualityError::InvalidSettings);
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageQualityError {
    InvalidSettings,
    InvalidImage,
    ImageTooLarge,
}
impl std::fmt::Display for ImageQualityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ImageQualityError {}

/// Applies deterministic finishing in-place and preserves image dimensions.
pub fn finish_image(
    image: &mut GeneratedImage,
    settings: ImageQuality,
) -> Result<(), ImageQualityError> {
    let settings = settings.validate()?;
    let width = image.width as usize;
    let height = image.height as usize;
    let pixels = width
        .checked_mul(height)
        .ok_or(ImageQualityError::ImageTooLarge)?;
    if width == 0 || height == 0 || pixels > MAX_QUALITY_IMAGE_PIXELS {
        return Err(ImageQualityError::ImageTooLarge);
    }
    if image.rgb.len()
        != pixels
            .checked_mul(3)
            .ok_or(ImageQualityError::ImageTooLarge)?
    {
        return Err(ImageQualityError::InvalidImage);
    }

    let original = image.rgb.clone();
    let blurred = if settings.sharpening > 0.0 {
        box_blur_rgb(&original, width, height)
    } else {
        original.clone()
    };
    let exposure = 2.0_f32.powf(settings.exposure_stops);
    let inv_gamma = 1.0 / settings.gamma;
    let center_x = (width.saturating_sub(1)) as f32 * 0.5;
    let center_y = (height.saturating_sub(1)) as f32 * 0.5;
    let max_distance = (center_x * center_x + center_y * center_y).sqrt().max(1.0);

    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) * 3;
            let dx = x as f32 - center_x;
            let dy = y as f32 - center_y;
            let radial = ((dx * dx + dy * dy).sqrt() / max_distance).clamp(0.0, 1.0);
            let vignette = 1.0 - settings.vignette * radial * radial;
            let noise = if settings.grain == 0.0 {
                0.0
            } else {
                let h = hash(
                    settings.seed
                        ^ (x as u64).wrapping_mul(0x9E37_79B9)
                        ^ (y as u64).wrapping_mul(0xBF58_476D),
                );
                ((h >> 40) as f32 / 16_777_215.0 - 0.5) * settings.grain * 255.0
            };
            let mut rgb = [0.0_f32; 3];
            for channel in 0..3 {
                let source = original[index + channel] as f32;
                let detail = source - blurred[index + channel] as f32;
                let exposed = (source + detail * settings.sharpening) * exposure;
                rgb[channel] = (exposed - 127.5) * settings.contrast + 127.5;
            }
            let luminance = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            for channel in 0..3 {
                let saturated = luminance + (rgb[channel] - luminance) * settings.saturation;
                let graded = (saturated * vignette + noise).clamp(0.0, 255.0) / 255.0;
                let corrected = graded.powf(inv_gamma) * 255.0;
                image.rgb[index + channel] = corrected.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Ok(())
}

fn box_blur_rgb(source: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0; source.len()];
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0_u32; 3];
            let mut count = 0_u32;
            for oy in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for ox in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let i = (oy * width + ox) * 3;
                    for c in 0..3 {
                        sum[c] += source[i + c] as u32;
                    }
                    count += 1;
                }
            }
            let i = (y * width + x) * 3;
            for c in 0..3 {
                out[i + c] = (sum[c] / count) as u8;
            }
        }
    }
    out
}
fn hash(mut value: u64) -> u64 {
    value ^= value >> 30;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finishing_is_deterministic_and_preserves_dimensions() {
        let mut a = GeneratedImage {
            width: 3,
            height: 2,
            rgb: vec![80; 18],
        };
        let mut b = a.clone();
        finish_image(&mut a, ImageQuality::default()).unwrap();
        finish_image(&mut b, ImageQuality::default()).unwrap();
        assert_eq!(a, b);
        assert_eq!((a.width, a.height), (3, 2));
        assert_ne!(a.rgb, vec![80; 18]);
    }

    #[test]
    fn zero_effects_preserve_flat_image() {
        let mut image = GeneratedImage {
            width: 2,
            height: 2,
            rgb: vec![100; 12],
        };
        let settings = ImageQuality {
            contrast: 1.0,
            saturation: 1.0,
            gamma: 1.0,
            sharpening: 0.0,
            vignette: 0.0,
            grain: 0.0,
            exposure_stops: 0.0,
            seed: 1,
        };
        finish_image(&mut image, settings).unwrap();
        assert_eq!(image.rgb, vec![100; 12]);
    }

    #[test]
    fn invalid_image_and_settings_are_rejected() {
        let mut malformed = GeneratedImage {
            width: 2,
            height: 2,
            rgb: vec![0; 3],
        };
        assert_eq!(
            finish_image(&mut malformed, ImageQuality::default()),
            Err(ImageQualityError::InvalidImage)
        );
        let mut image = GeneratedImage {
            width: 1,
            height: 1,
            rgb: vec![0; 3],
        };
        let invalid = ImageQuality {
            gamma: 0.0,
            ..ImageQuality::default()
        };
        assert_eq!(
            finish_image(&mut image, invalid),
            Err(ImageQualityError::InvalidSettings)
        );
    }

    #[test]
    fn grain_changes_with_seed_but_is_repeatable() {
        let mut a = GeneratedImage {
            width: 4,
            height: 4,
            rgb: vec![120; 48],
        };
        let mut b = a.clone();
        let mut c = a.clone();
        finish_image(
            &mut a,
            ImageQuality {
                seed: 1,
                ..ImageQuality::default()
            },
        )
        .unwrap();
        finish_image(
            &mut b,
            ImageQuality {
                seed: 1,
                ..ImageQuality::default()
            },
        )
        .unwrap();
        finish_image(
            &mut c,
            ImageQuality {
                seed: 2,
                ..ImageQuality::default()
            },
        )
        .unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
