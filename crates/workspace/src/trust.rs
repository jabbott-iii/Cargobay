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

//! Workspace trust: the folders the user trusts to run their code
//! (ADR-0014).
//!
//! New in Cargobay (M4.7, ADR-0067).
//!
//! A folder opens untrusted. Until the user trusts it, Cargobay runs none
//! of its code: no tasks, no build scripts or proc macros in
//! rust-analyzer, no Gradle, no plugins from it, and its own
//! `.cargobay/settings.toml` is not read ([`settings`](crate::settings)).
//! One prompt (built in M4.13, shown by the binary from M4.3) trusts it,
//! and the decision persists.
//!
//! # Grants
//!
//! A [`TrustStore`] holds grants: canonical paths of folders the user
//! trusted. A folder is trusted when it is a grant, or is inside one
//! ([`cargobay_core::path::under`]), since trusting a folder already runs
//! the build scripts of the folders in it. So trusting a folder also
//! trusts whatever is cloned or unpacked inside it later, and trusting a
//! home folder trusts everything under it. Only grants are stored: a
//! declined prompt stores nothing, so the folder asks again next time.
//!
//! # The file
//!
//! The grants are in [`FILE_NAME`], `trust.toml` in the user data folder
//! (`platform::paths::user_dirs`, on Linux `$XDG_DATA_HOME/cargobay`):
//!
//! ```toml
//! # The folders the user trusts (ADR-0014). Cargobay writes this file.
//! version = 1
//! folders = ["/home/me/src/cargobay"]
//! ```
//!
//! [`TrustStore::trust`] and [`TrustStore::revoke`] read the file again
//! just before they change it, so a grant another Cargobay made since is
//! kept, then save it with [`cargobay_text::file::save`], through a
//! temporary file and a rename. A file that cannot be used, because it
//! cannot be read, is larger than [`MAX_FILE_BYTES`], is not TOML, has a
//! `version` other than [`VERSION`], or holds anything but at most
//! [`MAX_GRANTS`] absolute paths free of `.` and `..` and spelled as their
//! names join, grants nothing, and
//! is never overwritten: trusting fails with
//! [`WorkspaceError::Unwritable`] until the user fixes or removes it. A
//! folder whose path is not UTF-8 cannot be trusted, since TOML holds only
//! text.
//!
//! Everything that reads or writes the file blocks, so call it on a
//! worker.
//!
//! # Folders that are never trusted
//!
//! A grant covers every folder inside it, so three folders are never
//! granted, whatever the user answers (M4.14, ADR-0070, ADR-0077): the
//! root folder (`/`), the user's home folder, and a folder that holds the
//! home folder, such as `/home` ([`Refusal`]). Such a folder still opens,
//! untrusted. [`TrustStore::trust`] refuses it and writes nothing, and a
//! grant of one found in the file, written there by hand, trusts nothing:
//! it stays in [`TrustStore::grants`], so that
//! [`TrustStore::revoke`] can remove it, and each read of the file logs a
//! warning naming it.
//!
//! The store learns the home folder when it is loaded, and compares a
//! folder with it as given and as [`path::resolve`] gives it: its
//! canonical path, which differs when the home folder is reached through
//! a symbolic link, or, where it does not exist, the path it would have.
//! With no home folder known, or one that is not an absolute path (an
//! empty one included), only the root folder is refused, and the second
//! is logged (ADR-0078).
//!
//! # Checking a folder before it is trusted
//!
//! [`check`] says whether the trust prompt may offer to trust a folder,
//! and what it warns about first ([`Verdict`]). A grant is a path, so it
//! outlives the folder: once any folder on the path is deleted or renamed,
//! whoever may write the folder above it can make the path name a folder
//! of their own, which the grant then trusts. So the check reads the
//! metadata of the folder and of every folder above it, up to the root
//! folder, through [`cargobay_platform::file::metadata`], and warns about
//! each one someone else may change ([`Concern`]):
//!
//! - others may write it: its write bit for others is set, whether or not
//!   it is sticky as `/tmp` is, since a sticky folder still lets anyone
//!   make a name that is free;
//! - an access control list may let others write it, and others may
//!   not already ([`cargobay_platform::file::acl`], ADR-0078): a POSIX
//!   list whose mask, which the group's write bit then shows, allows
//!   writing, or any NFSv4 or SMB list, which the permission bits do not
//!   bound, so every folder on such a mount warns;
//! - else, a group may write it (its group's write bit is set) that is
//!   not the process's own private group: the process's effective group,
//!   when that group's number is the effective user's, as `useradd` makes
//!   a user private group on Ubuntu and Fedora (ADR-0078). A shared
//!   primary group, such as `users` or a domain's `domain users`, warns,
//!   since its other members may write the folder;
//! - a user other than the process's effective user and root owns it;
//! - its owner or group is the overflow id, [`OVERFLOW_ID`], which a user
//!   namespace shows for an id it does not map, so it could be anyone;
//! - its metadata, or its access control list, cannot be read.
//!
//! Where this system's metadata, access control lists, or the process's
//! user and group ([`cargobay_platform::file::process_owner`]) cannot be
//! read yet (on macOS until M11.8 and Windows until M12.2), it warns once,
//! about the folder itself. Unknown means warn. A warning never refuses:
//! the user decides.
//!
//! # What the check does not see
//!
//! The check compares paths and looks once (ADR-0078), and the trust
//! prompt says so:
//!
//! - The refusal compares a folder's path with the home folder's, so
//!   another path to the home folder, a bind mount of it at `/mnt/me` or
//!   another spelling on a file system that ignores case, is not refused.
//! - It reads each folder through `stat`, which follows links, when it
//!   runs. A folder's path is canonical when it opens, so none of them is
//!   a link then; nothing repeats the check while the grant lasts, so the
//!   binary runs it again each time a trusted folder opens (M4.3).
//! - It reads whether a folder has an access control list, not what the
//!   list says. A POSIX list that lets others only read a folder whose
//!   own group may write it, as `setfacl -m u:www-data:rX` does under a
//!   umask of 002, has a mask that allows writing, so it warns though no
//!   one else may write.
//! - On a network or FUSE file system the server decides who may write,
//!   and the check sees only what the client shows: an NFSv3 mount
//!   without ACL support, an SMB client without extended attributes, or
//!   a FUSE file system without `default_permissions` can enforce a list
//!   the check never finds.

