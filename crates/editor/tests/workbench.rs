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

//! The workbench, headless (M4.13, ADR-0070, ADR-0077, ADR-0078): a
//! folder's entries in the explorer, the ignored ones dimmed, whether the
//! folder is trusted or not; tabs opened, switched and closed; groups
//! split, focused and closed, at most four, their editors following each
//! other's edits; a session's stacked groups, and more than four, restored
//! side by side; the trust prompt refusing and warning in each case
//! ADR-0070 names, and saying that the folders inside are trusted too;
//! each answer to the save question reported to the owner, which saves
//! with it; and find and replace in a file (M4.16, ADR-0088): the widget's
//! keys, buttons and toggles, its searches and replacements run as an
//! owner runs them, on a worker, a result for an older version of the
//! buffer dropped, and Replace All one undo step.

use std::fs;
use std::io::{self, Write as _};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use cargobay_core::geom::{Point, Rect, Size};
use cargobay_core::input::{InputEvent, Key, Modifiers, MouseButton};
use cargobay_editor::edit;
use cargobay_editor::shell::parts::{Label, TitleStrip};
use cargobay_editor::shell::{Area, Flow, NO_FOLDER, Panels, View};
use cargobay_editor::view::ScrollPosition;
use cargobay_editor::workbench::{
    CLOSE_TEXT, CLOSE_TITLE, CloseAnswer, Command, DIALOG_DELAY, EditorSettings, FindWidget,
    INVALID_PATTERN, MAX_GROUPS, NO_WARNINGS, REFUSED_TEXT, Request, SAVE_TEXT, SAVE_TITLE,
    SaveAnswer, TRUST_ACLS, TRUST_LIMITS, TRUST_SERVERS, TRUST_TEXT, TRUST_TITLE, TrustAnswer,
    WARNINGS, Workbench,
};
use cargobay_text::{Cursor, Selection};
use cargobay_ui::a11y::{AccessNode, Role};
use cargobay_ui::metrics::FixedMetrics;
use cargobay_ui::widgets::{
    Chip, Collection, Kicker, MAX_TABS, Palette, Row, TabStrip, TextInput, Toast, ToastKind,
};
use cargobay_ui::{NodeId, Tree};
use cargobay_workspace::buffers::{BufferId, Buffers, ReadOnly, SaveMode, SaveReport};
use cargobay_workspace::files::ReadDirJob;
use cargobay_workspace::folder::Folder;
use cargobay_workspace::session::{Axis, EditorState, Group, Layout, Pane, Scroll, Session, Split};
use cargobay_workspace::trust::{self, Concern, Refusal, TrustStore, Verdict, Warning};

/// The window the frames are laid out in.
const SIZE: Size = Size::new(1280.0, 800.0);

/// The metrics the frames are laid out with.
const METRICS: FixedMetrics = FixedMetrics::DEFAULT;

