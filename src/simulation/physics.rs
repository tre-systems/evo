//! Swimming through water, staying out of rocks and walls, and eating what is touched.

use crate::genes::CellType;
use crate::habitat::{Habitat, NutrientKind, RockObstacle};
use crate::simulation::organism::deterministic_unit_vec;
use crate::simulation::{Organism, Simulation, BIRTH_ANIM_TICKS};
use std::f32::consts::TAU;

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
}
