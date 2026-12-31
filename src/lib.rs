//! DYNO BOX numerical foundation and sparse particle dynamics.
//!
//! This module defines a compact logical address space and deterministic,
//! on-demand numerical coordinates. It does not allocate 100 trillion
//! particle records or claim that later intelligence/generation exists.

use std::error::Error;
use std::fmt;

mod field;
pub mod generation;
pub mod image_engine;
pub mod language;
mod learning;
mod living;
mod particle;
mod pattern;
pub mod reasoning;
mod self_org;
pub mod video_engine;

pub use field::{
    FieldConfig, FieldError, FieldSample, MultiFieldSample, NumericField, MAX_FIELD_FREQUENCY,
    MAX_FIELD_OCTAVES,
};
pub use generation::{
    encode_gif_frames, generate_html_app, generate_obj_heightfield, render_gif, render_image,
    render_wav, AudioSpec, GeneratedImage, GenerationError, MAX_AUDIO_DURATION_MS,
    MAX_AUDIO_SAMPLE_RATE, MAX_IMAGE_EDGE, MAX_IMAGE_PIXELS, MAX_MESH_SEGMENTS, MAX_VIDEO_EDGE,
    MAX_VIDEO_FRAMES,
};
pub use image_engine::{
    generate_image_from_prompt, ImageGenerationReport, ImagePromptError, ImageScene, ImageStyle,
    MAX_IMAGE_PROMPT_BYTES,
};
pub use language::{
    Language, LanguageEngine, LanguageError, LanguageResponse, ResponseKind,
    MAX_LANGUAGE_ANSWER_BYTES, MAX_LANGUAGE_FACTS, MAX_LANGUAGE_INPUT_BYTES,
    MAX_LANGUAGE_KEY_BYTES,
};
pub use video_engine::{generate_video_from_prompt, VideoGenerationError, VideoGenerationReport};

pub use learning::{
    LearningConfig, LearningCore, LearningError, TrainingReport, TrainingSample,
    MAX_LEARNING_PARAMETERS, MAX_TRAINING_BATCH,
};
pub use living::{
    adaptive_activate, compress_bytes, connect_active_lattice_neighbours, decompress_bytes,
    lattice_neighbours, ActivationPolicy, ActivationReport, CompressionError, LivingError,
    MemorySnapshot, UniverseMemory, MAX_ARCHIVE_BYTES, MAX_MEMORY_PROPERTIES, MAX_MEMORY_RECORDS,
};
pub use particle::{
    ParticleError, ParticleIdentity, ParticleProperties, ParticleState, ParticleUniverse,
    ParticleUniverseConfig, DEFAULT_MAX_ACTIVE_PARTICLES, MAX_CONNECTIONS_PER_PARTICLE,
    MAX_PARTICLE_PROPERTIES, MAX_PROPERTY_KEY_BYTES, MAX_TIME_STEP,
};
pub use pattern::{
    describe_particle, learn_active_patterns, rank_active_by_pattern, ConsolidationReport,
    PatternCandidate, PatternDescriptor, PatternError, PatternLearningPolicy,
    PatternLearningReport, PatternMatch, PatternMemory, PatternPrototype, MAX_PATTERN_BATCH,
    MAX_PATTERN_CAPACITY, MAX_PATTERN_QUERY_RESULTS, PATTERN_FEATURES,
};
pub use reasoning::{
    evaluate_expression, Comparison, Conclusion, InferenceRule, InferenceStep, Premise, Reasoner,
    ReasoningError, ReasoningReport, MAX_EXPRESSION_BYTES, MAX_REASONING_FACTS,
    MAX_REASONING_KEY_BYTES, MAX_REASONING_PREMISES, MAX_REASONING_ROUNDS, MAX_REASONING_RULES,
};
pub use self_org::{
    advance_universe_cycle, audit_universe, repair_dangling_connections, self_organize, ClockPulse,
    IntegrityReport, MultiScaleClock, OrganizationError, OrganizationReport,
    SelfOrganizationPolicy, UniverseCycleError, UniverseCycleReport, MAX_CONNECTION_DECAY,
    MAX_LEARNING_RATE,
};

