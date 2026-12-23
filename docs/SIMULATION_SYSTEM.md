# Simulation Mechanics

How organisms develop, sense, swim, feed, fight, reproduce, and speciate. For crate layout, tick execution order, GPU ABI, and audio internals, see [ARCHITECTURE.md](ARCHITECTURE.md).

## Organism Lifecycle

```mermaid
stateDiagram-v2
    [*] --> Alive: founder spawn or mitosis
    Alive --> Alive: sense (10ch) -> CTRNN -> drag/currents -> feed/bite
    Alive --> Alive: mitosis (gestation + upkeep-scaled reserves & >= 56% cap)
    Alive --> Dead: energy <= 0 (starvation, senescence, or fatal bite)
    Dead --> [*]: dissolve (killed bodies burst, others sink; 52% carrion recycled)
```

For the parallel/serial tick breakdown, see [simulation-tick.png](diagrams/simulation-tick.png).

## Bilateral Evo-Devo Body Plans (`src/genes/mod.rs`)

Each `Genome` pairs a developmental `BodyPlan` tree with a `BrainGenome`, lineage `hue` in `[0, 1)`, `neural_mutation_rate`, `offspring_share` (`[0.32, 0.64]`), three continuous coevolutionary defense traits (`toxin`, `toxin_resist`, `camouflage`), and six ecological/life-history traits (`immunity`, `lifespan_gene` in `[0.75, 1.45]`, `sexual_affinity`, `display_trait`, `aggression`, `symbiosis`).

- `BodyPlan::modules` holds up to `MAX_MODULES = 10` child `CellModule` nodes rooted at `Core` (`0`).
- When `mirror = true` and `MIRROR_DEADZONE < angle < π - MIRROR_DEADZONE` (`MIRROR_DEADZONE = 0.22` rad), embryogenesis expresses both `+angle` (right) and `-angle` (left) cells, up to `MAX_EXPRESSED_CELLS = 16`.
- `BodyPlan::express()` shifts coordinates to the physical center of mass (CG), computes `total_mass`, rotational `inertia`, `bounding_radius`, `elongation` (`[0.7, 2.6]`), `sense_range` (`48` u blind, up to `235` u with `Eye` organs), and sibling occlusion `exposure`.

| CellType | Density | Upkeep / tick | Energy cap | Build cost | Function |
|----------|---------|---------------|------------|------------|----------|
| `Core` | `1.00` | `0.068` | `62.0` | `24.0` | Soma, mitosis, `0.58×` plankton / `1.0×` mineral / `0.28×` carrion |
| `Photo` | `0.95` | `0.044` | `24.0` | `9.5` | Photosynthesis (upkeep exponent `1.14`, self-shading `1 / (1 + 0.04*(k-1))`) |
| `Flagellum` | `0.72` | `0.036` | `18.0` | `8.5` | Directional thrust & lever-arm torque (`0.56 * (r × F)`) |
| `Eye` | `0.85` | `0.030` | `16.0` | `9.0` | `~104°` cone vision (`EYE_CONE_COS = 0.62`), rock-occluded |
| `Jaw` | `1.15` | `0.064` | `20.0` | `10.5` | Sustained grapple predation on non-kin contact, `1.0×` carrion uptake |
| `Armor` | `1.95` | `0.046` | `24.0` | `11.0` | Cuts incoming jaw bite damage by `80%`, `0.85×` mineral uptake |

Resting upkeep scales by a Kleiber-like factor `(n / 3)^-0.18` (plus `0.025 * (n - 11)` above 11 cells). Structural `repro_cost` (`build_cost`) is never discounted.

**Mutation rates:** At `mutation_scale = 1`, each module changes radius (`0.24`), angle (`0.24`) and phase (`0.16`) independently. Per birth, one module becomes another organ (`0.11`), one toggles `mirror` (`0.10`), a module buds (`0.10`), or one is lost with everything attached to it (`0.10`).

**Mutation priors:** On budding, new organs sample soft initial attachment-angle windows (`Eye` `0.12..1.30`, `Jaw` `0.0..1.05`, `Flagellum` `1.65..π`, others `0..π`) and default to `mirror = true` with probability `0.72` outside the deadzone. Subsequent angle mutations roam freely across `[0, π]`.

