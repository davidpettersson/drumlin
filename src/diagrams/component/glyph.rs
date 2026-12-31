// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Component notation as routing and drawing both need it: the room an
//! interface glyph takes on its line, and where ports, stubs and their names
//! sit. It depends on neither `routing` nor `render`.

use super::model::*;
use crate::core::geometry::{Direction, Point, Rect, Side};
use crate::core::svg::Anchor;
use crate::core::text::small_width;

/// Plain line an interface glyph keeps on each side, up to the box edge or the
/// bend where its segment ends, so the glyph reads as a thing of its own between
/// two visible stubs (Drawing principles, Component diagrams: give an interface room).
pub const CLEARANCE: f64 = 16.0;
/// The longest half-length of a wired dependency, from its middle to the socket
/// or to the ball.
pub const WIRE_HALF: f64 = 24.0;
/// The socket's and the ball's reach along the line from their centres.
pub const SOCKET_R: f64 = 8.0;
pub const BALL_R: f64 = 5.0;

/// The straight run an interface connector's glyph needs on one segment: its
/// clearance, the glyph at full size, and its clearance again. Other
/// connectors need none.
pub fn glyph_run(kind: EdgeKind) -> f64 {
    match kind {
        EdgeKind::Wired => 2.0 * CLEARANCE + 2.0 * WIRE_HALF + SOCKET_R + BALL_R,
        EdgeKind::Assembly => 2.0 * CLEARANCE + SOCKET_R + BALL_R,
        _ => 0.0,
    }
}

pub struct StubGeom {
    pub stub: usize,
    pub base: Point,
    pub side: Side,
    /// On a top or bottom side, the interface name goes beyond the ball,
    /// centred on the line, instead of right of it, where the right would
    /// cross the side of the container around the owner.
    pub name_beyond: bool,
}

pub struct PortGeom {
    pub port: usize,
    pub center: Point,
    pub side: Side,
}

pub fn segment_length(a: Point, b: Point) -> f64 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs()
}

/// Index of the longest segment. Earlier segments win ties.
fn longest(points: &[Point]) -> usize {
    (0..points.len() - 1)
        .fold((0, -1.0), |(best, length), i| {
            let l = segment_length(points[i], points[i + 1]);
            if l > length {
                (i, l)
            } else {
                (best, length)
            }
        })
        .0
}

/// Index of the segment for a ball-and-socket glyph. Segments along the flow
/// keep the glyph and its name clear of container boundaries.
pub fn glyph_segment(points: &[Point], direction: Direction) -> usize {
    let flow_horizontal = direction == Direction::Right;
    let along_flow = (0..points.len() - 1).filter(|&i| {
        let (a, b) = (points[i], points[i + 1]);
        (a.1 == b.1) == flow_horizontal && segment_length(a, b) >= 56.0
    });
    along_flow
        .fold(None, |best: Option<(usize, f64)>, i| {
            let l = segment_length(points[i], points[i + 1]);
            match best {
                Some((_, length)) if l <= length => best,
                _ => Some((i, l)),
            }
        })
        .map_or_else(|| longest(points), |(i, _)| i)
}

/// A port name's text position, anchor and occupied box.
pub fn port_label(d: &Diagram, port: &PortGeom) -> (f64, f64, Anchor, Rect) {
    let (x, y) = port.center;
    let w = small_width(&d.ports[port.port].name);
    match port.side {
        Side::Left => (x - 10.0, y - 9.0, Anchor::End, Rect { x: x - 10.0 - w, y: y - 20.0, w, h: 14.0 }),
        Side::Right => (x + 10.0, y - 9.0, Anchor::Start, Rect { x: x + 10.0, y: y - 20.0, w, h: 14.0 }),
        Side::Top => (x + 10.0, y - 9.0, Anchor::Start, Rect { x: x + 10.0, y: y - 20.0, w, h: 14.0 }),
        Side::Bottom => (x + 10.0, y + 18.0, Anchor::Start, Rect { x: x + 10.0, y: y + 7.0, w, h: 14.0 }),
    }
}
