// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The grid and the search: a sparse grid of candidate lines beside items,
//! between walls and through terminals, and A* over it with costs for length,
//! bends, crossings and shared lanes. `route` runs the whole pipeline.

use super::l_over_z::prefer_l;
use super::memory::{Memory, Searches};
use super::nudge::nudge;
use super::search::{search, Lane, Lanes, Query, Scratch, Seen, Tests};
use super::{manhattan, Body, Connection, Problem, Solution, Strips, Terminal};
use crate::core::geometry::{snap, snap_up, Point, Rect, GRID};
use crate::core::metrics;
use std::cell::RefCell;

/// Terminals facing each other this close together get a straight or shared-lane path.
const NARROW: f64 = 48.0;
const ROUNDS: usize = 3;

pub(super) struct Grid {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
}

impl Grid {
    pub fn cells(&self) -> usize {
        self.xs.len() * self.ys.len()
    }

    pub fn cell(&self, ix: usize, iy: usize) -> usize {
        ix * self.ys.len() + iy
    }

    /// The `count` cells of column `ix` from row `iy` on.
    pub fn column(&self, ix: usize, iy: usize, count: usize) -> std::ops::Range<usize> {
        self.cell(ix, iy)..self.cell(ix, iy) + count
    }
}

pub(super) fn grid_index(values: &[f64], v: f64) -> usize {
    values.partition_point(|&x| x < v - 0.01)
}

fn sorted(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    values
}

fn lanes_between(edges: Vec<f64>) -> Vec<f64> {
    sorted(edges)
        .windows(2)
        .flat_map(|pair| {
            let gap = pair[1] - pair[0];
            let middle = snap((pair[0] + pair[1]) / 2.0);
            let centre = (gap >= 16.0).then_some(vec![middle]);
            let near = (gap >= 48.0).then_some(vec![middle - 8.0, middle + 8.0]);
            let far = (gap >= 64.0).then_some(vec![middle - 16.0, middle + 16.0]);
            [centre, near, far].into_iter().flatten().flatten()
        })
        .collect()
}

pub(super) fn blocked(rects: &[Rect], a: Point, b: Point) -> bool {
    // Zero-width rect: travel exactly on an inflated boundary keeps clearance and is allowed.
    let segment = Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (a.0 - b.0).abs(), h: (a.1 - b.1).abs() };
    rects.iter().any(|o| o.intersects(&segment))
}

/// The unit lanes of a straight run between two grid points. Direct lines and
/// stems never enter the search, but another route can still cross them.
fn run_lanes(grid: &Grid, a: Point, b: Point) -> Vec<Lane> {
    let (ax, ay, bx, by) = (grid_index(&grid.xs, a.0), grid_index(&grid.ys, a.1), grid_index(&grid.xs, b.0), grid_index(&grid.ys, b.1));
    let horizontal = (ax.min(bx)..ax.max(bx)).map(|ix| (ix, ay, true));
    let vertical = (ay.min(by)..ay.max(by)).map(|iy| (ax, iy, false));
    horizontal.chain(vertical).collect()
}

/// Drops repeated points and interior points of straight runs, including a run
/// that doubles back on itself, until none is left.
pub(super) fn simplify(points: Vec<Point>) -> Vec<Point> {
    let once = |points: &[Point]| {
        points.iter().fold(Vec::new(), |mut out: Vec<Point>, &p| {
            if let [.., a, b] = out[..] {
                if (a.0 == b.0 && b.0 == p.0) || (a.1 == b.1 && b.1 == p.1) {
                    out.pop();
                }
            }
            if out.last() != Some(&p) {
                out.push(p);
            }
            out
        })
    };
    let next = once(&points);
    if next.len() == points.len() {
        next
    } else {
        simplify(next)
    }
}

/// Distance from `from` to `to` along `from`'s outward direction, when the
/// terminals face each other. `None` when they do not.
fn facing_distance(from: &Terminal, to: &Terminal) -> Option<f64> {
    let (ux, uy) = from.outward.out();
    let along = (to.point.0 - from.point.0) * ux + (to.point.1 - from.point.1) * uy;
    (to.outward == from.outward.opposite() && along > 0.0).then_some(along)
}

/// Terminals after narrow-gap adjustment, with any added search line.
struct Settled {
    from: Terminal,
    to: Terminal,
    lane_x: Option<f64>,
    lane_y: Option<f64>,
}

