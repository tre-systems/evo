//! Two-parent young: display, choosing a partner, the courtship dance, and the birth.

use crate::genes::ExpressedBody;
use crate::simulation::contact::pair_mut;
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
/// Ticks a pair must stay together before they breed.
const MATE_BOND_REQUIRED: u8 = 16;
/// Ticks before either parent can breed again.
const MATING_COOLDOWN: u32 = 48;
/// Bodies further apart than this do not pair, which keeps ways of life from blending together.
const MAX_MATE_DISTANCE: f32 = 0.28;

/// A birth to draw once every pair has been handled.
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

/// What each parent pays, and the energy the young one starts with.
struct BirthBudget {
    from_a: f32,
    from_b: f32,
    child: f32,
}

fn is_fertile(org: &Organism) -> bool {
    org.repro_cooldown == 0
        && org.energy / org.body.max_energy.max(1.0) >= 0.44
        && org.age >= 70
        && org.infection < 0.72
        && org.genome.sexual_affinity >= 0.25
}

fn is_courting(org: &Organism) -> bool {
    org.mating_display >= 0.18 && org.mate_partner_id == 0
}

fn stop_courting(org: &mut Organism) {
    org.mate_partner_id = 0;
    org.mate_bond_ticks = 0;
}

fn separation(a: &Organism, b: &Organism) -> (f32, f32, f32) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    (dx, dy, dx * dx + dy * dy)
}

/// How attractive `b` is to `a`: brighter and nearer is better. `None` if they cannot pair.
fn attraction(a: &Organism, b: &Organism) -> Option<f32> {
    let (_, _, d2) = separation(a, b);
    let reach = a.body.bounding_radius + b.body.bounding_radius + 54.0;
    if d2 > reach * reach {
        return None;
    }
    let distance = a
        .genome
        .evolutionary_distance_with_bodies(&a.body, &b.genome, &b.body);
    if distance > MAX_MATE_DISTANCE {
        return None;
    }
    Some((0.5 + b.genome.display_trait) / d2.sqrt().max(8.0))
}

/// Draw a bonded pair together with a slight curl, so they circle each other.
fn dance(a: &mut Organism, b: &mut Organism) {
    let (dx, dy, d2) = separation(a, b);
    let dist = d2.sqrt();
    let (nx, ny) = (dx / dist.max(1.0), dy / dist.max(1.0));
    let pull = (dist - 18.0) * 0.0055;
    a.vx += nx * pull - ny * 0.045;
    a.vy += ny * pull + nx * 0.045;
    b.vx -= nx * pull - ny * 0.045;
    b.vy -= ny * pull + nx * 0.045;
}

fn parent_surplus(org: &Organism) -> f32 {
    let reserve = post_mitosis_reserve(
        org.body.base_upkeep,
        org.body.max_energy,
        PARENT_RESERVE_TICKS,
        MIN_PARENT_RESERVE,
    );
    (org.energy - reserve).max(0.0)
}

/// Split the cost of a young one in proportion to what each parent can spare, creating no
/// energy. `None` if together they cannot afford it.
fn birth_budget(a: &Organism, b: &Organism, child: &ExpressedBody) -> Option<BirthBudget> {
    let reserve = post_mitosis_reserve(
        child.base_upkeep,
        child.max_energy,
        CHILD_RESERVE_TICKS,
        MIN_CHILD_RESERVE,
    );
    let (spare_a, spare_b) = (parent_surplus(a), parent_surplus(b));
    let spare = spare_a + spare_b;
    let cost = child.repro_cost;
    if spare < cost + reserve {
        return None;
    }
    let share_a = if spare > 0.0 { spare_a / spare } else { 0.5 };
    let wanted = (cost + ((spare - cost) * 0.50).max(reserve)).min(spare);
    let offered_a = (wanted * share_a).min(spare_a);
    let offered_b = (wanted - offered_a).min(spare_b);
    let energy = (offered_a + offered_b - cost).clamp(reserve, child.max_energy);

    let used = cost + energy;
    let from_a = (used * share_a).min(spare_a);
    let from_b = (used - from_a).min(spare_b);
    (from_a + from_b + 1e-4 >= used).then_some(BirthBudget {
        from_a,
        from_b,
        child: energy,
    })
}

fn pay_for_young(parent: &mut Organism, energy: f32) {
    parent.energy -= energy;
    parent.repro_cooldown = MATING_COOLDOWN;
    parent.offspring_count = parent.offspring_count.saturating_add(1);
    parent.mating_display = 0.0;
    stop_courting(parent);
}

impl Simulation {
    /// Show off, pair up, dance, and breed.
    pub(crate) fn update_courtship_and_mating(
        &mut self,
        half: f32,
        wall_limit: f32,
        tick_rng: &mut FastRng,
    ) {
        let room = self
            .config
            .max_population
            .saturating_sub(self.organisms.len());
        self.update_displays();
        self.choose_partners();

        let mut dancing = Vec::new();
        let mut births = Vec::new();
        let mut newborns = Vec::new();
        for i in 0..self.organisms.len() {
            let Some(j) = self.court_partner(i) else {
                continue;
            };
            if (self.step + self.organisms[i].id).is_multiple_of(20) {
                dancing.push((i, j));
            }
            if self.organisms[i].mate_bond_ticks < MATE_BOND_REQUIRED || newborns.len() >= room {
                continue;
            }
            if let Some((child, birth)) = self.breed(i, j, wall_limit, tick_rng) {
                self.recent_matings = self.recent_matings.saturating_add(1);
                self.recent_event_pan = (birth.fx / half).clamp(-1.0, 1.0);
                self.has_recent_event = true;
                births.push(birth);
                newborns.push(child);
            }
        }
        self.draw_courtship(&dancing, &births);
        self.organisms.append(&mut newborns);
    }

