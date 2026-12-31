// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Nudging after routing: interior segments move along their own axis to
//! separate, straighten and spread lines, without crossing an obstacle or a
//! soft strip, and merging lines meet at one junction.

use super::grid::{blocked, simplify};
use super::lines::{Clashes, Lines, Settled};
use super::{Connection, Problem, Terminal};
use crate::core::ends;
use crate::core::geometry::{Point, Rect, GRID};
use crate::core::metrics::{Extent, Traced};
use std::collections::HashMap;

/// The closest two ends on one side may come when nudging slides them, which
/// is closer than slots are first spread: two arrowheads still read apart.
pub const SLIDE_GAP: f64 = 16.0;

/// Parallel lines of different connections closer than this read as one.
pub(super) const SEPARATION: f64 = 8.0;
/// Improvement rounds in `nudge`.
const NUDGE_ROUNDS: usize = 4;

/// An interior segment of a path: never the first or last, which stay on their
/// terminals' lines.
#[derive(Clone, Copy, Debug)]
struct Segment {
    path: usize,
    /// The segment runs from point `k` to point `k + 1`.
    k: usize,
    horizontal: bool,
    /// Its fixed coordinate: y for a horizontal segment, x for a vertical one.
    at: f64,
    /// Its extent along the other axis.
    span: (f64, f64),
    /// How far it may move without passing an obstacle or shortening a stem.
    range: (f64, f64),
    /// Its neighbours leave in opposite directions, as in a Z. Otherwise it is
    /// the bottom of a U.
    stair: bool,
}

fn coord(horizontal: bool, p: Point) -> f64 {
    if horizontal {
        p.1
    } else {
        p.0
    }
}

fn along(horizontal: bool, p: Point) -> f64 {
    if horizontal {
        p.0
    } else {
        p.1
    }
}

pub(super) fn is_orthogonal(path: &[Point]) -> bool {
    path.windows(2).all(|w| w[0].0 == w[1].0 || w[0].1 == w[1].1)
}

/// The box around all items, with room for lines that run outside them.
fn frame(problem: &Problem) -> Rect {
    let (x0, y0, x1, y1) = problem.bounds.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |(x0, y0, x1, y1), r| {
        (x0.min(r.x), y0.min(r.y), x1.max(r.right()), y1.max(r.bottom()))
    });
    if x0 > x1 {
        return Rect::default();
    }
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }.inflate(32.0)
}

/// What a path meets that it should keep off, worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Intrusions {
    /// Segments that pass through an obstacle.
    obstacles: usize,
    /// Segments that run along a strip.
    strips: usize,
}

impl Intrusions {
    /// What `path` meets of the obstacles and strips of `connection`, but for
    /// the obstacles that are its `own`.
    pub fn of(connection: &Connection, path: &[Point], own: impl Fn(&Rect) -> bool) -> Intrusions {
        let meets = |o: &Rect, w: &[Point]| blocked(std::slice::from_ref(o), w[0], w[1]);
        let hit = |w: &&[Point]| connection.obstacles.iter().any(|o| meets(o, w) && !own(o));
        let along = |w: &&[Point]| {
            let strips = if w[0].1 == w[1].1 { &connection.strips.horizontal } else { &connection.strips.vertical };
            blocked(strips, w[0], w[1])
        };
        Intrusions { obstacles: path.windows(2).filter(hit).count(), strips: path.windows(2).filter(along).count() }
    }

    /// Whether neither count is higher than in `other`.
    pub fn no_more(&self, other: &Intrusions) -> bool {
        self.obstacles <= other.obstacles && self.strips <= other.strips
    }
}

/// What a nudge needs to know about the problem.
struct Room<'a> {
    problem: &'a Problem,
    frame: Rect,
    /// Connections whose paths must not change: direct lines and failures.
    fixed: Vec<bool>,
}

