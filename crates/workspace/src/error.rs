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

//! The error type for `cargobay-workspace`.
//!
//! New in Cargobay (M4.7, ADR-0067), with the errors of buffers, the file
//! tree and sessions from M4.11, of search queries from M4.15, and of a
//! buffer's load beneath its folder from M4.19.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use cargobay_codec::CodecError;
use cargobay_core::path::{self, PathError};
use cargobay_regex::RegexError;
use cargobay_text::TextError;

use crate::trust::Refusal;

/// Errors produced by `cargobay-workspace`: opening a [folder](crate::folder),
/// reading its ignore files, the [trust store](crate::trust), the
/// [settings](crate::settings), [buffers](crate::buffers), the
/// [file tree](crate::files), [sessions](crate::session) and
/// [search](crate::search).
///
/// A call that returns one changes nothing in memory, and a file it would
/// have written is as it was, except as [`WorkspaceError::Save`] says.
/// Messages name a file by its [`path::display`], which escapes the bytes
/// and characters a path could hide behind, and hold a setting's key the
/// same way; they never quote a file's contents.
///
/// Non-exhaustive: later versions may add variants.
#[derive(Debug)]
#[non_exhaustive]
pub enum WorkspaceError {
    /// A path could not be canonicalized or resolved, or is not UTF-8
    /// ([`cargobay_core::path`]).
    Path(PathError),
    /// The path given as a folder's root is not a directory.
    NotAFolder {
        /// The canonical path.
        path: PathBuf,
    },
    /// A file Cargobay reads is not a regular file: a directory, a device
    /// or a pipe, or a symbolic link where links are not followed (an
    /// ignore file, as Git reads them). A save of a folder's buffer,
    /// beneath the folder's root, refuses such a file at the buffer's
    /// path too, but a folder, which is
    /// [`WorkspaceError::Save`] with
    /// [`TextError::NotRegularFile`](cargobay_text::TextError::NotRegularFile)
    /// (M4.20, ADR-0095).
    NotRegularFile {
        /// The file.
        path: PathBuf,
    },
    /// A file could not be opened or read.
    Read {
        /// The file.
        path: PathBuf,
        /// What the operating system reported.
        source: io::Error,
    },
    /// A file is larger than the most that is read of it.
    TooLarge {
        /// The file.
        path: PathBuf,
        /// The limit, in bytes.
        limit: u64,
    },
    /// An ignore file has more patterns than its
    /// [`IgnoreLimits::max_patterns`](crate::folder::IgnoreLimits::max_patterns).
    TooManyPatterns {
        /// The file.
        path: PathBuf,
        /// The limit.
        limit: usize,
    },
    /// An ignore file that would take the ignore files held together past
    /// [`IgnoreLimits::max_total_bytes`](crate::folder::IgnoreLimits::max_total_bytes).
    IgnoreBudget {
        /// The file.
        path: PathBuf,
        /// The limit, in bytes, of all the files together.
        limit: u64,
    },
    /// A pattern of an ignore file is longer than its
    /// [`IgnoreLimits::max_pattern_bytes`](crate::folder::IgnoreLimits::max_pattern_bytes).
    PatternTooLong {
        /// The file.
        path: PathBuf,
        /// The pattern's line, from 1.
        line: usize,
        /// The limit, in bytes.
        limit: usize,
    },
    /// A settings or trust file is not valid TOML, or breaks
    /// `codec`'s limits.
    Toml {
        /// The file.
        path: PathBuf,
        /// The parser's error, which says where and what.
        source: CodecError,
    },
    /// A settings or trust file has a `version` this version of Cargobay
    /// does not read: not the whole number 1.
    Version {
        /// The file.
        path: PathBuf,
    },
    /// A trust file whose contents are not a trust store
    /// ([`trust`](crate::trust)).
    BadTrustFile {
        /// The file.
        path: PathBuf,
        /// What is wrong, such as "`folders` is not an array of strings".
        reason: &'static str,
    },
    /// A folder that a trust grant cannot hold: one that is not absolute,
    /// or holds `.` or `..`. A path that is not UTF-8 is
    /// [`WorkspaceError::Path`].
    NotCanonical {
        /// The path.
        path: PathBuf,
    },
    /// The trust store holds as many grants as it may.
    TooManyGrants {
        /// The limit.
        limit: usize,
    },
    /// A folder that is never trusted, since a grant of it would cover the
    /// whole system or the home folder ([`Refusal`]).
    TrustRefused {
        /// The folder.
        path: PathBuf,
        /// Why it is never trusted.
        refusal: Refusal,
    },
    /// A key a [`Schema`](crate::settings::Schema) refuses to declare.
    BadSetting {
        /// The key.
        key: String,
        /// Why, such as "it is a prefix of another setting's key".
        reason: &'static str,
    },
    /// A key the [`Schema`](crate::settings::Schema) does not declare.
    UnknownSetting {
        /// The key.
        key: String,
    },
    /// A value that is not one the setting takes: of another kind, out of
    /// its range, or not one of its choices.
    InvalidValue {
        /// The key.
        key: String,
        /// Why, in the words a warning uses.
        reason: String,
    },
    /// A setting whose value is not written back: a table, in M4.7.
    NotWritable {
        /// The key.
        key: String,
    },
    /// A settings or trust file that cannot be used, so it is not
    /// replaced: Cargobay does not overwrite text it does not understand,
    /// or a newer version's file.
    Unwritable {
        /// The file.
        path: PathBuf,
        /// Why it cannot be used, shared with the file or store that keeps
        /// it.
        reason: Arc<WorkspaceError>,
    },
    /// The settings file's document refused the edit
    /// ([`Document::set`](cargobay_codec::toml::Document::set)), as when a
    /// key's table is a value of another kind.
    Edit {
        /// The file.
        path: PathBuf,
        /// The document model's error, which names the step of the key.
        source: CodecError,
    },
    /// The folder a file goes in could not be made.
    CreateFolder {
        /// The folder.
        path: PathBuf,
        /// What the operating system reported.
        source: io::Error,
    },
    /// A file could not be saved ([`cargobay_text::file::save`], or
    /// [`cargobay_text::file::write_in_place`]). The file is as it was,
    /// unless the step was the directory's sync, after which it holds the
    /// new text, or a step of a write in place, which says what the file
    /// may hold ([`cargobay_text::FileStep`]).
    Save {
        /// The file.
        path: PathBuf,
        /// The save's error, with the step that failed.
        source: TextError,
    },
    /// A workspace's settings file, or its `.cargobay` folder, that is a
    /// symbolic link, or a `.cargobay` that is not a folder: a workspace's
    /// settings are read and written only at `.cargobay/settings.toml`
    /// itself, so that a setting never edits another file.
    Linked {
        /// The link, or what is not a folder.
        path: PathBuf,
    },
    /// A workspace's settings file that no
    /// [`TrustStore`](crate::trust::TrustStore) trusted, which is not
    /// written.
    Untrusted {
        /// The file.
        path: PathBuf,
    },
    /// A file could not be loaded into a buffer
    /// ([`cargobay_text::file::load`]): it cannot be read, or is not a
    /// regular file.
    Load {
        /// The file, by its canonical path.
        path: PathBuf,
        /// The load's error, with the step that failed.
        source: TextError,
    },
    /// A file loaded as one of a folder's
    /// ([`Buffers::open_in`](crate::buffers::Buffers::open_in)) is not
    /// inside that folder: its canonical path, its symbolic links
    /// followed, is not beneath the folder's root. Nothing was read.
    NotInFolder {
        /// The file, by its canonical path.
        path: PathBuf,
        /// The folder's root, by its canonical path.
        folder: PathBuf,
    },
    /// No open buffer has this id: it was closed, or never opened.
    NoBuffer {
        /// The id.
        id: crate::buffers::BufferId,
    },
    /// A buffer that is read-only cannot be edited or saved
    /// ([`ReadOnly`](crate::buffers::ReadOnly)).
    ReadOnlyBuffer {
        /// The buffer's file.
        path: PathBuf,
        /// Why it is read-only.
        why: crate::buffers::ReadOnly,
    },
    /// A save of this buffer is already running: saves of one buffer are
    /// serialized ([`cargobay_text::History::checkpoint`]).
    SaveInFlight {
        /// The buffer's file.
        path: PathBuf,
    },
    /// A check of this buffer's file is running
    /// ([`Buffers::check`](crate::buffers::Buffers::check) or
    /// [`Buffers::reload`](crate::buffers::Buffers::reload)): a save waits
    /// for it, so that it never writes over a change the check is finding
    /// (ADR-0097).
    CheckInFlight {
        /// The buffer's file.
        path: PathBuf,
    },
    /// An answer to another buffer's save question was given to this
    /// buffer's save, which would write this buffer's text where the user
    /// answered for another's ([`crate::buffers::Answer`], ADR-0070).
    AnswerToAnotherBuffer {
        /// The file of the buffer saved.
        path: PathBuf,
        /// The buffer whose question the answer answers.
        asked: crate::buffers::BufferId,
    },
    /// A folder the [file tree](crate::files) does not read: one outside
    /// the root, named with `..`, or reached through a symbolic link or
    /// something that is not a folder, as Git does not follow a link.
    /// A read beneath a folder's root, a buffer's load
    /// ([`crate::buffers`]), and the save of a folder's buffer beneath its
    /// root (M4.20, ADR-0095) refuse a file whose way down holds such a
    /// name with it too.
    NotBrowsable {
        /// The folder, relative to the root; in a load of a file of no
        /// folder ([`Buffers::open`](crate::buffers::Buffers::open)), the
        /// path down to it from the file system's root (ADR-0094).
        path: PathBuf,
    },
    /// A session file whose contents are not a session
    /// ([`session`](crate::session)).
    BadSessionFile {
        /// The file.
        path: PathBuf,
        /// What is wrong, such as "`layout` is missing, or is not a table".
        reason: &'static str,
    },
    /// A session file that holds another folder's session, as when two
    /// folders' names gave it the same name, so it is not used
    /// (ADR-0068).
    OtherFolder {
        /// The file.
        path: PathBuf,
        /// The folder the session was asked for.
        folder: PathBuf,
    },
    /// A search's regular expression that `cargobay-regex` refused: it is
    /// malformed, uses syntax the engine does not have, or passes one of its
    /// limits ([`search::Query::compile`](crate::search::Query::compile)).
    Query {
        /// Why, with the offset in the pattern where it went wrong.
        source: RegexError,
    },
    /// No [watcher](crate::watch) could be made, or its wait failed, so
    /// nothing is watched (M4.21): the system has no file watching yet
    /// (`cargobay_platform::Error::Unsupported`), or allows the user no more
    /// inotify instances (`cargobay_platform::Error::WatchLimit`, whose
    /// message says how to raise the limit).
    Watcher {
        /// What `cargobay-platform` reported.
        source: cargobay_platform::Error,
    },
    /// A folder could not be watched, so the [watcher](crate::watch)
    /// polls it instead (M4.21): the system allows the user no more
    /// inotify watches (`cargobay_platform::Error::WatchLimit`, whose
    /// message says how to raise the limit), or the folder could not be
    /// read.
    Watch {
        /// The folder.
        path: PathBuf,
        /// What `cargobay-platform` reported.
        source: cargobay_platform::Error,
    },
    /// The [watcher](crate::watch) holds as many watches as its
    /// [`WatchOptions::most_watches`](crate::watch::WatchOptions::most_watches)
    /// allows, so it polls the folders past them (M4.21).
    TooManyWatches {
        /// The most it holds.
        most: usize,
    },
    /// The [watcher](crate::watch) watches or polls as many folders of its
    /// folder as its
    /// [`WatchOptions::most_folders`](crate::watch::WatchOptions::most_folders)
    /// allows, so it leaves out the others: their changes are not seen
    /// (M4.21).
    TooManyFolders {
        /// The most it tracks.
        most: usize,
    },
    /// The listings of the folders the [watcher](crate::watch) polls hold
    /// as many entries as its
    /// [`WatchOptions::most_polled`](crate::watch::WatchOptions::most_polled)
    /// allows, so a folder past them is not polled until it can be
    /// watched (M4.21).
    TooManyPolled {
        /// The most entries they hold.
        most: usize,
    },
    /// The buffer's file changed on disk since it was loaded or saved, and
    /// the buffer has changes that are not saved, so a save would replace
    /// what another program wrote: it is refused until the answer
    /// "overwrite" to that change
    /// ([`Buffer::disk`](crate::buffers::Buffer::disk),
    /// [`SaveMode::Overwrite`](crate::buffers::SaveMode::Overwrite),
    /// M4.21, ADR-0097).
    ChangedOnDisk {
        /// The buffer's file.
        path: PathBuf,
    },
}

