use crate::{NumericCore, NumericError, NumericValue};
use std::collections::BTreeMap;

pub const DEFAULT_MAX_ACTIVE_PARTICLES: usize = 100_000;
pub const MAX_TIME_STEP: f64 = 0.1;
pub const MAX_PARTICLE_PROPERTIES: usize = 32;
pub const MAX_PROPERTY_KEY_BYTES: usize = 32;
pub const MAX_CONNECTIONS_PER_PARTICLE: usize = 26;
const DAMPING: f64 = 0.995;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParticleIdentity {
    pub address: u64,
    /// Deterministic identifier signature; not a cryptographic credential.
    pub signature: [u64; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParticleProperties {
    values: BTreeMap<String, NumericValue>,
}

impl Default for ParticleProperties {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleProperties {
    pub fn new() -> Self {
        Self {
            values: BTreeMap::new(),
        }
    }
    pub fn len(&self) -> usize {
        self.values.len()
    }
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
    pub fn get(&self, key: &str) -> Option<NumericValue> {
        self.values.get(key).copied()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&str, NumericValue)> {
        self.values
            .iter()
            .map(|(key, value)| (key.as_str(), *value))
    }
    pub fn set(
        &mut self,
        key: &str,
        value: NumericValue,
    ) -> Result<Option<NumericValue>, ParticleError> {
        validate_property_key(key)?;
        value.validate().map_err(ParticleError::Numeric)?;
        if !self.values.contains_key(key) && self.values.len() >= MAX_PARTICLE_PROPERTIES {
            return Err(ParticleError::PropertyCapacityReached);
        }
        Ok(self.values.insert(key.to_owned(), value))
    }
    pub fn remove(&mut self, key: &str) -> Option<NumericValue> {
        self.values.remove(key)
    }
}

fn validate_property_key(key: &str) -> Result<(), ParticleError> {
    if key.is_empty()
        || key.len() > MAX_PROPERTY_KEY_BYTES
        || !key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
    {
        return Err(ParticleError::InvalidPropertyKey);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleError {
    Numeric(NumericError),
    InvalidTimeStep,
    InvalidState,
    AlreadyActive,
    NotActive,
    ActiveCapacityReached,
    AgeOverflow,
    InvalidPropertyKey,
    PropertyCapacityReached,
    InvalidConnection,
    DuplicateConnection,
    ConnectionCapacityReached,
    ConnectionNotFound,
}
impl From<NumericError> for ParticleError {
    fn from(error: NumericError) -> Self {
        Self::Numeric(error)
    }
}
impl std::fmt::Display for ParticleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Numeric(e) => write!(f, "{e}"),
            Self::InvalidTimeStep => write!(f, "time step must be finite and in (0, 0.1]"),
            Self::InvalidState => write!(f, "particle state contains an invalid value"),
            Self::AlreadyActive => write!(f, "particle is already active"),
            Self::NotActive => write!(f, "particle is not active"),
            Self::ActiveCapacityReached => write!(f, "active particle capacity reached"),
            Self::AgeOverflow => write!(f, "particle age counter overflow"),
            Self::InvalidPropertyKey => write!(
                f,
                "property key must be 1-32 lowercase ASCII characters, digits, '.', '_' or '-'"
            ),
            Self::PropertyCapacityReached => write!(f, "particle property capacity reached"),
            Self::InvalidConnection => write!(f, "connection endpoints or weight are invalid"),
            Self::DuplicateConnection => write!(f, "connection already exists"),
            Self::ConnectionCapacityReached => write!(f, "particle connection capacity reached"),
            Self::ConnectionNotFound => write!(f, "connection does not exist"),
        }
    }
}
impl std::error::Error for ParticleError {}

#[derive(Debug, Clone, PartialEq)]
pub struct ParticleState {
    pub identity: ParticleIdentity,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub value: f64,
    pub energy: f64,
    pub age: u64,
    pub properties: ParticleProperties,
}
impl ParticleState {
    pub fn address(&self) -> u64 {
        self.identity.address
    }
    pub fn validate(&self) -> Result<(), ParticleError> {
        if self
            .position
            .iter()
            .any(|v| !v.is_finite() || !(0.0..1.0).contains(v))
            || self.velocity.iter().any(|v| !v.is_finite())
            || !self.value.is_finite()
            || !self.energy.is_finite()
            || self.energy < 0.0
            || self.properties.len() > MAX_PARTICLE_PROPERTIES
        {
            return Err(ParticleError::InvalidState);
        }
        for (key, value) in self.properties.iter() {
            validate_property_key(key)?;
            value.validate().map_err(ParticleError::Numeric)?;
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
        Ok(Self {
            max_active_particles,
        })
    }
}

#[derive(Debug, Clone)]
pub struct ParticleUniverse {
    core: NumericCore,
    config: ParticleUniverseConfig,
    active: BTreeMap<u64, ParticleState>,
    connections: BTreeMap<(u64, u64), f64>,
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
            connections: BTreeMap::new(),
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
    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }
    pub fn connections(&self, address: u64) -> Vec<(u64, f64)> {
        self.connections
            .iter()
            .filter_map(|(&(a, b), &weight)| {
                if a == address {
                    Some((b, weight))
                } else if b == address {
                    Some((a, weight))
                } else {
                    None
                }
            })
            .collect()
    }
    pub fn connect(&mut self, first: u64, second: u64, weight: f64) -> Result<(), ParticleError> {
        if first == second
            || !weight.is_finite()
            || !(-1.0..=1.0).contains(&weight)
            || !self.active.contains_key(&first)
            || !self.active.contains_key(&second)
        {
            return Err(ParticleError::InvalidConnection);
        }
        let edge = if first < second {
            (first, second)
        } else {
            (second, first)
        };
        if self.connections.contains_key(&edge) {
            return Err(ParticleError::DuplicateConnection);
        }
        if self.connections(first).len() >= MAX_CONNECTIONS_PER_PARTICLE
            || self.connections(second).len() >= MAX_CONNECTIONS_PER_PARTICLE
        {
            return Err(ParticleError::ConnectionCapacityReached);
        }
        self.connections.insert(edge, weight);
        Ok(())
    }
    pub fn set_connection_weight(
        &mut self,
        first: u64,
        second: u64,
        weight: f64,
    ) -> Result<f64, ParticleError> {
        if !weight.is_finite() || !(-1.0..=1.0).contains(&weight) {
            return Err(ParticleError::InvalidConnection);
        }
        let edge = if first < second {
            (first, second)
        } else {
            (second, first)
        };
        let current = self
            .connections
            .get_mut(&edge)
            .ok_or(ParticleError::ConnectionNotFound)?;
        let previous = *current;
        *current = weight;
        Ok(previous)
    }
    pub fn disconnect(&mut self, first: u64, second: u64) -> Result<f64, ParticleError> {
        let edge = if first < second {
            (first, second)
        } else {
            (second, first)
        };
        self.connections
            .remove(&edge)
            .ok_or(ParticleError::ConnectionNotFound)
    }

    pub fn identity(&self, address: u64) -> Result<ParticleIdentity, ParticleError> {
        if address >= self.core.config().logical_particle_count {
            return Err(ParticleError::Numeric(NumericError::AddressOutOfRange));
        }
        let seed = self.core.seed();
        Ok(ParticleIdentity {
            address,
            signature: [
                crate::splitmix64(seed ^ address.wrapping_mul(0xA24B_AED4_963E_E407)),
                crate::splitmix64(seed.rotate_left(23) ^ address ^ 0xD1B5_4A32_D192_ED03),
            ],
        })
    }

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
        let value = match self.core.generated_value(address)? {
            NumericValue::Unsigned(n) => n as f64 / u64::MAX as f64,
            _ => return Err(ParticleError::InvalidState),
        };
        let side = crate::LATTICE_SIDE as f64;
        let state = ParticleState {
            identity: self.identity(address)?,
            position: [
                coordinate.x as f64 / side,
                coordinate.y as f64 / side,
                coordinate.z as f64 / side,
            ],
            velocity: [vector[0] * 0.01, vector[1] * 0.01, vector[2] * 0.01],
            value,
            energy: 0.0,
            age: 0,
            properties: ParticleProperties::new(),
        };
        state.validate()?;
        self.active.insert(address, state);
        Ok(self.active.get(&address).expect("particle was inserted"))
    }

    /// Restores a previously validated state into the sparse active set.
    pub fn restore_state(&mut self, state: ParticleState) -> Result<(), ParticleError> {
        state.validate()?;
        if state.identity.address >= self.core.config().logical_particle_count {
            return Err(ParticleError::Numeric(NumericError::AddressOutOfRange));
        }
        if state.identity != self.identity(state.identity.address)? {
            return Err(ParticleError::InvalidState);
        }
        if self.active.contains_key(&state.identity.address) {
            return Err(ParticleError::AlreadyActive);
        }
        if self.active.len() >= self.config.max_active_particles {
            return Err(ParticleError::ActiveCapacityReached);
        }
        self.active.insert(state.identity.address, state);
        Ok(())
    }

    pub fn set_property(
        &mut self,
        address: u64,
        key: &str,
        value: NumericValue,
    ) -> Result<Option<NumericValue>, ParticleError> {
        self.active
            .get_mut(&address)
            .ok_or(ParticleError::NotActive)?
            .properties
            .set(key, value)
    }
    pub fn remove_property(
        &mut self,
        address: u64,
        key: &str,
    ) -> Result<Option<NumericValue>, ParticleError> {
        validate_property_key(key)?;
        Ok(self
            .active
            .get_mut(&address)
            .ok_or(ParticleError::NotActive)?
            .properties
            .remove(key))
    }
    pub fn deactivate(&mut self, address: u64) -> Result<ParticleState, ParticleError> {
        let state = self
            .active
            .remove(&address)
            .ok_or(ParticleError::NotActive)?;
        self.connections
            .retain(|&(a, b), _| a != address && b != address);
        Ok(state)
    }

    pub fn step(&mut self, delta_time: f64) -> Result<(), ParticleError> {
        if !delta_time.is_finite() || delta_time <= 0.0 || delta_time > MAX_TIME_STEP {
            return Err(ParticleError::InvalidTimeStep);
        }
        let snapshot = self.active.clone();
        let mut coupling = BTreeMap::<u64, (f64, usize)>::new();
        for (&(first, second), &weight) in &self.connections {
            let first_value = snapshot
                .get(&first)
                .ok_or(ParticleError::InvalidConnection)?
                .value;
            let second_value = snapshot
                .get(&second)
                .ok_or(ParticleError::InvalidConnection)?
                .value;
            let first_entry = coupling.entry(first).or_insert((0.0, 0));
            first_entry.0 += (second_value - first_value) * weight;
            first_entry.1 += 1;
            let second_entry = coupling.entry(second).or_insert((0.0, 0));
            second_entry.0 += (first_value - second_value) * weight;
            second_entry.1 += 1;
        }
        let mut next = snapshot.clone();
        for (address, state) in &mut next {
            let field = self.core.coordinate_vector(*address)?;
            let mut speed_squared = 0.0;
            for axis in 0..3 {
                let acceleration = field[axis] * 0.02;
                state.velocity[axis] = (state.velocity[axis] + acceleration * delta_time) * DAMPING;
                state.position[axis] =
                    (state.position[axis] + state.velocity[axis] * delta_time).rem_euclid(1.0);
                speed_squared += state.velocity[axis] * state.velocity[axis];
            }
            state.energy = 0.5 * speed_squared;
            if let Some((influence, degree)) = coupling.get(address) {
                state.value = (state.value + (influence / *degree as f64) * delta_time * 0.05)
                    .clamp(0.0, 1.0);
            }
            state.age = state.age.checked_add(1).ok_or(ParticleError::AgeOverflow)?;
            state.validate()?;
        }
        self.active = next;
        Ok(())
    }
}
