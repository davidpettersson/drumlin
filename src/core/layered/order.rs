// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Ordering within ranks: weighted-median sweeps with transposition to reduce
//! crossings, order constraints applied after every sweep, and before-side
//! labels put first between parallel edges.

use super::{LabelSide, Layers, Local};
use std::collections::BTreeSet;

pub(super) fn positions(ranks: &[Vec<usize>], total: usize) -> Vec<usize> {
    ranks.iter().flat_map(|row| row.iter().enumerate()).fold(vec![0usize; total], |mut p, (i, &x)| {
        p[x] = i;
        p
    })
}

fn crossings(ranks: &[Vec<usize>], links: &[(usize, usize)], total: usize) -> usize {
    let p = positions(ranks, total);
    let rank_of = rank_index(ranks, total);
    // Only links that leave the same rank can cross.
    let mut leaving: Vec<Vec<(usize, usize)>> = vec![Vec::new(); ranks.len()];
    links.iter().for_each(|&(a, b)| leaving[rank_of[a]].push((p[a], p[b])));
    leaving.iter().map(|links| crossing_pairs(links)).sum()
}

/// How many pairs of links cross, each given as the places of its two ends.
fn crossing_pairs(links: &[(usize, usize)]) -> usize {
    let cross = |(a, b): (usize, usize), (e, f): (usize, usize)| (a < e && b > f) || (a > e && b < f);
    links.iter().enumerate().map(|(i, &x)| links[i + 1..].iter().filter(|&&y| cross(x, y)).count()).sum()
}

/// The weighted median of sorted neighbour positions (Gansner et al. 1993): with
/// an even count above two, the middle pair is weighted toward the side whose
/// positions are packed more tightly. `None` when there are no neighbours.
fn weighted_median(p: &[f64]) -> Option<f64> {
    let m = p.len() / 2;
    match p.len() {
        0 => None,
        n if n % 2 == 1 => Some(p[m]),
        2 => Some((p[0] + p[1]) / 2.0),
        n => {
            let (left, right) = (p[m - 1] - p[0], p[n - 1] - p[m]);
            if left + right == 0.0 {
                Some((p[m - 1] + p[m]) / 2.0)
            } else {
                Some((p[m - 1] * right + p[m] * left) / (left + right))
            }
        }
    }
}

/// One weighted-median pass over rank `r`, using `fixed` as the reference rank.
/// Items without neighbours there keep their place. With `flip`, items with
/// equal medians swap, which lets alternate sweeps escape ties. `beside` lists
/// what each item is linked to.
fn reorder_rank(ranks: &[Vec<usize>], beside: &[Vec<usize>], r: usize, fixed: usize, flip: bool) -> Vec<usize> {
    let mut place: Vec<Option<usize>> = vec![None; beside.len()];
    ranks[fixed].iter().enumerate().for_each(|(i, &x)| place[x] = Some(i));
    let medians: Vec<Option<f64>> = ranks[r]
        .iter()
        .map(|&x| {
            let mut neighbours: Vec<f64> = beside[x].iter().filter_map(|&y| place[y]).map(|i| i as f64).collect();
            neighbours.sort_by(f64::total_cmp);
            weighted_median(&neighbours)
        })
        .collect();
    // Items with a median are sorted among the places such items hold; the
    // others stay where they are.
    let mut movable: Vec<(f64, usize)> = medians.iter().enumerate().filter_map(|(place, &median)| Some((median?, place))).collect();
    movable.sort_by(|(median, place), (other, at)| median.total_cmp(other).then(if flip { at.cmp(place) } else { place.cmp(at) }));
    let mut sorted = movable.into_iter().map(|(_, place)| ranks[r][place]);
    ranks[r].iter().enumerate().map(|(i, &x)| if medians[i].is_some() { sorted.next().unwrap() } else { x }).collect()
}

/// Crossings among the links joining rank `r` to its neighbouring ranks.
fn rank_crossings(links: &[(usize, usize)], rank_of: &[usize], p: &[usize], r: usize) -> usize {
    let touching: Vec<(usize, usize)> = links
        .iter()
        .filter(|&&(a, b)| rank_of[a] == r || rank_of[b] == r)
        .map(|&(a, b)| if rank_of[a] < rank_of[b] { (a, b) } else { (b, a) })
        .collect();
    // Links to the rank before and to the rank after do not cross each other.
    let (before, after): (Vec<_>, Vec<_>) = touching.into_iter().partition(|&(a, _)| rank_of[a] != r);
    [before, after].iter().map(|links| crossing_pairs(&links.iter().map(|&(a, b)| (p[a], p[b])).collect::<Vec<_>>())).sum()
}