/// Maximum number of logical addresses in a universe. Addresses are zero-based,
/// so the largest valid address is [`MAX_LOGICAL_ADDRESS`].
pub const MAX_LOGICAL_PARTICLES: u64 = 100_000_000_000_000;
/// Largest address in the default 100-trillion-address universe.
pub const MAX_LOGICAL_ADDRESS: u64 = MAX_LOGICAL_PARTICLES - 1;
pub const LATTICE_SIDE: u32 = 46_416;
pub const NUMERIC_DIMENSIONS: usize = 128;

const PLANE_SIZE: u64 = (LATTICE_SIDE as u64) * (LATTICE_SIDE as u64);
const ADDRESS_SPACE_CAPACITY: u64 =
    (LATTICE_SIDE as u64) * (LATTICE_SIDE as u64) * (LATTICE_SIDE as u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericError {
    EmptyUniverse,
    UniverseTooLarge,
    AddressOutOfRange,
    CoordinateOutOfRange,
    ArithmeticOverflow,
    TypeMismatch,
    NonFiniteValue,
}

impl fmt::Display for NumericError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::EmptyUniverse => "logical particle count must be greater than zero",
            Self::UniverseTooLarge => {
                "logical particle count exceeds the supported 100-trillion range"
            }
            Self::AddressOutOfRange => "particle address is outside this universe",
            Self::CoordinateOutOfRange => {
                "lattice coordinate is outside the cubic lattice or universe"
            }
            Self::ArithmeticOverflow => "numeric arithmetic overflow",
            Self::TypeMismatch => "numeric operands must have the same numeric type",
            Self::NonFiniteValue => "NaN and infinite values are not valid universe values",
        };
        f.write_str(message)
    }
}

impl Error for NumericError {}

/// Supported numeric representations. Arithmetic is checked and type-preserving.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumericValue {
    Signed(i64),
    Unsigned(u64),
    Decimal(f64),
    Complex { real: f64, imaginary: f64 },
}

