//! Lossless, bit-exact deterministic snapshot export and restore.
//!
//! Captures the full simulation state (seed, tick, RNG nonces, config, habitat
//! terrain/nutrients/plumes, all organisms with live CTRNN states, clade
//! registry, fossils, transient effects, and tumbling debris) so restoring a
//! snapshot resumes the exact timeline bit-for-bit.

use crate::brain::BrainState;
use crate::config::{SimulationConfig, MAX_POPULATION_LIMIT};
use crate::genes::Genome;
use crate::habitat::Habitat;
use crate::simulation::clades::{CladeRegistry, CladeRegistrySnap};
use crate::simulation::kinship::Kin;
use crate::simulation::organism::{DebrisCell, Effect, GrappleState, Organism, PendingChild};
use crate::simulation::{Simulation, DEBRIS_CAP, EFFECT_CAP};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const SNAPSHOT_SCHEMA_VERSION: u32 = 2;
pub const MAX_SNAPSHOT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct PendingChildSnap {
    genome: Genome,
    structural: bool,
    ticks: u16,
}

#[derive(Serialize, Deserialize)]
struct OrganismSnap {
    id: u32,
    clade_id: u32,
    parent_clade: u32,
    #[serde(default)]
    parents: [u32; 2],
    generation: u32,
    x: f32,
    y: f32,
    prev_x: f32,
    prev_y: f32,
    heading: f32,
    prev_heading: f32,
    vx: f32,
    vy: f32,
    omega: f32,
    energy: f32,
    age: u32,
    max_age: u32,
    birth_age: u32,
    repro_cooldown: u32,
    offspring_count: u16,
    kills: u16,
    bite_flash: f32,
    hurt_flash: f32,
    squash: f32,
    bite_energy_gained: f32,
    photo_energy_gained: f32,
    forage_energy_gained: f32,
    genome: Genome,
    brain: BrainState,
    jaw_cooldowns: Vec<u8>,
    cell_hp: Vec<f32>,
    cell_bud: Vec<f32>,
    grapple: Option<GrappleState>,
    pending_child: Option<PendingChildSnap>,
    world_cells: Vec<(f32, f32, f32, f32)>,
    prev_world_cells: Vec<(f32, f32)>,
    #[serde(default)]
    infection: f32,
    #[serde(default)]
    infection_strain: u8,
    #[serde(default)]
    mating_display: f32,
    #[serde(default)]
    mate_partner_id: u32,
    #[serde(default)]
    mate_bond_ticks: u8,
    #[serde(default)]
    home_x: Option<f32>,
    #[serde(default)]
    home_y: Option<f32>,
    #[serde(default)]
    territory_intensity: f32,
    #[serde(default)]
    symbiont_id: u32,
    #[serde(default)]
    symbiosis_link: f32,
}

#[derive(Serialize, Deserialize)]
struct SimulationSnapshot {
    version: u32,
    seed: u64,
    step: u32,
    next_org_id: u32,
    action_nonce: u64,
    effect_nonce: u32,
    solar_dim_ticks: u32,
    mutagen_ticks: u32,
    config: SimulationConfig,
    habitat: Habitat,
    clades: CladeRegistrySnap,
    founder_genome: Genome,
    founder_clade_id: u32,
    starter_genomes: Vec<(u32, Genome)>,
    organisms: Vec<OrganismSnap>,
    effects: Vec<Effect>,
    debris: Vec<DebrisCell>,
}

fn check_genome_finite(g: &Genome) -> bool {
    g.hue.is_finite()
        && g.neural_mutation_rate.is_finite()
        && g.offspring_share.is_finite()
        && g.toxin.is_finite()
        && g.toxin_resist.is_finite()
        && g.camouflage.is_finite()
        && g.immunity.is_finite()
        && g.lifespan_gene.is_finite()
        && g.sexual_affinity.is_finite()
        && g.display_trait.is_finite()
        && g.aggression.is_finite()
        && g.symbiosis.is_finite()
        && g.body.core_radius.is_finite()
        && g.body
            .modules
            .iter()
            .all(|m| m.angle.is_finite() && m.radius.is_finite() && m.phase.is_finite())
        && g.brain.cpg_freq.is_finite()
        && g.brain.b_h.iter().all(|v| v.is_finite())
        && g.brain.b_o.iter().all(|v| v.is_finite())
        && g.brain.leak.iter().all(|v| v.is_finite())
        && g.brain.w_ih.iter().flatten().all(|v| v.is_finite())
        && g.brain.w_hh.iter().flatten().all(|v| v.is_finite())
        && g.brain.w_ho.iter().flatten().all(|v| v.is_finite())
        && g.brain.w_io.iter().flatten().all(|v| v.is_finite())
}

