//! Deterministic Evo-Devo + Neuroevolution simulation engine.
//!
//! Every organism is a real 2D rigid body composed of bilaterally developed
//! physical cells (`Core`, `Photo`, `Flagellum`, `Eye`, `Jaw`, `Armor`), driven
//! exclusively by an evolvable continuous-time recurrent neural network
//! (`BrainState` + `BrainGenome`) with zero hardcoded steering or AI rules.

pub mod clades;
pub mod rng;

use crate::brain::{BrainSnapshot, BrainState};
use crate::config::{HabitatMode, SimulationConfig};
use crate::genes::{CellType, ExpressedBody, Genome};
use crate::habitat::Habitat;
use clades::{classify_role, CladeRegistry, EvolutionPayload, FossilCell, OrganismSample};
use rand::{Rng, SeedableRng};
use rayon::prelude::*;
use serde::Serialize;
use std::f32::consts::{PI, TAU};

pub use rng::FastRng;
use rng::{mix_seed, BLOOM_SALT, CULL_SALT, DEFAULT_SEED, OFFSPRING_SALT};

const HISTORY_STRIDE: u32 = 24;
const EFFECT_CAP: usize = 360;
const BIRTH_ANIM_TICKS: f32 = 26.0;
const ANCESTOR_SALT: u64 = 0xA4CE_5704_0000_0001;

/// Packed per-cell GPU render payload (16 floats = 64 bytes).
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct RenderCell {
    pub prev_x: f32,
    pub prev_y: f32,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub cell_type: f32,
    pub world_angle: f32,
    pub health: f32,
    pub neural_activity: f32,
    pub phase_drive: f32,
    pub birth_progress: f32,
    pub highlight: f32,
    pub ancestor_flag: f32,
}

/// Packed inter-cellular cytoplasmic bridge (8 floats = 32 bytes).
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct RenderBond {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub width_highlight: f32,
}

/// Packed basalt reef rock outcrop (4 floats = 16 bytes).
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct RenderRock {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub seed: f32,
}

/// Packed drifting organic nutrient droplet (4 floats = 16 bytes).
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct RenderNutrient {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    /// `floor(kind_energy) = kind (0=plankton, 1=mineral, 2=carrion)`, `fract = intensity (0.05..0.99)`.
    pub kind_energy: f32,
}

/// Packed transient effect tuple:
/// `(x, y, aux_x, aux_y, life, life_step, kind, hue)`.
/// - `kind = 0.0`: cytoplasmic puncture micro-spray (vesicles + dispersing mist, `aux_x` = radius, `aux_y` = impact angle)
/// - `kind = 1.0`: organic nutrient dispersal plume
/// - `kind = 2.0`: ecological selection wave
/// - `kind = 3.0`: speciation / structural breakthrough radiance
/// - `kind = 4.0`: mitotic division tether from `(x, y)` to `(aux_x, aux_y)`
/// - `kind = 5.0`: chitin armor crystalline deflection crescent (`aux_x` = radius, `aux_y` = contact angle)
/// - `kind = 6.0`: cytoplasmic feeding siphon strand pulled from prey `(x, y)` into predator jaw `(aux_x, aux_y)`
/// - `kind = 7.0`: full cellular lysis & membrane rupture burst on kill (`aux_x` = radius, `aux_y` = seed angle)
pub type EffectRenderTuple = (f32, f32, f32, f32, f32, f32, f32, f32);

#[derive(Clone)]
struct Effect {
    x: f32,
    y: f32,
    aux_x: f32,
    aux_y: f32,
    age: u32,
    max_age: u32,
    kind: f32,
    hue: f32,
}

/// Detailed snapshot of the currently selected organism for the Microscope
/// Specimen Inspector (magnified multi-cell anatomy + live firing brain!).
#[derive(Debug, Clone, Serialize)]
pub struct InspectedSpecimen {
    pub alive: bool,
    pub id: u32,
    pub clade_id: u32,
    pub parent_clade: u32,
    pub generation: u32,
    pub role: String,
    pub age: u32,
    pub max_age: u32,
    pub x: f32,
    pub y: f32,
    pub heading: f32,
    pub energy: f32,
    pub max_energy: f32,
    pub hue: f32,
    pub cell_count: u8,
    pub photo_count: u8,
    pub flagellum_count: u8,
    pub eye_count: u8,
    pub jaw_count: u8,
    pub armor_count: u8,
    pub sense_range: f32,
    pub offspring_count: u16,
    pub kills: u16,
    pub clade_pop: u32,
    pub clade_share: f32,
    pub is_ancestor: bool,
    pub bounding_radius: f32,
    pub cells: Vec<FossilCell>,
    pub bonds: Vec<(u8, u8)>,
    pub brain: BrainSnapshot,
}

/// One live, physically simulated multi-cell organism.
#[derive(Clone)]
pub struct Organism {
    pub id: u32,
    pub clade_id: u32,
    pub parent_clade: u32,
    pub generation: u32,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub heading: f32,
    pub prev_heading: f32,
    pub vx: f32,
    pub vy: f32,
    pub omega: f32,
    pub energy: f32,
    pub age: u32,
    pub max_age: u32,
    pub birth_age: u32,
    pub repro_cooldown: u32,
    pub offspring_count: u16,
    pub kills: u16,
    /// Decaying mandible-snap & digestion glow timer (`0..1`) triggered on jaw strike.
    pub bite_flash: f32,
    /// Decaying cellular trauma shudder (`0..1`) triggered when bitten.
    pub hurt_flash: f32,
    pub genome: Genome,
    pub body: ExpressedBody,
    pub brain: BrainState,
    /// Cached world-space cell positions `(cx, cy, radius, world_angle)` for fast collisions & render.
    pub world_cells: Vec<(f32, f32, f32, f32)>,
    /// Previous tick world-space cell positions `(px, py)` for crisp GPU motion interpolation & wakes.
    pub prev_world_cells: Vec<(f32, f32)>,
}

impl Organism {
    #[allow(clippy::too_many_arguments)]
    fn spawn(
        id: u32,
        clade_id: u32,
        parent_clade: u32,
        generation: u32,
        x: f32,
        y: f32,
        heading: f32,
        energy_frac: f32,
        genome: Genome,
        phase: f32,
        initial_birth_age: u32,
    ) -> Self {
        let body = genome.body.express();
        let energy = (body.max_energy * energy_frac).clamp(18.0, body.max_energy);
        // Lifespan scales with mass & structural complexity (K-selected big bodies live longer).
        let max_age = (580.0 + body.cells.len() as f32 * 65.0 + body.armor_count as f32 * 95.0)
            .clamp(540.0, 1750.0) as u32;
        let mut org = Self {
            id,
            clade_id,
            parent_clade,
            generation,
            x,
            y,
            prev_x: x,
            prev_y: y,
            heading,
            prev_heading: heading,
            vx: 0.0,
            vy: 0.0,
            omega: 0.0,
            energy,
            age: 0,
            max_age,
            birth_age: initial_birth_age,
            repro_cooldown: 36,
            offspring_count: 0,
            kills: 0,
            bite_flash: 0.0,
            hurt_flash: 0.0,
            genome,
            body,
            brain: BrainState::new_with_phase(phase),
            world_cells: Vec::new(),
            prev_world_cells: Vec::new(),
        };
        org.sync_world_cells(true);
        org
    }

    fn sync_world_cells(&mut self, reset_prev: bool) {
        let ch = self.heading.cos();
        let sh = self.heading.sin();
        if reset_prev || self.prev_world_cells.len() != self.body.cells.len() {
            self.prev_world_cells.clear();
            self.world_cells.clear();
            for c in &self.body.cells {
                let wx = self.x + c.lx * ch - c.ly * sh;
                let wy = self.y + c.lx * sh + c.ly * ch;
                let wa = self.heading + c.local_angle;
                self.world_cells.push((wx, wy, c.radius, wa));
                self.prev_world_cells.push((wx, wy));
            }
        } else {
            for (idx, c) in self.body.cells.iter().enumerate() {
                let (old_x, old_y, _, _) = self.world_cells[idx];
                self.prev_world_cells[idx] = (old_x, old_y);
                let wx = self.x + c.lx * ch - c.ly * sh;
                let wy = self.y + c.lx * sh + c.ly * ch;
                let wa = self.heading + c.local_angle;
                self.world_cells[idx] = (wx, wy, c.radius, wa);
            }
        }
    }
}

