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

//! The file finder's index, headless, on real trees: which files it
//! keeps (ignored ones and links left out), in what order, and a ranking
//! made on a worker from the index read (M4.15, ADR-0085). Its limit of
//! 100,000 files is tested with smaller limits in the module's unit tests:
//! 100,001 files take tens of seconds to make on some systems.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::thread;

use cargobay_workspace::WorkspaceError;
use cargobay_workspace::files::{FileIndex, Finder, RankJob};
use cargobay_workspace::folder::Folder;

/// A fresh scratch folder for one test, removed when the test passes.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("cargobay-workspace-finder")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make the scratch folder");
        Scratch(dir)
    }

    /// Writes `bytes` at `path` under the folder, making its folders.
    fn file(&self, path: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
        fs::write(&path, bytes).expect("write");
        path
    }

    fn folder(&self) -> Folder {
        Folder::open(&self.0).expect("open the folder")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// Reads `folder`'s index on another thread, as a worker would, and
/// gives it to `finder`.
fn read(finder: &mut Finder, folder: &Folder) {
    let job = finder.read(folder);
    let done = thread::spawn(move || job.run()).join().expect("the worker");
    assert!(finder.finish_read(done), "the latest read");
}

/// The index's paths, as text.
fn paths(index: &FileIndex) -> Vec<String> {
    index
        .paths()
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

/// The relative `path`, written with `/`, as an index read here spells
/// it: with `\` where Windows' path rules apply. Decided at run time, as
/// `workspace` has no platform `cfg` (`AGENTS.md` rule 5).
fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// Makes a symbolic link at `at` to `target`, or says why it cannot.
fn linked(test: &str, target: &Path, at: &Path) -> bool {
    // `fs::soft_link` is deprecated in favor of one function per system,
    // which would need a platform `cfg` (`AGENTS.md` rule 5).
    #[allow(deprecated)]
    match fs::soft_link(target, at) {
        Ok(()) => true,
        Err(reason) => {
            let _ = writeln!(io::stderr(), "SKIPPED: {test}: no link: {reason}");
            false
        }
    }
}

#[test]
fn the_index_holds_the_included_files_in_the_explorers_order() {
    let scratch = Scratch::new("order");
    scratch.file(".gitignore", b"target/\n*.log\nkeep.log\n");
    scratch.file(".cargobayignore", b"!keep.log\n");
    scratch.file("target/debug/out", b"");
    scratch.file("build.log", b"");
    scratch.file("keep.log", b"");
    scratch.file("src/.gitignore", b"gen.rs\n");
    scratch.file("src/gen.rs", b"");
    scratch.file("src/lib.rs", b"");
    scratch.file("src/sub/Deep.rs", b"");
    scratch.file("B.md", b"");
    scratch.file("a.md", b"");
    scratch.file(".git/HEAD", b"");
    scratch.file("empty/.gitignore", b"*\n");
    let mut finder = Finder::new();
    assert!(finder.index().is_none());
    read(&mut finder, &scratch.folder());
    let index = finder.index().expect("read");
    // `*` ignores the `.gitignore` that holds it too, as in Git.
    assert_eq!(
        paths(index),
        [
            "src/sub/Deep.rs",
            "src/.gitignore",
            "src/lib.rs",
            ".cargobayignore",
            ".gitignore",
            "a.md",
            "B.md",
            "keep.log",
        ]
        .map(native)
    );
    assert!(!index.is_truncated());
    assert_eq!(index.problems().count(), 0);
}

#[test]
fn the_index_never_follows_a_link() {
    let test = "the_index_never_follows_a_link";
    let scratch = Scratch::new("links");
    let outside = Scratch::new("links-outside");
    let secret = outside.file("secret.txt", b"");
    outside.file("dir/inner.txt", b"");
    scratch.file("mine.txt", b"");
    if !linked(test, &secret, &scratch.0.join("file-link.txt"))
        || !linked(test, &outside.0.join("dir"), &scratch.0.join("dir-link"))
    {
        return;
    }
    let mut finder = Finder::new();
    read(&mut finder, &scratch.folder());
    assert_eq!(paths(finder.index().expect("read")), ["mine.txt"]);
}

#[test]
fn each_folders_ignore_files_apply_however_many_the_index_has_passed() {
    // As in the search's test: five `.gitignore` files of 250 KiB, more
    // than one `Ignore` holds together.
    let scratch = Scratch::new("budget");
    let mut big = "# padding\n".repeat(25_000);
    big.push_str("secret.txt\n");
    for name in ["a", "b", "c", "d", "e"] {
        scratch.file(&format!("{name}/.gitignore"), big.as_bytes());
        scratch.file(&format!("{name}/secret.txt"), b"");
    }
    let mut finder = Finder::new();
    read(&mut finder, &scratch.folder());
    let index = finder.index().expect("read");
    assert_eq!(
        paths(index),
        [
            "a/.gitignore",
            "b/.gitignore",
            "c/.gitignore",
            "d/.gitignore",
            "e/.gitignore"
        ]
        .map(native)
    );
    assert_eq!(index.problems().count(), 0);
}

#[test]
fn an_ignore_file_that_cannot_be_used_is_a_problem_of_the_index() {
    let scratch = Scratch::new("problem");
    let mut big = "secret.txt\n".repeat(30_000).into_bytes();
    big.resize(256 * 1024 + 1, b'\n');
    scratch.file("sub/.gitignore", &big);
    scratch.file("sub/secret.txt", b"");
    let folder = scratch.folder();
    let mut finder = Finder::new();
    read(&mut finder, &folder);
    let index = finder.index().expect("read");
    assert_eq!(
        paths(index),
        ["sub/.gitignore", "sub/secret.txt"].map(native)
    );
    let problems: Vec<&WorkspaceError> = index.problems().collect();
    assert_eq!(problems.len(), 1, "{problems:?}");
    let WorkspaceError::TooLarge { path, limit } = problems[0] else {
        panic!("not too large: {problems:?}");
    };
    assert_eq!(
        (path.as_path(), *limit),
        (
            folder.root().join("sub").join(".gitignore").as_path(),
            256 * 1024
        )
    );
}

#[test]
fn a_ranking_made_on_a_worker_is_kept_only_for_the_latest_query() {
    let scratch = Scratch::new("rank");
    scratch.file("crates/editor/src/workbench.rs", b"");
    scratch.file("crates/editor/src/view.rs", b"");
    scratch.file("docs/web.md", b"");
    let mut finder = Finder::new();
    assert!(finder.rank("x").is_none(), "no index yet");
    read(&mut finder, &scratch.folder());
    let older = finder.rank("view").expect("an index");
    let newer = finder.rank("edws").expect("an index");
    assert_eq!(newer.query(), "edws");
    let run = |job: RankJob| thread::spawn(move || job.run()).join().expect("the worker");
    let (older, newer) = (run(older), run(newer));
    assert_eq!(
        older.ranking().matches[0].path,
        PathBuf::from("crates/editor/src/view.rs")
    );
    assert_eq!(finder.finish_rank(older), None);
    let ranking = finder.finish_rank(newer).expect("the latest query");
    // `docs/web.md` has no `d` before its `w`; `view.rs` matches too, but
    // its `w` is not at a word's start.
    let found: Vec<&Path> = ranking.matches.iter().map(|m| m.path.as_path()).collect();
    assert_eq!(
        found,
        [
            Path::new("crates/editor/src/workbench.rs"),
            Path::new("crates/editor/src/view.rs")
        ]
    );
    assert_eq!(ranking.total, 2);
}
