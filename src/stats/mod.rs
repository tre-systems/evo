use crate::components::{Energy, Position};
use crate::genes::Genes;
use hecs::World;
use serde::Serialize;

/// Population-level summary metrics logged periodically and printed by the
/// headless CLI runner.
#[derive(Debug, Clone, Serialize)]
pub struct SimulationStats {
    pub total_entities: usize,
    pub average_metrics: EntityMetrics,
    pub population_density: f32,
    pub world_center_drift: (f32, f32),
}

/// Average metrics across all entities.
#[derive(Debug, Clone, Default, Serialize)]
pub struct EntityMetrics {
    pub average_energy: f32,
    pub average_speed: f32,
    pub average_size: f32,
    pub average_reproduction_rate: f32,
    pub average_sense_radius: f32,
    pub average_energy_efficiency: f32,
}

impl SimulationStats {
    pub fn from_world(world: &World, max_population: f32, entity_scale: f32) -> Self {
        let total_entities = world.len() as usize;
        let population_density = total_entities as f32 / (max_population * entity_scale);

        if total_entities == 0 {
            return Self {
                total_entities: 0,
                average_metrics: EntityMetrics::default(),
                population_density,
                world_center_drift: (0.0, 0.0),
            };
        }

        let mut energy_sum = 0.0f32;
        let mut speed_sum = 0.0f32;
        let mut sense_sum = 0.0f32;
        let mut efficiency_sum = 0.0f32;
        let mut repro_sum = 0.0f32;
        let mut size_sum = 0.0f32;
        let mut pos_x_sum = 0.0f32;
        let mut pos_y_sum = 0.0f32;

        for (pos, energy, genes) in world.query::<(&Position, &Energy, &Genes)>().iter() {
            pos_x_sum += pos.x;
            pos_y_sum += pos.y;
            energy_sum += energy.current;
            speed_sum += genes.speed();
            sense_sum += genes.sense_radius();
            efficiency_sum += genes.energy_efficiency();
            repro_sum += genes.reproduction_rate();
            size_sum += genes.size_factor();
        }

        let inv = 1.0 / total_entities as f32;
        Self {
            total_entities,
            average_metrics: EntityMetrics {
                average_energy: energy_sum * inv,
                average_speed: speed_sum * inv,
                average_size: size_sum * inv,
                average_reproduction_rate: repro_sum * inv,
                average_sense_radius: sense_sum * inv,
                average_energy_efficiency: efficiency_sum * inv,
            },
            population_density,
            world_center_drift: (pos_x_sum * inv, pos_y_sum * inv),
        }
    }

    /// Format detailed metrics for console/headless output.
    pub fn format_detailed(&self, step: u32) -> String {
        format!(
            "Step {}: Total={}, Density={:.3}, AvgEnergy={:.1}, AvgSpeed={:.2}, AvgSense={:.1}, AvgEfficiency={:.2}, AvgRepro={:.3}, AvgSize={:.2}, Drift=({:.1}, {:.1})",
            step,
            self.total_entities,
            self.population_density,
            self.average_metrics.average_energy,
            self.average_metrics.average_speed,
            self.average_metrics.average_sense_radius,
            self.average_metrics.average_energy_efficiency,
            self.average_metrics.average_reproduction_rate,
            self.average_metrics.average_size,
            self.world_center_drift.0,
            self.world_center_drift.1,
        )
    }
}

#[cfg(test)]
mod tests;
