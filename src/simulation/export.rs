//! Zero-allocation GPU render buffer writers, audio telemetry (35 floats),
//! focus queries, specimen inspector export, and evolution payload export.

use crate::genes::CellType;
use crate::simulation::clades::{classify_role, EvolutionPayload, FossilCell};
use crate::simulation::organism::{
    org_seed, EffectRenderTuple, InspectedSpecimen, Organism, RenderBond, RenderCell,
    RenderNutrient, RenderRock, BIRTH_ANIM_TICKS,
};
use crate::simulation::Simulation;

/// Highlight code for the followed family, between a lineage (`0.5`) and the selection (`1.0`).
const FAMILY_HIGHLIGHT: f32 = 0.6;

pub const FLOATS_PER_CELL: usize = 28;
pub const FLOATS_PER_BOND: usize = 12;
pub const FLOATS_PER_ROCK: usize = 4;
pub const FLOATS_PER_NUTRIENT: usize = 4;
pub const FLOATS_PER_EFFECT: usize = 8;
pub const AUDIO_FEATURE_COUNT: usize = 35;

const _: () = {
    assert!(std::mem::size_of::<RenderCell>() == FLOATS_PER_CELL * 4);
    assert!(std::mem::size_of::<RenderBond>() == FLOATS_PER_BOND * 4);
    assert!(std::mem::size_of::<RenderRock>() == FLOATS_PER_ROCK * 4);
    assert!(std::mem::size_of::<RenderNutrient>() == FLOATS_PER_NUTRIENT * 4);
};

