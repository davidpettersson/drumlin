// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Shared lexing, tokens, error formatting and did-you-mean suggestions.
//!
//! Lexing is lazy, line by line, so of the errors in single statements the
//! first in the source is reported. What needs the whole source, such as an
//! unknown name in a box-and-line diagram, is checked once every statement reads
//! well: a statement at fault might have declared the name.
//!
//! `statement` holds the statement helpers every grammar shares.

use crate::diagnostic::{Code, Diagnostic, Position, Span};
use crate::Kind;

mod statement;

pub use statement::{declared_name, expect_name, header_title, keyword, reject_rest, Stmts};

#[derive(Clone, Debug, PartialEq)]
pub enum T {
    Ident(String),
    Str(String),
    Stereo(String),
    Arrow(String),
    Sym(char),
    /// The rest of a line after `:`, without a comment. `label_text` gives what is drawn.
    Label(String),
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub t: T,
    pub line: usize,
    pub col: usize,
    /// The column after its last character.
    pub end: usize,
}

impl From<&Tok> for Span {
    fn from(tok: &Tok) -> Span {
        let at = |column: usize| Position { line: tok.line, column };
        Span { start: at(tok.col), end: Some(at(tok.end)) }
    }
}

pub type Res<X> = Result<X, Diagnostic>;

/// What a diagram kind's grammar treats as arrows and single-character symbols.
/// List longer arrows before their prefixes.
pub struct Lexicon {
    pub arrows: &'static [&'static str],
    pub symbols: &'static str,
}

/// A plain syntax error. Other problems name their `Code` with `Diagnostic::error`.
pub fn err<X>(at: impl Into<Span>, message: impl Into<String>) -> Res<X> {
    Err(Diagnostic::error(Code::Syntax, at, message))
}

/// An error for statements that read well but describe nothing UML has a
/// meaning for.
pub fn no_meaning<X>(at: impl Into<Span>, message: impl Into<String>) -> Res<X> {
    Err(Diagnostic::error(Code::Notation, at, message))
}

/// The kind a header names.
pub fn kind(header: &Header) -> Res<Kind> {
    Kind::named(&header.kind).ok_or_else(|| unsupported_kind((header.line, header.col), &header.kind))
}

fn unsupported_kind(at: impl Into<Span>, kind: &str) -> Diagnostic {
    let kinds = Kind::ALL.map(|kind| format!("`{}`", kind.name())).join(", ");
    Diagnostic::error(Code::UnknownKind, at, format!("diagram kind `{kind}` is not implemented; this prototype supports {kinds}"))
}

/// The error for a `diagram <kind>` line that is not the file's first statement.
pub fn misplaced_kind(at: &Tok, kind: &str) -> Diagnostic {
    match Kind::named(kind) {
        Some(_) => Diagnostic::error(Code::UnknownKind, at, "the `diagram` header must be the first statement"),
        None => unsupported_kind(at, kind),
    }
}

/// The error for a name that already stands for something else.
pub fn declared_twice(at: &Tok, name: &str) -> Diagnostic {
    Diagnostic::error(Code::DuplicateName, at, format!("`{name}` is already declared"))
}

/// How deep blocks may nest. Drawings stay readable far below this; the limit
/// keeps a broken or hostile source from exhausting the stack.
pub const MAX_DEPTH: usize = 64;

/// The error for the block that `at` opens, when `depth` blocks are open already.
pub fn check_depth(depth: usize, at: &Tok) -> Res<()> {
    if depth < MAX_DEPTH {
        return Ok(());
    }
    Err(Diagnostic::error(Code::Limit, at, format!("blocks may nest at most {MAX_DEPTH} deep")))
}

/// Whether a comment starts at `chars[i]`: a `#` or `//`. In a label it must
/// stand apart, with whitespace on both sides, so `issue #4` and `http://x`
/// survive.
pub fn is_comment(chars: &[char], i: usize, in_label: bool) -> bool {
    let marker = match (chars[i], chars.get(i + 1)) {
        ('#', _) => 1,
        ('/', Some('/')) => 2,
        _ => return false,
    };
    let apart_before = i == 0 || chars[i - 1].is_whitespace();
    let apart_after = chars.get(i + marker).is_none_or(|c| c.is_whitespace());
    !in_label || (apart_before && apart_after)
}

