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

//! A file's place beneath a folder held open on Linux, for
//! [`file::Place`](crate::file::Place): what a save does there, never
//! through a symbolic link (M4.20, ADR-0095).
//!
//! New in Cargobay. [`place`] opens the folders on the way from the held
//! [`Root`] as [`open`](super::open) opens them for a read, one name at a
//! time and refusing a link at any of them, and holds the last, which
//! holds the file. Each step of a save is then one call on that folder's
//! descriptor, so a link that another program puts at a name above it
//! changes nothing:
//!
//! - [`Place::look`]: `openat` with `O_PATH` and `O_NOFOLLOW`, then
//!   `fstat` through `std`, as a read looks at its file.
//! - [`Place::open_to_write`]: the look, then `openat` to write with
//!   `O_NOFOLLOW`, `O_NONBLOCK` and `O_NOCTTY`, checked to be the file
//!   looked at, as a read checks the file it opens.
//! - [`Place::create_beside`]: `openat` with `O_CREAT`, `O_EXCL` and
//!   `O_NOFOLLOW`, which fails if anything is at the name, a link
//!   included, and so never replaces or follows anything.
//! - [`Place::replace_with`]: `renameat`, which replaces the file's name
//!   itself, a link there included, never a file such a link names.
//! - [`Place::remove_beside`]: `unlinkat`, which removes a name, a link
//!   itself rather than what it names.
//! - [`Place::sync_folder`]: the folder opened to read by its name `.`,
//!   and `fsync` through `std`.
//!
//! `std` gives the metadata, `fsync` (`File::sync_all`) and the closes
//! (`OwnedFd`); `cargobay-sys` gives `openat`, `renameat` and `unlinkat`,
//! which `std` has only in its unstable `std::fs::Dir`.

use std::ffi::{CString, OsStr};
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::path::{Component, Path, PathBuf};

use core::ffi::c_int;

use cargobay_sys::linux::libc::{
    O_CLOEXEC, O_CREAT, O_DIRECTORY, O_EXCL, O_NOCTTY, O_NOFOLLOW, O_NONBLOCK, O_RDONLY, O_WRONLY,
    mode_t, openat, renameat, unlinkat,
};

use super::file::convert;
use super::open::{LOOK, Looked, Root, c_name, enter, looked, names, open_at, refused, same};
use crate::Error;
use crate::file::{Metadata, NewFile};

/// How the file is opened to write in place: never through a link
/// ([`ELOOP`](cargobay_sys::linux::libc::ELOOP)), never waiting for a
/// pipe's reader, and never taking a terminal as the process's own. It is
/// neither made nor cut: the caller writes from its start and cuts it.
const WRITE: c_int = O_WRONLY | O_NOFOLLOW | O_NONBLOCK | O_NOCTTY | O_CLOEXEC;

/// How a new file is made beside the file: only if nothing is at its name,
/// not even a link to nothing.
const CREATE: c_int = O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC;

/// How the folder is opened to be synced: to read, which `fsync` needs,
/// as a `O_PATH` descriptor does not allow it.
const SYNC: c_int = O_RDONLY | O_DIRECTORY | O_CLOEXEC;

/// A file's place: the folder that holds it, held open, and its name.
#[derive(Debug)]
pub(crate) struct Place {
    folder: OwnedFd,
    name: CString,
    /// The path the place was opened with, relative to the root, which
    /// the errors name.
    relative: PathBuf,
}

/// Opens the folder that holds `relative` beneath `root`, one name at a
/// time, refusing a link at any of them, and holds it with the file's name.
pub(crate) fn place(root: &Root, relative: &Path) -> Result<Place, Error> {
    let (folders, name) = names(relative)?;
    let name = c_name(name)?;
    let folder = match enter(root.folder.as_fd(), &folders)? {
        Some(folder) => folder,
        // The file lies in the root itself: a descriptor of its own, so
        // that the place outlives the root's last clone.
        None => root.folder.try_clone().map_err(|source| Error::Io {
            call: "fcntl",
            source,
        })?,
    };
    Ok(Place {
        folder,
        name,
        relative: relative.to_path_buf(),
    })
}