impl Room<'_> {
    /// Segment `k` of path `i`, with the room it has to move in, or `None` when
    /// it cannot move. A neighbour may shrink to nothing, merging this segment
    /// into the one beyond it, but a terminal's own segment keeps at least its
    /// stem. A terminal's own segment moves only if the terminal may slide.
    fn segment(&self, path: &[Point], i: usize, k: usize) -> Option<Segment> {
        let last = path.len().checked_sub(2)?;
        if self.fixed[i] || last == 0 || k > last {
            return None;
        }
        let (a, b) = (path[k], path[k + 1]);
        let horizontal = a.1 == b.1;
        let at = coord(horizontal, a);
        let span = (along(horizontal, a).min(along(horizontal, b)), along(horizontal, a).max(along(horizontal, b)));
        let (from, to) = (&self.problem.connections[i].from, &self.problem.connections[i].to);
        // An end segment slides with its terminal, which keeps clear of its own box.
        let end = match () {
            _ if k == 0 => Some(from),
            _ if k == last => Some(to),
            _ => None,
        };
        let slide = match end {
            Some(t) => Some(t.slide?),
            None => None,
        };
        // A straight line's only segment slides with both of its terminals.
        let slide = match slide {
            Some((lo, hi)) if k == 0 && k == last => {
                let (to_lo, to_hi) = to.slide?;
                Some((lo.max(to_lo), hi.min(to_hi)))
            }
            other => other,
        };
        let neighbours =
            [(k > 0).then(|| (path[k - 1], (k == 1).then_some(from))), (k < last).then(|| (path[k + 2], (k + 1 == last).then_some(to)))];
        let open = slide.unwrap_or(if horizontal {
            (self.frame.y.min(at), self.frame.bottom().max(at))
        } else {
            (self.frame.x.min(at), self.frame.right().max(at))
        });
        let (lo, hi) = neighbours.iter().flatten().fold(open, |(lo, hi), &(far, terminal)| {
            let limit = terminal.map_or(coord(horizontal, far), |t| coord(horizontal, t.stem));
            if coord(horizontal, far) < at {
                (lo.max(limit.min(at)), hi)
            } else {
                (lo, hi.min(limit.max(at)))
            }
        });
        let connection = &self.problem.connections[i];
        let (own, across) = if horizontal {
            (&connection.strips.horizontal, &connection.strips.vertical)
        } else {
            (&connection.strips.vertical, &connection.strips.horizontal)
        };
        // The segment sweeps the area between its old and new lines, and its
        // neighbours grow or shrink along the ends of its span. An obstacle or a
        // strip along the segment bounds the move where it overlaps the span; a
        // strip along the neighbours, where it holds one of them. A segment
        // already inside one, which only a forced route has, stays where it is.
        let overlaps_span = |o_lo: f64, o_hi: f64| o_lo < span.1 && span.0 < o_hi;
        let holds_an_end = |o_lo: f64, o_hi: f64| [span.0, span.1].iter().any(|&e| o_lo < e && e < o_hi);
        let around_terminal =
            |o: &Rect| end.is_some_and(|t| o.x <= t.point.0 && t.point.0 <= o.right() && o.y <= t.point.1 && t.point.1 <= o.bottom());
        let bounds = connection
            .obstacles
            .iter()
            .chain(own)
            .map(|o| (o, &overlaps_span as &dyn Fn(f64, f64) -> bool))
            .chain(across.iter().map(|o| (o, &holds_an_end as &dyn Fn(f64, f64) -> bool)));
        let range = bounds.filter(|(o, _)| !around_terminal(o)).try_fold((lo, hi), |(lo, hi), (o, relevant)| {
            let (o_lo, o_hi, c_lo, c_hi) = if horizontal { (o.x, o.right(), o.y, o.bottom()) } else { (o.y, o.bottom(), o.x, o.right()) };
            match () {
                _ if !relevant(o_lo, o_hi) => Some((lo, hi)),
                _ if c_hi <= at => Some((lo.max(c_hi), hi)),
                _ if c_lo >= at => Some((lo, hi.min(c_lo))),
                _ => None,
            }
        });
        let stair = match neighbours {
            [Some((before, _)), Some((after, _))] => (coord(horizontal, before) < at) == (coord(horizontal, after) > at),
            _ => false,
        };
        Some(Segment { path: i, k, horizontal, at, span, range: range.unwrap_or((at, at)), stair })
    }

    /// Path `i` with segment `k` moved to `to` on its own axis, or `None` if that
    /// would not leave an orthogonal path that still leaves and enters along its
    /// terminals' stems. A neighbour shrinking to nothing merges the segments
    /// around it, and a run doubling back on itself folds away.
    fn moved(&self, path: &[Point], i: usize, k: usize, horizontal: bool, to: f64) -> Option<Vec<Point>> {
        let shifted = path.iter().enumerate().map(|(n, &p)| match (n == k || n == k + 1, horizontal) {
            (true, true) => (p.0, to),
            (true, false) => (to, p.1),
            (false, _) => p,
        });
        self.checked(i, simplify(shifted.collect()))
    }

    /// `next` as a path for connection `i`, if it is orthogonal and still leaves
    /// and enters along its terminals' stems.
    fn checked(&self, i: usize, next: Vec<Point>) -> Option<Vec<Point>> {
        let keeps_stem = |point: Point, next_point: Point, t: &Terminal| {
            let (dx, dy) = t.outward.out();
            let reach = (t.stem.0 - t.point.0) * dx + (t.stem.1 - t.point.1) * dy;
            let along = (next_point.0 - point.0) * dx + (next_point.1 - point.1) * dy;
            let straight = (next_point.0 - point.0) * dy - (next_point.1 - point.1) * dx;
            straight == 0.0 && along >= reach
        };
        let (from, to) = (&self.problem.connections[i].from, &self.problem.connections[i].to);
        let ends_kept = match next[..] {
            [a, b, .., c, d] if next.len() > 2 => keeps_stem(a, b, from) && keeps_stem(d, c, to),
            _ => true,
        };
        (is_orthogonal(&next) && ends_kept).then_some(next)
    }

    /// What `path` meets as the line of connection `i`. Obstacles around a terminal, which a
    /// line always starts in, do not count.
    fn intrusions(&self, i: usize, path: &[Point]) -> Intrusions {
        let (start, end) = (path[0], path[path.len() - 1]);
        let holds = |o: &Rect, p: Point| o.x <= p.0 && p.0 <= o.right() && o.y <= p.1 && p.1 <= o.bottom();
        Intrusions::of(&self.problem.connections[i], path, |o| holds(o, start) || holds(o, end))
    }

    fn segments(&self, path: &[Point], i: usize) -> Vec<Segment> {
        (0..path.len().saturating_sub(1)).filter_map(|k| self.segment(path, i, k)).collect()
    }
}

