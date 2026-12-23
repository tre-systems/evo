# Evo

[![CI/CD](https://github.com/tre-systems/evo/actions/workflows/ci-cd.yml/badge.svg)](https://github.com/tre-systems/evo/actions/workflows/ci-cd.yml)
[![Live](https://img.shields.io/badge/live-evo.tre.systems-4de3a7)](https://evo.tre.systems)
[![License: MIT](https://img.shields.io/badge/license-MIT-7aa2f7)](LICENSE)

Evo is a tank of small creatures that evolve while you watch. Each one grows its body from inherited genes and steers with its own small neural network. Nobody tells them how to swim, feed or flee: young differ slightly from their parents, and the ones that eat and breed pass their differences on.

**[Open the tank](https://evo.tre.systems)** · [How the biology works](https://evo.tre.systems/biology) · [How the sound works](https://evo.tre.systems/sound)

![Many-celled creatures with eyes, jaws, armor and tails among reef rocks and glowing vents](screenshot.png)

It runs in the browser: a Rust simulation compiled to multi-threaded WebAssembly, drawn with WebGPU, with music synthesized live in Web Audio. You need a browser with WebGPU, such as current Chrome, Edge or Safari, or Firefox where WebGPU is enabled. It can be installed and used offline.

## What to try

- **Follow a family.** Click a creature. The view stays with it and its descendants, and tells you when the last one dies. **Trace back** lays out its line to the founder.
- **Leap ahead.** Press **G** to run 25 generations at full speed, then compare a founder with its typical descendant.
- **Listen.** Press **M**. Each lineage has its own melody, and a new branch inherits its parent's with a note or two changed. Body type picks the instrument, and the state of the tank picks the harmony.
- **Interfere.** Open the Lab with **H** to dim the sun, raise the mutation rate, halve the population or bring back the first ancestors.
- **Change the world.** There are four habitats: Tidal Pool, [Abyssal Gradient](https://evo.tre.systems/?habitat=abyss&seed=24), [Open Pelagic](https://evo.tre.systems/?habitat=pelagic&seed=4) and [Primordial Soup](https://evo.tre.systems/?habitat=soup&seed=29). The same habitat and seed always start the same world.

## What evolves, and what does not

Creatures have up to 16 cells of six kinds: core, sunlight, tail, eye, jaw and armor. A recurrent network with 10 senses, 6 hidden neurons and 3 outputs drives them. Bodies, brains, toxins, camouflage, immunity and social traits are all inherited and all mutate.

Natural selection is measured here, not assumed. In 24 test worlds, creatures around generation 50 carried more sunlight cells and stronger immunity than lineages that only mutate, and fewer eyes. Bodies do not reliably grow beyond what chance alone gives, and no steady cycle of predators and prey has been found. The [Biology page](https://evo.tre.systems/biology) gives the figures and lists every place where the model is helped along or simplified.

## How it is built

- **Simulation** ([`src/simulation/`](src/simulation), [`src/genes/`](src/genes), [`src/brain.rs`](src/brain.rs), [`src/habitat.rs`](src/habitat.rs)). Up to 120 creatures, 30 ticks a second. Senses and brains are evaluated in parallel with `rayon` against a read-only copy of the world, then every change is applied in a fixed order, so a seed replays bit for bit.
- **Drawing** ([`src/web/`](src/web), [`src/shader.wgsl`](src/shader.wgsl), [`src/post.wgsl`](src/post.wgsl)). Each creature is one translucent membrane, a smooth distance field over its cells, with working organs inside. HDR bloom and AgX tone mapping finish the picture.
- **Sound** ([`web/js/score.js`](web/js/score.js), [`web/js/instruments.js`](web/js/instruments.js)). Melodies, long sections and harmony are decided in plain JavaScript with no audio dependency, so they are tested in Node. There are no recordings.
- **Page** ([`web/js/`](web/js)). Vanilla JavaScript modules, with no framework and no bundler.

![System overview](docs/diagrams/system-overview.png)

## Run it locally

You need [rustup](https://rustup.rs/) and [Node.js](https://nodejs.org/) 22 or newer.

```bash
npm run setup    # pinned Rust nightly, WebAssembly target, npm packages
npm run build    # compile to WebAssembly and put the site together in dist/
npm run dev      # http://127.0.0.1:8788
```

| Command | What it does |
|---------|--------------|
| `npm run assemble` | Rebuild `dist/` after editing only `web/` |
| `cargo test` | Rust tests, including replays compared bit for bit |
| `npm run test:web` | Node tests for the score, the notes, the camera and the build scripts |
| `npm run test:smoke` | Browser tests against a running server |
| `cargo run --release --example headless -- [ticks] [seed] [habitat]` | Run a world without a browser and print its statistics |
| `cargo bench` | Time one simulation tick |
| `npm run diagrams` | Redraw the diagrams (needs Graphviz) |

CI runs the full set of checks on every push to `main` and then deploys the site.

## Controls

The controls appear when you move the pointer or touch the screen.

| Input | Action |
|-------|--------|
| Hover · click a creature | Name it · inspect it and follow its family |
| Click water | Clear the selection, or drop food if nothing is selected |
| Double-click or Shift+click water | Add a cluster of 8 simple cells |
| Drag · scroll or pinch | Move the view · zoom |
| **Space** · **1** / **4** | Pause · normal or 4× speed |
| **G** | Leap ahead 25 generations (**Esc** stops early) |
| **E** | Fossil record and lineage history |
| **B** | Bring back 14 copies of the first ancestor |
| **A** · **F** | Automatic camera · show the whole tank |
| **N** · **R** | New random world · restart this one |
| **M** · **↑** / **↓** | Sound on or off · volume |
| **H** or **L** · **?** | Lab · list of shortcuts |

## Documentation

- [Architecture](docs/ARCHITECTURE.md): code layout, one tick, GPU buffers and passes, the audio engine, build and CI
- [Simulation mechanics](docs/SIMULATION_SYSTEM.md): genes, brains, habitats, feeding, predation, reproduction and lineages
- [Diagrams](docs/diagrams/README.md) · [Deployment](docs/DEPLOYMENT.md) · [Backlog](BACKLOG.md)
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Agent notes](AGENTS.md)

## License

[MIT](LICENSE). Evo is part of [Total Reality Engineering](https://tre.systems).