impl fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Path(error) => error.fmt(f),
            Self::NotAFolder { path } => {
                write!(f, "`{}` is not a folder", path::display(path))
            }
            Self::NotRegularFile { path } => write!(
                f,
                "`{}` is not a regular file, or is a symbolic link where links are not followed",
                path::display(path)
            ),
            Self::Read { path, source } => {
                write!(f, "cannot read `{}`: {source}", path::display(path))
            }
            Self::TooLarge { path, limit } => write!(
                f,
                "`{}` is larger than the limit of {limit} bytes",
                path::display(path)
            ),
            Self::TooManyPatterns { path, limit } => write!(
                f,
                "`{}` has more than the limit of {limit} patterns",
                path::display(path)
            ),
            Self::IgnoreBudget { path, limit } => write!(
                f,
                "`{}` is not used, as the ignore files read would pass the limit of {limit} \
                 bytes in all",
                path::display(path)
            ),
            Self::PatternTooLong { path, line, limit } => write!(
                f,
                "`{}`, line {line}: a pattern is longer than the limit of {limit} bytes",
                path::display(path)
            ),
            Self::Toml { path, source } => {
                write!(f, "`{}` is not valid TOML: {source}", path::display(path))
            }
            Self::Version { path } => write!(
                f,
                "`{}` has a `version` this Cargobay does not read; it reads 1",
                path::display(path)
            ),
            Self::BadTrustFile { path, reason } => {
                write!(f, "`{}` is not a trust file: {reason}", path::display(path))
            }
            Self::NotCanonical { path } => write!(
                f,
                "`{}` is not an absolute path free of `.` and `..`",
                path::display(path)
            ),
            Self::TooManyGrants { limit } => {
                write!(f, "the trust store holds the limit of {limit} folders")
            }
            Self::TrustRefused { path, refusal } => write!(
                f,
                "`{}` is never trusted: {refusal}, and trusting a folder trusts every folder inside it",
                path::display(path)
            ),
            Self::BadSetting { key, reason } => write!(
                f,
                "the setting `{}` cannot be declared: {reason}",
                path::display(key.as_str())
            ),
            Self::UnknownSetting { key } => {
                write!(f, "no setting is named `{}`", path::display(key.as_str()))
            }
            Self::InvalidValue { key, reason } => write!(
                f,
                "not a value of `{}`: {reason}",
                path::display(key.as_str())
            ),
            Self::NotWritable { key } => write!(
                f,
                "the setting `{}` is a table, which is not written back",
                path::display(key.as_str())
            ),
            Self::Unwritable { path, reason } => write!(
                f,
                "`{}` is not replaced, as it cannot be used: {reason}",
                path::display(path)
            ),
            Self::Edit { path, source } => {
                write!(f, "cannot edit `{}`: {source}", path::display(path))
            }
            Self::CreateFolder { path, source } => {
                write!(f, "cannot make `{}`: {source}", path::display(path))
            }
            Self::Save { path, source } => {
                write!(f, "cannot save `{}`: {source}", path::display(path))
            }
            Self::Linked { path } => write!(
                f,
                "`{}` is a symbolic link or not a folder; a workspace's settings are read and \
                 written only at `.cargobay/settings.toml` itself",
                path::display(path)
            ),
            Self::Untrusted { path } => write!(
                f,
                "`{}` is not written, as no trusted folder gave it",
                path::display(path)
            ),
            Self::Load { path, source } => {
                write!(f, "cannot open `{}`: {source}", path::display(path))
            }
            Self::NotInFolder { path, folder } => write!(
                f,
                "`{}` is not inside the folder `{}`",
                path::display(path),
                path::display(folder)
            ),
            Self::NoBuffer { id } => write!(f, "no buffer {} is open", id.get()),
            Self::ReadOnlyBuffer { path, why } => {
                write!(f, "`{}` is read-only: {why}", path::display(path))
            }
            Self::SaveInFlight { path } => write!(
                f,
                "`{}` is being saved already; a save waits for the last one",
                path::display(path)
            ),
            Self::CheckInFlight { path } => write!(
                f,
                "`{}` is being checked for changes on disk; a save waits for the check",
                path::display(path)
            ),
            Self::AnswerToAnotherBuffer { path, asked } => write!(
                f,
                "the answer is to buffer {}'s question, not to `{}`'s",
                asked.get(),
                path::display(path)
            ),
            Self::NotBrowsable { path } => write!(
                f,
                "`{}` is not a folder reached without a symbolic link",
                path::display(path)
            ),
            Self::BadSessionFile { path, reason } => {
                write!(
                    f,
                    "`{}` is not a session file: {reason}",
                    path::display(path)
                )
            }
            Self::OtherFolder { path, folder } => write!(
                f,
                "`{}` holds another folder's session, not `{}`'s",
                path::display(path),
                path::display(folder)
            ),
            Self::Query { source } => write!(f, "the search pattern is not valid: {source}"),
            Self::Watcher { source } => write!(f, "cannot watch files for changes: {source}"),
            Self::Watch { path, source } => write!(
                f,
                "cannot watch `{}` for changes, so it is checked now and then instead: {source}",
                path::display(path)
            ),
            Self::TooManyWatches { most } => write!(
                f,
                "Cargobay watches at most {most} folders for changes, and checks the others now \
                 and then"
            ),
            Self::TooManyFolders { most } => write!(
                f,
                "Cargobay watches at most {most} folders of a folder for changes, and does not \
                 see changes in the others"
            ),
            Self::TooManyPolled { most } => write!(
                f,
                "Cargobay checks at most {most} entries of the folders it cannot watch, and does \
                 not see changes in the others until it can watch them"
            ),
            Self::ChangedOnDisk { path } => write!(
                f,
                "`{}` changed on disk since it was opened or saved: overwrite it, or reload it, \
                 which replaces the changes not saved",
                path::display(path)
            ),
        }
    }
}

