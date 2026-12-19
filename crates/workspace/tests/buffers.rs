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

//! `workspace::buffers`, headless, with real files: opening, editing and
//! saving round-trip, jobs run on other threads, one buffer a file however
//! it is spelled, large and binary files open read-only, a save over a
//! file with a second hard link stops for the answer and each answer does
//! what it says, an answer for a file the path no longer reaches saves as
//! a checked save, and stale results are dropped (M4.11, M4.12, ADR-0068,
//! ADR-0069, ADR-0070). A folder's file loads beneath the root the folder
//! holds open, a file outside it does not load, and links swapped in while
//! loads run never load a file outside (M4.19, ADR-0090). A file changed
//! on disk reloads a clean buffer as one undo step, marks a modified one,
//! whose save waits for the answer to that change, and marks a deleted
//! one, which a save makes again; a check made before a save or a later
//! check is stale (M4.21, ADR-0097).

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use cargobay_text::{FileStep, Group, Place, Selection, TextError, Transaction};
use cargobay_workspace::WorkspaceError;
use cargobay_workspace::buffers::{
    BufferId, Buffers, CheckReport, Disk, LARGE_FILE_BYTES, Opened, ReadOnly, SaveMode,
    SaveQuestion, SaveReport,
};
use cargobay_workspace::folder::Folder;

/// A fresh scratch folder for one test, removed when the test passes.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("cargobay-workspace-buffers")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make the scratch folder");
        Scratch(dir)
    }

    /// `name` in the folder, holding `bytes`.
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).expect("write the file");
        path
    }

    /// The names in the folder, sorted.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .expect("list")
            .map(|entry| {
                let entry = entry.expect("an entry");
                entry.file_name().to_string_lossy().into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// Opens `path`, running the load on another thread, as a worker would.
fn open(buffers: &mut Buffers, path: &Path) -> Result<BufferId, WorkspaceError> {
    let job = buffers.open(path);
    let done = thread::spawn(move || job.run()).join().expect("the worker");
    buffers.finish_load(done).map(|opened| opened.id)
}

/// Saves `id` in `mode`, running the save on another thread.
fn save(buffers: &mut Buffers, id: BufferId, mode: SaveMode) -> SaveReport {
    let job = buffers.save(id, mode).expect("a save starts");
    let done = thread::spawn(move || job.run()).join().expect("the worker");
    buffers.finish_save(done)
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

/// Whether `platform` reads a file's links, owner and group on this
/// system (Linux now; macOS from M11.8, Windows from M12.2), without which
/// every save over a file asks.
fn checks_here(path: &Path) -> bool {
    cargobay_platform::file::metadata(path).is_ok()
}

/// A mode that saves `id` atomically without a question: a checked save
/// where `platform` can tell that an ordinary file needs none, else the
/// answer "save as a new file" to the question a checked save asks, which
/// knows the file no better.
fn atomic(buffers: &mut Buffers, id: BufferId, path: &Path) -> SaveMode {
    if checks_here(path) {
        return SaveMode::Check;
    }
    match save(buffers, id, SaveMode::Check) {
        SaveReport::Asks { question, .. } => question.save_as_new_file(),
        report => panic!("where nothing can be told, a save asks: {report:?}"),
    }
}

/// The question in `report`, which must ask.
fn asks(report: SaveReport) -> SaveQuestion {
    match report {
        SaveReport::Asks { question, .. } => question,
        other => panic!("the save must ask: {other:?}"),
    }
}

/// Says on standard error, as the gate counts it, that `test` skipped.
fn skipped(test: &str, reason: &str) {
    let _ = writeln!(io::stderr(), "SKIPPED: {test}: {reason}");
}

#[test]
fn opening_editing_and_saving_round_trips() {
    let scratch = Scratch::new("round-trip");
    let bytes = "\u{feff}fn main() {\r\n    println!(\"é\");\r\n}".as_bytes();
    let path = scratch.file("main.rs", bytes);
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    let buffer = buffers.get(id).expect("open");
    assert_eq!(buffer.path(), canonical(&path));
    assert_eq!(
        buffer.text().to_string(),
        "fn main() {\r\n    println!(\"é\");\r\n}"
    );
    assert_eq!(buffer.line_endings().crlf, 2);
    assert_eq!(buffer.trailing_break(), None);
    assert_eq!(buffer.read_only(), None);
    assert!(!buffer.is_modified());
    assert_eq!(buffer.version().get(), 0);

    // An unchanged buffer saves byte for byte, BOM and all. Where
    // `platform` cannot tell an ordinary file, a checked save asks first
    // (`atomic`).
    let mode = atomic(&mut buffers, id, &path);
    let report = save(&mut buffers, id, mode);
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), bytes);

    append(&mut buffers, id, "\r\n// more");
    let buffer = buffers.get(id).expect("open");
    assert!(buffer.is_modified());
    assert_eq!(buffer.version().get(), 1);
    let mode = atomic(&mut buffers, id, &path);
    let report = save(&mut buffers, id, mode);
    let SaveReport::Saved { version, .. } = report else {
        panic!("saved: {report:?}");
    };
    assert_eq!(version.get(), 1);
    assert!(!buffers.get(id).expect("open").is_modified());
    assert_eq!(scratch.names(), ["main.rs"], "no temporary file is left");

    // A second Cargobay reads the same text back.
    let mut again = Buffers::new();
    let reopened = open(&mut again, &path).expect("open");
    let text = again.get(reopened).expect("open").text().to_string();
    assert_eq!(text, "fn main() {\r\n    println!(\"é\");\r\n}\r\n// more");
    assert!(fs::read(&path).expect("read").starts_with(b"\xef\xbb\xbf"));
}

/// The canonical path a buffer is keyed by.
fn canonical(path: &Path) -> PathBuf {
    cargobay_core::path::canonicalize(path).expect("canonical")
}

#[test]
fn a_file_is_one_buffer_however_it_is_spelled() {
    let scratch = Scratch::new("one-buffer");
    let path = scratch.file("a.txt", b"x");
    fs::create_dir(scratch.0.join("sub")).expect("mkdir");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    let other = scratch.0.join("sub").join("..").join("a.txt");
    let job = buffers.open(&other);
    let opened = buffers.finish_load(job.run()).expect("open");
    assert_eq!(opened.id, id);
    assert!(opened.already_open);
    assert_eq!(buffers.len(), 1);
    assert_eq!(buffers.find(&canonical(&path)), Some(id));

    // A buffer closed and opened again has a new id.
    let closed = buffers.close(id).expect("was open");
    assert_eq!(closed.id(), id);
    assert!(buffers.is_empty());
    let id_again = open(&mut buffers, &path).expect("open");
    assert_ne!(id_again, id);
}

#[test]
fn a_missing_file_does_not_open() {
    let scratch = Scratch::new("missing");
    let mut buffers = Buffers::new();
    let missing = scratch.0.join("nope.txt");
    let error = open(&mut buffers, &missing).expect_err("missing");
    assert!(matches!(error, WorkspaceError::Path(_)), "{error:?}");
    let error = open(&mut buffers, &scratch.0).expect_err("a folder");
    assert!(matches!(error, WorkspaceError::Load { .. }), "{error:?}");
    assert!(buffers.is_empty());
}

#[test]
fn a_large_file_opens_read_only_until_made_editable() {
    let scratch = Scratch::new("large");
    let line = b"0123456789abcdef0123456789abcde\n";
    let mut bytes = line.repeat(LARGE_FILE_BYTES as usize / line.len());
    bytes.push(b'!');
    let path = scratch.file("big.log", &bytes);
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    let buffer = buffers.get_mut(id).expect("open");
    assert_eq!(buffer.read_only(), Some(ReadOnly::Large));
    assert_eq!(buffer.file_len(), LARGE_FILE_BYTES + 1);
    assert!(matches!(
        buffer.edit(),
        Err(WorkspaceError::ReadOnlyBuffer {
            why: ReadOnly::Large,
            ..
        })
    ));
    assert_eq!(buffer.version().get(), 0, "a refused edit is no version");
    assert!(matches!(
        buffers.save(id, SaveMode::Check),
        Err(WorkspaceError::ReadOnlyBuffer { .. })
    ));

    buffers
        .get_mut(id)
        .expect("open")
        .make_editable()
        .expect("editable");
    assert_eq!(buffers.get(id).expect("open").read_only(), None);
    append(&mut buffers, id, "?");
    let mode = atomic(&mut buffers, id, &path);
    let report = save(&mut buffers, id, mode);
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    let saved = fs::read(&path).expect("read");
    assert_eq!(saved.len(), bytes.len() + 1);
    assert!(saved.ends_with(b"!?"));
}

#[test]
fn a_file_that_is_not_text_stays_read_only() {
    let scratch = Scratch::new("not-text");
    let path = scratch.file("blob.bin", b"ok \xff\xfe not utf-8");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    let buffer = buffers.get_mut(id).expect("open");
    assert_eq!(buffer.read_only(), Some(ReadOnly::NotText));
    assert_eq!(buffer.format(), None);
    assert!(matches!(
        buffer.make_editable(),
        Err(WorkspaceError::ReadOnlyBuffer {
            why: ReadOnly::NotText,
            ..
        })
    ));
    assert!(buffer.edit().is_err());
    let error = buffers
        .save(id, SaveMode::Check)
        .expect_err("never written");
    assert!(error.to_string().contains("not text"), "{error}");
    assert_eq!(fs::read(&path).expect("read"), b"ok \xff\xfe not utf-8");
}

/// ADR-0068 and ADR-0069: a save over a file with a second name stops and
/// asks, writing nothing; "write in place" keeps the link, and "save as a
/// new file" splits it.
#[test]
fn a_second_hard_link_stops_the_save_for_the_answer() {
    let scratch = Scratch::new("hard-link");
    let path = scratch.file("one.txt", b"old");
    let other = scratch.0.join("two.txt");
    fs::hard_link(&path, &other).expect("a second name");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, " and new");

    let report = save(&mut buffers, id, SaveMode::Check);
    let SaveReport::Asks {
        id: asked,
        question,
    } = report
    else {
        panic!("the save must ask: {report:?}");
    };
    assert_eq!(asked, id);
    if checks_here(&path) {
        assert!(question.splits_link());
        assert_eq!(question.links(), Some(2));
        assert_eq!(question.changes_user(), Some(false));
        assert_eq!(question.changes_group(), Some(false));
    } else {
        assert_eq!(question.links(), None, "unknown here, so it asks");
    }
    assert_eq!(question.target(), canonical(&path));
    assert_eq!(fs::read(&path).expect("read"), b"old");
    assert_eq!(fs::read(&other).expect("read"), b"old");
    assert_eq!(
        scratch.names(),
        ["one.txt", "two.txt"],
        "nothing left behind"
    );
    let buffer = buffers.get(id).expect("open");
    assert!(buffer.is_modified());
    assert!(!buffer.is_saving(), "an answer may start the next save");

    // Write in place: both names hold the new text.
    let report = save(&mut buffers, id, question.write_in_place());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"old and new");
    assert_eq!(fs::read(&other).expect("read"), b"old and new");
    assert!(!buffers.get(id).expect("open").is_modified());

    // Save as a new file: the other name keeps the text it had. The file
    // still has two names, so the save asks again first.
    append(&mut buffers, id, ", newer");
    let report = save(&mut buffers, id, SaveMode::Check);
    let SaveReport::Asks { question, .. } = report else {
        panic!("the save must ask again: {report:?}");
    };
    let report = save(&mut buffers, id, question.save_as_new_file());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"old and new, newer");
    assert_eq!(fs::read(&other).expect("read"), b"old and new");
    assert_eq!(scratch.names(), ["one.txt", "two.txt"]);

    // Now one name each, so the default save asks nothing where it can
    // tell.
    append(&mut buffers, id, "!");
    let report = save(&mut buffers, id, SaveMode::Check);
    if checks_here(&path) {
        assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
        assert_eq!(fs::read(&path).expect("read"), b"old and new, newer!");
    } else {
        assert!(matches!(report, SaveReport::Asks { .. }), "{report:?}");
    }
}

