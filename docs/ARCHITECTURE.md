# Evolution Simulation — Architecture

> Scope: how the code is organized and how one rendered frame is produced. For the simulation *mechanics* — genes, movement styles, predation, statistics — see [SIMULATION_SYSTEM.md](SIMULATION_SYSTEM.md).

![System overview](diagrams/system-overview.png)

## Stack

| Layer | Choice | Notes |
|-------|--------|-------|
| Language | Rust (edition 2021) | Archetypal-ECS core; a few thousand lines across `src/` |
| ECS | `hecs` 0.11 | Lightweight archetypal ECS; systems are hand-orchestrated (no scheduler) |
| Parallelism | `rayon` | Parallel per-entity processing over ECS queries |
| Rendering | `wgpu` 29 (WebGPU) | Instanced quads → HDR scene + motion trails → bloom + ambient composite |
| In-browser threads | `wasm-bindgen-rayon` + `SharedArrayBuffer` | Requires cross-origin-isolation headers |
| Toolchain | nightly-2026-05-01 | Needed for `-Z build-std` (atomics-enabled `std` for WASM threads) |
| Host | Cloudflare Pages | Static `web/` directory served with `_headers` |

The toolchain is pinned because atomics + `build-std` are nightly-only. This pin is the project's main maintenance constraint — see [BACKLOG.md](../BACKLOG.md).

## Repo Layout

```
src/
├── lib.rs              # WASM entry: WebSimulation (#[wasm_bindgen]) wraps the sim for JS
├── config/             # SimulationConfig — all tunable parameters (serde, hot-swappable)
├── components.rs       # ECS components: Position, Velocity, Energy, Size, Color, MovementStyle
├── genes/              # Genetic model: generation, mutation, similarity, particle-life weights
├── simulation/         # Per-tick orchestrator (the read → compute → apply loop) + the drifting food field (food.rs)
├── spatial_grid.rs     # Dense counting-sort fixed grid for neighbour queries
├── systems/            # movement/ (mod, neighbors, forces), interaction/ (predation), energy, reproduction
├── stats/              # Population statistics for logging and headless metrics
├── web/                # WebGPU renderer + bloom post-process (wasm32-only deps)
├── shader.wgsl         # Particle shader: vertex (interpolation + camera) + fragment (additive glow)
└── post.wgsl           # Bloom: bright-pass → Gaussian blur → tonemapped composite
web/                    # Static frontend (index.html, biology.html, sound.html, css/, js/, manifest.json, sw.js, icons, og-card.png, _headers) — the deploy root
scripts/                # build-web.sh, wasm-pack.mjs (pinned binary runner), check-routing.mjs, smoke-test.mjs, setup.sh
examples/               # headless.rs — fixed-seed CLI timing and stats runner
benches/                # simulation.rs — Criterion benchmarks over the per-tick hot loop
```

## Patterns

The simulation is built from a small set of recurring patterns. Naming them once is the fastest way to read any individual file — every system, component, and data path is an instance of one of these. The sections after this one show the load-bearing ones in detail.

**Entity-Component-System (ECS).** State lives in a `hecs::World` as entities composed of plain-data components (`Position`, `Velocity`, `Energy`, `Size`, `Color`, `Genes`, `MovementStyle` — in `components.rs` and `genes/`). Components carry no behaviour; behaviour lives in systems. There is no scheduler — the orchestrator calls systems by hand.

**Stateless system-as-unit-struct.** Each system is a zero-sized unit struct (`MovementSystem`, `InteractionSystem`, `EnergySystem`, `ReproductionSystem` in `systems/`), held as a field on `Simulation` and instantiated once. Systems hold no state; they are namespaces for behaviour that takes the world and components as arguments.

**Read–Compute–Apply (deferred mutation).** The cardinal tick pattern. Each step: (1) **read** the world through immutable queries, (2) **compute** a `Vec<EntityUpdate>` in parallel under rayon — pure functions of the read state, no world mutation, and (3) **apply** the results serially in the orchestrator — writing each survivor's components in place, despawning the dead and any eaten prey, and spawning offspring. The invariant: *no system mutates `World` structure from inside a parallel query* — the parallel compute reads only immutable state (the world plus a per-tick neighbour cache), and every structural change happens in the serial apply.

**Command object (`EntityUpdate`).** The carrier between compute and apply (`simulation/mod.rs`). Every per-entity result — new position/velocity/energy/size, whether it reproduced, and any prey it ate — is packaged into one `EntityUpdate`, and the apply phase is its sole interpreter. This is what lets the compute phase stay pure and parallel.

