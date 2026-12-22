//! Deterministic Evo-Devo + Neuroevolution simulation engine.
//!
//! Every organism is a real 2D rigid body composed of bilaterally developed
//! physical cells (`Core`, `Photo`, `Flagellum`, `Eye`, `Jaw`, `Armor`), driven
//! exclusively by an evolvable continuous-time recurrent neural network
//! (`BrainState` + `BrainGenome`) with zero hardcoded steering or AI rules.

pub mod clades;
mod deaths;
mod ecology;
pub mod export;
mod family_watch;
mod history;
pub mod organism;
mod physics;
mod reproduction;
pub mod rng;
mod sense_eval;
pub mod snapshot;
pub mod viewer;

use crate::config::{HabitatMode, SimulationConfig, MAX_WORLD_SIZE, MIN_WORLD_SIZE};
use crate::genes::Genome;
use crate::habitat::Habitat;
use clades::{CladeRegistry, JumpSummary, OrganismSample};
use deaths::DeathTally;
use family_watch::FamilyWatch;
use rand::{Rng, SeedableRng};
use rayon::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::ops::Range;

pub use export::{
    AUDIO_FEATURE_COUNT, FLOATS_PER_BOND, FLOATS_PER_CELL, FLOATS_PER_EFFECT, FLOATS_PER_NUTRIENT,
    FLOATS_PER_ROCK,
};
pub use organism::{
    org_seed, EffectRenderTuple, GrappleState, InspectedSpecimen, Organism, RenderBond, RenderCell,
    RenderNutrient, RenderRock,
};
pub(crate) use organism::{DebrisCell, Effect, BIRTH_ANIM_TICKS};
use physics::BiteEvent;
pub use rng::FastRng;
use rng::{mix_seed, DEFAULT_SEED};
use sense_eval::{evaluate_organism, OrgSenseProxy, ParallelEval};
pub use viewer::{CreatureLabel, VoiceRole, FLOATS_PER_BODY, FLOATS_PER_SINGER};

const HISTORY_STRIDE: u32 = 24;
/// Founders become fertile at different moments, so they never all divide at once.
const FOUNDER_STAGGER_TICKS: u32 = 180;
const EFFECT_CAP: usize = 360;
const DEBRIS_CAP: usize = 260;
/// Downward pull per tick on the remains of a creature that was not killed.
const SINK_PULL: f32 = 0.013;
const ANCESTOR_SALT: u64 = 0xA4CE_5704_0000_0001;
const MUTAGEN_DURATION_TICKS: f32 = 360.0;

type PendingEffect = (f32, f32, f32, f32, u32, f32, f32, u32, u32);

#[inline]
pub(crate) fn next_non_zero_id(counter: &mut u32) -> u32 {
    let id = *counter;
    *counter = counter.wrapping_add(1);
    if *counter == 0 {
        *counter = 1;
    }
    id
}

/// Complete Evo-Devo + Neuroevolution simulation world.
pub struct Simulation {
    organisms: Vec<Organism>,
    habitat: Habitat,
    clades: CladeRegistry,
    config: SimulationConfig,
    seed: u64,
    step: u32,
    next_org_id: u32,
    action_nonce: u64,
    effect_nonce: u32,
    effects: VecDeque<Effect>,
    debris: VecDeque<DebrisCell>,
    /// Preserved original Gen-0 ancestral genome for "Drop Gen 0 Ancestors" & mode-valid spores.
    founder_genome: Genome,
    founder_clade_id: u32,
    /// Canonical starter clade genomes used for gentle rescue in multi-lineage habitats.
    starter_genomes: Vec<(u32, Genome)>,

    // Active ecological selection shocks (remaining ticks)
    solar_dim_ticks: u32,
    mutagen_ticks: u32,

    // Interactive inspection & clade highlighting
    inspected_id: Option<u32>,
    highlighted_clade: Option<u32>,
    /// Presentation-only `(organism id, glow)` for creatures the soundscape is playing.
    voice_glow: Vec<(u32, f32)>,