/// M4.12, ADR-0070: the path was renamed over while the user decided, by
/// a file with two names of its own, and again after the next question.
/// Neither answer writes into the file there: each saves as a checked
/// save, which asks again, about that file; the answer to the last
/// question writes in place into it.
#[test]
fn an_answer_for_a_file_renamed_over_asks_again() {
    let test = "an_answer_for_a_file_renamed_over_asks_again";
    let scratch = Scratch::new("renamed-over");
    let path = scratch.file("one.txt", b"old");
    fs::hard_link(&path, scratch.0.join("two.txt")).expect("a second name");
    if !checks_here(&path) {
        skipped(test, "`platform` reads no file identity on this system");
        return;
    }
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, " and new");
    let first = asks(save(&mut buffers, id, SaveMode::Check));

    // Another program saves its own file, which has a second name too.
    let theirs = scratch.file("three.txt", b"theirs");
    fs::hard_link(&theirs, scratch.0.join("four.txt")).expect("its second name");
    fs::rename(&theirs, &path).expect("renamed over");
    let second = asks(save(&mut buffers, id, first.write_in_place()));
    assert_ne!(second.file(), first.file(), "about the file there now");
    assert!(second.splits_link());
    assert_eq!(fs::read(&path).expect("read"), b"theirs");
    assert_eq!(
        fs::read(scratch.0.join("four.txt")).expect("read"),
        b"theirs"
    );

    // And again, before the user answers the second question.
    let later = scratch.file("five.txt", b"later");
    fs::hard_link(&later, scratch.0.join("six.txt")).expect("its second name");
    fs::rename(&later, &path).expect("renamed over");
    let third = asks(save(&mut buffers, id, second.save_as_new_file()));
    assert_ne!(third.file(), second.file());
    assert_eq!(fs::read(&path).expect("read"), b"later");
    assert_eq!(fs::read(scratch.0.join("six.txt")).expect("read"), b"later");
    assert_eq!(
        fs::read(scratch.0.join("four.txt")).expect("read"),
        b"theirs"
    );
    assert_eq!(fs::read(scratch.0.join("two.txt")).expect("read"), b"old");
    assert_eq!(
        scratch.names(),
        ["four.txt", "one.txt", "six.txt", "two.txt"],
        "no temporary file left"
    );

    // The answer to the last question is for the file there now.
    let report = save(&mut buffers, id, third.write_in_place());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"old and new");
    assert_eq!(
        fs::read(scratch.0.join("six.txt")).expect("read"),
        b"old and new"
    );
    assert_eq!(
        fs::read(scratch.0.join("four.txt")).expect("read"),
        b"theirs"
    );
    assert_eq!(fs::read(scratch.0.join("two.txt")).expect("read"), b"old");
}

/// M4.12, ADR-0070: the file was deleted, both its names, and made again
/// while the user decided, so the new file may get the old one's inode
/// number, which ext4 gives it. "Write in place" writes nothing into the
/// new file: the save runs as a checked save, which renames its own file
/// over the path, as for any ordinary file.
#[test]
fn an_answer_for_a_file_deleted_and_made_again_saves_as_a_checked_save() {
    let test = "an_answer_for_a_file_deleted_and_made_again_saves_as_a_checked_save";
    let scratch = Scratch::new("made-again");
    let path = scratch.file("one.txt", b"old");
    fs::hard_link(&path, scratch.0.join("two.txt")).expect("a second name");
    if !checks_here(&path) {
        skipped(test, "`platform` reads no file identity on this system");
        return;
    }
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, " and new");
    let question = asks(save(&mut buffers, id, SaveMode::Check));

    fs::remove_file(&path).expect("delete");
    fs::remove_file(scratch.0.join("two.txt")).expect("delete its other name");
    fs::write(&path, b"theirs").expect("made again");
    let made = cargobay_platform::file::metadata(&path).expect("read").id;
    if Some(made) == question.file() {
        skipped(
            test,
            "this file system gave the new file the old one's identity, so the two \
             cannot be told apart",
        );
        return;
    }
    // A handle on the new file, which a rename over the path leaves as it
    // is, and a write in place would not.
    let mut handle = fs::File::open(&path).expect("open theirs");

    let report = save(&mut buffers, id, question.write_in_place());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"old and new");
    let mut kept = Vec::new();
    io::Read::read_to_end(&mut handle, &mut kept).expect("read theirs");
    assert_eq!(kept, b"theirs", "nothing written into the new file");
    assert_eq!(scratch.names(), ["one.txt"]);
}

