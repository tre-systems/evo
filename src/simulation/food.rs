//! Deterministic drifting food field with biome-aware plankton & hydrothermal
//! mineral patches plus recycled carrion wisps.

use super::rng::{mix_seed, FastRng};
use crate::config::BiomeMode;
use crate::systems::movement::ocean_current;
use rand::{Rng, SeedableRng};

/// Salt for the food-field RNG stream, distinct from every other per-tick stream.
const FOOD_SALT: u64 = 0xF00D_5EED_1234_ABCD;
const BLOOM_FOOD_SALT: u64 = 0xF00D_B100_9876_5432;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PatchKind {
    /// Ambient algae/plankton patch: drifts along ocean currents and regrows.
    Ambient,
    /// Hydrothermal mineral plume (SplitReef pelagic right half / ThermalVents):
    /// rich warm-amber nutrient oasis, stationary or slow-drifting.
    ThermalVent,
    /// User-placed patch: stays put and regrows toward capacity.
    Placed,
    /// Transient carrion burst recycled from a fallen creature: decays and
    /// is grazed down to zero without regrowing, sparking scavenging frenzies.
    Carrion,
}

#[derive(Clone, Debug)]
pub struct FoodPatch {
    pub x: f32,
    pub y: f32,
    /// Falloff radius — the bonus drops smoothly to zero at this distance.
    pub radius: f32,
    /// Current bonus richness at the centre, in [0, `capacity`].
    pub intensity: f32,
    /// Maximum bonus richness this patch regrows toward (or initial carrion peak).
    pub capacity: f32,
    /// Per-patch drift heading (radians); slowly re-rolled so patches wander.
    heading: f32,
    kind: PatchKind,
}

impl FoodPatch {
    pub fn is_carrion(&self) -> bool {
        self.kind == PatchKind::Carrion
    }

