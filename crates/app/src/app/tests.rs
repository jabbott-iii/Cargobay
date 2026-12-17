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

//! The app's tests: a folder opened, trusted or not, files opened, edited
//! and saved, the session saved and restored, the clipboard and closing,
//! the Search view and the file finder, each through the app's own entry
//! points, with the jobs run inline.

use std::fs;
use std::io::Write as _;
use std::ops::ControlFlow;

use cargobay_core::geom::{Point, Size};
use cargobay_core::input::{InputEvent, Key, Modifiers, MouseButton};
use cargobay_editor::workbench::{DIALOG_DELAY, FILES_UNREAD, SEARCH_DELAY, SEARCH_FAILED};
use cargobay_text::Selection as TextSelection;
use cargobay_ui::a11y::{AccessNode, Role};
use cargobay_ui::metrics::FixedMetrics;
use cargobay_ui::widgets::Toast;
use cargobay_workspace::buffers::LARGE_FILE_BYTES;
use cargobay_workspace::folder::{CONFIG_DIR, SETTINGS_FILE};
use cargobay_workspace::session::{self, EditorState, Layout, Scroll};
use cargobay_workspace::settings::{self as layered, Scope};
use cargobay_workspace::trust::{self as trust_mod, Concern, Warning};

use super::*;
use crate::testing::{Scratch, absolute_path};

const METRICS: FixedMetrics = FixedMetrics::DEFAULT;
const SIZE: Size = Size::new(1280.0, 800.0);

/// An app over a scratch folder, its clock, and what it was given.
struct Bench {
    app: App,
    now: Instant,
    scratch: Scratch,
}

impl Bench {
    /// An app with the default settings, a data folder if `data`, and the
    /// scratch's home folder.
    fn new(name: &str, data: bool) -> Self {
        Self::with(Scratch::new(name), data, None)
    }

    /// An app over `scratch`, with the user's settings `user`, if given.
    fn with(scratch: Scratch, data: bool, user: Option<&str>) -> Self {
        let user = user.map(|text| {
            SettingsFile::from_bytes(Scope::User, layered::FILE_NAME, Some(text.as_bytes()))
        });
        let settings = settings::resolve(user.as_ref(), None, Logged::All);
        let dirs = Dirs {
            data: data.then(|| scratch.data()),
            home: Some(scratch.home()),
        };
        let app = App::new(&settings, user, dirs).expect("the app builds");
        let mut bench = Self {
            app,
            now: Instant::now(),
            scratch,
        };
        bench.frame();
        bench
    }

    fn frame(&mut self) {
        let _ = self.app.tree.frame(SIZE, &METRICS);
    }

    /// Runs the jobs queued, and those their results queue, until none is;
    /// a search's results for each file come first, as a worker sends
    /// them.
    fn settle(&mut self) {
        for _ in 0..64 {
            let jobs = self.app.take_jobs();
            if jobs.is_empty() {
                return;
            }
            for job in jobs {
                let mut partial = Vec::new();
                let done = job.run_with(&mut |found| {
                    partial.push(found);
                    ControlFlow::Continue(())
                });
                for done in partial.into_iter().chain([done]) {
                    self.app.finish(done, self.now, &METRICS).expect("finished");
                }
            }
            self.frame();
        }
        panic!("the jobs never settled");
    }

    /// What the status named `name` says, if it shows.
    fn status(&self, name: &str) -> Option<String> {
        self.find(Role::Status, name)
            .map(|node| node.value.unwrap_or_default())
    }

    fn send(&mut self, event: Event) {
        self.app
            .handle(&event, self.now, &METRICS)
            .expect("handled");
        self.frame();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.send(Event::Input(InputEvent::KeyDown {
            key,
            modifiers,
            repeat: false,
        }));
        self.send(Event::Input(InputEvent::KeyUp { key, modifiers }));
    }

    fn ctrl(&mut self, key: Key) {
        self.key(key, Modifiers::CTRL);
    }

    fn typed(&mut self, text: &str) {
        self.send(Event::Input(InputEvent::Text(text.to_string())));
    }

    /// Lets `DIALOG_DELAY` pass, as the main loop does when the deadline
    /// passes (ADR-0079).
    fn wait_out_delay(&mut self) {
        self.now += DIALOG_DELAY;
        self.app.update(self.now).expect("updated");
        self.frame();
    }

    /// The exposed node of `role` named `name`.
    fn find(&self, role: Role, name: &str) -> Option<AccessNode> {
        self.app
            .tree
            .accessibility()
            .nodes()
            .iter()
            .find(|node| node.role == role && node.name == name)
            .cloned()
    }

