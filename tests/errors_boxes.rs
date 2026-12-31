// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Keeps the exact text of the errors in component, package and state diagrams
//! that `errors.rs` and the unit tests leave out, and what the codes say.

use drumlin::{Code, Document, RenderOptions};

/// What `src/syntax` and the statements every kind of box diagram shares report.
const SYNTAX: [(&str, &str); 25] = [
    ("component \"A", "1:11: error: unterminated string"),
    ("component A <<x", "1:13: error: unterminated `<<`"),
    ("component A @", "1:13: error: unexpected character `@`"),
    ("component A as", "1:13: error: expected an alias after `as`"),
    ("component A as {", "1:13: error: expected an alias after `as`"),
    ("component A B", "1:13: error: unexpected `B`"),
    ("component", "1:1: error: expected a name after the keyword"),
    ("component {", "1:11: error: expected a name, found `{`"),
    ("component A\ndiagram", "2:1: error: expected a diagram kind"),
    ("component A\ndiagram {", "2:1: error: expected a diagram kind"),
    ("direction up", "1:1: error: expected `direction right` or `direction down`"),
    ("direction", "1:1: error: expected `direction right` or `direction down`"),
    ("note", "1:1: error: expected a note target"),
    ("component A\nnote A", "2:1: error: expected `note <target>: <text>`"),
    ("component A\nnote A B", "2:1: error: expected `note <target>: <text>`"),
    ("diagram state\nstate \"A", "2:7: error: unterminated string"),
    ("diagram state\nstate A <<x", "2:9: error: unterminated `<<`"),
    ("diagram state\nstate A @", "2:9: error: unexpected character `@`"),
    ("diagram state\nstate A as", "2:9: error: expected an alias after `as`"),
    ("diagram state\nstate A B", "2:9: error: unexpected `B`"),
    ("diagram state\nstate {", "2:7: error: expected a name, found `{`"),
    ("diagram state\nstate A\nstate B as A", "3:7: error: `A` is already declared"),
    ("diagram state\n}", "2:1: error: unmatched `}`"),
    ("diagram state\nstate A {", "2:1: error: missing `}` for `A`"),
    ("diagram state\ndirection up", "2:1: error: expected `direction right` or `direction down`"),
];

const COMPONENT: [(&str, &str); 24] = [
    ("component A { provides IFoo, <<x>> }", "1:30: error: expected an interface name, found <<x>>"),
    ("port p", "1:1: error: `port` belongs inside a component"),
    ("component A { port }", "1:15: error: expected a port name"),
    ("component A { port { }", "1:15: error: expected a port name"),
    ("component A { port p provides }", "1:22: error: expected an interface name"),
    ("component A { port p requires , }", "1:22: error: expected an interface name"),
    ("component A { port p middle }", "1:22: error: unexpected `middle`"),
    ("component A { port p <<x>> }", "1:22: error: unexpected <<x>>"),
    ("component A as x\ncomponent B as x", "2:11: error: `x` is already declared"),
    ("<<x>> A", "1:1: error: unexpected <<x>>"),
    ("{", "1:1: error: unexpected `{`"),
    ("component A }", "1:13: error: unmatched `}`"),
    ("component A\nA", "2:1: error: incomplete statement starting with `A`"),
    ("component A\nA -->", "2:1: error: incomplete statement starting with `A`"),
    ("component A\nA left-of", "2:1: error: incomplete statement starting with `A`"),
    ("component A\ncomponent B\nA --> B extra", "3:9: error: unexpected `extra`"),
    ("component A\ncomponent B\nA beside B", "3:3: error: expected an arrow or layout hint, found `beside`"),
    ("component A { port p }\ncomponent B\nA.q --> B", "3:1: error: `A` has no port `q`"),
    ("component A\nA --> A", "2:1: error: a connector needs two different components"),
    ("component A { port p }\nA --> p", "2:1: error: a connector needs two different components"),
    ("component A\nnote B: x", "2:6: error: unknown element `B`; did you mean `A`?"),
    ("component A\nalign A B", "2:9: error: unknown element `B`; did you mean `A`?"),
    ("component A\nA left-of B", "2:11: error: unknown element `B`; did you mean `A`?"),
    ("component A\nB below A", "2:1: error: unknown element `B`; did you mean `A`?"),
];

