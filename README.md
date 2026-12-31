# DYNO BOX

An original, offline-first numerical computing system under active construction.

## Phase 01 — Numeric Core

### Architecture and address-space contract

The Rust `NumericCore` maps a zero-based logical address to one cell in a
row-major cubic lattice. The default universe contains exactly 100,000,000,000,000
logical addresses:

- Address `0` is the first valid address.
- Address `99,999,999,999,999` is the maximum valid address.
- Address `100,000,000,000,000` and above is rejected.
- `UniverseConfig::new` accepts a count from 1 through 100,000,000,000,000.
  A configured universe with count `N` contains addresses `0..N`.
- The lattice side length is 46,416. Its cubic capacity is sufficient for the
  supported logical range; unused cells at the end and cells outside a smaller
  configured universe cannot be reverse-mapped.

For side length `S`, address `a` maps as `x = a % S`,
`y = (a / S) % S`, and `z = a / (S * S)`. Reverse mapping computes
`a = z * S * S + y * S + x` using checked integer arithmetic, then checks the
configured address count. The mapping is deterministic, collision-free, and
reversible for every valid address. It calculates coordinates on demand; it
does not allocate a coordinate table or particle records.

The Rust numeric foundation also provides:

- A bounded logical address space of up to 100,000,000,000,000 particle identities.
- Reversible mapping between logical addresses and a 3D cubic lattice.
- A deterministic, on-demand 128-dimensional coordinate vector.
- Deterministic numerical values derived from a user-defined seed and logical address.
- Checked signed integer, unsigned integer, decimal, and complex arithmetic.
- Rejection of invalid addresses, coordinate overflow, arithmetic overflow, NaN, and infinity.
- Meaningful `NumericError` results for invalid universe sizes, addresses,
  coordinates, arithmetic, mismatched numeric types, and non-finite values.
- A Rust library and CLI, with machine-readable `info`, `address-to-coordinate`,
  `coordinate-to-address`, and `validate` commands.

`studio.html` exposes the same Rust implementation through the existing Python
stdlib bridge. The bridge passes validated arguments to the `dyno-box` process
without a shell, caps JSON requests at 8 KiB, and keeps the existing image and
video routes. The verification panel invokes the Rust CLI validation suite and
displays its returned checks; it does not synthesize browser-side pass results.
The chat panel also calls the Rust language engine. Facts explicitly saved in a
chat session are held in bounded in-memory bridge state and supplied to the
Rust engine on later requests; they are cleared when the bridge restarts.

### Usage

```bash
cargo run -- info
cargo run -- address-to-coordinate 99999999999999
cargo run -- coordinate-to-address 0 0 0
cargo run -- validate
python3 dyno_studio.py
```

Open `http://127.0.0.1:8765` for the Studio. The JSON API includes
`GET /api/health`, `GET /api/phase01/info`, `POST
/api/phase01/address-to-coordinate` with `{"address":0}`, `POST
/api/phase01/coordinate-to-address` with `{"x":0,"y":0,"z":0}`, and
`POST /api/phase01/validate` with `{}`. `POST /api/chat` accepts
`{"message":"hello"}`. Conversion and chat requests call the Rust engines;
out-of-range and malformed values return a JSON error response.

### Tests and measurement

Rust unit and integration tests cover boundary addresses and coordinates,
custom-universe bounds, checked arithmetic, reproducibility, sampled
collision-free round trips, and invalid inputs. The browser bridge has Python
HTTP integration tests that build and exercise the Rust CLI. A separate
benchmark reports measured address-to-coordinate and reverse-conversion times
for 100,000 deterministic representative samples:

```bash
cargo fmt --all -- --check
cargo check --all-targets
cargo test --all-targets
python3 -m unittest discover -s tests -p 'test_*.py'
cargo bench --bench numeric_core
```

GitHub Actions runs formatting, compilation, lint, Rust tests, and the Python
Studio integration tests.

### Important scope boundary

The 100-trillion figure currently describes logical addresses, not 100 trillion separately stored or simultaneously simulated particle records. Coordinates and generated values are calculated on demand. Phase 01 is a numerical foundation; it is not yet a particle-physics simulator, trained intelligence system, or image/audio/video generator.

The 500 MB persistent-storage limit remains a system-level target to be measured as implementation grows. No claim of meeting the final limit is made by this phase alone.