/// Read-only per-organism spatial summary for parallel sensing & brain compute.
struct OrgSenseProxy {
    id: u32,
    clade_id: u32,
    x: f32,
    y: f32,
    mass: f32,
    has_jaw: bool,
}

/// Per-organism result computed in parallel via Rayon and applied deterministically.
struct ParallelEval {
    next_brain: BrainState,
    fx: f32,
    fy: f32,
    torque: f32,
    energy_delta: f32,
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
    effects: Vec<Effect>,
    /// Preserved original Gen-0 ancestral genome for "Drop Gen 0 Ancestors".
    founder_genome: Genome,
    founder_clade_id: u32,

    // Active ecological selection shocks (remaining ticks)
    solar_dim_ticks: u32,
    mutagen_ticks: u32,

    // Interactive inspection & clade highlighting
    inspected_id: Option<u32>,
    highlighted_clade: Option<u32>,

    // Audio event telemetry accumulated between audio polls
    recent_bites: u32,
    recent_divisions: u32,
    recent_event_pan: f32,
}

impl Simulation {
    pub fn new(world_size: f32) -> Self {
        Self::new_with_config_seeded(world_size, SimulationConfig::default(), DEFAULT_SEED)
    }

    pub fn new_with_config(world_size: f32, config: SimulationConfig) -> Self {
        Self::new_with_config_seeded(world_size, config, DEFAULT_SEED)
    }

