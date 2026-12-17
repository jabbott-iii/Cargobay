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

//! What the window shows and what the binary keeps between events: the
//! workbench in its `ui` tree, the open buffers, the folder and its trust,
//! and the settings (M4.3, ADR-0082).
//!
//! [`App`] never blocks. What needs the file system it queues as a
//! [`Job`] for the workers ([`App::take_jobs`]), and takes what each did
//! back in [`App::finish`]. What needs the window, the clipboard, it queues
//! as a [`WindowRequest`] ([`App::take_window`]). So the main loop owns the
//! window and the workers, and the tests here run the jobs inline.
//!
//! # A folder
//!
//! [`App::open_folder`] opens the folder the command line names, on a
//! worker: the folder, the trust store, the check before trust, the
//! session and, if the store trusts it and the check found nothing, its
//! settings. Until that comes
//! back, and then until it is trusted, the folder is untrusted
//! (ADR-0014): its `.cargobay/settings.toml` is not used.
//!
//! - A folder the store trusts, which the check finds nothing about, is
//!   trusted at once, and its settings go over the user's.
//! - Any other folder opens untrusted, with the trust prompt: one the store
//!   trusts but the check now warns about too, keeping its grant
//!   (ADR-0082). **Trust** saves the grant on a worker, then reads and uses
//!   the folder's settings; **Don't trust** leaves it untrusted this time
//!   and `trust.toml` as it was.
//! - With no user data folder, there is no store: the folder opens
//!   untrusted, with a warning toast, and no prompt.
//!
//! The session, if the folder has one, restores once every file in it
//! inside the folder has loaded; a file that does not load is left out,
//! as is one whose real path, its links followed, is outside the folder,
//! which is not read (ADR-0083). A file the explorer opens, and each file
//! the session restores, loads beneath the root the folder holds open
//! (`Buffers::open_in`), so a link or a pipe that another program puts at
//! its path after it was checked is refused, never read (M4.19, ADR-0090).
//!
//! A folder the store trusts but the check warns about is untrusted until
//! **Trust**: its settings file is not read before then.
//!
//! # Search and the file finder
//!
//! The Search view's search of the folder, the file finder's read of its
//! files, and each ranking of them run on the workers (M4.4, ADR-0096). A
//! search hands each file's matches back as it finds them, and the view
//! shows them as they come; a newer search stops the one before, and a
//! result of an older search, or of a buffer's older version, is dropped
//! (`workspace::search`). A search is due 300 ms after the last change to
//! the view's query, so the main loop asks for one at each turn
//! ([`App::tick`]). A match opened from the view loads its file as the
//! explorer does, beneath the folder's held root.
//!
//! # Closing
//!
//! A close request, or a command that closes the window, asks first if a
//! buffer has changes that are not saved: the close question, whose
//! **Close anyway** closes. Then the session is saved on a worker, unless a
//! restore is still loading, and the loop goes on for at most
//! [`SHUTDOWN_WAIT`] while that save and any file saves run, and for as
//! long as a save that writes in place runs, since that write is not
//! atomic ([`App::finished`], ADR-0083). Input is not answered then.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use cargobay_core::log::{error, info, warn};
use cargobay_core::path;
use cargobay_editor::EditorError;
use cargobay_editor::edit::{self, Editor};
use cargobay_editor::shell::Flow;
use cargobay_editor::workbench::{CloseAnswer, Request, SaveAnswer, TrustAnswer, Workbench};
use cargobay_platform::clipboard::Selection;
use cargobay_platform::events::Event;
use cargobay_ui::metrics::TextMetrics;
use cargobay_ui::widgets::{MAX_TABS, ToastKind};
use cargobay_ui::{Tree, UiError};
use cargobay_workspace::WorkspaceError;
use cargobay_workspace::buffers::{
    Buffer, BufferId, Buffers, LoadDone, Opened, ReadOnly, SaveDone, SaveMode, SaveReport,
};
use cargobay_workspace::folder::Folder;
use cargobay_workspace::session::Session;
use cargobay_workspace::settings::SettingsFile;
use cargobay_workspace::trust::{TrustStore, Verdict};

