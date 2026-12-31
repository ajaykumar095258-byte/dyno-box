use dyno_box::{
    NumericCore, NumericValue, ParticleError, ParticleProperties, ParticleUniverse,
    ParticleUniverseConfig, MAX_LOGICAL_PARTICLES, MAX_PARTICLE_PROPERTIES,
};

#[test]
fn activation_materializes_only_requested_logical_particles() {
    let mut u = ParticleUniverse::new(NumericCore::new(10));
    assert_eq!(u.active_count(), 0);
    u.activate(99_999_999_999_999).unwrap();
    assert_eq!(u.active_count(), 1);
}
#[test]
fn activation_and_motion_are_deterministic() {
    let mut a = ParticleUniverse::new(NumericCore::new(123));
    let mut b = ParticleUniverse::new(NumericCore::new(123));
    assert_eq!(*a.activate(7654321).unwrap(), *b.activate(7654321).unwrap());
    for _ in 0..50 {
        a.step(0.025).unwrap();
        b.step(0.025).unwrap();
    }
    assert_eq!(a.get(7654321), b.get(7654321));
}
#[test]
fn duplicate_and_out_of_range_activation_are_rejected() {
    let mut u = ParticleUniverse::new(NumericCore::new(2));
    u.activate(4).unwrap();
    assert_eq!(u.activate(4), Err(ParticleError::AlreadyActive));
    assert!(matches!(
        u.activate(MAX_LOGICAL_PARTICLES),
        Err(ParticleError::Numeric(_))
    ));
}
#[test]
fn active_capacity_is_enforced() {
    let config = ParticleUniverseConfig::new(2).unwrap();
    let mut u = ParticleUniverse::with_config(NumericCore::new(5), config);
    u.activate(0).unwrap();
    u.activate(1).unwrap();
    assert_eq!(u.activate(2), Err(ParticleError::ActiveCapacityReached));
}
#[test]
fn invalid_time_steps_are_rejected_without_mutation() {
    let mut u = ParticleUniverse::new(NumericCore::new(1));
    u.activate(0).unwrap();
    for dt in [0.0, -0.1, 0.100001, f64::NAN, f64::INFINITY] {
        assert_eq!(u.step(dt), Err(ParticleError::InvalidTimeStep));
    }
    assert_eq!(u.get(0).unwrap().age, 0);
}
#[test]
fn deactivate_returns_last_state() {
    let mut u = ParticleUniverse::new(NumericCore::new(4));
    u.activate(88).unwrap();
    u.step(0.1).unwrap();
    assert_eq!(u.deactivate(88).unwrap().age, 1);
    assert_eq!(u.active_count(), 0);
}
#[test]
fn long_run_state_remains_valid() {
    let mut u = ParticleUniverse::new(NumericCore::new(55));
    u.activate(123456).unwrap();
    for _ in 0..10000 {
        u.step(0.01).unwrap();
    }
    let state = u.get(123456).unwrap();
    state.validate().unwrap();
    assert_eq!(state.age, 10000);
}
#[test]
fn identity_is_stable_and_seed_sensitive() {
    let a = ParticleUniverse::new(NumericCore::new(77))
        .identity(1234)
        .unwrap();
    let b = ParticleUniverse::new(NumericCore::new(77))
        .identity(1234)
        .unwrap();
    let c = ParticleUniverse::new(NumericCore::new(78))
        .identity(1234)
        .unwrap();
    let d = ParticleUniverse::new(NumericCore::new(77))
        .identity(1235)
        .unwrap();
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_ne!(a, d);
}
#[test]
fn reactivation_preserves_identity() {
    let mut u = ParticleUniverse::new(NumericCore::new(9));
    let id = u.activate(44).unwrap().identity;
    u.deactivate(44).unwrap();
    assert_eq!(u.activate(44).unwrap().identity, id);
}
#[test]
fn typed_properties_can_be_added_updated_read_and_removed() {
    let mut u = ParticleUniverse::new(NumericCore::new(4));
    u.activate(5).unwrap();
    assert_eq!(
        u.set_property(5, "mass", NumericValue::Decimal(2.5))
            .unwrap(),
        None
    );
    assert_eq!(
        u.get(5).unwrap().properties.get("mass"),
        Some(NumericValue::Decimal(2.5))
    );
    assert_eq!(
        u.set_property(5, "mass", NumericValue::Decimal(3.0))
            .unwrap(),
        Some(NumericValue::Decimal(2.5))
    );
    assert_eq!(
        u.remove_property(5, "mass").unwrap(),
        Some(NumericValue::Decimal(3.0))
    );
}
#[test]
fn property_keys_and_numeric_values_are_validated() {
    let mut p = ParticleProperties::new();
    assert_eq!(
        p.set("", NumericValue::Signed(1)),
        Err(ParticleError::InvalidPropertyKey)
    );
    assert_eq!(
        p.set("Bad Key", NumericValue::Signed(1)),
        Err(ParticleError::InvalidPropertyKey)
    );
    assert_eq!(
        p.set("nan", NumericValue::Decimal(f64::NAN)),
        Err(ParticleError::Numeric(
            dyno_box::NumericError::NonFiniteValue
        ))
    );
}
#[test]
fn property_count_is_bounded_and_updates_do_not_consume_slots() {
    let mut p = ParticleProperties::new();
    for i in 0..MAX_PARTICLE_PROPERTIES {
        p.set(&format!("p{i}"), NumericValue::Signed(i as i64))
            .unwrap();
    }
    assert_eq!(p.len(), MAX_PARTICLE_PROPERTIES);
    assert_eq!(
        p.set("overflow", NumericValue::Signed(1)),
        Err(ParticleError::PropertyCapacityReached)
    );
    assert_eq!(
        p.set("p0", NumericValue::Signed(100)),
        Ok(Some(NumericValue::Signed(0)))
    );
}
#[test]
fn identity_and_properties_survive_simulation_steps() {
    let mut u = ParticleUniverse::new(NumericCore::new(55));
    u.activate(987).unwrap();
    u.set_property(987, "mass", NumericValue::Decimal(4.0))
        .unwrap();
    let id = u.get(987).unwrap().identity;
    u.step(0.05).unwrap();
    assert_eq!(u.get(987).unwrap().identity, id);
    assert_eq!(
        u.get(987).unwrap().properties.get("mass"),
        Some(NumericValue::Decimal(4.0))
    );
}

