// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Activity diagram grammar: recursive descent over the statements of the file.
//! A `lane` block has no node of its own. It sets the lane of what it holds and
//! its statements join the surrounding flow, so a flow is checked as one list.

use super::model::*;
use crate::diagnostic::{Code, Diagnostic, Span};
use crate::syntax::{self, describe, did_you_mean, err, keyword, name_of, nearest, reject_rest, Heading, Lexicon, Res, Stmts, Tok, T};

const LEXICON: Lexicon = Lexicon { arrows: &[], symbols: "{},;" };

const KEYWORDS: [&str; 17] = [
    "start", "stop", "end", "action", "send", "accept", "object", "note", "if", "else", "while", "repeat", "until", "fork", "and",
    "switch", "case",
];

/// A statement while parsing: its lane is still optional and its position kept.
#[derive(Clone, Debug)]
struct Draft {
    kind: DraftKind,
    lane: Option<usize>,
    note: Option<String>,
    at: Span,
    word: String,
}

#[derive(Clone, Debug)]
enum DraftKind {
    Start,
    Stop,
    End,
    Action(String),
    Send(String),
    Accept(String),
    Object(String),
    Decision { subject: Option<String>, arms: Vec<DraftArm> },
    Fork(Vec<Vec<Draft>>),
    While { guard: String, body: Vec<Draft> },
    Repeat { body: Vec<Draft>, guard: String },
}

/// A branch of a decision.
#[derive(Clone, Debug)]
struct DraftArm {
    guard: String,
    body: Vec<Draft>,
}

fn draft_falls(stmt: &Draft) -> bool {
    match &stmt.kind {
        DraftKind::Stop | DraftKind::End => false,
        DraftKind::Decision { arms, .. } => arms.iter().any(|arm| flow_falls(&arm.body)),
        DraftKind::Fork(branches) => branches.iter().any(|branch| flow_falls(branch)),
        _ => true,
    }
}

fn flow_falls(flow: &[Draft]) -> bool {
    flow.last().is_none_or(draft_falls)
}

/// Where a block is being read: the lane it runs in, whether it is the top
/// level, and how many blocks are open around it.
#[derive(Clone, Copy)]
struct Scope {
    lane: Option<usize>,
    top: bool,
    depth: usize,
}

impl Scope {
    /// The scope in the lane block that `head` opens. Its statements join the
    /// flow around it, so the top level stays the top level.
    fn in_lane(self, head: &Tok, lane: usize) -> Res<Scope> {
        Ok(Scope { lane: Some(lane), top: self.top, ..self.inside(head)? })
    }

    /// The scope in any other block that `head` opens.
    fn inside(self, head: &Tok) -> Res<Scope> {
        syntax::check_depth(self.depth, head)?;
        Ok(Scope { top: false, depth: self.depth + 1, ..self })
    }
}

/// The error for statements that read well but describe no UML activity.
fn no_meaning<X>(at: impl Into<Span>, message: impl Into<String>) -> Res<X> {
    Err(Diagnostic::error(Code::Notation, at, message))
}

/// A guard may be written with its brackets, which are drawn anyway.
fn guard_text(text: &str) -> String {
    text.trim().strip_prefix('[').and_then(|t| t.strip_suffix(']')).unwrap_or(text.trim()).trim().to_string()
}

/// `<word> "text"`, where a one-word text may go unquoted.
fn named(toks: &[Tok]) -> Res<String> {
    let head = &toks[0];
    let word = keyword(toks);
    match toks.get(1).and_then(name_of) {
        Some(name) => {
            if let Some(tok) = toks.get(2) {
                return err(tok, format!("unexpected {}; quote a name that has several words", describe(tok)));
            }
            Ok(name)
        }
        None => err(head, format!("expected a name after `{word}`")),
    }
}

