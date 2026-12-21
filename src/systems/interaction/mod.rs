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
            energy_max: ctx.energy_max,
            new_pos: &ctx.new_pos,
            size: ctx.size,
            genes: ctx.genes,
            clade_id: ctx.clade_id,
            nearby_entities: ctx.nearby_entities,
            cache: ctx.cache,
            config: ctx.config,
        });
        ctx.eaten_entity = eaten;
    }
}

pub struct InteractionParams<'a> {
    pub new_energy: &'a mut f32,
    pub energy_max: f32,
    pub new_pos: &'a Position,
    pub size: &'a Size,
    pub genes: &'a Genes,
    pub clade_id: u32,
    pub nearby_entities: &'a [NeighborId],
    pub cache: &'a NeighborCache,
    pub config: &'a SimulationConfig,
}

impl InteractionSystem {
    pub fn handle_interactions(&self, params: InteractionParams) -> Option<Entity> {
        let InteractionParams {
            new_energy,
            energy_max,
            new_pos,
            size,
            genes,
            clade_id,
            nearby_entities,
            cache,
            config,
        } = params;
        // Prefer the highest-preference edible prey in strike reach so kin-sparing
        // predators pick rival lineages over relatives when both are in range.
        let mut best: Option<(NeighborId, f32)> = None;
        for &id in nearby_entities {
            if self.can_interact_with_entity(id, new_pos, size, genes, clade_id, cache, config) {
                let pref = cache
                    .genes
                    .get(id as usize)
                    .map(|g| genes.get_predation_preference(g))
                    .unwrap_or(0.0);
                if best.map(|(_, bp)| pref > bp).unwrap_or(true) {
                    best = Some((id, pref));
                }
            }
        }
        if let Some((id, _)) = best {
            self.process_interaction(id, new_energy, energy_max, size, genes, cache);
            return cache.entities.get(id as usize).copied(); // Eat one entity per frame
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn can_interact_with_entity(
        &self,
        id: NeighborId,
        new_pos: &Position,
        size: &Size,
        genes: &Genes,
        clade_id: u32,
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
        if n_energy <= 0.0 {
            return false;
        }
        // Kin sparing: strong gene-preference predators avoid cannibalizing own clade
        // unless starving.
        if cache.clade_id.get(idx).copied() == Some(clade_id)
            && genes.behavior.gene_preference_strength > 0.45
        {
            return false;
        }
        let dx = nx - new_pos.x;
        let dy = ny - new_pos.y;
        let distance = (dx * dx + dy * dy).sqrt();
        if distance < (size.radius + config.physics.interaction_radius_offset) {
            return genes.can_eat(n_genes, &Size { radius: n_radius }, size);
        }
        false
    }

    fn process_interaction(
        &self,
        id: NeighborId,
        new_energy: &mut f32,
        energy_max: f32,
        size: &Size,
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
        let energy_gained =
            genes.get_energy_gain(n_energy, &Size { radius: n_radius }, size, n_genes);
        *new_energy = (*new_energy + energy_gained - 0.5).min(energy_max);
    }
}

#[cfg(test)]
mod tests;