use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use cargobay_codec::Limits;
use cargobay_codec::toml::{Array, Document, Value, ValueKind};
use cargobay_core::log::warn;
use cargobay_core::path;
use cargobay_platform::file::{self, Acl, Metadata, Owner};
use cargobay_text::{Format, Rope};

use crate::WorkspaceError;
use crate::buffers::OVERFLOW_ID;
use crate::folder::Folder;
use crate::read::{self, Links};

/// The trust file's name in the user data folder.
pub const FILE_NAME: &str = "trust.toml";

/// The trust file's format version, which Cargobay writes and reads.
pub const VERSION: i64 = 1;

/// The largest trust file read: 1 MiB.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// The most grants the store holds.
pub const MAX_GRANTS: usize = 4096;

/// The comment Cargobay writes at the top of the file.
const HEADER: &str = "# The folders the user trusts (ADR-0014). Cargobay writes this file.\n";

/// The write bit for others in a mode's permission bits.
const OTHERS_WRITE: u32 = 0o002;

/// The write bit for the group in a mode's permission bits.
const GROUP_WRITE: u32 = 0o020;

/// Why a folder is never trusted (the [module documentation](self#folders-that-are-never-trusted)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// It is the root folder, which holds every folder of the system: `/`
    /// on Unix, a drive's root on Windows.
    Root,
    /// It is the user's home folder.
    Home,
    /// It holds the user's home folder, as `/home` does.
    HoldsHome,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Root => "it is the root folder, which holds every folder",
            Self::Home => "it is the home folder",
            Self::HoldsHome => "it holds the home folder",
        })
    }
}

/// Why the trust prompt warns about a folder on the path from the folder
/// to trust up to the root folder (the
/// [module documentation](self#checking-a-folder-before-it-is-trusted)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Concern {
    /// Its write bit for others is set, sticky or not: anyone may make a
    /// name in it.
    OthersWrite,
    /// Its access control list may let others write it: a POSIX list
    /// whose mask allows writing, or an NFSv4 or SMB list
    /// ([`cargobay_platform::file::Acl`], ADR-0078). Not given with
    /// [`OthersWrite`](Self::OthersWrite), which says more.
    Acl,
    /// Its write bit for its group is set, and that group, `group`, is not
    /// the process's own private group: the process's effective group,
    /// numbered as its effective user (ADR-0078). Not given with
    /// [`OthersWrite`](Self::OthersWrite) or [`Acl`](Self::Acl), which
    /// say more.
    GroupWrites {
        /// The folder's group.
        group: u32,
    },
    /// It is owned by `user`, who is neither the process's effective user
    /// nor root.
    OtherOwner {
        /// The folder's owner.
        user: u32,
    },
    /// Its owner or its group is [`OVERFLOW_ID`], which stands for an id
    /// the system could not map, so either could be anyone.
    Overflow,
    /// Its metadata, or its access control list, could not be read.
    Unreadable,
    /// This system's file metadata or access control lists, or the
    /// process's user and group, cannot be read yet (macOS until M11.8, Windows until M12.2), so
    /// nothing is known about who may change the folder.
    NotSupported,
}

impl fmt::Display for Concern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OthersWrite => f.write_str("any user may write it"),
            Self::Acl => f.write_str("an access control list may let others write it"),
            Self::GroupWrites { group } => {
                write!(
                    f,
                    "group {group}, which other users may be in, may write it"
                )
            }
            Self::OtherOwner { user } => write!(f, "user {user} owns it"),
            Self::Overflow => f.write_str("its owner or group is unknown"),
            Self::Unreadable => f.write_str("its owner or permissions cannot be read"),
            Self::NotSupported => f.write_str("who may change it cannot be read on this system"),
        }
    }
}

