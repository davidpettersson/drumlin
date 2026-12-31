// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! State machine grammar. Each source line is first cut into statements: internal
//! behaviour lines are taken as raw text, and everything else is tokenized. The
//! `Parser` collects what the statements declare, then resolves transitions against the
//! names declared anywhere in the file and checks the rules of UML 2.5.1 clause 14.

use super::model::*;
use crate::core::geometry::Direction;
use crate::diagnostic::{Code, Diagnostic};
use crate::diagrams::box_grammar::{self, lookup, Common, Names, RawHint};
use crate::diagrams::{engine, style};
use crate::syntax::{self, describe, did_you_mean, distance, err, expect_name, name_of, nearest_within, no_meaning, Lexicon, Res, Tok, T};
use std::collections::{BTreeMap, BTreeSet};

const LEXICON: Lexicon = Lexicon { arrows: &["-->", "<--", "->"], symbols: "{},;[]*" };

const KEYWORDS: [&str; 17] = [
    "diagram",
    "direction",
    "state",
    "region",
    "choice",
    "junction",
    "fork",
    "join",
    "terminate",
    "entrypoint",
    "exitpoint",
    "note",
    "align",
    "left-of",
    "right-of",
    "above",
    "below",
];

/// A transition end before names are resolved.
#[derive(Clone, Debug)]
enum End {
    /// `[*]`: the initial pseudostate as a source, the final state as a target.
    Star(usize, usize),
    /// `[H]` or `[H*]`, of the enclosing state or of a named one.
    History {
        owner: Option<Tok>,
        deep: bool,
        line: usize,
        col: usize,
    },
    Name(Tok),
}

struct RawEdge {
    from: End,
    to: End,
    label: Option<(Label, usize, usize)>,
    /// The state, region or root the statement was written in.
    scope: usize,
}

/// What the statements read so far declare.
struct Parser {
    common: Common,
    nodes: Vec<Node>,
    edges: Vec<RawEdge>,
}

fn new_node(name: String, kind: Kind, parent: Option<usize>, at: (usize, usize)) -> Node {
    Node { name, stereotype: None, kind, parent, children: vec![], activities: vec![], at }
}

/// One statement of the source.
enum Statement {
    Tokens(Vec<Tok>),
    /// An internal behaviour or internal transition line, as written.
    Internal {
        text: String,
        line: usize,
        col: usize,
    },
}

/// True for a line holding an internal behaviour (`entry`, `do`, `exit`, with or
/// without an expression) or an internal transition: a `/` with no arrow before it,
/// unless a comment starts first.
fn is_internal(text: &str) -> bool {
    let first = text.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
    let rest = text[first.len()..].trim_start();
    if ["entry", "do", "exit"].contains(&first) {
        return rest.is_empty() || rest.starts_with('/');
    }
    let Some(slash) = text.find('/') else { return false };
    let before = &text[..slash];
    let other = ["-->", "<--", "\"", ":"].iter().any(|mark| before.contains(mark)) || before.starts_with('}');
    !other && !KEYWORDS.contains(&first) && !is_commented(text, slash)
}

/// Whether the first `/` of a line belongs to a comment that touches the words
/// around it. `//` is a comment, as no effect starts with a slash, but a guard
/// may divide with it. A `#` is one after a whole statement, and part of the
/// trigger in `issue#4 / close`.
fn is_commented(text: &str, slash: usize) -> bool {
    let before = &text[..slash];
    let in_guard = before.matches('[').count() > before.matches(']').count();
    (text[slash..].starts_with("//") && !in_guard) || before.split_once('#').is_some_and(|(code, _)| is_whole(code))
}

