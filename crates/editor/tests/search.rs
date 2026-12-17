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

//! The Search view and the file finder, headless (M4.4, ADR-0085,
//! ADR-0096): a search 300 ms after the last change to the query, or at
//! once on Enter or a toggle; each file's matches shown as a worker hands
//! them on, an older search's and an older buffer version's dropped; files
//! collapsed and expanded; a match opened and selected; and the finder
//! over the window, listing the folder's files before a query and ranking
//! each query on a worker, an older ranking dropped.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use cargobay_core::geom::{Point, Rect, Size};
use cargobay_core::input::{InputEvent, Key, Modifiers, MouseButton};
use cargobay_editor::shell::parts::Label;
use cargobay_editor::shell::{Area, Flow, Panels, View};
use cargobay_editor::workbench::{
    FILES_UNREAD, INVALID_PATTERN, NO_FILES, NO_FOLDER_FILES, NO_RESULTS, READING_FILES,
    REVEAL_LINES, Request, SEARCH_DELAY, SEARCH_FAILED, SEARCHING, Workbench,
};
use cargobay_text::{Cursor, Selection};
use cargobay_ui::a11y::{AccessNode, Role};
use cargobay_ui::metrics::FixedMetrics;
use cargobay_ui::widgets::{Chip, Collection, Palette, Row, TextInput};
use cargobay_ui::{NodeId, Tree};
use cargobay_workspace::buffers::{BufferId, Buffers};
use cargobay_workspace::files::{IndexJob, RankJob, ReadDirJob};
use cargobay_workspace::folder::Folder;
use cargobay_workspace::search::{FileResults, SearchDone, SearchJob};

/// The window the frames are laid out in.
const SIZE: Size = Size::new(1280.0, 800.0);

/// The metrics the frames are laid out with.
const METRICS: FixedMetrics = FixedMetrics::DEFAULT;

