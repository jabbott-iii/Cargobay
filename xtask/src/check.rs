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

//! The checks behind `cargo xtask ci`, and the code that runs and reports
//! them.
//!
//! Ported from nadir xtask `check.rs`. Adapted for Cargobay: `ci` runs
//! `deps` first and keeps going after a failure, so one run reports every
//! problem, except that it does not compile anything once `deps` has
//! failed; the summary lists the checks that later roadmap tasks add as
//! "not yet implemented", and the steps it did not run as "not run", never
//! as passed. A test that prints `SKIPPED: <reason>` did not run either: the
//! test step lists such lines (up to 1000; the rest are counted), and its
//! summary row and the last line of `ci` count them all, but a skip does not fail `ci` (real-tool tests skip
//! by design when their tool is not there). When every violation a check
//! found is an out-of-date lockfile, its last line says so in fixed words
//! ([`ONLY_STALE_LOCKFILES`]).
//!
//! `ci` and `cargo xtask site` run the gate with one runner, [`run_gate`],
//! on one list, [`CI`]: `site` keeps what it returns, each step's verdict
//! and time and the test step's counts, besides what `ci` prints.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::cargo::{Skips, TestCounts};
use crate::error::Error;
use crate::{
    cargo, crates, deps, features, golden, headers, layers, theme, ucd, unsafe_audit, walk,
    workflows,
};

/// What a check found.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    /// Lines to print whether or not the check passed.
    pub(crate) notes: Vec<String>,
    /// One line per violation. The check passed if there are none.
    pub(crate) violations: Vec<String>,
    /// How many of `violations` say only that a workspace's lockfile is out
    /// of date ([`Report::push_stale_lockfile`]). When that is all of them,
    /// the last line says so ([`ONLY_STALE_LOCKFILES`]).
    pub(crate) stale_lockfiles: usize,
    /// The tests that printed `SKIPPED:` instead of running: never a pass,
    /// but not a violation either.
    pub(crate) skips: Skips,
    /// What libtest's `test result:` lines counted, for the test step.
    /// Nothing prints it; `site` publishes it ([`Gate::tests`]).
    pub(crate) tests: TestCounts,
}

impl Report {
    /// Adds a violation that says only that a workspace's lockfile is out of
    /// date: its graph was not checked, but nothing else was found wrong.
    pub(crate) fn push_stale_lockfile(&mut self, violation: String) {
        self.violations.push(violation);
        self.stale_lockfiles += 1;
    }
}

/// What the last line of a check adds, after the count, when every
/// violation it found is an out-of-date lockfile. Fixed text, so that a
/// caller (the Claude Code hook) can tell that from a policy violation
/// without reading any violation, whose text may hold a path.
pub(crate) const ONLY_STALE_LOCKFILES: &str = "only out-of-date lockfiles";

/// One step of `ci`; the ones that are not plain cargo commands are also
/// subcommands.
pub(crate) struct Check {
    /// The name in output, and the subcommand that runs it.
    pub(crate) name: &'static str,
    /// What it does, for the usage text and the step's heading.
    pub(crate) about: &'static str,
    /// What it runs.
    pub(crate) step: Step,
    /// How it depends on the steps before it in `ci`.
    pub(crate) role: Role,
}

/// What a [`Check`] runs.
#[derive(Clone, Copy)]
pub(crate) enum Step {
    /// One cargo command, which reports its own findings.
    Cargo(&'static [&'static str]),
    /// One cargo command that runs tests: as [`Step::Cargo`], but its
    /// output is also read for `SKIPPED:` lines.
    Tests(&'static [&'static str]),
    /// A check of this tool's own, on the repository at the given root.
    Own(fn(&Path) -> Result<Report, Error>),
}

/// How a step of `ci` depends on the steps before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// Runs whatever happened before it.
    Independent,
    /// The dependency check. When it does not pass, the steps that compile
    /// are not run.
    Gate,
    /// Compiles the workspace and runs its code (build scripts, proc
    /// macros, tests). Not run after the gate failed: that would run the
    /// code the gate rejected.
    Compiles,
}

/// `cargo xtask deps`.
pub(crate) const DEPS: Check = Check {
    name: "deps",
    about: "No package outside the repository unless approved in xtask/deps-allowlist.txt",
    step: Step::Own(deps::run),
    role: Role::Gate,
};

/// `cargo xtask layers`.
pub(crate) const LAYERS: Check = Check {
    name: "layers",
    about: "Workspace crates depend only on what docs/01-architecture.md's matrix allows",
    step: Step::Own(layers::run),
    role: Role::Independent,
};

/// `cargo xtask crates`.
pub(crate) const CRATES: Check = Check {
    name: "crates",
    about: "Manifests inherit from the workspace, publish = false; READMEs start `# <name>`, have \
            their sections once each and in order, name only roadmap tasks; LICENSE and NOTICE \
            copied byte for byte",
    step: Step::Own(crates::run),
    role: Role::Independent,
};

/// `cargo xtask features`.
pub(crate) const FEATURES: Check = Check {
    name: "features",
    about: "Every ticked roadmap task belongs to a feature in docs/features.jsonc, and each \
            feature's `ticked` is what the roadmap ticks",
    step: Step::Own(features::run),
    role: Role::Independent,
};

/// `cargo xtask unsafe-audit`.
pub(crate) const UNSAFE_AUDIT: Check = Check {
    name: "unsafe-audit",
    about: "`unsafe` only in cargobay-sys and cargobay-platform, each use documented",
    step: Step::Own(unsafe_audit::run),
    role: Role::Independent,
};

/// `cargo xtask headers`.
pub(crate) const HEADERS: Check = Check {
    name: "headers",
    about: "Every source file starts with the Apache-2.0 header of LICENSE's appendix",
    step: Step::Own(headers::run),
    role: Role::Independent,
};

/// `cargo xtask workflows`.
pub(crate) const WORKFLOWS: Check = Check {
    name: "workflows",
    about: "Workflows use only the actions their row allows, pinned by SHA, and write only where \
            it allows",
    step: Step::Own(workflows::run),
    role: Role::Independent,
};

