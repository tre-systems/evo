use crate::components::Size;
use crate::config::{BiomeMode, SimulationConfig};
use crate::genes::Genes;

/// Energy system - handles grazing, real Darwinian upkeep costs, biome stress,
/// and senescence.
pub struct EnergySystem;

impl super::System for EnergySystem {
    fn run(&self, ctx: &mut super::EntityContext) {
        let mut local_gain = ctx.food_field.gain_at(ctx.new_pos.x, ctx.new_pos.y)
            * (1.0 - ctx.population_density * 0.88).max(0.08)
            * ctx.famine_scale;

        // Continuous diet trade-off: herbivores digest algae/plankton at up to
        // 100% efficiency, whereas apex carnivores digest very little plant food
        // and must rely on hunting prey.
        let graze_eff = ctx.genes.grazing_efficiency();
        let thrift_intake = 1.0 - 0.08 * (ctx.genes.energy_efficiency() - 1.4).max(0.0);
        local_gain *= graze_eff * thrift_intake.max(0.75);

        ctx.grazed = local_gain;
        ctx.new_energy = (ctx.new_energy + local_gain).min(ctx.energy_max);

        // Environmental thermal / biome pressure in contrasting habitats:
        // In SplitReef, the cold pelagic right half (x > 0) drains small,
        // low-reserve bodies harder, selecting for larger, wider-sensing swimmers.
        let biome_stress = match ctx.config.biome {
            BiomeMode::SplitReef => {
                let pelagic =
                    ((ctx.new_pos.x / (ctx.world_size * 0.12)) * 0.5 + 0.5).clamp(0.0, 1.0);
                // Small bodies lose heat faster in cold pelagic water.
                pelagic * (0.28 / (0.45 + 0.55 * ctx.genes.size_factor()))
            }
            BiomeMode::ThermalVents => {
                // Outer cold abyss slightly penalizes thin bodies away from vents.
                let dist = (ctx.new_pos.x * ctx.new_pos.x + ctx.new_pos.y * ctx.new_pos.y).sqrt();
                let outer = (dist / (ctx.world_size * 0.42)).clamp(0.0, 1.0);
                outer * 0.14
            }
            BiomeMode::Reef => 0.0,
        };

        // Senescence: once past biological lifespan, metabolic maintenance
        // climbs gently so older generations turn over cleanly to descendants.
        let senescence = if ctx.age > ctx.max_age {
            let overtime = (ctx.age - ctx.max_age) as f32 / 140.0;
            0.35 + overtime * 0.75
        } else {
            0.0
        };

        self.apply_metabolism(
            &mut ctx.new_energy,
            ctx.size,
            ctx.genes,
            ctx.config,
            biome_stress + senescence,
        );
    }
}

impl EnergySystem {
    /// Real coupled Darwinian upkeep:
    /// - Resting metabolism (`loss_rate`) tempered by `efficiency` (diminishing returns)
    /// - Super-linear body-size maintenance (`r^1.30`)
    /// - Neural upkeep for wide `sense_radius`
    /// - Carapace maintenance for `armor`
    /// - Carnivore hunting metabolism (`diet`) + optional biome/senescence stress
    fn apply_metabolism(
        &self,
        new_energy: &mut f32,
        size: &Size,
        genes: &Genes,
        config: &SimulationConfig,
        extra_stress: f32,
    ) {
        let eff_div = 0.72 + 0.28 * genes.energy_efficiency();
        let norm_r = size.radius.max(0.5) / 4.5;
        let size_energy_cost =
            norm_r.powf(1.38) * 4.5 * config.energy.size_energy_cost_factor * 0.48;
        // Dedicated carnivores evolve slightly leaner ambush resting metabolism
        // while herbivores continuously digest lower-density algae.
        let hunter_lean = 1.0 - (genes.diet() - 0.55).max(0.0) * 0.22;
        let resting_loss = genes.energy_loss_rate() * 0.54 * hunter_lean;
        let sense_cost = (genes.sense_radius() / 100.0) * 0.09;
        let armor_cost = genes.armor() * 0.11;
        let predator_tax = (genes.diet() - 0.5).max(0.0) * config.energy.predator_upkeep;

        let upkeep = (resting_loss + size_energy_cost + predator_tax) / eff_div
            + sense_cost
            + armor_cost
            + extra_stress;
        *new_energy -= upkeep;
    }

    /// Direct primary-production + metabolism step, used by unit tests.
    #[cfg(test)]
    pub fn update_energy(
        &self,
        new_energy: &mut f32,
        size: &Size,
        genes: &Genes,
        config: &SimulationConfig,
        population_density: f32,
    ) {
        *new_energy += config.energy.ambient_energy_gain
            * (1.0 - population_density).max(0.0)
            * genes.grazing_efficiency();
        self.apply_metabolism(new_energy, size, genes, config, 0.0);
    }

    pub fn calculate_new_size(&self, energy: f32, genes: &Genes, config: &SimulationConfig) -> f32 {
        super::derive_radius(
            energy,
            genes.size_factor(),
            config.physics.min_entity_radius,
            config.physics.max_entity_radius,
        )
    }
}

#[cfg(test)]
mod tests;