/// A scratch folder of its own, by its canonical path, holding the folder
/// the workbench opens, `project`; removed when dropped unless a test
/// failed.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cargobay-search-view-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        // A folder left by an earlier run with the same process id.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("project")).expect("make a scratch folder");
        Self(cargobay_core::path::canonicalize(&dir).expect("canonicalize the scratch folder"))
    }

    /// The folder the workbench opens.
    fn project(&self) -> PathBuf {
        self.0.join("project")
    }

    /// Writes `bytes` at `path` in the project, making its folders.
    fn file(&self, path: &str, bytes: &[u8]) -> PathBuf {
        let path = self.project().join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("make the folders");
        fs::write(&path, bytes).expect("write the file");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !thread::panicking() {
            // Best effort: a folder left behind is only clutter.
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// A project of three files with matches for `cat`, a binary one, an
/// ignored one, and a `.git`.
fn project(scratch: &Scratch) {
    scratch.file(".gitignore", b"*.log\n");
    scratch.file("a.txt", b"cat\nnone\n  a cat and a cat\n");
    scratch.file("src/b.rs", b"// the cat\n");
    scratch.file("src/c.rs", b"fn main() {}\n");
    scratch.file("image.bin", b"cat\0cat");
    scratch.file("build.log", b"cat\n");
    scratch.file(".git/HEAD", b"cat\n");
}

/// A workbench in a tree, with the owner's buffers, at a time that moves
/// only when a test moves it.
struct Bench {
    tree: Tree,
    workbench: Workbench,
    buffers: Buffers,
    now: Instant,
    scratch: Scratch,
}

/// A workbench with both panels, laid out, and the project written.
fn bench() -> Bench {
    let mut tree = Tree::new();
    let workbench = Workbench::new(&mut tree, Panels::default()).expect("the workbench builds");
    let scratch = Scratch::new();
    project(&scratch);
    let mut bench = Bench {
        tree,
        workbench,
        buffers: Buffers::new(),
        now: Instant::now(),
        scratch,
    };
    bench.frame();
    bench
}

/// Checks that `requests` asks for nothing.
fn nothing(requests: Vec<Request>) {
    assert!(requests.is_empty(), "{requests:?}");
}

/// The files `requests` asks to open: every one of them asks to open one.
fn opened(requests: Vec<Request>) -> Vec<PathBuf> {
    requests
        .into_iter()
        .map(|request| match request {
            Request::Open(path) => path,
            other => panic!("not an open: {other:?}"),
        })
        .collect()
}

fn center(rect: Rect) -> Point {
    Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

/// Runs `job` on a worker, as an owner does: what it handed on, in order,
/// and what it did.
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

impl Bench {
    /// Lays the tree out, as the main loop does after each event.
    fn frame(&mut self) {
        let _ = self.tree.frame(SIZE, &METRICS);
    }

    /// Gives `event` to the workbench, then lays out, and returns what it
    /// asks for.
    fn send(&mut self, event: &InputEvent) -> Vec<Request> {
        let reply = self
            .workbench
            .handle(&mut self.tree, &mut self.buffers, event, self.now, &METRICS)
            .expect("handled");
        assert_eq!(reply.flow, Flow::Continue);
        self.frame();
        reply.requests
    }

    /// Presses `key` with `modifiers` and lets it go.
    fn key(&mut self, key: Key, modifiers: Modifiers) -> Vec<Request> {
        let mut requests = self.send(&InputEvent::KeyDown {
            key,
            modifiers,
            repeat: false,
        });
        requests.extend(self.send(&InputEvent::KeyUp { key, modifiers }));
        requests
    }

    fn plain(&mut self, key: Key) -> Vec<Request> {
        self.key(key, Modifiers::NONE)
    }

    fn typed(&mut self, text: &str) -> Vec<Request> {
        self.send(&InputEvent::Text(text.to_string()))
    }

    /// Ctrl+Shift+F: Search: Find in Files.
    fn find_in_files(&mut self) -> Vec<Request> {
        self.key(Key::F, Modifiers::CTRL.union(Modifiers::SHIFT))
    }

    /// Ctrl+P: File: Go to File.
    fn go_to_file(&mut self) -> Vec<Request> {
        self.key(Key::P, Modifiers::CTRL)
    }

    /// Moves to `at`, presses and lets go of the primary button there.
    fn click(&mut self, at: Point) -> Vec<Request> {
        let mut requests = Vec::new();
        for position in [Point::new(at.x, at.y + 40.0), at] {
            requests.extend(self.send(&InputEvent::MouseMove {
                position,
                modifiers: Modifiers::NONE,
            }));
        }
        let (button, position, modifiers) = (MouseButton::Left, at, Modifiers::NONE);
        requests.extend(self.send(&InputEvent::MouseDown {
            button,
            position,
            modifiers,
        }));
        requests.extend(self.send(&InputEvent::MouseUp {
            button,
            position,
            modifiers,
        }));
        requests
    }

    /// Clicks the middle of the node of `role` named `name`.
    fn press(&mut self, role: Role, name: &str) -> Vec<Request> {
        let at = center(self.node(role, name).bounds);
        self.click(at)
    }

    /// Opens the project in the explorer, and reads its top folder.
    fn open_folder(&mut self) {
        let folder = Folder::open(self.scratch.project()).expect("open the project");
        let job = self
            .workbench
            .open_folder(&mut self.tree, folder)
            .expect("opens")
            .expect("a read of the top folder");
        self.read(job);
    }

    /// Runs `job` on a worker and gives the workbench what it found.
    fn read(&mut self, job: ReadDirJob) {
        let done = thread::spawn(move || job.run()).join().expect("the worker");
        assert!(
            self.workbench
                .finish_read(&mut self.tree, done)
                .expect("shown")
        );
        self.frame();
    }

    /// Loads the file at `path` into a buffer on a worker.
    fn load(&mut self, path: &Path) -> BufferId {
        let job = self.buffers.open(path);
        let done = thread::spawn(move || job.run()).join().expect("the worker");
        self.buffers.finish_load(done).expect("loads").id
    }

    /// Loads the file at `path` and opens it in the active group, as an
    /// owner does with [`Request::Open`].
    fn open(&mut self, path: &Path) -> BufferId {
        let id = self.load(path);
        assert!(
            self.workbench
                .open(&mut self.tree, &self.buffers, id)
                .expect("opens")
        );
        self.frame();
        id
    }

    /// The Search view's search, if one is due now.
    fn start(&mut self) -> Option<SearchJob> {
        let request = self
            .workbench
            .start_search(&mut self.tree, &self.buffers, self.now)
            .expect("starts");
        self.frame();
        request.map(|request| match request {
            Request::Search(job) => job,
            other => panic!("not a search: {other:?}"),
        })
    }

    /// Gives the workbench each file's results, in order, and lays out;
    /// returns whether each was shown.
    fn show(&mut self, found: Vec<FileResults>) -> Vec<bool> {
        let shown = found
            .into_iter()
            .map(|results| {
                self.workbench
                    .search_found(&mut self.tree, &self.buffers, results)
                    .expect("shown")
            })
            .collect();
        self.frame();
        shown
    }

    /// Gives the workbench what a search did, and lays out.
    fn finish(&mut self, done: &SearchDone) -> bool {
        let used = self
            .workbench
            .finish_search(&mut self.tree, done)
            .expect("shown");
        self.frame();
        used
    }

    /// Runs the search due now to its end, as an owner does.
    fn search(&mut self) {
        let job = self.start().expect("a search is due");
        let (found, done) = run(job);
        assert!(self.show(found).into_iter().all(|shown| shown));
        assert!(self.finish(&done));
    }

    /// Types `text` in the Search view's field, one character at a time.
    fn query(&mut self, text: &str) {
        for c in text.chars() {
            nothing(self.typed(&c.to_string()));
        }
    }

    /// The accessibility tree's nodes.
    fn access(&self) -> Vec<AccessNode> {
        self.tree.accessibility().nodes().to_vec()
    }

    /// Whether a node of `role` named `name` shows.
    fn shows(&self, role: Role, name: &str) -> bool {
        self.access()
            .iter()
            .any(|node| node.role == role && node.name == name)
    }

    /// The node of `role` named `name`.
    fn node(&self, role: Role, name: &str) -> AccessNode {
        self.access()
            .into_iter()
            .find(|node| node.role == role && node.name == name)
            .unwrap_or_else(|| panic!("no {role:?} named {name:?}"))
    }

    /// What the status named `name` says, if it shows.
    fn status_of(&self, name: &str) -> Option<String> {
        self.access()
            .into_iter()
            .find(|node| node.role == Role::Status && node.name == name)
            .map(|node| node.value.unwrap_or_default())
    }

    /// What the Search view's status says, if it shows.
    fn status(&self) -> Option<String> {
        self.status_of("Search status")
    }

    /// What the Search view's notes say, if they show.
    fn notes(&self) -> Option<String> {
        self.status_of("Search notes")
    }

    /// The rows of the collection at `node`: each one's label and depth.
    fn rows_of(&self, node: NodeId) -> Vec<(String, u16)> {
        self.tree
            .widget::<Collection>(node)
            .expect("a collection")
            .model_as::<Vec<Row>>()
            .expect("rows")
            .iter()
            .map(|row| (row.label().to_string(), row.level()))
            .collect()
    }

    /// The Search view's rows.
    fn results(&self) -> Vec<(String, u16)> {
        self.rows_of(self.workbench.search_panel().results)
    }

    /// The text that each row of the collection at `node` says the search
    /// matched.
    fn matched_of(&self, node: NodeId) -> Vec<Vec<String>> {
        self.tree
            .widget::<Collection>(node)
            .expect("a collection")
            .model_as::<Vec<Row>>()
            .expect("rows")
            .iter()
            .map(|row| {
                row.matched_ranges()
                    .iter()
                    .map(|range| row.label()[range.clone()].to_string())
                    .collect()
            })
            .collect()
    }

    /// The Search view's selected row.
    fn selected(&self) -> Option<usize> {
        self.tree
            .widget::<Collection>(self.workbench.search_panel().results)
            .and_then(Collection::selected)
    }

    /// Whether `node` is `ancestor` or inside it.
    fn within(&self, node: NodeId, ancestor: NodeId) -> bool {
        let mut at = Some(node);
        while let Some(id) = at {
            if id == ancestor {
                return true;
            }
            at = self.tree.parent(id);
        }
        false
    }

    /// Clicks the Search view's row `row`, of those on screen.
    fn click_row(&mut self, row: usize) -> Vec<Request> {
        let results = self.workbench.search_panel().results;
        let item = self
            .access()
            .into_iter()
            .filter(|node| node.role == Role::TreeItem && self.within(node.id, results))
            .nth(row)
            .unwrap_or_else(|| panic!("no row {row}"));
        self.click(center(item.bounds))
    }

    /// The Search view's field's text.
    fn field(&self) -> String {
        self.tree
            .widget::<TextInput>(self.workbench.search_panel().field)
            .expect("a field")
            .text()
            .to_string()
    }

    /// Whether the node with focus is the Search view's field.
    fn field_focused(&self) -> bool {
        self.tree.focused() == Some(self.workbench.search_panel().field)
    }

    /// The finder's rows, while it is open.
    fn finder_rows(&self) -> Vec<String> {
        let palette = self.workbench.finder().expect("open");
        let list = Palette::list(&self.tree, palette).expect("a list");
        self.rows_of(list)
            .into_iter()
            .map(|(label, _)| label)
            .collect()
    }

    /// What the finder's empty line says, while it is open and shows it.
    fn finder_empty(&self) -> Option<String> {
        let palette = self.workbench.finder().expect("open");
        self.access()
            .into_iter()
            .find(|node| node.role == Role::Status && self.within(node.id, palette))
            .map(|node| node.name)
    }

    /// Splits the finder's requests into its read and its ranking.
    fn finder_jobs(requests: Vec<Request>) -> (Option<IndexJob>, Option<RankJob>) {
        let (mut index, mut rank) = (None, None);
        for request in requests {
            match request {
                Request::Index(job) => {
                    assert!(index.replace(job).is_none(), "one read");
                }
                Request::Rank(job) => {
                    assert!(rank.replace(job).is_none(), "one ranking");
                }
                other => panic!("not the finder's: {other:?}"),
            }
        }
        (index, rank)
    }

    /// Runs `job` on a worker and gives the workbench the files it read;
    /// returns the ranking it asks for.
    fn index(&mut self, job: IndexJob) -> Option<RankJob> {
        let done = thread::spawn(move || job.run()).join().expect("the worker");
        let request = self
            .workbench
            .finish_index(&mut self.tree, done)
            .expect("kept");
        self.frame();
        request.map(|request| match request {
            Request::Rank(job) => job,
            other => panic!("not a ranking: {other:?}"),
        })
    }

    /// Runs `job` on a worker and gives the workbench what it ranked;
    /// returns whether it was shown.
    fn rank(&mut self, job: RankJob) -> bool {
        let done = thread::spawn(move || job.run()).join().expect("the worker");
        let shown = self
            .workbench
            .finish_rank(&mut self.tree, done)
            .expect("shown");
        self.frame();
        shown
    }

    /// Opens the finder and runs its read and ranking.
    fn open_finder(&mut self) {
        let (index, rank) = Self::finder_jobs(self.go_to_file());
        assert!(rank.is_none(), "no index yet");
        let rank = self.index(index.expect("a read")).expect("a ranking");
        assert!(self.rank(rank));
    }

    /// The text of the editor group `group` shows, and its selection.
    fn editor(&self, group: usize) -> (String, Selection) {
        let editor = self.workbench.shown(group).expect("an editor");
        let view = editor.view();
        (
            view.text(&self.tree).expect("its text").to_string(),
            view.selection(&self.tree).expect("a selection").clone(),
        )
    }
}

#[test]
fn ctrl_shift_f_shows_the_search_view_its_field_focused_and_the_word_at_the_caret_searched() {
    let mut b = bench();
    b.open_folder();
    b.open(&b.scratch.project().join("a.txt"));
    assert_eq!(b.workbench.shell().view(), View::Explorer);
    nothing(b.find_in_files());
    assert_eq!(b.workbench.shell().view(), View::Search);
    assert!(b.field_focused());
    assert_eq!(b.field(), "cat", "the word at the caret");
    // Due now: the main loop asks at once.
    assert_eq!(b.workbench.next_deadline(), Some(b.now));
    assert!(b.start().is_some());
    assert!(b.start().is_none(), "asked once");
    assert_eq!(b.status().as_deref(), Some(SEARCHING));
    // Typing replaces the query, as its text is selected.
    b.typed("x");
    assert_eq!(b.field(), "x");
}

#[test]
fn a_change_to_the_query_searches_300_ms_after_the_last_one() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    assert!(b.field_focused());
    assert_eq!(b.workbench.next_deadline(), None, "an empty query");
    b.query("ca");
    assert_eq!(b.workbench.next_deadline(), Some(b.now + SEARCH_DELAY));
    let start = b.now;
    b.now = start + SEARCH_DELAY - Duration::from_millis(1);
    assert!(b.start().is_none(), "not yet");
    b.query("t");
    let last = b.now;
    assert_eq!(b.workbench.next_deadline(), Some(last + SEARCH_DELAY));
    b.now = start + SEARCH_DELAY;
    assert!(b.start().is_none(), "the last change put it off");
    b.now = last + SEARCH_DELAY - Duration::from_millis(1);
    assert!(b.start().is_none(), "not yet");
    b.now = last + SEARCH_DELAY;
    let (found, done) = run(b.start().expect("due"));
    assert_eq!(b.workbench.next_deadline(), None);
    let paths: Vec<PathBuf> = found.iter().map(|f| f.path().to_path_buf()).collect();
    // The explorer's order, folders first; the binary, ignored and `.git`
    // files left out.
    assert_eq!(
        paths,
        [Path::new("src").join("b.rs"), PathBuf::from("a.txt")]
    );
    assert_eq!(b.show(found), [true, true]);
    assert!(b.finish(&done));
}

#[test]
fn enter_and_each_toggle_search_at_once() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("CAT");
    b.plain(Key::Enter);
    assert_eq!(b.workbench.next_deadline(), Some(b.now));
    b.search();
    assert_eq!(b.status().as_deref(), Some("4 results in 2 files"));
    // Enter again searches again, the query the same.
    b.plain(Key::Enter);
    assert!(b.start().is_some(), "searched again");
    // The match case chip: at once, and nothing matches `CAT`.
    b.press(Role::ToggleButton, "Case");
    assert!(b.node(Role::ToggleButton, "Case").checked == Some(true));
    assert_eq!(b.workbench.next_deadline(), Some(b.now));
    b.search();
    assert_eq!(b.status().as_deref(), Some(NO_RESULTS));
    assert_eq!(b.results(), []);
}

#[test]
fn alt_c_w_and_r_turn_the_search_view_s_toggles_on_and_off_while_focus_is_in_it() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("a cat");
    b.plain(Key::Enter);
    b.search();
    assert_eq!(b.status().as_deref(), Some("2 results in 1 file"));
    b.key(Key::W, Modifiers::ALT);
    let chip = b.workbench.search_panel().whole_word;
    assert!(b.tree.widget::<Chip>(chip).is_some_and(Chip::is_selected));
    assert_eq!(b.workbench.next_deadline(), Some(b.now));
    b.search();
    assert_eq!(b.status().as_deref(), Some("2 results in 1 file"));
    b.key(Key::R, Modifiers::ALT);
    b.key(Key::C, Modifiers::ALT);
    let panel = b.workbench.search_panel();
    for chip in [panel.match_case, panel.whole_word, panel.regex] {
        assert!(b.tree.widget::<Chip>(chip).is_some_and(Chip::is_selected));
    }
    // A pattern `cargobay-regex` refuses: no search, and the status says
    // so.
    b.typed("(");
    b.plain(Key::Enter);
    assert!(b.start().is_none());
    assert_eq!(b.field(), "a cat(");
    assert_eq!(b.status().as_deref(), Some(INVALID_PATTERN));
    assert_eq!(b.results(), []);
    // No find widget opened.
    assert_eq!(b.workbench.find_widget(0), None);
}

