# Subsystem: `cargobay-sys` and `cargobay-platform`

Read `docs/03-platforms.md` for per-OS details. This file defines the crate
structure and the API every other crate sees. The approach follows Nadir's
`nadir-sys`/`nadir-platform`, which already has working X11 and Objective-C
patterns to port.

## `cargobay-sys`: declarations only

- **Contains only:** `#[repr(C)]` types, constants, `unsafe extern` blocks,
  function-pointer type aliases, `dlopen` symbol tables, and layout tests.
- **No behavior:** no wrappers or loops. The only code is the generated
  symbol-table loaders and the message of the error they return; a loader
  allocates only to list the symbols a library lacks.

```
crates/sys/src/
├── lib.rs                # #![allow(unsafe_code)], cfg-gated modules
├── dynlib.rs             # dynlib! macro (crate-private): struct of fn pointers + load(&dyn Library),
│                         # C's `...` included; MissingSymbols naming every symbol a library lacks
├── linux.rs              # the Linux modules; fails the build on a Linux target but x86_64 or aarch64
├── linux/
│   ├── libc.rs           # dlopen/dlsym/dlerror (no dlclose), poll, pipe2 (O_CLOEXEC, O_NONBLOCK),
│   │                     # write (async-signal-safe), setlocale (LC_CTYPE);
│   │                     # geteuid/getegid (safe), uid_t/gid_t/mode_t, S_ISGID, ALLPERMS (M4.10);
│   │                     # getxattr, setxattr (for platform's tests), ENODATA/EOPNOTSUPP/E2BIG (M4.14);
│   │                     # openat (O_RDONLY, O_PATH, O_DIRECTORY, O_NOFOLLOW, O_NOCTTY), ENOTDIR/ELOOP/ENXIO,
│   │                     # mkfifo (for platform's tests) (M4.17; ADR-0089);
│   │                     # inotify_init1 (safe), inotify_add_watch, inotify_rm_watch, inotify_event,
│   │                     # the IN_* bits used, EMFILE/ENOSPC/EINVAL (M4.21; ADR-0097);
│   │                     # later kill (safe, M5.7; ADR-0074),
│   │                     # posix_openpt/grantpt/unlockpt/ptsname_r, setsid, ioctl TIOCSCTTY (M5.9),
│   │                     # termios, ioctl TIOCGWINSZ, sigaction (M7.1)
│   ├── evdev.rs          # the kernel's KEY_* codes that map to a Key; X reports them + 8 (ADR-0039)
│   └── x11.rs            # Display, Window, XEvent (192-byte union), XImage, the error handler,
│                         # font cursors, atoms, the input method and context for typed text…
│                         # the selections and properties of the clipboard (M2.7)…
│                         # and the Xlib table (dynlib!, 50 functions)
├── macos/
│   ├── objc.rs           # objc_* runtime, Class/Sel/Id/BOOL, msg_send! macro
│   ├── foundation.rs appkit.rs coregraphics.rs quartzcore.rs coreservices.rs
└── windows/
    ├── types.rs          # HWND, MSG, RECT, BITMAPINFO, HANDLE…
    ├── kernel32.rs user32.rs gdi32.rs shell32.rs ole32.rs
    └── conpty.rs         # CreatePseudoConsole, ResizePseudoConsole, ClosePseudoConsole
```

### Rules

- Declare **only what is called**, each citing a header or doc URL.
- Use `unsafe`, and declare an OS item, only where neither `std` nor a
  first-party crate without `unsafe` code does the job without losing
  behavior; a function that takes no pointer and no file descriptor is
  declared `safe` (ADR-0074). So children start through
  `std::process::Command` (M5.7), the PTY's child too, with one
  `pre_exec` closure for `setsid` and `TIOCSCTTY` (M5.9), and `sys`
  declares no `fork`, `execve` or `waitpid`. The review behind ADR-0074
  found each `unsafe` block then in the two crates needed while Xlib
  draws the window; an X11 client of Cargobay's own, in safe Rust, is one
  of its alternatives, not planned.