/// M4.12: "write in place" for a file deleted while the user decided, and
/// not made again, saves as a checked save of a deleted file does: it
/// makes the file anew, with a new file's permissions, and the other name
/// keeps the old text.
#[test]
fn an_answer_for_a_deleted_file_makes_it_again() {
    let test = "an_answer_for_a_deleted_file_makes_it_again";
    let scratch = Scratch::new("deleted-answer");
    let path = scratch.file("one.txt", b"old");
    fs::hard_link(&path, scratch.0.join("two.txt")).expect("a second name");
    if !checks_here(&path) {
        skipped(test, "`platform` reads no file identity on this system");
        return;
    }
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, " and new");
    let question = asks(save(&mut buffers, id, SaveMode::Check));
    fs::remove_file(&path).expect("delete");

    let report = save(&mut buffers, id, question.write_in_place());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"old and new");
    assert_eq!(fs::read(scratch.0.join("two.txt")).expect("read"), b"old");
}

/// M4.12: "save as a new file" when the path now reaches another program's
/// ordinary file, with one name and this user's owner and group: the
/// question asked again finds nothing to ask, so the save renames, as a
/// checked save would, and the replaced file keeps its bytes.
#[test]
fn a_new_file_answer_over_an_ordinary_file_renames_as_a_checked_save() {
    let test = "a_new_file_answer_over_an_ordinary_file_renames_as_a_checked_save";
    let scratch = Scratch::new("new-file-ordinary");
    let path = scratch.file("one.txt", b"old");
    fs::hard_link(&path, scratch.0.join("two.txt")).expect("a second name");
    if !checks_here(&path) {
        skipped(test, "`platform` reads no file identity on this system");
        return;
    }
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, " and new");
    let question = asks(save(&mut buffers, id, SaveMode::Check));

    let theirs = scratch.file("three.txt", b"theirs");
    fs::rename(&theirs, &path).expect("renamed over");
    let mut handle = fs::File::open(&path).expect("open theirs");
    let report = save(&mut buffers, id, question.save_as_new_file());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"old and new");
    let mut kept = Vec::new();
    io::Read::read_to_end(&mut handle, &mut kept).expect("read theirs");
    assert_eq!(kept, b"theirs");
    assert_eq!(fs::read(scratch.0.join("two.txt")).expect("read"), b"old");
    assert_eq!(scratch.names(), ["one.txt", "two.txt"]);
}

/// A file of this user's, with one name, in a folder of this user's, saves
/// without a question where `platform` can tell; elsewhere every save over
/// a file asks.
#[test]
fn an_ordinary_file_saves_without_a_question_where_it_can_be_told() {
    let scratch = Scratch::new("ordinary");
    let path = scratch.file("plain.txt", b"a");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, "b");
    let report = save(&mut buffers, id, SaveMode::Check);
    if checks_here(&path) {
        assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
        assert_eq!(fs::read(&path).expect("read"), b"ab");
    } else {
        let _ = writeln!(
            io::stderr(),
            "SKIPPED: an_ordinary_file_saves_without_a_question_where_it_can_be_told: \
             `platform` reads no file metadata on this system, so the save asks"
        );
        assert!(matches!(report, SaveReport::Asks { .. }), "{report:?}");
    }
}

/// A file deleted after it was opened is saved again as a new file, with
/// nothing to compare, so no question.
#[test]
fn a_file_deleted_since_it_opened_is_made_again() {
    let scratch = Scratch::new("deleted");
    let path = scratch.file("gone.txt", b"text");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    fs::remove_file(&path).expect("delete");
    let report = save(&mut buffers, id, SaveMode::Check);
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"text");
}

#[test]
fn saves_are_serialized_and_stale_results_dropped() {
    let scratch = Scratch::new("stale");
    let path = scratch.file("s.txt", b"one");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, " two");

    let mode = atomic(&mut buffers, id, &path);
    let first = buffers.save(id, mode).expect("a save");
    assert_eq!(first.version().get(), 1);
    assert!(buffers.get(id).expect("open").is_saving());
    assert!(matches!(
        buffers.save(id, SaveMode::Check),
        Err(WorkspaceError::SaveInFlight { .. })
    ));

    // Typing while the save runs: the save writes the text it started with,
    // and the buffer stays modified.
    append(&mut buffers, id, " three");
    assert!(!buffers.is_current(id, first.version()));
    let report = buffers.finish_save(first.run());
    let SaveReport::Saved { version, .. } = report else {
        panic!("saved: {report:?}");
    };
    assert_eq!(version.get(), 1);
    assert_eq!(fs::read(&path).expect("read"), b"one two");
    let buffer = buffers.get(id).expect("open");
    assert!(buffer.is_modified());
    assert!(buffers.is_current(id, buffer.version()));

    // A result for a buffer closed meanwhile is stale.
    let job = buffers.save(id, SaveMode::Check).expect("a save");
    let done = job.run();
    buffers.close(id).expect("open");
    assert!(matches!(buffers.finish_save(done), SaveReport::Stale));
    assert!(matches!(
        buffers.save(id, SaveMode::Check),
        Err(WorkspaceError::NoBuffer { .. })
    ));
}

#[test]
fn a_failed_save_leaves_the_buffer_modified() {
    let scratch = Scratch::new("failed");
    fs::create_dir(scratch.0.join("dir")).expect("mkdir");
    let path = scratch.file("dir/f.txt", b"kept");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, "!");
    fs::remove_dir_all(scratch.0.join("dir")).expect("remove the folder");
    let report = save(&mut buffers, id, SaveMode::Check);
    let SaveReport::Failed { error, .. } = report else {
        panic!("failed: {report:?}");
    };
    assert!(matches!(error, WorkspaceError::Save { .. }), "{error:?}");
    let buffer = buffers.get(id).expect("open");
    assert!(buffer.is_modified() && !buffer.is_saving());
}

#[test]
fn debug_output_never_shows_the_text() {
    let scratch = Scratch::new("debug");
    let path = scratch.file("notes.txt", b"words kept out of the output");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    let job = buffers.save(id, SaveMode::Check).expect("a save");
    for shown in [
        format!("{:?}", buffers.get(id).expect("open")),
        format!("{job:?}"),
        format!("{buffers:?}"),
    ] {
        assert!(!shown.contains("words kept"), "{shown}");
    }
    drop(job);
}

/// Opens `path` as a file of `folder`, running the load on another thread.
fn open_in(
    buffers: &mut Buffers,
    folder: &Folder,
    path: &Path,
) -> Result<BufferId, WorkspaceError> {
    let job = buffers.open_in(folder, path);
    let done = thread::spawn(move || job.run()).join().expect("the worker");
    buffers.finish_load(done).map(|opened| opened.id)
}

/// Puts a symbolic link to `target` at `at`: `false`, having said that
/// `test` skipped, where this system or user cannot make one.
fn linked(test: &str, target: &Path, at: &Path) -> bool {
    // `fs::soft_link` is deprecated in favor of one function per system,
    // which would need a platform `cfg` (`AGENTS.md` rule 5).
    #[expect(deprecated, reason = "the one link function without a platform cfg")]
    let made = fs::soft_link(target, at);
    match made {
        Ok(()) => true,
        Err(reason) => {
            skipped(test, &format!("no link: {reason}"));
            false
        }
    }
}

/// Puts a link to `target` at `at`, where a file or folder is, then puts
/// it back, as another program writing in the folder would: `true` if the
/// link was there for a while.
fn swap_and_back(at: &Path, target: &Path) -> bool {
    let aside = at.with_extension("aside");
    if fs::rename(at, &aside).is_err() {
        return false;
    }
    #[expect(deprecated, reason = "the one link function without a platform cfg")]
    let made = fs::soft_link(target, at);
    if made.is_ok() {
        fs::remove_file(at).expect("remove the link");
    }
    fs::rename(&aside, at).expect("put it back");
    made.is_ok()
}

/// Whether this system holds a folder's root open, so that a load beneath
/// it never goes by a path; else it says that `test` skipped.
fn holds_roots(test: &str, path: &Path) -> bool {
    match cargobay_platform::file::Root::open(&canonical(path)) {
        Err(cargobay_platform::Error::Unsupported { .. }) => {
            skipped(
                test,
                "this system loads a folder's files by path until M11.8 and M12.2",
            );
            false
        }
        _ => true,
    }
}

