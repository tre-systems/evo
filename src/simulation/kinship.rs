//! Following a family through the simulation: choosing it, handing the selection on, and tracing
//! a creature back to its founder. Nothing here changes what happens in the tank.

use super::clades::{build_fossil_entry, FossilEntry};
use super::deaths::DeathCause;
use super::family_watch::{Births, FamilyWatch};
use super::followed_family::{FamilyReport, FollowedFamily};
use super::Simulation;
use serde::Serialize;
use std::collections::BTreeSet;

/// Everything the simulation notes about who descends from whom.
#[derive(Debug, Default)]
pub(crate) struct Kin {
    pub births: Births,
    /// Whose families outlast a leap ahead.
    pub leap: FamilyWatch,
    /// The family the viewer is following.
    pub followed: Option<FollowedFamily>,
}

impl Kin {
    pub fn birth(&mut self, child: u32, parents: [u32; 2]) {
        self.births.record(child, parents);
        self.leap.birth(child, &parents);
        if let Some(followed) = &mut self.followed {
            followed.birth(child, &parents);
        }
    }

    /// Drop records that no longer matter to anyone alive.
    pub fn tidy(&mut self, living: &[u32]) {
        let oldest = living.iter().min().copied().unwrap_or(u32::MAX);
        self.births.forget_before(oldest);
        self.leap.forget_dead(living.iter().copied());
        if let Some(followed) = &mut self.followed {
            followed.crowd().forget_dead(living.iter().copied());
        }
    }
}

/// A living creature and the first member of each lineage it came through, newest first.
#[derive(Debug, Clone, Serialize)]
pub struct Ancestry {
    pub creature: FossilEntry,
    pub line: Vec<FossilEntry>,
}

impl Simulation {
    pub(crate) fn everyone(&self) -> Vec<u32> {
        self.organisms.iter().map(|o| o.id).collect()
    }

    pub(crate) fn select(&mut self, id: u32) -> bool {
        let Some(clade_id) = self.clade_of(id) else {
            return false;
        };
        self.inspected_id = Some(id);
        self.highlighted_clade = Some(clade_id);
        true
    }

    fn clade_of(&self, id: u32) -> Option<u32> {
        let org = self.organisms.iter().find(|o| o.id == id)?;
        Some(org.clade_id)
    }

    /// Follow the selected creature and its descendants, unless its family is already followed.
    pub fn follow_family(&mut self) {
        let Some(id) = self.inspected_id else { return };
        if self.kin.followed.as_ref().is_some_and(|f| f.has(id)) {
            return;
        }
        let family = self.kin.births.descendants(id);
        self.follow(family);
    }

    /// Follow the living members of a family, in the selected creature's colour.
    fn follow(&mut self, mut family: BTreeSet<u32>) {
        let selected = self
            .organisms
            .iter()
            .find(|o| Some(o.id) == self.inspected_id);
        let Some(hue) = selected.map(|o| o.genome.hue) else {
            return;
        };
        let everyone = self.everyone();
        family.retain(|id| everyone.contains(id));
        self.kin.followed = Some(FollowedFamily::begin(
            family,
            hue,
            self.step,
            &everyone,
            &self.kin.births,
        ));
    }

    pub fn stop_following(&mut self) {
        self.kin.followed = None;
    }

    pub fn family_report(&mut self) -> Option<FamilyReport> {
        let everyone = self.everyone();
        Some(self.kin.followed.as_mut()?.report(self.step, &everyone))
    }

    /// Select the youngest living member of the followed family.
    pub fn select_kin(&mut self) -> bool {
        let youngest = self
            .kin
            .followed
            .as_ref()
            .and_then(FollowedFamily::youngest);
        youngest.is_some_and(|id| self.select(id))
    }

    /// Follow the most numerous family that outlived the followed one, and select its youngest.
    pub fn follow_survivor(&mut self) -> bool {
        let everyone = self.everyone();
        let Some(followed) = self.kin.followed.as_mut() else {
            return false;
        };
        let family = followed.crowd().largest_family(everyone.into_iter());
        let found = family.last().is_some_and(|&id| self.select(id));
        if found {
            self.follow(family);
        }
        found
    }

    /// Note a death. A selected family member hands the selection to its heir.
    pub(crate) fn bury(&mut self, id: u32, cause: DeathCause) {
        let selected = self.inspected_id == Some(id);
        let followed = self.kin.followed.as_mut();
        let was_family = followed.is_some_and(|f| f.death(id, cause, self.step, selected));
        if selected {
            self.inspected_id = None;
            let followed = self.kin.followed.as_mut().filter(|_| was_family);
            if let Some(heir) = followed.and_then(|f| f.heir_of(id, &self.kin.births)) {
                self.select(heir);
            }
        }
    }

    /// Trace the selected creature back to its founder.
    pub fn ancestry(&self) -> Option<Ancestry> {
        let id = self.inspected_id?;
        let org = self.organisms.iter().find(|o| o.id == id)?;
        let creature = build_fossil_entry(
            &org.genome,
            &org.body,
            org.clade_id,
            org.generation,
            self.step,
        );
        Some(Ancestry {
            creature,
            line: self.clades.line_of(org.clade_id),
        })
    }
}
