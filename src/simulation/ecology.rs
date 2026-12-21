//! Emergent ecological interactions:
//! - Aging & Red Queen pathogen cycles (strain-based contagion, immunity vs upkeep trade-off)
//! - Biparental courtship rituals & energy-conserving sexual crossover
//! - Territorial home-range anchoring & ritualized non-lethal intimidation displays
//! - Cross-species mutualistic symbiosis (energy buffering, cleaner immunity, defense links)

use crate::simulation::organism::Organism;
use crate::simulation::reproduction::post_mitosis_reserve;
use crate::simulation::rng::{mix_seed, FastRng, OFFSPRING_SALT};
use crate::simulation::{next_non_zero_id, Simulation};
use rand::{Rng, SeedableRng};
use std::f32::consts::TAU;

const MIN_PARENT_RESERVE: f32 = 14.0;
const MIN_CHILD_RESERVE: f32 = 10.0;
const PARENT_RESERVE_TICKS: f32 = 55.0;
const CHILD_RESERVE_TICKS: f32 = 45.0;
const MATE_BOND_REQUIRED: u8 = 16;

struct PendingBirth {
    px: f32,
    py: f32,
    fx: f32,
    fy: f32,
    hue: f32,
    speciated: bool,
    src_id: u32,
    dst_id: u32,
}

#[inline]
pub(crate) fn contact_transmission(
    src_load: f32,
    src_strain: u8,
    dst: &mut Organism,
    evo_dist: f32,
    rng_roll: f32,
) -> bool {
    if src_load < 0.14 || src_strain == 0 {
        return false;
    }
    // Red Queen effect: genetically similar hosts share vulnerabilities (`1.35×` transmission).
    let kin_vuln = if evo_dist < 0.14 { 1.35 } else { 0.85 };
    let strain_factor = if dst.infection_strain == src_strain {
        0.55
    } else if dst.infection_strain == 0 {
        1.0
    } else {
        0.82
    };
    let resistance = (1.0 - dst.genome.immunity.clamp(0.0, 1.0) * 0.78).max(0.12);
    let age_frac = (dst.age as f32 / dst.max_age.max(1) as f32).clamp(0.0, 1.3);
    let senescent_vuln = 1.0 + (age_frac - 0.65).max(0.0) * 1.15;
    let chance =
        (src_load * 0.18 * kin_vuln * strain_factor * resistance * senescent_vuln).clamp(0.0, 0.45);
    if rng_roll < chance {
        let boost = (0.18 + src_load * 0.24) * resistance;
        dst.infection = (dst.infection + boost).clamp(0.0, 1.0);
        if dst.infection_strain == 0 || src_load > dst.infection {
            dst.infection_strain = src_strain;
        }
        return true;
    }
    false
}

#[inline]
pub(crate) fn is_defending_home(org: &Organism) -> bool {
    if org.genome.aggression <= 0.28 {
        return false;
    }
    let dx = org.x - org.home_x;
    let dy = org.y - org.home_y;
    let rad = 48.0 + org.genome.aggression * 62.0;
    dx * dx + dy * dy <= rad * rad
}

