// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The third stage of the layout: walks the steps down the page and places each
//! one on the 8px grid.

use super::columns::{stub_length, Reach};
use super::heads::lifeline_under;
use super::layout::*;
use super::model::*;
use super::steps::{ArrowStep, Close, OperandSteps, Step};
use crate::core::geometry::{snap_up, Point, Rect, Side, GRID};
use crate::core::glyphs::{note_size, note_size_wrapped, NOTE_WRAP};
use crate::core::svg::{Anchor, TextStyle};
use crate::core::text::Face;

const LOOP_HEIGHT: f64 = 16.0;
const DOT_RADIUS: f64 = 4.0;
/// How far a label keeps from the tip of the arrowhead it points at: the 10px
/// head and 4px of air.
const HEAD_CLEAR: f64 = 14.0;

/// Everything fixed across the walk.
pub(super) struct Grid<'a> {
    pub(super) face: Face,
    pub(super) participants: &'a [Participant],
    pub(super) xs: Vec<f64>,
    pub(super) head_h: f64,
    pub(super) head_w: Vec<f64>,
    pub(super) reach: Vec<Reach>,
}

/// The state threaded down the page.
struct Rows {
    /// The lowest point drawn so far.
    y: f64,
    /// The horizontal extent of the current frame's contents.
    span: Option<(f64, f64)>,
    open: Vec<(usize, usize, f64)>,
    last_event: Vec<f64>,
    tops: Vec<Option<f64>>,
    destroyed: Vec<Option<f64>>,
    bars: Vec<Bar>,
    arrows: Vec<DrawnArrow>,
    crosses: Vec<Point>,
    frames: Vec<DrawnFrame>,
    refs: Vec<DrawnRef>,
    notes: Vec<DrawnNote>,
}

fn widen(span: Option<(f64, f64)>, values: impl IntoIterator<Item = f64>) -> Option<(f64, f64)> {
    values.into_iter().fold(span, |span, v| match span {
        None => Some((v, v)),
        Some((lo, hi)) => Some((lo.min(v), hi.max(v))),
    })
}

/// The x of the outer edge of a stack of `depth` bars on the lifeline at `x`.
fn edge(x: f64, depth: usize, side: Side) -> f64 {
    match (depth, side) {
        (0, _) => x,
        (d, Side::Left) => x + (d - 1) as f64 * NEST - BAR_HALF,
        (d, _) => x + d as f64 * NEST,
    }
}

/// A label over the lines, with the last baseline at `baseline`.
fn label_at(face: Face, lines: Vec<String>, x: f64, anchor: Anchor, baseline: f64) -> Label {
    let w = widest(face, &lines);
    let h = lines.len() as f64 * LINE;
    let left = match anchor {
        Anchor::Start => x,
        Anchor::Middle => x - w / 2.0,
        Anchor::End => x - w,
    };
    let rect = Rect { x: left, y: baseline + 4.0 - h, w, h };
    Label { text: TextBlock::small(lines, x, baseline, TextStyle::SmallHalo, anchor), rect }
}

/// The free horizontal intervals along a message between `lo` and `hi`: one per
/// lifeline gap, so a label can sit clear of every lifeline it does not touch.
fn free_intervals(g: &Grid, lo: f64, hi: f64) -> Vec<(f64, f64)> {
    let inner: Vec<f64> = g.xs.iter().copied().filter(|&x| x > lo + 1.0 && x < hi - 1.0).collect();
    let margin = |k: usize, side: Side| match side {
        Side::Left => g.reach[k].left,
        _ => g.reach[k].right,
    };
    let bounds: Vec<(f64, f64)> = std::iter::once((lo, 0.0))
        .chain(inner.iter().map(|&x| {
            let k = g.xs.iter().position(|&v| v == x).unwrap();
            (x, margin(k, Side::Right).max(margin(k, Side::Left)))
        }))
        .chain([(hi, 0.0)])
        .collect();
    bounds.windows(2).map(|w| (w[0].0 + w[0].1 + 8.0, w[1].0 - w[1].1 - 8.0)).filter(|(a, b)| b > a).collect()
}