    /// Clicks the center of the node of `role` named `name`.
    fn press(&mut self, role: Role, name: &str) {
        let node = self
            .find(role, name)
            .unwrap_or_else(|| panic!("no {role:?} named {name:?}"));
        let b = node.bounds;
        let at = Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0);
        for position in [Point::new(at.x, at.y + 40.0), at] {
            self.send(Event::Input(InputEvent::MouseMove {
                position,
                modifiers: Modifiers::NONE,
            }));
        }
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        self.send(Event::Input(InputEvent::MouseDown {
            button,
            position: at,
            modifiers,
        }));
        self.send(Event::Input(InputEvent::MouseUp {
            button,
            position: at,
            modifiers,
        }));
    }

    /// The text of each toast shown, the oldest first.
    fn toasts(&self) -> Vec<String> {
        let snapshot = self.app.tree.accessibility();
        Toast::toasts(&self.app.tree)
            .into_iter()
            .filter_map(|toast| snapshot.get(toast).map(|node| node.name.clone()))
            .collect()
    }

    /// Opens the scratch's project, and runs what that queues.
    fn open_project(&mut self) {
        self.app.open_folder(self.scratch.project());
        self.settle();
    }

    /// The path of `name` in the project.
    fn file(&self, name: &str) -> PathBuf {
        path::canonicalize(self.scratch.project())
            .expect("the project")
            .join(name)
    }

    /// Opens the project's file `name`, as the explorer asks, and runs
    /// what that queues.
    fn open_file(&mut self, name: &str) {
        let path = self.file(name);
        self.app
            .request(Request::Open(path), self.now)
            .expect("asked");
        self.settle();
    }

    /// The text of the buffer of the project's file `name`.
    fn text(&self, name: &str) -> String {
        let id = self.app.buffers.find(&self.file(name)).expect("open");
        self.app.buffers.get(id).expect("open").text().to_string()
    }

    /// The trust store's file.
    fn trust_file(&self) -> PathBuf {
        self.scratch.data().join(trust_mod::FILE_NAME)
    }

    /// Writes the project's settings file.
    fn folder_settings(&self, text: &str) {
        let dir = self.scratch.project().join(CONFIG_DIR);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(SETTINGS_FILE), text).unwrap();
    }

    /// Trusts the project in the store on disk, as a run before did.
    fn grant(&self) {
        let folder = Folder::open(self.scratch.project()).unwrap();
        let mut store = TrustStore::load(&self.scratch.data(), Some(&self.scratch.home()));
        store.trust(&folder).expect("trusted");
    }

    /// Gives the app the project, opened with `verdict` as the check's,
    /// as a worker would.
    fn opened_with(&mut self, verdict: Verdict) {
        let folder = Folder::open(self.scratch.project()).unwrap();
        let store = TrustStore::load(&self.scratch.data(), Some(&self.scratch.home()));
        let settings = crate::jobs::clear_settings(Some(&store), &folder, &verdict);
        let done = Done::Folder(Box::new(FolderDone {
            path: self.scratch.project(),
            result: Ok(OpenedFolder {
                folder,
                store: Some(store),
                verdict,
                session: Ok(None),
                settings,
            }),
        }));
        self.app.finish(done, self.now, &METRICS).expect("finished");
        self.settle();
    }

    fn tab_size(&self) -> usize {
        self.app.workbench.editor_settings().tab_size
    }

    /// Whether `platform` reads a file's links and owners here: where it
    /// cannot (every system but Linux, until macOS's M11.8), a checked
    /// save asks its question, as for a file it knows to be linked.
    fn checks_here(&self) -> bool {
        cargobay_platform::file::metadata(&self.scratch.project()).is_ok()
    }

    /// Answers the save question **New file**, which saves atomically,
    /// where `platform` cannot check and so a checked save asked it.
    fn save_as_new_file_unless_checked(&mut self) {
        if self.checks_here() {
            return;
        }
        assert!(self.app.workbench.dialog().is_some(), "the save question");
        self.wait_out_delay();
        self.press(Role::Button, "New file");
        self.settle();
    }
}

#[test]
fn an_untrusted_folder_opens_with_the_trust_prompt_and_its_settings_unused() {
    let mut b = Bench::new("app-untrusted", true);
    b.folder_settings("editor.tab_size = 2\n");
    b.open_project();
    assert!(b.app.folder.is_some());
    assert!(b.app.workbench.folder().is_some(), "the explorer shows it");
    assert!(b.app.workbench.dialog().is_some(), "the trust prompt");
    assert!(b.find(Role::Button, "Trust").is_some());
    assert!(!b.app.trusted);
    assert_eq!(b.tab_size(), 4, "the folder's settings are not used");
    assert!(b.app.workspace.is_none());
}

#[test]
fn trust_saves_the_grant_and_uses_the_folder_s_settings() {
    let mut b = Bench::new("app-trust", true);
    b.folder_settings("editor.tab_size = 2\n");
    b.open_project();
    b.wait_out_delay();
    b.press(Role::Button, "Trust");
    assert!(b.app.store.is_none(), "a worker has the store");
    b.settle();
    assert!(b.app.trusted);
    assert!(b.app.workbench.dialog().is_none());
    assert_eq!(b.tab_size(), 2);
    let saved = fs::read_to_string(b.trust_file()).expect("the grant was saved");
    let root = b
        .app
        .folder
        .as_ref()
        .unwrap()
        .root()
        .to_string_lossy()
        .into_owned();
    assert!(saved.contains(&root), "{saved}");
    assert!(
        b.app
            .store
            .as_ref()
            .unwrap()
            .is_trusted(b.app.folder.as_ref().unwrap())
    );
}

#[test]
fn escape_leaves_the_folder_untrusted_and_trust_toml_unwritten() {
    let mut b = Bench::new("app-decline", true);
    b.folder_settings("editor.tab_size = 2\n");
    b.open_project();
    b.key(Key::Escape, Modifiers::NONE);
    b.settle();
    assert!(b.app.workbench.dialog().is_none());
    assert!(!b.app.trusted);
    assert_eq!(b.tab_size(), 4);
    assert!(!b.trust_file().exists());
}