/// Whether `code` is nothing or statements that no internal transition looks
/// like: closing braces, `[H]`, a layout hint or a setting.
fn is_whole(code: &str) -> bool {
    let whole = |toks: &Vec<Tok>| match toks.as_slice() {
        [Tok { t: T::Sym('}'), .. }] => true,
        [_, Tok { t: T::Ident(word), .. }, _] if box_grammar::is_placement(word) => true,
        toks if engine::is_statement(toks) => engine::statement(toks).is_ok(),
        toks if style::is_statement(toks) => style::statement(toks).is_ok(),
        toks => bracket_end(toks, None).is_some_and(|(end, taken)| matches!(end, End::History { .. }) && taken == toks.len()),
    };
    syntax::tokenize(code, 1, &LEXICON).is_ok_and(|toks| syntax::split_statements(toks).iter().all(whole))
}

/// The statements of a source line. A comment on an internal behaviour line needs
/// a space on each side, as in a label; elsewhere it may touch the words.
fn line_statements(text: &str, line: usize) -> Res<Vec<Statement>> {
    let chars: Vec<char> = text.chars().collect();
    let stripped: String = chars[..syntax::label_end(&chars)].iter().collect();
    let trimmed = stripped.trim();
    if is_internal(trimmed) {
        let col = stripped.len() - stripped.trim_start().len() + 1;
        return Ok(vec![Statement::Internal { text: trimmed.to_string(), line, col }]);
    }
    Ok(syntax::split_statements(syntax::tokenize(&stripped, line, &LEXICON)?).into_iter().map(Statement::Tokens).collect())
}

impl Parser {
    fn new() -> Parser {
        Parser { common: Common::new(Direction::Down), nodes: vec![new_node(String::new(), Kind::Root, None, (1, 1))], edges: vec![] }
    }

    fn statement(&mut self, statement: Statement) -> Res<()> {
        match statement {
            Statement::Internal { text, line, col } => self.internal(&text, line, col),
            Statement::Tokens(toks) => self.tokens(&toks),
        }
    }

    fn tokens(&mut self, toks: &[Tok]) -> Res<()> {
        if self.common.read(toks, "state")? {
            return Ok(());
        }
        let declares = toks.get(1).is_some_and(|t| !matches!(t.t, T::Arrow(_)));
        match syntax::keyword(toks) {
            "state" if declares => self.state(toks),
            "region" => self.region(toks),
            "choice" if declares => self.point(toks, Kind::Choice),
            "junction" if declares => self.point(toks, Kind::Junction),
            "fork" if declares => self.point(toks, Kind::Fork),
            "join" if declares => self.point(toks, Kind::Join),
            "terminate" if declares => self.point(toks, Kind::Terminate),
            "entrypoint" if declares => self.connection_point(toks, Kind::EntryPoint),
            "exitpoint" if declares => self.connection_point(toks, Kind::ExitPoint),
            "note" if declares => {
                self.common.notes.push(box_grammar::note(toks)?);
                Ok(())
            }
            _ => self.relation(toks),
        }
    }

    fn internal(&mut self, text: &str, line: usize, col: usize) -> Res<()> {
        let scope = self.common.current();
        if self.nodes[scope].kind != Kind::State {
            return no_meaning((line, col), "internal behaviours and internal transitions belong directly inside a `state` block");
        }
        let first = text.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        let printed = if ["entry", "do", "exit"].contains(&first) {
            let expression = text[first.len()..].trim_start().trim_start_matches('/').trim();
            if expression.is_empty() {
                first.to_string()
            } else {
                format!("{first} / {expression}")
            }
        } else {
            parse_label(text, line, col)?.text()
        };
        self.nodes[scope].activities.push(printed);
        Ok(())
    }

    /// Adds a node to its parent and returns its index.
    fn add(&mut self, node: Node) -> usize {
        let index = self.nodes.len();
        let parent = node.parent.unwrap();
        self.nodes.push(node);
        self.nodes[parent].children.push(index);
        index
    }

    /// True when a vertex cannot be placed directly in the state because it has regions.
    fn has_regions(&self, scope: usize) -> bool {
        self.nodes[scope].children.iter().any(|&c| self.nodes[c].kind == Kind::Region)
    }