use crate::jobs::{
    Done, FolderDone, Job, Kind, OpenFolder, OpenedFolder, Opening, SessionJob, TrustDone, TrustJob,
};
use crate::settings::{self, Logged, Settings};

/// The most the loop goes on after it starts to close, for the session's
/// save and the file saves running then (ADR-0082).
pub(crate) const SHUTDOWN_WAIT: Duration = Duration::from_secs(2);

/// Where the binary keeps what it keeps, and the user's home folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Dirs {
    /// The user data folder, which holds `trust.toml` and `sessions/`;
    /// `None` if it is not known.
    pub(crate) data: Option<PathBuf>,
    /// The user's home folder, which is never trusted; `None` if it is not
    /// known or not absolute.
    pub(crate) home: Option<PathBuf>,
}

impl Dirs {
    /// The user's folders (`platform::paths::user_dirs`) and home folder,
    /// logging a warning for a data folder that is not known.
    pub(crate) fn find() -> Self {
        let data = match cargobay_platform::paths::user_dirs() {
            Ok(dirs) => Some(dirs.data),
            Err(error) => {
                warn!("no folder can be trusted, as the user data folder is not known: {error}");
                None
            }
        };
        Self {
            data,
            home: crate::jobs::absolute(std::env::home_dir()),
        }
    }
}

/// What [`App`] asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WindowRequest {
    /// Put this text on the clipboard.
    Copy(String),
    /// Read the clipboard, which comes back as [`Event::Pasted`].
    Paste,
}

/// A session restoring: the files it waits for.
#[derive(Debug)]
struct Restoring {
    /// The session.
    session: Session,
    /// How many of its loads have not come back.
    remaining: usize,
    /// The files the user opened while it loaded, shown after it.
    opened: Vec<Opened>,
}

/// The binary's state (the [module documentation](self)).
pub(crate) struct App {
    tree: Tree,
    workbench: Workbench,
    buffers: Buffers,
    dirs: Dirs,
    /// The user's settings file, read at start.
    user: Option<SettingsFile>,
    /// The open folder's settings file, once it is trusted.
    workspace: Option<SettingsFile>,
    /// The open folder, once it has opened.
    folder: Option<Folder>,
    /// Whether the open folder is trusted.
    trusted: bool,
    /// The trust store; `None` while a worker has it, or with no data
    /// folder.
    store: Option<TrustStore>,
    restoring: Option<Restoring>,
    /// Whether the session's save is running.
    session_saving: bool,
    /// The buffers whose save writes in place now: not atomic, so closing
    /// waits for each, past [`SHUTDOWN_WAIT`] (ADR-0083).
    writing_in_place: BTreeSet<BufferId>,
    /// When closing gives up waiting, once it started.
    quitting: Option<Instant>,
    jobs: Vec<Job>,
    window: Vec<WindowRequest>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("folder", &self.folder)
            .field("trusted", &self.trusted)
            .field("buffers", &self.buffers.len())
            .field("restoring", &self.restoring.is_some())
            .field("quitting", &self.quitting)
            .finish_non_exhaustive()
    }
}

impl App {
    /// Builds the workbench in a tree of its own, with `settings`, read
    /// from `user`, the user's settings file, for a user whose folders are
    /// `dirs`.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug.
    pub(crate) fn new(
        settings: &Settings,
        user: Option<SettingsFile>,
        dirs: Dirs,
    ) -> Result<Self, EditorError> {
        let mut tree = Tree::new();
        let workbench = Workbench::new(&mut tree, settings.panels)?;
        let mut app = Self {
            tree,
            workbench,
            buffers: Buffers::new(),
            dirs,
            user,
            workspace: None,
            folder: None,
            trusted: false,
            store: None,
            restoring: None,
            session_saving: false,
            writing_in_place: BTreeSet::new(),
            quitting: None,
            jobs: Vec::new(),
            window: Vec::new(),
        };
        app.use_settings(settings, Logged::All)?;
        Ok(app)
    }