#[test]
fn a_trusted_folder_the_check_finds_nothing_about_is_trusted_at_once() {
    let mut b = Bench::new("app-trusted", true);
    b.folder_settings("[editor]\ntab_size = 2\nsoft_wrap = true\n");
    b.grant();
    b.opened_with(Verdict::Allowed(Vec::new()));
    assert!(b.app.trusted);
    assert!(b.app.workbench.dialog().is_none(), "no prompt");
    assert_eq!(
        b.app.workbench.editor_settings(),
        cargobay_editor::workbench::EditorSettings {
            soft_wrap: true,
            tab_size: 2
        }
    );
}

#[test]
fn a_trusted_folder_the_check_now_warns_about_asks_again_and_keeps_its_grant() {
    let mut b = Bench::new("app-rewarn", true);
    b.folder_settings("editor.tab_size = 2\n");
    b.grant();
    let before = fs::read(b.trust_file()).unwrap();
    let warning = Warning {
        folder: b.scratch.project(),
        concern: Concern::OthersWrite,
    };
    b.opened_with(Verdict::Allowed(vec![warning]));
    assert!(b.app.workbench.dialog().is_some(), "the prompt, again");
    assert!(!b.app.trusted, "untrusted until Trust");
    assert_eq!(b.tab_size(), 4);
    b.key(Key::Escape, Modifiers::NONE);
    b.settle();
    assert!(!b.app.trusted);
    assert_eq!(
        fs::read(b.trust_file()).unwrap(),
        before,
        "the grant is kept"
    );
}

#[test]
fn a_trusted_folder_warned_about_is_trusted_again_by_trust() {
    let mut b = Bench::new("app-rewarn-trust", true);
    b.folder_settings("editor.tab_size = 2\n");
    b.grant();
    let warning = Warning {
        folder: b.scratch.project(),
        concern: Concern::OthersWrite,
    };
    b.opened_with(Verdict::Allowed(vec![warning]));
    b.wait_out_delay();
    b.press(Role::Button, "Trust");
    b.settle();
    assert!(b.app.trusted);
    assert_eq!(b.tab_size(), 2);
}

#[test]
fn the_home_folder_opens_untrusted_with_the_prompt_that_refuses() {
    let mut b = Bench::new("app-home", true);
    b.app.open_folder(b.scratch.home());
    b.settle();
    assert!(b.app.workbench.dialog().is_some());
    assert!(b.find(Role::Button, "Trust").is_none(), "nothing to trust");
    assert!(!b.app.trusted);
}

#[test]
fn with_no_data_folder_the_folder_opens_untrusted_with_a_warning() {
    let mut b = Bench::new("app-no-data", false);
    b.folder_settings("editor.tab_size = 2\n");
    b.open_project();
    assert!(
        b.app.workbench.dialog().is_none(),
        "no prompt: nothing to save"
    );
    assert!(!b.app.trusted);
    assert_eq!(b.tab_size(), 4);
    let toasts = b.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert!(
        toasts[0].starts_with("The folder opens untrusted"),
        "{toasts:?}"
    );
    // And **Trust**, were it asked for, says it cannot.
    b.app
        .request(Request::Trust(TrustAnswer::Trust), b.now)
        .unwrap();
    b.frame();
    assert!(b.app.take_jobs().is_empty());
    assert!(b.toasts()[1].starts_with("The folder was not trusted"));
}

#[test]
fn a_folder_that_does_not_open_says_why() {
    let mut b = Bench::new("app-missing", true);
    b.app.open_folder(b.scratch.project().join("missing"));
    b.settle();
    assert!(b.app.folder.is_none());
    assert!(b.app.workbench.dialog().is_none());
    let toasts = b.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert!(
        toasts[0].starts_with("The folder `") && toasts[0].contains("missing` did not open: "),
        "{toasts:?}"
    );
}

#[test]
fn a_file_edited_and_saved_with_ctrl_s_round_trips() {
    let mut b = Bench::new("app-save", false);
    fs::write(b.scratch.project().join("notes.md"), "hello\n").unwrap();
    b.open_project();
    b.open_file("notes.md");
    assert_eq!(b.text("notes.md"), "hello\n");
    b.typed("Say ");
    assert_eq!(b.text("notes.md"), "Say hello\n");
    b.ctrl(Key::S);
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Save(_)]), "{jobs:?}");
    for job in jobs {
        let done = job.run();
        b.app.finish(done, b.now, &METRICS).unwrap();
    }
    b.frame();
    b.save_as_new_file_unless_checked();
    assert_eq!(
        fs::read_to_string(b.file("notes.md")).unwrap(),
        "Say hello\n"
    );
    let id = b.app.buffers.find(&b.file("notes.md")).unwrap();
    assert!(!b.app.buffers.get(id).unwrap().is_modified());
    assert!(
        b.toasts().len() == 1,
        "only the untrusted warning: {:?}",
        b.toasts()
    );
}

#[test]
fn a_save_that_would_split_a_hard_link_asks_and_writes_in_place() {
    let mut b = Bench::new("app-link", false);
    let file = b.scratch.project().join("linked.md");
    fs::write(&file, "one\n").unwrap();
    let link = b.scratch.home().join("link.md");
    fs::hard_link(&file, &link).unwrap();
    b.open_project();
    b.open_file("linked.md");
    b.typed("Two, ");
    b.ctrl(Key::S);
    b.settle();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "one\n",
        "nothing written"
    );
    assert!(b.app.workbench.dialog().is_some(), "the save question");
    b.wait_out_delay();
    b.press(Role::Button, "In place");
    b.settle();
    assert_eq!(fs::read_to_string(&file).unwrap(), "Two, one\n");
    assert_eq!(
        fs::read_to_string(&link).unwrap(),
        "Two, one\n",
        "the link too"
    );
    if b.checks_here() {
        let links = cargobay_platform::file::metadata(&file).unwrap().links;
        assert_eq!(links, 2, "still linked");
    }
    assert!(b.app.workbench.dialog().is_none());
}

