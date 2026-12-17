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

//! The work the binary hands its workers, and what each piece of it sends
//! back (M4.3, ADR-0082).
//!
//! Everything that touches the file system is a [`Job`], so that the main
//! thread never waits on it (`AGENTS.md` rule 6): `workspace`'s loads,
//! saves and folder reads, and the binary's own work of opening a folder,
//! trusting it and saving its session. So is every search and replacement
//! of a find widget, which a regular expression can make take long
//! (M4.16, ADR-0088), and the Search view's search of the folder, the
//! file finder's read of its files and each ranking of them (M4.4,
//! ADR-0096). [`Job::run_with`] does the work, on the worker that calls
//! it, and returns a [`Done`] for the main loop; a search also hands each
//! file's matches on as it finds them.

use std::fmt;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use cargobay_core::path;
use cargobay_editor::find::{FindDone, FindJob, JobId, ReplaceDone, ReplaceJob};
use cargobay_workspace::WorkspaceError;
use cargobay_workspace::buffers::{BufferId, LoadDone, LoadJob, SaveDone, SaveJob};
use cargobay_workspace::files::{IndexDone, IndexJob, RankDone, RankJob, ReadDirDone, ReadDirJob};
use cargobay_workspace::folder::Folder;
use cargobay_workspace::search::{FileResults, SearchDone, SearchId, SearchJob};
use cargobay_workspace::session::Session;
use cargobay_workspace::settings::SettingsFile;
use cargobay_workspace::trust::{self, TrustStore, Verdict};

/// Work for a worker.
#[derive(Debug)]
pub(crate) enum Job {
    /// Load a file the user opened into a buffer.
    Load(LoadJob),
    /// Load a file the session names into a buffer, only if its real
    /// path, its links followed, is inside the folder's canonical root,
    /// the second field: a link inside the folder may lead out of it
    /// (ADR-0083).
    Restore(LoadJob, PathBuf),
    /// Save a buffer.
    Save(SaveJob),
    /// Read a folder of the explorer.
    ReadDir(ReadDirJob),
    /// Open the folder the command line named.
    OpenFolder(OpenFolder),
    /// Trust the open folder, and read its settings.
    Trust(Box<TrustJob>),
    /// Save the open folder's session.
    SaveSession(Box<SessionJob>),
    /// Search a buffer for a find widget.
    Find(FindJob),
    /// Replace matches for a find widget.
    Replace(ReplaceJob),
    /// Search the open folder for the Search view.
    Search(SearchJob),
    /// Read the open folder's files for the file finder.
    Index(IndexJob),
    /// Rank the file finder's files for its query.
    Rank(RankJob),
}

/// What a [`Job`] did, for the main loop.
#[derive(Debug)]
pub(crate) enum Done {
    /// A load's result, and why it ran.
    Load(LoadDone, Opening),
    /// A file the session names, not read: its real path is outside the
    /// folder, or it could not be found. The path is the session's.
    Outside(PathBuf),
    /// A save's result.
    Save(SaveDone),
    /// A folder read's result.
    ReadDir(ReadDirDone),
    /// The folder, opened, or why it could not be.
    Folder(Box<FolderDone>),
    /// The folder, trusted, or why it could not be.
    Trusted(Box<TrustDone>),
    /// Whether the session was saved.
    SessionSaved(Result<(), WorkspaceError>),
    /// What a find widget's search found.
    Found(FindDone),
    /// What a find widget's replacement made.
    Replaced(ReplaceDone),
    /// One file's matches that a running search found, handed on before
    /// the search ends.
    SearchFound(FileResults),
    /// What a search did, once it ended.
    Searched(SearchDone),
    /// The folder's files, read for the file finder.
    Indexed(IndexDone),
    /// The file finder's files, ranked for a query.
    Ranked(RankDone),
    /// A job of this kind panicked, which is a bug: what it would have
    /// sent back is lost.
    Panicked(Kind),
}

/// Why a file is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opening {
    /// The user opened it: it shows in an editor once loaded.
    User,
    /// The session restores it: it shows once every file of the session
    /// is loaded.
    Restore,
}

