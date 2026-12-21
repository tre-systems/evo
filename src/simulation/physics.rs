//! Hydrodynamic motion integration, rock/wall containment, niche-differentiated
//! nutrient ingestion, cell-cell collision separation, and jaw-vs-armor predation.

use crate::genes::CellType;
use crate::habitat::{Habitat, NutrientKind, RockObstacle};
use crate::simulation::organism::deterministic_unit_vec;
use crate::simulation::rng::FastRng;
use crate::simulation::{Organism, Simulation, BIRTH_ANIM_TICKS};
use std::f32::consts::TAU;

const JAW_COOLDOWN_TICKS: u8 = 8;
const BITE_ENERGY_COST: f32 = 1.2;
const TROPHIC_TRANSFER: f32 = 0.52;
const CARRION_SPILL_FRAC: f32 = 0.40;
/// Continuous genetic distance threshold preventing immediate mother-daughter matricide.
const BITE_MIN_GENETIC_DIST: f32 = 0.14;
/// Lower threshold allowing starvation cannibalism on distinct kin when critically low.
const STARVATION_BITE_DIST: f32 = 0.04;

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
            CellType::Core => 0.90,
            CellType::Flagellum => 0.45,
            CellType::Jaw => 0.25,
            CellType::Eye | CellType::Armor => 0.0,
        },
        NutrientKind::Mineral => match cell_type {
            CellType::Core => 1.0,
            CellType::Flagellum => 0.55,
            CellType::Armor => 0.45,
            CellType::Jaw => 0.40,
            CellType::Photo => 0.35,
            CellType::Eye => 0.0,
        },
        NutrientKind::Carrion => match cell_type {
            CellType::Jaw => 1.0,
            CellType::Core => 0.65,
            CellType::Flagellum => 0.30,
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
        }
    }

    /// Step 4: Discrete organic nutrient ingestion specialized by organ & nutrient kind.
    pub(crate) fn consume_nutrients(&mut self) {
        let nut_len = self.habitat.nutrients.len();
        self.consumed_buf.clear();
        self.consumed_buf.resize(nut_len, false);

        for org in &mut self.organisms {
            if org.energy <= 0.0 {
                continue;
            }
            for (ni, nut) in self.habitat.nutrients.iter().enumerate() {
                if self.consumed_buf[ni] {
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
                        self.consumed_buf[ni] = true;
                        break;
                    }
                }
            }
        }
        for ni in (0..nut_len).rev() {
            if self.consumed_buf[ni] {
                self.habitat.nutrients.swap_remove(ni);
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
                    let (ax, ay, ar, _) = self.organisms[i].world_cells[a];
                    let ta = self.organisms[i].body.cells[a].cell_type;
                    let cd_a = self.organisms[i].jaw_cooldowns.get(a).copied().unwrap_or(0);
                    for b in 0..cj_len {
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
                                    self.organisms[i]
                                        .genome
                                        .evolutionary_distance(&self.organisms[j].genome)
                                });
                                if ta == CellType::Jaw && cd_a == 0 {
                                    let starving = self.organisms[i].energy
                                        < self.organisms[i].body.max_energy * 0.25;
                                    let can_bite = dist > BITE_MIN_GENETIC_DIST
                                        || (starving && dist > STARVATION_BITE_DIST);
                                    if can_bite {
                                        let blocked = tb == CellType::Armor;
                                        let base = (9.5 + ar * 1.45 + rel_spd * 2.6) * predation;
                                        let dmg = if blocked { base * 0.18 } else { base };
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
                                if tb == CellType::Jaw && cd_b == 0 {
                                    let starving = self.organisms[j].energy
                                        < self.organisms[j].body.max_energy * 0.25;
                                    let can_bite = dist > BITE_MIN_GENETIC_DIST
                                        || (starving && dist > STARVATION_BITE_DIST);
                                    if can_bite {
                                        let blocked = ta == CellType::Armor;
                                        let base = (9.5 + br * 1.45 + rel_spd * 2.6) * predation;
                                        let dmg = if blocked { base * 0.18 } else { base };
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
                }
            }
        }

        // Apply rock + wall clamping once after cell-cell separation and resync world_cells
        // while keeping the pre-tick `prev_world_cells` intact for GPU motion interpolation.
        for org in &mut self.organisms {
            constrain_organism_to_habitat(org, &self.habitat.rocks, half, wall_limit, false);
        }

        // Apply bite damage, cooldowns, cost, trophic transfer, carrion spill, and live effects.
        let bite_events = std::mem::take(&mut self.bite_events_buf);
        for ev in &bite_events {
            if self.organisms[ev.attacker].energy <= 0.0 || self.organisms[ev.victim].energy <= 0.0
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
            self.organisms[ev.attacker].energy =
                (self.organisms[ev.attacker].energy - BITE_ENERGY_COST).max(0.0);

            let stolen = ev.dmg.min(self.organisms[ev.victim].energy.max(0.0));
            self.organisms[ev.victim].energy -= stolen;
            let gained = stolen * TROPHIC_TRANSFER;
            self.organisms[ev.attacker].energy = (self.organisms[ev.attacker].energy + gained)
                .min(self.organisms[ev.attacker].body.max_energy);
            self.organisms[ev.attacker].bite_energy_gained += gained;
            self.organisms[ev.attacker].bite_flash = 1.0;
            self.organisms[ev.attacker].squash =
                (self.organisms[ev.attacker].squash + 0.65).clamp(-1.0, 1.0);

            let spilled = stolen * CARRION_SPILL_FRAC;
            let mx = (ev.jx + ev.px) * 0.5;
            let my = (ev.jy + ev.py) * 0.5;
            let base_ang = (ev.py - ev.jy).atan2(ev.px - ev.jx);
            let jitter_hash = self.effect_nonce.wrapping_mul(0x9E37_79B9)
                ^ self.organisms[ev.attacker].id.wrapping_mul(0x85EB_CA6B)
                ^ self.organisms[ev.victim].id;
            let jitter = (((jitter_hash & 0xFFFF) as f32 / 65535.0) - 0.5) * 0.55;
            let impact_ang = base_ang + jitter;
            let victim_hue = self.organisms[ev.victim].genome.hue;
            let killed = self.organisms[ev.victim].energy <= 0.0;
            let att_id = self.organisms[ev.attacker].id;
            let vic_id = self.organisms[ev.victim].id;

            self.recent_bites += 1;
            self.recent_event_pan = (mx / half).clamp(-1.0, 1.0);
            self.has_recent_event = true;

            if killed {
                self.organisms[ev.attacker].kills =
                    self.organisms[ev.attacker].kills.saturating_add(1);
                self.recent_lysis += 1;
                let lysis_r =
                    (self.organisms[ev.victim].body.bounding_radius * 2.15).clamp(24.0, 64.0);
                let vx = self.organisms[ev.victim].x;
                let vy = self.organisms[ev.victim].y;
                self.habitat.deposit_alarm_plume(vx, vy, 1.2);
                self.add_effect(vx, vy, lysis_r, impact_ang, 36, 7.0, victim_hue);
            } else if ev.blocked {
                self.recent_deflect += 1;
                self.add_effect(mx, my, 15.0, impact_ang, 14, 5.0, 0.72);
            } else {
                self.organisms[ev.victim].hurt_flash = 1.0;
                self.organisms[ev.victim].squash =
                    (self.organisms[ev.victim].squash - 0.70).clamp(-1.0, 1.0);
                let nx = base_ang.cos();
                let ny = base_ang.sin();
                self.organisms[ev.attacker].vx += nx * 0.22;
                self.organisms[ev.attacker].vy += ny * 0.22;
                self.organisms[ev.victim].vx += nx * 0.35;
                self.organisms[ev.victim].vy += ny * 0.35;
                self.habitat.deposit_alarm_plume(mx, my, 0.55);
                if spilled >= 5.5 {
                    self.habitat.spawn_carrion(mx, my, spilled, tick_rng);
                }
                self.add_effect(mx, my, 20.0, impact_ang, 22, 0.0, victim_hue);
                self.add_effect_tracked(
                    ev.px,
                    ev.py,
                    ev.jx,
                    ev.jy,
                    18,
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
