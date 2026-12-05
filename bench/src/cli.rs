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

//! The command line, `[FILTER] [--save --machine NAME]`, and the report
//! (ADR-0035).
//!
//! - **The filter** is a substring of the suite names, as `cargo test`
//!   filters: every suite whose name contains it runs, and all of them
//!   without one. A filter that matches no suite is an error.
//! - **A run compares and reports.** Each suite's median and p95 are
//!   printed as it finishes. Where the baseline was recorded on a machine
//!   with the same [`Facts`], each median is shown with its change from the
//!   baseline's, and one more than [`SLOWER_PERCENT`] slower is marked.
//!   Where the facts differ, the report says which machine the baseline
//!   is from and shows no changes. A slower suite never fails the run.
//! - **`--save --machine NAME`** merges the measured suites into the
//!   baseline ([`Baseline::merge`]) and writes it, once every suite ran. It
//!   refuses, before measuring anything, to merge into a file recorded on
//!   another machine.
//!
//! [`run`] returns an error, which exits 1, only for a bad argument, a
//! filter that matches nothing, a failed suite, a baseline that cannot be
//! read, parsed or written, a refused merge, or a report that cannot be
//! written.

use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;

use cargobay_core::CoreError;
use cargobay_core::cli::Args;

use crate::BenchError;
use crate::baseline::{Baseline, Entry, Facts, Machine};
use crate::error::{printable, shown};
use crate::harness::{Settings, Suite, Summary, prime_allocator, run_suite};

/// How much slower than the baseline a median must be, in percent, to be
/// marked: `docs/04-quality.md` asks a change that slows a suite by more
/// than this to say so and why.
pub const SLOWER_PERCENT: u64 = 10;

/// What the command line asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Run only the suites whose names contain this.
    pub filter: Option<String>,
    /// Write the measured suites into the baseline.
    pub save: bool,
    /// The machine's name for `--save`.
    pub machine: Option<String>,
    /// Show the usage instead of running.
    pub help: bool,
}

impl Options {
    /// Reads `args`, the arguments without the program's name.
    ///
    /// `--help` or `-h` wins over anything else given. Otherwise there may
    /// be one filter; `--save` needs `--machine NAME` (also
    /// `--machine=NAME`), and `--machine` needs `--save`. A name must not be
    /// blank or hold a control character.
    ///
    /// # Errors
    ///
    /// [`BenchError::Usage`] saying what is wrong.
    pub fn parse(mut args: Args) -> Result<Self, BenchError> {
        let usage = |error: CoreError| BenchError::Usage(error.to_string());
        // Both are taken, so that `-h --help` is no unexpected argument.
        let help = args.flag("--help") | args.flag("-h");
        if help {
            return Ok(Self {
                help,
                ..Self::default()
            });
        }
        let save = args.flag("--save");
        let machine = args.value("--machine").map_err(usage)?;
        let filter = match args.finish().map_err(usage)?.as_slice() {
            [] => None,
            [filter] => Some(filter.clone()),
            [_, extra, ..] => {
                return Err(BenchError::Usage(format!(
                    "only one filter is taken, but `{extra}` came after the first"
                )));
            }
        };
        match (save, &machine) {
            (true, None) => {
                return Err(BenchError::Usage(
                    "`--save` needs `--machine NAME`, the name of this machine, which the \
                     baseline records"
                        .to_string(),
                ));
            }
            (false, Some(_)) => {
                return Err(BenchError::Usage(
                    "`--machine` names the machine for `--save`, so it needs `--save` too"
                        .to_string(),
                ));
            }
            _ => {}
        }
        if let Some(name) = &machine {
            if name.trim().is_empty() {
                return Err(BenchError::Usage(
                    "`--machine` needs a name, not a blank one".to_string(),
                ));
            }
            if name.chars().any(char::is_control) {
                return Err(BenchError::Usage(
                    "`--machine` needs a name without control characters".to_string(),
                ));
            }
        }
        Ok(Self {
            filter,
            save,
            machine,
            help,
        })
    }
}

/// The suites whose names contain `filter`, in their order; all of them
/// without a filter.
///
/// # Errors
///
/// [`BenchError::NoSuiteMatches`] when none does.
pub fn select<'a>(suites: &'a [Suite], filter: Option<&str>) -> Result<Vec<&'a Suite>, BenchError> {
    let selected: Vec<&Suite> = suites
        .iter()
        .filter(|suite| filter.is_none_or(|filter| suite.name.contains(filter)))
        .collect();
    if selected.is_empty() {
        return Err(BenchError::NoSuiteMatches {
            filter: filter.unwrap_or_default().to_string(),
        });
    }
    Ok(selected)
}

/// The text of `--help`, which lists `suites`.
pub fn usage(suites: &[Suite]) -> String {
    let mut text = format!(
        "Usage: cargo xtask bench [FILTER] [--save --machine NAME]\n\
         \n\
         Runs the suites whose names contain FILTER (all of them without one) in a release\n\
         build, and prints each one's median and p95 per iteration. Where bench/baseline.json\n\
         was recorded on a machine with the same OS, architecture, thread count and CPU model,\n\
         it shows each median's change and marks one more than {SLOWER_PERCENT}% slower.\n\
         \n\
         Options:\n  \
         --save          Write the suites measured into bench/baseline.json, keeping its\n                  \
         other suites; refused if the file was recorded on another machine\n  \
         --machine NAME  With --save: this machine's name, which the file records\n  \
         --help, -h      Show this text\n\
         \n\
         Exit status: 0 when every suite ran, slower ones included; 1 for a bad argument, a\n\
         filter that matches no suite, a failed suite, a baseline that cannot be read,\n\
         parsed or written, a --save refused because the baseline was recorded on another\n\
         machine, or a report that cannot be written.\n\
         \n\
         Suites:\n"
    );
    for suite in suites {
        // Writing to a `String` cannot fail.
        let _ = writeln!(text, "  {}", suite.name);
    }
    text
}

/// Whether a median of `now_ns` is more than [`SLOWER_PERCENT`] slower than
/// the baseline's `baseline_ns`.
pub fn is_slower(baseline_ns: u64, now_ns: u64) -> bool {
    u128::from(now_ns) * 100 > u128::from(baseline_ns) * u128::from(100 + SLOWER_PERCENT)
}

