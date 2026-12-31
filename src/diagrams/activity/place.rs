// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Gives every measured block its position, from the top of the page down, and
//! joins the blocks with flows.

use super::arms::Tail;
use super::layout::{Edge, Label, Layout, Node, NodeKind, NoteBox};
use super::measure::*;
use crate::core::geometry::{snap, Point, Rect, GRID};
use crate::core::glyphs::NOTE_WRAP;
use std::collections::BTreeMap;

/// The height of a bar, at the top of its row.
const BAR: f64 = 6.0;

/// One axis per lane.
pub(super) type Origins = BTreeMap<usize, f64>;

fn origin(origins: &Origins, lane: usize) -> f64 {
    origins.get(&lane).copied().unwrap_or(0.0)
}

/// A stretch of a bar that flows may meet anywhere, from left to right.
#[derive(Clone, Copy, Debug)]
struct Span {
    left: f64,
    right: f64,
}

impl Span {
    /// A bar's extent over these positions, with a little overhang at each end.
    fn over(xs: &[f64]) -> Span {
        Span { left: xs.iter().copied().fold(f64::MAX, f64::min) - HALF, right: xs.iter().copied().fold(f64::MIN, f64::max) + HALF }
    }

    fn holds(self, x: f64) -> bool {
        x >= self.left && x <= self.right
    }

    fn bar(self, top: f64) -> Node {
        Node::new(NodeKind::Bar, Rect { x: self.left, y: top, w: self.right - self.left, h: BAR }, Vec::new())
    }
}

/// Where a flow enters a block.
#[derive(Clone, Debug)]
struct Port {
    x: f64,
    y: f64,
    /// The top of the block's band, above any note that rises over the entry.
    band: f64,
    span: Option<Span>,
}

/// A flow that leaves a block and has yet to reach the next.
#[derive(Clone, Debug)]
struct Exit {
    path: Vec<Point>,
    span: Option<Span>,
    /// The left corner of the merge the flow leaves, when no branch rejoins
    /// there: a loop's return line leaves by it (Drawing principles, Lines:
    /// take a return line around the outside).
    corner: Option<Point>,
}

impl Exit {
    fn along(path: Vec<Point>) -> Exit {
        Exit { path, span: None, corner: None }
    }

    /// Where the flow has come to.
    fn tail(&self) -> Point {
        self.path[self.path.len() - 1]
    }
}

/// A placed block or flow, with where it is entered and left.
pub(super) struct Placed {
    pub drawn: Layout,
    entry: Port,
    exit: Option<Exit>,
}

/// Drops repeated points and points on a straight run, so a path has only corners.
fn simplify(mut points: Vec<Point>) -> Vec<Point> {
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let straight = |w: &[Point]| (w[0].0 == w[1].0 && w[1].0 == w[2].0) || (w[0].1 == w[1].1 && w[1].1 == w[2].1);
    let inner = points.windows(3).filter(|w| !straight(w)).map(|w| w[1]);
    std::iter::once(points[0]).chain(inner).chain(std::iter::once(points[points.len() - 1])).collect()
}

fn edge(points: Vec<Point>) -> Edge {
    Edge { points: simplify(points) }
}

/// The route from a dangling exit to a port. Between bars a flow drops straight
/// where it can, and otherwise it steps sideways in the row above the target.
fn connect(exit: &Exit, entry: &Port) -> Edge {
    let inside = |span: Option<Span>, x: f64| span.is_some_and(|span| span.holds(x));
    let tail = exit.tail();
    let start_x = if inside(exit.span, entry.x) { entry.x } else { tail.0 };
    let end_x = if inside(entry.span, start_x) { start_x } else { entry.x };
    let mut points = if start_x == tail.0 { exit.path.clone() } else { vec![(start_x, tail.1)] };
    if start_x != end_x {
        let mid = snap(entry.band - GAP / 2.0).max(tail.1 + GRID);
        points.extend([(start_x, mid), (end_x, mid)]);
    }
    points.push((end_x, entry.y));
    edge(points)
}