/// Where the label at the front of `chars` ends: at a comment outside quotes,
/// or with the line.
pub fn label_end(chars: &[char]) -> usize {
    let mut quoted = false;
    for (i, &c) in chars.iter().enumerate() {
        quoted ^= c == '"';
        if !quoted && is_comment(chars, i, true) {
            return i;
        }
    }
    chars.len()
}

/// What stands between the quotes of a label that is quoted as a whole. The
/// quotes keep text that would otherwise be structure, and are not drawn.
pub fn quoted(label: &str) -> Option<&str> {
    label.strip_prefix('"')?.strip_suffix('"').filter(|inner| !inner.contains('"'))
}

/// A label's text as drawn: without the quotes around the whole of it.
pub fn label_text(label: &str) -> &str {
    quoted(label).unwrap_or(label)
}

/// Splits one source line into tokens.
pub fn tokenize(text: &str, line: usize, lexicon: &Lexicon) -> Res<Vec<Tok>> {
    let mut toks = Vec::new();
    tokenize_into(&mut toks, text, line, lexicon)?;
    Ok(toks)
}

/// Adds the tokens of one source line to `out`, up to the first that cannot be
/// read.
fn tokenize_into(out: &mut Vec<Tok>, text: &str, line: usize, lexicon: &Lexicon) -> Res<()> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let col = i + 1;
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if is_comment(&chars, i, false) {
            break;
        } else if c == '"' {
            let start = i + 1;
            let Some(end) = chars[start..].iter().position(|&x| x == '"') else {
                return err((line, col), "unterminated string");
            };
            i = start + end + 1;
            out.push(Tok { t: T::Str(chars[start..start + end].iter().collect()), line, col, end: i + 1 });
        } else if c == ':' {
            let end = i + 1 + label_end(&chars[i + 1..]);
            let label: String = chars[i + 1..end].iter().collect();
            out.push(Tok { t: T::Label(label.trim().to_string()), line, col, end: end + 1 });
            break;
        } else if c == '<' && next == Some('<') {
            let Some(length) = chars[i + 2..].windows(2).position(|pair| pair == ['>', '>']) else {
                return err((line, col), "unterminated `<<`");
            };
            let inner: String = chars[i + 2..i + 2 + length].iter().collect();
            i += length + 4;
            out.push(Tok { t: T::Stereo(inner.trim().to_string()), line, col, end: i + 1 });
        } else if let Some(arrow) = lexicon.arrows.iter().find(|a| chars[i..].starts_with(&a.chars().collect::<Vec<_>>())) {
            i += arrow.len();
            out.push(Tok { t: T::Arrow(arrow.to_string()), line, col, end: i + 1 });
        } else if c.is_alphanumeric() || c == '_' {
            let end = ident_end(&chars, i);
            out.push(Tok { t: T::Ident(chars[i..end].iter().collect()), line, col, end: end + 1 });
            i = end;
        } else if lexicon.symbols.contains(c) {
            i += 1;
            out.push(Tok { t: T::Sym(c), line, col, end: i + 1 });
        } else {
            return err((line, col), format!("unexpected character `{c}`"));
        }
    }
    Ok(())
}

/// Identifiers may contain `-` and `.` when an identifier character follows.
fn ident_end(chars: &[char], start: usize) -> usize {
    let joins = |x: char, after: char| (x == '-' || x == '.') && (after.is_alphanumeric() || after == '_');
    (start..chars.len())
        .find(|&i| {
            let x = chars[i];
            let after = chars.get(i + 1).copied().unwrap_or(' ');
            !(x.is_alphanumeric() || x == '_' || joins(x, after))
        })
        .unwrap_or(chars.len())
}

/// Cuts a line's tokens into statements: `{` ends one, `}` stands alone.
pub fn split_statements(toks: Vec<Tok>) -> Vec<Vec<Tok>> {
    let mut statements = Vec::new();
    let mut piece: Vec<Tok> = Vec::new();
    for tok in toks {
        match tok.t {
            T::Sym('{') => {
                piece.push(tok);
                statements.push(std::mem::take(&mut piece));
            }
            T::Sym('}') => {
                if !piece.is_empty() {
                    statements.push(std::mem::take(&mut piece));
                }
                statements.push(vec![tok]);
            }
            T::Sym(';') if !piece.is_empty() => statements.push(std::mem::take(&mut piece)),
            T::Sym(';') => {}
            _ => piece.push(tok),
        }
    }
    if !piece.is_empty() {
        statements.push(piece);
    }
    statements
}

