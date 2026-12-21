use crate::components::{Color, Energy, LifeHistory, Position, Size, Velocity};
use crate::config::{BiomeMode, SimulationConfig};
use crate::genes::Genes;
use crate::spatial_grid::SpatialGrid;
use crate::stats::SimulationStats;
use crate::systems::{
    creature_bundle_with_life, EnergySystem, EntityContext, InteractionSystem, MovementSystem,
    NeighborCache, NeighborId, ReproductionSystem, System,
};
use hecs::*;
use rand::{Rng, SeedableRng};
use rayon::prelude::*;
use serde::Serialize;

pub mod clades;
pub mod food;
pub mod rng;

pub use clades::{CladeRegistry, EvolutionHistoryPayload, EvolutionSnapshot};
use food::{FoodField, FoodFieldConfig};
pub use rng::FastRng;
use rng::{
    generate_particle_matrix, mix_seed, BLOOM_SALT, CULL_SALT, DEFAULT_SEED, OFFSPRING_SALT,
};

const EFFECT_CAP: usize = 420;
const HISTORY_STRIDE: u32 = 18;
const BIRTH_ANIM_TICKS: f32 = 22.0;
const INVADER_SALT: u64 = 0xA9E0_F00D_1234_5678;

/// Transient visual effect packed tuple:
/// `(x, y, aux_x, aux_y, life, life_step, kind, hue)`.
pub type EffectRenderTuple = (f32, f32, f32, f32, f32, f32, f32, f32);

/// Transient visual effect packed for the GPU shader.
/// - `kind = 0.0`: predation strike ripple
/// - `kind = 1.0`: food drop / nutrient bloom ring
/// - `kind = 2.0`: ecological selection shockwave (famine / predators / mutagen / cull)
/// - `kind = 3.0`: mutation / speciation starburst glint
/// - `kind = 4.0`: mitotic division fission tether from `(x, y)` to `(x2, y2)`
#[derive(Clone)]
struct Effect {
    x: f32,
    y: f32,
    /// Ring final radius in world units (or daughter `x2` for fission tether `kind == 4`).
    aux_x: f32,
    /// Daughter `y2` for fission tether `kind == 4` (0 otherwise).
    aux_y: f32,
    age: u32,
    max_age: u32,
    kind: f32,
    /// Lineage or shock hue in `[0, 1]`.
    hue: f32,
}

/// Packed per-entity render attributes (16 floats = 64 bytes), matching the
/// WebGPU `Instance` layout directly.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct RenderEntity {
    pub prev_x: f32,
    pub prev_y: f32,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub health: f32,
    pub diet: f32,
    pub speed_norm: f32,
    pub sense_norm: f32,
    pub armor: f32,
    pub social: f32,
    pub birth_progress: f32,
    pub highlight: f32,
}

/// Snapshot of a single inspected organism for the floating inspector card.
#[derive(Clone, Debug, Serialize)]
pub struct InspectedOrganism {
    pub alive: bool,
    pub id: u32,
    pub clade_id: u32,
    pub parent_clade: u32,
    pub generation: u32,
    pub age: u32,
    pub max_age: u32,
    pub x: f32,
    pub y: f32,
    pub energy: f32,
    pub energy_max: f32,
    pub radius: f32,
    pub hue: f32,
    pub speed: f32,
    pub sense: f32,
    pub size_factor: f32,
    pub diet: f32,
    pub armor: f32,
    pub efficiency: f32,
    pub offspring_investment: f32,
    pub offspring_count: u16,
    pub kills: u16,
    pub clade_pop: u32,
    pub clade_share: f32,
    pub speed_delta_pct: f32,
    pub size_delta_pct: f32,
    pub sense_delta_pct: f32,
}

pub struct EntityUpdate {
    pub entity: Entity,
    pub pos: Position,
    pub energy: Energy,
    pub size: Size,
    pub velocity: Velocity,
    pub grazed: f32,
    pub should_reproduce: bool,
    pub eaten_entity: Option<Entity>,
}

pub struct Simulation {
    world: World,
    world_size: f32,
    step: u32,
    grid: SpatialGrid,
    neighbor_cache: NeighborCache,
    previous_positions: Vec<(u64, f32, f32)>,
    config: SimulationConfig,
    seed: u64,
    particle_matrix: [[f32; 6]; 6],
    food_field: FoodField,
    crowding_pressure: f32,
    effects: Vec<Effect>,
    clades: CladeRegistry,

    /// Remaining ticks of active Famine shock (reduces primary production).
    famine_ticks: u32,
    /// Remaining ticks of active Mutagen Pulse shock (boosts mutation & speciation).
    mutagen_ticks: u32,

    /// Currently inspected organism (if any) + optional manually highlighted clade.
    inspected_entity: Option<Entity>,
    highlighted_clade: Option<u32>,

    movement_system: MovementSystem,
    interaction_system: InteractionSystem,
    energy_system: EnergySystem,
    reproduction_system: ReproductionSystem,
}

struct ProcessEntityParams<'a> {
    entity: Entity,
    pos: &'a Position,
    energy: &'a Energy,
    size: &'a Size,
    genes: &'a Genes,
    velocity: &'a Velocity,
    age: u32,
    max_age: u32,
    clade_id: u32,
    nearby_entities: &'a [NeighborId],
    population_density: f32,
    crowding_pressure: f32,
    famine_scale: f32,
}

impl Simulation {
    #[allow(dead_code)]
    pub fn new(world_size: f32) -> Self {
        Self::new_with_config(world_size, SimulationConfig::default())
    }

    pub fn new_with_config(world_size: f32, config: SimulationConfig) -> Self {
        Self::new_with_config_seeded(world_size, config, DEFAULT_SEED)
    }