impl Simulation {
    /// Write packed linear-light cell (28 floats) and bond (12 floats) GPU buffers
    /// directly into caller-owned slices with zero intermediate heap allocations.
    pub fn write_render_geometry_into(&self, cell_out: &mut Vec<f32>, bond_out: &mut Vec<f32>) {
        cell_out.clear();
        bond_out.clear();
        cell_out.reserve(self.organisms.len() * 6 * FLOATS_PER_CELL);
        bond_out.reserve(self.organisms.len() * 5 * FLOATS_PER_BOND);

        for org in &self.organisms {
            let [r, g, b] = org.genome.lineage_linear_rgb();
            let health = (org.energy / org.body.max_energy.max(1.0)).clamp(0.0, 1.0);
            let neural_act = org.brain.activity();
            let birth_progress = (org.birth_age as f32 / BIRTH_ANIM_TICKS).clamp(0.0, 1.0);
            let highlight = self.org_highlight(org.id, org.clade_id);
            let ancestor_flag = if org.genome.is_reintroduced_ancestor {
                1.0
            } else {
                0.0
            };
            let age_frac = (org.age as f32 / org.max_age.max(1) as f32).clamp(0.0, 1.0);
            let seed = org_seed(org.id);
            let glow = self.voice_glow_of(org.id);
            let squash = org.squash.clamp(-1.0, 1.0);
            let drive =
                (org.brain.outputs[0] * (1.0 + org.brain.outputs[2] * 0.65)).clamp(0.0, 1.6);

            let birth_s = {
                let t = (birth_progress / 0.85).clamp(0.0, 1.0);
                0.18 + 0.82 * (t * t * (3.0 - 2.0 * t))
            };
            for &(p_idx, c_idx) in &org.body.bonds {
                if !org.is_cell_alive(p_idx as usize) || !org.is_cell_alive(c_idx as usize) {
                    continue;
                }
                let p_bud = org.cell_bud.get(p_idx as usize).copied().unwrap_or(1.0);
                let c_bud = org.cell_bud.get(c_idx as usize).copied().unwrap_or(1.0);
                let bond_grow = birth_s.min(p_bud).min(c_bud).clamp(0.0, 1.0);
                if bond_grow < 0.04 {
                    continue;
                }
                let (p_px, p_py) = org.prev_world_cells[p_idx as usize];
                let (c_px, c_py) = org.prev_world_cells[c_idx as usize];
                let (px, py, pr, _) = org.world_cells[p_idx as usize];
                let (cx, cy, cr, _) = org.world_cells[c_idx as usize];
                let width = pr.min(cr) * 0.62 * bond_grow;
                let encoded = width
                    + if highlight < -0.2 {
                        -100.0
                    } else if highlight > 0.25 {
                        100.0
                    } else {
                        0.0
                    };
                bond_out
                    .extend_from_slice(&[p_px, p_py, c_px, c_py, px, py, cx, cy, r, g, b, encoded]);
            }

            for (ci, c) in org.body.cells.iter().enumerate() {
                if !org.is_cell_alive(ci) {
                    continue;
                }
                let bud = org.cell_bud.get(ci).copied().unwrap_or(1.0).clamp(0.0, 1.0);
                let cell_birth = birth_progress.min(bud);
                let damage = (1.0 - org.cell_hp.get(ci).copied().unwrap_or(1.0)).clamp(0.0, 1.0);
                let (wx, wy, rad, wa) = org.world_cells[ci];
                let (px, py) = org.prev_world_cells[ci];
                let wave_phase = org.brain.cpg_phase + c.phase;
                let phase_drive = match c.cell_type {
                    CellType::Jaw => org.bite_flash.clamp(0.0, 1.0),
                    CellType::Core => (wave_phase.sin() * 0.5 + 0.5) * 0.5 + org.bite_flash * 0.5,
                    _ => (wave_phase.sin() * 0.5 + 0.5) * 0.6 + drive * 0.4,
                };
                let cell_health =
                    (health + org.bite_flash * 0.25 - org.hurt_flash * 0.35).clamp(0.08, 1.25);
                let cell_highlight = if ci == 0 {
                    highlight
                } else if highlight > 0.75 {
                    0.55
                } else {
                    highlight
                };
                cell_out.extend_from_slice(&[
                    px,
                    py,
                    wx,
                    wy,
                    rad,
                    r,
                    g,
                    b,
                    c.cell_type.as_f32(),
                    wa,
                    cell_health,
                    neural_act,
                    phase_drive,
                    cell_birth,
                    cell_highlight,
                    ancestor_flag,
                    age_frac,
                    seed,
                    squash,
                    damage,
                    org.genome.toxin,
                    org.genome.camouflage,
                    org.genome.toxin_resist,
                    glow,
                    org.infection,
                    org.mating_display,
                    org.territory_intensity,
                    org.symbiosis_link,
                ]);
            }
        }

        // Detached, tumbling ruptured debris cells (see `DebrisCell::render_code`).
        for d in &self.debris {
            let fade = (1.0 - d.age as f32 / d.max_age.max(1) as f32).clamp(0.01, 1.0);
            cell_out.extend_from_slice(&[
                d.prev_x,
                d.prev_y,
                d.x,
                d.y,
                d.radius * (0.72 + 0.28 * fade),
                d.r,
                d.g,
                d.b,
                d.cell_type,
                d.angle,
                (0.25 + 0.70 * fade).clamp(0.1, 1.0),
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.85,
                d.seed,
                (d.age as f32 * 0.45 + d.seed * std::f32::consts::TAU).sin() * 0.28,
                d.render_code(fade),
                d.toxin,
                d.camouflage,
                0.0,
                0.0,
                d.infection,
                0.0,
                0.0,
                0.0,
            ]);
        }
    }

    pub fn write_rocks_into(&self, out: &mut Vec<f32>) {
        out.clear();
        out.reserve(self.habitat.rocks.len() * FLOATS_PER_ROCK);
        for r in &self.habitat.rocks {
            out.extend_from_slice(&[r.x, r.y, r.radius, r.seed]);
        }
    }

    pub fn write_nutrients_into(&self, out: &mut Vec<f32>) {
        out.clear();
        out.reserve(self.habitat.nutrients.len() * FLOATS_PER_NUTRIENT);
        for n in &self.habitat.nutrients {
            let env = n.visual_envelope();
            if env <= 0.008 {
                continue;
            }
            let intensity = ((n.energy / 32.0).clamp(0.22, 0.96) * env).clamp(0.01, 0.96);
            let r_vis = n.radius * (0.22 + 0.78 * env.sqrt());
            out.extend_from_slice(&[n.x, n.y, r_vis, n.kind.as_f32() + intensity]);
        }
    }

    pub fn write_effects_into(&self, out: &mut Vec<f32>) {
        out.clear();
        out.reserve(self.effects.len() * FLOATS_PER_EFFECT);
        for e in &self.effects {
            let life = (e.age as f32 / e.max_age as f32).clamp(0.0, 1.0);
            let step = 1.0 / e.max_age as f32;
            out.extend_from_slice(&[e.x, e.y, e.aux_x, e.aux_y, life, step, e.kind, e.hue]);
        }
    }

