// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Grammar shared by the box-and-line kinds: component, package and state. It
//! reads the `direction`, layout hint and `note` statements, closes blocks, and
//! resolves names and hints. Each kind has its own `Parser`, which keeps the nodes
//! and edges, around the `Common` part.

use super::boxes::Hint;
use super::engine::{self, LayoutEngine};
use super::style;
use crate::core::geometry::Direction;
use crate::core::style::Style;
use crate::diagnostic::{Code, Diagnostic};
use crate::syntax::{self, did_you_mean, err, expect_name, name_of, nearest, Heading, Res, Tok, T};
use std::collections::BTreeMap;

/// Declared names, or aliases, to node indices.
pub(super) type Names = BTreeMap<String, usize>;

/// The words that place one node beside another: `a left-of b`.
const PLACEMENTS: [&str; 4] = ["left-of", "right-of", "above", "below"];

/// A layout hint before its names are resolved.
pub(super) struct RawHint {
    keyword: String,
    pub(super) refs: Vec<Tok>,
}

/// True when `word` is a placement hint such as `left-of`.
pub(super) fn is_placement(word: &str) -> bool {
    PLACEMENTS.contains(&word)
}

/// The hint `first <word> second`, for a placement word.
pub(super) fn placement(word: &str, first: Tok, second: Tok) -> RawHint {
    RawHint { keyword: word.to_string(), refs: vec![first, second] }
}

/// The hint of an `align a b ...` statement, with or without commas.
pub(super) fn align(toks: &[Tok]) -> RawHint {
    RawHint { keyword: "align".into(), refs: toks[1..].iter().filter(|tok| !is_comma(tok)).cloned().collect() }
}

fn is_comma(tok: &Tok) -> bool {
    tok.t == T::Sym(',')
}

/// Fails unless `list` holds only names, with at most one comma between two.
fn check_names(list: &[Tok]) -> Res<()> {
    for (i, tok) in list.iter().enumerate() {
        let between = i > 0 && !is_comma(&list[i - 1]);
        if !(is_comma(tok) && between) {
            expect_name(tok)?;
        }
    }
    match list.last() {
        Some(comma) if is_comma(comma) => err(comma, "expected a name after `,`"),
        _ => Ok(()),
    }
}

/// What every box-and-line parser holds besides its nodes and edges.
pub(super) struct Common {
    pub heading: Heading,
    pub direction: Direction,
    pub engine: LayoutEngine,
    pub style: Style,
    pub names: Names,
    /// The open blocks, the root first.
    pub stack: Vec<usize>,
    pub hints: Vec<RawHint>,
    pub notes: Vec<(Tok, String)>,
}

