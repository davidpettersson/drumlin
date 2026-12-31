// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Notes: taken out of their ranks before ordering and placement, and placed
//! beside their anchors last (Drawing principles, Flow: notes come last).

use super::{Layers, Local};
use crate::core::geometry::{snap_up, GRID};

/// The layers with notes taken out of their ranks: they are placed last.
pub(super) fn without_notes(layers: Layers, local: &Local) -> Layers {
    let ranks =
        layers.ranks.into_iter().map(|row| row.into_iter().filter(|&x| !local.notes.iter().any(|&(n, _)| n == x)).collect()).collect();
    Layers { ranks, ..layers }
}

/// The order with each note in its anchor's rank, for main-axis placement,
/// which must make the rank deep enough for it.
pub(super) fn with_notes(order: &[Vec<usize>], local: &Local, item_rank: &[usize]) -> Vec<Vec<usize>> {
    order
        .iter()
        .enumerate()
        .map(|(r, row)| row.iter().copied().chain(local.notes.iter().filter(|&&(n, _)| item_rank[n] == r).map(|&(n, _)| n)).collect())
        .collect()
}

/// The gap between a note and its anchor.
const NOTE_GAP: f64 = 32.0;

/// What else lies in a note's rank: its span across the flow, and the gap a
/// note keeps from it.
struct Other {
    item: usize,
    lo: f64,
    hi: f64,
    gap: f64,
}

/// One of the two places a note may take.
struct Side {
    /// The note's centre there.
    centre: f64,
    /// How far it misses room.
    miss: f64,
    /// The room left beyond it.
    room: f64,
}

/// Places each note beside its anchor, in the anchor's rank, after everything
/// else (Drawing principles, Flow: notes come last). A side is free when the
/// note fits there at its gap from the anchor, keeping the item gap from every
/// other item and the dummy gap from every long edge in the rank. Of two free
/// sides the roomier wins, the far side on a tie. With neither free, the note
/// takes the side it misses by less, and what lies beyond it in the rank moves
/// out by that much; the anchor never moves.
pub(super) fn place_notes(local: &Local, layers: &Layers, order: &[Vec<usize>], item_rank: &[usize], cross: Vec<f64>) -> Vec<f64> {
    let spacing = &local.spacing;
    local
        .notes
        .iter()
        .fold((cross, Vec::<usize>::new()), |(mut cross, mut placed), &(note, anchor)| {
            let r = item_rank[anchor];
            let half = local.cross_size[note] / 2.0;
            let (alo, ahi) = (cross[anchor] - local.cross_size[anchor] / 2.0, cross[anchor] + local.cross_size[anchor] / 2.0);
            let others: Vec<Other> = order[r]
                .iter()
                .copied()
                .chain(placed.iter().copied().filter(|&n| item_rank[n] == r))
                .filter(|&x| x != anchor)
                .map(|item| {
                    let at = cross[item];
                    let (before, after, gap) = match (item < local.count, layers.label_at(item)) {
                        (true, _) => (local.cross_size[item] / 2.0, local.cross_size[item] / 2.0, spacing.item_gap),
                        (false, Some(label)) => (label.before, label.after, spacing.dummy_gap),
                        (false, None) => (0.0, 0.0, spacing.dummy_gap),
                    };
                    Other { item, lo: at - before, hi: at + after, gap }
                })
                .collect();
            let left_edge = ((alo - NOTE_GAP - 2.0 * half) / GRID).floor() * GRID;
            let right_edge = ahi + NOTE_GAP;
            let side = |after: bool| {
                let lo = if after { right_edge } else { left_edge };
                let hi = lo + 2.0 * half;
                let beyond = others.iter().filter(|o| if after { o.lo >= ahi } else { o.hi <= alo });
                let miss = beyond.clone().map(|o| if after { hi + o.gap - o.lo } else { o.hi + o.gap - lo }).fold(0.0, f64::max);
                let room = beyond.map(|o| if after { o.lo - o.gap - hi } else { lo - o.hi - o.gap }).fold(f64::MAX, f64::min);
                Side { centre: (lo + hi) / 2.0, miss, room }
            };
            let (left, right) = (side(false), side(true));
            let after = match (left.miss > 0.0, right.miss > 0.0) {
                (false, false) => right.room >= left.room,
                (true, false) => true,
                (false, true) => false,
                (true, true) => right.miss <= left.miss,
            };
            let Side { centre, miss, .. } = if after { right } else { left };
            cross[note] = centre;
            let push = snap_up(miss, GRID);
            if push > 0.0 {
                for o in &others {
                    match after {
                        true if o.lo >= ahi => cross[o.item] += push,
                        false if o.hi <= alo => cross[o.item] -= push,
                        _ => {}
                    }
                }
            }
            placed.push(note);
            (cross, placed)
        })
        .0
}
