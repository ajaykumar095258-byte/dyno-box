use dyno_box::{lattice_capacity, NumericCore, MAX_LOGICAL_PARTICLES, NUMERIC_DIMENSIONS};

fn main() {
    let core = NumericCore::new(0xD1_0B_0A_01);
    let address = MAX_LOGICAL_PARTICLES - 1;
    let coordinate = core
        .address_to_coordinate(address)
        .expect("last logical address must be valid");
    let vector = core
        .coordinate_vector(address)
        .expect("last logical address must have a deterministic vector");
    let value = core
        .generated_value(address)
        .expect("last logical address must have a deterministic value");

    println!("DYNO BOX — Phase 01 Numeric Core");
    println!("logical addresses: {MAX_LOGICAL_PARTICLES}");
    println!("cubic lattice side: 46,416");
    println!(
        "physical lattice address capacity: {}",
        lattice_capacity()
    );
    println!("last address: {address}");
    println!(
        "last address coordinate: ({}, {}, {})",
        coordinate.x, coordinate.y, coordinate.z
    );
    println!("generated value: {value:?}");
    println!("deterministic dimensions: {NUMERIC_DIMENSIONS}");
    println!("first 4 coordinates: {:?}", &vector[..4]);
}