#[test]
fn closing_waits_for_a_write_in_place_past_its_wait() {
    let mut b = Bench::new("app-in-place", false);
    let file = b.scratch.project().join("linked.md");
    fs::write(&file, "one\n").unwrap();
    let link = b.scratch.home().join("link.md");
    fs::hard_link(&file, &link).unwrap();
    b.open_project();
    b.open_file("linked.md");
    b.typed("Two, ");
    b.ctrl(Key::S);
    b.settle();
    b.wait_out_delay();
    b.press(Role::Button, "In place");
    let writes = b.app.take_jobs();
    assert!(matches!(writes[..], [Job::Save(_)]), "{writes:?}");
    b.app.close(b.now).unwrap();
    b.frame();
    b.wait_out_delay();
    b.press(Role::Button, "Close anyway");
    assert!(b.app.quitting.is_some(), "closing");
    let later = b.now + SHUTDOWN_WAIT + Duration::from_secs(60);
    assert!(
        !b.app.finished(later),
        "a write in place is waited for past the wait"
    );
    for job in writes {
        let done = job.run();
        b.app.finish(done, b.now, &METRICS).unwrap();
    }
    assert!(
        b.app.finished(b.now + SHUTDOWN_WAIT),
        "the session's save is not"
    );
    assert_eq!(fs::read_to_string(&link).unwrap(), "Two, one\n");
}

#[test]
fn a_write_in_place_that_panicked_is_no_longer_waited_for() {
    let mut b = Bench::new("app-in-place-panic", false);
    let file = b.scratch.project().join("linked.md");
    fs::write(&file, "one\n").unwrap();
    fs::hard_link(&file, b.scratch.home().join("link.md")).unwrap();
    b.open_project();
    b.open_file("linked.md");
    b.typed("Two, ");
    b.ctrl(Key::S);
    b.settle();
    b.wait_out_delay();
    b.press(Role::Button, "In place");
    let writes = b.app.take_jobs();
    let [Job::Save(write)] = &writes[..] else {
        panic!("{writes:?}")
    };
    let id = write.id();
    b.app.close(b.now).unwrap();
    b.frame();
    b.wait_out_delay();
    b.press(Role::Button, "Close anyway");
    let later = b.now + SHUTDOWN_WAIT;
    assert!(!b.app.finished(later));
    b.app
        .finish(Done::Panicked(Kind::Save(id)), b.now, &METRICS)
        .unwrap();
    assert!(b.app.finished(later), "nothing is left to wait for");
}

#[test]
fn a_restored_file_whose_real_path_is_outside_the_folder_is_left_out() {
    let b = Bench::new("app-restore-outside", false);
    fs::write(b.scratch.project().join("in.md"), "in\n").unwrap();
    let folder = Folder::open(b.scratch.project()).unwrap();
    let job = b.app.buffers.open(b.file("in.md"));
    // Its real path is outside the root it is checked against, as a
    // link out of the folder's would be.
    let root = folder.root().join("elsewhere");
    fs::create_dir(&root).unwrap();
    let done = Job::Restore(job, root).run();
    assert!(
        matches!(&done, Done::Outside(path) if *path == b.file("in.md")),
        "{done:?}"
    );
    assert_eq!(b.app.buffers.iter().count(), 0, "nothing was read");
}

#[test]
fn a_large_file_opens_read_only_and_says_so() {
    let mut b = Bench::new("app-large", false);
    let mut text = b"line\n".repeat(usize::try_from(LARGE_FILE_BYTES / 5).unwrap() + 1);
    text.truncate(usize::try_from(LARGE_FILE_BYTES).unwrap() + 1);
    fs::write(b.scratch.project().join("big.log"), &text).unwrap();
    b.open_project();
    b.open_file("big.log");
    let id = b.app.buffers.find(&b.file("big.log")).unwrap();
    assert_eq!(
        b.app.buffers.get(id).unwrap().read_only(),
        Some(ReadOnly::Large)
    );
    let toasts = b.toasts();
    assert_eq!(
        toasts.last().map(String::as_str),
        Some("`big.log` opened, but it is larger than 16 MiB, so it is read-only.")
    );
    b.typed("x");
    assert!(
        !b.app.buffers.get(id).unwrap().is_modified(),
        "edits are refused"
    );
    b.ctrl(Key::S);
    assert!(b.app.take_jobs().is_empty());
    assert_eq!(
        b.toasts().last().map(String::as_str),
        Some("`big.log` was not saved: it is larger than 16 MiB, so it is read-only.")
    );
}

#[test]
fn a_file_that_does_not_load_says_why() {
    let mut b = Bench::new("app-no-file", false);
    b.open_project();
    b.open_file("gone.md");
    let toasts = b.toasts();
    assert!(
        toasts
            .last()
            .is_some_and(|t| t.starts_with("`gone.md` did not open: ")),
        "{toasts:?}"
    );
}

