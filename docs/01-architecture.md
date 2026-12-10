# 01 — Architecture

## Principles

1. **Layered crates, one-way dependencies.** Lower layers never know about
   higher ones. `cargo xtask layers` enforces the matrix below.
2. **The OS is quarantined.** OS declarations live in `sys`. OS behavior
   lives in `platform`. Nothing else touches an OS API, contains `unsafe`,
   or has a `target_os` cfg.
3. **Outside tools are processes, managed in one place.** rust-analyzer,
   git, the Android SDK, the JDK, Xcode, LSP servers, debug adapters and
   language agents run as child processes. Only `toolchain` finds, installs,
   updates and launches them (ADR-0002); the dev-only `xtask` runs `cargo`
   itself (ADR-0017). Other crates ask `toolchain` for a ready tool and
   speak to it over pipes.
4. **Frontends are thin.** `ui` builds frame-independent draw lists in
   logical units. `gui` rasterizes them into a window; `tui` maps them onto
   terminal cells. Every feature is written once, in `editor` (ADR-0003).
5. **The main thread never waits.** No file I/O, subprocess wait, LSP or
   agent round trip, or unbounded channel receive on the main thread.
   Plain `std` threads and channels; no async runtime (ADR-0012).
6. **Render on change, not on a clock.** The loop sleeps until input, a
   message or a timer deadline, and redraws only damaged regions (ADR-0011).
7. **The core binary opens no sockets.** Network access happens only in
   child processes the user approved: official installers, `curl`, `git`,
   `ssh`, language agents (ADR-0009). The one exception is Xlib's
   connection to the local X server, over a Unix socket only (ADR-0039).

## Layers

A crate may only depend on crates in lower layers, and only on the specific
crates its row in the dependency matrix allows.

| Layer | Crates |
| :- | :- |
| 6 — tools | `xtask`, `bench`, `testkit` (dev-only) |
| 5 — application | `app` (package `cargobay`, the binary) |
| 4 — views and frontends | `editor`, `gui`, `tui` |
| 3 — language and tool features | `lang`, `vcs`, `agent`, `mobile` |
| 2 — services | `rpc`, `toolchain`, `syntax`, `term`, `workspace`, `ui` |
| 1 — OS behavior, formats, pure engines | `platform`, `codec`, `text`, `regex`, `gfx`, `font`, `markdown` |
| 0 — foundations | `core`, `sys` |

Reference agents live in `agents/`, a separate Cargo workspace that follows
the same dependency policy and is never linked into Cargobay.

`diagrams/c4-architecture.md` and `diagrams/component-diagrams.md` draw
these layers and the matrix's edges, what is built solid and what is
planned dashed with its task (ADR-0029); `diagrams/README.md` lists the
other views.

## Dependency matrix

A crate may depend on the workspace crates listed in its row and nothing
else. No crate may depend on a third-party crate unless the dependency
policy approves it.

| Crate | Allowed workspace dependencies |
| :- | :- |
| `cargobay-core` | — |
| `cargobay-sys` | — |
| `cargobay-platform` | `core`, `sys` |
| `cargobay-codec` | `core` |
| `cargobay-text` | `core` |
| `cargobay-regex` | `core` |
| `cargobay-gfx` | `core` |
| `cargobay-font` | `core` |
| `cargobay-markdown` | `core` |
| `cargobay-rpc` | `core`, `codec` |
| `cargobay-toolchain` | `core`, `platform`, `codec` |
| `cargobay-syntax` | `core`, `codec`, `text`, `regex` |
| `cargobay-term` | `core`, `platform` |
| `cargobay-workspace` | `core`, `platform`, `codec`, `text`, `regex` |
| `cargobay-ui` | `core`, `codec`, `text` |
| `cargobay-lang` | `core`, `codec`, `text`, `markdown`, `rpc`, `toolchain`, `syntax`, `workspace` |
| `cargobay-vcs` | `core`, `text`, `toolchain` |
| `cargobay-agent` | `core`, `codec`, `text`, `rpc`, `toolchain`, `workspace` |
| `cargobay-mobile` | `core`, `codec`, `toolchain` |
| `cargobay-editor` | `core`, `codec`, `text`, `regex`, `markdown`, `syntax`, `term`, `workspace`, `ui`, `lang`, `vcs`, `agent`, `mobile` |
| `cargobay-gui` | `core`, `platform`, `codec`, `gfx`, `font`, `ui` |
| `cargobay-tui` | `core`, `platform`, `ui` |
| `cargobay` (app) | all crates above |
| `xtask` | `core`, `codec` |
| `cargobay-bench` | any workspace crate |
| `cargobay-testkit` | `core`, `codec`, `rpc` (used only as a dev-dependency) |