impl Place {
    /// The metadata of the regular file at the name, read without
    /// following a link and without opening a pipe or a device; `None` when
    /// nothing is there.
    pub(crate) fn look(&self) -> Result<Option<Metadata>, Error> {
        match open_at(self.folder.as_fd(), &self.name, LOOK) {
            Ok(held) => Ok(Some(convert(
                &looked(File::from(held), &self.relative)?.metadata,
            ))),
            Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(Error::Io {
                call: "openat",
                source,
            }),
        }
    }

    /// The regular file at the name, opened to write, never through a link
    /// and never waiting.
    pub(crate) fn open_to_write(&self) -> Result<File, Error> {
        let looked = self.look_to_write()?;
        self.write_looked(&looked)
    }

    /// The first step of [`Place::open_to_write`]: the file at the name,
    /// held to look at, which must be a regular file.
    fn look_to_write(&self) -> Result<Looked, Error> {
        let held = open_at(self.folder.as_fd(), &self.name, LOOK).map_err(|source| Error::Io {
            call: "openat",
            source,
        })?;
        looked(File::from(held), &self.relative)
    }

    /// The second step of [`Place::open_to_write`]: the name opened to
    /// write, which must reach the file `looked` holds.
    fn write_looked(&self, looked: &Looked) -> Result<File, Error> {
        match open_at(self.folder.as_fd(), &self.name, WRITE) {
            Ok(opened) => same(File::from(opened), looked, &self.relative),
            Err(source) => Err(refused(source, &self.relative)),
        }
    }

    /// Makes the file `name` beside the file, to write, if nothing is at
    /// that name, with the permission bits `new` says.
    pub(crate) fn create_beside(&self, name: &OsStr, new: NewFile) -> Result<File, Error> {
        let name = beside(name)?;
        let mode: mode_t = match new {
            NewFile::Private => 0o600,
            NewFile::Usual => 0o666,
        };
        loop {
            // SAFETY: `name` is a C string that lives through the call, the
            // place holds `folder` open, and `CREATE` holds `O_CREAT`, so
            // the fourth argument, a `mode_t`, is the mode `openat` reads.
            let fd = unsafe { openat(self.folder.as_raw_fd(), name.as_ptr(), CREATE, mode) };
            if fd >= 0 {
                // SAFETY: `openat` succeeded, so `fd` is an open descriptor
                // that nothing else owns or closes.
                return Ok(File::from(unsafe { OwnedFd::from_raw_fd(fd) }));
            }
            let source = io::Error::last_os_error();
            if source.kind() != io::ErrorKind::Interrupted {
                return Err(Error::Io {
                    call: "openat",
                    source,
                });
            }
        }
    }

    /// Renames the file `name` beside the file over the file's name.
    pub(crate) fn replace_with(&self, name: &OsStr) -> Result<(), Error> {
        let from = beside(name)?;
        let folder = self.folder.as_raw_fd();
        retried("renameat", || {
            // SAFETY: `from` and the place's name are C strings that live
            // through the call, and the place holds `folder` open.
            unsafe { renameat(folder, from.as_ptr(), folder, self.name.as_ptr()) }
        })
    }

    /// Removes the name `name` beside the file.
    pub(crate) fn remove_beside(&self, name: &OsStr) -> Result<(), Error> {
        let name = beside(name)?;
        let folder = self.folder.as_raw_fd();
        retried("unlinkat", || {
            // SAFETY: `name` is a C string that lives through the call, and
            // the place holds `folder` open.
            unsafe { unlinkat(folder, name.as_ptr(), 0) }
        })
    }

    /// Syncs the folder, skipping one that cannot be opened to read or a
    /// file system that refuses to sync a folder.
    pub(crate) fn sync_folder(&self) -> Result<(), Error> {
        let Ok(folder) = open_at(self.folder.as_fd(), c".", SYNC) else {
            // Read permission is needed to open it; `text::file`'s save
            // skips such a folder too, and the rename is done.
            return Ok(());
        };
        synced(File::from(folder).sync_all())
    }

    /// The folder held, for the tests.
    #[cfg(test)]
    fn folder(&self) -> std::os::fd::BorrowedFd<'_> {
        self.folder.as_fd()
    }
}

/// `name` as a C string, if it is one plain name: not empty, `.` or `..`,
/// and without a separator.
fn beside(name: &OsStr) -> Result<CString, Error> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(only)), None) if only == name => c_name(name),
        _ => Err(Error::NotBeneath {
            path: PathBuf::from(name),
        }),
    }
}

