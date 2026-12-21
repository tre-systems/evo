//! Bilateral Evo-Devo developmental morphology and complete organism genome.
//!
//! Instead of mutating static shader sliders on a fixed sprite, each organism's
//! genome encodes a **developmental cell tree** (`BodyPlan`) with optional
//! bilateral mirroring across the anterior-posterior axis, paired with an
//! evolvable neural controller (`BrainGenome`).
//!
//! During embryogenesis (`BodyPlan::express`), the developmental tree unfolds
//! into concrete physical cells with exact local coordinates, radii, bonds,
//! mass, moment of inertia, surface exposure, and functional organs:
//! - [`CellType::Core`] — soma, energy reserve, nutrient absorption, mitosis
//! - [`CellType::Photo`] — chloroplast harvesting local sunlight irradiance
//! - [`CellType::Flagellum`] — ciliated thruster generating real force & torque
//! - [`CellType::Eye`] — directional photoreceptor / chemosensor cone
//! - [`CellType::Jaw`] — predatory mandible draining energy on cell contact
//! - [`CellType::Armor`] — heavy chitin plate absorbing 82% of incoming bites

use crate::brain::BrainGenome;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// Maximum expressed physical cells per organism (including mirrored pairs).
pub const MAX_EXPRESSED_CELLS: usize = 16;
/// Maximum heritable gene modules in a body plan (mirrored modules express 2 cells).
pub const MAX_MODULES: usize = 10;
/// Angular deadzone around the anterior (`0`) and posterior (`PI`) midline where
/// modules express as a single midline cell rather than a mirrored pair.
pub const MIRROR_DEADZONE: f32 = 0.22;

/// Functional biological cell / organ type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum CellType {
    /// Central soma / metabolic core (always node 0).
    Core = 0,
    /// Photosynthetic chloroplast (harvests sunlight irradiance).
    Photo = 1,
    /// Locomotory flagellum / fin (generates physical thrust & torque).
    Flagellum = 2,
    /// Directional photoreceptor & chemosensor eye-cup.
    Eye = 3,
    /// Predatory mandible / piercing spike.
    Jaw = 4,
    /// Chitinous armor plate (high mass, blocks 82% of bite damage).
    Armor = 5,
}

impl CellType {
    pub fn as_f32(self) -> f32 {
        self as u8 as f32
    }

    pub fn random_organ(rng: &mut impl Rng) -> Self {
        match rng.random_range(0..5) {
            0 => CellType::Photo,
            1 => CellType::Flagellum,
            2 => CellType::Eye,
            3 => CellType::Jaw,
            _ => CellType::Armor,
        }
    }

    /// Mass density per unit area (Armor is heavy, Flagellum is lean).
    pub fn density(self) -> f32 {
        match self {
            CellType::Core => 1.0,
            CellType::Photo => 0.95,
            CellType::Flagellum => 0.72,
            CellType::Eye => 0.85,
            CellType::Jaw => 1.15,
            CellType::Armor => 1.95,
        }
    }

    /// Resting metabolic upkeep per tick per cell (creates genuine organ trade-offs).
    pub fn base_upkeep(self) -> f32 {
        match self {
            CellType::Core => 0.068,
            CellType::Photo => 0.044,
            CellType::Flagellum => 0.036,
            CellType::Eye => 0.030,
            CellType::Jaw => 0.064,
            CellType::Armor => 0.046,
        }
    }

    /// Energy storage contribution per cell.
    pub fn energy_capacity(self) -> f32 {
        match self {
            CellType::Core => 62.0,
            CellType::Photo => 24.0,
            CellType::Flagellum => 18.0,
            CellType::Eye => 16.0,
            CellType::Jaw => 20.0,
            CellType::Armor => 24.0,
        }
    }

    /// Construction cost required in parent reserve to build this cell in a daughter.
    pub fn build_cost(self) -> f32 {
        match self {
            CellType::Core => 24.0,
            CellType::Photo => 9.5,
            CellType::Flagellum => 8.5,
            CellType::Eye => 9.0,
            CellType::Jaw => 10.5,
            CellType::Armor => 11.0,
        }
    }
}

/// One heritable developmental cell module in an organism's body-plan tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellModule {
    /// Index of the parent module in `BodyPlan::modules` (`0` for root attachments).
    pub parent: u8,
    /// Attachment angle in `[0, PI]` relative to the parent's anterior axis
    /// (`0` = dead ahead, `PI/2` = lateral right, `PI` = tail/posterior).
    /// When `mirror = true` and `MIRROR_DEADZONE < angle < PI - MIRROR_DEADZONE`,
    /// embryogenesis expresses BOTH `+angle` (right) and `-angle` (left) bilaterally!
    pub angle: f32,
    /// Physical cell radius in world units (`[2.8, 7.2]`).
    pub radius: f32,
    /// Functional organ specialization.
    pub cell_type: CellType,
    /// Whether this module expresses as a bilaterally symmetric left/right pair.
    pub mirror: bool,
    /// Undulation phase offset for coupled swimming waves.
    pub phase: f32,
}

