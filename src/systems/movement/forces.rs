use super::neighbors::NeighborAccumulators;
use crate::components::{MovementType, Position, Velocity};
use crate::config::{BiomeMode, SimulationConfig};
use crate::genes::Genes;
use crate::simulation::food::FoodField;
use crate::simulation::FastRng;
use rand::Rng;

pub(super) fn apply_primary_steering(
    pos: &Position,
    acc: &NeighborAccumulators,
    genes: &Genes,
    new_velocity: &mut Velocity,
    config: &SimulationConfig,
    rng: &mut FastRng,
) {
    if acc.found_target {
        move_towards_target(pos, acc.target_x, acc.target_y, genes, new_velocity);
    } else if matches!(genes.behavior.movement_style.style, MovementType::Grazing) {
        apply_grazing_behavior(genes, new_velocity, config, rng);
    } else {
        move_randomly(genes, new_velocity, config, rng);
    }
}

pub(super) fn apply_flocking_forces(
    pos: &Position,
    acc: &NeighborAccumulators,
    genes: &Genes,
    new_velocity: &mut Velocity,
) {
    let is_social = matches!(genes.behavior.movement_style.style, MovementType::Flocking)
        || genes.behavior.social_tendency > 0.62;
    if !is_social || acc.flock_count <= 0 {
        return;
    }
    let flock_strength = genes.behavior.movement_style.flocking_strength
        * (0.4 + 0.6 * genes.behavior.social_tendency);
    let count = acc.flock_count as f32;

    if genes.behavior.movement_style.cohesion_strength > 0.0 {
        let center_x = acc.flock_center_x / count;
        let center_y = acc.flock_center_y / count;
        let coh_x =
            (center_x - pos.x) * genes.behavior.movement_style.cohesion_strength * flock_strength;
        let coh_y =
            (center_y - pos.y) * genes.behavior.movement_style.cohesion_strength * flock_strength;
        new_velocity.x += coh_x * 0.085;
        new_velocity.y += coh_y * 0.085;
    }

    if genes.behavior.movement_style.alignment_strength > 0.0 {
        let vel_x = acc.flock_velocity_x / count;
        let vel_y = acc.flock_velocity_y / count;
        let align_x = vel_x * genes.behavior.movement_style.alignment_strength * flock_strength;
        let align_y = vel_y * genes.behavior.movement_style.alignment_strength * flock_strength;
        new_velocity.x += align_x * 0.11;
        new_velocity.y += align_y * 0.11;
    }

    let sep_strength = flock_strength * 0.22;
    new_velocity.x += acc.separation_x * sep_strength;
    new_velocity.y += acc.separation_y * sep_strength;
}

pub(super) fn apply_solitary_avoidance(
    acc: &NeighborAccumulators,
    genes: &Genes,
    new_velocity: &mut Velocity,
) {
    if matches!(genes.behavior.movement_style.style, MovementType::Solitary) {
        let avoid_strength = (1.0 - genes.behavior.social_tendency).max(0.25) * 0.26;
        new_velocity.x += acc.avoidance_x * avoid_strength;
        new_velocity.y += acc.avoidance_y * avoid_strength;
    }
}

/// Dart away from nearby predators that can eat this creature, creating
/// bait-ball splits, scatter waves, and dramatic chases.
pub(super) fn apply_predator_evasion(
    acc: &NeighborAccumulators,
    genes: &Genes,
    new_velocity: &mut Velocity,
) {
    let mag_sq = acc.flee_x * acc.flee_x + acc.flee_y * acc.flee_y;
    if mag_sq <= 1e-6 {
        return;
    }
    let mag = mag_sq.sqrt();
    let flee_speed = genes.effective_speed() * 0.30 * mag.min(1.25);
    new_velocity.x += (acc.flee_x / mag) * flee_speed;
    new_velocity.y += (acc.flee_y / mag) * flee_speed;
}

/// Divergence-free 2D curl-noise ocean current (zero net drift, sweeping eddies).
/// Pure function of `(x, y, world_size, flow_phase)` so every tick is deterministic.
pub fn ocean_current(x: f32, y: f32, world_size: f32, flow_phase: f32) -> (f32, f32) {
    let inv = std::f32::consts::TAU / world_size.max(1.0);
    let nx = x * inv;
    let ny = y * inv;
    let p1 = flow_phase;
    let p2 = flow_phase * 0.73 + 1.3;
    let p3 = flow_phase * 0.51 + 2.7;
    let u = -((nx + p1).sin() * (ny - p2).sin()) - 0.45 * (2.0 * nx - ny + p3).cos();
    let v = -((nx + p1).cos() * (ny - p2).cos()) - 0.90 * (2.0 * nx - ny + p3).cos();
    (u, v)
}

/// Passively advect position along the ocean-current eddies. In SplitReef,
/// the open pelagic right half has noticeably stronger currents than the calm
/// left coral lagoon.
pub(super) fn advect_by_ocean_current(
    pos: &mut Position,
    world_size: f32,
    flow_phase: f32,
    biome: BiomeMode,
) {
    let base_drift = match biome {
        BiomeMode::SplitReef => {
            let pelagic = ((pos.x / (world_size * 0.12)) * 0.5 + 0.5).clamp(0.0, 1.0);
            0.09 + pelagic * 0.20
        }
        BiomeMode::ThermalVents => 0.16,
        BiomeMode::Reef => 0.14,
    };
    let (u, v) = ocean_current(pos.x, pos.y, world_size, flow_phase);
    pos.x += u * base_drift;
    pos.y += v * base_drift;
}

