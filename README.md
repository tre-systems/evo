# Evo — Artificial Life Simulation

A real-time artificial-life evolution simulation written in Rust with multi-threaded WebAssembly (`rayon` + `SharedArrayBuffer`), WebGPU rendering, and a zero-sample Web Audio soundscape, running entirely in the browser.

**Live:** [evo.tre.systems](https://evo.tre.systems) · **Essays:** [How the Biology Works](https://evo.tre.systems/biology) · [How the Sound Works](https://evo.tre.systems/sound)

Needs a WebGPU-capable browser (Chrome, Edge, Safari, or WebGPU-enabled Firefox). Thousands of gene-carrying deep-sea creatures evolve by natural selection — speciating into distinct hues and animated body plans, hunting, evading, riding curl-noise ocean currents, and driving a live D Lydian / D Dorian ambient score. Installable as an offline-capable PWA.

![Evo Artificial Life Simulation](screenshot.png)

## Controls

The simulation stays completely unobstructed: the collapsed **⚙** handle fades away during stillness and reappears on pointer or keyboard activity. Clicking anywhere outside the open drawer closes it.

- **Canvas:** **Click / Tap** drops a renewable plankton cloud; **Shift+click / Double-click** seeds a burst of new life; **Drag** pans; **Scroll / Pinch** zooms.
- **Hotkeys:** **Space** pause/resume · **A** autopilot camera · **F** frame swarm · **N** new random universe (`?seed=`) · **R** restart seed · **M** mute/unmute · **↑ / ↓** volume · **H / Esc** toggle or close controls.
- **Drawer:** Switch curated worlds (**Reef Bloom**, **Abyssal Hunt**, **Plankton Drift**, **Speciation Clash**, **Random Universe**), trigger **Pause / Cull / Bloom**, tune **Ecosystem**, **Food field**, **Motion & Physics**, and **Visuals** (Glow, Trails, Size, Brightness, Colour lens, Wake Lock), **Share Seed**, **Save Poster** (crisp PNG export), or open **Shortcuts**.
- **Sound:** On by default (unlocks on first interaction). Twelve live ecological features drive five pure-synthesis layers: stereo analog-drifting pad, Chebyshev octave-up shimmer, 7.5 s damped hall reverb, filtered ocean noise bed, plankton sparkle, and look-ahead modal chorus notes.

## Quick Start

### Prerequisites

1. **Rust Nightly**: `rustup toolchain install nightly-2026-05-01`
2. **WASM Target**: `rustup target add wasm32-unknown-unknown`
3. **Node.js & npm**: [Install Node.js](https://nodejs.org/)
4. **WebGPU-capable browser**: Chrome, Edge, Safari, or WebGPU-enabled Firefox

### Installation & Local Dev

```bash
# Install dependencies and set up environment
npm run setup

# Build WASM + start local dev server (with COOP/COEP headers)
npm run build
npm run dev
# Open http://localhost:8788
```

## Key Commands

| Command | Description |
|---------|-------------|
| `npm run dev` | Start local Cloudflare Pages dev server (`127.0.0.1:8788`) |
| `npm run build` | Compile threaded WASM and stamp cache-busting versions |
| `npm run test:smoke` | Run Playwright live WebGPU + fallback + companion-page smoke tests |
| `npm run deploy` | Build and deploy to Cloudflare Pages |
| `cargo test` | Run Rust unit, property, and determinism tests |
| `cargo clippy --all-targets -- -D warnings` | Run strict Rust linter |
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

MIT License.