    /// The tree the window draws.
    pub(crate) fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    /// Opens the folder at `path`, on a worker.
    pub(crate) fn open_folder(&mut self, path: PathBuf) {
        self.jobs.push(Job::OpenFolder(OpenFolder {
            path,
            data_dir: self.dirs.data.clone(),
            home: self.dirs.home.clone(),
        }));
    }

    /// The jobs queued since the last call, for the workers.
    pub(crate) fn take_jobs(&mut self) -> Vec<Job> {
        std::mem::take(&mut self.jobs)
    }

    /// What the window is to do, queued since the last call.
    pub(crate) fn take_window(&mut self) -> Vec<WindowRequest> {
        std::mem::take(&mut self.window)
    }

    /// When the next timer fires: the workbench's, or the end of
    /// [`SHUTDOWN_WAIT`] once closing started.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        match (self.workbench.next_deadline(), self.quitting) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Whether the loop ends at `now`: closing started, no save writes in
    /// place, and the session's save and every other file save are done or
    /// [`SHUTDOWN_WAIT`] has passed. A write in place is not atomic, so
    /// ending during one would leave the file half new and half old: it is
    /// waited for however long it takes (ADR-0083).
    pub(crate) fn finished(&self, now: Instant) -> bool {
        self.quitting.is_some_and(|until| {
            self.writing_in_place.is_empty()
                && (now >= until
                    || (!self.session_saving && !self.buffers.iter().any(Buffer::is_saving)))
        })
    }

    /// Follows the tooltip and the dialogs' delays at `now`
    /// ([`Workbench::update`]); returns whether there is a new frame.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug.
    pub(crate) fn update(&mut self, now: Instant) -> Result<bool, UiError> {
        self.workbench.update(&mut self.tree, now)
    }

    /// Answers a window's `event` at `now`, measuring with `metrics`: input
    /// goes to the workbench, and a close request, or a command that closes
    /// the window, closes ([the module documentation](self#closing)). A
    /// paste of the clipboard goes to the editor that asked for it. Nothing
    /// is answered once closing started.
    ///
    /// # Errors
    ///
    /// The workbench's errors, which would be a bug.
    pub(crate) fn handle(
        &mut self,
        event: &Event,
        now: Instant,
        metrics: &dyn TextMetrics,
    ) -> Result<(), EditorError> {
        if self.quitting.is_some() {
            return Ok(());
        }
        match event {
            Event::Input(input) => {
                let reply = self.workbench.handle(
                    &mut self.tree,
                    &mut self.buffers,
                    input,
                    now,
                    metrics,
                )?;
                for request in reply.requests {
                    self.request(request, now)?;
                }
                if reply.flow == Flow::Quit {
                    self.close(now)?;
                }
                self.search(now)?;
            }
            Event::CloseRequested => self.close(now)?,
            Event::Pasted {
                selection: Selection::Clipboard,
                text: Some(text),
            } => {
                let requests =
                    self.workbench
                        .paste(&mut self.tree, &mut self.buffers, text, now, metrics)?;
                for request in requests {
                    self.request(request, now)?;
                }
                self.search(now)?;
            }
            Event::Pasted { .. } | Event::Resized(_) | Event::Exposed(_) | Event::Woken => {}
        }
        Ok(())
    }

    /// Takes what a job did, at `now`, measuring with `metrics`, as
    /// selecting a match the job found scrolls it into view.
    ///
    /// # Errors
    ///
    /// The workbench's errors, which would be a bug.
    pub(crate) fn finish(
        &mut self,
        done: Done,
        now: Instant,
        metrics: &dyn TextMetrics,
    ) -> Result<(), EditorError> {
        self.finish_job(done, now, metrics)?;
        self.search(now)
    }

