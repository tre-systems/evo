//! What a landed bite does: energy taken, venom, cracked and torn-off cells, and the kill.

use crate::genes::CellType;
use crate::simulation::ecology::contact_transmission;
use crate::simulation::organism::{org_seed, DebrisCell, GrappleState};
use crate::simulation::rng::FastRng;
use crate::simulation::{Organism, Simulation};
use rand::Rng;
use std::f32::consts::PI;

pub(crate) const BITE_ENERGY_COST: f32 = 0.9;
const JAW_COOLDOWN_TICKS: u8 = 9;
const GRAPPLE_HOLD_TICKS: u8 = 22;
/// Share of the energy taken that the attacker keeps.
const TROPHIC_TRANSFER: f32 = 0.68;
/// Share of the energy taken that spills into the water as food.
const CARRION_SPILL_FRAC: f32 = 0.32;
/// Weaker venom than this, after the attacker's resistance, does nothing.
const VENOM_STINGS: f32 = 0.14;
/// Venom stronger than this makes the attacker let go.
const VENOM_REPELS: f32 = 0.28;
/// Genetic distance assumed when a bite carries infection from prey to attacker.
const BITE_INFECTION_DIST: f32 = 0.22;

/// A jaw closing on another body's cell, logged during contact and settled afterwards.
pub(crate) struct BiteEvent {
    pub attacker: usize,
    pub victim: usize,
    pub att_cell: u8,
    pub vic_cell: u8,
    pub dmg: f32,
    /// Position of the jaw.
    pub jx: f32,
    pub jy: f32,
    /// Position of the cell it struck.
    pub px: f32,
    pub py: f32,
    pub blocked: bool,
}

/// Where a bite landed and which way it points, from jaw to prey.
struct Impact {
    x: f32,
    y: f32,
    nx: f32,
    ny: f32,
    /// Direction with a little scatter, so repeated bites do not draw the same burst.
    angle: f32,
    victim_hue: f32,
}

/// Share of the damage that each kind of cell takes.
fn cell_durability(ctype: CellType) -> f32 {
    match ctype {
        CellType::Armor => 0.24,
        CellType::Core => 0.52,
        CellType::Jaw => 0.78,
        CellType::Photo | CellType::Eye | CellType::Flagellum => 1.0,
    }
}

/// Cell `ci` of `org`, torn loose and tumbling roughly along `(dir_x, dir_y)`.
fn make_debris_cell(
    org: &Organism,
    ci: usize,
    (dir_x, dir_y): (f32, f32),
    speed: f32,
    rng: &mut FastRng,
) -> DebrisCell {
    let (x, y, radius, angle) = org.world_cells[ci];
    let [r, g, b] = org.genome.lineage_linear_rgb();
    let spin_sign = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
    let spread: f32 = rng.random_range(-0.65..0.65);
    let (cs, sn) = (spread.cos(), spread.sin());
    let dx = dir_x * cs - dir_y * sn;
    let dy = dir_x * sn + dir_y * cs;
    DebrisCell {
        prev_x: x,
        prev_y: y,
        x,
        y,
        vx: org.vx * 0.35 + dx * speed,
        vy: org.vy * 0.35 + dy * speed,
        radius,
        angle,
        omega: org.omega * 0.4 + spin_sign * rng.random_range(0.10..0.28),
        r,
        g,
        b,
        cell_type: org.body.cells[ci].cell_type.as_f32(),
        seed: org_seed(org.id.wrapping_mul(31).wrapping_add(ci as u32)),
        age: 0,
        max_age: rng.random_range(50..96),
        toxin: org.genome.toxin,
        camouflage: org.genome.camouflage,
        infection: org.infection,
        sinks: false,
    }
}

/// Break every intact cell off a dying body, thrown outward from its centre.
fn shatter(prey: &mut Organism, impact: &Impact, rng: &mut FastRng) -> Vec<DebrisCell> {
    let mut pieces = Vec::new();
    for ci in 0..prey.cell_hp.len() {
        if prey.cell_hp[ci] <= 0.0 {
            continue;
        }
        prey.cell_hp[ci] = 0.0;
        let (cx, cy, _, _) = prey.world_cells[ci];
        let (rx, ry) = (cx - prey.x, cy - prey.y);
        let rd = (rx * rx + ry * ry).sqrt();
        let (ox, oy) = if rd > 0.5 {
            (rx / rd, ry / rd)
        } else {
            (impact.nx, impact.ny)
        };
        let outward = (ox * 0.72 + impact.nx * 0.28, oy * 0.72 + impact.ny * 0.28);
        let speed = rng.random_range(1.4..3.2);
        pieces.push(make_debris_cell(prey, ci, outward, speed, rng));
    }
    pieces
}