fn restore_organism(snap: OrganismSnap) -> Result<Organism, String> {
    if snap.id == 0 {
        return Err("Snapshot organism id must be non-zero".to_string());
    }
    if !check_genome_finite(&snap.genome) {
        return Err("Snapshot organism genome contains non-finite numbers".to_string());
    }
    if !snap.x.is_finite()
        || !snap.y.is_finite()
        || !snap.prev_x.is_finite()
        || !snap.prev_y.is_finite()
        || !snap.heading.is_finite()
        || !snap.prev_heading.is_finite()
        || !snap.vx.is_finite()
        || !snap.vy.is_finite()
        || !snap.omega.is_finite()
        || !snap.energy.is_finite()
        || !snap.bite_flash.is_finite()
        || !snap.hurt_flash.is_finite()
        || !snap.squash.is_finite()
        || !snap.bite_energy_gained.is_finite()
        || !snap.photo_energy_gained.is_finite()
        || !snap.forage_energy_gained.is_finite()
        || !snap.brain.cpg_phase.is_finite()
        || snap.brain.inputs.iter().any(|v| !v.is_finite())
        || snap.brain.hidden.iter().any(|v| !v.is_finite())
        || snap.brain.outputs.iter().any(|v| !v.is_finite())
        || !snap.infection.is_finite()
        || !snap.mating_display.is_finite()
        || !snap.territory_intensity.is_finite()
        || !snap.symbiosis_link.is_finite()
        || snap.home_x.is_some_and(|v| !v.is_finite())
        || snap.home_y.is_some_and(|v| !v.is_finite())
    {
        return Err("Snapshot organism state contains non-finite numbers".to_string());
    }

    let body = snap.genome.body.express();
    let n = body.cells.len();
    if snap.cell_hp.len() != n
        || snap.cell_bud.len() != n
        || snap.jaw_cooldowns.len() != n
        || snap.world_cells.len() != n
        || snap.prev_world_cells.len() != n
    {
        return Err("Snapshot organism cell vector length mismatch".to_string());
    }
    if snap.cell_hp.iter().any(|v| !v.is_finite())
        || snap.cell_bud.iter().any(|v| !v.is_finite())
        || snap.world_cells.iter().any(|&(a, b, c, d)| {
            !a.is_finite() || !b.is_finite() || !c.is_finite() || !d.is_finite()
        })
        || snap
            .prev_world_cells
            .iter()
            .any(|&(a, b)| !a.is_finite() || !b.is_finite())
    {
        return Err("Snapshot organism cell data contains non-finite numbers".to_string());
    }
    if let Some(ref g) = snap.grapple {
        if g.att_cell as usize >= n {
            return Err("Snapshot grapple cell index out of bounds".to_string());
        }
    }
    let pending_child = match snap.pending_child {
        Some(pc) => {
            if !check_genome_finite(&pc.genome) {
                return Err("Snapshot pending_child genome invalid".to_string());
            }
            let pc_body = pc.genome.body.express();
            Some(Box::new(PendingChild {
                genome: pc.genome,
                body: pc_body,
                structural: pc.structural,
                ticks: pc.ticks,
            }))
        }
        None => None,
    };

    Ok(Organism {
        id: snap.id,
        clade_id: snap.clade_id,
        parent_clade: snap.parent_clade,
        parents: snap.parents,
        generation: snap.generation,
        x: snap.x,
        y: snap.y,
        prev_x: snap.prev_x,
        prev_y: snap.prev_y,
        heading: snap.heading,
        prev_heading: snap.prev_heading,
        vx: snap.vx,
        vy: snap.vy,
        omega: snap.omega,
        energy: snap.energy.clamp(0.0, body.max_energy),
        age: snap.age,
        max_age: snap.max_age.max(1),
        birth_age: snap.birth_age,
        repro_cooldown: snap.repro_cooldown,
        offspring_count: snap.offspring_count,
        kills: snap.kills,
        bite_flash: snap.bite_flash,
        hurt_flash: snap.hurt_flash,
        squash: snap.squash,
        bite_energy_gained: snap.bite_energy_gained,
        photo_energy_gained: snap.photo_energy_gained,
        forage_energy_gained: snap.forage_energy_gained,
        genome: snap.genome,
        body,
        brain: snap.brain,
        jaw_cooldowns: snap.jaw_cooldowns,
        cell_hp: snap.cell_hp,
        cell_bud: snap.cell_bud,
        grapple: snap.grapple,
        pending_child,
        world_cells: snap.world_cells,
        prev_world_cells: snap.prev_world_cells,
        infection: snap.infection.clamp(0.0, 1.0),
        infection_strain: snap.infection_strain.min(3),
        mating_display: snap.mating_display.clamp(0.0, 1.0),
        mate_partner_id: snap.mate_partner_id,
        mate_bond_ticks: snap.mate_bond_ticks,
        home_x: snap.home_x.unwrap_or(snap.x),
        home_y: snap.home_y.unwrap_or(snap.y),
        territory_intensity: snap.territory_intensity.clamp(0.0, 1.0),
        symbiont_id: snap.symbiont_id,
        symbiosis_link: snap.symbiosis_link.clamp(0.0, 1.0),
    })
}