    pub fn new_with_config_seeded(world_size: f32, config: SimulationConfig, seed: u64) -> Self {
        let mut world = World::new();
        let grid = SpatialGrid::with_world_size(config.physics.grid_cell_size, world_size);
        let mut clades = CladeRegistry::new();

        Self::spawn_initial_entities(&mut world, &mut clades, seed, world_size, &config);

        let food_field = FoodField::new_with_biome(
            seed,
            world_size,
            Self::food_field_config(&config, world_size),
            config.biome,
        );

        let crowding_pressure = Self::initial_density(&config);
        clades.record_snapshot(&world, 0);

        Self {
            world,
            world_size,
            step: 0,
            grid,
            neighbor_cache: NeighborCache::new(),
            previous_positions: Vec::new(),
            config,
            seed,
            particle_matrix: generate_particle_matrix(seed),
            food_field,
            crowding_pressure,
            effects: Vec::new(),
            clades,
            famine_ticks: 0,
            mutagen_ticks: 0,
            inspected_entity: None,
            highlighted_clade: None,
            movement_system: MovementSystem,
            interaction_system: InteractionSystem,
            energy_system: EnergySystem,
            reproduction_system: ReproductionSystem,
        }
    }

    fn food_field_config(config: &SimulationConfig, world_size: f32) -> FoodFieldConfig {
        let f = &config.food;
        let ambient = config.energy.ambient_energy_gain;
        let frac = f.patch_fraction.clamp(0.0, 1.0);
        let world_area = world_size * world_size;
        let r = f.patch_radius_frac * world_size;
        let per_patch_integral = std::f32::consts::PI * r * r / 3.0;
        let denom = (f.patch_count.max(1) as f32) * per_patch_integral;
        let patch_peak = ambient * frac * world_area / denom;
        FoodFieldConfig {
            patch_count: f.patch_count,
            patch_radius: r,
            drift_speed: f.drift_speed * world_size,
            regen_rate: f.regen_rate,
            graze_rate: f.graze_rate,
            graze_floor: f.graze_floor.clamp(0.0, 1.0),
            base: ambient * (1.0 - frac),
            patch_peak,
        }
    }

    fn spawn_initial_entities(
        world: &mut World,
        clades: &mut CladeRegistry,
        seed: u64,
        world_size: f32,
        config: &SimulationConfig,
    ) {
        let total_entities =
            (config.population.initial_entities as f32 * config.population.entity_scale) as usize;
        let spawn_radius = world_size * config.population.spawn_radius_factor;

        if config.biome == BiomeMode::SplitReef {
            // Single ancestral clade straddling the coral/pelagic divide so
            // viewers literally watch one lineage speciate across both habitats.
            let mut frng = FastRng::seed_from_u64(mix_seed(seed, 0x517_0001, 0));
            let base_hue = 0.50;
            let founder_genes = Genes::ancestral_founder(base_hue, &mut frng);
            let founder_clade = clades.register_founder(founder_genes, 0, 0, 0);

            for i in 0..total_entities {
                let mut rng = FastRng::seed_from_u64(mix_seed(seed, i as u64, 0));
                let x = rng.random_range((-world_size * 0.24)..(world_size * 0.24));
                let y = rng.random_range((-world_size * 0.34)..(world_size * 0.34));
                let genes = Genes::ancestral_founder(base_hue, &mut rng);
                let energy_max = genes.max_energy_capacity();
                let energy = energy_max * rng.random_range(0.55..0.92);
                let life = LifeHistory {
                    clade_id: founder_clade,
                    generation: 0,
                    age: rng.random_range(0..180),
                    max_age: genes.expected_lifespan(),
                    offspring_count: 0,
                    kills: 0,
                    birth_age: 24,
                    parent_x: x,
                    parent_y: y,
                    mutant_birth: false,
                };
                world.spawn(creature_bundle_with_life(
                    Position { x, y },
                    energy,
                    energy_max,
                    genes,
                    config.physics.max_entity_radius,
                    config.physics.min_entity_radius,
                    life,
                ));
            }
            return;
        }

        // Standard Reef / ThermalVents: establish 6 crisp founding clades evenly
        // spaced on the colour wheel so lineages read clearly right from tick 0.
        const FOUNDER_COUNT: usize = 6;
        let mut frng = FastRng::seed_from_u64(mix_seed(seed, 0xC1AD_E000, 0));
        let hue_offset = frng.random_range(0.0..1.0);
        let mut founder_ids = [0u32; FOUNDER_COUNT];
        let mut founder_hues = [0.0f32; FOUNDER_COUNT];
        for k in 0..FOUNDER_COUNT {
            let hue = (hue_offset + k as f32 / FOUNDER_COUNT as f32).rem_euclid(1.0);
            let mut fg = Genes::new_random(&mut frng);
            fg.appearance.hue = hue;
            founder_hues[k] = hue;
            founder_ids[k] = clades.register_founder(fg, 0, 0, 0);
        }

        for i in 0..total_entities {
            let mut rng = FastRng::seed_from_u64(mix_seed(seed, i as u64, 0));
            let angle = rng.random_range(0.0..std::f32::consts::TAU);
            let distance = spawn_radius * rng.random::<f32>().sqrt();
            let x = distance * angle.cos();
            let y = distance * angle.sin();

            let clade_slot = i % FOUNDER_COUNT;
            let mut genes = Genes::new_random(&mut rng);
            genes.appearance.hue =
                (founder_hues[clade_slot] + rng.random_range(-0.015..0.015)).rem_euclid(1.0);

            let energy_max = genes.max_energy_capacity();
            let energy = energy_max * rng.random_range(0.50..0.92);
            let life = LifeHistory {
                clade_id: founder_ids[clade_slot],
                generation: 0,
                age: rng.random_range(0..220),
                max_age: genes.expected_lifespan(),
                offspring_count: 0,
                kills: 0,
                birth_age: 24,
                parent_x: x,
                parent_y: y,
                mutant_birth: false,
            };

            world.spawn(creature_bundle_with_life(
                Position { x, y },
                energy,
                energy_max,
                genes,
                config.physics.max_entity_radius,
                config.physics.min_entity_radius,
                life,
            ));
        }
    }

    pub fn famine_scale(&self) -> f32 {
        if self.famine_ticks > 0 {
            0.24
        } else {
            1.0
        }
    }

