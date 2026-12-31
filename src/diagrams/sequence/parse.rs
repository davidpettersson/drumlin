// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Sequence diagram grammar. Lines are cut into chunks first, so that a block
//! brace in a label is recognised, then a `Parser` reads the statements of the
//! file by recursive descent. Sequence order is the meaning, so names are
//! resolved as the parser reaches them and a participant must be declared before
//! its use.

use super::model::*;
use crate::core::geometry::Side;
use crate::core::style::Style;
use crate::diagnostic::{Code, Diagnostic, Position};
use crate::diagrams::{engine, style};
use crate::syntax::{self, describe, did_you_mean, err, keyword, name_of, nearest, reject_rest, Heading, Lexicon, Res, Stmts, Tok, T};
use std::collections::{BTreeMap, BTreeSet};

const LEXICON: Lexicon = Lexicon { arrows: &["-->", "->>", "->"], symbols: "{},;[]" };

/// Words that start a statement, for did-you-mean on a misspelt one.
const KEYWORDS: [&str; 18] = [
    "actor",
    "participant",
    "create",
    "destroy",
    "return",
    "note",
    "ref",
    "alt",
    "else",
    "opt",
    "loop",
    "break",
    "critical",
    "neg",
    "par",
    "and",
    "diagram",
    "over",
];

enum Piece {
    Text(usize, String),
    Sym(usize, char),
}

/// A `{` or `}` is structure outside a label anywhere, and inside a label only
/// when spaced apart from the words around it.
fn is_brace(chars: &[char], i: usize, in_label: bool) -> bool {
    let free = |c: Option<&char>| c.is_none_or(|c| c.is_whitespace());
    matches!(chars[i], '{' | '}') && (!in_label || (free(chars.get(i.wrapping_sub(1))) && free(chars.get(i + 1))))
}

/// Cuts one source line into statement text and braces, dropping any comment.
fn scan(chars: &[char]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let (mut start, mut in_label, mut in_string) = (0, false, false);
    let flush = |pieces: &mut Vec<Piece>, from: usize, to: usize| {
        if chars[from..to].iter().any(|c| !c.is_whitespace()) {
            pieces.push(Piece::Text(from, chars[from..to].iter().collect()));
        }
    };
    let mut end = chars.len();
    for i in 0..chars.len() {
        let c = chars[i];
        if in_string {
            in_string = c != '"';
        } else if c == '"' {
            in_string = true;
        } else if syntax::is_comment(chars, i, in_label) {
            end = i;
            break;
        } else if c == ':' {
            in_label = true;
        } else if is_brace(chars, i, in_label) || (c == ';' && !in_label) {
            flush(&mut pieces, start, i);
            pieces.push(Piece::Sym(i, c));
            start = i + 1;
            in_label = false;
        }
    }
    flush(&mut pieces, start, end);
    pieces
}

/// `return` takes free text, so words like `f(x)` need no quoting.
fn return_tokens(col: usize, text: &str, line: usize) -> Option<Vec<Tok>> {
    let lead = text.chars().take_while(|c| c.is_whitespace()).count();
    let rest = text.trim_start().strip_prefix("return")?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let head = Tok { t: T::Ident("return".into()), line, col: col + lead + 1, end: col + lead + 7 };
    let body = rest.trim().strip_prefix(':').unwrap_or(rest).trim().to_string();
    Some(match body.is_empty() {
        true => vec![head],
        false => vec![head, Tok { t: T::Label(body), line, col: col + lead + 1, end: col + text.chars().count() + 1 }],
    })
}

/// The error with its place `by` columns further right: from the start of a
/// piece of a line to the start of the line.
fn moved(error: Diagnostic, by: usize) -> Diagnostic {
    let shifted = |at: Position| Position { column: at.column + by, ..at };
    Diagnostic { start: error.start.map(shifted), end: error.end.map(shifted), ..error }
}

fn line_statements(text: &str, line: usize) -> Res<Vec<Vec<Tok>>> {
    let chars: Vec<char> = text.chars().collect();
    let tokens = scan(&chars).into_iter().try_fold(Vec::new(), |mut tokens, piece| {
        match piece {
            Piece::Sym(col, c) => tokens.push(Tok { t: T::Sym(c), line, col: col + 1, end: col + 2 }),
            Piece::Text(col, s) => match return_tokens(col, &s, line) {
                Some(returned) => tokens.extend(returned),
                None => {
                    let read = syntax::tokenize(&s, line, &LEXICON).map_err(|error| moved(error, col))?;
                    tokens.extend(read.into_iter().map(|t| Tok { col: t.col + col, end: t.end + col, ..t }));
                }
            },
        }
        Ok::<_, Diagnostic>(tokens)
    })?;
    Ok(syntax::split_statements(tokens))
}

