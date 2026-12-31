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
use crate::core::router::Router;
use crate::core::style::Style;
use crate::diagrams::engine::LayoutEngine;
#[cfg(test)]
use crate::diagrams::quality::Setup;
use crate::document::{self, Rendered};
#[cfg(test)]
use crate::syntax::Res;

pub use model::Diagram;
pub use parse::parse;

#[cfg(test)]
pub use scene::{figure, label_scene, lines, size};

/// Parses, lays out, grows boxes and routes: the drawing that the quality
/// measures start from.
#[cfg(test)]
fn drawing(source: &str, setup: Setup) -> Res<(Diagram, Layout, routing::Routes)> {
    let parsed = parse(source)?;
    let diagram = Diagram { engine: setup.engine.unwrap_or(parsed.engine), style: setup.style, ..parsed };
    Ok(laid_out(diagram, &Router::default()))
}

/// How many path searches the drawing takes.
#[cfg(test)]
pub fn searches(source: &str) -> Res<usize> {
    let router = Router::default();
    laid_out(parse(source)?, &router);
    Ok(router.searches())
}

/// Lays out a parsed diagram: what `render` draws.
fn laid_out(diagram: Diagram, router: &Router) -> (Diagram, Layout, routing::Routes) {
    let geometry = routing::grown(&diagram, router, routing::arranged(&diagram, router));
    let routes = routing::route(&diagram, router, &geometry);
    (diagram, geometry, routes)
}

/// Draws with the engine and the style chosen, or the source's.
pub fn render(diagram: &Diagram, chosen: Option<LayoutEngine>, style: Option<Style>) -> Rendered {
    let (engine, style) = (chosen.unwrap_or(diagram.engine), style.unwrap_or(diagram.style));
    let diagram = Diagram { engine, style, ..diagram.clone() };
    let (diagram, geometry, routes) = laid_out(diagram, &Router::default());
    document::drawn(render::render(&diagram, &geometry, &routes), "connector", &routes.failed).after(&diagram.warnings)
}
