# Evo — Evo-Devo & Neuroevolution Artificial Life

[![CI/CD](https://github.com/tre-systems/evo/actions/workflows/ci-cd.yml/badge.svg)](https://github.com/tre-systems/evo/actions/workflows/ci-cd.yml)
[![Live Demo](https://img.shields.io/badge/live-evo.tre.systems-4de3a7)](https://evo.tre.systems)
[![License: MIT](https://img.shields.io/badge/license-MIT-7aa2f7)](LICENSE)

A real-time artificial-life simulation written in **Rust**, compiled to **multi-threaded WebAssembly** (`rayon` + `SharedArrayBuffer`), rendered on **WebGPU** with custom WGSL shaders, and scored by a **zero-sample Web Audio engine** — running entirely in the browser.

**Live:** [evo.tre.systems](https://evo.tre.systems) · **Essays:** [Biology &amp; Evo-Devo](https://evo.tre.systems/biology) · [Generative Soundscape](https://evo.tre.systems/sound)

Requires a WebGPU-capable browser (Chrome, Edge, Safari, or WebGPU-enabled Firefox) and cross-origin isolation headers. Primitive 2- to 3-cell protocells develop bilateral multi-cell bodies, wire 10-6-3 recurrent neural brains through evolution, navigate basalt reefs via vision and diffusing chemical plumes, and drive a live Lydian / Dorian generative score. Installable as an offline-capable PWA.

![Evo Artificial Life Simulation](screenshot.png)

## Engineering Highlights

- **Bilateral Evo-Devo morphology** ([`src/genes/mod.rs`](src/genes/mod.rs)): Heritable `BodyPlan` trees (up to `10` modules, `16` expressed physical cells) unfold into `Core`, `Photo`, `Flagellum`, `Eye`, `Jaw`, and `Armor` organs, re-centered on true center of mass with exact moment of inertia, streamlining aspect ratio, and self-shading.
- **Unscripted 10-6-3 CTRNN controllers** ([`src/brain.rs`](src/brain.rs)): `144` synaptic weights combining leaky recurrent interneurons (`w_hh`), internal CPG oscillator, and direct Braitenberg skip links (`w_io`) — zero hardcoded steering, chasing, or fleeing functions.
- **Deterministic hybrid parallel tick** ([`src/simulation/mod.rs`](src/simulation/mod.rs), [`src/simulation/ecology.rs`](src/simulation/ecology.rs)): Parallel `rayon` sensory/neural evaluation (`sense_eval.rs`) over immutable snapshots (with precomputed sunlight per proxy), followed by deterministic serial integration, `24×24` rock-masked bilinear Eulerian plume diffusion, rock ray-occlusion, sustained mandible grapple predation (`9`-tick jaw cooldown, `cell_hp` dismemberment, `cell_bud` regrowth, tumbling `DebrisCell` pool `DEBRIS_CAP = 260`), **strain-based aging & disease/immunity** Red Queen cycles, **biparental courtship rituals & energy-conserving sexual crossover** with heterosis immunity boost, **territorial home anchoring & standoff displays**, **cross-species mutualistic symbiosis** (energy buffering, cleaner immunity, defense links), gestation-deferred energy-conserving mitosis, and organic nutrient envelopes (`ABSORB_TICKS = 12`). Lossless v2 snapshots (backward-compatible with v1) and SplitMix64 per-entity RNG (`mix_seed`) guarantee bit-exact replays.
- **Linear HDR WebGPU microscopy** ([`src/web/webgpu.rs`](src/web/webgpu.rs), [`src/shader.wgsl`](src/shader.wgsl), [`src/post.wgsl`](src/post.wgsl)): Zero-allocation WASM buffers (`28` floats / 112 B per cell carrying morphology + defense traits + live infection/courtship/territory/symbiosis state, `12` floats / 48 B per bond, `128` B uniform block with live vents, lens crossfade, and focus fade, linear RGB via exact sRGB EOTF) feed **8 scene draw pipelines** with oblique DIC relief, aposematic venom vesicles, cryptic countershading translucency, biofilm spore pustules, subtle pearl-rose courtship / amber territorial / teal symbiosis membrane tints, gossamer courtship & symbiosis filaments, world-scale layered basalt strata with cast shadows, curl-warped optical wave caustics, live hydrothermal vent plumes, curl-advected half-res wake trails, cytokinesis emergence & budding regrowth, 13 transient biological effects (`kind 0..12`), 3-tier blurred Karis bloom, AgX Punchy tone mapping (`2.2` decode), and subtle optical micro-grain.
- **Zero-sample generative audio** ([`web/js/audio.js`](web/js/audio.js)): Starts muted until enabled; polls **35 telemetry floats** every `160 ms` to drive per-habitat sonic profiles (`setHabitat(0..3)`), dual-voiced `D/G/A` (or habitat-shifted) Lydian↔Dorian pads (`0.38..0.62` S-curve), gated Lydian `#4` whisper, post-dip Chebyshev `T2` shimmer (lifted subtly by symbiosis, restlessness widened by infection), courtship fifth chimes, muted territorial pulses, soft spore pops, venom recoil stings, `6.0 s` `-60 dB` hall IR (`3400 Hz` post-LP), asymmetric ping-pong delay, brown air + benthic rumble, inspected-organism pulse, and a fixed-drive mastering chain (`1.09×` glue makeup, `4×` C² `0.950` ceiling) with post-limiter volume.
- **Verification & CI** ([`.github/workflows/ci-cd.yml`](.github/workflows/ci-cd.yml)): `43` Rust `#[test]` functions (`41` active under `cargo test`, including a `proptest` structural-invariant check, plus `2` `#[ignore]` soak tests), `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`, `wasm32` `build-std` check, plus Wrangler routing (`scripts/check-routing.mjs`) and Playwright Vulkan/SwiftShader WebGPU smoke tests (`scripts/smoke-test.mjs`).

## Controls

The dock starts hidden (`ui-idle`) and reveals on pointer or keyboard activity. Sound starts muted until you click the speaker button or press `M`.

- **Canvas:** **Click organism** opens the Microscope Specimen Inspector (anatomy + live 10-6-3 neural graph including `w_hh` arcs); **Click water** drops 14 plankton droplets; **Shift+Click / Double-click** seeds 8 protocells; **Drag** pans; **Scroll / Pinch** zooms.
- **Dock & Hotkeys:** **1 / 4** warp (`1×` / `4×`) · **G** hyper-lapse `+25 Gen` · **B** drop 14 Gen-0 ancestors · **E** toggle Fossil Record &amp; Muller ribbon · **Space** pause/resume · **A** autopilot microscope · **F** frame habitat · **N** new random seed · **R** restart habitat · **M** mute/unmute · **↑ / ↓** volume · **H / Esc** toggle lab drawer or close active overlay.
- **Left-Docked Tabbed Lab (`World` / `Optics` / `About`):** Switch habitats (**Tidal Pool**, **Abyssal Gradient**, **Open Pelagic**, **Primordial Soup**, **Random Seed**), run **Pause / Bottleneck / Lens** (`Anatomy`, `Lineage`, `Neural`, `Energy` with smooth crossfade), trigger **Selection Experiments** (**Solar Dim**, **Ancestors**, **Mutagen**, **Feed Plume**), tune **Habitat Physics** (`Sunlight`, `Nutrients`, `Mutation`, `Jaw Power`, `Currents`) and **Optics** (`Bioluminescence`, `Fluid Wakes`, `Magnification`, `Exposure`, `Keep screen awake`), **Share**, **Poster**, or open **Shortcuts**.

Try reproducible seeds directly:
- [`?habitat=abyss&seed=202607`](https://evo.tre.systems/?habitat=abyss&seed=202607) — Abyssal Gradient (single ancestor across a barrier ridge)
- [`?habitat=soup&seed=202607`](https://evo.tre.systems/?habitat=soup&seed=202607) — Primordial Soup (2-cell single ancestor)

## Quick Start

### Prerequisites

1. **Rust Nightly**: `rustup toolchain install nightly-2026-05-01 --component rustfmt,clippy,rust-src --target wasm32-unknown-unknown`
2. **Node.js & npm**: [Install Node.js](https://nodejs.org/) (Node 22+)
3. **WebGPU-capable browser**: Chrome, Edge, Safari, or WebGPU-enabled Firefox

### Installation & Local Dev

```bash
# Install toolchain components + npm dependencies
npm run setup

# Build threaded WASM + start local dev server (with COOP/COEP headers)
npm run build
npm run dev
# Open http://127.0.0.1:8788
```

## Key Commands

| Command | Description |
|---------|-------------|
| `npm run dev` | Start local Cloudflare Pages dev server (`127.0.0.1:8788`) |
| `npm run build` | Compile threaded WASM and stamp cache-busting versions |
| `npm run test:smoke` | Run Playwright live WebGPU + fallback + companion-page smoke tests |
| `npm run diagrams` | Render `docs/diagrams/*.dot` to PNG via Graphviz `dot` |
| `npm run check:diagrams` | Verify DOT diagrams render cleanly and committed PNGs exist |
| `npm run deploy` | Build and deploy to Cloudflare Pages |
| `cargo test` | Run Rust unit, property (`proptest`), and determinism tests (`41` active, `2` ignored soaks) |
| `cargo clippy --all-targets -- -D warnings` | Run strict Rust linter across lib, tests, examples, and benches |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | Build API docs with zero warnings |
| `cargo run --release --example headless -- [ticks] [seed] [habitat]` | Run fixed-seed native headless profiling/stats |
| `cargo bench` | Run Criterion `evo_devo_tick` benchmark |

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — module layout, tick pipeline, GPU ABI, post-processing, audio graph, and CI gates
- [Diagrams](docs/diagrams/README.md) — Graphviz architecture diagrams (system overview, simulation tick)
- [Simulation System](docs/SIMULATION_SYSTEM.md) — bilateral Evo-Devo, CTRNN brains, chemical plumes, predation, and conservation
- [Deployment](docs/DEPLOYMENT.md) — Cloudflare Pages and Cross-Origin Isolation headers
- [Backlog](BACKLOG.md) — ordered next work and known constraints
- [Agent Notes](AGENTS.md) — workflow, verification, and architecture rules

## License

MIT License — see [LICENSE](LICENSE).
