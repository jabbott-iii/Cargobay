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

//! Open buffers: the text of each open file, its undo history, and its
//! loads and saves, which run on workers (M4.11, ADR-0068, ADR-0069).
//!
//! New in Cargobay.
//!
//! # Buffers
//!
//! A [`Buffer`] is one open file: its text, a [`Rope`], and the [`History`]
//! every edit goes through (ADR-0020). [`Buffers`] holds them, each under
//! a [`BufferId`] that is never used again, and finds one by its file's
//! canonical path ([`cargobay_core::path::canonicalize`]), so that a file
//! opened through two spellings, or through a symbolic link and its
//! target, is one buffer.
//!
//! # Work on workers
//!
//! Reading and writing files blocks, and the main thread never waits
//! (`AGENTS.md` rule 6). So [`Buffers`] never touches the file system
//! itself. It hands out jobs, plain values that can move to another
//! thread, and takes back what they did:
//!
//! - [`Buffers::open`], or [`Buffers::open_in`] for a file of a folder,
//!   gives a [`LoadJob`]; a worker calls [`LoadJob::run`];
//!   [`Buffers::finish_load`] makes the buffer from the [`LoadDone`].
//! - [`Buffers::save`] gives a [`SaveJob`]; a worker calls
//!   [`SaveJob::run`]; [`Buffers::finish_save`] takes the [`SaveDone`] and
//!   says what happened ([`SaveReport`]).
//!
//! Each [`Buffer`] has a [`Version`] that every edit raises. A job carries
//! the buffer and the version it was made for, so a result can be told
//! from a later one; [`Buffers::is_current`] says whether a version is
//! still the buffer's. A save's result for a buffer that was closed, or
//! that is not the save the buffer waits for, is stale and dropped
//! ([`SaveReport::Stale`]).
//!
//! # Loads
//!
//! A load canonicalizes its path, then opens the file through
//! `platform::file`, never waiting on a pipe and reading only a regular
//! file, and decodes it ([`cargobay_text::file::load_opened`]). A file of
//! a folder ([`Buffers::open_in`]) must be inside the folder, and opens
//! from the root the folder holds open, refusing a symbolic link at every
//! name, so a link swapped in after the path was canonicalized cannot
//! make a buffer hold a file from outside under an inside file's path
//! (M4.19, ADR-0090). Any other file ([`Buffers::open`]) opens the same
//! way from its parent folder, held open for the load, so its buffer
//! holds the text of the file its canonical path names (ADR-0094).
//! [`LoadJob::run`] says what each kind of load does, and what it does
//! where `platform` cannot open a file that way yet. A folder's file keeps
//! its folder, and saves beneath its root too ([Saving](self#saving)).
//!
//! # Large files
//!
//! A file of more than [`LARGE_FILE_BYTES`] (16 MiB) loads whole, like any
//! other, and its buffer opens read-only ([`ReadOnly::Large`]) until
//! [`Buffer::make_editable`] (ADR-0068). A file with bytes that are not
//! text has no format to save in, so its buffer stays read-only
//! ([`ReadOnly::NotText`]).
//!
//! # Saving
//!
//! A save is serialized per buffer: [`Buffers::save`] takes a
//! [`Checkpoint`] of the history, the job writes the checkpoint's text,
//! and a success marks that revision saved
//! ([`History::mark_saved`]), so [`Buffer::is_modified`] is false exactly
//! when the text is the one on disk. A second save waits for the first
//! ([`WorkspaceError::SaveInFlight`]).
//!
//! A save writes a temporary file beside the file and renames it over the
//! file, so a crash leaves the old text or the new, never a mix
//! (ADR-0025). The rename puts a *new* file at the path, which differs
//! from the old one when the old one has other names (hard links), which
//! keep the old text, or when a new file there gets another owner or
//! group than the old one has. So a save in [`SaveMode::Check`], the
//! default, looks before it renames (ADR-0069):
//!
//! 1. [`cargobay_text::file::prepare`] writes and syncs the temporary file.
//! 2. `platform::file::metadata` reads the file the save replaces (after
//!    its symbolic links) and the temporary file: the file's link count,
//!    owner and group, and the owner and group the file system really gave
//!    the new file.
//! 3. When the file has one name and the two agree, the save renames.
//!    Otherwise it removes the temporary file, changes nothing, and asks
//!    ([`SaveReport::Asks`] with a [`SaveQuestion`]). An id that could not
//!    be read, or that is [`OVERFLOW_ID`] (which a user namespace shows for
//!    ids it does not map, and NFS gives squashed users), counts as not
//!    knowing, and the save asks.
//!
//! The user answers by saving again with [`SaveQuestion::write_in_place`]
//! ([`SaveMode::InPlace`]), which writes over the file and keeps its
//! identity but is not atomic, or [`SaveQuestion::save_as_new_file`]
//! ([`SaveMode::NewFile`]), the atomic save of what the question showed;
//! or does nothing, which cancels. A new file is saved without a question, unless
//! a file appeared at its path while the save was writing
//! ([`SaveQuestion::appeared`]).
//!
//! # An answer is for the question it answers
//!
//! The user answers later, and by then much can change: another program
//! renamed its own file over the path, or deleted the file and made a new
//! one; the file gained or lost a name, an owner or a group; or the caller
//! kept the answer to use again. So an answer is bound to one question of
//! one buffer (M4.12, ADR-0070):
//!
//! - **Only the question makes an answer** ([`SaveQuestion::write_in_place`],
//!   [`SaveQuestion::save_as_new_file`]), and the answer names the buffer
//!   and the save that asked ([`Answer`]).
//! - **An answer is used once.** A buffer keeps the question its last save
//!   asked ([`Buffer::asked`]) until its next save starts. That save takes
//!   it: an answer to it does what it says; an answer to an earlier
//!   question, or one used already, runs as [`SaveMode::Check`]; an answer
//!   given to another buffer's save is
//!   [`WorkspaceError::AnswerToAnotherBuffer`].
//! - **"Write in place" writes only into the file asked about.**
//!   [`cargobay_text::file::write_in_place_if`] gives the file it opened to
//!   a check, which compares its identity (`platform::file::FileId`: device,
//!   inode number and birth time) with the question's before a byte is
//!   written. If the path now reaches another file, or none, the save runs
//!   as a checked save, which asks again when that file needs it, or makes
//!   the file anew, as a checked save of a deleted file does.
//! - **"Save as a new file" renames only what the user was shown.** It
//!   prepares its temporary file and asks the question again: if it is the
//!   question answered (the same target, identity, names, owner and new
//!   owner), it renames; if there is nothing to ask now, it renames as a
//!   checked save would; otherwise it asks the new question. As for a
//!   checked save, the look comes before the commit, which still gives the
//!   temporary file its permissions and syncs it before the rename, so a
//!   file another program renames over the path during that sync is not
//!   seen.
//! - **A look that failed never counts as knowing.** Where `platform`
//!   reads no metadata on this system, a question knows nothing of the file
//!   and an answer acts on whatever the path reaches, as the save always
//!   did there. On a system where it does, a question one of whose looks
//!   failed (a missing file, a link loop, an error of the file system) is
//!   answered by "save as a new file" only by asking again. "Write in
//!   place" needs only the identity of the file itself: it writes when the
//!   file it opened is the one whose identity the question read, whatever
//!   the look at the temporary file found, and never when that identity
//!   could not be read.
//!
//! On systems where `platform` cannot read a file's metadata yet (macOS
//! until M11.8, Windows until M12.2), the check cannot know, so every save
//! over an existing file asks.
//!
//! # A folder's file saves beneath its root
//!
//! A buffer that [`Buffers::open_in`] loaded, or found open, keeps its
//! folder, and every save of it, in every [`SaveMode`], writes beneath the
//! root the folder holds open, never through a symbolic link (M4.20,
//! ADR-0093, ADR-0095). `platform::file::Place` holds the folder that
//! holds the file, opened from the root one name at a time and refusing a
//! link at any name, and the save takes the steps above there, in the
//! same order as [`cargobay_text::file::save`]: it looks at the file's own
//! name without following a link, refusing anything but a regular file,
//! and checks that the user may write it; makes the temporary file beside
//! it, named [`TEMP_PREFIX`], only where nothing is at that name, private
//! until the commit; writes the text with
//! [`cargobay_text::encoding::encode`] and syncs it; looks at the file and
//! the temporary file; gives the temporary file the file's permission bits
//! less setuid and setgid; renames it over the file's name, which replaces
//! the name itself, a link put there included, never the file such a link
//! names; and syncs the folder. "Write in place" opens the file beneath the
//! root too, never through a link, and writes only into the file asked
//! about. So a link that another program puts at the file's path, or at a
//! folder on its way, cannot make a save write, rename or remove a file
//! outside the folder.
//!
//! A link, a pipe or anything else that is not a regular file at the
//! file's name is refused ([`WorkspaceError::NotRegularFile`]; a folder
//! there is [`WorkspaceError::Save`] with
//! [`TextError::NotRegularFile`]), and so is a link or a file where a
//! folder on the way was ([`WorkspaceError::NotBrowsable`]), as a load
//! refuses them (ADR-0094). A buffer of no folder, and every buffer where
//! `platform` holds no folder open (every system but Linux, until M11.8
//! and M12.2), saves by its path, following its links.
//!
//! # Changed on disk
//!
//! Another program may change an open buffer's file: a formatter, `git
//! checkout`, another editor. The watcher ([`crate::watch`]) says which
//! paths to look at again; [`Buffers::check`] gives a [`CheckJob`] that a
//! worker runs, reading the file as a load reads it, beneath the folder's
//! root for a folder's file, and comparing its text and format with what
//! the buffer last loaded or saved, which each buffer keeps. So
//! Cargobay's own save, which the watcher reports too, is no change.
//! [`Buffers::finish_check`] then does what ADR-0097 decided (M4.21):
//!
//! - **A buffer with no unsaved changes reloads,** as one edit through
//!   its history (ADR-0020), which undo takes back: the span between the
//!   two texts' common start and common end is replaced, so its editors'
//!   cursors outside that span stay where they were, and every editor
//!   follows the change sets of [`CheckReport::Reloaded`]. The reloaded
//!   revision is the one on disk, so the buffer is not modified.
//! - **A buffer with unsaved changes keeps them,** marked changed on disk
//!   ([`Disk::Changed`]). Its next save, in any [`SaveMode`], is refused
//!   with [`WorkspaceError::ChangedOnDisk`] until the user answers the
//!   question its owner then asks: "overwrite" ([`DiskChange::overwrite`],
//!   [`SaveMode::Overwrite`]), which saves as [`SaveMode::Check`] does;
//!   "reload" ([`Buffers::reload`]), which replaces the buffer's text with
//!   the file's as one undo step, so undo brings the changes back; or
//!   neither, which cancels. An answer is for the change it answers: a
//!   change to a text other than the one the question was about asks
//!   again, as a save's answers are bound to their question (ADR-0070).
//! - **A buffer whose file is gone keeps its text,** marked deleted
//!   ([`Disk::Deleted`]), and a save makes the file again.
//!
//! A check and a save of one buffer never overlap: a check is refused
//! while a save runs ([`WorkspaceError::SaveInFlight`]), and a save while
//! a check runs ([`WorkspaceError::CheckInFlight`]), so no save writes
//! over a change a check is finding, and no check reads a file a save is
//! writing. A check for a buffer closed or checked again since is stale
//! ([`CheckReport::Stale`]): the latest look decides.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, BufWriter, ErrorKind, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use cargobay_core::path;
use cargobay_platform::file::{self as platform_file, FileId, Metadata, NewFile, Place};
use cargobay_text::encoding::encode;
use cargobay_text::file::{self as text_file, InPlace, LineEndings, Loaded, TEMP_PREFIX};
use cargobay_text::{
    ChangeSet, Checkpoint, FileStep, Format, Group, History, LineBreak, Rope, Selection, TextError,
    Transaction,
};

use crate::WorkspaceError;
use crate::folder::Folder;

pub use cargobay_platform::file::Owner;
pub use cargobay_text::file::LARGE_FILE_BYTES;

/// The id that stands for an unknown one: what Linux shows inside a user
/// namespace for a user or group it does not map (the default of
/// `/proc/sys/kernel/overflowuid` and `overflowgid`, user_namespaces(7)),
/// and NFS's default anonymous user and group for squashed ones
/// (exports(5)). A save that sees it on either side asks (ADR-0069).
pub const OVERFLOW_ID: u32 = 65534;

/// An open buffer's id, unique among the buffers a [`Buffers`] ever held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BufferId(u64);

impl BufferId {
    /// The number, as messages show it.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// How many times a buffer was edited: each [`Buffer::edit`] raises it,
/// so a result made for one version can be told from a later one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Version(u64);

impl Version {
    /// The number: 0 when the buffer was loaded.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Why a buffer is read-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ReadOnly {
    /// The file has more than [`LARGE_FILE_BYTES`]: it opens read-only
    /// until [`Buffer::make_editable`] (ADR-0068).
    Large,
    /// The file has bytes that are not text, which loading replaced with
    /// U+FFFD, so there is no format to save the text in, and saving would
    /// lose the bytes ([`Loaded::read_only`]). It stays read-only.
    NotText,
}

impl fmt::Display for ReadOnly {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Large => "it is larger than 16 MiB, and opens read-only until made editable",
            Self::NotText => "it holds bytes that are not text, which a save would lose",
        })
    }
}

/// How a save writes the file ([`Buffers::save`]).
///
/// Only a [`SaveQuestion`] makes the two answers, each for that question
/// alone, so no save skips the check without a question behind it (the
/// [module documentation](self#an-answer-is-for-the-question-it-answers),
/// ADR-0070).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveMode {
    /// The atomic save, which first asks when its rename would split a
    /// hard link or give the file another owner or group (the [module
    /// documentation](self#saving)). What a save does by default.
    Check,
    /// The answer "save as a new file" ([`SaveQuestion::save_as_new_file`]):
    /// the atomic save, which splits the link, or gives the file the
    /// saver's owner and group, as the question said. It renames when the
    /// question asked again just before is the one answered, or there is
    /// none; otherwise it asks the new one.
    NewFile(Answer),
    /// The answer "write in place" ([`SaveQuestion::write_in_place`]):
    /// writing over the file without a rename
    /// ([`cargobay_text::file::write_in_place_if`]), which keeps the file's
    /// links, owner, group, permissions, access list and extended
    /// attributes, but leaves it part-written if Cargobay or the machine
    /// stops during the write. It writes only into the file the question
    /// asked about; if the path reaches another file, or none, the save
    /// runs as [`SaveMode::Check`] instead.
    InPlace(Answer),
    /// The answer "overwrite" to a change on disk ([`DiskChange::overwrite`]):
    /// a buffer marked [`Disk::Changed`] saves, as [`SaveMode::Check`]
    /// does, over what another program wrote (M4.21, ADR-0097). An answer
    /// to an earlier change runs as no answer: the save is refused again
    /// while the buffer is marked, and runs as [`SaveMode::Check`] when it
    /// no longer is.
    Overwrite(Answer),
}

