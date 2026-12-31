// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Keeps the exact text of the sequence parser's errors, beside the ones the
//! documentation shows (`tests/errors.rs`).

/// Statements at fault, each after a header and the participants `A` and `B`,
/// so the first of them is on line 4.
const CASES: [(&str, &str); 87] = [
    // A message.
    ("A -> B now", "4:8: error: unexpected `now`"),
    ("[-> A now", "4:7: error: unexpected `now`"),
    ("A ->] now", "4:7: error: unexpected `now`"),
    ("A -> new C now", "4:12: error: unexpected `now`"),
    ("A -> new C as", "4:12: error: expected an alias after `as`"),
    ("A -> new A", "4:10: error: `A` is already declared"),
    ("A -> new , : x", "4:10: error: expected a name, found `,`"),
    ("[-> Q", "4:5: error: unknown participant `Q`; did you mean `A`?; declare it with `participant` before its first use"),
    ("A --> B : x {", "4:1: error: a reply cannot open a `{ }` block"),
    ("A -> B : x {\n  A --> new C {", "5:1: error: missing `}` for `A`"),
    ("A", "4:1: error: incomplete statement `A`"),
    ("\"A B\"", "4:1: error: unexpected \"A B\""),
    ("A B", "4:3: error: expected an arrow after `A`, found `B`"),
    (", A", "4:1: error: unexpected `,`"),
    ("{", "4:1: error: unexpected `{`"),
    ("-> A", "4:1: error: unexpected `->`"),
    // `return`, which takes free text but no block.
    ("A -> B {\n  return {\n  }\n}", "5:10: error: unexpected `{`"),
    ("A -> B {\n  return ok {\n  }\n}", "5:13: error: unexpected `{`"),
    // `create`.
    ("create C", "4:1: error: `create` outside a block has no sender; write `<sender> -> new <name>`"),
    ("A -> B {\n  create", "5:3: error: expected a name after `create`"),
    ("A -> B {\n  create , : x", "5:10: error: expected a name, found `,`"),
    ("A -> B {\n  create C D", "5:12: error: unexpected `D`"),
    ("A -> B {\n  create A", "5:10: error: `A` is already declared"),
    ("A -> B {\n  create {", "5:3: error: expected a name after `create`"),
    ("A -> B {\n  create : make", "5:3: error: expected a name after `create`"),
    // A declaration.
    ("participant", "4:1: error: expected a name after the keyword"),
    ("actor", "4:1: error: expected a name after the keyword"),
    ("participant {", "4:13: error: expected a name, found `{`"),
    ("participant C {", "4:13: error: a participant has no `{ }` body"),
    ("participant C as", "4:15: error: expected an alias after `as`"),
    ("participant C as , D", "4:15: error: expected an alias after `as`"),
    ("participant C D", "4:15: error: unexpected `D`"),
    ("participant C : x", "4:15: error: unexpected label"),
    ("actor , C", "4:7: error: expected a name, found `,`"),
    // `destroy`.
    ("destroy", "4:1: error: expected a participant after `destroy`"),
    ("destroy {", "4:9: error: expected a participant name, found `{`"),
    ("destroy Q", "4:9: error: unknown participant `Q`; did you mean `A`?; declare it with `participant` before its first use"),
    ("destroy A B", "4:11: error: unexpected `B`"),
    ("destroy A {", "4:11: error: unexpected `{`"),
    ("destroy A\nnote over A : x", "5:11: error: `A` was already destroyed"),
    ("destroy A\ndestroy A", "5:9: error: `A` was already destroyed"),
    // A note.
    ("note", "4:1: error: expected `note over <participant>: <text>`, or `left of` or `right of`"),
    ("note over A", "4:1: error: expected `note over <participant>: <text>`, or `left of` or `right of`"),
    ("note over : x", "4:1: error: expected at least one participant after `over`"),
    ("note over , : x", "4:1: error: expected at least one participant after `over`"),
    ("note over ,, : x", "4:1: error: expected at least one participant after `over`"),
    ("note over A : x {", "4:1: error: expected `note over <participant>: <text>`, or `left of` or `right of`"),
    ("note left A : x", "4:1: error: expected `note over <participant>: <text>`, or `left of` or `right of`"),
    ("note left of A B : x", "4:1: error: expected `note over <participant>: <text>`, or `left of` or `right of`"),
    ("note right of A, B : x", "4:1: error: expected `note over <participant>: <text>`, or `left of` or `right of`"),
    ("note right of Q : x", "4:15: error: unknown participant `Q`; did you mean `A`?; declare it with `participant` before its first use"),
    ("note over -> : x", "4:11: error: expected a participant name, found `->`"),
    ("note A : x", "4:1: error: expected `note over <participant>: <text>`, or `left of` or `right of`"),
    // `ref`.
    ("ref", "4:1: error: expected `ref over <participant>[, <participant>]: <name>`"),
    ("ref over A", "4:1: error: expected `ref over <participant>[, <participant>]: <name>`"),
    ("ref over : x", "4:1: error: expected at least one participant after `over`"),
    ("ref over , : x", "4:1: error: expected at least one participant after `over`"),
    ("ref A : x", "4:1: error: expected `ref over <participant>[, <participant>]: <name>`"),
    ("ref over A : x {\n}", "4:1: error: expected `ref over <participant>[, <participant>]: <name>`"),
    ("ref over A, Q : x", "4:13: error: unknown participant `Q`; did you mean `A`?; declare it with `participant` before its first use"),
    // A fragment.
    ("alt", "4:1: error: expected `{` after `alt`"),
    ("loop \"x\"", "4:1: error: expected `{` after `loop`"),
    ("alt \"x\" \"y\" {", "4:9: error: unexpected \"y\" in `alt`"),
    ("opt : x {", "4:9: error: unexpected `{` in `opt`"),
    ("alt {\n} else {\n}", "4:1: error: the `alt` fragment is empty"),
    ("par {\n  A -> B\n} else {\n  A -> B\n}", "6:3: error: `else` must follow the `}` of an `alt`"),
    ("alt {\n  A -> B\n} else", "6:3: error: expected `{` after `else`"),
    ("alt {\n  A -> B\n} else \"x\" {", "6:1: error: missing `}` for `alt`"),
    ("alt {\n  A -> B\n} and {", "6:3: error: `and` must follow the `}` of a `par`"),
    ("and {", "4:1: error: `and` must follow the `}` of a `par`"),
    ("par {\n  A -> B", "5:1: error: missing `}` for `par`"),
    // The end of a block.
    ("}", "4:1: error: unmatched `}`"),
    ("A -> B : x { A -> B : y } }", "4:27: error: unmatched `}`"),
    ("A -> B : x {", "4:1: error: missing `}` for `A`"),
    // A setting.
    ("diagram", "4:1: error: expected a diagram kind"),
    ("diagram {", "4:1: error: expected a diagram kind"),
    ("diagram package", "4:1: error: the `diagram` header must be the first statement"),
    ("diagram timing", "4:1: error: diagram kind `timing` is not implemented; this prototype supports `component`, `package`, `sequence`, `state`, `activity`"),
    ("style plain now", "4:13: error: unexpected `now`"),
    ("layout x", "4:1: error: sequence diagrams have their own layout; layout engines apply to component, package and state diagrams"),
    // A misspelt keyword.
    ("retrun x", "4:8: error: expected an arrow after `retrun`, found `x`; did you mean `return`?"),
    ("partcipant", "4:1: error: incomplete statement `partcipant`; did you mean `participant`?"),
    // The text itself.
    ("\"A", "4:1: error: unterminated string"),
    ("participant C <<x", "4:15: error: unterminated `<<`"),
    ("A @ B", "4:3: error: unexpected character `@`"),
    ("A -> B ; ; @", "4:12: error: unexpected character `@`"),
    ("A -> B : x { A -> \"B", "4:19: error: unterminated string"),
];