    /// The open block, for a vertex that the statement at `at` declares there.
    fn vertex_scope(&self, at: &Tok) -> Res<usize> {
        let scope = self.common.current();
        if self.has_regions(scope) {
            return no_meaning(at, format!("`{}` has regions, so this belongs inside a `region` block", self.nodes[scope].name));
        }
        Ok(scope)
    }

    /// Adds the node that `id` stands for from now on.
    fn register(&mut self, id: String, name_tok: &Tok, node: Node) -> Res<usize> {
        if self.common.names.contains_key(&id) {
            return Err(syntax::declared_twice(name_tok, &id));
        }
        let index = self.add(node);
        self.common.names.insert(id, index);
        Ok(index)
    }

    fn state(&mut self, toks: &[Tok]) -> Res<()> {
        let (name_tok, name) = syntax::declared_name(toks)?;
        let options = syntax::decl_options(&toks[2..], syntax::DeclOptions::default())?;
        let id = options.alias.unwrap_or_else(|| name.clone());
        let scope = self.vertex_scope(name_tok)?;
        let node = Node { stereotype: options.stereotype, ..new_node(name, Kind::State, Some(scope), (name_tok.line, name_tok.col)) };
        let index = self.register(id, name_tok, node)?;
        if options.opens {
            self.common.open(index, &toks[0])?;
        }
        Ok(())
    }

    fn region(&mut self, toks: &[Tok]) -> Res<()> {
        let head = &toks[0];
        let scope = self.common.current();
        let owner = &self.nodes[scope];
        if owner.kind != Kind::State {
            return no_meaning(head, "a `region` belongs directly inside a `state` block");
        }
        let needs_region = |&c: &usize| !matches!(self.nodes[c].kind, Kind::Region | Kind::EntryPoint | Kind::ExitPoint);
        if owner.children.iter().any(needs_region) {
            return no_meaning(
                head,
                format!("`{}` already has direct contents, so it cannot also have regions; move them into a `region`", owner.name),
            );
        }
        let (name, rest) = match toks.get(1).and_then(name_of) {
            Some(name) => (name, &toks[2..]),
            None => (String::new(), &toks[1..]),
        };
        if !matches!(rest, [Tok { t: T::Sym('{'), .. }]) {
            return err(head, "expected `region \"name\" {` or `region {`");
        }
        let index = self.add(new_node(name, Kind::Region, Some(scope), (head.line, head.col)));
        self.common.open(index, head)
    }

    fn point(&mut self, toks: &[Tok], kind: Kind) -> Res<()> {
        let (name_tok, name) = syntax::declared_name(toks)?;
        syntax::reject_rest(&toks[2..])?;
        let scope = self.vertex_scope(name_tok)?;
        let node = new_node(name.clone(), kind, Some(scope), (name_tok.line, name_tok.col));
        self.register(name, name_tok, node)?;
        Ok(())
    }

    /// An entry or exit point sits on the border of a composite state.
    fn connection_point(&mut self, toks: &[Tok], kind: Kind) -> Res<()> {
        let head = &toks[0];
        let (name_tok, name) = syntax::declared_name(toks)?;
        syntax::reject_rest(&toks[2..])?;
        let scope = self.common.current();
        if self.nodes[scope].kind != Kind::State {
            return no_meaning(head, "an entry or exit point belongs directly inside a `state` block");
        }
        let node = new_node(name.clone(), kind, Some(scope), (name_tok.line, name_tok.col));
        self.register(name, name_tok, node)?;
        Ok(())
    }