/// Grid positions in `range`, plus the lines of the segments two away, where a
/// move removes a jog.
fn candidates(path: &[Point], s: &Segment) -> Vec<f64> {
    let (lo, hi) = s.range;
    let grid = ((lo / GRID).ceil() as i64..=(hi / GRID).floor() as i64).map(|g| g as f64 * GRID);
    let merges = [s.k.checked_sub(1).map(|j| path[j]), path.get(s.k + 2).copied()].into_iter().flatten().map(|p| coord(s.horizontal, p));
    grid.chain(merges).filter(|&c| c >= lo && c <= hi && c != s.at).collect()
}

/// The best of some paths line `i` may take: the one that stands best, of
/// equal ones the one that moves least, and of those the first. Only a path
/// that stands better than the line does now counts. `tried` grows to hold
/// every path looked at.
struct Choice<'a> {
    lines: &'a Lines,
    i: usize,
    /// How the line must stand at least as well as: as it does now, then as the
    /// best path so far.
    limit: Clashes,
    best: Option<(f64, Vec<Point>)>,
    tried: Extent,
}

impl<'a> Choice<'a> {
    fn new(lines: &'a Lines, i: usize, tried: Extent) -> Choice<'a> {
        Choice { lines, i, limit: lines.standing(i), best: None, tried }
    }

    fn offer(&mut self, path: Vec<Point>, distance: f64) {
        let traced = Traced::new(&path);
        self.tried = self.tried.with(&traced.extent());
        let Some(standing) = self.lines.standing_while(self.i, &path, &traced, |s| *s <= self.limit) else { return };
        if standing < self.limit || self.best.as_ref().is_some_and(|(least, _)| distance.total_cmp(least).is_lt()) {
            self.limit = standing;
            self.best = Some((distance, path));
        }
    }

    fn result(self) -> (Option<Vec<Point>>, Extent) {
        (self.best.map(|(_, path)| path), self.tried)
    }
}

/// Moves each interior segment to the place in its range where its path stands
/// best, preferring small moves. Returns whether any moved. `settled` holds the
/// lines no move helped when they were last tried.
fn improve(room: &Room, lines: &mut Lines, settled: &mut [Option<Settled>]) -> bool {
    let mut changed = false;
    for (i, settled) in settled.iter_mut().enumerate() {
        if settled.as_ref().is_some_and(|s| lines.still_settled(s, &[i])) {
            continue;
        }
        let mut tried = lines.traced(i).extent();
        let mut moved = false;
        let mut k = 0;
        while k + 1 < lines.paths()[i].len() {
            let path = &lines.paths()[i];
            if let Some(s) = room.segment(path, i, k) {
                let mut choice = Choice::new(lines, i, tried);
                for c in candidates(path, &s) {
                    if let Some(p) = room.moved(path, i, k, s.horizontal, c) {
                        choice.offer(p, (c - s.at).abs());
                    }
                }
                let (best, reach) = choice.result();
                tried = reach;
                if let Some(path) = best {
                    lines.set(i, path);
                    moved = true;
                }
            }
            k += 1;
        }
        moved |= collapse_jogs(room, lines, i, &mut tried);
        *settled = (!moved).then(|| lines.settled(tried));
        changed |= moved;
    }
    changed
}

/// Removes jogs that single moves cannot: two parallel segments with one
/// between them move onto a common line, which may lie beyond both, when the
/// new path meets no more obstacles or strips than the old one and stands better.
/// `tried` grows to hold every path looked at.
fn collapse_jogs(room: &Room, lines: &mut Lines, i: usize, tried: &mut Extent) -> bool {
    let mut changed = false;
    let mut k = 0;
    while k + 4 <= lines.paths()[i].len() {
        let path = &lines.paths()[i];
        let (Some(a), Some(b)) = (room.segment(path, i, k), room.segment(path, i, k + 2)) else {
            k += 1;
            continue;
        };
        let mut places: Vec<f64> = candidates(path, &a).into_iter().chain(candidates(path, &b)).chain([a.at, b.at]).collect();
        places.sort_by(f64::total_cmp);
        places.dedup();
        let before = room.intrusions(i, path);
        // A terminal's own segment stays within its slide.
        let last = path.len() - 2;
        let slides =
            [(k == 0).then_some(room.problem.connections[i].from.slide), (k + 2 == last).then_some(room.problem.connections[i].to.slide)];
        let within = |c: f64| slides.iter().flatten().all(|slide| slide.is_some_and(|(lo, hi)| lo <= c && c <= hi));
        let mut choice = Choice::new(lines, i, *tried);
        for c in places.into_iter().filter(|&c| within(c)) {
            let shifted = path.iter().enumerate().map(|(n, &p)| match (n >= k && n <= k + 3, a.horizontal) {
                (true, true) => (p.0, c),
                (true, false) => (c, p.1),
                (false, _) => p,
            });
            let Some(next) = room.checked(i, simplify(shifted.collect())) else { continue };
            if room.intrusions(i, &next).no_more(&before) {
                choice.offer(next, (c - a.at).abs() + (c - b.at).abs());
            }
        }
        let (best, reach) = choice.result();
        *tried = reach;
        if let Some(path) = best {
            lines.set(i, path);
            changed = true;
        }
        k += 1;
    }
    changed
}

/// How far a joint move in `move_pairs` looks from each segment's line.
const PAIR_REACH: f64 = 48.0;

/// One of the places a segment may take in a joint move.
struct Place {
    distance: f64,
    path: Vec<Point>,
    traced: Traced,
    /// How the line would stand with this path against every other line.
    standing: Clashes,
}

/// The places near by that each segment of a line may take. They depend on the
/// line and those around it only, not on what it is tangled with, so they are
/// worked out once for all its pairs and kept until something near changes.
struct Places {
    settled: Settled,
    of_segments: Vec<(Segment, Vec<Place>)>,
}

impl Places {
    fn of(room: &Room, lines: &Lines, i: usize) -> Places {
        let path = &lines.paths()[i];
        let mut tried = lines.traced(i).extent();
        let mut of = |s: Segment| {
            let near = candidates(path, &s).into_iter().chain(std::iter::once(s.at)).filter(|c| (c - s.at).abs() <= PAIR_REACH);
            let place = |c: f64| {
                let path = room.moved(path, i, s.k, s.horizontal, c)?;
                let traced = Traced::new(&path);
                tried = tried.with(&traced.extent());
                let standing = lines.standing_as(i, &path, &traced);
                Some(Place { distance: (c - s.at).abs(), path, traced, standing })
            };
            (s, near.filter_map(place).collect())
        };
        let of_segments = room.segments(path, i).into_iter().map(&mut of).collect();
        Places { settled: lines.settled(tried), of_segments }
    }

