// Copyright 2026 Joseph Anthony Abbott III
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Project automation for the Cargobay repository: the checks behind
//! `cargo xtask ci`, `cargo xtask golden`, which compares the golden
//! frames, `cargo xtask fuzz-smoke`, `cargo xtask site`, which builds the
//! demo page, `cargo xtask bench`, which runs the benchmarks, and `cargo
//! xtask theme`, which checks the themes' contrast. Later roadmap tasks add
//! tool descriptors and packaging.
//!
//! Specification: `docs/04-quality.md` → "`xtask` checks". Run it as
//! `cargo xtask <command>`; `cargo xtask --help` lists the commands.
//!
//! Ported in part from Nadir's `xtask` (same owner); each ported file says
//! so in its header. Cargobay does not depend on Nadir.
//!
//! # What this tool may do
//!
//! `xtask` is dev-only tooling (layer 6 in `docs/01-architecture.md`): it
//! is never shipped in Cargobay, and it never uploads, publishes, signs,
//! reads secrets or calls the network (`docs/04-quality.md`). The files it
//! writes in the repository are the generated Unicode tables, with `cargo
//! xtask ucd` (without `--check`), and the golden references of the scenes
//! that `cargo xtask golden --bless` names; `golden` writes its images into
//! `target/golden`, and `cargo xtask site` writes the demo page into
//! `target/site`, or the directory `--out` names.
//!
//! The one outside program it starts is `cargo`, which `cargo xtask ci`
//! exists to run (`cargo fmt`, clippy, the tests, `cargo metadata`, `cargo
//! locate-project`), `cargo xtask golden`, which `ci` runs too (`cargo
//! test` of each drawing crate's golden scenes, ADR-0044), `cargo xtask
//! fuzz-smoke` (`cargo test` of each fuzz target, ADR-0027), `cargo xtask
//! site`, which runs the gate's
//! steps and `cargo run --example` of two examples (ADR-0030), and `cargo
//! xtask bench`, which runs `cargo run --release --quiet -p cargobay-bench`
//! with every argument after `bench` (ADR-0035); it reads the
//! commit's facts from the environment or from `.git`, and never runs
//! `git`. That is the documented role of `xtask`, so it spawns
//! cargo itself, with `std::process::Command`, rather than through
//! `cargobay-toolchain` (`AGENTS.md` rule 2), which manages the tools
//! Cargobay drives and which the dependency matrix does not let `xtask`
//! use. The cargo it runs is the one running it (the `CARGO` environment
//! variable), or `cargo` on the `PATH`. Every spawn is an argument vector,
//! never a shell; standard input is closed; and `CARGO_NET_OFFLINE=true` is
//! set in the child's environment, with `CARGO_TERM_COLOR=never` for the
//! children whose output it reads (`cargo metadata`, `cargo
//! locate-project`). `ci` compiles nothing (no clippy, no tests) once
//! `deps` has failed, so it never runs the build scripts of a graph it
//! rejected.
//!
//! # Exit status
//!
//! 0 when every check that ran passed, 1 when a check failed or could not
//! run (including a command that is not implemented yet), 2 when the
//! command line was not understood. `bench` parses no argument of its own:
//! it exits 0 when its child succeeded and 1 otherwise.

mod bench;
mod cargo;
mod check;
mod crates;
mod deps;
mod error;
mod features;
mod fuzz;
mod golden;
mod headers;
mod layers;
mod lexer;
mod matrix;
mod metadata;
mod site;
mod theme;
mod ucd;
mod unsafe_audit;
mod walk;
mod workflows;

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cargobay_core::CoreError;
use cargobay_core::cli::Args;

use crate::check::{CI, COMMANDS, LATER};
use crate::error::Error;