impl Simulation {
    /// Export the complete simulation state as versioned lossless JSON.
    pub fn export_snapshot_json(&self) -> Result<String, String> {
        let organisms = self
            .organisms
            .iter()
            .map(|o| OrganismSnap {
                id: o.id,
                clade_id: o.clade_id,
                parent_clade: o.parent_clade,
                parents: o.parents,
                generation: o.generation,
                x: o.x,
                y: o.y,
                prev_x: o.prev_x,
                prev_y: o.prev_y,
                heading: o.heading,
                prev_heading: o.prev_heading,
                vx: o.vx,
                vy: o.vy,
                omega: o.omega,
                energy: o.energy,
                age: o.age,
                max_age: o.max_age,
                birth_age: o.birth_age,
                repro_cooldown: o.repro_cooldown,
                offspring_count: o.offspring_count,
                kills: o.kills,
                bite_flash: o.bite_flash,
                hurt_flash: o.hurt_flash,
                squash: o.squash,
                bite_energy_gained: o.bite_energy_gained,
                photo_energy_gained: o.photo_energy_gained,
                forage_energy_gained: o.forage_energy_gained,
                genome: o.genome.clone(),
                brain: o.brain.clone(),
                jaw_cooldowns: o.jaw_cooldowns.clone(),
                cell_hp: o.cell_hp.clone(),
                cell_bud: o.cell_bud.clone(),
                grapple: o.grapple,
                pending_child: o.pending_child.as_ref().map(|pc| PendingChildSnap {
                    genome: pc.genome.clone(),
                    structural: pc.structural,
                    ticks: pc.ticks,
                }),
                world_cells: o.world_cells.clone(),
                prev_world_cells: o.prev_world_cells.clone(),
                infection: o.infection,
                infection_strain: o.infection_strain,
                mating_display: o.mating_display,
                mate_partner_id: o.mate_partner_id,
                mate_bond_ticks: o.mate_bond_ticks,
                home_x: Some(o.home_x),
                home_y: Some(o.home_y),
                territory_intensity: o.territory_intensity,
                symbiont_id: o.symbiont_id,
                symbiosis_link: o.symbiosis_link,
            })
            .collect();

        let snap = SimulationSnapshot {
            version: SNAPSHOT_SCHEMA_VERSION,
            seed: self.seed,
            step: self.step,
            next_org_id: self.next_org_id,
            action_nonce: self.action_nonce,
            effect_nonce: self.effect_nonce,
            solar_dim_ticks: self.solar_dim_ticks,
            mutagen_ticks: self.mutagen_ticks,
            config: self.config.clone(),
            habitat: self.habitat.clone(),
            clades: self.clades.export_state(),
            founder_genome: self.founder_genome.clone(),
            founder_clade_id: self.founder_clade_id,
            starter_genomes: self.starter_genomes.clone(),
            organisms,
            effects: self.effects.iter().cloned().collect(),
            debris: self.debris.iter().cloned().collect(),
        };

        serde_json::to_string(&snap).map_err(|e| format!("Snapshot encode failed: {e}"))
    }

