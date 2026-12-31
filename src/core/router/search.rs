// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The search for one line's path: A* over the grid, with costs for length,
//! bends, crossings, shared lanes and runs along strips.

use super::grid::{grid_index, Grid};
use super::{Connection, Terminal};
use crate::core::geometry::{Point, Rect, Side};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const BEND: i64 = 48;
const CROSS: i64 = 144;
const SHARED: i64 = 600;
const BOUNDARY: i64 = 400;

/// A unit grid segment: the cell it leaves toward higher coordinates, and
/// whether it runs along x.
pub(super) type Lane = (usize, usize, bool);

/// What a search needs to know about the two lanes that leave a cell toward
/// higher coordinates, in one byte: these flags for the lane along x, and the
/// same flags one bit higher for the lane along y.
mod flag {
    /// The lane passes through an obstacle, or would leave the grid.
    pub const BLOCKED: u8 = 1;
    /// It runs along a strip.
    pub const ON_STRIP: u8 = 1 << 2;
    /// Another line's searched path runs along it, so it costs more to share.
    pub const USED: u8 = 1 << 4;
    /// Another line runs along it, its stubs included, so it costs more to cross.
    pub const HELD: u8 = 1 << 6;
}

/// How far the flags of a lane are shifted in its cell's byte.
fn shift(horizontal: bool) -> usize {
    !horizontal as usize
}

/// The lanes one connection may not use, and those along its strips. Its
/// obstacles and strips stay the same through every round, so this is worked
/// out once for all its searches.
pub(super) struct Tests {
    flags: Vec<u8>,
}

impl Tests {
    pub(super) fn new(grid: &Grid, connection: &Connection) -> Tests {
        let mut tests = Tests { flags: vec![0; grid.cells()] };
        let (nx, ny) = (grid.xs.len(), grid.ys.len());
        (0..ny).for_each(|iy| tests.flags[(nx - 1) * ny + iy] |= flag::BLOCKED << shift(true));
        (0..nx).for_each(|ix| tests.flags[ix * ny + ny - 1] |= flag::BLOCKED << shift(false));
        for o in &connection.obstacles {
            tests.mark(grid, o, true, flag::BLOCKED);
            tests.mark(grid, o, false, flag::BLOCKED);
        }
        connection.strips.horizontal.iter().for_each(|o| tests.mark(grid, o, true, flag::ON_STRIP));
        connection.strips.vertical.iter().for_each(|o| tests.mark(grid, o, false, flag::ON_STRIP));
        tests
    }

    /// Marks the horizontal or the vertical lanes that `o` meets: the ones
    /// `blocked` finds when it is asked about each.
    fn mark(&mut self, grid: &Grid, o: &Rect, horizontal: bool, flag: u8) {
        // `blocked` finds a lane's end by adding its length to its start.
        let end = |along: &[f64], i: usize| along[i] + (along[i] - along[i + 1]).abs();
        let starts = |along: &[f64], lo: f64, hi: f64| {
            let past = along.partition_point(|&v| v < hi).min(along.len() - 1);
            let near = along.partition_point(|&v| v <= lo).saturating_sub(2);
            (near..past).find(|&i| end(along, i) > lo).unwrap_or(past)..past
        };
        // Across its axis a lane has no width.
        let within = |across: &[f64], lo: f64, hi: f64| {
            let first = across.partition_point(|&v| v <= lo);
            first..across.partition_point(|&v| v < hi).max(first)
        };
        let (columns, rows) = if horizontal {
            (starts(&grid.xs, o.x, o.right()), within(&grid.ys, o.y, o.bottom()))
        } else {
            (within(&grid.xs, o.x, o.right()), starts(&grid.ys, o.y, o.bottom()))
        };
        for ix in columns {
            self.flags[grid.column(ix, rows.start, rows.len())].iter_mut().for_each(|f| *f |= flag << shift(horizontal));
        }
    }
}

/// The lanes that lines hold, with how many lines hold each, so that a line
/// can be taken out and put back.
pub(super) struct Lanes {
    ny: usize,
    flags: Vec<u8>,
    /// For each lane, how many searched paths and how many lines run along it.
    counts: Vec<[u32; 2]>,
}

impl Lanes {
    pub(super) fn new(grid: &Grid) -> Lanes {
        Lanes { ny: grid.ys.len(), flags: vec![0; grid.cells()], counts: vec![[0; 2]; grid.cells() * 2] }
    }

    /// Adds a line: the lanes of its searched path, and its stubs.
    pub(super) fn add(&mut self, path: &[Lane], stubs: &[Lane]) {
        self.change(path, stubs, |count| *count += 1);
    }