    #[inline]
    fn org_highlight(&self, id: u32, clade_id: u32) -> f32 {
        if self.inspected_id == Some(id) {
            1.0
        } else if self.kin.followed.as_ref().is_some_and(|f| f.has(id)) {
            FAMILY_HIGHLIGHT
        } else if let Some(cid) = self.highlighted_clade {
            if clade_id == cid {
                0.5
            } else {
                -0.55
            }
        } else {
            0.0
        }
    }

    /// Export all expressed physical cells and cytoplasmic bonds (linear-light RGB).
    pub fn build_render_geometry(&self) -> (Vec<RenderCell>, Vec<RenderBond>) {
        let mut cells = Vec::with_capacity(self.organisms.len() * 6);
        let mut bonds = Vec::with_capacity(self.organisms.len() * 5);

        for org in &self.organisms {
            let [r, g, b] = org.genome.lineage_linear_rgb();
            let health = (org.energy / org.body.max_energy.max(1.0)).clamp(0.0, 1.0);
            let neural_act = org.brain.activity();
            let birth_progress = (org.birth_age as f32 / BIRTH_ANIM_TICKS).clamp(0.0, 1.0);
            let highlight = self.org_highlight(org.id, org.clade_id);
            let ancestor_flag = if org.genome.is_reintroduced_ancestor {
                1.0
            } else {
                0.0
            };
            let age_frac = (org.age as f32 / org.max_age.max(1) as f32).clamp(0.0, 1.0);
            let seed = org_seed(org.id);
            let glow = self.voice_glow_of(org.id);
            let squash = org.squash.clamp(-1.0, 1.0);
            let drive =
                (org.brain.outputs[0] * (1.0 + org.brain.outputs[2] * 0.65)).clamp(0.0, 1.6);

            let birth_s = {
                let t = (birth_progress / 0.85).clamp(0.0, 1.0);
                0.18 + 0.82 * (t * t * (3.0 - 2.0 * t))
            };
            for &(p_idx, c_idx) in &org.body.bonds {
                if !org.is_cell_alive(p_idx as usize) || !org.is_cell_alive(c_idx as usize) {
                    continue;
                }
                let p_bud = org.cell_bud.get(p_idx as usize).copied().unwrap_or(1.0);
                let c_bud = org.cell_bud.get(c_idx as usize).copied().unwrap_or(1.0);
                let bond_grow = birth_s.min(p_bud).min(c_bud).clamp(0.0, 1.0);
                if bond_grow < 0.04 {
                    continue;
                }
                let (p_px, p_py) = org.prev_world_cells[p_idx as usize];
                let (c_px, c_py) = org.prev_world_cells[c_idx as usize];
                let (px, py, pr, _) = org.world_cells[p_idx as usize];
                let (cx, cy, cr, _) = org.world_cells[c_idx as usize];
                let width = pr.min(cr) * 0.62 * bond_grow;
                let encoded = width
                    + if highlight < -0.2 {
                        -100.0
                    } else if highlight > 0.25 {
                        100.0
                    } else {
                        0.0
                    };
                bonds.push(RenderBond {
                    prev_x0: p_px,
                    prev_y0: p_py,
                    prev_x1: c_px,
                    prev_y1: c_py,
                    x0: px,
                    y0: py,
                    x1: cx,
                    y1: cy,
                    r,
                    g,
                    b,
                    width_highlight: encoded,
                });
            }

            for (ci, c) in org.body.cells.iter().enumerate() {
                if !org.is_cell_alive(ci) {
                    continue;
                }
                let damage = (1.0 - org.cell_hp.get(ci).copied().unwrap_or(1.0)).clamp(0.0, 1.0);
                let (wx, wy, rad, wa) = org.world_cells[ci];
                let (px, py) = org.prev_world_cells[ci];
                let wave_phase = org.brain.cpg_phase + c.phase;
                let phase_drive = match c.cell_type {
                    CellType::Jaw => org.bite_flash.clamp(0.0, 1.0),
                    CellType::Core => (wave_phase.sin() * 0.5 + 0.5) * 0.5 + org.bite_flash * 0.5,
                    _ => (wave_phase.sin() * 0.5 + 0.5) * 0.6 + drive * 0.4,
                };
                let cell_health =
                    (health + org.bite_flash * 0.25 - org.hurt_flash * 0.35).clamp(0.08, 1.25);
                let cell_highlight = if ci == 0 {
                    highlight
                } else if highlight > 0.75 {
                    0.55
                } else {
                    highlight
                };
                let bud = org.cell_bud.get(ci).copied().unwrap_or(1.0).clamp(0.0, 1.0);
                let cell_birth = birth_progress.min(bud);
                cells.push(RenderCell {
                    prev_x: px,
                    prev_y: py,
                    x: wx,
                    y: wy,
                    radius: rad,
                    r,
                    g,
                    b,
                    cell_type: c.cell_type.as_f32(),
                    world_angle: wa,
                    health: cell_health,
                    neural_activity: neural_act,
                    phase_drive,
                    birth_progress: cell_birth,
                    highlight: cell_highlight,
                    ancestor_flag,
                    age_frac,
                    org_seed: seed,
                    squash,
                    _pad: damage,
                    toxin: org.genome.toxin,
                    camouflage: org.genome.camouflage,
                    toxin_resist: org.genome.toxin_resist,
                    voice_glow: glow,
                    infection: org.infection,
                    mating_display: org.mating_display,
                    territory_intensity: org.territory_intensity,
                    symbiosis_link: org.symbiosis_link,
                });
            }
        }

        for d in &self.debris {
            let fade = (1.0 - d.age as f32 / d.max_age.max(1) as f32).clamp(0.01, 1.0);
            cells.push(RenderCell {
                prev_x: d.prev_x,
                prev_y: d.prev_y,
                x: d.x,
                y: d.y,
                radius: d.radius * (0.72 + 0.28 * fade),
                r: d.r,
                g: d.g,
                b: d.b,
                cell_type: d.cell_type,
                world_angle: d.angle,
                health: (0.25 + 0.70 * fade).clamp(0.1, 1.0),
                neural_activity: 0.0,
                phase_drive: 0.0,
                birth_progress: 1.0,
                highlight: 0.0,
                ancestor_flag: 0.0,
                age_frac: 0.85,
                org_seed: d.seed,
                squash: (d.age as f32 * 0.45 + d.seed * std::f32::consts::TAU).sin() * 0.28,
                _pad: d.render_code(fade),
                toxin: d.toxin,
                camouflage: d.camouflage,
                toxin_resist: 0.0,
                voice_glow: 0.0,
                infection: d.infection,
                mating_display: 0.0,
                territory_intensity: 0.0,
                symbiosis_link: 0.0,
            });
        }

        (cells, bonds)
    }