impl Simulation {
    /// Advance pathogen load, immune recovery, aging frailty, and occasional dense-cluster outbreaks.
    pub(crate) fn update_disease_and_aging(&mut self, tick_rng: &mut FastRng) {
        let pop = self.organisms.len();
        let mut spore_events: Vec<(f32, f32, f32)> = Vec::new();

        for org in &mut self.organisms {
            if org.infection <= 0.005 {
                org.infection = 0.0;
                org.infection_strain = 0;
                continue;
            }
            let age_frac = (org.age as f32 / org.max_age.max(1) as f32).clamp(0.0, 1.5);
            let youth_factor = (1.0 - (age_frac - 0.62).max(0.0) * 1.25).clamp(0.28, 1.0);
            let health_f = (org.energy / org.body.max_energy.max(1.0)).clamp(0.2, 1.0);

            // Real parasite energy burden + subtle viscous malaise.
            let drain = org.infection * (0.015 + 0.032 * org.infection) * self.config.metabolism;
            org.energy = (org.energy - drain).max(0.0);
            org.vx *= 1.0 - org.infection * 0.012;
            org.vy *= 1.0 - org.infection * 0.012;

            // Immune system gradually clears the infection (senescence slows recovery).
            let recovery = org.genome.immunity.clamp(0.0, 1.0) * health_f * youth_factor * 0.0105
                + 0.0016 * youth_factor;
            org.infection = (org.infection - recovery).max(0.0);
            if org.infection < 0.02 {
                org.infection = 0.0;
                org.infection_strain = 0;
            } else if org.infection > 0.42 && (self.step + org.id).is_multiple_of(38) {
                spore_events.push((org.x, org.y, org.body.bounding_radius * 1.45));
            }
        }

        // Occasional deterministic opportunistic outbreak in dense or senescent low-immunity hosts
        // so Red Queen pathogen waves naturally pulse without script or global wipeout.
        if pop >= 32 && self.step.is_multiple_of(110) {
            let infected_now = self.organisms.iter().filter(|o| o.infection > 0.08).count();
            if infected_now * 6 < pop {
                let start = tick_rng.random_range(0..pop);
                for offset in 0..pop {
                    let idx = (start + offset) % pop;
                    let org = &mut self.organisms[idx];
                    let age_frac = org.age as f32 / org.max_age.max(1) as f32;
                    let vuln = (1.0 - org.genome.immunity.clamp(0.0, 1.0)) * 0.65
                        + (age_frac - 0.60).max(0.0) * 0.80;
                    if org.infection <= 0.02 && (vuln > 0.42 || tick_rng.random::<f32>() < 0.25) {
                        org.infection = tick_rng.random_range(0.24..0.40);
                        org.infection_strain = ((self.step / 110 + org.id) % 3 + 1) as u8;
                        spore_events.push((org.x, org.y, org.body.bounding_radius * 1.35));
                        break;
                    }
                }
            }
        }

        for (x, y, rad) in spore_events {
            let ang = tick_rng.random_range(0.0..TAU);
            self.add_effect(x, y, rad.max(16.0), ang, 28, 9.0, 0.28);
            self.recent_spores = self.recent_spores.saturating_add(1);
        }
    }