/// What a [`Job`] does, for the log and the toasts: never a path or a
/// file's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// [`Job::Load`] ([`Opening::User`]) or [`Job::Restore`]
    /// ([`Opening::Restore`]).
    Load(Opening),
    /// [`Job::Save`], of the buffer it names, so that a save that panicked
    /// is no longer waited for at close (ADR-0083).
    Save(BufferId),
    /// [`Job::ReadDir`].
    ReadDir,
    /// [`Job::OpenFolder`].
    OpenFolder,
    /// [`Job::Trust`].
    Trust,
    /// [`Job::SaveSession`].
    SaveSession,
    /// [`Job::Find`], with its id, so that a search that panicked is no
    /// longer waited for.
    Find(JobId),
    /// [`Job::Replace`], with its id, so that a replacement that panicked
    /// is no longer waited for.
    Replace(JobId),
    /// [`Job::Search`], with its search's id, so that a search that
    /// panicked is no longer waited for.
    Search(SearchId),
    /// [`Job::Index`].
    Index,
    /// [`Job::Rank`].
    Rank,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Load(_) => "file load",
            Self::Save(_) => "file save",
            Self::ReadDir => "folder read",
            Self::OpenFolder => "folder open",
            Self::Trust => "trust",
            Self::SaveSession => "session save",
            Self::Find(_) => "find",
            Self::Replace(_) => "replace",
            Self::Search(_) => "project search",
            Self::Index => "file finder's read",
            Self::Rank => "file finder's ranking",
        })
    }
}

/// Opening a folder: the path the command line gave, and where the user's
/// data and home folders are, if they are known.
#[derive(Clone, Debug)]
pub(crate) struct OpenFolder {
    /// The folder's path, as given.
    pub(crate) path: PathBuf,
    /// The user data folder, which holds `trust.toml` and `sessions/`.
    pub(crate) data_dir: Option<PathBuf>,
    /// The user's home folder, which is never trusted (ADR-0070).
    pub(crate) home: Option<PathBuf>,
}

/// A folder, opened ([`Job::OpenFolder`]).
#[derive(Debug)]
pub(crate) struct FolderDone {
    /// The path given.
    pub(crate) path: PathBuf,
    /// The folder and what was read of it, or why it could not be opened.
    pub(crate) result: Result<OpenedFolder, WorkspaceError>,
}

/// What opening a folder read.
#[derive(Debug)]
pub(crate) struct OpenedFolder {
    /// The folder, by its canonical path.
    pub(crate) folder: Folder,
    /// The folders the user trusts, from `trust.toml`; `None` if the user
    /// data folder is not known.
    pub(crate) store: Option<TrustStore>,
    /// What the check before trust found (ADR-0078).
    pub(crate) verdict: Verdict,
    /// The folder's session, if it has one.
    pub(crate) session: Result<Option<Session>, WorkspaceError>,
    /// The folder's `.cargobay/settings.toml`, read only if the store
    /// trusts the folder and the check found nothing about it.
    pub(crate) settings: Option<SettingsFile>,
}

/// Trusting the open folder.
#[derive(Debug)]
pub(crate) struct TrustJob {
    /// The store, which the job gives back.
    pub(crate) store: TrustStore,
    /// The folder to trust.
    pub(crate) folder: Folder,
}

/// The open folder, trusted ([`Job::Trust`]).
#[derive(Debug)]
pub(crate) struct TrustDone {
    /// The store, given back, with the grant if it was saved.
    pub(crate) store: TrustStore,
    /// Whether the grant was saved.
    pub(crate) result: Result<(), WorkspaceError>,
    /// The folder's settings file, read once it is trusted.
    pub(crate) settings: Option<SettingsFile>,
}

/// Saving a session.
#[derive(Debug)]
pub(crate) struct SessionJob {
    /// The session.
    pub(crate) session: Session,
    /// The user data folder it is saved in.
    pub(crate) data_dir: PathBuf,
}