    pub fn get_rocks(&self) -> Vec<RenderRock> {
        self.habitat
            .rocks
            .iter()
            .map(|r| RenderRock {
                x: r.x,
                y: r.y,
                radius: r.radius,
                seed: r.seed,
            })
            .collect()
    }

    pub fn get_nutrients(&self) -> Vec<RenderNutrient> {
        self.habitat
            .nutrients
            .iter()
            .filter_map(|n| {
                let env = n.visual_envelope();
                if env <= 0.008 {
                    return None;
                }
                let intensity = ((n.energy / 32.0).clamp(0.22, 0.96) * env).clamp(0.01, 0.96);
                let r_vis = n.radius * (0.22 + 0.78 * env.sqrt());
                Some(RenderNutrient {
                    x: n.x,
                    y: n.y,
                    radius: r_vis,
                    kind_energy: n.kind.as_f32() + intensity,
                })
            })
            .collect()
    }

    pub fn get_effects(&self) -> Vec<EffectRenderTuple> {
        self.effects
            .iter()
            .map(|e| {
                let life = (e.age as f32 / e.max_age as f32).clamp(0.0, 1.0);
                let step = 1.0 / e.max_age as f32;
                (e.x, e.y, e.aux_x, e.aux_y, life, step, e.kind, e.hue)
            })
            .collect()
    }