#[test]
fn each_file_s_matches_show_as_they_come_and_the_status_counts_them() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("cat");
    b.plain(Key::Enter);
    let (found, done) = run(b.start().expect("due"));
    assert_eq!(b.status().as_deref(), Some(SEARCHING));
    let mut found = found.into_iter();
    assert_eq!(b.show(found.next().into_iter().collect()), [true]);
    assert_eq!(
        b.results(),
        [
            (
                format!("{} (1)", Path::new("src").join("b.rs").display()),
                0
            ),
            ("1: // the cat".to_string(), 1),
        ]
    );
    assert_eq!(b.status().as_deref(), Some("1 result in 1 file\u{2026}"));
    assert_eq!(b.show(found.collect()), [true]);
    assert_eq!(
        b.results(),
        [
            (
                format!("{} (1)", Path::new("src").join("b.rs").display()),
                0
            ),
            ("1: // the cat".to_string(), 1),
            ("a.txt (3)".to_string(), 0),
            ("1: cat".to_string(), 1),
            ("3: a cat and a cat".to_string(), 1),
            ("3: a cat and a cat".to_string(), 1),
        ]
    );
    // Each match row marks its match, the line's leading space left out.
    let matched = b.matched_of(b.workbench.search_panel().results);
    assert_eq!(matched[1], ["cat"]);
    assert_eq!(matched[4], ["cat"]);
    assert_eq!(matched[5], ["cat"]);
    let rows = b
        .tree
        .widget::<Collection>(b.workbench.search_panel().results)
        .expect("a collection")
        .model_as::<Vec<Row>>()
        .expect("rows")
        .clone();
    assert_ne!(rows[4].matched_ranges(), rows[5].matched_ranges());
    assert!(b.finish(&done));
    assert_eq!(b.status().as_deref(), Some("4 results in 2 files"));
    // The binary file it skipped.
    assert_eq!(b.notes().as_deref(), Some("Skipped 1 binary file."));
}