    /// Takes what a job did, as [`finish`](Self::finish) says.
    fn finish_job(
        &mut self,
        done: Done,
        now: Instant,
        metrics: &dyn TextMetrics,
    ) -> Result<(), EditorError> {
        match done {
            Done::Load(done, Opening::User) => self.loaded(done),
            Done::Load(done, Opening::Restore) => self.restored(done),
            Done::Outside(path) => {
                warn!(
                    "`{}` of the last session was not restored: it is not a file inside the folder",
                    path::display(&path)
                );
                self.restore_loaded()
            }
            Done::Save(done) => self.saved(done, now),
            Done::ReadDir(done) => self.workbench.finish_read(&mut self.tree, done).map(drop),
            Done::Folder(done) => self.folder_opened(*done, now),
            Done::Trusted(done) => self.trusted(*done),
            Done::SessionSaved(result) => {
                self.session_saving = false;
                if let Err(error) = result {
                    warn!("the session was not saved: {error}");
                }
                Ok(())
            }
            Done::Found(done) => self
                .workbench
                .finish_find(&mut self.tree, &self.buffers, done, metrics)
                .map(drop),
            Done::Replaced(done) => self
                .workbench
                .finish_replace(&mut self.tree, &mut self.buffers, done, now, metrics)
                .map(drop),
            Done::SearchFound(found) => self
                .workbench
                .search_found(&mut self.tree, &self.buffers, found)
                .map(drop),
            Done::Searched(done) => {
                log_problems("the search", done.problems().iter());
                self.workbench
                    .finish_search(&mut self.tree, &done)
                    .map(drop)
            }
            Done::Indexed(done) => {
                log_problems("the file finder", done.index().problems());
                if let Some(request) = self.workbench.finish_index(&mut self.tree, done)? {
                    self.request(request, now)?;
                }
                Ok(())
            }
            Done::Ranked(done) => self.workbench.finish_rank(&mut self.tree, done).map(drop),
            Done::Panicked(kind) => self.panicked(kind),
        }
    }

    /// Starts what is due at `now`: the Search view's search, once
    /// [`SEARCH_DELAY`](cargobay_editor::workbench::SEARCH_DELAY) has
    /// passed since its query last changed (M4.4). The main loop calls it
    /// each turn, as the deadline it waits for may pass with no event.
    ///
    /// # Errors
    ///
    /// The workbench's errors, which would be a bug.
    pub(crate) fn tick(&mut self, now: Instant) -> Result<(), EditorError> {
        if self.quitting.is_some() {
            return Ok(());
        }
        self.search(now)
    }

    /// Scrolls an editor that a match of the Search view opened in to show
    /// the match whole, now that a frame laid it out, measuring with
    /// `metrics` ([`Workbench::reveal`]); returns whether it scrolled, so
    /// there is a new frame to draw.
    ///
    /// # Errors
    ///
    /// The workbench's errors, which would be a bug.
    pub(crate) fn after_frame(&mut self, metrics: &dyn TextMetrics) -> Result<bool, EditorError> {
        self.workbench.reveal(&mut self.tree, metrics)
    }

    /// Queues the find widgets' searches that are due
    /// ([`Workbench::searches`]), after an event or a result changed a
    /// buffer, an editor shown or a query (M4.16), and the Search view's
    /// ([`Workbench::start_search`], M4.4).
    fn search(&mut self, now: Instant) -> Result<(), EditorError> {
        let mut requests = self.workbench.searches(&mut self.tree, &self.buffers)?;
        requests.extend(
            self.workbench
                .start_search(&mut self.tree, &self.buffers, now)?,
        );
        for request in requests {
            self.request(request, now)?;
        }
        Ok(())
    }

