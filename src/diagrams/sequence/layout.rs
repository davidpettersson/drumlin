// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The timeline layout: the drawing it produces, the measures its parts share,
//! and its three pure stages in order. `steps` resolves execution depth into a
//! flat tree of drawing steps, `columns` turns label and note widths into
//! lifeline positions, and `rows` walks the steps down the page, placing each one
//! on the 8px grid. Everything is deterministic; no hashing affects the output.

use super::columns::{columns, Columns};
use super::heads::{head_height, head_width};
use super::model::*;
use super::rows::{rows, Grid};
use super::steps::steps;
use crate::core::geometry::{snap_up, Point, Rect, GRID};
pub(super) use crate::core::svg::TextBlock;
use crate::core::svg::{Anchor, TextStyle};
use crate::core::text::{Face, Weight, SMALL};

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
pub(super) const FRAME_INSET: f64 = 12.0;
pub const TAB_HEIGHT: f64 = 22.0;
pub const REF_TAB_HEIGHT: f64 = 20.0;
pub const TAB_SLANT: f64 = 8.0;

pub(super) fn label_width(face: Face, s: &str) -> f64 {
    face.width(s, SMALL, Weight::Regular)
}

pub(super) fn wrapped(face: Face, s: &str, max: f64) -> Vec<String> {
    face.wrap(s, SMALL, max)
}

pub(super) fn widest(face: Face, lines: &[String]) -> f64 {
    lines.iter().map(|l| label_width(face, l)).fold(0.0, f64::max)
}

pub(super) fn operator_text(operator: Operator, bounds: &Option<String>) -> String {
    format!("{}{}", operator.keyword(), bounds.as_deref().unwrap_or(""))
}

pub fn tab_width(face: Face, text: &str, height: f64) -> f64 {
    snap_up(face.keyword_width(text) + 22.0 + height * 0.25, GRID)
}

impl TextBlock {
    /// Small text whose last baseline is `last`.
    pub(super) fn small(lines: Vec<String>, x: f64, last: f64, style: TextStyle, anchor: Anchor) -> TextBlock {
        let first = last - (lines.len() as f64 - 1.0) * LINE;
        TextBlock { lines, x, first, leading: LINE, style, anchor }
    }

    /// The operator in a frame's tab.
    pub(super) fn in_tab(operator: String, tab: Rect) -> TextBlock {
        let first = tab.y + tab.h - 7.0;
        TextBlock { lines: vec![operator], x: tab.x + 8.0, first, leading: 0.0, style: TextStyle::Keyword, anchor: Anchor::Start }
    }
}

/// A message's label, and the room it takes.
#[derive(Clone, Debug)]
pub struct Label {
    pub text: TextBlock,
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
    pub text: TextBlock,
    pub rect: Rect,
}

#[derive(Clone, Debug)]
pub struct DrawnFrame {
    pub rect: Rect,
    pub tab: Rect,
    pub operator: TextBlock,
    pub separators: Vec<f64>,
    pub guards: Vec<DrawnGuard>,
}

#[derive(Clone, Debug)]
pub struct DrawnRef {
    pub rect: Rect,
    pub tab: Rect,
    pub operator: TextBlock,
    pub text: TextBlock,
}

/// A note, whose text `core::glyphs` places as it draws the sheet.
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
    /// The room of its head: the box, or what an actor stands in.
    pub head: Rect,
    /// An actor's stick figure, drawn in place of the box.
    pub figure: Option<Rect>,
    pub keyword: Option<TextBlock>,
    pub name: TextBlock,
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
    let face = diagram.style.face();
    let steps = steps(diagram);
    let head_w: Vec<f64> = diagram.participants.iter().map(|p| head_width(face, p)).collect();
    let Columns { xs, reach } = columns(face, &steps, &head_w);
    rows(&Grid { face, participants: &diagram.participants, xs, head_h: head_height(diagram), head_w, reach }, &steps)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