#[test]
fn a_folder_s_file_loads_beneath_it_as_the_one_buffer_of_the_file() {
    let scratch = Scratch::new("in-folder");
    fs::create_dir(scratch.0.join("src")).expect("mkdir");
    let path = scratch.file("src/notes.txt", b"inside\r\n");
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let mut buffers = Buffers::new();
    let id = open_in(&mut buffers, &folder, &path).expect("open");
    let buffer = buffers.get(id).expect("open");
    assert_eq!(*buffer.text(), "inside\r\n");
    assert_eq!(buffer.path(), canonical(&path));
    assert_eq!(buffer.file_len(), 8);
    assert_eq!(buffer.read_only(), None);
    // The same file opened without the folder is the same buffer.
    let job = buffers.open(&path);
    let opened = buffers.finish_load(job.run()).expect("open");
    assert_eq!(
        opened,
        Opened {
            id,
            already_open: true
        }
    );
    assert_eq!(buffers.len(), 1);
}

#[test]
fn a_file_outside_the_folder_does_not_load() {
    let test = "a_file_outside_the_folder_does_not_load";
    let scratch = Scratch::new("not-in-folder");
    let outside = Scratch::new("not-in-folder-outside");
    let secret = outside.file("secret.txt", b"outside\n");
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let mut buffers = Buffers::new();
    let outside_of = |error: &WorkspaceError| {
        matches!(
            error,
            WorkspaceError::NotInFolder { path, folder: root }
                if *path == canonical(&secret) && root == folder.root()
        )
    };
    let error = open_in(&mut buffers, &folder, &secret).expect_err("outside");
    assert!(outside_of(&error), "{error:?}");
    // The root itself is a folder, not a file.
    let error = open_in(&mut buffers, &folder, &scratch.0).expect_err("the root");
    assert!(
        matches!(
            &error,
            WorkspaceError::Load {
                path,
                source: TextError::NotRegularFile { directory: true },
            } if path == folder.root()
        ),
        "{error:?}"
    );
    assert!(buffers.is_empty());
    // A link in the folder to a file outside: its canonical path is out.
    let link = scratch.0.join("link.txt");
    if !linked(test, &secret, &link) {
        return;
    }
    let error = open_in(&mut buffers, &folder, &link).expect_err("a link out");
    assert!(outside_of(&error), "{error:?}");
    assert!(buffers.is_empty());
}

#[test]
fn a_folder_at_a_file_s_name_does_not_load_either_way() {
    let scratch = Scratch::new("folder-at-name");
    let path = scratch.0.join("notes.txt");
    fs::create_dir(&path).expect("mkdir");
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let mut buffers = Buffers::new();
    let a_folder = |error: &WorkspaceError| {
        matches!(
            error,
            WorkspaceError::Load {
                path: at,
                source: TextError::NotRegularFile { directory: true },
            } if *at == canonical(&path)
        )
    };
    let error = open_in(&mut buffers, &folder, &path).expect_err("a folder");
    assert!(a_folder(&error), "{error:?}");
    // Without the folder, as before M4.19 (ADR-0094).
    let error = open(&mut buffers, &path).expect_err("a folder");
    assert!(a_folder(&error), "{error:?}");
    assert!(buffers.is_empty());
}

#[test]
fn a_link_in_the_path_given_is_followed_to_the_file_it_names() {
    let test = "a_link_in_the_path_given_is_followed_to_the_file_it_names";
    let scratch = Scratch::new("link-given");
    fs::create_dir(scratch.0.join("real")).expect("mkdir");
    let target = scratch.file("real/notes.txt", b"linked\n");
    let link = scratch.0.join("alias");
    if !linked(test, &scratch.0.join("real"), &link) {
        return;
    }
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &link.join("notes.txt")).expect("open");
    let buffer = buffers.get(id).expect("open");
    assert_eq!(*buffer.text(), "linked\n");
    assert_eq!(buffer.path(), canonical(&target));
}

#[test]
fn a_root_swapped_for_a_link_after_it_opened_loads_nothing_outside() {
    let test = "a_root_swapped_for_a_link_after_it_opened_loads_nothing_outside";
    let scratch = Scratch::new("root-swapped");
    let outside = Scratch::new("root-swapped-outside");
    scratch.file("notes.txt", b"inside\n");
    let secret = outside.file("notes.txt", b"outside\n");
    let folder = Folder::open(&scratch.0).expect("open the folder");
    // Another program moves the whole folder aside and puts a link to a
    // folder outside at its name.
    let aside = scratch.0.with_extension("aside");
    fs::rename(&scratch.0, &aside).expect("move the folder aside");
    if !linked(test, &outside.0, &scratch.0) {
        fs::rename(&aside, &scratch.0).expect("put it back");
        return;
    }
    let mut buffers = Buffers::new();
    let loaded = open_in(&mut buffers, &folder, &scratch.0.join("notes.txt"));
    fs::remove_file(&scratch.0).expect("remove the link");
    fs::rename(&aside, &scratch.0).expect("put it back");
    let error = loaded.expect_err("the path now reaches a file outside");
    assert!(
        matches!(&error, WorkspaceError::NotInFolder { path, .. } if *path == canonical(&secret)),
        "{error:?}"
    );
    assert!(buffers.is_empty());
}

/// What [`loads_while_swapping`] counted.
struct Swapped {
    /// Loads that gave a buffer, so a load that refused everything shows.
    loaded: u32,
    /// Buffers named after a file whose text they do not hold: a file in
    /// the folder holds "inside", one outside it "outside".
    misnamed: u32,
    /// Buffers of a file outside the folder, named after it.
    outside: u32,
    /// The errors that were none of the ways a swap refuses a load.
    unexpected: Vec<String>,
}

/// Loads `file` and `nested`, a file in the folder `dir`, `rounds` times
/// each with `load`, while another thread swaps `file`, and `dir`, for
/// links to the same names in `outside` and back.
fn loads_while_swapping(
    file: &Path,
    dir: &Path,
    nested: &Path,
    outside: &Path,
    rounds: u32,
    load: impl Fn(&Buffers, &Path) -> cargobay_workspace::buffers::LoadJob,
) -> Swapped {
    let outside_root = canonical(outside);
    let done = Arc::new(AtomicBool::new(false));
    let swapper = {
        let done = Arc::clone(&done);
        let (at, dir, target) = (file.to_path_buf(), dir.to_path_buf(), outside.to_path_buf());
        thread::spawn(move || {
            let mut swaps = 0_u32;
            while !done.load(Ordering::Relaxed) {
                swaps += u32::from(swap_and_back(&at, &target.join("file.txt")));
                swaps += u32::from(swap_and_back(&dir, &target.join("dir")));
            }
            swaps
        })
    };
    let mut counted = Swapped {
        loaded: 0,
        misnamed: 0,
        outside: 0,
        unexpected: Vec::new(),
    };
    for _ in 0..rounds {
        for path in [file, nested] {
            let mut buffers = Buffers::new();
            match buffers.finish_load(load(&buffers, path).run()) {
                Ok(opened) => {
                    let buffer = buffers.get(opened.id).expect("open");
                    let is_outside = buffer.path().starts_with(&outside_root);
                    let named = if is_outside { "outside\n" } else { "inside\n" };
                    counted.loaded += 1;
                    counted.misnamed += u32::from(*buffer.text() != named);
                    counted.outside += u32::from(is_outside);
                }
                // Each way a swap refuses a load: the path aside, or a link
                // there, as canonicalizing found it, or at the open.
                Err(
                    WorkspaceError::Path(_)
                    | WorkspaceError::NotInFolder { .. }
                    | WorkspaceError::NotRegularFile { .. }
                    | WorkspaceError::NotBrowsable { .. },
                ) => {}
                Err(WorkspaceError::Load {
                    source:
                        TextError::Io {
                            step: FileStep::Open,
                            error,
                        },
                    ..
                }) if error.kind() == io::ErrorKind::NotFound => {}
                Err(other) => counted.unexpected.push(other.to_string()),
            }
        }
    }
    done.store(true, Ordering::Relaxed);
    let swaps = swapper.join().expect("the swapper");
    assert!(swaps > 0, "nothing was ever swapped");
    counted
}

