use dyno_box::{
    lattice_capacity, LatticeCoordinate, NumericCore, NumericError, NumericValue, UniverseConfig,
    LATTICE_SIDE, MAX_LOGICAL_ADDRESS, MAX_LOGICAL_PARTICLES, NUMERIC_DIMENSIONS,
};

#[test]
fn full_logical_range_is_addressable_without_particle_allocation() {
    let core = NumericCore::new(0x1234);
    assert_eq!(
        core.config().logical_particle_count(),
        MAX_LOGICAL_PARTICLES
    );
    let last = core.address_to_coordinate(MAX_LOGICAL_ADDRESS).unwrap();
    assert_eq!(
        core.coordinate_to_address(last).unwrap(),
        MAX_LOGICAL_ADDRESS
    );
    assert!(lattice_capacity() >= MAX_LOGICAL_PARTICLES);
}

#[test]
fn high_range_addresses_are_unique_and_reversible() {
    let core = NumericCore::new(0x9876);
    let samples = [
        0,
        1,
        999_999,
        1_000_000_000,
        46_416_u64.pow(2),
        50_000_000_000_000,
        MAX_LOGICAL_ADDRESS,
    ];
    let mut coordinates = std::collections::HashSet::new();
    for address in samples {
        let coordinate = core.address_to_coordinate(address).unwrap();
        assert!(coordinates.insert((coordinate.x, coordinate.y, coordinate.z)));
        assert_eq!(core.coordinate_to_address(coordinate).unwrap(), address);
    }
}

#[test]
fn invalid_coordinate_and_address_are_rejected() {
    let core = NumericCore::new(5);
    assert_eq!(
        core.coordinate_to_address(LatticeCoordinate {
            x: 46_416,
            y: 0,
            z: 0
        }),
        Err(NumericError::CoordinateOutOfRange)
    );
    assert_eq!(
        core.address_to_coordinate(MAX_LOGICAL_PARTICLES),
        Err(NumericError::AddressOutOfRange)
    );
}

#[test]
fn lattice_boundaries_preserve_row_major_addressing() {
    let core = NumericCore::new(0);
    let boundary_samples = [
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
        (
            u64::from(LATTICE_SIDE) * u64::from(LATTICE_SIDE),
            LatticeCoordinate { x: 0, y: 0, z: 1 },
        ),
    ];
    for (address, expected) in boundary_samples {
        assert_eq!(core.address_to_coordinate(address), Ok(expected));
        assert_eq!(core.coordinate_to_address(expected), Ok(address));
    }
    let max = core.address_to_coordinate(MAX_LOGICAL_ADDRESS).unwrap();
    assert_eq!(core.coordinate_to_address(max), Ok(MAX_LOGICAL_ADDRESS));
}

#[test]
fn sampled_address_mapping_is_unique_and_reproducible() {
    let core = NumericCore::new(7);
    let mut seen = std::collections::HashSet::new();
    let mut address = 0xABCD_1234_5678_9ABC_u64;
    for _ in 0..100_000 {
        address = address
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407)
            % MAX_LOGICAL_PARTICLES;
        let coordinate = core.address_to_coordinate(address).unwrap();
        assert!(seen.insert((coordinate.x, coordinate.y, coordinate.z)));
        assert_eq!(core.address_to_coordinate(address), Ok(coordinate));
        assert_eq!(core.coordinate_to_address(coordinate), Ok(address));
    }
}

#[test]
fn invalid_coordinate_cast_and_arithmetic_inputs_are_rejected() {
    let core = NumericCore::new(0);
    assert_eq!(
        core.coordinate_to_address(LatticeCoordinate {
            x: u32::MAX,
            y: u32::MAX,
            z: u32::MAX
        }),
        Err(NumericError::CoordinateOutOfRange)
    );
}

#[test]
fn all_128_generated_dimensions_are_finite_and_bounded() {
    let core = NumericCore::new(77);
    let vector = core.coordinate_vector(42_000_000_000_000).unwrap();
    assert_eq!(vector.len(), NUMERIC_DIMENSIONS);
    assert!(vector
        .iter()
        .all(|v| v.is_finite() && *v >= -1.0 && *v < 1.0));
}

#[test]
fn numeric_variants_reject_non_finite_results() {
    assert_eq!(
        NumericValue::Decimal(f64::MAX).checked_mul(NumericValue::Decimal(2.0)),
        Err(NumericError::NonFiniteValue)
    );
    assert_eq!(
        NumericValue::Complex {
            real: f64::INFINITY,
            imaginary: 0.0
        }
        .validate(),
        Err(NumericError::NonFiniteValue)
    );
    assert_eq!(
        UniverseConfig::new(MAX_LOGICAL_PARTICLES + 1),
        Err(NumericError::UniverseTooLarge)
    );
}
