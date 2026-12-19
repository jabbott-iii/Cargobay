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

//! The C library on Linux (glibc): the dynamic loader; `poll` and
//! `pipe2`, which the event loop waits in and its waker's self-pipe comes
//! from; `write`, with which the waker writes to it; and `setlocale`, with
//! which the window takes the character locale for typed text (M2.2); and
//! `geteuid`, `getegid` and the mode bits with which `platform` tells the
//! owner and group a new file gets, which a save checks (M4.10, ADR-0068);
//! and `getxattr`, with which `platform` finds a folder's access control
//! list for the trust check, and `setxattr`, with which its tests give one
//! (M4.14, ADR-0078); and `openat` with its flags and errors, with which
//! `platform` opens a file beneath a folder one name at a time without
//! following a link, and `mkfifo`, with which its tests put a pipe where
//! a file is to be opened (M4.17, ADR-0089); and the flags with which
//! `openat` makes a file, `renameat` and `unlinkat`, with which `platform`
//! saves a file beneath a folder held open (M4.20, ADR-0095); and
//! `inotify_init1`, `inotify_add_watch`, `inotify_rm_watch`, the event
//! they read and its bits, with which `platform` watches folders (M4.21,
//! ADR-0097).
//!
//! Ported in part from nadir-sys `linux/libc.rs`: the loader, its flags and
//! its tests, with Cargobay's names and reworded comments (the header
//! quotes gain `extern`), and one more assertion in the test of a missing
//! library: reading `dlerror`'s message clears it; and, in M2.2,
//! `setlocale`, `LC_CTYPE` and the test that the locale has a name, with
//! Nadir's documentation reworded. Nadir's error numbers for ALSA and its
//! `ioctl` are left out; `poll`, `pipe2`, `write` and their tests are new,
//! and so, in M4.10, are the users and groups and their tests, and in
//! M4.14 the extended attributes and theirs, and in M4.17 the opens
//! beneath a folder and theirs, and in M4.20 the saves beneath a folder
//! and theirs, and in M4.21 inotify and its test.
//!
//! Sources: `<dlfcn.h>`, and `<bits/dlfcn.h>` for the flag values;
//! `<sys/poll.h>` (which `<poll.h>` includes), and `<bits/poll.h>` for the
//! event bits; `<unistd.h>` for `pipe2` and `write`, and
//! `<bits/fcntl-linux.h>` (which `<fcntl.h>` includes) for the flags of
//! `pipe2`, whose values are the kernel's `<asm-generic/fcntl.h>`;
//! `<locale.h>` for `setlocale`, and `<bits/locale.h>` for the value of
//! `LC_CTYPE`; `<unistd.h>` for `geteuid` and `getegid`,
//! `<bits/types.h>` and `<bits/typesizes.h>` for the widths of `uid_t`,
//! `gid_t` and `mode_t`, and `<sys/stat.h>` and `<bits/stat.h>` for the
//! mode bits; `<sys/xattr.h>` for `getxattr` and `setxattr`, and the
//! kernel's `<asm-generic/errno.h>` and `<asm-generic/errno-base.h>`,
//! which x86_64's `<asm/errno.h>` includes, for their errors (verify on
//! aarch64, whose kernel headers were not at hand, though its errors are
//! the generic ones too). Each item gives its declaration there, without glibc's
//! attribute macros (`__THROW`, `__wur` and the like). x86_64 and aarch64
//! both use glibc's generic `bits/` headers for the loader, `poll`,
//! `pipe2`, `write` and the locale, and the kernel's generic flags. For
//! the users, groups and mode bits (M4.10), x86_64's `bits/typesizes.h`
//! and `bits/stat.h` are its own, and the values here were read from them;
//! aarch64's were not at hand (verify on aarch64). For the opens
//! (M4.17), `<fcntl.h>` for `openat`, `<bits/fcntl-linux.h>` and the
//! kernel's `<asm-generic/fcntl.h>` for the flags, `<sys/stat.h>` for
//! `mkfifo`, and the kernel's errno headers for `ENOTDIR`, `ELOOP` and
//! `ENXIO`; arm64's kernel gives `O_DIRECTORY` and `O_NOFOLLOW` other
//! values, taken from its `asm/fcntl.h` (verify on aarch64). For the
//! saves (M4.20), `<bits/fcntl-linux.h>` and the kernel's
//! `<asm-generic/fcntl.h>` for `O_WRONLY`, `O_CREAT` and `O_EXCL`, which
//! arm64's `asm/fcntl.h` does not change, `<stdio.h>` for `renameat`, and
//! `<unistd.h>` for `unlinkat`. For watching (M4.21), `<sys/inotify.h>`
//! for the functions, the event and its bits, `<bits/inotify.h>` for
//! `IN_CLOEXEC` and `IN_NONBLOCK`, which are `O_CLOEXEC` and `O_NONBLOCK`,
//! and the kernel's `<asm-generic/errno-base.h>` for `EMFILE`, `ENOSPC` and
//! `EINVAL`; glibc's `sys/inotify.h` is generic, and so is the kernel's
//! `linux/inotify.h`, whose values it repeats.
//!
//! Only what `cargobay-platform` calls is declared, and nothing `std`
//! already gives: an `errno` is read with
//! `std::io::Error::last_os_error`, the two descriptors from `pipe2` are
//! each wrapped in `std::os::fd::OwnedFd`, which closes it, and `read` and
//! `write` on them go through `std::fs::File`, except in code that must be
//! async-signal-safe, for which `std` promises nothing: [`write()`] is
//! declared for `Waker::wake` (M2.2), and the terminal's signal handler is
//! to use it too (M7.1). The
//! waker's self-pipe needs `pipe2`: `std::io::pipe` makes close-on-exec
//! ends, but cannot make them non-blocking without `fcntl`, which is
//! variadic, and the waker's write end must never block. A socket pair
//! would do the same, but it would be a socket of Cargobay's own, against
//! `AGENTS.md` rule 8. The declarations for
//! processes, the PTY, the terminal and signals are added by the tasks
//! that call them (M5.7, M5.9, M7.1).
//!
//! A library that Cargobay loads is to stay loaded until the process
//! exits, so `dlclose` is not declared: the function pointers of a table
//! loaded from one can never dangle.

// `pollfd`, `nfds_t`, `uid_t`, `gid_t`, `mode_t` and `inotify_event` keep
// the names their headers give them.
#![allow(non_camel_case_types)]

use core::ffi::{c_char, c_int, c_short, c_uint, c_ulong, c_void};
use core::mem::offset_of;

// ---------------------------------------------------------------------------
// The dynamic loader
// ---------------------------------------------------------------------------

/// A [`dlopen`] flag: resolve every undefined symbol of the library before
/// `dlopen` returns, and fail if one cannot be resolved.
/// `bits/dlfcn.h`: `#define RTLD_NOW 0x00002`.
pub const RTLD_NOW: c_int = 0x00002;

/// A [`dlopen`] flag: do not make the library's symbols available to
/// libraries loaded after it. This is the default.
/// `bits/dlfcn.h`: `#define RTLD_LOCAL 0`.
pub const RTLD_LOCAL: c_int = 0;

// Before glibc 2.34 these functions are in libdl. From 2.34 on they are in
// libc itself, and libdl is an empty library kept so that this still links.
// Our floor is glibc 2.31 (docs/03-platforms.md), so libdl is named.
#[link(name = "dl")]
unsafe extern "C" {
    /// Loads the shared library `filename` and returns a handle to it. A null
    /// `filename` gives a handle to the program itself. Returns null on
    /// failure; [`dlerror`] then says why.
    /// `dlfcn.h`: `extern void *dlopen (const char *__file, int __mode)`.
    ///
    /// The handle is ours. We never close it.
    ///
    /// # Safety
    ///
    /// - `filename` is null or points to a NUL-terminated string.
    /// - Loading a library runs its initializers, which can do anything. The
    ///   library must be one that is sound to load into this process.
    pub fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;

    /// Returns the address of `symbol` in the library `handle`, or null if
    /// the library and its dependencies do not define it.
    /// `dlfcn.h`: `extern void *dlsym (void *__restrict __handle, const
    /// char *__restrict __name)`.
    ///
    /// The address stays valid while the library is loaded.
    ///
    /// # Safety
    ///
    /// - `handle` came from [`dlopen`] and was not closed.
    /// - `symbol` points to a NUL-terminated string.
    pub fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;

    /// Describes the last failure of [`dlopen`] or [`dlsym`] on this thread,
    /// and clears it. Returns null if there was none since the last call.
    /// `dlfcn.h`: `extern char *dlerror (void)`.
    ///
    /// The string belongs to the C library: do not free it. It is valid
    /// until the next call of a `dl*` function on this thread.
    pub safe fn dlerror() -> *mut c_char;
}

// ---------------------------------------------------------------------------
// Waiting on file descriptors
// ---------------------------------------------------------------------------

/// The number of entries in the array that [`poll`] takes.
/// `sys/poll.h`: `typedef unsigned long int nfds_t;`
pub type nfds_t = c_ulong;

/// One file descriptor for [`poll`] to watch, and what it found.
/// `sys/poll.h`: `struct pollfd { int fd; short int events; short int
/// revents; };`
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct pollfd {
    /// The file descriptor. `poll` skips a negative one, and sets its
    /// `revents` to 0.
    pub fd: c_int,
    /// What to wait for: [`POLLIN`] and others. [`POLLERR`], [`POLLHUP`]
    /// and [`POLLNVAL`] are reported whether or not they are asked for.
    pub events: c_short,
    /// What happened, written by `poll`.
    pub revents: c_short,
}

const _: () = assert!(size_of::<pollfd>() == 8);
const _: () = assert!(align_of::<pollfd>() == 4);
const _: () = assert!(offset_of!(pollfd, fd) == 0);
const _: () = assert!(offset_of!(pollfd, events) == 4);
const _: () = assert!(offset_of!(pollfd, revents) == 6);