/// The change from `baseline_ns` to `now_ns`, in percent; `None` when the
/// baseline is 0, which no change is a percentage of.
pub fn change_percent(baseline_ns: u64, now_ns: u64) -> Option<f64> {
    if baseline_ns == 0 {
        return None;
    }
    let (base, now) = (baseline_ns as f64, now_ns as f64);
    Some((now - base) / base * 100.0)
}

/// `ns` for people: `850 ns`, `12.3 µs`, `1.52 ms`, `2.40 s`, with three
/// significant digits from a microsecond on.
pub fn duration(ns: u64) -> String {
    let (value, unit) = match ns {
        0..1_000 => return format!("{ns} ns"),
        1_000..1_000_000 => (ns as f64 / 1e3, "µs"),
        1_000_000..1_000_000_000 => (ns as f64 / 1e6, "ms"),
        _ => (ns as f64 / 1e9, "s"),
    };
    if value < 10.0 {
        format!("{value:.2} {unit}")
    } else if value < 100.0 {
        format!("{value:.1} {unit}")
    } else {
        format!("{value:.0} {unit}")
    }
}

/// The rest of the row of `name`, after its name column, for a suite that
/// ran and measured `summary`: its median, p95 and samples, then, where
/// `compared` is the baseline of a machine like this one, the change from
/// that baseline's median for `name` or why there is none, and the mark of
/// a median more than [`SLOWER_PERCENT`] slower. The `bool` says whether
/// the row has the mark.
fn row(name: &str, summary: &Summary, compared: Option<&Baseline>) -> (String, bool) {
    let mut line = format!(
        "median {:>9}  p95 {:>9}  {:>4} samples",
        duration(summary.median_ns),
        duration(summary.p95_ns),
        summary.samples
    );
    let Some(baseline) = compared else {
        return (line, false);
    };
    let Some(entry) = baseline.suites.get(name) else {
        line.push_str("  (not in the baseline)");
        return (line, false);
    };
    match change_percent(entry.median_ns, summary.median_ns) {
        Some(percent) => {
            let _ = write!(line, "  {percent:+.1}%");
        }
        None => line.push_str("  (the baseline's median is 0 ns)"),
    }
    let slower = is_slower(entry.median_ns, summary.median_ns);
    if slower {
        let _ = write!(line, "  SLOWER by more than {SLOWER_PERCENT}%");
    }
    (line, slower)
}