const PACKAGE: [(&str, &str); 19] = [
    ("diagram package\nclass A\nclass A", "3:7: error: `A` is already declared"),
    ("diagram package\nclass", "2:1: error: expected a name after the keyword"),
    ("diagram package\nclass A B", "2:9: error: unexpected `B`"),
    ("diagram package\ninterface I {\n}", "2:1: error: only a package can have a `{ }` body"),
    ("diagram package\nenum E {\n}", "2:1: error: only a package can have a `{ }` body"),
    ("diagram package\nA --> A", "2:1: error: unknown element `A`"),
    ("diagram package\nclass A\nA --> A", "3:1: error: a relation needs two different elements"),
    ("diagram package\nclass A\nclass B\nA ..> B <<import>>", "4:9: error: put the stereotype in a label: `A ..> B : <<import>>`"),
    ("diagram package\nclass A\nclass B\nA ..> B x", "4:9: error: unexpected `x`"),
    ("diagram package\nclass A\nA", "3:1: error: incomplete statement starting with `A`"),
    ("diagram package\nclass A\nA --|>", "3:1: error: incomplete statement starting with `A`"),
    ("diagram package\nclass A\nA beside A", "3:3: error: expected an arrow or layout hint, found `beside`"),
    ("diagram package\n<<x>> A", "2:1: error: unexpected <<x>>"),
    ("diagram package\npackage A {", "2:1: error: missing `}` for `A`"),
    ("diagram package\n}", "2:1: error: unmatched `}`"),
    ("diagram package\nnote A: x", "2:6: error: unknown element `A`"),
    ("diagram package\nclass A\nA above B", "3:9: error: unknown element `B`; did you mean `A`?"),
    (
        "diagram package\npackage P { class B }\nB --+ P",
        "3:1: error: `B` is drawn inside `P`, so containment needs no line; declare `B` outside the `P` block",
    ),
    ("diagram package\npackage P { class B }\nP <|-- P", "3:1: error: a relation needs two different elements"),
];