#[test]
fn sequence_errors_keep_their_exact_text() {
    for (statements, expected) in CASES {
        let source = format!("diagram sequence\nparticipant A\nparticipant B\n{statements}");
        assert_eq!(drumlin::check(&source).unwrap_err(), expected, "{statements}");
    }
}

#[test]
fn a_sequence_diagram_needs_a_participant() {
    let expected = "1:1: error: a sequence diagram needs at least one participant; declare one with `participant <name>`";
    for source in ["diagram sequence", "diagram sequence \"T\"\n# nothing yet"] {
        assert_eq!(drumlin::check(source).unwrap_err(), expected, "{source}");
    }
}

/// Message blocks and fragments count alike, and the error is at the statement
/// that opens the block too many.
#[test]
fn sequence_blocks_nest_to_a_limit() {
    let nested = |openers: &[&str], depth: usize| {
        let open: String = (0..depth).map(|n| format!("  {} {{\n", openers[n % openers.len()])).collect();
        drumlin::render(&format!("diagram sequence\nparticipant A\nparticipant B\n{open}A -> B\n{}", "}\n".repeat(depth)))
    };
    for openers in [&["A -> B : x"][..], &["alt \"x\""], &["par", "A -> B", "loop", "B -> A : y"]] {
        assert!(nested(openers, 64).is_ok(), "{openers:?}");
        assert_eq!(nested(openers, 65).unwrap_err(), "68:3: error: blocks may nest at most 64 deep", "{openers:?}");
        assert!(nested(openers, 20_000).is_err(), "{openers:?}");
    }
}