    /// The places of each segment with how the line would stand there against
    /// every line but `other`, where that is better than `before`.
    fn apart<'a>(&'a self, other: &Traced, before: Clashes) -> Vec<(&'a Segment, Vec<(&'a Place, Clashes)>)> {
        let apart = |p: &'a Place| Some((p, p.standing - Clashes::between(&p.traced, other))).filter(|(_, apart)| *apart < before);
        self.of_segments.iter().map(|(s, places)| (s, places.iter().filter_map(apart).collect())).collect()
    }
}

/// What `move_pairs` keeps from one round to the next.
struct Pairs {
    /// The pairs no move helped when they were last tried.
    settled: HashMap<(usize, usize), Settled>,
    places: Vec<Option<Places>>,
}

/// Moves two parallel segments of different paths together, when their lines
/// cross or overlap and no single move helps: two lines change their order in a
/// channel together, since moving either alone puts them on one line first.
/// Returns whether any moved.
fn move_pairs(room: &Room, lines: &mut Lines, pairs: &mut Pairs) -> bool {
    let mut any = false;
    let count = lines.paths().len();
    for (i, j) in (0..count).flat_map(|i| (i + 1..count).map(move |j| (i, j))) {
        let between = Clashes::between(lines.traced(i), lines.traced(j));
        if between.crossings + between.overlaps == 0 || pairs.settled.get(&(i, j)).is_some_and(|s| lines.still_settled(s, &[i, j])) {
            continue;
        }
        for l in [i, j] {
            if !pairs.places[l].as_ref().is_some_and(|p| lines.still_settled(&p.settled, &[l])) {
                pairs.places[l] = Some(Places::of(room, lines, l));
            }
        }
        let (Some(first), Some(second)) = (&pairs.places[i], &pairs.places[j]) else { continue };
        match move_pair(lines, (i, first), (j, second)) {
            Some((path_i, path_j)) => {
                lines.set(i, path_i);
                lines.set(j, path_j);
                any = true;
            }
            None => {
                pairs.settled.insert((i, j), lines.settled(first.settled.tried().with(&second.settled.tried())));
            }
        }
    }
    any
}