    fn relation(&mut self, toks: &[Tok]) -> Res<()> {
        let head = &toks[0];
        let Some((first, taken)) = transition_end(toks) else {
            return err(head, format!("unexpected {}", describe(head)));
        };
        if let (End::History { owner: None, deep, line, col }, None) = (&first, toks.get(taken)) {
            let scope = self.common.current();
            self.scoped_vertex(scope, if *deep { Kind::Deep } else { Kind::Shallow }, (*line, *col));
            return Ok(());
        }
        let Some(middle) = toks.get(taken) else {
            return err(head, format!("incomplete statement starting with {}", describe(head)));
        };
        match &middle.t {
            T::Arrow(arrow) if arrow == "->" => err(middle, "a transition is written with `-->`"),
            T::Arrow(arrow) => {
                let Some((second, used)) = transition_end(&toks[taken + 1..]) else {
                    return err(middle, format!("expected a state, `[*]`, `[H]` or `[H*]` after `{arrow}`"));
                };
                let label = match toks.get(taken + 1 + used) {
                    Some(Tok { t: T::Label(text), line, col, .. }) if !text.is_empty() => {
                        Some((parse_label(text, *line, *col)?, *line, *col))
                    }
                    Some(Tok { t: T::Label(_), .. }) | None => None,
                    Some(tok) => return err(tok, format!("unexpected {}", describe(tok))),
                };
                let (from, to) = if arrow == "-->" { (first, second) } else { (second, first) };
                let scope = self.common.current();
                self.edges.push(RawEdge { from, to, label, scope });
                Ok(())
            }
            T::Ident(k) if box_grammar::is_placement(k) => {
                let Some(right) = toks.get(taken + 1).cloned() else {
                    return err(middle, format!("expected a name after `{k}`"));
                };
                // A hint places a whole state, not its history: `A[H]` leaves `[H]`.
                expect_name(head)?;
                syntax::reject_rest(&toks[1..taken])?;
                expect_name(&right)?;
                syntax::reject_rest(&toks[taken + 2..])?;
                self.common.hints.push(box_grammar::placement(k, head.clone(), right));
                Ok(())
            }
            _ => {
                let word = match first {
                    End::Name(_) | End::History { owner: Some(_), .. } => name_of(head).unwrap_or_default(),
                    End::Star(..) => "[*]".to_string(),
                    End::History { deep, .. } => if deep { "[H*]" } else { "[H]" }.to_string(),
                };
                let keyword = did_you_mean(&nearest_within(2, KEYWORDS.iter(), &word));
                err(middle, format!("expected an arrow after `{word}`, found {}{keyword}", describe(middle)))
            }
        }
    }

    /// The pseudostate of `kind` in `scope`, created on first use.
    fn scoped_vertex(&mut self, scope: usize, kind: Kind, at: (usize, usize)) -> usize {
        match self.nodes[scope].children.iter().copied().find(|&c| self.nodes[c].kind == kind) {
            Some(found) => found,
            None => self.add(new_node(String::new(), kind, Some(scope), at)),
        }
    }

    fn resolve_end(&mut self, end: &End, scope: usize, source: bool) -> Res<usize> {
        match end {
            End::Star(line, col) => {
                if self.has_regions(scope) {
                    let message = format!("`{}` has regions, so `[*]` belongs inside a `region` block", self.nodes[scope].name);
                    return no_meaning((*line, *col), message);
                }
                Ok(self.scoped_vertex(scope, if source { Kind::Initial } else { Kind::Final }, (*line, *col)))
            }
            End::History { owner, deep, line, col } => {
                let target = match owner {
                    Some(tok) => lookup(&self.common.names, tok)?,
                    None => scope,
                };
                if self.nodes[target].kind == Kind::Root || self.has_regions(target) {
                    let message = "history belongs to a region of a composite state; write it inside the state or `region` block";
                    return no_meaning((*line, *col), message);
                }
                Ok(self.scoped_vertex(target, if *deep { Kind::Deep } else { Kind::Shallow }, (*line, *col)))
            }
            End::Name(tok) => lookup(&self.common.names, tok),
        }
    }

