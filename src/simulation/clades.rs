//! Phylogenetic clade registry, rolling evolutionary telemetry, and the
//! Fossil Record (capturing actual miniature multi-cell body plans across
//! generations so viewers can compare Gen 0 ancestors directly against evolved
//! descendants).

use crate::genes::{ExpressedBody, Genome};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::deaths::DeathTally;
use super::history::History;
use super::pedigree::Pedigree;

const MAX_FOSSILS: usize = 6;
const ESTABLISHED_POP: u32 = 6;
/// How far a creature's hue may stray from its lineage's.
const FAMILY_HUE_SPREAD: f32 = 0.02;
/// Hues compared when a new lineage picks its colour.
const HUE_CHOICES: u32 = 36;

/// Minimal geometric description of one cell in a preserved fossil miniature.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FossilCell {
    pub lx: f32,
    pub ly: f32,
    pub r: f32,
    pub cell_type: u8,
    pub angle: f32,
}

/// Snapshot of a dominant evolved body plan captured for the Fossil Strip.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FossilEntry {
    pub generation: u32,
    pub step: u32,
    pub clade_id: u32,
    pub hue: f32,
    pub cell_count: u8,
    pub role: String,
    #[serde(default)]
    pub toxin: f32,
    #[serde(default)]
    pub toxin_resist: f32,
    #[serde(default)]
    pub camouflage: f32,
    pub bounding_radius: f32,
    pub cells: Vec<FossilCell>,
    pub bonds: Vec<(u8, u8)>,
}

/// What a leap ahead did: the largest family now, its founder, and whose families lasted.
#[derive(Debug, Clone, Serialize)]
pub struct JumpSummary {
    /// Creatures alive when the leap began.
    pub elders: u32,
    /// How many of them are alive or have a living descendant.
    pub surviving: u32,
    pub population: u32,
    pub family_size: u32,
    /// The founder that the largest family descends from.
    pub founder: FossilEntry,
    /// The largest family's most typical living member.
    pub typical: FossilEntry,
}

/// Metadata for one phylogenetic clade.
#[derive(Debug, Clone)]
pub struct CladeInfo {
    pub id: u32,
    pub parent_clade: u32,
    pub founder_hue: f32,
    pub born_step: u32,
    pub founder_gen: u32,
    pub founder_genome: Genome,
    pub founder_body: ExpressedBody,
    pub peak_pop: u32,
    pub established: bool,
    pub extinct_counted: bool,
}

/// One clade's headcount in a rolling Muller-plot snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CladeShare {
    pub id: u32,
    pub parent: u32,
    pub hue: f32,
    pub count: u32,
}

/// One time slice of population-wide morphological & behavioral evolution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvolutionSnapshot {
    pub step: u32,
    pub pop: u32,
    pub mean_gen: f32,
    pub max_gen: u32,
    pub active_clades: u32,
    pub mean_cells: f32,
    pub photo_share: f32,
    pub flagellum_share: f32,
    pub eye_share: f32,
    pub jaw_share: f32,
    pub armor_share: f32,
    #[serde(default)]
    pub mean_toxin: f32,
    #[serde(default)]
    pub mean_resist: f32,
    #[serde(default)]
    pub mean_camo: f32,
    #[serde(default)]
    pub mean_immunity: f32,
    #[serde(default)]
    pub mean_display: f32,
    #[serde(default)]
    pub mean_aggression: f32,
    #[serde(default)]
    pub mean_symbiosis: f32,
    #[serde(default)]
    pub infected_share: f32,
    #[serde(default)]
    pub symbiont_share: f32,
    pub mean_synapses: f32,
    pub clades: Vec<CladeShare>,
}

