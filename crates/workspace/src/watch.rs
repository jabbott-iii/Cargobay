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

//! Watching a folder for changes: a [`Watcher`], run on a thread of its
//! own, watches the folders of a [`Folder`] that its ignore rules include,
//! and the folders that hold the files it is told about, and reports which
//! paths changed, a burst of changes gathered into one report (M4.21,
//! ADR-0097).
//!
//! New in Cargobay.
//!
//! # What it watches
//!
//! [`Watching::set_folder`] gives the watcher a folder. It walks the
//! folder as project search does ([`crate::search`]), into every folder
//! the ignore rules include and never through a symbolic link, within the
//! same reach ([`files::MAX_ENTRIES`] a folder, [`files::MAX_WALK_DEPTH`]
//! deep, a folder made deeper than that left out too), and watches each
//! folder it reaches with [`cargobay_platform::watch`], before it lists
//! it, so that nothing made between the two is missed. It watches or
//! polls at most [`WatchOptions::most_folders`] (100,000) folders of the
//! folder, as many as the finder indexes files, and leaves out the rest,
//! reporting [`WorkspaceError::TooManyFolders`] once, so that a folder of
//! a million folders cannot take every watch the user's other programs
//! share, or hold a listing of each. It reports every entry of those folders,
//! ignored files included, since the explorer shows them dimmed. An
//! ignored folder, such as `target/` or `.git`, is not watched, so a build
//! that writes thousands of files there costs nothing.
//!
//! As the folder changes, so does what is watched: a folder made or moved
//! into a watched one is walked and watched if the ignore rules include
//! it, and every file found in it is reported, since it may have been
//! written before its watch began; a folder removed or moved out is no
//! longer watched; and a change to a `.gitignore` or `.cargobayignore`
//! walks its folder again, watching what is now included and no longer
//! what is not. A change to `.git/info/exclude` is not seen, as nothing
//! in `.git` is watched, until the next walk.
//!
//! [`Watching::set_files`] names files to watch besides: an open buffer's
//! file, in an ignored folder or outside the folder, and the settings
//! files (`settings.toml` in the user's folder, and the folder's
//! `.cargobay/settings.toml`). The watcher watches each one's folder, and
//! reports only the names it was given there.
//!
//! # What it reports
//!
//! [`Watcher::run`] calls its caller with each [`Report`]:
//! [`Report::Ready`] once it watches what it was last given, and
//! [`Report::Changed`] with the [`Changes`], each path the system named:
//! an entry made, written, given new metadata, removed, or renamed, and a
//! folder that is gone. A path is reported, never what happened to it, so
//! its owner reads it again: an open buffer's check
//! ([`Buffers::check`](crate::buffers::Buffers::check)), a listing of the
//! folder that holds it ([`FileTree::refresh`](crate::files::FileTree::refresh)),
//! or the settings. A folder reported stands for everything in it
//! ([`Changes::affects`]).
//!
//! # Gathering
//!
//! One save can be several events (a temporary file made, written and
//! renamed over the old one), and a `git checkout` thousands. The watcher
//! gathers paths until [`WatchOptions::quiet`] (100 ms) passes with no
//! event, or [`WatchOptions::most`] (1 s) since the first, so a steady
//! stream of events still reports once a second. Past [`MAX_PATHS`] paths
//! in one report it reports everything instead
//! ([`Changes::is_everything`]); so does a queue of events that
//! overflowed, after which the watcher walks the folder again, once
//! however many overflows the events at hand held.
//!
//! # Polling
//!
//! A folder that cannot be watched is polled instead: every
//! [`WatchOptions::poll`] (2 s), the watcher lists it again and compares
//! each entry's kind, length and modification time with the last listing,
//! and tries again to watch it. That happens past the system's limit on
//! watches, reported once ([`Report::Limited`], with the fix in its
//! message), or past [`WatchOptions::most_watches`]; and for a folder that
//! is missing, as a settings file's folder is until it is made, or that
//! cannot be read. A change within one modification time that keeps the
//! length is missed by polling, and a folder of many entries costs a
//! listing of all of them each time, so polling is the fallback, not the
//! design. The listings polls compare hold at most
//! [`WatchOptions::most_polled`] (100,000) entries in all: a folder whose
//! listing would pass them is neither listed nor polled, only tried again
//! to watch at each poll, and reported changed once it is watched, the
//! limit reported once ([`WorkspaceError::TooManyPolled`]). So a poll
//! looks at no more than that many entries, and holds no more. A watcher
//! that polls nothing waits without using the processor.
//!
//! # Threads
//!
//! [`Watcher::new`] gives the watcher and a [`Watching`], which any thread
//! holds to tell it what to watch, and to [stop](Watching::stop) it. The
//! watcher's [`run`](Watcher::run) blocks on the file system, and is the
//! body of a thread of its own: never the main thread (`AGENTS.md`
//! rule 6).
//!
//! # Other systems
//!
//! [`Watcher::new`] fails with [`WorkspaceError::Watcher`] on every system
//! but Linux, until macOS (M11.8) and Windows (M12.2) can watch.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::ops::{Bound, ControlFlow};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use cargobay_platform::events::Waker;
use cargobay_platform::watch::{self as platform, Change, Event, WatchId};

use crate::WorkspaceError;
use crate::files::{self, Reach, Step};
use crate::folder::{self, CARGOBAY_IGNORE, Folder, GIT_IGNORE, IgnoreLimits};

/// The most paths one [`Changes`] names: 10,000. Past them it names
/// none, and stands for everything.
pub const MAX_PATHS: usize = 10_000;

/// How a [`Watcher`] gathers and polls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct WatchOptions {
    /// How long the watcher waits with no event before it reports what it
    /// gathered: 100 ms.
    pub quiet: Duration,
    /// The longest it gathers, from the first event of a report: 1 s.
    pub most: Duration,
    /// How often it polls a folder it cannot watch: 2 s.
    pub poll: Duration,
    /// The most folders it watches, below the system's limit, or `None`
    /// for as many as the system allows, the default. Past them it polls,
    /// as past the system's limit, reporting
    /// [`WorkspaceError::TooManyWatches`].
    pub most_watches: Option<usize>,
    /// The most folders of the folder given it watches or polls: 100,000.
    /// Past them it leaves the others out, reporting
    /// [`WorkspaceError::TooManyFolders`]. The folders of files named with
    /// [`Watching::set_files`] are never left out.
    pub most_folders: usize,
    /// The most entries the listings of polled folders hold in all:
    /// 100,000. A folder whose listing would pass them is not polled until
    /// it can be watched, reporting [`WorkspaceError::TooManyPolled`].
    pub most_polled: usize,
}

impl WatchOptions {
    /// 100 ms quiet, 1 s at most, polled every 2 s, as many watches as the
    /// system allows (ADR-0097), and 100,000 folders and polled entries.
    pub const DEFAULT: Self = Self {
        quiet: Duration::from_millis(100),
        most: Duration::from_secs(1),
        poll: Duration::from_secs(2),
        most_watches: None,
        most_folders: 100_000,
        most_polled: 100_000,
    };
}

