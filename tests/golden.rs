// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Golden-file test. Every `tests/golden/<kind>/<name>.uml` must render to exactly
//! the bytes in its sibling `<name>.svg`. Set `DRUMLIN_BLESS=1` to rewrite the files.
//!
//! The `plain` and `lettering` styles have their own expected drawings: every
//! `tests/style/<style>/<name>.uml` renders with `--style <style>` to the
//! bytes of its sibling `<name>.svg`. The drawings in `examples/`, which the README
//! shows, must be current as well. `DRUMLIN_BLESS=1` rewrites all of these.

use std::fs;
use std::path::{Path, PathBuf};

/// Whether this run rewrites the expected drawings (`DRUMLIN_BLESS=1`).
fn bless() -> bool {
    std::env::var("DRUMLIN_BLESS").is_ok_and(|v| v == "1")
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    entries
}

const DEFAULT: drumlin::Options = drumlin::Options { layout: None, style: None };

/// Returns a description of the mismatch, or `None` when the case passes.
fn check_case(input: &Path, options: &drumlin::Options, bless: bool) -> Option<String> {
    let source = fs::read_to_string(input).unwrap();
    let expected_path = input.with_extension("svg");
    let actual = match drumlin::render_with(&source, options) {
        Ok(svg) => svg,
        Err(message) => return Some(format!("{}: {message}", input.display())),
    };
    if bless {
        fs::write(&expected_path, actual).unwrap();
        return None;
    }
    match fs::read_to_string(&expected_path) {
        Ok(expected) if expected == actual => None,
        Ok(_) => Some(format!("{}: output differs from golden file", input.display())),
        Err(e) => Some(format!("{}: {e}", expected_path.display())),
    }
}

/// The mismatches between the `.uml` files of `folder` drawn with `options` and
/// their `.svg` siblings, and how many files there are.
fn compare_folder(folder: &str, options: &drumlin::Options) -> (usize, Vec<String>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
    let cases: Vec<PathBuf> = sorted_entries(&root).into_iter().filter(|path| path.extension().is_some_and(|e| e == "uml")).collect();
    (cases.len(), cases.iter().filter_map(|case| check_case(case, options, bless())).collect())
}

#[test]
fn golden_files_match() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let kinds = sorted_entries(&root).into_iter().filter(|path| path.is_dir());
    let folders = kinds.map(|kind| compare_folder(&format!("tests/golden/{}", kind.file_name().unwrap().to_string_lossy()), &DEFAULT));
    let (counts, failures): (Vec<usize>, Vec<Vec<String>>) = folders.unzip();
    let (count, failures) = (counts.iter().sum::<usize>(), failures.concat());
    assert!(count > 0, "no golden cases found");
    assert!(failures.is_empty(), "{} of {count} golden cases failed:\n{}", failures.len(), failures.join("\n"));
}

/// The drawings the README shows are what drumlin draws today.
#[test]
fn the_example_drawings_are_current() {
    let (count, failures) = compare_folder("examples", &DEFAULT);
    assert!(count >= 5, "an example for every kind");
    assert!(failures.is_empty(), "stale example drawings:\n{}", failures.join("\n"));
}

fn style_draws_as_expected(style: &str, least: usize) {
    let options = drumlin::Options { style: Some(style.to_string()), ..DEFAULT };
    let (count, failures) = compare_folder(&format!("tests/style/{style}"), &options);
    assert!(count >= least, "{style} fixtures for every kind");
    assert!(failures.is_empty(), "{style} style differs from the fixtures:\n{}", failures.join("\n"));
}

#[test]
fn the_plain_style_draws_as_expected() {
    style_draws_as_expected("plain", 5);
}

/// A fixture for every kind and the text case.
#[test]
fn the_lettering_style_draws_as_expected() {
    style_draws_as_expected("lettering", 6);
}