    /// Fertile bodies brighten toward the strength of their display gene; the rest fade.
    fn update_displays(&mut self) {
        for org in &mut self.organisms {
            if is_fertile(org) {
                let target = 0.28 + 0.72 * org.genome.display_trait.clamp(0.0, 1.0);
                org.mating_display += (target - org.mating_display) * 0.16;
            } else {
                org.mating_display *= 0.85;
                stop_courting(org);
            }
        }
    }

    /// Each unpaired body takes the most attractive partner in reach.
    fn choose_partners(&mut self) {
        let n = self.organisms.len();
        for i in 0..n {
            if !is_courting(&self.organisms[i]) {
                continue;
            }
            let mut best: Option<(usize, f32)> = None;
            for j in (i + 1)..n {
                let (a, b) = (&self.organisms[i], &self.organisms[j]);
                if !is_courting(b) {
                    continue;
                }
                if let Some(score) = attraction(a, b) {
                    if best.is_none_or(|(_, top)| score > top) {
                        best = Some((j, score));
                    }
                }
            }
            if let Some((j, _)) = best {
                let (a, b) = pair_mut(&mut self.organisms, i, j);
                a.mate_partner_id = b.id;
                b.mate_partner_id = a.id;
                a.mate_bond_ticks = 1;
                b.mate_bond_ticks = 1;
            }
        }
    }

    /// Carry `i`'s courtship on by one tick and return its partner, or `None` if there is no
    /// dance to continue. Each pair is handled once, from its earlier member.
    fn court_partner(&mut self, i: usize) -> Option<usize> {
        let partner = self.organisms[i].mate_partner_id;
        if partner == 0 {
            return None;
        }
        let Some(j) = self.organisms.iter().position(|o| o.id == partner) else {
            stop_courting(&mut self.organisms[i]);
            return None;
        };
        if j <= i {
            return None;
        }
        let (a, b) = pair_mut(&mut self.organisms, i, j);
        let reach = a.body.bounding_radius + b.body.bounding_radius + 66.0;
        let drifted_apart = separation(a, b).2.sqrt() > reach;
        if drifted_apart || a.mating_display < 0.14 || b.mating_display < 0.14 {
            stop_courting(a);
            stop_courting(b);
            return None;
        }
        a.mate_bond_ticks = a.mate_bond_ticks.saturating_add(1);
        b.mate_bond_ticks = a.mate_bond_ticks;
        dance(a, b);
        Some(j)
    }

    /// Cross the parents' genes and, if they can afford the young one, bring it to life.
    fn breed(
        &mut self,
        i: usize,
        j: usize,
        wall_limit: f32,
        tick_rng: &mut FastRng,
    ) -> Option<(Organism, PendingBirth)> {
        let mut_scale = self.effective_mutation_scale();
        let (a, b) = pair_mut(&mut self.organisms, i, j);
        let salt = OFFSPRING_SALT ^ (a.id as u64) << 17 ^ b.id as u64;
        let mut crng = FastRng::seed_from_u64(mix_seed(self.seed, salt, self.step as u64));
        let (mut genome, structural) = a.genome.crossover(&b.genome, &mut crng, mut_scale);
        let body = genome.body.express();
        let budget = birth_budget(a, b, &body)?;
        pay_for_young(a, budget.from_a);
        pay_for_young(b, budget.from_b);

        let generation = a.generation.max(b.generation) + 1;
        let (clade, speciated) = self.clades.maybe_branch(
            a.clade_id,
            &mut genome,
            &body,
            structural,
            self.step,
            generation,
            &mut crng,
        );
        let parent_clade = if speciated {
            a.clade_id
        } else {
            a.parent_clade
        };

        let mx = ((a.x + b.x) * 0.5).clamp(-wall_limit, wall_limit);
        let my = ((a.y + b.y) * 0.5).clamp(-wall_limit, wall_limit);
        let (x, y) = if self.habitat.inside_rock(mx, my, 8.0) {
            (a.x, a.y)
        } else {
            (mx, my)
        };
        let id = next_non_zero_id(&mut self.next_org_id);
        let birth = PendingBirth {
            px: a.x,
            py: a.y,
            fx: x,
            fy: y,
            hue: genome.hue,
            speciated,
            src_id: a.id,
            dst_id: id,
        };
        let mut child = Organism::spawn_with_body(
            id,
            clade,
            parent_clade,
            generation,
            x,
            y,
            tick_rng.random_range(0.0..TAU),
            budget.child,
            genome,
            body,
            crng.random_range(0.0..TAU),
            0,
        );
        child.vx = (a.vx + b.vx) * 0.5;
        child.vy = (a.vy + b.vy) * 0.5;
        child.parents = [a.id, b.id];
        self.kin.birth(id, child.parents);
        Some((child, birth))
    }

    fn draw_courtship(&mut self, dancing: &[(usize, usize)], births: &[PendingBirth]) {
        for &(i, j) in dancing {
            let (a, b) = (&self.organisms[i], &self.organisms[j]);
            let (x0, y0, id0) = (a.x, a.y, a.id);
            let (x1, y1, id1) = (b.x, b.y, b.id);
            self.add_effect_tracked(x0, y0, x1, y1, 14, 10.0, 0.92, id0, 0, id1, 0);
        }
        for b in births {
            self.add_effect_tracked(
                b.px, b.py, b.fx, b.fy, 32, 4.0, b.hue, b.src_id, 0, b.dst_id, 0,
            );
            if b.speciated {
                self.add_effect(b.fx, b.fy, 26.0, 0.0, 28, 3.0, b.hue);
            }
        }
    }
}