/// `cargo xtask theme` (ADR-0047).
pub(crate) const THEME: Check = Check {
    name: "theme",
    about: "Each theme in themes/ meets WCAG AA for the pairs it uses for text (4.5:1, or 3:1 \
            for large text), and prints its contrast table",
    step: Step::Own(theme::run),
    role: Role::Independent,
};

/// `cargo xtask golden` without `--bless`, the step of `ci` (ADR-0044).
/// Not in [`COMMANDS`]: `main` runs it, since it takes `--bless`.
pub(crate) const GOLDEN: Check = Check {
    name: golden::NAME,
    about: "Draw the golden scenes (cargo test of each drawing crate's tests/golden.rs) and \
            compare each with tests/golden/<scene>.qoi",
    step: Step::Own(golden::check),
    role: Role::Compiles,
};

/// What `ucd` does, with and without `--check`.
const UCD_ABOUT: &str = "the Unicode tables of text and regex are what the files in their \
                         ucd/18.0.0 generate (without --check: write them)";

/// `cargo xtask ucd --check`, the step of `ci`.
pub(crate) const UCD: Check = Check {
    name: "ucd",
    about: UCD_ABOUT,
    step: Step::Own(ucd::check),
    role: Role::Independent,
};

/// `cargo xtask ucd`, which writes the tables. Not a step of `ci`, and not
/// in [`COMMANDS`]: `main` runs it for `ucd` without `--check`.
pub(crate) const UCD_WRITE: Check = Check {
    name: "ucd",
    about: UCD_ABOUT,
    step: Step::Own(ucd::write),
    role: Role::Independent,
};

const FMT: &[&str] = &["fmt", "--all", "--", "--check"];
const CLIPPY: &[&str] = &[
    "clippy",
    "--workspace",
    "--all-targets",
    "--",
    "-D",
    "warnings",
];
const TEST: &[&str] = &["test", "--workspace"];

/// The checks that are subcommands of their own. `ucd` is listed as its
/// `--check` form; without `--check` it runs [`UCD_WRITE`].
pub(crate) const COMMANDS: &[Check] = &[
    DEPS,
    LAYERS,
    CRATES,
    FEATURES,
    UNSAFE_AUDIT,
    HEADERS,
    WORKFLOWS,
    UCD,
    THEME,
];

/// Every step of `ci`, in the order it runs them: `deps` first, so that a
/// dependency problem is reported, and nothing is compiled, before
/// anything else. `fmt` only reads source, so it runs either way.
pub(crate) const CI: &[Check] = &[
    DEPS,
    Check {
        name: "fmt",
        about: "cargo fmt --all -- --check",
        step: Step::Cargo(FMT),
        role: Role::Independent,
    },
    Check {
        name: "clippy",
        about: "cargo clippy --workspace --all-targets -- -D warnings",
        step: Step::Cargo(CLIPPY),
        role: Role::Compiles,
    },
    Check {
        name: "test",
        about: "cargo test --workspace",
        step: Step::Tests(TEST),
        role: Role::Compiles,
    },
    GOLDEN,
    LAYERS,
    CRATES,
    FEATURES,
    UNSAFE_AUDIT,
    HEADERS,
    WORKFLOWS,
    UCD,
    THEME,
];

/// A command that `AGENTS.md` names but a later roadmap task implements.
pub(crate) struct Later {
    /// The subcommand.
    pub(crate) name: &'static str,
    /// The roadmap task that implements it.
    pub(crate) task: &'static str,
    /// Whether `ci` will run it once it exists (`AGENTS.md` → "Commands").
    pub(crate) in_ci: bool,
}

/// The commands that are not implemented yet. Running one fails; `ci`
/// lists those it will run as not yet implemented.
pub(crate) const LATER: &[Later] = &[
    Later {
        name: "tools",
        task: "roadmap M5.1",
        in_ci: true,
    },
    Later {
        name: "package",
        task: "roadmap M11.6, M12.4 and M14.4",
        in_ci: false,
    },
];

/// Runs what `step` names on the repository at `root`.
fn run_step(step: Step, root: &Path) -> Result<Report, Error> {
    match step {
        Step::Cargo(args) => Ok(cargo_report(
            args,
            cargo::run(root, args)?,
            Skips::default(),
        )),
        Step::Tests(args) => {
            let (passed, skips, tests) = cargo::run_scanning_skips(root, args)?;
            Ok(Report {
                tests,
                ..cargo_report(args, passed, skips)
            })
        }
        Step::Own(run) => run(root),
    }
}

/// The report of a check that is one cargo command, which printed its own
/// findings.
fn cargo_report(args: &[&str], passed: bool, skips: Skips) -> Report {
    let violations = if passed {
        Vec::new()
    } else {
        vec![format!(
            "`{}` failed; see its output above",
            cargo::display(args)
        )]
    };
    Report {
        notes: Vec::new(),
        violations,
        skips,
        ..Report::default()
    }
}

/// `" (N SKIPPED)"` for a step whose tests printed `SKIPPED:` lines, or
/// nothing.
fn skipped_suffix(skipped: usize) -> String {
    match skipped {
        0 => String::new(),
        count => format!(" ({count} SKIPPED)"),
    }
}

/// Runs one check and prints what it found. Returns whether it passed.
pub(crate) fn run_one(check: &Check, root: &Path, out: &mut dyn Write) -> io::Result<bool> {
    Ok(run_reported(check, root, out)?.passed)
}

/// What [`run_reported`] returns of a check besides what it prints.
#[derive(Clone, Copy, Debug)]
struct Ran {
    /// Whether it passed.
    passed: bool,
    /// How many of its tests printed `SKIPPED:`.
    skipped: usize,
    /// What its `test result:` lines counted.
    tests: TestCounts,
}