/// A scratch folder of its own, holding the folder the workbench opens,
/// `project`, and a user data folder, `data`; removed when dropped unless
/// a test failed, so that what it held can be looked at. It is held by its
/// canonical path, so a file in it has the path its buffer is found by
/// ([`Buffers::find`]): the temporary folder can be reached through a link
/// (`/var` on macOS) or by a short name (`RUNNER~1` on Windows).
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cargobay-workbench-{}-{}",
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

    /// The user data folder.
    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    /// Writes `bytes` at `path` in the project, making its folders.
    fn file(&self, path: &str, bytes: &[u8]) -> PathBuf {
        let path = self.project().join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("make the folders");
        fs::write(&path, bytes).expect("write the file");
        path
    }

    /// The project, opened.
    fn folder(&self) -> Folder {
        Folder::open(self.project()).expect("open the project")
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

/// A project with an ignore file, an ignored folder and file, a folder
/// with an ignore file of its own, and a `.git`.
fn project(scratch: &Scratch) {
    scratch.file(".gitignore", b"target/\n*.log\n");
    scratch.file("README.md", b"# Read me\n");
    scratch.file("build.log", b"");
    scratch.file("src/main.rs", b"fn main() {}\n");
    scratch.file("src/.gitignore", b"generated.rs\n");
    scratch.file("src/generated.rs", b"");
    scratch.file("target/debug/app", b"");
    scratch.file(".git/HEAD", b"ref: refs/heads/main\n");
}

/// A workbench in a tree, with the owner's buffers, at a time that does
/// not move.
struct Bench {
    tree: Tree,
    workbench: Workbench,
    buffers: Buffers,
    now: Instant,
    scratch: Scratch,
}

/// A workbench with both panels, laid out.
fn bench() -> Bench {
    let mut tree = Tree::new();
    let workbench = Workbench::new(&mut tree, Panels::default()).expect("the workbench builds");
    let mut bench = Bench {
        tree,
        workbench,
        buffers: Buffers::new(),
        now: Instant::now(),
        scratch: Scratch::new(),
    };
    bench.frame();
    bench
}

fn key_down(key: Key, modifiers: Modifiers) -> InputEvent {
    InputEvent::KeyDown {
        key,
        modifiers,
        repeat: false,
    }
}

fn center(rect: Rect) -> Point {
    Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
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

    /// Presses `key` with `modifiers` and lets it go, as a keyboard does.
    fn key(&mut self, key: Key, modifiers: Modifiers) -> Vec<Request> {
        let mut requests = self.send(&key_down(key, modifiers));
        requests.extend(self.send(&InputEvent::KeyUp { key, modifiers }));
        requests
    }

    fn plain(&mut self, key: Key) -> Vec<Request> {
        self.key(key, Modifiers::NONE)
    }

    fn ctrl(&mut self, key: Key) -> Vec<Request> {
        self.key(key, Modifiers::CTRL)
    }

    fn typed(&mut self, text: &str) -> Vec<Request> {
        self.send(&InputEvent::Text(text.to_string()))
    }

    /// Lets `DIALOG_DELAY` pass, as the main loop does when the
    /// workbench's deadline passes, and lays out (ADR-0079).
    fn wait_out_delay(&mut self) {
        self.now += DIALOG_DELAY;
        self.workbench
            .update(&mut self.tree, self.now)
            .expect("updated");
        self.frame();
    }

    /// Moves to `at`, from far enough away that a dialog opened since the
    /// last move takes the press (ADR-0055), and presses and lets go of
    /// the primary button there.
    fn click(&mut self, at: Point) -> Vec<Request> {
        let mut requests = Vec::new();
        for position in [Point::new(at.x, at.y + 40.0), at] {
            requests.extend(self.send(&InputEvent::MouseMove {
                position,
                modifiers: Modifiers::NONE,
            }));
        }
        for down in [true, false] {
            let (button, position, modifiers) = (MouseButton::Left, at, Modifiers::NONE);
            let event = if down {
                InputEvent::MouseDown {
                    button,
                    position,
                    modifiers,
                }
            } else {
                InputEvent::MouseUp {
                    button,
                    position,
                    modifiers,
                }
            };
            requests.extend(self.send(&event));
        }
        requests
    }

    /// Clicks the middle of the node of `role` named `name`.
    fn press(&mut self, role: Role, name: &str) -> Vec<Request> {
        let at = center(self.node(role, name).bounds);
        self.click(at)
    }

    /// Opens the project in the explorer, and reads its top folder.
    fn open_folder(&mut self) {
        let folder = self.scratch.folder();
        let job = self
            .workbench
            .open_folder(&mut self.tree, folder)
            .expect("opens")
            .expect("a read of the top folder");
        assert!(self.read(job), "the read is used");
    }

    /// Runs `job` on a worker and gives the workbench what it found.
    fn read(&mut self, job: ReadDirJob) -> bool {
        let done = thread::spawn(move || job.run()).join().expect("the worker");
        let used = self
            .workbench
            .finish_read(&mut self.tree, done)
            .expect("shown");
        self.frame();
        used
    }

    /// Carries out the reads among `requests`, as an owner does, and
    /// returns the rest.
    fn reads(&mut self, requests: Vec<Request>) -> Vec<Request> {
        let mut rest = Vec::new();
        for request in requests {
            match request {
                Request::ReadDir(job) => assert!(self.read(job), "the read is used"),
                other => rest.push(other),
            }
        }
        rest
    }

    /// Loads the file at `path` into a buffer on a worker.
    fn load(&mut self, path: &Path) -> BufferId {
        let job = self.buffers.open(path);
        let done = thread::spawn(move || job.run()).join().expect("the worker");
        self.buffers.finish_load(done).expect("loads").id
    }

    /// Writes `name` in the project, loads it, and opens it in the active
    /// group.
    fn open(&mut self, name: &str, text: &str) -> BufferId {
        let path = self.scratch.file(name, text.as_bytes());
        let id = self.load(&path);
        assert!(
            self.workbench
                .open(&mut self.tree, &self.buffers, id)
                .expect("opens")
        );
        self.frame();
        id
    }

    /// The accessibility tree's nodes.
    fn access(&self) -> Vec<AccessNode> {
        self.tree.accessibility().nodes().to_vec()
    }

    /// Whether the accessibility tree has a node of `role` named `name`:
    /// whether it shows.
    fn shows(&self, role: Role, name: &str) -> bool {
        self.access()
            .iter()
            .any(|node| node.role == role && node.name == name)
    }

    /// Whether the label in the shell's `area` that reads `text` shows:
    /// one of its own, which the accessibility tree does not list.
    fn label_shows(&self, area: Area, text: &str) -> bool {
        let parent = self.workbench.shell().area(area);
        let node = self
            .tree
            .children(parent)
            .expect("children")
            .iter()
            .copied()
            .find(|&node| {
                self.tree
                    .widget::<Label>(node)
                    .is_some_and(|label| label.text() == text)
                    || self
                        .tree
                        .widget::<Kicker>(node)
                        .is_some_and(|kicker| kicker.text() == text)
            })
            .unwrap_or_else(|| panic!("no label {text:?}"));
        !self.tree.style(node).expect("a node").hidden
    }

    /// The node of `role` named `name`.
    fn node(&self, role: Role, name: &str) -> AccessNode {
        self.access()
            .into_iter()
            .find(|node| node.role == role && node.name == name)
            .unwrap_or_else(|| panic!("no {role:?} named {name:?}"))
    }

    /// The names of the nodes of `role`, in the tree's order.
    fn names(&self, role: Role) -> Vec<String> {
        self.access()
            .into_iter()
            .filter(|node| node.role == role)
            .map(|node| node.name)
            .collect()
    }

    /// The rows of the collection at `node`: each one's name, depth and
    /// whether it is dimmed.
    fn rows(&self, node: NodeId) -> Vec<(String, u16, bool)> {
        let collection = self.tree.widget::<Collection>(node).expect("a collection");
        collection
            .model_as::<Vec<Row>>()
            .expect("rows")
            .iter()
            .map(|row| (row.label().to_string(), row.level(), row.is_dimmed()))
            .collect()
    }

    /// The selected row of the collection at `node`.
    fn selected(&self, node: NodeId) -> Option<usize> {
        self.tree
            .widget::<Collection>(node)
            .and_then(Collection::selected)
    }

    /// The labels of group `group`'s tabs, and the one selected.
    fn tabs(&self, group: usize) -> (Vec<String>, Option<usize>) {
        let strip = self
            .workbench
            .tabs(group)
            .and_then(|tabs| self.tree.widget::<TabStrip>(tabs))
            .expect("a tab strip");
        let labels = strip
            .tabs()
            .iter()
            .map(|tab| tab.label().to_string())
            .collect();
        (labels, strip.selected())
    }

    /// The text of the editor group `group` shows.
    fn text(&self, group: usize) -> String {
        let editor = self.workbench.shown(group).expect("an editor");
        editor
            .view()
            .text(&self.tree)
            .expect("its text")
            .to_string()
    }

    /// The buffer of the editor group `group` shows.
    fn buffer(&self, group: usize) -> BufferId {
        self.workbench.shown(group).expect("an editor").buffer()
    }

    /// Whether the text of the editor group `group` shows has focus.
    fn focused(&self, group: usize) -> bool {
        let editor = self.workbench.shown(group).expect("an editor");
        self.tree.focused() == Some(editor.view().text_node())
    }

    /// Asks for the find searches that are due, runs each on a worker as
    /// an owner does, and gives the workbench what each found, until none
    /// is due; returns how many results it used.
    fn search(&mut self) -> usize {
        let mut used = 0;
        for _ in 0..8 {
            let requests = self
                .workbench
                .searches(&mut self.tree, &self.buffers)
                .expect("searches");
            if requests.is_empty() {
                return used;
            }
            for request in requests {
                let Request::Find(job) = request else {
                    panic!("only searches are due: {request:?}");
                };
                let done = thread::spawn(move || job.run()).join().expect("the worker");
                let shown = self
                    .workbench
                    .finish_find(&mut self.tree, &self.buffers, done, &METRICS)
                    .expect("shown");
                used += usize::from(shown);
            }
            self.frame();
        }
        panic!("the searches never settled");
    }

    /// Runs the replacements among `requests` on a worker, as an owner
    /// does, gives the workbench what each made, then runs the searches
    /// that are due; returns whether each replacement was used.
    fn replace(&mut self, requests: Vec<Request>) -> Vec<bool> {
        let mut used = Vec::new();
        for request in requests {
            let Request::Replace(job) = request else {
                panic!("only replacements: {request:?}");
            };
            let done = thread::spawn(move || job.run()).join().expect("the worker");
            used.push(
                self.workbench
                    .finish_replace(&mut self.tree, &mut self.buffers, done, self.now, &METRICS)
                    .expect("applied"),
            );
            self.frame();
        }
        self.search();
        used
    }

    /// Group `group`'s find widget.
    fn widget(&self, group: usize) -> FindWidget {
        self.workbench.find_widget(group).expect("a find widget")
    }

    /// The matches the editor group `group` shows paints.
    fn matches(&self, group: usize) -> Vec<Range<usize>> {
        let editor = self.workbench.shown(group).expect("an editor");
        editor
            .view()
            .highlights(&self.tree)
            .expect("its matches")
            .to_vec()
    }

    /// The primary cursor of the editor group `group` shows.
    fn cursor(&self, group: usize) -> Cursor {
        let editor = self.workbench.shown(group).expect("an editor");
        editor
            .selection(&self.tree)
            .expect("its selection")
            .primary()
    }

    /// What group `group`'s find widget's count says.
    fn count(&self, group: usize) -> String {
        let count = self.widget(group).count;
        let label = self.tree.widget::<Label>(count).expect("a label");
        label.text().to_owned()
    }

    /// The text of the field at `node`.
    fn field(&self, node: NodeId) -> String {
        let field = self.tree.widget::<TextInput>(node).expect("a field");
        field.text().to_owned()
    }

    /// Whether the chip at `node` is on.
    fn chip(&self, node: NodeId) -> bool {
        let chip = self.tree.widget::<Chip>(node).expect("a chip");
        chip.is_selected()
    }

    /// Whether the node at `node` is hidden.
    fn hidden(&self, node: NodeId) -> bool {
        self.tree.style(node).expect("a node").hidden
    }

    /// The bounds of group `group`.
    fn group_bounds(&self, group: usize) -> Rect {
        let node = self.workbench.group(group).expect("a group");
        self.tree.bounds(node).expect("laid out")
    }

    /// Selects the row named `name` of the files' tree view, by keys, with
    /// focus on it.
    fn choose_file(&mut self, name: &str) -> Vec<Request> {
        let files = self.workbench.files();
        let index = self
            .rows(files)
            .iter()
            .position(|(label, _, _)| label == name)
            .unwrap_or_else(|| panic!("no row {name:?}"));
        self.tree.set_focus(files, true).expect("focusable");
        let mut requests = self.plain(Key::Home);
        for _ in 0..index {
            requests.extend(self.plain(Key::Down));
        }
        assert_eq!(self.selected(files), Some(index));
        requests
    }
}

/// The rows the project shows with its top folder read, as name, depth
/// and dimmed.
fn top_rows() -> Vec<(String, u16, bool)> {
    rows(&[
        (".git", 0, true),
        ("src", 0, false),
        ("target", 0, true),
        (".gitignore", 0, false),
        ("build.log", 0, true),
        ("README.md", 0, false),
    ])
}

fn rows(rows: &[(&str, u16, bool)]) -> Vec<(String, u16, bool)> {
    rows.iter()
        .map(|&(name, depth, dimmed)| (name.to_string(), depth, dimmed))
        .collect()
}

#[test]
fn the_explorer_shows_every_entry_and_dims_the_ignored_ones_trusted_or_not() {
    for trusted in [false, true] {
        let mut b = bench();
        project(&b.scratch);
        let folder = b.scratch.folder();
        let mut store = TrustStore::load(&b.scratch.data(), None);
        if trusted {
            store.trust(&folder).expect("trusted");
        }
        assert_eq!(store.is_trusted(&folder), trusted);
        // With no folder, the Explorer says so, and the welcome's kicker
        // too.
        assert!(b.label_shows(Area::SidePanel, "No folder is open."));
        assert!(!b.shows(Role::TreeView, "project"));
        assert!(b.workbench.folder().is_none());

        b.open_folder();
        assert!(!b.label_shows(Area::SidePanel, "No folder is open."));
        assert!(b.shows(Role::Heading, "Files"));
        assert!(b.shows(Role::TreeView, "project"), "named by the folder");
        assert!(!b.shows(Role::Heading, "Open editors"), "no editor is open");
        let files = b.workbench.files();
        assert_eq!(b.rows(files), top_rows(), "trusted: {trusted}");
        let items = b.names(Role::TreeItem);
        assert_eq!(
            items,
            [
                ".git",
                "src",
                "target",
                ".gitignore",
                "build.log",
                "README.md"
            ]
        );

        // An ignored folder's entries are ignored too, and a folder's own
        // ignore file adds to the top one's.
        let read = b.choose_file("target");
        assert!(read.is_empty(), "selecting reads nothing");
        let target = b.plain(Key::Right);
        assert!(matches!(target.as_slice(), [Request::ReadDir(_)]));
        assert!(b.reads(target).is_empty());
        b.choose_file("src");
        let src = b.plain(Key::Enter);
        assert!(b.reads(src).is_empty());
        b.choose_file("debug");
        let debug = b.plain(Key::Right);
        assert!(b.reads(debug).is_empty());
        assert_eq!(
            b.rows(files),
            rows(&[
                (".git", 0, true),
                ("src", 0, false),
                (".gitignore", 1, false),
                ("generated.rs", 1, true),
                ("main.rs", 1, false),
                ("target", 0, true),
                ("debug", 1, true),
                ("app", 2, true),
                (".gitignore", 0, false),
                ("build.log", 0, true),
                ("README.md", 0, false),
            ]),
            "trusted: {trusted}"
        );
    }
}

#[test]
fn a_folder_opens_and_closes_and_a_file_asks_to_be_opened() {
    let mut b = bench();
    project(&b.scratch);
    b.open_folder();
    let files = b.workbench.files();
    let root = b
        .workbench
        .folder()
        .expect("open")
        .folder()
        .root()
        .to_path_buf();

    // Enter on a file, and a press on it, ask to open it.
    b.choose_file("README.md");
    let enter = b.plain(Key::Enter);
    assert!(
        matches!(enter.as_slice(), [Request::Open(path)] if *path == root.join("README.md")),
        "{enter:?}"
    );
    let pressed = b.press(Role::TreeItem, "build.log");
    assert!(
        matches!(pressed.as_slice(), [Request::Open(path)] if *path == root.join("build.log")),
        "an ignored file opens too: {pressed:?}"
    );
    assert_eq!(b.selected(files), Some(4));

    // Enter on a folder opens it, the first time with a read; Enter again,
    // or Left, closes it, and Right opens it again with no read.
    b.choose_file("src");
    let opened = b.plain(Key::Enter);
    assert!(matches!(opened.as_slice(), [Request::ReadDir(_)]));
    assert!(b.reads(opened).is_empty());
    assert_eq!(b.rows(files).len(), 9);
    assert!(b.plain(Key::Enter).is_empty());
    assert_eq!(b.rows(files), top_rows(), "closed");
    assert!(b.plain(Key::Right).is_empty(), "read already");
    assert_eq!(b.rows(files).len(), 9, "open again");
    assert!(b.plain(Key::Left).is_empty());
    assert_eq!(b.rows(files), top_rows());
    // A press on a closed folder's row opens it, and the selection stays
    // on it as its entries show.
    assert!(b.press(Role::TreeItem, "src").is_empty());
    assert_eq!(b.rows(files).len(), 9);
    assert_eq!(b.selected(files), Some(1));
    // A file inside asks with its path from the folder.
    let main = b.press(Role::TreeItem, "main.rs");
    assert!(
        matches!(main.as_slice(), [Request::Open(path)] if *path == root.join("src").join("main.rs")),
        "{main:?}"
    );
}

/// Makes `at` a link to `target`, or prints `SKIPPED:` for `test`.
fn linked(test: &str, target: &Path, at: &Path) -> bool {
    // `fs::soft_link` is deprecated in favor of one function per system,
    // which would need a platform `cfg` (`AGENTS.md` rule 5).
    #[expect(deprecated, reason = "one function for every system, with no `cfg`")]
    match fs::soft_link(target, at) {
        Ok(()) => true,
        Err(reason) => {
            let _ = writeln!(io::stderr(), "SKIPPED: {test}: no link: {reason}");
            false
        }
    }
}

#[test]
fn a_link_shows_and_is_never_opened() {
    let test = "a_link_shows_and_is_never_opened";
    let mut b = bench();
    let outside = b.scratch.0.join("outside.txt");
    fs::write(&outside, "outside").expect("write");
    if !linked(test, &outside, &b.scratch.project().join("link.txt")) {
        return;
    }
    b.open_folder();
    assert_eq!(b.rows(b.workbench.files()), rows(&[("link.txt", 0, false)]));
    b.choose_file("link.txt");
    assert!(b.plain(Key::Enter).is_empty(), "never opened");
    assert!(b.press(Role::TreeItem, "link.txt").is_empty());
}

#[test]
fn tabs_open_switch_and_close_and_the_open_editors_follow() {
    let mut b = bench();
    project(&b.scratch);
    b.open_folder();
    // The welcome shows until an editor opens.
    assert!(b.label_shows(Area::Editor, "Cargobay"), "the welcome");
    assert!(
        !b.label_shows(Area::Editor, "No folder open"),
        "a folder is open"
    );
    let a = b.open("a.txt", "alpha\n");
    assert!(
        !b.label_shows(Area::Editor, "Cargobay"),
        "the editors in its place"
    );
    assert!(b.focused(0));
    let bravo = b.open("b.txt", "bravo\n");
    let c = b.open("c.txt", "charlie\n");
    assert_eq!(
        b.tabs(0),
        (
            vec!["a.txt".into(), "b.txt".into(), "c.txt".into()],
            Some(2)
        )
    );
    assert_eq!(b.buffer(0), c);
    assert_eq!(b.text(0), "charlie\n");
    assert!(b.node(Role::Tab, "c.txt").selected);
    assert!(b.shows(Role::Button, "Close a.txt"));
    assert!(b.shows(Role::TabPanel, "c.txt"));
    // Only the editor shown is in the tree's tab order and shows.
    assert_eq!(
        b.names(Role::TextInput).len(),
        1,
        "{:?}",
        b.names(Role::TextInput)
    );
    // The open editors list each, the one shown selected.
    let open = b.workbench.open_editors();
    assert!(b.shows(Role::Heading, "Open editors"));
    assert_eq!(
        b.rows(open),
        rows(&[
            ("a.txt", 0, false),
            ("b.txt", 0, false),
            ("c.txt", 0, false)
        ])
    );
    assert_eq!(b.selected(open), Some(2));

    // Opening a file open already shows its editor.
    assert!(b.workbench.open(&mut b.tree, &b.buffers, a).expect("opens"));
    b.frame();
    assert_eq!(b.tabs(0).1, Some(0));
    assert_eq!(b.workbench.editors(0).count(), 3);
    assert_eq!(b.selected(open), Some(0));
    // A new one opens after the tab shown.
    let d = b.open("d.txt", "delta\n");
    assert_eq!(
        b.tabs(0).0,
        ["a.txt", "d.txt", "b.txt", "c.txt"],
        "after the tab shown"
    );

    // Switching by the tab strip's keys and a press shows the tab's editor.
    let strip = b.workbench.tabs(0).expect("a tab strip");
    b.tree.set_focus(strip, true).expect("focusable");
    assert!(b.plain(Key::Right).is_empty());
    assert_eq!(b.tabs(0).1, Some(2));
    assert_eq!(b.buffer(0), bravo);
    assert_eq!(b.text(0), "bravo\n");
    assert_eq!(
        b.tree.focused(),
        Some(strip),
        "keys leave focus on the strip"
    );
    assert!(b.press(Role::Tab, "c.txt").is_empty());
    assert_eq!(b.buffer(0), c);
    assert!(b.focused(0), "a press is to work in the editor");
    // Choosing an open editor shows it, and focuses its text.
    b.tree.set_focus(open, true).expect("focusable");
    b.plain(Key::Home);
    b.plain(Key::Enter);
    assert_eq!(b.buffer(0), a);
    assert!(b.focused(0));

    // Delete on the tab strip closes the selected tab; the buffer closes
    // with its last editor.
    b.tree.set_focus(strip, true).expect("focusable");
    assert!(b.plain(Key::Delete).is_empty());
    assert_eq!(
        b.tabs(0),
        (
            vec!["d.txt".into(), "b.txt".into(), "c.txt".into()],
            Some(0)
        )
    );
    assert_eq!(b.buffer(0), d);
    assert!(b.buffers.get(a).is_none(), "closed with its editor");
    // A press on a tab's close control closes it.
    assert!(b.press(Role::Button, "Close b.txt").is_empty());
    assert_eq!(b.tabs(0).0, ["d.txt", "c.txt"]);
    assert!(b.buffers.get(bravo).is_none());
    // A buffer with changes stays open when its editor closes: the owner
    // asks what to do with them (M4.3).
    b.press(Role::Tab, "c.txt");
    b.typed("x");
    assert!(b.buffers.get(c).expect("open").is_modified());
    assert!(
        b.workbench
            .close(&mut b.tree, &mut b.buffers, 0, 1)
            .expect("closed")
    );
    b.frame();
    assert!(b.buffers.get(c).is_some(), "kept, with its changes");
    assert_eq!(b.tabs(0), (vec!["d.txt".into()], Some(0)));
    assert!(
        !b.workbench
            .close(&mut b.tree, &mut b.buffers, 0, 1)
            .expect("no tab")
    );
    assert!(
        !b.workbench
            .close(&mut b.tree, &mut b.buffers, 1, 0)
            .expect("no group")
    );
    // The last one closes, and the welcome shows again.
    assert!(
        b.workbench
            .close(&mut b.tree, &mut b.buffers, 0, 0)
            .expect("closed")
    );
    b.frame();
    assert_eq!(b.workbench.group_count(), 1);
    assert_eq!(b.workbench.editors(0).count(), 0);
    assert!(b.label_shows(Area::Editor, "Cargobay"));
    assert!(!b.shows(Role::Heading, "Open editors"));
    assert!(b.buffers.get(d).is_none());
}

/// Asserts that the `count` groups are side by side, each an equal share
/// of the space left after the groups and dividers before it.
fn assert_shared(b: &Bench, count: usize) {
    let bounds: Vec<Rect> = (0..count).map(|g| b.group_bounds(g)).collect();
    let last = bounds[count - 1];
    let mut left = last.x + last.width - bounds[0].x;
    let mut dividers = Vec::new();
    for (place, pair) in bounds.windows(2).enumerate() {
        let share = left / (count - place) as f32;
        assert!((pair[0].width - share).abs() < 0.01, "{bounds:?}");
        assert_eq!(pair[1].y, pair[0].y, "{bounds:?}");
        assert_eq!(pair[1].height, pair[0].height, "{bounds:?}");
        let divider = pair[1].x - (pair[0].x + pair[0].width);
        dividers.push(divider);
        left -= pair[0].width + divider;
    }
    assert!(
        dividers
            .iter()
            .all(|&divider| divider > 0.0 && divider == dividers[0]),
        "{bounds:?}"
    );
    assert!((last.width - left).abs() < 0.01, "{bounds:?}");
}

#[test]
fn ctrl_backslash_splits_up_to_four_groups_side_by_side_and_ctrl_digits_focus_them() {
    let mut b = bench();
    let id = b.open("main.rs", "fn main() {}\n");
    assert_eq!(b.workbench.group_count(), 1);
    for count in 2..=MAX_GROUPS {
        assert!(b.ctrl(Key::Backslash).is_empty());
        assert_eq!(b.workbench.group_count(), count);
        assert_eq!(b.workbench.active_group(), count - 1, "the new group");
        assert!(b.focused(count - 1), "its editor has focus");
        assert_eq!(b.buffer(count - 1), id, "of the same buffer");
    }
    // A fifth does not fit.
    b.ctrl(Key::Backslash);
    assert_eq!(b.workbench.group_count(), MAX_GROUPS);
    assert_eq!(
        b.names(Role::Pane)
            .into_iter()
            .filter(|name| name.starts_with("Editor group"))
            .collect::<Vec<_>>(),
        [
            "Editor group 1",
            "Editor group 2",
            "Editor group 3",
            "Editor group 4"
        ]
    );
    assert_shared(&b, MAX_GROUPS);

    // Ctrl+1 to Ctrl+4 focus each group's editor.
    for (group, digit) in [Key::Digit1, Key::Digit2, Key::Digit3, Key::Digit4]
        .into_iter()
        .enumerate()
    {
        b.ctrl(digit);
        assert_eq!(b.workbench.active_group(), group);
        assert!(b.focused(group), "group {group}");
    }
    // The palette runs them too, and the workbench's run.
    b.workbench
        .run(&mut b.tree, &b.buffers, Command::FocusSecondGroup)
        .expect("runs");
    assert_eq!(b.workbench.active_group(), 1);
    assert!(b.focused(1));

    // Typing in one group's editor edits the buffer, which every other
    // group's editor follows.
    b.typed("// ");
    for group in 0..MAX_GROUPS {
        assert_eq!(b.text(group), "// fn main() {}\n", "group {group}");
    }
    let undo = b.ctrl(Key::Z);
    assert!(undo.is_empty());
    for group in 0..MAX_GROUPS {
        assert_eq!(b.text(group), "fn main() {}\n", "group {group}");
    }

    // A press in a group's text makes it the active one, where a file
    // opens.
    let text = b.workbench.shown(3).expect("an editor").view().text_node();
    let at = center(b.tree.bounds(text).expect("laid out"));
    b.click(at);
    assert_eq!(b.workbench.active_group(), 3);
    let other = b.open("lib.rs", "pub fn lib() {}\n");
    assert_eq!(b.tabs(3).0, ["main.rs", "lib.rs"]);
    assert_eq!(b.buffer(3), other);

    // Closing a group's last tab closes the group; the groups share the
    // area again, and the buffer stays open while another shows it.
    b.ctrl(Key::Digit3);
    let strip = b.workbench.tabs(2).expect("a tab strip");
    b.tree.set_focus(strip, true).expect("focusable");
    b.plain(Key::Delete);
    assert_eq!(b.workbench.group_count(), 3);
    assert!(b.buffers.get(id).is_some());
    assert_eq!(b.tabs(2).0, ["main.rs", "lib.rs"], "the fourth is third");
    assert_shared(&b, 3);
    // Closing every tab leaves one empty group.
    while b.workbench.editors(0).count() > 0 || b.workbench.group_count() > 1 {
        let group = b.workbench.group_count() - 1;
        assert!(
            b.workbench
                .close(&mut b.tree, &mut b.buffers, group, 0)
                .expect("closed")
        );
    }
    b.frame();
    assert_eq!(b.workbench.group_count(), 1);
    assert!(b.buffers.is_empty(), "every buffer closed with its editors");
    // A split with no editor does nothing.
    b.workbench
        .run(&mut b.tree, &b.buffers, Command::SplitEditor)
        .expect("runs");
    assert_eq!(b.workbench.group_count(), 1);
}

#[test]
fn a_split_keeps_the_selection_and_the_scroll_and_a_paste_reaches_the_editor_that_asked() {
    let mut b = bench();
    let text: String = (0..200).map(|line| format!("line {line}\n")).collect();
    let id = b.open("long.txt", &text);
    let view = b.workbench.shown(0).expect("an editor").view();
    // `line` on line 115, which starts after 10 lines of 7 bytes, 90 of 8
    // and 15 of 9; scrolled to line 100.
    let selection = Selection::new(Cursor::new(925, 929), []);
    view.set_selection(&mut b.tree, selection.clone())
        .expect("in the text");
    let position = ScrollPosition {
        line: 100,
        ..ScrollPosition::default()
    };
    view.set_position(&mut b.tree, position).expect("a view");
    b.frame();
    b.ctrl(Key::Backslash);
    assert_eq!(b.workbench.group_count(), 2);
    for group in 0..2 {
        let shown = b.workbench.shown(group).expect("an editor");
        assert_eq!(*shown.selection(&b.tree).expect("a selection"), selection);
    }
    let first = b.workbench.shown(0).expect("an editor").view();
    let second = b.workbench.shown(1).expect("an editor").view();
    assert_eq!(
        first.position(&b.tree).expect("a position"),
        second.position(&b.tree).expect("a position"),
        "scrolled as the first"
    );
    assert_eq!(first.position(&b.tree).expect("a position"), position);

    // Copy asks the owner to set the clipboard; paste asks for its text,
    // which goes to the editor that asked, and the other follows.
    let copy = b.ctrl(Key::C);
    assert!(
        matches!(copy.as_slice(), [Request::Clipboard(edit::Request::Copy(text))] if text == "line"),
        "{copy:?}"
    );
    b.plain(Key::End);
    let paste = b.ctrl(Key::V);
    assert!(
        matches!(paste.as_slice(), [Request::Clipboard(edit::Request::Paste)]),
        "{paste:?}"
    );
    b.ctrl(Key::Digit1);
    let requests = b
        .workbench
        .paste(&mut b.tree, &mut b.buffers, "!", b.now, &METRICS)
        .expect("pasted");
    assert!(requests.is_empty());
    let line = |text: &str| text.lines().nth(115).map(str::to_string);
    let buffer = b.buffers.get(id).expect("open").text().to_string();
    assert_eq!(line(&buffer).as_deref(), Some("line 115!"));
    assert_eq!(b.text(0), buffer);
    assert_eq!(b.text(1), buffer);
    // A second paste has no editor waiting for it.
    let again = b
        .workbench
        .paste(&mut b.tree, &mut b.buffers, "?", b.now, &METRICS)
        .expect("nothing");
    assert!(again.is_empty());
    assert_eq!(b.buffers.get(id).expect("open").text().to_string(), buffer);
}

#[test]
fn a_read_only_buffer_refuses_typing_and_its_editor_still_moves() {
    let mut b = bench();
    let path = b.scratch.file("binary.dat", b"ab\xffcd\n");
    let id = b.load(&path);
    assert_eq!(
        b.buffers.get(id).expect("open").read_only(),
        Some(ReadOnly::NotText)
    );
    assert!(
        b.workbench
            .open(&mut b.tree, &b.buffers, id)
            .expect("opens")
    );
    b.frame();
    assert!(b.typed("x").is_empty(), "no error, and nothing to do");
    assert_eq!(b.text(0), "ab\u{fffd}cd\n");
    assert!(!b.buffers.get(id).expect("open").is_modified());
    b.plain(Key::End);
    let heads: Vec<usize> = b
        .workbench
        .shown(0)
        .expect("an editor")
        .selection(&b.tree)
        .expect("a selection")
        .cursors()
        .iter()
        .map(|cursor| cursor.head)
        .collect();
    assert_eq!(heads, [7], "U+FFFD is three bytes");
}

/// An editor's state in a session: a caret at `caret`, scrolled to
/// `line`.
fn state(path: &Path, caret: usize, line: usize) -> EditorState {
    EditorState {
        path: path.to_path_buf(),
        selection: Selection::caret(caret),
        scroll: Scroll {
            line,
            ..Scroll::default()
        },
    }
}

fn pane(layout: Layout) -> Pane {
    Pane {
        weight: 1.0,
        layout,
    }
}

fn group(editors: Vec<EditorState>, active: usize) -> Layout {
    Layout::Group(Group { editors, active })
}

#[test]
fn a_session_s_stacked_groups_restore_side_by_side_with_their_selection_and_scroll() {
    let mut b = bench();
    let text: String = (0..100).map(|line| format!("line {line}\n")).collect();
    let one = b.scratch.file("one.txt", text.as_bytes());
    let two = b.scratch.file("two.txt", b"two\n");
    let gone = b.scratch.project().join("gone.txt");
    let (first, second) = (b.load(&one), b.load(&two));
    let folder = b.scratch.folder();
    // Two groups stacked, the first active, with a file that is not open.
    let session = Session {
        folder: folder.root().to_path_buf(),
        layout: Layout::Split(Split {
            axis: Axis::Column,
            panes: vec![
                pane(group(vec![state(&one, 70, 10), state(&gone, 0, 0)], 0)),
                pane(group(
                    vec![state(&gone, 0, 0), state(&two, 2, 0), state(&one, 999, 0)],
                    2,
                )),
            ],
        }),
        active_group: 0,
    };
    b.workbench
        .restore(&mut b.tree, &b.buffers, &session)
        .expect("restored");
    b.frame();
    assert_eq!(b.workbench.group_count(), 2);
    assert_eq!(b.tabs(0), (vec!["one.txt".into()], Some(0)));
    assert_eq!(
        b.tabs(1),
        (vec!["two.txt".into(), "one.txt".into()], Some(1)),
        "the active editor, past the one left out"
    );
    assert_eq!(b.workbench.active_group(), 0, "not the last");
    let (top, bottom) = (b.group_bounds(0), b.group_bounds(1));
    assert_eq!(top.y, bottom.y, "side by side: {top:?} {bottom:?}");
    assert!(bottom.x >= top.x + top.width);
    // The selection, where it fits the text, and the scroll.
    let restored = b.workbench.shown(0).expect("an editor");
    assert_eq!(
        *restored.selection(&b.tree).expect("a selection"),
        Selection::caret(70)
    );
    assert_eq!(
        restored.view().position(&b.tree).expect("a position").line,
        10
    );
    let past = b.workbench.shown(1).expect("an editor");
    assert_eq!(
        *past.selection(&b.tree).expect("a selection"),
        Selection::caret(0),
        "past the end of the text"
    );
    assert_eq!(b.buffer(0), first);
    assert_eq!(
        b.workbench.editors(1).next().map(|e| e.buffer()),
        Some(second)
    );
}

#[test]
fn more_than_four_groups_restore_as_four_the_last_holding_the_rest() {
    let mut b = bench();
    let names = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt", "f.txt"];
    let paths: Vec<PathBuf> = names
        .iter()
        .map(|name| b.scratch.file(name, name.as_bytes()))
        .collect();
    for path in &paths {
        b.load(path);
    }
    let folder = b.scratch.folder();
    // Six groups in a row, the sixth active; the fifth and sixth both
    // hold `d.txt`, which the fourth has.
    let mut panes: Vec<Pane> = paths[..4]
        .iter()
        .map(|path| pane(group(vec![state(path, 0, 0)], 0)))
        .collect();
    panes.push(pane(group(
        vec![state(&paths[4], 0, 0), state(&paths[3], 0, 0)],
        0,
    )));
    panes.push(pane(group(
        vec![state(&paths[3], 0, 0), state(&paths[5], 0, 0)],
        1,
    )));
    let session = Session {
        folder: folder.root().to_path_buf(),
        layout: Layout::Split(Split {
            axis: Axis::Row,
            panes,
        }),
        active_group: 5,
    };
    b.workbench
        .restore(&mut b.tree, &b.buffers, &session)
        .expect("restored");
    b.frame();
    assert_eq!(b.workbench.group_count(), MAX_GROUPS);
    for (group, name) in names[..3].iter().enumerate() {
        assert_eq!(b.tabs(group).0, [*name]);
    }
    assert_eq!(b.tabs(3).0, ["d.txt", "e.txt", "f.txt"]);
    assert_eq!(b.workbench.active_group(), 3);
    // A session with no editor of an open file restores one empty group.
    let empty = Session::new(&folder);
    b.workbench
        .restore(&mut b.tree, &b.buffers, &empty)
        .expect("restored");
    b.frame();
    assert_eq!(b.workbench.group_count(), 1);
    assert_eq!(b.workbench.editors(0).count(), 0);
    assert!(b.label_shows(Area::Editor, "Cargobay"));
}

/// The trust prompt's labels, in order.
fn dialog_labels(b: &Bench) -> Vec<String> {
    let dialog = b.workbench.dialog().expect("a dialog");
    let mut labels = Vec::new();
    let mut stack = vec![dialog];
    while let Some(node) = stack.pop() {
        if let Some(semantics) = b.tree.semantics(node)
            && semantics.role == Role::Label
        {
            labels.push(semantics.name.clone());
        }
        if let Some(children) = b.tree.children(node) {
            stack.extend(children.iter().rev());
        }
    }
    labels
}

/// The dialog's node in the accessibility tree.
fn dialog_node(b: &Bench) -> AccessNode {
    let dialog = b.workbench.dialog().expect("a dialog");
    b.access()
        .into_iter()
        .find(|node| node.id == dialog)
        .expect("in the accessibility tree")
}

#[test]
fn the_trust_prompt_refuses_the_root_the_home_folder_and_one_holding_it() {
    for refusal in [Refusal::Root, Refusal::Home, Refusal::HoldsHome] {
        let mut b = bench();
        let folder = Path::new("/home/me");
        let asked = b
            .workbench
            .ask_trust(&mut b.tree, folder, &Verdict::Refused(refusal), b.now)
            .expect("asks");
        assert!(asked.is_none(), "no dialog was open");
        b.frame();
        let dialog = dialog_node(&b);
        assert_eq!(dialog.role, Role::Dialog);
        assert_eq!(dialog.name, TRUST_TITLE);
        assert!(dialog.modal);
        assert!(dialog.focused, "focus is on the dialog");
        assert_eq!(dialog.value.as_deref(), Some(REFUSED_TEXT));
        assert!(
            REFUSED_TEXT.contains("trusts every folder\ninside it"),
            "it says the folders inside are trusted too"
        );
        assert_eq!(
            dialog_labels(&b),
            [
                "/home/me".to_string(),
                format!("Cargobay never trusts it: {refusal}."),
                TRUST_LIMITS.to_string(),
                TRUST_SERVERS.to_string(),
                TRUST_ACLS.to_string(),
            ]
        );
        assert!(!b.shows(Role::Button, "Trust"), "nothing to trust");
        assert!(!b.shows(Role::Button, "Don't trust"));
        let close = b.press(Role::Button, "Close");
        assert!(
            matches!(close.as_slice(), [Request::Trust(TrustAnswer::Decline)]),
            "{close:?}"
        );
        assert!(b.workbench.dialog().is_none());
        assert_eq!(b.tree.modal(), None);
    }
}

#[test]
fn the_trust_prompt_warns_about_each_concern_and_says_when_it_found_none() {
    let mut b = bench();
    let folder = Path::new("/srv/src/project");
    b.workbench
        .ask_trust(&mut b.tree, folder, &Verdict::Allowed(Vec::new()), b.now)
        .expect("asks");
    b.frame();
    assert_eq!(dialog_node(&b).value.as_deref(), Some(TRUST_TEXT));
    assert!(TRUST_TEXT.contains("trusts every folder\ninside it"));
    assert_eq!(
        dialog_labels(&b),
        [
            "/srv/src/project",
            NO_WARNINGS,
            TRUST_LIMITS,
            TRUST_SERVERS,
            TRUST_ACLS
        ]
    );
    assert!(b.shows(Role::Button, "Don't trust"));
    assert!(b.shows(Role::Button, "Trust"));

    // Every concern, each by its warning's `Display`, in a list.
    let concerns = [
        Concern::OthersWrite,
        Concern::Acl,
        Concern::GroupWrites { group: 100 },
        Concern::OtherOwner { user: 1001 },
        Concern::Overflow,
        Concern::Unreadable,
        Concern::NotSupported,
    ];
    let warnings: Vec<Warning> = concerns
        .iter()
        .enumerate()
        .map(|(place, &concern)| Warning {
            folder: if place % 2 == 0 {
                folder.to_path_buf()
            } else {
                PathBuf::from("/srv")
            },
            concern,
        })
        .collect();
    let closed = b
        .workbench
        .ask_trust(
            &mut b.tree,
            folder,
            &Verdict::Allowed(warnings.clone()),
            b.now,
        )
        .expect("asks");
    assert!(
        matches!(closed, Some(Request::Trust(TrustAnswer::Decline))),
        "the prompt open is declined first: {closed:?}"
    );
    b.frame();
    let mut expected = vec!["/srv/src/project".to_string(), WARNINGS.to_string()];
    expected.extend(warnings.iter().map(ToString::to_string));
    expected.extend([TRUST_LIMITS, TRUST_SERVERS, TRUST_ACLS].map(String::from));
    assert_eq!(dialog_labels(&b), expected);
    assert_eq!(
        warnings[1].to_string(),
        "`/srv`: an access control list may let others write it"
    );
    assert!(b.shows(Role::List, "Warnings"));
    b.wait_out_delay();
    let trust = b.press(Role::Button, "Trust");
    assert!(
        matches!(trust.as_slice(), [Request::Trust(TrustAnswer::Trust)]),
        "{trust:?}"
    );
    assert!(b.workbench.dialog().is_none());

    // Don't trust, and Escape, decline.
    for decline in [true, false] {
        b.workbench
            .ask_trust(&mut b.tree, folder, &Verdict::Allowed(Vec::new()), b.now)
            .expect("asks");
        b.frame();
        let answer = if decline {
            b.press(Role::Button, "Don't trust")
        } else {
            b.plain(Key::Escape)
        };
        assert!(
            matches!(answer.as_slice(), [Request::Trust(TrustAnswer::Decline)]),
            "{answer:?}"
        );
        assert!(b.workbench.dialog().is_none());
    }
}

#[test]
fn the_trust_prompt_shows_what_the_check_found_and_trust_covers_the_folders_inside() {
    let mut b = bench();
    b.scratch.file("inner/file.txt", b"");
    let folder = b.scratch.folder();
    // Writable by everyone: `set_readonly(false)` sets every write bit on
    // Unix.
    let mut permissions = fs::metadata(folder.root()).expect("read").permissions();
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the test makes the folder writable by everyone, which on Unix this does"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(folder.root(), permissions).expect("set");
    let verdict = trust::check(&folder, None);
    let Verdict::Allowed(warnings) = &verdict else {
        panic!("refused: {verdict:?}");
    };
    let mine: Vec<Concern> = warnings
        .iter()
        .filter(|warning| warning.folder == folder.root())
        .map(|warning| warning.concern)
        .collect();
    assert!(
        mine == [Concern::OthersWrite] || mine == [Concern::NotSupported],
        "{verdict:?}"
    );
    b.workbench
        .ask_trust(&mut b.tree, folder.root(), &verdict, b.now)
        .expect("asks");
    b.frame();
    let labels = dialog_labels(&b);
    for warning in warnings {
        assert!(labels.contains(&warning.to_string()), "{labels:?}");
    }
    b.wait_out_delay();
    let answer = b.press(Role::Button, "Trust");
    assert!(matches!(
        answer.as_slice(),
        [Request::Trust(TrustAnswer::Trust)]
    ));
    // The owner trusts it, and with it the folders inside, as the prompt
    // said.
    let mut store = TrustStore::load(&b.scratch.data(), None);
    store.trust(&folder).expect("trusted");
    let inner = Folder::open(folder.root().join("inner")).expect("open");
    assert!(store.is_trusted(&inner));
}

/// Saves `id` in `mode` on a worker, as an owner does.
fn save(b: &mut Bench, id: BufferId, mode: SaveMode) -> SaveReport {
    let job = b.buffers.save(id, mode).expect("a save starts");
    let done = thread::spawn(move || job.run()).join().expect("the worker");
    b.buffers.finish_save(done)
}

/// A buffer of a file with a second name, edited, whose save asked; the
/// question open.
fn asked(b: &mut Bench) -> (BufferId, PathBuf, PathBuf) {
    project(&b.scratch);
    b.open_folder();
    let path = b.scratch.file("src/one.txt", b"old");
    let other = b.scratch.project().join("two.txt");
    fs::hard_link(&path, &other).expect("a second name");
    let id = b.open("src/one.txt", "old");
    b.plain(Key::End);
    b.typed(" and new");
    let report = save(b, id, SaveMode::Check);
    let SaveReport::Asks { id: asks, question } = report else {
        panic!("the save asks: {report:?}");
    };
    assert_eq!(asks, id);
    assert!(b.buffers.get(id).expect("open").asked().is_some());
    let closed = b
        .workbench
        .ask_save(&mut b.tree, question, b.now)
        .expect("asks");
    assert!(closed.is_none());
    b.frame();
    (id, path, other)
}

#[test]
fn the_save_question_shows_the_file_from_the_folder_and_why_it_asks() {
    let mut b = bench();
    let (id, _, _) = asked(&mut b);
    let dialog = dialog_node(&b);
    assert_eq!(dialog.name, SAVE_TITLE);
    assert_eq!(dialog.value.as_deref(), Some(SAVE_TEXT));
    assert!(dialog.focused);
    let question = b
        .buffers
        .get(id)
        .expect("open")
        .asked()
        .expect("asked")
        .clone();
    let mut expected = vec![
        Path::new("src")
            .join("one.txt")
            .to_string_lossy()
            .into_owned(),
    ];
    if question.links() == Some(2) {
        expected.push(
            "It has 2 names (hard links): a new file leaves the others with the old text."
                .to_string(),
        );
    } else {
        // This system reads no file's links, owner or group yet.
        expected.push("Whether a new file would keep its owner is not known.".to_string());
        expected.push("Whether a new file would keep its group is not known.".to_string());
    }
    assert_eq!(dialog_labels(&b), expected);
    assert_eq!(
        b.names(Role::Button)
            .into_iter()
            .filter(|name| ["Cancel", "New file", "In place"].contains(&name.as_str()))
            .collect::<Vec<_>>(),
        ["Cancel", "New file", "In place"]
    );
    // While it is open, nothing else gets keys: typing changes nothing.
    let before = b.buffers.get(id).expect("open").version();
    b.typed("x");
    assert_eq!(b.buffers.get(id).expect("open").version(), before);
    // Its buffer stays open when its last editor closes.
    b.plain(Key::Escape);
    assert!(
        b.workbench
            .close(&mut b.tree, &mut b.buffers, 0, 0)
            .expect("closed")
    );
    assert!(b.buffers.get(id).is_some(), "kept for the question");
}

#[test]
fn in_place_writes_through_both_names() {
    let mut b = bench();
    let (id, path, other) = asked(&mut b);
    b.wait_out_delay();
    let answer = b.press(Role::Button, "In place");
    let [Request::Save(SaveAnswer::Save { buffer, mode })] = answer.as_slice() else {
        panic!("an answer: {answer:?}");
    };
    assert_eq!(*buffer, id);
    assert!(matches!(mode, SaveMode::InPlace(answer) if answer.buffer() == id));
    assert!(b.workbench.dialog().is_none());
    let report = save(&mut b, id, *mode);
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"old and new");
    assert_eq!(fs::read(&other).expect("read"), b"old and new");
}

