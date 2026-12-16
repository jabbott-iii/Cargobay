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

//! Reading the files this crate reads: ignore files, settings, the
//! session, the trust store and the files a project search reads, each a
//! regular file of bounded size.
//!
//! New in Cargobay (M4.7, ADR-0067). Since M4.17 every read here opens its
//! file through `platform::file`, which refuses a symbolic link at every
//! name beneath a folder's root and never waits on a pipe, so that no
//! program changing the folder meanwhile can make one of these reads
//! leave it through a link or hang (ADR-0087, ADR-0089). Since M4.18 a
//! read beneath a folder starts from the root the [`Folder`] holds open,
//! never from the root's path, so swapping the whole root cannot make a
//! read come from another folder either (ADR-0091, ADR-0092). A buffer
//! loads through `buffers` instead, which opens its file the same way,
//! beneath its folder's held root (M4.19), and decodes it with
//! `text::file`.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use cargobay_platform::file;

use crate::WorkspaceError;
use crate::folder::Folder;

/// How the names on the way to a file are treated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Links<'a> {
    /// Followed at every name, as for the user's own files (the settings,
    /// the session, the trust store), which dotfile managers often link.
    /// A pipe is still never waited on, and only a regular file is read.
    Follow,
    /// Refused at every name beneath the root of the folder the file lies
    /// in, starting from the root it holds open: a link at the file's own
    /// name is [`WorkspaceError::NotRegularFile`], as Git reads a
    /// `.gitignore`, and one on its way is [`WorkspaceError::NotBrowsable`].
    Beneath(&'a Folder),
}

/// The bytes of `path`, or `None` if there is no file there.
///
/// The file must be a regular file, checked in a way that opens no pipe
/// or device before it is opened to read without waiting (opening a pipe
/// can wait forever), and again on the file opened
/// ([`file::open_beneath`], [`file::open_regular`]), before anything is
/// read from it. It is read up to one byte past `max_bytes`,
/// whatever its metadata says, so a file that grows is caught too; one
/// whose metadata says it is larger is not read at all.
///
/// On a system without `platform`'s opens (every system but Linux, until
/// M11.8 and M12.2), where a [`Folder`] holds no root, it reads as it did
/// before M4.17: it checks the name, then opens it by name, so another
/// program can put a link or a pipe at a name between the two (ADR-0087).
///
/// It blocks on the file system, so call it on a worker.
///
/// # Errors
///
/// [`WorkspaceError::NotRegularFile`] for a file that is not a regular
/// one, or a link at its name with [`Links::Beneath`];
/// [`WorkspaceError::NotBrowsable`] with [`Links::Beneath`] for a link or
/// something else that is not a folder on the way to it, naming the
/// folders down to it, or a `path` that is not beneath the root;
/// [`WorkspaceError::TooLarge`] past `max_bytes`; and
/// [`WorkspaceError::Read`] for any other error but a missing file or
/// folder.
pub(crate) fn bounded(
    path: &Path,
    max_bytes: u64,
    links: Links<'_>,
) -> Result<Option<Vec<u8>>, WorkspaceError> {
    let opened = match links {
        Links::Follow => file::open_regular(path),
        Links::Beneath(folder) => {
            let relative = beneath(folder.root(), path)?;
            match folder.held() {
                Some(root) => file::open_beneath(root, relative),
                None => return by_name(path, max_bytes, links),
            }
        }
    };
    match opened {
        Ok(file) => read(file, path, max_bytes).map(Some),
        Err(cargobay_platform::Error::Unsupported { .. }) => by_name(path, max_bytes, links),
        Err(error) => refused(error, path),
    }
}

/// `path` relative to `root`, refused with [`WorkspaceError::NotBrowsable`]
/// unless it is a plain relative path beneath it, before either reader
/// runs, so that both refuse the same paths.
fn beneath<'p>(root: &Path, path: &'p Path) -> Result<&'p Path, WorkspaceError> {
    let not_beneath = || WorkspaceError::NotBrowsable {
        path: path.to_path_buf(),
    };
    let relative = path.strip_prefix(root).map_err(|_| not_beneath())?;
    let mut names = relative.components().peekable();
    let plain = names.peek().is_some() && names.all(|name| matches!(name, Component::Normal(_)));
    if plain {
        Ok(relative)
    } else {
        Err(not_beneath())
    }
}

/// What a refused open means here: a missing file is no file.
fn refused(
    error: cargobay_platform::Error,
    path: &Path,
) -> Result<Option<Vec<u8>>, WorkspaceError> {
    use cargobay_platform::Error;
    match error {
        Error::Io { source, .. } if source.kind() == io::ErrorKind::NotFound => Ok(None),
        Error::NotRegularFile { .. } => Err(WorkspaceError::NotRegularFile {
            path: path.to_path_buf(),
        }),
        Error::NotAFolder { path } | Error::NotBeneath { path } => {
            Err(WorkspaceError::NotBrowsable { path })
        }
        Error::Io { source, .. } => Err(WorkspaceError::Read {
            path: path.to_path_buf(),
            source,
        }),
        other => Err(WorkspaceError::Read {
            path: path.to_path_buf(),
            source: io::Error::other(other),
        }),
    }
}