/// Places a flow downwards from `top`. `None` when it holds no step.
///
/// `stacked` is true inside an arm that shares its rows with no sibling, where a
/// bar must stay in its own lane or it would lie across the sibling's lines.
pub(super) fn place_seq(seq: &Seq, origins: &Origins, top: f64, stacked: bool) -> Option<Placed> {
    let mut y = top;
    let mut placed: Option<Placed> = None;
    for (i, block) in seq.blocks.iter().enumerate() {
        let next = place_block(block, origins, y, stacked);
        y += block.height + seq.gaps.get(i).copied().unwrap_or(0.0);
        match &mut placed {
            None => placed = Some(next),
            Some(above) => {
                let link = above.exit.as_ref().map(|exit| connect(exit, &next.entry));
                above.drawn.append(next.drawn);
                above.drawn.edges.extend(link);
                above.exit = next.exit;
            }
        }
    }
    placed
}

fn place_block(block: &Sized, origins: &Origins, y: f64, stacked: bool) -> Placed {
    let axis = origin(origins, block.lane);
    match &block.shape {
        Shape::Leaf(leaf) => place_leaf(leaf, axis, y, block.height),
        Shape::Split(split) => place_split(split, block, origins, axis, y, stacked),
        Shape::While(looping) => place_while(looping, origins, axis, y, stacked),
        Shape::Repeat(looping) => place_repeat(looping, origins, axis, y, stacked),
    }
}

/// A node with its note, both centred in a band `band` high.
fn place_leaf(leaf: &Leaf, axis: f64, y: f64, band: f64) -> Placed {
    let Size { w, h } = leaf.size;
    let top = y + (band - h) / 2.0;
    let rect = Rect { x: axis - half(w), y: top, w: half(w) * 2.0, h };
    let cy = top + h / 2.0;
    let mut drawn = Layout { nodes: vec![Node::new(leaf.kind, rect, leaf.lines.clone())], ..Layout::default() };
    if let Some(SideNote { text, size, left }) = &leaf.note {
        let (side, x) =
            if *left { (axis - half(w), axis - half(w) - NOTE_LINK - size.w) } else { (axis + half(w), axis + half(w) + NOTE_LINK) };
        let end = if *left { side - NOTE_LINK } else { side + NOTE_LINK };
        drawn.links.push([(side, cy), (end, cy)]);
        let sheet = Rect { x, y: cy - size.h / 2.0, w: size.w, h: size.h };
        drawn.notes.push(NoteBox { rect: sheet, text: text.clone(), wrap: NOTE_WRAP });
    }
    let ends_flow = matches!(leaf.kind, NodeKind::Stop | NodeKind::End);
    Placed { drawn, entry: Port { x: axis, y: top, band: y, span: None }, exit: (!ends_flow).then(|| Exit::along(vec![(axis, top + h)])) }
}

/// A guard at the right of a line that goes down from `y`.
fn beside_vertical(guard: &Guard, x: f64, y: f64) -> Label {
    Label::new(Rect { x: x + 6.0, y: y + 4.0, w: guard.w, h: guard.h }, guard.lines.clone())
}

/// A guard over a horizontal line at `y`, with its left edge at `x`.
fn above_line(guard: &Guard, x: f64, y: f64) -> Label {
    Label::new(Rect { x, y: y - guard.h - 3.0, w: guard.w, h: guard.h }, guard.lines.clone())
}

/// A guard over the line that leaves a diamond at `axis` by its left corner.
fn at_left_corner(guard: &Guard, axis: f64, y: f64) -> Label {
    above_line(guard, axis - HALF - 6.0 - guard.w, y)
}

fn at_right_corner(guard: &Guard, axis: f64, y: f64) -> Label {
    above_line(guard, axis + HALF + 6.0, y)
}