    /// A name mentioned once, never declared and within edit distance 2 of another
    /// vertex's name is treated as a typo, because transitions declare implicitly.
    /// The distance must be below the name's length: replacing every letter of a
    /// one-letter name such as `A` for `B` is not a misspelling.
    fn check_typos(&self, raw_edges: &[RawEdge]) -> Res<()> {
        let references = name_references(raw_edges, &self.common.hints, &self.common.notes);
        let spelled: Vec<String> = references.iter().map(|tok| name_of(tok).unwrap_or_default()).collect();
        let count = |name: &str| spelled.iter().filter(|other| other.as_str() == name).count();
        let known: BTreeSet<&str> = self.common.names.keys().map(String::as_str).chain(spelled.iter().map(String::as_str)).collect();
        let is_keyword = |name: &str| ["[*]", ""].contains(&name);
        let suspects = references
            .iter()
            .zip(&spelled)
            .filter(|(_, name)| !self.common.names.contains_key(name.as_str()) && count(name) == 1 && !is_keyword(name));
        let nearest = |name: &str| {
            // Declared names first, then the most used, so a repeated spelling wins.
            known
                .iter()
                .copied()
                .filter(|&other| other != name && !is_keyword(other))
                .map(|other| (distance(name, other), !self.common.names.contains_key(other), usize::MAX - count(other), other))
                .min()
        };
        let found = suspects
            .filter_map(|(tok, name)| {
                nearest(name).filter(|best| best.0 <= 2 && best.0 < name.chars().count()).map(|best| (tok, name, best.3))
            })
            .next();
        match found {
            Some((tok, name, like)) => {
                let message = format!("unknown state `{name}`; did you mean `{like}`? declare it with `state {name}` if intended");
                Err(Diagnostic::error(Code::UnknownName, *tok, message).suggesting(Some(like.to_string())))
            }
            None => Ok(()),
        }
    }

    /// Creates every state that transitions name but no statement declares, in the
    /// deepest scope that mentions it, so a nested use wins over an outer one.
    fn declare_implicit(&mut self, raw_edges: &[RawEdge]) -> Res<()> {
        self.check_typos(raw_edges)?;
        let mut deepest: BTreeMap<String, (usize, usize, &Tok)> = BTreeMap::new();
        for raw in raw_edges {
            for end in [&raw.from, &raw.to] {
                let End::Name(tok) = end else { continue };
                let name = name_of(tok).unwrap_or_default();
                if self.common.names.contains_key(&name) {
                    continue;
                }
                let depth = ancestors(&self.nodes, raw.scope).len();
                if deepest.get(&name).is_none_or(|&(d, _, _)| d < depth) {
                    deepest.insert(name, (depth, raw.scope, tok));
                }
            }
        }
        for (name, (_, scope, tok)) in deepest {
            if self.has_regions(scope) {
                let message = format!("`{}` has regions, so a new state belongs inside a `region` block", self.nodes[scope].name);
                return no_meaning(tok, message);
            }
            let index = self.add(new_node(name.clone(), Kind::State, Some(scope), (tok.line, tok.col)));
            self.common.names.insert(name, index);
        }
        Ok(())
    }

    fn resolve_edge(&mut self, raw: RawEdge) -> Res<Edge> {
        let from = self.resolve_end(&raw.from, raw.scope, true)?;
        let to = self.resolve_end(&raw.to, raw.scope, false)?;
        let at = raw.label.as_ref().map_or_else(|| end_position(&raw.from), |(_, line, col)| (*line, *col));
        check_regions(&self.nodes, from, to, at)?;
        if from == to && self.nodes[from].kind != Kind::State {
            return no_meaning(at, "only a state can have a self-transition");
        }
        Ok(Edge { from, to, line: Line::Transition, label: raw.label.map(|(label, _, _)| label) })
    }

