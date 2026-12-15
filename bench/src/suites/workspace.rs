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

//! The suites of `cargobay-workspace`: opening a 100 MB file, against the
//! budget of `docs/00-overview.md` (at most 1 s, in large-file mode above
//! 16 MB; M4.11, ADR-0068), and project search of Cargobay's own
//! repository, against its budget (at most 300 ms, warm; M4.15, ADR-0085),
//! with the file finder's index and ranking.
//!
//! - `workspace/buffers/open/100mb`: a file of at least 100 MB of short
//!   lines (`line 00000: the quick brown fox é 😀`, numbered from 0 to
//!   99,999 and again, about 40 bytes each, every seventh ending in CR LF,
//!   as the text suites build theirs), opened as the main loop and a
//!   worker open one: a [`Buffers::open`] job run, then
//!   [`Buffers::finish_load`]. That canonicalizes the path, reads and
//!   decodes the file in 64 KiB blocks, counts its line endings, and makes
//!   the buffer, read-only as a large file.
//!
//! - `workspace/search/repo_literal`: a search of the repository this
//!   binary was built from for `rope`, as a new [`Query`] reads it
//!   (literally, ignoring case), run as a worker runs one: the job
//!   [`ProjectSearch::start`] gives, walking the folder's files the
//!   ignore rules include, reading and decoding each, and collecting every
//!   file's matches.
//! - `workspace/search/repo_regex`: the same, for the regular expression
//!   `struct \w+`, ignoring case.
//! - `workspace/files/index_repo`: the finder's index of the repository,
//!   an [`IndexJob`] run.
//! - `workspace/files/rank_100k`: [`FileIndex::rank`] of 100,000 made-up
//!   paths (`crates/c07/src/m12/file_00042.rs` and the like) for `c7m3f42`.
//!
//! The repository's suites read the checkout as it is, so their times grow
//! with it; `target/` is ignored by its `.gitignore`, so a build does not
//! count. The first run reads the files into the page cache, which the
//! warm-up does, so the samples are warm, as the budget says. Before it is
//! measured, each search suite checks once that it searched every file to
//! the end and found matches.
//!
//! The 100 MB file is written once, before the timing, in a folder the suite
//! makes anew in the system's temporary folder, under a name no other run
//! has, and removes when it ends. Each
//! iteration opens it into a new [`Buffers`], dropped outside the timing.
//! The file is then in the page cache, as a file just written or read
//! again is; a first open from a cold disk is slower by the disk's read
//! time, which no run here measures. Before it is measured, the suite
//! checks once that the buffer holds the whole file, read-only.

use std::fmt::Write as _;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cargobay_workspace::buffers::{Buffers, ReadOnly};
use cargobay_workspace::files::{FileIndex, Finder, IndexJob};
use cargobay_workspace::folder::Folder;
use cargobay_workspace::search::{End, ProjectSearch, Query, SearchSummary};

use crate::{BenchError, Bencher, Suite};

/// The workspace suites, in the order a run takes them.
pub const SUITES: &[Suite] = &[
    Suite {
        name: "workspace/buffers/open/100mb",
        run: open_100mb,
    },
    Suite {
        name: "workspace/search/repo_literal",
        run: search_literal,
    },
    Suite {
        name: "workspace/search/repo_regex",
        run: search_regex,
    },
    Suite {
        name: "workspace/files/index_repo",
        run: index_repo,
    },
    Suite {
        name: "workspace/files/rank_100k",
        run: rank_100k,
    },
];

/// The size the file reaches or passes, in bytes.
const BIG_BYTES: usize = 100_000_000;

/// A scratch folder in the system's temporary folder, removed when
/// dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        // Best effort: a leftover folder only takes space.
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn failed(what: &str, error: impl std::fmt::Display) -> BenchError {
    BenchError::Check(format!("{what}: {error}"))
}

/// The text of the file: short numbered lines until [`BIG_BYTES`].
fn big_text() -> String {
    let mut text = String::with_capacity(BIG_BYTES + 64);
    let mut i = 0usize;
    while text.len() < BIG_BYTES {
        // Writing to a `String` cannot fail.
        let _ = write!(text, "line {:05}: the quick brown fox é 😀", i % 100_000);
        text.push_str(if i % 7 == 3 { "\r\n" } else { "\n" });
        i += 1;
    }
    text
}

