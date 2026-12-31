// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! drumlin: text-to-SVG UML diagrams.
//!
//! [`render`] turns a source into an SVG document, and [`check`] says whether it
//! is valid. Their errors are text of the form `line:col: error: message`.
//!
//! [`Document`] gives the same with types: errors and warnings are
//! [`Diagnostic`]s with a code, a position and a suggestion, and options are
//! enums.
//!
//! ```
//! use drumlin::{Document, RenderOptions, Style};
//!
//! let document = Document::parse("component Client\ncomponent Server\nClient --> Server")?;
//! let drawing = document.render(&RenderOptions::default().with_style(Style::Plain))?;
//! assert!(drawing.svg.starts_with("<svg") && drawing.warnings.is_empty());
//!
//! let error = Document::parse("component Server\nSever --> Server").unwrap_err();
//! assert_eq!(error.suggestion.as_deref(), Some("Server"));
//! # Ok::<(), drumlin::Diagnostic>(())
//! ```

mod core;
mod diagnostic;
mod diagrams;
mod document;
mod syntax;

pub use crate::core::style::Style;
pub use diagnostic::{Code, Diagnostic, Position, Severity};
pub use diagrams::engine::LayoutEngine;
pub use document::{Document, Kind, RenderOptions, Rendered};

/// Choices made outside the diagram source, by name, as on the command line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// A layout engine by name, for component, package and state diagrams. It
    /// wins over a `layout` statement in the source. `None` keeps the source's
    /// engine, or the default.
    pub layout: Option<String>,
    /// A drawing style by name, for every kind. It wins over a `style`
    /// statement in the source. `None` keeps the source's style, or the
    /// default.
    pub style: Option<String>,
}

/// The typed form of options by name. An unknown engine or style name is an
/// error with no position.
impl TryFrom<&Options> for RenderOptions {
    type Error = Diagnostic;

    fn try_from(options: &Options) -> Result<RenderOptions, Diagnostic> {
        document::named_options(options)
    }
}

/// The layout engines, as (name, what it does), the default first.
pub fn layout_engines() -> Vec<(&'static str, &'static str)> {
    LayoutEngine::ALL.iter().map(|engine| (engine.name(), engine.about())).collect()
}

/// The drawing styles, as (name, what it looks like), the default first.
pub fn styles() -> Vec<(&'static str, &'static str)> {
    Style::ALL.iter().map(|style| (style.name(), style.about())).collect()
}

/// Checks the options on their own, before any source is read. An unknown
/// engine or style name gives `error: message`, with no position.
pub fn check_options(options: &Options) -> Result<(), String> {
    RenderOptions::try_from(options).map(|_| ()).map_err(|error| error.to_string())
}

/// Validates diagram source without laying it out.
pub fn check(source: &str) -> Result<(), String> {
    check_with(source, &Options::default())
}

/// Validates diagram source and options without laying it out.
pub fn check_with(source: &str, options: &Options) -> Result<(), String> {
    let checked = RenderOptions::try_from(options).and_then(|options| Document::parse(source)?.validate(&options));
    checked.map_err(|error| error.to_string())
}

/// Renders diagram source to a standalone SVG document.
pub fn render(source: &str) -> Result<String, String> {
    render_with(source, &Options::default())
}

