//! Physical aquatic habitat: basalt reef obstacles, sunlit euphotic irradiance
//! with drifting caustic shafts, hydrothermal mineral vents, ocean currents,
//! and discrete drifting organic nutrient particles.
//!
//! Coordinate convention matches the WebGPU projection (`world_to_screen`):
//! - `x` in `[-half, +half]` (left → right)
//! - `y` in `[-half, +half]` (**`-half` = sunlit top surface**, **`+half` = dark benthic floor**)

use crate::config::HabitatMode;
use crate::simulation::FastRng;
use rand::Rng;

/// Smooth basalt rock outcrop in the reef terrain. Organisms physically
/// collide with rocks and evolve eyes/steering to navigate around them.
#[derive(Debug, Clone, Copy)]
pub struct RockObstacle {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub seed: f32,
}

/// Hydrothermal mineral vent emitting drifting organic/mineral nutrient plumes.
#[derive(Debug, Clone, Copy)]
pub struct ThermalVent {
    pub x: f32,
    pub y: f32,
    pub strength: f32,
    pub phase: f32,
}

/// Kind of discrete drifting nutrient particle in the water column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum NutrientKind {
    /// Sunlit phytoplankton / algae droplet (emerald-cyan).
    Plankton = 0,
    /// Hydrothermal mineral / chemosynthetic plume particle (warm amber-gold).
    Mineral = 1,
    /// Organic carrion / detritus released when an organism dies (luminous lavender-pearl).
    Carrion = 2,
}

impl NutrientKind {
    pub fn as_f32(self) -> f32 {
        self as u8 as f32
    }
}

/// Discrete organic nutrient droplet drifting along ocean currents.
#[derive(Debug, Clone, Copy)]
pub struct NutrientParticle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub energy: f32,
    pub radius: f32,
    pub kind: NutrientKind,
    pub age: u32,
    pub max_age: u32,
}

/// Complete physical aquatic environment for one simulation world.
#[derive(Debug, Clone)]
pub struct Habitat {
    pub world_size: f32,
    pub mode: HabitatMode,
    pub rocks: Vec<RockObstacle>,
    pub vents: Vec<ThermalVent>,
    pub nutrients: Vec<NutrientParticle>,
    pub max_nutrients: usize,
}

