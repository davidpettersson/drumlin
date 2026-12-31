// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Which order constraints hold together. A constraint applies to the siblings
//! that hold its two nodes. It contradicts those taken in before it when it
//! would put a node before itself, along or across the flow, or put two nodes
//! that differ in rank into one. Then the earlier constraints win, and the
//! stages of the layout never see it.

use super::rank::{find_root, reaches};
use super::Constraint;

/// The order constraints taken in so far. Siblings of different containers
/// never meet, so one record serves the whole graph.
#[derive(Clone, Debug)]
pub struct Agreement {
    parents: Vec<Option<usize>>,
    /// Each node's link toward the representative of its same-rank group.
    group: Vec<usize>,
    /// Pairs in different ranks, the lower first.
    ranked: Vec<(usize, usize)>,
    /// Pairs in one rank, the earlier across the flow first.
    across: Vec<(usize, usize)>,
}

impl Agreement {
    /// `parents` is indexed by node, as in `Graph::nodes`.
    pub fn new(parents: Vec<Option<usize>>) -> Agreement {
        Agreement { group: (0..parents.len()).collect(), parents, ranked: Vec::new(), across: Vec::new() }
    }

    /// Takes in `constraint` unless it contradicts the ones before it. Says
    /// whether it was taken in. Constraints that order nothing always are.
    pub fn takes(&mut self, constraint: Constraint) -> bool {
        match constraint {
            Constraint::Before(a, b) => self.siblings(a, b).is_none_or(|(a, b)| self.takes_ranked(a, b)),
            Constraint::SameRank(a, b) => self.siblings(a, b).is_none_or(|(a, b)| self.takes_level(a, b)),
            Constraint::AcrossBefore(a, b) => self.siblings(a, b).is_none_or(|(a, b)| self.takes_across(a, b)),
            Constraint::Adjacent { .. }
            | Constraint::Beside { .. }
            | Constraint::Note { .. }
            | Constraint::Pivot(_)
            | Constraint::Spread(_) => true,
        }
    }

    fn takes_ranked(&mut self, a: usize, b: usize) -> bool {
        let agrees = !self.runs(b, a);
        if agrees {
            self.ranked.push((a, b));
        }
        agrees
    }

    fn takes_level(&mut self, a: usize, b: usize) -> bool {
        let (ra, rb) = (find_root(&self.group, a), find_root(&self.group, b));
        let agrees = ra == rb || (!self.runs(a, b) && !self.runs(b, a));
        if agrees {
            self.group[ra] = rb;
        }
        agrees
    }

    fn takes_across(&mut self, a: usize, b: usize) -> bool {
        let agrees = !reaches(self.parents.len(), &self.across, b, a) && self.takes_level(a, b);
        if agrees {
            self.across.push((a, b));
        }
        agrees
    }

    /// Whether the ranked pairs lead from the rank of `a` on to the rank of
    /// `b`, or the two share one.
    fn runs(&self, a: usize, b: usize) -> bool {
        let root = |x: usize| find_root(&self.group, x);
        let pairs: Vec<(usize, usize)> = self.ranked.iter().map(|&(x, y)| (root(x), root(y))).collect();
        reaches(self.parents.len(), &pairs, root(a), root(b))
    }

    /// The two siblings that hold `a` and `b`, or `None` when one node holds
    /// the other.
    fn siblings(&self, a: usize, b: usize) -> Option<(usize, usize)> {
        let up = |n: usize| std::iter::successors(Some(n), |&x| self.parents[x]);
        up(a).find_map(|x| up(b).find(|&y| y != x && self.parents[x].is_some() && self.parents[y] == self.parents[x]).map(|y| (x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::Constraint::{AcrossBefore, Before, SameRank};
    use super::*;

    /// Which of `constraints` are taken in among five siblings, 1 to 5.
    fn taken(constraints: &[Constraint]) -> Vec<bool> {
        let mut agreement = Agreement::new(vec![None, Some(0), Some(0), Some(0), Some(0), Some(0)]);
        constraints.iter().map(|&c| agreement.takes(c)).collect()
    }

    #[test]
    fn a_turn_back_along_a_chain_is_refused() {
        assert_eq!(taken(&[Before(1, 2), Before(2, 3), Before(3, 1), Before(1, 3)]), [true, true, false, true]);
        assert_eq!(taken(&[AcrossBefore(1, 2), AcrossBefore(2, 3), AcrossBefore(3, 1), AcrossBefore(1, 3)]), [true, true, false, true]);
    }

    #[test]
    fn nodes_in_different_ranks_never_come_to_share_one() {
        assert_eq!(taken(&[Before(1, 2), SameRank(1, 2)]), [true, false]);
        assert_eq!(taken(&[Before(1, 2), AcrossBefore(2, 1)]), [true, false]);
        assert_eq!(taken(&[SameRank(1, 2), Before(2, 1)]), [true, false]);
        assert_eq!(taken(&[Before(1, 2), SameRank(1, 3), SameRank(3, 2)]), [true, true, false], "through a third node");
        assert_eq!(taken(&[Before(1, 2), SameRank(2, 3), Before(3, 4), SameRank(4, 1)]), [true, true, true, false]);
    }

    #[test]
    fn a_refused_constraint_leaves_nothing_behind() {
        assert_eq!(taken(&[Before(1, 2), AcrossBefore(1, 2), AcrossBefore(2, 1), Before(1, 2)]), [true, false, false, true]);
        assert_eq!(taken(&[AcrossBefore(1, 2), AcrossBefore(2, 1), SameRank(1, 2)]), [true, false, true]);
    }

    #[test]
    fn nested_nodes_are_ordered_by_the_siblings_that_hold_them() {
        // 1 holds 3 and 4, and 2 holds 5.
        let mut agreement = Agreement::new(vec![None, Some(0), Some(0), Some(1), Some(1), Some(2)]);
        assert!(agreement.takes(Before(3, 5)));
        assert!(!agreement.takes(Before(5, 4)), "5 and 4 stand for 2 and 1");
        assert!(agreement.takes(Before(4, 3)), "siblings of their own");
        assert!(agreement.takes(Before(1, 3)), "one holds the other, so it orders nothing");
        assert!(agreement.takes(Before(3, 1)));
    }
}