/// Developmental body plan encoded in an organism's genome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BodyPlan {
    /// Root soma radius (`[4.5, 8.2]`).
    pub core_radius: f32,
    /// Developmental child modules attached recursively starting from Core (`0`).
    pub modules: Vec<CellModule>,
}

/// Concrete physical cell produced by developmental expression of a [`BodyPlan`].
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ExpressedCell {
    /// Local position in organism frame (`+x` = anterior / forward, `+y` = starboard / right).
    pub lx: f32,
    pub ly: f32,
    /// Parent expressed-cell index (`0` for cells attached to Core; `0` for Core itself).
    pub parent_cell: u8,
    /// Outward organ orientation angle in organism local frame (`0` = forward).
    pub local_angle: f32,
    /// Physical radius in world units.
    pub radius: f32,
    /// Organ specialization.
    pub cell_type: CellType,
    /// Bilateral side (`-1` = left, `0` = midline, `+1` = right).
    pub side: i8,
    /// Exposed surface fraction in `[0.35, 1.0]` (occluded chloroplasts harvest less light).
    pub exposure: f32,
    /// Phase offset for undulating flagellar motion.
    pub phase: f32,
}

/// Fully expressed physical body properties computed once at organism birth.
#[derive(Debug, Clone)]
pub struct ExpressedBody {
    pub cells: Vec<ExpressedCell>,
    /// Inter-cellular cytoplasmic bonds `(parent_cell_idx, child_cell_idx)`.
    pub bonds: Vec<(u8, u8)>,
    pub total_mass: f32,
    pub inertia: f32,
    pub bounding_radius: f32,
    pub max_energy: f32,
    pub repro_cost: f32,
    pub base_upkeep: f32,
    pub photo_count: u8,
    pub flagellum_count: u8,
    pub eye_count: u8,
    pub jaw_count: u8,
    pub armor_count: u8,
    /// Streamlining aspect ratio (`length / width` clamped `[0.7, 2.6]`).
    pub elongation: f32,
    /// Visual sense reach derived from actual `Eye` organs (`48` blind → up to `235` sighted).
    pub sense_range: f32,
}

impl BodyPlan {
    /// Genuinely primitive Gen-0 protocell: a central soma with one small
    /// chloroplast and one weak posterior flagellum (3 cells total, or 2 cells
    /// in pure Primordial Soup) so Gen 0 starts visibly simple and clumsy.
    pub fn primitive_protocell(pure_soup: bool, rng: &mut impl Rng) -> Self {
        let mut modules = Vec::with_capacity(3);
        // Simple posterior propulsive cilium (slightly asymmetric wobble at Gen 0!).
        let tail_angle = if pure_soup {
            PI - rng.random_range(0.0..0.38)
        } else {
            PI - rng.random_range(0.0..0.28)
        };
        modules.push(CellModule {
            parent: 0,
            angle: tail_angle,
            radius: rng.random_range(3.2..4.1),
            cell_type: CellType::Flagellum,
            mirror: false,
            phase: rng.random_range(0.0..TAU),
        });
        if !pure_soup {
            // Simple anterior/dorsal chloroplast so Gen 0 survives in sunlit water while
            // evolving steering, bilateral fins, eyes, jaws, and armor.
            modules.push(CellModule {
                parent: 0,
                angle: rng.random_range(0.0..0.55),
                radius: rng.random_range(3.6..4.5),
                cell_type: CellType::Photo,
                mirror: false,
                phase: 0.0,
            });
        }
        Self {
            core_radius: rng.random_range(5.2..6.2),
            modules,
        }
    }