impl Habitat {
    pub fn new(world_size: f32, mode: HabitatMode, rng: &mut FastRng) -> Self {
        let half = world_size * 0.5;
        let mut rocks = Vec::new();
        let mut vents = Vec::new();

        match mode {
            HabitatMode::TidalPool => {
                // Sculpted benthic basalt reef outcrops along the lower half,
                // creating sunlit open shallows above and textured caves/channels below.
                let reef_specs: &[(f32, f32, f32)] = &[
                    (-0.56, 0.44, 0.105),
                    (-0.39, 0.56, 0.082),
                    (-0.14, 0.34, 0.075),
                    (0.18, 0.48, 0.110),
                    (0.37, 0.36, 0.070),
                    (0.58, 0.52, 0.095),
                    (-0.02, 0.70, 0.088),
                ];
                for &(fx, fy, fr) in reef_specs {
                    let jx = rng.random_range(-0.04..0.04);
                    let jy = rng.random_range(-0.03..0.03);
                    rocks.push(RockObstacle {
                        x: (fx + jx) * half,
                        y: (fy + jy) * half,
                        radius: fr * half,
                        seed: rng.random_range(0.0..10.0),
                    });
                }
                vents.push(ThermalVent {
                    x: -0.48 * half,
                    y: 0.72 * half,
                    strength: 1.0,
                    phase: rng.random_range(0.0..std::f32::consts::TAU),
                });
                vents.push(ThermalVent {
                    x: 0.04 * half,
                    y: 0.54 * half,
                    strength: 1.15,
                    phase: rng.random_range(0.0..std::f32::consts::TAU),
                });
                vents.push(ThermalVent {
                    x: 0.48 * half,
                    y: 0.70 * half,
                    strength: 1.0,
                    phase: rng.random_range(0.0..std::f32::consts::TAU),
                });
            }
            HabitatMode::AbyssalGradient => {
                // Central porous basalt ridge dividing sunlit left shallows from dark right abyss,
                // leaving two open migration passes so lineages can colonize & diverge.
                let ridge_specs: &[(f32, f32, f32)] = &[
                    (0.0, -0.68, 0.095),
                    (0.02, -0.46, 0.082),
                    (-0.02, 0.04, 0.095),
                    (0.02, 0.28, 0.085),
                    (-0.01, 0.68, 0.098),
                ];
                for &(fx, fy, fr) in ridge_specs {
                    rocks.push(RockObstacle {
                        x: fx * half,
                        y: fy * half,
                        radius: fr * half,
                        seed: rng.random_range(0.0..10.0),
                    });
                }
                // Rich hydrothermal vents exclusively in the dark right abyss.
                for &fy in &[-0.42f32, 0.05, 0.52] {
                    vents.push(ThermalVent {
                        x: 0.55 * half + rng.random_range(-30.0..30.0),
                        y: fy * half,
                        strength: 1.35,
                        phase: rng.random_range(0.0..std::f32::consts::TAU),
                    });
                }
            }
            HabitatMode::OpenPelagic => {
                // Zero rock barriers; two gentle mid-water upwelling blooms.
                vents.push(ThermalVent {
                    x: -0.35 * half,
                    y: 0.15 * half,
                    strength: 0.9,
                    phase: rng.random_range(0.0..std::f32::consts::TAU),
                });
                vents.push(ThermalVent {
                    x: 0.35 * half,
                    y: -0.15 * half,
                    strength: 0.9,
                    phase: rng.random_range(0.0..std::f32::consts::TAU),
                });
            }
            HabitatMode::PrimordialSoup => {
                // Gentle sunlit tide pool with 3 modest seabed stones and 2 warm vents.
                for &(fx, fy, fr) in &[
                    (-0.42, 0.48, 0.085),
                    (0.08, 0.58, 0.095),
                    (0.48, 0.44, 0.08),
                ] {
                    rocks.push(RockObstacle {
                        x: fx * half,
                        y: fy * half,
                        radius: fr * half,
                        seed: rng.random_range(0.0..10.0),
                    });
                }
                vents.push(ThermalVent {
                    x: -0.20 * half,
                    y: 0.66 * half,
                    strength: 1.1,
                    phase: rng.random_range(0.0..std::f32::consts::TAU),
                });
                vents.push(ThermalVent {
                    x: 0.30 * half,
                    y: 0.62 * half,
                    strength: 1.1,
                    phase: rng.random_range(0.0..std::f32::consts::TAU),
                });
            }
        }

        let mut habitat = Self {
            world_size,
            mode,
            rocks,
            vents,
            nutrients: Vec::with_capacity(320),
            max_nutrients: 260,
        };

        // Pre-seed initial drifting plankton & mineral particles so the dish looks alive on tick 0.
        for _ in 0..170 {
            habitat.spawn_ambient_nutrient(1.0, 1.0, rng);
        }

        habitat
    }