#[test]
fn new_file_splits_the_link() {
    let mut b = bench();
    let (id, path, other) = asked(&mut b);
    b.wait_out_delay();
    let answer = b.press(Role::Button, "New file");
    let [Request::Save(SaveAnswer::Save { buffer, mode })] = answer.as_slice() else {
        panic!("an answer: {answer:?}");
    };
    assert_eq!(*buffer, id);
    assert!(matches!(mode, SaveMode::NewFile(answer) if answer.buffer() == id));
    let report = save(&mut b, id, *mode);
    assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
    assert_eq!(fs::read(&path).expect("read"), b"old and new");
    assert_eq!(fs::read(&other).expect("read"), b"old", "the other name");
}

#[test]
fn cancel_escape_and_another_dialog_save_nothing() {
    for how in ["cancel", "escape", "trust prompt"] {
        let mut b = bench();
        let (id, path, _) = asked(&mut b);
        let answer = match how {
            "cancel" => b.press(Role::Button, "Cancel"),
            "escape" => b.plain(Key::Escape),
            _ => b
                .workbench
                .ask_trust(
                    &mut b.tree,
                    Path::new("/srv"),
                    &Verdict::Allowed(Vec::new()),
                    b.now,
                )
                .expect("asks")
                .into_iter()
                .collect(),
        };
        assert!(
            matches!(answer.as_slice(), [Request::Save(SaveAnswer::Cancel { buffer })] if *buffer == id),
            "{how}: {answer:?}"
        );
        assert_eq!(fs::read(&path).expect("read"), b"old", "{how}");
        assert!(b.buffers.get(id).expect("open").is_modified());
    }
}

