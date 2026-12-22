//! Counts how many creatures alive at a chosen moment still have family in the tank.
//!
//! Narration only: the simulation never reads it, so watching cannot change a world.

use std::collections::{BTreeMap, BTreeSet};

/// Who was born to whom, for everyone born since the oldest living creature.
#[derive(Debug, Default)]
pub(crate) struct Births(BTreeMap<u32, [u32; 2]>);

impl Births {
    pub fn record(&mut self, child: u32, parents: [u32; 2]) {
        self.0.insert(child, parents);
    }

    /// Ids grow over time, so nobody older than the oldest creature alive can descend from the living.
    pub fn forget_before(&mut self, oldest: u32) {
        self.0 = self.0.split_off(&oldest);
    }

    /// A creature and all its descendants so far, living or dead.
    pub fn descendants(&self, id: u32) -> BTreeSet<u32> {
        let mut family = BTreeSet::from([id]);
        for (&child, parents) in &self.0 {
            if parents.iter().any(|p| family.contains(p)) {
                family.insert(child);
            }
        }
        family
    }
}

/// For each living creature, the set of watched elders it descends from, as a bitset.
#[derive(Debug, Default)]
pub(crate) struct FamilyWatch {
    elders: u32,
    descent: BTreeMap<u32, Vec<u64>>,
}

impl FamilyWatch {
    /// Start watching the families of everyone alive now, including young they already have.
    pub fn begin(&mut self, living: &[u32], births: &Births) {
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
        // Ids rise with each birth, so parents are settled before their young.
        for (&child, parents) in &births.0 {
            self.birth(child, parents);
        }
        self.forget_dead(living.iter().copied());
    }

    /// A child belongs to the families of all its parents.
    pub fn birth(&mut self, child: u32, parents: &[u32]) {
        let mut elders = self.descent.get(&child).cloned().unwrap_or_default();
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

    /// The living members of the elder family that has the most of them.
    pub fn largest_family(&mut self, living: impl Iterator<Item = u32>) -> BTreeSet<u32> {
        self.forget_dead(living);
        let belongs =
            |elder: u32, families: &[u64]| families[elder as usize / 64] >> (elder % 64) & 1 == 1;
        let members = |elder: u32| {
            let theirs = self.descent.iter().filter(move |(_, f)| belongs(elder, f));
            theirs.map(|(&id, _)| id)
        };
        // Ties go to the elder that has been here longest.
        let largest = (0..self.elders).rev().max_by_key(|&e| members(e).count());
        largest.map(|e| members(e).collect()).unwrap_or_default()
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
    use super::{Births, FamilyWatch};

    #[test]
    fn families_survive_through_descendants_of_either_parent() {
        let mut watch = FamilyWatch::default();
        watch.begin(&[1, 2, 3, 4], &Births::default());
        watch.birth(5, &[1, 2]);
        watch.birth(6, &[5]);
        // Only a grandchild of 1 and 2 is left, plus 4 itself. A newcomer has no elders.
        watch.birth(7, &[99]);
        assert_eq!(watch.elders(), 4);
        assert_eq!(watch.surviving([4, 6, 7].into_iter()), 3);
        assert_eq!(watch.surviving([7].into_iter()), 0);
    }

    #[test]
    fn young_born_before_the_watch_count_as_family() {
        let mut births = Births::default();
        births.record(3, [1, 0]);
        births.record(4, [3, 0]);
        births.record(5, [2, 0]);
        assert_eq!(
            births.descendants(1).into_iter().collect::<Vec<_>>(),
            [1, 3, 4]
        );
        // Creature 3 has died, but 4 still descends from 1 through it.
        let mut watch = FamilyWatch::default();
        watch.begin(&[1, 2, 4, 5], &births);
        assert_eq!(
            watch.surviving([4].into_iter()),
            2,
            "4 itself, and its elder 1"
        );
        births.forget_before(4);
        assert_eq!(births.descendants(1).len(), 1);
    }

    #[test]
    fn the_largest_family_is_followed_whole() {
        let mut watch = FamilyWatch::default();
        watch.begin(&[1, 2, 3], &Births::default());
        watch.birth(4, &[2]);
        watch.birth(5, &[4]);
        watch.birth(6, &[3]);
        let family = |watch: &mut FamilyWatch, living: &[u32]| {
            let members = watch.largest_family(living.iter().copied());
            members.into_iter().collect::<Vec<_>>()
        };
        assert_eq!(family(&mut watch, &[1, 4, 5, 6]), [4, 5]);
        assert_eq!(family(&mut watch, &[1, 6]), [1]);
        assert!(family(&mut watch, &[]).is_empty());
    }

    #[test]
    fn crowds_larger_than_one_word_are_counted() {
        let mut watch = FamilyWatch::default();
        let crowd: Vec<u32> = (1..=200).collect();
        watch.begin(&crowd, &Births::default());
        assert_eq!(watch.surviving(crowd.iter().copied()), 200);
        assert_eq!(watch.surviving(crowd.iter().copied().take(70)), 70);
    }
}