    pub fn mutation_scale(&self) -> f32 {
        if self.mutagen_ticks > 0 {
            4.5
        } else {
            1.0
        }
    }

    /// Trigger an interactive ecological selection shock:
    /// - `0` = Famine (360-tick nutrient drought)
    /// - `1` = Predator Wave (18 fast apex carnivores invade)
    /// - `2` = Mutagen Pulse (300-tick 4.5× mutation & speciation burst)
    /// - `3` = Nutrient Bloom (refills patches + spawns fresh blooms)
    pub fn trigger_shock(&mut self, kind: u32) {
        match kind {
            0 => {
                self.famine_ticks = 360;
                self.food_field.trigger_famine_depletion();
                self.add_effect(0.0, 0.0, self.world_size * 0.62, 0.0, 52, 2.0, 0.58);
            }
            1 => {
                let mut rng =
                    FastRng::seed_from_u64(mix_seed(self.seed, INVADER_SALT, self.step as u64));
                let invader_hue = 0.985; // vivid crimson apex invader clade
                let sample = Genes::apex_invader(invader_hue, &mut rng);
                let clade_id = self.clades.register_founder(sample, self.step, 1, 0);
                let ring_r = self.world_size * 0.28;
                let cap = (self.config.population.max_population as f32
                    * self.config.population.entity_scale) as usize;
                let room = cap.saturating_sub(self.world.len() as usize);
                let count = 18usize.min(room);
                for i in 0..count {
                    let ang = (i as f32 / count.max(1) as f32) * std::f32::consts::TAU
                        + rng.random_range(-0.15..0.15);
                    let r = ring_r * rng.random_range(0.75..1.15);
                    let x = ang.cos() * r;
                    let y = ang.sin() * r;
                    let genes = Genes::apex_invader(invader_hue, &mut rng);
                    let emax = genes.max_energy_capacity();
                    let life = LifeHistory {
                        clade_id,
                        generation: 1,
                        age: 0,
                        max_age: genes.expected_lifespan(),
                        offspring_count: 0,
                        kills: 0,
                        birth_age: 0,
                        parent_x: x,
                        parent_y: y,
                        mutant_birth: true,
                    };
                    self.world.spawn(creature_bundle_with_life(
                        Position { x, y },
                        emax * 0.85,
                        emax,
                        genes,
                        self.config.physics.max_entity_radius,
                        self.config.physics.min_entity_radius,
                        life,
                    ));
                }
                self.add_effect(0.0, 0.0, self.world_size * 0.55, 0.0, 46, 2.0, 0.02);
            }
            2 => {
                self.mutagen_ticks = 300;
                self.add_effect(0.0, 0.0, self.world_size * 0.60, 0.0, 50, 2.0, 0.78);
            }
            _ => {
                self.famine_ticks = 0;
                self.food_field.bloom_nutrients(self.seed, self.step);
                self.add_effect(0.0, 0.0, self.world_size * 0.48, 0.0, 42, 1.0, 0.42);
            }
        }
    }

    pub fn cull(&mut self, fraction: f32) {
        let frac = fraction.clamp(0.0, 1.0);
        if frac <= 0.0 {
            return;
        }
        let mut rng = FastRng::seed_from_u64(mix_seed(self.seed, CULL_SALT, self.step as u64));
        let doomed: Vec<Entity> = self
            .world
            .query::<Entity>()
            .iter()
            .filter(|_| rng.random::<f32>() < frac)
            .collect();
        for entity in doomed {
            let _ = self.world.despawn(entity);
        }
        self.add_effect(0.0, 0.0, self.world_size * 0.6, 0.0, 45, 2.0, 0.96);
    }