    /// Physical sunlight irradiance at `(x, y)` in `[0.0, 1.0]` before global
    /// sunlight/solar-dimming scaling.
    pub fn sunlight_at(&self, x: f32, y: f32, flow_phase: f32) -> f32 {
        let half = (self.world_size * 0.5).max(1.0);
        let nx = (x / half).clamp(-1.0, 1.0);
        let ny = (y / half).clamp(-1.0, 1.0); // -1 = top surface, +1 = bottom floor

        // Slowly swaying volumetric caustic shafts from the surface.
        let shaft = 0.80
            + 0.20
                * ((nx * 4.2 + ny * 0.65 + flow_phase * 0.9).sin() * 0.6
                    + (nx * 7.5 - flow_phase * 0.6).cos() * 0.4);

        let base = match self.mode {
            HabitatMode::TidalPool => {
                // Strong sunlit euphotic zone in upper half, exponential water attenuation below.
                let depth = ((ny + 1.0) * 0.5).clamp(0.0, 1.0);
                (1.0 - depth * 0.96).powf(1.55)
            }
            HabitatMode::AbyssalGradient => {
                // Bright coral shallows on left (`nx < 0`), pitch-dark abyss on right (`nx > 0`).
                let leftness = ((-nx + 0.18) / 0.55).clamp(0.0, 1.0);
                let smooth = leftness * leftness * (3.0 - 2.0 * leftness);
                0.04 + 0.94 * smooth
            }
            HabitatMode::OpenPelagic => {
                // Broad sunlit patches drifting gently across the open sea.
                let wave = 0.55
                    + 0.35
                        * (nx * 2.1 + flow_phase * 0.5).cos()
                        * (ny * 2.1 - flow_phase * 0.4).cos();
                wave.clamp(0.18, 0.95)
            }
            HabitatMode::PrimordialSoup => {
                // Gently lit upper 70% of the dish.
                let depth = ((ny + 1.0) * 0.5).clamp(0.0, 1.0);
                (1.0 - depth * 0.72).powf(1.15)
            }
        };

        (base * shaft).clamp(0.0, 1.0)
    }

    /// Divergence-free 2D curl-noise ocean current velocity at `(x, y)`.
    pub fn current_at(&self, x: f32, y: f32, flow_phase: f32, strength: f32) -> (f32, f32) {
        if strength <= 1e-4 {
            return (0.0, 0.0);
        }
        let inv = std::f32::consts::TAU / self.world_size.max(1.0);
        let nx = x * inv;
        let ny = y * inv;
        let p1 = flow_phase;
        let p2 = flow_phase * 0.71 + 1.3;
        let p3 = flow_phase * 0.47 + 2.7;
        let u = -((nx + p1).sin() * (ny - p2).sin()) - 0.42 * (2.0 * nx - ny + p3).cos();
        let v = -((nx + p1).cos() * (ny - p2).cos()) - 0.84 * (2.0 * nx - ny + p3).cos();
        let mode_mul = match self.mode {
            HabitatMode::OpenPelagic => 0.24,
            HabitatMode::AbyssalGradient => 0.16,
            HabitatMode::TidalPool => 0.14,
            HabitatMode::PrimordialSoup => 0.11,
        };
        (u * strength * mode_mul, v * strength * mode_mul)
    }

    /// Check if `(x, y)` with `margin` lies inside any basalt rock obstacle.
    pub fn inside_rock(&self, x: f32, y: f32, margin: f32) -> bool {
        self.rocks.iter().any(|r| {
            let dx = x - r.x;
            let dy = y - r.y;
            let limit = r.radius + margin;
            dx * dx + dy * dy < limit * limit
        })
    }

    /// Find an open non-rock spawn point within `[min_x..max_x, min_y..max_y]`.
    pub fn sample_open_point(
        &self,
        min_x: f32,
        max_x: f32,
        min_y: f32,
        max_y: f32,
        margin: f32,
        rng: &mut FastRng,
    ) -> (f32, f32) {
        for _ in 0..24 {
            let x = rng.random_range(min_x..max_x);
            let y = rng.random_range(min_y..max_y);
            if !self.inside_rock(x, y, margin) {
                return (x, y);
            }
        }
        (0.0, -self.world_size * 0.22)
    }

