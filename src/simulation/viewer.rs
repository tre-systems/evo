//! Viewer-facing queries and presentation-only state.
//!
//! Nothing in this module feeds back into the simulation: voice glow is set by the
//! soundscape when a creature "sings", is excluded from snapshots, and never affects
//! deterministic replay.

use crate::simulation::clades::classify_role;
use crate::simulation::organism::Organism;
use crate::simulation::Simulation;
use serde::Serialize;

/// Floats per creature in [`Simulation::chorus`].
pub const FLOATS_PER_SINGER: usize = 9;
/// Floats per creature in [`Simulation::write_bodies_into`].
pub const FLOATS_PER_BODY: usize = 4;

const VOICE_FADE_PER_SEC: f32 = 1.5;

/// Hover label for one living creature.
#[derive(Debug, Clone, Serialize)]
pub struct CreatureLabel {
    pub id: u32,
    pub clade_id: u32,
    pub generation: u32,
    pub role: &'static str,
    pub hue: f32,
    pub doing: &'static str,
    pub diet: &'static str,
    pub energy: f32,
}

/// Musical register of a creature: what it lives on decides which instrument plays it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VoiceRole {
    Grazer = 0,
    Producer = 1,
    Swimmer = 2,
    Sighted = 3,
    Hunter = 4,
    Armored = 5,
}

fn voice_role(org: &Organism) -> VoiceRole {
    let b = &org.body;
    if b.jaw_count > 0 {
        VoiceRole::Hunter
    } else if b.eye_count > 0 {
        VoiceRole::Sighted
    } else if b.armor_count > 0 {
        VoiceRole::Armored
    } else if b.photo_count > b.flagellum_count {
        VoiceRole::Producer
    } else if b.flagellum_count > 0 {
        VoiceRole::Swimmer
    } else {
        VoiceRole::Grazer
    }
}

fn energy_fraction(org: &Organism) -> f32 {
    (org.energy / org.body.max_energy.max(1.0)).clamp(0.0, 1.0)
}

/// Most noteworthy thing a creature is doing right now, in plain words.
fn describe_activity(org: &Organism, solar: f32) -> &'static str {
    if org.grapple.is_some() {
        "tearing into prey"
    } else if org.hurt_flash > 0.25 {
        "under attack"
    } else if org.mate_partner_id != 0 {
        "courting a mate"
    } else if org.infection > 0.3 {
        "fighting an infection"
    } else if energy_fraction(org) < 0.2 {
        "starving"
    } else if org.pending_child.is_some() {
        "saving energy for offspring"
    } else if org.symbiont_id != 0 {
        "sharing energy with a partner"
    } else if org.territory_intensity > 0.3 {
        "defending its territory"
    } else if org.age as f32 > org.max_age as f32 * 0.88 {
        "near the end of its life"
    } else if org.brain.outputs[0] > 0.35 && org.body.flagellum_count > 0 {
        "swimming"
    } else if org.body.photo_count > 0 && solar > 0.35 {
        "soaking up light"
    } else {
        "drifting"
    }
}

/// Largest energy source over the creature's life so far.
fn describe_diet(org: &Organism) -> &'static str {
    let (sun, forage, prey) = (
        org.photo_energy_gained,
        org.forage_energy_gained,
        org.bite_energy_gained,
    );
    if sun + forage + prey < 1.0 {
        "yet to feed"
    } else if prey >= sun && prey >= forage {
        "lives on prey"
    } else if sun >= forage {
        "lives on sunlight"
    } else {
        "lives on plankton"
    }
}

impl Simulation {
    /// Closest organism whose body (or `max_radius`) covers the given world point.
    pub(crate) fn pick(&self, x: f32, y: f32, max_radius: f32) -> Option<&Organism> {
        let mut best: Option<(&Organism, f32)> = None;
        for org in &self.organisms {
            let d2 = (org.x - x).powi(2) + (org.y - y).powi(2);
            let hit = (org.body.bounding_radius * 1.45).max(max_radius);
            if d2 <= hit * hit && best.is_none_or(|(_, b)| d2 < b) {
                best = Some((org, d2));
            }
        }
        best.map(|(org, _)| org)
    }

    /// Describe the creature under a point without selecting it.
    pub fn peek_at(&self, x: f32, y: f32, max_radius: f32) -> Option<CreatureLabel> {
        let org = self.pick(x, y, max_radius)?;
        let b = &org.body;
        Some(CreatureLabel {
            id: org.id,
            clade_id: org.clade_id,
            generation: org.generation,
            role: classify_role(
                b.photo_count,
                b.flagellum_count,
                b.eye_count,
                b.jaw_count,
                b.armor_count,
                b.cells.len(),
            ),
            hue: org.genome.hue,
            doing: describe_activity(org, self.solar_level()),
            diet: describe_diet(org),
            energy: energy_fraction(org),
        })
    }

    /// Living creatures available to the soundscape, [`FLOATS_PER_SINGER`] floats each:
    /// `[id, clade_id, parent_clade, x, y, hue, voice_role, cell_count, neural_activity]`.
    pub fn chorus(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.organisms.len() * FLOATS_PER_SINGER);
        for o in &self.organisms {
            out.extend_from_slice(&[
                o.id as f32,
                o.clade_id as f32,
                o.parent_clade as f32,
                o.x,
                o.y,
                o.genome.hue,
                voice_role(o) as u8 as f32,
                o.body.cells.len() as f32,
                o.brain.activity(),
            ]);
        }
        out
    }

    /// Light a creature up while the soundscape plays its note.
    pub fn sing(&mut self, id: u32, strength: f32) {
        if !strength.is_finite() || strength <= 0.0 {
            return;
        }
        let strength = strength.min(1.0);
        match self.voice_glow.iter_mut().find(|(v, _)| *v == id) {
            Some(entry) => entry.1 = entry.1.max(strength),
            None if self.organisms.iter().any(|o| o.id == id) => {
                self.voice_glow.push((id, strength));
            }
            None => {}
        }
    }

    /// Fade voice glow by `dt` real-time seconds.
    pub fn fade_voices(&mut self, dt: f32) {
        let step = if dt.is_finite() { dt.max(0.0) } else { 0.0 } * VOICE_FADE_PER_SEC;
        self.voice_glow.retain_mut(|(_, g)| {
            *g -= step;
            *g > 0.0
        });
    }

    #[inline]
    pub(crate) fn voice_glow_of(&self, id: u32) -> f32 {
        self.voice_glow
            .iter()
            .find(|(v, _)| *v == id)
            .map_or(0.0, |(_, g)| *g)
    }

    /// Write one membrane instance per organism: `[first_cell, cell_count, org_seed, voice_glow]`.
    /// Cell indices address the buffer from [`Simulation::write_render_geometry_into`].
    pub fn write_bodies_into(&self, out: &mut Vec<f32>) {
        out.clear();
        out.reserve(self.organisms.len() * FLOATS_PER_BODY);
        let mut first = 0usize;
        for org in &self.organisms {
            let count = (0..org.body.cells.len())
                .filter(|&ci| org.is_cell_alive(ci))
                .count();
            if count > 0 {
                out.extend_from_slice(&[
                    first as f32,
                    count as f32,
                    super::org_seed(org.id),
                    self.voice_glow_of(org.id),
                ]);
            }
            first += count;
        }
    }
}
