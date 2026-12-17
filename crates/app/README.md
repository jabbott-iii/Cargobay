# cargobay

The Cargobay binary: the event-driven main loop, the wiring between `editor`
and the frontends, startup, settings loading and crash handling.

It is part of [Cargobay](https://github.com/jabbott-iii/Cargobay) as the
program itself: it may use every crate above it, and no crate uses it.

Layer 5, the application. It may use all crates above, as its row of the
dependency matrix in
[`docs/01-architecture.md`](../../docs/01-architecture.md) says.

## Status

Version 0.2, which a release tag publishes on crates.io (ADR-0076): the
API changes as the roadmap needs.

Built, with the roadmap task that built it:

- a `main`, so the workspace builds a binary — M0.1.
- the first frame: on Linux it opens the GUI's window, shows jabbott.dev's
  backdrop and a line in each bundled face until the window is closed,
  and with `--print-startup-time` prints the time from the start of
  `main` to that frame; it refuses any other argument, exiting 2 (a
  `--` only ends the options) — M2.6 (ADR-0045).
- the event-driven main loop: it waits on the window until something
  happens or the earliest deadline passes, hands each input event to the
  `ui` tree first, stops at a close request, and presents only what
  changed, so an idle Cargobay uses no processor; the first frame's lines
  are a `ui` tree that `cargobay-gui` paints, and the backdrop is built
  off the main thread — M3.8 (ADR-0012, ADR-0059).
- the shell: the window shows `cargobay-editor`'s shell, its activity
  bar's six icons registered from `cargobay-gui`'s, with the shell's
  tooltip timer among the loop's deadlines; and the settings, read once at
  startup, read-only: `[ui] side_panel` and `bottom_panel` in
  `settings.toml` in the user's config folder say which panels show, a
  bad value falling back to its default with a warning in the log; and
  the shell's golden scenes, `tests/golden.rs` — M3.4 (ADR-0060).
- the editor view's golden scenes, in the same `tests/golden.rs`:
  `cargobay-editor`'s view alone, painted by `cargobay-gui`'s painter
  and checked to paint the same pixels over any base. They show a
  Rust-like text with tab-indented lines, hidden characters' markers, a
  selection over two lines and a second caret at 800 × 480, with soft
  wrap off and on, and at 400 × 240 at scale 2; 10,000 lines scrolled
  to their end and sideways; and a line past 10,000 bytes scrolled to
  its cut marker. The window shows no view until M4.3 opens a file —
  M4.1 (ADR-0063).
- the user's keymap: `[keymap.<mode>]` in `settings.toml`, read once at
  startup, read-only, with the file's 1 MiB limit, is the user's layer
  over `cargobay-editor`'s default keymap, which the shell's keys go
  through; each conflict or error the reading finds is logged as a
  warning, and each override at info, naming the file, the first 64 of
  them and then how many more there were — M4.6 (ADR-0064).
- the settings read through `cargobay-workspace`'s `settings`: the
  binary declares its two panel settings and the keymap's table, and
  reads the user's `settings.toml` as that crate reads it, still once at
  startup and writing nothing back; a file with a `version` other than 1
  gives the defaults, with a warning — M4.7 (ADR-0067).
- the workbench in the window, over a folder named on the command line
  (`cargobay [--print-startup-time] [FOLDER]`): the explorer, editors
  of `cargobay-workspace`'s buffers, groups, and the trust prompt, the
  save question and the close question. The folder opens untrusted
  (ADR-0014): one `trust.toml` trusts and `trust::check` finds nothing
  about is trusted at once; any other shows the trust prompt, a trusted
  one the check now warns about too keeping its grant until the user
  answers, and a refused one (the root, the home folder or one holding
  it) a prompt that only refuses. **Trust** saves the grant, then reads
  the folder's `.cargobay/settings.toml` and its `[keymap]` layer over
  the user's; **Don't trust** leaves `trust.toml` as it was. Ctrl+S
  saves; a save that would split a hard link or change the owner or
  group asks first; a file past 16 MiB opens read-only, with a toast;
  the editors' `editor.soft_wrap` and `editor.tab_size` (1 to 16,
  default 4, the spaces Tab and an indent add) come from the settings;
  copy, cut and paste go through the window's `CLIPBOARD` selection. A
  close with unsaved changes asks first, then the folder's session is
  saved, and it is restored when the folder opens again, only its files
  whose real path is inside the folder (ADR-0083). Closing waits at most
  2 s for saves, but for a save that writes in place however long it
  takes, since that write is not atomic; a trusted folder the check warns
  about has its settings file read only after **Trust**; and a folder
  argument that is not UTF-8 is refused. What needs the file system runs as a job on a pool
  of 1 to 4 worker threads, whose results wake the loop, which takes at
  most 64 a turn; a job that panics is logged and shown as a toast, and
  the workers go on — M4.3 (ADR-0082).
