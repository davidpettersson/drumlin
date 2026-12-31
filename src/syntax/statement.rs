// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Statement helpers every grammar shares: the first keyword, the `diagram`
//! header line, a declared name, and rejecting what is left over. They take a
//! statement's tokens and return plain data, so each parser stores the result.

use super::{describe, err, name_of, Res, Tok, T};

/// The statements still to read, for a parser that walks blocks by recursive descent.
pub type Stmts<'a> = &'a [Res<Vec<Tok>>];

/// The identifier a statement starts with, or `""` when it starts with anything else.
pub fn keyword(toks: &[Tok]) -> &str {
    match toks.first() {
        Some(Tok { t: T::Ident(word), .. }) => word,
        _ => "",
    }
}

/// An error at the first of `rest`, if there is one.
pub fn reject_rest(rest: &[Tok]) -> Res<()> {
    match rest.first() {
        None => Ok(()),
        Some(tok) => err(tok, format!("unexpected {}", describe(tok))),
    }
}

/// The `diagram` header of a file, once its statement is read.
#[derive(Default)]
pub struct Heading {
    pub title: Option<String>,
    read: bool,
}

impl Heading {
    /// Reads a `diagram` statement in a file of `kind`. A second one is
    /// misplaced, since the header must come first.
    pub fn read(&mut self, toks: &[Tok], kind: &str) -> Res<()> {
        let title = header_title(toks, kind)?;
        if self.read {
            return Err(super::misplaced_kind(&toks[0], kind));
        }
        *self = Heading { title, read: true };
        Ok(())
    }
}

/// The title of a `diagram <kind> ["Title"]` statement in a file of `kind`.
/// Another kind's header here is misplaced, since the header must come first.
fn header_title(toks: &[Tok], kind: &str) -> Res<Option<String>> {
    let head = &toks[0];
    match toks.get(1).and_then(name_of).as_deref() {
        Some(word) if word == kind => {
            let title = toks.get(2).and_then(name_of);
            reject_rest(&toks[if title.is_some() { 3 } else { 2 }..])?;
            Ok(title)
        }
        Some(other) => Err(super::misplaced_kind(head, other)),
        None => err(head, "expected a diagram kind"),
    }
}

/// The name after a declaring keyword, with its token.
pub fn declared_name(toks: &[Tok]) -> Res<(&Tok, String)> {
    let head = &toks[0];
    let Some(name_tok) = toks.get(1) else {
        return err(head, "expected a name after the keyword");
    };
    Ok((name_tok, expect_name(name_tok)?))
}

/// The name a token stands for, where only a name makes sense.
pub fn expect_name(tok: &Tok) -> Res<String> {
    match name_of(tok) {
        Some(name) => Ok(name),
        None => err(tok, format!("expected a name, found {}", describe(tok))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{said, tokenize, Lexicon};

    fn toks(text: &str) -> Vec<Tok> {
        tokenize(text, 1, &Lexicon { arrows: &["-->"], symbols: "{}," }).unwrap()
    }

    #[test]
    fn the_keyword_is_a_leading_identifier() {
        assert_eq!(keyword(&toks("state A")), "state");
        assert_eq!(keyword(&toks("\"A\" --> B")), "");
        assert_eq!(keyword(&toks("}")), "");
        assert_eq!(keyword(&[]), "");
    }

    #[test]
    fn leftover_tokens_are_rejected_at_the_first() {
        assert_eq!(said(reject_rest(&[])), Ok(()));
        assert_eq!(said(reject_rest(&toks("stop now {")[1..])), Err("1:6: error: unexpected `now`".to_string()));
    }

    #[test]
    fn a_header_gives_its_title_or_names_the_problem() {
        assert_eq!(said(header_title(&toks("diagram state \"Door\""), "state")), Ok(Some("Door".to_string())));
        assert_eq!(said(header_title(&toks("diagram state"), "state")), Ok(None));
        assert_eq!(
            said(header_title(&toks("diagram state \"Door\" state A"), "state")),
            Err("1:22: error: unexpected `state`".to_string())
        );
        assert_eq!(said(header_title(&toks("diagram state {"), "state")), Err("1:15: error: unexpected `{`".to_string()));
        assert_eq!(
            said(header_title(&toks("diagram package"), "state")),
            Err("1:1: error: the `diagram` header must be the first statement".to_string())
        );
        assert!(header_title(&toks("diagram timing"), "state")
            .unwrap_err()
            .message
            .starts_with("diagram kind `timing` is not implemented"));
        assert_eq!(said(header_title(&toks("diagram {"), "state")), Err("1:1: error: expected a diagram kind".to_string()));
    }

    #[test]
    fn a_declared_name_needs_a_name_token() {
        let found = toks("state \"Busy\" as b");
        assert_eq!(said(declared_name(&found).map(|(tok, name)| (tok.col, name))), Ok((7, "Busy".to_string())));
        assert_eq!(
            said(declared_name(&toks("state")).map(|(_, name)| name)),
            Err("1:1: error: expected a name after the keyword".to_string())
        );
        assert_eq!(said(declared_name(&toks("state {")).map(|(_, name)| name)), Err("1:7: error: expected a name, found `{`".to_string()));
    }
}
