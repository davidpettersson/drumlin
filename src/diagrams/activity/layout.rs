// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Structured-flow layout: measure the block tree from the leaves up, then place
//! it from the root down. `measure` sizes every block as extents about one axis
//! per lane, and `arms` arranges the branches of a decision or fork on the way.
//! `place` walks down the page and gives everything its position.
//!
//! This module holds what comes out: nodes, flows and texts where they are
//! drawn. It also sets the lanes, which hold the axes, side by side.

use super::measure::{size_seq, Reach};
use super::model::*;
use super::place::{place_seq, Origins};
use crate::core::geometry::{snap, snap_up, Point, Rect, GRID};
use crate::core::svg::{Anchor, TextStyle};
use crate::core::text::name_width;

const LANE_PAD: f64 = 24.0;
const LANE_HEAD: f64 = 32.0;
const LANE_MIN: f64 = 144.0;
pub(super) const NAME_LINE: f64 = 16.0;
pub(super) const GUARD_LINE: f64 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeKind {
    Action,
    Send,
    Accept,
    Object,
    Start,
    Stop,
    End,
    Decision,
    Merge,
    Bar,
}

/// Lines of text where they are drawn. The quality scene measures these same
/// lines, so it sees what the reader sees.
#[derive(Clone, Debug)]
pub struct TextBlock {
    pub lines: Vec<String>,
    pub x: f64,
    /// The baseline of the first line.
    pub first: f64,
    /// From one baseline to the next.
    pub leading: f64,
    pub style: TextStyle,
    pub anchor: Anchor,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: NodeKind,
    pub rect: Rect,
    /// No lines for a node without a name.
    pub name: TextBlock,
}

impl Node {
    /// A node with its name, if any, centred in it.
    pub(super) fn new(kind: NodeKind, rect: Rect, lines: Vec<String>) -> Node {
        let first = rect.y + (rect.h - lines.len() as f64 * NAME_LINE) / 2.0 + 12.0;
        let x = rect.x + rect.w / 2.0;
        Node { kind, rect, name: TextBlock { lines, x, first, leading: NAME_LINE, style: TextStyle::Name, anchor: Anchor::Middle } }
    }
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub points: Vec<Point>,
}

/// A guard, and the room it takes. Only the tests and the quality scene ask
/// for the room, to see that nothing else is in it.
#[derive(Clone, Debug)]
pub struct Label {
    #[cfg_attr(not(test), allow(dead_code))]
    pub rect: Rect,
    pub text: TextBlock,
}

impl Label {
    pub(super) fn new(rect: Rect, lines: Vec<String>) -> Label {
        let text =
            TextBlock { lines, x: rect.x, first: rect.y + 11.0, leading: GUARD_LINE, style: TextStyle::Small, anchor: Anchor::Start };
        Label { rect, text }
    }
}

/// A note, whose text `core::glyphs` places as it draws the sheet.
#[derive(Clone, Debug)]
pub struct NoteBox {
    pub rect: Rect,
    pub text: String,
    pub wrap: f64,
}

#[derive(Clone, Debug)]
pub struct Band {
    pub rect: Rect,
    pub head: Rect,
    pub name: TextBlock,
}

impl Band {
    fn new(rect: Rect, name: &str) -> Band {
        let head = Rect { h: LANE_HEAD, ..rect };
        let (x, first) = (head.x + head.w / 2.0, head.y + 21.0);
        let name =
            TextBlock { lines: vec![name.to_string()], x, first, leading: NAME_LINE, style: TextStyle::Name, anchor: Anchor::Middle };
        Band { rect, head, name }
    }
}

#[derive(Debug, Default)]
pub struct Layout {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub labels: Vec<Label>,
    pub notes: Vec<NoteBox>,
    pub links: Vec<[Point; 2]>,
    pub bands: Vec<Band>,
}

impl Layout {
    /// Adds what is in `other` after what is here.
    pub(super) fn append(&mut self, other: Layout) {
        self.nodes.extend(other.nodes);
        self.edges.extend(other.edges);
        self.labels.extend(other.labels);
        self.notes.extend(other.notes);
        self.links.extend(other.links);
        self.bands.extend(other.bands);
    }
}

/// Lane columns, `height` high: each is as wide as its reach, or its name, with
/// content centred.
fn lane_columns(lanes: &[String], reach: &Reach, height: f64) -> (Vec<Band>, Origins) {
    let mut bands = Vec::new();
    let mut origins = Origins::new();
    let mut x = 0.0;
    for (lane, name) in lanes.iter().enumerate() {
        let extent = reach.at(lane);
        let content = extent.left + extent.right;
        let name_w = snap_up(name_width(name) + 24.0, 2.0 * GRID);
        let w = snap_up((content + 2.0 * LANE_PAD).max(LANE_MIN).max(name_w), 2.0 * GRID);
        bands.push(Band::new(Rect { x, y: 0.0, w, h: height }, name));
        origins.insert(lane, x + snap((w - content) / 2.0) + extent.left);
        x += w;
    }
    (bands, origins)
}

pub fn layout(d: &Diagram) -> Layout {
    let seq = size_seq(&d.flow, 1);
    let (bands, origins, top) = if d.lanes.is_empty() {
        (Vec::new(), Origins::from([(0, seq.reach.at(0).left)]), 0.0)
    } else {
        let top = LANE_HEAD + LANE_PAD;
        let (bands, origins) = lane_columns(&d.lanes, &seq.reach, top + seq.height + LANE_PAD);
        (bands, origins, top)
    };
    let placed = place_seq(&seq, &origins, top, false).map(|placed| placed.drawn).unwrap_or_default();
    Layout { bands, ..placed }
}