- Declare nothing `std` already gives: `errno` is read with
  `io::Error::last_os_error`, each descriptor Cargobay owns is wrapped
  in `OwnedFd` (one a library owns, such as Xlib's connection, is only
  borrowed, as a `BorrowedFd`, and never closed), and `read` and `write`
  go through `File`. The exception is code that
  must be async-signal-safe, which `std` does not promise for
  `<&File as Write>::write`: for `Waker::wake` and a signal handler,
  `sys` declares `write(2)`, which the waker writes with (M2.2) and the
  terminal's handler is to (M7.1). A self-pipe comes from `pipe2` with
  `O_CLOEXEC | O_NONBLOCK`: `std::io::pipe` cannot make its ends
  non-blocking without `fcntl`, which is variadic, and a socket pair
  would be a socket of Cargobay's own, against `AGENTS.md` rule 8. A
  file beneath a folder is opened with `openat`, one name at a time
  (M4.17, ADR-0089): `std` opens a file only by its whole path, and its
  `std::fs::Dir`, which opens names in a folder it holds, is unstable in
  Rust 1.100.0; the root's own open, once when the folder is held
  (`file::Root`, M4.18, ADR-0091), and every metadata read and close,
  still go through `std`. A save beneath a folder (M4.20, ADR-0095) makes
  its temporary file with `openat` and `O_CREAT | O_EXCL | O_NOFOLLOW`,
  its mode as `openat`'s variadic fourth argument, a `mode_t` (a C
  `unsigned int`, which a variadic call passes unchanged), and renames
  and removes it with `renameat` and `unlinkat` in the folder held:
  `std`'s `rename` and `remove_file` take whole paths, which follow every
  link on the way. Its permission bits go through `std`
  (`File::set_permissions`, `fchmod(2)`).
- Every struct gets `const _: () = assert!(size_of::<T>() == N && align_of::<T>() == A);`
  per target, and `offset_of!` for its fields. An opaque type, which only
  the OS looks inside or which is only passed by pointer (`Display`, `_XGC`),
  has no fields and nothing to assert. The Linux numbers are measured on
  x86_64 and hold on aarch64; `linux.rs` fails the build on any other
  Linux target.
- `extern "system"` for Win32, `extern "C"` elsewhere; edition 2024
  `unsafe extern` blocks.
- `msg_send!` transmutes to the exact signature; never call `objc_msgSend`
  through a varargs prototype.
- Prefer `dlopen`/`LoadLibraryW` for anything not guaranteed present
  (libX11), so Cargobay reports a clear error. A loaded library is never
  closed (`dlclose` is not declared), so a table's function pointers never
  dangle.

## `cargobay-platform`: safe behavior