/// What a buffer knows of its file on disk, from the last check
/// ([`Buffers::finish_check`], the [module
/// documentation](self#changed-on-disk), M4.21, ADR-0097).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Disk {
    /// The file holds what the buffer last loaded or saved, as far as the
    /// last check knows.
    Same,
    /// The file changed since, and the buffer has unsaved changes: its
    /// next save is refused ([`WorkspaceError::ChangedOnDisk`]) until the
    /// answer [`DiskChange::overwrite`], or a [reload](Buffers::reload).
    Changed(DiskChange),
    /// The file is gone from the buffer's path. A save makes it again.
    Deleted,
}

/// A change on disk to the file of a buffer with unsaved changes, which
/// its owner asks the user about: overwrite, reload, or cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskChange {
    answer: Answer,
}

impl DiskChange {
    /// The answer "overwrite": the save that saves the buffer over this
    /// change ([`Buffers::save`]). It answers this change alone.
    pub fn overwrite(&self) -> SaveMode {
        SaveMode::Overwrite(self.answer)
    }

    /// The buffer whose file changed.
    pub fn buffer(&self) -> BufferId {
        self.answer.buffer
    }
}

/// What an answer answers: the buffer and the save whose
/// [`SaveQuestion`] it is (ADR-0070).
///
/// Only [`SaveQuestion::write_in_place`] and
/// [`SaveQuestion::save_as_new_file`] make one. It is taken once, by the
/// next save of its buffer ([`Buffers::save`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Answer {
    buffer: BufferId,
    ticket: u64,
}

impl Answer {
    /// The buffer whose question this answers.
    pub fn buffer(&self) -> BufferId {
        self.buffer
    }
}

/// What a look at a file's metadata found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// The file's metadata.
    Read(Metadata),
    /// `platform` reads no metadata on this system (macOS until M11.8,
    /// Windows until M12.2).
    Unsupported,
    /// The look failed: the file is missing or cannot be reached, a link
    /// leads round in a loop, or the file system erred.
    Failed,
}

impl Look {
    /// What `platform` answered.
    fn of(found: Result<Metadata, cargobay_platform::Error>) -> Self {
        match found {
            Ok(metadata) => Self::Read(metadata),
            Err(cargobay_platform::Error::Unsupported { .. }) => Self::Unsupported,
            Err(_) => Self::Failed,
        }
    }

    /// What a [`Place`]'s look answered: a missing file is a look that
    /// failed, as it is for a look by path.
    fn of_place(found: Result<Option<Metadata>, cargobay_platform::Error>) -> Self {
        match found {
            Ok(Some(metadata)) => Self::Read(metadata),
            Ok(None) => Self::Failed,
            Err(error) => Self::of(Err(error)),
        }
    }

    /// The metadata, if it was read.
    fn metadata(self) -> Option<Metadata> {
        match self {
            Self::Read(metadata) => Some(metadata),
            Self::Unsupported | Self::Failed => None,
        }
    }
}

/// One open file: its text, its history, and what loading found out
/// about it.
///
/// `Debug` shows sizes and states, never the text.
pub struct Buffer {
    id: BufferId,
    path: PathBuf,
    text: Rope,
    history: History,
    format: Option<Format>,
    line_endings: LineEndings,
    trailing_break: Option<LineBreak>,
    file_len: u64,
    read_only: Option<ReadOnly>,
    version: Version,
    saving: Option<Saving>,
    asked: Option<SaveQuestion>,
    /// The folder whose file this is, which its saves write beneath
    /// (M4.20): the folder of [`Buffers::open_in`], or `None` for
    /// [`Buffers::open`].
    folder: Option<Folder>,
    /// The text last loaded, saved or reloaded: what a check compares the
    /// file with (M4.21). It shares the history's text, so it costs only
    /// the parts edited since.
    on_disk: Rope,
    /// What the last check found.
    disk: Disk,
    /// The file's text that [`Disk::Changed`] is about, so that a check
    /// that finds it again keeps the change's answer.
    seen: Option<Rope>,
    /// The ticket of the check the buffer waits for.
    checking: Option<u64>,
}

/// The save a buffer waits for.
struct Saving {
    ticket: u64,
    checkpoint: Checkpoint,
}

impl Buffer {
    /// The id.
    pub fn id(&self) -> BufferId {
        self.id
    }

    /// The file's canonical path, which [`Buffers::find`] looks up.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The text.
    pub fn text(&self) -> &Rope {
        &self.text
    }

    /// The undo history.
    pub fn history(&self) -> &History {
        &self.history
    }

    /// The format a save writes, the one the file was read in; `None`
    /// exactly when the buffer is [`ReadOnly::NotText`].
    pub fn format(&self) -> Option<Format> {
        self.format
    }

    /// The file's line breaks when it was loaded, by kind, for the break
    /// a new line takes ([`LineEndings::dominant`]).
    pub fn line_endings(&self) -> LineEndings {
        self.line_endings
    }

    /// The break the file ended with when it was loaded, if any.
    pub fn trailing_break(&self) -> Option<LineBreak> {
        self.trailing_break
    }

    /// The file's size in bytes when it was loaded.
    pub fn file_len(&self) -> u64 {
        self.file_len
    }

    /// Why the buffer is read-only, or `None` when it may be edited.
    pub fn read_only(&self) -> Option<ReadOnly> {
        self.read_only
    }

    /// The version: how many times [`Buffer::edit`] was called.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Whether the text differs from the one last saved or loaded
    /// ([`History::is_modified`]).
    pub fn is_modified(&self) -> bool {
        self.history.is_modified()
    }

    /// Whether a save is running.
    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// The question the buffer's last save asked, which an answer may still
    /// answer: until the buffer's next save starts.
    pub fn asked(&self) -> Option<&SaveQuestion> {
        self.asked.as_ref()
    }

    /// What the last check found of the file on disk ([`Buffers::check`]):
    /// [`Disk::Same`] until a check finds otherwise.
    pub fn disk(&self) -> &Disk {
        &self.disk
    }

    /// The text and its history, to edit through the history (ADR-0020).
    /// The version goes up by one, whether or not the caller then changes
    /// the text, so a result made before is no longer current.
    ///
    /// # Errors
    ///
    /// [`WorkspaceError::ReadOnlyBuffer`] when the buffer is read-only.
    pub fn edit(&mut self) -> Result<(&mut Rope, &mut History), WorkspaceError> {
        if let Some(why) = self.read_only {
            return Err(WorkspaceError::ReadOnlyBuffer {
                path: self.path.clone(),
                why,
            });
        }
        self.version = Version(self.version.0.saturating_add(1));
        Ok((&mut self.text, &mut self.history))
    }

    /// Lets a large file's buffer be edited and saved ([`ReadOnly::Large`]).
    /// A buffer that may be edited already stays so.
    ///
    /// # Errors
    ///
    /// [`WorkspaceError::ReadOnlyBuffer`] for [`ReadOnly::NotText`], which
    /// stays read-only.
    pub fn make_editable(&mut self) -> Result<(), WorkspaceError> {
        match self.read_only {
            None | Some(ReadOnly::Large) => {
                self.read_only = None;
                Ok(())
            }
            Some(why) => Err(WorkspaceError::ReadOnlyBuffer {
                path: self.path.clone(),
                why,
            }),
        }
    }
}

impl fmt::Debug for Buffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Buffer")
            .field("id", &self.id)
            .field("path", &self.path)
            .field("len", &self.text.len())
            .field("format", &self.format)
            .field("read_only", &self.read_only)
            .field("version", &self.version)
            .field("modified", &self.is_modified())
            .field("saving", &self.is_saving())
            .field("disk", &self.disk)
            .finish()
    }
}

/// Whether [`Buffers::finish_load`] made a buffer or found one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// The buffer of the file.
    pub id: BufferId,
    /// Whether the file was open already, under another spelling or
    /// through a link perhaps. Then the text just read was dropped, and
    /// the buffer is as it was.
    pub already_open: bool,
}

/// The open buffers.
#[derive(Debug, Default)]
pub struct Buffers {
    buffers: BTreeMap<BufferId, Buffer>,
    by_path: BTreeMap<PathBuf, BufferId>,
    next_id: u64,
}

/// The next save's ticket. One counter for the whole process, so that a
/// save's ticket, and the [`Answer`] to its question, is never another
/// [`Buffers`]' too: an answer that one `Buffers` made, given to another's
/// buffer of the same [`BufferId`], answers no question there (M4.12's
/// second review).
static NEXT_TICKET: AtomicU64 = AtomicU64::new(0);

impl Buffers {
    /// No buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// A job that loads the file at `path`, for a worker to run. Nothing
    /// happens until [`LoadJob::run`]; then [`Buffers::finish_load`] opens
    /// its buffer.
    ///
    /// The path's symbolic links are followed to its canonical path, and
    /// the file opened is the one that path names: a link put at any of
    /// its names since is refused, no pipe is waited on, and only a
    /// regular file loads ([`LoadJob::run`]). A file of a folder loads
    /// through [`Buffers::open_in`] instead.
    pub fn open(&self, path: impl Into<PathBuf>) -> LoadJob {
        LoadJob {
            path: path.into(),
            folder: None,
        }
    }

    /// A job that loads the file at `path` as one of `folder`'s: from the
    /// root the folder holds open, never through a symbolic link, and only
    /// if the file is inside the folder (M4.19, ADR-0090). Nothing happens
    /// until [`LoadJob::run`]; then [`Buffers::finish_load`] opens its
    /// buffer, or finds the one open for the file, whichever job loaded
    /// it.
    ///
    /// The job holds a clone of `folder`, which shares the root it holds.
    pub fn open_in(&self, folder: &Folder, path: impl Into<PathBuf>) -> LoadJob {
        LoadJob {
            path: path.into(),
            folder: Some(folder.clone()),
        }
    }

    /// Opens the buffer of a load that ran, or finds the one already open
    /// for its file. A large file's buffer is read-only
    /// ([`ReadOnly::Large`]), as is one of a file that is not text
    /// ([`ReadOnly::NotText`]).
    ///
    /// A buffer that a folder's load ([`Buffers::open_in`]) opened or found
    /// keeps that folder, and its saves write beneath the folder's root
    /// (the [module documentation](self#a-folders-file-saves-beneath-its-root),
    /// M4.20): one opened with [`Buffers::open`] takes the folder of the
    /// first such load of its file, which found the file inside it.
    ///
    /// # Errors
    ///
    /// The load's error: [`WorkspaceError::Path`] when the path could not
    /// be canonicalized (it is missing, say), and
    /// [`WorkspaceError::Load`] when the file could not be opened or read,
    /// or is a folder; [`WorkspaceError::NotRegularFile`] when it is a
    /// special file, or a symbolic link put at its name since the path was
    /// canonicalized; and [`WorkspaceError::NotBrowsable`] when a name on
    /// its way is now a symbolic link, or something else that is not a
    /// folder, naming the path down to it. A load of a folder's file
    /// ([`Buffers::open_in`]) also fails with
    /// [`WorkspaceError::NotInFolder`] when the file is not inside the
    /// folder.
    pub fn finish_load(&mut self, done: LoadDone) -> Result<Opened, WorkspaceError> {
        let (path, loaded) = done.result?;
        if let Some(&id) = self.by_path.get(&path) {
            if let Some(buffer) = self.buffers.get_mut(&id)
                && buffer.folder.is_none()
            {
                buffer.folder = done.folder;
            }
            return Ok(Opened {
                id,
                already_open: true,
            });
        }
        let read_only = if loaded.read_only() {
            Some(ReadOnly::NotText)
        } else if loaded.is_large() {
            Some(ReadOnly::Large)
        } else {
            None
        };
        let format = loaded.format();
        let line_endings = loaded.line_endings();
        let trailing_break = loaded.trailing_break();
        let file_len = loaded.file_len();
        let text = loaded.into_text();
        let on_disk = text.clone();
        // Its root revision, the text just loaded, is marked saved.
        let history = History::new(&text);
        let id = BufferId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.by_path.insert(path.clone(), id);
        self.buffers.insert(
            id,
            Buffer {
                id,
                path,
                text,
                history,
                format,
                line_endings,
                trailing_break,
                file_len,
                read_only,
                version: Version(0),
                saving: None,
                asked: None,
                folder: done.folder,
                on_disk,
                disk: Disk::Same,
                seen: None,
                checking: None,
            },
        );
        Ok(Opened {
            id,
            already_open: false,
        })
    }

    /// The buffer `id`, if it is open.
    pub fn get(&self, id: BufferId) -> Option<&Buffer> {
        self.buffers.get(&id)
    }

    /// The buffer `id`, to edit, if it is open.
    pub fn get_mut(&mut self, id: BufferId) -> Option<&mut Buffer> {
        self.buffers.get_mut(&id)
    }

    /// The buffer of the file whose canonical path is `path`, if one is
    /// open.
    pub fn find(&self, path: &Path) -> Option<BufferId> {
        self.by_path.get(path).copied()
    }

    /// The open buffers, in the order they were opened.
    pub fn iter(&self) -> impl Iterator<Item = &Buffer> {
        self.buffers.values()
    }

    /// How many buffers are open.
    pub fn len(&self) -> usize {
        self.buffers.len()
    }

    /// Whether no buffer is open.
    pub fn is_empty(&self) -> bool {
        self.buffers.is_empty()
    }

    /// Whether `version` is still the version of the open buffer `id`.
    pub fn is_current(&self, id: BufferId, version: Version) -> bool {
        self.get(id).is_some_and(|buffer| buffer.version == version)
    }

    /// Closes the buffer `id` and returns it, if it was open. The result of
    /// a save it was waiting for is then stale. Whether it had unsaved
    /// changes is the caller's to ask about first.
    pub fn close(&mut self, id: BufferId) -> Option<Buffer> {
        let buffer = self.buffers.remove(&id)?;
        self.by_path.remove(&buffer.path);
        Some(buffer)
    }

