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

//! What a save checks about a file before it replaces it: the file's
//! [`metadata`] (its link count, owner, group, permission bits and
//! identity), and the owner and group a new file in its folder would get
//! ([`new_file_owner`]) (M4.10, ADR-0068; the identity, M4.12, ADR-0070);
//! and who this process is to the file system, its effective user and
//! group ([`process_owner`]), which the check of a folder before it is
//! trusted compares folders' owners and groups with (M4.14, ADR-0077),
//! and the access control list a file has beside its permission bits
//! ([`acl`]), which that check also reads (M4.14, ADR-0078); and opening a
//! regular file to read without following a link at any name beneath a
//! folder ([`open_beneath`]) or waiting on a pipe ([`open_regular`] too),
//! which every read of `workspace` uses (M4.17, ADR-0087, ADR-0089), from
//! the folder's [`Root`], held open since the folder opened (M4.18,
//! ADR-0091).
//!
//! New in Cargobay.
//!
//! # Why a save needs these
//!
//! `cargobay-text` saves a file atomically: it writes a temporary file in
//! the same folder and renames it over the old one, so a crash never
//! leaves half a file (ADR-0025). The rename puts a *new* file at the
//! path, and on Unix a new file differs from the old one in two ways that
//! matter:
//!
//! - **A hard link splits.** A hard link is a second name for the same
//!   file. After the rename, the path names the new file and the other
//!   name still names the old text. [`Metadata::links`] above 1 means the
//!   file has another name.
//! - **The owner and group can change.** A new file belongs to the user
//!   that makes it, and to that user's group or its folder's
//!   ([`new_file_owner`]). Saving another user's file, as root does,
//!   gives it to the saver.
//!
//! So `workspace::buffers` (M4.11) asks the user whether to write in place
//! instead when a save would change either (ADR-0068). It reads the
//! [`metadata`] of the file and of the save's own temporary file, just
//! before the rename, which sees what the file system really gives a new
//! file; [`new_file_owner`] is the rule for it without making one
//! (ADR-0069).
//!
//! When it asks, the user answers later, and by then the path may name
//! another file: another program renamed its own over it, or deleted it
//! and made a new one. So `workspace::buffers` keeps the [`FileId`] of the
//! file it asked about, and before it acts on the answer, reads the file's
//! identity again and compares (ADR-0070).
//!
//! # Why a read needs its own open
//!
//! `workspace` reads files that a folder's other programs can change while
//! it reads them: ignore files, a folder's settings, and every file a
//! project search reads. A check of a name followed by an open of the same
//! name is a race: between the two, another program can put a symbolic
//! link at the file's name, or at a folder's on the way, so that the open
//! reads a file outside the folder; or put a pipe there, whose open waits
//! for a writer that never comes (ADR-0087). [`open_beneath`] closes both:
//! it opens each folder on the way by its name in the one before it,
//! refusing a link at any of them, and checks the file's kind in a way
//! that opens neither a pipe nor a device, then opens it to read without
//! waiting and checks that the file opened is the one checked, so it
//! never waits on a pipe and reads nothing but a regular file. The
//! user's own files, which their dotfile managers often link, are opened
//! with [`open_regular`] instead, which follows links but never waits.
//!
//! The folder itself is a [`Root`], opened once when the folder opens and
//! held, rather than opened by its path for every file: so another program
//! that can write in the folder above it, and swaps the whole folder for a
//! link, can make no read beneath it come from another folder (ADR-0090,
//! ADR-0091). It is opened one name at a time too, refusing a link at any
//! name of its path, so it is the folder its canonical path named
//! (ADR-0092).
//!
//! # Systems
//!
//! Linux reads them with `stat(2)` through `std`, the process's
//! effective user and group with `geteuid(2)` and `getegid(2)`, which
//! cannot fail, and access control lists with `getxattr(2)`, which `std`
//! does not have; and opens a file beneath a folder with `openat(2)`, one
//! name at a time (ADR-0089), which `std` has only in its unstable
//! `std::fs::Dir`. Every other system fails with [`Error::Unsupported`]
//! until macOS (M11.8) and Windows (M12.2) add theirs.

use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use crate::{Error, backend};

