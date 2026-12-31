use dyno_box::{
    adaptive_activate, ActivationPolicy, NumericCore, NumericField, ParticleUniverse,
    ParticleUniverseConfig, UniverseMemory,
};
use std::time::Instant;

fn main() {
    let core = NumericCore::new(0xD1_70_B0);
    let field = NumericField::new(0x000F_1E1D);
    let mut universe = ParticleUniverse::with_config(
        core,
        ParticleUniverseConfig::new(20_000).expect("valid capacity"),
    );

    let start = Instant::now();
    let activation = adaptive_activate(
        &mut universe,
        &core,
        &field,
        0..20_000,
        ActivationPolicy::new(0.0, 20_000).expect("valid policy"),
    )
    .expect("activation succeeds");
    let activation_time = start.elapsed();

    let mut memory = UniverseMemory::new(20_000).expect("valid memory capacity");
    let start = Instant::now();
    for (_, state) in universe.iter() {
        memory.remember(state).expect("snapshot succeeds");
    }
    let memory_time = start.elapsed();

    let start = Instant::now();
    let archive = memory.encode_compressed().expect("archive encodes");
    let compression_time = start.elapsed();

    let start = Instant::now();
    let restored =
        UniverseMemory::decode_compressed(&archive, 500 * 1024 * 1024).expect("archive decodes");
    let decompression_time = start.elapsed();

    assert_eq!(activation.activated, universe.active_count());
    assert_eq!(restored.len(), memory.len());
    println!(
        "Part B benchmark: activated={} in {:?}; snapshots={} in {:?}; archive={} bytes in {:?}; decoded in {:?}",
        activation.activated,
        activation_time,
        memory.len(),
        memory_time,
        archive.len(),
        compression_time,
        decompression_time
    );
}
