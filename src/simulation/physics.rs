//! Hydrodynamic motion integration, rock/wall containment, niche-differentiated
//! nutrient ingestion, cell-cell collision separation, and jaw-vs-armor predation.

use crate::genes::CellType;
use crate::habitat::{Habitat, NutrientKind, RockObstacle};
use crate::simulation::ecology::contact_transmission;
use crate::simulation::organism::{deterministic_unit_vec, org_seed, DebrisCell, GrappleState};
use crate::simulation::rng::FastRng;
use crate::simulation::{Organism, Simulation, BIRTH_ANIM_TICKS};
use rand::Rng;
use std::f32::consts::TAU;

const JAW_COOLDOWN_TICKS: u8 = 9;
const BITE_ENERGY_COST: f32 = 0.9;
const TROPHIC_TRANSFER: f32 = 0.68;
const CARRION_SPILL_FRAC: f32 = 0.32;
const GRAPPLE_HOLD_TICKS: u8 = 22;
/// Continuous genetic distance threshold preventing immediate mother-daughter matricide
/// while allowing unrelated starter clades and divergent mutants to hunt each other.
const BITE_MIN_GENETIC_DIST: f32 = 0.05;
/// Lower threshold allowing starvation cannibalism on distinct kin when critically low.
const STARVATION_BITE_DIST: f32 = 0.02;

fn cell_durability(ctype: CellType) -> f32 {
    match ctype {
        CellType::Armor => 0.24,
        CellType::Core => 0.52,
        CellType::Jaw => 0.78,
        CellType::Photo | CellType::Eye | CellType::Flagellum => 1.0,
    }
}

/// Spawn a tumbling ruptured `DebrisCell` from `org`'s cell `ci`.
fn make_debris_cell(
    org: &Organism,
    ci: usize,
    dir_x: f32,
    dir_y: f32,
    speed: f32,
    rng: &mut FastRng,
) -> DebrisCell {
    let (wx, wy, rad, wa) = org.world_cells[ci];
    let [r, g, b] = org.genome.lineage_linear_rgb();
    let spin_sign = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
    let spread: f32 = rng.random_range(-0.65..0.65);
    let cs = spread.cos();
    let sn = spread.sin();
    let dx = dir_x * cs - dir_y * sn;
    let dy = dir_x * sn + dir_y * cs;
    DebrisCell {
        prev_x: wx,
        prev_y: wy,
        x: wx,
        y: wy,
        vx: org.vx * 0.35 + dx * speed,
        vy: org.vy * 0.35 + dy * speed,
        radius: rad,
        angle: wa,
        omega: org.omega * 0.4 + spin_sign * rng.random_range(0.10..0.28),
        r,
        g,
        b,
        cell_type: org.body.cells[ci].cell_type.as_f32(),
        seed: org_seed(org.id.wrapping_mul(31).wrapping_add(ci as u32)),
        age: 0,
        max_age: rng.random_range(50..96),
        toxin: org.genome.toxin,
        camouflage: org.genome.camouflage,
        infection: org.infection,
        sinks: false,
    }
}

pub(crate) struct BiteEvent {
    pub attacker: usize,
    pub victim: usize,
    pub att_cell: u8,
    pub vic_cell: u8,
    pub dmg: f32,
    pub jx: f32,
    pub jy: f32,
    pub px: f32,
    pub py: f32,
    pub blocked: bool,
}

