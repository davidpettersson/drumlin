// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Helpers shared by the box-and-line kinds that use the layered layout and the
//! router: component, package and state. Each kind keeps its own adapter stages
//! (`aligned`, `arranged`, `grown`, `route`) and passes plain data here.

use crate::core::align::{self, Align};
use crate::core::geometry::{Direction, Rect};
use crate::core::grow::{content, Room};
use crate::core::layered::{self, Constraint, Graph, Insets, Layout, Orders, Spacing};
use crate::core::metrics::Standing;

/// The clear gap a line keeps from a box's outline.
pub(super) const CLEAR: f64 = 8.0;

/// A layout hint from the source, as node indices.
#[derive(Clone, Copy, Debug)]
pub enum Hint {
    /// First node is placed before the second on the main axis.
    Main(usize, usize),
    /// First node is placed before the second on the cross axis.
    Cross(usize, usize),
    SameRank(usize, usize),
}

/// The layered layout's constraint for a hint.
pub(super) fn hint_constraint(hint: &Hint) -> Constraint {
    match *hint {
        Hint::Main(a, b) => Constraint::Before(a, b),
        Hint::Cross(a, b) => Constraint::AcrossBefore(a, b),
        Hint::SameRank(a, b) => Constraint::SameRank(a, b),
    }
}

/// The layout of `g` with chains in columns, and the layout without.
pub(super) fn layouts(g: &Graph, orders: &mut Orders) -> [Layout; 2] {
    let plain = Graph { spacing: Spacing { columns: false, ..g.spacing }, ..g.clone() };
    [layered::layout(g, orders), layered::layout(&plain, orders)]
}

/// A box's outline as obstacles, `CLEAR` wide. A box with a tab of size
/// `(w, h)` on its top left, such as a package, keeps the tab free as a
/// separate box.
pub(super) fn outline(r: Rect, tab: Option<(f64, f64)>) -> Vec<Rect> {
    match tab {
        Some((w, h)) => vec![Rect { x: r.x, y: r.y + h, w: r.w, h: r.h - h }.inflate(CLEAR), Rect { x: r.x, y: r.y, w, h }.inflate(CLEAR)],
        None => vec![r.inflate(CLEAR)],
    }
}

/// How the boxes of a diagram nest, as plain data. Every vector is indexed
/// like the nodes, and box 0 is the root.
pub(super) struct Frame {
    pub direction: Direction,
    pub parents: Vec<Option<usize>>,
    pub insets: Vec<Insets>,
    /// `(note, anchor)` pairs.
    pub notes: Vec<(usize, usize)>,
}

impl Frame {
    /// An alignment that moves nothing yet: the caller adds what pulls and
    /// which families to centre.
    pub fn align(&self) -> Align {
        Align {
            direction: self.direction,
            parents: self.parents.clone(),
            insets: self.insets.clone(),
            margins: vec![(0.0, 0.0); self.parents.len()],
            gap: Spacing::default().item_gap,
            pulls: Vec::new(),
            families: Vec::new(),
            tied: self.notes.clone(),
            trains: true,
        }
    }

    /// Room to grow for the boxes `growable`, inside their containers. `ends`
    /// are the two boxes of each line.
    pub fn room(&self, rects: &[Rect], growable: Vec<bool>, ends: Vec<(usize, usize)>) -> Room {
        let within = self.parents.iter().map(|parent| parent.map_or(rects[0], |p| content(rects[p], self.insets[p], 8.0)));
        Room {
            direction: self.direction,
            growable,
            parents: self.parents.clone(),
            within: within.collect(),
            keep_out: Vec::new(),
            via: vec![None; ends.len()],
            ends,
        }
    }
}

/// `g` with its boxes aligned, and the root grown to hold them.
pub(super) fn moved(g: &Layout, room: &Align) -> Layout {
    Layout { rects: align::with_root(align::align(g.rects.clone(), room), &room.parents), ..g.clone() }
}