/// The statements of the file. Lex errors are kept in place, so they are only
/// reported when the parser reaches them.
fn statements(source: &str) -> Vec<Res<Vec<Tok>>> {
    source
        .lines()
        .enumerate()
        .flat_map(|(index, text)| match line_statements(text, index + 1) {
            Ok(list) => list.into_iter().map(Ok).collect::<Vec<_>>(),
            Err(message) => vec![Err(message)],
        })
        .collect()
}

/// A label as drawn, with its keywords in guillemets.
fn label_text(text: &str) -> String {
    syntax::guillemets(syntax::label_text(text))
}

/// Splits off a trailing `[: label] [{]`.
fn trailer(toks: &[Tok]) -> (&[Tok], Option<String>, bool) {
    let (toks, opens) = match toks.split_last() {
        Some((Tok { t: T::Sym('{'), .. }, front)) => (front, true),
        _ => (toks, false),
    };
    let (toks, label) = match toks.split_last() {
        Some((Tok { t: T::Label(text), .. }, front)) => (front, Some(label_text(text))),
        _ => (toks, None),
    };
    (toks, label, opens)
}

fn sort_of(arrow: &str) -> Sort {
    match arrow {
        "-->" => Sort::Reply,
        "->>" => Sort::Async,
        _ => Sort::Sync,
    }
}

fn block_opener(sort: Sort, to: End) -> Option<&'static str> {
    match (sort, to) {
        (Sort::Reply, _) => Some("a reply cannot open a `{ }` block"),
        (_, End::Boundary(_)) => Some("a lost message has no receiver to run a `{ }` block"),
        _ => None,
    }
}

/// The error for a statement of no known form.
fn not_a_message<X>(toks: &[Tok]) -> Res<X> {
    let head = &toks[0];
    if let (T::Ident(word), Some(next)) = (&head.t, toks.get(1)) {
        return err(
            next,
            format!("expected an arrow after `{word}`, found {}{}", describe(next), did_you_mean(&nearest(KEYWORDS.iter(), word))),
        );
    }
    if let (T::Ident(word), None) = (&head.t, toks.get(1)) {
        return err(head, format!("incomplete statement `{word}`{}", did_you_mean(&nearest(KEYWORDS.iter(), word))));
    }
    err(head, format!("unexpected {}", describe(head)))
}

fn operator_of(word: &str) -> Option<Operator> {
    match word {
        "alt" => Some(Operator::Alt),
        "opt" => Some(Operator::Opt),
        "loop" => Some(Operator::Loop),
        "break" => Some(Operator::Break),
        "critical" => Some(Operator::Critical),
        "neg" => Some(Operator::Neg),
        "par" => Some(Operator::Par),
        _ => None,
    }
}

/// `<keyword> ["guard"] {`. An unquoted one-word guard is also accepted.
fn operand_header(toks: &[Tok]) -> Res<Option<String>> {
    let head = &toks[0];
    let word = keyword(toks).to_string();
    match &toks[1..] {
        [Tok { t: T::Sym('{'), .. }] => Ok(None),
        [guard, Tok { t: T::Sym('{'), .. }] if name_of(guard).is_some() => Ok(name_of(guard)),
        [] | [_] => err(head, format!("expected `{{` after `{word}`")),
        [_, tok, ..] => err(tok, format!("unexpected {} in `{word}`", describe(tok))),
    }
}

/// The word that adds an operand to `operator`, if it has one.
fn continuation(operator: Operator) -> Option<&'static str> {
    match operator {
        Operator::Alt => Some("else"),
        Operator::Par => Some("and"),
        _ => None,
    }
}

/// `(1,5)`-style loop bounds become part of the operator, as in `loop(1,5)`.
fn split_bounds(operator: Operator, guard: Option<String>) -> (Option<String>, Option<String>) {
    match guard {
        Some(g) if operator == Operator::Loop && g.starts_with('(') && g.ends_with(')') => (Some(g), None),
        other => (None, other),
    }
}

fn merged_destroyed(operator: Operator, entry: &BTreeSet<usize>, ends: Vec<BTreeSet<usize>>) -> BTreeSet<usize> {
    match operator {
        Operator::Alt if ends.len() > 1 => ends.into_iter().reduce(|a, b| a.intersection(&b).copied().collect()).unwrap_or_default(),
        Operator::Par => ends.into_iter().fold(entry.clone(), |a, b| a.union(&b).copied().collect()),
        _ => entry.clone(),
    }
}