    /// Starts a save of the buffer `id` in `mode`: takes a checkpoint of its
    /// history and returns the job that writes its text, for a worker to
    /// run. [`Buffers::finish_save`] takes what it did.
    ///
    /// A save that starts takes the buffer's question ([`Buffer::asked`]),
    /// so an answer is used once: an answer to that question does what it
    /// says, and any other answer runs as [`SaveMode::Check`], which
    /// [`SaveJob::mode`] then reports (the [module
    /// documentation](self#an-answer-is-for-the-question-it-answers)).
    ///
    /// # Errors
    ///
    /// [`WorkspaceError::NoBuffer`] when `id` is not open;
    /// [`WorkspaceError::AnswerToAnotherBuffer`] when `mode` answers
    /// another buffer's question or change; [`WorkspaceError::ReadOnlyBuffer`] when
    /// the buffer is read-only; [`WorkspaceError::SaveInFlight`] when a save
    /// of it is running; [`WorkspaceError::CheckInFlight`] when a check or
    /// reload of it is running, after which the owner saves again (a check
    /// whose [`CheckDone`] never comes back, from a worker that failed, is
    /// replaced by a new check, which ends it);
    /// [`WorkspaceError::ChangedOnDisk`] when its file
    /// changed on disk ([`Disk::Changed`]) and `mode` is not the answer
    /// "overwrite" to that change (the [module
    /// documentation](self#changed-on-disk)). None of them takes the
    /// buffer's question.
    pub fn save(&mut self, id: BufferId, mode: SaveMode) -> Result<SaveJob, WorkspaceError> {
        let buffer = self
            .buffers
            .get_mut(&id)
            .ok_or(WorkspaceError::NoBuffer { id })?;
        let answer = match mode {
            SaveMode::Check => None,
            SaveMode::NewFile(answer) | SaveMode::InPlace(answer) | SaveMode::Overwrite(answer) => {
                Some(answer)
            }
        };
        if let Some(answer) = answer
            && answer.buffer != id
        {
            return Err(WorkspaceError::AnswerToAnotherBuffer {
                path: buffer.path.clone(),
                asked: answer.buffer,
            });
        }
        if let Some(why) = buffer.read_only {
            return Err(WorkspaceError::ReadOnlyBuffer {
                path: buffer.path.clone(),
                why,
            });
        }
        let Some(format) = buffer.format else {
            return Err(WorkspaceError::ReadOnlyBuffer {
                path: buffer.path.clone(),
                why: ReadOnly::NotText,
            });
        };
        if buffer.saving.is_some() {
            return Err(WorkspaceError::SaveInFlight {
                path: buffer.path.clone(),
            });
        }
        // The check may be finding a change that this save would write over:
        // its result decides whether this save needs an answer first.
        if buffer.checking.is_some() {
            return Err(WorkspaceError::CheckInFlight {
                path: buffer.path.clone(),
            });
        }
        if let Disk::Changed(change) = &buffer.disk {
            match mode {
                // The user chose to save over the change: it is answered,
                // whatever comes of the save.
                SaveMode::Overwrite(answer) if answer == change.answer => {
                    buffer.disk = Disk::Same;
                    buffer.seen = None;
                }
                _ => {
                    return Err(WorkspaceError::ChangedOnDisk {
                        path: buffer.path.clone(),
                    });
                }
            }
        }
        // The question, taken whatever this save is, so that no answer to it
        // is used twice; it answers only an answer to it.
        let asked = buffer.asked.take();
        let answered = match (answer, asked) {
            (Some(answer), Some(asked)) if asked.ticket == answer.ticket => Some(asked),
            _ => None,
        };
        let mode = if answered.is_some() {
            mode
        } else {
            SaveMode::Check
        };
        // Unique, not ordered: no other memory depends on it.
        let ticket = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
        let checkpoint = buffer.history.checkpoint();
        let job = SaveJob {
            id,
            ticket,
            version: buffer.version,
            path: buffer.path.clone(),
            text: checkpoint.text().clone(),
            format,
            mode,
            answered,
            folder: buffer.folder.clone(),
        };
        buffer.saving = Some(Saving { ticket, checkpoint });
        Ok(job)
    }

    /// Takes what a save did. A success marks the saved revision
    /// ([`History::mark_saved`]); a question or a failure leaves the buffer
    /// free to save again. A failure after which the file may hold neither
    /// text whole, or one whose durability is not known (a write in place
    /// stopped, a sync that failed), forgets which revision is on disk
    /// ([`History::clear_saved`]), so the buffer reads as modified.
    pub fn finish_save(&mut self, done: SaveDone) -> SaveReport {
        let Some(buffer) = self.buffers.get_mut(&done.id) else {
            return SaveReport::Stale;
        };
        if buffer
            .saving
            .as_ref()
            .is_none_or(|saving| saving.ticket != done.ticket)
        {
            return SaveReport::Stale;
        }
        let Some(saving) = buffer.saving.take() else {
            return SaveReport::Stale;
        };
        match done.outcome {
            Outcome::Saved => {
                // The file holds the saved text, whatever was there before.
                buffer.on_disk = saving.checkpoint.text().clone();
                buffer.disk = Disk::Same;
                buffer.seen = None;
                if let Err(source) = buffer.history.mark_saved(&saving.checkpoint) {
                    // Not reached: the checkpoint came from this history.
                    buffer.history.clear_saved();
                    return SaveReport::Failed {
                        id: done.id,
                        error: WorkspaceError::Save {
                            path: buffer.path.clone(),
                            source,
                        },
                    };
                }
                SaveReport::Saved {
                    id: done.id,
                    version: done.version,
                }
            }
            Outcome::Asks(question) => {
                buffer.asked = Some(question.clone());
                SaveReport::Asks {
                    id: done.id,
                    question,
                }
            }
            Outcome::Failed(error) => {
                if leaves_file_unknown(&error) {
                    buffer.history.clear_saved();
                }
                SaveReport::Failed { id: done.id, error }
            }
        }
    }
}

impl Buffers {
    /// A job that reads the file of the buffer `id` again and compares it
    /// with what the buffer last loaded or saved, for a worker to run, when
    /// the watcher reports its path ([`crate::watch`]); then
    /// [`Buffers::finish_check`] does what it found (the [module
    /// documentation](self#changed-on-disk), M4.21). A check made after it
    /// makes it stale, and a save waits until it is finished
    /// ([`WorkspaceError::CheckInFlight`]).
    ///
    /// # Errors
    ///
    /// [`WorkspaceError::NoBuffer`] when `id` is not open;
    /// [`WorkspaceError::SaveInFlight`] when a save of it is running, which
    /// decides what the file holds: check again after it, if the watcher
    /// reported the file meanwhile.
    pub fn check(&mut self, id: BufferId) -> Result<CheckJob, WorkspaceError> {
        self.check_job(id, Reload::IfUnmodified)
    }

    /// The answer "reload" to a change on disk: a job that reads the file
    /// of the buffer `id` again, after which [`Buffers::finish_check`]
    /// replaces the buffer's text with the file's, as one undo step, even
    /// when the buffer has unsaved changes, which undo brings back.
    ///
    /// # Errors
    ///
    /// As [`Buffers::check`].
    pub fn reload(&mut self, id: BufferId) -> Result<CheckJob, WorkspaceError> {
        self.check_job(id, Reload::Always)
    }

    fn check_job(&mut self, id: BufferId, reload: Reload) -> Result<CheckJob, WorkspaceError> {
        let buffer = self
            .buffers
            .get_mut(&id)
            .ok_or(WorkspaceError::NoBuffer { id })?;
        if buffer.saving.is_some() {
            return Err(WorkspaceError::SaveInFlight {
                path: buffer.path.clone(),
            });
        }
        // Unique, not ordered: no other memory depends on it.
        let ticket = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
        buffer.checking = Some(ticket);
        Ok(CheckJob {
            id,
            ticket,
            version: buffer.version,
            reload,
            path: buffer.path.clone(),
            folder: buffer.folder.clone(),
            text: buffer.text.clone(),
            on_disk: buffer.on_disk.clone(),
            format: buffer.format,
            seen: buffer.seen.clone(),
        })
    }

    /// Takes what a check found, and does what the [module
    /// documentation](self#changed-on-disk) says: reloads a buffer with no
    /// unsaved changes, or one a [reload](Buffers::reload) was asked for,
    /// as one undo step, its reloaded revision marked saved; marks a buffer
    /// with unsaved changes [`Disk::Changed`]; marks one whose file is gone
    /// [`Disk::Deleted`]; and clears the mark when the file holds what the
    /// buffer last loaded or saved again.
    ///
    /// The result of a check of a buffer closed or checked again since is
    /// [`CheckReport::Stale`]. A reload of a buffer edited
    /// while the check ran, which has no unsaved changes now, is
    /// [`CheckReport::Outdated`]: check it again.
    pub fn finish_check(&mut self, done: CheckDone) -> CheckReport {
        let Some(buffer) = self.buffers.get_mut(&done.id) else {
            return CheckReport::Stale;
        };
        // No save started while this check ran (`Buffers::save`), and none
        // was running when it started (`check_job`).
        if buffer.checking != Some(done.ticket) {
            return CheckReport::Stale;
        }
        buffer.checking = None;
        let id = done.id;
        let reread = match done.outcome {
            Checked::Same => {
                buffer.disk = Disk::Same;
                buffer.seen = None;
                return CheckReport::Same { id };
            }
            Checked::Missing => {
                buffer.disk = Disk::Deleted;
                buffer.seen = None;
                return CheckReport::Deleted { id };
            }
            Checked::Failed(error) => return CheckReport::Failed { id, error },
            Checked::Changed(reread) => reread,
        };
        let modified = buffer.history.is_modified();
        if done.reload == Reload::IfUnmodified && modified {
            let answer = match &buffer.disk {
                Disk::Changed(change) if reread.seen_before => change.answer,
                _ => Answer {
                    buffer: id,
                    // Unique, not ordered: no other memory depends on it.
                    ticket: NEXT_TICKET.fetch_add(1, Ordering::Relaxed),
                },
            };
            buffer.disk = Disk::Changed(DiskChange { answer });
            buffer.seen = Some(reread.text);
            return CheckReport::Changed { id };
        }
        if buffer.version != done.version {
            return CheckReport::Outdated { id };
        }
        let Reread {
            text,
            format,
            line_endings,
            trailing_break,
            file_len,
            not_text,
            large,
            change,
            seen_before: _,
        } = *reread;
        // The history's cursor goes to the change, before it and after;
        // each editor keeps its own, following `changes`.
        let caret = Selection::caret(change.start);
        let transaction = Transaction::new(change.changes, caret.clone());
        let step = match buffer.history.commit(
            &mut buffer.text,
            transaction,
            &caret,
            Instant::now(),
            Group::New,
        ) {
            Ok(step) => step,
            // Not reached: the change was made for this text, which the
            // version shows has not changed since.
            Err(source) => {
                return CheckReport::Failed {
                    id,
                    error: WorkspaceError::Load {
                        path: buffer.path.clone(),
                        source,
                    },
                };
            }
        };
        let checkpoint = buffer.history.checkpoint();
        if buffer.history.mark_saved(&checkpoint).is_err() {
            // Not reached: the checkpoint came from this history.
            buffer.history.clear_saved();
        }
        buffer.on_disk = text;
        buffer.format = format;
        buffer.line_endings = line_endings;
        buffer.trailing_break = trailing_break;
        buffer.file_len = file_len;
        buffer.read_only = if not_text {
            Some(ReadOnly::NotText)
        } else if large && buffer.read_only.is_some() {
            Some(ReadOnly::Large)
        } else {
            None
        };
        buffer.disk = Disk::Same;
        buffer.seen = None;
        buffer.version = Version(buffer.version.0.saturating_add(1));
        CheckReport::Reloaded {
            id,
            version: buffer.version,
            changes: step.changes,
        }
    }
}

/// Whether a check reloads a buffer that has unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reload {
    /// Only one without: [`Buffers::check`].
    IfUnmodified,
    /// Always: [`Buffers::reload`].
    Always,
}

/// A check of an open buffer's file for a worker to run
/// ([`Buffers::check`], [`Buffers::reload`]).
///
/// `Debug` shows the buffer and its path, never the text.
pub struct CheckJob {
    id: BufferId,
    ticket: u64,
    version: Version,
    reload: Reload,
    path: PathBuf,
    folder: Option<Folder>,
    /// The buffer's text when the check was made.
    text: Rope,
    on_disk: Rope,
    format: Option<Format>,
    seen: Option<Rope>,
}

impl CheckJob {
    /// The buffer checked.
    pub fn id(&self) -> BufferId {
        self.id
    }

    /// The file checked: the buffer's canonical path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the file as its buffer's load did, by its canonical path:
    /// beneath the folder's root for a folder's file, from its parent
    /// folder held open otherwise, refusing a symbolic link at any name
    /// and anything but a regular file ([`LoadJob::run`]). Then compares
    /// its text and format with the buffer's last loaded or saved ones,
    /// and when they differ, finds the smallest span of the buffer's text
    /// to replace. It blocks on the file system, and takes time linear in
    /// the file's size, so run it on a worker, never on the main thread.
    pub fn run(self) -> CheckDone {
        let loaded = match &self.folder {
            Some(folder) => load_beneath(folder, &self.path),
            None => load_regular(&self.path),
        };
        let outcome = match loaded {
            Ok(loaded) => self.compare(loaded),
            Err(error) if is_missing(&error) => Checked::Missing,
            Err(error) => Checked::Failed(error),
        };
        CheckDone {
            id: self.id,
            ticket: self.ticket,
            version: self.version,
            reload: self.reload,
            outcome,
        }
    }

    /// What the file `loaded` is to the buffer.
    fn compare(&self, loaded: Loaded) -> Checked {
        let format = loaded.format();
        if format == self.format && *loaded.text() == self.on_disk {
            return Checked::Same;
        }
        let seen_before = self.seen.as_ref().is_some_and(|seen| seen == loaded.text());
        let change = match Replace::between(&self.text, loaded.text()) {
            Ok(change) => change,
            // Not reached: the span lies on char boundaries of both texts.
            Err(source) => {
                return Checked::Failed(WorkspaceError::Load {
                    path: self.path.clone(),
                    source,
                });
            }
        };
        let not_text = loaded.read_only();
        let large = loaded.is_large();
        let line_endings = loaded.line_endings();
        let trailing_break = loaded.trailing_break();
        let file_len = loaded.file_len();
        Checked::Changed(Box::new(Reread {
            text: loaded.into_text(),
            format,
            line_endings,
            trailing_break,
            file_len,
            not_text,
            large,
            change,
            seen_before,
        }))
    }
}

impl fmt::Debug for CheckJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CheckJob")
            .field("id", &self.id)
            .field("version", &self.version)
            .field("reload", &self.reload)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

/// Whether a load's error says the file is not there: its open found no
/// file, or no folder on the way.
fn is_missing(error: &WorkspaceError) -> bool {
    matches!(
        error,
        WorkspaceError::Load {
            source: TextError::Io { error, .. },
            ..
        } if error.kind() == ErrorKind::NotFound
    )
}

