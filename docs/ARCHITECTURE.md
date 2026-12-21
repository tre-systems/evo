# Evo v2 — Architecture

> Scope: crate layout, tick execution, GPU ABI, rendering passes, audio pipeline, and deployment. For biological and physical rules — body plans, CTRNN inputs, plumes, predation, energy conservation — see [SIMULATION_SYSTEM.md](SIMULATION_SYSTEM.md).

![System overview](diagrams/system-overview.png)

## Stack

| Layer | Choice | Notes |
|-------|--------|-------|
| Language | Rust (edition 2021) | Plain `Vec<Organism>` storage — no external ECS crate |
| Parallelism | `rayon` 1.8 | Parallel read-only sensory & CTRNN evaluation per tick |
| Rendering | `wgpu` 29 (`BROWSER_WEBGPU`) | 8 instanced HDR scene pipelines → trails → 3-tier bloom → AgX Punchy |
| In-browser threads | `wasm-bindgen-rayon` 1.2 + `SharedArrayBuffer` | Requires COOP/COEP cross-origin isolation |
| Toolchain | `nightly-2026-05-01` | Required for `-Z build-std=std,panic_abort` atomics |
| Host | Cloudflare Pages | Static `web/` directory served with `_headers` |

## Repo Layout

```text
src/
├── lib.rs                 # #[wasm_bindgen] WebSimulation facade & zero-alloc buffer pointers
├── brain.rs               # 10-6-3 CTRNN + Braitenberg skip links (BrainGenome, BrainState, BrainSnapshot)
├── config/
│   ├── mod.rs             # HabitatMode (0..3), SimulationConfig, bounds & sanitize_f32
│   └── tests.rs           # 4 config unit tests
├── genes/
│   ├── mod.rs             # CellType, CellModule, BodyPlan, ExpressedBody, Genome, srgb_to_linear
│   └── tests.rs           # 9 unit tests + 1 proptest invariant test
├── habitat.rs             # Rocks, vents, 24×24 rock-masked plumes, diurnal cycle, ray-occlusion, nutrient fades
├── simulation/
│   ├── mod.rs             # Simulation struct, constructor, update() orchestrator, inspection
│   ├── organism.rs        # Organism state, RenderCell/Bond/Rock/Nutrient, Effect, InspectedSpecimen
│   ├── sense_eval.rs      # Rayon-parallel directional Eye vision, plume chemotaxis, CTRNN, propulsion
│   ├── physics.rs         # Anisotropic drag, walls/rocks, nutrient intake, collisions, contagion & predation
│   ├── ecology.rs         # Aging & disease/immunity, courtship crossover, territory displays & symbiosis
│   ├── reproduction.rs    # Strict energy-conserving mitosis, carrion reaping, rescue inflow, user actions
│   ├── export.rs          # Zero-alloc GPU buffer writers, 35-float audio telemetry, specimen/evolution JSON
│   ├── clades.rs          # CladeRegistry, medoid FossilRecord (cap 6), Shannon H', extinctions
│   ├── rng.rs             # SplitMix64 FastRng, mix_seed, deterministic salts
│   ├── snapshot.rs        # Versioned lossless JSON snapshot export/restore (v2 + v1 backcompat, 8 MB cap)
│   └── tests.rs           # 27 active tests + 2 #[ignore] soak tests
├── web/
│   ├── mod.rs             # wasm32-only module exports
│   ├── webgpu.rs          # WebGpuRenderer: 8 scene pipelines, static rock cache, growable buffers
│   └── postprocess.rs     # Rgba16Float HDR targets, ping-pong wake trails, 3-tier bloom pyramid
├── shader.wgsl            # Backdrop, rocks, motes, nutrients, wakes, bonds, DIC cells, 13 effect kinds
└── post.wgsl              # Reprojected trails, Karis bright-pass, Jimenez tent, Gaussian blur, AgX, IGN dither
web/                       # Cloudflare Pages deploy root (index.html, biology.html, sound.html, css/, js/, sw.js, _headers)
scripts/                   # build-web.sh, wasm-pack.mjs, check-routing.mjs, smoke-test.mjs, render/check-diagrams.mjs
examples/headless.rs       # Native fixed-seed profiling/telemetry CLI
benches/simulation.rs      # Criterion benchmark (`evo_devo_tick`)
```

## Core Patterns

