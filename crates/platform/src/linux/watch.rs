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

//! Watching folders with inotify(7), for [`watch`](crate::watch) (M4.21,
//! ADR-0097).
//!
//! New in Cargobay.
//!
//! One inotify instance, made with `IN_CLOEXEC | IN_NONBLOCK`, is owned as
//! a `File`, through which its events are read; dropping it closes the
//! instance and removes every watch. A wait polls it with a self-pipe of
//! its own ([`SelfPipe`]), which a [`Waker`] writes to, as a window's
//! wait does. Each folder is watched with `IN_ONLYDIR | IN_DONT_FOLLOW`,
//! so a symbolic link at its own name is refused, and with
//! `IN_EXCL_UNLINK`, so an entry removed while a program holds it open
//! reports nothing more.
//!
//! The events are taken from the bytes read at the offsets of
//! `inotify_event`'s fields, with `u32::from_ne_bytes`, so no pointer is
//! cast and no `unsafe` reads them, and every length is checked against
//! the bytes read.

use core::ffi::c_int;
use std::ffi::{CString, OsStr};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read as _};
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use cargobay_sys::linux::libc::{
    EINVAL, EMFILE, ENOSPC, ENOTDIR, IN_ATTRIB, IN_CLOEXEC, IN_CLOSE_WRITE, IN_CREATE, IN_DELETE,
    IN_DELETE_SELF, IN_DONT_FOLLOW, IN_EXCL_UNLINK, IN_IGNORED, IN_ISDIR, IN_MODIFY, IN_MOVE_SELF,
    IN_MOVED_FROM, IN_MOVED_TO, IN_NONBLOCK, IN_ONLYDIR, IN_Q_OVERFLOW, IN_UNMOUNT, POLLIN,
    inotify_add_watch, inotify_event, inotify_init1, inotify_rm_watch, nfds_t, poll, pollfd,
};

use super::waker::{SelfPipe, Waker};
use super::window::poll_timeout;
use crate::Error;
use crate::watch::{Change, Event, Limit, WatchId};

/// What every watch reports, and how it is made.
const MASK: u32 = IN_CREATE
    | IN_DELETE
    | IN_MODIFY
    | IN_ATTRIB
    | IN_CLOSE_WRITE
    | IN_MOVED_FROM
    | IN_MOVED_TO
    | IN_DELETE_SELF
    | IN_MOVE_SELF
    | IN_ONLYDIR
    | IN_DONT_FOLLOW
    | IN_EXCL_UNLINK;

/// The bytes one read takes: many events, and always more than the
/// largest, 16 bytes and a name of up to 255 bytes with its NUL.
const READ_BYTES: usize = 16 * 1024;

/// The most reads one wait makes, about 1 MiB of events, so that events
/// that keep coming never hold a wait.
const MOST_READS: usize = 64;

/// The descriptors a wait polls: the instance's and the self-pipe's.
const POLLED: nfds_t = 2;

/// An inotify instance and its self-pipe.
pub(crate) struct Watcher {
    /// The instance's descriptor, read for its events.
    events: File,
    /// The pipe a [`Waker`] writes to.
    pipe: Arc<SelfPipe>,
    /// Where events are read to.
    buffer: Box<[u8]>,
}

impl Watcher {
    /// A new instance with no watches, and its self-pipe.
    pub(crate) fn new() -> Result<Self, Error> {
        let raw = inotify_init1(IN_CLOEXEC | IN_NONBLOCK);
        if raw < 0 {
            let source = io::Error::last_os_error();
            if source.raw_os_error() == Some(EMFILE) {
                return Err(limit(Limit::Instances));
            }
            return Err(Error::Io {
                call: "inotify_init1",
                source,
            });
        }
        // SAFETY: `inotify_init1` succeeded, so `raw` is an open descriptor
        // that nothing else owns or closes.
        let events = File::from(unsafe { OwnedFd::from_raw_fd(raw) });
        Ok(Self {
            events,
            pipe: SelfPipe::new()?,
            buffer: vec![0; READ_BYTES].into_boxed_slice(),
        })
    }