    pub fn new_with_config_seeded(world_size: f32, config: SimulationConfig, seed: u64) -> Self {
        let mut rng = FastRng::seed_from_u64(mix_seed(seed, 0xE70_0001, 0));
        let habitat = Habitat::new(world_size, config.habitat, &mut rng);
        let mut clades = CladeRegistry::new();

        // Single or paired primitive Gen-0 founders — genuinely simple 2-3 cell
        // organisms with unscripted random neural weights!
        let pure_soup = matches!(config.habitat, HabitatMode::PrimordialSoup);
        let base_hue = match config.habitat {
            HabitatMode::TidalPool => 0.48,
            HabitatMode::AbyssalGradient => 0.50,
            HabitatMode::OpenPelagic => 0.54,
            HabitatMode::PrimordialSoup => 0.45,
        };
        let founder_genome = Genome::primitive_founder(base_hue, pure_soup, &mut rng);
        let founder_clade_id = clades.register_founder(founder_genome.clone(), 0, 0, 0);

        // In TidalPool and OpenPelagic we seed 3 subtly distinct primitive starter
        // lineages (all still 3-cell blind wobblers!) so colour diversity blossoms fast;
        // AbyssalGradient and PrimordialSoup start strictly from 1 common ancestor!
        let starter_clades: Vec<(u32, f32)> = match config.habitat {
            HabitatMode::AbyssalGradient | HabitatMode::PrimordialSoup => {
                vec![(founder_clade_id, base_hue)]
            }
            HabitatMode::TidalPool | HabitatMode::OpenPelagic => {
                let h2 = (base_hue + 0.30).rem_euclid(1.0);
                let h3 = (base_hue + 0.62).rem_euclid(1.0);
                let g2 = Genome::primitive_founder(h2, false, &mut rng);
                let g3 = Genome::primitive_founder(h3, false, &mut rng);
                let c2 = clades.register_founder(g2, 0, 0, 0);
                let c3 = clades.register_founder(g3, 0, 0, 0);
                vec![(founder_clade_id, base_hue), (c2, h2), (c3, h3)]
            }
        };

        let half = world_size * 0.44;
        let mut organisms = Vec::with_capacity(config.max_population);
        let mut next_org_id = 1u32;

        for i in 0..config.initial_organisms {
            let mut orng = FastRng::seed_from_u64(mix_seed(seed, i as u64 + 100, 0));
            let (cid, chue) = starter_clades[i % starter_clades.len()];
            let mut genome = Genome::primitive_founder(
                (chue + orng.random_range(-0.015..0.015)).rem_euclid(1.0),
                pure_soup,
                &mut orng,
            );
            // Preserve the exact canonical founder genome for entity 0.
            if i == 0 {
                genome = founder_genome.clone();
            }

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
            organisms.push(org);
            next_org_id += 1;
        }

        let mut sim = Self {
            organisms,
            habitat,
            clades,
            config,
            seed,
            step: 0,
            next_org_id,
            effects: Vec::with_capacity(EFFECT_CAP),
            founder_genome,
            founder_clade_id,
            solar_dim_ticks: 0,
            mutagen_ticks: 0,
            inspected_id: None,
            highlighted_clade: None,
            recent_bites: 0,
            recent_divisions: 0,
            recent_event_pan: 0.0,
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

    pub fn solar_scale(&self) -> f32 {
        let shock = if self.solar_dim_ticks > 0 { 0.22 } else { 1.0 };
        (self.config.sunlight * shock).clamp(0.0, 3.0)
    }

    pub fn effective_mutation_scale(&self) -> f32 {
        let shock = if self.mutagen_ticks > 0 { 3.2 } else { 1.0 };
        (self.config.mutation_scale * shock).clamp(0.1, 4.5)
    }

    pub fn shock_state(&self) -> (u32, u32) {
        (self.solar_dim_ticks, self.mutagen_ticks)
    }

    /// Advance the simulation by one deterministic physics & evolution tick.
    pub fn update(&mut self) {
        self.step += 1;
        let flow_phase = self.step as f32 * 0.0085;
        let solar_scale = self.solar_scale();
        let half = self.habitat.world_size * 0.5;

        if self.solar_dim_ticks > 0 {
            self.solar_dim_ticks -= 1;
        }
        if self.mutagen_ticks > 0 {
            self.mutagen_ticks -= 1;
        }

        // 1. Update drifting organic nutrients & hydrothermal vents.
        let mut tick_rng =
            FastRng::seed_from_u64(mix_seed(self.seed, 0x4072_1E47, self.step as u64));
        self.habitat.update(
            flow_phase,
            solar_scale,
            self.config.nutrients,
            self.config.current_strength,
            &mut tick_rng,
        );

        // 2. Snapshot read-only organism summaries for parallel Rayon sensing & CTRNN step.
        let proxies: Vec<OrgSenseProxy> = self
            .organisms
            .iter()
            .map(|o| OrgSenseProxy {
                id: o.id,
                clade_id: o.clade_id,
                x: o.x,
                y: o.y,
                mass: o.body.total_mass,
                has_jaw: o.body.jaw_count > 0,
            })
            .collect();

        let habitat = &self.habitat;
        let config = &self.config;
        let pop_density =
            (self.organisms.len() as f32 / config.max_population.max(1) as f32).clamp(0.0, 1.5);

        let evals: Vec<ParallelEval> = self
            .organisms
            .par_iter()
            .map(|org| {
                evaluate_organism(
                    org,
                    &proxies,
                    habitat,
                    config,
                    flow_phase,
                    solar_scale,
                    pop_density,
                )
            })
            .collect();

        // 3. Apply forces, anisotropic hydrodynamics, ocean currents, and rock/wall boundaries.
        let wall_limit = half - 14.0;
        for (org, eval) in self.organisms.iter_mut().zip(evals) {
            org.prev_x = org.x;
            org.prev_y = org.y;
            org.prev_heading = org.heading;
            org.brain = eval.next_brain;
            org.age += 1;
            if org.birth_age < BIRTH_ANIM_TICKS as u32 {
                org.birth_age += 1;
            }
            if org.repro_cooldown > 0 {
                org.repro_cooldown -= 1;
            }
            org.bite_flash *= 0.84;
            org.hurt_flash *= 0.82;

            let inv_mass = 1.0 / org.body.total_mass.max(0.5);
            let inv_inertia = 1.0 / org.body.inertia.max(12.0);
            org.vx += eval.fx * inv_mass;
            org.vy += eval.fy * inv_mass;
            org.omega += eval.torque * inv_inertia;

            // Anisotropic low-Reynolds hydrodynamic drag: streamlined forward glide,
            // strong lateral keel damping so bodies carve smooth organic arcs!
            let fwd_x = org.heading.cos();
            let fwd_y = org.heading.sin();
            let lat_x = -fwd_y;
            let lat_y = fwd_x;

            let v_fwd = org.vx * fwd_x + org.vy * fwd_y;
            let v_lat = org.vx * lat_x + org.vy * lat_y;

            let fwd_keep =
                (0.90 + (org.body.elongation - 1.0).clamp(-0.2, 1.0) * 0.035).clamp(0.86, 0.945);
            let lat_keep = 0.68;
            let new_fwd = v_fwd * fwd_keep;
            let new_lat = v_lat * lat_keep;

            org.vx = fwd_x * new_fwd + lat_x * new_lat;
            org.vy = fwd_y * new_fwd + lat_y * new_lat;
            org.omega = (org.omega * 0.78).clamp(-0.26, 0.26);

            // Speed cap for numerical stability.
            let spd_sq = org.vx * org.vx + org.vy * org.vy;
            let max_spd = 5.4;
            if spd_sq > max_spd * max_spd {
                let s = max_spd / spd_sq.sqrt();
                org.vx *= s;
                org.vy *= s;
            }

            // Passive ocean current advection.
            let (cx, cy) =
                self.habitat
                    .current_at(org.x, org.y, flow_phase, self.config.current_strength);
            org.x += org.vx + cx;
            org.y += org.vy + cy;
            org.heading = (org.heading + org.omega).rem_euclid(TAU);

            // Soft basin wall repulsion & boundary clamping.
            let margin = org.body.bounding_radius + 8.0;
            let lim = (wall_limit - margin).max(half * 0.5);
            if org.x < -lim {
                org.x = -lim;
                org.vx = org.vx.abs() * 0.45;
            } else if org.x > lim {
                org.x = lim;
                org.vx = -org.vx.abs() * 0.45;
            }
            if org.y < -lim {
                org.y = -lim;
                org.vy = org.vy.abs() * 0.45;
            } else if org.y > lim {
                org.y = lim;
                org.vy = -org.vy.abs() * 0.45;
            }

            // Physical basalt reef rock collision resolution (per cell so articulated
            // bodies slide gracefully around rocky outcrops!).
            org.sync_world_cells(false);
            for rock in &self.habitat.rocks {
                let dx_c = org.x - rock.x;
                let dy_c = org.y - rock.y;
                let broad = rock.radius + org.body.bounding_radius + 4.0;
                if dx_c * dx_c + dy_c * dy_c > broad * broad {
                    continue;
                }
                let mut push_x = 0.0f32;
                let mut push_y = 0.0f32;
                for &(cx, cy, cr, _) in &org.world_cells {
                    let dx = cx - rock.x;
                    let dy = cy - rock.y;
                    let d2 = dx * dx + dy * dy;
                    let min_d = rock.radius + cr;
                    if d2 < min_d * min_d && d2 > 1e-4 {
                        let d = d2.sqrt();
                        let pen = min_d - d;
                        push_x += (dx / d) * pen;
                        push_y += (dy / d) * pen;
                    }
                }
                if push_x != 0.0 || push_y != 0.0 {
                    org.x += push_x * 0.72;
                    org.y += push_y * 0.72;
                    let pm = (push_x * push_x + push_y * push_y).sqrt().max(1e-4);
                    let nx = push_x / pm;
                    let ny = push_y / pm;
                    let vn = org.vx * nx + org.vy * ny;
                    if vn < 0.0 {
                        org.vx -= nx * vn * 1.25;
                        org.vy -= ny * vn * 1.25;
                    }
                    org.sync_world_cells(false);
                }
            }

            // Apply photosynthesis + upkeep + senescence.
            let senescence = if org.age > org.max_age {
                let overtime = (org.age - org.max_age) as f32 / 180.0;
                0.28 + overtime * 0.65
            } else {
                0.0
            };
            org.energy = (org.energy + eval.energy_delta - senescence).min(org.body.max_energy);
        }

        // 4. Discrete organic nutrient ingestion (Core / Jaw / Photo cells absorb droplets).
        let mut consumed_nutrients = vec![false; self.habitat.nutrients.len()];
        for org in &mut self.organisms {
            if org.energy <= 0.0 {
                continue;
            }
            for (ni, nut) in self.habitat.nutrients.iter().enumerate() {
                if consumed_nutrients[ni] {
                    continue;
                }
                let dx_o = nut.x - org.x;
                let dy_o = nut.y - org.y;
                let broad = org.body.bounding_radius + nut.radius + 3.0;
                if dx_o * dx_o + dy_o * dy_o > broad * broad {
                    continue;
                }
                for (ci, &(cx, cy, cr, _)) in org.world_cells.iter().enumerate() {
                    let ctype = org.body.cells[ci].cell_type;
                    if ctype == CellType::Armor || ctype == CellType::Eye {
                        continue;
                    }
                    let dx = nut.x - cx;
                    let dy = nut.y - cy;
                    let reach = cr + nut.radius + 2.5;
                    if dx * dx + dy * dy <= reach * reach {
                        let efficiency = match ctype {
                            CellType::Core | CellType::Jaw => 1.0,
                            CellType::Photo => 0.68,
                            CellType::Flagellum => 0.55,
                            CellType::Eye | CellType::Armor => 0.0,
                        };
                        org.energy =
                            (org.energy + nut.energy * efficiency).min(org.body.max_energy);
                        consumed_nutrients[ni] = true;
                        break;
                    }
                }
            }
        }
        // Compact eaten nutrients deterministically in reverse order.
        for ni in (0..consumed_nutrients.len()).rev() {
            if consumed_nutrients[ni] {
                self.habitat.nutrients.swap_remove(ni);
            }
        }

        // 5. Cell-to-cell physical collisions & Jaw-vs-Armor predation!
        struct BiteEvent {
            attacker: usize,
            victim: usize,
            dmg: f32,
            jx: f32,
            jy: f32,
            px: f32,
            py: f32,
            blocked: bool,
        }
        let n = self.organisms.len();
        let mut bite_events: Vec<BiteEvent> = Vec::new();
        for i in 0..n {
            for j in (i + 1)..n {
                let dx_o = self.organisms[j].x - self.organisms[i].x;
                let dy_o = self.organisms[j].y - self.organisms[i].y;
                let broad = self.organisms[i].body.bounding_radius
                    + self.organisms[j].body.bounding_radius
                    + 2.0;
                if dx_o * dx_o + dy_o * dy_o > broad * broad {
                    continue;
                }

                let inv_m_i = 1.0 / self.organisms[i].body.total_mass.max(0.5);
                let inv_m_j = 1.0 / self.organisms[j].body.total_mass.max(0.5);
                let inv_sum = (inv_m_i + inv_m_j).max(1e-4);
                let share_i = inv_m_i / inv_sum;
                let share_j = inv_m_j / inv_sum;
                let same_clade = self.organisms[i].clade_id == self.organisms[j].clade_id;

                let mut sep_x = 0.0f32;
                let mut sep_y = 0.0f32;
                let mut hit_count = 0u32;

                let rel_vx = self.organisms[i].vx - self.organisms[j].vx;
                let rel_vy = self.organisms[i].vy - self.organisms[j].vy;
                let rel_spd = (rel_vx * rel_vx + rel_vy * rel_vy).sqrt();

                let ci_len = self.organisms[i].world_cells.len();
                let cj_len = self.organisms[j].world_cells.len();
                for a in 0..ci_len {
                    let (ax, ay, ar, _) = self.organisms[i].world_cells[a];
                    let ta = self.organisms[i].body.cells[a].cell_type;
                    for b in 0..cj_len {
                        let (bx, by, br, _) = self.organisms[j].world_cells[b];
                        let tb = self.organisms[j].body.cells[b].cell_type;
                        let dx = bx - ax;
                        let dy = by - ay;
                        let d2 = dx * dx + dy * dy;
                        let min_d = ar + br;
                        if d2 < min_d * min_d && d2 > 1e-4 {
                            let d = d2.sqrt();
                            let pen = min_d - d;
                            let nx = dx / d;
                            let ny = dy / d;
                            sep_x += nx * pen;
                            sep_y += ny * pen;
                            hit_count += 1;

                            if !same_clade {
                                // Organism i bites organism j with a Jaw cell!
                                if ta == CellType::Jaw {
                                    let blocked = tb == CellType::Armor;
                                    let base =
                                        (9.5 + ar * 1.45 + rel_spd * 2.6) * self.config.predation;
                                    let dmg = if blocked { base * 0.18 } else { base };
                                    bite_events.push(BiteEvent {
                                        attacker: i,
                                        victim: j,
                                        dmg,
                                        jx: ax,
                                        jy: ay,
                                        px: bx,
                                        py: by,
                                        blocked,
                                    });
                                }
                                // Organism j bites organism i with a Jaw cell!
                                if tb == CellType::Jaw {
                                    let blocked = ta == CellType::Armor;
                                    let base =
                                        (9.5 + br * 1.45 + rel_spd * 2.6) * self.config.predation;
                                    let dmg = if blocked { base * 0.18 } else { base };
                                    bite_events.push(BiteEvent {
                                        attacker: j,
                                        victim: i,
                                        dmg,
                                        jx: bx,
                                        jy: by,
                                        px: ax,
                                        py: ay,
                                        blocked,
                                    });
                                }
                            }
                        }
                    }
                }

                if hit_count > 0 {
                    let damp = 0.42 / (hit_count as f32).sqrt();
                    let px = sep_x * damp;
                    let py = sep_y * damp;
                    self.organisms[i].x -= px * share_i;
                    self.organisms[i].y -= py * share_i;
                    self.organisms[j].x += px * share_j;
                    self.organisms[j].y += py * share_j;
                    self.organisms[i].vx -= px * share_i * 0.18;
                    self.organisms[i].vy -= py * share_i * 0.18;
                    self.organisms[j].vx += px * share_j * 0.18;
                    self.organisms[j].vy += py * share_j * 0.18;
                }
            }
        }

        // Apply bite damage, physical recoil, cytoplasmic feeding siphon, and cellular lysis!
        for BiteEvent {
            attacker,
            victim,
            dmg,
            jx,
            jy,
            px,
            py,
            blocked,
        } in bite_events
        {
            if self.organisms[attacker].energy <= 0.0 || self.organisms[victim].energy <= 0.0 {
                continue;
            }
            let stolen = dmg.min(self.organisms[victim].energy.max(0.0));
            self.organisms[victim].energy -= stolen;
            self.organisms[attacker].energy = (self.organisms[attacker].energy + stolen * 0.78)
                .min(self.organisms[attacker].body.max_energy);
            self.organisms[attacker].bite_flash = 1.0;

            let mx = (jx + px) * 0.5;
            let my = (jy + py) * 0.5;
            let impact_ang = (py - jy).atan2(px - jx);
            let victim_hue = self.organisms[victim].genome.hue;
            let killed = self.organisms[victim].energy <= 0.0;

            if killed {
                self.organisms[attacker].kills = self.organisms[attacker].kills.saturating_add(1);
                let lysis_r =
                    (self.organisms[victim].body.bounding_radius * 2.15).clamp(24.0, 64.0);
                let vx = self.organisms[victim].x;
                let vy = self.organisms[victim].y;
                self.add_effect(vx, vy, lysis_r, impact_ang, 36, 7.0, victim_hue);
            } else if !blocked {
                self.organisms[victim].hurt_flash = 1.0;
                // Subtle physical bite pull / shudder impulse
                let nx = impact_ang.cos();
                let ny = impact_ang.sin();
                self.organisms[attacker].vx += nx * 0.22;
                self.organisms[attacker].vy += ny * 0.22;
                self.organisms[victim].vx += nx * 0.35;
                self.organisms[victim].vy += ny * 0.35;
            }

            self.recent_bites += 1;
            self.recent_event_pan = (mx / half).clamp(-1.0, 1.0);
            if blocked {
                // Tight directional chitin deflection crescent + crystalline flecks
                self.add_effect(mx, my, 15.0, impact_ang, 14, 5.0, 0.72);
            } else {
                // 1) Organic ruptured cytoplasmic vesicle spray from puncture point
                self.add_effect(mx, my, 20.0, impact_ang, 22, 0.0, victim_hue);
                // 2) Translucent feeding siphon pulling luminescent cytoplasm from prey into jaw!
                self.add_effect(px, py, jx, jy, 18, 6.0, victim_hue);
            }
        }

        // 6. Mitosis & structural/neural evolution!
        let mut newborns: Vec<Organism> = Vec::new();
        let mut new_effects: Vec<(f32, f32, f32, f32, u32, f32, f32)> = Vec::new();
        let mut_scale = self.effective_mutation_scale();
        let room_total = self
            .config
            .max_population
            .saturating_sub(self.organisms.len());

        for org in &mut self.organisms {
            if newborns.len() >= room_total {
                break;
            }
            if org.repro_cooldown > 0 || org.energy <= 0.0 {
                continue;
            }
            let required = (org.body.repro_cost * 1.05).min(org.body.max_energy * 0.80);
            if org.energy < required || org.energy < org.body.max_energy * 0.56 {
                continue;
            }

            let mut orng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                OFFSPRING_SALT ^ org.id as u64,
                self.step as u64,
            ));

            // Investment trade-off: parent gives `offspring_share` of its energy to daughter.
            let share = org.genome.offspring_share;
            let child_energy = org.energy * share;
            org.energy *= (1.0 - share).max(0.32);
            org.repro_cooldown = 40;
            org.offspring_count = org.offspring_count.saturating_add(1);

            let (mut child_genome, structural) = org.genome.mutate(&mut orng, mut_scale);
            let child_gen = org.generation + 1;
            let (child_clade, speciated) = self.clades.maybe_branch(
                org.clade_id,
                &mut child_genome,
                structural,
                self.step,
                child_gen,
                &mut orng,
            );
            let parent_clade = if speciated {
                org.clade_id
            } else {
                org.parent_clade
            };

            let spawn_angle = org.heading + PI + orng.random_range(-0.65..0.65);
            let dist = org.body.bounding_radius * 1.75 + 6.0;
            let cx = (org.x + spawn_angle.cos() * dist).clamp(-wall_limit, wall_limit);
            let cy = (org.y + spawn_angle.sin() * dist).clamp(-wall_limit, wall_limit);
            let (fx, fy) = if self.habitat.inside_rock(cx, cy, 8.0) {
                (org.x, org.y)
            } else {
                (cx, cy)
            };

            let child_id = self.next_org_id;
            self.next_org_id += 1;
            let child_body_max = child_genome.body.express().max_energy;
            let energy_frac = (child_energy / child_body_max.max(1.0)).clamp(0.35, 0.92);

            let mut child = Organism::spawn(
                child_id,
                child_clade,
                parent_clade,
                child_gen,
                fx,
                fy,
                org.heading + orng.random_range(-0.4..0.4),
                energy_frac,
                child_genome,
                orng.random_range(0.0..TAU),
                0,
            );
            child.vx = org.vx * 0.5 + spawn_angle.cos() * 0.7;
            child.vy = org.vy * 0.5 + spawn_angle.sin() * 0.7;

            // Emit visible mitotic fission tether (and speciation starburst if a new clade branched!).
            new_effects.push((org.x, org.y, fx, fy, 20, 4.0, child.genome.hue));
            if speciated {
                new_effects.push((fx, fy, 42.0, 0.0, 32, 3.0, child.genome.hue));
            }
            self.recent_divisions += 1;
            self.recent_event_pan = (fx / half).clamp(-1.0, 1.0);
            newborns.push(child);
        }

        for (x, y, ax, ay, life, kind, hue) in new_effects {
            self.add_effect(x, y, ax, ay, life, kind, hue);
        }
        self.organisms.extend(newborns);

        // 7. Remove dead organisms and recycle their biomass into glowing carrion detritus.
        let mut i = 0;
        while i < self.organisms.len() {
            if self.organisms[i].energy <= 0.0 {
                let dead = self.organisms.swap_remove(i);
                let biomass = (dead.body.repro_cost * 0.62).clamp(18.0, 120.0);
                self.habitat
                    .spawn_carrion(dead.x, dead.y, biomass, &mut tick_rng);
                if self.inspected_id == Some(dead.id) {
                    self.inspected_id = None;
                }
            } else {
                i += 1;
            }
        }

        // 8. Gentle oceanic tide inflow if live population dips below rescue floor.
        if self.organisms.len() < self.config.rescue_floor {
            let need = (self.config.rescue_floor - self.organisms.len()).min(3);
            let pure_soup = matches!(self.config.habitat, HabitatMode::PrimordialSoup);
            for k in 0..need {
                let mut rrng = FastRng::seed_from_u64(mix_seed(
                    self.seed,
                    0x5EED_CAFE ^ k as u64,
                    self.step as u64,
                ));
                let hue = rrng.random_range(0.0..1.0);
                let genome = Genome::primitive_founder(hue, pure_soup, &mut rrng);
                let cid = self
                    .clades
                    .register_founder(genome.clone(), self.step, 0, 0);
                let (x, y) = self.habitat.sample_open_point(
                    -half * 0.78,
                    half * 0.78,
                    -half * 0.78,
                    half * 0.15,
                    16.0,
                    &mut rrng,
                );
                let id = self.next_org_id;
                self.next_org_id += 1;
                self.organisms.push(Organism::spawn(
                    id,
                    cid,
                    0,
                    0,
                    x,
                    y,
                    rrng.random_range(0.0..TAU),
                    0.78,
                    genome,
                    rrng.random_range(0.0..TAU),
                    0,
                ));
            }
        }

        // 9. Age transient effects and record periodic evolutionary telemetry.
        self.effects.retain_mut(|e| {
            e.age += 1;
            e.age < e.max_age
        });

        if self.step.is_multiple_of(HISTORY_STRIDE) {
            self.record_telemetry();
        }
    }

