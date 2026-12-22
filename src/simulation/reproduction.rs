//! Energy-conserving mitosis, deterministic carrying-capacity selection,
//! carrion recycling, mode-respecting rescue inflow, and interactive user actions.

use crate::config::HabitatMode;
use crate::genes::Genome;
use crate::simulation::organism::{Organism, PendingChild};
use crate::simulation::rng::{mix_seed, FastRng, BLOOM_SALT, CULL_SALT, OFFSPRING_SALT};
use crate::simulation::{next_non_zero_id, Simulation, ANCESTOR_SALT};
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use std::f32::consts::{PI, TAU};

const MIN_PARENT_RESERVE_FLOOR: f32 = 14.0;
const MIN_CHILD_RESERVE_FLOOR: f32 = 10.0;
const PARENT_RESERVE_TICKS: f32 = 55.0;
const CHILD_RESERVE_TICKS: f32 = 45.0;
const MAX_GESTATION_TICKS: u16 = 140;

#[inline]
pub(super) fn post_mitosis_reserve(
    base_upkeep: f32,
    max_energy: f32,
    ticks: f32,
    floor: f32,
) -> f32 {
    let cap = (max_energy * 0.45).max(1.0);
    let min_r = floor.min(cap);
    (base_upkeep * ticks).clamp(min_r, cap)
}

impl Simulation {
    /// Step 6: Deterministic shuffled mitosis with gestation deferral and strict energy conservation.
    pub(crate) fn run_reproduction(&mut self, half: f32, wall_limit: f32, tick_rng: &mut FastRng) {
        let room_total = self
            .config
            .max_population
            .saturating_sub(self.organisms.len());
        if room_total == 0 {
            return;
        }

        // Collect eligible indices and deterministically shuffle them so carrying-capacity
        // slots are never biased toward lower vector indices.
        self.repro_order_buf.clear();
        for (idx, org) in self.organisms.iter_mut().enumerate() {
            if org.energy < org.body.max_energy * 0.35 {
                org.pending_child = None;
            }
            let p_res = post_mitosis_reserve(
                org.body.base_upkeep,
                org.body.max_energy,
                PARENT_RESERVE_TICKS,
                MIN_PARENT_RESERVE_FLOOR,
            );
            let c_res = post_mitosis_reserve(
                org.body.base_upkeep,
                org.body.max_energy,
                CHILD_RESERVE_TICKS,
                MIN_CHILD_RESERVE_FLOOR,
            );
            if org.repro_cooldown == 0
                && org.energy >= org.body.repro_cost + p_res + c_res
                && org.energy >= org.body.max_energy * 0.56
            {
                // Allow organisms actively courting a mate to complete the ritual before asexual fallback.
                let waiting_for_mate = org.mate_partner_id != 0
                    && org.genome.sexual_affinity > 0.35
                    && org.energy < org.body.max_energy * 0.82;
                if !waiting_for_mate {
                    self.repro_order_buf.push(idx);
                }
            }
        }
        self.repro_order_buf.shuffle(tick_rng);

        self.newborns_buf.clear();
        self.new_effects_buf.clear();
        let mut_scale = self.effective_mutation_scale();

        for idx_pos in 0..self.repro_order_buf.len() {
            if self.newborns_buf.len() >= room_total {
                break;
            }
            let idx = self.repro_order_buf[idx_pos];
            let org = &mut self.organisms[idx];

            let mut orng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                OFFSPRING_SALT ^ org.id as u64,
                self.step as u64,
            ));

            let (mut child_genome, mut child_body, mut structural, waited_ticks) =
                if let Some(pending) = org.pending_child.take() {
                    (
                        pending.genome,
                        pending.body,
                        pending.structural,
                        pending.ticks.saturating_add(1),
                    )
                } else {
                    let (cg, st) = org.genome.mutate(&mut orng, mut_scale);
                    let cb = cg.body.express();
                    (cg, cb, st, 0)
                };

            let mut parent_reserve = post_mitosis_reserve(
                org.body.base_upkeep,
                org.body.max_energy,
                PARENT_RESERVE_TICKS,
                MIN_PARENT_RESERVE_FLOOR,
            );
            let mut child_reserve = post_mitosis_reserve(
                child_body.base_upkeep,
                child_body.max_energy,
                CHILD_RESERVE_TICKS,
                MIN_CHILD_RESERVE_FLOOR,
            );
            let required = child_body.repro_cost + parent_reserve + child_reserve;