    pub fn inspected_specimen(&self) -> Option<InspectedSpecimen> {
        let id = self.inspected_id?;
        let org = self.organisms.iter().find(|o| o.id == id)?;
        let pop = self.organisms.len().max(1) as f32;
        let clade_pop = self
            .organisms
            .iter()
            .filter(|o| o.clade_id == org.clade_id)
            .count()
            .max(1) as u32;
        let role = classify_role(
            org.body.photo_count,
            org.body.flagellum_count,
            org.body.eye_count,
            org.body.jaw_count,
            org.body.armor_count,
            org.body.cells.len(),
        );
        let cells = org
            .body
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
        Some(InspectedSpecimen {
            alive: true,
            id: org.id,
            clade_id: org.clade_id,
            parent_clade: org.parent_clade,
            generation: org.generation,
            role: role.to_string(),
            age: org.age,
            max_age: org.max_age,
            x: org.x,
            y: org.y,
            heading: org.heading,
            energy: org.energy,
            max_energy: org.body.max_energy,
            hue: org.genome.hue,
            cell_count: org.body.cells.len() as u8,
            photo_count: org.body.photo_count,
            flagellum_count: org.body.flagellum_count,
            eye_count: org.body.eye_count,
            jaw_count: org.body.jaw_count,
            armor_count: org.body.armor_count,
            toxin: org.genome.toxin,
            toxin_resist: org.genome.toxin_resist,
            camouflage: org.genome.camouflage,
            immunity: org.genome.immunity,
            lifespan_gene: org.genome.lifespan_gene,
            sexual_affinity: org.genome.sexual_affinity,
            display_trait: org.genome.display_trait,
            aggression: org.genome.aggression,
            symbiosis: org.genome.symbiosis,
            infection: org.infection,
            infection_strain: org.infection_strain,
            mating_display: org.mating_display,
            mate_partner_id: org.mate_partner_id,
            territory_intensity: org.territory_intensity,
            home_x: org.home_x,
            home_y: org.home_y,
            symbiont_id: org.symbiont_id,
            symbiosis_link: org.symbiosis_link,
            sense_range: org.body.sense_range,
            offspring_count: org.offspring_count,
            kills: org.kills,
            clade_pop,
            clade_share: (clade_pop as f32 / pop).clamp(0.0, 1.0),
            is_ancestor: org.genome.is_reintroduced_ancestor,
            bounding_radius: org.body.bounding_radius,
            cells,
            bonds: org.body.bonds.clone(),
            brain: org.brain.snapshot(&org.genome.brain),
        })
    }

    /// Export up to 4 hydrothermal vents as 16 floats (`4 × [x, y, strength, phase]`, zero-padded).
    pub fn get_vents(&self) -> Vec<f32> {
        let mut out = vec![0.0f32; 16];
        for (i, v) in self.habitat.vents.iter().take(4).enumerate() {
            let base = i * 4;
            out[base] = v.x;
            out[base + 1] = v.y;
            out[base + 2] = v.strength;
            out[base + 3] = v.phase;
        }
        out
    }

    pub fn evolution_payload(&self) -> EvolutionPayload {
        if self.organisms.is_empty() {
            return self.clades.payload(0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0);
        }
        let mut hunt_sum = 0.0f32;
        let mut pred_count = 0usize;
        let mut pred_hunt_sum = 0.0f32;
        let mut producer_count = 0usize;
        let mut grazer_count = 0usize;
        let mut symbiont_links = 0u32;
        let mut mating_links = 0u32;
        let mut infected_count = 0u32;
        for o in &self.organisms {
            let h = o.hunting_score();
            hunt_sum += h;
            if o.body.jaw_count > 0 {
                pred_count += 1;
                pred_hunt_sum += h;
            } else if o.is_producer() {
                producer_count += 1;
            } else {
                grazer_count += 1;
            }
            if o.symbiont_id != 0 {
                symbiont_links += 1;
            }
            if o.mate_partner_id != 0 {
                mating_links += 1;
            }
            if o.infection > 0.08 {
                infected_count += 1;
            }
        }
        let total = self.organisms.len() as f32;
        let mean_hunting_score = hunt_sum / total;
        let predator_share = pred_count as f32 / total;
        let producer_share = producer_count as f32 / total;
        let grazer_share = grazer_count as f32 / total;
        let mean_predator_hunting_score = if pred_count > 0 {
            pred_hunt_sum / pred_count as f32
        } else {
            0.0
        };
        let share_with = |has: fn(&Organism) -> bool| {
            self.organisms.iter().filter(|o| has(o)).count() as f32 / total
        };
        let mut payload = self.clades.payload(
            mean_hunting_score,
            predator_share,
            mean_predator_hunting_score,
            producer_share,
            grazer_share,
            symbiont_links / 2,
            mating_links / 2,
            infected_count,
        );
        payload.eyed_share = share_with(|o| o.body.eye_count > 0);
        payload.armored_share = share_with(|o| o.body.armor_count > 0);
        payload.rescued_spores = self.rescued_spores;
        payload.deaths = self.deaths;
        payload
    }