/// Full telemetry bundle exported to the frontend HUD & Fossil Strip.
#[derive(Debug, Clone, Serialize)]
pub struct EvolutionPayload {
    pub snapshots: Vec<EvolutionSnapshot>,
    pub fossils: Vec<FossilEntry>,
    pub current_dominant: Option<FossilEntry>,
    pub ancestor_alive: u32,
    /// Shannon diversity index `H' = -sum(p_i * ln(p_i))` over active clades (nats).
    pub shannon_diversity: f32,
    /// Cumulative number of established clades that have gone extinct.
    pub extinction_count: u32,
    /// Mean predation trophic fraction (`[0.0, 1.0]`) across living organisms.
    pub mean_hunting_score: f32,
    /// Fraction of living organisms expressing at least one `Jaw` organ (`[0.0, 1.0]`).
    pub predator_share: f32,
    /// Mean predation trophic fraction (`[0.0, 1.0]`) among jawed organisms (`0.0` if none).
    pub mean_predator_hunting_score: f32,
    /// Fraction of living organisms deriving dominant energy from photosynthesis (`[0.0, 1.0]`).
    pub producer_share: f32,
    /// Fraction of living organisms acting mainly as nutrient/mineral grazers (`[0.0, 1.0]`).
    pub grazer_share: f32,
    /// Active cross-species mutualistic symbiont pairs.
    pub symbiont_pairs: u32,
    /// Active courting mate pairs.
    pub active_matings: u32,
    /// Live infected organism count (`infection > 0.08`).
    pub infected_count: u32,
    /// Fraction of living organisms with at least one `Eye` (`[0.0, 1.0]`).
    pub eyed_share: f32,
    /// Fraction of living organisms with at least one `Armor` plate (`[0.0, 1.0]`).
    pub armored_share: f32,
    /// Dormant spores hatched by the rescue inflow since this world was opened.
    pub rescued_spores: u32,
    /// Deaths by cause since this world was opened.
    pub deaths: DeathTally,
}

/// Input sample passed from [`super::Simulation`] when recording a telemetry slice.
pub struct OrganismSample<'a> {
    pub clade_id: u32,
    pub generation: u32,
    pub genome: &'a Genome,
    pub body: &'a ExpressedBody,
    pub cell_count: usize,
    pub photo_count: u8,
    pub flagellum_count: u8,
    pub eye_count: u8,
    pub jaw_count: u8,
    pub armor_count: u8,
    pub is_ancestor: bool,
    pub infection: f32,
    pub has_symbiont: bool,
}

