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

//! `workspace::search`, headless, on real trees: which files a search
//! reads (ignored ones, links, binary and large files left out), what it
//! finds and in what order, the match limit, stopping, open buffers'
//! unsaved text and stale results dropped (M4.15, ADR-0085); and the
//! match iterator a stop flag ends, which find in a file uses (M4.16,
//! ADR-0088).

use std::fs;
use std::io::{self, Write as _};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use cargobay_text::{Group, Place, Rope, Selection, Transaction};
use cargobay_workspace::WorkspaceError;
use cargobay_workspace::buffers::{BufferId, Buffers};
use cargobay_workspace::folder::Folder;
use cargobay_workspace::search::{
    End, FileResults, MAX_MATCHES, ProjectSearch, Query, SearchDone, SearchJob, SearchLimits,
    Source,
};

/// A fresh scratch folder for one test, removed when the test passes.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("cargobay-workspace-search")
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

/// Runs `job` on another thread, as a worker would, keeping every file's
/// results.
fn run(job: SearchJob) -> (Vec<FileResults>, SearchDone) {
    thread::spawn(move || {
        let mut found = Vec::new();
        let done = job.run(|results| {
            found.push(results);
            ControlFlow::Continue(())
        });
        (found, done)
    })
    .join()
    .expect("the worker")
}

/// Searches `folder` for `query`, with no buffer open.
fn search(folder: &Folder, query: &Query) -> (Vec<FileResults>, SearchDone) {
    let pattern = query.compile().expect("a valid query");
    run(ProjectSearch::new().start(folder, pattern, &Buffers::new()))
}

/// Each match as `path:line:column: preview`.
fn lines(found: &[FileResults]) -> Vec<String> {
    found
        .iter()
        .flat_map(|results| {
            results.matches().iter().map(|m| {
                format!(
                    "{}:{}:{}: {}",
                    results.path().display(),
                    m.line,
                    m.column,
                    m.preview
                )
            })
        })
        .collect()
}

/// The files searched, in order.
fn paths(found: &[FileResults]) -> Vec<String> {
    found
        .iter()
        .map(|results| results.path().display().to_string())
        .collect()
}

/// The relative `path`, written with `/`, as a search here spells it:
/// with `\` where Windows' path rules apply. Decided at run time, as
/// `workspace` has no platform `cfg` (`AGENTS.md` rule 5).
fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

#[test]
fn a_search_finds_each_match_with_its_line_in_the_explorers_order() {
    let scratch = Scratch::new("order");
    scratch.file("b.txt", b"rope\n");
    scratch.file("A.txt", b"one\nthe Rope\r\nROPE rope\n");
    scratch.file("src/z.rs", b"let rope = 1;\n");
    scratch.file("src/sub/y.rs", b"// a rope\n");
    scratch.file("none.txt", b"nothing here\n");
    let (found, done) = search(&scratch.folder(), &Query::new("rope"));
    // Folders first, depth first; names without case.
    assert_eq!(
        lines(&found),
        [
            format!("{}:0:5: // a rope", native("src/sub/y.rs")),
            format!("{}:0:4: let rope = 1;", native("src/z.rs")),
            "A.txt:1:4: the Rope".into(),
            "A.txt:2:0: ROPE rope".into(),
            "A.txt:2:5: ROPE rope".into(),
            "b.txt:0:0: rope".into(),
        ]
    );
    let summary = done.summary();
    assert_eq!(summary.end, End::Finished);
    assert_eq!(
        (summary.files, summary.files_with_matches, summary.matches),
        (5, 4, 6)
    );
    assert!(found.iter().all(|results| results.source() == Source::File));
    assert!(done.problems().is_empty(), "{:?}", done.problems());
}