- **Flat domain storage (no `hecs` / no spatial grid).** Live organisms sit in `Simulation::organisms: Vec<Organism>` with default population cap `120` (`MAX_POPULATION_LIMIT = 1000`). Broadphase checks test bounding radii directly against a contiguous read-only `Vec<OrgSenseProxy>` snapshot — fast, simple, cache-friendly, and free of grid rebuild overhead or hash-map ordering nondeterminism.
- **Read–Evaluate–Commit tick.** Sensory evaluation, eye ray-occlusion against basalt rocks, plume sampling, CTRNN stepping, flagellar force/torque math, and photosynthesis run in parallel via `self.organisms.par_iter().map(evaluate_organism).collect_into_vec(&mut self.evals_buf)`. Integration, nutrient intake, collisions/predation, deterministically shuffled mitosis, carrion reaping, and rescue inflow commit serially in canonical order.
- **Zero steady-state scratch allocations.** `Simulation` owns reusable buffers (`proxies_buf`, `evals_buf`, `consumed_buf`, `bite_events_buf`, `repro_order_buf`, `newborns_buf`, `new_effects_buf`). `WebSimulation` owns reusable GPU export vectors (`cell_buffer`, `bond_buffer`, `rock_buffer`, `nutrient_buffer`, `effect_buffer`) filled in place by `sync_render_buffers()`.
- **Deterministic counter-based RNG.** All randomness comes from a single `u64` seed mixed through SplitMix64 (`mix_seed(seed, salt_or_id, step)`). Interactive user actions increment `action_nonce` so two identical same-tick drops produce distinct coordinates while still replaying identically.
- **Exact linear-light color pipeline.** `Genome::lineage_linear_rgb()` applies the IEC 61966-2-1 sRGB→linear EOTF before writing GPU buffers; UI JSON (`lineage_srgb()`, hue values) stays in sRGB/HSL.
- **FFI facade boundary.** Only `WebSimulation` and `WebGpuRenderer` carry `#[wasm_bindgen]`. The core `Simulation` has zero WebAssembly or JS dependencies and compiles cleanly on native targets for tests, `examples/headless.rs`, and `benches/simulation.rs`.

## Simulation Tick

![Simulation tick pipeline](diagrams/simulation-tick.png)

`Simulation::update()` (`src/simulation/mod.rs`) advances one deterministic tick:

1. Increment `step`, compute `flow_phase`, sinusoidal `diurnal_factor` (`1800`-tick period, `[0.20, 1.0]`), `solar_scale`, inverse `upwelling_mul` (`1.0..1.75×` driven by live `solar_scale / base_sun`), and decrement active shock timers (`solar_dim_ticks`, `mutagen_ticks`).
2. `habitat.update(...)` — advect drifting nutrients along curl currents (and glide absorbed droplets toward `absorb_x`/`absorb_y`), emit scents into `24×24` rock-masked `food_plume` and wound/lysis-only `alarm_plume` grids, run 4-neighbor Neumann diffusion + decay, and replenish plankton/mineral droplets.
3. Build read-only `proxies_buf` (`OrgSenseProxy`) and run `evaluate_organism` in parallel via `rayon` into `evals_buf`.
4. `integrate_physics(...)` — snapshot `prev_world_cells`, step brain/timers/flashes, heal `cell_hp` & bud `cell_bud` regrowth, apply thrust/torque and anisotropic drag, advect by ocean currents, clamp to rocks and walls, apply senescence & energy delta.
5. `consume_nutrients()` — ingest plankton, mineral, and carrion droplets weighted by `(NutrientKind, CellType)`, initiating `ABSORB_TICKS = 12` phagocytic pull while awarding energy immediately.
6. `resolve_collisions_and_predation(...)` — pairwise cell-cell separation, post-separation rock/wall clamping (preserving `prev_world_cells`), genetic-distance-gated jaw attacks (`9`-tick cooldown, `GRAPPLE_HOLD_TICKS = 22` mandible lock & thrashing, `cell_hp` subtree dismemberment into `DebrisCell`s), chitin deflection, `0.68` trophic transfer, `32%` carrion spill, and tracked siphon/lysis/spray effects.
7. `run_reproduction(...)` — deterministic Fisher-Yates shuffle (`repro_order_buf`), `PendingChild` gestation deferral (`MAX_GESTATION_TICKS = 140`) with upkeep-scaled reserves (`55×`/`45× base_upkeep`), strict energy-conserving mitosis (`parent_after + child_energy + build_cost == parent_before`), clade branching.
8. `reap_dead(...)` & `maybe_rescue_inflow(...)` — dissolve dead organisms (and `cull()` victims) into tumbling `DebrisCell`s (`DEBRIS_CAP = 260`), lysis bursts (`kind = 7.0`), and 52% carrion recycle; emit emergence ripples for mode-respecting rescue spores below `rescue_floor`.
9. Age debris, transient effects, and nutrient absorption targets (`org_index_buf`), refresh tracked endpoints (`src_org_id`/`dst_org_id`), and record `EvolutionSnapshot` + distinct-organ medoid fossils every `HISTORY_STRIDE = 24` ticks.