/// The best joint move of lines `i` and `j` that makes them stand better, if
/// any, among the places of each.
fn move_pair(lines: &Lines, (i, first): (usize, &Places), (j, second): (usize, &Places)) -> Option<(Vec<Point>, Vec<Point>)> {
    let before = lines.standing(i) + lines.standing(j);
    // How a line moved stands against every line but the other of the pair does
    // not depend on where the other goes, so only the pair itself is counted
    // for each combination.
    let (first, second) = (first.apart(lines.traced(j), before), second.apart(lines.traced(i), before));
    let mut best: Option<(Clashes, f64, &Place, &Place)> = None;
    for (a, for_a) in &first {
        for (b, for_b) in &second {
            if a.horizontal != b.horizontal || a.span.0.max(b.span.0) >= a.span.1.min(b.span.1) {
                continue;
            }
            for (&(p, p_apart), &(q, q_apart)) in for_a.iter().flat_map(|p| for_b.iter().map(move |q| (p, q))) {
                let apart = p_apart + q_apart;
                // The pair can only add to this.
                if apart >= before || best.as_ref().is_some_and(|(least, ..)| apart > *least) {
                    continue;
                }
                // Each of the two has what lies between them.
                let between = Clashes::between(&p.traced, &q.traced);
                let all = apart + between + between;
                let distance = p.distance + q.distance;
                if all < before && best.as_ref().is_none_or(|(s, d, ..)| all.cmp(s).then(distance.total_cmp(d)).is_lt()) {
                    best = Some((all, distance, p, q));
                }
            }
        }
    }
    best.map(|(_, _, p, q)| (p.path.clone(), q.path.clone()))
}