/// `<word> {`, for headers that take nothing else.
fn bare_header(toks: &[Tok]) -> Res<()> {
    let head = &toks[0];
    let word = keyword(toks);
    match &toks[1..] {
        [Tok { t: T::Sym('{'), .. }] => Ok(()),
        [] => err(head, format!("expected `{{` after `{word}`")),
        [tok, ..] => err(tok, format!("unexpected {} after `{word}`; expected `{{`", describe(tok))),
    }
}

/// `<word> "guard" {`, starting at `at` tokens into `toks`.
fn guarded_header(toks: &[Tok], at: usize, word: &str) -> Res<String> {
    let head = &toks[0];
    match &toks[at..] {
        [guard, Tok { t: T::Sym('{'), .. }] if name_of(guard).is_some() => Ok(guard_text(&name_of(guard).unwrap_or_default())),
        [Tok { t: T::Sym('{'), .. }] => err(head, format!("`{word}` needs a condition, for example `{word} \"ready\" {{`")),
        [] | [_] => err(head, format!("expected `{word} \"condition\" {{`")),
        [_, tok, ..] => err(tok, format!("unexpected {} in `{word}`", describe(tok))),
    }
}

/// The guard of a final `else`, which is `else` unless it names one.
fn else_guard(toks: &[Tok]) -> Res<String> {
    match &toks[1..] {
        [Tok { t: T::Sym('{'), .. }] => Ok("else".to_string()),
        [guard, Tok { t: T::Sym('{'), .. }] if name_of(guard).is_some() => Ok(guard_text(&name_of(guard).unwrap_or_default())),
        [] | [_] => err(&toks[0], "expected `else {`, `else \"guard\" {` or `else if \"condition\" {`"),
        [_, tok, ..] => err(tok, format!("unexpected {} in `else`", describe(tok))),
    }
}

fn check_body(body: &[Draft], toks: &[Tok], word: &str) -> Res<()> {
    let head = &toks[0];
    if body.is_empty() {
        return no_meaning(head, format!("the body of this `{word}` is empty"));
    }
    if !flow_falls(body) {
        return no_meaning(head, format!("the body of this `{word}` always ends the flow, so it can never loop; use `if`"));
    }
    Ok(())
}

/// Attaches a note to the statement before it, or to a compound's opening node.
fn attach_note(toks: &[Tok], items: &mut [Draft]) -> Res<()> {
    let head = &toks[0];
    let Some(Tok { t: T::Label(text), .. }) = toks.get(1) else {
        return err(head, "expected `note: text`");
    };
    let Some(last) = items.last_mut() else {
        return err(head, "a note attaches to the step before it, and this flow has no step yet");
    };
    if last.note.is_some() {
        return err(head, "this step already has a note");
    }
    last.note = Some(syntax::label_text(text).to_string());
    Ok(())
}

/// Nothing can follow a statement that ends the flow.
fn check_reachable(toks: &[Tok], items: &[Draft]) -> Res<()> {
    let Some(last) = items.last().filter(|last| !draft_falls(last)) else {
        return Ok(());
    };
    let why = match last.kind {
        DraftKind::Stop | DraftKind::End => format!("the flow already ended with `{}` on line {}", last.word, last.at.start.line),
        _ => format!("every branch of the `{}` on line {} ends the flow", last.word, last.at.start.line),
    };
    no_meaning(&toks[0], format!("this statement can never run: {why}; remove it, or move it before the end"))
}

/// A word that is not a statement. Words that look like the header get a precise hint.
fn unknown_word<X>(toks: &[Tok], word: &str) -> Res<X> {
    let head = &toks[0];
    if word == "split" {
        return err(head, "`split` is not available; use `fork` for concurrent flows or `switch` for alternatives");
    }
    if toks[0].t == T::Sym('{') {
        return err(head, "unexpected `{`");
    }
    let near = if word.is_empty() { None } else { nearest(KEYWORDS.iter(), word) };
    let message = format!("expected a statement, found {}{}", describe(head), did_you_mean(&near));
    Err(Diagnostic::error(Code::Syntax, head, message).suggesting(near))
}