    /// Takes a line out that was added with the same lanes.
    pub(super) fn remove(&mut self, path: &[Lane], stubs: &[Lane]) {
        self.change(path, stubs, |count| *count -= 1);
    }

    fn change(&mut self, path: &[Lane], stubs: &[Lane], change: impl Fn(&mut u32)) {
        let kinds = path.iter().map(|lane| (lane, true)).chain(stubs.iter().map(|lane| (lane, false)));
        for (&(ix, iy, horizontal), searched) in kinds {
            let (cell, shift) = (ix * self.ny + iy, shift(horizontal));
            let [used, held] = &mut self.counts[cell * 2 + shift];
            if searched {
                change(used);
            }
            change(held);
            let now = if *used > 0 { flag::USED } else { 0 } | if *held > 0 { flag::HELD } else { 0 };
            self.flags[cell] = self.flags[cell] & !((flag::USED | flag::HELD) << shift) | now << shift;
        }
    }
}

const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// The number of a direction in `DIRS`.
fn dir_of(side: Side) -> usize {
    match side {
        Side::Right => 0,
        Side::Left => 1,
        Side::Bottom => 2,
        Side::Top => 3,
    }
}

fn lane_of(ix: usize, iy: usize, dir: usize) -> Lane {
    // A lane names the unit grid segment leaving the lower-coordinate vertex.
    match dir {
        0 => (ix, iy, true),
        1 => (ix - 1, iy, true),
        2 => (ix, iy, false),
        _ => (ix, iy - 1, false),
    }
}

/// The states a search has yet to look at: the lowest estimate comes out
/// first, and among equal ones the lowest state. Both are packed into one
/// number, the estimate in the high half: costs are never negative, and each
/// half has room for a drawing millions of pixels wide.
#[derive(Default)]
struct Queue(BinaryHeap<Reverse<u64>>);

impl Queue {
    fn push(&mut self, estimate: i64, state: usize) {
        debug_assert!(estimate >= 0 && estimate <= u32::MAX as i64 && state <= u32::MAX as usize);
        self.0.push(Reverse((estimate as u64) << 32 | state as u64));
    }

    fn pop(&mut self) -> Option<(i64, usize)> {
        self.0.pop().map(|Reverse(packed)| ((packed >> 32) as i64, packed as u32 as usize))
    }
}

/// How a search came to a state: at what cost, and from which state. These are
/// read out of order all the time, so they are kept small, with the same limits
/// as in `Queue`.
#[derive(Clone, Copy)]
struct Reached {
    cost: u32,
    from: u32,
}

const UNREACHED: Reached = Reached { cost: u32::MAX, from: u32::MAX };

/// The search's working arrays, kept between the searches of one `route`.
/// Only the states a search touched are reset for the next.
pub(super) struct Scratch {
    reached: Vec<Reached>,
    touched: Vec<usize>,
    queue: Queue,
}

impl Scratch {
    pub(super) fn new(grid: &Grid) -> Scratch {
        Scratch { reached: vec![UNREACHED; grid.cells() * 4], touched: Vec::new(), queue: Queue::default() }
    }

    fn reset(&mut self) {
        for &state in &self.touched {
            self.reached[state] = UNREACHED;
        }
        self.touched.clear();
        self.queue.0.clear();
    }

    /// Notes a way to `state` if it is the cheapest so far, with the distance
    /// `left` from there.
    fn reach(&mut self, state: usize, cost: i64, from: usize, left: i64) {
        let known = &mut self.reached[state];
        if cost < known.cost as i64 {
            if known.cost == UNREACHED.cost {
                self.touched.push(state);
            }
            *known = Reached { cost: cost as u32, from: from as u32 };
            self.queue.push(cost + left, state);
        }
    }
}

/// The grid points a search looked around. Another line's lanes can change its
/// result only where they touch one of them.
pub(super) struct Seen {
    words: Vec<u64>,
    ny: usize,
}

impl Seen {
    pub(super) fn new(grid: &Grid) -> Seen {
        Seen { words: vec![0; grid.cells().div_ceil(64)], ny: grid.ys.len() }
    }

    pub(super) fn insert(&mut self, cell: usize) {
        self.words[cell / 64] |= 1 << (cell % 64);
    }

    pub(super) fn touches(&self, &(ix, iy, in_x): &Lane) -> bool {
        let holds = |x: usize, y: usize| {
            let c = x * self.ny + y;
            self.words.get(c / 64).is_some_and(|w| w >> (c % 64) & 1 == 1)
        };
        holds(ix, iy) || if in_x { holds(ix + 1, iy) } else { holds(ix, iy + 1) }
    }

