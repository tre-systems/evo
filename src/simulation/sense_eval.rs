//! Parallel sensory evaluation, directional eye vision with rock occlusion,
//! chemical plume chemotaxis, CTRNN step, propulsion, and energy budget.

use crate::brain::{BrainState, NUM_INPUTS};
use crate::config::SimulationConfig;
use crate::genes::{CellType, MAX_EXPRESSED_CELLS};
use crate::habitat::Habitat;
use crate::simulation::organism::Organism;

/// Half-angle cosine for each directional `Eye` organ (`~52°` half-angle / `~104°` cone).
const EYE_CONE_COS: f32 = 0.62;
/// Short tactile / chemical sensing reach for blind cells or out-of-cone cues.
const BLIND_SENSE_RANGE: f32 = 48.0;

/// Read-only per-organism spatial summary for parallel sensing & brain compute.
#[derive(Clone, Copy)]
pub(crate) struct OrgSenseProxy {
    pub id: u32,
    pub clade_id: u32,
    pub x: f32,
    pub y: f32,
    pub mass: f32,
    pub bounding_radius: f32,
    pub photo_count: u8,
    pub has_jaw: bool,
    pub speed: f32,
    pub camouflage: f32,
    pub display_trait: f32,
    pub sunlight: f32,
}

#[derive(Clone, Copy)]
struct EyeSensor {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
}

/// Per-organism result computed in parallel via Rayon and applied deterministically.
#[derive(Clone)]
pub(crate) struct ParallelEval {
    pub next_brain: BrainState,
    pub fx: f32,
    pub fy: f32,
    pub torque: f32,
    pub energy_delta: f32,
    pub photo_gain: f32,
}

/// Return cone-alignment visibility weight in `[0.35, 1.0]` if `(tx, ty)` is
/// visible and unoccluded from any live `Eye` cell world position; else `0.0`.
#[inline]
fn best_eye_visibility(
    eyes: &[EyeSensor],
    count: usize,
    tx: f32,
    ty: f32,
    habitat: &Habitat,
) -> f32 {
    let mut best_align = -1.0f32;
    for eye in &eyes[..count] {
        let ex = tx - eye.x;
        let ey = ty - eye.y;
        let d2 = ex * ex + ey * ey;
        if d2 <= 1e-4 {
            continue;
        }
        let inv_d = 1.0 / d2.sqrt();
        let align = (ex * eye.dx + ey * eye.dy) * inv_d;
        if align >= EYE_CONE_COS
            && align > best_align
            && !habitat.line_occluded_by_rock(eye.x, eye.y, tx, ty)
        {
            best_align = align;
        }
    }
    if best_align >= EYE_CONE_COS {
        let cone_w = ((best_align - EYE_CONE_COS) / (1.0 - EYE_CONE_COS)).clamp(0.0, 1.0);
        0.35 + 0.65 * cone_w
    } else {
        0.0
    }
}

/// Smooth obstacle lateral cue avoiding the discontinuous `signum()` jump at `ly == 0`.
#[inline]
fn smooth_side_cue(ly: f32, tie_id: u32) -> f32 {
    if ly.abs() < 1e-4 {
        if tie_id & 1 == 0 {
            0.35
        } else {
            -0.35
        }
    } else {
        ly / (ly.abs() + 0.22)
    }
}