    /// Unfold the developmental gene tree into exact physical cells, center-of-mass,
    /// moment of inertia, occlusion, and organ counts.
    pub fn express(&self) -> ExpressedBody {
        let mut cells: Vec<ExpressedCell> = Vec::with_capacity(MAX_EXPRESSED_CELLS);
        let mut bonds: Vec<(u8, u8)> = Vec::with_capacity(MAX_EXPRESSED_CELLS);

        // Node 0: central Core soma.
        cells.push(ExpressedCell {
            lx: 0.0,
            ly: 0.0,
            parent_cell: 0,
            local_angle: 0.0,
            radius: self.core_radius.clamp(4.2, 8.6),
            cell_type: CellType::Core,
            side: 0,
            exposure: 1.0,
            phase: 0.0,
        });

        // Track expressed cell indices corresponding to each module slot (up to 2 for mirrored pairs).
        // Slot 0 = Core ([Some(0), None]).
        let mut module_cells: Vec<(Option<usize>, Option<usize>)> =
            Vec::with_capacity(self.modules.len() + 1);
        module_cells.push((Some(0), None));

        for m in &self.modules {
            if cells.len() >= MAX_EXPRESSED_CELLS {
                module_cells.push((None, None));
                continue;
            }
            let p_slot = (m.parent as usize).min(module_cells.len() - 1);
            // `.0` is starboard/right (`+angle`, `side = +1`), `.1` is port/left (`-angle`, `side = -1`).
            let (p_right, p_left) = module_cells[p_slot];
            let Some(primary_parent) = p_right else {
                module_cells.push((None, None));
                continue;
            };

            let r = m.radius.clamp(2.6, 7.4);
            let ang = m.angle.clamp(0.0, PI);
            let is_off_midline = ang > MIRROR_DEADZONE && ang < PI - MIRROR_DEADZONE;

            // Helper to attach one concrete cell onto `parent_idx` at `signed_angle`.
            let attach = |cells: &mut Vec<ExpressedCell>,
                          bonds: &mut Vec<(u8, u8)>,
                          parent_idx: usize,
                          signed_angle: f32,
                          side: i8|
             -> Option<usize> {
                if cells.len() >= MAX_EXPRESSED_CELLS {
                    return None;
                }
                let p = cells[parent_idx];
                // Attach snugly with slight biological cytoplasmic overlap (0.86× sum of radii).
                let dist = (p.radius + r) * 0.86;
                let dir_angle = if parent_idx == 0 {
                    signed_angle
                } else {
                    // Wrap shortest arc around ±PI so posterior chains never flip forward.
                    let delta = (signed_angle - p.local_angle + PI).rem_euclid(TAU) - PI;
                    (p.local_angle + delta * 0.45 + PI).rem_euclid(TAU) - PI
                };
                let lx = p.lx + dir_angle.cos() * dist;
                let ly = p.ly + dir_angle.sin() * dist;

                // Avoid gross self-overlap: gently nudge outward if too close to an older non-parent cell.
                let mut fx = lx;
                let mut fy = ly;
                for (k, existing) in cells.iter().enumerate() {
                    if k == parent_idx {
                        continue;
                    }
                    let dx = fx - existing.lx;
                    let dy = fy - existing.ly;
                    let d = (dx * dx + dy * dy).sqrt();
                    let min_d = (r + existing.radius) * 0.72;
                    if d < min_d {
                        let push = min_d - d;
                        if d > 1e-3 {
                            fx += (dx / d) * push;
                            fy += (dy / d) * push;
                        } else {
                            fx += dir_angle.cos() * push;
                            fy += dir_angle.sin() * push;
                        }
                    }
                }

                let idx = cells.len();
                cells.push(ExpressedCell {
                    lx: fx,
                    ly: fy,
                    parent_cell: parent_idx as u8,
                    local_angle: (fy - p.ly).atan2(fx - p.lx),
                    radius: r,
                    cell_type: m.cell_type,
                    side,
                    exposure: 1.0,
                    phase: m.phase + if side < 0 { 0.45 } else { 0.0 },
                });
                bonds.push((parent_idx as u8, idx as u8));
                Some(idx)
            };

            if let Some(left_parent) = p_left {
                // Parent itself is a bilateral pair → attach right child to right parent and left to left.
                let c_right = attach(&mut cells, &mut bonds, primary_parent, ang, 1);
                let c_left = attach(&mut cells, &mut bonds, left_parent, -ang, -1);
                module_cells.push((c_right, c_left));
            } else if m.mirror && is_off_midline {
                // Bilateral split off a midline parent.
                let c_right = attach(&mut cells, &mut bonds, primary_parent, ang, 1);
                let c_left = attach(&mut cells, &mut bonds, primary_parent, -ang, -1);
                module_cells.push((c_right, c_left));
            } else {
                // Single midline (or asymmetric Gen-0) cell.
                let side = if !is_off_midline { 0 } else { 1 };
                let c = attach(&mut cells, &mut bonds, primary_parent, ang, side);
                module_cells.push((c, None));
            }
        }

        // Re-center cells around the physical center of mass so torque & rotation
        // feel authentically physical around the organism's true CG.
        let mut total_mass = 0.0f32;
        let mut com_x = 0.0f32;
        let mut com_y = 0.0f32;
        for c in &cells {
            let area = c.radius * c.radius * 0.05;
            let mass = area * c.cell_type.density();
            total_mass += mass;
            com_x += c.lx * mass;
            com_y += c.ly * mass;
        }
        total_mass = total_mass.max(0.5);
        com_x /= total_mass;
        com_y /= total_mass;
        for c in &mut cells {
            c.lx -= com_x;
            c.ly -= com_y;
        }

        // Compute exposure (light occlusion by sibling cells), moment of inertia,
        // bounding radius, streamlining, and organ tallies.
        let n = cells.len();
        let mut exposures = vec![1.0f32; n];
        for i in 0..n {
            let mut crowd = 0.0f32;
            for j in 0..n {
                if i == j {
                    continue;
                }
                let dx = cells[i].lx - cells[j].lx;
                let dy = cells[i].ly - cells[j].ly;
                let d = (dx * dx + dy * dy).sqrt();
                let touch = cells[i].radius + cells[j].radius;
                if d < touch * 1.15 {
                    crowd += (1.15 - d / touch).clamp(0.0, 0.55);
                }
            }
            exposures[i] = (1.0 - crowd * 0.24).clamp(0.35, 1.0);
        }

        let mut inertia = 0.0f32;
        let mut bounding_radius = 4.0f32;
        let mut max_energy = 0.0f32;
        let mut repro_cost = 0.0f32;
        let mut base_upkeep = 0.0f32;
        let mut photo_count = 0u8;
        let mut flagellum_count = 0u8;
        let mut eye_count = 0u8;
        let mut jaw_count = 0u8;
        let mut armor_count = 0u8;
        let mut min_x = 0.0f32;
        let mut max_x = 0.0f32;
        let mut min_y = 0.0f32;
        let mut max_y = 0.0f32;

        for (i, c) in cells.iter_mut().enumerate() {
            c.exposure = exposures[i];
            let area = c.radius * c.radius * 0.05;
            let mass = area * c.cell_type.density();
            let r2 = c.lx * c.lx + c.ly * c.ly;
            inertia += mass * (r2 + 0.5 * c.radius * c.radius);
            bounding_radius = bounding_radius.max(r2.sqrt() + c.radius);

            min_x = min_x.min(c.lx - c.radius);
            max_x = max_x.max(c.lx + c.radius);
            min_y = min_y.min(c.ly - c.radius);
            max_y = max_y.max(c.ly + c.radius);

            let size_scale = (c.radius / 4.5).clamp(0.6, 1.8);
            max_energy += c.cell_type.energy_capacity() * size_scale;
            repro_cost += c.cell_type.build_cost() * size_scale;
            let upkeep_exp = if c.cell_type == CellType::Photo {
                1.14
            } else {
                1.15
            };
            base_upkeep += c.cell_type.base_upkeep() * size_scale.powf(upkeep_exp);

            match c.cell_type {
                CellType::Core => {}
                CellType::Photo => photo_count += 1,
                CellType::Flagellum => flagellum_count += 1,
                CellType::Eye => eye_count += 1,
                CellType::Jaw => jaw_count += 1,
                CellType::Armor => armor_count += 1,
            }
        }

        // Mild self-shadowing across multiple chloroplasts prevents giant Photo blobs
        // from strictly dominating every niche.
        if photo_count > 1 {
            let shade = 1.0 / (1.0 + 0.04 * (photo_count - 1) as f32);
            for c in &mut cells {
                if c.cell_type == CellType::Photo {
                    c.exposure = (c.exposure * shade).clamp(0.25, 1.0);
                }
            }
        }

        // Kleiber-like allometric economy of scale on resting upkeep only;
        // structural construction cost (`repro_cost`) stays strictly conserved!
        let kleiber = (n as f32 / 3.0).max(1.0).powf(-0.18);
        base_upkeep *= kleiber;
        if n > 11 {
            base_upkeep += (n - 11) as f32 * 0.025;
        }

        let span_x = (max_x - min_x).max(4.0);
        let span_y = (max_y - min_y).max(4.0);
        let elongation = (span_x / span_y).clamp(0.7, 2.6);

        // Blind organisms have weak short-range contact/chemical sensing (48 u);
        // evolving real Eye organs expands visual acuity dramatically (up to 235 u).
        let sense_range = if eye_count == 0 {
            48.0
        } else {
            (115.0 + (eye_count as f32).sqrt() * 58.0).min(235.0)
        };

        ExpressedBody {
            cells,
            bonds,
            total_mass,
            inertia: inertia.max(12.0),
            bounding_radius,
            max_energy: max_energy.clamp(24.0, 420.0),
            repro_cost: repro_cost.max(10.0),
            base_upkeep,
            photo_count,
            flagellum_count,
            eye_count,
            jaw_count,
            armor_count,
            elongation,
            sense_range,
        }
    }

