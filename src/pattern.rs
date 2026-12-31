//! Bounded online pattern discovery over the sparse numerical universe.
use crate::{FieldError, NumericField, ParticleUniverse};
use std::collections::BTreeMap;

pub const PATTERN_FEATURES: usize = 16;
pub const MAX_PATTERN_CAPACITY: usize = 100_000;
pub const MAX_PATTERN_QUERY_RESULTS: usize = 1_024;
pub const MAX_PATTERN_BATCH: usize = 4_096;
const MAGIC: &[u8; 4] = b"DYP1";
const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatternDescriptor {
    pub address: u64,
    pub features: [f64; PATTERN_FEATURES],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatternLearningPolicy {
    pub match_threshold: f64,
    pub learning_rate: f64,
}
impl PatternLearningPolicy {
    pub fn new(match_threshold: f64, learning_rate: f64) -> Result<Self, PatternError> {
        if !match_threshold.is_finite()
            || !(0.0..=2.0).contains(&match_threshold)
            || !learning_rate.is_finite()
            || !(0.0..=1.0).contains(&learning_rate)
        {
            return Err(PatternError::InvalidPolicy);
        }
        Ok(Self {
            match_threshold,
            learning_rate,
        })
    }
    fn validate(self) -> Result<Self, PatternError> {
        Self::new(self.match_threshold, self.learning_rate)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PatternPrototype {
    pub id: u64,
    pub features: [f64; PATTERN_FEATURES],
    pub observations: u64,
    pub last_seen_tick: u64,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatternMatch {
    pub id: u64,
    pub distance: f64,
    pub similarity: f64,
    pub observations: u64,
    pub last_seen_tick: u64,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatternCandidate {
    pub address: u64,
    pub distance: f64,
    pub similarity: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PatternLearningReport {
    pub examined: usize,
    pub remaining: usize,
    pub created: usize,
    pub updated: usize,
    pub evicted: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConsolidationReport {
    pub examined_pairs: usize,
    pub merged: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternError {
    InactiveParticle,
    InvalidDescriptor,
    InvalidPolicy,
    InvalidCapacity,
    InvalidLimit,
    UnknownPattern,
    IdOverflow,
    TickOverflow,
    ObservationOverflow,
    InvalidArchive,
    ArchiveTooLarge,
    Field(FieldError),
}
impl From<FieldError> for PatternError {
    fn from(value: FieldError) -> Self {
        Self::Field(value)
    }
}
impl std::fmt::Display for PatternError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for PatternError {}

#[derive(Debug, Clone)]
pub struct PatternMemory {
    max_patterns: usize,
    next_id: u64,
    tick: u64,
    prototypes: BTreeMap<u64, PatternPrototype>,
}
impl PatternMemory {
    pub fn new(max_patterns: usize) -> Result<Self, PatternError> {
        if max_patterns == 0 || max_patterns > MAX_PATTERN_CAPACITY {
            return Err(PatternError::InvalidCapacity);
        }
        Ok(Self {
            max_patterns,
            next_id: 1,
            tick: 0,
            prototypes: BTreeMap::new(),
        })
    }
    pub fn len(&self) -> usize {
        self.prototypes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.prototypes.is_empty()
    }
    pub fn max_patterns(&self) -> usize {
        self.max_patterns
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn get(&self, id: u64) -> Option<&PatternPrototype> {
        self.prototypes.get(&id)
    }
    pub fn iter(&self) -> impl Iterator<Item = &PatternPrototype> {
        self.prototypes.values()
    }

    pub fn observe(
        &mut self,
        descriptor: PatternDescriptor,
        policy: PatternLearningPolicy,
    ) -> Result<PatternMatch, PatternError> {
        validate_features(&descriptor.features)?;
        let policy = policy.validate()?;
        let next_tick = self.tick.checked_add(1).ok_or(PatternError::TickOverflow)?;
        let nearest = self
            .prototypes
            .values()
            .map(|p| (distance(&p.features, &descriptor.features), p.id))
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        if let Some((gap, id)) = nearest.filter(|(gap, _)| *gap <= policy.match_threshold) {
            let p = self
                .prototypes
                .get_mut(&id)
                .ok_or(PatternError::UnknownPattern)?;
            if p.observations == u64::MAX {
                return Err(PatternError::ObservationOverflow);
            }
            for (current, observed) in p.features.iter_mut().zip(descriptor.features) {
                *current += (observed - *current) * policy.learning_rate;
            }
            p.observations += 1;
            p.last_seen_tick = next_tick;
            self.tick = next_tick;
            return Ok(to_match(p, gap));
        }
        let id = self.next_id;
        let next_id = id.checked_add(1).ok_or(PatternError::IdOverflow)?;
        if self.prototypes.len() >= self.max_patterns {
            let oldest = self
                .prototypes
                .values()
                .min_by_key(|p| (p.last_seen_tick, p.id))
                .map(|p| p.id)
                .ok_or(PatternError::InvalidCapacity)?;
            self.prototypes.remove(&oldest);
        }
        let p = PatternPrototype {
            id,
            features: descriptor.features,
            observations: 1,
            last_seen_tick: next_tick,
        };
        let result = to_match(&p, 0.0);
        self.prototypes.insert(id, p);
        self.next_id = next_id;
        self.tick = next_tick;
        Ok(result)
    }

    pub fn search(
        &self,
        features: [f64; PATTERN_FEATURES],
        limit: usize,
    ) -> Result<Vec<PatternMatch>, PatternError> {
        validate_features(&features)?;
        if limit == 0 || limit > MAX_PATTERN_QUERY_RESULTS {
            return Err(PatternError::InvalidLimit);
        }
        let mut results: Vec<_> = self
            .prototypes
            .values()
            .map(|p| to_match(p, distance(&p.features, &features)))
            .collect();
        results.sort_by(|a, b| {
            a.distance
                .total_cmp(&b.distance)
                .then_with(|| a.id.cmp(&b.id))
        });
        results.truncate(limit);
        Ok(results)
    }

    pub fn consolidate(&mut self, threshold: f64) -> Result<ConsolidationReport, PatternError> {
        let mut staged = self.clone();
        let report = staged.consolidate_inner(threshold)?;
        *self = staged;
        Ok(report)
    }

    fn consolidate_inner(&mut self, threshold: f64) -> Result<ConsolidationReport, PatternError> {
        if !threshold.is_finite() || !(0.0..=2.0).contains(&threshold) {
            return Err(PatternError::InvalidPolicy);
        }
        let ids: Vec<u64> = self.prototypes.keys().copied().collect();
        let mut removed = Vec::new();
        let mut report = ConsolidationReport::default();
        for i in 0..ids.len() {
            let left_id = ids[i];
            if removed.contains(&left_id) {
                continue;
            }
            for right_id in ids.iter().copied().skip(i + 1) {
                if removed.contains(&right_id) {
                    continue;
                }
                report.examined_pairs += 1;
                let Some(left) = self.prototypes.get(&left_id).cloned() else {
                    continue;
                };
                let Some(right) = self.prototypes.get(&right_id).cloned() else {
                    continue;
                };
                if distance(&left.features, &right.features) > threshold {
                    continue;
                }
                let total = left
                    .observations
                    .checked_add(right.observations)
                    .ok_or(PatternError::ObservationOverflow)?;
                let ratio = right.observations as f64 / total as f64;
                let target = self
                    .prototypes
                    .get_mut(&left_id)
                    .ok_or(PatternError::UnknownPattern)?;
                for i in 0..PATTERN_FEATURES {
                    target.features[i] += (right.features[i] - target.features[i]) * ratio;
                }
                target.observations = total;
                target.last_seen_tick = target.last_seen_tick.max(right.last_seen_tick);
                removed.push(right_id);
                report.merged += 1;
            }
        }
        for id in removed {
            self.prototypes.remove(&id);
        }
        Ok(report)
    }

    pub fn forget_stale(&mut self, max_age: u64) -> usize {
        let cutoff = self.tick.saturating_sub(max_age);
        let stale: Vec<u64> = self
            .prototypes
            .values()
            .filter(|p| p.last_seen_tick < cutoff)
            .map(|p| p.id)
            .collect();
        for id in &stale {
            self.prototypes.remove(id);
        }
        stale.len()
    }

    pub fn encode(&self) -> Result<Vec<u8>, PatternError> {
        let mut bytes = Vec::with_capacity(36 + self.len() * (24 + PATTERN_FEATURES * 8) + 8);
        bytes.extend_from_slice(MAGIC);
        put_u64(&mut bytes, self.max_patterns as u64);
        put_u64(&mut bytes, self.next_id);
        put_u64(&mut bytes, self.tick);
        put_u64(&mut bytes, self.len() as u64);
        for p in self.prototypes.values() {
            put_u64(&mut bytes, p.id);
            put_u64(&mut bytes, p.observations);
            put_u64(&mut bytes, p.last_seen_tick);
            for value in p.features {
                put_f64(&mut bytes, value);
            }
        }
        if bytes.len().saturating_add(8) > MAX_ARCHIVE_BYTES {
            return Err(PatternError::ArchiveTooLarge);
        }
        let hash = checksum(&bytes);
        put_u64(&mut bytes, hash);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, PatternError> {
        if bytes.len() < 44 || bytes.len() > MAX_ARCHIVE_BYTES || &bytes[..4] != MAGIC {
            return Err(PatternError::InvalidArchive);
        }
        let payload_len = bytes.len() - 8;
        if checksum(&bytes[..payload_len]) != read_u64(bytes, payload_len)? {
            return Err(PatternError::InvalidArchive);
        }
        let mut cursor = 4;
        let capacity =
            usize::try_from(read_u64(bytes, cursor)?).map_err(|_| PatternError::InvalidArchive)?;
        cursor += 8;
        let next_id = read_u64(bytes, cursor)?;
        cursor += 8;
        let tick = read_u64(bytes, cursor)?;
        cursor += 8;
        let count =
            usize::try_from(read_u64(bytes, cursor)?).map_err(|_| PatternError::InvalidArchive)?;
        cursor += 8;
        if capacity == 0 || capacity > MAX_PATTERN_CAPACITY || count > capacity || next_id == 0 {
            return Err(PatternError::InvalidArchive);
        }
        let expected = 36usize
            .checked_add(
                count
                    .checked_mul(24 + PATTERN_FEATURES * 8)
                    .ok_or(PatternError::InvalidArchive)?,
            )
            .and_then(|n| n.checked_add(8))
            .ok_or(PatternError::InvalidArchive)?;
        if expected != bytes.len() {
            return Err(PatternError::InvalidArchive);
        }
        let mut prototypes = BTreeMap::new();
        let mut max_id = 0;
        for _ in 0..count {
            let id = read_u64(bytes, cursor)?;
            cursor += 8;
            let observations = read_u64(bytes, cursor)?;
            cursor += 8;
            let last_seen_tick = read_u64(bytes, cursor)?;
            cursor += 8;
            let mut features = [0.0; PATTERN_FEATURES];
            for feature in &mut features {
                *feature = read_f64(bytes, cursor)?;
                cursor += 8;
            }
            if id == 0
                || observations == 0
                || last_seen_tick > tick
                || validate_features(&features).is_err()
                || prototypes.contains_key(&id)
            {
                return Err(PatternError::InvalidArchive);
            }
            max_id = max_id.max(id);
            prototypes.insert(
                id,
                PatternPrototype {
                    id,
                    features,
                    observations,
                    last_seen_tick,
                },
            );
        }
        if next_id <= max_id {
            return Err(PatternError::InvalidArchive);
        }
        Ok(Self {
            max_patterns: capacity,
            next_id,
            tick,
            prototypes,
        })
    }
}

pub fn describe_particle(
    universe: &ParticleUniverse,
    field: &NumericField,
    address: u64,
) -> Result<PatternDescriptor, PatternError> {
    let state = universe
        .get(address)
        .ok_or(PatternError::InactiveParticle)?;
    state
        .validate()
        .map_err(|_| PatternError::InvalidDescriptor)?;
    let links = universe.connections(address);
    let mut mean_weight = 0.0;
    let mut mean_value = 0.0;
    let mut variance = 0.0;
    let mut mean_speed = 0.0;
    for (other_address, weight) in &links {
        let other = universe
            .get(*other_address)
            .ok_or(PatternError::InvalidDescriptor)?;
        mean_weight += *weight;
        mean_value += other.value;
        variance += (other.value - state.value).powi(2);
        mean_speed += norm(other.velocity);
    }
    let divisor = links.len().max(1) as f64;
    mean_weight /= divisor;
    mean_value /= divisor;
    variance = (variance / divisor).sqrt();
    mean_speed /= divisor;
    let channels = field.sample_channels(state.position)?;
    let features = [
        state.position[0],
        state.position[1],
        state.position[2],
        norm(state.velocity).tanh(),
        state.value.tanh(),
        state.energy.tanh(),
        (state.age as f64).ln_1p() / 32.0_f64.ln_1p(),
        links.len() as f64 / crate::MAX_CONNECTIONS_PER_PARTICLE as f64,
        mean_weight,
        mean_value.tanh(),
        variance.tanh(),
        mean_speed.tanh(),
        channels.channels[0].potential,
        channels.channels[1].potential,
        channels.channels[2].potential,
        channels.channels[3].potential,
    ];
    validate_features(&features)?;
    Ok(PatternDescriptor { address, features })
}

pub fn learn_active_patterns(
    memory: &mut PatternMemory,
    universe: &ParticleUniverse,
    field: &NumericField,
    policy: PatternLearningPolicy,
) -> Result<PatternLearningReport, PatternError> {
    policy.validate()?;
    let mut staged = memory.clone();
    let mut report = PatternLearningReport::default();
    for (address, _) in universe.iter().take(MAX_PATTERN_BATCH) {
        let descriptor = describe_particle(universe, field, *address)?;
        let nearest = staged.search(descriptor.features, 1)?.first().copied();
        let matched = nearest.is_some_and(|item| item.distance <= policy.match_threshold);
        if !matched && staged.len() == staged.max_patterns() {
            report.evicted += 1;
        }
        let _ = staged.observe(descriptor, policy)?;
        report.examined += 1;
        if matched {
            report.updated += 1;
        } else {
            report.created += 1;
        }
    }
    report.remaining = universe.active_count().saturating_sub(report.examined);
    *memory = staged;
    Ok(report)
}

pub fn rank_active_by_pattern(
    memory: &PatternMemory,
    universe: &ParticleUniverse,
    field: &NumericField,
    pattern_id: u64,
    limit: usize,
) -> Result<Vec<PatternCandidate>, PatternError> {
    if limit == 0 || limit > MAX_PATTERN_QUERY_RESULTS {
        return Err(PatternError::InvalidLimit);
    }
    let target = memory.get(pattern_id).ok_or(PatternError::UnknownPattern)?;
    let mut candidates = Vec::with_capacity(universe.active_count().min(limit));
    for (address, _) in universe.iter().take(MAX_PATTERN_BATCH) {
        let descriptor = describe_particle(universe, field, *address)?;
        let gap = distance(&target.features, &descriptor.features);
        candidates.push(PatternCandidate {
            address: *address,
            distance: gap,
            similarity: 1.0 / (1.0 + gap),
        });
    }
    candidates.sort_by(|a, b| {
        a.distance
            .total_cmp(&b.distance)
            .then_with(|| a.address.cmp(&b.address))
    });
    candidates.truncate(limit);
    Ok(candidates)
}

fn validate_features(features: &[f64; PATTERN_FEATURES]) -> Result<(), PatternError> {
    if features
        .iter()
        .any(|v| !v.is_finite() || !(-1.0..=1.0).contains(v))
    {
        return Err(PatternError::InvalidDescriptor);
    }
    Ok(())
}
fn distance(a: &[f64; PATTERN_FEATURES], b: &[f64; PATTERN_FEATURES]) -> f64 {
    (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>() / PATTERN_FEATURES as f64).sqrt()
}
fn to_match(p: &PatternPrototype, gap: f64) -> PatternMatch {
    PatternMatch {
        id: p.id,
        distance: gap,
        similarity: 1.0 / (1.0 + gap),
        observations: p.observations,
        last_seen_tick: p.last_seen_tick,
    }
}
fn norm(v: [f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}
fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_f64(out: &mut Vec<u8>, v: f64) {
    put_u64(out, v.to_bits());
}
fn read_u64(bytes: &[u8], at: usize) -> Result<u64, PatternError> {
    let slice = bytes.get(at..at + 8).ok_or(PatternError::InvalidArchive)?;
    Ok(u64::from_le_bytes(
        slice.try_into().map_err(|_| PatternError::InvalidArchive)?,
    ))
}
fn read_f64(bytes: &[u8], at: usize) -> Result<f64, PatternError> {
    Ok(f64::from_bits(read_u64(bytes, at)?))
}
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325_u64, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NumericCore;
    fn desc(address: u64, value: f64) -> PatternDescriptor {
        let mut features = [0.0; PATTERN_FEATURES];
        features[0] = value;
        PatternDescriptor { address, features }
    }
    #[test]
    fn descriptor_is_bounded_and_deterministic() {
        let core = NumericCore::new(17);
        let mut universe = ParticleUniverse::new(core);
        universe.activate(123).unwrap();
        let field = NumericField::new(17);
        let a = describe_particle(&universe, &field, 123).unwrap();
        assert_eq!(a, describe_particle(&universe, &field, 123).unwrap());
        assert!(a
            .features
            .iter()
            .all(|v| v.is_finite() && (-1.0..=1.0).contains(v)));
    }
    #[test]
    fn online_learning_updates_and_separates_patterns() {
        let mut memory = PatternMemory::new(8).unwrap();
        let policy = PatternLearningPolicy::new(0.1, 0.5).unwrap();
        let a = memory.observe(desc(1, 0.2), policy).unwrap();
        let b = memory.observe(desc(2, 0.21), policy).unwrap();
        let c = memory.observe(desc(3, 0.9), policy).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(b.observations, 2);
        assert_ne!(a.id, c.id);
    }
    #[test]
    fn bounded_capacity_evicts_oldest_deterministically() {
        let mut memory = PatternMemory::new(2).unwrap();
        let policy = PatternLearningPolicy::new(0.0, 0.5).unwrap();
        let first = memory.observe(desc(1, 0.1), policy).unwrap();
        let second = memory.observe(desc(2, 0.5), policy).unwrap();
        memory.observe(desc(3, 0.9), policy).unwrap();
        assert!(memory.get(first.id).is_none());
        assert!(memory.get(second.id).is_some());
        assert_eq!(memory.len(), 2);
    }
    #[test]
    fn search_returns_nearest_first() {
        let mut memory = PatternMemory::new(8).unwrap();
        let policy = PatternLearningPolicy::new(0.0, 0.5).unwrap();
        memory.observe(desc(1, 0.1), policy).unwrap();
        memory.observe(desc(2, 0.8), policy).unwrap();
        let found = memory.search(desc(9, 0.75).features, 2).unwrap();
        assert_eq!(found[0].id, 2);
        assert!(found[0].distance < found[1].distance);
    }
    #[test]
    fn consolidation_merges_near_prototypes() {
        let mut memory = PatternMemory::new(8).unwrap();
        let policy = PatternLearningPolicy::new(0.0, 0.5).unwrap();
        let first = memory.observe(desc(1, 0.2), policy).unwrap();
        memory.observe(desc(2, 0.21), policy).unwrap();
        assert_eq!(memory.consolidate(0.02).unwrap().merged, 1);
        assert_eq!(memory.len(), 1);
        assert_eq!(memory.get(first.id).unwrap().observations, 2);
    }
    #[test]
    fn stale_prototypes_can_be_forgotten() {
        let mut memory = PatternMemory::new(8).unwrap();
        let policy = PatternLearningPolicy::new(0.0, 0.5).unwrap();
        let first = memory.observe(desc(1, 0.1), policy).unwrap();
        memory.observe(desc(2, 0.8), policy).unwrap();
        memory.forget_stale(0);
        assert!(memory.get(first.id).is_none());
    }
    #[test]
    fn archive_round_trip_and_corruption_detection() {
        let mut memory = PatternMemory::new(8).unwrap();
        let policy = PatternLearningPolicy::new(0.0, 0.5).unwrap();
        memory.observe(desc(1, 0.1), policy).unwrap();
        memory.observe(desc(2, 0.8), policy).unwrap();
        let bytes = memory.encode().unwrap();
        let decoded = PatternMemory::decode(&bytes).unwrap();
        assert_eq!(decoded.len(), memory.len());
        assert_eq!(decoded.tick(), memory.tick());
        assert_eq!(
            decoded.iter().cloned().collect::<Vec<_>>(),
            memory.iter().cloned().collect::<Vec<_>>()
        );
        let mut bad = bytes;
        bad[20] ^= 0x40;
        assert_eq!(
            PatternMemory::decode(&bad).err(),
            Some(PatternError::InvalidArchive)
        );
    }
    #[test]
    fn bulk_learning_is_transactional() {
        let core = NumericCore::new(3);
        let mut universe = ParticleUniverse::new(core);
        universe.activate(1).unwrap();
        let mut memory = PatternMemory::new(8).unwrap();
        let bad = PatternLearningPolicy {
            match_threshold: f64::NAN,
            learning_rate: 0.5,
        };
        assert!(learn_active_patterns(&mut memory, &universe, &NumericField::new(3), bad).is_err());
        assert_eq!(memory.len(), 0);
        assert_eq!(memory.tick(), 0);
    }
    #[test]
    fn active_particles_can_be_ranked_by_pattern() {
        let core = NumericCore::new(99);
        let mut universe = ParticleUniverse::new(core);
        for address in 1..=5 {
            universe.activate(address).unwrap();
        }
        let field = NumericField::new(99);
        let mut memory = PatternMemory::new(16).unwrap();
        learn_active_patterns(
            &mut memory,
            &universe,
            &field,
            PatternLearningPolicy::new(0.0, 0.5).unwrap(),
        )
        .unwrap();
        let id = memory.iter().next().unwrap().id;
        let ranked = rank_active_by_pattern(&memory, &universe, &field, id, 3).unwrap();
        assert_eq!(ranked.len(), 3);
        assert!(ranked.windows(2).all(|p| p[0].distance <= p[1].distance));
    }
    #[test]
    fn invalid_capacity_policy_and_query_are_rejected() {
        assert_eq!(
            PatternMemory::new(0).err(),
            Some(PatternError::InvalidCapacity)
        );
        assert_eq!(
            PatternLearningPolicy::new(f64::NAN, 0.5).err(),
            Some(PatternError::InvalidPolicy)
        );
        let memory = PatternMemory::new(4).unwrap();
        assert_eq!(
            memory.search([0.0; PATTERN_FEATURES], 0).err(),
            Some(PatternError::InvalidLimit)
        );
        assert_eq!(
            memory.search([f64::NAN; PATTERN_FEATURES], 1).err(),
            Some(PatternError::InvalidDescriptor)
        );
    }
}