/// Pure, parallelizable sensory + CTRNN + propulsion + photosynthesis evaluation
/// for one organism. Zero hardcoded steering!
pub(crate) fn evaluate_organism(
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
    let blind_sq = BLIND_SENSE_RANGE * BLIND_SENSE_RANGE;
    let has_eyes = org.body.eye_count > 0;

    // Collect world-space positions and orientations for every live Eye organ.
    let mut eyes = [EyeSensor {
        x: org.x,
        y: org.y,
        dx: ch,
        dy: sh,
    }; MAX_EXPRESSED_CELLS];
    let mut eye_n = 0usize;
    if has_eyes {
        for (ci, c) in org.body.cells.iter().enumerate() {
            if c.cell_type == CellType::Eye && org.is_cell_alive(ci) && eye_n < MAX_EXPRESSED_CELLS
            {
                let (ex, ey, _, e_ang) = org.world_cells.get(ci).copied().unwrap_or((
                    org.x,
                    org.y,
                    c.radius,
                    org.heading + c.local_angle,
                ));
                eyes[eye_n] = EyeSensor {
                    x: ex,
                    y: ey,
                    dx: e_ang.cos(),
                    dy: e_ang.sin(),
                };
                eye_n += 1;
            }
        }
    }

    // 1. Sense nutrients (visual Eye cones with rock occlusion + short-range chemical + Eulerian plume).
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
        let ux = dx / d;
        let uy = dy / d;

        let vis_w = if eye_n > 0 {
            best_eye_visibility(&eyes, eye_n, nut.x, nut.y, habitat)
        } else {
            0.0
        };
        let visible = vis_w > 0.0;
        let tactile = d2 <= blind_sq;
        if !visible && !tactile {
            continue;
        }

        let lx = ux * ch + uy * sh; // +1 = ahead, -1 = behind
        let ly = -ux * sh + uy * ch; // +1 = starboard/right, -1 = port/left
        let prox = if visible {
            (1.0 - d / range).powi(2) * 1.45 * vis_w
        } else {
            (1.0 - d / BLIND_SENSE_RANGE).powi(2) * 0.42
        };
        if ly >= 0.0 {
            nut_right += prox * ly;
        } else {
            nut_left += prox * (-ly);
        }
        if lx > 0.0 {
            nut_fwd += prox * lx;
        }
    }

    // Blend diffusing Eulerian food plume gradient into food channels so organisms can
    // chemotax smoothly around basalt rocks toward distant blooms and vents.
    let (fgx, fgy, fval) = habitat.sample_food_plume(org.x, org.y);
    let plume_food_lr = -fgx * sh + fgy * ch;
    let plume_food_fwd = (fgx * ch + fgy * sh).max(0.0);
    let s0_food_lr = (((nut_right - nut_left) / (nut_right + nut_left + 0.35))
        + (plume_food_lr * 2.2).tanh() * 0.45)
        .clamp(-1.0, 1.0);
    let s1_food_fwd = (nut_fwd * 0.85 + fval * 0.35 + plume_food_fwd * 1.2).tanh();

    // 2. Sense other organisms split cleanly into Prey L-R, Threat L-R, and Kin density.
    // Mass & jaw threat classification is restricted strictly to visual Eye sightings!
    let mut prey_left = 0.0f32;
    let mut prey_right = 0.0f32;
    let mut threat_left = 0.0f32;
    let mut threat_right = 0.0f32;
    let mut kin_sum = 0.0f32;
    let mut canopy_occ = 0.0f32;
    for other in proxies {
        if other.id == org.id {
            continue;
        }
        // Accumulate mild vertical inter-organism canopy shading from phototrophs above.
        if other.photo_count > 0 && other.y < org.y - 4.0 {
            let dy_above = org.y - other.y;
            if dy_above < 240.0 {
                let dx_abs = (other.x - org.x).abs();
                let horiz_span = other.bounding_radius + org.body.bounding_radius + 26.0;
                if dx_abs < horiz_span {
                    let horiz_w = 1.0 - dx_abs / horiz_span;
                    let depth_w = 1.0 - dy_above / 240.0;
                    canopy_occ +=
                        other.photo_count as f32 * horiz_w * (0.45 + 0.55 * depth_w) * 0.08;
                }
            }
        }
        let dx = other.x - org.x;
        let dy = other.y - org.y;
        let d2 = dx * dx + dy * dy;
        if d2 > range_sq || d2 < 1e-4 {
            continue;
        }
        let d = d2.sqrt();
        let ux = dx / d;
        let uy = dy / d;

        let vis_w = if eye_n > 0 {
            // Handicap principle: bright bioluminescent courtship displays erode cryptic camouflage.
            let motion_break = (other.speed / 2.8).clamp(0.0, 1.0) * 0.65;
            let other_light = other.sunlight.clamp(0.0, 1.0);
            let shade_bonus = 1.0 + (1.0 - other_light) * 0.30;
            let display_reveal = other.display_trait.clamp(0.0, 1.0) * 0.45;
            let eff_camo = (other.camouflage * (1.0 - motion_break) * shade_bonus - display_reveal)
                .clamp(0.0, 0.82);
            let vis_range = range * (1.0 - eff_camo * 0.62);
            if d <= vis_range {
                best_eye_visibility(&eyes, eye_n, other.x, other.y, habitat)
                    * (1.0 - eff_camo * 0.52)
            } else {
                0.0
            }
        } else {
            0.0
        };
        let visible = vis_w > 0.0;
        let tactile = d2 <= blind_sq;
        if !visible && !tactile {
            continue;
        }

        let ly = -ux * sh + uy * ch;
        let prox = if visible {
            (1.0 - d / range).powi(2) * 1.35 * vis_w
        } else {
            (1.0 - d / BLIND_SENSE_RANGE).powi(2) * 0.38
        };

        if other.clade_id == org.clade_id {
            kin_sum += prox;
            continue;
        }

        // Only sighted Eye cones can resolve predator jaw/mass class; blind contact feels weak cue.
        let is_threat = visible && other.has_jaw && other.mass >= org.body.total_mass * 0.85;
        if is_threat {
            if ly >= 0.0 {
                threat_right += prox * ly;
            } else {
                threat_left += prox * (-ly);
            }
        } else if ly >= 0.0 {
            prey_right += prox * ly;
        } else {
            prey_left += prox * (-ly);
        }
    }
    let s2_prey_lr = ((prey_right - prey_left) / (prey_right + prey_left + 0.30)).clamp(-1.0, 1.0);
    let s3_threat_lr =
        ((threat_right - threat_left) / (threat_right + threat_left + 0.25)).clamp(-1.0, 1.0);
    let s4_kin = (kin_sum * 0.65).tanh();

    // 3. Sense basalt rocks & basin boundaries (S5: smooth obstacle L-R cue).
    let obs_range = (range * 0.62).clamp(42.0, 130.0);
    let mut obs_lr = 0.0f32;
    for rock in &habitat.rocks {
        let dx = rock.x - org.x;
        let dy = rock.y - org.y;
        let dist_tot = (dx * dx + dy * dy).sqrt();
        let d = dist_tot - rock.radius;
        if d < obs_range && d > -rock.radius {
            let inv_d = 1.0 / dist_tot.max(1.0);
            let lx = (dx * ch + dy * sh) * inv_d;
            let ly = (-dx * sh + dy * ch) * inv_d;
            if lx > -0.15 {
                let prox = (1.0 - d.max(0.0) / obs_range).powi(2);
                obs_lr += smooth_side_cue(ly, org.id) * prox;
            }
        }
    }
    let half = habitat.world_size * 0.5;
    let wall_probe = 58.0;
    let px_f = org.x + ch * wall_probe;
    let py_f = org.y + sh * wall_probe;
    if px_f.abs() > half - 26.0 || py_f.abs() > half - 26.0 {
        let to_center_y = org.x * sh - org.y * ch;
        let dir = smooth_side_cue(to_center_y / half.max(1.0), org.id);
        obs_lr -= dir * 0.65;
    }
    let s5_obs_lr = obs_lr.clamp(-1.0, 1.0);

    // 4. Local sunlight irradiance (with vertical canopy shading), internal energy state, and lysis alarm plume gradient.
    let canopy_shade = (1.0 - canopy_occ).clamp(0.45, 1.0);
    let local_light = (habitat.sunlight_at(org.x, org.y, flow_phase) * solar_scale * canopy_shade)
        .clamp(0.0, 1.5);
    let s6_light = local_light.clamp(0.0, 1.0);
    let s7_energy = ((org.energy / org.body.max_energy.max(1.0)) * 2.0 - 1.0).clamp(-1.0, 1.0);
    let (agx, agy, _) = habitat.sample_alarm_plume(org.x, org.y);
    let s8_plume_lr = ((-agx * sh + agy * ch) * 3.0).tanh();

    let senses: [f32; NUM_INPUTS] = [
        s0_food_lr,
        s1_food_fwd,
        s2_prey_lr,
        s3_threat_lr,
        s4_kin,
        s5_obs_lr,
        s6_light,
        s7_energy,
        s8_plume_lr,
        0.0, // populated with sin(cpg_phase) inside BrainState::step
    ];

    // 5. Step the organism's CTRNN brain.
    let mut next_brain = org.brain.clone();
    let outputs = next_brain.step(&org.genome.brain, senses);
    let thrust_cmd = outputs[0];
    let turn_cmd = outputs[1];
    let burst_cmd = outputs[2];

    // 6. Translate motor commands into real physical forces & torques from actual Flagellum cells.
    let mut local_fx = 0.0f32;
    let mut local_fy = 0.0f32;
    let mut torque = 0.0f32;
    let mut swim_burn = 0.0f32;
    let burst_mul = 1.0 + burst_cmd * 0.80;

    if org.body.flagellum_count == 0 {
        local_fx += thrust_cmd * 0.04;
        torque += turn_cmd * 0.08;
        swim_burn += 0.008 * thrust_cmd;
    } else {
        for c in &org.body.cells {
            if c.cell_type != CellType::Flagellum {
                continue;
            }
            let size_pow = (c.radius / 3.8).clamp(0.65, 1.75);
            let diff = match c.side {
                -1 => (1.0 + turn_cmd * 0.80).clamp(0.10, 1.85),
                1 => (1.0 - turn_cmd * 0.80).clamp(0.10, 1.85),
                _ => 1.0,
            };
            let undulate = 0.82 + 0.18 * (next_brain.cpg_phase + c.phase).sin();
            let drive = thrust_cmd * diff * burst_mul * undulate;

            let push_x = -c.local_angle.cos();
            let push_y = -c.local_angle.sin();
            let mag = 0.54 * size_pow * drive;
            let fx_c = push_x * mag;
            let fy_c = push_y * mag;

            local_fx += fx_c;
            local_fy += fy_c;
            torque += (c.lx * fy_c - c.ly * fx_c) * 0.56;
            if c.side == 0 {
                torque += turn_cmd * size_pow * 1.25 * (0.35 + 0.65 * thrust_cmd);
            }
            swim_burn += (0.015 * drive + 0.026 * drive * drive) * size_pow;
        }
    }

    let fx = local_fx * ch - local_fy * sh;
    let fy = local_fx * sh + local_fy * ch;

    // 7. Real energy budget: photosynthesis (aligned exponent with Photo upkeep + self-shading
    // and cryptic chromatophore light penalty) plus dissolved osmosis minus resting, trait, and swim upkeep.
    let crowding_shade = (1.0 - pop_density * 0.44).clamp(0.35, 1.0);
    let camo = org.genome.camouflage.clamp(0.0, 1.0);
    let tox = org.genome.toxin.clamp(0.0, 1.0);
    let res = org.genome.toxin_resist.clamp(0.0, 1.0);
    let camo_photo_mul = 1.0 - camo * 0.28;
    let mut photo_gain = 0.0f32;
    for (ci, c) in org.body.cells.iter().enumerate() {
        if c.cell_type == CellType::Photo {
            let (cx, cy, _, _) = org.world_cells[ci];
            let cell_light = (habitat.sunlight_at(cx, cy, flow_phase) * solar_scale * canopy_shade)
                .clamp(0.0, 1.6);
            let area = (c.radius / 4.0).powf(1.12);
            photo_gain += 0.56 * area * c.exposure * cell_light * crowding_shade * camo_photo_mul;
        }
    }
    let osmosis = 0.015 * crowding_shade * config.nutrients.clamp(0.2, 2.0);
    // Coevolutionary & life-history maintenance costs + aposematism-vs-crypsis cross-term.
    let imm = org.genome.immunity.clamp(0.0, 1.0);
    let life_extra = (org.genome.lifespan_gene - 1.0).max(0.0);
    let disp = org.genome.display_trait.clamp(0.0, 1.0);
    let agg = org.genome.aggression.clamp(0.0, 1.0);
    let sym = org.genome.symbiosis.clamp(0.0, 1.0);
    let trait_upkeep = tox * (0.026 + 0.012 * tox)
        + res * (0.020 + 0.008 * res)
        + camo * (0.022 + 0.010 * camo)
        + (tox * camo) * 0.030
        + imm * imm * 0.018
        + life_extra * 0.010
        + disp * disp * 0.014 * (0.25 + 0.75 * org.mating_display)
        + agg * agg * 0.010 * org.territory_intensity
        + sym * sym * 0.004;
    let malaise_mul = 1.0 - org.infection.clamp(0.0, 1.0) * 0.16;
    let upkeep = (org.body.base_upkeep + trait_upkeep + swim_burn) * config.metabolism;
    let energy_delta = photo_gain + osmosis - upkeep;

    ParallelEval {
        next_brain,
        fx: fx * malaise_mul,
        fy: fy * malaise_mul,
        torque,
        energy_delta,
        photo_gain,
    }
}