/// A [`pollfd`] event: there is data to read, or, on a socket, the other
/// end closed, and a read returns 0 (or fails, if the connection was
/// reset). A pipe reports a closed writer as [`POLLHUP`] instead.
/// `bits/poll.h`: `#define POLLIN 0x001`
pub const POLLIN: c_short = 0x001;

/// A [`pollfd`] event, in `revents` only: an error condition, such as a
/// socket with a pending error.
/// `bits/poll.h`: `#define POLLERR 0x008`
pub const POLLERR: c_short = 0x008;

/// A [`pollfd`] event, in `revents` only: the other end hung up, as when a
/// pipe's last writer closes or the peer of a Unix socket, such as a local
/// X server, closes it. A TCP peer's orderly close shows as [`POLLIN`]
/// alone; a reset adds [`POLLERR`] and `POLLHUP`. Data may still be left
/// to read; an empty pipe whose writer closed reports `POLLHUP` alone.
/// `bits/poll.h`: `#define POLLHUP 0x010`
pub const POLLHUP: c_short = 0x010;

/// A [`pollfd`] event, in `revents` only: `fd` is not an open file
/// descriptor. `bits/poll.h`: `#define POLLNVAL 0x020`
pub const POLLNVAL: c_short = 0x020;

unsafe extern "C" {
    /// Waits until one of the `nfds` file descriptors at `fds` has an event
    /// it asks for (or an error, a hang-up or an invalid descriptor), or
    /// until `timeout` milliseconds pass. A `timeout` of -1 waits for ever,
    /// and 0 returns at once.
    ///
    /// Returns how many entries have a nonzero `revents`, 0 if the time ran
    /// out first, or -1 on failure, with `errno` set: `EINTR` if a signal
    /// arrived first, which is no error, and the call can be made again.
    /// Read `errno` with `std::io::Error::last_os_error`.
    /// `sys/poll.h`: `extern int poll (struct pollfd *__fds, nfds_t __nfds,
    /// int __timeout)`.
    ///
    /// # Safety
    ///
    /// `fds` points to `nfds` initialized [`pollfd`]s that nothing else
    /// reads or writes during the call: `poll` writes their `revents`. It
    /// may be dangling if `nfds` is 0.
    pub fn poll(fds: *mut pollfd, nfds: nfds_t, timeout: c_int) -> c_int;
}

// ---------------------------------------------------------------------------
// Pipes
// ---------------------------------------------------------------------------

/// A [`pipe2`] and [`openat`] flag: close the descriptor in any program
/// this process starts with `exec`, so that it leaks into no child.
/// `bits/fcntl-linux.h`: `# define __O_CLOEXEC 02000000` and `# define
/// O_CLOEXEC __O_CLOEXEC`; the kernel's `asm-generic/fcntl.h`: `#define
/// O_CLOEXEC (1 << 19)`.
pub const O_CLOEXEC: c_int = 0o2000000;

/// A [`pipe2`] and [`openat`] flag: a read or write that would wait fails
/// at once with `EAGAIN` (`std::io::ErrorKind::WouldBlock`), so a write to
/// a full pipe never blocks; and an open of a pipe (a FIFO) returns at
/// once rather than wait for a writer (fifo(7)). `bits/fcntl-linux.h`: `# define O_NONBLOCK 04000`; the
/// kernel's `asm-generic/fcntl.h`: `#define O_NONBLOCK (1 << 11)`.
pub const O_NONBLOCK: c_int = 0o4000;

unsafe extern "C" {
    /// Makes a pipe, and writes its read end to `pipefd[0]` and its write
    /// end to `pipefd[1]`, both with `flags` ([`O_CLOEXEC`], [`O_NONBLOCK`])
    /// set before any other thread can see them. Returns 0, or -1 with
    /// `errno` set, such as `EMFILE` when the process has too many
    /// descriptors open; read it with `std::io::Error::last_os_error`.
    /// `unistd.h`: `extern int pipe2 (int __pipedes[2], int __flags)`.
    ///
    /// Both descriptors are ours. Wrap each in `OwnedFd` as soon as the call
    /// succeeds, which closes it on drop.
    ///
    /// # Safety
    ///
    /// `pipefd` points to two `c_int`s that this thread may write and that
    /// nothing else reads or writes during the call. `pipe2` writes them
    /// only when it succeeds.
    pub fn pipe2(pipefd: *mut c_int, flags: c_int) -> c_int;
}

unsafe extern "C" {
    /// Writes up to `n` bytes from `buf` to the file descriptor `fd`, and
    /// returns how many it wrote, or -1 with `errno` set: `EAGAIN`
    /// (`std::io::ErrorKind::WouldBlock`) when `fd` is non-blocking and
    /// has no room, `EINTR` when a signal came before anything was written
    /// to a descriptor that blocks, `EPIPE` when `fd` is a pipe that no
    /// one can read any more (which also raises `SIGPIPE`, which Rust's
    /// runtime ignores). Read `errno` with
    /// `std::io::Error::last_os_error`; a failure changes it.
    /// `unistd.h`: `extern ssize_t write (int __fd, const void *__buf,
    /// size_t __n)`, where `size_t` is `usize` and `ssize_t` is `isize` on
    /// these targets.
    ///
    /// It is async-signal-safe (POSIX, `signal-safety(7)`), which is why
    /// it is declared: `std` does not promise that of
    /// `<&File as Write>::write`. Write through `File` anywhere else.
    ///
    /// # Safety
    ///
    /// - `buf` points to `n` bytes that may be read during the call. It
    ///   may be dangling if `n` is 0.
    /// - `fd` is a descriptor the caller may write to: open, and not
    ///   closed by anything else during the call, so that the bytes cannot
    ///   go to a file that took its number.
    pub fn write(fd: c_int, buf: *const c_void, n: usize) -> isize;
}

// ---------------------------------------------------------------------------
// Users, groups and mode bits
// ---------------------------------------------------------------------------

/// A user's number.
/// `sys/types.h`: `typedef __uid_t uid_t;`, where `bits/types.h` gives
/// `__STD_TYPE __UID_T_TYPE __uid_t;` and `bits/typesizes.h`
/// `#define __UID_T_TYPE __U32_TYPE`, an `unsigned int`.
pub type uid_t = c_uint;

/// A group's number.
/// `sys/types.h`: `typedef __gid_t gid_t;`, where `bits/types.h` gives
/// `__STD_TYPE __GID_T_TYPE __gid_t;` and `bits/typesizes.h`
/// `#define __GID_T_TYPE __U32_TYPE`, an `unsigned int`.
pub type gid_t = c_uint;

/// A file's type and permission bits, as `stat` reports them in
/// `st_mode` and `std::os::unix::fs::MetadataExt::mode` gives them.
/// `sys/stat.h`: `typedef __mode_t mode_t;`, where `bits/types.h` gives
/// `__STD_TYPE __MODE_T_TYPE __mode_t;` and `bits/typesizes.h`
/// `#define __MODE_T_TYPE __U32_TYPE`, an `unsigned int`.
pub type mode_t = c_uint;

const _: () = assert!(size_of::<uid_t>() == 4 && align_of::<uid_t>() == 4);
const _: () = assert!(size_of::<gid_t>() == 4 && align_of::<gid_t>() == 4);
const _: () = assert!(size_of::<mode_t>() == 4 && align_of::<mode_t>() == 4);

/// The setgid bit. On a folder, Linux gives every file made in it the
/// folder's group rather than the group of the process that makes it, and
/// gives every folder made in it the bit too.
/// `sys/stat.h`: `#define S_ISGID __S_ISGID`, and `bits/stat.h`:
/// `#define __S_ISGID 02000`.
pub const S_ISGID: mode_t = 0o2000;

/// Every permission bit of a mode: setuid, setgid, sticky, and read,
/// write and run for the owner, the group and others. The rest of a mode
/// is the file's type.
/// `sys/stat.h`: `# define ALLPERMS
/// (S_ISUID|S_ISGID|S_ISVTX|S_IRWXU|S_IRWXG|S_IRWXO)/* 07777 */`.
pub const ALLPERMS: mode_t = 0o7777;

unsafe extern "C" {
    /// The effective user of this process: whose permissions its file
    /// operations use, and the owner of a file it makes. (Linux checks
    /// files against the file-system user, which is the effective user
    /// unless `setfsuid` changed it; Cargobay never calls `setfsuid`.)
    /// `unistd.h`: `extern __uid_t geteuid (void)`.
    ///
    /// It takes nothing, reads only the process's own credentials, and
    /// cannot fail: getuid(2) of Linux man-pages 6.7 says these functions
    /// "are always successful and never modify errno". So it is declared
    /// `safe`, as [`dlerror`] is.
    pub safe fn geteuid() -> uid_t;

    /// The effective group of this process: the group of a file it makes
    /// in a folder without the [`S_ISGID`] bit. (As for [`geteuid`], the
    /// file-system group is the effective group unless `setfsgid` changed
    /// it; Cargobay never calls `setfsgid`.)
    /// `unistd.h`: `extern __gid_t getegid (void)`.
    ///
    /// It takes nothing, reads only the process's own credentials, and
    /// cannot fail, as getgid(2) of Linux man-pages 6.7 says. So it is
    /// declared `safe`, as [`geteuid`] is.
    pub safe fn getegid() -> gid_t;
}

// ---------------------------------------------------------------------------
// Extended attributes
// ---------------------------------------------------------------------------

/// The error of [`getxattr`] when the file has no attribute of that name,
/// or the process may not read it.
/// `asm-generic/errno.h`: `#define ENODATA 61 /* No data available */`.
pub const ENODATA: c_int = 61;

/// The error of [`getxattr`] and [`setxattr`] when the file system keeps
/// no extended attributes, or none of that name's kind. glibc's `ENOTSUP`
/// is the same number (`bits/errno.h`: `# define ENOTSUP EOPNOTSUPP`).
/// `asm-generic/errno.h`: `#define EOPNOTSUPP 95`.
pub const EOPNOTSUPP: c_int = 95;

/// The error of [`getxattr`] when the attribute exists but is larger than
/// the kernel lets anyone read, which getxattr(2) says file systems with
/// very large values, such as NFSv4, can give.
/// `asm-generic/errno-base.h`: `#define E2BIG 7`.
pub const E2BIG: c_int = 7;

