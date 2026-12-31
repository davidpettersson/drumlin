// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Component diagram grammar. `Parser` collects what the statements declare, then
//! resolves edges, attaches notes, resolves hints and pairs interfaces.

use super::model::*;
use crate::core::geometry::{Direction, Side};
use crate::diagnostic::{Code, Diagnostic};
use crate::diagrams::box_grammar::{self, lookup, Common, Names};
use crate::syntax::{self, describe, err, expect_name, name_of, no_meaning, Lexicon, Res, Tok, T};

const LEXICON: Lexicon = Lexicon { arrows: &["-->", "<--", "..>", "<..", "--", ".."], symbols: "{},;" };

/// An interface named by a `provides`, `requires` or `port` statement.
struct Decl {
    node: usize,
    interface: String,
    port: Option<usize>,
    role: Role,
}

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
    ports: Vec<Port>,
    interfaces: Vec<Decl>,
    edges: Vec<RawEdge>,
}

impl Parser {
    fn new() -> Parser {
        let root = Node { name: String::new(), stereotype: None, kind: Kind::Root, parent: None, children: vec![], ports: vec![] };
        Parser { common: Common::new(Direction::Right), nodes: vec![root], ports: vec![], interfaces: vec![], edges: vec![] }
    }

    fn statement(&mut self, toks: &[Tok]) -> Res<()> {
        if self.common.read(toks, "component")? {
            return Ok(());
        }
        match syntax::keyword(toks) {
            "package" => self.declare(toks, Kind::Package),
            "component" => self.declare(toks, Kind::Component),
            "provides" => self.interface_list(toks, Role::Provided),
            "requires" => self.interface_list(toks, Role::Required),
            "port" => self.port(toks),
            "note" => {
                self.common.notes.push(box_grammar::note(toks)?);
                Ok(())
            }
            _ => self.relation(toks),
        }
    }

    fn declare(&mut self, toks: &[Tok], kind: Kind) -> Res<()> {
        let (name_tok, name) = syntax::declared_name(toks)?;
        let options = syntax::decl_options(&toks[2..], syntax::DeclOptions::default())?;
        let id = options.alias.unwrap_or_else(|| name.clone());
        if self.common.names.contains_key(&id) {
            return Err(syntax::declared_twice(name_tok, &id));
        }
        let parent = self.common.current();
        let index = self.nodes.len();
        self.nodes.push(Node { name, stereotype: options.stereotype, kind, parent: Some(parent), children: vec![], ports: vec![] });
        self.nodes[parent].children.push(index);
        self.common.names.insert(id, index);
        if options.opens {
            self.common.open(index, &toks[0])?;
        }
        Ok(())
    }

    fn interface_list(&mut self, toks: &[Tok], role: Role) -> Res<()> {
        let head = &toks[0];
        let node = self.common.current();
        if self.nodes[node].kind != Kind::Component {
            return no_meaning(head, "`provides` and `requires` belong inside a component");
        }
        let names = toks[1..].iter().filter(|tok| tok.t != T::Sym(',')).map(|tok| match name_of(tok) {
            Some(interface) => Ok(Decl { node, interface, port: None, role }),
            None => err(tok, format!("expected an interface name, found {}", describe(tok))),
        });
        self.interfaces.extend(names.collect::<Res<Vec<Decl>>>()?);
        Ok(())
    }

    /// Reads what may follow a port's name: a side, which it returns, and any
    /// interfaces.
    fn port_options(&mut self, mut rest: &[Tok], owner: usize, port: usize) -> Res<Option<Side>> {
        let mut side = None;
        while let [first, tail @ ..] = rest {
            let word = name_of(first).unwrap_or_default();
            if let Some(named) = side_named(&word).filter(|_| side.is_none()) {
                side = Some(named);
                rest = tail;
                continue;
            }
            let role = match word.as_str() {
                "provides" => Role::Provided,
                "requires" => Role::Required,
                _ => return err(first, format!("unexpected {}", describe(first))),
            };
            let Some(interface) = tail.first().and_then(name_of) else {
                return err(first, "expected an interface name");
            };
            rest = &tail[1..];
            self.interfaces.push(Decl { node: owner, interface, port: Some(port), role });
        }
        Ok(side)
    }