/// The last line of a check that ran ([`run_reported`]): `<name>: ok` or
/// `<name>: FAILED`, then in parentheses, `; `-separated, the number of
/// violations, [`ONLY_STALE_LOCKFILES`] if `stale_lockfiles` of them are
/// all there are, and the number of skipped tests. Built from the counts and
/// fixed text only.
fn verdict(name: &str, violations: usize, stale_lockfiles: usize, skipped: usize) -> String {
    let mut details = Vec::new();
    match violations {
        0 => {}
        1 => details.push("1 violation".to_string()),
        count => details.push(format!("{count} violations")),
    }
    if violations > 0 && stale_lockfiles == violations {
        details.push(ONLY_STALE_LOCKFILES.to_string());
    }
    if skipped > 0 {
        details.push(format!("{skipped} SKIPPED"));
    }
    let word = if violations == 0 { "ok" } else { "FAILED" };
    match details.as_slice() {
        [] => format!("{name}: {word}"),
        details => format!("{name}: {word} ({})", details.join("; ")),
    }
}

/// [`run_one`], also returning how many tests printed `SKIPPED:`, and what
/// libtest counted.
///
/// After the notes and the `violation:` lines, each skipped test gets a
/// `skipped: <reason>` line, and the last line counts them:
/// `test: ok (2 SKIPPED)` or `test: FAILED (1 violation; 2 SKIPPED)`. When
/// every violation is an out-of-date lockfile, it reads `deps: FAILED (1
/// violation; only out-of-date lockfiles)` ([`verdict`]).
fn run_reported(check: &Check, root: &Path, out: &mut dyn Write) -> io::Result<Ran> {
    report(check.name, run_step(check.step, root), out)
}

/// Prints what the check `name` found, or why it could not run, as `ci`
/// prints a step: for a command such as `golden --bless` that is not run
/// through a [`Check`]. Returns whether it passed.
pub(crate) fn print(
    name: &str,
    result: Result<Report, Error>,
    out: &mut dyn Write,
) -> io::Result<bool> {
    Ok(report(name, result, out)?.passed)
}

/// [`run_reported`] for a check that has run, as `name`.
fn report(name: &str, result: Result<Report, Error>, out: &mut dyn Write) -> io::Result<Ran> {
    match result {
        Ok(report) => {
            for note in &report.notes {
                writeln!(out, "{}", printable(note))?;
            }
            for violation in &report.violations {
                writeln!(out, "violation: {}", printable(violation))?;
            }
            let skips = &report.skips;
            for reason in &skips.reasons {
                writeln!(out, "skipped: {}", printable(reason))?;
            }
            if let Some(more) = skips.count.checked_sub(skips.reasons.len())
                && more > 0
            {
                writeln!(out, "skipped: and {more} more not listed")?;
            }
            writeln!(
                out,
                "{}",
                verdict(
                    name,
                    report.violations.len(),
                    report.stale_lockfiles,
                    skips.count
                )
            )?;
            Ok(Ran {
                passed: report.violations.is_empty(),
                skipped: skips.count,
                tests: report.tests,
            })
        }
        Err(error) => {
            writeln!(out, "{name}: FAILED: {}", printable(&error.to_string()))?;
            Ok(Ran {
                passed: false,
                skipped: 0,
                tests: TestCounts::default(),
            })
        }
    }
}

/// What starts each line after the first of a message that goes on over
/// several lines, such as one that quotes cargo's error: fixed text that is
/// not whitespace, so that no line of output starts with text a check read
/// (GitHub Actions trims leading whitespace before it looks for `::`).
pub(crate) const CONTINUED: &str = "  | ";

/// `text` as `xtask` prints it: its control characters escaped
/// ([`walk::escape_controls`]), but for the newlines and tabs of a message
/// over several lines, each line after the first starting with
/// [`CONTINUED`]. What a check read from the repository then reaches a
/// terminal or CI's log as text: never as an escape sequence, nor at the
/// start of a line. Paths are escaped whole, newlines too, where they are
/// shown ([`walk::relative`]).
pub(crate) fn printable(text: &str) -> Cow<'_, str> {
    let escaped = walk::escape_controls(text, |c| matches!(c, '\n' | '\t'));
    if !escaped.contains('\n') {
        return escaped;
    }
    Cow::Owned(escaped.replace('\n', &format!("\n{CONTINUED}")))
}

/// How a step of `ci` ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Passed,
    Failed,
    /// Not run, because the gate (named) failed.
    NotRun(&'static str),
}

/// Runs every one of `checks` in order, whatever happened to the ones
/// before, except that a [`Role::Compiles`] step is not run once a
/// [`Role::Gate`] step has failed. Then prints a summary table that also
/// lists the `later` commands `ci` will run once they exist. Returns
/// whether every check passed.
pub(crate) fn run_ci(
    checks: &[Check],
    later: &[Later],
    root: &Path,
    out: &mut dyn Write,
) -> io::Result<bool> {
    Ok(run_gate(checks, later, root, out)?.passed())
}

/// How a run of the gate went: each step's verdict and time, and what the
/// test step's `test result:` lines counted.
#[derive(Debug)]
pub(crate) struct Gate {
    outcomes: Vec<Outcome<'static>>,
    tests: TestCounts,
}

impl Gate {
    /// Whether every step passed.
    pub(crate) fn passed(&self) -> bool {
        self.outcomes
            .iter()
            .all(|outcome| outcome.status == Status::Passed)
    }

    /// How many steps passed, and how many there were.
    pub(crate) fn steps(&self) -> (usize, usize) {
        let passed = self
            .outcomes
            .iter()
            .filter(|outcome| outcome.status == Status::Passed)
            .count();
        (passed, self.outcomes.len())
    }

    /// How many tests printed `SKIPPED:`, in every step: as the summary's
    /// last line counts them.
    pub(crate) fn skipped(&self) -> usize {
        self.outcomes.iter().map(|outcome| outcome.skipped).sum()
    }

    /// What libtest's `test result:` lines counted, in every step.
    pub(crate) fn tests(&self) -> TestCounts {
        self.tests
    }
}

