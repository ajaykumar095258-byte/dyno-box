use dyno_box::{
    NumericCore, ParticleError, ParticleUniverse, ParticleUniverseConfig, MAX_LOGICAL_PARTICLES,
};

#[test]
fn activation_materializes_only_requested_logical_particles() {
    let mut universe = ParticleUniverse::new(NumericCore::new(10));
    assert_eq!(universe.active_count(), 0);
    universe.activate(99_999_999_999_999).unwrap();
    assert_eq!(universe.active_count(), 1);
    assert!(universe.get(99_999_999_999_999).is_some());
}

#[test]
fn activation_is_deterministic_for_same_seed_and_address() {
    let mut left = ParticleUniverse::new(NumericCore::new(123));
    let mut right = ParticleUniverse::new(NumericCore::new(123));
    let a = *left.activate(7_654_321).unwrap();
    let b = *right.activate(7_654_321).unwrap();
    assert_eq!(a, b);
}

#[test]
fn duplicate_and_out_of_range_activation_are_rejected() {
    let mut universe = ParticleUniverse::new(NumericCore::new(2));
    universe.activate(4).unwrap();
    assert_eq!(universe.activate(4), Err(ParticleError::AlreadyActive));
    assert!(matches!(
        universe.activate(MAX_LOGICAL_PARTICLES),
        Err(ParticleError::Numeric(_))
    ));
}

#[test]
fn active_capacity_is_enforced() {
    let config = ParticleUniverseConfig::new(2).unwrap();
    let mut universe = ParticleUniverse::with_config(NumericCore::new(5), config);
    universe.activate(0).unwrap();
    universe.activate(1).unwrap();
    assert_eq!(
        universe.activate(2),
        Err(ParticleError::ActiveCapacityReached)
    );
}

#[test]
fn only_active_particles_advance_and_age_increases() {
    let mut universe = ParticleUniverse::new(NumericCore::new(8));
    universe.activate(10).unwrap();
    universe.activate(20).unwrap();
    universe.step(0.05).unwrap();
    assert_eq!(universe.get(10).unwrap().age, 1);
    assert_eq!(universe.get(20).unwrap().age, 1);
    assert_eq!(universe.active_count(), 2);
}

#[test]
fn repeated_steps_are_deterministic() {
    let mut left = ParticleUniverse::new(NumericCore::new(321));
    let mut right = ParticleUniverse::new(NumericCore::new(321));
    for address in [2, 50, 99_999_999] {
        left.activate(address).unwrap();
        right.activate(address).unwrap();
    }
    for _ in 0..50 {
        left.step(0.025).unwrap();
        right.step(0.025).unwrap();
    }
    for address in [2, 50, 99_999_999] {
        assert_eq!(left.get(address), right.get(address));
    }
}

#[test]
fn time_step_is_bounded_and_rejects_invalid_values() {
    let mut universe = ParticleUniverse::new(NumericCore::new(1));
    universe.activate(1).unwrap();
    for invalid in [0.0, -0.1, 0.100_001, f64::NAN, f64::INFINITY] {
        assert_eq!(universe.step(invalid), Err(ParticleError::InvalidTimeStep));
    }
    assert_eq!(universe.get(1).unwrap().age, 0);
}

#[test]
fn deactivate_removes_particle_and_returns_its_last_state() {
    let mut universe = ParticleUniverse::new(NumericCore::new(4));
    universe.activate(88).unwrap();
    universe.step(0.1).unwrap();
    let removed = universe.deactivate(88).unwrap();
    assert_eq!(removed.age, 1);
    assert_eq!(universe.active_count(), 0);
    assert_eq!(universe.deactivate(88), Err(ParticleError::NotActive));
}

#[test]
fn state_remains_finite_and_inside_unit_cube_after_many_steps() {
    let mut universe = ParticleUniverse::new(NumericCore::new(55));
    universe.activate(123_456).unwrap();
    for _ in 0..10_000 {
        universe.step(0.01).unwrap();
    }
    let state = universe.get(123_456).unwrap();
    state.validate().unwrap();
    assert_eq!(state.age, 10_000);
}
