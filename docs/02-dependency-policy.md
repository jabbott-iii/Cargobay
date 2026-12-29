# 02 — Dependency policy

## The rule

> **Build it ourselves unless building it is unreasonable.** A third-party
> crate is used only when it passes the exception test below, the user has
> approved it, and it is recorded in the register in this document.

The approved set of third-party crates is **empty** (ADR-0001). `Cargo.lock`
holds only workspace packages today. `cargo xtask deps` fails on any
package whose source `xtask/deps-allowlist.txt` does not name (M0.3);
`scripts/check-deps.sh` is the narrower check the Claude Code hook falls
back to when `xtask` cannot be built.

A crate the owner publishes is **first party**, not third party
(ADR-0071): every owner the registry lists, and the repository it is
built from, belong to the owner's GitHub account,
`https://github.com/jabbott-iii` (`.claude/rules/dependencies.md` →
"When a package is first party" says how to check both). It needs no
exception when the crates it brings in are first party too. The change
that adds one still lists it in this document, pins it (a Git dependency
to a full commit hash), and adds its source to `xtask/deps-allowlist.txt`,
and the user approves that change.

The first planned is Lunite (<https://github.com/jabbott-iii/Lunite>,
MIT), the owner's own scripting language and interpreter, which runs
plugins (ADR-0073). Its crates are to come from crates.io at exact
versions (`=x.y.z`), in `cargobay-script`'s manifest alone, each listed
in `xtask/deps-allowlist.txt` with ADR-0073 (M15.1). Cargobay links its
interpreter only: `lunite`'s `jit` feature, which brings in the one
Lunite crate with `unsafe` code, stays off. Its crates are on crates.io
at 0.1.0, which only reserves their names (checked on 2026-12-29).

The second planned is `nadir-codec` (<https://github.com/jabbott-iii/Nadir>,
Apache-2.0), whose inflate and PNG decoder `cargobay-codec` is to wrap in
place of a port (ADR-0074, which keeps `unsafe` to where nothing safe does
the job). It is to come from crates.io at an exact version, with its `png`
feature, in `cargobay-codec`'s manifest alone, bringing in `nadir-core`;
M10.7 lists both in `xtask/deps-allowlist.txt` with ADR-0074.
Neither has `unsafe` code at 0.4.0. Cargobay's checks do not read a
registry crate's source, so each new version is read for `unsafe` and
for its dependencies before it is pinned.

Outside programs are a separate category: they are **managed tools**
(ADR-0002). Cargobay installs, updates, configures and runs them as child
processes. They are never linked, bundled or reimplemented.

## What counts as a dependency

| Counts (needs approval) | Does not count |
| :- | :- |
| Any crate from crates.io or git in any `[dependencies]`, `[dev-dependencies]` or `[build-dependencies]` table | The Rust toolchain and `std` |
| Vendored or copied third-party source code, including "just one file" | OS libraries and frameworks we call through FFI (listed below) |
| A build script that downloads anything or runs third-party code | Managed tools run as child processes (listed below) |
| A git submodule containing code | Fonts and other assets with a compatible license (listed below) |
| A `cargo install`-ed tool that CI depends on | GitHub Actions used by CI, pinned by commit SHA (`docs/04-quality.md`; checked by `cargo xtask workflows`, ADR-0022) |
| Bundling an outside program's binary in Cargobay's download (ADR-0002) | Code the owner wrote in another repository (such as Nadir), ported in with a note in the change |

The demo site (ADR-0030, ADR-0080) loads jabbott.dev's stylesheet and
script and Google Fonts in its visitors' browsers, and names the author's
GitHub portrait as its pages' picture for link previews. None of them is in
the repository, the binary or `xtask`, so they are not dependencies. The
Mermaid renderer and Markdown reader that draw its Architecture pages
(`xtask/src/site/diagram.rs`, `markdown.rs`) are Nadir's, the owner's
code, ported in with a note in each file.