/// Who owns a file: a user and a group, by the numbers the system gives
/// them (`uid_t` and `gid_t` on Unix).
///
/// Inside a user namespace (a rootless container, toolbox or distrobox, a
/// Flatpak or bubblewrap sandbox), a user or group that the namespace does
/// not map reads as the overflow id, 65534 by default
/// (`/proc/sys/kernel/overflowuid` and `overflowgid`), so two different
/// groups can read as the same number. A caller deciding whether a save
/// changes a file's owner treats that id as unknown (user_namespaces(7),
/// ADR-0068).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Owner {
    /// The user's number: 0 is root.
    pub user: u32,
    /// The group's number.
    pub group: u32,
}

/// Which file a name reaches, so that two looks at a name can tell
/// whether they found the same file (ADR-0070).
///
/// A file system numbers its files: the number is the file's *inode*
/// (index node, the record that holds a file's data and metadata, as
/// opposed to its names), and the file system itself is told apart by a
/// device number. Every name of a file, its hard links included, reaches
/// the same inode, so they share an identity. A rename over the name, or
/// deleting the file and making another at the name, makes the name reach
/// another file.
///
/// That other file can get the same inode number: a file system may give
/// a new file the number of one just deleted. On the reference machine's
/// ext4, a file deleted and made again got the same number in each of
/// 2,000 tries (2026-11-23). So the identity also holds the file's birth
/// time, where the file system reports one, which differed in each try:
/// not because its clock is fine (2,000 files made back to back there had
/// 48 birth times between them), but because a look at the first file
/// and its deletion came between the two, as they do between a save's
/// question and a file made again (ADR-0070).
/// Where it reports none, [`FileId::born`] is `None` and a file made after
/// another was deleted can share its identity; where its clock is coarse,
/// two files made within one tick of it can share a birth time. Equal
/// identities mean the same file as far as can be known, never more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId {
    /// The file system's device number (`st_dev` on Unix).
    pub device: u64,
    /// The file's number in that file system (`st_ino` on Unix).
    pub inode: u64,
    /// When the file was made (its birth time, `stx_btime` of statx(2) on
    /// Linux), or `None` where the file system does not say.
    pub born: Option<SystemTime>,
}

/// What a save checks about a file, read by [`metadata`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata {
    /// How many names (hard links) the file has. A regular file has 1
    /// unless another name was made for it, with `ln` or `link(2)`.
    pub links: u64,
    /// The file's owner and group.
    pub owner: Owner,
    /// The permission bits of the file's mode, `0o7777` at most: setuid
    /// (`0o4000`), setgid (`0o2000`), sticky (`0o1000`), then read, write
    /// and run for the owner, the group and others (`0o755` is `rwxr-xr-x`).
    /// The file's type is not in them. A folder whose write bit for
    /// others (`0o002`) is set lets them make names in it, and rename and
    /// delete any name in it; when it is also sticky, as `/tmp` is, they
    /// can still make names, but only a name's owner, the folder's owner
    /// and a process with `CAP_FOWNER` (root) may rename or delete it.
    pub permissions: u32,
    /// Which file this is (M4.12).
    pub id: FileId,
}

/// Reads the link count, owner, group, permission bits and identity of the
/// file at `path`, following symbolic links to the file they name, as
/// `stat(2)` does (Linux follows at most 40 links in one lookup).
///
/// `text::file::save` follows the links at a path to the file it replaces
/// too (ADR-0025), but reads each link's text and joins it itself, so for
/// a link into `/proc` (`/proc/self/fd/3`, say) the two can reach
/// different files. A check before a save reads the file the save
/// resolved to.
///
/// This blocks on the file system, so call it on a worker, never on the
/// main thread (`AGENTS.md` rule 6).
///
/// # Errors
///
/// - [`Error::Io`] at `stat` on Linux when the file cannot be read: it
///   does not exist, a folder on the way cannot be searched, or a link
///   leads nowhere or round in a loop.
/// - [`Error::Unsupported`] on every other system, until macOS (M11.8)
///   and Windows (M12.2).
pub fn metadata(path: &Path) -> Result<Metadata, Error> {
    backend::file_metadata(path)
}

