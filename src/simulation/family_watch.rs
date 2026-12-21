//! Counts how many creatures alive at a chosen moment still have family in the tank.
//!
//! Narration only: the simulation never reads it, so watching cannot change a world.

use std::collections::{BTreeMap, BTreeSet};

/// For each living creature, the set of watched elders it descends from, as a bitset.
#[derive(Debug, Default)]
pub(crate) struct FamilyWatch {
    elders: u32,
    descent: BTreeMap<u32, Vec<u64>>,
}

impl FamilyWatch {
    /// Start watching the families of everyone alive now. Each elder is its own family.
    pub fn begin(&mut self, living: &[u32]) {
        let words = living.len().div_ceil(64);
        self.elders = living.len() as u32;
        self.descent = living
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                let mut elders = vec![0u64; words];
                elders[i / 64] = 1 << (i % 64);
                (id, elders)
            })
            .collect();
    }

    /// A child belongs to the families of all its parents.
    pub fn birth(&mut self, child: u32, parents: &[u32]) {
        let mut elders: Vec<u64> = Vec::new();
        for theirs in parents.iter().filter_map(|id| self.descent.get(id)) {
            elders.resize(theirs.len(), 0);
            elders.iter_mut().zip(theirs).for_each(|(a, b)| *a |= b);
        }
        if !elders.is_empty() {
            self.descent.insert(child, elders);
        }
    }

    /// Forget the dead. Their living descendants already carry their families.
    pub fn forget_dead(&mut self, living: impl Iterator<Item = u32>) {
        if self.descent.is_empty() {
            return;
        }
        let living: BTreeSet<u32> = living.collect();
        self.descent.retain(|id, _| living.contains(id));
    }

    pub fn elders(&self) -> u32 {
        self.elders
    }

    /// Elders who are alive or have a living descendant.
    pub fn surviving(&mut self, living: impl Iterator<Item = u32>) -> u32 {
        self.forget_dead(living);
        let mut union: Vec<u64> = Vec::new();
        for elders in self.descent.values() {
            union.resize(elders.len(), 0);
            union.iter_mut().zip(elders).for_each(|(a, b)| *a |= b);
        }
        union.iter().map(|word| word.count_ones()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::FamilyWatch;

    #[test]
    fn families_survive_through_descendants_of_either_parent() {
        let mut watch = FamilyWatch::default();
        watch.begin(&[1, 2, 3, 4]);
        watch.birth(5, &[1, 2]);
        watch.birth(6, &[5]);
        // Only a grandchild of 1 and 2 is left, plus 4 itself. A newcomer has no elders.
        watch.birth(7, &[99]);
        assert_eq!(watch.elders(), 4);
        assert_eq!(watch.surviving([4, 6, 7].into_iter()), 3);
        assert_eq!(watch.surviving([7].into_iter()), 0);
    }

    #[test]
    fn crowds_larger_than_one_word_are_counted() {
        let mut watch = FamilyWatch::default();
        let crowd: Vec<u32> = (1..=200).collect();
        watch.begin(&crowd);
        assert_eq!(watch.surviving(crowd.iter().copied()), 200);
        assert_eq!(watch.surviving(crowd.iter().copied().take(70)), 70);
    }
}
