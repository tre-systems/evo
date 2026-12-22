//! The family of one creature the viewer chose: who belongs to it, and how it ended.
//!
//! Narration only: the simulation never reads it, so following cannot change a world.

use super::deaths::DeathCause;
use super::family_watch::{Births, FamilyWatch};
use serde::Serialize;
use std::collections::BTreeSet;

/// A chosen creature and everyone who descends from it.
#[derive(Debug)]
pub(crate) struct FollowedFamily {
    head: u32,
    hue: f32,
    clade_id: u32,
    began: u32,
    ended: Option<u32>,
    living: BTreeSet<u32>,
    born: u32,
    last_fate: Option<DeathCause>,
    selected_fate: Option<DeathCause>,
    direct_heir: bool,
    /// Whose families have lasted, among everyone alive when the creature was chosen.
    crowd: FamilyWatch,
}

/// The state of the followed family, for display.
#[derive(Debug, Clone, Serialize)]
pub struct FamilyReport {
    pub head: u32,
    pub hue: f32,
    pub clade_id: u32,
    pub head_alive: bool,
    /// How the most recent member to die did so.
    pub last_fate: Option<DeathCause>,
    /// How the last member to die while selected did so.
    pub selected_fate: Option<DeathCause>,
    /// Whether the member selected in its place descends from it.
    pub direct_heir: bool,
    pub living: u32,
    /// Descendants born since the creature was chosen.
    pub born: u32,
    pub population: u32,
    /// Ticks from the choice until now, or until the last member died.
    pub ticks: u32,
    pub ended: bool,
    /// Creatures alive when this one was chosen, itself included.
    pub elders: u32,
    /// How many of those are alive or have a living descendant.
    pub surviving: u32,
}

impl FollowedFamily {
    pub fn begin(
        head: u32,
        clade_id: u32,
        hue: f32,
        step: u32,
        everyone: &[u32],
        births: &Births,
    ) -> Self {
        let mut crowd = FamilyWatch::default();
        crowd.begin(everyone, births);
        let mut living = births.descendants(head);
        living.retain(|id| everyone.contains(id));
        Self {
            head,
            hue,
            clade_id,
            began: step,
            ended: None,
            living,
            born: 0,
            last_fate: None,
            selected_fate: None,
            direct_heir: false,
            crowd,
        }
    }

    pub fn birth(&mut self, child: u32, parents: &[u32]) {
        self.crowd.birth(child, parents);
        if parents.iter().any(|id| self.living.contains(id)) {
            self.living.insert(child);
            self.born += 1;
        }
    }

    /// Note a death. Returns whether it was one of the family.
    pub fn death(&mut self, id: u32, cause: DeathCause, step: u32, selected: bool) -> bool {
        if !self.living.remove(&id) {
            return false;
        }
        self.last_fate = Some(cause);
        if selected {
            self.selected_fate = Some(cause);
        }
        if self.living.is_empty() {
            self.ended = Some(step);
        }
        true
    }

    pub fn has(&self, id: u32) -> bool {
        self.living.contains(&id)
    }

    /// The youngest living member, who should be here longest.
    pub fn youngest(&self) -> Option<u32> {
        self.living.last().copied()
    }

    /// Who the viewer watches once `dead` has gone: its youngest living descendant, or else the
    /// family's youngest member.
    pub fn heir_of(&mut self, dead: u32, births: &Births) -> Option<u32> {
        let descendants = births.descendants(dead);
        let own = descendants.iter().rev().find(|id| self.has(**id)).copied();
        self.direct_heir = own.is_some();
        own.or_else(|| self.youngest())
    }

    pub fn crowd(&mut self) -> &mut FamilyWatch {
        &mut self.crowd
    }

    pub fn report(&mut self, step: u32, everyone: &[u32]) -> FamilyReport {
        FamilyReport {
            head: self.head,
            hue: self.hue,
            clade_id: self.clade_id,
            head_alive: self.has(self.head),
            last_fate: self.last_fate,
            selected_fate: self.selected_fate,
            direct_heir: self.direct_heir,
            living: self.living.len() as u32,
            born: self.born,
            population: everyone.len() as u32,
            ticks: self.ended.unwrap_or(step) - self.began,
            ended: self.ended.is_some(),
            elders: self.crowd.elders(),
            surviving: self.crowd.surviving(everyone.iter().copied()),
        }
    }
}