unsafe extern "C" {
    /// Reads the extended attribute `name` of the file at `path`, links
    /// followed, into the `size` bytes at `value`, and returns the value's
    /// length, or -1 with `errno` set: [`ENODATA`] when the file has no
    /// such attribute, [`EOPNOTSUPP`] when its file system keeps none of
    /// that kind, [`E2BIG`] when the value is too large to read,
    /// `ERANGE` when `size` is too small for it, and the errors of
    /// `stat` for the path (getxattr(2)). With `size` 0 it reads nothing
    /// and returns the value's length, so `value` may be null. Read
    /// `errno` with `std::io::Error::last_os_error`.
    /// `sys/xattr.h`: `extern ssize_t getxattr (const char *__path, const
    /// char *__name, void *__value, size_t __size)`, where `size_t` is
    /// `usize` and `ssize_t` is `isize` on these targets.
    ///
    /// A file's access control list is an extended attribute
    /// (`system.posix_acl_access`, acl(5)), and `std` reads none, so it is
    /// declared (ADR-0074, ADR-0078).
    ///
    /// # Safety
    ///
    /// - `path` and `name` point to NUL-terminated strings that stay valid
    ///   during the call.
    /// - `value` points to `size` bytes that may be written during the
    ///   call, or is null when `size` is 0.
    pub fn getxattr(
        path: *const c_char,
        name: *const c_char,
        value: *mut c_void,
        size: usize,
    ) -> isize;

    /// Sets the extended attribute `name` of the file at `path`, links
    /// followed, to the `size` bytes at `value`, and returns 0, or -1 with
    /// `errno` set (setxattr(2)). With `flags` 0 it makes the attribute or
    /// replaces it.
    /// `sys/xattr.h`: `extern int setxattr (const char *__path, const char
    /// *__name, const void *__value, size_t __size, int __flags)`.
    ///
    /// Cargobay itself writes no extended attribute. It is declared so
    /// that `cargobay-platform`'s tests can give a folder an access control
    /// list, which nothing in `std` can, and check what [`getxattr`] then
    /// finds (M4.14, ADR-0078).
    ///
    /// # Safety
    ///
    /// - `path` and `name` point to NUL-terminated strings that stay valid
    ///   during the call.
    /// - `value` points to `size` bytes that may be read during the call.
    pub fn setxattr(
        path: *const c_char,
        name: *const c_char,
        value: *const c_void,
        size: usize,
        flags: c_int,
    ) -> c_int;
}

// ---------------------------------------------------------------------------
// Opening a file beneath a folder
// ---------------------------------------------------------------------------

/// An [`openat`] flag: open for reading only. Its value is 0, so it is the
/// access mode when no other is given.
/// `bits/fcntl-linux.h`: `#define O_RDONLY 00`; the kernel's
/// `asm-generic/fcntl.h`: `#define O_RDONLY 0`.
pub const O_RDONLY: c_int = 0o0;

/// An [`openat`] flag: open for writing only.
/// `bits/fcntl-linux.h`: `#define O_WRONLY 01`; the kernel's
/// `asm-generic/fcntl.h`: `#define O_WRONLY (1 << 0)`, the same on arm64.
pub const O_WRONLY: c_int = 0o1;

/// An [`openat`] flag: make the file if the name is not there, with the
/// mode that [`openat`]'s fourth argument gives, less the process's umask.
/// `bits/fcntl-linux.h`: `# define O_CREAT 0100`; the kernel's
/// `asm-generic/fcntl.h`: `#define O_CREAT (1 << 6)`, the same on arm64.
pub const O_CREAT: c_int = 0o100;

/// An [`openat`] flag, with [`O_CREAT`]: fail with `EEXIST` if anything is
/// at the name, a symbolic link included, even one to nothing, which is
/// then neither followed nor replaced (open(2)).
/// `bits/fcntl-linux.h`: `# define O_EXCL 0200`; the kernel's
/// `asm-generic/fcntl.h`: `#define O_EXCL (1 << 7)`, the same on arm64.
pub const O_EXCL: c_int = 0o200;

/// An [`openat`] flag: a terminal opened is never made the process's
/// controlling terminal, which an open by a session leader with none
/// would otherwise do (open(2)).
/// `bits/fcntl-linux.h`: `# define O_NOCTTY 0400`; the kernel's
/// `asm-generic/fcntl.h`: `#define O_NOCTTY (1 << 8)`.
pub const O_NOCTTY: c_int = 0o400;

/// An [`openat`] flag: fail with [`ENOTDIR`] unless the name is a folder.
/// x86_64's `bits/fcntl-linux.h`: `# define __O_DIRECTORY 0200000` and
/// `# define O_DIRECTORY __O_DIRECTORY`; the kernel's
/// `asm-generic/fcntl.h`, which x86_64's `asm/fcntl.h` includes:
/// `#define O_DIRECTORY (1 << 16)`.
#[cfg(target_arch = "x86_64")]
pub const O_DIRECTORY: c_int = 0o200000;

/// An [`openat`] flag: fail with [`ENOTDIR`] unless the name is a folder.
/// aarch64's `bits/fcntl.h`: `#define __O_DIRECTORY 040000`; the kernel's
/// arm64 `asm/fcntl.h`: `#define O_DIRECTORY 040000` (verify on aarch64:
/// its headers were not at hand).
#[cfg(target_arch = "aarch64")]
pub const O_DIRECTORY: c_int = 0o40000;

/// An [`openat`] flag: a symbolic link at the name's last part is not
/// followed. The open fails with [`ELOOP`], unless [`O_PATH`] is given
/// too, which opens the link itself (open(2)). Links in the folders
/// before it are followed, which is why [`openat`] is given one name at a
/// time. x86_64's `bits/fcntl-linux.h`: `# define __O_NOFOLLOW 0400000`
/// and `# define O_NOFOLLOW __O_NOFOLLOW`; the kernel's
/// `asm-generic/fcntl.h`: `#define O_NOFOLLOW (1 << 17)`.
#[cfg(target_arch = "x86_64")]
pub const O_NOFOLLOW: c_int = 0o400000;

/// An [`openat`] flag: a symbolic link at the name's last part is not
/// followed (see the x86_64 value's documentation). aarch64's
/// `bits/fcntl.h`: `#define __O_NOFOLLOW 0100000`; the kernel's arm64
/// `asm/fcntl.h`: `#define O_NOFOLLOW 0100000` (verify on aarch64: its
/// headers were not at hand).
#[cfg(target_arch = "aarch64")]
pub const O_NOFOLLOW: c_int = 0o100000;

/// An [`openat`] flag: open the name only to look it up and read its
/// metadata, not to read or write it. The file itself is not opened: a
/// pipe waits for no writer and a device's driver sees no open, so the
/// file's kind can be checked first (open(2), Linux 2.6.39 and later).
/// Only [`O_CLOEXEC`], [`O_DIRECTORY`] and [`O_NOFOLLOW`] count with it.
/// `bits/fcntl-linux.h`: `# define __O_PATH 010000000` and `# define
/// O_PATH __O_PATH`; the kernel's `asm-generic/fcntl.h`: `#define O_PATH
/// (1 << 21)`, the same on arm64.
pub const O_PATH: c_int = 0o10000000;

/// The error of [`openat`] when a name opened as a folder, or a folder on
/// the way, is not one: with [`O_DIRECTORY`] and [`O_NOFOLLOW`], a
/// symbolic link is not one either.
/// `asm-generic/errno-base.h`: `#define ENOTDIR 20`.
pub const ENOTDIR: c_int = 20;

/// The error of [`openat`] when the name's last part is a symbolic link
/// and [`O_NOFOLLOW`] is given without [`O_PATH`].
/// `asm-generic/errno.h`: `#define ELOOP 40`.
pub const ELOOP: c_int = 40;

/// The error of [`openat`] when the name is a Unix socket, which cannot be
/// opened, or a device with no driver (open(2)).
/// `asm-generic/errno-base.h`: `#define ENXIO 6`.
pub const ENXIO: c_int = 6;