#[test]
fn a_file_opened_from_the_folder_loads_only_from_inside_it() {
    let mut b = Bench::new("app-open-in-folder", false);
    let outside = b.scratch.home().join("outside.md");
    fs::write(&outside, "outside\n").unwrap();
    // `fs::soft_link` is deprecated in favor of one function per system,
    // which would need a platform `cfg` (`AGENTS.md` rule 5).
    #[expect(deprecated, reason = "the one link function without a platform cfg")]
    let linked = fs::soft_link(&outside, b.scratch.project().join("link.md"));
    if let Err(reason) = linked {
        let _ = writeln!(
            std::io::stderr(),
            "SKIPPED: a_file_opened_from_the_folder_loads_only_from_inside_it: no link: {reason}"
        );
        return;
    }
    b.open_project();
    // As if the explorer asked: a link out of the folder is not read
    // (M4.19, ADR-0090).
    b.open_file("link.md");
    assert_eq!(b.app.buffers.iter().count(), 0, "nothing was read");
    let toasts = b.toasts();
    assert!(
        toasts.last().is_some_and(|toast| {
            toast.starts_with("`link.md` did not open: ")
                && toast.contains("is not inside the folder")
        }),
        "{toasts:?}"
    );
}

#[test]
fn the_session_is_saved_at_close_and_restored_when_the_folder_opens_again() {
    let scratch = Scratch::new("app-session");
    fs::write(scratch.project().join("a.md"), "alpha\n").unwrap();
    fs::write(scratch.project().join("b.md"), "beta\ngamma\n").unwrap();
    let mut b = Bench::with(scratch, true, None);
    b.open_project();
    b.key(Key::Escape, Modifiers::NONE);
    b.open_file("a.md");
    b.open_file("b.md");
    b.key(Key::Down, Modifiers::NONE);
    b.key(Key::End, Modifiers::SHIFT);
    b.send(Event::CloseRequested);
    assert!(b.app.quitting.is_some(), "nothing to save: it closes");
    assert!(!b.app.finished(b.now), "the session's save runs");
    b.settle();
    assert!(b.app.finished(b.now));
    let folder = Folder::open(b.scratch.project()).unwrap();
    let saved = Session::load(&b.scratch.data(), &folder)
        .expect("read")
        .expect("saved");
    let Layout::Group(group) = &saved.layout else {
        panic!("{saved:?}")
    };
    assert_eq!(group.editors.len(), 2);
    assert_eq!(group.active, 1);

    let mut again = Bench::with(b.scratch, true, None);
    again.app.open_folder(again.scratch.project());
    let jobs = again.app.take_jobs();
    for job in jobs {
        let done = job.run();
        again.app.finish(done, again.now, &METRICS).unwrap();
    }
    assert!(again.app.restoring.is_some(), "the files load first");
    again.settle();
    assert!(again.app.restoring.is_none());
    let names: Vec<PathBuf> = again
        .app
        .workbench
        .editors(0)
        .map(|editor| {
            again
                .app
                .buffers
                .get(editor.buffer())
                .unwrap()
                .path()
                .to_path_buf()
        })
        .collect();
    assert_eq!(names, [again.file("a.md"), again.file("b.md")]);
    let shown = again.app.workbench.shown(0).expect("an editor shows");
    assert_eq!(
        shown.buffer(),
        again.app.buffers.find(&again.file("b.md")).unwrap()
    );
    let selection = shown.selection(&again.app.tree).expect("its selection");
    assert_eq!(selection.primary().range(), 5..10, "`gamma` selected again");
}

#[test]
fn a_session_s_files_outside_the_folder_are_not_restored() {
    let scratch = Scratch::new("app-session-outside");
    fs::write(scratch.project().join("in.md"), "in\n").unwrap();
    let outside = scratch.home().join("outside.md");
    fs::write(&outside, "out\n").unwrap();
    let folder = Folder::open(scratch.project()).unwrap();
    let state = |path: PathBuf| EditorState {
        path,
        selection: TextSelection::caret(0),
        scroll: Scroll::default(),
    };
    let session = Session {
        layout: Layout::Group(session::Group {
            editors: vec![state(outside), state(folder.root().join("in.md"))],
            active: 0,
        }),
        ..Session::new(&folder)
    };
    session.save(&scratch.data()).unwrap();
    let mut b = Bench::with(scratch, true, None);
    b.open_project();
    let paths: Vec<PathBuf> = b
        .app
        .workbench
        .editors(0)
        .map(|editor| {
            b.app
                .buffers
                .get(editor.buffer())
                .unwrap()
                .path()
                .to_path_buf()
        })
        .collect();
    assert_eq!(paths, [b.file("in.md")]);
    assert_eq!(b.app.buffers.len(), 1, "the outside file was never loaded");
}

#[test]
fn no_session_is_saved_while_a_restore_loads() {
    let scratch = Scratch::new("app-session-pending");
    fs::write(scratch.project().join("a.md"), "alpha\n").unwrap();
    let folder = Folder::open(scratch.project()).unwrap();
    let session = Session {
        layout: Layout::Group(session::Group {
            editors: vec![EditorState {
                path: folder.root().join("a.md"),
                selection: TextSelection::caret(0),
                scroll: Scroll::default(),
            }],
            active: 0,
        }),
        ..Session::new(&folder)
    };
    session.save(&scratch.data()).unwrap();
    let before = fs::read(session::path_in(&scratch.data(), folder.root())).unwrap();
    let mut b = Bench::with(scratch, true, None);
    b.app.open_folder(b.scratch.project());
    for job in b.app.take_jobs() {
        let done = job.run();
        b.app.finish(done, b.now, &METRICS).unwrap();
    }
    assert!(b.app.restoring.is_some());
    b.send(Event::CloseRequested);
    let jobs = b.app.take_jobs();
    assert!(
        !jobs.iter().any(|job| matches!(job, Job::SaveSession(_))),
        "{jobs:?}"
    );
    assert!(b.app.finished(b.now));
    let after = fs::read(session::path_in(&b.scratch.data(), folder.root())).unwrap();
    assert_eq!(after, before);
}