#[test]
fn each_toggle_changes_what_is_found() {
    let scratch = Scratch::new("toggles");
    scratch.file(
        "a.rs",
        b"fn Rope() {}\nfn ropes() {}\nlet r = rope.len();\n",
    );
    let folder = scratch.folder();
    let found = |text: &str, match_case: bool, whole_word: bool, regex: bool| {
        let mut query = Query::new(text);
        query.match_case = match_case;
        query.whole_word = whole_word;
        query.regex = regex;
        let (found, _) = search(&folder, &query);
        found
            .iter()
            .flat_map(|results| {
                results
                    .matches()
                    .iter()
                    .map(|m| (m.range.start, m.range.end))
            })
            .collect::<Vec<_>>()
    };
    let none = Vec::<(usize, usize)>::new();
    assert_eq!(
        found("rope", false, false, false),
        [(3, 7), (16, 20), (35, 39)]
    );
    assert_eq!(found("rope", true, false, false), [(16, 20), (35, 39)]);
    assert_eq!(found("rope", false, true, false), [(3, 7), (35, 39)]);
    assert_eq!(found("rope", true, true, false), [(35, 39)]);
    assert_eq!(found(r"fn \w+", false, false, true), [(0, 7), (13, 21)]);
    assert_eq!(found(r"FN \w+", true, false, true), none);
    assert_eq!(found(r"FN \w+", false, false, true), [(0, 7), (13, 21)]);
    assert_eq!(
        found(r"r\w+", false, true, true),
        [(3, 7), (16, 21), (35, 39)]
    );
    assert_eq!(found(r"r\w+", true, true, true), [(16, 21), (35, 39)]);
    // `.` and `(` are literal unless the query is a regular expression.
    assert_eq!(found("o.e", false, false, false), none);
    assert_eq!(
        found("o.e", false, false, true),
        [(4, 7), (17, 20), (36, 39)]
    );
    assert_eq!(found("e.len", false, false, false), [(38, 43)]);
    assert_eq!(found("pe.l", false, false, false), [(37, 41)]);
    assert_eq!(found("pe.l", false, true, false), none);
    assert_eq!(found("Rope(", true, false, false), [(3, 8)]);
}

#[test]
fn ignored_files_and_folders_are_not_searched_and_cargobayignore_includes_again() {
    let scratch = Scratch::new("ignored");
    scratch.file(".gitignore", b"target/\n*.log\nkeep.log\n");
    scratch.file(".cargobayignore", b"!keep.log\n");
    scratch.file("target/debug/out.txt", b"needle\n");
    scratch.file("build.log", b"needle\n");
    scratch.file("keep.log", b"needle\n");
    scratch.file("src/.gitignore", b"gen.rs\n");
    scratch.file("src/gen.rs", b"needle\n");
    scratch.file("src/lib.rs", b"needle\n");
    scratch.file(".git/HEAD", b"needle\n");
    let (found, done) = search(&scratch.folder(), &Query::new("needle"));
    assert_eq!(paths(&found), ["src/lib.rs", "keep.log"].map(native));
    assert_eq!(done.summary().files, 5, "the two ignore files too");
}

