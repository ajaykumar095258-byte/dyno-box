use dyno_box::{NumericCore, MAX_LOGICAL_PARTICLES};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    const SAMPLES: u64 = 100_000;
    let core = NumericCore::new(0xD1_0B_0A_01);
    let addresses: Vec<u64> = (0..SAMPLES)
        .map(|index| (index * 1_000_003) % MAX_LOGICAL_PARTICLES)
        .collect();

    let start = Instant::now();
    let mut coordinates = Vec::with_capacity(addresses.len());
    for &address in &addresses {
        coordinates.push(
            core.address_to_coordinate(black_box(address))
                .expect("benchmark address is within range"),
        );
    }
    let forward_elapsed = start.elapsed();

    let start = Instant::now();
    let mut checksum = 0_u64;
    for coordinate in coordinates {
        checksum ^= core
            .coordinate_to_address(black_box(coordinate))
            .expect("benchmark coordinate maps back into range");
    }
    let reverse_elapsed = start.elapsed();
    black_box(checksum);

    println!(
        "Numeric core benchmark: samples={SAMPLES}; address-to-coordinate={:.2} ns/op; coordinate-to-address={:.2} ns/op",
        forward_elapsed.as_nanos() as f64 / SAMPLES as f64,
        reverse_elapsed.as_nanos() as f64 / SAMPLES as f64
    );
}