impl Job {
    /// What the job does.
    pub(crate) fn kind(&self) -> Kind {
        match self {
            Self::Load(_) => Kind::Load(Opening::User),
            Self::Restore(..) => Kind::Load(Opening::Restore),
            Self::Save(job) => Kind::Save(job.id()),
            Self::ReadDir(_) => Kind::ReadDir,
            Self::OpenFolder(_) => Kind::OpenFolder,
            Self::Trust(_) => Kind::Trust,
            Self::SaveSession(_) => Kind::SaveSession,
            Self::Find(job) => Kind::Find(job.id()),
            Self::Replace(job) => Kind::Replace(job.id()),
            Self::Search(job) => Kind::Search(job.search()),
            Self::Index(_) => Kind::Index,
            Self::Rank(_) => Kind::Rank,
        }
    }

    /// Does the work, blocking on the file system, and returns what it
    /// did. A search hands each file's matches to `partial` as a
    /// [`Done::SearchFound`] as it finds them, and stops once `partial`
    /// breaks, as when the main loop is gone; no other job calls it.
    pub(crate) fn run_with(self, partial: &mut dyn FnMut(Done) -> ControlFlow<()>) -> Done {
        match self {
            Self::Load(job) => Done::Load(job.run(), Opening::User),
            Self::Restore(job, root) => restore_file(job, &root),
            Self::Save(job) => Done::Save(job.run()),
            Self::ReadDir(job) => Done::ReadDir(job.run()),
            Self::OpenFolder(job) => Done::Folder(Box::new(open_folder(job))),
            Self::Trust(job) => Done::Trusted(Box::new(trust_folder(*job))),
            Self::SaveSession(job) => Done::SessionSaved(job.session.save(&job.data_dir)),
            Self::Find(job) => Done::Found(job.run()),
            Self::Replace(job) => Done::Replaced(job.run()),
            Self::Search(job) => Done::Searched(job.run(|found| partial(Done::SearchFound(found)))),
            Self::Index(job) => Done::Indexed(job.run()),
            Self::Rank(job) => Done::Ranked(job.run()),
        }
    }

    /// Does the work as [`run_with`](Self::run_with) does, dropping a
    /// search's matches as it hands them on.
    #[cfg(test)]
    pub(crate) fn run(self) -> Done {
        self.run_with(&mut |_| ControlFlow::Continue(()))
    }
}

/// Loads the file of a session that `job` names if its real path is
/// inside `root`, the folder's canonical root; else [`Done::Outside`],
/// having read nothing. A file that cannot be found is not read either.
/// The binary makes `job` with `Buffers::open_in`, which loads the file
/// beneath the folder's held root, so a link swapped in between this check
/// and the open is refused there and nothing outside is read (M4.19,
/// ADR-0090); this check gives a file outside the folder its own result
/// rather than a load's error.
fn restore_file(job: LoadJob, root: &Path) -> Done {
    match path::canonicalize(job.path()) {
        Ok(real) if path::under(&real, root).is_some() => Done::Load(job.run(), Opening::Restore),
        Ok(_) | Err(_) => Done::Outside(job.path().to_path_buf()),
    }
}

/// The folder's settings file, read only when the store trusts the folder
/// and the check found nothing about it: a folder the check warns about
/// stays untrusted until the user picks **Trust**, and its file is read
/// only then ([`trust_folder`], ADR-0083).
pub(crate) fn clear_settings(
    store: Option<&TrustStore>,
    folder: &Folder,
    verdict: &Verdict,
) -> Option<SettingsFile> {
    let clear = matches!(verdict, Verdict::Allowed(warnings) if warnings.is_empty());
    store
        .filter(|_| clear)
        .and_then(|store| SettingsFile::workspace(folder, store))
}

/// Opens the folder `job` names: the folder, the trust store, the check
/// before trust, the session and, if the store trusts it and the check
/// found nothing, its settings.
fn open_folder(job: OpenFolder) -> FolderDone {
    let result = Folder::open(&job.path).map(|folder| {
        let home = job.home.as_deref();
        let store = job
            .data_dir
            .as_deref()
            .map(|data| TrustStore::load(data, home));
        let verdict = trust::check(&folder, home);
        let session = job
            .data_dir
            .as_deref()
            .map_or(Ok(None), |data| Session::load(data, &folder));
        let settings = clear_settings(store.as_ref(), &folder, &verdict);
        OpenedFolder {
            folder,
            store,
            verdict,
            session,
            settings,
        }
    });
    FolderDone {
        path: job.path,
        result,
    }
}

