// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The lines while they are nudged, and how one of them stands against the
//! others: the comparison every step after the search makes.

use super::nudge::SEPARATION;
use crate::core::geometry::Point;
use crate::core::metrics::{bends, Between, Extent, Traced};

/// How a path fares against the others, worst first. Lower is better. Lines
/// lying on top of each other cannot be told apart, which is worse than a
/// crossing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Clashes {
    pub overlaps: usize,
    pub crossings: usize,
    /// Runs too close beside another line's.
    pub close: usize,
    pub bends: usize,
}

impl std::ops::Add for Clashes {
    type Output = Clashes;
    fn add(self, o: Clashes) -> Clashes {
        Clashes {
            overlaps: self.overlaps + o.overlaps,
            crossings: self.crossings + o.crossings,
            close: self.close + o.close,
            bends: self.bends + o.bends,
        }
    }
}

impl std::ops::Sub for Clashes {
    type Output = Clashes;
    fn sub(self, o: Clashes) -> Clashes {
        Clashes {
            overlaps: self.overlaps - o.overlaps,
            crossings: self.crossings - o.crossings,
            close: self.close - o.close,
            bends: self.bends - o.bends,
        }
    }
}

impl Clashes {
    /// What one line has with another, bends left out.
    pub fn between(a: &Traced, b: &Traced) -> Clashes {
        let Between { crossings, overlaps, close } = a.against(b, SEPARATION);
        Clashes { overlaps, crossings, close, bends: 0 }
    }

    /// Whether no count is higher than in `other`.
    pub fn no_worse(&self, other: &Clashes) -> bool {
        self.overlaps <= other.overlaps && self.crossings <= other.crossings && self.close <= other.close && self.bends <= other.bends
    }
}

/// A line that was changed: which, and where it was and is now.
struct Change {
    line: usize,
    was: Extent,
    is: Extent,
}

/// All lines of a problem, each with its runs worked out.
pub(super) struct Lines {
    paths: Vec<Vec<Point>>,
    traced: Vec<Traced>,
    changes: Vec<Change>,
}

/// A step that changed nothing: when it was tried, and the space all the lines
/// it tried lie in. Trying it again changes nothing either, until its own
/// lines change or another line in that space does.
pub(super) struct Settled {
    at: usize,
    tried: Extent,
}

impl Settled {
    pub fn tried(&self) -> Extent {
        self.tried
    }
}

impl Lines {
    pub fn new(paths: Vec<Vec<Point>>) -> Lines {
        Lines { traced: paths.iter().map(|p| Traced::new(p)).collect(), paths, changes: Vec::new() }
    }

    pub fn paths(&self) -> &[Vec<Point>] {
        &self.paths
    }

    pub fn into_paths(self) -> Vec<Vec<Point>> {
        self.paths
    }

    pub fn traced(&self, i: usize) -> &Traced {
        &self.traced[i]
    }

    pub fn set(&mut self, i: usize, path: Vec<Point>) {
        let traced = Traced::new(&path);
        self.changes.push(Change { line: i, was: self.traced[i].extent(), is: traced.extent() });
        self.traced[i] = traced;
        self.paths[i] = path;
    }

    /// How line `i` stands as it is.
    pub fn standing(&self, i: usize) -> Clashes {
        self.standing_as(i, &self.paths[i], &self.traced[i])
    }

    /// How line `i` would stand with another path.
    pub fn standing_as(&self, i: usize, path: &[Point], traced: &Traced) -> Clashes {
        self.standing_while(i, path, traced, |_| true).unwrap_or_default()
    }

    /// How a line would stand with this path against every line but `i`, or
    /// `None` as soon as the counts so far fail `holds`. Counts only grow as
    /// lines are added, so a test that some counts fail must fail for all
    /// higher ones.
    pub fn standing_while(&self, i: usize, path: &[Point], traced: &Traced, holds: impl Fn(&Clashes) -> bool) -> Option<Clashes> {
        let alone = Clashes { bends: bends(path), ..Clashes::default() };
        if !holds(&alone) {
            return None;
        }
        self.traced.iter().enumerate().filter(|&(j, _)| j != i).try_fold(alone, |sum, (_, other)| {
            if !traced.extent().near(&other.extent(), SEPARATION) {
                return Some(sum);
            }
            Some(sum + Clashes::between(traced, other)).filter(&holds)
        })
    }

    /// Notes that a step changed nothing, having tried lines in `tried`.
    pub fn settled(&self, tried: Extent) -> Settled {
        Settled { at: self.changes.len(), tried }
    }

    /// Whether trying a step on the lines `own` again would change nothing.
    pub fn still_settled(&self, settled: &Settled, own: &[usize]) -> bool {
        let near = |e: &Extent| settled.tried.near(e, SEPARATION);
        self.changes[settled.at..].iter().all(|c| !own.contains(&c.line) && !near(&c.was) && !near(&c.is))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_settled_until_something_near_changes() {
        let run = |y: f64| vec![(0.0, y), (100.0, y)];
        let mut lines = Lines::new(vec![run(0.0), run(4.0), run(200.0)]);
        assert_eq!(lines.standing(0), Clashes { close: 1, ..Clashes::default() });
        let settled = lines.settled(lines.traced(0).extent());
        assert!(lines.still_settled(&settled, &[0]));
        lines.set(2, run(100.0));
        assert!(lines.still_settled(&settled, &[0]), "a change far away does not matter");
        lines.set(1, run(100.0));
        assert!(!lines.still_settled(&settled, &[0]), "a line near by moved away");
        assert_eq!(lines.standing(0), Clashes::default());
        let settled = lines.settled(lines.traced(0).extent());
        lines.set(0, run(100.0));
        assert!(!lines.still_settled(&settled, &[0]), "the line itself moved");
    }

    #[test]
    fn a_standing_is_given_up_as_soon_as_it_fails() {
        let across = vec![(50.0, -50.0), (50.0, 50.0)];
        let lines = Lines::new(vec![vec![(0.0, 0.0), (100.0, 0.0)], across.clone(), across]);
        let at_most = |n: usize| lines.standing_while(0, &lines.paths()[0], lines.traced(0), |s| s.crossings <= n);
        assert_eq!(at_most(2), Some(lines.standing(0)));
        assert_eq!(at_most(1), None);
    }
}