    pub fn bloom(&mut self, count: u32) {
        let cap = (self.config.population.max_population as f32
            * self.config.population.entity_scale) as usize;
        let room = cap.saturating_sub(self.world.len() as usize);
        let n = (count as usize).min(room);
        let spawn_radius = self.world_size * self.config.population.spawn_radius_factor;
        let mut rng_head =
            FastRng::seed_from_u64(mix_seed(self.seed, BLOOM_SALT, self.step as u64));
        let bloom_hue: f32 = rng_head.random_range(0.0..1.0);
        let sample = Genes::new_random(&mut rng_head);
        let clade_id = self.clades.register_founder(sample, self.step, 0, 0);

        for i in 0..n {
            let mut rng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                BLOOM_SALT ^ i as u64,
                self.step as u64,
            ));
            let angle = rng.random_range(0.0..std::f32::consts::TAU);
            let distance = spawn_radius * rng.random::<f32>().sqrt();
            let x = distance * angle.cos();
            let y = distance * angle.sin();
            let mut genes = Genes::new_random(&mut rng);
            genes.appearance.hue = (bloom_hue + rng.random_range(-0.04..0.04)).rem_euclid(1.0);
            let emax = genes.max_energy_capacity();
            let life = LifeHistory {
                clade_id,
                generation: 0,
                age: 0,
                max_age: genes.expected_lifespan(),
                offspring_count: 0,
                kills: 0,
                birth_age: 0,
                parent_x: x,
                parent_y: y,
                mutant_birth: false,
            };
            self.world.spawn(creature_bundle_with_life(
                Position { x, y },
                emax * rng.random_range(0.55..0.90),
                emax,
                genes,
                self.config.physics.max_entity_radius,
                self.config.physics.min_entity_radius,
                life,
            ));
        }
        self.add_effect(0.0, 0.0, self.world_size * 0.16, 0.0, 30, 1.0, 0.42);
    }

    pub fn bloom_at(&mut self, x: f32, y: f32, count: u32) {
        let cap = (self.config.population.max_population as f32
            * self.config.population.entity_scale) as usize;
        let room = cap.saturating_sub(self.world.len() as usize);
        let n = (count as usize).min(room);
        let spread = self.world_size * 0.045;
        let half = self.world_size / 2.0;

        let mut rng_head =
            FastRng::seed_from_u64(mix_seed(self.seed, BLOOM_SALT ^ 0x5EED, self.step as u64));
        let seed_hue: f32 = rng_head.random_range(0.0..1.0);
        let mut founder = Genes::new_random(&mut rng_head);
        founder.appearance.hue = seed_hue;
        let clade_id = self.clades.register_founder(founder, self.step, 0, 0);

        for i in 0..n {
            let mut rng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                BLOOM_SALT ^ (i as u64).wrapping_mul(0x9E37_79B9),
                self.step as u64,
            ));
            let angle = rng.random_range(0.0..std::f32::consts::TAU);
            let distance = spread * rng.random::<f32>().sqrt();
            let px = (x + distance * angle.cos()).clamp(-half, half);
            let py = (y + distance * angle.sin()).clamp(-half, half);
            let mut genes = Genes::new_random(&mut rng);
            genes.appearance.hue = (seed_hue + rng.random_range(-0.02..0.02)).rem_euclid(1.0);
            let emax = genes.max_energy_capacity();
            let life = LifeHistory {
                clade_id,
                generation: 0,
                age: 0,
                max_age: genes.expected_lifespan(),
                offspring_count: 0,
                kills: 0,
                birth_age: 0,
                parent_x: x,
                parent_y: y,
                mutant_birth: false,
            };
            self.world.spawn(creature_bundle_with_life(
                Position { x: px, y: py },
                emax * rng.random_range(0.55..0.92),
                emax,
                genes,
                self.config.physics.max_entity_radius,
                self.config.physics.min_entity_radius,
                life,
            ));
        }
        self.add_effect(x, y, self.world_size * 0.08, 0.0, 26, 1.0, seed_hue);
    }

    pub fn drop_food(&mut self, x: f32, y: f32) {
        self.food_field.drop_food(x, y);
        self.add_effect(x, y, self.world_size * 0.055, 0.0, 20, 1.0, 0.42);
    }

    pub fn set_food_dynamics(&mut self) {
        self.food_field.set_dynamics(
            self.config.food.regen_rate,
            self.config.food.graze_rate,
            self.config.food.graze_floor,
        );
    }

    /// Pick the nearest live organism within `max_radius` world units of `(x, y)`
    /// for inspection and clade highlighting. Returns `true` if one was picked.
    pub fn inspect_at(&mut self, x: f32, y: f32, max_radius: f32) -> bool {
        let mut best: Option<(Entity, u32, f32)> = None;
        let max_d2 = max_radius * max_radius;
        for (entity, pos, size, life) in self
            .world
            .query::<(Entity, &Position, &Size, &LifeHistory)>()
            .iter()
        {
            let dx = pos.x - x;
            let dy = pos.y - y;
            let d2 = dx * dx + dy * dy;
            let hit = (size.radius * 2.2).max(max_radius);
            if d2 <= hit * hit && d2 <= max_d2 * 2.25 && best.map(|b| d2 < b.2).unwrap_or(true) {
                best = Some((entity, life.clade_id, d2));
            }
        }
        if let Some((entity, clade_id, _)) = best {
            self.inspected_entity = Some(entity);
            self.highlighted_clade = Some(clade_id);
            true
        } else {
            false
        }
    }

    pub fn clear_inspection(&mut self) {
        self.inspected_entity = None;
        self.highlighted_clade = None;
    }

    pub fn set_highlighted_clade(&mut self, clade_id: u32) {
        if clade_id == 0 {
            self.highlighted_clade = None;
            self.inspected_entity = None;
        } else {
            self.highlighted_clade = Some(clade_id);
            if let Some(e) = self.inspected_entity {
                let same = self
                    .world
                    .get::<&LifeHistory>(e)
                    .map(|l| l.clade_id == clade_id)
                    .unwrap_or(false);
                if !same {
                    self.inspected_entity = None;
                }
            }
        }
    }

    pub fn highlighted_clade(&self) -> u32 {
        self.highlighted_clade.unwrap_or(0)
    }

    pub fn selected_position(&self) -> Option<(f32, f32)> {
        let entity = self.inspected_entity?;
        self.world.get::<&Position>(entity).ok().map(|p| (p.x, p.y))
    }

    pub fn inspected_snapshot(&self) -> Option<InspectedOrganism> {
        let entity = self.inspected_entity?;
        self.extract_inspected(entity)
    }

    fn extract_inspected(&self, entity: Entity) -> Option<InspectedOrganism> {
        let mut q = self
            .world
            .query_one::<(&Position, &Energy, &Size, &Genes, &LifeHistory)>(entity);
        let (pos, energy, size, genes, life) = q.get().ok()?;
        let pop = self.world.len().max(1) as f32;
        let clade_pop = self.clades.live_count(life.clade_id).max(1);
        let parent_clade = self
            .clades
            .get(life.clade_id)
            .map(|c| c.parent_clade)
            .unwrap_or(0);
        let base = self.clades.baseline();
        let pct = |val: f32, b: f32| {
            if b > 1e-4 {
                ((val - b) / b) * 100.0
            } else {
                0.0
            }
        };
        Some(InspectedOrganism {
            alive: true,
            id: entity.id(),
            clade_id: life.clade_id,
            parent_clade,
            generation: life.generation,
            age: life.age,
            max_age: life.max_age,
            x: pos.x,
            y: pos.y,
            energy: energy.current,
            energy_max: energy.max,
            radius: size.radius,
            hue: genes.appearance.hue,
            speed: genes.speed(),
            sense: genes.sense_radius(),
            size_factor: genes.size_factor(),
            diet: genes.diet(),
            armor: genes.armor(),
            efficiency: genes.energy_efficiency(),
            offspring_investment: genes.offspring_investment(),
            offspring_count: life.offspring_count,
            kills: life.kills,
            clade_pop,
            clade_share: (clade_pop as f32 / pop).clamp(0.0, 1.0),
            speed_delta_pct: pct(genes.speed(), base.speed),
            size_delta_pct: pct(genes.size_factor(), base.size),
            sense_delta_pct: pct(genes.sense_radius(), base.sense),
        })
    }

    pub fn evolution_history_payload(&self) -> EvolutionHistoryPayload {
        self.clades.history_payload()
    }

    pub fn shock_state(&self) -> (u32, u32) {
        (self.famine_ticks, self.mutagen_ticks)
    }

    #[allow(clippy::too_many_arguments)]
    fn add_effect(
        &mut self,
        x: f32,
        y: f32,
        aux_x: f32,
        aux_y: f32,
        max_age: u32,
        kind: f32,
        hue: f32,
    ) {
        if self.effects.len() >= EFFECT_CAP {
            return;
        }
        self.effects.push(Effect {
            x,
            y,
            aux_x,
            aux_y,
            age: 0,
            max_age,
            kind,
            hue,
        });
    }

    fn age_effects(&mut self) {
        for e in &mut self.effects {
            e.age += 1;
        }
        self.effects.retain(|e| e.age < e.max_age);
    }

    pub fn update(&mut self) {
        self.step += 1;
        self.update_simulation();

        #[cfg(not(test))]
        if self.step.is_multiple_of(120) {
            self.log_simulation_metrics();
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    fn log_simulation_metrics(&self) {
        let stats = SimulationStats::from_world(
            &self.world,
            self.config.population.max_population as f32,
            self.config.population.entity_scale,
        );
        println!("{}", stats.format_detailed(self.step));
    }

    fn update_simulation(&mut self) {
        self.store_previous_positions();

        let famine_scale = self.famine_scale();
        if self.famine_ticks > 0 {
            self.famine_ticks -= 1;
        }
        if self.mutagen_ticks > 0 {
            self.mutagen_ticks -= 1;
        }

        self.food_field.update(self.seed, self.step, famine_scale);

        let density = self.calculate_population_density();
        let rate = self
            .config
            .reproduction
            .crowding_pressure_rate
            .clamp(0.0, 1.0);
        self.crowding_pressure += (density - self.crowding_pressure) * rate;
        self.rebuild_spatial_grid();
        let updates = self.process_entities_parallel(famine_scale);
        self.apply_entity_updates(updates);
        self.age_effects();

        // Clear inspected entity if it died (keeping clade highlight intact so
        // the user still sees its surviving descendants!).
        if let Some(e) = self.inspected_entity {
            if !self.world.contains(e) {
                self.inspected_entity = None;
            }
        }

        if self.step.is_multiple_of(HISTORY_STRIDE) {
            self.clades.record_snapshot(&self.world, self.step);
        }
    }

    fn initial_density(config: &SimulationConfig) -> f32 {
        let initial = config.population.initial_entities as f32 * config.population.entity_scale;
        let cap = config.population.max_population as f32 * config.population.entity_scale;
        if cap > 0.0 {
            initial / cap
        } else {
            0.0
        }
    }

    fn store_previous_positions(&mut self) {
        for (entity, pos) in self.world.query::<(Entity, &Position)>().iter() {
            let idx = entity.id() as usize;
            if idx >= self.previous_positions.len() {
                self.previous_positions.resize(idx + 1, (0, 0.0, 0.0));
            }
            self.previous_positions[idx] = (entity.to_bits().get(), pos.x, pos.y);
        }
    }

    pub fn rebuild_spatial_grid(&mut self) {
        self.neighbor_cache.clear();

        for (entity, pos, genes, energy, size, velocity, life) in self
            .world
            .query::<(
                Entity,
                &Position,
                &Genes,
                &Energy,
                &Size,
                &Velocity,
                &LifeHistory,
            )>()
            .iter()
        {
            self.neighbor_cache
                .push(entity, pos, genes, energy, size, velocity, life);
        }

        self.grid
            .rebuild(&self.neighbor_cache.pos_x, &self.neighbor_cache.pos_y);
    }

    fn process_entities_parallel(&self, famine_scale: f32) -> Vec<EntityUpdate> {
        let population_density = self.calculate_population_density();
        let crowding_pressure = self.crowding_pressure;
        let count = self.neighbor_cache.len();
        const CHUNK: usize = 64;

        if count <= CHUNK * 2 {
            let mut scored = Vec::with_capacity(64);
            let mut nearby = Vec::with_capacity(20);
            return (0..count)
                .filter_map(|slot| {
                    self.process_cached_slot(
                        slot,
                        population_density,
                        crowding_pressure,
                        famine_scale,
                        &mut scored,
                        &mut nearby,
                    )
                })
                .collect();
        }

        let chunks: Vec<Vec<EntityUpdate>> = self
            .neighbor_cache
            .entities
            .par_chunks(CHUNK)
            .enumerate()
            .map(|(chunk_idx, chunk)| {
                let start = chunk_idx * CHUNK;
                let mut scored = Vec::with_capacity(64);
                let mut nearby = Vec::with_capacity(20);
                let mut out = Vec::with_capacity(chunk.len());
                for slot in start..start + chunk.len() {
                    if let Some(u) = self.process_cached_slot(
                        slot,
                        population_density,
                        crowding_pressure,
                        famine_scale,
                        &mut scored,
                        &mut nearby,
                    ) {
                        out.push(u);
                    }
                }
                out
            })
            .collect();

        let total: usize = chunks.iter().map(Vec::len).sum();
        let mut updates = Vec::with_capacity(total);
        for chunk in chunks {
            updates.extend(chunk);
        }
        updates
    }

    fn process_cached_slot(
        &self,
        slot: usize,
        population_density: f32,
        crowding_pressure: f32,
        famine_scale: f32,
        scored_scratch: &mut Vec<(f32, u64, NeighborId)>,
        nearby_scratch: &mut Vec<NeighborId>,
    ) -> Option<EntityUpdate> {
        let cache = &self.neighbor_cache;
        let energy_current = cache.energy_current[slot];
        if energy_current <= 0.0 {
            return None;
        }

        let entity = cache.entities[slot];
        let pos = Position {
            x: cache.pos_x[slot],
            y: cache.pos_y[slot],
        };
        let energy = Energy {
            current: energy_current,
            max: cache.energy_max[slot],
        };
        let size = Size {
            radius: cache.size_radius[slot],
        };
        let velocity = Velocity {
            x: cache.vel_x[slot],
            y: cache.vel_y[slot],
        };
        let genes = &cache.genes[slot];
        let age = cache.age[slot];
        let max_age = cache.max_age[slot];
        let clade_id = cache.clade_id[slot];

        self.collect_nearby_entities_into(&pos, genes, scored_scratch, nearby_scratch);

        Some(self.process_entity(ProcessEntityParams {
            entity,
            pos: &pos,
            energy: &energy,
            size: &size,
            genes,
            velocity: &velocity,
            age,
            max_age,
            clade_id,
            nearby_entities: nearby_scratch,
            population_density,
            crowding_pressure,
            famine_scale,
        }))
    }

    fn process_entity(&self, params: ProcessEntityParams) -> EntityUpdate {
        let ProcessEntityParams {
            entity,
            pos,
            energy,
            size,
            genes,
            velocity,
            age,
            max_age,
            clade_id,
            nearby_entities,
            population_density,
            crowding_pressure,
            famine_scale,
        } = params;

        let flow_phase = ((self.seed & 0xFFFF) as f32 * 0.001) + self.step as f32 * 0.0035;
        let mut ctx = EntityContext {
            genes,
            pos,
            size,
            nearby_entities,
            cache: &self.neighbor_cache,
            particle_matrix: &self.particle_matrix,
            food_field: &self.food_field,
            config: &self.config,
            world_size: self.world_size,
            flow_phase,
            population_density,
            crowding_pressure,
            energy_max: energy.max,
            age,
            max_age,
            clade_id,
            famine_scale,
            new_pos: pos.clone(),
            new_velocity: velocity.clone(),
            new_energy: energy.current,
            grazed: 0.0,
            should_reproduce: false,
            eaten_entity: None,
            rng: FastRng::seed_from_u64(mix_seed(
                self.seed,
                entity.to_bits().get(),
                self.step as u64,
            )),
        };

        self.movement_system.run(&mut ctx);
        self.interaction_system.run(&mut ctx);
        self.energy_system.run(&mut ctx);
        self.reproduction_system.run(&mut ctx);

        let new_size_radius =
            self.energy_system
                .calculate_new_size(ctx.new_energy, genes, &self.config);

        EntityUpdate {
            entity,
            pos: ctx.new_pos,
            energy: Energy {
                current: ctx.new_energy,
                max: energy.max,
            },
            size: Size {
                radius: new_size_radius,
            },
            velocity: ctx.new_velocity,
            grazed: ctx.grazed,
            should_reproduce: ctx.should_reproduce,
            eaten_entity: ctx.eaten_entity,
        }
    }

    pub fn collect_nearby_entities_into(
        &self,
        pos: &Position,
        genes: &Genes,
        scored: &mut Vec<(f32, u64, NeighborId)>,
        out: &mut Vec<NeighborId>,
    ) {
        let radius = genes.sense_radius();
        self.grid.collect_nearby_candidates(
            pos.x,
            pos.y,
            radius,
            &self.neighbor_cache.entity_bits,
            scored,
        );

        let cmp = |a: &(f32, u64, NeighborId), b: &(f32, u64, NeighborId)| {
            a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1))
        };
        if scored.len() > 20 {
            scored.select_nth_unstable_by(19, cmp);
            scored.truncate(20);
        }
        scored.sort_unstable_by(cmp);
        out.clear();
        out.extend(scored.iter().map(|&(_, _, id)| id));
    }

    pub fn get_nearby_entities_for_entity(&self, pos: &Position, genes: &Genes) -> Vec<NeighborId> {
        let mut scored = Vec::with_capacity(64);
        let mut out = Vec::with_capacity(20);
        self.collect_nearby_entities_into(pos, genes, &mut scored, &mut out);
        out
    }

    pub fn calculate_population_density(&self) -> f32 {
        self.world.len() as f32
            / (self.config.population.max_population as f32 * self.config.population.entity_scale)
    }

    fn apply_entity_updates(&mut self, mut updates: Vec<EntityUpdate>) {
        let max_population = (self.config.population.max_population as f32
            * self.config.population.entity_scale) as usize;
        let baseline = self.world.len() as usize;

        updates.sort_by_key(|u| u.entity.to_bits());

        let mut eaten: Vec<Entity> = updates.iter().filter_map(|u| u.eaten_entity).collect();
        eaten.sort_unstable_by_key(|e| e.to_bits());
        eaten.dedup();
        let is_eaten = |entity: Entity| {
            eaten
                .binary_search_by_key(&entity.to_bits(), |e| e.to_bits())
                .is_ok()
        };

        let mut dead: Vec<Entity> = Vec::new();
        let mut offspring = Vec::new();
        let mut birth_tethers: Vec<(f32, f32, f32, f32, f32, bool)> = Vec::new();
        let mut pred_events: Vec<(f32, f32, f32)> = Vec::new();
        let mutation_scale = self.mutation_scale();

        for update in &updates {
            if update.energy.current <= 0.0 {
                dead.push(update.entity);
            } else if update.should_reproduce
                && !is_eaten(update.entity)
                && baseline + offspring.len() < max_population
            {
                let parent_data = {
                    let mut q = self
                        .world
                        .query_one::<(&Genes, &LifeHistory)>(update.entity);
                    q.get()
                        .ok()
                        .map(|(g, l)| (g.clone(), l.clade_id, l.generation))
                };
                if let Some((parent_genes, parent_clade, parent_gen)) = parent_data {
                    let mut rng = FastRng::seed_from_u64(mix_seed(
                        self.seed ^ OFFSPRING_SALT,
                        update.entity.to_bits().get(),
                        self.step as u64,
                    ));
                    let mut child_genes = parent_genes.mutate_with_scale(&mut rng, mutation_scale);
                    let child_gen = parent_gen + 1;
                    let (child_clade, did_speciate) = self.clades.maybe_branch(
                        parent_clade,
                        &mut child_genes,
                        self.step,
                        child_gen,
                        mutation_scale,
                        &mut rng,
                    );
                    let child_hue = child_genes.appearance.hue;
                    let child_life = LifeHistory {
                        clade_id: child_clade,
                        generation: child_gen,
                        age: 0,
                        max_age: child_genes.expected_lifespan(),
                        offspring_count: 0,
                        kills: 0,
                        birth_age: 0,
                        parent_x: update.pos.x,
                        parent_y: update.pos.y,
                        mutant_birth: did_speciate,
                    };
                    let bundle = self.reproduction_system.create_offspring_with_life(
                        &parent_genes,
                        &update.pos,
                        update.size.radius,
                        child_genes,
                        child_life,
                        &self.config,
                        &mut rng,
                    );
                    let child_pos = &bundle.0;
                    if birth_tethers.len() < 18 || did_speciate {
                        birth_tethers.push((
                            update.pos.x,
                            update.pos.y,
                            child_pos.x,
                            child_pos.y,
                            child_hue,
                            did_speciate,
                        ));
                    }
                    offspring.push(bundle);
                }
            }
        }

        // Apply each survivor's state in place, incrementing age, kills, and offspring counts.
        for update in &updates {
            if update.energy.current <= 0.0 || is_eaten(update.entity) {
                continue;
            }
            if let Ok((pos, velocity, energy, size, genes, life)) =
                self.world.query_one_mut::<(
                    &mut Position,
                    &mut Velocity,
                    &mut Energy,
                    &mut Size,
                    &Genes,
                    &mut LifeHistory,
                )>(update.entity)
            {
                pos.clone_from(&update.pos);
                velocity.clone_from(&update.velocity);
                energy.clone_from(&update.energy);
                size.clone_from(&update.size);
                life.age = life.age.saturating_add(1);
                life.birth_age = life.birth_age.saturating_add(1).min(30);
                if update.should_reproduce {
                    life.offspring_count = life.offspring_count.saturating_add(1);
                }
                if update.eaten_entity.is_some() {
                    life.kills = life.kills.saturating_add(1);
                    if pred_events.len() < 10 {
                        pred_events.push((update.pos.x, update.pos.y, genes.appearance.hue));
                    }
                }
            }
        }

        for update in &updates {
            if update.grazed > 0.0 && update.energy.current > 0.0 && !is_eaten(update.entity) {
                self.food_field
                    .graze(update.pos.x, update.pos.y, update.grazed);
            }
        }

        // Recycle biomass from fallen creatures into scavenging carrion wisps.
        let mut carrion_spawned = 0u32;
        for update in &updates {
            let died = update.energy.current <= 0.0 || is_eaten(update.entity);
            if died && update.size.radius >= 2.8 {
                let richness = (update.size.radius / 5.0).clamp(0.45, 1.35);
                self.food_field
                    .drop_carrion(update.pos.x, update.pos.y, richness);
                carrion_spawned += 1;
                if carrion_spawned >= 2 {
                    break;
                }
            }
        }

        for entity in dead {
            let _ = self.world.despawn(entity);
        }
        for entity in eaten {
            let _ = self.world.despawn(entity);
        }
        for bundle in offspring {
            self.world.spawn(bundle);
        }

        // Emit crisp predation strike ripples.
        for (px, py, hue) in pred_events {
            self.add_effect(px, py, self.world_size * 0.015, 0.0, 16, 0.0, hue);
        }

        // Emit mitotic division fission tethers + silver-gold mutation glints.
        for (px, py, cx, cy, hue, did_speciate) in birth_tethers {
            self.add_effect(px, py, cx, cy, 18, 4.0, hue);
            if did_speciate {
                self.add_effect(cx, cy, self.world_size * 0.024, 0.0, 28, 3.0, hue);
            }
        }
    }

    /// Packed 16-float render structs feeding the WebGPU instanced pipeline.
    pub fn get_entities(&self) -> Vec<RenderEntity> {
        let inspected_bits = self.inspected_entity.map(|e| e.to_bits().get());
        let highlight_clade = self.highlighted_clade;

        self.world
            .query::<(
                Entity,
                &Position,
                &Size,
                &Color,
                &Energy,
                &Genes,
                &LifeHistory,
            )>()
            .iter()
            .par_bridge()
            .map(|(entity, pos, size, color, energy, genes, life)| {
                let (prev_x, prev_y) = self
                    .previous_positions
                    .get(entity.id() as usize)
                    .filter(|&&(bits, _, _)| bits == entity.to_bits().get())
                    .map(|&(_, x, y)| (x, y))
                    .unwrap_or((pos.x, pos.y));
                let health = if energy.max > 0.0 {
                    (energy.current / energy.max).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let speed_norm = ((genes.speed() - 0.25) / 6.25).clamp(0.0, 1.0);
                let sense_norm = ((genes.sense_radius() - 10.0) / 170.0).clamp(0.0, 1.0);
                let birth_progress = (life.birth_age as f32 / BIRTH_ANIM_TICKS).clamp(0.0, 1.0);

                let highlight = if Some(entity.to_bits().get()) == inspected_bits {
                    1.0
                } else if let Some(cid) = highlight_clade {
                    if life.clade_id == cid {
                        0.5
                    } else {
                        -0.5
                    }
                } else {
                    0.0
                };

                RenderEntity {
                    prev_x,
                    prev_y,
                    x: pos.x,
                    y: pos.y,
                    radius: size.radius,
                    r: color.r,
                    g: color.g,
                    b: color.b,
                    health,
                    diet: genes.diet(),
                    speed_norm,
                    sense_norm,
                    armor: genes.armor(),
                    social: genes.behavior.social_tendency,
                    birth_progress,
                    highlight,
                }
            })
            .collect()
    }

    /// Food patches: `(x, y, radius, intensity_fraction, visual_kind)` per patch.
    pub fn get_food_patches(&self) -> Vec<(f32, f32, f32, f32, f32)> {
        self.food_field
            .patches()
            .iter()
            .map(|p| {
                let raw = if p.capacity > 0.0 {
                    (p.intensity / p.capacity).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let frac = if p.is_carrion() { raw * 0.65 } else { raw };
                (p.x, p.y, p.radius, frac, p.visual_kind())
            })
            .collect()
    }

    /// Transient visual effects:
    /// `(x, y, aux_x, aux_y, life, life_step, kind, hue)`.
    pub fn get_effects(&self) -> Vec<EffectRenderTuple> {
        self.effects
            .iter()
            .map(|e| {
                let (life, step) = if e.max_age > 0 {
                    (e.age as f32 / e.max_age as f32, 1.0 / e.max_age as f32)
                } else {
                    (1.0, 0.0)
                };
                (e.x, e.y, e.aux_x, e.aux_y, life, step, e.kind, e.hue)
            })
            .collect()
    }

    pub fn view_focus(&self) -> (f32, f32, f32) {
        let positions: Vec<(f32, f32)> = self
            .world
            .query::<&Position>()
            .iter()
            .map(|p| (p.x, p.y))
            .collect();
        let n = positions.len();
        if n == 0 {
            return (0.0, 0.0, self.world_size * 0.25);
        }
        let inv = 1.0 / n as f32;
        let (sx, sy) = positions
            .iter()
            .fold((0.0f32, 0.0f32), |(ax, ay), &(x, y)| (ax + x, ay + y));
        let (cx, cy) = (sx * inv, sy * inv);
        let var = positions
            .iter()
            .fold(0.0f32, |a, &(x, y)| a + (x - cx).powi(2) + (y - cy).powi(2))
            * inv;
        let radius = (var.sqrt() * 2.3).clamp(self.world_size * 0.08, self.world_size * 0.5);
        (cx, cy, radius)
    }

    pub fn hotspot_focus(&self, selector: u32) -> (f32, f32, f32) {
        let mut spots: Vec<(f32, f32, f32)> = Vec::with_capacity(12);

        for (cx, cy, _) in self.grid.densest_cells(4) {
            spots.push((cx, cy, self.world_size * 0.16));
        }

        // Speciation glints & recent hunts are prime documentary moments!
        for e in self
            .effects
            .iter()
            .rev()
            .filter(|e| e.kind < 0.5 || (e.kind > 2.5 && e.kind < 3.5))
            .take(3)
        {
            spots.push((e.x, e.y, self.world_size * 0.13));
        }

        let mut rich: Vec<_> = self
            .food_field
            .patches()
            .iter()
            .filter(|p| p.capacity > 0.0 && p.intensity / p.capacity > 0.45)
            .collect();
        rich.sort_by(|a, b| b.intensity.total_cmp(&a.intensity));
        for p in rich.into_iter().take(2) {
            spots.push((p.x, p.y, (p.radius * 1.6).max(self.world_size * 0.14)));
        }

        if spots.is_empty() {
            return self.view_focus();
        }
        spots[(selector as usize) % spots.len()]
    }

    /// Rich audio feature vector:
    /// `[0:pop, 1:health, 2..8:hue_bins, 8:activity, 9:predation, 10:diversity,
    ///   11:crowding, 12:mean_speed_norm, 13:mean_size_norm, 14:mean_diet,
    ///   15:speciation_hue_or_neg1]`.
    pub fn audio_features(&mut self) -> Vec<f32> {
        let mut pop = 0.0f32;
        let mut health_sum = 0.0f32;
        let mut speed_sum = 0.0f32;
        let mut gene_speed_sum = 0.0f32;
        let mut gene_size_sum = 0.0f32;
        let mut diet_sum = 0.0f32;
        let mut bins = [0.0f32; 6];
        for (energy, genes, vel) in self.world.query::<(&Energy, &Genes, &Velocity)>().iter() {
            pop += 1.0;
            if energy.max > 0.0 {
                health_sum += (energy.current / energy.max).clamp(0.0, 1.0);
            }
            speed_sum += (vel.x * vel.x + vel.y * vel.y).sqrt();
            gene_speed_sum += ((genes.speed() - 0.25) / 6.25).clamp(0.0, 1.0);
            gene_size_sum += ((genes.size_factor() - 0.25) / 2.95).clamp(0.0, 1.0);
            diet_sum += genes.diet();
            let bin = ((genes.appearance.hue * 6.0).floor() as usize).min(5);
            bins[bin] += 1.0;
        }
        let inv = if pop > 0.0 { 1.0 / pop } else { 0.0 };
        let max_v = self.config.physics.max_velocity.max(1.0);
        let activity = (speed_sum * inv / (max_v * 0.65)).clamp(0.0, 1.0);

        let mut entropy = 0.0f32;
        for b in &bins {
            let p = *b * inv;
            if p > 1e-6 {
                entropy -= p * p.ln();
            }
        }
        let diversity = (entropy / 6.0f32.ln()).clamp(0.0, 1.0);

        let kill_flashes = self.effects.iter().filter(|e| e.kind < 0.5).count() as f32;
        let predation = (kill_flashes / 8.0).clamp(0.0, 1.0);
        let speciation_hue = self.clades.take_speciation_hue().unwrap_or(-1.0);

        let mut out = Vec::with_capacity(16);
        out.push(pop);
        out.push(health_sum * inv);
        out.extend(bins.iter().map(|b| b * inv));
        out.push(activity);
        out.push(predation);
        out.push(diversity);
        out.push(self.crowding_pressure.clamp(0.0, 1.0));
        out.push(gene_speed_sum * inv);
        out.push(gene_size_sum * inv);
        out.push(diet_sum * inv);
        out.push(speciation_hue);
        out
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_size(&self) -> f32 {
        self.world_size
    }

    pub fn step(&self) -> u32 {
        self.step
    }

    pub fn config(&self) -> &SimulationConfig {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut SimulationConfig {
        &mut self.config
    }

    pub fn neighbor_cache(&self) -> &NeighborCache {
        &self.neighbor_cache
    }

    pub fn particle_matrix(&self) -> &[[f32; 6]; 6] {
        &self.particle_matrix
    }

    pub fn food_field(&self) -> &FoodField {
        &self.food_field
    }

    pub fn crowding_pressure(&self) -> f32 {
        self.crowding_pressure
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn clades(&self) -> &CladeRegistry {
        &self.clades
    }
}

#[cfg(test)]
mod tests;
