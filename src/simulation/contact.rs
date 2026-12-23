//! What happens when bodies touch: latched jaws pull, overlapping cells push apart,
//! jaws within reach snap, and infection passes.

use crate::genes::CellType;
use crate::simulation::ecology::contact_transmission;
use crate::simulation::organism::{deterministic_unit_vec, GrappleState};
use crate::simulation::physics::constrain_organism_to_habitat;
use crate::simulation::predation::{BiteEvent, BITE_ENERGY_COST};
use crate::simulation::rng::FastRng;
use crate::simulation::{Organism, Simulation};
use rand::Rng;

/// Kin closer than this are not bitten, so a mother does not eat her young.
const BITE_MIN_GENETIC_DIST: f32 = 0.05;
/// A starving attacker (under a quarter of its reserves) accepts closer kin.
const STARVATION_BITE_DIST: f32 = 0.02;
/// A latched jaw loses its prey beyond this multiple of the two cells' radii.
const GRAPPLE_REACH: f32 = 2.85;
/// Infection below this level does not pass by touch.
const CONTAGIOUS: f32 = 0.14;

/// Two different organisms, both mutable. `i` must be less than `j`.
pub(crate) fn pair_mut(
    organisms: &mut [Organism],
    i: usize,
    j: usize,
) -> (&mut Organism, &mut Organism) {
    let (head, tail) = organisms.split_at_mut(j);
    (&mut head[i], &mut tail[0])
}

/// How the push between two bodies is shared: the lighter one moves more.
fn mass_shares(a: &Organism, b: &Organism) -> (f32, f32) {
    let inv_a = 1.0 / a.body.total_mass.max(0.5);
    let inv_b = 1.0 / b.body.total_mass.max(0.5);
    let sum = (inv_a + inv_b).max(1e-4);
    (inv_a / sum, inv_b / sum)
}

/// Damage of one bite by a jaw of radius `jaw_r` closing at `speed`.
fn bite_damage(jaw_r: f32, speed: f32, predation: f32, blocked: bool) -> f32 {
    let base = (5.4 + jaw_r * 0.90 + speed * 1.3) * predation;
    if blocked {
        base * 0.20
    } else {
        base
    }
}

/// The genetic distance of one touching pair, worked out at most once.
#[derive(Default)]
struct PairDistance(Option<f32>);

impl PairDistance {
    fn between(&mut self, a: &Organism, b: &Organism) -> f32 {
        *self.0.get_or_insert_with(|| {
            a.genome
                .evolutionary_distance_with_bodies(&a.body, &b.genome, &b.body)
        })
    }
}

/// The sum of a pair's cell overlaps.
#[derive(Default)]
struct Overlap {
    x: f32,
    y: f32,
    cells: u32,
}

impl Simulation {
    /// Step 5: move and separate touching bodies, then settle the bites that landed.
    pub(crate) fn resolve_collisions_and_predation(
        &mut self,
        half: f32,
        wall_limit: f32,
        tick_rng: &mut FastRng,
    ) {
        self.bite_events_buf.clear();
        for i in 0..self.organisms.len() {
            self.pull_latched_prey(i);
        }
        for i in 0..self.organisms.len() {
            for j in (i + 1)..self.organisms.len() {
                self.collide(i, j, tick_rng);
            }
        }
        // Once, after separation, and leaving `prev_world_cells` alone so motion still interpolates.
        for org in &mut self.organisms {
            constrain_organism_to_habitat(org, &self.habitat.rocks, half, wall_limit, false);
        }
        self.resolve_bites(half, tick_rng);
    }

    /// A latched jaw hauls its prey in, shakes both bodies, and chews when off cooldown.
    fn pull_latched_prey(&mut self, i: usize) {
        let Some(mut grip) = self.organisms[i].grapple else {
            return;
        };
        let Some((j, dist)) = self.reach_latched_prey(i, &grip) else {
            self.organisms[i].grapple = None;
            return;
        };
        grip.hold_ticks = grip.hold_ticks.saturating_sub(1);
        self.organisms[i].grapple = Some(grip);
        self.thrash(i, j, &grip, dist);

        let attacker = &self.organisms[i];
        let jaw = grip.att_cell as usize;
        let ready = attacker.jaw_cooldowns.get(jaw).copied().unwrap_or(0) == 0;
        if ready && attacker.energy >= BITE_ENERGY_COST {
            self.log_bite(i, j, jaw, grip.vic_cell as usize, 0.0);
        }
    }

