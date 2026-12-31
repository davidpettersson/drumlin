// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! A parsed diagram of any kind, and drawing it.

use crate::core::style::Style;
use crate::diagnostic::{Code, Diagnostic};
use crate::diagrams::engine::{self, LayoutEngine};
use crate::diagrams::{activity, component, package, sequence, state};
use crate::syntax::{self, Res};

/// The kinds of diagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    Component,
    Package,
    Sequence,
    State,
    Activity,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Kind; 5] = [Kind::Component, Kind::Package, Kind::Sequence, Kind::State, Kind::Activity];

    /// The word after `diagram` in the header.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Component => "component",
            Kind::Package => "package",
            Kind::Sequence => "sequence",
            Kind::State => "state",
            Kind::Activity => "activity",
        }
    }

    /// The kind called `name`.
    pub fn named(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Whether a layout engine can be chosen. The other kinds have a layout of
    /// their own.
    pub fn has_engines(self) -> bool {
        matches!(self, Kind::Component | Kind::Package | Kind::State)
    }
}

/// Choices made outside the source, which win over its statements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RenderOptions {
    /// The layout engine, for component, package and state diagrams. `None`
    /// keeps the source's `layout` statement, or the default.
    pub layout: Option<LayoutEngine>,
    /// The drawing style. `None` keeps the source's `style` statement, or the
    /// default.
    pub style: Option<Style>,
}

impl RenderOptions {
    pub fn with_layout(self, layout: LayoutEngine) -> RenderOptions {
        RenderOptions { layout: Some(layout), ..self }
    }

    pub fn with_style(self, style: Style) -> RenderOptions {
        RenderOptions { style: Some(style), ..self }
    }
}

/// A drawing, and what there is to say about it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rendered {
    /// A standalone SVG document.
    pub svg: String,
    pub warnings: Vec<Diagnostic>,
}

/// A valid diagram, ready to draw.
#[derive(Debug)]
pub struct Document {
    diagram: Diagram,
    /// The position of the `diagram` header, or the start of the source.
    header: (usize, usize),
}

#[derive(Debug)]
enum Diagram {
    Component(component::Diagram),
    Package(package::Diagram),
    Sequence(sequence::Diagram),
    State(state::Diagram),
    Activity(activity::Diagram),
}

impl Document {
    /// Reads and checks a source. The error is the first in the source.
    pub fn parse(source: &str) -> Result<Document, Diagnostic> {
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let header = syntax::header(source);
        let kind = match &header {
            None => Kind::Component,
            Some(header) => syntax::kind(header)?,
        };
        let diagram = match kind {
            Kind::Component => Diagram::Component(component::parse(source)?),
            Kind::Package => Diagram::Package(package::parse(source)?),
            Kind::Sequence => Diagram::Sequence(sequence::parse(source)?),
            Kind::State => Diagram::State(state::parse(source)?),
            Kind::Activity => Diagram::Activity(activity::parse(source)?),
        };
        Ok(Document { diagram, header: header.map_or((1, 1), |header| (header.line, header.col)) })
    }

    pub fn kind(&self) -> Kind {
        match self.diagram {
            Diagram::Component(_) => Kind::Component,
            Diagram::Package(_) => Kind::Package,
            Diagram::Sequence(_) => Kind::Sequence,
            Diagram::State(_) => Kind::State,
            Diagram::Activity(_) => Kind::Activity,
        }
    }

    /// Whether the diagram can be drawn with these options. The only choice
    /// that may not apply is a layout engine for a kind with its own layout.
    pub fn validate(&self, options: &RenderOptions) -> Result<(), Diagnostic> {
        match options.layout {
            Some(_) if !self.kind().has_engines() => engine::not_layered(self.kind().name(), self.header),
            _ => Ok(()),
        }
    }