/// Reads the link count, owner, group, permission bits and identity of
/// the open `file`, as [`metadata`] does for a path (`fstat(2)` on the
/// open file, through `std`).
///
/// An open file is the file itself, whatever happens to the names that
/// reached it, so this tells exactly which file a write through `file`
/// changes (`text::file::write_in_place_if`, M4.12, ADR-0070).
///
/// This blocks on the file system, so call it on a worker, never on the
/// main thread (`AGENTS.md` rule 6).
///
/// # Errors
///
/// - [`Error::Io`] at `fstat` on Linux when the file's metadata cannot be
///   read.
/// - [`Error::Unsupported`] on every other system, until macOS (M11.8)
///   and Windows (M12.2).
pub fn metadata_of(file: &File) -> Result<Metadata, Error> {
    backend::open_file_metadata(file)
}

/// The owner and group that a file this process makes in `folder` gets,
/// following symbolic links to the folder.
///
/// For a save, `folder` is the folder that holds the file the save
/// replaces once its links are followed, such as the parent of that
/// file's canonical path: not the folder of a link to it, which can have
/// another group or setgid bit. A bare file name's parent is the empty
/// path, which names no folder.
///
/// On Linux the owner is the process's effective user, and the group is
/// `folder`'s own when `folder` has the setgid bit (`0o2000`), else the
/// process's effective group (open(2)). This is a rule, not a look at a
/// new file, and these cases differ from it without its seeing them:
///
/// - a file system mounted with `bsdgroups` (also called `grpid`,
///   ext4(5)) gives every new file its folder's group;
/// - one without Unix owners (FAT, or a network share mapped to one user)
///   gives every file the owner its mount options name;
/// - NFS with root squashing, an export's default, gives root's new files
///   the anonymous user and group (65534 by default), and `all_squash`
///   gives everyone's (exports(5));
/// - inside a user namespace, unmapped ids read as the overflow id
///   ([`Owner`], user_namespaces(7)), so the folder's group and a file's
///   can look the same when they are not.
///
/// On those a check against this can ask the user about a change that
/// does not happen, or miss one that does; a caller treats an error, and
/// an overflow id, as not knowing, and asks (ADR-0068).
///
/// This blocks on the file system, so call it on a worker, never on the
/// main thread (`AGENTS.md` rule 6).
///
/// # Errors
///
/// - [`Error::Io`] at `stat` on Linux when `folder` cannot be read, or is
///   not a folder ([`std::io::ErrorKind::NotADirectory`]).
/// - [`Error::Unsupported`] on every other system, until macOS (M11.8)
///   and Windows (M12.2).
pub fn new_file_owner(folder: &Path) -> Result<Owner, Error> {
    backend::new_file_owner(folder)
}

/// This process's effective user and group: who the file system takes it
/// to be when it checks whether the process may read, write or make a
/// file (credentials(7)).
///
/// `workspace::trust` compares a folder's owner and group with it before
/// the folder is trusted: a folder that another user owns, or that a
/// group other than this one may write, is one someone else can change
/// (M4.14, ADR-0070, ADR-0077). Only the effective group counts, not the
/// supplementary groups a user is also in.
///
/// Inside a user namespace the numbers are the namespace's own, and a
/// user or group it does not map reads as the overflow id, 65534 by
/// default ([`Owner`]).
///
/// It reads no file and never blocks.
///
/// # Errors
///
/// [`Error::Unsupported`] on every system but Linux, until macOS (M11.8)
/// and Windows (M12.2).
pub fn process_owner() -> Result<Owner, Error> {
    backend::process_owner()
}

/// An access control list (ACL) that a file has beside its permission
/// bits: users and groups it names, each with what it may do, which
/// [`Metadata::permissions`] alone does not show (M4.14, ADR-0078).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Acl {
    /// A POSIX ACL (acl(5)), kept in the file's `system.posix_acl_access`
    /// attribute, which Linux keeps only while the list names more than
    /// the owner, the group and others. The group bits of
    /// [`Metadata::permissions`] are then the list's mask: the most that
    /// the file's group, and any user or group the list names, may do. So
    /// a mask without the write bit lets none of them write.
    Posix,
    /// An NFSv4 ACL (`system.nfs4_acl`), which the file's NFS server keeps
    /// and enforces, whatever its permission bits say.
    Nfs4,
    /// The Windows ACL of a file on an SMB share (`system.cifs_acl`), which
    /// the share's server enforces, whatever bits the mount shows.
    Smb,
}

