// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Keeps the exact text of the sequence parser's errors, beside the ones the
//! documentation shows (`tests/errors.rs`).

/// Statements at fault, each after a header and the participants `A` and `B`,
/// so the first of them is on line 4.
const CASES: [(&str, &str); 77] = [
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
    // `create`.
    ("create C", "4:1: error: `create` outside a block has no sender; write `<sender> -> new <name>`"),
    ("A -> B {\n  create", "5:3: error: expected a name after `create`"),
    ("A -> B {\n  create , : x", "5:10: error: expected a name, found `,`"),
    ("A -> B {\n  create C D", "5:12: error: unexpected `D`"),
    ("A -> B {\n  create A", "5:10: error: `A` is already declared"),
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
    ("ref A : x", "4:1: error: expected `ref over <participant>[, <participant>]: <name>`"),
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