const STATE: [(&str, &str); 57] = [
    ("diagram state\nentry / x", "2:1: error: internal behaviours and internal transitions belong directly inside a `state` block"),
    ("diagram state\ngo / x", "2:1: error: internal behaviours and internal transitions belong directly inside a `state` block"),
    (
        "diagram state\nstate A {\n  region {\n    entry / x\n  }\n}",
        "4:5: error: internal behaviours and internal transitions belong directly inside a `state` block",
    ),
    ("diagram state\nstate A {\n  go [x / y\n}", "3:3: error: a guard needs a closing `]`"),
    (
        "diagram state\nstate A {\n  go [x] y / z\n}",
        "3:3: error: expected `/` before `y / z`; a label has the form `trigger [guard] / effect`",
    ),
    ("diagram state\nregion {", "2:1: error: a `region` belongs directly inside a `state` block"),
    (
        "diagram state\nstate A {\n  state B\n  region { }\n}",
        "4:3: error: `A` already has direct contents, so it cannot also have regions; move them into a `region`",
    ),
    ("diagram state\nstate A {\n  region x\n}", "3:3: error: expected `region \"name\" {` or `region {`"),
    ("diagram state\nstate A {\n  region\n}", "3:3: error: expected `region \"name\" {` or `region {`"),
    ("diagram state\nstate A {\n  region \"a\" \"b\" {\n  }\n}", "3:3: error: expected `region \"name\" {` or `region {`"),
    ("diagram state\nstate A {\n  region {", "3:1: error: missing `}` for ``"),
    ("diagram state\nstate A {\n  region { }\n  state B\n}", "4:9: error: `A` has regions, so this belongs inside a `region` block"),
    ("diagram state\nstate A {\n  region { }\n  choice c\n}", "4:10: error: `A` has regions, so this belongs inside a `region` block"),
    ("diagram state\nstate A {\n  region { }\n  [*] --> A\n}", "4:3: error: `A` has regions, so `[*]` belongs inside a `region` block"),
    ("diagram state\nstate A {\n  region { }\n  B --> C\n}", "4:3: error: `A` has regions, so a new state belongs inside a `region` block"),
    (
        "diagram state\nstate A {\n  region { }\n  [H] --> A\n}",
        "4:3: error: history belongs to a region of a composite state; write it inside the state or `region` block",
    ),
    (
        "diagram state\nstate A {\n  region { }\n}\nB --> A[H]",
        "5:8: error: history belongs to a region of a composite state; write it inside the state or `region` block",
    ),
    ("diagram state\nchoice c x", "2:10: error: unexpected `x`"),
    ("diagram state\nchoice c {\n}", "2:10: error: unexpected `{`"),
    ("diagram state\nchoice", "2:1: error: incomplete statement starting with `choice`"),
    ("diagram state\nchoice {", "2:8: error: expected a name, found `{`"),
    ("diagram state\nstate A {\n  entrypoint e x\n}", "3:16: error: unexpected `x`"),
    ("diagram state\nentrypoint e", "2:1: error: an entry or exit point belongs directly inside a `state` block"),
    ("diagram state\nexitpoint e", "2:1: error: an entry or exit point belongs directly inside a `state` block"),
    (
        "diagram state\nstate A {\n  region {\n    exitpoint e\n  }\n}",
        "4:5: error: an entry or exit point belongs directly inside a `state` block",
    ),
    ("diagram state\nstate A {\n  entrypoint {\n}", "3:14: error: expected a name, found `{`"),
    ("diagram state\nchoice c\nchoice c", "3:8: error: `c` is already declared"),
    ("diagram state\n[x]", "2:1: error: unexpected `[`"),
    ("diagram state\n[*]", "2:1: error: incomplete statement starting with `[`"),
    ("diagram state\n--> A", "2:1: error: unexpected `-->`"),
    ("diagram state\nA", "2:1: error: incomplete statement starting with `A`"),
    ("diagram state\nA -->", "2:3: error: expected a state, `[*]`, `[H]` or `[H*]` after `-->`"),
    ("diagram state\nA <-- }", "2:3: error: expected a state, `[*]`, `[H]` or `[H*]` after `<--`"),
    ("diagram state\nA --> B C", "2:9: error: unexpected `C`"),
    ("diagram state\nA --> B : go [x", "2:9: error: a guard needs a closing `]`"),
    ("diagram state\nA --> B : [x] y", "2:9: error: expected `/` before `y`; a label has the form `trigger [guard] / effect`"),
    ("diagram state\nA left-of", "2:3: error: expected a name after `left-of`"),
    ("diagram state\nstate A\nA left-of B", "3:11: error: unknown element `B`; did you mean `A`?"),
    ("diagram state\nA beside B", "2:3: error: expected an arrow after `A`, found `beside`"),
    ("diagram state\nchoise c\nA --> c", "2:8: error: expected an arrow after `choise`, found `c`; did you mean `choice`?"),
    ("diagram state\nA, B", "2:2: error: expected an arrow after `A`, found `,`"),
    ("diagram state\nnote", "2:1: error: incomplete statement starting with `note`"),
    ("diagram state\nnote A", "2:1: error: expected `note <target>: <text>`"),
    ("diagram state\nnote A: x", "2:6: error: unknown element `A`"),
    ("diagram state\nstate A\nalign A B", "3:9: error: unknown element `B`; did you mean `A`?"),
    (
        "diagram state\n[H] --> A",
        "2:1: error: history belongs to a region of a composite state; write it inside the state or `region` block",
    ),
    ("diagram state\nX[H] --> A", "2:1: error: unknown element `X`; did you mean `A`?"),
    ("diagram state\nchoice c\nA --> c", "2:8: error: choice `c` needs at least one incoming and one outgoing transition"),
    ("diagram state\njunction j\nj --> A", "2:10: error: junction `j` needs at least one incoming and one outgoing transition"),
    ("diagram state\nterminate t\nt --> A", "2:11: error: terminate `t` cannot have outgoing transitions"),
    ("diagram state\nstate X {\n  [H] --> B\n  [H] --> C\n}", "3:3: error: a history pseudostate can have at most one outgoing transition"),
    (
        "diagram state\nstate X {\n  [H*] --> B\n  [H*] --> C\n}",
        "3:3: error: a history pseudostate can have at most one outgoing transition",
    ),
    ("diagram state\nfork f\nchoice c\nA --> f\nf --> B\nf --> c\nc --> D", "3:8: error: a fork segment must target a state"),
    ("diagram state\njoin j\nchoice c\nA --> c\nc --> j\nB --> j\nj --> D", "3:8: error: a join segment must originate from a state"),
    ("diagram state\njoin j\nA --> j : go\nB --> j\nj --> C", "3:1: error: a fork or join segment cannot have a trigger or guard"),
    ("diagram state\nchoice c\nA --> c\nc --> c", "4:1: error: only a state can have a self-transition"),
    (
        "diagram state\nstate S {\n  [H] --> A : go\n}",
        "3:11: error: a transition leaving a pseudostate cannot have a trigger; use `[guard] / effect`",
    ),
];