/// Renders diagram source to a standalone SVG document, with options. Use
/// [`Document::render`] to get the warnings too.
pub fn render_with(source: &str, options: &Options) -> Result<String, String> {
    let rendered = RenderOptions::try_from(options).and_then(|options| Document::parse(source)?.render(&options));
    rendered.map(|rendered| rendered.svg).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(layout: &str) -> Options {
        Options { layout: Some(layout.to_string()), ..Options::default() }
    }

    const CHAIN: &str = "diagram state\n[*] --> A\nA --> B\nB --> [*]";

    #[test]
    fn the_default_engine_by_name_draws_the_same() {
        let plain = render(CHAIN).unwrap();
        assert_eq!(render_with(CHAIN, &with("longest-path")).unwrap(), plain);
        assert_eq!(render(&CHAIN.replace("diagram state", "diagram state\nlayout longest-path")).unwrap(), plain);
        assert_eq!(layout_engines()[0].0, "longest-path");
    }

    /// A chosen engine reaches the layered layout through each kind, and wins
    /// over the source's `layout` statement. The test-only flat ranking puts
    /// every element in one rank, so the drawing changes.
    #[test]
    fn a_chosen_engine_wins_over_the_statement() {
        let sources = ["diagram component\ncomponent A\ncomponent B\nA --> B", "diagram package\npackage A\npackage B\nA ..> B", CHAIN];
        for source in sources {
            let stated = Document::parse(&source.replacen('\n', "\nlayout longest-path\n", 1)).unwrap();
            let drawn = |options: RenderOptions| stated.render(&options).unwrap().svg;
            let plain = drawn(RenderOptions::default());
            assert_ne!(drawn(RenderOptions::default().with_layout(LayoutEngine::Flat)), plain, "{source}");
            assert_eq!(drawn(RenderOptions::default().with_layout(LayoutEngine::LongestPath)), plain, "{source}");
        }
    }

    /// Network simplex draws a chain that longest path already ranks
    /// optimally the same, and moves a node with one parent high up next to
    /// its children far below.
    #[test]
    fn network_simplex_moves_a_node_next_to_its_children() {
        assert_eq!(render_with(CHAIN, &with("network-simplex")).unwrap(), render(CHAIN).unwrap());
        let names = ["Web", "Gateway", "Cart", "Pricing", "Orders", "Billing", "Flags"].map(|name| format!("component {name}\n")).concat();
        let source = &format!("diagram component\ndirection down\n{names}Web --> Gateway\nGateway --> Cart\nCart --> Pricing\nPricing --> Orders\nPricing --> Billing\nWeb ..> Flags\nFlags ..> Orders\nFlags ..> Billing");
        let top = |svg: &str, name: &str| -> f64 {
            let at = svg.find(&format!(">{name}</text>")).unwrap();
            let y = svg[..at].rfind(" y=\"").unwrap() + 4;
            svg[y..].split('"').next().unwrap().parse().unwrap()
        };
        let (longest, simplex) = (render(source).unwrap(), render_with(source, &with("network-simplex")).unwrap());
        assert_eq!(top(&longest, "Flags"), top(&longest, "Gateway"), "longest path ranks Flags under Web");
        assert_eq!(top(&simplex, "Flags"), top(&simplex, "Pricing"), "network simplex ranks Flags over its targets");
        assert_eq!(layout_engines()[1].0, "network-simplex");
    }

    #[test]
    fn an_unknown_engine_option_is_rejected_before_the_source() {
        let expected = Err("error: unknown layout engine `dot`; the engines are `longest-path`, `network-simplex`".to_string());
        assert_eq!(check_options(&with("dot")), expected);
        assert_eq!(render_with(CHAIN, &with("dot")), expected.clone().map(|()| String::new()));
        assert_eq!(check_with("diagram timing", &with("dot")), expected);
        assert_eq!(check_options(&Options::default()), Ok(()));
    }

    fn styled(style: &str) -> Options {
        Options { style: Some(style.to_string()), ..Options::default() }
    }

    /// Every kind takes a style, by statement or by option, and the option
    /// wins. `pens` is the default; `plain` draws differently.
    #[test]
    fn a_chosen_style_wins_over_the_statement_in_every_kind() {
        let sources = [
            "diagram component\ncomponent A\ncomponent B\nA --> B",
            "diagram package\npackage A\npackage B\nA ..> B",
            CHAIN,
            "diagram sequence\nparticipant A\nparticipant B\nA -> B : go",
            "diagram activity\nstart\naction \"Go\"\nstop",
        ];
        for source in sources {
            let stated = |style: &str| source.replacen('\n', &format!("\nstyle {style}\n"), 1);
            let (pens, plain) = (render(source).unwrap(), render_with(source, &styled("plain")).unwrap());
            assert_ne!(pens, plain, "{source}");
            assert!(pens.contains("#22201c") && !plain.contains("#22201c") && !plain.contains("#5c574f"), "{source}");
            assert_eq!(render_with(source, &styled("pens")).unwrap(), pens);
            assert_eq!(render(&stated("plain")).unwrap(), plain);
            assert_eq!(render_with(&stated("plain"), &styled("pens")).unwrap(), pens);
            assert_eq!(render_with(&stated("pens"), &styled("plain")).unwrap(), plain);
        }
        assert_eq!(styles()[0].0, "pens");
    }

    /// `lettering` draws every piece of text as pen strokes, in every kind,
    /// by statement or by option, and lays the drawing out for its own widths.
    #[test]
    fn lettering_strokes_the_text_of_every_kind() {
        let sources = [
            "diagram component \"T\"\ncomponent Alpha\ncomponent B\nAlpha --> B : go",
            "diagram package\npackage Alpha\npackage B\nAlpha ..> B",
            "diagram state\n[*] --> Alpha\nAlpha --> [*]",
            "diagram sequence\nparticipant Alpha\nparticipant B\nAlpha -> B : go",
            "diagram activity\nstart\naction \"Alpha\"\nstop",
        ];
        for source in sources {
            let lettered = render_with(source, &styled("lettering")).unwrap();
            assert!(
                lettered.matches("<text").count() == lettered.matches("<g class=\"lt\"").count(),
                "only the invisible words of each run: {lettered}"
            );
            assert!(
                lettered.contains("class=\"drumlin lettering\"")
                    && lettered.contains("<defs>")
                    && lettered.contains("aria-label=\"Alpha\""),
                "{lettered}"
            );
            assert!(lettered.contains("<use href=\"#dl-n41\"/>"), "names in capitals: {lettered}");
            let stated = source.replacen('\n', "\nstyle lettering\n", 1);
            assert_eq!(render(&stated).unwrap(), lettered);
            assert_eq!(
                render_with(&stated, &styled("pens")).unwrap(),
                render(source).unwrap(),
                "the option wins, and the face does not leak"
            );
        }
        assert_eq!(styles()[2].0, "lettering");
    }

    #[test]
    fn an_unknown_style_option_is_rejected_before_the_source() {
        let expected = Err("error: unknown style `sketch`; the styles are `pens`, `plain`, `lettering`".to_string());
        assert_eq!(check_options(&styled("sketch")), expected);
        assert_eq!(check_with(CHAIN, &styled("sketch")), expected);
        assert_eq!(
            render_with("diagram sequence\nparticipant A", &styled("plan")),
            Err("error: unknown style `plan`; did you mean `plain`?".to_string())
        );
        assert_eq!(check_with(CHAIN, &styled("plain")), Ok(()));
    }

    #[test]
    fn sequence_and_activity_take_no_engine() {
        let sequence = "diagram sequence\nparticipant A";
        let message = "1:1: error: sequence diagrams have their own layout; layout engines apply to component, package and state diagrams";
        assert_eq!(check_with(sequence, &with("longest-path")), Err(message.to_string()));
        assert_eq!(render_with(sequence, &with("longest-path")), Err(message.to_string()));
        assert!(render_with(sequence, &Options::default()).is_ok());
        let activity = "\n  diagram activity\nstart\nstop";
        assert_eq!(
            check_with(activity, &with("longest-path")),
            Err("2:3: error: activity diagrams have their own layout; layout engines apply to component, package and state diagrams"
                .to_string())
        );
        // A source error comes first: it is what the file needs fixed.
        assert_eq!(check_with("diagram activity", &with("longest-path")), check("diagram activity"));
    }
}
