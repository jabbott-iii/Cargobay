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

//! Opening a regular file to read on Linux without following a link at
//! any name beneath a folder, and without waiting on a pipe or a device,
//! for [`file::open_beneath`](crate::file::open_beneath) and
//! [`file::open_regular`](crate::file::open_regular) (M4.17, ADR-0087,
//! ADR-0089), from a folder held open,
//! [`file::Root`](crate::file::Root) (M4.18, ADR-0091).
//!
//! New in Cargobay. An open takes four steps, each a function of its own
//! so that the tests can change the files between any two of them:
//!
//! 1. [`hold_root`], once, when the caller's folder opens: the root
//!    folder, each name of its path opened as [`enter`] opens a folder on
//!    the way, from `/` or the current folder, so it is held only to look
//!    names up in, and never through a link at any of its names
//!    (ADR-0092). Every open beneath it starts from this descriptor, never
//!    from the path again.
//! 2. [`enter`]: each folder on the way, opened by its name in the folder
//!    before it with `openat(2)` and `O_NOFOLLOW`, so that a link at any of
//!    their names is refused. Once open, a folder is the folder: a link
//!    put at its name later changes nothing.
//! 3. [`look`]: the file's own name, opened with `O_PATH` and
//!    `O_NOFOLLOW`. That opens neither a pipe nor a device, so their opens
//!    never wait or reach a driver, and the file's kind is checked first.
//! 4. [`read`]: the name opened again to read, with `O_NOFOLLOW`,
//!    `O_NONBLOCK` and `O_NOCTTY`, then checked to be the file [`look`]
//!    found. The two descriptors are open at once, so the file system
//!    cannot give the looked-at file's number to another one meanwhile,
//!    and equal device and inode numbers mean the same file. Something
//!    put at the name between [`look`] and this step is opened by it,
//!    without waiting, and refused before anything is read.
//!
//! `std` gives the open of `/` or the current folder that the first step
//! starts from (`OpenOptionsExt::custom_flags`), the metadata (`fstat` through `File::metadata`) and the closes (`OwnedFd`);
//! `cargobay-sys` gives `openat`, which `std` has only in its unstable
//! `std::fs::Dir`. [`open_regular`] follows links, so it needs no
//! `openat`: it takes steps 3 and 4 by the path, through `std`.

use std::ffi::{CString, OsStr};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

use core::ffi::{CStr, c_int};

use cargobay_sys::linux::libc::{
    ELOOP, ENOTDIR, ENXIO, O_CLOEXEC, O_CREAT, O_DIRECTORY, O_NOCTTY, O_NOFOLLOW, O_NONBLOCK,
    O_PATH, O_RDONLY, openat,
};

use crate::Error;

/// How a folder on the way is opened: only to look names up in, never
/// through a link at its name, and never anything but a folder.
const FOLDER: c_int = O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC;

/// How the file's own name is first opened: only to read its metadata,
/// never through a link, which opens the link itself instead.
pub(super) const LOOK: c_int = O_PATH | O_NOFOLLOW | O_CLOEXEC;

/// How the file is opened to read: never through a link ([`ELOOP`]),
/// never waiting for a pipe's writer, and never taking a terminal as the
/// process's own.
const READ: c_int = O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_NOCTTY | O_CLOEXEC;

/// A folder held open to look names up in: the backend of
/// [`file::Root`](crate::file::Root).
#[derive(Debug)]
pub(crate) struct Root {
    pub(super) folder: OwnedFd,
}

/// Holds the folder at `path` open: each of its names opened as
/// [`enter`] opens a folder on the way, from `/` for an absolute path or
/// the current folder for a relative one, so a link at any name is refused
/// (ADR-0092).
pub(crate) fn hold_root(path: &Path) -> Result<Root, Error> {
    let not_found = || Error::Io {
        call: "open",
        source: io::Error::from(io::ErrorKind::NotFound),
    };
    if path.as_os_str().is_empty() {
        return Err(not_found());
    }
    let start = if path.has_root() {
        Path::new("/")
    } else {
        Path::new(".")
    };
    let mut names = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => names.push(name),
            Component::ParentDir => names.push(OsStr::new("..")),
            // The start, which `start` is, and a `.` in front.
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
        }
    }
    let start = OpenOptions::new()
        .read(true)
        .custom_flags(FOLDER)
        .open(start)
        .map(OwnedFd::from)
        .map_err(|source| Error::Io {
            call: "open",
            source,
        })?;
    let folder = match enter(start.as_fd(), &names) {
        Ok(Some(folder)) => folder,
        Ok(None) => start,
        Err(Error::NotAFolder { path: reached }) if path.has_root() => {
            return Err(Error::NotAFolder {
                path: Path::new("/").join(reached),
            });
        }
        Err(error) => return Err(error),
    };
    Ok(Root { folder })
}