/// Throw the cells `severed` from a living body back toward the jaw.
fn tear_loose(
    prey: &Organism,
    severed: &[usize],
    impact: &Impact,
    rng: &mut FastRng,
) -> Vec<DebrisCell> {
    let mut pieces = Vec::with_capacity(severed.len());
    for &ci in severed {
        let speed = rng.random_range(1.6..3.1);
        let dir = (
            -impact.nx * 0.35 + rng.random_range(-0.6..0.6),
            -impact.ny * 0.35 + rng.random_range(-0.6..0.6),
        );
        pieces.push(make_debris_cell(prey, ci, dir, speed, rng));
    }
    pieces
}

impl Simulation {
    /// Settle this tick's logged bites in order, so an earlier one can prevent a later one.
    pub(crate) fn resolve_bites(&mut self, half: f32, tick_rng: &mut FastRng) {
        let bites = std::mem::take(&mut self.bite_events_buf);
        for bite in &bites {
            if self.start_bite(bite) {
                self.settle_bite(bite, half, tick_rng);
            }
        }
        self.bite_events_buf = bites;
    }

    /// Spend the attacker's energy and cooldown, or return false if the bite can no longer happen.
    fn start_bite(&mut self, bite: &BiteEvent) -> bool {
        let prey = &self.organisms[bite.victim];
        if prey.energy <= 0.0 || !prey.is_cell_alive(bite.vic_cell as usize) {
            return false;
        }
        let attacker = &mut self.organisms[bite.attacker];
        let jaw = bite.att_cell as usize;
        if attacker.energy < BITE_ENERGY_COST || !attacker.is_cell_alive(jaw) {
            return false;
        }
        if let Some(cooldown) = attacker.jaw_cooldowns.get_mut(jaw) {
            if *cooldown > 0 {
                return false;
            }
            *cooldown = JAW_COOLDOWN_TICKS;
        }
        attacker.energy -= BITE_ENERGY_COST;
        true
    }

    fn settle_bite(&mut self, bite: &BiteEvent, half: f32, tick_rng: &mut FastRng) {
        let stolen = self.drain_prey(bite);
        self.catch_infection_from_prey(bite, tick_rng);
        let venom = self.venom_felt(bite);
        self.feed_attacker(bite, stolen, venom);
        let impact = self.impact_of(bite);
        if venom > 0.0 {
            self.sting_attacker(bite, &impact, venom);
        }
        let cell_broke = self.crack_cell(bite);

        if !bite.blocked {
            self.recent_bites += 1;
        }
        self.recent_event_pan = (impact.x / half).clamp(-1.0, 1.0);
        self.has_recent_event = true;

        let core_broke = cell_broke && bite.vic_cell == 0;
        let repelled = venom > VENOM_REPELS;
        if core_broke || self.organisms[bite.victim].energy <= 0.0 {
            self.kill(bite, &impact, tick_rng);
        } else if bite.blocked {
            self.recent_deflect += 1;
            self.organisms[bite.attacker].grapple = None;
            self.add_effect(impact.x, impact.y, 15.0, impact.angle, 14, 5.0, 0.72);
        } else if cell_broke {
            self.tear_off(bite, &impact, repelled, tick_rng);
        } else {
            self.latch_on(bite, &impact, repelled);
            self.spill(bite, &impact, stolen * CARRION_SPILL_FRAC, tick_rng);
        }
    }

    /// Take energy from the prey and return how much. A symbiont softens the blow.
    fn drain_prey(&mut self, bite: &BiteEvent) -> f32 {
        let prey = &mut self.organisms[bite.victim];
        let shield = if prey.symbiont_id != 0 { 0.84 } else { 1.0 };
        let stolen = (bite.dmg * shield).min(prey.energy.max(0.0));
        prey.energy -= stolen;
        stolen
    }