    /// Watches the folder at `folder`, and returns the watch's descriptor.
    pub(crate) fn watch(&mut self, folder: &Path) -> Result<i32, Error> {
        let path = CString::new(folder.as_os_str().as_bytes()).map_err(|_| Error::Io {
            call: "inotify_add_watch",
            source: io::Error::from(ErrorKind::InvalidInput),
        })?;
        // SAFETY: `path` is a NUL-terminated string that lives through the
        // call, and the instance is open while `self.events` is.
        let wd = unsafe { inotify_add_watch(self.events.as_raw_fd(), path.as_ptr(), MASK) };
        if wd >= 0 {
            return Ok(wd);
        }
        let source = io::Error::last_os_error();
        Err(match source.raw_os_error() {
            Some(ENOSPC) => limit(Limit::Watches),
            // With `IN_ONLYDIR | IN_DONT_FOLLOW`, a link at the last name is
            // `ENOTDIR` too.
            Some(ENOTDIR) => Error::NotAFolder {
                path: folder.to_path_buf(),
            },
            _ => Error::Io {
                call: "inotify_add_watch",
                source,
            },
        })
    }

    /// Removes the watch `wd`; one that is not the instance's is no error.
    pub(crate) fn unwatch(&mut self, wd: i32) -> Result<(), Error> {
        // SAFETY: the instance is open while `self.events` is.
        if unsafe { inotify_rm_watch(self.events.as_raw_fd(), wd) } == 0 {
            return Ok(());
        }
        let source = io::Error::last_os_error();
        if source.raw_os_error() == Some(EINVAL) {
            // The watch ended already: its folder was removed, so the
            // kernel removed it.
            return Ok(());
        }
        Err(Error::Io {
            call: "inotify_rm_watch",
            source,
        })
    }

    /// Waits for events, a wake or `deadline`, and appends what happened
    /// to `events`.
    pub(crate) fn wait(
        &mut self,
        deadline: Option<Instant>,
        events: &mut Vec<Event>,
    ) -> Result<(), Error> {
        let before = events.len();
        loop {
            let mut fds = [
                pollfd {
                    fd: self.events.as_raw_fd(),
                    events: POLLIN,
                    revents: 0,
                },
                pollfd {
                    fd: self.pipe.read_end().as_raw_fd(),
                    events: POLLIN,
                    revents: 0,
                },
            ];
            let timeout = poll_timeout(deadline, Instant::now());
            // SAFETY: `fds` is two initialized entries that this function
            // borrows mutably for the call. Both descriptors are open: the
            // instance's while `self.events` is, and the pipe's while
            // `self.pipe` is.
            let ready = unsafe { poll(fds.as_mut_ptr(), POLLED, timeout) };
            if ready < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == ErrorKind::Interrupted {
                    // A signal is no event: wait again for what is left.
                    continue;
                }
                return Err(Error::Io {
                    call: "poll",
                    source: error,
                });
            }
            if fds[0].revents != 0 {
                self.read_events(events)?;
            }
            // Whether or not `poll` saw it, as a window's wait reads it.
            if self.pipe.drain()? {
                events.push(Event::Woken);
            }
            if events.len() > before || deadline.is_some_and(|deadline| Instant::now() >= deadline)
            {
                return Ok(());
            }
        }
    }

    /// Reads the events waiting, at most [`MOST_READS`] reads of them.
    fn read_events(&mut self, events: &mut Vec<Event>) -> Result<(), Error> {
        for _ in 0..MOST_READS {
            match (&self.events).read(&mut self.buffer) {
                // An instance never ends; if it did, nothing would wait.
                Ok(0) => return Ok(()),
                Ok(read) => parse(self.buffer.get(..read).unwrap_or_default(), events),
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(source) => {
                    return Err(Error::Io {
                        call: "read",
                        source,
                    });
                }
            }
        }
        Ok(())
    }

    /// A waker for this watcher's waits.
    pub(crate) fn waker(&self) -> Waker {
        Waker::new(Arc::clone(&self.pipe))
    }
}

/// [`Error::WatchLimit`] for `limit`, with its current value read from
/// `/proc/sys/fs/inotify`, if it can be.
fn limit(limit: Limit) -> Error {
    let file = match limit {
        Limit::Watches => "/proc/sys/fs/inotify/max_user_watches",
        Limit::Instances => "/proc/sys/fs/inotify/max_user_instances",
    };
    let current = fs::read_to_string(file)
        .ok()
        .and_then(|text| text.trim().parse().ok());
    Error::WatchLimit { limit, current }
}

/// The `u32` at `at` in `bytes`, in the machine's order, if `bytes` holds
/// it.
fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let word = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_ne_bytes(word.try_into().ok()?))
}