/// Reads the open `file` at `path` if it holds at most `max_bytes`.
fn read(file: File, path: &Path, max_bytes: u64) -> Result<Vec<u8>, WorkspaceError> {
    let read = |source| WorkspaceError::Read {
        path: path.to_path_buf(),
        source,
    };
    let too_large = || WorkspaceError::TooLarge {
        path: path.to_path_buf(),
        limit: max_bytes,
    };
    if file.metadata().map_err(read)?.len() > max_bytes {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(read)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max_bytes {
        return Err(too_large());
    }
    Ok(bytes)
}

/// [`bounded`] on a system without `platform`'s opens: the name, and with
/// [`Links::Beneath`] each folder on the way, is checked, then opened by
/// name, and the file opened checked again.
fn by_name(
    path: &Path,
    max_bytes: u64,
    links: Links<'_>,
) -> Result<Option<Vec<u8>>, WorkspaceError> {
    let read_error = |source| WorkspaceError::Read {
        path: path.to_path_buf(),
        source,
    };
    if let Links::Beneath(folder) = links
        && !folders_by_name(folder.root(), path)?
    {
        return Ok(None);
    }
    let metadata = match links {
        Links::Follow => fs::metadata(path),
        Links::Beneath(_) => fs::symlink_metadata(path),
    };
    let metadata = match metadata {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(read_error(error)),
    };
    if !metadata.is_file() {
        return Err(WorkspaceError::NotRegularFile {
            path: path.to_path_buf(),
        });
    }
    let file = match File::open(path) {
        Ok(file) => file,
        // Removed between the two looks: as if it had never been there.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(read_error(error)),
    };
    if !file.metadata().map_err(read_error)?.is_file() {
        return Err(WorkspaceError::NotRegularFile {
            path: path.to_path_buf(),
        });
    }
    read(file, path, max_bytes).map(Some)
}

/// Checks each folder from `root` down to `path` by its name, as
/// [`by_name`] reads: `false` if one is missing, and
/// [`WorkspaceError::NotBrowsable`], naming the folders down to it, for a
/// link or something else that is not a folder, as `platform`'s opens
/// refuse them.
fn folders_by_name(root: &Path, path: &Path) -> Result<bool, WorkspaceError> {
    let relative = beneath(root, path)?;
    let mut folder = PathBuf::new();
    for name in relative.parent().into_iter().flat_map(Path::components) {
        folder.push(name);
        match fs::symlink_metadata(root.join(&folder)) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(WorkspaceError::NotBrowsable { path: folder }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(source) => {
                return Err(WorkspaceError::Read {
                    path: path.to_path_buf(),
                    source,
                });
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::path::PathBuf;

    use super::*;

    /// [`bounded`], or [`by_name`], which other systems read with.
    type Reader = fn(&Path, u64, Links<'_>) -> Result<Option<Vec<u8>>, WorkspaceError>;

    /// A fresh folder for one test, removed when the test passes.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir =
                std::env::temp_dir().join(format!("cargobay-read-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("root/sub")).unwrap();
            fs::create_dir_all(dir.join("outside")).unwrap();
            fs::write(dir.join("outside/secret"), b"secret").unwrap();
            Scratch(dir)
        }

        /// The `root` folder, opened, and its canonical path, which the
        /// paths read beneath it start with.
        fn folder(&self) -> (Folder, PathBuf) {
            let folder = Folder::open(self.0.join("root")).unwrap();
            let root = folder.root().to_path_buf();
            (folder, root)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }

    /// Makes a symbolic link at `at` to `target`, or says why it cannot.
    fn link(test: &str, target: &Path, at: &Path) -> bool {
        // `fs::soft_link` is deprecated in favor of one function per
        // system, which would need a platform `cfg` (`AGENTS.md` rule 5).
        #[expect(deprecated, reason = "the one link function without a platform cfg")]
        let made = fs::soft_link(target, at);
        match made {
            Ok(()) => true,
            Err(reason) => {
                let _ = writeln!(io::stderr(), "SKIPPED: {test}: no link: {reason}");
                false
            }
        }
    }

    #[test]
    fn regular_files_are_read_within_their_limit() {
        let scratch = Scratch::new("limit");
        let (folder, root) = scratch.folder();
        let file = root.join("sub/a.toml");
        for (_, read) in READERS {
            let _ = fs::remove_file(&file);
            assert!(read(&file, 4, Links::Follow).unwrap().is_none());
            assert!(read(&file, 4, Links::Beneath(&folder)).unwrap().is_none());
            fs::write(&file, b"1234").unwrap();
            assert_eq!(
                read(&file, 4, Links::Beneath(&folder)).unwrap().as_deref(),
                Some(&b"1234"[..])
            );
            assert_eq!(
                read(&file, 4, Links::Follow).unwrap().as_deref(),
                Some(&b"1234"[..])
            );
            assert!(matches!(
                read(&file, 3, Links::Follow),
                Err(WorkspaceError::TooLarge { limit: 3, .. })
            ));
            assert!(matches!(
                read(&file, 3, Links::Beneath(&folder)),
                Err(WorkspaceError::TooLarge { limit: 3, .. })
            ));
            assert!(matches!(
                read(&root.join("sub"), 4, Links::Follow),
                Err(WorkspaceError::NotRegularFile { .. })
            ));
        }
        // An empty file within a limit of none.
        fs::write(&file, b"").unwrap();
        assert_eq!(
            bounded(&file, 0, Links::Beneath(&folder))
                .unwrap()
                .as_deref(),
            Some(&b""[..])
        );
    }

    /// Both readers, to run each test of a refusal with: [`bounded`], and
    /// [`by_name`], which it falls back to on other systems.
    const READERS: [(&str, Reader); 2] = [("bounded", bounded), ("by_name", by_name)];

    #[test]
    fn a_link_at_the_file_s_name_beneath_the_root_is_not_read() {
        let test = "a_link_at_the_file_s_name_beneath_the_root_is_not_read";
        let scratch = Scratch::new("file-link");
        let (folder, root) = scratch.folder();
        let at = root.join("sub/link");
        if !link(test, &scratch.0.join("outside/secret"), &at) {
            return;
        }
        for (reader, read) in READERS {
            let found = read(&at, 64, Links::Beneath(&folder));
            assert!(
                matches!(&found, Err(WorkspaceError::NotRegularFile { path }) if *path == at),
                "{reader}: {found:?}"
            );
            // The user's own files follow it.
            assert_eq!(
                read(&at, 64, Links::Follow).unwrap().as_deref(),
                Some(&b"secret"[..]),
                "{reader}"
            );
        }
    }

    #[test]
    fn a_link_on_the_way_beneath_the_root_is_not_browsed() {
        let test = "a_link_on_the_way_beneath_the_root_is_not_browsed";
        let scratch = Scratch::new("folder-link");
        let (folder, root) = scratch.folder();
        if !link(test, &scratch.0.join("outside"), &root.join("sub/linked")) {
            return;
        }
        for (reader, read) in READERS {
            let found = read(&root.join("sub/linked/secret"), 64, Links::Beneath(&folder));
            assert!(
                matches!(&found, Err(WorkspaceError::NotBrowsable { path })
                    if path == Path::new("sub/linked")),
                "{reader}: {found:?}"
            );
        }
    }

    #[test]
    fn a_path_outside_the_root_is_not_browsed() {
        let scratch = Scratch::new("outside");
        let (folder, root) = scratch.folder();
        for (reader, read) in READERS {
            // Outside it, up out of it, and the root itself, which is not a
            // file beneath it.
            for path in [
                scratch.0.join("outside/secret"),
                root.join("../outside/secret"),
                root.join("sub/../../outside/secret"),
                root.clone(),
            ] {
                let found = read(&path, 64, Links::Beneath(&folder));
                assert!(
                    matches!(&found, Err(WorkspaceError::NotBrowsable { path: refused })
                        if *refused == path),
                    "{reader}: {}: {found:?}",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn a_missing_root_or_folder_on_the_way_is_no_file() {
        let scratch = Scratch::new("missing");
        let (folder, root) = scratch.folder();
        // A root opened, then deleted.
        fs::create_dir(scratch.0.join("gone")).unwrap();
        let gone = Folder::open(scratch.0.join("gone")).unwrap();
        fs::remove_dir(gone.root()).unwrap();
        for (reader, read) in READERS {
            assert_eq!(
                read(&gone.root().join("a"), 64, Links::Beneath(&gone)).unwrap(),
                None,
                "{reader}"
            );
            assert_eq!(
                read(&root.join("absent/a"), 64, Links::Beneath(&folder)).unwrap(),
                None,
                "{reader}"
            );
            assert_eq!(
                read(&root.join("absent/a"), 64, Links::Follow).unwrap(),
                None,
                "{reader}"
            );
        }
    }

    #[test]
    fn a_file_where_a_folder_is_on_the_way_is_not_browsed() {
        let scratch = Scratch::new("file-folder");
        let (folder, root) = scratch.folder();
        fs::write(root.join("plain"), b"").unwrap();
        for (reader, read) in READERS {
            let found = read(&root.join("plain/a"), 64, Links::Beneath(&folder));
            assert!(
                matches!(&found, Err(WorkspaceError::NotBrowsable { path })
                    if path == Path::new("plain")),
                "{reader}: {found:?}"
            );
        }
    }
}