    /// The prey a grip still holds and how far away it is, or `None` once the grip is broken.
    fn reach_latched_prey(&self, i: usize, grip: &GrappleState) -> Option<(usize, f32)> {
        let attacker = &self.organisms[i];
        let (jaw, held) = (grip.att_cell as usize, grip.vic_cell as usize);
        if attacker.energy <= 0.0 || !attacker.is_cell_alive(jaw) || grip.hold_ticks == 0 {
            return None;
        }
        let j = self.organisms.iter().position(|o| o.id == grip.victim_id)?;
        let prey = &self.organisms[j];
        if j == i || prey.energy <= 0.0 || !prey.is_cell_alive(held) {
            return None;
        }
        let (ax, ay, ar, _) = attacker.world_cells[jaw];
        let (bx, by, br, _) = prey.world_cells[held];
        let (dx, dy) = (bx - ax, by - ay);
        let dist = (dx * dx + dy * dy).sqrt();
        (dist <= (ar + br) * GRAPPLE_REACH).then_some((j, dist))
    }

    fn thrash(&mut self, i: usize, j: usize, grip: &GrappleState, dist: f32) {
        let (attacker, prey) = (&self.organisms[i], &self.organisms[j]);
        let (ax, ay, ar, _) = attacker.world_cells[grip.att_cell as usize];
        let (bx, by, br, _) = prey.world_cells[grip.vic_cell as usize];
        let (nx, ny) = if dist > 1e-3 {
            ((bx - ax) / dist, (by - ay) / dist)
        } else {
            let (jaw, held) = (grip.att_cell as u32, grip.vic_cell as u32);
            deterministic_unit_vec(attacker.id, prey.id, jaw, held)
        };
        let shake = (self.step as f32 * 1.85 + attacker.id as f32 * 0.73).sin();
        let pull = (dist - (ar + br) * 0.72).max(0.0) * 0.16;
        let (share_i, share_j) = mass_shares(attacker, prey);

        let attacker = &mut self.organisms[i];
        attacker.vx += nx * pull * share_i + -ny * shake * 0.24;
        attacker.vy += ny * pull * share_i + nx * shake * 0.24;
        attacker.omega += shake * 0.045;
        attacker.squash = (attacker.squash + shake * 0.18).clamp(-1.0, 1.0);

        let prey = &mut self.organisms[j];
        prey.vx -= nx * pull * share_j + -ny * shake * 0.42;
        prey.vy -= ny * pull * share_j + nx * shake * 0.42;
        prey.omega -= shake * 0.075;
        prey.squash = (prey.squash - shake * 0.26).clamp(-1.0, 1.0);
        prey.hurt_flash = prey.hurt_flash.max(0.32);
    }

