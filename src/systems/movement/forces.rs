use super::neighbors::NeighborAccumulators;
use crate::components::{MovementType, Position, Velocity};
use crate::config::SimulationConfig;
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
    if !matches!(genes.behavior.movement_style.style, MovementType::Flocking)
        || acc.flock_count <= 0
    {
        return;
    }
    let flock_strength = genes.behavior.movement_style.flocking_strength;
    let count = acc.flock_count as f32;

    if genes.behavior.movement_style.cohesion_strength > 0.0 {
        let center_x = acc.flock_center_x / count;
        let center_y = acc.flock_center_y / count;
        let coh_x =
            (center_x - pos.x) * genes.behavior.movement_style.cohesion_strength * flock_strength;
        let coh_y =
            (center_y - pos.y) * genes.behavior.movement_style.cohesion_strength * flock_strength;
        new_velocity.x += coh_x * 0.1;
        new_velocity.y += coh_y * 0.1;
    }

    if genes.behavior.movement_style.alignment_strength > 0.0 {
        let vel_x = acc.flock_velocity_x / count;
        let vel_y = acc.flock_velocity_y / count;
        let align_x = vel_x * genes.behavior.movement_style.alignment_strength * flock_strength;
        let align_y = vel_y * genes.behavior.movement_style.alignment_strength * flock_strength;
        new_velocity.x += align_x * 0.1;
        new_velocity.y += align_y * 0.1;
    }

    let sep_strength = flock_strength * 0.2;
    new_velocity.x += acc.separation_x * sep_strength;
    new_velocity.y += acc.separation_y * sep_strength;
}

pub(super) fn apply_solitary_avoidance(
    acc: &NeighborAccumulators,
    genes: &Genes,
    new_velocity: &mut Velocity,
) {
    if matches!(genes.behavior.movement_style.style, MovementType::Solitary) {
        let avoid_strength = genes.behavior.social_tendency * 0.3;
        new_velocity.x += acc.avoidance_x * avoid_strength;
        new_velocity.y += acc.avoidance_y * avoid_strength;
    }
}

/// Nudge velocity up the local food gradient so creatures flow toward and
/// gather at the drifting patches.
pub(super) fn apply_food_seeking(
    pos: &Position,
    new_velocity: &mut Velocity,
    genes: &Genes,
    food_field: &FoodField,
    config: &SimulationConfig,
) {
    let style_factor = match genes.behavior.movement_style.style {
        MovementType::Grazing => 1.0,
        MovementType::Flocking => 0.7,
        MovementType::Random => 0.7,
        MovementType::Solitary => 0.6,
        MovementType::Predatory => 0.15,
    };
    let appetite = (0.4 + genes.energy.gain_rate * 0.12).min(1.0);
    let strength = config.food.seek_strength * style_factor * appetite;
    if strength <= 0.0 {
        return;
    }

    let h = genes.sense_radius().clamp(20.0, 120.0);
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
    let grazing_speed = genes.speed() * 0.45;
    let angle = rng.random_range(0.0..std::f32::consts::TAU);
    let speed_variation = rng.random_range(0.8..1.2);

    steer_velocity(
        new_velocity,
        angle.cos() * grazing_speed * speed_variation,
        angle.sin() * grazing_speed * speed_variation,
        0.12,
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
        steer_velocity(
            new_velocity,
            (dx / distance) * genes.speed(),
            (dy / distance) * genes.speed(),
            0.35,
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
    let speed = genes.speed() * speed_variation;
    let (dx, dy) = generate_random_direction(rng);
    steer_velocity(new_velocity, dx * speed, dy * speed, 0.1);
    cap_velocity(new_velocity, config);
}

fn steer_velocity(velocity: &mut Velocity, target_x: f32, target_y: f32, responsiveness: f32) {
    let keep = 1.0 - responsiveness;
    velocity.x = velocity.x * keep + target_x * responsiveness;
    velocity.y = velocity.y * keep + target_y * responsiveness;
}

fn generate_random_direction(rng: &mut FastRng) -> (f32, f32) {
    loop {
        let dx = rng.random_range(-1.0f32..1.0);
        let dy = rng.random_range(-1.0f32..1.0);
        let length_sq = dx * dx + dy * dy;
        if length_sq <= 1.0 && length_sq > 0.0 {
            let length = length_sq.sqrt();
            return (dx / length, dy / length);
        }
    }
}

pub(super) fn apply_edge_repulsion(
    pos: &Position,
    velocity: &mut Velocity,
    config: &SimulationConfig,
    world_size: f32,
) {
    let half_world = world_size / 2.0;
    let margin = (half_world * 0.4).max(1.0);
    let strength = config.physics.edge_repulsion_strength * 12.0;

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

pub(super) fn apply_movement_cost(
    new_velocity: &Velocity,
    new_energy: &mut f32,
    genes: &Genes,
    config: &SimulationConfig,
) {
    let movement_distance =
        (new_velocity.x * new_velocity.x + new_velocity.y * new_velocity.y).sqrt();
    *new_energy -=
        movement_distance * config.energy.movement_energy_cost / genes.energy_efficiency();
}