impl Default for WatchOptions {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The paths that changed, gathered into one report (the
/// [module documentation](self#what-it-reports)).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Sorted, each once.
    paths: Vec<PathBuf>,
    everything: bool,
}

impl Changes {
    /// The paths that changed, sorted: each an entry of a watched folder,
    /// or a folder that is gone. Empty when the report
    /// [is everything](Changes::is_everything).
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// Whether anything may have changed: more than [`MAX_PATHS`] paths
    /// did, or the system lost events. Its owner reads again everything it
    /// holds.
    pub fn is_everything(&self) -> bool {
        self.everything
    }

    /// Whether `path` may have changed: the report is everything, or it
    /// names `path` or a folder that holds it.
    pub fn affects(&self, path: &Path) -> bool {
        self.everything
            || path.ancestors().any(|named| {
                self.paths
                    .binary_search_by(|p| p.as_path().cmp(named))
                    .is_ok()
            })
    }
}

/// What a [`Watcher`] tells its caller.
#[derive(Debug)]
#[non_exhaustive]
pub enum Report {
    /// The watcher watches, or polls, what it was last given: a change
    /// after this is reported.
    Ready,
    /// Paths changed.
    Changed(Changes),
    /// A folder is polled rather than watched, because the system allows
    /// the user no more watches ([`WorkspaceError::Watch`], whose source's
    /// message says how to raise the limit), or the watcher holds
    /// [`WatchOptions::most_watches`] ([`WorkspaceError::TooManyWatches`]).
    /// Reported once, and again only after every folder is watched once
    /// more.
    Limited(WorkspaceError),
    /// A folder could not be watched for another reason, and is polled
    /// ([`WorkspaceError::Watch`], once a folder), or the watcher's wait
    /// failed and it stopped ([`WorkspaceError::Watcher`], the last report).
    Problem(WorkspaceError),
}

/// Watches a folder and named files, and reports what changes (the
/// [module documentation](self)). Its [`run`](Watcher::run) is the body
/// of a thread of its own.
pub struct Watcher {
    shared: Arc<Shared>,
    options: WatchOptions,
    folder: Option<Folder>,
    tree: Tree,
}

/// Tells a [`Watcher`] what to watch, and stops it, from any thread. Its
/// clones tell the same watcher.
#[derive(Clone)]
pub struct Watching {
    shared: Arc<Shared>,
    waker: Waker,
}

/// What a [`Watching`] gives its [`Watcher`].
struct Shared {
    wanted: Mutex<Wanted>,
    stop: AtomicBool,
}

/// What the watcher is to watch, each `Some` until it takes it.
#[derive(Default)]
struct Wanted {
    folder: Option<Option<Folder>>,
    files: Option<BTreeSet<PathBuf>>,
}

impl Watcher {
    /// A watcher with [`WatchOptions::DEFAULT`], watching nothing yet,
    /// and the [`Watching`] that tells it what to watch.
    ///
    /// # Errors
    ///
    /// [`WorkspaceError::Watcher`] when the system cannot watch: it allows
    /// the user no more inotify instances, or it is not Linux (the
    /// [module documentation](self#other-systems)).
    pub fn new() -> Result<(Watcher, Watching), WorkspaceError> {
        Self::with_options(WatchOptions::DEFAULT)
    }

    /// [`Watcher::new`] with `options`.
    ///
    /// # Errors
    ///
    /// As [`Watcher::new`].
    pub fn with_options(options: WatchOptions) -> Result<(Watcher, Watching), WorkspaceError> {
        let platform =
            platform::Watcher::new().map_err(|source| WorkspaceError::Watcher { source })?;
        let waker = platform.waker();
        let shared = Arc::new(Shared {
            wanted: Mutex::new(Wanted::default()),
            stop: AtomicBool::new(false),
        });
        let watcher = Watcher {
            shared: Arc::clone(&shared),
            options,
            folder: None,
            tree: Tree::new(platform, &options),
        };
        Ok((watcher, Watching { shared, waker }))
    }

    /// Watches what its [`Watching`] gives it, calling `report` with each
    /// [`Report`], until [`Watching::stop`], or until its wait fails, which
    /// it reports as [`Report::Problem`] with [`WorkspaceError::Watcher`].
    /// Nothing is reported once it is stopped.
    ///
    /// It blocks on the file system, so run it on a thread of its own.
    pub fn run(mut self, mut report: impl FnMut(Report)) {
        let mut events = Vec::new();
        let mut next_poll = None;
        loop {
            if self.stopped() {
                return;
            }
            if self.take_wanted() {
                self.tree.out.push(Report::Ready);
            }
            if !self.flush(&mut report) {
                return;
            }
            let now = Instant::now();
            next_poll = if self.tree.polls() {
                next_poll.or_else(|| now.checked_add(self.options.poll))
            } else {
                None
            };
            let deadline = earliest(self.tree.gather.due(&self.options), next_poll);
            events.clear();
            if let Err(source) = self.tree.platform.wait(deadline, &mut events) {
                if !self.stopped() {
                    report(Report::Problem(WorkspaceError::Watcher { source }));
                }
                return;
            }
            let context = Context {
                folder: self.folder.as_ref(),
                stop: &self.shared.stop,
            };
            for event in events.drain(..) {
                self.tree.event(&context, event);
            }
            let now = Instant::now();
            if next_poll.is_some_and(|at| at <= now) {
                self.tree.poll(&context);
                next_poll = None;
            }
            self.tree.rewalk(&context);
            self.tree.gather.stamp(now);
            if let Some(changes) = self.tree.gather.take(now, &self.options) {
                self.tree.out.push(Report::Changed(changes));
            }
            if !self.flush(&mut report) {
                return;
            }
        }
    }

    /// Whether its [`Watching`] stopped it.
    fn stopped(&self) -> bool {
        // `Acquire` pairs with `stop`'s `Release`; the self-pipe that
        // `stop` then writes wakes the wait that would miss it.
        self.shared.stop.load(Ordering::Acquire)
    }

    /// Applies what its [`Watching`] gave it since it last looked, and
    /// whether there was anything.
    fn take_wanted(&mut self) -> bool {
        let (folder, files) = {
            let mut wanted = lock(&self.shared.wanted);
            (wanted.folder.take(), wanted.files.take())
        };
        let applied = folder.is_some() || files.is_some();
        if let Some(folder) = folder
            && folder != self.folder
        {
            self.tree.unwalk_all();
            // Another folder: its limits are reported again.
            self.tree.over_folders = false;
            self.folder = folder;
            let context = Context {
                folder: self.folder.as_ref(),
                stop: &self.shared.stop,
            };
            if let Some(root) = self
                .folder
                .as_ref()
                .map(|folder| folder.root().to_path_buf())
            {
                self.tree.walk_under(&context, &root, Walk::Quiet);
            }
        }
        if let Some(files) = files {
            let context = Context {
                folder: self.folder.as_ref(),
                stop: &self.shared.stop,
            };
            self.tree.set_files(&context, files);
        }
        applied
    }