/// The access control list that the file at `path` has beside its
/// permission bits, if any, following symbolic links as [`metadata`]
/// does.
///
/// On Linux it asks for the length of three extended attributes, in this
/// order, and reads none of their values: `system.posix_acl_access`
/// ([`Acl::Posix`]), `system.nfs4_acl` ([`Acl::Nfs4`]) and
/// `system.cifs_acl` ([`Acl::Smb`]). A file without one, or on a file
/// system that keeps none of that kind, has none; one too large to read
/// is there. An NFSv4 or SMB server that keeps ACLs gives every file one,
/// so on such a mount every file has one.
///
/// This blocks on the file system, so call it on a worker, never on the
/// main thread (`AGENTS.md` rule 6).
///
/// # Errors
///
/// - [`Error::Io`] at `getxattr` on Linux when the file cannot be reached:
///   it does not exist, a folder on the way cannot be searched, or a link
///   leads nowhere or round in a loop; or when `path` holds a NUL byte,
///   which no file's name can ([`std::io::ErrorKind::InvalidInput`]).
/// - [`Error::Unsupported`] on every other system, until macOS (M11.8)
///   and Windows (M12.2).
pub fn acl(path: &Path) -> Result<Option<Acl>, Error> {
    backend::file_acl(path)
}

/// A folder held open, so that the files beneath it are opened from the
/// folder itself rather than by its path (M4.18, ADR-0091).
///
/// Once open, the folder is held: another program can move it, delete it,
/// or put a symbolic link to another folder at its path, and every
/// [`open_beneath`] still starts from the folder that was opened. A folder
/// deleted while held has nothing in it.
///
/// On Linux it holds one descriptor, opened with `O_PATH`, which lets it
/// look names up and nothing else: it reads nothing and does not change
/// the folder's access time. Clones share the one descriptor, which closes
/// when the last clone drops, so a `Root` held by many jobs at once holds
/// one descriptor. It can be sent to and shared between threads.
///
/// As with any folder a process holds open, the file system it is on
/// cannot be unmounted meanwhile (`umount` says it is busy), so a USB drive
/// or a network share that holds it cannot be ejected; one unmounted lazily
/// (`umount -l`) is still read through it until the last clone drops.
#[derive(Clone, Debug)]
pub struct Root {
    held: Arc<backend::Root>,
}

impl Root {
    /// Holds the folder at `path` open, refusing a symbolic link at every
    /// name of `path` (ADR-0092).
    ///
    /// Each name is opened in the folder before it, from `/` for an
    /// absolute path or the current folder for a relative one, as
    /// [`open_beneath`] opens the folders on its way. A caller passes a
    /// canonical path, such as `cargobay_core::path::canonicalize` gives,
    /// which has no link in it, so a link at any of its names was put there
    /// since, by a program that can write in a folder on the way: it is
    /// refused rather than followed to another folder. A `..` goes up from
    /// the folder reached; a trailing `/` or `.` changes nothing.
    ///
    /// This blocks on the file system, so call it on a worker, never on the
    /// main thread (`AGENTS.md` rule 6).
    ///
    /// # Errors
    ///
    /// On Linux:
    ///
    /// - [`Error::NotAFolder`] when a name of `path` is a symbolic link, or
    ///   something else that is not a folder, naming `path` down to it.
    /// - [`Error::Io`] at `open` when `path` is empty
    ///   ([`std::io::ErrorKind::NotFound`]), or `/` or the current folder
    ///   cannot be opened; and at `openat` when a name cannot be: it is not
    ///   there ([`std::io::ErrorKind::NotFound`]), a folder on the way
    ///   cannot be searched, or it holds a NUL byte
    ///   ([`std::io::ErrorKind::InvalidInput`]).
    ///
    /// [`Error::Unsupported`] on every other system, until macOS (M11.8)
    /// and Windows (M12.2).
    pub fn open(path: &Path) -> Result<Root, Error> {
        backend::hold_root(path).map(|held| Root {
            held: Arc::new(held),
        })
    }
}

