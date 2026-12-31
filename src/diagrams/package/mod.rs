// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Package diagrams: parse, then lay out, route and draw as pure stages.

mod layout;
mod model;
mod parse;
mod render;
mod routing;
#[cfg(test)]
mod scene;

use crate::core::layered::Layout;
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

/// Parses, lays out, grows boxes and routes: the drawing that the quality
/// measures start from, measured in the face of the caller's scope
/// (`text::with_face`). A `chosen` engine wins over the source's.
#[cfg(test)]
fn drawing(source: &str, chosen: Option<LayoutEngine>) -> Res<(Diagram, Layout, routing::Routes)> {
    let parsed = parse(source)?;
    Ok(laid_out(Diagram { engine: chosen.unwrap_or(parsed.engine), ..parsed }))
}

/// Lays out a parsed diagram: what `render` draws, inside its style's face.
fn laid_out(diagram: Diagram) -> (Diagram, Layout, routing::Routes) {
    let geometry = routing::grown(&diagram, routing::arranged(&diagram));
    let routes = routing::route(&diagram, &geometry);
    (diagram, geometry, routes)
}

/// Draws with the engine and the style chosen, or the source's.
pub fn render(diagram: &Diagram, chosen: Option<LayoutEngine>, style: Option<Style>) -> Rendered {
    let (engine, style) = (chosen.unwrap_or(diagram.engine), style.unwrap_or(diagram.style));
    let diagram = Diagram { engine, style, ..diagram.clone() };
    with_face(style.face(), || {
        let (diagram, geometry, routes) = laid_out(diagram);
        document::drawn(render::render(&diagram, &geometry, &routes), "connector", &routes.failed).after(&diagram.warnings)
    })
}
