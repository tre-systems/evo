//! Evolution history from the first tick to now, at whatever resolution fits.

use super::clades::EvolutionSnapshot;
use super::HISTORY_STRIDE;

const MAX_SNAPSHOTS: usize = 160;

/// Evenly spaced snapshots plus the newest one. When full, every other snapshot is
/// dropped and the spacing doubles, so the record always reaches back to the start.
#[derive(Debug, Clone)]
pub(crate) struct History {
    snapshots: Vec<EvolutionSnapshot>,
    stride: u32,
}

impl History {
    pub fn new() -> Self {
        Self::restore(Vec::with_capacity(MAX_SNAPSHOTS))
    }

    /// Resume a saved history at the spacing it was saved with.
    pub fn restore(snapshots: Vec<EvolutionSnapshot>) -> Self {
        let spacing = match snapshots.as_slice() {
            [first, second, _, ..] => second.step.saturating_sub(first.step),
            _ => HISTORY_STRIDE,
        };
        Self {
            snapshots,
            stride: spacing.max(HISTORY_STRIDE),
        }
    }

    pub fn push(&mut self, newest: EvolutionSnapshot) {
        // The previous newest stays only if it falls on the even spacing.
        if self
            .snapshots
            .last()
            .is_some_and(|s| !s.step.is_multiple_of(self.stride))
        {
            self.snapshots.pop();
        }
        if self.snapshots.len() >= MAX_SNAPSHOTS {
            self.stride = self.stride.saturating_mul(2);
            let stride = self.stride;
            self.snapshots.retain(|s| s.step.is_multiple_of(stride));
        }
        self.snapshots.push(newest);
    }

    pub fn latest(&self) -> Option<&EvolutionSnapshot> {
        self.snapshots.last()
    }

    pub fn len(&self) -> usize {
        self.snapshots.len()
    }

    pub fn to_vec(&self) -> Vec<EvolutionSnapshot> {
        self.snapshots.clone()
    }
}