    /// Numeric shader visual kind: `0.0` = emerald algae/plankton,
    /// `1.0` = warm amber hydrothermal vent, `2.0` = pale violet-cyan carrion wisp.
    pub fn visual_kind(&self) -> f32 {
        match self.kind {
            PatchKind::Ambient | PatchKind::Placed => 0.0,
            PatchKind::ThermalVent => 1.0,
            PatchKind::Carrion => 2.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct FoodField {
    patches: Vec<FoodPatch>,
    cfg: FoodFieldConfig,
    half_world: f32,
    biome: BiomeMode,
}

#[derive(Clone, Debug)]
pub struct FoodFieldConfig {
    pub patch_count: usize,
    pub patch_radius: f32,
    pub drift_speed: f32,
    pub regen_rate: f32,
    pub graze_rate: f32,
    pub graze_floor: f32,
    pub base: f32,
    pub patch_peak: f32,
}

impl FoodField {
    /// Build the default `BiomeMode::Reef` food field.
    pub fn new(seed: u64, world_size: f32, cfg: FoodFieldConfig) -> Self {
        Self::new_with_biome(seed, world_size, cfg, BiomeMode::Reef)
    }

    /// Build a deterministic food field tailored to `biome`.
    pub fn new_with_biome(
        seed: u64,
        world_size: f32,
        cfg: FoodFieldConfig,
        biome: BiomeMode,
    ) -> Self {
        let half_world = world_size / 2.0;
        let mut rng = FastRng::seed_from_u64(mix_seed(seed, FOOD_SALT, 0));
        let spread = half_world * 0.72;
        let patches = match biome {
            BiomeMode::Reef => (0..cfg.patch_count)
                .map(|_| {
                    let angle = rng.random_range(0.0..std::f32::consts::TAU);
                    let dist = spread * rng.random::<f32>().sqrt();
                    FoodPatch {
                        x: dist * angle.cos(),
                        y: dist * angle.sin(),
                        radius: cfg.patch_radius,
                        intensity: cfg.patch_peak,
                        capacity: cfg.patch_peak,
                        heading: rng.random_range(0.0..std::f32::consts::TAU),
                        kind: PatchKind::Ambient,
                    }
                })
                .collect(),
            BiomeMode::SplitReef => {
                // Left half (x < 0): 6 lush calm coral-lagoon algae gardens.
                // Right half (x > 0): 3 sparse, extra-rich hydrothermal pelagic plumes.
                let mut list = Vec::with_capacity(9);
                for _ in 0..6 {
                    let x = rng.random_range((-half_world * 0.76)..(-half_world * 0.14));
                    let y = rng.random_range((-half_world * 0.66)..(half_world * 0.66));
                    let cap = cfg.patch_peak * 1.15;
                    list.push(FoodPatch {
                        x,
                        y,
                        radius: cfg.patch_radius * 0.95,
                        intensity: cap,
                        capacity: cap,
                        heading: rng.random_range(0.0..std::f32::consts::TAU),
                        kind: PatchKind::Ambient,
                    });
                }
                for i in 0..3 {
                    let x = rng.random_range((half_world * 0.24)..(half_world * 0.74));
                    let y = ((i as f32 - 1.0) * 0.44 + rng.random_range(-0.12..0.12)) * half_world;
                    let cap = cfg.patch_peak * 1.85;
                    list.push(FoodPatch {
                        x,
                        y,
                        radius: cfg.patch_radius * 0.85,
                        intensity: cap,
                        capacity: cap,
                        heading: rng.random_range(0.0..std::f32::consts::TAU),
                        kind: PatchKind::ThermalVent,
                    });
                }
                list
            }
            BiomeMode::ThermalVents => {
                let mut list = Vec::with_capacity(cfg.patch_count.max(5));
                let vent_n = 5usize;
                for i in 0..vent_n {
                    let angle = (i as f32 / vent_n as f32) * std::f32::consts::TAU
                        + rng.random_range(-0.25..0.25);
                    let dist = half_world * rng.random_range(0.24..0.58);
                    let cap = cfg.patch_peak * 1.65;
                    list.push(FoodPatch {
                        x: dist * angle.cos(),
                        y: dist * angle.sin(),
                        radius: cfg.patch_radius * 0.9,
                        intensity: cap,
                        capacity: cap,
                        heading: rng.random_range(0.0..std::f32::consts::TAU),
                        kind: PatchKind::ThermalVent,
                    });
                }
                for _ in 0..3 {
                    let angle = rng.random_range(0.0..std::f32::consts::TAU);
                    let dist = spread * rng.random::<f32>().sqrt();
                    list.push(FoodPatch {
                        x: dist * angle.cos(),
                        y: dist * angle.sin(),
                        radius: cfg.patch_radius * 0.8,
                        intensity: cfg.patch_peak * 0.85,
                        capacity: cfg.patch_peak * 0.85,
                        heading: rng.random_range(0.0..std::f32::consts::TAU),
                        kind: PatchKind::Ambient,
                    });
                }
                list
            }
        };

        Self {
            patches,
            cfg,
            half_world,
            biome,
        }
    }

    /// Advance the field one tick. Deterministic in `(seed, step)`.
    pub fn update(&mut self, seed: u64, step: u32, famine_scale: f32) {
        let bound = self.half_world * 0.82;
        let world_size = self.half_world * 2.0;
        let flow_phase = ((seed & 0xFFFF) as f32 * 0.001) + step as f32 * 0.0035;
        let regen_mult = famine_scale.clamp(0.15, 1.5);

        for (i, p) in self.patches.iter_mut().enumerate() {
            match p.kind {
                PatchKind::Ambient => {
                    let mut hrng =
                        FastRng::seed_from_u64(mix_seed(seed ^ FOOD_SALT, i as u64, step as u64));
                    p.heading += hrng.random_range(-0.18..0.18);
                    let (cu, cv) = ocean_current(p.x, p.y, world_size, flow_phase);
                    p.x += p.heading.cos() * self.cfg.drift_speed + cu * 0.08;
                    p.y += p.heading.sin() * self.cfg.drift_speed + cv * 0.08;

                    // In SplitReef, keep algae gardens inside the left lagoon so
                    // the two biomes preserve a clear geographic selection gradient.
                    let (min_x, max_x) = if self.biome == BiomeMode::SplitReef {
                        (-bound, -self.half_world * 0.12)
                    } else {
                        (-bound, bound)
                    };
                    if p.x < min_x || p.x > max_x {
                        p.x = p.x.clamp(min_x, max_x);
                        p.heading = std::f32::consts::PI - p.heading;
                    }
                    if p.y.abs() > bound {
                        p.y = p.y.clamp(-bound, bound);
                        p.heading = -p.heading;
                    }
                    p.intensity = (p.intensity + p.capacity * self.cfg.regen_rate * regen_mult)
                        .min(p.capacity);
                }
                PatchKind::ThermalVent => {
                    // Hydrothermal plumes sway gently around their seafloor fissure.
                    let mut hrng =
                        FastRng::seed_from_u64(mix_seed(seed ^ FOOD_SALT, i as u64, step as u64));
                    p.heading += hrng.random_range(-0.12..0.12);
                    p.x += p.heading.cos() * self.cfg.drift_speed * 0.35;
                    p.y += p.heading.sin() * self.cfg.drift_speed * 0.35;
                    let (min_x, max_x) = if self.biome == BiomeMode::SplitReef {
                        (self.half_world * 0.18, bound)
                    } else {
                        (-bound, bound)
                    };
                    if p.x < min_x || p.x > max_x {
                        p.x = p.x.clamp(min_x, max_x);
                        p.heading = std::f32::consts::PI - p.heading;
                    }
                    if p.y.abs() > bound {
                        p.y = p.y.clamp(-bound, bound);
                        p.heading = -p.heading;
                    }
                    p.intensity = (p.intensity
                        + p.capacity * self.cfg.regen_rate * 1.15 * regen_mult)
                        .min(p.capacity);
                }
                PatchKind::Placed => {
                    p.intensity = (p.intensity + p.capacity * self.cfg.regen_rate * regen_mult)
                        .min(p.capacity);
                }
                PatchKind::Carrion => {
                    p.intensity *= 0.986;
                }
            }
        }
        self.patches
            .retain(|p| p.kind != PatchKind::Carrion || p.intensity >= p.capacity * 0.05);
    }

    /// Total production a creature at `(x, y)` grazes this tick.
    pub fn gain_at(&self, x: f32, y: f32) -> f32 {
        // In SplitReef, the calm left lagoon has a richer ambient algae mist,
        // while the right pelagic abyss is sparse between thermal plumes.
        let base = match self.biome {
            BiomeMode::SplitReef => {
                let pelagic = ((x / (self.half_world * 0.24)) * 0.5 + 0.5).clamp(0.0, 1.0);
                self.cfg.base * (1.28 - pelagic * 0.72)
            }
            BiomeMode::ThermalVents => self.cfg.base * 0.85,
            BiomeMode::Reef => self.cfg.base,
        };
        base + self.patch_gain_at(x, y)
    }

    /// Patch-only bonus gain (used for food gradient seeking).
    pub fn patch_gain_at(&self, x: f32, y: f32) -> f32 {
        let mut gain = 0.0;
        for p in &self.patches {
            let dx = x - p.x;
            let dy = y - p.y;
            let d2 = dx * dx + dy * dy;
            let r2 = p.radius * p.radius;
            if d2 < r2 {
                let t = 1.0 - d2 / r2;
                gain += p.intensity * t * t;
            }
        }
        gain
    }

    pub fn graze(&mut self, x: f32, y: f32, amount: f32) {
        if amount <= 0.0 {
            return;
        }
        for p in &mut self.patches {
            let dx = x - p.x;
            let dy = y - p.y;
            let d2 = dx * dx + dy * dy;
            let r2 = p.radius * p.radius;
            if d2 < r2 {
                let t = 1.0 - d2 / r2;
                let floor = if p.kind == PatchKind::Carrion {
                    0.0
                } else {
                    p.capacity * self.cfg.graze_floor
                };
                let rate = if p.kind == PatchKind::Carrion {
                    self.cfg.graze_rate * 2.2
                } else {
                    self.cfg.graze_rate
                };
                p.intensity = (p.intensity - amount * rate * t * t).max(floor);
            }
        }
    }

    /// Refill all existing patches and drop fresh nutrient blooms (Nutrient Bloom shock).
    pub fn bloom_nutrients(&mut self, seed: u64, step: u32) {
        for p in &mut self.patches {
            if p.kind != PatchKind::Carrion {
                p.intensity = p.capacity;
            }
        }
        let mut rng = FastRng::seed_from_u64(mix_seed(seed, BLOOM_FOOD_SALT, step as u64));
        let spread = self.half_world * 0.65;
        for _ in 0..3 {
            let angle = rng.random_range(0.0..std::f32::consts::TAU);
            let dist = spread * rng.random::<f32>().sqrt();
            self.drop_food(dist * angle.cos(), dist * angle.sin());
        }
    }

    /// Strip patch intensities down (called when a Famine shock triggers).
    pub fn trigger_famine_depletion(&mut self) {
        for p in &mut self.patches {
            if p.kind != PatchKind::Carrion {
                p.intensity *= 0.22;
            }
        }
    }

    pub fn drop_food(&mut self, x: f32, y: f32) {
        const MAX_PLACED: usize = 16;
        if self
            .patches
            .iter()
            .filter(|p| p.kind == PatchKind::Placed)
            .count()
            >= MAX_PLACED
        {
            if let Some(i) = self
                .patches
                .iter()
                .position(|p| p.kind == PatchKind::Placed)
            {
                self.patches.remove(i);
            }
        }
        let cap = self.cfg.patch_peak * 1.5;
        let b = self.half_world;
        self.patches.push(FoodPatch {
            x: x.clamp(-b, b),
            y: y.clamp(-b, b),
            radius: self.cfg.patch_radius * 0.65,
            intensity: cap,
            capacity: cap,
            heading: 0.0,
            kind: PatchKind::Placed,
        });
    }

    pub fn drop_carrion(&mut self, x: f32, y: f32, richness_scale: f32) {
        const MAX_CARRION: usize = 10;
        let radius = (self.cfg.patch_radius * 0.28).max(15.0);
        let cap = self.cfg.patch_peak * 0.85 * richness_scale.clamp(0.45, 1.4);
        if cap <= 0.0 {
            return;
        }
        let b = self.half_world;
        let cx = x.clamp(-b, b);
        let cy = y.clamp(-b, b);

        let merge_r2 = (radius * 0.85).powi(2);
        for p in &mut self.patches {
            if p.kind == PatchKind::Carrion {
                let d2 = (p.x - cx).powi(2) + (p.y - cy).powi(2);
                if d2 < merge_r2 {
                    p.intensity = (p.intensity + cap * 0.5).min(p.capacity);
                    return;
                }
            }
        }

        if self
            .patches
            .iter()
            .filter(|p| p.kind == PatchKind::Carrion)
            .count()
            >= MAX_CARRION
        {
            if let Some(i) = self
                .patches
                .iter()
                .position(|p| p.kind == PatchKind::Carrion)
            {
                self.patches.remove(i);
            }
        }
        self.patches.push(FoodPatch {
            x: cx,
            y: cy,
            radius,
            intensity: cap,
            capacity: cap,
            heading: 0.0,
            kind: PatchKind::Carrion,
        });
    }

    pub fn set_dynamics(&mut self, regen_rate: f32, graze_rate: f32, graze_floor: f32) {
        self.cfg.regen_rate = regen_rate.max(0.0);
        self.cfg.graze_rate = graze_rate.max(0.0);
        self.cfg.graze_floor = graze_floor.clamp(0.0, 1.0);
    }

    pub fn patches(&self) -> &[FoodPatch] {
        &self.patches
    }
}

#[cfg(test)]
mod tests;
