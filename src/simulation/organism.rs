//! Organism state, GPU render payloads, transient effects, and specimen inspection types.

use crate::brain::{BrainSnapshot, BrainState};
use crate::genes::{ExpressedBody, Genome};
use crate::simulation::clades::FossilCell;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

pub(crate) const BIRTH_ANIM_TICKS: f32 = 26.0;

/// Packed per-cell GPU render payload (28 floats = 112 bytes).
/// RGB channels are linear-light (converted from sRGB via exact EOTF).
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
    pub age_frac: f32,
    pub org_seed: f32,
    pub squash: f32,
    /// `0.0` = healthy, `(0.0, 1.0]` = live cell rupture damage, `(1.0, 2.0]` = tumbling debris, `(2.0, 3.0]` = sinking remains.
    pub _pad: f32,
    /// Heritable venom potency (`0..1`).
    pub toxin: f32,
    /// Heritable cryptic stealth (`0..1`).
    pub camouflage: f32,
    /// Heritable venom resistance (`0..1`).
    pub toxin_resist: f32,
    /// Presentation-only glow while the soundscape plays this creature (`0..1`).
    pub voice_glow: f32,
    /// Live infection load (`0..1`).
    pub infection: f32,
    /// Live bioluminescent courtship display (`0..1`).
    pub mating_display: f32,
    /// Live territorial posture intensity (`0..1`).
    pub territory_intensity: f32,
    /// Live mutualist symbiosis link strength (`0..1`).
    pub symbiosis_link: f32,
}

/// Active mandible grapple lock held by a predator jaw cell onto a prey cell.
#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct GrappleState {
    pub victim_id: u32,
    pub att_cell: u8,
    pub vic_cell: u8,
    pub hold_ticks: u8,
}

/// Detached, tumbling ruptured cell corpse spawned when prey is dismembered or killed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct DebrisCell {
    pub prev_x: f32,
    pub prev_y: f32,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    pub angle: f32,
    pub omega: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub cell_type: f32,
    pub seed: f32,
    pub age: u16,
    pub max_age: u16,
    pub toxin: f32,
    pub camouflage: f32,
    #[serde(default)]
    pub infection: f32,
    /// Remains of a creature that was not killed: they hold together, pale and sink.
    #[serde(default)]
    pub sinks: bool,
}

impl DebrisCell {
    /// The same cell drifting down whole instead of bursting outward.
    pub(crate) fn sinking(self) -> Self {
        Self {
            vx: self.vx * 0.12,
            vy: self.vy * 0.12,
            omega: self.omega * 0.10,
            max_age: self.max_age * 2,
            sinks: true,
            ..self
        }
    }

    /// Render code for `extra.w`: `(1, 2]` torn apart, `(2, 3]` sinking whole. The fraction is the fade.
    pub(crate) fn render_code(&self, fade: f32) -> f32 {
        1.0 + fade + if self.sinks { 1.0 } else { 0.0 }
    }
}

/// Packed inter-cellular cytoplasmic bridge (12 floats = 48 bytes).
/// RGB channels are linear-light.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct RenderBond {
    pub prev_x0: f32,
    pub prev_y0: f32,
    pub prev_x1: f32,
    pub prev_y1: f32,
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
    /// `floor(kind_energy) = kind (0=plankton, 1=mineral, 2=carrion)`, `fract = intensity (0.15..0.96)`.
    pub kind_energy: f32,
}

