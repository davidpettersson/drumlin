// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Package diagram grammar. `Parser` collects what the statements declare, then
//! resolves edges, notes and hints against the declared names.

use super::model::*;
use crate::core::geometry::Direction;
use crate::diagrams::box_grammar::{self, lookup, Common, Names};
use crate::syntax::{self, describe, err, expect_name, name_of, no_meaning, Lexicon, Res, Tok, T};

const LEXICON: Lexicon =
    Lexicon { arrows: &["--|>", "<|--", "..|>", "<|..", "+--", "--+", "-->", "<--", "..>", "<..", "--", ".."], symbols: "{},;" };

struct RawEdge {
    from: Tok,
    to: Tok,
    arrow: String,
    label: Option<String>,
}

/// What the statements read so far declare, before any name is resolved.
struct Parser {
    common: Common,
    nodes: Vec<Node>,
    edges: Vec<RawEdge>,
}

impl Parser {
    fn new() -> Parser {
        let root = Node { name: String::new(), stereotype: None, kind: Kind::Root, parent: None, children: vec![] };
        Parser { common: Common::new(Direction::Down), nodes: vec![root], edges: vec![] }
    }

    fn statement(&mut self, toks: &[Tok]) -> Res<()> {
        if self.common.read(toks, "package")? {
            return Ok(());
        }
        match syntax::keyword(toks) {
            "package" => self.declare(toks, Kind::Package),
            "class" => self.declare(toks, Kind::Class),
            "interface" => self.declare(toks, Kind::Interface),
            "enum" => self.declare(toks, Kind::Enum),
            "note" => {
                self.common.notes.push(box_grammar::note(toks)?);
                Ok(())
            }
            _ => self.relation(toks),
        }
    }

    fn declare(&mut self, toks: &[Tok], kind: Kind) -> Res<()> {
        let head = &toks[0];
        let (name_tok, name) = syntax::declared_name(toks)?;
        let options = syntax::decl_options(&toks[2..], syntax::DeclOptions::default())?;
        let id = options.alias.unwrap_or_else(|| name.clone());
        if self.common.names.contains_key(&id) {
            return Err(syntax::declared_twice(name_tok, &id));
        }
        if options.opens && kind != Kind::Package {
            return err(head, "only a package can have a `{ }` body");
        }
        let parent = self.common.current();
        let index = self.nodes.len();
        self.nodes.push(Node { name, stereotype: options.stereotype, kind, parent: Some(parent), children: vec![] });
        self.nodes[parent].children.push(index);
        self.common.names.insert(id, index);
        if options.opens {
            self.common.open(index, &toks[0])?;
        }
        Ok(())
    }

    fn relation(&mut self, toks: &[Tok]) -> Res<()> {
        let head = &toks[0];
        if name_of(head).is_none() {
            return err(head, format!("unexpected {}", describe(head)));
        }
        let (Some(middle), Some(right)) = (toks.get(1), toks.get(2)) else {
            return err(head, format!("incomplete statement starting with {}", describe(head)));
        };
        match &middle.t {
            T::Arrow(arrow) => {
                expect_name(right)?;
                let label = match toks.get(3) {
                    Some(Tok { t: T::Label(s), .. }) => Some(syntax::label_text(s).to_string()),
                    Some(tok @ Tok { t: T::Stereo(s), .. }) => {
                        return err(
                            tok,
                            format!(
                                "put the stereotype in a label: `{} {arrow} {} : <<{s}>>`",
                                name_of(head).unwrap_or_default(),
                                name_of(right).unwrap_or_default()
                            ),
                        );
                    }
                    Some(tok) => return err(tok, format!("unexpected {}", describe(tok))),
                    None => None,
                };
                self.edges.push(RawEdge { from: head.clone(), to: right.clone(), arrow: arrow.clone(), label });
                Ok(())
            }
            T::Ident(k) if box_grammar::is_placement(k) => {
                expect_name(right)?;
                syntax::reject_rest(&toks[3..])?;
                self.common.hints.push(box_grammar::placement(k, head.clone(), right.clone()));
                Ok(())
            }
            _ => err(middle, format!("expected an arrow or layout hint, found {}", describe(middle))),
        }
    }