unsafe extern "C" {
    /// Opens the name `pathname` in the folder open at `dirfd` with
    /// `flags` ([`O_RDONLY`], [`O_WRONLY`], [`O_CREAT`], [`O_EXCL`],
    /// [`O_PATH`], [`O_DIRECTORY`], [`O_NOFOLLOW`], [`O_NONBLOCK`],
    /// [`O_NOCTTY`], [`O_CLOEXEC`]), and returns the new descriptor, or -1
    /// with `errno` set: `ENOENT` when the name is not there, `EEXIST` with
    /// [`O_CREAT`] and [`O_EXCL`] when something is, [`ENOTDIR`] and
    /// [`ELOOP`] as their documentation says, [`ENXIO`] for a socket, or a
    /// FIFO opened to write with [`O_NONBLOCK`] that no program reads,
    /// `EACCES` when a folder cannot be searched or the file cannot be
    /// opened that way, and `EWOULDBLOCK` with [`O_NONBLOCK`] when another
    /// program holds a lease on the file (open(2)). Read `errno` with
    /// `std::io::Error::last_os_error`. A relative `pathname` is looked up
    /// in `dirfd`'s folder even if that folder was renamed or a link was
    /// put at its old name since it was opened.
    /// `fcntl.h`: `extern int openat (int __fd, const char *__file, int
    /// __oflag, ...)`, which `__USE_FILE_OFFSET64` renames to `openat64`;
    /// on these 64-bit targets the two are one function.
    ///
    /// The `...` is the new file's mode, a [`mode_t`], read only with
    /// [`O_CREAT`] or `O_TMPFILE`. Without them it is called with three
    /// arguments; with [`O_CREAT`], with four (M4.20). `O_TMPFILE` is never
    /// passed.
    ///
    /// `std` opens a file only by its whole path: its `std::fs::Dir`,
    /// which opens names in a folder it holds, is unstable in Rust 1.100.0
    /// (the `dirfd` feature). So it is declared, for opening a file beneath
    /// a folder without following a link on the way (M4.17, ADR-0087,
    /// ADR-0089), and making one there (M4.20, ADR-0095).
    ///
    /// The descriptor is ours. Wrap it in `OwnedFd` as soon as the call
    /// succeeds, which closes it on drop.
    ///
    /// # Safety
    ///
    /// - `pathname` points to a NUL-terminated string that stays valid
    ///   during the call.
    /// - `dirfd` is a descriptor the caller holds open during the call, so
    ///   that the name cannot be looked up in a folder that took its
    ///   number.
    /// - `flags` holds no `O_TMPFILE`, and holds [`O_CREAT`] exactly when a
    ///   fourth argument, the mode as a [`mode_t`], is given, so that the
    ///   function reads no argument that was not given.
    pub fn openat(dirfd: c_int, pathname: *const c_char, flags: c_int, ...) -> c_int;

    /// Renames the name `oldpath` in the folder open at `olddirfd` to the
    /// name `newpath` in the folder open at `newdirfd`, replacing whatever
    /// is at the new name, and returns 0, or -1 with `errno` set (rename(2)).
    /// A symbolic link at either name is the name itself: the link is
    /// moved, or replaced, never the file it names. Both names must be on
    /// one file system (`EXDEV`); a folder at the new name is replaced only
    /// by a folder (`EISDIR`), and only if it is empty. Read `errno` with
    /// `std::io::Error::last_os_error`.
    /// `stdio.h`: `extern int renameat (int __oldfd, const char *__old, int
    /// __newfd, const char *__new)`.
    ///
    /// `std::fs::rename` renames only by whole paths, which follow any link
    /// put at a folder on their way; `std::fs::Dir` is unstable. So it is
    /// declared, for renaming a save's temporary file over the file in the
    /// folder held open (M4.20, ADR-0095).
    ///
    /// # Safety
    ///
    /// - `oldpath` and `newpath` point to NUL-terminated strings that stay
    ///   valid during the call.
    /// - `olddirfd` and `newdirfd` are descriptors the caller holds open
    ///   during the call.
    pub fn renameat(
        olddirfd: c_int,
        oldpath: *const c_char,
        newdirfd: c_int,
        newpath: *const c_char,
    ) -> c_int;

    /// Removes the name `pathname` in the folder open at `dirfd`, and
    /// returns 0, or -1 with `errno` set (unlink(2)). With `flags` 0 it
    /// removes anything but a folder (`EISDIR`); a symbolic link is
    /// removed itself, never the file it names. `AT_REMOVEDIR`, which
    /// removes an empty folder instead, is not declared, as nothing passes
    /// it. Read `errno` with `std::io::Error::last_os_error`.
    /// `unistd.h`: `extern int unlinkat (int __fd, const char *__name, int
    /// __flag)`.
    ///
    /// `std::fs::remove_file` removes only by a whole path, which follows
    /// any link put at a folder on its way; `std::fs::Dir` is unstable. So
    /// it is declared, for removing a save's temporary file from the folder
    /// held open (M4.20, ADR-0095).
    ///
    /// # Safety
    ///
    /// - `pathname` points to a NUL-terminated string that stays valid
    ///   during the call.
    /// - `dirfd` is a descriptor the caller holds open during the call.
    pub fn unlinkat(dirfd: c_int, pathname: *const c_char, flags: c_int) -> c_int;

    /// Makes a pipe with a name (a FIFO) at `pathname`, with the
    /// permission bits `mode` less the process's umask, and returns 0, or
    /// -1 with `errno` set (mkfifo(3)).
    /// `sys/stat.h`: `extern int mkfifo (const char *__path, __mode_t
    /// __mode)`.
    ///
    /// Cargobay itself makes no FIFO. It is declared so that
    /// `cargobay-platform`'s tests can put one where a file is to be
    /// opened, which nothing in `std` can, and check that the open neither
    /// waits on it nor reads it (M4.17).
    ///
    /// # Safety
    ///
    /// `pathname` points to a NUL-terminated string that stays valid
    /// during the call.
    pub fn mkfifo(pathname: *const c_char, mode: mode_t) -> c_int;
}

// ---------------------------------------------------------------------------
// Watching folders
// ---------------------------------------------------------------------------

/// An [`inotify_init1`] flag: close the instance's descriptor in any
/// program this process starts with `exec`. The same bit as [`O_CLOEXEC`].
/// `bits/inotify.h`: `IN_CLOEXEC = 02000000`.
pub const IN_CLOEXEC: c_int = 0o2000000;

/// An [`inotify_init1`] flag: a read of the instance's descriptor with no
/// event waiting fails at once with `EAGAIN` rather than wait. The same bit
/// as [`O_NONBLOCK`]. `bits/inotify.h`: `IN_NONBLOCK = 00004000`.
pub const IN_NONBLOCK: c_int = 0o4000;

/// An event bit: a file in the watched folder was written.
/// `sys/inotify.h`: `#define IN_MODIFY 0x00000002`.
pub const IN_MODIFY: u32 = 0x0000_0002;

/// An event bit: an entry's metadata changed: its permissions, owner,
/// times, extended attributes or link count (inotify(7)).
/// `sys/inotify.h`: `#define IN_ATTRIB 0x00000004`.
pub const IN_ATTRIB: u32 = 0x0000_0004;

/// An event bit: a file opened for writing was closed.
/// `sys/inotify.h`: `#define IN_CLOSE_WRITE 0x00000008`.
pub const IN_CLOSE_WRITE: u32 = 0x0000_0008;

/// An event bit: an entry was renamed out of the watched folder, or to
/// another name in it. `sys/inotify.h`: `#define IN_MOVED_FROM 0x00000040`.
pub const IN_MOVED_FROM: u32 = 0x0000_0040;

/// An event bit: an entry was renamed into the watched folder, or from
/// another name in it. `sys/inotify.h`: `#define IN_MOVED_TO 0x00000080`.
pub const IN_MOVED_TO: u32 = 0x0000_0080;

/// An event bit: an entry was made in the watched folder.
/// `sys/inotify.h`: `#define IN_CREATE 0x00000100`.
pub const IN_CREATE: u32 = 0x0000_0100;

/// An event bit: an entry was removed from the watched folder.
/// `sys/inotify.h`: `#define IN_DELETE 0x00000200`.
pub const IN_DELETE: u32 = 0x0000_0200;

/// An event bit: the watched folder itself was removed. An [`IN_IGNORED`]
/// follows. `sys/inotify.h`: `#define IN_DELETE_SELF 0x00000400`.
pub const IN_DELETE_SELF: u32 = 0x0000_0400;

/// An event bit: the watched folder itself was renamed. The watch stays on
/// the folder, now at another path. `sys/inotify.h`: `#define IN_MOVE_SELF
/// 0x00000800`.
pub const IN_MOVE_SELF: u32 = 0x0000_0800;

/// An event bit, given whatever was asked: the file system holding the
/// watched folder was unmounted. An [`IN_IGNORED`] follows.
/// `sys/inotify.h`: `#define IN_UNMOUNT 0x00002000`.
pub const IN_UNMOUNT: u32 = 0x0000_2000;

/// An event bit, given whatever was asked, with a watch descriptor of -1:
/// the instance's queue of events was full, and events were lost.
/// `sys/inotify.h`: `#define IN_Q_OVERFLOW 0x00004000`.
pub const IN_Q_OVERFLOW: u32 = 0x0000_4000;

/// An event bit, given whatever was asked: the watch was removed, by
/// [`inotify_rm_watch`] or because its folder was removed or unmounted.
/// Its descriptor reports nothing more. `sys/inotify.h`: `#define
/// IN_IGNORED 0x00008000`.
pub const IN_IGNORED: u32 = 0x0000_8000;

/// An [`inotify_add_watch`] flag: watch the path only if it is a folder,
/// else fail with [`ENOTDIR`]. `sys/inotify.h`: `#define IN_ONLYDIR
/// 0x01000000`.
pub const IN_ONLYDIR: u32 = 0x0100_0000;

/// An [`inotify_add_watch`] flag: a symbolic link at the path's last name
/// is not followed. With [`IN_ONLYDIR`], a link there fails with
/// [`ENOTDIR`]. Links in the folders before it are followed.
/// `sys/inotify.h`: `#define IN_DONT_FOLLOW 0x02000000`.
pub const IN_DONT_FOLLOW: u32 = 0x0200_0000;

/// An [`inotify_add_watch`] flag: no events for an entry once it is
/// removed from the folder, though a program still holds it open.
/// `sys/inotify.h`: `#define IN_EXCL_UNLINK 0x04000000`.
pub const IN_EXCL_UNLINK: u32 = 0x0400_0000;

/// An event bit: the entry the event is about is a folder.
/// `sys/inotify.h`: `#define IN_ISDIR 0x40000000`.
pub const IN_ISDIR: u32 = 0x4000_0000;

/// The error of [`inotify_init1`] when the user has as many inotify
/// instances as `/proc/sys/fs/inotify/max_user_instances` allows, or the
/// process as many descriptors open as it may.
/// `asm-generic/errno-base.h`: `#define EMFILE 24`.
pub const EMFILE: c_int = 24;

/// The error of [`inotify_add_watch`] when the user has as many watches as
/// `/proc/sys/fs/inotify/max_user_watches` allows, or the kernel could not
/// allocate one (inotify_add_watch(2)).
/// `asm-generic/errno-base.h`: `#define ENOSPC 28`.
pub const ENOSPC: c_int = 28;

/// The error of [`inotify_rm_watch`] when the watch descriptor is not one
/// of the instance's: never made, or removed already, as the kernel
/// removes the watch of a folder that was removed.
/// `asm-generic/errno-base.h`: `#define EINVAL 22`.
pub const EINVAL: c_int = 22;