/// Packed transient effect tuple:
/// `(x, y, aux_x, aux_y, life, life_step, kind, hue)`.
/// - `kind = 0.0`: cytoplasmic puncture micro-spray (`aux_x` = radius, `aux_y` = varied impact angle)
/// - `kind = 1.0`: organic nutrient dispersal plume
/// - `kind = 2.0`: ecological selection wave
/// - `kind = 3.0`: speciation / structural breakthrough radiance
/// - `kind = 4.0`: mitotic division tether from `(x, y)` to `(aux_x, aux_y)` (live-tracked)
/// - `kind = 5.0`: chitin armor crystalline deflection crescent (`aux_x` = radius, `aux_y` = contact angle)
/// - `kind = 6.0`: cytoplasmic feeding siphon strand prey → predator jaw (live-tracked)
/// - `kind = 7.0`: full cellular lysis & membrane rupture burst on kill (`aux_x` = radius, `aux_y` = seed angle)
/// - `kind = 8.0`: aposematic venom recoil discharge (`aux_x` = radius, `aux_y` = impact angle)
/// - `kind = 9.0`: parasitic spore / contagion puff (`aux_x` = radius, `aux_y` = drift angle)
/// - `kind = 10.0`: iridescent courtship filament strand (live-tracked)
/// - `kind = 11.0`: territorial threat standoff ring (`aux_x` = radius, `aux_y` = facing angle)
/// - `kind = 12.0`: mutualistic golden-teal symbiosis transfer strand (live-tracked)
pub type EffectRenderTuple = (f32, f32, f32, f32, f32, f32, f32, f32);