/// [`run_ci`], returning how the run went rather than only whether it
/// passed: what `ci` and `site` share. It prints the same either way.
pub(crate) fn run_gate(
    checks: &[Check],
    later: &[Later],
    root: &Path,
    out: &mut dyn Write,
) -> io::Result<Gate> {
    let mut outcomes = Vec::with_capacity(checks.len());
    let mut tests = TestCounts::default();
    let mut failed_gate = None;
    for check in checks {
        writeln!(out, "== {}: {}", check.name, check.about)?;
        if check.role == Role::Compiles
            && let Some(gate) = failed_gate
        {
            writeln!(
                out,
                "{}: not run: `{gate}` failed, and this step would compile and run the code it \
                 rejected",
                check.name
            )?;
            outcomes.push(Outcome {
                name: check.name,
                status: Status::NotRun(gate),
                elapsed: Duration::ZERO,
                skipped: 0,
            });
            continue;
        }
        // The cargo commands write to the terminal directly, so this
        // heading has to be out before they start.
        out.flush()?;
        let start = Instant::now();
        let ran = run_reported(check, root, out)?;
        tests.add(ran.tests);
        let status = if ran.passed {
            Status::Passed
        } else {
            if check.role == Role::Gate {
                failed_gate = Some(check.name);
            }
            Status::Failed
        };
        outcomes.push(Outcome {
            name: check.name,
            status,
            elapsed: start.elapsed(),
            skipped: ran.skipped,
        });
        out.flush()?;
    }
    let pending: Vec<&Later> = later.iter().filter(|later| later.in_ci).collect();
    out.write_all(summary(&outcomes, &pending).as_bytes())?;
    Ok(Gate { outcomes, tests })
}

/// How one step of `ci` went.
#[derive(Clone, Copy, Debug)]
struct Outcome<'a> {
    name: &'a str,
    status: Status,
    elapsed: Duration,
    /// How many of its tests printed `SKIPPED:`.
    skipped: usize,
}

/// The line that starts the table ending a `ci` run ([`summary`]), which
/// `site` publishes from: every line from it on is this tool's own, built
/// from step names, verdicts, times and counts.
pub(crate) const SUMMARY: &str = "== summary";