    /// Structural & allometric Evo-Devo mutation (cell budding, bilateral mirroring,
    /// cell differentiation, pruning, angle/radius morphing).
    pub fn mutate(&self, rng: &mut impl Rng, scale: f32) -> (Self, bool) {
        let mut next = self.clone();
        let mut structural_change = false;
        let s = scale.clamp(0.25, 4.5);

        // 1. Allometric morphing of core & existing modules (subtle continuous sculpting).
        if rng.random::<f32>() < (0.28 * s).min(0.85) {
            next.core_radius = (next.core_radius + rng.random_range(-0.45..0.45)).clamp(4.4, 8.2);
        }
        for m in &mut next.modules {
            if rng.random::<f32>() < (0.24 * s).min(0.80) {
                m.radius = (m.radius + rng.random_range(-0.42..0.42)).clamp(2.8, 7.0);
            }
            if rng.random::<f32>() < (0.24 * s).min(0.80) {
                m.angle = (m.angle + rng.random_range(-0.22..0.22)).clamp(0.0, PI);
            }
            if rng.random::<f32>() < (0.16 * s).min(0.60) {
                m.phase = (m.phase + rng.random_range(-0.45..0.45)).rem_euclid(TAU);
            }
        }

        // 2. Cell-type differentiation (e.g., turning a chloroplast into an eye or jaw!).
        if !next.modules.is_empty() && rng.random::<f32>() < (0.11 * s).min(0.42) {
            let idx = rng.random_range(0..next.modules.len());
            let new_type = CellType::random_organ(rng);
            if next.modules[idx].cell_type != new_type {
                next.modules[idx].cell_type = new_type;
                structural_change = true;
            }
        }

        // 3. Bilateral symmetry mutation (turning an asymmetric module into a paired fin/eye/jaw).
        if !next.modules.is_empty() && rng.random::<f32>() < (0.10 * s).min(0.38) {
            let idx = rng.random_range(0..next.modules.len());
            next.modules[idx].mirror = !next.modules[idx].mirror;
            structural_change = true;
        }

        // 4. Structural cell budding (grow a new organ or bilaterally mirrored pair).
        let current_cells = next.express().cells.len();
        if next.modules.len() < MAX_MODULES
            && current_cells < MAX_EXPRESSED_CELLS - 1
            && rng.random::<f32>() < (0.10 * s).min(0.32)
        {
            let parent = rng.random_range(0..=(next.modules.len() as u8));
            let cell_type = CellType::random_organ(rng);
            // Bias biologically sensible attachment zones softly without locking them:
            // eyes/jaws slightly forward, flagella slightly posterior, armor/photo anywhere.
            let angle = match cell_type {
                CellType::Eye => rng.random_range(0.12..1.30),
                CellType::Jaw => rng.random_range(0.0..1.05),
                CellType::Flagellum => rng.random_range(1.65..PI),
                CellType::Photo | CellType::Armor | CellType::Core => rng.random_range(0.0..PI),
            };
            let mirror = angle > MIRROR_DEADZONE
                && angle < PI - MIRROR_DEADZONE
                && rng.random::<f32>() < 0.72;
            next.modules.push(CellModule {
                parent,
                angle,
                radius: rng.random_range(3.0..5.2),
                cell_type,
                mirror,
                phase: rng.random_range(0.0..TAU),
            });
            structural_change = true;
        }

        // 5. Balanced pruning (shed either a leaf module or an entire branch subtree).
        if next.modules.len() > 1 && rng.random::<f32>() < (0.10 * s).min(0.32) {
            let drop_idx = rng.random_range(0..next.modules.len());
            if prune_module_subtree(&mut next.modules, drop_idx) {
                structural_change = true;
            }
        }

        (next, structural_change)
    }