    /// Every cell the search looked around, in order.
    pub(super) fn cells(&self) -> impl Iterator<Item = usize> + '_ {
        // Clears the lowest bit of a word until none is left.
        let left = |word: u64| Some(word).filter(|&w| w != 0);
        let bits = move |word: u64| std::iter::successors(left(word), move |w| left(w & (w - 1))).map(u64::trailing_zeros);
        self.words.iter().enumerate().flat_map(move |(k, &word)| bits(word).map(move |bit| k * 64 + bit as usize))
    }
}

/// Where a search starts or ends: a cell, and the direction (in `DIRS`) the
/// path has there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stop {
    pub ix: usize,
    pub iy: usize,
    pub dir: usize,
}

/// One path to find: its settled ends, and the lanes the other lines hold.
pub(super) struct Query<'a> {
    pub start: Stop,
    pub goal: Stop,
    pub tests: &'a Tests,
    pub lanes: &'a Lanes,
}

impl<'a> Query<'a> {
    pub fn new(grid: &Grid, from: &Terminal, to: &Terminal, tests: &'a Tests, lanes: &'a Lanes) -> Query<'a> {
        let stop = |stem: Point, side: Side| Stop { ix: grid_index(&grid.xs, stem.0), iy: grid_index(&grid.ys, stem.1), dir: dir_of(side) };
        Query { start: stop(from.stem, from.outward), goal: stop(to.stem, to.outward.opposite()), tests, lanes }
    }

    /// All flags of the two lanes that leave each of `cells` toward higher
    /// coordinates.
    pub fn flags(&self, cells: std::ops::Range<usize>) -> impl Iterator<Item = u8> + '_ {
        self.tests.flags[cells.clone()].iter().zip(&self.lanes.flags[cells]).map(|(own, others)| own | others)
    }
}

/// The path a search found, and the lanes it occupies.
pub(super) type Found = (Vec<Point>, Vec<Lane>);

