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
        (&["draw"], "error: unknown command `draw`"),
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

#[test]
fn help_and_version_are_answers_not_errors() {
    for args in [&["--help"][..], &["-h"], &["help"], &["render", "--help"], &["check", SIMPLE, "-h"]] {
        let (code, out, messages) = run(args);
        assert_eq!((code, messages.as_str()), (0, ""), "{args:?}");
        assert!(out.starts_with("usage:") && out.contains("longest-path") && out.contains("lettering"), "{out}");
    }
    assert_eq!(run(&["--version"]), (0, format!("drumlin {}\n", env!("CARGO_PKG_VERSION")), String::new()));
}

/// `drumlin render big.uml | head -1` ends quietly.
#[test]
fn a_reader_that_stops_early_is_not_an_error() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_drumlin"))
        .args(["render", "examples/orders.uml"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!((out.status.code(), String::from_utf8(out.stderr).unwrap().as_str()), (Some(0), ""));
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_is_an_error_not_a_crash() {
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let args = ["render", SIMPLE];
    let child = Command::new(env!("CARGO_BIN_EXE_drumlin")).args(args).current_dir(env!("CARGO_MANIFEST_DIR")).stdout(full).output();
    let out = child.unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr).unwrap().starts_with("stdout: error: "));
}

#[cfg(target_os = "linux")]
#[test]
fn an_argument_that_is_not_utf8_is_an_error_not_a_crash() {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::OsStr::from_bytes(b"no-such-\xff.uml");
    let out = Command::new(env!("CARGO_BIN_EXE_drumlin")).arg("check").arg(name).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr).unwrap().contains(": error: "));
}
