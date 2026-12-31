// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

use drumlin::{Document, RenderOptions};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

/// One line per (name, description), the first marked as the default.
fn listed(entries: &[(&str, &str)]) -> String {
    let lines: Vec<String> = entries
        .iter()
        .enumerate()
        .map(|(i, (name, about))| format!("  {name:16} {about}{}", if i == 0 { " (default)" } else { "" }))
        .collect();
    lines.join("\n")
}

fn usage() -> String {
    format!(
        "usage:
  drumlin render <input.uml> [-o <output.svg>] [--layout <engine>] [--style <name>]   render to SVG (stdout by default)
  drumlin check <input.uml> [--layout <engine>] [--style <name>]                      validate only
  drumlin --help | --version
layout engines, for component, package and state diagrams (--layout wins over a `layout` statement):
{}
styles, for every diagram kind (--style wins over a `style` statement):
{}",
        listed(&drumlin::layout_engines()),
        listed(&drumlin::styles())
    )
}

fn main() -> ExitCode {
    // A path that is not UTF-8 is still a path; any other such argument is unknown.
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            // With stderr closed there is nobody to tell; the exit code still says it.
            let _ = writeln!(io::stderr(), "{message}");
            ExitCode::FAILURE
        }
    }
}

/// What follows the command: the input path, `-o <path>` (render only),
/// `--layout <engine>` and `--style <name>`, in any order.
#[derive(Default)]
struct Args {
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    options: drumlin::Options,
}

fn parse_args(command: &str, rest: &[OsString]) -> Result<Args, String> {
    let mut parsed = Args::default();
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let mut value = |what: &str| rest.next().ok_or_else(|| format!("error: {} needs {what}", arg.to_string_lossy()));
        match arg.to_str() {
            Some("-o") if command == "render" => parsed.output = Some(value("a path")?.into()),
            Some("--layout") => parsed.options.layout = Some(value("an engine name")?.to_string_lossy().into_owned()),
            Some("--style") => parsed.options.style = Some(value("a style name")?.to_string_lossy().into_owned()),
            _ if parsed.input.is_none() && !arg.to_string_lossy().starts_with('-') => parsed.input = Some(arg.into()),
            _ => return Err(format!("error: unknown argument `{}`\n{}", arg.to_string_lossy(), usage())),
        }
    }
    Ok(parsed)
}

/// Writes to stdout. A reader that closes the pipe early, as `head` does, has
/// all it wants, so that is not an error.
fn print(text: &str) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    match stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(format!("stdout: error: {e}")),
        _ => Ok(()),
    }
}

fn run(args: &[OsString]) -> Result<(), String> {
    let Some((command, rest)) = args.split_first() else {
        return Err(usage());
    };
    let command = match command.to_string_lossy().as_ref() {
        "render" => "render",
        "check" => "check",
        "help" | "--help" | "-h" => return print(&format!("{}\n", usage())),
        "--version" | "-V" => return print(&format!("drumlin {}\n", env!("CARGO_PKG_VERSION"))),
        other => return Err(format!("error: unknown command `{other}`\n{}", usage())),
    };
    if rest.iter().any(|arg| arg == "--help" || arg == "-h") {
        return print(&format!("{}\n", usage()));
    }
    let parsed = parse_args(command, rest)?;
    let Some(input) = parsed.input else {
        return Err(usage());
    };
    let options = RenderOptions::try_from(&parsed.options).map_err(|e| e.to_string())?;
    let path = input.display();
    let source = std::fs::read_to_string(&input).map_err(|e| format!("{path}: error: {e}"))?;
    let document = Document::parse(&source).map_err(|e| format!("{path}:{e}"))?;
    if command == "check" {
        return document.validate(&options).map_err(|e| format!("{path}:{e}"));
    }
    let drawing = document.render(&options).map_err(|e| format!("{path}:{e}"))?;
    for warning in drawing.warnings {
        let place = if warning.start.is_some() { format!("{path}:") } else { String::new() };
        let _ = writeln!(io::stderr(), "{place}{warning}");
    }
    match parsed.output {
        Some(out) => std::fs::write(&out, drawing.svg).map_err(|e| format!("{}: error: {e}", out.display())),
        None => print(&drawing.svg),
    }
}
