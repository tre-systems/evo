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
use serde::{Deserialize, Serialize};

/// Smooth basalt rock outcrop in the reef terrain. Organisms physically
/// collide with rocks and evolve eyes/steering to navigate around them.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RockObstacle {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub seed: f32,
}

/// Hydrothermal mineral vent emitting drifting organic/mineral nutrient plumes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ThermalVent {
    pub x: f32,
    pub y: f32,
    pub strength: f32,
    pub phase: f32,
}

/// Kind of discrete drifting nutrient particle in the water column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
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
    pub phase: f32,
    /// `0` = live & edible; `1..=ABSORB_TICKS` = smoothly curving into eater / dissolving.
    pub fade_ticks: u8,
    pub eater_id: u32,
    pub eater_cell: u8,
    pub absorb_x: f32,
    pub absorb_y: f32,
}

pub const SPAWN_FADE_TICKS: u32 = 28;
pub const EXPIRE_FADE_TICKS: u32 = 44;
pub const ABSORB_TICKS: u8 = 12;

#[inline]
fn smoothstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl NutrientParticle {
    /// Smooth `[0, 1]` spawn/expiry/absorption lifecycle envelope so droplets never pop in or out.
    #[inline]
    pub fn visual_envelope(&self) -> f32 {
        let spawn = smoothstep01(self.age as f32 / SPAWN_FADE_TICKS as f32);
        let remain = self.max_age.saturating_sub(self.age) as f32;
        let expire = smoothstep01(remain / EXPIRE_FADE_TICKS as f32);
        let absorb = if self.fade_ticks > 0 {
            smoothstep01(1.0 - self.fade_ticks as f32 / ABSORB_TICKS as f32)
        } else {
            1.0
        };
        (spawn * expire * absorb).clamp(0.0, 1.0)
    }
}

/// Resolution of the square Eulerian chemical plume diffusion grid (`PLUME_N × PLUME_N`).
pub const PLUME_N: usize = 24;
/// Period in ticks of the gentle natural diurnal irradiance & upwelling cycle.
pub const DIURNAL_PERIOD_TICKS: f32 = 1800.0;

/// Sinusoidal diurnal irradiance multiplier in `[0.20, 1.0]`.
#[inline]
pub fn diurnal_factor(step: u32) -> f32 {
    0.60 + 0.40 * (step as f32 * std::f32::consts::TAU / DIURNAL_PERIOD_TICKS).cos()
}