/// A folder with `file.txt` and `dir/file.txt` saying "inside", and one
/// outside it with the same names saying "outside"; `None`, having said
/// that `test` skipped, where loads go by path or no link can be made.
fn swap_scratch(test: &str, name: &str) -> Option<(Scratch, Scratch)> {
    let scratch = Scratch::new(name);
    let outside = Scratch::new(&format!("{name}-outside"));
    fs::create_dir(scratch.0.join("dir")).expect("mkdir");
    fs::create_dir(outside.0.join("dir")).expect("mkdir");
    scratch.file("file.txt", b"inside\n");
    scratch.file("dir/file.txt", b"inside\n");
    outside.file("file.txt", b"outside\n");
    outside.file("dir/file.txt", b"outside\n");
    // By path, as on systems that hold no folder open until M11.8 and
    // M12.2, a load can still be sent outside (ADR-0090).
    if !holds_roots(test, &scratch.0) || !linked(test, &outside.0, &scratch.0.join("probe")) {
        return None;
    }
    fs::remove_file(scratch.0.join("probe")).expect("remove the probe");
    Some((scratch, outside))
}

#[test]
fn links_swapped_in_while_loading_never_load_a_file_outside() {
    let test = "links_swapped_in_while_loading_never_load_a_file_outside";
    let Some((scratch, outside)) = swap_scratch(test, "swapped") else {
        return;
    };
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let counted = loads_while_swapping(
        &scratch.0.join("file.txt"),
        &scratch.0.join("dir"),
        &scratch.0.join("dir/file.txt"),
        &outside.0,
        2_000,
        |buffers, path| buffers.open_in(&folder, path),
    );
    assert!(counted.loaded > 0, "no load gave a buffer");
    assert_eq!(counted.outside, 0, "loads of a file outside");
    assert_eq!(counted.misnamed, 0, "buffers holding another file's text");
    assert!(counted.unexpected.is_empty(), "{:?}", counted.unexpected);
}

#[test]
fn links_swapped_in_while_loading_with_no_folder_never_load_another_file() {
    let test = "links_swapped_in_while_loading_with_no_folder_never_load_another_file";
    let Some((scratch, outside)) = swap_scratch(test, "swapped-no-folder") else {
        return;
    };
    // A link in the path given is followed, so a file outside may load,
    // but under its own canonical path: a buffer must hold the text of
    // the file it is named after, never that of a file a link swapped in
    // since names (ADR-0094). The window between canonicalizing and the
    // open is narrower than a folder's load had, so more rounds.
    let counted = loads_while_swapping(
        &scratch.0.join("file.txt"),
        &scratch.0.join("dir"),
        &scratch.0.join("dir/file.txt"),
        &outside.0,
        20_000,
        |buffers, path| buffers.open(path),
    );
    assert!(counted.loaded > 0, "no load gave a buffer");
    assert_eq!(counted.misnamed, 0, "buffers holding another file's text");
    assert!(counted.unexpected.is_empty(), "{:?}", counted.unexpected);
}

/// The permission bits of the file at `path`, as `platform` reads them.
fn mode(path: &Path) -> u32 {
    cargobay_platform::file::metadata(path)
        .expect("read the file's metadata")
        .permissions
}

/// Gives the file at `path` the permission bits `permissions`.
fn chmod(path: &Path, permissions: u32) {
    let file = fs::File::open(path).expect("open the file");
    cargobay_platform::file::set_permissions(&file, permissions).expect("set its bits");
}

/// Whether `error` refuses a save as something not a regular file at the
/// buffer's path, `canonical` (ADR-0095).
fn not_regular_at(error: &WorkspaceError, canonical: &Path) -> bool {
    matches!(error, WorkspaceError::NotRegularFile { path } if path == canonical)
}

/// The error in `report`, which must fail.
fn failed(report: SaveReport) -> WorkspaceError {
    match report {
        SaveReport::Failed { error, .. } => error,
        other => panic!("the save must fail: {other:?}"),
    }
}

/// M4.20, ADR-0095: a folder's file saves beneath the folder's root, as a
/// save by path does: atomically, with the file's permission bits less
/// setuid and setgid, asking before a rename that would split a link, and
/// leaving no temporary file behind.
#[test]
fn a_folder_s_file_saves_beneath_its_root_as_a_save_by_path_does() {
    let test = "a_folder_s_file_saves_beneath_its_root_as_a_save_by_path_does";
    let Some((scratch, outside)) = swap_scratch(test, "save-in-folder") else {
        return;
    };
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let mut buffers = Buffers::new();
    let path = scratch.0.join("dir/file.txt");
    chmod(&path, 0o4640);
    let id = open_in(&mut buffers, &folder, &path).expect("open");
    append(&mut buffers, id, "saved\n");
    let report = save(&mut buffers, id, SaveMode::Check);
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"inside\nsaved\n");
    assert_eq!(mode(&path), 0o640, "the bits kept, less setuid");
    assert_eq!(
        fs::read_dir(scratch.0.join("dir")).expect("list").count(),
        1,
        "no temporary file left"
    );

    // A second name: the save asks, about the file by its own path, and
    // each answer does what it says.
    let other = scratch.0.join("dir/other.txt");
    fs::hard_link(&path, &other).expect("a second name");
    append(&mut buffers, id, "again\n");
    let question = asks(save(&mut buffers, id, SaveMode::Check));
    assert_eq!(question.target(), canonical(&path));
    assert_eq!(question.links(), Some(2));
    assert_eq!(fs::read(&path).expect("read"), b"inside\nsaved\n");
    let report = save(&mut buffers, id, question.write_in_place());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&other).expect("read"), b"inside\nsaved\nagain\n");
    append(&mut buffers, id, "split\n");
    let question = asks(save(&mut buffers, id, SaveMode::Check));
    let report = save(&mut buffers, id, question.save_as_new_file());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(
        fs::read(&path).expect("read"),
        b"inside\nsaved\nagain\nsplit\n"
    );
    assert_eq!(fs::read(&other).expect("read"), b"inside\nsaved\nagain\n");
    let mut names: Vec<_> = fs::read_dir(scratch.0.join("dir"))
        .expect("list")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["file.txt", "other.txt"]);

    // Deleted since it opened: made again, with a new file's bits.
    fs::remove_file(&path).expect("delete");
    let report = save(&mut buffers, id, SaveMode::Check);
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(
        fs::read(&path).expect("read"),
        b"inside\nsaved\nagain\nsplit\n"
    );
    let made = scratch.file("made-by-std.txt", b"");
    assert_eq!(mode(&path), mode(&made));
    assert_eq!(
        fs::read(outside.0.join("dir/file.txt")).expect("read"),
        b"outside\n"
    );
}

/// M4.20, ADR-0095: a link put at a folder's file since it loaded fails
/// every kind of save, which writes nothing, inside or outside; a save by
/// path followed it out of the folder.
#[test]
fn a_link_put_at_a_folder_s_file_fails_its_saves_and_writes_nothing() {
    let test = "a_link_put_at_a_folder_s_file_fails_its_saves_and_writes_nothing";
    let Some((scratch, outside)) = swap_scratch(test, "save-link-at-file") else {
        return;
    };
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let mut buffers = Buffers::new();
    let path = scratch.0.join("dir/file.txt");
    fs::hard_link(&path, scratch.0.join("dir/other.txt")).expect("a second name");
    let id = open_in(&mut buffers, &folder, &path).expect("open");
    let buffer_path = canonical(&path);
    append(&mut buffers, id, "mine\n");
    let question = asks(save(&mut buffers, id, SaveMode::Check));

    // Another program moves the file aside and links its name outside.
    fs::rename(&path, scratch.0.join("dir/file.aside")).expect("move it aside");
    assert!(linked(test, &outside.0.join("dir/file.txt"), &path));
    let error = failed(save(&mut buffers, id, question.write_in_place()));
    assert!(not_regular_at(&error, &buffer_path), "{error:?}");
    let error = failed(save(&mut buffers, id, SaveMode::Check));
    assert!(not_regular_at(&error, &buffer_path), "{error:?}");
    assert_eq!(
        fs::read(outside.0.join("dir/file.txt")).expect("read"),
        b"outside\n"
    );
    assert_eq!(
        fs::read(scratch.0.join("dir/file.aside")).expect("read"),
        b"inside\n"
    );
    let link = fs::symlink_metadata(&path).expect("the link");
    assert!(link.file_type().is_symlink(), "the link is left as it is");
    assert_eq!(
        fs::read_dir(scratch.0.join("dir")).expect("list").count(),
        3,
        "no temporary file left"
    );
    assert!(buffers.get(id).expect("open").is_modified());

    // Put back, the file saves again.
    fs::remove_file(&path).expect("remove the link");
    fs::rename(scratch.0.join("dir/file.aside"), &path).expect("put it back");
    let question = asks(save(&mut buffers, id, SaveMode::Check));
    let report = save(&mut buffers, id, question.write_in_place());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"inside\nmine\n");
}