    /// Push one pair apart if any of their cells overlap, letting jaws snap and infection pass.
    fn collide(&mut self, i: usize, j: usize, tick_rng: &mut FastRng) {
        let (a, b) = (&self.organisms[i], &self.organisms[j]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let reach = a.body.bounding_radius + b.body.bounding_radius + 2.0;
        if dx * dx + dy * dy > reach * reach {
            return;
        }
        let mut distance = PairDistance::default();
        let overlap = self.overlap(i, j, &mut distance);
        if overlap.cells == 0 {
            return;
        }
        let (a, b) = pair_mut(&mut self.organisms, i, j);
        push_apart(a, b, &overlap);
        if a.infection > CONTAGIOUS || b.infection > CONTAGIOUS {
            let kinship = distance.between(a, b);
            pass_infection(a, b, kinship, tick_rng);
        }
    }

    /// Add up how far each touching cell reaches into the other body, logging any bites.
    fn overlap(&mut self, i: usize, j: usize, distance: &mut PairDistance) -> Overlap {
        let (a, b) = (&self.organisms[i], &self.organisms[j]);
        let (rvx, rvy) = (a.vx - b.vx, a.vy - b.vy);
        let speed = (rvx * rvx + rvy * rvy).sqrt();
        let (cells_a, cells_b) = (a.world_cells.len(), b.world_cells.len());

        let mut total = Overlap::default();
        for ca in 0..cells_a {
            if !self.organisms[i].is_cell_alive(ca) {
                continue;
            }
            for cb in 0..cells_b {
                if !self.organisms[j].is_cell_alive(cb) {
                    continue;
                }
                let Some((nx, ny, depth)) = self.cell_overlap(i, j, ca, cb) else {
                    continue;
                };
                total.x += nx * depth;
                total.y += ny * depth;
                total.cells += 1;
                for (attacker, victim, jaw, struck) in [(i, j, ca, cb), (j, i, cb, ca)] {
                    if self.can_snap(attacker, jaw) {
                        let kinship = distance.between(&self.organisms[i], &self.organisms[j]);
                        if self.would_bite(attacker, kinship) {
                            self.log_bite(attacker, victim, jaw, struck, speed);
                        }
                    }
                }
            }
        }
        total
    }

    /// Direction from cell `ca` to `cb` and the depth of their overlap, if they overlap.
    fn cell_overlap(&self, i: usize, j: usize, ca: usize, cb: usize) -> Option<(f32, f32, f32)> {
        let (a, b) = (&self.organisms[i], &self.organisms[j]);
        let (ax, ay, ar, _) = a.world_cells[ca];
        let (bx, by, br, _) = b.world_cells[cb];
        let (dx, dy) = (bx - ax, by - ay);
        let d2 = dx * dx + dy * dy;
        let touching = ar + br;
        if d2 >= touching * touching {
            return None;
        }
        if d2 > 1e-4 {
            let d = d2.sqrt();
            return Some((dx / d, dy / d, touching - d));
        }
        let (ux, uy) = deterministic_unit_vec(a.id, b.id, ca as u32, cb as u32);
        Some((ux, uy, touching * 0.65))
    }

    fn can_snap(&self, attacker: usize, cell: usize) -> bool {
        let org = &self.organisms[attacker];
        org.body.cells[cell].cell_type == CellType::Jaw
            && org.jaw_cooldowns.get(cell).copied().unwrap_or(0) == 0
            && org.energy >= BITE_ENERGY_COST
    }

    fn would_bite(&self, attacker: usize, kinship: f32) -> bool {
        let org = &self.organisms[attacker];
        let starving = org.energy < org.body.max_energy * 0.25;
        kinship > BITE_MIN_GENETIC_DIST || (starving && kinship > STARVATION_BITE_DIST)
    }

    fn log_bite(&mut self, attacker: usize, victim: usize, jaw: usize, struck: usize, speed: f32) {
        let (jx, jy, jaw_r, _) = self.organisms[attacker].world_cells[jaw];
        let (px, py, _, _) = self.organisms[victim].world_cells[struck];
        let blocked = self.organisms[victim].body.cells[struck].cell_type == CellType::Armor;
        self.bite_events_buf.push(BiteEvent {
            attacker,
            victim,
            att_cell: jaw as u8,
            vic_cell: struck as u8,
            dmg: bite_damage(jaw_r, speed, self.config.predation, blocked),
            jx,
            jy,
            px,
            py,
            blocked,
        });
    }
}

fn push_apart(a: &mut Organism, b: &mut Organism, overlap: &Overlap) {
    let (share_a, share_b) = mass_shares(a, b);
    let damp = 0.42 / (overlap.cells as f32).sqrt();
    let (px, py) = (overlap.x * damp, overlap.y * damp);
    a.x -= px * share_a;
    a.y -= py * share_a;
    b.x += px * share_b;
    b.y += py * share_b;
    a.vx -= px * share_a * 0.18;
    a.vy -= py * share_a * 0.18;
    b.vx += px * share_b * 0.18;
    b.vy += py * share_b * 0.18;
}

/// Each contagious body may infect the other, judged on how things stood before either did.
fn pass_infection(a: &mut Organism, b: &mut Organism, kinship: f32, tick_rng: &mut FastRng) {
    let (load_a, strain_a) = (a.infection, a.infection_strain);
    let (load_b, strain_b) = (b.infection, b.infection_strain);
    if load_a > CONTAGIOUS {
        contact_transmission(load_a, strain_a, b, kinship, tick_rng.random::<f32>());
    }
    if load_b > CONTAGIOUS {
        contact_transmission(load_b, strain_b, a, kinship, tick_rng.random::<f32>());
    }
}