    fn catch_infection_from_prey(&mut self, bite: &BiteEvent, tick_rng: &mut FastRng) {
        let prey = &self.organisms[bite.victim];
        let (load, strain) = (prey.infection, prey.infection_strain);
        if load > 0.12 && !bite.blocked {
            let roll = tick_rng.random::<f32>();
            let attacker = &mut self.organisms[bite.attacker];
            contact_transmission(load, strain, attacker, BITE_INFECTION_DIST, roll);
        }
    }

    /// The prey's venom left after the attacker's resistance, or zero if too weak to matter.
    fn venom_felt(&self, bite: &BiteEvent) -> f32 {
        let toxin = self.organisms[bite.victim].genome.toxin.clamp(0.0, 1.0);
        let resist = self.organisms[bite.attacker].genome.toxin_resist;
        let venom = (toxin - resist.clamp(0.0, 1.0) * 0.88).max(0.0);
        if bite.blocked || venom <= VENOM_STINGS {
            0.0
        } else {
            venom
        }
    }

    fn feed_attacker(&mut self, bite: &BiteEvent, stolen: f32, venom: f32) {
        let digested = if venom > 0.0 {
            (1.0 - venom * 0.65).max(0.20)
        } else {
            1.0
        };
        let gained = stolen * TROPHIC_TRANSFER * digested;
        let attacker = &mut self.organisms[bite.attacker];
        attacker.energy = (attacker.energy + gained).min(attacker.body.max_energy);
        attacker.bite_energy_gained += gained;
        attacker.bite_flash = 1.0;
        attacker.squash = (attacker.squash + 0.72).clamp(-1.0, 1.0);
    }

    fn impact_of(&self, bite: &BiteEvent) -> Impact {
        let (attacker, prey) = (&self.organisms[bite.attacker], &self.organisms[bite.victim]);
        let toward = (bite.py - bite.jy).atan2(bite.px - bite.jx);
        let hash = self.effect_nonce.wrapping_mul(0x9E37_79B9)
            ^ attacker.id.wrapping_mul(0x85EB_CA6B)
            ^ prey.id;
        let jitter = (((hash & 0xFFFF) as f32 / 65535.0) - 0.5) * 0.60;
        Impact {
            x: (bite.jx + bite.px) * 0.5,
            y: (bite.jy + bite.py) * 0.5,
            nx: toward.cos(),
            ny: toward.sin(),
            angle: toward + jitter,
            victim_hue: prey.genome.hue,
        }
    }

    fn sting_attacker(&mut self, bite: &BiteEvent, impact: &Impact, venom: f32) {
        let attacker = &mut self.organisms[bite.attacker];
        let poison = venom * (8.5 + 5.0 * venom);
        attacker.energy = (attacker.energy - poison).max(0.0);
        attacker.hurt_flash = (attacker.hurt_flash + venom).min(1.0);
        attacker.squash = (attacker.squash - 0.65 * venom).clamp(-1.0, 1.0);
        attacker.vx -= impact.nx * 0.45 * venom;
        attacker.vy -= impact.ny * 0.45 * venom;
        if venom > VENOM_REPELS {
            attacker.grapple = None;
        }
        self.recent_venom += 1;
        let size = 20.0 + venom * 18.0;
        self.add_effect(impact.x, impact.y, size, impact.angle + PI, 28, 8.0, 0.28);
    }

    /// Damage the struck cell and return whether it broke.
    fn crack_cell(&mut self, bite: &BiteEvent) -> bool {
        let prey = &mut self.organisms[bite.victim];
        let ci = bite.vic_cell as usize;
        let damage = (bite.dmg * 0.068) * cell_durability(prey.body.cells[ci].cell_type);
        prey.cell_hp.get_mut(ci).is_none_or(|hp| {
            *hp = (*hp - damage).max(0.0);
            *hp <= 0.0
        })
    }

    fn kill(&mut self, bite: &BiteEvent, impact: &Impact, tick_rng: &mut FastRng) {
        let attacker = &mut self.organisms[bite.attacker];
        attacker.kills = attacker.kills.saturating_add(1);
        attacker.grapple = None;
        self.recent_lysis += 1;

        let prey = &mut self.organisms[bite.victim];
        prey.energy = 0.0;
        let (x, y, infected) = (prey.x, prey.y, prey.infection > 0.18);
        let size = (prey.body.bounding_radius * 2.25).clamp(26.0, 68.0);
        for piece in shatter(prey, impact, tick_rng) {
            let (px, py, heading) = (piece.x, piece.y, piece.vy.atan2(piece.vx));
            self.add_debris(piece);
            self.add_effect(px, py, 18.0, heading, 22, 0.0, impact.victim_hue);
        }
        self.habitat.deposit_alarm_plume(x, y, 1.4);
        self.add_effect(x, y, size, impact.angle, 40, 7.0, impact.victim_hue);
        if infected {
            self.add_effect(x, y, size * 0.85, impact.angle, 34, 9.0, 0.28);
            self.recent_spores = self.recent_spores.saturating_add(1);
        }
    }