    /// Advance drifting organic nutrients, spawn sunlit plankton & hydrothermal
    /// minerals, and expire stale droplets.
    pub fn update(
        &mut self,
        flow_phase: f32,
        sunlight_scale: f32,
        nutrient_scale: f32,
        current_strength: f32,
        rng: &mut FastRng,
    ) {
        let half = self.world_size * 0.5 - 12.0;

        // Advect existing droplets along currents & keep outside rock outcrops.
        let rocks = &self.rocks;
        let world_size = self.world_size;
        let mode = self.mode;
        let mut i = 0;
        while i < self.nutrients.len() {
            let n = &mut self.nutrients[i];
            n.age += 1;
            if n.age >= n.max_age || n.energy <= 0.5 {
                self.nutrients.swap_remove(i);
                continue;
            }
            let (cx, cy) =
                Self::current_raw(world_size, mode, n.x, n.y, flow_phase, current_strength);
            // Warm hydrothermal mineral plumes drift gently upward before mixing.
            let buoyancy = if n.kind == NutrientKind::Mineral {
                -0.07
            } else {
                0.012
            };
            n.vx = n.vx * 0.92 + cx * 0.35;
            n.vy = n.vy * 0.92 + cy * 0.35 + buoyancy;
            n.x = (n.x + n.vx).clamp(-half, half);
            n.y = (n.y + n.vy).clamp(-half, half);

            for r in rocks {
                let dx = n.x - r.x;
                let dy = n.y - r.y;
                let d2 = dx * dx + dy * dy;
                let min_d = r.radius + n.radius + 2.0;
                if d2 < min_d * min_d && d2 > 1e-4 {
                    let d = d2.sqrt();
                    n.x = r.x + (dx / d) * min_d;
                    n.y = r.y + (dy / d) * min_d;
                }
            }
            i += 1;
        }

        // Replenish sunlit plankton + thermal mineral plumes cleanly toward carrying cap.
        let target = ((self.max_nutrients as f32) * nutrient_scale.clamp(0.15, 2.2))
            .clamp(35.0, 340.0) as usize;
        if self.nutrients.len() < target {
            let deficit = target - self.nutrients.len();
            let spawns = (deficit / 16).clamp(1, 5);
            for _ in 0..spawns {
                self.spawn_ambient_nutrient(sunlight_scale, nutrient_scale, rng);
            }
        }
    }

    fn current_raw(
        world_size: f32,
        mode: HabitatMode,
        x: f32,
        y: f32,
        flow_phase: f32,
        strength: f32,
    ) -> (f32, f32) {
        if strength <= 1e-4 {
            return (0.0, 0.0);
        }
        let inv = std::f32::consts::TAU / world_size.max(1.0);
        let nx = x * inv;
        let ny = y * inv;
        let p1 = flow_phase;
        let p2 = flow_phase * 0.71 + 1.3;
        let p3 = flow_phase * 0.47 + 2.7;
        let u = -((nx + p1).sin() * (ny - p2).sin()) - 0.42 * (2.0 * nx - ny + p3).cos();
        let v = -((nx + p1).cos() * (ny - p2).cos()) - 0.84 * (2.0 * nx - ny + p3).cos();
        let mode_mul = match mode {
            HabitatMode::OpenPelagic => 0.24,
            HabitatMode::AbyssalGradient => 0.16,
            HabitatMode::TidalPool => 0.14,
            HabitatMode::PrimordialSoup => 0.11,
        };
        (u * strength * mode_mul, v * strength * mode_mul)
    }

