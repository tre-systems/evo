use crate::components::{Position, Size};
use crate::config::SimulationConfig;
use crate::genes::Genes;
use crate::systems::{NeighborCache, NeighborId};
use hecs::Entity;

pub struct InteractionSystem;

impl crate::systems::System for InteractionSystem {
    fn run(&self, ctx: &mut crate::systems::EntityContext) {
        let eaten = self.handle_interactions(InteractionParams {
            new_energy: &mut ctx.new_energy,
            new_pos: &ctx.new_pos,
            size: ctx.size,
            genes: ctx.genes,
            nearby_entities: ctx.nearby_entities,
            cache: ctx.cache,
            config: ctx.config,
        });
        ctx.eaten_entity = eaten;
    }
}

pub struct InteractionParams<'a> {
    pub new_energy: &'a mut f32,
    pub new_pos: &'a Position,
    pub size: &'a Size,
    pub genes: &'a Genes,
    pub nearby_entities: &'a [NeighborId],
    pub cache: &'a NeighborCache,
    pub config: &'a SimulationConfig,
}

impl InteractionSystem {
    pub fn handle_interactions(&self, params: InteractionParams) -> Option<Entity> {
        let InteractionParams {
            new_energy,
            new_pos,
            size,
            genes,
            nearby_entities,
            cache,
            config,
        } = params;
        for &id in nearby_entities {
            if self.can_interact_with_entity(id, new_pos, size, genes, cache, config) {
                self.process_interaction(id, new_energy, genes, cache);
                return cache.entities.get(id as usize).copied(); // Eat one entity per frame
            }
        }
        None
    }

    fn can_interact_with_entity(
        &self,
        id: NeighborId,
        new_pos: &Position,
        size: &Size,
        genes: &Genes,
        cache: &NeighborCache,
        config: &SimulationConfig,
    ) -> bool {
        let idx = id as usize;
        let (Some(&n_energy), Some(&nx), Some(&ny), Some(&n_radius), Some(n_genes)) = (
            cache.energy_current.get(idx),
            cache.pos_x.get(idx),
            cache.pos_y.get(idx),
            cache.size_radius.get(idx),
            cache.genes.get(idx),
        ) else {
            return false;
        };
        if n_energy > 0.0 {
            let dx = nx - new_pos.x;
            let dy = ny - new_pos.y;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance < (size.radius + config.physics.interaction_radius_offset) {
                return genes.can_eat(n_genes, &Size { radius: n_radius }, size);
            }
        }
        false
    }

    fn process_interaction(
        &self,
        id: NeighborId,
        new_energy: &mut f32,
        genes: &Genes,
        cache: &NeighborCache,
    ) {
        let idx = id as usize;
        let (Some(&n_energy), Some(&n_radius), Some(n_genes)) = (
            cache.energy_current.get(idx),
            cache.size_radius.get(idx),
            cache.genes.get(idx),
        ) else {
            return;
        };
        let energy_gained = genes.get_energy_gain(
            n_energy,
            &Size { radius: n_radius },
            &Size { radius: 1.0 },
            n_genes,
        );
        *new_energy = (*new_energy + energy_gained - 0.5).min(genes.energy_efficiency() * 100.0);
    }
}

#[cfg(test)]
mod tests;