/// Opens the regular file at `relative` beneath the held folder `root` to
/// read.
pub(crate) fn open_beneath(root: &Root, relative: &Path) -> Result<File, Error> {
    let (folders, name) = names(relative)?;
    let entered = enter(root.folder.as_fd(), &folders)?;
    let folder = entered.as_ref().map_or(root.folder.as_fd(), AsFd::as_fd);
    let looked = look(folder, name, relative)?;
    read(folder, name, &looked, relative)
}

/// Opens the regular file at `path` to read, following links.
pub(crate) fn open_regular(path: &Path) -> Result<File, Error> {
    let looked = look_by_path(path)?;
    read_by_path(path, &looked)
}

/// The names of the folders on the way to the file and the file's own,
/// if `relative` is a plain relative path: one or more names, none of
/// them `.` or `..`, and no root.
pub(super) fn names(relative: &Path) -> Result<(Vec<&OsStr>, &OsStr), Error> {
    let mut names = Vec::new();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(Error::NotBeneath {
                path: relative.to_path_buf(),
            });
        };
        names.push(name);
    }
    let Some(name) = names.pop() else {
        return Err(Error::NotBeneath {
            path: relative.to_path_buf(),
        });
    };
    Ok((names, name))
}

/// The last of `folders`, each opened by its name in the one before it,
/// the first in `root`; `None` when there are none, and the file lies in
/// `root` itself.
pub(super) fn enter(root: BorrowedFd<'_>, folders: &[&OsStr]) -> Result<Option<OwnedFd>, Error> {
    let mut entered: Option<OwnedFd> = None;
    let mut reached = PathBuf::new();
    for name in folders {
        reached.push(name);
        let folder = entered.as_ref().map_or(root, AsFd::as_fd);
        let next = match open_at(folder, &c_name(name)?, FOLDER) {
            Ok(next) => next,
            // A link, a file or anything else that is not a folder.
            Err(error) if matches!(error.raw_os_error(), Some(ENOTDIR | ELOOP)) => {
                return Err(Error::NotAFolder { path: reached });
            }
            Err(source) => {
                return Err(Error::Io {
                    call: "openat",
                    source,
                });
            }
        };
        entered = Some(next);
    }
    Ok(entered)
}

/// The file [`look`] found: its metadata, and the descriptor that holds
/// it, so that its inode number stays its own until [`read`] compares.
pub(super) struct Looked {
    _held: File,
    pub(super) metadata: fs::Metadata,
}

/// Opens `name` in `folder` only to read its metadata, and checks that it
/// is a regular file.
fn look(folder: BorrowedFd<'_>, name: &OsStr, path: &Path) -> Result<Looked, Error> {
    let held = open_at(folder, &c_name(name)?, LOOK).map_err(|source| Error::Io {
        call: "openat",
        source,
    })?;
    looked(File::from(held), path)
}

/// Opens `name` in `folder` to read, and checks that it is the file
/// `looked` holds.
fn read(folder: BorrowedFd<'_>, name: &OsStr, looked: &Looked, path: &Path) -> Result<File, Error> {
    match open_at(folder, &c_name(name)?, READ) {
        Ok(opened) => same(File::from(opened), looked, path),
        Err(source) => Err(refused(source, path)),
    }
}

/// [`look`] by the whole path, links followed, through `std`.
fn look_by_path(path: &Path) -> Result<Looked, Error> {
    let held = OpenOptions::new()
        .read(true)
        .custom_flags(O_PATH)
        .open(path)
        .map_err(|source| Error::Io {
            call: "open",
            source,
        })?;
    looked(held, path)
}