    fn record_telemetry(&mut self) {
        let samples: Vec<OrganismSample<'_>> = self
            .organisms
            .iter()
            .map(|o| OrganismSample {
                clade_id: o.clade_id,
                generation: o.generation,
                genome: &o.genome,
                cell_count: o.body.cells.len(),
                photo_count: o.body.photo_count,
                flagellum_count: o.body.flagellum_count,
                eye_count: o.body.eye_count,
                jaw_count: o.body.jaw_count,
                armor_count: o.body.armor_count,
                is_ancestor: o.genome.is_reintroduced_ancestor,
            })
            .collect();
        self.clades.record_snapshot(&samples, self.step);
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
            self.effects.remove(0);
        }
        self.effects.push(Effect {
            x,
            y,
            aux_x,
            aux_y,
            age: 0,
            max_age: max_age.max(2),
            kind,
            hue,
        });
    }

    /// Reintroduce `count` clones of the original Gen-0 founding ancestor into
    /// the evolved tank (tagged with a luminous ancestor ring) so viewers can
    /// watch natural selection prove itself live.
    pub fn reintroduce_ancestors(&mut self, count: u32) -> u32 {
        let half = self.habitat.world_size * 0.42;
        let room = self
            .config
            .max_population
            .saturating_sub(self.organisms.len());
        let n = (count as usize).min(room.max(6));
        let mut spawned = 0u32;

        for i in 0..n {
            let mut rng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                ANCESTOR_SALT ^ (i as u64).wrapping_mul(0x9E37_79B9),
                self.step as u64,
            ));
            let (x, y) = self.habitat.sample_open_point(
                -half * 0.72,
                half * 0.72,
                -half * 0.72,
                half * 0.25,
                16.0,
                &mut rng,
            );
            let mut g = self.founder_genome.clone();
            g.is_reintroduced_ancestor = true;
            let id = self.next_org_id;
            self.next_org_id += 1;
            self.organisms.push(Organism::spawn(
                id,
                self.founder_clade_id,
                0,
                0,
                x,
                y,
                rng.random_range(0.0..TAU),
                0.82,
                g,
                rng.random_range(0.0..TAU),
                0,
            ));
            self.add_effect(x, y, 36.0, 0.0, 28, 3.0, self.founder_genome.hue);
            spawned += 1;
        }
        self.record_telemetry();
        spawned
    }

    /// Interactive user actions & ecological selection shocks.
    /// - `0`: Solar Dimming (400 ticks of low sunlight — tests heterotrophs vs photosynthesizers!)
    /// - `1`: Drop Gen-0 Ancestors (pitting original founders against evolved species!)
    /// - `2`: Mutagen Pulse (360 ticks of 3.2× Evo-Devo + neural mutation burst!)
    /// - `3`: Nutrient Tide (clears solar dimming and seeds abundant plankton & mineral blooms!)
    pub fn trigger_shock(&mut self, kind: u32) {
        let mut rng = FastRng::seed_from_u64(mix_seed(
            self.seed,
            0x540C_0000 ^ kind as u64,
            self.step as u64,
        ));
        match kind {
            0 => {
                self.solar_dim_ticks = 420;
                self.add_effect(0.0, 0.0, self.habitat.world_size * 0.6, 0.0, 40, 2.0, 0.62);
            }
            1 => {
                self.reintroduce_ancestors(14);
            }
            2 => {
                self.mutagen_ticks = 360;
                self.add_effect(0.0, 0.0, self.habitat.world_size * 0.6, 0.0, 40, 2.0, 0.84);
            }
            3 => {
                self.solar_dim_ticks = 0;
                let half = self.habitat.world_size * 0.40;
                for _ in 0..5 {
                    let x = rng.random_range(-half..half);
                    let y = rng.random_range(-half..half);
                    self.habitat.drop_nutrients(x, y, 14, &mut rng);
                    self.add_effect(x, y, 52.0, 0.0, 30, 1.0, 0.42);
                }
            }
            _ => {}
        }
    }

    pub fn drop_food(&mut self, x: f32, y: f32) {
        let mut rng = FastRng::seed_from_u64(mix_seed(self.seed, 0xF00D_D00D, self.step as u64));
        self.habitat.drop_nutrients(x, y, 14, &mut rng);
        self.add_effect(x, y, 42.0, 0.0, 26, 1.0, 0.44);
    }

    pub fn bloom_at(&mut self, x: f32, y: f32, count: u32) {
        let room = self
            .config
            .max_population
            .saturating_sub(self.organisms.len());
        let n = (count as usize).min(room.max(4));
        let mut head_rng =
            FastRng::seed_from_u64(mix_seed(self.seed, BLOOM_SALT, self.step as u64));
        let hue = head_rng.random_range(0.0..1.0);
        let pure_soup = matches!(self.config.habitat, HabitatMode::PrimordialSoup);
        let g0 = Genome::primitive_founder(hue, pure_soup, &mut head_rng);
        let cid = self.clades.register_founder(g0, self.step, 0, 0);
        let half = self.habitat.world_size * 0.47;

        for i in 0..n {
            let mut rng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                BLOOM_SALT ^ (i as u64).wrapping_mul(0x9E37_79B9),
                self.step as u64,
            ));
            let ang = rng.random_range(0.0..TAU);
            let dist = rng.random_range(4.0..34.0);
            let px = (x + ang.cos() * dist).clamp(-half, half);
            let py = (y + ang.sin() * dist).clamp(-half, half);
            if self.habitat.inside_rock(px, py, 8.0) {
                continue;
            }
            let genome = Genome::primitive_founder(
                (hue + rng.random_range(-0.02..0.02)).rem_euclid(1.0),
                pure_soup,
                &mut rng,
            );
            let id = self.next_org_id;
            self.next_org_id += 1;
            self.organisms.push(Organism::spawn(
                id,
                cid,
                0,
                0,
                px,
                py,
                rng.random_range(0.0..TAU),
                0.78,
                genome,
                rng.random_range(0.0..TAU),
                0,
            ));
        }
        self.add_effect(x, y, 56.0, 0.0, 28, 1.0, hue);
    }

    pub fn cull(&mut self, fraction: f32) {
        let keep_prob = (1.0 - fraction.clamp(0.0, 0.85)).clamp(0.15, 1.0);
        let mut rng = FastRng::seed_from_u64(mix_seed(self.seed, CULL_SALT, self.step as u64));
        let floor = self.config.rescue_floor.max(8);
        let mut i = 0;
        while i < self.organisms.len() && self.organisms.len() > floor {
            if rng.random::<f32>() > keep_prob {
                let dead = self.organisms.swap_remove(i);
                self.habitat.spawn_carrion(dead.x, dead.y, 24.0, &mut rng);
                if self.inspected_id == Some(dead.id) {
                    self.inspected_id = None;
                }
            } else {
                i += 1;
            }
        }
        self.add_effect(0.0, 0.0, self.habitat.world_size * 0.55, 0.0, 32, 2.0, 0.05);
    }

    /// Pick the nearest organism within `max_radius` of `(x, y)` for specimen inspection.
    pub fn inspect_at(&mut self, x: f32, y: f32, max_radius: f32) -> bool {
        let mut best: Option<(u32, u32, f32)> = None;
        for org in &self.organisms {
            let dx = org.x - x;
            let dy = org.y - y;
            let d2 = dx * dx + dy * dy;
            let hit = (org.body.bounding_radius * 1.45).max(max_radius);
            if d2 <= hit * hit && best.map(|b| d2 < b.2).unwrap_or(true) {
                best = Some((org.id, org.clade_id, d2));
            }
        }
        if let Some((id, cid, _)) = best {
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

    pub fn inspected_specimen(&self) -> Option<InspectedSpecimen> {
        let id = self.inspected_id?;
        let org = self.organisms.iter().find(|o| o.id == id)?;
        let pop = self.organisms.len().max(1) as f32;
        let clade_pop = self.clades.live_count(org.clade_id).max(1);
        let role = classify_role(
            org.body.photo_count,
            org.body.flagellum_count,
            org.body.eye_count,
            org.body.jaw_count,
            org.body.armor_count,
            org.body.cells.len(),
        );
        let cells = org
            .body
            .cells
            .iter()
            .map(|c| FossilCell {
                lx: c.lx,
                ly: c.ly,
                r: c.radius,
                cell_type: c.cell_type as u8,
                angle: c.local_angle,
            })
            .collect();
        Some(InspectedSpecimen {
            alive: true,
            id: org.id,
            clade_id: org.clade_id,
            parent_clade: org.parent_clade,
            generation: org.generation,
            role: role.to_string(),
            age: org.age,
            max_age: org.max_age,
            x: org.x,
            y: org.y,
            heading: org.heading,
            energy: org.energy,
            max_energy: org.body.max_energy,
            hue: org.genome.hue,
            cell_count: org.body.cells.len() as u8,
            photo_count: org.body.photo_count,
            flagellum_count: org.body.flagellum_count,
            eye_count: org.body.eye_count,
            jaw_count: org.body.jaw_count,
            armor_count: org.body.armor_count,
            sense_range: org.body.sense_range,
            offspring_count: org.offspring_count,
            kills: org.kills,
            clade_pop,
            clade_share: (clade_pop as f32 / pop).clamp(0.0, 1.0),
            is_ancestor: org.genome.is_reintroduced_ancestor,
            bounding_radius: org.body.bounding_radius,
            cells,
            bonds: org.body.bonds.clone(),
            brain: org.brain.snapshot(&org.genome.brain),
        })
    }

    pub fn evolution_payload(&self) -> EvolutionPayload {
        self.clades.payload()
    }

    /// Current highest living generation (used by chunked `+25 Gen` burst evolve).
    pub fn max_generation(&self) -> u32 {
        self.organisms
            .iter()
            .map(|o| o.generation)
            .max()
            .unwrap_or(0)
    }

    /// Export all expressed physical cells and cytoplasmic bonds for WebGPU rendering.
    pub fn build_render_geometry(&self) -> (Vec<RenderCell>, Vec<RenderBond>) {
        let mut cells = Vec::with_capacity(self.organisms.len() * 6);
        let mut bonds = Vec::with_capacity(self.organisms.len() * 5);

        for org in &self.organisms {
            let [r, g, b] = org.genome.lineage_rgb();
            let health = (org.energy / org.body.max_energy.max(1.0)).clamp(0.0, 1.0);
            let neural_act = org.brain.activity();
            let birth_progress = (org.birth_age as f32 / BIRTH_ANIM_TICKS).clamp(0.0, 1.0);
            let highlight = if self.inspected_id == Some(org.id) {
                1.0
            } else if let Some(cid) = self.highlighted_clade {
                if org.clade_id == cid {
                    0.5
                } else {
                    -0.55
                }
            } else {
                0.0
            };
            let ancestor_flag = if org.genome.is_reintroduced_ancestor {
                1.0
            } else {
                0.0
            };
            let drive =
                (org.brain.outputs[0] * (1.0 + org.brain.outputs[2] * 0.65)).clamp(0.0, 1.6);

            // Cytoplasmic bonds connecting parent → child cells seamlessly.
            for &(p_idx, c_idx) in &org.body.bonds {
                let (px, py, pr, _) = org.world_cells[p_idx as usize];
                let (cx, cy, cr, _) = org.world_cells[c_idx as usize];
                let width = pr.min(cr) * 0.62;
                let encoded = width
                    + if highlight < -0.2 {
                        -100.0
                    } else if highlight > 0.25 {
                        100.0
                    } else {
                        0.0
                    };
                bonds.push(RenderBond {
                    x0: px,
                    y0: py,
                    x1: cx,
                    y1: cy,
                    r,
                    g,
                    b,
                    width_highlight: encoded,
                });
            }

            // Individual physical cells with organ specialization & live motor phase.
            for (ci, c) in org.body.cells.iter().enumerate() {
                let (wx, wy, rad, wa) = org.world_cells[ci];
                let (px, py) = org.prev_world_cells[ci];
                // Pack organ animation parameter cleanly:
                // - Flagellum: CPG wave phase + motor drive
                // - Jaw: live bite-snap clamp (0..1) so pincers physically snap shut on strikes!
                // - Core: digestive flush when just fed + hurt shudder when bitten
                let wave_phase = org.brain.cpg_phase + c.phase;
                let phase_drive = match c.cell_type {
                    CellType::Jaw => org.bite_flash.clamp(0.0, 1.0),
                    CellType::Core => (wave_phase.sin() * 0.5 + 0.5) * 0.5 + org.bite_flash * 0.5,
                    _ => (wave_phase.sin() * 0.5 + 0.5) * 0.6 + drive * 0.4,
                };
                let cell_health =
                    (health + org.bite_flash * 0.25 - org.hurt_flash * 0.35).clamp(0.08, 1.25);
                let cell_highlight = if ci == 0 {
                    highlight
                } else if highlight > 0.75 {
                    0.55
                } else {
                    highlight
                };
                cells.push(RenderCell {
                    prev_x: px,
                    prev_y: py,
                    x: wx,
                    y: wy,
                    radius: rad,
                    r,
                    g,
                    b,
                    cell_type: c.cell_type.as_f32(),
                    world_angle: wa,
                    health: cell_health,
                    neural_activity: neural_act,
                    phase_drive,
                    birth_progress,
                    highlight: cell_highlight,
                    ancestor_flag,
                });
            }
        }

        (cells, bonds)
    }

    pub fn get_rocks(&self) -> Vec<RenderRock> {
        self.habitat
            .rocks
            .iter()
            .map(|r| RenderRock {
                x: r.x,
                y: r.y,
                radius: r.radius,
                seed: r.seed,
            })
            .collect()
    }

    pub fn get_nutrients(&self) -> Vec<RenderNutrient> {
        self.habitat
            .nutrients
            .iter()
            .map(|n| {
                let intensity = (n.energy / 32.0).clamp(0.15, 0.96);
                RenderNutrient {
                    x: n.x,
                    y: n.y,
                    radius: n.radius,
                    kind_energy: n.kind.as_f32() + intensity,
                }
            })
            .collect()
    }

    pub fn get_effects(&self) -> Vec<EffectRenderTuple> {
        self.effects
            .iter()
            .map(|e| {
                let life = (e.age as f32 / e.max_age as f32).clamp(0.0, 1.0);
                let step = 1.0 / e.max_age as f32;
                (e.x, e.y, e.aux_x, e.aux_y, life, step, e.kind, e.hue)
            })
            .collect()
    }

    pub fn view_focus(&self) -> (f32, f32, f32) {
        if self.organisms.is_empty() {
            return (0.0, 0.0, self.habitat.world_size * 0.45);
        }
        let n = self.organisms.len() as f32;
        let cx = self.organisms.iter().map(|o| o.x).sum::<f32>() / n;
        let cy = self.organisms.iter().map(|o| o.y).sum::<f32>() / n;
        let mut max_r = 120.0f32;
        for o in &self.organisms {
            let d = ((o.x - cx).powi(2) + (o.y - cy).powi(2)).sqrt() + o.body.bounding_radius;
            max_r = max_r.max(d);
        }
        (cx, cy, max_r.min(self.habitat.world_size * 0.5))
    }

    pub fn hotspot_focus(&self, selector: u32) -> (f32, f32, f32) {
        if self.organisms.is_empty() {
            return (0.0, 0.0, self.habitat.world_size * 0.35);
        }
        // Pick among the most morphologically complex / active organisms so
        // autopilot glides naturally from interesting animal to interesting animal.
        let mut ranked: Vec<(usize, u32)> = self
            .organisms
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let score = (o.body.cells.len() as u32) * 10
                    + (o.body.eye_count as u32 + o.body.jaw_count as u32) * 18
                    + o.kills as u32 * 20;
                (i, score)
            })
            .collect();
        ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let idx = ranked[(selector as usize) % ranked.len().min(8)].0;
        let o = &self.organisms[idx];
        (o.x, o.y, (o.body.bounding_radius * 5.2).clamp(95.0, 210.0))
    }

    /// 20-float evolutionary acoustic telemetry vector for the `geno-2`-inspired
    /// Web Audio generative soundscape:
    /// `[0]` pop, `[1]` mean_health, `[2..8]` 6 hue-sector shares,
    /// `[8]` swim_activity, `[9]` bite_intensity, `[10]` shannon_diversity,
    /// `[11]` avg_cells_norm, `[12]` photo_share, `[13]` flagellum_share,
    /// `[14]` eye_share, `[15]` jaw_share, `[16]` armor_share,
    /// `[17]` neural_activity, `[18]` recent_event_pan (-1..1),
    /// `[19]` speciation_hue (`>= 0` when a new clade just established, else `-1`).
    pub fn audio_features(&mut self) -> Vec<f32> {
        let mut out = vec![0.0f32; 20];
        let pop = self.organisms.len();
        out[0] = pop as f32;
        out[19] = self.clades.take_recent_speciation_hue().unwrap_or(-1.0);

        if pop == 0 {
            return out;
        }

        let mut health_sum = 0.0f32;
        let mut bins = [0.0f32; 6];
        let mut spd_sum = 0.0f32;
        let mut cell_sum = 0.0f32;
        let mut photo_sum = 0.0f32;
        let mut flag_sum = 0.0f32;
        let mut eye_sum = 0.0f32;
        let mut jaw_sum = 0.0f32;
        let mut armor_sum = 0.0f32;
        let mut neural_sum = 0.0f32;

        for o in &self.organisms {
            health_sum += (o.energy / o.body.max_energy.max(1.0)).clamp(0.0, 1.0);
            let sec = ((o.genome.hue * 6.0).floor() as usize).min(5);
            bins[sec] += 1.0;
            spd_sum += (o.vx * o.vx + o.vy * o.vy).sqrt();
            cell_sum += o.body.cells.len() as f32;
            photo_sum += o.body.photo_count as f32;
            flag_sum += o.body.flagellum_count as f32;
            eye_sum += o.body.eye_count as f32;
            jaw_sum += o.body.jaw_count as f32;
            armor_sum += o.body.armor_count as f32;
            neural_sum += o.brain.activity();
        }

        let inv = 1.0 / pop as f32;
        out[1] = health_sum * inv;

        let mut entropy = 0.0f32;
        for i in 0..6 {
            let p = bins[i] * inv;
            out[2 + i] = p;
            if p > 1e-5 {
                entropy -= p * p.ln();
            }
        }
        let organs = (photo_sum + flag_sum + eye_sum + jaw_sum + armor_sum).max(1.0);

        out[8] = ((spd_sum * inv) / 3.2).clamp(0.0, 1.0);
        out[9] = (self.recent_bites as f32 / 5.0).clamp(0.0, 1.0);
        out[10] = (entropy / 6.0f32.ln()).clamp(0.0, 1.0);
        out[11] = ((cell_sum * inv - 2.0) / 10.0).clamp(0.0, 1.0);
        out[12] = photo_sum / organs;
        out[13] = flag_sum / organs;
        out[14] = eye_sum / organs;
        out[15] = jaw_sum / organs;
        out[16] = armor_sum / organs;
        out[17] = (neural_sum * inv).clamp(0.0, 1.0);
        out[18] = self.recent_event_pan;

        self.recent_bites = 0;
        self.recent_divisions = 0;
        out
    }
}

