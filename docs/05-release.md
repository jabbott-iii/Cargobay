# 05 — Release

How Cargobay itself is built, packaged, signed and shipped. Building and
signing users' Android and iOS apps is a feature, covered in
`docs/subsystems/mobile.md`.

## Cargo profiles

```toml
[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
panic = "unwind"      # the panic hook writes a crash report and restores the terminal
debug = "line-tables-only"
strip = "debuginfo"   # full symbols archived separately per build

[profile.xtask]
inherits = "release"
debug = false

[profile.dev.package.cargobay-gfx]
opt-level = 3

[profile.dev.package.cargobay-font]
opt-level = 3
```

The dev profile optimizes the two drawing crates and keeps its debug
assertions, overflow checks and debug info, so that `cargo cb`, a dev
build, reaches its first frame within the 300 ms budget; unoptimized,
the backdrop alone takes about 4 s (ADR-0045).

## Versioning

- SemVer. `0.x` until M14. The version lives in `[workspace.package]`.
- Settings, language packs, themes, tool descriptors and CAP each carry
  their own format version. A breaking change bumps it and ships a
  migration or a clear "not supported" error.

## Packaging (`cargo xtask package <os>`)

`xtask package` never signs with real credentials; signing happens only in
CI release jobs.

Every package carries `LICENSE` and `NOTICE` (ADR-0021) beside the binary.

### Linux

- `cargobay-<version>-x86_64-linux.tar.gz`: the binary, `cargobay.desktop`,
  icons (PNG sizes 16–512), `LICENSE`, `NOTICE`, `LICENSES.txt` (fonts:
  SIL OFL 1.1; Unicode data: Unicode License v3, ADR-0018).
- AppImage is backlog.

### macOS

- `Cargobay.app` with `Info.plist`, `.icns` (built with `iconutil`), a
  universal binary (`lipo`), fonts in `Contents/Resources`.
- CI signs with a Developer ID Application certificate (`codesign
  --options runtime --timestamp`), notarizes with `notarytool`, staples, and
  builds a `.dmg` (`hdiutil`).

### Windows

- `cargobay-<version>-x86_64-windows.zip` with the binary, resources
  compiled with `rc.exe` (icon, version info, DPI manifest) and licenses.
- CI signs with `signtool` when a certificate is configured. An installer is
  backlog.

## Crate releases (`.github/workflows/release.yml`, ADR-0076)

A pushed tag `v<version>` publishes the workspace's crates on crates.io
at that version. That is all the workflow does today: the packages for
each OS join it with M14.4 ("Release pipeline" below).

### What a release publishes

23 crates at `<version>`: `cargobay`, the binary, and `cargobay-core`,
`-sys`, `-platform`, `-codec`, `-text`, `-regex`, `-gfx`, `-font`,
`-markdown`, `-rpc`, `-toolchain`, `-syntax`, `-term`, `-workspace`,
`-ui`, `-lang`, `-vcs`, `-agent`, `-mobile`, `-editor`, `-gui` and `-tui`.
Most hold little yet: each crate's README says what is built. `xtask`,
`cargobay-testkit` and `cargobay-bench` have `publish = false`.

Each package holds its crate's folder: its code, README, and copies of
`LICENSE` and `NOTICE` (ADR-0028). Three hold copies of files that live
elsewhere in the repository, because cargo packages nothing from outside
a crate's folder, and `cargo xtask crates` keeps each copy byte for byte
its original:

| Crate | Copy | Original |
| :- | :- | :- |
| `cargobay-font` | `fonts/saira/`, `fonts/jetbrains-mono/` | The seven fonts and their `OFL.txt` in `assets/fonts/` |
| `cargobay-ui` | `themes/cargobay-dark.toml` | `themes/cargobay-dark.toml` |
| `cargobay-editor` | `keymaps/default.toml` | `keymaps/default.toml` |

Every crate is `Apache-2.0` but three: `cargobay-font` is
`Apache-2.0 AND OFL-1.1`, for its fonts, and `cargobay-text` and
`cargobay-regex` are `Apache-2.0 AND Unicode-3.0`, for the Unicode data
and the tables generated from it (ADR-0084). `cargobay-codec` leaves the test data that is not the
project's out of its package (toml-test's cases and two RFC 8259
examples), so its tests run only from the repository.

A version with a `-`, such as `0.2.0-rc.1`, is a pre-release, which cargo
picks only when a requirement names one.

### Making a release

1. Raise `[workspace.package]`'s `version`, and each `version` in
   `[workspace.dependencies]`, in the root `Cargo.toml`; run
   `cargo xtask ci`.
2. Merge it to `main`, and wait for CI to pass on that commit.
3. Check out that commit, then tag it and push the tag:

   ```bash
   make release VERSION=v0.1.0
   ```

   The root `Makefile` first checks what the gate will, as the tag
   ruleset keeps a pushed tag from being moved or deleted: that `VERSION`
   is `v` and HEAD's version, and that HEAD is on the remote's `main`. It
   also refuses a tag the remote has, or one that tags another commit
   here. `DRY_RUN=1` runs only the checks and prints the tag and the
   push; `REMOTE=` names a remote other than `origin`. It needs bash, and
   takes `VERSION` and `REMOTE` from its command line only, never from
   the environment; each reaches the script as a quoted variable, checked
   before any command runs. Without `make`, it is:

   ```bash
   git tag -a v0.1.0 -m "Cargobay 0.1.0"
   git push origin v0.1.0
   ```

