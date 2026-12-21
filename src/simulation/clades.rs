//! Phylogenetic clade tracking and rolling evolutionary telemetry (for the live
//! Muller plot, trait-drift sparklines, and organism inspector).
//!
//! All branching decisions are deterministic functions of `(seed, step, entity_id)`
//! and genomic divergence from each clade's founder genome.

use crate::components::{Energy, LifeHistory, Position};
use crate::genes::Genes;
use hecs::World;
use rand::Rng;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};

/// Maximum historical snapshots kept for the live Muller plot and trait curves.
const MAX_HISTORY: usize = 160;
/// Live population threshold at which a newly branched clade counts as
/// "established" (used to trigger subtle audio speciation cues).
const ESTABLISHED_POP: u32 = 22;

#[derive(Clone, Debug)]
pub struct CladeInfo {
    pub id: u32,
    pub parent_clade: u32,
    pub founder_hue: f32,
    pub born_step: u32,
    pub founder_gen: u32,
    pub founder_genes: Genes,
    pub peak_pop: u32,
    pub established: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct CladeShare {
    pub id: u32,
    pub parent: u32,
    pub hue: f32,
    pub count: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct EvolutionSnapshot {
    pub step: u32,
    pub pop: u32,
    pub mean_gen: f32,
    pub max_gen: u32,
    pub active_clades: u32,
    pub mean_speed: f32,
    pub mean_size: f32,
    pub mean_sense: f32,
    pub mean_diet: f32,
    pub mean_armor: f32,
    pub mean_invest: f32,
    pub herb_frac: f32,
    pub omni_frac: f32,
    pub carn_frac: f32,
    pub left_speed: f32,
    pub right_speed: f32,
    pub left_size: f32,
    pub right_size: f32,
    pub clades: Vec<CladeShare>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BaselineTraits {
    pub speed: f32,
    pub size: f32,
    pub sense: f32,
    pub diet: f32,
    pub armor: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct EvolutionHistoryPayload {
    pub baseline: BaselineTraits,
    pub snapshots: Vec<EvolutionSnapshot>,
}

/// Deterministic registry of all clades founded during a run plus rolling
/// Muller-plot and trait-drift telemetry.
pub struct CladeRegistry {
    next_id: u32,
    clades: HashMap<u32, CladeInfo>,
    history: VecDeque<EvolutionSnapshot>,
    baseline: BaselineTraits,
    baseline_set: bool,
    /// True if at least one newly branched clade crossed `ESTABLISHED_POP`
    /// since the last audio poll.
    recent_speciation_hue: Option<f32>,
    /// Live headcount per clade from the latest snapshot / tick count.
    live_counts: HashMap<u32, u32>,
}

impl Default for CladeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl CladeRegistry {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            clades: HashMap::new(),
            history: VecDeque::with_capacity(MAX_HISTORY),
            baseline: BaselineTraits {
                speed: 2.3,
                size: 1.15,
                sense: 68.0,
                diet: 0.30,
                armor: 0.25,
            },
            baseline_set: false,
            recent_speciation_hue: None,
            live_counts: HashMap::new(),
        }
    }

    /// Register a founding (Gen 0) or invader clade and return its assigned ID.
    pub fn register_founder(
        &mut self,
        founder_genes: Genes,
        born_step: u32,
        founder_gen: u32,
        parent_clade: u32,
    ) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let founder_hue = founder_genes.appearance.hue.rem_euclid(1.0);
        self.clades.insert(
            id,
            CladeInfo {
                id,
                parent_clade,
                founder_hue,
                born_step,
                founder_gen,
                founder_genes,
                peak_pop: 1,
                established: parent_clade == 0,
            },
        );
        id
    }

    /// Decide whether a mutated child has diverged far enough from its clade's
    /// founder genome (or experienced a rare macro-mutation) to branch off a
    /// distinct new phylogenetic clade with a fresh colour.
    ///
    /// Returns `(clade_id, did_speciate)`.
    pub fn maybe_branch(
        &mut self,
        parent_clade_id: u32,
        child_genes: &mut Genes,
        step: u32,
        generation: u32,
        mutation_scale: f32,
        rng: &mut impl Rng,
    ) -> (u32, bool) {
        let eco_dist = self
            .clades
            .get(&parent_clade_id)
            .map(|c| c.founder_genes.ecological_distance(child_genes))
            .unwrap_or(0.0);

        // Speciate either by genuine accumulated ecological divergence from the
        // clade founder, or by a rare macro-mutation event (boosted during a
        // Mutagen Pulse shock).
        let macro_prob = (0.016 * mutation_scale).clamp(0.006, 0.10);
        let diverged = eco_dist > 0.14;
        let macro_mut = rng.random::<f32>() < macro_prob;
        if !diverged && !macro_mut {
            return (parent_clade_id, false);
        }

        // If triggered by macro-mutation, nudge a couple of ecological traits so
        // the new clade genuinely tests a fresh phenotype instead of just recolouring.
        if macro_mut && !diverged {
            let axis = rng.random_range(0..4);
            match axis {
                0 => {
                    child_genes.energy.diet =
                        (child_genes.energy.diet + rng.random_range(-0.28..0.32)).clamp(0.0, 1.0);
                }
                1 => {
                    child_genes.movement.speed =
                        (child_genes.movement.speed + rng.random_range(-1.1..1.2)).clamp(0.25, 6.5);
                }
                2 => {
                    child_genes.energy.size_factor = (child_genes.energy.size_factor
                        + rng.random_range(-0.45..0.55))
                    .clamp(0.25, 3.2);
                }
                _ => {
                    child_genes.energy.armor =
                        (child_genes.energy.armor + rng.random_range(-0.30..0.38)).clamp(0.0, 1.0);
                }
            }
            child_genes.behavior.movement_style.style = Genes::derive_movement_style(
                child_genes.energy.diet,
                child_genes.behavior.social_tendency,
                child_genes.energy.armor,
                child_genes.movement.speed,
            );
        }

        // Shift the new branch's hue cleanly away from its parent (0.14..0.38
        // around the wheel) so it is unmistakable both on canvas and in the Muller plot.
        let sign = if rng.random::<bool>() { 1.0 } else { -1.0 };
        let shift = sign * rng.random_range(0.14..0.36);
        let new_hue = (child_genes.appearance.hue + shift).rem_euclid(1.0);
        child_genes.appearance.hue = new_hue;
        child_genes.appearance.saturation = child_genes.appearance.saturation.max(0.72);

        let new_id = self.register_founder(child_genes.clone(), step, generation, parent_clade_id);
        (new_id, true)
    }

    pub fn get(&self, id: u32) -> Option<&CladeInfo> {
        self.clades.get(&id)
    }

    pub fn baseline(&self) -> &BaselineTraits {
        &self.baseline
    }

    pub fn live_count(&self, clade_id: u32) -> u32 {
        self.live_counts.get(&clade_id).copied().unwrap_or(0)
    }

    /// Consume the most recent speciation chime hue (if a new clade just
    /// crossed `ESTABLISHED_POP`), returning `None` if none occurred.
    pub fn take_speciation_hue(&mut self) -> Option<f32> {
        self.recent_speciation_hue.take()
    }

    /// Sample the current world into a rolling `EvolutionSnapshot` (for the
    /// Muller plot, trait drift sparklines, and live clade shares).
    pub fn record_snapshot(&mut self, world: &World, step: u32) {
        let mut counts: HashMap<u32, u32> = HashMap::new();
        let mut pop = 0u32;
        let mut gen_sum = 0u64;
        let mut max_gen = 0u32;
        let mut speed_sum = 0.0f32;
        let mut size_sum = 0.0f32;
        let mut sense_sum = 0.0f32;
        let mut diet_sum = 0.0f32;
        let mut armor_sum = 0.0f32;
        let mut invest_sum = 0.0f32;
        let mut herb = 0u32;
        let mut omni = 0u32;
        let mut carn = 0u32;
        let mut left_n = 0u32;
        let mut right_n = 0u32;
        let mut left_speed = 0.0f32;
        let mut right_speed = 0.0f32;
        let mut left_size = 0.0f32;
        let mut right_size = 0.0f32;

        for (pos, energy, genes, life) in world
            .query::<(&Position, &Energy, &Genes, &LifeHistory)>()
            .iter()
        {
            if energy.current <= 0.0 {
                continue;
            }
            pop += 1;
            *counts.entry(life.clade_id).or_insert(0) += 1;
            gen_sum += life.generation as u64;
            max_gen = max_gen.max(life.generation);
            speed_sum += genes.speed();
            size_sum += genes.size_factor();
            sense_sum += genes.sense_radius();
            diet_sum += genes.diet();
            armor_sum += genes.armor();
            invest_sum += genes.offspring_investment();

            if genes.diet() < 0.36 {
                herb += 1;
            } else if genes.diet() < 0.64 {
                omni += 1;
            } else {
                carn += 1;
            }

            if pos.x < 0.0 {
                left_n += 1;
                left_speed += genes.speed();
                left_size += genes.size_factor();
            } else {
                right_n += 1;
                right_speed += genes.speed();
                right_size += genes.size_factor();
            }
        }

        if pop == 0 {
            self.live_counts.clear();
            return;
        }

        let inv = 1.0 / pop as f32;
        let mean_speed = speed_sum * inv;
        let mean_size = size_sum * inv;
        let mean_sense = sense_sum * inv;
        let mean_diet = diet_sum * inv;
        let mean_armor = armor_sum * inv;

        if !self.baseline_set {
            self.baseline = BaselineTraits {
                speed: mean_speed.max(0.1),
                size: mean_size.max(0.1),
                sense: mean_sense.max(1.0),
                diet: mean_diet,
                armor: mean_armor,
            };
            self.baseline_set = true;
        }

        // Update peak populations and detect newly established clades.
        for (&cid, &cnt) in &counts {
            if let Some(info) = self.clades.get_mut(&cid) {
                if cnt > info.peak_pop {
                    info.peak_pop = cnt;
                }
                if !info.established && cnt >= ESTABLISHED_POP {
                    info.established = true;
                    self.recent_speciation_hue = Some(info.founder_hue);
                }
            }
        }

        // Rank clades by live population (deterministic tie-break by id).
        let mut ranked: Vec<(u32, u32)> = counts.iter().map(|(&id, &c)| (id, c)).collect();
        ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let active_clades = ranked
            .iter()
            .filter(|&&(_, c)| c >= 5 || (c as f32 * inv) >= 0.015)
            .count() as u32;

        let mut clades = Vec::with_capacity(10);
        let mut shown_pop = 0u32;
        for &(cid, cnt) in ranked.iter().take(9) {
            let (hue, parent) = self
                .clades
                .get(&cid)
                .map(|c| (c.founder_hue, c.parent_clade))
                .unwrap_or((0.5, 0));
            clades.push(CladeShare {
                id: cid,
                parent,
                hue,
                count: cnt,
            });
            shown_pop += cnt;
        }
        if pop > shown_pop {
            clades.push(CladeShare {
                id: 0,
                parent: 0,
                hue: -1.0, // sentinel for "other minor clades"
                count: pop - shown_pop,
            });
        }

        self.live_counts = counts;

        // Prune long-extinct non-established clades to keep memory strictly bounded.
        if self.clades.len() > 240 {
            let live = &self.live_counts;
            self.clades
                .retain(|id, info| live.contains_key(id) || info.established);
        }

        let snap = EvolutionSnapshot {
            step,
            pop,
            mean_gen: gen_sum as f32 * inv,
            max_gen,
            active_clades: active_clades.max(1),
            mean_speed,
            mean_size,
            mean_sense,
            mean_diet,
            mean_armor,
            mean_invest: invest_sum * inv,
            herb_frac: herb as f32 * inv,
            omni_frac: omni as f32 * inv,
            carn_frac: carn as f32 * inv,
            left_speed: if left_n > 0 {
                left_speed / left_n as f32
            } else {
                mean_speed
            },
            right_speed: if right_n > 0 {
                right_speed / right_n as f32
            } else {
                mean_speed
            },
            left_size: if left_n > 0 {
                left_size / left_n as f32
            } else {
                mean_size
            },
            right_size: if right_n > 0 {
                right_size / right_n as f32
            } else {
                mean_size
            },
            clades,
        };

        if self.history.len() >= MAX_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(snap);
    }

    pub fn history_payload(&self) -> EvolutionHistoryPayload {
        EvolutionHistoryPayload {
            baseline: self.baseline.clone(),
            snapshots: self.history.iter().cloned().collect(),
        }
    }

    pub fn latest(&self) -> Option<&EvolutionSnapshot> {
        self.history.back()
    }
}