/// Pure, parallelizable sensory + CTRNN + propulsion + photosynthesis evaluation
/// for one organism. Zero hardcoded steering!
fn evaluate_organism(
    org: &Organism,
    proxies: &[OrgSenseProxy],
    habitat: &Habitat,
    config: &SimulationConfig,
    flow_phase: f32,
    solar_scale: f32,
    pop_density: f32,
) -> ParallelEval {
    let ch = org.heading.cos();
    let sh = org.heading.sin();
    let range = org.body.sense_range;
    let range_sq = range * range;
    let has_eyes = org.body.eye_count > 0;

    // 1. Sense nutrients (S0: L-R contrast, S1: forward proximity).
    // Eyes sharpen directional acuity dramatically compared to blind diffusion!
    let mut nut_left = 0.0f32;
    let mut nut_right = 0.0f32;
    let mut nut_fwd = 0.0f32;
    for nut in &habitat.nutrients {
        let dx = nut.x - org.x;
        let dy = nut.y - org.y;
        let d2 = dx * dx + dy * dy;
        if d2 > range_sq || d2 < 1e-4 {
            continue;
        }
        let d = d2.sqrt();
        let lx = (dx * ch + dy * sh) / d; // +1 = ahead, -1 = behind
        let ly = (-dx * sh + dy * ch) / d; // +1 = starboard/right, -1 = port/left
        let prox = (1.0 - d / range).powi(2);
        let weight = prox * (if has_eyes { 1.45 } else { 0.45 });
        if lx > -0.25 {
            if ly >= 0.0 {
                nut_right += weight * ly;
            } else {
                nut_left += weight * (-ly);
            }
            if lx > 0.0 {
                nut_fwd += weight * lx;
            }
        }
    }
    let s0_nut_lr = ((nut_right - nut_left) / (nut_right + nut_left + 0.35)).clamp(-1.0, 1.0);
    let s1_nut_fwd = (nut_fwd * 0.85).tanh();

    // 2. Sense non-kin organisms (S2: L-R contrast, S3: threat (+) vs edible prey (-)).
    let mut org_left = 0.0f32;
    let mut org_right = 0.0f32;
    let mut threat_sum = 0.0f32;
    for other in proxies {
        if other.id == org.id || other.clade_id == org.clade_id {
            continue;
        }
        let dx = other.x - org.x;
        let dy = other.y - org.y;
        let d2 = dx * dx + dy * dy;
        if d2 > range_sq || d2 < 1e-4 {
            continue;
        }
        let d = d2.sqrt();
        let lx = (dx * ch + dy * sh) / d;
        let ly = (-dx * sh + dy * ch) / d;
        if lx < -0.35 && !has_eyes {
            continue;
        }
        let prox = (1.0 - d / range).powi(2) * (if has_eyes { 1.35 } else { 0.40 });
        if ly >= 0.0 {
            org_right += prox * ly;
        } else {
            org_left += prox * (-ly);
        }
        let polarity = if other.has_jaw && other.mass >= org.body.total_mass * 0.85 {
            1.0 // genuine predator threat
        } else {
            -0.85 // softer or non-jawed potential prey
        };
        threat_sum += prox * polarity * (0.4 + 0.6 * lx.max(0.0));
    }
    let s2_org_lr = ((org_right - org_left) / (org_right + org_left + 0.30)).clamp(-1.0, 1.0);
    let s3_threat = threat_sum.tanh();

    // 3. Sense basalt rocks & basin boundaries (S4: obstacle L-R cue).
    let obs_range = (range * 0.62).clamp(42.0, 130.0);
    let mut obs_lr = 0.0f32;
    for rock in &habitat.rocks {
        let dx = rock.x - org.x;
        let dy = rock.y - org.y;
        let d = (dx * dx + dy * dy).sqrt() - rock.radius;
        if d < obs_range && d > -rock.radius {
            let dist_tot = (dx * dx + dy * dy).sqrt().max(1.0);
            let lx = (dx * ch + dy * sh) / dist_tot;
            let ly = (-dx * sh + dy * ch) / dist_tot;
            if lx > -0.15 {
                let prox = (1.0 - d.max(0.0) / obs_range).powi(2);
                obs_lr += ly.signum() * prox;
            }
        }
    }
    let half = habitat.world_size * 0.5;
    let wall_probe = 58.0;
    let px_f = org.x + ch * wall_probe;
    let py_f = org.y + sh * wall_probe;
    if px_f.abs() > half - 26.0 || py_f.abs() > half - 26.0 {
        let to_center_y = -org.x * sh + -org.y * ch;
        obs_lr -= to_center_y.signum() * 0.65;
    }
    let s4_obs_lr = obs_lr.clamp(-1.0, 1.0);

    // 4. Local sunlight irradiance & internal energy state (S5, S6).
    let local_light = (habitat.sunlight_at(org.x, org.y, flow_phase) * solar_scale).clamp(0.0, 1.5);
    let s5_light = local_light.clamp(0.0, 1.0);
    let s6_energy = ((org.energy / org.body.max_energy.max(1.0)) * 2.0 - 1.0).clamp(-1.0, 1.0);

    let senses = [
        s0_nut_lr, s1_nut_fwd, s2_org_lr, s3_threat, s4_obs_lr, s5_light, s6_energy, 0.0,
    ];

    // 5. Step the organism's CTRNN brain!
    let mut next_brain = org.brain.clone();
    let outputs = next_brain.step(&org.genome.brain, senses);
    let thrust_cmd = outputs[0];
    let turn_cmd = outputs[1];
    let burst_cmd = outputs[2];

    // 6. Translate motor commands into REAL physical forces & torques from actual Flagellum cells!
    let mut local_fx = 0.0f32;
    let mut local_fy = 0.0f32;
    let mut torque = 0.0f32;
    let mut swim_burn = 0.0f32;
    let burst_mul = 1.0 + burst_cmd * 0.80;

    if org.body.flagellum_count == 0 {
        // Tiny residual ciliary Brownian drift for flagellum-less organisms.
        local_fx += thrust_cmd * 0.04;
        torque += turn_cmd * 0.08;
        swim_burn += 0.008 * thrust_cmd;
    } else {
        for c in &org.body.cells {
            if c.cell_type != CellType::Flagellum {
                continue;
            }
            let size_pow = (c.radius / 3.8).clamp(0.65, 1.75);
            // Differential left/right drive on paired lateral fins generates crisp turning!
            let diff = match c.side {
                -1 => (1.0 + turn_cmd * 0.80).clamp(0.10, 1.85),
                1 => (1.0 - turn_cmd * 0.80).clamp(0.10, 1.85),
                _ => 1.0,
            };
            // Subtle rhythmic CPG undulation pulse.
            let undulate = 0.82 + 0.18 * (next_brain.cpg_phase + c.phase).sin();
            let drive = thrust_cmd * diff * burst_mul * undulate;

            // Each flagellum pushes opposite its attachment direction (rear tail pushes forward!).
            let push_x = -c.local_angle.cos();
            let push_y = -c.local_angle.sin();
            let mag = 0.54 * size_pow * drive;
            let fx_c = push_x * mag;
            let fy_c = push_y * mag;

            local_fx += fx_c;
            local_fy += fy_c;
            // Real physical torque: r × F (asymmetric single flagella spin, bilateral pairs push straight!).
            torque += (c.lx * fy_c - c.ly * fx_c) * 0.56;
            // Tail ruddering torque on midline posterior flagella.
            if c.side == 0 {
                torque += turn_cmd * size_pow * 1.25 * (0.35 + 0.65 * thrust_cmd);
            }
            // Hydrodynamic energy burn scales quadratically with thrust & burst!
            swim_burn += (0.015 * drive + 0.026 * drive * drive) * size_pow;
        }
    }

    // Rotate local thrust into world frame.
    let fx = local_fx * ch - local_fy * sh;
    let fy = local_fx * sh + local_fy * ch;

    // 7. Real energy budget: photosynthesis (from actual Photo cells × sunlight × exposure)
    // minus cellular resting upkeep minus propulsion burn.
    let crowding_shade = (1.0 - pop_density * 0.48).clamp(0.32, 1.0);
    let mut photo_gain = 0.0f32;
    for (ci, c) in org.body.cells.iter().enumerate() {
        if c.cell_type == CellType::Photo {
            let (cx, cy, _, _) = org.world_cells[ci];
            let cell_light =
                (habitat.sunlight_at(cx, cy, flow_phase) * solar_scale).clamp(0.0, 1.6);
            let area = (c.radius / 4.0).powf(1.35);
            photo_gain += 0.34 * area * c.exposure * cell_light * crowding_shade;
        }
    }
    // Slight baseline dissolved-organic osmosis through Core so pure Primordial Soup
    // founders survive while evolving organs.
    let osmosis = 0.048 * crowding_shade * config.nutrients.clamp(0.2, 2.0);
    let upkeep = (org.body.base_upkeep + swim_burn) * config.metabolism;
    let energy_delta = photo_gain + osmosis - upkeep;

    ParallelEval {
        next_brain,
        fx,
        fy,
        torque,
        energy_delta,
    }
}

#[cfg(test)]
mod tests;