## GPU ABI & Rendering Pipeline

`WebSimulation::sync_render_buffers()` packs flat `f32` arrays in WASM linear memory, reinterpreted via `bytemuck::cast_slice` in `src/web/webgpu.rs` with compile-time layout assertions:

| Buffer | Stride | Layout |
|--------|--------|--------|
| `SimulationUniforms` | `128` B (`8 × vec4`) | World/camera/time/habitat/shock params (`0..48`), `vents[4]` (`48..112`), `prev_color_mode`, `color_blend`, `focus_fade`, `_pad_u` (`112..128`) |
| `CellInstance` | `28` floats (`112 B`) | `prev_pos(2)`, `curr_pos(2)`, `radius(1)`, linear `rgb(3)`, `cell_type(1)`, `world_angle(1)`, `health(1)`, `neural_activity(1)`, `phase_drive(1)`, `birth_progress(1)` (min with `cell_bud`), `highlight(1)`, `ancestor_flag(1)`, `extra(4)` (`age_frac, org_seed, squash, damage/debris`), `traits(4)` (`toxin, camouflage, toxin_resist, 0.0`), `ecology(4)` (`infection, mating_display, territory, symbiosis`) |
| `BondInstance` | `12` floats (`48 B`) | `prev_endpoints(4)`, `curr_endpoints(4)`, linear `rgb(3)`, `width_highlight(1)` (`±100` highlight tag; width scaled by birth/bud growth) |
| `RockInstance` | `4` floats (`16 B`) | `x, y, radius, seed` (cached in `rock_cache`, cleared on habitat change) |
| `NutrientInstance` | `4` floats (`16 B`) | `x, y, r_vis, kind + intensity` (`0`=plankton, `1`=mineral, `2`=carrion; scaled by `visual_envelope()`) |
| `EffectInstance` | `8` floats (`32 B`) | `x, y, aux_x, aux_y, life, life_step, kind, hue` (`kind 0..12`) |

Every frame executes three GPU command passes (`Rgba16Float` HDR):

1. **Wake Trail Pass (half-res ping-pong):** `fade_trails` reprojects the previous wake buffer by camera delta with analytic divergence-free curl advection, 5-tap water diffusion, and decay; `wake_pipeline` draws additive flagellar wake ribbons.
2. **Microscopy Scene Pass (8 draw pipelines):**
   1. `backdrop_pipeline` — volumetric sunlit shafts, dual-phase curl-warped optical wave caustics attenuated in abyssal water, live `uniforms.vents[0..4]` thermal plumes & embers, smoothed shock tints
   2. `mote_pipeline` — `240` edge-faded parallax marine-snow motes
   3. `rock_pipeline` — world-scale layered basalt strata outcrops with 3-tap forward finite-difference normals, olive-emerald biofilm ledges, and cast floor shadows (premultiplied alpha)
   4. `nutrient_pipeline` — additive drifting plankton, mineral, and carrion droplets with spawn/expiry/absorption envelopes
   5. `composite_trails_pipeline` — hue-preserving shoulder-compressed fluid wakes (additive)
   6. `bond_pipeline` — interpolated wet cytoplasmic membrane bridges with outer sheath & budding thickness growth (premultiplied alpha)
   7. `cell_pipeline` — organ-specific micro-anatomy with screen-consistent oblique DIC relief, dark eye sockets, solid chitin mandibles, ER/vacuole noise, elastic squash, pan-organ senescence cues, cytokinesis emergence (`0.18× → 1.0×` + elastic swell), progressive debris tears, gold ancestor ring, smoothly faded optical reticle & clade dimming (premultiplied alpha)
   8. `effect_pipeline` — `8` effect kinds with organic fade-in attack envelopes: puncture spray (`0`), nutrient dispersal (`1`), warped liquid selection pressure wave (`2`), thin iridescent speciation ripple (`3`), live-tracked mitotic tether (`4`), chitin deflection crescent (`5`), live-tracked cytoplasmic feeding siphon (`6`), cellular lysis burst (`7`)
