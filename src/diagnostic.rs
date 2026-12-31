// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! What drumlin has to say about a source: errors and warnings, as data. As
//! text, a diagnostic is `line:col: error: message`.

use std::fmt;

/// How serious a diagnostic is. An error means that there is no drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Severity {
    Error,
    Warning,
}

/// What kind of problem a diagnostic reports, for programs. The message is for
/// people and may be reworded; a code keeps its meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Code {
    /// The text does not follow the grammar.
    Syntax,
    /// A statement uses a name that nothing declares.
    UnknownName,
    /// A name is declared twice, or refers to more than one element.
    DuplicateName,
    /// The diagram kind does not exist, or its header is out of place.
    UnknownKind,
    /// The layout engine or style does not exist, or does not apply.
    UnknownOption,
    /// The statements can be read, but UML gives the diagram they describe no
    /// meaning.
    Notation,
    /// The source goes past a limit, such as how deep blocks may nest.
    Limit,
    /// A layout hint contradicts the ones before it and is left out.
    ConflictingHint,
    /// No clear way was found for a line, so it is drawn straight across.
    NoClearRoute,
}

impl Code {
    /// The code as text, such as `unknown-name`.
    pub fn as_str(self) -> &'static str {
        match self {
            Code::Syntax => "syntax",
            Code::UnknownName => "unknown-name",
            Code::DuplicateName => "duplicate-name",
            Code::UnknownKind => "unknown-kind",
            Code::UnknownOption => "unknown-option",
            Code::Notation => "notation",
            Code::Limit => "limit",
            Code::ConflictingHint => "conflicting-hint",
            Code::NoClearRoute => "no-clear-route",
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A place in the source. Lines and columns count from 1, and columns count
/// characters, not bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// An error or a warning about a source or the options it is drawn with.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: Code,
    /// Where the problem starts, or `None` when it is not in the source, as
    /// for an unknown engine in the options.
    pub start: Option<Position>,
    /// Where the text at fault ends (the position after its last character),
    /// when the problem is one word or symbol.
    pub end: Option<Position>,
    /// What is wrong, in one line, with any suggestion.
    pub message: String,
    /// What the text from `start` to `end` was probably meant to be.
    pub suggestion: Option<String>,
}

impl Diagnostic {
    /// An error somewhere in the source.
    pub(crate) fn error(code: Code, at: impl Into<Span>, message: impl Into<String>) -> Diagnostic {
        let Span { start, end } = at.into();
        Diagnostic { severity: Severity::Error, code, start: Some(start), end, message: message.into(), suggestion: None }
    }

    /// An error in the options, which have no position.
    pub(crate) fn option(message: impl Into<String>) -> Diagnostic {
        let code = Code::UnknownOption;
        Diagnostic { severity: Severity::Error, code, start: None, end: None, message: message.into(), suggestion: None }
    }

    pub(crate) fn warning(code: Code, at: Option<Span>, message: impl Into<String>) -> Diagnostic {
        let (start, end) = (at.map(|span| span.start), at.and_then(|span| span.end));
        Diagnostic { severity: Severity::Warning, code, start, end, message: message.into(), suggestion: None }
    }

    pub(crate) fn suggesting(self, suggestion: Option<String>) -> Diagnostic {
        Diagnostic { suggestion, ..self }
    }
}

/// `line:col: error: message`, or `error: message` without a position.
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(Position { line, column }) = self.start {
            write!(f, "{line}:{column}: ")?;
        }
        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{severity}: {}", self.message)
    }
}

impl std::error::Error for Diagnostic {}

/// A piece of a source line. The end is known when it is one token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub start: Position,
    pub end: Option<Position>,
}

/// The place at a line and column.
impl From<(usize, usize)> for Span {
    fn from((line, column): (usize, usize)) -> Span {
        Span { start: Position { line, column }, end: None }
    }
}
