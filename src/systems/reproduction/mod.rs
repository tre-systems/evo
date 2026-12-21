use crate::components::{LifeHistory, Position};
use crate::config::SimulationConfig;
use crate::genes::Genes;
use rand::Rng;

/// Reproduction system - handles asexual mitotic division, r/K offspring
/// investment, local crowding, and bounded density mortality.
pub struct ReproductionSystem;

impl super::System for ReproductionSystem {
    fn run(&self, ctx: &mut super::EntityContext) {
        let local_crowding = (ctx.nearby_entities.len() as f32 / 20.0).min(1.0);
        let same_hue_fraction = self.same_hue_fraction(ctx);
        let hue_pressure = same_hue_fraction * ctx.config.reproduction.hue_crowding_factor;
        let effective_crowding = (local_crowding * (1.0 + hue_pressure)).min(1.0);
        ctx.should_reproduce = self.check_reproduction(
            ctx.new_energy,
            ctx.energy_max,
            ctx.genes,
            effective_crowding,
            ctx.config,
            &mut ctx.rng,
        );

        // Gentle crowding-pressure mortality valve with extinction floor so
        // real selection (starvation, predation, senescence) does the heavy lifting.
        if self.check_death(
            ctx.crowding_pressure,
            ctx.population_density,
            ctx.config,
            &mut ctx.rng,
        ) {
            ctx.new_energy = 0.0;
        }
        if ctx.should_reproduce {
            // Real r/K cost: investing more energy into each baby costs the parent
            // proportionally more energy (preventing free-lunch giant babies).
            let keep = (1.0 - ctx.genes.offspring_investment() * 0.82).clamp(0.35, 0.84);
            ctx.new_energy *= keep.min(ctx.config.reproduction.reproduction_energy_cost.max(0.45));
        }
    }
}

impl ReproductionSystem {
    fn same_hue_fraction(&self, ctx: &super::EntityContext) -> f32 {
        if ctx.nearby_entities.is_empty() {
            return 0.0;
        }
        let h = ctx.genes.appearance.hue;
        let mut same = 0usize;
        for &id in ctx.nearby_entities {
            if let Some(n_genes) = ctx.cache.genes.get(id as usize) {
                let mut d = (n_genes.appearance.hue - h).abs();
                d = d.min(1.0 - d);
                if d < 1.0 / 12.0 {
                    same += 1;
                }
            }
        }
        same as f32 / ctx.nearby_entities.len() as f32
    }

    pub fn check_reproduction(
        &self,
        energy: f32,
        max_energy: f32,
        genes: &Genes,
        crowding: f32,
        config: &SimulationConfig,
        rng: &mut impl Rng,
    ) -> bool {
        let crowding_factor = (1.0 - crowding * config.reproduction.population_density_factor)
            .max(config.reproduction.min_reproduction_chance);
        // r-strategists (low offspring_investment) divide faster; K-strategists
        // need slightly higher reserves and divide slower with stronger babies.
        let k_bias = (genes.offspring_investment() - 0.35).max(0.0);
        let threshold =
            (config.reproduction.reproduction_energy_threshold + k_bias * 0.25).clamp(0.15, 0.92);
        let pace = (1.18 - genes.offspring_investment() * 0.65).clamp(0.55, 1.15);
        let reproduction_chance = genes.reproduction_rate() * crowding_factor * pace;

        energy > max_energy * threshold && rng.random::<f32>() < reproduction_chance
    }

    /// Spawn a mutated daughter directly adjacent to the parent so mitotic
    /// division visibly splits two lookalike cells apart.
    #[allow(clippy::too_many_arguments)]
    pub fn create_offspring_with_life(
        &self,
        parent_genes: &Genes,
        parent_pos: &Position,
        parent_radius: f32,
        child_genes: Genes,
        life: LifeHistory,
        config: &SimulationConfig,
        rng: &mut impl Rng,
    ) -> crate::systems::CreatureBundle {
        let child_max_energy = child_genes.max_energy_capacity();
        let investment = parent_genes.offspring_investment();
        let child_energy = (child_max_energy * (0.24 + investment * 0.62)).min(child_max_energy);

        // Spawn right beside the parent (capped to child_spawn_radius) for clean
        // visible fission separation instead of teleporting far away.
        let max_r = config.reproduction.child_spawn_radius.max(2.0);
        let min_r = (parent_radius * 1.15).min(max_r * 0.65);
        let dist = rng.random_range(min_r..=(parent_radius * 2.1).clamp(min_r + 0.5, max_r));
        let angle = rng.random_range(0.0..std::f32::consts::TAU);
        let dx = angle.cos() * dist;
        let dy = angle.sin() * dist;

        crate::systems::creature_bundle_with_life(
            Position {
                x: parent_pos.x + dx,
                y: parent_pos.y + dy,
            },
            child_energy,
            child_max_energy,
            child_genes,
            config.physics.max_entity_radius,
            config.physics.min_entity_radius,
            life,
        )
    }

    /// Backward-compatible offspring helper used by unit tests.
    pub fn create_offspring(
        &self,
        parent_genes: &Genes,
        _parent_energy_max: f32,
        parent_pos: &Position,
        config: &SimulationConfig,
        rng: &mut impl Rng,
    ) -> crate::systems::CreatureBundle {
        let child_genes = parent_genes.mutate(rng);
        let life = LifeHistory {
            clade_id: 1,
            generation: 1,
            age: 0,
            max_age: child_genes.expected_lifespan(),
            offspring_count: 0,
            kills: 0,
            birth_age: 0,
            parent_x: parent_pos.x,
            parent_y: parent_pos.y,
            mutant_birth: false,
        };
        self.create_offspring_with_life(
            parent_genes,
            parent_pos,
            4.0,
            child_genes,
            life,
            config,
            rng,
        )
    }

    /// Density-dependent death gated smoothly to zero below `death_floor_density`.
    pub fn check_death(
        &self,
        pressure: f32,
        live_density: f32,
        config: &SimulationConfig,
        rng: &mut impl Rng,
    ) -> bool {
        let floor = config.reproduction.death_floor_density;
        let band = floor.max(0.001);
        let gate = ((live_density - floor) / band).clamp(0.0, 1.0);
        let gate = gate * gate * (3.0 - 2.0 * gate);
        let death_chance = pressure * config.reproduction.death_chance_factor * gate;
        rng.random::<f32>() < death_chance
    }
}

#[cfg(test)]
mod tests;