**Dense spatial grid for neighbour queries.** `SpatialGrid` (`spatial_grid.rs`) buckets entities into a dense fixed-size 2D grid rebuilt serially each tick by a 3-pass counting sort (count → prefix sum → scatter) into contiguous per-cell slices (`offsets`, `slots`, `xs`, `ys`), with out-of-bounds positions clamped contractively to edge cells. A neighbour lookup scans contiguous row slices (`offsets[row_base + min_gx]..offsets[row_base + max_gx + 1]`) within the query radius with zero hashing — turning O(N²) all-pairs into near-O(N). The grid is queried once per entity per tick (reusing per-chunk scratch buffers) and the result is shared by movement, interaction, and reproduction. From the candidate cells each entity keeps its **nearest 20** neighbours (ranked by `(distance², entity_bits)` via partial selection + sort) — deterministic, free of directional bias, and capped for a bounded per-entity cost.

**Per-tick SoA neighbour cache.** The grid stores dense `u32` slot indices (`NeighborId`) into `NeighborCache` (`systems/mod.rs`), a Structure-of-Arrays (SoA) snapshot of every entity's hot fields (`entities`, `entity_bits`, `pos_x`, `pos_y`, `vel_x`, `vel_y`, `energy_current`, `energy_max`, `size_radius`, `genes`) populated in the same serial pass that builds the grid. Neighbour reads in movement, interaction, and reproduction become direct contiguous array indexing with zero `HashMap` lookups or scattered `world.get` calls, and because the cache is an immutable snapshot of the start-of-tick world it is shared directly across the parallel compute. Determinism is unaffected — the cached values match what the world holds at rebuild.

**System pipeline over a shared context.** All four systems implement one trait — `System::run(&self, ctx: &mut EntityContext)` (`systems/`) — and the orchestrator runs them in a fixed order (movement → interaction → energy → reproduction) over a single `EntityContext` carrying the read-only inputs and the mutable `new_*` working state. The per-system `*Params` structs (`MovementUpdateParams`, `InteractionParams`) and the orchestrator's `ProcessEntityParams` are the parameter-object form used to pass many borrows without long argument lists.

**Centralized archetype.** The creature component bundle is built in one place, `systems::creature_bundle`, used by both the initial spawn and reproduction so the archetype cannot drift between the two.

**Grouped configuration.** `SimulationConfig` is a struct of domain sub-structs (`population`, `physics`, `energy`, `reproduction` — `config/mod.rs`), serde-(de)serializable, with a `Default`. It is threaded read-only as `&config` to every system, and individual fields are tunable live through `WebSimulation::update_param` via a typed `SimParam` enum. `Genes` mirrors this shape with one sub-struct per trait domain.

**Deterministic, seeded simulation.** All randomness derives from a single `u64` seed through a counter-based per-entity RNG (`mix_seed(seed, entity_id, tick)` → a fast SplitMix64 `FastRng`). Each entity's stream depends only on the seed, its id, and the tick — not on thread scheduling — and neighbour selection (nearest-N) and structural mutation (sorted by id) are order-independent, so the same seed reproduces a run bit-for-bit. The frontend defaults to a curated seed (`12345`), reads an optional `?seed=<n>` query parameter, and lets the user roll a fresh universe via the `N` hotkey (updating `?seed=` in place for bookmarking/sharing).

**Phenotype from genotype (derived data).** Visible and effective traits are computed from genes, never stored independently: `Color` via `Genes::get_color()` (HSV→RGB), edibility via `can_eat()`, prey choice via `get_predation_preference()`, plus flat accessor shims (`speed()`, `sense_radius()`, …) over the nested gene structs. Genes are the single source of truth; phenotype is a pure function of them.

**FFI boundary facade.** `WebSimulation` and `WebGpuRenderer` (`lib.rs`, `web/webgpu.rs`) are the only `#[wasm_bindgen]` types. They own all JS-facing marshalling and delegate to an FFI-free core (`Simulation` returns plain Rust tuples). The boundary is the one place `Result<_, JsValue>` and raw pointers appear.

**Zero-copy render buffer.** Instead of per-creature draw calls, entities are packed into one flat `[f32]` (12 floats each) exposed to JS by raw pointer; the renderer reads it as instance data for a single instanced draw, and the shader does interpolation and the camera transform on the GPU (see Rendering Pipeline).

**Snapshot for interpolation.** Each tick snapshots positions into a flat entity-id-indexed `previous_positions` vector (generation-checked against `Entity::to_bits()`) before moving entities, so the renderer can interpolate between the last two sim states with zero per-tick `HashMap` churn — decoupling visual smoothness from tick rate. Because entities are updated in place, their ids are stable across ticks, so the snapshot matches the live entities and the interpolation is active.

**Graceful-skip error handling.** Component reads in the hot path use `if let Ok(...)` and silently skip entities that vanished mid-tick; despawns discard their `Result` (`let _ =`); the FFI boundary uses `Result`/`map_err`; other fallbacks use `unwrap_or(default)`. There are no `panic!`/`unwrap`/`expect` in non-test code.