fn open_100mb(b: &mut Bencher) -> Result<(), BenchError> {
    // A name no other run has, made anew: a folder that exists already,
    // perhaps another user's holding a link, fails the suite rather than
    // being written into.
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "cargobay-bench-open-{}-{since}",
        std::process::id()
    ));
    fs::create_dir(&dir).map_err(|error| failed("make a fresh scratch folder", error))?;
    let scratch = Scratch(dir);
    let path = scratch.0.join("big.txt");
    let text = big_text();
    fs::write(&path, &text).map_err(|error| failed("write the 100 MB file", error))?;
    let len = text.len();
    drop(text);

    // Checked once, untimed: the whole file, read-only as a large file.
    let mut buffers = Buffers::new();
    let opened = buffers
        .finish_load(buffers.open(&path).run())
        .map_err(|error| failed("open the file", error))?;
    let buffer = buffers
        .get(opened.id)
        .ok_or_else(|| BenchError::Check("the buffer opened is not there".to_string()))?;
    if buffer.text().len() != len || buffer.read_only() != Some(ReadOnly::Large) {
        return Err(BenchError::Check(format!(
            "the buffer holds {} of {len} bytes, read-only {:?}",
            buffer.text().len(),
            buffer.read_only()
        )));
    }
    drop(buffers);

    b.iter_batched(
        || {
            let buffers = Buffers::new();
            let job = buffers.open(&path);
            (buffers, job)
        },
        |(mut buffers, job)| {
            let opened = buffers.finish_load(job.run());
            (buffers, opened.is_ok())
        },
    );
    drop(scratch);
    Ok(())
}

/// The repository this binary was built from: the folder above `bench/`.
fn repository() -> Result<Folder, BenchError> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or_else(|| BenchError::Check("`bench/` has no parent folder".to_string()))?;
    Folder::open(root).map_err(|error| failed("open the repository", error))
}

/// Searches the repository for `query`, every match collected.
fn search_repo(folder: &Folder, query: &Query, buffers: &Buffers) -> (SearchSummary, usize) {
    let mut search = ProjectSearch::new();
    let pattern = match query.compile() {
        Ok(pattern) => pattern,
        Err(_) => return (SearchSummary::default(), 0),
    };
    let mut collected = Vec::new();
    let done = search.start(folder, pattern, buffers).run(|results| {
        collected.push(results);
        ControlFlow::Continue(())
    });
    (done.summary(), collected.len())
}

fn search_suite(b: &mut Bencher, query: &Query) -> Result<(), BenchError> {
    let folder = repository()?;
    query
        .compile()
        .map_err(|error| failed("compile the query", error))?;
    let buffers = Buffers::new();
    // Checked once, untimed: every file searched to the end, with matches.
    let (summary, files) = search_repo(&folder, query, &buffers);
    if summary.end != End::Finished || summary.matches == 0 || files == 0 {
        return Err(BenchError::Check(format!(
            "the search ended {:?} with {} matches in {files} files",
            summary.end, summary.matches
        )));
    }
    b.iter(|| search_repo(&folder, query, &buffers));
    Ok(())
}

fn search_literal(b: &mut Bencher) -> Result<(), BenchError> {
    search_suite(b, &Query::new("rope"))
}

fn search_regex(b: &mut Bencher) -> Result<(), BenchError> {
    let mut query = Query::new(r"struct \w+");
    query.regex = true;
    search_suite(b, &query)
}

fn index_repo(b: &mut Bencher) -> Result<(), BenchError> {
    let folder = repository()?;
    let mut finder = Finder::new();
    let done = finder.read(&folder).run();
    if done.index().is_empty() || done.index().is_truncated() {
        return Err(BenchError::Check(format!(
            "the index holds {} files, cut short: {}",
            done.index().len(),
            done.index().is_truncated()
        )));
    }
    b.iter_batched(
        || finder.read(&folder),
        |job: IndexJob| job.run().index().len(),
    );
    Ok(())
}

/// 100,000 made-up paths, in 30 crates of 20 modules each.
fn made_up_index() -> FileIndex {
    FileIndex::new(
        (0..100_000)
            .map(|i| {
                PathBuf::from(format!(
                    "crates/c{:02}/src/m{:02}/file_{:05}.rs",
                    i % 30,
                    (i / 30) % 20,
                    i
                ))
            })
            .collect(),
    )
}

fn rank_100k(b: &mut Bencher) -> Result<(), BenchError> {
    let index = made_up_index();
    let ranking = index.rank("c7m3f42");
    if ranking.total == 0 || ranking.matches.is_empty() {
        return Err(BenchError::Check("`c7m3f42` matched no path".to_string()));
    }
    b.iter(|| index.rank("c7m3f42").total);
    Ok(())
}