| Module | Provides |
| :- | :- |
| `window` | `Window::open(&WindowConfig)`, `set_title`, `size` (device pixels) and `logical_size`, `scale`, `set_cursor(CursorShape)`, `is_focused`; the close request is an event |
| `events` | `Window::wait_events(deadline, &mut Vec<Event>)`: `Event::Input` (`core::input::InputEvent`, logical positions), `Resized`, `Exposed`, `CloseRequested`, `Woken`, `Pasted` (see `clipboard`); `Waker` (`Send + Sync + Clone`) that interrupts the wait from any thread |
| `surface` | `present(&Pixels, &[DeviceRect])`: a borrowed BGRA8 view with its size and stride, which `gfx`'s framebuffer hands out, and the damage in device pixels (ADR-0040). X11 `XPutImage`, macOS layer contents, Win32 `SetDIBitsToDevice` |
| `clipboard` | `Selection` (`Clipboard`, `Primary`); `Window::set_selection(selection, text)`, which the window then answers for inside `wait_events`; `Window::request_selection(selection)`, answered by a later `Event::Pasted { selection, text }` (ADR-0042). X11 `CLIPBOARD` and `PRIMARY` |
| `terminal` | For the TUI: raw mode guard (restores on drop, panic and signals), size, resize events, stdin reader |
| `pty` | `Pty::spawn(argv, env, cwd, size)` → master reader/writer, resize, child handle; the child starts through `std::process::Command` (ADR-0074) |
| `process` | Low-level spawn helpers `toolchain` builds on, over `std::process::Command` (ADR-0074): pipes, process groups, kill-tree |
| `watch` | `Watcher::new()`: one inotify instance, `IN_CLOEXEC` and `IN_NONBLOCK`; `watch(folder)` → `WatchId`, one watch a folder (the same folder by two paths is one watch), made with `IN_ONLYDIR`, `IN_DONT_FOLLOW` and `IN_EXCL_UNLINK`, so a link at the folder's own name is refused (`Error::NotAFolder`); `unwatch(id)`, a watch that ended already being no error; `wait(deadline, &mut Vec<Event>)`, which a deadline or a `Waker` from `waker()` ends, as a window's wait: `Event::Entry { watch, name, change, folder }` (`Change`: `Created`, `Modified` for a write, new metadata or a close after writing, `Removed`, `MovedOut`, `MovedIn`), `FolderGone` (the folder removed, renamed or unmounted), `Ended`, `Overflow` and `Woken`; `Error::WatchLimit { limit, current }` past `fs.inotify.max_user_watches` or `max_user_instances`, read from `/proc/sys/fs/inotify`, whose message gives the `sysctl` and `/etc/sysctl.d/` fix (M4.21, ADR-0097). FSEvents from M11.8, `ReadDirectoryChangesW` from M12.2; until then `Error::Unsupported` |
| `paths` | `user_dirs()`: `UserDirs`, the config, data, cache and log folders per OS |
| `file` | `Place::open(&root, relative)`: the folder that holds a file beneath a held `Root`, opened from it one name at a time with `O_NOFOLLOW`, held while a save runs: `look()` the file's name without following a link (`None` when nothing is there, `Error::NotRegularFile` for a link or anything but a regular file), `open_to_write()` the regular file looked at, opened with `O_WRONLY`, `O_NOFOLLOW`, `O_NONBLOCK` and `O_NOCTTY` and checked to be the same file, `create_beside(name, NewFile)` a new file only where nothing is at the name (`NewFile::Private`, 0600, or `NewFile::Usual`, 0666 less the umask), `replace_with(name)` that file renamed over the name with `renameat(2)`, `remove_beside(name)` with `unlinkat(2)`, and `sync_folder()`, skipped where the folder cannot be opened to read or the file system refuses; `set_permissions(&File, bits)`: an open file's permission bits (M4.20, ADR-0095); `metadata(path)`: a file's link count, `Owner` (user and group), permission bits and identity (`FileId`: device, inode number and birth time, M4.12, ADR-0070), links followed, and `metadata_of(&File)` the same for an open file (M4.12); `new_file_owner(folder)`: the owner and group of a file this process makes there (M4.10, ADR-0068); `process_owner()`: this process's effective user and group, which `workspace::trust::check` compares the folders on a path with (M4.14, ADR-0077); `acl(path)`: the `Acl` a file has beside its permission bits (`Posix`, `Nfs4` or `Smb`), links followed, from the length of each attribute that holds one, read through `getxattr(2)`, since `std` reads no extended attribute (M4.14, ADR-0078); `Root::open(path)`: a folder held open to open files beneath, one `O_PATH`, `O_DIRECTORY`, `O_NOFOLLOW` descriptor that its clones share, each name of its path opened in the one before from `/` or the current folder, refusing a link at every name (`Error::NotAFolder`) (M4.18, ADR-0091, ADR-0092); `open_beneath(&root, relative)`: a regular file opened to read beneath a held folder, starting from its descriptor, never its path, each folder on the way opened by its name in the one before with `openat(2)` and `O_NOFOLLOW`, the file's own name checked with `O_PATH` first, which opens no pipe or device, then opened with `O_NOFOLLOW`, `O_NONBLOCK` and `O_NOCTTY` and checked to be the same file, refusing a link at every name (`Error::NotAFolder`, `Error::NotRegularFile`) and a path that is not plain and relative (`Error::NotBeneath`); `open_regular(path)`: the same two opens by the path, links followed, for the user's own files (M4.17, ADR-0087, ADR-0089) |
| `dirs` | Standard tool locations: `android_sdk()`, `rustup_home()` |

### Invariants

- A `Window` is `!Send` and `!Sync`, and every window of the process
  lives on one thread: the first to open one, until all are closed.
  `Window::open` on another thread meanwhile fails with
  `Error::WrongThread`. On Linux this keeps Xlib's calls from
  overlapping.
- `Waker::wake` is async-signal-safe on Unix (one byte to a self-pipe);
  a signal handler that calls it saves and restores `errno`, which a full
  pipe sets.
- `present` cannot read outside its `Pixels` view: `Pixels::new` checks
  that the stride covers a row and the bytes cover every row.
- The crate's error is `platform::Error`, with every variant on every
  system; on a system with no window yet, `Window::open` fails with
  `Error::Unsupported`.
- Dropping a `Pty` or a terminal guard restores state and reaps children.
- No `target_os` cfg appears in the public API; behavior differences are
  documented here and in `docs/03-platforms.md`.
- No clipboard call waits for another program: a paste is asked for and
  answered by a later event, and the owner answers others from
  `wait_events`. Clipboard text never reaches the log, and `Event`'s
  `Debug` shows a pasted or typed text's length, never the text
  (ADR-0043).