fn find(parent: &[usize], x: usize) -> usize {
    std::iter::successors(Some(x), |&y| (parent[y] != y).then_some(parent[y])).last().unwrap()
}

/// Spreads the middle segments of Z shapes that share a channel evenly across
/// it, which centres a lone one in its gap. A group moves only if none of its
/// paths gains a crossing, an overlap, a close run or a bend.
fn spread(room: &Room, lines: &mut Lines) {
    let segments: Vec<Segment> = lines
        .paths()
        .iter()
        .enumerate()
        .flat_map(|(i, path)| room.segments(path, i))
        .filter(|s| s.stair && s.range.0 < s.range.1)
        .collect();
    let shares = |a: &Segment, b: &Segment| {
        a.horizontal == b.horizontal
            && a.span.0.max(b.span.0) < a.span.1.min(b.span.1)
            && a.range.0.max(b.range.0) < a.range.1.min(b.range.1)
    };
    let pairs = (0..segments.len()).flat_map(|i| (i + 1..segments.len()).map(move |j| (i, j)));
    let parent = pairs.filter(|&(i, j)| shares(&segments[i], &segments[j])).fold(
        (0..segments.len()).collect::<Vec<usize>>(),
        |mut parent, (i, j)| {
            let (a, b) = (find(&parent, i), find(&parent, j));
            parent[a.max(b)] = a.min(b);
            parent
        },
    );
    let mut roots: Vec<usize> = (0..segments.len()).map(|i| find(&parent, i)).collect();
    roots.sort_unstable();
    roots.dedup();
    for root in roots {
        let paths = lines.paths();
        let mut members: Vec<Segment> = (0..segments.len()).filter(|&i| find(&parent, i) == root).map(|i| segments[i]).collect();
        members.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.path.cmp(&b.path)));
        let mut owners: Vec<usize> = members.iter().map(|s| s.path).collect();
        owners.sort_unstable();
        owners.dedup();
        // One segment per path, still where it was found: earlier groups may have
        // changed the paths.
        let current = |s: &Segment| {
            paths[s.path].get(s.k + 1).is_some_and(|&p| coord(s.horizontal, p) == s.at && coord(s.horizontal, paths[s.path][s.k]) == s.at)
        };
        if owners.len() != members.len() || !members.iter().all(current) {
            continue;
        }
        let (lo, hi) = members.iter().fold((f64::MIN, f64::MAX), |(lo, hi), s| (lo.max(s.range.0), hi.min(s.range.1)));
        let count = members.len() as f64;
        if hi - lo < (count + 1.0) * SEPARATION {
            continue;
        }
        let even = |j: usize, step: f64| {
            let exact = lo + (hi - lo) * (j as f64 + 1.0) / (count + 1.0);
            let snapped = (exact / step).round() * step;
            if snapped > lo && snapped < hi {
                snapped
            } else {
                exact
            }
        };
        let targets = [GRID, GRID / 2.0, 1.0]
            .iter()
            .map(|&step| (0..members.len()).map(|j| even(j, step)).collect::<Vec<f64>>())
            .find(|t| t.windows(2).all(|w| w[1] - w[0] >= SEPARATION));
        let moved = targets.and_then(|targets| {
            let move_to = |(s, &to): (&Segment, &f64)| {
                room.moved(&paths[s.path], s.path, s.k, s.horizontal, to).filter(|path| path.len() == paths[s.path].len())
            };
            members.iter().zip(&targets).map(move_to).collect::<Option<Vec<Vec<Point>>>>()
        });
        let Some(moved) = moved else { continue };
        let before: Vec<(Vec<Point>, Clashes)> = members.iter().map(|s| (paths[s.path].clone(), lines.standing(s.path))).collect();
        members.iter().zip(moved).for_each(|(s, path)| lines.set(s.path, path));
        if members.iter().zip(&before).any(|(s, (_, before))| !lines.standing(s.path).no_worse(before)) {
            members.iter().zip(before).for_each(|(s, (path, _))| lines.set(s.path, path));
        }
    }
}