    /// Rip the broken cell, and everything that grew from it, off prey that is still alive.
    fn tear_off(
        &mut self,
        bite: &BiteEvent,
        impact: &Impact,
        repelled: bool,
        tick_rng: &mut FastRng,
    ) {
        let prey = &mut self.organisms[bite.victim];
        let severed = prey.sever_cell_subtree(bite.vic_cell as usize);
        let pieces = tear_loose(prey, &severed, impact, tick_rng);
        prey.hurt_flash = 1.0;
        prey.squash = (prey.squash - 0.95).clamp(-1.0, 1.0);
        prey.vx += impact.nx * 0.75;
        prey.vy += impact.ny * 0.75;
        let next_cell = (0..prey.cell_hp.len())
            .rev()
            .find(|&ci| prey.is_cell_alive(ci));

        let meal = (severed.len() as f32 * 3.8).min(12.0);
        let attacker = &mut self.organisms[bite.attacker];
        attacker.energy = (attacker.energy + meal).min(attacker.body.max_energy);
        attacker.bite_energy_gained += meal;
        attacker.vx -= impact.nx * 0.30;
        attacker.vy -= impact.ny * 0.30;

        for piece in pieces {
            let (x, y, heading) = (piece.x, piece.y, piece.vy.atan2(piece.vx));
            self.add_debris(piece);
            self.add_effect(x, y, 22.0, heading, 28, 7.0, impact.victim_hue);
            self.add_effect(x, y, 24.0, heading, 24, 0.0, impact.victim_hue);
            self.habitat.spawn_carrion(x, y, 5.5, tick_rng);
        }
        self.habitat.deposit_alarm_plume(impact.x, impact.y, 0.95);
        self.recent_lysis += 1;

        self.organisms[bite.attacker].grapple = next_cell
            .filter(|_| !repelled)
            .map(|cell| self.grip(bite, cell as u8));
    }

    /// Hold on to prey that survived the bite, unless its venom drives the jaw off.
    fn latch_on(&mut self, bite: &BiteEvent, impact: &Impact, repelled: bool) {
        if !repelled {
            self.organisms[bite.attacker].grapple = Some(self.grip(bite, bite.vic_cell));
        }
        let prey = &mut self.organisms[bite.victim];
        prey.hurt_flash = 1.0;
        prey.squash = (prey.squash - 0.80).clamp(-1.0, 1.0);
        prey.vx += impact.nx * 0.42;
        prey.vy += impact.ny * 0.42;
        let attacker = &mut self.organisms[bite.attacker];
        attacker.vx += impact.nx * 0.16;
        attacker.vy += impact.ny * 0.16;
    }

    fn grip(&self, bite: &BiteEvent, vic_cell: u8) -> GrappleState {
        GrappleState {
            victim_id: self.organisms[bite.victim].id,
            att_cell: bite.att_cell,
            vic_cell,
            hold_ticks: GRAPPLE_HOLD_TICKS,
        }
    }

    /// Release the scent and spilled food of a wound, and draw the strand from prey to jaw.
    fn spill(&mut self, bite: &BiteEvent, impact: &Impact, spilled: f32, tick_rng: &mut FastRng) {
        self.habitat.deposit_alarm_plume(impact.x, impact.y, 0.55);
        if spilled >= 3.2 {
            self.habitat
                .spawn_carrion(impact.x, impact.y, spilled, tick_rng);
        }
        let hue = impact.victim_hue;
        self.add_effect(impact.x, impact.y, 22.0, impact.angle, 24, 0.0, hue);
        let attacker_id = self.organisms[bite.attacker].id;
        let prey_id = self.organisms[bite.victim].id;
        self.add_effect_tracked(
            bite.px,
            bite.py,
            bite.jx,
            bite.jy,
            20,
            6.0,
            hue,
            prey_id,
            bite.vic_cell,
            attacker_id,
            bite.att_cell,
        );
    }
}