impl NumericValue {
    pub fn validate(self) -> Result<Self, NumericError> {
        match self {
            Self::Decimal(value) if !value.is_finite() => Err(NumericError::NonFiniteValue),
            Self::Complex { real, imaginary } if !real.is_finite() || !imaginary.is_finite() => {
                Err(NumericError::NonFiniteValue)
            }
            _ => Ok(self),
        }
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, NumericError> {
        let result = match (self.validate()?, rhs.validate()?) {
            (Self::Signed(a), Self::Signed(b)) => {
                Self::Signed(a.checked_add(b).ok_or(NumericError::ArithmeticOverflow)?)
            }
            (Self::Unsigned(a), Self::Unsigned(b)) => {
                Self::Unsigned(a.checked_add(b).ok_or(NumericError::ArithmeticOverflow)?)
            }
            (Self::Decimal(a), Self::Decimal(b)) => Self::Decimal(a + b),
            (
                Self::Complex {
                    real: ar,
                    imaginary: ai,
                },
                Self::Complex {
                    real: br,
                    imaginary: bi,
                },
            ) => Self::Complex {
                real: ar + br,
                imaginary: ai + bi,
            },
            _ => return Err(NumericError::TypeMismatch),
        };
        result.validate()
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, NumericError> {
        let result = match (self.validate()?, rhs.validate()?) {
            (Self::Signed(a), Self::Signed(b)) => {
                Self::Signed(a.checked_mul(b).ok_or(NumericError::ArithmeticOverflow)?)
            }
            (Self::Unsigned(a), Self::Unsigned(b)) => {
                Self::Unsigned(a.checked_mul(b).ok_or(NumericError::ArithmeticOverflow)?)
            }
            (Self::Decimal(a), Self::Decimal(b)) => Self::Decimal(a * b),
            (
                Self::Complex {
                    real: ar,
                    imaginary: ai,
                },
                Self::Complex {
                    real: br,
                    imaginary: bi,
                },
            ) => Self::Complex {
                real: ar * br - ai * bi,
                imaginary: ar * bi + ai * br,
            },
            _ => return Err(NumericError::TypeMismatch),
        };
        result.validate()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatticeCoordinate {
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UniverseConfig {
    logical_particle_count: u64,
}

impl UniverseConfig {
    pub fn new(logical_particle_count: u64) -> Result<Self, NumericError> {
        if logical_particle_count == 0 {
            return Err(NumericError::EmptyUniverse);
        }
        if logical_particle_count > MAX_LOGICAL_PARTICLES {
            return Err(NumericError::UniverseTooLarge);
        }
        Ok(Self {
            logical_particle_count,
        })
    }

    pub const fn logical_particle_count(self) -> u64 {
        self.logical_particle_count
    }
}

/// Deterministic numeric foundation with no per-particle allocation.
#[derive(Debug, Clone, Copy)]
pub struct NumericCore {
    seed: u64,
    config: UniverseConfig,
}

impl NumericCore {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            config: UniverseConfig {
                logical_particle_count: MAX_LOGICAL_PARTICLES,
            },
        }
    }

    pub fn with_config(seed: u64, config: UniverseConfig) -> Self {
        Self { seed, config }
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn config(&self) -> UniverseConfig {
        self.config
    }

    /// Maps a zero-based logical address to its row-major cubic-lattice cell.
    ///
    /// The configured universe contains addresses in `0..logical_particle_count`.
    /// Coordinates are unique for every valid address; unused cells at the end
    /// of the cubic lattice are rejected by [`Self::coordinate_to_address`].
    pub fn address_to_coordinate(&self, address: u64) -> Result<LatticeCoordinate, NumericError> {
        if address >= self.config.logical_particle_count {
            return Err(NumericError::AddressOutOfRange);
        }

        let z = address / PLANE_SIZE;
        let remainder = address % PLANE_SIZE;
        let y = remainder / LATTICE_SIDE as u64;
        let x = remainder % LATTICE_SIDE as u64;

        Ok(LatticeCoordinate {
            x: u32::try_from(x).map_err(|_| NumericError::ArithmeticOverflow)?,
            y: u32::try_from(y).map_err(|_| NumericError::ArithmeticOverflow)?,
            z: u32::try_from(z).map_err(|_| NumericError::ArithmeticOverflow)?,
        })
    }

    /// Reverses [`Self::address_to_coordinate`], rejecting lattice cells that
    /// are outside this configured universe.
    pub fn coordinate_to_address(
        &self,
        coordinate: LatticeCoordinate,
    ) -> Result<u64, NumericError> {
        let side = LATTICE_SIDE;
        if coordinate.x >= side || coordinate.y >= side || coordinate.z >= side {
            return Err(NumericError::CoordinateOutOfRange);
        }

        let address = u64::from(coordinate.z)
            .checked_mul(PLANE_SIZE)
            .and_then(|value| {
                u64::from(coordinate.y)
                    .checked_mul(u64::from(side))
                    .and_then(|row| value.checked_add(row))
            })
            .and_then(|value| value.checked_add(u64::from(coordinate.x)))
            .ok_or(NumericError::CoordinateOutOfRange)?;

        if address >= self.config.logical_particle_count {
            return Err(NumericError::CoordinateOutOfRange);
        }
        Ok(address)
    }

    /// Generates a stable 128-dimensional vector for an address on demand.
    /// The vector is derived from the seed and address; it is not stored.
    pub fn coordinate_vector(
        &self,
        address: u64,
    ) -> Result<[f64; NUMERIC_DIMENSIONS], NumericError> {
        if address >= self.config.logical_particle_count {
            return Err(NumericError::AddressOutOfRange);
        }

        let mut vector = [0.0; NUMERIC_DIMENSIONS];
        for (dimension, value) in vector.iter_mut().enumerate() {
            let key = self.seed
                ^ address.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (dimension as u64).wrapping_mul(0xD1B5_4A32_D192_ED03);
            let bits = splitmix64(key) >> 11;
            let unit = bits as f64 / ((1_u64 << 53) as f64);
            *value = unit.mul_add(2.0, -1.0);
        }
        Ok(vector)
    }

    /// Produces a deterministic unsigned seed value for a logical particle.
    pub fn generated_value(&self, address: u64) -> Result<NumericValue, NumericError> {
        if address >= self.config.logical_particle_count {
            return Err(NumericError::AddressOutOfRange);
        }
        Ok(NumericValue::Unsigned(splitmix64(
            self.seed ^ address.wrapping_mul(0xA24B_AED4_963E_E407),
        )))
    }
}

pub const fn lattice_capacity() -> u64 {
    ADDRESS_SPACE_CAPACITY
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lattice_capacity_covers_one_hundred_trillion_addresses() {
        assert!(lattice_capacity() >= MAX_LOGICAL_PARTICLES);
        assert_eq!(LATTICE_SIDE, 46_416);
    }

    #[test]
    fn first_and_last_addresses_round_trip() {
        let core = NumericCore::new(7);
        for address in [0, 1, 46_415, 46_416, 2_154_045_056, MAX_LOGICAL_ADDRESS] {
            let coordinate = core.address_to_coordinate(address).unwrap();
            assert_eq!(core.coordinate_to_address(coordinate).unwrap(), address);
        }
    }

    #[test]
    fn one_million_sequential_addresses_round_trip() {
        let core = NumericCore::new(11);
        for address in 0..1_000_000 {
            let coordinate = core.address_to_coordinate(address).unwrap();
            assert_eq!(core.coordinate_to_address(coordinate).unwrap(), address);
        }
    }

    #[test]
    fn deterministic_coordinates_repeat_for_same_seed_and_address() {
        let first = NumericCore::new(123).coordinate_vector(98_765).unwrap();
        let second = NumericCore::new(123).coordinate_vector(98_765).unwrap();
        assert_eq!(first, second);
        assert!(first
            .iter()
            .all(|value| value.is_finite() && (-1.0..1.0).contains(value)));
    }

    #[test]
    fn different_seeds_change_generated_coordinates() {
        let first = NumericCore::new(1).coordinate_vector(42).unwrap();
        let second = NumericCore::new(2).coordinate_vector(42).unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn generated_values_are_reproducible() {
        let core = NumericCore::new(99);
        assert_eq!(
            core.generated_value(1234).unwrap(),
            core.generated_value(1234).unwrap()
        );
    }

    #[test]
    fn invalid_addresses_are_rejected() {
        let core = NumericCore::new(0);
        assert_eq!(
            core.address_to_coordinate(MAX_LOGICAL_PARTICLES),
            Err(NumericError::AddressOutOfRange)
        );
    }

    #[test]
    fn custom_universe_bounds_are_enforced() {
        assert_eq!(UniverseConfig::new(0), Err(NumericError::EmptyUniverse));
        assert_eq!(
            UniverseConfig::new(MAX_LOGICAL_PARTICLES + 1),
            Err(NumericError::UniverseTooLarge)
        );
        let core = NumericCore::with_config(0, UniverseConfig::new(10).unwrap());
        assert_eq!(core.config().logical_particle_count(), 10);
        assert_eq!(
            core.generated_value(10),
            Err(NumericError::AddressOutOfRange)
        );
        assert_eq!(
            core.coordinate_to_address(LatticeCoordinate { x: 10, y: 0, z: 0 }),
            Err(NumericError::CoordinateOutOfRange)
        );
    }

    #[test]
    fn row_major_lattice_boundaries_are_reversible() {
        let core = NumericCore::new(0);
        for (address, expected) in [
            (0, LatticeCoordinate { x: 0, y: 0, z: 0 }),
            (
                u64::from(LATTICE_SIDE - 1),
                LatticeCoordinate {
                    x: LATTICE_SIDE - 1,
                    y: 0,
                    z: 0,
                },
            ),
            (
                u64::from(LATTICE_SIDE),
                LatticeCoordinate { x: 0, y: 1, z: 0 },
            ),
            (PLANE_SIZE, LatticeCoordinate { x: 0, y: 0, z: 1 }),
            (
                MAX_LOGICAL_ADDRESS,
                core.address_to_coordinate(MAX_LOGICAL_ADDRESS).unwrap(),
            ),
        ] {
            assert_eq!(core.address_to_coordinate(address).unwrap(), expected);
            assert_eq!(core.coordinate_to_address(expected).unwrap(), address);
        }
    }

    #[test]
    fn invalid_lattice_coordinates_are_rejected_without_overflow() {
        let core = NumericCore::new(0);
        for coordinate in [
            LatticeCoordinate {
                x: u32::MAX,
                y: u32::MAX,
                z: u32::MAX,
            },
            LatticeCoordinate {
                x: 0,
                y: 0,
                z: LATTICE_SIDE,
            },
        ] {
            assert_eq!(
                core.coordinate_to_address(coordinate),
                Err(NumericError::CoordinateOutOfRange)
            );
        }
    }

    #[test]
    fn sampled_addresses_are_unique_reversible_and_deterministic() {
        let core = NumericCore::new(42);
        let mut seen = std::collections::HashSet::new();
        let mut state = 0xA5A5_1234_9876_FEDC_u64;
        for _ in 0..100_000 {
            state = splitmix64(state);
            let address = state % MAX_LOGICAL_PARTICLES;
            let coordinate = core.address_to_coordinate(address).unwrap();
            assert!(seen.insert((coordinate.x, coordinate.y, coordinate.z)));
            assert_eq!(core.address_to_coordinate(address).unwrap(), coordinate);
            assert_eq!(core.coordinate_to_address(coordinate).unwrap(), address);
        }
    }

    #[test]
    fn numeric_arithmetic_is_checked_and_type_preserving() {
        assert_eq!(
            NumericValue::Signed(4)
                .checked_add(NumericValue::Signed(5))
                .unwrap(),
            NumericValue::Signed(9)
        );
        assert_eq!(
            NumericValue::Unsigned(3)
                .checked_mul(NumericValue::Unsigned(7))
                .unwrap(),
            NumericValue::Unsigned(21)
        );
        assert_eq!(
            NumericValue::Decimal(1.5)
                .checked_add(NumericValue::Decimal(2.0))
                .unwrap(),
            NumericValue::Decimal(3.5)
        );
        assert_eq!(
            NumericValue::Complex {
                real: 1.0,
                imaginary: 2.0
            }
            .checked_mul(NumericValue::Complex {
                real: 3.0,
                imaginary: 4.0
            })
            .unwrap(),
            NumericValue::Complex {
                real: -5.0,
                imaginary: 10.0
            }
        );
    }

    #[test]
    fn numeric_errors_are_reported() {
        assert_eq!(
            NumericValue::Signed(i64::MAX).checked_add(NumericValue::Signed(1)),
            Err(NumericError::ArithmeticOverflow)
        );
        assert_eq!(
            NumericValue::Signed(1).checked_add(NumericValue::Unsigned(1)),
            Err(NumericError::TypeMismatch)
        );
        assert_eq!(
            NumericValue::Decimal(f64::NAN).validate(),
            Err(NumericError::NonFiniteValue)
        );
    }
}