            // Strict conservation: parent must pay daughter's actual `build_cost` surplus
            // plus upkeep-scaled reserves for both cells. Defer upward growth mutations so
            // parents can accumulate a gestation reserve instead of silently ratcheting down;
            // revert only after long delay or when already near `max_energy`.
            if org.energy < required {
                let near_full = org.energy >= org.body.max_energy * 0.90;
                if !near_full && waited_ticks < MAX_GESTATION_TICKS {
                    org.pending_child = Some(Box::new(PendingChild {
                        genome: child_genome,
                        body: child_body,
                        structural,
                        ticks: waited_ticks,
                    }));
                    continue;
                }
                child_genome.body = org.genome.body.clone();
                child_body = org.body.clone();
                structural = false;
                parent_reserve = post_mitosis_reserve(
                    org.body.base_upkeep,
                    org.body.max_energy,
                    PARENT_RESERVE_TICKS,
                    MIN_PARENT_RESERVE_FLOOR,
                );
                child_reserve = post_mitosis_reserve(
                    child_body.base_upkeep,
                    child_body.max_energy,
                    CHILD_RESERVE_TICKS,
                    MIN_CHILD_RESERVE_FLOOR,
                );
            }
            let build_cost = child_body.repro_cost;
            if org.energy < build_cost + parent_reserve + child_reserve {
                continue;
            }

            let surplus = org.energy - build_cost;
            let share = org.genome.offspring_share.clamp(0.32, 0.64);
            let max_child_from_surplus = (surplus - parent_reserve).max(child_reserve);
            let child_energy = (surplus * share)
                .clamp(child_reserve, max_child_from_surplus)
                .min(child_body.max_energy);
            let parent_after = surplus - child_energy;
            // Exact conservation: `parent_after + child_energy + build_cost == org.energy`.
            org.energy = parent_after;
            org.repro_cooldown = 40;
            org.offspring_count = org.offspring_count.saturating_add(1);

            let child_gen = org.generation + 1;
            let (child_clade, speciated) = self.clades.maybe_branch(
                org.clade_id,
                &mut child_genome,
                &child_body,
                structural,
                self.step,
                child_gen,
                &mut orng,
            );
            let parent_clade = if speciated {
                org.clade_id
            } else {
                org.parent_clade
            };

            let spawn_angle = org.heading + PI + orng.random_range(-0.65..0.65);
            // Spawn daughter tucked close behind parent so cytokinesis visibly pinches off and drifts clear.
            let dist = org.body.bounding_radius * 1.05 + 2.0;
            let cx = (org.x + spawn_angle.cos() * dist).clamp(-wall_limit, wall_limit);
            let cy = (org.y + spawn_angle.sin() * dist).clamp(-wall_limit, wall_limit);
            let (fx, fy) = if self.habitat.inside_rock(cx, cy, 8.0) {
                (org.x, org.y)
            } else {
                (cx, cy)
            };

            let child_id = next_non_zero_id(&mut self.next_org_id);
            let parent_id = org.id;
            let px = org.x;
            let py = org.y;
            let child_hue = child_genome.hue;

            let mut child = Organism::spawn_with_body(
                child_id,
                child_clade,
                parent_clade,
                child_gen,
                fx,
                fy,
                org.heading + orng.random_range(-0.4..0.4),
                child_energy,
                child_genome,
                child_body,
                orng.random_range(0.0..TAU),
                0,
            );
            child.vx = org.vx * 0.5 + spawn_angle.cos() * 0.85;
            child.vy = org.vy * 0.5 + spawn_angle.sin() * 0.85;

