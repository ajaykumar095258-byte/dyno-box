//! Part C: deterministic self-organization, adaptive relationships,
//! multi-scale scheduling, and integrity auditing.

use crate::{
    connect_active_lattice_neighbours, NumericCore, ParticleError, ParticleUniverse, UniverseMemory,
};
use std::collections::BTreeSet;

pub const MAX_LEARNING_RATE: f64 = 0.25;
pub const MAX_CONNECTION_DECAY: f64 = 0.25;

/// Bounded local plasticity policy. Values are revalidated at execution time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelfOrganizationPolicy {
    pub learning_rate: f64,
    pub decay: f64,
    pub prune_below: f64,
    pub connect_neighbours: bool,
    pub initial_link_strength: f64,
}

impl SelfOrganizationPolicy {
    pub fn new(
        learning_rate: f64,
        decay: f64,
        prune_below: f64,
        connect_neighbours: bool,
        initial_link_strength: f64,
    ) -> Result<Self, OrganizationError> {
        if !learning_rate.is_finite()
            || !(0.0..=MAX_LEARNING_RATE).contains(&learning_rate)
            || !decay.is_finite()
            || !(0.0..=MAX_CONNECTION_DECAY).contains(&decay)
            || !prune_below.is_finite()
            || !(0.0..=1.0).contains(&prune_below)
            || !initial_link_strength.is_finite()
            || !(-1.0..=1.0).contains(&initial_link_strength)
        {
            return Err(OrganizationError::InvalidPolicy);
        }
        Ok(Self {
            learning_rate,
            decay,
            prune_below,
            connect_neighbours,
            initial_link_strength,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OrganizationReport {
    pub examined_particles: usize,
    pub new_connections: usize,
    pub adapted_connections: usize,
    pub pruned_connections: usize,
    pub final_connections: usize,
}

/// Applies deterministic Hebbian-style local plasticity to existing links.
/// Values are centered into [-1, 1], and every update remains bounded.
pub fn self_organize(
    universe: &mut ParticleUniverse,
    core: &NumericCore,
    policy: SelfOrganizationPolicy,
) -> Result<OrganizationReport, OrganizationError> {
    let policy = SelfOrganizationPolicy::new(
        policy.learning_rate,
        policy.decay,
        policy.prune_below,
        policy.connect_neighbours,
        policy.initial_link_strength,
    )?;
    let mut next = universe.clone();
    let addresses: Vec<u64> = next.iter().map(|(address, _)| *address).collect();
    let mut report = OrganizationReport {
        examined_particles: addresses.len(),
        ..Default::default()
    };

    if policy.connect_neighbours {
        for address in &addresses {
            match connect_active_lattice_neighbours(
                &mut next,
                core,
                *address,
                policy.initial_link_strength,
            ) {
                Ok(count) => report.new_connections += count,
                Err(crate::LivingError::Particle(ParticleError::ConnectionCapacityReached)) => {}
                Err(error) => return Err(OrganizationError::Living(error)),
            }
        }
    }

    let mut edges = BTreeSet::new();
    for address in &addresses {
        for (other, _) in next.connections(*address) {
            if *address < other {
                edges.insert((*address, other));
            }
        }
    }
    for (first, second) in edges {
        let a = next
            .get(first)
            .ok_or(OrganizationError::BrokenInvariant)?
            .value;
        let b = next
            .get(second)
            .ok_or(OrganizationError::BrokenInvariant)?
            .value;
        let old = next
            .connections(first)
            .into_iter()
            .find_map(|(other, weight)| (other == second).then_some(weight))
            .ok_or(OrganizationError::BrokenInvariant)?;
        let correlation = (2.0 * a - 1.0) * (2.0 * b - 1.0);
        let updated =
            (old + policy.learning_rate * correlation - policy.decay * old).clamp(-1.0, 1.0);
        if updated.abs() < policy.prune_below {
            next.disconnect(first, second)?;
            report.pruned_connections += 1;
        } else {
            next.set_connection_weight(first, second, updated)?;
            report.adapted_connections += 1;
        }
    }
    report.final_connections = next.connection_count();
    *universe = next;
    Ok(report)
}

/// Deterministic multi-rate clock. A pulse is due whenever tick is divisible
/// by that subsystem's period; all periods must be non-zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MultiScaleClock {
    tick: u64,
    periods: [u64; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockPulse {
    pub tick: u64,
    pub due: [bool; 4],
}

impl MultiScaleClock {
    pub fn new(periods: [u64; 4]) -> Result<Self, OrganizationError> {
        if periods.contains(&0) {
            return Err(OrganizationError::InvalidClock);
        }
        Ok(Self { tick: 0, periods })
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn periods(&self) -> [u64; 4] {
        self.periods
    }
    pub fn advance(&mut self) -> Result<ClockPulse, OrganizationError> {
        self.tick = self
            .tick
            .checked_add(1)
            .ok_or(OrganizationError::ClockOverflow)?;
        Ok(ClockPulse {
            tick: self.tick,
            due: self.periods.map(|period| self.tick % period == 0),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IntegrityReport {
    pub active_particles: usize,
    pub connections: usize,
    pub invalid_states: usize,
    pub dangling_connections: usize,
    pub degree_overflows: usize,
    pub invalid_weights: usize,
}
impl IntegrityReport {
    pub fn is_valid(self) -> bool {
        self.invalid_states == 0
            && self.dangling_connections == 0
            && self.degree_overflows == 0
            && self.invalid_weights == 0
    }
}

/// Audits the externally observable sparse graph and all active particle states.
pub fn audit_universe(universe: &ParticleUniverse) -> IntegrityReport {
    let mut report = IntegrityReport {
        active_particles: universe.active_count(),
        ..Default::default()
    };
    let mut edges = BTreeSet::new();
    for (address, state) in universe.iter() {
        if state.validate().is_err() {
            report.invalid_states += 1;
        }
        let links = universe.connections(*address);
        if links.len() > crate::MAX_CONNECTIONS_PER_PARTICLE {
            report.degree_overflows += 1;
        }
        for (other, weight) in links {
            if universe.get(other).is_none() {
                report.dangling_connections += 1;
            }
            if !weight.is_finite() || !(-1.0..=1.0).contains(&weight) {
                report.invalid_weights += 1;
            }
            if *address < other {
                edges.insert((*address, other));
            }
        }
    }
    report.connections = edges.len();
    report
}

/// Repairs dangling links discoverable from active endpoints. State corruption
/// is reported, not silently rewritten. The operation is deterministic.
pub fn repair_dangling_connections(universe: &mut ParticleUniverse) -> usize {
    let addresses: Vec<u64> = universe.iter().map(|(address, _)| *address).collect();
    let mut dangling = BTreeSet::new();
    for address in addresses {
        for (other, _) in universe.connections(address) {
            if universe.get(other).is_none() {
                dangling.insert((address.min(other), address.max(other)));
            }
        }
    }
    let mut repaired = 0;
    for (first, second) in dangling {
        if universe.disconnect(first, second).is_ok() {
            repaired += 1;
        }
    }
    repaired
}

#[derive(Debug, Clone, PartialEq)]
pub struct UniverseCycleReport {
    pub pulse: ClockPulse,
    pub simulated: bool,
    pub organization: Option<OrganizationReport>,
    pub snapshots_recorded: usize,
    pub integrity: Option<IntegrityReport>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UniverseCycleError {
    Organization(OrganizationError),
    Particle(ParticleError),
    Memory(crate::LivingError),
}
impl From<OrganizationError> for UniverseCycleError {
    fn from(value: OrganizationError) -> Self {
        Self::Organization(value)
    }
}
impl From<ParticleError> for UniverseCycleError {
    fn from(value: ParticleError) -> Self {
        Self::Particle(value)
    }
}
impl From<crate::LivingError> for UniverseCycleError {
    fn from(value: crate::LivingError) -> Self {
        Self::Memory(value)
    }
}

/// Runs a deterministic scheduled cycle. Scale 0 advances dynamics, scale 1
/// adapts links, scale 2 snapshots active state, and scale 3 audits invariants.
/// Memory writes are staged so a failed snapshot leaves the original unchanged.
pub fn advance_universe_cycle(
    clock: &mut MultiScaleClock,
    universe: &mut ParticleUniverse,
    core: &NumericCore,
    memory: Option<&mut UniverseMemory>,
    delta_time: f64,
    policy: SelfOrganizationPolicy,
) -> Result<UniverseCycleReport, UniverseCycleError> {
    // Stage every mutable subsystem so any error leaves the complete cycle unchanged.
    let mut staged_clock = *clock;
    let mut staged_universe = universe.clone();
    let mut staged_memory = memory.as_ref().map(|store| (**store).clone());

    let pulse = staged_clock.advance()?;
    let simulated = pulse.due[0];
    if simulated {
        staged_universe.step(delta_time)?;
    }

    let organization = if pulse.due[1] {
        Some(self_organize(&mut staged_universe, core, policy)?)
    } else {
        None
    };

    let mut snapshots_recorded = 0;
    if pulse.due[2] {
        if let Some(store) = staged_memory.as_mut() {
            snapshots_recorded = store.remember_active(&staged_universe)?;
        }
    }
    let integrity = if pulse.due[3] {
        Some(audit_universe(&staged_universe))
    } else {
        None
    };

    *clock = staged_clock;
    *universe = staged_universe;
    if let (Some(target), Some(staged)) = (memory, staged_memory) {
        *target = staged;
    }
    Ok(UniverseCycleReport {
        pulse,
        simulated,
        organization,
        snapshots_recorded,
        integrity,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrganizationError {
    InvalidPolicy,
    InvalidClock,
    ClockOverflow,
    BrokenInvariant,
    Particle(ParticleError),
    Living(crate::LivingError),
}
impl From<ParticleError> for OrganizationError {
    fn from(value: ParticleError) -> Self {
        Self::Particle(value)
    }
}
impl std::fmt::Display for OrganizationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for OrganizationError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LatticeCoordinate, NumericCore};

    #[test]
    fn self_organization_creates_only_active_neighbour_links_and_adapts_them() {
        let core = NumericCore::new(33);
        let center = core
            .coordinate_to_address(LatticeCoordinate {
                x: 10,
                y: 10,
                z: 10,
            })
            .unwrap();
        let neighbours = crate::lattice_neighbours(&core, center).unwrap();
        let mut universe = ParticleUniverse::new(core);
        universe.activate(center).unwrap();
        for address in neighbours.iter().take(4) {
            universe.activate(*address).unwrap();
        }
        let policy = SelfOrganizationPolicy::new(0.1, 0.01, 0.0, true, 0.2).unwrap();
        let report = self_organize(&mut universe, &core, policy).unwrap();
        // The four selected neighbours also touch one another, so the
        // full active local topology contains eight undirected edges.
        assert_eq!(report.new_connections, 8);
        assert_eq!(report.adapted_connections, 8);
        assert_eq!(report.final_connections, 8);
        assert!(audit_universe(&universe).is_valid());
    }

    #[test]
    fn invalid_policy_is_rejected_without_mutating_universe() {
        let core = NumericCore::new(1);
        let mut universe = ParticleUniverse::new(core);
        universe.activate(0).unwrap();
        let invalid = SelfOrganizationPolicy {
            learning_rate: f64::NAN,
            decay: 0.0,
            prune_below: 0.0,
            connect_neighbours: true,
            initial_link_strength: 0.2,
        };
        assert_eq!(
            self_organize(&mut universe, &core, invalid),
            Err(OrganizationError::InvalidPolicy)
        );
        assert_eq!(universe.connection_count(), 0);
    }

    #[test]
    fn clock_emits_independent_deterministic_scales() {
        let mut clock = MultiScaleClock::new([1, 2, 4, 8]).unwrap();
        let first = clock.advance().unwrap();
        assert_eq!(first.due, [true, false, false, false]);
        let second = clock.advance().unwrap();
        assert_eq!(second.due, [true, true, false, false]);
        let fourth = [clock.advance().unwrap(), clock.advance().unwrap()]
            .into_iter()
            .last()
            .unwrap();
        assert_eq!(fourth.due, [true, true, true, false]);
    }

    #[test]
    fn clock_rejects_zero_periods() {
        assert_eq!(
            MultiScaleClock::new([1, 0, 3, 4]),
            Err(OrganizationError::InvalidClock)
        );
    }

    #[test]
    fn integrity_audit_counts_valid_sparse_graph() {
        let core = NumericCore::new(5);
        let mut universe = ParticleUniverse::new(core);
        universe.activate(1).unwrap();
        universe.activate(2).unwrap();
        universe.connect(1, 2, 0.4).unwrap();
        let report = audit_universe(&universe);
        assert!(report.is_valid());
        assert_eq!(report.active_particles, 2);
        assert_eq!(report.connections, 1);
    }
    #[test]
    fn scheduled_cycle_runs_dynamics_organization_memory_and_audit() {
        let core = NumericCore::new(88);
        let mut universe = ParticleUniverse::new(core);
        universe.activate(1).unwrap();
        universe.activate(2).unwrap();
        let mut memory = UniverseMemory::new(32).unwrap();
        let mut clock = MultiScaleClock::new([1, 2, 4, 8]).unwrap();
        let policy = SelfOrganizationPolicy::new(0.05, 0.01, 0.0, false, 0.1).unwrap();
        for tick in 1..=8 {
            let report = advance_universe_cycle(
                &mut clock,
                &mut universe,
                &core,
                Some(&mut memory),
                0.01,
                policy,
            )
            .unwrap();
            assert_eq!(report.pulse.tick, tick);
            if tick == 1 {
                assert!(report.simulated);
            }
            if tick == 2 {
                assert!(report.organization.is_some());
            }
            if tick == 4 {
                assert_eq!(report.snapshots_recorded, 2);
            }
            if tick == 8 {
                assert!(report.integrity.unwrap().is_valid());
            }
        }
        assert_eq!(memory.len(), 4);
    }

    #[test]
    fn weak_links_are_pruned_deterministically() {
        let core = NumericCore::new(7);
        let mut universe = ParticleUniverse::new(core);
        universe.activate(3).unwrap();
        universe.activate(4).unwrap();
        universe.connect(3, 4, 0.001).unwrap();
        let policy = SelfOrganizationPolicy::new(0.0, 0.0, 0.01, false, 0.0).unwrap();
        let report = self_organize(&mut universe, &core, policy).unwrap();
        assert_eq!(report.pruned_connections, 1);
        assert_eq!(universe.connection_count(), 0);
    }
    #[test]
    fn failed_scheduled_cycle_rolls_back_clock_and_universe() {
        let core = NumericCore::new(12);
        let mut universe = ParticleUniverse::new(core);
        universe.activate(4).unwrap();
        let before = universe.get(4).unwrap().clone();
        let mut clock = MultiScaleClock::new([1, 2, 4, 8]).unwrap();
        let policy = SelfOrganizationPolicy::new(0.1, 0.0, 0.0, false, 0.1).unwrap();
        assert!(
            advance_universe_cycle(&mut clock, &mut universe, &core, None, f64::NAN, policy,)
                .is_err()
        );
        assert_eq!(clock.tick(), 0);
        assert_eq!(universe.get(4).unwrap(), &before);
    }

}