#[test]
fn the_palette_lists_every_command_and_runs_the_workbench_s() {
    let mut b = bench();
    b.open("main.rs", "fn main() {}\n");
    b.key(Key::P, Modifiers::CTRL.union(Modifiers::SHIFT));
    let palette = b.workbench.shell().palette().expect("open");
    let list = Palette::list(&b.tree, palette).expect("a list");
    let count = b.tree.widget::<Collection>(list).expect("a list").len();
    assert_eq!(count, b.workbench.shell().registry().len());
    // The shell's 14, the editing commands' 40, the workbench's 6, its
    // save (M4.3) among them, find's 9 (M4.16), and search's 2 (M4.4).
    assert_eq!(count, 14 + 40 + 6 + 9 + 2);
    for c in "split editor".chars() {
        b.typed(&c.to_string());
    }
    b.plain(Key::Enter);
    assert_eq!(b.workbench.shell().palette(), None);
    assert_eq!(b.workbench.group_count(), 2);
    // An editing command from the palette runs on the editor with focus.
    b.key(Key::P, Modifiers::CTRL.union(Modifiers::SHIFT));
    for c in "select all".chars() {
        b.typed(&c.to_string());
    }
    b.plain(Key::Enter);
    let selection = b
        .workbench
        .shown(1)
        .expect("an editor")
        .selection(&b.tree)
        .expect("a selection")
        .clone();
    assert_eq!(selection, Selection::new(Cursor::new(0, 13), []));
}