    /// Does what the workbench asks, at `now`.
    fn request(&mut self, request: Request, now: Instant) -> Result<(), EditorError> {
        match request {
            Request::ReadDir(job) => self.jobs.push(Job::ReadDir(job)),
            Request::Open(path) => {
                // A file of the open folder loads beneath its held root,
                // never through a link swapped in (M4.19, ADR-0090).
                let job = match &self.folder {
                    Some(folder) => self.buffers.open_in(folder, path),
                    None => self.buffers.open(path),
                };
                self.jobs.push(Job::Load(job));
            }
            Request::Clipboard(edit::Request::Copy(text)) => {
                self.window.push(WindowRequest::Copy(text.to_string()));
            }
            Request::Clipboard(edit::Request::Paste) => self.window.push(WindowRequest::Paste),
            Request::Trust(TrustAnswer::Trust) => self.trust()?,
            Request::Trust(TrustAnswer::Decline) => info!("the folder stays untrusted"),
            Request::Save(SaveAnswer::Save { buffer, mode }) => self.save(buffer, mode)?,
            Request::Save(SaveAnswer::Cancel { .. }) | Request::Close(CloseAnswer::Cancel) => {}
            Request::Close(CloseAnswer::Close) => self.shut_down(now),
            Request::SaveFile(id) => self.save(id, SaveMode::Check)?,
            Request::Find(job) => self.jobs.push(Job::Find(job)),
            Request::Replace(job) => self.jobs.push(Job::Replace(job)),
            Request::Search(job) => self.jobs.push(Job::Search(job)),
            Request::Index(job) => self.jobs.push(Job::Index(job)),
            Request::Rank(job) => self.jobs.push(Job::Rank(job)),
            // `Request` may grow (it is `non_exhaustive`); what it holds
            // is not logged, as it may be a file's text.
            _ => warn!("a request of the workbench the binary does not know was dropped"),
        }
        Ok(())
    }

    /// Lays `settings` on the workbench: the editors' settings and the
    /// keymap, logging the problems `logged` says.
    fn use_settings(&mut self, settings: &Settings, logged: Logged) -> Result<(), EditorError> {
        self.workbench
            .set_editor_settings(&mut self.tree, settings.editor)?;
        let keymap = settings::keymap(self.workbench.shell().registry(), settings, logged);
        self.workbench.shell_mut().set_keymap(keymap);
        Ok(())
    }

    /// Shows `text` in a toast of `kind`, and logs it.
    fn notify(&mut self, kind: ToastKind, text: &str) -> Result<(), EditorError> {
        match kind {
            ToastKind::Error => error!("{text}"),
            ToastKind::Warning => warn!("{text}"),
            ToastKind::Info => info!("{text}"),
        }
        self.workbench.notify(&mut self.tree, kind, text).map(drop)
    }

    /// `path` as a toast names it: from the open folder when it is inside
    /// it, else whole.
    fn shown(&self, path: &Path) -> String {
        let relative = self
            .folder
            .as_ref()
            .and_then(|folder| folder.relative(path));
        path::display(relative.unwrap_or(path)).to_string()
    }

    /// A folder opened, or failed to.
    fn folder_opened(&mut self, done: FolderDone, now: Instant) -> Result<(), EditorError> {
        let OpenedFolder {
            folder,
            store,
            verdict,
            session,
            settings,
        } = match done.result {
            Ok(opened) => opened,
            Err(error) => {
                let text = format!(
                    "The folder `{}` did not open: {error}",
                    path::display(&done.path)
                );
                return self.notify(ToastKind::Error, &text);
            }
        };
        if let Some(job) = self.workbench.open_folder(&mut self.tree, folder.clone())? {
            self.jobs.push(Job::ReadDir(job));
        }
        self.folder = Some(folder.clone());
        self.trusted = false;
        self.workspace = None;
        match session {
            Ok(Some(session)) => self.restore(session, &folder)?,
            Ok(None) => {}
            Err(error) => {
                let text = format!("The folder's last session was not restored: {error}");
                self.notify(ToastKind::Warning, &text)?;
            }
        }
        let Some(store) = store else {
            return self.notify(
                ToastKind::Warning,
                "The folder opens untrusted: the user data folder, which keeps the folders \
                 you trust, is not known.",
            );
        };
        if let Some(problem) = store.problem() {
            let text = format!("No folder is trusted, as `trust.toml` was not used: {problem}");
            self.notify(ToastKind::Warning, &text)?;
        }
        let trusted = store.is_trusted(&folder);
        self.store = Some(store);
        if trusted && matches!(&verdict, Verdict::Allowed(warnings) if warnings.is_empty()) {
            self.trusted = true;
            self.workspace = settings;
            return self.use_folder_settings();
        }
        // Untrusted, refused, or trusted but warned about now: the prompt,
        // and the folder's settings unused until **Trust** (ADR-0082).
        if let Some(answer) =
            self.workbench
                .ask_trust(&mut self.tree, folder.root(), &verdict, now)?
        {
            self.request(answer, now)?;
        }
        Ok(())
    }