    fn port(&mut self, toks: &[Tok]) -> Res<()> {
        let head = &toks[0];
        let owner = self.common.current();
        if self.nodes[owner].kind != Kind::Component {
            return no_meaning(head, "`port` belongs inside a component");
        }
        let Some(name) = toks.get(1).and_then(name_of) else {
            return err(head, "expected a port name");
        };
        let port = self.ports.len();
        let side = self.port_options(&toks[2..], owner, port)?;
        self.ports.push(Port { name, owner, side });
        self.nodes[owner].ports.push(port);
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

    /// The diagram, once the whole of `source` is read: resolves the edges,
    /// attaches the notes, resolves the hints, then pairs the interfaces.
    fn finish(self, source: &str) -> Res<Diagram> {
        self.common.closed(source, |n| self.nodes[n].name.clone())?;
        let Parser { common, nodes, ports, interfaces, edges } = self;
        let Common { heading, direction, engine, style, names, hints, notes, .. } = common;
        let mut diagram = Diagram {
            style,
            title: heading.title,
            direction,
            engine,
            nodes,
            ports,
            edges: Vec::new(),
            stubs: Vec::new(),
            hints: Vec::new(),
            warnings: Vec::new(),
        };
        diagram.edges = edges.into_iter().map(|raw| resolve_edge(&diagram, &names, raw)).collect::<Res<Vec<Edge>>>()?;
        for (target, text) in notes {
            attach_note(&mut diagram, &names, &target, text)?;
        }
        let parents = diagram.nodes.iter().map(|node| node.parent).collect();
        let resolved = box_grammar::resolve_hints(direction, &names, &hints, parents, &[])?;
        diagram.hints.extend(resolved.hints);
        diagram.warnings = resolved.warnings;
        let (stubs, assemblies) = match_interfaces(&diagram, &interfaces);
        diagram.stubs = stubs;
        diagram.edges.extend(assemblies);
        Ok(diagram)
    }
}

fn side_named(word: &str) -> Option<Side> {
    match word {
        "left" => Some(Side::Left),
        "right" => Some(Side::Right),
        "top" => Some(Side::Top),
        "bottom" => Some(Side::Bottom),
        _ => None,
    }
}

fn lookup_end(d: &Diagram, names: &Names, tok: &Tok) -> Res<End> {
    let name = expect_name(tok)?;
    if let Some(&n) = names.get(&name) {
        return Ok(End::Node(n));
    }
    if let Some((owner, port)) = name.rsplit_once('.') {
        if let Some(&n) = names.get(owner) {
            return match d.nodes[n].ports.iter().find(|&&p| d.ports[p].name == port) {
                Some(&p) => Ok(End::Port(p)),
                None => Err(Diagnostic::error(Code::UnknownName, tok, format!("`{owner}` has no port `{port}`"))),
            };
        }
    }
    let matches: Vec<usize> = (0..d.ports.len()).filter(|&p| d.ports[p].name == name).collect();
    match matches.as_slice() {
        [p] => Ok(End::Port(*p)),
        [] => box_grammar::unknown(names, tok, &name),
        _ => Err(Diagnostic::error(Code::DuplicateName, tok, format!("port `{name}` is ambiguous; write `<component>.{name}`"))),
    }
}

fn resolve_edge(d: &Diagram, names: &Names, raw: RawEdge) -> Res<Edge> {
    let first = lookup_end(d, names, &raw.from)?;
    let second = lookup_end(d, names, &raw.to)?;
    let (from, to) = if raw.arrow.starts_with('<') { (second, first) } else { (first, second) };
    if d.owner(from) == d.owner(to) {
        return no_meaning(&raw.from, "a connector needs two different components");
    }
    let kind = if raw.arrow.contains('.') { EdgeKind::Dashed } else { EdgeKind::Solid };
    let head = if raw.arrow.contains('>') || raw.arrow.contains('<') { Head::Open } else { Head::None };
    Ok(Edge { from, to, kind, head, label: raw.label.as_deref().map(syntax::guillemets) })
}

/// Adds a note as a sibling of its target, linked and ranked with it.
fn attach_note(d: &mut Diagram, names: &Names, target: &Tok, text: String) -> Res<()> {
    let target = lookup(names, target)?;
    let parent = d.nodes[target].parent.unwrap();
    let note = d.nodes.len();
    d.nodes.push(Node { name: text, stereotype: None, kind: Kind::Note, parent: Some(parent), children: vec![], ports: vec![] });
    d.nodes[parent].children.push(note);
    d.edges.push(Edge { from: End::Node(note), to: End::Node(target), kind: EdgeKind::NoteLink, head: Head::None, label: None });
    d.hints.push(Hint::SameRank(note, target));
    Ok(())
}

/// Indices into `set` of the declarations not nested inside another's owner.
fn outermost(d: &Diagram, set: &[&Decl]) -> Vec<usize> {
    let owners: Vec<usize> = set.iter().map(|decl| decl.node).collect();
    let is_outer = |o: usize| !owners.iter().any(|&other| other != o && d.contains(other, o));
    owners.iter().enumerate().filter(|&(_, &o)| is_outer(o)).map(|(i, _)| i).collect()
}

fn decl_end(decl: &Decl) -> End {
    decl.port.map_or(End::Node(decl.node), End::Port)
}

/// The connector a requirer and a provider of one interface get. Ball-and-socket
/// may only join two simple ports (11.2.4), and a complex port takes a plain
/// connector. Anywhere else the socket and lollipop stay separate, joined by a
/// dependency arrow (10.4.4, Figure 11.46).
fn wiring(decls: &[Decl], from: &Decl, to: &Decl, name: &str) -> Edge {
    let is_complex = |decl: &Decl| decl.port.is_some_and(|p| decls.iter().filter(|x| x.port == Some(p)).count() > 1);
    let kind = match () {
        _ if is_complex(from) || is_complex(to) => EdgeKind::Solid,
        _ if from.port.is_some() && to.port.is_some() => EdgeKind::Assembly,
        _ => EdgeKind::Wired,
    };
    Edge { from: decl_end(from), to: decl_end(to), kind, head: Head::None, label: Some(name.to_string()) }
}

/// The assembly connectors, or stubs, for one interface name.
fn match_interface(d: &Diagram, decls: &[Decl], name: &str) -> (Vec<Stub>, Vec<Edge>) {
    let with_role = |role: Role| -> Vec<&Decl> { decls.iter().filter(|x| x.role == role && x.interface == name).collect() };
    let (providers, requirers) = (with_role(Role::Provided), with_role(Role::Required));
    if providers.is_empty() || requirers.is_empty() {
        let stubs = providers
            .iter()
            .chain(&requirers)
            .map(|decl| Stub { at: decl_end(decl), interface: name.to_string(), role: decl.role })
            .collect();
        return (stubs, Vec::new());
    }
    let outer_providers = outermost(d, &providers);
    let edges = outermost(d, &requirers)
        .into_iter()
        .flat_map(|r| outer_providers.iter().map(move |&p| (r, p)))
        .map(|(r, p)| (requirers[r], providers[p]))
        .filter(|(from, to)| from.node != to.node && !d.contains(from.node, to.node) && !d.contains(to.node, from.node))
        .map(|(from, to)| wiring(decls, from, to, name))
        .collect();
    (Vec::new(), edges)
}

/// Pairs required and provided interfaces into assembly connectors. Any
/// interface without a partner becomes a stub.
fn match_interfaces(d: &Diagram, decls: &[Decl]) -> (Vec<Stub>, Vec<Edge>) {
    let mut names: Vec<&String> = decls.iter().map(|x| &x.interface).collect();
    names.sort();
    names.dedup();
    names.into_iter().map(|name| match_interface(d, decls, name)).fold((Vec::new(), Vec::new()), |(mut stubs, mut edges), (s, e)| {
        stubs.extend(s);
        edges.extend(e);
        (stubs, edges)
    })
}

pub fn parse(source: &str) -> Res<Diagram> {
    let mut parser = Parser::new();
    for statement in syntax::statements(source, &LEXICON) {
        parser.statement(&statement?)?;
    }
    parser.finish(source)
}