/// In a narrow gap, both stems meet on one centre lane instead of overshooting.
/// Connections fanning out of one point then share a trunk.
fn settle_stems(connection: &Connection) -> Settled {
    let (from, to) = (connection.from, connection.to);
    let (a, b) = (from.point, to.point);
    let unchanged = Settled { from, to, lane_x: None, lane_y: None };
    // The shared lane, as near the middle as both ends' reach allows.
    let lane = |a: f64, b: f64| {
        let (lo, hi) = if a < b { (a + from.reach(), b - to.reach()) } else { (b + to.reach(), a - from.reach()) };
        let (middle, lo, hi) = (snap((a + b) / 2.0), snap_up(lo, GRID), (hi / GRID).floor() * GRID);
        if lo <= hi {
            middle.clamp(lo, hi)
        } else {
            middle
        }
    };
    match facing_distance(&from, &to) {
        Some(along) if along < NARROW && from.outward.is_vertical_edge() => {
            let x = lane(a.0, b.0);
            Settled { from: Terminal { stem: (x, a.1), ..from }, to: Terminal { stem: (x, b.1), ..to }, lane_x: Some(x), lane_y: None }
        }
        Some(along) if along < NARROW => {
            let y = lane(a.1, b.1);
            Settled { from: Terminal { stem: (a.0, y), ..from }, to: Terminal { stem: (b.0, y), ..to }, lane_x: None, lane_y: Some(y) }
        }
        _ => unchanged,
    }
}

fn build_grid(problem: &Problem, settled: &[Settled]) -> Grid {
    let beside = |lo: f64, hi: f64| [snap(lo - 16.0), snap(hi + 16.0), snap(lo - 24.0), snap(hi + 24.0)];
    let ends = |c: &Connection| [c.from.point, c.from.stem, c.to.point, c.to.stem];
    let xs = problem.bounds.iter().flat_map(|r| beside(r.x, r.right()));
    let ys = problem.bounds.iter().flat_map(|r| beside(r.y, r.bottom()));
    let wall_xs = lanes_between(problem.walls.iter().flat_map(|o| [o.x, o.right()]).collect());
    let wall_ys = lanes_between(problem.walls.iter().flat_map(|o| [o.y, o.bottom()]).collect());
    let term_xs = problem.connections.iter().flat_map(|c| ends(c).map(|p| p.0));
    let term_ys = problem.connections.iter().flat_map(|c| ends(c).map(|p| p.1));
    let extra_xs = settled.iter().filter_map(|s| s.lane_x);
    let extra_ys = settled.iter().filter_map(|s| s.lane_y);
    Grid {
        xs: sorted(xs.chain(wall_xs).chain(term_xs).chain(extra_xs).collect()),
        ys: sorted(ys.chain(wall_ys).chain(term_ys).chain(extra_ys).collect()),
    }
}

/// Facing, aligned terminals in a narrow gap are joined by one straight line.
fn is_direct(from: &Terminal, to: &Terminal) -> bool {
    let aligned = if from.outward.is_vertical_edge() { from.point.1 == to.point.1 } else { from.point.0 == to.point.0 };
    aligned && facing_distance(from, to).is_some_and(|along| along <= NARROW)
}

/// Every value in a problem, numbers by their exact bits, so two problems have
/// the same key only when they are the same. The patterns name every field, so
/// a field added later must be added here too.
fn key(problem: &Problem) -> Vec<u64> {
    let mut out = Vec::new();
    let rects = |out: &mut Vec<u64>, rects: &[Rect]| {
        out.push(rects.len() as u64);
        out.extend(rects.iter().flat_map(|&Rect { x, y, w, h }| [x, y, w, h].map(f64::to_bits)));
    };
    let terminal = |out: &mut Vec<u64>, &Terminal { point, stem, outward, slide, body }: &Terminal| {
        out.extend([point.0, point.1, stem.0, stem.1].map(f64::to_bits));
        out.push(outward as u64);
        match slide {
            Some((lo, hi)) => out.extend([1, lo.to_bits(), hi.to_bits()]),
            None => out.push(0),
        }
        match body {
            Some(Body { rect: Rect { x, y, w, h }, inset, sides, head }) => {
                out.push(1);
                out.extend([x, y, w, h, inset, head].map(f64::to_bits));
                out.extend(sides.map(u64::from));
            }
            None => out.push(0),
        }
    };
    let Problem { bounds, walls, connections, centred } = problem;
    rects(&mut out, bounds);
    rects(&mut out, walls);
    out.push(connections.len() as u64);
    for Connection { from, to, obstacles, strips: Strips { horizontal, vertical } } in connections {
        terminal(&mut out, from);
        terminal(&mut out, to);
        rects(&mut out, obstacles);
        rects(&mut out, horizontal);
        rects(&mut out, vertical);
    }
    out.push(u64::from(*centred));
    out
}

/// Routes problems, and remembers what it worked out. Make one for each
/// drawing and use it for every layout tried: a later drawing gains nothing
/// from the memory of an earlier one.
#[derive(Default)]
pub struct Router {
    memory: RefCell<Memory>,
}

impl Router {
    /// Routes all connections: short ones first, then two rip-up rounds to
    /// settle shared-lane conflicts. The same problem always gets the same
    /// solution, so a recent one is answered from memory.
    pub fn route(&self, problem: &Problem) -> Solution {
        let key = key(problem);
        let mut memory = self.memory.borrow_mut();
        memory.solution(&key).unwrap_or_else(|| {
            let solution = route_afresh(problem, &mut memory.searches);
            memory.remember(key, solution.clone());
            solution
        })
    }

