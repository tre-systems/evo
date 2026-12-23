# Evo — Architecture

> Scope: crate layout, tick execution, GPU ABI, rendering passes, audio pipeline, and deployment. For biological and physical rules — body plans, CTRNN inputs, plumes, predation, energy conservation — see [SIMULATION_SYSTEM.md](SIMULATION_SYSTEM.md).

![System overview](diagrams/system-overview.png)

## Stack

| Layer | Choice | Notes |
|-------|--------|-------|
| Language | Rust (edition 2021) | Plain `Vec<Organism>` storage — no external ECS crate |
| Parallelism | `rayon` 1.8 | Parallel read-only sensory & CTRNN evaluation per tick |
| Rendering | `wgpu` 29 (`BROWSER_WEBGPU`) | 10 HDR scene pipelines, one wake pipeline → trails → 3-tier bloom → AgX Punchy |
| In-browser threads | `wasm-bindgen-rayon` 1.2 + `SharedArrayBuffer` | Two to four threads; requires COOP/COEP cross-origin isolation |
| Toolchain | `nightly-2026-05-01` | Required for `-Z build-std=std,panic_abort` atomics |
| Host | Cloudflare Pages | Static `dist/` directory, assembled from `web/` and `pkg/`, served with `_headers` |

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
│   ├── physics.rs         # Anisotropic drag, walls/rocks, nutrient intake
│   ├── contact.rs         # Touching bodies: latched jaws, cell collisions, which jaws snap, contagion
│   ├── predation.rs       # Landed bites: energy taken, venom, torn-off cells, kills
│   ├── ecology.rs         # Aging, disease/immunity, territory displays
│   ├── symbiosis.rs       # Partnerships between unrelated clades
│   ├── courtship.rs       # Two-parent young: display, pairing, dance, birth
│   ├── reproduction.rs    # Strict energy-conserving mitosis, carrion reaping, rescue inflow, user actions
│   ├── export.rs          # Zero-alloc GPU buffer writers, 35-float audio telemetry, specimen/evolution JSON
│   ├── viewer.rs          # Read-only view for hover labels, the audio chorus, body outlines, and note glow
│   ├── clades.rs          # CladeRegistry, medoid FossilRecord (cap 6), Shannon H', extinctions
│   ├── history.rs         # Evolution history from tick 0 to now, thinned as it grows
│   ├── deaths.rs          # Deaths counted by cause (narration only)
│   ├── family_watch.rs    # Births, and whose families last (narration only)
│   ├── followed_family.rs # The family the viewer follows (narration only)
│   ├── kinship.rs         # Choosing a family, succession, tracing a creature back
│   ├── pedigree.rs        # Each living lineage's line back to its founder (narration only)
│   ├── rng.rs             # SplitMix64 FastRng, mix_seed, deterministic salts
│   ├── snapshot.rs        # Versioned lossless JSON snapshot export/restore (v2 + v1 backcompat, 8 MB cap)
│   └── tests.rs           # 43 active tests + 2 #[ignore] soak tests
├── web/
│   ├── mod.rs             # wasm32-only module exports
│   ├── webgpu.rs          # WebGpuRenderer: scene pipelines, body membranes, static rock cache, growable buffers
│   └── postprocess.rs     # Rgba16Float HDR targets, ping-pong wake trails, 3-tier bloom pyramid
├── shader.wgsl            # Water, rocks, motes, nutrients, wakes, membranes, nerve cords, organs, 13 effect kinds
└── post.wgsl              # Reprojected trails, Karis bright-pass, Jimenez tent, Gaussian blur, AgX, IGN dither
web/                       # The page as written (index.html, biology.html, sound.html, css/, fonts/, js/, sw.js, _headers)
├── js/app.js              # Boot, frame loop, and what joins the parts below
├── js/screen.js           # Draws the world, and rebuilds itself after a lost graphics device (pure)
├── js/camera.js           # Where the view points, and how it moves (pure)
├── js/worlds.js           # The four habitats as they ship, and world links (pure)
├── js/threads.js          # How many threads to simulate with (pure)
├── js/pointer.js          # Drag, pinch, zoom, and what a tap means
├── js/keys.js             # Keyboard shortcuts
├── js/chrome.js           # When the controls hide, the Lab drawer, the dock
├── js/lab.js              # The Lab's sliders and buttons (sliders.js, tabs.js)
├── js/snapshots.js        # Bookmarks and snapshot files
├── js/sound-switch.js     # Sound on and off, and volume
├── js/notice.js           # The toast, and the notice when the tank cannot run
├── js/wake-lock.js        # Keeps the screen awake
├── js/sentry.js           # Error reports from the live site (settings in sentry-config.js)
├── js/hud.js              # Specimen inspector, fossil record, Muller ribbon
├── js/score.js            # What is played: cast, phrases and branches (pure)
├── js/form.js             # Long form: sections, near-silences and how long chords hold (pure)
├── js/harmony.js          # Harmonic fields, keys and tempo of each habitat (pure)
├── js/motifs.js           # Lineage tunes and their inheritance (pure)
├── js/instruments.js      # How it sounds: synthesized voices
├── js/audio.js            # Scheduling, space, loudness, event cues
├── js/hall.js             # The hall's ring, worked out in hall-worker.js
├── js/stage.js            # The band's shared fade and the pad's dip under a lead
├── js/naturalist.js       # What is worth saying about the population (pure)
├── js/traits.js           # Whether each new organ spreads or stays rare (pure)
├── js/days.js             # What a night costs, and today against yesterday (pure)
├── js/field-notes.js      # Opening line, notes, band chips, hover label
├── js/jump.js             # The leap ahead: pacing, limits and wording (pure)
├── js/then-now.js         # Generation count and the Then / Now card
├── js/family.js          # What became of a family, and the steps of a line (pure)
├── js/family-notice.js   # The followed family's standing line and its ending
├── js/trace-card.js      # A creature's line laid out, step by step
├── js/viewport.js         # Small-screen framing and drawing resolution (pure)
├── css/family.css        # Family notice and trace card
└── css/phone.css          # Phone layouts, upright and on their side
scripts/                   # build-web.sh, wasm-pack.mjs, assemble.mjs, stamp.mjs, sentry-config.mjs, check-routing.mjs, smoke-test.mjs, test-*.mjs, render/check-diagrams.mjs
examples/headless.rs       # Native fixed-seed profiling/telemetry CLI
benches/simulation.rs      # Criterion benchmark (`evo_devo_tick`)
```

## Core Patterns

- **Flat domain storage (no `hecs` / no spatial grid).** Live organisms sit in `Simulation::organisms: Vec<Organism>` with default population cap `120` (`MAX_POPULATION_LIMIT = 1000`). Broadphase checks test bounding radii directly against a contiguous read-only `Vec<OrgSenseProxy>` snapshot — fast, simple, cache-friendly, and free of grid rebuild overhead or hash-map ordering nondeterminism.
- **Read–Evaluate–Commit tick.** Sensory evaluation, eye ray-occlusion against basalt rocks, plume sampling, CTRNN stepping, flagellar force/torque math, and photosynthesis run in parallel via `self.organisms.par_iter().map(evaluate_organism).collect_into_vec(&mut self.evals_buf)`. Integration, nutrient intake, collisions/predation, ecology, deterministically shuffled mitosis, carrion reaping, and rescue inflow commit serially in canonical order.
- **Zero steady-state scratch allocations.** `Simulation` owns reusable buffers (`proxies_buf`, `evals_buf`, `consumed_buf`, `bite_events_buf`, `repro_order_buf`, `newborns_buf`, `new_effects_buf`). `WebSimulation` owns reusable GPU export vectors (`cell_buffer`, `body_buffer`, `bond_buffer`, `rock_buffer`, `nutrient_buffer`, `effect_buffer`) filled in place by `sync_render_buffers()`.
- **Deterministic counter-based RNG.** All randomness comes from a single `u64` seed mixed through SplitMix64 (`mix_seed(seed, salt_or_id, step)`). Interactive user actions increment `action_nonce` so two identical same-tick drops produce distinct coordinates while still replaying identically. A seed replays exactly within one build, but native and WebAssembly builds round some math functions differently and drift apart, so habitat showcase seeds are chosen by running the WebAssembly build.
- **Exact linear-light color pipeline.** `Genome::lineage_linear_rgb()` applies the IEC 61966-2-1 sRGB→linear EOTF before writing GPU buffers; UI JSON (`lineage_srgb()`, hue values) stays in sRGB/HSL.
- **Read model for the viewer.** `src/simulation/viewer.rs` derives what the page shows and plays (`peek_at`, `get_chorus`, body outlines) from committed state. The only state it writes is `voice_glow`, a display value that no simulation rule reads, so looking and listening never change a run.
- **Functional core, imperative shell (frontend).** `camera.js`, `worlds.js`, `threads.js`, `screen.js`, `score.js`, `form.js`, `harmony.js`, `motifs.js`, `naturalist.js`, `traits.js`, `days.js`, `jump.js`, `family.js` and `viewport.js` hold decisions with no DOM or Web Audio dependency and are tested in Node. `audio.js`, `stage.js`, `field-notes.js`, `then-now.js`, `family-notice.js` and `trace-card.js` perform the effects.
- **FFI facade boundary.** Only `WebSimulation` and `WebGpuRenderer` carry `#[wasm_bindgen]`. The core `Simulation` has zero WebAssembly or JS dependencies and compiles cleanly on native targets for tests, `examples/headless.rs`, and `benches/simulation.rs`.