/// [`read`] by the whole path, links followed, through `std`.
fn read_by_path(path: &Path, looked: &Looked) -> Result<File, Error> {
    match OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK | O_NOCTTY)
        .open(path)
    {
        Ok(opened) => same(opened, looked, path),
        Err(source) => Err(refused(source, path)),
    }
}

/// `held`'s metadata, if it is a regular file's.
pub(super) fn looked(held: File, path: &Path) -> Result<Looked, Error> {
    let metadata = held.metadata().map_err(|source| Error::Io {
        call: "fstat",
        source,
    })?;
    if !metadata.is_file() {
        return Err(not_regular(path));
    }
    Ok(Looked {
        _held: held,
        metadata,
    })
}

/// `opened`, if it is the regular file `looked` holds.
pub(super) fn same(opened: File, looked: &Looked, path: &Path) -> Result<File, Error> {
    let metadata = opened.metadata().map_err(|source| Error::Io {
        call: "fstat",
        source,
    })?;
    let id = |found: &fs::Metadata| (found.dev(), found.ino());
    if !metadata.is_file() || id(&metadata) != id(&looked.metadata) {
        return Err(not_regular(path));
    }
    Ok(opened)
}

/// The error of an open to read: a link where none is followed
/// ([`ELOOP`]) or a socket or a device with no driver ([`ENXIO`]) put at
/// the name since it was looked at is not a regular file.
pub(super) fn refused(source: io::Error, path: &Path) -> Error {
    match source.raw_os_error() {
        Some(ELOOP | ENXIO) => not_regular(path),
        _ => Error::Io {
            call: "open",
            source,
        },
    }
}

fn not_regular(path: &Path) -> Error {
    Error::NotRegularFile {
        path: path.to_path_buf(),
    }
}

/// `name` as a C string, or an error if it holds a NUL byte, which no
/// file's name can.
pub(super) fn c_name(name: &OsStr) -> Result<CString, Error> {
    CString::new(name.as_bytes()).map_err(|_| Error::Io {
        call: "openat",
        source: io::Error::from(io::ErrorKind::InvalidInput),
    })
}

