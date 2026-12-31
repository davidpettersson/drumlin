// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Keeps the exact text of every activity error that `errors.rs` does not
//! already cover.

use drumlin::{Code, Document, Position};

/// Statements after `diagram activity`, so the first one is on line 2.
const CASES: &[(&str, &str)] = &[
    // Names.
    ("start\naction", "3:1: error: expected a name after `action`"),
    ("start\nsend: x", "3:1: error: expected a name after `send`"),
    ("accept {", "2:1: error: expected a name after `accept`"),
    ("start\naction Store order", "3:14: error: unexpected `order`; quote a name that has several words"),
    ("accept \"A\" : x", "2:12: error: unexpected label; quote a name that has several words"),
    ("action A\nobject \"A\" {", "3:12: error: unexpected `{`; quote a name that has several words"),
    ("action A,", "2:9: error: unexpected `,`; quote a name that has several words"),
    // Extra words.
    ("start now", "2:7: error: unexpected `now`"),
    ("start\nstop \"here\"", "3:6: error: unexpected \"here\""),
    ("start\nend {", "3:5: error: unexpected `{`"),
    ("start\nstop: x", "3:5: error: unexpected label"),
    ("style plain now", "2:13: error: unexpected `now`"),
    // Headers of blocks that take no condition.
    ("start\nfork", "3:1: error: expected `{` after `fork`"),
    ("start\nfork \"x\" {", "3:6: error: unexpected \"x\" after `fork`; expected `{`"),
    ("start\nfork {\naction A\n} and", "5:3: error: expected `{` after `and`"),
    ("start\nfork {\naction A\n} and \"b\" {", "5:7: error: unexpected \"b\" after `and`; expected `{`"),
    ("start\nrepeat", "3:1: error: expected `{` after `repeat`"),
    ("start\nrepeat 3 {", "3:8: error: unexpected `3` after `repeat`; expected `{`"),
    // Headers of blocks that take a condition.
    ("start\nif {", "3:1: error: `if` needs a condition, for example `if \"ready\" {`"),
    ("start\nif", "3:1: error: expected `if \"condition\" {`"),
    ("start\nif \"x\"", "3:1: error: expected `if \"condition\" {`"),
    ("start\nif x y {", "3:6: error: unexpected `y` in `if`"),
    ("start\nif , {", "3:6: error: unexpected `{` in `if`"),
    ("start\nif \"x\" : y", "3:8: error: unexpected label in `if`"),
    ("start\nwhile {", "3:1: error: `while` needs a condition, for example `while \"ready\" {`"),
    ("start\nwhile", "3:1: error: expected `while \"condition\" {`"),
    ("start\nwhile \"x\" y {", "3:11: error: unexpected `y` in `while`"),
    ("start\nif x {\n} else if {", "4:3: error: `else if` needs a condition, for example `else if \"ready\" {`"),
    ("start\nif x {\n} else if", "4:3: error: expected `else if \"condition\" {`"),
    ("start\nif x {\n} else if y", "4:3: error: expected `else if \"condition\" {`"),
    ("start\nif x {\n} else if y z {", "4:13: error: unexpected `z` in `else if`"),
    ("start\nswitch {\ncase {", "4:1: error: `case` needs a condition, for example `case \"ready\" {`"),
    ("start\nswitch {\ncase", "4:1: error: expected `case \"condition\" {`"),
    ("start\nswitch {\ncase a b {", "4:8: error: unexpected `b` in `case`"),
    // `else`, `switch` and `until`.
    ("start\nif x {\n} else", "4:3: error: expected `else {`, `else \"guard\" {` or `else if \"condition\" {`"),
    ("start\nif x {\n} else y", "4:3: error: expected `else {`, `else \"guard\" {` or `else if \"condition\" {`"),
    ("start\nif x {\n} else y z {", "4:10: error: unexpected `z` in `else`"),
    ("start\nif x {\n} else {\n} else {", "5:3: error: no branch can follow a final `else`; write `else if` for the earlier one"),
    ("start\nif x {\n} else y {\n} else if z {", "5:3: error: no branch can follow a final `else`; write `else if` for the earlier one"),
    ("start\nswitch", "3:1: error: expected `switch \"subject\" {` or `switch {`"),
    ("start\nswitch \"x\"", "3:1: error: expected `switch \"subject\" {` or `switch {`"),
    ("start\nswitch x y {", "3:10: error: unexpected `y` in `switch`"),
    ("start\nswitch {\naction A", "4:1: error: expected `case` inside `switch`, found `action`"),
    ("start\nswitch {\n{", "4:1: error: expected `case` inside `switch`, found `{`"),
    ("start\nrepeat {\naction A\n} until", "5:3: error: expected `until \"condition\"`"),
    ("start\nrepeat {\naction A\n} until x y", "5:3: error: expected `until \"condition\"`"),
    ("start\nrepeat {\naction A\n} until {", "5:3: error: expected `until \"condition\"`"),
    // Blocks with nothing in them, or too little.
    ("start\nif x {\n}\nstop", "3:1: error: every branch of this `if` is empty; add a step to one of them"),
    ("start\nif x {\n} else if y {\n} else {\n}\nstop", "3:1: error: every branch of this `if` is empty; add a step to one of them"),
    ("start\nif x {\nlane A {\n}\n}\nstop", "3:1: error: every branch of this `if` is empty; add a step to one of them"),
    ("start\nswitch {\ncase a {\n}\ncase b {\n}\n}\nstop", "3:1: error: every `case` of this `switch` is empty; add a step to one of them"),
    ("start\nswitch \"x\" {\n}\nstop", "3:1: error: a `switch` needs at least two `case` branches; use `if` for one"),
    ("start\nfork {\n} and {\naction A\n}\nstop", "3:1: error: this `fork` branch is empty; each branch needs a step, or remove the branch"),
    ("start\nwhile x {\n}\nstop", "3:1: error: the body of this `while` is empty"),
    ("start\nrepeat {\n} until x\nstop", "3:1: error: the body of this `repeat` is empty"),
    // Flows that end where they must go on.
    ("start\nrepeat {\nend\n} until x\nstop", "3:1: error: the body of this `repeat` always ends the flow, so it can never loop; use `if`"),
    ("start\nwhile x {\nfork {\nend\n} and {\nstop\n}\n}\nstop", "3:1: error: the body of this `while` always ends the flow, so it can never loop; use `if`"),
    ("start\nend\nif x {", "4:1: error: this statement can never run: the flow already ended with `end` on line 3; remove it, or move it before the end"),
    ("start\nswitch {\ncase a {\nstop\n}\ncase b {\nend\n}\n}\nstop", "11:1: error: this statement can never run: every branch of the `switch` on line 3 ends the flow; remove it, or move it before the end"),
    ("start\nfork {\nstop\n} and {\nend\n}\nstop", "8:1: error: this statement can never run: every branch of the `fork` on line 3 ends the flow; remove it, or move it before the end"),
    ("start\nswitch {\ncase a {\naction A\n}\ncase b {\naction B\n}\n}", "3:1: error: the flow continues after this `switch` but nothing follows; add a step, or end it with `stop` or `end`"),
    ("start\nif x {\nstop\n}", "3:1: error: the flow continues after this `if` but nothing follows; add a step, or end it with `stop` or `end`"),
    ("start\nfork {\naction A\n} and {\naction B\n}", "3:1: error: the flow continues after this `fork` but nothing follows; add a step, or end it with `stop` or `end`"),
    ("start\nwhile x {\naction A\n}", "3:1: error: the flow continues after this `while` but nothing follows; add a step, or end it with `stop` or `end`"),
    ("start\nrepeat {\naction A\n} until x", "3:1: error: the flow continues after this `repeat` but nothing follows; add a step, or end it with `stop` or `end`"),
    // Where a flow begins.
    ("action A\nif x {\nstart", "4:1: error: an initial node has no incoming flow, so `start` must be the first statement"),
    ("switch {", "2:1: error: this `switch` needs an incoming flow, so it cannot begin the activity; put `start` before it"),
    ("fork {", "2:1: error: this `fork` needs an incoming flow, so it cannot begin the activity; put `start` before it"),
    ("while x {", "2:1: error: this `while` needs an incoming flow, so it cannot begin the activity; put `start` before it"),
    ("lane A {\nrepeat {", "3:1: error: this `repeat` needs an incoming flow, so it cannot begin the activity; put `start` before it"),
    // Lanes and notes.
    ("lane", "2:1: error: expected `lane \"Name\" {`"),
    ("lane \"A\"", "2:1: error: expected `lane \"Name\" {`"),
    ("lane {", "2:1: error: expected `lane \"Name\" {`"),
    ("lane A B {", "2:1: error: expected `lane \"Name\" {`"),
    ("start\nif x {\nlane A {\naction A\n}\n} else {\nsend B\n}\nstop", "8:1: error: this diagram uses lanes, so this `send` must be inside a `lane` block"),
    ("lane A {\naction A\n}\naccept B", "5:1: error: this diagram uses lanes, so this `accept` must be inside a `lane` block"),
    ("lane A {\naction A\n}\nobject B", "5:1: error: this diagram uses lanes, so this `object` must be inside a `lane` block"),
    ("action A\nnote", "3:1: error: expected `note: text`"),
    ("action A\nnote A: x", "3:1: error: expected `note: text`"),
    ("action A\nif x {\nnote: y", "4:1: error: a note attaches to the step before it, and this flow has no step yet"),
    ("action A\nnote: x\nnote: y", "4:1: error: this step already has a note"),
    // Statements out of place, and no statements at all.
    ("start\nand {", "3:1: error: `and` must follow the `}` of a `fork` branch"),
    ("start\ncase a {", "3:1: error: `case` belongs inside a `switch`"),
    ("start\nuntil x", "3:1: error: `until` must follow the `}` of a `repeat`"),
    ("start\n{", "3:1: error: unexpected `{`"),
    ("start\n\"Store\"", "3:1: error: expected a statement, found \"Store\"; did you mean `if`?"),
    ("start\n: x", "3:1: error: expected a statement, found label; did you mean `if`?"),
    ("start\nfrobnicate", "3:1: error: expected a statement, found `frobnicate`"),
    ("start\nstop\n}", "4:1: error: unmatched `}`"),
    // A second header.
    ("start\ndiagram", "3:1: error: expected a diagram kind"),
    ("start\ndiagram state", "3:1: error: the `diagram` header must be the first statement"),
    // Blocks left open are reported at the last line.
    ("start\nif x {\nstop", "4:1: error: missing `}` for `if`"),
    ("start\nif x {\n} else if y {\nstop", "5:1: error: missing `}` for `else if`"),
    ("start\nif x {\n} else {\nstop", "5:1: error: missing `}` for `else`"),
    ("start\nswitch {\ncase a {\nstop", "5:1: error: missing `}` for `case`"),
    ("start\nswitch {\ncase a {\nstop\n}", "6:1: error: missing `}` for `switch`"),
    ("start\nfork {\nstop", "4:1: error: missing `}` for `fork`"),
    ("start\nfork {\nstop\n} and {", "5:1: error: missing `}` for `and`"),
    ("start\nwhile x {\nstop", "4:1: error: missing `}` for `while`"),
    ("start\nrepeat {\nstop", "4:1: error: missing `}` for `repeat`"),
    ("lane A {\nstart", "3:1: error: missing `}` for `lane`"),
    // A line that cannot be read, in each place a statement is looked for.
    ("start\n@", "3:1: error: unexpected character `@`"),
    ("start\naction \"A", "3:8: error: unterminated string"),
    ("start\nswitch {\n@", "4:1: error: unexpected character `@`"),
    ("start\nif x {\nstop\n}\n@", "6:1: error: unexpected character `@`"),
];