/// What a [`CheckJob`] found, for [`Buffers::finish_check`].
///
/// `Debug` shows sizes, never the text.
#[derive(Debug)]
pub struct CheckDone {
    id: BufferId,
    ticket: u64,
    version: Version,
    reload: Reload,
    outcome: Checked,
}

impl CheckDone {
    /// The buffer checked.
    pub fn id(&self) -> BufferId {
        self.id
    }
}

#[derive(Debug)]
enum Checked {
    /// The file holds what the buffer last loaded or saved.
    Same,
    /// The file is not there.
    Missing,
    /// The file could not be read.
    Failed(WorkspaceError),
    /// The file holds another text or format.
    Changed(Box<Reread>),
}

/// A file read again that changed.
#[derive(Debug)]
struct Reread {
    text: Rope,
    format: Option<Format>,
    line_endings: LineEndings,
    trailing_break: Option<LineBreak>,
    file_len: u64,
    not_text: bool,
    large: bool,
    /// The change from the buffer's text when the check was made to the
    /// file's.
    change: Replace,
    /// Whether this text is the one the buffer's [`Disk::Changed`] is
    /// about.
    seen_before: bool,
}

/// The change that makes one text another, as one replacement of the span
/// between their common start and common end.
#[derive(Debug)]
struct Replace {
    /// Where the span starts, in both texts.
    start: usize,
    changes: ChangeSet,
}

impl Replace {
    /// The change from `old` to `new`: their common start and common end
    /// are kept, each cut back to a char boundary, and what lies between
    /// replaced.
    fn between(old: &Rope, new: &Rope) -> Result<Self, TextError> {
        let start = common_start(old, new);
        // Equal bytes before `start` have equal boundaries in both texts.
        let start = old
            .floor_char_boundary(start)
            .min(new.floor_char_boundary(start));
        let most = old.len().min(new.len()) - start;
        let mut end = common_end(old, new, most);
        // Equal bytes after the span: a boundary in one is one in the other.
        while end > 0 && !old.is_char_boundary(old.len() - end) {
            end -= 1;
        }
        let (old_end, new_end) = (old.len() - end, new.len() - end);
        let changes = ChangeSet::new(old, [(start..old_end, new.slice(start..new_end)?)])?;
        Ok(Self { start, changes })
    }
}

/// How many bytes `a` and `b` start with in common.
fn common_start(a: &Rope, b: &Rope) -> usize {
    let (mut a_chunks, mut b_chunks) = (a.chunks(), b.chunks());
    let (mut x, mut y): (&[u8], &[u8]) = (&[], &[]);
    let mut same = 0;
    loop {
        if x.is_empty() {
            match a_chunks.next() {
                Some(chunk) => x = chunk.as_bytes(),
                None => return same,
            }
        }
        if y.is_empty() {
            match b_chunks.next() {
                Some(chunk) => y = chunk.as_bytes(),
                None => return same,
            }
        }
        let n = x.len().min(y.len());
        let (head_x, rest_x) = x.split_at(n);
        let (head_y, rest_y) = y.split_at(n);
        let equal = head_x
            .iter()
            .zip(head_y)
            .take_while(|(p, q)| p == q)
            .count();
        same += equal;
        if equal < n {
            return same;
        }
        (x, y) = (rest_x, rest_y);
    }
}

/// How many bytes, at most `most`, `a` and `b` end with in common.
fn common_end(a: &Rope, b: &Rope, most: usize) -> usize {
    let (mut a_chunks, mut b_chunks) = (a.chunks(), b.chunks());
    let (mut x, mut y): (&[u8], &[u8]) = (&[], &[]);
    let mut same = 0;
    while same < most {
        if x.is_empty() {
            match a_chunks.next_back() {
                Some(chunk) => x = chunk.as_bytes(),
                None => return same,
            }
        }
        if y.is_empty() {
            match b_chunks.next_back() {
                Some(chunk) => y = chunk.as_bytes(),
                None => return same,
            }
        }
        let n = x.len().min(y.len()).min(most - same);
        let (rest_x, tail_x) = x.split_at(x.len() - n);
        let (rest_y, tail_y) = y.split_at(y.len() - n);
        let equal = tail_x
            .iter()
            .rev()
            .zip(tail_y.iter().rev())
            .take_while(|(p, q)| p == q)
            .count();
        same += equal;
        if equal < n {
            return same;
        }
        (x, y) = (rest_x, rest_y);
    }
    same
}

/// What [`Buffers::finish_check`] did.
#[derive(Debug)]
#[non_exhaustive]
pub enum CheckReport {
    /// The file holds what the buffer last loaded or saved; a mark the
    /// buffer had is cleared.
    Same {
        /// The buffer.
        id: BufferId,
    },
    /// The buffer holds the file's text now, one undo step on, its
    /// version raised: every editor of it follows `changes`
    /// ([`cargobay_text::Step::changes`]).
    Reloaded {
        /// The buffer.
        id: BufferId,
        /// Its version now.
        version: Version,
        /// The change sets of the reload, from the text before to the
        /// text after: none when only the format changed.
        changes: Vec<ChangeSet>,
    },
    /// The buffer has unsaved changes and keeps them, marked
    /// [`Disk::Changed`]: its owner asks the user to overwrite, reload or
    /// cancel, now or at the next save.
    Changed {
        /// The buffer.
        id: BufferId,
    },
    /// The file is gone, and the buffer is marked [`Disk::Deleted`].
    Deleted {
        /// The buffer.
        id: BufferId,
    },
    /// The buffer was edited while the check ran, and has no unsaved
    /// changes now: nothing changed, so check it again.
    Outdated {
        /// The buffer.
        id: BufferId,
    },
    /// The file could not be read: the load's error. The buffer is as it
    /// was.
    Failed {
        /// The buffer.
        id: BufferId,
        /// Why.
        error: WorkspaceError,
    },
    /// The buffer was closed, or checked again since: the result is
    /// dropped.
    Stale,
}

/// Whether a failed save may have left the file holding neither text
/// whole, or the new one without knowing it survives a crash.
fn leaves_file_unknown(error: &WorkspaceError) -> bool {
    matches!(
        error,
        WorkspaceError::Save {
            source: TextError::Io {
                step: FileStep::WriteInPlace
                    | FileStep::SetLength
                    | FileStep::SyncInPlace
                    | FileStep::SyncDirectory,
                ..
            },
            ..
        }
    )
}

/// A load for a worker to run ([`Buffers::open`], [`Buffers::open_in`]).
#[derive(Clone, Debug)]
pub struct LoadJob {
    path: PathBuf,
    /// The folder the file is loaded beneath, for [`Buffers::open_in`].
    folder: Option<Folder>,
}

impl LoadJob {
    /// The path asked for, as given.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Canonicalizes the path, then opens the file and loads it
    /// ([`cargobay_text::file::load_opened`]). It blocks on the file
    /// system, so run it on a worker, never on the main thread.
    ///
    /// - **A folder's file** ([`Buffers::open_in`]) must be inside the
    ///   folder, by its canonical path. It is opened with
    ///   `platform::file::open_beneath` from the root the folder holds
    ///   open (M4.18), one folder at a time, refusing a symbolic link at
    ///   every name, never waiting on a pipe, and reading only a regular
    ///   file. So a link, or a pipe, that another program puts at a name
    ///   between the canonicalizing and the open is refused, and nothing
    ///   from outside the folder is read (M4.19, ADR-0090).
    /// - **Any other file** ([`Buffers::open`]) is opened from its
    ///   canonical path's parent folder, held open with
    ///   `platform::file::Root::open`, which opens that path one name at a
    ///   time and refuses a link at any of them, then by its own name with
    ///   `open_beneath`. A link in the path given is followed when it is
    ///   canonicalized, as for a file the user names; one put at a name of
    ///   the canonical path since is refused, so the buffer named after
    ///   that path holds that file's text (ADR-0094).
    ///
    /// On a system where `platform` cannot open a file that way yet (every
    /// system but Linux, until M11.8 and M12.2), the file loads by its
    /// canonical path ([`cargobay_text::file::load`]), a folder's file
    /// still only when that path is inside the folder: a link or a pipe
    /// put at the path meanwhile is then followed or waited on.
    pub fn run(self) -> LoadDone {
        let result = path::canonicalize(&self.path)
            .map_err(WorkspaceError::Path)
            .and_then(|canonical| {
                let loaded = match &self.folder {
                    Some(folder) => load_beneath(folder, &canonical),
                    None => load_regular(&canonical),
                };
                loaded.map(|loaded| (canonical, loaded))
            });
        LoadDone {
            requested: self.path,
            result,
            folder: self.folder,
        }
    }
}

/// Loads `canonical`, a canonical path, as a file of `folder`: from the
/// root it holds open, or by the path where it holds none.
fn load_beneath(folder: &Folder, canonical: &Path) -> Result<Loaded, WorkspaceError> {
    let Some(relative) = folder.relative(canonical) else {
        return Err(WorkspaceError::NotInFolder {
            path: canonical.to_path_buf(),
            folder: folder.root().to_path_buf(),
        });
    };
    if relative.as_os_str().is_empty() {
        // The root itself, a folder.
        return Err(not_regular(canonical));
    }
    match folder.held() {
        Some(root) => load_from(root, relative, canonical),
        None => text_file::load(canonical).map_err(|source| load_error(canonical, source)),
    }
}

/// Loads `canonical`, a canonical path of a file of no folder: from its
/// parent folder, held open one name at a time, refusing a link at every
/// name (ADR-0094); by the path where `platform` cannot hold a folder.
fn load_regular(canonical: &Path) -> Result<Loaded, WorkspaceError> {
    let (Some(parent), Some(name)) = (canonical.parent(), canonical.file_name()) else {
        // The root of the file system, a folder.
        return Err(not_regular(canonical));
    };
    match platform_file::Root::open(parent) {
        Ok(root) => load_from(&root, Path::new(name), canonical),
        Err(cargobay_platform::Error::Unsupported { .. }) => {
            text_file::load(canonical).map_err(|source| load_error(canonical, source))
        }
        Err(error) => Err(refused(canonical, error)),
    }
}

/// Opens `relative` beneath `root` and loads it, `canonical` naming it in
/// errors.
fn load_from(
    root: &platform_file::Root,
    relative: &Path,
    canonical: &Path,
) -> Result<Loaded, WorkspaceError> {
    match platform_file::open_beneath(root, relative) {
        Ok(file) => text_file::load_opened(file).map_err(|source| load_error(canonical, source)),
        Err(error) => Err(refused(canonical, error)),
    }
}

/// What a refused open of `canonical` means for its load (ADR-0094).
fn refused(canonical: &Path, error: cargobay_platform::Error) -> WorkspaceError {
    match error {
        cargobay_platform::Error::NotRegularFile { .. } => not_regular(canonical),
        cargobay_platform::Error::NotAFolder { path }
        | cargobay_platform::Error::NotBeneath { path } => WorkspaceError::NotBrowsable { path },
        cargobay_platform::Error::Io { source, .. } => open_error(canonical, source),
        other => open_error(canonical, std::io::Error::other(other)),
    }
}

/// A load of `canonical` refused as not a regular file: a folder keeps
/// `text`'s error, as [`cargobay_text::file::load`] gives it; anything
/// else, a special file or a link where none is followed, is
/// [`WorkspaceError::NotRegularFile`]. Whether it is a folder only words
/// the error, looked up without following a link: `lstat` opens nothing,
/// so it never waits on a pipe.
fn not_regular(canonical: &Path) -> WorkspaceError {
    if std::fs::symlink_metadata(canonical).is_ok_and(|found| found.is_dir()) {
        load_error(canonical, TextError::NotRegularFile { directory: true })
    } else {
        WorkspaceError::NotRegularFile {
            path: canonical.to_path_buf(),
        }
    }
}

/// [`WorkspaceError::Load`] of `canonical`.
fn load_error(canonical: &Path, source: TextError) -> WorkspaceError {
    WorkspaceError::Load {
        path: canonical.to_path_buf(),
        source,
    }
}

/// A load whose open failed otherwise, at [`FileStep::Open`].
fn open_error(canonical: &Path, error: std::io::Error) -> WorkspaceError {
    load_error(
        canonical,
        TextError::Io {
            step: FileStep::Open,
            error,
        },
    )
}

/// What a [`LoadJob`] did, for [`Buffers::finish_load`].
///
/// `Debug` shows the loaded file's sizes, never its text.
#[derive(Debug)]
pub struct LoadDone {
    requested: PathBuf,
    result: Result<(PathBuf, Loaded), WorkspaceError>,
    /// The folder of a folder's load, which its buffer keeps.
    folder: Option<Folder>,
}

impl LoadDone {
    /// The path the load was asked for, as given.
    pub fn requested(&self) -> &Path {
        &self.requested
    }

    /// The file's canonical path, if it could be found.
    pub fn canonical(&self) -> Option<&Path> {
        self.result.as_ref().ok().map(|(path, _)| path.as_path())
    }
}

/// A save for a worker to run ([`Buffers::save`]): a snapshot of the text,
/// shared with the buffer's rope, and where and how to write it.
///
/// `Debug` shows the text's length, never the text.
pub struct SaveJob {
    id: BufferId,
    ticket: u64,
    version: Version,
    path: PathBuf,
    text: Rope,
    format: Format,
    mode: SaveMode,
    /// The question `mode` answers, taken from the buffer: `None` in
    /// [`SaveMode::Check`].
    answered: Option<SaveQuestion>,
    /// The buffer's folder, beneath whose root the save writes (M4.20).
    folder: Option<Folder>,
}

impl SaveJob {
    /// The buffer saved.
    pub fn id(&self) -> BufferId {
        self.id
    }

    /// The buffer's version whose text is saved.
    pub fn version(&self) -> Version {
        self.version
    }

    /// The file saved, by the canonical path it was opened under.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// How the save writes the file: [`SaveMode::Check`] for an answer that
    /// was not to the buffer's question ([`Buffers::save`]).
    pub fn mode(&self) -> SaveMode {
        self.mode
    }

    /// Writes the text, as the [module documentation](self#saving) says:
    /// beneath its folder's root for a folder's file, where `platform`
    /// holds the root open
    /// ([below](self#a-folders-file-saves-beneath-its-root), M4.20), and
    /// by its path otherwise. It blocks on the file system, so run it on a
    /// worker, never on the main thread.
    pub fn run(self) -> SaveDone {
        self.run_with(
            |path| Look::of(platform_file::metadata(path)),
            |file| Look::of(platform_file::metadata_of(file)),
        )
    }