/// The exit code for a command line that was not understood.
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    // An argument that is not valid Unicode has its invalid parts replaced
    // with U+FFFD, as `Args::from_env` does.
    let command_line = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let result = dispatch(
        command_line,
        &repository_root(),
        &mut io::stdout(),
        bench::run,
    );
    exit(result, &mut io::stderr())
}

/// Runs `command_line`, the arguments without the program's name, on the
/// repository at `default_root`: `bench`, with every argument after it
/// passed on unchanged, through `bench` (`--help` and `--root` included,
/// which go to `cargobay-bench`), and any other command through [`run`].
/// Returns whether it passed.
fn dispatch(
    command_line: Vec<String>,
    default_root: &Path,
    out: &mut dyn Write,
    bench: fn(&Path, &[String]) -> Result<bool, Error>,
) -> Result<bool, Error> {
    if let Some(rest) = bench::arguments(&command_line) {
        return bench(default_root, rest);
    }
    let args = Args::new(command_line).map_err(|error| Error::Usage(error.to_string()))?;
    run(args, default_root, out)
}

/// Turns the result of [`run`] into the exit status, writing any error to
/// `err`.
fn exit(result: Result<bool, Error>, err: &mut dyn Write) -> ExitCode {
    // If standard error is closed, there is nobody left to tell; the exit
    // status still says what happened.
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error @ Error::Usage(_)) => {
            let message = error.to_string();
            let _ = writeln!(err, "xtask: {}\n\n{}", check::printable(&message), usage());
            ExitCode::from(EXIT_USAGE)
        }
        Err(error) => {
            let _ = writeln!(err, "xtask: {}", check::printable(&error.to_string()));
            ExitCode::FAILURE
        }
    }
}

/// Runs the command that `args` names on the repository at `default_root`,
/// or at `--root DIR`, made absolute ([`absolute_root`]). Returns whether it
/// passed.
fn run(mut args: Args, default_root: &Path, out: &mut dyn Write) -> Result<bool, Error> {
    let usage_error = |error: CoreError| Error::Usage(error.to_string());
    let command = args.subcommand();
    if args.flag("--help") || args.flag("-h") || command.as_deref() == Some("help") {
        out.write_all(usage().as_bytes()).map_err(Error::Output)?;
        out.flush().map_err(Error::Output)?;
        return Ok(true);
    }
    let root = match args.value("--root").map_err(usage_error)? {
        Some(dir) => PathBuf::from(dir),
        None => default_root.to_path_buf(),
    };
    let Some(command) = command else {
        args.finish().map_err(usage_error)?;
        return Err(Error::Usage("no command given".to_string()));
    };
    // A later command fails as not implemented whatever its options, so
    // that `cargo xtask package linux` says what is missing.
    if let Some(later) = LATER.iter().find(|later| later.name == command) {
        return Err(Error::NotImplemented {
            command: later.name,
            task: later.task,
        });
    }
    if command == "fuzz-smoke" {
        let options = fuzz::Options::parse(&mut args, fuzz::TARGETS, fuzz::clock_seed)?;
        if let Some(argument) = args.finish().map_err(usage_error)?.first() {
            return Err(Error::Usage(format!(
                "`fuzz-smoke` takes only options, but got `{argument}`"
            )));
        }
        let root = absolute_root(&root)?;
        let passed = fuzz::run(&options, fuzz::TARGETS, &root, out)?;
        out.flush().map_err(Error::Output)?;
        return Ok(passed);
    }
    if command == "site" {
        return site::command(args, &root, out);
    }
    if command == golden::NAME {
        let bless = golden::parse(args)?;
        let root = absolute_root(&root)?;
        return golden::command(&bless, &root, out);
    }
    // Only `ucd`, `fuzz-smoke`, `site` and `golden` take options of their
    // own; for any other command `--check` is left for `finish` to reject.
    let check_only = command == "ucd" && args.flag("--check");
    let extra = args.finish().map_err(usage_error)?;
    if let Some(argument) = extra.first() {
        return Err(Error::Usage(format!(
            "`{command}` takes no arguments, but got `{argument}`"
        )));
    }
    let root = absolute_root(&root)?;
    let passed = if command == "ci" {
        check::run_ci(CI, LATER, &root, out)
    } else if command == "ucd" && !check_only {
        check::run_one(&check::UCD_WRITE, &root, out)
    } else if let Some(check) = COMMANDS.iter().find(|check| check.name == command) {
        check::run_one(check, &root, out)
    } else {
        return Err(Error::Usage(format!("unknown command `{command}`")));
    };
    let passed = passed.map_err(Error::Output)?;
    out.flush().map_err(Error::Output)?;
    Ok(passed)
}

