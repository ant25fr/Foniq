//! Keeps the files of one drop in the order they were selected in.
//!
//! Each file is decoded and prepared on its own, so they finish in any order.
//! The gate parks a finished file until every file before it has landed or
//! failed, then lets it through: the Clips of a drop follow the selection,
//! not the speed of the decoders.

use std::collections::BTreeMap;

pub struct DropGate<T> {
    expected: usize,
    next: usize,
    /// Files that finished before their turn; `None` for one that failed.
    parked: BTreeMap<usize, Option<T>>,
}

impl<T> DropGate<T> {
    pub fn new(expected: usize) -> Self {
        Self {
            expected,
            next: 0,
            parked: BTreeMap::new(),
        }
    }

    /// Records the file at `rank` as finished (`Some`) or failed (`None`) and
    /// returns what may now land, in selection order.
    pub fn settle(&mut self, rank: usize, item: Option<T>) -> Vec<T> {
        if rank < self.next || rank >= self.expected {
            return Vec::new();
        }
        self.parked.insert(rank, item);
        let mut released = Vec::new();
        while let Some(parked) = self.parked.remove(&self.next) {
            released.extend(parked);
            self.next += 1;
        }
        released
    }

    /// Whether every file has landed or failed.
    pub fn is_done(&self) -> bool {
        self.next >= self.expected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_land_in_selection_order_whatever_order_they_finish_in() {
        let mut gate = DropGate::new(3);
        assert!(gate.settle(2, Some("c")).is_empty());
        assert!(gate.settle(1, Some("b")).is_empty());
        assert_eq!(gate.settle(0, Some("a")), ["a", "b", "c"]);
        assert!(gate.is_done());
    }

    #[test]
    fn a_file_goes_through_at_once_when_every_file_before_it_has_landed() {
        let mut gate = DropGate::new(3);
        assert_eq!(gate.settle(0, Some("a")), ["a"]);
        assert!(gate.settle(2, Some("c")).is_empty());
        assert_eq!(gate.settle(1, Some("b")), ["b", "c"]);
    }

    #[test]
    fn a_failed_file_does_not_hold_the_ones_after_it() {
        let mut gate = DropGate::new(3);
        assert!(gate.settle(1, Some("b")).is_empty());
        assert!(gate.settle(2, Some("c")).is_empty());
        assert_eq!(gate.settle(0, None), ["b", "c"]);
        assert!(gate.is_done());
    }

    #[test]
    fn a_rank_settled_twice_or_out_of_range_changes_nothing() {
        let mut gate = DropGate::new(2);
        assert_eq!(gate.settle(0, Some("a")), ["a"]);
        assert!(gate.settle(0, Some("again")).is_empty());
        assert!(gate.settle(5, Some("far")).is_empty());
        assert!(!gate.is_done());
        assert_eq!(gate.settle(1, Some("b")), ["b"]);
    }
}
