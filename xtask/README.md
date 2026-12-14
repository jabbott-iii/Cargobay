# xtask

Project automation, run as `cargo xtask <command>`: the checks behind the
pull request gate, the themes' contrast among them, the golden frames, the
fuzz smoke, the demo page's build and the benchmark runner, and later
packaging. It never
ships, never uploads, publishes or signs, reads no secrets, and opens no
sockets.

It is part of [Cargobay](https://github.com/jabbott-iii/Cargobay)'s
development tooling, where CI and the Claude Code hook run it; it links only
`cargobay-core` and `cargobay-codec`, and the one program it starts is
`cargo`.

Layer 6, tools (dev-only). It may use `core` and `codec`, as its row of the
dependency matrix in [`docs/01-architecture.md`](../docs/01-architecture.md)
says.

## Status

Version 0.2, not published (`publish = false`): the API changes as the
roadmap needs.

Built, with the roadmap task that built it:

- `deps`, `layers`, `unsafe-audit` and `ci`; the Claude Code hook builds and
  runs it — M0.3.
- `unsafe-audit`'s rules for doc tests and macros: the crate root of every
  library but `cargobay-sys`'s and `cargobay-platform`'s forbids `unsafe`
  in its doc tests with `#![doc(test(attr(forbid(unsafe_code))))]`, written
  exactly so (ADR-0036); no proc-macro crate; no `unsafe` in any code block
  of the documentation outside those two crates, which it reads from doc
  comments, doc attributes and the files they include; no exported macro
  in them that takes its caller's tokens and holds `unsafe` in any form
  (ADR-0037); no exported macro elsewhere that lets a `tt` or `ident`
  fragment reach braces or an item it writes, no macro that defines a
  macro, and no `include_str` of a crate's own, with the documentation
  reader kept as a second layer (ADR-0038); and a lexer that skips a
  shebang line and reads white space and words as rustc does — M0.15.
- `ucd [--check]`, which generates `cargobay-text`'s grapheme tables — M1.1;
  and `cargobay-regex`'s property and case folding tables — M4.8
  (ADR-0084).
- `headers`, which checks the license header of the source files — M0.7;
  of HTML, CSS and JavaScript files too — M0.14.
- Paths shown with their control characters escaped, and symbolic links
  reported without being resolved, in every check — M0.10.
- `workflows`, which checks the actions, pins and token permissions of the
  CI workflows, ported from Nadir — M0.8; with `pages.yml`'s row — M0.14.
- `fuzz-smoke [--secs N] [--target T] [--seed S] [--replay]`, which runs
  `cargo test` of each fuzz target (its table is `TARGETS` in
  `src/fuzz.rs`) with mutated inputs, reads each one's result line and
  checks it shows the seed and seconds it was given, tells a death, an
  exit without a result and a cargo failure apart, prints the replay
  command for a death or a range of inputs, notes the size and hash of a
  `.last-input` an earlier replay left, and keeps the input a replay died
  or exited without a result on as `died-<hash>` when the replay wrote it
  (not after an interrupt, and not a second copy of a saved crash);
  ported in part from Nadir — M1.6.
- `crates`, which checks that every member inherits `edition`, `version`,
  `license` and lints from the workspace, that
  no target sets an edition of its own, that the workspace's edition is
  2024, and that each member's `README.md` starts with its package name
  and names only task IDs the roadmap has — M0.9; and that each README
  has ADR-0028's sections once each and in order, and each member keeps
  byte-identical copies of the root's `LICENSE` and `NOTICE` — M0.13; and
  that the 23 crates for crates.io can be published as they are: `xtask`,
  `cargobay-testkit` and `cargobay-bench` set `publish = false` and the
  rest have crates.io's metadata, `font`'s and `text`'s own licenses,
  dependencies on published members by the workspace's version, and
  byte-identical copies of the files they compile in (ADR-0076).
- `features`, which checks that every ticked task of the roadmap belongs to
  a feature in `docs/features.jsonc`, the list the demo page shows, and
  that each feature's `ticked` is what the roadmap ticks, reading the
  roadmap's tasks with `crates`' reader; ported from Nadir — M0.14.
- `site [--out DIR]`, which builds the demo site into `target/site`: it
  checks the features, reads the roadmap and draws every diagram of the
  five files of `diagrams/` its Architecture pages show, runs the gate
  in-process with `ci`'s steps and runner, keeping each step's verdict and
  time and the tests libtest counted, runs `cargobay-codec`'s example
  `formats` and `cargobay-text`'s `editing`, and writes nine pages, each
  its body from `site/pages/` inside `site/layout.html`, with
  `sitemap.xml`, `llms.txt` and the site's stylesheets, script and icon;
  the commit's facts come from the `CARGOBAY_SITE_*` variables, or HEAD's
  hash from `.git`. `src/site/diagram.rs` draws the flowcharts and the
  sequence, class and state diagrams as SVG, and `src/site/markdown.rs`
  turns the diagram files' prose into HTML. Ported
  from Nadir — M0.14 and ADR-0080; M0.14 is not finished: Pages has yet
  to be switched to GitHub Actions and the site published.
- `bench [args]`, which runs `cargo run --release --quiet -p
  cargobay-bench` with every argument after `bench` passed on unchanged,
  `--help` and `--root` included, and exits with its success; not a step
  of `ci` — M1.9.
- `golden [--bless <scene>...]`, a step of `ci` after `test`: it finds
  the drawing crates with `cargo metadata`, the members with a test target
  named `golden`, each with its row and tolerance in `SCENES` in
  `src/golden.rs` (`cargobay-gfx`, exactly; `cargobay-font`, within
  1, from M2.5; and `cargobay-gui`, exactly, from M3.5), and runs `cargo
  test --package
  <crate> --test golden` of each with
  `CARGOBAY_GOLDEN_DIR` naming where the scenes write their PAM files,
  compares each with `tests/golden/<scene>.qoi` within its crate's
  tolerance, writes `actual` and `diff` images of a failing scene to
  `target/golden/`, and with `--bless` writes the references of the
  scenes named, and only those; ported from Nadir — M2.4.
- `theme`, the last step of `ci`: for each `themes/*.toml`, it prints the
  contrast table of its `[contrast]` rows and columns, as the spec has it,
  and fails when a pair its `[[contrast.use]]` lists falls below WCAG AA
  (4.5:1, or 3:1 for large text), when a `solid` value is not its value
  over `bg`, within a level a channel, or when the file breaks the rules
  of those tables; it reads the files with `codec::toml`, not with
  `cargobay-ui`, which the matrix keeps from it (ADR-0047) — M3.2.

Not yet, with the roadmap task that adds it:

- `tools` — M5.1.
- `package` — M11.6, M12.4, M14.4.

Tasks and their state are in [`docs/roadmap.md`](../docs/roadmap.md).

## Usage

```bash
cargo xtask ci              # the gate: deps, fmt, clippy, test, golden, layers, crates, features, unsafe-audit, headers, workflows, ucd, theme
cargo xtask deps            # no package outside the repository unless approved
cargo xtask layers          # each crate uses only what the dependency matrix allows
cargo xtask crates          # the members' manifests and READMEs
cargo xtask features        # every ticked roadmap task belongs to a feature in docs/features.jsonc
cargo xtask unsafe-audit    # `unsafe` only in cargobay-sys and cargobay-platform, each use documented
cargo xtask headers         # every source file starts with the license header
cargo xtask workflows       # the CI workflows' actions, pins and token permissions
cargo xtask theme           # each theme's contrast table, and WCAG AA for the pairs it uses for text
cargo xtask golden [--bless <scene>...]    # draw the golden scenes and compare them with tests/golden/
cargo xtask ucd [--check]   # write the Unicode tables of text and regex, or with --check compare them
cargo xtask fuzz-smoke [--secs N] [--target T] [--seed S] [--replay]    # fuzz each target, 60 s by default
cargo xtask site [--out DIR]    # build the demo page into target/site, running the gate first
cargo xtask bench [FILTER] [--save --machine NAME]    # the benchmarks, in release (cargobay-bench)
cargo xtask --help          # the commands and their options
```

A command exits 0 when its checks pass, 1 when one fails or cannot run, and
2 when the command line is not understood; `bench` exits 0 when
`cargobay-bench` succeeded and 1 otherwise. `tools` (M5.1) and `package
<os>` (M11.6, M12.4, M14.4) are planned; until its task lands, each exits
1 with "not yet implemented".

## Documentation

- Design: [`docs/04-quality.md`](../docs/04-quality.md) ("`xtask` checks")
- Decisions in [`docs/decisions.md`](../docs/decisions.md): ADR-0017 (it
  runs `cargo` itself); ADR-0018 (the Unicode data) and ADR-0084 (the
  regex engine's Unicode data and license); ADR-0021 (license
  headers); ADR-0022 (the CI workflows' supply chain, and the table of
  what each workflow may use, `WORKFLOWS` in `src/workflows.rs`); ADR-0023
  (the members' manifests and READMEs, which `crates` checks) and ADR-0028
  (the READMEs' shape and the `LICENSE` and `NOTICE` copies); ADR-0027
  (the fuzz targets live in the parser crates, and `fuzz-smoke`'s only
  child is `cargo test`); ADR-0030 (the demo page that `site` builds and
  `.github/workflows/pages.yml` publishes, and the features file that
  `features` checks) and ADR-0080 (the site of nine pages it became, with
  every diagram drawn by `xtask`); ADR-0035 (`bench`'s child, `cargo run --release
  --quiet -p cargobay-bench`); ADR-0036 (doc tests forbid `unsafe_code`,
  which `unsafe-audit` checks in each library's crate root); ADR-0037 (no
  proc-macro crates, and `unsafe-audit` reads the doc-test code of every
  crate but `sys` and `platform` for `unsafe`); ADR-0038 (the macro shape
  that hides `unsafe` from the lint is banned at its source, no macro
  defines a macro, and the doc reader is a second layer); ADR-0044 (the
  golden scenes are tests that write PAM, and `golden` runs them with
  `cargo test`, compares them with the QOI references, and is a step of
  `ci`); ADR-0047 (the theme file's `[contrast]`, which `theme` checks).
- API reference: `cargo doc -p xtask --open`

## Rules

- `unsafe` is denied by the workspace lint, and `cargo xtask unsafe-audit`
  checks.
- Path-scoped rules in `.claude/rules/`:
  [`dependencies.md`](../.claude/rules/dependencies.md) for its
  `Cargo.toml`.
- A check that reads a document reads it as the source of truth: `layers`
  parses the dependency matrix in `docs/01-architecture.md`, `crates`
  takes the task IDs a README may name from `docs/roadmap.md`, and
  `features` takes the tasks and their ticks from it, with the same reader.
- `site` starts no program but `cargo`: the workflow reads the commit's
  date and subject with `git` and passes them in, and a local build reads
  HEAD's hash from `.git` itself, following no link. What it fills into
  the pages is escaped, and the gate's tab shows the summary's verdicts,
  times and counts, never a line that cargo or a test printed. It writes
  only the pages' `index.html` files, in the folders it makes for them,
  `sitemap.xml`, `llms.txt`, `cargobay.css`, `cargobay.js`,
  `diagrams.css`, `favicon.svg` and the mark `.cargobay-site`, into a
  directory that is new, empty or marked, and never follows a link
  there.
- It links only `core` and `codec`: the parsers that `fuzz-smoke` fuzzes
  run in their own crates' test processes, never in `xtask`. A new target
  adds its row to `TARGETS` in `src/fuzz.rs`, which must agree with
  `fuzz/corpus/` and `fuzz/crashes/`; none of `fuzz/`, `fuzz/corpus/` and
  `fuzz/crashes/` may be a link.
- The golden scenes also draw in their crates' test processes. `golden`
  writes only into `target/golden/`, which it empties first when a crate
  draws scenes, and, with
  `--bless`, the references of the scenes named in `tests/golden/`; it
  follows no link on the way to either. A crate whose scenes join adds
  its row to `SCENES` in `src/golden.rs`, with its tolerance.

## Checks

```bash
cargo test -p xtask
cargo xtask ci
cargo xtask golden
cargo xtask fuzz-smoke --secs 60
cargo xtask site
```

`cargo xtask ci` runs the whole gate. It does not run `fuzz-smoke`, which
CI runs in a step of its own on Linux, nor `site`, which runs the gate
itself and which `pages.yml` runs after CI passes on `main`.

## License

Apache License 2.0: see [LICENSE](LICENSE) and [NOTICE](NOTICE). GitHub's
"CodeQL Advanced" starter workflow in `tests/data/codeql-template.yml.txt`,
which the `workflows` tests read, is under the MIT License, with its notice
in [`tests/data/NOTICE.md`](tests/data/NOTICE.md).