/// Complete physical aquatic environment for one simulation world.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Habitat {
    pub world_size: f32,
    pub mode: HabitatMode,
    pub rocks: Vec<RockObstacle>,
    pub vents: Vec<ThermalVent>,
    pub nutrients: Vec<NutrientParticle>,
    pub max_nutrients: usize,
    food_plume: Vec<f32>,
    alarm_plume: Vec<f32>,
    #[serde(skip)]
    scratch_food: Vec<f32>,
    #[serde(skip)]
    scratch_alarm: Vec<f32>,
    #[serde(skip)]
    rock_mask: Vec<bool>,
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
            nutrients: Vec::with_capacity(340),
            max_nutrients: 300,
            food_plume: vec![0.0; PLUME_N * PLUME_N],
            alarm_plume: vec![0.0; PLUME_N * PLUME_N],
            scratch_food: vec![0.0; PLUME_N * PLUME_N],
            scratch_alarm: vec![0.0; PLUME_N * PLUME_N],
            rock_mask: vec![false; PLUME_N * PLUME_N],
        };
        habitat.rebuild_rock_mask();

        // Pre-seed initial drifting plankton & mineral particles so the dish looks alive on tick 0
        // (start past the spawn fade-in window so they don't all pulse in simultaneously).
        for _ in 0..200 {
            habitat.spawn_ambient_nutrient(1.0, 1.0, 1.0, rng);
            if let Some(n) = habitat.nutrients.last_mut() {
                let offset = ((n.phase / std::f32::consts::TAU) * 180.0) as u32;
                n.age = (SPAWN_FADE_TICKS + offset).min(n.max_age / 2);
            }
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
        Self::current_raw(self.world_size, self.mode, x, y, flow_phase, strength)
    }

    /// Return `true` if the straight sightline segment `(x0, y0) -> (x1, y1)` is
    /// occluded by any basalt rock obstacle.
    pub fn line_occluded_by_rock(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        let vx = x1 - x0;
        let vy = y1 - y0;
        let seg_len_sq = vx * vx + vy * vy;
        if seg_len_sq <= 1e-4 {
            return false;
        }
        let inv_len_sq = 1.0 / seg_len_sq;
        for r in &self.rocks {
            let t = (((r.x - x0) * vx + (r.y - y0) * vy) * inv_len_sq).clamp(0.0, 1.0);
            let px = x0 + vx * t;
            let py = y0 + vy * t;
            let dx = r.x - px;
            let dy = r.y - py;
            if dx * dx + dy * dy < r.radius * r.radius {
                return true;
            }
        }
        false
    }

    /// Deposit chemical food scent into the Eulerian plume grid.
    #[inline]
    pub fn deposit_food_plume(&mut self, x: f32, y: f32, amount: f32) {
        if !x.is_finite() || !y.is_finite() || !amount.is_finite() || amount <= 0.0 {
            return;
        }
        let idx = self.plume_index(x, y);
        if self.rock_mask[idx] {
            return;
        }
        let cur = if self.food_plume[idx].is_finite() {
            self.food_plume[idx].max(0.0)
        } else {
            0.0
        };
        self.food_plume[idx] = (cur + amount).clamp(0.0, 4.0);
    }

    /// Deposit wounded-prey / lysis alarm scent into the Eulerian plume grid.
    #[inline]
    pub fn deposit_alarm_plume(&mut self, x: f32, y: f32, amount: f32) {
        if !x.is_finite() || !y.is_finite() || !amount.is_finite() || amount <= 0.0 {
            return;
        }
        let idx = self.plume_index(x, y);
        if self.rock_mask[idx] {
            return;
        }
        let cur = if self.alarm_plume[idx].is_finite() {
            self.alarm_plume[idx].max(0.0)
        } else {
            0.0
        };
        self.alarm_plume[idx] = (cur + amount).clamp(0.0, 4.0);
    }

    /// Sample food plume gradient `(gx, gy)` and local value at `(x, y)` with bilinear interpolation.
    #[inline]
    pub fn sample_food_plume(&self, x: f32, y: f32) -> (f32, f32, f32) {
        self.sample_plume_field(&self.food_plume, x, y)
    }

    /// Sample wounded-prey / lysis alarm plume gradient `(gx, gy)` and local value at `(x, y)`.
    #[inline]
    pub fn sample_alarm_plume(&self, x: f32, y: f32) -> (f32, f32, f32) {
        self.sample_plume_field(&self.alarm_plume, x, y)
    }

    fn rebuild_rock_mask(&mut self) {
        let half = (self.world_size * 0.5).max(1.0);
        for iy in 0..PLUME_N {
            let cy = ((iy as f32 + 0.5) / PLUME_N as f32 - 0.5) * 2.0 * half;
            for ix in 0..PLUME_N {
                let cx = ((ix as f32 + 0.5) / PLUME_N as f32 - 0.5) * 2.0 * half;
                self.rock_mask[iy * PLUME_N + ix] = self.inside_rock(cx, cy, 0.0);
            }
        }
    }

    /// Validate deserialized habitat fields and rebuild skipped scratch/mask buffers.
    pub(crate) fn rehydrate(&mut self) -> Result<(), String> {
        let n2 = PLUME_N * PLUME_N;
        if !self.world_size.is_finite()
            || !(crate::config::MIN_WORLD_SIZE..=crate::config::MAX_WORLD_SIZE)
                .contains(&self.world_size)
        {
            return Err("Snapshot world_size is out of range".to_string());
        }
        if self.food_plume.len() != n2 || self.alarm_plume.len() != n2 {
            return Err("Snapshot plume grid size mismatch".to_string());
        }
        if self.rocks.len() > 64 || self.vents.len() > 16 || self.nutrients.len() > 1200 {
            return Err("Snapshot habitat entity count exceeds safe bounds".to_string());
        }
        if self.rocks.iter().any(|r| {
            !r.x.is_finite() || !r.y.is_finite() || !r.radius.is_finite() || !r.seed.is_finite()
        }) || self.vents.iter().any(|v| {
            !v.x.is_finite() || !v.y.is_finite() || !v.strength.is_finite() || !v.phase.is_finite()
        }) || self.nutrients.iter().any(|n| {
            !n.x.is_finite()
                || !n.y.is_finite()
                || !n.vx.is_finite()
                || !n.vy.is_finite()
                || !n.energy.is_finite()
                || !n.radius.is_finite()
                || !n.phase.is_finite()
                || !n.absorb_x.is_finite()
                || !n.absorb_y.is_finite()
        }) || self.food_plume.iter().any(|v| !v.is_finite())
            || self.alarm_plume.iter().any(|v| !v.is_finite())
        {
            return Err("Snapshot habitat contains non-finite numbers".to_string());
        }
        self.max_nutrients = self.max_nutrients.clamp(20, 1200);
        self.scratch_food = vec![0.0; n2];
        self.scratch_alarm = vec![0.0; n2];
        self.rock_mask = vec![false; n2];
        self.rebuild_rock_mask();
        Ok(())
    }

    fn plume_coords_f(&self, x: f32, y: f32) -> (f32, f32) {
        let half = (self.world_size * 0.5).max(1.0);
        let max_idx = (PLUME_N - 1) as f32;
        let u = ((x / half) * 0.5 + 0.5).clamp(0.0, 1.0);
        let v = ((y / half) * 0.5 + 0.5).clamp(0.0, 1.0);
        let gx = (u * PLUME_N as f32 - 0.5).clamp(0.0, max_idx);
        let gy = (v * PLUME_N as f32 - 0.5).clamp(0.0, max_idx);
        (gx, gy)
    }

    fn plume_index(&self, x: f32, y: f32) -> usize {
        let (gx, gy) = self.plume_coords_f(x, y);
        let ix = (gx.round() as usize).min(PLUME_N - 1);
        let iy = (gy.round() as usize).min(PLUME_N - 1);
        iy * PLUME_N + ix
    }

    #[inline]
    fn bilinear_sample(field: &[f32], gx: f32, gy: f32) -> f32 {
        let x0 = (gx.floor() as usize).min(PLUME_N - 1);
        let y0 = (gy.floor() as usize).min(PLUME_N - 1);
        let x1 = (x0 + 1).min(PLUME_N - 1);
        let y1 = (y0 + 1).min(PLUME_N - 1);
        let tx = (gx - x0 as f32).clamp(0.0, 1.0);
        let ty = (gy - y0 as f32).clamp(0.0, 1.0);
        let s = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let c00 = s(field[y0 * PLUME_N + x0]);
        let c10 = s(field[y0 * PLUME_N + x1]);
        let c01 = s(field[y1 * PLUME_N + x0]);
        let c11 = s(field[y1 * PLUME_N + x1]);
        let top = c00 + (c10 - c00) * tx;
        let bot = c01 + (c11 - c01) * tx;
        top + (bot - top) * ty
    }

    fn sample_plume_field(&self, field: &[f32], x: f32, y: f32) -> (f32, f32, f32) {
        if !x.is_finite() || !y.is_finite() {
            return (0.0, 0.0, 0.0);
        }
        let max_idx = (PLUME_N - 1) as f32;
        let (gx, gy) = self.plume_coords_f(x, y);
        let xm = (gx - 1.0).max(0.0);
        let xp = (gx + 1.0).min(max_idx);
        let ym = (gy - 1.0).max(0.0);
        let yp = (gy + 1.0).min(max_idx);
        let span_x = (xp - xm).max(1e-3);
        let span_y = (yp - ym).max(1e-3);
        let grad_x =
            (Self::bilinear_sample(field, xp, gy) - Self::bilinear_sample(field, xm, gy)) / span_x;
        let grad_y =
            (Self::bilinear_sample(field, gx, yp) - Self::bilinear_sample(field, gx, ym)) / span_y;
        let val = Self::bilinear_sample(field, gx, gy);
        (grad_x, grad_y, val)
    }

    fn diffuse_plumes(&mut self) {
        // 4-neighbor Neumann rock-masked diffusion + gentle decay with NaN sanitization.
        let diff = 0.32f32;
        let keep_food = 0.985f32;
        let keep_alarm = 0.955f32;
        let san = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 4.0)
            } else {
                0.0
            }
        };

        for y in 0..PLUME_N {
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(PLUME_N - 1);
            let row = y * PLUME_N;
            for x in 0..PLUME_N {
                let idx = row + x;
                if self.rock_mask[idx] {
                    self.scratch_food[idx] = 0.0;
                    self.scratch_alarm[idx] = 0.0;
                    continue;
                }
                let x0 = x.saturating_sub(1);
                let x1 = (x + 1).min(PLUME_N - 1);
                let f_c = san(self.food_plume[idx]);
                let a_c = san(self.alarm_plume[idx]);
                let mut f_sum = 0.0f32;
                let mut a_sum = 0.0f32;
                let mut n_cnt = 0.0f32;
                for (nx, ny) in [(x0, y), (x1, y), (x, y0), (x, y1)] {
                    if nx == x && ny == y {
                        continue;
                    }
                    let n_idx = ny * PLUME_N + nx;
                    if !self.rock_mask[n_idx] {
                        f_sum += san(self.food_plume[n_idx]);
                        a_sum += san(self.alarm_plume[n_idx]);
                        n_cnt += 1.0;
                    }
                }
                let (f_avg, a_avg) = if n_cnt > 0.0 {
                    (f_sum / n_cnt, a_sum / n_cnt)
                } else {
                    (f_c, a_c)
                };
                self.scratch_food[idx] = san((f_c + (f_avg - f_c) * diff) * keep_food);
                self.scratch_alarm[idx] = san((a_c + (a_avg - a_c) * diff) * keep_alarm);
            }
        }
        std::mem::swap(&mut self.food_plume, &mut self.scratch_food);
        std::mem::swap(&mut self.alarm_plume, &mut self.scratch_alarm);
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

    /// Advance drifting organic nutrients, chemical plumes, sunlit plankton &
    /// hydrothermal minerals, and expire stale droplets.
    pub fn update(
        &mut self,
        flow_phase: f32,
        sunlight_scale: f32,
        nutrient_scale: f32,
        current_strength: f32,
        upwelling_mul: f32,
        rng: &mut FastRng,
    ) {
        let half = self.world_size * 0.5 - 12.0;

        // Advect existing droplets along currents & keep outside rock outcrops and walls.
        let rocks = &self.rocks;
        let world_size = self.world_size;
        let mode = self.mode;
        let mut i = 0;
        while i < self.nutrients.len() {
            let n = &mut self.nutrients[i];
            if n.fade_ticks > 0 {
                n.fade_ticks = n.fade_ticks.saturating_add(1);
                if n.fade_ticks >= ABSORB_TICKS {
                    self.nutrients.swap_remove(i);
                    continue;
                }
                // Pull absorbed droplet smoothly into the eating cell membrane as it shrinks.
                n.x += (n.absorb_x - n.x) * 0.28;
                n.y += (n.absorb_y - n.y) * 0.28;
                n.age = n.age.saturating_add(1);
                i += 1;
                continue;
            }
            n.age += 1;
            if n.age >= n.max_age || n.energy <= 0.5 {
                self.nutrients.swap_remove(i);
                continue;
            }
            let (cx, cy) =
                Self::current_raw(world_size, mode, n.x, n.y, flow_phase, current_strength);
            // Organic turbulent eddy flutter breaks up vertical vent trains & wall beads.
            let flutter_t = n.age as f32 * 0.085 + n.phase;
            let (eddy_x, eddy_y) = if n.kind == NutrientKind::Mineral {
                let wx = flutter_t.sin() * 0.14 + (flutter_t * 2.13 + n.y * 0.025).cos() * 0.07;
                let wy = -0.055 + (flutter_t * 1.47 + n.x * 0.02).sin() * 0.035;
                (wx, wy)
            } else {
                let wx = (flutter_t * 0.65).sin() * 0.022;
                let wy = 0.010 + (flutter_t * 0.55).cos() * 0.014;
                (wx, wy)
            };
            n.vx = n.vx * 0.90 + cx * 0.45 + eddy_x;
            n.vy = n.vy * 0.90 + cy * 0.45 + eddy_y;

            // Gentle inward cushion band near glass walls prevents straight bead lines.
            let wall_band = 24.0f32;
            if n.x < -half + wall_band {
                let t = ((-half + wall_band - n.x) / wall_band).clamp(0.0, 1.0);
                n.vx += 0.06 * t + (flutter_t * 1.7).cos() * 0.02;
            } else if n.x > half - wall_band {
                let t = ((n.x - (half - wall_band)) / wall_band).clamp(0.0, 1.0);
                n.vx -= 0.06 * t + (flutter_t * 1.7).cos() * 0.02;
            }
            if n.y < -half + wall_band {
                let t = ((-half + wall_band - n.y) / wall_band).clamp(0.0, 1.0);
                n.vy += 0.06 * t + (flutter_t * 1.9).sin() * 0.02;
            } else if n.y > half - wall_band {
                let t = ((n.y - (half - wall_band)) / wall_band).clamp(0.0, 1.0);
                n.vy -= 0.06 * t + (flutter_t * 1.9).sin() * 0.02;
            }

            let spd_sq = n.vx * n.vx + n.vy * n.vy;
            if spd_sq > 2.2 * 2.2 {
                let s = 2.2 / spd_sq.sqrt();
                n.vx *= s;
                n.vy *= s;
            }
            n.x += n.vx;
            n.y += n.vy;
            if n.x < -half {
                n.x = -half + (n.phase.sin().abs() * 3.5);
                n.vx = n.vx.abs() * 0.45 + 0.04;
            } else if n.x > half {
                n.x = half - (n.phase.sin().abs() * 3.5);
                n.vx = -n.vx.abs() * 0.45 - 0.04;
            }
            if n.y < -half {
                n.y = -half + (n.phase.cos().abs() * 3.5);
                n.vy = n.vy.abs() * 0.45 + 0.04;
            } else if n.y > half {
                n.y = half - (n.phase.cos().abs() * 3.5);
                n.vy = -n.vy.abs() * 0.45 - 0.04;
            }

            for r in rocks {
                let dx = n.x - r.x;
                let dy = n.y - r.y;
                let d2 = dx * dx + dy * dy;
                let min_d = r.radius + n.radius + 2.0;
                if d2 < min_d * min_d {
                    let (nx, ny) = if d2 > 1e-4 {
                        let d = d2.sqrt();
                        (dx / d, dy / d)
                    } else {
                        (r.seed.cos(), r.seed.sin())
                    };
                    n.x = r.x + nx * min_d;
                    n.y = r.y + ny * min_d;
                }
            }
            // Re-clamp against basin walls after rock push.
            n.x = n.x.clamp(-half, half);
            n.y = n.y.clamp(-half, half);
            i += 1;
        }

        // Emit subtle scent from live nutrient particles into the food plume field.
        // Alarm plume is reserved strictly for bite wounds and kill lysis!
        for idx in 0..self.nutrients.len() {
            let n = self.nutrients[idx];
            if n.fade_ticks > 0 {
                continue;
            }
            match n.kind {
                NutrientKind::Carrion => self.deposit_food_plume(n.x, n.y, 0.14),
                NutrientKind::Mineral => self.deposit_food_plume(n.x, n.y, 0.06),
                NutrientKind::Plankton => self.deposit_food_plume(n.x, n.y, 0.045),
            }
        }
        self.diffuse_plumes();

        // Replenish sunlit plankton + thermal mineral plumes cleanly toward carrying cap.
        let target = ((self.max_nutrients as f32) * nutrient_scale.clamp(0.15, 2.2))
            .clamp(35.0, 340.0) as usize;
        if self.nutrients.len() < target {
            let deficit = target - self.nutrients.len();
            let spawns = (deficit / 12).clamp(1, 7);
            for _ in 0..spawns {
                self.spawn_ambient_nutrient(sunlight_scale, nutrient_scale, upwelling_mul, rng);
            }
        }
    }

    pub fn current_raw(
        world_size: f32,
        mode: HabitatMode,
        x: f32,
        y: f32,
        flow_phase: f32,
        strength: f32,
    ) -> (f32, f32) {
        if !strength.is_finite()
            || strength <= 1e-4
            || !world_size.is_finite()
            || !x.is_finite()
            || !y.is_finite()
            || !flow_phase.is_finite()
        {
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
        upwelling_mul: f32,
        rng: &mut FastRng,
    ) {
        if self.nutrients.len() >= 360 {
            return;
        }
        let sun = if sunlight_scale.is_finite() {
            sunlight_scale.max(0.0)
        } else {
            1.0
        };
        let nut = if nutrient_scale.is_finite() {
            nutrient_scale.clamp(0.4, 1.8)
        } else {
            1.0
        };
        let upwell = if upwelling_mul.is_finite() {
            upwelling_mul.clamp(0.5, 2.5)
        } else {
            1.0
        };
        let half = self.world_size * 0.46;
        let vent_prob = (0.42 * upwell).clamp(0.25, 0.72);
        let from_vent = !self.vents.is_empty() && rng.random::<f32>() < vent_prob;

        if from_vent {
            let v = self.vents[rng.random_range(0..self.vents.len())];
            let ang = rng.random_range(0.0..std::f32::consts::TAU);
            let dist = rng.random_range(6.0..52.0);
            let x = (v.x + ang.cos() * dist).clamp(-half, half);
            let y = (v.y + ang.sin() * dist - 6.0).clamp(-half, half);
            if !self.inside_rock(x, y, 4.0) {
                let raw_e = 28.0 * v.strength * upwell * nut;
                let energy = if raw_e.is_finite() {
                    raw_e.clamp(14.0, 52.0)
                } else {
                    28.0
                };
                self.nutrients.push(NutrientParticle {
                    x,
                    y,
                    vx: rng.random_range(-0.55..0.55),
                    vy: rng.random_range(-0.55..0.05),
                    energy,
                    radius: rng.random_range(3.2..4.8),
                    kind: NutrientKind::Mineral,
                    age: 0,
                    max_age: rng.random_range(420..760),
                    phase: rng.random_range(0.0..std::f32::consts::TAU),
                    fade_ticks: 0,
                    eater_id: 0,
                    eater_cell: 0,
                    absorb_x: x,
                    absorb_y: y,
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
            let raw_e = 24.0 * (0.45 + 0.55 * sun) * nut;
            let energy = if raw_e.is_finite() {
                raw_e.clamp(12.0, 40.0)
            } else {
                24.0
            };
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
                phase: rng.random_range(0.0..std::f32::consts::TAU),
                fade_ticks: 0,
                eater_id: 0,
                eater_cell: 0,
                absorb_x: x,
                absorb_y: y,
            });
        }
    }

    /// Release nutritious carrion detritus droplets where an organism died or bled.
    pub fn spawn_carrion(&mut self, x: f32, y: f32, total_energy: f32, rng: &mut FastRng) {
        if !x.is_finite() || !y.is_finite() || !total_energy.is_finite() || total_energy <= 0.0 {
            return;
        }
        let count = ((total_energy / 22.0).round() as usize).clamp(1, 5);
        let per = (total_energy / count as f32).clamp(4.0, 36.0);
        let half = self.world_size * 0.48;
        self.deposit_food_plume(x, y, 0.9);
        for _ in 0..count {
            if self.nutrients.len() >= 380 {
                break;
            }
            let ang = rng.random_range(0.0..std::f32::consts::TAU);
            let dist = rng.random_range(2.0..14.0);
            let px = (x + ang.cos() * dist).clamp(-half, half);
            let py = (y + ang.sin() * dist).clamp(-half, half);
            if self.inside_rock(px, py, 2.0) {
                continue;
            }
            self.nutrients.push(NutrientParticle {
                x: px,
                y: py,
                vx: ang.cos() * rng.random_range(0.15..0.55),
                vy: ang.sin() * rng.random_range(0.15..0.55),
                energy: per,
                radius: rng.random_range(3.4..5.2),
                kind: NutrientKind::Carrion,
                age: 0,
                max_age: rng.random_range(320..560),
                phase: rng.random_range(0.0..std::f32::consts::TAU),
                fade_ticks: 0,
                eater_id: 0,
                eater_cell: 0,
                absorb_x: px,
                absorb_y: py,
            });
        }
    }

    /// Drop a burst of interactive organic nutrients where the user clicked.
    pub fn drop_nutrients(&mut self, x: f32, y: f32, count: usize, rng: &mut FastRng) {
        let half = self.world_size * 0.48;
        self.deposit_food_plume(x, y, 1.4);
        for _ in 0..count {
            if self.nutrients.len() >= 380 {
                // Prefer evicting an already-absorbing or oldest expiring droplet rather than popping a fresh one.
                let victim = self
                    .nutrients
                    .iter()
                    .enumerate()
                    .find(|(_, p)| p.fade_ticks > 0)
                    .map(|(i, _)| i)
                    .or_else(|| {
                        self.nutrients
                            .iter()
                            .enumerate()
                            .max_by_key(|(_, p)| p.age)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                self.nutrients.swap_remove(victim);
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
                phase: rng.random_range(0.0..std::f32::consts::TAU),
                fade_ticks: 0,
                eater_id: 0,
                eater_cell: 0,
                absorb_x: px,
                absorb_y: py,
            });
        }
    }
}
