// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Layout engines for the kinds that use the layered layout: component, package
//! and state. An engine stands for a set of method choices (`layered::Strategy`)
//! handed to `core::layered`. Each kind's layout adapter reads the engine from
//! its diagram (`Diagram::engine`) and builds its graph with that strategy, so
//! alignment, growth, routing and rendering are the same for every engine.
//!
//! A diagram picks an engine with a `layout <name>` statement. A caller may
//! choose one instead (`drumlin render --layout <name>`), which wins over the
//! statement. Sequence and activity diagrams have their own layouts and accept
//! neither.

use super::box_grammar::is_placement;
use crate::core::layered::{Ranking, Strategy};
use crate::diagnostic::{Code, Diagnostic, Span};
use crate::syntax::{did_you_mean, name_of, nearest, reject_rest, Res, Tok, T};

/// A layout engine, for component, package and state diagrams. Adding one is
/// adding a variant, an entry in `ALL` and its answers in each method.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LayoutEngine {
    /// Ranks by the longest path to each element.
    #[default]
    LongestPath,
    /// Ranks that keep the lines as short as possible in total.
    NetworkSimplex,
    /// Everything in one rank, to test that a choice reaches the layout.
    #[cfg(test)]
    Flat,
}

impl LayoutEngine {
    /// Every engine, the default first.
    pub const ALL: [LayoutEngine; 2] = [LayoutEngine::LongestPath, LayoutEngine::NetworkSimplex];

    /// The name in the `layout` statement and the `--layout` option.
    pub fn name(self) -> &'static str {
        match self {
            LayoutEngine::LongestPath => "longest-path",
            LayoutEngine::NetworkSimplex => "network-simplex",
            #[cfg(test)]
            LayoutEngine::Flat => "flat",
        }
    }

    /// One line on what the engine does.
    pub fn about(self) -> &'static str {
        match self {
            LayoutEngine::LongestPath => "longest-path ranks, median ordering and placement, columns and notes last",
            LayoutEngine::NetworkSimplex => "ranks that minimise total edge length (network simplex), then as longest-path",
            #[cfg(test)]
            LayoutEngine::Flat => "test only",
        }
    }

    /// The engine called `name`.
    pub fn named(name: &str) -> Option<LayoutEngine> {
        LayoutEngine::ALL.into_iter().find(|engine| engine.name() == name)
    }

    /// The `core::layered` methods the engine stands for.
    pub(crate) fn strategy(self) -> Strategy {
        let ranking = match self {
            LayoutEngine::LongestPath => Ranking::LongestPath,
            LayoutEngine::NetworkSimplex => Ranking::NetworkSimplex,
            #[cfg(test)]
            LayoutEngine::Flat => Ranking::Flat,
        };
        Strategy { ranking }
    }
}

/// The engine names, quoted and comma-separated.
fn name_list() -> String {
    LayoutEngine::ALL.map(|engine| format!("`{}`", engine.name())).join(", ")
}

/// The message for a name that is no engine, and the near name it suggests.
/// With none near, the message lists every name.
pub fn unknown(name: &str) -> (String, Option<String>) {
    let near = nearest(LayoutEngine::ALL.iter().map(|engine| engine.name()), name);
    let rest = if near.is_none() { format!("; the engines are {}", name_list()) } else { did_you_mean(&near) };
    (format!("unknown layout engine `{name}`{rest}"), near)
}

/// True when a statement is `layout <name>`, rather than a relation, hint or
/// message whose first element happens to be called `layout`.
pub(super) fn is_statement(toks: &[Tok]) -> bool {
    is_setting(toks, "layout")
}

/// True when a statement is `<setting> <name>`: the word, then nothing, a
/// string or a name that is not a placement keyword.
pub(super) fn is_setting(toks: &[Tok], setting: &str) -> bool {
    let named = matches!(toks.first(), Some(Tok { t: T::Ident(word), .. }) if word == setting);
    named
        && match toks.get(1).map(|tok| &tok.t) {
            None | Some(T::Str(_)) => true,
            Some(T::Ident(word)) => !is_placement(word),
            Some(_) => false,
        }
}

/// The engine a `layout <name>` statement names.
pub(super) fn statement(toks: &[Tok]) -> Res<LayoutEngine> {
    let Some(name_tok) = toks.get(1) else {
        let message = format!("expected `layout <engine>`; the engines are {}", name_list());
        return Err(Diagnostic::error(Code::Syntax, &toks[0], message));
    };
    let name = name_of(name_tok).unwrap_or_default();
    let Some(engine) = LayoutEngine::named(&name) else {
        let (message, near) = unknown(&name);
        return Err(Diagnostic::error(Code::UnknownOption, name_tok, message).suggesting(near));
    };
    reject_rest(&toks[2..])?;
    Ok(engine)
}

/// The error for a layout engine chosen for a diagram of `kind`, which has its
/// own layout, at the `layout` statement or the `diagram` header.
pub fn not_layered<X>(kind: &str, at: impl Into<Span>) -> Res<X> {
    let message = format!("{kind} diagrams have their own layout; layout engines apply to component, package and state diagrams");
    Err(Diagnostic::error(Code::UnknownOption, at, message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{said, tokenize, Lexicon};

    fn toks(text: &str) -> Vec<Tok> {
        tokenize(text, 1, &Lexicon { arrows: &["-->"], symbols: "{}," }).unwrap()
    }

    #[test]
    fn engines_are_found_by_name_and_the_default_comes_first() {
        assert_eq!(LayoutEngine::ALL[0], LayoutEngine::default());
        assert_eq!(LayoutEngine::default().strategy(), Strategy::default());
        assert_eq!(LayoutEngine::named("simplex"), None);
        for engine in LayoutEngine::ALL {
            assert_eq!(LayoutEngine::named(engine.name()), Some(engine));
        }
    }

    #[test]
    fn an_unknown_name_suggests_a_near_one_or_lists_them_all() {
        assert_eq!(unknown("longest-pth").0, "unknown layout engine `longest-pth`; did you mean `longest-path`?");
        assert_eq!(unknown("dot").0, "unknown layout engine `dot`; the engines are `longest-path`, `network-simplex`");
    }

    #[test]
    fn the_statement_names_an_engine() {
        assert_eq!(said(statement(&toks("layout longest-path"))), Ok(LayoutEngine::LongestPath));
        assert_eq!(said(statement(&toks("layout \"longest-path\""))), Ok(LayoutEngine::LongestPath));
        assert_eq!(
            said(statement(&toks("layout dot"))),
            Err("1:8: error: unknown layout engine `dot`; the engines are `longest-path`, `network-simplex`".to_string())
        );
        assert_eq!(
            said(statement(&toks("layout"))),
            Err("1:1: error: expected `layout <engine>`; the engines are `longest-path`, `network-simplex`".to_string())
        );
        assert_eq!(said(statement(&toks("layout longest-path now"))), Err("1:21: error: unexpected `now`".to_string()));
    }

    #[test]
    fn an_element_called_layout_is_not_the_statement() {
        assert!(is_statement(&toks("layout longest-path")));
        assert!(is_statement(&toks("layout")));
        assert!(!is_statement(&toks("layout --> parser")));
        assert!(!is_statement(&toks("layout left-of parser")));
        assert!(!is_statement(&toks("direction down")));
    }
}