`editor` never depends on `gui` or `tui`, and the frontends never depend on
`editor`. `app` connects them.

## Workspace layout

```
.
├── Cargo.toml                # [workspace], [workspace.lints], [workspace.package], profiles
├── rust-toolchain.toml       # pinned stable toolchain + rustfmt, clippy
├── clippy.toml               # allow-unwrap-in-tests = true, allow-expect-in-tests = true
├── .cargo/config.toml        # aliases: xtask, cb
├── crates/{core,sys,platform,codec,text,regex,gfx,font,markdown,rpc,toolchain,
│           syntax,term,workspace,ui,lang,vcs,agent,mobile,editor,gui,tui,app,testkit}/
│                             # each with a README.md, LICENSE and NOTICE (ADR-0023, ADR-0028)
├── crates/text/ucd/18.0.0/   # the official Unicode data files `cargo xtask ucd` reads (ADR-0018)
├── xtask/
├── bench/
├── agents/                   # separate workspace: cb-agent-mock, cb-agent-local, cb-agent-claude
├── assets/brand/             # banner.svg, the README's banner, its lettering Saira outlined
├── assets/fonts/             # Saira and JetBrains Mono (SIL OFL 1.1) with their license files
├── assets/icons/             # Cargobay's own icon set (hand-made, SVG-like path data)
├── languages/                # built-in language packs (TOML)
├── toolchains/               # managed-tool descriptors (TOML): versions, URLs, SHA-256
├── themes/                   # cargobay-dark.toml (jabbott.dev tokens)
├── tests/golden/             # golden frames (.qoi) and TUI cell snapshots (.txt)
├── fuzz/corpus/              # seed inputs per parser
├── diagrams/                 # C4, UML class, component and sequence, data-flow and state diagrams (Mermaid, ADR-0029)
├── site/                     # the demo site's layout, page bodies (pages/), stylesheets, script, icon and llms.txt; cargo xtask site fills them (ADR-0030, ADR-0080, M0.14)
├── scripts/check-deps.sh     # the hook's fallback dependency check when xtask cannot be built
├── .claude/                  # Claude Code settings, hook, subagents, path-scoped rules, skills
├── .github/                  # CI, CodeQL and Pages (M0.14) workflows, Dependabot, PR template, issue form
├── AGENTS.md, CLAUDE.md      # rules for coding agents; Claude Code specifics
├── CONTRIBUTING.md, SECURITY.md
└── docs/                     # the specs, ADRs, roadmap, and features.jsonc, which the demo site lists (M0.14)
```

`.cargo/config.toml`:

```toml
[alias]
xtask = "run --profile xtask --package xtask --"
cb    = "run --package cargobay"
```

Workspace lints (`Cargo.toml`); every member uses `[lints] workspace = true`:

```toml
[workspace.lints.rust]
unsafe_code = "deny"              # sys and platform override with #![allow(unsafe_code)]
unsafe_op_in_unsafe_fn = "deny"
missing_docs = "warn"
unreachable_pub = "warn"

[workspace.lints.clippy]
undocumented_unsafe_blocks = "deny"
multiple_unsafe_ops_per_block = "deny"
unwrap_used = "deny"
print_stdout = "deny"
print_stderr = "deny"
dbg_macro = "deny"
todo = "deny"
```