/// The word that a block-closing statement must follow, for one that stands alone.
fn orphan_error(word: &str) -> Option<&'static str> {
    match word {
        "else" => Some("`else` must follow the `}` of an `if`"),
        "and" => Some("`and` must follow the `}` of a `fork` branch"),
        "case" => Some("`case` belongs inside a `switch`"),
        "until" => Some("`until` must follow the `}` of a `repeat`"),
        _ => None,
    }
}

/// The rules for where the first statement of the top-level flow can be.
fn check_placement(word: &str, toks: &[Tok], items: &[Draft], scope: Scope) -> Res<()> {
    let head = &toks[0];
    let first = items.is_empty() && scope.top;
    match word {
        "start" if !first => no_meaning(head, "an initial node has no incoming flow, so `start` must be the first statement"),
        "object" if matches!(items.last(), Some(Draft { kind: DraftKind::Start, .. })) => no_meaning(
            head,
            "an initial node can only begin a control flow, so `object` cannot follow `start`; put an action or `accept` between them",
        ),
        "if" | "switch" | "fork" | "while" | "repeat" if first => {
            no_meaning(head, format!("this `{word}` needs an incoming flow, so it cannot begin the activity; put `start` before it"))
        }
        _ => Ok(()),
    }
}

/// A statement that is one word.
fn lone(toks: &[Tok], kind: DraftKind) -> Res<DraftKind> {
    reject_rest(&toks[1..])?;
    Ok(kind)
}

/// The statements still to read, and what they have said about the whole diagram.
struct Parser<'a> {
    rest: Stmts<'a>,
    line_count: usize,
    style: crate::core::style::Style,
    heading: Heading,
    lanes: Vec<String>,
}