/// Picks the interval for a label: the one nearest the sender that holds it on
/// one line, else the one that gives the fewest lines.
fn label_slot(face: Face, text: &str, intervals: &[(f64, f64)], toward_right: bool) -> (Vec<String>, f64) {
    let ordered: Vec<(f64, f64)> = if toward_right { intervals.to_vec() } else { intervals.iter().rev().copied().collect() };
    let room = |i: &(f64, f64)| i.1 - i.0;
    let natural = label_width(face, text);
    if let Some(i) = ordered.iter().find(|i| room(i) >= natural) {
        return (vec![text.to_string()], (i.0 + i.1) / 2.0);
    }
    let by_lines = ordered.iter().map(|i| (wrapped(face, text, room(i).max(64.0)).len(), i));
    let (_, best) = by_lines
        .fold(None, |best: Option<(usize, &(f64, f64))>, (n, i)| match best {
            Some((m, _)) if m <= n => best,
            _ => Some((n, i)),
        })
        .expect("at least one interval");
    (wrapped(face, text, room(best).max(64.0)), (best.0 + best.1) / 2.0)
}

fn advance(y: f64, gap: f64) -> f64 {
    snap_up(y + gap, GRID)
}

/// The arrow row: enough air for the label above, at least 24 below the last row.
fn row_y(y: f64, lines: usize) -> f64 {
    let room = lines as f64 * LINE + 8.0 + 4.0;
    advance(y, room.max(24.0))
}

/// A label centred at `x`, just above the line at `y`.
fn place_label(face: Face, lines: Vec<String>, x: f64, y: f64) -> Label {
    label_at(face, lines, x, Anchor::Middle, y - 5.0)
}

fn self_step(g: &Grid, mut s: Rows, a: &ArrowStep, life: usize) -> Rows {
    let x = g.xs[life];
    let from = edge(x, a.from_depth, Side::Right);
    let land = edge(x, a.to_depth, Side::Right);
    let reach_x = from.max(land) + LOOP_REACH;
    let lines = a.message.label.as_deref().map_or(Vec::new(), |t| wrapped(g.face, t, SELF_WRAP));
    let label_h = lines.len() as f64 * LINE;
    let height = snap_up(LOOP_HEIGHT.max(label_h - 4.0), GRID);
    let air = (label_h / 2.0 - height / 2.0 + 8.0).max(16.0);
    let top = advance(s.y, air);
    let bottom = top + height;
    let label = (!lines.is_empty()).then(|| {
        let (lx, centre) = (reach_x + LOOP_LABEL_GAP, top + height / 2.0);
        label_at(g.face, lines, lx, Anchor::Start, centre + label_h / 2.0 - 4.0)
    });
    s.span = widen(s.span, [x - BAR_HALF, reach_x].into_iter().chain(label.iter().map(|l| l.rect.right())));
    s.arrows.push(DrawnArrow {
        points: vec![(from, top), (reach_x, top), (reach_x, bottom), (land, bottom)],
        sort: a.message.sort,
        dot: None,
        label,
    });
    if a.opens {
        s.open.push((life, a.to_depth, bottom));
    }
    s.last_event[life] = bottom;
    s.y = bottom;
    s
}

fn boundary_arrow(g: &Grid, mut s: Rows, a: &ArrowStep, side: Side, life: usize, incoming: bool) -> Rows {
    let m = &a.message;
    let depth = if incoming { a.to_depth } else { a.from_depth };
    let near = edge(g.xs[life], depth, side);
    let label = m.label.as_deref().unwrap_or("");
    let length = stub_length(g.face, label);
    let far = match side {
        Side::Left => near - length,
        _ => near + length,
    };
    let lines = if label.is_empty() { Vec::new() } else { wrapped(g.face, label, length - STUB_ENDS) };
    let y = row_y(s.y, lines.len());
    // The label sits between the dot and the arrowhead, clear of both: a found
    // message's head is at the lifeline, a lost message's at the dot.
    let outward = if side == Side::Left { -1.0 } else { 1.0 };
    let (from_near, from_far) = if incoming { (HEAD_CLEAR, DOT_RADIUS + 6.0) } else { (8.0, DOT_RADIUS + HEAD_CLEAR) };
    let centre = ((near + outward * from_near) + (far - outward * from_far)) / 2.0;
    let drawn_label = (!lines.is_empty()).then(|| place_label(g.face, lines, centre, y));
    let dot_x = match (incoming, side) {
        (true, _) => far,
        (false, Side::Left) => far + DOT_RADIUS,
        (false, _) => far - DOT_RADIUS,
    };
    let points = if incoming { vec![(far, y), (near, y)] } else { vec![(near, y), (dot_x, y)] };
    s.span = widen(s.span, [near, far, g.xs[life] - BAR_HALF, g.xs[life] + BAR_HALF]);
    s.arrows.push(DrawnArrow { points, sort: m.sort, dot: Some((far, y)), label: drawn_label });
    if a.opens && incoming {
        s.open.push((life, a.to_depth, y));
    }
    s.last_event[life] = y;
    s.y = y;
    s
}