    /// Gives `report` what the tree holds for it, unless it was stopped:
    /// `false` then.
    fn flush(&mut self, report: &mut impl FnMut(Report)) -> bool {
        for out in self.tree.out.drain(..) {
            if self.shared.stop.load(Ordering::Acquire) {
                return false;
            }
            report(out);
        }
        true
    }
}

impl fmt::Debug for Watcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Watcher")
            .field("options", &self.options)
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

impl Watching {
    /// Watches `folder`, or none, in place of the folder it watched: the
    /// watcher walks it on its thread, then reports [`Report::Ready`].
    pub fn set_folder(&self, folder: Option<Folder>) {
        lock(&self.shared.wanted).folder = Some(folder);
        self.waker.wake();
    }

    /// Watches `files`, absolute paths with no symbolic link in them,
    /// such as open buffers' canonical paths, in place of the files it
    /// watched: the watcher watches the folder of each and reports only
    /// these names there, then reports [`Report::Ready`]. A path with no
    /// folder or name, or that is not absolute, is left out.
    pub fn set_files(&self, files: impl IntoIterator<Item = PathBuf>) {
        let files = files.into_iter().collect();
        lock(&self.shared.wanted).files = Some(files);
        self.waker.wake();
    }

    /// Stops the watcher: its [`run`](Watcher::run) returns, within one
    /// folder's listing if it is walking, and reports nothing more.
    pub fn stop(&self) {
        // `Release` pairs with the watcher's `Acquire`.
        self.shared.stop.store(true, Ordering::Release);
        self.waker.wake();
    }
}

impl fmt::Debug for Watching {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Watching").finish_non_exhaustive()
    }
}

/// The lock's data, whether or not a thread panicked holding it: what it
/// holds is replaced whole, never left half written.
fn lock(wanted: &Mutex<Wanted>) -> MutexGuard<'_, Wanted> {
    wanted.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The earlier of two deadlines, `None` being never.
fn earliest(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, None) => a,
        (None, b) => b,
    }
}

/// What the tree's work needs besides the tree.
struct Context<'a> {
    folder: Option<&'a Folder>,
    stop: &'a AtomicBool,
}

/// Whether a walk reports what it finds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// The folder was given: nothing in it changed.
    Quiet,
    /// The folder was made or moved in: everything in it is new.
    Report,
}

/// The folders watched or polled, by absolute path.
struct Tree {
    platform: platform::Watcher,
    dirs: BTreeMap<PathBuf, Dir>,
    by_watch: BTreeMap<WatchId, PathBuf>,
    most_watches: Option<usize>,
    most_folders: usize,
    most_polled: usize,
    /// The entries the listings of polled folders hold in all.
    held: usize,
    gather: Gather,
    /// Reports for the caller, in order.
    out: Vec<Report>,
    /// Whether [`Report::Limited`] was reported since every folder was
    /// last watched.
    limited: bool,
    /// Whether [`WorkspaceError::TooManyFolders`] was reported for the
    /// folder given.
    over_folders: bool,
    /// Whether [`WorkspaceError::TooManyPolled`] was reported since no
    /// folder was over it.
    over_polled: bool,
    /// The folders tracked whose problem was reported.
    problems: BTreeSet<PathBuf>,
    /// The folders whose ignore files changed, to walk again once the
    /// events at hand are handled: one write of an ignore file is several
    /// events.
    rewalk: BTreeSet<PathBuf>,
}

/// A folder watched or polled.
struct Dir {
    /// Whether the folder's walk reached it: every entry is reported, and
    /// a folder made in it is walked.
    walked: bool,
    /// The names of files given to watch in it: reported when it is not
    /// walked.
    names: BTreeSet<OsString>,
    how: How,
}

enum How {
    Watched(WatchId),
    Polled(Polled),
}

#[derive(Default)]
struct Polled {
    /// Its last listing, or `None` when it could not be listed.
    entries: Option<BTreeMap<OsString, Stamp>>,
    /// Whether a limit on watches is why it is polled.
    limited: bool,
    /// Whether its listing would pass the most entries polled listings
    /// hold: it is then not listed, only tried again to watch.
    over: bool,
}

/// What a poll compares of an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    kind: fs::FileType,
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    fn of(metadata: &fs::Metadata) -> Self {
        Self {
            kind: metadata.file_type(),
            len: metadata.len(),
            modified: metadata.modified().ok(),
        }
    }
}

impl Tree {
    fn new(platform: platform::Watcher, options: &WatchOptions) -> Self {
        Self {
            platform,
            dirs: BTreeMap::new(),
            by_watch: BTreeMap::new(),
            most_watches: options.most_watches,
            most_folders: options.most_folders,
            most_polled: options.most_polled,
            held: 0,
            gather: Gather::default(),
            out: Vec::new(),
            limited: false,
            over_folders: false,
            over_polled: false,
            problems: BTreeSet::new(),
            rewalk: BTreeSet::new(),
        }
    }

    /// Whether any folder is polled.
    fn polls(&self) -> bool {
        self.dirs
            .values()
            .any(|dir| matches!(dir.how, How::Polled(_)))
    }

    /// Handles one event of the system's.
    fn event(&mut self, context: &Context<'_>, event: Event) {
        match event {
            Event::Entry {
                watch,
                name,
                change,
                folder,
            } => {
                if let Some(dir) = self.by_watch.get(&watch).cloned() {
                    self.entry(context, &dir, &name, change, folder);
                }
            }
            Event::FolderGone { watch } | Event::Ended { watch } => {
                if let Some(dir) = self.by_watch.get(&watch).cloned() {
                    self.gather.add(dir.clone());
                    self.gone(context, &dir);
                }
            }
            Event::Overflow => {
                self.gather.everything();
                // Walked once the events at hand are handled, however many
                // overflows they hold.
                if let Some(root) = context.folder.map(|folder| folder.root().to_path_buf()) {
                    self.rewalk.insert(root);
                }
            }
            // Woken, which only makes the watcher look at what it is to
            // watch, and events a later `cargobay-platform` adds.
            _ => {}
        }
    }

    /// Handles a change to the entry `name` of the folder `dir`, from the
    /// system or a poll.
    fn entry(
        &mut self,
        context: &Context<'_>,
        dir: &Path,
        name: &OsStr,
        change: Change,
        folder: bool,
    ) {
        let Some(watched) = self.dirs.get(dir) else {
            return;
        };
        if !watched.walked {
            if watched.names.contains(name) {
                self.gather.add(dir.join(name));
            }
            return;
        }
        let path = dir.join(name);
        self.gather.add(path.clone());
        if folder {
            match change {
                Change::Created | Change::MovedIn => self.walk_under(context, &path, Walk::Report),
                Change::Removed | Change::MovedOut => self.gone(context, &path),
                Change::Modified => {}
            }
        } else if name == GIT_IGNORE || name == CARGOBAY_IGNORE {
            // The ignore rules of `dir` and below changed, so which of its
            // folders are included may have.
            self.gather.add(dir.to_path_buf());
            self.rewalk.insert(dir.to_path_buf());
        }
    }

    /// Walks again each folder whose ignore files changed, outermost
    /// first, a folder inside one walked already left out.
    fn rewalk(&mut self, context: &Context<'_>) {
        let mut walked: Vec<PathBuf> = Vec::new();
        for dir in std::mem::take(&mut self.rewalk) {
            if walked.iter().any(|done| dir.starts_with(done)) {
                continue;
            }
            self.walk_under(context, &dir, Walk::Quiet);
            walked.push(dir);
        }
    }