    /// The settings with the trusted folder's over the user's, logging the
    /// folder's file's warnings and keymap problems.
    fn use_folder_settings(&mut self) -> Result<(), EditorError> {
        let workspace = self.workspace.as_ref().filter(|_| self.trusted);
        let settings = settings::resolve(self.user.as_ref(), workspace, Logged::Workspace);
        self.use_settings(&settings, Logged::Workspace)
    }

    /// **Trust**: saves the grant on a worker.
    fn trust(&mut self) -> Result<(), EditorError> {
        match (self.store.take(), &self.folder) {
            (Some(store), Some(folder)) => {
                self.jobs.push(Job::Trust(Box::new(TrustJob {
                    store,
                    folder: folder.clone(),
                })));
                Ok(())
            }
            (store, _) => {
                self.store = store;
                self.notify(
                    ToastKind::Error,
                    "The folder was not trusted: the folders you trust could not be read.",
                )
            }
        }
    }

    /// The grant saved, or not.
    fn trusted(&mut self, done: TrustDone) -> Result<(), EditorError> {
        self.store = Some(done.store);
        match done.result {
            Ok(()) => {
                self.trusted = true;
                self.workspace = done.settings;
                self.use_folder_settings()
            }
            Err(error) => {
                let text = format!("The folder was not trusted: {error}");
                self.notify(ToastKind::Error, &text)
            }
        }
    }

    /// Loads the files of `session`, the session of `folder`, to restore it
    /// once they are loaded: only absolute paths inside the folder with no
    /// `..`, each once.
    fn restore(&mut self, session: Session, folder: &Folder) -> Result<(), EditorError> {
        let paths: BTreeSet<PathBuf> = session
            .groups()
            .iter()
            .flat_map(|group| group.editors.iter())
            .map(|editor| editor.path.clone())
            .filter(|path| folder.relative(path).is_some() && is_plain(path))
            .collect();
        if paths.is_empty() {
            return Ok(());
        }
        self.restoring = Some(Restoring {
            session,
            remaining: paths.len(),
            opened: Vec::new(),
        });
        for path in paths {
            let job = self.buffers.open_in(folder, path);
            let root = folder.root().to_path_buf();
            self.jobs.push(Job::Restore(job, root));
        }
        Ok(())
    }

    /// A file the user opened loaded, or failed to.
    fn loaded(&mut self, done: LoadDone) -> Result<(), EditorError> {
        let requested = done.requested().to_path_buf();
        match self.buffers.finish_load(done) {
            Ok(opened) => match &mut self.restoring {
                Some(restoring) => {
                    restoring.opened.push(opened);
                    Ok(())
                }
                None => self.show(opened),
            },
            Err(error) => {
                let text = format!("`{}` did not open: {error}", self.shown(&requested));
                self.notify(ToastKind::Error, &text)
            }
        }
    }

    /// Shows the buffer `opened` in the active group, saying why it is
    /// read-only if it is, the first time.
    fn show(&mut self, opened: Opened) -> Result<(), EditorError> {
        let Some(buffer) = self.buffers.get(opened.id) else {
            return Ok(());
        };
        let name = self.shown(buffer.path());
        let read_only = buffer.read_only();
        if !self
            .workbench
            .open(&mut self.tree, &self.buffers, opened.id)?
        {
            let text = format!(
                "`{name}` did not open: the group holds {MAX_TABS} editors, the most it can. \
                 Close one first."
            );
            return self.notify(ToastKind::Warning, &text);
        }
        match read_only {
            Some(why) if !opened.already_open => {
                self.notify(ToastKind::Info, &read_only_text(&name, why))
            }
            _ => Ok(()),
        }
    }