/// Every statement ends where its grammar ends: what follows is an error, not
/// quietly dropped.
const EXTRA_WORDS: [(&str, &str); 25] = [
    ("diagram component \"T\" component A", "1:23: error: unexpected `component`"),
    ("diagram package \"T\" {\n}", "1:21: error: unexpected `{`"),
    ("diagram state \"T\" state A", "1:19: error: unexpected `state`"),
    ("diagram sequence \"T\" participant A", "1:22: error: unexpected `participant`"),
    ("diagram activity \"T\" start", "1:22: error: unexpected `start`"),
    ("diagram state My Door\nstate A", "1:18: error: unexpected `Door`"),
    ("diagram state <<x>>\nstate A", "1:15: error: unexpected <<x>>"),
    ("direction down x", "1:16: error: unexpected `x`"),
    ("direction right: x", "1:16: error: unexpected label"),
    ("layout longest-path x", "1:21: error: unexpected `x`"),
    ("component A as a as b", "1:18: error: unexpected `as`"),
    ("component A <<x>> <<y>>", "1:19: error: unexpected <<y>>"),
    ("diagram package\nclass A as a as b", "2:14: error: unexpected `as`"),
    ("diagram state\nstate A <<x>> <<y>> {\n}", "2:15: error: unexpected <<y>>"),
    ("diagram sequence\nactor A <<x>> <<y>>", "2:15: error: unexpected <<y>>"),
    ("component A { x", "1:15: error: incomplete statement starting with `x`"),
    ("component A { port p left right }", "1:27: error: unexpected `right`"),
    ("component A\ncomponent B\nA left-of B left-of A", "3:13: error: unexpected `left-of`"),
    ("component A\ncomponent B\nA --> B {\n}", "3:9: error: unexpected `{`"),
    ("component A\nnote A A: x", "2:1: error: expected `note <target>: <text>`"),
    ("diagram package\nclass A\nclass B\nA above B: x", "4:10: error: unexpected label"),
    ("diagram state\nstate A\nstate B\nA below B C", "4:11: error: unexpected `C`"),
    ("diagram state\nstate A\nstate B\nA[H] below B", "4:2: error: unexpected `[`"),
    ("diagram state\nstate A {\n  exitpoint e: x\n}", "3:14: error: unexpected label"),
    ("diagram state\nterminate t <<x>>", "2:13: error: unexpected <<x>>"),
];

/// Where a name belongs, anything else is named in the error.
const NOT_NAMES: [(&str, &str); 17] = [
    ("component A\nA --> {", "2:7: error: expected a name, found `{`"),
    ("component A\n<<x>> --> A", "2:1: error: unexpected <<x>>"),
    ("component A\nA --> --> B", "2:7: error: expected a name, found `-->`"),
    ("component A\nA --> : go", "2:7: error: expected a name, found label"),
    ("component A\nA left-of <<x>>", "2:11: error: expected a name, found <<x>>"),
    ("component A\nalign A {", "2:9: error: expected a name, found `{`"),
    ("component A\nalign A --> B", "2:9: error: expected a name, found `-->`"),
    ("component A\nalign: x", "2:6: error: expected a name, found label"),
    ("component A\nnote ,: x", "2:6: error: expected a name, found `,`"),
    ("diagram package\nclass A\nA ..> , <<use>>", "3:7: error: expected a name, found `,`"),
    ("diagram package\nclass A\nA below {", "3:9: error: expected a name, found `{`"),
    ("diagram state\nstate A\nA left-of {", "3:11: error: expected a name, found `{`"),
    ("diagram state\nstate A\nA left-of [H]", "3:11: error: expected a name, found `[`"),
    ("diagram state\nstate A\n[*] left-of A", "3:1: error: expected a name, found `[`"),
    ("diagram state\nstate A {\n  [H] A\n}", "3:7: error: expected an arrow after `[H]`, found `A`"),
    ("diagram state\n[*] A", "2:5: error: expected an arrow after `[*]`, found `A`"),
    ("diagram state\n[H*]: x", "2:5: error: expected an arrow after `[H*]`, found label"),
];

