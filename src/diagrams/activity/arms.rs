// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Arranges the arms of a decision or fork: which one goes straight on, which
//! side the others leave on, how far out each stands, and whether they share
//! rows or go one below the other.

use super::measure::{half, Guard, Outside, Reach, Seq, GAP, HALF};
use super::model::{falls, Stmt};
use crate::core::geometry::{snap_up, GRID};
use std::collections::BTreeMap;

const ARM_GAP: f64 = 32.0;
const SIDE_CLEAR: f64 = 24.0;

/// What placing an arm needs to know before it is sized: the lane it starts in,
/// whether it holds no step, and whether the flow goes on after it.
#[derive(Clone, Copy)]
pub(super) struct ArmFacts {
    entry: Option<usize>,
    empty: bool,
    pub falls: bool,
}

impl ArmFacts {
    pub fn of(body: &[Stmt]) -> ArmFacts {
        ArmFacts { entry: body.first().map(|stmt| stmt.lane), empty: body.is_empty(), falls: falls(body) }
    }
}

/// Where a side arm's guard goes: alone on its side it sits by the corner, at
/// the tail of the flow; sharing a run it sits over its own drop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tail {
    Pivot,
    Corner,
    Shared,
}

/// How the arms leave the opening node.
pub(super) struct Plan {
    /// The arm on the axis, if one is.
    pub pivot: Option<usize>,
    /// The arms from left to right.
    order: Vec<usize>,
    /// Which side of the home axis each arm leaves on: -1, 0 or 1.
    pub sides: Vec<i8>,
    pub tails: Vec<Tail>,
}

impl Plan {
    pub fn of(arms: &[ArmFacts], home: usize, is_fork: bool) -> Plan {
        let (pivot, order) = pivot_and_order(arms, home, is_fork);
        let sides = sides_of(arms, home, pivot, &order);
        let tails = tails(&sides, pivot, is_fork);
        Plan { pivot, order, sides, tails }
    }

    /// The side for the notes in each arm. Notes in a side arm go on its outer
    /// side. An arm on the axis turns its notes away from side arms that all
    /// leave on one side, and otherwise keeps the side its flow already has.
    pub fn note_sides(&self, outside: Outside) -> Vec<Outside> {
        let used = |side: i8| self.sides.contains(&side);
        let on_axis = match (used(-1), used(1)) {
            (true, false) => 1,
            (false, true) => -1,
            _ => outside,
        };
        self.sides.iter().map(|&side| if side == 0 { on_axis } else { side }).collect()
    }

    /// How far each arm's axes stand from the lanes' own, in every lane it reaches.
    pub fn offsets(&self, reaches: &[Reach], minimums: &[f64], home: usize) -> Vec<BTreeMap<usize, f64>> {
        let mut lanes: BTreeMap<usize, Vec<Slot>> = BTreeMap::new();
        for &arm in &self.order {
            for (lane, extent) in reaches[arm].lanes() {
                let minimum = if lane == home { minimums[arm] } else { 0.0 };
                lanes.entry(lane).or_default().push(Slot { arm, left: extent.left, right: extent.right, minimum });
            }
        }
        let mut offsets = vec![BTreeMap::new(); reaches.len()];
        for (lane, slots) in lanes {
            let placed = if lane == home { home_offsets(slots, self.pivot) } else { centred_offsets(&slots) };
            for (arm, x) in placed {
                offsets[arm].insert(lane, x);
            }
        }
        offsets
    }
}

/// How the arms sit in the home lane: the pivot lies on the axis, and the order
/// runs left to right. Three rules keep a straight flow straight: the one arm that
/// continues takes the axis, an empty arm yields it to a body beside it, and
/// otherwise a decision's middle arm takes it, the first declared of two, so the
/// flow passes straight through the diamond (Drawing principles, Lines). A fork
/// is not a decision: with an even count its arms stay symmetric about the axis.
fn pivot_and_order(arms: &[ArmFacts], home: usize, is_fork: bool) -> (Option<usize>, Vec<usize>) {
    let on_home = |i: &usize| arms[*i].entry.is_none_or(|lane| lane == home);
    let only = |wanted: &dyn Fn(&usize) -> bool| {
        let mut found = (0..arms.len()).filter(wanted);
        found.next().filter(|_| found.next().is_none())
    };
    let one_continues = only(&|&i| arms[i].falls).filter(on_home);
    let one_of_two_filled = || only(&|&i| !arms[i].empty).filter(|i| arms.len() == 2 && on_home(i));
    if let Some(pivot) = one_continues.or_else(one_of_two_filled).or_else(|| only(&on_home)) {
        return (Some(pivot), std::iter::once(pivot).chain((0..arms.len()).filter(|&i| i != pivot)).collect());
    }
    let middle = arms.len().saturating_sub(1) / 2;
    let pivot = Some(middle).filter(|middle| (arms.len() % 2 == 1 || !is_fork) && on_home(middle));
    (pivot, (0..arms.len()).collect())
}

fn sides_of(arms: &[ArmFacts], home: usize, pivot: Option<usize>, order: &[usize]) -> Vec<i8> {
    let mut places = vec![0; order.len()];
    for (place, &arm) in order.iter().enumerate() {
        places[arm] = place;
    }
    arms.iter()
        .zip(&places)
        .map(|(arm, &place)| match (arm.entry, pivot) {
            (Some(lane), _) if lane < home => -1,
            (Some(lane), _) if lane > home => 1,
            (_, Some(pivot)) => place.cmp(&places[pivot]) as i8,
            (_, None) if place < order.len() / 2 => -1,
            (_, None) => 1,
        })
        .collect()
}