    /// The diagram, once the whole of `source` is read.
    fn finish(mut self, source: &str) -> Res<Diagram> {
        self.common.closed(source, |n| self.nodes[n].name.clone())?;
        let raw_edges = std::mem::take(&mut self.edges);
        self.declare_implicit(&raw_edges)?;
        let edges = raw_edges.into_iter().map(|raw| self.resolve_edge(raw)).collect::<Res<Vec<Edge>>>()?;
        let Common { heading, direction, engine, style, names, hints, notes, .. } = self.common;
        let mut diagram =
            Diagram { style, title: heading.title, direction, engine, nodes: self.nodes, edges, hints: Vec::new(), warnings: Vec::new() };
        check_vertices(&diagram)?;
        for (target, text) in notes {
            attach_note(&mut diagram, &names, &target, text)?;
        }
        let parents = diagram.nodes.iter().map(|node| node.parent).collect();
        let resolved = box_grammar::resolve_hints(direction, &names, &hints, parents, &diagram.tiles())?;
        diagram.hints.extend(resolved.hints);
        diagram.warnings = resolved.warnings;
        Ok(diagram)
    }
}

/// Reads `[*]`, `[H]` and `[H*]`, returning the end and the tokens it took.
fn bracket_end(toks: &[Tok], owner: Option<Tok>) -> Option<(End, usize)> {
    let [open, rest @ ..] = toks else { return None };
    if open.t != T::Sym('[') {
        return None;
    }
    let is_h = |tok: &Tok| matches!(&tok.t, T::Ident(s) if s == "H");
    match rest {
        [a, close, ..] if a.t == T::Sym('*') && close.t == T::Sym(']') && owner.is_none() => Some((End::Star(open.line, open.col), 3)),
        [h, close, ..] if is_h(h) && close.t == T::Sym(']') => {
            Some((End::History { owner, deep: false, line: open.line, col: open.col }, 3))
        }
        [h, star, close, ..] if is_h(h) && star.t == T::Sym('*') && close.t == T::Sym(']') => {
            Some((End::History { owner, deep: true, line: open.line, col: open.col }, 4))
        }
        _ => None,
    }
}

/// Reads one transition end from the front of `toks`.
fn transition_end(toks: &[Tok]) -> Option<(End, usize)> {
    match toks.first() {
        Some(tok) if tok.t == T::Sym('[') => bracket_end(toks, None),
        Some(tok) if name_of(tok).is_some() => match bracket_end(&toks[1..], Some(tok.clone())) {
            Some((end, taken)) => Some((end, taken + 1)),
            None => Some((End::Name(tok.clone()), 1)),
        },
        _ => None,
    }
}

/// Parses `[trigger {, trigger}] ['[' guard ']'] ['/' effect]`. A label quoted
/// as a whole is one trigger, whatever it holds.
fn parse_label(text: &str, line: usize, col: usize) -> Res<Label> {
    let text = text.trim();
    if let Some(whole) = syntax::quoted(text) {
        return Ok(Label { trigger: Some(whole.to_string()), guard: None, effect: None });
    }
    let open = text.find('[');
    let slash = text.find('/');
    let guard_first = matches!((open, slash), (Some(o), Some(s)) if o < s) || (open.is_some() && slash.is_none());
    let (trigger, guard, after) = if guard_first {
        let o = open.unwrap();
        let Some(close) = closing_bracket(text, o) else {
            return err((line, col), "a guard needs a closing `]`");
        };
        (text[..o].trim(), Some(text[o + 1..close].trim().to_string()), text[close + 1..].trim())
    } else {
        match slash {
            Some(s) => (text[..s].trim(), None, text[s..].trim()),
            None => (text, None, ""),
        }
    };
    let effect = match after.strip_prefix('/') {
        Some(rest) => Some(rest.trim().to_string()),
        None if after.is_empty() => None,
        None => return err((line, col), format!("expected `/` before `{after}`; a label has the form `trigger [guard] / effect`")),
    };
    let trigger = Some(trigger.to_string()).filter(|t| !t.is_empty());
    Ok(Label { trigger, guard, effect })
}

fn closing_bracket(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (i, c) in text.char_indices().skip_while(|&(i, _)| i < open) {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some(i);
        }
    }
    None
}

/// The enclosing region of a vertex below `ancestor`, if it lies in one.
fn region_under(nodes: &[Node], ancestor: usize, vertex: usize) -> Option<usize> {
    std::iter::successors(Some(vertex), |&n| nodes[n].parent).find(|&n| nodes[n].parent == Some(ancestor) && nodes[n].kind == Kind::Region)
}