#[test]
fn the_explorer_s_parts_show_only_in_the_explorer_view() {
    let mut b = bench();
    project(&b.scratch);
    b.open_folder();
    b.open("a.txt", "a\n");
    assert!(b.shows(Role::Heading, "Files"));
    assert!(b.shows(Role::Heading, "Open editors"));
    assert!(!b.shows(Role::SearchInput, "Search"));
    b.press(Role::Tab, "Search");
    assert_eq!(b.workbench.shell().view(), View::Search);
    assert!(!b.shows(Role::Heading, "Files"));
    assert!(!b.shows(Role::Heading, "Open editors"));
    // With a folder open, the Search view shows its own parts in place of
    // the view's empty text (M4.4).
    assert!(!b.label_shows(Area::SidePanel, "Open a folder to search it."));
    assert!(b.shows(Role::SearchInput, "Search"));
    b.press(Role::Tab, "Explorer");
    assert!(b.shows(Role::Heading, "Files"));
    assert!(b.shows(Role::Heading, "Open editors"));
    assert!(!b.shows(Role::SearchInput, "Search"));
}

#[test]
fn the_trust_prompt_shows_a_hidden_character_in_a_path_as_a_replacement_character() {
    let mut b = bench();
    let folder = Path::new("/srv/invoice\u{202E}fdp.exe");
    let warnings = vec![Warning {
        folder: PathBuf::from("/srv/a\u{2066}b"),
        concern: Concern::OthersWrite,
    }];
    b.workbench
        .ask_trust(
            &mut b.tree,
            folder,
            &Verdict::Allowed(warnings.clone()),
            b.now,
        )
        .expect("asks");
    b.frame();
    let labels = dialog_labels(&b);
    assert_eq!(
        labels.first().map(String::as_str),
        Some("/srv/invoice\u{FFFD}fdp.exe")
    );
    // A warning's `Display` writes the character as an escape already.
    let warning = warnings[0].to_string();
    assert!(warning.contains("/srv/a\\u{2066}b"), "{warning}");
    assert_eq!(labels.get(2), Some(&warning));
    assert!(
        labels
            .iter()
            .all(|label| !label.contains(['\u{202E}', '\u{2066}'])),
        "{labels:?}"
    );
}

#[test]
fn a_file_opened_or_a_group_split_under_a_dialog_leaves_focus_on_the_dialog() {
    let mut b = bench();
    b.open("a.txt", "a\n");
    b.workbench
        .ask_trust(
            &mut b.tree,
            Path::new("/srv/p"),
            &Verdict::Allowed(Vec::new()),
            b.now,
        )
        .expect("asks");
    b.frame();
    let dialog = b.workbench.dialog().expect("a dialog");
    assert_eq!(b.tree.focused(), Some(dialog));

    // A load that finishes while the dialog waits shows its editor.
    let path = b.scratch.file("b.txt", b"b\n");
    let id = b.load(&path);
    assert!(
        b.workbench
            .open(&mut b.tree, &b.buffers, id)
            .expect("opens under the dialog")
    );
    b.frame();
    assert_eq!(
        b.tabs(0),
        (vec!["a.txt".to_string(), "b.txt".to_string()], Some(1))
    );
    assert_eq!(b.buffer(0), id);
    assert_eq!(b.tree.focused(), Some(dialog));

    // So do the owner's commands.
    for command in [Command::SplitEditor, Command::FocusFirstGroup] {
        b.workbench
            .run(&mut b.tree, &b.buffers, command)
            .expect("runs under the dialog");
        b.frame();
    }
    assert_eq!(b.workbench.group_count(), 2);
    assert_eq!(b.buffer(1), id);
    assert_eq!(b.tree.focused(), Some(dialog));

    // Once it is answered, the editors take focus as before.
    assert!(matches!(
        b.plain(Key::Escape).as_slice(),
        [Request::Trust(TrustAnswer::Decline)]
    ));
    b.ctrl(Key::Digit2);
    assert!(b.focused(1));
}

#[test]
fn a_press_the_tree_blocks_after_a_dialog_closes_opens_no_row() {
    let mut b = bench();
    project(&b.scratch);
    b.open_folder();
    b.choose_file("README.md");
    // The pointer rests on another row while the dialog opens and closes.
    let log = center(b.node(Role::TreeItem, "build.log").bounds);
    b.send(&InputEvent::MouseMove {
        position: log,
        modifiers: Modifiers::NONE,
    });
    b.workbench
        .ask_trust(
            &mut b.tree,
            Path::new("/srv/p"),
            &Verdict::Allowed(Vec::new()),
            b.now,
        )
        .expect("asks");
    b.frame();
    assert!(matches!(
        b.plain(Key::Escape).as_slice(),
        [Request::Trust(TrustAnswer::Decline)]
    ));
    // A press where it rests is blocked (ADR-0055): it opens nothing, not
    // the selected README.md either.
    let mut requests = Vec::new();
    for down in [true, false] {
        let (button, position, modifiers) = (MouseButton::Left, log, Modifiers::NONE);
        requests.extend(b.send(&if down {
            InputEvent::MouseDown {
                button,
                position,
                modifiers,
            }
        } else {
            InputEvent::MouseUp {
                button,
                position,
                modifiers,
            }
        }));
    }
    assert!(requests.is_empty(), "{requests:?}");
    // Once the pointer moves, a press opens the row under it.
    let pressed = b.press(Role::TreeItem, "build.log");
    assert!(
        matches!(pressed.as_slice(), [Request::Open(path)] if path.ends_with("build.log")),
        "{pressed:?}"
    );
}