#[test]
fn error_messages_keep_their_exact_text() {
    let wrong: Vec<String> = CASES
        .iter()
        .filter_map(|(statements, expected)| {
            let found = drumlin::check(&format!("diagram activity\n{statements}")).err();
            (found.as_deref() != Some(expected)).then(|| format!("{statements}\n  expected {expected}\n  found    {found:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// Text that breaks the grammar is told apart from statements that read well
/// but describe no UML activity. Both point at the word at fault.
#[test]
fn an_error_says_whether_the_text_or_the_flow_is_wrong() {
    let at = |line: usize, column: usize| Some(Position { line, column });
    let cases = [
        ("start\naction Store order", Code::Syntax, at(3, 14), at(3, 19)),
        ("start\nacton A", Code::Syntax, at(3, 1), at(3, 6)),
        ("start\nuntil x", Code::Syntax, at(3, 1), at(3, 6)),
        ("lane A {\n}\naction B", Code::Syntax, at(4, 1), at(4, 7)),
        ("start\nif x {\nstop", Code::Syntax, at(4, 1), None),
        ("start\nstyle sketch", Code::UnknownOption, at(3, 7), at(3, 13)),
        ("start\ndiagram state", Code::UnknownKind, at(3, 1), at(3, 8)),
        ("action A\nstart", Code::Notation, at(3, 1), at(3, 6)),
        ("start\nobject A", Code::Notation, at(3, 1), at(3, 7)),
        ("fork {", Code::Notation, at(2, 1), at(2, 5)),
        ("start\nstop\naction A", Code::Notation, at(4, 1), at(4, 7)),
        ("start\nif x {\n}", Code::Notation, at(3, 1), at(3, 3)),
        ("start\nswitch {\n}", Code::Notation, at(3, 1), at(3, 7)),
        ("start\nfork {\naction A\n} and {\n}", Code::Notation, at(5, 3), at(5, 6)),
        ("start\nwhile x {\nstop\n}", Code::Notation, at(3, 1), at(3, 6)),
        ("start\nwhile x {\naction A\n}", Code::Notation, at(3, 1), at(3, 6)),
    ];
    for (statements, code, start, end) in cases {
        let error = Document::parse(&format!("diagram activity\n{statements}")).unwrap_err();
        assert_eq!((error.code, error.start, error.end), (code, start, end), "{statements}\n{error}");
    }
}