- find and replace in a file: after each event the binary asks the
  workbench for the searches its find widgets need and runs each, and
  each Replace All, as a job on the same workers, handing the result
  back, which the workbench drops when it is for an older version of the
  buffer or a search a newer one replaced; a find or replace job that
  panics is forgotten, so the widget stops waiting for it; and the find
  widget's golden scenes, `workbench_find_1280x800` and
  `workbench_replace_1280x800`, in `tests/golden.rs` — M4.16 (ADR-0088).
- loads beneath the folder: a file the explorer opens, and each file a
  session restores, loads through `cargobay-workspace`'s
  `Buffers::open_in`, from the root the folder holds open, so a link or
  a pipe that another program puts at its path after it was checked is
  refused, and a link out of the folder opens nothing, with a toast
  saying why — M4.19 (ADR-0090).
- the Search view and the file finder: the Search view's search of the
  folder runs as a job on the workers, started once its query has not
  changed for 300 ms, which the loop checks each turn, or at once on
  Enter or a toggle; the worker sends each file's matches back as it
  finds them, waking the loop, and the view shows them as they come,
  dropping those of an older search or of a buffer that changed since; a
  match opens its file beneath the folder, as the explorer's opens do,
  and scrolls into view once its editor is laid out. The file finder's
  read of the folder's files and each ranking of its query are jobs too.
  A search or a read that panics is forgotten and says so, and what a
  search or a read could not read is logged, at most 16 lines each —
  M4.4 (ADR-0096).

Not yet, with the roadmap task that adds it:

- settings that take effect without a restart — M4.5.
- crash reports and buffer recovery — M4.9.
- `--tui` — M7.1, M7.5.
- `--smoke-test` — M14.4.

Opening a folder from the window is not planned yet: it waits in the
roadmap's backlog until users ask for it (ADR-0096).

Tasks and their state are in [`docs/roadmap.md`](../../docs/roadmap.md).

## Usage

```bash
cargo cb
cargo cb -- path/to/folder
cargo cb -- --print-startup-time
```

`cargo cb` builds and runs the binary, which opens a window on Linux and
shows the workbench until you close it: Ctrl+Shift+P or F1 opens the
command palette, Ctrl+B and Ctrl+J toggle the side and bottom panels,
Ctrl+S saves, Ctrl+\ splits the editor, and Ctrl+1 to Ctrl+4 focus a
group. With a folder after `--`, the explorer shows it, untrusted until
you answer the trust prompt's **Trust**; the files you open from the
explorer are edited and saved in the window, and the folder's session
(its editors, groups, selections and scroll) is kept in the user data
folder (`$XDG_DATA_HOME/cargobay`, or `~/.local/share/cargobay`) when
the window closes, and restored next time. Settings in
`~/.config/cargobay/settings.toml` on Linux (or
`$XDG_CONFIG_HOME/cargobay/settings.toml`), and in a trusted folder's
`.cargobay/settings.toml` over them, say which panels show at start and
how the editors behave:

```toml
[ui]
side_panel = true
bottom_panel = false

[editor]
soft_wrap = false
tab_size = 4
```

The same file's `[keymap.<mode>]` tables bind keys to commands over the
default keymap, whose one mode is `insert`, in `ctrl+shift+p` notation;
an empty string unbinds a default's keys (`cargobay-editor`'s
`keymap` rustdoc gives the rules):

```toml
[keymap.insert]
"ctrl+k ctrl+b" = "view.toggleSidePanel"
"ctrl+b" = ""
"alt+t" = "panel.showTerminal"
```

 With `--print-startup-time` it