/// The nudging stage after routing (Wybrow et al. 2009, section 5). Segments
/// move along their own axis only, so terminals and stems stay put, and never
/// across an obstacle or a soft strip. First each segment finds its best place
/// and tangled pairs move together, then shared channels are spread evenly.
pub(super) fn nudge(problem: &Problem, paths: Vec<Vec<Point>>, fixed: Vec<bool>) -> Vec<Vec<Point>> {
    let room = Room { problem, frame: frame(problem), fixed };
    let mut lines = Lines::new(paths);
    let mut settled: Vec<Option<Settled>> = lines.paths().iter().map(|_| None).collect();
    let mut pairs = Pairs { settled: HashMap::new(), places: lines.paths().iter().map(|_| None).collect() };
    for _ in 0..NUDGE_ROUNDS {
        let moved = improve(&room, &mut lines, &mut settled);
        let paired = move_pairs(&room, &mut lines, &mut pairs);
        if !moved && !paired {
            break;
        }
    }
    spread(&room, &mut lines);
    join(&room, &mut lines);
    lines.into_paths()
}

/// Merging lines meet at one junction (Drawing principles, Lines: one junction
/// per merge). When two lines that share an end part a few pixels apart, the
/// segment where the line running on turns moves back to where the other turns,
/// if its line then stands no worse.
fn join(room: &Room, lines: &mut Lines) {
    for _ in 0..lines.paths().len() {
        let paths = lines.paths();
        let found = ends::near_misses(paths).into_iter().find_map(|(_, _, miss)| {
            let l = miss.runs_on;
            let path = &paths[l];
            let k = path.iter().position(|&p| p == miss.turn)?;
            // The trunk runs from `at` to `turn`; the turning segment crosses it.
            let along_x = miss.at.1 == miss.turn.1;
            let crossing = |a: Point, b: Point| if along_x { a.0 == b.0 } else { a.1 == b.1 };
            let s =
                [k.checked_sub(1), (k + 1 < path.len()).then_some(k)].into_iter().flatten().find(|&s| crossing(path[s], path[s + 1]))?;
            let to = if along_x { miss.at.0 } else { miss.at.1 };
            let moved = room.moved(path, l, s, !along_x, to).filter(|p| {
                room.intrusions(l, p) <= room.intrusions(l, path) && lines.standing_as(l, p, &Traced::new(p)) <= lines.standing(l)
            })?;
            Some((l, moved))
        });
        let Some((l, path)) = found else { break };
        lines.set(l, path);
    }
}