#[test]
fn an_older_search_s_results_are_dropped() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("cat");
    b.plain(Key::Enter);
    // The older search runs to its end before the newer one starts, which
    // would stop it.
    let (found, done) = run(b.start().expect("due"));
    b.query("s");
    b.plain(Key::Enter);
    let newer = b.start().expect("due");
    assert_eq!(b.show(found), [false, false]);
    assert!(!b.finish(&done));
    assert_eq!(b.status().as_deref(), Some(SEARCHING));
    let (found, done) = run(newer);
    assert_eq!(b.show(found), Vec::<bool>::new(), "`cats` matches nothing");
    assert!(b.finish(&done));
    assert_eq!(b.status().as_deref(), Some(NO_RESULTS));
}

#[test]
fn an_open_buffer_is_searched_and_its_results_dropped_once_it_changes() {
    let mut b = bench();
    b.open_folder();
    let a = b.scratch.project().join("a.txt");
    b.open(&a);
    // Unsaved text: the search reads the buffer, not the file.
    b.typed("cat ");
    b.find_in_files();
    b.plain(Key::Enter);
    let job = b.start().expect("due");
    // Back to the editor, which changes the buffer after the search took
    // its text.
    b.key(Key::Digit1, Modifiers::CTRL);
    b.typed("x");
    let (found, done) = run(job);
    let shown: Vec<(PathBuf, usize)> = found
        .iter()
        .map(|f| (f.path().to_path_buf(), f.matches().len()))
        .collect();
    assert_eq!(
        shown,
        [
            (Path::new("src").join("b.rs"), 1),
            (PathBuf::from("a.txt"), 4)
        ],
        "the buffer's four, not the file's three"
    );
    assert_eq!(b.show(found), [true, false], "its version is gone");
    assert!(b.finish(&done));
    assert_eq!(b.status().as_deref(), Some("1 result in 1 file"));
}