Only the owner tags and pushes: an agent never runs `make release`
(`AGENTS.md` rule 11). One release runs at a time. GitHub keeps only the
newest run that waits for it, so push the next tag once the release
before it has finished.

### The workflow

1. **`gate`** stops the run unless:
   - the tag is `v` plus `[workspace.package]`'s version;
   - its commit is on `main` (`refs/remotes/origin/main`, by its full
     name, as a tag can be called `origin/main`);
   - and CI has a successful push run of that commit on `main`.

   Push the commit, wait for CI, then push the tag. A tag pushed too soon
   fails here: re-run the workflow once CI passes.
2. **`verify`**, with no secret: `cargo package --workspace --locked
   --offline` packages every member and builds each from its package, as
   `cargo publish` would before it uploads. The repository's code runs
   here, and only here, so it never runs where the token is. A crate that
   will not build from its package, or a stale `Cargo.lock`, stops the
   release with nothing published.
3. **`crates`**, in the `crates-io` environment: `cargo publish
   --workspace --locked --no-verify`, which packages the crates again and
   uploads them in the order of their dependencies, building nothing.
   The step takes `CARGO_REGISTRY_TOKEN` out of its environment before
   anything runs and gives it to that command alone, which runs the
   toolchain `rust-toolchain.toml` pins, named outright
   (`RUSTUP_TOOLCHAIN`), so that a `path` toolchain in that file could not
   run another `cargo` with the token. A crate whose version
   crates.io has already is left out, so a failed attempt can run again,
   but only when crates.io names `jabbott-iii` as its one owner: a Cargobay
   name that someone else published stops the job, since leaving it out
   would make the owner's crates depend on theirs. crates.io takes 5 new
   crates at once, then one each 10 minutes: an attempt it stops with
   `status 429` waits 10 minutes, one that times out waiting for the index
   waits 1 minute, and either tries again, up to 30 times within the
   job's 360 minutes. The first release, of 23 new crates, takes about
   three hours; later ones publish new versions, which crates.io takes 30
   at once, then one a minute.

Every job pauses workflow commands in every step that reads the
checkout, as `ci.yml`'s do, and no job's token can write. The crates job
takes the version from the tag, which the gate matched to `Cargo.toml`,
rather than passing a value read from the checkout between jobs.
`cargo publish` is the one cargo command in CI that uses the network
(ADR-0076).

Re-run the failed jobs once their cause is fixed. A crate version that
crates.io has is not taken back: it can be yanked, and a broken release is
mended by the next version.

### Setting it up, once

A maintainer does this in the repository's and crates.io's settings. The
repository holds no secret, and the workflow names only this one:

| Secret | Environment | What it is |
| :- | :- | :- |
| `CARGO_REGISTRY_TOKEN` | `crates-io` | A crates.io API token with the scopes `publish-new` and `publish-update` |

1. **The environment** (Settings → Environments), before the first tag:
   make `crates-io`, since GitHub makes a missing environment, with no
   rules, the first time a workflow names it. Under "Deployment branches
   and tags", allow only tags that match `v*`, and add the maintainer as
   a required reviewer, so that nothing is published until they approve
   the run. Keep no repository or organization secret named
   `CARGO_REGISTRY_TOKEN`: an environment without the secret falls back
   to one of the same name.
2. **Who may tag** (Settings → Rules → Rulesets): a tag ruleset for `v*`
   that lets only the maintainers create tags, and blocks updating and
   deleting them. The gate checks a tag's version, `main` and CI, but it
   is a step of the tagged commit's own workflow: anyone who can push a
   `v*` tag can reach the environment's secret.
3. **The crates.io token:** crates.io → Account Settings → API Tokens,
   with `publish-new` and `publish-update`, and the crates limited to
   `cargobay` and `cargobay-*`. Store it as `CARGO_REGISTRY_TOKEN` in
   `crates-io`. Once all 23 crates exist on crates.io, crates.io's
   trusted publishing can replace it; until then the token needs
   `publish-new`, as trusted publishing cannot make a crate.

## Release pipeline (CI, on tag `v*`, M14.4)

Planned: these steps join `release.yml` with M14.4. Until then the
workflow publishes the crates above.

1. Run `cargo xtask ci` on all three OSes.
2. Package per OS.
3. Sign and notarize in protected environments. Secrets exist only in CI
   secret storage; the docs list their **names** only.
4. Smoke-test each package: `cargobay --smoke-test` opens a fixture
   workspace offscreen, edits, saves and exits 0.
5. Attach artifacts and SHA-256 sums to a draft GitHub release for a human
   to publish.

## Crash reporting

- The panic hook writes `crashes/<timestamp>.txt` in the user data directory
  (version, OS, backtrace, last 200 log lines with secrets redacted),
  restores the terminal in TUI mode, and tries to save unsaved buffers to
  `recovery/`.
- No crash upload in v1 (backlog, with a privacy review).

## Updates

- No auto-update in v1. Cargobay can tell the user a newer release exists
  only if they turn on the check, which runs through `curl` against the
  GitHub releases API.

## Release checklist (manual items)

- [ ] Every budget in `docs/00-overview.md` is met on the reference machine,
      or the exception has an ADR.
- [ ] Fuzz smoke clean for 30 minutes per target.
- [ ] A clean user account on each OS installs and runs Cargobay, and the
      Toolchains panel installs rust-analyzer and detects git.
- [ ] An Android app builds, signs and installs from the packaged build;
      an iOS app on macOS.
- [ ] `LICENSE` and `NOTICE` (ADR-0021), the font license files and the
      Unicode license (ADR-0018) are included and unchanged.
- [ ] `git diff` of the release reviewed for secret material.