Known consistency gaps and patterns under consideration are tracked in [BACKLOG.md](../BACKLOG.md).

## Simulation Tick

![Simulation tick: read, compute, apply](diagrams/simulation-tick.png)

`Simulation::update()` ([src/simulation/mod.rs](../src/simulation/mod.rs)) runs each step in three phases:

1. **Snapshot** — store previous positions (used for GPU-side interpolation between sim steps).
2. **Advance the food field** — drift and regrow the deterministic [food patches](SIMULATION_SYSTEM.md#food-field) (`src/simulation/food.rs`) serially, so the field is fixed for the whole tick and the parallel reads see a stable snapshot.
3. **Build spatial grid + neighbour cache** — one serial pass over the world populates the SoA `NeighborCache` and rebuilds the counting-sort `SpatialGrid`, so the compute phase reads contiguous flat arrays instead of scattered `world.get` or `HashMap` lookups.
4. **Compute then apply** — process every living slot in parallel across `rayon` chunks (`par_chunks(64)`, with a serial fast path for ≤128 entities) into a list of `EntityUpdate`s, then apply that list *serially*: write each survivor's `Position`/`Velocity`/`Energy`/`Size` in place via O(1) `world.query_one_mut`, deplete the food patches each fed creature grazed, despawn the starved/dead and any eaten prey (sorted/deduped in canonical entity order with zero hash tables), and spawn offspring.

This split exists because hecs mutation (in-place writes and spawn/despawn) is single-threaded. The compute phase is read-only against the world and fans out across cores under `rayon` (movement forces, predation targets, metabolism); each worker produces an `EntityUpdate` rather than touching shared state, and the serial apply step is the only writer. The cardinal rule: **never spawn/despawn or mutate the world from inside a parallel query.** (Neighbour queries and the spatial grid are covered under Patterns above.)

## Rendering Pipeline

The CPU never builds vertex geometry per entity. Instead:

1. `WebSimulation::update_entity_buffer()` ([src/lib.rs](../src/lib.rs)) flattens every entity into a packed `f32` buffer — **12 floats each**: `prev_x, prev_y, x, y, radius, r, g, b, health, style_id, speed_norm, sense_norm` — and returns a raw pointer into WASM linear memory (zero-copy). `health` (energy fraction), `style_id` (movement type), and the normalised `speed`/`sense` genes let the shader make the look reflect the creature's state *and* genotype.
2. `entity_count()` returns `buffer.len() / 12`.
3. The renderer ([src/web/webgpu.rs](../src/web/webgpu.rs)) reinterprets that slice directly as `&[Instance]` (`bytemuck::cast_slice` — the layouts are identical, so there's no per-frame copy), uploads it to a growable instance buffer, and issues a single instanced draw of a unit quad into an **HDR (`rgba16float`) scene target**. Creatures use **alpha blending** so dense colonies keep their colour instead of blowing out to white; food and effects (below) draw **additively** so they bloom.
4. Before the creatures, a zero-buffer **marine-snow** pass (`mote_vs`/`mote_fs`, 220 GPU-generated motes advected along the same curl-noise ocean current) and an instanced **food-cloud** pass (`update_food_buffer()` → 4 floats each: `x, y, radius, intensity`, `food_vs`/`food_fs` with domain-warped animated FBM tendrils and twinkling spores) render into the HDR scene.
5. `shader.wgsl` does the heavy lifting on the GPU on a HiDPI-scaled backing canvas (`devicePixelRatio` capped at 2×): it interpolates between `prev` and current position for smooth motion between sim steps, applies an **isotropic aspect-corrected** world→screen + camera (zoom/pan/pinch/auto-cam) transform, and renders each movement archetype as a distinct, animated translucent deep-sea organism (pulsing tentacled jellyfish grazers, finned whip-tail predators with glowing eyespots, glowing-spine schooling minnows with forked tail fins, rotating crystalline radiolarian stars, and morphing organelle amoebas) with genotype-stable seeds, `health`-driven vitality, and `sense`-scaled bioluminescent auras.
6. After the creatures, an **effects** pass (`update_effect_buffer()` → 6 floats each, `effect_vs`/`effect_fs`) draws double-harmonic expanding underwater shockwaves additively: warm-gold predation sparks, aqua-green bloom/seed bursts, and crimson cull waves.
7. A cinema-grade HDR post-process ([src/web/postprocess.rs](../src/web/postprocess.rs), `post.wgsl`) turns the HDR scene into the final frame: a **5-tap Karis soft-knee bright-pass** (1/2 res), **9-tap Jimenez radial tent downsamples** (1/4 & 1/8 res) with **5-tap bilinear-folded separable Gaussian blur**, and a **composite** pass combining the 3-tier bloom pyramid over a slowly drifting abyssal caustic backdrop through **Troy Sobotka AgX Punchy filmic tonemapping** and **Interleaved Gradient Noise (IGN)** dithering. A per-frame **trail fade** decays the scene before redrawing, leaving silky luminous wakes. The **Glow / Trails / Brightness / Size** sliders feed these stages live via `WebGpuRenderer::set_visual_params`.

## Audio

On by default, starting on the first interaction (browsers require a user gesture to unlock Web Audio). [web/js/audio.js](../web/js/audio.js) builds a **fully-synthesised** multi-layered deep-sea soundscape (no external samples): a 6-voice stereo analog-drifting lineage pad (shifting smoothly between D Lydian and D Dorian with species diversity and predation/crowding tension), an octave-up `2x² − 1` waveshaper shimmer send, a mono deep-sea sub-bass, a dual-low-passed ocean-current noise bed, 5 upper-harmonic plankton-sparkle LFO voices, and a look-ahead audio-clock melodic scheduler triggering soft stereo chorus notes, all routed through a 7.5 s damped stereo hall convolver (with decorrelated early reflections), warm feedback delay, subsonic HP, 4×-oversampled tanh tape saturation, breathing master filter, and compressor. Roughly 8 times a second it reads `WebSimulation::audio_features()` — 12 floats (`[population, avg_health, hue_bin0..5, activity, predation, diversity, crowding]`) — plus live camera zoom and pause state. Interactive gestures fire musical chords: water-drop chimes on food drop, ascending Lydian arpeggios on bloom/seed, and a deep tidal sigh on cull.

## Threading & WASM

In-browser multithreading needs `SharedArrayBuffer`, which browsers only expose in cross-origin-isolated contexts. That requires two response headers (set in `web/_headers`):

```
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

The thread pool is initialised from JS via `wasm-bindgen-rayon`. The atomics-enabled `std` is built from source (`-Z build-std`), which is why the toolchain is pinned to a specific nightly with `rust-src`.

## Build & Deploy

- `npm run build` → `scripts/build-web.sh`: builds via `scripts/wasm-pack.mjs` (pinned official `wasm-pack` binary cached under `target/wasm-pack/`, `CARGO_UNSTABLE_BUILD_STD=std,panic_abort`), patches `pkg/` once with the git-SHA `?v=` cache-busting query, copies `pkg/` → `web/pkg/`, and updates `?v=` URLs and cache revisions in `web/index.html`, `web/biology.html`, `web/sound.html`, `web/js/app.js`, `web/js/sentry-config.js`, and `web/sw.js`.
- `npm run dev` → `wrangler pages dev web` (serves `web/`, honours `_headers`, port 8788).
- `npm run test:smoke` → `scripts/smoke-test.mjs` (Playwright smoke test verifying cross-origin isolation, canvas render or WebGPU fallback notice, scenario switching, shortcuts popover, companion essay pages `/biology` & `/sound`, and zero page/request errors).
- `npm run deploy` → build, then `wrangler pages deploy web --project-name evo`.
- `cargo run --release --example headless` → native fixed-seed CLI runner for timing and stats (renderer dependencies are gated to `wasm32`, keeping native builds fast).
- `cargo bench` → Criterion benchmarks over `spatial_grid_rebuild`, `neighbor_lookup`, `movement`, `interaction`, and `full_tick`.
- CI (`.github/workflows/ci-cd.yml`) runs the verification gate on every push/PR, and on push to `main` builds, runs `check-routing.mjs` + `smoke-test.mjs` against local Wrangler, and deploys to Cloudflare Pages.

`pkg/` and `web/pkg/` are generated and git-ignored. There is no `wrangler.toml`; the Pages project name lives only in the deploy command.

## What This Architecture Deliberately Does Not Include

- **No server or persistence.** Everything runs client-side; there is no backend, database, or save/load.
- **No GPU compute for the simulation.** Neighbour search and physics are CPU + rayon; only rendering uses the GPU. (GPU-side spatial processing is a backlog idea, not current behaviour.)
- **No WebGL fallback.** The renderer targets WebGPU only (the `wgpu` `webgl` feature is not enabled) and requests `downlevel` device limits (`downlevel_defaults()` with fallback to `downlevel_webgl2_defaults()`, clamped to `max_texture_dimension_2d`) so lower-end adapters degrade gracefully; browsers without WebGPU or Cross-Origin Isolation display a persistent status notice.
- **A practical scaling ceiling.** The renderer's instance buffer starts at ~20,000 and grows on demand, but the CPU + rayon *simulation* tops out well below 100K–1M; that scale is exploratory and would need GPU compute (see BACKLOG).