/// Appends the events in `bytes`, whole events read from an instance, to
/// `events`. It stops at an event that `bytes` does not hold whole, which
/// the kernel never gives.
fn parse(bytes: &[u8], events: &mut Vec<Event>) {
    let header = size_of::<inotify_event>();
    let mut at = 0_usize;
    while let Some(start) = at.checked_add(header).filter(|&end| end <= bytes.len()) {
        let fields = (
            u32_at(bytes, at + core::mem::offset_of!(inotify_event, wd)),
            u32_at(bytes, at + core::mem::offset_of!(inotify_event, mask)),
            u32_at(bytes, at + core::mem::offset_of!(inotify_event, len)),
        );
        let (Some(wd), Some(mask), Some(len)) = fields else {
            return;
        };
        let Some(end) = usize::try_from(len)
            .ok()
            .and_then(|len| start.checked_add(len))
        else {
            return;
        };
        let Some(name) = bytes.get(start..end) else {
            return;
        };
        at = end;
        // The name ends at its first NUL; padding follows.
        let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
        let wd = c_int::from_ne_bytes(wd.to_ne_bytes());
        if let Some(event) = event_of(wd, mask, name) {
            events.push(event);
        }
    }
}

/// The event that `mask` reports for the watch `wd` and the entry `name`,
/// or `None` for one about the folder itself that is not
/// [`Event::FolderGone`] (its own metadata).
fn event_of(wd: c_int, mask: u32, name: &[u8]) -> Option<Event> {
    if mask & IN_Q_OVERFLOW != 0 {
        return Some(Event::Overflow);
    }
    let watch = WatchId(wd);
    if mask & IN_IGNORED != 0 {
        return Some(Event::Ended { watch });
    }
    if mask & (IN_DELETE_SELF | IN_MOVE_SELF | IN_UNMOUNT) != 0 {
        return Some(Event::FolderGone { watch });
    }
    if name.is_empty() {
        return None;
    }
    let change = if mask & IN_CREATE != 0 {
        Change::Created
    } else if mask & IN_DELETE != 0 {
        Change::Removed
    } else if mask & IN_MOVED_FROM != 0 {
        Change::MovedOut
    } else if mask & IN_MOVED_TO != 0 {
        Change::MovedIn
    } else if mask & (IN_MODIFY | IN_ATTRIB | IN_CLOSE_WRITE) != 0 {
        Change::Modified
    } else {
        return None;
    };
    Some(Event::Entry {
        watch,
        name: OsStr::from_bytes(name).to_os_string(),
        change,
        folder: mask & IN_ISDIR != 0,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::*;

    /// A fresh folder in the system's temporary folder, removed when the
    /// test passes; a failing test leaves it behind.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }

    impl Scratch {
        fn new(test: &str) -> Scratch {
            let since = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("the clock is after 1970");
            let dir = std::env::temp_dir().join(format!(
                "cargobay-platform-watch-{test}-{}-{}",
                std::process::id(),
                since.as_nanos()
            ));
            fs::create_dir(&dir).expect("create a fresh test folder");
            Scratch(fs::canonicalize(&dir).expect("a canonical path"))
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    /// One event's bytes, as the kernel lays them out: its name padded
    /// with NULs to `len` bytes.
    fn event_bytes(wd: c_int, mask: u32, name: &[u8], len: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&wd.to_ne_bytes());
        bytes.extend_from_slice(&mask.to_ne_bytes());
        bytes.extend_from_slice(&0_u32.to_ne_bytes());
        bytes.extend_from_slice(&len.to_ne_bytes());
        let mut padded = name.to_vec();
        padded.resize(usize::try_from(len).expect("a small length"), 0);
        bytes.extend_from_slice(&padded);
        bytes
    }

    fn entry(wd: c_int, name: &str, change: Change, folder: bool) -> Event {
        Event::Entry {
            watch: WatchId(wd),
            name: name.into(),
            change,
            folder,
        }
    }

    /// Waits up to 5 s for events, until `done` says the events gathered
    /// so far are all, and returns them.
    fn gather(watcher: &mut Watcher, done: impl Fn(&[Event]) -> bool) -> Vec<Event> {
        let limit = Instant::now() + Duration::from_secs(5);
        let mut events = Vec::new();
        while !done(&events) {
            assert!(Instant::now() < limit, "not in 5 s: {events:?}");
            watcher.wait(Some(limit), &mut events).expect("wait");
        }
        events
    }

    #[test]
    fn each_mask_is_its_event() {
        let cases = [
            (IN_CREATE, entry(3, "f", Change::Created, false)),
            (IN_CREATE | IN_ISDIR, entry(3, "f", Change::Created, true)),
            (IN_DELETE, entry(3, "f", Change::Removed, false)),
            (IN_MOVED_FROM, entry(3, "f", Change::MovedOut, false)),
            (IN_MOVED_TO | IN_ISDIR, entry(3, "f", Change::MovedIn, true)),
            (IN_MODIFY, entry(3, "f", Change::Modified, false)),
            (IN_ATTRIB, entry(3, "f", Change::Modified, false)),
            (IN_CLOSE_WRITE, entry(3, "f", Change::Modified, false)),
        ];
        for (mask, event) in cases {
            assert_eq!(event_of(3, mask, b"f"), Some(event), "{mask:#x}");
        }
        let gone = Event::FolderGone { watch: WatchId(3) };
        for mask in [IN_DELETE_SELF, IN_MOVE_SELF, IN_UNMOUNT] {
            assert_eq!(event_of(3, mask, b""), Some(gone.clone()), "{mask:#x}");
        }
        assert_eq!(
            event_of(3, IN_IGNORED, b""),
            Some(Event::Ended { watch: WatchId(3) })
        );
        assert_eq!(event_of(-1, IN_Q_OVERFLOW, b""), Some(Event::Overflow));
        // The folder's own metadata, and a bit never asked for.
        assert_eq!(event_of(3, IN_ATTRIB | IN_ISDIR, b""), None);
        assert_eq!(event_of(3, 0x0000_0001, b"f"), None);
    }

    #[test]
    fn events_are_parsed_one_after_another_with_their_padding() {
        let mut bytes = event_bytes(1, IN_CREATE, b"first", 16);
        bytes.extend(event_bytes(2, IN_DELETE | IN_ISDIR, b"second-name", 32));
        bytes.extend(event_bytes(-1, IN_Q_OVERFLOW, b"", 0));
        let mut events = Vec::new();
        parse(&bytes, &mut events);
        assert_eq!(
            events,
            [
                entry(1, "first", Change::Created, false),
                entry(2, "second-name", Change::Removed, true),
                Event::Overflow,
            ]
        );
    }

    #[test]
    fn an_event_not_held_whole_ends_the_parse() {
        let whole = event_bytes(1, IN_CREATE, b"kept", 16);
        let mut bytes = whole.clone();
        bytes.extend(event_bytes(2, IN_CREATE, b"cut", 16));
        for cut in whole.len()..bytes.len() {
            let mut events = Vec::new();
            parse(&bytes[..cut], &mut events);
            assert_eq!(events, [entry(1, "kept", Change::Created, false)], "{cut}");
        }
        // A length past the end, as large as it can be.
        let mut events = Vec::new();
        parse(&event_bytes(1, IN_CREATE, b"", 0)[..12], &mut events);
        let mut huge = event_bytes(1, IN_CREATE, b"", 0);
        huge[12..16].copy_from_slice(&u32::MAX.to_ne_bytes());
        parse(&huge, &mut events);
        assert_eq!(events, []);
    }

    #[test]
    fn a_watch_reports_what_happens_to_the_entries_of_its_folder() {
        let scratch = Scratch::new("entries");
        fs::create_dir(scratch.path("watched")).expect("make a folder");
        fs::write(scratch.path("outside"), b"").expect("make a file outside");
        let mut watcher = Watcher::new().expect("a watcher");
        let wd = watcher.watch(&scratch.path("watched")).expect("watch");

        fs::write(scratch.path("watched/f"), b"text").expect("make a file");
        let events = gather(&mut watcher, |events| events.len() >= 3);
        // Made, written, closed.
        assert_eq!(
            events,
            [
                entry(wd, "f", Change::Created, false),
                entry(wd, "f", Change::Modified, false),
                entry(wd, "f", Change::Modified, false),
            ]
        );

        fs::rename(scratch.path("watched/f"), scratch.path("moved-out")).expect("move out");
        fs::rename(scratch.path("outside"), scratch.path("watched/in")).expect("move in");
        fs::create_dir(scratch.path("watched/sub")).expect("make a folder");
        fs::remove_dir(scratch.path("watched/sub")).expect("remove it");
        fs::remove_file(scratch.path("watched/in")).expect("remove a file");
        let events = gather(&mut watcher, |events| events.len() >= 5);
        assert_eq!(
            events,
            [
                entry(wd, "f", Change::MovedOut, false),
                entry(wd, "in", Change::MovedIn, false),
                entry(wd, "sub", Change::Created, true),
                entry(wd, "sub", Change::Removed, true),
                entry(wd, "in", Change::Removed, false),
            ]
        );
    }

    #[test]
    fn a_folder_removed_or_renamed_is_gone_and_a_removed_one_ends() {
        let scratch = Scratch::new("gone");
        fs::create_dir(scratch.path("removed")).expect("make a folder");
        fs::create_dir(scratch.path("renamed")).expect("make another");
        let mut watcher = Watcher::new().expect("a watcher");
        let removed = watcher.watch(&scratch.path("removed")).expect("watch");
        let renamed = watcher.watch(&scratch.path("renamed")).expect("watch");
        assert_ne!(removed, renamed);

        fs::remove_dir(scratch.path("removed")).expect("remove it");
        let events = gather(&mut watcher, |events| events.len() >= 2);
        assert_eq!(
            events,
            [
                Event::FolderGone {
                    watch: WatchId(removed)
                },
                Event::Ended {
                    watch: WatchId(removed)
                },
            ]
        );
        // Ended already: no error.
        watcher.unwatch(removed).expect("unwatch an ended watch");

        fs::rename(scratch.path("renamed"), scratch.path("elsewhere")).expect("rename it");
        let events = gather(&mut watcher, |events| !events.is_empty());
        assert_eq!(
            events,
            [Event::FolderGone {
                watch: WatchId(renamed)
            }]
        );
        // The watch is on the folder at its new path, until unwatched.
        watcher.unwatch(renamed).expect("unwatch");
        let events = gather(&mut watcher, |events| !events.is_empty());
        assert_eq!(
            events,
            [Event::Ended {
                watch: WatchId(renamed)
            }]
        );
    }

    #[test]
    fn one_folder_by_two_paths_is_one_watch() {
        let scratch = Scratch::new("twice");
        fs::create_dir_all(scratch.path("a/b")).expect("make folders");
        let mut watcher = Watcher::new().expect("a watcher");
        let first = watcher.watch(&scratch.path("a/b")).expect("watch");
        let again = watcher
            .watch(&scratch.path("a/../a/b"))
            .expect("watch again");
        assert_eq!(first, again);
    }

    #[test]
    fn a_link_a_file_and_a_missing_path_are_refused() {
        let scratch = Scratch::new("refused");
        fs::create_dir(scratch.path("real")).expect("make a folder");
        fs::write(scratch.path("file"), b"").expect("make a file");
        std::os::unix::fs::symlink(scratch.path("real"), scratch.path("link")).expect("link");
        let mut watcher = Watcher::new().expect("a watcher");
        for name in ["link", "file"] {
            let error = watcher.watch(&scratch.path(name)).err();
            assert!(
                matches!(&error, Some(Error::NotAFolder { path }) if *path == scratch.path(name)),
                "{name}: {error:?}"
            );
        }
        let missing = watcher.watch(&scratch.path("missing")).err();
        assert!(
            matches!(
                &missing,
                Some(Error::Io { call: "inotify_add_watch", source })
                    if source.kind() == ErrorKind::NotFound
            ),
            "{missing:?}"
        );
        let nul = watcher.watch(Path::new("a\0b")).err();
        assert!(
            matches!(
                &nul,
                Some(Error::Io { call: "inotify_add_watch", source })
                    if source.kind() == ErrorKind::InvalidInput
            ),
            "{nul:?}"
        );
        // A watch never given is no error to remove.
        watcher.unwatch(i32::MAX).expect("unwatch a stranger");
    }

    #[test]
    fn a_deadline_ends_a_wait_with_nothing_and_a_waker_ends_one_without() {
        let mut watcher = Watcher::new().expect("a watcher");
        let mut events = Vec::new();
        let start = Instant::now();
        watcher
            .wait(Some(start + Duration::from_millis(30)), &mut events)
            .expect("wait");
        assert!(start.elapsed() >= Duration::from_millis(30));
        assert_eq!(events, []);
        // A deadline passed already does not wait.
        watcher.wait(Some(start), &mut events).expect("wait");
        assert_eq!(events, []);

        let waker = watcher.waker();
        let wake = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            waker.wake();
        });
        watcher.wait(None, &mut events).expect("wait for ever");
        assert_eq!(events, [Event::Woken]);
        wake.join().expect("joined");
    }

    #[test]
    fn the_instance_is_close_on_exec_and_non_blocking() {
        let watcher = Watcher::new().expect("a watcher");
        let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", watcher.events.as_raw_fd()));
        // `/proc` may not be mounted where the tests run.
        let Ok(info) = info else {
            return;
        };
        let flags = info
            .lines()
            .find_map(|line| line.strip_prefix("flags:"))
            .and_then(|octal| c_int::from_str_radix(octal.trim(), 8).ok())
            .expect("the flags");
        assert_eq!(flags & IN_CLOEXEC, IN_CLOEXEC, "{flags:#o}");
        assert_eq!(flags & IN_NONBLOCK, IN_NONBLOCK, "{flags:#o}");
    }
}