- `paths` and `dirs` only find paths: they make no folder. Off Linux they
  fail with `Error::Unsupported` until M11.8 and M12.2.
- A `watch::Watcher` only says which names changed: it reads no file.
  Its watch holds a folder, not a path, so a folder renamed keeps
  reporting under its new name until it is unwatched; a link at a folder
  above the one watched is followed when the watch is made, as inotify
  looks paths up, and the reads that follow go through `file`, which
  follows none (ADR-0097). One wait reads at most 1 MiB of events (64
  reads of 16 KiB), so a flood never holds it, and its descriptors are
  close-on-exec.
- `file` changes nothing but through a `Place` and `set_permissions`,
  which a save uses (M4.20, ADR-0095): a `Place` writes only the regular
  file at its name, opened without following a link, makes a file only
  where nothing is at its name, a dangling link included, and renames
  and removes only names in the folder it holds, so a link put at the
  file's name is what a rename replaces, never the file it names, and a
  link put at a folder on the way leaves every step in the folder held,
  wherever its name now is. Every descriptor it opens is close-on-exec,
  and its folder's is `O_PATH`, only to look names up in. Otherwise it
  opens a file
  only to read it (`open_beneath`, `open_regular`), never waiting on a
  pipe and never reading anything but a regular file: something another
  program puts at a file's name between its two opens is opened without
  waiting and refused, unread. Its metadata follows links as a save does;
  `open_beneath` refuses a link at every name beneath its root, and a
  folder it opened stays the folder it was, whatever is put at its name
  later (M4.17); so does the root itself, which a `Root` holds open from
  `Root::open` until its last clone drops, so a link put at the root's
  path after it opened cannot make a read come from another folder
  (M4.18). `Root::open` refuses a link at every name of the path it is
  given, so for a canonical path, which has none, the folder held is the
  one the path named (ADR-0092). A held root keeps its file system
  mounted: `umount` says it is busy, and after `umount -l` reads go on
  in the detached tree until the last clone drops. Off Linux it fails
  with `Error::Unsupported`
  until M11.8 and M12.2. It reports what the system says, so a file can
  change between the check and a save that relies on it (ADR-0068).

## Tests