#[cfg(test)]
thread_local! {
    /// How many searches this thread has run, for tests that bound them.
    pub static SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A* between two stems. `seen` comes back with the cells it looked around.
/// What it finds depends only on the coordinates and flags at and beside those
/// cells, which `Searches` relies on.
pub(super) fn search(grid: &Grid, query: &Query, scratch: &mut Scratch, seen: &mut Seen) -> Option<Found> {
    #[cfg(test)]
    SEARCHES.set(SEARCHES.get() + 1);
    let &Query { start, goal, tests, lanes } = query;
    let ny = grid.ys.len();
    let state = |ix: usize, iy: usize, dir: usize| grid.cell(ix, iy) * 4 + dir;
    scratch.reset();
    let away = |values: &[f64], goal: usize| values.iter().map(|&v| (v - values[goal]).abs()).collect::<Vec<f64>>();
    let (away_x, away_y) = (away(&grid.xs, goal.ix), away(&grid.ys, goal.iy));
    let heuristic = |ix: usize, iy: usize| (away_x[ix] + away_y[iy]) as i64;
    let gaps = |values: &[f64]| values.windows(2).map(|w| (w[0] - w[1]).abs() as i64).collect::<Vec<i64>>();
    let (gaps_x, gaps_y) = (gaps(&grid.xs), gaps(&grid.ys));
    scratch.reach(state(start.ix, start.iy, start.dir), 0, UNREACHED.from as usize, heuristic(start.ix, start.iy));
    let mut finish = None;
    while let Some((estimate, current)) = scratch.queue.pop() {
        let dir = current % 4;
        let cell = current / 4;
        let (ix, iy) = (cell / ny, cell % ny);
        // A shorter way here was found after this entry was made, and has been
        // looked at already.
        let cost = scratch.reached[current].cost as i64;
        if estimate > cost + heuristic(ix, iy) {
            continue;
        }
        seen.insert(cell);
        let at_goal = (ix, iy) == (goal.ix, goal.iy);
        if at_goal && dir == goal.dir {
            finish = Some(current);
            break;
        }
        // The stem may be entered from the side when its straight approach is
        // blocked. The turn happens in place at the goal cell.
        if at_goal && dir != (goal.dir ^ 1) {
            scratch.reach(state(ix, iy, goal.dir), cost + BEND, current, 0);
        }
        // The lanes that leave this cell, by direction: a lane's flags are at
        // the end with the lower coordinate.
        let flags = |cell: usize| tests.flags[cell] | lanes.flags[cell];
        let edge = flag::BLOCKED << shift(true) | flag::BLOCKED << shift(false);
        let here = flags(cell);
        let left = if ix > 0 { flags(cell - ny) } else { edge };
        let above = if iy > 0 { flags(cell - 1) } else { edge };
        let leaving = [here >> shift(true), left >> shift(true), here >> shift(false), above >> shift(false)];
        // Going straight through a vertex that another route passes through
        // at right angles is a crossing.
        let crossed = if dir < 2 { (here & above) >> shift(false) } else { (here & left) >> shift(true) } & flag::HELD != 0;
        let turns = if dir < 2 { [2, 3] } else { [0, 1] };
        let moves = [(dir, if crossed { CROSS } else { 0 }), (turns[0], BEND), (turns[1], BEND)];
        for (next_dir, extra) in moves {
            let lane = leaving[next_dir];
            if lane & flag::BLOCKED != 0 {
                continue;
            }
            let (jx, jy, length) = match next_dir {
                0 => (ix + 1, iy, gaps_x[ix]),
                1 => (ix - 1, iy, gaps_x[ix - 1]),
                2 => (ix, iy + 1, gaps_y[iy]),
                _ => (ix, iy - 1, gaps_y[iy - 1]),
            };
            let strip_cost = if lane & flag::ON_STRIP != 0 { BOUNDARY } else { 0 };
            let shared_cost = if lane & flag::USED != 0 { SHARED + length * 4 } else { 0 };
            let total = cost + length + extra + strip_cost + shared_cost;
            scratch.reach(state(jx, jy, next_dir), total, current, heuristic(jx, jy));
        }
    }
    let end = finish?;
    let mut cells: Vec<usize> = std::iter::successors(Some(end), |&state| {
        Some(scratch.reached[state].from).filter(|&from| from != UNREACHED.from).map(|from| from as usize)
    })
    .collect();
    cells.reverse();
    let point_of = |cell: usize| (grid.xs[cell / 4 / ny], grid.ys[cell / 4 % ny]);
    let lanes = cells
        .windows(2)
        .filter(|w| w[1] / 4 != w[0] / 4)
        .map(|w| {
            let dir = w[1] % 4;
            let (dx, dy) = DIRS[dir];
            let (ix, iy) = (w[1] / 4 / ny, w[1] / 4 % ny);
            lane_of((ix as i32 - dx) as usize, (iy as i32 - dy) as usize, dir)
        })
        .collect();
    Some((cells.iter().map(|&cell| point_of(cell)).collect(), lanes))
}

#[cfg(test)]
mod tests {
    use super::super::grid::blocked;
    use super::super::Strips;
    use super::*;

    #[test]
    fn lanes_are_marked_where_a_rect_blocks_them() {
        let grid = Grid { xs: vec![0.0, 0.7, 8.0, 24.3, 40.0, 41.1, 64.0], ys: vec![-16.0, 0.0, 12.5, 13.1, 32.0, 56.0] };
        let rects = [
            Rect { x: 8.0, y: 0.0, w: 32.0, h: 13.1 },
            Rect { x: 24.3, y: 12.5, w: 16.8, h: 19.5 },
            Rect { x: 0.8, y: -20.0, w: 7.0, h: 90.0 },
            Rect { x: 24.4, y: 14.0, w: 3.0, h: 3.0 },
            Rect { x: 60.0, y: 50.0, w: 90.0, h: 90.0 },
            Rect { x: 200.0, y: 0.0, w: 10.0, h: 10.0 },
        ];
        let at = |ix: usize, iy: usize| (grid.xs[ix], grid.ys[iy]);
        for rect in rects {
            let end = Terminal::at((0.0, 0.0), Side::Right, 0.0);
            let connection = Connection { from: end, to: end, obstacles: vec![rect], strips: Strips::default() };
            let tests = Tests::new(&grid, &connection);
            for (ix, iy) in (0..grid.xs.len()).flat_map(|ix| (0..grid.ys.len()).map(move |iy| (ix, iy))) {
                let marked = |horizontal: bool| tests.flags[grid.cell(ix, iy)] >> shift(horizontal) & flag::BLOCKED != 0;
                let along_x = ix + 1 == grid.xs.len() || blocked(&[rect], at(ix, iy), at(ix + 1, iy));
                let along_y = iy + 1 == grid.ys.len() || blocked(&[rect], at(ix, iy), at(ix, iy + 1));
                assert_eq!((marked(true), marked(false)), (along_x, along_y), "{rect:?} at {:?}", at(ix, iy));
            }
        }
    }
}
