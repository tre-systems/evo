use crate::components::{Color, MovementStyle, MovementType};
use rand::prelude::*;
use serde::{Deserialize, Serialize};

fn default_diet() -> f32 {
    0.25
}
fn default_armor() -> f32 {
    0.2
}
fn default_offspring_investment() -> f32 {
    0.4
}

// Grouped gene structures for better organization
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MovementGenes {
    pub speed: f32,
    pub sense_radius: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EnergyGenes {
    pub efficiency: f32,
    pub loss_rate: f32,
    pub gain_rate: f32,
    pub size_factor: f32,
    /// Continuous trophic axis: `0.0` = pure herbivore/grazer, `0.5` = omnivore,
    /// `1.0` = apex carnivore. Governs grazing efficiency, predation viability,
    /// hunting drive, and head/fin anatomy.
    #[serde(default = "default_diet")]
    pub diet: f32,
    /// Defensive carapace / crystalline spines (`0.0..=1.0`). Raises effective
    /// size against predators at the cost of extra drag and upkeep.
    #[serde(default = "default_armor")]
    pub armor: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReproductionGenes {
    pub rate: f32,
    pub mutation_rate: f32,
    /// r- vs. K-strategy energy share invested into each offspring (`0.22..=0.68`).
    /// Low values breed fast with tiny fragile babies; high values breed slower
    /// with large, resilient offspring.
    #[serde(default = "default_offspring_investment")]
    pub offspring_investment: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppearanceGenes {
    pub hue: f32,
    pub saturation: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BehaviorGenes {
    pub movement_style: MovementStyle,
    pub gene_preference_strength: f32, // How strongly to prefer genetically distant prey (0..1)
    pub social_tendency: f32,          // Tendency to school/flock vs solitary (0..1)
}

// Main genes structure that groups related traits
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Genes {
    pub movement: MovementGenes,
    pub energy: EnergyGenes,
    pub reproduction: ReproductionGenes,
    pub appearance: AppearanceGenes,
    pub behavior: BehaviorGenes,
}

/// Circular distance on the `[0, 1)` hue wheel, normalised to `[0, 1]` where
/// `0.0` is identical and `1.0` is opposite (`0.5` turns apart).
#[inline]
pub fn circular_hue_distance(a: f32, b: f32) -> f32 {
    let d = (a.rem_euclid(1.0) - b.rem_euclid(1.0)).abs();
    d.min(1.0 - d) * 2.0
}

impl Genes {
    /// Derive a coherent movement style from continuous evolved traits so
    /// behavioural locomotion tracks diet, sociality, and armor without brittle
    /// random enum jumps.
    pub fn derive_movement_style(diet: f32, social: f32, armor: f32, speed: f32) -> MovementType {
        if diet >= 0.62 {
            MovementType::Predatory
        } else if armor >= 0.62 && social < 0.45 {
            MovementType::Solitary
        } else if social >= 0.56 {
            MovementType::Flocking
        } else if diet <= 0.34 && speed < 3.4 {
            MovementType::Grazing
        } else {
            MovementType::Random
        }
    }

    pub fn new_random(rng: &mut impl Rng) -> Self {
        // Start with a healthy prey base (~62% grazers, ~26% omnivores, ~12% hunters)
        // so opening frames teem with life instead of an immediate spawn-pit massacre.
        let r_diet: f32 = rng.random();
        let diet = if r_diet < 0.62 {
            rng.random_range(0.02..0.34)
        } else if r_diet < 0.88 {
            rng.random_range(0.34..0.64)
        } else {
            rng.random_range(0.64..0.95)
        };
        let speed = rng.random_range(0.9..4.4);
        let armor = rng.random_range(0.05..0.82);
        let social = rng.random_range(0.05..0.95);
        let style = Self::derive_movement_style(diet, social, armor, speed);

        Self {
            movement: MovementGenes {
                speed,
                sense_radius: rng.random_range(24.0..130.0),
            },
            energy: EnergyGenes {
                efficiency: rng.random_range(0.75..2.2),
                loss_rate: rng.random_range(0.16..0.82),
                gain_rate: rng.random_range(0.6..3.2),
                size_factor: rng.random_range(0.55..2.0),
                diet,
                armor,
            },
            reproduction: ReproductionGenes {
                rate: rng.random_range(0.015..0.14),
                mutation_rate: rng.random_range(0.03..0.14),
                offspring_investment: rng.random_range(0.26..0.62),
            },
            appearance: AppearanceGenes {
                hue: rng.random_range(0.0..1.0),
                saturation: rng.random_range(0.45..1.0),
            },
            behavior: BehaviorGenes {
                movement_style: MovementStyle {
                    style,
                    flocking_strength: rng.random_range(0.2..1.0),
                    separation_distance: rng.random_range(7.0..24.0),
                    alignment_strength: rng.random_range(0.2..1.0),
                    cohesion_strength: rng.random_range(0.2..1.0),
                },
                gene_preference_strength: rng.random_range(0.35..1.0),
                social_tendency: social,
            },
        }
    }

    /// Build a balanced ancestral founder genome (used by Split Reef so viewers
    /// watch one uniform founding species speciate across two biomes).
    pub fn ancestral_founder(hue: f32, rng: &mut impl Rng) -> Self {
        let jitter = |rng: &mut RngImpl<'_>, base: f32, span: f32| -> f32 {
            base + rng.0.random_range(-span..span)
        };
        struct RngImpl<'a>(&'a mut dyn RngCore);
        let mut wrap = RngImpl(rng);

        let diet = jitter(&mut wrap, 0.24, 0.05).clamp(0.05, 0.45);
        let speed = jitter(&mut wrap, 2.3, 0.25).clamp(0.5, 5.5);
        let armor = jitter(&mut wrap, 0.22, 0.05).clamp(0.0, 1.0);
        let social = jitter(&mut wrap, 0.52, 0.08).clamp(0.0, 1.0);
        let style = Self::derive_movement_style(diet, social, armor, speed);

        Self {
            movement: MovementGenes {
                speed,
                sense_radius: jitter(&mut wrap, 68.0, 8.0).clamp(15.0, 160.0),
            },
            energy: EnergyGenes {
                efficiency: jitter(&mut wrap, 1.35, 0.12).clamp(0.4, 3.0),
                loss_rate: jitter(&mut wrap, 0.48, 0.06).clamp(0.08, 2.0),
                gain_rate: jitter(&mut wrap, 1.8, 0.18).clamp(0.4, 4.0),
                size_factor: jitter(&mut wrap, 1.15, 0.12).clamp(0.3, 2.8),
                diet,
                armor,
            },
            reproduction: ReproductionGenes {
                rate: jitter(&mut wrap, 0.075, 0.01).clamp(0.01, 0.2),
                mutation_rate: jitter(&mut wrap, 0.11, 0.015).clamp(0.02, 0.22),
                offspring_investment: jitter(&mut wrap, 0.40, 0.04).clamp(0.22, 0.68),
            },
            appearance: AppearanceGenes {
                hue: (hue + wrap.0.random_range(-0.012..0.012)).rem_euclid(1.0),
                saturation: 0.85,
            },
            behavior: BehaviorGenes {
                movement_style: MovementStyle {
                    style,
                    flocking_strength: 0.55,
                    separation_distance: 13.0,
                    alignment_strength: 0.55,
                    cohesion_strength: 0.55,
                },
                gene_preference_strength: 0.75,
                social_tendency: social,
            },
        }
    }

    /// Build a fast, large apex predator invader (used by the Predator Wave shock).
    pub fn apex_invader(hue: f32, rng: &mut impl Rng) -> Self {
        let mut g = Self::new_random(rng);
        g.energy.diet = rng.random_range(0.80..0.98);
        g.energy.size_factor = rng.random_range(1.65..2.35);
        g.energy.armor = rng.random_range(0.18..0.42);
        g.energy.efficiency = rng.random_range(1.3..1.9);
        g.energy.loss_rate = rng.random_range(0.25..0.55);
        g.energy.gain_rate = rng.random_range(2.2..3.6);
        g.movement.speed = rng.random_range(3.6..5.2);
        g.movement.sense_radius = rng.random_range(95.0..150.0);
        g.reproduction.rate = rng.random_range(0.05..0.11);
        g.reproduction.offspring_investment = rng.random_range(0.45..0.60);
        g.appearance.hue = (hue + rng.random_range(-0.015..0.015)).rem_euclid(1.0);
        g.appearance.saturation = 0.96;
        g.behavior.gene_preference_strength = 0.92;
        g.behavior.social_tendency = rng.random_range(0.25..0.65);
        g.behavior.movement_style.style = MovementType::Predatory;
        g
    }

    pub fn mutate(&self, rng: &mut impl Rng) -> Self {
        self.mutate_with_scale(rng, 1.0)
    }

    /// Mutate every trait with probability scaled by `mutation_scale` (normally
    /// `1.0`, elevated during a Mutagen Pulse shock). Returns the mutated genes
    /// with circular hue wrapping so lineages never pile up at red.
    pub fn mutate_with_scale(&self, rng: &mut impl Rng, mutation_scale: f32) -> Self {
        let mut new_genes = self.clone();
        let rate = (self.reproduction.mutation_rate * mutation_scale).clamp(0.001, 0.85);
        let step_mult = mutation_scale.sqrt().clamp(1.0, 2.2);

        // Movement mutations
        if rng.random::<f32>() < rate {
            new_genes.movement.speed = (new_genes.movement.speed
                + rng.random_range(-0.36..0.36) * step_mult)
                .clamp(0.25, 6.5);
        }
        if rng.random::<f32>() < rate {
            new_genes.movement.sense_radius = (new_genes.movement.sense_radius
                + rng.random_range(-10.0..10.0) * step_mult)
                .clamp(10.0, 180.0);
        }

        // Energy & trophic mutations
        if rng.random::<f32>() < rate {
            new_genes.energy.efficiency = (new_genes.energy.efficiency
                + rng.random_range(-0.16..0.16) * step_mult)
                .clamp(0.35, 3.2);
        }
        if rng.random::<f32>() < rate {
            new_genes.energy.loss_rate = (new_genes.energy.loss_rate
                + rng.random_range(-0.14..0.14) * step_mult)
                .clamp(0.08, 2.5);
        }
        if rng.random::<f32>() < rate {
            new_genes.energy.gain_rate = (new_genes.energy.gain_rate
                + rng.random_range(-0.24..0.24) * step_mult)
                .clamp(0.2, 4.5);
        }
        if rng.random::<f32>() < rate {
            new_genes.energy.size_factor = (new_genes.energy.size_factor
                + rng.random_range(-0.18..0.18) * step_mult)
                .clamp(0.25, 3.2);
        }
        if rng.random::<f32>() < rate {
            new_genes.energy.diet =
                (new_genes.energy.diet + rng.random_range(-0.12..0.12) * step_mult).clamp(0.0, 1.0);
        }
        if rng.random::<f32>() < rate {
            new_genes.energy.armor = (new_genes.energy.armor
                + rng.random_range(-0.12..0.12) * step_mult)
                .clamp(0.0, 1.0);
        }

        // Reproduction mutations
        if rng.random::<f32>() < rate {
            new_genes.reproduction.rate = (new_genes.reproduction.rate
                + rng.random_range(-0.025..0.025) * step_mult)
                .clamp(0.002, 0.24);
        }
        if rng.random::<f32>() < rate {
            new_genes.reproduction.mutation_rate = (new_genes.reproduction.mutation_rate
                + rng.random_range(-0.02..0.02))
            .clamp(0.01, 0.25);
        }
        if rng.random::<f32>() < rate {
            new_genes.reproduction.offspring_investment =
                (new_genes.reproduction.offspring_investment
                    + rng.random_range(-0.06..0.06) * step_mult)
                    .clamp(0.22, 0.68);
        }

        // Assortative circular hue drift: stays tightly coherent within a clade
        // (new clades assign a fresh branch hue when speciation triggers).
        if rng.random::<f32>() < rate {
            new_genes.appearance.hue =
                (new_genes.appearance.hue + rng.random_range(-0.014..0.014)).rem_euclid(1.0);
        }
        if rng.random::<f32>() < rate {
            new_genes.appearance.saturation =
                (new_genes.appearance.saturation + rng.random_range(-0.08..0.08)).clamp(0.35, 1.0);
        }

        // Behavior mutations
        if rng.random::<f32>() < rate {
            new_genes.behavior.movement_style.flocking_strength =
                (new_genes.behavior.movement_style.flocking_strength + rng.random_range(-0.1..0.1))
                    .clamp(0.0, 1.0);
        }
        if rng.random::<f32>() < rate {
            new_genes.behavior.movement_style.separation_distance =
                (new_genes.behavior.movement_style.separation_distance
                    + rng.random_range(-2.0..2.0))
                .clamp(4.0, 30.0);
        }
        if rng.random::<f32>() < rate {
            new_genes.behavior.movement_style.alignment_strength =
                (new_genes.behavior.movement_style.alignment_strength
                    + rng.random_range(-0.1..0.1))
                .clamp(0.0, 1.0);
        }
        if rng.random::<f32>() < rate {
            new_genes.behavior.movement_style.cohesion_strength =
                (new_genes.behavior.movement_style.cohesion_strength + rng.random_range(-0.1..0.1))
                    .clamp(0.0, 1.0);
        }
        if rng.random::<f32>() < rate {
            new_genes.behavior.gene_preference_strength =
                (new_genes.behavior.gene_preference_strength + rng.random_range(-0.08..0.08))
                    .clamp(0.0, 1.0);
        }
        if rng.random::<f32>() < rate {
            new_genes.behavior.social_tendency = (new_genes.behavior.social_tendency
                + rng.random_range(-0.12..0.12) * step_mult)
                .clamp(0.0, 1.0);
        }

        // Keep movement style continuously aligned with evolved diet/sociality/armor.
        new_genes.behavior.movement_style.style = Self::derive_movement_style(
            new_genes.energy.diet,
            new_genes.behavior.social_tendency,
            new_genes.energy.armor,
            new_genes.movement.speed,
        );

        new_genes
    }

    pub fn get_color(&self) -> Color {
        // Remap saturation into a vivid bioluminescent range.
        let saturation = (0.62 + self.appearance.saturation * 0.38).min(1.0);
        Color::from_hsv(self.appearance.hue, saturation, 1.0)
    }

    /// Effective top swimming speed after real Darwinian trade-offs: heavy armor
    /// adds drag, and extreme thrifty metabolism caps peak burst output slightly.
    pub fn effective_speed(&self) -> f32 {
        let armor_drag = 1.0 - self.energy.armor * 0.30;
        let thrift_cap = 1.0 - 0.10 * (self.energy.efficiency - 1.2).max(0.0);
        (self.movement.speed * armor_drag * thrift_cap.max(0.74)).max(0.2)
    }

    /// Fraction of primary plant/algae production this organism can digest based
    /// on its continuous `diet` gene (`0.0` = 100% grazer, `1.0` = ~17% carnivore).
    pub fn grazing_efficiency(&self) -> f32 {
        (1.05 - self.energy.diet * 0.88).clamp(0.17, 1.0)
    }

    /// Metabolic energy storage capacity scales with genetic `size_factor`:
    /// bigger bodies store larger reserves to weather famines and cross sparse water.
    pub fn max_energy_capacity(&self) -> f32 {
        (58.0 + self.energy.size_factor * 42.0).clamp(65.0, 210.0)
    }

    /// Biological lifespan in ticks: slower, larger, K-selected organisms live
    /// noticeably longer than fast-burning tiny r-strategists.
    pub fn expected_lifespan(&self) -> u32 {
        let base = 760.0
            + self.energy.size_factor * 210.0
            + self.reproduction.offspring_investment * 420.0
            - self.movement.speed * 42.0;
        base.clamp(550.0, 1750.0) as u32
    }

    /// Predation eligibility: requires carnivorous/omnivorous `diet` (`>= 0.36`),
    /// plus real size and speed advantage over the prey's armored defense.
    pub fn can_eat(
        &self,
        other_genes: &Genes,
        other_size: &crate::components::Size,
        self_size: &crate::components::Size,
    ) -> bool {
        if self.energy.diet < 0.36 {
            return false;
        }
        // Prey armor increases effective defensive size against hunters.
        let prey_defense = other_size.radius * (1.0 + other_genes.energy.armor * 0.55);
        let size_advantage = self_size.radius / prey_defense.max(0.1);
        let speed_advantage = self.effective_speed() / other_genes.effective_speed().max(0.1);

        // Dedicated carnivores (diet near 1.0) can ambush unarmored prey near
        // their own size; heavy armor still protects prey.
        let required_size = 1.18 - (self.energy.diet - 0.36) * 0.42;
        size_advantage > required_size && speed_advantage > 0.72
    }

    /// Normalised genetic distance between two genomes (`0.0` = identical, `1.0` = maximally different).
    /// Note: named `calculate_gene_similarity` for backward compatibility; uses circular hue distance.
    pub fn calculate_gene_similarity(&self, other: &Genes) -> f32 {
        let mut total_difference = 0.0;
        let mut total_weights = 0.0;

        // Movement distance
        let speed_diff = (self.movement.speed - other.movement.speed).abs() / 6.5;
        let sense_diff = (self.movement.sense_radius - other.movement.sense_radius).abs() / 180.0;
        total_difference += speed_diff * 0.30 + sense_diff * 0.22;
        total_weights += 0.52;

        // Ecological morphology & energy distance (diet, size, armor weigh heavily!)
        let diet_diff = (self.energy.diet - other.energy.diet).abs();
        let armor_diff = (self.energy.armor - other.energy.armor).abs();
        let size_diff = (self.energy.size_factor - other.energy.size_factor).abs() / 3.0;
        let eff_diff = (self.energy.efficiency - other.energy.efficiency).abs() / 3.0;
        let inv_diff = (self.reproduction.offspring_investment
            - other.reproduction.offspring_investment)
            .abs()
            / 0.46;
        total_difference += diet_diff * 0.42
            + armor_diff * 0.24
            + size_diff * 0.28
            + eff_diff * 0.10
            + inv_diff * 0.14;
        total_weights += 1.18;

        // Circular hue distance (0 = identical, 1 = opposite side of wheel)
        let hue_diff = circular_hue_distance(self.appearance.hue, other.appearance.hue);
        total_difference += hue_diff * 0.35;
        total_weights += 0.35;

        // Social behavior distance
        let social_diff = (self.behavior.social_tendency - other.behavior.social_tendency).abs();
        total_difference += social_diff * 0.20;
        total_weights += 0.20;

        (total_difference / total_weights).clamp(0.0, 1.0)
    }

    /// Ecological trait distance ignoring hue — used to decide when a lineage has
    /// genuinely diverged in body/ecology enough to branch a new phylogenetic clade!
    pub fn ecological_distance(&self, other: &Genes) -> f32 {
        let speed_d = (self.movement.speed - other.movement.speed).abs() / 5.0;
        let sense_d = (self.movement.sense_radius - other.movement.sense_radius).abs() / 140.0;
        let diet_d = (self.energy.diet - other.energy.diet).abs();
        let armor_d = (self.energy.armor - other.energy.armor).abs();
        let size_d = (self.energy.size_factor - other.energy.size_factor).abs() / 2.2;
        let social_d = (self.behavior.social_tendency - other.behavior.social_tendency).abs();
        let invest_d = (self.reproduction.offspring_investment
            - other.reproduction.offspring_investment)
            .abs()
            / 0.46;
        ((diet_d * 1.4
            + speed_d * 1.0
            + size_d * 1.0
            + sense_d * 0.85
            + armor_d * 0.95
            + social_d * 0.65
            + invest_d * 0.55)
            / 6.4)
            .clamp(0.0, 1.0)
    }

    /// Predation preference: **prefers genetically distant prey** (sparing own kin).
    /// Returns a score in `[0.0, 1.0]`.
    pub fn get_predation_preference(&self, other_genes: &Genes) -> f32 {
        let genetic_distance = self.calculate_gene_similarity(other_genes);
        let strength = self.behavior.gene_preference_strength;
        // High distance => high preference; identical kin => near 0 when strength is high.
        let modulated = genetic_distance * strength;
        (modulated + (1.0 - strength) * 0.3).clamp(0.0, 1.0)
    }

    /// Energy gained by eating `other_genes` of size `other_size` and energy `other_energy`.
    /// Carnivores extract substantially more meat energy than casual omnivores.
    pub fn get_energy_gain(
        &self,
        other_energy: f32,
        other_size: &crate::components::Size,
        self_size: &crate::components::Size,
        other_genes: &Genes,
    ) -> f32 {
        let size_ratio = (other_size.radius / self_size.radius.max(0.5)).clamp(0.1, 3.0);
        let meat_efficiency = 0.50 + self.energy.diet * 0.85;
        let tissue_energy = other_energy.max(26.0);
        let base_gain = tissue_energy * (0.40 + self.energy.gain_rate * 0.16) * meat_efficiency;

        // Proportionately larger prey yield richer meals (with diminishing returns).
        let size_bonus = base_gain * (0.80 + size_ratio * 0.52).min(1.55);

        // Non-kin preference bonus.
        let gene_bonus = self.get_predation_preference(other_genes);

        size_bonus * (1.0 + gene_bonus * 0.35)
    }

    // Convenience getters
    pub fn speed(&self) -> f32 {
        self.movement.speed
    }
    pub fn sense_radius(&self) -> f32 {
        self.movement.sense_radius
    }
    pub fn energy_efficiency(&self) -> f32 {
        self.energy.efficiency
    }
    pub fn reproduction_rate(&self) -> f32 {
        self.reproduction.rate
    }
    pub fn size_factor(&self) -> f32 {
        self.energy.size_factor
    }
    pub fn energy_loss_rate(&self) -> f32 {
        self.energy.loss_rate
    }
    pub fn diet(&self) -> f32 {
        self.energy.diet
    }
    pub fn armor(&self) -> f32 {
        self.energy.armor
    }
    pub fn offspring_investment(&self) -> f32 {
        self.reproduction.offspring_investment
    }
}

#[cfg(test)]
mod tests;