    /// [`SaveJob::run`], reading the metadata a check compares with
    /// `at_path` for a path and `of_file` for an open file, which a test
    /// replaces to make a file's owner, group or identity differ. A save
    /// beneath a folder's root looks at the file it replaces through its
    /// [`Place`], never by path, and at the temporary file and the file it
    /// writes in place with `of_file`.
    fn run_with(
        self,
        at_path: impl Fn(&Path) -> Look,
        of_file: impl Fn(&File) -> Look,
    ) -> SaveDone {
        let outcome = match self.place() {
            Some(Ok(place)) => self.save_in(place, &of_file),
            Some(Err(error)) => Outcome::Failed(error),
            None => match (self.mode, &self.answered) {
                (SaveMode::InPlace(_), Some(question)) => {
                    self.in_place(question, &at_path, &of_file)
                }
                (SaveMode::NewFile(_), Some(question)) => self.check(Some(question), &at_path),
                _ => self.check(None, &at_path),
            },
        };
        SaveDone {
            id: self.id,
            ticket: self.ticket,
            version: self.version,
            outcome,
        }
    }

    /// The answer "write in place" to `question`: writes over the file the
    /// path reaches if it is the file asked about, else saves as a checked
    /// save.
    fn in_place(
        &self,
        question: &SaveQuestion,
        at_path: &impl Fn(&Path) -> Look,
        of_file: &impl Fn(&File) -> Look,
    ) -> Outcome {
        let written = text_file::write_in_place_if(&self.path, &self.text, self.format, |file| {
            question.is_file(of_file(file))
        });
        match written {
            Ok(InPlace::Written) => Outcome::Saved,
            // Another file than the one asked about: the answer is not for
            // it (ADR-0070).
            Ok(InPlace::Refused) => self.check(None, at_path),
            // No file there now: a checked save makes it anew.
            Err(TextError::Io {
                step: FileStep::Metadata,
                error,
            }) if error.kind() == ErrorKind::NotFound => self.check(None, at_path),
            Err(source) => self.failed(source),
        }
    }

    /// A checked save: prepares the temporary file, then
    /// [`SaveJob::check_prepared`], with the question `answered`, if this
    /// is the answer "save as a new file" to it.
    fn check(&self, answered: Option<&SaveQuestion>, at_path: &impl Fn(&Path) -> Look) -> Outcome {
        match text_file::prepare(&self.path, &self.text, self.format) {
            Err(source) => self.failed(source),
            Ok(prepared) => self.check_prepared(prepared, answered, at_path),
        }
    }

    /// Reads the file `prepared` would replace and its temporary file, and
    /// commits when there is nothing to ask, or when the question is the
    /// one `answered`; otherwise drops the prepared save, which removes its
    /// file, and asks.
    fn check_prepared(
        &self,
        prepared: text_file::PreparedSave,
        answered: Option<&SaveQuestion>,
        at_path: &impl Fn(&Path) -> Look,
    ) -> Outcome {
        let file = at_path(prepared.target());
        let new = at_path(prepared.temp_path());
        match self.question(prepared.target(), prepared.replaces(), file, new, answered) {
            None => self.commit(prepared),
            Some(question) => Outcome::Asks(question),
        }
    }

    /// The question a save over `target` asks before its rename, from the
    /// looks at the file, `file`, and at the temporary file, `new`: `None`
    /// when it renames, because there is nothing to ask, or because the
    /// question is the one `answered`. `replaces` says whether the file
    /// was there when the save began; one that appeared since is asked
    /// about too, rather than renamed over.
    fn question(
        &self,
        target: &Path,
        replaces: bool,
        file: Look,
        new: Look,
        answered: Option<&SaveQuestion>,
    ) -> Option<SaveQuestion> {
        let appeared = !replaces && file.metadata().is_some();
        if !replaces && !appeared {
            return None;
        }
        let question = SaveQuestion::build(self.id, self.ticket, target, file, new, appeared)?;
        if answered.is_some_and(|asked| asked.is_answered_by(&question)) {
            return None;
        }
        Some(question)
    }

    /// Renames the prepared save over its target.
    fn commit(&self, prepared: text_file::PreparedSave) -> Outcome {
        match prepared.commit() {
            Ok(()) => Outcome::Saved,
            Err(source) => self.failed(source),
        }
    }

    /// The outcome of a save that failed with `source`.
    fn failed(&self, source: TextError) -> Outcome {
        Outcome::Failed(self.save_error(source))
    }

    /// [`WorkspaceError::Save`] of this save's file.
    fn save_error(&self, source: TextError) -> WorkspaceError {
        WorkspaceError::Save {
            path: self.path.clone(),
            source,
        }
    }

    /// The place of a folder's file beneath the root its folder holds open
    /// (M4.20): `None` for a file of no folder, or where the folder holds
    /// no root, whose save goes by its path.
    fn place(&self) -> Option<Result<Place, WorkspaceError>> {
        let folder = self.folder.as_ref()?;
        let root = folder.held()?;
        let Some(relative) = folder
            .relative(&self.path)
            .filter(|relative| !relative.as_os_str().is_empty())
        else {
            // Not reached: the buffer loaded the file inside the folder.
            return Some(Err(WorkspaceError::NotInFolder {
                path: self.path.clone(),
                folder: folder.root().to_path_buf(),
            }));
        };
        Some(Place::open(root, relative).map_err(|error| self.refused(error, FileStep::Metadata)))
    }

    /// A save of a folder's file beneath its root, through `place`, in
    /// this job's mode: as [`SaveJob::run_with`] saves by path, step for
    /// step.
    fn save_in(&self, place: Place, of_file: &impl Fn(&File) -> Look) -> Outcome {
        match (self.mode, &self.answered) {
            (SaveMode::InPlace(_), Some(question)) => self.in_place_in(place, question, of_file),
            (SaveMode::NewFile(_), Some(question)) => self.check_in(place, Some(question), of_file),
            _ => self.check_in(place, None, of_file),
        }
    }

    /// The answer "write in place" to `question`, beneath the root: writes
    /// over the file at `place` if it is the file asked about, else saves
    /// as a checked save, as [`SaveJob::in_place`] does by path.
    fn in_place_in(
        &self,
        place: Place,
        question: &SaveQuestion,
        of_file: &impl Fn(&File) -> Look,
    ) -> Outcome {
        let file = match place.open_to_write() {
            Ok(file) => file,
            // No file there now: a checked save makes it anew.
            Err(cargobay_platform::Error::Io { source, .. })
                if source.kind() == ErrorKind::NotFound =>
            {
                return self.check_in(place, None, of_file);
            }
            Err(error) => return Outcome::Failed(self.unwritable(error)),
        };
        // Another file than the one asked about: the answer is not for it
        // (ADR-0070).
        if !question.is_file(of_file(&file)) {
            drop(file);
            return self.check_in(place, None, of_file);
        }
        match write_over(file, &self.text, self.format) {
            Ok(()) => Outcome::Saved,
            Err(source) => self.failed(source),
        }
    }

    /// A checked save beneath the root: prepares the temporary file beside
    /// the file at `place`, looks at both, and commits or asks, as
    /// [`SaveJob::check`] does by path.
    fn check_in(
        &self,
        place: Place,
        answered: Option<&SaveQuestion>,
        of_file: &impl Fn(&File) -> Look,
    ) -> Outcome {
        match self.prepare_in(place) {
            Ok(prepared) => self.decide_in(prepared, answered, of_file),
            Err(error) => Outcome::Failed(error),
        }
    }

    /// Looks again at the file `prepared` would replace, and at its
    /// temporary file, and commits when there is nothing to ask, or when
    /// the question is the one `answered`; otherwise drops `prepared`,
    /// which removes the temporary file, and asks. Something not a regular
    /// file now at the file's name, which appeared since the first look,
    /// is refused as that look refuses it, never renamed over or asked
    /// about (M4.20's security review).
    fn decide_in(
        &self,
        prepared: PreparedIn,
        answered: Option<&SaveQuestion>,
        of_file: &impl Fn(&File) -> Look,
    ) -> Outcome {
        let file = match prepared.place.look() {
            Err(error @ cargobay_platform::Error::NotRegularFile { .. }) => {
                return Outcome::Failed(self.refused(error, FileStep::Metadata));
            }
            found => Look::of_place(found),
        };
        let new = of_file(&prepared.temp);
        match self.question(&self.path, prepared.replaces(), file, new, answered) {
            None => match prepared.commit() {
                Ok(()) => Outcome::Saved,
                Err(source) => self.failed(source),
            },
            Some(question) => Outcome::Asks(question),
        }
    }

    /// [`cargobay_text::file::prepare`] beneath the root: looks at the
    /// file at `place`, which must be a regular file the user may write if
    /// it is there, and writes the text to a new temporary file beside it,
    /// synced, private if it is to replace the file.
    fn prepare_in(&self, place: Place) -> Result<PreparedIn, WorkspaceError> {
        let permissions = match place
            .look()
            .map_err(|error| self.refused(error, FileStep::Metadata))?
        {
            Some(file) => {
                // The user must be able to write the file, as for a save by
                // path, even if they may write its folder.
                drop(
                    place
                        .open_to_write()
                        .map_err(|error| self.unwritable(error))?,
                );
                Some(file.permissions & !SETUID_SETGID)
            }
            None => None,
        };
        let new = if permissions.is_some() {
            NewFile::Private
        } else {
            NewFile::Usual
        };
        let (temp, temp_name) =
            create_temp(&place, new).map_err(|source| self.save_error(source))?;
        let mut prepared = PreparedIn {
            temp,
            temp_name,
            place,
            permissions,
            armed: true,
        };
        prepared
            .write(&self.text, self.format)
            .map_err(|source| self.save_error(source))?;
        Ok(prepared)
    }

    /// What a refusal from `platform` at `step` means for the save, as a
    /// load's refusal does (ADR-0094, ADR-0095): something that is not a
    /// regular file at the file's name, or a link or a file where a folder
    /// on the way was, is refused as such; anything else failed at `step`.
    fn refused(&self, error: cargobay_platform::Error, step: FileStep) -> WorkspaceError {
        match error {
            cargobay_platform::Error::NotRegularFile { .. } => not_regular_save(&self.path),
            cargobay_platform::Error::NotAFolder { path }
            | cargobay_platform::Error::NotBeneath { path } => {
                WorkspaceError::NotBrowsable { path }
            }
            other => self.save_error(TextError::Io {
                step,
                error: io_error(other),
            }),
        }
    }

    /// A refused open of the file to write: [`TextError::NotWritable`]
    /// when the user may not write it, as [`cargobay_text::file::save`]
    /// says, else as [`SaveJob::refused`] at [`FileStep::CheckWritable`].
    fn unwritable(&self, error: cargobay_platform::Error) -> WorkspaceError {
        match error {
            cargobay_platform::Error::Io { source, .. }
                if matches!(
                    source.kind(),
                    ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                self.save_error(TextError::NotWritable { error: source })
            }
            other => self.refused(other, FileStep::CheckWritable),
        }
    }
}

/// The permission bits a save never carries over to its new file: setuid
/// and setgid, which the new file, made by the saver, must not get with the
/// saver as its owner, as a write in place by another user clears them
/// (ADR-0025).
const SETUID_SETGID: u32 = 0o6000;

/// How many names a save beneath a root tries for its temporary file, as
/// [`cargobay_text::file::save`] tries.
const TEMP_ATTEMPTS: u32 = 16;

/// Bytes buffered for writing at a time, as [`cargobay_text::file`] does.
const BLOCK: usize = 64 * 1024;

/// Temporary files made by this process's saves beneath a root, for their
/// names.
static TEMPS: AtomicU32 = AtomicU32::new(0);

/// A fresh name for a temporary file, in [`cargobay_text::file`]'s shape:
/// [`TEMP_PREFIX`], the process id, a count and the time, in hex, so a
/// later cleanup finds both kinds by the prefix.
fn temp_name() -> String {
    // Unique, not ordered: no other memory depends on it.
    let count = TEMPS.fetch_add(1, Ordering::Relaxed);
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos() ^ since.as_secs() as u32);
    format!(
        "{TEMP_PREFIX}{:08x}-{count:08x}-{time:08x}.tmp",
        std::process::id()
    )
}

/// Makes a temporary file beside the file at `place`, with the permission
/// bits `new` says, trying [`TEMP_ATTEMPTS`] names: never one where
/// anything is.
fn create_temp(place: &Place, new: NewFile) -> Result<(File, OsString), TextError> {
    let mut last = io::Error::from(ErrorKind::AlreadyExists);
    for _ in 0..TEMP_ATTEMPTS {
        let name = OsString::from(temp_name());
        match place.create_beside(&name, new) {
            Ok(file) => return Ok((file, name)),
            Err(cargobay_platform::Error::Io { source, .. })
                if source.kind() == ErrorKind::AlreadyExists =>
            {
                last = source;
            }
            Err(error) => {
                return Err(TextError::Io {
                    step: FileStep::CreateTemp,
                    error: io_error(error),
                });
            }
        }
    }
    Err(TextError::Io {
        step: FileStep::CreateTemp,
        error: last,
    })
}

/// Writes `text` in `format` over `file`, opened to write at its start,
/// cuts it to the text's length and syncs it, as
/// [`cargobay_text::file::write_in_place`] does.
fn write_over(file: File, text: &Rope, format: Format) -> Result<(), TextError> {
    let step = |step| move |error| TextError::Io { step, error };
    let mut out = BufWriter::with_capacity(BLOCK, file);
    encode(text, format, &mut out).map_err(step(FileStep::WriteInPlace))?;
    let mut file = out
        .into_inner()
        .map_err(|error| step(FileStep::WriteInPlace)(error.into_error()))?;
    // Opened at its start without appending, so the position is the bytes
    // written.
    let len = file.stream_position().map_err(step(FileStep::SetLength))?;
    file.set_len(len).map_err(step(FileStep::SetLength))?;
    file.sync_all().map_err(step(FileStep::SyncInPlace))
}

/// The operating system's error inside `error`, or `error` itself as one.
fn io_error(error: cargobay_platform::Error) -> io::Error {
    match error {
        cargobay_platform::Error::Io { source, .. } => source,
        other => io::Error::other(other),
    }
}

/// A save refused because something that is not a regular file is at the
/// file's name, worded as [`not_regular`] words a load's.
fn not_regular_save(canonical: &Path) -> WorkspaceError {
    if std::fs::symlink_metadata(canonical).is_ok_and(|found| found.is_dir()) {
        WorkspaceError::Save {
            path: canonical.to_path_buf(),
            source: TextError::NotRegularFile { directory: true },
        }
    } else {
        WorkspaceError::NotRegularFile {
            path: canonical.to_path_buf(),
        }
    }
}