/// Notes risen above a diamond or a bar whose top is at `target`. A link runs
/// straight from the note's nearest corner to the middle of the diamond's
/// upper edge on its side, at right angles to it, or straight down to the bar.
fn place_risen(risen: &Risen, axis: f64, target: f64, on_diamond: bool) -> Layout {
    let mut drawn = Layout::default();
    for note in &risen.notes {
        let Size { w, h } = note.size;
        let side = if note.left { -1.0 } else { 1.0 };
        let x = if note.left { axis - RISE_SIDE - w } else { axis + RISE_SIDE };
        let top = target - RISE_GAP - h;
        let corner = (axis + side * RISE_SIDE, top + h);
        let end = if on_diamond { (axis + side * HALF / 2.0, target + HALF / 2.0) } else { (corner.0, target) };
        drawn.notes.push(NoteBox { rect: Rect { x, y: top, w, h }, text: note.text.clone(), wrap: note.wrap });
        drawn.links.push([corner, end]);
    }
    drawn
}

fn diamond(kind: NodeKind, axis: f64, top: f64) -> Node {
    Node::new(kind, Rect { x: axis - HALF, y: top, w: 2.0 * HALF, h: 2.0 * HALF }, Vec::new())
}

/// The corner of the diamond at `axis` on the side of `x`.
fn corner_towards(x: f64, axis: f64) -> f64 {
    if x < axis {
        axis - HALF
    } else {
        axis + HALF
    }
}

/// How a flow leaves the opening node for the arm at `x`, with the arm's guard.
fn decision_lead(arm: &SizedArm, x: f64, axis: f64, open_top: f64) -> (Exit, Option<Label>) {
    let (cy, bottom) = (open_top + HALF, open_top + 2.0 * HALF);
    let guard = arm.guard.as_ref();
    if x == axis {
        return (Exit::along(vec![(x, bottom)]), guard.map(|guard| beside_vertical(guard, x, bottom)));
    }
    let label = guard.map(|guard| match arm.tail {
        Tail::Corner if x > axis => at_right_corner(guard, axis, cy),
        Tail::Corner => at_left_corner(guard, axis, cy),
        Tail::Pivot | Tail::Shared => above_line(guard, x - guard.w / 2.0, cy),
    });
    (Exit::along(vec![(corner_towards(x, axis), cy), (x, cy)]), label)
}

/// How a flow leaves the fork bar for the branch at `x`: straight down where the
/// bar reaches over it.
fn fork_lead(x: f64, axis: f64, bottom: f64, under_bar: bool) -> Exit {
    if under_bar {
        return Exit::along(vec![(x, bottom)]);
    }
    // Away from the bar at once, so the drop misses other arms.
    let row = snap(bottom) + GRID;
    Exit::along(vec![(axis, bottom), (axis, row), (x, row)])
}

/// The merge at `top`, with the flows of the arms that go on into it.
fn place_merge(exits: &[Exit], axis: f64, top: f64) -> (Layout, Exit) {
    let cy = top + HALF;
    let into = |exit: &Exit| {
        let x = exit.tail().0;
        let end = if x == axis { vec![(axis, top)] } else { vec![(x, cy), (corner_towards(x, axis), cy)] };
        edge([exit.path.clone(), end].concat())
    };
    let drawn = Layout { nodes: vec![diamond(NodeKind::Merge, axis, top)], edges: exits.iter().map(into).collect(), ..Layout::default() };
    let left_free = exits.iter().all(|exit| exit.tail().0 >= axis);
    (drawn, Exit { corner: left_free.then_some((axis - HALF, cy)), ..Exit::along(vec![(axis, top + 2.0 * HALF)]) })
}