#[test]
fn closing_with_unsaved_changes_asks_first() {
    let mut b = Bench::new("app-close", false);
    fs::write(b.scratch.project().join("notes.md"), "hello\n").unwrap();
    b.open_project();
    b.open_file("notes.md");
    b.typed("x");
    b.send(Event::CloseRequested);
    assert!(b.app.workbench.asks_close());
    assert!(b.app.quitting.is_none());
    assert!(
        b.find(Role::Button, "Close anyway")
            .is_some_and(|n| n.disabled)
    );
    b.key(Key::Escape, Modifiers::NONE);
    assert!(!b.app.workbench.asks_close());
    assert!(b.app.quitting.is_none(), "Cancel keeps it open");
    b.send(Event::CloseRequested);
    b.wait_out_delay();
    b.press(Role::Button, "Close anyway");
    assert!(b.app.quitting.is_some());
    assert!(b.app.finished(b.now), "no data folder, no session to save");
    assert_eq!(fs::read_to_string(b.file("notes.md")).unwrap(), "hello\n");
}

#[test]
fn closing_waits_for_a_save_running_but_no_longer_than_its_wait() {
    let mut b = Bench::new("app-close-wait", false);
    fs::write(b.scratch.project().join("notes.md"), "hello\n").unwrap();
    b.open_project();
    b.open_file("notes.md");
    b.typed("x");
    b.ctrl(Key::S);
    let save = b.app.take_jobs();
    b.app.close(b.now).unwrap();
    assert!(
        b.app.workbench.asks_close(),
        "still modified while it saves"
    );
    b.app
        .request(Request::Close(CloseAnswer::Close), b.now)
        .unwrap();
    assert!(!b.app.finished(b.now), "the save runs");
    assert!(b.app.finished(b.now + SHUTDOWN_WAIT), "but not forever");
    for job in save {
        let done = job.run();
        b.app.finish(done, b.now, &METRICS).unwrap();
    }
    assert!(b.app.finished(b.now));
    // Where `platform` cannot check, the save asked its question, which
    // goes unasked once closing started, so nothing was written.
    let saved = if b.checks_here() {
        "xhello\n"
    } else {
        "hello\n"
    };
    assert_eq!(fs::read_to_string(b.file("notes.md")).unwrap(), saved);
}

#[test]
fn nothing_is_answered_once_closing_started() {
    let mut b = Bench::new("app-quitting", false);
    b.send(Event::CloseRequested);
    assert!(b.app.finished(b.now));
    let side = b.app.workbench.shell().panels().side;
    b.ctrl(Key::B);
    assert_eq!(b.app.workbench.shell().panels().side, side);
}

#[test]
fn copy_and_paste_go_through_the_window() {
    let mut b = Bench::new("app-clipboard", false);
    fs::write(b.scratch.project().join("notes.md"), "abc\n").unwrap();
    b.open_project();
    b.open_file("notes.md");
    b.key(Key::End, Modifiers::SHIFT);
    b.ctrl(Key::C);
    assert_eq!(
        b.app.take_window(),
        [WindowRequest::Copy("abc".to_string())]
    );
    b.key(Key::End, Modifiers::NONE);
    b.ctrl(Key::V);
    assert_eq!(b.app.take_window(), [WindowRequest::Paste]);
    b.send(Event::Pasted {
        selection: Selection::Primary,
        text: Some("primary".to_string()),
    });
    assert_eq!(b.text("notes.md"), "abc\n", "only the clipboard pastes");
    b.send(Event::Pasted {
        selection: Selection::Clipboard,
        text: Some("XYZ".to_string()),
    });
    assert_eq!(b.text("notes.md"), "abcXYZ\n");
    b.send(Event::Pasted {
        selection: Selection::Clipboard,
        text: None,
    });
    assert_eq!(
        b.text("notes.md"),
        "abcXYZ\n",
        "an empty clipboard pastes nothing"
    );
}

#[test]
fn input_goes_to_the_workbench_in_order() {
    let mut b = Bench::new("app-input", false);
    b.ctrl(Key::B);
    assert!(!b.app.workbench.shell().panels().side);
    for event in [
        Event::Exposed(cargobay_core::geom::DeviceRect::new(0, 0, 8, 8)),
        Event::Resized(cargobay_core::geom::DeviceSize::new(640, 400)),
        Event::Woken,
    ] {
        b.send(event);
    }
    b.ctrl(Key::B);
    b.ctrl(Key::J);
    assert_eq!(
        b.app.workbench.shell().panels(),
        cargobay_editor::shell::Panels {
            side: true,
            bottom: false
        }
    );
}