    /// Anchor territorial home ranges where organisms thrive and emit non-lethal standoff displays.
    pub(crate) fn update_territory_and_home(&mut self) {
        let n = self.organisms.len();
        for org in &mut self.organisms {
            let ef = org.energy / org.body.max_energy.max(1.0);
            let drift = if ef > 0.48 { 0.022 } else { 0.14 };
            org.home_x += (org.x - org.home_x) * drift;
            org.home_y += (org.y - org.home_y) * drift;
            org.territory_intensity *= 0.86;
        }

        let mut flares: Vec<(f32, f32, f32, f32, f32)> = Vec::new();
        for i in 0..n {
            for j in (i + 1)..n {
                if self.organisms[i].clade_id == self.organisms[j].clade_id {
                    continue;
                }
                if self.organisms[i].symbiont_id == self.organisms[j].id
                    || self.organisms[j].symbiont_id == self.organisms[i].id
                {
                    continue;
                }
                let agg_i = self.organisms[i].genome.aggression;
                let agg_j = self.organisms[j].genome.aggression;
                if agg_i <= 0.28 && agg_j <= 0.28 {
                    continue;
                }
                let dx = self.organisms[j].x - self.organisms[i].x;
                let dy = self.organisms[j].y - self.organisms[i].y;
                let d2 = dx * dx + dy * dy;
                let max_r = 48.0 + agg_i.max(agg_j) * 62.0;
                if d2 > max_r * max_r || d2 < 1e-3 {
                    continue;
                }
                let d = d2.sqrt();
                let nx = dx / d;
                let ny = dy / d;

                if agg_i > 0.28 && is_defending_home(&self.organisms[i]) {
                    let dom = (self.organisms[i].body.total_mass * (0.6 + agg_i))
                        / (self.organisms[j].body.total_mass * (0.6 + agg_j)).max(0.5);
                    let push = (0.04 + agg_i * 0.08) * dom.clamp(0.4, 1.8) * (1.0 - d / max_r);
                    self.organisms[i].territory_intensity =
                        (self.organisms[i].territory_intensity + 0.28).min(1.0);
                    self.organisms[j].vx += nx * push;
                    self.organisms[j].vy += ny * push;
                    if (self.step + self.organisms[i].id).is_multiple_of(34) {
                        flares.push((
                            self.organisms[i].x,
                            self.organisms[i].y,
                            self.organisms[i].body.bounding_radius * 2.2,
                            ny.atan2(nx),
                            self.organisms[i].genome.hue,
                        ));
                    }
                }
                if agg_j > 0.28 && is_defending_home(&self.organisms[j]) {
                    let dom = (self.organisms[j].body.total_mass * (0.6 + agg_j))
                        / (self.organisms[i].body.total_mass * (0.6 + agg_i)).max(0.5);
                    let push = (0.04 + agg_j * 0.08) * dom.clamp(0.4, 1.8) * (1.0 - d / max_r);
                    self.organisms[j].territory_intensity =
                        (self.organisms[j].territory_intensity + 0.28).min(1.0);
                    self.organisms[i].vx -= nx * push;
                    self.organisms[i].vy -= ny * push;
                    if (self.step + self.organisms[j].id).is_multiple_of(34) {
                        flares.push((
                            self.organisms[j].x,
                            self.organisms[j].y,
                            self.organisms[j].body.bounding_radius * 2.2,
                            (-ny).atan2(-nx),
                            self.organisms[j].genome.hue,
                        ));
                    }
                }
            }
        }

        for (x, y, rad, ang, hue) in flares {
            self.add_effect(x, y, rad.max(22.0), ang, 24, 11.0, hue);
            self.recent_displays = self.recent_displays.saturating_add(1);
        }
    }