fn lifeline_arrow(g: &Grid, mut s: Rows, a: &ArrowStep, from: usize, to: usize) -> Rows {
    let m = &a.message;
    let rightward = g.xs[to] >= g.xs[from];
    let (out_side, in_side) = if rightward { (Side::Right, Side::Left) } else { (Side::Left, Side::Right) };
    let sender = edge(g.xs[from], a.from_depth, out_side);
    let creating = m.sort == Sort::Create;
    let receiver = if creating {
        g.xs[to] + if rightward { -g.head_w[to] / 2.0 } else { g.head_w[to] / 2.0 }
    } else {
        edge(g.xs[to], a.to_depth, in_side)
    };
    let (lo, hi) = (sender.min(receiver), sender.max(receiver));
    let slots: Vec<(f64, f64)> = free_intervals(g, lo, hi).into_iter().filter(|i| i.1 > i.0).collect();
    let slots = if slots.is_empty() { vec![(lo, hi)] } else { slots };
    let (lines, centre) = m.label.as_deref().map_or((Vec::new(), (lo + hi) / 2.0), |t| label_slot(g.face, t, &slots, rightward));
    // Keep the label off the arrowhead when it nearly fills its gap.
    let half_w = widest(g.face, &lines) / 2.0;
    let centre = if rightward { centre.min(receiver - HEAD_CLEAR - half_w) } else { centre.max(receiver + HEAD_CLEAR + half_w) };
    let air = if creating { snap_up(g.head_h / 2.0 + 12.0, GRID) } else { 0.0 };
    let y = row_y(s.y, lines.len()).max(advance(s.y, air));
    let label = (!lines.is_empty()).then(|| place_label(g.face, lines, centre, y));
    s.span = widen(
        s.span,
        [sender, receiver, g.xs[from] - BAR_HALF, g.xs[from] + BAR_HALF, g.xs[to] - BAR_HALF, g.xs[to] + BAR_HALF]
            .into_iter()
            .chain(label.iter().flat_map(|l| [l.rect.x, l.rect.right()])),
    );
    s.arrows.push(DrawnArrow { points: vec![(sender, y), (receiver, y)], sort: m.sort, dot: None, label });
    let top = y;
    if a.opens {
        s.open.push((to, a.to_depth, top));
    }
    s.last_event[from] = s.last_event[from].max(y);
    s.last_event[to] = y;
    if creating {
        let head_bottom = y + g.head_h / 2.0;
        s.tops[to] = Some(y - g.head_h / 2.0);
        s.last_event[to] = head_bottom;
        s.y = head_bottom;
    } else {
        s.y = y;
    }
    s
}

fn place_arrow(g: &Grid, s: Rows, a: &ArrowStep) -> Rows {
    let m = &a.message;
    match (m.from, m.to) {
        (End::Life(from), End::Life(to)) if from == to => self_step(g, s, a, from),
        (End::Life(from), End::Life(to)) => lifeline_arrow(g, s, a, from, to),
        (End::Boundary(side), End::Life(l)) => boundary_arrow(g, s, a, side, l, true),
        (End::Life(l), End::Boundary(side)) => boundary_arrow(g, s, a, side, l, false),
        (End::Boundary(_), End::Boundary(_)) => s,
    }
}

fn close_bar(g: &Grid, mut s: Rows, life: usize, close: &Close) -> Rows {
    let Some(pos) = s.open.iter().rposition(|o| o.0 == life) else { return s };
    let (_, depth, top) = s.open.remove(pos);
    let bottom = match close {
        Close::AtReply => s.last_event[life].max(top + 8.0),
        Close::After(gap) => s.y + gap,
    }
    .max(top + 8.0);
    // The cross ends the bar, unless the lifeline ran on in another branch.
    let clipped = s.destroyed[life].filter(|&d| s.last_event[life] <= d).map_or(bottom, |d| bottom.min(d));
    s.y = s.y.max(clipped);
    let bar_x = g.xs[life] + (depth - 1) as f64 * NEST - BAR_HALF;
    s.bars.push(Bar { rect: Rect { x: bar_x, y: top, w: 2.0 * BAR_HALF, h: clipped - top } });
    s
}

