//! Deterministic multi-scale scalar field sampled on demand.
//!
//! The field stores only a seed and a small configuration. Values are
//! reconstructed from lattice hashes; no dense field volume is allocated.

use crate::splitmix64;

pub const MAX_FIELD_OCTAVES: u8 = 8;
pub const MAX_FIELD_FREQUENCY: u32 = 256;
const GRADIENT_EPSILON: f64 = 1.0 / 16_384.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldConfig {
    pub octaves: u8,
    pub base_frequency: u32,
    pub persistence: f64,
    pub strength: f64,
}

impl FieldConfig {
    pub fn new(
        octaves: u8,
        base_frequency: u32,
        persistence: f64,
        strength: f64,
    ) -> Result<Self, FieldError> {
        if octaves == 0 || octaves > MAX_FIELD_OCTAVES {
            return Err(FieldError::InvalidOctaves);
        }
        if base_frequency == 0 || base_frequency > MAX_FIELD_FREQUENCY {
            return Err(FieldError::InvalidFrequency);
        }
        if !persistence.is_finite() || !(0.0..=1.0).contains(&persistence) {
            return Err(FieldError::InvalidPersistence);
        }
        if !strength.is_finite() || !(0.0..=1.0).contains(&strength) {
            return Err(FieldError::InvalidStrength);
        }
        Ok(Self {
            octaves,
            base_frequency,
            persistence,
            strength,
        })
    }
}

impl Default for FieldConfig {
    fn default() -> Self {
        Self {
            octaves: 4,
            base_frequency: 4,
            persistence: 0.5,
            strength: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldError {
    InvalidPosition,
    InvalidOctaves,
    InvalidFrequency,
    InvalidPersistence,
    InvalidStrength,
}

impl std::fmt::Display for FieldError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::InvalidPosition => "field position must contain finite coordinates in [0, 1]",
            Self::InvalidOctaves => "field octaves must be in 1..=8",
            Self::InvalidFrequency => "base field frequency must be in 1..=256",
            Self::InvalidPersistence => "field persistence must be finite and in [0, 1]",
            Self::InvalidStrength => "field strength must be finite and in [0, 1]",
        };
        f.write_str(message)
    }
}

impl std::error::Error for FieldError {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldSample {
    /// Scalar potential, bounded to [-1, 1].
    pub potential: f64,
    /// Central-difference gradient of the scalar potential.
    pub gradient: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MultiFieldSample {
    /// Four independently seeded scalar channels, each with its own gradient.
    pub channels: [FieldSample; 4],
}

#[derive(Debug, Clone, Copy)]
pub struct NumericField {
    seed: u64,
    config: FieldConfig,
}

impl NumericField {
    pub fn new(seed: u64) -> Self {
        Self::with_config(seed, FieldConfig::default())
            .expect("default field configuration is valid")
    }

    pub fn with_config(seed: u64, config: FieldConfig) -> Result<Self, FieldError> {
        // Revalidate public struct fields to prevent invalid direct construction.
        FieldConfig::new(
            config.octaves,
            config.base_frequency,
            config.persistence,
            config.strength,
        )?;
        Ok(Self { seed, config })
    }

    pub fn config(&self) -> FieldConfig {
        self.config
    }

    /// Samples four deterministic, decorrelated channels without storing a field volume.
    pub fn sample_channels(&self, position: [f64; 3]) -> Result<MultiFieldSample, FieldError> {
        let mut channels = [FieldSample {
            potential: 0.0,
            gradient: [0.0; 3],
        }; 4];
        for (index, channel) in channels.iter_mut().enumerate() {
            let seed = self.seed ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            *channel = Self::with_config(seed, self.config)?.sample(position)?;
        }
        Ok(MultiFieldSample { channels })
    }

    pub fn sample(&self, position: [f64; 3]) -> Result<FieldSample, FieldError> {
        if position
            .iter()
            .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
        {
            return Err(FieldError::InvalidPosition);
        }
        let potential = self.potential(position);
        let mut gradient = [0.0; 3];
        for axis in 0..3 {
            let mut lower = position;
            let mut upper = position;
            lower[axis] = (lower[axis] - GRADIENT_EPSILON).max(0.0);
            upper[axis] = (upper[axis] + GRADIENT_EPSILON).min(1.0);
            let distance = upper[axis] - lower[axis];
            if distance > 0.0 {
                gradient[axis] = ((self.potential(upper) - self.potential(lower)) / distance)
                    .clamp(-4096.0, 4096.0);
            }
        }
        Ok(FieldSample {
            potential: potential.clamp(-1.0, 1.0),
            gradient,
        })
    }