    /// A file of the session loaded, or failed to; the last one restores
    /// the session.
    fn restored(&mut self, done: LoadDone) -> Result<(), EditorError> {
        let requested = done.requested().to_path_buf();
        if let Err(error) = self.buffers.finish_load(done) {
            warn!(
                "`{}` of the last session was not restored: {error}",
                path::display(&requested)
            );
        }
        self.restore_loaded()
    }

    /// Counts a restore's load as back, and restores once none is left.
    fn restore_loaded(&mut self) -> Result<(), EditorError> {
        let Some(restoring) = &mut self.restoring else {
            return Ok(());
        };
        restoring.remaining = restoring.remaining.saturating_sub(1);
        if restoring.remaining > 0 {
            return Ok(());
        }
        let Some(restoring) = self.restoring.take() else {
            return Ok(());
        };
        self.workbench
            .restore(&mut self.tree, &self.buffers, &restoring.session)?;
        for opened in restoring.opened {
            self.show(opened)?;
        }
        // A file the restore loaded but no editor shows (a group held its
        // most) is closed, unless it has changes.
        let shown: BTreeSet<BufferId> = (0..self.workbench.group_count())
            .flat_map(|group| self.workbench.editors(group).map(Editor::buffer))
            .collect();
        let unshown: Vec<BufferId> = self
            .buffers
            .iter()
            .filter(|buffer| !shown.contains(&buffer.id()))
            .filter(|buffer| !buffer.is_modified() && !buffer.is_saving())
            .map(Buffer::id)
            .collect();
        for id in unshown {
            self.buffers.close(id);
        }
        Ok(())
    }

    /// Starts a save of the buffer `id` in `mode`, or says why it cannot.
    fn save(&mut self, id: BufferId, mode: SaveMode) -> Result<(), EditorError> {
        match self.buffers.save(id, mode) {
            Ok(job) => {
                if matches!(job.mode(), SaveMode::InPlace(_)) {
                    self.writing_in_place.insert(job.id());
                }
                self.jobs.push(Job::Save(job));
                Ok(())
            }
            Err(WorkspaceError::ReadOnlyBuffer { path, why }) => {
                let text = format!(
                    "`{}` was not saved: {}",
                    self.shown(&path),
                    read_only_reason(why)
                );
                self.notify(ToastKind::Info, &text)
            }
            Err(WorkspaceError::SaveInFlight { path }) => {
                let text = format!("`{}` is being saved already.", self.shown(&path));
                self.notify(ToastKind::Info, &text)
            }
            Err(error) => {
                let text = format!("The file was not saved: {error}");
                self.notify(ToastKind::Error, &text)
            }
        }
    }

    /// A save finished: saved, asking, or failed.
    fn saved(&mut self, done: SaveDone, now: Instant) -> Result<(), EditorError> {
        let id = done.id();
        self.writing_in_place.remove(&id);
        match self.buffers.finish_save(done) {
            SaveReport::Asks { question, .. } if self.quitting.is_none() => {
                if let Some(answer) = self.workbench.ask_save(&mut self.tree, question, now)? {
                    self.request(answer, now)?;
                }
                Ok(())
            }
            SaveReport::Failed { error, .. } => {
                let name = self.buffers.get(id).map_or_else(
                    || "The file".to_string(),
                    |b| format!("`{}`", self.shown(b.path())),
                );
                let text = format!("{name} was not saved: {error}");
                self.notify(ToastKind::Error, &text)
            }
            // A question while closing goes unasked: nothing was written.
            _ => Ok(()),
        }
    }

