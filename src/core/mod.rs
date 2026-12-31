// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Drawing and layout primitives shared by the diagram kinds. Nothing here knows
//! a diagram kind's model: callers translate theirs into these plain input
//! types. The layout and the router know only boxes, notes, lines and labels.
//! What drawings share of UML's notation is here too: its symbols in `glyphs`, and
//! how names and keywords are set in `text`, `svg` and `lettering`.

pub mod align;
pub mod ends;
pub mod flow;
pub mod geometry;
pub mod glyphs;
pub mod grow;
pub mod labels;
pub mod layered;
pub mod lettering;
pub mod metrics;
pub mod router;
pub mod style;
pub mod svg;
pub mod text;