#[test]
fn an_empty_query_clears_the_results_and_searches_nothing() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("cat");
    b.plain(Key::Enter);
    b.search();
    assert_eq!(b.results().len(), 6);
    b.plain(Key::Backspace);
    b.plain(Key::Backspace);
    b.plain(Key::Backspace);
    assert_eq!(b.field(), "");
    b.now += SEARCH_DELAY;
    assert!(b.start().is_none());
    assert_eq!(b.results(), []);
    assert_eq!(b.status(), None, "the status hides");
    assert_eq!(b.notes(), None);
}

#[test]
fn a_file_s_matches_collapse_and_expand_its_row_and_the_selection_keep_their_place() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("cat");
    b.plain(Key::Enter);
    b.search();
    // A click on a file's row collapses it, as the explorer's folders do.
    nothing(b.click_row(0));
    assert_eq!(b.selected(), Some(0));
    let b_rs = format!("{} (1)", Path::new("src").join("b.rs").display());
    assert_eq!(
        b.results(),
        [
            (b_rs.clone(), 0),
            ("a.txt (3)".to_string(), 0),
            ("1: cat".to_string(), 1),
            ("3: a cat and a cat".to_string(), 1),
            ("3: a cat and a cat".to_string(), 1),
        ]
    );
    // From the keyboard: Down to `a.txt`, Left collapses it.
    b.plain(Key::Down);
    assert_eq!(b.selected(), Some(1));
    b.plain(Key::Left);
    assert_eq!(
        b.results(),
        [(b_rs.clone(), 0), ("a.txt (3)".to_string(), 0)]
    );
    assert_eq!(b.selected(), Some(1));
    // Right expands it, and the selection stays on its row.
    b.plain(Key::Right);
    assert_eq!(b.results().len(), 5);
    assert_eq!(b.selected(), Some(1));
    // Up to `b.rs`, and Enter expands it: the rows under it move down,
    // the selection with its row.
    b.plain(Key::Up);
    b.plain(Key::Enter);
    assert_eq!(b.results().len(), 6);
    assert_eq!(b.selected(), Some(0));
    assert_eq!(b.results()[1], ("1: // the cat".to_string(), 1));
}