#[test]
fn each_folders_ignore_files_apply_however_many_the_walk_has_passed() {
    // Five folders, each with a `.gitignore` of 250 KiB: more than the
    // 1 MiB one `Ignore` holds together, so a walk that kept them all
    // would stop applying the last folder's.
    let scratch = Scratch::new("budget");
    let mut big = "# padding\n".repeat(25_000);
    big.push_str("secret.txt\n");
    for name in ["a", "b", "c", "d", "e"] {
        scratch.file(&format!("{name}/.gitignore"), big.as_bytes());
        scratch.file(&format!("{name}/secret.txt"), b"needle\n");
        scratch.file(&format!("{name}/open.txt"), b"needle\n");
    }
    let (found, done) = search(&scratch.folder(), &Query::new("needle"));
    assert_eq!(
        paths(&found),
        [
            "a/open.txt",
            "b/open.txt",
            "c/open.txt",
            "d/open.txt",
            "e/open.txt"
        ]
        .map(native)
    );
    assert!(done.problems().is_empty(), "{:?}", done.problems());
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
fn links_are_never_followed() {
    let test = "links_are_never_followed";
    let scratch = Scratch::new("links");
    let outside = Scratch::new("links-outside");
    let secret = outside.file("secret.txt", b"needle\n");
    outside.file("dir/inner.txt", b"needle\n");
    scratch.file("mine.txt", b"needle\n");
    if !linked(test, &secret, &scratch.0.join("file-link.txt"))
        || !linked(test, &outside.0.join("dir"), &scratch.0.join("dir-link"))
    {
        return;
    }
    let (found, _) = search(&scratch.folder(), &Query::new("needle"));
    assert_eq!(paths(&found), ["mine.txt"]);
}

/// Puts a link to `target` at `at`, where a file or folder is, then puts
/// it back, as another program writing in the folder would: `true` if the
/// link was there for a while.
fn swap_and_back(at: &Path, target: &Path) -> bool {
    let aside = at.with_extension("aside");
    if fs::rename(at, &aside).is_err() {
        return false;
    }
    // `fs::soft_link` is deprecated in favor of one function per system,
    // which would need a platform `cfg` (`AGENTS.md` rule 5).
    #[expect(deprecated, reason = "the one link function without a platform cfg")]
    let linked = fs::soft_link(target, at);
    if linked.is_ok() {
        fs::remove_file(at).expect("remove the link");
    }
    fs::rename(&aside, at).expect("put it back");
    linked.is_ok()
}

#[test]
fn a_link_swapped_in_while_searching_never_shows_a_file_outside() {
    let test = "a_link_swapped_in_while_searching_never_shows_a_file_outside";
    let scratch = Scratch::new("swapped");
    let outside = Scratch::new("swapped-outside");
    // Many files in the folder, so that a search is often reading one
    // while the folder is a link.
    for n in 0..32 {
        scratch.file(&format!("dir/{n}.txt"), b"needle inside\n");
        outside.file(&format!("{n}.txt"), b"needle outside\n");
    }
    scratch.file("file.txt", b"needle inside\n");
    outside.file("file.txt", b"needle outside\n");
    outside.file("only-outside.txt", b"needle outside\n");
    // Read by name, as on systems without `platform`'s opens until M11.8
    // and M12.2, a search can still be sent outside (ADR-0087).
    if let Err(cargobay_platform::Error::Unsupported { .. }) =
        cargobay_platform::file::Root::open(&scratch.0)
    {
        let _ = writeln!(
            io::stderr(),
            "SKIPPED: {test}: this system reads files by name until M11.8 and M12.2"
        );
        return;
    }
    if !linked(test, &outside.0, &scratch.0.join("probe")) {
        return;
    }
    fs::remove_file(scratch.0.join("probe")).expect("remove the probe");
    let done = Arc::new(AtomicBool::new(false));
    // Another program swaps the folder and the file for links outside, and
    // back, for as long as the searches run (M4.17, ADR-0087).
    let swapper = {
        let done = Arc::clone(&done);
        let (dir, file) = (scratch.0.join("dir"), scratch.0.join("file.txt"));
        let target = outside.0.clone();
        thread::spawn(move || {
            let mut swaps = 0_u32;
            while !done.load(Ordering::Relaxed) {
                swaps += u32::from(swap_and_back(&dir, &target));
                swaps += u32::from(swap_and_back(&file, &target.join("file.txt")));
            }
            swaps
        })
    };
    let folder = scratch.folder();
    let query = Query::new("needle");
    let mut leaked = Vec::new();
    for _ in 0..2_000 {
        let (found, _) = search(&folder, &query);
        leaked.extend(
            lines(&found)
                .into_iter()
                .filter(|line| line.contains("outside")),
        );
    }
    done.store(true, Ordering::Relaxed);
    let swaps = swapper.join().expect("the swapper");
    assert!(swaps > 0, "the folder was never swapped");
    assert!(
        leaked.is_empty(),
        "{} matches outside: {:?}",
        leaked.len(),
        &leaked[..leaked.len().min(5)]
    );
}

/// Whether this system holds a folder's root open, so that a test of a
/// root swapped after it opened can run; else it prints `SKIPPED:` for
/// `test`.
fn holds_roots(test: &str, scratch: &Scratch) -> bool {
    match cargobay_platform::file::Root::open(&scratch.0) {
        Err(cargobay_platform::Error::Unsupported { .. }) => {
            let _ = writeln!(
                io::stderr(),
                "SKIPPED: {test}: this system reads files by name until M11.8 and M12.2"
            );
            false
        }
        _ => true,
    }
}

#[test]
fn a_root_swapped_for_a_link_after_it_opened_is_still_the_one_read() {
    let test = "a_root_swapped_for_a_link_after_it_opened_is_still_the_one_read";
    let scratch = Scratch::new("root-swapped");
    let outside = Scratch::new("root-swapped-outside");
    scratch.file(".gitignore", b"ignored.txt\n");
    scratch.file("ignored.txt", b"needle inside\n");
    scratch.file("file.txt", b"needle inside\n");
    outside.file("ignored.txt", b"needle outside\n");
    outside.file("file.txt", b"needle outside\n");
    outside.file("only-outside.txt", b"needle outside\n");
    if !holds_roots(test, &scratch) {
        return;
    }
    let folder = scratch.folder();
    // Another program moves the whole folder aside and puts a link to a
    // folder outside at its name (M4.18, ADR-0090).
    let aside = scratch.0.with_extension("aside");
    fs::rename(&scratch.0, &aside).expect("move the folder aside");
    if !linked(test, &outside.0, &scratch.0) {
        fs::rename(&aside, &scratch.0).expect("put it back");
        return;
    }
    let (found, done) = search(&folder, &Query::new("needle"));
    fs::remove_file(&scratch.0).expect("remove the link");
    fs::rename(&aside, &scratch.0).expect("put it back");
    // The walk lists the names at the folder's path, the link's, but every
    // file and ignore file is read from the folder that opened: its
    // `.gitignore` leaves `ignored.txt` out, and a name it lacks is gone.
    assert_eq!(lines(&found), ["file.txt:0:0: needle inside"]);
    assert_eq!(done.summary().end, End::Finished);
}

#[test]
fn a_root_swapped_while_searching_never_shows_a_file_outside() {
    let test = "a_root_swapped_while_searching_never_shows_a_file_outside";
    let scratch = Scratch::new("root-swapping");
    let outside = Scratch::new("root-swapping-outside");
    for n in 0..32 {
        scratch.file(&format!("dir/{n}.txt"), b"needle inside\n");
        outside.file(&format!("dir/{n}.txt"), b"needle outside\n");
    }
    scratch.file("file.txt", b"needle inside\n");
    outside.file("file.txt", b"needle outside\n");
    if !holds_roots(test, &scratch) || !linked(test, &outside.0, &scratch.0.join("probe")) {
        return;
    }
    fs::remove_file(scratch.0.join("probe")).expect("remove the probe");
    let folder = scratch.folder();
    let done = Arc::new(AtomicBool::new(false));
    // Another program swaps the whole folder for a link outside, and back,
    // for as long as the searches run, after the folder opened.
    let swapper = {
        let done = Arc::clone(&done);
        let (root, target) = (scratch.0.clone(), outside.0.clone());
        thread::spawn(move || {
            let mut swaps = 0_u32;
            while !done.load(Ordering::Relaxed) {
                swaps += u32::from(swap_and_back(&root, &target));
            }
            swaps
        })
    };
    let query = Query::new("needle");
    let mut leaked = Vec::new();
    for _ in 0..2_000 {
        let (found, _) = search(&folder, &query);
        leaked.extend(
            lines(&found)
                .into_iter()
                .filter(|line| line.contains("outside")),
        );
    }
    done.store(true, Ordering::Relaxed);
    let swaps = swapper.join().expect("the swapper");
    assert!(swaps > 0, "the folder was never swapped");
    assert!(
        leaked.is_empty(),
        "{} matches outside: {:?}",
        leaked.len(),
        &leaked[..leaked.len().min(5)]
    );
}

#[test]
fn binary_files_are_skipped_and_utf16_with_its_mark_is_read() {
    let scratch = Scratch::new("binary");
    scratch.file("image.bin", b"needle\0\x01\x02");
    let mut late = b"needle".to_vec();
    late.resize(8 * 1024, b'\n');
    late.push(0);
    scratch.file("late-nul.txt", &late);
    let mut utf16 = vec![0xFF, 0xFE];
    for unit in "x needle".encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    scratch.file("wide.txt", &utf16);
    let (found, done) = search(&scratch.folder(), &Query::new("needle"));
    assert_eq!(
        lines(&found),
        ["late-nul.txt:0:0: needle", "wide.txt:0:2: x needle"]
    );
    assert_eq!(done.summary().binary, 1);
}

#[test]
fn a_file_past_the_size_limit_is_skipped_unread() {
    let scratch = Scratch::new("large");
    scratch.file("at.txt", b"needle\n");
    scratch.file("past.txt", b"needle\n\n");
    let mut search = ProjectSearch::new();
    let pattern = Query::new("needle").compile().expect("valid");
    let mut limits = SearchLimits::DEFAULT;
    limits.max_file_bytes = 7;
    let job = search
        .start(&scratch.folder(), pattern, &Buffers::new())
        .with_limits(limits);
    let (found, done) = run(job);
    assert_eq!(paths(&found), ["at.txt"]);
    assert_eq!((done.summary().large, done.summary().files), (1, 1));
    assert_eq!(SearchLimits::DEFAULT.max_file_bytes, 16 * 1024 * 1024);
}

#[test]
fn the_search_keeps_ten_thousand_matches_and_stops_at_the_next() {
    let scratch = Scratch::new("limit");
    let row = "x ".repeat(100) + "\n";
    let exact = row.repeat(MAX_MATCHES / 100);
    scratch.file("a.txt", exact.as_bytes());
    let folder = scratch.folder();
    let (found, done) = search(&folder, &Query::new("x"));
    assert_eq!(done.summary().matches, MAX_MATCHES);
    assert_eq!(done.summary().end, End::Finished);
    assert_eq!(found[0].matches().len(), MAX_MATCHES);
    // One more, in another file.
    scratch.file("b.txt", b"x\n");
    let (found, done) = search(&folder, &Query::new("x"));
    assert_eq!(done.summary().matches, MAX_MATCHES);
    assert_eq!(done.summary().end, End::MatchLimit);
    assert_eq!(paths(&found), ["a.txt"]);
    // Or in the same one.
    fs::remove_file(scratch.0.join("b.txt")).expect("remove");
    scratch.file("a.txt", (exact + "x").as_bytes());
    let (found, done) = search(&folder, &Query::new("x"));
    assert_eq!(done.summary().end, End::MatchLimit);
    assert_eq!(found[0].matches().len(), MAX_MATCHES);
}

#[test]
fn the_caller_stops_the_search_by_breaking() {
    let scratch = Scratch::new("break");
    for name in ["a.txt", "b.txt", "c.txt"] {
        scratch.file(name, b"needle\n");
    }
    let pattern = Query::new("needle").compile().expect("valid");
    let job = ProjectSearch::new().start(&scratch.folder(), pattern, &Buffers::new());
    let mut seen = Vec::new();
    let done = job.run(|results| {
        seen.push(results.path().to_path_buf());
        ControlFlow::Break(())
    });
    assert_eq!(seen, [PathBuf::from("a.txt")]);
    assert_eq!(done.summary().end, End::Stopped);
    assert_eq!(done.summary().files, 1);
}

#[test]
fn the_owner_stops_the_search_and_a_new_one_stops_the_one_before() {
    let scratch = Scratch::new("stop");
    scratch.file("a.txt", b"needle\n");
    let folder = scratch.folder();
    let buffers = Buffers::new();
    let mut search = ProjectSearch::new();
    let first = search.start(
        &folder,
        Query::new("needle").compile().expect("valid"),
        &buffers,
    );
    let second = search.start(
        &folder,
        Query::new("needle").compile().expect("valid"),
        &buffers,
    );
    let (found, done) = run(first);
    assert!(found.is_empty());
    assert_eq!(done.summary().end, End::Stopped);
    assert!(!search.finish(&done), "not the current search");
    search.stop();
    let (found, done) = run(second);
    assert!(found.is_empty());
    assert_eq!(done.summary().end, End::Stopped);
    assert!(search.finish(&done));
}

#[test]
fn an_older_searchs_results_are_dropped() {
    let scratch = Scratch::new("stale");
    scratch.file("a.txt", b"needle\n");
    let folder = scratch.folder();
    let buffers = Buffers::new();
    let mut search = ProjectSearch::new();
    let pattern = Query::new("needle").compile().expect("valid");
    let (older, older_done) = run(search.start(&folder, pattern.clone(), &buffers));
    assert_eq!(paths(&older), ["a.txt"]);
    assert!(search.accepts(&older[0], &buffers));
    // A new search makes the older one's results and summary stale.
    let (newer, newer_done) = run(search.start(&folder, pattern, &buffers));
    assert!(!search.accepts(&older[0], &buffers));
    assert!(!search.finish(&older_done));
    assert!(search.is_running());
    assert!(search.accepts(&newer[0], &buffers));
    assert!(search.finish(&newer_done));
    assert!(!search.is_running());
    // Clearing the query makes every result stale.
    search.clear();
    assert_eq!(search.current(), None);
    assert!(!search.accepts(&newer[0], &buffers));
}

/// Opens `path` into `buffers`, running the load on another thread.
fn open(buffers: &mut Buffers, path: &Path) -> BufferId {
    let job = buffers.open(path);
    let done = thread::spawn(move || job.run()).join().expect("the worker");
    buffers.finish_load(done).expect("loads").id
}

/// Types `typed` at the end of the buffer's text, through its history.
fn append(buffers: &mut Buffers, id: BufferId, typed: &str) {
    let buffer = buffers.get_mut(id).expect("open");
    let (text, history) = buffer.edit().expect("editable");
    let selection = Selection::caret(text.len());
    let transaction = Transaction::change_each(text, &selection, |cursor| {
        Some((cursor.head..cursor.head, typed, Place::End))
    })
    .expect("a transaction");
    history
        .commit(text, transaction, &selection, Instant::now(), Group::New)
        .expect("a commit");
}

#[test]
fn an_open_buffer_is_searched_in_its_unsaved_text_and_its_old_results_are_dropped() {
    let scratch = Scratch::new("buffer");
    let path = scratch.file("open.txt", b"saved text\n");
    scratch.file("closed.txt", b"needle on disk\n");
    let folder = scratch.folder();
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path);
    append(&mut buffers, id, "an unsaved needle\n");
    let version = buffers.get(id).expect("open").version();
    let mut search = ProjectSearch::new();
    let job = search.start(
        &folder,
        Query::new("needle").compile().expect("valid"),
        &buffers,
    );
    let (found, _) = run(job);
    assert_eq!(
        lines(&found),
        [
            "closed.txt:0:0: needle on disk",
            "open.txt:1:11: an unsaved needle"
        ]
    );
    let buffer_results = &found[1];
    assert_eq!(buffer_results.source(), Source::Buffer { id, version });
    assert!(search.accepts(buffer_results, &buffers));
    assert!(search.accepts(&found[0], &buffers));
    // An edit makes the buffer's results stale; the file's stay.
    append(&mut buffers, id, "more\n");
    assert!(!search.accepts(buffer_results, &buffers));
    assert!(search.accepts(&found[0], &buffers));
    // So does closing it.
    buffers.close(id);
    assert!(!search.accepts(buffer_results, &buffers));
}