## Neural Controller: 10-6-3 CTRNN (`src/brain.rs`)

No steering, chasing, or evasion heuristics exist in `src/`. Every organism maps 10 sensory inputs through 6 leaky recurrent interneurons (`leak ∈ [0.15, 0.94]`) and direct Braitenberg skip links (`w_io`) into 3 motor outputs (`144` weights: `60` in `w_ih`, `36` in `w_hh`, `18` in `w_ho`, `30` in `w_io`):

| Channel | Range | Description |
|---------|-------|-------------|
| `S0` | `[-1, 1]` | Visual nutrient L–R contrast blended with Eulerian food plume gradient |
| `S1` | `[0, 1]` | Forward nutrient proximity + local food plume density |
| `S2` | `[-1, 1]` | Non-kin prey L–R contrast |
| `S3` | `[-1, 1]` | Predator threat L–R contrast (**visual `Eye` sightings only**: `has_jaw && mass >= 0.85 * self.mass`) |
| `S4` | `[0, 1]` | Density of nearby members of the same clade |
| `S5` | `[-1, 1]` | Smooth obstacle / wall clearance (`ly / (\|ly\| + 0.22)`) |
| `S6` | `[0, 1]` | Local sunlight irradiance |
| `S7` | `[-1, 1]` | Internal energy ratio (`-1` starving, `+1` full) |
| `S8` | `[-1, 1]` | Wounded-prey / lysis alarm chemical plume L–R gradient |
| `S9` | `[-1, 1]` | Internal CPG oscillator `sin(cpg_phase)` (`cpg_freq ∈ [0.06, 0.36]` rad/tick) |

Outputs: `M0` forward drive (`sigmoid [0, 1]`), `M1` steering torque (`tanh [-1, 1]`), `M2` sprint burst (`sigmoid [0, 1]`, centered at `0.6`, up to `1.8×` drive multiplier with quadratic swim burn). Recurrent `w_hh` weights mutate at `0.65×` rate and `0.85×` sigma so temporal motifs persist. `BrainState::snapshot()` exports all weights with `|w| > 0.22` — including `w_hh` — to the live specimen inspector.

## Habitats, Plumes & Diurnal Cycle (`src/habitat.rs`)

| Habitat | Mode ID | Rocks | Vents | Starter lineages | Light profile |
|---------|---------|-------|-------|------------------|---------------|
| `TidalPool` | `0` | `7` | `3` | `3` (3-cell) | Euphotic upper water fading toward benthic reef floor |
| `AbyssalGradient` | `1` | `5` (ridge) | `3` (right) | `1` (3-cell) | Sunlit left shallows separated from dark mineral abyss |
| `OpenPelagic` | `2` | `0` | `2` | `3` (3-cell) | Drifting sunlit patches across open currents |
| `PrimordialSoup` | `3` | `3` | `2` | `1` (2-cell) | Gentle sunlit upper basin, rescue floor capped to `6` |

- **24×24 rock-masked Eulerian chemical plumes:** Two square bilinear scalar fields (`food_plume` keep `0.985`, wound/lysis-only `alarm_plume` keep `0.955`) diffuse to unmasked 4-neighbors (`diff = 0.32`, Neumann boundary) each tick so organisms chemotax around rock outcrops without bleeding scent through basalt. Carrion deposits into `food_plume` only.
- **Diurnal & upwelling cycle:** Sunlight multiplies by `0.60 + 0.40 * cos(2π * step / 1800)` (`[0.20, 1.0]`). When live `solar_scale / base_sun` dips (night or Solar Dim), hydrothermal vent upwelling rises inversely (`1.0..1.75×`). The renderer draws a gentler night than the one creatures feel: the picture keeps more than half its noon brightness.
- **Nutrient lifecycle envelopes:** Ambient droplets fade/swell in over `SPAWN_FADE_TICKS = 28`, dissolve out over the final `EXPIRE_FADE_TICKS = 44`, and when eaten curve smoothly into the absorbing cell membrane over `ABSORB_TICKS = 12` (energy granted immediately for exact determinism).
- **What each organ absorbs**, as a share of a droplet's energy (`nutrient_efficiency` in `physics.rs`):

  | Food | `Core` | `Photo` | `Flagellum` | `Eye` | `Jaw` | `Armor` |
  |------|--------|---------|-------------|-------|-------|---------|
  | Plankton (`24` energy, scaled by light) | `0.58` | `1.0` | `0.45` | `0` | `0.25` | `0` |
  | Mineral (`28` energy, scaled by vent strength and upwelling) | `1.0` | `0.35` | `0.55` | `0` | `0.40` | `0.85` |
  | Carrion | `0.28` | `0.20` | `0.30` | `0` | `1.0` | `0` |