/// The statements of a source file, lazily and in order.
pub fn statements<'a>(source: &'a str, lexicon: &'a Lexicon) -> impl Iterator<Item = Res<Vec<Tok>>> + 'a {
    source.lines().enumerate().flat_map(move |(index, text)| match tokenize(text, index + 1, lexicon) {
        Ok(toks) => split_statements(toks).into_iter().map(Ok).collect::<Vec<_>>(),
        Err(message) => vec![Err(message)],
    })
}

pub struct Header {
    pub kind: String,
    pub line: usize,
    pub col: usize,
}

/// Finds a `diagram <kind>` header on the first line that has tokens. Returns
/// `None` when that line starts with anything else, so the default grammar
/// reports the problem. The rest of the line may hold statements in the
/// kind's own symbols, which cannot be read here.
pub fn header(source: &str) -> Option<Header> {
    const HEADER: Lexicon = Lexicon { arrows: &[], symbols: "{},;" };
    for (index, text) in source.lines().enumerate() {
        let mut toks = Vec::new();
        let read = tokenize_into(&mut toks, text, index + 1, &HEADER);
        if toks.is_empty() && read.is_ok() {
            continue;
        }
        return match toks.as_slice() {
            [Tok { t: T::Ident(word), line, col, .. }, kind, ..] if word == "diagram" => {
                name_of(kind).map(|kind| Header { kind, line: *line, col: *col })
            }
            _ => None,
        };
    }
    None
}

/// What may follow the name in a declaration.
#[derive(Default)]
pub struct DeclOptions {
    pub alias: Option<String>,
    pub stereotype: Option<String>,
    pub opens: bool,
}

/// Reads `as alias` and `<<stereotype>>`, each at most once, and a trailing `{`.
pub fn decl_options(mut rest: &[Tok], mut options: DeclOptions) -> Res<DeclOptions> {
    while let [tok, tail @ ..] = rest {
        rest = tail;
        match &tok.t {
            T::Ident(word) if word == "as" && options.alias.is_none() => {
                let Some(alias) = tail.first().and_then(name_of) else {
                    return err(tok, "expected an alias after `as`");
                };
                options.alias = Some(alias);
                rest = &tail[1..];
            }
            T::Stereo(text) if options.stereotype.is_none() => options.stereotype = Some(text.clone()),
            T::Sym('{') if tail.is_empty() => options.opens = true,
            _ => return err(tok, format!("unexpected {}", describe(tok))),
        }
    }
    Ok(options)
}

pub fn name_of(tok: &Tok) -> Option<String> {
    match &tok.t {
        T::Ident(s) | T::Str(s) => Some(s.clone()),
        _ => None,
    }
}

pub fn describe(tok: &Tok) -> String {
    match &tok.t {
        T::Ident(s) => format!("`{s}`"),
        T::Str(s) => format!("\"{s}\""),
        T::Stereo(s) => format!("<<{s}>>"),
        T::Arrow(s) => format!("`{s}`"),
        T::Sym(c) => format!("`{c}`"),
        T::Label(_) => "label".to_string(),
    }
}

/// Writes the `<<keyword>>` forms in a label with guillemets (UML 2.5.1, 7.2.4 and Annex C).
pub fn guillemets(label: &str) -> String {
    label.replace("<<", "\u{ab}").replace(">>", "\u{bb}")
}

/// Levenshtein distance. Only called on identifiers, so its cost is small.
pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let last = a.iter().fold((0..=b.len()).collect::<Vec<usize>>(), |row, &ca| {
        b.iter().enumerate().fold(vec![row[0] + 1], |mut next, (j, &cb)| {
            let value = (row[j + 1] + 1).min(next[j] + 1).min(row[j] + usize::from(ca != cb));
            next.push(value);
            next
        })
    });
    last[b.len()]
}

/// The candidate nearest to an unknown name, if one is near enough to suggest.
pub fn nearest<S: AsRef<str>>(candidates: impl Iterator<Item = S>, name: &str) -> Option<String> {
    nearest_within(2 + name.len() / 4, candidates, name)
}

