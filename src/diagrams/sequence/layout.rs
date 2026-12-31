// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The timeline layout: the drawing it produces, the measures its parts share,
//! and its three pure stages in order. `steps` resolves execution depth into a
//! flat tree of drawing steps, `columns` turns label and note widths into
//! lifeline positions, and `rows` walks the steps down the page, placing each one
//! on the 8px grid. Everything is deterministic; no hashing affects the output.

use super::columns::{columns, Columns};
use super::model::*;
use super::rows::{rows, Grid};
use super::steps::steps;
use crate::core::geometry::{snap_up, Point, Rect, GRID};
use crate::core::svg::Anchor;
use crate::core::text::{keyword_width, width, wrap, Weight, FONT, SMALL};

pub const LINE: f64 = 15.0;
pub(super) const BAR_HALF: f64 = 6.0;
pub(super) const NEST: f64 = 6.0;
pub(super) const LOOP_REACH: f64 = 26.0;
pub(super) const LOOP_LABEL_GAP: f64 = 6.0;
/// The room a boundary stub needs beyond its label: the dot, the arrowhead and
/// air on both sides of the label (17.4.4.1, Figure 17.11 lost and found).
pub(super) const STUB_ENDS: f64 = 28.0;
pub(super) const LABEL_WRAP: f64 = 240.0;
pub(super) const SELF_WRAP: f64 = 168.0;
const NAME_WRAP: f64 = 132.0;
pub(super) const FRAME_INSET: f64 = 12.0;
pub const TAB_HEIGHT: f64 = 22.0;
pub const REF_TAB_HEIGHT: f64 = 20.0;
const TAB_SLANT: f64 = 8.0;

pub(super) fn label_width(s: &str) -> f64 {
    width(s, SMALL, Weight::Regular)
}

pub(super) fn wrapped(s: &str, max: f64) -> Vec<String> {
    wrap(s, SMALL, max)
}

pub(super) fn widest(lines: &[String]) -> f64 {
    lines.iter().map(|l| label_width(l)).fold(0.0, f64::max)
}

pub(super) fn operator_text(operator: Operator, bounds: &Option<String>) -> String {
    format!("{}{}", operator.keyword(), bounds.as_deref().unwrap_or(""))
}

pub fn tab_width(text: &str, height: f64) -> f64 {
    snap_up(keyword_width(text) + 22.0 + height * 0.25, GRID)
}

/// The lines of a name in its head, as sized and drawn.
pub fn name_lines(p: &Participant) -> Vec<String> {
    wrap(&p.name, FONT, NAME_WRAP)
}

/// Height of the text-carrying rectangular heads: the same for every lifeline.
fn head_height(diagram: &Diagram) -> f64 {
    let height = |p: &Participant| name_lines(p).len() as f64 * 16.0 + if p.stereotype.is_some() { 14.0 } else { 0.0 } + 18.0;
    let tallest = diagram.participants.iter().filter(|p| p.figure == Figure::Box).map(height).fold(40.0, f64::max);
    snap_up(tallest, GRID)
}

fn head_width(p: &Participant) -> f64 {
    let (name, stereo) = (name_lines(p), p.stereotype.as_deref().map_or(0.0, |s| label_width(&format!("\u{ab}{s}\u{bb}"))));
    let text = name.iter().map(|l| width(l, FONT, Weight::Bold)).fold(0.0, f64::max).max(stereo);
    match p.figure {
        Figure::Box => snap_up((text + 24.0).max(72.0), 2.0 * GRID),
        Figure::Actor => snap_up(text.max(24.0) + 8.0, 2.0 * GRID),
    }
}

/// A placed multi-line label. `baseline` is that of the last line.
#[derive(Clone, Debug)]
pub struct Label {
    pub lines: Vec<String>,
    pub x: f64,
    pub baseline: f64,
    pub anchor: Anchor,
    pub rect: Rect,
}

#[derive(Clone, Debug)]
pub struct DrawnArrow {
    pub points: Vec<Point>,
    pub sort: Sort,
    pub dot: Option<Point>,
    pub label: Option<Label>,
}

#[derive(Clone, Copy, Debug)]
pub struct Bar {
    pub rect: Rect,
}

#[derive(Clone, Debug)]
pub struct DrawnGuard {
    pub lines: Vec<String>,
    pub rect: Rect,
}

#[derive(Clone, Debug)]
pub struct DrawnFrame {
    pub rect: Rect,
    pub tab: Rect,
    pub operator: String,
    pub separators: Vec<f64>,
    pub guards: Vec<DrawnGuard>,
}

#[derive(Clone, Debug)]
pub struct DrawnRef {
    pub rect: Rect,
    pub tab: Rect,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct DrawnNote {
    pub rect: Rect,
    pub text: String,
    pub wrap: f64,
}

#[derive(Clone, Debug)]
pub struct Lifeline {
    pub x: f64,
    pub top: f64,
    pub bottom: f64,
    pub head: Rect,
}

#[derive(Debug)]
pub struct Layout {
    pub lifelines: Vec<Lifeline>,
    pub bars: Vec<Bar>,
    pub arrows: Vec<DrawnArrow>,
    pub crosses: Vec<Point>,
    pub frames: Vec<DrawnFrame>,
    pub refs: Vec<DrawnRef>,
    pub notes: Vec<DrawnNote>,
}

pub fn layout(diagram: &Diagram) -> Layout {
    let steps = steps(diagram);
    let head_w: Vec<f64> = diagram.participants.iter().map(head_width).collect();
    let Columns { xs, reach } = columns(&steps, &head_w);
    rows(&Grid { xs, head_h: head_height(diagram), head_w, reach }, &steps)
}

// The tab geometry used by the drawing stage.
pub fn tab_slant() -> f64 {
    TAB_SLANT
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
