# Backlog

Forward-looking work, roughly ordered by what unblocks or de-risks the most. Present tense; this is intent, not history.

## Known constraint — nightly toolchain pin for WASM threads

The toolchain is pinned to `nightly-2026-05-01` (rustc 1.97). atomics + `-Z build-std` are nightly-only (still true in 2026 — unavoidable, not debt), so a nightly pin is required. (The dep stack — flat `Vec<Organism>` with no external ECS crate, `rand` 0.9, `wgpu` 29, `wasm-bindgen` 0.2.122, `wasm-bindgen-rayon` 1.2, `rayon` 1.8 — is current; see `Cargo.toml`.)

**WASM threads on this nightly require the full link-arg set in `.cargo/config.toml`.** lld no longer auto-exports the TLS-init symbols, and wasm-bindgen-rayon needs an imported *shared* memory. The wasm target therefore builds with `target-feature=+atomics,+bulk-memory` plus link args `--shared-memory --max-memory=1073741824 --import-memory` and explicit `--export=` of `__heap_base`, `__wasm_init_tls`, `__tls_size`, `__tls_align`, `__tls_base` — mirroring wasm-bindgen's own threading reference build. Without the `--export=__wasm_init_tls` family, `wasm-bindgen` fails with `failed to find __wasm_init_tls`; without `--import-memory`/`--shared-memory`, `initThreadPool` fails at load (`DataCloneError: #<Memory> could not be cloned`). The CI workflow's pinned nightly must stay in sync with `rust-toolchain.toml`: the workflow installs rustfmt/clippy/wasm components for its own pinned value, so a mismatch fails the build.

## P2 — GPU compute for scale (100K–1M entities)

Reaching 100K–1M is a **separate GPU-compute engine**, not an optimization of the current one: ping-pong storage buffers, a counting-sort spatial grid + prefix sum on the GPU, force/movement compute shaders, and indirect draw. CPU + rayon cannot reach that scale. This sim's per-entity logic (predation, energy transfer, births/deaths = structural mutation needing GPU compaction) makes the port heavier than a plain particle-life sim. Revisit only if the scale is genuinely wanted.

## P2 — Build robustness

- **Replace the `sed` cache-busting long term.** `scripts/build-web.sh` patches `pkg/` once before copying to `web/pkg/`, then injects a git-SHA `?v=` query into `web/index.html` and `web/js/app.js` to keep immutable assets (`/js/*`, `/pkg/*`, `/css/*` in `web/_headers`) lockstepped. Longer term, replace string-rewriting with content-hashed filenames / an import map (or `wasm-bindgen-rayon`'s `no-bundler` mode once its worker helper drops the deprecated positional `pkg.default(module, memory)` call).

## P2 — Deploy URL

The public URL is the custom domain `https://evo.tre.systems` (in the README). The underlying Cloudflare Pages project is `evo-dgc` (Cloudflare suffixed `evo` because the name was taken) and `evo-dgc.pages.dev` also serves the app. Optional cleanup: rename the Pages project to reclaim `evo.pages.dev`, or leave it — the custom domain is the canonical entry point.

## P3 — Frontend

- **Consider TypeScript + prettier** for `web/js/app.js` (bundle via a build-step migration, not standalone).

## Roadmap — simulation depth

All core simulation-depth milestones (coevolutionary toxin/resistance/camouflage, aging & strain-based disease/parasites, biparental courtship rituals & territorial displays, and cross-species mutualistic symbiosis / food webs) are now implemented in `src/simulation/ecology.rs` and `src/genes/`. Longer-horizon ideas to revisit if wanted:

- **Environmental niches & seasonal currents** — dynamic temperature/salinity bands and periodic reef storms.
- **Parental care / colonial filaments** — persistent multi-organism colonies or temporary yolk-sac provisioning.

## Definition of Done

A change is done when:

- It passes the verification gate in [AGENTS.md](AGENTS.md#verification) (the pre-commit hook enforces it).
- Docs describing affected behaviour are updated to match.
- For user-visible changes: pushed, CI green, and smoke-tested on the live site.
