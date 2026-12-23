# Evo — Evo-Devo & Neuroevolution Artificial Life

[![CI/CD](https://github.com/tre-systems/evo/actions/workflows/ci-cd.yml/badge.svg)](https://github.com/tre-systems/evo/actions/workflows/ci-cd.yml)
[![Live Demo](https://img.shields.io/badge/live-evo.tre.systems-4de3a7)](https://evo.tre.systems)
[![License: MIT](https://img.shields.io/badge/license-MIT-7aa2f7)](LICENSE)

A real-time artificial-life simulation written in **Rust**, compiled to **multi-threaded WebAssembly** (`rayon` + `SharedArrayBuffer`), rendered on **WebGPU** with custom WGSL shaders, and scored by a **zero-sample Web Audio engine** — running entirely in the browser.

**Live:** [evo.tre.systems](https://evo.tre.systems) · **Essays:** [Biology &amp; Evo-Devo](https://evo.tre.systems/biology) · [Generative Soundscape](https://evo.tre.systems/sound)

Requires a WebGPU-capable browser (Chrome, Edge, Safari, or WebGPU-enabled Firefox) and cross-origin isolation headers. Primitive 2- to 3-cell protocells develop bilateral multi-cell bodies, wire 10-6-3 recurrent neural brains through evolution, navigate basalt reefs via vision and diffusing chemical plumes, and play a live score in which every lineage has its own inherited tune. Installable as an offline-capable PWA.

![Evo Artificial Life Simulation](screenshot.png)

## Engineering Highlights

- **Bilateral Evo-Devo morphology** ([`src/genes/mod.rs`](src/genes/mod.rs)): Heritable `BodyPlan` trees (up to `10` modules, `16` expressed physical cells) unfold into `Core`, `Photo`, `Flagellum`, `Eye`, `Jaw`, and `Armor` organs, re-centered on true center of mass with exact moment of inertia, streamlining aspect ratio, and self-shading.
- **Unscripted 10-6-3 CTRNN controllers** ([`src/brain.rs`](src/brain.rs)): `144` synaptic weights combining leaky recurrent interneurons (`w_hh`), internal CPG oscillator, and direct Braitenberg skip links (`w_io`) — zero hardcoded steering, chasing, or fleeing functions.
- **Deterministic hybrid parallel tick** ([`src/simulation/mod.rs`](src/simulation/mod.rs), [`src/simulation/ecology.rs`](src/simulation/ecology.rs)): Parallel `rayon` sensory/neural evaluation (`sense_eval.rs`) over immutable snapshots (with precomputed sunlight per proxy), followed by deterministic serial integration, `24×24` rock-masked bilinear Eulerian plume diffusion, rock ray-occlusion, sustained mandible grapple predation (`9`-tick jaw cooldown, `cell_hp` dismemberment, `cell_bud` regrowth, tumbling `DebrisCell` pool `DEBRIS_CAP = 260`), **strain-based aging & disease/immunity** Red Queen cycles, **biparental courtship rituals & energy-conserving sexual crossover** with heterosis immunity boost, **territorial home anchoring & standoff displays**, **cross-species mutualistic symbiosis** (energy buffering, cleaner immunity, defense links), gestation-deferred energy-conserving mitosis, and organic nutrient envelopes (`ABSORB_TICKS = 12`). Lossless v2 snapshots (backward-compatible with v1) and SplitMix64 per-entity RNG (`mix_seed`) guarantee bit-exact replays.
- **Living HDR bodies on WebGPU** ([`src/web/webgpu.rs`](src/web/webgpu.rs), [`src/shader.wgsl`](src/shader.wgsl), [`src/post.wgsl`](src/post.wgsl)): Each organism is one translucent membrane, a smooth-minimum distance field over its cells, with working organs inside: beating tails, blinking eyes, mandibles, chloroplasts, armor scales, and a nucleus that brightens with neural activity. Zero-allocation WASM buffers feed ten HDR scene pipelines covering light shafts, caustics, faceted reefs, vent plumes, half-res wakes, and 13 transient effects, followed by 3-tier bloom and AgX tone mapping.
- **A score that evolves** ([`web/js/score.js`](web/js/score.js), [`web/js/instruments.js`](web/js/instruments.js), [`web/js/audio.js`](web/js/audio.js)): Each lineage owns a melody that mutates when it splits, so relatives sound related. Body type picks the instrument, position on screen sets the pan, the singing creature glows, the harmony darkens as predation rises, and fewer lineages play at night. The piece moves through sections of three to six minutes, chosen by the state of the tank, with near-silences between, and when a lineage branches you hear its parent's tune and then its own. The writing follows Multivibrator's ambient pieces: slow fields, tape-like voices and a dark hall. Everything is synthesized in Web Audio, and sound starts muted.
- **Field notes** ([`web/js/naturalist.js`](web/js/naturalist.js)): Plain-language notes report measured changes as they happen, such as a mutation that gives the first creature eyes, whether eyes then spread or stay rare, new and extinct lineages, outbreaks, partnerships, and what a night costs the sunlight feeders.
- **Day and night** ([`src/habitat.rs`](src/habitat.rs), [`web/js/days.js`](web/js/days.js)): The light falls and returns every minute, and the tank dims toward indigo with it. Creatures that starve turn pale and sink, while those that are killed burst.
- **Phones** ([`web/js/viewport.js`](web/js/viewport.js), [`web/css/phone.css`](web/css/phone.css)): Upright, the tank sits above the notes. Tapping a creature follows it in the space its panel leaves free. Resolution drops only when that makes frames faster.
- **Leap ahead** ([`web/js/jump.js`](web/js/jump.js)): `+25 Gen` dims the tank, counts generations, then shows a founder beside its typical descendant, how many of the creatures alive at the start still have family, and the lineage's tune before and after.
- **Follow a family** ([`web/js/family.js`](web/js/family.js), [`src/simulation/kinship.rs`](src/simulation/kinship.rs)): Clicking a creature follows it and its descendants. When it dies the view moves to a relative, and when the last one dies a notice says how long the family lasted and how many of the others alive at the start still have a line. **Trace back** lays out a creature's lineages to its founder and plays the tune at each step.
- **Verification & CI** ([`.github/workflows/ci-cd.yml`](.github/workflows/ci-cd.yml)): `63` Rust `#[test]` functions (`61` active under `cargo test`, including a `proptest` structural-invariant check, plus `2` `#[ignore]` soak tests), Node tests for the score, narration, leap ahead, followed families, camera, screen recovery, error reporting and build scripts, `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`, `wasm32` `build-std` check, plus Wrangler routing (`scripts/check-routing.mjs`) and Playwright Vulkan/SwiftShader WebGPU smoke tests (`scripts/smoke-test.mjs`).

## Controls

The dock starts hidden (`ui-idle`) and reveals on pointer or keyboard activity. Sound starts muted until you click the speaker button or press `M`.

- **Canvas:** **Hover** names a creature and says what it is doing; **Click organism** opens the Microscope Specimen Inspector (anatomy + live 10-6-3 neural graph including `w_hh` arcs) and follows the creature's family; **Click water** clears a selection, or drops 14 plankton droplets if nothing is selected; **Shift+Click / Double-click** seeds 8 protocells; **Drag** pans; **Scroll / Pinch** zooms toward the pointer.
- **Dock & Hotkeys:** **1 / 4** warp (`1×` / `4×`) · **G** leap ahead `+25 Gen` (**Esc** stops early) · **B** drop 14 Gen-0 ancestors · **E** toggle Fossil Record &amp; Muller ribbon · **Space** pause/resume · **A** autopilot microscope · **F** frame habitat · **N** new random world in the same habitat · **R** restart habitat · **M** mute/unmute · **↑ / ↓** volume · **H / L** toggle lab drawer · **Esc** close the active overlay.
- **Left-Docked Tabbed Lab (`World` / `Optics` / `About`):** Switch habitats (**Tidal Pool**, **Abyssal Gradient**, **Open Pelagic**, **Primordial Soup**, or a **New random world** in the current one), run **Pause / Bottleneck / Lens** (`Anatomy`, `Lineage`, `Neural`, `Energy` with smooth crossfade), trigger **Selection Experiments** (**Solar Dim**, **Ancestors**, **Mutagen**, **Feed Plume**), tune **Habitat Physics** (`Sunlight`, `Nutrients`, `Mutation`, `Jaw Power`, `Currents`) and **Optics** (`Bioluminescence`, `Fluid Wakes`, `Magnification`, `Exposure`, `Keep screen awake`), **Share**, **Poster**, or open **Shortcuts**.

Try reproducible seeds directly:
- [`?habitat=abyss&seed=24`](https://evo.tre.systems/?habitat=abyss&seed=24) — Abyssal Gradient (single ancestor across a barrier ridge)
- [`?habitat=soup&seed=29`](https://evo.tre.systems/?habitat=soup&seed=29) — Primordial Soup (2-cell single ancestor)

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
| `npm run build` | Compile threaded WASM and put the site together in `dist/` |
| `npm run assemble` | Rebuild `dist/` after editing `web/` only |
| `npm run test:web` | Run Node tests for the score, narration, families, camera, screen recovery, error reporting and build scripts |
| `npm run test:smoke` | Run Playwright live WebGPU + fallback + companion-page smoke tests |
| `npm run diagrams` | Render `docs/diagrams/*.dot` to PNG via Graphviz `dot` |
| `npm run check:diagrams` | Verify DOT diagrams render cleanly and committed PNGs exist |
| `npm run deploy` | Build and deploy to Cloudflare Pages |
| `cargo test` | Run Rust unit, property (`proptest`), and determinism tests (`61` active, `2` ignored soaks) |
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