fn message_name(toks: &[Tok]) -> String {
    toks.iter().find_map(name_of).unwrap_or_else(|| "message".to_string())
}

/// One enclosing message block: who executes it and who it would reply to.
#[derive(Clone, Copy)]
struct Call {
    callee: End,
    caller: End,
}

/// Reads the statements in order, and holds everything they have settled so far.
struct Parser<'a> {
    /// The statements still to read.
    rest: Stmts<'a>,
    line_count: usize,
    style: Style,
    heading: Heading,
    participants: Vec<Participant>,
    names: BTreeMap<String, usize>,
    destroyed: BTreeSet<usize>,
    /// The open message blocks, the innermost last.
    calls: Vec<Call>,
    /// How many blocks are open: message blocks and fragments.
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(stmts: Stmts<'a>, line_count: usize) -> Parser<'a> {
        Parser {
            rest: stmts,
            line_count,
            style: Style::default(),
            heading: Heading::default(),
            participants: Vec::new(),
            names: BTreeMap::new(),
            destroyed: BTreeSet::new(),
            calls: Vec::new(),
            depth: 0,
        }
    }

    /// The next statement, or its lexical error, or `None` at the end of the file.
    fn next(&mut self) -> Res<Option<&'a [Tok]>> {
        let Some((next, after)) = self.rest.split_first() else { return Ok(None) };
        self.rest = after;
        next.as_ref().map(|toks| Some(toks.as_slice())).map_err(Diagnostic::clone)
    }

    /// The next statement, if it starts with `word`.
    fn next_if(&mut self, word: &str) -> Option<&'a [Tok]> {
        match self.rest.split_first() {
            Some((Ok(toks), after)) if keyword(toks) == word => {
                self.rest = after;
                Some(toks)
            }
            _ => None,
        }
    }

    fn lookup(&self, tok: &Tok) -> Res<usize> {
        let Some(name) = name_of(tok) else {
            return err(tok, format!("expected a participant name, found {}", describe(tok)));
        };
        match self.names.get(&name) {
            Some(&index) => Ok(index),
            None => {
                let near = nearest(self.names.keys(), &name);
                let hint = did_you_mean(&near);
                let message = format!("unknown participant `{name}`{hint}; declare it with `participant` before its first use");
                Err(Diagnostic::error(Code::UnknownName, tok, message).suggesting(near))
            }
        }
    }

    fn alive(&self, tok: &Tok) -> Res<usize> {
        let index = self.lookup(tok)?;
        if self.destroyed.contains(&index) {
            return err(tok, format!("`{}` was already destroyed", self.participants[index].name));
        }
        Ok(index)
    }

    /// `name [as alias] [<<stereotype>>]` at the start of `toks`, for a new participant.
    fn new_participant(&mut self, toks: &[Tok], figure: Figure) -> Res<usize> {
        let name_tok = &toks[0];
        let Some(name) = name_of(name_tok) else {
            return err(name_tok, format!("expected a name, found {}", describe(name_tok)));
        };
        let options = syntax::decl_options(&toks[1..], syntax::DeclOptions::default())?;
        if options.opens {
            return err(name_tok, "a participant has no `{ }` body");
        }
        let id = options.alias.unwrap_or_else(|| name.clone());
        if self.names.contains_key(&id) {
            return Err(syntax::declared_twice(name_tok, &id));
        }
        let index = self.participants.len();
        self.participants.push(Participant { name, stereotype: options.stereotype, figure });
        self.names.insert(id, index);
        Ok(index)
    }

    fn declaration(&mut self, toks: &[Tok], figure: Figure) -> Res<()> {
        if toks.len() < 2 {
            return err(&toks[0], "expected a name after the keyword");
        }
        self.new_participant(&toks[1..], figure)?;
        Ok(())
    }

    /// The message statement forms, creating the participant of a `new`, and
    /// whether a block follows.
    fn message(&mut self, toks: &[Tok]) -> Res<(Message, bool)> {
        let (front, label, opens) = trailer(toks);
        let (from, to, sort, at) = match front {
            [Tok { t: T::Sym('['), .. }, Tok { t: T::Arrow(arrow), .. }, target, rest @ ..] => {
                reject_rest(rest)?;
                (End::Boundary(Side::Left), End::Life(self.alive(target)?), sort_of(arrow), target)
            }
            [source, Tok { t: T::Arrow(arrow), .. }, Tok { t: T::Sym(']'), .. }, rest @ ..] => {
                reject_rest(rest)?;
                (End::Life(self.alive(source)?), End::Boundary(Side::Right), sort_of(arrow), source)
            }
            [source, Tok { t: T::Arrow(_), .. }, Tok { t: T::Ident(k), .. }, declared @ ..] if k == "new" && !declared.is_empty() => {
                let from = End::Life(self.alive(source)?);
                (from, End::Life(self.new_participant(declared, Figure::Box)?), Sort::Create, source)
            }
            [source, Tok { t: T::Arrow(arrow), .. }, target, rest @ ..] => {
                reject_rest(rest)?;
                let from = End::Life(self.alive(source)?);
                (from, End::Life(self.alive(target)?), sort_of(arrow), source)
            }
            _ => return not_a_message(toks),
        };
        if opens {
            if let Some(problem) = block_opener(sort, to) {
                return err(at, problem);
            }
        }
        Ok((Message { from, to, sort, label }, opens))
    }

    fn message_statement(&mut self, toks: &[Tok]) -> Res<Item> {
        let (message, opens) = self.message(toks)?;
        if !opens {
            return Ok(Item::Message(message));
        }
        self.call(message, &toks[0], &message_name(toks))
    }

    /// `create <name> [as alias] [<<stereotype>>] [: label] [{`, sent by the running block.
    fn create(&mut self, toks: &[Tok]) -> Res<Item> {
        let head = &toks[0];
        let (front, label, opens) = trailer(toks);
        if front.len() < 2 {
            return err(head, "expected a name after `create`");
        }
        let Some(sender) = self.calls.last().map(|call| call.callee) else {
            return err(head, "`create` outside a block has no sender; write `<sender> -> new <name>`");
        };
        let created = self.new_participant(&front[1..], Figure::Box)?;
        let message = Message { from: sender, to: End::Life(created), sort: Sort::Create, label };
        if !opens {
            return Ok(Item::Message(message));
        }
        self.call(message, head, "create")
    }

    /// The block of `message`, which the statement at `head` opens.
    fn call(&mut self, message: Message, head: &Tok, name: &str) -> Res<Item> {
        self.calls.push(Call { callee: message.to, caller: message.from });
        let body = self.block(head, name)?;
        self.calls.pop();
        Ok(Item::Call(message, body))
    }

    fn return_message(&self, toks: &[Tok]) -> Res<Item> {
        let Some(call) = self.calls.last() else {
            return err(&toks[0], "`return` belongs inside a message block");
        };
        let (label, rest) = match &toks[1..] {
            [Tok { t: T::Label(text), .. }, rest @ ..] => (Some(label_text(text)), rest),
            rest => (None, rest),
        };
        reject_rest(rest)?;
        Ok(Item::Return(Message { from: call.callee, to: call.caller, sort: Sort::Reply, label }))
    }

    fn destroy(&mut self, toks: &[Tok]) -> Res<Item> {
        let Some(target) = toks.get(1) else {
            return err(&toks[0], "expected a participant after `destroy`");
        };
        let index = self.alive(target)?;
        reject_rest(&toks[2..])?;
        self.destroyed.insert(index);
        Ok(Item::Destroy(index))
    }

    fn participant_list(&self, list: &[Tok], head: &Tok) -> Res<Vec<usize>> {
        let mut names = list.iter().filter(|tok| tok.t != T::Sym(',')).peekable();
        if names.peek().is_none() {
            return err(head, "expected at least one participant after `over`");
        }
        names.map(|tok| self.alive(tok)).collect()
    }

    /// `over a, b` / `left of a` / `right of a`, then the label.
    fn note(&self, toks: &[Tok]) -> Res<Item> {
        const FORM: &str = "expected `note over <participant>: <text>`, or `left of` or `right of`";
        let head = &toks[0];
        let (front, Some(text), false) = trailer(&toks[1..]) else {
            return err(head, FORM);
        };
        let place = match front {
            [Tok { t: T::Ident(k), .. }, list @ ..] if k == "over" => NotePlace::Over(self.participant_list(list, head)?),
            [Tok { t: T::Ident(k), .. }, Tok { t: T::Ident(of), .. }, target] if of == "of" && k == "left" => {
                NotePlace::LeftOf(self.alive(target)?)
            }
            [Tok { t: T::Ident(k), .. }, Tok { t: T::Ident(of), .. }, target] if of == "of" && k == "right" => {
                NotePlace::RightOf(self.alive(target)?)
            }
            _ => return err(head, FORM),
        };
        Ok(Item::Note(place, text))
    }

    fn reference(&self, toks: &[Tok]) -> Res<Item> {
        let head = &toks[0];
        match trailer(&toks[1..]) {
            ([Tok { t: T::Ident(k), .. }, list @ ..], Some(text), false) if k == "over" => {
                Ok(Item::Ref(self.participant_list(list, head)?, text))
            }
            _ => err(head, "expected `ref over <participant>[, <participant>]: <name>`"),
        }
    }

    fn operand(&mut self, header: &[Tok], name: &str) -> Res<Operand> {
        let guard = operand_header(header)?;
        let body = self.block(&header[0], name)?;
        Ok(Operand { guard, body })
    }

    /// A fragment and its operands. Each operand starts with the lifelines that
    /// were alive before the fragment.
    fn fragment(&mut self, toks: &[Tok], operator: Operator) -> Res<Item> {
        let word = operator.keyword();
        let entry = self.destroyed.clone();
        let mut operands = vec![self.operand(toks, word)?];
        let mut ends = vec![std::mem::replace(&mut self.destroyed, entry.clone())];
        while let Some(header) = continuation(operator).and_then(|more| self.next_if(more)) {
            operands.push(self.operand(header, word)?);
            ends.push(std::mem::replace(&mut self.destroyed, entry.clone()));
        }
        if operands.iter().all(|o| o.body.is_empty()) {
            return err(&toks[0], format!("the `{word}` fragment is empty"));
        }
        let (bounds, guard) = split_bounds(operator, operands[0].guard.take());
        operands[0].guard = guard;
        self.destroyed = merged_destroyed(operator, &entry, ends);
        Ok(Item::Fragment(Fragment { operator, bounds, operands }))
    }

    /// One statement, and the item it adds to the drawing, if any.
    fn statement(&mut self, toks: &[Tok]) -> Res<Option<Item>> {
        let head = &toks[0];
        let word = keyword(toks);
        let item = match word {
            "diagram" => {
                self.heading.read(toks, "sequence")?;
                return Ok(None);
            }
            "style" if style::is_statement(toks) => {
                self.style = style::statement(toks)?;
                return Ok(None);
            }
            "layout" if engine::is_statement(toks) => return engine::not_layered("sequence", head),
            "participant" => return self.declaration(toks, Figure::Box).map(|()| None),
            "actor" => return self.declaration(toks, Figure::Actor).map(|()| None),
            "create" => self.create(toks)?,
            "destroy" => self.destroy(toks)?,
            "return" => self.return_message(toks)?,
            "note" => self.note(toks)?,
            "ref" => self.reference(toks)?,
            "else" => return err(head, "`else` must follow the `}` of an `alt`"),
            "and" => return err(head, "`and` must follow the `}` of a `par`"),
            _ => match operator_of(word) {
                Some(operator) => self.fragment(toks, operator)?,
                None => self.message_statement(toks)?,
            },
        };
        Ok(Some(item))
    }

    /// The items of the block that the statement at `head` opens, up to its
    /// `}`. Errors call the block `name`.
    fn block(&mut self, head: &Tok, name: &str) -> Res<Vec<Item>> {
        syntax::check_depth(self.depth, head)?;
        self.depth += 1;
        let mut items = Vec::new();
        while let Some(toks) = self.next()? {
            if toks[0].t == T::Sym('}') {
                self.depth -= 1;
                return Ok(items);
            }
            items.extend(self.statement(toks)?);
        }
        err((self.line_count, 1), format!("missing `}}` for `{name}`"))
    }

    /// The items outside any block, up to the end of the file.
    fn file(&mut self) -> Res<Vec<Item>> {
        let mut items = Vec::new();
        while let Some(toks) = self.next()? {
            if toks[0].t == T::Sym('}') {
                return err(&toks[0], "unmatched `}`");
            }
            items.extend(self.statement(toks)?);
        }
        Ok(items)
    }
}

pub fn parse(source: &str) -> Res<Diagram> {
    let stmts = statements(source);
    let mut parser = Parser::new(&stmts, source.lines().count());
    let items = parser.file()?;
    if parser.participants.is_empty() {
        return err((1, 1), "a sequence diagram needs at least one participant; declare one with `participant <name>`");
    }
    Ok(Diagram { style: parser.style, title: parser.heading.title, participants: parser.participants, items })
}