3. **Post-Process Pass:** 5-tap Karis soft-knee bright-pass (`threshold = 0.88`, `knee = 0.52`, full→1/2), 5-tap separable Gaussian H/V blur on `1/2` (`bloom_half_b_view`), 9-tap Jimenez radial tent downsamples (1/2→1/4, 1/4→1/8) with 5-tap Gaussian H/V blur at 1/4, 3-tier bloom combine (`0.34 / 0.42 / 0.24 × 0.62`), vignette, adaptive exposure, shadow-preserving AgX Punchy filmic tonemap (`2.2` decode, toe-safe `1.08` punch, linear saturation `1.22`), monochrome optical micro-grain (`~0.35%`), and triangular IGN dither (`0.75 / 255` in sRGB).

## Audio Engine

`web/js/audio.js` boots **honestly muted** (the `AudioEngine` and `6.0 s` hall IR are not allocated until sound is toggled on). Once active, `app.js` polls `audio_features()` (**35 floats**, backward-compatible with `20`/`26`/`29`-float callers) every `160 ms`:

- **Layers:** 6-voice dual-modal pad (habitat-configured roots via `setHabitat(0..3)` with steepened `0.38..0.62` equal-power Lydian/Dorian S-curve), sunlit Lydian `#4` whisper (gated out at `dorianWeight ≥ 0.40` and for `4 s` across root shifts), post-dip wet-only Chebyshev `T2` shimmer (`280 HP → 4× OS 2x² → 520 HP → BP`), mono sub-bass, `4.0 s` DC-zero peak-normalized (`0.55`) brown aquatic air + `0.58×` benthic rumble, inspected-organism pulse, and `MAX_POLYPHONY = 14` (`3` reserved cue slots, `22 ms` steal fade + `60 ms` cleanup) running `bell`/`tri`/`saw` `phraseMotif` voices plus `clarityBus` division/deflect cues, lysis, bite, and diatonic speciation triads. Async `resume()` calls are guarded by `suspendSeq` against rapid toggle races.
- **Space & Mastering:** `24 ms` pre-delayed `6.0 s` `-60 dB` hall IR (`12` early taps at `0.34` amp, `2.7–4.7 ms` L/R jitter, `3400 Hz` post-LP); asymmetric ping-pong dub delay (habitat-tuned times around `535/357 ms`, `160 HP`, `1950/1650 LP`, `0.38` cross-feedback); fixed-drive mastering (`preFxGain 0.85 → 34 HP → 680 Hz -3.2 dB → 0.10 Hz breath LP → parallel 4× tanh(2.1x) 16/84 → glue comp -18 dB 2.8:1 makeup 1.09 → limiter -2.5 dB 20:1 → 4× C² cubic ceiling 0.950 (len 2049) → post-limiter outputGain`).

## Threading, Build & CI Gates

In-browser multithreading uses `SharedArrayBuffer`, enabled by COOP/COEP headers in `web/_headers`:

```text
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

- `npm run build` (`scripts/build-web.sh`) compiles WASM via `scripts/wasm-pack.mjs` (`CARGO_UNSTABLE_BUILD_STD=std,panic_abort`), patches `?v=<sha>` URLs inside `pkg/` before copying to `web/pkg/`, updates `web/index.html`, `web/biology.html`, `web/sound.html`, `web/js/app.js`, and `web/sw.js`, and writes `web/js/sentry-config.js`.
- CI (`.github/workflows/ci-cd.yml`) enforces `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`, and `CARGO_UNSTABLE_BUILD_STD=std,panic_abort cargo check --target wasm32-unknown-unknown`. On pushes to `main`, it runs `npm run build`, boots local Wrangler (`127.0.0.1:8788`), runs `node scripts/check-routing.mjs` and `node scripts/smoke-test.mjs` (launching Linux headless Chromium with `--use-vulkan=swiftshader`, `--use-webgpu-adapter=swiftshader`, `--enable-features=Vulkan`, and `--enable-unsafe-swiftshader` for stable software canvas presentation), and deploys `web/` to Cloudflare Pages.

## Deliberate Scope Limits

- **Client-side only:** No backend, database, or server persistence; universes share via `?habitat=...&seed=...`.
- **CPU + rayon simulation:** Physics and neural stepping run on CPU Web Workers, while WebGPU handles rendering only. Practical default cap is `120` multi-cell organisms (hard limit `1000`).
- **WebGPU only (no WebGL fallback):** Requests `downlevel_defaults()` with fallback to `downlevel_webgl2_defaults()`. Unsupported or unisolated browsers display a persistent `#status-notice` card.
