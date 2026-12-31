// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Sizes every block, from the leaves up.
//!
//! A block's reach holds, per lane, how far it extends left and right of that
//! lane's axis. A flow keeps one axis per lane, so everything in one lane lines
//! up down the page, and side-by-side branches shift the axes for their contents.

use super::arms::{minimum_distance, tops, ArmFacts, Plan, Tail};
use super::layout::{NodeKind, GUARD_LINE, NAME_LINE};
use super::model::*;
use crate::core::geometry::{snap_up, GRID};
use crate::core::glyphs::{note_size_wrapped, NOTE_WRAP};
use crate::core::text::{Face, FONT, SMALL};
use std::collections::BTreeMap;

pub(super) const GAP: f64 = 32.0;
const LANE_CROSS: f64 = 16.0;
pub(super) const LOOP_GAP: f64 = 24.0;
/// Half the width of a diamond, and half its height.
pub(super) const HALF: f64 = 16.0;
/// The height of the row a bar stands in.
const BAR_ROW: f64 = 8.0;
const TEXT_WRAP: f64 = 184.0;
const GUARD_WRAP: f64 = 136.0;
pub(super) const NOTE_LINK: f64 = 16.0;
/// A risen note sits this far above the decision or bar it annotates, and its
/// near edge this far beside the axis, so its link is a short straight line
/// clear of the incoming flow (Drawing principles, Lines: note links may be
/// diagonal).
pub(super) const RISE_GAP: f64 = 16.0;
pub(super) const RISE_SIDE: f64 = 24.0;

/// How far something extends to each side of an axis.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Extent {
    pub left: f64,
    pub right: f64,
}

impl Extent {
    fn max(self, other: Extent) -> Extent {
        Extent { left: self.left.max(other.left), right: self.right.max(other.right) }
    }
}

/// Left and right extents about each lane's axis, for the lanes a block touches.
#[derive(Clone, Debug, Default)]
pub(super) struct Reach(BTreeMap<usize, Extent>);

impl Reach {
    /// The extent in `lane`, which is nothing where the block does not go.
    pub fn at(&self, lane: usize) -> Extent {
        self.0.get(&lane).copied().unwrap_or_default()
    }