`unsafe_code` is `deny`, not `forbid`, because `sys` and `platform` need
`#![allow(unsafe_code)]` at their crate roots. `cargo xtask unsafe-audit`
checks that the allow appears nowhere else. rustdoc does not apply these
lints to doc tests, so every other library's crate root forbids
`unsafe_code` there with `#![doc(test(attr(forbid(unsafe_code))))]`, and
the audit checks that line too (ADR-0036). The audit also reads their
doc-test code for `unsafe`, and fails any proc-macro crate, whose output
the lint cannot see (ADR-0037), any macro outside `sys` and `platform`
that could carry a caller's `unsafe` into braces or an item it writes,
where the lint does not look, and any macro that defines a macro
(ADR-0038).

## The main loop

There is one main thread. It owns the frontend (window or terminal), the UI
tree, every open buffer and all editor state.

```rust
pub fn run(args: Args) -> Result<(), Error> {
    let config = Config::load(&args)?;                          // settings.toml; bad values → defaults + warning
    let mut frontend = Frontend::open(&config, args.mode)?;     // gui::Window or tui::Terminal
    let (tx, rx) = std::sync::mpsc::channel::<Msg>();           // workers, child readers, timers → main
    let mut app = App::new(config, tx, frontend.waker())?;      // the waker interrupts wait_events from any thread
    let mut events = Vec::with_capacity(64);

    loop {
        let deadline = app.next_deadline();                     // cursor blink, debounce, toast; None = wait forever
        frontend.wait_events(deadline, &mut events)?;           // blocks: input, resize, focus, wake, or deadline
        for event in events.drain(..) {
            if app.handle_input(event) == Flow::Quit { return app.shutdown(); }
        }
        for msg in rx.try_iter().take(MAX_MSGS_PER_TURN) {      // bounded so a chatty server can't starve input
            app.handle_message(msg);                            // LSP results, agent deltas, tool output, file events
        }
        app.fire_timers(std::time::Instant::now());
        if let Some(frame) = app.build_frame(frontend.metrics()) {  // None when nothing is damaged
            frontend.present(&frame)?;                          // gui: rasterize damage + blit; tui: diff cells
        }
    }
}
```

Rules:

- **Input first.** All pending input is handled before messages, so typing
  is never queued behind background work.
- **Stale results are dropped.** Every request to a worker, server or agent
  carries the buffer version it was made for; a result for an older version
  is discarded.
- **Bounded work per turn.** Message handling is capped per loop turn, and
  any handler that could take more than ~1 ms moves its work to a worker.
- **Shutdown** asks child processes to exit (LSP `shutdown`/`exit`, agent
  `shutdown`), waits up to 2 s on a worker, then kills them. No orphans.

What is built (M3.8, ADR-0012, ADR-0059): `app`'s loop waits on the GUI's
window until the earliest deadline, hands each input event to the `ui`
tree before anything else, stops at a close request, and renders, which
presents only what changed. The only deadline so far is `gui`'s: the
first present waits at most 250 ms for the backdrop
(`gui::FIRST_FRAME_WAIT`). The backdrop is built off the main thread, and
the window shows the flat `bg` until it arrives. The loop's own timers, a
tooltip's delay and a toast's timeout, came with the shell (M3.4), which
also loads the settings.