/// Push an organism cleanly out of all basalt rocks and clamp inside basin walls,
/// then resync `world_cells` without touching `prev_world_cells`.
pub(crate) fn constrain_organism_to_habitat(
    org: &mut Organism,
    rocks: &[RockObstacle],
    half: f32,
    wall_limit: f32,
    apply_bounce: bool,
) {
    let margin = org.body.bounding_radius + 8.0;
    let lim = (wall_limit - margin).max(half * 0.5);
    if org.x < -lim {
        org.x = -lim;
        if apply_bounce {
            org.vx = org.vx.abs() * 0.45;
        }
    } else if org.x > lim {
        org.x = lim;
        if apply_bounce {
            org.vx = -org.vx.abs() * 0.45;
        }
    }
    if org.y < -lim {
        org.y = -lim;
        if apply_bounce {
            org.vy = org.vy.abs() * 0.45;
        }
    } else if org.y > lim {
        org.y = lim;
        if apply_bounce {
            org.vy = -org.vy.abs() * 0.45;
        }
    }

    org.update_world_cells();
    for (ri, rock) in rocks.iter().enumerate() {
        let dx_c = org.x - rock.x;
        let dy_c = org.y - rock.y;
        let broad = rock.radius + org.body.bounding_radius + 4.0;
        if dx_c * dx_c + dy_c * dy_c > broad * broad {
            continue;
        }
        let mut push_x = 0.0f32;
        let mut push_y = 0.0f32;
        let mut max_pen = 0.0f32;
        for (ci, &(cx, cy, cr, _)) in org.world_cells.iter().enumerate() {
            let dx = cx - rock.x;
            let dy = cy - rock.y;
            let d2 = dx * dx + dy * dy;
            let min_d = rock.radius + cr;
            if d2 < min_d * min_d {
                let (nx, ny, pen) = if d2 > 1e-4 {
                    let d = d2.sqrt();
                    (dx / d, dy / d, min_d - d)
                } else {
                    let (ux, uy) = deterministic_unit_vec(org.id, ri as u32, ci as u32, 0x70C4);
                    (ux, uy, min_d)
                };
                push_x += nx * pen;
                push_y += ny * pen;
                max_pen = max_pen.max(pen);
            }
        }
        if max_pen > 0.0 {
            let pm = (push_x * push_x + push_y * push_y).sqrt();
            let (nx, ny) = if pm > 1e-4 {
                (push_x / pm, push_y / pm)
            } else {
                deterministic_unit_vec(org.id, ri as u32, 0, 0x70C4)
            };
            org.x += nx * max_pen;
            org.y += ny * max_pen;
            if apply_bounce {
                let vn = org.vx * nx + org.vy * ny;
                if vn < 0.0 {
                    org.vx -= nx * vn * 1.25;
                    org.vy -= ny * vn * 1.25;
                }
            }
            org.update_world_cells();
        }
    }

    // Re-clamp against basin walls after rock push.
    org.x = org.x.clamp(-lim, lim);
    org.y = org.y.clamp(-lim, lim);
    org.update_world_cells();
}

/// Niche-differentiated nutrient absorption efficiency for `(NutrientKind, CellType)`.
#[inline]
fn nutrient_efficiency(kind: NutrientKind, cell_type: CellType) -> f32 {
    match kind {
        NutrientKind::Plankton => match cell_type {
            CellType::Photo => 1.0,
            CellType::Core => 0.58,
            CellType::Flagellum => 0.45,
            CellType::Jaw => 0.25,
            CellType::Eye | CellType::Armor => 0.0,
        },
        NutrientKind::Mineral => match cell_type {
            CellType::Core => 1.0,
            CellType::Armor => 0.85,
            CellType::Flagellum => 0.55,
            CellType::Jaw => 0.40,
            CellType::Photo => 0.35,
            CellType::Eye => 0.0,
        },
        NutrientKind::Carrion => match cell_type {
            CellType::Jaw => 1.0,
            CellType::Flagellum => 0.30,
            CellType::Core => 0.28,
            CellType::Photo => 0.20,
            CellType::Eye | CellType::Armor => 0.0,
        },
    }
}