## Simulation Tick

![Simulation tick pipeline](diagrams/simulation-tick.png)

`Simulation::update()` (`src/simulation/mod.rs`) advances one deterministic tick:

1. Increment `step`, compute `flow_phase`, sinusoidal `diurnal_factor` (`1800`-tick period, `[0.20, 1.0]`), `solar_scale`, inverse `upwelling_mul` (`1.0..1.75×` driven by live `solar_scale / base_sun`), and decrement active shock timers (`solar_dim_ticks`, `mutagen_ticks`).
2. `habitat.update(...)` — advect drifting nutrients along curl currents (and glide absorbed droplets toward `absorb_x`/`absorb_y`), emit scents into `24×24` rock-masked `food_plume` and wound/lysis-only `alarm_plume` grids, run 4-neighbor Neumann diffusion + decay, and replenish plankton/mineral droplets.
3. Build read-only `proxies_buf` (`OrgSenseProxy`) and run `evaluate_organism` in parallel via `rayon` into `evals_buf`.
4. `integrate_physics(...)` — snapshot `prev_world_cells`, step brain/timers/flashes, heal `cell_hp` & bud `cell_bud` regrowth, apply thrust/torque and anisotropic drag, advect by ocean currents, clamp to rocks and walls, apply senescence & energy delta.
5. `consume_nutrients()` — ingest plankton, mineral, and carrion droplets weighted by `(NutrientKind, CellType)`, initiating `ABSORB_TICKS = 12` phagocytic pull while awarding energy immediately.
6. `resolve_collisions_and_predation(...)` (`contact.rs`, then `predation.rs` for the bites that landed) — pairwise cell-cell separation, post-separation rock/wall clamping (preserving `prev_world_cells`), genetic-distance-gated jaw attacks (`9`-tick cooldown, `GRAPPLE_HOLD_TICKS = 22` mandible lock & thrashing, `cell_hp` subtree dismemberment into `DebrisCell`s), chitin deflection, `0.68` trophic transfer, `32%` carrion spill, and tracked siphon/lysis/spray effects.
7. Ecology: `update_disease_and_aging` (infection, immunity, senescence, outbreaks) and `update_territory_and_home` in `ecology.rs`, `update_symbiosis` (energy sharing between unrelated clades) in `symbiosis.rs`, and `update_courtship_and_mating` (two-parent young) in `courtship.rs`.
8. `run_reproduction(...)` — deterministic Fisher-Yates shuffle (`repro_order_buf`), `PendingChild` gestation deferral (`MAX_GESTATION_TICKS = 140`) with upkeep-scaled reserves (`55×`/`45× base_upkeep`), strict energy-conserving mitosis (`parent_after + child_energy + build_cost == parent_before`), clade branching.
9. `reap_dead(...)` & `maybe_rescue_inflow(...)` — dissolve dead organisms (and `cull()` victims) into tumbling `DebrisCell`s (`DEBRIS_CAP = 260`), lysis bursts (`kind = 7.0`), and 52% carrion recycle; emit emergence ripples for mode-respecting rescue spores below `rescue_floor`.
10. Age debris, transient effects, and nutrient absorption targets (`org_index_buf`), refresh tracked endpoints (`src_org_id`/`dst_org_id`), and record `EvolutionSnapshot` + distinct-organ medoid fossils every `HISTORY_STRIDE = 24` ticks.

