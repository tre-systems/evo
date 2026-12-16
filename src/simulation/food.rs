//! Deterministic drifting food field.
//!
//! Primary production is no longer spread uniformly across the world. It is
//! split into a thin uniform *base* everywhere plus a small set of drifting
//! [`FoodPatch`]es that wander, regenerate, and deplete as creatures graze them.
//! This gives the field *places worth moving to* — persistent gathering spots
//! that drift slowly, get grazed down when crowded, and regrow — so the
//! population visibly migrates and aggregates instead of sitting in a uniform
//! glow, while the base keeps between-patch creatures alive so the ecosystem
//! stays stable.
//!
//! Carrying capacity is preserved by *concentrating* the same production in
//! space, not removing it: the base plus the spatial average of the patches sum
//! to the old uniform `ambient_energy_gain` (see `Simulation::food_field_config`).
//!
//! Everything here is a pure function of the run seed + tick (via
//! [`mix_seed`](super::rng::mix_seed) / [`FastRng`]), so a run still reproduces
//! bit-for-bit. The field is updated once per tick in the serial phase and then
//! read immutably by the parallel per-entity compute.

use super::rng::{mix_seed, FastRng};
use crate::systems::movement::ocean_current;
use rand::{Rng, SeedableRng};

/// Salt for the food-field RNG stream, distinct from every other per-tick stream.
const FOOD_SALT: u64 = 0xF00D_5EED_1234_ABCD;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PatchKind {
    /// Ambient patch: drifts along ocean currents and regrows toward capacity.
    Ambient,
    /// User-placed patch: stays put and regrows toward capacity.
    Placed,
    /// Transient carrion burst recycled from a dead/eaten creature: decays and
    /// is grazed down to zero without regrowing, sparking scavenging frenzies.
    Carrion,
}

/// A single circular nourishment patch sitting on top of the uniform base.
/// `intensity` is the patch's current bonus richness at its centre (energy per
/// tick a creature grazes there, above the base); ambient/placed patches regrow
/// toward `capacity`, while carrion bursts decay as they are scavenged.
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
}

/// The whole food field: a uniform base plus a fixed-size set of patches, with
/// the tuning that drives their drift, regrowth, and grazing depletion.
#[derive(Clone, Debug)]
pub struct FoodField {
    patches: Vec<FoodPatch>,
    cfg: FoodFieldConfig,
    half_world: f32,
}

/// Tuning for the food field, derived from the live config in
/// [`Simulation::food_field_config`](crate::simulation::Simulation).
#[derive(Clone, Debug)]
pub struct FoodFieldConfig {
    pub patch_count: usize,
    pub patch_radius: f32,
    pub drift_speed: f32,
    /// Regrowth per tick as a *fraction of capacity* (scale-invariant): a richer
    /// patch refills proportionally faster.
    pub regen_rate: f32,
    pub graze_rate: f32,
    /// Lowest fraction of capacity grazing can strip a patch to (0..1). A low
    /// floor lets a crowded patch crash to near-empty (driving the boom/bust),
    /// while still leaving a faint gradient for creatures to find it.
    pub graze_floor: f32,
    /// Uniform production everywhere (energy/tick), keeping between-patch
    /// creatures alive so the population stays stable.
    pub base: f32,
    /// Bonus production at the centre of a full patch (energy/tick), on top of
    /// the base. Patch count × radius × this are balanced so the world-average
    /// production matches the old uniform field.
    pub patch_peak: f32,
}

impl FoodField {
    /// Build the initial field from the seed: patches scattered uniformly across
    /// the playable area, each starting at full intensity.
    pub fn new(seed: u64, world_size: f32, cfg: FoodFieldConfig) -> Self {
        let half_world = world_size / 2.0;
        let mut rng = FastRng::seed_from_u64(mix_seed(seed, FOOD_SALT, 0));
        // Keep patches inside the interior the creatures actually roam (the edge
        // repulsion holds them off the rim), so food never strands at the wall.
        let spread = half_world * 0.7;
        let patches = (0..cfg.patch_count)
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
            .collect();
        Self {
            patches,
            cfg,
            half_world,
        }
    }

