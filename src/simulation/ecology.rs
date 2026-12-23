//! Illness, aging and territory.

use crate::simulation::organism::Organism;
use crate::simulation::rng::FastRng;
use crate::simulation::Simulation;
use rand::Rng;
use std::f32::consts::TAU;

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
                    let was_calm = self.organisms[i].territory_intensity < 0.08;
                    self.organisms[i].territory_intensity =
                        (self.organisms[i].territory_intensity + 0.28).min(1.0);
                    self.organisms[j].vx += nx * push;
                    self.organisms[j].vy += ny * push;
                    if was_calm {
                        self.recent_displays = self.recent_displays.saturating_add(1);
                    }
                }
                if agg_j > 0.28 && is_defending_home(&self.organisms[j]) {
                    let dom = (self.organisms[j].body.total_mass * (0.6 + agg_j))
                        / (self.organisms[i].body.total_mass * (0.6 + agg_i)).max(0.5);
                    let push = (0.04 + agg_j * 0.08) * dom.clamp(0.4, 1.8) * (1.0 - d / max_r);
                    let was_calm = self.organisms[j].territory_intensity < 0.08;
                    self.organisms[j].territory_intensity =
                        (self.organisms[j].territory_intensity + 0.28).min(1.0);
                    self.organisms[i].vx -= nx * push;
                    self.organisms[i].vy -= ny * push;
                    if was_calm {
                        self.recent_displays = self.recent_displays.saturating_add(1);
                    }
                }
            }
        }
    }
}