impl<'a> Parser<'a> {
    /// Takes the next statement, or gives the error in the line it stands on.
    fn next(&mut self) -> Option<Res<&'a [Tok]>> {
        let (next, after) = self.rest.split_first()?;
        self.rest = after;
        Some(next.as_deref().map_err(Diagnostic::clone))
    }

    /// Takes the next statement in the block `open`, which has yet to be closed.
    fn next_in(&mut self, open: &str) -> Res<&'a [Tok]> {
        self.next().unwrap_or_else(|| err((self.line_count, 1), format!("missing `}}` for `{open}`")))
    }

    /// Takes the next statement if it starts with `word`.
    fn take(&mut self, word: &str) -> Option<&'a [Tok]> {
        match self.rest.split_first() {
            Some((Ok(toks), after)) if keyword(toks) == word => {
                self.rest = after;
                Some(toks)
            }
            _ => None,
        }
    }

    /// Reads the block `open` onto `items`, up to its closing `}`.
    fn block(&mut self, open: &str, scope: Scope, items: &mut Vec<Draft>) -> Res<()> {
        loop {
            let toks = self.next_in(open)?;
            if toks[0].t == T::Sym('}') {
                return Ok(());
            }
            self.statement(toks, scope, items)?;
        }
    }

    /// Reads the block `open`, which the statement at `head` opens, as a flow of its own.
    fn body(&mut self, open: &str, head: &Tok, scope: Scope) -> Res<Vec<Draft>> {
        let mut items = Vec::new();
        self.block(open, scope.inside(head)?, &mut items)?;
        Ok(items)
    }

    /// Reads the top level, up to the end of the file.
    fn top_level(&mut self) -> Res<Vec<Draft>> {
        let mut items = Vec::new();
        while let Some(toks) = self.next() {
            let toks = toks?;
            if toks[0].t == T::Sym('}') {
                return err(&toks[0], "unmatched `}`");
            }
            self.statement(toks, Scope { lane: None, top: true, depth: 0 }, &mut items)?;
        }
        Ok(items)
    }

    fn statement(&mut self, toks: &[Tok], scope: Scope, items: &mut Vec<Draft>) -> Res<()> {
        let word = keyword(toks);
        if word == "diagram" {
            return self.heading.read(toks, "activity");
        }
        if crate::diagrams::style::is_statement(toks) {
            self.style = crate::diagrams::style::statement(toks)?;
            return Ok(());
        }
        if crate::diagrams::engine::is_statement(toks) {
            return crate::diagrams::engine::not_layered("activity", &toks[0]);
        }
        if word == "note" {
            return attach_note(toks, items);
        }
        if word == "lane" {
            return self.lane(toks, scope, items);
        }
        if let Some(problem) = orphan_error(word) {
            return err(&toks[0], problem);
        }
        check_reachable(toks, items)?;
        check_placement(word, toks, items, scope)?;
        let kind = self.step(word, toks, scope)?;
        items.push(Draft { kind, lane: scope.lane, note: None, at: (&toks[0]).into(), word: word.to_string() });
        Ok(())
    }

    /// Reads a statement that has a node, with the blocks it opens.
    fn step(&mut self, word: &str, toks: &[Tok], scope: Scope) -> Res<DraftKind> {
        match word {
            "start" => lone(toks, DraftKind::Start),
            "stop" => lone(toks, DraftKind::Stop),
            "end" => lone(toks, DraftKind::End),
            "action" => Ok(DraftKind::Action(named(toks)?)),
            "send" => Ok(DraftKind::Send(named(toks)?)),
            "accept" => Ok(DraftKind::Accept(named(toks)?)),
            "object" => Ok(DraftKind::Object(named(toks)?)),
            "if" => self.decision(toks, scope),
            "switch" => self.switch(toks, scope),
            "fork" => self.fork(toks, scope),
            "while" => self.while_loop(toks, scope),
            "repeat" => self.repeat_loop(toks, scope),
            _ => unknown_word(toks, word),
        }
    }

    /// A `lane` block, whose statements join the flow around it.
    fn lane(&mut self, toks: &[Tok], scope: Scope, items: &mut Vec<Draft>) -> Res<()> {
        let head = &toks[0];
        let (Some(name), Some(Tok { t: T::Sym('{'), .. }), None) = (toks.get(1).and_then(name_of), toks.get(2), toks.get(3)) else {
            return err(head, "expected `lane \"Name\" {`");
        };
        let lane = self.lanes.iter().position(|lane| *lane == name).unwrap_or_else(|| {
            self.lanes.push(name);
            self.lanes.len() - 1
        });
        self.block("lane", scope.in_lane(head, lane)?, items)
    }

    /// An `if` with its `else if` and `else` arms, all on one decision node.
    /// Without a final `else`, an empty one is added, so the decision always
    /// offers a way on.
    fn decision(&mut self, toks: &[Tok], scope: Scope) -> Res<DraftKind> {
        let guard = guarded_header(toks, 1, "if")?;
        let mut arms = vec![DraftArm { guard, body: self.body("if", &toks[0], scope)? }];
        loop {
            let Some(next) = self.take("else") else {
                arms.push(DraftArm { guard: "else".to_string(), body: Vec::new() });
                break;
            };
            if next.get(1).is_some_and(|t| matches!(&t.t, T::Ident(w) if w == "if")) {
                let guard = guarded_header(next, 2, "else if")?;
                arms.push(DraftArm { guard, body: self.body("else if", &next[0], scope)? });
                continue;
            }
            let guard = else_guard(next)?;
            arms.push(DraftArm { guard, body: self.body("else", &next[0], scope)? });
            if let Some(toks) = self.take("else") {
                return err(&toks[0], "no branch can follow a final `else`; write `else if` for the earlier one");
            }
            break;
        }
        if arms.iter().all(|arm| arm.body.is_empty()) {
            return no_meaning(&toks[0], "every branch of this `if` is empty; add a step to one of them");
        }
        Ok(DraftKind::Decision { subject: None, arms })
    }

    fn switch(&mut self, toks: &[Tok], scope: Scope) -> Res<DraftKind> {
        let head = &toks[0];
        let subject = match &toks[1..] {
            [Tok { t: T::Sym('{'), .. }] => None,
            [subject, Tok { t: T::Sym('{'), .. }] if name_of(subject).is_some() => name_of(subject),
            [] | [_] => return err(head, "expected `switch \"subject\" {` or `switch {`"),
            [_, tok, ..] => return err(tok, format!("unexpected {} in `switch`", describe(tok))),
        };
        let inside = scope.inside(head)?;
        let mut arms = Vec::new();
        loop {
            let toks = self.next_in("switch")?;
            if toks[0].t == T::Sym('}') {
                break;
            }
            if keyword(toks) != "case" {
                return err(&toks[0], format!("expected `case` inside `switch`, found {}", describe(&toks[0])));
            }
            let guard = guarded_header(toks, 1, "case")?;
            arms.push(DraftArm { guard, body: self.body("case", &toks[0], inside)? });
        }
        if arms.len() < 2 {
            return no_meaning(head, "a `switch` needs at least two `case` branches; use `if` for one");
        }
        if arms.iter().all(|arm| arm.body.is_empty()) {
            return no_meaning(head, "every `case` of this `switch` is empty; add a step to one of them");
        }
        Ok(DraftKind::Decision { subject, arms })
    }

    fn fork(&mut self, toks: &[Tok], scope: Scope) -> Res<DraftKind> {
        let head = &toks[0];
        bare_header(toks)?;
        let mut branches = vec![self.body("fork", head, scope)?];
        let mut empty = branches[0].is_empty().then_some(head);
        while let Some(toks) = self.take("and") {
            bare_header(toks)?;
            let branch = self.body("and", &toks[0], scope)?;
            empty = empty.or(branch.is_empty().then_some(&toks[0]));
            branches.push(branch);
        }
        if branches.len() < 2 {
            return no_meaning(head, "a `fork` needs at least two branches; add `and { ... }`");
        }
        if let Some(at) = empty {
            return no_meaning(at, "this `fork` branch is empty; each branch needs a step, or remove the branch");
        }
        Ok(DraftKind::Fork(branches))
    }

    fn while_loop(&mut self, toks: &[Tok], scope: Scope) -> Res<DraftKind> {
        let guard = guarded_header(toks, 1, "while")?;
        let body = self.body("while", &toks[0], scope)?;
        check_body(&body, toks, "while")?;
        Ok(DraftKind::While { guard, body })
    }

    fn repeat_loop(&mut self, toks: &[Tok], scope: Scope) -> Res<DraftKind> {
        bare_header(toks)?;
        let body = self.body("repeat", &toks[0], scope)?;
        check_body(&body, toks, "repeat")?;
        let Some(until) = self.take("until") else {
            return err(&toks[0], "a `repeat` block needs `until \"condition\"` after its `}`");
        };
        let guard = match until.get(1).and_then(name_of) {
            Some(text) if until.len() == 2 => guard_text(&text),
            _ => return err(&until[0], "expected `until \"condition\"`"),
        };
        Ok(DraftKind::Repeat { body, guard })
    }
}