    /// Restore a simulation from a versioned JSON snapshot produced by
    /// [`Simulation::export_snapshot_json`], validating all invariants and sizes.
    pub fn from_snapshot_json(json: &str) -> Result<Self, String> {
        if json.len() > MAX_SNAPSHOT_BYTES {
            return Err("Snapshot exceeds 8 MB size limit".to_string());
        }
        let mut snap: SimulationSnapshot =
            serde_json::from_str(json).map_err(|e| format!("Snapshot parse failed: {e}"))?;
        if snap.version != 1 && snap.version != SNAPSHOT_SCHEMA_VERSION {
            return Err(format!("Unsupported snapshot version: {}", snap.version));
        }
        snap.config.sanitize();
        if snap.organisms.len() > MAX_POPULATION_LIMIT {
            return Err("Snapshot organism count exceeds limit".to_string());
        }
        if snap.effects.len() > EFFECT_CAP * 2 || snap.debris.len() > DEBRIS_CAP * 2 {
            return Err("Snapshot transient buffer count exceeds safe bounds".to_string());
        }
        if !check_genome_finite(&snap.founder_genome)
            || snap
                .starter_genomes
                .iter()
                .any(|(_, g)| !check_genome_finite(g))
        {
            return Err("Snapshot founder genome contains non-finite numbers".to_string());
        }
        snap.habitat.rehydrate()?;
        if snap.effects.iter().any(|e| {
            !e.x.is_finite()
                || !e.y.is_finite()
                || !e.aux_x.is_finite()
                || !e.aux_y.is_finite()
                || !e.kind.is_finite()
                || !e.hue.is_finite()
                || e.max_age == 0
        }) || snap.debris.iter().any(|d| {
            !d.x.is_finite()
                || !d.y.is_finite()
                || !d.prev_x.is_finite()
                || !d.prev_y.is_finite()
                || !d.vx.is_finite()
                || !d.vy.is_finite()
                || !d.radius.is_finite()
                || !d.angle.is_finite()
                || !d.omega.is_finite()
                || !d.r.is_finite()
                || !d.g.is_finite()
                || !d.b.is_finite()
                || !d.cell_type.is_finite()
                || !d.seed.is_finite()
                || !d.toxin.is_finite()
                || !d.camouflage.is_finite()
                || !d.infection.is_finite()
        }) {
            return Err("Snapshot effect/debris data contains invalid numbers".to_string());
        }

        let mut organisms = Vec::with_capacity(snap.organisms.len());
        for os in snap.organisms {
            organisms.push(restore_organism(os)?);
        }

        let mut kin = Kin::default();
        for o in &organisms {
            kin.births.record(o.id, o.parents);
        }

        let mut clades = CladeRegistry::from_state(snap.clades);
        clades.recount_live(
            organisms
                .iter()
                .map(|o| (o.clade_id, o.genome.is_reintroduced_ancestor)),
        );

        let cap = snap.config.max_population.max(organisms.len());
        let mut effects = VecDeque::with_capacity(EFFECT_CAP);
        for e in snap.effects.into_iter().take(EFFECT_CAP) {
            effects.push_back(e);
        }
        let mut debris = VecDeque::with_capacity(DEBRIS_CAP);
        for d in snap.debris.into_iter().take(DEBRIS_CAP) {
            debris.push_back(d);
        }

        Ok(Self {
            organisms,
            habitat: snap.habitat,
            clades,
            config: snap.config,
            seed: snap.seed,
            step: snap.step,
            next_org_id: snap.next_org_id.max(1),
            action_nonce: snap.action_nonce,
            effect_nonce: snap.effect_nonce,
            effects,
            debris,
            founder_genome: snap.founder_genome,
            founder_clade_id: snap.founder_clade_id,
            starter_genomes: snap.starter_genomes,
            solar_dim_ticks: snap.solar_dim_ticks,
            mutagen_ticks: snap.mutagen_ticks,
            inspected_id: None,
            highlighted_clade: None,
            voice_glow: Vec::new(),
            recent_bites: 0,
            recent_divisions: 0,
            recent_lysis: 0,
            recent_deflect: 0,
            recent_venom: 0,
            recent_matings: 0,
            recent_displays: 0,
            recent_spores: 0,
            rescued_spores: 0,
            deaths: Default::default(),
            kin,
            recent_event_pan: 0.0,
            has_recent_event: false,
            proxies_buf: Vec::with_capacity(cap),
            evals_buf: Vec::with_capacity(cap),
            consumed_buf: Vec::with_capacity(380),
            bite_events_buf: Vec::with_capacity(64),
            repro_order_buf: Vec::with_capacity(cap),
            newborns_buf: Vec::with_capacity(cap),
            new_effects_buf: Vec::with_capacity(64),
            org_index_buf: Vec::with_capacity(cap),
        })
    }
}