/// A save beneath a folder's root, written but not yet renamed: the
/// temporary file beside the file holds the text, synced, still private
/// (M4.20), as [`cargobay_text::PreparedSave`] does by path. Dropping it
/// before [`PreparedIn::commit`] removes the temporary file, and the file
/// stays as it was.
struct PreparedIn {
    /// The temporary file. It stays open through the rename, which Linux,
    /// the one system with a [`Place`] until M11.8 and M12.2, allows.
    temp: File,
    /// Its name, beside the file.
    temp_name: OsString,
    /// The file's place, whose folder holds both.
    place: Place,
    /// The permission bits the temporary file gets at the commit: the
    /// file's, less setuid and setgid, or `None` when there was no file,
    /// and the temporary file keeps a new file's.
    permissions: Option<u32>,
    /// Whether dropping it removes the temporary file.
    armed: bool,
}

impl PreparedIn {
    /// Whether the file was there when the save began, so that the rename
    /// replaces it.
    fn replaces(&self) -> bool {
        self.permissions.is_some()
    }

    /// Writes `text` in `format` to the temporary file through a buffer,
    /// and syncs it.
    fn write(&mut self, text: &Rope, format: Format) -> Result<(), TextError> {
        let written = {
            let mut out = BufWriter::with_capacity(BLOCK, &mut self.temp);
            encode(text, format, &mut out).and_then(|()| out.flush())
        };
        written.map_err(|error| TextError::Io {
            step: FileStep::Write,
            error,
        })?;
        self.temp.sync_all().map_err(|error| TextError::Io {
            step: FileStep::Sync,
            error,
        })
    }

    /// Gives the temporary file the file's permission bits and syncs it
    /// again, renames it over the file's name, and syncs the folder, as
    /// [`cargobay_text::PreparedSave::commit`] does.
    fn commit(mut self) -> Result<(), TextError> {
        if let Some(permissions) = self.permissions {
            platform_file::set_permissions(&self.temp, permissions).map_err(|error| {
                TextError::Io {
                    step: FileStep::SetPermissions,
                    error: io_error(error),
                }
            })?;
            self.temp.sync_all().map_err(|error| TextError::Io {
                step: FileStep::Sync,
                error,
            })?;
        }
        self.place
            .replace_with(&self.temp_name)
            .map_err(|error| TextError::Io {
                step: FileStep::Rename,
                error: io_error(error),
            })?;
        self.armed = false;
        self.place.sync_folder().map_err(|error| TextError::Io {
            step: FileStep::SyncDirectory,
            error: io_error(error),
        })
    }
}

impl Drop for PreparedIn {
    fn drop(&mut self) {
        if self.armed {
            // Best effort: a leftover temporary file only takes space, and
            // its name starts with `TEMP_PREFIX` for a later cleanup.
            let _ = self.place.remove_beside(&self.temp_name);
        }
    }
}

impl fmt::Debug for SaveJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SaveJob")
            .field("id", &self.id)
            .field("version", &self.version)
            .field("path", &self.path)
            .field("len", &self.text.len())
            .field("format", &self.format)
            .field("mode", &self.mode)
            .finish()
    }
}

/// What a [`SaveJob`] did, for [`Buffers::finish_save`].
#[derive(Debug)]
pub struct SaveDone {
    id: BufferId,
    ticket: u64,
    version: Version,
    outcome: Outcome,
}

impl SaveDone {
    /// The buffer saved.
    pub fn id(&self) -> BufferId {
        self.id
    }
}

/// What a save did, inside a [`SaveDone`].
#[derive(Debug)]
enum Outcome {
    Saved,
    Asks(SaveQuestion),
    Failed(WorkspaceError),
}

/// What [`Buffers::finish_save`] found a save did.
#[derive(Debug)]
#[non_exhaustive]
pub enum SaveReport {
    /// The file holds the text of `version`, and the buffer marks it saved.
    /// The buffer may have been edited since: then it is still modified.
    Saved {
        /// The buffer.
        id: BufferId,
        /// The version whose text was saved.
        version: Version,
    },
    /// Nothing was written: the rename would have split a hard link or
    /// given the file another owner or group, or could not tell. The user
    /// answers by saving with [`SaveQuestion::write_in_place`] or
    /// [`SaveQuestion::save_as_new_file`], or cancels by doing nothing.
    Asks {
        /// The buffer.
        id: BufferId,
        /// What the save found.
        question: SaveQuestion,
    },
    /// The save failed ([`WorkspaceError::Save`] says at which step and
    /// what the file holds).
    Failed {
        /// The buffer.
        id: BufferId,
        /// What failed.
        error: WorkspaceError,
    },
    /// The buffer was closed, or this is not the save it waits for: the
    /// result was dropped.
    Stale,
}

/// Why a save stopped to ask before its rename (ADR-0068, ADR-0069): what
/// it read of the file it would replace and of the new file it wrote.
///
/// Only a save makes one, for its buffer. Its two answers are
/// [`SaveQuestion::write_in_place`] and [`SaveQuestion::save_as_new_file`],
/// each for this question alone (the [module
/// documentation](self#an-answer-is-for-the-question-it-answers),
/// ADR-0070).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveQuestion {
    buffer: BufferId,
    ticket: u64,
    target: PathBuf,
    file: Option<FileId>,
    links: Option<u64>,
    owner: Option<Owner>,
    new_owner: Option<Owner>,
    appeared: bool,
    /// Whether a look failed, for another reason than that `platform`
    /// reads no metadata on this system.
    failed: bool,
}

impl SaveQuestion {
    /// The question that the save `ticket` of `buffer` asks before a
    /// rename over `target`, whose metadata `file` found, of a new file
    /// whose metadata `new` found, or `None` when the rename changes neither
    /// the links nor the owner or group, as far as can be known; always a
    /// question when a file `appeared`.
    fn build(
        buffer: BufferId,
        ticket: u64,
        target: &Path,
        file: Look,
        new: Look,
        appeared: bool,
    ) -> Option<Self> {
        let failed = file == Look::Failed || new == Look::Failed;
        let (file, new) = (file.metadata(), new.metadata());
        let question = Self {
            buffer,
            ticket,
            target: target.to_path_buf(),
            file: file.map(|file| file.id),
            links: file.map(|file| file.links),
            owner: file.map(|file| file.owner),
            new_owner: new.map(|new| new.owner),
            appeared,
            failed,
        };
        let asks = appeared
            || question.splits_link()
            || question.changes_user() != Some(false)
            || question.changes_group() != Some(false);
        asks.then_some(question)
    }

    /// The file the save would replace: the end of its symbolic links.
    pub fn target(&self) -> &Path {
        &self.target
    }

    /// The identity of the file asked about, if it could be read: the one
    /// at [`SaveQuestion::target`] as the save looked, or the one that
    /// appeared there ([`SaveQuestion::appeared`]).
    pub fn file(&self) -> Option<FileId> {
        self.file
    }

    /// The buffer whose save asked.
    pub fn buffer(&self) -> BufferId {
        self.buffer
    }

    /// The answer "write in place", for the next [`Buffers::save`] of
    /// [`SaveQuestion::buffer`]: writes over the file asked about, keeping
    /// its identity, or saves as [`SaveMode::Check`] would if the path
    /// reaches another file by then.
    pub fn write_in_place(&self) -> SaveMode {
        SaveMode::InPlace(self.answer())
    }

    /// The answer "save as a new file", for the next [`Buffers::save`] of
    /// [`SaveQuestion::buffer`]: the atomic save, if this question is still
    /// the one to ask, or there is none; otherwise it asks the new one.
    pub fn save_as_new_file(&self) -> SaveMode {
        SaveMode::NewFile(self.answer())
    }

    /// What this question's answers answer.
    fn answer(&self) -> Answer {
        Answer {
            buffer: self.buffer,
            ticket: self.ticket,
        }
    }

    /// Whether `now`, a look at the file a write in place opened, found the
    /// file asked about: the same identity, or, where `platform` reads no
    /// metadata, nothing known either time. A look that failed never
    /// counts.
    fn is_file(&self, now: Look) -> bool {
        match (self.file, now) {
            (Some(asked), Look::Read(found)) => found.id == asked,
            (None, Look::Unsupported) => !self.failed,
            _ => false,
        }
    }

    /// Whether `now`, the question a save asks again after its answer
    /// prepared the temporary file, is this one, so that the answer is for
    /// what the user was shown: the same target, identity, names, owner,
    /// new owner and appearance, and no look that failed either time.
    fn is_answered_by(&self, now: &SaveQuestion) -> bool {
        !self.failed
            && !now.failed
            && self.target == now.target
            && self.file == now.file
            && self.links == now.links
            && self.owner == now.owner
            && self.new_owner == now.new_owner
            && self.appeared == now.appeared
    }

    /// How many names (hard links) the file has, if that could be read.
    pub fn links(&self) -> Option<u64> {
        self.links
    }

    /// The file's owner and group, if they could be read.
    pub fn owner(&self) -> Option<Owner> {
        self.owner
    }

    /// The owner and group the file system gave the new file, which a
    /// save as a new file gives the file, if they could be read.
    pub fn new_owner(&self) -> Option<Owner> {
        self.new_owner
    }

    /// Whether a file appeared at the path while the save was writing, when
    /// there was none as it began (it was deleted since it was opened, or
    /// is new): a save as a new file, or a write in place, would replace
    /// it.
    pub fn appeared(&self) -> bool {
        self.appeared
    }

    /// Whether the file has more than one name, so that a save as a new
    /// file leaves the other names holding the old text.
    pub fn splits_link(&self) -> bool {
        self.links.is_some_and(|links| links > 1)
    }

    /// Whether a save as a new file gives the file another owner: `None`
    /// when that is not known, because an owner could not be read or is
    /// [`OVERFLOW_ID`].
    pub fn changes_user(&self) -> Option<bool> {
        compare(self.owner?.user, self.new_owner?.user)
    }

    /// Whether a save as a new file gives the file another group: `None`
    /// when that is not known, as for [`SaveQuestion::changes_user`].
    pub fn changes_group(&self) -> Option<bool> {
        compare(self.owner?.group, self.new_owner?.group)
    }
}