- **Canopy shade:** Photosynthesizers overhead dim the light reaching the creatures below them, to no less than `0.45×`.
- **Rock ray-occlusion:** `line_occluded_by_rock` blocks `Eye` line of sight for both nutrients and other organisms.

## Physics, Predation & Energy Budget

- **Anisotropic hydrodynamic drag (`physics.rs`):** Forward velocity keeps `[0.86, 0.945]` (scaled by `elongation`), lateral slip keeps `0.68`, angular velocity damps by `0.78` clamped `[-0.26, 0.26]`, speed caps at `5.4`. Midline-only flagella (`side == 0`) receive a turning-assist torque proportional to the turn output so single-tail founders can steer before evolving paired fins.
- **Osmosis & waste losses:** Every organism gains baseline dissolved osmosis (`0.015 * crowding * nutrients` per tick, where `crowding` falls from `1` to `0.56` as the tank fills). Resting upkeep, physiological trait upkeep (`toxin`, `toxin_resist`, `camouflage`, plus an aposematism-vs-crypsis cross-term `0.030 * toxin * camouflage`), swim burn, bite costs (`0.9`), senescence drain, and bite spills below `3.2` energy leave as waste heat. Severing a cell pays the attacker a fixed `3.8` energy per cell (at most `12`) and drops a `5.5`-energy carrion droplet for each, which is not drawn from the prey.
- **Coevolutionary defense traits:** High-`toxin` prey inflict poison recoil damage (`venom * (8.5 + 5.0 * venom)` where `venom = max(0, prey.toxin - attacker.toxin_resist * 0.88)`, ignored at `0.14` or less), reduce trophic transfer down to `20%`, emit acid-violet venom bursts (`kind = 8.0`), and break grapples above `0.28`. Predators counter-adapt with `toxin_resist`. High-`camouflage` organisms shrink visual `Eye` detection range by up to about half (effective camouflage caps at `0.82`, times `0.62`; stronger in dim water/shadows, broken by fast swimming) at the cost of upkeep and up to `28%` reduced `Photo` light harvesting.
- **Predation rules:** A bite does `(5.4 + 0.90 * jaw_radius + 1.3 * closing_speed) * predation` damage. `Jaw` contact fires when off its `9`-tick per-cell cooldown and `evolutionary_distance > 0.05` (`BITE_MIN_GENETIC_DIST`), relaxing to `0.02` when attacker energy is `< 25%` (`STARVATION_BITE_DIST`). Successful hits latch a sustained mandible grapple (`GRAPPLE_HOLD_TICKS = 22`) that pulls prey tight and thrashes both bodies while cracking `cell_hp`; severing a non-Core cell dismembers its downstream branch into tumbling ruptured `DebrisCell` fragments (`DEBRIS_CAP = 260`, accelerated fade-out rather than popping on eviction). Survivors heal cracked cells and smoothly bud severed organs back via `cell_bud` (`0 → 1`). Damage transfers `68%` (`TROPHIC_TRANSFER`), spills the other `32%` as carrion when that is at least `3.2` energy (`CARRION_SPILL_FRAC`), and emits live-tracked feeding siphons, puncture sprays, deflection crescents, venom recoil discharges, or fatal cellular lysis bursts.
- **Staggered founders and parentage:** Each founder's first `repro_cooldown` is `36` ticks plus a seeded random `0..180`, so founders divide at different moments. Every organism stores its `parents` IDs (one after mitosis, two after mating, none for founders and rescue spores), and saved worlds keep them.
- **Strict mitosis conservation (`reproduction.rs`):** Eligible parents (`repro_cooldown == 0`, `energy >= repro_cost` plus a reserve for parent and daughter, `energy >= 0.56 * max_energy`, with those reserves `55×`/`45× base_upkeep`, floors `14.0`/`10.0`) are shuffled deterministically. Oversized upward growth mutations defer as a `PendingChild` (`MAX_GESTATION_TICKS = 140`) while the parent builds reserves rather than silently shrinking, reverting only if near `max_energy` (`>= 90%`) or timed out. Strict conservation holds: `parent_after + child_energy + build_cost == parent_before`. Daughters emerge tucked close behind the parent (`1.05×` radius + 32-tick mitotic tether), swelling smoothly from `0.18× → 1.0×`.
- **Dissolution, carrion & rescue:** Dead organisms (and `cull()` bottleneck victims) dissolve into tumbling `DebrisCell` fragments + curling lysis wisps (`kind = 7.0`) and recycle `clamp(repro_cost * 0.52 + energy * 0.52, 12, 120)` energy into carrion droplets. `maybe_rescue_inflow` preserves single-ancestor descent in `AbyssalGradient` (sunlit left only) and `PrimordialSoup` (capped at `6`) with subtle spore emergence ripples.