    /// Morphological distance in `[0, 1]` between two body plans (counts organ
    /// composition, total complexity, and streamlining).
    pub fn morphological_distance(&self, other: &Self) -> f32 {
        self.express().morphological_distance(&other.express())
    }

    /// Recombine two parental body plans while preserving valid developmental tree indices.
    pub fn crossover(&self, other: &Self, rng: &mut impl Rng) -> Self {
        let pick_a = rng.random_bool(0.5);
        let (base, donor) = if pick_a { (self, other) } else { (other, self) };
        let blend = rng.random_range(0.35..0.65);
        let core_radius =
            (self.core_radius * blend + other.core_radius * (1.0 - blend)).clamp(4.4, 8.2);
        let mut modules = base.modules.clone();
        // Splice compatible same-slot traits (or append a safe trailing organ) from donor.
        for (i, dm) in donor.modules.iter().enumerate() {
            if i < modules.len() {
                if rng.random_bool(0.38) {
                    let parent = modules[i].parent;
                    modules[i] = CellModule {
                        parent,
                        angle: dm.angle,
                        radius: dm.radius,
                        cell_type: dm.cell_type,
                        mirror: dm.mirror,
                        phase: dm.phase,
                    };
                }
            } else if modules.len() < MAX_MODULES && rng.random_bool(0.35) {
                let safe_parent = dm.parent.min(modules.len() as u8);
                modules.push(CellModule {
                    parent: safe_parent,
                    angle: dm.angle,
                    radius: dm.radius,
                    cell_type: dm.cell_type,
                    mirror: dm.mirror,
                    phase: dm.phase,
                });
            }
        }
        Self {
            core_radius,
            modules,
        }
    }
}