    fn potential(&self, position: [f64; 3]) -> f64 {
        let mut amplitude = 1.0;
        let mut frequency = self.config.base_frequency;
        let mut total = 0.0;
        let mut normalizer = 0.0;
        for octave in 0..self.config.octaves {
            let octave_seed = self.seed ^ (octave as u64).wrapping_mul(0xD1B5_4A32_D192_ED03);
            total += value_noise(octave_seed, position, frequency) * amplitude;
            normalizer += amplitude;
            amplitude *= self.config.persistence;
            frequency = frequency.saturating_mul(2);
        }
        if normalizer == 0.0 {
            0.0
        } else {
            (total / normalizer * self.config.strength).clamp(-1.0, 1.0)
        }
    }
}

fn value_noise(seed: u64, position: [f64; 3], frequency: u32) -> f64 {
    let scaled = [
        position[0] * frequency as f64,
        position[1] * frequency as f64,
        position[2] * frequency as f64,
    ];
    let base = [
        scaled[0].floor() as i64,
        scaled[1].floor() as i64,
        scaled[2].floor() as i64,
    ];
    let fraction = [
        smoothstep(scaled[0] - base[0] as f64),
        smoothstep(scaled[1] - base[1] as f64),
        smoothstep(scaled[2] - base[2] as f64),
    ];
    let mut corners = [[[0.0; 2]; 2]; 2];
    for (x, plane) in corners.iter_mut().enumerate() {
        for (y, row) in plane.iter_mut().enumerate() {
            for (z, value) in row.iter_mut().enumerate() {
                *value = lattice_value(
                    seed,
                    base[0] + x as i64,
                    base[1] + y as i64,
                    base[2] + z as i64,
                );
            }
        }
    }
    let mut z_values = [[0.0; 2]; 2];
    for x in 0..2 {
        for y in 0..2 {
            z_values[x][y] = lerp(corners[x][y][0], corners[x][y][1], fraction[2]);
        }
    }
    let y_values = [
        lerp(z_values[0][0], z_values[0][1], fraction[1]),
        lerp(z_values[1][0], z_values[1][1], fraction[1]),
    ];
    lerp(y_values[0], y_values[1], fraction[0])
}

fn lattice_value(seed: u64, x: i64, y: i64, z: i64) -> f64 {
    let key = seed
        ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (z as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    let bits = splitmix64(key) >> 11;
    (bits as f64 / ((1_u64 << 53) as f64)).mul_add(2.0, -1.0)
}

fn smoothstep(value: f64) -> f64 {
    value * value * (3.0 - 2.0 * value)
}

fn lerp(first: f64, second: f64, amount: f64) -> f64 {
    first + (second - first) * amount
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_and_position_produce_same_sample() {
        let a = NumericField::new(17).sample([0.2, 0.4, 0.8]).unwrap();
        let b = NumericField::new(17).sample([0.2, 0.4, 0.8]).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn seed_and_position_change_the_field() {
        let baseline = NumericField::new(17).sample([0.2, 0.4, 0.8]).unwrap();
        let other_seed = NumericField::new(18).sample([0.2, 0.4, 0.8]).unwrap();
        let other_position = NumericField::new(17).sample([0.21, 0.4, 0.8]).unwrap();
        assert_ne!(baseline, other_seed);
        assert_ne!(baseline, other_position);
    }

    #[test]
    fn field_is_bounded_and_gradient_is_finite() {
        let field = NumericField::new(123);
        for point in [
            [0.0, 0.0, 0.0],
            [0.5, 0.5, 0.5],
            [1.0, 1.0, 1.0],
            [0.01, 0.99, 0.45],
        ] {
            let sample = field.sample(point).unwrap();
            assert!((-1.0..=1.0).contains(&sample.potential));
            assert!(sample
                .gradient
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 4096.0));
        }
    }

    #[test]
    fn invalid_positions_are_rejected() {
        let field = NumericField::new(1);
        for point in [
            [-0.1, 0.0, 0.0],
            [1.1, 0.0, 0.0],
            [f64::NAN, 0.0, 0.0],
            [0.0, f64::INFINITY, 0.0],
        ] {
            assert_eq!(field.sample(point), Err(FieldError::InvalidPosition));
        }
    }

    #[test]
    fn configuration_is_validated() {
        assert_eq!(
            FieldConfig::new(0, 4, 0.5, 1.0),
            Err(FieldError::InvalidOctaves)
        );
        assert_eq!(
            FieldConfig::new(9, 4, 0.5, 1.0),
            Err(FieldError::InvalidOctaves)
        );
        assert_eq!(
            FieldConfig::new(4, 0, 0.5, 1.0),
            Err(FieldError::InvalidFrequency)
        );
        assert_eq!(
            FieldConfig::new(4, 4, f64::NAN, 1.0),
            Err(FieldError::InvalidPersistence)
        );
        assert_eq!(
            FieldConfig::new(4, 4, 0.5, 1.1),
            Err(FieldError::InvalidStrength)
        );
    }

    #[test]
    fn zero_strength_produces_zero_potential_and_gradient() {
        let config = FieldConfig::new(4, 4, 0.5, 0.0).unwrap();
        let sample = NumericField::with_config(99, config)
            .unwrap()
            .sample([0.3, 0.6, 0.9])
            .unwrap();
        assert_eq!(sample.potential, 0.0);
        assert_eq!(sample.gradient, [0.0; 3]);
    }

    #[test]
    fn octave_count_changes_multiscale_structure() {
        let one = NumericField::with_config(55, FieldConfig::new(1, 3, 0.5, 1.0).unwrap())
            .unwrap()
            .sample([0.27, 0.41, 0.63])
            .unwrap();
        let many = NumericField::with_config(55, FieldConfig::new(5, 3, 0.5, 1.0).unwrap())
            .unwrap()
            .sample([0.27, 0.41, 0.63])
            .unwrap();
        assert_ne!(one.potential, many.potential);
    }
    #[test]
    fn four_field_channels_are_finite_bounded_and_deterministic() {
        let field = NumericField::new(41);
        let first = field.sample_channels([0.2, 0.4, 0.6]).unwrap();
        let second = field.sample_channels([0.2, 0.4, 0.6]).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.channels.len(), 4);
        assert!(first.channels.iter().all(|channel| {
            (-1.0..=1.0).contains(&channel.potential)
                && channel.gradient.iter().all(|value| value.is_finite())
        }));
        assert_ne!(first.channels[0].potential, first.channels[1].potential);
    }
}