/// The join at `top`, over the flows that `reaches` lets it span.
fn place_join(exits: &[Exit], axis: f64, top: f64, reaches: impl Fn(f64) -> bool) -> (Layout, Exit) {
    let joining: Vec<f64> = exits.iter().map(|exit| exit.tail().0).filter(|&x| reaches(x)).chain([axis]).collect();
    let span = Span::over(&joining);
    let port = Port { x: axis, y: top, band: top, span: Some(span) };
    let edges = exits.iter().map(|exit| connect(exit, &port)).collect();
    (Layout { nodes: vec![span.bar(top)], edges, ..Layout::default() }, Exit { span: Some(span), ..Exit::along(vec![(axis, top + BAR)]) })
}

fn place_split(split: &Split, block: &Sized, origins: &Origins, axis: f64, y: f64, stacked: bool) -> Placed {
    let open_top = y + split.risen.height;
    let arms_top = open_top + Split::open_h(split.is_fork) + split.head_gap;
    let arms_stacked = stacked || split.arms.iter().any(|arm| arm.top > 0.0);
    // Each arm with the x its flow comes down at, and whether a bar reaches over it.
    struct Below {
        placed: Option<Placed>,
        x: f64,
        under_bar: bool,
    }
    let below: Vec<Below> = split
        .arms
        .iter()
        .map(|arm| {
            // An arm has an offset in every lane it reaches, so it needs no other axis.
            let axes: Origins = arm.offsets.iter().map(|(&lane, x)| (lane, origin(origins, lane) + x)).collect();
            let placed = place_seq(&arm.seq, &axes, arms_top + arm.top, arms_stacked);
            let home_x = axis + arm.offsets.get(&block.lane).copied().unwrap_or(0.0);
            let x = placed.as_ref().map_or(home_x, |placed| placed.entry.x);
            let at_home = arm.seq.entry_lane().is_none_or(|lane| lane == block.lane);
            Below { placed, x, under_bar: !stacked || at_home || x == axis }
        })
        .collect();
    let bar_span = Span::over(&below.iter().filter(|arm| arm.under_bar).map(|arm| arm.x).chain([axis]).collect::<Vec<f64>>());

    let mut drawn = place_risen(&split.risen, axis, open_top, !split.is_fork);
    drawn.nodes.push(if split.is_fork { bar_span.bar(open_top) } else { diamond(NodeKind::Decision, axis, open_top) });
    let mut exits: Vec<Exit> = Vec::new();
    for (arm, Below { placed, x, under_bar }) in split.arms.iter().zip(below) {
        let (lead, label) =
            if split.is_fork { (fork_lead(x, axis, open_top + BAR, under_bar), None) } else { decision_lead(arm, x, axis, open_top) };
        match placed {
            Some(placed) => {
                drawn.append(placed.drawn);
                drawn.edges.push(connect(&lead, &placed.entry));
                exits.extend(placed.exit);
            }
            None => exits.push(lead),
        }
        drawn.labels.extend(label);
    }

    let close_top = arms_top + split.band + split.close_gap;
    let exit = match split.closure {
        Closure::None => exits.into_iter().next(),
        Closure::Merge => {
            let (merge, exit) = place_merge(&exits, axis, close_top);
            drawn.append(merge);
            Some(exit)
        }
        Closure::Join => {
            let home = block.reach.at(block.lane);
            let in_home_lane = |x: f64| x >= axis - home.left && x <= axis + home.right;
            let (join, exit) = place_join(&exits, axis, close_top, |x| !stacked || in_home_lane(x));
            drawn.append(join);
            Some(exit)
        }
    };
    let entry = Port { x: axis, y: open_top, band: y, span: split.is_fork.then_some(bar_span) };
    Placed { drawn, entry, exit }
}

/// A loop's body, with where it is entered and left.
struct Body {
    drawn: Layout,
    entry: Port,
    exit: Exit,
}

/// The parser refuses a loop whose body is empty or always ends the flow.
fn place_body(seq: &Seq, origins: &Origins, top: f64, stacked: bool) -> Body {
    let Placed { drawn, entry, exit } = place_seq(seq, origins, top, stacked).expect("a loop body has a step");
    Body { drawn, entry, exit: exit.expect("a loop body continues") }
}

