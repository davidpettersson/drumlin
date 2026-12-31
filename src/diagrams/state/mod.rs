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

/// Parses, then lays out, grows boxes, routes and settles the labels: the
/// drawing that the quality measures start from.
#[cfg(test)]
fn drawing(source: &str, setup: Setup) -> Res<(Diagram, hybrid::Drawn)> {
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
fn laid_out(diagram: Diagram, router: &Router) -> (Diagram, hybrid::Drawn) {
    let drawn = hybrid::settle(
        &diagram,
        router,
        routing::grown(&diagram, router, routing::points_lined_up(&diagram, router, routing::arranged(&diagram, router))),
    );
    (diagram, drawn)
}

/// Draws with the engine and the style chosen, or the source's.
pub fn render(diagram: &Diagram, chosen: Option<LayoutEngine>, style: Option<Style>) -> Rendered {
    let (engine, style) = (chosen.unwrap_or(diagram.engine), style.unwrap_or(diagram.style));
    let diagram = Diagram { engine, style, ..diagram.clone() };
    let (diagram, drawn) = laid_out(diagram, &Router::default());
    let svg = render::render(&diagram, &drawn.geometry, &drawn.routes, &drawn.placed);
    document::drawn(svg, "transition", &drawn.routes.failed).after(&diagram.warnings)
}