    /// The diagram, once the whole of `source` is read.
    fn finish(self, source: &str) -> Res<Diagram> {
        self.common.closed(source, |n| self.nodes[n].name.clone())?;
        let Common { heading, direction, engine, style, names, hints, notes, .. } = self.common;
        let mut diagram = Diagram {
            style,
            title: heading.title,
            direction,
            engine,
            nodes: self.nodes,
            edges: Vec::new(),
            hints: Vec::new(),
            warnings: Vec::new(),
        };
        diagram.edges = self.edges.into_iter().map(|raw| resolve_edge(&diagram, &names, raw)).collect::<Res<Vec<Edge>>>()?;
        for (target, text) in notes {
            attach_note(&mut diagram, &names, &target, text)?;
        }
        let parents = diagram.nodes.iter().map(|node| node.parent).collect();
        let resolved = box_grammar::resolve_hints(direction, &names, &hints, parents, &[])?;
        diagram.hints.extend(resolved.hints);
        diagram.warnings = resolved.warnings;
        Ok(diagram)
    }
}

/// (forward, line, head) for an arrow. `forward` is false when it points left.
fn arrow_style(arrow: &str) -> (bool, Line, Head) {
    match arrow {
        "--|>" => (true, Line::Solid, Head::Triangle),
        "<|--" => (false, Line::Solid, Head::Triangle),
        "..|>" => (true, Line::Dashed, Head::Triangle),
        "<|.." => (false, Line::Dashed, Head::Triangle),
        "+--" => (true, Line::Containment, Head::None),
        "--+" => (false, Line::Containment, Head::None),
        "-->" => (true, Line::Solid, Head::Open),
        "<--" => (false, Line::Solid, Head::Open),
        "..>" => (true, Line::Dashed, Head::Open),
        "<.." => (false, Line::Dashed, Head::Open),
        ".." => (true, Line::Dashed, Head::None),
        _ => (true, Line::Solid, Head::None),
    }
}

fn resolve_edge(d: &Diagram, names: &Names, raw: RawEdge) -> Res<Edge> {
    let first = lookup(names, &raw.from)?;
    let second = lookup(names, &raw.to)?;
    let (forward, line, head) = arrow_style(&raw.arrow);
    let (from, to) = if forward { (first, second) } else { (second, first) };
    if from == to {
        return no_meaning(&raw.from, "a relation needs two different elements");
    }
    // UML allows any relation between an element and its enclosing package, but
    // containment drawn with a line would repeat what the nesting already shows.
    if line == Line::Containment && (d.contains(from, to) || d.contains(to, from)) {
        let (outer, inner) = if d.contains(from, to) { (from, to) } else { (to, from) };
        let (outer, inner) = (&d.nodes[outer].name, &d.nodes[inner].name);
        return no_meaning(
            &raw.from,
            format!("`{inner}` is drawn inside `{outer}`, so containment needs no line; declare `{inner}` outside the `{outer}` block"),
        );
    }
    Ok(Edge { from, to, line, head, label: raw.label.as_deref().map(syntax::guillemets) })
}

/// Adds a note as a sibling of its target, linked and ranked with it.
fn attach_note(d: &mut Diagram, names: &Names, target: &Tok, text: String) -> Res<()> {
    let target = lookup(names, target)?;
    let parent = d.nodes[target].parent.unwrap();
    let note = d.nodes.len();
    d.nodes.push(Node { name: text, stereotype: None, kind: Kind::Note, parent: Some(parent), children: vec![] });
    d.nodes[parent].children.push(note);
    d.edges.push(Edge { from: note, to: target, line: Line::NoteLink, head: Head::None, label: None });
    d.hints.push(Hint::SameRank(note, target));
    Ok(())
}

pub fn parse(source: &str) -> Res<Diagram> {
    let mut parser = Parser::new();
    for statement in syntax::statements(source, &LEXICON) {
        parser.statement(&statement?)?;
    }
    parser.finish(source)
}