    /// Walks the folder `path` of the folder given, if the ignore rules
    /// include it, watching every folder the walk reaches and no longer
    /// any below `path` that it does not; or, if they do not include it,
    /// no longer watches it or anything below it.
    fn walk_under(&mut self, context: &Context<'_>, path: &Path, walk: Walk) {
        let Some(folder) = context.folder else {
            return;
        };
        let Some(rel) = folder.relative(path).map(Path::to_path_buf) else {
            return;
        };
        // Deeper than the walk goes, where nothing is tracked: not worth
        // the ignore files of every folder on its way.
        if rel.components().count() > Reach::DEFAULT.depth {
            return;
        }
        let limits = IgnoreLimits::DEFAULT;
        // Its problems, and the walk's, are the explorer's and search's to
        // show: the watcher only leaves out what it cannot use.
        let (ignore, _) = folder.ignore_for(&rel, &limits);
        if !rel.as_os_str().is_empty() && ignore.is_ignored(&rel, true) {
            for dir in self.walked_under(path) {
                self.unwalk(context, &dir);
            }
            return;
        }
        let before = self.walked_under(path);
        let mut seen = BTreeSet::new();
        let walked = files::walk_from(
            folder,
            &rel,
            ignore,
            &limits,
            Reach::DEFAULT,
            context.stop,
            |step| {
                match step {
                    Step::Folder(found) => {
                        let found = absolute(folder.root(), found);
                        self.track(context, &found, true);
                        if walk == Walk::Report && found != path {
                            self.gather.add(found.clone());
                        }
                        // Only what `before` can hold: a folder past the
                        // most tracked is not kept.
                        if self.dirs.contains_key(&found) {
                            seen.insert(found);
                        }
                    }
                    Step::File(found) => {
                        if walk == Walk::Report {
                            self.gather.add(absolute(folder.root(), found));
                        }
                    }
                }
                ControlFlow::Continue(())
            },
        );
        if walked.stopped {
            return;
        }
        for dir in before {
            if !seen.contains(&dir) {
                self.unwalk(context, &dir);
            }
        }
    }

    /// The walked folders at `path` and below it.
    fn walked_under(&self, path: &Path) -> Vec<PathBuf> {
        self.under(path)
            .into_iter()
            .filter(|dir| self.dirs.get(dir).is_some_and(|dir| dir.walked))
            .collect()
    }

    /// The folders tracked at `path` and below it: by the order of paths,
    /// which compares names, they follow `path` together.
    fn under(&self, path: &Path) -> Vec<PathBuf> {
        self.dirs
            .range::<Path, _>((Bound::Included(path), Bound::Unbounded))
            .map(|(dir, _)| dir)
            .take_while(|dir| dir.starts_with(path))
            .cloned()
            .collect()
    }

    /// Watches the folder `path`, or polls it when it cannot be watched,
    /// unless it is tracked already; `walked` when the walk reached it.
    fn track(&mut self, context: &Context<'_>, path: &Path, walked: bool) {
        if let Some(dir) = self.dirs.get_mut(path) {
            if walked && !dir.walked {
                // A poll now compares every entry, not only the names.
                dir.walked = true;
                self.rebase(context, path);
            }
            return;
        }
        // Folders of named files are never left out, so walked ones are at
        // most `most_folders`.
        if walked && self.dirs.len() >= self.most_folders {
            if !self.over_folders {
                self.over_folders = true;
                self.out
                    .push(Report::Limited(WorkspaceError::TooManyFolders {
                        most: self.most_folders,
                    }));
            }
            return;
        }
        let how = self.watch(path);
        let dir = Dir {
            walked,
            names: BTreeSet::new(),
            how,
        };
        self.dirs.insert(path.to_path_buf(), dir);
        self.rebase(context, path);
    }

    /// Watches `path`: [`How::Polled`] when it cannot, after reporting a
    /// limit or a problem.
    fn watch(&mut self, path: &Path) -> How {
        if let Some(most) = self.most_watches
            && self.by_watch.len() >= most
        {
            self.limit(WorkspaceError::TooManyWatches { most });
            return How::Polled(Polled {
                entries: None,
                limited: true,
                over: false,
            });
        }
        match self.platform.watch(path) {
            // The same folder by another path, such as a folder renamed
            // whose events are still to come, keeps its one watch, and is
            // polled here until that one ends.
            Ok(id) if self.by_watch.contains_key(&id) => How::Polled(Polled::default()),
            Ok(id) => {
                self.by_watch.insert(id, path.to_path_buf());
                How::Watched(id)
            }
            Err(source @ cargobay_platform::Error::WatchLimit { .. }) => {
                self.limit(WorkspaceError::Watch {
                    path: path.to_path_buf(),
                    source,
                });
                How::Polled(Polled {
                    entries: None,
                    limited: true,
                    over: false,
                })
            }
            // Gone, or a link put at its name, since it was named: polling
            // sees whether a folder comes back.
            Err(cargobay_platform::Error::NotAFolder { .. }) => How::Polled(Polled::default()),
            Err(cargobay_platform::Error::Io { source, .. })
                if source.kind() == io::ErrorKind::NotFound =>
            {
                How::Polled(Polled::default())
            }
            Err(source) => {
                if self.problems.insert(path.to_path_buf()) {
                    self.out.push(Report::Problem(WorkspaceError::Watch {
                        path: path.to_path_buf(),
                        source,
                    }));
                }
                How::Polled(Polled::default())
            }
        }
    }

    /// Reports `error` as [`Report::Limited`], unless it reported one
    /// already.
    fn limit(&mut self, error: WorkspaceError) {
        if !self.limited {
            self.limited = true;
            self.out.push(Report::Limited(error));
        }
    }

    /// Lists the polled folder `path` again as the base of its next poll.
    fn rebase(&mut self, context: &Context<'_>, path: &Path) {
        let Some(dir) = self.dirs.get(path) else {
            return;
        };
        if !matches!(dir.how, How::Polled(_)) {
            return;
        }
        let entries = list(context.folder, path, dir);
        self.hold(path, entries);
    }

    /// Keeps `entries` as the listing of the polled folder `path`, in
    /// place of the one it had, unless that would make the listings hold
    /// more than `most_polled` entries in all: the folder is then over,
    /// keeping none, and the limit is reported.
    fn hold(&mut self, path: &Path, entries: Option<BTreeMap<OsString, Stamp>>) {
        let Some(Dir {
            how: How::Polled(polled),
            ..
        }) = self.dirs.get_mut(path)
        else {
            return;
        };
        let old = polled.entries.take().map_or(0, |old| old.len());
        self.held = self.held.saturating_sub(old);
        let new = entries.as_ref().map_or(0, BTreeMap::len);
        if new > self.most_polled.saturating_sub(self.held) {
            polled.over = true;
            if !self.over_polled {
                self.over_polled = true;
                self.out
                    .push(Report::Limited(WorkspaceError::TooManyPolled {
                        most: self.most_polled,
                    }));
            }
        } else {
            polled.over = false;
            polled.entries = entries;
            self.held = self.held.saturating_add(new);
        }
    }