fn place_ref(g: &Grid, mut s: Rows, lo: usize, hi: usize, text: &str) -> Rows {
    let (left, right) = (g.xs[lo] - FRAME_INSET, g.xs[hi] + FRAME_INSET);
    let tab = tab_width(g.face, "ref", REF_TAB_HEIGHT);
    let room = (right - left - tab * 2.0 - 8.0).max(120.0);
    let lines = wrapped(g.face, text, room.max(LABEL_WRAP.min(right - left)));
    let need = widest(g.face, &lines) + 2.0 * tab + 16.0;
    let centre = (left + right) / 2.0;
    let half = ((right - left).max(need)) / 2.0;
    let (x0, x1) = (centre - half, centre + half);
    let h = snap_up((lines.len() as f64 * LINE + 16.0).max(REF_TAB_HEIGHT + 16.0), GRID);
    let y = advance(s.y, 16.0);
    let rect = Rect { x: x0, y, w: x1 - x0, h };
    s.span = widen(s.span, [x0, x1]);
    let tab = Rect { x: x0, y, w: tab, h: REF_TAB_HEIGHT };
    let last = y + (h + lines.len() as f64 * LINE) / 2.0 - 5.0;
    s.refs.push(DrawnRef {
        rect,
        tab,
        operator: TextBlock::in_tab("ref".to_string(), tab),
        text: TextBlock::small(lines, rect.x + rect.w / 2.0, last, TextStyle::Small, Anchor::Middle),
    });
    s.y = y + h;
    s
}

fn place_note(g: &Grid, mut s: Rows, place: &NotePlace, depth: &[usize], text: &str) -> Rows {
    let y = advance(s.y, 12.0);
    let (rect, wrap) = match place {
        NotePlace::Over(list) => {
            let (lo, hi) = (*list.iter().min().unwrap(), *list.iter().max().unwrap());
            if lo == hi {
                let (w, h) = note_size(g.face, text);
                (Rect { x: g.xs[lo] - w / 2.0, y, w, h }, NOTE_WRAP)
            } else {
                let (left, right) = (g.xs[lo] - 16.0, g.xs[hi] + 16.0);
                let wrap = (right - left - 32.0).max(NOTE_WRAP);
                let (w, h) = note_size_wrapped(g.face, text, wrap);
                let w = w.max(right - left);
                (Rect { x: (left + right - w) / 2.0, y, w, h }, wrap)
            }
        }
        NotePlace::LeftOf(l) => {
            let (w, h) = note_size(g.face, text);
            (Rect { x: edge(g.xs[*l], depth[*l], Side::Left) - 8.0 - w, y, w, h }, NOTE_WRAP)
        }
        NotePlace::RightOf(l) => {
            let (w, h) = note_size(g.face, text);
            (Rect { x: edge(g.xs[*l], depth[*l], Side::Right) + 8.0, y, w, h }, NOTE_WRAP)
        }
    };
    s.span = widen(s.span, [rect.x, rect.right()]);
    s.notes.push(DrawnNote { rect, text: text.to_string(), wrap });
    s.y = rect.bottom();
    s
}

fn place_destroy(g: &Grid, mut s: Rows, life: usize) -> Rows {
    let y = advance(s.y, 16.0);
    s.destroyed[life] = Some(y);
    s.last_event[life] = y;
    s.span = widen(s.span, [g.xs[life] - 8.0, g.xs[life] + 8.0]);
    s.crosses.push((g.xs[life], y));
    s.y = y + 6.0;
    s
}

/// A guard sits above the first event, just right of that lifeline's bars and
/// clear of the operator tab, as 17.6.4.2 places an interaction constraint.
fn guard_at(
    g: &Grid,
    guard: &Option<String>,
    first: Option<(usize, usize)>,
    frame_left: f64,
    tab_right: f64,
    frame_right: f64,
    y: f64,
) -> Option<DrawnGuard> {
    let guard = guard.as_deref()?;
    let text = format!("[{guard}]");
    let lines = wrapped(g.face, &text, LABEL_WRAP);
    let w = widest(g.face, &lines);
    let beside = first.map(|(l, d)| edge(g.xs[l], d, Side::Right) + 8.0);
    let x = beside.unwrap_or(frame_left + 12.0).max(tab_right + 8.0).min(frame_right - w - 8.0).max(tab_right + 8.0);
    let rect = Rect { x, y: y + 4.0, w, h: lines.len() as f64 * LINE };
    let text = TextBlock::small(lines, x, rect.bottom() - 5.0, TextStyle::SmallHalo, Anchor::Start);
    Some(DrawnGuard { text, rect })
}