impl Simulation {
    /// Step 3: Integrate forces, anisotropic drag, currents, walls, rocks, and energy deltas.
    pub(crate) fn integrate_physics(&mut self, flow_phase: f32, half: f32, wall_limit: f32) {
        let rocks = &self.habitat.rocks;
        let mode = self.habitat.mode;
        let world_size = self.habitat.world_size;
        let current_strength = self.config.current_strength;

        for (org, eval) in self.organisms.iter_mut().zip(self.evals_buf.drain(..)) {
            org.prev_x = org.x;
            org.prev_y = org.y;
            org.prev_heading = org.heading;
            org.snapshot_prev_world_cells();

            org.brain = eval.next_brain;
            org.age += 1;
            if org.birth_age < BIRTH_ANIM_TICKS as u32 {
                org.birth_age += 1;
            }
            if org.repro_cooldown > 0 {
                org.repro_cooldown -= 1;
            }
            for cd in &mut org.jaw_cooldowns {
                if *cd > 0 {
                    *cd -= 1;
                }
            }
            org.bite_flash *= 0.84;
            org.hurt_flash *= 0.82;
            org.squash *= 0.80;

            let inv_mass = 1.0 / org.body.total_mass.max(0.5);
            let inv_inertia = 1.0 / org.body.inertia.max(12.0);
            org.vx += eval.fx * inv_mass;
            org.vy += eval.fy * inv_mass;
            let d_omega = eval.torque * inv_inertia;
            org.omega += d_omega;
            org.squash = (org.squash + d_omega * 0.65).clamp(-1.0, 1.0);

            // Anisotropic low-Reynolds hydrodynamic drag.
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

            let spd_sq = org.vx * org.vx + org.vy * org.vy;
            let max_spd = 5.4;
            if spd_sq > max_spd * max_spd {
                let s = max_spd / spd_sq.sqrt();
                org.vx *= s;
                org.vy *= s;
            }

            let (cx, cy) =
                Habitat::current_raw(world_size, mode, org.x, org.y, flow_phase, current_strength);
            org.x += org.vx + cx;
            org.y += org.vy + cy;
            org.heading = (org.heading + org.omega).rem_euclid(TAU);

            constrain_organism_to_habitat(org, rocks, half, wall_limit, true);

            let senescence = if org.age > org.max_age {
                let overtime = (org.age - org.max_age) as f32 / 180.0;
                0.28 + overtime * 0.65
            } else {
                0.0
            };
            org.photo_energy_gained += eval.photo_gain;
            org.energy = (org.energy + eval.energy_delta - senescence).min(org.body.max_energy);

            // Survivors slowly heal cracked cells and smoothly bud severed peripheral organs when well-fed.
            for (ci, hp) in org.cell_hp.iter_mut().enumerate() {
                if *hp > 0.0 && *hp < 1.0 {
                    *hp = (*hp + 0.0045).min(1.0);
                }
                if *hp > 0.0 {
                    if let Some(bud) = org.cell_bud.get_mut(ci) {
                        if *bud < 1.0 {
                            *bud = (*bud + 0.036).min(1.0);
                        }
                    }
                }
            }
            if org.energy > org.body.max_energy * 0.66 && org.age.is_multiple_of(40) {
                for ci in 1..org.cell_hp.len() {
                    if org.cell_hp[ci] <= 0.0 {
                        let parent =
                            org.body.cells.get(ci).map(|c| c.parent_cell).unwrap_or(0) as usize;
                        if org.is_cell_alive(parent) {
                            org.cell_hp[ci] = 0.40;
                            if let Some(bud) = org.cell_bud.get_mut(ci) {
                                *bud = 0.0;
                            }
                            org.energy -= 6.0;
                            break;
                        }
                    }
                }
            }
        }
    }

    /// Step 4: Discrete organic nutrient ingestion specialized by organ & nutrient kind.
    /// Absorbed droplets grant energy immediately (preserving exact determinism) while smoothly
    /// gliding into and dissolving inside the eating cell over `ABSORB_TICKS`.
    pub(crate) fn consume_nutrients(&mut self) {
        let nut_len = self.habitat.nutrients.len();
        self.consumed_buf.clear();
        self.consumed_buf.resize(nut_len, false);

        for org in &mut self.organisms {
            if org.energy <= 0.0 {
                continue;
            }
            for ni in 0..nut_len {
                if self.consumed_buf[ni] || self.habitat.nutrients[ni].fade_ticks > 0 {
                    continue;
                }
                let nut = self.habitat.nutrients[ni];
                let dx_o = nut.x - org.x;
                let dy_o = nut.y - org.y;
                let broad = org.body.bounding_radius + nut.radius + 3.0;
                if dx_o * dx_o + dy_o * dy_o > broad * broad {
                    continue;
                }
                for (ci, &(cx, cy, cr, _)) in org.world_cells.iter().enumerate() {
                    if !org.is_cell_alive(ci) {
                        continue;
                    }
                    let ctype = org.body.cells[ci].cell_type;
                    let eff = nutrient_efficiency(nut.kind, ctype);
                    if eff <= 0.0 {
                        continue;
                    }
                    let dx = nut.x - cx;
                    let dy = nut.y - cy;
                    let reach = cr + nut.radius + 2.5;
                    if dx * dx + dy * dy <= reach * reach {
                        let gained = nut.energy * eff;
                        org.energy = (org.energy + gained).min(org.body.max_energy);
                        org.forage_energy_gained += gained;
                        let target = &mut self.habitat.nutrients[ni];
                        target.fade_ticks = 1;
                        target.eater_id = org.id;
                        target.eater_cell = ci as u8;
                        target.absorb_x = cx;
                        target.absorb_y = cy;
                        self.consumed_buf[ni] = true;
                        break;
                    }
                }
            }
        }
    }