    /// Stops tracking the folder `path`, giving back what its listing
    /// held, and forgetting its problem.
    fn untrack(&mut self, path: &Path) -> Option<Dir> {
        let dir = self.dirs.remove(path)?;
        if let How::Polled(Polled {
            entries: Some(entries),
            ..
        }) = &dir.how
        {
            self.held = self.held.saturating_sub(entries.len());
        }
        self.problems.remove(path);
        Some(dir)
    }

    /// The walk no longer reaches the folder `path`, which is still
    /// there: it is no longer watched, unless it holds files given to
    /// watch.
    fn unwalk(&mut self, context: &Context<'_>, path: &Path) {
        let Some(dir) = self.dirs.get_mut(path) else {
            return;
        };
        dir.walked = false;
        if dir.names.is_empty() {
            self.forget(path);
        } else {
            self.rebase(context, path);
        }
    }

    /// No longer watches or walks any folder of the folder given.
    fn unwalk_all(&mut self) {
        let walked: Vec<PathBuf> = self
            .dirs
            .iter()
            .filter(|(_, dir)| dir.walked)
            .map(|(path, _)| path.clone())
            .collect();
        for path in walked {
            if let Some(dir) = self.dirs.get_mut(&path) {
                dir.walked = false;
                if dir.names.is_empty() {
                    self.forget(&path);
                }
            }
        }
    }

    /// The folder `path` was removed or moved, so it and every folder
    /// below it are no longer watched: a watch holds a folder, not its
    /// path. One that holds files given to watch, and the folder given,
    /// are polled at their paths, to see whether a folder comes back.
    fn gone(&mut self, context: &Context<'_>, path: &Path) {
        for gone in self.under(path) {
            let Some(dir) = self.untrack(&gone) else {
                continue;
            };
            if let How::Watched(id) = dir.how {
                self.unwatch(id);
            }
            let root = context.folder.is_some_and(|folder| folder.root() == gone);
            if root || !dir.names.is_empty() {
                let kept = Dir {
                    walked: root,
                    names: dir.names,
                    how: How::Polled(Polled::default()),
                };
                self.dirs.insert(gone.clone(), kept);
                self.rebase(context, &gone);
            }
        }
    }

    /// Stops tracking the folder `path`.
    fn forget(&mut self, path: &Path) {
        if let Some(Dir {
            how: How::Watched(id),
            ..
        }) = self.untrack(path)
        {
            self.unwatch(id);
        }
    }

    /// Removes the watch `id`.
    fn unwatch(&mut self, id: WatchId) {
        self.by_watch.remove(&id);
        // A watch the system will not remove still reports, but its events
        // are dropped, as `by_watch` no longer names it, and it ends with
        // the watcher.
        let _ = self.platform.unwatch(id);
    }

    /// Watches `files`' folders for their names, in place of those it
    /// watched.
    fn set_files(&mut self, context: &Context<'_>, files: BTreeSet<PathBuf>) {
        let mut wanted: BTreeMap<PathBuf, BTreeSet<OsString>> = BTreeMap::new();
        for file in &files {
            if !file.is_absolute() {
                continue;
            }
            if let (Some(dir), Some(name)) = (file.parent(), file.file_name()) {
                wanted
                    .entry(dir.to_path_buf())
                    .or_default()
                    .insert(name.to_os_string());
            }
        }
        let tracked: Vec<PathBuf> = self.dirs.keys().cloned().collect();
        for path in tracked {
            let names = wanted.remove(&path).unwrap_or_default();
            let Some(dir) = self.dirs.get_mut(&path) else {
                continue;
            };
            if dir.names == names {
                continue;
            }
            dir.names = names;
            if dir.names.is_empty() && !dir.walked {
                self.forget(&path);
            } else {
                self.rebase(context, &path);
            }
        }
        for (path, names) in wanted {
            let how = self.watch(&path);
            self.dirs.insert(
                path.clone(),
                Dir {
                    walked: false,
                    names,
                    how,
                },
            );
            self.rebase(context, &path);
        }
    }

    /// Polls every polled folder: tries to watch it again, unless a limit
    /// on watches was met in this pass already, then lists it and handles
    /// what changed since its last listing as the system's events. A
    /// folder over the most entries polled is not listed; once it is
    /// watched, it is reported changed, and walked again if it was walked.
    fn poll(&mut self, context: &Context<'_>) {
        let polled: Vec<PathBuf> = self
            .dirs
            .iter()
            .filter(|(_, dir)| matches!(dir.how, How::Polled(_)))
            .map(|(path, _)| path.clone())
            .collect();
        let mut limited = false;
        for path in polled {
            let Some(Dir {
                how: How::Polled(polled),
                ..
            }) = self.dirs.get_mut(&path)
            else {
                continue;
            };
            let old = polled.entries.take();
            self.held = self
                .held
                .saturating_sub(old.as_ref().map_or(0, BTreeMap::len));
            let was_limited = polled.limited;
            let over = polled.over;
            // Watched before it is listed, so that nothing made between the
            // two is missed.
            let how = if limited {
                How::Polled(Polled {
                    entries: None,
                    limited: was_limited,
                    over,
                })
            } else {
                self.watch(&path)
            };
            if let How::Polled(Polled { limited: true, .. }) = how {
                limited = true;
            }
            let Some(dir) = self.dirs.get_mut(&path) else {
                continue;
            };
            if over {
                let walked = dir.walked;
                dir.how = match how {
                    How::Watched(id) => How::Watched(id),
                    How::Polled(polled) => How::Polled(Polled {
                        entries: None,
                        limited: polled.limited,
                        over: true,
                    }),
                };
                if matches!(dir.how, How::Watched(_)) {
                    // Unseen while it was over: anything in it may have
                    // changed, and folders may have been made in it.
                    self.gather.add(path.clone());
                    if walked {
                        self.walk_under(context, &path, Walk::Quiet);
                    }
                }
                continue;
            }
            let new = list(context.folder, &path, dir);
            let changes = differences(old.as_ref(), new.as_ref());
            dir.how = match how {
                How::Watched(id) => How::Watched(id),
                How::Polled(polled) => How::Polled(Polled {
                    limited: polled.limited,
                    ..Polled::default()
                }),
            };
            self.hold(&path, new);
            for (name, change, folder) in changes {
                self.entry(context, &path, &name, change, folder);
            }
        }
        self.limited = self
            .dirs
            .values()
            .any(|dir| matches!(dir.how, How::Polled(Polled { limited: true, .. })));
        self.over_polled = self
            .dirs
            .values()
            .any(|dir| matches!(dir.how, How::Polled(Polled { over: true, .. })));
    }
}

/// `rel`, a path relative to `root`, as an absolute path: `root` itself
/// for `""`.
fn absolute(root: &Path, rel: &Path) -> PathBuf {
    if rel.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    }
}