fn place_frame(g: &Grid, mut s: Rows, operator: Operator, bounds: &Option<String>, operands: &[OperandSteps]) -> Rows {
    let op_text = operator_text(operator, bounds);
    let tab_w = tab_width(g.face, &op_text, TAB_HEIGHT);
    let top = advance(s.y, 16.0);
    let outer_span = s.span.take();
    let guard_lines = |o: &OperandSteps| o.guard.as_deref().map_or(0, |t| wrapped(g.face, &format!("[{t}]"), LABEL_WRAP).len());
    let first_extra = guard_lines(&operands[0]).saturating_sub(1) as f64 * LINE;
    s.y = top + TAB_HEIGHT + first_extra - 4.0;
    let (mut s, separators) = operands.iter().enumerate().fold((s, Vec::new()), |(s, mut seps), (k, operand)| {
        let mut s = operand.steps.iter().fold(s, |s, step| place_step(g, s, step));
        if k + 1 < operands.len() {
            let sep = snap_up(s.y + 8.0, GRID);
            seps.push(sep);
            let guard = guard_lines(&operands[k + 1]);
            s.y = sep + if guard > 0 { guard as f64 * LINE + 2.0 } else { 4.0 };
            s.y -= 4.0;
        }
        (s, seps)
    });
    let bottom = snap_up(s.y + 12.0, GRID).max(top + TAB_HEIGHT + 8.0);
    let (lo, hi) = s.span.unwrap_or((0.0, 0.0));
    let (x0, mut x1) = (lo - FRAME_INSET, hi + FRAME_INSET);
    let tab_right = x0 + tab_w;
    let guard_tops: Vec<f64> = std::iter::once(top).chain(separators.iter().copied()).collect();
    let first_guard = operands
        .iter()
        .zip(&guard_tops)
        .map(|(o, &y)| guard_at(g, &o.guard, o.first_event, x0, tab_right, f64::MAX, y))
        .collect::<Vec<_>>();
    x1 = first_guard.iter().flatten().map(|d| d.rect.right() + 12.0).fold(x1, f64::max).max(x0 + tab_w + 24.0);
    let guards: Vec<DrawnGuard> =
        operands.iter().zip(&guard_tops).filter_map(|(o, &y)| guard_at(g, &o.guard, o.first_event, x0, tab_right, x1, y)).collect();
    let rect = Rect { x: x0, y: top, w: x1 - x0, h: bottom - top };
    let tab = Rect { x: x0, y: top, w: tab_w, h: TAB_HEIGHT };
    s.frames.push(DrawnFrame { rect, tab, operator: TextBlock::in_tab(op_text, tab), separators, guards });
    s.span = widen(outer_span, [x0, x1]);
    s.y = bottom;
    s
}

fn place_step(g: &Grid, s: Rows, step: &Step) -> Rows {
    match step {
        Step::Arrow(a) => place_arrow(g, s, a),
        Step::Close(life, close) => close_bar(g, s, *life, close),
        Step::Destroy(life) => place_destroy(g, s, *life),
        Step::Frame(operator, bounds, operands) => place_frame(g, s, *operator, bounds, operands),
        Step::Ref(lo, hi, text) => place_ref(g, s, *lo, *hi, text),
        Step::Note(place, depth, text) => place_note(g, s, place, depth, text),
    }
}

fn lifelines(g: &Grid, s: &Rows, end_y: f64) -> Vec<Lifeline> {
    (0..g.xs.len())
        .map(|l| {
            let w = g.head_w[l];
            let head_top = s.tops[l].unwrap_or(0.0);
            let head = Rect { x: g.xs[l] - w / 2.0, y: head_top, w, h: g.head_h };
            let bottom = s.destroyed[l].map_or(end_y, |d| d.max(s.last_event[l]));
            lifeline_under(g.face, &g.participants[l], g.xs[l], head, bottom)
        })
        .collect()
}

/// Places every step, from below the heads down to the ends of the lifelines.
pub(super) fn rows(grid: &Grid, steps: &[Step]) -> Layout {
    let n = grid.xs.len();
    let start = Rows {
        y: grid.head_h,
        span: None,
        open: Vec::new(),
        last_event: vec![0.0; n],
        tops: vec![None; n],
        destroyed: vec![None; n],
        bars: Vec::new(),
        arrows: Vec::new(),
        crosses: Vec::new(),
        frames: Vec::new(),
        refs: Vec::new(),
        notes: Vec::new(),
    };
    let rows = steps.iter().fold(start, |s, step| place_step(grid, s, step));
    let end_y = snap_up(rows.y + 16.0, GRID);
    Layout {
        lifelines: lifelines(grid, &rows, end_y),
        bars: rows.bars,
        arrows: rows.arrows,
        crosses: rows.crosses,
        frames: rows.frames,
        refs: rows.refs,
        notes: rows.notes,
    }
}