/// Formats the table that ends a `ci` run.
fn summary(outcomes: &[Outcome<'_>], pending: &[&Later]) -> String {
    let width = outcomes
        .iter()
        .map(|outcome| outcome.name.len())
        .chain(pending.iter().map(|later| later.name.len()))
        .max()
        .unwrap_or(0);
    // `ok` or `FAILED`, then the skipped count if any.
    let word = |outcome: &Outcome<'_>| {
        let word = match outcome.status {
            Status::Passed => "ok",
            _ => "FAILED",
        };
        format!("{word}{}", skipped_suffix(outcome.skipped))
    };
    let word_width = outcomes
        .iter()
        .filter(|outcome| !matches!(outcome.status, Status::NotRun(_)))
        .map(|outcome| word(outcome).len())
        .chain([6])
        .max()
        .unwrap_or(6);
    let mut table = format!("{SUMMARY}\n");
    let mut failed = Vec::new();
    let mut not_run = Vec::new();
    let skipped: usize = outcomes.iter().map(|outcome| outcome.skipped).sum();
    // Writing to a `String` cannot fail.
    for outcome in outcomes {
        let name = outcome.name;
        match outcome.status {
            Status::Passed => {}
            Status::Failed => failed.push(name),
            Status::NotRun(gate) => {
                not_run.push(name);
                let _ = writeln!(table, "{name:<width$}  not run ({gate} failed)");
                continue;
            }
        }
        let _ = writeln!(
            table,
            "{name:<width$}  {:<word_width$}  {:>7.1} s",
            word(outcome),
            outcome.elapsed.as_secs_f64()
        );
    }
    for later in pending {
        let _ = writeln!(
            table,
            "{:<width$}  not yet implemented ({})",
            later.name, later.task
        );
    }
    let total = outcomes.len();
    let not_run = match not_run.as_slice() {
        [] => String::new(),
        names => format!("; not run: {}", names.join(", ")),
    };
    let not_yet = match pending {
        [] => String::new(),
        _ => {
            let names: Vec<&str> = pending.iter().map(|later| later.name).collect();
            format!("; not yet implemented: {}", names.join(", "))
        }
    };
    // A skipped test is not a pass, so the verdict says how many there
    // were, right after `ok` or `FAILED`.
    let skipped = match skipped {
        0 => String::new(),
        1 => " (1 test SKIPPED)".to_string(),
        count => format!(" ({count} tests SKIPPED)"),
    };
    let _ = if failed.is_empty() && not_run.is_empty() {
        writeln!(
            table,
            "ci: ok{skipped}: {total} of {total} steps passed{not_yet}"
        )
    } else {
        writeln!(
            table,
            "ci: FAILED{skipped}: {} of {total} steps failed: {}{not_run}{not_yet}",
            failed.len(),
            failed.join(", ")
        )
    };
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passing(_: &Path) -> Result<Report, Error> {
        Ok(Report {
            notes: vec!["looked at 3 things".to_string()],
            ..Report::default()
        })
    }

    fn silent(_: &Path) -> Result<Report, Error> {
        Ok(Report::default())
    }

    fn violating(_: &Path) -> Result<Report, Error> {
        Ok(Report {
            notes: vec!["looked at 3 things".to_string()],
            violations: vec!["a is wrong".to_string(), "b is wrong".to_string()],
            ..Report::default()
        })
    }

    fn one_violation(_: &Path) -> Result<Report, Error> {
        Ok(Report {
            violations: vec!["a is wrong".to_string()],
            ..Report::default()
        })
    }

    /// Tests that ran, two of which printed `SKIPPED:`.
    fn skipping(_: &Path) -> Result<Report, Error> {
        Ok(Report {
            skips: Skips {
                reasons: vec![
                    "needs_git: CARGOBAY_IT_GIT is not set".to_string(),
                    "needs_ra: rust-analyzer not found".to_string(),
                ],
                count: 2,
            },
            ..Report::default()
        })
    }

    /// Tests that failed, and one that printed `SKIPPED:`, of three that
    /// did (one reason not kept).
    fn failing_and_skipping(_: &Path) -> Result<Report, Error> {
        Ok(Report {
            violations: vec!["`cargo test` failed".to_string()],
            skips: Skips {
                reasons: vec!["needs_git: CARGOBAY_IT_GIT is not set".to_string()],
                count: 2,
            },
            ..Report::default()
        })
    }

    /// One workspace whose lockfile is only out of date.
    fn one_stale_lockfile(_: &Path) -> Result<Report, Error> {
        let mut report = Report::default();
        report.push_stale_lockfile("the lockfile of A is out of date".to_string());
        Ok(report)
    }

    /// Two such workspaces.
    fn two_stale_lockfiles(_: &Path) -> Result<Report, Error> {
        let mut report = Report::default();
        report.push_stale_lockfile("the lockfile of A is out of date".to_string());
        report.push_stale_lockfile("the lockfile of B is out of date".to_string());
        Ok(report)
    }

    /// A stale lockfile and another violation, whose text says the same
    /// words but is not of that kind.
    fn stale_lockfile_and_more(_: &Path) -> Result<Report, Error> {
        let mut report = Report::default();
        report.push_stale_lockfile("the lockfile of A is out of date".to_string());
        report
            .violations
            .push("/x/Cargo.lock is out of date/evil is outside the repository".to_string());
        Ok(report)
    }

    fn erroring(_: &Path) -> Result<Report, Error> {
        Err(Error::UnexpectedOutput {
            command: "cargo metadata".to_string(),
            detail: "nothing".to_string(),
        })
    }

    /// Text as a check might find it in the repository or in cargo's
    /// output: ESC, CR and C1 controls, and a quoted error over two lines.
    fn with_controls(_: &Path) -> Result<Report, Error> {
        Ok(Report {
            notes: vec!["title\u{1b}]0;owned\u{7}".to_string()],
            violations: vec![
                "a\r::warning::forged\u{9b}2K".to_string(),
                "cargo said:\n\terror: \u{1b}[31mred".to_string(),
                "cargo quoted:\n::error::forged\ndemo: ok".to_string(),
            ],
            skips: Skips {
                reasons: vec!["needs\u{1b}[2Kgit".to_string()],
                count: 1,
            },
            ..Report::default()
        })
    }

    fn erroring_with_controls(_: &Path) -> Result<Report, Error> {
        Err(Error::Read {
            path: "a\nb\u{1b}c".into(),
            source: io::Error::from(io::ErrorKind::NotFound),
        })
    }

    fn check(name: &'static str, run: fn(&Path) -> Result<Report, Error>) -> Check {
        with_role(name, run, Role::Independent)
    }

    fn with_role(name: &'static str, run: fn(&Path) -> Result<Report, Error>, role: Role) -> Check {
        Check {
            name,
            about: "demo",
            step: Step::Own(run),
            role,
        }
    }

    fn output_of_one(run: fn(&Path) -> Result<Report, Error>) -> (bool, String) {
        let mut out = Vec::new();
        let passed = run_one(&check("demo", run), Path::new("."), &mut out).unwrap();
        (passed, String::from_utf8(out).unwrap())
    }

    /// The output of `run_ci`, with the measured times replaced by `?`.
    fn output_of_ci(checks: &[Check], later: &[Later]) -> (bool, String) {
        let mut out = Vec::new();
        let passed = run_ci(checks, later, Path::new("."), &mut out).unwrap();
        (passed, untimed(&String::from_utf8(out).unwrap()))
    }

    /// `text`, the output of a run of the gate, with the measured times
    /// replaced by `?`.
    fn untimed(text: &str) -> String {
        let lines: Vec<String> = text
            .lines()
            .map(|line| match line.strip_suffix(" s") {
                Some(timed) => format!(
                    "{} ? s",
                    timed.trim_end_matches(|c: char| c != ' ').trim_end()
                ),
                None => line.to_string(),
            })
            .collect();
        lines.join("\n")
    }

    #[test]
    fn a_passing_check_prints_its_notes_and_ok() {
        assert_eq!(
            output_of_one(passing),
            (true, "looked at 3 things\ndemo: ok\n".to_string())
        );
        assert_eq!(output_of_one(silent), (true, "demo: ok\n".to_string()));
    }

    #[test]
    fn a_check_with_violations_fails_and_lists_them() {
        assert_eq!(
            output_of_one(violating),
            (
                false,
                "looked at 3 things\nviolation: a is wrong\nviolation: b is wrong\n\
                 demo: FAILED (2 violations)\n"
                    .to_string()
            )
        );
        assert_eq!(
            output_of_one(one_violation),
            (
                false,
                "violation: a is wrong\ndemo: FAILED (1 violation)\n".to_string()
            )
        );
    }

    #[test]
    fn only_out_of_date_lockfiles_are_named_on_the_last_line() {
        assert_eq!(
            output_of_one(one_stale_lockfile),
            (
                false,
                "violation: the lockfile of A is out of date\n\
                 demo: FAILED (1 violation; only out-of-date lockfiles)\n"
                    .to_string()
            )
        );
        assert_eq!(
            output_of_one(two_stale_lockfiles),
            (
                false,
                "violation: the lockfile of A is out of date\n\
                 violation: the lockfile of B is out of date\n\
                 demo: FAILED (2 violations; only out-of-date lockfiles)\n"
                    .to_string()
            )
        );
        // Any violation of another kind gives the plain form, whatever its
        // text says.
        assert_eq!(
            output_of_one(stale_lockfile_and_more),
            (
                false,
                "violation: the lockfile of A is out of date\n\
                 violation: /x/Cargo.lock is out of date/evil is outside the repository\n\
                 demo: FAILED (2 violations)\n"
                    .to_string()
            )
        );
        // The suffix is fixed text and the count, never a violation's.
        assert_eq!(
            verdict("deps", 1, 1, 0),
            "deps: FAILED (1 violation; only out-of-date lockfiles)"
        );
        assert_eq!(
            verdict("deps", 3, 3, 0),
            "deps: FAILED (3 violations; only out-of-date lockfiles)"
        );
        assert_eq!(verdict("deps", 3, 2, 0), "deps: FAILED (3 violations)");
        assert_eq!(verdict("deps", 0, 0, 0), "deps: ok");
    }

    #[test]
    fn ci_reads_the_same_when_deps_found_only_out_of_date_lockfiles() {
        let (passed, output) = output_of_ci(
            &[
                with_role("deps", one_stale_lockfile, Role::Gate),
                with_role("clippy", passing, Role::Compiles),
                check("layers", silent),
            ],
            &[],
        );
        assert!(!passed);
        assert_eq!(
            output,
            "== deps: demo\nviolation: the lockfile of A is out of date\n\
             deps: FAILED (1 violation; only out-of-date lockfiles)\n\
             == clippy: demo\nclippy: not run: `deps` failed, and this step would compile and \
             run the code it rejected\n\
             == layers: demo\nlayers: ok\n\
             == summary\n\
             deps    FAILED ? s\n\
             clippy  not run (deps failed)\n\
             layers  ok ? s\n\
             ci: FAILED: 1 of 3 steps failed: deps; not run: clippy"
        );
    }

    #[test]
    fn control_characters_are_escaped_and_continued_lines_marked() {
        let (passed, text) = output_of_one(with_controls);
        assert!(!passed);
        assert_eq!(
            text,
            "title\\u{1b}]0;owned\\u{7}\n\
             violation: a\\r::warning::forged\\u{9b}2K\n\
             violation: cargo said:\n  | \terror: \\u{1b}[31mred\n\
             violation: cargo quoted:\n  | ::error::forged\n  | demo: ok\n\
             skipped: needs\\u{1b}[2Kgit\n\
             demo: FAILED (3 violations; 1 SKIPPED)\n"
        );
        // No line starts with text the check read, even once GitHub Actions
        // has trimmed its leading whitespace, and none repeats a verdict.
        assert!(
            text.lines()
                .all(|line| !line.trim_start().starts_with("::") && line != "demo: ok"),
            "{text}"
        );
        // A path, newlines and all, is escaped where it is shown.
        let (_, text) = output_of_one(erroring_with_controls);
        assert!(
            text.starts_with("demo: FAILED: cannot read `a\\nb\\u{1b}c`: "),
            "{text}"
        );
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(!text.chars().any(|c| c.is_control() && c != '\n'));
    }

    #[test]
    fn a_check_that_cannot_run_fails_with_the_reason() {
        assert_eq!(
            output_of_one(erroring),
            (
                false,
                "demo: FAILED: unexpected output from `cargo metadata`: nothing\n".to_string()
            )
        );
    }

    #[test]
    fn all_checks_passing_is_a_pass_that_still_names_what_is_missing() {
        let later = [
            Later {
                name: "tools",
                task: "roadmap M5.1",
                in_ci: true,
            },
            Later {
                name: "package",
                task: "roadmap M11.6",
                in_ci: false,
            },
        ];
        let (passed, output) =
            output_of_ci(&[check("one", passing), check("second", silent)], &later);
        assert!(passed);
        assert_eq!(
            output,
            "== one: demo\nlooked at 3 things\none: ok\n== second: demo\nsecond: ok\n\
             == summary\n\
             one     ok ? s\n\
             second  ok ? s\n\
             tools   not yet implemented (roadmap M5.1)\n\
             ci: ok: 2 of 2 steps passed; not yet implemented: tools"
        );
    }

    #[test]
    fn the_run_keeps_going_after_a_failure_and_fails() {
        let (passed, output) = output_of_ci(
            &[
                check("one", silent),
                check("two", one_violation),
                check("three", erroring),
                check("four", passing),
            ],
            &[],
        );
        assert!(!passed);
        assert_eq!(
            output,
            "== one: demo\none: ok\n\
             == two: demo\nviolation: a is wrong\ntwo: FAILED (1 violation)\n\
             == three: demo\nthree: FAILED: unexpected output from `cargo metadata`: nothing\n\
             == four: demo\nlooked at 3 things\nfour: ok\n\
             == summary\n\
             one    ok ? s\n\
             two    FAILED ? s\n\
             three  FAILED ? s\n\
             four   ok ? s\n\
             ci: FAILED: 2 of 4 steps failed: two, three"
        );
    }

    #[test]
    fn nothing_is_compiled_after_the_gate_fails() {
        let (passed, output) = output_of_ci(
            &[
                with_role("deps", one_violation, Role::Gate),
                check("fmt", silent),
                with_role("clippy", passing, Role::Compiles),
                with_role("test", passing, Role::Compiles),
                check("layers", passing),
            ],
            &[],
        );
        assert!(!passed);
        assert_eq!(
            output,
            "== deps: demo\nviolation: a is wrong\ndeps: FAILED (1 violation)\n\
             == fmt: demo\nfmt: ok\n\
             == clippy: demo\nclippy: not run: `deps` failed, and this step would compile and \
             run the code it rejected\n\
             == test: demo\ntest: not run: `deps` failed, and this step would compile and run \
             the code it rejected\n\
             == layers: demo\nlooked at 3 things\nlayers: ok\n\
             == summary\n\
             deps    FAILED ? s\n\
             fmt     ok ? s\n\
             clippy  not run (deps failed)\n\
             test    not run (deps failed)\n\
             layers  ok ? s\n\
             ci: FAILED: 1 of 5 steps failed: deps; not run: clippy, test"
        );
        // A gate that cannot run counts as failed too; one that passes
        // lets everything run.
        let (_, output) = output_of_ci(
            &[
                with_role("deps", erroring, Role::Gate),
                with_role("clippy", silent, Role::Compiles),
            ],
            &[],
        );
        assert!(output.contains("clippy: not run"), "{output}");
        let (passed, output) = output_of_ci(
            &[
                with_role("deps", silent, Role::Gate),
                with_role("clippy", silent, Role::Compiles),
            ],
            &[],
        );
        assert!(passed, "{output}");
        assert!(output.contains("clippy: ok"), "{output}");
    }

    #[test]
    fn a_skipped_test_is_listed_and_counted_but_does_not_fail() {
        assert_eq!(
            output_of_one(skipping),
            (
                true,
                "skipped: needs_git: CARGOBAY_IT_GIT is not set\n\
                 skipped: needs_ra: rust-analyzer not found\n\
                 demo: ok (2 SKIPPED)\n"
                    .to_string()
            )
        );
        assert_eq!(
            output_of_one(failing_and_skipping),
            (
                false,
                "violation: `cargo test` failed\n\
                 skipped: needs_git: CARGOBAY_IT_GIT is not set\n\
                 skipped: and 1 more not listed\n\
                 demo: FAILED (1 violation; 2 SKIPPED)\n"
                    .to_string()
            )
        );
    }

    #[test]
    fn the_step_line_counts_every_skip() {
        assert_eq!(verdict("test", 0, 0, 1), "test: ok (1 SKIPPED)");
        assert_eq!(
            verdict("test", 1, 0, 1),
            "test: FAILED (1 violation; 1 SKIPPED)"
        );
        assert_eq!(verdict("test", 0, 0, 0), "test: ok");
    }

    #[test]
    fn a_run_with_skipped_tests_never_reads_as_a_clean_pass() {
        let (passed, output) = output_of_ci(&[check("deps", silent), check("test", skipping)], &[]);
        // Skips do not fail `ci`: real-tool tests skip by design.
        assert!(passed, "{output}");
        assert_eq!(
            output,
            "== deps: demo\ndeps: ok\n\
             == test: demo\n\
             skipped: needs_git: CARGOBAY_IT_GIT is not set\n\
             skipped: needs_ra: rust-analyzer not found\n\
             test: ok (2 SKIPPED)\n\
             == summary\n\
             deps  ok ? s\n\
             test  ok (2 SKIPPED) ? s\n\
             ci: ok (2 tests SKIPPED): 2 of 2 steps passed"
        );
        // A failed run says so too, in the singular when there is one.
        let outcomes = [
            Outcome {
                name: "fmt",
                status: Status::Failed,
                elapsed: Duration::from_millis(500),
                skipped: 0,
            },
            Outcome {
                name: "test",
                status: Status::Passed,
                elapsed: Duration::from_secs(3),
                skipped: 1,
            },
        ];
        assert_eq!(
            summary(&outcomes, &[]),
            "== summary\n\
             fmt   FAILED              0.5 s\n\
             test  ok (1 SKIPPED)      3.0 s\n\
             ci: FAILED (1 test SKIPPED): 1 of 2 steps failed: fmt\n"
        );
        // The skips of a step that failed count too.
        let outcomes = [Outcome {
            name: "test",
            status: Status::Failed,
            elapsed: Duration::from_secs(3),
            skipped: 2,
        }];
        assert_eq!(
            summary(&outcomes, &[]),
            "== summary\n\
             test  FAILED (2 SKIPPED)      3.0 s\n\
             ci: FAILED (2 tests SKIPPED): 1 of 1 steps failed: test\n"
        );
    }

    /// Tests that ran and were counted by libtest, one of which printed
    /// `SKIPPED:`, as the test step reports them.
    fn counted(_: &Path) -> Result<Report, Error> {
        Ok(Report {
            skips: Skips {
                reasons: vec!["needs_git: CARGOBAY_IT_GIT is not set".to_string()],
                count: 1,
            },
            tests: TestCounts {
                results: 3,
                unreadable: 0,
                passed: 12,
                failed: 0,
                ignored: 2,
            },
            ..Report::default()
        })
    }

    #[test]
    fn the_gate_ci_runs_is_the_one_site_keeps() {
        let checks = [
            check("deps", passing),
            check("test", counted),
            check("layers", violating),
        ];
        let later = [Later {
            name: "tools",
            task: "roadmap M5.1",
            in_ci: true,
        }];
        let (passed, printed) = output_of_ci(&checks, &later);
        let mut out = Vec::new();
        let gate = run_gate(&checks, &later, Path::new("."), &mut out).unwrap();
        // The same lines, and the same verdict, from either.
        let text = String::from_utf8(out).unwrap();
        assert_eq!(untimed(&text), printed);
        assert!(!passed);
        assert_eq!(gate.passed(), passed);
        assert_eq!(gate.steps(), (2, 3));
        assert_eq!(gate.skipped(), 1);
        assert_eq!(
            gate.tests(),
            TestCounts {
                results: 3,
                unreadable: 0,
                passed: 12,
                failed: 0,
                ignored: 2,
            }
        );
        // The summary starts at its heading, the line `site` publishes from.
        let summary = &text[text.rfind(&format!("{SUMMARY}\n")).unwrap()..];
        assert!(summary.starts_with("== summary\ndeps "), "{summary}");
        assert!(
            summary.ends_with(
                "ci: FAILED (1 test SKIPPED): 1 of 3 steps failed: layers; not yet implemented: \
                 tools\n"
            ),
            "{summary}"
        );
        // A step not run counts as one that did not pass.
        let gated = [
            with_role("deps", violating, Role::Gate),
            with_role("test", counted, Role::Compiles),
        ];
        let gate = run_gate(&gated, &[], Path::new("."), &mut Vec::new()).unwrap();
        assert!(!gate.passed());
        assert_eq!(gate.steps(), (0, 2));
        assert_eq!(gate.tests(), TestCounts::default());
        let all_pass = [check("deps", passing), check("test", counted)];
        let gate = run_gate(&all_pass, &[], Path::new("."), &mut Vec::new()).unwrap();
        assert!(gate.passed());
        assert_eq!(gate.steps(), (2, 2));
    }

    #[test]
    fn the_summary_lines_up_names_results_and_times() {
        let outcome = |name, status, elapsed| Outcome {
            name,
            status,
            elapsed,
            skipped: 0,
        };
        let outcomes = [
            outcome("deps", Status::Passed, Duration::from_millis(340)),
            outcome(
                "unsafe-audit",
                Status::Passed,
                Duration::from_millis(12_060),
            ),
            outcome("test", Status::Failed, Duration::from_secs(125)),
        ];
        let tools = Later {
            name: "tools",
            task: "roadmap M5.1",
            in_ci: true,
        };
        assert_eq!(
            summary(&outcomes, &[&tools]),
            "== summary\n\
             deps          ok          0.3 s\n\
             unsafe-audit  ok         12.1 s\n\
             test          FAILED    125.0 s\n\
             tools         not yet implemented (roadmap M5.1)\n\
             ci: FAILED: 1 of 3 steps failed: test; not yet implemented: tools\n"
        );
        assert_eq!(
            summary(&[], &[]),
            "== summary\nci: ok: 0 of 0 steps passed\n"
        );
    }

    #[test]
    fn ci_runs_deps_first_then_the_documented_order() {
        let steps: Vec<(&str, Role)> = CI.iter().map(|check| (check.name, check.role)).collect();
        assert_eq!(
            steps,
            [
                ("deps", Role::Gate),
                ("fmt", Role::Independent),
                ("clippy", Role::Compiles),
                ("test", Role::Compiles),
                ("golden", Role::Compiles),
                ("layers", Role::Independent),
                ("crates", Role::Independent),
                ("features", Role::Independent),
                ("unsafe-audit", Role::Independent),
                ("headers", Role::Independent),
                ("workflows", Role::Independent),
                ("ucd", Role::Independent),
                ("theme", Role::Independent),
            ]
        );
        // Only the test step's output is read for `SKIPPED:` lines.
        let scanned: Vec<&str> = CI
            .iter()
            .filter(|check| matches!(check.step, Step::Tests(_)))
            .map(|check| check.name)
            .collect();
        assert_eq!(scanned, ["test"]);
        let pending: Vec<&str> = LATER
            .iter()
            .filter(|later| later.in_ci)
            .map(|later| later.name)
            .collect();
        assert_eq!(pending, ["tools"]);
    }

    #[test]
    fn every_step_runs_what_its_heading_says() {
        let expected = [
            ("deps", None),
            ("fmt", Some("cargo fmt --all -- --check")),
            (
                "clippy",
                Some("cargo clippy --workspace --all-targets -- -D warnings"),
            ),
            ("test", Some("cargo test --workspace")),
            ("golden", None),
            ("layers", None),
            ("crates", None),
            ("features", None),
            ("unsafe-audit", None),
            ("headers", None),
            ("workflows", None),
            ("ucd", None),
            ("theme", None),
        ];
        assert_eq!(CI.len(), expected.len());
        for (check, (name, command)) in CI.iter().zip(expected) {
            assert_eq!(check.name, name);
            match (check.step, command) {
                (Step::Cargo(args) | Step::Tests(args), Some(command)) => {
                    assert_eq!(cargo::display(args), command, "{name}");
                    assert_eq!(check.about, command, "{name}");
                }
                // `golden` is a command of its own, run by `main` for its
                // `--bless`: the step runs what the command runs without it.
                (Step::Own(run), None) if name == golden::NAME => {
                    let golden_check: fn(&Path) -> Result<Report, Error> = golden::check;
                    assert!(std::ptr::fn_addr_eq(run, golden_check));
                }
                (Step::Own(run), None) => {
                    let own = COMMANDS
                        .iter()
                        .find(|command| command.name == name)
                        .expect("the step is also a command");
                    assert!(
                        matches!(own.step, Step::Own(same) if std::ptr::fn_addr_eq(same, run)),
                        "{name}"
                    );
                }
                _ => panic!("`{name}` runs the wrong kind of step"),
            }
        }
        // And each command runs its own check.
        let own = |name: &str| match COMMANDS.iter().find(|c| c.name == name).map(|c| c.step) {
            Some(Step::Own(run)) => run,
            _ => panic!("`{name}` is not one of this tool's checks"),
        };
        let deps_run: fn(&Path) -> Result<Report, Error> = deps::run;
        let layers_run: fn(&Path) -> Result<Report, Error> = layers::run;
        let crates_run: fn(&Path) -> Result<Report, Error> = crates::run;
        let features_run: fn(&Path) -> Result<Report, Error> = features::run;
        let audit_run: fn(&Path) -> Result<Report, Error> = unsafe_audit::run;
        let headers_run: fn(&Path) -> Result<Report, Error> = headers::run;
        let workflows_run: fn(&Path) -> Result<Report, Error> = workflows::run;
        let ucd_check: fn(&Path) -> Result<Report, Error> = ucd::check;
        let ucd_write: fn(&Path) -> Result<Report, Error> = ucd::write;
        let theme_run: fn(&Path) -> Result<Report, Error> = theme::run;
        assert!(std::ptr::fn_addr_eq(own("deps"), deps_run));
        assert!(std::ptr::fn_addr_eq(own("layers"), layers_run));
        assert!(std::ptr::fn_addr_eq(own("crates"), crates_run));
        assert!(std::ptr::fn_addr_eq(own("features"), features_run));
        assert!(std::ptr::fn_addr_eq(own("unsafe-audit"), audit_run));
        assert!(std::ptr::fn_addr_eq(own("headers"), headers_run));
        assert!(std::ptr::fn_addr_eq(own("workflows"), workflows_run));
        assert!(std::ptr::fn_addr_eq(own("theme"), theme_run));
        // `ucd` as a command and as the step of `ci` only checks; the
        // writing form has the same name and heading.
        assert!(std::ptr::fn_addr_eq(own("ucd"), ucd_check));
        assert!(matches!(UCD_WRITE.step, Step::Own(run) if std::ptr::fn_addr_eq(run, ucd_write)));
        assert_eq!((UCD_WRITE.name, UCD_WRITE.about), (UCD.name, UCD.about));
        assert!(!COMMANDS.iter().chain(CI).any(|check| matches!(
            check.step,
            Step::Own(run) if std::ptr::fn_addr_eq(run, ucd_write)
        )));
    }

    #[test]
    fn command_names_are_unique() {
        let mut names: Vec<&str> = COMMANDS
            .iter()
            .map(|check| check.name)
            .chain(LATER.iter().map(|later| later.name))
            .chain(["ci", "fuzz-smoke", "site", golden::NAME, crate::bench::NAME])
            .collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "{names:?}");
    }
}
