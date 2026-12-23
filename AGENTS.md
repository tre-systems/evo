# Agent Notes

Operational guidance for Claude Code and other repo agents.

## Project

evo is a browser-based artificial-life / evolution simulation. Bilateral multi-cell organisms (default cap `120`, hard limit `1000`) develop organs from heritable body-plan genomes and act via continuous-time recurrent neural networks (`10-6-3` CTRNNs), feeding, grappling, reproducing, and diverging under natural selection. The simulation core is Rust compiled to WebAssembly, multithreaded in-browser via `rayon` + `SharedArrayBuffer`, rendered with WebGPU, and deployed as a static site to Cloudflare Pages.

Read these before substantial work:

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — how the code is organized and how a frame is produced.
- [docs/SIMULATION_SYSTEM.md](docs/SIMULATION_SYSTEM.md) — the simulation mechanics: genomes, CTRNN brains, predation, diffusing `24×24` rock-masked chemical plumes.
- [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md) — Cloudflare Pages deploy and the SharedArrayBuffer header requirement.
- [BACKLOG.md](BACKLOG.md) — ordered next work and known constraints.

## Workflow

- Work directly on `main`.
- Check `git status` before editing; preserve unrelated local changes.
- Stage explicit file paths, not `git add -A` / `git add .`.
- For user-visible code changes the standing flow is: commit, push, watch CI, then smoke-test the live site. Docs-only changes just need commit + push.

## Verification

