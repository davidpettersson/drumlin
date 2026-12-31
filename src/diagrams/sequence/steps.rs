// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The first stage of the layout: resolves the items of the diagram into a flat
//! tree of drawing steps, each arrow with the execution depth at both its ends.

use super::model::*;

/// A message with its execution depths resolved.
#[derive(Clone, Debug)]
pub(super) struct ArrowStep {
    pub(super) message: Message,
    pub(super) from_depth: usize,
    pub(super) to_depth: usize,
    /// True when the receiver gets a new execution starting at the arrow.
    pub(super) opens: bool,
}

#[derive(Clone, Debug)]
pub(super) enum Close {
    /// The bar ends at the reply drawn just above.
    AtReply,
    /// The bar ends this far below the cursor.
    After(f64),
}

#[derive(Clone, Debug)]
pub(super) struct OperandSteps {
    pub(super) guard: Option<String>,
    /// The lifeline of the first event, and its depth there, for the guard.
    pub(super) first_event: Option<(usize, usize)>,
    pub(super) steps: Vec<Step>,
}

#[derive(Clone, Debug)]
pub(super) enum Step {
    Arrow(ArrowStep),
    Close(usize, Close),
    Destroy(usize),
    Frame(Operator, Option<String>, Vec<OperandSteps>),
    Ref(usize, usize, String),
    Note(NotePlace, Vec<usize>, String),
}

fn first_event(step: &Step) -> Option<(usize, usize)> {
    match step {
        Step::Arrow(a) => match a.message.from {
            End::Life(l) => Some((l, a.from_depth)),
            End::Boundary(_) => match a.message.to {
                End::Life(l) => Some((l, a.to_depth.saturating_sub(usize::from(a.opens)))),
                End::Boundary(_) => None,
            },
        },
        Step::Close(..) => None,
        Step::Destroy(l) => Some((*l, 0)),
        Step::Frame(_, _, operands) => operands.iter().find_map(|o| o.first_event),
        Step::Ref(lo, _, _) => Some((*lo, 0)),
        Step::Note(NotePlace::Over(list), _, _) => list.first().map(|&l| (l, 0)),
        Step::Note(NotePlace::LeftOf(l) | NotePlace::RightOf(l), _, _) => Some((*l, 0)),
    }
}

pub(super) fn lifeline(end: End) -> Option<usize> {
    match end {
        End::Life(l) => Some(l),
        End::Boundary(_) => None,
    }
}

/// The drawing steps of a diagram, in order down the page.
pub(super) fn steps(diagram: &Diagram) -> Vec<Step> {
    walk(&diagram.items, vec![0; diagram.participants.len()]).0
}

/// Expands items into steps, threading the execution depth of each lifeline.
fn walk(items: &[Item], depth: Vec<usize>) -> (Vec<Step>, Vec<usize>) {
    items.iter().fold((Vec::new(), depth), |(mut steps, depth), item| {
        let (new_steps, depth) = walk_item(item, depth);
        steps.extend(new_steps);
        (steps, depth)
    })
}

fn at(depth: &[usize], end: End) -> usize {
    lifeline(end).map_or(0, |l| depth[l])
}

fn arrow_step(message: &Message, depth: &[usize], opens: bool) -> ArrowStep {
    ArrowStep { message: message.clone(), from_depth: at(depth, message.from), to_depth: at(depth, message.to) + usize::from(opens), opens }
}

fn walk_item(item: &Item, depth: Vec<usize>) -> (Vec<Step>, Vec<usize>) {
    match item {
        Item::Message(message) => {
            let self_sync = message.from == message.to && message.sort == Sort::Sync;
            let arrow = Step::Arrow(arrow_step(message, &depth, self_sync));
            let steps = match (self_sync, lifeline(message.to)) {
                (true, Some(l)) => vec![arrow, Step::Close(l, Close::After(12.0))],
                _ => vec![arrow],
            };
            (steps, depth)
        }
        Item::Return(message) => (vec![Step::Arrow(arrow_step(message, &depth, false))], depth),
        Item::Call(message, body) => {
            let opened = lifeline(message.to).map_or_else(
                || depth.clone(),
                |l| {
                    let mut next = depth.clone();
                    next[l] += 1;
                    next
                },
            );
            let first = Step::Arrow(arrow_step(message, &depth, true));
            let (inner, after_body) = walk(body, opened);
            let closes = match (lifeline(message.to), body.last()) {
                (Some(l), Some(Item::Return(_))) => vec![Step::Close(l, Close::AtReply)],
                (Some(l), Some(_)) => vec![Step::Close(l, Close::After(8.0))],
                (Some(l), None) => vec![Step::Close(l, Close::After(16.0))],
                (None, _) => Vec::new(),
            };
            let mut back = after_body;
            if let Some(l) = lifeline(message.to) {
                back[l] -= 1;
            }
            let steps = std::iter::once(first).chain(inner).chain(closes).collect();
            (steps, back)
        }
        Item::Destroy(l) => (vec![Step::Destroy(*l)], depth),
        Item::Ref(over, text) => {
            let (lo, hi) = (*over.iter().min().unwrap(), *over.iter().max().unwrap());
            (vec![Step::Ref(lo, hi, text.clone())], depth)
        }
        Item::Note(place, text) => (vec![Step::Note(place.clone(), depth.clone(), text.clone())], depth),
        Item::Fragment(fragment) => {
            let (operands, depth) = fragment.operands.iter().fold((Vec::new(), depth), |(mut out, depth), operand| {
                let (steps, depth) = walk(&operand.body, depth);
                let first_event = steps.iter().find_map(first_event);
                out.push(OperandSteps { guard: operand.guard.clone(), first_event, steps });
                (out, depth)
            });
            (vec![Step::Frame(fragment.operator, fragment.bounds.clone(), operands)], depth)
        }
    }
}

/// The deepest execution on each of the lifelines.
pub(super) fn deepest(steps: &[Step], participants: usize) -> Vec<usize> {
    fn visit(step: &Step, max: &mut [usize]) {
        match step {
            Step::Arrow(a) => {
                if let End::Life(l) = a.message.from {
                    max[l] = max[l].max(a.from_depth);
                }
                if let End::Life(l) = a.message.to {
                    max[l] = max[l].max(a.to_depth);
                }
            }
            Step::Frame(_, _, operands) => operands.iter().flat_map(|o| &o.steps).for_each(|s| visit(s, max)),
            _ => {}
        }
    }
    let mut max = vec![0; participants];
    steps.iter().for_each(|step| visit(step, &mut max));
    max
}