/// Deferred upward-growth mutation held while parent accumulates gestation energy.
#[derive(Clone)]
pub(crate) struct PendingChild {
    pub genome: Genome,
    pub body: ExpressedBody,
    pub structural: bool,
    pub ticks: u16,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Effect {
    pub x: f32,
    pub y: f32,
    pub aux_x: f32,
    pub aux_y: f32,
    pub age: u32,
    pub max_age: u32,
    pub kind: f32,
    pub hue: f32,
    /// True on the tick the effect was created so it does not age prematurely.
    pub fresh: bool,
    /// Optional live organism/cell tracking endpoints (`0` = untracked).
    pub src_org_id: u32,
    pub src_cell: u8,
    pub dst_org_id: u32,
    pub dst_cell: u8,
}

/// Detailed snapshot of the currently selected organism for the Microscope
/// Specimen Inspector (magnified multi-cell anatomy + live firing brain).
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
    pub toxin: f32,
    pub toxin_resist: f32,
    pub camouflage: f32,
    pub immunity: f32,
    pub lifespan_gene: f32,
    pub sexual_affinity: f32,
    pub display_trait: f32,
    pub aggression: f32,
    pub symbiosis: f32,
    pub infection: f32,
    pub infection_strain: u8,
    pub mating_display: f32,
    pub mate_partner_id: u32,
    pub territory_intensity: f32,
    pub home_x: f32,
    pub home_y: f32,
    pub symbiont_id: u32,
    pub symbiosis_link: f32,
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

/// Deterministic `0.0..1.0` visual variation hash derived from an organism ID.
#[inline]
pub fn org_seed(id: u32) -> f32 {
    let mut h = id.wrapping_mul(0x9E37_79B9);
    h = (h ^ (h >> 16)).wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Deterministic unit vector `(ux, uy)` used to break coincident overlap deadlocks.
#[inline]
pub(crate) fn deterministic_unit_vec(a: u32, b: u32, c: u32, d: u32) -> (f32, f32) {
    let mut h = a.wrapping_mul(0x9E37_79B9)
        ^ b.wrapping_mul(0x85EB_CA6B)
        ^ c.wrapping_mul(0xC2B2_AE35)
        ^ d.wrapping_mul(0x27D4_EB2D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 16;
    let ang = ((h >> 8) as f32 / (1u32 << 24) as f32) * TAU;
    (ang.cos(), ang.sin())
}

/// One live, physically simulated multi-cell organism.
#[derive(Clone)]
pub struct Organism {
    pub id: u32,
    pub clade_id: u32,
    pub parent_clade: u32,
    /// Organism IDs of the parents (`0` = none): two after mating, one after division, none for founders.
    pub parents: [u32; 2],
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
    /// Decaying soft-body squash/stretch impulse (`-1.0..1.0`) from turn torque, bite lunge, and recoil.
    pub squash: f32,
    /// Cumulative energy acquired by source (powers trophic hunting score).
    pub bite_energy_gained: f32,
    pub photo_energy_gained: f32,
    pub forage_energy_gained: f32,
    pub genome: Genome,
    pub body: ExpressedBody,
    pub brain: BrainState,
    /// Per-cell bite cooldown ticks (prevents continuous zero-cooldown jaw spam).
    pub jaw_cooldowns: Vec<u8>,
    /// Per-cell structural integrity (`1.0` = intact, `0.0` = torn off / dismembered).
    pub cell_hp: Vec<f32>,
    /// Per-cell budding/regrowth envelope (`0.0` = newly regrowing bud, `1.0` = full organ).
    pub cell_bud: Vec<f32>,
    /// Active mandible grapple lock while tearing apart a prey cell.
    pub grapple: Option<GrappleState>,
    /// Optional gestating upward-growth mutation awaiting sufficient surplus energy.
    pub(crate) pending_child: Option<Box<PendingChild>>,
    /// Cached world-space cell positions `(cx, cy, radius, world_angle)` for collisions & render.
    pub world_cells: Vec<(f32, f32, f32, f32)>,
    /// Previous tick world-space cell positions `(px, py)` for GPU motion interpolation & wakes.
    pub prev_world_cells: Vec<(f32, f32)>,
    /// Live parasitic / viral infection load (`0..1`).
    pub infection: f32,
    /// Active pathogen strain (`0` = healthy, `1..=3` = distinct strain ID).
    pub infection_strain: u8,
    /// Bioluminescent courtship display intensity (`0..1`).
    pub mating_display: f32,
    /// Currently courting compatible mate organism ID (`0` = none).
    pub mate_partner_id: u32,
    /// Consecutive ticks spent orbiting/displaying with `mate_partner_id`.
    pub mate_bond_ticks: u8,
    /// Drifting territorial home anchor coordinates.
    pub home_x: f32,
    pub home_y: f32,
    /// Active territorial threat display intensity (`0..1`).
    pub territory_intensity: f32,
    /// Active cross-species mutualistic symbiont partner ID (`0` = none).
    pub symbiont_id: u32,
    /// Active mutualistic link glow strength (`0..1`).
    pub symbiosis_link: f32,
}

impl Organism {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn(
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
        let energy = (body.max_energy * energy_frac.clamp(0.0, 1.0)).clamp(0.0, body.max_energy);
        Self::spawn_with_body(
            id,
            clade_id,
            parent_clade,
            generation,
            x,
            y,
            heading,
            energy,
            genome,
            body,
            phase,
            initial_birth_age,
        )
    }

    /// Construct an organism from an already-expressed [`ExpressedBody`] and exact
    /// conserved energy (avoids redundant `BodyPlan::express()` calls and enforces no free-energy floor).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn_with_body(
        id: u32,
        clade_id: u32,
        parent_clade: u32,
        generation: u32,
        x: f32,
        y: f32,
        heading: f32,
        exact_energy: f32,
        genome: Genome,
        body: ExpressedBody,
        phase: f32,
        initial_birth_age: u32,
    ) -> Self {
        let energy = exact_energy.clamp(0.0, body.max_energy);
        let life_mul = genome.lifespan_gene.clamp(0.75, 1.45);
        let max_age = ((580.0 + body.cells.len() as f32 * 65.0 + body.armor_count as f32 * 95.0)
            * life_mul)
            .clamp(460.0, 2200.0) as u32;
        let cell_count = body.cells.len();
        let mut org = Self {
            id,
            clade_id,
            parent_clade,
            parents: [0; 2],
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
            squash: 0.0,
            bite_energy_gained: 0.0,
            photo_energy_gained: 0.0,
            forage_energy_gained: 0.0,
            genome,
            body,
            brain: BrainState::new_with_phase(phase),
            jaw_cooldowns: vec![0; cell_count],
            cell_hp: vec![1.0; cell_count],
            cell_bud: vec![1.0; cell_count],
            grapple: None,
            pending_child: None,
            world_cells: Vec::with_capacity(cell_count),
            prev_world_cells: Vec::with_capacity(cell_count),
            infection: 0.0,
            infection_strain: 0,
            mating_display: 0.0,
            mate_partner_id: 0,
            mate_bond_ticks: 0,
            home_x: x,
            home_y: y,
            territory_intensity: 0.0,
            symbiont_id: 0,
            symbiosis_link: 0.0,
        };
        org.sync_world_cells_reset();
        org
    }

    /// A fatal bite ruptures every cell; any other death leaves some whole.
    pub(crate) fn was_eaten(&self) -> bool {
        self.cell_hp.iter().all(|&hp| hp <= 0.0)
    }

    /// Lives mainly on sunlight: jawless, with photosynthesis bringing in at least as much as foraging.
    pub(crate) fn is_producer(&self) -> bool {
        self.body.jaw_count == 0
            && self.body.photo_count > 0
            && self.photo_energy_gained >= self.forage_energy_gained
    }

    /// Initialize both `world_cells` and `prev_world_cells` to the current pose.
    pub(crate) fn sync_world_cells_reset(&mut self) {
        let ch = self.heading.cos();
        let sh = self.heading.sin();
        self.prev_world_cells.clear();
        self.world_cells.clear();
        for c in &self.body.cells {
            let wx = self.x + c.lx * ch - c.ly * sh;
            let wy = self.y + c.lx * sh + c.ly * ch;
            let wa = self.heading + c.local_angle;
            self.world_cells.push((wx, wy, c.radius, wa));
            self.prev_world_cells.push((wx, wy));
        }
    }

    /// Snapshot current cell coordinates into `prev_world_cells` once per tick before physics.
    pub(crate) fn snapshot_prev_world_cells(&mut self) {
        if self.prev_world_cells.len() != self.world_cells.len() {
            self.sync_world_cells_reset();
            return;
        }
        for (i, &(wx, wy, _, _)) in self.world_cells.iter().enumerate() {
            self.prev_world_cells[i] = (wx, wy);
        }
    }

    /// Recompute `world_cells` from `(x, y, heading)` without overwriting `prev_world_cells`.
    pub(crate) fn update_world_cells(&mut self) {
        if self.world_cells.len() != self.body.cells.len() {
            self.sync_world_cells_reset();
            return;
        }
        let ch = self.heading.cos();
        let sh = self.heading.sin();
        for (idx, c) in self.body.cells.iter().enumerate() {
            let wx = self.x + c.lx * ch - c.ly * sh;
            let wy = self.y + c.lx * sh + c.ly * ch;
            let wa = self.heading + c.local_angle;
            self.world_cells[idx] = (wx, wy, c.radius, wa);
        }
    }

    #[inline]
    pub(crate) fn is_cell_alive(&self, idx: usize) -> bool {
        self.cell_hp.get(idx).copied().unwrap_or(0.0) > 0.0
    }

    /// Sever `root_idx` and any downstream cells attached only through it (never severing `Core` `0`).
    /// Returns the list of newly severed cell indices.
    pub(crate) fn sever_cell_subtree(&mut self, root_idx: usize) -> Vec<usize> {
        if root_idx == 0 || !self.is_cell_alive(root_idx) {
            return Vec::new();
        }
        let mut severed = vec![root_idx];
        self.cell_hp[root_idx] = 0.0;
        if let Some(b) = self.cell_bud.get_mut(root_idx) {
            *b = 0.0;
        }
        let mut cursor = 0;
        while cursor < severed.len() {
            let parent = severed[cursor] as u8;
            cursor += 1;
            for &(p, c) in &self.body.bonds {
                if p == parent {
                    let ci = c as usize;
                    if ci != 0 && self.is_cell_alive(ci) {
                        self.cell_hp[ci] = 0.0;
                        if let Some(b) = self.cell_bud.get_mut(ci) {
                            *b = 0.0;
                        }
                        severed.push(ci);
                    }
                }
            }
        }
        severed
    }

    #[inline]
    pub(crate) fn hunting_score(&self) -> f32 {
        let total = self.bite_energy_gained + self.photo_energy_gained + self.forage_energy_gained;
        if total <= 1e-4 {
            0.0
        } else {
            (self.bite_energy_gained / total).clamp(0.0, 1.0)
        }
    }
}