#[test]
fn a_match_opens_its_file_with_the_match_selected_and_its_line_near_the_top() {
    let mut b = bench();
    let mut text = String::new();
    for n in 0..300 {
        if n == 100 {
            text.push_str("the cat\n");
        }
        text.push_str(&format!("line {n}\n"));
    }
    b.scratch.file("long.txt", text.as_bytes());
    b.open_folder();
    b.find_in_files();
    b.query("the cat");
    b.plain(Key::Enter);
    b.search();
    let rows = b.results();
    let row = rows
        .iter()
        .position(|(label, _)| label == "101: the cat")
        .expect("the match");
    let path = b.scratch.project().join("long.txt");
    assert_eq!(opened(b.click_row(row)), std::slice::from_ref(&path));
    b.open(&path);
    let (_, selection) = b.editor(0);
    let start = text.find("the cat").expect("there");
    assert_eq!(
        selection,
        Selection::single(Cursor::new(start, start + "the cat".len()))
    );
    let view = b.workbench.shown(0).expect("an editor").view();
    assert_eq!(
        view.position(&b.tree).expect("a position").line,
        100 - REVEAL_LINES
    );
    // Laid out, the match shows whole: nothing more to scroll.
    assert!(!b.workbench.reveal(&mut b.tree, &METRICS).expect("revealed"));
    assert!(
        !b.workbench.reveal(&mut b.tree, &METRICS).expect("revealed"),
        "once"
    );
}

#[test]
fn a_match_far_along_a_long_line_scrolls_into_view_once_laid_out() {
    let mut b = bench();
    let text = format!("{}cat\n", "x".repeat(2_000));
    b.scratch.file("wide.txt", text.as_bytes());
    b.open_folder();
    b.find_in_files();
    b.query("xcat");
    b.plain(Key::Enter);
    b.search();
    let path = b.scratch.project().join("wide.txt");
    assert_eq!(opened(b.click_row(1)), std::slice::from_ref(&path));
    b.open(&path);
    let view = b.workbench.shown(0).expect("an editor").view();
    assert_eq!(view.position(&b.tree).expect("a position").x, 0.0);
    assert!(b.workbench.reveal(&mut b.tree, &METRICS).expect("revealed"));
    b.frame();
    let view = b.workbench.shown(0).expect("an editor").view();
    assert!(view.position(&b.tree).expect("a position").x > 0.0);
}

