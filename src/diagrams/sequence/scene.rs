// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! A laid-out sequence diagram as a `core::metrics::Scene`, for the quality test.
//!
//! Only what the notation leaves to layout counts. Messages cross lifelines and
//! execution bars by definition, and a self message always has two corners, so
//! neither is a flaw. Text crossing a lifeline, a frame edge or an arrowhead is.

use super::layout::*;
use super::model::*;
use crate::core::geometry::{Point, Rect};
use crate::core::glyphs::note_wrapped;
use crate::core::metrics::{ink, tip_box, Scene, Solid};
use crate::core::style::Style;
use crate::core::svg::{Anchor, Mark, TextStyle};
use crate::core::text::{Face, FONT, SMALL};

/// The ink of a text block, drawn as `render` does.
fn ink_of(block: &TextBlock, face: Face) -> Rect {
    let (size, measure): (f64, fn(Face, &str) -> f64) = match block.style {
        TextStyle::Keyword => (FONT, Face::keyword_width),
        TextStyle::Name | TextStyle::NameItalic => (FONT, Face::name_width),
        _ => (SMALL, Face::small_width),
    };
    let w = block.lines.iter().map(|line| measure(face, line)).fold(0.0, f64::max);
    let left = match block.anchor {
        Anchor::Start => block.x,
        Anchor::Middle => block.x - w / 2.0,
        Anchor::End => block.x - w,
    };
    ink(left, w, block.first, block.first + (block.lines.len() as f64 - 1.0) * block.leading, size)
}

fn solid(rect: Rect) -> Solid {
    Solid { rect, across: false }
}

fn outline(r: Rect) -> Vec<Vec<Point>> {
    let (x0, y0, x1, y1) = (r.x, r.y, r.right(), r.bottom());
    vec![vec![(x0, y0), (x1, y0)], vec![(x1, y0), (x1, y1)], vec![(x1, y1), (x0, y1)], vec![(x0, y1), (x0, y0)]]
}

/// Head text: names in a box are contained text; an actor's name stands free.
fn head_text(line: &Lifeline, face: Face) -> (Vec<(Rect, Rect)>, Vec<Rect>, Solid) {
    let texts = std::iter::once(&line.name).chain(&line.keyword).map(|block| ink_of(block, face));
    match line.figure {
        None => (texts.map(|t| (t, line.head)).collect(), Vec::new(), solid(line.head)),
        Some(figure) => (Vec::new(), texts.collect(), solid(figure)),
    }
}

/// The ink of the text that `note_wrapped` draws, in the note's sheet.
fn note_text(note: &DrawnNote, style: Style) -> (Rect, Rect) {
    let lines: Vec<Rect> = note_wrapped(note.rect, &note.text, note.wrap, style).iter().filter_map(Mark::ink).collect();
    let (first, last) = (lines[0], lines[lines.len() - 1]);
    let w = lines.iter().map(|line| line.w).fold(0.0, f64::max);
    (Rect { w, h: last.bottom() - first.y, ..first }, note.rect)
}

fn ref_text(r: &DrawnRef, face: Face) -> (Rect, Rect) {
    let room = Rect { x: r.tab.right(), w: r.rect.right() - r.tab.right(), ..r.rect };
    (ink_of(&r.text, face), room)
}

fn tab_text(frame: &DrawnFrame, face: Face) -> (Rect, Rect) {
    (ink_of(&frame.operator, face), Rect { w: frame.tab.w - TAB_SLANT, ..frame.tab })
}

/// Arrowheads and boundary dots.
fn marks(a: &DrawnArrow) -> Vec<Rect> {
    let head = tip_box(&a.points, 10.0, 4.5);
    let dot = a.dot.map(|(x, y)| Rect { x: x - 4.0, y: y - 4.0, w: 8.0, h: 8.0 });
    std::iter::once(head).chain(dot).collect()
}

/// The row of a plain message: one horizontal run with at most one label line,
/// not creating a lifeline (whose head needs room above the row).
fn plain_row(a: &DrawnArrow) -> Option<f64> {
    (a.points.len() == 2 && a.sort != Sort::Create && a.label.as_ref().is_none_or(|l| l.text.lines.len() == 1)).then_some(a.points[0].1)
}

/// The space between consecutive plain messages with nothing drawn between them.
fn row_gaps(g: &Layout) -> Vec<f64> {
    let events: Vec<f64> = g
        .bars
        .iter()
        .flat_map(|b| [b.rect.y, b.rect.bottom()])
        .chain(g.frames.iter().flat_map(|f| [f.rect.y, f.rect.bottom()].into_iter().chain(f.separators.iter().copied())))
        .chain(g.refs.iter().flat_map(|r| [r.rect.y, r.rect.bottom()]))
        .chain(g.notes.iter().flat_map(|n| [n.rect.y, n.rect.bottom()]))
        .chain(g.crosses.iter().map(|c| c.1))
        .chain(g.lifelines.iter().map(|l| l.head.bottom()))
        .chain(g.arrows.iter().filter(|a| plain_row(a).is_none()).flat_map(|a| a.points.iter().map(|p| p.1)))
        .collect();
    let mut rows: Vec<f64> = g.arrows.iter().filter_map(plain_row).collect();
    rows.sort_by(f64::total_cmp);
    rows.windows(2).filter(|w| !events.iter().any(|&y| y > w[0] + 0.5 && y < w[1] - 0.5)).map(|w| w[1] - w[0]).collect()
}

/// `style` is the one the drawing was laid out in.
pub fn scene(g: &Layout, style: Style) -> Scene {
    let face = style.face();
    let heads: Vec<_> = g.lifelines.iter().map(|line| head_text(line, face)).collect();
    let solids: Vec<Solid> = heads
        .iter()
        .map(|h| h.2)
        .chain(g.notes.iter().map(|n| solid(n.rect)))
        .chain(g.refs.iter().map(|r| solid(r.rect)))
        .chain(g.frames.iter().map(|f| solid(f.tab)))
        .collect();
    let message_labels = g.arrows.iter().filter_map(|a| a.label.as_ref()).map(|l| ink_of(&l.text, face));
    let guards = g.frames.iter().flat_map(|f| &f.guards).map(|guard| ink_of(&guard.text, face));
    let labels = message_labels.chain(guards).chain(heads.iter().flat_map(|h| h.1.clone())).collect();
    let texts = heads
        .iter()
        .flat_map(|h| h.0.clone())
        .chain(g.notes.iter().map(|note| note_text(note, style)))
        .chain(g.refs.iter().map(|r| ref_text(r, face)))
        .chain(g.frames.iter().map(|frame| tab_text(frame, face)))
        .collect();
    let borders = g
        .frames
        .iter()
        .flat_map(|f| outline(f.rect).into_iter().chain(f.separators.iter().map(|&y| vec![(f.rect.x, y), (f.rect.right(), y)])))
        .collect();
    let crosses = g.crosses.iter().map(|&(x, y)| Rect { x: x - 7.0, y: y - 7.0, w: 14.0, h: 14.0 });
    Scene {
        lines: g.arrows.iter().map(|a| a.points.clone()).collect(),
        count_bends: false,
        solids,
        backs: g.bars.iter().map(|b| b.rect).collect(),
        // From just below the head, so an actor's name may sit on top of its own lifeline.
        rules: g.lifelines.iter().map(|l| vec![(l.x, l.top + 3.0), (l.x, l.bottom)]).collect(),
        borders,
        labels,
        marks: g.arrows.iter().flat_map(marks).chain(crosses).collect(),
        texts,
        gaps: row_gaps(g),
        owners: Vec::new(),
    }
}