    // Audio event telemetry accumulated between audio polls
    recent_bites: u32,
    recent_divisions: u32,
    recent_lysis: u32,
    recent_deflect: u32,
    recent_venom: u32,
    recent_matings: u32,
    recent_displays: u32,
    recent_spores: u32,
    /// Narration-only count of rescue spores hatched since this world was opened.
    rescued_spores: u32,
    deaths: DeathTally,
    /// Narration-only record of whose families outlast a leap ahead.
    family_watch: FamilyWatch,
    recent_event_pan: f32,
    has_recent_event: bool,

    // Reusable per-tick scratch buffers (zero steady-state allocations)
    proxies_buf: Vec<OrgSenseProxy>,
    evals_buf: Vec<ParallelEval>,
    consumed_buf: Vec<bool>,
    bite_events_buf: Vec<BiteEvent>,
    repro_order_buf: Vec<usize>,
    newborns_buf: Vec<Organism>,
    new_effects_buf: Vec<PendingEffect>,
    org_index_buf: Vec<(u32, usize)>,
}

impl Simulation {
    pub fn new(world_size: f32) -> Self {
        Self::new_with_config_seeded(world_size, SimulationConfig::default(), DEFAULT_SEED)
    }

    pub fn new_with_config(world_size: f32, config: SimulationConfig) -> Self {
        Self::new_with_config_seeded(world_size, config, DEFAULT_SEED)
    }