#[test]
fn a_match_that_no_longer_fits_its_file_puts_the_caret_at_its_line() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("a cat");
    b.plain(Key::Enter);
    b.search();
    let path = b.scratch.project().join("a.txt");
    assert_eq!(opened(b.click_row(1)), std::slice::from_ref(&path));
    // The file shrank since the search.
    fs::write(&path, "one\ntwo\nthree\n").expect("write");
    b.open(&path);
    let (text, selection) = b.editor(0);
    assert_eq!(text, "one\ntwo\nthree\n");
    assert_eq!(selection, Selection::caret("one\ntwo\n".len()));
}

#[test]
fn a_file_that_opens_meanwhile_leaves_the_match_waiting_for_its_own_file() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("main");
    b.plain(Key::Enter);
    b.search();
    let path = b.scratch.project().join("src").join("c.rs");
    assert_eq!(opened(b.click_row(1)), std::slice::from_ref(&path));
    // Another file loads first, as one opened before may: the match
    // waits on.
    b.open(&b.scratch.project().join("a.txt"));
    assert_eq!(b.editor(0).1, Selection::caret(0));
    b.open(&path);
    let (_, selection) = b.editor(0);
    assert_eq!(selection, Selection::single(Cursor::new(3, 7)), "`main`");
}

#[test]
fn a_file_the_explorer_opens_drops_the_match_waiting_for_its_file() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("main");
    b.plain(Key::Enter);
    b.search();
    let path = b.scratch.project().join("src").join("c.rs");
    assert_eq!(opened(b.click_row(1)), std::slice::from_ref(&path));
    // The user picks the file in the explorer before it loads.
    b.press(Role::Tab, "Explorer");
    for request in b.press(Role::TreeItem, "src") {
        let Request::ReadDir(job) = request else {
            panic!("not a read: {request:?}");
        };
        b.read(job);
    }
    assert_eq!(
        opened(b.press(Role::TreeItem, "c.rs")),
        std::slice::from_ref(&path)
    );
    b.open(&path);
    assert_eq!(
        b.editor(0).1,
        Selection::caret(0),
        "opened as the explorer opens"
    );
}

#[test]
fn a_search_that_panicked_says_it_failed() {
    let mut b = bench();
    b.open_folder();
    b.find_in_files();
    b.query("cat");
    b.plain(Key::Enter);
    let job = b.start().expect("due");
    let id = job.search();
    drop(job);
    b.workbench
        .forget_search(&mut b.tree, id)
        .expect("forgotten");
    b.frame();
    assert_eq!(b.status().as_deref(), Some(SEARCH_FAILED));
    // Another search goes on as usual.
    b.plain(Key::Enter);
    b.search();
    assert_eq!(b.status().as_deref(), Some("4 results in 2 files"));
}

#[test]
fn without_a_folder_the_search_view_says_to_open_one_and_searches_nothing() {
    let mut b = bench();
    nothing(b.find_in_files());
    assert_eq!(b.workbench.shell().view(), View::Search);
    assert!(!b.shows(Role::SearchInput, "Search"));
    assert!(!b.field_focused());
    assert!(b.start().is_none());
    assert_eq!(b.workbench.next_deadline(), None);
    // The view's text, which says to open a folder, shows instead.
    let side = b.workbench.shell().area(Area::SidePanel);
    let text = b
        .tree
        .children(side)
        .expect("children")
        .iter()
        .copied()
        .find(|&node| {
            b.tree
                .widget::<Label>(node)
                .is_some_and(|label| label.text() == "Open a folder to search it.")
        })
        .expect("the view's text");
    assert!(!b.tree.style(text).expect("a node").hidden);
}

#[test]
fn the_palette_runs_find_in_files_and_go_to_file() {
    let mut b = bench();
    b.open_folder();
    b.key(Key::P, Modifiers::CTRL.union(Modifiers::SHIFT));
    for c in "find in files".chars() {
        b.typed(&c.to_string());
    }
    b.plain(Key::Enter);
    assert_eq!(b.workbench.shell().view(), View::Search);
    assert!(b.field_focused());
    b.key(Key::P, Modifiers::CTRL.union(Modifiers::SHIFT));
    for c in "go to file".chars() {
        b.typed(&c.to_string());
    }
    let (index, _) = Bench::finder_jobs(b.plain(Key::Enter));
    assert!(index.is_some());
    assert!(b.workbench.finder().is_some());
}

#[test]
fn ctrl_p_lists_every_file_in_the_explorer_s_order_before_a_query() {
    let mut b = bench();
    b.open_folder();
    let (index, rank) = Bench::finder_jobs(b.go_to_file());
    assert!(rank.is_none(), "no index yet");
    let palette = b.workbench.finder().expect("open");
    assert!(
        b.tree
            .focused()
            .is_some_and(|focused| { Palette::field(&b.tree, palette) == Some(focused) })
    );
    assert_eq!(b.finder_rows(), Vec::<String>::new());
    assert_eq!(b.finder_empty().as_deref(), Some(READING_FILES));
    // Open already: Ctrl+P again asks nothing.
    nothing(b.go_to_file());
    let rank = b.index(index.expect("a read")).expect("a ranking");
    assert_eq!(b.finder_empty().as_deref(), Some(NO_FILES));
    assert!(b.rank(rank));
    let src = |name: &str| Path::new("src").join(name).display().to_string();
    assert_eq!(
        b.finder_rows(),
        [
            src("b.rs"),
            src("c.rs"),
            ".gitignore".to_string(),
            "a.txt".to_string(),
            "image.bin".to_string(),
        ]
    );
}

