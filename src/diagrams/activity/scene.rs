// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! A laid-out activity as a `core::metrics::Scene`, for the quality test.
//!
//! Diamonds and circles are entered at their outline, which lies inside their
//! bounding box, so they stand in as the largest square inside the symbol. A
//! fork bar may span partitions. Guards are free text; names, notes and lane
//! titles must stay inside their shapes.

use super::layout::*;
use super::render::draw_note;
use crate::core::geometry::{Point, Rect};
use crate::core::metrics::{tip_box, Scene, Solid};
use crate::core::style::Style;
use crate::core::svg::Mark;
use crate::core::text::Face;

fn shrink_to(r: Rect, side: f64) -> Rect {
    let (cx, cy) = r.center();
    Rect { x: cx - side / 2.0, y: cy - side / 2.0, w: side, h: side }
}

fn body(node: &Node) -> Solid {
    let r = node.rect;
    match node.kind {
        NodeKind::Decision | NodeKind::Merge => Solid { rect: shrink_to(r, r.w / 2.0), across: false },
        NodeKind::Start | NodeKind::Stop | NodeKind::End => {
            Solid { rect: shrink_to(r, r.w * std::f64::consts::FRAC_1_SQRT_2), across: false }
        }
        NodeKind::Bar => Solid { rect: r, across: true },
        _ => Solid { rect: r, across: false },
    }
}

/// The box around the ink of the texts among `marks`. The scene measures what
/// `render` draws, so the two cannot disagree on a line or its place.
fn ink(marks: &[Mark]) -> Option<Rect> {
    marks.iter().filter_map(Mark::ink).reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Rect { x, y, w: a.right().max(b.right()) - x, h: a.bottom().max(b.bottom()) - y }
    })
}

/// A node's name, and the part of the node it must stay inside.
fn name_text(node: &Node, face: Face) -> Option<(Rect, Rect)> {
    let r = node.rect;
    let room = match node.kind {
        NodeKind::Send => Rect { w: r.w - 12.0, ..r },
        NodeKind::Accept => Rect { x: r.x + 12.0, w: r.w - 12.0, ..r },
        _ => r,
    };
    Some((ink(&node.name.marks(face))?, room))
}

fn note_text(note: &NoteBox, style: Style) -> Option<(Rect, Rect)> {
    Some((ink(&draw_note(note, style))?, note.rect))
}

fn band_text(band: &Band, face: Face) -> Option<(Rect, Rect)> {
    Some((ink(&band.name.marks(face))?, band.head))
}

/// A straight drop from one node to the next, with no guard beside it: in a
/// straight flow these should all be one length. Drops into a merge or a bar
/// are left out, because a shorter branch must stretch to reach them.
fn drop_length(e: &Edge, g: &Layout) -> Option<f64> {
    let [a, b] = e.points[..] else { return None };
    let guarded =
        g.labels.iter().any(|l| l.rect.x > a.0 && l.rect.x - a.0 <= 8.0 && l.rect.y < a.1.max(b.1) && l.rect.bottom() > a.1.min(b.1));
    let target = g.nodes.iter().find(|n| (n.rect.y - b.1).abs() < 0.5 && b.0 > n.rect.x && b.0 < n.rect.right());
    let stretches = target.is_none_or(|n| matches!(n.kind, NodeKind::Merge | NodeKind::Bar));
    (a.0 == b.0 && b.1 > a.1 && !guarded && !stretches).then_some(b.1 - a.1)
}

/// `style` is the one the drawing was laid out in.
pub fn scene(g: &Layout, style: Style) -> Scene {
    let face = style.face();
    let lines: Vec<Vec<Point>> = g.edges.iter().map(|e| e.points.clone()).chain(g.links.iter().map(|l| l.to_vec())).collect();
    let solids = g
        .nodes
        .iter()
        .map(body)
        .chain(g.notes.iter().map(|n| Solid { rect: n.rect, across: false }))
        .chain(g.bands.iter().map(|b| Solid { rect: b.head, across: false }))
        .collect();
    let borders = g.bands.iter().skip(1).map(|b| vec![(b.rect.x, b.head.bottom()), (b.rect.x, b.rect.bottom())]).collect();
    let texts = g
        .nodes
        .iter()
        .filter_map(|node| name_text(node, face))
        .chain(g.notes.iter().filter_map(|note| note_text(note, style)))
        .chain(g.bands.iter().filter_map(|band| band_text(band, face)))
        .collect();
    Scene {
        lines,
        count_bends: true,
        solids,
        backs: Vec::new(),
        rules: Vec::new(),
        borders,
        labels: g.labels.iter().filter_map(|label| ink(&label.text.marks(face))).collect(),
        marks: g.edges.iter().map(|e| tip_box(&e.points, 10.0, 4.5)).collect(),
        texts,
        gaps: g.edges.iter().filter_map(|e| drop_length(e, g)).collect(),
        owners: Vec::new(),
    }
}