- Layout asserts compile on each target.
- Window tests need an X server: M2.2's open a window, present damage
  and read it back with `XGetImage`, wake a wait from another thread
  within 5 ms, end a wait at its deadline, refuse a window on a second
  thread, and record a request the server refused; M2.7's copy text in
  one window and paste it in another, both selections and both ways, a
  1 MiB paste by `INCR`, a window's paste of what it just set, a paste
  with no owner, one with no answer, a selection another window takes,
  pastes over the limit, and the `TARGETS`, `TIMESTAMP` and refused
  targets of an owner; and, from its review, a copy after another client
  retyped the time stamp property, an `INCR` paste whose parts never end,
  answers in format 32, and a new request into a property that an
  abandoned transfer writes to; and from its later rounds, floods of
  parts, requests and events, a clear at the claim's own time, late
  answers and resting answer slots, a stale write of the time stamp, a
  copy behind a flood, and the cap on transfers against the serving
  budget. A resize is tested through
  the translation of `ConfigureNotify`, without a server, as are the
  display's rules, the key map, the modifiers, the rest of the events
  and the folders' rules (`linux::xdg`). File metadata needs no server
  (`linux::file`, M4.10): a second hard link counted on both names, a new
  file's owner matching `new_file_owner`, the permission bits, links
  followed to their target, missing files, dangling links and loops, a
  file that is not a folder, the setgid rule on its own, and a setgid
  folder given another of the process's groups, which skips with
  `SKIPPED:` when the process is in no other group; and from M4.12, one
  identity for every name of a file and through a link, another for a
  copy, a file renamed over the name, and a file deleted and made again
  at it, which skips with `SKIPPED:` where the file system gives the new
  file the old one's inode number and birth time; and an open file's
  metadata, which stays its own when another file is renamed over its
  name; and from M4.14, `process_owner` matching the effective user and
  group the kernel reports in `/proc/self/status`, which skips with
  `SKIPPED:` where `/proc` cannot be read, and a new file in a folder
  without setgid belonging to the process's owner; a folder given a POSIX
  ACL through `setxattr` having one, through a link too, with its mask as
  its group bits, a file in it having none, which skips with `SKIPPED:`
  where the file system keeps no ACLs, the errors of a missing file, a
  dangling link, a loop and a NUL byte, and `getxattr`'s answer read from
  each length and error. `sys`'s own tests read a missing attribute, a
  missing file, and an attribute set and read back. The opens need no
  server either (`linux::open`, M4.17, ADR-0087): a file read beneath the
  root at each depth; a missing file, folder or root not found; a root
  that is not a folder; from M4.18 (ADR-0091, ADR-0092), a link at any
  name of the root's path refused, with a trailing `/` or `.` too; a
  root's path that goes up with `..`, is relative, or is `/` held, and
  one that is empty or holds a NUL byte refused; a root held open still
  read after a link to another folder takes its path, nothing found beneath a
  root deleted while held, even once another folder takes its name, the
  root held with `O_PATH`, `O_DIRECTORY`, `O_NOFOLLOW` and close-on-exec,
  and, in `file`'s own tests, a clone sharing the one descriptor and
  reading after the first drops; a path that is empty, absolute, or holds `.` or
  `..` refused, and a NUL byte; a link at the file's name, and a link or
  a file where a folder is, with the folders down to it; a folder, a FIFO
  (made with `sys`'s `mkfifo`) and a socket at the file's name, the FIFO
  with no writer, so an open that waited would never return; and, with
  the open's four steps called one at a time, the folders on the way
  swapped for links after they were opened (still read inside) and
  before (refused), and the file swapped after its look for a link, a
  FIFO, a socket and another regular file (each refused) or removed (not
  found); the file opened non-blocking and close-on-exec; and the user's
  own file opened through a link at any name, and refused when swapped
  for a FIFO or a link to another file after its look. `sys`'s own tests
  open a name in a folder held open, read a folder held open after a
  link takes its name, refuse a link with `O_NOFOLLOW` and a file with
  `O_DIRECTORY`, open a FIFO with `O_PATH` and with `O_NONBLOCK` without
  waiting, and refuse a socket with `ENXIO`; from M4.20, they make a file
  with `O_CREAT` and `O_EXCL` and its mode and refuse a file, a link and
  a dangling link at the name, replace a link with `renameat`, leaving
  the file it named, and remove a name and a link itself with `unlinkat`.
  `linux::place`'s tests (M4.20) look at a regular file and a missing
  one; refuse a link, a FIFO and a folder at the name, a link or a file
  on the way, and a path not plain; open the file to write, refuse one
  the user may not write (skipped with `SKIPPED:` as root), and refuse a
  link, a FIFO or another file put at the name after the look; make a
  private and a usual file beside, never over a name, and refuse a name
  that is not one plain name; replace the name and a link there, never
  what the link names; keep the folder held when a link takes its name;
  remove a name and a link itself; sync the folder, and skip one that
  cannot be read; and hold the folder only to look names up in,
  close-on-exec. `linux::watch`'s tests (M4.21) watch a folder and see
  an entry made, written, moved in and out and removed, and a folder
  made and removed, each with its name and kind; the folder removed or
  renamed is gone, and a removed one's watch ends; one folder by two
  paths is one watch; a link, a file and a missing path are refused; a
  deadline ends a wait with nothing, and a waker on another thread ends
  one with `Woken`; each event mask maps to its event, events are parsed
  one after another with their padding, and one not held whole ends the
  parse; and the instance is close-on-exec and non-blocking. `sys`'s own
  test watches a folder, reads the event of an entry made in it, and
  ends the watch. The window tests are
  `#[cfg(test)]` tests inside
  `platform`'s library, since only its library target may call Xlib,
  and they run only with `CARGOBAY_IT_X11=1`, printing `SKIPPED:`
  otherwise: `CARGOBAY_IT_X11=1 xvfb-run cargo test -p
  cargobay-platform` (ADR-0039). Linux CI's gate runs under `xvfb-run
  -a` with the variable set, so it runs them (ADR-0041); `cargo xtask ci`
  run plainly on Linux, and the demo page's build, skip them. macOS and
  Windows build none of `platform`'s window tests yet (they are in its
  Linux backend); `gui`'s window test (M2.6) and the binary's (M3.8),
  which every system builds, print `SKIPPED:` there.
- PTY tests spawn `/bin/sh -c 'printf …'` through the `Pty` API (argv, not
  a shell string from user input) and check output and exit status.
- Terminal guard test: a child process panics in raw mode; the terminal
  state is restored (checked with `stty -g` before and after).
