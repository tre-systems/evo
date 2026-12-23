//! Partnerships between unrelated lineages: who pairs up, and what they trade.

use crate::simulation::contact::pair_mut;
use crate::simulation::{Organism, Simulation};

/// Both partners need at least this much of the symbiosis gene to pair up...
const FORMS_ABOVE: f32 = 0.28;
/// ...and at least this much to stay together.
const LASTS_ABOVE: f32 = 0.22;
/// Share of transferred energy that arrives; the rest is the cost of the exchange.
const TRANSFER_EFFICIENCY: f32 = 0.88;

fn separation_squared(a: &Organism, b: &Organism) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    dx * dx + dy * dy
}

/// Whether the gap between two bodies' outlines is at most `gap`.
fn within(a: &Organism, b: &Organism, gap: f32) -> bool {
    let reach = a.body.bounding_radius + b.body.bounding_radius + gap;
    separation_squared(a, b) <= reach * reach
}

/// `a` gathers more light and `b` is better armed or armored.
fn feeds_and_guards(a: &Organism, b: &Organism) -> bool {
    a.body.photo_count > b.body.photo_count
        && (b.body.armor_count > a.body.armor_count || b.body.jaw_count > a.body.jaw_count)
}

/// Whether each has something the other lacks: light against defence, or immunity against illness.
fn is_complementary(a: &Organism, b: &Organism) -> bool {
    let one_is_ill = a.infection > 0.14 || b.infection > 0.14;
    feeds_and_guards(a, b)
        || feeds_and_guards(b, a)
        || (one_is_ill && (a.genome.immunity - b.genome.immunity).abs() > 0.10)
}

fn can_pair(a: &Organism, b: &Organism) -> bool {
    b.symbiont_id == 0
        && b.genome.symbiosis >= FORMS_ABOVE
        && a.clade_id != b.clade_id
        && within(a, b, 42.0)
        && is_complementary(a, b)
        && a.genome
            .evolutionary_distance_with_bodies(&a.body, &b.genome, &b.body)
            > 0.10
}

/// Drift gently toward a comfortable distance, without forcing a collision.
fn swim_together(a: &mut Organism, b: &mut Organism) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let dist = separation_squared(a, b).sqrt().max(1.0);
    let comfortable = a.body.bounding_radius + b.body.bounding_radius + 20.0;
    let pull = (dist - comfortable) * 0.0028;
    let (nx, ny) = (dx / dist, dy / dist);
    a.vx += nx * pull;
    a.vy += ny * pull;
    b.vx -= nx * pull;
    b.vy -= ny * pull;
}

fn fullness(org: &Organism) -> f32 {
    org.energy / org.body.max_energy.max(1.0)
}

fn gain(org: &mut Organism, energy: f32) {
    org.energy = (org.energy + energy).min(org.body.max_energy);
}

/// A well-fed partner tops up a hungry one. Returns whether anything moved.
fn share_energy(giver: &mut Organism, taker: &mut Organism) -> bool {
    if fullness(giver) <= 0.54 || fullness(taker) >= 0.48 {
        return false;
    }
    let amount = 0.24_f32.min(giver.energy * 0.08);
    giver.energy -= amount;
    gain(taker, amount * TRANSFER_EFFICIENCY);
    true
}

/// The partner with stronger immunity eats the other's parasites. Returns whether it did.
fn clean(cleaner: &mut Organism, host: &mut Organism) -> bool {
    if host.infection <= 0.08 || cleaner.genome.immunity <= host.genome.immunity + 0.06 {
        return false;
    }
    let removed = (0.010 * cleaner.genome.immunity).min(host.infection);
    host.infection -= removed;
    gain(cleaner, removed * 10.0);
    true
}

impl Simulation {
    pub(crate) fn update_symbiosis(&mut self) {
        for org in &mut self.organisms {
            org.symbiosis_link *= 0.88;
        }
        let mut links = self.form_partnerships();
        for i in 0..self.organisms.len() {
            if let Some(j) = self.keep_partner(i) {
                if self.trade(i, j) {
                    let hue = (self.organisms[i].genome.hue + self.organisms[j].genome.hue) * 0.5;
                    links.push((i, j, hue));
                }
            }
        }
        for (i, j, hue) in links {
            let (a, b) = (&self.organisms[i], &self.organisms[j]);
            let (x0, y0, id0) = (a.x, a.y, a.id);
            let (x1, y1, id1) = (b.x, b.y, b.id);
            self.add_effect_tracked(x0, y0, x1, y1, 28, 12.0, hue, id0, 0, id1, 0);
        }
    }

    /// Pair each unattached body with the first suitable neighbour, and return the new pairs.
    fn form_partnerships(&mut self) -> Vec<(usize, usize, f32)> {
        let mut formed = Vec::new();
        for i in 0..self.organisms.len() {
            let a = &self.organisms[i];
            if a.symbiont_id != 0 || a.genome.symbiosis < FORMS_ABOVE {
                continue;
            }
            let partner =
                ((i + 1)..self.organisms.len()).find(|&j| can_pair(a, &self.organisms[j]));
            if let Some(j) = partner {
                let (a, b) = pair_mut(&mut self.organisms, i, j);
                a.symbiont_id = b.id;
                b.symbiont_id = a.id;
                a.symbiosis_link = 0.55;
                b.symbiosis_link = 0.55;
                formed.push((i, j, 0.44));
            }
        }
        formed
    }

    /// The partner `i` still has, ending the partnership if it no longer holds. Each pair is
    /// returned once, from its earlier member.
    fn keep_partner(&mut self, i: usize) -> Option<usize> {
        let (id, partner) = (self.organisms[i].id, self.organisms[i].symbiont_id);
        if partner == 0 {
            return None;
        }
        let Some(j) = self.organisms.iter().position(|o| o.id == partner) else {
            self.organisms[i].symbiont_id = 0;
            return None;
        };
        let (a, b) = (&self.organisms[i], &self.organisms[j]);
        let unsuited = j == i
            || a.clade_id == b.clade_id
            || a.genome.symbiosis < LASTS_ABOVE
            || b.genome.symbiosis < LASTS_ABOVE;
        if !unsuited && j < i {
            return None;
        }
        if unsuited || !within(a, b, 64.0) {
            self.organisms[i].symbiont_id = 0;
            if self.organisms[j].symbiont_id == id || !unsuited {
                self.organisms[j].symbiont_id = 0;
            }
            return None;
        }
        Some(j)
    }

    /// One tick of partnership. Returns whether to draw the link between them.
    fn trade(&mut self, i: usize, j: usize) -> bool {
        let step = self.step;
        let (a, b) = pair_mut(&mut self.organisms, i, j);
        swim_together(a, b);
        a.symbiosis_link = (a.symbiosis_link + 0.25).min(1.0);
        b.symbiosis_link = (b.symbiosis_link + 0.25).min(1.0);
        let shared = share_energy(a, b) || share_energy(b, a);
        let cleaned = clean(a, b) || clean(b, a);
        let beat = step + a.id;
        ((shared || cleaned) && beat.is_multiple_of(48)) || beat.is_multiple_of(72)
    }
}