    /// Step 5: Cell-to-cell physical collisions, post-separation rock/wall clamping,
    /// and Jaw-vs-Armor predation with cooldowns and continuous genetic immunity.
    pub(crate) fn resolve_collisions_and_predation(
        &mut self,
        half: f32,
        wall_limit: f32,
        tick_rng: &mut FastRng,
    ) {
        let n = self.organisms.len();
        self.bite_events_buf.clear();
        let predation = self.config.predation;

        // Active mandible grapple phase: pull latched prey into snapping jaws and thrash violently.
        for i in 0..n {
            let Some(mut g) = self.organisms[i].grapple else {
                continue;
            };
            if self.organisms[i].energy <= 0.0
                || !self.organisms[i].is_cell_alive(g.att_cell as usize)
            {
                self.organisms[i].grapple = None;
                continue;
            }
            let Some(j) = self.organisms.iter().position(|o| o.id == g.victim_id) else {
                self.organisms[i].grapple = None;
                continue;
            };
            if j == i
                || self.organisms[j].energy <= 0.0
                || !self.organisms[j].is_cell_alive(g.vic_cell as usize)
                || g.hold_ticks == 0
            {
                self.organisms[i].grapple = None;
                continue;
            }
            let (ax, ay, ar, _) = self.organisms[i].world_cells[g.att_cell as usize];
            let (bx, by, br, _) = self.organisms[j].world_cells[g.vic_cell as usize];
            let dx = bx - ax;
            let dy = by - ay;
            let dist = (dx * dx + dy * dy).sqrt();
            let reach = ar + br;
            if dist > reach * 2.85 {
                self.organisms[i].grapple = None;
                continue;
            }
            g.hold_ticks = g.hold_ticks.saturating_sub(1);
            self.organisms[i].grapple = Some(g);

            // Spring tether pulls prey tight into predator mandibles while shaking both sideways.
            let (nx, ny) = if dist > 1e-3 {
                (dx / dist, dy / dist)
            } else {
                deterministic_unit_vec(
                    self.organisms[i].id,
                    self.organisms[j].id,
                    g.att_cell as u32,
                    g.vic_cell as u32,
                )
            };
            let px_dir = -ny;
            let py_dir = nx;
            let thrash = (self.step as f32 * 1.85 + self.organisms[i].id as f32 * 0.73).sin();
            let pull = (dist - reach * 0.72).max(0.0) * 0.16;

            let inv_mi = 1.0 / self.organisms[i].body.total_mass.max(0.5);
            let inv_mj = 1.0 / self.organisms[j].body.total_mass.max(0.5);
            let inv_sum = (inv_mi + inv_mj).max(1e-4);
            let si = inv_mi / inv_sum;
            let sj = inv_mj / inv_sum;

            self.organisms[i].vx += nx * pull * si + px_dir * thrash * 0.24;
            self.organisms[i].vy += ny * pull * si + py_dir * thrash * 0.24;
            self.organisms[j].vx -= nx * pull * sj + px_dir * thrash * 0.42;
            self.organisms[j].vy -= ny * pull * sj + py_dir * thrash * 0.42;
            self.organisms[i].omega += thrash * 0.045;
            self.organisms[j].omega -= thrash * 0.075;
            self.organisms[i].squash = (self.organisms[i].squash + thrash * 0.18).clamp(-1.0, 1.0);
            self.organisms[j].squash = (self.organisms[j].squash - thrash * 0.26).clamp(-1.0, 1.0);
            self.organisms[j].hurt_flash = self.organisms[j].hurt_flash.max(0.32);

            // Chew repeatedly every time the latched jaw comes off cooldown.
            let cd = self.organisms[i]
                .jaw_cooldowns
                .get(g.att_cell as usize)
                .copied()
                .unwrap_or(0);
            if cd == 0 && self.organisms[i].energy >= BITE_ENERGY_COST {
                let tb = self.organisms[j].body.cells[g.vic_cell as usize].cell_type;
                let blocked = tb == CellType::Armor;
                let base = (5.4 + ar * 0.90) * predation;
                let dmg = if blocked { base * 0.20 } else { base };
                self.bite_events_buf.push(BiteEvent {
                    attacker: i,
                    victim: j,
                    att_cell: g.att_cell,
                    vic_cell: g.vic_cell,
                    dmg,
                    jx: ax,
                    jy: ay,
                    px: bx,
                    py: by,
                    blocked,
                });
            }
        }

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

                let mut sep_x = 0.0f32;
                let mut sep_y = 0.0f32;
                let mut hit_count = 0u32;
                let mut cached_dist: Option<f32> = None;

                let rel_vx = self.organisms[i].vx - self.organisms[j].vx;
                let rel_vy = self.organisms[i].vy - self.organisms[j].vy;
                let rel_spd = (rel_vx * rel_vx + rel_vy * rel_vy).sqrt();

                let ci_len = self.organisms[i].world_cells.len();
                let cj_len = self.organisms[j].world_cells.len();
                for a in 0..ci_len {
                    if !self.organisms[i].is_cell_alive(a) {
                        continue;
                    }
                    let (ax, ay, ar, _) = self.organisms[i].world_cells[a];
                    let ta = self.organisms[i].body.cells[a].cell_type;
                    let cd_a = self.organisms[i].jaw_cooldowns.get(a).copied().unwrap_or(0);
                    for b in 0..cj_len {
                        if !self.organisms[j].is_cell_alive(b) {
                            continue;
                        }
                        let (bx, by, br, _) = self.organisms[j].world_cells[b];
                        let tb = self.organisms[j].body.cells[b].cell_type;
                        let cd_b = self.organisms[j].jaw_cooldowns.get(b).copied().unwrap_or(0);
                        let dx = bx - ax;
                        let dy = by - ay;
                        let d2 = dx * dx + dy * dy;
                        let min_d = ar + br;
                        if d2 < min_d * min_d {
                            let (nx, ny, pen) = if d2 > 1e-4 {
                                let d = d2.sqrt();
                                (dx / d, dy / d, min_d - d)
                            } else {
                                let (ux, uy) = deterministic_unit_vec(
                                    self.organisms[i].id,
                                    self.organisms[j].id,
                                    a as u32,
                                    b as u32,
                                );
                                (ux, uy, min_d * 0.65)
                            };
                            sep_x += nx * pen;
                            sep_y += ny * pen;
                            hit_count += 1;

                            if (ta == CellType::Jaw && cd_a == 0)
                                || (tb == CellType::Jaw && cd_b == 0)
                            {
                                let dist = *cached_dist.get_or_insert_with(|| {
                                    self.organisms[i].genome.evolutionary_distance_with_bodies(
                                        &self.organisms[i].body,
                                        &self.organisms[j].genome,
                                        &self.organisms[j].body,
                                    )
                                });
                                if ta == CellType::Jaw
                                    && cd_a == 0
                                    && self.organisms[i].energy >= BITE_ENERGY_COST
                                {
                                    let starving = self.organisms[i].energy
                                        < self.organisms[i].body.max_energy * 0.25;
                                    let can_bite = dist > BITE_MIN_GENETIC_DIST
                                        || (starving && dist > STARVATION_BITE_DIST);
                                    if can_bite {
                                        let blocked = tb == CellType::Armor;
                                        let base = (5.4 + ar * 0.90 + rel_spd * 1.3) * predation;
                                        let dmg = if blocked { base * 0.20 } else { base };
                                        self.bite_events_buf.push(BiteEvent {
                                            attacker: i,
                                            victim: j,
                                            att_cell: a as u8,
                                            vic_cell: b as u8,
                                            dmg,
                                            jx: ax,
                                            jy: ay,
                                            px: bx,
                                            py: by,
                                            blocked,
                                        });
                                    }
                                }
                                if tb == CellType::Jaw
                                    && cd_b == 0
                                    && self.organisms[j].energy >= BITE_ENERGY_COST
                                {
                                    let starving = self.organisms[j].energy
                                        < self.organisms[j].body.max_energy * 0.25;
                                    let can_bite = dist > BITE_MIN_GENETIC_DIST
                                        || (starving && dist > STARVATION_BITE_DIST);
                                    if can_bite {
                                        let blocked = ta == CellType::Armor;
                                        let base = (5.4 + br * 0.90 + rel_spd * 1.3) * predation;
                                        let dmg = if blocked { base * 0.20 } else { base };
                                        self.bite_events_buf.push(BiteEvent {
                                            attacker: j,
                                            victim: i,
                                            att_cell: b as u8,
                                            vic_cell: a as u8,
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

                    // Direct contact pathogen transmission (higher between genetically similar hosts).
                    if self.organisms[i].infection > 0.14 || self.organisms[j].infection > 0.14 {
                        let dist = *cached_dist.get_or_insert_with(|| {
                            self.organisms[i].genome.evolutionary_distance_with_bodies(
                                &self.organisms[i].body,
                                &self.organisms[j].genome,
                                &self.organisms[j].body,
                            )
                        });
                        let inf_i = self.organisms[i].infection;
                        let str_i = self.organisms[i].infection_strain;
                        let inf_j = self.organisms[j].infection;
                        let str_j = self.organisms[j].infection_strain;
                        if inf_i > 0.14 {
                            let r1 = tick_rng.random::<f32>();
                            contact_transmission(inf_i, str_i, &mut self.organisms[j], dist, r1);
                        }
                        if inf_j > 0.14 {
                            let r2 = tick_rng.random::<f32>();
                            contact_transmission(inf_j, str_j, &mut self.organisms[i], dist, r2);
                        }
                    }
                }
            }
        }

        // Apply rock + wall clamping once after cell-cell separation and resync world_cells
        // while keeping the pre-tick `prev_world_cells` intact for GPU motion interpolation.
        for org in &mut self.organisms {
            constrain_organism_to_habitat(org, &self.habitat.rocks, half, wall_limit, false);
        }

        // Apply sustained chewing damage, per-cell structural cracking, dismemberment & shatter kills.
        let bite_events = std::mem::take(&mut self.bite_events_buf);
        for ev in &bite_events {
            if self.organisms[ev.attacker].energy < BITE_ENERGY_COST
                || self.organisms[ev.victim].energy <= 0.0
                || !self.organisms[ev.attacker].is_cell_alive(ev.att_cell as usize)
                || !self.organisms[ev.victim].is_cell_alive(ev.vic_cell as usize)
            {
                continue;
            }
            if let Some(cd) = self.organisms[ev.attacker]
                .jaw_cooldowns
                .get_mut(ev.att_cell as usize)
            {
                if *cd > 0 {
                    continue;
                }
                *cd = JAW_COOLDOWN_TICKS;
            }
            self.organisms[ev.attacker].energy -= BITE_ENERGY_COST;

            let sym_shield = if self.organisms[ev.victim].symbiont_id != 0 {
                0.84
            } else {
                1.0
            };
            let scaled_dmg = ev.dmg * sym_shield;
            let stolen = scaled_dmg.min(self.organisms[ev.victim].energy.max(0.0));
            self.organisms[ev.victim].energy -= stolen;
            // Predation vector transmission: biting an infected host risks pathogen transfer.
            let vic_inf = self.organisms[ev.victim].infection;
            let vic_strain = self.organisms[ev.victim].infection_strain;
            if vic_inf > 0.12 && !ev.blocked {
                let r_vec = tick_rng.random::<f32>();
                contact_transmission(
                    vic_inf,
                    vic_strain,
                    &mut self.organisms[ev.attacker],
                    0.22,
                    r_vec,
                );
            }
            let vic_toxin = self.organisms[ev.victim].genome.toxin.clamp(0.0, 1.0);
            let att_resist = self.organisms[ev.attacker]
                .genome
                .toxin_resist
                .clamp(0.0, 1.0);
            let eff_venom = (vic_toxin - att_resist * 0.88).max(0.0);
            let venom_triggered = !ev.blocked && eff_venom > 0.14;
            let venom_breaks_grapple = venom_triggered && eff_venom > 0.28;
            let trophic_mul = if venom_triggered {
                (1.0 - eff_venom * 0.65).max(0.20)
            } else {
                1.0
            };
            let gained = stolen * TROPHIC_TRANSFER * trophic_mul;
            self.organisms[ev.attacker].energy = (self.organisms[ev.attacker].energy + gained)
                .min(self.organisms[ev.attacker].body.max_energy);
            self.organisms[ev.attacker].bite_energy_gained += gained;
            self.organisms[ev.attacker].bite_flash = 1.0;
            self.organisms[ev.attacker].squash =
                (self.organisms[ev.attacker].squash + 0.72).clamp(-1.0, 1.0);

            let spilled = stolen * CARRION_SPILL_FRAC;
            let mx = (ev.jx + ev.px) * 0.5;
            let my = (ev.jy + ev.py) * 0.5;
            let base_ang = (ev.py - ev.jy).atan2(ev.px - ev.jx);
            let jitter_hash = self.effect_nonce.wrapping_mul(0x9E37_79B9)
                ^ self.organisms[ev.attacker].id.wrapping_mul(0x85EB_CA6B)
                ^ self.organisms[ev.victim].id;
            let jitter = (((jitter_hash & 0xFFFF) as f32 / 65535.0) - 0.5) * 0.60;
            let impact_ang = base_ang + jitter;
            let nx = base_ang.cos();
            let ny = base_ang.sin();
            let victim_hue = self.organisms[ev.victim].genome.hue;
            let att_id = self.organisms[ev.attacker].id;
            let vic_id = self.organisms[ev.victim].id;

            if venom_triggered {
                let poison_dmg = eff_venom * (8.5 + 5.0 * eff_venom);
                self.organisms[ev.attacker].energy =
                    (self.organisms[ev.attacker].energy - poison_dmg).max(0.0);
                self.organisms[ev.attacker].hurt_flash =
                    (self.organisms[ev.attacker].hurt_flash + eff_venom).min(1.0);
                self.organisms[ev.attacker].squash =
                    (self.organisms[ev.attacker].squash - 0.65 * eff_venom).clamp(-1.0, 1.0);
                self.organisms[ev.attacker].vx -= nx * 0.45 * eff_venom;
                self.organisms[ev.attacker].vy -= ny * 0.45 * eff_venom;
                self.recent_venom += 1;
                if venom_breaks_grapple {
                    self.organisms[ev.attacker].grapple = None;
                }
                self.add_effect(
                    mx,
                    my,
                    20.0 + eff_venom * 18.0,
                    impact_ang + std::f32::consts::PI,
                    28,
                    8.0,
                    0.28,
                );
            }

            // Crack the struck cell structurally so prey visibly breaks open over multiple chomps.
            let vic_ci = ev.vic_cell as usize;
            let vic_type = self.organisms[ev.victim].body.cells[vic_ci].cell_type;
            let hp_dmg = (ev.dmg * 0.068) * cell_durability(vic_type);
            let new_cell_hp = if let Some(hp) = self.organisms[ev.victim].cell_hp.get_mut(vic_ci) {
                *hp = (*hp - hp_dmg).max(0.0);
                *hp
            } else {
                0.0
            };

            let core_ruptured = vic_ci == 0 && new_cell_hp <= 0.0;
            let killed = core_ruptured || self.organisms[ev.victim].energy <= 0.0;
            let cell_ripped = !killed && vic_ci != 0 && new_cell_hp <= 0.0;

            if !ev.blocked {
                self.recent_bites += 1;
            }
            self.recent_event_pan = (mx / half).clamp(-1.0, 1.0);
            self.has_recent_event = true;

            if killed {
                self.organisms[ev.victim].energy = 0.0;
                self.organisms[ev.attacker].kills =
                    self.organisms[ev.attacker].kills.saturating_add(1);
                self.organisms[ev.attacker].grapple = None;
                self.recent_lysis += 1;

                // Violent whole-body disassembly: shatter every remaining intact cell outward!
                let vx = self.organisms[ev.victim].x;
                let vy = self.organisms[ev.victim].y;
                let lysis_r =
                    (self.organisms[ev.victim].body.bounding_radius * 2.25).clamp(26.0, 68.0);
                let mut shatter_cells = Vec::new();
                for ci in 0..self.organisms[ev.victim].cell_hp.len() {
                    if self.organisms[ev.victim].cell_hp[ci] > 0.0 {
                        self.organisms[ev.victim].cell_hp[ci] = 0.0;
                        let (cx, cy, _, _) = self.organisms[ev.victim].world_cells[ci];
                        let rx = cx - vx;
                        let ry = cy - vy;
                        let rd = (rx * rx + ry * ry).sqrt();
                        let (ox, oy) = if rd > 0.5 {
                            (rx / rd, ry / rd)
                        } else {
                            (nx, ny)
                        };
                        let speed = tick_rng.random_range(1.4..3.2);
                        let debris = make_debris_cell(
                            &self.organisms[ev.victim],
                            ci,
                            ox * 0.72 + nx * 0.28,
                            oy * 0.72 + ny * 0.28,
                            speed,
                            tick_rng,
                        );
                        shatter_cells.push((cx, cy, debris));
                    }
                }
                for (cx, cy, debris) in shatter_cells {
                    let burst_ang = debris.vy.atan2(debris.vx);
                    self.add_debris(debris);
                    self.add_effect(cx, cy, 18.0, burst_ang, 22, 0.0, victim_hue);
                }
                self.habitat.deposit_alarm_plume(vx, vy, 1.4);
                self.add_effect(vx, vy, lysis_r, impact_ang, 40, 7.0, victim_hue);
                if self.organisms[ev.victim].infection > 0.18 {
                    self.add_effect(vx, vy, lysis_r * 0.85, impact_ang, 34, 9.0, 0.28);
                    self.recent_spores = self.recent_spores.saturating_add(1);
                }
            } else if ev.blocked {
                self.recent_deflect += 1;
                self.organisms[ev.attacker].grapple = None;
                self.add_effect(mx, my, 15.0, impact_ang, 14, 5.0, 0.72);
            } else if cell_ripped {
                // Dismemberment: rip this cell (+ downstream branch) cleanly off the live prey!
                let severed = self.organisms[ev.victim].sever_cell_subtree(vic_ci);
                let mut debris_list = Vec::with_capacity(severed.len());
                for &sci in &severed {
                    let (sx, sy, _, _) = self.organisms[ev.victim].world_cells[sci];
                    let speed = tick_rng.random_range(1.6..3.1);
                    let d = make_debris_cell(
                        &self.organisms[ev.victim],
                        sci,
                        -nx * 0.35 + tick_rng.random_range(-0.6..0.6),
                        -ny * 0.35 + tick_rng.random_range(-0.6..0.6),
                        speed,
                        tick_rng,
                    );
                    debris_list.push((sx, sy, d));
                }
                let tear_bonus = (severed.len() as f32 * 3.8).min(12.0);
                self.organisms[ev.attacker].energy = (self.organisms[ev.attacker].energy
                    + tear_bonus)
                    .min(self.organisms[ev.attacker].body.max_energy);
                self.organisms[ev.attacker].bite_energy_gained += tear_bonus;
                self.organisms[ev.victim].hurt_flash = 1.0;
                self.organisms[ev.victim].squash =
                    (self.organisms[ev.victim].squash - 0.95).clamp(-1.0, 1.0);
                self.organisms[ev.victim].vx += nx * 0.75;
                self.organisms[ev.victim].vy += ny * 0.75;
                self.organisms[ev.attacker].vx -= nx * 0.30;
                self.organisms[ev.attacker].vy -= ny * 0.30;

                for (sx, sy, debris) in debris_list {
                    let burst_ang = debris.vy.atan2(debris.vx);
                    self.add_debris(debris);
                    self.add_effect(sx, sy, 22.0, burst_ang, 28, 7.0, victim_hue);
                    self.add_effect(sx, sy, 24.0, burst_ang, 24, 0.0, victim_hue);
                    self.habitat.spawn_carrion(sx, sy, 5.5, tick_rng);
                }
                self.habitat.deposit_alarm_plume(mx, my, 0.95);
                self.recent_lysis += 1;

                // Retarget grapple onto the next surviving cell on the victim unless venom forces release.
                self.organisms[ev.attacker].grapple = if venom_breaks_grapple {
                    None
                } else {
                    let next_cell = (0..self.organisms[ev.victim].cell_hp.len())
                        .rev()
                        .find(|&ci| self.organisms[ev.victim].is_cell_alive(ci));
                    next_cell.map(|nc| GrappleState {
                        victim_id: vic_id,
                        att_cell: ev.att_cell,
                        vic_cell: nc as u8,
                        hold_ticks: GRAPPLE_HOLD_TICKS,
                    })
                };
            } else {
                // Sustained violent bite: lock jaw onto victim (unless venom repels it), recoil/shake, spray & siphon.
                if !venom_breaks_grapple {
                    self.organisms[ev.attacker].grapple = Some(GrappleState {
                        victim_id: vic_id,
                        att_cell: ev.att_cell,
                        vic_cell: ev.vic_cell,
                        hold_ticks: GRAPPLE_HOLD_TICKS,
                    });
                }
                self.organisms[ev.victim].hurt_flash = 1.0;
                self.organisms[ev.victim].squash =
                    (self.organisms[ev.victim].squash - 0.80).clamp(-1.0, 1.0);
                self.organisms[ev.attacker].vx += nx * 0.16;
                self.organisms[ev.attacker].vy += ny * 0.16;
                self.organisms[ev.victim].vx += nx * 0.42;
                self.organisms[ev.victim].vy += ny * 0.42;
                self.habitat.deposit_alarm_plume(mx, my, 0.55);
                if spilled >= 3.2 {
                    self.habitat.spawn_carrion(mx, my, spilled, tick_rng);
                }
                self.add_effect(mx, my, 22.0, impact_ang, 24, 0.0, victim_hue);
                self.add_effect_tracked(
                    ev.px,
                    ev.py,
                    ev.jx,
                    ev.jy,
                    20,
                    6.0,
                    victim_hue,
                    vic_id,
                    ev.vic_cell,
                    att_id,
                    ev.att_cell,
                );
            }
        }
        self.bite_events_buf = bite_events;
    }
}