/// A warning of the trust prompt: a folder, the one to trust or one above
/// it, and why someone else may change it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Warning {
    /// The folder the warning is about.
    pub folder: PathBuf,
    /// Why.
    pub concern: Concern,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}`: {}", path::display(&self.folder), self.concern)
    }
}

/// What [`check`] found: whether the trust prompt may offer to trust a
/// folder, and what it warns about first.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    /// The folder is never trusted, for this reason; it still opens,
    /// untrusted.
    Refused(Refusal),
    /// The folder may be trusted, after the prompt shows these warnings,
    /// from the folder up to the root folder, each folder's in the order
    /// [`Concern`] lists them. None means nothing was found.
    Allowed(Vec<Warning>),
}

impl Verdict {
    /// The warnings, none when it is refused.
    pub fn warnings(&self) -> &[Warning] {
        match self {
            Self::Refused(_) => &[],
            Self::Allowed(warnings) => warnings,
        }
    }
}

/// Checks `folder` before the user is asked to trust it, `home` being the
/// user's home folder, if it is known (the
/// [module documentation](self#checking-a-folder-before-it-is-trusted)):
/// refused if the store never trusts it, else allowed with a warning for
/// each reason someone else may change it or a folder above it.
///
/// It blocks on the file system, resolving `home` and reading the
/// metadata and access control list of each folder from `folder` up to
/// the root folder, so call it on a worker. It never fails: what it cannot
/// read, it warns about.
pub fn check(folder: &Folder, home: Option<&Path>) -> Verdict {
    if let Some(refusal) = Home::find(home).refusal(folder.root()) {
        return Verdict::Refused(refusal);
    }
    Verdict::Allowed(judge(
        folder.root(),
        file::process_owner(),
        file::metadata,
        file::acl,
    ))
}

/// The warnings about `root` and each folder above it, for a process that
/// is `process`, reading each folder's metadata with `look` and its access
/// control list with `list`.
fn judge(
    root: &Path,
    process: Result<Owner, cargobay_platform::Error>,
    mut look: impl FnMut(&Path) -> Result<Metadata, cargobay_platform::Error>,
    mut list: impl FnMut(&Path) -> Result<Option<Acl>, cargobay_platform::Error>,
) -> Vec<Warning> {
    let unknown = || {
        vec![Warning {
            folder: root.to_path_buf(),
            concern: Concern::NotSupported,
        }]
    };
    // Every error `process_owner` returns says the system cannot tell.
    let Ok(process) = process else {
        return unknown();
    };
    let mut warnings = Vec::new();
    for folder in root.ancestors() {
        let mut warn = |concern| {
            warnings.push(Warning {
                folder: folder.to_path_buf(),
                concern,
            });
        };
        match look(folder).map(|found| (found, list(folder))) {
            Ok((found, Ok(acl))) => concerns(&found, acl, process, &mut warn),
            Ok((found, Err(error))) => {
                if matches!(error, cargobay_platform::Error::Unsupported { .. }) {
                    return unknown();
                }
                concerns(&found, None, process, &mut warn);
                warn(Concern::Unreadable);
            }
            Err(cargobay_platform::Error::Unsupported { .. }) => return unknown(),
            Err(_) => warn(Concern::Unreadable),
        }
    }
    warnings
}

/// Gives `warn` each reason a folder whose metadata is `found`, and whose
/// access control list is `acl`, may be changed by someone other than
/// `process`, in the order [`Concern`] lists them.
fn concerns(found: &Metadata, acl: Option<Acl>, process: Owner, warn: &mut impl FnMut(Concern)) {
    let Owner { user, group } = found.owner;
    let group_writes = found.permissions & GROUP_WRITE != 0;
    // With a POSIX list the group's bits are its mask, the most anyone it
    // names may do; NFSv4 and SMB lists are not bounded by the bits.
    let acl_writes = match acl {
        Some(Acl::Posix) => group_writes,
        Some(Acl::Nfs4 | Acl::Smb) => true,
        None => false,
    };
    let own_private = group == process.group && process.group == process.user;
    if found.permissions & OTHERS_WRITE != 0 {
        warn(Concern::OthersWrite);
    } else if acl_writes {
        warn(Concern::Acl);
    } else if group_writes && group != OVERFLOW_ID && !own_private {
        warn(Concern::GroupWrites { group });
    }
    if user != OVERFLOW_ID && user != process.user && user != 0 {
        warn(Concern::OtherOwner { user });
    }
    if user == OVERFLOW_ID || group == OVERFLOW_ID {
        warn(Concern::Overflow);
    }
}

/// The user's home folder as given and as [`path::resolve`] gives it, the
/// folders a grant may be neither of nor hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Home {
    given: Option<PathBuf>,
    canonical: Option<PathBuf>,
}

impl Home {
    /// The home folder `home`, if it is an absolute path, and the path
    /// [`path::resolve`] gives it where that can be read; a home folder
    /// that is not absolute is logged and left out. It blocks on the file
    /// system.
    fn find(home: Option<&Path>) -> Home {
        let Some(home) = home else {
            return Home::default();
        };
        if !home.is_absolute() {
            warn!(
                "the home folder `{}` is not an absolute path, so of the folders that hold it only the root folder is refused trust",
                path::display(home)
            );
            return Home::default();
        }
        Home {
            given: Some(home.to_path_buf()),
            canonical: path::resolve(home).ok(),
        }
    }

    /// Why `folder` is never trusted, if it is not.
    fn refusal(&self, folder: &Path) -> Option<Refusal> {
        if folder.parent().is_none() {
            return Some(Refusal::Root);
        }
        let mut refusal = None;
        for home in [&self.given, &self.canonical].into_iter().flatten() {
            match path::under(home, folder) {
                Some(inside) if inside.as_os_str().is_empty() => return Some(Refusal::Home),
                Some(_) => refusal = Some(Refusal::HoldsHome),
                None => {}
            }
        }
        refusal
    }
}

/// The folders the user trusts, and the file that keeps them.
#[derive(Debug)]
pub struct TrustStore {
    file: PathBuf,
    grants: Vec<PathBuf>,
    /// Why the file could not be used when it was last read.
    problem: Option<Arc<WorkspaceError>>,
    /// The folders no grant may be or hold.
    home: Home,
}

impl TrustStore {
    /// Reads [`FILE_NAME`] in `data_dir`, the user data folder, for a user
    /// whose home folder is `home`, if it is known. It never fails: a
    /// missing file grants nothing, and a file that cannot be used grants
    /// nothing and is kept, with its error in [`TrustStore::problem`]. A
    /// grant of a folder that is never trusted ([`Refusal`]) is logged as
    /// a warning, and trusts nothing.
    ///
    /// It blocks on the file system, so call it on a worker.
    pub fn load(data_dir: &Path, home: Option<&Path>) -> TrustStore {
        let file = data_dir.join(FILE_NAME);
        let home = Home::find(home);
        match read_grants(&file) {
            Ok(grants) => {
                let store = TrustStore {
                    file,
                    grants,
                    problem: None,
                    home,
                };
                store.log_refused();
                store
            }
            Err(problem) => TrustStore {
                file,
                grants: Vec::new(),
                problem: Some(Arc::new(problem)),
                home,
            },
        }
    }

    /// The trust file's path.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Why the file could not be used when it was last read, if it could
    /// not. The store then grants nothing.
    pub fn problem(&self) -> Option<&WorkspaceError> {
        self.problem.as_deref()
    }

    /// The grants in the file, sorted, those that trust nothing
    /// ([`Refusal`]) among them.
    pub fn grants(&self) -> &[PathBuf] {
        &self.grants
    }

    /// Why `folder` is never trusted, if it is not: it is the root folder,
    /// the home folder, or holds the home folder. It reads nothing.
    pub fn refusal(&self, folder: &Folder) -> Option<Refusal> {
        self.home.refusal(folder.root())
    }

    /// Whether `folder` is trusted: it is a grant or inside one, and no
    /// grant of a folder that is never trusted counts.
    pub fn is_trusted(&self, folder: &Folder) -> bool {
        self.grant_for(folder).is_some()
    }

    /// The grant that trusts `folder`, the one nearest to it, if any:
    /// `folder` itself, or a folder it is inside. A grant of a folder that
    /// is never trusted ([`Refusal`]) trusts nothing.
    pub fn grant_for(&self, folder: &Folder) -> Option<&Path> {
        self.grants
            .iter()
            .filter(|grant| self.home.refusal(grant).is_none())
            .filter(|grant| path::under(folder.root(), grant).is_some())
            .max_by_key(|grant| grant.components().count())
            .map(PathBuf::as_path)
    }

    /// Trusts `folder` and every folder in it, and saves the file. If a
    /// grant already trusts it, nothing is written. The file is read again
    /// first, so the store then holds the grants on disk too.
    ///
    /// It blocks on the file system, so call it on a worker.
    ///
    /// # Errors
    ///
    /// - [`WorkspaceError::TrustRefused`] when the folder is never trusted
    ///   ([`TrustStore::refusal`]), before anything is read or written.
    /// - [`WorkspaceError::Path`] when the folder's path is not UTF-8, and
    ///   [`WorkspaceError::NotCanonical`] when it is not spelled as its
    ///   names join, which a grant must be.
    /// - [`WorkspaceError::Unwritable`] when the file on disk cannot be
    ///   used, which it is not replaced.
    /// - [`WorkspaceError::TooManyGrants`] when the store holds
    ///   [`MAX_GRANTS`].
    /// - [`WorkspaceError::CreateFolder`] or [`WorkspaceError::Save`] when
    ///   it cannot be written.
    ///
    /// The store is unchanged by an error, except that it holds what the
    /// file on disk says once that was read.
    pub fn trust(&mut self, folder: &Folder) -> Result<(), WorkspaceError> {
        if let Some(refusal) = self.refusal(folder) {
            return Err(WorkspaceError::TrustRefused {
                path: folder.root().to_path_buf(),
                refusal,
            });
        }
        path::to_utf8(folder.root())?;
        if !is_plain(folder.root()) {
            return Err(WorkspaceError::NotCanonical {
                path: folder.root().to_path_buf(),
            });
        }
        let mut grants = self.reload()?;
        if grants.iter().any(|grant| {
            self.home.refusal(grant).is_none() && path::under(folder.root(), grant).is_some()
        }) {
            return Ok(());
        }
        if grants.len() >= MAX_GRANTS {
            return Err(WorkspaceError::TooManyGrants { limit: MAX_GRANTS });
        }
        grants.push(folder.root().to_path_buf());
        grants.sort();
        self.save(&grants)?;
        self.grants = grants;
        Ok(())
    }

    /// Removes the grant `grant`, exactly, and saves the file: the folders
    /// it trusted are no longer trusted, unless another grant trusts them.
    /// Returns whether there was such a grant; if there was none, nothing
    /// is written. The file is read again first, as for
    /// [`TrustStore::trust`].
    ///
    /// It blocks on the file system, so call it on a worker.
    ///
    /// # Errors
    ///
    /// As [`TrustStore::trust`], but for the path's text and the limit.
    pub fn revoke(&mut self, grant: &Path) -> Result<bool, WorkspaceError> {
        let mut grants = self.reload()?;
        let before = grants.len();
        grants.retain(|kept| kept != grant);
        if grants.len() == before {
            return Ok(false);
        }
        self.save(&grants)?;
        self.grants = grants;
        Ok(true)
    }

    /// Reads the file again, keeping what it says in the store, or the
    /// error of a file that cannot be used, which is not to be replaced.
    fn reload(&mut self) -> Result<Vec<PathBuf>, WorkspaceError> {
        match read_grants(&self.file) {
            Ok(grants) => {
                self.grants.clone_from(&grants);
                self.problem = None;
                self.log_refused();
                Ok(grants)
            }
            Err(problem) => {
                let problem = Arc::new(problem);
                self.grants.clear();
                self.problem = Some(Arc::clone(&problem));
                Err(WorkspaceError::Unwritable {
                    path: self.file.clone(),
                    reason: problem,
                })
            }
        }
    }

    /// Logs a warning for each grant of a folder that is never trusted,
    /// which trusts nothing.
    fn log_refused(&self) {
        for grant in &self.grants {
            if let Some(refusal) = self.home.refusal(grant) {
                warn!(
                    "`{}` in `{}` trusts nothing: {refusal}",
                    path::display(grant),
                    path::display(&self.file)
                );
            }
        }
    }

    /// Writes `grants` to the file, making its folder if needed, once their
    /// text reads back as the same grants, so that a file the next load
    /// would refuse is never written.
    fn save(&self, grants: &[PathBuf]) -> Result<(), WorkspaceError> {
        let text = to_text(grants)?;
        if parse(text.as_bytes(), &self.file)? != grants {
            return Err(WorkspaceError::BadTrustFile {
                path: self.file.clone(),
                reason: "its text would not read back as the same folders",
            });
        }
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|source| WorkspaceError::CreateFolder {
                path: dir.to_path_buf(),
                source,
            })?;
        }
        cargobay_text::file::save(&self.file, &Rope::from(text.as_str()), Format::UTF8).map_err(
            |source| WorkspaceError::Save {
                path: self.file.clone(),
                source,
            },
        )
    }
}

/// The grants a trust file's `bytes` hold, sorted, the file named `path` in
/// errors. It reads nothing, and never panics.
///
/// # Errors
///
/// [`WorkspaceError::TooLarge`] past [`MAX_FILE_BYTES`];
/// [`WorkspaceError::Toml`] for text that is not TOML;
/// [`WorkspaceError::Version`] for a `version` other than [`VERSION`],
/// or none; [`WorkspaceError::BadTrustFile`] for anything else that is not
/// a trust file: `folders` missing or not an array of strings, an entry
/// that is not an absolute path free of `.` and `..` and spelled as its
/// names join (no `//`, no final separator), or more than [`MAX_GRANTS`].
pub fn parse(bytes: &[u8], path: &Path) -> Result<Vec<PathBuf>, WorkspaceError> {
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
        return Err(WorkspaceError::TooLarge {
            path: path.to_path_buf(),
            limit: MAX_FILE_BYTES,
        });
    }
    let bad = |reason| WorkspaceError::BadTrustFile {
        path: path.to_path_buf(),
        reason,
    };
    let root = cargobay_codec::toml::parse_bytes(bytes, Limits::DEFAULT).map_err(|source| {
        WorkspaceError::Toml {
            path: path.to_path_buf(),
            source,
        }
    })?;
    if root.get("version").and_then(Value::as_integer) != Some(VERSION) {
        return Err(WorkspaceError::Version {
            path: path.to_path_buf(),
        });
    }
    let folders = root
        .get("folders")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("`folders` is missing, or is not an array"))?;
    if folders.len() > MAX_GRANTS {
        return Err(bad("`folders` holds more than 4,096 folders"));
    }
    let mut grants = Vec::with_capacity(folders.len());
    for entry in folders.items() {
        let text = entry
            .as_str()
            .ok_or_else(|| bad("an entry of `folders` is not a string"))?;
        let grant = PathBuf::from(text);
        if !is_plain(&grant) {
            return Err(bad(
                "an entry of `folders` is not an absolute path free of `.` and `..`",
            ));
        }
        grants.push(grant);
    }
    grants.sort();
    grants.dedup();
    Ok(grants)
}