/// The lane of the first statement in this flow that has one.
fn first_lane(flow: &[Draft]) -> Option<usize> {
    flow.iter().find_map(|stmt| stmt.lane.or_else(|| children(stmt).iter().find_map(|f| first_lane(f))))
}

fn children(stmt: &Draft) -> Vec<&[Draft]> {
    match &stmt.kind {
        DraftKind::Decision { arms, .. } => arms.iter().map(|arm| arm.body.as_slice()).collect(),
        DraftKind::Fork(branches) => branches.iter().map(Vec::as_slice).collect(),
        DraftKind::While { body, .. } | DraftKind::Repeat { body, .. } => vec![body.as_slice()],
        _ => Vec::new(),
    }
}

/// With lanes in use, an action, signal or object must say which lane it is in.
/// Control nodes may stand outside and take a neighbour's lane in `settle_flow`.
fn check_lanes(flow: &[Draft]) -> Res<()> {
    flow.iter().try_for_each(|stmt| {
        let needs_lane = matches!(stmt.kind, DraftKind::Action(_) | DraftKind::Send(_) | DraftKind::Accept(_) | DraftKind::Object(_));
        if needs_lane && stmt.lane.is_none() {
            return err(stmt.at, format!("this diagram uses lanes, so this `{}` must be inside a `lane` block", stmt.word));
        }
        children(stmt).into_iter().try_for_each(check_lanes)
    })
}

