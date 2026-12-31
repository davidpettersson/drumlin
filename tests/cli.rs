// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! The command line: what goes to stdout and stderr, and the exit code.

use std::path::PathBuf;
use std::process::{Command, Output};

fn drumlin(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_drumlin")).args(args).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap()
}

/// (exit code, stdout, stderr)
fn run(args: &[&str]) -> (i32, String, String) {
    let out = drumlin(args);
    (out.status.code().expect("an exit code"), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

/// A path for a file of this test run.
fn scratch(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

const SIMPLE: &str = "examples/simple.uml";

#[test]
fn render_writes_the_drawing_to_stdout_or_a_file() {
    let (code, drawing, messages) = run(&["render", SIMPLE]);
    assert_eq!((code, messages.as_str()), (0, ""));
    assert!(drawing.starts_with("<svg") && drawing.ends_with("</svg>\n"));
    let out = scratch("simple.svg");
    assert_eq!(run(&["render", SIMPLE, "-o", out.to_str().unwrap()]), (0, String::new(), String::new()));
    assert_eq!(std::fs::read_to_string(out).unwrap(), drawing);
}

#[test]
fn a_style_and_an_engine_can_be_chosen_in_any_order() {
    let plain = run(&["render", "--style", "plain", SIMPLE, "--layout", "network-simplex"]);
    assert_eq!(plain.0, 0);
    assert_ne!(plain.1, run(&["render", SIMPLE]).1);
}

#[test]
fn check_is_silent_on_a_valid_file() {
    assert_eq!(run(&["check", SIMPLE]), (0, String::new(), String::new()));
}

#[test]
fn a_source_error_names_the_file_and_the_position() {
    let bad = scratch("bad.uml");
    std::fs::write(&bad, "component A\nA --> Aa").unwrap();
    let path = bad.to_str().unwrap();
    let expected = (1, String::new(), format!("{path}:2:7: error: unknown element `Aa`; did you mean `A`?\n"));
    assert_eq!(run(&["check", path]), expected);
    assert_eq!(run(&["render", path]), expected);
}

#[test]
fn wrong_arguments_fail_with_a_message() {
    for (args, start) in [
        (&["render", SIMPLE, "--style", "sketch"][..], "error: unknown style `sketch`"),
        (&["render", SIMPLE, "--layout", "dot"], "error: unknown layout engine `dot`"),
        (&["render", SIMPLE, "-o"], "error: -o needs a path"),
        (&["check", SIMPLE, "--layout"], "error: --layout needs an engine name"),
        (&["check", SIMPLE, "--style"], "error: --style needs a style name"),
        (&["check", SIMPLE, "-o", "x.svg"], "error: unknown argument `-o`"),
        (&["render", SIMPLE, SIMPLE], "error: unknown argument `examples/simple.uml`"),
        (&["draw", SIMPLE], "error: unknown command `draw`"),
        (&["render"], "usage:"),
        (&[], "usage:"),
    ] {
        let (code, out, messages) = run(args);
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}");
        assert!(messages.starts_with(start), "{args:?}: {messages}");
    }
}

#[test]
fn a_missing_file_is_an_error_with_its_path() {
    let (code, _, messages) = run(&["render", "no-such-file.uml"]);
    assert_eq!(code, 1);
    assert!(messages.starts_with("no-such-file.uml: error: "), "{messages}");
}