    pub fn new_with_config_seeded(
        world_size: f32,
        mut config: SimulationConfig,
        seed: u64,
    ) -> Self {
        let world_size = if world_size.is_finite() {
            world_size.clamp(MIN_WORLD_SIZE, MAX_WORLD_SIZE)
        } else {
            800.0
        };
        config.sanitize();

        let mut rng = FastRng::seed_from_u64(mix_seed(seed, 0xE70_0001, 0));
        let habitat = Habitat::new(world_size, config.habitat, &mut rng);
        let mut clades = CladeRegistry::new();

        let pure_soup = matches!(config.habitat, HabitatMode::PrimordialSoup);
        let base_hue = match config.habitat {
            HabitatMode::TidalPool => 0.48,
            HabitatMode::AbyssalGradient => 0.50,
            HabitatMode::OpenPelagic => 0.54,
            HabitatMode::PrimordialSoup => 0.45,
        };
        let founder_genome = Genome::primitive_founder(base_hue, pure_soup, &mut rng);
        let founder_clade_id = clades.register_founder(founder_genome.clone(), 0, 0, 0);
        clades.pin_founder(founder_clade_id);

        // AbyssalGradient & PrimordialSoup start strictly from 1 common ancestor;
        // TidalPool & OpenPelagic seed 3 distinct primitive starter lineages.
        let starter_genomes: Vec<(u32, Genome)> = match config.habitat {
            HabitatMode::AbyssalGradient | HabitatMode::PrimordialSoup => {
                vec![(founder_clade_id, founder_genome.clone())]
            }
            HabitatMode::TidalPool | HabitatMode::OpenPelagic => {
                let h2 = (base_hue + 0.30).rem_euclid(1.0);
                let h3 = (base_hue + 0.62).rem_euclid(1.0);
                let g2 = Genome::primitive_founder(h2, false, &mut rng);
                let g3 = Genome::primitive_founder(h3, false, &mut rng);
                let c2 = clades.register_founder(g2.clone(), 0, 0, 0);
                let c3 = clades.register_founder(g3.clone(), 0, 0, 0);
                clades.pin_founder(c2);
                clades.pin_founder(c3);
                vec![
                    (founder_clade_id, founder_genome.clone()),
                    (c2, g2),
                    (c3, g3),
                ]
            }
        };

        let half = world_size * 0.44;
        let mut organisms = Vec::with_capacity(config.max_population);
        let mut next_org_id = 1u32;

        for i in 0..config.initial_organisms {
            let mut orng = FastRng::seed_from_u64(mix_seed(seed, i as u64 + 100, 0));
            let (cid, ref starter_g) = starter_genomes[i % starter_genomes.len()];
            let genome = if i == 0 {
                founder_genome.clone()
            } else {
                Genome::primitive_founder(
                    (starter_g.hue + orng.random_range(-0.015..0.015)).rem_euclid(1.0),
                    pure_soup,
                    &mut orng,
                )
            };

            let (min_x, max_x, min_y, max_y) = match config.habitat {
                HabitatMode::TidalPool => (-half, half, -half * 0.92, half * 0.18),
                HabitatMode::AbyssalGradient => {
                    (-half * 0.85, half * 0.35, -half * 0.80, half * 0.80)
                }
                HabitatMode::OpenPelagic | HabitatMode::PrimordialSoup => {
                    (-half, half, -half, half)
                }
            };
            let (x, y) = habitat.sample_open_point(min_x, max_x, min_y, max_y, 18.0, &mut orng);
            let heading = orng.random_range(0.0..TAU);
            let energy_frac = orng.random_range(0.55..0.90);
            let phase = orng.random_range(0.0..TAU);

            let mut org = Organism::spawn(
                next_org_id,
                cid,
                0,
                0,
                x,
                y,
                heading,
                energy_frac,
                genome,
                phase,
                BIRTH_ANIM_TICKS as u32,
            );
            org.age = orng.random_range(0..180);
            org.repro_cooldown += orng.random_range(0..FOUNDER_STAGGER_TICKS);
            organisms.push(org);
            next_org_id += 1;
        }

        let cap = config.max_population;
        let mut sim = Self {
            organisms,
            habitat,
            clades,
            config,
            seed,
            step: 0,
            next_org_id,
            action_nonce: 0,
            effect_nonce: 0,
            effects: VecDeque::with_capacity(EFFECT_CAP),
            debris: VecDeque::with_capacity(DEBRIS_CAP),
            founder_genome,
            founder_clade_id,
            starter_genomes,
            solar_dim_ticks: 0,
            mutagen_ticks: 0,
            inspected_id: None,
            highlighted_clade: None,
            voice_glow: Vec::new(),
            recent_bites: 0,
            recent_divisions: 0,
            recent_lysis: 0,
            recent_deflect: 0,
            recent_venom: 0,
            recent_matings: 0,
            recent_displays: 0,
            recent_spores: 0,
            rescued_spores: 0,
            deaths: DeathTally::default(),
            family_watch: FamilyWatch::default(),
            recent_event_pan: 0.0,
            has_recent_event: false,
            proxies_buf: Vec::with_capacity(cap),
            evals_buf: Vec::with_capacity(cap),
            consumed_buf: Vec::with_capacity(380),
            bite_events_buf: Vec::with_capacity(64),
            repro_order_buf: Vec::with_capacity(cap),
            newborns_buf: Vec::with_capacity(cap),
            new_effects_buf: Vec::with_capacity(64),
            org_index_buf: Vec::with_capacity(cap),
        };
        sim.record_telemetry();
        sim
    }

    pub fn world_size(&self) -> f32 {
        self.habitat.world_size
    }