/// `room` with every family a balanced fan, whatever leads it.
pub(super) fn fans(room: &Align, rects: &[Rect], links: &[(usize, usize)]) -> Align {
    Align { families: align::balanced(room.direction, rects, links), trains: false, ..room.clone() }
}

/// The layout to keep of `start`, the one with leaders lined up and the one
/// with balanced fans. Alignment cannot see routes, so neither may fail more
/// routes, or fail as many and cross more; a layout that fails fewer may cross
/// more, since a line with no clear route is drawn straight through whatever is
/// in the way. Lining up leaders must also add no bends; a fan may, to meet the
/// middles. `led_fits` is the kind's own condition on the leaders,
/// and `fan_first` settles which of two good ones is drawn.
pub(super) fn keep_aligned(
    start: (Layout, Standing),
    led: (Layout, Standing),
    fan: (Layout, Standing),
    led_fits: bool,
    fan_first: impl FnOnce(&Layout, &Layout) -> bool,
) -> Layout {
    // Compared as a tuple: failures first, then crossings.
    let graver = |s: &Standing| (s.failed, s.crossings);
    let holds = |s: &Standing| graver(s) <= graver(&start.1);
    match (led_fits && holds(&led.1) && led.1.bends <= start.1.bends, holds(&fan.1)) {
        (true, true) if fan_first(&led.0, &fan.0) => fan.0,
        (true, _) => led.0,
        (false, true) => fan.0,
        (false, false) => start.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which layout `keep_aligned` keeps, given (failed, crossings, overlaps,
    /// bends) of the start, the leaders and the fan, with the fan first on a tie.
    fn kept(start: [usize; 4], led: [usize; 4], fan: [usize; 4], led_fits: bool, fan_first: bool) -> usize {
        let layout = |n: usize, [failed, crossings, overlaps, bends]: [usize; 4]| {
            let rects = vec![Rect { x: n as f64, y: 0.0, w: 1.0, h: 1.0 }];
            (Layout { rects, labels: vec![] }, Standing { failed, crossings, overlaps, bends })
        };
        keep_aligned(layout(0, start), layout(1, led), layout(2, fan), led_fits, |_, _| fan_first).rects[0].x as usize
    }

    #[test]
    fn an_aligned_layout_may_cross_more_only_to_save_a_route() {
        let worse = [0, 3, 0, 0];
        assert_eq!(kept([0, 2, 0, 5], worse, worse, true, false), 0, "crosses more and saves no route");
        assert_eq!(kept([1, 2, 0, 5], worse, worse, true, false), 1, "crosses more but saves a route");
        assert_eq!(kept([0, 2, 0, 5], [1, 0, 0, 0], [1, 0, 0, 0], true, false), 0, "fewer crossings do not pay for a route");
    }

    #[test]
    fn leaders_add_no_bends_and_a_fan_may() {
        let start = [0, 0, 0, 2];
        assert_eq!(kept(start, [0, 0, 0, 3], [0, 0, 0, 4], true, false), 2);
        assert_eq!(kept(start, [0, 0, 0, 2], [0, 0, 0, 4], true, false), 1);
        assert_eq!(kept(start, [0, 0, 0, 2], [0, 0, 0, 2], true, true), 2, "both are good, and the kind prefers the fan");
        assert_eq!(kept(start, [0, 0, 0, 2], [0, 1, 0, 0], false, true), 0, "neither fits");
    }

    #[test]
    fn a_tab_is_a_separate_obstacle() {
        let r = Rect { x: 0.0, y: 0.0, w: 100.0, h: 80.0 };
        assert_eq!(outline(r, None), vec![r.inflate(CLEAR)]);
        let tabbed = outline(r, Some((40.0, 16.0)));
        assert_eq!(tabbed[0], Rect { x: 0.0, y: 16.0, w: 100.0, h: 64.0 }.inflate(CLEAR));
        assert_eq!(tabbed[1], Rect { x: 0.0, y: 0.0, w: 40.0, h: 16.0 }.inflate(CLEAR));
    }
}
