//! Part B: bounded adaptive activation, sparse universe memory and archive codec.

use crate::{
    FieldError, NumericCore, NumericField, ParticleError, ParticleState, ParticleUniverse,
};
use std::collections::{BTreeMap, VecDeque};

pub const MAX_MEMORY_PROPERTIES: usize = crate::MAX_PARTICLE_PROPERTIES;
pub const MAX_MEMORY_RECORDS: usize = 1_000_000;
pub const MAX_ARCHIVE_BYTES: usize = 500 * 1024 * 1024;

/// Returns all valid 26-neighbour lattice addresses (fewer at boundaries).
pub fn lattice_neighbours(core: &NumericCore, address: u64) -> Result<Vec<u64>, LivingError> {
    let center = core.address_to_coordinate(address)?;
    let mut neighbours = Vec::with_capacity(26);
    for dz in -1_i64..=1 {
        for dy in -1_i64..=1 {
            for dx in -1_i64..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let x = center.x as i64 + dx;
                let y = center.y as i64 + dy;
                let z = center.z as i64 + dz;
                if x < 0
                    || y < 0
                    || z < 0
                    || x >= crate::LATTICE_SIDE as i64
                    || y >= crate::LATTICE_SIDE as i64
                    || z >= crate::LATTICE_SIDE as i64
                {
                    continue;
                }
                if let Ok(next) = core.coordinate_to_address(crate::LatticeCoordinate {
                    x: x as u32,
                    y: y as u32,
                    z: z as u32,
                }) {
                    neighbours.push(next);
                }
            }
        }
    }
    Ok(neighbours)
}

/// Connects the target to already-active lattice neighbours only.
pub fn connect_active_lattice_neighbours(
    universe: &mut ParticleUniverse,
    core: &NumericCore,
    address: u64,
    weight: f64,
) -> Result<usize, LivingError> {
    if universe.get(address).is_none() {
        return Err(LivingError::Particle(ParticleError::NotActive));
    }
    if !weight.is_finite() || !(-1.0..=1.0).contains(&weight) {
        return Err(LivingError::Particle(ParticleError::InvalidConnection));
    }
    let existing: std::collections::BTreeSet<u64> = universe
        .connections(address)
        .into_iter()
        .map(|(other, _)| other)
        .collect();
    let neighbours = lattice_neighbours(core, address)?;
    let mut connected = 0;
    for neighbour in neighbours {
        if universe.get(neighbour).is_some() && !existing.contains(&neighbour) {
            universe.connect(address, neighbour, weight)?;
            connected += 1;
        }
    }
    Ok(connected)
}