/// Runs the suites `options` selects from `suites`, with `settings`, and
/// reports to `out`, comparing with the baseline at `path` where it was
/// recorded on a machine with this one's `facts`. With `--save`, writes the
/// baseline after every suite ran, keeping the file's suites that are still
/// in `suites`. Before the first suite it primes the allocator
/// ([`prime_allocator`]).
///
/// # Errors
///
/// [`BenchError::NoSuiteMatches`]; [`BenchError::Read`] or
/// [`BenchError::Parse`] for the baseline, and
/// [`BenchError::OtherMachine`] for a `--save` into another machine's,
/// before any suite runs; [`BenchError::SuitesFailed`] after the others
/// ran (nothing is saved then); [`BenchError::Write`];
/// [`BenchError::Output`].
pub fn run(
    options: &Options,
    suites: &[Suite],
    settings: &Settings,
    path: &Path,
    facts: &Facts,
    out: &mut dyn Write,
) -> Result<(), BenchError> {
    let selected = select(suites, options.filter.as_deref())?;
    let baseline = Baseline::read(path)?;
    let machine = match (&options.machine, options.save) {
        (Some(name), true) => Some(Machine {
            name: name.clone(),
            facts: facts.clone(),
        }),
        _ => None,
    };
    if let (Some(machine), Some(existing)) = (&machine, &baseline) {
        existing
            .check_machine(machine)
            .map_err(|detail| BenchError::OtherMachine {
                path: path.to_path_buf(),
                detail,
            })?;
    }
    let output = BenchError::Output;
    // The baseline's suites, if they were measured on a machine like this.
    let compared = baseline
        .as_ref()
        .filter(|baseline| baseline.machine.facts == *facts);

    let count = selected.len();
    let suites_word = if count == 1 { "suite" } else { "suites" };
    let matching = match &options.filter {
        Some(filter) => format!(" whose names contain `{}`", printable(filter)),
        None => String::new(),
    };
    writeln!(out, "running {count} {suites_word}{matching}").map_err(output)?;
    match (&baseline, compared) {
        (None, _) => writeln!(
            out,
            "no baseline at `{}`: nothing to compare with",
            shown(path)
        ),
        (Some(baseline), Some(_)) => writeln!(
            out,
            "comparing with `{}`, recorded on `{}` ({})",
            shown(path),
            printable(&baseline.machine.name),
            baseline.machine.facts.describe()
        ),
        (Some(baseline), None) => writeln!(
            out,
            "the baseline was recorded on `{}`, which is not this machine ({} there, {} here): \
             no changes are shown",
            printable(&baseline.machine.name),
            baseline.machine.facts.describe(),
            facts.describe()
        ),
    }
    .map_err(output)?;
    if cfg!(debug_assertions) {
        writeln!(
            out,
            "note: this build has debug assertions on, so its timings do not compare with a \
             release build's; `cargo xtask bench` builds in release"
        )
        .map_err(output)?;
    }

    let width = selected
        .iter()
        .map(|suite| suite.name.len())
        .max()
        .unwrap_or(0);
    let mut measured: Vec<(String, Summary)> = Vec::with_capacity(count);
    let mut failed = Vec::new();
    let mut slower = Vec::new();
    // So that no suite's numbers depend on which ran before it.
    prime_allocator();
    for suite in &selected {
        write!(out, "{:<width$}  ", suite.name).map_err(output)?;
        out.flush().map_err(output)?;
        let summary = match run_suite(suite, settings) {
            Ok(summary) => summary,
            Err(error) => {
                writeln!(out, "FAILED: {}", printable(&error.to_string())).map_err(output)?;
                failed.push(suite.name.to_string());
                continue;
            }
        };
        let (line, marked) = row(suite.name, &summary, compared);
        if marked {
            slower.push(suite.name);
        }
        writeln!(out, "{line}").map_err(output)?;
        out.flush().map_err(output)?;
        measured.push((suite.name.to_string(), summary));
    }

    let ran = measured.len();
    let mut last = format!("{ran} of {count} {suites_word} ran");
    if compared.is_some() {
        if slower.is_empty() {
            let _ = write!(
                last,
                "; no median is more than {SLOWER_PERCENT}% slower than the baseline's"
            );
        } else {
            let _ = write!(
                last,
                "; {} more than {SLOWER_PERCENT}% slower than the baseline's: {} (a change that \
                 does this says so and why, docs/04-quality.md)",
                slower.len(),
                slower.join(", ")
            );
        }
    }
    writeln!(out, "{last}").map_err(output)?;
    if !failed.is_empty() {
        return Err(BenchError::SuitesFailed { names: failed });
    }
    if let Some(machine) = machine {
        let name = machine.name.clone();
        let known: Vec<&str> = suites.iter().map(|suite| suite.name).collect();
        let merged = Baseline::merge(
            baseline,
            machine,
            measured
                .into_iter()
                .map(|(name, summary)| (name, Entry::from(summary))),
            &known,
        )
        .map_err(|detail| BenchError::OtherMachine {
            path: path.to_path_buf(),
            detail,
        })?;
        merged.write(path)?;
        writeln!(
            out,
            "saved {ran} {suites_word} to `{}`, recorded on `{}`; it holds {} now",
            shown(path),
            printable(&name),
            merged.suites.len()
        )
        .map_err(output)?;
    }
    out.flush().map_err(output)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;
    use crate::harness::Bencher;
    use crate::testing::{TempDir, facts};

    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(Args::new(args.iter().copied()).unwrap()).map_err(|e| e.to_string())
    }

    #[test]
    fn options_are_a_filter_and_save_with_a_machine() {
        assert_eq!(parse(&[]), Ok(Options::default()));
        assert_eq!(
            parse(&["text"]),
            Ok(Options {
                filter: Some("text".to_string()),
                ..Options::default()
            })
        );
        let saving = Options {
            filter: Some("text/rope".to_string()),
            save: true,
            machine: Some("MSI Pulse GL66".to_string()),
            help: false,
        };
        for args in [
            &["text/rope", "--save", "--machine", "MSI Pulse GL66"][..],
            &["--save", "--machine=MSI Pulse GL66", "text/rope"],
            &["--machine", "MSI Pulse GL66", "--save", "--", "text/rope"],
        ] {
            assert_eq!(parse(args), Ok(saving.clone()), "{args:?}");
        }
        // `--help` wins over anything else.
        for args in [&["--help"][..], &["-h"], &["text", "--bogus", "--help"]] {
            assert_eq!(
                parse(args),
                Ok(Options {
                    help: true,
                    ..Options::default()
                })
            );
        }
    }

    #[test]
    fn bad_arguments_are_usage_errors() {
        assert_eq!(
            parse(&["--save"]).unwrap_err(),
            "`--save` needs `--machine NAME`, the name of this machine, which the baseline \
             records"
        );
        assert_eq!(
            parse(&["--machine", "laptop"]).unwrap_err(),
            "`--machine` names the machine for `--save`, so it needs `--save` too"
        );
        assert_eq!(
            parse(&["--save", "--machine"]).unwrap_err(),
            "option `--machine` (argument 2) needs a value"
        );
        assert_eq!(
            parse(&["--save", "--machine= "]).unwrap_err(),
            "`--machine` needs a name, not a blank one"
        );
        assert_eq!(
            parse(&["--save", "--machine", "a\u{1b}[2K"]).unwrap_err(),
            "`--machine` needs a name without control characters"
        );
        assert_eq!(
            parse(&["text", "rope"]).unwrap_err(),
            "only one filter is taken, but `rope` came after the first"
        );
        assert_eq!(
            parse(&["--fast"]).unwrap_err(),
            "unexpected argument `--fast` (argument 1)"
        );
        assert_eq!(
            parse(&["--save", "--save", "--machine", "x"]).unwrap_err(),
            "unexpected argument `--save` (argument 2)"
        );
    }

    fn fast(b: &mut Bencher) -> Result<(), BenchError> {
        b.iter(|| std::hint::black_box(3_u64).pow(3));
        Ok(())
    }

    fn broken(_: &mut Bencher) -> Result<(), BenchError> {
        Err(BenchError::Check("its check failed".to_string()))
    }

    const FAKES: &[Suite] = &[
        Suite {
            name: "fake/a/one",
            run: fast,
        },
        Suite {
            name: "fake/a/two",
            run: fast,
        },
        Suite {
            name: "fake/b",
            run: fast,
        },
    ];

    #[test]
    fn the_filter_is_a_substring_and_must_match() {
        let names = |filter: Option<&str>| -> Vec<&str> {
            select(FAKES, filter)
                .unwrap()
                .iter()
                .map(|suite| suite.name)
                .collect()
        };
        assert_eq!(names(None), ["fake/a/one", "fake/a/two", "fake/b"]);
        assert_eq!(names(Some("fake")), ["fake/a/one", "fake/a/two", "fake/b"]);
        assert_eq!(names(Some("a/")), ["fake/a/one", "fake/a/two"]);
        assert_eq!(names(Some("two")), ["fake/a/two"]);
        assert_eq!(names(Some("")), ["fake/a/one", "fake/a/two", "fake/b"]);
        let error = select(FAKES, Some("nosuchsuite")).unwrap_err();
        assert!(
            matches!(&error, BenchError::NoSuiteMatches { filter } if filter == "nosuchsuite"),
            "{error:?}"
        );
        // Case matters, as in `cargo test`.
        assert!(select(FAKES, Some("FAKE")).is_err());
    }

    #[test]
    fn the_usage_lists_every_suite() {
        let text = usage(FAKES);
        assert!(text.starts_with("Usage: cargo xtask bench [FILTER] [--save --machine NAME]\n"));
        assert!(
            text.ends_with("Suites:\n  fake/a/one\n  fake/a/two\n  fake/b\n"),
            "{text}"
        );
    }

    #[test]
    fn a_median_more_than_ten_percent_slower_is_marked() {
        assert!(!is_slower(1_000, 1_000));
        assert!(!is_slower(1_000, 1_100), "exactly 10% is not more");
        assert!(is_slower(1_000, 1_101));
        assert!(!is_slower(1_000, 500), "faster is never slower");
        assert!(is_slower(0, 1));
        assert!(!is_slower(0, 0));
        assert!(!is_slower(u64::MAX, u64::MAX), "no overflow");
        assert_eq!(change_percent(1_000, 1_100), Some(10.0));
        assert_eq!(change_percent(1_000, 950), Some(-5.0));
        assert_eq!(change_percent(0, 5), None);
    }

    #[test]
    fn durations_are_shown_in_readable_units() {
        assert_eq!(duration(0), "0 ns");
        assert_eq!(duration(999), "999 ns");
        assert_eq!(duration(1_000), "1.00 µs");
        assert_eq!(duration(12_345), "12.3 µs");
        assert_eq!(duration(123_456), "123 µs");
        assert_eq!(duration(1_520_000), "1.52 ms");
        assert_eq!(duration(120_400_000), "120 ms");
        assert_eq!(duration(2_400_000_000), "2.40 s");
        assert_eq!(duration(u64::MAX), "18446744074 s");
    }

    /// Settings that finish at once.
    const QUICK: Settings = Settings {
        warm_up: Duration::ZERO,
        sample_target: Duration::from_micros(20),
        budget: Duration::ZERO,
        min_samples: 3,
        max_samples: 3,
    };

    /// Runs `options` on `suites` against the baseline at `path`, with
    /// `facts`; returns what it printed, or the error.
    fn report(
        args: &[&str],
        suites: &[Suite],
        path: &Path,
        facts: &Facts,
    ) -> Result<String, String> {
        let options = parse(args)?;
        let mut out = Vec::new();
        run(&options, suites, &QUICK, path, facts, &mut out).map_err(|e| e.to_string())?;
        Ok(String::from_utf8(out).unwrap())
    }

    /// A baseline of `entries` on the machine `name` with `facts`.
    fn write_baseline(path: &Path, name: &str, facts: Facts, entries: &[(&str, u64)]) {
        let baseline = Baseline {
            machine: Machine {
                name: name.to_string(),
                facts,
            },
            suites: entries
                .iter()
                .map(|&(suite, median_ns)| {
                    (
                        suite.to_string(),
                        Entry {
                            median_ns,
                            p95_ns: median_ns,
                            samples: 10,
                        },
                    )
                })
                .collect(),
        };
        baseline.write(path).unwrap();
    }

    #[test]
    fn without_a_baseline_a_run_only_reports() {
        let dir = TempDir::new("report-none");
        let path = dir.path().join("baseline.json");
        let text = report(&["fake/a"], FAKES, &path, &facts()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "running 2 suites whose names contain `fake/a`");
        assert!(lines[1].starts_with("no baseline at `"), "{text}");
        assert!(
            lines[1].ends_with("baseline.json`: nothing to compare with"),
            "{text}"
        );
        let rows: Vec<&&str> = lines.iter().filter(|l| l.starts_with("fake/")).collect();
        assert_eq!(rows.len(), 2, "{text}");
        assert!(rows[0].starts_with("fake/a/one  median "), "{text}");
        assert!(rows[0].ends_with("   3 samples"), "{text}");
        assert_eq!(lines.last(), Some(&"2 of 2 suites ran"));
        assert!(!path.exists(), "a run without --save wrote the baseline");
    }

    /// A routine of at least 20 µs, whatever the machine: its median is
    /// above a 1 ns baseline and below a 1 s one.
    fn sleeps(b: &mut Bencher) -> Result<(), BenchError> {
        b.iter(|| std::thread::sleep(Duration::from_micros(20)));
        Ok(())
    }

    #[test]
    fn a_run_on_the_same_machine_shows_changes_and_marks_slower_medians() {
        let dir = TempDir::new("report-same");
        let path = dir.path().join("baseline.json");
        let suites = ["fake/zero", "fake/faster", "fake/slower", "fake/new"]
            .map(|name| Suite { name, run: sleeps });
        write_baseline(
            &path,
            "laptop",
            facts(),
            &[
                ("fake/zero", 0),
                ("fake/faster", 1_000_000_000),
                ("fake/slower", 1),
            ],
        );
        // The run succeeds (exit 0) with slower suites.
        let text = report(&[], &suites, &path, &facts()).unwrap();
        assert!(
            text.contains("comparing with `")
                && text.contains(
                    "`, recorded on `laptop` (linux x86_64, 16 threads, CPU \"11th Gen Intel(R) \
                     Core(TM) i7-11800H @ 2.30GHz\")\n"
                ),
            "{text}"
        );
        let row = |name: &str| {
            text.lines()
                .find(|line| line.starts_with(name))
                .unwrap_or_else(|| panic!("no row for {name}:\n{text}"))
                .to_string()
        };
        assert!(
            row("fake/zero")
                .ends_with(" samples  (the baseline's median is 0 ns)  SLOWER by more than 10%"),
            "{text}"
        );
        assert!(row("fake/faster").contains(" samples  -"), "{text}");
        let slower = row("fake/slower");
        assert!(slower.ends_with("%  SLOWER by more than 10%"), "{text}");
        assert!(slower.contains(" samples  +"), "{text}");
        assert!(
            row("fake/new").ends_with(" samples  (not in the baseline)"),
            "{text}"
        );
        assert!(
            text.ends_with(
                "4 of 4 suites ran; 2 more than 10% slower than the baseline's: fake/zero, \
                 fake/slower (a change that does this says so and why, docs/04-quality.md)\n"
            ),
            "{text}"
        );

        // Nothing slower: the last line says so.
        write_baseline(&path, "laptop", facts(), &[("fake/faster", 1_000_000_000)]);
        let text = report(&["faster"], &suites, &path, &facts()).unwrap();
        assert!(
            text.ends_with(
                "1 of 1 suite ran; no median is more than 10% slower than the baseline's\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_baseline_from_another_machine_is_named_and_not_compared() {
        let dir = TempDir::new("report-other");
        let path = dir.path().join("baseline.json");
        let mut other = facts();
        other.threads = 4;
        write_baseline(&path, "desktop", other, &[("fake/b", 1)]);
        let text = report(&["fake/b"], FAKES, &path, &facts()).unwrap();
        assert!(
            text.contains(
                "the baseline was recorded on `desktop`, which is not this machine (linux \
                 x86_64, 4 threads, CPU"
            ),
            "{text}"
        );
        assert!(text.contains("no changes are shown"), "{text}");
        assert!(!text.contains('%'), "{text}");
        assert!(text.ends_with("\n1 of 1 suite ran\n"), "{text}");
    }

    #[test]
    fn save_merges_into_the_file_and_keeps_other_suites() {
        let dir = TempDir::new("report-save");
        let path = dir.path().join("baseline.json");
        // First save: only what ran.
        let text = report(
            &["fake/a", "--save", "--machine", "laptop"],
            FAKES,
            &path,
            &facts(),
        )
        .unwrap();
        assert!(text.contains("saved 2 suites to `"), "{text}");
        assert!(
            text.ends_with("`, recorded on `laptop`; it holds 2 now\n"),
            "{text}"
        );
        let saved = Baseline::read(&path).unwrap().unwrap();
        assert_eq!(saved.machine.name, "laptop");
        assert_eq!(saved.machine.facts, facts());
        let names: Vec<&str> = saved.suites.keys().map(String::as_str).collect();
        assert_eq!(names, ["fake/a/one", "fake/a/two"]);
        assert!(saved.suites.values().all(|entry| entry.samples == 3));

        // A suite that no longer exists is dropped; the others are kept.
        let mut edited = saved.clone();
        edited.suites.insert(
            "fake/gone".to_string(),
            Entry {
                median_ns: 5,
                p95_ns: 5,
                samples: 10,
            },
        );
        edited.write(&path).unwrap();
        report(
            &["fake/b", "--save", "--machine", "laptop"],
            FAKES,
            &path,
            &facts(),
        )
        .unwrap();
        let merged = Baseline::read(&path).unwrap().unwrap();
        let names: Vec<&str> = merged.suites.keys().map(String::as_str).collect();
        assert_eq!(names, ["fake/a/one", "fake/a/two", "fake/b"]);
        assert_eq!(merged.suites["fake/a/one"], saved.suites["fake/a/one"]);
    }

    #[test]
    fn save_refuses_another_machine_s_file_before_running() {
        let dir = TempDir::new("report-refuse");
        let path = dir.path().join("baseline.json");
        write_baseline(&path, "desktop", facts(), &[("fake/b", 7)]);
        let before = std::fs::read(&path).unwrap();
        let error = report(
            &["--save", "--machine", "laptop"],
            &[Suite {
                name: "fake/b",
                run: broken,
            }],
            &path,
            &facts(),
        )
        .unwrap_err();
        assert!(error.starts_with("refusing to merge into `"), "{error}");
        assert!(
            error.ends_with(
                "baseline.json`: it was recorded on `desktop`, not on `laptop`; one baseline \
                 never mixes machines, so move the file aside to record one on this machine"
            ),
            "{error}"
        );
        // The same name on other facts is refused too.
        let mut other = facts();
        other.cpu = "another CPU".to_string();
        let error = report(&["--save", "--machine", "desktop"], FAKES, &path, &other).unwrap_err();
        assert!(
            error.contains("it was recorded on `desktop` as linux x86_64"),
            "{error}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before, "the file changed");
    }

    #[test]
    fn a_failed_suite_fails_the_run_after_the_others_and_saves_nothing() {
        let dir = TempDir::new("report-failed");
        let path = dir.path().join("baseline.json");
        let suites = [
            Suite {
                name: "fake/broken",
                run: broken,
            },
            Suite {
                name: "fake/fine",
                run: fast,
            },
        ];
        let options = parse(&["--save", "--machine", "laptop"]).unwrap();
        let mut out = Vec::new();
        let error = run(&options, &suites, &QUICK, &path, &facts(), &mut out).unwrap_err();
        assert_eq!(error.to_string(), "1 suite failed: fake/broken");
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("fake/broken  FAILED: suite `fake/broken` failed: its check failed\n"),
            "{text}"
        );
        assert!(text.contains("fake/fine    median "), "{text}");
        assert!(text.ends_with("1 of 2 suites ran\n"), "{text}");
        assert!(
            !path.exists(),
            "a run with a failed suite saved the baseline"
        );
    }

    #[test]
    fn a_bad_baseline_or_filter_fails_before_any_suite_runs() {
        let dir = TempDir::new("report-bad");
        let path = dir.path().join("baseline.json");
        std::fs::write(&path, "{ not json").unwrap();
        let suites = [Suite {
            name: "fake/broken",
            run: broken,
        }];
        let options = Options::default();
        let mut out = Vec::new();
        let error = run(&options, &suites, &QUICK, &path, &facts(), &mut out).unwrap_err();
        assert!(matches!(error, BenchError::Parse { .. }), "{error:?}");
        assert!(out.is_empty(), "it ran before reading the baseline");

        let options = parse(&["nosuchsuite"]).unwrap();
        let error = run(&options, &suites, &QUICK, &path, &facts(), &mut out).unwrap_err();
        assert!(
            matches!(error, BenchError::NoSuiteMatches { .. }),
            "{error:?}"
        );
        assert!(out.is_empty());
    }

    // The reports below are compared whole. A run's numbers are timings, so
    // each test takes them from the baseline a `--save` wrote, which holds
    // the summaries the report printed, or from the report itself; and it
    // compares with baselines whose result no timing can change: a median
    // of 0 ns, 1 ns, or u64::MAX ns.

    /// [`facts`], as the report describes them.
    const REFERENCE: &str =
        "linux x86_64, 16 threads, CPU \"11th Gen Intel(R) Core(TM) i7-11800H @ 2.30GHz\"";

    /// The line a build with debug assertions prints under the header, as
    /// `cargo test` builds by default; nothing in a release build.
    fn debug_note() -> &'static str {
        if cfg!(debug_assertions) {
            "note: this build has debug assertions on, so its timings do not compare with a \
             release build's; `cargo xtask bench` builds in release\n"
        } else {
            ""
        }
    }

    /// The header of a run that prints `running` first and compares with
    /// the baseline at `path`, recorded on `name` with [`facts`].
    fn compared_header(running: &str, path: &Path, name: &str) -> String {
        format!(
            "{running}\ncomparing with `{}`, recorded on `{name}` ({REFERENCE})\n{}",
            path.display(),
            debug_note()
        )
    }

    /// The row the report prints for `name` in a column `width` wide, with
    /// `median` and `p95` as shown and 3 samples, then `rest`.
    fn row_text(name: &str, width: usize, median: &str, p95: &str, rest: &str) -> String {
        format!("{name:<width$}  median {median:>9}  p95 {p95:>9}     3 samples{rest}\n")
    }

    /// [`row_text`] of the numbers in `entry`, which the run saved.
    fn saved_row(name: &str, width: usize, entry: Entry, rest: &str) -> String {
        assert_eq!(entry.samples, 3, "{name} was saved with other samples");
        row_text(
            name,
            width,
            &duration(entry.median_ns),
            &duration(entry.p95_ns),
            rest,
        )
    }

    /// The median and p95 that `text`'s row for `name` shows: the nine
    /// characters after `median ` and after `p95 `, trimmed.
    fn shown_numbers(text: &str, name: &str) -> (String, String) {
        let row = text
            .lines()
            .find(|line| line.starts_with(&format!("{name} ")))
            .unwrap_or_else(|| panic!("no row for {name}:\n{text}"));
        let field = |marker: &str| -> String {
            let (_, after) = row
                .split_once(marker)
                .unwrap_or_else(|| panic!("no `{marker}` in {row}"));
            let field: String = after.chars().take(9).collect();
            field.trim_start().to_string()
        };
        (field("  median "), field("  p95 "))
    }

    /// Runs `args` on `suites` against the baseline at `path`, on a machine
    /// with [`facts`]; returns the report and the baseline the run saved.
    fn saved_report(args: &[&str], suites: &[Suite], path: &Path) -> (String, Baseline) {
        let text = report(args, suites, path, &facts()).unwrap();
        let saved = Baseline::read(path)
            .unwrap()
            .expect("the run saved the baseline");
        (text, saved)
    }

    /// `names`, each a suite that sleeps for 20 µs an iteration.
    fn sleepers<const N: usize>(names: [&'static str; N]) -> [Suite; N] {
        names.map(|name| Suite { name, run: sleeps })
    }

    #[test]
    fn a_first_save_reports_bare_rows_then_what_it_saved() {
        let dir = TempDir::new("exact-first-save");
        let path = dir.path().join("baseline.json");
        let (text, saved) =
            saved_report(&["fake/a", "--save", "--machine", "laptop"], FAKES, &path);
        assert_eq!(
            text,
            format!(
                "running 2 suites whose names contain `fake/a`\n\
                 no baseline at `{shown}`: nothing to compare with\n\
                 {note}{one}{two}\
                 2 of 2 suites ran\n\
                 saved 2 suites to `{shown}`, recorded on `laptop`; it holds 2 now\n",
                shown = path.display(),
                note = debug_note(),
                one = saved_row("fake/a/one", 10, saved.suites["fake/a/one"], ""),
                two = saved_row("fake/a/two", 10, saved.suites["fake/a/two"], ""),
            )
        );
    }

    #[test]
    fn a_suite_not_in_the_baseline_is_said_to_be_so_and_not_marked() {
        let dir = TempDir::new("exact-new");
        let path = dir.path().join("baseline.json");
        write_baseline(&path, "laptop", facts(), &[("fake/gone", 5)]);
        let suites = sleepers(["fake/new"]);
        let (text, saved) = saved_report(&["--save", "--machine", "laptop"], &suites, &path);
        assert_eq!(
            text,
            format!(
                "{header}{row}\
                 1 of 1 suite ran; no median is more than 10% slower than the baseline's\n\
                 saved 1 suite to `{shown}`, recorded on `laptop`; it holds 1 now\n",
                header = compared_header("running 1 suite", &path, "laptop"),
                row = saved_row(
                    "fake/new",
                    8,
                    saved.suites["fake/new"],
                    "  (not in the baseline)"
                ),
                shown = path.display(),
            )
        );
    }

    #[test]
    fn a_faster_median_shows_its_change_and_is_not_marked() {
        let dir = TempDir::new("exact-faster");
        let path = dir.path().join("baseline.json");
        write_baseline(&path, "laptop", facts(), &[("fake/max", u64::MAX)]);
        let suites = sleepers(["fake/max"]);
        let (text, saved) = saved_report(&["--save", "--machine", "laptop"], &suites, &path);
        assert_eq!(
            text,
            format!(
                "{header}{row}\
                 1 of 1 suite ran; no median is more than 10% slower than the baseline's\n\
                 saved 1 suite to `{shown}`, recorded on `laptop`; it holds 1 now\n",
                header = compared_header("running 1 suite", &path, "laptop"),
                row = saved_row("fake/max", 8, saved.suites["fake/max"], "  -100.0%"),
                shown = path.display(),
            )
        );
    }

    #[test]
    fn a_median_more_than_ten_percent_slower_shows_its_change_and_is_marked() {
        let dir = TempDir::new("exact-slower");
        let path = dir.path().join("baseline.json");
        write_baseline(&path, "laptop", facts(), &[("fake/one", 1)]);
        let suites = sleepers(["fake/one"]);
        // The run succeeds, and saves the slower median over the baseline's.
        let (text, saved) = saved_report(&["--save", "--machine", "laptop"], &suites, &path);
        let entry = saved.suites["fake/one"];
        // Against 1 ns, the change is a whole number of percent.
        let change = format!(
            "  +{}.0%  SLOWER by more than 10%",
            (entry.median_ns - 1) * 100
        );
        assert_eq!(
            text,
            format!(
                "{header}{row}\
                 1 of 1 suite ran; 1 more than 10% slower than the baseline's: fake/one (a change \
                 that does this says so and why, docs/04-quality.md)\n\
                 saved 1 suite to `{shown}`, recorded on `laptop`; it holds 1 now\n",
                header = compared_header("running 1 suite", &path, "laptop"),
                row = saved_row("fake/one", 8, entry, &change),
                shown = path.display(),
            )
        );
    }

    #[test]
    fn marked_suites_are_listed_in_the_order_they_ran() {
        let dir = TempDir::new("exact-order");
        let path = dir.path().join("baseline.json");
        write_baseline(
            &path,
            "laptop",
            facts(),
            &[("fake/zero", 0), ("fake/max", u64::MAX), ("fake/one", 1)],
        );
        // Not in the baseline's sorted order.
        let suites = sleepers(["fake/zero", "fake/max", "fake/one"]);
        let (text, saved) = saved_report(&["--save", "--machine", "laptop"], &suites, &path);
        let one = saved.suites["fake/one"];
        let one_change = format!(
            "  +{}.0%  SLOWER by more than 10%",
            (one.median_ns - 1) * 100
        );
        assert_eq!(
            text,
            format!(
                "{header}{zero}{max}{one}\
                 3 of 3 suites ran; 2 more than 10% slower than the baseline's: fake/zero, \
                 fake/one (a change that does this says so and why, docs/04-quality.md)\n\
                 saved 3 suites to `{shown}`, recorded on `laptop`; it holds 3 now\n",
                header = compared_header("running 3 suites", &path, "laptop"),
                zero = saved_row(
                    "fake/zero",
                    9,
                    saved.suites["fake/zero"],
                    "  (the baseline's median is 0 ns)  SLOWER by more than 10%"
                ),
                max = saved_row("fake/max", 9, saved.suites["fake/max"], "  -100.0%"),
                one = saved_row("fake/one", 9, one, &one_change),
                shown = path.display(),
            )
        );
    }

    #[test]
    fn the_baseline_is_compared_by_its_facts_not_its_name() {
        let dir = TempDir::new("exact-facts");
        let path = dir.path().join("baseline.json");
        write_baseline(&path, "desktop", facts(), &[("fake/max", u64::MAX)]);
        let suites = sleepers(["fake/max"]);
        let text = report(&[], &suites, &path, &facts()).unwrap();
        let (median, p95) = shown_numbers(&text, "fake/max");
        assert_eq!(
            text,
            format!(
                "{header}{row}\
                 1 of 1 suite ran; no median is more than 10% slower than the baseline's\n",
                header = compared_header("running 1 suite", &path, "desktop"),
                row = row_text("fake/max", 8, &median, &p95, "  -100.0%"),
            )
        );
    }

    #[test]
    fn a_baseline_from_another_machine_adds_nothing_to_the_rows() {
        let dir = TempDir::new("exact-other");
        let path = dir.path().join("baseline.json");
        let mut other = facts();
        other.threads = 4;
        // Compared, this 1 ns median would be marked.
        write_baseline(&path, "desktop", other, &[("fake/max", 1)]);
        let suites = sleepers(["fake/max"]);
        let text = report(&["max"], &suites, &path, &facts()).unwrap();
        let (median, p95) = shown_numbers(&text, "fake/max");
        assert_eq!(
            text,
            format!(
                "running 1 suite whose names contain `max`\n\
                 the baseline was recorded on `desktop`, which is not this machine (linux \
                 x86_64, 4 threads, CPU \"11th Gen Intel(R) Core(TM) i7-11800H @ 2.30GHz\" \
                 there, {REFERENCE} here): no changes are shown\n\
                 {note}{row}\
                 1 of 1 suite ran\n",
                note = debug_note(),
                row = row_text("fake/max", 8, &median, &p95, ""),
            )
        );
    }

    #[test]
    fn the_name_column_is_as_wide_as_the_longest_selected_name() {
        let dir = TempDir::new("exact-width");
        let path = dir.path().join("baseline.json");
        // `fake/a` selects the first two, the shorter first; the third,
        // longer than both, is not selected and does not widen the column.
        let suites = sleepers(["fake/a", "fake/abc", "fake/much/longer/name"]);
        let text = report(&["fake/a"], &suites, &path, &facts()).unwrap();
        let (a_median, a_p95) = shown_numbers(&text, "fake/a");
        let (abc_median, abc_p95) = shown_numbers(&text, "fake/abc");
        assert_eq!(
            text,
            format!(
                "running 2 suites whose names contain `fake/a`\n\
                 no baseline at `{shown}`: nothing to compare with\n\
                 {note}{a}{abc}\
                 2 of 2 suites ran\n",
                shown = path.display(),
                note = debug_note(),
                a = row_text("fake/a", 8, &a_median, &a_p95, ""),
                abc = row_text("fake/abc", 8, &abc_median, &abc_p95, ""),
            )
        );
    }

    #[test]
    fn a_failed_suite_is_neither_compared_nor_marked() {
        let dir = TempDir::new("exact-failed");
        let path = dir.path().join("baseline.json");
        // Compared, `fake/broken`'s 1 ns median would be marked.
        write_baseline(
            &path,
            "laptop",
            facts(),
            &[("fake/broken", 1), ("fake/max", u64::MAX)],
        );
        let before = std::fs::read(&path).unwrap();
        let suites = [
            Suite {
                name: "fake/broken",
                run: broken,
            },
            Suite {
                name: "fake/max",
                run: sleeps,
            },
        ];
        let options = parse(&["--save", "--machine", "laptop"]).unwrap();
        let mut out = Vec::new();
        let error = run(&options, &suites, &QUICK, &path, &facts(), &mut out).unwrap_err();
        assert!(
            matches!(&error, BenchError::SuitesFailed { names } if names == &["fake/broken"]),
            "{error:?}"
        );
        let text = String::from_utf8(out).unwrap();
        let (median, p95) = shown_numbers(&text, "fake/max");
        assert_eq!(
            text,
            format!(
                "{header}\
                 fake/broken  FAILED: suite `fake/broken` failed: its check failed\n\
                 {row}\
                 1 of 2 suites ran; no median is more than 10% slower than the baseline's\n",
                header = compared_header("running 2 suites", &path, "laptop"),
                row = row_text("fake/max", 11, &median, &p95, "  -100.0%"),
            )
        );
        assert_eq!(std::fs::read(&path).unwrap(), before, "the file changed");
    }

    #[test]
    fn each_suite_s_name_is_flushed_before_it_runs_and_its_row_after() {
        static RAN: AtomicUsize = AtomicUsize::new(0);

        fn counted(b: &mut Bencher) -> Result<(), BenchError> {
            RAN.fetch_add(1, Ordering::SeqCst);
            b.iter(|| std::hint::black_box(3_u64).pow(3));
            Ok(())
        }

        /// A report that records, at each flush, its length and how many
        /// suites had run.
        #[derive(Default)]
        struct Flushes {
            text: Vec<u8>,
            at: Vec<(usize, usize)>,
        }

        impl Write for Flushes {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.text.extend_from_slice(buf);
                Ok(buf.len())
            }

            fn flush(&mut self) -> std::io::Result<()> {
                self.at.push((self.text.len(), RAN.load(Ordering::SeqCst)));
                Ok(())
            }
        }

        let dir = TempDir::new("exact-flush");
        let path = dir.path().join("baseline.json");
        let suites = ["fake/one", "fake/two"].map(|name| Suite { name, run: counted });
        let mut out = Flushes::default();
        run(
            &Options::default(),
            &suites,
            &QUICK,
            &path,
            &facts(),
            &mut out,
        )
        .unwrap();
        let text = String::from_utf8(out.text).unwrap();
        let start = |name: &str| text.find(&format!("{name}  ")).unwrap();
        let name_end = |name: &str| start(name) + name.len() + 2;
        let row_end = |name: &str| start(name) + text[start(name)..].find('\n').unwrap() + 1;
        assert_eq!(
            out.at,
            [
                (name_end("fake/one"), 0),
                (row_end("fake/one"), 1),
                (name_end("fake/two"), 1),
                (row_end("fake/two"), 2),
                (text.len(), 2),
            ],
            "{text}"
        );
    }

    #[test]
    fn a_report_that_cannot_be_written_fails_before_any_suite_and_saves_nothing() {
        static RAN: AtomicUsize = AtomicUsize::new(0);

        fn counted(b: &mut Bencher) -> Result<(), BenchError> {
            RAN.fetch_add(1, Ordering::SeqCst);
            b.iter(|| std::hint::black_box(3_u64).pow(3));
            Ok(())
        }

        /// A report whose every write and flush fails.
        struct Closed;

        impl Write for Closed {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("the report is closed"))
            }

            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::Error::other("the report is closed"))
            }
        }

        let dir = TempDir::new("exact-closed");
        let path = dir.path().join("baseline.json");
        let options = parse(&["--save", "--machine", "laptop"]).unwrap();
        let suites = [Suite {
            name: "fake/one",
            run: counted,
        }];
        let error = run(&options, &suites, &QUICK, &path, &facts(), &mut Closed).unwrap_err();
        assert!(
            matches!(&error, BenchError::Output(source) if source.to_string() == "the report is closed"),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            "cannot write the report: the report is closed"
        );
        assert_eq!(RAN.load(Ordering::SeqCst), 0, "a suite ran");
        assert!(!path.exists(), "a run that could not report saved");
    }

    /// A summary of 3 samples whose median is `ns` and whose p95 is 2 ms,
    /// shown as `p95   2.00 ms`: a row that compared or showed the p95 in
    /// place of the median differs from the expected text.
    fn measured(ns: u64) -> Summary {
        Summary {
            median_ns: ns,
            p95_ns: 2_000_000,
            samples: 3,
            batch: 1,
        }
    }

    /// A baseline on `laptop`, with [`facts`], that holds `fake/a` with a
    /// median of `median_ns` and a p95 of `u64::MAX` ns, which no median
    /// in these tests is slower than: a row that compared with the
    /// baseline's p95 shows `-100.0%` and is never marked.
    fn holding(median_ns: u64) -> Baseline {
        Baseline {
            machine: Machine {
                name: "laptop".to_string(),
                facts: facts(),
            },
            suites: [(
                "fake/a".to_string(),
                Entry {
                    median_ns,
                    p95_ns: u64::MAX,
                    samples: 10,
                },
            )]
            .into_iter()
            .collect(),
        }
    }

    fn expected(text: &str, marked: bool) -> (String, bool) {
        (text.to_string(), marked)
    }

    #[test]
    fn a_row_not_compared_is_its_numbers_alone() {
        assert_eq!(
            row("fake/a", &measured(1_000), None),
            expected("median   1.00 µs  p95   2.00 ms     3 samples", false)
        );
    }

    #[test]
    fn a_row_not_in_the_baseline_says_so_unmarked() {
        assert_eq!(
            row("fake/b", &measured(1_000), Some(&holding(1_000))),
            expected(
                "median   1.00 µs  p95   2.00 ms     3 samples  (not in the baseline)",
                false
            )
        );
    }

    #[test]
    fn a_row_exactly_ten_percent_slower_is_not_marked() {
        assert_eq!(
            row("fake/a", &measured(1_100), Some(&holding(1_000))),
            expected(
                "median   1.10 µs  p95   2.00 ms     3 samples  +10.0%",
                false
            )
        );
    }

    #[test]
    fn a_row_just_over_ten_percent_slower_is_marked() {
        assert_eq!(
            row("fake/a", &measured(1_101), Some(&holding(1_000))),
            expected(
                "median   1.10 µs  p95   2.00 ms     3 samples  +10.1%  SLOWER by more than 10%",
                true
            )
        );
    }

    #[test]
    fn a_faster_row_shows_its_change_unmarked() {
        assert_eq!(
            row("fake/a", &measured(950), Some(&holding(1_000))),
            expected(
                "median    950 ns  p95   2.00 ms     3 samples  -5.0%",
                false
            )
        );
    }

    #[test]
    fn a_row_against_a_zero_median_says_so_and_is_marked_when_slower() {
        assert_eq!(
            row("fake/a", &measured(5), Some(&holding(0))),
            expected(
                "median      5 ns  p95   2.00 ms     3 samples  (the baseline's median is 0 ns)  \
                 SLOWER by more than 10%",
                true
            )
        );
    }

    #[test]
    fn a_zero_median_against_a_zero_baseline_is_not_marked() {
        assert_eq!(
            row("fake/a", &measured(0), Some(&holding(0))),
            expected(
                "median      0 ns  p95   2.00 ms     3 samples  (the baseline's median is 0 ns)",
                false
            )
        );
    }
}