    pub fn step(&self) -> u32 {
        self.step
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn organism_count(&self) -> usize {
        self.organisms.len()
    }

    pub fn organisms(&self) -> &[Organism] {
        &self.organisms
    }

    pub fn config(&self) -> &SimulationConfig {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut SimulationConfig {
        &mut self.config
    }

    /// Current live solar irradiance scale including Solar Dim shock and diurnal cycle.
    pub fn solar_scale(&self) -> f32 {
        let shock = if self.solar_dim_ticks > 0 { 0.22 } else { 1.0 };
        let diurnal = crate::habitat::diurnal_factor(self.step);
        let sun = if self.config.sunlight.is_finite() {
            self.config.sunlight
        } else {
            1.0
        };
        let raw = sun * shock * diurnal;
        if raw.is_finite() {
            raw.clamp(0.0, 3.0)
        } else {
            0.0
        }
    }

    /// How dark the natural day is, from `0.0` at noon to `1.0` at midnight. Ignores Solar Dim.
    pub fn night(&self) -> f32 {
        ((1.0 - crate::habitat::diurnal_factor(self.step)) / 0.8).clamp(0.0, 1.0)
    }

    /// Normalized live solar level in `[0.0, 1.0]` (exported in `audio_features[24]`).
    pub fn solar_level(&self) -> f32 {
        (self.solar_scale() / 1.25).clamp(0.0, 1.0)
    }

    /// Normalized active mutagen pulse intensity in `[0.0, 1.0]` (exported in `audio_features[25]`).
    pub fn mutagen_level(&self) -> f32 {
        (self.mutagen_ticks as f32 / MUTAGEN_DURATION_TICKS).clamp(0.0, 1.0)
    }

    pub fn effective_mutation_scale(&self) -> f32 {
        let shock = if self.mutagen_ticks > 0 { 3.2 } else { 1.0 };
        (self.config.mutation_scale * shock).clamp(0.1, 4.5)
    }

    pub fn shock_state(&self) -> (u32, u32) {
        (self.solar_dim_ticks, self.mutagen_ticks)
    }

    pub fn max_generation(&self) -> u32 {
        self.organisms
            .iter()
            .map(|o| o.generation)
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn next_action_nonce(&mut self) -> u64 {
        self.action_nonce = self.action_nonce.wrapping_add(1);
        self.action_nonce
    }

    /// Advance the simulation by one deterministic physics & evolution tick.
    pub fn update(&mut self) {
        self.step += 1;
        let flow_phase = self.step as f32 * 0.0085;
        let solar_scale = self.solar_scale();
        // Inverse vent upwelling driven by live sunlight ratio shifts energy to deep vents under Solar Dim / night.
        let base_sun = if self.config.sunlight.is_finite() {
            self.config.sunlight.max(0.1)
        } else {
            1.0
        };
        let sun_rel = (solar_scale / base_sun).clamp(0.0, 1.0);
        let upwelling_mul = 1.0 + 0.75 * (1.0 - sun_rel);
        let half = self.habitat.world_size * 0.5;
        let wall_limit = half - 14.0;

        if self.solar_dim_ticks > 0 {
            self.solar_dim_ticks -= 1;
        }
        if self.mutagen_ticks > 0 {
            self.mutagen_ticks -= 1;
        }

        // 1. Update drifting organic nutrients, hydrothermal vents, and chemical plumes.
        let mut tick_rng =
            FastRng::seed_from_u64(mix_seed(self.seed, 0x4072_1E47, self.step as u64));
        self.habitat.update(
            flow_phase,
            solar_scale,
            self.config.nutrients,
            self.config.current_strength,
            upwelling_mul,
            &mut tick_rng,
        );

        // 2. Snapshot read-only organism summaries and evaluate sensing + CTRNN in parallel.
        self.proxies_buf.clear();
        let habitat_ref = &self.habitat;
        for o in &self.organisms {
            self.proxies_buf.push(OrgSenseProxy {
                id: o.id,
                clade_id: o.clade_id,
                x: o.x,
                y: o.y,
                mass: o.body.total_mass,
                bounding_radius: o.body.bounding_radius,
                photo_count: o.body.photo_count,
                has_jaw: o.body.jaw_count > 0,
                speed: (o.vx * o.vx + o.vy * o.vy).sqrt(),
                camouflage: o.genome.camouflage,
                display_trait: o.mating_display,
                sunlight: habitat_ref.sunlight_at(o.x, o.y, flow_phase),
            });
        }
        let proxies = &self.proxies_buf;
        let habitat = &self.habitat;
        let config = &self.config;
        let pop_density =
            (self.organisms.len() as f32 / config.max_population.max(1) as f32).clamp(0.0, 1.5);

        self.evals_buf.clear();
        self.organisms
            .par_iter()
            .map(|org| {
                evaluate_organism(
                    org,
                    proxies,
                    habitat,
                    config,
                    flow_phase,
                    solar_scale,
                    pop_density,
                )
            })
            .collect_into_vec(&mut self.evals_buf);

        // 3–5. Integrate physics, ingest nutrients, resolve collisions & predation.
        self.integrate_physics(flow_phase, half, wall_limit);
        self.consume_nutrients();
        self.resolve_collisions_and_predation(half, wall_limit, &mut tick_rng);

        // 6–8. Ecology (disease/aging, territory, symbiosis, courtship mating), mitosis, carrion, rescue.
        self.update_disease_and_aging(&mut tick_rng);
        self.update_territory_and_home();
        self.update_symbiosis();
        self.update_courtship_and_mating(half, wall_limit, &mut tick_rng);
        self.run_reproduction(half, wall_limit, &mut tick_rng);
        self.reap_dead(&mut tick_rng);
        self.maybe_rescue_inflow(half);

        // 9. Age transient effects & tumbling cell debris, refresh tracked endpoints, and record telemetry.
        self.update_debris(flow_phase, half);
        self.update_effects();
        self.update_nutrient_absorption_targets();
        if self.step.is_multiple_of(HISTORY_STRIDE) {
            self.record_telemetry();
        }
    }

    pub(crate) fn dissolve_organism_into_debris(
        &mut self,
        dead: &Organism,
        rng: &mut FastRng,
        lifetime: Range<u16>,
        speed: Range<f32>,
        sinks: bool,
    ) {
        let [r, g, b] = dead.genome.lineage_linear_rgb();
        for ci in 0..dead.cell_hp.len() {
            if dead.cell_hp[ci] > 0.0 {
                let (wx, wy, rad, wa) = dead.world_cells[ci];
                let rx = wx - dead.x;
                let ry = wy - dead.y;
                let rd = (rx * rx + ry * ry).sqrt();
                let (dx, dy) = if rd > 0.5 {
                    (rx / rd, ry / rd)
                } else {
                    let a = rng.random_range(0.0..TAU);
                    (a.cos(), a.sin())
                };
                let speed = rng.random_range(speed.clone());
                let bud = dead
                    .cell_bud
                    .get(ci)
                    .copied()
                    .unwrap_or(1.0)
                    .clamp(0.18, 1.0);
                let cell = DebrisCell {
                    prev_x: wx,
                    prev_y: wy,
                    x: wx,
                    y: wy,
                    vx: dead.vx * 0.4 + dx * speed,
                    vy: dead.vy * 0.4 + dy * speed,
                    radius: rad * (0.25 + 0.75 * bud),
                    angle: wa,
                    omega: (if rng.random_bool(0.5) { 1.0 } else { -1.0 })
                        * rng.random_range(0.05..0.14),
                    r,
                    g,
                    b,
                    cell_type: dead.body.cells[ci].cell_type.as_f32(),
                    seed: org_seed(dead.id.wrapping_mul(31).wrapping_add(ci as u32)),
                    age: 0,
                    max_age: rng.random_range(lifetime.clone()),
                    toxin: dead.genome.toxin,
                    camouflage: dead.genome.camouflage,
                    infection: dead.infection,
                    sinks: false,
                };
                self.add_debris(if sinks { cell.sinking() } else { cell });
            }
        }
    }

    pub(crate) fn add_debris(&mut self, cell: DebrisCell) {
        if self.debris.len() >= DEBRIS_CAP {
            // Gently accelerate fade-out on the oldest fragments instead of popping bright pieces off screen.
            for d in self.debris.iter_mut().take(16) {
                let floor = d.max_age.saturating_sub(14);
                if d.age < floor {
                    d.age = floor;
                }
            }
            if self.debris.len() >= DEBRIS_CAP + 48 {
                self.debris.pop_front();
            }
        }
        self.debris.push_back(cell);
    }

    fn update_nutrient_absorption_targets(&mut self) {
        let index_map = &self.org_index_buf;
        let organisms = &self.organisms;
        for n in &mut self.habitat.nutrients {
            if n.fade_ticks > 0 && n.eater_id != 0 {
                if let Ok(pos) = index_map.binary_search_by_key(&n.eater_id, |&(oid, _)| oid) {
                    if let Some(org) = organisms.get(index_map[pos].1) {
                        if org.energy > 0.0 && org.is_cell_alive(n.eater_cell as usize) {
                            if let Some(&(cx, cy, _, _)) =
                                org.world_cells.get(n.eater_cell as usize)
                            {
                                n.absorb_x = cx;
                                n.absorb_y = cy;
                                continue;
                            }
                        }
                    }
                }
                n.eater_id = 0;
            }
        }
    }

    fn update_debris(&mut self, flow_phase: f32, half: f32) {
        let world_size = self.habitat.world_size;
        let mode = self.config.habitat;
        let current_strength = self.config.current_strength * 0.45;
        let lim = (half - 10.0).max(40.0);
        self.debris.retain_mut(|d| {
            d.age = d.age.saturating_add(1);
            if d.age >= d.max_age {
                return false;
            }
            d.prev_x = d.x;
            d.prev_y = d.y;
            let (cx, cy) =
                Habitat::current_raw(world_size, mode, d.x, d.y, flow_phase, current_strength);
            d.vx *= 0.962;
            d.vy = d.vy * 0.962 + if d.sinks { SINK_PULL } else { 0.0 };
            d.omega *= 0.982;
            d.x = (d.x + d.vx + cx).clamp(-lim, lim);
            d.y = (d.y + d.vy + cy).clamp(-lim, lim);
            d.angle = (d.angle + d.omega).rem_euclid(TAU);
            true
        });
    }

    fn update_effects(&mut self) {
        self.org_index_buf.clear();
        for (idx, org) in self.organisms.iter().enumerate() {
            self.org_index_buf.push((org.id, idx));
        }
        self.org_index_buf.sort_unstable_by_key(|&(id, _)| id);

        let index_map = &self.org_index_buf;
        let organisms = &self.organisms;
        let lookup = |id: u32| -> Option<&Organism> {
            let pos = index_map.binary_search_by_key(&id, |&(oid, _)| oid).ok()?;
            organisms.get(index_map[pos].1)
        };

        self.effects.retain_mut(|e| {
            let is_tracked_link = (e.kind - 4.0).abs() < 0.01
                || (e.kind - 6.0).abs() < 0.01
                || (e.kind - 10.0).abs() < 0.01
                || (e.kind - 12.0).abs() < 0.01;
            let mut endpoint_dead = false;
            if e.src_org_id != 0 {
                if let Some(org) = lookup(e.src_org_id) {
                    if org.energy > 0.0 && org.is_cell_alive(e.src_cell as usize) {
                        if let Some(&(cx, cy, _, _)) = org.world_cells.get(e.src_cell as usize) {
                            e.x = cx;
                            e.y = cy;
                        }
                    } else {
                        endpoint_dead = true;
                    }
                } else {
                    endpoint_dead = true;
                }
            }
            if e.dst_org_id != 0 {
                if let Some(org) = lookup(e.dst_org_id) {
                    if org.energy > 0.0 && org.is_cell_alive(e.dst_cell as usize) {
                        if let Some(&(cx, cy, _, _)) = org.world_cells.get(e.dst_cell as usize) {
                            e.aux_x = cx;
                            e.aux_y = cy;
                        }
                    } else {
                        endpoint_dead = true;
                    }
                } else {
                    endpoint_dead = true;
                }
            }
            if endpoint_dead && is_tracked_link {
                return false;
            }
            if e.fresh {
                e.fresh = false;
                true
            } else {
                e.age = e.age.saturating_add(1);
                e.age < e.max_age
            }
        });
    }

    fn record_telemetry(&mut self) {
        self.family_watch
            .forget_dead(self.organisms.iter().map(|o| o.id));
        let samples = Self::samples(&self.organisms);
        self.clades.record_snapshot(&samples, self.step);
    }

    /// Start watching which of the creatures alive now leave family behind.
    pub fn watch_families(&mut self) {
        let living: Vec<u32> = self.organisms.iter().map(|o| o.id).collect();
        self.family_watch.begin(&living);
    }

    /// What has changed since `watch_families`, or `None` if the tank is empty.
    pub fn jump_summary(&mut self) -> Option<JumpSummary> {
        let surviving = self
            .family_watch
            .surviving(self.organisms.iter().map(|o| o.id));
        let samples = Self::samples(&self.organisms);
        let (founder, typical, family_size) = self.clades.largest_family(&samples, self.step)?;
        Some(JumpSummary {
            elders: self.family_watch.elders(),
            surviving,
            population: self.organisms.len() as u32,
            family_size,
            founder,
            typical,
        })
    }

    fn samples(organisms: &[Organism]) -> Vec<OrganismSample<'_>> {
        organisms
            .iter()
            .map(|o| OrganismSample {
                clade_id: o.clade_id,
                generation: o.generation,
                genome: &o.genome,
                body: &o.body,
                cell_count: o.body.cells.len(),
                photo_count: o.body.photo_count,
                flagellum_count: o.body.flagellum_count,
                eye_count: o.body.eye_count,
                jaw_count: o.body.jaw_count,
                armor_count: o.body.armor_count,
                is_ancestor: o.genome.is_reintroduced_ancestor,
                infection: o.infection,
                has_symbiont: o.symbiont_id != 0,
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_effect(
        &mut self,
        x: f32,
        y: f32,
        aux_x: f32,
        aux_y: f32,
        max_age: u32,
        kind: f32,
        hue: f32,
    ) {
        self.add_effect_tracked(x, y, aux_x, aux_y, max_age, kind, hue, 0, 0, 0, 0);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_effect_tracked(
        &mut self,
        x: f32,
        y: f32,
        aux_x: f32,
        aux_y: f32,
        max_age: u32,
        kind: f32,
        hue: f32,
        src_org_id: u32,
        src_cell: u8,
        dst_org_id: u32,
        dst_cell: u8,
    ) {
        self.effect_nonce = self.effect_nonce.wrapping_add(1);
        if self.effects.len() >= EFFECT_CAP {
            self.effects.pop_front();
        }
        self.effects.push_back(Effect {
            x,
            y,
            aux_x,
            aux_y,
            age: 0,
            max_age: max_age.max(2),
            kind,
            hue,
            fresh: true,
            src_org_id,
            src_cell,
            dst_org_id,
            dst_cell,
        });
    }

    /// Pick the nearest organism within `max_radius` of `(x, y)` for specimen inspection.
    pub fn inspect_at(&mut self, x: f32, y: f32, max_radius: f32) -> bool {
        if let Some((id, cid)) = self.pick(x, y, max_radius).map(|o| (o.id, o.clade_id)) {
            self.inspected_id = Some(id);
            self.highlighted_clade = Some(cid);
            true
        } else {
            false
        }
    }

    pub fn clear_inspection(&mut self) {
        self.inspected_id = None;
        self.highlighted_clade = None;
    }

    pub fn set_highlighted_clade(&mut self, clade_id: u32) {
        if clade_id == 0 {
            self.highlighted_clade = None;
            self.inspected_id = None;
        } else {
            self.highlighted_clade = Some(clade_id);
            if let Some(id) = self.inspected_id {
                let matches = self
                    .organisms
                    .iter()
                    .find(|o| o.id == id)
                    .map(|o| o.clade_id == clade_id)
                    .unwrap_or(false);
                if !matches {
                    self.inspected_id = None;
                }
            }
        }
    }

    pub fn highlighted_clade(&self) -> u32 {
        self.highlighted_clade.unwrap_or(0)
    }

    pub fn selected_position(&self) -> Option<(f32, f32)> {
        let id = self.inspected_id?;
        self.organisms
            .iter()
            .find(|o| o.id == id)
            .map(|o| (o.x, o.y))
    }
}

#[cfg(test)]
mod tests;