From M4.3 (ADR-0082) the binary starts its workers: clamp(cores − 1, 1,
4) plain `std` threads sharing one queue of jobs (a file's load and save,
a folder's read, opening a folder, trusting one, and saving the session).
Each sends its result back on a channel and wakes the window's wait with
`gui`'s waker. After the turn's input, the loop takes at most 64 results
(`MAX_RESULTS_PER_TURN`) and, while more are left, waits no longer before
the next turn. A job that panics is caught on its worker, which reports
its kind and goes on. Both channels are unbounded, because a full bounded
one would make the main thread wait; each job comes from something the
user did. The workers are not joined: on a close the loop goes on, and
answers no input, for at most 2 s while the session and any file saves
finish, and a job still running then ends with the process; a save that
writes in place, which is not atomic, is waited for however long it
takes (ADR-0083). `--tui`
comes with M7.1.

## Data flow

```
OS input ─► platform::Event ─► ui (focus, routing) ─► editor (keymap: default or vim mode)
                                                           │ commands
                                                           ▼
                                   text (rope transactions) ─► buffer version++
                                                           │
             ┌──────────────── snapshot (cheap rope clone) ┴──────────────────┐
             ▼                          ▼                         ▼             ▼
   syntax (highlight, worker)   lang ─► rpc ─► LSP server   agent ─► CAP agent   vcs ─► git
             │                          │                         │             │
             └──────── Msg (versioned) ─┴───────── mpsc ──────────┴─────────────┘
                                                           ▼
                         editor views ─► ui draw list (logical units, damage)
                                                           ▼
                    gui: gfx + font rasterize ─► platform present   |   tui: cells ─► terminal
```

## Threading model

| Thread | Owns | Talks to others via |
| :- | :- | :- |
| Main | Frontend, UI tree, buffers, editor state, settings | `mpsc` channels in; job queues out |
| Workers (N = clamp(cores − 1, 1, 4)) | File reads, search, indexing, highlighting of large buffers, hashing | Jobs in, versioned results out |
| One reader per child pipe | Framing and parsing for LSP, DAP, CAP, git, tool output | Parsed messages to main |
| PTY readers (one per terminal) | VT parsing into the terminal grid | Damage notifications to main |
| File watcher (one) | inotify / FSEvents / ReadDirectoryChangesW | Changed paths to main, debounced |
| Backdrop builders (`gui`, at most 2 at once, one per build; M3.8, ADR-0059) | One build of jabbott.dev's backdrop at a window's size and scale | The built backdrop to main over a channel, with a wake |

- Only main touches the UI tree or editor state.
- Buffers are shared with other threads only as immutable rope snapshots.
- Child processes are always spawned and reaped through `toolchain`, so
  shutdown can find every one of them.

## Frontends

| | `gui` (default) | `tui` (`cargobay --tui`) |
| :- | :- | :- |
| Output | CPU raster into a framebuffer, damage rectangles, platform blit | Cell grid diff, truecolor escape sequences (256-color fallback) |
| Type | Bundled Saira (UI chrome) and JetBrains Mono (code) | The terminal's font |
| jabbott.dev look | Full: translucent panels, bracket corners, glow | Colors, uppercase labels, box-drawing borders; no translucency or fonts |
| Input | Keyboard, mouse, scroll, IME basics, clipboard | Keys (CSI/SS3, kitty keyboard protocol when offered), SGR mouse, bracketed paste, OSC 52 clipboard |
| Vim mode | `editor.keymap = "vim"`, off by default | Same setting; the first TUI launch asks whether to turn it on |

## Configuration and user data

- Settings live in `settings.toml` in the user config directory, with
  overrides in `<workspace>/.cargobay/settings.toml` (paths per OS are in
  `docs/03-platforms.md`). Keymaps (including vim mode), theme, fonts,
  editor behavior, toolchain locations and agent consent live here.
- The file is versioned. Unknown keys are preserved on save; invalid values
  fall back to defaults with a logged warning, never a crash.
- **Secrets are never stored** by Cargobay in v1: no keystore passwords, API
  keys or signing identities in any file Cargobay writes.
- Workspace trust decisions and session state (open files, layout) live in
  the user data directory.
- Logs: `cargobay.log` plus 3 rotated copies in the `logs` folder of the
  user data directory (on Linux `$XDG_DATA_HOME/cargobay/logs`, ADR-0042;
  on macOS, `~/Library/Logs/Cargobay`; paths per OS are in
  `docs/03-platforms.md` → Paths). Command lines are logged with secret
  arguments redacted.
- Managed tools install to each tool's standard location (rustup's own
  directories, the Android SDK where Android Studio would put it), so other
  tools and IDEs share them. Cargobay records only what it found or
  installed, in `toolchains.toml` in user data.