/// The fixed part of one event read from an inotify instance's descriptor.
/// The entry's name follows it: `len` bytes, the name and at least one NUL
/// after it, padded so that the next event is aligned; `len` is 0 for an
/// event about the watched folder itself.
/// `sys/inotify.h`: `struct inotify_event { int wd; uint32_t mask;
/// uint32_t cookie; uint32_t len; char name __flexarr; };`
///
/// The name, a flexible array, is not a field. A reader takes the fields
/// from the bytes it read at their offsets, as `cargobay-platform` does, so
/// no event's bytes need be aligned.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct inotify_event {
    /// The watch the event is about, as [`inotify_add_watch`] returned it;
    /// -1 with [`IN_Q_OVERFLOW`].
    pub wd: c_int,
    /// What happened: the event bits, with [`IN_ISDIR`].
    pub mask: u32,
    /// The number that pairs an [`IN_MOVED_FROM`] with its [`IN_MOVED_TO`];
    /// 0 otherwise.
    pub cookie: u32,
    /// The bytes of the name after this part, NULs included.
    pub len: u32,
}

const _: () = assert!(size_of::<inotify_event>() == 16);
const _: () = assert!(align_of::<inotify_event>() == 4);
const _: () = assert!(offset_of!(inotify_event, wd) == 0);
const _: () = assert!(offset_of!(inotify_event, mask) == 4);
const _: () = assert!(offset_of!(inotify_event, cookie) == 8);
const _: () = assert!(offset_of!(inotify_event, len) == 12);

unsafe extern "C" {
    /// Makes an inotify instance with `flags` ([`IN_CLOEXEC`],
    /// [`IN_NONBLOCK`]) and returns its descriptor, or -1 with `errno` set:
    /// [`EMFILE`] past the limits its documentation names (inotify_init(2)).
    /// `sys/inotify.h`: `extern int inotify_init1 (int __flags)`.
    ///
    /// `std` watches no file. So it is declared, for `platform::watch`
    /// (M4.21, ADR-0097). It takes no pointer and no descriptor, so it is
    /// `safe` (ADR-0074).
    ///
    /// The descriptor is ours. Wrap it in `OwnedFd` as soon as the call
    /// succeeds, which closes it, and every watch with it, on drop; read
    /// its events through `std::fs::File`.
    pub safe fn inotify_init1(flags: c_int) -> c_int;

    /// Watches the folder at `pathname` for the events in `mask`, with the
    /// flags [`IN_ONLYDIR`], [`IN_DONT_FOLLOW`] and [`IN_EXCL_UNLINK`], and
    /// returns the watch's descriptor, or -1 with `errno` set: [`ENOSPC`]
    /// past the limit on watches, [`ENOTDIR`] for something that is not a
    /// folder with [`IN_ONLYDIR`], `ENOENT` when the path is not there and
    /// `EACCES` when it cannot be read (inotify_add_watch(2)). A folder
    /// the instance already watches, by any path, gives its watch's
    /// descriptor again, with `mask` in place of the old one.
    /// `sys/inotify.h`: `extern int inotify_add_watch (int __fd, const
    /// char *__name, uint32_t __mask)`.
    ///
    /// # Safety
    ///
    /// - `pathname` points to a NUL-terminated string that stays valid
    ///   during the call.
    /// - `fd` is an inotify instance's descriptor that the caller holds
    ///   open during the call.
    pub fn inotify_add_watch(fd: c_int, pathname: *const c_char, mask: u32) -> c_int;

    /// Removes the watch `wd` from the instance, and returns 0, or -1 with
    /// `errno` set: [`EINVAL`] when `wd` is not one of its watches
    /// (inotify_rm_watch(2)). An [`IN_IGNORED`] event for it follows.
    /// `sys/inotify.h`: `extern int inotify_rm_watch (int __fd, int
    /// __wd)`.
    ///
    /// # Safety
    ///
    /// `fd` is an inotify instance's descriptor that the caller holds open
    /// during the call.
    pub fn inotify_rm_watch(fd: c_int, wd: c_int) -> c_int;
}

// ---------------------------------------------------------------------------
// The locale
// ---------------------------------------------------------------------------

/// A [`setlocale`] category: how bytes are read as characters, and which
/// characters are letters. Xlib's input methods read and compose typed
/// text in it.
/// `locale.h`: `#define LC_CTYPE __LC_CTYPE`, and `bits/locale.h`:
/// `#define __LC_CTYPE 0`.
pub const LC_CTYPE: c_int = 0;

unsafe extern "C" {
    /// Sets the C library's locale for `category` ([`LC_CTYPE`]) and
    /// returns its new name, or returns null, changing nothing, if the
    /// locale is not installed. A null `locale` changes nothing and returns
    /// the current name; an empty one takes the locale from the
    /// environment (`LC_ALL`, then the category's own variable, then
    /// `LANG`). Every program starts in the "C" locale, and Rust's runtime
    /// never changes it.
    /// `locale.h`: `extern char *setlocale (int __category, const char
    /// *__locale)`.
    ///
    /// The name belongs to the C library: do not free it. It is valid
    /// until the next call of `setlocale`.
    ///
    /// # Safety
    ///
    /// - `locale` is null or points to a NUL-terminated string.
    /// - No other thread is calling `setlocale`, nor reading the locale in
    ///   a way that breaks if it changes meanwhile: glibc marks it
    ///   `MT-Unsafe const:locale env`.
    pub fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
}