    pub fn view_focus(&self) -> (f32, f32, f32) {
        if self.organisms.is_empty() {
            return (0.0, 0.0, self.habitat.world_size * 0.45);
        }
        let n = self.organisms.len() as f32;
        let cx = self.organisms.iter().map(|o| o.x).sum::<f32>() / n;
        let cy = self.organisms.iter().map(|o| o.y).sum::<f32>() / n;
        let mut max_r = 120.0f32;
        for o in &self.organisms {
            let d = ((o.x - cx).powi(2) + (o.y - cy).powi(2)).sqrt() + o.body.bounding_radius;
            max_r = max_r.max(d);
        }
        (cx, cy, max_r.min(self.habitat.world_size * 0.5))
    }

    pub fn hotspot_focus(&self, selector: u32) -> (f32, f32, f32) {
        if self.organisms.is_empty() {
            return (0.0, 0.0, self.habitat.world_size * 0.35);
        }
        let mut ranked: Vec<(usize, u32)> = self
            .organisms
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let score = (o.body.cells.len() as u32) * 10
                    + (o.body.eye_count as u32 + o.body.jaw_count as u32) * 18
                    + o.kills as u32 * 20;
                (i, score)
            })
            .collect();
        ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let idx = ranked[(selector as usize) % ranked.len().min(8)].0;
        let o = &self.organisms[idx];
        (o.x, o.y, (o.body.bounding_radius * 5.2).clamp(95.0, 210.0))
    }

    /// 35-float evolutionary acoustic telemetry vector (backward compatible with `0..20` & `0..26`):
    /// `[0]` pop, `[1]` mean_health, `[2..8]` 6 hue-sector shares,
    /// `[8]` swim_activity, `[9]` bite_intensity, `[10]` shannon_diversity,
    /// `[11]` avg_cells_norm, `[12]` photo_share, `[13]` flagellum_share,
    /// `[14]` eye_share, `[15]` jaw_share, `[16]` armor_share,
    /// `[17]` neural_activity, `[18]` recent_event_pan (`-1..1`, resets to `0.0` when idle),
    /// `[19]` speciation_hue (`>= 0` when established, else `-1.0`),
    /// `[20]` division_intensity, `[21]` lysis_intensity, `[22]` deflect_intensity,
    /// `[23]` avg_depth (`0.0` surface → `1.0` benthic), `[24]` solar_level (`0.0..1.0`),
    /// `[25]` mutagen_level (`0.0..1.0`), `[26]` mean_toxin (`0.0..1.0`),
    /// `[27]` mean_camo (`0.0..1.0`), `[28]` venom_intensity (`0.0..1.0`),
    /// `[29]` infected_share (`0.0..1.0`), `[30]` mating_intensity (`0.0..1.0`),
    /// `[31]` symbiont_share (`0.0..1.0`), `[32]` territory_intensity (`0.0..1.0`),
    /// `[33]` spore_intensity (`0.0..1.0`), `[34]` mean_immunity (`0.0..1.0`).
    pub fn audio_features(&mut self) -> Vec<f32> {
        let mut out = vec![0.0f32; AUDIO_FEATURE_COUNT];
        let pop = self.organisms.len();
        out[0] = pop as f32;
        out[19] = self.clades.take_recent_speciation_hue().unwrap_or(-1.0);
        out[20] = (self.recent_divisions as f32 / 4.0).clamp(0.0, 1.0);
        out[21] = (self.recent_lysis as f32 / 3.0).clamp(0.0, 1.0);
        out[22] = (self.recent_deflect as f32 / 4.0).clamp(0.0, 1.0);
        out[24] = self.solar_level();
        out[25] = self.mutagen_level();
        out[28] = (self.recent_venom as f32 / 3.0).clamp(0.0, 1.0);
        out[30] = (self.recent_matings as f32 / 3.0).clamp(0.0, 1.0);
        out[32] = (self.recent_displays as f32 / 4.0).clamp(0.0, 1.0);
        out[33] = (self.recent_spores as f32 / 3.0).clamp(0.0, 1.0);

        if pop == 0 {
            self.recent_bites = 0;
            self.recent_divisions = 0;
            self.recent_lysis = 0;
            self.recent_deflect = 0;
            self.recent_venom = 0;
            self.recent_matings = 0;
            self.recent_displays = 0;
            self.recent_spores = 0;
            self.recent_event_pan = 0.0;
            self.has_recent_event = false;
            out[18] = 0.0;
            return out;
        }

        let half = (self.habitat.world_size * 0.5).max(1.0);
        let mut health_sum = 0.0f32;
        let mut bins = [0.0f32; 6];
        let mut spd_sum = 0.0f32;
        let mut cell_sum = 0.0f32;
        let mut photo_sum = 0.0f32;
        let mut flag_sum = 0.0f32;
        let mut eye_sum = 0.0f32;
        let mut jaw_sum = 0.0f32;
        let mut armor_sum = 0.0f32;
        let mut neural_sum = 0.0f32;
        let mut depth_sum = 0.0f32;
        let mut tox_sum = 0.0f32;
        let mut camo_sum = 0.0f32;
        let mut inf_cnt = 0.0f32;
        let mut sym_cnt = 0.0f32;
        let mut imm_sum = 0.0f32;

        for o in &self.organisms {
            health_sum += (o.energy / o.body.max_energy.max(1.0)).clamp(0.0, 1.0);
            let sec = ((o.genome.hue * 6.0).floor() as usize).min(5);
            bins[sec] += 1.0;
            spd_sum += (o.vx * o.vx + o.vy * o.vy).sqrt();
            cell_sum += o.body.cells.len() as f32;
            photo_sum += o.body.photo_count as f32;
            flag_sum += o.body.flagellum_count as f32;
            eye_sum += o.body.eye_count as f32;
            jaw_sum += o.body.jaw_count as f32;
            armor_sum += o.body.armor_count as f32;
            neural_sum += o.brain.activity();
            depth_sum += ((o.y / half) * 0.5 + 0.5).clamp(0.0, 1.0);
            tox_sum += o.genome.toxin.clamp(0.0, 1.0);
            camo_sum += o.genome.camouflage.clamp(0.0, 1.0);
            if o.infection > 0.08 {
                inf_cnt += 1.0;
            }
            if o.symbiont_id != 0 {
                sym_cnt += 1.0;
            }
            imm_sum += o.genome.immunity.clamp(0.0, 1.0);
        }

        let inv = 1.0 / pop as f32;
        out[1] = health_sum * inv;

        let mut entropy = 0.0f32;
        for i in 0..6 {
            let p = bins[i] * inv;
            out[2 + i] = p;
            if p > 1e-5 {
                entropy -= p * p.ln();
            }
        }
        let organs = (photo_sum + flag_sum + eye_sum + jaw_sum + armor_sum).max(1.0);

        out[8] = ((spd_sum * inv) / 3.2).clamp(0.0, 1.0);
        out[9] = (self.recent_bites as f32 / 5.0).clamp(0.0, 1.0);
        out[10] = (entropy / 6.0f32.ln()).clamp(0.0, 1.0);
        out[11] = ((cell_sum * inv - 2.0) / 10.0).clamp(0.0, 1.0);
        out[12] = photo_sum / organs;
        out[13] = flag_sum / organs;
        out[14] = eye_sum / organs;
        out[15] = jaw_sum / organs;
        out[16] = armor_sum / organs;
        out[17] = (neural_sum * inv).clamp(0.0, 1.0);
        out[18] = if self.has_recent_event {
            self.recent_event_pan.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        out[23] = (depth_sum * inv).clamp(0.0, 1.0);
        out[26] = (tox_sum * inv).clamp(0.0, 1.0);
        out[27] = (camo_sum * inv).clamp(0.0, 1.0);
        out[29] = (inf_cnt * inv).clamp(0.0, 1.0);
        out[31] = (sym_cnt * inv).clamp(0.0, 1.0);
        out[34] = (imm_sum * inv).clamp(0.0, 1.0);

        self.recent_bites = 0;
        self.recent_divisions = 0;
        self.recent_lysis = 0;
        self.recent_deflect = 0;
        self.recent_venom = 0;
        self.recent_matings = 0;
        self.recent_displays = 0;
        self.recent_spores = 0;
        self.recent_event_pan = 0.0;
        self.has_recent_event = false;
        out
    }
}
