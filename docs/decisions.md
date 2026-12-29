# Architecture decision records

New ADRs are appended at the end using the template below; `/record-decision`
does this for you. Never edit an accepted ADR's decision. Supersede it with a
new ADR and set the old one's status to `Superseded by ADR-NNNN`.

Only the user accepts an ADR. `Proposed` ADRs are the design until the user
decides; the roadmap task that first depends on one asks for the decision.

The project was named Tidepool until 2026-12-02, when it became Cargobay
(ADR-0075). ADR-0001 to ADR-0074 keep the names they were written with,
such as `tidepool-core`, `cargo tp` and TAP; ADR-0075's table maps each
to its new name.

```markdown
## ADR-NNNN — <title>

- **Status:** Proposed | Accepted | Superseded by ADR-NNNN
- **Date:** YYYY-MM-DD
- **Context:** <forces at play, constraints, what prompted this>
- **Decision:** <what we will do>
- **Consequences:** <good and bad results, follow-up work>
- **Alternatives considered:** <option — why not>
- **Revisit when:** <a concrete trigger>
```

---

## ADR-0001 — Zero third-party crates: Rust `std` plus hand-written OS bindings

- **Status:** Accepted; ADR-0071 counts a crate from the owner's own GitHub account as first party, not third party, once it is listed in the dependency policy
- **Date:** 2026-10-31
- **Context:** The user's rule: Tidepool "cannot have any dependencies
  outside of what is absolutely necessary."
- **Decision:**
  - The approved third-party crate set is empty.
  - OS libraries are reached through hand-written FFI in `tidepool-sys`.
  - Exceptions follow `docs/02-dependency-policy.md` and need user approval.
- **Consequences:**
  - We write the windowing, rendering, fonts, UI toolkit, text engine,
    parsers, protocols, terminal emulator and test harnesses.
  - No transitive supply-chain risk in the binary; small builds.
  - Much more code; the roadmap stages it so Tidepool is usable early.
- **Alternatives considered:** a curated small set (`winit`, `tiny-skia`,
  `ropey`, `regex`). Rejected under the user's rule.
- **Revisit when:** a switch trigger in the build-vs-buy register fires.

## ADR-0002 — Outside tools are managed by Tidepool, not bundled or rebuilt

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** The user asked for rust-analyzer, git, the Android SDK and
  Xcode to be integrated into the IDE. Options were: manage them, bundle
  them where licenses allow, or rebuild them. Xcode can only come from
  Apple, and the Android SDK's license doesn't allow redistribution. The
  user chose "managed by Tidepool" on 2026-10-31.
- **Decision:**
  - `tidepool-toolchain` finds, installs, updates, configures and
    supervises each tool, through its official channel only.
  - Installs ask first, show the source, verify downloads against pinned
    SHA-256 values, show licenses for the user to accept, and never elevate
    silently: commands needing admin run in the integrated terminal when
    the user presses Run.
  - Each tool gets a Toolchains-panel row and, where useful, its own panel
    (SDK manager, devices, simulators, git).
  - Tools install to their standard locations so other tools share them.
- **Consequences:**
  - The zero-crate rule holds; tool updates and security fixes come from
    their vendors.
  - Tidepool must track tool output formats and versions (descriptors in
    `toolchains/`, fake-tool tests, gated real-tool tests).
  - First-run setup needs a network connection.
- **Alternatives considered:** bundling rust-analyzer and git (bigger
  download, we would own their security updates); rebuilding git and Rust
  analysis in-house (very large; impossible for the SDKs).
- **Revisit when:** a tool's official channel becomes unusable for
  managed installs, or users ask for an offline bundle.

## ADR-0003 — Native GUI first; the terminal UI follows as its own milestone

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** The UI must match jabbott.dev (ADR-0004), which needs real
  fonts, translucency and cut corners; a terminal can only match colors.
  The user chose GUI first on 2026-10-31, then asked for vim support in the
  terminal UI, so the TUI is a planned milestone, not backlog.
- **Decision:**
  - The GUI is the default frontend and lands first (M2–M4).
  - The TUI lands in M7, rendering the same `ui` draw lists onto cells.
  - Features live in `editor`; frontends stay thin.
- **Consequences:** the first usable editor arrives later than a TUI-first
  plan would allow; the UI is built once and works in both.
- **Alternatives considered:** TUI first (faster to a usable editor, but the
  look would come late); both in parallel (twice the early work).
- **Revisit when:** the GUI path slips more than one milestone behind plan.

## ADR-0004 — The UI follows jabbott.dev's design language; Saira and JetBrains Mono are bundled

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** The user asked for the UI to match or mimic jabbott.dev. The
  site is a dark "capsuleer UI": deep-space background, translucent hairline
  panels, teal signal accents, amber primary actions with cut corners,
  squared uppercase letter-spaced Saira type and JetBrains Mono for code.
  ADR-0001 and ADR-0009 rule out fetching fonts at runtime.
- **Decision:**
  - The default theme, `tidepool-dark`, uses the site's tokens and
    components as specified in `docs/subsystems/ui-and-theme.md`.
  - Static TrueType instances of Saira and JetBrains Mono ship in
    `assets/fonts/` with their SIL OFL 1.1 license files.
  - Text colors must meet WCAG AA contrast; `cargo xtask theme` checks it.
- **Consequences:** a distinctive, consistent look across the owner's
  projects; the font rasterizer must render both faces well; the binary
  grows by the font files (well within the size budget).
- **Alternatives considered:** a neutral theme with a jabbott.dev accent
  (loses the identity); system fonts only (inconsistent look).
- **Revisit when:** jabbott.dev's design changes; re-sync tokens then.

## ADR-0005 — Rust and Markdown are first-class before other languages

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** The user set the initial focus on Rust and Markdown.
- **Decision:** hand-written Rust and Markdown lexers, rust-analyzer
  integration, cargo tasks and a Markdown preview land in M6; other
  languages come as language packs in M13.
- **Consequences:** the language-pack format is designed in M6 but filled
  out later.
- **Alternatives considered:** a generic grammar engine first. Slower to
  excellent Rust and Markdown support.
- **Revisit when:** the user prioritizes another language.

## ADR-0006 — Vim mode is a frontend-agnostic modal keymap engine in `editor`

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** The user requires vim support in the terminal UI. Building
  it in the TUI alone would leave the GUI without it and duplicate the
  command layer. On 2026-11-23, for M4.6, the user accepted this ADR with
  one condition: "Accept, add Search", so its modes include `Search` (for
  `/` and `?`), as `docs/subsystems/vim-mode.md` lists them. ADR-0064
  records the keymap engine's design.
- **Decision:**
  - `editor` has a keymap engine with modes from M4 (`Normal`, `Insert`,
    `Visual`, `VisualLine`, `VisualBlock`, `OperatorPending`, `Replace`,
    `CommandLine`); the default keymap uses only `Insert`.
  - Vim mode supports the subset in `docs/subsystems/vim-mode.md`: motions,
    operators, text objects, counts, registers, marks, dot-repeat, macros,
    search, and the listed ex commands. No Vimscript.
  - It works in both frontends via `editor.keymap = "vim"`; the first TUI
    launch offers to turn it on.
- **Consequences:** the command model must be modal-aware from M4; a vim
  conformance suite runs each supported command against fixtures.
- **Alternatives considered:** embed or drive Neovim as a child process
  (heavy, a managed-tool dependency for core editing); TUI-only vim mode.
- **Revisit when:** users need Vimscript plugins or `.vimrc` import beyond
  the mappings subset.

## ADR-0007 — Signing is delegated to `apksigner`, `jarsigner` and `codesign`

- **Status:** Proposed
- **Date:** 2026-10-31
- **Context:** Tidepool must sign `.apk` and `.aab` files and the iOS
  equivalents. Signing cryptography is a specialist domain with severe
  failure modes. Android's docs state `apksigner` cannot sign app bundles;
  `jarsigner` signs them.
- **Decision:**
  - APK: `zipalign -p 4`, then `apksigner sign`, then `apksigner verify`.
  - AAB: `bundletool build-bundle`, then `jarsigner`, then
    `jarsigner -verify`.
  - iOS: `codesign` with the identity in the Keychain, then
    `codesign --verify --deep --strict`.
  - Passwords never go on argv; they go through stdin, a per-child
    environment variable, or a 0600 file in a 0700 temp directory deleted
    after use. Tidepool never stores them in v1.
- **Consequences:** no in-house signing crypto; signing needs the JDK, SDK
  build-tools or Xcode installed (managed, ADR-0002).
- **Alternatives considered:** native APK Signature Scheme v2/v3 and JAR
  signing in Rust. Rejected: crypto risk, and it would need an approved
  exception or in-house RSA/ECDSA.
- **Revisit when:** a signing tool becomes unavailable on a supported host.

## ADR-0008 — iOS builds run on macOS: locally, or on a remote Mac over SSH

- **Status:** Proposed
- **Date:** 2026-10-31
- **Context:** Building and signing iOS apps needs Xcode's SDKs and tools,
  which run only on macOS; Apple's license terms restrict where the SDKs may
  be used. The owner develops on Linux.
- **Decision:** on macOS, run the pipeline locally. On Linux and Windows,
  sync the project to a configured Mac with `rsync` over `ssh`, run the same
  pipeline there, and copy artifacts back. `rcodesign` is optional for
  re-signing only.
- **Consequences:** iOS work needs access to a Mac; remote mode needs SSH
  keys the user manages.
- **Alternatives considered:** cross-compiling against copied SDKs on Linux
  (license and reliability problems).
- **Revisit when:** Apple changes its tooling or licensing.

## ADR-0009 — Language agents are external processes speaking TAP; the core binary opens no sockets

- **Status:** Proposed
- **Date:** 2026-10-31
- **Context:** AI features need models that live behind HTTPS APIs or local
  servers. TLS in-house is a specialist domain; an AI SDK is a dependency.
- **Decision:**
  - Agents are child processes speaking the Tidepool Agent Protocol (TAP):
    JSON-RPC 2.0 with LSP framing over stdio (`docs/subsystems/agents.md`).
  - The IDE assembles all context (with a deny-list and consent) and treats
    agent output as untrusted. Agent edits are proposals shown as diffs.
    Agents cannot run commands in TAP v1.
  - HTTPS anywhere in Tidepool goes through a `curl` child process.
- **Consequences:** the core binary has no network code to secure; agents
  can be written in any language; reference agents live in `agents/`.
- **Alternatives considered:** in-process HTTP/TLS (crypto exception
  needed); exposing Tidepool as an MCP server only (backlog item instead).
- **Revisit when:** a required agent feature can't be expressed in TAP.

## ADR-0010 — Linux GUI: X11 through `dlopen`'d libX11; Wayland through XWayland

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** Nadir already ships hand-written, `dlopen`-loaded X11
  bindings that work; native Wayland needs xdg-shell and keymap handling
  equivalent to `libxkbcommon`.
- **Decision:** follow Nadir's pattern (port its approach, not its crate).
  Native Wayland is backlog.
- **Consequences:** works on X11 and XWayland desktops; fractional scaling
  on Wayland is limited to what XWayland offers.
- **Alternatives considered:** the X11 wire protocol over a `std` Unix
  socket (no FFI at all, but more protocol code to write); native Wayland
  first.
- **Revisit when:** a target distro ships without XWayland by default.

## ADR-0011 — CPU software rendering with damage tracking; no GPU API in v1

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** An IDE redraws small regions most of the time. GPU backends
  add three APIs' worth of FFI.
- **Decision:** `tidepool-gfx` rasterizes `ui` draw lists on the CPU into a
  framebuffer and redraws only damaged rectangles; `platform` presents them.
  Translucent panels are composited over a cached backdrop; blur is
  approximated once per backdrop change, not per frame.
- **Consequences:** deterministic goldens across OSes; one renderer;
  performance must be measured at 1440p and 4K.
- **Alternatives considered:** OpenGL 3.3 everywhere (as Nadir); Metal/D3D.
- **Revisit when:** the frame budget is missed at 1440p after profiling.

## ADR-0012 — Event-driven main loop on plain threads; no async runtime

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** Tidepool waits on input, child-process pipes, file events
  and timers, and must never block typing. The user accepted this ADR as
  written on 2026-11-22, answering M3.4's `Decide first` line; M3.8
  builds the loop (ADR-0059).
- **Decision:** the loop in `docs/01-architecture.md`: block on frontend
  events with a deadline, wake from other threads through a `Waker`, handle
  input first, bounded message handling, render only on damage.
- **Consequences:** idle Tidepool uses no CPU; every slow operation lives
  on a worker or reader thread.
- **Alternatives considered:** a fixed-rate render loop (wastes CPU); an
  async runtime (a dependency, and more complexity than needed).
- **Revisit when:** profiling shows thread count or context switches as a
  bottleneck.

## ADR-0013 — Settings, keymaps, themes, language packs and tool descriptors are TOML

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** Tidepool must parse TOML anyway (`Cargo.toml`). One
  human-edited format keeps the codec surface small.
- **Decision:** TOML with a version key for every user-editable file; JSON
  only where a protocol requires it.
- **Consequences:** `codec::toml` must preserve comments and key order on
  round-trip for files Tidepool writes back (settings).
- **Alternatives considered:** JSONC (as Nadir uses).
- **Revisit when:** comment-preserving TOML writes prove too costly.

## ADR-0014 — Workspaces are untrusted until the user trusts them

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** Opening a Rust project with rust-analyzer can run its build
  scripts and proc macros; Gradle and `cargo` tasks run project code;
  agents could read the workspace. On 2026-11-23 the user accepted this
  ADR for M4.7, with a trust decision covering the folder trusted and
  every folder under it, and ADR-0067 records how.
- **Decision:** a new folder opens untrusted: no tasks, no build scripts or
  proc macros in rust-analyzer, no Gradle, and agents get only the open
  buffer with consent. One prompt trusts the folder; the decision is stored
  in user data.
- **Consequences:** slightly less help in a folder until it's trusted.
- **Alternatives considered:** trust by default (code execution on open).
- **Revisit when:** a sandboxing option makes untrusted execution safe.

## ADR-0015 — Platform order: Linux, then macOS, then Windows

- **Status:** Proposed
- **Date:** 2026-10-31
- **Context:** Development and CI run on Linux. iOS work needs macOS.
- **Decision:** Linux through M10; macOS in M11 with iOS; Windows in M12.
- **Consequences:** Windows users wait longest.
- **Alternatives considered:** Nadir's Linux → Windows → macOS order.
- **Revisit when:** Windows users become the priority.

## ADR-0016 — SHA-256 in `core` for download integrity only

- **Status:** Accepted
- **Date:** 2026-10-31
- **Context:** Managed installs download installers and jars (ADR-0002) and
  must verify them against pinned checksums.
- **Decision:** implement SHA-256 (FIPS 180-4) in `tidepool-core::hash`,
  tested against the NIST vectors, used only to compare a download with a
  pinned digest. No signatures, key handling or other crypto.
- **Consequences:** downloads are checked without a crate; anything beyond
  hashing still goes through ADR-0007's tools.
- **Alternatives considered:** shelling out to `sha256sum`/`shasum`
  (inconsistent across OSes); the `sha2` crate.
- **Revisit when:** a source publishes only signatures, not digests.

## ADR-0017 — `xtask` runs `cargo` itself, as a narrow exception to rule 2

- **Status:** Accepted; extended by ADR-0030 (`cargo xtask site`'s children: the gate's steps, run in-process, and `cargo run --example` of one example each of `tidepool-codec` and `tidepool-text`); extended by ADR-0035 (`cargo xtask bench`'s child: `cargo run --release --quiet -p tidepool-bench`); extended by ADR-0044 (`cargo xtask golden`'s children, from `ci`, `site` and `golden`: `cargo test --package <crate> --test golden` of each drawing crate)
- **Date:** 2026-11-01
- **Context:** `AGENTS.md` rule 2 says only `tidepool-toolchain` finds,
  installs, updates or spawns outside programs. `cargo xtask ci` (M0.3)
  exists to run cargo: `cargo metadata` and `cargo locate-project` for
  `deps`, `layers` and `unsafe-audit`, and `cargo fmt`, `cargo clippy` and
  `cargo test` for the gate. The matrix lets `xtask` use only `core` and
  `codec` (`docs/01-architecture.md`), and `toolchain` does not exist
  before M5.1. The Claude Code hook also builds `xtask` before it runs, so
  everything `xtask` links is compiled before any check
  (`docs/04-quality.md` → "Command line and rules").
- **Decision:**
  - `xtask`, which is dev-only and never shipped, may spawn `cargo`
    directly with `std::process::Command`. That is the cargo running it
    (`CARGO`, if not empty), or else `cargo` on the `PATH`.
  - Its only children are `cargo metadata`, `cargo locate-project`, and
    `ci`'s fmt, clippy and test steps.
  - Every child is an argv vector, never a shell. Each runs in the root,
    with standard input closed and `CARGO_NET_OFFLINE=true`.
  - The Tidepool binary and every library crate still follow rule 2.
- **Consequences:**
  - `xtask` stays at `core` and `codec`, and its build stays small and
    fast for the hook.
  - The exception must be named in `AGENTS.md` rule 2 once accepted. That
    edit needs the user's approval, so it is not made here.
  - Any other program `xtask` runs needs this ADR extended first:
    `package`'s `lipo`, `iconutil` and `rc.exe` (`docs/05-release.md`,
    M11.6, M12.4, M14.4), and any child process `fuzz-smoke` uses (M1.6).
- **Alternatives considered:**
  - `xtask` depends on `tidepool-toolchain`. It does not exist until M5.1,
    it would need a matrix change, and it would put descriptors, detection
    and installs into what the hook compiles before checking.
  - A shell script for the gate. Rule 2 forbids a shell, and it would not
    be portable to Windows.
- **Revisit when:** `xtask` needs any program other than `cargo` (M1.6 or
  M11.6, whichever comes first), or `tidepool-toolchain` gains a process
  API that `xtask` could use within the matrix.

## ADR-0018 — Unicode data: the official UCD files are kept in the repository, and `xtask ucd` generates the tables

- **Status:** Accepted; on 2026-11-24, with Rust 1.100.0, whose `std` uses
  Unicode 18.0.0, the files moved to `crates/text/ucd/18.0.0/` as its last
  point asks, in place of 17.0.0's (M1.1's note)
- **Date:** 2026-11-01
- **Context:** `pos` finds extended grapheme cluster boundaries (UAX #29,
  roadmap M1.1). Those need three Unicode properties that `std` does not
  expose: `Grapheme_Cluster_Break`, `Extended_Pictographic` and
  `Indic_Conjunct_Break`. Rust 1.99's `std` uses Unicode 17.0.0
  (`char::UNICODE_VERSION`). Build scripts may not download anything
  (`docs/02-dependency-policy.md`), and `xtask` never calls the network
  (`docs/04-quality.md`). The user approved the download and this record
  on 2026-11-01.
- **Decision:**
  - The official Unicode 17.0.0 files are kept, unchanged, in
    `crates/text/ucd/17.0.0/`. They were downloaded once, on 2026-11-01,
    from `https://www.unicode.org/Public/17.0.0/`:
    - `ucd/auxiliary/GraphemeBreakProperty.txt`, `ucd/emoji/emoji-data.txt`
      and `ucd/DerivedCoreProperties.txt` are the property sources;
    - `ucd/auxiliary/GraphemeBreakTest.txt` is the conformance test, used
      only by tests;
    - `license.txt`, from `https://www.unicode.org/license.txt`, is the
      Unicode License v3.
  - `xtask` pins each file's SHA-256 and checks it before reading the
    file. `cargo xtask ucd` writes the generated tables into
    `tidepool-text`. `cargo xtask ucd --check`, a `ci` step, fails when the
    committed tables differ from what the files produce.
  - The files are an asset with a compatible license, listed in
    `docs/02-dependency-policy.md` → "Assets". They are data, not code, so
    they are not a dependency.
  - The generated tables ship in the binary, so `LICENSES.txt` carries the
    Unicode license next to the fonts' licenses.
  - The Unicode version follows `std`. A test fails when the tables'
    version differs from `char::UNICODE_VERSION`. A Rust upgrade that
    changes it adds the new version's files, moves the pins and regenerates
    the tables, as a change of its own.
- **Consequences:**
  - About 1.47 MB of text per Unicode version in the repository
    (`DerivedCoreProperties.txt` is 1.13 MB of it).
  - Segmentation is tested against every case in `GraphemeBreakTest.txt`.
  - The tables and `std`'s character properties always agree on the
    Unicode version.
- **Alternatives considered:**
  - Downloading the files at build time: build scripts may not download.
  - Hand-written tables: no reproducible link to the source data.
  - Keeping only the `Indic_Conjunct_Break` lines of
    `DerivedCoreProperties.txt` (tens of KB): the kept file could no longer
    be checked against the official one.
  - The user downloading the files on each machine: slower, and nothing
    gained.
- **Revisit when:** Rust's `char::UNICODE_VERSION` changes, or another
  crate needs Unicode data: general categories and scripts for `regex`
  (M4.4), or display width for the editor and terminal. Those add their
  files to this directory under the same rules.

## ADR-0019 — Text positions: byte offsets are canonical; lines end at LF, CR LF or CR; bad positions are errors

- **Status:** Accepted
- **Date:** 2026-11-01
- **Context:** M1.1 fixes the position model that `editor`, vim mode,
  `lang` (LSP), `syntax`, `regex` and `agent` all build on. LSP 3.17 says
  lines end at `\n`, `\r\n` or `\r`, lets client and server agree on
  `utf-8`, `utf-16` or `utf-32` columns, and forbids a position between `\r`
  and `\n`. rustc, rust-analyzer and git treat a lone CR as an ordinary
  character. Positions arrive from outside: LSP servers, agents, cargo's
  JSON and session files. The user accepted this record on 2026-11-01.
- **Decision:**
  - A position in a `Rope` is a byte offset; ranges are byte ranges. Char
    and UTF-16 offsets, and columns in bytes, UTF-16 units or chars
    (`Unit::{Byte, Utf16, Char}`, LSP's three encodings), are conversions,
    always given the unit explicitly.
  - Lines end at LF, CR LF or a lone CR. VT, FF, NEL, LS and PS are
    ordinary characters. A text has one more line than it has line breaks.
  - The offset between a CR and its LF is a valid position. It is on the
    line that CR LF ends, one column past the line's content.
  - Rope chunks never split a CR LF pair.
  - Edits, slices, iterator constructors and conversions return
    `Result<_, TextError>` and change nothing on error. Boundary and
    grapheme queries are total. Nothing panics on a bad position.
- **Consequences:**
  - A file with a lone CR shows a line break where rustc and rust-analyzer
    see none. `lang` maps positions between the two (M6.3, M6.4).
  - A malformed position from outside cannot crash the IDE.
  - LSP cannot express the CR|LF offset; `lang` moves it before sending.
- **Alternatives considered:**
  - LF-only lines (rustc, git): differs from LSP clients such as VS Code.
  - Char offsets as the canonical unit (as ropey does): every LSP and
    file-offset use would pay a conversion.
  - Panicking on bad positions, as `std` does for strings: an outside
    position could crash the IDE.
  - An `InsideCrlf` error for the CR|LF offset: byte to line/column would
    then fail on an offset that edits accept.
- **Revisit when:** a supported language server disagrees in practice, or
  vim mode needs another view of lines.

## ADR-0020 — Edits are canonical change sets of byte-range replacements holding rope text; undo is a revision tree that applies every step to the buffer's rope

- **Status:** Accepted
- **Date:** 2026-11-01
- **Context:** M1.2 fixes the edit and undo model that these build on:
  - `editor`: multi-cursor, clipboard, buffers;
  - vim mode: one undo step per typed command, Insert session or macro
    replay;
  - `lang`: LSP `TextEdit`s and incremental sync;
  - `syntax`: changed ranges;
  - `agent`: a proposal is one undo step.

  Untrusted LSP servers and agents send edits. Positions are byte offsets
  (ADR-0019). The main thread never waits (ADR-0012), so typing, 10,000
  cursors, long macros and 100 MB edits must stay cheap, and saves finish
  on workers. The user accepted this record on 2026-11-01.
- **Decision:**
  - **`ChangeSet`:** a sorted list of replacements in old-text byte offsets,
    each holding its new text as a `Rope`. Touching edits merge and no-ops
    vanish, so equality is structural.
    - Built from the text and edits in any order, with a stable sort.
    - Overlapping edits are an error.
    - Inserts at one offset keep their order.
    - A result over `isize::MAX` bytes is an error.
    - `invert` takes the text before.
  - **Mapping a position:**
    - kept text shifts;
    - the edges of a replaced range stick to the kept text beside them;
    - at a pure insert, or strictly inside a replaced range,
      `Assoc::Before`/`After` decides.
  - **`Selection`:** one or more `Cursor { anchor, head }`, sorted and
    merged. The primary survives.
    - Ranges merge when they share a byte.
    - A caret joins a range it is inside or at the edge of (the earlier
      one, where two touch).
    - Equal carets become one.
    - Touching ranges stay apart.
  - **`Transaction::change_each`** (multi-cursor):
    - merges overlapping deletions and identical edits from different
      cursors;
    - rejects other overlaps;
    - maps cursors through the unmerged edits, so seams are kept.
  - **`History`:** an arena tree.
    - It applies every commit, undo, redo and jump to the caller's rope,
      after checking by pointer identity that it is the tree the history
      last produced.
    - Each returns the text before and one change set per hop.
    - Grouping is `New`, `Command(GroupId)` (ids unique in the process) or
      `Coalesce { kind, window }` with an `Instant` the caller supplies.
    - An open revision keeps its change as a few pieces, merged like a
      binary counter.
    - Saves use `checkpoint()` (a sealed revision and its text), then
      `mark_saved(&Checkpoint)`.
    - Redo takes the child created or visited last; older branches stay
      reachable through `jump_to`.
    - No pruning in v1. Revision ids are opaque and the root is a method.
- **Consequences:**
  - Inverting and undoing a huge delete costs O(1) to O(log n) and shares
    memory.
  - An Insert session stays one replacement.
  - A group of K scattered edits costs O(K log K).
  - Every buffer edit must go through its history. After an outside edit,
    every call that takes the rope (`commit`, `undo`, `redo`, `jump_to`)
    is `HistoryMismatch` until the buffer restores `history.text()`.
  - `lang` sends changes last first, on `Step.before`.
  - Mapping through a composed set is exact only away from its
    replacements, so the history returns each hop separately.
  - Mapping through a built change set forgets the seams between touching
    edits.
  - An asynchronous edit in the middle of an Insert session splits it into
    two undo steps.
  - History memory grows with the session, deleted secrets included, until
    pruning is designed.
- **Alternatives considered:**
  - Retain/delete/insert lists as the stored form: mapping is O(k), and LSP
    needs a conversion. They are kept only as compose's internal view.
  - Keeping touching edits apart: no canonical form and no structural
    equality. `change_each` keeps seams instead.
  - Change sets that carry their deleted text and are checked by content:
    O(deleted) per check.
  - Checks by length or by size fingerprint: they miss outside edits that
    keep the size.
  - The caller applies edits and the history only records them: the text
    and the history can diverge.
  - Begin/end groups, or a bare `Join`: state can be left unbalanced, and
    unrelated asynchronous edits join a session.
  - Re-composing a whole group on every join: O(K²) for macros.
  - `mark_saved` by revision id: a snapshot of a still-open revision could
    be marked saved after more typing.
  - `String` texts: invert copies 100 MB.
  - A rope snapshot per revision: no mapping and no incremental sync.
  - Pruning now: no consumer needs it yet.
- **Revisit when:**
  - undo must persist across restarts (`Instant` cannot);
  - history memory shows up in profiles or in large-file editing;
  - a multi-cursor edit in M4.2's command tests or benchmarks takes more
    than one 16 ms frame;
  - collaborative editing, or rebasing agent proposals, needs transforms;
  - vim conformance needs Vim's line-based mark rules (M7.3).

## ADR-0021 — Every source file starts with the Apache-2.0 header of `LICENSE`'s appendix; `cargo xtask headers` checks it; the RFC 8259 examples keep the IETF Trust's notice

- **Status:** Accepted; extended by ADR-0030 (HTML, CSS and JavaScript files carry the header too, as the demo page's do)
- **Date:** 2026-11-02
- **Context:**
  - On 2026-11-01, asked which of Nadir's conventions Tidepool should
    adopt, the user chose a license header on every source file, enforced
    by a `cargo xtask headers` check. Nadir's ADR-0037 is the model; the
    details below adapt it, and the user reviews them with the change that
    records this ADR.
  - `LICENSE` is the Apache License 2.0. Its appendix gives the notice to
    attach, with the holder filled in: "Copyright 2026 Joseph Anthony
    Abbott III". No source file carries it yet.
  - A script cannot start with a comment: its `#!` line comes first.
  - `crates/text/src/pos/grapheme/tables.rs` is generated by
    `cargo xtask ucd` from the Unicode Character Database, and its header
    already names its sources and the Unicode License v3 (ADR-0018).
  - `crates/codec/tests/json/rfc8259_image.json` and
    `rfc8259_locations.json` are the examples of IETF RFC 8259, section 13,
    ported with Nadir's JSON tests. Under the IETF Trust's Legal
    Provisions they are Code Components under the Revised BSD License,
    whose notice must go with them (Nadir's ADR-0037). Nadir keeps that
    notice in its `tests/json.rs`; Tidepool's port does not have it: no
    file under `crates/` mentions the IETF.
  - The user accepted this record on 2026-11-02 (M0.7) with two answers:
    - The open question below: Tidepool gets a root `NOTICE`, as Nadir
      has, holding the project's name and copyright line and nothing else,
      which ships beside `LICENSE` in each package (`docs/05-release.md`).
    - An exception to "Files that carry it" below:
      `.github/workflows/codeql.yml`, still GitHub's starter workflow word
      for word and with no notice of its own, is exempt by path, beside
      the grapheme tables, until M0.8 rewrites it as the project's own and
      gives it the header.
- **Decision:**
  - **The header** is the appendix's notice, word for word, in the file's
    comment syntax, followed by one blank line. It goes on line 1, or
    straight after a `#!` line. In Rust:

    ```rust
    // Copyright 2026 Joseph Anthony Abbott III
    //
    // Licensed under the Apache License, Version 2.0 (the "License");
    // ...
    // limitations under the License.
    ```

  - **Files that carry it:** Rust (`.rs`), shell scripts (`.sh`), and the
    workflows in `.github/workflows/`. A new kind of source file joins the
    check when the first one appears.
  - **Files that do not:** configuration and data (TOML, Markdown, JSON and
    JSONC, YAML outside the workflows such as `dependabot.yml` and the issue
    forms, test vectors, fuzz corpora, the UCD files, fonts, goldens), and
    generated files that carry another license's notice. Today that is
    only the grapheme tables, which the check lists by path.
  - **`cargo xtask headers`** (M0.7) runs in `cargo xtask ci` after
    `unsafe-audit`. It fails a file whose header is missing, altered or
    out of place, naming the line and what it should be. A unit test
    compares its text with `LICENSE`'s appendix.
  - **New source files get the header now,** before M0.7 lands, so the
    check finds only the files that predate this record.
  - **The RFC 8259 examples** keep the IETF Trust's legend beside them, in
    `crates/codec/tests/json.rs`, as Nadir's tests do.
  - **Open:** whether Tidepool gets a root `NOTICE` file, as Nadir has. The
    license does not require one; M0.7 asks the user.
- **Consequences:**
  - Good: every source file says whose it is and under which license, and
    a file copied out of the repository keeps saying so; the check keeps
    the text the same everywhere; the RFC 8259 examples carry the notice
    their license asks for.
  - Bad: each Rust file grows by 14 lines and its lines move down, so
    M0.7's change touches every source file at once. A new kind of source
    file is unchecked until the check knows it.
- **Alternatives considered:**
  - An `SPDX-License-Identifier: Apache-2.0` line alone: shorter, but not
    the appendix's notice, and not what Nadir does.
  - The header on the generated tables too: the file would name two
    licenses for data that is Unicode's.
  - No headers: the license covers the repository, but a file copied out of
    it carries nothing.
- **Revisit when:** a file that is not the project's own enters the
  repository, or a contributor's file needs its own copyright line.

## ADR-0022 — CodeQL scans the Rust code and the workflows with pinned actions; Dependabot updates the pins; `cargo xtask workflows` enforces the CI supply-chain rules

- **Status:** Accepted; extended by ADR-0030 (the `pages.yml` row: GitHub's two Pages actions besides checkout and cache, and the deploy job's `pages` and `id-token` writes) and ADR-0076 (the `release.yml` row: checkout only, no writes, and `cargo publish` online)
- **Date:** 2026-11-02
- **Context:**
  - `docs/04-quality.md` → "CI" says every action is pinned by its full
    commit SHA with its tag in a comment, and that the workflow's token
    gets `contents: read`. `ci.yml` (M0.4) follows that; nothing checks
    it.
  - On 2026-11-01 the user added `.github/workflows/codeql.yml` from
    GitHub's template. It uses `actions/checkout@v7`,
    `github/codeql-action/init@v4` and `github/codeql-action/analyze@v4` by
    tag, has no top-level `permissions`, grants its job `packages: read`
    and `actions: read` beside what it needs, and leaves the checkout's
    token in `.git/config` (no `persist-credentials: false`). The same day
    the user added `.github/dependabot.yml` from GitHub's starter file. Its
    `package-ecosystem` is empty, so it updates nothing.
  - On 2026-11-01 the user chose to adopt Nadir's workflow check. Nadir's
    ADR-0032 settled the same two template files there.
- **Decision:**
  - **CodeQL** is allowed, in `codeql.yml` only: `github/codeql-action/init`
    and `analyze`, pinned by SHA with the tag in a comment, as is its
    `actions/checkout`. It scans `rust` and `actions` (the workflows
    themselves) with no build, using the `security-extended` queries, on
    pushes to `main`, on pull requests, weekly and by hand. The workflow's
    top-level permissions are `{}`; its job has `contents: read` and
    `security-events: write`. A newer push to a pull request cancels its
    older run, as in `ci.yml`.
  - **Dependabot** watches `github-actions` only: weekly, for releases at
    least 7 days old (`cooldown`), with the week's updates in one pull
    request whose commits start `ci:`. It has no `cargo` entry: there are
    no crates to update, and `cargo xtask deps` fails on one.
  - **`cargo xtask workflows`** (M0.8) runs in `cargo xtask ci`. It reads
    each file in `.github/workflows/` line by line and fails:
    - a workflow with no row in its table of the actions each workflow may
      use and the jobs that may grant `write`, with which permissions;
    - an action not in its workflow's row, not pinned by 40 hex digits, or
      with no `# v…` comment on its line;
    - top-level permissions other than `{}` or `contents: read`, or none;
    - a job's `write` on a permission its row does not name, or permissions
      written on one line (`write-all`, `read-all`, `{ … }`), which it
      cannot read;
    - `pull_request_target`, which runs with the base repository's token;
    - an `actions/checkout` without `persist-credentials: false`.
  - **The table today:** `ci.yml` may use `actions/checkout` and
    `actions/cache`, and none of its jobs may write. `codeql.yml` may use
    `actions/checkout`, `github/codeql-action/init` and
    `github/codeql-action/analyze`, and its analysis job may write
    `security-events`. The release workflow (M14.4) adds its row.
- **Consequences:**
  - Good: the CI rules in `docs/04-quality.md` are checked on every push,
    as `deps` and `layers` check the dependency rules. Code scanning covers
    the Rust code and the workflows. Pins move forward by reviewed pull
    requests, a week after a release.
  - Bad: a line-based reading misses a `uses:` or a permission written in
    flow style or in a block scalar, so workflows are written one key a
    line. The `security-extended` queries raise more alerts to triage.
    CodeQL is one more action with a write permission, though only to code
    scanning. A new workflow must add its row to the table first.
- **Alternatives considered:**
  - zizmor or actionlint in CI: tools from outside the workspace,
    downloaded on every run. CodeQL's `actions` queries cover workflow
    injection and unpinned actions; the `xtask` check covers the project's
    own rules.
  - Parsing the workflows as YAML: the YAML subset in `tidepool-codec` is
    far off on the roadmap, and the check needs a few line shapes.
  - CodeQL's actions left pinned by tag: a moved tag would run new code with
    `security-events: write`, unreviewed.
- **Revisit when:** a workflow needs a flow-style `uses:` or a reusable
  workflow from another repository; the release workflow lands; CodeQL's
  alerts outgrow triage; or GitHub makes immutable actions the default,
  which would make a tag as safe as a SHA.

## ADR-0023 — Every workspace member has a README in one shape; `cargo xtask crates` checks the members' manifests and READMEs

- **Status:** Accepted; its README shape and its `## Status` and `## Design` rule are superseded by ADR-0028, and its `publish = false` rule by ADR-0076
- **Date:** 2026-11-02
- **Context:**
  - On 2026-11-01 the user chose per-crate READMEs: a `README.md` in each
    crate saying what it is, its status, and where its spec lives.
  - Nadir publishes its crates, so its READMEs are crates.io pages with
    tested examples (Nadir's ADR-0039). Tidepool's crates are the parts of
    one application and are not published; their readers are contributors
    and coding agents.
  - Each crate's `//!` doc says what it is and names its spec, but not what
    is built. On 2026-11-02, 22 of the 26 members were empty, and nothing in
    their folders said so.
  - `docs/04-quality.md` notes that members are expected to use edition
    2024 and `[lints] workspace = true`, and that no check verifies it. Only
    `xtask` sets `publish = false`; for the other members, only Claude
    Code's settings deny `cargo publish`.
- **Decision:**
  - **Every member has a `README.md`** in this shape:
    - `# <package name>`, then a paragraph: what it is, and how it fits in
      Tidepool;
    - its layer, and the workspace crates it may use, as the dependency
      matrix in `docs/01-architecture.md` gives them;
    - `## Status`: what is built, with the tasks that built it, and what is
      not yet, with the tasks that will build it;
    - `## Design`: its spec and the ADRs that shape it;
    - `## Rules`: whether it may hold `unsafe`, and the path-scoped rules in
      `.claude/rules/` that apply to it;
    - `## Checks`: the commands that test it;
    - `## License`.
  - **A task that changes what a crate has built updates its README** in
    the same change (`AGENTS.md` → "Definition of done").
  - **`cargo xtask crates`** (M0.9) runs in `cargo xtask ci`. It fails a
    member whose `[package]` does not inherit `edition`, `version` and
    `license` from the workspace, or lacks `publish = false` or
    `[lints] workspace = true`; or whose `README.md` is missing, does not
    start with `# <package name>`, lacks a `## Status` or `## Design`
    section, or names a task ID that `docs/roadmap.md` does not have.
  - No examples, doc tests or crates.io metadata: nothing is published.
- **Consequences:**
  - Good: whoever opens a crate's folder sees whether it is built and what
    to read. Manifests cannot drift from the workspace's edition and lints,
    and `cargo publish` fails on every member, inside Claude Code or not.
  - Bad: 26 READMEs to keep true as tasks land. The check verifies their
    shape and their task IDs, not whether what they call built is.
- **Alternatives considered:**
  - Nadir's crates.io shape with tested examples: a landing page for users
    of a published crate, which Tidepool's crates are not.
  - A status column in `AGENTS.md`'s workspace map: one more table to keep
    true, and not where someone browsing a crate looks.
  - The status in each crate's `//!` doc: a code change for every status
    change, and rustdoc is not where a contributor starts.
- **Revisit when:** a crate is published for use outside Tidepool (it then
  gets Nadir's crates.io shape), or the READMEs drift despite the check.

## ADR-0024 — The roadmap is re-planned from the state of the code on 2026-11-02; task IDs are stable

- **Status:** Accepted
- **Date:** 2026-11-02
- **Context:**
  - The roadmap, the docs and the Claude Code files were written on
    2026-10-31, before any code. By 2026-11-02, M0.1–M0.4, M1.1, M1.2 and
    M1.4 were done, `AGENTS.md` and `README.md` still said "design
    complete, no code yet", and the finished tasks had left open questions
    in their notes and in `docs/04-quality.md`.
  - On 2026-11-01 the user asked to rebuild the documentation, the Claude
    Code files and the roadmap, with Nadir's docs as the reference, and
    chose to refresh and re-plan rather than rewrite: keep the accepted
    ADRs and the notes on finished tasks, and split the unfinished
    milestones into finer tasks, as Nadir's roadmap has them. The splits
    and additions below are the plan the rebuild proposes; the user
    accepts it, or changes it, in review (M0.6).
  - Code cites task IDs: `xtask`'s list of commands not yet implemented
    (M1.6, M2.4, M3.2, M4.1, M5.1, M11.6, M12.4, M14.4), and comments in
    `ci.yml`, `text` and `codec`.
  - The plan itself had gaps:
    - M2.3 required golden frames, but the golden harness was M2.4, which
      depended on M2.3.
    - M5.2 depended on M2.2 for processes, but no task built
      `platform::process`.
    - `core::path` (`docs/subsystems/core.md`) was in no task's `Do` line.
    - The bench harness had no task, though M4.1 needs it, as `xtask` says.
    - Crash reports and buffer recovery (`docs/05-release.md`), the image
      and hex viewers (`docs/subsystems/editor.md`) and the `--smoke-test`
      mode were in no task.
    - Display width, which the terminal grid and the TUI need, was in no
      task, and needs Unicode data that ADR-0018 does not cover yet.
- **Decision:**
  - **Task IDs never change.** A new task takes the next free number in its
    milestone and is listed where it is to be done. A split task keeps its
    ID on the part that finishes what it promised, so every `Depends` line
    that names it stays true. The finished tasks and their notes are
    unchanged.
  - **Splits** (the new IDs come first, in work order):
    - M1.5: M1.7 the TOML parser, then M1.5 the preserving document model;
    - M2.2: M2.2 window, events, waker and present, then M2.7 clipboard and
      paths;
    - M2.3: its golden frames move to M2.4, with the harness;
    - M2.5: M2.8 the TrueType parser and rasterizer, with the font files,
      then M2.5 atlas, layout and fallback;
    - M3.3: M3.5 the painter and ui goldens, M3.6 the controls, then M3.3
      collections and overlays;
    - M4.2: M4.6 commands and the keymap engine, then M4.2 the editing
      commands;
    - M4.3: M4.7 folders, trust and settings, then M4.3 buffers, session
      and their panels;
    - M4.4: M4.8 the regex engine, then M4.4 search;
    - M5.4: M5.8 the VT parser and grid, M5.9 the PTY, then M5.4 the
      terminal panel;
    - M6.3: M6.7 sessions and diagnostics, M6.8 navigation and hover, then
      M6.3 the other features;
    - M10.2: M10.7 inflate, deflate and PNG, then M10.2 ZIP, XML and the
      inspector;
    - M11.1: M11.7 window and events, M11.8 the rest of `platform`, then
      M11.1 the macOS gate.
  - **Added tasks:** M0.6 the contribution workflow and crate READMEs; M0.7
    license headers (ADR-0021); M0.8 the CI supply chain (ADR-0022); M0.9
    `cargo xtask crates` (ADR-0023); M1.8 `core::path`; M1.9 the bench
    harness; M4.9 crash reports and recovery; M5.7 `platform::process`;
    M12.5 the repository's tooling on Windows; M13.4 the image and hex
    viewers; M14.7 a security review pass.
  - **`Depends` re-pointed to what a task needs:** M3.2 and M5.1 need only
    the TOML parser (M1.7); M5.2 needs M5.7, not M2.2; M6.2 needs the
    editor view (M4.1), not search; M6.4 needs M6.7; M7.4 needs navigation
    (M6.8); M13.2 needs the regex engine (M4.8); the editor panels of
    M8.2, M8.3 and M10.6 need the shell and buffers (M4.3); M14.4 needs the
    workflow check (M0.8); M1.9's baseline needs the reference machine
    (M0.5); and every task with a fuzz target depends on M1.6, directly or
    through another task.
  - **Open questions became `Decide first` lines** on the first task that
    needs the answer: the `Proposed` ADRs; how fuzz targets, allocation
    caps and children fit `xtask` (M1.6); ADR-0017's children for `bench`,
    `golden` and `package` (M1.9, M2.4, M11.6, M12.4); this ADR's three
    siblings, ADR-0021 to ADR-0023 (M0.7, M0.8, M0.9), and ADR-0015, the
    platform order, which no task asked about (M11.7); the Xvfb read-back
    (M2.2); the testkit edges (M5.1); Unicode data for regex classes and
    display width (M4.8, M5.8); the reference agents' workspace (M9.2);
    vendoring `toml-test` and the CommonMark examples (M1.7, M6.5); and a
    root `NOTICE` (M0.7).
  - **References that moved.** Where a reference named the part of a split
    task that now has a new ID, the docs that can change were updated:
    `docs/subsystems/vim-mode.md` (the keymap engine: M4.6, was M4.2) and
    `docs/subsystems/text-and-formats.md` (the CR|LF position in `lang`:
    M6.7, was M6.3). Accepted ADRs are not rewritten, so read their old
    references this way: ADR-0018's "`regex` (M4.4)" is now M4.8, and
    ADR-0019's "(M6.3, M6.4)" is now M6.7 and M6.4. Every other ID in code,
    docs and notes keeps its meaning.
  - The milestones' goals, the platform order (ADR-0015) and the GUI-first
    order (ADR-0003) do not change. Two milestones' exit criteria do: M0's
    add the new checks, and M1's add the text files, TOML's preserving
    writes and the bench baseline, which M1.3, M1.5 and M1.9 deliver.
- **Consequences:**
  - Good: tasks are small enough for a session each; a task asks the
    decisions it needs before its code; the IDs in code and notes keep
    their meaning, and the few doc references that moved are listed above.
  - Bad: 103 tasks instead of 77, and numbers within a milestone are no
    longer in order.
- **Alternatives considered:**
  - Renumbering every task in order: easier to read, but code, notes, ADRs
    and commit messages cite the old numbers.
  - Rewriting the roadmap from scratch: the user chose to keep the finished
    tasks and their notes.
- **Revisit when:** a milestone's tasks no longer fit a session each, or
  the plan needs another re-plan; record that as an ADR like this one.

## ADR-0025 — Saving follows symbolic links to their target; the temp file starts private and loses setuid and setgid through one `cfg(unix)` in `text::file`; what a rename changes is documented, and `buffers` checks it

- **Status:** Accepted; ADR-0032 adds a second exception to rule 5: `cfg(unix)` and `cfg(windows)` in `core::path`'s tests; ADR-0034 follows a relative link from the link's own directory as Windows reaches it (Unix keeps the lexical join) and allows `cfg(windows)` in `text`'s link tests
- **Date:** 2026-11-03
- **Context:**
  - M1.3 builds `text::file`'s atomic save: a temp file in the same
    directory, fsync, rename, permissions kept. `text` may use only `core`
    (dependency matrix), so it has `std` and nothing of `platform`.
  - A rename replaces whatever the path names. A path that is a symbolic
    link becomes a regular file and the link's target keeps its old
    content. The renamed file is a new file, so a hard link to the old one
    keeps the old content, and on Unix the owner and group become the
    saver's. `std` shows a link count or an owner only through
    `std::os::unix`.
  - `std` creates a file with mode 0666 minus the umask (usually 0644).
    Only `std::os::unix::fs::OpenOptionsExt::mode` sets the mode when the
    file is created. A temp file chmod'ed after it is created can be
    opened in that gap by another local user who can read the directory,
    and that descriptor reads whatever is written later: for a 0600 file,
    a leak of the text that rule 7 forbids.
  - `AGENTS.md` rule 5 keeps `#[cfg(target_os = ...)]` in `sys`,
    `platform`, `toolchain`'s install plans and `xtask`'s packaging.
  - The user answered three questions on 2026-11-03: save to the link's
    target (recommended); document what a rename changes and let
    `workspace::buffers` (M4.3) check it (recommended); one `cfg(unix)`
    for the temp file's mode (recommended).
  - M1.3's security review then showed that copying the target's whole
    mode keeps setuid and setgid on a file whose owner and group the
    rename changed: root saving a user's 4755 file made a setuid-root file
    of that user's bytes. A write in place would have cleared both bits,
    as the kernel does on an unprivileged write, and as `cp` does when it
    does not keep the owner. The review also found that a save changes the
    group even when the owner stays, and that on Linux the new file takes
    its directory's default POSIX ACL. On 2026-11-04 the user chose to
    clear the two bits in the same `cfg(unix)` (recommended), and to
    record that here before this ADR's first commit (recommended).
- **Decision:**
  - **Links are followed.** `file::save` follows the chain of symbolic
    links at the path, at most 40, to the file they name, and saves there:
    the temp file goes in the target's directory and is renamed over the
    target, so the links stay links. A link to nothing creates its target.
    A chain longer than 40 is an error.
  - **The temp file starts private.** When the target exists, `text::file`
    creates the temp file with mode 0600 on Unix, through `std`'s
    `OpenOptionsExt::mode` behind one `#[cfg(unix)]`, and gives it the
    target's permissions before the rename. A new file's temp file gets
    `std`'s default mode, which the new file would have anyway. Rule 5
    allows this one use, and `cfg(unix)` in `text`'s tests that check
    modes and links.
  - **Setuid and setgid are cleared.** The same `cfg(unix)` masks them out
    of the mode the temp file is given (`PermissionsExt`), so a save never
    carries them over to the saver's owner and group.
  - **A rename's other changes are documented, not detected.**
    `text::file`'s docs say that a save splits a hard link, gives the file
    the saver's owner and group on Unix (even when only the group differs)
    and the access list its directory passes on (a default POSIX ACL on
    Linux, the inherited ACL on Windows), and drops extended attributes.
    M4.3's `buffers`, which may use `platform`, checks the link count,
    owner and group before a save, and warns or writes in place.
- **Consequences:**
  - Dotfiles kept as links save as users expect. An untrusted workspace
    can hold a link to a file outside it: saving it writes there, as vim
    and VS Code do. The editor shows the path it opened, so what it
    writes is the file it showed.
  - No other process can open a temp file of an existing file before its
    mode is final.
  - A setuid or setgid file loses the bit when saved, as it would when
    written in place; it must be set again by hand.
  - Until M4.3, a save through `text::file` alone splits hard links and
    changes owners and groups without a word. Access lists are documented
    only: no task checks them.
  - Rule 5 has an exception outside the crates it names, in `AGENTS.md`
    and `CONTRIBUTING.md`.
- **Alternatives considered:**
  - Refusing to save through a link: safest, but surprising for dotfiles.
  - Renaming over the link: quietly turns it into a regular file.
  - `cfg(unix)` in `text` for the link count and owner, writing in place
    when a rename would change them: more OS code in `text`, which the
    user declined for now.
  - Always writing in place: keeps the file's identity, but a crash in
    the middle of a write corrupts the file.
  - Taking the temp-file creator from the caller, `platform`'s through
    `buffers`: no `cfg` in `text`, but the gap stays open until M4.3.
  - A chmod right after the file is created: the gap stays.
- **Revisit when:** `platform` grows file metadata that `text` could be
  given instead of the `cfg`; or users report a save that changed a file's
  owner, links or access list.

## ADR-0026 — `codec::toml` parses TOML 1.1; its compliance cases are toml-test v2.2.0's 1.1 list, vendored as test-only fixtures

- **Status:** Accepted; the question its Consequences leave to M1.5 is answered by ADR-0031: the writer writes TOML 1.0 syntax for the text it creates
- **Date:** 2026-11-04
- **Context:**
  - M1.7 builds `codec::toml`, the parser that settings, keymaps, themes,
    packs and tool descriptors (ADR-0013) and `Cargo.toml` go through. Its
    `Decide first` line asked whether to vendor the `toml-test` suite's
    cases, once their license was confirmed, or to write the compliance
    cases by hand.
  - `toml-lang/toml-test` is MIT-licensed ("Copyright (c) 2018 TOML
    authors", its `LICENSE`, read on 2026-11-04). Release v2.2.0 (commit
    `ce08da1ddb075d1c7596d663c7fcba9a2ae02c5c`, published 2026-04-30)
    lists each TOML version's cases: `tests/files-toml-1.1.0` names 895
    files, 106,344 bytes, with 214 valid documents (each with its expected
    value as tagged JSON) and 467 invalid ones.
  - TOML 1.1.0 was published on 2025-12-24. It adds newlines and trailing
    commas in inline tables, the `\xHH` and `\e` escapes, and optional
    seconds in times, and clarifies the rest. Cargo parses TOML 1.1 since
    cargo#16415 (merged 2025-12-29), so a `Cargo.toml` may use any of it,
    and a TOML 1.0 parser would reject that manifest.
  - On 2026-11-04 the user chose TOML 1.1 (recommended) and to vendor
    toml-test (recommended).
- **Decision:**
  - `codec::toml` parses TOML 1.1. Nothing that is valid TOML 1.0 is
    rejected, since 1.1 only relaxes 1.0. There is no strict 1.0 mode.
  - The files on toml-test v2.2.0's `files-toml-1.1.0` list, and the list
    itself, are copied unchanged into `crates/codec/tests/toml-test/`, with
    the MIT notice and their source beside them in a `NOTICE.md`, and an
    Assets row in `docs/02-dependency-policy.md`. They are test-only and
    never in a release binary. `.gitattributes` keeps their bytes as they
    are, since some cases are about CR, BOMs and invalid UTF-8.
  - The test reads each valid case's expected JSON with `codec::json` and
    compares it with the parsed value. toml-test's Go runner is not
    copied: its comparison rules are written again in the test.
- **Consequences:**
  - The parser is checked against the cases other TOML parsers use.
  - Every manifest Cargo accepts can be read.
  - About 900 small files in the repository. A newer toml-test release is
    taken by replacing the directory and its notice in one change.
  - M1.5's writer must decide whether it writes 1.1 syntax. A file that
    uses 1.1 syntax cannot be read by tools that only know TOML 1.0.
- **Alternatives considered:**
  - TOML 1.0, as the roadmap first said: rejects manifests Cargo accepts.
  - 1.1 with a strict 1.0 mode: more code and tests for a mode nothing
    needs yet.
  - Hand-written cases: no third-party data, but no outside check of our
    reading of the spec.
  - Only the cases taken from the spec's examples (about 100 files): far
    less coverage of edge cases.
- **Revisit when:** a TOML release after 1.1, or a toml-test release that
  changes the 1.1 list.

## ADR-0027 — Fuzz targets live in each parser crate's `tests/fuzz.rs`, driven by an engine in `core::testing`; `fuzz-smoke` runs them through `cargo test`; over-allocation is caught by `Limits` and the peak memory on Linux

- **Status:** Accepted
- **Date:** 2026-11-07
- **Context:**
  - M1.6 builds `cargo xtask fuzz-smoke` (`docs/04-quality.md` → "Fuzz
    smoke"), which that spec called provisional on three points that
    M1.6's `Decide first` line asked.
  - Its first targets are JSON and TOML in `codec`, and the decoder of
    `text::encoding`, which M1.3's note named. `text` is outside `xtask`'s
    matrix row (`core`, `codec`), and later targets are in `font`,
    `markdown`, `regex`, `term`, `rpc`, `vcs` and `toolchain`.
  - The Claude Code hook builds `xtask` before every manifest check
    (ADR-0017), so whatever `xtask` links compiles first.
  - Counting allocations needs a `GlobalAlloc`, which is `unsafe`, and
    `unsafe` lives only in `sys` and `platform`. Neither has code yet.
  - Nadir's fuzzer, in its `xtask`, catches panics and hangs, has no
    allocation cap, and reaches only `core` and `codec`, where all of
    Nadir's parsers are.
  - On 2026-11-07 the user chose: targets in each crate's tests
    (recommended); `Limits` plus the peak memory (recommended); and
    `cargo test` as `fuzz-smoke`'s only child (recommended).
  - M1.6's review then found two things. Reading `/proc/self/status`
    after every input, as first decided, cut throughput 2.7 to 7 times
    (`json` from 332,000 to 122,000 inputs a second, `toml` from 1,290,000
    to 173,000). And `VmHWM` counts only memory that was written:
    `Vec::with_capacity(1 GiB)`, `vec![0; 256 MiB]` and a 16 GiB
    reservation from a claimed length all went unseen, and Linux's
    overcommit let them succeed, though that is the bug
    `.claude/rules/parsers.md` means by "check before allocating". On
    2026-11-07 the user chose to read `VmHWM` on a time budget
    (recommended) and to check `VmPeak` as well (recommended), and this
    ADR was amended before its first commit to record both.
- **Decision:**
  - **Targets.** Each crate with a parser has a dev-only integration test,
    `tests/fuzz.rs`, with one test per target, named after it. The engine
    (mutations, catching panics, a watchdog for hangs, the memory check,
    saving crashes) is `tidepool_core::testing::fuzz`, beside the property
    harness, which every crate may use. No matrix row changes.
  - **Every `cargo test` replays.** A target's test runs its seeds
    (`fuzz/corpus/<target>/`, and data already in the repository that it
    names, read in place) and its saved crashes (`fuzz/crashes/<target>/`)
    unchanged, so a saved crash is a regression test. It mutates only when
    `fuzz-smoke` asks it to, through environment variables.
  - **`fuzz-smoke`'s only child is `cargo test`:** for each target,
    `cargo test` of that crate's `fuzz` test, filtered to the target, in an
    optimized profile with overflow checks and debug assertions on. The
    parsers run in that test binary. This extends ADR-0017's list of
    children by one cargo command, with the same rules: an argv vector, the
    root as its directory, standard input closed, `CARGO_NET_OFFLINE=true`.
    Nothing but cargo runs.
  - **Over-allocation.** Each parser runs with small `Limits`
    (`text::encoding`'s decoder takes none). On Linux, the engine reads
    `/proc/self/status` for two checks:
    - **Written memory** (`VmHWM`, the peak resident set): a rise past the
      target's cap is a finding. The file is read once enough of the
      target's time has passed since the last read for the peak to have
      crossed the cap at 1 MiB a microsecond, about 300 times the rate
      measured. Under that bound the input reported is still the one that
      took the peak past the cap, at a fraction of the cost of reading
      after every input.
    - **Reserved memory** (`VmPeak`, the peak address space, which counts
      memory reserved and never written), from the same read: a peak more
      than 256 MiB above the address space in use (`VmSize`) once the
      target's thread has made its first allocation, before any input, is
      a finding. (A baseline after the first input would hide a saved
      crash that runs first.) Thread arenas and stacks move it by tens of
      MiB, so it is checked only when `TIDEPOOL_FUZZ_SECS` is set, even to
      0: in the runs `fuzz-smoke` starts, and in the reproduce command of
      a saved reserved-memory crash, each one target to a process. Address space has no rate bound, so a run that reads
      on the budget names the inputs since the last read; `fuzz-smoke`
      then prints a replay, which reads after every input, and names and
      saves the one.

    Elsewhere both checks are skipped, and say so; CI's fuzz step runs on
    Linux. A run whose process dies (an allocation too big to reserve, a
    stack overflow) is reported with its seed. Since the inputs follow
    from the seed alone, a replay that saves each input before running it
    leaves the culprit on disk.
- **Consequences:**
  - A new parser adds a test to its own crate's `tests/fuzz.rs`, a seed
    directory, and a row in `fuzz-smoke`'s table. `.claude/rules/parsers.md`
    says so.
  - `xtask` stays at `core` and `codec`, and the hook stays fast.
  - Saved crashes cost nothing extra to keep as regression tests.
  - The memory checks are coarse: they see the whole process, they run
    only on Linux, the written-memory bound is an assumption measured on
    one machine, and an allocation that kills the process is found only by
    replaying it. A plain `cargo test` does not check reserved memory, so
    a saved reserved-memory crash is a regression test only in runs with
    `TIDEPOOL_FUZZ_SECS` set: `fuzz-smoke`'s, and its own reproduce
    command.
  - `fuzz-smoke` builds each parser crate's tests again in its own profile.
- **Alternatives considered:**
  - A dev-only fuzz member that may use any crate, run by `cargo run`: one
    place for every target, and room for an allocation counter from
    `platform`, at the cost of a new crate and its matrix row.
  - Widening `xtask`'s row to every crate with a parser: the hook would
    compile them all before each check.
  - A counting allocator in `platform`: precise, but only a binary that may
    use `platform` can install it, and it would be `platform`'s first
    `unsafe` code, ahead of M2.1.
  - `Limits` alone: the quality spec's "over-allocates" would go unchecked
    by `fuzz-smoke`.
- **Revisit when:** a parser's blow-up passes the coarse check and is found
  otherwise; or `platform` has a counting allocator for other reasons.

## ADR-0028 — Crate READMEs take Nadir's shape, keeping Tidepool's Rules and Checks, with examples that compile as doc tests; every member keeps copies of `LICENSE` and `NOTICE`; `cargo xtask crates` checks both

- **Status:** Accepted; its "not published" status line is updated by ADR-0076
- **Date:** 2026-11-08
- **Context:**
  - On 2026-11-08 the user asked for the crate READMEs and their licensing
    to follow Nadir (<https://github.com/jabbott-iii/Nadir>). Of the
    options put to them, they chose Nadir's README shape with Tidepool's
    `## Rules` and `## Checks` kept, and copies of `LICENSE` and `NOTICE`
    in every crate.
  - Nadir's crate READMEs are its crates.io pages (its ADR-0039): what the
    crate is and how it fits, its status, its usage with examples that are
    doc tests (a `#[cfg(doctest)]` item whose doc is the README), its
    features where it has some, links to its documentation, and "Apache
    License 2.0: see LICENSE and NOTICE". Each crate keeps byte-identical
    copies of the root's `LICENSE` and `NOTICE` (its ADR-0037), and its
    `cargo xtask crates` fails a missing or differing copy.
  - ADR-0023, accepted the same day in M0.6's review, gave the READMEs
    another shape (Status, Design, Rules, Checks, License) and chose
    against Nadir's, because Tidepool's crates are not published. M0.9 made
    every member `publish = false`, and its `crates` check requires
    `## Status` and `## Design`.
  - Nothing of Tidepool is published, so a crates.io dependency line or a
    docs.rs link would name pages that do not exist. Three libraries have
    APIs to show (`tidepool-core`, `tidepool-codec`, `tidepool-text`), and
    `xtask` has commands; `tidepool` builds a binary that does nothing.
- **Decision:**
  - **Every member's `README.md` has, in this order:**
    - `# <package name>`; what the crate is; how it fits in Tidepool, with
      a link to the repository; and its layer and the workspace crates it
      may use, as the dependency matrix gives them;
    - `## Status`: "Version 0.1, not published", then what is built, with
      the tasks that built it, and what is not yet, with the tasks that
      will build it (as ADR-0023 had it);
    - `## Usage`: for a library with a built API, the path dependency a
      workspace crate writes (only where its matrix row allows it), then
      examples that compile as doc tests; for a binary, its commands; for
      a crate with nothing to use yet, the task that brings its first API;
    - `## Features`, only when the crate has Cargo features (none has
      today);
    - `## Documentation`: its spec, the ADRs that shape it, and
      `cargo doc -p <package> --open` for its API reference. It takes the
      place of ADR-0023's `## Design`;
    - `## Rules` and `## Checks`, as ADR-0023 had them;
    - `## License`: "Apache License 2.0: see [LICENSE](LICENSE) and
      [NOTICE](NOTICE).", then any third-party material the crate holds
      and where its notice is.
  - **Examples are doc tests.** Each library member's `src/lib.rs` has
    Nadir's `#[cfg(doctest)] #[doc = include_str!("../README.md")] struct
    ReadmeDoctests;`, so `cargo test` compiles and runs the README's Rust
    blocks. A binary's README holds no Rust block, which nothing would test.
  - **Every member keeps copies of the root's `LICENSE` and `NOTICE`** in
    its folder, byte for byte.
  - **`cargo xtask crates`** keeps ADR-0023's manifest, first-line and
    task-ID rules. It fails a README without a `## Status`, `## Usage`,
    `## Documentation`, `## Rules`, `## Checks` or `## License` line, with
    one of them twice, or with them out of this order (a `## Features` may
    stand between Usage and Documentation); and a member whose `LICENSE` or
    `NOTICE` is missing, a link, not a regular file, or not the same bytes
    as the root's.
  - This supersedes ADR-0023's README shape and its `## Status` and
    `## Design` rule. The rest of ADR-0023 stands.
- **Consequences:**
  - Good: a crate's README shows how to use what it has built, and an
    example that stops compiling fails `cargo test`. Each crate's folder
    carries its license, as Nadir's do, and still does if a crate is ever
    packaged or published.
  - Bad: 52 more files; a change to `LICENSE` or `NOTICE` is 27 changes,
    which `crates` finds but does not make. The READMEs partly repeat the
    crate docs, and 22 of them have a `## Usage` that only says what comes.
- **Alternatives considered:**
  - Nadir's shape exactly, without Rules and Checks: the user kept them;
    they say which `.claude/rules/` apply and what to run.
  - ADR-0023's shape, with only the license copies added: not the style
    the user asked for.
  - Links to the root's `LICENSE` and `NOTICE` instead of copies: nothing
    to keep in step, but not Nadir's style, and a packaged crate would
    carry neither.
- **Revisit when:** a crate is published (it then gets Nadir's crates.io
  lines: a registry dependency and a docs.rs link), or the license changes.

## ADR-0029 — `diagrams/` holds the C4, UML, data-flow and state diagrams, in Mermaid; what the code has is drawn solid, what the roadmap plans dashed, with its task

- **Status:** Accepted
- **Date:** 2026-11-08
- **Context:**
  - On 2026-11-08 the user asked for a `diagrams/` folder at the root with
    C4 diagrams (the container and component levels), UML class, component
    and sequence diagrams, and data-flow and state diagrams, in Nadir's
    style. Nadir's `diagrams/` is Markdown with Mermaid blocks, which
    GitHub draws; each file names the commit it is drawn from, and what is
    planned is dashed and labelled.
  - 22 of the 26 members are empty, and most of Tidepool is the design in
    `docs/`. Asked what to draw, the user chose what is built and what is
    planned, the planned parts marked with their task.
  - Tidepool takes no third-party code (ADR-0001), and no tool to render
    diagrams is a managed tool.
- **Decision:**
  - **`diagrams/`** at the root holds `README.md` (what each file shows,
    how to read and keep them), `c4-architecture.md` (containers and
    components), `class-diagrams.md`, `component-diagrams.md`,
    `sequence-diagrams.md` and `data-flow-and-state.md`. Each names the
    roadmap task it was drawn as of, whose ID never changes (ADR-0024),
    and lists its sources.
  - **Mermaid in Markdown only**, no generated images. The C4 views are
    Mermaid flowcharts in C4's colours, as Nadir draws them, since
    Mermaid's own C4 diagrams are experimental.
  - **Built is solid; planned is dashed** and labelled with the roadmap
    task that builds it. A class diagram shows only types the code has,
    under their real names; planned types appear in the other diagrams,
    under the names their specs give.
  - **The code wins.** When a diagram and the code disagree, the code is
    right. A change to what a diagram draws (a crate's dependencies, a
    type drawn, a flow) updates the diagram in the same change, and a task
    that builds what a diagram draws as planned makes it solid.
- **Consequences:**
  - Good: one place to see how the parts fit, before most of them exist.
  - Bad: drawings of planned work go stale as specs change, and no check
    reads them; Mermaid has no true UML component notation, so component
    diagrams are flowcharts with ports drawn as nodes.
- **Alternatives considered:**
  - Images rendered by a tool (mermaid-cli, PlantUML): an outside program,
    and pictures that cannot be reviewed as text.
  - Only what is built: accurate, but most views would be empty.
  - Mermaid's `C4Container` and `C4Component` diagrams: experimental, and
    GitHub draws their layout poorly.
- **Revisit when:** a check can compare a diagram with the code (the crate
  graph with the dependency matrix, say), or GitHub stops drawing Mermaid.

## ADR-0030 — The demo page at jabbott.dev/Tidepool/ shows the commit's gate and two library examples; a features file covers the roadmap; `pages.yml` publishes it after CI passes on `main`

- **Status:** Accepted; ADR-0080 makes the page a site of a home page and four sections, with a header and footer of its own, replaces `site/index.html` with `site/layout.html` and a body for each page in `site/pages/`, and replaces its two hand-drawn diagrams with every diagram of `diagrams/`, drawn by `xtask`; the gate, the examples, the commit's facts, the features file and `pages.yml` stay as this record has them
- **Date:** 2026-11-08
- **Context:**
  - On 2026-11-08 the user asked for a deployed demo page in the style of
    <https://jabbott.dev/Nadir/>, which Nadir's ADR-0029 builds from the
    Nadir repository, with <https://jabbott.dev/> as the primary site and
    the source of its style, and for it to update by itself on push.
  - <https://jabbott.dev/Tidepool/> already serves the root `README.md`,
    rendered by GitHub Pages' Jekyll build: `gh api
    repos/jabbott-iii/Tidepool/pages` gave `build_type` `legacy` and the
    source `main`, `/`, on 2026-11-08. jabbott.dev's Deployments menu finds
    Pages sites from GitHub by itself, so it links that address already.
  - Tidepool is headless. Nothing draws before M2.6 (the GUI's first
    frame) or M7.1 (the TUI), so there is nothing to record as Nadir
    records its sandbox. What runs today is the gate (`cargo xtask ci`) and
    the libraries: JSON, JSONC and TOML 1.1 in `tidepool-codec`; the rope,
    positions, graphemes, selections, change sets, undo tree, encodings and
    atomic save in `tidepool-text`.
  - ADR-0017 lets `xtask` start only `cargo`, and lists its children
    (ADR-0027 added `fuzz-smoke`'s). Rule 2 leaves every other program,
    `git` among them, to `tidepool-toolchain`, which `xtask`'s matrix row
    (`core`, `codec`) does not allow. `xtask` makes no network calls
    (`docs/04-quality.md`).
  - ADR-0021 puts the license header on Rust, shell and workflow files: a
    new kind of source file joins the check when the first one appears.
  - ADR-0022's table has rows for `ci.yml` and `codeql.yml` only, and only
    CodeQL's analysis job may write. A Pages deployment from a workflow
    needs GitHub's `actions/upload-pages-artifact` and
    `actions/deploy-pages`, and a deploy job with at least `pages: write`
    and `id-token: write` (GitHub's docs, "Using custom workflows with
    GitHub Pages", read on 2026-11-08).
  - Nadir's ADR-0029 and its code are the model: `xtask/src/site.rs`,
    `site/page.rs` and `features.rs`, `docs/features.jsonc`, `site/` and
    `.github/workflows/pages.yml`. It is the owner's code, which Tidepool
    ports with a note (`docs/02-dependency-policy.md`).
  - The user made the four choices below on 2026-11-08, each the
    recommended option, in the session that asked for the page: the demo
    panel, the features, publishing, and the commit's facts. They reached
    this record through that session's design brief, so it stayed
    `Proposed` until the user accepted it as written, on 2026-11-08.
- **Decision:**
  - **The commit's real output, not a recording or a web build.** The
    page's main panel has three tabs, each made on the commit it names:
    - **The gate:** the steps of `cargo xtask ci` as `site` ran them, each
      with its verdict and time, and the tests passed, failed and ignored,
      summed from libtest's `test result:` lines, with the `SKIPPED:` count
      beside them and never among the passes (`AGENTS.md` rule 9). The page
      says where it ran: on the Pages job's Linux runner, after CI passed
      on Linux, macOS and Windows.
    - **`tidepool-codec`:** what its example `formats`
      (`crates/codec/examples/formats.rs`) prints.
    - **`tidepool-text`:** what its example `editing`
      (`crates/text/examples/editing.rs`) prints.

    Each example runs on fixed inputs written in its source, and prints
    only what follows from them: nothing of the clock, the machine or the
    environment, such as an absolute path. So their tabs say the same
    wherever the page is built.
  - **`cargo xtask site [--out DIR]`** builds the page into `target/site`,
    or into `DIR`, which must be new, empty, or marked by an earlier run
    with the file `.tidepool-site`. A run removes only what an earlier one
    wrote (Nadir's `MARK` and `WRITTEN`). It:
    1. checks `docs/features.jsonc` as `cargo xtask features` does;
    2. runs the gate in-process, the same steps `cargo xtask ci` runs,
       recording each step's verdict and time and the counts above;
    3. runs each example with `cargo run --quiet -p <package> --example
       <name>`, reading its standard output, and fails on an exit status
       other than 0 or output that is not UTF-8;
    4. fills `site/index.html` and `site/llms.txt`, whose placeholders are
       names in double braces that the comment at the top of
       `site/index.html` defines, and copies `site/tidepool.css` and
       `site/tidepool.js` beside them.

    It fails, writing nothing, when the output directory or one of the
    variables below is not valid, or the features, a gate step or an
    example fail. It starts no program but `cargo`, makes no network
    calls, and reads and writes only the workspace and its output
    directory. What it fills into the page is escaped for HTML, and what it
    fills into `llms.txt` has its control characters escaped as `xtask`
    escapes its messages.
  - **The commit's facts** (`xtask` still starts only `cargo`):
    `pages.yml` reads the commit's hash, date and subject with `git log -1`
    and passes them to `cargo xtask site` in three variables:
    `TIDEPOOL_SITE_COMMIT` (40 lowercase hex digits),
    `TIDEPOOL_SITE_DATE` (the committer date, `YYYY-MM-DD`) and
    `TIDEPOOL_SITE_SUBJECT` (one line, at most 200 characters once
    trimmed, with no control characters, line or paragraph separators or
    bidirectional controls).
    - All three or none. `site` checks each, and fails naming the variable
      that is wrong, never echoing its value unescaped.
    - With none, a local build, `site` reads HEAD's hash from `.git`
      itself: `HEAD`, then the loose ref or `packed-refs`. It never runs
      `git`. The page then shows no date or subject, and says it is a
      local build.
    - Where HEAD cannot be read that way, as in a linked worktree, whose
      `.git` is a file, the page says the commit is unknown and `site`
      prints why, rather than failing, since a local build is never
      published.
  - **`docs/features.jsonc`** lists the features in Nadir's format,
    `{"features": [{"name", "area", "summary", "tasks", "ticked"}]}`, with
    the comment that explains it at the top. Its areas are Quality, Core,
    Text, Formats, Platform, Rendering, UI, Editor, Languages, Toolchains,
    Terminal, Git, AI, Mobile and Release. The page marks each feature
    shipped, in progress or planned from the roadmap's ticks.
    - Each feature lists, as `ticked`, the tasks that were ticked when its
      summary was written.
    - **`cargo xtask features`**, a step of `ci` right after `crates`, is
      Nadir's check ported. It fails when a ticked task belongs to no
      feature, a feature names a task the roadmap lacks, or a feature's
      `ticked` is not what the roadmap ticks: ticking a task means bringing
      its feature's summary up to date.
    - It reads the roadmap's tasks with `crates`' reader
      (`xtask/src/crates.rs`), not a second one.
  - **The page's files** are `site/index.html` (the template),
    `site/tidepool.css`, `site/tidepool.js`, and `site/llms.txt`, a
    template of the same in plain text for language models, served as it
    is and so without a header. The page loads jabbott.dev's live
    stylesheet (`https://jabbott.dev/assets/css/style.css`) and script
    (`https://jabbott.dev/assets/js/site.js`) and Google Fonts, as Nadir's
    does, and its header and footer repeat that site's. `tidepool.css` adds
    the page's own components with that site's tokens. ADR-0004's bundled
    fonts are the IDE's; the page is a page of jabbott.dev, in its fonts.
  - **`.github/workflows/pages.yml`** has Nadir's three jobs, under
    Tidepool's CI rules:
    - It runs after CI succeeds on a push to `jabbott-iii/Tidepool`'s
      `main` (`workflow_run`), or by hand from `main`, and publishes only
      `main`'s newest commit.
    - A gate job, which waits in no queue, skips a commit `main` has moved
      past. A run by hand publishes only a commit whose push to `main` CI
      passed; its gate has `actions: read` to find that run.
    - The build and the deploy each wait in a queue of their own, so a run
      that will not publish never displaces one that will. They run only
      in the attempt whose gate let them through, and each attempt uploads
      an artifact of its own, as in Nadir's.
    - The build job, on `ubuntu-latest` with `contents: read`, checks
      `main` again, checks out the commit with `persist-credentials:
      false`, and runs `cargo xtask site` with `CARGO_NET_OFFLINE: "true"`
      and the three variables set inline for that command only, never
      through `$GITHUB_ENV`. It uploads `target/site`.
    - Every `run:` step that reads the checkout or runs its code pauses
      workflow commands with a fresh token (M0.11).
    - Only the deploy job writes, to `pages` and `id-token`. It checks
      nothing out and runs none of the repository's code.
    - Top-level permissions are `{}`. Each action is pinned by its commit
      SHA, with its tag in a comment.
    - It replaces the README that Jekyll serves at `/Tidepool/`. The user
      switches Settings → Pages → Source to "GitHub Actions".
  - **Trust boundaries.**
    - Whatever the page shows, it shows to everyone. The gate's tab gives
      verdicts, times and counts, never a line that cargo or a test
      printed, so no path, name or value printed during the gate is
      published; the examples print only what their fixed inputs give.
      The subject is the one text from outside the code that reaches the
      page: checked, then escaped like everything filled in.
    - The build runs `main`'s code, which CI has just run, with a token
      that can only read the repository and is not left in `.git/config`.
      The cache it restores is `main`'s: a run on the default branch
      restores no pull request's cache (GitHub's docs, "Dependency
      caching", read on 2026-11-08). No run from a fork or a pull request
      reaches the build, since the gate takes only a successful CI run of a
      push to this repository's `main`.
    - The deploy job's write tokens never meet the repository's code.
    - Visitors' browsers fetch jabbott.dev's stylesheet and script and
      Google's fonts, with no integrity hashes, since the page follows the
      live files.
  - **This extends three ADRs:**
    - ADR-0017: `site`'s children are the gate's (`cargo metadata`, `cargo
      locate-project`, and the fmt, clippy and test steps), and `cargo run
      --quiet -p tidepool-codec --example formats` and `cargo run --quiet
      -p tidepool-text --example editing`. Each is an argv vector, run in
      the root, offline, with standard input closed. Nothing but cargo
      runs.
    - ADR-0021: `headers` also checks `.html` files (an HTML comment, after
      a `<!doctype html>` line if there is one), `.css` files (a `/* … */`
      comment) and `.js` files (`//` lines), as Nadir's check does.
      `site/llms.txt` and `docs/features.jsonc` are data, with no header.
    - ADR-0022: `pages.yml` gets a row in `WORKFLOWS`: it may use
      `actions/checkout`, `actions/cache`, `actions/upload-pages-artifact`
      and `actions/deploy-pages`, and its deploy job may write `pages` and
      `id-token`.
  - Roadmap M0.14 is the task.
- **Consequences:**
  - Good:
    - The page shows what the commit does, made on that commit: the gate's
      verdicts and counts, and the libraries' own output. Only the
      features' summaries are written by hand, and the check keeps them in
      step with the ticks.
    - Every ticked task describes what it ships, for the page and for
      anyone reading `docs/features.jsonc`.
    - No crate is added, `xtask` still starts only `cargo`, and nothing in
      the libraries is there for the web.
    - The address stays the same, so jabbott.dev's Deployments menu keeps
      linking it.
  - Bad:
    - A publishing job holds write tokens, through two more actions.
    - The build job runs the whole gate again, after CI has, so a push to
      `main` costs a second Linux run of it before the page changes.
    - An example that fails when run, rather than when built, fails only
      the Pages build: `cargo test` builds the examples but does not run
      them.
    - The page depends on jabbott.dev's markup and class names, and on
      Google Fonts when it is viewed.
    - `/Tidepool/` no longer shows the README; GitHub's repository page
      still does.
    - When the newest commit fails CI, the page waits for the next one
      that passes.
    - A page built locally names its commit but not its date or subject.
    - `docs/features.jsonc` is one more place that holds status, which
      `features` checks against the ticks but not against the code.
- **Alternatives considered:**
  - A WASM build that runs in the browser: it needs a web platform layer,
    a canvas and the browser's event loop, and there is nothing to draw
    yet.
  - Recording the TUI or the GUI, as Nadir records its sandbox: neither
    exists before M7.1 and M2.6.
  - Only the gate's run: it shows the checks, not what the libraries do.
  - No demo panel, only the features: the page would show nothing the
    commit did.
  - Features made from the roadmap's milestones or task titles: they read
    as a plan, not as what is built.
  - Letting `xtask` run `git` for the commit's facts: rejected. Rule 2
    stays as ADR-0017 left it; `git` is a managed tool, and `toolchain`
    is outside `xtask`'s matrix row.
  - Publishing on every push: a push that fails CI, or to another branch,
    would replace the page, and the page could go back to an older commit.
  - Pushing the page to a `gh-pages` branch with `contents: write`: that
    token could write any branch, where the Pages deployment's can write
    only Pages.
  - A copy of jabbott.dev's stylesheet in the repository: it would not
    follow that site's changes.
  - Keeping the README at `/Tidepool/` and the demo at a subpath: Pages
    serves one source a repository, so the workflow would have to render
    the Markdown too.
  - Downloading CI's results as an artifact instead of running the gate
    again in the Pages job: one more action, and a page built from another
    run's files, which a later job then trusts; the second run costs only
    time.
- **Revisit when:** the TUI (M7.1) or the GUI (M2.6) can be recorded; a
  WASM or web build becomes a goal; jabbott.dev changes its markup or
  class names; the Pages job takes more than 15 minutes; or DEFLATE in
  `codec` (M10.7) lets `xtask` read the commit's objects itself.

## ADR-0031 — `codec::toml`'s document writer writes TOML 1.0 syntax for the text it creates, and keeps the text it does not change byte for byte

- **Status:** Accepted
- **Date:** 2026-11-08
- **Context:**
  - M1.5 builds the comment- and order-preserving document model that
    ADR-0013 calls for, on M1.7's parser, which reads TOML 1.1 (ADR-0026).
    Settings are its first user: M4.7 writes them back through it, and
    saving them keeps unknown keys and comments.
  - ADR-0026's Consequences left M1.5 one question: whether the writer
    may write TOML 1.1 syntax, which a reader that knows only TOML 1.0
    rejects. TOML 1.1 adds four such forms: line breaks, comments and a
    trailing comma in an inline table; the `\xHH` and `\e` escapes; and
    times without seconds. Each value they spell has a 1.0 spelling too:
    an inline table on one line, `é` and `\u001B`, and `:00` for the
    seconds.
  - The parser does not record which syntax a value was written in
    (`docs/subsystems/text-and-formats.md` → `toml`: not whether seconds
    were written, for one).
  - On 2026-11-08 the user chose "1.0 for new text" (the recommended
    option) over "1.1 where shorter" and "follow the document".
- **Decision:**
  - The document model reads what the parser reads: all of TOML 1.1.
  - An unchanged document writes back byte for byte. An edit rewrites only
    the bytes of the value it changes or the entry or table it adds;
    comments, blank lines, order, quoting, layout and line endings
    elsewhere stay as they were.
  - Every piece of text the writer creates is TOML 1.0:
    - a string escapes a control character with one of 1.0's short
      escapes (`\b`, `\t`, `\n`, `\f`, `\r`) or `\uXXXX`, never `\e` or
      `\xHH`;
    - a time, local date-time or offset date-time is written with its
      seconds;
    - an inline table is written on one line, with no comment, line
      break or trailing comma.
  - So a document that is TOML 1.0 stays TOML 1.0 after any edit, and 1.1
    syntax is in a file only where a person wrote it. An edit inside text
    that already uses 1.1 syntax, such as an inline table laid over
    several lines, keeps that text's layout: it adds no 1.1 syntax to a
    1.0 document, and it does not take any out of a 1.1 one.
  - The tests check each of the four forms in what the writer creates,
    and that every valid case of toml-test's 1.1 list (ADR-0026) writes
    back byte for byte when nothing is changed.
- **Consequences:**
  - A settings file Tidepool edits stays readable by tools that know only
    TOML 1.0, and what a person wrote is never reformatted.
  - A few values take more text: `\u001B` (6 bytes) for `\e` (2), and
    `07:30:00` for `07:30`. A time the writer rewrites gains `:00` even
    where a person left the seconds out, since the parser does not record
    that; only a value an edit changes is rewritten.
  - An inline table too long for one line is the caller's to write as a
    table under a header instead.
- **Alternatives considered:**
  - 1.1 where shorter (`\e`, `\xHH`, no zero seconds, inline tables over
    several lines): a file could stop parsing in a 1.0 tool after an edit
    whose syntax the person never saw.
  - Follow the document, writing 1.1 only into a file that already uses
    it: needs a detector of 1.1 syntax, which the parser does not record,
    and tests of its own, for a few bytes.
  - A strict 1.0 writer that also rewrites a person's 1.1 syntax into 1.0:
    breaks the byte-for-byte promise for text the edit did not touch.
- **Revisit when:** a TOML release after 1.1 (ADR-0026's trigger), or a
  report that a TOML file Tidepool wrote back was rejected by a TOML tool.

## ADR-0032 — `core::path` shows a path's bytes that are not UTF-8 as `\xNN` and escapes control characters; rule 5 allows `cfg(unix)` and `cfg(windows)` in `core::path`'s tests

- **Status:** Accepted; ADR-0033 adds the bidirectional controls and the line and paragraph separators to what the display escapes
- **Date:** 2026-11-08
- **Context:**
  - M1.8 builds `core::path`: UTF-8 path helpers, canonicalization and
    the display of paths that are not UTF-8 (`docs/subsystems/core.md`).
    Its acceptance line asks that "a path that is not UTF-8 displays
    without hiding which bytes it holds (tested on Unix with bytes built
    in the test)".
  - `docs/03-platforms.md`'s cross-platform invariants said such paths
    "are displayed lossily and opened by their original bytes". A lossy
    display, U+FFFD for each bad sequence as `to_string_lossy` gives,
    hides the bytes, so two different files can look the same.
  - A path's bytes are reachable without platform `cfg`: `std`'s
    `OsStr::as_encoded_bytes` gives them on every OS. On Unix they are the
    name's raw bytes; on Windows they are WTF-8, where an unpaired UTF-16
    surrogate is three bytes that are not UTF-8.
  - Building a path that is not UTF-8 needs either `unsafe`
    (`OsStr::from_encoded_bytes_unchecked`), which `core` denies, or
    `std::os::unix::ffi::OsStrExt` or `std::os::windows::ffi::OsStringExt`
    behind a platform `cfg`, which `AGENTS.md` rule 5 does not allow in
    `core`. ADR-0025's exception covers only `tidepool-text`.
  - A file name may hold control characters (a newline, ESC), which can
    forge a log line or drive a terminal; `core::log` already escapes
    them in its records.
  - On 2026-11-08 the user chose both recommended options: `cfg(unix)`
    and `cfg(windows)` in `core::path`'s tests, and `\xNN` for each byte
    that is not UTF-8.
- **Decision:**
  - **The display shows every byte.** `core::path`'s display of a path
    writes its valid UTF-8 as it is and each byte that is not part of
    valid UTF-8 as `\xNN` (two uppercase hex digits), as Python's
    `backslashreplace` does: `/home/me/caf\xE9.txt`. Control characters
    (U+0000 to U+001F, U+007F, and U+0080 to U+009F) are escaped as well,
    so a file name cannot drive a terminal or start a new line. A UTF-8
    path with no control characters displays unchanged. On Windows an
    unpaired surrogate shows as the three WTF-8 bytes `std` holds for it
    (`\xED\xA0\x80` for U+D800), the same on every OS.
  - **Paths are opened by what they are.** The display is for people and
    logs only; a path is opened, compared and passed to a child process by
    its `Path` or `OsStr`, never by its display.
  - **Rule 5 gains one exception.** `#[cfg(unix)]` and `#[cfg(windows)]`
    may appear in `core::path`'s tests, to build paths that are not UTF-8
    (`OsStrExt::from_bytes` on Unix, `OsStringExt::from_wide` with an
    unpaired surrogate on Windows), and nowhere else in `core`.
    `core::path`'s library code has no platform `cfg`.
  - `docs/03-platforms.md`'s invariant now reads that such paths are
    displayed with their bytes shown and opened by their original bytes.
- **Consequences:**
  - Two files whose names differ only in bytes that are not UTF-8 display
    differently, and a log line names the file a person can find.
  - A UTF-8 name holding a literal `\x` followed by two hex digits
    displays the same as a name holding that byte: the display is for
    reading, not for parsing back.
  - Each OS's CI tests its own kind of bad name.
  - `AGENTS.md` rule 5 and `CONTRIBUTING.md` name the new exception.
- **Alternatives considered:**
  - A lossy display with the bytes in hex after it: longer, and the first
    part still hides the bytes.
  - A Rust `Debug` string (`"caf\xE9.txt"` with quotes and `\\`): escapes
    every Windows separator.
  - Only `cfg(unix)` in the tests: Windows' unpaired surrogates would be
    covered by reasoning alone.
  - No `cfg` at all, testing the escaping on byte strings only: no test
    would build a path that is not UTF-8, which the acceptance line asks
    for.
- **Revisit when:** `std` gives a safe, portable way to build an `OsStr`
  from bytes that are not UTF-8, so the tests need no `cfg`; or a caller
  needs to parse a displayed path back.

## ADR-0033 — `core::path::canonicalize` drops Windows' `\\?\` where Win32 reads the plain form back; `resolve` and `under` are part of M1.8; the display also escapes bidirectional controls and line separators

- **Status:** Accepted; its consequence that paths below a name needing the verbatim form stay verbatim is wrong, as M1.8's review found: a name below one is plain wherever the whole plain path reads back unchanged, so forms can alternate down a tree, and an ancestor must be canonicalized itself, never taken with `Path::parent()`. The decision is unchanged; extended by ADR-0051, which has `canonicalize` refuse a final separator or `/.` after a file, which macOS's `realpath(3)` accepts, so that `resolve(p) == canonicalize(p)` holds there
- **Date:** 2026-11-08
- **Context:**
  - M1.8's design (`docs/subsystems/core.md` → "Public API names",
    `path`) was merged from three independent ones. Three of its choices
    go beyond ADR-0032, and two of them shape keys that later tasks keep:
    M4.7's trust store and M4.3's buffers key on canonical paths.
  - On Windows `std::fs::canonicalize` returns a verbatim path, from
    `GetFinalPathNameByHandleW`: `\\?\C:\Users\me\x.rs`, or
    `\\?\UNC\server\share\…` for a share. Before std passes a directory to
    a child as its current directory, it drops the prefix only when
    `GetFullPathNameW` reads the plain form back unchanged
    (`is_absolute_exact` in std's `process_windows.rs`). That test keeps a
    name that only the verbatim form can reach, such as `nul` (which Win32
    maps to `\\.\NUL`) or one with a trailing dot or space. Without a
    platform `cfg` it is `std::path::absolute(&plain) == plain`.
  - A length rule (plain below 260 UTF-16 units) would give a root and
    the deep files under it different forms.
  - M4.3 opens buffers for files that do not exist yet, and M4.7 checks
    whether a path is inside a trusted root and matches ignore rules.
    `Path::starts_with` is lexical (`/w/../etc` starts with `/w`), and a
    plain and a verbatim path to one volume compare unequal.
  - ADR-0032 escapes control characters (Unicode's Cc). A file name can
    also hold bidirectional controls: U+202E makes `txt.exe` look like
    `exe.txt`. It can hold U+2028 or U+2029 as well, which some views draw
    as line breaks. `xtask` already escapes both kinds in its messages
    (`is_escaped` in `xtask/src/walk.rs`).
  - On 2026-11-08 the user chose the recommended option of three
    questions: "Plain where Win32 agrees", "Add resolve and under", and
    "Escape them too".
- **Decision:**
  - **`canonicalize(path)`** is `fs::canonicalize`. When the result starts
    with `\\?\C:\` or `\\?\UNC\server\share\`, the prefix is dropped
    (giving `C:\…` or `\\server\share\…`) exactly when
    `std::path::absolute` returns the plain form unchanged. Otherwise the
    verbatim form stays. There is no length rule. The library tells the
    forms apart by `Component::Prefix`, which only Windows' path parsing
    yields, so it has no platform `cfg`. On Unix the result is
    `realpath(3)`'s, unchanged.
  - **`resolve(path)`** is `canonicalize` for a path whose end need not
    exist yet:
    - the longest part that exists is canonicalized;
    - a link that leads nowhere is followed, as `text::file::save` follows
      it, through at most 40 links (ADR-0025's limit);
    - a `..` after a name that does not exist cancels that name, one per
      pass, since what follows may exist.

    `resolve(p)` equals `canonicalize(p)` when `p` exists, and once the
    missing names of `p` are made.
  - **`under(path, root)`** returns the part of `path` inside `root`,
    comparing component by component. It does no I/O and folds no case.
    It is `None` when either path is relative or holds `.` or `..`, and a
    plain and a verbatim prefix of one volume count as equal. Both sides
    must come from `canonicalize` or `resolve`.
  - **The display's escaped set is `xtask`'s:**
    - ADR-0032's control characters, plus U+061C, U+200E, U+200F,
      U+202A to U+202E, U+2066 to U+2069, U+2028 and U+2029;
    - each is written as `core::log` writes an escape, `\u{1b}`, tab and
      newline included, so a display is always one line;
    - C1 controls are `\u{80}` to `\u{9f}`, so `\x` always means a byte
      that is not UTF-8;
    - a backslash and quotes are never escaped.

    A UTF-8 name with none of these characters still shows unchanged.
  - **Tests branch at runtime, not on `cfg`.** A test of Windows' prefixes
    asks whether std parses `C:\` as a prefix. A test that needs a
    symbolic link prints `SKIPPED: <reason>` where one cannot be made or
    followed. ADR-0032's `cfg(unix)` and `cfg(windows)` stay in
    `core::path`'s unit tests.
- **Consequences:**
  - A path's form does not depend on its depth, and the common case reads
    as people write paths: `C:\Users\me\x.rs`.
  - Below a name that needs the verbatim form, paths stay verbatim. A tree
    can mix forms, which `under` handles and `==` and `starts_with` do
    not; the rustdoc says so.
  - One file can still have two canonical paths: through hard links, bind
    mounts, a case-folding directory, or a missing tail typed in another
    case. M4.3 needs file identity through `platform` to merge such
    buffers. For trust this fails closed.
  - `resolve` and `under` are checks, not a sandbox: a link changed after
    them escapes them. On Windows, canonicalizing through a link to
    `\\host\share` makes Windows authenticate to that host, which M4.7's
    security review must weigh before it resolves links in an untrusted
    workspace.
  - The Windows and macOS behavior is tested only by the CI jobs on those
    OSes.
  - A name from an untrusted workspace cannot disguise itself through
    bidirectional controls in a display or a log.
- **Alternatives considered:**
  - Always verbatim: one rule, but every path shows as `\\?\C:\…`, and
    some children fail to parse it.
  - Plain below 260 units: old tools can open the result, but forms differ
    by depth.
  - Only `display`, `to_utf8` and `canonicalize` in M1.8: smaller now, but
    M4.3 and M4.7 would each change `core` too.
  - ADR-0032's control characters only: leaves the bidirectional controls
    to every view that shows a path.
- **Revisit when:** a Windows CI run or a report shows a plain path that
  opens a different file from its verbatim form; or
  `io::ErrorKind::FilesystemLoop` becomes stable, so a link loop can
  report its own kind.

## ADR-0034 — `text::file::save` follows a relative link from the link's own directory as Windows reaches it, and keeps the lexical join on Unix; rule 5 allows `cfg(windows)` in `tidepool-text`'s link tests

- **Status:** Accepted
- **Date:** 2026-11-09
- **Context:**
  - ADR-0025 has `save` follow the chain of symbolic links at the path, at
    most 40, and save at the file the chain names. `text::file`'s
    `resolve` joins a relative link target onto the link's *lexical*
    parent, the path as given.
  - On Unix that is right: the kernel resolves the joined path, applying
    each `..` physically after the directory links before it. It also
    reads `/proc` magic links (`/proc/<pid>/root`, `/proc/<pid>/cwd`,
    `/proc/self/fd/N`) and the mounts on the way as the OS opens them.
  - On Windows it is not. Win32 applies `..` to the text before anything
    opens it (`GetFullPathNameW`), while NT resolves a relative link from
    the link's directory as reached through earlier links. With `a`
    linking to `b\c\d` and `b\c\d\l` linking to `..\..\x`, opening
    `C:\w\a\l` reaches `C:\w\b\x`, but `save` built `C:\w\a\..\..\x` and
    wrote `C:\x`. A save could write outside the directory that
    `core::path::resolve` and `under` (ADR-0033) say it writes in. M1.8's
    security review found this from std's Windows sources; it was not
    run.
  - A first fix, accepted the same day and never committed, joined every
    relative target onto `fs::canonicalize` of the link's lexical parent,
    on every OS. Its review found two regressions:
    - On Linux, `realpath(3)` reads a magic link's target as text, so a
      save through `/proc/<pid>/root/…` or `/proc/self/fd/N/…`, or into a
      directory a mount covers, wrote a different file from the one the
      path names. This was reproduced with `unshare`.
    - On Windows, `Path::parent` of a plain path can name another
      directory when Win32 reads it alone: `C:\w\space \l`'s parent
      `C:\w\space ` opens `C:\w\space`, because Win32 trims a trailing
      space from a path's last name but keeps one inside a path.
      `core::path` avoids this by reading the whole path with
      `std::path::absolute` and probing it in its verbatim form.
  - A test needs a link to a directory. On Windows, `fs::soft_link` makes
    a file link, which Windows does not traverse as a directory; only
    `std::os::windows::fs::symlink_dir`, behind `#[cfg(windows)]`, makes
    one. ADR-0025 allows only `cfg(unix)` in `text`'s tests.
  - On 2026-11-09 the user chose to fix the defect in the session that
    found it, to allow `cfg(windows)` in `text`'s link tests, and, after
    the review, to change the decision as below and amend this record
    before its first commit (each the recommended option).
- **Decision:**
  - **Where Unix path rules apply, nothing changes.** A relative target is
    joined onto the link's lexical parent, and the kernel resolves the
    joined path when the save uses it.
  - **Where Windows' path rules apply, the link's own directory is used.**
    `save` reads the whole path to the link with `std::path::absolute`
    (`GetFullPathNameW`, the reading `CreateFileW` applies), turns a plain
    drive, UNC or `\\.\` prefix into its verbatim form (`\\?\`,
    `\\?\UNC\`), takes the parent of that, canonicalizes it, and joins
    the target onto the result. `std`'s `push` onto a verbatim path
    applies the target's `.` and `..`, as NT applies them, and a target's
    final separator is kept. A missing target that ends in a separator
    asks for a directory, so `save` refuses it (`Io` at
    `FileStep::Rename`, `NotADirectory`) before anything is written, as
    Unix's rename refuses it; NT's rename drops the separator and would
    make a file. The library tells the two sets of rules
    apart at run time, by whether `std` parses `C:\` with a
    `Component::Prefix`, which it does only on Windows, so it has no
    platform `cfg` beyond ADR-0025's one, and a save under Unix rules
    makes no new call (`absolute` of a relative path would need the
    current directory, which can fail where the old join did not).
  - **An absolute target is used as it is.** A target that is not
    absolute but has a root or a drive (`\x`, `c:x`, which only Windows
    parses) is refused with `TextError::Io` at `FileStep::ReadLink`
    (`InvalidInput`), as `core::path::resolve` refuses it, since its
    meaning depends on the process's current drive.
  - **Rule 5 gains one test exception.** `#[cfg(windows)]` may appear in
    `tidepool-text`'s tests that make links to directories
    (`symlink_dir`), as `cfg(unix)` already may in its tests of modes and
    links. The library keeps its one `cfg(unix)` (ADR-0025).
- **Consequences:**
  - A save through links writes the file the OS opens at that path, on
    Unix exactly as before and on Windows now through directory links
    too. M4.3 can make a containment check and the write agree by
    construction, by saving at the path `core::path::resolve` returned.
  - On Windows, following a relative link canonicalizes its directory.
    That fails where the directory cannot be opened (one that may be
    traversed but not opened), and the save is then an error at
    `FileStep::ReadLink` rather than a write elsewhere.
  - The windows-latest CI job runs the case with a real directory link.
    The refusal of `\x` and `c:x` is tested where Windows' rules apply
    without making a link, since Windows may store such a target
    otherwise.
- **Alternatives considered:**
  - Canonicalize the link's directory on every OS: the first fix, which
    breaks `/proc` magic links and mount-overs on Linux, as above.
  - Call `core::path::resolve` from `save`: one implementation for the
    check and the write, but `text`'s library would gain its first
    dependency, and `resolve` canonicalizes too, with the same Linux
    caveat. M4.3 can get the agreement by passing `resolve`'s result to
    `save`.
  - No Windows test: the fix would rest on reasoning alone.
- **Revisit when:** `std` gives a portable way to make a link to a
  directory, so the test needs no `cfg`; or M4.3 saves through
  `core::path::resolve` and `save`'s own link following can go; or a
  Windows CI run shows a save through links landing elsewhere than the OS
  opens.

## ADR-0035 — `cargo xtask bench` starts one more cargo child, a release build and run of `tidepool-bench`; only `--save` writes `bench/baseline.json`, which names its machine and the facts the harness reads

- **Status:** Accepted
- **Date:** 2026-11-10
- **Context:**
  - M1.9 builds `tidepool-bench` per `docs/04-quality.md` →
    "Benchmarks": warm-up, N samples, median and p95, and a JSON baseline
    in `bench/baseline.json` written with `codec::json`. `cargo xtask
    bench [filter]` runs it and reports only.
  - `xtask` may use only `core` and `codec` (`docs/01-architecture.md`),
    so it cannot link the suites, which measure `text` now and the editor,
    search and predictive text later (M4.1, M4.2, M4.4, M9.4). ADR-0017
    lets `xtask` start only `cargo`, with a listed set of children
    (extended by ADR-0027 and ADR-0030); M1.9's `Decide first` asks to
    extend it for `bench`.
  - The numbers only mean something on one machine: the reference machine
    of `docs/00-overview.md` (M0.5), an MSI Pulse GL66 11UGKV with an
    i7-11800H, 16 threads. M1.9 accepts when two runs there agree within
    10% on every median and the baseline is committed with the machine
    named.
  - On 2026-11-10 the user chose the recommended option of each question:
    a release build through `cargo run`, a `--save` flag that alone writes
    the baseline, and a machine named by the user and described by the
    facts the harness reads.
- **Decision:**
  - **One more child, under ADR-0017's rules.** `cargo xtask bench
    [args]` runs `cargo run --release --quiet -p tidepool-bench -- [args]`
    and passes its arguments on unchanged, as an argv vector, never a
    shell. The child runs in the root, with standard input closed and
    `CARGO_NET_OFFLINE=true`, and its output goes straight to the
    terminal. `xtask`'s exit status is the child's success. The suites run
    in the `release` profile, the one that ships (thin LTO, one codegen
    unit). Nothing but cargo runs, and `tidepool-bench` starts no program.
  - **`tidepool-bench` is a binary with a library.** The harness and the
    suites are in its library; `src/main.rs` parses the arguments, runs
    the suites whose names contain the filter (all of them without one, an
    error when none matches), and prints each suite's median and p95.
  - **A run compares and reports only.** Where the baseline has a suite
    and was recorded on a machine with the same detected facts, the report
    shows the change in the median, and marks a median more than 10%
    slower, which `docs/04-quality.md` says a change must explain. A
    slower suite never fails the run: it exits 1 only when an argument, a
    suite or the baseline file is wrong.
  - **Only `--save` writes the baseline.** `--save` needs `--machine
    "<name>"`. It writes the suites the run measured into
    `bench/baseline.json` and keeps the file's other suites, dropping any
    whose name no longer exists. It refuses to merge into a file recorded
    on another machine (a different name or different detected facts), so
    one file never mixes machines; the file is moved aside to record on a
    new one.
  - **The file**, written with `codec::json`, sorted, has a format
    version, the machine, and per suite its median and p95 in whole
    nanoseconds and its number of samples. The machine is the name given
    and what the harness reads itself: the OS and architecture
    (`std::env::consts`), the thread count
    (`std::thread::available_parallelism`), and the CPU's model from the
    first `model name` line of `/proc/cpuinfo`, read as a plain file with
    no platform `cfg`, and empty where it cannot be read.
- **Consequences:**
  - The first `cargo xtask bench` builds `tidepool-bench` and what it
    measures with LTO, about a minute or two; later runs rebuild only what
    changed.
  - `bench` is no longer listed as not yet implemented, and it stays out
    of `ci`: timings on CI runners are not comparable with the reference
    machine's.
  - A run on any other machine reports its numbers and says the baseline
    does not apply. A CPU with the same model name but different cooling,
    power settings or turbo behaves differently, and the facts cannot
    tell; the name the user gives is the record of which machine it was.
  - Each later task that adds suites (M4.1, M4.2, M4.4, M9.4, M14.3) adds
    them to the baseline with `--save` on the reference machine.
- **Alternatives considered:**
  - A `cargo bench` target with `harness = false`: the same profile
    (`bench` inherits `release`), but a second way in, and cargo's
    `--bench` argument to accept.
  - Linking the suites into `xtask`: no new child, but `xtask`'s matrix row
    would grow to every crate a suite measures, and the hook would build
    them after every manifest edit.
  - A new file for every run, copied over the baseline by hand: no flag,
    but files to manage, and no rule against mixing machines.
  - Failing a run on a median more than 10% slower: against the
    roadmap's "reports only", and a laptop's timings are noisy enough to
    fail by chance.
  - The name alone, or the detected facts alone: the first compares
    silently against another machine's numbers; the second cannot name the
    laptop on every OS.
- **Revisit when:** a run on the reference machine cannot hold its medians
  within 10% of each other; or a suite needs a profile other than
  `release`; or benchmarks are to run in CI, which needs a runner whose
  timings are stable.

## ADR-0036 — Doc tests forbid `unsafe_code`: every library crate root but `tidepool-sys`'s and `tidepool-platform`'s says so, and `cargo xtask unsafe-audit` checks it

- **Status:** Accepted; extended by ADR-0037 (no proc-macro crates; the audit reads doc-test code outside `sys` and `platform` for `unsafe`)
- **Date:** 2026-11-11
- **Context:**
  - `AGENTS.md` rule 4 keeps `unsafe` in `tidepool-sys` and
    `tidepool-platform`. Two things enforce it: the workspace's
    `unsafe_code = "deny"`, which every member inherits, and
    `cargo xtask unsafe-audit`, which reads every `.rs` file.
  - Neither one reaches doc tests. Cargo passes the workspace's lints to
    rustdoc (`--deny=unsafe_code`), but rustdoc does not apply them to
    the doc tests it compiles. So an `unsafe` block in a crate's README
    example (compiled through its `ReadmeDoctests` item) or in a `///` or
    `//!` example compiles, and `cargo test` runs it. The audit reads no
    README, and its lexer treats doc comments as comments.
  - M2.1's review found the gap, and a scratch workspace on Rust 1.99.0
    confirmed it. `docs/04-quality.md` listed it under "Also not covered".
  - The user chose the attribute below on 2026-11-11, over lexing doc
    tests in the audit and over doing both. The task is M0.15.
- **Decision:**
  - The crate root of every library target in a workspace under the
    repository, other than `tidepool-sys`'s and `tidepool-platform`'s,
    has this inner attribute at crate level:
    `#![doc(test(attr(forbid(unsafe_code))))]`. Today that is 22 crates.
  - rustdoc puts the attribute at the top of every doc test of the crate:
    README examples, `///` and `//!` examples, and `#[doc = "..."]` text.
  - It is `forbid`, not `deny`, so that nothing can relax it. An `allow`
    in a doc test, on an item in it, or in an item-level
    `#[doc(test(attr(allow(unsafe_code))))]` is error E0453.
  - `cargo xtask unsafe-audit` fails a library crate root, as
    `cargo metadata` reports it, that lacks the attribute or names it in
    any other way: under `cfg_attr`, with other lints in the same `attr`,
    or as an outer attribute.
  - `sys` and `platform` do not carry it. Their doc tests may use
    `unsafe`, as rule 4 allows their code to.
  - Binaries have no doc tests, so `tidepool` and `xtask` need nothing.
- **Consequences:**
  - The compiler, not a lexer, finds `unsafe` in those doc tests. It
    covers every form the `unsafe_code` lint covers: blocks, functions,
    impls, traits, `unsafe extern` blocks, unsafe attributes such as
    `#[unsafe(no_mangle)]`, and code from a macro the doc test defines.
    All of these failed in the scratch workspace, and so did a `no_run`
    example.
  - A `compile_fail` example that uses `unsafe` still passes, since it
    fails to compile and nothing runs. An `ignore` example is not
    compiled at all.
  - A new library crate fails the audit until its root carries the
    attribute. The audit's message says what to add.
  - rustdoc adds its default `#![allow(unused)]` to doc tests only for a
    crate with no `doc(test(attr(...)))`, so the 22 crates' doc tests now
    get unused-code warnings. A doc test that passes shows none, and doc
    tests do not get the workspace's lints; a crate that wants the default
    back can add `#![doc(test(attr(allow(unused))))]` beside the line.
  - The `xtask` fixtures that make library crates need the attribute, or
    must expect the new violation.
  - Not covered: the `// SAFETY:` comments and `# Safety` sections of
    `unsafe` code in `sys`'s and `platform`'s own doc tests. Clippy does
    not lint doc tests either, so review keeps them.
- **Alternatives considered:**
  - Having `unsafe-audit` extract and lex every doc test. It would cover
    `sys`'s and `platform`'s `// SAFETY:` comments too. But it needs a
    Markdown code-block parser that follows rustdoc's rules exactly:
    fenced and indented blocks, `ignore`, `text` and other attribute
    words, hidden `# ` lines, `#[doc = "..."]` strings with escapes, and
    `include_str!`. Any rule it gets wrong is code it never reads.
  - Both the attribute and the lexing: the most coverage, at the cost of
    both.
  - `deny` in place of `forbid`: a doc test's own `#![allow(unsafe_code)]`
    would override it.
- **Revisit when:** rustdoc applies the lints cargo passes it to doc tests,
  which makes the attribute redundant; or a library crate other than
  `sys` and `platform` needs `unsafe` in an example; or rustdoc stops
  putting `doc(test(attr(...)))` into doc tests.

## ADR-0037 — `cargo xtask unsafe-audit` bans proc-macro crates, and reads the doc-test code of every crate but `sys` and `platform` for `unsafe`

- **Status:** Accepted; extended by ADR-0038 (the macro shape that hides `unsafe` from the lint is banned at its source; the doc reader is a second layer)
- **Date:** 2026-11-11
- **Context:**
  - M0.15's test of ADR-0036 found two ways past the
    `#![doc(test(attr(forbid(unsafe_code))))]` line. Two skeptics
    reproduced each one with the whole gate passing, on Rust 1.99.0.
  - **Proc macros.** A proc-macro crate outside `sys` and `platform` can
    build the `unsafe` keyword from a string (`Ident::new("unsafe",
    Span::mixed_site())`, `"...".parse::<TokenStream>()`). The keyword's
    span then makes rustc skip the `unsafe_code` lint, even at `forbid`,
    and the audit reads the string as a literal. This works in doc tests
    and in ordinary code alike. The workspace has no proc-macro crates
    today.
  - **Another crate's macro.** A doc test can write `unsafe` and pass it
    to an exported `macro_rules!` of another crate that writes its own
    braces after it, such as `($k:tt, $($t:tt)*) => { $k { $($t)* } }`.
    The block's span comes from an external macro, so the lint skips it.
    The audit sees `unsafe` written in ordinary code, but it reads no doc
    test. No such macro exists today. `tidepool-core`'s log macros and
    `assert_approx!` put caller tokens only inside `format_args!` or as
    expressions, where the caller writes any braces and the lint fires.
  - The user chose both answers below on 2026-11-11.
- **Decision:**
  - **No proc-macro crates.** `unsafe-audit` fails every target of kind
    `proc-macro` in a workspace under the repository, `sys` and
    `platform` included. A crate is a proc macro or a library, never
    both, so the two crates cannot be one either.
  - **Doc-test code is read for `unsafe`.** In each file of a crate
    other than `sys` and `platform`, the audit gathers the text rustdoc
    turns into doc tests:
    - `///`, `//!`, `/** */` and `/*! */` comments;
    - the string of a `#[doc = "..."]` or `#![doc = "..."]` attribute,
      raw strings and escapes included, also under `cfg_attr`;
    - the file a `doc = include_str!("...")` names, by a relative path
      that stays inside the crate's directory.
  - It takes every fenced block (` ``` ` or `~~~`, whatever its info
    string, `ignore` and `text` too) and every indented block as Rust,
    lexes it with the audit's lexer, and fails on any `unsafe` word in
    code. Hidden `# ` lines are read too.
  - It errs toward reporting. A `doc =` value it cannot read fails as
    such: a macro's `$x`, `concat!`, `env!`, or an `include_str!` of a
    path it does not accept.
  - It checks only for the keyword. The `// SAFETY:` comments and `#
    Safety` sections of `sys`'s and `platform`'s doc tests stay with
    review, as ADR-0036 says.
- **Consequences:**
  - ADR-0036's attribute stays: the compiler checks the code it can see,
    and the audit reads the text it can't.
  - A crate's docs can no longer show `unsafe` in any code block, even
    one marked `ignore`, `text` or `compile_fail`, outside `sys` and
    `platform`. That includes a shell block that names
    `cargo xtask unsafe-audit`, which the lexer reads as `unsafe`, `-`,
    `audit`. Inline code in prose, such as `` `unsafe` ``, is not a block
    and is fine.
  - A future task that wants a proc macro (a derive, say) has to come
    back to this ADR first, with a way to keep `unsafe` out of what the
    macro emits.
  - The review also tightened two rules without new decisions. The
    lexer now reads each non-ASCII character that is not white space as
    part of a word, as rustc does. Before, a combining mark after
    `unsafe_code` turned the attribute into an unknown lint while the
    audit still matched it. And the rule against an exported macro in
    `sys` or `platform` that wraps its caller's tokens in `unsafe` now
    covers every `unsafe` form, not only blocks and `unsafe impl`.
  - `unsafe-audit` relies on `cargo xtask deps`, which fails a path
    package that is not a member of its workspace. Such a package under
    a skipped directory, such as a workspace root's `target/`, is read by
    neither the walk nor the crate-root rules.
- **Alternatives considered:**
  - For proc macros, leaving them to review: the hole is in ordinary
    code too, and no check would see it.
  - For another crate's macro, leaving it to review: the doc test has to
    write `unsafe` itself, but nothing would flag it.
  - Banning the macro shape, that is, an exported macro that writes a
    caller's token right before braces, `fn`, `impl`, `extern` or
    `trait` of its own: fragile. `$name { field: ... }` is common and
    legitimate, and the unsafe forms are many.
  - A full doc-test lexer that follows rustdoc's rules and checks
    `// SAFETY:` comments too (ADR-0036's rejected alternative): reading
    only for the keyword, erring toward reporting, needs no exact copy of
    rustdoc's rules.
- **Revisit when:** a task needs a proc macro; or rustdoc gains a stable
  way to save the doc tests it compiles (`--persist-doctests` is
  unstable in 1.99.0), which would let the audit lex exactly what rustdoc
  compiles; or rustc lints `unsafe` blocks whose braces come from an
  external macro.

## ADR-0038 — No exported macro outside `sys` and `platform` may let a caller's `unsafe` reach braces or an item it writes, and no macro may define a macro; ADR-0037's doc reader becomes a second layer

- **Status:** Accepted
- **Date:** 2026-11-11
- **Context:**
  - ADR-0037's reader approximates CommonMark to find doc-test code. A
    test of it against rustdoc 1.99.0 found 18 places where the two
    disagree, each confirmed by two skeptics. Among them:
    - a tab or a non-breaking space after a closing fence;
    - a non-breaking space after a list marker;
    - an empty list item before a blank line;
    - setext underlines;
    - a block quote that interrupts a paragraph, one inside a list item,
      and list items that outlive the quote they opened in;
    - HTML blocks and comments;
    - footnote definitions;
    - a lone CR;
    - a CRLF file's blank `*` line in a block doc comment;
    - outer docs joined with a fn's, impl's or trait's inner docs;
    - doc attributes a `macro_rules!` builds from `meta`, `ident` or
      `path` fragments;
    - a shadowed `include_str!`;
    - a package nested under `crates/sys`.
  - Every one of them matters only with the channel ADR-0037 found. A doc
    test writes `unsafe` and passes it to an exported macro of another
    crate, which writes its own braces after it (`$k { $($t)* }`), so
    rustc treats the block as code from an external macro and skips the
    `unsafe_code` lint. A doc test that writes `unsafe` directly fails on
    ADR-0036's `forbid`.
  - Only two macro fragments match the keyword `unsafe`: `tt` and
    `ident`. On Rust 1.99.0, `vis`, `lifetime`, `literal`, `path` and
    `ty` all refuse it.
  - The same test found that a private macro in `sys` or `platform` could
    define an exported wrapper of caller tokens through the `$` token
    trick, which the exported-macro rule did not see.
  - The user chose this on 2026-11-11, over fixing all 18 places with or
    without a macro rule. On 2026-11-12, shown that `sys`'s and
    `platform`'s own macro rule fires only on a macro that holds `unsafe`,
    which a pass-through macro does not, the user kept the rule to the
    other crates.
- **Decision:**
  - In a crate other than `sys` and `platform`, an exported
    (`#[macro_export]`) `macro_rules!` fails `unsafe-audit` if, in any
    transcriber, a `tt` or `ident` metavariable, or a repetition that
    holds one, comes right before a token the macro writes itself and
    that `unsafe` can come before: an opening `{`, or `fn`, `impl`,
    `trait`, `extern` or `static`. It also fails if such a metavariable
    is the name of an attribute it writes (`#[$k ...]`).
  - The rule looks past repetition markers, separators and empty
    repetitions to the next token the macro writes.
  - A legitimate macro of that shape uses a fragment that cannot be
    `unsafe` instead, such as `path`, `ty` or `vis`.
  - No `macro_rules!` in any crate may define a macro: a transcriber that
    holds `macro_rules` fails the audit.
  - ADR-0037's reader stays as a second layer. It fixes the mechanical
    gaps:
    - Markdown structure uses only space and tab, as rustdoc does;
    - CR LF, CR and LF are all line breaks;
    - a block doc comment's decoration is handled as rustdoc does;
    - empty list items, setext underlines and footnote definitions are
      read;
    - a package nested in `sys`'s or `platform`'s directory is not
      exempt;
    - a macro defined or imported as `include_str` fails.
  - The reader's other limits are written down in `docs/04-quality.md`,
    not modelled: HTML blocks, quotes inside list items, and outer docs
    joined with a fn's or impl's inner docs.
- **Consequences:**
  - The `unsafe` keyword in a doc test outside `sys` and `platform` can
    reach the compiler only through code the doc test writes itself,
    which `forbid` checks, or through a macro of `sys` or `platform`,
    whose rule covers every form of `unsafe` a macro writes. No proc macro exists (ADR-0037), and no
    workspace macro can pass `unsafe` into braces or an item it writes. A
    place where the reader misreads Markdown no longer opens a way
    around the rule; it only means the reader misses text the compiler
    already checks.
  - Today's exported macros pass: `tidepool-core`'s log macros and
    `assert_approx!` put their `tt` fragments inside `format_args!(...)`.
  - A future exported macro that names a caller's identifier before
    braces it writes, as `$name { field: ... }` does, uses `$name:path`.
  - Macros cannot generate macros anywhere in the workspace.
  - Not covered: a pass-through macro exported from `sys` or `platform`,
    which holds no `unsafe` and so passes their own rule; a doc test of
    another crate could pass `unsafe` through it, with only the doc
    reader to see it. Neither crate exports a macro today, and review
    keeps one that does.
- **Alternatives considered:**
  - The macro rule plus all 18 reader fixes: the most code, for gaps the
    rule already makes harmless.
  - All 18 reader fixes without a macro rule: the reader would stay the
    only check on the channel, and each round of testing found more
    constructs it misread.
  - Allowing `tt` and `ident` fragments only inside `format_args!`:
    simpler, but it rules out every item-making macro that takes an
    identifier.
- **Revisit when:**
  - rustc reports `unsafe_code` for a block whose braces come from an
    external macro;
  - a stable rustdoc can write out the doc tests it compiles, which would
    let the audit read them exactly;
  - a task needs a macro-defining macro, or a `tt` or `ident` fragment
    before braces or an item it writes;
  - `sys` or `platform` exports a macro.

## ADR-0039 — M2.2's Linux window: the read-back test lives in `platform`'s library; the X connection is rule 8's one exception, over a local Unix socket only; keys come from key codes; window tests run with `TIDEPOOL_IT_X11=1`

- **Status:** Accepted; extended by ADR-0041 (on Linux, CI's gate runs under `xvfb-run` with `TIDEPOOL_IT_X11=1`, so it runs the window tests; `pages.yml` is unchanged); ADR-0050 replaces its display name: Xlib gets `unix/:N` and `unix/:N.S` in place of `unix:N` and `unix:N.S`, which libxcb 1.16 and later read as a socket path; the `DISPLAY` values accepted are unchanged
- **Date:** 2026-11-16
- **Context:**
  - M2.2's `Decide first` line asked three questions, and M2.1's review
    (its notes in `docs/roadmap.md`) raised two of them:
    - Where the Xvfb test's read-back with `XGetImage` lives. `unsafe`
      compiles only in the library targets of `sys` and `platform` and
      in their doc tests (ADR-0036); an integration test is a crate of
      its own, under the workspace's `deny`.
    - Whether Xlib's connection to the X server is an exception to
      `AGENTS.md` rule 8 ("the core binary opens no sockets"), and
      whether TCP displays are accepted. `XOpenDisplay` connects a
      socket in the calling process, and sends the cookie the
      Xauthority file holds for that display. With libxcb 1.15
      (measured with `strace` on `xdpyinfo` on 2026-11-16, no server on
      display 77): `DISPLAY=:77` tries the abstract Unix socket
      `@/tmp/.X11-unix/X77`, then `/tmp/.X11-unix/X77`, then falls back
      to TCP on `127.0.0.1` and `::1`, port 6077; `DISPLAY=unix:77` tries
      the two Unix sockets and nothing else; `DISPLAY=localhost:77` goes
      straight to TCP.
    - Whether the key map reads key codes or `XLookupKeysym`.
      `core::input::Key` names a physical key (M0.2). A keysym depends on
      the keyboard layout; a key code does not: an X server on Linux with
      the `evdev` or `libinput` driver, XWayland and Xvfb report the
      kernel's evdev code plus 8, as Nadir's backend relies on.
  - This session has a real display (`DISPLAY=:1`), so a window test that
    runs whenever `DISPLAY` is set would open windows on the user's
    desktop during `cargo test`, where `XGetImage` of a window that is
    covered or redirected by a compositor need not read back what was
    presented. That is a fourth question, asked with the three.
  - The user chose the recommended option for each on 2026-11-16.
- **Decision:**
  - **Read-back.** The test that presents a framebuffer and reads it back
    with `XGetImage` is a `#[cfg(test)]` test inside
    `tidepool-platform`'s library, which calls Xlib privately.
    `platform` exports no read-back API for tests.
  - **The X connection is rule 8's one exception, over a local Unix
    socket only.** `platform` reads `DISPLAY` itself and gives Xlib a
    name that can only reach a Unix socket:
    - `:N` and `:N.S` become `unix:N` and `unix:N.S`, so libxcb never
      falls back to TCP;
    - `unix:N` and `unix:N.S` are passed as they are;
    - any other value, or none, makes opening the window fail with an
      error that says why and names the value escaped: a host name
      (`localhost:10.0`, which `ssh -X` sets), a protocol prefix
      (`tcp/…`, `inet6/…`), a socket path, a number that is not decimal,
      an empty or unset `DISPLAY`.
    - Xlib reads the Xauthority file and sends its cookie over that
      socket. Tidepool never reads the file itself.
    - Until XIM lands (backlog, `docs/03-platforms.md` → Input), the
      input method is Xlib's own (`XSetLocaleModifiers("@im=none")`),
      which composes dead keys from the locale's Compose file and
      connects to nothing. An input method server that `XMODIFIERS`
      names could be reached over a transport of its own (`tcp/`,
      `local/`), a second socket; Nadir tries that server first, and
      Tidepool does not.
  - **Keys come from key codes.** A key event's key code minus 8 is an
    evdev code (`linux/input-event-codes.h`), which a table in
    `platform` maps to `Key`, ported from Nadir's `linux/keymap.rs`. The
    evdev codes are declared in `tidepool-sys`. A code with no `Key` is
    dropped. Modifiers come from the event's `state`. Typed text still
    comes from `Xutf8LookupString`, through an input context.
  - **Window tests run only with `TIDEPOOL_IT_X11=1`.** A test that
    needs an X server prints `SKIPPED: TIDEPOOL_IT_X11 is not set` and
    returns without it. With it set, a test that cannot reach a server
    fails; it does not skip. Tests that need no server, such as the
    display name's rules and the key map, always run. M2.2's and M2.7's
    `Verify` lines become `TIDEPOOL_IT_X11=1 xvfb-run cargo test -p
    tidepool-platform`.
  - CI is unchanged by M2.2: `cargo xtask ci` and the Linux CI job do not
    set the variable, so they skip the window tests.
- **Consequences:**
  - `AGENTS.md` rule 8 and the places that summarize it
    (`docs/01-architecture.md` principle 7, `CONTRIBUTING.md`,
    `SECURITY.md`, the `security-reviewer` agent's checklist) name the
    exception. A socket the core binary opens for any other reason is
    still a violation, and so is a TCP connection to an X server.
  - The GUI does not run over `ssh -X` or any TCP display; the error
    says so. The TUI (M7) is the way to work on a remote machine.
  - `docs/04-quality.md`'s provisional note on the Xvfb read-back is
    settled: no test-only API, and no change to `unsafe-audit`.
  - `docs/03-platforms.md` → Input maps keys from key codes; ADR-0010's
    "Wayland through XWayland" holds, since XWayland reports evdev codes
    plus 8.
  - An X server whose key codes are not evdev's (the old `kbd` driver,
    or keyboard rules other than `evdev`) gives wrong keys; text still
    comes out right, from `Xutf8LookupString`. Tidepool does not detect
    this yet.
  - Without XIM, input methods for Chinese, Japanese and Korean do not
    work in the GUI; dead keys and Compose sequences do.
  - The window tests run where a developer or a task sets the variable;
    the Linux CI job does not run them until a later change sets it under
    `xvfb-run`, for which no roadmap task exists yet.
    `docs/subsystems/sys-and-platform.md` → Tests says so. Later window
    tests (M2.7's clipboard, M3.4's `xvfb-run cargo test -p tidepool`)
    are expected to use the same variable.
- **Alternatives considered:**
  - A safe read-back function that `platform` exports, with the test in
    `tests/`: later Xvfb tests could reuse it, but it is public API the
    application never needs, to be written for every OS.
  - The X connection as the exception over any transport Xlib supports:
    `ssh -X` would work, but the core binary could open TCP sockets.
  - Keys from `XLookupKeysym`, as `docs/03-platforms.md` said: the result
    depends on the layout, against `Key`'s meaning.
  - Running the window tests whenever `DISPLAY` is set: no variable, but
    `cargo test` on a desktop opens windows there and can read back
    something else under a compositor.
  - Running the Linux CI gate under `xvfb-run` with the variable set, in
    M2.2: CI coverage now, at the cost of a workflow change in this task.
- **Revisit when:** a user needs the GUI over a TCP display or `ssh -X`;
  XIM or another input method is planned, which would connect to a
  server; a supported X server is found whose key codes are not evdev's;
  native Wayland is planned (ADR-0010); or the Linux CI job is made to
  run the window tests.

## ADR-0040 — `platform`'s `present` takes a pixel view of its own, not `gfx::Framebuffer`

- **Status:** Accepted
- **Date:** 2026-11-16
- **Context:**
  - `docs/subsystems/sys-and-platform.md` gave `surface` as
    `present(&Framebuffer, &[DamageRect])`, and
    `docs/subsystems/frontends.md` calls that framebuffer
    `gfx::Framebuffer`: premultiplied BGRA8 with a stride (M2.3).
  - `tidepool-platform`'s row of the dependency matrix
    (`docs/01-architecture.md`) allows only `core` and `sys`, and `gfx`
    is a crate of the same layer. M2.2 builds `surface` before M2.3
    builds `gfx`.
  - The user chose the recommended option on 2026-11-16, while M2.2 was
    being prepared.
- **Decision:**
  - `platform` defines a borrowed view of pixels that `present` takes:
    BGRA8 bytes in rows, a `core::geom::DeviceSize` and a stride in bytes.
    The bytes are premultiplied, as `gfx` makes them; the window is
    opaque, so the alpha byte is not shown.
  - The damage is `&[core::geom::DeviceRect]`, in device pixels. A
    rectangle is clipped to the view and the window; an empty one is
    skipped.
  - `gfx`'s framebuffer (M2.3) hands out such a view, and `gui` (M2.6)
    passes it to `present`.
- **Consequences:**
  - No change to the dependency matrix; `platform` can be built and
    tested without `gfx`.
  - The spec's signature becomes `present(&Pixels, &[DeviceRect])`
    (`docs/subsystems/sys-and-platform.md`), and the diagrams that draw
    it say so.
  - The view checks its own shape (the stride covers a row, the bytes
    cover every row), so `present` cannot read past the buffer whatever
    the caller passes.
- **Alternatives considered:**
  - A pixel buffer type in `core`, shared by `gfx` and `platform`: `core`
    would hold a rendering type, and part of `gfx`'s `framebuffer` would
    move there.
  - A `platform` → `gfx` edge: a same-layer edge in the matrix, and M2.2
    would wait for M2.3.
- **Revisit when:** a platform's present needs a pixel format other than
  BGRA8 (for example a 30-bit visual), or `gfx` needs to hand `platform`
  more than pixels, such as a shared-memory buffer for MIT-SHM.

## ADR-0041 — On Linux, CI's gate runs under `xvfb-run` with `TIDEPOOL_IT_X11=1`, so it runs the window tests; the demo page's build is unchanged

- **Status:** Accepted
- **Date:** 2026-11-16
- **Context:**
  - ADR-0039 gated `tidepool-platform`'s window tests behind
    `TIDEPOOL_IT_X11=1` and left CI unchanged in M2.2, so `cargo xtask ci`
    and the Linux CI job skipped the seven of them (`ci: ok (7 tests
    SKIPPED)`). macOS and Windows build no window tests: they are in
    `platform`'s Linux backend. `docs/subsystems/sys-and-platform.md` planned Linux CI to
    run window tests under Xvfb, and M2.9 does it.
  - GitHub's runner images (actions/runner-images, read on 2026-11-16):
    `ubuntu-latest` is Ubuntu 24.04 (image 20261111.370.1), announced to
    move to Ubuntu 26.04 in November 2026 (issue 14748). Both images list
    `xvfb` among their apt packages (2:21.1.12-1ubuntu1.9 on 24.04,
    2:21.1.22-1ubuntu1.3 on 26.04). Neither lists `xauth` or `libx11-6`,
    but Ubuntu's `xvfb` package depends on `xauth`, which `xvfb-run`
    calls, and on `x11-xkb-utils` and `libgl1`, which bring `libx11-6`
    (checked with `dpkg -s xvfb` on Ubuntu 24.04, the same version).
  - The window tests retry a connection that Xvfb refuses while it resets
    between them (M2.2), so stock `xvfb-run -a`, without `-noreset`, is
    enough.
  - The user chose the recommended option of each of M2.9's two
    questions on 2026-11-16.
- **Decision:**
  - `ci.yml`'s gate step runs `TIDEPOOL_IT_X11=1 xvfb-run -a cargo xtask
    ci` when the runner is Linux, and `cargo xtask ci` on macOS and
    Windows. It stays one step, with workflow commands paused as before.
  - The runner image's `xvfb` is used as it is: no install step, and no
    package source the workflow names.
  - `pages.yml` is unchanged. The demo page's gate runs without an X
    server, so the page lists the window tests as skipped.
- **Consequences:**
  - On Linux the gate's test step runs the window tests, and a failure
    among them fails the gate; its summary reads `ci: ok` with no
    `SKIPPED` count when nothing else skips. macOS and Windows are as
    before: they build no window tests, so their gate neither runs nor
    skips them.
  - Every step of the Linux gate runs while an Xvfb server is up, and
    every cargo child of `xtask` sees `DISPLAY` and `TIDEPOOL_IT_X11`;
    only the window tests read them (and `XAUTHORITY`, the path of
    `xvfb-run`'s cookie file, which Xlib reads). `xvfb-run` sends Xvfb
    SIGTERM on exit without waiting; Xvfb's output goes to `/dev/null`,
    `xvfb-run`'s default error file, so nothing it prints reaches the log,
    within the step or after it. The step must keep that default, or print
    a file it points `-e` at before the resume.
  - If a runner image stopped shipping `xvfb`, the Linux gate would fail
    at once with `xvfb-run` not found, not skip. If Xvfb cannot start,
    `xvfb-run -a` tries ten display numbers and then runs the gate with
    no server: the window tests fail with `ConnectionFailed`, and
    `xvfb-run` exits 1, so the step fails, after the whole gate and with
    no reason from Xvfb.
  - The demo page and CI's Linux gate report different counts for the
    same commit: the page lists seven tests as skipped that CI ran.
  - ADR-0039's consequence that CI did not run the window tests now holds
    only for `pages.yml`.
- **Alternatives considered:**
  - A separate Linux-only step after the gate, running `TIDEPOOL_IT_X11=1
    xvfb-run -a cargo test -p tidepool-platform`: the gate would stay the
    same on every system and a failure would name the window tests, at
    the cost of a second paused step, and the Linux gate would still
    report seven skips.
  - `pages.yml`'s build under `xvfb-run` as well: the page would count
    the window tests, at the cost of a change to the workflow that
    publishes the site.
  - Installing `xvfb` with `apt-get` in the workflow: not needed while the
    images ship it, and it would reach the network from a CI step.
- **Revisit when:** a runner image used for `ubuntu-latest` ships without
  `xvfb`; window tests come to need a window manager or a real GPU; the
  demo page should count the window tests; or macOS (M11) or Windows (M12)
  gets window tests of its own to run in CI.

## ADR-0042 — M2.7's Linux clipboard goes through the window's events; a selection serves `UTF8_STRING`, `TARGETS` and `TIMESTAMP`, and a paste is at most 64 MiB; logs live in the data folder's `logs/`

- **Status:** Accepted
- **Date:** 2026-11-17
- **Context:**
  - `docs/subsystems/sys-and-platform.md` gave `clipboard` as "Get/set
    UTF-8 text". On X11 a paste is a round trip to whichever client owns
    the selection (ICCCM, "Requesting a Selection"), and the owner answers
    requests from its own event loop for as long as it owns it
    ("Responsibilities of the Selection Owner"). A `get` that waits
    for the answer makes the main thread wait on another program, against
    `AGENTS.md` rule 6, and cannot paste from another window of the same
    process on the same thread, whose connection nobody reads meanwhile:
    M2.7's acceptance test does exactly that.
  - ICCCM 2.0 (read on 2026-11-17 at xorg.freedesktop.org, by heading,
    since that copy has no section numbers): "Selection owners are
    required to support" `TARGETS`, `MULTIPLE` and `TIMESTAMP` ("Target
    Atoms"); owners should refuse a request timed outside the period they
    owned the selection ("Responsibilities of the Selection Owner");
    clients should not use `CurrentTime` to claim a selection, and a
    zero-length append to a property gives a timestamp in the
    `PropertyNotify` it generates ("Acquiring Selection Ownership"), nor to
    ask for one ("Requesting a Selection"). `INCR` ("INCR Properties",
    "Large Data Transfers") carries a value larger than one request, in
    parts "less than the maximum-request-size", which the server bounds:
    the Xlib manual says `XMaxRequestSize` is "no smaller than 4096 units
    (16384 bytes)", and it is 65,535 units on Xvfb without BIG-REQUESTS.
  - Any client of the display can change any window's properties and
    send it any event, so nothing a paste reads can be trusted, and a
    paste's size is the other client's choice.
  - `docs/03-platforms.md` → Paths put logs in the data folder, "Data
    (logs, session, trust, toolchain state)", without a folder of their
    own, and gave no default for the cache.
  - The user chose the recommended option of each of three questions on
    2026-11-17.
- **Decision:**
  - **Through the window's events.** `clipboard::Selection` is
    `Clipboard` or `Primary`. `Window::set_selection(selection, text)`
    keeps a copy of the text and makes the window the selection's owner;
    `wait_events` answers other clients' requests while it is.
    `Window::request_selection(selection)` asks the owner for the text,
    and a later `wait_events` reports `Event::Pasted { selection, text }`,
    `text` being `None` when nobody owns the selection, the owner refused,
    no answer came within 5 s (from the request, or between two parts of
    an `INCR` transfer), the text was larger than the limit, or it came
    as any type but `UTF8_STRING`. A second request for a selection while
    one is pending joins it: one event answers both. No call waits for
    another client's answer. The calls that wait for the X server itself
    (`XSync` and `XGetSelectionOwner` in `set_selection`, and
    `XGetWindowProperty` when `wait_events` reads a paste) wait for no
    other client, except one that holds a server grab (`XGrabServer`),
    which stalls them, as it stalls every Xlib call that waits for the
    server: a limit of X11 that rule 6 cannot remove. Another client's
    flood of events holds a wait for at most one turn of taking events,
    10 ms, beyond what Xlib takes to read what the server sent; the
    window reads a paste's property once a turn however often it is
    written, and sees a wake between turns.
  - **Owning.** The window gets a timestamp from the server, as ICCCM
    says, by a zero-length write to a property of its own
    (`TIDEPOOL_TIMESTAMP`): a replace, not ICCCM's append, since an
    append to a property that another client gave another type or format
    is refused and reports no time. Each copy writes anew, and the window
    takes only the `PropertyNotify` of its latest write, told by its
    request number (`XNextRequest`, which an event's `serial` is at
    least), so that another client's earlier write to the property is
    never taken for the time. It claims the selection with
    `XSetSelectionOwner` at that time. `set_selection` waits for the
    server (`XSync`), and takes events in turns until that one is handled,
    however many another client queued before it, so that the claim is
    made before it returns; it keeps the events it read meanwhile for the
    next `wait_events`. The claim fails only if another client claimed the
    selection later. So a paste asked for right after it, by this
    window or another, gets the new text. (Should the time come later, a
    request for a selection the window is still claiming waits for the
    claim.) The window gives the text up when another client takes the
    selection (`SelectionClear`), asking the server first when the clear
    has the very time of its own claim, which a claim in the same
    millisecond can give; and when it closes. It keeps no copy for a
    clipboard manager (no `SAVE_TARGETS`).
  - **Serving.** An owner answers `UTF8_STRING` with the text, `TARGETS`
    with those three atoms and `TIMESTAMP` with its claim's time, and
    refuses every other target, any request timed before its claim, and
    any request for an answer in one of the window's own properties but
    its answer properties.
    It refuses `MULTIPLE` too, against ICCCM's list, and so leaves it out
    of `TARGETS`. A text longer than one part goes by `INCR`:
    a part is at most 256 KiB, or the server's request limit less the
    request's 24-byte header if that is smaller. At most 16 transfers run
    at once; a part not taken within 5 s ends the transfer, and so does
    any request into its property. The window begins at most 64 MiB of
    text a second, whole or by `INCR`, and refuses requests beyond that,
    but for the first of each second; a request refused for the cap on
    transfers spends none of it. Events that another client sent
    (`send_event`) never make the window serve, claim or give up a
    selection.
  - **Pasting.** A request asks for `UTF8_STRING` at `CurrentTime`,
    against ICCCM's advice: the window's latest event can be older than
    the owner's claim, and an owner that compares times, as Tidepool's
    does, would refuse it. A paste is not tied to the event that asked
    for it, which `platform` does not see. The text is at most 64 MiB,
    whole or by `INCR`, counted after each sequence that is not UTF-8
    becomes U+FFFD (up to three times the bytes received); a paste by
    `INCR` ends with no text after a minute in all, however often its
    parts come. Format-32 answers of more than 64 items are not copied.
    Each request takes the next of four properties of the window's own
    for its selection (`TIDEPOOL_CLIPBOARD_0` to `_3`, `TIDEPOOL_PRIMARY_0`
    to `_3`), and the paste takes only the answer named there; one that
    ended without its answer rests for a minute, so a late answer to an
    earlier request is never pasted as the next one's. A late refusal
    names no property, so it can still end the next paste of that
    selection with no text.
  - **Paths.** `paths::user_dirs()` gives the config, data, cache and log
    folders; on Linux `$XDG_CONFIG_HOME/tidepool`, `$XDG_DATA_HOME/tidepool`,
    `$XDG_CACHE_HOME/tidepool` and `$XDG_DATA_HOME/tidepool/logs`, with the
    defaults `~/.config`, `~/.local/share` and `~/.cache`, a variable that
    is unset, empty or not absolute counting as unset (XDG Base Directory
    0.8). `dirs::android_sdk()` and `dirs::rustup_home()` give
    `$ANDROID_HOME`, else `~/Android/Sdk`, and `$RUSTUP_HOME`, else
    `~/.rustup`, by the same rule. They make no folder. Elsewhere they fail
    with `Error::Unsupported` until M11.8 and M12.2.
- **Consequences:**
  - Pasting is asynchronous everywhere above `platform`: the frontend's
    `Clipboard` (`docs/subsystems/frontends.md`) and the editor's paste
    (M4.2) take the text from a later event, and drop it if the buffer
    moved on (rule 6).
  - Clipboard text is gone when the window that copied it closes, unless
    a clipboard manager took it; the clipboard manager protocol is not
    built.
  - Clients that paste only `STRING`, `TEXT` or `COMPOUND_TEXT`, or that
    ask with `MULTIPLE`, get nothing from Tidepool, and Tidepool pastes
    nothing from an owner that offers only those.
  - Since any client can write to the window's properties, another client
    can corrupt or replace a paste: what a paste delivers is bounded, not
    trusted.
  - The window now selects `PropertyChangeMask`, so it also wakes for its
    own and the window manager's property changes, which it ignores.
  - `Error::Unsupported` names what is missing, a window or the user's
    folders, as well as the system.
- **Alternatives considered:**
  - A blocking `get` with a timeout: simpler for callers, but it waits on
    another program and deadlocks against a window of the same process.
  - A `Clipboard` of its own with a hidden window and connection, which
    outlives windows: the main loop would wait on two descriptors, with
    more API, for nothing that needs it yet.
  - Serving and pasting Latin-1 `STRING` too: for clients that are now
    rare, at the cost of code and tests.
  - Logs in `$XDG_STATE_HOME/tidepool`, where XDG 0.8 puts logs: it
    changes the documented layout and raises whether session state moves
    too; or straight in the data folder, as Nadir keeps them.
  - Claiming with the window's latest event time: no round trip, but a
    claim with an old time fails if another client claimed since, and a
    window has no time before its first event.
- **Revisit when:** a client users need pastes only `STRING` or asks with
  `MULTIPLE`; text must outlive the window (a clipboard manager, or a
  window that closes while the app runs); a frontend needs a blocking
  paste; or the editor shows that logs belong apart from the data.

## ADR-0043 — `Debug` shows a typed or pasted text's length, never the text: `core::input::TextLength`, in `InputEvent`'s and `platform`'s `Event`'s

- **Status:** Accepted
- **Date:** 2026-11-17
- **Context:**
  - `AGENTS.md` rule 7: secrets never go into logs. Text the user types
    or pastes is often a password: into a keystore prompt (M10.3), a
    terminal (M5.4), or from a password manager.
  - `core::input::InputEvent::Text(String)` and `platform`'s
    `Event::Pasted { text }` (M2.7, ADR-0042) derived `Debug`, which
    prints the text. Nothing logs events yet, but the frontends, the main
    loop (M3.4) and crash reports (M4.9) will log what they handle, and a
    crash report can leave the machine. M2.7's security review found it;
    two skeptics split on it, since nothing leaks today, and it was left
    for a change that spans `core` and `platform`.
  - `Debug` output is no stable API: nothing parses it.
  - The user asked for this change on 2026-11-17.
- **Decision:**
  - `core::input::TextLength(&str)` shows in `Debug` as the text's length
    in bytes: `<7 bytes>`, `<1 byte>`.
  - `InputEvent` and `platform::events::Event` write `Debug` by hand:
    `Text(<7 bytes>)`, `Input(Text(<7 bytes>))` and `Pasted { selection:
    Clipboard, text: Some(<7 bytes>) }`, and every other event as a
    derived `Debug` would show it. `platform`'s private `Property`, which
    holds a paste's bytes, shows counts only.
  - A type that holds text the user typed or pasted shows it so in
    `Debug`, from now on.
- **Consequences:**
  - Logging an event with `{:?}` cannot log what was typed or pasted. A
    test's failure message shows the length instead of the text; a test
    that needs the text compares it, or prints it on purpose.
  - Key events still name their physical key (`KeyDown { key: A, .. }`),
    from which typed text can often be pieced together on a known layout.
    Keys are not redacted: keymaps and vim mode are debugged by key
    names; the user chose to keep them on 2026-11-17. A log of key events is to be kept out of release logs by the
    code that would write it.
  - `Display` is unchanged: none of these types has one.
- **Alternatives considered:**
  - A newtype for the text inside the enums: the same `Debug`, but every
    match and constructor in `platform`, the frontends and the editor
    would change.
  - Redacting in the log's sinks: the log cannot tell typed text from any
    other; `register_secret` is for secrets known in advance.
  - Leaving it until something logs events: the first such log could
    ship before anyone remembers.
- **Revisit when:** a log, trace or crash report is to record key events,
  which name the keys pressed; or a type that holds user text needs its
  text in `Debug` for a reason this ADR did not weigh.

## ADR-0044 — Golden scenes draw in each drawing crate's `tests/golden.rs` and write PAM; `cargo xtask golden` runs them with `cargo test`, compares them with QOI references, and is a step of `ci`

- **Status:** Accepted
- **Date:** 2026-11-17
- **Context:**
  - M2.4 builds the golden harness of `docs/04-quality.md` → "Golden
    frames": scenes drawn offscreen at a fixed size and scale, references
    in `tests/golden/*.qoi`, a per-scene tolerance (exact for `gfx`),
    `actual` and `diff` images in `target/golden/` on a mismatch, and
    `--bless` for the scenes named. Its `Decide first` line asks how
    `cargo xtask golden` draws the scenes.
  - The dependency matrix (`docs/01-architecture.md`) lets `tidepool-gfx`
    use only `core`, so its tests can draw but cannot read or write QOI;
    `xtask` may use only `core` and `codec`, so it can read and write QOI
    but cannot draw. `cargo xtask layers` checks dev-dependencies too.
    `font` (M2.5) and `ui` (M3.5) have the same rows as `gfx`.
  - ADR-0017 lets `xtask` start only `cargo`, with a listed set of
    children (extended by ADR-0027, ADR-0030 and ADR-0035).
  - M2.3 made `gfx`'s output bit-identical on every OS for the same draw
    calls (`docs/subsystems/rendering.md` → Invariants), and its note left
    the comparison across CI's runners to M2.4. `docs/04-quality.md` said
    goldens run on Linux CI only until M11/M12 add per-OS references for
    platform-specific scenes, and `ci` did not list `golden` among its
    later steps.
  - Nadir solved the same constraint the same way (its ADR-0017), with GL
    scenes; Tidepool's are CPU scenes, so there is no renderer to name or
    check.
  - On 2026-11-17 the user chose the recommended option of each question:
    scenes in test binaries that write PAM, compared by `xtask`; and
    `golden` as a step of `ci`, so every runner compares.
- **Decision:**
  - **Scenes are tests.** Each crate that draws has a dev-only
    integration test, `tests/golden.rs`, with one `#[test]` per scene,
    named after it (`[a-z0-9_]`, at most 64 bytes). `gfx`'s comes with
    M2.4; `font`'s with M2.5, and `ui`'s, drawn by `gui`, with M3.5. A
    scene draws at a fixed size and scale; `gfx`'s draw into a
    `gfx::Framebuffer`. M2.4 changes no matrix row: `font`'s row allows
    only `core`, so its scenes write their own coverage, unless M2.5
    decides a `font` → `gfx` dev-dependency.
  - **They write PAM only when asked.** When `TIDEPOOL_GOLDEN_DIR` names
    a directory, a scene writes what it drew there as `<scene>.pam`
    (Netpbm PAM: `DEPTH 4`, `MAXVAL 255`, `TUPLTYPE RGB_ALPHA`, rows from
    the top), holding the framebuffer's premultiplied bytes in RGBA order,
    unchanged, so the comparison is of exactly what was drawn. Unset, the
    scenes draw and write nothing, so the gate's `cargo test` still runs
    every scene and fails on a panic or a scene's own checks.
  - **`cargo xtask golden` runs them and compares.** It empties
    `target/golden/`, runs each drawing crate's scenes with `cargo test
    --package <crate> --test golden`, `TIDEPOOL_GOLDEN_DIR` naming a
    directory of its own under `target/golden/rendered/` for that crate,
    and compares each PAM with `tests/golden/<scene>.qoi`, decoded with
    `codec::qoi`. This extends ADR-0017's list of children by one cargo
    command per drawing crate, with its rules: an argv vector, the root
    as its directory, standard input closed, `CARGO_NET_OFFLINE=true`;
    the child's output goes to the terminal. The PAM reader, the
    comparison, the diff images and the QOI files are `xtask`'s.
  - **The comparison.** Each drawing crate has one tolerance, in
    `xtask`'s table of scene commands: the largest difference in a
    channel that still counts as the same, 0 for `gfx` (exact) and, from
    M2.5, 1 for `font`'s coverage. A scene passes when it has a reference
    of its size and no pixel differs by more than the tolerance; it fails
    when it has no reference, its reference is another size or does not
    decode, or a pixel differs; a reference that no scene drew fails, as
    does an entry in `tests/golden/` that is not a regular file named
    `<scene>.qoi`, and a scene name drawn by two crates. A failing scene
    gets `target/golden/<scene>.actual.qoi` and, when the sizes match,
    `<scene>.diff.qoi`: magenta where a pixel differs, the reference in
    dim gray elsewhere, opaque everywhere.
  - **`--bless <scene>...`** writes the references of the scenes named,
    and only those, from what they drew in the same run, once every scene
    command has succeeded. It needs at least one name, and fails, writing
    nothing, on a name that no scene drew. Removing a reference is done
    by hand.
  - **A step of `ci`.** `golden`, without `--bless`, is a step of `cargo
    xtask ci` right after `test`, and like it is not run once `deps`
    fails. So CI compares the shared references on Linux, macOS and
    Windows, and `cargo xtask site`, which runs the gate's steps, runs it
    too. Scenes that are specific to an OS wait for M11/M12's per-OS
    references.
- **Consequences:**
  - M2.4 touches `codec` (`qoi`), `gfx` (its scenes, tests only) and
    `xtask`, and no workflow: `ci.yml` already runs `cargo xtask ci`.
  - Every scene draws twice in `ci`: once in `test`, writing nothing, and
    once in `golden`. The test binary is already built by then.
  - The PAM writer (in each crate's `tests/golden.rs`) and the reader (in
    `xtask`) are two copies of one small format; a unit test in `xtask`
    pins what the reader accepts.
  - A translucent pixel is stored premultiplied, so an image viewer,
    which reads QOI's alpha as straight, shows it darker than it is.
    Scenes draw over an opaque background, so their images look right,
    but where one copies translucent pixels on purpose (`gfx_image`).
  - A reference is shared by every OS. A change to `gfx`'s arithmetic that
    moves one pixel fails `ci` everywhere until the reference is
    re-blessed with review (`CONTRIBUTING.md`).
  - `ci`'s summary and the demo page's gate tab gain a step, and `golden`
    is no longer listed as not yet implemented.
  - The drawing crates are found with `cargo metadata`, a child ADR-0017
    already allows: the workspace's members with a test target named
    `golden`, each needing its row and tolerance in `xtask`'s table. A
    workspace with none and no references, as in `xtask`'s fixtures,
    passes; a crate with the test and no row fails. `xtask` removes
    `TIDEPOOL_GOLDEN_DIR` from every other cargo child.
- **Alternatives considered:**
  - `gfx`, `font` and `ui` compare in `cargo test`, with a dev-dependency
    on `codec`: every `cargo test` compares, but it adds three matrix
    edges, and the comparison and diff images need a crate all three may
    use, which is more edges.
  - A dev-only binary crate that links the drawing crates and `codec`, run
    by `cargo run`, as `tidepool-bench` is: a new member, matrix row and
    README, and the task spreads past three crates.
  - A QOI encoder copied into each crate's tests, so the scenes could
    compare themselves: a second encoder to keep byte-identical.
  - Raw pixels with the size in the file name instead of PAM: a few lines
    shorter, but no check of its own, and no viewer opens it.
  - Goldens in a Linux-only CI step, as `docs/04-quality.md` had it: the
    claim that `gfx` gives the same bytes everywhere would go unchecked
    on macOS and Windows until M11/M12.
- **Revisit when:** a crate other than `xtask` needs to compare images
  in-process; one tolerance per crate is too coarse for a scene; a scene
  must differ by OS (M11/M12); or the scenes make `ci`'s `golden` step
  take more than 30 s on a CI runner.

## ADR-0045 — M2.6's first frame: the backdrop is built on the main thread once the window is exposed; `gfx` and `font` are optimized in the dev profile; the text's colors are token stand-ins until M3.2; the frame shows a line of each of the seven bundled faces

- **Status:** Accepted
- **Date:** 2026-11-17
- **Context:**
  - M2.6 opens a window, draws jabbott.dev's backdrop and a line of each
    face, and must reach the first frame within 300 ms of a cold start
    on the reference machine (`docs/00-overview.md`), checked with
    `cargo tp -- --print-startup-time`. M2.3's note left it to M2.6 to
    settle how the backdrop fits in that budget.
  - Measured on the reference machine on 2026-11-17, with a scratch
    program outside the workspace, at a load average of about 4: in a
    release build, `Window::open` took 8 to 20 ms, `bundled::load` under
    1 ms, `Backdrop::ensure` 99 ms at best at 1280 × 800 (113 to 147 ms
    under that load) and 189 ms at 1920 × 1080, about half of each the
    blurred copy, and `present` of the whole window 3 to 5 ms. COSMIC,
    through XWayland, resizes the new 1280 × 800 window to 1232 × 662
    about 1 ms after its first `Exposed`, and exposes it again.
  - `cargo tp` is `cargo run --package tidepool`, a dev build, where
    `Backdrop::ensure` took 3.9 s at 1280 × 800. With `tidepool-gfx` and
    `tidepool-font` at `opt-level = 3` in the dev profile it took 127 to
    140 ms, and the frame was presented 154 ms after the program began. A
    clean build of the two crates' tests took 7.7 s instead of 3.8 s.
  - `.claude/rules/ui-style.md` and `AGENTS.md` forbid literal colors
    outside `themes/` and tests, and the theme's tokens come with M3.2,
    which depends on M3.1. The first frame's text needs a color before
    then.
  - `docs/01-architecture.md` → "The main loop" asks that a handler that
    could take more than about 1 ms move its work to a worker. The loop
    and the shell come with M3.4.
  - On 2026-11-17 the user chose the recommended option of each of four
    questions: the backdrop on the main thread, once; `gfx` and `font`
    optimized in the dev profile; token stand-in constants; and a line of
    each of the seven faces.
- **Decision:**
  - **The backdrop.** `gui` builds the frame on the main thread when it
    has an `Exposed` to answer and its frame is not of the window's
    size, at the size the window has then, as of the events
    `wait_events` returned with the `Exposed`. Then it presents the
    damage. A resize that comes while it draws, as COSMIC's does about
    1 ms after the first `Exposed`, is drawn on the next turn, so there
    the first frame is drawn twice. A later resize rebuilds it the same
    way. `gfx` is unchanged: no threads, and the blurred copy
    is built with the base, as `Backdrop::ensure` does.
  - **The dev profile.** The workspace's `Cargo.toml` sets `opt-level =
    3` for `tidepool-gfx` and `tidepool-font` in `[profile.dev.package]`,
    keeping the dev profile's debug assertions, overflow checks and
    debug info, so `cargo tp` reaches its first frame within the budget.
    `docs/05-release.md` → "Cargo profiles" lists it. The budget is also
    checked on a release build.
  - **Colors until M3.2.** `gui` has one constant for each token its
    frame uses, `text` (`#eef2f3`) and `text-3` (`#7d898e`), named for
    the token and citing `docs/subsystems/ui-and-theme.md` → Tokens, in
    one module, as `gui`'s only literal colors outside its tests.
    M3.2's theme replaces them. The backdrop's colors stay
    `gfx::backdrop::BackdropStyle::jabbott_dev()`'s, which M2.3 made.
  - **What it shows.** Over the backdrop, one line in each bundled face:
    Saira 400, 500, 600 and 700 and JetBrains Mono 400, 400 italic and
    600. Each line names its face in `text-3`, then a sample in `text`.
    Sizes and tracking are from the typography table: Saira's chrome is
    uppercase and tracked, and Saira 400's and JetBrains Mono's samples
    are as written.
  - **The startup time.** `--print-startup-time` prints, on standard
    output, the time from the start of `main` to the return of the first
    `present`, and the program runs on until its window is closed. The
    time before `main` (the exec, the loader and Rust's start-up) is not
    in it, so M2.6's check measures it separately.
- **Consequences:**
  - The default window's first frame takes about 115 to 150 ms in a
    release build on the reference machine, and a full-screen 1920 × 1080
    one about 210 ms. A window of 2560 × 1440 or more, or one at scale 2
    of that size, would miss the budget: its backdrop alone takes 328 to
    772 ms (M2.3's notes). The reference machine's panel is 1920 × 1080.
  - Until M3.4, a resize stops the main thread for 50 to 250 ms while
    the backdrop is rebuilt, against `docs/01-architecture.md`'s rule of
    about 1 ms a handler. M3.4's loop moves that work off the main
    thread, or makes it fast enough; its task carries a note.
  - `gfx`'s and `font`'s tests, golden scenes included, run optimized
    in `cargo test`, which makes them faster and their clean build about
    4 s slower, and stepping through them in a debugger shows less.
    Their bytes do not change: Rust contracts no floating-point
    operations at any `opt-level`, and `cargo xtask golden` compares the
    scenes with the same references. The `release`, `xtask`, `fuzz` and
    `bench` builds are unchanged.
  - Two literal colors live in `gui` until M3.2; that task's note says to
    remove them. `.claude/rules/ui-style.md` names the exception.
- **Alternatives considered:**
  - Building the backdrop on several threads inside `gfx`, the same bytes
    4 to 6 times faster at any size: `gfx` would spawn threads, which it
    does not today, with more code and review than the task needs.
  - Presenting the flat `bg` and the text first, then the backdrop from a
    worker: a first frame in about 15 ms, but the backdrop pops in, and
    the first frame would not show it.
  - Building the blurred copy only when first asked for: half the cost,
    but a change to `gfx`'s API for a copy nothing draws before M3.5.
  - Checking the budget on a release build only: `cargo tp` would take
    about 4 s to show its first frame.
  - Making `cargo tp` a release build: every run would pay for thin LTO
    and one codegen unit across the whole binary.
  - Writing `themes/tidepool-dark.toml` now: part of M3.2, which depends
    on M3.1.
  - One line per family: Saira's 500 and 700 and JetBrains Mono's italic
    and 600 would go unseen.
- **Revisit when:** the first frame takes more than 250 ms on the
  reference machine, at its default size or full screen; the reference
  machine's panel changes; M3.4's loop handles resizes; or M3.2's theme
  lands.

## ADR-0046 — M3.1's ui tree: widgets live in the tree's nodes, which tracks their interaction state and routes events up through their ancestors; draw lists carry resolved colors

- **Status:** Accepted
- **Date:** 2026-11-17
- **Context:**
  - M3.1 builds `tidepool-ui`'s `tree`, `layout`, `focus`, `input`,
    `metrics`, `draw` and `a11y` (`docs/subsystems/ui-and-theme.md`).
    The spec calls the tree a "retained widget tree" and has `input`
    route events "to the focused node and its ancestors". It does not
    say who runs a widget's code, or what color a draw-list command
    carries.
  - Later tasks build on both answers. M3.6's controls need golden
    frames of each widget at rest, hover, focus, active and disabled.
    M3.2's theme gives tokens values. `gui` paints the draw list with
    `gfx` (M3.5), and `tui` maps it onto cells, with a 256-color
    fallback for each token (M7.1). The editor view (M4.1) and its
    panels keep their state in `editor` on the main thread
    (`docs/01-architecture.md` → "Threading model").
  - On 2026-11-17 the user chose the recommended option of each of two
    questions: widgets in the tree's nodes, and resolved colors.
- **Decision:**
  - **Widgets in nodes.** Each node of `ui::tree::Tree` may own one
    `Box<dyn Widget>`, which measures the node's content, paints it into
    a draw list, and handles the events routed to it. The tree tracks
    each node's interaction state, hovered, pressed, focused, focus
    within and focus-visible, and disabled, so a widget paints from its
    own data and that state.
  - **Routing.** Key and text events go to the focused node, and pointer
    events to the node under the pointer (or the one a press captured),
    then bubble up through the node's ancestors until a widget handles
    one. A handler may queue actions for the owner (an activation, a
    change), ask for focus, and ask for a repaint or a relayout. What no
    widget handles comes back to the owner (`editor`, `app`), after the
    tree's own defaults: Tab moves focus, and the wheel scrolls.
  - **Resolved colors.** Draw-list commands carry
    `tidepool_core::Color`, straight-alpha RGBA. Widgets ask the theme
    for a token's value when they paint (M3.2). `gui` blends it as it
    is; `tui` composites a translucent color over the cell below it,
    which gives the spec's solid values over `bg`, and finds its
    256-color index from the theme's table (M7.1).
- **Consequences:**
  - M3.6's controls are plain structs that implement `Widget`; their
    states come from the tree, not from each control.
  - A widget whose data lives in `editor`, such as the editor view, is
    handed what it paints (a rope snapshot, highlights) by its owner,
    through the tree, and reports what it cannot handle as actions or
    unhandled events. The tree is reached only from the main thread.
  - A token whose value changes (a theme reload) needs every node
    repainted; the tree has a call for that.
  - The draw list does not depend on M3.2's token set, and colors that
    are not tokens (the syntax palette, images) need nothing extra.
    `tui`'s 256-color index for a translucent token comes from its
    composited value, so it relies on the theme's table naming that
    value.
- **Alternatives considered:**
  - Data-only nodes, with the owner dispatching each route and setting
    each node's draw list: no trait objects and all state in one place,
    but every widget's behavior split between a builder and the owner's
    dispatcher, and the widget layer left for M3.6 to invent.
  - Token references in the draw list, which frontends resolve through
    the theme: `tui` would get the spec's 256-color index exactly, but
    the draw list would depend on M3.2's tokens, every frontend would
    hold the theme, and colors that are not tokens would need a second
    kind of paint.
- **Revisit when:** a widget cannot be written without reaching state
  outside the tree on its own; a frame's paint shows up as more than a
  millisecond in the keystroke-latency suite; or `tui`'s 256-color
  fallback shows a token in the wrong index.

## ADR-0047 — M3.2's theme: `ui` reads theme files with `codec::toml`, a new edge of the matrix; a theme file lists the pairs it uses for text, which `cargo xtask theme` checks

- **Status:** Accepted
- **Date:** 2026-11-18
- **Context:**
  - M3.2 writes `themes/tidepool-dark.toml` with the token table of
    `docs/subsystems/ui-and-theme.md`, builds `ui`'s `theme` module, and
    adds `cargo xtask theme`, which reproduces the spec's contrast table
    and fails when a token change breaks WCAG AA. Themes are TOML, with a
    version key (ADR-0013).
  - `tidepool-ui`'s row of the dependency matrix allowed only `core`, so
    `ui` could not read a TOML file. `tidepool-tui`'s row has no `codec`
    either; `tidepool-gui`'s has `codec` and `ui`. `xtask`'s row is
    `core` and `codec`, so the check cannot use `ui`.
  - The spec's contrast table grades every text color on four surfaces,
    pairs that are never used included (the comment color on `slate`,
    2.96:1). Its rules say which pairs are used: no `text-3` on `slate`,
    the comment color only on `editor-bg`, `#111111` on `amber` and
    `#071012` on `teal`, and `text` on the editor's selection. The check
    has to know which pairs are used, and at which size.
  - `core::color` keeps alpha in 8 bits and composites premultiplied
    channels, each rounded. Composited that way over `bg`, `panel` is
    `#0e1213`, `line` `#1e1f20`, `teal-wash` `#132021` and `bar`
    `#191e21`; the spec's solid values, `#0f1113`, `#1f1f20`, `#131f20`
    and `#191e20`, were composited with the alphas exactly. Only
    `line-2`'s is the same both ways. `text` on `#0e1213` is 16.71:1, not
    the spec's 16.79.
  - On 2026-11-18 the user chose the recommended option of each of two
    questions: add `codec` to `ui`'s row, and list the pairs in the theme
    file.
- **Decision:**
  - **The matrix.** `tidepool-ui`'s row is `core`, `codec`. `ui::theme`
    parses a theme file with `codec::toml`, taking `codec::Limits`, and
    bundles `themes/tidepool-dark.toml` with `include_str!`. `gui` now,
    and `tui` from M7.1, take their theme from `ui`. `ui` still has no
    `unsafe`, OS calls, pixels or fonts.
  - **The file**, version 1: `version = 1` and `name`; `[colors]`, each
    token an inline table with `value` (`core::color`'s syntax), `solid`
    (only for a translucent value: the value composited over `bg`) and
    `ansi` (a 256-color index), the last two optional; `[sizes]` with
    `cut`; and `[fonts]` with `font-ui` and `font-mono`. The token names
    are the spec's. Three colors that the spec's rules name join its
    table as tokens: `on-amber` (`#111111`), `on-teal` (`#071012`) and
    `comment` (`#6f7d82`).
  - **The pairs.** `[contrast]` lists the text colors (`text`) and the
    surfaces (`on`) of the table the check prints, and in
    `[[contrast.use]]` each pair the theme uses for text: a `text`
    color, the surfaces it is used `on`, a `size`, `normal` (4.5:1) or
    `large` (3:1, also for UI glyphs), and an optional `over`, what a
    translucent surface is composited over (`bg` when not given), so
    that `text` on `teal-glow` over `editor-bg` is the editor's
    selection, `#275152`. `ui` reads only that `[contrast]` is a table.
  - **The check.** `cargo xtask theme` reads every `themes/*.toml` with
    `codec::toml` and its colors with `core::color`, and does not use
    `ui`, whose reader a test of `ui` runs on the bundled file. It
    computes WCAG 2.x contrast: each channel linearized
    (`c ≤ 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055)^2.4`, the same as
    WCAG's 0.03928 for every 8-bit value), relative luminance
    `0.2126 R + 0.7152 G + 0.0722 B`, and `(L1 + 0.05) / (L2 + 0.05)`.
    A translucent surface over `bg` is its `solid` value when the file
    gives one, as the table's `(solid)` column says; otherwise a
    translucent color is composited as `gui` blends it, with
    `core::color`'s source-over: a surface over its `over`, a text color
    over its surface. It fails when a used pair is below its minimum,
    unrounded; when a name in `[contrast]` is no color; when a surface is
    composited over a translucent color; and when a `solid` value is
    translucent, given for an opaque value, or more than one level a
    channel from its value over `bg` as `core` composites it (the four
    cases above). A color whose entry does not read has its one
    violation, and what names it none more. It prints the
    table as Markdown, two decimals, a pair from 3 to 4.5 marked
    `(large only)` and one below 3 `(fails)`, and a test compares that
    table byte for byte with the spec's. It is the last step of `ci`.
  - **The reader.** `Theme::parse` refuses a missing or unknown key or
    token, a wrong type, a color that does not parse, a `solid` for an
    opaque value, an `ansi` out of 0–255, a `cut` that is not finite and
    from 0 to 64, a blank or multi-line name or font, and a version but
    1, naming the key and, unless it is missing, its line, a name that is
    not a bare key quoted
    in the path. It never panics. A property test of mutated files and a
    fuzz target of its own, `theme` (ADR-0027), check that, with seeds in
    `fuzz/corpus/theme/` and Tidepool's themes read in place, so
    `themes/` is `-text` in `.gitattributes` as every seed directory is.
  - **`gui`'s stand-ins** for `text` and `text-3` (ADR-0045) go: `gui`
    depends on `ui`, as its row allows, and takes the two colors from
    `Theme::tidepool_dark()`.
  - **What waits for the controls.** The component styles derived from
    tokens, and how a widget reaches the theme when it paints, come with
    the controls that use them (M3.6, M3.3).
- **Consequences:**
  - Building or testing `ui` builds `codec`, which `gui` and `app` build
    anyway.
  - Two readers parse the same file: `ui`'s, of every token, and
    `xtask`'s, of the colors and the pairs. A test on each side reads the
    real file.
  - A user theme, once Tidepool loads one, carries its own pairs, and
    `cargo xtask theme` checks only the files in `themes/`; `ui` does not
    check contrast when it loads a theme.
  - The spec's token table gains three rows, and its contrast table is
    what the check prints. The solid values stay the spec's, which the
    terminal UI uses; `gui` blends the translucent values themselves, one
    level away in a channel or two.
  - `on-amber`, `on-teal` and `comment` have no 256-color index, as
    `teal-glow` has none; `tui` finds them with M7.1.
  - `.claude/rules/ui-style.md` and `AGENTS.md` lose the exception for
    `gui`'s stand-ins.
- **Alternatives considered:**
  - `ui` takes entries a caller has parsed, the matrix unchanged: `gui`
    would read the TOML, and `tui`, with no `codec`, would need `app` to
    hand it a theme.
  - The values compiled into `ui` as constants, with a test in `gui`
    that the file matches: every value in two places, and a user theme
    would still need a reader.
  - The pairs hard-coded in `xtask`: a simpler file, but a theme could
    not say which pairs it uses, and the rules would live in the spec
    and in `xtask`.
  - The contrast in `core::color`, for `ui` and `xtask` both: no runtime
    caller needs it yet.
  - `xtask` running a test of `ui` that computes the contrast: a new
    cargo child (ADR-0017) for what `xtask` can read itself.
- **Revisit when:** Tidepool loads a user's theme (then `ui` may check
  contrast when it loads one, and the formula may move to `core`); a
  widget uses a pair the file does not list; a second theme ships in
  `themes/`; or jabbott.dev's tokens change (ADR-0004).

## ADR-0048 — M3.5's painter: `gui` paints `ui`'s frames with `gfx` and `font` into the damage alone; icons are outlines registered with it, rasterized by `font`; images are registered and scaled bilinearly

- **Status:** Accepted
- **Date:** 2026-11-18
- **Context:**
  - M3.5 has `gui` paint every `ui::draw` command with `gfx` and `font`,
    implement `ui`'s `TextMetrics` with `font::layout`, and draw `ui`
    scenes for `cargo xtask golden`: one for each command at scale 1 and
    2, and a frame that changes only the pixels inside its damage.
  - Commands are in logical units, `f32`, and carry straight-alpha
    colors (ADR-0046). `gfx` draws crisp rects, borders and brackets in
    whole device pixels, and anti-aliased polygons, lines, cut corners
    and pills; `font` sets text in device pixels, sizes in 1/64 px, the
    pen's x to a quarter pixel and the baseline on a whole pixel.
  - `ui`'s damage is logical rects, at most 32, from each changed
    node's painted bounds: the union of its commands' `bounds`, cut to
    its clipping ancestors' bounds and the window. `ui`'s `draw` docs
    left `gui` to grow each rect by the reach of its anti-aliasing, a
    device pixel. `ui`'s rows and columns place a node's next sibling at
    the `f32` sum of its position and size; its grid placed column `k`
    at the area's left plus `k` times the column's width and the gap.
  - `gfx` fills a line, a polygon and a cut-corner rect with a cut as a
    path, summing each pixel's coverage across the part of the path
    inside the clip, from that part's corner: where the clip's edges
    fall can move a pixel's coverage by one level.
  - No roadmap task builds the icon set that numbers `IconId`s (M3.1's
    note); `docs/01-architecture.md` plans `assets/icons` as hand-made,
    SVG-like path data. An `ImageId` is "a handle the frontend
    resolves".
  - `font::outline` fills quadratic contours, holes winding the other
    way, by exact-area accumulation, the same on every CPU, within
    `font::Limits`, and has a fuzz target (M2.8). `gfx::raster::polygon`
    fills one path: contours joined by bridge edges cancel exactly only
    while no bridge crosses a side of the area it accumulates, which
    depends on the clip.
  - On 2026-11-18 the user chose the recommended option of each of two
    questions: vector icons registered with the painter, and images
    registered with it and scaled bilinearly.
- **Decision:**
  - **The painter.** `gui::paint::Painter` holds the bundled faces, a
    glyph atlas 1,024 px a side, and the icons and images registered with
    it. `Painter::paint(target, base, frame, scale)` makes each damage
    rect device pixels, rounded out to whole pixels, merges them as
    `gfx::damage::Damage` does (at most 8, none overlapping), and cuts
    them to the target and the base, which lies at the target's top-left.
    In each it copies the base, then draws the whole list clipped to the
    rect. It returns those rects, the only pixels it touched, to present.
  - **Geometry.** Logical units times the scale. A rect's edges are each
    rounded to the nearest device pixel, its right and bottom edges summed
    in `f32` as `ui` places the next sibling, so neighbours share an edge
    at any scale; `ui`'s grid places each column at the sum of the one
    before, as its rows already were, so that its cells do too; a border's width and a bracket's thickness are snapped as
    CSS snaps a border width (under one device pixel, one; above,
    floored); a bracket's arm is rounded. Lines, the cut of a cut corner
    and a pill's ends stay anti-aliased; a line, and a cut-corner rect
    with a cut, is filled one 64 px tile of a grid fixed in device space
    at a time, so that where a damage rect's edges fall cannot move its
    coverage: a tile it may cover in part is a framebuffer of its own, at
    most 64 px a side, composited into the damage; a tile a line does not
    come near is skipped, and one a cut-corner rect covers whole is
    filled. A text's size is times the
    scale, its pen's x split into a whole pixel and a quarter, its
    baseline rounded to a whole pixel.
  - **Clips and the damage.** A clip's rect is rounded as a rect is.
    Each command's ink is also clipped to its own `bounds`, cut to the
    list's clips and rounded out to whole device pixels, which is what
    `ui` damages when the command changes: so a frame touches only
    pixels inside its damage, no anti-aliasing reaches past it, which is
    therefore not grown, and painting the damage alone gives what
    painting the whole frame gives. `ui` cannot know that registering an
    icon or image changed what a command draws: the caller damages the
    nodes that draw it.
  - **Layers.** A layer is a framebuffer made when a command first inks
    inside it, covering that ink, grown to hold what inks after, by at
    least its width or height each way it must and never past the clip it
    was pushed in, and composited at `round(opacity × 255)` where it is popped;
    an opacity of 1 draws straight through and 0 draws nothing. At most 8
    nest; deeper, a layer's commands draw into the layer around it. A pop
    that ends no push of its kind is ignored and pushes left open are
    closed at the end, so any list paints, not only `Tree::frame`'s.
  - **Text metrics.** `gui::metrics::FontMetrics` implements
    `TextMetrics` with `font::layout` at the scale it is made for, in
    logical units: an advance is the line's pen, ascent and descent the
    face's `hhea`, and a line's height its size times its line height.
    A style takes the bundled face CSS's font matching would: italic
    before weight (JetBrains Mono Italic at any weight), then the
    nearest weight (500 → 400, 700 → 600 where the family lacks it);
    Saira has no italic, and none is synthesized. A text whose size
    `font` cannot set (over 2,048 device px per em, or under 1/128)
    measures 0 wide with no ascent or descent, keeps its line's height,
    and draws nothing. `Painter::metrics` gives the metrics to pass to
    `Tree::frame`.
  - **Icons.** `gui::icon::Icon`: contours of `font`'s `OutlinePoint`s,
    on and off the curve as in TrueType, in a square viewbox, y growing
    down as in SVG, the viewbox's side at least 1/65,536, every point
    inside the viewbox, holes winding the other way. `Painter::set_icon` registers one for an `IconId`;
    `Command::Icon` rasterizes it with `font::outline::rasterize` at the
    rect's device size, scaled uniformly to fit, its far edge on the last
    pixel, and centred on whole pixels, clipped to the rect, and blends
    the coverage in its color. `GuiError::Icon` refuses a bad viewbox,
    point or contour end.
    An id with no icon draws a hollow box a device pixel wide, as `font`
    draws a `.notdef`; an icon beyond `font`'s limits (4,096 px a side)
    draws nothing.
  - **Images.** `Painter::set_image` registers a premultiplied
    `gfx::Framebuffer` for an `ImageId`; `Command::Image` draws it scaled
    to the rounded rect with `gfx::image::blit_scaled`'s bilinear filter.
    An id with no image draws nothing.
  - **Golden scenes.** `crates/gui/tests/golden.rs` paints `ui` trees
    over the theme's `bg`: a scene named `ui_*` for each command, clips
    and layers too, at scale 1 and 2, and one at 1.5. `SCENES` gains
    `tidepool-gui` with a tolerance of 0: its pixels are `gfx`'s integer
    blending of `font`'s coverage, the same on every OS.
  - **The window** still shows the first frame (M2.6); painting `ui`'s
    frames there is the shell's (M3.4).
- **Consequences:**
  - Neither `gfx` nor `font` changes, and `gui` gains no matrix edge.
    `ui`'s grid places its columns by sum, which moves a cell's edge by
    a few ulps at most, and changes no test of `ui`.
  - A line or cut corner costs a framebuffer of at most 64 px a side,
    allocated and composited, for each tile of a damage rect that it may
    cover in part.
  - A text whose line reaches a damage rect's rows, starting left of its
    right edge, is laid out to find its bounds, in each such rect; an
    icon is rasterized each time it is drawn; a glyph over half the
    atlas's side (512 px) is rasterized each time, uncached. Caches come
    when a profile asks for them.
  - A glyph or icon that cannot be rasterized draws nothing; only a
    framebuffer that cannot be allocated, a layer's or a path tile's,
    fails `paint`, leaving its damage partly painted, for the caller to repaint whole (`Tree::invalidate_all`).
  - The painter paints only where both the target and the base are.
  - The icon set's file format, and who registers its icons, are the
    task's that builds it.
- **Alternatives considered:**
  - Coverage masks registered per icon, scaled bilinearly: soft when
    scaled, and a path-based icon set would need a rasterizer of its own
    to make them.
  - A placeholder box for every icon until the icon set exists: icons not
    really painted.
  - Icons filled with `gfx::raster::polygon`, contours joined by bridge
    edges: exact only while no bridge crosses the clip's sides, so a
    partial repaint could differ from a whole one; or a multi-contour
    polygon in `gfx`: a change to `gfx` for what `font` already does,
    curves included.
  - Nearest filtering for images: blocky when enlarged.
  - Growing the damage by a device pixel without clipping each command
    to its bounds, as `ui`'s docs had it: ink a clipping ancestor cuts
    off, which `ui` damages nothing for, could be left stale; and with
    the clip to bounds, the growth only repaints unchanged pixels.
  - A layer covering the whole clip it is pushed in: a full paint of a
    2560 × 1600 window holding 12 small faded nodes took 328 ms in a
    release build, against about 2 ms once each layer covers its ink.
  - Rect edges summed in `f64`: neighbours `ui` placed left seams or
    overlaps of a device pixel, 317 of them over row widths 100 to 1,999
    at scale 1 with 2 to 7 equal fills. Leaving `ui`'s grid as it was: a
    grid of 12 equal cells 121 units wide left column 60 unpainted at
    scale 1.
  - A layer grown to just what inks: a faded column of 100 rows drawing
    full-width rules reallocated and copied its layer once a row, 118 ms
    a full paint.
  - Making `gfx`'s path fill sum from a corner its clip does not move: a
    change to `gfx`, and that corner is what bounds the work for a path
    reaching far outside the window. Accepting a level's difference at
    anti-aliased edges: painting the damage would no longer be painting
    the whole frame, and the property that checks it would need a
    tolerance.
  - A golden tolerance of 1, as `font`'s: nothing here rounds differently
    on different CPUs.
- **Revisit when:** a task builds the icon set; a profile shows text
  layout or icon rasterizing in a frame's cost; a widget nests more than
  8 layers; or the shell (M3.4) needs the backdrop's blurred copy under a
  translucent panel, for which no command exists.

## ADR-0049 — M3.6's controls: the tree holds the theme; the site's component colors become tokens; `ui` gains `text` for grapheme editing; pressed and disabled looks, and no blurred glows

- **Status:** Accepted; its buttons' look is superseded by ADR-0058 (each kind a tile of jabbott.dev's header, at 30 and 24 px high)
- **Date:** 2026-11-18
- **Context:**
  - M3.6 builds `tidepool-ui`'s controls from the spec's Components
    table: buttons (ghost, teal, amber with cut corners, slate), chips, a
    text input, the search field, a scrollbar, the focus outline, the
    status dot, the section title, eyebrow, kicker and breadcrumbs, with
    golden frames of each in each state (rest, hover, focus, active,
    disabled) at scale 1 and 2, and a role and a name for each in the
    accessibility tree.
  - ADR-0047 left to the controls how a widget reaches the theme when it
    paints, and the component styles derived from its tokens. ADR-0046
    has widgets paint resolved colors from the tree's state, and promised
    a call that repaints every node when a token's value changes.
  - jabbott.dev's stylesheet (`assets/css/style.css`) paints its
    components with colors that are not among the spec's tokens: the
    ghost button's fill, white at 3%; the teal button's border, teal at
    55%, which is also a chip's hover border; the teal button's hover
    fill, teal at 20%; the slate button's hover fill, `#34444a`; the
    search field's focus ring, teal at 15%; and the status dot's halo,
    green at 16%. It has no pressed (`:active`) or disabled styles, no
    plain text input and no scrollbar style, and its glows are blurred
    `box-shadow`s (the ghost button's inset glow, the teal button's hover
    glow, the status dot's soft glow), which no `ui::draw` command paints.
  - Moving a caret or deleting by Unicode scalar value splits a grapheme
    cluster, such as an emoji with a skin tone. `tidepool-text`, whose row
    of the matrix is `core` alone, has extended grapheme cluster
    boundaries on a `&str` (`text::pos::grapheme`, M1.1); `ui`'s row was
    `core`, `codec`.
  - A widget's event handler gets no `TextMetrics`; `Tree::handle` takes
    only the event, and 75 calls in the repository use it.
  - On 2026-11-18 the user chose the recommended option of each of four
    questions: the tree holds the theme; the site's component colors
    become tokens; `ui` gains `text`; pressed and disabled looks, and no
    blurred glows.
- **Decision:**
  - **The tree holds the theme.** `Tree` holds an `Arc<Theme>`, by
    default the bundled `tidepool-dark`, parsed once for the process
    (`Theme::bundled`). `PaintContext::theme` gives it to a widget as it
    paints; `Tree::theme` reads it, and `Tree::set_theme` replaces it,
    lays the tree out again and repaints every node, damaging the whole
    window. `Tree::frame`, `Tree::handle` and `Widget::measure` do not
    change: sizes do not come from the theme.
  - **Component tokens.** The theme file gains eight color tokens, all
    required, and the spec's token table eight rows; the format stays
    version 1, since `themes/tidepool-dark.toml` is the only theme file
    and Tidepool loads no user theme yet:
    `ghost` `rgba(255,255,255,0.03)` (the ghost button's fill),
    `teal-line` `rgba(92,203,203,0.55)` (the teal button's border, a
    hovered chip's or field's border), `teal-fill`
    `rgba(92,203,203,0.20)` (the teal button's hover fill), `slate-hi`
    `#34444a` (the slate button's hover fill, a pressed chip's fill),
    `teal-ring` `rgba(92,203,203,0.15)` (a focused field's 3 px ring),
    and the status dot's halos at the site's 16%: `green-halo`
    `rgba(61,220,151,0.16)`, `amber-halo` `rgba(242,194,0,0.16)` and
    `error-halo` `rgba(255,138,128,0.16)`. Each translucent one has its
    `solid` value over `bg` and a 256-color index. `[[contrast.use]]`
    gains every pair the controls set text in that it did not list, so
    `cargo xtask theme` checks them; the printed contrast table does not
    change.
  - **Sizes stay constants** in `ui::widgets`, from the spec's
    Typography and Components tables (the IDE's denser scale): buttons
    30 and 24 high, labels in Saira 12 px 600, uppercase, tracked
    0.10em (chips 0.08em), chips 24 high, fields 30 high in Saira 13 px
    500, the focus outline 2 px wide 3 px outside the bounds, the status
    dot 8 px with a 3 px halo; `cut` comes from the theme.
  - **`ui` gains `text`.** `tidepool-ui`'s row is `core`, `codec`,
    `text`. The text input and the search field keep one line of text as
    a `String` and move and delete by extended grapheme cluster with
    `text::pos::grapheme`: typing and `Text` events insert (control
    characters dropped, line breaks and tabs made spaces, at most
    `MAX_INPUT_BYTES`), Left, Right, Home and End move, with Shift they
    select, Backspace and Delete delete, Ctrl+A selects all, Enter emits
    `Submit` and Escape `Dismiss`; clipboard keys go to the owner, which
    holds the clipboard. A click or a drag places the caret by the
    caret stops of the last paint: a widget may keep what it measured as
    it painted (in a `Cell` or `RefCell`), since its handler has no
    metrics. A secret field paints a bullet a grapheme and keeps its
    text out of its semantics and `Debug` (ADR-0043).
  - **Activation.** A button, a chip or a link is activated by a click,
    the release of a primary press it captured while the pointer is over
    it (on the hit path, so not where a clip or a node above hides it);
    by Enter going down, not repeating; or by Space coming up after it
    went down on the
    control, as a browser's button is, so that the space Space types,
    which comes between, is the control's whatever the owner does on the
    activation. Space's activation is called off if, while it is held,
    keyboard focus moves or the window loses it (which the tree counts,
    `EventContext::focus_moves`, as a widget sees no focus leave it),
    another key but a modifier goes down on it, or a primary press lands
    on it.
  - **Controls give themselves semantics.** `ui::widgets::Control` is a
    `Widget` that says its `Semantics`, `Style` and whether it takes
    focus, and builds its `Node`; `widgets::update` changes a control in
    the tree and sets its semantics again. A handler sets its node's
    semantics through `EventContext::set_semantics`, applied when it
    returns as `Tree::set_semantics` is, so a field's value and a chip's
    checked state follow it.
  - **States.** A control paints from its node's `NodeState`:
    - *hover*: the site's `:hover`;
    - *pressed* (the task's "active"): the hover look with the fill one
      step stronger: ghost `teal-wash`, teal `teal-glow`, a chip
      `slate-hi`; where the palette has no stronger fill, a rim: a
      slate button gains a `teal-line` border, and an amber button, or a
      selected chip, keeps its rest fill inside a 2 px rim of its hover
      fill; a link's text turns `teal`;
    - *focus*: the 2 px `teal` outline 3 px outside the bounds when focus
      shows (`:focus-visible`); a field shows a `teal` border and its
      3 px `teal-ring` whenever it has focus, and no outline, as the
      site's `.search input:focus`;
    - *disabled*: the rest look in a layer at 40% opacity, with no hover
      or pressed look. WCAG 2.x exempts inactive controls from its
      contrast minimums, so no disabled pair is listed.
    The site has no plain text input or scrollbar: a text input is the
    search field's `slate` as a rect; a scrollbar has no track and a
    `line-2` thumb at rest, a `line` track and a `teal-glow` thumb when
    hovered, and a `teal` thumb when pressed.
    A control that takes no focus (the status dot, the titles, a
    breadcrumb that is the current page, the scrollbar) paints the same
    with focus elsewhere; the solid rings, the field's focus ring and the
    status dot's halo, are translucent pills or rects behind the shape.
  - **No blurred glows.** The ghost button's inset glow, the teal
    button's hover glow and the status dot's soft glow are left out;
    `ui::draw` gains no command.
  - **Golden scenes.** Each control is a scene of `tidepool-gui`'s
    `golden` test target (ADR-0044), in a module of it,
    `tests/controls/mod.rs`: a grid of cells, a row for each variant and
    a column for each state, each cell its own tree put in that state by
    real events (a pointer move, Tab, a press without its release) or
    `Tree::set_enabled`, painted by `Painter` and copied into the scene,
    at scale 1 and 2.
- **Consequences:**
  - The theme's token set grows from 26 to 34; a theme file without the
    eight is refused, naming the first missing key. The fuzz target's
    seeds that are whole themes gain them.
  - Building `ui` builds `text`; `gui`, and so `app`, build it through
    `ui`, and `editor` and `tui` will when they depend on `ui` (M4.1,
    M7.1).
  - A theme reload is `Tree::set_theme`; widgets never hold a theme.
  - The controls' look differs from the site's where it had glows, and
    where the site had no style (pressed, disabled, the plain text input,
    the scrollbar), it is this ADR's.
  - Placing a caret with the pointer uses what the last paint measured,
    so a click before the first frame puts the caret at the end; the
    editor view (M4.1) faces the same lack of metrics in handlers and
    may revisit it.
  - Fields never blink their caret, as motion is opt-in and an idle tree
    damages nothing.
- **Alternatives considered:**
  - Each control holding an `Arc<Theme>`: no change to the tree, but a
    theme reload means the owner rebuilds or updates every control.
  - `Tree::frame` taking the theme: every caller changes, and `measure`
    still cannot see it.
  - The site's extra colors as literal alphas of tokens in code: no
    format change, but a theme could not restyle them, and code would
    hold literal alphas. Using the nearest existing tokens: the controls
    drift from the site.
  - Sizes in the theme's `[sizes]`: every theme would have to carry the
    spec's type scale.
  - Moving and deleting by `char`: no matrix change, but Backspace splits
    a grapheme cluster.
  - `Tree::handle` taking `TextMetrics`: exact caret placement at any
    time, but 75 calls change, and the editor view's needs are not known
    yet.
  - A blurred-glow draw command: closer to the site, but a new command
    for `gui`'s painter, its goldens and `tui`.
- **Revisit when:** Tidepool loads a user's theme (then missing component
  tokens may default from the others); the editor view (M4.1) needs
  metrics in its handlers; a control needs a glow to read as the site's;
  or jabbott.dev gains pressed, disabled or input styles (ADR-0004).

## ADR-0050 — `platform` gives `XOpenDisplay` `unix/:N`, not `unix:N`, since libxcb 1.16 and later read `unix:N` as a socket path; the `DISPLAY` values accepted are unchanged

- **Status:** Accepted
- **Date:** 2026-11-20
- **Context:**
  - ADR-0039 has `platform` rewrite `DISPLAY=:N` to `unix:N`, so that
    libxcb never falls back to TCP, as measured with libxcb 1.15.
  - Every Linux CI run since M2.9 put the gate under `xvfb-run -a`
    (2026-11-17 to 2026-11-18, ten runs) failed its window tests with
    `cannot connect to the X server at unix:99`: the first six every one
    of `platform`'s that ran (7, then 28), and the last four `gui`'s one,
    where `cargo test` stopped before `platform`'s ran. GitHub's `ubuntu-latest`
    is now `ubuntu-26.04` (image 20261111.196.1), which installs Ubuntu
    resolute's libxcb1 1.17.0-2ubuntu1; this machine (Pop!_OS 24.04) has
    1.15-1ubuntu2, and the same tests pass here under `xvfb-run -a`.
  - libxcb 1.16 (upstream commit 09525553, "DISPLAY starting with / or
    unix: is always a socket path") sends any name that starts with
    `unix:` or `/` to `_xcb_parse_display_path_to_socket`, with no
    fallback (`src/xcb_util.c` of the 1.17.0 tarball resolute builds,
    SHA-256 `2c69287424c9e2128cb47ffe92171e10417041ec2963bceafb65cb3fcf8f0b85`;
    Ubuntu's diff changes no file under `src/`). For `unix:99` it calls
    `stat("99")` in the working directory: with no such file and no
    `.[1-9]` screen suffix the parse fails, and libX11's `_XConnectXCB`
    returns before any socket is opened, so `XOpenDisplay` returns null.
    A socket file named `99` there would be taken as display 0. Upstream
    issue 73 ("libxcb-1.16 broke numbered unix DISPLAY sockets") has been
    open since 2023-10-29. In 1.15 that parse exists only under
    `HAVE_LAUNCHD` (macOS).
  - The same source reads `unix/:N` as the protocol `unix`, no host and
    display N. `_xcb_open` goes to TCP only when the protocol is not
    `unix`, and falls back to TCP only when there is no protocol, in
    1.15 and 1.17.0 alike, so `unix/:N` tries the abstract and then the
    filesystem socket of display N and nothing else. The cookie is looked
    up for display N (`get_authptr`: `FamilyLocal`, the host name, N),
    as `xvfb-run`'s `xauth add :N` writes it.
- **Decision:**
  - `display::display_name` gives Xlib `unix/:N` and `unix/:N.S` for
    `:N`, `:N.S`, `unix:N` and `unix:N.S`.
  - The values accepted are ADR-0039's: everything else is refused as
    before, `unix/…` included. `unix/:N` is the spelling Tidepool gives
    Xlib, not one `DISPLAY` may use.
  - The rest of ADR-0039 holds: the X connection is rule 8's one
    exception, over a local Unix socket only, never TCP.
- **Consequences:**
  - The GUI opens a window with libxcb 1.16 and later (Ubuntu 26.04, and
    any system with 1.16 or 1.17), which it could not before; with 1.15
    nothing changes, checked here: `tidepool-platform`'s 124 tests and
    `gui`'s window test pass under `xvfb-run -a`.
  - The window no longer depends on the working directory's files.
  - An error names `unix/:N`, the name Xlib was given.
  - That `unix/:N` connects with libxcb 1.17.0 was read in its source,
    not run here; the next Linux CI run shows it (M2.9's ⏳ line).
  - `ci.yml` is unchanged: `ubuntu-latest`, `xvfb-run -a`, nothing
    installed (ADR-0041).
- **Alternatives considered:**
  - `unix:/tmp/.X11-unix/XN`, a socket path: libxcb 1.15 on Linux cannot
    parse it, and 1.16 and later take it as display 0, whose cookie
    `xvfb-run`'s `:N` entry is not.
  - Passing `:N` as it is: libxcb falls back to TCP on `127.0.0.1` and
    `::1`, port 6000 + N, when the Unix sockets fail, against rule 8.
  - Pinning the Linux CI job to `ubuntu-24.04` (libxcb 1.15): CI passes,
    but the GUI stays broken on every system with libxcb 1.16 or later.
  - Choosing the spelling by the libxcb version found at run time: more
    code, for a name that works the same in 1.15 and 1.17.0.
- **Revisit when:** libxcb changes how it reads `unix/` or a display name
  with a protocol and no host (upstream issue 73 is resolved, or a
  release after 1.17.0 changes `_xcb_parse_display` or `_xcb_open`); or a
  Linux CI run fails to connect with `unix/:N`.

## ADR-0051 — `core::path::canonicalize` refuses a final separator or `/.` after a file on every OS, which macOS's `realpath(3)` accepts; the deep-link timing test follows as many links as the OS does

- **Status:** Accepted
- **Date:** 2026-11-20
- **Context:**
  - ADR-0033 decides both that `canonicalize` is `fs::canonicalize` ("On
    Unix the result is `realpath(3)`'s, unchanged") and that `resolve(p)`
    equals `canonicalize(p)` when `p` exists. M1.8's `resolve` reads a
    final separator, or on Unix a final `/.`, as asking for a directory,
    and its test `a_final_separator_asks_for_a_directory` asserts that
    `canonicalize` fails for `file.txt/` on every OS and for `file.txt/.`
    on Unix.
  - macOS CI has failed that test, and
    `absolute_links_into_a_deep_tree_cost_about_what_canonicalize_costs`,
    on every run since M1.8's commit (run 42633807453, 2026-11-09, to run
    44414874368, 2026-11-18, image `macos-26-arm64`).
  - Apple's `realpath` (Libc's `stdlib/FreeBSD/realpath.c`) splits the
    path itself and never checks the type of a name that `/` or `/.`
    follows, so `fs::canonicalize("…/file.txt/")` gives the file on macOS
    26.7.2. glibc refuses it with `ENOTDIR`; Windows refuses it too, and
    its CI job passes the test.
  - The timing test chains 40 absolute links. Apple's `realpath` counts
    links itself and follows 33 (`symlinks++ > MAXSYMLINKS`, with xnu's
    `MAXSYMLINKS` of 32; the kernel follows 32), so on macOS even
    `resolve`'s whole-path try met `ELOOP`. Linux follows 40 and Windows
    63. Rule 5 allows no `cfg(target_os)` in `core`.
- **Decision:**
  - `canonicalize` refuses with `NotADirectory` a path that asks for a
    directory, by the rule `resolve` reads (Windows' rules taken from the
    OS's absolute answer), when the OS's answer is not a directory. Every
    other answer is `fs::canonicalize`'s, as ADR-0033 says. On Linux and
    Windows nothing changes, since the OS refuses such a path first.
  - The timing test asks the OS (`fs::canonicalize`) whether it follows
    the made chain and, while it does not, has the first link skip one
    more, at most eight times, so both timed calls follow the chain the
    OS follows: 40 links on Linux, 33 on macOS.
- **Consequences:**
  - On macOS, `resolve(p) == canonicalize(p)` holds for a path that ends
    in a separator or `/.`, and `NotADirectory` comes as it does on Linux.
  - Not run on macOS when decided: the next macOS CI run shows both tests.
    On Linux the probe was checked with a 48-link chain, which it
    shortened to 40.
  - Still as `realpath(3)` answers on macOS, where Linux refuses with
    `ENOTDIR`: `file.txt/..`, and a last-name link whose target is
    `file.txt/`. No test asserts either.
- **Alternatives considered:**
  - Keeping `canonicalize` as `realpath(3)` gives it and letting the test
    accept the file on macOS: ADR-0033's invariant breaks there, and the
    test is weakened (rule 12).
  - `fs::metadata(path)` after every successful canonicalization, so the
    kernel applies its rules to the path as given: it would also refuse
    `file.txt/..` and a link to `file.txt/`, but it is a second lookup on
    every call, and on macOS it would refuse a chain of 33 links that
    `realpath(3)` follows.
  - A timing test of 32 links on every OS: simpler, but a weaker guard on
    Linux and Windows.
- **Revisit when:** a macOS CI run fails either test; a caller needs
  `file.txt/..` or a link to `file.txt/` refused on macOS; or Apple's
  `realpath(3)` starts checking a name's type before `/`.

## ADR-0052 — M3.3 splits: M3.7 builds the collections and M3.3 the overlays; collections window their rows over their owner's model; overlays are a layer of the tree; the palette shows what its owner ranks

- **Status:** Accepted
- **Date:** 2026-11-20
- **Context:**
  - M3.3 has no `Decide first` line, but its 11 components need what
    `ui` lacks, and each lack changes `ui`'s API or the roadmap:
    - the tooltip, toast, modal and command palette draw above the
      shell, and the modal and palette take all input while open, where
      the tree has one root and no layer;
    - the list, tree view and table hold up to hundreds of thousands of
      rows (the file explorer, problems, SDK packages), where the tree
      holds at most 2^20 nodes (`MAX_NODES`) and lays out every node in
      each pass;
    - the palette needs its items filtered and ranked as the user types.
  - `docs/01-architecture.md`'s loop keeps the timers in the app
    (`next_deadline`, `fire_timers`: the cursor's blink, debounce, a
    toast), and `docs/subsystems/editor.md` plans the fuzzy file
    finder's index in `editor::files`.
  - jabbott.dev styles a table (`.prose th/td`), a card with its tab
    (`.card`, `.card__tab`) and a code block (`.highlighter-rouge`,
    `.code-bar`), and none of the list, tree view, tab strip, splitter,
    tooltip, toast, modal or palette.
  - The user chose the recommended option of each of four questions on
    2026-11-20: "Overlay layer in Tree", "Window the rows", the owner
    filters the palette, and "Split: collections first".
- **Decision:**
  - **The split** (ADR-0024). A new task, M3.7 (`ui: collections`),
    builds the list, tree view, table, tab strip, splitter, card with its
    tab and code block, and depends on M3.6. M3.3 keeps the tooltip,
    toast, modal and command palette, the part that finishes what it
    promised, and depends on M3.7; M3.4 still depends on M3.3.
  - **Collections window their rows** (M3.7). A list, tree view or table
    keeps nodes only for the rows in view and a margin, and binds them
    to other rows as it scrolls, over a model its owner provides: how
    many rows there are and, when asked, what one row shows. Its layout
    and paint cost go with the rows in view, not the rows in the model.
    The accessibility tree holds the rows in view, each with its role
    (`ListItem`, `TreeItem`, `Row`), and the collection gives its row
    count and its selected row. The keyboard moves a selection the
    collection keeps, and scrolls it into view.
  - **Overlays are a layer of the tree** (M3.3). The tree keeps ordered
    overlay roots painted over its main root, each anchored to a node or
    to the window. A modal one makes the rest inert (no hover, presses
    or focus), keeps Tab within itself, and gives focus back to where it
    was when it closes.
  - **The palette shows what its owner ranks** (M3.3): a search field
    over a windowed list, which emits `Change` on each edit and shows the
    items its owner gives it, ranked, with the ranges they matched. `ui`
    has no matcher.
  - **`ui` has no clock.** A tooltip's delay and a toast's timeout are
    the owner's timers, in the loop's `next_deadline`; `ui` tells its
    owner what it needs to set them.
  - **Tokens.** The site's component colors the theme lacks, such as the
    table header's `slate` at 60% and its rows' hover wash of 2.5% white,
    become tokens, as ADR-0049 made the controls' colors.
- **Consequences:**
  - Two changes to review in place of one; the palette builds on M3.7's
    list.
  - The views that show many rows (the explorer, problems, packages, from
    M4 on) hand a collection a model, not nodes.
  - A row out of view is not in the accessibility tree; the count and the
    selection say where the user is. M14.2's bridges expose the rows in
    view.
  - The overlay layer changes `tree`, `input` and `focus` (M3.1's
    modules), in M3.3.
- **Alternatives considered:**
  - A node for every row: the simplest, with every row in the
    accessibility tree, but layout and memory grow with the rows, and
    2^20 rows is a hard limit.
  - An `inert` flag with overlays composed by each owner in a root stack:
    less `ui` code, but each owner repeats the anchoring, the order and
    the return of focus. A tree for each overlay, painted on top by the
    frontend: no change to the tree, but focus, hover and routing split
    across trees in `gui` and the app.
  - A fuzzy matcher in `ui`, which the palette filters with: it works for
    M3.4's shell as it is, but a large list would be matched on the main
    thread (rule 6), and `editor` plans its own finder.
  - All 11 components in one change, as M3.3 was written: one large
    review, with the windowed rows and the overlay layer landing together.
- **Revisit when:** a screen reader bridge (M14.2) needs rows out of
  view; a collection needs rows whose heights its owner cannot give
  before they are in view; an owner needs `ui` to match; or an overlay
  must leave the window, as a native popup.

## ADR-0053 — M3.3's modal dialog: focus lands on the dialog, Tab reaches the overlays above it, the window behind is dimmed, and the fill is opaque

- **Status:** Accepted
- **Date:** 2026-11-21
- **Context:**
  - ADR-0052 made overlays a layer of the tree: a modal overlay makes
    the rest inert (no hover, presses, or focus), keeps Tab within
    itself, and gives focus back when it closes. Step 1 of M3.3 built
    that layer and `widgets::Modal`, and met four questions the ADR
    leaves open:
    - Where focus goes when a modal opens. The WAI-ARIA dialog pattern
      moves focus into the dialog. Tidepool's consent prompts will be
      modals (installs ask first, ADR-0002), and a first button focused
      as the prompt opens would accept on Enter.
    - Whether Tab reaches the overlays opened above a modal, such as a
      toast's button or a tooltip on one of the dialog's buttons. Those
      stay live for the pointer.
    - Whether the window behind a modal is dimmed. jabbott.dev has no
      backdrop style for this. Its nearest popup, `.deploy__panel`, is a
      panel with bracket corners at `rgba(12,15,17,0.97)` over a blur,
      and Tidepool draws no blur (ADR-0049).
    - Whether the dialog's fill is translucent, as the Components
      table's panels are. With no blur, the `panel` token's translucent
      value let the window's labels show through the dialog's title.
  - The user chose the recommended option of each on 2026-11-21: "The
    dialog itself", "Include them", "Dim it", and "Opaque".
- **Decision:**
  - **Focus lands on the dialog itself** when a modal dialog opens, so a
    screen reader announces its role and title, and Enter accepts
    nothing. The dialog is not one of the tab stops it cycles: Tab moves
    to its first control, and Escape asks its owner to close it. The
    owner may focus one of its controls instead. Focus goes back when it
    closes, as ADR-0052 says.
  - **Tab and Shift+Tab cycle** through the active modal and the live
    overlays opened above it. Everything below the modal stays inert.
  - **The window behind an active modal is dimmed** with the `panel`
    token.
  - **The dialog's fill is opaque:** the `panel` token's solid value
    (`#0f1113`), as the Tokens table gives solid values for surfaces
    drawn without a blur.
- **Consequences:**
  - A consent prompt cannot be accepted by an Enter pressed as it opens.
    An owner that wants a control focused focuses it after inserting it.
  - A toast's action over a dialog is reachable from the keyboard too.
  - Each active modal paints one more rect over the window. The dialog
    departs from the Components table's translucent `panel` fill, and
    the spec says so.
- **Alternatives considered:**
  - Focus on the dialog's first control, the WAI-ARIA pattern's usual
    choice: on a consent or discard prompt, Enter would accept at once
    unless every owner moved focus to the safe control.
  - Focus left to the owner, as step 1 first built it: a screen reader
    announces nothing when an owner forgets to move it.
  - Tab within the dialog only: an overlay above it would answer the
    pointer but not the keyboard.
  - No dimming: only the dialog's border and brackets set it apart from
    the window, which still looks live.
  - A translucent fill: the window's text shows through the dialog.
- **Revisit when:** the screen reader bridges (M14.2) do not announce a
  dialog whose root has focus; an owner needs a modal that leaves the
  window undimmed; or Tidepool draws a blur.

## ADR-0054 — M3.3's command palette: focus goes to its search field, and the window behind is dimmed

- **Status:** Accepted
- **Date:** 2026-11-22
- **Context:**
  - The command palette takes all input while it is open (ADR-0052), so
    it is a modal overlay. ADR-0053 puts a modal dialog's focus on the
    dialog itself, so that Enter accepts nothing, and dims the window
    behind it.
  - The palette is for typing: a search field over a list of the items
    its owner ranks (ADR-0052). Focus on the palette itself would cost a
    keystroke before the first letter.
  - The user chose the recommended option of each question on
    2026-11-22: "Its search field" and "Dim it, as a dialog".
- **Decision:**
  - **Focus goes to the palette's search field** when it opens. Up and
    Down move through the results while focus stays in the field, and
    Enter activates the selected item, which can be the owner's
    first-ranked one.
  - **The window behind an open palette is dimmed** with the `panel`
    token, as behind a modal dialog (ADR-0053). Every modal overlay looks
    the same way: what ignores input looks it. The palette's fill is
    opaque, for ADR-0053's reason: Tidepool draws no blur.
- **Consequences:**
  - The user types as soon as the palette opens. An Enter pressed at
    once activates the owner's first-ranked item, so an owner ranks
    nothing first that should not run that way.
  - A dialog and the palette differ in where focus lands, and the spec
    says why.
- **Alternatives considered:**
  - Focus on the palette itself, as on a dialog: Enter runs nothing,
    but every use costs a keystroke.
  - No dimming, as some editors' palettes leave the window: the window
    looks live while it ignores input.
- **Revisit when:** an owner needs a palette item that must not run on
  an Enter pressed as the palette opens; or the palette must leave the
  window live.

## ADR-0055 — M3.3's guards around a modal: a press waits for the pointer to move, and only toasts shown after it are live and kept clear of it

- **Status:** Accepted; extended by ADR-0056 (the press guard ends only once the pointer has moved more than 4 device pixels, and also applies after the active modal closes); ADR-0079 adds the owner's delay for the workbench's dialogs, against keys typed ahead
- **Date:** 2026-11-22
- **Context:**
  - ADR-0053 keeps an Enter pressed as a dialog opens from accepting it,
    and lets the overlays opened above a modal stay live, a toast among
    them. M3.3's second security review found three gaps around it:
    - A dialog that opens under a resting pointer hovers the control
      under it at once, so a press and release with no move activate
      it. A double click on a palette row could run the row with the
      first click and accept the consent prompt it opened with the
      second.
    - Toasts share one stack overlay. A toast shown while a modal is
      open raises the stack above the modal, so the toasts shown before
      it opened come back to life too, though ADR-0053 meant only the
      overlays opened after it.
    - In a small window, live toasts above a dialog can cover its
      controls. Text from a language server or an agent could then sit
      over a consent prompt, with an action button of its own.
  - The user chose the recommended option of each on 2026-11-22:
    "Ignore until pointer moves", "Only newer ones", and "Keep clear".
- **Decision:**
  - **A press waits for the pointer to move.** After a modal becomes
    active, a press counts as on the modal's root until the pointer
    moves to a new position. `ui` keeps the pointer's position, so this
    needs no clock.
  - **Only the toasts shown after a modal opened are live above it.**
    The toasts shown before it stay inert and dimmed behind it, like
    everything else there, until it closes.
  - **Live toasts keep clear of an open dialog.** While a modal is
    active, a live toast is placed where it does not overlap the modal's
    bounds. A toast that cannot fit there waits, inert behind the
    dimming, until the modal closes or the window grows.
- **Consequences:**
  - Every dialog is protected from a click that was aimed before it
    opened, with no timer for its owner to set.
  - A user who opens a dialog and clicks without moving the pointer
    must move it first. The press is not lost silently: it comes back
    blocked (`Response::blocked`).
  - A toast over a dialog never hides the dialog's controls, so a
    toast can be waiting while its owner's timeout runs. The owner sees
    that from what `Toast::held` and the toast's state report.
- **Alternatives considered:**
  - The owner's delay timer, as Firefox delays the buttons of its
    security dialogs: it protects only the dialogs whose owners
    remember it.
  - The whole toast stack live above the dialog, as first built: toasts
    from before the dialog come back to life.
  - Toasts allowed to overlap the dialog: in a small window they cover
    its controls, though a press on a toast never activates the control
    under it.
- **Revisit when:** users report clicks lost after a dialog opens; a
  toast must be seen at once even while a dialog is open; or toasts get
  their own region of the window, as the shell's status bar might give
  them (M3.4).

## ADR-0056 — M3.3's press guard: it ends only past 4 device pixels of movement, and it also applies when a modal closes

- **Status:** Accepted
- **Date:** 2026-11-22
- **Context:**
  - ADR-0055 blocks a press after a modal becomes active until the
    pointer moves to a new position. M3.3's third review found two gaps:
    - Any move ends the guard, even 1 unit. A double click's two clicks
      often land a pixel or so apart, so its second click reaches the
      dialog the first one opened.
    - The guard covers only a modal becoming active. When the last
      dialog closes, the second click of a double click on its OK lands
      on whatever is under it in the window.
  - The user chose the recommended option of each on 2026-11-22: "Allow
    a few px of slop" and "Yes, on close too".
- **Decision:**
  - **Slop.** The guard ends only once the pointer has moved more than 4
    device pixels (4 divided by the window's scale, in logical units)
    from where it rested when the guard began, as a drag threshold
    works.
  - **On close too.** When the active modal closes, or a modal stops
    being active because it is hidden, presses are blocked the same way
    until the pointer moves past the slop. They come back blocked
    (`Response::blocked`).
- **Consequences:**
  - A double click with a little jitter cannot accept a dialog it
    opened, nor click the window under the OK that closed one.
  - A user who clicks again without moving after a dialog opens or
    closes must move the pointer a few pixels first.
- **Alternatives considered:**
  - Any move ends the guard, as ADR-0055 first said: jitter defeats it.
  - The guard only when a modal opens: a double click on a dialog's
    button reaches the window under it.
- **Revisit when:** users report lost clicks after dialogs open or
  close; or a platform reports pointer positions coarser or finer than
  device pixels.

## ADR-0057 — The IDE's backdrop follows jabbott.dev's circuits and synapses, drawn still; the theme gains bronze and purple

- **Status:** Accepted
- **Date:** 2026-11-22
- **Context:**
  - On 2026-11-23 (UTC), jabbott.dev changed its backdrop (`.space`, in
    the commit "feat(layout): replace the backdrop planet with circuits
    and synapses" of `jabbott-iii/jabbott-iii.github.io`):
    - The planet is gone.
    - Of the three radial gradients, the teal one at the top right
      became purple at the right (800 × 900 px at 104% 35%, `--purple`
      at 10%), and the gold one at the left became bronze (800 × 900 px
      at −4% 60%, `--bronze` at 8%). The third, the stars, and the grid
      are as they were.
    - Two inline SVG drawings, 400 × 1000 units each, are new: bronze
      circuit traces, pads, and a chip on the left, and a purple network
      of nerve cells on the right, its axons, dendrites, and cells with
      their halos. Each is as tall as the window and 2:5 wide, at most
      40% of its width, and fades toward the middle under a linear mask.
      The stroke widths and opacities keep `text-2` body text at 4.5:1
      over them, and they are at 70% opacity on screens at most 640 px
      wide.
    - Sparks run along a trace or from cell to cell every 8 to 11
      seconds; reduced motion hides them.
    - Four tokens are new: `--bronze` `#cd7f32`, `--bronze-hi` `#ffc98f`,
      `--purple` `#9a6bff`, and `--purple-hi` `#e3d6ff`.
  - `tidepool-gfx`'s backdrop (M2.3, ADR-0011) draws the site's old
    `.space`, planet included, behind the first frame and the empty editor
    area. The theme mirrors the site's tokens, `green`, `rust`, and
    `violet` among them (ADR-0047). Ambient motion is off by default and
    has no task yet. The first frame must come within 300 ms of a cold
    start (`docs/00-overview.md`), and the backdrop is drawn before it.
  - The user chose the recommended option of each on 2026-11-22: "Follow
    it, drawn still" and "Add all four".
- **Decision:**
  - **The backdrop follows the site's new `.space`, drawn still.**
    `BackdropStyle::jabbott_dev` takes the two recolored gradients, drops
    the planet, and draws both drawings with the site's geometry
    (`_includes/backdrop.html`), stroke widths, opacities, sizes, and
    masks, dimmed to 70% in a window at most 640 logical px wide. The
    sparks are not drawn: they are motion, which waits for ambient motion.
  - **The theme gains `bronze`, `bronze-hi`, `purple`, and `purple-hi`**,
    with the site's values. No widget uses them yet. The backdrop keeps its
    own colors in `BackdropStyle`, as `gfx` sits below `ui`.
  - **The budget holds.** The backdrop and its blurred copy stay within the
    first frame's 300 ms, measured as M2.6 measured them.
- **Consequences:**
  - The backdrop's golden scenes, and any scene drawn over it, change, and
    are blessed again once the user has looked at them.
  - The backdrop draws strokes and curves, which it did not before, with
    the same rule of identical bytes on every CPU.
  - `gfx`'s public `Planet` type goes, a break in `gfx`'s API, which only
    `gui` and the tests use.
  - The theme format stays version 1, as ADR-0049 kept it for its tokens,
    since Tidepool loads no user theme yet: a theme file without the four
    new tokens is refused, naming the first one missing.
- **Alternatives considered:**
  - The sparks too, while ambient motion is on: they need the app's
    timers (M3.4) and a redraw of part of the cached backdrop every frame.
  - Keeping the planet: the IDE would no longer look like the site.
  - The tokens only once a widget needs them: the theme would stop
    mirroring the site's tokens.
- **Revisit when:** ambient motion gets a task (the sparks); the site's
  backdrop changes again; or the first frame misses its budget.

## ADR-0058 — Buttons take the look of jabbott.dev's header tiles, keeping their four kinds and sizes

- **Status:** Accepted
- **Date:** 2026-11-22
- **Context:**
  - On 2026-11-23 (UTC), jabbott.dev gave its header links the look of its
    home page's destination tiles (`.nav-tile`, in the commit "feat(layout):
    restyle header links as small destination tiles"), and kept the old
    `.btn` look for its other buttons:
    - a tile 40 px high, its label Saira 13 px 600, 0.10em, uppercase, in
      `text`, on `panel` with a radial glow of its accent at 16% in its
      top-right corner, inside a 1 px `line-2` border;
    - 1 px brackets in its accent at the top-left and bottom-right corners,
      16 px arms drawn at half their length at rest;
    - a hexagon frame for its icon, filled on the current page;
    - on hover and keyboard focus, the brackets at full length, the border
      and the label tinted toward the accent (55%), the tile lifted 2 px
      over a blurred shadow, and, for focus, a 2 px outline in the accent;
    - accents: neutral (`text-2`), teal, amber, green, and violet.
  - Tidepool's `widgets::Button` copies the old `.btn` look (ADR-0049):
    ghost, teal, amber with cut corners, and slate, 30 or 24 px high, with
    labels only. The draw list has no gradient, and ADR-0049 drew no
    blurred glow, standing solid, translucent shapes in for some.
  - The user chose the recommended option of each question on 2026-11-22:
    "The IDE's buttons", "Keep four kinds", "Keep 30 and 24", and "Not
    until buttons get icons".
- **Decision:**
  - **Every button is a tile.** Ghost is the neutral tile (`text-2`
    accent), teal the teal tile, amber the amber tile, which is still the
    primary but trades its cut corners for brackets, and slate the quiet
    tile: neutral, with no glow. `ButtonKind` and `ButtonSize` are
    unchanged.
  - **The sizes stay** 30 and 24 px high. The tile's parts scale to them
    from the site's 40: the brackets, the padding, and the lift.
  - **No hexagon** until a button gets an icon; a label-only tile pads both
    sides evenly.
  - **States**, from the site where it has them: at rest, the tile and
    half-length brackets; hovered, full brackets, the border and label
    tinted toward the accent, and the lift; focused, the same without the
    lift but with a 2 px outline in the accent, 3 px out; pressed, the
    hovered look without the lift; disabled, the rest look at 40%
    (ADR-0049). Unlike the site, keyboard focus does not lift the tile:
    the pointer can be anywhere then, and a tile lifted over the button
    above it would show where a click reaches that button (M3.6's review
    of 2026-11-22). The corner glow is
    stood in for by solid, translucent shapes, and the blurred shadow is
    left out, as ADR-0049 did for glows. Colors the theme lacks, such as
    the tinted labels, become tokens, checked by `cargo xtask theme`.
- **Consequences:**
  - The controls' golden scenes, and every scene that shows a button (the
    dialog, the toast, the card, the tooltip's, and the palette's, where a
    button sits in the dimmed window), change, and are blessed again once
    the user has looked at them.
  - The amber primary is a dark tile, less loud than the filled amber
    button it replaces; the site's header makes the same trade.
  - Buttons now differ from the site's other buttons, which keep `.btn`.
  - The theme gains eight tokens for the tiles' labels, lines, and glows.
    Its format stays version 1, as ADR-0049 and ADR-0057 kept it, since
    Tidepool reads no user theme yet: a theme file without them is
    refused. The bundled theme grew past 8 KiB, so the theme fuzz
    harness's cap on generated inputs rose from 8 to 16 KiB, keeping it
    as a seed; the theme's own limit, 1 MiB, is unchanged.
  - `on-amber`, `amber-hi`, and the `cut` size no longer serve a widget.
    They stay, with their contrast pairs, for the widgets to come.
- **Alternatives considered:**
  - Green and violet kinds too: `ButtonKind` would grow for accents no
    owner asks for yet.
  - The site's 40 px: every dialog, toast, and card would grow.
  - Icons with the hexagon now: an icon API no owner needs yet.
  - A gradient command in the draw list for the glow: `ui`, `gfx`, and
    `gui` would all change for one subtle effect.
- **Revisit when:** a button needs an icon (the hexagon); a widget needs
  the green or violet accent; or the draw list gains gradients.

## ADR-0059 — M3.4 splits: M3.8 builds the event-driven loop in `gui` and `app`, M3.4 the shell; the backdrop is built on worker threads, and the window shows the flat `bg` until it arrives

- **Status:** Accepted
- **Date:** 2026-11-22
- **Context:**
  - M3.4 asks for the main loop of `docs/01-architecture.md` (ADR-0012),
    `gui` painting `ui`'s frames in the window, and the shell: the title
    strip, activity bar, side panel, editor area, bottom panel, status
    bar and command palette, with settings loading and shell goldens.
    That is four crates: `app` for the loop, `gui` for painting, the
    shell's views (`editor`, where `docs/subsystems/editor.md` puts every
    panel, or `app`), and `xtask`, whose golden harness needs a row for a
    new drawing crate. `CLAUDE.md` asks that a task spreading past three
    crates be raised as probably mis-scoped.
  - Since M2.6, `gui` rebuilds jabbott.dev's backdrop on the main thread
    when the window's size changes: 99 to 147 ms at 1280 × 800 and
    189 ms at 1920 × 1080 in a release build on the reference machine
    (ADR-0045), against the loop's rule that a handler taking more than
    about 1 ms moves its work to a worker. `gfx` has no threads, and
    `Backdrop::ensure` cannot be stopped part-way.
  - COSMIC, through XWayland, resizes a new 1280 × 800 window to
    1232 × 662 about 1 ms after its first expose (ADR-0045), so the first
    backdrop asked for is usually not the one the first frame needs.
  - The first frame's budget is 300 ms from the start of `main` on the
    reference machine (`docs/00-overview.md`); `Window::open` takes 8 to
    20 ms of it.
  - On 2026-11-22 the user chose the recommended option of each of three
    questions: accept ADR-0012 as written; "Split: M3.8 loop first"; and
    "Worker, flat bg meanwhile".
- **Decision:**
  - **The split** (ADR-0024). A new task, M3.8 (`gui, app: the
    event-driven main loop`), builds the loop and `gui`'s painting of
    `ui` frames in the window, and depends on M2.6, M2.7 and M3.5. M3.4
    keeps the shell, its settings and its goldens, the part that
    finishes what it promised, and depends on M3.8 too. Its `Decide
    first` line now asks where the shell lives, how the activity bar
    shows its views, which settings it reads before M4.7, and which
    commands the palette lists.
  - **`gui` presents `ui` frames.** `Gui` keeps a framebuffer of the
    window's size (at most `gfx`'s 16,384 px a side) and a `Painter`.
    `Gui::render` lays a `ui` tree out at the framebuffer's size in
    logical units, with the `Painter`'s `FontMetrics` at the window's
    scale, paints the frame's damage over the base image, and presents
    what it painted with what the window asked to have shown again. A
    new framebuffer (a resize) or a new base repaints the whole window,
    through `Tree::invalidate_all`. The first frame's content, a line in
    each bundled face over the backdrop, becomes a `ui` tree that `gui`'s
    `first_frame` module builds, which the window shows until M3.4's
    shell replaces it. `Gui::turn` and `Turn` go, and `FirstFrame`'s
    drawing with it: `gui` is version 0.1, and nothing outside the
    workspace uses it.
  - **The backdrop is built on worker threads.** `Gui` asks for the
    backdrop of the framebuffer's size and the window's scale as soon as
    the window is open, and again on each resize. Each build runs on a
    thread of its own, at most two at once; a request made while two
    run waits, replacing any request already waiting. A finished build
    comes back over a channel and wakes the window through its `Waker`.
    A result for a size or scale the window no longer has is dropped. A
    build that fails, or a thread that cannot start, leaves the flat
    base and logs a warning; the next resize asks again.
  - **The flat `bg` meanwhile.** Until the backdrop for the window's
    size arrives, the base is a framebuffer cleared to the tree's theme's
    `bg`. When it arrives, the whole window is painted again over it.
  - **The first present waits, up to 250 ms.** Until the first backdrop
    arrives, or 250 ms after the window opened (`FIRST_FRAME_WAIT`),
    whichever comes first, `render` presents nothing.
    `Gui::next_deadline` gives the loop that deadline. The main thread
    goes on answering events meanwhile.
  - **The loop** (ADR-0012), in `app`: it waits on the window's events
    until the earliest deadline (`gui`'s, for now), routes each input
    event to the tree with `Tree::handle` before anything else, stops on
    a close request, then renders. Input comes before rendering, and
    nothing on the main thread builds a backdrop. The channel of
    messages from workers, and its cap per turn, come with the first
    worker that reports to the main thread (M4.3's buffer loads); the
    loop's own timers, the tooltip's delay and the toast's timeout, come
    with the shell (M3.4).
- **Consequences:**
  - Two changes to review in place of one, and the shell's questions are
    asked when M3.4 starts, with the loop already in place.
  - A resize shows the flat `bg` under the content for one build's time,
    50 to 250 ms, then the backdrop: the window's content follows the
    drag at once, and the backdrop pops in after it.
  - On COSMIC the first frame no longer waits for the wrong-sized
    backdrop to finish before the right one starts: both builds run at
    once, so the first frame shows the backdrop of the window's real
    size.
  - A window whose backdrop takes more than 250 ms to build (2560 × 1440
    or larger, ADR-0045) shows the flat `bg` first, within the budget,
    and the backdrop after.
  - During a resize, up to two backdrops being built (each a base and a
    blurred copy, about 33 MB for the two at 1920 × 1080) are in memory
    beside the window's framebuffer and the flat base, about 8 MB each.
  - A build cannot be stopped, so a stale one runs to the end on its
    thread and its result is dropped; one still running when the window
    closes ends with the process.
  - `docs/01-architecture.md`'s threading model gains the backdrop's
    builders.
- **Alternatives considered:**
  - All of M3.4 in one change: one large review across four crates.
  - The old backdrop kept under the content until the new one arrives:
    less of a flash, but its drawings, sized to the window's height,
    sit in the wrong place until it is replaced.
  - Building the backdrop on several threads inside `gfx` (ADR-0045's
    alternative): the same bytes 4 to 6 times faster, still 25 to
    50 ms at 1920 × 1080 on the main thread, past the 1 ms rule, with
    `gfx` spawning threads.
  - One builder thread working through requests in turn: on COSMIC the
    right-sized build would start only after the first one ends, past
    the 250 ms wait.
  - Presenting the flat `bg` at once at startup (ADR-0045's rejected
    alternative): a first frame in about 15 ms, but the backdrop would
    pop in on every start.
- **Revisit when:** a resize's flat `bg` is reported as a distraction;
  the backdrop gains motion (`ui.ambient_motion`); the worker pool of
  `docs/01-architecture.md` lands, which could take the builds; or the
  first frame takes more than 250 ms on the reference machine.

## ADR-0060 — M3.4's shell lives in `editor::shell`, painted by `gui`; the activity bar has Tidepool's first outline icons; `app` reads two panel settings read-only; the palette ranks the shell's commands with a subsequence matcher

- **Status:** Accepted
- **Date:** 2026-11-22
- **Context:**
  - M3.4 builds the shell around the editor: the title strip, activity
    bar, side panel, editor area, bottom panel, status bar and command
    palette (`docs/subsystems/editor.md` → "Shell layout"), with
    settings read before M4.7 builds `workspace::settings`, and golden
    frames at 1280 × 800 and 1920 × 1080. ADR-0059 left it four
    questions.
  - `editor` may use `ui` but never `gui` or `tui`, and the frontends
    never use `editor`; `app` may use every crate
    (`docs/01-architecture.md` → "Dependency matrix"). `app` is a binary,
    so its integration tests reach no module of its own.
    `cargo xtask golden` runs the `golden` test target of each crate in
    its `SCENES` table (ADR-0044).
  - No icon set exists: `gui::Icon` holds a vector outline that a caller
    registers with the `Painter` under a `ui::draw::IconId` (ADR-0048),
    and `Gui` keeps its painter private (ADR-0059).
  - `ui`'s palette shows the rows its owner ranks; `ui` has no matcher
    (ADR-0052). M4.6 builds the named commands and the keymap engine.
  - jabbott.dev's backdrop compresses well as QOI: `gfx_backdrop`, 480 ×
    300, is 27.9 KB, about 0.19 bytes a pixel.
  - On 2026-11-22 the user chose the recommended option of each of the
    four questions: "editor::shell", "Outline icons", "Panel keys, in
    app" and "Shell commands, fuzzy". The second was offered as making
    the task touch four crates (`editor`, `app`, `xtask` and `gui`),
    past `CLAUDE.md`'s three, and the user chose it so.
- **Decision:**
  - **The shell is `editor::shell`.** It builds the shell's nodes in a
    `ui::Tree` and answers its events through `ui` alone, so the
    terminal UI can show it too (M7.5) and M4's panels fill its areas.
    `editor` gains `core` and `ui` as dependencies, edges the matrix
    already has. `app` connects it to `gui`'s window and loop. The
    shell's views are empty until their tasks: each says in a line what
    it will show.
  - **Its goldens are drawn by `tidepool`.** `crates/app/tests/golden.rs`
    paints the shell with `gui`'s `Painter` over the backdrop, exactly
    (tolerance 0, as `gui`'s), at 1280 × 800 and 1920 × 1080, and with
    the palette open; `xtask golden`'s `SCENES` gains its row.
  - **The activity bar has outline icons**, Tidepool's first: six
    vector outlines in `gui::icons` (files, search, branch, wrench,
    device and spark, for Explorer, Search, Source Control, Toolchains,
    Devices and Agents), in a square viewbox, each a tooltip's anchor
    naming its view. `editor::shell` names the `IconId` of each view;
    `gui` gains `Gui::set_icon`, which registers an outline with the
    window's painter and repaints, and `app` registers the six. The
    terminal UI maps the ids to single-cell symbols (M7.1).
  - **Settings, read-only until M4.7.** `app` reads `settings.toml` in
    the user's config folder (`platform::user_dirs`) once at startup,
    before the window opens, with `codec::toml` within its limits, and
    at most 1 MiB: `[ui] side_panel` and `bottom_panel`, booleans, each
    whether its panel shows at start, both `true` by default. A missing
    file gives the defaults; an unknown key is ignored; a file that does
    not parse, a value of the wrong type or one that cannot be read
    falls back to the defaults it spoils, with a warning in the log
    naming the file and the key. M4.7's `workspace::settings` replaces
    it.
  - **The palette ranks the shell's commands.** The shell's commands
    (each side view, each bottom tab, the two panel toggles, closing the
    window) are listed with a title such as "View: Toggle Side Panel".
    A subsequence matcher in `editor::shell` ranks them: every character
    of the query, compared without case, must appear in order; a match
    at the start of a word or right after the last scores higher; ties
    keep the list's order; the characters matched are the row's matched
    ranges, drawn bold. An empty query lists every command. M4.6's
    command registry replaces the list, and may keep the matcher.
  - **Shortcuts and timers.** Ctrl+Shift+P and F1 open the palette,
    Ctrl+B toggles the side panel and Ctrl+J the bottom panel, for a key
    the tree did not handle and did not block (ADR-0055). A tooltip
    shows 500 ms after the pointer comes to rest on its node, and at
    once for keyboard focus, through the loop's `next_deadline`.
- **Consequences:**
  - M3.4 touches four crates, as chosen.
  - `editor` is no longer empty; its first module is the shell, ahead
    of the editor view (M4.1).
  - The six icons are hand-made outlines, the start of an icon set that
    later panels extend in `gui::icons`, until a task builds
    `assets/icons`.
  - The two panel settings are read twice over the roadmap: here, and by
    M4.7, which moves them.
  - The goldens of the whole window are large for this repository's
    references: about 0.2 to 0.4 MB each.
- **Alternatives considered:**
  - The shell in `app`: fewer crates now, but `app` would need a library
    target for its goldens, and M4 would move the shell to `editor`.
  - Monogram tiles in the activity bar: no icon drawing and no change to
    `gui`, but it reads less like `docs/subsystems/editor.md`'s layout
    and jabbott.dev.
  - `ui.scale` as a setting too: `gui` would lay out and paint at the
    window's scale times the setting. Settings deferred to M4.7: no
    loader now, but M3.4's promise would move.
  - A substring filter in the palette: simpler, but "tsp" would not find
    "View: Toggle Side Panel".
- **Revisit when:** M4.6's command registry or M4.7's settings land; a
  panel needs an icon of its own; the terminal UI shows the shell
  (M7.5); or the shell's goldens outgrow 1 MB each.

## ADR-0061 — Plugins are Lua 5.5 scripts run by `tidepool-lua`, an interpreter of our own in safe Rust; a plugin reaches only the plugin API, runs on a plugin thread, and stays off until the user enables it

- **Status:** Accepted; ADR-0073 replaces its interpreter, `tidepool-lua`,
  and its Lua 5.5 with Lunite's crates and language, behind
  `tidepool-script`; its sandbox rules, plugin API, plugin thread and
  host stay
- **Date:** 2026-11-23
- **Context:**
  - On 2026-11-23 the owner asked for Lua as the scripting language of
    Tidepool's plugins, with an interpreter built into the IDE, and chose
    to plan it before the first release: M15, listed before M14.
  - Lua is a small language made to be embedded in a host program, and
    its whole definition is one reference manual. Neovim, among other
    programs, uses it for plugins. Lua 5.5 is the current release (5.5.1,
    of 2026-08-03), and Lua 5.4 has had its last release (5.4.9), as
    https://www.lua.org/versions.html said on 2026-11-23. Lua, its
    manuals, and its test suite are under the MIT license
    (https://www.lua.org/license.html, https://www.lua.org/tests/).
  - A plugin is code that a third party may have written, run inside the
    IDE while the user's files are open.
  - The rules it must keep: no third-party crates (ADR-0001); `unsafe` in
    `sys` and `platform` only; outside programs started only by
    `toolchain` (ADR-0002); the main thread never waits (ADR-0012); the
    core binary opens no sockets (ADR-0009, ADR-0039); workspaces are
    untrusted until the user trusts them (ADR-0014, `Proposed` until
    M4.7); and every parser takes `Limits` and has a fuzz target
    (ADR-0027).
- **Decision:**
  - **The interpreter is `tidepool-lua`** (`crates/lua`), in layer 1,
    using `core` only. It implements the language of the Lua 5.5
    reference manual in safe Rust: a lexer, a parser, a compiler to
    bytecode, and a virtual machine whose calls from Lua to Lua do not
    recurse on Rust's stack. Objects live in an arena (a table of slots
    addressed by index), which an incremental mark-and-sweep garbage
    collector sweeps, cycles included. It has no C API, so no C modules,
    and it loads no precompiled (binary) chunks.
  - **Every call is bounded.** A call into Lua runs on fuel (a count of
    instructions, which the library's own loops, such as pattern
    matching, also spend) and stops when the fuel runs out. Each state
    has a memory cap and a call depth, and the host can interrupt a call
    from another thread. A limit ends the whole call: `pcall` cannot
    catch it, so a script cannot catch its own limit and run on. Source
    text has `Limits`, as every parser's input does. The values are set
    in `docs/subsystems/plugins.md` (M15.4).
  - **The standard library keeps only what reaches nothing outside the
    state:** the basic functions without `dofile` and `loadfile`, and
    `load` for source text only; `string` without `dump`; `table`;
    `math`; `utf8`; `coroutine`; and of `os`, only `time`, `difftime`,
    `clock`, and `date` (M15.3 decides how the last two work from `core`
    alone). There is no `io`, no `debug`, no other `os` function, and no
    `package` loader: `require` is the host's, and loads only from the
    plugin's own folder.
  - **A plugin reaches only the `tidepool` API:** commands and key
    bindings; buffers, read from immutable snapshots and edited through
    transactions, one undo step a call (ADR-0020); events; toasts, status
    bar items, and palette pickers; its own settings; and the log. It
    opens no file, socket, or program of its own. A grant beyond these,
    such as reading workspace files that are not open, is declared in the
    plugin's manifest and shown to the user before the plugin is enabled;
    the spec lists them (M15.4). Starting a program is not a grant in v1
    (Backlog); if one comes, it goes through `toolchain`, with the user's
    consent.
  - **Where plugins come from:** a plugin is a folder holding a manifest,
    `plugin.toml`, and `init.lua`, in the user config folder's `plugins/`
    or in a workspace's `.tidepool/plugins/`. Every plugin is off until
    the user enables it, and a workspace's plugins load only once the
    workspace is trusted (ADR-0014). There is no marketplace
    (`docs/00-overview.md` → Non-goals).
  - **Plugins run on a plugin thread,** which owns every plugin's state
    and runs one call at a time. The main thread sends it events and
    command calls with buffer snapshots, and never waits for an answer.
    A plugin's edits come back tagged with the version of the buffer they
    were made from; an edit made from an older version is dropped and the
    plugin is told, as with every stale result (`docs/01-architecture.md`
    → "The main loop").
  - **The host is `editor::plugins`** (layer 4), since the API is the
    editor's commands, keymaps, buffers, and views. `editor` gains an
    edge to `lua` in the dependency matrix (M15.5).
- **Consequences:**
  - A plugin cannot stall typing: a runaway one is stopped at its fuel
    limit, a failing one is reported and turned off, and the collector
    runs off the main thread.
  - The sandbox is the interpreter itself. With no `io`, `os`, `debug`,
    or C modules, the API is a plugin's only way out, so reviewing the API
    reviews what plugins can do. Since a plugin can neither open a socket
    nor start a program, what it reads stays inside Tidepool.
  - Much more code: by the overview's sizes, about XL (over 6k lines) for
    the interpreter and its library, and M (1–3k) for the host, the API,
    and the view.
  - An edit from a plugin lands a frame or more after the event that
    asked for it. If the user keeps typing in that buffer, the edit is
    dropped and the plugin must try again: v1 does not rebase edits. A
    hook that must run before a save needs the spec to say how long the
    save waits (M15.4).
  - Lua libraries written in Lua alone run if they use only the kept
    library; none written in C do, and nor does code in LuaJIT's
    dialect. Neovim's plugins would not run in any case, since its API
    differs.
  - The interpreter runs bytecode only, with no compiling to machine code
    as a JIT does; its bench suite (M15.2) sets the baseline.
  - Two fuzz targets, `lua-parse` and `lua-run`. M14's fuzz campaign and
    security review cover them and the host (M14.1, M14.7).
- **Alternatives considered:**
  - Linking the reference C interpreter: a C compiler in the build, or a
    crate such as `cc`, against ADR-0001; C code that is not memory-safe
    in the IDE's process, outside `sys` and `platform`; and libraries
    that reach the OS, which the build would have to strip.
  - Loading the system's Lua library at run time through `sys`, as Xlib
    is: not installed by default on macOS or Windows, and the same C code
    in the process.
  - A crate, such as `mlua`, which binds the C interpreter: third-party,
    against ADR-0001 (`docs/02-dependency-policy.md`, register item 32).
  - Lua 5.1, the dialect that LuaJIT and Neovim use: older, without
    integers or to-be-closed variables; and Neovim's plugins would not
    run here anyway.
  - Plugins as child processes speaking a protocol, as agents do
    (ADR-0009): each needs a Lua runtime, which Tidepool would have to
    manage as a tool, since it may not bundle one (ADR-0002), and every
    API call becomes a round trip between processes.
  - Plugins on the main thread, with about 1 ms of fuel a call: a simpler
    API that answers at once, but too little time for work over a large
    buffer, and collector pauses inside frames.
  - Another language: JavaScript, or a WebAssembly runtime, is many times
    larger to build; a language made for Rust hosts, such as Rhai, is
    less known, and as a crate is third-party.
- **Revisit when:** a plugin needs to start a program or reach the
  network; real plugins hit their fuel limits doing ordinary work
  (measured); or the bench suite shows the interpreter too slow for a
  plugin that handles every keystroke in a 10,000-line file within the
  16 ms budget.

## ADR-0062 — The official Lua 5.5.1 test suite's Lua files are vendored unchanged as test-only fixtures of `tidepool-lua`, imported in M15.1

- **Status:** Superseded by ADR-0073
- **Date:** 2026-11-23
- **Context:**
  - M15.1's `Decide first` line asked whether to vendor the official Lua
    5.5 test suite as test-only fixtures, once the user confirmed its
    license. On 2026-11-23 the user answered: "yes, vendor the Lua 5.5
    test suite".
  - https://www.lua.org/tests/ (read on 2026-11-23) lists
    `lua-5.5.1-tests.tar.gz`, the suite of the current release, 5.5.1:
    dated 2026-07-24, 150,553 bytes, with the SHA-256
    `da07b543872dc0bb2ff12aabd0c248578d78df3eb6b67efdc537a46d455c7f31`.
    It says all its files are distributed under the Lua license, which
    https://www.lua.org/license.html gives as the MIT license, "Copyright
    © 1994–2026 Lua.org, PUC-Rio".
  - The page describes three ways to run the suite: the basic tests
    (`lua -e"_U=true" all.lua`); the complete tests, which also need C
    libraries built from its `libs/`; and the internal tests, which need
    Lua compiled in debug mode with its `ltests.c`. Besides the language,
    its files use `io`, `os`, `debug`, and the C API, which ADR-0061
    leaves out of `tidepool-lua`.
  - `tidepool-lua` does not exist until M15.1 creates it.
- **Decision:**
  - M15.1 downloads `lua-5.5.1-tests.tar.gz` from lua.org/tests, with the
    user's approval, and checks its SHA-256 against the value above
    before unpacking it. If the checksum differs, nothing is imported and
    the user is asked.
  - Its Lua files are copied, unchanged, into
    `crates/lua/tests/lua-5.5.1-tests/`. Its C sources (`libs/` and
    `ltests/`) are left out: `tidepool-lua` has no C API to build them
    against.
  - Beside them, a `NOTICE.md` gives the source URL, the archive's name
    and SHA-256, the date of the import, and the MIT license text from
    lua.org/license.html. A row in `docs/02-dependency-policy.md` →
    Assets records the same. `.gitattributes` keeps their bytes as they
    are (`-text`).
  - They are test-only, never in a release binary. Tests in
    `tidepool-lua` run each file that needs only the language and the
    library ADR-0061 keeps (M15.2, M15.3), and list each file skipped with
    its reason. `all.lua`, which drives the rest through libraries left
    out, is not run as it is.
- **Consequences:**
  - The interpreter is checked against the suite Lua's own authors use,
    not only against our reading of the manual.
  - Many files will be skipped, because they test `io`, `os`, `debug`, or
    the C API. The list of skips says what the suite does not cover here.
  - About 150 KB, compressed, of third-party test code in the repository.
    A newer 5.5 suite is taken by replacing the directory and its notice
    in one change.
  - `cargo xtask headers` does not check `.lua` files today. If a later
    task adds them, for Tidepool's own plugins, it must exempt these
    files by path, as it exempts the generated grapheme tables.
- **Alternatives considered:**
  - M15.2's hand-written conformance scripts alone: no third-party code,
    but no outside check of our reading of the manual.
  - The whole archive, C sources included: the suite exactly as shipped,
    but with C code that nothing here builds.
  - The 5.5.0 suite: older than the current release.
  - Editing the files so that more of them run, by removing their uses of
    `io` and `debug`: more coverage, but no longer the suite as
    published.
- **Revisit when:** a newer Lua 5.5 release ships its own suite, or
  `tidepool-lua` gains a library that ADR-0061 left out and the suite
  tests.

## ADR-0063 — M4.1's editor view is `editor::view`, a `ui` widget over a rope; soft wrap is off by default; hidden characters show as a marker; the current line takes a new `current-line` token; the binary keeps its welcome until M4.3

- **Status:** Accepted
- **Date:** 2026-11-23
- **Context:**
  - M4.1 builds the editor view: "text rendering from the rope, cursor,
    selections, scrolling, gutter, current line, soft wrap", accepted on
    the scrolling budget (60 fps through a 10,000-line Rust file at
    1080p, `docs/00-overview.md`) and golden frames.
  - `editor` may use `text` and `ui` but never `gui`, `tui` or `font`
    (`docs/01-architecture.md` → "Dependency matrix"); `ui::Widget` is
    public, and a widget measures text with `ui`'s `TextMetrics`, which
    `gui` implements with `font::layout` and `tui` with cells.
  - The spec's editor elements (`docs/subsystems/ui-and-theme.md` →
    "Editor colors"): `editor-bg`; the current line a 2.5% white wash;
    line numbers `text-3`, the current line's `text-2`; the cursor a
    `teal` bar; the selection `teal-glow` over `editor-bg`, its text still
    `text`; code in JetBrains Mono 14 px / 1.5. No token names the wash;
    `row-hover` has its value.
  - Files open in M4.3, and editing commands come in M4.2 and M4.6.
  - `ui`'s collections already make each character that shows nothing or
    changes how the text around it reads the replacement character
    (`widgets::modal`'s `is_hidden` and `flag_at`, `pub(super)` today).
  - On 2026-11-23 the user chose the recommended option of each of four
    questions: "Keep the welcome", soft wrap "Off", "Visible marker", and
    "New `current-line` token", the last offered as making the task
    touch four crates (`editor`, `ui`, `tidepool`, `tidepool-bench`),
    past `CLAUDE.md`'s three, and chosen so.
- **Decision:**
  - **The view is `editor::view`:** a widget its owner puts in a node of
    a `ui::Tree`, over a `text::Rope` and a `text::Selection` the owner
    sets, the selection checked against the text (a bad position is an
    error, never a panic, ADR-0019). `editor` gains `text` as a
    dependency, an edge the matrix has. It is focusable, a `TextInput` in
    the accessibility tree with the name its owner gives; it paints
    through draw lists alone, so `gui` and `tui` both show it.
  - **What it draws,** on `editor-bg`, in JetBrains Mono 14 px / 1.5: a
    gutter of line numbers, right-aligned, in `text-3`, and in `text-2`
    on a line with a cursor, which does not scroll sideways; the text in
    `text` (highlighting comes with M6.2); each selection's range in
    `teal-glow` behind its text; each cursor as a `teal` bar, shown while
    the view has focus and steady, as motion is opt-in
    (`.claude/rules/ui-style.md`); and the `current-line` wash across
    each row of a line that holds a caret with nothing selected, so that
    the wash is never under `teal-glow`. A tab advances to the next stop
    of four spaces' width.
  - **Hidden characters show as a marker:** each character `ui`'s
    collections would replace (a control character but the tab and the
    line breaks, an invisible or bidirectional formatting character, the
    line and paragraph separators, the interlinear annotation
    characters) is drawn as U+FFFD in `error`, one marker for each, so
    that code cannot hide or reorder what it says. The flags of England,
    Scotland and Wales stay whole. The buffer is unchanged. `ui` makes
    `is_hidden` and `flag_at` public, so that one definition, with its
    test against the pinned Unicode data, serves both.
  - **Soft wrap is off by default,** and can be turned on for a view.
    Off, a line runs past the right edge and the view scrolls sideways;
    on, a line wraps at the view's right edge, after the last space that
    fits, or at a grapheme cluster boundary when none does, and only its
    first row has a number. The setting comes with M4.7.
  - **Scrolling costs what is on screen, not the file:** the view lays
    out only the lines it shows, and may keep their layouts until the
    text, the width or the wrap changes. Its position is a line, a row
    of that line, and a pixel offset, moved by the wheel (three rows a
    notch, sideways with Shift or a horizontal delta) and by `ui`'s
    `ScrollBar`s; the vertical bar's range counts lines, so it needs no
    layout of lines off screen, and the horizontal one's is the widest
    line laid out so far. A line longer than a bound the view documents
    shows its start and a `text-3` marker where it is cut, so that no
    frame lays out more than that; large-file mode is M4.3's, and bounded
    motions M4.2's.
  - **For M4.2:** the view maps a point to a byte offset and a byte
    offset to a point, and scrolls an offset into view.
  - **The binary is unchanged:** the editor area keeps its welcome line
    until M4.3 opens a file.
  - **A `current-line` token:** `rgba(255,255,255,0.025)` in
    `themes/tidepool-dark.toml`, with its `solid` and `ansi` values and
    `[[contrast.use]]` entries for the line numbers and the text on it
    over `editor-bg`, and a `Token` in `ui::theme`.
  - **Checks:** golden scenes of the view, drawn by the `tidepool`
    binary's `tests/golden.rs`, which may use `editor` and `gui`; and a
    `tidepool-bench` suite, `editor`, scrolling the view alone at 1920 ×
    1080, larger than its area in the shell, through a 10,000-line Rust
    file a wheel notch at a time, building each frame and painting its
    damage with `gui`'s `Painter`, whose median and p95 must stay under
    16.7 ms, a 60 fps frame.
- **Consequences:**
  - M4.1 touches four crates, as chosen.
  - The view is tested and measured but not shown in the binary until
    M4.3; `cargo tp` looks as it did.
  - The vertical scrollbar tracks lines, not rows: with wrap on, its
    thumb moves evenly by line however many rows each line wraps to.
  - A line past the view's bound is not shown whole until large-file
    mode or a later task says otherwise.
  - The theme gains a token, and the spec's token and contrast tables a
    row each.
- **Alternatives considered:**
  - An empty scratch buffer in the binary, or opening a file from the
    command line read-only: something to see now, but a buffer nothing
    can edit, or part of M4.3 pulled forward.
  - Soft wrap on by default: never a sideways scroll, but most code
    editors start with it off, and code is written to be read unwrapped.
  - Drawing hidden characters as the font does: simpler, but invisible
    characters stay invisible, and a bidirectional control could make
    code read as other code.
  - Reusing `row-hover` for the wash: no `ui` change and three crates,
    but a token named for hovered rows, which could no longer change
    apart from the current line.
  - A vertical range in rows: exact with wrap on, but it needs every
    line laid out.
- **Revisit when:** M4.7's settings land (wrap, tab width, font size);
  M6.2's highlighting colors the text; M7.1's terminal UI shows the view;
  or the bench suite misses the 16.7 ms budget.

## ADR-0064 — M4.6's commands are a registry of named commands, and keymaps are TOML layers in `ctrl+shift+p` notation, the user's in `settings.toml`, whose sequences wait without a timeout and whose conflicts are reported

- **Status:** Accepted
- **Date:** 2026-11-23
- **Context:**
  - M4.6 builds "named commands with palette entries; the keymap engine
    with a mode stack and a key-sequence parser; keymaps as TOML, with
    user bindings over the defaults and conflicts listed; the default
    keymap (one mode)", accepted on command tests, a test keymap with two
    modes that switches correctly, and a conflicting binding reported.
  - ADR-0006, accepted the same day with `Search` among its modes, puts
    the engine in `editor`, shared by both frontends; the default keymap
    uses one mode, `Insert`, and vim mode (M7.2 to M7.4) adds the rest.
  - `docs/01-architecture.md` → "Configuration and user data" puts the
    keymaps in `settings.toml`; ADR-0013 makes every user-edited file TOML
    with a version key. `workspace::settings` is M4.7's; until then the
    binary reads `settings.toml` once, read-only (M3.4, ADR-0060).
  - `core::input::Key` names physical keys by their US-layout label, and
    a `KeyDown` carries the exact modifiers held; typed text arrives
    after it as `InputEvent::Text`.
  - The shell (M3.4) lists 13 commands in an enum and matches four
    shortcuts in code: Ctrl+Shift+P and F1 open the palette, Ctrl+B and
    Ctrl+J toggle the panels, on a key going down, not on an auto-repeat.
    `docs/subsystems/editor.md` says M4.6's command registry replaces the
    list. The plugin API (M15.6) is to add commands and bindings at run
    time and remove them when a plugin is turned off.
  - On 2026-11-23 the user chose the recommended option of each of four
    questions: the user's bindings in `settings.toml` (`[keymap]`), read
    by the binary at start; the `ctrl+shift+p` notation; and "Report;
    chords wait": a prefix conflict is reported and the shorter binding
    wins, and a started sequence waits for its next key with no timeout.
- **Decision:**
  - **Commands:** `editor::command` holds a registry of named commands,
    each an id and its palette title. An id is dotted segments of ASCII
    letters and digits, each starting with a lowercase letter, in the
    spec's form (`editor.action.copy`, `workspace.openFile`), at most 128
    bytes; registering a bad or a taken id is an error. The registry
    holds no handlers: its owner runs a command by its id, so a plugin's
    commands (M15.6) can come and go. The palette ranks the registry's
    titles with M3.4's subsequence matcher. The shell's commands take
    these ids: `view.showExplorer`, `view.showSearch`,
    `view.showSourceControl`, `view.showToolchains`, `view.showDevices`,
    `view.showAgents`, `panel.showProblems`, `panel.showTerminal`,
    `panel.showOutput`, `panel.showDevices`, `view.toggleSidePanel`,
    `view.toggleBottomPanel`, and `window.close`; opening the palette
    becomes the 14th, `palette.open`, with an entry of its own.
  - **Notation:** a binding's keys are one or more steps separated by a
    space (`ctrl+k ctrl+s`). A step is modifiers then a key, joined by
    `+`: `ctrl`, `shift`, `alt` and `super`, each at most once, in any
    order, then one key, named by its unshifted US-layout label: `a` to
    `z`, `0` to `9`, the punctuation by its character (`-`, `=`, `[`,
    `]`, `\`, `;`, `'`, `` ` ``, `,`, `.`, `/`), and the others by
    `core::input::Key`'s names in lowercase (`f1`, `enter`, `escape`,
    `pageup`, `numpad0`). Names are matched without regard to case, and
    shown in the form `Ctrl+Shift+P`. A modifier key is not a key a step
    can end with. A step matches a `KeyDown` with exactly its modifiers.
    Bindings by typed character, such as `$` on any layout, are vim
    mode's to add (M7.2).
  - **Files:** a keymap is a TOML table of modes, each a table of
    `"keys" = "command id"`. The default keymap is
    `keymaps/default.toml`, compiled into `editor` with `include_str!`,
    as `ui` compiles its theme in; it has `version = 1`, its start mode
    (`start = "insert"`), and `[keymap.insert]`, which binds the four
    shortcuts the shell had. The user's bindings are `[keymap.<mode>]`
    tables in `settings.toml`, a layer over the default; an empty string
    unbinds those keys in the layers below. The binary reads them once at
    start, with the file's existing limit (1 MiB), until M4.7 moves them
    into `workspace::settings`; M4.7 decides whether a workspace's
    settings may bind keys, under workspace trust (ADR-0014). A mode name
    is ASCII letters and digits starting with a lowercase letter, at most
    32 bytes (ADR-0006's modes: `insert`, `normal`, `replace`, `visual`,
    `visualLine`, `visualBlock`, `operatorPending`, `commandLine`,
    `search`).
  - **Limits:** reading a keymap takes its `Limits`: at most 4,096
    bindings in a layer, 8 steps in a sequence, and 32 modes. Reading never
    panics, and has a fuzz target, `keymap` (the `Parsers` convention of
    `AGENTS.md`).
  - **The engine:** a mode stack, starting with the keymap's start mode,
    and the steps of a pending sequence. A key goes down: the engine looks
    the pending steps and it up in the top mode's bindings only. A whole
    binding resolves to its command, and a prefix of one waits for the
    next key, with no timeout. A key that continues no binding cancels
    the pending sequence and is consumed; with none pending, it resolves
    to nothing. `KeyDown`s of the modifier keys alone change
    nothing. A changed mode clears the pending steps. Two engine
    commands change modes: `mode.enter.<mode>` pushes a mode, and
    `mode.leave` pops one, never the last. An auto-repeat resolves like
    a press, and the result says it was a repeat, so the shell keeps
    ignoring repeats of its window commands while M4.2's editing commands
    can repeat.
  - **Conflicts,** reported with the mode, the keys, and the layer of
    each binding (`default` or `user`), and logged by the binary as
    warnings: two bindings of the same keys in one mode and layer (the
    first in the file wins), and a binding that is a prefix of another in
    one mode, across layers too (the shorter wins, so the longer is never
    reached). A user binding of keys a default binds is an override,
    listed but not a conflict. A binding that names an unknown command
    or mode command, keys that do not parse, a value that is not a
    string, and a layer past the limits are reported too, and the binding
    is left out.
- **Consequences:**
  - `editor` gains `codec` as a dependency, an edge the matrix has, to
    read keymaps; the binary passes `settings.toml`'s `[keymap]` table to
    it. The task touches three crates: `editor`, `tidepool`, and `xtask`
    (the fuzz target's row in `fuzz-smoke`), with a new folder,
    `keymaps/`.
  - The shell's four shortcuts behave as before: the same keys, on a key
    going down, not on a repeat, and only for a key no widget handled
    and no modal blocked (ADR-0055). The palette lists 14 commands, with
    `palette.open` as the 14th.
  - Nothing shows a pending sequence or the keymap's conflicts on screen
    yet: no roadmap task builds the spec's keymap viewer, and the status
    bar shows a mode from vim mode on (M7.2).
  - A user's binding takes effect only after a restart until M4.7 watches
    settings.
- **Alternatives considered:**
  - A separate `keymap.toml` of `[[binding]]` entries, as VS Code's
    `keybindings.json`: room for conditions later, but a second file the
    architecture does not plan.
  - The engine with no user layer until M4.7: smaller, but user bindings
    would do nothing until then.
  - Vim's notation (`<C-S-p>`, `<C-k><C-s>`), or both notations: Vim's
    is what vim-mode.md's mappings use, but it is less familiar for an
    IDE's shortcuts, and both would double the parser and its tests.
    Vim's mappings (M7.4) map keys to keys in their own settings section,
    so they may still take Vim's notation.
  - Timeouts as Vim's `timeoutlen` (1,000 ms), so that a prefix and a
    longer binding coexist: Vim's Insert-mode `jk` mappings need them,
    and M7.4 can add them to its mappings, but they add a timer to the
    main loop now, for a default keymap that has no prefixes.
  - Looking a key up down the mode stack when the top mode has no
    binding for it: Insert's typed letters would reach Normal's commands.
  - Command handlers stored in the registry: the shell, the editor view
    and later plugins each run their own, and a handler table would have
    to borrow all of them.
- **Revisit when:** vim mode (M7.2) needs bindings by typed character or
  a table shared by every mode; M7.4's mappings need timeouts; M15.6's
  plugins add a layer of bindings; a task builds the keymap viewer; or a
  user of a non-US layout reports that a binding names the wrong key.

## ADR-0065 — M4.2's editing commands live in `editor::edit`; Up and Down move by line with a goal column; long lines are read in a 10,000-byte window; `text`'s in-leaf edit is counted incrementally; the editor asks its owner for the clipboard; the default keymap follows VS Code's Linux defaults, Tab as 4 spaces

- **Status:** Accepted; ADR-0077 answers what it left to M4.3: an open file's rope and history live in its `workspace::buffers::Buffer`, which every editor of it edits (M4.13)
- **Date:** 2026-11-23
- **Context:**
  - M4.2 builds motions by grapheme cluster (what a reader sees as one
    character), word and line; the editing commands; multi-cursor
    editing through `Transaction::change_each`; undo and redo through
    `History`, one command one step and typing coalesced (ADR-0020); and
    the clipboard through the frontend. It is accepted on command tests,
    on no keystroke holding the main thread longer than one 16 ms frame
    on M1.1's crafted 100 MB line, and on a 10,000-caret keystroke on
    100 MB fitting in one frame, or an ADR recording the measured
    exception.
  - M1.1's risk: a grapheme query reads up to the end of the cluster it
    is in, and steps back over a run of combining marks or regional
    indicators, so on a crafted 100 MB line one query takes 0.5 to 1 s
    (`tidepool-bench`'s `text/grapheme/…` suites: 0.96 s inside one
    cluster, 1.03 s after the marks, 0.52 s between indicators). The
    step back never crosses a line break, so on a line of n bytes a
    query reads at most about n bytes.
  - M1.2's risk: `text/history/keystroke_10k_carets/100mb` takes 115 ms.
    Each of its 10,000 edits falls in a leaf of its own (4 KiB at most),
    and `rope::tree::edit_path` counts the leaf's bytes twice, before and
    after, to update its summary (bytes, chars, UTF-16 units and line
    breaks): about 11 µs an edit, a single insert's cost in
    `text/rope/insert/400kb` (9.3 µs) as much as in 100 MB.
  - The editor view (M4.1, ADR-0063) shows a rope and a selection, maps
    points to byte offsets and back for the rows on screen, cuts a line
    past 10,000 bytes (`view::MAX_LINE_BYTES`), and handles only the
    wheel. The binary shows no view until M4.3 opens a file. `gui` does
    not expose the window's clipboard (`platform::clipboard`, ADR-0042),
    where a paste is asked for and answered later by `Event::Pasted`.
  - The keymap engine (M4.6, ADR-0064) resolves keys going down to
    command ids, and reads the default keymap against the shell's
    registry, reporting any binding of an unknown command; typed text
    comes as `InputEvent::Text`.
  - On 2026-11-23 the user chose the recommended option of each of four
    questions: the editor asks for the clipboard and its owner carries
    it out, `gui` and the binary joining in M4.3; Up and Down move by
    line with a goal column, also with soft wrap on; long lines are
    read in a bounded window and `text`'s in-leaf edit becomes
    incremental; and VS Code's Linux defaults as the default keymap,
    with Tab as 4 spaces.
- **Decision:**
  - **Where:** `editor::edit` holds an `Editor`: an `EditorView` with
    the buffer's rope, its `History` and what the commands keep between
    keys (goal columns, a drag, the last whole-line copy). It runs the
    editing commands by id and answers the events its view's text area
    gets. M4.3 decides whether the rope and history move into
    `workspace::buffers` and puts editors in the shell; until then the
    binary shows none.
  - **Commands:** 40 commands with `editor.` ids, registered by the
    shell after its own 14, so the default keymap can bind them and the
    palette lists 54. Until M4.3 puts an editor in the shell, running
    one there does nothing.
    - Motions, each with a `…Select` twin that moves the head and keeps
      the anchor: `cursorLeft` and `cursorRight` (a cluster),
      `cursorWordLeft` and `cursorWordRight`, `cursorUp` and
      `cursorDown`, `cursorHome` and `cursorEnd`, `cursorTop` and
      `cursorBottom`, `cursorPageUp` and `cursorPageDown`.
    - Edits: `deleteLeft` and `deleteRight` (a cluster, or the
      selection), `deleteWordLeft` and `deleteWordRight`, `newLine`,
      `indent` and `outdent`.
    - `undo` and `redo`; `copy`, `cut` and `paste`; `selectAll`,
      `addCursorAbove`, `addCursorBelow`, and `cancel`.
  - **Motions:**
    - Left and Right with a selection collapse it to its start or end;
      every other motion moves each head, and the cursors merge as
      `Selection` merges them.
    - A word is a run of word characters, or a run of the separators
      ``` `~!@#$%^&*()-=+[{]}\|;:'",.<>/? ``` (VS Code's default
      `editor.wordSeparators`), judged by each cluster's first char;
      white space separates words. Ctrl+Right skips white space, then
      one run, and stops at the line's end; at the end it moves past
      the line break. Ctrl+Left is its mirror.
    - Up and Down move each cursor one line, to its goal column: the
      column it had when the vertical moves began, counting a tab to the
      next stop of 4 and every other cluster as one. Up on the first
      line goes to its start, and Down on the last to its end. With soft
      wrap on they still move by line.
    - Home goes to the line's first character that is not white space,
      or to its start when the cursor is there already. End goes to the
      line's end, before its break.
    - Page Up and Page Down move as many lines as rows fit in the view.
      Every command that moves the primary cursor scrolls it into view.
  - **The bound on a long line:** on a line of at most `MAX_LINE_BYTES`
    (10,000) bytes, a motion or deletion reads the rope's own grapheme
    boundaries, which stay within the line. On a longer one it reads a
    window: from the line's start, if that is at most 10,000 bytes
    back, or else 10,000 bytes back, to 10,000 bytes ahead or the line's
    end, copied out and read as a text of its own. So no keystroke reads
    more than about 20 KB for each cursor. Inside a cluster, a word or a run of marks or
    indicators longer than the window, the motion stops at the window's
    edge, on a char boundary, which may be inside a cluster; the view
    shows such a position at the cluster's start (ADR-0063). The goal
    column counts at most the line's first 10,000 bytes, as the view
    shows them, and a position past them counts as the cut's column.
  - **Editing:**
    - Typed text replaces each cursor's selection and leaves a caret
      after it.
    - Backspace and Delete delete each selection, or the cluster before
      or after a caret; at a line's end Delete deletes its whole break.
      The word deletions delete to where the word motions go.
    - Enter inserts the editor's line break (the text's first, LF if it
      has none, which M4.3 can set from the file) and the line's
      indentation, up to the cursor.
    - Tab inserts spaces to the next stop of 4 at each caret, and indents
      every line a selection spans by 4 spaces when it spans more than
      one. Shift+Tab removes up to 4 spaces, or one tab, from the start
      of each line a cursor is on.
  - **Undo steps:**
    - Every command commits one revision (`Group::New`).
    - Typing coalesces (`Group::Coalesce`) when it comes within
      `TYPING_WINDOW`, 1 s, of the last keystroke, with the cursors
      where it left them. Text that starts with white space after a
      character that is not starts a new step, so undo takes back a word
      at a time. Repeated `deleteLeft`, and repeated `deleteRight`,
      coalesce the same way, each its own kind.
    - Undo and redo restore the selection their step names, and scroll
      the primary cursor into view.
  - **The clipboard:**
    - `copy` and `cut` return a request to put a rope on the clipboard,
      which the owner carries out, and `paste` one to ask for the
      clipboard's text; the owner gives the answer to `Editor::paste`.
      M4.3 makes `gui` expose the window's clipboard and has the binary
      route `Event::Pasted`.
    - With every cursor a caret, copy and cut take each caret's whole
      line, its break included. A paste of the text the editor last
      copied that way inserts it above each caret's line, as VS Code's
      default does.
    - Several cursors copy their selections joined by the line break.
      A paste whose lines, a final break making no extra line, are as
      many as the cursors gives each cursor one line ("spread", VS
      Code's `editor.multiCursorPaste` default); any other paste goes
      whole to every cursor, one rope shared.
  - **Multi-cursor:** `addCursorAbove` and `addCursorBelow`
    (Shift+Alt+Up and Down) add a caret a line above the topmost cursor
    or below the bottommost, at its goal column, and make it primary.
    Alt+click adds a caret. Escape (`cancel`) leaves only the primary
    cursor, or, with one cursor, collapses its selection to its head.
  - **The mouse:** a primary press on the text area places a caret at
    the nearest boundary (`EditorView::point_to_byte`); Shift extends
    the selection to it, and Alt adds a cursor there; a drag extends the
    selection; a second press within 500 ms at the same place selects
    the word under it.
  - **The default keymap** (`keymaps/default.toml`, mode `insert`):
    Left, Right, Up and Down; Ctrl+Left and Ctrl+Right; Home and End;
    Ctrl+Home and Ctrl+End; Page Up and Page Down; each also with Shift
    to select. Backspace, Delete, Ctrl+Backspace and Ctrl+Delete; Enter;
    Tab and Shift+Tab. Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y; Ctrl+C, Ctrl+X
    and Ctrl+V; Ctrl+A; Shift+Alt+Up and Shift+Alt+Down; Escape.
  - **`text`'s in-leaf edit:** `edit_path` takes the leaf's old summary
    from its parent and counts only the bytes the edit removes and
    inserts, with one byte kept either side, so that a CR LF made or
    split at the edit's ends counts right. An edit then costs the leaf's
    copy, when a snapshot still shares it, and not two passes over it.
    No API changes.
- **Consequences:**
  - The task touches `editor`, `text` (the in-leaf edit and the batched
    apply), and `tidepool-bench` (the keystroke suites), with
    `keymaps/default.toml`, and in `tidepool` only a test that counts
    the default keymap's bindings, 45 now.
  - The registry holds 54 commands, but the palette lists the commands
    the shell runs, so it still lists 14, and the shell's golden scenes
    are unchanged, until M4.3 has the shell run the editing commands.
  - In a pathological cluster or word longer than 10,000 bytes, a motion
    lands inside it, and repeated presses walk through it 10,000 bytes
    at a time. A line under 10,000 bytes, and the first 10,000 bytes of
    a longer one, move exactly by its clusters.
  - Up and Down move by line in wrapped text, which VS Code moves by
    row. Moving by row is not part of any task yet.
  - Copying a large selection hands over a rope in O(log n). The
    frontend turns it into the clipboard's text, which costs O(n) on the
    thread that does it (M4.3).
  - A paste of up to `platform::clipboard::MAX_PASTE_BYTES` (64 MiB)
    builds its rope on the main thread, in O(n).
  - Every `Rope` edit that stays in one leaf gets cheaper, and so does
    everything that commits through `History`.
- **Alternatives considered:**
  - `gui`'s clipboard and the binary's wiring in M4.2: five crates, and
    wiring with no editor to serve until M4.3.
  - Up and Down by row with soft wrap on, as VS Code does: it lays out
    each cursor's line with the view's metrics, up to 5.5 ms for a
    10,000-byte line per cursor, and ties motion to the view.
  - Motions on a worker thread, applied by buffer version: exact on any
    line, but cursors lag behind keys, and the machinery is large.
  - Bounded grapheme queries in `text`'s engine: no copy of the window,
    but a new public API in layer 1 and a harder engine, when copying at
    most 20 KB, only on long lines, is cheap.
  - Recording the 10,000-caret exception without changing `text`: the
    115 ms is the leaf counting, which can go.
  - Tab inserting a tab character: Rust's and Markdown's conventions are
    spaces; the setting comes with M4.7.
  - Typing coalesced by time alone: one undo step can then take back a
    paragraph.
- **Revisit when:** M4.3 puts editors in the shell, or moves the rope
  and history into `workspace::buffers`; M4.7 adds settings for tabs,
  word separators or the clipboard; vim mode (M7.2) needs motions by
  typed character; a user asks for Up and Down by row in wrapped text;
  or `cargo xtask bench editor` shows a keystroke over 16 ms.

## ADR-0066 — M4.2's keystroke at 10,000 carets of a 100 MB file takes about 19 ms, over one 16.7 ms frame, and is accepted as the measured exception

- **Status:** Accepted
- **Date:** 2026-11-23
- **Context:**
  - M4.2 is accepted on "a 10,000-caret keystroke on 100 MB fits in one
    frame, or an ADR records the measured exception". The budget in
    `docs/00-overview.md` is a keystroke to pixels within 16 ms at p99 at
    1920 × 1080, and a 60 fps frame is 16.7 ms.
  - Before M4.2, M1.2's measurement of the commit alone was about 115 ms
    (`text/history/keystroke_10k_carets/100mb`, baseline 115 ms; 114 ms
    measured on 2026-11-23 at a load average of 4).
  - M4.2 made each in-leaf edit count only the bytes it changes, applied
    a change set of in-leaf edits in one walk of the tree, and stopped
    `change_each` from checking a cursor's own ends twice (ADR-0065). The
    commit alone then measured 13.4 ms (p95 14.2) at a load of 45.
  - `editor/keystroke/10k_carets_100mb_1080p` measures the whole
    keystroke: an `x` typed at 10,000 carets of a 100,248,344-byte file,
    the commit, the view's relayout of the lines on screen, its frame
    painted at 1920 × 1080, and the 10,000 replaced leaves freed. At a
    load average of about 4 on the reference machine, where the old code
    reproduced its baseline: 18.0, 18.7, 18.8 and 19.9 ms medians in four
    runs (p95 19.1 to 25.9 ms), and 18.7 ms (p95 19.5) pinned to one core.
  - What is left is mostly memory traffic, as each pass touches 10,000
    places in 100 MB: copying the 10,000 leaves the edits touch (about
    3 KB each), which the text before still holds for the step's
    `before`; four checks of 10,000 positions, each about 1.5 ms of cache
    misses; freeing the old leaves (about 2.5 ms); and the view's relayout
    and repaint of the text area.
  - On 2026-11-23 the user chose to record the exception and tick M4.2,
    rather than optimize first.
- **Decision:** a keystroke at 10,000 carets of a 100 MB file is an
  accepted exception to the keystroke budget: about 19 ms on the
  reference machine, about 2 ms over one frame. Keystrokes at fewer
  carets, on smaller files, and on M1.1's crafted 100 MB lines stay within
  the budget (the slowest crafted keystroke measured 631 µs, p95 785 µs).
- **Consequences:**
  - M4.2 is ticked with this exception; `docs/00-overview.md` names it
    beside the budget.
  - Each keystroke at 10,000 carets of a 100 MB file can miss the 60 fps
    frame it falls in, showing its edit a frame late.
  - The suite stays in `tidepool-bench`, so a change that makes it slower
    shows, and its baseline is recorded once the machine is idle.
- **Alternatives considered:**
  - The view keeping the layouts of the lines an edit did not touch,
    instead of laying out every line on screen after each step: about 1 to
    2 ms, but a change to M4.1's layout cache and its goldens.
  - Freeing the old text on another thread: about 2.5 ms, at the cost of a
    thread for large steps.
  - Fewer checks of the positions: the remaining checks guard input from
    callers and the history, and are not provably redundant.
  - Smaller leaves, so that each copy is smaller: changes the rope's shape
    and every cost measured on it.
- **Revisit when:** `editor/keystroke/10k_carets_100mb_1080p` measures more
  than 25 ms on the reference machine, or under 16.7 ms after a change to
  the view or the rope; M6.2 or M6.7 hold rope snapshots on workers, which
  moves the freeing off the main thread; or a user reports dropped frames
  with many cursors on a large file.

## ADR-0067 — M4.7's workspace: a folder is one canonical root whose ignore files follow gitignore(5); a trust grant covers the folders under it; settings are typed layers, the workspace's applied only once it is trusted, and written back through M1.5's document model

- **Status:** Accepted
- **Date:** 2026-11-23
- **Context:**
  - M4.7 builds `folder` (roots, `.tidepool/`, `.tidepoolignore` and
    `.gitignore` matching), `trust` (stored in user data) and `settings`
    (defaults, then the user's, then the workspace's, written back
    through M1.5's document model). It is accepted on: untrusted is the
    default and a trust decision persists; saving settings keeps unknown
    keys and comments; and an invalid value falls back to its default
    with a logged warning.
  - Earlier decisions left M4.7 more: ADR-0064 has it move the user's key
    bindings into `workspace::settings` and decide whether a workspace's
    settings may bind keys, and M4.6's security review asked that an
    untrusted workspace never add bindings; ADR-0060 has it replace the
    binary's reader of `[ui] side_panel` and `bottom_panel`; ADR-0063 and
    ADR-0065 say soft wrap and Tab's spaces become settings with it; and
    ADR-0064 says a user's binding needs a restart until M4.7 watches the
    settings. Watching files is M4.5's, which depends on M4.3, which
    depends on M4.7.
  - The user accepted ADR-0014 on 2026-11-23 and chose four options that
    day, each the recommended one: a trust decision covers the folder
    and every folder under it; a workspace's `.tidepool/settings.toml`
    applies only once the folder is trusted, its `[keymap]` included;
    ignore files follow Git's syntax, in every folder; and M4.7 builds
    the library and moves the binary's reading to it, leaving the editor
    settings to M4.3 and reloading to M4.5.
  - Git 2.43.0's `git check-ignore --no-index`, run on 2026-11-23 in a
    scratch repository, shows the rules followed below: a file in an
    ignored folder cannot be included again; `.git/info/exclude` is
    beneath every `.gitignore`, and a deeper `.gitignore` beats a
    shallower one; `**` crosses `/` only between slashes or at an end,
    and `x**y` matches `xzy` but not `x/y`; brackets never match `/`;
    `[]]z` matches `]z`; a pattern with an unclosed bracket or a final
    backslash matches nothing; a CR before the LF and unescaped trailing
    spaces are dropped; and a `.gitignore` that is a symbolic link is not
    read ("Too many levels of symbolic links").
  - `core::path::under` compares canonical paths by their components, so
    `/w/../etc` is not inside `/w` (ADR-0033). `text::file::save` writes
    through a temporary file and a rename, following links to their
    target (ADR-0025). `codec::toml::Document::set` changes one value
    and keeps every other byte, but cannot add an element to an array or
    remove a key (ADR-0031).
- **Decision:**
  - **A folder is one root,** `workspace::folder::Folder`, opened by its
    canonical path (`core::path::canonicalize`), which must be a
    directory. Its own files are in `.tidepool/` under the root, its
    settings in `.tidepool/settings.toml`. A workspace of several roots
    (M4.3) holds one `Folder`, and one trust decision, for each.
  - **Ignore files follow gitignore(5),** matched on a path's bytes with
    case kept, as Git does with `core.ignoreCase` off: blank lines and `#`
    comments, `\` escapes, `!` to include again, a leading or middle `/`
    anchoring a pattern to its file's folder, a final `/` for folders
    only, `*`, `?` and brackets (ranges, `!` or `^`, and the
    `[:alpha:]` classes) that never match `/`, and `**` as Git reads it.
    A file's UTF-8 byte-order mark is skipped. Each pattern is compiled to
    tokens and matched by stepping a set of states through the path, in
    time proportional to the path's length times the pattern's, with no
    backtracking.
  - **Which rule wins:** a `.git` file or folder is always ignored; a path
    inside an ignored folder is ignored; otherwise the `.tidepoolignore`
    files decide, the deepest first and the last matching pattern of a
    file, then the `.gitignore` files the same way, then the root's
    `.git/info/exclude`. So `.tidepoolignore` can include again what
    `.gitignore` ignores, as ripgrep's `.ignore` can. Only files in the
    root and below it are read: not those of the folders above it, nor
    Git's global excludes file, which needs Git's configuration (M8).
  - **Ignore files are untrusted input,** read whatever the folder's
    trust: each must be a regular file, in a folder reached from the root,
    neither of them through a symbolic link, as Git reads them; of at most
    256 KiB, 10,000 patterns and 4,096 bytes a pattern; and all the files
    one `Ignore` holds at most 1 MiB together, since a lookup costs about
    the path's length times the bytes of every pattern on its way, and a
    project could give each folder the same large file. A file past a
    limit, or one that cannot be read, is not used, and the error names
    it. `**/**/` compiles as one `**/`, which matches the same.
  - **Trust grants:** `trust.toml` in the user data folder holds
    `version = 1` and `folders`, an array of canonical paths. A folder is
    trusted when it is a grant or inside one (`core::path::under`). Only
    grants are stored: declining the prompt stores nothing. Trusting
    reads the file again, adds the grant, and saves it with
    `text::file::save`; revoking removes one grant, exactly. A file that
    cannot be read, is not TOML, has another version, an entry that is
    not an absolute path free of `.` and `..` and spelled as its names
    join (no `//`, no final separator), more than 4,096 grants, or more
    than 1 MiB grants nothing and is never overwritten: trusting
    fails, naming it, until the user fixes or removes it. A folder whose
    path is not UTF-8 cannot be trusted, since TOML holds only text.
  - **Settings are typed:** an owner declares each setting in a
    `settings::Schema`: a boolean, a whole number in a range, a string
    from a list of choices, or a table it reads itself (the keymap). A
    key is dotted segments of lowercase ASCII letters, digits and `_`,
    starting with a letter; `version` is reserved, and no key may be a
    prefix of another.
  - **Layers:** the defaults, then `settings.toml` in the user config
    folder, then the folder's `.tidepool/settings.toml`, which is not
    even read until the folder is trusted. A value that is not of its
    setting's kind, out of its range or not one of its choices falls back
    to the next layer below that has a valid one, or to the default,
    with a warning naming the file, the key and which value is used. A
    layer that cannot be used (not a regular file, larger than 1 MiB,
    unreadable, not TOML, or of a version other than 1) gives none of its
    values, with one warning. A missing `version` means 1. Unknown keys
    are ignored, and kept. For a table the top layer that has one wins,
    and each layer's table can be had for owners that merge them.
  - **Writing back:** `SettingsFile::write` reads the file again, refuses
    one that cannot be used rather than replace text it does not
    understand, sets the value with `Document::set` (and `version = 1`
    if the file has none), and saves it with `text::file::save`, making
    its folder if needed. A workspace's file is read and written only at
    `.tidepool/settings.toml` itself, never through a symbolic link at
    `.tidepool` or at the file, so that a setting never edits another of
    the project's files. Only booleans, numbers and strings are written in
    M4.7.
  - **The trust gate is checked where settings are resolved:** a
    workspace's `SettingsFile` is trusted only when
    `SettingsFile::workspace` or `workspace_from_bytes`, which ask a
    `TrustStore`, made it, and `Settings::resolve` uses no other, with a
    warning, and `write` refuses it. A grant is saved only once its text
    reads back as the same grants, so the next load never refuses it.
  - **The binary** reads `[ui] side_panel`, `bottom_panel` and `[keymap]`
    through `workspace::settings`, with their schema declared in `app`,
    once at start as before, and writes nothing yet. It has no folder
    until M4.3 opens one, so its workspace layer is empty until then.
    M4.3 declares and applies the editor's settings (soft wrap, Tab) and
    gives `editor::keymap` a trusted workspace's `[keymap]` layer; M4.5
    reloads the settings when they change.
  - **Fuzz targets:** `ignore`, which reads any bytes as an ignore file
    and matches paths, and `settings`, which reads any bytes as a
    settings layer, resolves and edits it, and reads them as a trust
    file (ADR-0027).
- **Consequences:**
  - `workspace` depends on `core`, `codec` and `text`; `platform`, which
    its row allows, is not needed yet. The task touches three crates:
    `workspace`, `tidepool` and `xtask`, for the fuzz targets' rows.
  - Trusting a folder trusts what is later cloned or unpacked inside it,
    and trusting a home folder trusts everything under it. The prompt
    (M4.3) must say so.
  - A file can be swapped for a link or a pipe between the check and the
    open; in an untrusted folder nothing of the project runs to do that,
    and in a trusted one the project can run code anyway.
  - Two Tidepools trusting folders at the same moment can lose one grant,
    since each reads, adds and renames; the loser's folder prompts again.
  - `trust.toml` and the folders made for settings get the default modes
    of the user's umask, as the logs do, so other local users may read
    which folders are trusted.
  - On case-insensitive file systems (macOS and Windows by default) a
    pattern of another case does not match, where Git would match with
    `core.ignoreCase` on; a nested repository's or submodule's
    `.gitignore` applies as part of the folder; and the `exclude` of a
    worktree, whose `.git` is a file, is not read.
- **Alternatives considered:**
  - A trust decision for exactly the folder trusted: the strictest, but
    every subfolder of a trusted repository prompts again, and trusting
    the parent already runs its children's build scripts.
  - Storing declines too: no repeated prompt, but a declined subfolder of
    a trusted folder has no clear answer.
  - A safe subset of a workspace's settings applied while it is
    untrusted, as VS Code's restricted settings: more help in an
    untrusted folder, but every setting must be judged, and a mistake
    runs project code.
  - Reading the `.gitignore` files above the root up to the repository's
    top, and Git's global excludes, as ripgrep does: closer to Git when a
    subfolder of a repository is opened, but it reads outside the folder
    and needs Git's configuration.
  - A defaults file in TOML, typed by example: one file to read, but no
    ranges or choices, and no way for plugins (M15) to declare theirs.
  - Merging tables across layers inside `settings`: one answer for every
    table, but the keymap reports each problem with its layer, which a
    merged table loses.
  - Replacing a settings or trust file that cannot be parsed: never
    stuck, but it destroys what the user wrote, or a newer version's file.
- **Revisit when:** M4.3 opens folders, shows editors, and gives the
  keymap a workspace layer; M4.5 watches the settings; M8 reads Git's
  configuration (global excludes, `core.ignoreCase`); M11 or M12 match
  paths on a case-insensitive file system; a user reports a path that
  Tidepool and `git check-ignore` disagree on; or settings need a value
  removed, or a table written.

## ADR-0068 — M4.3 splits: M4.10 gives `platform` file metadata and the process's user and group, M4.11 builds `workspace`'s buffers, file tree and session, M4.3 keeps the views and the binary; sessions live in the user data folder; a save that would change a file's links, owner or group asks; large files load whole and open read-only

- **Status:** Accepted; ADR-0069 has M4.11's save check its own temporary file just before the rename, in place of M4.10's rule; ADR-0070 splits M4.3 again, into M4.12 (a save's answer tied to its file), M4.13 (the editor's views) and M4.3 (the binary)
- **Date:** 2026-11-23
- **Context:**
  - M4.3 asks for `workspace`'s `buffers` (keyed by canonical path,
    loaded and saved on workers, with large-file mode above 16 MB and,
    before a save, ADR-0025's check of the file's link count, owner and
    group through `platform`), `session` and the file tree model of
    `files`, and the editor's explorer, open editors, tabs, splits and
    trust prompt. ADR-0067 left it more: opening folders in the binary,
    the editor's settings, the keymap's workspace layer, and three risks
    from M4.7's security review.
  - That reaches six or seven crates: `sys`, for the process's effective
    user and group, which `std` does not give; `platform`, for a file's
    link count, owner, group and permission bits, which `std` gives only
    through `std::os::unix`, behind a `cfg` that rule 5 keeps in `sys`
    and `platform`; `workspace`; `editor`; `tidepool`; `tidepool-bench`,
    for the budget of opening a 100 MB file in at most 1 s
    (`docs/00-overview.md`); and `xtask`, for the fuzz row of the session
    file, a parser of a file on disk (ADR-0027). `CLAUDE.md` asks that a
    task spreading past three crates be raised as probably mis-scoped.
  - On 2026-11-23, a scratch program outside the repository loaded a
    100 MB file of short lines with `text::file::load` in 0.41 to 0.47 s
    over three runs, in a release build on the reference machine with the
    file in the page cache: within the budget without loading in chunks.
  - `docs/subsystems/editor.md` says large-file mode is read-only by
    default, with no highlighting or language server, and loads in
    chunks.
  - On 2026-11-23 the user chose the recommended option of each of four
    questions: "Split in three"; sessions in the "User data folder"; a
    save that would split a link or change the owner or group asks "in
    place / replace"; and large files take a "Whole load, read-only".
  - M4.10's security review, the same day, found that a rule for a new
    file's owner and group misses more than the mount options it names:
    NFS's root squashing, an export's default, gives root's new files the
    anonymous user and group (65534 by default, exports(5)), and inside a
    user namespace (a rootless container, a Flatpak sandbox) unmapped ids
    read as the overflow id, 65534 by default (user_namespaces(7)), so a
    folder's group and a file's can look the same when they are not. It
    also found that the folder to ask about is the one holding the file
    the save reaches after links, which `text::file` does not expose, and
    suggested a check of the save's own temporary file just before the
    rename, exact on every file system; M4.11's `Decide first` line asks
    the user that.
- **Decision:**
  - **The split** (ADR-0024). Two new tasks, listed before M4.3:
    - **M4.10** (`platform: file metadata and the process's user and
      group (Linux)`), in `sys` and `platform`: a file's link count,
      owner, group and permission bits, following symbolic links as a
      save does; and the owner and group a file that this process creates
      in a folder gets, which on Linux is the process's effective user
      (`geteuid`) and, when the folder has the setgid bit, the folder's
      group, else the process's effective group (`getegid`). Other
      systems answer `Unsupported` until macOS (M11.8) and Windows
      (M12.2) add theirs.
    - **M4.11** (`workspace: buffers, the file tree model and session`),
      in `workspace`, `tidepool-bench` and `xtask`: `buffers`, the file
      tree model of `files`, `session`, a benchmark of opening a 100 MB
      file, and the session file's fuzz target.
    - **M4.3** keeps the views and the binary, the part that finishes
      what it promised: the explorer, open editors, tabs, splits and the
      trust prompt in `editor`, and in `tidepool` opening folders, the
      editor's settings, the keymap's workspace layer and the window's
      clipboard. It depends on M4.11 too. Its `Decide first` line asks how
      a folder is opened, what the trust prompt warns about or refuses,
      whether the explorer shows the files that ignore files hide, and
      what shape splits take.
  - **Sessions live in the user data folder,** one file a folder under
    its `sessions/`, named from the folder's canonical path, which the
    file also holds and which loading checks, so that two folders whose
    names collide never restore each other's. Nothing is written into the
    project, so `git status` shows nothing and an untrusted repository
    cannot ship a session.
  - **A save that would change a file's identity asks first.** Before
    saving over an existing file, `buffers` compares the link count,
    owner and group of the file the save reaches (links followed, as
    `text::file::save` follows them, ADR-0025) with what a new file in
    its folder would have (M4.10). When a rename would split a hard link
    (more than one link) or give the file another owner or group, the
    save stops and asks, with three answers:
    - **write in place,** which keeps the links, owner, group,
      permissions, access lists and extended attributes, but can leave
      the file part-written if Tidepool or the machine stops during the
      write;
    - **save as a new file,** the atomic save of ADR-0025, which splits
      the link or takes the saver's owner and group;
    - or **cancel**.
  - **Large files load whole, read-only.** A file of more than
    `text::file::LARGE_FILE_BYTES` (16 MiB) loads whole on a worker
    through `text::file::load`, like any other, and its buffer opens
    read-only until a command makes it editable. It gets no highlighting
    or language server when those come (M6.2, M6.7). Loading in chunks is
    not built, since the budget is met without it.
- **Consequences:**
  - Three changes to review in place of one, each within three crates,
    and M4.3's questions are asked when it starts, with buffers and
    sessions in place.
  - `sys` declares `geteuid` and `getegid`, which take nothing and cannot
    fail, as `safe` functions, as it declares `dlerror`, so `platform`
    calls them with no `unsafe` block; `platform` also reads
    `std::os::unix`'s metadata behind its Linux backend.
  - A write in place is not atomic: the user chooses it, warned, for a
    file whose identity matters more.
  - The check and the save are two steps, so a file changed between them
    (another link made, its owner changed) is saved as the check saw it.
  - A rule cannot see `bsdgroups`, file systems without Unix owners, NFS
    squashing or a user namespace's overflow ids, so an error, or an id
    that is the overflow id, counts as not knowing, and the save asks.
    M4.11 decides whether to check the save's temporary file instead.
  - A rename that changes neither links, owner nor group still drops the
    file's access list and extended attributes (ADR-0025), with no
    question.
  - A 100 MB file shows after about half a second on a worker, while the
    main thread goes on answering events; its whole text is in memory.
  - A session stays behind when its folder is deleted, and a moved
    folder starts without its session.
- **Alternatives considered:**
  - Splitting in two, everything under the views in one task: five
    crates, still past the rule.
  - Keeping M4.3 whole: one large review across six or seven crates.
  - Sessions in the folder's `.tidepool/session.toml`: they travel with
    the folder, but write into the project and can be shipped by an
    untrusted repository.
  - Always writing such a file in place: keeps its identity without a
    question, but a crash during the write can corrupt it.
  - Warning, then always replacing: the link splits or the owner changes
    each time the user goes on.
  - Learning the owner and group a rename gives by making a probe file
    in the folder: right on every file system, but it writes in the
    user's folder before each such save.
  - Loading in chunks now: more work, and a new loading interface in
    `text`, with no gain against the budget measured.
  - Large files editable at once: unlike the spec's read-only default.
- **Revisit when:** opening a 100 MB file takes more than 1 s on the
  reference machine; users ask to edit large files without the extra
  command; a session should travel with its folder; a file system is
  found whose new files take an owner or group other than M4.10's rule
  gives; or macOS (M11.8) or Windows (M12.2) add file metadata.

## ADR-0069 — M4.11's save checks its own temporary file just before the rename: `text::file` gains a two-step save and a write in place

- **Status:** Accepted
- **Date:** 2026-11-23
- **Context:**
  - ADR-0068 has `workspace::buffers` (M4.11) ask before a save whose
    rename would split a hard link or give the file another owner or
    group, and left M4.11 to decide how the save tells. M4.10 built
    `platform::file::metadata` (a file's link count, owner, group and
    permission bits) and `new_file_owner` (the owner and group a file the
    process makes in a folder gets, by Linux's rule: the effective user,
    and the folder's group when it has the setgid bit, else the effective
    group).
  - M4.10's security review found that the rule cannot see a file
    system mounted with `bsdgroups`, one without Unix owners (FAT, a
    share mapped to one user), or NFS's root squashing (exports(5)), so a
    check against it can miss a change or ask about one that does not
    happen. It also found that the folder to ask about is the one holding
    the file the save reaches after links, which `text::file` did not
    expose, and suggested reading the save's own temporary file just
    before the rename instead.
  - `text::file::save` (M1.3, ADR-0025) already works in steps inside:
    it follows the links to the target, creates a private temporary file
    beside it, writes, gives it the target's permissions and syncs it,
    then renames it over the target. Only the whole save is public.
  - Writing in place, ADR-0068's first answer to the question, needs a
    writer that opens the existing file and writes over it; nothing in
    Tidepool did that.
  - On 2026-11-23 the user chose "Check the temp file", the recommended
    option of M4.11's `Decide first` line, over M4.10's rule, accepting
    that `text` becomes a fourth crate of the task (with `workspace`,
    `tidepool-bench` and `xtask`), which `CLAUDE.md` asks to be raised.
  - M4.11's security review, the same day, found nothing critical or
    high. Its medium finding: `prepare` gave the temporary file the
    target's permissions before the check, while the file kept its own
    group, so in the very case the check is for (a setgid folder, a
    `bsdgroups` mount) that group could read the new text before the save
    asked, and a crash left it readable. Among its low ones: a save of a
    file that did not exist renamed over one that appeared while it wrote;
    and an answer to the question is not tied to the file it was asked
    about, since `platform`'s metadata has no device or inode number. The
    user chose that day to record the first two fixes here, before this
    record's first commit (recommended, as ADR-0025 was), and to leave the
    third to M4.3, which builds the question's dialog (recommended).
- **Decision:**
  - **A save in two public steps.** `text::file::prepare` follows the
    links, checks the target, and writes and syncs the temporary file:
    steps 1 to 4 of `save`, but for the permissions. The temporary file of
    an existing target stays as private as it was made (0600 on Unix).
    `prepare` returns a `PreparedSave`, which names the target it
    resolved and the temporary file, and whose `commit` gives the
    temporary file the target's permissions (without setuid and setgid),
    syncs it again, renames it and syncs the folder, steps 5 and 6.
    Dropping it removes the temporary file and leaves the target as it
    was. `save` does what it did, in the order it did it, with one sync.
  - **The check reads two real files.** Between the steps, `buffers`
    reads, through `platform::file::metadata`, the target the save
    resolved (its link count, owner and group) and the temporary file
    (the owner and group the file system really gave a new file there).
    The rename would split a link when the target has more than one, and
    change the owner or group when the two differ. Then it commits, or
    drops the prepared save and asks. A new file has nothing to compare,
    and commits, unless a file is found at its path by then: one that
    appeared while the save wrote, which it asks about rather than
    replaces (`SaveQuestion::appeared`).
  - **Unknown means ask.** An error reading either file, or an id equal
    to 65534 on either side (the default overflow id a user namespace
    shows for ids it does not map, user_namespaces(7), and NFS's
    anonymous id, exports(5)), counts as a change, so the save asks.
  - **A write in place.** `text::file::write_in_place` follows the links
    as `save` does, refuses anything but an existing regular file the
    user may write, then opens it without creating or truncating it,
    writes the encoded text over it, cuts it to the new length, and syncs
    it. The file keeps its links, owner, group, permission bits, access
    list and extended attributes. `buffers` runs it when the user answers
    "write in place"; "save as a new file" runs `save`.
  - `platform::file::new_file_owner` stays as M4.10 built it; `buffers`
    does not call it.
- **Consequences:**
  - The check is exact wherever the file system reports owners, NFS's
    squashing, `bsdgroups` and setgid folders included, since it reads
    the owner and group a new file really got.
  - The check runs microseconds before the rename, not before the
    write, so the window in which another process can change the target
    (make a link, change its owner) unseen is the length of two `stat`
    calls.
  - When the save asks, the temporary file was written for nothing and
    is removed: one wasted write of the file, only in that case. A large
    file opens read-only (ADR-0068), so this is rare above 16 MiB.
  - The temporary file is read by its path. Another user who may write
    the folder could swap it between the write and the check; that user
    could replace the target itself as easily, so nothing is lost
    against ADR-0025. While the caller looks, it is private, so no one
    else can open it and read the new text.
  - A prepared save syncs its temporary file twice, once with the text
    and once with the permissions; a plain `save` syncs once.
  - A file that appears at a new file's path after the last look and
    before the rename is still replaced; the window is one `stat`.
  - An answer is not tied to the file asked about: if the path names
    another file by the time the user answers, a write in place writes
    that one, and a save as a new file replaces it. M4.3 adds the device
    and inode number to `platform::file`'s metadata and to the question,
    and compares them before it acts.
  - Inside a user namespace whose overflow id is not 65534, or on a file
    system that reports no owners, an unmapped or missing id is not seen
    as unknown. Then the check compares what the system shows.
  - A write in place is not atomic: a crash or a full disk during it
    leaves the new text's start over the old file's end. The user
    chooses it, warned (ADR-0068).
  - `text`'s public API grows (`prepare`, `PreparedSave`,
    `write_in_place`, and three `FileStep`s for writing over a file,
    cutting it to length and syncing it); nothing in it breaks.
  - `new_file_owner` has no caller yet, besides its tests.
- **Alternatives considered:**
  - M4.10's rule, `new_file_owner` of the canonical path's folder, before
    anything is written: no change to `text`, but blind to `bsdgroups`,
    owner-less file systems and NFS squashing, with a wider window before
    the rename.
  - Making a probe file in the folder before each save: as exact, but a
    second file written into the user's folder, and still a window.
  - Keeping the prepared temporary file while the user answers: no
    second write, but a stray file in the user's folder for as long as
    the dialog stays open, which a crash leaves behind.
- **Revisit when:** a file system or sandbox is found whose new files
  report an owner or group that differs from what a rename gives them;
  the overflow id must be read from `/proc/sys/kernel/overflowuid`; or
  macOS (M11.8) or Windows (M12.2) add file metadata.

## ADR-0070 — M4.3 splits in three: M4.12 ties a save's answer to its file by device and inode, M4.13 builds the editor's views, M4.3 keeps the binary; folders open from the command line; the trust prompt refuses `/` and the home folder and warns about folders others may change; the explorer shows ignored entries dimmed; editor groups sit side by side, at most 4

- **Status:** Accepted; ADR-0077 splits M4.13 again, into M4.14 (the check of a folder before it is trusted, and the store's refusals, in `platform` and `workspace`) and M4.13 (the views, in `editor` and `ui`); ADR-0078 narrows the exemption of the process's own group to a group numbered as its user, and adds a warning about access control lists; ADR-0082 has M4.3 change `editor` too, a third crate
- **Date:** 2026-11-23
- **Context:**
  - After ADR-0068's split, M4.3 kept the views (explorer, open editors,
    tabs, splits, the trust prompt and the save's question) and the
    binary (opening folders, trust, the editor's settings, the keymap's
    workspace layer, the clipboard, the workers' channel and sessions).
    M4.11's security review then gave it one more piece (ADR-0069): an
    answer to a save's question is not tied to the file it was asked
    about, so M4.3 was to add the device and inode number to
    `platform::file::Metadata` and to `workspace::buffers::SaveQuestion`.
  - That reaches five crates: `platform` and `workspace` for the file's
    identity, `editor` for the views, `gui` for the window's clipboard
    (`platform`'s `set_selection` and `request_selection`, behind `Gui`)
    and a waker that worker threads can call, and `tidepool`.
    `CLAUDE.md` asks that a task spreading past three crates be raised.
  - M4.3's `Decide first` line asked four questions: how a folder is
    opened; which folders the trust prompt warns about or refuses (M4.7's
    review: a grant is a path, so it outlives its folder and trusts what
    is later made there, and it covers every folder inside it); whether
    the explorer shows the files that ignore files hide, so that an
    untrusted repository cannot hide `build.rs`, `.cargo/config.toml` or
    `.tidepool/settings.toml` from a user deciding whether to trust it;
    and what shape splits take. M4.11's session file already stores
    splits both ways, at most 8 deep, 16 panes a split and 64 groups;
    `ui`'s splitter divides two panes, so N groups side by side nest
    N − 1 splitters.
  - A native folder dialog would need the desktop portal over D-Bus, a
    socket that `AGENTS.md` rule 8 does not allow.
  - On the reference machine the umask is `0002` and project folders
    are mode 775, group-owned by the user's private group (Ubuntu's user
    private groups: a group of the user's own name with only that user
    in it). So a warning for any folder whose group may write it would
    show when opening Tidepool's own checkout.
  - On 2026-11-23 the user chose the recommended option of each
    question: "Split in three"; folders open from a "Command-line
    argument"; the trust prompt does "Refuse root/home, warn shared";
    the explorer does "Show dimmed everywhere"; splits are "Side by side,
    up to 4". Shown the private-group case, the user then chose "Others
    or a foreign group", also the recommended option, for the warning's
    rule. Starting M4.12 the same day, the user also chose, each the
    recommended option, that an answer can be made only from its
    question ("Answers made only from a question") and that the identity
    includes the birth time ("Device, inode and birth time"), both
    recorded here before this record's first commit, as those options
    said.
  - M4.12's security review, the same day, found nothing critical, high
    or medium. Its low findings: the write in place compared a kernel
    `stat` of the path with the question, while `text::file` resolves
    links itself and opens later, so a file renamed over in between, a
    chain of links past the kernel's 40 or a link into `/proc` could still
    be written untied; "unknown both times" acted on any failed look, not
    only where `platform` reads no metadata; `SaveQuestion::of` was
    public, so a caller could make a question, and so an answer, from
    metadata of its own; an answer could be used again, given to another
    buffer of the same file, or act after the file's names, owner or
    group changed since the question; "one `stat`" understated the
    window before a rename; and the platform test failed, rather than
    skipped, where birth times are equal. It measured the birth time's
    clock on the reference machine as coarse (2,000 files made back to
    back had 48 distinct birth times); the files a question compares
    differ because the question's look and the delete come between
    them. The user chose that day, each the recommended option, "Check
    the opened handle", which makes `text` a third crate of M4.12, and
    "One buffer, one question, once"; the other findings are fixed as
    the review suggested, recorded here before this record's first
    commit.
- **Decision:**
  - **The split** (ADR-0024). Two new tasks, listed before M4.3:
    - **M4.12** (`platform: a file's device and inode; workspace: a
      save's answer tied to its file`), in `platform`, `text` and
      `workspace`.
      `platform::file::Metadata` gains the file's identity: its device
      and inode number (`st_dev` and `st_ino`) and its birth time, where
      the file system reports one (`statx(2)`'s `stx_btime`), through
      `std`'s `stat` on Linux. The birth time is there because a file
      system may give a new file the inode number of one just deleted:
      on the reference machine's ext4, a file deleted and made again got
      the same inode number in each of 2,000 tries on 2026-11-23, and a
      different birth time in each. An answer is bound to one question
      of one buffer, and used once:
      - `SaveMode::InPlace` and `SaveMode::NewFile` hold a value that
        only the question makes, naming its buffer and the save that
        asked, so no save writes in place, or skips the check, without a
        question behind it. `SaveQuestion` has no public constructor.
      - A buffer keeps the question its last save asked until its next
        save starts, which takes it: an answer to it does what it says,
        any other answer runs as `SaveMode::Check`, and an answer given
        to another buffer's save is an error.
      - "Write in place" checks the file it opened: `text::file`'s
        `write_in_place_if` gives the opened file to a check before a
        byte is written, which compares its identity
        (`platform::file::metadata_of`) with the question's. Another
        file, or none, and the save runs as `SaveMode::Check`, which asks
        again when the file now there needs it, or makes the file anew.
      - "Save as a new file" asks the question again after it prepares
        the temporary file, and renames only when that question is the
        one answered (the same target, identity, names, owner and new
        owner) or there is none to ask; otherwise it asks the new one.
      - Where `platform` reads no metadata (macOS and Windows until
        M11.8 and M12.2), nothing known when asked and nothing known now
        counts as the same file, as the save always did there. A look
        that failed for any other reason never counts: "save as a new
        file" answers such a question only by asking again, and "write
        in place", which needs only the file's own identity, writes only
        when that identity was read and is the opened file's.
      - Tickets, which name a save and so the question it asks, come from
        one counter for the process, so an answer made by one `Buffers`
        answers nothing in another (M4.12's second review).
    - **M4.13** (`editor: explorer, open editors, tabs, splits, the
      trust prompt and the save's question`), in `editor` and
      `workspace`, with golden scenes drawn by the binary's
      `tests/golden.rs`, as ADR-0060's are: the views, over
      `workspace`'s `files`, `buffers` and `session`, and in
      `workspace::trust` the check of a folder before it is trusted
      (below).
    - **M4.3** keeps the binary, the part that finishes what it
      promised ("round-trips in the window"): in `gui`, the window's
      clipboard and a waker; in `tidepool`, opening a folder, its
      `TrustStore`, the editor's settings, the keymap's workspace layer,
      settings resolved again when trust changes, the clipboard routed
      to the editor, the worker threads and their channel to the loop,
      and the session restored. It depends on M4.12 and M4.13.
  - **A folder opens from the command line.** `tidepool [FOLDER]`
    (`cargo tp -- .`) opens one folder and restores its session. Without
    the argument the title strip says `NO FOLDER`, as it does now. A
    command that takes a typed path, and switching folders while one is
    open, wait in the backlog.
  - **The trust prompt refuses the widest folders and warns about ones
    others may change.**
    - It refuses to trust `/`, the user's home folder, and any folder
      that contains the home folder, since a grant covers every folder
      inside it. Such a folder still opens, untrusted. The refusal is
      enforced in `workspace::trust`, not only in the prompt: the store
      will not grant such a folder, and a grant of one found in
      `trust.toml` (written by hand) trusts nothing, with a warning in
      the log.
    - It warns, then lets the user trust, when the folder or any folder
      above it, up to `/`, may be changed by someone else: its write bit
      for others is set (sticky or not, as on `/tmp`); or its write bit
      for its group is set and that group is not the process's effective
      group; or it is owned by a user other than the process's effective
      user and root. Every level counts, because a grant outlives the
      folder: once any folder on the path is deleted or renamed, whoever
      may write the folder above it can make the path name their folder.
      The user's own private group never warns.
    - Unknown means warn: a folder on the path whose metadata cannot be
      read, an owner or group that is the overflow id 65534 (ADR-0069),
      or a system whose metadata `platform` cannot read yet.
    - The prompt says that trusting a folder trusts every folder inside
      it.
  - **The explorer shows every entry.** Ignored entries show dimmed, in
    every folder, trusted or not, `.git` and `target/` included and, as
    every folder, collapsed until opened. Nothing an ignore file names
    is hidden. A setting to hide them may come later.
  - **Editor groups sit side by side, at most 4.** Ctrl+\ splits the
    active editor into a new group to its right, and Ctrl+1 to Ctrl+4
    focus a group, as Visual Studio Code binds them. A session whose
    layout has stacked splits, or splits inside splits, is laid out side
    by side in the order its groups appear; a fifth group and the ones
    after it give their editors to the fourth.
- **Consequences:**
  - Three changes to review, each within three crates: M4.12 in three
    (`platform`, `text` and `workspace`), M4.13 in two plus a test file
    of the binary, and M4.3 in two.
  - M4.12 changes `platform::file::Metadata`, a struct with public
    fields, so code that builds one by its fields (`workspace`'s unit
    tests) changes with it; `workspace::buffers::SaveMode`, whose
    `InPlace` and `NewFile` can no longer be named without a question,
    so a plain atomic save is `SaveMode::Check`; and
    `SaveQuestion::of`, which is gone. Both crates are at 0.1 and
    unpublished; nothing outside `workspace`'s tests used them. `text`
    and `platform` only gain functions (`write_in_place_if`, `InPlace`,
    `metadata_of`).
  - Where the file system reports no birth time, the identity is the
    device and inode alone, and a file deleted and made again at the path
    can pass for the one asked about. Where its clock is coarse, two
    files made within one tick of it can share a birth time; a question
    always reads the file, and a delete comes before the new file, which
    on the reference machine moved the clock on in every try.
  - A save of a file another program replaced by a rename (as many
    editors save) after the question was asked runs as a checked save:
    the user's answer was about a file that is no longer there. A write
    in place of a file deleted meanwhile makes it anew, with a new file's
    permissions, as a checked save of a deleted file does.
  - A write in place compares the file it writes into, so no window is
    left between its check and its write. A save as a new file looks just
    before its commit, which still gives the temporary file its
    permissions and syncs it before the rename, so a file renamed over
    the path during that sync is not seen, as for a checked save
    (ADR-0069).
  - The caller has to keep nothing but the question it shows: a stale
    or repeated answer asks again rather than acting.
  - Opening Tidepool from a desktop launcher, with no argument, shows
    `NO FOLDER` and no way to open one until the backlog's command is
    built.
  - A hand-written grant of the home folder in `trust.toml` stops
    working from M4.13, with a warning in the log.
  - A folder under another user's folder, or inside a group-writable
    team folder, warns each time it is about to be trusted; the user can
    still trust it.
  - On macOS and Windows, until M11.8 and M12.2 read metadata, every
    trust prompt warns.
  - A trusted repository's explorer shows `target/` dimmed; reading a
    folder is still one level at a time, at most 10,000 entries (M4.11),
    so a large ignored folder costs nothing until it is opened.
  - At most 4 groups: about 240 logical pixels each at 1280 wide with
    the side panel shown.
- **Alternatives considered:**
  - Splitting in two, with the views and the binary in one task: three
    crates, but one very large change to review.
  - Keeping M4.3 whole: five crates in one review.
  - Opening folders with a typed path too, or only: a path prompt, error
    toasts and switching folders at run time (saving the old session,
    asking about unsaved buffers), more work than the acceptance
    criteria need.
  - Warning about `/`, the home folder and shared parents but allowing
    them after a confirmation: one mistaken click trusts everything in
    the home folder.
  - Refusing every folder others may change: refuses `/tmp` and shared
    team folders outright.
  - Warning when the parent's group may write, whatever the group: shows
    for nearly every folder under user private groups, so the warning
    stops meaning anything.
  - Warning only when others may write: never a false alarm, but misses
    a team folder such as `/srv/team` (mode 2775).
  - Hiding ignored entries in trusted folders only, or everywhere but a
    list of risky files: two behaviors to test, or a list that can miss
    a file that runs code.
  - Splits both ways, up to the session's limits: directional focus,
    nested splitters and rules for merging on close, much more to build
    and test; or side by side up to 8, about 120 pixels a group at 1280.
- **Revisit when:** users ask to open a folder from inside Tidepool or
  to switch folders; a warning shows for a folder that no one else can
  change, or none shows for one that someone can; users ask to hide
  ignored files or to split editors downward; or macOS (M11.8) or
  Windows (M12.2) add file metadata.

## ADR-0071 — Tidepool adopts Doctrina's portable rules and skills: six rules copied into `.claude/rules/` with Tidepool's values, ten skills copied as they are; the owner's GitHub account is an allowed publisher; no coverage or mutation command yet, and benchmarks still report without failing

- **Status:** Accepted; ADR-0072 changes `commits.md`'s **Git access** from "read-only" to "commit on request", narrowed to commits the user asks for
- **Date:** 2026-11-24
- **Context:**
  - Doctrina (<https://github.com/jabbott-iii/Doctrina>) is the owner's
    library of portable rules and skills for coding agents. A repository
    copies a rule into its `.claude/rules/`, keeps the rule's general text
    as it is, and fills in its "Project details", one value a bullet, which
    the rest of the rule refers to by bold names such as **Git access**. A
    skill is copied exactly: it has no values of its own, and refers to the
    rules' values by those names.
  - On 2026-11-24 the user asked to import Doctrina's `rules/rust.md`,
    `commits.md`, `roadmap-and-docs.md`, `dependencies.md`, `testing.md`,
    and `writing.md`, and every skill in its `skills/`, which were read at
    Doctrina's commit `3afa240268a22ebb0c55b7bece9a77b70f159c27` (its `main`
    that day). The same day, before the import, the user removed Tidepool's
    own `.claude/rules/docs-writing.md`, `docs-and-roadmap.md`, and
    `dependencies.md`, whose jobs the new rules take over.
  - Four things conflicted, since a copy keeps Doctrina's general text:
    - Doctrina has a `next-task` skill, and so did Tidepool.
    - `testing.md` asks for a coverage command with a floor, a mutation
      command, and performance budgets that fail the build. The coverage and
      mutation tools it names (cargo-llvm-cov, cargo-mutants) are
      third-party crates, which `AGENTS.md` rule 1 rules out; Rust's own
      `llvm-tools` component would need a program other than `cargo` run
      from `xtask`, which ADR-0017 does not allow; and ADR-0035 has `cargo
      xtask bench` mark a slower median without failing, since the budgets
      are measured on the reference machine, not on CI's runners.
    - `dependencies.md` counts packages from its **Allowed publishers** as
      first party, so that they need no exception, while `AGENTS.md` rule 1
      and `docs/02-dependency-policy.md` let no crate from outside this
      workspace in, the owner's own included ("Port the code instead").
    - `commits.md` writes a summary line in the imperative (`fix(core):
      reject varints …`) and leaves the scope out when a change spans
      several areas, where the removed `docs-writing.md` wrote a noun
      phrase, the way the roadmap names tasks (`feat(text): encodings and
      atomic save (M1.3)`), and two areas as `(platform,core)`.
- **Decision** (the user chose, on 2026-11-24, to replace Tidepool's
  `next-task` with Doctrina's, to adopt `testing.md` with values that say
  "none" where Tidepool has no tool, to make the owner's own accounts the
  **Allowed publishers**, and to adopt Doctrina's commit form):
  - **Six rules,** copied into `.claude/rules/` with their general text
    unchanged and every "Project details" value filled in for Tidepool:
    `writing.md`, `commits.md`, `dependencies.md`, and `testing.md`, which
    Claude Code loads in every session, and `rust.md` and
    `roadmap-and-docs.md`, which it loads for the files their `paths` name.
    Tidepool's other rules (`ai-context.md`, `ci-workflows.md`,
    `parsers.md`, `toolchains-and-secrets.md`, `ui-style.md`, and
    `unsafe-and-ffi.md`) stay as they are.
  - **Ten skills,** copied into `.claude/skills/` exactly: `build-course`,
    `build-language-packs`, `draw-diagrams`, `fix-doc-drift`, `next-task`,
    `phase-gates`, `security-sweep`, `set-up-github`, `simplify-code`, and
    `sweep-code`. Doctrina's `next-task` replaces Tidepool's: the steps only
    Tidepool's had (the subagent that owns each crate, the mandatory
    `security-reviewer`, license headers, crate READMEs) are in `CLAUDE.md`
    and `AGENTS.md` already. Tidepool keeps its own `add-ffi-binding`,
    `add-managed-tool`, `evaluate-dependency`, `record-decision`, and
    `verify`.
  - **A copy changes only in its "Project details".** A change to a rule's
    general text, or to a skill, is made in Doctrina and copied here again,
    as Doctrina's `AGENTS.md` says.
  - **Commits** follow `commits.md` from this record on: a summary line in
    the imperative, one scope or none, `chore` for the rules, skills, and
    settings in `.claude/`, and the task ID at its end. Earlier commits keep
    their forms.
  - **The owner's GitHub account, `https://github.com/jabbott-iii`, is the
    Allowed publishers.** A crate whose every owner and whose source are
    that account's is first party, and needs no exception once it passes the
    checks in `dependencies.md`, its whole tree being first party. It is
    still listed in `docs/02-dependency-policy.md`, pinned (a Git dependency
    to a full commit hash), and admitted by `xtask/deps-allowlist.txt` in
    the change that adds it, which the user approves; `cargo xtask deps` is
    unchanged, and refuses any source that the allowlist does not name.
    Third-party crates stay out, as ADR-0001 says.
  - **`testing.md` is adopted with two departures,** which its values state:
    no **Coverage command**, **Coverage floor**, or **Mutation command**,
    since none can run without a third-party crate or a change to ADR-0017;
    and **Performance budgets** that `cargo xtask bench` reports against its
    baseline and never fails on, as ADR-0035 has it.
- **Consequences:**
  - Good: Tidepool's rules for writing, commits, dependencies, tests, Rust,
    and its documents are the ones the owner's other repositories use, and
    the skills (`/security-sweep`, `/sweep-code`, `/simplify-code`,
    `/fix-doc-drift`, `/draw-diagrams`, `/phase-gates`,
    `/build-language-packs`, `/set-up-github`, `/build-course`, and
    `/next-task`) are there for the user to start; each is user-only.
  - Bad: nothing here checks that a copy still matches Doctrina. Doctrina's
    own check compares `.claude/rules/` with its `rules/` and
    `.claude/skills/` with its `skills/`, which Tidepool does not have; a
    check needs a checkout of Doctrina at a known commit beside this one.
  - `build-course` relies on `teaching-materials.md`, which is not imported,
    so it says so and stops when started. `phase-gates` finds **Gate
    evidence** "none", since Tidepool's milestones keep free-form exit
    criteria.
  - Roadmap tasks written from now on put their `Note:` and `⏳ needs` lines
    first, under the title, as `roadmap-and-docs.md` shapes a task; existing
    tasks keep their order until they are changed. New decision records name
    the user's choice on the decision line itself.
  - Commit summaries change form, so `git log --oneline` shows three forms:
    the area first before 2026-11-22, a noun phrase until this record, then
    the imperative.
  - A crate the owner publishes may now be proposed instead of porting its
    code, a change from "Port the code instead" in
    `docs/02-dependency-policy.md`; until one is, `Cargo.lock` holds only
    workspace packages, as before.
  - Nothing measures test coverage or catches untested mutations; reviews
    may make mutations by hand and report them, as M4.12's did. A budget can
    still regress without failing a check.
  - Some of the removed rules' lines are not restated by a copy: the
    checklist for a new member (most of it checked by `cargo xtask crates`
    and `unsafe-audit`, and stated in `AGENTS.md`), that a `build.rs` may
    only emit `cargo:` directives and compile no C, and the roadmap's old
    task order. `writing.md` asks that text shown in capitals be written in
    normal case and uppercased by styling; `ui`'s widgets uppercase their
    labels as they paint them, but some of the shell's labels are written in
    capitals in `editor::shell::commands`, which is left until that code
    changes.
- **Alternatives considered:**
  - Keeping Tidepool's `next-task` beside Doctrina's other skills: two
    versions of one skill, drifting apart.
  - Planning to enforce the budgets, superseding ADR-0035: CI's runners are
    not the reference machine, so limits there need wide margins or a runner
    of the owner's own.
  - Leaving `testing.md` out: the skills that read its values would find
    them missing.
  - **Allowed publishers** "none": every crate outside the workspace stays
    third party, as rule 1 said.
  - Holding off on `commits.md`, keeping the noun-phrase form: the skills
    that read **Git access** and the other commit values would find them
    missing.
- **Revisit when:** Doctrina changes a rule or skill copied here; a coverage
  or mutation tool can run without a third-party crate or a change to
  ADR-0017; a crate the owner publishes is proposed; or a budget regression
  reaches `main` unnoticed.

## ADR-0072 — Agents commit when the user asks; amending, rebasing, merging, tagging, pushing and rewriting history stay the user's

- **Status:** Accepted
- **Date:** 2026-11-24
- **Context:**
  - From the start, `AGENTS.md` rule 11 made Git read-only for agents:
    an agent left every change uncommitted for human review and proposed a
    commit message, and `.claude/settings.json` denied `git commit`.
    ADR-0071 recorded the same rule as `commits.md`'s **Git access**,
    "read-only".
  - On 2026-11-24 a `/set-up-github` run left four commits for the user to
    make. The user asked for the rule to allow committing at the user's
    request, and for the agent to make those commits.
  - Doctrina's `commits.md` has three levels of **Git access**:
    "read-only", "stage on request", and "commit on request", which also
    lets an agent push, force-push, amend, rebase, merge, or tag when the
    user asks for that action.
  - An agent never loosens its own permission settings, even when asked,
    so the user changes `.claude/settings.json` themselves.
- **Decision** (the user's, on 2026-11-24):
  - The session the user talks to stages and commits only when the user
    asks for it in the current conversation. It stages by path, never with
    `git add -A` or `git add .`, checks what is staged before each commit,
    and uses the message it proposed, with no attribution lines. A request
    covers the commits it names, and never carries over to later work.
  - Without a request, nothing changes: an agent leaves its changes
    uncommitted and proposes a commit message.
  - Amending, rebasing, merging, tagging, pushing, force-pushing, and
    rewriting history stay the user's, even when asked, because the user
    asked for commits only. `commits.md`'s **Git access** is "commit on
    request", narrowed to that.
  - A subagent commits nothing.
  - `.claude/settings.json` asks before `git add` and `git commit`, where it
    denied `git commit`, and denies `git commit --amend`.
- **Consequences:**
  - Good: finished work goes into commits with the messages `commits.md`
    describes in one step, and each commit still waits for the user's
    request and Claude Code's prompt.
  - Bad: an agent's mistaken commit is the user's to undo, with a new
    commit or `git reset`. The prompts are guardrails, not a security
    boundary: a command can slip past a pattern, and then only the rule
    holds. A commit from a working tree with changes the user hasn't seen
    could carry them, which staging by path and checking what is staged
    guard against.
- **Alternatives considered:**
  - "Stage on request": the user would still make every commit.
  - Doctrina's whole "commit on request", with pushes and the rest on
    request: the user asked for commits only, and a push to `main` runs CI
    and CodeQL, and then publishes the demo page.
  - Keeping Git read-only: the user asked to change it.
- **Revisit when:** the user asks an agent to push, amend, or open a pull
  request; or an agent commits something the user did not ask for.

## ADR-0073 — Plugins run on Ferrolua, the owner's own scripting language and interpreter, from crates.io behind `tidepool-script`, interpreter only; Tidepool's interpreter tasks leave for Ferrolua's roadmap; ADR-0061's sandbox, host and plugin thread stay

- **Status:** Accepted: on 2026-11-24 the user chose Ferrolua in place of
  an interpreter of Tidepool's own, and chose the same day, from the
  agent's options, the four points marked as theirs below. The rest is
  the agent's draft, which carries ADR-0061's accepted requirements over
  to Ferrolua. On 2026-11-25 the user said that Ferrolua is renamed
  Lunaferra (<https://github.com/jabbott-iii/Lunaferra>), and its
  crates and command with it (`lunaferra`, `lunaferra-jit`,
  `lunaferra lsp`); that day only its GitHub repository had the new
  name. On 2026-12-29 the user said that Lunaferra is now Lunite
  (<https://github.com/jabbott-iii/Lunite>), its name since 2026-12-21,
  with its crates and command (`lunite`, `lunite-jit`, `lunite lsp`).
  Its files end in `.lit`, so a plugin's script is `init.lit`, as the
  decision below allows. This record keeps the names it was written
  with, and ADR-0074 and ADR-0075 the name Lunaferra; the other
  documents use the new ones.
- **Date:** 2026-11-24
- **Context:**
  - ADR-0061 (plugins are Lua 5.5 scripts run by `tidepool-lua`, an
    interpreter of Tidepool's own in safe Rust) plans the whole
    interpreter in `crates/lua`, layer 1, with `core` only: the lexer,
    parser and compiler (M15.1); the virtual machine, garbage collector
    and coroutines (M15.2); and the sandboxed standard library (M15.3).
    The overview sizes it XL (over 6,000 lines). ADR-0062 vendors the
    official Lua 5.5.1 test suite into `crates/lua/tests/` in M15.1. No
    M15 task is started, and `crates/lua` does not exist.
  - On 2026-11-24 the user said: "Instead of building lua on this
    project for customization and scripting, we will use ferralua." Asked
    the same day, the user confirmed that this is Ferrolua
    (<https://github.com/jabbott-iii/Ferrolua>, MIT license), whose only
    collaborator on GitHub is the user's account.
  - Ferrolua's plans, from its documents at its commit `43a891b` of
    2026-11-24, which hold its rules, design, decision log and roadmap,
    and no Cargo workspace, code, or crate on crates.io:
    - a language of its own, derived from Lua 5.5: Lua's statements,
      values and libraries, with Python's operators, indexes that start
      at 0, and ranges that stop before their end (its ADR-0023,
      accepted). Running Lua code unchanged is one of its non-goals. It
      adds optional types, classes, compound assignment and a strict
      mode;
    - one crate for hosts to embed, `ferrolua`, over crates for the
      syntax, bytecode, compiler, virtual machine and standard library;
    - a just-in-time (JIT) compiler (one that turns bytecode into
      machine code while a script runs), `ferrolua-jit`, for x86-64,
      behind `ferrolua`'s `jit` feature, off by default (its ADR-0022,
      accepted). Without the feature, no Ferrolua code with `unsafe` is
      built (its `docs/specs/ferrolua.md`, invariant 5);
    - memory freed by reference counting, with a loop collector that
      runs at points the host fixes (its ADR-0018), and objects that
      print as IDs, never as memory addresses (its ADR-0019);
    - the virtual machine as the sandbox (its ADR-0014, proposed). A host
      picks each state's libraries. Its `SAFE` preset is the base library
      with `load` for source text only and without `dofile` and
      `loadfile`; `string` without `dump`; `table`, `math`, `utf8` and
      `coroutine`; and `os.time`, `os.clock`, `os.date` and
      `os.difftime`. `io`, `debug`, `package`, the rest of `os`, and
      precompiled chunks are off. `require` exists only with a loader the
      host supplies, and C modules never load;
    - limits on memory, on the instructions of each call from the host
      (counting the work inside library calls and a table's probe steps),
      on call depth, and on a chunk's size and nesting. A limit's error
      passes every `pcall` to the host (its `docs/specs/sandbox.md`). No
      way for another thread to stop a running call is planned;
    - a state used from one thread at a time; whether it may move
      between threads is settled in its M3.1;
    - a `ferrolua` command with `run`, `check`, `lint`, `fmt` and `sast`,
      and a language server and a debug adapter (its ADR-0015);
    - the interpreter on Linux x86-64 first (its M2), with Linux and
      macOS on AArch64 and Windows on x86-64 in its backlog (its
      `docs/03-platforms.md`);
    - a minimal embedding API in its M2.14, the full one in M3.1, limits
      in M3.2 and the library allowlist in M3.13; its first crates.io
      release in M12, its last milestone, after the JIT, the type
      checker, the linter and the language server;
    - Rust 1.100.0, with `rust-version = "1.100"`.
  - Nadir, the owner's engine, chose Ferrolua for its scripting the same
    day: from crates.io by exact versions, behind one crate, without the
    JIT (its ADR-0079 and ADR-0082).
  - Tidepool's rules that bear on it:
    - no third-party crates (`AGENTS.md` rule 1, ADR-0001). A crate is
      first party when every owner its registry lists, and the repository
      it is built from, belong to the owner's GitHub account (ADR-0071).
      It is still listed in `docs/02-dependency-policy.md`, and
      `xtask/deps-allowlist.txt` admits it;
    - `cargo xtask deps` approves a crates.io package only at the exact
      version the allowlist lists with its ADR, declared as `=version`;
      it approves no Git source;
    - `unsafe` only in `sys` and `platform` (rule 4), which
      `cargo xtask unsafe-audit` checks in this repository's files only;
    - the targets: Linux x86_64, macOS 13 and later as a universal binary
      (x86_64 and aarch64), and Windows 10 1809 and later on x86_64;
    - Rust 1.99.0 in `rust-toolchain.toml`. Cargo refuses to build a
      crate whose `rust-version` is newer than the toolchain;
    - Tidepool is Apache-2.0, and each package carries `LICENSES.txt`
      (`docs/05-release.md`). The MIT license asks that its copyright and
      permission notice go with every copy, and Tidepool's binary would
      hold a copy of Ferrolua's code;
    - the demo page counts as third party every package that is not a
      workspace member (`xtask/src/site.rs`).
- **Decision** (the user chose Ferrolua on 2026-11-24, and, the same
  day, Ferrolua's own language for plugins, crates.io by exact versions,
  the interpreter without the JIT, and a thin `tidepool-script` crate):
  - **Ferrolua runs plugins.** Tidepool writes no lexer, parser,
    compiler, virtual machine, collector or standard library, and
    `tidepool-lua` is not created.
  - **Plugins are Ferrolua scripts** (the user's choice), in the language
    of Ferrolua's `docs/specs/language.md`, not Lua 5.5. Where ADR-0061
    says Lua 5.5, read Ferrolua's language. A plugin's folder keeps
    `plugin.toml` and `init.lua`, unless Ferrolua settles on another
    extension for its scripts, which use `.lua` today.
  - **`tidepool-script`** (the user's choice; `crates/script`, layer 1,
    with `core` as its only workspace dependency) is the one crate whose
    manifest names Ferrolua. It makes each plugin's state with the
    library and limits ADR-0061 keeps, sends `print` to the plugin's log,
    gives `require` a loader that reads only the plugin's own folder, and
    returns errors with their tracebacks. No Ferrolua type appears in its
    public API, so replacing Ferrolua changes one crate. `editor::plugins`
    stays the host, and `editor` gains an edge to `script` in the
    dependency matrix, in place of ADR-0061's edge to `lua` (M15.5).
  - **First party, from crates.io by exact versions** (the user's
    choice). Ferrolua's crates count as first party under ADR-0071 while
    the user's account is their only owner on crates.io
    (`cargo owner --list`), their source is the Ferrolua repository, and
    their tree holds only Ferrolua's crates. Each is declared as
    `=x.y.z`, in `tidepool-script`'s manifest only, listed in
    `xtask/deps-allowlist.txt` as `name version ADR-0073`, and listed in
    `docs/02-dependency-policy.md`. Tidepool takes no Git or path
    dependency on Ferrolua. Updating Ferrolua is a change of its own: it
    runs the tree commands of `.claude/rules/dependencies.md` before and
    after, and rereads the manifests of the crates Tidepool links for
    `unsafe` and for dependencies from outside Ferrolua.
  - **The interpreter only** (the user's choice). `ferrolua`'s `jit`
    feature stays off, and no feature of `tidepool-script` turns it on, so
    `Cargo.lock` holds no `ferrolua-jit`, and none of the Ferrolua code
    that Tidepool links contains `unsafe`. Turning the JIT on needs an ADR
    of its own.
  - **What Ferrolua must give Tidepool,** each tested in Ferrolua and
    again through `tidepool-script`:
    1. A state with exactly ADR-0061's library, which Ferrolua's `SAFE`
       preset is.
    2. ADR-0061's limits: a memory cap for each state, an instruction
       limit for each call (ADR-0061's fuel) that counts the work inside
       library calls, a call depth, and limits on a chunk's size and
       nesting, none of which `pcall` catches.
    3. A way for another thread to stop a call that is running, as
       ADR-0061 requires.
    4. `require` only through the host's loader, never a C module, and
       no precompiled chunks.
    5. No memory address in anything a script can print or compute.
    6. Errors that name the chunk and the line.
    7. Every crate Tidepool links builds, and passes its tests, on
       Tidepool's targets with Tidepool's pinned toolchain.
    8. Fuzzing of its parser, compiler and virtual machine, which its
       testing rule plans.
  - **What stays from ADR-0061:** the plugin API and its grants, shown
    before a plugin is enabled; the two plugin folders; every plugin off
    until the user enables it, and a workspace's plugins only once it is
    trusted; the plugin thread, which owns every plugin's state and runs
    one call at a time; edits tagged with their buffer's version, and
    dropped when stale; `editor::plugins` as the host; and no
    marketplace. `os.clock` and `os.date` work as Ferrolua's library
    makes them, so M15.3's question about them is closed.
  - **The roadmap:**
    - M15.1 becomes "script: the crate over Ferrolua, and its fuzz
      target". It depends on M0.2, M1.6 and M1.9, and on a Ferrolua
      release on crates.io that meets the requirements above. It takes
      M15.2's bench suite, and the tests of the limits and of the library
      from M15.2 and M15.3.
    - M15.2 and M15.3 leave Tidepool's roadmap for Ferrolua's, with a
      dated note under M15's heading; their IDs are not reused. M15.4 and
      M14.1 depend on M15.1 in place of M15.3.
    - M15.8 builds a Ferrolua language pack, runs `ferrolua lsp` as a
      managed tool (an outside program, started through `toolchain` and
      never bundled, ADR-0002), and writes the API's definitions in the
      declaration format that Ferrolua's type checker reads, in place of
      a Lua pack, lua-language-server, and its annotations. It also waits
      for a release of Ferrolua's language server (its M9).
  - **The toolchain:** if Ferrolua's release needs a newer Rust than
    `rust-toolchain.toml` pins, Tidepool moves first, in a commit of its
    own, before the one that adds the dependency.
  - **The license:** from M15.1, each package's `LICENSES.txt` lists
    Ferrolua's MIT license and copyright notice. `NOTICE` stays as it is,
    since the MIT license asks nothing of it.
  - **ADR-0062 is superseded:** nothing from lua.org is vendored, and its
    row leaves "Assets" in `docs/02-dependency-policy.md`. Ferrolua's
    conformance scripts, each checked against the output PUC-Rio Lua
    5.5.1 (the reference interpreter) gives for its Lua twin, take its
    place.
- **Consequences:**
  - Good:
    - Tidepool drops its largest planned subsystem, an XL interpreter,
      and M15 shrinks from eight tasks to six.
    - The owner keeps one interpreter for both Tidepool and Nadir, not
      two, and its conformance scripts check more than tests written
      from the manual alone would.
    - Plugin authors get Ferrolua's type checker, linter, formatter and
      language server.
    - Ferrolua's indexes count from 0, as Tidepool's byte offsets do
      (ADR-0019), so the plugin API passes positions unchanged.
    - The plugin thread makes and keeps every state, so Tidepool needs no
      state that moves between threads.
  - Bad:
    - M15 waits on another repository. M15.1 cannot start until Ferrolua
      publishes a release on crates.io that meets the requirements.
      Ferrolua plans that release as its last milestone, so M15, and the
      first release through M14.1 and M14.7, wait for all of Ferrolua's
      plan unless it publishes earlier.
    - Plugin authors cannot reuse Lua code unchanged, since Ferrolua's
      operators, indexes and ranges differ from Lua's.
    - Ferrolua's plan meets requirements 1, 2, 4, 5, 6 and 8, but not 3
      (no way to stop a call from another thread) or 7: it plans the
      interpreter only on Linux x86-64, keeps macOS on AArch64 and
      Windows on x86-64 in its backlog, and has no macOS on x86-64 at
      all. Its sandbox, its ADR-0014, is still proposed. Each gap needs a
      change to Ferrolua's plan, or a new decision here, before M15.1.
    - `Cargo.lock` will hold packages from outside the workspace for the
      first time. A takeover of the user's crates.io account would reach
      Tidepool. Exact versions, and updates reviewed as changes of their
      own, are the defense.
    - The two projects' sandbox rules must agree. A change to Ferrolua's
      embedding API or sandbox means a change in `tidepool-script`, and
      a `security-reviewer` review of it.
    - The demo page would count Ferrolua's crates as third party, so
      M15.1 counts them as first party.
  - Follow-up work:
    - Ferrolua, in its own tasks: requirements 3 and 7, and a release on
      crates.io.
    - Tidepool, in the change that records this ADR: the status lines of
      ADR-0061 and ADR-0062; `AGENTS.md`; `README.md`;
      `docs/00-overview.md` (goal 7, the marketplace non-goal, the scope
      estimate, and the risks); `docs/02-dependency-policy.md` (the
      first-party paragraph, register item 32, and the Lua test suite's
      row in "Assets"); `docs/roadmap.md` (M15, M14.1);
      `docs/features.jsonc`; and the `README.md` of `bench`, `editor`,
      `syntax` and `toolchain`.
    - Tidepool, in M15.1: the crate and its rows in `AGENTS.md`'s
      workspace map, `docs/01-architecture.md` and `diagrams/`; the
      allowlist lines; `LICENSES.txt` in `docs/05-release.md`; the demo
      page's count; and `tidepool-script` among `security-reviewer`'s
      mandatory areas.
- **Alternatives considered:**
  - Keeping ADR-0061, with Tidepool writing its own interpreter: against
    the user's direction, and two interpreters by one author for nearly
    the same language.
  - Lua 5.5 run by Ferrolua: Ferrolua has no Lua 5.5 mode, and running
    Lua code unchanged is one of its non-goals (its ADR-0023).
  - Ferrolua from Git, pinned to a commit: M15 could start once
    Ferrolua's M3 lands, before any release, but `cargo xtask deps`
    approves no Git source, every fresh build would fetch from GitHub,
    and Nadir takes Ferrolua from crates.io.
  - Linking the JIT: faster plugins, but `unsafe` code and machine code
    made at run time in the IDE's process, x86-64 only at first, and the
    `com.apple.security.cs.allow-jit` entitlement under macOS's hardened
    runtime, before any measured need.
  - `editor` using `ferrolua` directly: one crate fewer, but Ferrolua's
    types could reach `editor::plugins`, and replacing Ferrolua would
    touch the editor.
  - The wrapper under ADR-0061's name, `tidepool-lua`: the plugins'
    language is no longer Lua.
  - Copying Ferrolua's code into the workspace: two copies to keep in
    step, and copied code is still a dependency.
- **Revisit when:**
  - Ferrolua cannot meet one of the requirements above, or a release
    drops one;
  - a Ferrolua crate that Tidepool links gains `unsafe`, a dependency
    from outside Ferrolua, or a crates.io owner other than the user;
  - every other dependency of M15.1 is ticked and no Ferrolua release on
    crates.io meets the requirements yet;
  - M15.1's bench suite shows the interpreter too slow for a plugin that
    handles every keystroke in a 10,000-line file within the 16 ms
    budget (the JIT question);
  - or Ferrolua's license changes.

## ADR-0074 — `unsafe` only where nothing safe does the job: children spawn through `std::process`, inflate and PNG decoding come from `nadir-codec`, `nadir-platform` is not used, and Xlib stays for now

- **Status:** Accepted
- **Date:** 2026-12-02
- **Context:**
  - On 2026-12-02 the user said Tidepool may use "what is available from
    https://github.com/jabbott-iii and https://crates.io/users/jabbott-iii
    going forward", and to "not use unsafe unless absolutely necessary",
    and asked for a review of where the repository could change without
    losing functionality. `AGENTS.md` rule 4 said where `unsafe` may live
    (`tidepool-sys` and `tidepool-platform`), not when it may be used;
    `docs/subsystems/sys-and-platform.md` already said to declare nothing
    that `std` gives.
  - The review found no `unsafe` code outside the two crates: the other
    matches are test fixtures' strings and comments. Inside them it counted
    about 112 `unsafe` blocks, functions and `extern` blocks outside test
    code, by line. About 100 of those drive Xlib: its calls through the
    table `dlopen` fills (ADR-0010), reading `XEvent`'s union (Xlib copies
    all 192 bytes, some of which it never wrote), the error handler, and
    `setlocale` with the input method `@im=none`, which gives dead keys and
    Compose sequences. The rest are the waker's `pipe2` and `write`, and the
    wait's `poll`, for the reasons that spec gives: `std` does not promise
    that `File`'s `write` is async-signal-safe (safe to call from a signal
    handler), `std::io::pipe` cannot make its ends non-blocking, a socket
    pair would break rule 8, and `std` cannot wait on two descriptors with
    a timeout. None could go without losing behavior.
  - The plans asked for more. M5.7 was to declare `fork`, `execve`,
    `setsid`, `waitpid` and `kill`, and M5.9 started the PTY's child with
    `fork` and `execve`. In Rust 1.100, `std::process::Command` starts a
    child, connects its standard streams through pipes, and reaps it;
    `CommandExt::process_group` (stable since 1.64) puts the child in a
    process group of its own; `CommandExt::pre_exec` (stable since 1.34) is
    `unsafe`; and `CommandExt::setsid` is still unstable (the 1.100
    documentation, read on 2026-12-02).
  - The owner's crates, read at their crates.io releases on 2026-12-02:
    - `nadir-codec` 0.4.0 (Apache-2.0, edition 2024) is owned on crates.io
      by `jabbott-iii` alone, built from
      <https://github.com/jabbott-iii/Nadir>, and depends only on
      `nadir-core` 0.4.0, which has no dependencies. Neither has `unsafe`
      code. It inflates zlib and raw DEFLATE streams (`inflate::zlib`,
      `inflate::raw`) and decodes PNG to RGBA8 (`png::decode`, behind the
      feature `png`; the crate has no default features). Each decoder takes
      a `Limits` and is documented never to panic. It also has QOI, JSON(C)
      and game formats, but no DEFLATE compressor and no ZIP, and its fuzz
      targets live in Nadir's repository, not in the crate.
    - `nadir-platform` 0.4.0 has about 320 `unsafe` blocks. It opens the
      display with `XOpenDisplay(NULL)`, so a `DISPLAY` that names a host
      reaches a server over TCP; it tries the input method that
      `XMODIFIERS` names before `@im=none`; it draws only through OpenGL
      and EGL; and it has no waker, no wait and no clipboard. `nadir-sys`
      holds its declarations.
    - `nadir-core` has no SHA-256, and Tidepool's `core` was ported from it
      (M0.2).
    - Lunaferra has no crate on crates.io yet: each of its names returns
      404 (ADR-0073, M15.1).
- **Decision** (the user approved updating the documents to these findings
  on 2026-12-02):
  - **`unsafe` only where nothing safe does the job.** Inside `sys` and
    `platform`, code uses `unsafe`, and `sys` declares an OS item, only
    when neither `std` nor a first-party crate without `unsafe` code does
    the job without losing behavior. Where `docs/subsystems/sys-and-platform.md`
    does not already say why the safe way falls short, the declaration's
    doc comment says it. A function that takes no pointer and no file
    descriptor is declared `safe`, as `geteuid` is, so that calling it
    needs no `unsafe` block.
  - **Children start through `std::process::Command` (M5.7).**
    `platform::process` uses `Command` with `process_group(0)`, `std`'s
    pipes, and `Child::wait` and `Child::try_wait`. `sys` declares only
    `kill`, for the kill-tree, as a `safe` function, since it takes neither
    a pointer nor a descriptor. The kill-tree signals the group before it
    reaps the group's leader, whose unreaped entry keeps the group's number
    from being reused. `fork`, `execve`, `setsid` and `waitpid` are not
    declared.
  - **So does the PTY's child (M5.9).** `posix_openpt`, `grantpt`,
    `unlockpt` and `ptsname_r` stay as planned. The child starts through
    `Command`, with one `pre_exec` closure that calls `setsid` and then
    `ioctl(TIOCSCTTY)`, both async-signal-safe, as `pre_exec` requires.
  - **Inflate and PNG decoding come from `nadir-codec` (M10.7)**, in place
    of a port. `tidepool-codec` depends on `nadir-codec` at an exact
    version (`=0.4.0` today) with the feature `png`, read again for
    `unsafe` and dependencies when M10.7 pins it; the change lists it and
    `nadir-core` at its exact version in
    `docs/02-dependency-policy.md` and in `xtask/deps-allowlist.txt` with
    this ADR. `codec::inflate` and `codec::png` wrap them in Tidepool's
    `Limits`, errors and image type, each with a fuzz target of Tidepool's
    own (ADR-0027). Tidepool writes `deflate` itself, and `zip` in M10.2.
    Tidepool's own QOI and JSON(C) stay.
  - **`nadir-platform` and `nadir-sys` are not used.**
  - **The crates.io user `jabbott-iii` is the owner's GitHub account**
    (crates.io signs its users in through GitHub), so ADR-0071's
    **Allowed publishers** already cover the crates it publishes;
    `.claude/rules/dependencies.md` now names both.
  - **Xlib stays** (ADR-0010, ADR-0039), for the reasons under
    "Alternatives considered".
- **Consequences:**
  - No code changes now. `AGENTS.md` rule 4, `CONTRIBUTING.md`,
    `SECURITY.md`, `.claude/rules/unsafe-and-ffi.md`, `/add-ffi-binding`
    and the unsafe and FFI review checklist in `docs/04-quality.md` state
    the rule, and `.claude/rules/dependencies.md` names the crates.io
    user; the roadmap's M5.7, M5.9, M10.7 and M15.1,
    `docs/02-dependency-policy.md`, `docs/03-platforms.md`,
    `docs/subsystems/sys-and-platform.md`, `text-and-formats.md` and
    `toolchains.md`, and the READMEs of `sys` and `codec` state the plans.
  - M5.7's declarations shrink from five functions to one, called without
    `unsafe`. M5.9's child needs one `unsafe` block, the `pre_exec` call, in
    place of a `fork` and an `execve` written by hand, between which a
    process with threads may call only async-signal-safe functions.
  - `nadir-codec` builds its game formats into `tidepool-codec` too; the
    linker drops what nothing calls. Tidepool's own checks do not read a
    registry crate's source: `cargo xtask unsafe-audit` covers the
    workspace only, and Cargo caps a registry crate's lints, so its
    `unsafe_code = "deny"` is not enforced here. Each new version is read
    for `unsafe` and for its dependencies before it is pinned.
  - Fixes to inflate and PNG decoding come with the owner's releases of
    Nadir.
- **Alternatives considered:**
  - An X11 client of Tidepool's own, in safe Rust over `std`'s
    `UnixStream` (with `std::os::linux::net::SocketAddrExt` for the
    abstract socket), in place of Xlib: removes nearly all of the 100 or so
    sites that drive Xlib, and `poll` and the self-pipe too if the socket
    is read on a thread of its own and the loop waits on a channel. Not
    now: several weeks of work, most of it typed text (keyboard layouts
    through the XKB extension, a table from key symbols to Unicode, and
    Compose files in place of `@im=none`'s dead keys and Compose
    sequences), where a mistake hits every layout but US English; and it
    would supersede ADR-0010 and change ADR-0039, whose exception to
    rule 8 names Xlib's connection.
  - `nadir-platform` for the window: more `unsafe`, against ADR-0039, and
    without the present, waker, wait and clipboard that Tidepool has.
  - Linking libX11 instead of loading it: removes the loader's `unsafe`,
    but a missing libX11 would stop the binary before `main`, so the
    terminal UI (M7.1) could not start without X, and the clear error of
    ADR-0010 would go.
  - `std::io::pipe`, with a flag that keeps at most one byte in the pipe so
    that blocking ends never wait: removes the waker's `pipe2` and `write`,
    but `std` does not promise that its `write` is async-signal-safe, which
    M7.1's signal handler needs.
  - Decoding `XEvent` from its bytes at offsets written by hand: no
    `unsafe` keyword, but offsets the compiler does not check.
  - `nadir-codec`'s QOI and JSON(C) in place of Tidepool's: those are
    already ported, tested and free of `unsafe`, so nothing is gained
    (`AGENTS.md` rule 10).
- **Revisit when:**
  - `CommandExt::setsid` becomes stable, which removes M5.9's `pre_exec`;
  - `nadir-codec` gains a DEFLATE compressor or ZIP;
  - a crate of the owner's offers an X11 client in safe Rust, or the owner
    schedules Tidepool's own;
  - or a task would make Tidepool load an Xlib function beyond the 50 it
    loads today.

## ADR-0075 — Tidepool is renamed Cargobay: every name, its short form `tp` (now `cb`) and the agent protocol (now CAP) follow; accepted records and finished tasks keep the old names; nothing reads the old ones

- **Status:** Accepted: on 2026-12-02 the user said the repository has
  been renamed Cargobay and asked for everything in it to be renamed, and
  chose the same day, from the agent's options, the four points marked as
  theirs below. The rest is the agent's draft: the new names that follow
  from those choices, and no migration from the old ones.
- **Date:** 2026-12-02
- **Context:**
  - The owner renamed the GitHub repository from `jabbott-iii/Tidepool`
    to `jabbott-iii/Cargobay`; on 2026-12-02 the clone's `origin` already
    pointed at <https://github.com/jabbott-iii/Cargobay.git>.
  - Before this record the name appeared about 5,260 times in 447 tracked
    files and in three file names: every package (`tidepool-core` to
    `tidepool-bench`, and the `tidepool` binary), the folders and files
    the program reads and writes, environment variables, X11 names, the
    test seed `DEFAULT_SEED` (the ASCII bytes of "TIDEPOOL"), and the
    title strip, which golden scenes draw. Its short form, `tp`, named the
    `cargo tp` alias, the reference agents, the demo page's CSS classes,
    and the secrets in tests. The planned protocol for language agents was
    the Tidepool Agent Protocol (TAP, ADR-0009).
  - Version 0.1 was never released, so no one but a developer with a
    checkout has settings, trust grants or sessions under the old names.
  - The rules say never to edit an accepted record's decision, and never
    to rewrite a finished roadmap task's text (`.claude/rules/roadmap-and-docs.md`).
    When the owner renamed Ferrolua to Lunaferra on 2026-11-25, ADR-0073
    kept the old name, with a dated note.
- **Decision** (the user chose the short name, the protocol's name, the
  records and the seeds on 2026-12-02):
  - **The project is Cargobay**, at
    <https://github.com/jabbott-iii/Cargobay>, and its demo page is to be
    at <https://jabbott.dev/Cargobay/> once `pages.yml` publishes from the
    renamed repository.
  - **Each name maps to one new name:**

    | Was | Is now |
    | :- | :- |
    | Tidepool, `TIDEPOOL` | Cargobay, `CARGOBAY` |
    | The packages `tidepool-<name>` and their crates `tidepool_<name>` | `cargobay-<name>` and `cargobay_<name>` |
    | The binary `tidepool` and the alias `cargo tp` | `cargobay` and `cargo cb` (the user's choice of `cb`) |
    | The reference agents `tp-agent-mock`, `tp-agent-local` and `tp-agent-claude` | `cb-agent-mock`, `cb-agent-local` and `cb-agent-claude` |
    | The Tidepool Agent Protocol (TAP), its module `agent::tap` and its methods `tap/…` | The Cargobay Agent Protocol (CAP), `agent::cap` and `cap/…` (the user's choice) |
    | `themes/tidepool-dark.toml` and the theme `tidepool-dark` | `themes/cargobay-dark.toml` and `cargobay-dark` |
    | A folder's `.tidepool/` and `.tidepoolignore` | `.cargobay/` and `.cargobayignore` |
    | The user's folders, named `tidepool` in each XDG base folder | `cargobay` |
    | A save's temporary file, `.tidepool-save-…` | `.cargobay-save-…` |
    | The environment variables `TIDEPOOL_*`, such as `TIDEPOOL_IT_X11` and `TIDEPOOL_SEED` | `CARGOBAY_*` |
    | The window's title and `WM_CLASS` (`tidepool`, `Tidepool`), and the selection properties `TIDEPOOL_CLIPBOARD_0`–`3` and `TIDEPOOL_PRIMARY_0`–`3` | `cargobay`, `Cargobay`, `CARGOBAY_CLIPBOARD_0`–`3` and `CARGOBAY_PRIMARY_0`–`3` |
    | The demo page's `site/tidepool.css`, `site/tidepool.js` and CSS classes `tp-…` | `site/cargobay.css`, `site/cargobay.js` and `cb-…` |
    | `DEFAULT_SEED`, `0x5449_4445_504f_4f4c` ("TIDEPOOL"), and the benchmarks' text seed, `0x7469_6465_706f_6f6c` ("tidepool") | `0x4341_5247_4f42_4159` ("CARGOBAY") and `0x6361_7267_6f62_6179` ("cargobay") (the user's choice) |
    | Secrets in tests, such as `tp-tok-5a5a5a` | `cb-tok-5a5a5a` |

    Each new name has as many characters as the old one, so byte offsets
    in tests and the wrapping of the docs stay as they were.
  - **Records keep the names they were written with** (the user's
    choice): ADR-0001 to ADR-0074 and the roadmap's ticked tasks. A note
    at the top of `docs/decisions.md` and of `docs/roadmap.md` points
    here. Everything else uses the new names: the specs, the other core
    documents, `AGENTS.md`, `CLAUDE.md`, the READMEs, `NOTICE` and its
    copies, the diagrams, the unticked tasks, the demo page, the agents
    and skills in `.claude/`, `.codex/` and `.agents/`, and the "Project
    details" of Doctrina's rules, whose general text stays Doctrina's
    (ADR-0071). Git's history keeps its messages.
  - **Nothing reads the old names.** Cargobay does not look for
    `.tidepool/`, `.tidepoolignore` or the old user folders, and does not
    take `tidepool-dark` for `cargobay-dark`.
  - **Pictures of the name are drawn again**: the golden scenes that show
    the title strip or the first frame, and the README's banner, whose
    wordmark is outlined from Saira SemiBold as before (ADR-0004).
- **Consequences:**
  - Good: one name throughout the code and the living documents, with no
    code kept for a format that never shipped.
  - Bad: `cargo tp`, `TIDEPOOL_IT_X11=1` and the other old commands and
    variables stop working, and a checkout's own `.tidepool/` folder or
    old user folders are ignored until moved by hand. A reader of an older
    record maps its names through the table above. Links to
    `https://jabbott.dev/Tidepool/` may stop working; whether GitHub
    redirects a renamed repository's Pages path was not checked.
  - Bad: the property tests and the fuzz smoke draw different inputs from
    the new seed, and the benchmarks' generated files differ from the ones
    `bench/baseline.json` was measured on, in content but not in size or
    shape.
  - Follow-up, for the owner: check the demo page at its new address after
    the next push to `main`; the next `cargo xtask bench --save` on the
    reference machine measures the new files.
- **Alternatives considered:**
  - Keeping `tp` as the short name: it would no longer stand for anything.
  - Keeping TAP as the protocol's abbreviation, as a name of its own: its
    letters would no longer spell its name.
  - Renaming inside accepted records and finished tasks too: against the
    rules on records, and the Lunaferra rename did not.
  - Keeping the old seeds: the same inputs, but a constant documented as
    the project's name that no longer is.
  - Reading the old folder and file names as a fallback: code and tests
    for files no released build ever wrote.
- **Revisit when:** someone other than a developer turns out to hold
  settings, trust grants or sessions from a build named Tidepool, which
  would call for a one-time move to the new names; or the project is
  renamed again.

## ADR-0076 — Every member but `xtask`, `cargobay-testkit` and `cargobay-bench` is published on crates.io when a `v<version>` tag is pushed; crates compile in checked copies of the files they bundle; `make release` tags and pushes

- **Status:** Accepted: on 2026-12-02 the user asked for the crates to be
  published on crates.io from version 0.1.0, empty ones too, to hold their
  names, by a workflow that a tag push starts and a `make release
  VERSION=v0.1.0` like Nadir's; and chose the same day, from the agent's
  options, the five points marked as theirs below.
- **Date:** 2026-12-02
- **Context:**
  - Every member set `publish = false`, and `cargo xtask crates` required
    it (ADR-0023); the READMEs said "not published" (ADR-0028). Both
    records name a crate's publishing as the time to revisit them.
  - On 2026-12-02 none of the 26 names (`cargobay`, `cargobay-core` to
    `cargobay-bench`, and `cargobay-script`, which M15.1 is to make) had a
    version on crates.io: the sparse index answered 404 for each.
  - Nadir publishes its crates from a tag (its ADR-0036): a gate checks
    that the tag names the workspace's version, is on `main` and passed
    CI; `cargo publish --workspace` then publishes every member without
    `publish = false`, in the order of their dependencies, in a
    `crates-io` environment holding `CARGO_REGISTRY_TOKEN`; and its root
    `Makefile` checks the same things before it tags and pushes.
  - crates.io takes 5 new crates at once, then one each 10 minutes
    (`PublishNew`'s burst and rate in `src/rate_limiter.rs` of
    rust-lang/crates.io, read on 2026-12-02). Cargo 1.100.0 reports a
    refusal as `(status 429 Too Many Requests)`, and a wait for the index
    that stops the rest as "a timeout while waiting for published
    dependencies to be available" (`src/ops/registry/cargo_publish.rs` at
    cargo's commit `3acc79c0c`).
  - A trial `cargo package` failed on `cargobay-ui`: cargo packages only a
    crate's folder, and `ui`, `font` and `editor` compile in
    `themes/cargobay-dark.toml`, the seven fonts in `assets/fonts/`
    (1.3 MB) and `keymaps/default.toml` from outside theirs. `gui`,
    `cargobay` and `cargobay-bench` depend on them.
  - Two more packages held material that is not the project's: `text`
    compiles in grapheme tables generated from Unicode data and ships that
    data (Unicode License v3), and `codec`'s tests ship toml-test's cases
    (MIT) and two RFC 8259 examples (BSD-3-Clause).
  - Workflows follow ADR-0022: only pinned first-party actions, read-only
    tokens unless a row says otherwise, workflow commands paused where a
    step reads the checkout, no checkout value in `$GITHUB_OUTPUT`, and
    cargo offline (`.claude/rules/ci-workflows.md`). `cargo publish`
    cannot run offline.
- **Decision** (the user chose the copies, the crates, the gate and the
  licenses on 2026-12-02, and accepted this record):
  - **crates.io gets 23 crates**: every member but `xtask`,
    `cargobay-testkit` and `cargobay-bench` (the user's choice), which
    keep `publish = false`. Each published crate has a `description` of
    its own and `readme = "README.md"`, and inherits `repository`,
    `homepage`, `keywords` and `categories` from `[workspace.package]`
    (`development-tools` and `text-editors`). They share the workspace's
    version, and name one another through `[workspace.dependencies]`, by
    path and by that version; a published crate may use an unpublished
    member only as a dev-dependency by path, which cargo leaves out of its
    package.
  - **Checked copies** (the user's choice): `cargobay-font` keeps copies of
    the fonts and their `OFL.txt` in `fonts/`, `cargobay-ui` of the theme
    in `themes/`, and `cargobay-editor` of the default keymap in
    `keymaps/`, and each compiles its copy in. The originals stay where the
    docs, the checks and the fuzz seeds read them.
  - **Licenses** (the user's choice): `cargobay-font` is
    `Apache-2.0 AND OFL-1.1` and `cargobay-text` is
    `Apache-2.0 AND Unicode-3.0`; `cargobay-codec` leaves the third-party
    test data out of its package (`exclude`), so its tests run only from
    the repository. Every other crate inherits `Apache-2.0`.
  - **`cargo xtask crates`** checks it: the three keep `publish = false`
    and the rest set no `publish`; the published ones have the metadata
    above; `font` and `text` have exactly their licenses and every other
    member inherits the workspace's; a published crate depends on another
    member only if crates.io gets it, by `^` and its own version (but for
    a dev-dependency by path); and each copy is byte for byte its
    original. This replaces ADR-0023's `publish = false` rule.
  - **`.github/workflows/release.yml`**, on a pushed `v*` tag, with
    Nadir's gate (the user's choice): the tag must be `v` and the
    workspace's version, on `main`, at a commit CI passed. Then `verify`,
    a job with no secret, packages every member and builds each from its
    package (`cargo package --workspace`, offline). Last, in the
    `crates-io` environment, `cargo publish --workspace --locked
    --no-verify`, which builds nothing, so no code from the repository or
    from crates.io runs where the token is; the token is taken out of the
    step's environment and given to that command alone, run with the
    pinned toolchain named outright (`RUSTUP_TOOLCHAIN`). It leaves out the
    crates crates.io has at that version only when crates.io names
    `jabbott-iii` as the crate's one owner, and stops when anyone else
    published one; it tries again after 10 minutes on a 429 and after 1
    minute on an index timeout, up to 30 times in 360 minutes. It uses
    only `actions/checkout`, grants no write, pauses workflow commands in
    every step that reads the checkout, names `main` by its full ref, and
    takes the version from the tag, not from the checkout. Its one
    exception to ADR-0022's rules: `cargo publish` uses the network.
  - **`make release VERSION=v<version>`**, in the root `Makefile`, checks
    what the gate will (the version, and that HEAD is on the remote's
    `main`) and that the tag is new, then tags HEAD and pushes the tag;
    `DRY_RUN=1` prints the tag and the push instead. Its values reach the
    shell only as quoted variables, unexpanded by make, checked before any
    command runs. Only the user runs it (`AGENTS.md` rule 11).
  - **The READMEs keep ADR-0028's shape.** Their status line says a
    release tag publishes the crate; their `## Usage` stays the
    workspace's path dependency until a crate is meant for use outside
    Cargobay.
- **Consequences:**
  - Good: the 23 names are Cargobay's once the first release runs, and each
    later release publishes every crate at one version, from a commit CI
    passed, with no token in the repository and none on a job that does
    not publish. A crate that would not build from its package stops the
    release before anything is uploaded.
  - Bad: Git keeps the fonts, the theme and the keymap twice (1.3 MB more),
    and an edit to an original needs its copy too, which `crates` fails
    until it is made. Published versions can be yanked but never deleted,
    and the crates.io pages say what each crate is before most are built.
    The first release takes about three hours on crates.io's limit.
  - Follow-up, for the owner (`docs/05-release.md` → "Setting it up,
    once"): the `crates-io` environment limited to `v*` tags, a tag
    ruleset, and a crates.io token with `publish-new` and
    `publish-update`; trusted publishing can replace the token once every
    crate exists. `cargobay-script` can be published only once M15.1 makes
    it. M14.4 adds the packages for each OS to `release.yml`.
- **Alternatives considered:**
  - Moving the files into the crates for good: no second copy, but about
    50 files name the old paths, among them `cargo xtask theme`, the fuzz
    targets' seeds and the rules' globs.
  - Publishing 0.1.0 unverified (`--no-verify` with no `verify` job): the
    names now, but six crates that would not compile from crates.io,
    which keeps their versions.
  - `cargo publish` verifying in the job that holds the token, as Nadir's
    workflow does: the security review of 2026-12-02 found that the build
    scripts of what that build compiles see the token. No member has one
    today, but nothing forbids one, and a crate someone else published
    under a Cargobay name would have been compiled there.
  - A gate that checks only the version: faster, but could publish a
    commit CI never passed.
  - Publishing the two dev-only members too, or `xtask`: `xtask` is a name
    another project owns on crates.io, and the user left the other two
    out.
  - Declaring codec's test data in its license (`Apache-2.0 AND MIT AND
    BSD-3-Clause`): accurate for the package, but it would make users of a
    library whose code is all Apache-2.0 allow two more licenses.
- **Revisit when:** a crate is meant for use outside Cargobay (its README
  then gets Nadir's crates.io lines, ADR-0028); a bundled file moves or a
  crate compiles in another one from outside its folder; crates.io changes
  its limits or offers trusted publishing for a crate's first version; or
  M14.4 adds jobs to `release.yml`.

## ADR-0077 — M4.13 splits again: M4.14 builds `workspace::trust`'s check of a folder and the store's refusals, with the process's user and group from `platform`; M4.13 keeps the views and gives `ui` a dimmed row; an open file's text and history live in its buffer, which every editor of it edits

- **Status:** Accepted; ADR-0078 changes its check after the security review: the process's own group is exempt only when its number is the user's, an access control list warns, a malformed home folder is handled, and the check's limits are stated
- **Date:** 2026-12-04
- **Context:**
  - ADR-0070 gave M4.13 (`editor: explorer, open editors, tabs, splits,
    the trust prompt and the save's question`) the views, in `editor`,
    and the check of a folder before it is trusted, in `workspace`, with
    golden scenes drawn by the binary's `tests/golden.rs`. Reading the
    code on 2026-12-04 to start it showed three things it did not settle:
    - `ui`'s collections have no dimmed row: a `Row` has a label, a
      level, an expansion, a parent and matched ranges, and every row's
      text paints in `text`. ADR-0070 shows ignored entries dimmed.
    - The trust warning compares a folder's group and owner with the
      process's effective group and user. `platform` reads them
      (`geteuid` and `getegid`, which `cargobay-sys` declares `safe`,
      ADR-0074) only inside `file::new_file_owner`, which gives a
      folder's group instead when the folder has the setgid bit; nothing
      public returns them.
    - `editor::edit::Editor` (M4.2) owns a rope and its `History`, and
      ADR-0065 left to M4.3 whether they move into `workspace::buffers`.
      M4.11 then gave `workspace::buffers::Buffer` a rope and a `History`
      of its own, which its saves serialize through. Ctrl+\ splits the
      active editor into a new group (ADR-0070), so two editors can show
      one file, and with a rope each they would edit two texts.
  - With `ui` and `platform`, M4.13 would reach four crates and the
    binary's test file; `CLAUDE.md` asks that a change past three crates
    be raised.
  - Contrast on the theme's values, composited over `bg` as `cargo xtask
    theme` composites a translucent surface: `text-3` is 5.25:1 on
    `panel`, 5.21:1 on `row-hover` and 2.52:1 on `teal-glow`; `text-2`
    is 4.73:1 on `teal-glow`. WCAG AA asks 4.5:1 of body text.
  - On 2026-12-04 the user chose the recommended option of each of three
    questions: "Split off the trust check"; "The buffer holds them"; and
    "text-3, text-2 if selected".
- **Decision** (the user chose all three on 2026-12-04):
  - **The split** (ADR-0024). A new task, **M4.14** (`platform: the
    process's user and group; workspace: the trust check and the store's
    refusals`), in `platform` and `workspace`, is listed before M4.13 and
    done first; M4.13 depends on it and keeps the views, in `editor` and
    `ui`, with the binary's `tests/golden.rs`.
    - `platform::file::process_owner` returns the process's effective
      user and group as an `Owner`: `geteuid` and `getegid` on Linux,
      through the declarations `cargobay-sys` has, and
      `Error::Unsupported` elsewhere until M11.8 and M12.2.
    - `workspace::trust::check(folder, home)` gives a `Verdict`: refused,
      with why (the root folder, the home folder, or a folder that holds
      the home folder), or allowed, with a warning for each reason
      ADR-0070 gives, naming the folder on the path it is about. It reads
      the metadata of the folder and of every folder above it, up to `/`,
      through `platform::file::metadata`; a folder's root is canonical,
      so none of them is a link. A folder whose metadata cannot be
      read warns; a system whose metadata `platform` cannot read yet
      warns once, about the folder itself; so does a process owner
      `platform` cannot read.
    - The store knows the home folder: `TrustStore::load(data_dir, home)`
      keeps it as given and as its canonical path, when that can be read,
      and a folder is refused when it is, or holds, either. With no home
      folder known, only `/` is refused. `TrustStore::trust` refuses such
      a folder with `WorkspaceError::TrustRefused` and writes nothing; a grant
      of one found in the file stays in `grants`, so `revoke` can remove
      it, but `is_trusted` and `grant_for` skip it, and each read of the
      file logs a warning naming it.
  - **A dimmed row** (M4.13): `ui`'s `Row` gains a dimmed look, which the
    explorer gives ignored entries: its text in `text-3` at rest and
    hovered, and `text-2` when selected, on `teal-glow`. The theme lists
    the two new pairs, `text-3` on `row-hover` and `text-2` on
    `teal-glow`, for `cargo xtask theme` to check.
  - **An open file's text and history live in its buffer** (M4.13; the
    question ADR-0065 left open). An `Editor` keeps its view and what its
    commands keep between keys (goal columns, a drag, the last
    whole-line copy, the line break); each command edits the buffer's
    rope and `History` through `Buffer::edit`, so every edit raises the
    buffer's version and goes through the one history its saves use.
    The other editors of the same buffer take the new text, their
    selections mapped through the change (`Selection::map`).
    `editor::edit`'s API changes with it: building an editor no longer
    takes a text, and its commands, events, typing and pastes take the
    buffer. Its tests and `cargobay-bench`'s editor suites change their
    calls, not what they assert.
- **Consequences:**
  - Good: each change stays within two crates and a test file, and the
    part that reads file metadata and the process's identity, which
    `security-reviewer` must see, is reviewed on its own before the views
    use it. One text and one history a file means an undo in one editor
    shows in every editor of the file, and a save writes what every
    editor shows.
  - Good: a hand-written grant of `/`, the home folder or `/home` stops
    trusting anything once M4.14 lands, as ADR-0070 said, and says so in
    the log each time the file is read.
  - Bad: the roadmap gains a task, and M4.13 waits for it. M4.13's change
    to `editor::edit` touches every caller of `Editor`, its tests and the
    benchmark suites among them.
  - Bad: `TrustStore::load` takes a second argument, so its callers (the
    tests of `workspace` today, M4.3's binary later) say which home
    folder applies; the binary finds it as `platform::paths` does, from
    `HOME` or the user database.
  - The check reads one `stat` a level, so about five for a folder under
    the home folder, on a worker. Every folder under `/tmp` warns, since
    `/tmp` is writable by others, sticky or not (ADR-0070).
  - Follow-up: M4.13 uses the `Verdict` in the trust prompt, and M4.3
    runs the check and the store on its workers.
- **Alternatives considered:**
  - M4.13 whole, with the check taking the process's user and group from
    its caller and M4.3 adding `platform`'s reader: three crates, but one
    very large change to review, and a check whose callers must find its
    inputs.
  - M4.13 whole with `platform` too: four crates and a test file in one
    review, past `CLAUDE.md`'s limit.
  - Ctrl+\ moving the active editor into a new group, never copying it,
    so a file has one editor that keeps its own rope and history: a
    smaller change to `editor::edit`, but unlike Visual Studio Code, and
    a restored session that names a file in two groups keeps one of them.
  - Ignored entries in `text-2` in every state: one contrast pair, but
    they stand out less from the other rows' `text`.
- **Revisit when:** the trust prompt shows a warning for a folder that no
  one else can change, or none for one that someone can; macOS (M11.8)
  or Windows (M12.2) read file metadata; or an editor of a file needs its
  own text, as a diff view's two sides would (M8.3).

## ADR-0078 — The trust check exempts the process's own group only when its number is the user's, warns about access control lists through `getxattr`, keeps only an absolute home folder, and states that it compares paths once

- **Status:** Accepted
- **Date:** 2026-12-04
- **Context:**
  - M4.14 built ADR-0077's `trust::check` and the store's refusals. The
    `security-reviewer` subagent reviewed it on 2026-12-04 and found no
    critical or high problem. It found two medium ones, each shown with a
    probe on the reference machine, in which someone else can write a
    folder on the path and the check warns about nothing:
    - **A folder shared through a POSIX access control list (ACL).** An
      ACL (acl(5)) can let named users and groups beyond the owner, the
      group and others reach a file. When a folder has one, the group
      bits that `stat` reports are its mask, the most any named user or
      group may do, and not the owning group's permission. A folder of
      mode 700 given `setfacl -m u:nobody:rwx` shows `drwxrwx---` with
      the user's own group, so ADR-0070's rule, under which the process's
      own group never warns, warned about nothing that `nobody` can
      write.
    - **A shared effective group.** ADR-0070 exempts the process's
      effective group because under user private groups, which `useradd`
      makes on Ubuntu, each user has a group of their own. Where the
      primary group is shared, as `domain users` under SSSD, `users`
      (100) on SUSE, or a group taken with `sg`, every member may write
      a folder writable by it, and nothing warned. Under `sg adm` the
      probe also warned about the user's own private-group folders.
  - It found three low ones:
    - A `HOME` that is relative, or that holds `..` through a name that
      does not exist, refused the wrong folders or none: a relative one
      was canonicalized against the working folder.
    - The refusal compares paths, so another path to the home folder,
      such as a bind mount at `/mnt/me` or another spelling on a
      case-insensitive file system, is not refused.
    - The check reads each level through `stat`, which follows links,
      once, when the prompt is shown; nothing repeats it while the grant
      lasts.
  - `std` has no API for extended attributes, which is where Linux keeps
    a file's ACL: a POSIX ACL in `system.posix_acl_access`, which the
    kernel keeps only while the ACL says more than the mode bits
    (`/usr/include/linux/xattr.h`); an NFSv4 ACL in `system.nfs4_acl`
    (`fs/nfs/nfs4proc.c`, `XATTR_NAME_NFSV4_ACL`); and an SMB share's
    Windows ACL in `system.cifs_acl` (`fs/smb/client/xattr.c`,
    `CIFS_XATTR_CIFS_ACL`), both names read in the kernel's source on
    2026-12-04. On NFSv4 and SMB the server enforces the ACL whatever the
    mode bits say.
  - The user chose on 2026-12-04, asked with the review's findings.
- **Decision** (the user chose the recommended option of each question
  on 2026-12-04):
  - **The process's own group is exempt only when it is numbered as the
    process's user.** A folder whose group may write it, and others may
    not, warns unless its group is the process's effective group and
    that group's number equals the effective user's, the convention of
    user private groups that `useradd` and `pam_umask`'s `usergroups`
    follow. This replaces ADR-0070's "The user's own private group never
    warns" with a test the check can make without the group database.
  - **An ACL warns.** `cargobay-sys` declares `getxattr`, `setxattr`
    for `platform`'s tests, which give a folder an ACL, and the errors
    `ENODATA`, `EOPNOTSUPP` and `E2BIG`; and `platform::file::acl(path)`
    says which ACL, if any, the file has beside its mode bits, links
    followed: `Acl::Posix`, `Acl::Nfs4` or `Acl::Smb`, asking for the
    size of each attribute and reading none. A missing attribute
    (`ENODATA`) or a file system without it (`EOPNOTSUPP`) means none of
    that kind; `E2BIG` means one too large to read, which is one; any
    other error is an error. `trust::check` warns with
    `Concern::Acl` about a folder that others may not write when:
    - it has a POSIX ACL and its group bits, the ACL's mask, allow
      writing, since then some named user or group may write it; this
      takes the place of the group warning, whose group may have no
      write permission at all;
    - or it has an NFSv4 or SMB ACL, which the mode bits do not bound.
      Every folder on such a mount warns, since its server gives every
      file an ACL; reading those lists to tell who may write is left
      until a user reports the warning there.
  - A folder whose ACL cannot be read warns as one whose metadata cannot
    be read (`Concern::Unreadable`). On systems where `acl` is
    `Unsupported` the check warns once, as it does for metadata.
  - **Only an absolute home folder counts.** `TrustStore::load` and
    `check` keep a home folder only when it is absolute, and compare a
    folder with it as given and as `cargobay_core::path::resolve` gives
    it: its canonical path when it exists, and otherwise the path it
    would have, a `..` after a missing name canceling that name, where
    `canonicalize` gave nothing. A home folder given but not absolute,
    an empty one included, is logged, and only the root folder is
    refused.
  - **The check's limits are stated, not closed.** The trust module's
    documentation and the prompt (M4.13) say that the refusal compares
    paths, so another path to the home folder (a bind mount, or a
    case-insensitive spelling) is not refused, and that the check follows
    links and describes the path when it runs. M4.3 runs the check again
    each time a trusted folder opens and shows its warnings, so a path
    that someone else may change later is still reported.
- **Consequences:**
  - Good: both medium findings warn now. A folder shared through an ACL,
    or writable by a shared primary group, is reported with its reason,
    and a POSIX ACL whose mask allows no writing does not warn.
  - Good: a malformed `HOME` can no longer move the refusal to a folder
    the user did not name.
  - Bad: `cargobay-sys` gains a function that takes pointers, so `unsafe`
    in `platform` grows by one block a call (ADR-0074 allows it: nothing
    safe reads an extended attribute). A second security review covers
    it.
  - Bad: a system whose private groups are numbered apart from their
    users, and a home folder on NFSv4 or SMB, warn about folders no one
    else can change. The user can still trust them.
  - Bad: a bind mount of the home folder can still be trusted, and a
    change to the path after the check is seen only when the folder next
    opens.
  - Bad (from the second security review, 2026-12-04): the check reads
    whether a folder has an ACL, not what it says, so a POSIX list that
    lets others only read a folder whose own group may write it (`setfacl
    -m u:www-data:rX` under a umask of 002) has a mask that allows
    writing, and warns. And on a network or FUSE file system the server
    decides: an NFSv3 mount without ACL support, an SMB client without
    extended attributes, or a FUSE file system without
    `default_permissions` can enforce a list the check never sees. Both
    are stated in the trust module's documentation and the prompt.
  - Follow-up: M4.14 builds all of this; M4.13 shows the limits in the
    prompt; M4.3 runs the check again when a trusted folder opens;
    macOS (M11.8) and Windows (M12.2) read their own ACLs, which are the
    norm there.
- **Alternatives considered:**
  - Keep ADR-0070's exemption of the process's own group: no extra
    warnings, but a shared primary group lets others write unseen.
  - Ask the group database whether the group has other members: exact,
    but it needs `getgrgid_r` and the system's name service, which can
    be slow or reach the network (SSSD, LDAP) from a check that runs on
    every prompt.
  - Document the ACL gap and detect ACLs in a later task: no new
    `unsafe`, but the check would miss the case it exists for.
  - Compare the folder's device and inode with the home folder's and
    each folder above it, and read each level without following links:
    closes the bind mount and the link, at the cost of another
    `platform` function for metadata without links, for the two lowest
    findings.
- **Revisit when:** a user reports the ACL warning on every folder of an
  NFSv4 or SMB home, on folders whose list lets others only read, or for
  a private group numbered apart from its user;
  someone trusts a home folder through a bind mount; or macOS (M11.8) or
  Windows (M12.2) read file metadata.

## ADR-0079 — The workbench's dialogs keep their buttons that act disabled for 500 ms after opening, and then until no key is held

- **Status:** Accepted
- **Date:** 2026-12-06
- **Context:**
  - M4.13 built the trust prompt and the save question as `ui` modals
    (ADR-0070). Each leaves focus on itself, so that Enter or Space alone
    answers nothing (ADR-0053), and a press after it opens waits for the
    pointer to move (ADR-0055, ADR-0056). Keys have no such guard.
  - The `security-reviewer` subagent's review of M4.13 on 2026-12-05
    found, as a medium problem, that keys typed ahead of a dialog can
    answer it: Tab, Tab, then Space or Enter, typed as the trust prompt
    opens, reach **Trust** and press it. A user typing in an editor when
    a save asks, or when a folder's trust prompt opens, can answer
    without having read the question.
  - ADR-0055 turned down the owner's delay timer for presses, because it
    protects only the dialogs whose owners remember it. The workbench
    owns both of these dialogs, so here one place remembers it.
  - Asked on 2026-12-06 with the review's finding, the user chose to
    build the guard in M4.13, before its tick.
- **Decision** (the user chose the recommended option on 2026-12-06):
  - **The buttons that act start disabled.** **Trust** on the trust
    prompt, and **In place** and **New file** on the save question, are
    disabled when the dialog opens: they take no focus, so Tab passes
    them, and no press or key reaches them. The answers that change
    nothing, **Don't trust**, **Close**, **Cancel** and Escape, work at
    once.
  - **They are enabled once the delay has passed and no key is held.**
    The delay is `workbench::DIALOG_DELAY`, 500 ms from the dialog's
    opening. After it, the buttons stay disabled until no key is down: a
    key held when the dialog opened, or pressed since, counts until it
    comes up, a modifier too, so a key held down and repeating cannot
    reach a button the moment it is enabled. The user's words, "every
    key held at that moment", are read as at the moment the delay ends,
    which also covers a key held from before the dialog opened.
  - **The window's loss of focus forgets the keys held.** Their releases
    go to another window, so the guard does not wait for them.
  - **The workbench keeps the time.** `ask_trust` and `ask_save` take the
    time the dialog opens; `Workbench::next_deadline` gives the main loop
    the delay's end while it runs, and `Workbench::update` and
    `Workbench::handle` enable the buttons at the first time and event
    that allow it. Tests pass the time in, so they need no clock.
- **Consequences:**
  - Good: keys typed ahead of a dialog can only decline or cancel it,
    which the user can change by asking again: the folder opens
    untrusted, or nothing is saved.
  - Good: a click on a button that acts in its first 500 ms does
    nothing, as Firefox delays the buttons of its security dialogs.
  - Bad: a user who reads fast waits half a second, and must let go of
    every key, before trusting or saving. A key whose release never
    comes while the window has focus keeps the buttons disabled until
    the window loses focus; Escape and the other buttons still work.
  - Bad: keys typed in the 500 ms after the delay ends can still answer,
    if the user types Tab to reach the button first. The delay assumes
    the user has seen the dialog by then.
  - Follow-up: M4.3 gives the workbench's deadline to the main loop, as
    it does the shell's today.
- **Alternatives considered:**
  - Leave it to M4.3, which first shows the dialogs in the window: the
    dialogs would ship in the workbench unguarded until then.
  - Start the delay again whenever the window gains focus, as Firefox
    does: it guards keys typed into another window that land here when
    focus moves, which this does not, at the cost of a delay after every
    switch of windows.
  - Extend the delay while keys keep coming fast, as Chromium protects
    its prompts from repeated input: a stream of keys could then never
    answer, at the cost of a guard whose end the user cannot predict.
  - A guard in `ui` for every modal's buttons: it would delay buttons of
    dialogs that change nothing, and `ui` keeps no time today.
- **Revisit when:** users report the delay in the way, or a key that
  keeps the buttons disabled; a dialog that acts is shown when the
  window gains focus, as a prompt from an agent might be (M9); or `ui`
  gains a clock of its own.

## ADR-0080 — The demo page becomes a site like Nadir's: a home page of tiles for four sections, Features, Demos and Plans, Instructions, and Architecture, whose five pages of diagrams `xtask` draws from `diagrams/` as SVG with a renderer ported from Nadir; every page has its own search metadata, and a sitemap lists them

- **Status:** Accepted: the user asked on 2026-12-06 for the deployed
  page to match the layout and style of <https://jabbott.dev/Nadir/>.
  Asked three questions that day, the user chose a full site like
  Nadir's (a home page with the build's facts and a tile for each
  section, a page for each section with breadcrumbs, Cargobay's own
  header and footer, and each page's own head and sitemap entry) over
  restyling the one page; porting Nadir's Mermaid renderer and teaching
  it what Cargobay's diagrams use, so every diagram of `diagrams/` shows,
  over a few diagrams or links to GitHub; and a guide to building and
  running Cargobay for the Instructions page. The pages' addresses,
  titles, and descriptions below are this record's choices, for the
  user's review with the change.
- **Date:** 2026-12-06
- **Context:**
  - The site at <https://jabbott.dev/Cargobay/> was one page, built from
    `site/index.html` (ADR-0030, the demo page): the gate's run and two
    library examples, the build's facts, the milestones as bars, two C4
    views drawn by hand in SVG, and the features in a grid. It repeated
    jabbott.dev's header and footer.
  - Nadir's site, <https://jabbott.dev/Nadir/>, became a site of seven
    pages in Nadir's ADR-0088 (2026-12-01): a header and footer of its
    own, a home page of a welcome and four tiles, a page for each
    section, the Architecture pages drawn from Nadir's `diagrams/` by a
    Mermaid renderer in its `xtask`, per-page search metadata, structured
    data, a sitemap, and an `llms.txt`. It is the owner's code, which
    Cargobay ports with a note in each file, as ADR-0030 ported Nadir's
    first page.
  - Cargobay's `diagrams/` holds 142 Mermaid diagrams in five files: 45
    flowcharts (the C4 views, components and data flow), 25 sequence
    diagrams, 60 class diagrams, and 12 state diagrams
    (`stateDiagram-v2`). Nadir's renderer read flowcharts, sequence and
    class diagrams, and only the syntax Nadir's 54 diagrams use; drawn
    with it as ported, 52 of Cargobay's 142 failed, on state diagrams,
    subgraphs inside subgraphs, and other syntax Nadir's do not use.
    GitHub draws them all; a web page needs Mermaid's script, which is
    third party (`.claude/rules/dependencies.md`), or SVG made
    beforehand.
  - What Cargobay shows of itself is still the gate and two libraries:
    `cargo cb` opens the empty shell in a window on Linux (M3.4), which
    the build cannot record, as ADR-0030 found.
  - ADR-0017 (`xtask` starts only `cargo`) and ADR-0030's rules for
    `cargo xtask site` hold: no network, no program but `cargo`, every
    value filled in escaped, and an output directory it made or that is
    new or empty.
- **Decision** (the user chose the site, the renderer, and the guide on
  2026-12-06):
  - **Nine pages**, each `site/pages/<page>.html` inside
    `site/layout.html`, written by `cargo xtask site` as
    `<folder>/index.html` (`xtask/src/site/pages.rs` lists them):
    - `/Cargobay/`: a welcome, the build's facts, and a tile for each of
      the four sections, with its count.
    - `/Cargobay/features/`: every feature of `docs/features.jsonc`,
      grouped by area with a sentence on each area, each a card with its
      status and its tasks, which link to the roadmap; a filter by words
      and by status.
    - `/Cargobay/demos-and-plans/`: the gate's run and the two examples'
      output, and the build's facts, as ADR-0030 has them; then the
      roadmap, each milestone with its goal and every task, done, to do,
      or written and waiting for a check (its `⏳ needs` lines); and the
      backlog, each item with its trigger.
    - `/Cargobay/instructions/`: a guide to building Cargobay from source
      and running it on Linux: what it needs, `cargo cb` and its one
      option, the shell's shortcuts and command palette, settings and
      keymaps, the checks, and this site. It is written by hand in
      `site/pages/instructions.html`, from the code at this commit.
    - `/Cargobay/architecture/` and its four pages below it,
      `components/`, `classes/`, `sequences/`, and
      `data-flow-and-state/`: one page for each file of `diagrams/`, its
      prose as HTML and each diagram as inline SVG, with tabs between
      the five.
  - **The header and footer are Cargobay's own**, in Nadir's shape: the
    Cargobay mark (`site/favicon.svg` is the same mark), a tile for each
    section and GitHub, jabbott.dev's theme button, and links to the
    pages, the diagrams, the source, jabbott.dev, and Nadir. The
    backdrop, the stylesheet, and the script are still jabbott.dev's, as
    ADR-0030 chose; `site/cargobay.css` styles both of that site's
    themes.
  - **`xtask` draws the diagrams** (`xtask/src/site/diagram.rs` and
    `diagram/`), ported from Nadir's, from the Mermaid it reads in the
    five files of `diagrams/`, with no dependency and no script:
    - It reads only the syntax the diagrams use, and fails on anything
      else, naming the file and the line, so a construct it cannot draw
      fails the build instead of vanishing from the page. The port adds
      state diagrams and the syntax Cargobay's other diagrams use that
      Nadir's do not.
    - Each SVG carries a title and a description of what is drawn, in
      words, for screen readers and crawlers. `site/diagrams.css` styles
      them, on the Architecture pages only.
    - `xtask/src/site/markdown.rs` turns the files' prose into HTML: the
      Markdown those files use, and no more.
    - A test of `cargo test -p xtask` draws every diagram in the
      repository, so the gate fails on one the renderer cannot draw.
  - **Search metadata on every page**: a title of 60 characters at most
    and a description of 160 at most, each its own (a test checks); the
    canonical address; Open Graph and Twitter cards with the author's
    portrait, as jabbott.dev's pages have, since Cargobay records no
    screens; breadcrumbs; and one JSON-LD graph of the site, its author,
    Cargobay's source, and the page: a `CollectionPage` of the four
    sections and of the features, a `WebPage` for the demos and plans,
    and a `TechArticle` for the guide and for each Architecture page,
    with its sections. `sitemap.xml` lists the nine pages, each with the
    commit's date when the workflow gives it, and `llms.txt` describes
    each page.
  - **What `cargo xtask site` writes**: the nine pages, `sitemap.xml`,
    `llms.txt`, `cargobay.css`, `cargobay.js`, `diagrams.css`, and
    `favicon.svg`, and the folders that hold the pages. It reads the
    diagrams and fills every page before the gate runs, so a diagram or a
    template that fails stops the build before the gate's minutes are
    spent. It removes only the files an earlier run wrote, makes a folder
    only where nothing or a folder stands, and never follows a link: a
    link or a file where it makes a folder, or a folder where it writes a
    file, fails the build before anything runs, naming it.
- **Consequences:**
  - Good:
    - Every diagram in `diagrams/` is on the site, drawn from the same
      file GitHub draws, at the site's commit, so the site can no longer
      disagree with the diagrams, as the two hand-drawn views could.
    - Search engines get nine pages, each about one thing, with its own
      title, description, and structured data, instead of one page about
      everything; each feature, milestone, task, and diagram has an
      address of its own.
    - Each feature links to its tasks on the roadmap, and the roadmap
      shows every task and its state, which the old page only counted.
    - A reader can find how to build and run Cargobay without reading the
      repository's documents.
  - Bad:
    - The renderer is code to keep: about 6,800 lines in `xtask` with
      the Markdown reader, and 2,300 more of tests. Its layout is its
      own, not GitHub's, and a diagram with many crossing edges, such as
      the saved file's data flow or the toasts' states, still has lines
      crossing labels; the widest diagrams scroll sideways.
    - A new Mermaid construct in `diagrams/` fails `cargo test -p xtask`,
      and so the gate, until the renderer learns it.
    - The guide is written by hand, and no check compares it with the
      code: a change to `cargo cb`, the shortcuts, the settings, or the
      keymaps must update `site/pages/instructions.html` too.
    - The old page's anchors, such as
      `https://jabbott.dev/Cargobay/#features-title`, no longer lead to
      their sections, which moved to pages of their own; GitHub Pages has
      no redirects.
    - The areas' sentences on the Features page are written in
      `xtask/src/site/page.rs`; an area added to `docs/features.jsonc`
      shows with none until one is written there.
  - Follow-up:
    - jabbott.dev, the user's: list
      `https://jabbott.dev/Cargobay/sitemap.xml` and the new pages in its
      `_data/deployments.yml`, as for Nadir's, so its `robots.txt` and
      sitemap point crawlers at them.
- **Alternatives considered:**
  - Restyle the one page in Nadir's look: less code, but one title and
    description for every subject, and only the two hand-drawn diagrams.
  - Mermaid's script from a CDN on the Architecture pages: quick, but a
    third-party dependency, which `docs/02-dependency-policy.md` would
    need as an exception, and a crawler that runs no script would find
    only the diagrams' source.
  - A few diagrams drawn by hand, with links to GitHub for the rest: no
    new code, but not every diagram on the site, and each drawing kept in
    step with its file by hand.
  - Mermaid's command-line renderer in CI: a Node.js package and a
    headless browser, third party at build time.
- **Revisit when:** a diagram in `diagrams/` needs Mermaid syntax that
  the renderer does not read and the change cannot be drawn with what it
  does; a reader reports that the Architecture pages' diagrams are hard
  to read; Cargobay can record its window, which the home page and Demos
  and Plans could then show; or jabbott.dev changes the markup or classes
  of its header, tiles, or stylesheet that these pages use.

## ADR-0081 — A test of how a cost grows compares a small and a large input timed in one run, never a wall-clock limit

- **Status:** Accepted
- **Date:** 2026-12-06
- **Context:**
  - Four tests checked that work grows as its algorithm should by timing
    it against a fixed limit. In `cargobay-codec`,
    `a_table_with_100000_keys_parses_in_linear_time` and
    `ten_thousand_sibling_tables_parse_in_linear_time` allowed 2 s for
    each parse. In `cargobay-ui`, `a_cut_in_a_huge_cluster_reads_only_what_it_keeps`
    and `a_huge_text_costs_what_a_short_one_does` allowed 500 ms.
  - On 2026-12-06 they failed while other projects were compiling on the
    same 16-core machine. With a load average of 61, one parse of 100,000
    keys took 3.24 s; it takes 0.17 to 0.30 s on an idle machine, in a
    debug build. With a load average of 24, the ui tests took about
    600 ms; they take 40 to 170 ms when idle. The code had not changed:
    a fixed limit cannot tell a busy machine from a slower algorithm.
  - `.claude/rules/testing.md` forbids widening a limit or retrying a
    test, and asks a cost test to "catch a slower algorithm, not only
    slower code". The user chose comparing sizes on 2026-12-06.
- **Decision:**
  - `cargobay_core::testing::cost::check_ratio(name, limit, small,
    large)` times the same work on a small and a large input, in turn,
    for `ROUNDS` (5) rounds, and checks that the shortest time of the
    large one is under `limit` times the shortest of the small one. It
    returns the ratio. Load slows both inputs alike, and only ever adds
    time, so the shortest time is the closest to the work's own cost.
  - The four tests use it:
    - TOML: ten times the entries (1,000 to 10,000, or 10,000 to
      100,000, in six shapes) in under 30 times as long. Measured: 9.7
      to 11.9; a parser that compared every key with every other: about
      100.
    - ui: a cluster of 4 MiB against one of 8 KiB, and a text of 32 MiB
      against one of 64 KiB, in under 10 times as long. Measured: 0.93
      to 1.07; reading the whole input: about 500.
  - A new test of how a cost grows uses `check_ratio` too.
- **Consequences:**
  - The four tests pass on a busy machine and on a slow one, and fail
    on a fast one if the algorithm gets slower, which a fixed limit
    could miss.
  - They no longer catch work that gets slower by the same factor at
    every size. Measuring that is the benchmarks' job (`cargo xtask
    bench`, ADR-0035), which have no suite for TOML parsing, `cut_to` or
    `Modal` yet.
  - They run each input five times: the two TOML tests took 4.8 s
    together in a debug build on an idle machine.
  - Other tests still time work against a fixed limit: `font`'s
    `tests/outline.rs` (2 s) and `tests/atlas.rs` (500 ms), and
    `core`'s `tests/path.rs` (10 s, and ADR-0051's comparison of
    `resolve` with `canonicalize`). They have not failed under load yet,
    and are left as they are.
- **Alternatives considered:**
  - Count the work instead of timing it: deterministic, but the parser
    and the cut would carry counters for the tests' sake, and a counter
    proves only what it counts.
  - Time with the thread's processor time instead of the wall clock:
    `std` has no such clock, and `cargobay-codec` and `cargobay-ui` may
    not use `cargobay-platform`, which would have to declare one.
  - Raise the limits: `testing.md` forbids it, and the next busier
    machine would fail them again.
  - The same ratios, plus benchmark suites for TOML parsing and the two
    cuts: offered, not chosen.
- **Revisit when:** a `check_ratio` test fails on a machine where the
  code is unchanged; one of the other fixed-limit tests above fails
  under load; or a benchmark suite for TOML parsing, `cut_to` or `Modal`
  is added.

## ADR-0082 — M4.3 changes `editor` too: a Save command on Ctrl+S, the session captured, toasts, the editor's two settings, a keymap layer for a trusted folder, the folder's name in the title strip and a question before closing with unsaved changes; a trusted folder whose check now warns is asked about again

- **Status:** Accepted; ADR-0083 waits past 2 s at close for a save that writes in place, reads a trusted folder's settings file at open only when the check finds nothing, refuses a folder argument that is not UTF-8, and restores only a session's files whose real path is inside the folder
- **Date:** 2026-12-10
- **Context:**
  - ADR-0070 left M4.3 the binary and `gui`: the window's clipboard and a
    waker, opening a folder from the command line, its `TrustStore`, the
    editor's settings, the keymap's workspace layer, the workers and their
    channel, and the session. It counted two crates. M4.13 then left M4.3
    more, in `editor`'s own words: "M4.13 builds no way to capture the
    layout into a `Session` and binds no key to a save", and the title
    strip says `NO FOLDER` with no way to name a folder. The keymap reads
    two layers, the default and the user's (ADR-0064), and ADR-0067 kept
    the settings' layers apart because the keymap reports each problem
    with its layer, so a folder's `[keymap]` needs a layer of its own.
    Tab's spaces are `editor::edit::INDENT_SPACES`, a constant, 4
    (ADR-0065). Nothing in `editor` shows a toast, so a save that failed
    would fail unseen.
  - ADR-0078 has M4.3 run `trust::check` again each time a trusted folder
    opens and show its warnings, without saying what the user can then do.
  - Closing the window drops every buffer; recovery of unsaved buffers is
    M4.9's, after this task.
  - On 2026-12-10, starting M4.3, the user chose the recommended option of
    each question: "All in M4.3" (three crates: `gui`, `editor` and the
    binary); for a trusted folder whose check now warns, "Prompt again,
    keep grant"; `editor.tab_size` is "Tab's spaces only"; and closing with
    unsaved changes is "Ask first".
- **Decision** (the user chose each option on 2026-12-10):
  - **M4.3 changes three crates.** `gui` gives the binary the window's
    clipboard, a waker for its workers and the metrics its frames are
    drawn with. `editor` gains what the binary needs of the workbench
    (below). The binary does the rest.
  - **A trusted folder whose check warns is asked about again.** The
    folder opens untrusted, and stays so until the check, which runs on
    a worker, comes back. If the store trusts it and the check found
    nothing, it is trusted. If the check warns, the trust prompt shows the
    warnings, and the folder is trusted only once the user picks **Trust**;
    **Don't trust** opens it untrusted this time and leaves `trust.toml`
    as it is, since the grant that trusts it may be a folder above it.
  - **The editor's settings** are `editor.soft_wrap`, `true` or `false`,
    `false` by default (ADR-0063), and `editor.tab_size`, a whole number
    from 1 to 16, 4 by default: the spaces Tab inserts, to the next
    multiple of it, the spaces Shift+Tab removes, and the spaces an indent
    of selected lines adds (ADR-0065). A tab character still shows 4
    columns wide (`view::TAB_STOP_SPACES`). Both apply to every editor,
    from the user's `settings.toml` and a trusted folder's
    `.cargobay/settings.toml` over it, and are resolved again when the
    folder's trust changes. `[ui] side_panel` and `bottom_panel` are
    still read once, from the user's file, before a folder opens.
  - **A trusted folder's `[keymap]` is a layer of its own,**
    `keymap::Layer::Workspace`, over the user's, which is over the
    default; each problem names its layer. It is read when the folder is
    trusted, and dropped when it is not.
  - **Ctrl+S saves** (`file.save`, "File: Save", as Visual Studio Code
    binds it): the buffer of the editor whose text has focus, or else the
    one the active group shows. The workbench hands it back as
    `Request::SaveFile`, and the binary runs `Buffers::save` in
    `SaveMode::Check` on a worker. A save that asks opens the save
    question; a failed save, a read-only buffer, or a save already running
    shows a toast.
  - **Toasts.** `Workbench::notify` shows a `ui` toast. The binary shows
    one when a folder cannot be opened, a file cannot be opened or saved,
    a folder cannot be trusted, or the session cannot be saved; each is
    logged too.
  - **The title strip names the open folder,** by its last name, shown as
    the explorer shows names (a hidden character as U+FFFD); `NO FOLDER`
    while none is open.
  - **The session** is captured by `Workbench::session`: one group, or the
    groups side by side as a row split of equal weights, each editor with
    its file, selection and scroll, and the active group. The binary saves
    it when the window closes, on a worker, and waits for that and the
    saves still running up to 2 s in all, as `docs/01-architecture.md`'s
    shutdown rule says. A folder whose session is still being restored
    (its files loading) keeps the session it had. Restoring loads each
    file the session names on a worker, then calls `Workbench::restore`;
    a file that cannot be loaded is left out, with a warning in the log.
  - **Closing with unsaved changes asks first.** When the window is asked
    to close and a buffer is modified, `Workbench::ask_close` opens a
    modal dialog naming each modified file, with **Cancel** and **Close
    anyway**, which is disabled for `DIALOG_DELAY` and then until no key
    is held, as the other dialogs' buttons that act (ADR-0079). Escape
    cancels. The answer comes back as `Request::Close`.
  - **The binary's workers:** clamp(cores − 1, 1, 4) threads
    (`docs/01-architecture.md` → "Threading model") run the jobs
    (`workspace`'s `LoadJob`, `SaveJob` and `ReadDirJob`, opening a
    folder, trusting it, and saving the session) from one queue, and send
    each result back on an `mpsc` channel, waking the window. The loop
    takes at most 64 results a turn, after the turn's input, and wakes
    itself for the rest.
  - **Opening a folder** runs on a worker: `Folder::open`,
    `TrustStore::load` with the home folder (`std::env::home_dir`, kept
    only if absolute, ADR-0078), `trust::check`, `Session::load`, and the
    folder's settings file when the store trusts it. A folder that cannot
    be opened shows a toast, and the window stays at `NO FOLDER`.
- **Consequences:**
  - Good: the window edits, saves, restores and protects a folder's files
    end to end, and a save that fails, or a close that would lose changes,
    is shown.
  - Good: a folder that someone else may now change is never trusted
    silently, and declining it does not destroy a grant of the folders
    around it.
  - Bad: one change of three crates to review, larger than ADR-0070
    planned. `editor`'s public API changes: `Request` gains `SaveFile`
    and `Close` (it is `#[non_exhaustive]`), `workbench::Command` gains
    `Save`, `Workbench::run` returns the request a command makes,
    `Keymap::read` and `Keymap::bundled` take the folder's layer, and
    `Layer` gains `Workspace`.
  - Bad: a trusted folder that warns asks at every open until the path is
    fixed, and opens untrusted for the moment its check takes; a folder's
    settings and bindings apply only after it.
  - Bad: a tab character and Tab's spaces can disagree in width when
    `editor.tab_size` is not 4.
  - Follow-up: M4.9 recovers unsaved buffers after a crash; M4.5 reloads
    settings when they change; tabs still show no modified mark
    (M4.13's "Left for later").
- **Alternatives considered:**
  - A new task for the `editor` part, M4.3 waiting for it: two smaller
    reviews, one more round trip; not chosen.
  - For a trusted folder that now warns: the same prompt, but **Don't
    trust** revokes the grant, which may be a parent folder's and so
    untrust its other folders; or staying trusted with a toast of the
    warnings, which trusts a folder someone else may have changed.
  - `editor.tab_size` also setting how wide a tab character shows, as
    Visual Studio Code's `editor.tabSize` does: the view's layout and the
    motions' columns would change too.
  - Closing without asking, with a warning in the log, until M4.9: the
    first build used for a day of edits could lose them to one click.
  - Merging a folder's `[keymap]` into the user's table: a problem would
    name the wrong layer (ADR-0067).
- **Revisit when:** users ask for a tab character's width as a setting;
  a trusted folder's prompt shows at every open for a path that cannot be
  fixed; M4.9 recovers unsaved buffers, which may make the close question
  unneeded; or a folder's `[ui]` keys are asked to apply.

## ADR-0083 — M4.3's security review: closing waits for a save that writes in place, a warned folder's settings are read only after Trust, a folder argument must be UTF-8, and a session restores only files really inside the folder

- **Status:** Accepted; ADR-0096 keeps opening a folder from the window out of M4.4, in the backlog
- **Date:** 2026-12-10
- **Context:**
  - M4.3's security review, on 2026-12-10, of the binary that ADR-0082
    describes found one medium problem and four low ones, with no new
    `unsafe`, socket, process or crate.
  - Medium: closing waits at most 2 s for saves still running (ADR-0082,
    `docs/01-architecture.md`'s shutdown rule), then ends the process,
    and with it the workers, which are not joined. A save that writes in
    place (`text::file::write_in_place_if`, the save question's **In
    place**, ADR-0068) is not atomic: a write cut off leaves the new
    text's start over the old text's end, in every name of a hard link.
    On a slow file system a write past 2 s is possible. An atomic save
    cut off leaves only its private temporary file behind.
  - Low: opening a folder read its `.cargobay/settings.toml` whenever
    `trust.toml` granted it, before the check's verdict was known, as
    ADR-0082 says. A folder the check warns about stays untrusted until
    **Trust** (ADR-0082), so the file was parsed, then dropped unused,
    while the folder was untrusted, which ADR-0067 says never happens.
  - Low: `core::cli::Args::from_env` reads an argument that is not UTF-8
    lossily, so `cargobay 'proj\xff'` opened a folder named
    `proj\u{FFFD}`, which anyone who can write its parent can make, and
    which a grant of a folder above it may trust with no prompt.
  - Low: restoring a session loaded each file it names whose path is
    inside the folder, and the load follows links, so a file there that
    is a link to one outside the folder was read whole into memory on a
    worker before the workbench left it out.
  - Low, not changed here: a save job that panics leaves its buffer
    marked as saving, since `workspace::buffers` has no call to clear a
    lost save (roadmap note on M4.3).
- **Decision** (the user chose each recommended option on 2026-12-10):
  - **Closing waits for a write in place.** The binary keeps the buffers
    whose save writes in place; closing waits for each to report back,
    however long it takes, and keeps the 2 s cap for the session's save
    and the atomic saves. A write in place whose job panics is not waited
    for.
  - **A warned folder's settings are read only after Trust.** Opening a
    folder reads its settings file only when the store trusts the folder
    and the check found nothing about it; otherwise it is read once the
    user picks **Trust** (`TrustJob`), as before.
  - **A folder argument must be UTF-8.** The binary reads its arguments
    as `OsString`s and refuses one that is not UTF-8, with its usage,
    exiting 2, naming the argument's place.
  - **A restored file must really be inside the folder.** Before a
    session's file is read, its path is canonicalized on the worker, and
    the file is read only if that real path is inside the folder's
    canonical root; else it is left out of the restore, read not at all,
    with a warning in the log.
- **Consequences:**
  - Good: closing never cuts off a write in place; no byte of an
    untrusted folder's settings file is parsed before **Trust**; a folder
    argument names exactly one folder; a link in the folder cannot make a
    restore read a file outside it, unless it is swapped in between the
    check and the read, and even then no editor shows it.
  - Bad: a write in place that hangs (a dead network file system) keeps
    the window open, answering no input, until the process is killed.
  - Bad: a folder whose name is not UTF-8 cannot be opened from the
    command line until a folder can be chosen in the window (M4.4).
  - Follow-up: the loop's error path (a window that fails) and Xlib's
    exit on a lost X connection still end the process during a write in
    place; `workspace` gains a way to clear a save whose job panicked
    when a task touches `buffers` again.
- **Alternatives considered:**
  - A longer cap for writes in place: a write past it is still cut off.
  - Checking a restored file after reading it: it was read by then.
  - Refusing a non-UTF-8 argument in `core::cli`: a fourth crate for
    M4.3, and other tools may want the lossy reading.
- **Revisit when:** a user reports a window that will not close during
  a save in place; folder names that are not UTF-8 are asked for; or
  `workspace` gains a way to clear a lost save.

## ADR-0084 — M4.8's regex: Unicode 18.0.0's general categories, scripts, script extensions and simple case folding kept in `crates/regex/ucd/`; patterns in the syntax of Rust's `regex` crate, leftmost-first; a search runs over a `&str` or chunks of one

- **Status:** Accepted
- **Date:** 2026-12-14
- **Context:**
  - M4.8 builds `cargobay-regex`: a parser, a Thompson NFA (a graph of
    states joined by character steps and empty steps) and a Pike VM (an
    NFA simulation that keeps every possible state at once, so it runs in
    time linear in the input for every pattern), with Unicode classes and
    case-insensitive matching (`docs/subsystems/text-and-formats.md`).
  - `std` answers only a few Unicode properties (`char::is_alphabetic`,
    `is_whitespace`, `is_lowercase`, `is_uppercase`, `is_numeric`). It has
    no general category, script or case folding. `char::to_lowercase`
    is not case folding: it leaves `ς` (final sigma) and `ſ` (long s)
    alone, which fold to `σ` and `s`.
  - ADR-0018 keeps official Unicode Character Database (UCD) files in the
    repository and generates tables from them with `cargo xtask ucd`; its
    "Revisit when" names this task. `cargobay-regex` may depend only on
    `cargobay-core` (`docs/01-architecture.md`), so it cannot use
    `cargobay-text`'s tables or its `Rope`.
  - ADR-0076 publishes every library on crates.io; a crate that compiles
    in tables generated from Unicode data ships that data and carries the
    Unicode License v3, as `cargobay-text` does.
  - On 2026-12-14 the user approved the download of five files and chose
    the input and the syntax below, each the recommended option of those
    offered.
- **Decision** (the user chose these three on 2026-12-14):
  - **Unicode data.** Five files of Unicode 18.0.0, the version of Rust
    1.100.0's `std`, are kept unchanged in `crates/regex/ucd/18.0.0/`,
    downloaded on 2026-12-14 from
    `https://www.unicode.org/Public/18.0.0/ucd/`, with a copy of
    `license.txt` that is byte-identical to `cargobay-text`'s:

    | File | Bytes | SHA-256 |
    | :- | -: | :- |
    | `extracted/DerivedGeneralCategory.txt` | 282,143 | `d6b151d2d40ee9b1876d26f417980f45ffae47b6055ccf7203cb31f07a030f94` |
    | `Scripts.txt` | 196,089 | `0071fd81b6aeae25f6e8bce8efec3066a6476a91b49bdb2f52dc76e817862a6a` |
    | `ScriptExtensions.txt` | 21,145 | `5c9d34a922f687726f2a8bcf57d49f905987e51f1b21b58c95a00fbe255cec23` |
    | `CaseFolding.txt` | 88,776 | `a004797658a457bec4dc11683e39f69249ea3b595b752dbea6721c4c9f587b0d` |
    | `PropertyValueAliases.txt` | 83,536 | `06c4c8eaf7b0bf34abe73b113da1215bd784ac254d4c223600b90267caa4bbbd` |
    | `license.txt` | 1,995 | `e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96` |

    The paths are those under the download URL; the copies are kept side
    by side, so `DerivedGeneralCategory.txt` is in
    `crates/regex/ucd/18.0.0/` itself, not in an `extracted/` folder.
    `cargo xtask ucd` pins them as it pins ADR-0018's and also writes
    `crates/regex/src/unicode/tables.rs`; `--check`, the `ci` step, covers
    both crates' tables. A test fails when the tables' Unicode version is
    not `char::UNICODE_VERSION`. `\p{Greek}` follows Script_Extensions, as
    Unicode Technical Standard #18 advises; `\p{sc=Greek}` follows Script.
    Case-insensitive matching uses simple case folding (the `C` and `S`
    lines of `CaseFolding.txt`). `cargobay-regex`'s license becomes
    `Apache-2.0 AND Unicode-3.0`, its package ships `ucd/`, and
    `cargo xtask crates` checks that license as it checks `text`'s.
  - **Input.** A search runs over a `&str`, or over any iterator of
    `&str` chunks, such as a rope's `Chunks`, with no copy. Offsets are
    byte offsets into the whole text (ADR-0019). A start that is past the
    end or inside a character is an error, never a panic.
  - **Syntax and semantics.** Patterns follow the syntax of Rust's `regex`
    crate (the Perl family) and its leftmost-first rule: the leftmost
    match wins, and among matches starting there, the one the pattern
    prefers (the first alternative, the greedy or lazy choice). Capture
    groups are reported. `\d`, `\w`, `\s` and `\b` follow Unicode. The
    differences, each documented in the crate:
    - `.` without the `s` flag matches neither LF nor CR, and with `m`,
      `^` and `$` treat LF, CR LF and a lone CR as line ends, as ADR-0019's
      lines do. Rust's `regex` does that only with its `R` flag.
    - Backreferences and lookaround are refused, as the spec says; so are
      the flags `u` and `R`, and `\b{start}`, `\<` and `\>`.
    - `Limits` bounds the pattern's length, its nesting, a counted
      repetition and the memory the compiled pattern and one search may
      take; a pattern past one is refused with an error.
- **Consequences:**
  - Good: the classes and folding agree with `std`'s Unicode version and
    are generated from pinned files, as the grapheme tables are. Patterns
    work as users of Rust, Perl, JavaScript and Visual Studio Code's
    search expect, with the documented differences. Searching a buffer
    copies nothing.
  - Bad: about 657 KB more Unicode text in the repository, and the
    generated tables in the binary. A search over chunks keeps the chunks
    it has read past a match until the next search, at worst the rest of
    the text.
  - Follow-up: M4.4 uses the engine for find and replace and project
    search; vim mode (M7.4) documents the differences from Vim's syntax;
    `syntax`'s declarative lexers (M13.2) use it.
- **Alternatives considered:**
  - Four files, without `ScriptExtensions.txt`: characters shared by
    scripts, such as U+3001, would match only `\p{Common}`. Not chosen.
  - No download, only `std`'s properties and `char::to_lowercase`: wrong
    folds (`ς`, `ſ`), and no general categories or scripts. Not chosen.
  - Keeping the new files in `crates/text/ucd/18.0.0/`, as ADR-0018 says:
    `cargobay-regex`'s package would not ship the data its tables come
    from.
  - Only `&str` input: a search of a buffer would copy it first. Not
    chosen.
  - POSIX extended syntax with leftmost-longest matches, as `grep -E`: no
    lazy quantifiers, shorthands or named groups. Not chosen.
- **Revisit when:** Rust's `char::UNICODE_VERSION` changes (the files move,
  as ADR-0018 says); a language pack needs a property the files do not
  give (such as `XID_Start` or `Emoji`); a user's pattern hits a limit in
  normal use; or vim mode needs syntax the engine refuses.


## ADR-0085 — M4.4 splits in three: M4.15 builds project search and the file finder's index in `workspace`, M4.16 find and replace in a file, and M4.4 keeps the Search view, the finder and the binary's wiring; queries read as Visual Studio Code's do; search skips ignored, binary and large files and works before trust; the finder matches on workers

- **Status:** Accepted; ADR-0087 adds that the walk's listing never
  enters a link, but until M4.17 a read can follow a link or wait on a
  pipe swapped in after its check
- **Date:** 2026-12-14
- **Context:**
  - M4.4 (`search: find and replace, project search, file finder`) has
    no `Decide first` line, but reading the code on 2026-12-14 to start
    it showed that it reaches four crates: `workspace` for the search and
    the finder's index (`docs/subsystems/editor.md` puts the index in
    `files`), `editor` for find and replace, the Search view and the
    finder, the `cargobay` binary for the jobs on its workers, and
    `cargobay-bench` for the budget of `docs/00-overview.md` (project
    search of Cargobay's repository in at most 300 ms, warm). `CLAUDE.md`
    asks that a change past three crates be raised.
  - The spec says only "project search on workers with `cargobay-regex`;
    streaming results" and "fuzzy file finder index". It does not say
    how a query reads, which files a search reads, whether search waits
    for trust (ADR-0014), or where the finder matches. `cargobay-regex`
    reads Rust's `regex` syntax (ADR-0084), and the default keymap
    already binds Visual Studio Code's Linux keys (ADR-0065).
  - `files::FileTree` reads one folder at a time for the explorer; a
    search and a finder need every file the ignore rules include. An
    `Ignore` holds at most 1 MiB of ignore files (ADR-0067), so a walk
    that kept every folder's files would stop applying them partway
    through a large project.
  - On 2026-12-14 the user chose the recommended option of each of four
    questions: "Split in three", "VS Code's defaults", "Skip ignored,
    untrusted OK" and "On workers, fresh index".
- **Decision** (the user chose all four on 2026-12-14):
  - **The split** (ADR-0024). Two new tasks are listed before M4.4 and
    done first:
    - **M4.15** (`workspace: project search and the file finder's
      index`), in `workspace` and `cargobay-bench`, headless:
      `workspace::search` and the finder's index and ranking in
      `workspace::files`, with `cargobay-bench` suites that measure them
      on Cargobay's repository.
    - **M4.16** (`editor: find and replace in a file`), in `editor`, with
      the binary's wiring for a search of a large buffer on a worker and
      its golden scenes.
    - **M4.4** keeps the part that finishes what it promised: the Search
      view, the finder, and the binary's jobs for both, with results
      streamed to the main loop. It depends on M4.15 and M4.16.
  - **A query reads as Visual Studio Code's does** (M4.15 builds it,
    M4.16 and M4.4 use it). The text is found literally, ignoring case,
    by default. Three toggles change that: match case, whole word, and
    regular expression, in `cargobay-regex`'s syntax (ADR-0084). Whole
    word keeps a match only where neither of its edges falls between two
    word characters (`\w`); matches are taken from the left, none
    overlapping, and one that fails is skipped, as Visual Studio Code
    does. With the regular expression toggle on, a replacement expands
    `$1`, `${name}` and `$$` as Rust's `regex` crate expands them; with
    it off, the replacement is literal (M4.16).
  - **Which files project search reads** (M4.15). It walks the folder's
    files that the ignore rules include, as the explorer marks them,
    never through a symbolic link, folders first and each folder's names
    in the explorer's order. It skips a file over 16 MiB
    (`buffers::LARGE_FILE_BYTES`) and a binary file, one with a NUL byte
    in its first 8 KiB and no UTF-16 byte-order mark (a test like Git's),
    and reads the rest as a buffer loads them (`text::encoding`). It
    stops at 10,000 matches and says so. A file open in a buffer is
    searched in the buffer's text, so unsaved edits count, and its
    results carry the buffer's id and version, so that results for an
    older version are dropped. Search reads and never runs anything, so
    it works in a folder the user has not trusted; trust guards running
    code (ADR-0014).
  - **The walk keeps the ignore files of the folders on its path** only:
    a folder's files are dropped when the walk leaves it, so the 1 MiB
    budget applies to one path at a time, and every path is judged as the
    explorer judges it.
  - **The finder matches on workers** (M4.15 builds it, M4.4 runs it). A
    worker walks the folder when the finder opens, since nothing watches
    the folder until M4.5, and keeps up to 100,000 files, then says the
    list is cut short. Each query is a job over the shared index, with a
    number; a result for an older number is dropped. The main thread
    never matches a large list (`AGENTS.md` rule 6).
  - **Results stream.** A search job hands each file's matches to its
    caller as it finds them, and the caller can stop it; the binary
    (M4.4) sends them to the main loop, which takes at most
    `MAX_RESULTS_PER_TURN` a turn (ADR-0082). A new search stops the one
    before it.
- **Consequences:**
  - Good: three reviews, each within three crates: M4.15 headless and
    measurable on its own, M4.16 and M4.4 each `editor` with the binary.
    Users of Visual Studio Code find the toggles, the defaults and the
    keys they know. A search of an untrusted folder shows what is in it
    before the user decides to trust it.
  - Good: a large file, a binary file or a hostile pattern cannot hold a
    search: the pattern is bounded by `Limits` (ADR-0084), each file by
    16 MiB, and the results by 10,000 matches; the walk never follows a
    link out of the folder.
  - Bad: the roadmap gains two tasks, and M4.4 waits for both. A match in
    an ignored file, a file over 16 MiB or a binary file is not found
    until a later task adds a way to include them. A file the walk
    reaches as an ignored folder's descendant is never searched, even if
    it is open.
  - Bad: the finder's list can be out of date while it is open, until
    M4.5's watcher; reopening it reads the folder again.
  - Follow-up: M4.15 records the suites' times on the reference machine
    in its notes; M4.16 builds the find widget and the replacement's
    expansion; M4.4 builds the views and the jobs.
- **Alternatives considered:**
  - Two tasks, one headless (M4.15) and M4.4 with everything in `editor`
    and the binary: one larger review of the views and the wiring.
  - M4.4 whole, across four crates: the largest review, past
    `CLAUDE.md`'s limit.
  - Regular expressions by default: a literal search of `foo(` would
    need escaping or a toggle.
  - Search only in trusted folders: safer in principle, but reading files
    is what the explorer already does before trust.
  - Searching ignored files too, with the same limits: slower in a folder
    with build output such as `target/`.
  - Matching the finder's list on the main thread with the palette's
    matcher: less code, but a large folder could cost a frame a
    keystroke.
- **Revisit when:** the search suite on the reference machine passes
  300 ms; a user needs to search ignored or binary files; M4.5's watcher
  lands, so the finder's index can follow changes instead of reading the
  folder again; or a folder's files pass 100,000 in normal use.

## ADR-0086 — `cargobay-regex` skips to a byte that can start a match when its pattern has no literal prefix, so project search ignoring case meets its budget

- **Status:** Accepted
- **Date:** 2026-12-14
- **Context:**
  - M4.15's search suite took 688 ms (median) to search Cargobay's
    repository for `rope` as a new query reads it, ignoring case, on the
    reference machine, against the budget of 300 ms, warm
    (`docs/00-overview.md`, ADR-0085). Of the 15.5 MB of text it read,
    reading took 17 ms, decoding 33 ms and walking the folder 27 ms; the
    Pike VM took 524 ms, stepping every character at about 30 MB/s.
  - ADR-0084's engine skips ahead only to a literal prefix
    (`Hir::prefix`), with `str::find`, when no match is in progress.
    Ignoring case turns each letter into a class (`r` becomes `[Rr]`),
    so `(?i)rope` has no prefix; the same search with match case took
    14 ms.
  - On 2026-12-14 the user chose the recommended of four options: "First-
    byte skip in regex", over splitting each search across the workers,
    both, or an accepted exception to the budget.
- **Decision** (the user chose it on 2026-12-14):
  - When a pattern has no literal prefix and cannot match the empty
    string, compiling it works out the bytes a match's first character
    can start with (`Hir::first_bytes`): the first byte in UTF-8 of each
    character a match can start with, assertions passed over, a class's
    ranges taken whole, so the table may hold bytes no match starts with
    but never leaves one out. It holds only bytes that start a
    character, never continuation bytes.
  - When no match is in progress, the VM moves to the next byte in the
    table, within the chunk it is in, or to the chunk's end, as it moves
    to a prefix today, and goes on from there.
  - A table that holds more than 64 of the 128 ASCII bytes, as `.`'s
    does, is not used: a search would stop at nearly every byte. Over
    15 MB of Cargobay's text, `.+x` searched 5% slower with one, and
    `\w+`, whose table holds 63, 25% faster.
  - The API and the matches are unchanged.
- **Consequences:**
  - Good: on the reference machine the search suite now takes 151 ms
    for `rope` and 164 ms for `struct \w+`, both ignoring case. Over the
    same 15 MB, against the engine before, `(?i)rope` went from 518 to
    65 ms, `(?i)struct \w+` from 577 to 81 ms, `\s+$` from 659 to
    327 ms, and `[a-z]+_[a-z]+` from 640 to 471 ms, each with the same
    matches; `.+x` and `[^\n]` stayed within 1%.
  - Good: every search through the engine gains, M4.16's find in a file
    and vim mode's (M7.4) among them.
  - Bad: a program holds a 256-byte table more, and M4.15 changes a
    third crate, which the `security-reviewer` looks at with the rest.
    A pattern that can start with almost any character, or can match
    the empty string, still runs at about 30 MB/s.
- **Alternatives considered:**
  - Splitting each search across the workers: about four times faster
    for every pattern on the reference machine, but a search would hold
    every worker, so loads and saves would wait behind it.
  - Both: the most code and review.
  - An accepted exception to the budget, as ADR-0066 made for typing at
    10,000 carets: no code, but the default search would take more than
    twice its budget.
  - A first character set searched by `memchr`-like code for up to three
    bytes: faster for one or two bytes, but no faster than the table for
    a class, and more code.
- **Revisit when:** a search that matters runs a pattern whose table is
  not used, such as one starting with `.` or `\w`, and is too slow; or
  the search suite passes 300 ms again on the reference machine.

## ADR-0087 — A new task, M4.17, stops `workspace`'s reads from following a link or waiting on a pipe swapped in after their check, and M4.4 waits for it; M4.15 is ticked with the race named

- **Status:** Accepted; ADR-0089 answers M4.17's open question (`openat` one folder at a time), and M4.17 is built
- **Date:** 2026-12-14
- **Context:**
  - M4.15's security review, on 2026-12-14, proved two races in
    `read::bounded`, the reader that every file read of
    `cargobay-workspace` shares: ignore files, settings, the session and
    the trust store since M4.7, and project search since M4.15. It
    checks a file with `symlink_metadata`, then opens it by name with
    `File::open`, which follows a symbolic link and waits on a pipe.
    - A link swapped in for the file between the check and the open, or
      for a folder on its path after the walk listed it, makes search
      read a file outside the folder, shown as a project file. In the
      review's probe, 877 of 727,117 searches did so through the file's
      own name. Swapping a folder gave 27,829 results from outside over
      8,888 searches.
    - A pipe (a FIFO) swapped in the same way holds a worker in the open
      for good, where no stop reaches it.
    - Both need another program writing in the folder while it is read:
      a shared folder, a sync client, a container mount, or a program
      run from the project.
  - `std` gives no way to close them on every OS. The file needs an open
    that refuses a link and never waits on a pipe (`O_NOFOLLOW` and
    `O_NONBLOCK` on Linux), checked against the identity taken before it
    (`platform::file::FileId`, ADR-0070). The folders on its path need
    opens relative to a folder held open (`openat`, or `openat2` with
    `RESOLVE_BENEATH` on Linux 5.6 and later). Those are declarations in
    `cargobay-sys` and wrappers in `cargobay-platform`, two crates past
    M4.15's three, and they change every caller of `read::bounded`, not
    only search.
  - The review's other findings are fixed in M4.15 itself, within
    ADR-0085's limits:
    - Search and the finder's index stop between any two entries, a
      folder's listing included.
    - A ranking stops once a newer query makes it stale.
    - Their walks keep the explorer's 10,000 entries a folder, go at
      most 256 folders deep, and hold at most 100,000 entries at once in
      the folders on their path.
    - The index holds at most 16 MiB of paths.
    - Search looks at its stop after every match, those whole word
      skips included, and the regular expression reads a file a chunk at
      a time only while the search is not stopped.
    - `cargobay-regex` marks a shared class's first bytes once.
    - The `Debug` of a search's results shows where each match is, not
      its text.
  - One cost stays: a hostile `.gitignore` costs about 200 ms an entry
    to apply, in M4.7's glob matcher. A walk now stops between entries,
    so a stop waits for at most one entry's lookup.
  - On 2026-12-14 the user chose the recommended option of each of two
    questions:
    - "New task, gate M4.4", over fixing the file's own name in M4.15
      (five crates, with the folders on the path left open) and holding
      M4.15 unticked until the whole fix;
    - for the glob cost, "Backlog with a trigger", over a task now or no
      record.
- **Decision** (the user chose both on 2026-12-14):
  - **M4.17** (`platform: opening a file beneath a folder without
    following links (Linux); workspace: every read uses it`) makes
    `read::bounded` refuse a link and never wait on a pipe for every
    caller. It opens the file without following a link and without
    blocking, then checks that the opened file is the one checked. It
    reaches the file through folders held open from the root, so that
    no folder on the path can be swapped for a link. It is listed before
    M4.4.
  - **M4.4 depends on M4.17**, so no search result reaches the window
    before the race is closed.
  - **M4.15 is ticked with the race named.** The walk's listing never
    enters a link. Until M4.17, a read it makes can follow a link or
    wait on a pipe swapped in after its check.
  - **The glob matcher's cost** goes to the backlog, with a trigger: a
    bound on the work of one `Ignore::is_ignored` in `IgnoreLimits`.
- **Consequences:**
  - Good: one fix, in the one reader, for every caller. The new `sys`
    and `platform` code gets its own review. Nothing in the window shows
    search results before it lands.
  - Bad: until M4.17, a program that can write in a folder while it is
    searched can make search read a file outside it, or hold a worker on
    a pipe. A folder's ignore files and its `.cargobay/settings.toml`,
    which refuse a link (`Links::Refuse`), have been open to both since
    M4.7. The user's own settings, the session and the trust store follow
    a link at their own name on purpose (`Links::Follow`), so only the
    pipe's wait applies to them, in the user's own folders. M4.4 waits
    for one more task.
  - Follow-up: M4.17, with the `security-reviewer`; the backlog row on
    the glob matcher's cost; the macOS and Windows opens with their
    ports (M11, M12).
- **Alternatives considered:**
  - Fixing the file's own name in M4.15, with std's
    `OpenOptionsExt::custom_flags` and no new `unsafe`: it closes the
    pipe and the swapped file, but a swapped folder on the path stays
    open, and M4.15 spreads to five crates.
  - Holding M4.15 unticked until the whole fix: nothing is lost, but
    finished work waits on a task of a different kind.
- **Revisit when:** M4.17 lands; or code outside `workspace` reads files
  from a folder the user does not control before it does.

## ADR-0088 — M4.16's find in a file searches on a worker for every buffer, highlights each match in `amber-halo` with the current one selected, floats at the top right of its editor group, and keeps 10,000 matches, which Replace All replaces

- **Status:** Accepted
- **Date:** 2026-12-15
- **Context:**
  - M4.16 (`editor: find and replace in a file`) builds the find widget
    over an editor, with the query of M4.15 (`workspace::search`, which
    reads as Visual Studio Code's does, ADR-0085), and asks for "a search
    of a large buffer on a worker". It has no `Decide first` line, but
    reading the code on 2026-12-15 to start it left four questions open:
    which searches run on a worker, how matches show, where the widget
    sits, and how many matches it keeps.
  - M4.8 noted that `Regex::find_iter` takes time quadratic in the text
    for some patterns. Measured on 2026-12-15 on the reference machine,
    in a release build with a load average of about 6, `.*b|a` found
    every match in 4 KiB of `a` in 0.37 s, in 16 KiB in 6.0 s, and in
    64 KiB in 102 s. So no buffer size makes a regular expression safe
    to search on the main thread, which never waits (`AGENTS.md` rule 6,
    ADR-0012).
  - The theme has `amber-halo`, amber at 16%, for the controls' halos
    (ADR-0049); the selection is `teal-glow` (ADR-0063). A token of its
    own for a match would change `cargobay-ui`'s theme too, a fourth
    crate after `editor`, the binary and `workspace`.
  - `ui`'s stack layout places each child by its node's alignment, so a
    panel can sit over an editor's corner without moving its text.
  - M4.15's search keeps at most 10,000 matches (`search::MAX_MATCHES`).
    A one-byte pattern in a 16 MiB buffer has up to 16 million matches.
  - On 2026-12-15 the user chose the recommended option of each of four
    questions: "Always on a worker", "amber-halo, current selected",
    "Floating top-right" and "10,000; Replace All repeats".
- **Decision** (the user chose all four on 2026-12-15):
  - **Every find search runs on a worker**, whatever the buffer's size.
    The workbench hands its owner a job with the buffer's id, its
    version, its text (a rope, cloned in O(1)) and a number, and takes
    back a result only for its group's latest number and the buffer's
    version searched; an older one is dropped. A new search stops the one
    before it, between two chunks of text even inside one slow match, as
    project search stops (ADR-0087). A replacement also runs on a worker:
    it expands each match's replacement there, and the workbench applies
    the edits as one undo step only while the buffer is at the version
    they were made for.
  - **Matches show in `amber-halo`**, behind their text and under the
    selection; the selection is painted in place of any match it covers.
    The current match is the editor's selection, in `teal-glow`. No token
    is added. The theme file gains a contrast check of `text` on
    `amber-halo` over `editor-bg`.
  - **The widget floats at the top right of its editor group**, over the
    editor, so the text does not move when it opens. Each group has one,
    which acts on the editor the group shows and keeps its query when
    the group shows another editor or is built again.
  - **Find keeps 10,000 matches** (`search::MAX_MATCHES`), and its count
    says when there are more. Replace All replaces the matches kept, in
    one undo step; the search that follows finds the rest, so running it
    again goes on.
- **Consequences:**
  - Good: one path for every search, which no pattern or buffer can turn
    into a frozen frame. The look needs no new token. The widget hides
    no line of the editor's layout, only what it covers. Memory for one
    search is bounded by 10,000 ranges, and for one Replace All by those
    and their replacements.
  - Bad: matches show one worker's round trip after a keystroke, later
    when the workers are busy. The widget covers the ends of the first
    lines under it. A buffer with more than 10,000 matches needs Replace
    All run more than once.
  - Follow-up, in M4.16: `workspace::search` gives a match iterator that
    a stop flag ends between chunks, for the jobs; `editor` gains the
    `find` module and the widget; the binary runs the jobs and passes
    the frame's metrics to the results, which scroll a match into view.
- **Alternatives considered:**
  - A literal query on a buffer of at most 64 KiB searched on the main
    thread: instant in the common case, but two paths, and a size limit
    that is a guess.
  - New `find-match` and `find-current` tokens: the look could change
    apart from the controls, at the cost of a change to `cargobay-ui`.
  - A bar docked above the editor: it hides nothing, but the text moves
    when it opens and closes.
  - Replace All with no cap: one step for any count, but up to 16 million
    edits and hundreds of MB for a one-byte pattern in a 16 MiB buffer.
- **Revisit when:** a find search's round trip shows as a visible delay
  while typing, on the reference machine; a user asks for find colors of
  their own in a theme; or Replace All's repeats are reported as a
  problem.

## ADR-0089 — M4.17 reaches a file beneath a folder with `openat`, one folder at a time from a handle on the root, which works on every Linux, rather than `openat2`

- **Status:** Accepted
- **Date:** 2026-12-15
- **Context:**
  - M4.17 makes `workspace`'s reads refuse a symbolic link at every name
    beneath a folder's root and never wait on a pipe (ADR-0087). Its
    `Decide first` line asked how to reach the file without following a
    link on its path. Linux has two ways:
    - `openat(2)`, one name at a time, each relative to the folder opened
      before it, with `O_NOFOLLOW`. Linux has had it since 2.6.16, and
      `O_PATH`, which opens a folder only to look things up in it, since
      2.6.39.
    - `openat2(2)` with `RESOLVE_BENEATH` and `RESOLVE_NO_SYMLINKS`: the
      whole path in one call, which refuses a link at any name and any
      way out of the folder. It needs Linux 5.6. glibc has no wrapper for
      it, so it would be called through the variadic `syscall(2)`.
  - Cargobay's Linux floor is a distribution with glibc 2.31
    (`docs/03-platforms.md`). Ubuntu 20.04 has glibc 2.31 and ships Linux
    5.4, which has no `openat2`. A sandbox whose seccomp filter predates
    it, as Docker's default profile did before Docker 20.10, refuses it
    too.
  - `std` cannot open a file relative to a folder it holds: `std::fs::Dir`
    exists in Rust 1.100.0 but is unstable (the `dirfd` feature,
    rust-lang/rust#120426). So `cargobay-sys` declares the call
    (ADR-0074).
  - Measured on 2026-12-15 on this repository's 1,769 tracked files, whose
    paths are 5.4 names deep on average, opening each and reading its
    metadata, five rounds on a 16-thread machine with a load average of 8
    to 10: a plain open by path took 2.26 to 4.43 ms for all of them, the
    `openat` chain 7.34 to 9.82 ms, and `openat2` 2.71 to 5.00 ms. A
    project search of the repository takes a median of 158 ms against its
    300 ms budget (M4.15's note of 2026-12-14).
  - On 2026-12-15 the user was asked to choose among the `openat` chain,
    `openat2` alone, and `openat2` with the chain as a fallback, and chose
    the first, the recommended one.
- **Decision** (the user chose the first of three on 2026-12-15): M4.17
  reaches a file beneath a folder through `openat`, one folder at a time
  from a handle on the root, each folder opened with `O_PATH`,
  `O_DIRECTORY` and `O_NOFOLLOW`, and the file with `O_NOFOLLOW` and
  `O_NONBLOCK`. Cargobay does not call `openat2`.
- **Consequences:**
  - Good: one way to open, which works on every Linux Cargobay supports
    and in every sandbox that allows `openat`, and which every test run
    exercises. macOS has `openat` and `O_NOFOLLOW` too, and Windows can
    open a name relative to a folder it holds, so M11 and M12 can take
    the same shape.
  - Bad: a read makes one call for each folder on its path, and closes
    each. On this repository that is about 5 ms more for a whole project
    search than a plain open, and about 5 ms more than `openat2` would
    be. A deeper tree costs more in proportion.
  - Follow-up, in M4.17: `openat` and its flags in `cargobay-sys`; the
    open beneath a folder in `platform::file`; `workspace::read::bounded`
    on it.
- **Alternatives considered:**
  - `openat2` alone: one call, as fast as a plain open, and the kernel
    checks the whole path; but on a Linux older than 5.6, or in a sandbox
    that refuses it, every read of a folder's files would fail, and
    raising the floor would change `docs/03-platforms.md`.
  - `openat2`, falling back to the chain on `ENOSYS` or `EPERM`: the
    fastest where it can be, and works everywhere, but two ways to open,
    and tests reach the fallback only by forcing it.
- **Revisit when:** Cargobay's Linux floor rises to a kernel with
  `openat2` (5.6 or later); or a project search of a deep tree misses its
  budget on the reference machine, with the opens' share of the time
  measured.

## ADR-0090 — Two new tasks close the races M4.17's review found outside it: M4.18 holds a folder's root open for every read beneath it, and M4.19 loads a buffer beneath its folder's root; M4.4 waits for both

- **Status:** Accepted; ADR-0091 answers M4.18's question: the root is held open; ADR-0093 answers M4.19's: saves get a task of their own, M4.20; ADR-0094 opens a file of no folder beneath its parent folder held open, in place of `open_regular`
- **Date:** 2026-12-15
- **Context:**
  - M4.17's security review, on 2026-12-15, confirmed that every read
    through `read::bounded` stays beneath the folder's root on Linux
    (ADR-0087, ADR-0089). It ran probes for 10 s each through
    `cargobay-workspace`'s public API, on the reference machine, and
    found four risks outside M4.17's `Do` lines. None is new, and M4.17
    makes none worse:
    - **A buffer's load follows a link and waits on a pipe (High).**
      `buffers::LoadJob::run` canonicalizes the path, then
      `text::file::load` checks it with `fs::metadata` and opens it with
      `File::open`, both by path. The binary loads this way when the
      explorer opens a file and when a session is restored
      (`crates/app/src/jobs.rs`). In the review's `load-link` probe,
      183,333 of 574,598 loads swapped by `RENAME_EXCHANGE`, and 458 of
      707,667 swapped by rename, gave a buffer the text of a file
      outside the folder under the inside file's path. In `load-fifo` a
      worker hung on the third load; four such loads hold every worker.
    - **The root is opened by its path for every read (Medium).**
      `platform::file::open_beneath` opens `root` by its path each
      time, as its documentation says, so a program that can write in
      the folder above the root can swap the whole root for a link. The
      review's `root` probe gave 21,828 search matches from outside by
      rename and 188,437 by `RENAME_EXCHANGE` in 10 s.
    - **The walk lists folders by path (Low).** `files` and search list
      a folder with `fs::read_dir` by its path, between two checks that
      miss a swap and a swap back, so the names, never the contents, of
      files outside entered the finder's index in 578 of 186,176 runs by
      `RENAME_EXCHANGE` and 1 of 198,362 by rename.
    - **`SettingsFile::write` saves by path (Low, latent).** After its
      read beneath the root, `create_dir_all` and `text::file::save`
      follow a link at `.cargobay` or at the file's name. Nothing calls
      it yet.
  - Holding the root open needs `cargobay-platform` and
    `cargobay-workspace`; loading a buffer beneath it needs
    `cargobay-text`, which reads and decodes a file only by its path
    today, `cargobay-workspace` and the binary, whose two loads need the
    folder. One task would change four crates, past the three that
    `CLAUDE.md` names as the sign of a task scoped wrong.
  - On 2026-12-15 the user answered "Yes, draft it" to adding a roadmap
    task for the buffer-load and root-swap races, then "Accept it" to
    this record as drafted, with M4.4 waiting for M4.18 and M4.19.
- **Decision** (the user accepted it as drafted on 2026-12-15):
  - **M4.18** (`platform: a folder's root held open; workspace: every
    read beneath it starts there`) makes every read beneath a folder
    start from its root as it was when the folder opened. How the root
    is held is its `Decide first` question.
  - **M4.19** (`text: a load from an open file; workspace: a buffer
    loads beneath its folder's root`) opens a buffer's file with
    `open_beneath` from the held root, and `text` decodes the file
    opened. Whether saves come too is its `Decide first` question. It
    depends on M4.18.
  - **Both are listed before M4.4, and M4.4 depends on both**, as
    ADR-0087 made it wait for M4.17: the Search view and the finder put
    search results in the window and open files from them, through the
    reads and loads these tasks fix.
  - **The walk's listing by path goes to the backlog**, with a trigger:
    an agent's context taking the explorer's names or the file index
    (M9.3), where a name from outside would leave the machine.
  - **`SettingsFile::write` goes to the backlog**, with a trigger: the
    first caller of `SettingsFile::write`.
- **Consequences:**
  - Good: the High risk, in the binary today, is closed before more of
    the window loads files. Each task stays within three crates and gets
    its own review. M4.18 also saves reopening the root for every file
    a search reads, if the root is held open.
  - Bad: M4.4 starts two tasks later. A listing can still put a name
    from outside in the explorer or the index for a moment, until its
    backlog item is scheduled.
  - Follow-up: the `security-reviewer` reruns the `root`, `load-link`
    and `load-fifo` probes for M4.18 and M4.19. Saves are M4.19's
    question.
- **Alternatives considered:**
  - One task for both: four crates, past `CLAUDE.md`'s sign of a task
    scoped wrong.
  - Both after M4.4: the Search view and the finder would reach the
    window with both races open, the order ADR-0087 refused for M4.17.
  - The backlog only: the High risk is in the binary today, with no
    trigger left to wait for.
  - The walk's listing in M4.18: `std` lists a folder only by its path,
    so it needs `fdopendir` and `readdir` with `struct dirent64`'s
    layout in `cargobay-sys`, or `/proc/self/fd`, for names only.
- **Revisit when:** a probe or report shows a read or a load leaving its
  folder after M4.18 and M4.19; or M9.3 is about to take the explorer's
  names or the file index into an agent's context.

## ADR-0091 — M4.18 holds a folder's root open: `Folder::open` opens it once as an `O_PATH` descriptor, and every read beneath it starts there

- **Status:** Accepted; ADR-0092 changes how `Root::open` reaches the folder: it refuses a link at every name of the path, not only the last
- **Date:** 2026-12-16
- **Context:**
  - Since M4.17, `platform::file::open_beneath` opens the root by its
    path for every file it opens beneath it, links on the way followed
    (ADR-0089). A program that can write in the folder above the root
    can swap the whole root for a link between two reads: M4.17's
    security review read 21,828 search matches from outside by rename,
    and 188,437 by `RENAME_EXCHANGE`, in 10 s (ADR-0090).
  - ADR-0090 made M4.18 the task that fixes this, and left how the root
    is held as its `Decide first` question. There were two ways:
    - Hold it open: `Folder::open` opens the root once, as an `O_PATH`
      descriptor (one that only looks names up, reading nothing), and
      every read beneath it starts from that descriptor. A folder moved
      or swapped after it opened is still the one read.
    - Keep its identity: `Folder` records the root's `FileId` (device,
      inode number and birth time, ADR-0070), and each read opens the
      root by its path and refuses it if the identity differs. No
      descriptor is held, but every read still looks the root up by its
      path, a swapped or moved root makes every read fail until the
      folder opens again, and a root deleted and made again passes where
      the file system reports no birth time and reuses the inode number.
  - `Folder` is plain data today (`Clone`, `Debug`, `PartialEq`, `Eq`):
    the binary clones it into its jobs, and nothing compares two
    folders. `std::os::fd::OwnedFd` closes its descriptor when dropped,
    and is `Send` and `Sync`.
  - On 2026-12-16 the user was asked to choose between the two, and
    chose the first, the recommended one.
- **Decision** (the user chose the first of two on 2026-12-16):
  - `cargobay-platform`'s `file` gets `Root`, a folder held open with
    `O_PATH`, `O_DIRECTORY`, `O_NOFOLLOW` and `O_CLOEXEC`. `Root::open`
    follows links on the way to the folder, as the folder the caller
    chose, but refuses one at the folder's own name: a caller passes a
    canonical path, which has none, so a link there was put there since.
    Clones share the one descriptor, which closes when the last clone
    drops. `open_beneath` takes a `&Root` in place of the root's path, so
    nothing opens a root by its path for a read any more. Every other
    system fails with `Error::Unsupported`, until M11.8 and M12.2.
  - `cargobay-workspace`'s `Folder::open` canonicalizes the path, as
    today, then holds the root with `Root::open`. Where that is
    unsupported, the folder holds none, and its reads go by name as they
    do today on those systems. Two folders are equal when their
    canonical roots are, as today, whichever folder each holds.
  - `read::bounded`'s `Links::Beneath` takes the `Folder`, and starts
    from its held root: the ignore files, a folder's
    `.cargobay/settings.toml` and search. A workspace's `SettingsFile`
    keeps its `Folder`, so its reads start there too.
- **Consequences:**
  - Good: a root swapped for a link, or moved, after the folder opened is
    still the folder every read reaches, with nothing to compare and no
    inode number to be reused. Each read makes one open fewer, the
    root's by its path. M4.19 can open a buffer's file from the same
    held root.
  - Bad: an open folder holds one descriptor, whatever its clones; the
    binary opens one folder. A folder removed while it is open is still
    held, and every read in it finds nothing. A folder moved while open
    is still read, and shown under the path it opened at. The explorer
    and the walk still list a folder by its path (ADR-0090's backlog
    item), so after a swap they can list names from the folder at the
    path while every read comes from the held one; a name the held
    folder lacks reads as no file. `SettingsFile`'s check of `.cargobay`
    by its path before the read, which names a link `Linked`, looks at
    the path too. The trust check (`trust::check`) and the session still
    look at the folder by its path.
  - Follow-up, in M4.18: `file::Root` and `open_beneath` from it; the
    `Folder`, `read::bounded` and `SettingsFile` changes; tests that swap
    the root after it opens; the `security-reviewer`'s `root` probe
    rerun; `docs/subsystems/sys-and-platform.md`,
    `docs/subsystems/editor.md`, the two crates' READMEs and the
    diagrams.
- **Alternatives considered:**
  - Keep the root's `FileId` and compare it on every read: no descriptor
    held and `Folder` stays plain data, but every read still looks the
    root up by its path, a swapped root fails every read rather than
    reading the folder that opened, and a root made again can pass where
    the file system reports no birth time.
- **Revisit when:** a user opens so many folders at once that their held
  descriptors near the process's limit (`ulimit -n`, 1,024 by default);
  or macOS (M11.8) or Windows (M12.2) cannot hold a folder open to look
  names up in.

## ADR-0092 — `Root::open` opens a folder's path one name at a time and refuses a link at any name

- **Status:** Accepted
- **Date:** 2026-12-16
- **Context:**
  - ADR-0091 (M4.18 holds a folder's root open, and every read beneath
    it starts there) had `Root::open` follow links on the way to the
    folder and refuse one only at the folder's own name. `Folder::open`
    canonicalizes the path first, then holds the folder at it, so two
    lookups of the path happen one after the other.
  - M4.18's security review, on 2026-12-16, found three low-severity
    gaps in that:
    - F2: between the two lookups, a program that can write in a folder
      on the way can put a link at a middle name of the canonical path,
      which `Root::open` followed, so the folder held was not the one
      the canonical path named, while trust and the session still
      looked at that path. Its probe, with a link swapped in at a middle
      name for 10 s, held a folder outside under the inside path 497
      times by rename and 56,202 times by `RENAME_EXCHANGE`.
    - F3: a trailing `/` (or `/.`) made the kernel follow a link at the
      folder's own name, so the one refusal ADR-0091 had could be
      passed by a caller's spelling of the path.
    - F1: `Folder`'s ignore reads checked `.git` and each folder by its
      path before reading beneath the held root, so a swap could make
      the rules of the held folder go unread (fixed in the code, with
      no decision needed).
  - The review also found (F4) that a held folder keeps its file system
    busy: `umount` refuses, and after `umount -l` reads go on in the
    detached tree until the folder closes; and (F5) that the docs
    claimed a swap "changes nothing read", when the walk still lists
    names by path and a folder's settings are checked by path first.
  - On 2026-12-16 the user was asked whether to fix F2 in M4.18 or
    leave it for the backlog, and chose to fix it in M4.18, the
    recommended option.
- **Decision** (the user chose the first of two options on 2026-12-16):
  - `Root::open` opens `/` for an absolute path, or the current folder
    for a relative one, then opens each name of the path in the folder
    before it with `openat` and `O_PATH`, `O_DIRECTORY`, `O_NOFOLLOW` and
    `O_CLOEXEC`, as `open_beneath` opens the folders on its way. A link,
    or anything else that is not a folder, at any name is refused with
    `Error::NotAFolder`, naming the path down to it. A `..` goes up from
    the folder reached; a trailing `/` or `.` changes nothing.
  - `Folder::open` maps `Error::NotAFolder` to
    `WorkspaceError::NotAFolder`, as it mapped a link at the root's own
    name before.
  - This replaces the part of ADR-0091's decision that followed links on
    the way to the folder; the rest of ADR-0091 stands.
- **Consequences:**
  - Good: a canonical path has no link in it, so the folder held is the
    one that path named when it opened, or none: a link swapped in at
    any name since is refused. F3's trailing `/` is refused with the
    rest. Each name costs one `openat`, which happens once a folder
    opens.
  - Bad: a caller that passes a path with a link in it is refused; every
    caller canonicalizes first, and the API docs say so. A program that
    can write in a folder on the way can still exchange two real folders
    (`RENAME_EXCHANGE`), so the folder at the path is the one held: no
    lookup by path can tell, and `trust::check` warns before trust for
    each folder on the way that others may write (ADR-0077). A folder on
    the way that the process cannot search was already refused by
    canonicalizing.
  - Docs, F4 and F5: the API docs of `file::Root`, the platform spec and
    the two crates' READMEs say a held folder keeps its file system
    mounted, and every document that said a swap "changes nothing read"
    now says a swap cannot make a read come from another folder.
  - Follow-up, in M4.18: the walk in `hold_root` and its tests (a link at
    every name, a trailing `/` and `.`, `..`, relative paths, `/`, an
    empty path and a NUL byte); `Folder::open`'s mapping; the docs above.
    Left for its backlog row: `SettingsFile::write`, which after a swap
    would read the held folder's settings and save them by path into
    the other folder (ADR-0090's backlog item).
- **Alternatives considered:**
  - Leave F2 in the backlog: the folder held could differ from the
    canonical path that trust checked, for a program that can already
    write in a folder on the way, which `trust::check` warns about.
    Fixing it here cost one function and its tests.
  - Compare the held folder's `FileId` with the canonical path's after
    holding it: two lookups by path again, so a swap between them still
    passes.
- **Revisit when:** a caller needs to open a folder through a link it
  chose, rather than by its canonical path; or macOS (M11.8) or Windows
  (M12.2) cannot open a folder one name at a time without following a
  link.

## ADR-0093 — M4.19 loads buffers beneath the folder's root and leaves saves to a new task, M4.20, which M4.4 waits for too

- **Status:** Accepted
- **Date:** 2026-12-16
- **Context:**
  - ADR-0090 (two tasks close the races M4.17's review found: M4.18
    holds a folder's root open, M4.19 loads a buffer beneath it) left
    M4.19 one `Decide first` question: whether saves come too.
  - A buffer's save writes by path. `text::file`'s save, its
    `prepare` and its `write_in_place_if` follow the chain of symbolic
    links at the path to the file they name (ADR-0025, the atomic save),
    and make the temporary file in that file's folder. A buffer's path
    is canonical when it loads, so it holds no link then. A program that
    can write in the folder can put one at that path later, and the
    buffer's next checked save (`SaveMode::Check`, ADR-0069) then
    follows it out of the folder: it replaces the file the link names
    when that file has one name and the new file's owner and group are
    its own, as they are for the user's own files in the user's own
    folders. This comes from reading the code: no probe has measured
    it. "Write in place" (`SaveMode::InPlace`) writes only into the file
    its question named (ADR-0070), and otherwise runs as a checked save,
    which follows the link the same way.
  - Saving beneath the held root needs `renameat` and `unlinkat` in
    `cargobay-sys`, which declares only `openat` and `mkfifo` of these
    today; a temporary file made, given its permissions, renamed and
    removed beneath the root in `cargobay-platform`; and a save that
    writes through those, which `cargobay-text` cannot make itself,
    since it may depend only on `core` ("Dependency matrix" in
    `docs/01-architecture.md`). M4.19's loads already change `text`,
    `workspace` and the binary, so one task for both would change five
    crates, past the three that `CLAUDE.md` names as the sign of a task
    scoped wrong.
  - On 2026-12-16 the user was asked whether saves come in M4.19, get a
    task of their own before M4.4, or get one after M4.4. The question
    named the new task's crates as `sys`, `platform`, `text` and
    `workspace`.
- **Decision** (the user chose the first of three options, the
  recommended one, on 2026-12-16):
  - **M4.19 loads only.** Its saves keep writing by path, as ADR-0025's
    atomic save does.
  - **M4.20** (`platform: a file saved beneath its folder's root;
    workspace: a buffer saves there`) makes a buffer of a folder's file
    save beneath the folder's held root (M4.18): the temporary file made
    and renamed into place from the held folder, never through a link,
    with `renameat` and `unlinkat` declared in `cargobay-sys`. Its
    `Decide first` question is whether `cargobay-text`'s save gains a way
    to save through a folder held open, a fourth crate, or
    `cargobay-workspace` writes the text with `text::encoding::encode`,
    which is public, through files `cargobay-platform` makes, leaving
    `text` unchanged.
  - **M4.20 is listed after M4.19 and before M4.4, and M4.4 depends on
    it**, as on M4.17, M4.18 and M4.19 (ADR-0087, ADR-0090).
- **Consequences:**
  - Good: the load race, in the binary today, closes in a task of three
    crates with its own security review. The write side closes before
    the Search view and the finder open more files from the folder, and
    gets a review of its own.
  - Bad: M4.4 starts three tasks later than ADR-0085 planned. Until
    M4.20, a save can still replace a file outside the folder through a
    link swapped in at the buffer's path.
  - Follow-up: M4.20 and its review; a probe of a checked save through
    a swapped link, for the `security-reviewer`. `SettingsFile::write`
    stays in the backlog with its trigger (ADR-0090), and can save the
    way M4.20 chooses.
- **Alternatives considered:**
  - Saves in M4.19: five crates in one task, past `CLAUDE.md`'s sign of
    a task scoped wrong.
  - Saves in a task after M4.4: the Search view and the finder would
    reach the window while a save can still leave the folder.
- **Revisit when:** a probe shows a save leaving its folder after M4.20;
  or M4.20's `Decide first` answer needs `text` and a fourth crate.

## ADR-0094 — A buffer's load of a file of no folder opens it beneath its parent folder held open, not with `open_regular`

- **Status:** Accepted
- **Date:** 2026-12-16
- **Context:**
  - ADR-0090 (M4.19 loads a buffer beneath its folder's root) had a
    load of a file of no folder, `Buffers::open`, open the file with
    `platform::file::open_regular`, which follows links at every name
    but never waits on a pipe (M4.17).
  - M4.19's security review, on 2026-12-16, found that this load
    canonicalizes the path and then opens it by that path, following
    links, so a link that another program puts at a name of the
    canonical path in between makes the buffer, keyed by the canonical
    path, hold another file's text. A later save would write that text
    over the file the path names. Its probe, swapping for 10 s through
    the public API, did so 355 times by rename and 159,917 times by
    `RENAME_EXCHANGE` with the file swapped for a link, and 345 and
    85,505 times with a folder on its path swapped. It is Low: the
    load did the same before M4.19, and the binary loads with
    `Buffers::open` only when no folder is open, when the explorer
    offers no file. But M4.4's opening of a file from a path would
    reach it, and `finish_load` finds an open buffer by its path, so
    `Buffers::open_in` could be handed such a buffer as already open.
  - On 2026-12-16 the user was asked whether to fix it in M4.19, or put
    it in the backlog with M4.4's open from a path as its trigger.
- **Decision** (the user chose the first of two options, the
  recommended one, on 2026-12-16):
  - `Buffers::open`'s load canonicalizes the path, as before, so a link
    in the path given is still followed there. It then holds the
    canonical path's parent folder open with `platform::file::Root::open`,
    which refuses a link at any name of it (ADR-0092), and opens the
    file's own name in it with `platform::file::open_beneath`, which
    refuses a link there and never waits on a pipe. So the file loaded is
    the one the canonical path named, or the load is refused.
  - This replaces `open_regular` for that load in ADR-0090's decision;
    the rest of ADR-0090 stands. Where `platform` cannot hold a folder
    (macOS until M11.8, Windows until M12.2), the load goes by the
    canonical path, as before.
  - Both loads refuse alike: a folder is `WorkspaceError::Load` with
    `TextError::NotRegularFile { directory: true }`, as before M4.19;
    anything else that is not a regular file, or a link where none is
    followed, is `WorkspaceError::NotRegularFile`; and a link or a file
    on the way is `WorkspaceError::NotBrowsable`.
- **Consequences:**
  - Good: no buffer is named after one file while holding another's
    text, whichever way it was opened, before M4.4 opens files from a
    path. The change stays in `workspace`, at one `openat` for each name
    of the parent's path a load.
  - Bad: a link swapped in at a name of the path after canonicalizing
    now fails the load where it was followed before; the user opens the
    file again. A parent folder the process can reach but not open with
    `O_PATH` is refused; canonicalizing it needed the same search
    permission, so none is known.
  - Follow-up, in M4.19: the load, its tests (a link in the path given
    still followed; links swapped in while loads run never giving a
    buffer another file's text), the `security-reviewer`'s probe rerun,
    and the docs that said `Buffers::open` opens with `open_regular`.
- **Alternatives considered:**
  - The backlog, with M4.4's open from a path as the trigger: nothing
    reaches it in the binary today, but M4.4 would.
  - Open with `open_regular`, then compare the identity of the file
    opened with the canonical path's: `platform::file::metadata` follows
    links, so a link swapped back between the open and the look passes,
    and two looks by path stay a race.
- **Revisit when:** a user opens a file through a path whose folders the
  process may search but not open; or macOS (M11.8) or Windows (M12.2)
  cannot hold a folder open to open a name in.

## ADR-0095 — M4.20 saves a folder's buffer beneath the folder's held root through `platform::file::Place`, which `workspace` drives; `text`'s save stays as it is

- **Status:** Accepted
- **Date:** 2026-12-16
- **Context:**
  - ADR-0093 (M4.19 loads beneath the folder's root; saves get M4.20)
    gave M4.20 one `Decide first` question: whether `cargobay-text`'s
    save gains a way to save through a folder held open, a fourth crate,
    or `cargobay-workspace` writes the text with `text::encoding::encode`
    through files that `cargobay-platform` makes, leaving `text`
    unchanged.
  - `text::file`'s save, `prepare` and `write_in_place_if` follow the
    links at the buffer's path (ADR-0025, ADR-0069, ADR-0070). A link put
    at the path, or at a folder on its way, after the buffer loaded
    sends a checked save, an answer's save or a write in place to a file
    outside the folder (ADR-0093).
  - `cargobay-text` may depend only on `core` ("Dependency matrix" in
    `docs/01-architecture.md`), so a save beneath a folder held open
    there would need the caller to supply each step, through a new public
    abstraction, and a rework of the atomic save's internals.
  - On 2026-12-16 the user was asked to choose between the two, with
    their costs: two copies of the save's order of steps, which can
    drift, against four crates and a new abstraction in `text`.
- **Decision** (the user chose the first of two options, the
  recommended one, on 2026-12-16):
  - **`text` is unchanged.** Its path save stays the save of a file of
    no folder, and of every file where `platform` holds no folder open
    (macOS until M11.8, Windows until M12.2).
  - **`cargobay-sys`** declares `renameat`, `unlinkat`, and the
    `openat` flags `O_WRONLY`, `O_CREAT` and `O_EXCL`, with `openat`'s
    fourth argument, the mode, passed with `O_CREAT`.
  - **`cargobay-platform`'s `file::Place`** is a file's place beneath a
    held `file::Root` (M4.18): the folder that holds the file, opened one name
    at a time from the root and refusing a link at any name, as
    `open_beneath` opens its way (M4.17, M4.18), held open; and the
    file's name in it. It looks at the name without following a link
    and refuses anything but a regular file; opens it to write, never
    through a link and never waiting on a pipe, checked to be the file
    it looked at; makes a new file beside it with `O_CREAT | O_EXCL |
    O_NOFOLLOW`, private (mode 0600) or with a new file's mode, never
    replacing or following anything; renames a file beside it over the
    name with `renameat`, which replaces the name itself, never a file a
    link there names; removes a file beside it with `unlinkat`; and
    syncs the folder. `file::set_permissions` gives an open file
    permission bits (`fchmod`). Every other system fails with
    `Error::Unsupported` until M11.8 and M12.2.
  - **`cargobay-workspace`'s buffer of a folder's file** (one that
    `Buffers::open_in` loaded, or found open) remembers its folder, and
    saves in every `SaveMode` through a `Place` of its relative path
    beneath the folder's held root, in `text`'s order: the temporary
    file, named with `text::file::TEMP_PREFIX`, written with
    `text::encoding::encode` and synced, ADR-0069's look at the file and
    the temporary file before the rename, the target's permissions less
    setuid and setgid, the rename and the folder's sync; and ADR-0070's
    answers, "write in place" into the file asked about only. Errors keep
    `WorkspaceError::Save` with `text`'s `FileStep`s, but a link or
    anything else that is not a regular file at the file's name is
    `WorkspaceError::NotRegularFile` (a folder there stays `Save` with
    `TextError::NotRegularFile { directory: true }`), and a link or a
    file on the way is `WorkspaceError::NotBrowsable`, as loads refuse
    them (ADR-0094). A save of no folder's file writes by path, as
    before.
- **Consequences:**
  - Good: no save of a folder's file writes, renames or removes a file
    outside the folder through a link swapped in at its path or on its
    way; the task changes three crates; ADR-0025's path save, reviewed
    since M1.3, is untouched.
  - Bad: the save's order of steps lives twice, in `text::file` and in
    `workspace::buffers`, and a change to one must be made in the other
    (the subsystem specs say so). A link at the file's own name, which
    a save followed before, now fails the save. A folder on the file's
    way that another program moves out of the root after the save holds
    it is still written in, as reads still read through it (M4.17).
  - Follow-up, in M4.20: the declarations and their tests, `Place` and
    its tests, the save and its tests (links swapped in between a save's
    look and its rename, and between a "write in place" answer and its
    write), the `security-reviewer`'s probe, and the specs, READMEs and
    diagrams. `SettingsFile::write` can save through `Place` when its
    backlog trigger comes (ADR-0090).
- **Alternatives considered:**
  - A save through a folder in `text`: one copy of the order of steps,
    but four crates, past `CLAUDE.md`'s sign of a task scoped wrong, and
    a new public abstraction in `text` for one caller.
- **Revisit when:** the two copies of the save drift, so that a test of
  one passes and the same test of the other fails; or a second caller
  needs a save beneath a folder held open.

## ADR-0096 — M4.4's Search view searches as the user types and only searches; the file finder lists every file before a query; opening a folder from the window stays in the backlog

- **Status:** Accepted
- **Date:** 2026-12-17
- **Context:**
  - M4.4 (`search: find and replace, project search, file finder`) has
    no `Decide first` line. ADR-0085 (M4.4 splits in three) left it the
    Search view, the file finder and the binary's jobs for both, with
    results streamed to the main loop; M4.15 built `workspace::search`
    and the finder's index and ranking, and M4.16 find and replace in a
    file.
  - Reading the code and the docs on 2026-12-17 to start it showed four
    points that change what M4.4 builds:
    - `crates/app/README.md` lists "opening a folder from the window,
      and opening files from a path" as M4.4's, and ADR-0083 (M4.3's
      security review) says a folder whose name is not UTF-8 waits for a
      folder "chosen in the window (M4.4)". M4.4's `Do` lines and
      ADR-0085 do not include it, and the roadmap's backlog lists "a
      command that opens a folder from a typed path, and switching
      folders while one is open", triggered by users asking for it
      (ADR-0070).
    - Nothing says when a project search runs: on each change to the
      query, or only on Enter. Visual Studio Code searches as the user
      types, 300 ms after the last change (its
      `search.searchOnTypeDebouncePeriod`), and ADR-0085 chose its
      defaults for how a query reads.
    - M4.4's title still says "find and replace", which M4.16 built in a
      file. Nothing says whether the Search view replaces across files,
      which would load, edit and perhaps save many files at once.
    - Nothing says what the finder lists before the user types.
      `FileIndex::rank` gives an empty query every path, in the index's
      order (the explorer's), up to 1,000 (M4.15).
  - On 2026-12-17 the user was asked the four questions, each with a
    recommended option.
- **Decision** (the user chose the recommended option of each of the
  four on 2026-12-17):
  - **No folder opens from the window in M4.4.** The backlog item stays
    as it is, with its trigger. `crates/app/README.md` points to it, and
    ADR-0083's status line says so. M4.4 opens files from a path only
    as the explorer does: a path inside the open folder, given to the
    owner as `Request::Open`, which loads it beneath the folder's held
    root (`Buffers::open_in`, M4.19, ADR-0090).
  - **The Search view searches as the user types.** A change to its
    query starts a search 300 ms after the last change; Enter in its
    field, or a toggle turned on or off, starts one at once. Each search
    stops the one before it (`ProjectSearch::start`), and an empty
    query stops the search and clears the results.
  - **The Search view only searches.** It shows the matches grouped by
    file, each opening its file in the active editor group with the
    match selected. Replacing across files is a backlog item, triggered
    by users asking for it.
  - **The finder lists every file before a query.** Ctrl+P opens it in
    the command palette's overlay (`ui::widgets::Palette`), listing what
    the ranking of an empty query gives, the folder's files in the
    explorer's order, up to 1,000, then the ranking of each query,
    each run on a worker (ADR-0085).
- **Consequences:**
  - Good: M4.4 stays within `editor` and the binary, as ADR-0085 planned.
    Users of Visual Studio Code find the Search view and the finder
    behave as they expect. The finder shows the folder's files at once,
    so it also browses.
  - Good: a search runs at most once a pause in typing, not once a
    key, and the one before it stops, so a long search never queues
    behind another.
  - Bad: a folder whose name is not UTF-8 still cannot be opened, from
    the command line or the window (ADR-0083). Changing many files'
    text means find and replace in each file, one at a time.
  - Bad: the main loop gains a deadline, the end of the 300 ms, while the
    user types in the Search view.
  - Follow-up, in M4.4: the Search view, the finder, their commands and
    keys, the binary's jobs, with results streamed, their tests and
    golden scenes, and the docs. A backlog row for replacing across
    files.
- **Alternatives considered:**
  - Opening a folder from the window in M4.4: more code, a new decision
    on switching folders while one is open, and work the backlog keeps
    until users ask.
  - A search only on Enter: less code and fewer searches started, but
    no results until Enter, unlike Visual Studio Code.
  - Replacing across files in M4.4: much larger, as it edits many
    buffers and must decide whether to save them, with its own risks to
    review.
  - A finder empty until the first key: one keystroke more to see any
    file.
- **Revisit when:** users ask to open a folder from inside Cargobay, or to
  replace across files; or a search started as the user types shows in
  a profile as work that holds up a worker another job waits for.

## ADR-0097 — M4.5 splits: M4.21 builds file watching headless (inotify in `platform`, the watcher and its polling fallback in `workspace`, and an open file changed on disk in `buffers`); M4.5 keeps the editor and the binary; a clean buffer reloads, a modified one asks at its save

- **Status:** Accepted
- **Date:** 2026-12-17
- **Context:**
  - M4.5 (`platform: file watching (Linux)`) says, in one line, "inotify
    watcher with debounce and polling fallback", and accepts "external
    edits reload or prompt correctly; watcher limits produce the fix-it
    message". It has no `Decide first` line.
  - Reading the code and the docs on 2026-12-17 to start it showed that
    the task reaches five crates: `sys` (the inotify declarations),
    `platform` (`watch`), `workspace` (`watch`, with the debounce and the
    polling, and `buffers`' "external-change detection and reload/merge
    prompts", `docs/subsystems/editor.md`), `editor` (the prompt) and the
    binary (the watcher's thread, reloading the settings, ADR-0067, and
    the explorer and the finder following changes, ADR-0085). `CLAUDE.md`
    asks that a task past three crates stop, and earlier ones split
    (ADR-0068, ADR-0085).
  - Nothing says what happens to a buffer whose file another program
    changes: whether it reloads, when it asks, or what a merge is.
    A merge needs a view of two texts' differences, which is M8.3's diff
    view.
  - Nothing says what is watched. inotify takes one watch per folder, and
    a user's watches are limited by `fs.inotify.max_user_watches` (135,789
    on the machine this was asked on, kernel 7.2). A build writes
    thousands of files under `target/`, which the ignore rules leave out
    of the explorer's dimmed rows, search and the finder (ADR-0085).
  - Nothing says how long changes are gathered, how often a folder that
    is not watched is polled, or what an overflow of the kernel's queue
    (`IN_Q_OVERFLOW`, 16,384 events here) does.
  - On 2026-12-17 the user was asked the four questions, each with a
    recommended option.
- **Decision** (the user chose the recommended option of each of the
  four on 2026-12-17):
  - **M4.5 splits in two.** A new task, M4.21, builds the part without a
    window, in three crates: `sys`'s inotify declarations,
    `platform::watch` (one inotify instance, one watch per folder, its
    events, a wait that a `Waker` ends, and the limit's error with its
    fix), `workspace::watch` (what is watched, the gathering, the polling
    fallback) and `workspace::buffers`' detection of a change on disk.
    M4.5 keeps `editor` and the binary: the watcher's thread, the
    question, reloading the settings, and the explorer and the finder
    following changes. M4.5 depends on M4.21.
  - **A buffer without unsaved changes reloads; one with them asks at
    its save,** as Visual Studio Code does. When its file changes on
    disk, a buffer whose text is the one last loaded or saved reloads at
    once, as one step of its undo history, so undo brings back the text
    it had. A buffer with unsaved changes keeps them and is marked
    changed on disk; its next save asks: overwrite, reload (dropping the
    changes, which undo brings back), or cancel. A deleted file keeps its
    buffer, marked deleted, and a save makes the file again. A merge
    waits for M8.3's diff view, as a backlog item.
  - **The folders the ignore rules include are watched,** walked as
    search walks them (ADR-0085), with the folders that hold the files
    the caller names: open buffers' files and the settings files, of
    which only those names are reported. Ignored folders such as
    `target/` and `.git` are not watched, so a build neither floods the
    watcher nor takes the user's watches; the explorer reads an ignored
    folder again when it is opened.
  - **Changes are gathered for 100 ms, and polled every 2 s past the
    limit.** Changes are reported once 100 ms pass with no new one, and
    never held more than 1 s. A folder that cannot be watched because
    the limit is reached is polled every 2 s, comparing each entry's
    kind, size and time of change, and the user is told once, with the
    fix: raise `fs.inotify.max_user_watches` with `sysctl`, and keep it
    in a file in `/etc/sysctl.d/`. An overflow reports that everything
    may have changed, and the folder is walked again.
  - Chosen in M4.21, within those answers, for the user's review:
    - The "changed on disk" question is bound to the change it is about,
      as a save's answers are (ADR-0070): `Buffers::save` refuses a
      buffer marked changed on disk with `WorkspaceError::ChangedOnDisk`,
      and only the answer "overwrite" to that change
      (`SaveMode::Overwrite`) lets the save run. A change seen after the
      question asks again; a check that finds the same text again keeps
      the answer. While the buffer is marked, every other save is
      refused, the answers "save as a new file" and "write in place" to
      a save's question included, so no answer to another question
      writes over a change it was not about. A save is refused while a
      check of its buffer runs (`WorkspaceError::CheckInFlight`), as a
      check is while a save runs, so a save cannot start, and ask, while
      a check is finding a change its answer would write over (found by
      the security review).
    - A reload is one edit through the history (ADR-0020): it replaces
      the span between the two texts' common start and common end, so an
      editor's cursors outside it stay where they were, and it is then
      marked saved.
    - Whether a file changed is decided by its text and format, read
      beneath the buffer's folder's root (M4.19) and compared, on a
      worker, with the text last loaded or saved, which each buffer
      keeps. So Cargobay's own save, which the watcher also reports, is
      no change, and a change that leaves the text as it was is none
      either.
    - Paths are watched by name, without following a link at the
      folder's own name (`IN_DONT_FOLLOW`); a link swapped in at a folder
      above can make a watch report another folder's names. A watch only
      says which paths to look at again: every read of a file still goes
      beneath the folder's held root and refuses links (M4.17 to M4.20).
      A polled folder is listed by its path, checked before and after to
      be reached without a link, as the explorer's listing is; a link
      swapped in and back between the two checks can still make a poll
      report another folder's names.
    - `workspace::watch` can be given a limit on its watches below the
      system's, which its tests use to reach the polling fallback; by
      default it has none of its own. From the security review, it
      watches or polls at most 100,000 folders of the folder
      (`WatchOptions::most_folders`, `WorkspaceError::TooManyFolders`), as
      many as the finder indexes files, so that an untrusted folder of a
      million folders cannot take every watch the user's programs share;
      the listings it polls hold at most 100,000 entries in all
      (`WatchOptions::most_polled`, `WorkspaceError::TooManyPolled`), a
      folder past them only tried again to watch; a folder made deeper
      than search's walk goes (256 folders) is not watched; and the
      overflows in one batch of events walk the folder once.
- **Consequences:**
  - Good: two reviews, each within three crates; M4.21 is tested without
    a window, with real inotify in temporary folders.
  - Good: an outside change never overwrites unsaved work, and a reload
    is undone like any edit. A build in `target/` costs no watches and no
    events.
  - Bad: the roadmap gains a task, and M4.5 waits for it. A change to a
    file in an ignored folder that is not open is not reported, so an
    open ignored folder in the explorer is up to date only when read
    again. A change to `.git/info/exclude`, inside `.git`, which is never
    watched, is seen only when the folder is walked again.
  - Bad: past the limit, each folder polled costs a listing and a look at
    each entry every 2 s, on the watcher's thread, at most 100,000
    entries in all. Past 100,000 folders, or that many polled entries,
    changes in the rest are not seen until the folder is given again or
    they can be watched.
  - Bad: `buffers::SaveMode`, which is not `#[non_exhaustive]`, gains
    the variant `Overwrite`, which breaks a caller that matches it with
    no wildcard arm: a break of a public API, recorded here (`AGENTS.md`
    rule 10). Nothing in the workspace matches it so; the binary uses
    `matches!`.
  - Follow-up: M4.21 builds the four parts above, with their tests and
    docs; M4.5 shows the question, reloads the settings, follows changes
    in the explorer and the finder, and runs the watcher's thread; a
    backlog row for merging an outside change with unsaved ones.
- **Alternatives considered:**
  - Three tasks (`sys` and `platform`; `workspace`; `editor` and the
    binary): smaller reviews, one more task to track.
  - M4.5 whole: one review of five crates, past `CLAUDE.md`'s limit.
  - Asking at once when a modified buffer's file changes (as JetBrains'
    IDEs do), or about every change, even of a clean buffer: more
    interruptions; asking about every change is noisy when a build tool
    or Git rewrites many files.
  - Watching only what is open (buffers' folders, the explorer's open
    folders): fewest watches, but the finder's index would not follow
    changes. Watching every folder, ignored ones too: exact everywhere,
    but `target/` alone can hold thousands of folders.
  - Gathering for 50 ms and polling every 1 s, or 300 ms and 5 s: faster
    to show, or cheaper.
- **Revisit when:** users ask to merge an outside change with unsaved
  ones (with M8.3's diff view); a folder in normal use needs more
  watches than the system allows; or an ignored folder's changes must
  show without opening it again.
