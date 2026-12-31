// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The heads of the lifelines: how large they are, and where the name, the
//! keyword and an actor's stick figure stand in them.

use super::layout::*;
use super::model::*;
use crate::core::geometry::{snap_up, Rect, GRID};
use crate::core::svg::{Anchor, TextStyle};
use crate::core::text::{Face, Weight, FONT};

const NAME_WRAP: f64 = 132.0;
const NAME_LINE: f64 = 16.0;
const KEYWORD_LINE: f64 = 14.0;
/// The size of a stick figure, and the air between it and the text below.
const FIGURE: (f64, f64) = (24.0, 36.0);
const FIGURE_GAP: f64 = 2.0;

/// The lines of a name in its head, as sized and drawn.
pub(super) fn name_lines(face: Face, p: &Participant) -> Vec<String> {
    face.wrap(&p.name, FONT, NAME_WRAP)
}

/// Height of the text-carrying rectangular heads: the same for every lifeline.
pub(super) fn head_height(diagram: &Diagram) -> f64 {
    let height = |p: &Participant| {
        name_lines(diagram.style.face(), p).len() as f64 * NAME_LINE + if p.stereotype.is_some() { KEYWORD_LINE } else { 0.0 } + 18.0
    };
    let tallest = diagram.participants.iter().filter(|p| p.figure == Figure::Box).map(height).fold(40.0, f64::max);
    snap_up(tallest, GRID)
}

pub(super) fn head_width(face: Face, p: &Participant) -> f64 {
    let (name, stereo) = (name_lines(face, p), keyword(p).map_or(0.0, |k| label_width(face, &k)));
    let text = name.iter().map(|l| face.width(l, FONT, Weight::Bold)).fold(0.0, f64::max).max(stereo);
    match p.figure {
        Figure::Box => snap_up((text + 24.0).max(72.0), 2.0 * GRID),
        Figure::Actor => snap_up(text.max(24.0) + 8.0, 2.0 * GRID),
    }
}

/// The stereotype as drawn, in guillemets.
fn keyword(p: &Participant) -> Option<String> {
    p.stereotype.as_ref().map(|s| format!("\u{ab}{s}\u{bb}"))
}

/// The lifeline at `x` of a participant whose head fills `head`: the keyword
/// above the name, both in the middle of a box or at the foot of an actor.
pub(super) fn lifeline_under(face: Face, p: &Participant, x: f64, head: Rect, bottom: f64) -> Lifeline {
    let (names, keyword) = (name_lines(face, p), keyword(p));
    let names_h = names.len() as f64 * NAME_LINE;
    let block = names_h + keyword.as_ref().map_or(0.0, |_| KEYWORD_LINE);
    let (keyword_at, name_at, figure) = match p.figure {
        Figure::Box => {
            let top = head.y + (head.h - block) / 2.0;
            (top + 10.0, top + block - names_h + 12.0, None)
        }
        Figure::Actor => {
            let name_at = head.bottom() - names_h + 12.0;
            let (w, h) = FIGURE;
            let figure = Rect { x: x - w / 2.0, y: head.bottom() - block - FIGURE_GAP - h, w, h };
            (name_at - 18.0, name_at, Some(figure))
        }
    };
    let centred = |lines, first, style| TextBlock { lines, x, first, leading: NAME_LINE, style, anchor: Anchor::Middle };
    Lifeline {
        x,
        top: head.bottom(),
        bottom,
        head,
        figure,
        keyword: keyword.map(|k| centred(vec![k], keyword_at, TextStyle::Stereotype)),
        name: centred(names, name_at, TextStyle::Name),
    }
}