fn check_all(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(drumlin::check(source).unwrap_err(), *expected, "{source}");
    }
}

#[test]
fn shared_statements() {
    check_all(&SYNTAX);
}

#[test]
fn words_after_a_statement() {
    check_all(&EXTRA_WORDS);
}

#[test]
fn something_else_where_a_name_belongs() {
    check_all(&NOT_NAMES);
}

#[test]
fn component_diagrams() {
    check_all(&COMPONENT);
}

#[test]
fn package_diagrams() {
    check_all(&PACKAGE);
}

#[test]
fn state_diagrams() {
    check_all(&STATE);
}

/// Asserts the code of each source's error, with the text it points at.
fn check_codes(code: Code, cases: &[(&str, &str)]) {
    for (source, at) in cases {
        let error = Document::parse(source).unwrap_err();
        assert_eq!(error.code, code, "{source}: {error}");
        let (start, end) = (error.start.unwrap(), error.end.unwrap());
        let line = source.lines().nth(start.line - 1).unwrap();
        let found: String = line.chars().skip(start.column - 1).take(end.column - start.column).collect();
        assert_eq!(found, *at, "{source}: {error}");
    }
}

/// `Notation` is for what can be read but means nothing in UML, `Syntax` for
/// what cannot be read.
#[test]
fn codes_tell_bad_grammar_from_bad_uml() {
    check_codes(
        Code::Notation,
        &[
            ("provides IFoo", "provides"),
            ("port p", "port"),
            ("component A { port p }\nA --> p", "A"),
            ("diagram package\nclass A\nA --> A", "A"),
            ("diagram package\npackage P { class B }\nB --+ P", "B"),
            ("diagram state\nregion {", "region"),
            ("diagram state\nentrypoint e", "entrypoint"),
            ("diagram state\nstate A {\n  region { }\n  state B\n}", "B"),
        ],
    );
    check_codes(
        Code::Syntax,
        &[
            ("component A { port p middle }", "middle"),
            ("component A\nA beside A", "beside"),
            ("diagram package\nclass A {\n}", "class"),
            ("diagram state\nA -> B", "->"),
        ],
    );
    check_codes(Code::UnknownName, &[("component A { port p }\ncomponent B\nA.q --> B", "A.q")]);
}

/// The rules of clause 14 that need the whole diagram point at a statement.
#[test]
fn state_machine_rules_are_notation() {
    let broken = [
        "fork f\nA --> f\nf --> B",
        "choice c\nA --> c\nc --> B : go",
        "choice c\nA --> c\nc --> c",
        "[*] --> A\n[*] --> B",
        "[H] --> A",
        "entry / x",
    ];
    for source in broken {
        assert_eq!(Document::parse(&format!("diagram state\n{source}")).unwrap_err().code, Code::Notation, "{source}");
    }
    assert_eq!(Document::parse("diagram state\nA --> B : go [x").unwrap_err().code, Code::Syntax);
}

#[test]
fn align_takes_commas() {
    for kind in ["component\ncomponent A\ncomponent B", "package\nclass A\nclass B", "state\nstate A\nstate B"] {
        let drawn = |hint: &str| drumlin::render(&format!("diagram {kind}\nA --> B\n{hint}")).unwrap();
        assert_eq!(drawn("align A, B"), drawn("align A B"));
        assert_ne!(drawn("align A, B"), drawn(""));
    }
}