/// Trusts `job`'s folder, saving the grant, and reads its settings once
/// it is trusted.
fn trust_folder(job: TrustJob) -> TrustDone {
    let TrustJob { mut store, folder } = job;
    let result = store.trust(&folder);
    let settings = SettingsFile::workspace(&folder, &store);
    TrustDone {
        store,
        result,
        settings,
    }
}

/// Whether `path` is absolute: the home folder the trust check is given
/// is kept only then (ADR-0078).
pub(crate) fn absolute(path: Option<PathBuf>) -> Option<PathBuf> {
    path.filter(|path| Path::is_absolute(path))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use cargobay_workspace::buffers::{Buffers, SaveMode};
    use cargobay_workspace::folder::{CONFIG_DIR, SETTINGS_FILE};
    use cargobay_workspace::search::End;
    use cargobay_workspace::session::Layout;
    use cargobay_workspace::trust::{FILE_NAME, Refusal};

    use super::*;
    use crate::testing::{Scratch, absolute_path};

    #[test]
    fn opening_a_folder_reads_its_store_check_and_session_but_not_its_untrusted_settings() {
        let scratch = Scratch::new("jobs-open");
        let project = scratch.project();
        fs::create_dir_all(project.join(CONFIG_DIR)).unwrap();
        fs::write(
            project.join(CONFIG_DIR).join(SETTINGS_FILE),
            "editor.tab_size = 2\n",
        )
        .unwrap();
        let done = Job::OpenFolder(OpenFolder {
            path: project.clone(),
            data_dir: Some(scratch.data()),
            home: Some(scratch.home()),
        })
        .run();
        let Done::Folder(done) = done else {
            panic!("{done:?}")
        };
        assert_eq!(done.path, project);
        let opened = done.result.expect("the folder opens");
        assert_eq!(opened.folder.root(), path::canonicalize(&project).unwrap());
        let store = opened.store.expect("the data folder is known");
        assert!(store.grants().is_empty());
        assert_eq!(store.file(), scratch.data().join(FILE_NAME));
        assert!(matches!(opened.verdict, Verdict::Allowed(_)));
        assert_eq!(opened.session.expect("no session file"), None);
        assert!(
            opened.settings.is_none(),
            "an untrusted folder's are not read"
        );
    }

    #[test]
    fn a_trusted_folder_s_settings_are_read_when_it_opens_only_if_the_check_is_clear() {
        let scratch = Scratch::new("jobs-trusted");
        let project = scratch.project();
        fs::create_dir_all(project.join(CONFIG_DIR)).unwrap();
        fs::write(
            project.join(CONFIG_DIR).join(SETTINGS_FILE),
            "editor.tab_size = 2\n",
        )
        .unwrap();
        let folder = Folder::open(&project).unwrap();
        let mut store = TrustStore::load(&scratch.data(), Some(&scratch.home()));
        store.trust(&folder).expect("trusted");
        let Done::Folder(done) = Job::OpenFolder(OpenFolder {
            path: project,
            data_dir: Some(scratch.data()),
            home: Some(scratch.home()),
        })
        .run() else {
            panic!("not a folder")
        };
        let opened = done.result.expect("opens");
        // The scratch folder is under the temporary folder, which others
        // may write, so the check may warn: then the folder is untrusted
        // until **Trust**, and its file is read only then (ADR-0083).
        // `a_folder_s_settings_are_read_only_when_trusted_and_clear` checks
        // each verdict.
        let clear = matches!(&opened.verdict, Verdict::Allowed(warnings) if warnings.is_empty());
        assert_eq!(opened.settings.is_some(), clear, "{:?}", opened.verdict);
        if let Some(settings) = opened.settings {
            assert!(settings.exists());
            assert!(settings.problem().is_none());
        }
    }

    #[test]
    fn a_folder_with_no_data_folder_opens_with_no_store_or_session() {
        let scratch = Scratch::new("jobs-no-data");
        let Done::Folder(done) = Job::OpenFolder(OpenFolder {
            path: scratch.project(),
            data_dir: None,
            home: Some(scratch.home()),
        })
        .run() else {
            panic!("not a folder")
        };
        let opened = done.result.expect("opens");
        assert!(opened.store.is_none());
        assert_eq!(opened.session.expect("none"), None);
        assert!(opened.settings.is_none());
    }

    #[test]
    fn a_missing_folder_does_not_open() {
        let scratch = Scratch::new("jobs-missing");
        let missing = scratch.project().join("missing");
        let Done::Folder(done) = Job::OpenFolder(OpenFolder {
            path: missing.clone(),
            data_dir: Some(scratch.data()),
            home: Some(scratch.home()),
        })
        .run() else {
            panic!("not a folder")
        };
        assert_eq!(done.path, missing);
        assert!(
            matches!(done.result, Err(WorkspaceError::Path(_))),
            "{:?}",
            done.result.as_ref().err()
        );
    }

    #[test]
    fn the_home_folder_opens_refused() {
        let scratch = Scratch::new("jobs-home");
        let Done::Folder(done) = Job::OpenFolder(OpenFolder {
            path: scratch.home(),
            data_dir: Some(scratch.data()),
            home: Some(scratch.home()),
        })
        .run() else {
            panic!("not a folder")
        };
        let opened = done.result.expect("opens");
        assert_eq!(opened.verdict, Verdict::Refused(Refusal::Home));
    }

    #[test]
    fn trusting_saves_the_grant_and_reads_the_settings() {
        let scratch = Scratch::new("jobs-trust");
        let project = scratch.project();
        let folder = Folder::open(&project).unwrap();
        let store = TrustStore::load(&scratch.data(), Some(&scratch.home()));
        let Done::Trusted(done) = Job::Trust(Box::new(TrustJob {
            store,
            folder: folder.clone(),
        }))
        .run() else {
            panic!("not trusted")
        };
        assert_eq!(done.result.as_ref().map_err(ToString::to_string), Ok(&()));
        assert_eq!(done.store.grants(), [folder.root().to_path_buf()]);
        let saved = fs::read_to_string(scratch.data().join(FILE_NAME)).unwrap();
        assert!(saved.contains(&*folder.root().to_string_lossy()), "{saved}");
        let settings = done.settings.expect("trusted, so read");
        assert!(!settings.exists(), "the folder has none");
    }

    #[test]
    fn trusting_the_home_folder_is_refused_and_reads_nothing() {
        let scratch = Scratch::new("jobs-trust-home");
        let folder = Folder::open(scratch.home()).unwrap();
        let store = TrustStore::load(&scratch.data(), Some(&scratch.home()));
        let Done::Trusted(done) = Job::Trust(Box::new(TrustJob { store, folder })).run() else {
            panic!("not trusted")
        };
        assert!(
            matches!(done.result, Err(WorkspaceError::TrustRefused { .. })),
            "{:?}",
            done.result
        );
        assert!(done.settings.is_none());
        assert!(!scratch.data().join(FILE_NAME).exists());
    }

    #[test]
    fn a_session_saved_reads_back() {
        let scratch = Scratch::new("jobs-session");
        let folder = Folder::open(scratch.project()).unwrap();
        let session = Session::new(&folder);
        let Done::SessionSaved(result) = Job::SaveSession(Box::new(SessionJob {
            session: session.clone(),
            data_dir: scratch.data(),
        }))
        .run() else {
            panic!("not saved")
        };
        assert_eq!(result.map_err(|error| error.to_string()), Ok(()));
        let loaded = Session::load(&scratch.data(), &folder)
            .expect("reads")
            .expect("saved");
        assert_eq!(loaded, session);
        assert!(matches!(loaded.layout, Layout::Group(_)));
    }

    #[test]
    fn each_job_names_its_kind_and_never_its_path() {
        let job = Job::OpenFolder(OpenFolder {
            path: PathBuf::from("/secret/plans"),
            data_dir: None,
            home: None,
        });
        assert_eq!(job.kind(), Kind::OpenFolder);
        assert_eq!(job.kind().to_string(), "folder open");
        let scratch = Scratch::new("jobs-kinds");
        let file = scratch.project().join("notes.md");
        fs::write(&file, "x").unwrap();
        let mut buffers = Buffers::new();
        let id = buffers.finish_load(buffers.open(&file).run()).unwrap().id;
        let save = Job::Save(buffers.save(id, SaveMode::Check).unwrap());
        assert_eq!(save.kind(), Kind::Save(id), "a save names its buffer");
        assert_eq!(
            Job::Load(buffers.open(&file)).kind(),
            Kind::Load(Opening::User)
        );
        assert_eq!(
            Job::Restore(buffers.open(&file), scratch.project()).kind(),
            Kind::Load(Opening::Restore)
        );
        let names: Vec<String> = [
            Kind::Load(Opening::User),
            Kind::Save(id),
            Kind::ReadDir,
            Kind::OpenFolder,
            Kind::Trust,
            Kind::SaveSession,
            Kind::Find(JobId::new(1)),
            Kind::Replace(JobId::new(2)),
            Job::Search(search_job(&scratch)).kind(),
            Kind::Index,
            Kind::Rank,
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        assert_eq!(
            names,
            [
                "file load",
                "file save",
                "folder read",
                "folder open",
                "trust",
                "session save",
                "find",
                "replace",
                "project search",
                "file finder's read",
                "file finder's ranking"
            ]
        );
    }

    #[test]
    fn a_load_keeps_why_it_ran() {
        let scratch = Scratch::new("jobs-load");
        let file = scratch.project().join("notes.md");
        fs::write(&file, "# Notes\n").unwrap();
        let buffers = Buffers::new();
        let Done::Load(done, opening) = Job::Load(buffers.open(&file)).run() else {
            panic!("not a load")
        };
        assert_eq!(opening, Opening::User);
        assert_eq!(done.requested(), file);
        let root = path::canonicalize(scratch.project()).unwrap();
        let Done::Load(done, opening) = Job::Restore(buffers.open(&file), root).run() else {
            panic!("not a load")
        };
        assert_eq!(opening, Opening::Restore);
        assert_eq!(done.requested(), file);
        assert_eq!(
            done.canonical(),
            Some(path::canonicalize(&file).unwrap().as_path())
        );
    }

    #[test]
    fn a_restore_reads_only_a_file_whose_real_path_is_inside_the_root() {
        let scratch = Scratch::new("jobs-restore");
        let file = scratch.project().join("notes.md");
        fs::write(&file, "x").unwrap();
        let root = path::canonicalize(scratch.project()).unwrap();
        let buffers = Buffers::new();
        let inside = Job::Restore(buffers.open(root.join("notes.md")), root.clone()).run();
        assert!(
            matches!(&inside, Done::Load(done, Opening::Restore) if done.canonical().is_some()),
            "{inside:?}"
        );
        // Outside its root, as a file reached by a link out of the folder
        // is: not read.
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        let outside = Job::Restore(buffers.open(root.join("notes.md")), sub).run();
        assert!(
            matches!(&outside, Done::Outside(path) if *path == root.join("notes.md")),
            "{outside:?}"
        );
        let missing = Job::Restore(buffers.open(root.join("gone.md")), root.clone()).run();
        assert!(
            matches!(&missing, Done::Outside(path) if *path == root.join("gone.md")),
            "{missing:?}"
        );
    }

    #[test]
    fn a_folder_s_settings_are_read_only_when_trusted_and_clear() {
        let scratch = Scratch::new("jobs-clear");
        let project = scratch.project();
        fs::create_dir_all(project.join(CONFIG_DIR)).unwrap();
        fs::write(
            project.join(CONFIG_DIR).join(SETTINGS_FILE),
            "editor.tab_size = 2\n",
        )
        .unwrap();
        let folder = Folder::open(&project).unwrap();
        let mut store = TrustStore::load(&scratch.data(), Some(&scratch.home()));
        let clear = Verdict::Allowed(Vec::new());
        assert!(
            clear_settings(Some(&store), &folder, &clear).is_none(),
            "not trusted"
        );
        store.trust(&folder).unwrap();
        assert!(clear_settings(Some(&store), &folder, &clear).is_some());
        let warned = Verdict::Allowed(vec![trust::Warning {
            folder: folder.root().to_path_buf(),
            concern: trust::Concern::OthersWrite,
        }]);
        assert!(
            clear_settings(Some(&store), &folder, &warned).is_none(),
            "warned: untrusted until Trust"
        );
        let refused = Verdict::Refused(Refusal::Home);
        assert!(clear_settings(Some(&store), &folder, &refused).is_none());
        assert!(clear_settings(None, &folder, &clear).is_none(), "no store");
    }

    /// A search of `cat` in a project of two files that hold it.
    fn search_job(scratch: &Scratch) -> SearchJob {
        let project = scratch.project();
        fs::write(project.join("a.txt"), "cat\n").unwrap();
        fs::write(project.join("b.txt"), "a cat\n").unwrap();
        let folder = Folder::open(&project).unwrap();
        let pattern = cargobay_workspace::search::Query::new("cat")
            .compile()
            .unwrap();
        cargobay_workspace::search::ProjectSearch::new().start(&folder, pattern, &Buffers::new())
    }

    #[test]
    fn a_search_hands_on_each_file_s_matches_before_it_ends() {
        let scratch = Scratch::new("jobs-search");
        let job = Job::Search(search_job(&scratch));
        assert!(matches!(job.kind(), Kind::Search(_)));
        let mut handed = Vec::new();
        let done = job.run_with(&mut |partial| {
            handed.push(partial);
            ControlFlow::Continue(())
        });
        let paths: Vec<PathBuf> = handed
            .iter()
            .map(|partial| match partial {
                Done::SearchFound(found) => found.path().to_path_buf(),
                other => panic!("not a file's matches: {other:?}"),
            })
            .collect();
        assert_eq!(paths, [PathBuf::from("a.txt"), PathBuf::from("b.txt")]);
        let Done::Searched(done) = done else {
            panic!("{done:?}")
        };
        assert_eq!(done.summary().matches, 2);
        assert_eq!(done.summary().end, End::Finished);
    }

    #[test]
    fn a_search_whose_partial_results_have_nowhere_to_go_stops() {
        let scratch = Scratch::new("jobs-search-stop");
        let job = Job::Search(search_job(&scratch));
        let mut handed = 0;
        let done = job.run_with(&mut |_| {
            handed += 1;
            ControlFlow::Break(())
        });
        assert_eq!(handed, 1, "it stopped after the first");
        let Done::Searched(done) = done else {
            panic!("{done:?}")
        };
        assert_eq!(done.summary().end, End::Stopped);
        assert_eq!(done.summary().files_with_matches, 1);
    }

    #[test]
    fn the_finder_s_read_and_ranking_run_as_jobs() {
        let scratch = Scratch::new("jobs-finder");
        let project = scratch.project();
        fs::write(project.join("main.rs"), "").unwrap();
        fs::write(project.join("notes.md"), "").unwrap();
        let folder = Folder::open(&project).unwrap();
        let mut finder = cargobay_workspace::files::Finder::new();
        let job = Job::Index(finder.read(&folder));
        assert_eq!(job.kind(), Kind::Index);
        let Done::Indexed(done) = job.run() else {
            panic!("not a read")
        };
        assert!(finder.finish_read(done));
        let job = Job::Rank(finder.rank("md").unwrap());
        assert_eq!(job.kind(), Kind::Rank);
        let Done::Ranked(done) = job.run() else {
            panic!("not a ranking")
        };
        let ranking = finder.finish_rank(done).unwrap();
        let paths: Vec<&Path> = ranking.matches.iter().map(|r| r.path.as_path()).collect();
        assert_eq!(paths, [Path::new("notes.md")]);
    }

    #[test]
    fn only_an_absolute_home_folder_is_kept() {
        assert_eq!(
            absolute(Some(absolute_path("/home/me"))),
            Some(absolute_path("/home/me"))
        );
        assert_eq!(absolute(Some(PathBuf::from("me"))), None);
        assert_eq!(absolute(None), None);
    }
}