#[test]
fn a_restored_group_keeps_at_most_max_tabs_editors_and_shows_its_selected_tab() {
    let mut b = bench();
    let mut states = Vec::new();
    let mut ids = Vec::new();
    for place in 0..MAX_TABS + 2 {
        let path = b.scratch.file(&format!("f{place}.txt"), b"x\n");
        ids.push(b.load(&path));
        states.push(state(&path, 0, 0));
    }
    let folder = b.scratch.folder();
    let session = Session {
        folder: folder.root().to_path_buf(),
        layout: group(states, MAX_TABS + 1),
        active_group: 0,
    };
    b.workbench
        .restore(&mut b.tree, &b.buffers, &session)
        .expect("restored");
    b.frame();
    assert_eq!(b.workbench.editors(0).count(), MAX_TABS);
    let (labels, selected) = b.tabs(0);
    assert_eq!(labels.len(), MAX_TABS);
    assert_eq!(selected, Some(MAX_TABS - 1));
    assert_eq!(
        labels.last().map(String::as_str),
        Some(format!("f{}.txt", MAX_TABS - 1).as_str())
    );
    assert_eq!(b.buffer(0), ids[MAX_TABS - 1]);
}

#[test]
fn a_tab_shows_a_hidden_character_in_a_file_s_name_as_a_replacement_character() {
    let mut b = bench();
    b.open("invoice\u{202E}fdp.exe", "x\n");
    assert_eq!(b.tabs(0).0, ["invoice\u{FFFD}fdp.exe"]);
    assert!(b.shows(Role::TabPanel, "invoice\u{FFFD}fdp.exe"));
    assert!(b.shows(Role::ListItem, "invoice\u{FFFD}fdp.exe"));
}

/// Whether the button named `name` is disabled.
fn disabled(b: &Bench, name: &str) -> bool {
    b.node(Role::Button, name).disabled
}

/// Opens the trust prompt for a folder with nothing to warn about, at the
/// bench's time.
fn ask_trust(b: &mut Bench) {
    b.workbench
        .ask_trust(
            &mut b.tree,
            Path::new("/srv/p"),
            &Verdict::Allowed(Vec::new()),
            b.now,
        )
        .expect("asks");
    b.frame();
}

#[test]
fn keys_typed_ahead_of_the_trust_prompt_cannot_trust() {
    let mut b = bench();
    ask_trust(&mut b);
    assert!(disabled(&b, "Trust"));
    assert!(!disabled(&b, "Don't trust"));
    // Tab, Tab and Space, typed as the prompt opens (ADR-0079): each Tab
    // passes over Trust, to Don't trust, which Space presses.
    let decline = b.node(Role::Button, "Don't trust").id;
    let mut requests = b.plain(Key::Tab);
    assert_eq!(b.tree.focused(), Some(decline));
    requests.extend(b.plain(Key::Tab));
    assert_eq!(b.tree.focused(), Some(decline));
    requests.extend(b.plain(Key::Space));
    assert!(
        matches!(requests.as_slice(), [Request::Trust(TrustAnswer::Decline)]),
        "{requests:?}"
    );
    assert!(b.workbench.dialog().is_none());
}

#[test]
fn a_dialog_s_buttons_that_act_are_enabled_once_its_delay_passes_with_no_key_held() {
    let mut b = bench();
    ask_trust(&mut b);
    assert_eq!(b.workbench.next_deadline(), Some(b.now + DIALOG_DELAY));
    // Not a moment before.
    let early = b.now + DIALOG_DELAY - Duration::from_millis(1);
    assert!(!b.workbench.update(&mut b.tree, early).expect("updated"));
    b.frame();
    assert!(disabled(&b, "Trust"));
    // A press on it in the delay does nothing.
    assert!(b.press(Role::Button, "Trust").is_empty());
    assert!(b.workbench.dialog().is_some());

    // A dialog that takes its place starts a delay of its own.
    b.now = early;
    ask_trust(&mut b);
    assert_eq!(b.workbench.next_deadline(), Some(early + DIALOG_DELAY));
    let dialog = b.workbench.dialog().expect("a dialog");
    assert_eq!(b.tree.focused(), Some(dialog));
    b.wait_out_delay();
    assert!(!disabled(&b, "Trust"));
    assert_eq!(b.workbench.next_deadline(), None);
    assert_eq!(b.tree.focused(), Some(dialog), "focus stays on the dialog");
    let trust = b.press(Role::Button, "Trust");
    assert!(
        matches!(trust.as_slice(), [Request::Trust(TrustAnswer::Trust)]),
        "{trust:?}"
    );
}

#[test]
fn a_key_held_keeps_a_dialog_s_buttons_that_act_disabled_until_it_comes_up() {
    let held = key_down(Key::LeftShift, Modifiers::SHIFT);
    // Held from before the dialog opened, and pressed in its delay.
    for before in [true, false] {
        let mut b = bench();
        if before {
            b.send(&held);
        }
        ask_trust(&mut b);
        if !before {
            b.send(&held);
        }
        b.wait_out_delay();
        assert!(disabled(&b, "Trust"), "before: {before}");
        assert_eq!(b.workbench.next_deadline(), None, "no timer to wait for");
        // Its repeats keep it down.
        b.send(&InputEvent::KeyDown {
            key: Key::LeftShift,
            modifiers: Modifiers::SHIFT,
            repeat: true,
        });
        assert!(disabled(&b, "Trust"), "before: {before}");
        b.send(&InputEvent::KeyUp {
            key: Key::LeftShift,
            modifiers: Modifiers::NONE,
        });
        assert!(!disabled(&b, "Trust"), "before: {before}");
    }
}

#[test]
fn the_window_losing_focus_forgets_the_keys_held() {
    let mut b = bench();
    b.send(&key_down(Key::LeftShift, Modifiers::SHIFT));
    ask_trust(&mut b);
    // Its release goes to the window that has focus now.
    b.send(&InputEvent::FocusLost);
    b.wait_out_delay();
    assert!(!disabled(&b, "Trust"));
}

#[test]
fn in_the_save_question_s_delay_keys_and_presses_can_only_cancel() {
    let mut b = bench();
    let (id, path, _) = asked(&mut b);
    assert!(disabled(&b, "In place"));
    assert!(disabled(&b, "New file"));
    assert!(!disabled(&b, "Cancel"));
    assert!(b.press(Role::Button, "In place").is_empty());
    assert!(b.press(Role::Button, "New file").is_empty());
    assert!(b.workbench.dialog().is_some());
    // Tab reaches Cancel alone, which Space presses.
    let cancel = b.node(Role::Button, "Cancel").id;
    for _ in 0..3 {
        b.plain(Key::Tab);
        assert_eq!(b.tree.focused(), Some(cancel));
    }
    let answer = b.plain(Key::Space);
    assert!(
        matches!(answer.as_slice(), [Request::Save(SaveAnswer::Cancel { buffer })] if *buffer == id),
        "{answer:?}"
    );
    assert_eq!(fs::read(&path).expect("read"), b"old");
}

#[test]
fn ctrl_s_asks_the_owner_to_save_the_focused_editor_s_buffer() {
    let mut b = bench();
    assert!(b.ctrl(Key::S).is_empty(), "no editor, nothing to save");
    let id = b.open("main.rs", "fn main() {}\n");
    let requests = b.ctrl(Key::S);
    assert!(
        matches!(requests.as_slice(), [Request::SaveFile(saved)] if *saved == id),
        "{requests:?}"
    );
    assert_eq!(
        (
            Command::Save.id(),
            Command::Save.title(),
            Command::Save.group()
        ),
        ("file.save", "File: Save", None)
    );
    assert_eq!(Command::from_id("file.save"), Some(Command::Save));
    assert_eq!(Command::ALL.last(), Some(&Command::Save));
}

#[test]
fn save_takes_the_active_group_s_editor_when_no_editor_has_focus() {
    let mut b = bench();
    let id = b.open("main.rs", "x");
    b.press(Role::Tab, "Search");
    assert!(!b.focused(0));
    let request = b
        .workbench
        .run(&mut b.tree, &b.buffers, Command::Save)
        .expect("runs");
    assert!(
        matches!(request, Some(Request::SaveFile(saved)) if saved == id),
        "{request:?}"
    );
}

#[test]
fn the_title_strip_names_the_open_folder_as_it_is() {
    let mut b = bench();
    let strip = |b: &Bench| {
        b.tree
            .widget::<TitleStrip>(b.workbench.shell().title())
            .expect("the title strip")
            .workspace()
            .to_string()
    };
    assert_eq!(strip(&b), NO_FOLDER.to_uppercase());
    b.open_folder();
    assert_eq!(strip(&b), "project");
    b.workbench
        .shell_mut()
        .set_folder(&mut b.tree, Some("Cargo Bay"))
        .expect("set");
    assert_eq!(strip(&b), "Cargo Bay", "user content keeps its case");
    b.workbench
        .shell_mut()
        .set_folder(&mut b.tree, None)
        .expect("set");
    assert_eq!(strip(&b), NO_FOLDER.to_uppercase());
}

#[test]
fn the_session_holds_each_group_s_editors_and_restores_to_itself() {
    let mut b = bench();
    assert!(
        b.workbench
            .session(&b.tree, &b.buffers)
            .expect("made")
            .is_none(),
        "no folder, no session"
    );
    b.open_folder();
    let a = b.open("a.rs", "one\ntwo\n");
    let one = b
        .workbench
        .session(&b.tree, &b.buffers)
        .expect("made")
        .expect("a folder is open");
    assert_eq!(one.folder, b.scratch.project());
    assert!(matches!(&one.layout, Layout::Group(group) if group.editors.len() == 1));
    b.plain(Key::Down);
    b.ctrl(Key::Backslash);
    let c = b.open("c.rs", "three\n");
    let session = b
        .workbench
        .session(&b.tree, &b.buffers)
        .expect("made")
        .expect("a folder is open");
    assert_eq!(session.active_group, 1);
    let Layout::Split(split) = &session.layout else {
        panic!("{session:?}")
    };
    assert_eq!(split.axis, Axis::Row);
    assert_eq!(split.panes.len(), 2);
    assert!(split.panes.iter().all(|pane| pane.weight == 1.0));
    let path = |id: BufferId| b.buffers.get(id).expect("open").path().to_path_buf();
    let groups = session.groups();
    let paths: Vec<Vec<PathBuf>> = groups
        .iter()
        .map(|group| group.editors.iter().map(|e| e.path.clone()).collect())
        .collect();
    assert_eq!(paths, [vec![path(a)], vec![path(a), path(c)]]);
    assert_eq!((groups[0].active, groups[1].active), (0, 1));
    assert_eq!(
        groups[0].editors[0].selection,
        Selection::new(Cursor::new(4, 4), [])
    );
    b.workbench
        .restore(&mut b.tree, &b.buffers, &session)
        .expect("restores");
    b.frame();
    assert_eq!(
        b.workbench.session(&b.tree, &b.buffers).expect("made"),
        Some(session),
        "a session restores to itself"
    );
}

#[test]
fn a_toast_shows_hidden_characters_as_replacement_characters_and_its_close_closes_it() {
    let mut b = bench();
    let toast = b
        .workbench
        .notify(
            &mut b.tree,
            ToastKind::Error,
            "`invoice\u{202E}fdp.exe` did not open",
        )
        .expect("shown");
    b.frame();
    assert_eq!(Toast::toasts(&b.tree), [toast]);
    let shown = b.access().into_iter().find(|node| node.id == toast);
    assert_eq!(
        shown.map(|node| node.name),
        Some("`invoice\u{FFFD}fdp.exe` did not open".to_string())
    );
    let close = Toast::close_button(&b.tree, toast).expect("a close control");
    let at = center(b.tree.bounds(close).expect("laid out"));
    b.click(at);
    assert_eq!(Toast::toasts(&b.tree), [], "the close closes it");
    assert!(
        b.workbench
            .notify(&mut b.tree, ToastKind::Info, "  ")
            .is_err(),
        "a toast is named by its text"
    );
}