impl Common {
    pub fn new(direction: Direction) -> Common {
        Common {
            heading: Heading::default(),
            direction,
            engine: LayoutEngine::default(),
            style: Style::default(),
            names: Names::new(),
            stack: vec![0],
            hints: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// The innermost open block.
    pub fn current(&self) -> usize {
        *self.stack.last().unwrap()
    }

    /// Opens the block of `node`, which the statement at `head` declares.
    pub fn open(&mut self, node: usize, head: &Tok) -> Res<()> {
        syntax::check_depth(self.stack.len() - 1, head)?;
        self.stack.push(node);
        Ok(())
    }

    /// Reads a statement that means the same in every box-and-line kind.
    /// False when `toks` is not one, so the kind reads it.
    pub fn read(&mut self, toks: &[Tok], kind: &str) -> Res<bool> {
        match syntax::keyword(toks) {
            "diagram" => self.heading.read(toks, kind)?,
            "direction" => self.direction = direction(toks)?,
            "layout" if engine::is_statement(toks) => self.engine = engine::statement(toks)?,
            "style" if style::is_statement(toks) => self.style = style::statement(toks)?,
            "align" => {
                check_names(&toks[1..])?;
                self.hints.push(align(toks));
            }
            _ if toks[0].t == T::Sym('}') => close_block(&mut self.stack, &toks[0])?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Fails when a block is still open at the end of `source`. `name` gives
    /// the open block's name.
    pub fn closed(&self, source: &str, name: impl Fn(usize) -> String) -> Res<()> {
        if self.stack.len() > 1 {
            return err((source.lines().count().max(1), 1), format!("missing `}}` for `{}`", name(self.current())));
        }
        Ok(())
    }
}

/// The flow of a `direction right` or `direction down` statement.
pub(super) fn direction(toks: &[Tok]) -> Res<Direction> {
    let direction = match toks.get(1).and_then(name_of).as_deref() {
        Some("right") => Direction::Right,
        Some("down") => Direction::Down,
        _ => return err(&toks[0], "expected `direction right` or `direction down`"),
    };
    syntax::reject_rest(&toks[2..])?;
    Ok(direction)
}

/// Takes the block that a `}` closes off the stack. The root, at the bottom, is
/// never closed.
fn close_block(stack: &mut Vec<usize>, head: &Tok) -> Res<()> {
    if stack.len() == 1 {
        return err(head, "unmatched `}`");
    }
    stack.pop();
    Ok(())
}

/// The target and text of a `note <target>: <text>` statement.
pub(super) fn note(toks: &[Tok]) -> Res<(Tok, String)> {
    let head = &toks[0];
    let Some(target) = toks.get(1).cloned() else {
        return err(head, "expected a note target");
    };
    let Some(Tok { t: T::Label(text), .. }) = toks.get(2) else {
        return err(head, "expected `note <target>: <text>`");
    };
    expect_name(&target)?;
    Ok((target, syntax::label_text(text).to_string()))
}

/// The error for a name that is not declared, at `tok`.
pub(super) fn unknown<X>(names: &Names, tok: &Tok, name: &str) -> Res<X> {
    let near = nearest(names.keys(), name);
    let message = format!("unknown element `{name}`{}", did_you_mean(&near));
    Err(Diagnostic::error(Code::UnknownName, tok, message).suggesting(near))
}

/// The node a name token refers to.
pub(super) fn lookup(names: &Names, tok: &Tok) -> Res<usize> {
    let name = expect_name(tok)?;
    match names.get(&name) {
        Some(&n) => Ok(n),
        None => unknown(names, tok, &name),
    }
}

/// The hints a raw hint stands for, in a diagram that flows in `direction`.
fn resolve_hint(direction: Direction, names: &Names, raw: &RawHint) -> Res<Vec<Hint>> {
    let nodes = raw.refs.iter().map(|tok| lookup(names, tok)).collect::<Res<Vec<usize>>>()?;
    if raw.keyword == "align" {
        return Ok(nodes.windows(2).map(|pair| Hint::SameRank(pair[0], pair[1])).collect());
    }
    let (a, b) = (nodes[0], nodes[1]);
    Ok(vec![match (raw.keyword.as_str(), direction) {
        ("left-of", Direction::Right) => Hint::Main(a, b),
        ("right-of", Direction::Right) => Hint::Main(b, a),
        ("above", Direction::Right) => Hint::Cross(a, b),
        ("below", Direction::Right) => Hint::Cross(b, a),
        ("above", Direction::Down) => Hint::Main(a, b),
        ("below", Direction::Down) => Hint::Main(b, a),
        ("left-of", Direction::Down) => Hint::Cross(a, b),
        _ => Hint::Cross(b, a),
    }])
}

/// The hints of all raw hints, in order. The first unknown name is the error.
pub(super) fn resolve_hints(direction: Direction, names: &Names, raw: &[RawHint]) -> Res<Vec<Hint>> {
    let hints = raw.iter().map(|raw| resolve_hint(direction, names, raw)).collect::<Res<Vec<Vec<Hint>>>>()?;
    Ok(hints.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{said, tokenize, Lexicon};

    fn toks(text: &str) -> Vec<Tok> {
        tokenize(text, 1, &Lexicon { arrows: &["-->"], symbols: "{}," }).unwrap()
    }

    fn names() -> Names {
        [("A", 1), ("B", 2), ("C", 3)].map(|(name, n)| (name.to_string(), n)).into_iter().collect()
    }

    fn pairs(hints: &[Hint]) -> Vec<String> {
        hints.iter().map(|hint| format!("{hint:?}")).collect()
    }

    #[test]
    fn direction_reads_right_or_down() {
        assert_eq!(said(direction(&toks("direction right"))), Ok(Direction::Right));
        assert_eq!(said(direction(&toks("direction down"))), Ok(Direction::Down));
        assert_eq!(said(direction(&toks("direction down extra"))), Err("1:16: error: unexpected `extra`".to_string()));
        let expected = Err("1:1: error: expected `direction right` or `direction down`".to_string());
        assert_eq!(said(direction(&toks("direction up"))), expected);
        assert_eq!(said(direction(&toks("direction"))), expected);
    }

    #[test]
    fn closing_the_root_is_unmatched() {
        let brace = &toks("}")[0];
        let mut stack = vec![0, 4];
        assert_eq!(said(close_block(&mut stack, brace)), Ok(()));
        assert_eq!(stack, [0]);
        assert_eq!(said(close_block(&mut stack, brace)), Err("1:1: error: unmatched `}`".to_string()));
    }

    #[test]
    fn a_note_needs_a_target_and_text() {
        let (target, text) = note(&toks("note A: hello")).unwrap();
        assert_eq!((name_of(&target), text), (Some("A".to_string()), "hello".to_string()));
        assert_eq!(said(note(&toks("note ,: x")).map(|n| n.1)), Err("1:6: error: expected a name, found `,`".to_string()));
        assert_eq!(said(note(&toks("note")).map(|n| n.1)), Err("1:1: error: expected a note target".to_string()));
        assert_eq!(said(note(&toks("note A")).map(|n| n.1)), Err("1:1: error: expected `note <target>: <text>`".to_string()));
    }

    #[test]
    fn an_unknown_name_suggests_a_near_one() {
        assert_eq!(said(lookup(&names(), &toks("B")[0])), Ok(2));
        assert_eq!(said(lookup(&names(), &toks("{")[0])), Err("1:1: error: expected a name, found `{`".to_string()));
        assert_eq!(said(lookup(&names(), &toks("Q")[0])), Err("1:1: error: unknown element `Q`; did you mean `A`?".to_string()));
    }

    #[test]
    fn placements_follow_the_flow() {
        let line = toks("A B");
        let hint = |word: &str| placement(word, line[0].clone(), line[1].clone());
        let all = ["left-of", "right-of", "above", "below"].map(hint);
        assert_eq!(
            pairs(&resolve_hints(Direction::Right, &names(), &all).unwrap()),
            ["Main(1, 2)", "Main(2, 1)", "Cross(1, 2)", "Cross(2, 1)"]
        );
        assert_eq!(
            pairs(&resolve_hints(Direction::Down, &names(), &all).unwrap()),
            ["Cross(1, 2)", "Cross(2, 1)", "Main(1, 2)", "Main(2, 1)"]
        );
        assert!(PLACEMENTS.iter().all(|word| is_placement(word)) && !is_placement("align"));
    }

    #[test]
    fn align_takes_commas_between_the_names() {
        let list = |text: &str| said(check_names(&toks(text)[1..]));
        for good in ["align A B C", "align A, B, C", "align A B, C", "align A"] {
            assert_eq!(list(good), Ok(()), "{good}");
        }
        let found = resolve_hints(Direction::Down, &names(), &[align(&toks("align A, B, C"))]).unwrap();
        assert_eq!(pairs(&found), ["SameRank(1, 2)", "SameRank(2, 3)"]);
        assert_eq!(list("align , A"), Err("1:7: error: expected a name, found `,`".to_string()));
        assert_eq!(list("align A,, B"), Err("1:9: error: expected a name, found `,`".to_string()));
        assert_eq!(list("align A,"), Err("1:8: error: expected a name after `,`".to_string()));
    }

    #[test]
    fn align_ranks_neighbours_together_and_reports_the_first_unknown() {
        let hints = resolve_hints(Direction::Down, &names(), &[align(&toks("align A B C"))]).unwrap();
        assert_eq!(pairs(&hints), ["SameRank(1, 2)", "SameRank(2, 3)"]);
        let raw = [align(&toks("align A X")), align(&toks("align Y A"))];
        assert_eq!(
            said(resolve_hints(Direction::Down, &names(), &raw).map(|hints| pairs(&hints))),
            Err("1:9: error: unknown element `X`; did you mean `A`?".to_string())
        );
    }
}