/// `root` made absolute against the current directory, before any check
/// uses it: the cargo children run in the root and are given paths that
/// start with it, so a relative root (other than `.`) would name the wrong
/// place for them. `..` and links are left as they are.
///
/// # Errors
///
/// [`Error::Usage`] for an empty root (`--root=`); [`Error::Read`] if the
/// current directory cannot be read.
fn absolute_root(root: &Path) -> Result<PathBuf, Error> {
    if root.as_os_str().is_empty() {
        return Err(Error::Usage(
            "option `--root` needs a directory, not an empty value".to_string(),
        ));
    }
    std::path::absolute(root).map_err(|source| Error::Read {
        path: root.to_path_buf(),
        source,
    })
}

/// The repository root: the directory above this crate's manifest.
fn repository_root() -> PathBuf {
    let xtask = Path::new(env!("CARGO_MANIFEST_DIR"));
    xtask.parent().unwrap_or(xtask).to_path_buf()
}

/// The text of `--help`.
fn usage() -> String {
    let mut text = String::from(
        "Usage: cargo xtask <command> [--root DIR]\n\
         \n\
         Commands:\n",
    );
    let ci_steps: Vec<&str> = CI.iter().map(|check| check.name).collect();
    let ci_about = format!(
        "Run {} in that order, keeping going after a failure (but compiling nothing once deps \
         has failed)",
        ci_steps.join(", ")
    );
    let fuzz_about = format!(
        "Run each fuzz target for --secs (default {}) with mutated inputs; fail on a panic, a \
         hang, over-allocation or a death",
        fuzz::DEFAULT_SECS
    );
    let golden_about = format!(
        "{}; --bless NAME... writes the references of the scenes named",
        check::GOLDEN.about
    );
    let commands = [("ci", ci_about.as_str())]
        .into_iter()
        .chain(COMMANDS.iter().map(|check| (check.name, check.about)))
        .chain([(golden::NAME, golden_about.as_str())])
        .chain([
            ("fuzz-smoke", fuzz_about.as_str()),
            (
                "site",
                "Build the demo page into target/site, or --out DIR: run the gate as ci does \
                 and two examples, then fill site/ (not a step of ci)",
            ),
            (
                bench::NAME,
                "Build cargobay-bench in release and run its suites, passing every argument \
                 after bench on: [FILTER] [--save --machine NAME]; bench --help lists the \
                 suites (not a step of ci)",
            ),
        ]);
    // Writing to a `String` cannot fail.
    for (name, about) in commands {
        let _ = writeln!(text, "  {name:<12}  {about}");
    }
    text.push_str("\nNot yet implemented:\n");
    for later in LATER {
        let _ = writeln!(text, "  {:<12}  {}", later.name, later.task);
    }
    text.push_str(
        "\nOptions:\n  \
         --root DIR    Check the repository at DIR instead of this one (for xtask's own tests)\n  \
         --check       ucd only: compare the tables instead of writing them\n  \
         --secs N      fuzz-smoke only: fuzz each target for N seconds\n  \
         --target T    fuzz-smoke only: fuzz only the target T\n  \
         --seed S      fuzz-smoke only: the seed of the inputs (decimal or 0x hex; default: \
         from the clock)\n  \
         --replay      fuzz-smoke only: save each input before it runs and check memory after \
         each, to name the one that kills the process or reserves too much\n  \
         --out DIR     site only: build the page into DIR, which is new, empty or made by an \
         earlier run\n  \
         --bless NAME...  golden only: write the references of the scenes named, from what \
         they drew, once their images in target/golden have been looked at\n  \
         --help        Show this text\n\
         \n\
         Exit status: 0 if every check passed, 1 if a check failed or could not run,\n\
         2 if the command line was not understood. bench exits 0 if cargobay-bench\n\
         succeeded and 1 otherwise, a bad argument to it included.\n",
    );
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a command line that must be rejected, and returns the message.
    fn usage_error(args: &[&str]) -> String {
        let mut out = Vec::new();
        let args = Args::new(args.iter().copied()).expect("within the limits");
        match run(args, Path::new("."), &mut out) {
            Err(Error::Usage(message)) => {
                assert_eq!(out, b"", "a rejected command line printed something");
                message
            }
            other => panic!("expected a usage error, got {other:?}"),
        }
    }

    #[test]
    fn help_lists_every_command() {
        for help in [&["--help"][..], &["-h"], &["help"], &["deps", "--help"]] {
            let mut out = Vec::new();
            let args = Args::new(help.iter().copied()).unwrap();
            assert!(run(args, Path::new("."), &mut out).unwrap());
            assert_eq!(String::from_utf8(out).unwrap(), usage());
        }
        let text = usage();
        for name in [
            "ci",
            "deps",
            "layers",
            "crates",
            "features",
            "unsafe-audit",
            "headers",
            "workflows",
            "tools",
            "theme",
            "ucd",
            "golden",
            "fuzz-smoke",
            "site",
            "bench",
            "package",
        ] {
            assert!(
                text.lines()
                    .any(|line| line.starts_with(&format!("  {name} "))),
                "`{name}` is missing from:\n{text}"
            );
        }
        assert!(text.contains(
            "  ci            Run deps, fmt, clippy, test, golden, layers, crates, features, \
             unsafe-audit, headers, workflows, ucd, theme in that order"
        ));
        // `golden` is implemented (roadmap M2.4), and a step of `ci`.
        assert!(
            text.contains(
                "\n  golden        Draw the golden scenes (cargo test of each drawing crate's \
                 tests/golden.rs) and compare each with tests/golden/<scene>.qoi; --bless \
                 NAME... writes the references of the scenes named\n"
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "\n  --bless NAME...  golden only: write the references of the scenes named"
            ),
            "{text}"
        );
        assert!(text.contains(
            "  ucd           the Unicode tables of text and regex are what the files in their \
             ucd/18.0.0 generate (without --check: write them)\n"
        ));
        assert!(
            text.contains(
                "\n  --check       ucd only: compare the tables instead of writing them\n"
            )
        );
        // `ucd` and `fuzz-smoke` are implemented: neither is listed as not
        // yet implemented.
        let later = text
            .split("\nNot yet implemented:\n")
            .nth(1)
            .and_then(|rest| rest.split("\nOptions:\n").next())
            .unwrap();
        assert!(!later.contains("ucd"), "{later}");
        assert!(!later.contains("fuzz-smoke"), "{later}");
        assert!(!later.contains("golden"), "{later}");
        assert!(
            text.contains("\n  --secs N      fuzz-smoke only: fuzz each target for N seconds\n"),
            "{text}"
        );
        assert!(
            text.contains("\n  --replay      fuzz-smoke only: "),
            "{text}"
        );
        assert!(text.contains("  tools         roadmap M5.1\n"));
        assert!(
            text.contains("\n  site          Build the demo page into target/site, or --out DIR"),
            "{text}"
        );
        assert!(
            text.contains("\n  --out DIR     site only: build the page into DIR"),
            "{text}"
        );
        assert!(!later.contains("site"), "{later}");
        // `bench` is implemented (roadmap M1.9), and not a step of `ci`.
        assert!(!later.contains("bench"), "{later}");
        assert!(
            text.contains(
                "\n  bench         Build cargobay-bench in release and run its suites, passing \
                 every argument after bench on: [FILTER] [--save --machine NAME]; bench --help \
                 lists the suites (not a step of ci)\n"
            ),
            "{text}"
        );
        assert!(!CI.iter().any(|check| check.name == "bench"));
        assert!(
            text.ends_with(
                "\nExit status: 0 if every check passed, 1 if a check failed or could not run,\n\
                 2 if the command line was not understood. bench exits 0 if cargobay-bench\n\
                 succeeded and 1 otherwise, a bad argument to it included.\n"
            ),
            "{text}"
        );
    }

    /// The arguments a fake `bench` child was given, on this test's thread.
    fn fake_bench(root: &Path, rest: &[String]) -> Result<bool, Error> {
        BENCH_CALLS.with(|calls| calls.borrow_mut().push((root.to_path_buf(), rest.to_vec())));
        // Like `cargobay-bench`, it fails for a filter that matches nothing.
        Ok(rest.first().map(String::as_str) != Some("nosuchsuite"))
    }

    thread_local! {
        static BENCH_CALLS: std::cell::RefCell<Vec<(PathBuf, Vec<String>)>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    #[test]
    fn bench_passes_every_argument_on_and_exits_with_its_child() {
        let dispatched = |args: &[&str]| {
            let mut out = Vec::new();
            let line = args.iter().map(ToString::to_string).collect();
            let result = dispatch(line, Path::new("/repo"), &mut out, fake_bench);
            let calls = BENCH_CALLS.with(|calls| std::mem::take(&mut *calls.borrow_mut()));
            (result, out, calls)
        };
        // Every argument after `bench`, xtask's own options included, goes
        // to the child unchanged, and xtask prints nothing itself.
        let (result, out, calls) =
            dispatched(&["bench", "text", "--help", "--root", "x", "--", "--save"]);
        assert!(result.unwrap());
        assert!(out.is_empty());
        assert_eq!(
            calls,
            [(
                PathBuf::from("/repo"),
                ["text", "--help", "--root", "x", "--", "--save"]
                    .map(String::from)
                    .to_vec()
            )]
        );
        // The child's failure is xtask's: exit status 1.
        let (result, _, calls) = dispatched(&["bench", "nosuchsuite"]);
        assert!(!result.as_ref().unwrap());
        assert_eq!(exit(result, &mut Vec::new()), ExitCode::FAILURE);
        assert_eq!(calls.len(), 1);
        let (result, _, calls) = dispatched(&["bench"]);
        assert!(result.unwrap());
        assert_eq!(calls, [(PathBuf::from("/repo"), Vec::new())]);
        // `bench` is a command only as the first argument, as every
        // command is; anything else goes through `run`.
        let (result, out, calls) = dispatched(&["--help"]);
        assert!(result.unwrap());
        assert_eq!(String::from_utf8(out).unwrap(), usage());
        assert!(calls.is_empty());
        let (result, _, calls) = dispatched(&["--root", "x", "bench"]);
        assert!(matches!(result, Err(Error::Usage(_))), "{result:?}");
        assert!(calls.is_empty());
    }

    #[test]
    fn a_missing_or_unknown_command_is_a_usage_error() {
        assert_eq!(usage_error(&[]), "no command given");
        assert_eq!(usage_error(&["frobnicate"]), "unknown command `frobnicate`");
        // Names are matched whole and case-sensitively.
        assert_eq!(usage_error(&["dep"]), "unknown command `dep`");
        assert_eq!(usage_error(&["CI"]), "unknown command `CI`");
        // The `fmt`, `clippy` and `test` steps of `ci` are not commands.
        assert_eq!(usage_error(&["fmt"]), "unknown command `fmt`");
        // `crates` is one since roadmap M0.9, but only in lower case.
        assert_eq!(usage_error(&["Crates"]), "unknown command `Crates`");
    }

    #[test]
    fn stray_arguments_are_usage_errors() {
        assert_eq!(
            usage_error(&["deps", "extra"]),
            "`deps` takes no arguments, but got `extra`"
        );
        assert_eq!(
            usage_error(&["ucd", "extra"]),
            "`ucd` takes no arguments, but got `extra`"
        );
        assert_eq!(
            usage_error(&["crates", "extra"]),
            "`crates` takes no arguments, but got `extra`"
        );
        assert_eq!(
            usage_error(&["features", "extra"]),
            "`features` takes no arguments, but got `extra`"
        );
        assert_eq!(
            usage_error(&["ucd", "--check", "extra"]),
            "`ucd` takes no arguments, but got `extra`"
        );
        // `--check` belongs to `ucd` alone, and is taken once.
        assert_eq!(
            usage_error(&["deps", "--check"]),
            "unexpected argument `--check` (argument 2)"
        );
        assert_eq!(
            usage_error(&["ci", "--check"]),
            "unexpected argument `--check` (argument 2)"
        );
        assert_eq!(
            usage_error(&["ucd", "--check", "--check"]),
            "unexpected argument `--check` (argument 3)"
        );
        assert_eq!(
            usage_error(&["ucd", "--fix"]),
            "unexpected argument `--fix` (argument 2)"
        );
        assert_eq!(
            usage_error(&["ci", "--fast"]),
            "unexpected argument `--fast` (argument 2)"
        );
        assert_eq!(
            usage_error(&["--verbose"]),
            "unexpected argument `--verbose` (argument 1)"
        );
        assert_eq!(
            usage_error(&["ci", "--", "--help"]),
            "`ci` takes no arguments, but got `--help`"
        );
        assert_eq!(
            usage_error(&["layers", "--root"]),
            "option `--root` (argument 2) needs a value"
        );
        assert_eq!(
            usage_error(&["layers", "--root="]),
            "option `--root` needs a directory, not an empty value"
        );
    }

    #[test]
    fn later_commands_are_not_implemented_and_never_pass() {
        for (args, command, task) in [
            (&["tools"][..], "tools", "roadmap M5.1"),
            (
                &["package", "linux"],
                "package",
                "roadmap M11.6, M12.4 and M14.4",
            ),
        ] {
            let mut out = Vec::new();
            let result = run(
                Args::new(args.iter().copied()).unwrap(),
                Path::new("."),
                &mut out,
            );
            match result {
                Err(Error::NotImplemented {
                    command: c,
                    task: t,
                }) => {
                    assert_eq!((c, t), (command, task));
                }
                other => panic!("expected `{command}` to be not implemented, got {other:?}"),
            }
            assert!(out.is_empty());
        }
    }

    #[test]
    fn fuzz_smoke_takes_only_its_options() {
        assert_eq!(
            usage_error(&["fuzz-smoke", "extra"]),
            "`fuzz-smoke` takes only options, but got `extra`"
        );
        assert_eq!(
            usage_error(&["fuzz-smoke", "--target", "yaml"]),
            "unknown fuzz target `yaml`; the targets are: json, toml, qoi, encoding, ttf, theme, keymap, ignore, settings, session, regex"
        );
        assert_eq!(
            usage_error(&["fuzz-smoke", "--secs", "soon"]),
            "invalid value `soon` for option `--secs` (argument 2)"
        );
        assert_eq!(
            usage_error(&["fuzz-smoke", "--seed", "0xnope"]),
            "option `--seed` needs a u64, in decimal or as 0x-prefixed hex, not `0xnope`"
        );
        assert_eq!(
            usage_error(&["fuzz-smoke", "--check"]),
            "unexpected argument `--check` (argument 2)"
        );
        // Its options belong to it alone.
        assert_eq!(
            usage_error(&["deps", "--secs", "5"]),
            "unexpected argument `--secs` (argument 2)"
        );
    }

    #[test]
    fn golden_takes_bless_and_scene_names() {
        assert_eq!(
            usage_error(&["golden", "gfx_line"]),
            "`golden` takes scene names only after `--bless`, but got `gfx_line`"
        );
        assert_eq!(
            usage_error(&["golden", "--bless"]),
            "`--bless` needs the names of the scenes to bless, once their images in \
             target/golden/ have been looked at"
        );
        assert_eq!(
            usage_error(&["golden", "--bless", "Gfx"]),
            "`Gfx` is not a scene name: 1 to 64 of a-z, 0-9 and _"
        );
        assert_eq!(
            usage_error(&["golden", "--check"]),
            "unexpected argument `--check` (argument 2)"
        );
        // Its option belongs to it alone.
        assert_eq!(
            usage_error(&["deps", "--bless", "x"]),
            "unexpected argument `--bless` (argument 2)"
        );
    }

    #[test]
    fn site_takes_only_its_option() {
        assert_eq!(
            usage_error(&["site", "extra"]),
            "`site` takes only `--out DIR`, but got `extra`"
        );
        assert_eq!(
            usage_error(&["site", "--out"]),
            "option `--out` (argument 2) needs a value"
        );
        assert_eq!(
            usage_error(&["site", "--out="]),
            "option `--out` needs a directory, not an empty value"
        );
        assert_eq!(
            usage_error(&["site", "--out", "a", "--out", "b"]),
            "unexpected argument `--out` (argument 4)"
        );
        assert_eq!(
            usage_error(&["site", "--check"]),
            "unexpected argument `--check` (argument 2)"
        );
        // Its option belongs to it alone.
        assert_eq!(
            usage_error(&["deps", "--out", "x"]),
            "unexpected argument `--out` (argument 2)"
        );
    }

    #[test]
    fn exit_statuses_are_0_1_and_2() {
        let mut err = Vec::new();
        assert_eq!(exit(Ok(true), &mut err), ExitCode::SUCCESS);
        assert_eq!(exit(Ok(false), &mut err), ExitCode::FAILURE);
        assert!(err.is_empty());
        assert_eq!(
            exit(Err(Error::Usage("no command given".to_string())), &mut err),
            ExitCode::from(2)
        );
        let text = String::from_utf8(std::mem::take(&mut err)).unwrap();
        assert!(
            text.starts_with("xtask: no command given\n\nUsage: cargo xtask"),
            "{text}"
        );
        assert_eq!(
            exit(
                Err(Error::NotImplemented {
                    command: "tools",
                    task: "roadmap M5.1"
                }),
                &mut err
            ),
            ExitCode::FAILURE
        );
        assert_eq!(
            String::from_utf8(std::mem::take(&mut err)).unwrap(),
            "xtask: `tools` is not yet implemented (roadmap M5.1)\n"
        );
        // A command line, like a path, reaches the terminal escaped.
        let forged = Error::Usage("unknown command `a\u{1b}[2K\rb`".to_string());
        assert_eq!(exit(Err(forged), &mut err), ExitCode::from(2));
        let text = String::from_utf8(err).unwrap();
        assert!(
            text.starts_with("xtask: unknown command `a\\u{1b}[2K\\rb`\n\nUsage:"),
            "{text}"
        );
    }

    #[test]
    fn a_command_runs_its_check_on_the_given_root() {
        // A directory that is not a repository: the audit runs, and fails
        // because the two crate roots are not there.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut out = Vec::new();
        let args = Args::new(["unsafe-audit", "--root", &root.to_string_lossy()]).unwrap();
        let passed = run(args, Path::new("/nonexistent"), &mut out).unwrap();
        assert!(!passed);
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("violation: crates/sys/src/lib.rs was not found"),
            "{text}"
        );
        assert!(
            text.ends_with("unsafe-audit: FAILED (2 violations)\n"),
            "{text}"
        );
    }

    /// Runs `args` on the repository at `root`; returns whether it passed
    /// and what it printed.
    fn run_on(args: &[&str], root: &Path) -> (bool, String) {
        let mut args: Vec<String> = args.iter().map(ToString::to_string).collect();
        args.extend(["--root".to_string(), root.to_string_lossy().into_owned()]);
        let mut out = Vec::new();
        let passed = run(
            Args::new(args).unwrap(),
            Path::new("/nonexistent"),
            &mut out,
        )
        .unwrap();
        (passed, String::from_utf8(out).unwrap())
    }

    #[test]
    fn ucd_checks_with_check_and_writes_without() {
        // Both sets: `text`'s grapheme tables, then `regex`'s (ADR-0084).
        let tree = ucd::testing::tree_with_inputs("main-ucd");
        let outputs = [ucd::OUTPUT, ucd::REGEX_OUTPUT].map(|output| tree.path().join(output));

        let (passed, text) = run_on(&["ucd", "--check"], tree.path());
        assert!(!passed, "{text}");
        assert!(
            text.ends_with(&format!(
                "violation: {} is missing; run cargo xtask ucd\n\
                 violation: {} is missing; run cargo xtask ucd\n\
                 ucd: FAILED (2 violations)\n",
                ucd::OUTPUT,
                ucd::REGEX_OUTPUT
            )),
            "{text}"
        );
        for output in &outputs {
            assert!(!output.exists(), "--check wrote {}", output.display());
        }

        let (passed, text) = run_on(&["ucd"], tree.path());
        assert!(passed, "{text}");
        assert!(text.contains(&format!("wrote {}\n", ucd::OUTPUT)), "{text}");
        assert!(
            text.ends_with(&format!("wrote {}\nucd: ok\n", ucd::REGEX_OUTPUT)),
            "{text}"
        );
        for output in &outputs {
            assert!(output.is_file(), "{}", output.display());
        }

        // The option may come after `--root` too.
        let mut out = Vec::new();
        let root = tree.path().to_string_lossy().into_owned();
        let args = Args::new(["ucd", "--root", &root, "--check"]).unwrap();
        assert!(run(args, Path::new("/nonexistent"), &mut out).unwrap());
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.starts_with(&format!(
                "checked 5 files in {} against their SHA-256 pins\n",
                ucd::DIR
            )),
            "{text}"
        );
        assert!(
            text.ends_with("case orbit entries (Unicode 18.0.0)\nucd: ok\n"),
            "{text}"
        );

        let (passed, text) = run_on(&["ucd"], tree.path());
        assert!(passed, "{text}");
        assert!(
            text.contains(&format!("{} is up to date\n", ucd::OUTPUT)),
            "{text}"
        );
        assert!(
            text.ends_with(&format!("{} is up to date\nucd: ok\n", ucd::REGEX_OUTPUT)),
            "{text}"
        );
    }

    #[test]
    fn a_relative_root_is_resolved_against_the_current_directory() {
        // cargo runs tests in the package directory, so `..` is the
        // repository root. The cargo children run in the root: given `..`
        // as it is, they would look for `../Cargo.toml` above it.
        let mut out = Vec::new();
        let args = Args::new(["layers", "--root", ".."]).unwrap();
        let passed = run(args, Path::new("/nonexistent"), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(passed, "{text}");
        assert!(text.ends_with("layers: ok\n"), "{text}");
    }

    #[test]
    fn the_repository_root_holds_the_workspace_manifest() {
        let manifest = std::fs::read_to_string(repository_root().join("Cargo.toml")).unwrap();
        assert!(manifest.contains("[workspace]"), "{manifest}");
    }
}
