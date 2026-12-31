// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! State machine diagrams: parse, then lay out, route and draw as pure stages.

mod hybrid;
mod layout;
mod model;
mod parse;
mod render;
mod routing;
#[cfg(test)]
mod scene;
#[cfg(test)]
mod tests;

use crate::core::style::Style;
use crate::core::text::with_face;
use crate::diagrams::engine::LayoutEngine;
use crate::document::{self, Rendered};
#[cfg(test)]
use crate::syntax::Res;

pub use model::Diagram;
pub use parse::parse;

#[cfg(test)]
pub use scene::{figure, label_scene, lines, size};

/// Parses, then lays out, grows boxes, routes and settles the labels: the
/// drawing that the quality measures start from, measured in the face of the
/// caller's scope (`text::with_face`). A `chosen` engine wins over the source's.
#[cfg(test)]
fn drawing(source: &str, chosen: Option<LayoutEngine>) -> Res<(Diagram, hybrid::Drawn)> {
    let parsed = parse(source)?;
    Ok(laid_out(Diagram { engine: chosen.unwrap_or(parsed.engine), ..parsed }))
}

/// Lays out a parsed diagram: what `render` draws, inside its style's face.
fn laid_out(diagram: Diagram) -> (Diagram, hybrid::Drawn) {
    let drawn = hybrid::settle(&diagram, routing::grown(&diagram, routing::points_lined_up(&diagram, routing::arranged(&diagram))));
    (diagram, drawn)
}

/// Draws with the engine and the style chosen, or the source's.
pub fn render(diagram: &Diagram, chosen: Option<LayoutEngine>, style: Option<Style>) -> Rendered {
    let (engine, style) = (chosen.unwrap_or(diagram.engine), style.unwrap_or(diagram.style));
    let diagram = Diagram { engine, style, ..diagram.clone() };
    with_face(style.face(), || {
        let (diagram, drawn) = laid_out(diagram);
        let svg = render::render(&diagram, &drawn.geometry, &drawn.routes, &drawn.placed);
        document::drawn(svg, "transition", &drawn.routes.failed).after(&diagram.warnings)
    })
}