fn ancestors(nodes: &[Node], n: usize) -> Vec<usize> {
    std::iter::successors(Some(n), |&x| nodes[x].parent).collect()
}

/// UML 14.2.3.9.6 forbids a transition between orthogonal regions of one state.
fn check_regions(nodes: &[Node], from: usize, to: usize, at: (usize, usize)) -> Res<()> {
    let above = ancestors(nodes, from);
    let shared = ancestors(nodes, to).into_iter().find(|n| above.contains(n)).unwrap_or(0);
    match (region_under(nodes, shared, from), region_under(nodes, shared, to)) {
        (Some(a), Some(b)) if a != b => {
            no_meaning(at, format!("a transition cannot join two orthogonal regions of `{}`", nodes[shared].name))
        }
        _ => Ok(()),
    }
}

/// Every name written where a state is referred to, in source order.
fn name_references<'a>(raw_edges: &'a [RawEdge], hints: &'a [RawHint], notes: &'a [(Tok, String)]) -> Vec<&'a Tok> {
    let ends = raw_edges.iter().flat_map(|raw| [&raw.from, &raw.to]).filter_map(|end| match end {
        End::Name(tok) => Some(tok),
        End::History { owner, .. } => owner.as_ref(),
        End::Star(..) => None,
    });
    ends.chain(hints.iter().flat_map(|hint| &hint.refs)).chain(notes.iter().map(|note| &note.0)).collect()
}

fn end_position(end: &End) -> (usize, usize) {
    match end {
        End::Star(line, col) | End::History { line, col, .. } => (*line, *col),
        End::Name(tok) => (tok.line, tok.col),
    }
}

/// Multiplicity constraints of 14.5.6.7 and the label rules of 14.2.4.6 and 14.5.11.
fn check_vertices(d: &Diagram) -> Res<()> {
    let count = |n: usize, outgoing: bool| {
        d.edges.iter().filter(|e| e.line == Line::Transition && (if outgoing { e.from } else { e.to }) == n).count()
    };
    d.nodes.iter().enumerate().try_for_each(|(n, node)| {
        let (incoming, outgoing) = (count(n, false), count(n, true));
        let fail = |message: String| no_meaning::<()>(node.at, message);
        match node.kind {
            Kind::Fork if incoming != 1 || outgoing < 2 => {
                fail(format!("fork `{}` needs exactly one incoming and at least two outgoing transitions", node.name))
            }
            Kind::Join if incoming < 2 || outgoing != 1 => {
                fail(format!("join `{}` needs at least two incoming transitions and exactly one outgoing", node.name))
            }
            Kind::Choice if incoming < 1 || outgoing < 1 => {
                fail(format!("choice `{}` needs at least one incoming and one outgoing transition", node.name))
            }
            Kind::Junction if incoming < 1 || outgoing < 1 => {
                fail(format!("junction `{}` needs at least one incoming and one outgoing transition", node.name))
            }
            Kind::Initial if outgoing > 1 => fail("a region has one initial pseudostate, with one outgoing transition".to_string()),
            Kind::Shallow | Kind::Deep if outgoing > 1 => {
                fail("a history pseudostate can have at most one outgoing transition".to_string())
            }
            Kind::Terminate if outgoing > 0 => fail(format!("terminate `{}` cannot have outgoing transitions", node.name)),
            _ => Ok(()),
        }
    })?;
    d.edges.iter().filter(|edge| edge.line == Line::Transition).try_for_each(|edge| check_label(d, edge))
}

