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

//! `workspace::watch` on real folders, with the system's watches: a change
//! in a folder the ignore rules include is reported, and one in an ignored
//! folder is not; a folder made, removed or renamed is watched, or no
//! longer, at its path; a change to an ignore file changes what is
//! watched; a named file is reported alone, outside the folder or in an
//! ignored folder; a folder past the most watches is polled, and the limit
//! reported once; a missing folder of a named file is polled until it is
//! made; and nothing is reported after a stop (M4.21, ADR-0097).
//!
//! Each test waits for [`Report::Ready`] after each change to what is
//! watched, and for the path it changed last, so it never waits for a
//! report that should not come: a path that should not be reported is
//! changed before one that should, and the watcher reads its events in
//! order.
//! On a system that cannot watch yet, each checks that the watcher says
//! so.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use cargobay_workspace::WorkspaceError;
use cargobay_workspace::folder::Folder;
use cargobay_workspace::watch::{Report, WatchOptions, Watcher, Watching};

/// How long a test waits for a report before it fails.
const WAIT: Duration = Duration::from_secs(10);

/// A fresh scratch folder for one test, removed when the test passes.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("cargobay-workspace-watch")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make the scratch folder");
        let dir = fs::canonicalize(&dir).expect("canonical");
        Scratch(dir)
    }

    /// The canonical path of `path` under the folder.
    fn path(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    /// Writes `bytes` at `path` under the folder, making its folders.
    fn file(&self, path: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(path);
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

/// A watcher running on a thread of its own, and its reports.
struct Run {
    watching: Watching,
    reports: Receiver<Report>,
    ended: Receiver<()>,
}

/// What came until a path was reported.
#[derive(Debug, Default)]
struct Seen {
    paths: BTreeSet<PathBuf>,
    everything: bool,
    others: Vec<Report>,
}

/// Short times, so that the tests are quick.
fn fast() -> WatchOptions {
    let mut options = WatchOptions::DEFAULT;
    options.quiet = Duration::from_millis(50);
    options.most = Duration::from_millis(500);
    options.poll = Duration::from_millis(100);
    options
}

/// Starts a watcher with `options`; `None` on a system that cannot watch,
/// after checking that it says so.
fn start(options: WatchOptions) -> Option<Run> {
    match Watcher::with_options(options) {
        Ok((watcher, watching)) => {
            let (sender, reports) = mpsc::channel();
            let (done, ended) = mpsc::channel();
            thread::spawn(move || {
                watcher.run(move |report| {
                    let _ = sender.send(report);
                });
                let _ = done.send(());
            });
            Some(Run {
                watching,
                reports,
                ended,
            })
        }
        Err(WorkspaceError::Watcher {
            source: cargobay_platform::Error::Unsupported { what, .. },
        }) => {
            assert_ne!(std::env::consts::OS, "linux", "Linux watches folders");
            assert_eq!(what, "file watching");
            None
        }
        Err(other) => panic!("no watcher: {other}"),
    }
}

impl Run {
    fn next(&self) -> Report {
        match self.reports.recv_timeout(WAIT) {
            Ok(report) => report,
            Err(error) => panic!("no report: {error}"),
        }
    }

    /// The reports before the next [`Report::Ready`].
    fn ready(&self) -> Vec<Report> {
        let mut before = Vec::new();
        loop {
            match self.next() {
                Report::Ready => return before,
                other => before.push(other),
            }
        }
    }

    /// Every path reported until `path` is, and the other reports.
    fn until(&self, path: &Path) -> Seen {
        let mut seen = Seen::default();
        let start = Instant::now();
        loop {
            assert!(
                start.elapsed() < WAIT,
                "{} not reported: {seen:?}",
                path.display()
            );
            match self.next() {
                Report::Changed(changes) => {
                    seen.everything |= changes.is_everything();
                    seen.paths.extend(changes.paths().iter().cloned());
                    if changes.paths().iter().any(|changed| changed == path) {
                        return seen;
                    }
                    assert!(!changes.is_everything(), "everything: {seen:?}");
                }
                other => seen.others.push(other),
            }
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.watching.stop();
    }
}

fn set<const N: usize>(paths: [PathBuf; N]) -> BTreeSet<PathBuf> {
    BTreeSet::from(paths)
}

#[test]
fn a_change_in_an_included_folder_is_reported() {
    let scratch = Scratch::new("change");
    scratch.file("src/lib.rs", b"one");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching.set_folder(Some(scratch.folder()));
    assert!(run.ready().is_empty());
    scratch.file("src/lib.rs", b"two");
    let made = scratch.file("src/new.rs", b"new");
    let seen = run.until(&made);
    assert_eq!(seen.paths, set([scratch.path("src/lib.rs"), made]));
    assert!(!seen.everything);
    assert!(seen.others.is_empty(), "{:?}", seen.others);
}

#[test]
fn a_folder_made_in_the_folder_is_watched_with_what_was_written_in_it() {
    let scratch = Scratch::new("made");
    scratch.file("src/lib.rs", b"");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching.set_folder(Some(scratch.folder()));
    assert!(run.ready().is_empty());
    // Written at once, likely before the new folders are watched: the walk
    // of a folder made reports what it finds.
    let deep = scratch.file("src/made/deep/file.rs", b"early");
    let seen = run.until(&deep);
    assert_eq!(
        seen.paths,
        set([
            scratch.path("src/made"),
            scratch.path("src/made/deep"),
            deep.clone()
        ])
    );
    fs::write(&deep, b"later").expect("write again");
    assert_eq!(run.until(&deep).paths, set([deep]));
}

#[test]
fn an_ignored_folder_is_not_watched() {
    let scratch = Scratch::new("ignored");
    scratch.file(".gitignore", b"target/\n");
    scratch.file("target/old.bin", b"");
    scratch.file(".git/HEAD", b"ref: refs/heads/main\n");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching.set_folder(Some(scratch.folder()));
    assert!(run.ready().is_empty());
    scratch.file("target/old.bin", b"built");
    scratch.file("target/new.bin", b"built");
    scratch.file(".git/HEAD", b"ref: refs/heads/other\n");
    let marker = scratch.file("marker", b"");
    assert_eq!(run.until(&marker).paths, set([marker]));
}

#[test]
fn a_change_to_an_ignore_file_changes_what_is_watched() {
    let scratch = Scratch::new("rules");
    let rules = scratch.file(".gitignore", b"gen/\n");
    scratch.file("gen/a.rs", b"");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching.set_folder(Some(scratch.folder()));
    assert!(run.ready().is_empty());

    fs::write(&rules, b"# nothing ignored\n").expect("write the rules");
    let seen = run.until(&rules);
    assert_eq!(seen.paths, set([scratch.path(""), rules.clone()]));
    let now_included = scratch.file("gen/b.rs", b"");
    assert_eq!(run.until(&now_included).paths, set([now_included]));

    fs::write(&rules, b"gen/\n").expect("write the rules again");
    run.until(&rules);
    scratch.file("gen/c.rs", b"");
    let marker = scratch.file("marker", b"");
    assert_eq!(run.until(&marker).paths, set([marker]));
}

#[test]
fn a_named_file_is_reported_alone_outside_the_folder_and_in_an_ignored_one() {
    let scratch = Scratch::new("named");
    scratch.file("project/.gitignore", b"target/\n");
    let generated = scratch.file("project/target/gen.rs", b"");
    let settings = scratch.file("user/settings.toml", b"");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching
        .set_folder(Some(Folder::open(scratch.path("project")).expect("open")));
    assert!(run.ready().is_empty());
    run.watching
        .set_files([settings.clone(), generated.clone()]);
    assert!(run.ready().is_empty());

    scratch.file("user/other.toml", b"x");
    fs::write(&settings, b"[ui]\n").expect("write");
    assert_eq!(run.until(&settings).paths, set([settings]));
    scratch.file("project/target/other.rs", b"x");
    fs::write(&generated, b"y").expect("write");
    assert_eq!(run.until(&generated).paths, set([generated]));
}

#[test]
fn past_its_most_watches_a_folder_is_polled_and_the_limit_reported_once() {
    let scratch = Scratch::new("most");
    scratch.file("src/lib.rs", b"one");
    let mut options = fast();
    options.most_watches = Some(1);
    let Some(run) = start(options) else {
        return;
    };
    run.watching.set_folder(Some(scratch.folder()));
    let before = run.ready();
    assert!(
        matches!(
            before.as_slice(),
            [Report::Limited(WorkspaceError::TooManyWatches { most: 1 })]
        ),
        "{before:?}"
    );
    // `src/` is polled: the root took the one watch.
    let lib = scratch.file("src/lib.rs", b"a longer text");
    let seen = run.until(&lib);
    assert_eq!(seen.paths, set([lib]));
    assert!(seen.others.is_empty(), "{:?}", seen.others);

    let made = scratch.file("src/made/x.rs", b"");
    let seen = run.until(&made);
    assert_eq!(seen.paths, set([scratch.path("src/made"), made]));
    assert!(seen.others.is_empty(), "reported once: {:?}", seen.others);
}

#[test]
fn a_removed_folder_is_reported_and_one_made_again_at_its_path_watched() {
    let scratch = Scratch::new("removed");
    scratch.file("src/deep/lib.rs", b"");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching.set_folder(Some(scratch.folder()));
    assert!(run.ready().is_empty());
    fs::remove_dir_all(scratch.path("src")).expect("remove");
    let seen = run.until(&scratch.path("src"));
    assert!(seen.paths.contains(&scratch.path("src")), "{seen:?}");
    let again = scratch.file("src/again.rs", b"");
    assert!(run.until(&again).paths.contains(&again));
    fs::write(&again, b"later").expect("write");
    assert_eq!(run.until(&again).paths, set([again]));
}

#[test]
fn a_renamed_folder_is_watched_at_its_new_path() {
    let scratch = Scratch::new("renamed");
    scratch.file("src/lib.rs", b"");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching.set_folder(Some(scratch.folder()));
    assert!(run.ready().is_empty());
    fs::rename(scratch.path("src"), scratch.path("lib")).expect("rename");
    let seen = run.until(&scratch.path("lib/lib.rs"));
    assert_eq!(
        seen.paths,
        set([
            scratch.path("src"),
            scratch.path("lib"),
            scratch.path("lib/lib.rs")
        ])
    );
    let written = scratch.file("lib/x.rs", b"");
    assert_eq!(run.until(&written).paths, set([written]));
}

#[test]
fn a_named_files_missing_folder_is_polled_until_it_is_made() {
    let scratch = Scratch::new("later");
    let settings = scratch.path("config/cargobay/settings.toml");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching.set_files([settings.clone()]);
    assert!(run.ready().is_empty());
    scratch.file("config/cargobay/settings.toml", b"[ui]\n");
    assert_eq!(run.until(&settings).paths, set([settings.clone()]));
    // Watched now: a write is reported as it happens.
    fs::write(&settings, b"[editor]\n").expect("write");
    assert_eq!(run.until(&settings).paths, set([settings]));
}

#[test]
fn no_folder_given_is_no_longer_watched() {
    let scratch = Scratch::new("none");
    scratch.file("project/src/lib.rs", b"");
    let marker = scratch.file("marker.toml", b"");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching
        .set_folder(Some(Folder::open(scratch.path("project")).expect("open")));
    assert!(run.ready().is_empty());
    run.watching.set_files([marker.clone()]);
    assert!(run.ready().is_empty());
    run.watching.set_folder(None);
    assert!(run.ready().is_empty());
    scratch.file("project/src/lib.rs", b"changed");
    fs::write(&marker, b"x").expect("write");
    assert_eq!(run.until(&marker).paths, set([marker]));
}

#[test]
fn a_stop_ends_the_run_and_nothing_is_reported_after_it() {
    let scratch = Scratch::new("stop");
    scratch.file("src/lib.rs", b"");
    let Some(run) = start(fast()) else {
        return;
    };
    run.watching.set_folder(Some(scratch.folder()));
    assert!(run.ready().is_empty());
    run.watching.stop();
    match run.ended.recv_timeout(WAIT) {
        Ok(()) => {}
        Err(RecvTimeoutError::Timeout) => panic!("the run did not end"),
        Err(RecvTimeoutError::Disconnected) => panic!("the run panicked"),
    }
    scratch.file("src/lib.rs", b"after");
    let after: Vec<Report> = run.reports.try_iter().collect();
    assert!(after.is_empty(), "{after:?}");
    // A stopped watcher's `Watching` does nothing anyone sees.
    run.watching.set_folder(None);
}