## GPU ABI & Rendering Pipeline

`WebSimulation::sync_render_buffers()` packs flat `f32` arrays in WASM linear memory, reinterpreted via `bytemuck::cast_slice` in `src/web/webgpu.rs` with compile-time layout assertions:

| Buffer | Stride | Layout |
|--------|--------|--------|
| `SimulationUniforms` | `144` B (`9 × vec4`) | World/camera/time/habitat/shock params (`0..48`), `vents[4]` (`48..112`), `prev_color_mode`, `color_blend`, `focus_fade`, `px_world` (world units per pixel) (`112..128`), `night` (`128..132`) |
| `CellInstance` | `28` floats (`112 B`) | `prev_pos(2)`, `curr_pos(2)`, `radius(1)`, linear `rgb(3)`, `cell_type(1)`, `world_angle(1)`, `health(1)`, `neural_activity(1)`, `phase_drive(1)`, `birth_progress(1)` (min with `cell_bud`), `highlight(1)`, `ancestor_flag(1)`, `extra(4)` (`age_frac, org_seed, squash, damage/debris`), `traits(4)` (`toxin, camouflage, toxin_resist, voice_glow`), `ecology(4)` (`infection, mating_display, territory, symbiosis`) |
| `BodyInstance` | `4` floats (`16 B`) | One per organism, from `write_bodies_into`; locates its run of cells so the membrane shader can read them from the cell buffer as storage |
| `BondInstance` | `12` floats (`48 B`) | `prev_endpoints(4)`, `curr_endpoints(4)`, linear `rgb(3)`, `width_highlight(1)` (`±100` highlight tag; width scaled by birth/bud growth) |
| `RockInstance` | `4` floats (`16 B`) | `x, y, radius, seed` (cached in `rock_cache`, cleared on habitat change) |
| `NutrientInstance` | `4` floats (`16 B`) | `x, y, r_vis, kind + intensity` (`0`=plankton, `1`=mineral, `2`=carrion; scaled by `visual_envelope()`) |
| `EffectInstance` | `8` floats (`32 B`) | `x, y, aux_x, aux_y, life, life_step, kind, hue` (`kind 0..12`) |