/// Deterministic phylogenetic clade & fossil registry.
pub struct CladeRegistry {
    next_id: u32,
    clades: BTreeMap<u32, CladeInfo>,
    pinned_founders: BTreeSet<u32>,
    history: History,
    fossils: Vec<FossilEntry>,
    live_counts: BTreeMap<u32, u32>,
    last_fossil_gen: u32,
    recent_speciation_hue: Option<f32>,
    current_dominant: Option<FossilEntry>,
    ancestor_alive: u32,
    extinction_count: u32,
    pedigree: Pedigree,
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
            clades: BTreeMap::new(),
            pinned_founders: BTreeSet::new(),
            history: History::new(),
            fossils: Vec::with_capacity(MAX_FOSSILS),
            live_counts: BTreeMap::new(),
            last_fossil_gen: 0,
            recent_speciation_hue: None,
            current_dominant: None,
            ancestor_alive: 0,
            extinction_count: 0,
            pedigree: Pedigree::default(),
        }
    }

    /// Pin an initial canonical founder clade so it is never pruned when empty
    /// (allows `reintroduce_ancestors` to reference it cleanly).
    pub fn pin_founder(&mut self, clade_id: u32) {
        self.pinned_founders.insert(clade_id);
    }

    pub fn register_founder(
        &mut self,
        founder_genome: Genome,
        born_step: u32,
        founder_gen: u32,
        parent_clade: u32,
    ) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let founder_hue = founder_genome.hue.rem_euclid(1.0);
        let founder_body = founder_genome.body.express();
        let first = build_fossil_entry(&founder_genome, &founder_body, id, founder_gen, born_step);
        self.pedigree.branch(parent_clade, first);
        self.clades.insert(
            id,
            CladeInfo {
                id,
                parent_clade,
                founder_hue,
                born_step,
                founder_gen,
                founder_genome,
                founder_body,
                peak_pop: 1,
                established: parent_clade == 0,
                extinct_counted: false,
            },
        );
        id
    }

    /// Update cached live counts & `ancestor_alive` immediately after spawns/deaths
    /// without pushing an off-cadence telemetry snapshot.
    pub fn recount_live<I>(&mut self, entries: I)
    where
        I: IntoIterator<Item = (u32, bool)>,
    {
        self.live_counts.clear();
        let mut anc = 0u32;
        for (cid, is_anc) in entries {
            *self.live_counts.entry(cid).or_insert(0) += 1;
            if is_anc {
                anc += 1;
            }
        }
        self.ancestor_alive = anc;
    }

    /// Decide whether a mutated daughter has diverged enough in morphology or
    /// neural wiring from its clade founder to establish a new phylogenetic clade.
    /// Returns `(clade_id, did_speciate)`.
    #[allow(clippy::too_many_arguments)]
    pub fn maybe_branch(
        &mut self,
        parent_clade_id: u32,
        child_genome: &mut Genome,
        child_body: &ExpressedBody,
        structural_mutation: bool,
        step: u32,
        generation: u32,
        rng: &mut impl Rng,
    ) -> (u32, bool) {
        let dist = self
            .clades
            .get(&parent_clade_id)
            .map(|c| {
                c.founder_genome.evolutionary_distance_with_bodies(
                    &c.founder_body,
                    child_genome,
                    child_body,
                )
            })
            .unwrap_or(0.0);

        let diverged = dist > 0.26 || (structural_mutation && dist > 0.20);
        if !diverged {
            self.keep_to_family_hue(parent_clade_id, child_genome);
            return (parent_clade_id, false);
        }

        // A new lineage takes the hue furthest from every living one. Hue never affects behaviour.
        let sign = if rng.random::<bool>() { 1.0 } else { -1.0 };
        let shift = sign * rng.random_range(0.11..0.34);
        child_genome.hue = self.clearest_hue((child_genome.hue + shift).rem_euclid(1.0));

        let new_id = self.register_founder(child_genome.clone(), step, generation, parent_clade_id);
        (new_id, true)
    }

    /// Creatures vary a little in shade, but never drift out of their lineage's colour.
    fn keep_to_family_hue(&self, clade_id: u32, genome: &mut Genome) {
        let Some(clade) = self.clades.get(&clade_id) else {
            return;
        };
        let drift = (genome.hue - clade.founder_hue + 1.5).rem_euclid(1.0) - 0.5;
        let shade = drift.clamp(-FAMILY_HUE_SPREAD, FAMILY_HUE_SPREAD);
        genome.hue = (clade.founder_hue + shade).rem_euclid(1.0);
    }

    /// Of evenly spaced hues starting at `preferred`, the one furthest from any living lineage.
    pub(super) fn clearest_hue(&self, preferred: f32) -> f32 {
        let crowd = |hue: f32| {
            self.live_counts
                .iter()
                .filter(|&(_, &alive)| alive > 0)
                .filter_map(|(id, &alive)| Some((self.clades.get(id)?.founder_hue, alive)))
                .map(|(other, alive)| {
                    let apart = Genome::circular_hue_distance(hue, other);
                    // A lineage of one or two is easy to miss, so it may sit closer.
                    if alive < 3 {
                        apart * 2.0
                    } else {
                        apart
                    }
                })
                .fold(f32::INFINITY, f32::min)
        };
        let mut best = (preferred, crowd(preferred));
        for i in 1..HUE_CHOICES {
            let hue = (preferred + i as f32 / HUE_CHOICES as f32).rem_euclid(1.0);
            let room = crowd(hue);
            if room > best.1 {
                best = (hue, room);
            }
        }
        best.0
    }

    /// Record one telemetry snapshot, prune extinct unpinned clades, and preserve
    /// representative medoid fossil body plans.
    pub fn record_snapshot(&mut self, samples: &[OrganismSample<'_>], step: u32) {
        if samples.is_empty() {
            for (&cid, info) in &mut self.clades {
                if info.established
                    && !info.extinct_counted
                    && self.live_counts.get(&cid).copied().unwrap_or(0) > 0
                {
                    info.extinct_counted = true;
                    self.extinction_count = self.extinction_count.saturating_add(1);
                }
            }
            self.live_counts.clear();
            let pinned = &self.pinned_founders;
            self.clades.retain(|cid, _| pinned.contains(cid));
            self.current_dominant = None;
            self.ancestor_alive = 0;
            return;
        }

        let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
        let mut gen_sum = 0u64;
        let mut max_gen = 0u32;
        let mut cell_sum = 0u32;
        let mut photo_sum = 0u32;
        let mut flag_sum = 0u32;
        let mut eye_sum = 0u32;
        let mut jaw_sum = 0u32;
        let mut armor_sum = 0u32;
        let mut syn_sum = 0u32;
        let mut ancestor_alive = 0u32;

        for s in samples {
            *counts.entry(s.clade_id).or_insert(0) += 1;
            gen_sum += s.generation as u64;
            max_gen = max_gen.max(s.generation);
            cell_sum += s.cell_count as u32;
            photo_sum += s.photo_count as u32;
            flag_sum += s.flagellum_count as u32;
            eye_sum += s.eye_count as u32;
            jaw_sum += s.jaw_count as u32;
            armor_sum += s.armor_count as u32;
            syn_sum += s.genome.brain.active_synapses();
            if s.is_ancestor {
                ancestor_alive += 1;
            }
        }
        self.ancestor_alive = ancestor_alive;

        let pop = samples.len() as u32;
        let inv = 1.0 / pop as f32;
        let organ_total = (photo_sum + flag_sum + eye_sum + jaw_sum + armor_sum).max(1) as f32;

        let mut ranked: Vec<(u32, u32)> = counts.iter().map(|(&id, &c)| (id, c)).collect();
        ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        // Update peak_pop, established, and `recent_speciation_hue` in deterministic
        // ranked order (avoids HashMap nondeterminism!).
        for &(cid, cnt) in &ranked {
            if let Some(info) = self.clades.get_mut(&cid) {
                if cnt > info.peak_pop {
                    info.peak_pop = cnt;
                }
                if !info.established && cnt >= ESTABLISHED_POP {
                    info.established = true;
                    self.recent_speciation_hue = Some(info.founder_hue);
                }
                // Only re-arm extinction tracking once a reintroduced pinned founder genuinely re-establishes.
                if info.extinct_counted && cnt >= ESTABLISHED_POP {
                    info.extinct_counted = false;
                }
            }
        }

        // Count extinctions of established clades and remap pruned parents to nearest live ancestor (or 0).
        let mut parent_lookup: BTreeMap<u32, u32> = BTreeMap::new();
        for (&cid, info) in &mut self.clades {
            parent_lookup.insert(cid, info.parent_clade);
            let live = counts.get(&cid).copied().unwrap_or(0);
            if live == 0 && info.established && !info.extinct_counted {
                info.extinct_counted = true;
                self.extinction_count = self.extinction_count.saturating_add(1);
            }
        }
        let pinned = &self.pinned_founders;
        self.clades
            .retain(|cid, _| counts.contains_key(cid) || pinned.contains(cid));
        self.pedigree.prune(self.clades.keys().copied());
        let surviving: BTreeSet<u32> = self.clades.keys().copied().collect();
        for info in self.clades.values_mut() {
            let mut p = info.parent_clade;
            let mut hops = 0usize;
            while p != 0 && !surviving.contains(&p) && hops < 32 {
                p = parent_lookup.get(&p).copied().unwrap_or(0);
                hops += 1;
            }
            if !surviving.contains(&p) {
                p = 0;
            }
            info.parent_clade = p;
        }

        let active_clades = ranked.iter().filter(|&&(_, c)| c >= 2).count().max(1) as u32;

        let mut clades = Vec::with_capacity(9);
        let mut shown = 0u32;
        for &(cid, cnt) in ranked.iter().take(8) {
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
            shown += cnt;
        }
        if pop > shown {
            clades.push(CladeShare {
                id: 0,
                parent: 0,
                hue: 0.62,
                count: pop - shown,
            });
        }

        // `current_dominant` tracks #1; the Fossil Record snapshots the top morphologically
        // distinct established clade comparing full organ vectors `[photo, flag, eye, jaw, armor]`.
        if let Some(&(dom_clade, _)) = ranked.first() {
            if let Some(dom_entry) = clade_medoid(samples, dom_clade, step) {
                self.current_dominant = Some(dom_entry.clone());

                let fossil_pick = if self.fossils.is_empty() {
                    Some(dom_entry)
                } else {
                    let gen_gap = match self.fossils.len() {
                        1 => 4,
                        2 => 8,
                        3 => 12,
                        _ => 16,
                    };
                    let elapsed = max_gen.saturating_sub(self.last_fossil_gen);
                    if elapsed < gen_gap {
                        None
                    } else {
                        let mut distinct_all: Option<FossilEntry> = None;
                        let mut distinct_last: Option<FossilEntry> = None;
                        for &(cid, cnt) in &ranked {
                            let is_est = cnt >= ESTABLISHED_POP
                                || self.clades.get(&cid).is_some_and(|c| c.established);
                            if !is_est {
                                continue;
                            }
                            let Some(cand) = (if cid == dom_clade {
                                Some(dom_entry.clone())
                            } else {
                                clade_medoid(samples, cid, step)
                            }) else {
                                continue;
                            };
                            if self
                                .fossils
                                .iter()
                                .all(|prev| is_morphologically_distinct(prev, &cand))
                            {
                                distinct_all = Some(cand);
                                break;
                            }
                            if distinct_last.is_none()
                                && self
                                    .fossils
                                    .last()
                                    .map(|prev| is_morphologically_distinct(prev, &cand))
                                    .unwrap_or(true)
                            {
                                distinct_last = Some(cand);
                            }
                        }
                        distinct_all.or(distinct_last).or_else(|| {
                            if elapsed >= gen_gap * 2 {
                                Some(dom_entry)
                            } else {
                                None
                            }
                        })
                    }
                };

                if let Some(entry) = fossil_pick {
                    self.last_fossil_gen = max_gen;
                    if self.fossils.len() >= MAX_FOSSILS {
                        // Always keep index 0 (the original Gen-0 ancestor fossil!) and compact middle slots.
                        self.fossils.remove(1);
                    }
                    self.fossils.push(entry);
                }
            }
        }

        self.live_counts = counts;

        self.history.push(EvolutionSnapshot {
            step,
            pop,
            mean_gen: gen_sum as f32 * inv,
            max_gen,
            active_clades,
            mean_cells: cell_sum as f32 * inv,
            photo_share: photo_sum as f32 / organ_total,
            flagellum_share: flag_sum as f32 / organ_total,
            eye_share: eye_sum as f32 / organ_total,
            jaw_share: jaw_sum as f32 / organ_total,
            armor_share: armor_sum as f32 / organ_total,
            mean_toxin: samples.iter().map(|s| s.genome.toxin).sum::<f32>() * inv,
            mean_resist: samples.iter().map(|s| s.genome.toxin_resist).sum::<f32>() * inv,
            mean_camo: samples.iter().map(|s| s.genome.camouflage).sum::<f32>() * inv,
            mean_immunity: samples.iter().map(|s| s.genome.immunity).sum::<f32>() * inv,
            mean_display: samples.iter().map(|s| s.genome.display_trait).sum::<f32>() * inv,
            mean_aggression: samples.iter().map(|s| s.genome.aggression).sum::<f32>() * inv,
            mean_symbiosis: samples.iter().map(|s| s.genome.symbiosis).sum::<f32>() * inv,
            infected_share: samples.iter().filter(|s| s.infection > 0.08).count() as f32 * inv,
            symbiont_share: samples.iter().filter(|s| s.has_symbiont).count() as f32 * inv,
            mean_synapses: syn_sum as f32 * inv,
            clades,
        });
    }

    /// The largest living family: its founder, its most typical member and its size.
    pub(crate) fn largest_family(
        &self,
        samples: &[OrganismSample<'_>],
        step: u32,
    ) -> Option<(FossilEntry, FossilEntry, u32)> {
        let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
        for s in samples {
            *counts.entry(s.clade_id).or_insert(0) += 1;
        }
        let (&cid, &size) = counts
            .iter()
            .max_by_key(|&(&cid, &n)| (n, std::cmp::Reverse(cid)))?;
        let founder = self.founder_of(cid)?;
        let founder = build_fossil_entry(
            &founder.founder_genome,
            &founder.founder_body,
            founder.id,
            founder.founder_gen,
            founder.born_step,
        );
        Some((founder, clade_medoid(samples, cid, step)?, size))
    }

    /// Follow a clade's parents back to the founder it descends from.
    fn founder_of(&self, clade_id: u32) -> Option<&CladeInfo> {
        let mut info = self.clades.get(&clade_id)?;
        // A parent always has a lower id, so this ends.
        while let Some(parent) = self
            .clades
            .get(&info.parent_clade)
            .filter(|p| p.id < info.id)
        {
            info = parent;
        }
        Some(info)
    }

    /// The first member of a lineage, of its parent lineage, and so on back to the founder.
    pub(crate) fn line_of(&self, clade_id: u32) -> Vec<FossilEntry> {
        self.pedigree.line(clade_id).into_iter().cloned().collect()
    }

    pub fn live_count(&self, clade_id: u32) -> u32 {
        self.live_counts.get(&clade_id).copied().unwrap_or(0)
    }

    pub fn clades_len(&self) -> usize {
        self.clades.len()
    }

    pub fn total_clades_created(&self) -> u32 {
        self.next_id.saturating_sub(1)
    }

    pub fn get(&self, clade_id: u32) -> Option<&CladeInfo> {
        self.clades.get(&clade_id)
    }

    pub fn take_recent_speciation_hue(&mut self) -> Option<f32> {
        self.recent_speciation_hue.take()
    }

    pub fn latest(&self) -> Option<&EvolutionSnapshot> {
        self.history.latest()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn payload(
        &self,
        mean_hunting_score: f32,
        predator_share: f32,
        mean_predator_hunting_score: f32,
        producer_share: f32,
        grazer_share: f32,
        symbiont_pairs: u32,
        active_matings: u32,
        infected_count: u32,
    ) -> EvolutionPayload {
        let total_live: u32 = self.live_counts.values().copied().sum();
        let shannon_diversity = if total_live == 0 {
            0.0
        } else {
            let inv = 1.0 / total_live as f32;
            let mut h = 0.0f32;
            for &cnt in self.live_counts.values() {
                if cnt > 0 {
                    let p = cnt as f32 * inv;
                    h -= p * p.ln();
                }
            }
            h.max(0.0)
        };
        EvolutionPayload {
            snapshots: self.history.to_vec(),
            fossils: self.fossils.clone(),
            current_dominant: self.current_dominant.clone(),
            ancestor_alive: self.ancestor_alive,
            shannon_diversity,
            extinction_count: self.extinction_count,
            mean_hunting_score: mean_hunting_score.clamp(0.0, 1.0),
            predator_share: predator_share.clamp(0.0, 1.0),
            mean_predator_hunting_score: mean_predator_hunting_score.clamp(0.0, 1.0),
            producer_share: producer_share.clamp(0.0, 1.0),
            grazer_share: grazer_share.clamp(0.0, 1.0),
            symbiont_pairs,
            active_matings,
            infected_count,
            eyed_share: 0.0,
            armored_share: 0.0,
            rescued_spores: 0,
            deaths: DeathTally::default(),
        }
    }

    pub fn extinction_count(&self) -> u32 {
        self.extinction_count
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    pub(crate) fn export_state(&self) -> CladeRegistrySnap {
        let clades = self
            .clades
            .iter()
            .map(|(&id, info)| CladeInfoSnap {
                id,
                parent_clade: info.parent_clade,
                founder_hue: info.founder_hue,
                born_step: info.born_step,
                founder_gen: info.founder_gen,
                founder_genome: info.founder_genome.clone(),
                peak_pop: info.peak_pop,
                established: info.established,
                extinct_counted: info.extinct_counted,
            })
            .collect();
        CladeRegistrySnap {
            next_id: self.next_id,
            clades,
            pinned_founders: self.pinned_founders.iter().copied().collect(),
            history: self.history.to_vec(),
            fossils: self.fossils.clone(),
            live_counts: self.live_counts.iter().map(|(&k, &v)| (k, v)).collect(),
            last_fossil_gen: self.last_fossil_gen,
            recent_speciation_hue: self.recent_speciation_hue,
            current_dominant: self.current_dominant.clone(),
            ancestor_alive: self.ancestor_alive,
            extinction_count: self.extinction_count,
            pedigree: self.pedigree.export(),
        }
    }

    pub(crate) fn from_state(snap: CladeRegistrySnap) -> Self {
        let mut clades = BTreeMap::new();
        for c in snap.clades {
            let founder_body = c.founder_genome.body.express();
            clades.insert(
                c.id,
                CladeInfo {
                    id: c.id,
                    parent_clade: c.parent_clade,
                    founder_hue: c.founder_hue,
                    born_step: c.born_step,
                    founder_gen: c.founder_gen,
                    founder_genome: c.founder_genome,
                    founder_body,
                    peak_pop: c.peak_pop,
                    established: c.established,
                    extinct_counted: c.extinct_counted,
                },
            );
        }
        let mut pedigree = Pedigree::restore(snap.pedigree);
        if pedigree.is_empty() {
            // Older snapshots hold only the lineages that were alive.
            for c in clades.values() {
                let first = build_fossil_entry(
                    &c.founder_genome,
                    &c.founder_body,
                    c.id,
                    c.founder_gen,
                    c.born_step,
                );
                pedigree.branch(c.parent_clade, first);
            }
        }
        Self {
            next_id: snap.next_id.max(1),
            clades,
            pinned_founders: snap.pinned_founders.into_iter().collect(),
            history: History::restore(snap.history),
            fossils: snap.fossils,
            live_counts: snap.live_counts.into_iter().collect(),
            last_fossil_gen: snap.last_fossil_gen,
            recent_speciation_hue: snap.recent_speciation_hue,
            current_dominant: snap.current_dominant,
            ancestor_alive: snap.ancestor_alive,
            extinction_count: snap.extinction_count,
            pedigree,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CladeInfoSnap {
    pub id: u32,
    pub parent_clade: u32,
    pub founder_hue: f32,
    pub born_step: u32,
    pub founder_gen: u32,
    pub founder_genome: Genome,
    pub peak_pop: u32,
    pub established: bool,
    pub extinct_counted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CladeRegistrySnap {
    pub next_id: u32,
    pub clades: Vec<CladeInfoSnap>,
    pub pinned_founders: Vec<u32>,
    pub history: Vec<EvolutionSnapshot>,
    pub fossils: Vec<FossilEntry>,
    pub live_counts: Vec<(u32, u32)>,
    pub last_fossil_gen: u32,
    pub recent_speciation_hue: Option<f32>,
    pub current_dominant: Option<FossilEntry>,
    pub ancestor_alive: u32,
    pub extinction_count: u32,
    #[serde(default)]
    pub pedigree: Vec<(u32, FossilEntry)>,
}

/// The clade member closest to its clade's mean body, using cached bodies.
fn clade_medoid(samples: &[OrganismSample<'_>], cid: u32, step: u32) -> Option<FossilEntry> {
    let mut mean = [0.0f32; 6];
    let mut cnt = 0usize;
    for s in samples.iter().filter(|s| s.clade_id == cid) {
        mean[0] += s.photo_count as f32;
        mean[1] += s.flagellum_count as f32;
        mean[2] += s.eye_count as f32;
        mean[3] += s.jaw_count as f32;
        mean[4] += s.armor_count as f32;
        mean[5] += s.cell_count as f32;
        cnt += 1;
    }
    if cnt == 0 {
        return None;
    }
    let inv_d = 1.0 / cnt as f32;
    for m in &mut mean {
        *m *= inv_d;
    }
    let rep = samples
        .iter()
        .filter(|s| s.clade_id == cid)
        .min_by(|a, b| {
            let da = medoid_dist_sq(a, &mean);
            let db = medoid_dist_sq(b, &mean);
            da.total_cmp(&db)
                .then_with(|| b.generation.cmp(&a.generation))
                .then_with(|| a.cell_count.cmp(&b.cell_count))
        })?;
    Some(build_fossil_entry(
        rep.genome,
        rep.body,
        rep.clade_id,
        rep.generation,
        step,
    ))
}

fn medoid_dist_sq(s: &OrganismSample<'_>, mean: &[f32; 6]) -> f32 {
    let d0 = s.photo_count as f32 - mean[0];
    let d1 = s.flagellum_count as f32 - mean[1];
    let d2 = s.eye_count as f32 - mean[2];
    let d3 = s.jaw_count as f32 - mean[3];
    let d4 = s.armor_count as f32 - mean[4];
    let d5 = s.cell_count as f32 - mean[5];
    d0 * d0 + d1 * d1 + d2 * d2 + d3 * d3 + d4 * d4 + d5 * d5
}

fn fossil_organ_vec(entry: &FossilEntry) -> [u8; 5] {
    let mut organs = [0u8; 5];
    for c in &entry.cells {
        if (1..=5).contains(&c.cell_type) {
            organs[(c.cell_type - 1) as usize] =
                organs[(c.cell_type - 1) as usize].saturating_add(1);
        }
    }
    organs
}

fn is_morphologically_distinct(a: &FossilEntry, b: &FossilEntry) -> bool {
    if a.role != b.role || a.cell_count.abs_diff(b.cell_count) >= 2 {
        return true;
    }
    let oa = fossil_organ_vec(a);
    let ob = fossil_organ_vec(b);
    let l1: u8 = (0..5).map(|k| oa[k].abs_diff(ob[k])).sum();
    l1 >= 2
}

/// Derive a concise, biologically accurate ecological niche label from an
/// organism's actual evolved physical organs.
pub fn classify_role(
    photo: u8,
    flagellum: u8,
    eye: u8,
    jaw: u8,
    armor: u8,
    total_cells: usize,
) -> &'static str {
    if total_cells <= 3 && eye == 0 && jaw == 0 && armor == 0 {
        return "Protocell";
    }
    if jaw >= 2 && eye >= 1 && flagellum >= 2 {
        return "Apex Hunter";
    }
    if jaw >= 1 && eye >= 1 && flagellum <= 1 {
        return "Ambush Hunter";
    }
    if jaw >= 1 && flagellum >= 1 {
        return "Predator";
    }
    if armor >= 2 && photo >= 2 {
        return "Armored Diatom";
    }
    if armor >= 2 && jaw >= 1 {
        return "Benthic Bruiser";
    }
    if armor >= 1 && photo == 0 && jaw == 0 {
        return "Vent Grazer";
    }
    if photo >= 3 && flagellum <= 1 {
        return "Solar Drifter";
    }
    if eye >= 1 && flagellum >= 2 {
        return "Sighted Swimmer";
    }
    if photo >= 2 && flagellum >= 1 {
        return "Phototroph";
    }
    if armor >= 2 {
        return "Armored Grazer";
    }
    if flagellum >= 2 {
        return "Motile Grazer";
    }
    "Forager"
}

pub(super) fn build_fossil_entry(
    genome: &Genome,
    body: &ExpressedBody,
    clade_id: u32,
    generation: u32,
    step: u32,
) -> FossilEntry {
    let role = classify_role(
        body.photo_count,
        body.flagellum_count,
        body.eye_count,
        body.jaw_count,
        body.armor_count,
        body.cells.len(),
    );
    let cells = body
        .cells
        .iter()
        .map(|c| FossilCell {
            lx: c.lx,
            ly: c.ly,
            r: c.radius,
            cell_type: c.cell_type as u8,
            angle: c.local_angle,
        })
        .collect();
    FossilEntry {
        generation,
        step,
        clade_id,
        hue: genome.hue,
        cell_count: body.cells.len() as u8,
        role: role.to_string(),
        toxin: genome.toxin,
        toxin_resist: genome.toxin_resist,
        camouflage: genome.camouflage,
        bounding_radius: body.bounding_radius,
        cells,
        bonds: body.bonds.clone(),
    }
}
