// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The second stage of the layout: turns the widths of labels, notes, frames and
//! heads into the x position of each lifeline.

use super::layout::*;
use super::model::*;
use super::steps::{deepest, lifeline, ArrowStep, OperandSteps, Step};
use crate::core::geometry::{snap_up, Side, GRID};
use crate::core::glyphs::note_size;
use crate::core::text::Face;

/// The least length of a boundary stub.
const STUB: f64 = 64.0;
/// The most a single label may widen the gap beside its sender.
const LONG_LABEL: f64 = 200.0;

/// The widest a bar group reaches from its lifeline, either side.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Reach {
    pub(super) left: f64,
    pub(super) right: f64,
}

/// Where the lifelines stand, and the room their bars need.
pub(super) struct Columns {
    pub(super) xs: Vec<f64>,
    pub(super) reach: Vec<Reach>,
}

/// Places the lifelines, under heads as wide as `heads`.
pub(super) fn columns(face: Face, steps: &[Step], heads: &[f64]) -> Columns {
    let reach: Vec<Reach> = deepest(steps, heads.len()).into_iter().map(reach_of).collect();
    let scan = ColumnScan { reach: &reach, heads, participants: heads.len(), frames: 0 };
    let gaps: Vec<Gap> = steps.iter().flat_map(|s| step_gaps(face, &scan, s)).collect();
    Columns { xs: solve(heads, &gaps), reach }
}

fn reach_of(depth: usize) -> Reach {
    Reach { left: if depth > 0 { BAR_HALF } else { 0.0 }, right: depth as f64 * NEST }
}

/// `xs[j] - xs[i] >= gap`, with `i < j`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Gap {
    i: usize,
    j: usize,
    gap: f64,
}

struct ColumnScan<'a> {
    reach: &'a [Reach],
    /// Head widths: a creation message ends on the new head's side, not its lifeline.
    heads: &'a [f64],
    participants: usize,
    /// How many fragment frames enclose this step.
    frames: usize,
}

/// Room for enclosing frame edges, so a frame's edge stays off the next lifeline.
fn frame_margin(scan: &ColumnScan) -> f64 {
    if scan.frames == 0 {
        0.0
    } else {
        scan.frames as f64 * FRAME_INSET + 8.0
    }
}

fn right_of(scan: &ColumnScan, l: usize, need: f64) -> Option<Gap> {
    (l + 1 < scan.participants).then(|| Gap {
        i: l,
        j: l + 1,
        gap: need + frame_margin(scan) + scan.reach[l].right + scan.reach[l + 1].left,
    })
}

fn left_of(scan: &ColumnScan, l: usize, need: f64) -> Option<Gap> {
    (l > 0).then(|| Gap { i: l - 1, j: l, gap: need + frame_margin(scan) + scan.reach[l - 1].right + scan.reach[l].left })
}

fn arrow_gaps(face: Face, scan: &ColumnScan, a: &ArrowStep) -> Vec<Gap> {
    let label = a.message.label.as_deref().unwrap_or("");
    let own = |max| widest(face, &wrapped(face, label, max));
    let m = &a.message;
    match (m.from, m.to) {
        (End::Boundary(side), End::Life(l)) | (End::Life(l), End::Boundary(side)) => {
            let need = stub_length(face, label) + 16.0;
            match side {
                Side::Left => left_of(scan, l, need).into_iter().collect(),
                _ => right_of(scan, l, need).into_iter().collect(),
            }
        }
        (End::Life(from), End::Life(to)) if from == to => {
            let need = LOOP_REACH + LOOP_LABEL_GAP + own(SELF_WRAP) + 12.0;
            right_of(scan, from, need).into_iter().collect()
        }
        (End::Life(from), End::Life(to)) => {
            let (i, j) = (from.min(to), from.max(to));
            let head = if m.sort == Sort::Create { scan.heads[to] / 2.0 } else { 0.0 };
            let body = own(LABEL_WRAP) + 28.0 + scan.reach[i].right + scan.reach[j].left + head;
            // Crossing lifelines: keep the label beside the sender, in one gap.
            let (k, l) = if from < to { (from, from + 1) } else { (from - 1, from) };
            let first_gap = (j > i + 1).then(|| Gap {
                i: k,
                j: l,
                gap: own(LABEL_WRAP).min(LONG_LABEL) + 28.0 + scan.reach[k].right + scan.reach[l].left,
            });
            std::iter::once(Gap { i, j, gap: body }).chain(first_gap).collect()
        }
        _ => Vec::new(),
    }
}

pub(super) fn stub_length(face: Face, label: &str) -> f64 {
    let own = widest(face, &wrapped(face, label, LABEL_WRAP));
    snap_up((own + STUB_ENDS).max(STUB), GRID)
}

/// The columns a step's content touches.
fn step_columns(step: &Step) -> Vec<usize> {
    match step {
        Step::Arrow(a) => [lifeline(a.message.from), lifeline(a.message.to)].into_iter().flatten().collect(),
        Step::Close(..) => Vec::new(),
        Step::Destroy(l) => vec![*l],
        Step::Frame(_, _, operands) => operands.iter().flat_map(|o| &o.steps).flat_map(step_columns).collect(),
        Step::Ref(lo, hi, _) => vec![*lo, *hi],
        Step::Note(place, _, _) => match place {
            NotePlace::Over(list) => list.clone(),
            NotePlace::LeftOf(l) | NotePlace::RightOf(l) => vec![*l],
        },
    }
}