    /// Advance the field one tick: each patch wanders slowly and continuously and
    /// regrows toward capacity in place. Patches are *persistent* gathering spots
    /// that migrate gradually (the drift) and pulse richer/poorer (regrowth vs the
    /// grazing depletion applied in the apply phase) — so creatures can actually
    /// pile up on a spot, follow it as it drifts, and move on when it is grazed
    /// down. Deterministic in (seed, step).
    pub fn update(&mut self, seed: u64, step: u32) {
        let bound = self.half_world * 0.82;
        let world_size = self.half_world * 2.0;
        let flow_phase = ((seed & 0xFFFF) as f32 * 0.001) + step as f32 * 0.0035;
        for (i, p) in self.patches.iter_mut().enumerate() {
            match p.kind {
                PatchKind::Ambient => {
                    // Gentle wandering + ocean current carry so nutrient clouds
                    // drift smoothly along the same eddies as the swarm.
                    let mut hrng =
                        FastRng::seed_from_u64(mix_seed(seed ^ FOOD_SALT, i as u64, step as u64));
                    p.heading += hrng.random_range(-0.18..0.18);
                    let (cu, cv) = ocean_current(p.x, p.y, world_size, flow_phase);
                    p.x += p.heading.cos() * self.cfg.drift_speed + cu * 0.08;
                    p.y += p.heading.sin() * self.cfg.drift_speed + cv * 0.08;
                    if p.x.abs() > bound {
                        p.x = p.x.clamp(-bound, bound);
                        p.heading = std::f32::consts::PI - p.heading;
                    }
                    if p.y.abs() > bound {
                        p.y = p.y.clamp(-bound, bound);
                        p.heading = -p.heading;
                    }
                    p.intensity = (p.intensity + p.capacity * self.cfg.regen_rate).min(p.capacity);
                }
                PatchKind::Placed => {
                    p.intensity = (p.intensity + p.capacity * self.cfg.regen_rate).min(p.capacity);
                }
                PatchKind::Carrion => {
                    // Carrion nutrients dissipate gradually and never regrow.
                    p.intensity *= 0.985;
                }
            }
        }
        self.patches
            .retain(|p| p.kind != PatchKind::Carrion || p.intensity >= p.capacity * 0.05);
    }

    /// Total production a creature at `(x, y)` grazes this tick: the uniform base
    /// plus every patch's bonus, each falling off smoothly (squared) to zero at
    /// its radius and scaled by the patch's current intensity. This replaces the
    /// old flat `ambient_energy_gain` — the same total, concentrated in space.
    pub fn gain_at(&self, x: f32, y: f32) -> f32 {
        let mut gain = self.cfg.base;
        for p in &self.patches {
            let dx = x - p.x;
            let dy = y - p.y;
            let d2 = dx * dx + dy * dy;
            let r2 = p.radius * p.radius;
            if d2 < r2 {
                // Smooth quadratic falloff: 1 at the centre, 0 at the rim.
                let t = 1.0 - d2 / r2;
                gain += p.intensity * t * t;
            }
        }
        gain
    }

    /// The bonus part of the gain only (patches, not the base). Used by the
    /// food-seeking force so creatures climb toward patches; the flat base has no
    /// gradient and contributes nothing to seeking.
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

    /// Deplete patches near `(x, y)` to reflect a creature grazing there. Called
    /// once per fed creature in the serial apply phase, after the compute, so the
    /// field the parallel compute read stays fixed for the whole tick. Only the
    /// patch bonus depletes — the uniform base is inexhaustible.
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
                    self.cfg.graze_rate * 2.5
                } else {
                    self.cfg.graze_rate
                };
                p.intensity = (p.intensity - amount * rate * t * t).max(floor);
            }
        }
    }

    /// Drop a renewable food patch at `(x, y)` — the user feeding the world. It's
    /// *placed* (doesn't drift) but otherwise part of the self-sustaining field:
    /// it grows back when uneaten and is grazed down (fast, when crowded) when
    /// eaten. Smaller than an ambient patch ("not a big block") but rich, so it's
    /// worth swarming. Capped so drops can't pile up forever (oldest drops out).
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
            radius: self.cfg.patch_radius * 0.6,
            intensity: cap,
            capacity: cap,
            heading: 0.0,
            kind: PatchKind::Placed,
        });
    }

    /// Recycle biomass from a fallen large creature into a short-lived scavenging
    /// nutrient burst at `(x, y)`. Merges with a nearby burst if one exists and
    /// caps active carrion puffs so overall carrying capacity stays balanced.
    pub fn drop_carrion(&mut self, x: f32, y: f32, richness_scale: f32) {
        const MAX_CARRION: usize = 6;
        let radius = (self.cfg.patch_radius * 0.26).max(14.0);
        let cap = self.cfg.patch_peak * 0.75 * richness_scale.clamp(0.4, 1.3);
        if cap <= 0.0 {
            return;
        }
        let b = self.half_world;
        let cx = x.clamp(-b, b);
        let cy = y.clamp(-b, b);

        // Merge into an existing nearby carrion puff to create concentrated
        // scavenging hotspots instead of spamming overlapping discs.
        let merge_r2 = (radius * 0.8).powi(2);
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

    /// Live-update the dynamic tuning (the UI food sliders): regrow rate, graze
    /// rate, and graze floor. The structural fields (patch count/radius/peak/base)
    /// are fixed at construction.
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
