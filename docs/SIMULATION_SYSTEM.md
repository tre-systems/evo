# Simulation Mechanics

How organisms develop, sense, swim, feed, fight, reproduce, and speciate. For crate layout, tick execution order, GPU ABI, and audio internals, see [ARCHITECTURE.md](ARCHITECTURE.md).

## Organism Lifecycle

```mermaid
stateDiagram-v2
    [*] --> Alive: founder spawn or mitosis
    Alive --> Alive: sense (10ch) -> CTRNN -> drag/currents -> feed/bite
    Alive --> Alive: mitosis (energy >= repro_cost + 24 & >= 56% cap)
    Alive --> Dead: energy <= 0 (starvation, senescence, or fatal bite)
    Dead --> [*]: reap (52% biomass recycled as carrion)
```

For the parallel/serial tick breakdown, see [simulation-tick.png](diagrams/simulation-tick.png).

## Bilateral Evo-Devo Body Plans (`src/genes/mod.rs`)

Each `Genome` pairs a developmental `BodyPlan` tree with a `BrainGenome`, lineage `hue` in `[0, 1)`, `neural_mutation_rate`, and `offspring_share` (`[0.32, 0.64]`).

- `BodyPlan::modules` holds up to `MAX_MODULES = 10` child `CellModule` nodes rooted at `Core` (`0`).
- When `mirror = true` and `MIRROR_DEADZONE < angle < π - MIRROR_DEADZONE` (`MIRROR_DEADZONE = 0.22` rad), embryogenesis expresses both `+angle` (right) and `-angle` (left) cells, up to `MAX_EXPRESSED_CELLS = 16`.
- `BodyPlan::express()` shifts coordinates to the physical center of mass (CG), computes `total_mass`, rotational `inertia`, `bounding_radius`, `elongation` (`[0.7, 2.6]`), `sense_range` (`48` u blind, up to `235` u with `Eye` organs), and sibling occlusion `exposure`.

| CellType | Density | Upkeep / tick | Energy cap | Build cost | Function |
|----------|---------|---------------|------------|------------|----------|
| `Core` | `1.00` | `0.068` | `62.0` | `24.0` | Soma, mitosis, `0.90×` plankton / `1.0×` mineral / `0.65×` carrion |
| `Photo` | `0.95` | `0.044` | `24.0` | `9.5` | Photosynthesis (upkeep exponent `1.30`, self-shading `1 / (1 + 0.11*(k-1))`) |
| `Flagellum` | `0.72` | `0.036` | `18.0` | `8.5` | Directional thrust & lever-arm torque (`0.56 * (r × F)`) |
| `Eye` | `0.85` | `0.030` | `16.0` | `9.0` | `~104°` cone vision (`EYE_CONE_COS = 0.62`), rock-occluded |
| `Jaw` | `1.15` | `0.064` | `20.0` | `10.5` | Predation on non-kin contact, `1.0×` carrion uptake |
| `Armor` | `1.95` | `0.046` | `24.0` | `11.0` | Cuts incoming jaw bite damage by `82%` |

Resting upkeep scales by a Kleiber-like factor `(n / 3)^-0.18` (plus `0.025 * (n - 11)` above 11 cells). Structural `repro_cost` (`build_cost`) is never discounted.

**Mutation priors:** On budding, new organs sample soft initial attachment-angle windows (`Eye` `0.12..1.30`, `Jaw` `0.0..1.05`, `Flagellum` `1.65..π`, others `0..π`) and default to `mirror = true` with probability `0.72` outside the deadzone. Subsequent angle mutations roam freely across `[0, π]`.

## Neural Controller: 10-6-3 CTRNN (`src/brain.rs`)

No steering, chasing, or evasion heuristics exist in `src/`. Every organism maps 10 sensory inputs through 6 leaky recurrent interneurons (`leak ∈ [0.15, 0.94]`) and direct Braitenberg skip links (`w_io`) into 3 motor outputs (`144` weights total):

| Channel | Range | Description |
|---------|-------|-------------|
| `S0` | `[-1, 1]` | Visual nutrient L–R contrast blended with Eulerian food plume gradient |
| `S1` | `[0, 1]` | Forward nutrient proximity + local food plume density |
| `S2` | `[-1, 1]` | Non-kin prey L–R contrast |
| `S3` | `[-1, 1]` | Predator threat L–R contrast (**visual `Eye` sightings only**: `has_jaw && mass >= 0.85 * self.mass`) |
| `S4` | `[0, 1]` | Kin / close-contact density |
| `S5` | `[-1, 1]` | Smooth obstacle / wall clearance (`ly / (\|ly\| + 0.22)`) |
| `S6` | `[0, 1]` | Local sunlight irradiance |
| `S7` | `[-1, 1]` | Internal energy ratio (`-1` starving, `+1` full) |
| `S8` | `[-1, 1]` | Alarm / carrion chemical plume L–R gradient |
| `S9` | `[-1, 1]` | Internal CPG oscillator `sin(cpg_phase)` (`cpg_freq ∈ [0.06, 0.36]` rad/tick) |