fn step_gaps(face: Face, scan: &ColumnScan, step: &Step) -> Vec<Gap> {
    match step {
        Step::Arrow(a) => arrow_gaps(face, scan, a),
        Step::Close(..) | Step::Destroy(_) => Vec::new(),
        Step::Note(place, _, text) => {
            let (w, _) = note_size(face, text);
            match place {
                NotePlace::LeftOf(l) => left_of(scan, *l, w + 16.0).into_iter().collect(),
                NotePlace::RightOf(l) => right_of(scan, *l, w + 16.0).into_iter().collect(),
                NotePlace::Over(list) if list.len() == 1 => {
                    [left_of(scan, list[0], w / 2.0 + 8.0), right_of(scan, list[0], w / 2.0 + 8.0)].into_iter().flatten().collect()
                }
                NotePlace::Over(list) => {
                    let (lo, hi) = (*list.iter().min().unwrap(), *list.iter().max().unwrap());
                    if lo == hi {
                        Vec::new()
                    } else {
                        vec![Gap { i: lo, j: hi, gap: w }]
                    }
                }
            }
        }
        Step::Ref(lo, hi, text) => {
            let need = widest(face, &wrapped(face, text, LABEL_WRAP)) + 2.0 * tab_width(face, "ref", REF_TAB_HEIGHT) + 16.0;
            if lo == hi {
                [left_of(scan, *lo, need / 2.0 + 8.0), right_of(scan, *lo, need / 2.0 + 8.0)].into_iter().flatten().collect()
            } else {
                vec![Gap { i: *lo, j: *hi, gap: need }]
            }
        }
        Step::Frame(operator, bounds, operands) => frame_gaps(face, scan, step, *operator, bounds, operands),
    }
}

/// Room for the tab and the longest guard, then the nested contents' own needs.
fn frame_gaps(
    face: Face,
    scan: &ColumnScan,
    frame: &Step,
    operator: Operator,
    bounds: &Option<String>,
    operands: &[OperandSteps],
) -> Vec<Gap> {
    let columns = step_columns(frame);
    let (lo, hi) = (columns.iter().copied().min().unwrap_or(0), columns.iter().copied().max().unwrap_or(0));
    let tab = tab_width(face, &operator_text(operator, bounds), TAB_HEIGHT);
    let guard = operands
        .iter()
        .filter_map(|o| o.guard.as_deref())
        .map(|g| widest(face, &wrapped(face, &format!("[{g}]"), LABEL_WRAP)))
        .fold(0.0, f64::max);
    let need = tab + 8.0 + guard + 20.0;
    let own = if lo == hi { right_of(scan, lo, need - FRAME_INSET).into_iter().collect() } else { vec![Gap { i: lo, j: hi, gap: need }] };
    let height = nesting(frame) as f64 + 1.0;
    let inset = height * FRAME_INSET + 8.0;
    let edges = [left_of(scan, lo, inset), right_of(scan, hi, inset)].into_iter().flatten();
    let nested = ColumnScan { reach: scan.reach, heads: scan.heads, participants: scan.participants, frames: scan.frames + 1 };
    let inner: Vec<Gap> = operands.iter().flat_map(|o| &o.steps).flat_map(|s| step_gaps(face, &nested, s)).collect();
    own.into_iter().chain(edges).chain(inner).collect()
}

fn nesting(step: &Step) -> usize {
    match step {
        Step::Frame(_, _, operands) => operands.iter().flat_map(|o| &o.steps).map(|s| 1 + nesting(s)).max().unwrap_or(0),
        _ => 0,
    }
}

/// Lifeline x positions. Adjacent gaps are the maxima of their constraints, then
/// spanning constraints spread their deficit over the gaps they cross.
fn solve(heads: &[f64], gaps: &[Gap]) -> Vec<f64> {
    let n = heads.len();
    let mut width: Vec<f64> = (1..n).map(|j| heads[j - 1] / 2.0 + heads[j] / 2.0 + 16.0).collect();
    gaps.iter().filter(|g| g.j == g.i + 1).for_each(|g| width[g.i] = width[g.i].max(g.gap));
    let mut spans: Vec<Gap> = gaps.iter().copied().filter(|g| g.j > g.i + 1).collect();
    spans.sort_by_key(|a| (a.j - a.i, a.i, a.j));
    spans.iter().for_each(|g| {
        let deficit = g.gap - width[g.i..g.j].iter().sum::<f64>();
        if deficit > 0.0 {
            let share = deficit / (g.j - g.i) as f64;
            width[g.i..g.j].iter_mut().for_each(|w| *w += share);
        }
    });
    (0..n)
        .scan(0.0, |x, j| {
            if j > 0 {
                *x += snap_up(width[j - 1], GRID);
            }
            Some(*x)
        })
        .collect()
}