/// Runs `call`, which returns 0 or -1 with `errno` set, again while a
/// signal interrupts it.
fn retried(name: &'static str, mut call: impl FnMut() -> c_int) -> Result<(), Error> {
    loop {
        if call() == 0 {
            return Ok(());
        }
        let source = io::Error::last_os_error();
        if source.kind() != io::ErrorKind::Interrupted {
            return Err(Error::Io { call: name, source });
        }
    }
}

/// The result of syncing a folder. Some file systems (VirtualBox shared
/// folders, some network ones) refuse to sync a folder with `EINVAL` or
/// `ENOTSUP`; the rename is then as durable as they make it.
fn synced(result: io::Result<()>) -> Result<(), Error> {
    match result {
        Err(source)
            if matches!(
                source.kind(),
                io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
            ) =>
        {
            Ok(())
        }
        result => result.map_err(|source| Error::Io {
            call: "fsync",
            source,
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use cargobay_sys::linux::libc::mkfifo;

    use super::super::open::hold_root;
    use super::*;

    /// A test's scratch folder, made anew under the system's temporary
    /// folder with a name no other run has, and removed when the test
    /// passes. Its `root` folder is the one held, and `outside` holds what
    /// must never change.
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
                "cargobay-platform-place-{test}-{}-{}",
                std::process::id(),
                since.as_nanos()
            ));
            fs::create_dir(&dir).expect("create a fresh test folder");
            // Canonical, as a held root's path must have no link in it.
            let scratch = Scratch(fs::canonicalize(&dir).expect("a canonical path"));
            scratch.write("root/a/b/file", "inside");
            scratch.write("outside/a/b/file", "outside");
            scratch.write("outside/file", "outside");
            scratch
        }

        fn at(&self, path: &str) -> PathBuf {
            self.0.join(path)
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.at(path);
            fs::create_dir_all(path.parent().expect("a file's folder"))
                .expect("make the file's folder");
            fs::write(&path, text).expect("write a test file");
        }

        fn read(&self, path: &str) -> String {
            fs::read_to_string(self.at(path)).expect("read a test file")
        }

        /// The place of `relative` beneath the `root` folder, held.
        fn place(&self, relative: &str) -> Place {
            let root = hold_root(&self.at("root")).expect("hold the root");
            place(&root, Path::new(relative)).expect("open the place")
        }

        /// Puts a symbolic link to `target` at `at`, where something else
        /// is, as another program would: the old one is moved aside first.
        fn swap_for_link(&self, at: &str, target: &str) {
            fs::rename(self.at(at), self.at(&format!("{at}.old"))).expect("move it aside");
            symlink(self.at(target), self.at(at)).expect("put a link at its name");
        }

        /// Puts a FIFO at `at`, where a file is.
        fn swap_for_fifo(&self, at: &str) {
            fs::rename(self.at(at), self.at(&format!("{at}.old"))).expect("move it aside");
            let path = CString::new(self.at(at).as_os_str().as_bytes()).expect("no NUL");
            // SAFETY: `path` is a C string that lives through the call.
            let made = unsafe { mkfifo(path.as_ptr(), 0o600) };
            assert_eq!(made, 0, "mkfifo: {}", io::Error::last_os_error());
        }
    }

    fn not_regular<T: std::fmt::Debug>(result: &Result<T, Error>, path: &str) -> bool {
        matches!(result, Err(Error::NotRegularFile { path: p }) if p == Path::new(path))
    }

    fn io_kind<T>(result: &Result<T, Error>) -> Option<(&'static str, io::ErrorKind)> {
        match result {
            Err(Error::Io { call, source }) => Some((call, source.kind())),
            _ => None,
        }
    }

    #[test]
    fn a_regular_file_is_looked_at_and_a_missing_one_is_none() {
        let scratch = Scratch::new("look");
        let place = scratch.place("a/b/file");
        let found = place.look().expect("look").expect("a file is there");
        let real = fs::metadata(scratch.at("root/a/b/file")).expect("its metadata");
        assert_eq!(found.id.inode, real.ino());
        assert_eq!(found.id.device, real.dev());
        assert_eq!(found.links, 1);
        assert_eq!(found.permissions, real.mode() & 0o7777);
        fs::remove_file(scratch.at("root/a/b/file")).expect("remove it");
        assert_eq!(place.look().expect("look"), None);
        // A place in the root itself.
        scratch.write("root/top", "top");
        assert!(scratch.place("top").look().expect("look").is_some());
    }

    #[test]
    fn a_link_a_fifo_or_a_folder_at_the_name_is_not_a_regular_file() {
        let scratch = Scratch::new("look-kinds");
        symlink(scratch.at("outside/file"), scratch.at("root/a/b/link")).expect("link");
        fs::create_dir(scratch.at("root/a/b/dir")).expect("mkdir");
        scratch.write("root/a/b/fifo", "");
        scratch.swap_for_fifo("root/a/b/fifo");
        let started = Instant::now();
        for name in ["link", "fifo", "dir"] {
            let path = format!("a/b/{name}");
            let place = scratch.place(&path);
            assert!(not_regular(&place.look(), &path), "{name}");
            assert!(not_regular(&place.open_to_write(), &path), "{name}");
        }
        // No open waited for the FIFO's reader, which never comes.
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(scratch.read("outside/file"), "outside");
    }

    #[test]
    fn a_link_or_a_file_on_the_way_and_a_path_not_plain_are_refused() {
        let scratch = Scratch::new("way");
        symlink(scratch.at("outside/a"), scratch.at("root/linked")).expect("link");
        scratch.write("root/plain", "");
        let root = hold_root(&scratch.at("root")).expect("hold the root");
        for (path, at) in [("linked/b/file", "linked"), ("plain/file", "plain")] {
            let found = place(&root, Path::new(path));
            assert!(
                matches!(&found, Err(Error::NotAFolder { path: p }) if p == Path::new(at)),
                "{path}: {found:?}"
            );
        }
        for path in [
            "",
            "/etc/passwd",
            "../outside/file",
            "a/../b/file",
            "./a/b/file",
        ] {
            let found = place(&root, Path::new(path));
            assert!(
                matches!(&found, Err(Error::NotBeneath { path: p }) if p == Path::new(path)),
                "{path}: {found:?}"
            );
        }
    }

    #[test]
    fn the_file_is_opened_to_write_in_place_and_a_missing_one_is_not_found() {
        let scratch = Scratch::new("write");
        let place = scratch.place("a/b/file");
        let mut file = place.open_to_write().expect("open it to write");
        file.write_all(b"IN").expect("write");
        drop(file);
        assert_eq!(
            scratch.read("root/a/b/file"),
            "INside",
            "written over, not cut"
        );
        fs::remove_file(scratch.at("root/a/b/file")).expect("remove it");
        let found = place.open_to_write();
        assert_eq!(io_kind(&found), Some(("openat", io::ErrorKind::NotFound)));
        assert!(!scratch.at("root/a/b/file").exists(), "nothing made");
    }

    #[test]
    fn a_file_the_user_may_not_write_is_refused_as_permission_denied() {
        let test = "a_file_the_user_may_not_write_is_refused_as_permission_denied";
        let scratch = Scratch::new("write-denied");
        let path = scratch.at("root/a/b/file");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).expect("chmod");
        if fs::OpenOptions::new().write(true).open(&path).is_ok() {
            let _ = writeln!(
                io::stderr(),
                "SKIPPED: {test}: this process may write a read-only file (root)"
            );
            return;
        }
        let found = scratch.place("a/b/file").open_to_write();
        assert_eq!(
            io_kind(&found),
            Some(("open", io::ErrorKind::PermissionDenied))
        );
    }

    /// Looks at `a/b/file` to write, lets `swap` change the files, then
    /// opens it to write.
    fn swapped_after_the_look(scratch: &Scratch, swap: impl FnOnce()) -> Result<File, Error> {
        let place = scratch.place("a/b/file");
        let looked = place.look_to_write().expect("look at a regular file");
        swap();
        place.write_looked(&looked)
    }

    #[test]
    fn a_link_a_fifo_or_another_file_put_at_the_name_after_the_look_is_not_written() {
        let scratch = Scratch::new("write-swap-link");
        let found = swapped_after_the_look(&scratch, || {
            scratch.swap_for_link("root/a/b/file", "outside/file");
        });
        assert!(not_regular(&found, "a/b/file"), "{found:?}");
        assert_eq!(scratch.read("outside/file"), "outside");

        let scratch = Scratch::new("write-swap-fifo");
        let started = Instant::now();
        let found = swapped_after_the_look(&scratch, || scratch.swap_for_fifo("root/a/b/file"));
        assert!(not_regular(&found, "a/b/file"), "{found:?}");
        assert!(started.elapsed() < Duration::from_secs(10), "it waited");

        let scratch = Scratch::new("write-swap-file");
        let found = swapped_after_the_look(&scratch, || {
            scratch.write("root/a/b/new", "another");
            fs::rename(scratch.at("root/a/b/new"), scratch.at("root/a/b/file")).expect("rename");
        });
        assert!(not_regular(&found, "a/b/file"), "{found:?}");
        assert_eq!(scratch.read("root/a/b/file"), "another");
    }

    #[test]
    fn a_new_file_beside_is_private_or_usual_and_never_made_over_a_name() {
        let scratch = Scratch::new("create");
        let place = scratch.place("a/b/file");
        let mode = |path: &str| fs::symlink_metadata(scratch.at(path)).expect("stat").mode();
        let mut private = place
            .create_beside(OsStr::new("private"), NewFile::Private)
            .expect("make a private file");
        private.write_all(b"new").expect("write");
        assert_eq!(mode("root/a/b/private") & 0o7777, 0o600);
        assert_eq!(scratch.read("root/a/b/private"), "new");
        place
            .create_beside(OsStr::new("usual"), NewFile::Usual)
            .expect("make a usual file");
        // `std` makes a new file with 0666 less the umask, as `Usual` does.
        File::create(scratch.at("root/a/b/by-std")).expect("make one with std");
        assert_eq!(
            mode("root/a/b/usual") & 0o7777,
            mode("root/a/b/by-std") & 0o7777
        );
        // Nothing at a name is ever replaced or followed.
        symlink(scratch.at("outside/new"), scratch.at("root/a/b/dangling")).expect("link");
        for name in ["file", "private", "dangling"] {
            let found = place.create_beside(OsStr::new(name), NewFile::Private);
            assert_eq!(
                io_kind(&found),
                Some(("openat", io::ErrorKind::AlreadyExists)),
                "{name}"
            );
        }
        assert_eq!(scratch.read("root/a/b/file"), "inside");
        assert!(
            !scratch.at("outside/new").exists(),
            "nothing made through the link"
        );
    }

    #[test]
    fn a_name_beside_must_be_one_plain_name() {
        let scratch = Scratch::new("beside");
        let place = scratch.place("a/b/file");
        for name in ["", ".", "..", "x/y", "x/", "/x", "../file"] {
            let refused = |found: Result<(), Error>| matches!(&found, Err(Error::NotBeneath { path }) if path == Path::new(name));
            let made = place
                .create_beside(OsStr::new(name), NewFile::Private)
                .map(drop);
            assert!(refused(made), "create {name:?}");
            assert!(
                refused(place.replace_with(OsStr::new(name))),
                "rename {name:?}"
            );
            assert!(
                refused(place.remove_beside(OsStr::new(name))),
                "remove {name:?}"
            );
        }
        assert_eq!(scratch.read("root/a/b/file"), "inside");
        assert_eq!(scratch.read("outside/file"), "outside");
    }

    #[test]
    fn a_file_beside_replaces_the_name_and_a_link_there_never_what_it_names() {
        let scratch = Scratch::new("replace");
        let place = scratch.place("a/b/file");
        scratch.write("root/a/b/temp", "new");
        place
            .replace_with(OsStr::new("temp"))
            .expect("rename over the file");
        assert_eq!(scratch.read("root/a/b/file"), "new");
        assert!(!scratch.at("root/a/b/temp").exists());
        // A link put at the name is replaced itself.
        scratch.swap_for_link("root/a/b/file", "outside/file");
        scratch.write("root/a/b/temp", "newer");
        place
            .replace_with(OsStr::new("temp"))
            .expect("rename over the link");
        let kind = fs::symlink_metadata(scratch.at("root/a/b/file")).expect("stat");
        assert!(kind.is_file(), "the link itself was replaced");
        assert_eq!(scratch.read("root/a/b/file"), "newer");
        assert_eq!(scratch.read("outside/file"), "outside");
        let found = place.replace_with(OsStr::new("absent"));
        assert_eq!(io_kind(&found), Some(("renameat", io::ErrorKind::NotFound)));
    }

    #[test]
    fn a_folder_held_stays_the_folder_when_a_link_takes_its_name() {
        let scratch = Scratch::new("held");
        let place = scratch.place("a/b/file");
        // Another program moves the file's folder aside and links its name
        // to a folder outside: every step stays in the folder held.
        scratch.swap_for_link("root/a/b", "outside/a/b");
        let mut temp = place
            .create_beside(OsStr::new("temp"), NewFile::Private)
            .expect("make a file beside");
        temp.write_all(b"new").expect("write");
        drop(temp);
        assert!(scratch.at("root/a/b.old/temp").exists());
        place.replace_with(OsStr::new("temp")).expect("rename");
        scratch.write("root/a/b.old/left", "");
        place.remove_beside(OsStr::new("left")).expect("remove");
        place.sync_folder().expect("sync");
        assert_eq!(scratch.read("root/a/b.old/file"), "new");
        assert!(!scratch.at("root/a/b.old/left").exists());
        assert_eq!(scratch.read("outside/a/b/file"), "outside");
        let outside: Vec<_> = fs::read_dir(scratch.at("outside/a/b"))
            .expect("list")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(outside, [OsStr::new("file")], "nothing made outside");
        // Written in place, it is the file in the folder held.
        let mut file = place.open_to_write().expect("open it to write");
        file.write_all(b"NEW").expect("write");
        drop(file);
        assert_eq!(scratch.read("root/a/b.old/file"), "NEW");
        assert_eq!(scratch.read("outside/a/b/file"), "outside");
    }

    #[test]
    fn a_name_beside_is_removed_and_a_link_itself() {
        let scratch = Scratch::new("remove");
        let place = scratch.place("a/b/file");
        scratch.write("root/a/b/temp", "");
        place.remove_beside(OsStr::new("temp")).expect("remove");
        assert!(!scratch.at("root/a/b/temp").exists());
        symlink(scratch.at("outside/file"), scratch.at("root/a/b/link")).expect("link");
        place
            .remove_beside(OsStr::new("link"))
            .expect("remove the link");
        assert!(fs::symlink_metadata(scratch.at("root/a/b/link")).is_err());
        assert_eq!(scratch.read("outside/file"), "outside");
        let found = place.remove_beside(OsStr::new("temp"));
        assert_eq!(io_kind(&found), Some(("unlinkat", io::ErrorKind::NotFound)));
    }

    #[test]
    fn a_folder_is_synced_and_one_that_cannot_be_read_is_skipped() {
        let scratch = Scratch::new("sync");
        let place = scratch.place("a/b/file");
        place.sync_folder().expect("sync");
        // Searchable and writable, as a save needs, but not readable.
        let b = scratch.at("root/a/b");
        fs::set_permissions(&b, fs::Permissions::from_mode(0o300)).expect("chmod");
        let unreadable = place.sync_folder();
        fs::set_permissions(&b, fs::Permissions::from_mode(0o755)).expect("chmod back");
        unreadable.expect("skipped");
        assert!(synced_ok(Err(io::ErrorKind::InvalidInput.into())));
        assert!(synced_ok(Err(io::ErrorKind::Unsupported.into())));
        let failed = synced(Err(io::Error::other("EIO")));
        assert_eq!(io_kind(&failed), Some(("fsync", io::ErrorKind::Other)));
    }

    fn synced_ok(result: io::Result<()>) -> bool {
        synced(result).is_ok()
    }

    #[test]
    fn the_folder_held_is_only_to_look_names_up_in_and_close_on_exec() {
        let test = "the_folder_held_is_only_to_look_names_up_in_and_close_on_exec";
        let scratch = Scratch::new("flags");
        for relative in ["a/b/file", "top"] {
            let place = scratch.place(relative);
            let path = format!("/proc/self/fdinfo/{}", place.folder().as_raw_fd());
            let Ok(info) = fs::read_to_string(&path) else {
                let _ = writeln!(
                    io::stderr(),
                    "SKIPPED: {test}: /proc is not mounted, so the flags cannot be read"
                );
                return;
            };
            let octal = info
                .lines()
                .find_map(|line| line.strip_prefix("flags:"))
                .expect("fdinfo has a flags: line");
            let flags = c_int::from_str_radix(octal.trim(), 8).expect("octal flags");
            let held = cargobay_sys::linux::libc::O_PATH | O_DIRECTORY | O_CLOEXEC;
            assert_eq!(flags & held, held, "{relative}");
        }
    }
}