#[test]
fn the_user_s_settings_are_used_from_the_start() {
    let b = Bench::with(
        Scratch::new("app-user-settings"),
        false,
        Some("[editor]\ntab_size = 3\nsoft_wrap = true\n[ui]\nbottom_panel = false\n"),
    );
    assert_eq!(b.tab_size(), 3);
    assert!(b.app.workbench.editor_settings().soft_wrap);
}

#[test]
fn a_job_that_panicked_says_so_and_stops_the_wait_for_it() {
    let mut b = Bench::new("app-panic", true);
    b.app.session_saving = true;
    b.app
        .finish(Done::Panicked(Kind::SaveSession), b.now, &METRICS)
        .unwrap();
    b.frame();
    assert!(!b.app.session_saving);
    assert_eq!(
        b.toasts(),
        ["A session save stopped with an error that is a bug in Cargobay. The log has more."]
    );
}

#[test]
fn the_window_s_requests_and_the_jobs_are_taken_once() {
    let mut b = Bench::new("app-take", true);
    b.app.open_folder(b.scratch.project());
    assert_eq!(b.app.take_jobs().len(), 1);
    assert!(b.app.take_jobs().is_empty());
    assert!(b.app.take_window().is_empty());
}

#[test]
fn the_deadline_is_the_workbench_s_or_the_end_of_closing_s_wait() {
    let mut b = Bench::new("app-deadline", false);
    assert_eq!(b.app.next_deadline(), b.app.workbench.next_deadline());
    b.send(Event::CloseRequested);
    assert_eq!(b.app.next_deadline(), Some(b.now + SHUTDOWN_WAIT));
}

#[test]
fn read_only_reasons_read_as_sentences() {
    assert_eq!(
        read_only_text("a.bin", ReadOnly::NotText),
        "`a.bin` opened, but it holds bytes that are not text, so it is read-only: a save \
         would lose them."
    );
}

#[test]
fn only_absolute_paths_with_no_parent_steps_are_restored() {
    assert!(is_plain(&absolute_path("/p/a.md")));
    assert!(!is_plain(Path::new("p/a.md")));
    assert!(!is_plain(Path::new("./a.md")));
    assert!(!is_plain(&absolute_path("/p/../a.md")));
    // `Path::components` drops a `.` past the start: the same file.
    assert!(is_plain(&absolute_path("/p/./a.md")));
}

#[test]
fn find_and_replace_all_run_on_the_workers_and_one_undo_brings_the_text_back() {
    let mut b = Bench::new("app-find", false);
    fs::write(b.scratch.project().join("notes.md"), "one two one\n").unwrap();
    b.open_project();
    b.open_file("notes.md");
    // Ctrl+H fills the query with `one`, the word at the caret, and the
    // search it asks for is a job for the workers.
    b.ctrl(Key::H);
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Find(_)]), "{jobs:?}");
    for job in jobs {
        b.app.finish(job.run(), b.now, &METRICS).unwrap();
    }
    b.frame();
    let matches = |b: &Bench| {
        let editor = b.app.workbench.shown(0).expect("an editor");
        editor.view().highlights(&b.app.tree).unwrap().to_vec()
    };
    assert_eq!(matches(&b), [0..3, 8..11]);
    b.typed("1");
    assert!(b.app.take_jobs().is_empty(), "the query did not change");
    b.press(Role::Button, "Replace all");
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Replace(_)]), "{jobs:?}");
    for job in jobs {
        b.app.finish(job.run(), b.now, &METRICS).unwrap();
    }
    assert_eq!(b.text("notes.md"), "1 two 1\n");
    // The text changed, so the search runs again, and finds nothing.
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Find(_)]), "{jobs:?}");
    b.settle();
    assert_eq!(matches(&b), []);
    b.ctrl(Key::Digit1);
    b.ctrl(Key::Z);
    assert_eq!(b.text("notes.md"), "one two one\n", "one undo step");
}

#[test]
fn a_replacement_that_panicked_is_no_longer_waited_for() {
    let mut b = Bench::new("app-replace-panic", false);
    fs::write(b.scratch.project().join("notes.md"), "one two one\n").unwrap();
    b.open_project();
    b.open_file("notes.md");
    b.ctrl(Key::H);
    b.settle();
    b.typed("1");
    b.press(Role::Button, "Replace all");
    let jobs = b.app.take_jobs();
    let [job] = &jobs[..] else { panic!("{jobs:?}") };
    let kind = job.kind();
    assert!(matches!(kind, Kind::Replace(_)), "{kind:?}");
    b.app.finish(Done::Panicked(kind), b.now, &METRICS).unwrap();
    b.frame();
    assert!(
        b.toasts()
            .iter()
            .any(|toast| toast.starts_with("A replace stopped with an error")),
        "{:?}",
        b.toasts()
    );
    assert_eq!(b.text("notes.md"), "one two one\n");
    // Replace All asks again: the workbench no longer waits for the one
    // that panicked.
    b.press(Role::Button, "Replace all");
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Replace(_)]), "{jobs:?}");
    b.app
        .finish(jobs.into_iter().next().unwrap().run(), b.now, &METRICS)
        .unwrap();
    assert_eq!(b.text("notes.md"), "1 two 1\n");
}