fn place_while(l: &While, origins: &Origins, axis: f64, y: f64, stacked: bool) -> Placed {
    let merge_top = y + l.risen.height;
    let decision_top = merge_top + 2.0 * HALF + LOOP_GAP;
    let decision_bottom = decision_top + 2.0 * HALF;
    let body_top = decision_bottom + l.head_gap;
    let cm = merge_top + HALF;
    let cd = decision_top + HALF;
    let body = place_body(&l.body, origins, body_top, stacked);
    let back_y = body_top + l.body.height + l.tail_gap;
    let exit_y = back_y + 16.0;
    let x_back = origin(origins, l.back.lane) - l.back.distance;
    let x_exit = origin(origins, l.exit.lane) + l.exit.distance;
    // A body that ends in a merge with a free left corner returns from that
    // corner, along the side it returns by, instead of dropping out of the
    // bottom and turning back.
    let back = match body.exit.corner {
        Some(corner) if body.exit.path.len() == 1 && x_back < corner.0 => {
            edge(vec![corner, (x_back, corner.1), (x_back, cm), (axis - HALF, cm)])
        }
        _ => {
            let x = body.exit.tail().0;
            edge([body.exit.path, vec![(x, back_y), (x_back, back_y), (x_back, cm), (axis - HALF, cm)]].concat())
        }
    };
    let test = connect(&Exit::along(vec![(axis, decision_bottom)]), &body.entry);
    let in_loop = edge(vec![(axis, merge_top + 2.0 * HALF), (axis, decision_top)]);
    let mut drawn = Layout {
        nodes: vec![diamond(NodeKind::Merge, axis, merge_top), diamond(NodeKind::Decision, axis, decision_top)],
        labels: vec![beside_vertical(&l.guard, axis, decision_bottom), at_right_corner(&Guard::new("else"), axis, cd)],
        edges: vec![back, test, in_loop],
        ..place_risen(&l.risen, axis, merge_top, true)
    };
    drawn.append(body.drawn);
    let exit = Exit::along(vec![(axis + HALF, cd), (x_exit, cd), (x_exit, exit_y), (axis, exit_y)]);
    Placed { drawn, entry: Port { x: axis, y: merge_top, band: y, span: None }, exit: Some(exit) }
}

fn place_repeat(l: &Repeat, origins: &Origins, axis: f64, y: f64, stacked: bool) -> Placed {
    let merge_top = y + l.risen.height;
    let body_top = merge_top + 2.0 * HALF + GAP;
    let decision_top = body_top + l.body.height + l.tail_gap;
    let decision_bottom = decision_top + 2.0 * HALF;
    let cm = merge_top + HALF;
    let cd = decision_top + HALF;
    let body = place_body(&l.body, origins, body_top, stacked);
    let x_back = origin(origins, l.back.lane) - l.back.distance;
    let back = edge(vec![(axis - HALF, cd), (x_back, cd), (x_back, cm), (axis - HALF, cm)]);
    let down = connect(&Exit::along(vec![(axis, merge_top + 2.0 * HALF)]), &body.entry);
    let up = connect(&body.exit, &Port { x: axis, y: decision_top, band: decision_top, span: None });
    let mut drawn = Layout {
        nodes: vec![diamond(NodeKind::Merge, axis, merge_top), diamond(NodeKind::Decision, axis, decision_top)],
        labels: vec![beside_vertical(&l.guard, axis, decision_bottom), at_left_corner(&Guard::new("else"), axis, cd)],
        edges: vec![back, down, up],
        ..place_risen(&l.risen, axis, merge_top, true)
    };
    drawn.append(body.drawn);
    let entry = Port { x: axis, y: merge_top, band: y, span: None };
    Placed { drawn, entry, exit: Some(Exit::along(vec![(axis, decision_bottom)])) }
}