impl ExpressedBody {
    /// Morphological distance in `[0, 1]` between two already-expressed bodies
    /// (zero re-expression overhead in hot collision & clade loops).
    pub fn morphological_distance(&self, other: &Self) -> f32 {
        let count_diff = (self.cells.len() as f32 - other.cells.len() as f32).abs() / 10.0;
        let organ_diff = ((self.photo_count as f32 - other.photo_count as f32).abs()
            + (self.flagellum_count as f32 - other.flagellum_count as f32).abs()
            + (self.eye_count as f32 - other.eye_count as f32).abs()
            + (self.jaw_count as f32 - other.jaw_count as f32).abs()
            + (self.armor_count as f32 - other.armor_count as f32).abs())
            / 10.0;
        let shape_diff = (self.elongation - other.elongation).abs() / 2.0;
        (count_diff * 0.35 + organ_diff * 0.50 + shape_diff * 0.15).clamp(0.0, 1.0)
    }
}

fn default_one() -> f32 {
    1.0
}
fn default_immunity() -> f32 {
    0.08
}
fn default_sexual_affinity() -> f32 {
    0.35
}
fn default_display_trait() -> f32 {
    0.25
}
fn default_aggression() -> f32 {
    0.30
}
fn default_symbiosis() -> f32 {
    0.15
}

/// Complete heritable genome of an Evo organism: bilateral developmental body
/// plan, evolvable CTRNN brain, lineage pigmentation, and life-history pacing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Genome {
    pub body: BodyPlan,
    pub brain: BrainGenome,
    /// Lineage pigment hue on `[0, 1)` (wraps circularly, shifts cleanly on speciation).
    pub hue: f32,
    /// Per-synapse mutation rate (`[0.005, 0.25]`).
    pub neural_mutation_rate: f32,
    /// Fraction of post-build surplus energy invested into daughter (`[0.32, 0.64]`).
    pub offspring_share: f32,
    /// Heritable chemical defense / aposematic venom potency (`[0.0, 1.0]`).
    #[serde(default)]
    pub toxin: f32,
    /// Heritable venom detoxification / resistance (`[0.0, 1.0]`, counters prey toxin).
    #[serde(default)]
    pub toxin_resist: f32,
    /// Heritable cryptic chromatophore stealth / countershading (`[0.0, 1.0]`).
    #[serde(default)]
    pub camouflage: f32,
    /// Heritable immune resistance & recovery rate against pathogens (`[0.0, 1.0]`).
    #[serde(default = "default_immunity")]
    pub immunity: f32,
    /// Heritable somatic longevity multiplier (`[0.75, 1.45]`, traded against upkeep).
    #[serde(default = "default_one")]
    pub lifespan_gene: f32,
    /// Heritable inclination toward biparental sexual courtship & recombination (`[0.0, 1.0]`).
    #[serde(default = "default_sexual_affinity")]
    pub sexual_affinity: f32,
    /// Heritable bioluminescent courtship display brilliance (`[0.0, 1.0]`).
    #[serde(default = "default_display_trait")]
    pub display_trait: f32,
    /// Heritable territorial defense intensity (`[0.0, 1.0]`).
    #[serde(default = "default_aggression")]
    pub aggression: f32,
    /// Heritable cross-species mutualism affinity (`[0.0, 1.0]`).
    #[serde(default = "default_symbiosis")]
    pub symbiosis: f32,
    /// True if this organism is a reintroduced Gen-0 living ancestor.
    #[serde(default)]
    pub is_reintroduced_ancestor: bool,
}

impl Genome {
    /// Spawn a genuinely primitive Gen-0 founder organism.
    pub fn primitive_founder(hue: f32, pure_soup: bool, rng: &mut impl Rng) -> Self {
        Self {
            body: BodyPlan::primitive_protocell(pure_soup, rng),
            brain: BrainGenome::primitive_random(rng),
            hue: hue.rem_euclid(1.0),
            neural_mutation_rate: rng.random_range(0.03..0.05),
            offspring_share: rng.random_range(0.42..0.52),
            toxin: rng.random_range(0.02..0.10),
            toxin_resist: rng.random_range(0.02..0.10),
            camouflage: rng.random_range(0.02..0.10),
            immunity: rng.random_range(0.10..0.30),
            lifespan_gene: rng.random_range(0.92..1.08),
            sexual_affinity: rng.random_range(0.30..0.60),
            display_trait: rng.random_range(0.18..0.42),
            aggression: rng.random_range(0.16..0.44),
            symbiosis: rng.random_range(0.12..0.38),
            is_reintroduced_ancestor: false,
        }
    }