/// Whether two ids differ, or `None` when either stands for an unknown
/// one.
fn compare(old: u32, new: u32) -> Option<bool> {
    (old != OVERFLOW_ID && new != OVERFLOW_ID).then_some(old != new)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The identity a test's fake metadata gives every file.
    const ID: FileId = FileId {
        device: 1,
        inode: 1,
        born: None,
    };

    /// A look that read a file of `links` names, owned by `user` and
    /// `group`, of identity [`ID`].
    fn read(links: u64, user: u32, group: u32) -> Look {
        Look::Read(Metadata {
            links,
            owner: Owner { user, group },
            permissions: 0o644,
            id: ID,
        })
    }

    /// [`read`] with another identity.
    fn read_id(id: FileId, links: u64) -> Look {
        match read(links, 1000, 100) {
            Look::Read(found) => Look::Read(Metadata { id, ..found }),
            other => other,
        }
    }

    /// The question of buffer 1's save 1 about `/w/a.txt`.
    fn question(file: Look, new: Look) -> Option<SaveQuestion> {
        SaveQuestion::build(BufferId(1), 1, Path::new("/w/a.txt"), file, new, false)
    }

    #[test]
    fn a_question_is_asked_only_when_something_changes_or_is_unknown() {
        assert_eq!(question(read(1, 1000, 100), read(1, 1000, 100)), None);
        let cases = [
            // Another name.
            (read(2, 1000, 100), read(1, 1000, 100)),
            // Another owner, as when root saves a user's file.
            (read(1, 1000, 100), read(1, 0, 0)),
            // Another group alone.
            (read(1, 1000, 100), read(1, 1000, 101)),
            // Either side unread, or unreadable here.
            (Look::Failed, read(1, 1000, 100)),
            (read(1, 1000, 100), Look::Failed),
            (Look::Unsupported, Look::Unsupported),
            // The overflow id on either side.
            (read(1, OVERFLOW_ID, 100), read(1, OVERFLOW_ID, 100)),
            (read(1, 1000, OVERFLOW_ID), read(1, 1000, 100)),
        ];
        for (file, new) in cases {
            assert!(question(file, new).is_some(), "{file:?} {new:?}");
        }
        let asked = question(read(3, 1000, 100), read(1, 0, 100)).expect("a question");
        assert!(asked.splits_link());
        assert_eq!(asked.links(), Some(3));
        assert_eq!(asked.changes_user(), Some(true));
        assert_eq!(asked.changes_group(), Some(false));
        assert_eq!(asked.target(), Path::new("/w/a.txt"));
        assert_eq!(asked.file(), Some(ID));
        assert_eq!(asked.buffer(), BufferId(1));
        let unknown = question(Look::Failed, read(1, 0, 0)).expect("a question");
        assert!(!unknown.splits_link());
        assert_eq!(unknown.changes_user(), None);
        assert_eq!(unknown.changes_group(), None);
        assert_eq!(unknown.file(), None);
    }

    /// ADR-0070: an answer names its question; a write in place's check
    /// accepts the file asked about only, and a look that failed never.
    #[test]
    fn an_answer_names_its_question_and_its_file() {
        let asked = question(read(2, 1000, 100), read(1, 1000, 100)).expect("a question");
        let answer = Answer {
            buffer: BufferId(1),
            ticket: 1,
        };
        assert_eq!(asked.write_in_place(), SaveMode::InPlace(answer));
        assert_eq!(asked.save_as_new_file(), SaveMode::NewFile(answer));
        assert_eq!(answer.buffer(), BufferId(1));

        assert!(asked.is_file(read(1, 0, 0)), "the identity alone counts");
        assert!(!asked.is_file(read_id(FileId { inode: 2, ..ID }, 2)));
        assert!(!asked.is_file(read_id(FileId { device: 2, ..ID }, 2)));
        let born = Some(std::time::UNIX_EPOCH);
        assert!(!asked.is_file(read_id(FileId { born, ..ID }, 2)));
        assert!(!asked.is_file(Look::Failed), "known, then failed");
        assert!(!asked.is_file(Look::Unsupported));

        let blind = question(Look::Unsupported, Look::Unsupported).expect("a question");
        assert!(
            blind.is_file(Look::Unsupported),
            "nothing known either time"
        );
        assert!(!blind.is_file(read(2, 1000, 100)));
        let failed = question(Look::Failed, read(1, 1000, 100)).expect("a question");
        assert!(
            !failed.is_file(Look::Unsupported),
            "a failed look never counts"
        );
        assert!(!failed.is_file(Look::Failed));
        assert!(!failed.is_file(read(2, 1000, 100)));
        // A write in place needs only the file's own identity: a failed look
        // at the temporary file does not stop it, but stops "save as a new
        // file" (`a_question_answers_only_the_same_question`).
        let temp_failed = question(read(2, 1000, 100), Look::Failed).expect("a question");
        assert!(temp_failed.is_file(read(2, 1000, 100)));
        assert!(!temp_failed.is_answered_by(&temp_failed.clone()));
    }

    /// M4.12's second review: tickets are unique in the process, so an
    /// answer that one `Buffers` made answers no question of another's,
    /// even for a buffer of the same id; it runs as a checked save there.
    #[test]
    fn an_answer_from_another_buffers_answers_nothing() {
        let scratch = Scratch::new("two-buffers");
        let a = scratch.0.join("a.txt");
        std::fs::write(&a, b"a").expect("write");
        let b = scratch.0.join("b.txt");
        std::fs::write(&b, b"b").expect("write");
        let (mut x, mut y) = (Buffers::new(), Buffers::new());
        let xa = edited(&mut x, &a);
        let yb = edited(&mut y, &b);
        assert_eq!(xa, yb, "each Buffers numbers its own buffers");
        let linked = |_: &Path| read(2, 1000, 100);
        let opened = |_: &File| read(2, 1000, 100);
        let unused = |_: &File| panic!("no file opened");
        let from_x = asks(save_with(&mut x, xa, SaveMode::Check, linked, unused));
        let in_y = asks(save_with(&mut y, yb, SaveMode::Check, linked, unused));
        assert_ne!(from_x.ticket, in_y.ticket);

        let job = y.save(yb, from_x.write_in_place()).expect("a save");
        assert_eq!(job.mode(), SaveMode::Check);
        asks(y.finish_save(job.run_with(linked, opened)));
        assert_eq!(std::fs::read(&b).expect("read"), b"b");
    }

    /// ADR-0070: "save as a new file" renames only when the question asked
    /// again is the one answered.
    #[test]
    fn a_question_answers_only_the_same_question() {
        let asked = question(read(2, 1000, 100), read(1, 1000, 100)).expect("a question");
        assert!(asked.is_answered_by(&asked.clone()));
        let changed = [
            question(read(3, 1000, 100), read(1, 1000, 100)),
            question(read(2, 1000, 101), read(1, 1000, 100)),
            question(read(2, 1000, 100), read(1, 1000, 101)),
            question(read_id(FileId { inode: 2, ..ID }, 2), read(1, 1000, 100)),
            question(read(2, 1000, 100), Look::Failed),
            SaveQuestion::build(
                BufferId(1),
                1,
                Path::new("/w/b.txt"),
                read(2, 1000, 100),
                read(1, 1000, 100),
                false,
            ),
            SaveQuestion::build(
                BufferId(1),
                1,
                Path::new("/w/a.txt"),
                read(2, 1000, 100),
                read(1, 1000, 100),
                true,
            ),
        ];
        for now in changed {
            let now = now.expect("a question");
            assert!(!asked.is_answered_by(&now), "{now:?}");
        }
        let blind = question(Look::Unsupported, Look::Unsupported).expect("a question");
        assert!(
            blind.is_answered_by(&blind.clone()),
            "nothing known either time"
        );
        let failed = question(Look::Failed, read(1, 1000, 100)).expect("a question");
        assert!(
            !failed.is_answered_by(&failed.clone()),
            "a failed look never counts"
        );
    }

    /// A buffer of `path` with `!` typed at its end, through its history.
    fn edited(buffers: &mut Buffers, path: &Path) -> BufferId {
        let id = buffers
            .finish_load(buffers.open(path).run())
            .expect("open")
            .id;
        let buffer = buffers.get_mut(id).expect("open");
        let (text, history) = buffer.edit().expect("editable");
        let selection = cargobay_text::Selection::caret(text.len());
        let transaction = cargobay_text::Transaction::change_each(text, &selection, |cursor| {
            Some((cursor.head..cursor.head, "!", cargobay_text::Place::End))
        })
        .expect("a transaction");
        history
            .commit(
                text,
                transaction,
                &selection,
                std::time::Instant::now(),
                cargobay_text::Group::New,
            )
            .expect("commit");
        id
    }

    /// Runs `buffers`' save of `id` in `mode` with looks `at_path` and
    /// `of_file`, and takes its result.
    fn save_with(
        buffers: &mut Buffers,
        id: BufferId,
        mode: SaveMode,
        at_path: impl Fn(&Path) -> Look,
        of_file: impl Fn(&File) -> Look,
    ) -> SaveReport {
        let job = buffers.save(id, mode).expect("a save");
        buffers.finish_save(job.run_with(at_path, of_file))
    }

    /// The question in `report`, which must ask.
    fn asks(report: SaveReport) -> SaveQuestion {
        match report {
            SaveReport::Asks { question, .. } => question,
            other => panic!("the save must ask: {other:?}"),
        }
    }

    /// ADR-0070, with fake looks: an answer whose file is another by the
    /// time it runs saves as a checked save, which asks again here; where
    /// no metadata can be read, both times, the answer does what it says;
    /// where a look failed, it asks again.
    #[test]
    fn an_answer_runs_only_on_the_file_asked_about() {
        let scratch = Scratch::new("asked");
        let path = scratch.0.join("linked.txt");
        std::fs::write(&path, b"old").expect("write");
        let mut buffers = Buffers::new();
        let id = edited(&mut buffers, &path);
        let first = |_: &Path| read(2, 1000, 100);
        let unused = |_: &File| panic!("no file opened");
        let question = asks(save_with(&mut buffers, id, SaveMode::Check, first, unused));
        assert_eq!(buffers.get(id).expect("open").asked(), Some(&question));

        // By the answer, the path reaches another file, with two names too.
        let other = FileId { inode: 9, ..ID };
        let replaced = |_: &Path| read_id(other, 2);
        let opened = |_: &File| read_id(other, 2);
        let again = asks(save_with(
            &mut buffers,
            id,
            question.write_in_place(),
            replaced,
            opened,
        ));
        assert_eq!(again.file(), Some(other), "about the file there now");
        assert_eq!(std::fs::read(&path).expect("read"), b"old");
        let again = asks(save_with(
            &mut buffers,
            id,
            again.save_as_new_file(),
            first,
            unused,
        ));
        assert_eq!(again.file(), Some(ID), "the question changed back");
        assert_eq!(std::fs::read(&path).expect("read"), b"old");
        assert_eq!(names(&scratch.0), ["linked.txt"]);

        // A look that failed when asked: never answered but by asking again.
        let failed = |_: &Path| Look::Failed;
        let question = asks(save_with(&mut buffers, id, SaveMode::Check, failed, unused));
        let opened_failed = |_: &File| Look::Failed;
        asks(save_with(
            &mut buffers,
            id,
            question.write_in_place(),
            failed,
            opened_failed,
        ));
        assert_eq!(std::fs::read(&path).expect("read"), b"old");

        // Nothing readable here, when asked and now: the answer acts.
        let blind = |_: &Path| Look::Unsupported;
        let question = asks(save_with(&mut buffers, id, SaveMode::Check, blind, unused));
        assert_eq!(question.file(), None);
        let opened_blind = |_: &File| Look::Unsupported;
        let report = save_with(
            &mut buffers,
            id,
            question.write_in_place(),
            blind,
            opened_blind,
        );
        assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
        assert_eq!(std::fs::read(&path).expect("read"), b"old!");
    }

    /// ADR-0070: an answer is taken once, by the buffer's next save; reused,
    /// or after another save, it runs as a checked save; given to another
    /// buffer, it is refused.
    #[test]
    fn an_answer_is_used_once_and_only_by_its_buffer() {
        let scratch = Scratch::new("once");
        let path = scratch.0.join("one.txt");
        std::fs::write(&path, b"one").expect("write");
        let other_path = scratch.0.join("two.txt");
        std::fs::write(&other_path, b"two").expect("write");
        let mut buffers = Buffers::new();
        let id = edited(&mut buffers, &path);
        let other = edited(&mut buffers, &other_path);
        let linked = |_: &Path| read(2, 1000, 100);
        let opened = |_: &File| read(2, 1000, 100);
        let unused = |_: &File| panic!("no file opened");
        let question = asks(save_with(&mut buffers, id, SaveMode::Check, linked, unused));

        // Another buffer's save refuses it, and leaves the question.
        let refused = buffers.save(other, question.write_in_place());
        assert!(
            matches!(
                refused,
                Err(WorkspaceError::AnswerToAnotherBuffer { asked, .. }) if asked == id
            ),
            "{refused:?}"
        );
        assert!(buffers.get(id).expect("open").asked().is_some());

        // Used once: it writes in place.
        let job = buffers.save(id, question.write_in_place()).expect("a save");
        assert_eq!(job.mode(), question.write_in_place());
        assert!(buffers.get(id).expect("open").asked().is_none(), "taken");
        let report = buffers.finish_save(job.run_with(linked, opened));
        assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
        assert_eq!(std::fs::read(&path).expect("read"), b"one!");

        // Used again: a checked save, which asks, as the file has two names.
        let job = buffers.save(id, question.write_in_place()).expect("a save");
        assert_eq!(job.mode(), SaveMode::Check);
        let second = asks(buffers.finish_save(job.run_with(linked, unused)));
        assert_ne!(second, question, "a question of its own");

        // A question that another save took is answered no more: the
        // answer runs as a checked save, which asks the newest question.
        let third = asks(save_with(&mut buffers, id, SaveMode::Check, linked, unused));
        let job = buffers.save(id, second.write_in_place()).expect("a save");
        assert_eq!(job.mode(), SaveMode::Check);
        let fourth = asks(buffers.finish_save(job.run_with(linked, unused)));
        assert_ne!(fourth, third);
        assert_eq!(std::fs::read(&path).expect("read"), b"one!");
        assert_eq!(std::fs::read(&other_path).expect("read"), b"two");
    }

    /// M4.11's security review: a file made at the path while a save of a
    /// new file was writing is asked about, not renamed over.
    #[test]
    fn a_file_that_appears_during_the_save_is_asked_about() {
        let scratch = Scratch::new("appeared");
        let path = scratch.0.join("gone.txt");
        std::fs::write(&path, b"first").expect("write");
        let mut buffers = Buffers::new();
        let id = buffers
            .finish_load(buffers.open(&path).run())
            .expect("open")
            .id;
        std::fs::remove_file(&path).expect("delete it");
        // The metadata reader stands for the moment after `prepare`: by
        // then another program made the file again.
        let appeared = |at: &Path| {
            if at == path {
                std::fs::write(&path, b"someone else's").expect("write");
            }
            read(1, 1000, 100)
        };
        let unused = |_: &File| panic!("no file opened");
        let question = asks(save_with(
            &mut buffers,
            id,
            SaveMode::Check,
            appeared,
            unused,
        ));
        assert!(question.appeared());
        assert_eq!(std::fs::read(&path).expect("read"), b"someone else's");
        assert_eq!(
            names(&scratch.0),
            ["gone.txt"],
            "the temporary file is gone"
        );
    }

    #[test]
    fn failures_that_may_change_the_file_forget_the_saved_revision() {
        let failed = |step| WorkspaceError::Save {
            path: PathBuf::from("/w/a.txt"),
            source: TextError::Io {
                step,
                error: std::io::ErrorKind::Other.into(),
            },
        };
        for step in [
            FileStep::WriteInPlace,
            FileStep::SetLength,
            FileStep::SyncInPlace,
            FileStep::SyncDirectory,
        ] {
            assert!(leaves_file_unknown(&failed(step)), "{step:?}");
        }
        for step in [FileStep::CreateTemp, FileStep::Write, FileStep::Rename] {
            assert!(!leaves_file_unknown(&failed(step)), "{step:?}");
        }
    }

    /// A scratch folder for one test, removed when the test passes. Unit
    /// tests have no `CARGO_TARGET_TMPDIR`, so it is in the system's
    /// temporary folder, made anew under a name no other run has: one that
    /// exists already, perhaps another user's, fails the test. It is held
    /// by its canonical path, the path a buffer opened in it has: the
    /// temporary folder can be reached through a link (`/var` on macOS) or
    /// by a short name (`RUNNER~1` on Windows).
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let since = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is after 1970");
            let dir = std::env::temp_dir().join(format!(
                "cargobay-buffers-{name}-{}-{}",
                std::process::id(),
                since.as_nanos()
            ));
            std::fs::create_dir(&dir).expect("make a fresh scratch folder");
            Scratch(path::canonicalize(&dir).expect("canonicalize the scratch folder"))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    /// The names in `dir`, sorted.
    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("list")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    /// ADR-0069, without `cfg(unix)` in this crate: the temporary file is
    /// made to read as another group than the file's, as in a folder with
    /// the setgid bit or on a file system mounted with `bsdgroups`, so the
    /// save asks; then each answer does what it says. That a real file's
    /// owner and group are read is `platform::file`'s test (M4.10).
    #[test]
    fn a_group_the_rename_would_change_stops_the_save_for_the_answer() {
        let scratch = Scratch::new("group");
        let path = scratch.0.join("shared.txt");
        std::fs::write(&path, b"old").expect("write");
        let mut buffers = Buffers::new();
        // An edit through the history, so that the text to save is new.
        let id = edited(&mut buffers, &path);
        assert!(buffers.get(id).expect("open").is_modified());

        let other_group = |at: &Path| {
            let group = if at == path { 100 } else { 101 };
            read(1, 1000, group)
        };
        let the_file = |_: &File| read(1, 1000, 100);
        let unused = |_: &File| panic!("no file opened");
        let question = asks(save_with(
            &mut buffers,
            id,
            SaveMode::Check,
            other_group,
            unused,
        ));
        assert_eq!(question.changes_group(), Some(true));
        assert_eq!(question.changes_user(), Some(false));
        assert!(!question.splits_link());
        assert_eq!(std::fs::read(&path).expect("read"), b"old");
        assert_eq!(
            names(&scratch.0),
            ["shared.txt"],
            "the temporary file is gone"
        );
        let buffer = buffers.get(id).expect("open");
        assert!(buffer.is_modified() && !buffer.is_saving());

        // Writing in place.
        let report = save_with(
            &mut buffers,
            id,
            question.write_in_place(),
            other_group,
            the_file,
        );
        assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
        assert_eq!(std::fs::read(&path).expect("read"), b"old!");
        assert!(!buffers.get(id).expect("open").is_modified());

        // Saving as a new file, asked again first: the same question, so
        // it renames.
        let question = asks(save_with(
            &mut buffers,
            id,
            SaveMode::Check,
            other_group,
            unused,
        ));
        let report = save_with(
            &mut buffers,
            id,
            question.save_as_new_file(),
            other_group,
            unused,
        );
        assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
        assert_eq!(std::fs::read(&path).expect("read"), b"old!");
        assert_eq!(names(&scratch.0), ["shared.txt"]);

        // M4.12's review: a group that changed since the question, so that
        // the rename would give the file another group than the user was
        // shown, asks again, writing nothing.
        let id = edited(&mut buffers, &path);
        let question = asks(save_with(
            &mut buffers,
            id,
            SaveMode::Check,
            other_group,
            unused,
        ));
        let yet_another = |at: &Path| {
            let group = if at == path { 100 } else { 102 };
            read(1, 1000, group)
        };
        let again = asks(save_with(
            &mut buffers,
            id,
            question.save_as_new_file(),
            yet_another,
            unused,
        ));
        assert_eq!(again.new_owner().map(|owner| owner.group), Some(102));
        assert_eq!(std::fs::read(&path).expect("read"), b"old!");
        assert_eq!(names(&scratch.0), ["shared.txt"]);
    }

    #[test]
    fn jobs_and_results_can_go_to_workers() {
        fn send<T: Send + 'static>() {}
        send::<LoadJob>();
        send::<LoadDone>();
        send::<SaveJob>();
        send::<SaveDone>();
    }

    /// Puts a symbolic link to `target` at `at`: `false`, having said that
    /// `test` skipped, where this system or user cannot make one.
    fn linked(test: &str, target: &Path, at: &Path) -> bool {
        // `fs::soft_link` is deprecated in favor of one function per
        // system, which would need a platform `cfg` (`AGENTS.md` rule 5).
        #[expect(deprecated, reason = "the one link function without a platform cfg")]
        let made = std::fs::soft_link(target, at);
        match made {
            Ok(()) => true,
            Err(reason) => {
                let _ = writeln!(io::stderr(), "SKIPPED: {test}: no link: {reason}");
                false
            }
        }
    }

    /// A folder, held open, whose `dir/a.txt` reads `inside`, and another
    /// whose `dir/a.txt` reads `outside`, with the buffer of the first
    /// file, opened through its folder and edited: `None`, having said why
    /// `test` skipped, where this system holds no folder open (M11.8,
    /// M12.2).
    fn beneath(test: &str, name: &str) -> Option<(Scratch, Scratch, Buffers, BufferId)> {
        let scratch = Scratch::new(name);
        let outside = Scratch::new(&format!("{name}-outside"));
        for (root, text) in [(&scratch, "inside"), (&outside, "outside")] {
            std::fs::create_dir(root.0.join("dir")).expect("mkdir");
            std::fs::write(root.0.join("dir/a.txt"), text).expect("write");
        }
        let folder = Folder::open(&scratch.0).expect("open the folder");
        if folder.held().is_none() {
            let _ = writeln!(
                io::stderr(),
                "SKIPPED: {test}: this system saves a folder's files by path until M11.8 and M12.2"
            );
            return None;
        }
        let mut buffers = Buffers::new();
        let path = scratch.0.join("dir/a.txt");
        let opened = buffers
            .finish_load(buffers.open_in(&folder, &path).run())
            .expect("open");
        assert!(!opened.already_open);
        let edited = edited(&mut buffers, &path);
        assert_eq!(edited, opened.id, "the one buffer of the file");
        Some((scratch, outside, buffers, opened.id))
    }

    /// A look at an open file, as [`SaveJob::run`] takes it, that first
    /// runs `swap` the first time it is called: in a checked save beneath
    /// a root, after the look at the file and before the rename; in a write
    /// in place, after the open and before the write.
    fn swapping(swap: impl Fn()) -> impl Fn(&File) -> Look {
        let swapped = std::cell::Cell::new(false);
        move |file: &File| {
            if !swapped.replace(true) {
                swap();
            }
            Look::of(platform_file::metadata_of(file))
        }
    }

    /// A look by path, which a save beneath a root never takes.
    fn by_path(path: &Path) -> Look {
        panic!("a save beneath a root looked at {path:?} by its path")
    }

    /// M4.20's first `Accept` line, ADR-0095: a link put at the file's
    /// name between a checked save's look and its rename is what the
    /// rename replaces, never the file it names, outside the folder.
    #[test]
    fn a_link_put_at_the_file_before_the_rename_is_replaced_not_followed() {
        let test = "a_link_put_at_the_file_before_the_rename_is_replaced_not_followed";
        let Some((scratch, outside, mut buffers, id)) = beneath(test, "rename-file") else {
            return;
        };
        let at = scratch.0.join("dir/a.txt");
        let out = outside.0.join("dir/a.txt");
        let made = std::cell::Cell::new(false);
        let swap = || {
            std::fs::rename(&at, scratch.0.join("dir/a.aside")).expect("move it aside");
            made.set(linked(test, &out, &at));
        };
        let report = save_with(&mut buffers, id, SaveMode::Check, by_path, swapping(swap));
        if !made.get() {
            return;
        }
        assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
        assert_eq!(std::fs::read(&out).expect("read"), b"outside");
        assert_eq!(names(&outside.0.join("dir")), ["a.txt"]);
        let saved = std::fs::symlink_metadata(&at).expect("the saved file");
        assert!(saved.is_file(), "the link itself is replaced");
        assert_eq!(std::fs::read(&at).expect("read"), b"inside!");
        assert_eq!(names(&scratch.0.join("dir")), ["a.aside", "a.txt"]);
    }

    /// M4.20's first `Accept` line, ADR-0095: a link put at a folder on
    /// the file's way between a checked save's look and its rename changes
    /// nothing outside: the rename is in the folder the save held, which
    /// still holds the file, wherever its name now is.
    #[test]
    fn a_link_put_at_a_folder_before_the_rename_sends_nothing_outside() {
        let test = "a_link_put_at_a_folder_before_the_rename_sends_nothing_outside";
        let Some((scratch, outside, mut buffers, id)) = beneath(test, "rename-dir") else {
            return;
        };
        let dir = scratch.0.join("dir");
        let made = std::cell::Cell::new(false);
        let swap = || {
            std::fs::rename(&dir, scratch.0.join("dir.aside")).expect("move it aside");
            made.set(linked(test, &outside.0.join("dir"), &dir));
        };
        let report = save_with(&mut buffers, id, SaveMode::Check, by_path, swapping(swap));
        if !made.get() {
            return;
        }
        assert!(matches!(report, SaveReport::Saved { .. }), "{report:?}");
        assert_eq!(
            std::fs::read(outside.0.join("dir/a.txt")).expect("read"),
            b"outside"
        );
        assert_eq!(names(&outside.0.join("dir")), ["a.txt"]);
        assert_eq!(
            std::fs::read(scratch.0.join("dir.aside/a.txt")).expect("read"),
            b"inside!"
        );
        assert_eq!(names(&scratch.0.join("dir.aside")), ["a.txt"]);
    }

    /// M4.20's first `Accept` line, ADR-0070, ADR-0095: a link put at the
    /// file's name, or at a folder on its way, between a "write in place"
    /// answer's open and its write changes nothing outside: the write goes
    /// into the file it opened, the one asked about.
    #[test]
    fn a_link_put_before_a_write_in_place_sends_nothing_outside() {
        let test = "a_link_put_before_a_write_in_place_sends_nothing_outside";
        for (name, moved) in [("in-place-file", "dir/a.txt"), ("in-place-dir", "dir")] {
            let Some((scratch, outside, mut buffers, id)) = beneath(test, name) else {
                return;
            };
            std::fs::hard_link(scratch.0.join("dir/a.txt"), scratch.0.join("b.txt"))
                .expect("a second name");
            let question = asks(save_with(
                &mut buffers,
                id,
                SaveMode::Check,
                by_path,
                |file: &File| Look::of(platform_file::metadata_of(file)),
            ));
            assert_eq!(question.links(), Some(2));
            let at = scratch.0.join(moved);
            let made = std::cell::Cell::new(false);
            let swap = || {
                std::fs::rename(&at, at.with_extension("aside")).expect("move it aside");
                made.set(linked(test, &outside.0.join(moved), &at));
            };
            let report = save_with(
                &mut buffers,
                id,
                question.write_in_place(),
                by_path,
                swapping(swap),
            );
            if !made.get() {
                return;
            }
            assert!(
                matches!(report, SaveReport::Saved { .. }),
                "{name}: {report:?}"
            );
            assert_eq!(
                std::fs::read(outside.0.join("dir/a.txt")).expect("read"),
                b"outside",
                "{name}"
            );
            assert_eq!(names(&outside.0.join("dir")), ["a.txt"], "{name}");
            // Written in place: the second name reads the new text.
            assert_eq!(
                std::fs::read(scratch.0.join("b.txt")).expect("read"),
                b"inside!",
                "{name}"
            );
        }
    }

    /// M4.20's security review: something not a regular file that appears
    /// at the file's name between a save's first look and its last is
    /// refused, as the first look refuses it, whether the file was there
    /// when the save began or not: never renamed over, and never asked
    /// about. A link is left as it is, with the file it names outside, and
    /// the temporary file is removed.
    #[test]
    fn something_not_a_regular_file_that_appears_before_the_last_look_is_refused() {
        let test = "something_not_a_regular_file_that_appears_before_the_last_look_is_refused";
        for (name, deleted, link) in [
            ("appears-link", false, true),
            ("appears-link-new", true, true),
            ("appears-folder", false, false),
            ("appears-folder-new", true, false),
        ] {
            let Some((scratch, outside, mut buffers, id)) = beneath(test, name) else {
                return;
            };
            let at = scratch.0.join("dir/a.txt");
            let buffer_path = buffers.get(id).expect("open").path().to_path_buf();
            if deleted {
                std::fs::remove_file(&at).expect("delete the file");
            }
            let job = buffers.save(id, SaveMode::Check).expect("a save");
            let place = job.place().expect("a folder").expect("its place");
            let prepared = job.prepare_in(place).expect("prepared");
            assert_eq!(prepared.replaces(), !deleted, "{name}");
            if !deleted {
                std::fs::rename(&at, scratch.0.join("dir/a.aside")).expect("move it aside");
            }
            if link {
                if !linked(test, &outside.0.join("dir/a.txt"), &at) {
                    return;
                }
            } else {
                std::fs::create_dir(&at).expect("a folder at the name");
            }
            let outcome = job.decide_in(prepared, None, &|file: &File| {
                Look::of(platform_file::metadata_of(file))
            });
            let refused = match (&outcome, link) {
                (Outcome::Failed(WorkspaceError::NotRegularFile { path }), true) => {
                    *path == buffer_path
                }
                (
                    Outcome::Failed(WorkspaceError::Save {
                        path,
                        source: TextError::NotRegularFile { directory: true },
                    }),
                    false,
                ) => *path == buffer_path,
                _ => false,
            };
            assert!(refused, "{name}: {outcome:?}");
            assert_eq!(
                std::fs::read(outside.0.join("dir/a.txt")).expect("read"),
                b"outside",
                "{name}"
            );
            let left = std::fs::symlink_metadata(&at).expect("left at the name");
            assert_eq!(left.file_type().is_symlink(), link, "{name}");
            assert_eq!(left.is_dir(), !link, "{name}");
            let mut expected = vec!["a.txt"];
            if !deleted {
                expected.insert(0, "a.aside");
            }
            assert_eq!(
                names(&scratch.0.join("dir")),
                expected,
                "{name}: no temporary file"
            );
        }
    }

    /// `text` as a rope of many small leaves, so that comparisons cross
    /// chunks.
    fn chunked(text: &str) -> Rope {
        let mut rope = Rope::new();
        let mut at = 0;
        while at < text.len() {
            let mut end = (at + 3).min(text.len());
            while !text.is_char_boundary(end) {
                end += 1;
            }
            rope.append(Rope::from(&text[at..end]));
            at = end;
        }
        rope
    }

    /// The span `between` replaces in `old`, and its new text, checking
    /// that the change makes `new` in one replacement at most.
    fn replaced(old: &Rope, new: &Rope) -> (usize, usize, String) {
        let change = Replace::between(old, new).expect("a change");
        let mut after = old.clone();
        change.changes.apply(&mut after).expect("apply");
        assert_eq!(after, *new, "the change makes the new text");
        let replacements: Vec<_> = change.changes.changes().collect();
        match replacements.as_slice() {
            [] => (change.start, change.start, String::new()),
            [one] => {
                assert_eq!(one.old.start, change.start);
                let text = one
                    .text
                    .map(|text| text.chunks().collect())
                    .unwrap_or_default();
                (one.old.start, one.old.end, text)
            }
            more => panic!("one replacement at most: {more:?}"),
        }
    }

    #[test]
    fn a_reload_replaces_only_the_span_between_the_common_start_and_end() {
        for (old, new, span) in [
            ("same", "same", (4, 4, "")),
            ("", "", (0, 0, "")),
            ("", "new", (0, 0, "new")),
            ("old", "", (0, 3, "")),
            ("fn main() {}", "fn main() { run(); }", (11, 11, " run(); ")),
            ("abc", "xbc", (0, 1, "x")),
            ("abc", "abx", (2, 3, "x")),
            ("aaaa", "aa", (2, 4, "")),
            ("a\u{e9}b", "a\u{e8}b", (1, 3, "\u{e8}")),
            ("\u{1f600}x", "\u{1f601}x", (0, 4, "\u{1f601}")),
            ("x\u{e9}", "y\u{e9}", (0, 1, "y")),
            ("line\r\n", "line\n", (4, 5, "")),
        ] {
            for (o, n) in [
                (Rope::from(old), Rope::from(new)),
                (chunked(old), chunked(new)),
            ] {
                let (start, end, text) = replaced(&o, &n);
                assert_eq!((start, end, text.as_str()), span, "{old:?} to {new:?}");
            }
        }
    }

    #[test]
    fn any_two_texts_differ_by_their_reload() {
        let mut rng = cargobay_core::rng::Pcg32::new(0x4d42_3231, 7);
        let alphabet = ["a", "b", "\n", "\r\n", "\u{e9}", "\u{1f600}", "\u{301}"];
        let text = |rng: &mut cargobay_core::rng::Pcg32| {
            let len = rng.range(0..40_u32);
            (0..len)
                .map(|_| *rng.choose(&alphabet).expect("letters"))
                .collect::<String>()
        };
        for _ in 0..2_000 {
            let (old, new) = (text(&mut rng), text(&mut rng));
            let (o, n) = (chunked(&old), chunked(&new));
            let change = Replace::between(&o, &n).expect("a change");
            let mut after = o.clone();
            change.changes.apply(&mut after).expect("apply");
            assert_eq!(after, n, "{old:?} to {new:?}");
            assert!(old.is_char_boundary(change.start) && new.is_char_boundary(change.start));
            assert_eq!(old[..change.start], new[..change.start], "kept start");
        }
    }
}