fn check_label(d: &Diagram, edge: &Edge) -> Res<()> {
    let (source, target) = (&d.nodes[edge.from], &d.nodes[edge.to]);
    let at = source.at.max(target.at);
    let label = edge.label.clone().unwrap_or_default();
    let has_label = edge.label.is_some();
    match () {
        _ if source.kind == Kind::Initial && source.parent != Some(0) && has_label => {
            no_meaning(at, "a nested initial pseudostate's transition must be unlabeled")
        }
        _ if source.kind == Kind::Fork && target.kind != Kind::State => no_meaning(at, "a fork segment must target a state"),
        _ if target.kind == Kind::Join && source.kind != Kind::State => no_meaning(at, "a join segment must originate from a state"),
        _ if (source.kind == Kind::Fork || target.kind == Kind::Join) && (label.trigger.is_some() || label.guard.is_some()) => {
            no_meaning(at, "a fork or join segment cannot have a trigger or guard")
        }
        _ if source.kind != Kind::Initial
            && source.kind.is_point()
            && source.kind != Kind::Final
            && !source.kind.is_connection_point()
            && label.trigger.is_some() =>
        {
            no_meaning(at, "a transition leaving a pseudostate cannot have a trigger; use `[guard] / effect`")
        }
        _ => Ok(()),
    }
}

/// Adds a note as a sibling of its target, linked and ranked with it.
fn attach_note(d: &mut Diagram, names: &Names, target: &Tok, text: String) -> Res<()> {
    let target = lookup(names, target)?;
    let mut parent = d.nodes[target].parent.unwrap();
    if d.nodes[target].kind.is_connection_point() {
        parent = d.nodes[parent].parent.unwrap();
    }
    let note = d.nodes.len();
    d.nodes.push(new_node(text, Kind::Note, Some(parent), d.nodes[target].at));
    d.nodes[parent].children.push(note);
    d.edges.push(Edge { from: note, to: target, line: Line::NoteLink, label: None });
    d.hints.push(Hint::SameRank(note, target));
    Ok(())
}

pub fn parse(source: &str) -> Res<Diagram> {
    let mut parser = Parser::new();
    for (index, text) in source.lines().enumerate() {
        for statement in line_statements(text, index + 1)? {
            parser.statement(statement)?;
        }
    }
    parser.finish(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The compartment lines of state `S` with `line` in its block.
    fn inside(line: &str) -> Vec<String> {
        let d = parse(&format!("diagram state\nstate T\nstate S {{\n{line}\n}}")).unwrap();
        d.nodes.into_iter().find(|node| node.name == "S").unwrap().activities
    }

    #[test]
    fn a_line_that_starts_with_a_comment_marker_is_a_comment() {
        for line in ["//c", "#c", "// c", "# c", "  //c", "#", "//", "#c / d", "//c / d", "#!/bin/sh"] {
            assert!(inside(line).is_empty(), "{line}");
            assert!(parse(&format!("diagram state\n{line}\nstate A")).is_ok(), "{line}");
        }
    }

    #[test]
    fn outside_labels_and_behaviours_a_comment_may_touch_the_words() {
        for line in ["[H]//c", "[H] //c / d", "[H] #c/d", "state A//c", "A --> B#c/d", "T left-of S#c/d", "style plain #c/d"] {
            assert!(inside(line).is_empty(), "{line}");
        }
        for close in ["}//c", "} //c", "}#c", "} #c", "} #see a/b", "} } //c", "} // c", "} # c"] {
            let blocks = if close.starts_with("} }") { "state B {\n" } else { "" };
            assert!(parse(&format!("diagram state\n{blocks}state A {{\nentry / x\n{close}")).is_ok(), "{close}");
        }
    }

    #[test]
    fn on_a_behaviour_line_a_comment_stands_apart() {
        assert_eq!(inside("entry / log #4 // why"), ["entry / log #4"]);
        assert_eq!(inside("entry / get http://x # why"), ["entry / get http://x"]);
        assert_eq!(inside("issue#4 / close"), ["issue#4 / close"]);
        assert_eq!(inside("go [n//2 > 1] / halve"), ["go [n//2 > 1] / halve"]);
        assert_eq!(inside("/ tick"), ["/ tick"]);
        assert_eq!(inside("go / a//b"), ["go / a//b"]);
    }
}