/// Operands follow one another, so they do not nest, however many there are.
#[test]
fn a_fragment_may_have_thousands_of_operands() {
    for (operator, more) in [("alt", "else"), ("par", "and")] {
        let operands = format!("}} {more} \"g\" {{\n  A -> B\n").repeat(5000);
        let source = format!("diagram sequence\nparticipant A\nparticipant B\n{operator} {{\n  A -> B\n{operands}}}");
        assert!(drumlin::render(&source).is_ok(), "{operator}");
    }
}

/// A linear congruential generator, so every run damages the sources alike.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % sides
    }
}

/// Every statement form, one word lost, doubled, swapped or replaced at a time:
/// whatever is wrong, the answer is a drawing or an error, never a crash.
#[test]
fn damaged_sources_do_not_crash() {
    const SOURCE: &str = "diagram sequence \"T\"
style plain
actor \"U s\" as u <<x>>
participant A
participant B
u -> A : go {
  create C : make {
    return done
  }
  A ->> B : tell
  A -> new D as d <<y>> : make
  destroy d
  return
}
[-> A : in {
  return out
}
B ->] : lost
alt \"x\" {
  A -> A : self
  destroy B
} else {
  par {
    A --> u : back
  } and \"y\" {
    note over A , B : text
  }
}
loop \"(1,2)\" {
  ref over u , A : other
}
note left of A : l
note right of u : r";
    const SPARE: [&str; 20] = [
        "{", "}", ",", ";", ":", "->", "-->", "->>", "[", "]", "\"", "<<", ">>", "new", "over", "create", "return", "else", "destroy", "A",
    ];
    let lines: Vec<&str> = SOURCE.lines().collect();
    let mut dice = Dice(1);
    let mut drawn = 0;
    for _ in 0..4000 {
        let mut damaged: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
        for _ in 0..=dice.roll(3) {
            let at = dice.roll(damaged.len());
            if dice.roll(5) == 0 {
                damaged.remove(at);
                continue;
            }
            let mut words: Vec<String> = damaged[at].split_whitespace().map(str::to_string).collect();
            let word = dice.roll(words.len().max(1));
            let spare = SPARE[dice.roll(SPARE.len())].to_string();
            match dice.roll(4) {
                0 if word < words.len() => drop(words.remove(word)),
                1 if word < words.len() => words.insert(word, words[word].clone()),
                2 if word < words.len() => words[word] = spare,
                _ => words.insert(word.min(words.len()), spare),
            }
            damaged[at] = words.join(" ");
        }
        let source = damaged.join("\n");
        let result = std::panic::catch_unwind(|| drumlin::render(&source));
        if let Ok(svg) = result.unwrap_or_else(|_| panic!("crashed on:\n{source}")) {
            drawn += 1;
            assert!(!svg.contains("height=\"-") && !svg.contains("width=\"-"), "a box turned inside out:\n{source}");
        }
    }
    assert!(drawn > 100, "only {drawn} of the damaged sources were still diagrams");
}