/// M4.20, ADR-0095: a link put at a folder on a folder's file's way since
/// it loaded fails every kind of save, which writes nothing outside.
#[test]
fn a_link_put_at_a_folder_on_the_way_fails_the_saves_and_writes_nothing() {
    let test = "a_link_put_at_a_folder_on_the_way_fails_the_saves_and_writes_nothing";
    let Some((scratch, outside)) = swap_scratch(test, "save-link-on-way") else {
        return;
    };
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let mut buffers = Buffers::new();
    let path = scratch.0.join("dir/file.txt");
    fs::hard_link(&path, scratch.0.join("dir/other.txt")).expect("a second name");
    let id = open_in(&mut buffers, &folder, &path).expect("open");
    append(&mut buffers, id, "mine\n");
    let question = asks(save(&mut buffers, id, SaveMode::Check));

    fs::rename(scratch.0.join("dir"), scratch.0.join("dir.aside")).expect("move it aside");
    assert!(linked(test, &outside.0.join("dir"), &scratch.0.join("dir")));
    let on_the_way = |error: &WorkspaceError| match error {
        WorkspaceError::NotBrowsable { path } => path == Path::new("dir"),
        _ => false,
    };
    let error = failed(save(&mut buffers, id, question.write_in_place()));
    assert!(on_the_way(&error), "{error:?}");
    let error = failed(save(&mut buffers, id, SaveMode::Check));
    assert!(on_the_way(&error), "{error:?}");
    assert_eq!(
        fs::read(outside.0.join("dir/file.txt")).expect("read"),
        b"outside\n"
    );
    assert_eq!(
        fs::read_dir(outside.0.join("dir")).expect("list").count(),
        1,
        "nothing made outside"
    );
    assert_eq!(
        fs::read(scratch.0.join("dir.aside/file.txt")).expect("read"),
        b"inside\n"
    );
}

/// M4.20: a buffer opened without its folder takes the folder that a
/// later load of its file through the folder finds it in, so its saves
/// write beneath the folder's root too.
#[test]
fn a_buffer_opened_without_a_folder_takes_the_folder_that_finds_it() {
    let test = "a_buffer_opened_without_a_folder_takes_the_folder_that_finds_it";
    let Some((scratch, outside)) = swap_scratch(test, "save-folder-taken") else {
        return;
    };
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let mut buffers = Buffers::new();
    let path = scratch.0.join("file.txt");
    let id = open(&mut buffers, &path).expect("open");
    assert_eq!(open_in(&mut buffers, &folder, &path).expect("open"), id);
    let buffer_path = canonical(&path);
    append(&mut buffers, id, "mine\n");
    fs::rename(&path, scratch.0.join("file.aside")).expect("move it aside");
    assert!(linked(test, &outside.0.join("file.txt"), &path));
    let error = failed(save(&mut buffers, id, SaveMode::Check));
    assert!(not_regular_at(&error, &buffer_path), "{error:?}");
    assert_eq!(
        fs::read(outside.0.join("file.txt")).expect("read"),
        b"outside\n"
    );
}

/// What [`saves_while_swapping`] counted.
struct SavesSwapped {
    /// Saves that wrote the file.
    saved: u32,
    /// Saves that asked, writing nothing.
    asked: u32,
    /// The reports that were none of the ways a swap refuses a save.
    unexpected: Vec<String>,
}

/// Saves the buffers `ids` of `buffers`, each edited first, `rounds` times,
/// while another thread swaps `file`, and `dir`, for links to the same
/// names in `outside` and back.
fn saves_while_swapping(
    buffers: &mut Buffers,
    ids: &[BufferId],
    file: &Path,
    dir: &Path,
    outside: &Path,
    rounds: u32,
) -> SavesSwapped {
    let done = Arc::new(AtomicBool::new(false));
    let swapper = {
        let done = Arc::clone(&done);
        let (at, dir, target) = (file.to_path_buf(), dir.to_path_buf(), outside.to_path_buf());
        thread::spawn(move || {
            let mut swaps = 0_u32;
            while !done.load(Ordering::Relaxed) {
                swaps += u32::from(swap_and_back(&at, &target.join("file.txt")));
                swaps += u32::from(swap_and_back(&dir, &target.join("dir")));
            }
            swaps
        })
    };
    let mut counted = SavesSwapped {
        saved: 0,
        asked: 0,
        unexpected: Vec::new(),
    };
    for _ in 0..rounds {
        for &id in ids {
            append(buffers, id, "x");
            let job = buffers.save(id, SaveMode::Check).expect("a save starts");
            match buffers.finish_save(job.run()) {
                SaveReport::Saved { .. } => counted.saved += 1,
                SaveReport::Asks { .. } => counted.asked += 1,
                // Each way a swap refuses a save: a link, or nothing, where
                // the file or a folder on its way was.
                SaveReport::Failed {
                    error:
                        WorkspaceError::NotRegularFile { .. } | WorkspaceError::NotBrowsable { .. },
                    ..
                } => {}
                SaveReport::Failed {
                    error:
                        WorkspaceError::Save {
                            source: TextError::Io { error, .. },
                            ..
                        },
                    ..
                } if error.kind() == io::ErrorKind::NotFound => {}
                other => counted.unexpected.push(format!("{other:?}")),
            }
        }
    }
    done.store(true, Ordering::Relaxed);
    let swaps = swapper.join().expect("the swapper");
    assert!(swaps > 0, "nothing was ever swapped");
    counted
}

/// M4.20's first `Accept` line, under load: saves of a folder's file and
/// of one in a folder on its way, while another thread swaps the file and
/// the folder for links outside and back, never write, rename or remove a
/// file outside the folder.
#[test]
fn links_swapped_in_while_saving_never_change_a_file_outside() {
    let test = "links_swapped_in_while_saving_never_change_a_file_outside";
    let Some((scratch, outside)) = swap_scratch(test, "save-swapped") else {
        return;
    };
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let mut buffers = Buffers::new();
    let ids = [
        open_in(&mut buffers, &folder, &scratch.0.join("file.txt")).expect("open"),
        open_in(&mut buffers, &folder, &scratch.0.join("dir/file.txt")).expect("open"),
    ];
    let counted = saves_while_swapping(
        &mut buffers,
        &ids,
        &scratch.0.join("file.txt"),
        &scratch.0.join("dir"),
        &outside.0,
        300,
    );
    assert!(counted.saved > 0, "no save wrote the file");
    assert!(counted.unexpected.is_empty(), "{:?}", counted.unexpected);
    for name in ["file.txt", "dir/file.txt"] {
        assert_eq!(fs::read(outside.0.join(name)).expect("read"), b"outside\n");
    }
    let mut names: Vec<_> = fs::read_dir(&outside.0)
        .expect("list")
        .chain(fs::read_dir(outside.0.join("dir")).expect("list"))
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["dir", "file.txt", "file.txt"],
        "nothing made outside"
    );
    let _ = writeln!(
        io::stderr(),
        "{test}: {} saved, {} asked",
        counted.saved,
        counted.asked
    );
}

/// Checks `id`'s file, running the check on another thread.
fn check(buffers: &mut Buffers, id: BufferId) -> CheckReport {
    let job = buffers.check(id).expect("a check starts");
    let done = thread::spawn(move || job.run()).join().expect("the worker");
    buffers.finish_check(done)
}

/// Reloads `id` from its file, running the read on another thread.
fn reload(buffers: &mut Buffers, id: BufferId) -> CheckReport {
    let job = buffers.reload(id).expect("a reload starts");
    let done = thread::spawn(move || job.run()).join().expect("the worker");
    buffers.finish_check(done)
}

/// Undoes the buffer's last step.
fn undo(buffers: &mut Buffers, id: BufferId) {
    let (text, history) = buffers.get_mut(id).expect("open").edit().expect("editable");
    history.undo(text).expect("undo").expect("a step to undo");
}

fn text_of(buffers: &Buffers, id: BufferId) -> String {
    buffers.get(id).expect("open").text().to_string()
}