    /// The lanes touched, from left to right, with the extent in each.
    pub fn lanes(&self) -> impl Iterator<Item = (usize, Extent)> + '_ {
        self.0.iter().map(|(&lane, &extent)| (lane, extent))
    }

    /// The first and the last lane touched.
    pub fn span(&self) -> Option<(usize, usize)> {
        Some((*self.0.keys().next()?, *self.0.keys().next_back()?))
    }

    fn widen(&mut self, lane: usize, left: f64, right: f64) {
        let extent = self.0.entry(lane).or_default();
        *extent = extent.max(Extent { left, right });
    }

    fn include(&mut self, other: &Reach) {
        for (lane, extent) in other.lanes() {
            self.widen(lane, extent.left, extent.right);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Size {
    pub w: f64,
    pub h: f64,
}

/// The size of a note with this text.
fn note_size(face: Face, text: &str, wrap: f64) -> Size {
    let (w, h) = note_size_wrapped(face, text, wrap);
    Size { w, h }
}

#[derive(Clone, Debug)]
pub(super) struct Guard {
    pub lines: Vec<String>,
    pub w: f64,
    pub h: f64,
}

impl Guard {
    pub fn new(face: Face, text: &str) -> Guard {
        let lines = face.wrap(&format!("[{text}]"), SMALL, GUARD_WRAP);
        let w = lines.iter().map(|line| face.small_width(line)).fold(0.0, f64::max).ceil();
        let h = lines.len() as f64 * GUARD_LINE + 2.0;
        Guard { lines, w, h }
    }
}

/// A note above a decision or a bar, with its own place in the opening band.
#[derive(Clone, Debug)]
pub(super) struct RisenNote {
    pub text: String,
    pub size: Size,
    pub wrap: f64,
    pub left: bool,
}

/// The notes above an opening node, and the height they take.
#[derive(Clone, Debug)]
pub(super) struct Risen {
    pub notes: Vec<RisenNote>,
    pub height: f64,
}

/// A note beside a node.
#[derive(Clone, Debug)]
pub(super) struct SideNote {
    pub text: String,
    pub size: Size,
    pub left: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Leaf {
    pub kind: NodeKind,
    pub lines: Vec<String>,
    pub size: Size,
    pub note: Option<SideNote>,
}

#[derive(Clone, Debug)]
pub(super) enum Shape {
    Leaf(Leaf),
    Split(Box<Split>),
    While(Box<While>),
    Repeat(Box<Repeat>),
}

#[derive(Clone, Debug)]
pub(super) struct Sized {
    pub shape: Shape,
    pub lane: usize,
    exit_lane: Option<usize>,
    pub reach: Reach,
    pub height: f64,
    /// A guard waiting on the flow that leaves this block, which needs room below.
    exit_guard_h: f64,
}

/// The gap below a flow that carries a guard this high, or none at all.
fn gap_for(guard_h: f64) -> f64 {
    GAP.max(snap_up(guard_h + 20.0, GRID))
}

#[derive(Clone, Debug, Default)]
pub(super) struct Seq {
    pub blocks: Vec<Sized>,
    /// The gap after each block but the last.
    pub gaps: Vec<f64>,
    pub reach: Reach,
    pub height: f64,
}

impl Seq {
    pub fn entry_lane(&self) -> Option<usize> {
        self.blocks.first().map(|b| b.lane)
    }
    fn exit_lane(&self) -> Option<usize> {
        self.blocks.last().and_then(|b| b.exit_lane)
    }
    /// The height of a guard left on this flow's outgoing line, if any.
    fn exit_guard_h(&self) -> f64 {
        self.blocks.last().map_or(0.0, |b| b.exit_guard_h)
    }
    /// The vertical room needed before a node below this flow, in lane `to`.
    fn tail_gap(&self, to: usize) -> f64 {
        let cross = if self.exit_lane().is_some_and(|lane| lane != to) { LANE_CROSS } else { 0.0 };
        gap_for(self.exit_guard_h()) + cross
    }
}

#[derive(Clone, Debug)]
pub(super) struct SizedArm {
    pub seq: Seq,
    pub guard: Option<Guard>,
    /// How far each lane's axis moves inside this arm, for the lanes it reaches.
    pub offsets: BTreeMap<usize, f64>,
    /// How far below the first row the arm starts.
    pub top: f64,
    pub falls: bool,
    pub tail: Tail,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Closure {
    None,
    Merge,
    Join,
}

/// A decision with its merge, or a fork with its join.
#[derive(Clone, Debug)]
pub(super) struct Split {
    pub is_fork: bool,
    pub arms: Vec<SizedArm>,
    pub risen: Risen,
    pub head_gap: f64,
    /// The height of the rows the arms take.
    pub band: f64,
    pub close_gap: f64,
    pub closure: Closure,
}

impl Split {
    /// The height of the row that the diamond or bar at the top stands in.
    pub fn open_h(is_fork: bool) -> f64 {
        if is_fork {
            BAR_ROW
        } else {
            2.0 * HALF
        }
    }
}

/// A line's column beside a loop: this far out from the axis of this lane.
#[derive(Clone, Copy, Debug)]
pub(super) struct Column {
    pub lane: usize,
    pub distance: f64,
}

#[derive(Clone, Debug)]
pub(super) struct While {
    pub guard: Guard,
    /// The guard on the other way out of the decision.
    pub otherwise: Guard,
    pub body: Seq,
    pub risen: Risen,
    pub head_gap: f64,
    pub tail_gap: f64,
    /// The back edge's column, left of the whole body.
    pub back: Column,
    /// The exit's column, right of the whole body.
    pub exit: Column,
}

#[derive(Clone, Debug)]
pub(super) struct Repeat {
    pub guard: Guard,
    /// The guard on the other way out of the decision.
    pub otherwise: Guard,
    pub body: Seq,
    pub risen: Risen,
    pub tail_gap: f64,
    /// The back edge's column, left of the whole body.
    pub back: Column,
}

pub(super) fn half(w: f64) -> f64 {
    snap_up(w / 2.0, GRID)
}

/// Which side of its flow a node's note goes: -1 left, 1 right. A note goes
/// outside the branch it is in, so it never widens the space between
/// branches (Drawing principles, Flow: keep branches close, notes go outside).
pub(super) type Outside = i8;

/// A box around its text, `extra` wider for the point or notch of a signal.
fn text_box(face: Face, kind: NodeKind, text: &str, extra: f64) -> Leaf {
    let lines = face.wrap(text, FONT, TEXT_WRAP);
    let widest = lines.iter().map(|line| face.name_width(line)).fold(0.0, f64::max);
    let h = snap_up(lines.len() as f64 * NAME_LINE + 16.0, 16.0);
    let w = snap_up(widest + 32.0 + extra, 16.0).max(80.0);
    Leaf { kind, lines, size: Size { w, h }, note: None }
}

fn dot(kind: NodeKind) -> Leaf {
    Leaf { kind, lines: Vec::new(), size: Size { w: 16.0, h: 16.0 }, note: None }
}

fn size_leaf(face: Face, stmt: &Stmt, leaf: Leaf, outside: Outside) -> Sized {
    let Size { w, h } = leaf.size;
    let note = stmt.note.as_ref().map(|text| SideNote { text: text.clone(), size: note_size(face, text, NOTE_WRAP), left: outside < 0 });
    let mut reach = Reach::default();
    reach.widen(stmt.lane, half(w), half(w));
    if let Some(note) = &note {
        let beside = half(w) + NOTE_LINK + note.size.w;
        let (left, right) = if note.left { (beside, 0.0) } else { (0.0, beside) };
        reach.widen(stmt.lane, left, right);
    }
    let height = note.as_ref().map_or(h, |note| h.max(note.size.h));
    let shape = Shape::Leaf(Leaf { note, ..leaf });
    Sized { shape, lane: stmt.lane, exit_lane: Some(stmt.lane), reach, height, exit_guard_h: 0.0 }
}

pub(super) fn size_seq(face: Face, flow: &[Stmt], outside: Outside) -> Seq {
    let blocks: Vec<Sized> = flow.iter().map(|stmt| size_stmt(face, stmt, outside)).collect();
    let gaps: Vec<f64> = blocks
        .windows(2)
        .map(|pair| {
            let (above, below) = (&pair[0], &pair[1]);
            let cross = if above.exit_lane != Some(below.lane) { LANE_CROSS } else { 0.0 };
            gap_for(above.exit_guard_h) + cross
        })
        .collect();
    let height = blocks.iter().map(|b| b.height).sum::<f64>() + gaps.iter().sum::<f64>();
    let mut reach = Reach::default();
    for block in &blocks {
        reach.include(&block.reach);
    }
    Seq { blocks, gaps, reach, height }
}

impl Risen {
    /// The statement's note and the decision's subject, above the opening node.
    fn of(face: Face, stmt: &Stmt, subject: Option<&str>) -> Risen {
        let note = |text: String, wrap: f64, left: bool| RisenNote { size: note_size(face, &text, wrap), text, wrap, left };
        let keyword_note = subject.map(|s| {
            // Exactly the keyword's width, so it takes a line to itself.
            let longest = s.split_whitespace().map(|word| face.small_width(word)).fold(0.0, f64::max);
            let wrap_at = face.small_width("\u{ab}decisionInput\u{bb}").max(longest) + 1.0;
            note(format!("\u{ab}decisionInput\u{bb} {s}"), wrap_at, false)
        });
        let user_note = stmt.note.as_ref().map(|text| note(text.clone(), NOTE_WRAP, subject.is_some()));
        let notes: Vec<RisenNote> = keyword_note.into_iter().chain(user_note).collect();
        let tallest = notes.iter().map(|note| note.size.h).fold(0.0, f64::max);
        let height = if tallest > 0.0 { tallest + RISE_GAP } else { 0.0 };
        Risen { notes, height }
    }

    fn extent(&self) -> Extent {
        self.notes.iter().fold(Extent::default(), |extent, note| {
            let w = note.size.w + RISE_SIDE;
            extent.max(if note.left { Extent { left: w, right: 0.0 } } else { Extent { left: 0.0, right: w } })
        })
    }
}

/// An arm's reach, with its guard and at least a line in the lane it starts in.
fn arm_reach(seq: &Seq, guard: Option<&Guard>, home: usize, tail: Tail) -> Reach {
    let (left, right) = match (guard, tail) {
        (Some(g), Tail::Pivot) => (0.0, snap_up(g.w + 8.0, GRID)),
        (Some(g), Tail::Shared) => (half(g.w), half(g.w)),
        _ => (0.0, 0.0),
    };
    let mut reach = seq.reach.clone();
    reach.widen(seq.entry_lane().unwrap_or(home), left, right);
    reach
}

/// Room beside the opener for corner guards, for arms that leave the home lane.
fn corner_room(guards: &[Option<Guard>], plan: &Plan) -> Extent {
    let mut room = Extent::default();
    for (arm, guard) in guards.iter().enumerate() {
        if let (Some(guard), Tail::Corner) = (guard, plan.tails[arm]) {
            let w = snap_up(HALF + 6.0 + guard.w + 8.0, GRID);
            room = room.max(if plan.sides[arm] < 0 { Extent { left: w, right: 0.0 } } else { Extent { left: 0.0, right: w } });
        }
    }
    room
}

/// A branch before it is sized. Only a decision's branches have guards.
struct Branch<'a> {
    guard: Option<&'a str>,
    body: &'a [Stmt],
}

fn size_split(face: Face, stmt: &Stmt, is_fork: bool, branches: &[Branch], subject: Option<&str>, outside: Outside) -> Sized {
    let home = stmt.lane;
    let facts: Vec<ArmFacts> = branches.iter().map(|branch| ArmFacts::of(branch.body)).collect();
    let guards: Vec<Option<Guard>> = branches.iter().map(|branch| branch.guard.map(|guard| Guard::new(face, guard))).collect();
    let plan = Plan::of(&facts, home, is_fork);
    let seqs: Vec<Seq> = branches.iter().zip(plan.note_sides(outside)).map(|(branch, side)| size_seq(face, branch.body, side)).collect();
    let per_arm = || seqs.iter().zip(&guards).zip(&plan.tails);
    let reaches: Vec<Reach> = per_arm().map(|((seq, guard), &tail)| arm_reach(seq, guard.as_ref(), home, tail)).collect();
    let minimums: Vec<f64> =
        per_arm().map(|((_, guard), &tail)| if is_fork { 0.0 } else { minimum_distance(guard.as_ref(), tail) }).collect();
    let offsets = plan.offsets(&reaches, &minimums, home);
    let tops = tops(&reaches, &seqs);
    let band = seqs.iter().zip(&tops).map(|(seq, top)| top + seq.height).fold(0.0, f64::max);

    let risen = Risen::of(face, stmt, subject);
    let opener_half = if is_fork { GRID } else { HALF };
    let around = Extent { left: opener_half, right: opener_half }.max(risen.extent()).max(corner_room(&guards, &plan));
    let mut reach = Reach::default();
    reach.widen(home, around.left, around.right);
    for (arm, offsets) in reaches.iter().zip(&offsets) {
        for (lane, extent) in arm.lanes() {
            let x = offsets[&lane];
            reach.widen(lane, extent.left - x, extent.right + x);
        }
    }

    let pivot_guard_h = plan.pivot.and_then(|pivot| guards[pivot].as_ref()).map_or(0.0, |guard| guard.h);
    let arms: Vec<SizedArm> = seqs
        .into_iter()
        .zip(guards)
        .zip(offsets)
        .enumerate()
        .map(|(i, ((seq, guard), offsets))| SizedArm { seq, guard, offsets, top: tops[i], falls: facts[i].falls, tail: plan.tails[i] })
        .collect();
    let falling: Vec<&SizedArm> = arms.iter().filter(|arm| arm.falls).collect();
    let closure = match (falling.len(), is_fork) {
        (0 | 1, _) => Closure::None,
        (_, true) => Closure::Join,
        (_, false) => Closure::Merge,
    };
    let close_room = falling.iter().map(|arm| arm.seq.tail_gap(home)).fold(GAP, f64::max);
    let (close_gap, close_h) = match closure {
        Closure::None => (0.0, 0.0),
        Closure::Merge => (close_room, 2.0 * HALF),
        Closure::Join => (close_room, BAR_ROW),
    };
    // One arm that goes on alone carries on as the flow, with its guard if it is empty.
    let (exit_lane, exit_guard_h) = match falling[..] {
        [] => (None, 0.0),
        [one] => {
            let guard = one.guard.as_ref().filter(|_| one.seq.blocks.is_empty());
            (one.seq.exit_lane().or(Some(home)), guard.map_or(0.0, |guard| guard.h))
        }
        _ => (Some(home), 0.0),
    };
    let head_gap = gap_for(pivot_guard_h);
    let height = risen.height + Split::open_h(is_fork) + head_gap + band + close_gap + close_h;
    let shape = Shape::Split(Box::new(Split { is_fork, arms, risen, head_gap, band, close_gap, closure }));
    Sized { shape, lane: home, exit_lane, reach, height, exit_guard_h }
}

/// A column beside a loop body, in the outermost lane the body reaches on that
/// side, so the line it carries can never run through a bar spanning the body.
fn back_column(reach: &Reach, home: usize, clear: f64) -> Column {
    let lane = reach.span().map_or(home, |(first, _)| first.min(home));
    let left = reach.at(lane).left;
    Column { lane, distance: if lane == home { left.max(clear) + LOOP_GAP } else { left + LOOP_GAP } }
}

fn exit_column(reach: &Reach, home: usize, clear: f64) -> Column {
    let lane = reach.span().map_or(home, |(_, last)| last.max(home));
    let right = reach.at(lane).right;
    Column { lane, distance: if lane == home { right.max(clear) + LOOP_GAP } else { right + LOOP_GAP } }
}

fn size_while(face: Face, stmt: &Stmt, guard: &str, body: &[Stmt], outside: Outside) -> Sized {
    let home = stmt.lane;
    let body = size_seq(face, body, outside);
    let guard = Guard::new(face, guard);
    let otherwise = Guard::new(face, "else");
    let else_room = snap_up(otherwise.w + 16.0, GRID);
    let risen = Risen::of(face, stmt, None);
    let back = back_column(&body.reach, home, HALF);
    let exit = exit_column(&body.reach, home, HALF + else_room.max(snap_up(guard.w + 16.0, GRID)));
    let tail_gap = if body.exit_guard_h() > 0.0 { snap_up(body.exit_guard_h() + 8.0, GRID) } else { 16.0 };
    let cross = if body.entry_lane().is_some_and(|lane| lane != home) { LANE_CROSS } else { 0.0 };
    let head_gap = gap_for(guard.h) + cross;
    let height = risen.height + 2.0 * HALF + LOOP_GAP + 2.0 * HALF + head_gap + body.height + tail_gap + 16.0;
    let mut reach = body.reach.clone();
    reach.widen(back.lane, back.distance, 0.0);
    reach.widen(exit.lane, 0.0, exit.distance);
    reach.widen(home, HALF, (HALF + else_room).max(snap_up(guard.w + 8.0, GRID)));
    reach.widen(home, risen.extent().left, risen.extent().right);
    let shape = Shape::While(Box::new(While { guard, otherwise, body, risen, head_gap, tail_gap, back, exit }));
    Sized { shape, lane: home, exit_lane: Some(home), reach, height, exit_guard_h: 0.0 }
}

fn size_repeat(face: Face, stmt: &Stmt, body: &[Stmt], guard: &str, outside: Outside) -> Sized {
    let home = stmt.lane;
    let body = size_seq(face, body, outside);
    let guard = Guard::new(face, guard);
    let otherwise = Guard::new(face, "else");
    let else_room = snap_up(otherwise.w + 16.0, GRID);
    let risen = Risen::of(face, stmt, None);
    let back = back_column(&body.reach, home, HALF + else_room);
    let tail_gap = body.tail_gap(home);
    let height = risen.height + 2.0 * HALF + GAP + body.height + tail_gap + 2.0 * HALF;
    let mut reach = body.reach.clone();
    reach.widen(back.lane, back.distance, 0.0);
    reach.widen(home, HALF + else_room, HALF.max(snap_up(guard.w + 8.0, GRID)));
    reach.widen(home, risen.extent().left, risen.extent().right);
    let exit_guard_h = guard.h;
    let shape = Shape::Repeat(Box::new(Repeat { guard, otherwise, body, risen, tail_gap, back }));
    Sized { shape, lane: home, exit_lane: Some(home), reach, height, exit_guard_h }
}

fn size_stmt(face: Face, stmt: &Stmt, outside: Outside) -> Sized {
    let leaf = match &stmt.kind {
        Kind::Start => dot(NodeKind::Start),
        Kind::Stop => dot(NodeKind::Stop),
        Kind::End => dot(NodeKind::End),
        Kind::Action(text) => text_box(face, NodeKind::Action, text, 0.0),
        Kind::Object(text) => text_box(face, NodeKind::Object, text, 0.0),
        Kind::Send(text) => text_box(face, NodeKind::Send, text, 16.0),
        Kind::Accept(text) => text_box(face, NodeKind::Accept, text, 16.0),
        Kind::Decision { subject, arms } => {
            let branches: Vec<Branch> = arms.iter().map(|arm| Branch { guard: Some(&arm.guard), body: &arm.body }).collect();
            return size_split(face, stmt, false, &branches, subject.as_deref(), outside);
        }
        Kind::Fork(bodies) => {
            let branches: Vec<Branch> = bodies.iter().map(|body| Branch { guard: None, body }).collect();
            return size_split(face, stmt, true, &branches, None, outside);
        }
        Kind::While { guard, body } => return size_while(face, stmt, guard, body, outside),
        Kind::Repeat { body, guard } => return size_repeat(face, stmt, body, guard, outside),
    };
    size_leaf(face, stmt, leaf, outside)
}
