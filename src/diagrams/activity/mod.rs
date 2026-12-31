// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Activity diagrams: parse, then a recursive structured-flow layout, then draw.
//! They do not use the layered engine: the block tree already says what is beside
//! what, so sizes are measured from the leaves up and placed from the root down.

mod arms;
mod layout;
mod measure;
mod model;
mod parse;
mod place;
mod render;
#[cfg(test)]
mod scene;
#[cfg(test)]
mod tests;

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
    Ok(scene::scene(&layout::layout(&diagram)))
}

/// The size measures: the flows' and note links' length (the scene's lines)
/// and the drawn document's frame.
#[cfg(test)]
pub fn size(source: &str) -> Res<crate::core::metrics::Size> {
    let diagram = parse(source)?;
    let laid = layout::layout(&diagram);
    let frame = crate::core::svg::frame(&render::render(&diagram, &laid)).expect("a document has a frame");
    Ok(crate::core::metrics::size(&scene::scene(&laid).lines, frame))
}

/// A node's box with whether it is a decision, and a flow's polyline.
#[cfg(test)]
pub type FlowParts = (Vec<(crate::core::geometry::Rect, bool)>, Vec<Vec<crate::core::geometry::Point>>);

/// The laid-out nodes and flows, for the flow measures: every node's box with
/// whether it is a decision, and every flow's polyline.
#[cfg(test)]
pub fn flow_parts(source: &str) -> Res<FlowParts> {
    let g = layout::layout(&parse(source)?);
    let nodes = g.nodes.iter().map(|n| (n.rect, n.kind == layout::NodeKind::Decision)).collect();
    Ok((nodes, g.edges.iter().map(|e| e.points.clone()).collect()))
}