Every frame executes four GPU command passes (`Rgba16Float` HDR):

1. **Wake Trail Pass (half-res ping-pong):** `fade_trails` reprojects the previous wake buffer by camera delta with analytic divergence-free curl advection, 5-tap water diffusion, and decay; `wake_pipeline` draws additive flagellar wake ribbons.
2. **Backdrop Pass (half-res):** `backdrop_pipeline` — habitat water palettes, light shafts, caustics, parallax ridges and kelp, live `uniforms.vents[0..4]` plumes, night tint, smoothed shock tints. Everything in it is soft, so half the resolution looks the same and nearly halves the cost of a frame
3. **Scene Pass (in draw order):**
   1. `enlarge_backdrop_pipeline` — the backdrop, enlarged with linear filtering
   2. `mote_pipeline` — `240` parallax marine-snow motes, with soft out-of-focus discs
   3. `rock_pipeline` — faceted boulders lit by the habitat's light direction, with algae on lit faces and bioluminescent polyps (premultiplied alpha)
   4. `nutrient_pipeline` — additive plankton, mineral, and carrion droplets with spawn/expiry/absorption envelopes
   5. `composite_trails_pipeline` — hue-preserving shoulder-compressed fluid wakes (additive)
   6. `membrane_pipeline` — one translucent body per organism: a smooth-minimum distance field over its cells, with body-level state (toxin, infection, courtship, territory, symbiosis, birth, selection, ancestor outline, and a glow while the creature sings)
   7. `bond_pipeline` — nerve cords between cells, inside the membrane (premultiplied alpha)
   8. `cell_pipeline` — organs: nucleus, chloroplast clusters, beating tails, blinking eyes, mandibles, and armor scales, plus loose cells, torn from the killed or sinking whole from the rest (premultiplied alpha)
   9. `gloss_pipeline` — wet highlights over the organs
   10. `effect_pipeline` — `13` transient effect kinds (`0..12`) with fade-in envelopes, including bites, births, speciation ripples, feeding siphons, lysis, venom mist, spores, and courtship and symbiosis strands