    /// Draws the diagram. The same diagram and options always give the same
    /// drawing.
    pub fn render(&self, options: &RenderOptions) -> Result<Rendered, Diagnostic> {
        self.validate(options)?;
        let RenderOptions { layout, style } = *options;
        Ok(match &self.diagram {
            Diagram::Component(diagram) => component::render(diagram, layout, style),
            Diagram::Package(diagram) => package::render(diagram, layout, style),
            Diagram::Sequence(diagram) => sequence::render(diagram, style),
            Diagram::State(diagram) => state::render(diagram, layout, style),
            Diagram::Activity(diagram) => activity::render(diagram, style),
        })
    }
}

/// The engine and style named in `options`, or the error for an unknown name.
pub(crate) fn named_options(options: &crate::Options) -> Res<RenderOptions> {
    let layout = options.layout.as_deref().map(|name| LayoutEngine::named(name).ok_or_else(|| engine::unknown(name)));
    let style = options.style.as_deref().map(|name| Style::named(name).ok_or_else(|| crate::diagrams::style::unknown(name)));
    let bare = |(message, suggestion): (String, Option<String>)| Diagnostic::option(message).suggesting(suggestion);
    Ok(RenderOptions { layout: layout.transpose().map_err(bare)?, style: style.transpose().map_err(bare)? })
}

impl Rendered {
    /// The same drawing, with `earlier` warnings first: those found before
    /// there was anything to draw.
    pub(crate) fn after(self, earlier: &[Diagnostic]) -> Rendered {
        Rendered { warnings: earlier.iter().cloned().chain(self.warnings).collect(), ..self }
    }
}

