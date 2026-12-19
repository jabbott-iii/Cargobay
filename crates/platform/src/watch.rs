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

//! Watching folders: a [`Watcher`] holds one watch for each folder it is
//! given, and its [`wait`](Watcher::wait) reports which of their entries
//! changed (M4.21, ADR-0097).
//!
//! New in Cargobay; Nadir watches no file.
//!
//! # What a watch sees
//!
//! A watch is of one folder, not the folders inside it: it reports an
//! entry of the folder made, written, given new metadata, removed, or
//! renamed in or out ([`Change`]), by the entry's name, and whether the
//! entry is a folder; and the folder itself removed, renamed or
//! unmounted ([`Event::FolderGone`]). A caller that wants a tree watches
//! each of its folders. On Linux this is inotify(7), with one instance a
//! [`Watcher`].
//!
//! A watch is made by the folder's path, and holds the folder, not the
//! path: a folder renamed keeps its watch, which then reports for another
//! path, so a caller unwatches a folder that [`Event::FolderGone`] reports.
//! A symbolic link at the folder's own name is refused
//! ([`Error::NotAFolder`]), but one at a folder before it in the path is
//! followed, as inotify looks a path up: a watch says which paths to look
//! at again, and the reads that follow go through [`file`](crate::file),
//! which follows no link. The same folder watched by two paths is one
//! watch, and [`Watcher::watch`] gives its [`WatchId`] again.
//!
//! # Waiting
//!
//! [`Watcher::wait`] waits until the watches have events, a
//! [`Waker`] from [`Watcher::waker`] wakes it, from
//! any thread, or a deadline passes, as a window's wait does
//! ([`Window::wait_events`](crate::window::Window::wait_events)); a
//! watcher with nothing to report and no deadline waits without using the
//! processor. Its events are read with `std`'s `File`.
//!
//! # Limits
//!
//! Linux limits each user's inotify watches
//! (`/proc/sys/fs/inotify/max_user_watches`) and instances
//! (`max_user_instances`), and the events an instance queues
//! (`max_queued_events`): past the first two, [`Watcher::watch`] and
//! [`Watcher::new`] fail with [`Error::WatchLimit`], whose message says how
//! to raise the limit; past the last, events are lost, and
//! [`Event::Overflow`] says so.
//!
//! # Other systems
//!
//! [`Watcher::new`] fails with [`Error::Unsupported`] on every system but
//! Linux, until macOS (FSEvents, M11.8) and Windows
//! (`ReadDirectoryChangesW`, M12.2).

use core::fmt;
use std::ffi::OsString;
use std::path::Path;
use std::time::Instant;

use crate::events::Waker;
use crate::{Error, backend};

/// A folder's watch, as [`Watcher::watch`] gave it.
///
/// Unique among the watches its [`Watcher`] holds; once the watch ends
/// ([`Event::Ended`]), the number may in time be given to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WatchId(pub(crate) i32);

/// What happened to an entry of a watched folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    /// The entry was made: a file, a folder, a link or anything else.
    Created,
    /// The entry was written, or a file opened to write was closed, or its
    /// metadata changed: its permissions, owner, times or links.
    Modified,
    /// The entry was removed.
    Removed,
    /// The entry was renamed: out of the folder, or to another name in it,
    /// which a [`Change::MovedIn`] reports.
    MovedOut,
    /// An entry was renamed to this name: from another folder, or from
    /// another name in this one.
    MovedIn,
}

/// What a [`Watcher::wait`] reports.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event {
    /// An entry of a watched folder changed.
    Entry {
        /// The folder's watch.
        watch: WatchId,
        /// The entry's name in the folder.
        name: OsString,
        /// What happened to it.
        change: Change,
        /// Whether the entry is a folder.
        folder: bool,
    },
    /// The watched folder itself was removed, renamed, or unmounted. After
    /// a removal or an unmount, [`Event::Ended`] follows; after a rename,
    /// the watch goes on reporting for the folder at its new path, so the
    /// caller [`unwatch`](Watcher::unwatch)es it.
    FolderGone {
        /// The folder's watch.
        watch: WatchId,
    },
    /// The watch ended: [`Watcher::unwatch`] removed it, or the system did
    /// when its folder was removed or unmounted. It reports nothing more.
    Ended {
        /// The watch.
        watch: WatchId,
    },
    /// The system's queue of events was full, so events were lost: any
    /// watched folder may have changed.
    Overflow,
    /// A [`Waker`] woke the wait. However many times it was woken since the
    /// last wait, this is reported once.
    Woken,
}