/// Outside a label, `;` separates statements in each of the three kinds.
#[test]
fn semicolons_separate_statements() {
    let drawn = |source: &str| drumlin::render(source).unwrap();
    assert_eq!(
        drawn("component A { port p provides I; port q }; component B;; A.q --> B : a; b"),
        drawn("component A {\nport p provides I\nport q\n}\ncomponent B\nA.q --> B : a; b")
    );
    assert_eq!(drawn("diagram component \"T\"; component A"), drawn("diagram component \"T\"\ncomponent A"));
    assert_eq!(
        drawn("diagram package; class A; package P { class B; class C }; A --> B : a; b"),
        drawn("diagram package\nclass A\npackage P {\nclass B\nclass C\n}\nA --> B : a; b")
    );
    assert_eq!(drawn("diagram state; state A; A --> B : a; b"), drawn("diagram state\nstate A\nA --> B : a; b"));
    assert_eq!(drumlin::check("component A; component A").unwrap_err(), "1:24: error: `A` is already declared");
}

/// Whatever is lost, doubled or misplaced, a source is drawn or rejected at a
/// position inside it, and never crashes. The sources are the same on every run.
#[test]
fn damaged_sources_never_crash() {
    const SOURCES: [&str; 3] = [
        "diagram component \"T\"\ndirection down\npackage P {\ncomponent A as a <<s>> { port p left provides I ; requires J, K }\ncomponent \"B b\" { port q requires I }\n}\na --> \"B b\" : go // now\na.p ..> q\nalign a, \"B b\"\nnote a: text # c",
        "diagram package\npackage P { class A <<abstract>>; enum E }\ninterface I as i\nA ..|> i\nE --> A : <<use>>\ni +-- E\ni above P\nalign P i\nnote i: text",
        "diagram state \"T\"\n[*] --> A\nstate A {\nentry / x\ngo [n > 1] / y //c\n[*] --> B\nB --> C : t [g] / e\n[H*]\n} //c\nstate R {\nregion \"r\" { [*] --> D ; D --> D }\nregion { state E }\n}\nchoice c\nA --> c\nc --> A[H] : [x]\nc --> [*]\nA left-of R",
    ];
    const WORDS: [&str; 36] = [
        "component",
        "package",
        "class",
        "state",
        "region",
        "port",
        "provides",
        "note",
        "align",
        "left-of",
        "choice",
        "fork",
        "diagram",
        "layout",
        "style",
        "as",
        "A",
        "B",
        "\"\"",
        "\"",
        "<<s>>",
        "<<",
        "{",
        "}",
        ";",
        ",",
        "[*]",
        "[H]",
        "A[H]",
        "-->",
        "<--",
        "--",
        ": x [y",
        "/",
        "//c",
        "\u{e9}@",
    ];
    for source in SOURCES {
        assert_eq!(drumlin::check(source), Ok(()), "{source}");
    }
    let mut seed = 1u64;
    let mut pick = |below: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % below
    };
    let mut drawn = 0;
    for round in 0..3000 {
        let mut lines: Vec<Vec<&str>> = SOURCES[round % 3].lines().map(|line| line.split(' ').collect()).collect();
        for _ in 0..=pick(3) {
            let at = pick(lines.len());
            let line = &mut lines[at];
            let word = pick(line.len());
            match pick(4) {
                0 => drop(line.remove(word)),
                1 => line.insert(word, WORDS[pick(WORDS.len())]),
                2 => line[word] = WORDS[pick(WORDS.len())],
                _ => line.truncate(word),
            }
            lines[at].push("");
        }
        let source = lines.iter().map(|line| line.join(" ")).collect::<Vec<_>>().join("\n");
        match Document::parse(&source) {
            Ok(document) => {
                document.render(&RenderOptions::default()).unwrap();
                drawn += 1;
            }
            Err(error) => {
                let start = error.start.unwrap();
                let line = source.lines().nth(start.line - 1).unwrap_or_else(|| panic!("{error}: {source}"));
                assert!(start.column <= line.chars().count().max(1), "{error}: {source}");
            }
        }
    }
    assert!(drawn > 200, "only {drawn} drawn");
}