/// A drawing with a warning for each line, by index, that the router found no
/// clear way for. `what` names the line as the kind calls it.
pub(crate) fn drawn(svg: String, what: &str, unrouted: &[usize]) -> Rendered {
    let warning = |line: &usize| {
        let message = format!("no clear route for {what} {line}; drawing it directly");
        Diagnostic::warning(Code::NoClearRoute, None, message)
    };
    Rendered { svg, warnings: unrouted.iter().map(warning).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::{Position, Severity};

    #[test]
    fn a_document_knows_its_kind() {
        let sources = [
            "component A",
            "diagram package\npackage A",
            "diagram sequence\nparticipant A",
            "diagram state\nstate A",
            "diagram activity\nstart\nstop",
        ];
        for (source, kind) in sources.iter().zip(Kind::ALL) {
            assert_eq!(Document::parse(source).unwrap().kind(), kind);
            assert_eq!(Kind::named(kind.name()), Some(kind));
        }
    }

    #[test]
    fn a_line_without_a_clear_route_gives_a_warning() {
        let rendered = drawn("<svg/>".to_string(), "connector", &[0, 3]);
        let said: Vec<String> = rendered.warnings.iter().map(ToString::to_string).collect();
        assert_eq!(said, [0, 3].map(|line| format!("warning: no clear route for connector {line}; drawing it directly")));
        assert!(rendered.warnings.iter().all(|w| (w.severity, w.code.as_str(), w.start) == (Severity::Warning, "no-clear-route", None)));
        assert!(drawn(rendered.svg, "connector", &[]).warnings.is_empty());
    }

    #[test]
    fn an_error_gives_the_word_at_fault_and_the_likely_one() {
        let error = Document::parse("component Server\ncomponent B\nSevrer --> B").unwrap_err();
        assert_eq!((error.severity, error.code.as_str()), (Severity::Error, "unknown-name"));
        assert_eq!((error.start, error.end), (Some(Position { line: 3, column: 1 }), Some(Position { line: 3, column: 7 })));
        assert_eq!(error.suggestion.as_deref(), Some("Server"));
        assert_eq!(error.to_string(), "3:1: error: unknown element `Sevrer`; did you mean `Server`?");
    }

    #[test]
    fn typed_options_draw_like_named_ones() {
        let source = "diagram state\n[*] --> A\nA --> B";
        let typed = RenderOptions::default().with_layout(LayoutEngine::NetworkSimplex).with_style(Style::Plain);
        let named = crate::Options { layout: Some("network-simplex".into()), style: Some("plain".into()) };
        assert_eq!(named_options(&named), Ok(typed));
        let rendered = Document::parse(source).unwrap().render(&typed).unwrap();
        assert_eq!((Ok(rendered.svg), rendered.warnings), (crate::render_with(source, &named), vec![]));
    }

    /// With nothing to draw, the document is its margins and any title, in
    /// every kind that may be empty and every style.
    #[test]
    fn an_empty_diagram_is_a_small_valid_document() {
        let bare = ["", "diagram component", "diagram package", "diagram state"].map(String::from);
        let titled = ["component", "package", "state"].map(|kind| format!("diagram {kind} \"Nothing yet\""));
        for (source, has_title) in bare.iter().map(|s| (s, false)).chain(titled.iter().map(|s| (s, true))) {
            for style in Style::ALL {
                let svg = Document::parse(source).unwrap().render(&RenderOptions::default().with_style(style)).unwrap().svg;
                let (w, h) = crate::core::svg::frame(&svg).unwrap();
                assert!(!svg.contains("inf") && !svg.contains("NaN"), "{source} in {}: {svg}", style.name());
                assert_eq!((w > 48.0, h), if has_title { (true, 80.0) } else { (false, 48.0) }, "{source} in {}", style.name());
                assert_eq!(svg.contains("Nothing yet"), has_title, "{source} in {}", style.name());
            }
        }
    }

    #[test]
    fn a_hint_left_out_is_a_warning_at_its_place() {
        for (kind, element) in [("component", "component"), ("package", "package"), ("state", "state")] {
            let source = format!("diagram {kind}\ndirection right\n{element} A\n{element} B\nA left-of B\n  align B A");
            let rendered = Document::parse(&source).unwrap().render(&RenderOptions::default()).unwrap();
            let [warning] = &rendered.warnings[..] else { panic!("{kind}: {:?}", rendered.warnings) };
            assert_eq!((warning.severity, warning.code), (Severity::Warning, Code::ConflictingHint));
            assert_eq!(warning.to_string(), "6:11: warning: aligning `A` contradicts an earlier hint, so it is left out");
        }
    }

    /// XML 1.0 forbids most control characters, however they are written, so
    /// none may reach the drawing from a name, a label or a title.
    #[test]
    fn no_control_character_reaches_the_drawing() {
        let bad: String = (0..0x20).map(char::from).filter(|c| !c.is_whitespace()).chain(['\u{fffe}', '\u{ffff}']).collect();
        let sources = [
            format!("diagram component \"T{bad}\"\ncomponent \"A{bad}\" as a\ncomponent B\na --> B : go{bad}\nnote a: see{bad}"),
            format!("diagram package \"T{bad}\"\npackage \"A{bad}\" as a\npackage B\na ..> B"),
            format!("diagram state \"T{bad}\"\nstate \"A{bad}\" as a\na --> B : go{bad}\na --> a : again{bad}"),
            format!("diagram sequence \"T{bad}\"\nparticipant \"A{bad}\" as a\nparticipant B\na -> B : go{bad}"),
            format!("diagram activity \"T{bad}\"\nstart\naction \"A{bad}\"\nstop"),
        ];
        for source in &sources {
            for style in Style::ALL {
                let svg = Document::parse(source).unwrap().render(&RenderOptions::default().with_style(style)).unwrap().svg;
                let forbidden = |c: char| (c < ' ' && !"\t\n\r".contains(c)) || matches!(c, '\u{fffe}' | '\u{ffff}');
                assert!(!svg.contains(forbidden), "{source:?} in {}", style.name());
                assert!(svg.contains('\u{fffd}'), "{source:?} in {}", style.name());
            }
        }
    }

    #[test]
    fn a_byte_order_mark_is_not_part_of_the_source() {
        let source = "diagram state\nstate A";
        assert_eq!(crate::render(&format!("\u{feff}{source}")), crate::render(source));
    }
}
