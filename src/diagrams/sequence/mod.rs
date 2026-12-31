// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Sequence diagrams: parse, then a timeline layout, then draw, as pure stages.
//! They do not use the layered engine: columns come from label widths and rows
//! from a walk over the message list.

mod columns;
mod layout;
mod model;
mod parse;
mod render;
mod rows;
#[cfg(test)]
mod scene;
mod steps;

use crate::core::style::Style;
use crate::core::text::with_face;
use crate::document::{self, Rendered};
#[cfg(test)]
use crate::syntax::Res;

pub use model::Diagram;
pub use parse::parse;

/// Draws in the `style` chosen, or the source's.
pub fn render(diagram: &Diagram, style: Option<Style>) -> Rendered {
    let diagram = Diagram { style: style.unwrap_or(diagram.style), ..diagram.clone() };
    let svg = with_face(diagram.style.face(), || render::render(&diagram, &layout::layout(&diagram)));
    document::drawn(svg, "line", &[])
}

/// The laid-out drawing, for layout quality measurements.
#[cfg(test)]
pub fn scene(source: &str) -> Res<crate::core::metrics::Scene> {
    let diagram = parse(source)?;
    Ok(scene::scene(&diagram, &layout::layout(&diagram)))
}

/// The size measures: the messages' length (the scene's lines) and the drawn
/// document's frame.
#[cfg(test)]
pub fn size(source: &str) -> Res<crate::core::metrics::Size> {
    let diagram = parse(source)?;
    let laid = layout::layout(&diagram);
    let frame = crate::core::svg::frame(&render::render(&diagram, &laid)).expect("a document has a frame");
    Ok(crate::core::metrics::size(&scene::scene(&diagram, &laid).lines, frame))
}