pub(super) fn rank_index(ranks: &[Vec<usize>], total: usize) -> Vec<usize> {
    ranks.iter().enumerate().flat_map(|(r, row)| row.iter().map(move |&x| (r, x))).fold(vec![0usize; total], |mut acc, (r, x)| {
        acc[x] = r;
        acc
    })
}

/// Swaps neighbours within each rank while that lowers crossings (Gansner et
/// al.'s `transpose`). With `flip`, equal counts swap too. Pairs held by an
/// order constraint never swap.
fn transpose(
    mut ranks: Vec<Vec<usize>>,
    links: &[(usize, usize)],
    total: usize,
    pinned: &dyn Fn(usize, usize) -> bool,
    flip: bool,
) -> Vec<Vec<usize>> {
    let rank_of = rank_index(&ranks, total);
    let mut p = positions(&ranks, total);
    let mut up: Vec<Vec<usize>> = vec![Vec::new(); total];
    let mut down: Vec<Vec<usize>> = vec![Vec::new(); total];
    for &(a, b) in links {
        let (a, b) = if rank_of[a] < rank_of[b] { (a, b) } else { (b, a) };
        down[a].push(b);
        up[b].push(a);
    }
    // Swapping two neighbours changes only the crossings between their own
    // links: how many there are as they stand, and how many once swapped.
    let count = |xs: &[usize], ys: &[usize], p: &[usize]| -> (i64, i64) {
        let pairs = || xs.iter().flat_map(|&x| ys.iter().map(move |&y| (p[x], p[y])));
        (pairs().filter(|(x, y)| x > y).count() as i64, pairs().filter(|(x, y)| x < y).count() as i64)
    };
    // Equal-count swaps happen once per pair at most, so the loop ends.
    let mut flipped: BTreeSet<(usize, usize)> = BTreeSet::new();
    for _ in 0..total.max(4) {
        let mut improved = false;
        for (r, row) in ranks.iter_mut().enumerate() {
            let mut now = if flip { rank_crossings(links, &rank_of, &p, r) as i64 } else { 0 };
            for i in 1..row.len() {
                let (v, w) = (row[i - 1], row[i]);
                if pinned(v, w) {
                    continue;
                }
                let (u, d) = (count(&up[v], &up[w], &p), count(&down[v], &down[w], &p));
                let delta = u.1 + d.1 - u.0 - d.0;
                let key = (v.min(w), v.max(w));
                let tie = flip && delta == 0 && now > 0 && !flipped.contains(&key);
                if delta < 0 || tie {
                    row.swap(i - 1, i);
                    p.swap(v, w);
                    now += delta;
                    improved |= delta < 0;
                    if tie {
                        flipped.insert(key);
                    }
                }
            }
        }
        if !improved {
            break;
        }
    }
    ranks
}

/// An initial order from a depth-first walk along the links, so a tree starts
/// with no crossings. Roots are taken in input order.
fn depth_first_order(question: &Question) -> Vec<Vec<usize>> {
    let total = question.total;
    let rank_of = rank_index(&question.ranks, total);
    let mut seen = vec![false; total];
    let mut visit = Vec::with_capacity(total);
    let starts: Vec<usize> = question.ranks.iter().flatten().copied().collect();
    for &start in &starts {
        let mut stack = vec![start];
        while let Some(x) = stack.pop() {
            if std::mem::replace(&mut seen[x], true) {
                continue;
            }
            visit.push(x);
            let mut next: Vec<usize> =
                question.links.iter().filter(|&&(a, b)| a == x && rank_of[b] > rank_of[a] && !seen[b]).map(|&(_, b)| b).collect();
            next.dedup();
            stack.extend(next.into_iter().rev());
        }
    }
    let order = positions(&[visit], total);
    question
        .ranks
        .iter()
        .map(|row| {
            let mut row = row.clone();
            row.sort_by_key(|&x| order[x]);
            row
        })
        .collect()
}

/// All that the order within the ranks depends on.
#[derive(Clone, Debug, PartialEq)]
struct Question {
    ranks: Vec<Vec<usize>>,
    links: Vec<(usize, usize)>,
    total: usize,
    adjacent: Vec<(usize, usize)>,
    across: Vec<(usize, usize)>,
}

/// The orders within ranks found so far. A kind that compares several layouts
/// of one diagram, which differ in sizes and spacing only, passes the same
/// `Orders` to each, and the crossings are then reduced once.
#[derive(Debug, Default)]
pub struct Orders {
    known: Vec<(Question, Vec<Vec<usize>>)>,
}