impl Error for WorkspaceError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Path(error) => Some(error),
            Self::Read { source, .. } | Self::CreateFolder { source, .. } => Some(source),
            Self::Toml { source, .. } | Self::Edit { source, .. } => Some(source),
            Self::Save { source, .. } | Self::Load { source, .. } => Some(source),
            Self::Unwritable { reason, .. } => Some(reason.as_ref()),
            Self::Query { source } => Some(source),
            Self::Watcher { source } | Self::Watch { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<PathError> for WorkspaceError {
    fn from(error: PathError) -> Self {
        Self::Path(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_escape_paths_and_keys() {
        let error = WorkspaceError::NotRegularFile {
            path: PathBuf::from("a\u{1b}[2J/.gitignore"),
        };
        assert!(
            error.to_string().contains(r"a\u{1b}[2J/.gitignore"),
            "{error}"
        );
        let error = WorkspaceError::UnknownSetting {
            key: "ui.\u{202e}x".to_string(),
        };
        assert_eq!(error.to_string(), r"no setting is named `ui.\u{202e}x`");
    }

    #[test]
    fn a_file_outside_the_folder_names_both_escaped() {
        let error = WorkspaceError::NotInFolder {
            path: PathBuf::from("/home/u/.ssh/\u{202e}config"),
            folder: PathBuf::from("/home/u/project"),
        };
        assert_eq!(
            error.to_string(),
            r"`/home/u/.ssh/\u{202e}config` is not inside the folder `/home/u/project`"
        );
        assert!(error.source().is_none());
    }

    #[test]
    fn a_folder_reached_through_a_link_is_named_escaped() {
        let error = WorkspaceError::NotBrowsable {
            path: PathBuf::from("src/\u{202e}lib"),
        };
        assert_eq!(
            error.to_string(),
            r"`src/\u{202e}lib` is not a folder reached without a symbolic link"
        );
        assert!(error.source().is_none());
    }

    #[test]
    fn a_refused_folder_says_why_and_that_a_grant_covers_its_folders() {
        let error = WorkspaceError::TrustRefused {
            path: PathBuf::from("/home"),
            refusal: Refusal::HoldsHome,
        };
        assert_eq!(
            error.to_string(),
            "`/home` is never trusted: it holds the home folder, and trusting a folder trusts \
             every folder inside it"
        );
        assert!(error.source().is_none());
    }

    #[test]
    fn an_unwritable_file_gives_its_reason_as_its_source() {
        let error = WorkspaceError::Unwritable {
            path: PathBuf::from("/c/settings.toml"),
            reason: Arc::new(WorkspaceError::Version {
                path: PathBuf::from("/c/settings.toml"),
            }),
        };
        assert!(error.source().is_some());
        assert!(error.to_string().contains("does not read"), "{error}");
    }

    #[test]
    fn a_folder_not_watched_names_it_escaped_and_gives_the_limits_fix() {
        let error = WorkspaceError::Watch {
            path: PathBuf::from("/p/\u{202e}src"),
            source: cargobay_platform::Error::WatchLimit {
                limit: cargobay_platform::watch::Limit::Watches,
                current: Some(8_192),
            },
        };
        assert_eq!(
            error.to_string(),
            "cannot watch `/p/\\u{202e}src` for changes, so it is checked now and then instead: \
              the system allows no more inotify watches (fs.inotify.max_user_watches is 8192): \
              raise the limit with sudo sysctl fs.inotify.max_user_watches=524288, and keep it \
              after a restart with the line fs.inotify.max_user_watches=524288 in a file in \
              /etc/sysctl.d/"
        );
        assert!(error.source().is_some());
        let error = WorkspaceError::Watcher {
            source: cargobay_platform::Error::Unsupported {
                what: "file watching",
                os: "macos",
            },
        };
        assert!(
            error
                .to_string()
                .starts_with("cannot watch files for changes: Cargobay has no file watching"),
            "{error}"
        );
        assert!(error.source().is_some());
        let error = WorkspaceError::TooManyWatches { most: 3 };
        assert_eq!(
            error.to_string(),
            "Cargobay watches at most 3 folders for changes, and checks the others now and then"
        );
        assert!(error.source().is_none());
        let error = WorkspaceError::TooManyFolders { most: 3 };
        assert_eq!(
            error.to_string(),
            "Cargobay watches at most 3 folders of a folder for changes, and does not see \
             changes in the others"
        );
        assert!(error.source().is_none());
        let error = WorkspaceError::TooManyPolled { most: 3 };
        assert_eq!(
            error.to_string(),
            "Cargobay checks at most 3 entries of the folders it cannot watch, and does not see \
             changes in the others until it can watch them"
        );
        assert!(error.source().is_none());
    }

    #[test]
    fn a_file_changed_on_disk_says_what_a_save_would_do() {
        let error = WorkspaceError::ChangedOnDisk {
            path: PathBuf::from("src/\u{202e}lib.rs"),
        };
        assert_eq!(
            error.to_string(),
            "`src/\\u{202e}lib.rs` changed on disk since it was opened or saved: overwrite it, \
              or reload it, which replaces the changes not saved"
        );
        assert!(error.source().is_none());
    }

    #[test]
    fn a_save_during_a_check_says_it_waits() {
        let error = WorkspaceError::CheckInFlight {
            path: PathBuf::from("src/\u{202e}lib.rs"),
        };
        assert_eq!(
            error.to_string(),
            "`src/\\u{202e}lib.rs` is being checked for changes on disk; a save waits for the check"
        );
        assert!(error.source().is_none());
    }
}