Reading a public specification (LSP, DAP, CommonMark, TrueType, ZIP,
DEFLATE, PNG, QOI, TOML, JSON, VT/ECMA-48, the APK and AAB formats) and
implementing it ourselves is **not** a dependency. That is the intended path.

Depending on another repository's crates across repositories (for example,
a path or git dependency on Nadir's `codec`) **does** count. A crate from
the owner's own account is first party (above, ADR-0071); anyone else's is
third party, and its code is ported instead.

### OS libraries we rely on (not dependencies, but listed for audit)

| OS | Libraries / frameworks | How |
| :- | :- | :- |
| Linux | `libc` (glibc), `libX11.so.6` (ADR-0010); later `libXi.so.6`. `libXcursor.so.1`, with `libXrender.so.1` and `libXfixes.so.3`, when installed | glibc linked; Cargobay loads libX11 (and later libXi) with `dlopen`, so a missing library gives a clear error. libX11 itself `dlopen`s libXcursor and the two it needs, when present, on the first `XCreateFontCursor`; Cargobay does not (`docs/03-platforms.md` → Input) |
| macOS | `libobjc`, `Foundation`, `AppKit`, `CoreFoundation`, `CoreGraphics`, `QuartzCore`, `CoreServices` (FSEvents) | `#[link(name = "...", kind = "framework")]` in `cargobay-sys` |
| Windows | `kernel32`, `user32`, `gdi32`, `shell32`, `ole32`, `imm32` (later) | Linked import libraries from the MSVC toolchain |

### Managed tools (ADR-0002)

Cargobay finds, installs, updates and drives these through their official
channels. Each has a descriptor in `toolchains/` (version, source, checksum,
license) and a row in the Toolchains panel. Details:
`docs/subsystems/toolchains.md`.

| Tool | Used for | Installed and updated through | Milestone |
| :- | :- | :- | :- |
| rustup, `cargo`, `rustc`, `rustfmt`, `clippy` | Rust builds, tests, lints | rustup (official installer, with consent) | M5 |
| rust-analyzer | Rust language server | `rustup component add rust-analyzer` | M5 |
| git | Version control | OS package manager or the official installer (user-run when it needs admin) | M5 |
| `curl` | HTTPS downloads for installers and the reference Claude agent | Ships with the OS (Linux distros, macOS, Windows 10+); otherwise the OS package manager | M5 |
| JDK (`java`, `javac`, `keytool`, `jarsigner`) | Android builds and signing | OS package manager, or an existing Android Studio JBR | M10 |
| Android SDK command-line tools (`sdkmanager`, `avdmanager`) | Installing the rest of the SDK | Official download, SHA-256 checked; licenses accepted by the user via `sdkmanager --licenses` | M10 |
| SDK build-tools (`aapt2`, `d8`, `zipalign`, `apksigner`), platform-tools (`adb`), platforms, NDK, emulator | Android build, sign, install, run | `sdkmanager` | M10 |
| `bundletool` | Building and testing `.aab` files | Official release jar, pinned version and SHA-256 | M10 |
| Gradle wrapper (`gradlew`) | Gradle-project builds | Provided by the user's project; runs only in trusted workspaces | M10 |
| Xcode, Command Line Tools (`xcodebuild`, `xcrun`, `codesign`, `security`, `simctl`) | iOS build, sign, run (macOS only) | Apple: the App Store or developer download; `xcode-select --install` for the CLT | M11 |
| `ssh`, `rsync` | Remote-Mac iOS builds | Ships with the OS, or the OS package manager | M11 |
| `rcodesign` | Optional Apple re-signing on non-macOS hosts | Official release, pinned version and SHA-256 | M11 (optional) |
| Debug adapters (`lldb-dap` or CodeLLDB) | Debugging | rustup/LLVM or the adapter's official release | M13 |
| Other LSP servers (per language pack) | Semantic features for other languages | Each server's official channel | M13 |
| Language agents | AI features | Installed by the user; Cargobay runs them per their manifest | M9 |

### Assets