    /// A job panicked: says so, and stops waiting for what it would have
    /// sent.
    fn panicked(&mut self, kind: Kind) -> Result<(), EditorError> {
        match kind {
            Kind::SaveSession => self.session_saving = false,
            Kind::Load(Opening::Restore) => self.restore_loaded()?,
            // What the panic left in the file is unknown, and waiting for
            // a result that will not come would never end.
            Kind::Save(id) => {
                self.writing_in_place.remove(&id);
            }
            Kind::Find(id) | Kind::Replace(id) => self.workbench.forget_job(id),
            Kind::Search(id) => self.workbench.forget_search(&mut self.tree, id)?,
            Kind::Index => self.workbench.forget_index(&mut self.tree)?,
            // The finder keeps the last ranking it showed; the next change
            // to its query ranks again.
            Kind::Load(Opening::User)
            | Kind::ReadDir
            | Kind::OpenFolder
            | Kind::Trust
            | Kind::Rank => {}
        }
        let text =
            format!("A {kind} stopped with an error that is a bug in Cargobay. The log has more.");
        self.notify(ToastKind::Error, &text)
    }

    /// The window is to close: asks first if a buffer has changes, else
    /// shuts down.
    fn close(&mut self, now: Instant) -> Result<(), EditorError> {
        if self.workbench.asks_close() {
            return Ok(());
        }
        if !self.buffers.iter().any(Buffer::is_modified) {
            self.shut_down(now);
            return Ok(());
        }
        if let Some(answer) = self
            .workbench
            .ask_close(&mut self.tree, &self.buffers, now)?
        {
            self.request(answer, now)?;
        }
        Ok(())
    }

    /// Starts to close at `now`: saves the session on a worker, unless a
    /// restore is still loading, and gives the saves [`SHUTDOWN_WAIT`].
    fn shut_down(&mut self, now: Instant) {
        if self.quitting.is_some() {
            return;
        }
        self.quitting = Some(now + SHUTDOWN_WAIT);
        if self.restoring.is_some() {
            info!("the session was not saved, as it was still restoring");
            return;
        }
        let Some(data_dir) = self.dirs.data.clone() else {
            return;
        };
        match self.workbench.session(&self.tree, &self.buffers) {
            Ok(Some(session)) => {
                self.session_saving = true;
                self.jobs
                    .push(Job::SaveSession(Box::new(SessionJob { session, data_dir })));
            }
            Ok(None) => {}
            Err(error) => warn!("the session was not saved: {error}"),
        }
    }
}

/// Whether `path` is absolute with no `..`. (A `.` past the start is no
/// step at all: [`Path::components`] leaves it out.)
fn is_plain(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|part| !matches!(part, Component::CurDir | Component::ParentDir))
}

/// Why a buffer is read-only, as a toast says it.
fn read_only_reason(why: ReadOnly) -> String {
    match why {
        ReadOnly::Large => "it is larger than 16 MiB, so it is read-only.".to_string(),
        ReadOnly::NotText => {
            "it holds bytes that are not text, so it is read-only: a save would lose them."
                .to_string()
        }
        // `ReadOnly` may grow (it is `non_exhaustive`).
        other => format!("it is read-only: {other}."),
    }
}

/// The toast that says the file `name` opened read-only, and why.
fn read_only_text(name: &str, why: ReadOnly) -> String {
    format!("`{name}` opened, but {}", read_only_reason(why))
}

/// The most problems of one search or one read of the finder's files that
/// the log lists; a count says how many more there were.
const MAX_LOGGED_PROBLEMS: usize = 16;

/// Logs what `what` could not read, `problems`: the first
/// [`MAX_LOGGED_PROBLEMS`] of them, then how many more, so a folder of
/// many unreadable files does not flood the log.
fn log_problems<'a>(what: &str, problems: impl Iterator<Item = &'a WorkspaceError>) {
    let mut more = 0_usize;
    for (n, problem) in problems.enumerate() {
        if n < MAX_LOGGED_PROBLEMS {
            warn!("{what} could not read all of the folder: {problem}");
        } else {
            more = more.saturating_add(1);
        }
    }
    if more > 0 {
        warn!("{what} had {more} more problems, not listed");
    }
}

#[cfg(test)]
mod tests;