/// Lists the folder `path` for a poll: every entry of a walked folder, up
/// to [`files::MAX_ENTRIES`], reached from the root without a symbolic
/// link, and the names given to watch in it; `None` when it cannot be
/// listed. Each entry is looked at without following a link.
fn list(folder: Option<&Folder>, path: &Path, dir: &Dir) -> Option<BTreeMap<OsString, Stamp>> {
    let mut entries = BTreeMap::new();
    let reached = dir
        .walked
        .then(|| {
            let folder = folder?;
            let rel = folder.relative(path)?;
            let real = folder::real_dir(folder.root(), rel)?;
            Some((folder, rel, real))
        })
        .flatten();
    if let Some((folder, rel, real)) = reached {
        for entry in fs::read_dir(real).ok()?.take(files::MAX_ENTRIES) {
            let Ok(entry) = entry else {
                continue;
            };
            if let Ok(metadata) = entry.metadata() {
                entries.insert(entry.file_name(), Stamp::of(&metadata));
            }
        }
        // A link put at a folder on its way while it was listed may have
        // made the listing another folder's: checked again, as the
        // explorer's listing is (`files`' `enter`).
        folder::real_dir(folder.root(), rel)?;
    } else if !fs::metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
        return None;
    }
    for name in &dir.names {
        if entries.contains_key(name) {
            continue;
        }
        if let Ok(metadata) = fs::symlink_metadata(path.join(name)) {
            entries.insert(name.clone(), Stamp::of(&metadata));
        }
    }
    Some(entries)
}

/// What changed between two listings of a folder, as the system's events
/// would say it: each name, its change, and whether it is a folder.
fn differences(
    old: Option<&BTreeMap<OsString, Stamp>>,
    new: Option<&BTreeMap<OsString, Stamp>>,
) -> Vec<(OsString, Change, bool)> {
    let empty = BTreeMap::new();
    let (old, new) = match (old, new) {
        (None, None) => return Vec::new(),
        (old, new) => (old.unwrap_or(&empty), new.unwrap_or(&empty)),
    };
    let mut changes = Vec::new();
    for (name, was) in old {
        match new.get(name) {
            None => changes.push((name.clone(), Change::Removed, was.kind.is_dir())),
            Some(is) if is.kind != was.kind => {
                changes.push((name.clone(), Change::Removed, was.kind.is_dir()));
                changes.push((name.clone(), Change::Created, is.kind.is_dir()));
            }
            Some(is) if is != was => {
                changes.push((name.clone(), Change::Modified, is.kind.is_dir()));
            }
            Some(_) => {}
        }
    }
    for (name, is) in new {
        if !old.contains_key(name) {
            changes.push((name.clone(), Change::Created, is.kind.is_dir()));
        }
    }
    changes
}

/// The paths gathered for the next report, and when.
#[derive(Debug, Default)]
struct Gather {
    paths: BTreeSet<PathBuf>,
    everything: bool,
    /// Whether a path was added since the last [`Gather::stamp`].
    added: bool,
    first: Option<Instant>,
    last: Option<Instant>,
}

impl Gather {
    /// Adds `path`: past [`MAX_PATHS`], everything.
    fn add(&mut self, path: PathBuf) {
        self.added = true;
        if self.everything {
            return;
        }
        self.paths.insert(path);
        if self.paths.len() > MAX_PATHS {
            self.everything();
        }
    }

    /// Makes the report everything.
    fn everything(&mut self) {
        self.added = true;
        self.everything = true;
        self.paths.clear();
    }

    /// Notes that what was added since the last stamp came at `now`.
    fn stamp(&mut self, now: Instant) {
        if self.added {
            self.added = false;
            self.first.get_or_insert(now);
            self.last = Some(now);
        }
    }

    /// When the gathered paths are due: `quiet` after the last, or `most`
    /// after the first, whichever is sooner; `None` when nothing is
    /// gathered, or the options put both past what an [`Instant`] holds.
    fn due(&self, options: &WatchOptions) -> Option<Instant> {
        let (first, last) = (self.first?, self.last?);
        earliest(
            last.checked_add(options.quiet),
            first.checked_add(options.most),
        )
    }

