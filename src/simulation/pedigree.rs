//! Every living lineage's line of descent, back to the founder it began with.
//!
//! Narration only: the simulation never reads it. A mating follows the parent whose lineage the
//! young belongs to, so each lineage has exactly one line.

use super::clades::FossilEntry;
use std::collections::{BTreeMap, BTreeSet};

/// The first member of each lineage that is alive or has living descendants, and its parent lineage.
#[derive(Debug, Default)]
pub(crate) struct Pedigree {
    branches: BTreeMap<u32, (u32, FossilEntry)>,
}

impl Pedigree {
    /// Record the first member of a new lineage. `parent` is `0` for a founder.
    pub fn branch(&mut self, parent: u32, first: FossilEntry) {
        self.branches.insert(first.clade_id, (parent, first));
    }

    /// The first member of a lineage, then of its parent, and so on back to a founder.
    pub fn line(&self, clade_id: u32) -> Vec<&FossilEntry> {
        let mut line = Vec::new();
        let mut next = self.branches.get(&clade_id);
        while let Some((parent, first)) = next {
            line.push(first);
            // A parent always has a lower id, so this ends.
            next = (self.branches.get(parent)).filter(|(_, p)| p.clade_id < first.clade_id);
        }
        line
    }

    /// Forget lineages that led to none of `kept`.
    pub fn prune(&mut self, kept: impl Iterator<Item = u32>) {
        let needed: BTreeSet<u32> = kept
            .flat_map(|id| self.line(id).into_iter().map(|e| e.clade_id))
            .collect();
        self.branches.retain(|id, _| needed.contains(id));
    }

    pub fn export(&self) -> Vec<(u32, FossilEntry)> {
        self.branches.values().cloned().collect()
    }

    pub fn restore(branches: Vec<(u32, FossilEntry)>) -> Self {
        let mut pedigree = Self::default();
        for (parent, first) in branches {
            pedigree.branch(parent, first);
        }
        pedigree
    }

    pub fn is_empty(&self) -> bool {
        self.branches.is_empty()
    }
}