## Speciation, Fossils & Telemetry (`src/simulation/clades.rs`)

- **Evolutionary distance:** `0.50 * morphological_distance + 0.22 * brain_distance + 0.16 * defense_trait_distance + 0.12 * ecology_trait_distance`.
- **Ecological systems (`ecology.rs`, `courtship.rs` and `symbiosis.rs` in `src/simulation/`):**
  - **Aging & Red Queen disease:** Three distinct pathogen strains (`1..=3`) spread via cell contact (`1.35×` between genetically similar kin, `0.85×` between others) and predation bites. Senescence (`age > 0.62 * max_age`) reduces immune clearance while `immunity` clears load faster at quadratic upkeep cost. Opportunistic outbreaks seed low-immunity or aged hosts in populations `>= 32` every `110` ticks.
  - **Courtship rituals & sexual crossover:** Fertile assortative conspecifics (`evo_dist <= 0.28`, `sexual_affinity >= 0.25`) display bioluminescent pearl-rose glows (`mating_display`, trading off against camouflage via the handicap principle), spiral along tracked courtship strands (`kind = 10.0`) for `16` ticks, and produce energy-conserving biparental offspring (`Genome::crossover` + heterosis immunity bonus).
  - **Territoriality:** Well-fed aggressive organisms anchor drifting `(home_x, home_y)` zones, show a quiet warm amber membrane edge tint, and apply ritualized non-lethal display pushes to intruders.
  - **Cross-species symbiosis & food webs:** Complementary unrelated clades (`dist > 0.10`, both `symbiosis >= 0.28`) link via golden-teal bidirectional bridges (`kind = 12.0`), buffering energy at `88%` transfer efficiency, providing cleaner immunity against infection, and reducing third-party bite trauma (`0.84×`). `EvolutionPayload` exposes `producer_share`, `grazer_share`, `predator_share`, `symbiont_pairs`, `active_matings`, and `infected_count`.
- **Branching:** A daughter founds a new clade when `dist > 0.26` (or `structural_mutation && dist > 0.20`), and takes whichever of `36` hues lies furthest from the living clades. Within a clade, hue stays within `0.02` of the founder's. Clades become established at `ESTABLISHED_POP = 6`.
- **Medoid Fossil Record:** Up to `6` fossils are retained (slot `0` pinned to the Gen-0 founder). At adaptive generation spacing (`gen_gap = 4, 8, 12, 16`), the largest established clade whose **medoid** (closest organism to the clade's mean 6D organ/cell vector) differs from the fossils already kept supplies the next one, so fossils capture distinct evolved body plans rather than duplicates or outliers. If none differs for twice the spacing, the dominant clade's medoid is kept.
- **Ecological metrics & roles:** `EvolutionPayload` exports `shannon_diversity` (`H' = -Σ p_i ln p_i` in nats over active clades), cumulative established `extinction_count`, `mean_hunting_score`, `predator_share`, `eyed_share` and `armored_share` (shares of creatures carrying jaws, eyes and armor), `mean_predator_hunting_score`, and `rescued_spores` (rescue arrivals since the world was opened, for narration only), alongside roles including `"Ambush Hunter"` and `"Vent Grazer"`.