#[test]
fn each_query_is_ranked_on_a_worker_and_an_older_ranking_is_dropped() {
    let mut b = bench();
    b.open_folder();
    b.open_finder();
    let (_, older) = Bench::finder_jobs(b.typed("b"));
    let (_, newer) = Bench::finder_jobs(b.typed("r"));
    assert!(
        !b.rank(older.expect("a ranking")),
        "a newer query was typed"
    );
    assert!(b.rank(newer.expect("a ranking")));
    assert_eq!(
        b.finder_rows(),
        [Path::new("src").join("b.rs").display().to_string()]
    );
    let palette = b.workbench.finder().expect("open");
    let list = Palette::list(&b.tree, palette).expect("a list");
    assert_eq!(b.matched_of(list)[0].concat(), "br");
    let (_, rank) = Bench::finder_jobs(b.typed("zz"));
    assert!(b.rank(rank.expect("a ranking")));
    assert_eq!(b.finder_rows(), Vec::<String>::new());
    assert_eq!(b.finder_empty().as_deref(), Some(NO_FILES));
}

#[test]
fn enter_opens_the_file_chosen_and_escape_closes_the_finder() {
    let mut b = bench();
    b.open_folder();
    b.open_finder();
    for c in "c.rs".chars() {
        let (_, rank) = Bench::finder_jobs(b.typed(&c.to_string()));
        assert!(b.rank(rank.expect("a ranking")));
    }
    let c_rs = Path::new("src").join("c.rs").display().to_string();
    assert_eq!(b.finder_rows().first(), Some(&c_rs), "best first");
    let palette = b.workbench.finder().expect("open");
    assert_eq!(Palette::selected(&b.tree, palette), Some(0));
    assert_eq!(
        opened(b.plain(Key::Enter)),
        [b.scratch.project().join("src").join("c.rs")]
    );
    assert_eq!(b.workbench.finder(), None);
    // Opened again, the index it read is ranked at once while a new read
    // runs.
    let (index, rank) = Bench::finder_jobs(b.go_to_file());
    assert!(index.is_some() && rank.is_some());
    assert!(b.rank(rank.expect("a ranking")));
    assert_eq!(b.finder_rows().len(), 5);
    nothing(b.plain(Key::Escape));
    assert_eq!(b.workbench.finder(), None);
    // A ranking or a read that comes back after it closed is dropped.
    assert_eq!(b.index(index.expect("a read")).map(|_| ()), None);
}

#[test]
fn without_a_folder_the_finder_says_to_open_one() {
    let mut b = bench();
    nothing(b.go_to_file());
    assert!(b.workbench.finder().is_some());
    assert_eq!(b.finder_empty().as_deref(), Some(NO_FOLDER_FILES));
    nothing(b.plain(Key::Enter));
}

#[test]
fn a_read_of_the_files_that_panicked_says_they_could_not_be_read() {
    let mut b = bench();
    b.open_folder();
    let (index, _) = Bench::finder_jobs(b.go_to_file());
    drop(index);
    b.workbench.forget_index(&mut b.tree).expect("forgotten");
    b.frame();
    assert_eq!(b.finder_empty().as_deref(), Some(FILES_UNREAD));
}

#[test]
fn a_new_query_selects_the_best_match_and_the_same_query_ranked_again_keeps_the_user_s_pick() {
    let mut b = bench();
    b.open_folder();
    b.open_finder();
    nothing(b.plain(Key::Escape));
    // Opened again, the kept index is ranked at once, and the user picks
    // the second file before the new read ends.
    let (index, rank) = Bench::finder_jobs(b.go_to_file());
    assert!(b.rank(rank.expect("a ranking")));
    b.plain(Key::Down);
    let palette = b.workbench.finder().expect("open");
    assert_eq!(Palette::selected(&b.tree, palette), Some(1));
    // The read ends, and the same query is ranked again: the pick stays.
    let rank = b.index(index.expect("a read")).expect("a ranking");
    assert!(b.rank(rank));
    assert_eq!(Palette::selected(&b.tree, palette), Some(1));
    // A new query selects its best match.
    let (_, rank) = Bench::finder_jobs(b.typed("rs"));
    assert!(b.rank(rank.expect("a ranking")));
    assert_eq!(Palette::selected(&b.tree, palette), Some(0));
}