#[cfg(test)]
mod tests {
    use core::ffi::CStr;
    use std::fs::{self, File};
    use std::io::{self, ErrorKind, Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::path::Path;

    use super::*;

    #[test]
    fn the_program_itself_can_be_opened_and_searched() {
        // SAFETY: a null name asks for the program itself, which loads
        // nothing new.
        let program = unsafe { dlopen(core::ptr::null(), RTLD_NOW | RTLD_LOCAL) };
        assert!(!program.is_null());

        // SAFETY: the handle is the one just opened, and the name is a C
        // string.
        let found = unsafe { dlsym(program, c"malloc".as_ptr()) };
        assert!(!found.is_null());

        // SAFETY: as above.
        let absent = unsafe { dlsym(program, c"cargobay_sys_has_no_such_symbol".as_ptr()) };
        assert!(absent.is_null());
    }

    #[test]
    fn a_library_that_does_not_exist_fails_with_a_message() {
        let name = c"libcargobay-sys-has-no-such-library.so.0";
        // SAFETY: the name is a C string. No such library exists, so
        // nothing is loaded.
        let handle = unsafe { dlopen(name.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
        assert!(handle.is_null());

        let message = dlerror();
        assert!(!message.is_null());
        // SAFETY: `dlerror` returned a NUL-terminated string that stays
        // valid until this thread calls a `dl*` function again, which it
        // does not do while `message` is in use.
        let message = unsafe { CStr::from_ptr(message) }.to_string_lossy();
        assert!(
            message.contains("libcargobay-sys-has-no-such-library.so.0"),
            "{message}"
        );

        // Reading the message cleared it.
        assert!(dlerror().is_null());
    }

    /// A pipe made as the waker's self-pipe is to be made (M2.2): its read
    /// end and its write end, both close-on-exec and non-blocking.
    fn pipe() -> (OwnedFd, OwnedFd) {
        let mut fds: [c_int; 2] = [-1; 2];
        // SAFETY: `fds` is two `c_int`s that only this function uses, and
        // `pipe2` writes nothing else.
        let result = unsafe { pipe2(fds.as_mut_ptr(), O_CLOEXEC | O_NONBLOCK) };
        assert_eq!(result, 0, "pipe2: {}", io::Error::last_os_error());
        // SAFETY: `pipe2` succeeded, so `fds[0]` is an open descriptor, and
        // nothing else owns it or closes it.
        let read_end = unsafe { OwnedFd::from_raw_fd(fds[0]) };
        // SAFETY: as above, for `fds[1]`.
        let write_end = unsafe { OwnedFd::from_raw_fd(fds[1]) };
        (read_end, write_end)
    }

    /// Polls `fds` once, without waiting, and returns what `poll` returned.
    fn poll_now(fds: &mut [pollfd]) -> c_int {
        let count = nfds_t::try_from(fds.len()).expect("a few entries fit in nfds_t");
        // SAFETY: `fds` is `count` initialized entries that this function
        // borrows mutably for the call, and a timeout of 0 does not wait.
        unsafe { poll(fds.as_mut_ptr(), count, 0) }
    }

    fn watching(fd: &OwnedFd) -> pollfd {
        pollfd {
            fd: fd.as_raw_fd(),
            events: POLLIN,
            revents: -1,
        }
    }

    /// Says on standard error, as the gate counts it, that `test` skipped.
    fn skipped(test: &str, reason: &str) {
        let _ = writeln!(io::stderr(), "SKIPPED: {test}: {reason}");
    }

    /// The file status flags of `fd`, with `O_CLOEXEC` for the descriptor's
    /// close-on-exec flag, as `/proc/self/fdinfo` shows them (in octal).
    fn flags(fd: &OwnedFd) -> c_int {
        let path = format!("/proc/self/fdinfo/{}", fd.as_raw_fd());
        let info = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
        let octal = info
            .lines()
            .find_map(|line| line.strip_prefix("flags:"))
            .unwrap_or_else(|| panic!("{path} has no flags: line: {info:?}"));
        c_int::from_str_radix(octal.trim(), 8)
            .unwrap_or_else(|error| panic!("{path}: flags {octal:?}: {error}"))
    }

    #[test]
    fn pipe2_makes_both_ends_close_on_exec_and_non_blocking() {
        let test = "pipe2_makes_both_ends_close_on_exec_and_non_blocking";
        if !Path::new("/proc/self/fdinfo").is_dir() {
            skipped(test, "/proc is not mounted, so the flags cannot be read");
            return;
        }
        let (read_end, write_end) = pipe();
        for (end, fd) in [("read", &read_end), ("write", &write_end)] {
            let flags = flags(fd);
            assert_eq!(flags & O_CLOEXEC, O_CLOEXEC, "{end} end: {flags:#o}");
            assert_eq!(flags & O_NONBLOCK, O_NONBLOCK, "{end} end: {flags:#o}");
        }
    }

    #[test]
    fn an_empty_pipe_refuses_a_read_and_a_full_one_a_write_rather_than_wait() {
        let test = "an_empty_pipe_refuses_a_read_and_a_full_one_a_write_rather_than_wait";
        if !Path::new("/proc/self/fdinfo").is_dir() {
            skipped(
                test,
                "/proc is not mounted, so blocking ends cannot be ruled out first",
            );
            return;
        }
        let (read_end, write_end) = pipe();
        // An end that blocks would hang this test rather than fail it.
        for (end, fd) in [("read", &read_end), ("write", &write_end)] {
            assert_ne!(flags(fd) & O_NONBLOCK, 0, "the {end} end would block");
        }
        let mut reader = File::from(read_end);
        let mut writer = File::from(write_end);

        let read = reader.read(&mut [0; 16]);
        assert_eq!(
            read.map_err(|error| error.kind()),
            Err(ErrorKind::WouldBlock)
        );

        // A pipe holds 16 pages (64 KiB with 4 KiB pages) unless it is
        // resized; 16 MiB is well past any size it could have here.
        let chunk = [0_u8; 4096];
        let mut written = 0_usize;
        let refused = loop {
            match writer.write(&chunk) {
                Ok(count) => written += count,
                Err(error) => break error.kind(),
            }
            assert!(
                written <= 16 << 20,
                "the pipe took {written} bytes and never filled"
            );
        };
        assert_eq!(refused, ErrorKind::WouldBlock, "after {written} bytes");
        assert!(written > 0);
    }

    #[test]
    fn poll_reports_nothing_until_a_byte_arrives_and_then_pollin() {
        let (read_end, write_end) = pipe();

        let mut fds = [watching(&read_end)];
        assert_eq!(poll_now(&mut fds), 0);
        assert_eq!(fds[0].revents, 0);

        // The writer stays open: closing it would add a hang-up.
        let mut writer = File::from(write_end);
        writer
            .write_all(&[1])
            .expect("one byte fits in an empty pipe");
        let mut fds = [watching(&read_end)];
        assert_eq!(poll_now(&mut fds), 1);
        assert_eq!(fds[0].revents, POLLIN);
        drop(writer);
    }

    #[test]
    fn poll_reports_a_hang_up_unasked_and_counts_only_ready_entries() {
        let (read_end, write_end) = pipe();
        let (quiet, _quiet_writer) = pipe();
        // Closing the only write end hangs up the read end.
        drop(write_end);

        let mut fds = [
            pollfd {
                fd: read_end.as_raw_fd(),
                events: 0,
                revents: -1,
            },
            watching(&quiet),
            // A negative descriptor is skipped.
            pollfd {
                fd: -1,
                events: POLLIN,
                revents: -1,
            },
        ];
        assert_eq!(poll_now(&mut fds), 1);
        assert_eq!(fds[0].revents, POLLHUP, "{:#x}", fds[0].revents);
        assert_eq!(fds[1].revents, 0);
        assert_eq!(fds[2].revents, 0);
    }

    #[test]
    fn poll_with_no_entries_times_out() {
        assert_eq!(poll_now(&mut []), 0);
    }

    /// Writes one byte to `fd` with [`write`], as `Waker::wake` does, and
    /// returns what `write` returned, with the error it set if it failed.
    fn write_one(fd: &OwnedFd) -> Result<isize, io::Error> {
        let byte = [1_u8];
        // SAFETY: `byte` is one readable byte, and `fd` is open: this
        // function borrows it for the call.
        let written = unsafe { write(fd.as_raw_fd(), byte.as_ptr().cast(), byte.len()) };
        if written < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(written)
        }
    }

    #[test]
    fn write_puts_a_byte_in_the_pipe_and_refuses_a_full_one_rather_than_wait() {
        let test = "write_puts_a_byte_in_the_pipe_and_refuses_a_full_one_rather_than_wait";
        if !Path::new("/proc/self/fdinfo").is_dir() {
            skipped(
                test,
                "/proc is not mounted, so a blocking write end cannot be ruled out first",
            );
            return;
        }
        let (read_end, write_end) = pipe();
        // An end that blocks would hang this test rather than fail it.
        assert_ne!(
            flags(&write_end) & O_NONBLOCK,
            0,
            "the write end would block"
        );

        assert_eq!(write_one(&write_end).ok(), Some(1));
        let mut reader = File::from(read_end);
        let mut buffer = [0_u8; 4];
        assert_eq!(reader.read(&mut buffer).ok(), Some(1));
        assert_eq!(buffer[0], 1);

        // Fill the pipe; then one more byte is refused at once. 16 MiB is
        // well past any size it could have here.
        let mut written = 0_usize;
        let refused = loop {
            match write_one(&write_end) {
                Ok(count) => written += usize::try_from(count).unwrap_or(0),
                Err(error) => break error.kind(),
            }
            assert!(
                written <= 16 << 20,
                "the pipe took {written} bytes and never filled"
            );
        };
        assert_eq!(refused, ErrorKind::WouldBlock, "after {written} bytes");
        assert!(written > 0);
    }

    #[test]
    fn write_of_nothing_writes_nothing() {
        let (read_end, write_end) = pipe();
        // SAFETY: no byte is read from the dangling pointer, since `n` is
        // 0, and `write_end` is open.
        let written = unsafe { write(write_end.as_raw_fd(), core::ptr::dangling(), 0) };
        assert_eq!(written, 0);
        let mut fds = [watching(&read_end)];
        assert_eq!(poll_now(&mut fds), 0);
    }

    /// The real, effective, saved and file-system ids that
    /// `/proc/self/status` gives on its `field` line (`Uid:` or `Gid:`),
    /// or `None` without `/proc`.
    fn status_ids(field: &str) -> Option<[u32; 4]> {
        let status = fs::read_to_string("/proc/self/status").ok()?;
        let line = status.lines().find_map(|line| line.strip_prefix(field))?;
        let ids: Vec<u32> = line
            .split_whitespace()
            .map(|id| id.parse().expect("an id is a number"))
            .collect();
        Some(ids.try_into().expect("four ids"))
    }

    #[test]
    fn the_effective_user_and_group_are_the_ones_the_kernel_reports() {
        let test = "the_effective_user_and_group_are_the_ones_the_kernel_reports";
        let (Some(uid), Some(gid)) = (status_ids("Uid:"), status_ids("Gid:")) else {
            skipped(test, "/proc is not mounted, so the ids cannot be read");
            return;
        };
        // Real, effective, saved and file-system: the second is ours, and
        // the fourth, which a new file takes, is the same, since nothing
        // here calls setfsuid or setfsgid.
        assert_eq!(geteuid(), uid[1]);
        assert_eq!(getegid(), gid[1]);
        assert_eq!(uid[3], uid[1]);
        assert_eq!(gid[3], gid[1]);
    }

    #[test]
    fn a_new_file_takes_the_effective_user_and_the_mode_bits_mean_what_they_say() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};

        /// Removes the test's folder when the test passes; a failing test
        /// leaves it behind to look at.
        struct Remove<'a>(&'a Path);
        impl Drop for Remove<'_> {
            fn drop(&mut self) {
                if !std::thread::panicking() {
                    let _ = fs::remove_dir_all(self.0);
                }
            }
        }

        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is after 1970");
        let dir = std::env::temp_dir().join(format!(
            "cargobay-sys-libc-owner-{}-{}",
            std::process::id(),
            since.as_nanos()
        ));
        fs::create_dir(&dir).expect("create a fresh test directory");
        let _remove = Remove(&dir);
        let file = dir.join("new");
        File::create(&file).expect("create a file");
        let made = fs::metadata(&file).expect("read the file's metadata");
        assert_eq!(made.uid(), geteuid());
        // The group is the folder's when the folder has the setgid bit.
        let folder = fs::metadata(&dir).expect("read the folder's metadata");
        let group = if folder.mode() & S_ISGID == 0 {
            getegid()
        } else {
            folder.gid()
        };
        assert_eq!(made.gid(), group);

        // std's permissions are the mode's permission bits, and the
        // setgid bit is the one std sets with 0o2000.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o2755))
            .expect("set the folder's setgid bit");
        let mode = fs::metadata(&dir).expect("read the folder again").mode();
        assert_eq!(mode & ALLPERMS, 0o2755, "{mode:#o}");
        assert_ne!(mode & S_ISGID, 0, "{mode:#o}");
        assert_ne!(
            mode & !ALLPERMS,
            0,
            "the rest is the file's type: {mode:#o}"
        );
        let inside = dir.join("inside");
        File::create(&inside).expect("create a file in the setgid folder");
        assert_eq!(
            fs::metadata(&inside).expect("read its metadata").gid(),
            fs::metadata(&dir).expect("read the folder").gid(),
            "a file in a setgid folder takes the folder's group"
        );
    }

    /// A fresh folder in the temporary folder, removed when the test
    /// passes; a failing test leaves it behind to look at.
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let since = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is after 1970");
            let dir = std::env::temp_dir().join(format!(
                "cargobay-sys-libc-{name}-{}-{}",
                std::process::id(),
                since.as_nanos()
            ));
            fs::create_dir(&dir).expect("create a fresh test directory");
            Scratch(dir)
        }

        /// `name` inside the folder, as a C string.
        fn c_path(&self, name: &str) -> std::ffi::CString {
            use std::os::unix::ffi::OsStrExt;
            std::ffi::CString::new(self.0.join(name).as_os_str().as_bytes())
                .expect("a test path holds no NUL")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }

    /// The length `getxattr` gives for `name` of `path`, or its `errno`.
    fn attribute_length(path: &CStr, name: &CStr) -> Result<isize, Option<i32>> {
        // SAFETY: both are C strings that live through the call, and a
        // size of 0 asks only for the length, so the null value is never
        // written.
        let length = unsafe { getxattr(path.as_ptr(), name.as_ptr(), core::ptr::null_mut(), 0) };
        if length < 0 {
            Err(io::Error::last_os_error().raw_os_error())
        } else {
            Ok(length)
        }
    }

    #[test]
    fn a_missing_attribute_is_enodata_or_eopnotsupp_and_a_missing_file_enoent() {
        let scratch = Scratch::new("xattr-missing");
        File::create(scratch.0.join("file")).expect("create a file");
        let found = attribute_length(&scratch.c_path("file"), c"user.cargobay-sys-absent");
        assert!(
            matches!(found, Err(Some(ENODATA | EOPNOTSUPP))),
            "{found:?}"
        );
        // A POSIX access control list is kept only while it says more
        // than the mode bits, so a new file has none.
        let acl = attribute_length(&scratch.c_path("file"), c"system.posix_acl_access");
        assert!(matches!(acl, Err(Some(ENODATA | EOPNOTSUPP))), "{acl:?}");
        let missing = attribute_length(&scratch.c_path("absent"), c"user.cargobay-sys-absent");
        let kind = missing
            .err()
            .flatten()
            .map(|errno| io::Error::from_raw_os_error(errno).kind());
        assert_eq!(kind, Some(ErrorKind::NotFound), "{missing:?}");
    }

    #[test]
    fn an_attribute_set_reads_back_its_length_and_value() {
        let test = "an_attribute_set_reads_back_its_length_and_value";
        let scratch = Scratch::new("xattr-set");
        File::create(scratch.0.join("file")).expect("create a file");
        let path = scratch.c_path("file");
        let name = c"user.cargobay-sys-test";
        let value = *b"cargobay";
        // SAFETY: both are C strings that live through the call, and
        // `value` holds the 8 bytes the call reads.
        let set = unsafe {
            setxattr(
                path.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
            )
        };
        if set != 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(EOPNOTSUPP) {
                skipped(
                    test,
                    "the temporary folder's file system keeps no user attributes",
                );
                return;
            }
            panic!("setxattr failed: {error}");
        }
        assert_eq!(attribute_length(&path, name), Ok(8));
        let mut read = [0_u8; 8];
        // SAFETY: as above, and `read` holds the 8 bytes the call may
        // write.
        let length = unsafe {
            getxattr(
                path.as_ptr(),
                name.as_ptr(),
                read.as_mut_ptr().cast(),
                read.len(),
            )
        };
        assert_eq!(length, 8);
        assert_eq!(read, value);
    }

    /// The folder `dir` held open to look names up in, as `platform` holds
    /// a root, with `std`'s `open`: `O_PATH` and `O_DIRECTORY`.
    fn hold(dir: &Path) -> OwnedFd {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(O_PATH | O_DIRECTORY)
            .open(dir)
            .expect("hold the folder open")
            .into()
    }

    /// Opens `name` in the folder `dir` with `flags`, or gives `errno`.
    fn open_in(dir: &OwnedFd, name: &CStr, flags: c_int) -> Result<OwnedFd, Option<i32>> {
        // SAFETY: `name` is a C string that lives through the call, `dir`
        // is held open by the borrow, and `flags` holds neither `O_CREAT`
        // nor `O_TMPFILE`, so no mode is read.
        let fd = unsafe { openat(dir.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error().raw_os_error());
        }
        // SAFETY: `openat` succeeded, so `fd` is an open descriptor that
        // nothing else owns or closes.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    /// Makes a FIFO at `path`, or gives `errno`.
    fn fifo(path: &CStr) -> Result<(), Option<i32>> {
        // SAFETY: `path` is a C string that lives through the call.
        if unsafe { mkfifo(path.as_ptr(), 0o600) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error().raw_os_error())
        }
    }

    const FOLDER: c_int = O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC;
    const READ: c_int = O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_NOCTTY | O_CLOEXEC;

    #[test]
    fn openat_opens_a_name_in_the_folder_it_holds_and_reads_it() {
        let scratch = Scratch::new("openat-read");
        fs::create_dir(scratch.0.join("a")).expect("make a folder");
        fs::write(scratch.0.join("a/f"), b"inside").expect("write a file");
        let root = hold(&scratch.0);
        let a = open_in(&root, c"a", FOLDER).expect("open the folder by its name");
        let f = open_in(&a, c"f", READ).expect("open the file by its name");
        let mut text = String::new();
        File::from(f).read_to_string(&mut text).expect("read it");
        assert_eq!(text, "inside");
        // Missing names are ENOENT.
        let missing = open_in(&a, c"absent", READ).err().flatten();
        assert_eq!(
            missing.map(|errno| io::Error::from_raw_os_error(errno).kind()),
            Some(ErrorKind::NotFound)
        );
    }

    #[test]
    fn a_folder_held_open_is_read_after_a_link_takes_its_name() {
        let scratch = Scratch::new("openat-held");
        fs::create_dir_all(scratch.0.join("root/a")).expect("make a folder");
        fs::create_dir(scratch.0.join("outside")).expect("make another");
        fs::write(scratch.0.join("root/a/f"), b"inside").expect("write a file");
        fs::write(scratch.0.join("outside/f"), b"outside").expect("write another");
        let root = hold(&scratch.0.join("root"));
        let a = open_in(&root, c"a", FOLDER).expect("open the folder");
        // Another program moves the folder away and puts a link at its
        // name: the descriptor still names the folder it opened.
        fs::rename(scratch.0.join("root/a"), scratch.0.join("root/moved")).expect("move it");
        std::os::unix::fs::symlink(scratch.0.join("outside"), scratch.0.join("root/a"))
            .expect("link the name outside");
        let mut text = String::new();
        File::from(open_in(&a, c"f", READ).expect("open the file"))
            .read_to_string(&mut text)
            .expect("read it");
        assert_eq!(text, "inside");
        // Opened again by its name, the link is refused.
        assert_eq!(open_in(&root, c"a", FOLDER).err(), Some(Some(ENOTDIR)));
    }

    #[test]
    fn o_nofollow_refuses_a_link_and_o_directory_a_file() {
        let scratch = Scratch::new("openat-links");
        fs::create_dir(scratch.0.join("a")).expect("make a folder");
        fs::write(scratch.0.join("f"), b"").expect("write a file");
        std::os::unix::fs::symlink("a", scratch.0.join("to-a")).expect("link to the folder");
        std::os::unix::fs::symlink("f", scratch.0.join("to-f")).expect("link to the file");
        let root = hold(&scratch.0);
        // A link where a folder is to be is not a folder.
        assert_eq!(open_in(&root, c"to-a", FOLDER).err(), Some(Some(ENOTDIR)));
        // Nor is a file.
        assert_eq!(open_in(&root, c"f", FOLDER).err(), Some(Some(ENOTDIR)));
        // A link at the name opened for reading is ELOOP.
        assert_eq!(open_in(&root, c"to-f", READ).err(), Some(Some(ELOOP)));
        // With `O_PATH` the link itself opens, and says it is one.
        let link =
            open_in(&root, c"to-f", O_PATH | O_NOFOLLOW | O_CLOEXEC).expect("open the link itself");
        let kind = File::from(link)
            .metadata()
            .expect("its metadata")
            .file_type();
        assert!(kind.is_symlink(), "{kind:?}");
    }

    #[test]
    fn a_fifo_opened_with_o_path_or_o_nonblock_does_not_wait() {
        use std::os::unix::fs::FileTypeExt;
        let scratch = Scratch::new("openat-fifo");
        fifo(&scratch.c_path("pipe")).expect("make a FIFO");
        assert!(
            fs::symlink_metadata(scratch.0.join("pipe"))
                .expect("its metadata")
                .file_type()
                .is_fifo()
        );
        // A second FIFO at the name is EEXIST.
        let again = fifo(&scratch.c_path("pipe")).err().flatten();
        assert_eq!(
            again.map(|errno| io::Error::from_raw_os_error(errno).kind()),
            Some(ErrorKind::AlreadyExists)
        );
        let root = hold(&scratch.0);
        // No writer ever comes, so an open that waited would never return
        // and the test would hang: these return at once.
        let looked =
            open_in(&root, c"pipe", O_PATH | O_NOFOLLOW | O_CLOEXEC).expect("look at the FIFO");
        let kind = File::from(looked)
            .metadata()
            .expect("its metadata")
            .file_type();
        assert!(kind.is_fifo(), "{kind:?}");
        let opened = open_in(&root, c"pipe", READ).expect("open the FIFO without waiting");
        assert_eq!(flags(&opened) & O_NONBLOCK, O_NONBLOCK);
    }

    #[test]
    fn a_unix_socket_is_not_opened_and_gives_enxio() {
        let scratch = Scratch::new("openat-socket");
        let _listener = std::os::unix::net::UnixListener::bind(scratch.0.join("socket"))
            .expect("make a socket");
        let root = hold(&scratch.0);
        assert_eq!(open_in(&root, c"socket", READ).err(), Some(Some(ENXIO)));
    }

    /// How a save makes its temporary file (M4.20).
    const CREATE: c_int = O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC;

    /// Makes `name` in the folder `dir` with [`CREATE`] and `mode`, or
    /// gives `errno`.
    fn create_in(dir: &OwnedFd, name: &CStr, mode: mode_t) -> Result<OwnedFd, Option<i32>> {
        // SAFETY: `name` is a C string that lives through the call, `dir`
        // is held open by the borrow, and `CREATE` holds `O_CREAT`, so the
        // fourth argument, a `mode_t`, is the mode it reads.
        let fd = unsafe { openat(dir.as_raw_fd(), name.as_ptr(), CREATE, mode) };
        if fd < 0 {
            return Err(io::Error::last_os_error().raw_os_error());
        }
        // SAFETY: `openat` succeeded, so `fd` is an open descriptor that
        // nothing else owns or closes.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    /// Renames `from` to `to`, both in the folder `dir`, or gives `errno`.
    fn rename_in(dir: &OwnedFd, from: &CStr, to: &CStr) -> Result<(), Option<i32>> {
        // SAFETY: `from` and `to` are C strings that live through the call,
        // and `dir` is held open by the borrow.
        let renamed =
            unsafe { renameat(dir.as_raw_fd(), from.as_ptr(), dir.as_raw_fd(), to.as_ptr()) };
        if renamed == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error().raw_os_error())
        }
    }

    /// Removes `name` from the folder `dir`, or gives `errno`.
    fn unlink_in(dir: &OwnedFd, name: &CStr) -> Result<(), Option<i32>> {
        // SAFETY: `name` is a C string that lives through the call, and
        // `dir` is held open by the borrow.
        if unsafe { unlinkat(dir.as_raw_fd(), name.as_ptr(), 0) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error().raw_os_error())
        }
    }

    fn kind(errno: Option<Option<i32>>) -> Option<ErrorKind> {
        errno
            .flatten()
            .map(|errno| io::Error::from_raw_os_error(errno).kind())
    }

    #[test]
    fn o_creat_and_o_excl_make_a_file_with_its_mode_and_refuse_any_name_there() {
        use std::os::unix::fs::{MetadataExt, symlink};
        let scratch = Scratch::new("openat-create");
        fs::write(scratch.0.join("taken"), b"kept").expect("write a file");
        symlink(scratch.0.join("nowhere"), scratch.0.join("dangling")).expect("a link to nothing");
        let root = hold(&scratch.0);
        let made = create_in(&root, c"new", 0o600).expect("make a file");
        assert_eq!(flags(&made) & (O_WRONLY | O_CLOEXEC), O_WRONLY | O_CLOEXEC);
        File::from(made).write_all(b"written").expect("write it");
        let found = fs::symlink_metadata(scratch.0.join("new")).expect("its metadata");
        assert!(found.is_file());
        // The umask only takes bits away, so nobody else may read it.
        assert_eq!(found.mode() & 0o077, 0, "{:o}", found.mode());
        assert_eq!(fs::read(scratch.0.join("new")).expect("read"), b"written");
        // A file at the name stays as it was.
        let taken = create_in(&root, c"taken", 0o600).err();
        assert_eq!(kind(taken), Some(ErrorKind::AlreadyExists));
        assert_eq!(fs::read(scratch.0.join("taken")).expect("read"), b"kept");
        // A link to nothing is neither followed nor replaced.
        let dangling = create_in(&root, c"dangling", 0o600).err();
        assert_eq!(kind(dangling), Some(ErrorKind::AlreadyExists));
        assert!(
            !scratch.0.join("nowhere").exists(),
            "nothing made through it"
        );
        let link = fs::symlink_metadata(scratch.0.join("dangling")).expect("its metadata");
        assert!(link.file_type().is_symlink());
    }

    #[test]
    fn renameat_replaces_a_link_at_the_new_name_never_the_file_it_names() {
        use std::os::unix::fs::symlink;
        let scratch = Scratch::new("renameat");
        fs::create_dir_all(scratch.0.join("root/a")).expect("make a folder");
        fs::create_dir(scratch.0.join("outside")).expect("make another");
        fs::write(scratch.0.join("outside/f"), b"outside").expect("write a file");
        fs::write(scratch.0.join("root/a/new"), b"new").expect("write the new text");
        symlink(scratch.0.join("outside/f"), scratch.0.join("root/a/f")).expect("link outside");
        let root = hold(&scratch.0.join("root"));
        let a = open_in(&root, c"a", FOLDER).expect("open the folder");
        // Another program moves the folder away and links its name outside:
        // the rename is in the folder held.
        fs::rename(scratch.0.join("root/a"), scratch.0.join("root/moved")).expect("move it");
        symlink(scratch.0.join("outside"), scratch.0.join("root/a")).expect("link outside");
        rename_in(&a, c"new", c"f").expect("rename");
        let renamed = fs::symlink_metadata(scratch.0.join("root/moved/f")).expect("its metadata");
        assert!(renamed.is_file(), "the link itself was replaced");
        assert_eq!(
            fs::read(scratch.0.join("root/moved/f")).expect("read"),
            b"new"
        );
        assert_eq!(
            fs::read(scratch.0.join("outside/f")).expect("read"),
            b"outside"
        );
        assert!(!scratch.0.join("root/moved/new").exists());
        // A name that is not there.
        let missing = rename_in(&a, c"absent", c"f").err();
        assert_eq!(kind(missing), Some(ErrorKind::NotFound));
    }

    #[test]
    fn unlinkat_removes_a_name_in_the_folder_held_and_a_link_itself() {
        use std::os::unix::fs::symlink;
        let scratch = Scratch::new("unlinkat");
        fs::create_dir_all(scratch.0.join("root/a/sub")).expect("make folders");
        fs::create_dir(scratch.0.join("outside")).expect("make another");
        fs::write(scratch.0.join("outside/f"), b"outside").expect("write a file");
        fs::write(scratch.0.join("outside/t"), b"outside").expect("write another");
        fs::write(scratch.0.join("root/a/t"), b"temporary").expect("write the file to remove");
        symlink(scratch.0.join("outside/f"), scratch.0.join("root/a/f")).expect("link outside");
        let root = hold(&scratch.0.join("root"));
        let a = open_in(&root, c"a", FOLDER).expect("open the folder");
        unlink_in(&a, c"f").expect("remove the link");
        assert!(fs::symlink_metadata(scratch.0.join("root/a/f")).is_err());
        assert_eq!(
            fs::read(scratch.0.join("outside/f")).expect("read"),
            b"outside"
        );
        // Moved and linked outside: the name is removed from the folder held.
        fs::rename(scratch.0.join("root/a"), scratch.0.join("root/moved")).expect("move it");
        symlink(scratch.0.join("outside"), scratch.0.join("root/a")).expect("link outside");
        unlink_in(&a, c"t").expect("remove the file");
        assert!(!scratch.0.join("root/moved/t").exists());
        assert_eq!(
            fs::read(scratch.0.join("outside/t")).expect("read"),
            b"outside"
        );
        // A folder is not removed without `AT_REMOVEDIR`.
        let folder = unlink_in(&a, c"sub").err();
        assert_eq!(kind(folder), Some(ErrorKind::IsADirectory));
        assert!(scratch.0.join("root/moved/sub").is_dir());
        let missing = unlink_in(&a, c"t").err();
        assert_eq!(kind(missing), Some(ErrorKind::NotFound));
    }

    /// Watches `path` with the instance `fd`, or gives `errno`.
    fn add_watch(fd: &OwnedFd, path: &CStr, mask: u32) -> Result<c_int, Option<i32>> {
        // SAFETY: `path` is a C string that lives through the call, and `fd`
        // is an inotify instance held open by the borrow.
        let wd = unsafe { inotify_add_watch(fd.as_raw_fd(), path.as_ptr(), mask) };
        if wd < 0 {
            Err(io::Error::last_os_error().raw_os_error())
        } else {
            Ok(wd)
        }
    }

    /// The `u32` at `at` in `bytes`, in the machine's order.
    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        let mut word = [0; 4];
        word.copy_from_slice(&bytes[at..at + 4]);
        u32::from_ne_bytes(word)
    }

    #[test]
    fn inotify_reports_an_entry_made_in_a_watched_folder_and_ends_its_watch() {
        use std::os::unix::fs::symlink;
        let scratch = Scratch::new("inotify");
        fs::create_dir(scratch.0.join("watched")).expect("make a folder");
        symlink(scratch.0.join("watched"), scratch.0.join("link")).expect("link to it");
        let raw = inotify_init1(IN_CLOEXEC | IN_NONBLOCK);
        assert!(raw >= 0, "{}", io::Error::last_os_error());
        // SAFETY: `inotify_init1` succeeded, so `raw` is an open descriptor
        // that nothing else owns.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        let flags = IN_ONLYDIR | IN_DONT_FOLLOW | IN_EXCL_UNLINK;
        let wd = add_watch(&fd, &scratch.c_path("watched"), IN_CREATE | flags).expect("watch");
        // The same folder again gives the same watch.
        assert_eq!(
            add_watch(&fd, &scratch.c_path("watched"), IN_CREATE | flags),
            Ok(wd)
        );
        // A link at the last name is not followed, and is not a folder.
        assert_eq!(
            add_watch(&fd, &scratch.c_path("link"), IN_CREATE | flags),
            Err(Some(ENOTDIR))
        );

        let mut events = File::from(fd);
        let mut bytes = [0_u8; 4096];
        // Nothing waits yet, and the read does not block.
        let empty = events.read(&mut bytes).err().map(|error| error.kind());
        assert_eq!(empty, Some(ErrorKind::WouldBlock));

        fs::write(scratch.0.join("watched/new"), b"").expect("make a file");
        let read = events.read(&mut bytes).expect("read the event");
        let header = size_of::<inotify_event>();
        assert!(read >= header);
        let wd_read = u32_at(&bytes, offset_of!(inotify_event, wd));
        assert_eq!(c_int::from_ne_bytes(wd_read.to_ne_bytes()), wd);
        let mask = u32_at(&bytes, offset_of!(inotify_event, mask));
        assert_eq!(mask, IN_CREATE);
        let len = u32_at(&bytes, offset_of!(inotify_event, len));
        let len = usize::try_from(len).expect("a small length");
        assert_eq!(read, header + len);
        let name = &bytes[header..header + len];
        assert!(name.starts_with(b"new\0"), "{name:?}");
        assert!(name[3..].iter().all(|&byte| byte == 0));

        // SAFETY: the instance is held open by `events`.
        assert_eq!(unsafe { inotify_rm_watch(events.as_raw_fd(), wd) }, 0);
        let read = events.read(&mut bytes).expect("read the end of the watch");
        assert_eq!(read, header);
        assert_eq!(u32_at(&bytes, offset_of!(inotify_event, mask)), IN_IGNORED);
        // A watch removed already is not the instance's.
        // SAFETY: as above.
        assert_eq!(unsafe { inotify_rm_watch(events.as_raw_fd(), wd) }, -1);
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(EINVAL));
    }

    #[test]
    fn the_character_locale_has_a_name() {
        // SAFETY: a null locale only reads the name, and no test of this
        // crate changes it.
        let name = unsafe { setlocale(LC_CTYPE, core::ptr::null()) };
        assert!(!name.is_null());
        // SAFETY: the C library returned a NUL-terminated string, valid
        // until the next `setlocale`, which no test of this crate makes.
        let name = unsafe { CStr::from_ptr(name) };
        assert!(!name.is_empty());
    }
}