/// Which of the system's limits [`Error::WatchLimit`] met.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Limit {
    /// The user's inotify watches: `fs.inotify.max_user_watches`.
    Watches,
    /// The user's inotify instances, `fs.inotify.max_user_instances`, or
    /// the descriptors this process may have open.
    Instances,
}

impl Limit {
    /// The setting that holds the limit, as `sysctl` names it.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Watches => "fs.inotify.max_user_watches",
            Self::Instances => "fs.inotify.max_user_instances",
        }
    }

    /// The value the limit's message suggests: twice `current`, and at
    /// least 524,288 watches or 1,024 instances.
    pub fn suggested(self, current: Option<u64>) -> u64 {
        let least = match self {
            Self::Watches => 524_288,
            Self::Instances => 1_024,
        };
        current.map_or(least, |current| current.saturating_mul(2).max(least))
    }
}

/// Watches folders, one watch each, and reports what changes in them (the
/// [module documentation](self)).
///
/// Dropping it removes every watch. It is `Send`, so a thread of its own
/// can wait on it.
pub struct Watcher {
    backend: backend::Watcher,
}

impl Watcher {
    /// A watcher with no watches.
    ///
    /// # Errors
    ///
    /// [`Error::WatchLimit`] with [`Limit::Instances`] when the user has as
    /// many inotify instances as the system allows, or this process as many
    /// descriptors open as it may; [`Error::Io`] when the instance or its
    /// self-pipe cannot be made otherwise; [`Error::Unsupported`] on every
    /// system but Linux.
    pub fn new() -> Result<Self, Error> {
        backend::Watcher::new().map(|backend| Self { backend })
    }

    /// Watches the folder at `folder`, a path with no symbolic link in it
    /// (the [module documentation](self#what-a-watch-sees)), and returns
    /// its watch: the one it has, if it is watched already.
    ///
    /// # Errors
    ///
    /// [`Error::WatchLimit`] with [`Limit::Watches`] when the user has as
    /// many watches as the system allows; [`Error::NotAFolder`] when
    /// `folder` is not a folder, or is a symbolic link; [`Error::Io`] when
    /// it cannot be watched otherwise, as when it is missing
    /// ([`std::io::ErrorKind::NotFound`]) or cannot be read, or its path
    /// holds a NUL byte ([`std::io::ErrorKind::InvalidInput`]).
    pub fn watch(&mut self, folder: &Path) -> Result<WatchId, Error> {
        self.backend.watch(folder).map(WatchId)
    }

    /// Removes the watch `watch`. One that ended already, because its
    /// folder was removed, or that this watcher never gave, is no error.
    /// An [`Event::Ended`] for it may follow.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the system refuses for another reason.
    pub fn unwatch(&mut self, watch: WatchId) -> Result<(), Error> {
        self.backend.unwatch(watch.0)
    }

    /// Waits until the watches have events, a [`Waker`] from
    /// [`Watcher::waker`] wakes it, or `deadline` passes, and appends what
    /// happened to `events`, which it does not clear. `None` waits for as
    /// long as it takes.
    ///
    /// It returns as soon as there is something to report, with what is
    /// waiting, and otherwise when the deadline passes, with nothing; a
    /// deadline that has passed already reports what is waiting without
    /// waiting. It reads at most about 1 MiB of events a call, so a flood
    /// of them never holds it: the rest wait for the next call.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the system's wait, or a read of the events or of
    /// the self-pipe, fails.
    pub fn wait(
        &mut self,
        deadline: Option<Instant>,
        events: &mut Vec<Event>,
    ) -> Result<(), Error> {
        self.backend.wait(deadline, events)
    }

    /// A waker for this watcher's waits, which any thread may call.
    pub fn waker(&self) -> Waker {
        Waker {
            backend: self.backend.waker(),
        }
    }
}

impl fmt::Debug for Watcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Watcher").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_limit_names_its_setting() {
        assert_eq!(Limit::Watches.setting(), "fs.inotify.max_user_watches");
        assert_eq!(Limit::Instances.setting(), "fs.inotify.max_user_instances");
    }

    #[test]
    fn the_suggested_limit_is_twice_the_current_and_at_least_the_floor() {
        assert_eq!(Limit::Watches.suggested(None), 524_288);
        assert_eq!(Limit::Watches.suggested(Some(8_192)), 524_288);
        assert_eq!(Limit::Watches.suggested(Some(524_288)), 1_048_576);
        assert_eq!(Limit::Watches.suggested(Some(u64::MAX)), u64::MAX);
        assert_eq!(Limit::Instances.suggested(None), 1_024);
        assert_eq!(Limit::Instances.suggested(Some(128)), 1_024);
        assert_eq!(Limit::Instances.suggested(Some(1_024)), 2_048);
    }
}