    /// How many path searches it has run.
    #[cfg(test)]
    pub fn searches(&self) -> usize {
        self.memory.borrow().searches.run
    }
}

/// `route` for a problem it does not remember: settles the stems, builds the grid, routes
/// every connection over three rounds, then nudges and turns Zs into Ls.
pub(super) fn route_afresh(problem: &Problem, searches: &mut Searches) -> Solution {
    let settled: Vec<Settled> = problem.connections.iter().map(settle_stems).collect();
    let grid = build_grid(problem, &settled);
    let count = settled.len();
    let span = |e: usize| manhattan(settled[e].from.point, settled[e].to.point) as i64;
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|&e| (span(e), e));
    let mut paths: Vec<Vec<Point>> = vec![Vec::new(); count];
    let mut lanes: Vec<Vec<Lane>> = vec![Vec::new(); count];
    // What other routes must count as crossings: `lanes` plus direct lines and stems.
    let mut stubs: Vec<Vec<Lane>> = vec![Vec::new(); count];
    let mut failed = Vec::new();
    let mut scratch = Scratch::new(&grid);
    let mut tests: Vec<Option<Tests>> = (0..count).map(|_| None).collect();
    let mut held = Lanes::new(&grid);
    let mut seen: Vec<Option<Seen>> = (0..count).map(|_| None).collect();
    let mut lost = vec![false; count];
    for round in 0..ROUNDS {
        for &e in &order {
            let Settled { from, to, .. } = &settled[e];
            if is_direct(from, to) {
                paths[e] = vec![from.point, to.point];
                lanes[e] = Vec::new();
                if round == 0 {
                    stubs[e] = run_lanes(&grid, from.point, to.point);
                    held.add(&[], &stubs[e]);
                    for s in seen.iter_mut() {
                        if s.as_ref().is_some_and(|s| stubs[e].iter().any(|l| s.touches(l))) {
                            *s = None;
                        }
                    }
                }
                continue;
            }
            if seen[e].is_some() {
                // Nothing this line looked at has changed since: same result.
                if round == ROUNDS - 1 && lost[e] {
                    failed.push(e);
                }
                continue;
            }
            // The line itself is no reason to avoid a lane.
            held.remove(&lanes[e], &stubs[e]);
            let tests = &*tests[e].get_or_insert_with(|| Tests::new(&grid, &problem.connections[e]));
            let query = Query::new(&grid, from, to, tests, &held);
            let (found, looked) = searches.recall(e, &grid, &query).unwrap_or_else(|| {
                let mut looked = Seen::new(&grid);
                let found = search(&grid, &query, &mut scratch, &mut looked);
                searches.remember(e, &grid, &query, &looked, &found);
                (found, looked)
            });
            lost[e] = found.is_none();
            if lost[e] && round == ROUNDS - 1 {
                failed.push(e);
            }
            let (points, found) = found.unwrap_or_else(|| (vec![from.stem, to.stem], Vec::new()));
            let full = std::iter::once(from.point).chain(points).chain(std::iter::once(to.point)).collect();
            paths[e] = simplify(full);
            let changed: Vec<Lane> =
                lanes[e].iter().filter(|l| !found.contains(l)).chain(found.iter().filter(|l| !lanes[e].contains(l))).copied().collect();
            let first = stubs[e].is_empty() && round == 0;
            lanes[e] = found;
            stubs[e] = run_lanes(&grid, from.point, from.stem).into_iter().chain(run_lanes(&grid, to.stem, to.point)).collect();
            held.add(&lanes[e], &stubs[e]);
            let fresh_stubs: &[Lane] = if first { &stubs[e] } else { &[] };
            for (o, s) in seen.iter_mut().enumerate() {
                if o != e && s.as_ref().is_some_and(|s| changed.iter().chain(fresh_stubs).any(|l| s.touches(l))) {
                    *s = None;
                }
            }
            seen[e] = Some(looked);
        }
    }
    let fixed: Vec<bool> = (0..count).map(|e| failed.contains(&e) || is_direct(&settled[e].from, &settled[e].to)).collect();
    let paths = nudge(problem, paths, fixed.clone());
    let paths = prefer_l(problem, paths, &fixed);
    // An L can free the room two other lines were fighting over: lines still
    // lying on top of each other get one more nudge.
    let overlaps = |paths: &[Vec<Point>]| metrics::measure(paths).overlaps;
    let paths = match overlaps(&paths) {
        0 => paths,
        before => {
            let again = nudge(problem, paths.clone(), fixed);
            if overlaps(&again) < before {
                again
            } else {
                paths
            }
        }
    };
    Solution { paths, failed }
}