#[test]
fn connections_are_bidirectional_and_weighted() {
    let mut u = ParticleUniverse::new(NumericCore::new(12));
    u.activate(10).unwrap();
    u.activate(20).unwrap();
    u.connect(10, 20, 0.75).unwrap();
    assert_eq!(u.connection_count(), 1);
    assert_eq!(u.connections(10), vec![(20, 0.75)]);
    assert_eq!(u.connections(20), vec![(10, 0.75)]);
}
#[test]
fn connections_reject_invalid_duplicate_and_missing_endpoints() {
    let mut u = ParticleUniverse::new(NumericCore::new(12));
    u.activate(1).unwrap();
    u.activate(2).unwrap();
    assert_eq!(u.connect(1, 1, 0.2), Err(ParticleError::InvalidConnection));
    assert_eq!(u.connect(1, 3, 0.2), Err(ParticleError::InvalidConnection));
    assert_eq!(
        u.connect(1, 2, f64::NAN),
        Err(ParticleError::InvalidConnection)
    );
    assert_eq!(u.connect(1, 2, 1.1), Err(ParticleError::InvalidConnection));
    u.connect(1, 2, 0.2).unwrap();
    assert_eq!(
        u.connect(2, 1, 0.2),
        Err(ParticleError::DuplicateConnection)
    );
}
#[test]
fn connection_weights_can_be_updated_and_removed() {
    let mut u = ParticleUniverse::new(NumericCore::new(12));
    u.activate(1).unwrap();
    u.activate(2).unwrap();
    u.connect(1, 2, 0.2).unwrap();
    assert_eq!(u.set_connection_weight(2, 1, -0.5), Ok(0.2));
    assert_eq!(u.connections(1), vec![(2, -0.5)]);
    assert_eq!(u.disconnect(1, 2), Ok(-0.5));
    assert_eq!(u.connection_count(), 0);
    assert_eq!(u.disconnect(1, 2), Err(ParticleError::ConnectionNotFound));
}
#[test]
fn per_particle_connection_limit_is_enforced() {
    let mut u = ParticleUniverse::new(NumericCore::new(1));
    u.activate(0).unwrap();
    for address in 1..=dyno_box::MAX_CONNECTIONS_PER_PARTICLE as u64 + 1 {
        u.activate(address).unwrap();
    }
    for address in 1..=dyno_box::MAX_CONNECTIONS_PER_PARTICLE as u64 {
        u.connect(0, address, 0.1).unwrap();
    }
    assert_eq!(u.connect(0, 99, 0.1), Err(ParticleError::InvalidConnection));
    assert_eq!(
        u.connect(0, dyno_box::MAX_CONNECTIONS_PER_PARTICLE as u64 + 1, 0.1),
        Err(ParticleError::ConnectionCapacityReached)
    );
}
#[test]
fn deactivation_removes_incident_connections() {
    let mut u = ParticleUniverse::new(NumericCore::new(1));
    u.activate(1).unwrap();
    u.activate(2).unwrap();
    u.activate(3).unwrap();
    u.connect(1, 2, 0.3).unwrap();
    u.connect(1, 3, 0.4).unwrap();
    u.deactivate(1).unwrap();
    assert_eq!(u.connection_count(), 0);
    assert!(u.connections(2).is_empty());
}
#[test]
fn connected_particle_interaction_is_deterministic_and_bounded() {
    let mut a = ParticleUniverse::new(NumericCore::new(55));
    let mut b = ParticleUniverse::new(NumericCore::new(55));
    for u in [&mut a, &mut b] {
        u.activate(100).unwrap();
        u.activate(200).unwrap();
        u.connect(100, 200, 1.0).unwrap();
    }
    for _ in 0..100 {
        a.step(0.01).unwrap();
        b.step(0.01).unwrap();
    }
    assert_eq!(a.get(100), b.get(100));
    assert_eq!(a.get(200), b.get(200));
    assert!((0.0..=1.0).contains(&a.get(100).unwrap().value));
    assert!((0.0..=1.0).contains(&a.get(200).unwrap().value));
}