Standard gate — mirrors CI (`.github/workflows/ci-cd.yml`) and the `.husky/pre-commit` hook exactly:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
npm run test:web
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
CARGO_UNSTABLE_BUILD_STD=std,panic_abort cargo clippy --target wasm32-unknown-unknown -- -D warnings
```

- Web build: `npm run build` (wasm-pack into `pkg/`, then the site into `dist/`; see ARCHITECTURE). After editing only `web/`, `npm run assemble` is enough.
- Local run: `npm run dev` (assembles, then serves `dist/` with Wrangler on port 8788; honors `_headers` so threads work).
- After a shader change, run `naga src/shader.wgsl` and `naga src/post.wgsl`. Rust only embeds the text, so nothing else in the gate reads it.
- Never bypass the hook with `--no-verify` unless explicitly asked.

## Architecture Rules

- Separate evolution logic from rendering and UI.
- Keep organism data compact and flat in `Vec<Organism>` (no external ECS crate).
- Use `rayon` for CPU-intensive sensory evaluation; prefer `par_iter` over manual threads.
- The per-tick pattern is build immutable `OrgSenseProxy` snapshots → run `evaluate_organism` in parallel via `par_iter()` → apply physics, feeding, predation, ecology, mitosis, debris, and rescue inflow serially. Never mutate `organisms` from inside a parallel pass.
- Keep simulation parameters adjustable and hot-swappable via `update_param` and preserve bit-exact seeded determinism.

## Code Map

- WASM entry + JS bindings: `src/lib.rs` — `WebSimulation` (`new`/`with_seed`/`with_seed_and_habitat`/`from_snapshot_json`, `export_snapshot_json`, `get_config_json`, `get_seed`, `get_habitat_mode`, `get_world_size`, `update`, `step_many`, `sync_render_buffers`, `cell_buffer_ptr`/`body_buffer_ptr`/`bond_buffer_ptr`/`rock_buffer_ptr`/`nutrient_buffer_ptr`/`effect_buffer_ptr` + `*_count`, `get_vents`, `get_night`, `audio_features` (35 floats), `get_chorus`, `sing`, `fade_voices`, `peek_at`, `get_view_focus`, `get_hotspot_focus`, `get_step`, `get_max_generation`, `get_organism_count`, `get_evolution_json`, `get_inspected_json`, `inspect_at`/`clear_inspection`/`set_highlighted_clade`/`get_highlighted_clade`/`get_selected_position`, `follow_family`/`stop_following`/`family_json`/`select_kin`/`follow_survivor`/`ancestry_json`, `watch_families`/`jump_summary_json`, `update_param`, `drop_food`, `bloom_at`, `cull`, `reintroduce_ancestors`, `trigger_shock`, `get_shock_state`) and `WebGpuRenderer` in `src/web/webgpu.rs` (`create`, `is_device_lost`, `render`, `resize`, `set_visual_params`, `set_color_mode`, `set_focus_active`, `set_habitat_mode`, `set_vents`, `set_shock_visuals`, `set_night`, `reset_trails`).
- Tick orchestrator & simulation modules: `src/simulation/{mod,organism,sense_eval,physics,contact,predation,ecology,symbiosis,courtship,reproduction,viewer,export,clades,history,deaths,rng,snapshot,tests}.rs`.
- Neural controller (`10-6-3` CTRNN): `src/brain.rs`.
- Habitat, vents, rocks, nutrients, and `24×24` rock-masked diffusing plumes: `src/habitat.rs`.
- Genomes (bilateral body plans, organ expression, mutation): `src/genes/mod.rs`.
- Config / tunable parameters & habitat presets: `src/config/mod.rs`.
- Renderer + shaders (`wasm32`-only deps): `src/web/webgpu.rs` + `src/web/postprocess.rs` (half-res bloom + AgX tone mapping), `src/shader.wgsl` + `src/post.wgsl`.
- Frontend & companion essays: `web/{index,biology,sound}.html`, `web/js/app.js` (boot, frame loop, joining the parts), `web/js/{screen,camera,worlds,threads}.js` (pure), `web/js/{pointer,keys,chrome,lab,sliders,tabs}.js` (input and controls), `web/js/{hud,snapshots,notice,wake-lock}.js`, `web/js/sentry.js` (error reports from the live site).
- Site assembly: `scripts/assemble.mjs` (files), `scripts/stamp.mjs` (versions, pure). Write imports without `?v=`; never edit `dist/`.
- Sound: `web/js/{score,form,harmony,motifs}.js` (what is played, pure), `web/js/instruments.js` (voices), `web/js/{audio,stage}.js` (scheduling, space, cues), `web/js/hall.js` (reverb, in a worker), `web/js/sound-switch.js` (on, off, volume).
- Narration: `web/js/naturalist.js` (what to say, pure), `web/js/traits.js` (whether a new organ spreads, pure), `web/js/days.js` (nights and crashes, pure), `web/js/field-notes.js` (DOM).
- Leap ahead: `web/js/jump.js` (running it and what to say, pure), `web/js/then-now.js` (DOM), `src/simulation/family_watch.rs` (whose families last).
- Followed family: `web/js/family.js` (what to say, pure), `web/js/family-notice.js` and `web/js/trace-card.js` (DOM), `web/css/family.css`, `src/simulation/kinship.rs` (selection and succession), `followed_family.rs` (membership), `pedigree.rs` (lineages back to a founder).
- Small screens: `web/js/viewport.js` (framing and resolution, pure), `web/css/phone.css` (layout).

## Tests

- Tests are co-located with the code they cover: `src/<module>/tests.rs` declared via `#[cfg(test)] mod tests;`.
- `cargo test` runs the full suite (61 active unit tests + 2 ignored soak tests, covering determinism, v2 snapshot round-trips + v1 compatibility, rock occlusion, strict mitosis & sexual crossover conservation, grappling/debris, toxin/resistance & camouflage coevolution, disease/aging/immunity, causes of death, followed families and ancestry, territorial displays, cross-species mutualism, organic transitions, and plume stability).
- `npm run test:web` runs every `scripts/test-*.mjs` Node test: the score and its long form, the naturalist, the leap ahead, followed families, framing, the camera, world links, rebuilding a lost screen, error reporting, and version stamping.
- `npm run test:smoke` runs the Playwright browser smoke test (`scripts/smoke-test.mjs`) against a running server, three checks at a time on macOS and one at a time on CI, configured with Linux SwiftShader Vulkan flags (`--use-vulkan=swiftshader`, `--use-webgpu-adapter=swiftshader`, `--enable-features=Vulkan`).

## Commits

- Keep messages short and outcome-focused; reference `file.rs:line` where it helps a reader.
- Stage explicit paths.
- On a pre-commit hook failure, fix the issue and make a NEW commit — do not blind-`--amend`; the failed commit did not happen.

## Code Style

- Files preferably under 200 lines (more is fine when most of the file is tests). Functions preferably under 20 lines.
- `rustfmt` + `clippy` clean: fix all warnings. Write idiomatic, concise Rust.
- Organize code by domain, not by technical layer. Group related components and systems together.

## Docs

- Docs describe the current state in the present tense. Keep history in git, not in docs.
- Diagrams: Graphviz `.dot` rendered to a committed PNG (`npm run diagrams`) for architecture and flow diagrams; Mermaid inline in Markdown for small ones. See [docs/diagrams/README.md](docs/diagrams/README.md).
- Add a BACKLOG item for useful intent that should not be built immediately.