    /// Maintain cross-species mutualistic links (energy buffering, cleaner immunity, defense sharing).
    pub(crate) fn update_symbiosis(&mut self) {
        let n = self.organisms.len();
        for org in &mut self.organisms {
            org.symbiosis_link *= 0.88;
        }

        // 1. Pair unlinked complementary species with strong mutualism affinity.
        let mut links_to_draw: Vec<(f32, f32, f32, f32, f32, u32, u32)> = Vec::new();
        for i in 0..n {
            if self.organisms[i].symbiont_id != 0 || self.organisms[i].genome.symbiosis < 0.28 {
                continue;
            }
            for j in (i + 1)..n {
                if self.organisms[j].symbiont_id != 0
                    || self.organisms[j].genome.symbiosis < 0.28
                    || self.organisms[i].clade_id == self.organisms[j].clade_id
                {
                    continue;
                }
                let dx = self.organisms[j].x - self.organisms[i].x;
                let dy = self.organisms[j].y - self.organisms[i].y;
                let form_d = self.organisms[i].body.bounding_radius
                    + self.organisms[j].body.bounding_radius
                    + 42.0;
                if dx * dx + dy * dy > form_d * form_d {
                    continue;
                }
                let a = &self.organisms[i];
                let b = &self.organisms[j];
                let complementary = (a.body.photo_count > b.body.photo_count
                    && (b.body.armor_count > a.body.armor_count
                        || b.body.jaw_count > a.body.jaw_count))
                    || (b.body.photo_count > a.body.photo_count
                        && (a.body.armor_count > b.body.armor_count
                            || a.body.jaw_count > b.body.jaw_count))
                    || ((a.infection > 0.14 || b.infection > 0.14)
                        && (a.genome.immunity - b.genome.immunity).abs() > 0.10);
                if !complementary {
                    continue;
                }
                let dist = a
                    .genome
                    .evolutionary_distance_with_bodies(&a.body, &b.genome, &b.body);
                if dist <= 0.10 {
                    continue;
                }
                let id_i = self.organisms[i].id;
                let id_j = self.organisms[j].id;
                self.organisms[i].symbiont_id = id_j;
                self.organisms[j].symbiont_id = id_i;
                self.organisms[i].symbiosis_link = 0.55;
                self.organisms[j].symbiosis_link = 0.55;
                links_to_draw.push((
                    self.organisms[i].x,
                    self.organisms[i].y,
                    self.organisms[j].x,
                    self.organisms[j].y,
                    0.44,
                    id_i,
                    id_j,
                ));
                break;
            }
        }

        // 2. Validate existing links & run strictly energy-conserving resource/cleaner exchanges.
        for i in 0..n {
            let sid = self.organisms[i].symbiont_id;
            if sid == 0 {
                continue;
            }
            let Some(j) = self.organisms.iter().position(|o| o.id == sid) else {
                self.organisms[i].symbiont_id = 0;
                continue;
            };
            if j == i
                || self.organisms[i].clade_id == self.organisms[j].clade_id
                || self.organisms[i].genome.symbiosis < 0.22
                || self.organisms[j].genome.symbiosis < 0.22
            {
                self.organisms[i].symbiont_id = 0;
                if j < n && self.organisms[j].symbiont_id == self.organisms[i].id {
                    self.organisms[j].symbiont_id = 0;
                }
                continue;
            }
            if j < i {
                // Already processed symmetrically from index j.
                continue;
            }
            let dx = self.organisms[j].x - self.organisms[i].x;
            let dy = self.organisms[j].y - self.organisms[i].y;
            let max_d = self.organisms[i].body.bounding_radius
                + self.organisms[j].body.bounding_radius
                + 64.0;
            if dx * dx + dy * dy > max_d * max_d {
                self.organisms[i].symbiont_id = 0;
                self.organisms[j].symbiont_id = 0;
                continue;
            }

            // Gentle cohesive drift keeps mutualists swimming together without forcing collisions.
            let dist = (dx * dx + dy * dy).sqrt().max(1.0);
            let target_d = self.organisms[i].body.bounding_radius
                + self.organisms[j].body.bounding_radius
                + 20.0;
            let pull = (dist - target_d) * 0.0028;
            let nx = dx / dist;
            let ny = dy / dist;
            self.organisms[i].vx += nx * pull;
            self.organisms[i].vy += ny * pull;
            self.organisms[j].vx -= nx * pull;
            self.organisms[j].vy -= ny * pull;

            self.organisms[i].symbiosis_link = (self.organisms[i].symbiosis_link + 0.25).min(1.0);
            self.organisms[j].symbiosis_link = (self.organisms[j].symbiosis_link + 0.25).min(1.0);

            // Bidirectional energy buffering (88% transfer efficiency = 12% metabolic cost).
            let ef_i = self.organisms[i].energy / self.organisms[i].body.max_energy.max(1.0);
            let ef_j = self.organisms[j].energy / self.organisms[j].body.max_energy.max(1.0);
            let mut transferred = false;
            if ef_i > 0.54 && ef_j < 0.48 {
                let amt = 0.24_f32.min(self.organisms[i].energy * 0.08);
                self.organisms[i].energy -= amt;
                self.organisms[j].energy =
                    (self.organisms[j].energy + amt * 0.88).min(self.organisms[j].body.max_energy);
                transferred = true;
            } else if ef_j > 0.54 && ef_i < 0.48 {
                let amt = 0.24_f32.min(self.organisms[j].energy * 0.08);
                self.organisms[j].energy -= amt;
                self.organisms[i].energy =
                    (self.organisms[i].energy + amt * 0.88).min(self.organisms[i].body.max_energy);
                transferred = true;
            }

            // Cleaner mutualism: higher-immunity partner clears infection and gains parasite biomass.
            if self.organisms[j].infection > 0.08
                && self.organisms[i].genome.immunity > self.organisms[j].genome.immunity + 0.06
            {
                let cleaned =
                    (0.010 * self.organisms[i].genome.immunity).min(self.organisms[j].infection);
                self.organisms[j].infection -= cleaned;
                self.organisms[i].energy = (self.organisms[i].energy + cleaned * 10.0)
                    .min(self.organisms[i].body.max_energy);
                transferred = true;
            } else if self.organisms[i].infection > 0.08
                && self.organisms[j].genome.immunity > self.organisms[i].genome.immunity + 0.06
            {
                let cleaned =
                    (0.010 * self.organisms[j].genome.immunity).min(self.organisms[i].infection);
                self.organisms[i].infection -= cleaned;
                self.organisms[j].energy = (self.organisms[j].energy + cleaned * 10.0)
                    .min(self.organisms[j].body.max_energy);
                transferred = true;
            }

            if (transferred && (self.step + self.organisms[i].id).is_multiple_of(20))
                || (self.step + self.organisms[i].id).is_multiple_of(34)
            {
                links_to_draw.push((
                    self.organisms[i].x,
                    self.organisms[i].y,
                    self.organisms[j].x,
                    self.organisms[j].y,
                    (self.organisms[i].genome.hue + self.organisms[j].genome.hue) * 0.5,
                    self.organisms[i].id,
                    self.organisms[j].id,
                ));
            }
        }

        for (x0, y0, x1, y1, hue, id0, id1) in links_to_draw {
            self.add_effect_tracked(x0, y0, x1, y1, 28, 12.0, hue, id0, 0, id1, 0);
        }
    }