Outputs: `M0` forward drive (`sigmoid [0, 1]`), `M1` steering torque (`tanh [-1, 1]`), `M2` sprint burst (`sigmoid [0, 1]`, centered at `0.6`, up to `1.8×` drive multiplier with quadratic swim burn). Recurrent `w_hh` weights mutate at `0.65×` rate and `0.85×` sigma so temporal motifs persist. `BrainState::snapshot()` exports all weights with `|w| > 0.22` — including `w_hh` — to the live specimen inspector.

## Habitats, Plumes & Diurnal Cycle (`src/habitat.rs`)

| Habitat | Mode ID | Rocks | Vents | Starter lineages | Light profile |
|---------|---------|-------|-------|------------------|---------------|
| `TidalPool` | `0` | `7` | `3` | `3` (3-cell) | Euphotic upper water fading toward benthic reef floor |
| `AbyssalGradient` | `1` | `5` (ridge) | `3` (right) | `1` (3-cell) | Sunlit left shallows separated from dark mineral abyss |
| `OpenPelagic` | `2` | `0` | `2` | `3` (3-cell) | Drifting sunlit patches across open currents |
| `PrimordialSoup` | `3` | `3` | `2` | `1` (2-cell) | Gentle sunlit upper basin, rescue floor capped to `6` |

- **32×20 Eulerian chemical plumes:** Two scalar fields (`food_plume` keep `0.965`, `alarm_plume` keep `0.94`) diffuse to 4 neighbors (`diff = 0.22`) each tick so organisms can chemotax around rock outcrops.
- **Diurnal & upwelling cycle:** Sunlight multiplies by `0.78 + 0.22 * cos(2π * step / 1800)` (`[0.56, 1.0]`). When daylight dips, hydrothermal vent upwelling rises inversely up to `1.25×`.
- **Rock ray-occlusion:** `line_occluded_by_rock` blocks `Eye` line of sight for both nutrients and other organisms.

## Physics, Predation & Energy Budget

- **Anisotropic hydrodynamic drag (`physics.rs`):** Forward velocity keeps `[0.86, 0.945]` (scaled by `elongation`), lateral slip keeps `0.68`, angular velocity damps by `0.78` clamped `[-0.26, 0.26]`, speed caps at `5.4`. Midline-only flagella (`side == 0`) receive a turning-assist torque proportional to `turn_cmd` so single-tail founders can steer before evolving paired fins.
- **Osmosis & waste losses:** Every organism gains baseline dissolved osmosis (`0.015 * crowding_shade * nutrients` per tick). Resting upkeep, swim burn, bite costs (`1.2`), senescence drain, and the unrecovered `48%` of bite transfers leave as waste heat.
- **Predation rules:** `Jaw` contact fires when off its `8`-tick per-cell cooldown and `evolutionary_distance > 0.14` (`BITE_MIN_GENETIC_DIST`), relaxing to `0.04` when attacker energy is `< 25%` (`STARVATION_BITE_DIST`). Damage is `(9.5 + r * 1.45 + rel_spd * 2.6) * predation` (`× 0.18` against `Armor`). Successful bites transfer `52%` (`TROPHIC_TRANSFER`), spill `40%` as carrion (if `>= 5.5`), and emit live-tracked feeding siphons, puncture sprays, deflection crescents, or fatal cellular lysis bursts.
- **Strict mitosis conservation (`reproduction.rs`):** Eligible parents (`repro_cooldown == 0`, `energy >= repro_cost + 24.0`, `energy >= 0.56 * max_energy`) are shuffled deterministically. A parent pays the mutated daughter's exact `build_cost` (aborting oversized growth mutations to a faithful copy if unaffordable) so `parent_after + child_energy + build_cost == parent_before`.
- **Carrion & rescue:** Dead organisms recycle `clamp(repro_cost * 0.52 + energy * 0.52, 12, 120)` energy into carrion droplets. `maybe_rescue_inflow` preserves single-ancestor descent in `AbyssalGradient` (sunlit left only) and `PrimordialSoup` (capped at `6`).

## Speciation, Fossils & Telemetry (`src/simulation/clades.rs`)

- **Evolutionary distance:** `0.68 * morphological_distance + 0.32 * brain_distance`.
- **Branching:** A daughter founds a new clade when `dist > 0.26` (or `structural_mutation && dist > 0.20`), shifting hue by `±[0.11, 0.34]`. Clades become established at `ESTABLISHED_POP = 6`.
- **Medoid Fossil Record:** Up to `6` fossils are retained (slot `0` pinned to the Gen-0 founder). Every `24` ticks, the dominant clade's **medoid** (closest organism to the clade's mean 6D organ/cell vector) is selected so fossils represent typical anatomy instead of extremes.
- **Ecological metrics:** `EvolutionPayload` exports `shannon_diversity` (`H' = -Σ p_i ln p_i` in nats over active clades), cumulative established `extinction_count`, and `mean_hunting_score` (mean fraction of lifetime energy acquired via jaw bites).