            self.new_effects_buf
                .push((px, py, fx, fy, 32, 4.0, child_hue, parent_id, child_id));
            if speciated {
                self.new_effects_buf
                    .push((fx, fy, 26.0, 0.0, 28, 3.0, child_hue, 0, 0));
            }
            self.recent_divisions += 1;
            self.recent_event_pan = (fx / half).clamp(-1.0, 1.0);
            self.has_recent_event = true;
            child.parents = [parent_id, 0];
            self.family_watch.birth(child_id, &child.parents);
            self.newborns_buf.push(child);
        }

        let effects = std::mem::take(&mut self.new_effects_buf);
        for &(x, y, ax, ay, life, kind, hue, src_id, dst_id) in &effects {
            if src_id != 0 && dst_id != 0 {
                self.add_effect_tracked(x, y, ax, ay, life, kind, hue, src_id, 0, dst_id, 0);
            } else {
                self.add_effect(x, y, ax, ay, life, kind, hue);
            }
        }
        self.new_effects_buf = effects;
        self.new_effects_buf.clear();

        self.organisms.append(&mut self.newborns_buf);
    }

    /// Step 7: Remove dead organisms, drift apart any remaining intact cells as debris,
    /// and recycle their biomass into carrion detritus.
    pub(crate) fn reap_dead(&mut self, tick_rng: &mut FastRng) {
        let mut i = 0;
        while i < self.organisms.len() {
            if self.organisms[i].energy <= 0.0 {
                let dead = self.organisms.swap_remove(i);
                self.deaths.count(&dead);
                let eaten = dead.was_eaten();
                self.dissolve_organism_into_debris(&dead, tick_rng, 44..82, 0.32..0.92, !eaten);
                // Drawn for every death, so how one looks never changes what happens next.
                let burst_angle = tick_rng.random_range(0.0..TAU);
                if eaten {
                    self.add_effect(
                        dead.x,
                        dead.y,
                        dead.body.bounding_radius * 2.1,
                        burst_angle,
                        28,
                        7.0,
                        dead.genome.hue,
                    );
                }
                if dead.infection > 0.18 {
                    self.add_effect(
                        dead.x,
                        dead.y,
                        dead.body.bounding_radius * 1.9,
                        tick_rng.random_range(0.0..TAU),
                        34,
                        9.0,
                        0.28,
                    );
                    self.recent_spores = self.recent_spores.saturating_add(1);
                }
                let biomass =
                    (dead.body.repro_cost * 0.52 + dead.energy.max(0.0) * 0.52).clamp(12.0, 120.0);
                self.habitat
                    .spawn_carrion(dead.x, dead.y, biomass, tick_rng);
                if self.inspected_id == Some(dead.id) {
                    self.inspected_id = None;
                }
            } else {
                i += 1;
            }
        }
    }

    /// Step 8: Gentle mode-respecting dormant spore inflow when population dips very low.
    /// Preserves single-ancestor descent in `AbyssalGradient` (sunlit left only) and `PrimordialSoup`.
    pub(crate) fn maybe_rescue_inflow(&mut self, half: f32) {
        let effective_floor = match self.config.habitat {
            HabitatMode::PrimordialSoup => self.config.rescue_floor.min(6),
            _ => self.config.rescue_floor,
        };
        if self.organisms.len() >= effective_floor {
            return;
        }
        let room = self
            .config
            .max_population
            .saturating_sub(self.organisms.len());
        let need = (effective_floor - self.organisms.len()).min(2).min(room);
        for k in 0..need {
            let mut rrng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                0x5EED_CAFE ^ k as u64,
                self.step as u64,
            ));
            let (genome, cid, min_x, max_x, min_y, max_y) = match self.config.habitat {
                HabitatMode::AbyssalGradient => (
                    self.founder_genome.clone(),
                    self.founder_clade_id,
                    -half * 0.85,
                    -half * 0.14,
                    -half * 0.78,
                    half * 0.78,
                ),
                HabitatMode::PrimordialSoup => (
                    self.founder_genome.clone(),
                    self.founder_clade_id,
                    -half * 0.75,
                    half * 0.75,
                    -half * 0.75,
                    half * 0.75,
                ),
                HabitatMode::TidalPool | HabitatMode::OpenPelagic => {
                    let pick = rrng.random_range(0..self.starter_genomes.len());
                    let (cid, ref g) = self.starter_genomes[pick];
                    (
                        g.clone(),
                        cid,
                        -half * 0.78,
                        half * 0.78,
                        -half * 0.78,
                        half * 0.15,
                    )
                }
            };
            let (x, y) = self
                .habitat
                .sample_open_point(min_x, max_x, min_y, max_y, 16.0, &mut rrng);
            let id = next_non_zero_id(&mut self.next_org_id);
            let hue = genome.hue;
            self.organisms.push(Organism::spawn(
                id,
                cid,
                0,
                0,
                x,
                y,
                rrng.random_range(0.0..TAU),
                0.78,
                genome,
                rrng.random_range(0.0..TAU),
                0,
            ));
            self.add_effect(x, y, 28.0, 0.0, 30, 3.0, hue);
            self.rescued_spores = self.rescued_spores.saturating_add(1);
        }
    }

    /// Reintroduce `count` clones of the original Gen-0 founding ancestor into
    /// the evolved tank, strictly respecting `max_population`.
    pub fn reintroduce_ancestors(&mut self, count: u32) -> u32 {
        let nonce = self.next_action_nonce();
        let half = self.habitat.world_size * 0.42;
        let room = self
            .config
            .max_population
            .saturating_sub(self.organisms.len());
        let n = (count as usize).min(room);
        let mut spawned = 0u32;

        for i in 0..n {
            let mut rng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                ANCESTOR_SALT ^ nonce ^ (i as u64).wrapping_mul(0x9E37_79B9),
                self.step as u64,
            ));
            let (x, y) = self.habitat.sample_open_point(
                -half * 0.72,
                half * 0.72,
                -half * 0.72,
                half * 0.25,
                16.0,
                &mut rng,
            );
            let mut g = self.founder_genome.clone();
            g.is_reintroduced_ancestor = true;
            let id = next_non_zero_id(&mut self.next_org_id);
            self.organisms.push(Organism::spawn(
                id,
                self.founder_clade_id,
                0,
                0,
                x,
                y,
                rng.random_range(0.0..TAU),
                0.82,
                g,
                rng.random_range(0.0..TAU),
                0,
            ));
            self.add_effect(x, y, 36.0, 0.0, 28, 3.0, self.founder_genome.hue);
            spawned += 1;
        }
        // Keep cached clade counts accurate without pushing an off-cadence history snapshot.
        self.clades.recount_live(
            self.organisms
                .iter()
                .map(|o| (o.clade_id, o.genome.is_reintroduced_ancestor)),
        );
        spawned
    }

    /// Interactive user actions & ecological selection shocks.
    /// - `0`: Solar Dimming (420 ticks of low sunlight)
    /// - `1`: Drop Gen-0 Ancestors
    /// - `2`: Mutagen Pulse (360 ticks of 3.2× Evo-Devo + neural mutation burst)
    /// - `3`: Nutrient Tide (clears solar dimming and seeds abundant plankton & mineral blooms)
    pub fn trigger_shock(&mut self, kind: u32) {
        let nonce = self.next_action_nonce();
        let mut rng = FastRng::seed_from_u64(mix_seed(
            self.seed,
            0x540C_0000 ^ nonce ^ kind as u64,
            self.step as u64,
        ));
        match kind {
            0 => {
                self.solar_dim_ticks = 420;
                self.add_effect(0.0, 0.0, self.habitat.world_size * 0.6, 0.0, 40, 2.0, 0.62);
            }
            1 => {
                self.reintroduce_ancestors(14);
            }
            2 => {
                self.mutagen_ticks = 360;
                self.add_effect(0.0, 0.0, self.habitat.world_size * 0.6, 0.0, 40, 2.0, 0.84);
            }
            3 => {
                self.solar_dim_ticks = 0;
                let half = self.habitat.world_size * 0.40;
                for _ in 0..5 {
                    let x = rng.random_range(-half..half);
                    let y = rng.random_range(-half..half);
                    self.habitat.drop_nutrients(x, y, 14, &mut rng);
                    self.add_effect(x, y, 52.0, 0.0, 30, 1.0, 0.42);
                }
            }
            _ => {}
        }
    }

    pub fn drop_food(&mut self, x: f32, y: f32) {
        let nonce = self.next_action_nonce();
        let mut rng =
            FastRng::seed_from_u64(mix_seed(self.seed, 0xF00D_D00D ^ nonce, self.step as u64));
        self.habitat.drop_nutrients(x, y, 14, &mut rng);
        self.add_effect(x, y, 42.0, 0.0, 26, 1.0, 0.44);
    }

    pub fn bloom_at(&mut self, x: f32, y: f32, count: u32) {
        let nonce = self.next_action_nonce();
        let room = self
            .config
            .max_population
            .saturating_sub(self.organisms.len());
        let n = (count as usize).min(room);
        if n == 0 {
            self.add_effect(x, y, 40.0, 0.0, 22, 1.0, 0.48);
            return;
        }
        let mut head_rng =
            FastRng::seed_from_u64(mix_seed(self.seed, BLOOM_SALT ^ nonce, self.step as u64));
        let hue = head_rng.random_range(0.0..1.0);
        let pure_soup = matches!(self.config.habitat, HabitatMode::PrimordialSoup);
        let g0 = Genome::primitive_founder(hue, pure_soup, &mut head_rng);
        let half = self.habitat.world_size * 0.47;
        let mut registered_cid: Option<u32> = None;
        let mut spawned = 0u32;

        for i in 0..n {
            let mut rng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                BLOOM_SALT ^ nonce ^ (i as u64).wrapping_mul(0x9E37_79B9),
                self.step as u64,
            ));
            let ang = rng.random_range(0.0..TAU);
            let dist = rng.random_range(4.0..34.0);
            let px = (x + ang.cos() * dist).clamp(-half, half);
            let py = (y + ang.sin() * dist).clamp(-half, half);
            if self.habitat.inside_rock(px, py, 8.0) {
                continue;
            }
            let cid = *registered_cid
                .get_or_insert_with(|| self.clades.register_founder(g0.clone(), self.step, 0, 0));
            let genome = Genome::primitive_founder(
                (hue + rng.random_range(-0.02..0.02)).rem_euclid(1.0),
                pure_soup,
                &mut rng,
            );
            let id = next_non_zero_id(&mut self.next_org_id);
            self.organisms.push(Organism::spawn(
                id,
                cid,
                0,
                0,
                px,
                py,
                rng.random_range(0.0..TAU),
                0.78,
                genome,
                rng.random_range(0.0..TAU),
                0,
            ));
            spawned += 1;
        }
        if spawned > 0 {
            self.clades.recount_live(
                self.organisms
                    .iter()
                    .map(|o| (o.clade_id, o.genome.is_reintroduced_ancestor)),
            );
            self.add_effect(x, y, 56.0, 0.0, 28, 1.0, hue);
        }
    }

    pub fn cull(&mut self, fraction: f32) {
        let nonce = self.next_action_nonce();
        let safe_fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 0.85)
        } else {
            0.0
        };
        let keep_prob = (1.0 - safe_fraction).clamp(0.15, 1.0);
        let mut rng =
            FastRng::seed_from_u64(mix_seed(self.seed, CULL_SALT ^ nonce, self.step as u64));
        let floor = self
            .config
            .rescue_floor
            .min(self.config.initial_organisms)
            .max(1);
        let mut i = 0;
        while i < self.organisms.len() && self.organisms.len() > floor {
            if rng.random::<f32>() > keep_prob {
                let dead = self.organisms.swap_remove(i);
                self.dissolve_organism_into_debris(&dead, &mut rng, 50..92, 0.28..0.88, false);
                self.add_effect(
                    dead.x,
                    dead.y,
                    dead.body.bounding_radius * 2.4,
                    rng.random_range(0.0..TAU),
                    30,
                    7.0,
                    dead.genome.hue,
                );
                let biomass = (dead.body.repro_cost * 0.52).clamp(12.0, 96.0);
                self.habitat
                    .spawn_carrion(dead.x, dead.y, biomass, &mut rng);
                if self.inspected_id == Some(dead.id) {
                    self.inspected_id = None;
                }
            } else {
                i += 1;
            }
        }
        self.clades.recount_live(
            self.organisms
                .iter()
                .map(|o| (o.clade_id, o.genome.is_reintroduced_ancestor)),
        );
        self.add_effect(0.0, 0.0, self.habitat.world_size * 0.55, 0.0, 32, 2.0, 0.05);
    }
}
