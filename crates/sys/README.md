# cargobay-sys

Hand-written raw FFI declarations for the OS APIs Cargobay calls: libc, X11,
the Objective-C runtime and AppKit, Win32 and ConPTY. It declares and does
nothing else.

It is part of [Cargobay](https://github.com/jabbott-iii/Cargobay), where
`cargobay-platform` wraps what it calls in a safe API, and no other crate
may use it.

Layer 0, foundations. It may use no workspace crate, as its row of the
dependency matrix in
[`docs/01-architecture.md`](../../docs/01-architecture.md) says.

## Status

Version 0.2, which a release tag publishes on crates.io (ADR-0076): the
API changes as the roadmap needs.

Built, with the roadmap task that built it:

- the crate root, the one place besides `platform`'s that allows
  `unsafe_code` — M0.1.
- `dynlib`, ported from Nadir: the `Library` trait, through which a
  symbol table finds its functions in a library loaded while the program
  runs, and `MissingSymbols`, the error that names every function the
  library lacks; the `dynlib!` macro that makes the tables is private to
  the crate — M2.1. Its tables take functions that C declares with `...`,
  as Nadir's do — M2.2.
- `linux::libc`: `dlopen`, `dlsym` and `dlerror` with `RTLD_NOW` and
  `RTLD_LOCAL` (no `dlclose`: a loaded library stays until the process
  exits, so a table never dangles); `poll` with `pollfd`, `nfds_t` and
  the `POLL*` bits it reports; and `pipe2` with `O_CLOEXEC` and
  `O_NONBLOCK`, for the waker's self-pipe, whose two ends go into
  `OwnedFd`, and whose read end the event loop reads through `File` —
  M2.1. `write(2)`, which `Waker::wake` writes with, for code that must be
  async-signal-safe, which `std` does not promise for `File`'s `write`;
  and `setlocale` with `LC_CTYPE`, with which the window takes the
  environment's character locale for typed text — M2.2. `geteuid` and
  `getegid`, declared `safe` since they take nothing and cannot fail,
  with `uid_t`, `gid_t` and `mode_t` (each 4 bytes, asserted), and the
  mode bits `S_ISGID` and `ALLPERMS`, with which `platform` tells the
  owner and group of a new file, which a save checks — M4.10
  (ADR-0068). `getxattr`, with which `platform` finds a folder's access
  control list for the trust check, `setxattr`, with which its tests give
  a folder one, and the errors `ENODATA`, `EOPNOTSUPP` and `E2BIG`, since
  `std` reads no extended attribute — M4.14 (ADR-0078). `openat`, with
  `O_RDONLY`, `O_PATH`, `O_DIRECTORY`, `O_NOFOLLOW` and `O_NOCTTY`
  (`O_DIRECTORY` and `O_NOFOLLOW` with arm64's own values) and the
  errors `ENOTDIR`, `ELOOP` and `ENXIO`, with which `platform` opens a
  file beneath a folder one name at a time without following a link,
  since `std` opens a file only by its whole path; and `mkfifo`, with
  which its tests put a pipe where a file is to be opened — M4.17
  (ADR-0089). `renameat` and `unlinkat`, and `O_WRONLY`, `O_CREAT` and
  `O_EXCL` with `openat`'s mode as its variadic fourth argument, with
  which `platform` makes, renames and removes a save's temporary file
  in a folder held open, since `std` renames and removes only by whole
  paths, which follow links — M4.20 (ADR-0095).
- `linux::evdev`, ported in part from Nadir: the kernel's 118 key codes
  (`linux/input-event-codes.h`) that `cargobay-platform`'s key map gives a
  `Key`, which an X server reports shifted by 8 (ADR-0039) — M2.2.
- `linux::x11`, ported in part from Nadir: the Xlib types, constants and
  events (key, button, motion, focus, expose, configure, client message,
  in the 192-byte `XEvent`), the window's attributes and visual, `XImage`
  with its functions, `XErrorEvent` and the error handler's type, the
  core font cursors, and `Xlib`, the table of the functions in
  `libX11.so.6` that the window, its events and its presentation call
  (31 in M2.1).
  Every struct and union with fields has its size, alignment and field
  offsets asserted (the opaque `Display`, `Visual`, `_XGC` and
  `XGCValues` have none), with numbers measured from the headers on
  x86_64 Linux; they hold on aarch64 Linux too, and a Linux target other
  than x86_64 or aarch64 fails the build — M2.1. Typed text, ported from
  Nadir: `KeySym`, the opaque input method and context (`XIM`, `XIC`),
  `XIMStyle` and its two style bits, the four `XN` names, three lookup
  statuses, and 11 more functions in the table (`XSupportsLocale`,
  `XSetLocaleModifiers`, `XOpenIM`, `XCloseIM`, `XCreateIC` and
  `XGetICValues` with their `...`, `XDestroyIC`, `XSetICFocus`,
  `XUnsetICFocus`, `XFilterEvent`, `Xutf8LookupString`); and
  `XSetIOErrorHandler`, its type, `XAnyEvent` and `XEvent`'s `xany`
  removed, since nothing calls or reads them, which leaves the table 41
  functions — M2.2. The clipboard's (ADR-0042): the property and
  selection events with `XEvent`'s members for them, their masks and
  types, `PropertyDelete`, `AnyPropertyType`, `Success`, `CurrentTime`,
  `XA_PRIMARY`, `XA_ATOM` and `XA_INTEGER`, and 9 more
  functions in the table (`XMaxRequestSize`, `XDeleteProperty`,
  `XGetWindowProperty`, `XFree`, `XSetSelectionOwner`,
  `XGetSelectionOwner`, `XNextRequest`, `XConvertSelection`,
  `XSendEvent`), which makes it 50 — M2.7.
- Watching folders (ADR-0097): `inotify_init1` (declared `safe`, as it
  takes no pointer or descriptor, ADR-0074), `inotify_add_watch`,
  `inotify_rm_watch`, `inotify_event` with its layout asserted, the
  `IN_*` bits `platform` uses, and `EMFILE`, `ENOSPC` and `EINVAL` —
  M4.21.

Not yet, with the roadmap task that adds it:

- `kill` for processes, which start through `std::process` (ADR-0074:
  `unsafe` only where nothing safe does the job), and the PTY's
  declarations — M5.7, M5.9.
- the terminal's raw mode and its signals — M7.1.
- macOS — M11.7, M11.8.
- Windows — M12.1, M12.2.

Tasks and their state are in [`docs/roadmap.md`](../../docs/roadmap.md).

## Usage

Only `cargobay-platform` depends on it
([`docs/01-architecture.md`](../../docs/01-architecture.md), principle 2:
nothing else touches an OS API), by path, and wraps what it calls in a
safe API:

```toml
[dependencies]
cargobay-sys = { path = "../sys" }
```

A symbol table that is loaded from a library lacking some of its
functions fails with one error that names them all:

```rust
use cargobay_sys::dynlib::MissingSymbols;

let error = MissingSymbols {
    names: vec!["XOpenDisplay", "XPending"],
};
assert_eq!(error.to_string(), "missing symbols: XOpenDisplay, XPending");
```

On Linux, Xlib is loaded through a `Library` of the caller's own, as
`cargobay-platform` loads it. Loading it opens no display:

```rust,no_run
# #[cfg(target_os = "linux")]
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use core::ffi::{CStr, c_void};

use cargobay_sys::dynlib::Library;
use cargobay_sys::linux::libc::{RTLD_LOCAL, RTLD_NOW, dlopen, dlsym};
use cargobay_sys::linux::x11::Xlib;

/// A library from `dlopen`, which is never closed.
struct Loaded(*mut c_void);

impl Library for Loaded {
    fn symbol(&self, name: &CStr) -> *const c_void {
        // SAFETY: the handle came from `dlopen` and is never closed, and
        // `name` ends with a NUL.
        unsafe { dlsym(self.0, name.as_ptr()) }
    }
}

// SAFETY: the name ends with a NUL, and Xlib is sound to load.
let handle = unsafe { dlopen(c"libX11.so.6".as_ptr(), RTLD_NOW | RTLD_LOCAL) };
if handle.is_null() {
    return Err("could not load libX11.so.6".into());
}
// SAFETY: the library is Xlib, which the table was written for, and it
// stays loaded until the process exits.
let xlib = unsafe { Xlib::load(&Loaded(handle)) }?;
# let _ = xlib;
# Ok(())
# }
# #[cfg(not(target_os = "linux"))]
# fn main() {}
```

## Documentation

- Design:
  [`docs/subsystems/sys-and-platform.md`](../../docs/subsystems/sys-and-platform.md)
- Platforms: [`docs/03-platforms.md`](../../docs/03-platforms.md)
- Decisions in [`docs/decisions.md`](../../docs/decisions.md): ADR-0001 (no
  binding crates); ADR-0010 (X11 through `dlopen`).
- API reference: `cargo doc -p cargobay-sys --open`

## Rules

- `unsafe` is allowed here: this is one of the two crates that may hold it
  (`AGENTS.md` rule 4). Each block carries a `// SAFETY:` comment, and each
  `pub unsafe fn` a `# Safety` section.
- Path-scoped rules in `.claude/rules/`:
  [`unsafe-and-ffi.md`](../../.claude/rules/unsafe-and-ffi.md),
  [`dependencies.md`](../../.claude/rules/dependencies.md) for its
  `Cargo.toml`.
- Declare only what is called, cite the header for each item, and assert
  every struct's layout with numbers measured from the headers, never
  read off the Rust types: follow `/add-ffi-binding`.

## Checks

```bash
cargo build -p cargobay-sys
cargo test -p cargobay-sys
cargo clippy -p cargobay-sys --all-targets --target aarch64-unknown-linux-gnu -- -D warnings
cargo xtask unsafe-audit
```

Checking a target evaluates its layout assertions, so the third line
checks aarch64 Linux's (after `rustup target add
aarch64-unknown-linux-gnu`). The test that loads all of `Xlib` from
`libX11.so.6`, opening no display, prints `SKIPPED:` on a machine
without it. `cargo xtask ci` runs the whole gate.

## License

Apache License 2.0: see [LICENSE](LICENSE) and [NOTICE](NOTICE).
