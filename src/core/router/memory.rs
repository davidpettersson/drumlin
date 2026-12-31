// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! What the router remembers between problems. Layout steps that compare
//! layouts route the same diagram many times over, often with one box a little
//! larger, and routing is the costly part of drawing. An answer is only taken
//! from memory where routing afresh would give the same one.

use super::grid::Grid;
use super::search::{Found, Query, Seen, Stop};
use super::Solution;
use crate::core::geometry::Point;

/// Whole problems remembered.
const PROBLEMS: usize = 32;
/// Searches remembered for each line.
const SEARCHES: usize = 8;

#[derive(Default)]
pub(super) struct Memory {
    /// Recent problems by their keys and their solutions, least recently used
    /// first.
    solved: Vec<(Vec<u64>, Solution)>,
    pub searches: Searches,
}

impl Memory {
    /// The solution of the problem with this key, which becomes the most
    /// recently used one.
    pub fn solution(&mut self, key: &[u64]) -> Option<Solution> {
        let found = self.solved.iter().position(|(known, _)| known == key)?;
        self.solved[found..].rotate_left(1);
        self.solved.last().map(|(_, solution)| solution.clone())
    }

    pub fn remember(&mut self, key: Vec<u64>, solution: Solution) {
        if self.solved.len() >= PROBLEMS {
            self.solved.remove(0);
        }
        self.solved.push((key, solution));
    }
}

/// Recent searches of each line, least recently used first.
#[derive(Default)]
pub(super) struct Searches {
    by_line: Vec<Vec<Searched>>,
    /// How many searches were run rather than recalled, for tests that bound them.
    #[cfg(test)]
    pub run: usize,
}

/// A search and all it depended on: the part of the grid it looked at, called
/// its window, with the flags it read there. A search on another grid that has
/// the same coordinates and flags in the same places takes the same steps, as
/// the order of its states is by place too.
struct Searched {
    /// The coordinates of the start and the goal, and the directions there.
    ends: [(Point, usize); 2],
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// Whether the search looked at the grid's first column or row.
    at_edge: (bool, bool),
    /// For each cell of the window, which bits of its flags the search read
    /// and what they were.
    read: Vec<u8>,
    flags: Vec<u8>,
    /// What it found, with lanes counted from the window's first cell.
    found: Option<Found>,
}

/// The bits read at a cell the search looked around. Of the cells before it
/// along x and along y it read only the lane that leads to it.
const ALL: u8 = 0b1111_1111;
const ALONG_X: u8 = 0b0101_0101;
const ALONG_Y: u8 = 0b1010_1010;

fn ends(grid: &Grid, query: &Query) -> [(Point, usize); 2] {
    [query.start, query.goal].map(|Stop { ix, iy, dir }| ((grid.xs[ix], grid.ys[iy]), dir))
}

impl Searches {
    /// The result of an earlier search of `line` that would take the same steps
    /// for `query`, with the cells it looked around.
    pub fn recall(&mut self, line: usize, grid: &Grid, query: &Query) -> Option<(Option<Found>, Seen)> {
        let known = self.by_line.get_mut(line)?;
        let ends = ends(grid, query);
        let (found, x, y) = known.iter().enumerate().rev().find_map(|(k, s)| s.place(&ends, grid, query).map(|(x, y)| (k, x, y)))?;
        known[found..].rotate_left(1);
        known.last().map(|searched| searched.at(grid, x, y))
    }

    /// Remembers what a search of `line` found after looking around `seen`.
    pub fn remember(&mut self, line: usize, grid: &Grid, query: &Query, seen: &Seen, found: &Option<Found>) {
        #[cfg(test)]
        {
            self.run += 1;
        }
        if self.by_line.len() <= line {
            self.by_line.resize_with(line + 1, Vec::new);
        }
        let known = &mut self.by_line[line];
        if known.len() >= SEARCHES {
            known.remove(0);
        }
        known.push(Searched::new(grid, query, seen, found));
    }
}

impl Searched {
    fn new(grid: &Grid, query: &Query, seen: &Seen, found: &Option<Found>) -> Searched {
        let ny = grid.ys.len();
        let places = || seen.cells().map(|cell| (cell / ny, cell % ny));
        let (x0, x1, y0, y1) =
            places().fold((usize::MAX, 0, usize::MAX, 0), |(x0, x1, y0, y1), (ix, iy)| (x0.min(ix), x1.max(ix), y0.min(iy), y1.max(iy)));
        // The search also looked at the cells next to these.
        let (first_x, first_y) = (x0.saturating_sub(1), y0.saturating_sub(1));
        let (xs, ys) = (&grid.xs[first_x..(x1 + 2).min(grid.xs.len())], &grid.ys[first_y..(y1 + 2).min(ny)]);
        let mut read = vec![0; xs.len() * ys.len()];
        for (ix, iy) in places() {
            let cell = (ix - first_x) * ys.len() + iy - first_y;
            read[cell] = ALL;
            if ix > 0 {
                read[cell - ys.len()] |= ALONG_X;
            }
            if iy > 0 {
                read[cell - 1] |= ALONG_Y;
            }
        }
        let flags = (0..xs.len()).flat_map(|c| query.flags(grid.column(first_x + c, first_y, ys.len())));
        let flags = flags.zip(&read).map(|(flags, read)| flags & read).collect();
        let found = found.as_ref().map(|(points, lanes)| {
            (points.clone(), lanes.iter().map(|&(ix, iy, horizontal)| (ix - first_x, iy - first_y, horizontal)).collect())
        });
        Searched { ends: ends(grid, query), xs: xs.to_vec(), ys: ys.to_vec(), at_edge: (x0 == 0, y0 == 0), read, flags, found }
    }

    /// Where on `grid` this search's window lies, as the cell of its first
    /// corner, if a search for `query` would read the same there.
    fn place(&self, ends: &[(Point, usize); 2], grid: &Grid, query: &Query) -> Option<(usize, usize)> {
        let part = |all: &[f64], window: &[f64], at_edge: bool| {
            let first = all.partition_point(|&v| v < window[0]);
            (all.get(first..first + window.len()) == Some(window) && (!at_edge || first == 0)).then_some(first)
        };
        if self.ends != *ends {
            return None;
        }
        let (x, y) = (part(&grid.xs, &self.xs, self.at_edge.0)?, part(&grid.ys, &self.ys, self.at_edge.1)?);
        let height = self.ys.len();
        let mut columns = self.read.chunks(height).zip(self.flags.chunks(height)).enumerate();
        let same = columns.all(|(c, (read, flags))| {
            query.flags(grid.column(x + c, y, height)).zip(read).zip(flags).all(|((now, read), then)| now & read == *then)
        });
        same.then_some((x, y))
    }

    /// The result with the window's first corner at a cell of `grid`.
    fn at(&self, grid: &Grid, x: usize, y: usize) -> (Option<Found>, Seen) {
        let mut seen = Seen::new(grid);
        for (cell, _) in self.read.iter().enumerate().filter(|(_, &read)| read == ALL) {
            seen.insert(grid.cell(x + cell / self.ys.len(), y + cell % self.ys.len()));
        }
        let found = self
            .found
            .as_ref()
            .map(|(points, lanes)| (points.clone(), lanes.iter().map(|&(ix, iy, horizontal)| (ix + x, iy + y, horizontal)).collect()));
        (found, seen)
    }
}