## Build and test

Requires Rust stable and Cargo.

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
cargo run --release
```

## Design constraints

- No external AI models, pretrained weights, or AI APIs.
- Core numerical operations work offline.
- Numerical behaviour must be reproducible and tested.
- Later capabilities are only considered complete after real implementation and verification.

## Phase 02 — Sparse Particle Dynamics

Phase 02 adds a bounded active-particle simulation over the Phase 01 logical universe:

- Particles are materialized only when their logical address is activated.
- Each active particle carries normalized 3D position, velocity, scalar value, kinetic energy, and age.
- A deterministic field derived from the numeric core drives bounded motion.
- Simulation steps are finite, bounded, deterministic, and transactional.
- Positions wrap inside the normalized unit cube.
- Active memory is capped (default: 100,000 particles) and configurable.
- Particles can be inspected, advanced, and deactivated.

The 100-trillion logical address space is still virtual. Only active particles consume per-particle memory; this phase does not simulate all 100 trillion simultaneously and does not yet implement self-created connections, learning, or media generation.

## Phase 03 — Particle Identity and Properties

- Every activated particle receives a stable two-word identity signature derived from the universe seed and logical address.
- Identity is reproducible after deactivation/reactivation; signatures are identifiers, not cryptographic credentials.
- Each particle supports up to 32 named typed numeric properties (signed, unsigned, decimal, complex).
- Property keys and values are validated; NaN and infinity are rejected.
- Properties support add, read, update, and remove operations and persist across simulation steps.
- Existing sparse activation, active-particle limits, deterministic movement, and transactional updates remain supported.

## Phase 04 — Adaptive Particle Connections

- Active particles can form undirected weighted links; links are stored sparsely.
- Link weights are finite and bounded to [-1, 1].
- Links can be created, inspected from either endpoint, reweighted, and removed.
- A particle can have at most 16 links, bounding graph memory and update cost.
- Deactivation removes all incident links, preventing dangling endpoints.
- Connected particles exchange a small weighted value influence during each simulation step.
- Interactions use a pre-step snapshot and transactional update, so iteration order does not affect results.
- Invalid endpoints, self-links, duplicate links, invalid weights, and degree overflow are rejected.

## Phase 05 — Multi-scale Numerical Field

- Adds a deterministic scalar field reconstructed on demand from the universe seed.
- Uses smooth trilinear value-noise sampling with up to 8 octaves.
- Each octave doubles spatial frequency and scales amplitude by configurable persistence.
- Returns a bounded scalar potential and a finite-difference 3D gradient.
- Validates positions, octave count, base frequency, persistence, and field strength.
- Stores only a seed and a compact configuration; no dense field volume or external assets are required.
- Repeated samples with the same seed/configuration/position are reproducible.
- Default configuration: 4 octaves, base frequency 4, persistence 0.5, strength 1.0.


# Part B — Living Numerical Universe (Phases 06–10)

## Phase 06 — 26-Neighbour Relationship Network
- The sparse relationship graph supports up to 26 lattice-neighbour links per active particle.
- Lattice-neighbour enumeration covers the 3×3×3 cube, excludes the centre and clips at universe boundaries.
- Active-neighbour connection adds weighted links only between already-active neighbours; it never silently allocates extra particles.
- Existing manual links, bounded weights, deterministic coupled updates and automatic cleanup on deactivation remain supported.

## Phase 07 — Multi-channel Numerical Fields
- Four independently seeded, deterministic field channels can be sampled at one position.
- Each channel returns a bounded scalar potential and a finite 3D gradient.
- Channels are reconstructed on demand; no dense volume or external assets are stored.

## Phase 08 — Adaptive Activation
- Candidate addresses are sampled against the numerical field.
- A validated potential threshold and per-call activation budget control materialization.
- Reports examined, activated, below-threshold, already-active and capacity-skipped candidates.
- Activation is deterministic for fixed seeds, candidates, policy and current universe state.

## Phase 09 — Sparse Universe Memory
- Bounded history stores validated particle snapshots only when explicitly recorded.
- Global oldest-first eviction enforces the configured record limit.
- Latest state/history lookup, forgetting, and restoration into the active universe are supported.
- Archive format preserves identity, state, age and typed numeric properties.

## Phase 10 — Compact Archive Compression
- Adds a dependency-free PackBits-style run/literal codec.
- Compressed memory archives round-trip all supported particle properties.
- Decoder enforces output limits and rejects malformed, truncated, unsupported-version and trailing data.
- Disk save/load is supported with a 500 MiB archive cap, metadata checked before reading, and flush-to-disk on save.
- Memory record capacity is capped at 1,000,000 records; configured bounds prevent unbounded retention.
- Storage remains sparse and bounded by configured memory records; the 500 MB whole-application target still requires a separate measured release-size audit.

Part B automated validation includes Rust formatting, Clippy, unit/integration tests, and an optimized release build in GitHub Actions.

### Part B performance benchmark

Run the deterministic CPU benchmark with:

```bash
cargo bench --bench part_b
```

It reports adaptive activation throughput, snapshot recording time, compressed archive size, compression time, and decompression time on the current machine.

Part B includes automated tests and a CI-run CPU benchmark for activation, snapshot, and archive performance.


# Part C — Self-Organizing Numerical Universe (Phases 11–15)

## Phase 11 — Local topology formation
- Active particles can establish links to already-active lattice neighbours through a single deterministic self-organization pass.
- No inactive particle is implicitly materialized; per-particle degree remains capped at 26.
- Capacity exhaustion is handled as a bounded skip, not an unbounded retry.

## Phase 12 — Adaptive relationship plasticity
- Existing edge weights adapt using a bounded Hebbian-style correlation of the two endpoint values.
- Learning rate and decay are independently validated and capped.
- Updated weights remain in [-1, 1]; configurable weak-edge pruning removes links below threshold.
- Updates run against a staged universe clone and commit only on success.

## Phase 13 — Multi-scale numerical clock
- Four independent subsystem periods are driven by one deterministic monotonic tick.
- Each tick reports which scales are due; zero periods and tick overflow are rejected.
- No wall-clock or external timing service is required.

## Phase 14 — Integrity audit and recovery
- Audits particle state validity, dangling links, degree limits, and link-weight bounds.
- Deterministic repair removes dangling links discoverable from active endpoints.
- Corrupt particle state is reported rather than silently rewritten.

## Phase 15 — Unified scheduled universe cycle
- Scale 0: bounded particle dynamics step.
- Scale 1: self-organizing topology and weight adaptation.
- Scale 2: sparse memory snapshot.
- Scale 3: integrity audit.
- Snapshot writes are staged so a failed memory operation does not partially modify the existing memory store.

Part C remains a numerical simulation and self-organizing graph system. It is not a trained general intelligence or a media-generation engine. The logical 100-trillion address space remains virtual; active particle counts and graph degree are bounded by configuration.


# Part D — Numerical Pattern Discovery (Phases 16–20)

## Phase 16 — Multi-signal descriptor extraction
- Builds a reproducible 16-value descriptor from an active particle, its local graph neighbourhood, and four on-demand numerical field channels.
- Features are normalized and checked for finite values before they enter learning or archives.
- Descriptor extraction does not allocate inactive particles or retain dense field data.

## Phase 17 — Online prototype learning
- Observations update the nearest prototype using a bounded exponential moving average.
- A new prototype is created when the nearest match is outside the configured RMS-distance threshold.
- IDs, observation counts, ticks, and capacity are checked; oldest prototypes are evicted deterministically when capacity is full.
- Bulk learning is staged and commits only when the complete batch succeeds.

## Phase 18 — Similarity retrieval
- Queries use normalized RMS distance and deterministic ID tie-breaking.
- Results include distance, bounded similarity, observation count, and last-seen tick.
- Result limits are validated and bounded.

## Phase 19 — Prototype consolidation and forgetting
- Near-duplicate prototypes can be merged with observation-weighted feature means.
- Stale prototypes can be forgotten using the internal logical tick.
- Archive export/import is versioned, bounded, checksummed, and rejects malformed or corrupted data.

## Phase 20 — Pattern-guided active-state ranking
- Active particles can be ranked against a learned prototype using the same descriptor and similarity metric.
- Learning and ranking each examine at most 4,096 active particles per request; ranking output is capped at 1,024 results.
- Ranking is deterministic and does not change particle state or connections.

Part D adds an original numerical pattern-learning primitive, not general intelligence, natural-language understanding, or media generation. It learns clusters of observed numerical states; it does not infer arbitrary concepts or guarantee semantic correctness.


## Roadmap-aligned Part 3 — Mathematical Intelligence

The numerical universe now also includes a bounded reasoning primitive in `src/reasoning.rs`:
- deterministic forward-chaining over validated numerical facts and rules;
- explicit comparisons, derived conclusions and a trace of the rules that fired;
- staged inference: conflicting conclusions or capacity/iteration failures do not partially commit derived facts;
- bounded arithmetic expression evaluation with operator precedence, unary signs and parentheses;
- finite-value, input-length, key-size, rule-count, premise-count and inference-round limits.

This is a symbolic/numerical reasoning foundation, not a trained language model and not human-level general intelligence. It reasons over facts and rules supplied to it; it does not independently know arbitrary real-world facts.


### Original Learning Core

Part 3 also includes a small CPU-only trainable dense linear layer:
- deterministic initialization from a numeric seed;
- mini-batch mean-squared-error gradients;
- Adam parameter optimization with per-parameter first/second moments and bias correction;
- validated training data, finite-value checks, and bounded parameter/batch sizes;
- atomic parameter/optimizer-state updates when a batch succeeds.

This is a foundational trainable numerical component, not a deep language model or a trained media generator. The layer is linear; richer architectures and domain training require further implementation and evaluation.


## Roadmap-aligned Part 4 — Universal Generation foundations

The repository includes offline procedural output primitives driven by the original numerical field:
- **Visual:** deterministic RGB image generation and 24-bit BMP export.
- **Audio:** mono PCM WAV synthesis with bounded duration, sample rate and frequency.
- **Video:** animated GIF frame-sequence generation with bounded frame count and dimensions.
- **Spatial:** procedural height-field mesh export in Wavefront OBJ format.
- **Application structure:** escaped, self-contained HTML starter-page generation.
- **Language:** bounded English/Hindi greetings, arithmetic requests and exact stored-fact retrieval.

These are real, testable procedural generators and a small bilingual command/fact layer, not semantic prompt-to-media systems or open-domain language intelligence. They do not yet provide realistic learned visual styles, speech/music composition, MP4 encoding, rigged 3D assets, complete app source generation, or broad world knowledge. Those capabilities must not be labelled complete until implemented and evaluated.


## DYNO Image Generation Engine — prompt-guided procedural v1

The new `image_engine` accepts a bounded English/Hindi prompt and creates a composed raster scene using DYNO's own numerical field, deterministic prompt hashing, scene grammar and raster primitives. Supported scene concepts currently include sunset/sunrise, night/moon/stars, mountains, lake/river/sea, forest/trees and house; simple, natural and dreamlike palette directions are recognized. The output is an RGB image and can be exported as BMP.

This is a working offline procedural text-to-scene generator, not a trained diffusion or transformer model. It does not yet understand arbitrary objects, photorealism, complex relationships, typography, user reference images, inpainting or unrestricted prompts. Unsupported prompts return a typed error instead of silently fabricating a result.


### Generate an image from a prompt

Build and run the offline prompt-guided image engine:

```bash
cargo run --release -- image output.bmp 512 512 "sunset mountain lake"
cargo run --release -- image night.bmp 512 512 "रात में चाँद और पहाड़"
```

The command writes a BMP file in the current directory and prints the scene/style/elements selected by the deterministic prompt grammar. Supported vocabulary is documented in the image engine source; unknown concepts return a clear error.


## DYNO prompt-guided video v1

The offline video engine first creates a supported prompt scene using DYNO's image renderer, then produces a bounded animated sequence with deterministic camera drift, zoom and optional water-ripple motion. It exports a looping GIF using DYNO's in-repository GIF encoder. It accepts English/Hindi prompts within the current image-scene vocabulary.

```bash
cargo run --release -- video lake.gif 256 256 24 12 "sunset mountain lake"
cargo run --release -- video night.gif 192 192 30 15 "night moon stars lake"
```

This is a procedural animated scene, not realistic learned text-to-video. MP4/H.264 export, character animation, lip sync, complex scene continuity and arbitrary prompt understanding are not yet implemented. The video output is GIF and is limited to 256x256, 60 frames and 30 fps.