    /// Courtship rituals, sexual display attraction, and energy-conserving biparental crossover.
    pub(crate) fn update_courtship_and_mating(
        &mut self,
        half: f32,
        wall_limit: f32,
        tick_rng: &mut FastRng,
    ) {
        let n = self.organisms.len();
        let room = self.config.max_population.saturating_sub(n);

        // 1. Update display brilliance & decay unpaired courtship state.
        for org in &mut self.organisms {
            let ef = org.energy / org.body.max_energy.max(1.0);
            let fertile = org.repro_cooldown == 0
                && ef >= 0.44
                && org.age >= 70
                && org.infection < 0.72
                && org.genome.sexual_affinity >= 0.25;
            if fertile {
                let target = 0.28 + 0.72 * org.genome.display_trait.clamp(0.0, 1.0);
                org.mating_display += (target - org.mating_display) * 0.16;
            } else {
                org.mating_display *= 0.85;
                org.mate_partner_id = 0;
                org.mate_bond_ticks = 0;
            }
        }

        let mut strands: Vec<(f32, f32, f32, f32, f32, u32, u32)> = Vec::new();
        let mut births: Vec<PendingBirth> = Vec::new();
        let mut newborns = Vec::new();
        let mut_scale = self.effective_mutation_scale();

        // 2. Pair fertile conspecifics (biased by `display_trait` sexual selection).
        for i in 0..n {
            if self.organisms[i].mating_display < 0.18 || self.organisms[i].mate_partner_id != 0 {
                continue;
            }
            let mut best: Option<(usize, f32)> = None;
            for j in (i + 1)..n {
                if self.organisms[j].mating_display < 0.18 || self.organisms[j].mate_partner_id != 0
                {
                    continue;
                }
                let dx = self.organisms[j].x - self.organisms[i].x;
                let dy = self.organisms[j].y - self.organisms[i].y;
                let reach = self.organisms[i].body.bounding_radius
                    + self.organisms[j].body.bounding_radius
                    + 54.0;
                if dx * dx + dy * dy > reach * reach {
                    continue;
                }
                let dist = self.organisms[i].genome.evolutionary_distance_with_bodies(
                    &self.organisms[i].body,
                    &self.organisms[j].genome,
                    &self.organisms[j].body,
                );
                // Assortative mating: even same-clade morphs must stay reasonably compatible so
                // emerging hunters do not sexually homogenize grazing/phototroph niches.
                if dist > 0.28 {
                    continue;
                }
                let score = (0.5 + self.organisms[j].genome.display_trait)
                    / (dx * dx + dy * dy).sqrt().max(8.0);
                if best.is_none_or(|b| score > b.1) {
                    best = Some((j, score));
                }
            }
            if let Some((j, _)) = best {
                let id_i = self.organisms[i].id;
                let id_j = self.organisms[j].id;
                self.organisms[i].mate_partner_id = id_j;
                self.organisms[j].mate_partner_id = id_i;
                self.organisms[i].mate_bond_ticks = 1;
                self.organisms[j].mate_bond_ticks = 1;
            }
        }

        // 3. Advance active courtship orbits & trigger biparental crossover once bonded.
        for i in 0..n {
            let pid = self.organisms[i].mate_partner_id;
            if pid == 0 {
                continue;
            }
            let Some(j) = self.organisms.iter().position(|o| o.id == pid) else {
                self.organisms[i].mate_partner_id = 0;
                self.organisms[i].mate_bond_ticks = 0;
                continue;
            };
            if j <= i {
                continue;
            }
            let dx = self.organisms[j].x - self.organisms[i].x;
            let dy = self.organisms[j].y - self.organisms[i].y;
            let dist = (dx * dx + dy * dy).sqrt();
            let reach = self.organisms[i].body.bounding_radius
                + self.organisms[j].body.bounding_radius
                + 66.0;
            if dist > reach
                || self.organisms[i].mating_display < 0.14
                || self.organisms[j].mating_display < 0.14
            {
                self.organisms[i].mate_partner_id = 0;
                self.organisms[i].mate_bond_ticks = 0;
                self.organisms[j].mate_partner_id = 0;
                self.organisms[j].mate_bond_ticks = 0;
                continue;
            }

            self.organisms[i].mate_bond_ticks = self.organisms[i].mate_bond_ticks.saturating_add(1);
            self.organisms[j].mate_bond_ticks = self.organisms[i].mate_bond_ticks;

            // Gentle spiraling courtship dance (harmonic pull + slight tangential curl).
            let safe_d = dist.max(1.0);
            let nx = dx / safe_d;
            let ny = dy / safe_d;
            let pull = (dist - 18.0) * 0.0055;
            self.organisms[i].vx += nx * pull - ny * 0.045;
            self.organisms[i].vy += ny * pull + nx * 0.045;
            self.organisms[j].vx -= nx * pull - ny * 0.045;
            self.organisms[j].vy -= ny * pull + nx * 0.045;

            if (self.step + self.organisms[i].id).is_multiple_of(8) {
                strands.push((
                    self.organisms[i].x,
                    self.organisms[i].y,
                    self.organisms[j].x,
                    self.organisms[j].y,
                    0.92,
                    self.organisms[i].id,
                    self.organisms[j].id,
                ));
            }

            if self.organisms[i].mate_bond_ticks < MATE_BOND_REQUIRED || newborns.len() >= room {
                continue;
            }

            let mut crng = FastRng::seed_from_u64(mix_seed(
                self.seed,
                OFFSPRING_SALT ^ (self.organisms[i].id as u64) << 17 ^ self.organisms[j].id as u64,
                self.step as u64,
            ));
            let (mut child_genome, structural) =
                self.organisms[i]
                    .genome
                    .crossover(&self.organisms[j].genome, &mut crng, mut_scale);
            let child_body = child_genome.body.express();

            let p1_res = post_mitosis_reserve(
                self.organisms[i].body.base_upkeep,
                self.organisms[i].body.max_energy,
                PARENT_RESERVE_TICKS,
                MIN_PARENT_RESERVE,
            );
            let p2_res = post_mitosis_reserve(
                self.organisms[j].body.base_upkeep,
                self.organisms[j].body.max_energy,
                PARENT_RESERVE_TICKS,
                MIN_PARENT_RESERVE,
            );
            let c_res = post_mitosis_reserve(
                child_body.base_upkeep,
                child_body.max_energy,
                CHILD_RESERVE_TICKS,
                MIN_CHILD_RESERVE,
            );
            let avail_i = (self.organisms[i].energy - p1_res).max(0.0);
            let avail_j = (self.organisms[j].energy - p2_res).max(0.0);
            let needed = child_body.repro_cost + c_res;
            if avail_i + avail_j < needed {
                continue;
            }

            // Strictly energy-conserving split: both parents contribute proportional to surplus.
            let target_total = (child_body.repro_cost
                + ((avail_i + avail_j - child_body.repro_cost) * 0.50).max(c_res))
            .min(avail_i + avail_j);
            let frac_i = if avail_i + avail_j > 0.0 {
                avail_i / (avail_i + avail_j)
            } else {
                0.5
            };
            let take_i = (target_total * frac_i).min(avail_i);
            let take_j = (target_total - take_i).min(avail_j);
            let child_energy =
                (take_i + take_j - child_body.repro_cost).clamp(c_res, child_body.max_energy);
            let used = child_body.repro_cost + child_energy;
            let actual_i = (used * frac_i).min(avail_i);
            let actual_j = (used - actual_i).min(avail_j);
            if actual_i + actual_j + 1e-4 < used {
                continue;
            }

            self.organisms[i].energy -= actual_i;
            self.organisms[j].energy -= actual_j;
            self.organisms[i].repro_cooldown = 48;
            self.organisms[j].repro_cooldown = 48;
            self.organisms[i].offspring_count = self.organisms[i].offspring_count.saturating_add(1);
            self.organisms[j].offspring_count = self.organisms[j].offspring_count.saturating_add(1);
            self.organisms[i].mate_partner_id = 0;
            self.organisms[j].mate_partner_id = 0;
            self.organisms[i].mate_bond_ticks = 0;
            self.organisms[j].mate_bond_ticks = 0;
            self.organisms[i].mating_display = 0.0;
            self.organisms[j].mating_display = 0.0;

            let child_gen = self.organisms[i]
                .generation
                .max(self.organisms[j].generation)
                + 1;
            let parent_clade_src = self.organisms[i].clade_id;
            let parent_clade_prev = self.organisms[i].parent_clade;
            let (child_clade, speciated) = self.clades.maybe_branch(
                parent_clade_src,
                &mut child_genome,
                &child_body,
                structural,
                self.step,
                child_gen,
                &mut crng,
            );
            let parent_clade = if speciated {
                parent_clade_src
            } else {
                parent_clade_prev
            };

            let mx =
                ((self.organisms[i].x + self.organisms[j].x) * 0.5).clamp(-wall_limit, wall_limit);
            let my =
                ((self.organisms[i].y + self.organisms[j].y) * 0.5).clamp(-wall_limit, wall_limit);
            let (fx, fy) = if self.habitat.inside_rock(mx, my, 8.0) {
                (self.organisms[i].x, self.organisms[i].y)
            } else {
                (mx, my)
            };
            let child_id = next_non_zero_id(&mut self.next_org_id);
            let child_hue = child_genome.hue;
            let mut child = Organism::spawn_with_body(
                child_id,
                child_clade,
                parent_clade,
                child_gen,
                fx,
                fy,
                tick_rng.random_range(0.0..TAU),
                child_energy,
                child_genome,
                child_body,
                crng.random_range(0.0..TAU),
                0,
            );
            child.vx = (self.organisms[i].vx + self.organisms[j].vx) * 0.5;
            child.vy = (self.organisms[i].vy + self.organisms[j].vy) * 0.5;

            births.push(PendingBirth {
                px: self.organisms[i].x,
                py: self.organisms[i].y,
                fx,
                fy,
                hue: child_hue,
                speciated,
                src_id: self.organisms[i].id,
                dst_id: child_id,
            });
            self.recent_matings = self.recent_matings.saturating_add(1);
            self.recent_event_pan = (fx / half).clamp(-1.0, 1.0);
            self.has_recent_event = true;
            newborns.push(child);
        }

        for (x0, y0, x1, y1, hue, id0, id1) in strands {
            self.add_effect_tracked(x0, y0, x1, y1, 14, 10.0, hue, id0, 0, id1, 0);
        }
        for b in births {
            self.add_effect_tracked(
                b.px, b.py, b.fx, b.fy, 32, 4.0, b.hue, b.src_id, 0, b.dst_id, 0,
            );
            if b.speciated {
                self.add_effect(b.fx, b.fy, 44.0, 0.0, 34, 3.0, b.hue);
            }
        }
        self.organisms.append(&mut newborns);
    }
}