#[test]
fn a_clean_buffer_reloads_a_change_on_disk_as_one_undo_step() {
    let scratch = Scratch::new("reload-clean");
    let path = scratch.file("list.txt", b"one\ntwo\nthree\n");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    fs::write(&path, b"one\n2\nthree\n").expect("another program writes");

    let report = check(&mut buffers, id);
    let CheckReport::Reloaded {
        id: reloaded,
        version,
        changes,
    } = report
    else {
        panic!("reloaded: {report:?}");
    };
    assert_eq!((reloaded, version.get()), (id, 1));
    let [change] = changes.as_slice() else {
        panic!("one change set: {changes:?}");
    };
    let replaced: Vec<(usize, usize)> = change
        .changes()
        .map(|one| (one.old.start, one.old.end))
        .collect();
    assert_eq!(replaced, [(4, 7)], "only the span that changed");
    let buffer = buffers.get(id).expect("open");
    assert_eq!(buffer.text().to_string(), "one\n2\nthree\n");
    assert_eq!(buffer.version(), version);
    assert!(
        !buffer.is_modified(),
        "the reloaded text is the one on disk"
    );
    assert_eq!(buffer.disk(), &Disk::Same);
    assert_eq!(buffer.file_len(), 12);

    undo(&mut buffers, id);
    assert_eq!(text_of(&buffers, id), "one\ntwo\nthree\n");
    assert!(buffers.get(id).expect("open").is_modified());
    // The file still holds what the buffer last reloaded: the undone
    // reload is an unsaved change, not a change on disk.
    assert!(matches!(check(&mut buffers, id), CheckReport::Same { .. }));
    assert_eq!(buffers.get(id).expect("open").disk(), &Disk::Same);
}

#[test]
fn a_buffers_own_save_and_an_unchanged_file_are_no_change() {
    let scratch = Scratch::new("own-save");
    let path = scratch.file("a.txt", b"a");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    assert!(matches!(check(&mut buffers, id), CheckReport::Same { id: same } if same == id));
    append(&mut buffers, id, "b");
    let mode = atomic(&mut buffers, id, &path);
    assert!(matches!(
        save(&mut buffers, id, mode),
        SaveReport::Saved { .. }
    ));
    assert!(matches!(check(&mut buffers, id), CheckReport::Same { .. }));
    // Written again with the same bytes: no change either.
    fs::write(&path, b"ab").expect("write");
    assert!(matches!(check(&mut buffers, id), CheckReport::Same { .. }));
    assert_eq!(buffers.get(id).expect("open").version().get(), 1);
}

#[test]
fn a_change_of_format_alone_reloads_with_no_change_to_the_text() {
    let scratch = Scratch::new("format");
    let path = scratch.file("a.txt", b"same");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    fs::write(&path, b"\xef\xbb\xbfsame").expect("a BOM added");
    let report = check(&mut buffers, id);
    let CheckReport::Reloaded { changes, .. } = report else {
        panic!("reloaded: {report:?}");
    };
    assert!(changes.is_empty(), "{changes:?}");
    let buffer = buffers.get(id).expect("open");
    assert!(buffer.format().is_some_and(|format| format.bom));
    assert_eq!(buffer.text().to_string(), "same");
    assert!(!buffer.is_modified());
}

#[test]
fn a_modified_buffers_save_waits_for_the_answer_to_the_change_on_disk() {
    let scratch = Scratch::new("conflict");
    let path = scratch.file("a.txt", b"base\n");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, "mine\n");
    fs::write(&path, b"base\ntheirs\n").expect("another program writes");

    let report = check(&mut buffers, id);
    assert!(matches!(report, CheckReport::Changed { id: changed } if changed == id));
    let buffer = buffers.get(id).expect("open");
    assert_eq!(
        buffer.text().to_string(),
        "base\nmine\n",
        "the changes are kept"
    );
    assert!(buffer.is_modified());
    let Disk::Changed(first) = buffer.disk().clone() else {
        panic!("marked: {:?}", buffer.disk());
    };
    assert_eq!(first.buffer(), id);
    let refused = buffers.save(id, SaveMode::Check).map(|_| ());
    assert!(
        matches!(&refused, Err(WorkspaceError::ChangedOnDisk { path: p }) if *p == canonical(&path)),
        "{refused:?}"
    );

    // The same change seen again keeps its answer; another one does not.
    assert!(matches!(
        check(&mut buffers, id),
        CheckReport::Changed { .. }
    ));
    assert_eq!(buffers.get(id).expect("open").disk(), &Disk::Changed(first));
    fs::write(&path, b"base\ntheirs, later\n").expect("written again");
    assert!(matches!(
        check(&mut buffers, id),
        CheckReport::Changed { .. }
    ));
    let Disk::Changed(second) = buffers.get(id).expect("open").disk().clone() else {
        panic!("still marked");
    };
    assert_ne!(second, first);
    let refused = buffers.save(id, first.overwrite()).map(|_| ());
    assert!(
        matches!(refused, Err(WorkspaceError::ChangedOnDisk { .. })),
        "an answer to an earlier change: {refused:?}"
    );

    // Overwriting saves over their text, as a checked save.
    let job = buffers.save(id, second.overwrite()).expect("overwrite");
    assert_eq!(job.mode(), SaveMode::Check);
    let done = thread::spawn(move || job.run()).join().expect("the worker");
    let report = buffers.finish_save(done);
    if checks_here(&path) {
        assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
        assert_eq!(fs::read(&path).expect("read"), b"base\nmine\n");
    } else {
        asks(report);
    }
    assert_eq!(buffers.get(id).expect("open").disk(), &Disk::Same);
    // Used once: with no change marked, it is no answer.
    let job = buffers
        .save(id, second.overwrite())
        .expect("a checked save");
    assert_eq!(job.mode(), SaveMode::Check);
}

#[test]
fn an_answer_to_another_buffers_change_is_refused() {
    let scratch = Scratch::new("conflict-other");
    let a = scratch.file("a.txt", b"a");
    let b = scratch.file("b.txt", b"b");
    let mut buffers = Buffers::new();
    let x = open(&mut buffers, &a).expect("a");
    let y = open(&mut buffers, &b).expect("b");
    append(&mut buffers, x, "!");
    fs::write(&a, b"A").expect("write");
    assert!(matches!(
        check(&mut buffers, x),
        CheckReport::Changed { .. }
    ));
    let Disk::Changed(change) = buffers.get(x).expect("open").disk().clone() else {
        panic!("marked");
    };
    let refused = buffers.save(y, change.overwrite()).map(|_| ());
    assert!(
        matches!(refused, Err(WorkspaceError::AnswerToAnotherBuffer { asked, .. }) if asked == x),
        "{refused:?}"
    );
}

#[test]
fn reloading_drops_the_unsaved_changes_as_one_undo_step() {
    let scratch = Scratch::new("reload-modified");
    let path = scratch.file("a.txt", b"base\n");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, "mine\n");
    fs::write(&path, b"theirs\n").expect("another program writes");
    assert!(matches!(
        check(&mut buffers, id),
        CheckReport::Changed { .. }
    ));

    let report = reload(&mut buffers, id);
    assert!(
        matches!(report, CheckReport::Reloaded { version, .. } if version.get() == 2),
        "{report:?}"
    );
    let buffer = buffers.get(id).expect("open");
    assert_eq!(buffer.text().to_string(), "theirs\n");
    assert!(!buffer.is_modified());
    assert_eq!(buffer.disk(), &Disk::Same);
    undo(&mut buffers, id);
    assert_eq!(
        text_of(&buffers, id),
        "base\nmine\n",
        "undo brings them back"
    );
}

#[test]
fn a_deleted_file_is_marked_and_a_save_makes_it_again() {
    let scratch = Scratch::new("marked-deleted");
    let path = scratch.file("a.txt", b"kept\n");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    fs::remove_file(&path).expect("delete");
    let report = check(&mut buffers, id);
    assert!(
        matches!(report, CheckReport::Deleted { id: gone } if gone == id),
        "{report:?}"
    );
    let buffer = buffers.get(id).expect("open");
    assert_eq!(buffer.disk(), &Disk::Deleted);
    assert_eq!(buffer.text().to_string(), "kept\n");

    // Back with the same text: as it was.
    fs::write(&path, b"kept\n").expect("back");
    assert!(matches!(check(&mut buffers, id), CheckReport::Same { .. }));
    assert_eq!(buffers.get(id).expect("open").disk(), &Disk::Same);

    fs::remove_file(&path).expect("delete again");
    assert!(matches!(
        check(&mut buffers, id),
        CheckReport::Deleted { .. }
    ));
    let report = save(&mut buffers, id, SaveMode::Check);
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("made again"), b"kept\n");
    assert_eq!(buffers.get(id).expect("open").disk(), &Disk::Same);
}

