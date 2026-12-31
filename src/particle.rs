//! Sparse, deterministic on-demand particle activation and evolution.
//!
//! Logical addresses can span 100 trillion identities, while only explicitly
//! activated particles occupy memory. This is a bounded simulation, not a
//! claim that all logical particles move simultaneously.

use std::collections::BTreeMap;

use crate::{NumericCore, NumericError, MAX_LOGICAL_PARTICLES};

pub const DEFAULT_MAX_ACTIVE_PARTICLES: usize = 100_000;
pub const MAX_TIME_STEP: f64 = 0.1;
const DAMPING: f64 = 0.995;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleError {
    Numeric(NumericError),
    InvalidTimeStep,
    InvalidState,
    AlreadyActive,
    NotActive,
    ActiveCapacityReached,
    AgeOverflow,
}

impl From<NumericError> for ParticleError {
    fn from(error: NumericError) -> Self {
        Self::Numeric(error)
    }
}

impl std::fmt::Display for ParticleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Numeric(error) => write!(f, "{error}"),
            Self::InvalidTimeStep => write!(f, "time step must be finite and in (0, 0.1]"),
            Self::InvalidState => write!(f, "particle state contains a non-finite value"),
            Self::AlreadyActive => write!(f, "particle is already active"),
            Self::NotActive => write!(f, "particle is not active"),
            Self::ActiveCapacityReached => write!(f, "active particle capacity reached"),
            Self::AgeOverflow => write!(f, "particle age counter overflow"),
        }
    }
}

impl std::error::Error for ParticleError {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleState {
    pub address: u64,
    /// Wrapped normalized position in the unit cube.
    pub position: [f64; 3],
    /// Per-axis velocity in normalized lattice units per simulation step.
    pub velocity: [f64; 3],
    /// Deterministic scalar carried by this particle.
    pub value: f64,
    /// Accumulated kinetic energy.
    pub energy: f64,
    /// Number of successful simulation steps.
    pub age: u64,
}

impl ParticleState {
    pub fn validate(&self) -> Result<(), ParticleError> {
        if self.position.iter().any(|v| !v.is_finite())
            || self.velocity.iter().any(|v| !v.is_finite())
            || !self.value.is_finite()
            || !self.energy.is_finite()
            || self.position.iter().any(|v| !(0.0..1.0).contains(v))
            || self.energy < 0.0
        {
            return Err(ParticleError::InvalidState);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParticleUniverseConfig {
    pub max_active_particles: usize,
}

impl ParticleUniverseConfig {
    pub fn new(max_active_particles: usize) -> Result<Self, ParticleError> {
        if max_active_particles == 0 {
            return Err(ParticleError::ActiveCapacityReached);
        }
        Ok(Self { max_active_particles })
    }
}

#[derive(Debug, Clone)]
pub struct ParticleUniverse {
    core: NumericCore,
    config: ParticleUniverseConfig,
    active: BTreeMap<u64, ParticleState>,
}

impl ParticleUniverse {
    pub fn new(core: NumericCore) -> Self {
        Self::with_config(
            core,
            ParticleUniverseConfig {
                max_active_particles: DEFAULT_MAX_ACTIVE_PARTICLES,
            },
        )
    }

    pub fn with_config(core: NumericCore, config: ParticleUniverseConfig) -> Self {
        Self {
            core,
            config,
            active: BTreeMap::new(),
        }
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn max_active_particles(&self) -> usize {
        self.config.max_active_particles
    }

    pub fn get(&self, address: u64) -> Option<&ParticleState> {
        self.active.get(&address)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&u64, &ParticleState)> {
        self.active.iter()
    }

    /// Materializes exactly one logical particle from its deterministic address.
    pub fn activate(&mut self, address: u64) -> Result<&ParticleState, ParticleError> {
        if address >= self.core.config().logical_particle_count {
            return Err(ParticleError::Numeric(NumericError::AddressOutOfRange));
        }
        if self.active.contains_key(&address) {
            return Err(ParticleError::AlreadyActive);
        }
        if self.active.len() >= self.config.max_active_particles {
            return Err(ParticleError::ActiveCapacityReached);
        }

        let coordinate = self.core.address_to_coordinate(address)?;
        let vector = self.core.coordinate_vector(address)?;
        let generated = self.core.generated_value(address)?;
        let value = match generated {
            crate::NumericValue::Unsigned(number) => {
                number as f64 / u64::MAX as f64
            }
            _ => return Err(ParticleError::InvalidState),
        };

        let side = crate::LATTICE_SIDE as f64;
        let state = ParticleState {
            address,
            position: [
                coordinate.x as f64 / side,
                coordinate.y as f64 / side,
                coordinate.z as f64 / side,
            ],
            velocity: [vector[0] * 0.01, vector[1] * 0.01, vector[2] * 0.01],
            value,
            energy: 0.0,
            age: 0,
        };
        state.validate()?;
        self.active.insert(address, state);
        Ok(self.active.get(&address).expect("particle was inserted"))
    }

    pub fn deactivate(&mut self, address: u64) -> Result<ParticleState, ParticleError> {
        self.active.remove(&address).ok_or(ParticleError::NotActive)
    }

    /// Advances only active particles. The update is transactional: if any
    /// candidate state is invalid, no particle is changed for this step.
    pub fn step(&mut self, delta_time: f64) -> Result<(), ParticleError> {
        if !delta_time.is_finite() || delta_time <= 0.0 || delta_time > MAX_TIME_STEP {
            return Err(ParticleError::InvalidTimeStep);
        }

        let mut next = self.active.clone();
        for (address, state) in &mut next {
            let field = self.core.coordinate_vector(*address)?;
            let mut speed_squared = 0.0;
            for axis in 0..3 {
                let acceleration = field[axis] * 0.02;
                state.velocity[axis] =
                    (state.velocity[axis] + acceleration * delta_time) * DAMPING;
                state.position[axis] =
                    (state.position[axis] + state.velocity[axis] * delta_time).rem_euclid(1.0);
                speed_squared += state.velocity[axis] * state.velocity[axis];
            }
            state.energy = 0.5 * speed_squared;
            state.age = state.age.checked_add(1).ok_or(ParticleError::AgeOverflow)?;
            state.validate()?;
        }
        self.active = next;
        Ok(())
    }
}
