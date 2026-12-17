# Evo — Artificial Life Simulation

[![CI/CD](https://github.com/tre-systems/evo/actions/workflows/ci-cd.yml/badge.svg)](https://github.com/tre-systems/evo/actions/workflows/ci-cd.yml)
[![Live Demo](https://img.shields.io/badge/live-evo.tre.systems-4de3a7)](https://evo.tre.systems)
[![License: MIT](https://img.shields.io/badge/license-MIT-7aa2f7)](LICENSE)

A real-time artificial-life evolution simulation written in **Rust**, compiled to **multi-threaded WebAssembly** (`rayon` + `SharedArrayBuffer`), rendered on **WebGPU** with custom WGSL shaders, and scored by a **zero-sample Web Audio soundscape** — running entirely in the browser.

**Live:** [evo.tre.systems](https://evo.tre.systems) · **Essays:** [How the Biology Works](https://evo.tre.systems/biology) · [How the Sound Works](https://evo.tre.systems/sound)

Needs a WebGPU-capable browser (Chrome, Edge, Safari, or WebGPU-enabled Firefox). Thousands of gene-carrying deep-sea creatures evolve by natural selection — speciating into distinct hues and animated body plans, hunting, evading, riding curl-noise ocean currents, and driving a live D Lydian / D Dorian ambient score. Installable as an offline-capable PWA.

![Evo Artificial Life Simulation](screenshot.png)

## Engineering Highlights

- **Deterministic threaded ECS** ([`src/simulation/mod.rs`](src/simulation/mod.rs)): Read-all → parallel `rayon` compute (`par_chunks` over `SharedArrayBuffer`) → serial structural apply over `hecs`, using counter-based SplitMix64 per-entity RNG (`mix_seed(seed, id, tick)`) so every `?seed=` replays bit-for-bit identically regardless of thread scheduling.
- **Zero-hash counting-sort spatial grid & SoA cache** ([`src/spatial_grid.rs`](src/spatial_grid.rs), [`src/systems/mod.rs`](src/systems/mod.rs)): Flat 3-pass counting sort packs entities into cache-contiguous cells backed by Structure-of-Arrays neighbour buffers, verified with Criterion benchmarks ([`benches/simulation.rs`](benches/simulation.rs)) and a native CLI runner ([`examples/headless.rs`](examples/headless.rs)).
- **Zero-copy WASM → WebGPU HDR pipeline** ([`src/web/webgpu.rs`](src/web/webgpu.rs), [`src/shader.wgsl`](src/shader.wgsl), [`src/post.wgsl`](src/post.wgsl)): Packs entity, plankton-cloud, and shockwave instances directly from WASM linear memory into instanced GPU draws — rendering 5 procedural deep-sea anatomies, marine-snow current motes, decaying motion trails, a 3-tier Karis-weighted bloom pyramid, abyssal caustics, and AgX Punchy filmic tonemapping.
- **Live zero-sample generative audio** ([`web/js/audio.js`](web/js/audio.js)): Streams 12 ecological telemetry features (`audio_features()`) ~8×/sec to drive an analog-drifting stereo pad, Chebyshev `2x² − 1` octave shimmer, 7.5 s procedural hall convolver, filtered ocean noise bed, and look-ahead modal chorus voices.
- **End-to-end verification**: 113 Rust unit, property (`proptest`), and golden-seed determinism tests plus headless Chromium Playwright smoke tests ([`scripts/smoke-test.mjs`](scripts/smoke-test.mjs)) verifying COOP/COEP isolation, live WebGPU rendering, WebGPU-unavailable fallback, and companion pages on every deploy.

## Controls

The simulation stays completely unobstructed: the collapsed **⚙** handle fades away during stillness and reappears on pointer or keyboard activity. Clicking anywhere outside the open drawer closes it.

- **Canvas:** **Click / Tap** drops a renewable plankton cloud; **Shift+click / Double-click** seeds a burst of new life; **Drag** pans; **Scroll / Pinch** zooms.
- **Hotkeys:** **Space** pause/resume · **A** autopilot camera · **F** frame swarm · **N** new random universe (`?seed=`) · **R** restart seed · **M** mute/unmute · **↑ / ↓** volume · **H / Esc** toggle or close controls.
- **Drawer:** Switch curated worlds (**Reef Bloom**, **Abyssal Hunt**, **Plankton Drift**, **Speciation Clash**, **Random Universe**), trigger **Pause / Cull / Bloom**, tune **Ecosystem**, **Food field**, **Motion & Physics**, and **Visuals** (Glow, Trails, Size, Brightness, Colour lens, Wake Lock), **Share Seed**, **Save Poster** (crisp PNG export), or open **Shortcuts**.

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
| `npm run deploy` | Build and deploy to Cloudflare Pages |
| `cargo test` | Run Rust unit, property, and golden-seed determinism tests |
| `cargo clippy --all-targets -- -D warnings` | Run strict Rust linter across lib, tests, examples, and benches |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | Build API docs with zero warnings |
| `cargo run --release --example headless` | Run fixed-seed native headless benchmark/stats |
| `cargo bench` | Run Criterion hot-loop benchmarks |

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — crate layout, ECS tick pipeline, WebGPU post-processing, and PWA shell
- [Diagrams](docs/diagrams/README.md) — Graphviz architecture diagrams (system overview, simulation tick)
- [Simulation System](docs/SIMULATION_SYSTEM.md) — genetics, speciation, predation, currents, and food field
- [Deployment](docs/DEPLOYMENT.md) — Cloudflare Pages and Cross-Origin Isolation headers
- [Backlog](BACKLOG.md) — ordered next work and known constraints
- [Agent Notes](AGENTS.md) — workflow, verification, and architecture rules

## License

MIT License — see [LICENSE](LICENSE).