4. **Post-Process Pass:** 5-tap Karis soft-knee bright-pass (`threshold = 0.60`, `knee = 0.42`, full→1/2), 5-tap separable Gaussian H/V blur on `1/2` (`bloom_half_b_view`), 9-tap Jimenez radial tent downsamples (1/2→1/4, 1/4→1/8) with 5-tap Gaussian H/V blur at 1/4, 3-tier bloom combine (`0.34 / 0.42 / 0.24 × 0.92`), vignette, adaptive exposure, shadow-preserving AgX Punchy filmic tonemap (`2.2` decode, toe-safe `1.16` punch, linear saturation `1.26`), monochrome optical micro-grain (`~0.35%`), and triangular IGN dither (`0.75 / 255` in sRGB).

### A lost graphics device

A driver reset, sleep or GPU crash takes the device away, but the world is in WASM memory and is not touched. `Screen` remembers the habitat, vents, lens, focus and optics it was given, so it can free the old renderer and build a new one that shows the same thing. It tries at once, then after `0.4`, `1.2` and `3 s`. After a fourth loss within a minute, or when no attempt works, the page shows its notice instead. A timer looks for the loss every `250 ms`, because Firefox can stop giving out animation frames once the device behind the canvas is gone.

## Audio Engine

The engine starts muted, and `AudioEngine` is created on the first unmute. The app owns the `Score` from the start and calls `learn(chorus)` four times a second, and every frame during `+25 Gen`, so inheritance is complete whenever sound begins. While sound is on, `app.js` polls `get_chorus()` (`9` floats per living organism: `id, clade_id, parent_clade, x, y, hue, voice_role, cell_count, neural_activity`) and `audio_features()` (`35` floats) every `160 ms`.