    fn spawn_ambient_nutrient(
        &mut self,
        sunlight_scale: f32,
        nutrient_scale: f32,
        rng: &mut FastRng,
    ) {
        if self.nutrients.len() >= 360 {
            return;
        }
        let half = self.world_size * 0.46;
        let from_vent = !self.vents.is_empty() && rng.random::<f32>() < 0.42;

        if from_vent {
            let v = self.vents[rng.random_range(0..self.vents.len())];
            let ang = rng.random_range(0.0..std::f32::consts::TAU);
            let dist = rng.random_range(4.0..38.0);
            let x = (v.x + ang.cos() * dist).clamp(-half, half);
            let y = (v.y + ang.sin() * dist - 6.0).clamp(-half, half);
            if !self.inside_rock(x, y, 4.0) {
                self.nutrients.push(NutrientParticle {
                    x,
                    y,
                    vx: rng.random_range(-0.35..0.35),
                    vy: rng.random_range(-0.65..-0.10),
                    energy: (22.0 * v.strength * nutrient_scale.clamp(0.4, 1.8)).clamp(12.0, 42.0),
                    radius: rng.random_range(3.2..4.8),
                    kind: NutrientKind::Mineral,
                    age: 0,
                    max_age: rng.random_range(420..760),
                });
            }
        } else {
            let (min_x, max_x, min_y, max_y) = match self.mode {
                HabitatMode::TidalPool => (-half, half, -half, half * 0.20),
                HabitatMode::AbyssalGradient => (-half, -half * 0.08, -half, half),
                HabitatMode::OpenPelagic | HabitatMode::PrimordialSoup => {
                    (-half, half, -half, half)
                }
            };
            let (x, y) = self.sample_open_point(min_x, max_x, min_y, max_y, 6.0, rng);
            let energy = (18.0 * (0.45 + 0.55 * sunlight_scale) * nutrient_scale.clamp(0.4, 1.8))
                .clamp(10.0, 34.0);
            self.nutrients.push(NutrientParticle {
                x,
                y,
                vx: rng.random_range(-0.2..0.2),
                vy: rng.random_range(-0.15..0.15),
                energy,
                radius: rng.random_range(2.8..4.4),
                kind: NutrientKind::Plankton,
                age: 0,
                max_age: rng.random_range(460..820),
            });
        }
    }

    /// Release nutritious carrion detritus droplets where an organism died.
    pub fn spawn_carrion(&mut self, x: f32, y: f32, total_energy: f32, rng: &mut FastRng) {
        let count = ((total_energy / 22.0).round() as usize).clamp(1, 5);
        let per = (total_energy * 0.65 / count as f32).clamp(10.0, 36.0);
        let half = self.world_size * 0.48;
        for _ in 0..count {
            if self.nutrients.len() >= 380 {
                break;
            }
            let ang = rng.random_range(0.0..std::f32::consts::TAU);
            let dist = rng.random_range(2.0..14.0);
            self.nutrients.push(NutrientParticle {
                x: (x + ang.cos() * dist).clamp(-half, half),
                y: (y + ang.sin() * dist).clamp(-half, half),
                vx: ang.cos() * rng.random_range(0.15..0.55),
                vy: ang.sin() * rng.random_range(0.15..0.55),
                energy: per,
                radius: rng.random_range(3.4..5.2),
                kind: NutrientKind::Carrion,
                age: 0,
                max_age: rng.random_range(320..560),
            });
        }
    }

    /// Drop a burst of interactive organic nutrients where the user clicked.
    pub fn drop_nutrients(&mut self, x: f32, y: f32, count: usize, rng: &mut FastRng) {
        let half = self.world_size * 0.48;
        for _ in 0..count {
            if self.nutrients.len() >= 380 {
                self.nutrients.swap_remove(0);
            }
            let ang = rng.random_range(0.0..std::f32::consts::TAU);
            let dist = rng.random_range(2.0..28.0);
            let px = (x + ang.cos() * dist).clamp(-half, half);
            let py = (y + ang.sin() * dist).clamp(-half, half);
            if self.inside_rock(px, py, 3.0) {
                continue;
            }
            self.nutrients.push(NutrientParticle {
                x: px,
                y: py,
                vx: ang.cos() * rng.random_range(0.1..0.45),
                vy: ang.sin() * rng.random_range(0.1..0.45),
                energy: 26.0,
                radius: rng.random_range(3.6..5.0),
                kind: NutrientKind::Plankton,
                age: 0,
                max_age: 620,
            });
        }
    }
}