| Asset | License | Source | Use |
| :- | :- | :- | :- |
| Saira 1.101: the static `Saira-Regular.ttf`, `Saira-Medium.ttf`, `Saira-SemiBold.ttf` and `Saira-Bold.ttf`, with the project's `OFL.txt` (`assets/fonts/saira/`, unchanged) | SIL OFL 1.1, Copyright 2020 The Saira Project Authors, with no Reserved Font Name. Checked on import (2026-11-17): `OFL.txt` is the OFL 1.1 text, and each file's `name` table gives the same copyright and license | github.com/Omnibus-Type/Saira, `Saira/fonts/ttf/` and `OFL.txt` at commit `c9d45ed` | UI chrome, matching jabbott.dev (ADR-0004); read by `font::ttf` (M2.8), and compiled into the binary by `font::bundled` (M2.5) |
| JetBrains Mono 2.304: `JetBrainsMono-Regular.ttf`, `JetBrainsMono-Italic.ttf` and `JetBrainsMono-SemiBold.ttf`, with the project's `OFL.txt` (`assets/fonts/jetbrains-mono/`, unchanged) | SIL OFL 1.1, Copyright 2020 The JetBrains Mono Project Authors, with no Reserved Font Name. Checked on import (2026-11-17), as for Saira | github.com/JetBrains/JetBrainsMono, `fonts/ttf/` and `OFL.txt` at tag `v2.304` | Code and terminal (ADR-0004); read by `font::ttf` (M2.8), and compiled into the binary by `font::bundled` (M2.5) |
| CommonMark spec examples | CC-BY-SA 4.0 (verify) | commonmark.org | Test-only fixtures, never in release binaries (M6.5) |
| toml-test v2.2.0's TOML 1.1 cases: the `files-toml-1.1.0` list and the 895 files it names (`crates/codec/tests/toml-test/`, unchanged) | MIT, Copyright (c) 2018 TOML authors; the notice is beside them, in `crates/codec/tests/toml-test/NOTICE.md` (ADR-0026) | github.com/toml-lang/toml-test, commit `ce08da1` | Test-only fixtures for `codec::toml` (M1.7), never in release binaries |
| RFC 8259 examples (`crates/codec/tests/json/rfc8259_image.json`, `rfc8259_locations.json`, ported from Nadir) | Revised BSD License, as IETF Code Components; the IETF Trust's legend is beside them, in `crates/codec/tests/json.rs` (ADR-0021) | IETF RFC 8259, section 13 | Test-only fixtures, never in release binaries |
| GitHub's "CodeQL Advanced" starter workflow, as committed in `ed8edf4` (`xtask/tests/data/codeql-template.yml.txt`) | MIT, Copyright (c) 2020 GitHub; the notice is beside it, in `xtask/tests/data/NOTICE.md` | actions/starter-workflows, `code-scanning/codeql.yml`, as filled in by GitHub | Test-only fixture for `cargo xtask workflows` (M0.8), never in release binaries |
| Unicode Character Database 18.0.0: `GraphemeBreakProperty.txt`, `emoji-data.txt`, `DerivedCoreProperties.txt`, `GraphemeBreakTest.txt` (unchanged, in `crates/text/ucd/18.0.0/` with `license.txt`; downloaded 2026-11-24, in place of 17.0.0's) | Unicode License v3 | unicode.org/Public/18.0.0 | Input to `cargo xtask ucd`, which generates `cargobay-text`'s segmentation tables; the tables ship, the files do not; the test file is test-only (ADR-0018) |
| Unicode Character Database 18.0.0: `DerivedGeneralCategory.txt` (from the release's `extracted/` folder), `Scripts.txt`, `ScriptExtensions.txt`, `CaseFolding.txt`, `PropertyValueAliases.txt` (unchanged, in `crates/regex/ucd/18.0.0/` with `license.txt`; downloaded 2026-12-14) | Unicode License v3 | unicode.org/Public/18.0.0 | Input to `cargo xtask ucd`, which generates `cargobay-regex`'s general category, script and case folding tables; the tables ship in the binary, and the files in `cargobay-regex`'s package on crates.io (ADR-0084) |

The SHA-256 of each font file and license as downloaded, which
`.gitattributes` keeps byte for byte (`assets/fonts/** -text`):

| File in `assets/fonts/` | SHA-256 |
| :- | :- |
| `saira/Saira-Regular.ttf` | `7b7ca56a5bd93823bbbc9c815fd1569cfd1d78627d319b11b6ca95d12af191ea` |
| `saira/Saira-Medium.ttf` | `ae6f6306d708cffea60df1cf98940ebef1036740d918dc6466d4735048c950d7` |
| `saira/Saira-SemiBold.ttf` | `5c759178c6d339f4e9bc7064f1139b4250730e184c2eb2613c2a00a27634aa6c` |
| `saira/Saira-Bold.ttf` | `8bfdfdf7dbe99cc98b921977d2f442f8d03d2da19e33fd3af312ee65c157c952` |
| `saira/OFL.txt` | `f2665d4718b452b3818a877191355ac884a6b9b419d35408fe7ee487e9e8f30f` |
| `jetbrains-mono/JetBrainsMono-Regular.ttf` | `a0bf60ef0f83c5ed4d7a75d45838548b1f6873372dfac88f71804491898d138f` |
| `jetbrains-mono/JetBrainsMono-Italic.ttf` | `9d0a1f7a708e6af183f1193b7e81d40da294f5c67682c085d8401c60aac8ded4` |
| `jetbrains-mono/JetBrainsMono-SemiBold.ttf` | `1b3bfa1ed5665a4ce3f9feb68d2d4e40e70bf8b4b7d9a3edd418f321b4e166a0` |
| `jetbrains-mono/OFL.txt` | `30f0c136e3c88e422d0791acd97238870f9054a9729bc34cf2ff0d4ed8cac4ad` |

`crates/font/fonts/` holds copies of these nine files, at the same paths
and with the same SHA-256s, which `cargobay-font` compiles in so that its
package on crates.io holds them; `cargo xtask crates` keeps each byte for
byte its original, and `.gitattributes` keeps them as the originals are
(ADR-0076). They are the same assets, not more of them.

## The exception test

Before proposing any crate, first try to **change the design so the need
disappears**:

- choose a simpler format or subset (static fonts instead of variable fonts)
- cut scope (no complex shaping in v1)
- move the work into a managed tool (HTTPS through `curl`, signing through
  `apksigner`/`jarsigner`/`codesign`, git through the `git` CLI)

If the need remains, a crate may be proposed only when at least one of these
is true:

1. **Disproportionate cost.** Building it is estimated above 4
   engineer-weeks, the capability is not central to the IDE, and no design
   change or managed tool avoids it.
2. **Specialist correctness with severe failure modes.** The domain demands
   expert knowledge, bugs are hard to detect by testing, and the
   consequences are severe. Examples: TLS, signing cryptography. Cargobay's
   current design avoids both (ADR-0007, ADR-0009, ADR-0016).
3. **Dev-only tooling with no reasonable equivalent.** It never ships in the
   Cargobay binary, and our own version would be far weaker. Example:
   coverage-guided fuzzing.

"It's popular" and "it would be faster to start" are not reasons.

## Exception process

1. Run `/evaluate-dependency <crate> <need>` and write the evaluation. It
   covers: the need and design changes considered; a build-it-ourselves
   estimate; whether a managed tool could do it; the crate's license,
   maintainers and release cadence; its transitive dependency count and
   `unsafe` use; its binary-size impact; and whether it ships.
2. The **user** approves or rejects it. Agents never approve dependencies.
3. If approved:
   - Add a row to the register with status `Approved` and an ADR reference.
   - Add the exact pin to `xtask/deps-allowlist.txt` (`name version ADR-NNNN`).
   - Use an exact version requirement (`= x.y.z`).
   - Wrap the crate behind one module or crate boundary of ours.
4. Review approved dependencies on every upgrade. Upgrades are their own
   change.

## Build-vs-buy register

**Status** is one of: **Build** (we write it), **Managed** (a managed tool
does it, ADR-0002), **First party** (a crate the owner publishes, ADR-0071),
**Proposed** (awaiting user decision), **Approved** (user said yes, ADR
recorded), **Rejected**.

The **fallback** column is a crate we would evaluate if the **switch
trigger** fires. It is not approved.

| # | Capability | Status | Our approach | Fallback (not approved) | Switch trigger |
| :- | :- | :- | :- | :- | :- |
| 1 | Win32 bindings | Build | Hand-written in `cargobay-sys::windows`, only what we call, with layout tests | `windows-sys` | More than about 1,500 declarations, or more than 2 layout bugs reach `main` in one milestone |
| 2 | Objective-C runtime glue | Build | Own `msg_send!` with exact fn-pointer casts (the pattern Nadir uses) | `objc2` | More than 2 ABI bugs in one milestone |
| 3 | X11 bindings | Build | Hand-written, `dlopen`-loaded symbol table (ADR-0010) | `x11-dl` | Same as #1 |
| 4 | Windowing and event loop | Build | `cargobay-platform`, one module per OS | `winit` | Not expected |
| 5 | 2D rasterization | Build | CPU rasterizer in `cargobay-gfx` (ADR-0011) | `tiny-skia` | Frame budget missed at 1440p after profiling |
| 6 | Font parsing and rasterization | Build | TrueType `glyf` outlines, grayscale coverage, glyph atlas in `cargobay-font` | `ttf-parser` + `fontdue` | Rendering defects on the bundled fonts not fixed in 2 weeks |
| 7 | Text shaping (complex scripts) | Build (deferred) | Kerning and simple ligature-free layout in v1 | `rustybuzz` | A user need for Arabic, Indic or other shaped scripts |
| 8 | Rope / text buffer | Build | B-tree rope in `cargobay-text` | `ropey` | Not expected |
| 9 | Regex | Build | Linear-time Pike VM in `cargobay-regex` | `regex` | Missing features block language packs for 3+ languages |
| 10 | Syntax highlighting | Build | Hand-written Rust and Markdown lexers; TOML language packs | `tree-sitter` | Not expected (also a C dependency) |
| 11 | Markdown | Build | CommonMark + GFM parser in `cargobay-markdown` | `pulldown-cmark` | Not expected |
| 12 | JSON / TOML / XML / plist / YAML / CSV | Build | `cargobay-codec`, with limits and fuzzing | `serde` family | Not expected |
| 13 | LSP / DAP types and JSON-RPC | Build | `cargobay-rpc` over `codec::json` | `lsp-types`, `lsp-server` | Not expected |
| 14 | git | Managed | `git` CLI with porcelain v2 output (ADR-0002) | `gix` | Not expected |
| 15 | Terminal emulation | Build | VT parser and grid in `cargobay-term` | `vte`, `alacritty_terminal` | Not expected |
| 16 | PTY | Build | `posix_openpt` and its family, the child started through `std::process::Command` (ADR-0074); ConPTY; in `cargobay-platform` | `portable-pty` | Not expected |
| 17 | File watching | Build | inotify, FSEvents, ReadDirectoryChangesW in `cargobay-platform` | `notify` | Not expected |
| 18 | DEFLATE / ZIP / PNG / QOI | Build; inflate and PNG decoding first party (M10.7) | `cargobay-codec`: QOI (M2.4), DEFLATE compression and ZIP written here; inflate and PNG decoding from `nadir-codec` (ADR-0074) | `miniz_oxide`, `zip`, `png` | Not expected |
| 19 | SHA-256 (download integrity) | Build | FIPS 180-4, test vectors, in `cargobay-core` (ADR-0016) | `sha2` | Not expected |
| 20 | HTTP and TLS | Managed | `curl` child process; the core binary has no sockets (ADR-0009) | `ureq` + `rustls` | Not expected |
| 21 | APK / AAB signing | Managed | `apksigner`, `jarsigner` (ADR-0007) | — | — |
| 22 | Apple code signing | Managed | `codesign` on macOS; optional `rcodesign` (ADR-0007, ADR-0008) | — | — |
| 23 | Vim emulation | Build | Modal keymap engine in `cargobay-editor` (ADR-0006) | — | — |
| 24 | Clipboard | Build | X11 selections, `NSPasteboard`, Win32 clipboard; OSC 52 in the TUI | `arboard` | Not expected |
| 25 | Accessibility bridges | Build (M14) | AT-SPI, NSAccessibility, UI Automation from the `ui` accessibility tree | `accesskit` | The M14 estimate exceeds 6 engineer-weeks |
| 26 | Async runtime | Not needed | `std` threads and channels (ADR-0012) | `tokio` | Not expected |
| 27 | Property testing | Build | `cargobay-core::testing` (`check`, `check_sized`) | `proptest` | Not expected |
| 28 | Benchmarking | Build | `cargobay-bench`: warm-up, N samples, median/p95, JSON baseline | `criterion` | Not expected |
| 29 | Fuzzing (stable, CI) | Build | Mutation fuzz smoke in `xtask` | — | — |
| 30 | Coverage-guided fuzzing (optional, nightly) | **Proposed** | `cargo fuzz` with `libfuzzer-sys` in an excluded `fuzz/` workspace, dev-only | — | User decision in M14 (criterion 3) |
| 31 | CLI parsing, logging, errors, time | Build | `cargobay-core::{cli, log, error, civil}` | `clap`, `tracing`, `thiserror`, `chrono` | Not expected |
| 32 | Scripting language and interpreter (plugins) | First party (M15.1) | Lunite, the owner's own language derived from Lua 5.5 and its interpreter in safe Rust, from crates.io at exact versions behind `cargobay-script`, without its JIT, with no way to reach the OS but the plugin API (ADR-0061, ADR-0073) | `mlua` (binds the C interpreter) | Not expected |

## Enforcement

- **`cargo xtask deps`** (M0.3) reads `cargo metadata --format-version 1`
  with our own JSON parser. It fails if any package has a non-null `source`
  that is not in `xtask/deps-allowlist.txt`, and on the other rules in
  `docs/04-quality.md` → "`xtask` checks".
- **Claude Code hook** `.claude/hooks/deps-guard.sh` runs `xtask deps`,
  then `xtask layers`, after edits to a `Cargo.toml`, a `Cargo.lock` or a
  cargo configuration file. If `xtask` cannot be built, it falls back to
  `sh scripts/check-deps.sh`, which resolves every workspace offline from
  its lockfile and fails closed if any package has a non-path source. The
  hook still exits 2 then, because the fallback is incomplete. While the
  root lockfile is out of date, it checks only what the root manifests
  declare, says how to update the lockfile offline, and exits 2
  (`docs/04-quality.md` → "Command line and rules").
- **`cargo xtask layers`** checks the workspace graph against the matrix in
  `docs/01-architecture.md`.
- **`cargo xtask tools`** (not yet implemented: roadmap M5.1; until then it
  exits 1) will check that every descriptor in `toolchains/` has a pinned
  version, an official HTTPS source, a SHA-256 where a download is
  involved, and a license entry.
- **`cargo xtask workflows`** checks that every GitHub Action is one its
  workflow may use, pinned by commit SHA, and that no workflow's token gets
  more than its row allows (ADR-0022; `docs/04-quality.md` →
  "`workflows`").
- **Rules for agents:** `.claude/rules/dependencies.md`, a copy of
  Doctrina's portable rule with Cargobay's values (ADR-0071), loads in
  every Claude Code session, and `.claude/rules/rust.md` when an agent
  opens Rust code or a Cargo manifest.
- **Claude Code permissions** ask before `cargo add`, `cargo remove`,
  `cargo update` and `cargo install`.