#[test]
fn editor_settings_reach_every_editor_open_and_opened() {
    let mut b = bench();
    assert_eq!(
        b.workbench.editor_settings(),
        EditorSettings {
            soft_wrap: false,
            tab_size: 4
        }
    );
    assert_eq!(EditorSettings::default(), b.workbench.editor_settings());
    b.open("a.rs", "x\n");
    let settings = EditorSettings {
        soft_wrap: true,
        tab_size: 2,
    };
    b.workbench
        .set_editor_settings(&mut b.tree, settings)
        .expect("set");
    b.frame();
    let check = |b: &Bench, group: usize| {
        let editor = b.workbench.shown(group).expect("an editor");
        assert_eq!(editor.tab_size(), 2, "group {group}");
        assert!(
            editor.view().wrap(&b.tree).expect("a view"),
            "group {group}"
        );
    };
    check(&b, 0);
    b.open("b.rs", "y\n");
    check(&b, 0);
    b.plain(Key::Tab);
    assert_eq!(b.text(0), "  y\n", "Tab's two spaces");
    b.ctrl(Key::Backslash);
    check(&b, 1);
    for (asked, kept) in [(0, 1), (17, 16), (16, 16), (1, 1)] {
        b.workbench
            .set_editor_settings(
                &mut b.tree,
                EditorSettings {
                    soft_wrap: false,
                    tab_size: asked,
                },
            )
            .expect("set");
        assert_eq!(b.workbench.editor_settings().tab_size, kept, "{asked}");
        assert_eq!(b.workbench.shown(0).expect("an editor").tab_size(), kept);
    }
}

#[test]
fn the_close_question_names_the_unsaved_files_and_answers_close_or_cancel() {
    let mut b = bench();
    b.open_folder();
    b.open("src/a.rs", "a\n");
    b.typed("x");
    b.open("b.rs", "b\n");
    let asked = b
        .workbench
        .ask_close(&mut b.tree, &b.buffers, b.now)
        .expect("asks");
    assert!(asked.is_none(), "no dialog was open");
    b.frame();
    assert!(b.workbench.asks_close());
    let dialog = dialog_node(&b);
    assert_eq!(dialog.name, CLOSE_TITLE);
    assert_eq!(dialog.value.as_deref(), Some(CLOSE_TEXT));
    assert!(dialog.modal && dialog.focused);
    let src_a = Path::new("src").join("a.rs").to_string_lossy().into_owned();
    assert_eq!(
        dialog_labels(&b),
        [src_a],
        "the modified file alone, from the folder"
    );
    assert!(b.node(Role::Button, "Close anyway").disabled);
    assert!(b.press(Role::Button, "Close anyway").is_empty(), "not yet");
    let answer = b.plain(Key::Escape);
    assert!(
        matches!(answer.as_slice(), [Request::Close(CloseAnswer::Cancel)]),
        "{answer:?}"
    );
    assert!(!b.workbench.asks_close());
    assert!(b.workbench.dialog().is_none());

    b.workbench
        .ask_close(&mut b.tree, &b.buffers, b.now)
        .expect("asks");
    b.frame();
    let answer = b.press(Role::Button, "Cancel");
    assert!(
        matches!(answer.as_slice(), [Request::Close(CloseAnswer::Cancel)]),
        "{answer:?}"
    );

    b.workbench
        .ask_close(&mut b.tree, &b.buffers, b.now)
        .expect("asks");
    b.frame();
    b.wait_out_delay();
    assert!(!b.node(Role::Button, "Close anyway").disabled);
    let answer = b.press(Role::Button, "Close anyway");
    assert!(
        matches!(answer.as_slice(), [Request::Close(CloseAnswer::Close)]),
        "{answer:?}"
    );
    assert!(!b.workbench.asks_close());
}

#[test]
fn a_dialog_open_closes_declined_when_the_close_question_opens() {
    let mut b = bench();
    b.workbench
        .ask_trust(
            &mut b.tree,
            Path::new("/srv/project"),
            &Verdict::Allowed(Vec::new()),
            b.now,
        )
        .expect("asks");
    let closed = b
        .workbench
        .ask_close(&mut b.tree, &b.buffers, b.now)
        .expect("asks");
    assert!(
        matches!(closed, Some(Request::Trust(TrustAnswer::Decline))),
        "{closed:?}"
    );
    assert!(b.workbench.asks_close());
}

// Find and replace in a file (M4.16, ADR-0088).

/// A list of one range: `[a..b]` would read to clippy as a range meant to
/// be a list of its numbers.
fn only(range: Range<usize>) -> Vec<Range<usize>> {
    vec![range]
}

const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;

#[test]
fn ctrl_f_seeds_the_word_at_the_caret_paints_every_match_and_selects_the_one_there() {
    let mut b = bench();
    b.open("main.rs", "alpha beta\nalphabet alpha\n");
    assert_eq!(
        b.workbench.find_widget(0),
        None,
        "built the first time it opens"
    );
    b.plain(Key::Right);
    b.plain(Key::Right);
    assert!(
        b.ctrl(Key::F).is_empty(),
        "its search comes from `searches`"
    );
    assert!(b.workbench.find_open(0));
    let widget = b.widget(0);
    assert!(b.shows(Role::Group, "Find"));
    assert_eq!(b.field(widget.field), "alpha", "the word the caret is in");
    assert_eq!(b.tree.focused(), Some(widget.field));
    assert!(b.hidden(widget.replace_row), "no replace row for Ctrl+F");
    assert_eq!(b.matches(0), [], "nothing until the search comes back");
    assert_eq!(b.search(), 1);
    assert_eq!(b.matches(0), [0..5, 11..16, 20..25], "inside a word too");
    assert_eq!(b.cursor(0), Cursor::new(0, 5), "the match the caret was in");
    assert_eq!(b.count(0), "1 of 3");
    assert_eq!(b.search(), 0, "nothing more is due");
    // The panel floats over the editor at the top right of the group.
    let panel = b.tree.bounds(widget.root).expect("laid out");
    let group = b.group_bounds(0);
    let editor = b.workbench.shown(0).expect("an editor").view();
    let text = b.tree.bounds(editor.text_node()).expect("laid out");
    assert!(
        panel.x > group.x && panel.right() <= group.right(),
        "{panel:?} in {group:?}"
    );
    assert_eq!(panel.y, text.y, "at the top of the text");
    let bar = b
        .tree
        .bounds(editor.scroll_bar(cargobay_ui::layout::Axis::Vertical));
    assert_eq!(
        Some(panel.right()),
        bar.map(|bar| bar.x),
        "left of the scrollbar"
    );
}

#[test]
fn each_toggle_changes_the_matches_by_its_key_and_by_its_chip() {
    let mut b = bench();
    b.open("notes.txt", "Word word wordy WORD w0rd\n");
    b.ctrl(Key::F);
    b.search();
    let widget = b.widget(0);
    assert_eq!(b.field(widget.field), "Word");
    let every = [0..4, 5..9, 10..14, 16..20];
    assert_eq!(b.matches(0), every, "case ignored, inside words too");
    // Match case: Alt+C, and its chip.
    b.key(Key::C, ALT);
    b.search();
    assert!(b.chip(widget.match_case));
    assert_eq!(b.matches(0), only(0..4));
    b.press(Role::ToggleButton, "Case");
    b.search();
    assert!(!b.chip(widget.match_case));
    assert_eq!(b.matches(0), every);
    // Whole word: Alt+W, and its chip.
    b.key(Key::W, ALT);
    b.search();
    assert!(b.chip(widget.whole_word));
    assert_eq!(b.matches(0), [0..4, 5..9, 16..20], "not inside `wordy`");
    b.press(Role::ToggleButton, "Word");
    b.search();
    assert!(!b.chip(widget.whole_word));
    assert_eq!(b.matches(0), every);
    // The regular expression toggle: Alt+R, and its chip. From the
    // widget, Ctrl+F keeps the query and selects it, to type over.
    b.ctrl(Key::F);
    assert_eq!(b.tree.focused(), Some(widget.field));
    b.typed("w.rd");
    b.search();
    assert_eq!(b.field(widget.field), "w.rd");
    assert_eq!(b.matches(0), [], "a dot is a dot");
    assert_eq!(b.count(0), "No results");
    b.key(Key::R, ALT);
    b.search();
    assert!(b.chip(widget.regex));
    assert_eq!(b.matches(0), [0..4, 5..9, 10..14, 16..20, 21..25]);
    b.press(Role::ToggleButton, "Regex");
    b.search();
    assert!(!b.chip(widget.regex));
    assert_eq!(b.matches(0), []);
    // The palette runs them too.
    let ran = b
        .workbench
        .run_find(
            &mut b.tree,
            &b.buffers,
            cargobay_editor::workbench::FindCommand::ToggleRegex,
            &METRICS,
        )
        .expect("runs");
    assert!(ran.is_none());
    b.search();
    assert!(b.chip(widget.regex));
    assert_eq!(b.matches(0).len(), 5);
}

#[test]
fn enter_shift_enter_f3_shift_f3_and_the_buttons_step_through_the_matches_wrapping() {
    let mut b = bench();
    b.open("main.rs", "one two one two one\n");
    b.ctrl(Key::F);
    b.search();
    assert_eq!(b.matches(0), [0..3, 8..11, 16..19]);
    assert_eq!(b.cursor(0), Cursor::new(0, 3));
    // Enter and Shift+Enter in the field.
    b.plain(Key::Enter);
    assert_eq!(b.cursor(0), Cursor::new(8, 11));
    assert_eq!(b.count(0), "2 of 3");
    b.key(Key::Enter, SHIFT);
    assert_eq!(b.cursor(0), Cursor::new(0, 3));
    b.key(Key::Enter, SHIFT);
    assert_eq!(b.cursor(0), Cursor::new(16, 19), "wrapped to the last");
    assert_eq!(b.count(0), "3 of 3");
    // F3 and Shift+F3.
    b.plain(Key::F3);
    assert_eq!(b.cursor(0), Cursor::new(0, 3), "wrapped to the first");
    b.key(Key::F3, SHIFT);
    assert_eq!(b.cursor(0), Cursor::new(16, 19));
    // The buttons.
    b.press(Role::Button, "Next");
    assert_eq!(b.cursor(0), Cursor::new(0, 3));
    b.press(Role::Button, "Previous");
    assert_eq!(b.cursor(0), Cursor::new(16, 19));
    // From the editor, F3 and Shift+F3 step the same.
    b.ctrl(Key::Digit1);
    assert!(b.focused(0));
    b.plain(Key::F3);
    assert_eq!(b.cursor(0), Cursor::new(0, 3));
    b.key(Key::F3, SHIFT);
    assert_eq!(b.cursor(0), Cursor::new(16, 19));
    assert!(b.focused(0), "focus stays in the editor");
    // A caret between matches: the next one after it, and the one before.
    b.plain(Key::Home);
    b.plain(Key::Right);
    b.plain(Key::Right);
    b.plain(Key::Right);
    b.plain(Key::Right);
    assert_eq!(b.cursor(0), Cursor::new(4, 4));
    assert_eq!(b.count(0), "? of 3");
    b.plain(Key::F3);
    assert_eq!(b.cursor(0), Cursor::new(8, 11));
}