also prints a line such as `first frame: 131.5 ms`, the time from the
start of `main` to the return of the first present; the budget is
300 ms on the reference machine (`docs/00-overview.md`). `cargo cb` is a
dev build, with `gfx` and `font` optimized (ADR-0045). Elsewhere than
Linux it fails, as there is no window there yet. `cargo cb -- --tui`
starts the terminal UI from M7.1.

## Documentation

- Design: [`docs/01-architecture.md`](../../docs/01-architecture.md) ("The
  main loop")
- Release: [`docs/05-release.md`](../../docs/05-release.md)
- Decisions in [`docs/decisions.md`](../../docs/decisions.md): ADR-0012 (the
  event-driven main loop on plain threads, no async runtime); ADR-0014
  (a folder is untrusted until the user trusts it); ADR-0045
  (the first frame, its budget and `--print-startup-time`); ADR-0059 (the
  loop, built in M3.8, and the backdrop built off the main thread);
  ADR-0060 (the shell, its icons, the settings it reads and its golden
  scenes); ADR-0063 (the editor view, whose golden scenes it draws);
  ADR-0064 (keymaps as TOML layers, the user's in `settings.toml`, whose
  problems it logs); ADR-0067 (settings read through
  `workspace::settings`); ADR-0082 (M4.3: the workbench in the window,
  the prompt again for a trusted folder the check warns about, the tab
  size, and the close question); ADR-0083 (M4.3's security review: the
  wait for a write in place, a warned folder's settings read only after
  **Trust**, a folder argument in UTF-8, and a restore only of files
  really inside the folder).
- API reference: `cargo doc -p cargobay --open`

## Rules

- `unsafe` is denied by the workspace lint, and `cargo xtask unsafe-audit`
  checks.
- Path-scoped rules in `.claude/rules/`:
  [`dependencies.md`](../../.claude/rules/dependencies.md) for its
  `Cargo.toml`.

## Checks

```bash
cargo test -p cargobay
CARGOBAY_IT_X11=1 xvfb-run -a cargo test -p cargobay
cargo xtask golden
cargo cb -- --print-startup-time
```

The tests check the command line (one folder at most, each argument in
UTF-8), the startup line, the workers (their count, each result waking
the loop, a job that panics reported and the worker going on), each job
on a scratch folder of its own (a warned folder's settings not read, a
restored file read only if its real path is inside the folder), the app
with its jobs run inline: the trust prompt and each answer, a trusted
folder, one warned about, refused or missing, and no data folder; a file
opened, edited and saved with Ctrl+S; a hard link's save question, then
a write in place that keeps the link, and that closing waits for past
2 s unless its job panicked; a large file
read-only; the session saved and restored, a file outside the folder
left out; the close question and the wait for saves; the clipboard; and
a job that panicked; that the loop hands
input to the shell in order and stops at a close request, the earliest
deadline, a distinct icon for each view, and the settings: the defaults,
the two keys, unknown keys ignored, a wrong type, a file that is not
TOML, missing, too large or a folder, each warning logged; the `[keymap]` table as
the user's layer over the default keymap, a `keymap` that is not a table,
and the keymap's problems logged, a conflict or an error as a warning and
an override at info, at most 64 of them and then one line saying how many
more were not; a trusted folder's settings and keymap over the user's,
an untrusted folder's unused, and the editor's two settings; they run
the binary with arguments it refuses, which opens no window. Its
`golden` target paints the shell's, the editor view's and the
workbench's scenes, which `cargo xtask golden` compares. The second
command also runs the window tests, under Xvfb (ADR-0041): the binary
reaches its first frame, then uses no processor time over an idle
second, read from `/proc`, with no folder and with a folder named, which
opens untrusted and writes no `trust.toml`; without `CARGOBAY_IT_X11=1`
each prints `SKIPPED:`. The third draws and compares the golden scenes,
the shell's and the editor view's among them. The fourth opens the
window on your display: its line must stay within the budget, a resize
must repaint at once with the backdrop following, and the window must
close with its close button. `cargo xtask ci` runs the whole gate.

## License

Apache License 2.0: see [LICENSE](LICENSE) and [NOTICE](NOTICE).
