use serde::{Deserialize, Serialize};

/// Scientific habitat environment presets. Each habitat establishes distinct
/// physical selection pressures (sunlight irradiance, rock obstacles, thermal
/// mineral vents, and currents) that drive divergent body plans and brains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HabitatMode {
    /// Sunlit upper shallows over a rocky basalt reef with hydrothermal vents
    /// below — naturally separates sunlit photosynthesizers, agile reef
    /// grazers, sighted hunters, and benthic scavengers.
    #[default]
    TidalPool,
    /// Bright sunlit left shallows separated by a central rock barrier channel
    /// from a dark, mineral-rich abyssal right basin — textbook allopatric
    /// divergence from a single ancestral lineage.
    AbyssalGradient,
    /// Open swirling pelagic ocean with drifting plankton blooms and zero rock
    /// barriers — pure hydrodynamic speed, turning, and predator-prey pursuit.
    OpenPelagic,
    /// Pure de novo evolution from a single primitive 2-cell ancestor in a
    /// gentle sunlit basin so you can watch complexity emerge from scratch.
    PrimordialSoup,
}

impl HabitatMode {
    pub fn as_u32(self) -> u32 {
        match self {
            HabitatMode::TidalPool => 0,
            HabitatMode::AbyssalGradient => 1,
            HabitatMode::OpenPelagic => 2,
            HabitatMode::PrimordialSoup => 3,
        }
    }

    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => HabitatMode::AbyssalGradient,
            2 => HabitatMode::OpenPelagic,
            3 => HabitatMode::PrimordialSoup,
            _ => HabitatMode::TidalPool,
        }
    }
}

/// Top-level simulation parameters for the Evo-Devo artificial life engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationConfig {
    /// Maximum live multi-cell organisms in the dish.
    pub max_population: usize,
    /// Initial founding organism count.
    pub initial_organisms: usize,
    /// Minimum rescue floor below which gentle oceanic inflow seeds protocells.
    pub rescue_floor: usize,
    /// Solar irradiance intensity scaling photosynthesis (`0.0..2.5`).
    pub sunlight: f32,
    /// Nutrient influx rate for plankton / hydrothermal vents (`0.0..2.5`).
    pub nutrients: f32,
    /// Global mutation rate multiplier (`0.2..3.0`).
    pub mutation_scale: f32,
    /// Global metabolic upkeep multiplier (`0.4..2.0`).
    pub metabolism: f32,
    /// Jaw predation bite efficiency multiplier (`0.2..2.5`).
    pub predation: f32,
    /// Passive ocean current drift strength (`0.0..2.0`).
    pub current_strength: f32,
    /// Physical habitat terrain & selection layout.
    pub habitat: HabitatMode,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            max_population: 120,
            initial_organisms: 50,
            rescue_floor: 18,
            sunlight: 1.0,
            nutrients: 1.0,
            mutation_scale: 1.0,
            metabolism: 1.0,
            predation: 1.0,
            current_strength: 0.75,
            habitat: HabitatMode::TidalPool,
        }
    }
}

impl SimulationConfig {
    /// Curated default shipped to the web frontend: microscope-scale tidal reef
    /// with 55–140 crisp multi-cell organisms evolving from primitive ancestors.
    pub fn browser_default() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests;