    /// The gathered paths, if they are due at `now`.
    fn take(&mut self, now: Instant, options: &WatchOptions) -> Option<Changes> {
        if self.due(options)? > now {
            return None;
        }
        let gathered = std::mem::take(self);
        Some(Changes {
            paths: gathered.paths.into_iter().collect(),
            everything: gathered.everything,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(quiet: u64, most: u64) -> WatchOptions {
        WatchOptions {
            quiet: Duration::from_millis(quiet),
            most: Duration::from_millis(most),
            ..WatchOptions::DEFAULT
        }
    }

    #[test]
    fn the_defaults_are_the_decisions() {
        assert_eq!(WatchOptions::default(), WatchOptions::DEFAULT);
        assert_eq!(WatchOptions::DEFAULT.quiet, Duration::from_millis(100));
        assert_eq!(WatchOptions::DEFAULT.most, Duration::from_secs(1));
        assert_eq!(WatchOptions::DEFAULT.poll, Duration::from_secs(2));
        assert_eq!(WatchOptions::DEFAULT.most_watches, None);
        assert_eq!(WatchOptions::DEFAULT.most_folders, 100_000);
        assert_eq!(WatchOptions::DEFAULT.most_polled, 100_000);
    }

    #[test]
    fn nothing_gathered_is_never_due() {
        let mut gather = Gather::default();
        let now = Instant::now();
        gather.stamp(now);
        assert_eq!(gather.due(&options(100, 1_000)), None);
        assert_eq!(gather.take(now, &options(100, 1_000)), None);
    }

    #[test]
    fn paths_are_due_once_quiet_passes_with_none_added() {
        let mut gather = Gather::default();
        let start = Instant::now();
        let ms = Duration::from_millis;
        gather.add(PathBuf::from("/p/b"));
        gather.add(PathBuf::from("/p/a"));
        gather.add(PathBuf::from("/p/b"));
        gather.stamp(start);
        let options = options(100, 1_000);
        assert_eq!(gather.due(&options), Some(start + ms(100)));
        assert_eq!(gather.take(start + ms(99), &options), None);
        gather.add(PathBuf::from("/p/c"));
        gather.stamp(start + ms(99));
        assert_eq!(gather.due(&options), Some(start + ms(199)));
        let changes = gather.take(start + ms(199), &options).expect("due");
        assert_eq!(
            changes.paths(),
            [
                PathBuf::from("/p/a"),
                PathBuf::from("/p/b"),
                PathBuf::from("/p/c")
            ]
        );
        assert!(!changes.is_everything());
        assert_eq!(gather.due(&options), None, "taken: nothing left");
    }

    #[test]
    fn a_steady_stream_is_due_at_most_after_its_first_path() {
        let mut gather = Gather::default();
        let start = Instant::now();
        let options = options(100, 1_000);
        for step in 0..=20_u64 {
            let now = start + Duration::from_millis(step * 50);
            gather.add(PathBuf::from(format!("/p/{step}")));
            gather.stamp(now);
            if step < 20 {
                assert_eq!(gather.take(now, &options), None, "{step}");
            }
        }
        assert_eq!(gather.due(&options), Some(start + Duration::from_secs(1)));
        let changes = gather
            .take(start + Duration::from_secs(1), &options)
            .expect("due at the most");
        assert_eq!(changes.paths().len(), 21);
    }

    #[test]
    fn past_the_most_paths_a_report_is_everything() {
        let mut gather = Gather::default();
        for index in 0..MAX_PATHS {
            gather.add(PathBuf::from(format!("/p/{index}")));
        }
        assert!(!gather.everything);
        assert_eq!(gather.paths.len(), MAX_PATHS);
        gather.add(PathBuf::from("/p/one-more"));
        gather.add(PathBuf::from("/p/and-another"));
        let now = Instant::now();
        gather.stamp(now);
        let changes = gather.take(now + Duration::from_secs(1), &options(100, 1_000));
        let changes = changes.expect("due");
        assert!(changes.is_everything());
        assert_eq!(changes.paths(), [] as [PathBuf; 0]);
        assert!(changes.affects(Path::new("/anything")));
    }

    #[test]
    fn options_past_what_an_instant_holds_leave_the_other_bound() {
        let mut gather = Gather::default();
        let now = Instant::now();
        gather.add(PathBuf::from("/p/a"));
        gather.stamp(now);
        let mut options = options(100, 1_000);
        options.most = Duration::MAX;
        assert_eq!(gather.due(&options), Some(now + Duration::from_millis(100)));
        options.quiet = Duration::MAX;
        assert_eq!(gather.due(&options), None);
    }

    #[test]
    fn a_path_is_affected_by_itself_and_the_folders_holding_it() {
        let changes = Changes {
            paths: vec![PathBuf::from("/p/gone"), PathBuf::from("/p/src/lib.rs")],
            everything: false,
        };
        assert!(changes.affects(Path::new("/p/src/lib.rs")));
        assert!(changes.affects(Path::new("/p/gone")));
        assert!(changes.affects(Path::new("/p/gone/deep/file.rs")));
        assert!(
            !changes.affects(Path::new("/p/src")),
            "a folder by its entry"
        );
        assert!(!changes.affects(Path::new("/p/src/main.rs")));
        assert!(!changes.affects(Path::new("/p/gone-too")));
        assert!(!Changes::default().affects(Path::new("/p")));
    }

    /// A tree on a real watcher over a fresh folder holding `src/`, its
    /// folder, and the stop flag its walks look at; `None` on a system that
    /// cannot watch, after checking that it says so.
    fn tree(name: &str) -> Option<(Tree, Folder, AtomicBool)> {
        tree_with(name, &WatchOptions::DEFAULT)
    }

    /// [`tree`] with `options`.
    fn tree_with(name: &str, options: &WatchOptions) -> Option<(Tree, Folder, AtomicBool)> {
        let platform = match platform::Watcher::new() {
            Ok(platform) => platform,
            Err(cargobay_platform::Error::Unsupported { what, .. }) => {
                assert_ne!(std::env::consts::OS, "linux", "Linux watches folders");
                assert_eq!(what, "file watching");
                return None;
            }
            Err(other) => panic!("no watcher: {other}"),
        };
        let dir = std::env::temp_dir().join(format!(
            "cargobay-workspace-watch-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).expect("mkdir");
        let folder = Folder::open(&dir).expect("open");
        Some((Tree::new(platform, options), folder, AtomicBool::new(false)))
    }

    fn tracked(tree: &Tree) -> Vec<(PathBuf, bool, bool)> {
        tree.dirs
            .iter()
            .map(|(path, dir)| (path.clone(), dir.walked, matches!(dir.how, How::Watched(_))))
            .collect()
    }

    #[test]
    fn an_overflow_reports_everything_and_walks_the_folder_again() {
        let Some((mut tree, folder, stop)) = tree("overflow") else {
            return;
        };
        let root = folder.root().to_path_buf();
        let context = Context {
            folder: Some(&folder),
            stop: &stop,
        };
        tree.walk_under(&context, &root, Walk::Quiet);
        assert_eq!(
            tracked(&tree),
            [(root.clone(), true, true), (root.join("src"), true, true)]
        );
        assert!(
            tree.gather.paths.is_empty(),
            "a folder given changed nothing"
        );
        // Made while events are lost: only the walk after the overflow sees it.
        fs::create_dir(root.join("made")).expect("mkdir");
        fs::remove_dir(root.join("src")).expect("rmdir");
        tree.event(&context, Event::Overflow);
        tree.event(&context, Event::Overflow);
        assert!(tree.gather.everything);
        assert_eq!(
            tree.rewalk,
            BTreeSet::from([root.clone()]),
            "two overflows, one walk once the events are handled"
        );
        tree.rewalk(&context);
        assert_eq!(
            tracked(&tree),
            [(root.clone(), true, true), (root.join("made"), true, true)]
        );
        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn the_folder_gone_is_polled_and_walked_again_when_it_comes_back() {
        let Some((mut tree, folder, stop)) = tree("root") else {
            return;
        };
        let root = folder.root().to_path_buf();
        let context = Context {
            folder: Some(&folder),
            stop: &stop,
        };
        tree.walk_under(&context, &root, Walk::Quiet);
        let watch = tree
            .by_watch
            .iter()
            .find_map(|(watch, path)| (path == &root).then_some(*watch))
            .expect("the root is watched");
        fs::remove_dir_all(&root).expect("remove the folder");
        tree.event(&context, Event::FolderGone { watch });
        assert_eq!(tracked(&tree), [(root.clone(), true, false)]);
        assert!(tree.by_watch.is_empty(), "{:?}", tree.by_watch);
        assert_eq!(tree.gather.paths, BTreeSet::from([root.clone()]));

        tree.poll(&context);
        assert_eq!(tracked(&tree), [(root.clone(), true, false)], "still gone");
        fs::create_dir_all(root.join("back")).expect("make it again");
        fs::write(root.join("file"), b"").expect("write");
        tree.poll(&context);
        assert_eq!(
            tracked(&tree),
            [(root.clone(), true, true), (root.join("back"), true, true)]
        );
        assert_eq!(
            tree.gather.paths,
            BTreeSet::from([root.clone(), root.join("back"), root.join("file")])
        );
        assert!(!tree.polls());
        fs::remove_dir_all(&root).expect("clean up");
    }

    /// The reports that `tree` holds for its caller, as text.
    fn reported(tree: &mut Tree) -> Vec<String> {
        tree.out
            .drain(..)
            .map(|report| match report {
                Report::Ready => "ready".to_string(),
                Report::Changed(changes) => format!("changed {:?}", changes.paths()),
                Report::Limited(error) => format!("limited: {error}"),
                Report::Problem(error) => format!("problem: {error}"),
            })
            .collect()
    }

    #[test]
    fn past_the_most_folders_the_rest_are_left_out_and_the_limit_reported_once() {
        let options = WatchOptions {
            most_folders: 3,
            ..WatchOptions::DEFAULT
        };
        let Some((mut tree, folder, stop)) = tree_with("most-folders", &options) else {
            return;
        };
        let root = folder.root().to_path_buf();
        for name in ["a", "b", "c"] {
            fs::create_dir(root.join(name)).expect("mkdir");
        }
        fs::write(root.join("c").join("named"), b"").expect("write");
        let context = Context {
            folder: Some(&folder),
            stop: &stop,
        };
        tree.walk_under(&context, &root, Walk::Quiet);
        assert_eq!(
            tracked(&tree),
            [
                (root.clone(), true, true),
                (root.join("a"), true, true),
                (root.join("b"), true, true)
            ]
        );
        assert_eq!(
            reported(&mut tree),
            [
                "limited: Cargobay watches at most 3 folders of a folder for changes, and does \
              not see changes in the others"
            ]
        );
        tree.walk_under(&context, &root, Walk::Quiet);
        assert_eq!(reported(&mut tree), Vec::<String>::new(), "reported once");
        // A named file's folder is never left out.
        tree.set_files(&context, BTreeSet::from([root.join("c").join("named")]));
        assert_eq!(tracked(&tree).len(), 4);
        assert_eq!(tracked(&tree)[3], (root.join("c"), false, true));
        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn past_the_most_polled_entries_a_folder_is_not_listed_until_it_can_be_watched() {
        let options = WatchOptions {
            most_watches: Some(1),
            most_polled: 2,
            ..WatchOptions::DEFAULT
        };
        let Some((mut tree, folder, stop)) = tree_with("most-polled", &options) else {
            return;
        };
        let root = folder.root().to_path_buf();
        fs::create_dir(root.join("a")).expect("mkdir");
        fs::write(root.join("a").join("1"), b"").expect("write");
        fs::write(root.join("a").join("2"), b"").expect("write");
        fs::create_dir(root.join("b")).expect("mkdir");
        fs::write(root.join("b").join("1"), b"").expect("write");
        let context = Context {
            folder: Some(&folder),
            stop: &stop,
        };
        // The root takes the one watch; `a` holds its 2 entries, `b` is over.
        tree.walk_under(&context, &root, Walk::Quiet);
        assert_eq!(
            reported(&mut tree),
            [
                "limited: Cargobay watches at most 1 folders for changes, and checks the others \
                 now and then",
                "limited: Cargobay checks at most 2 entries of the folders it cannot watch, and \
                 does not see changes in the others until it can watch them"
            ]
        );
        assert_eq!(tree.held, 2);
        let over = |tree: &Tree, name: &str| {
            matches!(
                tree.dirs.get(&root.join(name)).map(|dir| &dir.how),
                Some(How::Polled(Polled {
                    over: true,
                    entries: None,
                    ..
                }))
            )
        };
        assert!(over(&tree, "b"));
        assert!(!over(&tree, "a") && !over(&tree, "src"));

        // A poll sees `a`'s change, and does not list `b`.
        fs::write(root.join("a").join("1"), b"longer").expect("write");
        fs::write(root.join("b").join("2"), b"").expect("write");
        tree.poll(&context);
        assert_eq!(
            tree.gather.paths,
            BTreeSet::from([root.join("a").join("1")])
        );
        assert!(over(&tree, "b"));
        assert_eq!(tree.held, 2);
        assert_eq!(reported(&mut tree), Vec::<String>::new(), "reported once");

        // Once it can be watched, `b` is reported changed.
        tree.most_watches = None;
        tree.poll(&context);
        assert!(tree.gather.paths.contains(&root.join("b")));
        assert!(!tree.polls());
        assert_eq!(tree.held, 0);
        assert!(!tree.over_polled);
        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn a_folder_made_deeper_than_the_walk_goes_is_not_watched() {
        let Some((mut tree, folder, stop)) = tree("deep") else {
            return;
        };
        let root = folder.root().to_path_buf();
        let mut deepest = root.clone();
        for _ in 0..files::MAX_WALK_DEPTH {
            deepest.push("d");
        }
        fs::create_dir_all(&deepest).expect("mkdir");
        let context = Context {
            folder: Some(&folder),
            stop: &stop,
        };
        tree.walk_under(&context, &root, Walk::Quiet);
        assert!(tree.dirs.contains_key(&deepest), "as deep as the walk goes");
        fs::create_dir(deepest.join("d")).expect("one deeper");
        tree.entry(&context, &deepest, OsStr::new("d"), Change::Created, true);
        assert!(tree.gather.paths.contains(&deepest.join("d")), "reported");
        assert!(!tree.dirs.contains_key(&deepest.join("d")), "not watched");
        fs::remove_dir_all(&root).expect("clean up");
    }

    #[test]
    fn a_problem_is_reported_again_once_its_folder_was_forgotten() {
        let Some((mut tree, folder, stop)) = tree("problem") else {
            return;
        };
        let context = Context {
            folder: Some(&folder),
            stop: &stop,
        };
        let file = PathBuf::from("/no\0such/file");
        let problem = "problem: cannot watch `/no\\u{0}such` for changes, so it is checked \
                       now and then instead: inotify_add_watch: invalid input parameter";
        tree.set_files(&context, BTreeSet::from([file.clone()]));
        tree.set_files(&context, BTreeSet::from([file.clone()]));
        assert_eq!(reported(&mut tree), [problem], "once while it is named");
        tree.set_files(&context, BTreeSet::new());
        assert!(tree.problems.is_empty());
        tree.set_files(&context, BTreeSet::from([file]));
        assert_eq!(reported(&mut tree), [problem], "again once named again");
        fs::remove_dir_all(folder.root()).expect("clean up");
    }

    fn stamp(kind_of: &Path, len: u64, seconds: u64) -> Stamp {
        Stamp {
            kind: fs::symlink_metadata(kind_of).expect("a kind").file_type(),
            len,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)),
        }
    }

    #[test]
    fn two_listings_differ_as_the_systems_events_would() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let file = dir.join("Cargo.toml");
        let folder = dir.join("src");
        let name = |name: &str| OsString::from(name);
        let old = BTreeMap::from([
            (name("kept"), stamp(&file, 1, 1)),
            (name("written"), stamp(&file, 1, 1)),
            (name("touched"), stamp(&file, 1, 1)),
            (name("removed"), stamp(&folder, 0, 1)),
            (name("became-a-folder"), stamp(&file, 1, 1)),
        ]);
        let new = BTreeMap::from([
            (name("kept"), stamp(&file, 1, 1)),
            (name("written"), stamp(&file, 2, 1)),
            (name("touched"), stamp(&file, 1, 2)),
            (name("became-a-folder"), stamp(&folder, 0, 1)),
            (name("made"), stamp(&file, 0, 3)),
        ]);
        assert_eq!(
            differences(Some(&old), Some(&new)),
            [
                (name("became-a-folder"), Change::Removed, false),
                (name("became-a-folder"), Change::Created, true),
                (name("removed"), Change::Removed, true),
                (name("touched"), Change::Modified, false),
                (name("written"), Change::Modified, false),
                (name("made"), Change::Created, false),
            ]
        );
        assert_eq!(differences(None, None), []);
        assert_eq!(
            differences(
                None,
                Some(&BTreeMap::from([(name("a"), stamp(&folder, 0, 1))]))
            ),
            [(name("a"), Change::Created, true)]
        );
        assert_eq!(
            differences(
                Some(&BTreeMap::from([(name("a"), stamp(&file, 0, 1))])),
                None
            ),
            [(name("a"), Change::Removed, false)]
        );
    }
}