- **Tunes (`motifs.js`):** Each clade owns a looping motif of ladder steps over the current harmonic field. A founder (parent `0`) gets a motif seeded by its clade id, and a daughter clade mutates one or two steps of its parent's.
- **Long form (`form.js`):** `Form` moves through four sections (`current`, `open`, `deep`, `alone`), each with its own instruments, number of parts, pad level and use of the bass. A section lasts until the clade leading it at `3 min` dies out, or `5.5 min`, then thins for one phrase; the opening lasts at most `3.75 min`. The next section is the one whose `suits` score fits the leading clade's share and the tension best, plus `0.3` for each section played since it was last heard. A `45 s` near-silence follows any section that ends `8 min` or more after the last one, so none is ever more than `15 min` away.
- **Harmony (`harmony.js`):** Habitats set tempo (`54–72` bpm), `bright`/`tense` fields of `[bass, pad voices, lineage notes]`, and a key for each section, applied by `transpose`. A field is held for `2–6` four-bar phrases. Tension is averaged over about `45 s` and switches sets at phrase boundaries (`> 0.42` tense, `< 0.30` bright). Each set keeps its place, so returning to one carries on.
- **Score (`score.js`):** The largest clades play, up to four. The cast is chosen every two phrases, or at the next phrase if a seat is empty, with a `0.12` share bonus for clades already playing; a clade keeps its seat, instrument and register for as long as it plays, until the section changes. Instruments go first to clades whose dominant body type owns one, then to understudies, then to anyone; only `current` has the sequencer. `MANNERS` stretches the motif per instrument, from one to six eighth notes per step, and sets how often a part rests. When a clade joins whose parent has played, the phrase becomes a branch: the parent's motif, then the daughter's, on the flute, at most every `2 min`. Past `0.6` night only the two leading seats play, over a pad at `0.7` level; the hour never changes the harmony. The harmony, pacing, and tone follow Multivibrator's ambient pieces.
- **Instruments (`instruments.js`):** Tape flute, tape choir, sequencer, vibraphone, tape cello, and resonator for the clades; pad and bass for harmony; bubble, collapse, clack, and sting for events. Voices are built from oscillators and noise when a note starts.
- **Performance (`audio.js`):** A `0.4 s` look-ahead scheduler on an eighth-note grid. Notes are panned by the singer's position on screen and reported through `takeSung()`, and the app calls `sing(id, strength)` to light that creature's body. Up to `26` voices, `6` of them reserved for cues. Event cues keep quiet during a branch or a near-silence. `takeBranch()` tells the app when a branch begins to sound, and `FieldNotes.tellBranch` says so on screen.
- **Stage (`stage.js`):** The band, pad and cues all pass through a `Stage`. A habitat or world change calls `bow()`, which fades the old stage over `2 s`; a new one starts a bar after the change. `lean()` dips the pad `3 dB` under each leading note.
- **Space and loudness:** `7.5 s` dark synthesized hall (`hall.js`, worked out in a worker so the picture does not wait), dotted-eighth ping-pong echo, looping brown-noise water bed, tape saturation, a slowly breathing `2.6 kHz` lowpass, glue compressor (`1.8:1`), limiter, `0.95` ceiling, then volume.

## Following a Family

`kinship.rs` holds everything about descent, and no simulation rule reads any of it, so following a family never changes a run (`test_following_a_family_never_changes_the_world`).

- **Membership:** A followed family is the chosen creature and its descendants through either parent, including young it already had. `Births` keeps the parents of everyone born since the oldest living creature, which is as far back as the living can reach.
- **Succession:** When the selected creature dies, `bury` selects its youngest living descendant, or else the family's youngest member. The youngest has the longest ahead of it, so the view moves seldom.
- **The ending:** `family_json()` counts how many creatures alive at the choice are still alive or have living descendants. With the live settings, half of families end within `13–23 s` and about a third of creatures leave no young, while more than half of the others typically still have a line at that point. The notice therefore states the count and draws no conclusion. `follow_survivor` then follows the whole of the largest family that outlived it, from its youngest member.
- **Tracing back:** `Pedigree` keeps the first member of every lineage that is alive or led to one that is, so a line passes through extinct lineages. A mating follows the parent whose lineage the young joins, so each lineage has one line. Snapshots store it; an older snapshot is rebuilt from the lineages it holds. `Score.tunesAlong` gives each step its parent's tune with the changes that lineage made.

## Small Screens

`viewport.js` holds two decisions. `viewCentre` says where the middle of the view belongs: an upright phone shows the tank at the top with the notes in the empty water below, and an open inspector moves the centre into the space it leaves. The app adds that offset to the camera it hands the renderer and removes it when it turns a touch into a world position. `Sharpness` averages `90` frames at a time and lowers the canvas scale (`1`, `0.8`, `0.65`) while frames take longer than `1/38 s`. If a step makes frames less than `8%` faster, drawing was not the bottleneck, so it goes back a step and stops.

`css/phone.css` applies below `680px` wide or `480px` high: text is at least `12px`, controls are at least `40px`, and panels are sheets from the bottom edge, or stand at the right edge when the phone is on its side. Opening the inspector on a phone follows the creature, and closing it returns to the earlier view.

## Field Notes