/// Opens `name` in `folder` with `flags`, again while a signal interrupts
/// it.
///
/// `flags` that hold `O_CREAT` are refused with
/// [`io::ErrorKind::InvalidInput`] before any call, since `openat` would
/// read a mode this three-argument call does not pass: `place`, which
/// makes files, passes the mode itself (M4.20's security review).
pub(super) fn open_at(folder: BorrowedFd<'_>, name: &CStr, flags: c_int) -> io::Result<OwnedFd> {
    if flags & O_CREAT != 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    loop {
        // SAFETY: `name` is a C string that lives through the call, the
        // borrow holds `folder` open, and `flags` holds no `O_CREAT`,
        // checked above, and no `O_TMPFILE`, which `sys` does not declare
        // and no caller passes, so `openat` reads no mode.
        let fd = unsafe { openat(folder.as_raw_fd(), name.as_ptr(), flags) };
        if fd >= 0 {
            // SAFETY: `openat` succeeded, so `fd` is an open descriptor
            // that nothing else owns or closes.
            return Ok(unsafe { OwnedFd::from_raw_fd(fd) });
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::os::unix::fs::symlink;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use cargobay_sys::linux::libc::mkfifo;

    use super::*;

    /// A test's scratch folder, made anew under the system's temporary
    /// folder with a name no other run has, and removed when the test
    /// passes; a failing test leaves it behind. Its `root` folder is the
    /// one opened beneath, and `outside` holds what must never be read.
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
                "cargobay-platform-open-{test}-{}-{}",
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

        fn root(&self) -> PathBuf {
            self.0.join("root")
        }

        /// The `root` folder, held open.
        fn held(&self) -> Root {
            hold_root(&self.root()).expect("hold the root")
        }

        fn at(&self, path: &str) -> PathBuf {
            self.0.join(path)
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.at(path);
            fs::create_dir_all(path.parent().expect("a file's folder"))
                .expect("make the file's folder");
            File::create(&path)
                .and_then(|mut file| file.write_all(text.as_bytes()))
                .expect("write a test file");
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

    fn text(mut file: File) -> String {
        let mut text = String::new();
        file.read_to_string(&mut text).expect("read the file");
        text
    }

    fn is_not_regular(result: &Result<File, Error>, path: &str) -> bool {
        matches!(result, Err(Error::NotRegularFile { path: p }) if p == Path::new(path))
    }

    fn not_found(result: &Result<impl std::fmt::Debug, Error>) -> bool {
        matches!(
            result,
            Err(Error::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound
        )
    }

    #[test]
    fn a_file_beneath_the_root_is_opened_and_read() {
        let scratch = Scratch::new("read");
        scratch.write("root/top", "top");
        let root = scratch.held();
        let opened = open_beneath(&root, Path::new("a/b/file")).expect("open it");
        assert_eq!(text(opened), "inside");
        let opened = open_beneath(&root, Path::new("top")).expect("open it");
        assert_eq!(text(opened), "top");
        // A doubled slash names the same file.
        let opened = open_beneath(&root, Path::new("a//b/file")).expect("open it");
        assert_eq!(text(opened), "inside");
    }

    #[test]
    fn a_missing_file_or_folder_is_not_found() {
        let scratch = Scratch::new("missing");
        let root = scratch.held();
        assert!(not_found(&open_beneath(&root, Path::new("a/b/absent"))));
        assert!(not_found(&open_beneath(&root, Path::new("a/absent/file"))));
        assert!(not_found(&hold_root(&scratch.at("absent"))));
        assert!(not_found(&open_regular(&scratch.at("root/absent"))));
    }

    #[test]
    fn a_root_that_is_not_a_folder_is_refused() {
        let scratch = Scratch::new("root-file");
        let file = scratch.at("root/a/b/file");
        let found = hold_root(&file);
        assert!(
            matches!(&found, Err(Error::NotAFolder { path }) if *path == file),
            "{found:?}"
        );
    }

    #[test]
    fn a_link_at_any_name_of_the_root_s_path_is_refused() {
        let scratch = Scratch::new("root-link");
        let link = scratch.at("link");
        symlink(scratch.root(), &link).expect("link");
        // At the root's own name, and on the way to it (ADR-0092).
        for path in [
            link.clone(),
            link.join("a"),
            link.join("a/b"),
            // A trailing `/` or `.` names the same link.
            PathBuf::from(format!("{}/", link.display())),
            PathBuf::from(format!("{}/.", link.display())),
        ] {
            let found = hold_root(&path);
            assert!(
                matches!(&found, Err(Error::NotAFolder { path: at }) if *at == link),
                "{}: {found:?}",
                path.display()
            );
        }
    }

    #[test]
    fn a_root_s_path_may_go_up_be_relative_or_be_the_system_s_root() {
        let scratch = Scratch::new("root-forms");
        let root = hold_root(&scratch.at("root/a/..")).expect("hold it");
        let opened = open_beneath(&root, Path::new("a/b/file")).expect("open it");
        assert_eq!(text(opened), "inside");
        // From the current folder, which is the crate's own for its tests.
        let root = hold_root(Path::new("src/linux")).expect("hold a relative path");
        let opened = open_beneath(&root, Path::new("open.rs")).expect("open it");
        assert!(text(opened).contains("fn hold_root"), "this file");
        let root = hold_root(Path::new("./src")).expect("hold a path from `.`");
        assert!(open_beneath(&root, Path::new("lib.rs")).is_ok());
        hold_root(Path::new("/")).expect("hold the system's root");
        let found = hold_root(Path::new(""));
        assert!(
            matches!(&found, Err(Error::Io { call: "open", source })
                if source.kind() == io::ErrorKind::NotFound),
            "{found:?}"
        );
        // A name holding a NUL byte, which no folder's can.
        let found = hold_root(Path::new(OsStr::from_bytes(b"/tmp\0x")));
        assert!(
            matches!(&found, Err(Error::Io { call: "openat", source })
                if source.kind() == io::ErrorKind::InvalidInput),
            "{found:?}"
        );
    }

    #[test]
    fn a_root_held_open_stays_the_folder_when_a_link_takes_its_name() {
        let scratch = Scratch::new("held-root");
        let root = scratch.held();
        // Another program moves the whole folder aside and links its name
        // to a folder outside (ADR-0090).
        scratch.swap_for_link("root", "outside");
        let opened = open_beneath(&root, Path::new("a/b/file")).expect("open it");
        assert_eq!(text(opened), "inside");
        // A file only the folder outside has is not there.
        assert!(not_found(&open_beneath(&root, Path::new("file"))));
    }

    #[test]
    fn nothing_is_found_beneath_a_root_deleted_while_held() {
        let scratch = Scratch::new("held-gone");
        scratch.write("root/top", "top");
        let root = scratch.held();
        fs::remove_dir_all(scratch.root()).expect("delete the folder");
        // Another folder takes its name, as it would after a delete.
        scratch.write("root/top", "another");
        assert!(not_found(&open_beneath(&root, Path::new("top"))));
        assert!(not_found(&open_beneath(&root, Path::new("a/b/file"))));
    }

    #[test]
    fn a_path_that_is_not_plain_and_relative_is_not_beneath() {
        let scratch = Scratch::new("plain");
        let root = scratch.held();
        for path in [
            "",
            "/etc/passwd",
            "../outside/file",
            "a/../../outside/file",
            "./a/b/file",
        ] {
            let found = open_beneath(&root, Path::new(path));
            assert!(
                matches!(&found, Err(Error::NotBeneath { path: p }) if p == Path::new(path)),
                "{path}: {found:?}"
            );
        }
        let found = open_beneath(&root, Path::new(OsStr::from_bytes(b"a/b\0/file")));
        assert!(
            matches!(&found, Err(Error::Io { call: "openat", source })
                if source.kind() == io::ErrorKind::InvalidInput),
            "{found:?}"
        );
    }

    #[test]
    fn a_link_at_the_file_s_name_is_not_a_regular_file() {
        let scratch = Scratch::new("file-link");
        symlink(scratch.at("outside/file"), scratch.at("root/a/b/link")).expect("link");
        symlink("file", scratch.at("root/a/b/near")).expect("link");
        let root = scratch.held();
        let found = open_beneath(&root, Path::new("a/b/link"));
        assert!(is_not_regular(&found, "a/b/link"), "{found:?}");
        // Even one to a file beside it.
        let found = open_beneath(&root, Path::new("a/b/near"));
        assert!(is_not_regular(&found, "a/b/near"), "{found:?}");
    }

    #[test]
    fn a_link_or_a_file_where_a_folder_is_on_the_way_is_not_a_folder() {
        let scratch = Scratch::new("folder-link");
        symlink(scratch.at("outside/a"), scratch.at("root/linked")).expect("link");
        scratch.write("root/plain", "");
        let root = scratch.held();
        let found = open_beneath(&root, Path::new("linked/b/file"));
        assert!(
            matches!(&found, Err(Error::NotAFolder { path }) if path == Path::new("linked")),
            "{found:?}"
        );
        let found = open_beneath(&root, Path::new("plain/file"));
        assert!(
            matches!(&found, Err(Error::NotAFolder { path }) if path == Path::new("plain")),
            "{found:?}"
        );
        // A link deeper down names the folders down to it.
        symlink(scratch.at("outside/a/b"), scratch.at("root/a/deep")).expect("link");
        let found = open_beneath(&root, Path::new("a/deep/file"));
        assert!(
            matches!(&found, Err(Error::NotAFolder { path }) if path == Path::new("a/deep")),
            "{found:?}"
        );
    }

    #[test]
    fn a_folder_a_fifo_or_a_socket_at_the_file_s_name_is_not_read() {
        let scratch = Scratch::new("kinds");
        scratch.swap_for_fifo("root/a/b/file");
        let _listener = std::os::unix::net::UnixListener::bind(scratch.at("root/a/socket"))
            .expect("make a socket");
        let root = scratch.held();
        // No writer ever opens the FIFO, so an open that waited for one
        // would never return.
        let found = open_beneath(&root, Path::new("a/b/file"));
        assert!(is_not_regular(&found, "a/b/file"), "{found:?}");
        let found = open_beneath(&root, Path::new("a/socket"));
        assert!(is_not_regular(&found, "a/socket"), "{found:?}");
        let found = open_beneath(&root, Path::new("a/b"));
        assert!(is_not_regular(&found, "a/b"), "{found:?}");
        let found = open_regular(&scratch.at("root/a/b/file"));
        assert!(
            matches!(&found, Err(Error::NotRegularFile { path }) if *path == scratch.at("root/a/b/file")),
            "{found:?}"
        );
        let found = open_regular(&scratch.at("root/a"));
        assert!(
            matches!(&found, Err(Error::NotRegularFile { .. })),
            "{found:?}"
        );
    }

    #[test]
    fn a_folder_held_open_stays_the_folder_when_a_link_takes_its_name() {
        let scratch = Scratch::new("held-folder");
        let (folders, name) = names(Path::new("a/b/file")).expect("plain");
        let root = scratch.held();
        let b = enter(root.folder.as_fd(), &folders)
            .expect("enter")
            .expect("two folders on the way");
        // The folders on the way are open: another program now moves them
        // aside and links their names outside.
        scratch.swap_for_link("root/a", "outside/a");
        let looked = look(b.as_fd(), name, Path::new("a/b/file")).expect("look");
        let opened = read(b.as_fd(), name, &looked, Path::new("a/b/file")).expect("read");
        assert_eq!(text(opened), "inside");
        // Opened again, the link is refused.
        let found = open_beneath(&root, Path::new("a/b/file"));
        assert!(
            matches!(&found, Err(Error::NotAFolder { path }) if path == Path::new("a")),
            "{found:?}"
        );
    }

    #[test]
    fn a_folder_swapped_for_a_link_before_it_is_entered_is_refused() {
        let scratch = Scratch::new("swap-folder");
        let (folders, _) = names(Path::new("a/b/file")).expect("plain");
        let root = scratch.held();
        // Swapped between the root's open and the first folder's.
        scratch.swap_for_link("root/a/b", "outside/a/b");
        let found = enter(root.folder.as_fd(), &folders);
        assert!(
            matches!(&found, Err(Error::NotAFolder { path }) if path == Path::new("a/b")),
            "{found:?}"
        );
    }

    /// Looks at `a/b/file`, lets `swap` change the files, then reads.
    fn swapped_after_the_look(scratch: &Scratch, swap: impl FnOnce()) -> Result<File, Error> {
        let path = Path::new("a/b/file");
        let (folders, name) = names(path).expect("plain");
        let root = scratch.held();
        let b = enter(root.folder.as_fd(), &folders)
            .expect("enter")
            .expect("two folders on the way");
        let looked = look(b.as_fd(), name, path).expect("look at a regular file");
        swap();
        read(b.as_fd(), name, &looked, path)
    }

    #[test]
    fn a_link_put_at_the_file_s_name_after_the_look_is_refused() {
        let scratch = Scratch::new("swap-link");
        let found = swapped_after_the_look(&scratch, || {
            scratch.swap_for_link("root/a/b/file", "outside/file");
        });
        assert!(is_not_regular(&found, "a/b/file"), "{found:?}");
    }

    #[test]
    fn a_fifo_put_at_the_file_s_name_after_the_look_is_refused_without_waiting() {
        let scratch = Scratch::new("swap-fifo");
        let started = Instant::now();
        let found = swapped_after_the_look(&scratch, || scratch.swap_for_fifo("root/a/b/file"));
        assert!(is_not_regular(&found, "a/b/file"), "{found:?}");
        // It returned; no writer ever came.
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_socket_put_at_the_file_s_name_after_the_look_is_refused() {
        let scratch = Scratch::new("swap-socket");
        let mut listener = None;
        let found = swapped_after_the_look(&scratch, || {
            fs::rename(scratch.at("root/a/b/file"), scratch.at("root/a/b/old")).expect("move");
            listener = Some(
                std::os::unix::net::UnixListener::bind(scratch.at("root/a/b/file"))
                    .expect("make a socket"),
            );
        });
        assert!(is_not_regular(&found, "a/b/file"), "{found:?}");
    }

    #[test]
    fn another_regular_file_put_at_the_name_after_the_look_is_refused() {
        let scratch = Scratch::new("swap-file");
        let found = swapped_after_the_look(&scratch, || {
            scratch.write("root/a/b/new", "another");
            fs::rename(scratch.at("root/a/b/new"), scratch.at("root/a/b/file")).expect("rename");
        });
        assert!(is_not_regular(&found, "a/b/file"), "{found:?}");
    }

    #[test]
    fn a_file_removed_after_the_look_is_not_found() {
        let scratch = Scratch::new("swap-gone");
        let found = swapped_after_the_look(&scratch, || {
            fs::remove_file(scratch.at("root/a/b/file")).expect("remove");
        });
        assert!(not_found(&found), "{found:?}");
    }

    #[test]
    fn the_file_opened_to_read_is_non_blocking_and_close_on_exec() {
        let scratch = Scratch::new("flags");
        let opened = open_beneath(&scratch.held(), Path::new("a/b/file")).expect("open it");
        let path = format!("/proc/self/fdinfo/{}", opened.as_raw_fd());
        let Ok(info) = fs::read_to_string(&path) else {
            let _ = writeln!(
                io::stderr(),
                "SKIPPED: the_file_opened_to_read_is_non_blocking_and_close_on_exec: \
                 /proc is not mounted, so the flags cannot be read"
            );
            return;
        };
        let octal = info
            .lines()
            .find_map(|line| line.strip_prefix("flags:"))
            .expect("fdinfo has a flags: line");
        let flags = c_int::from_str_radix(octal.trim(), 8).expect("octal flags");
        assert_eq!(flags & (O_NONBLOCK | O_CLOEXEC), O_NONBLOCK | O_CLOEXEC);
        assert_eq!(flags & 0o3, O_RDONLY);
    }

    #[test]
    fn the_root_is_held_only_to_look_names_up_in_and_close_on_exec() {
        let scratch = Scratch::new("root-flags");
        let root = scratch.held();
        let path = format!("/proc/self/fdinfo/{}", root.folder.as_raw_fd());
        let Ok(info) = fs::read_to_string(&path) else {
            let _ = writeln!(
                io::stderr(),
                "SKIPPED: the_root_is_held_only_to_look_names_up_in_and_close_on_exec: \
                 /proc is not mounted, so the flags cannot be read"
            );
            return;
        };
        let octal = info
            .lines()
            .find_map(|line| line.strip_prefix("flags:"))
            .expect("fdinfo has a flags: line");
        let flags = c_int::from_str_radix(octal.trim(), 8).expect("octal flags");
        let held = O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC;
        assert_eq!(flags & held, held);
    }

    /// M4.20's security review: `open_at` passes no mode, so it refuses
    /// `O_CREAT` before any call, and makes nothing.
    #[test]
    fn open_at_refuses_o_creat_and_makes_nothing() {
        let scratch = Scratch::new("open-at-creat");
        let root = scratch.held();
        let name = c_name(OsStr::new("made")).expect("a name");
        let flags = cargobay_sys::linux::libc::O_WRONLY | O_CREAT | O_CLOEXEC;
        let refused = open_at(root.folder.as_fd(), &name, flags);
        assert_eq!(
            refused.map(drop).map_err(|error| error.kind()),
            Err(io::ErrorKind::InvalidInput)
        );
        assert!(!scratch.at("root/made").exists(), "nothing made");
    }

    #[test]
    fn the_user_s_own_file_is_opened_through_a_link_at_any_name() {
        let scratch = Scratch::new("follow");
        symlink(scratch.at("root/a/b/file"), scratch.at("root/link")).expect("link");
        symlink(scratch.at("root/a"), scratch.at("root/folder-link")).expect("link");
        let opened = open_regular(&scratch.at("root/link")).expect("open through the link");
        assert_eq!(text(opened), "inside");
        let opened = open_regular(&scratch.at("root/folder-link/b/file")).expect("open");
        assert_eq!(text(opened), "inside");
    }

    #[test]
    fn the_user_s_own_file_swapped_after_the_look_is_refused_without_waiting() {
        let scratch = Scratch::new("follow-swap");
        let path = scratch.at("root/a/b/file");
        let looked = look_by_path(&path).expect("look");
        scratch.swap_for_fifo("root/a/b/file");
        let found = read_by_path(&path, &looked);
        assert!(
            matches!(&found, Err(Error::NotRegularFile { path: p }) if *p == path),
            "{found:?}"
        );
        // A link turned to another regular file after the look reaches
        // another file.
        fs::remove_file(&path).expect("remove the FIFO");
        symlink(scratch.at("root/a/b/file.old"), &path).expect("link to the file");
        let looked = look_by_path(&path).expect("look through the link");
        fs::remove_file(&path).expect("remove the link");
        symlink(scratch.at("outside/file"), &path).expect("link elsewhere");
        let found = read_by_path(&path, &looked);
        assert!(
            matches!(&found, Err(Error::NotRegularFile { path: p }) if *p == path),
            "{found:?}"
        );
    }
}