/// The candidate nearest to `name`, if it is at most `limit` edits away.
pub fn nearest_within<S: AsRef<str>>(limit: usize, candidates: impl Iterator<Item = S>, name: &str) -> Option<String> {
    let (away, best) = candidates.map(|candidate| (distance(candidate.as_ref(), name), candidate)).min_by_key(|&(away, _)| away)?;
    (away <= limit).then(|| best.as_ref().to_string())
}

/// The `; did you mean ...?` suffix of a suggestion, or an empty string.
pub fn did_you_mean(near: &Option<String>) -> String {
    near.as_ref().map_or(String::new(), |best| format!("; did you mean `{best}`?"))
}

/// The text of an error, to compare in tests.
#[cfg(test)]
pub fn said<X>(result: Res<X>) -> Result<X, String> {
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(line: &str) -> String {
        match tokenize(line, 1, &Lexicon { arrows: &["-->"], symbols: "{}" }).unwrap().pop() {
            Some(Tok { t: T::Label(text), .. }) => text,
            other => panic!("no label: {other:?}"),
        }
    }

    #[test]
    fn a_comment_ends_a_label_only_when_it_stands_apart() {
        assert_eq!(label("A --> B : go // why"), "go");
        assert_eq!(label("A --> B : go # why"), "go");
        assert_eq!(label("A --> B : go //"), "go");
        assert_eq!(label("A --> B : issue #4 at http://x a//b"), "issue #4 at http://x a//b");
        assert_eq!(label("A --> B : // why"), "");
    }

    #[test]
    fn quotes_keep_a_comment_marker_in_a_label() {
        assert_eq!(label("A --> B : \"go // there\" # why"), "\"go // there\"");
        assert_eq!(label("A --> B : say \"a # b\" twice // why"), "say \"a # b\" twice");
        assert_eq!(label_text("\"go // there\""), "go // there");
        assert_eq!(label_text("say \"hi\""), "say \"hi\"");
        assert_eq!(label_text("\"a\" or \"b\""), "\"a\" or \"b\"");
        assert_eq!(label_text("\""), "\"");
    }

    #[test]
    fn outside_a_label_a_comment_may_touch_the_words() {
        let toks = tokenize("A --> B//why", 1, &Lexicon { arrows: &["-->"], symbols: "{}" }).unwrap();
        assert_eq!(toks.len(), 3);
    }

    #[test]
    fn statements_of_any_kind_may_follow_the_header_on_its_line() {
        let kind = |source: &str| header(source).map(|header| header.kind);
        assert_eq!(kind("\n# c\ndiagram state; A --> B"), Some("state".to_string()));
        assert_eq!(kind("diagram package @"), Some("package".to_string()));
        assert_eq!(kind("component diagram"), None);
        assert_eq!(kind("@\ndiagram state"), None);
    }

    #[test]
    fn a_declaration_takes_one_alias_and_one_stereotype() {
        let read =
            |text: &str| said(decl_options(&tokenize(text, 1, &Lexicon { arrows: &[], symbols: "{}" }).unwrap(), DeclOptions::default()));
        for good in ["as a <<s>> {", "<<s>> as a {"] {
            let options = read(good).unwrap();
            assert_eq!((options.alias.as_deref(), options.stereotype.as_deref(), options.opens), (Some("a"), Some("s"), true));
        }
        let error = |text: &str| read(text).map(drop).unwrap_err();
        assert_eq!(error("as a as b"), "1:6: error: unexpected `as`");
        assert_eq!(error("as a <<s>> as b"), "1:12: error: unexpected `as`");
        assert_eq!(error("<<s>> <<t>>"), "1:7: error: unexpected <<t>>");
        assert_eq!(error("<<s>> as a <<t>> {"), "1:12: error: unexpected <<t>>");
        assert_eq!(error(&"<<s>> ".repeat(32_000)), "1:7: error: unexpected <<s>>");
    }

    #[test]
    fn a_token_knows_where_it_ends() {
        let toks = tokenize("\"A b\" --> C : go # x", 1, &Lexicon { arrows: &["-->"], symbols: "{}" }).unwrap();
        assert_eq!(toks.iter().map(|tok| (tok.col, tok.end)).collect::<Vec<_>>(), [(1, 6), (7, 10), (11, 12), (13, 18)]);
    }
}