`naturalist.js` compares each `get_evolution_json` payload and chorus with what it last saw and returns at most one plain-language note every `7 s`: new organs and what became of them, first partnerships and courtships, spore rescues, new, returning and extinct lineages, dominance, outbreaks, crashes, nights, and generation milestones. One-off events queue so that none is lost. `traits.js` announces a new organ as a mutation, then says that it spread (`25%` of creatures for `30 s`), stayed rare (under `5%` after `90 s`), or became rare again (under `10%`), using `eyed_share`, `predator_share` and `armored_share` from the payload. Whatever a world contains when first observed counts as its starting state. `days.js` works in simulation ticks. It explains the night once, when at least `6` sunlight feeders have starved since dusk at `1.5` times the daytime rate, using the `deaths` tally in the payload. Later it recalls a night that cost `30%` of the population, at most every six days. A crash is a population under `60%` of what it was at the same hour yesterday. `field-notes.js` shows the note, the opening line, one chip per lineage now playing, and the hover label from `peek_at`.

### Leap ahead

`+25 Gen` creates a `Jump`, which runs ticks in `12 ms` slices each frame until the longest family line has gained `25` generations, or `9000` ticks or `20 s` have passed, or the viewer stops it. The tank is not redrawn meanwhile, so nothing strobes and the whole frame goes to evolving. `watch_families()` marks everyone alive at the start; `FamilyWatch` then passes each creature's marks to its young, through both parents. `jump_summary_json()` returns how many of those creatures are alive or have living descendants, the largest lineage's most typical member, and the founder it descends from. The simulation never reads the marks, so a leap gives exactly the world that waiting would.

## Threading, Build & CI Gates

In-browser multithreading uses `SharedArrayBuffer`, enabled by COOP/COEP headers in `web/_headers`:

```text
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

- `simulationThreads` in `threads.js` takes half the cores, from two to four. On a ten-core machine three or four threads step the tank fastest, and one per core is nearly three times slower. The number never changes a run.
- `npm run build` (`scripts/build-web.sh`) compiles WASM to `pkg/` via `scripts/wasm-pack.mjs` (`CARGO_UNSTABLE_BUILD_STD=std,panic_abort`), then runs `scripts/assemble.mjs`.
- `scripts/assemble.mjs` (`npm run assemble`, well under a second) copies `web/` and `pkg/` into `dist/`, and `scripts/stamp.mjs` adds `?v=<version>` to every import, worker, WASM and page reference between them. It follows the imports from `js/app.js` and announces every module in the page's head, so they load together. The version is the commit, plus the time when the tree has changes. Nothing under `web/` is rewritten.
- A script in `index.html` covers the moment after a deploy when a page can arrive before its files: if any stamped file is missing it asks again until it is there, then starts the page over.
- CI (`.github/workflows/ci-cd.yml`) enforces `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run test:web`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`, and `CARGO_UNSTABLE_BUILD_STD=std,panic_abort cargo clippy --target wasm32-unknown-unknown -- -D warnings`. On pushes to `main`, it runs `npm run build`, boots local Wrangler (`127.0.0.1:8788`), runs `node scripts/check-routing.mjs` and `node scripts/smoke-test.mjs` (launching Linux headless Chromium with `--use-vulkan=swiftshader`, `--use-webgpu-adapter=swiftshader`, `--enable-features=Vulkan`, and `--enable-unsafe-swiftshader` for stable software canvas presentation), and deploys `dist/` to Cloudflare Pages.

## Deliberate Scope Limits

- **Client-side only:** No backend, database, or server persistence; universes share via `?habitat=...&seed=...`.
- **CPU + rayon simulation:** Physics and neural stepping run on CPU Web Workers, while WebGPU handles rendering only. The default cap is `120` multi-cell organisms (hard limit `1000`).
- **WebGPU only (no WebGL fallback):** Requests `downlevel_defaults()` with fallback to `downlevel_webgl2_defaults()`. Adapters without storage buffers skip the body membranes and still draw organs. Unsupported or unisolated browsers display a persistent `#status-notice` card.