    /// Reproduce with structural Evo-Devo + neural synaptic + physiological trait mutations.
    /// Returns `(child_genome, had_structural_mutation)`.
    pub fn mutate(&self, rng: &mut impl Rng, mutation_scale: f32) -> (Self, bool) {
        let (body, structural) = self.body.mutate(rng, mutation_scale);
        let brain = self
            .brain
            .mutate(rng, self.neural_mutation_rate, mutation_scale);
        let hue = (self.hue + rng.random_range(-0.012..0.012)).rem_euclid(1.0);
        let neural_mutation_rate = if rng.random::<f32>() < 0.20 {
            (self.neural_mutation_rate + rng.random_range(-0.008..0.008)).clamp(0.005, 0.25)
        } else {
            self.neural_mutation_rate
        };
        let offspring_share = if rng.random::<f32>() < 0.25 {
            (self.offspring_share + rng.random_range(-0.04..0.04)).clamp(0.32, 0.64)
        } else {
            self.offspring_share
        };
        let s = mutation_scale.clamp(0.25, 3.0);
        let trait_prob = (0.28 * s).min(0.80);
        let trait_step = 0.11 * s.clamp(0.4, 2.2);
        fn mutate_trait(v: f32, lo: f32, hi: f32, step: f32, prob: f32, r: &mut impl Rng) -> f32 {
            if r.random::<f32>() < prob {
                (v + r.random_range(-step..step)).clamp(lo, hi)
            } else {
                v.clamp(lo, hi)
            }
        }
        let toxin = mutate_trait(self.toxin, 0.0, 1.0, trait_step, trait_prob, rng);
        let toxin_resist = mutate_trait(self.toxin_resist, 0.0, 1.0, trait_step, trait_prob, rng);
        let camouflage = mutate_trait(self.camouflage, 0.0, 1.0, trait_step, trait_prob, rng);
        let immunity = mutate_trait(self.immunity, 0.0, 1.0, trait_step, trait_prob, rng);
        let lifespan_gene = mutate_trait(
            self.lifespan_gene,
            0.75,
            1.45,
            trait_step * 0.55,
            trait_prob,
            rng,
        );
        let sexual_affinity =
            mutate_trait(self.sexual_affinity, 0.0, 1.0, trait_step, trait_prob, rng);
        let display_trait = mutate_trait(self.display_trait, 0.0, 1.0, trait_step, trait_prob, rng);
        let aggression = mutate_trait(self.aggression, 0.0, 1.0, trait_step, trait_prob, rng);
        let symbiosis = mutate_trait(self.symbiosis, 0.0, 1.0, trait_step, trait_prob, rng);

        (
            Self {
                body,
                brain,
                hue,
                neural_mutation_rate,
                offspring_share,
                toxin,
                toxin_resist,
                camouflage,
                immunity,
                lifespan_gene,
                sexual_affinity,
                display_trait,
                aggression,
                symbiosis,
                is_reintroduced_ancestor: false,
            },
            structural,
        )
    }

    /// Biparental sexual crossover with modest Red Queen heterozygote immunity bonus
    /// and subsequent mutation. Returns `(child_genome, had_structural_mutation)`.
    pub fn crossover(&self, other: &Self, rng: &mut impl Rng, mutation_scale: f32) -> (Self, bool) {
        fn mix_trait(a: f32, b: f32, r: &mut impl Rng) -> f32 {
            let w = r.random_range(0.2..0.8);
            a * w + b * (1.0 - w)
        }
        let dh = (other.hue - self.hue + 1.5).rem_euclid(1.0) - 0.5;
        let hue = (self.hue + dh * rng.random_range(0.3..0.7)).rem_euclid(1.0);
        // Outbreeding heterosis slightly elevates initial daughter immunity when parents differ.
        let trait_div = ((self.immunity - other.immunity).abs()
            + (self.toxin - other.toxin).abs()
            + (self.camouflage - other.camouflage).abs())
            / 3.0;
        let heterosis = (0.04 + trait_div * 0.14).min(0.14);
        let crossed = Self {
            body: self.body.crossover(&other.body, rng),
            brain: self.brain.crossover(&other.brain, rng),
            hue,
            neural_mutation_rate: mix_trait(
                self.neural_mutation_rate,
                other.neural_mutation_rate,
                rng,
            )
            .clamp(0.005, 0.25),
            offspring_share: mix_trait(self.offspring_share, other.offspring_share, rng)
                .clamp(0.32, 0.64),
            toxin: mix_trait(self.toxin, other.toxin, rng).clamp(0.0, 1.0),
            toxin_resist: mix_trait(self.toxin_resist, other.toxin_resist, rng).clamp(0.0, 1.0),
            camouflage: mix_trait(self.camouflage, other.camouflage, rng).clamp(0.0, 1.0),
            immunity: (mix_trait(self.immunity, other.immunity, rng) + heterosis).clamp(0.0, 1.0),
            lifespan_gene: mix_trait(self.lifespan_gene, other.lifespan_gene, rng)
                .clamp(0.75, 1.45),
            sexual_affinity: mix_trait(self.sexual_affinity, other.sexual_affinity, rng)
                .clamp(0.0, 1.0),
            display_trait: mix_trait(self.display_trait, other.display_trait, rng).clamp(0.0, 1.0),
            aggression: mix_trait(self.aggression, other.aggression, rng).clamp(0.0, 1.0),
            symbiosis: mix_trait(self.symbiosis, other.symbiosis, rng).clamp(0.0, 1.0),
            is_reintroduced_ancestor: false,
        };
        let (mut child, mut structural) = crossed.mutate(rng, mutation_scale * 0.72);
        if self.body.modules.len() != other.body.modules.len() {
            structural = true;
        }
        child.is_reintroduced_ancestor = false;
        (child, structural)
    }