#[test]
fn replace_expands_groups_replaces_the_selected_match_and_selects_the_next() {
    let mut b = bench();
    b.open("config.txt", "width=80\nheight=24\n");
    b.ctrl(Key::H);
    let widget = b.widget(0);
    assert!(!b.hidden(widget.replace_row));
    assert_eq!(b.field(widget.field), "width");
    assert_eq!(
        b.tree.focused(),
        Some(widget.replace_field),
        "Ctrl+H with a query goes to the replacement"
    );
    b.key(Key::R, ALT);
    b.ctrl(Key::F);
    assert!(
        !b.hidden(widget.replace_row),
        "Ctrl+F keeps the replace row"
    );
    b.typed(r"(?P<key>\w+)=(\d+)");
    b.search();
    assert_eq!(b.matches(0), [0..8, 9..18]);
    assert_eq!(b.cursor(0), Cursor::new(0, 8));
    b.ctrl(Key::H);
    assert_eq!(b.tree.focused(), Some(widget.replace_field));
    b.typed("$2=${key}$$");
    // Enter in the replacement's field replaces the selected match.
    let requests = b.plain(Key::Enter);
    assert_eq!(b.replace(requests), [true]);
    assert_eq!(b.text(0), "80=width$\nheight=24\n");
    assert_eq!(b.matches(0), only(10..19));
    assert_eq!(b.cursor(0), Cursor::new(10, 19), "the next match");
    // Ctrl+Shift+1 too.
    let requests = b.key(Key::Digit1, Modifiers::CTRL.union(SHIFT));
    assert_eq!(b.replace(requests), [true]);
    assert_eq!(b.text(0), "80=width$\n24=height$\n");
    assert_eq!(b.matches(0), []);
    assert_eq!(b.count(0), "No results");
    // With the selection on no match, Replace selects the next one.
    b.ctrl(Key::F);
    b.typed("=");
    b.key(Key::R, ALT);
    b.search();
    assert_eq!(b.matches(0), [2..3, 12..13]);
    b.ctrl(Key::Digit1);
    b.plain(Key::Home);
    let requests = b.press(Role::Button, "Replace");
    assert!(requests.is_empty(), "nothing to replace: {requests:?}");
    assert_eq!(b.cursor(0), Cursor::new(2, 3));
    // A literal replacement is its text: `$1` stays.
    let requests = b.press(Role::Button, "Replace");
    assert_eq!(b.replace(requests), [true]);
    assert_eq!(b.text(0), "80$2=${key}$$width$\n24=height$\n");
}

#[test]
fn replace_all_replaces_every_match_as_one_undo_step() {
    let mut b = bench();
    b.open("main.rs", "let a = a + a;\n");
    b.ctrl(Key::F);
    b.typed("a");
    b.key(Key::W, ALT);
    b.search();
    assert_eq!(b.matches(0), [4..5, 8..9, 12..13]);
    b.ctrl(Key::H);
    b.typed("value");
    let requests = b.press(Role::Button, "Replace all");
    assert_eq!(b.replace(requests), [true]);
    let replaced = "let value = value + value;\n";
    assert_eq!(b.text(0), replaced);
    assert_eq!(b.matches(0), [], "no `a` alone is left");
    // One undo step brings every one back, and one redo replaces them
    // again.
    b.ctrl(Key::Digit1);
    b.ctrl(Key::Z);
    assert_eq!(b.text(0), "let a = a + a;\n");
    b.key(Key::Z, Modifiers::CTRL.union(SHIFT));
    assert_eq!(b.text(0), replaced);
    // Ctrl+Alt+Enter replaces them all too.
    b.ctrl(Key::Z);
    b.search();
    assert_eq!(b.matches(0), [4..5, 8..9, 12..13]);
    let requests = b.key(Key::Enter, Modifiers::CTRL.union(ALT));
    assert_eq!(b.replace(requests), [true]);
    assert_eq!(b.text(0), replaced);
    b.ctrl(Key::Z);
    assert_eq!(b.text(0), "let a = a + a;\n", "one step");
}

#[test]
fn a_search_or_replacement_for_an_older_version_of_the_buffer_is_dropped() {
    let mut b = bench();
    let id = b.open("main.rs", "abc abc\n");
    b.ctrl(Key::F);
    let requests = b
        .workbench
        .searches(&mut b.tree, &b.buffers)
        .expect("searches");
    let [Request::Find(job)] = <[Request; 1]>::try_from(requests).expect("one search") else {
        panic!("a search");
    };
    let asked = job.version();
    assert_eq!(job.buffer(), id);
    // An edit while it runs.
    b.ctrl(Key::Digit1);
    b.typed("x");
    assert_ne!(b.buffers.get(id).expect("open").version(), asked);
    let done = job.run();
    assert_eq!(done.matches(), [0..3, 4..7]);
    assert_eq!(done.version(), asked);
    let used = b
        .workbench
        .finish_find(&mut b.tree, &b.buffers, done, &METRICS)
        .expect("checked");
    assert!(!used, "a result for an older version is dropped");
    assert_eq!(b.matches(0), [], "nothing painted");
    // The search for the version there is now is used.
    assert_eq!(b.search(), 1);
    assert_eq!(b.matches(0), [1..4, 5..8]);
    // A replacement too.
    b.ctrl(Key::H);
    b.typed("z");
    let requests = b.press(Role::Button, "Replace all");
    let [Request::Replace(job)] = <[Request; 1]>::try_from(requests).expect("one job") else {
        panic!("a replacement");
    };
    b.ctrl(Key::Digit1);
    b.plain(Key::End);
    b.typed("y");
    let done = job.run();
    assert_eq!(done.edits().len(), 2);
    let used = b
        .workbench
        .finish_replace(&mut b.tree, &mut b.buffers, done, b.now, &METRICS)
        .expect("checked");
    assert!(!used, "a replacement for an older version is dropped");
    assert_eq!(b.text(0), "xabc abcy\n");
}

#[test]
fn a_newer_search_stops_the_one_before_whose_result_is_dropped() {
    let mut b = bench();
    b.open("main.rs", "abc abd\n");
    b.ctrl(Key::F);
    let first = b
        .workbench
        .searches(&mut b.tree, &b.buffers)
        .expect("searches");
    b.typed("abd");
    let second = b
        .workbench
        .searches(&mut b.tree, &b.buffers)
        .expect("searches");
    let (Ok([Request::Find(first)]), Ok([Request::Find(second)])) = (
        <[Request; 1]>::try_from(first),
        <[Request; 1]>::try_from(second),
    ) else {
        panic!("one search each");
    };
    assert_ne!(first.id(), second.id());
    let stopped = first.run();
    assert_eq!(stopped.matches(), [], "stopped before it read a chunk");
    let used = b
        .workbench
        .finish_find(&mut b.tree, &b.buffers, stopped, &METRICS)
        .expect("checked");
    assert!(!used, "no longer waited for");
    let done = second.run();
    assert!(
        b.workbench
            .finish_find(&mut b.tree, &b.buffers, done, &METRICS)
            .expect("shown")
    );
    assert_eq!(b.matches(0), only(4..7));
    assert_eq!(b.search(), 0, "nothing more is due");
}

#[test]
fn escape_and_close_close_find_clear_its_matches_and_give_focus_back_to_the_editor() {
    let mut b = bench();
    b.open("main.rs", "one one\n");
    b.ctrl(Key::F);
    b.search();
    let widget = b.widget(0);
    assert_eq!(b.matches(0), [0..3, 4..7]);
    // Escape in the field.
    b.plain(Key::Escape);
    assert!(!b.workbench.find_open(0));
    assert!(b.hidden(widget.root));
    assert!(!b.shows(Role::Group, "Find"));
    assert_eq!(b.matches(0), []);
    assert!(b.focused(0));
    assert_eq!(b.cursor(0), Cursor::new(0, 3), "the match stays selected");
    // Escape in the editor closes find before it does anything else.
    b.ctrl(Key::F);
    b.search();
    assert_eq!(b.matches(0), [0..3, 4..7]);
    b.ctrl(Key::Digit1);
    b.plain(Key::Escape);
    assert!(!b.workbench.find_open(0));
    assert_eq!(b.matches(0), []);
    assert_eq!(b.cursor(0), Cursor::new(0, 3), "the selection stays");
    b.plain(Key::Escape);
    assert_eq!(
        b.cursor(0),
        Cursor::new(3, 3),
        "then Escape is the editor's"
    );
    // The Close button.
    b.ctrl(Key::F);
    b.press(Role::Button, "Close");
    assert!(!b.workbench.find_open(0));
    assert!(b.focused(0));
    // Closed, it asks for no search.
    b.typed("x");
    let requests = b
        .workbench
        .searches(&mut b.tree, &b.buffers)
        .expect("searches");
    assert!(requests.is_empty(), "{requests:?}");
    // It opens again with its query.
    b.ctrl(Key::F);
    assert!(b.workbench.find_open(0));
    assert_eq!(b.widget(0), widget, "the same panel");
}

#[test]
fn find_follows_the_editor_its_group_shows_and_keeps_its_query() {
    let mut b = bench();
    let a = b.open("a.txt", "x1 x2\n");
    b.open("b.txt", "y x3 x4 x5\n");
    b.ctrl(Key::F);
    b.typed("x");
    b.search();
    let widget = b.widget(0);
    assert_eq!(b.matches(0), [2..3, 5..6, 8..9]);
    let shown = b.workbench.shown(0).expect("an editor").view();
    // The group shows a.txt: b.txt's editor paints no matches, and a.txt's
    // gets a search of its own, with the same query.
    assert!(b.workbench.open(&mut b.tree, &b.buffers, a).expect("shows"));
    b.frame();
    assert_eq!(shown.highlights(&b.tree).expect("its matches"), []);
    assert_eq!(b.search(), 1);
    assert_eq!(b.matches(0), [0..1, 3..4]);
    assert_eq!(b.field(widget.field), "x", "the query is kept");
    assert_eq!(b.count(0), "? of 2", "the selection stays where it was");
    // Split: the group's views are built again, and its matches with them;
    // the new group's widget is closed.
    b.ctrl(Key::Backslash);
    assert_eq!(b.workbench.group_count(), 2);
    assert!(b.workbench.find_open(0));
    assert!(!b.workbench.find_open(1));
    assert_eq!(b.search(), 1);
    assert_eq!(b.matches(0), [0..1, 3..4]);
    assert_eq!(b.matches(1), [], "a closed widget paints nothing");
    assert_eq!(b.widget(0), widget, "the same panel");
    // A regular expression the engine refuses asks for no search.
    b.ctrl(Key::Digit1);
    b.ctrl(Key::F);
    b.typed("(");
    b.key(Key::R, ALT);
    assert_eq!(b.search(), 0);
    assert_eq!(b.matches(0), []);
    assert_eq!(b.count(0), INVALID_PATTERN);
    // Closing the group whose widget is open closes its panel.
    let tabs = b.workbench.tabs(0).expect("a tab strip");
    b.tree.set_focus(tabs, true).expect("focuses");
    b.plain(Key::Delete);
    b.plain(Key::Delete);
    assert_eq!(b.workbench.group_count(), 1);
    assert!(
        !b.tree.contains(widget.root),
        "the panel is gone with its group"
    );
}

#[test]
fn find_keeps_ten_thousand_matches_and_replace_all_goes_on_from_there() {
    let mut b = bench();
    let text = format!("{}\n", "a".repeat(10_005));
    b.open("many.txt", &text);
    b.ctrl(Key::F);
    let widget = b.widget(0);
    assert_eq!(
        b.field(widget.field),
        "",
        "a word past 4,096 bytes seeds nothing"
    );
    b.typed("a");
    b.search();
    assert_eq!(b.matches(0).len(), 10_000);
    assert_eq!(b.matches(0).last(), Some(&(9_999..10_000)));
    assert_eq!(b.count(0), "1 of 10,000+");
    b.ctrl(Key::H);
    b.typed("b");
    let requests = b.press(Role::Button, "Replace all");
    assert_eq!(b.replace(requests), [true]);
    assert_eq!(b.text(0), format!("{}aaaaa\n", "b".repeat(10_000)));
    assert_eq!(
        b.matches(0),
        [
            10_000..10_001,
            10_001..10_002,
            10_002..10_003,
            10_003..10_004,
            10_004..10_005
        ]
    );
    let requests = b.press(Role::Button, "Replace all");
    assert_eq!(b.replace(requests), [true]);
    assert_eq!(b.text(0), format!("{}\n", "b".repeat(10_005)));
    assert_eq!(b.count(0), "No results");
}