/// Reads and parses the trust file at `file`; a missing one holds no
/// grants.
fn read_grants(file: &Path) -> Result<Vec<PathBuf>, WorkspaceError> {
    match read::bounded(file, MAX_FILE_BYTES, Links::Follow)? {
        Some(bytes) => parse(&bytes, file),
        None => Ok(Vec::new()),
    }
}

/// Whether `path` is absolute, free of `.` and `..`, and spelled as its
/// names join (no `//`, no final separator), as a canonical path is.
/// `Path::components` drops a `.` inside a path, so the spelling is
/// compared too.
fn is_plain(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
        && path.components().collect::<PathBuf>().as_os_str() == path.as_os_str()
}

/// The text of a trust file holding `grants`, through `codec`'s writer,
/// which quotes each path as TOML needs.
fn to_text(grants: &[PathBuf]) -> Result<String, WorkspaceError> {
    let mut items = Vec::with_capacity(grants.len());
    for grant in grants {
        items.push(Value::from(ValueKind::String(
            path::to_utf8(grant)?.to_string(),
        )));
    }
    let edit = |source| WorkspaceError::Edit {
        path: PathBuf::from(FILE_NAME),
        source,
    };
    let mut document = Document::parse(HEADER, Limits::DEFAULT).map_err(edit)?;
    document
        .set(&["version".into()], &ValueKind::Integer(VERSION))
        .map_err(edit)?;
    document
        .set(&["folders".into()], &ValueKind::Array(Array::new(items)))
        .map_err(edit)?;
    Ok(document.into_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Grants are absolute paths, so the root they start from depends on
    /// the path rules: where Windows' apply, `/` has no drive and is not
    /// absolute. Decided at run time, as `workspace` has no platform `cfg`
    /// (`AGENTS.md` rule 5).
    #[test]
    fn the_text_reads_back_as_its_grants() {
        let root = if Path::new("/").is_absolute() {
            Path::new("/")
        } else {
            Path::new(r"C:\")
        };
        // On Unix the second is the one name `c "q" \d`; on Windows `\` is
        // a separator there too. Both need escaping in TOML.
        let grants = vec![root.join("a").join("b"), root.join("c \"q\" \\d")];
        let text = to_text(&grants).unwrap();
        assert!(text.starts_with(HEADER), "{text}");
        assert!(text.contains("version = 1\n"), "{text}");
        let mut sorted = grants.clone();
        sorted.sort();
        assert_eq!(
            parse(text.as_bytes(), Path::new(FILE_NAME)).unwrap(),
            sorted
        );
    }

    #[test]
    fn only_absolute_plain_paths_are_grants() {
        for text in [
            "version = 1\nfolders = [\"relative\"]\n",
            "version = 1\nfolders = [\"/a/../b\"]\n",
            "version = 1\nfolders = [\"/a/./b\"]\n",
            "version = 1\nfolders = [\"/a//b\"]\n",
            "version = 1\nfolders = [\"/a/b/\"]\n",
            "version = 1\nfolders = [1]\n",
            "version = 1\nfolders = \"/a\"\n",
            "version = 1\n",
        ] {
            assert!(
                matches!(
                    parse(text.as_bytes(), Path::new("t")),
                    Err(WorkspaceError::BadTrustFile { .. })
                ),
                "{text}"
            );
        }
        for text in [
            "folders = []\n",
            "version = 2\nfolders = []\n",
            "version = \"1\"\n",
        ] {
            assert!(
                matches!(
                    parse(text.as_bytes(), Path::new("t")),
                    Err(WorkspaceError::Version { .. })
                ),
                "{text}"
            );
        }
    }

    use std::collections::HashMap;
    use std::io;

    use cargobay_core::log;
    use cargobay_platform::file::FileId;

    /// The Unix-style absolute `path`, such as `/home/me`, as an absolute
    /// path where the tests run: itself on Unix, `C:\home\me` where
    /// Windows' path rules apply. Decided at run time, as above.
    fn abs(path: &str) -> PathBuf {
        if Path::new("/").is_absolute() {
            PathBuf::from(path)
        } else {
            PathBuf::from(format!("C:{}", path.replace('/', r"\")))
        }
    }

    const ME: Owner = Owner {
        user: 1000,
        group: 1000,
    };

    /// Metadata of a folder owned by `user` and `group`, of mode `mode`.
    fn folder(user: u32, group: u32, mode: u32) -> Metadata {
        Metadata {
            links: 2,
            owner: Owner { user, group },
            permissions: mode,
            id: FileId {
                device: 1,
                inode: u64::from(mode),
                born: None,
            },
        }
    }

    /// A file system of `folders`, each a Unix-style path and its metadata:
    /// `/` and `/home` are root's, mode 755, and `/home/me` and
    /// `/home/me/repo` are [`ME`]'s, mode 775 (its own private group may
    /// write them), unless `folders` says otherwise. A folder it does not
    /// hold cannot be read.
    fn system(
        folders: &[(&str, Metadata)],
    ) -> impl FnMut(&Path) -> Result<Metadata, cargobay_platform::Error> {
        let mut all: HashMap<PathBuf, Metadata> = [
            ("/", folder(0, 0, 0o755)),
            ("/home", folder(0, 0, 0o755)),
            ("/home/me", folder(1000, 1000, 0o775)),
            ("/home/me/repo", folder(1000, 1000, 0o775)),
        ]
        .into_iter()
        .map(|(path, found)| (abs(path), found))
        .collect();
        for (path, found) in folders {
            all.insert(abs(path), *found);
        }
        move |path| {
            all.get(path)
                .copied()
                .ok_or_else(|| cargobay_platform::Error::Io {
                    call: "stat",
                    source: io::Error::from(io::ErrorKind::PermissionDenied),
                })
        }
    }

    /// Access control lists for `folders`, each a Unix-style path and its
    /// list; every other folder has none.
    fn lists(
        folders: &[(&str, Acl)],
    ) -> impl FnMut(&Path) -> Result<Option<Acl>, cargobay_platform::Error> {
        let all: HashMap<PathBuf, Acl> = folders
            .iter()
            .map(|(path, acl)| (abs(path), *acl))
            .collect();
        move |path| Ok(all.get(path).copied())
    }

    /// No folder has an access control list.
    fn no_lists(_: &Path) -> Result<Option<Acl>, cargobay_platform::Error> {
        Ok(None)
    }

    fn unsupported() -> cargobay_platform::Error {
        cargobay_platform::Error::Unsupported {
            what: "file metadata",
            os: "plan9",
        }
    }

    fn warning(folder: &str, concern: Concern) -> Warning {
        Warning {
            folder: abs(folder),
            concern,
        }
    }

    #[test]
    fn a_folder_no_one_else_can_change_warns_about_nothing() {
        let found = judge(&abs("/home/me/repo"), Ok(ME), system(&[]), no_lists);
        assert_eq!(
            found,
            [],
            "the user's own private group may write their folders"
        );
    }

    /// A folder to check, the system's folders that differ from
    /// [`system`]'s, and the warnings expected.
    type Case<'a> = (&'a str, &'a [(&'a str, Metadata)], Vec<Warning>);

    #[test]
    fn each_concern_names_its_folder_and_every_level_up_to_the_root_counts() {
        let cases: [Case<'_>; 8] = [
            // Others may write `/tmp`, sticky or not; that its group, root's,
            // may write it too says nothing more.
            (
                "/tmp/x",
                &[
                    ("/tmp", folder(0, 0, 0o1777)),
                    ("/tmp/x", folder(1000, 1000, 0o755)),
                ],
                vec![warning("/tmp", Concern::OthersWrite)],
            ),
            // A team folder another group may write, two levels up.
            (
                "/srv/team/repo",
                &[
                    ("/srv", folder(0, 0, 0o755)),
                    ("/srv/team", folder(0, 2000, 0o2775)),
                    ("/srv/team/repo", folder(1000, 1000, 0o755)),
                ],
                vec![warning("/srv/team", Concern::GroupWrites { group: 2000 })],
            ),
            // Another user's folder holds this one.
            (
                "/home/them/repo",
                &[
                    ("/home/them", folder(1001, 1001, 0o755)),
                    ("/home/them/repo", folder(1000, 1000, 0o755)),
                ],
                vec![warning("/home/them", Concern::OtherOwner { user: 1001 })],
            ),
            // Root's own group may write: group 0 is not the process's.
            (
                "/opt/repo",
                &[
                    ("/opt", folder(0, 0, 0o775)),
                    ("/opt/repo", folder(1000, 1000, 0o755)),
                ],
                vec![warning("/opt", Concern::GroupWrites { group: 0 })],
            ),
            // The overflow id stands for anyone, as owner or as group, and
            // is never also named as a user or group.
            (
                "/mnt/repo",
                &[
                    ("/mnt", folder(OVERFLOW_ID, 0, 0o755)),
                    ("/mnt/repo", folder(1000, OVERFLOW_ID, 0o775)),
                ],
                vec![
                    warning("/mnt/repo", Concern::Overflow),
                    warning("/mnt", Concern::Overflow),
                ],
            ),
            // One folder with each concern it can have at once, in
            // `Concern`'s order.
            (
                "/home/me/shared",
                &[("/home/me/shared", folder(1001, 2000, 0o777))],
                vec![
                    warning("/home/me/shared", Concern::OthersWrite),
                    warning("/home/me/shared", Concern::OtherOwner { user: 1001 }),
                ],
            ),
            (
                "/home/me/team",
                &[("/home/me/team", folder(1001, 2000, 0o770))],
                vec![
                    warning("/home/me/team", Concern::GroupWrites { group: 2000 }),
                    warning("/home/me/team", Concern::OtherOwner { user: 1001 }),
                ],
            ),
            // The sticky, setgid and setuid bits alone change nothing.
            (
                "/home/me/repo",
                &[("/home/me/repo", folder(1000, 1000, 0o7755))],
                vec![],
            ),
        ];
        for (path, folders, expected) in cases {
            assert_eq!(
                judge(&abs(path), Ok(ME), system(folders), no_lists),
                expected,
                "{path}"
            );
        }
    }

    #[test]
    fn a_folder_that_cannot_be_read_warns_and_the_folders_above_it_still_count() {
        // `/home/me/x` is missing from the system, so it cannot be read.
        let found = judge(
            &abs("/home/me/x/repo"),
            Ok(ME),
            system(&[
                ("/home/me/x/repo", folder(1000, 1000, 0o755)),
                ("/", folder(0, 0, 0o757)),
            ]),
            no_lists,
        );
        assert_eq!(
            found,
            [
                warning("/home/me/x", Concern::Unreadable),
                warning("/", Concern::OthersWrite),
            ]
        );
    }

    #[test]
    fn a_system_that_cannot_read_metadata_or_the_process_warns_once_about_the_folder() {
        let once = [warning("/home/me/repo", Concern::NotSupported)];
        let found = judge(
            &abs("/home/me/repo"),
            Ok(ME),
            |_: &Path| Err(unsupported()),
            no_lists,
        );
        assert_eq!(found, once);
        // Even after a level that could be read.
        let mut looks = 0;
        let look = |path: &Path| {
            looks += 1;
            if path == abs("/home/me/repo") {
                Ok(folder(1001, 1001, 0o777))
            } else {
                Err(unsupported())
            }
        };
        let found = judge(&abs("/home/me/repo"), Ok(ME), look, no_lists);
        assert_eq!(found, once);
        assert_eq!(looks, 2, "it stops at the first `Unsupported`");
        // Or at the first access control list it cannot read.
        let found = judge(&abs("/home/me/repo"), Ok(ME), system(&[]), |_: &Path| {
            Err(unsupported())
        });
        assert_eq!(found, once);
        let mut looked = false;
        let look = |_: &Path| {
            looked = true;
            Ok(folder(1000, 1000, 0o755))
        };
        let found = judge(&abs("/home/me/repo"), Err(unsupported()), look, no_lists);
        assert_eq!(found, once);
        assert!(!looked, "with no process owner it reads nothing");
    }

    #[test]
    fn the_root_the_home_folder_and_the_folders_that_hold_it_are_refused() {
        // The home folder reached through a link: given as `/home/me`, its
        // canonical path is `/data/users/me`.
        let home = Home {
            given: Some(abs("/home/me")),
            canonical: Some(abs("/data/users/me")),
        };
        for (folder, refusal) in [
            ("/", Some(Refusal::Root)),
            ("/home", Some(Refusal::HoldsHome)),
            ("/home/me", Some(Refusal::Home)),
            ("/data", Some(Refusal::HoldsHome)),
            ("/data/users", Some(Refusal::HoldsHome)),
            ("/data/users/me", Some(Refusal::Home)),
            ("/home/me/repo", None),
            ("/data/users/me/repo", None),
            ("/home/meme", None),
            ("/home/other", None),
            ("/srv", None),
        ] {
            assert_eq!(home.refusal(&abs(folder)), refusal, "{folder}");
        }
    }

    #[test]
    fn with_no_usable_home_folder_only_the_root_is_refused() {
        for home in [
            Home::default(),
            Home {
                given: Some(PathBuf::from("me")),
                canonical: None,
            },
            Home {
                given: Some(abs("/home/x/../me")),
                canonical: None,
            },
        ] {
            assert_eq!(home.refusal(&abs("/")), Some(Refusal::Root), "{home:?}");
            for folder in ["/home", "/home/me", "/home/x"] {
                assert_eq!(home.refusal(&abs(folder)), None, "{folder} for {home:?}");
            }
        }
    }

    #[test]
    fn the_process_s_own_group_is_exempt_only_when_numbered_as_its_user() {
        let mine = |group| {
            [
                ("/home/me", folder(1000, group, 0o755)),
                ("/home/me/repo", folder(1000, group, 0o775)),
            ]
        };
        // A private group, numbered as its user: nothing.
        let found = judge(&abs("/home/me/repo"), Ok(ME), system(&mine(1000)), no_lists);
        assert_eq!(found, []);
        // A shared primary group, such as `users` (100): its other members
        // may write the folder.
        let shared = Owner {
            user: 1000,
            group: 100,
        };
        let found = judge(
            &abs("/home/me/repo"),
            Ok(shared),
            system(&mine(100)),
            no_lists,
        );
        assert_eq!(
            found,
            [warning(
                "/home/me/repo",
                Concern::GroupWrites { group: 100 }
            )]
        );
        // A private group numbered apart from its user warns too: the
        // check cannot tell it from a shared one (ADR-0078).
        let apart = Owner {
            user: 1000,
            group: 1001,
        };
        let found = judge(
            &abs("/home/me/repo"),
            Ok(apart),
            system(&mine(1001)),
            no_lists,
        );
        assert_eq!(
            found,
            [warning(
                "/home/me/repo",
                Concern::GroupWrites { group: 1001 }
            )]
        );
    }

    #[test]
    fn an_access_control_list_warns_when_it_may_let_others_write() {
        let cases = [
            // `setfacl -m u:nobody:rwx` on a folder of mode 700: the mask,
            // shown as the group's bits, allows writing.
            (folder(1000, 1000, 0o770), Acl::Posix, vec![Concern::Acl]),
            // A POSIX list whose mask allows no writing lets no one it
            // names write.
            (folder(1000, 1000, 0o750), Acl::Posix, vec![]),
            // A foreign group's write bit is the mask too: the list warns,
            // not the group, which may have no permission at all.
            (folder(1000, 2000, 0o770), Acl::Posix, vec![Concern::Acl]),
            // NFSv4 and SMB lists are not bounded by the bits.
            (folder(1000, 1000, 0o755), Acl::Nfs4, vec![Concern::Acl]),
            (folder(1000, 1000, 0o700), Acl::Smb, vec![Concern::Acl]),
            // Others may write it already, which says more.
            (
                folder(1000, 1000, 0o777),
                Acl::Nfs4,
                vec![Concern::OthersWrite],
            ),
            // A list and another owner.
            (
                folder(1001, 1001, 0o755),
                Acl::Smb,
                vec![Concern::Acl, Concern::OtherOwner { user: 1001 }],
            ),
        ];
        for (found, acl, expected) in cases {
            let expected: Vec<Warning> = expected
                .into_iter()
                .map(|concern| warning("/home/me/repo", concern))
                .collect();
            assert_eq!(
                judge(
                    &abs("/home/me/repo"),
                    Ok(ME),
                    system(&[("/home/me/repo", found)]),
                    lists(&[("/home/me/repo", acl)]),
                ),
                expected,
                "{found:?} with {acl:?}"
            );
        }
        // Each level's list counts.
        let found = judge(
            &abs("/home/me/repo"),
            Ok(ME),
            system(&[]),
            lists(&[("/home/me", Acl::Nfs4), ("/", Acl::Posix)]),
        );
        assert_eq!(found, [warning("/home/me", Concern::Acl)]);
    }

    #[test]
    fn an_access_control_list_that_cannot_be_read_warns_after_what_the_mode_says() {
        let found = judge(
            &abs("/home/me/repo"),
            Ok(ME),
            system(&[("/home/me/repo", folder(1000, 2000, 0o775))]),
            |path: &Path| {
                if path == abs("/home/me/repo") {
                    Err(cargobay_platform::Error::Io {
                        call: "getxattr",
                        source: io::Error::from(io::ErrorKind::PermissionDenied),
                    })
                } else {
                    Ok(None)
                }
            },
        );
        assert_eq!(
            found,
            [
                warning("/home/me/repo", Concern::GroupWrites { group: 2000 }),
                warning("/home/me/repo", Concern::Unreadable),
            ]
        );
    }

    #[test]
    fn a_home_folder_that_is_not_absolute_is_logged_and_left_out() {
        for home in ["", "me", "./me", "../home/me"] {
            assert_eq!(
                Home::find(Some(Path::new(home))),
                Home::default(),
                "{home:?}"
            );
            let needle = format!(
                "the home folder `{}` is not an absolute path",
                path::display(home)
            );
            assert!(
                log::tail(64).iter().any(|line| line.contains(&needle)),
                "{needle}"
            );
        }
        assert_eq!(Home::find(None), Home::default());
    }

    #[test]
    fn a_verdict_gives_its_warnings_and_a_refusal_none() {
        let warnings = vec![warning("/tmp", Concern::OthersWrite)];
        assert_eq!(Verdict::Allowed(warnings.clone()).warnings(), warnings);
        assert_eq!(Verdict::Refused(Refusal::Root).warnings(), []);
    }

    #[test]
    fn concerns_and_warnings_read_as_sentences() {
        assert_eq!(
            warning("/srv/team", Concern::GroupWrites { group: 2000 }).to_string(),
            format!(
                "`{}`: group 2000, which other users may be in, may write it",
                path::display(&abs("/srv/team"))
            )
        );
        for (concern, text) in [
            (Concern::OthersWrite, "any user may write it"),
            (
                Concern::Acl,
                "an access control list may let others write it",
            ),
            (Concern::OtherOwner { user: 7 }, "user 7 owns it"),
            (Concern::Overflow, "its owner or group is unknown"),
            (
                Concern::Unreadable,
                "its owner or permissions cannot be read",
            ),
            (
                Concern::NotSupported,
                "who may change it cannot be read on this system",
            ),
        ] {
            assert_eq!(concern.to_string(), text);
        }
        assert_eq!(Refusal::Home.to_string(), "it is the home folder");
        assert_eq!(
            Refusal::Root.to_string(),
            "it is the root folder, which holds every folder"
        );
    }
}