    /// Combined morphological + neural evolutionary distance in `[0, 1]`.
    pub fn evolutionary_distance(&self, other: &Self) -> f32 {
        let a = self.body.express();
        let b = other.body.express();
        self.evolutionary_distance_with_bodies(&a, other, &b)
    }

    /// Combined morphological + neural + physiological trait evolutionary distance in `[0, 1]`
    /// reusing pre-expressed bodies to avoid redundant `BodyPlan::express()` work.
    pub fn evolutionary_distance_with_bodies(
        &self,
        body: &ExpressedBody,
        other: &Self,
        other_body: &ExpressedBody,
    ) -> f32 {
        let m = body.morphological_distance(other_body);
        let b = self.brain.distance(&other.brain);
        let t_def = ((self.toxin - other.toxin).abs()
            + (self.toxin_resist - other.toxin_resist).abs()
            + (self.camouflage - other.camouflage).abs())
            / 3.0;
        let t_eco = ((self.immunity - other.immunity).abs()
            + (self.lifespan_gene - other.lifespan_gene).abs()
            + (self.display_trait - other.display_trait).abs()
            + (self.aggression - other.aggression).abs()
            + (self.symbiosis - other.symbiosis).abs())
            / 5.0;
        (m * 0.50 + b * 0.22 + t_def * 0.16 + t_eco * 0.12).clamp(0.0, 1.0)
    }

    /// Shortest circular distance on the hue wheel `[0, 1]` (`0` = identical, `1` = opposite).
    pub fn circular_hue_distance(h1: f32, h2: f32) -> f32 {
        let d = (h1.rem_euclid(1.0) - h2.rem_euclid(1.0)).abs();
        (d.min(1.0 - d) * 2.0).clamp(0.0, 1.0)
    }

    /// Convert lineage hue into luminous bioluminescent sRGB in `[0, 1]` (for JSON/UI).
    pub fn lineage_srgb(&self) -> [f32; 3] {
        hsv_to_rgb(self.hue, 0.78, 0.96)
    }

    /// Convert lineage hue into linear-light RGB via exact sRGB EOTF (for GPU buffers).
    pub fn lineage_linear_rgb(&self) -> [f32; 3] {
        let [r, g, b] = self.lineage_srgb();
        [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)]
    }

    /// Convert lineage hue into linear-light RGB for GPU rendering (`lineage_linear_rgb`).
    pub fn lineage_rgb(&self) -> [f32; 3] {
        self.lineage_linear_rgb()
    }
}

/// Exact IEC 61966-2-1 sRGB→linear transfer function.
#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

/// Remove `drop_idx` and all descendants from a body-plan module list while
/// keeping remaining parent slot indices valid. Returns `false` if dropping the
/// subtree would empty the module list.
fn prune_module_subtree(modules: &mut Vec<CellModule>, drop_idx: usize) -> bool {
    let len = modules.len();
    if drop_idx >= len {
        return false;
    }
    let mut dropped = vec![false; len];
    dropped[drop_idx] = true;
    // Modules only reference earlier slots (`parent <= idx`), so a single forward pass suffices.
    for i in 0..len {
        let p = modules[i].parent as usize;
        if p > 0 && p <= len && dropped[p - 1] {
            dropped[i] = true;
        }
    }
    if dropped.iter().all(|&d| d) {
        return false;
    }

    let mut remap = vec![0u8; len + 1];
    let mut next_slot = 1u8;
    for (i, &is_dropped) in dropped.iter().enumerate() {
        if !is_dropped {
            remap[i + 1] = next_slot;
            next_slot += 1;
        }
    }

    let mut kept = Vec::with_capacity(len);
    for (i, mut m) in modules.drain(..).enumerate() {
        if !dropped[i] {
            m.parent = remap[(m.parent as usize).min(len)];
            kept.push(m);
        }
    }
    *modules = kept;
    true
}

/// Convert HSV `(h in [0, 1), s, v)` to RGB `[r, g, b]`.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let hp = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r1, g1, b1) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = v - c;
    [r1 + m, g1 + m, b1 + m]
}

#[cfg(test)]
mod tests;