#[test]
fn the_search_view_searches_on_the_workers_once_typing_stops_and_opens_a_match() {
    let mut b = Bench::new("app-search", false);
    let project = b.scratch.project();
    fs::write(project.join("notes.md"), "one cat\ntwo\n").unwrap();
    fs::write(project.join("todo.md"), "the cat sat\n").unwrap();
    b.open_project();
    b.key(Key::F, Modifiers::CTRL.union(Modifiers::SHIFT));
    b.typed("cat");
    assert!(b.app.take_jobs().is_empty(), "not yet: typing goes on");
    assert_eq!(b.app.next_deadline(), Some(b.now + SEARCH_DELAY));
    // The loop wakes at the deadline with no event.
    b.now += SEARCH_DELAY;
    b.app.tick(b.now).unwrap();
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Search(_)]), "{jobs:?}");
    for job in jobs {
        let mut partial = Vec::new();
        let done = job.run_with(&mut |found| {
            partial.push(found);
            ControlFlow::Continue(())
        });
        assert_eq!(partial.len(), 2, "one for each file");
        for found in partial {
            b.app.finish(found, b.now, &METRICS).unwrap();
        }
        b.frame();
        assert_eq!(
            b.status("Search status").as_deref(),
            Some("2 results in 2 files\u{2026}"),
            "shown before the search ends"
        );
        b.app.finish(done, b.now, &METRICS).unwrap();
    }
    b.frame();
    assert_eq!(
        b.status("Search status").as_deref(),
        Some("2 results in 2 files")
    );
    assert_eq!(b.app.next_deadline(), None);
    // A match opens its file, loaded beneath the folder, the match
    // selected.
    b.press(Role::TreeItem, "1: the cat sat");
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Load(_)]), "{jobs:?}");
    for job in jobs {
        b.app.finish(job.run(), b.now, &METRICS).unwrap();
    }
    b.frame();
    let editor = b.app.workbench.shown(0).expect("an editor");
    assert_eq!(
        editor.view().text(&b.app.tree).unwrap().to_string(),
        "the cat sat\n"
    );
    assert_eq!(
        editor.view().selection(&b.app.tree).unwrap(),
        &TextSelection::single(cargobay_text::Cursor::new(4, 7))
    );
    // The match shows whole once laid out: nothing more to scroll.
    assert!(!b.app.after_frame(&METRICS).unwrap());
}

#[test]
fn a_search_that_panicked_says_so_and_the_view_says_it_failed() {
    let mut b = Bench::new("app-search-panic", false);
    fs::write(b.scratch.project().join("notes.md"), "cat\n").unwrap();
    b.open_project();
    b.key(Key::F, Modifiers::CTRL.union(Modifiers::SHIFT));
    b.typed("cat");
    b.key(Key::Enter, Modifiers::NONE);
    let jobs = b.app.take_jobs();
    let [job] = &jobs[..] else { panic!("{jobs:?}") };
    let kind = job.kind();
    assert!(matches!(kind, Kind::Search(_)), "{kind:?}");
    b.app.finish(Done::Panicked(kind), b.now, &METRICS).unwrap();
    b.frame();
    assert!(
        b.toasts()
            .iter()
            .any(|toast| toast.starts_with("A project search stopped with an error")),
        "{:?}",
        b.toasts()
    );
    assert_eq!(b.status("Search status").as_deref(), Some(SEARCH_FAILED));
}

#[test]
fn the_file_finder_reads_and_ranks_on_the_workers_and_opens_the_file_chosen() {
    let mut b = Bench::new("app-finder", false);
    let project = b.scratch.project();
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("src").join("main.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join("notes.md"), "# Notes\n").unwrap();
    b.open_project();
    b.ctrl(Key::P);
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Index(_)]), "{jobs:?}");
    for job in jobs {
        b.app.finish(job.run(), b.now, &METRICS).unwrap();
    }
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Rank(_)]), "{jobs:?}");
    b.app
        .finish(jobs.into_iter().next().unwrap().run(), b.now, &METRICS)
        .unwrap();
    b.frame();
    // Every file is listed before a query, in the explorer's order.
    let main = Path::new("src").join("main.rs").display().to_string();
    let items = |b: &Bench| -> Vec<String> {
        b.app
            .tree
            .accessibility()
            .nodes()
            .iter()
            .filter(|node| node.role == Role::ListItem)
            .map(|node| node.name.clone())
            .collect()
    };
    assert_eq!(items(&b), [main.clone(), "notes.md".to_string()]);
    // Each keystroke is ranked on a worker.
    b.typed("main");
    let jobs = b.app.take_jobs();
    assert!(matches!(jobs[..], [Job::Rank(_)]), "{jobs:?}");
    for job in jobs {
        b.app.finish(job.run(), b.now, &METRICS).unwrap();
    }
    b.frame();
    assert_eq!(items(&b), [main]);
    b.key(Key::Enter, Modifiers::NONE);
    b.settle();
    assert_eq!(b.app.workbench.finder(), None);
    assert_eq!(b.text("src/main.rs"), "fn main() {}\n");
}

#[test]
fn a_finder_read_that_panicked_says_the_files_could_not_be_read() {
    let mut b = Bench::new("app-finder-panic", false);
    b.open_project();
    b.ctrl(Key::P);
    let jobs = b.app.take_jobs();
    let [job] = &jobs[..] else { panic!("{jobs:?}") };
    assert_eq!(job.kind(), Kind::Index);
    b.app
        .finish(Done::Panicked(Kind::Index), b.now, &METRICS)
        .unwrap();
    b.frame();
    assert!(b.find(Role::Status, FILES_UNREAD).is_some());
    assert!(
        b.toasts()
            .iter()
            .any(|toast| toast.starts_with("A file finder's read stopped with an error")),
        "{:?}",
        b.toasts()
    );
}