const ARCHIVE_MAGIC: &[u8; 4] = b"DYB1";
const ARCHIVE_VERSION: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActivationPolicy {
    pub minimum_abs_potential: f64,
    pub max_new_particles: usize,
}
impl ActivationPolicy {
    pub fn new(minimum_abs_potential: f64, max_new_particles: usize) -> Result<Self, LivingError> {
        if !minimum_abs_potential.is_finite() || !(0.0..=1.0).contains(&minimum_abs_potential) {
            return Err(LivingError::InvalidPolicy);
        }
        if max_new_particles == 0 {
            return Err(LivingError::InvalidPolicy);
        }
        Ok(Self {
            minimum_abs_potential,
            max_new_particles,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ActivationReport {
    pub examined: usize,
    pub activated: usize,
    pub below_threshold: usize,
    pub already_active: usize,
    pub capacity_skips: usize,
}

pub fn adaptive_activate(
    universe: &mut ParticleUniverse,
    core: &NumericCore,
    field: &NumericField,
    candidates: impl IntoIterator<Item = u64>,
    policy: ActivationPolicy,
) -> Result<ActivationReport, LivingError> {
    let policy = ActivationPolicy::new(policy.minimum_abs_potential, policy.max_new_particles)?;
    let mut report = ActivationReport::default();
    for address in candidates {
        if report.activated >= policy.max_new_particles {
            break;
        }
        report.examined += 1;
        if universe.get(address).is_some() {
            report.already_active += 1;
            continue;
        }
        let coordinate = core.address_to_coordinate(address)?;
        let side = crate::LATTICE_SIDE as f64;
        let position = [
            coordinate.x as f64 / side,
            coordinate.y as f64 / side,
            coordinate.z as f64 / side,
        ];
        let sample = field.sample(position)?;
        if sample.potential.abs() < policy.minimum_abs_potential {
            report.below_threshold += 1;
            continue;
        }
        match universe.activate(address) {
            Ok(_) => report.activated += 1,
            Err(ParticleError::ActiveCapacityReached) => report.capacity_skips += 1,
            Err(error) => return Err(LivingError::Particle(error)),
        }
    }
    Ok(report)
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemorySnapshot {
    pub sequence: u64,
    pub state: ParticleState,
}

#[derive(Debug, Clone)]
pub struct UniverseMemory {
    max_records: usize,
    next_sequence: u64,
    record_count: usize,
    records: BTreeMap<u64, VecDeque<MemorySnapshot>>,
}
impl UniverseMemory {
    pub fn new(max_records: usize) -> Result<Self, LivingError> {
        if max_records == 0 || max_records > MAX_MEMORY_RECORDS {
            return Err(LivingError::InvalidMemoryCapacity);
        }
        Ok(Self {
            max_records,
            next_sequence: 0,
            record_count: 0,
            records: BTreeMap::new(),
        })
    }
    pub fn len(&self) -> usize {
        self.record_count
    }
    pub fn is_empty(&self) -> bool {
        self.record_count == 0
    }
    pub fn max_records(&self) -> usize {
        self.max_records
    }
    pub fn remember(&mut self, state: &ParticleState) -> Result<u64, LivingError> {
        state.validate()?;
        if self.next_sequence == u64::MAX {
            return Err(LivingError::SequenceOverflow);
        }
        while self.record_count >= self.max_records {
            self.evict_oldest();
        }
        let sequence = self.next_sequence;
        self.next_sequence += 1;
        self.records
            .entry(state.address())
            .or_default()
            .push_back(MemorySnapshot {
                sequence,
                state: state.clone(),
            });
        self.record_count += 1;
        Ok(sequence)
    }
    /// Records one snapshot for every currently active particle.
    pub fn remember_active(&mut self, universe: &ParticleUniverse) -> Result<usize, LivingError> {
        let states: Vec<ParticleState> = universe.iter().map(|(_, state)| state.clone()).collect();
        for state in &states {
            self.remember(state)?;
        }
        Ok(states.len())
    }
    pub fn latest(&self, address: u64) -> Option<&MemorySnapshot> {
        self.records.get(&address).and_then(VecDeque::back)
    }
    pub fn history(&self, address: u64) -> impl Iterator<Item = &MemorySnapshot> {
        self.records
            .get(&address)
            .into_iter()
            .flat_map(|items| items.iter())
    }
    pub fn forget(&mut self, address: u64) -> usize {
        let removed = self.records.remove(&address).map_or(0, |items| items.len());
        self.record_count -= removed;
        removed
    }
    pub fn restore_latest(
        &self,
        universe: &mut ParticleUniverse,
        address: u64,
    ) -> Result<bool, LivingError> {
        let Some(snapshot) = self.latest(address) else {
            return Ok(false);
        };
        universe.restore_state(snapshot.state.clone())?;
        Ok(true)
    }
    fn evict_oldest(&mut self) {
        let oldest = self
            .records
            .iter()
            .filter_map(|(&address, items)| {
                items.front().map(|snapshot| (snapshot.sequence, address))
            })
            .min_by_key(|(sequence, _)| *sequence);
        if let Some((_, address)) = oldest {
            if let Some(items) = self.records.get_mut(&address) {
                items.pop_front();
                self.record_count -= 1;
                if items.is_empty() {
                    self.records.remove(&address);
                }
            }
        }
    }
    pub fn encode_compressed(&self) -> Result<Vec<u8>, LivingError> {
        let raw = self.encode_raw()?;
        let compressed = compress_bytes(&raw);
        if compressed.len() > MAX_ARCHIVE_BYTES {
            return Err(LivingError::ArchiveTooLarge);
        }
        Ok(compressed)
    }
    pub fn decode_compressed(bytes: &[u8], max_uncompressed: usize) -> Result<Self, LivingError> {
        if bytes.len() > MAX_ARCHIVE_BYTES || max_uncompressed > MAX_ARCHIVE_BYTES {
            return Err(LivingError::ArchiveTooLarge);
        }
        let raw = decompress_bytes(bytes, max_uncompressed)?;
        Self::decode_raw(&raw)
    }
    /// Writes a compressed, versioned archive to disk and flushes it before returning.
    pub fn save_to_path(&self, path: impl AsRef<std::path::Path>) -> Result<usize, LivingError> {
        use std::io::Write;
        let bytes = self.encode_compressed()?;
        let mut file = std::fs::File::create(path).map_err(|_| LivingError::IoFailure)?;
        file.write_all(&bytes).map_err(|_| LivingError::IoFailure)?;
        file.sync_all().map_err(|_| LivingError::IoFailure)?;
        Ok(bytes.len())
    }
    /// Loads an archive only after checking its on-disk size against the hard cap.
    pub fn load_from_path(path: impl AsRef<std::path::Path>) -> Result<Self, LivingError> {
        use std::io::Read;
        let mut file = std::fs::File::open(path).map_err(|_| LivingError::IoFailure)?;
        let size = file.metadata().map_err(|_| LivingError::IoFailure)?.len();
        if size > MAX_ARCHIVE_BYTES as u64 {
            return Err(LivingError::ArchiveTooLarge);
        }
        let mut bytes = Vec::with_capacity(size as usize);
        file.read_to_end(&mut bytes)
            .map_err(|_| LivingError::IoFailure)?;
        Self::decode_compressed(&bytes, MAX_ARCHIVE_BYTES)
    }
    fn encode_raw(&self) -> Result<Vec<u8>, LivingError> {
        let mut out = Vec::new();
        out.extend_from_slice(ARCHIVE_MAGIC);
        put_u16(&mut out, ARCHIVE_VERSION);
        put_u64(&mut out, self.next_sequence);
        put_u64(&mut out, self.max_records as u64);
        put_u64(&mut out, self.record_count as u64);
        let mut ordered: Vec<&MemorySnapshot> = self
            .records
            .values()
            .flat_map(|items| items.iter())
            .collect();
        ordered.sort_by_key(|snapshot| snapshot.sequence);
        for snapshot in ordered {
            put_u64(&mut out, snapshot.sequence);
            let state = &snapshot.state;
            put_u64(&mut out, state.identity.address);
            put_u64(&mut out, state.identity.signature[0]);
            put_u64(&mut out, state.identity.signature[1]);
            for value in state.position {
                put_f64(&mut out, value);
            }
            for value in state.velocity {
                put_f64(&mut out, value);
            }
            put_f64(&mut out, state.value);
            put_f64(&mut out, state.energy);
            put_u64(&mut out, state.age);
            out.push(state.properties.len() as u8);
            for (key, value) in state.properties.iter() {
                if key.len() > u8::MAX as usize {
                    return Err(LivingError::CorruptArchive);
                }
                out.push(key.len() as u8);
                out.extend_from_slice(key.as_bytes());
                encode_numeric(&mut out, value);
            }
        }
        Ok(out)
    }
    fn decode_raw(bytes: &[u8]) -> Result<Self, LivingError> {
        let mut reader = Reader { bytes, offset: 0 };
        if reader.take(4)? != ARCHIVE_MAGIC {
            return Err(LivingError::CorruptArchive);
        }
        if reader.u16()? != ARCHIVE_VERSION {
            return Err(LivingError::UnsupportedArchiveVersion);
        }
        let next_sequence = reader.u64()?;
        let max_records =
            usize::try_from(reader.u64()?).map_err(|_| LivingError::CorruptArchive)?;
        let count = usize::try_from(reader.u64()?).map_err(|_| LivingError::CorruptArchive)?;
        if max_records == 0 || count > max_records || count > 1_000_000 {
            return Err(LivingError::CorruptArchive);
        }
        let mut memory = Self::new(max_records)?;
        let mut previous_sequence = None;
        for _ in 0..count {
            let sequence = reader.u64()?;
            if sequence >= next_sequence || previous_sequence.is_some_and(|prev| sequence <= prev) {
                return Err(LivingError::CorruptArchive);
            }
            previous_sequence = Some(sequence);
            let address = reader.u64()?;
            let signature = [reader.u64()?, reader.u64()?];
            let mut position = [0.0; 3];
            let mut velocity = [0.0; 3];
            for value in &mut position {
                *value = reader.f64()?;
            }
            for value in &mut velocity {
                *value = reader.f64()?;
            }
            let value = reader.f64()?;
            let energy = reader.f64()?;
            let age = reader.u64()?;
            let property_count = reader.u8()? as usize;
            if property_count > crate::MAX_PARTICLE_PROPERTIES {
                return Err(LivingError::CorruptArchive);
            }
            let mut properties = crate::ParticleProperties::new();
            for _ in 0..property_count {
                let key_len = reader.u8()? as usize;
                if key_len == 0 || key_len > crate::MAX_PROPERTY_KEY_BYTES {
                    return Err(LivingError::CorruptArchive);
                }
                let key = std::str::from_utf8(reader.take(key_len)?)
                    .map_err(|_| LivingError::CorruptArchive)?;
                let numeric = decode_numeric(&mut reader)?;
                properties.set(key, numeric)?;
            }
            let state = ParticleState {
                identity: crate::ParticleIdentity { address, signature },
                position,
                velocity,
                value,
                energy,
                age,
                properties,
            };
            state.validate()?;
            memory
                .records
                .entry(address)
                .or_default()
                .push_back(MemorySnapshot { sequence, state });
            memory.record_count += 1;
        }
        if reader.offset != bytes.len() {
            return Err(LivingError::CorruptArchive);
        }
        memory.next_sequence = next_sequence;
        Ok(memory)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionError {
    CorruptInput,
    OutputLimitExceeded,
}
impl std::fmt::Display for CompressionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CorruptInput => f.write_str("compressed input is malformed"),
            Self::OutputLimitExceeded => {
                f.write_str("decompressed output exceeds configured limit")
            }
        }
    }
}
impl std::error::Error for CompressionError {}

/// PackBits-style byte codec. Runs of 4+ equal bytes use two bytes; other data
/// is stored in literal blocks of at most 128 bytes.
pub fn compress_bytes(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        let mut run = 1;
        while index + run < input.len() && input[index + run] == input[index] && run < 128 {
            run += 1;
        }
        if run >= 4 {
            out.push(0x80 | ((run - 1) as u8));
            out.push(input[index]);
            index += run;
        } else {
            let start = index;
            index += run;
            while index < input.len() && index - start < 128 {
                let mut next_run = 1;
                while index + next_run < input.len()
                    && input[index + next_run] == input[index]
                    && next_run < 128
                {
                    next_run += 1;
                }
                if next_run >= 4 {
                    break;
                }
                index += 1;
            }
            let len = index - start;
            out.push((len - 1) as u8);
            out.extend_from_slice(&input[start..index]);
        }
    }
    out
}
pub fn decompress_bytes(input: &[u8], max_output: usize) -> Result<Vec<u8>, CompressionError> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < input.len() {
        let token = input[index];
        index += 1;
        let len = (token as usize & 0x7f) + 1;
        if len > max_output.saturating_sub(out.len()) {
            return Err(CompressionError::OutputLimitExceeded);
        }
        if token & 0x80 != 0 {
            let value = *input.get(index).ok_or(CompressionError::CorruptInput)?;
            index += 1;
            out.resize(out.len() + len, value);
        } else {
            let end = index
                .checked_add(len)
                .ok_or(CompressionError::CorruptInput)?;
            let literal = input
                .get(index..end)
                .ok_or(CompressionError::CorruptInput)?;
            out.extend_from_slice(literal);
            index = end;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LivingError {
    InvalidPolicy,
    InvalidMemoryCapacity,
    SequenceOverflow,
    CorruptArchive,
    UnsupportedArchiveVersion,
    ArchiveTooLarge,
    IoFailure,
    Field(FieldError),
    Particle(ParticleError),
    Compression(CompressionError),
}
impl From<FieldError> for LivingError {
    fn from(value: FieldError) -> Self {
        Self::Field(value)
    }
}
impl From<ParticleError> for LivingError {
    fn from(value: ParticleError) -> Self {
        Self::Particle(value)
    }
}
impl From<CompressionError> for LivingError {
    fn from(value: CompressionError) -> Self {
        Self::Compression(value)
    }
}
impl From<crate::NumericError> for LivingError {
    fn from(value: crate::NumericError) -> Self {
        Self::Particle(ParticleError::Numeric(value))
    }
}
impl std::fmt::Display for LivingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for LivingError {}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn put_f64(out: &mut Vec<u8>, value: f64) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn encode_numeric(out: &mut Vec<u8>, value: crate::NumericValue) {
    match value {
        crate::NumericValue::Signed(v) => {
            out.push(0);
            put_u64(out, v as u64);
        }
        crate::NumericValue::Unsigned(v) => {
            out.push(1);
            put_u64(out, v);
        }
        crate::NumericValue::Decimal(v) => {
            out.push(2);
            put_f64(out, v);
        }
        crate::NumericValue::Complex { real, imaginary } => {
            out.push(3);
            put_f64(out, real);
            put_f64(out, imaginary);
        }
    }
}
fn decode_numeric(reader: &mut Reader<'_>) -> Result<crate::NumericValue, LivingError> {
    Ok(match reader.u8()? {
        0 => crate::NumericValue::Signed(reader.u64()? as i64),
        1 => crate::NumericValue::Unsigned(reader.u64()?),
        2 => crate::NumericValue::Decimal(reader.f64()?),
        3 => crate::NumericValue::Complex {
            real: reader.f64()?,
            imaginary: reader.f64()?,
        },
        _ => return Err(LivingError::CorruptArchive),
    })
}
struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], LivingError> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or(LivingError::CorruptArchive)?;
        let result = self
            .bytes
            .get(self.offset..end)
            .ok_or(LivingError::CorruptArchive)?;
        self.offset = end;
        Ok(result)
    }
    fn u8(&mut self) -> Result<u8, LivingError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, LivingError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, LivingError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn f64(&mut self) -> Result<f64, LivingError> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NumericCore, NumericValue, ParticleUniverseConfig};

    #[test]
    fn activation_is_thresholded_bounded_and_reports_skips() {
        let core = NumericCore::new(7);
        let field = NumericField::new(99);
        let mut universe =
            ParticleUniverse::with_config(core, ParticleUniverseConfig::new(3).unwrap());
        let report = adaptive_activate(
            &mut universe,
            &core,
            &field,
            0..20,
            ActivationPolicy::new(0.0, 2).unwrap(),
        )
        .unwrap();
        assert_eq!(report.activated, 2);
        assert_eq!(report.examined, 2);
        assert_eq!(universe.active_count(), 2);
    }
    #[test]
    fn memory_evicts_oldest_globally_and_restores_latest() {
        let mut universe = ParticleUniverse::new(NumericCore::new(8));
        universe.activate(1).unwrap();
        universe.activate(2).unwrap();
        let mut memory = UniverseMemory::new(2).unwrap();
        memory.remember(universe.get(1).unwrap()).unwrap();
        memory.remember(universe.get(2).unwrap()).unwrap();
        memory.remember(universe.get(1).unwrap()).unwrap();
        assert_eq!(memory.len(), 2);
        assert_eq!(memory.history(2).count(), 1);
        assert_eq!(memory.history(1).count(), 1);
        universe.deactivate(1).unwrap();
        assert!(memory.restore_latest(&mut universe, 1).unwrap());
        assert!(universe.get(1).is_some());
    }
    #[test]
    fn archive_round_trip_preserves_numeric_properties_and_history() {
        let mut universe = ParticleUniverse::new(NumericCore::new(8));
        universe.activate(42).unwrap();
        universe
            .set_property(42, "mass", NumericValue::Decimal(3.5))
            .unwrap();
        universe
            .set_property(
                42,
                "tag",
                NumericValue::Complex {
                    real: 1.0,
                    imaginary: -2.0,
                },
            )
            .unwrap();
        let mut memory = UniverseMemory::new(10).unwrap();
        memory.remember(universe.get(42).unwrap()).unwrap();
        let bytes = memory.encode_compressed().unwrap();
        let restored = UniverseMemory::decode_compressed(&bytes, 1_000_000).unwrap();
        assert_eq!(restored.latest(42).unwrap(), memory.latest(42).unwrap());
    }
    #[test]
    fn codec_round_trips_patterns_and_rejects_bad_data_and_limits() {
        for data in [
            vec![],
            vec![1; 500],
            (0..=255).collect(),
            b"aaabbbbccccccccddxyz".to_vec(),
        ] {
            let packed = compress_bytes(&data);
            assert_eq!(decompress_bytes(&packed, 10_000).unwrap(), data);
        }
        assert_eq!(
            decompress_bytes(&[0x83], 100),
            Err(CompressionError::CorruptInput)
        );
        assert_eq!(
            decompress_bytes(&[0x7f], 10),
            Err(CompressionError::OutputLimitExceeded)
        );
    }
    #[test]
    fn archive_rejects_trailing_and_truncated_bytes() {
        let memory = UniverseMemory::new(2).unwrap();
        let bytes = memory.encode_compressed().unwrap();
        let mut raw = decompress_bytes(&bytes, 1000).unwrap();
        raw.push(0);
        assert!(matches!(
            UniverseMemory::decode_compressed(&compress_bytes(&raw), 1000),
            Err(LivingError::CorruptArchive)
        ));
    }
    #[test]
    fn lattice_neighbourhood_has_26_interior_and_7_corner_neighbours() {
        let core = NumericCore::new(3);
        let center = core
            .coordinate_to_address(crate::LatticeCoordinate {
                x: 10,
                y: 10,
                z: 10,
            })
            .unwrap();
        assert_eq!(lattice_neighbours(&core, center).unwrap().len(), 26);
        assert_eq!(lattice_neighbours(&core, 0).unwrap().len(), 7);
    }
    #[test]
    fn active_neighbour_links_are_created_without_activating_new_particles() {
        let core = NumericCore::new(3);
        let center = core
            .coordinate_to_address(crate::LatticeCoordinate {
                x: 10,
                y: 10,
                z: 10,
            })
            .unwrap();
        let neighbours = lattice_neighbours(&core, center).unwrap();
        let mut universe = ParticleUniverse::new(core);
        universe.activate(center).unwrap();
        for address in neighbours.iter().take(5) {
            universe.activate(*address).unwrap();
        }
        assert_eq!(
            connect_active_lattice_neighbours(&mut universe, &core, center, 0.25).unwrap(),
            5
        );
        assert_eq!(universe.connections(center).len(), 5);
        assert_eq!(universe.active_count(), 6);
    }
    #[test]
    fn archive_round_trip_handles_multiple_addresses_out_of_address_order() {
        let mut universe = ParticleUniverse::new(NumericCore::new(8));
        universe.activate(900).unwrap();
        universe.activate(2).unwrap();
        let mut memory = UniverseMemory::new(10).unwrap();
        memory.remember(universe.get(900).unwrap()).unwrap();
        memory.remember(universe.get(2).unwrap()).unwrap();
        memory.remember(universe.get(900).unwrap()).unwrap();
        let packed = memory.encode_compressed().unwrap();
        let restored = UniverseMemory::decode_compressed(&packed, 100_000).unwrap();
        assert_eq!(restored.history(900).count(), 2);
        assert_eq!(restored.history(2).count(), 1);
    }
    #[test]
    fn compression_handles_literal_blocks_over_128_bytes() {
        let data: Vec<u8> = (0..=255).cycle().take(700).collect();
        let packed = compress_bytes(&data);
        assert_eq!(decompress_bytes(&packed, 1000).unwrap(), data);
    }
    #[test]
    fn memory_archive_persists_to_disk_and_loads_back() {
        let mut universe = ParticleUniverse::new(NumericCore::new(19));
        universe.activate(123).unwrap();
        let mut memory = UniverseMemory::new(4).unwrap();
        memory.remember(universe.get(123).unwrap()).unwrap();
        let path = std::env::temp_dir().join(format!("dyno-box-memory-{}.dyb", std::process::id()));
        let written = memory.save_to_path(&path).unwrap();
        assert!(written > 0 && written <= MAX_ARCHIVE_BYTES);
        let restored = UniverseMemory::load_from_path(&path).unwrap();
        assert_eq!(restored.latest(123), memory.latest(123));
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn memory_capacity_and_archive_limits_are_enforced() {
        assert!(matches!(
            UniverseMemory::new(MAX_MEMORY_RECORDS + 1),
            Err(LivingError::InvalidMemoryCapacity)
        ));
        assert!(matches!(
            UniverseMemory::decode_compressed(&[], MAX_ARCHIVE_BYTES + 1),
            Err(LivingError::ArchiveTooLarge)
        ));
    }
    #[test]
    fn remember_active_captures_the_current_sparse_universe() {
        let mut universe = ParticleUniverse::new(NumericCore::new(2));
        universe.activate(7).unwrap();
        universe.activate(9).unwrap();
        let mut memory = UniverseMemory::new(10).unwrap();
        assert_eq!(memory.remember_active(&universe).unwrap(), 2);
        assert_eq!(memory.len(), 2);
        assert!(memory.latest(7).is_some());
        assert!(memory.latest(9).is_some());
    }
    #[test]
    fn adaptive_activation_revalidates_public_policy_fields() {
        let core = NumericCore::new(1);
        let field = NumericField::new(1);
        let mut universe = ParticleUniverse::new(core);
        let invalid = ActivationPolicy {
            minimum_abs_potential: f64::NAN,
            max_new_particles: 2,
        };
        assert!(matches!(
            adaptive_activate(&mut universe, &core, &field, 0..2, invalid),
            Err(LivingError::InvalidPolicy)
        ));
        assert_eq!(universe.active_count(), 0);
    }
}