impl Orders {
    /// The order within the ranks of `layers`, with as few crossings as the
    /// sweeps find.
    pub(super) fn of(&mut self, layers: &Layers, local: &Local) -> Vec<Vec<usize>> {
        let question = Question {
            ranks: layers.ranks.clone(),
            links: layers.links.clone(),
            total: layers.total,
            adjacent: local.adjacent.clone(),
            across: local.across.clone(),
        };
        if let Some((_, order)) = self.known.iter().find(|(known, _)| *known == question) {
            return order.clone();
        }
        let order = reduce_crossings(&question);
        self.known.push((question, order.clone()));
        order
    }
}

/// Weighted-median sweeps with transposition, from two initial orders, keeping
/// the best ordering seen. Order constraints are applied after every sweep, so
/// the kept ordering already satisfies them and is scored as it will be drawn.
fn reduce_crossings(question: &Question) -> Vec<Vec<usize>> {
    let Question { links, total, adjacent, across, .. } = question;
    let total = *total;
    let rank_count = question.ranks.len();
    let pinned = |a: usize, b: usize| {
        let held = |&(x, y): &(usize, usize)| (x == a && y == b) || (x == b && y == a);
        adjacent.iter().any(held) || across.iter().any(held)
    };
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); total];
    for &(a, b) in links {
        beside[a].push(b);
        beside[b].push(a);
    }
    let constrain = |ranks: Vec<Vec<usize>>| apply_order_constraints(ranks, question);
    let starts = [question.ranks.clone(), depth_first_order(question)];
    let mut best = constrain(question.ranks.clone());
    let mut best_score = crossings(&best, links, total);
    for start in starts {
        let mut ranks = constrain(start);
        for sweep in 0..24 {
            if best_score == 0 {
                return best;
            }
            let flip = sweep % 4 >= 2;
            let visits: Vec<(usize, usize)> = match sweep % 2 {
                0 => (1..rank_count).map(|r| (r, r - 1)).collect(),
                _ => (0..rank_count.saturating_sub(1)).rev().map(|r| (r, r + 1)).collect(),
            };
            for (r, fixed) in visits {
                ranks[r] = reorder_rank(&ranks, &beside, r, fixed, flip);
            }
            ranks = constrain(transpose(constrain(ranks), links, total, &pinned, flip));
            let score = crossings(&ranks, links, total);
            if score < best_score {
                best_score = score;
                best = ranks.clone();
            }
        }
    }
    best
}

fn move_next_to(ranks: Vec<Vec<usize>>, moved: usize, anchor: usize, slot: Place) -> Vec<Vec<usize>> {
    ranks
        .into_iter()
        .map(|mut row| {
            if row.contains(&moved) && row.contains(&anchor) {
                row.retain(|&x| x != moved);
                let at = row.iter().position(|&x| x == anchor).unwrap();
                row.insert(
                    match slot {
                        Place::Before => at,
                        Place::After => at + 1,
                    },
                    moved,
                );
            }
            row
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Place {
    Before,
    After,
}

/// Explicit ordering overrides crossing reduction. Items that belong next to
/// another go there first. An item that then moves to keep an order leaves them
/// behind, so both steps run once more.
fn apply_order_constraints(order: Vec<Vec<usize>>, question: &Question) -> Vec<Vec<usize>> {
    (0..2).fold(order, |order, _| {
        let order = question.adjacent.iter().fold(order, |order, &(moved, anchor)| move_next_to(order, moved, anchor, Place::After));
        hold_across(order, &question.across, question.total)
    })
}

/// Moves items forward in their ranks until every pair in `across` is in order.
/// A move may break the order of a pair before it in the list, so the list is
/// walked again until nothing moves. An item only ever moves forward, and it
/// stays once every item that must follow it stays. The pairs hold together
/// (`Agreement`), so each walk settles one more step of the longest chain, and
/// one walk per pair is enough.
fn hold_across(mut order: Vec<Vec<usize>>, across: &[(usize, usize)], total: usize) -> Vec<Vec<usize>> {
    for _ in across {
        let mut moved = false;
        for &(a, b) in across {
            let p = positions(&order, total);
            if p[a] > p[b] {
                order = move_next_to(order, a, b, Place::Before);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    order
}

/// Parallel edges between the same two items put a before-side label first, so
/// the two lines run close together with their labels on the outside.
pub(super) fn order_label_sides(order: Vec<Vec<usize>>, layers: &Layers) -> Vec<Vec<usize>> {
    let swaps = layers
        .labels
        .iter()
        .flat_map(|a| layers.labels.iter().map(move |b| (a, b)))
        .filter(|(a, b)| a.rank == b.rank && a.side == LabelSide::Before && b.side == LabelSide::After && a.ends == b.ends);
    swaps.fold(order, |mut order, (a, b)| {
        let row = &mut order[a.rank];
        let (i, j) = (row.iter().position(|&x| x == a.item).unwrap(), row.iter().position(|&x| x == b.item).unwrap());
        if i > j {
            row.swap(i, j);
        }
        order
    })
}