fn settle_arm(arm: DraftArm, lane: usize) -> Arm {
    Arm { guard: arm.guard, body: settle_flow(arm.body, Some(lane)) }
}

fn settle_kind(kind: DraftKind, lane: usize) -> Kind {
    let inner = |body: Vec<Draft>| settle_flow(body, Some(lane));
    match kind {
        DraftKind::Start => Kind::Start,
        DraftKind::Stop => Kind::Stop,
        DraftKind::End => Kind::End,
        DraftKind::Action(text) => Kind::Action(text),
        DraftKind::Send(text) => Kind::Send(text),
        DraftKind::Accept(text) => Kind::Accept(text),
        DraftKind::Object(text) => Kind::Object(text),
        DraftKind::Decision { subject, arms } => {
            Kind::Decision { subject, arms: arms.into_iter().map(|arm| settle_arm(arm, lane)).collect() }
        }
        DraftKind::Fork(branches) => Kind::Fork(branches.into_iter().map(inner).collect()),
        DraftKind::While { guard, body } => Kind::While { guard, body: inner(body) },
        DraftKind::Repeat { body, guard } => Kind::Repeat { body: inner(body), guard },
    }
}

/// Gives every statement its final lane: its own, else where the flow already
/// is. A flow starts in the enclosing statement's lane, and the top level in the
/// first lane it comes to.
fn settle_flow(flow: Vec<Draft>, inherit: Option<usize>) -> Vec<Stmt> {
    let mut lane = inherit.or_else(|| first_lane(&flow)).unwrap_or(0);
    flow.into_iter()
        .map(|stmt| {
            lane = stmt.lane.unwrap_or(lane);
            Stmt { lane, note: stmt.note, kind: settle_kind(stmt.kind, lane) }
        })
        .collect()
}

/// A merge, join, or loop exit at the very end of the top level has an outgoing
/// flow with nowhere to go, which UML forbids (15.7.20, 15.7.21).
fn check_open_end(flow: &[Draft]) -> Res<()> {
    let Some(last) = flow.last() else { return Ok(()) };
    let dangling = match &last.kind {
        DraftKind::While { .. } | DraftKind::Repeat { .. } => true,
        DraftKind::Decision { arms, .. } => {
            arms.iter().filter(|arm| flow_falls(&arm.body)).count() > 1 || arms.iter().any(|arm| arm.body.is_empty())
        }
        DraftKind::Fork(branches) => branches.iter().filter(|branch| flow_falls(branch)).count() > 1,
        _ => false,
    };
    if dangling {
        return no_meaning(
            last.at,
            format!("the flow continues after this `{}` but nothing follows; add a step, or end it with `stop` or `end`", last.word),
        );
    }
    Ok(())
}

pub fn parse(source: &str) -> Res<Diagram> {
    let stmts: Vec<Res<Vec<Tok>>> = syntax::statements(source, &LEXICON).collect();
    let mut parser = Parser {
        rest: &stmts,
        line_count: source.lines().count(),
        style: Default::default(),
        heading: Heading::default(),
        lanes: Vec::new(),
    };
    let flow = parser.top_level()?;
    let Parser { style, heading, lanes, .. } = parser;
    if flow.is_empty() {
        return err((1, 1), "an activity needs at least one step, for example `start`");
    }
    if !lanes.is_empty() {
        check_lanes(&flow)?;
    }
    check_open_end(&flow)?;
    Ok(Diagram { style, title: heading.title, lanes, flow: settle_flow(flow, None) })
}