/// Nudge velocity up the local food gradient so herbivores and omnivores seek
/// nutrient clouds, while roaming carnivores patrol rich feeding grounds when
/// no prey is immediately in sight.
pub(super) fn apply_food_seeking(
    pos: &Position,
    acc: &NeighborAccumulators,
    new_velocity: &mut Velocity,
    genes: &Genes,
    food_field: &FoodField,
    config: &SimulationConfig,
) {
    if acc.found_target && genes.diet() >= 0.45 {
        return;
    }
    let diet_drive = (1.15 - genes.diet() * 0.92).clamp(0.18, 1.0);
    let appetite = (0.45 + genes.energy.gain_rate * 0.14).min(1.0);
    let strength = config.food.seek_strength * diet_drive * appetite;
    if strength <= 0.0 {
        return;
    }

    let h = genes.sense_radius().clamp(20.0, 130.0);
    let gx =
        food_field.patch_gain_at(pos.x + h, pos.y) - food_field.patch_gain_at(pos.x - h, pos.y);
    let gy =
        food_field.patch_gain_at(pos.x, pos.y + h) - food_field.patch_gain_at(pos.x, pos.y - h);
    let mag = (gx * gx + gy * gy).sqrt();
    if mag > 1e-6 {
        new_velocity.x += (gx / mag) * strength;
        new_velocity.y += (gy / mag) * strength;
    }
}

fn apply_grazing_behavior(
    genes: &Genes,
    new_velocity: &mut Velocity,
    config: &SimulationConfig,
    rng: &mut FastRng,
) {
    let grazing_speed = genes.effective_speed() * 0.52;
    let speed_variation = rng.random_range(0.8..1.2);
    let angle = smooth_wander_angle(new_velocity, 0.45, rng);

    steer_velocity(
        new_velocity,
        angle.cos() * grazing_speed * speed_variation,
        angle.sin() * grazing_speed * speed_variation,
        0.16,
    );
    cap_velocity(new_velocity, config);
}

fn move_towards_target(
    pos: &Position,
    target_x: f32,
    target_y: f32,
    genes: &Genes,
    new_velocity: &mut Velocity,
) {
    let dx = target_x - pos.x;
    let dy = target_y - pos.y;
    let distance = (dx * dx + dy * dy).sqrt();
    if distance > 0.0 {
        let spd = genes.effective_speed();
        steer_velocity(
            new_velocity,
            (dx / distance) * spd,
            (dy / distance) * spd,
            0.34,
        );
    }
}

fn move_randomly(
    genes: &Genes,
    new_velocity: &mut Velocity,
    config: &SimulationConfig,
    rng: &mut FastRng,
) {
    let speed_variation = rng.random_range(0.7..1.05);
    let speed = genes.effective_speed() * speed_variation;
    let angle = smooth_wander_angle(new_velocity, 0.62, rng);
    steer_velocity(new_velocity, angle.cos() * speed, angle.sin() * speed, 0.16);
    cap_velocity(new_velocity, config);
}

fn smooth_wander_angle(velocity: &Velocity, max_turn: f32, rng: &mut FastRng) -> f32 {
    if velocity.x * velocity.x + velocity.y * velocity.y > 0.01 {
        velocity.y.atan2(velocity.x) + rng.random_range(-max_turn..max_turn)
    } else {
        rng.random_range(0.0..std::f32::consts::TAU)
    }
}

fn steer_velocity(velocity: &mut Velocity, target_x: f32, target_y: f32, responsiveness: f32) {
    let keep = 1.0 - responsiveness;
    velocity.x = velocity.x * keep + target_x * responsiveness;
    velocity.y = velocity.y * keep + target_y * responsiveness;
}

pub(super) fn apply_edge_repulsion(
    pos: &Position,
    velocity: &mut Velocity,
    config: &SimulationConfig,
    world_size: f32,
) {
    let half_world = world_size / 2.0;
    let margin = (half_world * 0.36).max(1.0);
    let strength = config.physics.edge_repulsion_strength * 10.0;

    let dist_x = half_world - pos.x.abs();
    if dist_x < margin {
        let f = (margin - dist_x) / margin;
        velocity.x -= pos.x.signum() * strength * f * f;
    }
    let dist_y = half_world - pos.y.abs();
    if dist_y < margin {
        let f = (margin - dist_y) / margin;
        velocity.y -= pos.y.signum() * strength * f * f;
    }
}

/// Clamp speed (the velocity *magnitude*) to `max_velocity`, preserving direction.
pub(super) fn cap_velocity(velocity: &mut Velocity, config: &SimulationConfig) {
    let max = config.physics.max_velocity;
    let speed_sq = velocity.x * velocity.x + velocity.y * velocity.y;
    if speed_sq > max * max {
        let scale = max / speed_sq.sqrt();
        velocity.x *= scale;
        velocity.y *= scale;
    }
}

/// Real hydrodynamic quadratic drag cost: cruising is affordable while
/// high-speed sprinting (`v > 3`) burns energy steeply, heavy armor adds extra
/// drag, and efficiency only partially cushions the burn.
pub(super) fn apply_movement_cost(
    new_velocity: &Velocity,
    new_energy: &mut f32,
    genes: &Genes,
    config: &SimulationConfig,
) {
    let v = (new_velocity.x * new_velocity.x + new_velocity.y * new_velocity.y).sqrt();
    let eff_div = 0.72 + 0.28 * genes.energy_efficiency();
    let armor_drag = 1.0 + genes.armor() * 0.28;
    let sprint_drag = (v - 3.0).max(0.0).powi(2) * 0.42;
    let drag_cost =
        (v + 0.14 * v * v + sprint_drag) * config.energy.movement_energy_cost * 0.65 * armor_drag;
    *new_energy -= drag_cost / eff_div;
}