#[test]
fn a_check_and_a_save_of_one_buffer_never_overlap() {
    let scratch = Scratch::new("stale-check");
    let path = scratch.file("a.txt", b"a");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    // A newer check makes an older one stale.
    let first = buffers.check(id).expect("a check").run();
    let second = buffers.check(id).expect("another").run();
    assert!(matches!(buffers.finish_check(first), CheckReport::Stale));
    assert!(matches!(
        buffers.finish_check(second),
        CheckReport::Same { .. }
    ));

    // A save waits for a check.
    append(&mut buffers, id, "!");
    let checking = buffers.check(id).expect("a check");
    let refused = buffers.save(id, SaveMode::Check).map(|_| ());
    assert!(
        matches!(refused, Err(WorkspaceError::CheckInFlight { .. })),
        "{refused:?}"
    );
    assert!(matches!(
        buffers.finish_check(checking.run()),
        CheckReport::Same { .. }
    ));

    // A check waits for a save.
    let mode = atomic(&mut buffers, id, &path);
    let saving = buffers.save(id, mode).expect("a save");
    let refused = buffers.check(id).map(|_| ());
    assert!(
        matches!(refused, Err(WorkspaceError::SaveInFlight { .. })),
        "{refused:?}"
    );
    let refused = buffers.reload(id).map(|_| ());
    assert!(
        matches!(refused, Err(WorkspaceError::SaveInFlight { .. })),
        "{refused:?}"
    );
    let report = buffers.finish_save(saving.run());
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert!(matches!(check(&mut buffers, id), CheckReport::Same { .. }));

    // A check of a buffer closed meanwhile is dropped.
    let checking = buffers.check(id).expect("a check");
    buffers.close(id);
    assert!(matches!(
        buffers.finish_check(checking.run()),
        CheckReport::Stale
    ));
    let refused = buffers.check(id).map(|_| ());
    assert!(matches!(refused, Err(WorkspaceError::NoBuffer { id: none }) if none == id));
}

#[test]
fn a_buffer_edited_while_its_check_ran_is_marked_or_checked_again() {
    let scratch = Scratch::new("edited-meanwhile");
    let path = scratch.file("a.txt", b"a");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    fs::write(&path, b"b").expect("write");

    // Edited and undone: no unsaved changes, but the change was made for
    // the text before.
    let job = buffers.check(id).expect("a check");
    append(&mut buffers, id, "!");
    undo(&mut buffers, id);
    assert!(!buffers.get(id).expect("open").is_modified());
    let report = buffers.finish_check(job.run());
    assert!(
        matches!(report, CheckReport::Outdated { id: again } if again == id),
        "{report:?}"
    );
    assert_eq!(text_of(&buffers, id), "a");
    assert!(matches!(
        check(&mut buffers, id),
        CheckReport::Reloaded { .. }
    ));
    assert_eq!(text_of(&buffers, id), "b");

    // Edited: unsaved changes now, so it is marked.
    fs::write(&path, b"c").expect("write");
    let job = buffers.check(id).expect("a check");
    append(&mut buffers, id, "!");
    let report = buffers.finish_check(job.run());
    assert!(matches!(report, CheckReport::Changed { .. }), "{report:?}");
    assert_eq!(text_of(&buffers, id), "b!");
}

#[test]
fn a_folders_file_is_checked_beneath_its_root() {
    let test = "a_folders_file_is_checked_beneath_its_root";
    let scratch = Scratch::new("check-beneath");
    let path = scratch.file("a.txt", b"inside");
    let outside = Scratch::new("check-beneath-outside");
    let secret = outside.file("secret.txt", b"outside");
    if !holds_roots(test, &scratch.0) {
        return;
    }
    let folder = Folder::open(&scratch.0).expect("open the folder");
    let mut buffers = Buffers::new();
    let id = open_in(&mut buffers, &folder, &path).expect("open");
    fs::remove_file(&path).expect("remove");
    if !linked(test, &secret, &path) {
        return;
    }
    let report = check(&mut buffers, id);
    assert!(
        matches!(
            &report,
            CheckReport::Failed {
                error: WorkspaceError::NotRegularFile { .. },
                ..
            }
        ),
        "{report:?}"
    );
    assert_eq!(
        text_of(&buffers, id),
        "inside",
        "nothing from outside is read"
    );
    assert_eq!(buffers.get(id).expect("open").disk(), &Disk::Same);
    fs::remove_file(&path).expect("remove the link");
    fs::write(&path, b"inside, changed").expect("write");
    assert!(matches!(
        check(&mut buffers, id),
        CheckReport::Reloaded { .. }
    ));
    assert_eq!(text_of(&buffers, id), "inside, changed");
}

#[test]
fn a_checks_debug_output_never_shows_the_text() {
    let scratch = Scratch::new("check-debug");
    let path = scratch.file("notes.txt", b"words kept out of the output");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    fs::write(&path, b"other words kept out too").expect("write");
    let job = buffers.check(id).expect("a check");
    let shown_job = format!("{job:?}");
    let done = job.run();
    let shown_done = format!("{done:?}");
    let report = buffers.finish_check(done);
    for shown in [shown_job, shown_done, format!("{report:?}")] {
        assert!(!shown.contains("words kept"), "{shown}");
    }
}

#[test]
fn a_save_waits_for_a_check_so_no_answer_writes_over_a_change_on_disk() {
    let scratch = Scratch::new("save-during-check");
    let path = scratch.file("a.txt", b"base\n");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, "mine\n");
    // A second name, so that a checked save asks on every system.
    fs::hard_link(&path, scratch.0.join("second.txt")).expect("a second name");
    fs::write(&path, b"base\ntheirs\n").expect("another program writes");

    // A save while the check runs waits for it: started, it would ask
    // about the second name, and its answer would write over theirs.
    let checking = buffers.check(id).expect("a check");
    let refused = buffers.save(id, SaveMode::Check).map(|_| ());
    assert!(
        matches!(&refused, Err(WorkspaceError::CheckInFlight { path: p }) if *p == canonical(&path)),
        "{refused:?}"
    );
    let refused = buffers.reload(id).map(|_| ());
    assert!(
        matches!(refused, Ok(())),
        "a reload replaces the check: {refused:?}"
    );
    let report = buffers.finish_check(checking.run());
    assert!(matches!(report, CheckReport::Stale), "{report:?}");
    let report = check(&mut buffers, id);
    assert!(matches!(report, CheckReport::Changed { .. }), "{report:?}");

    // Then no answer to the save's question writes over their text.
    let refused = buffers.save(id, SaveMode::Check).map(|_| ());
    assert!(
        matches!(refused, Err(WorkspaceError::ChangedOnDisk { .. })),
        "{refused:?}"
    );
    assert_eq!(fs::read(&path).expect("read"), b"base\ntheirs\n");
}

#[test]
fn an_answer_to_a_save_question_is_refused_once_the_file_changes_on_disk() {
    let scratch = Scratch::new("question-then-change");
    let path = scratch.file("a.txt", b"base\n");
    let mut buffers = Buffers::new();
    let id = open(&mut buffers, &path).expect("open");
    append(&mut buffers, id, "mine\n");
    fs::hard_link(&path, scratch.0.join("second.txt")).expect("a second name");
    let question = asks(save(&mut buffers, id, SaveMode::Check));
    fs::write(&path, b"base\ntheirs\n").expect("written while the question waits");
    assert!(matches!(
        check(&mut buffers, id),
        CheckReport::Changed { .. }
    ));
    for answer in [question.write_in_place(), question.save_as_new_file()] {
        let refused = buffers.save(id, answer).map(|_| ());
        assert!(
            matches!(refused, Err(WorkspaceError::ChangedOnDisk { .. })),
            "{refused:?}"
        );
    }
    assert_eq!(fs::read(&path).expect("read"), b"base\ntheirs\n");
}