fn tails(sides: &[i8], pivot: Option<usize>, is_fork: bool) -> Vec<Tail> {
    let alone = |side: i8| sides.iter().filter(|&&s| s == side).count() == 1;
    let (left_alone, right_alone) = (alone(-1), alone(1));
    (0..sides.len())
        .map(|i| match sides[i] {
            side if is_fork || pivot == Some(i) || side == 0 => Tail::Pivot,
            side if if side < 0 { left_alone } else { right_alone } => Tail::Corner,
            _ => Tail::Shared,
        })
        .collect()
}

/// How far out a decision's arm must stand, for its guard and clear of the diamond.
pub(super) fn minimum_distance(guard: Option<&Guard>, tail: Tail) -> f64 {
    match (guard, tail) {
        (Some(guard), Tail::Corner) => snap_up(HALF + 6.0 + guard.w + 16.0, GRID),
        (Some(guard), _) => HALF + SIDE_CLEAR + half(guard.w),
        (None, _) => HALF + SIDE_CLEAR,
    }
}

/// An arm in one lane: how far it reaches to each side of its own axis there,
/// and how far that axis must at least be from the lane's.
struct Slot {
    arm: usize,
    left: f64,
    right: f64,
    minimum: f64,
}

/// Places arms outward from `edge`, each at least at its minimum distance. Gives
/// each arm with its axis.
fn walk<'a>(slots: impl Iterator<Item = &'a Slot>, edge: f64, sign: f64) -> Vec<(usize, f64)> {
    slots
        .scan(edge, |edge, slot| {
            let (inner, outer) = if sign > 0.0 { (slot.left, slot.right) } else { (slot.right, slot.left) };
            let at = (*edge + inner).max(slot.minimum);
            *edge = at + outer + ARM_GAP;
            Some((slot.arm, sign * at))
        })
        .collect()
}

/// The arms' axes in a lane that is not the opening node's: side by side,
/// centred on the lane's axis.
fn centred_offsets(slots: &[Slot]) -> Vec<(usize, f64)> {
    let (Some(first), Some(last)) = (slots.first(), slots.last()) else {
        return Vec::new();
    };
    let placed = walk(slots.iter(), 0.0, 1.0);
    let (left, right) = (placed[0].1 - first.left, placed[placed.len() - 1].1 + last.right);
    let shift = snap_up(-(left + right) / 2.0, GRID);
    placed.into_iter().map(|(arm, x)| (arm, x + shift)).collect()
}

/// The arms' axes in the opening node's own lane: outward from the pivot on the
/// axis, or to both sides of the axis without one.
fn home_offsets(mut slots: Vec<Slot>, pivot: Option<usize>) -> Vec<(usize, f64)> {
    if let Some(at) = pivot.and_then(|pivot| slots.iter().position(|slot| slot.arm == pivot)) {
        let middle = &slots[at];
        let left = walk(slots[..at].iter().rev(), middle.left + ARM_GAP, -1.0);
        let right = walk(slots[at + 1..].iter(), middle.right + ARM_GAP, 1.0);
        return [left, vec![(middle.arm, 0.0)], right].concat();
    }
    let mid = slots.len() / 2;
    let (lefts, rights) = slots.split_at_mut(mid);
    // The two arms next to the axis stand equally far from it.
    let left_needs = lefts.last().map_or(0.0, |slot| (slot.right + ARM_GAP / 2.0).max(slot.minimum));
    let right_needs = rights.first().map_or(0.0, |slot| (slot.left + ARM_GAP / 2.0).max(slot.minimum));
    for slot in lefts.last_mut().into_iter().chain(rights.first_mut()) {
        slot.minimum = left_needs.max(right_needs);
    }
    [walk(lefts.iter().rev(), 0.0, -1.0), walk(rights.iter(), 0.0, 1.0)].concat()
}

/// How far below the first row each arm starts: all of them there, or one below
/// the other.
pub(super) fn tops(reaches: &[Reach], arms: &[Seq]) -> Vec<f64> {
    let stack = must_stack(reaches);
    let mut y = 0.0;
    arms.iter()
        .map(|arm| {
            let top = y;
            if stack {
                y += arm.height + GAP;
            }
            top
        })
        .collect()
}

/// True when arms must not share rows, because a flow in one arm crosses lanes
/// that another occupies. Stacking them keeps every horizontal run clear of nodes.
fn must_stack(reaches: &[Reach]) -> bool {
    let mut spans: Vec<(usize, usize)> = reaches.iter().filter_map(Reach::span).collect();
    spans.sort_unstable();
    // Going by first lane, an arm meets one before it when that one reaches as
    // far as this arm's first lane. Two arms in the same single lane may share rows.
    let (mut furthest, mut furthest_crossing) = (None, None);
    spans.into_iter().any(|(first, last)| {
        let crosses = first != last;
        let meets = if crosses { furthest } else { furthest_crossing } >= Some(first);
        furthest = furthest.max(Some(last));
        if crosses {
            furthest_crossing = furthest_crossing.max(Some(last));
        }
        meets
    })
}