#[test]
fn an_empty_query_searches_nothing() {
    let scratch = Scratch::new("empty");
    scratch.file("a.txt", b"anything\n");
    let (found, done) = search(&scratch.folder(), &Query::new(""));
    assert!(found.is_empty());
    assert_eq!(done.summary().files, 0);
    assert_eq!(done.summary().end, End::Finished);
}

#[test]
fn an_ignore_file_that_cannot_be_used_is_a_problem_and_the_rest_is_searched() {
    let scratch = Scratch::new("problem");
    // One byte past the 256 KiB an ignore file may have: its rules are not
    // used, so the file it names is searched.
    let mut big = "secret.txt\n".repeat(30_000).into_bytes();
    big.resize(256 * 1024 + 1, b'\n');
    scratch.file("sub/.gitignore", &big);
    scratch.file("sub/secret.txt", b"needle\n");
    scratch.file("a.txt", b"needle\n");
    let folder = scratch.folder();
    let (found, done) = search(&folder, &Query::new("needle"));
    assert_eq!(paths(&found), ["sub/secret.txt", "a.txt"].map(native));
    assert_eq!(done.summary().end, End::Finished);
    let problems = done.problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    let WorkspaceError::TooLarge { path, limit } = &problems[0] else {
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
fn a_query_error_names_the_pattern_problem() {
    let mut query = Query::new("(");
    query.regex = true;
    assert!(matches!(query.compile(), Err(WorkspaceError::Query { .. })));
}

#[test]
fn matches_until_a_stop_end_once_it_is_set_and_find_them_all_while_clear() {
    // Far more than one chunk of text, a match on every line.
    let text = Rope::from("one match here\n".repeat(20_000).as_str());
    assert!(text.chunks().count() > 10);
    let pattern = Query::new("match").compile().unwrap();
    let every: Vec<_> = pattern.find_iter(&text).collect();
    assert_eq!(every.len(), 20_000);
    let stop = AtomicBool::new(false);
    let found: Vec<_> = pattern.find_iter_until(&text, &stop).collect();
    assert_eq!(found, every);
    // Set before the first read, nothing is read.
    stop.store(true, Ordering::Relaxed);
    assert_eq!(pattern.find_iter_until(&text, &stop).count(), 0);
    // Set after the first match, the rest of the text is not read: the
    // matches end within the chunk being read.
    stop.store(false, Ordering::Relaxed);
    let mut matches = pattern.find_iter_until(&text, &stop);
    assert_eq!(matches.next(), Some(every[0].clone()));
    stop.store(true, Ordering::Relaxed);
    let rest = matches.count();
    assert!(rest < 1_000, "{rest} matches after the stop");
}