/// Opens to read the regular file at `relative` beneath the folder `root`,
/// refusing a symbolic link at every name from `root` down to the file,
/// never waiting on a pipe, and never reading anything but a regular file
/// (M4.17, ADR-0087, ADR-0089).
///
/// It starts from `root`, the folder held open (M4.18, ADR-0091), not
/// from its path. Then each folder of `relative` is opened by its name in
/// the one before it, without following a link; once open, a folder stays
/// the folder it was, whatever another program then puts at its name. The
/// file's own name is opened first only to read its metadata, which opens
/// no pipe or device, and must be a regular file's. It is then opened to
/// read, again without following a link and without waiting, and must be
/// the same file: the first open holds the file meanwhile, so another file
/// cannot take its number, and equal device and inode numbers mean the
/// same file. Something another program puts at the name between the two
/// opens is opened by the second, without waiting and never as the
/// controlling terminal, and refused before anything is read from it: a
/// device put there so is opened, which runs its driver's open, though
/// making a device needs privilege (`CAP_MKNOD`).
///
/// The file is opened non-blocking, which changes nothing for a regular
/// file's reads, and close-on-exec. A file read this way is never one
/// outside `root` reached through a link: a folder moved out of `root`
/// after it was opened is still read through (rename(2) moves it whole,
/// and no name in it changes).
///
/// This blocks on the file system, so call it on a worker, never on the
/// main thread (`AGENTS.md` rule 6).
///
/// # Errors
///
/// On Linux:
///
/// - [`Error::NotBeneath`] when `relative` is empty, starts at a root, or
///   holds `.` or `..`.
/// - [`Error::NotAFolder`] when a name on the way is a symbolic link, or
///   something else that is not a folder, naming the folders down to it.
/// - [`Error::NotRegularFile`] when the file is a folder, a pipe, a device,
///   a socket or a symbolic link, or another program put something else
///   at its name between the two opens.
/// - [`Error::Io`] at `openat` when a name cannot be opened (not there, a
///   folder that cannot be searched, or a name holding a NUL byte:
///   [`std::io::ErrorKind::InvalidInput`]), at `open` when the file cannot
///   be opened to read (not readable, or another program holds a lease on
///   it: [`std::io::ErrorKind::WouldBlock`]), and at `fstat`. A file or
///   folder that is not there is [`std::io::ErrorKind::NotFound`], as is
///   every name beneath a `root` deleted since it was held.
///
/// No [`Root`] exists on any other system, where [`Root::open`] fails.
pub fn open_beneath(root: &Root, relative: &Path) -> Result<File, Error> {
    backend::open_beneath(&root.held, relative)
}

/// Opens to read the regular file at `path`, following symbolic links at
/// every name, as for the user's own files, which their dotfile managers
/// often link; never waiting on a pipe, and never reading anything but a
/// regular file (M4.17, ADR-0087).
///
/// As [`open_beneath`] does for the file's own name, it opens the file
/// first only to read its metadata, which must be a regular file's, then
/// opens it to read, non-blocking and close-on-exec, and checks that it is
/// the same file.
///
/// This blocks on the file system, so call it on a worker, never on the
/// main thread (`AGENTS.md` rule 6).
///
/// # Errors
///
/// On Linux:
///
/// - [`Error::NotRegularFile`] when the file is a folder, a pipe, a
///   device or a socket, or another program put something else at the
///   name between the two opens.
/// - [`Error::Io`] at `open` when the file cannot be opened (not there,
///   a folder on the way cannot be searched, a link leads round in a loop,
///   or another program holds a lease on it), and at `fstat`. A file that
///   is not there is [`std::io::ErrorKind::NotFound`].
///
/// [`Error::Unsupported`] on every other system, until macOS (M11.8) and
/// Windows (M12.2).
pub fn open_regular(path: &Path) -> Result<File, Error> {
    backend::open_regular(path)
}

#[cfg(test)]
mod tests {
    use std::io::{self, Read, Write};

    use super::*;

    #[test]
    fn clones_of_a_root_share_the_folder_held_after_the_first_drops() {
        let test = "clones_of_a_root_share_the_folder_held_after_the_first_drops";
        // Canonical, as a held root's path must have no link in it.
        let here = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).expect("the crate's folder");
        let root = match Root::open(&here) {
            Err(Error::Unsupported { .. }) => {
                let _ = writeln!(
                    io::stderr(),
                    "SKIPPED: {test}: this system holds no folder open until M11.8 and M12.2"
                );
                return;
            }
            held => held.expect("hold the crate's folder"),
        };
        let clone = root.clone();
        assert!(Arc::ptr_eq(&root.held, &clone.held), "one descriptor");
        drop(root);
        let mut text = String::new();
        open_beneath(&clone, Path::new("src/file.rs"))
            .expect("open a file beneath it")
            .read_to_string(&mut text)
            .expect("read it");
        assert!(text.contains("pub struct Root"), "this file");
    }
}
