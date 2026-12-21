mod forces;
mod neighbors;

use crate::components::{Position, Size, Velocity};
use crate::config::SimulationConfig;
use crate::genes::Genes;
use crate::simulation::FastRng;
use crate::systems::NeighborId;
pub use forces::ocean_current;
use forces::{
    advect_by_ocean_current, apply_edge_repulsion, apply_flocking_forces, apply_food_seeking,
    apply_movement_cost, apply_predator_evasion, apply_primary_steering, apply_solitary_avoidance,
    cap_velocity,
};
use neighbors::accumulate_neighbors;

/// Movement system - handles entity movement and boundary constraints.
pub struct MovementSystem;

impl crate::systems::System for MovementSystem {
    fn run(&self, ctx: &mut crate::systems::EntityContext) {
        self.update_movement(MovementUpdateParams {
            genes: ctx.genes,
            size: ctx.size,
            clade_id: ctx.clade_id,
            new_pos: &mut ctx.new_pos,
            new_velocity: &mut ctx.new_velocity,
            new_energy: &mut ctx.new_energy,
            pos: ctx.pos,
            nearby_entities: ctx.nearby_entities,
            cache: ctx.cache,
            particle_matrix: ctx.particle_matrix,
            food_field: ctx.food_field,
            config: ctx.config,
            world_size: ctx.world_size,
            flow_phase: ctx.flow_phase,
            rng: &mut ctx.rng,
        });
        self.handle_boundaries(
            &mut ctx.new_pos,
            &mut ctx.new_velocity,
            ctx.world_size,
            ctx.config,
        );
    }
}

pub struct MovementUpdateParams<'a> {
    pub genes: &'a Genes,
    pub size: &'a Size,
    pub clade_id: u32,
    pub new_pos: &'a mut Position,
    pub new_velocity: &'a mut Velocity,
    pub new_energy: &'a mut f32,
    pub pos: &'a Position,
    pub nearby_entities: &'a [NeighborId],
    pub cache: &'a crate::systems::NeighborCache,
    pub particle_matrix: &'a [[f32; 6]; 6],
    pub food_field: &'a crate::simulation::food::FoodField,
    pub config: &'a SimulationConfig,
    pub world_size: f32,
    pub flow_phase: f32,
    pub rng: &'a mut FastRng,
}

impl MovementSystem {
    pub fn update_movement(&self, params: MovementUpdateParams) {
        let MovementUpdateParams {
            genes,
            size,
            clade_id,
            new_pos,
            new_velocity,
            new_energy,
            pos,
            nearby_entities,
            cache,
            particle_matrix,
            food_field,
            config,
            world_size,
            flow_phase,
            rng,
        } = params;

        let acc = accumulate_neighbors(
            genes,
            size,
            pos,
            clade_id,
            nearby_entities,
            cache,
            particle_matrix,
        );

        apply_primary_steering(pos, &acc, genes, new_velocity, config, rng);
        apply_flocking_forces(pos, &acc, genes, new_velocity);
        apply_solitary_avoidance(&acc, genes, new_velocity);
        apply_predator_evasion(&acc, genes, new_velocity);

        new_velocity.x += acc.particle_force_x * config.physics.particle_force_scale;
        new_velocity.y += acc.particle_force_y * config.physics.particle_force_scale;

        apply_food_seeking(pos, &acc, new_velocity, genes, food_field, config);

        new_velocity.x *= config.physics.particle_friction;
        new_velocity.y *= config.physics.particle_friction;

        apply_edge_repulsion(pos, new_velocity, config, world_size);
        cap_velocity(new_velocity, config);

        new_pos.x += new_velocity.x;
        new_pos.y += new_velocity.y;
        advect_by_ocean_current(new_pos, world_size, flow_phase, config.biome);
        validate_position(new_pos);
        apply_movement_cost(new_velocity, new_energy, genes, config);
    }

    pub fn handle_boundaries(
        &self,
        pos: &mut Position,
        velocity: &mut Velocity,
        world_size: f32,
        config: &SimulationConfig,
    ) {
        let half_world = world_size / 2.0;

        if pos.x <= -half_world + config.physics.boundary_margin {
            pos.x = -half_world + config.physics.boundary_margin;
            velocity.x = velocity.x.abs() * config.physics.velocity_bounce_factor;
        } else if pos.x >= half_world - config.physics.boundary_margin {
            pos.x = half_world - config.physics.boundary_margin;
            velocity.x = -velocity.x.abs() * config.physics.velocity_bounce_factor;
        }

        if pos.y <= -half_world + config.physics.boundary_margin {
            pos.y = -half_world + config.physics.boundary_margin;
            velocity.y = velocity.y.abs() * config.physics.velocity_bounce_factor;
        } else if pos.y >= half_world - config.physics.boundary_margin {
            pos.y = half_world - config.physics.boundary_margin;
            velocity.y = -velocity.y.abs() * config.physics.velocity_bounce_factor;
        }
    }
}

fn validate_position(new_pos: &mut Position) {
    if new_pos.x.is_nan() || new_pos.x.is_infinite() {
        new_pos.x = 0.0;
    }
    if new_pos.y.is_nan() || new_pos.y.is_infinite() {
        new_pos.y = 0.0;
    }
}

#[cfg(test)]
mod tests;
