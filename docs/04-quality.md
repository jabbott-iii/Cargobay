# 04 — Quality

## Test layers

| Layer | Where | What it proves |
| :- | :- | :- |
| Unit | `#[cfg(test)] mod tests` beside the code | Functions and types behave as documented |
| Property | Unit tests using `cargobay_core::testing` | Invariants hold for generated inputs (rope vs `String` model, position round-trips, undo/redo) |
| Integration | `crates/<name>/tests/` | A crate's public API works end to end |
| Golden frames | `tests/golden/*.qoi`, compared by `cargo xtask golden` | `gfx`, `font`, `ui`, and `editor` render what they rendered when blessed |
| TUI snapshots | `tests/golden/tui/*.txt` | The TUI's cell grid (text + style codes) for a scripted session |
| Protocol transcripts | `crates/testkit/transcripts/` | LSP, DAP and CAP clients send and accept exactly the recorded messages |
| Fake tools | `crates/testkit/fake-tools/` | `toolchain`, `vcs` and `mobile` handle real output formats and exit codes without the real tools |
| Real-tool | Gated by `CARGOBAY_IT_RA`, `CARGOBAY_IT_GIT`, `CARGOBAY_IT_ANDROID`, `CARGOBAY_IT_IOS` | Integration with the actual installed tool |
| Window | `#[cfg(test)]` tests in `platform`'s library, and `gui`'s `tests/window.rs` (M2.6), gated by `CARGOBAY_IT_X11`, run under `xvfb-run`, by hand and in Linux CI's gate (ADR-0039, ADR-0041) | A real X server shows the window, presents its pixels and delivers its events, and the GUI presents its first frame |
| Fuzz smoke | Each parser crate's `tests/fuzz.rs`; mutated by `cargo xtask fuzz-smoke` | No parser panics, hangs or over-allocates on its seeds, its saved crashes or mutated input |
| Responsiveness | `bench` latency suite | Keystroke-to-frame stays within budget with slow fakes attached |
| Vim conformance | `crates/editor/tests/vim/` | Each supported command in `docs/subsystems/vim-mode.md` behaves as in Vim on a fixture |

A gated test that can't run prints `SKIPPED: <reason>` and is never counted
as a pass.

## Own harnesses

### Property testing — `cargobay_core::testing`

- `check(name, cases, |rng| ...)` runs generated cases from a seeded
  `Pcg32`; `check_sized` adds size-directed shrinking.
- A failure prints the seed and the minimal case:
  `CARGOBAY_SEED=0x… cargo test -p cargobay-text rope_matches_model`.
- Port the harness design from Nadir's `nadir-core::testing` rather than
  inventing a new one.

### Cost tests — `cargobay_core::testing::cost`

A test that checks how a cost grows with its input, such as "parsing takes
linear time" or "a cut reads only what it keeps", compares two times taken
in the same run, never one time against a fixed limit (ADR-0081). A fixed
limit fails whenever the machine is busy enough, and cannot tell that from
a slower algorithm.

- `check_ratio(name, limit, small, large)` times the same work on a small
  and a large input, in turn, five times, and checks that the large
  input's shortest time is under `limit` times the small one's. Load
  slows both alike, and only ever adds time.
- Choose the limit between the ratio the algorithm gives and the one the
  slower algorithm would, with room for noise on both sides. Linear work
  on ten times the input takes about 10 times as long, and quadratic work
  about 100: the TOML parser's tests allow 30. Work that reads only a
  bounded part of its input stays near 1 however large the input: the
  ui's cuts allow 10 against about 500 for a full scan.
- Give the small input at least a millisecond or so of work.
- A ratio does not catch work that gets slower by the same factor at
  every size; the benchmarks (`cargo xtask bench`) measure that.

### Golden frames

The design is ADR-0044's; `xtask/src/golden.rs`'s module documentation is
authoritative, and this summarizes it.

- **Scenes are tests.** Each crate that draws has a dev-only integration
  test, `tests/golden.rs`, with one test per scene, named after it (1 to
  64 of `a-z`, `0-9` and `_`, unique across crates), at a fixed size and
  scale, at most 4,096 px a side. `gfx`'s 14 scenes (M2.4) draw into a
  `gfx::Framebuffer`, over an opaque background, and cover every
  primitive, clipping, a layer, images, glyph masks and the backdrop at
  scale 1 and 2. `font`'s 8 scenes (M2.5) lay text out and take its
  glyphs from the atlas, and, since its matrix row allows only `core`,
  blend the coverage over an opaque background themselves: both faces at
  11 to 24 px, the uppercase letter-spaced labels with Saira's weights,
  and fallback, truncation, wrapping and tabs, at scale 1 and 2. `ui`'s
  23 scenes, named `ui_*`, are drawn by `gui` (M3.5, ADR-0048), whose row
  allows `gfx`, `font` and `ui`: `ui` trees, laid out and painted by
  `gui`'s painter over the theme's `bg`, one for each draw command,
  clips and layers included, at scale 1 and 2, and a mix of them at 1.5;
  and 16 more of `ui`'s controls (M3.6, ADR-0049), in a module of the
  same target (`crates/gui/tests/controls/mod.rs`): each a grid of a row
  for each variant and a column for each state (rest, hover, focus,
  pressed, disabled), every cell a tree of its own put in its state by
  real events, at scale 1 and 2; 14 of its collections, tab strip,
  splitter, card, and code block (M3.7, ADR-0052,
  `crates/gui/tests/components/mod.rs`); and 8 of its overlays: the
  modal dialog, tooltip, toast, and command palette (M3.3,
  `crates/gui/tests/overlays/mod.rs`), each a grid of a row for each
  variant and a column for each state it has, at scale 1 and 2. The
  `cargobay` binary's 9 scenes are `editor`'s, painted by `gui`'s
  painter in the binary's `tests/golden.rs`, since its row of the matrix
  allows both: 4 of the shell over jabbott.dev's backdrop, at 1280 × 800
  and 1920 × 1080, with the command palette open, and at scale 2 (M3.4,
  ADR-0060); and 5 of the editor view alone, which is opaque and paints
  the same pixels over any base (M4.1, ADR-0063). The view's scenes show
  a Rust-like text written in the test, with tab-indented lines, hidden
  characters' markers, a selection over two lines and a second caret, at
  800 × 480 with soft wrap off and on and at 400 × 240 at scale 2; 10,000
  lines scrolled to their end and sideways; and a line past 10,000 bytes
  scrolled to the marker where it is cut.
- **`CARGOBAY_GOLDEN_DIR`.** When it names a directory, each scene writes
  what it drew there as `<scene>.pam` (Netpbm PAM, RGBA, rows from the
  top): the framebuffer's premultiplied bytes, unchanged. Unset, the
  scenes draw and write nothing; `xtask` removes it from every cargo child
  but `golden`'s, so the gate's `cargo test` never writes them.
- **`cargo xtask golden`** finds the drawing crates with `cargo
  metadata`: the workspace's members with a test target named `golden`,
  each of which needs a row in `SCENES` (`xtask/src/golden.rs`), which
  gives its tolerance; a member with the test and no row, or a row whose
  member has no such test, fails, and a row that is not a member draws
  nothing (as in `xtask`'s fixtures). It empties `target/golden/`, runs
  `cargo test --package <crate> --test golden` for each drawing crate with
  the variable naming `target/golden/rendered/<crate>/`, and compares each
  scene with `tests/golden/<scene>.qoi`, decoded with `codec::qoi`. A
  scene passes when no channel of any pixel differs by more than its
  crate's tolerance (its line then gives the largest difference, if any): 0 for `gfx` (exact); 1 for `font`'s
  coverage; 0 for `gui`, whose pixels are `gfx`'s blending of `font`'s
  coverage. A scene with no reference, a reference of another size or
  that does not decode, a reference no scene drew, anything else in
  `tests/golden/`, a scene name two crates draw, a scene file that is not
  a PAM it reads, a failed scene command, and drawing crates that drew
  nothing with no references to compare each fail; a workspace with no
  drawing crate and no references passes. A failing scene gets `target/golden/<scene>.actual.qoi`
  and, when the sizes match, `<scene>.diff.qoi`: magenta where a pixel
  differs, the reference in dim gray elsewhere. It reads one reference at
  a time.
- **Writes.** `golden` refuses a symbolic link on the way to
  `target/golden/` or `tests/golden/`, and checks again before it writes;
  it creates each image as a new file, which the OS refuses at a link,
  and writes a reference to `.<scene>.qoi.tmp` beside it, then renames it
  over the old one, which replaces a link or a hard link instead of
  writing through it. A workspace with no drawing crate leaves
  `target/golden/` as it is.
- **A step of `ci`**, right after `test`, so every CI runner, Linux, macOS
  and Windows, compares the shared references: `gfx` gives the same bytes
  on every OS (`docs/subsystems/rendering.md`).
- **`--bless <scene>...`** writes the references of the scenes named, and
  only those, from what they drew in the same run, after the user has
  looked at their images, unless a reference is already exactly the scene
  (one within a tolerance above 0 is rewritten); it writes nothing when a scene command failed,
  a file could not be read, or a name is no scene's, and the first
  reference it cannot write stops the rest, with a violation naming those
  written before it. Removing a reference is done by hand.
- A translucent pixel is stored premultiplied, so a viewer shows it darker
  than it is; `gfx_image` keeps some on purpose.
- Theme changes (`themes/cargobay-dark.toml`) must re-bless with review.

### Fakes

- **Fake LSP server** (`testkit`): replays a transcript, can delay, drop,
  reorder or corrupt messages, and crash on cue.
- **Mock agent** (`agents/cb-agent-mock`): deterministic CAP responses,
  latency injection, malformed output modes.
- **Fake tools**: tiny Rust binaries in `testkit` named like the real tools
  (`git`, `rustup`, `sdkmanager`, `apksigner`, `xcodebuild`...) that print
  recorded output and exit codes, selected by putting their directory first
  on the `PATH` the test hands to `toolchain`.

### Fuzz smoke (stable Rust, no dependencies)

The design is ADR-0027's; the engine's rustdoc
(`cargobay_core::testing::fuzz`) is authoritative, and this summarizes it.

- **Targets** are tests. Each crate with a parser has a dev-only
  integration test, `tests/fuzz.rs`, with one `#[test]` per target, named
  after it. It builds a `Target` (its name, a function that takes any
  bytes, seed directories, a dictionary of tokens, its memory caps) and
  runs it. Rejecting an input is fine; a panic, a hang or too much memory
  is a finding. A target may also check what its module promises beyond
  "no panic", and panic on a mismatch.
- **Registered** in three places: the test; its seeds in
  `fuzz/corpus/<target>/`; and its row in `fuzz-smoke`'s table (`TARGETS`
  in `xtask/src/fuzz.rs`: the target and its package).
  `.claude/rules/parsers.md` requires one for every parser. `fuzz-smoke`
  fails, running nothing, when `fuzz/`, `fuzz/corpus/` or `fuzz/crashes/`
  is a symbolic link or not a directory, when a directory in
  `fuzz/corpus/` or `fuzz/crashes/` has no row, or when a row's
  `fuzz/corpus/<target>/` is missing or holds no regular file that is not
  hidden. `fuzz/NOTICE.md` says where a saved input may come from.
- **Targets now** (M1.6, `qoi` from M2.4, `ttf` from M2.8, `theme`
  from M3.2, `keymap` from M4.6, `ignore` and `settings` from M4.7,
  `session` from M4.11, and `regex` from M4.8). The
  parsers run with small `Limits` (4 KiB of input, depth 32, strings of
  1 KiB, numbers of 64 bytes, 256 entries, images of 64 px a side and
  4 KiB of pixels; for `ttf`, 4 KiB of file, 256 points a glyph, 4 levels
  and 64 components of composites, 8 kerning subtables, bitmaps of 64 px
  a side, and 4,096 steps of work to rasterize a glyph; for `theme`, 16 KiB
  of input, depth 8, strings of 128 bytes, numbers of 32 and 64
  entries; for `keymap`, the same TOML limits but 128 entries, and 64
  bindings and 8 modes a layer and 8 steps a binding; for `ignore`,
  16 KiB, 64 patterns and 256 bytes a pattern; `settings` reads with the
  settings' own limits, 1 MiB and `codec`'s defaults, which the inputs
  never reach; `session` reads with the session file's own, 1 MiB, depth
  64, strings of 4,096 bytes, numbers of 64 bytes and 1,024 entries, and
  its structural limits, splits 8 deep, 16 panes a split, 64 groups,
  1,024 editors and 1,024 cursors an editor; `regex` compiles with
  patterns of 4 KiB, depth 32, counts up to 64 and 1,700 instructions
  without groups, and searches at most 128 bytes of text), and
  their corpora hold `edge-*` seeds that sit exactly at each limit, so
  that one mutation crosses it; the decoder of `text::encoding` takes no
  `Limits`. Each has a 16 MiB written-memory cap.

  | Target | Crate | Runs | Also checks | Seeds read in place |
  | :- | :- | :- | :- | :- |
  | `json` | `codec` | `json::parse_bytes`, both dialects; and for input that is not UTF-8, `json::parse` of its lossy decoding | an error's offset is in the input, at a character boundary, with its line and column, and an `InvalidUtf8` one where the UTF-8 stops; strict JSON reads the same as JSONC, and JSONC accepts more only for a comment or a trailing comma; the compact and pretty output read back equal | `crates/codec/tests/json/` (the RFC 8259 examples and the other hand-made vectors) |
  | `toml` | `codec` | `toml::parse_bytes`; for input that parses, `toml::Document::parse_bytes` and four edits, each on a copy; and for input that is not UTF-8, `toml::parse` of its lossy decoding | the same error checks; every span is a non-empty range of characters of the input, and holds what its kind says (quotes, a bare key's name, a boolean's word, `[`, `[[` or `{`); the document holds the input and the parser's tree; the edits (the leaf that starts last becomes a string that needs escapes; `fz = 7`, and a new table with a key in it, go into a table of any kind that an FNV-1a hash of the input picks, so that a replay picks it again; a new table with a key in it goes into the root) each change exactly the bytes they should and read back holding the value, or are refused for a limit (or, for a `fz` that is a table, as not replaceable) and change nothing; a refusal as unverified is a finding | `crates/codec/tests/toml-test/`, valid and invalid (ADR-0026) |
  | `qoi` | `codec` | `qoi::decode` | an error's offset is in the input and names the byte it describes (the magic, a zero or too-large side, more pixels than `max_decoded_bytes`, the channels or color-space byte, a run past the last pixel, a wrong end marker, bytes after it); an image that decodes has the input's header, within the limits, as many pixels as it says, and ends with the end marker; `qoi::encode` refuses an RGB image at its first pixel whose alpha is not 255, and otherwise writes what decodes to the same image and encodes again to the same bytes | — |
  | `encoding` | `text` | `encoding::Decoder`, fed in pieces that the input decides, and `decode` | the pieces decode as the whole does; the text and the detected format are what `std` decodes; the runs of replaced bytes keep their promises; `original_bytes()` is the input; a text decoded without a replacement encodes back to it | — |
  | `ttf` | `font` | `ttf::Font::parse`; for a font that parses, its first 64 glyphs and its last: their metrics and outlines, and `outline::rasterize` of each at 12 px and at 40 px shifted 0.75 px; `glyph_index`, `kerning`, the names and `OS/2` | a parse error's offset is in the input, where its kind says (inside the table its record gives, or at the directory record), and a limit's error names that limit; a glyph's error names a glyph that exists, at an offset in the input; an outline has at most the limit's points and its contours end at its point count; a bitmap is within the limit, `width × height` bytes whose four edges are the scaled control box rounded outwards, the same twice, or is refused for its size or its work alone; characters map only to glyphs that exist and are not `.notdef`; kerning is 0 past the glyph count | — |
  | `theme` | `ui` | `theme::Theme::parse` of the input, or of its lossy decoding when it is not UTF-8 | a theme that reads keeps the format's rules (`bg` opaque; a `solid` opaque and only for a translucent value; every token's solid color opaque; `cut` from 0 to 64; the name and fonts one line of plain text, not blank, of at most 64 bytes) and reads again the same; a refusal names a key, on a line of the input, in a message with nothing unescaped that `xtask` escapes; nothing but those and `codec`'s errors is returned | `themes/` (ADR-0047) |
  | `keymap` | `editor` | `keymap::Keymap::read` of the input, or of its lossy decoding, as a keymap file; its `keymap` table, if it has one, parsed with `codec`'s default limits as the binary parses `settings.toml`, as the user's layer over the default keymap, and that table split in two, as the user's layer and a trusted folder's layer over it (M4.3); `keymap::Sequence::parse` of each of its first 64 lines; and a `keymap::Engine` over each keymap read, given up to 256 presses that the input's bytes choose, three bytes each: any key with any modifiers, or a whole binding's steps or one step of the keymap's own, so that chords finish and modes change | a keymap that reads starts in one of its modes, whose names are mode names, each once; each mode's bindings are sorted, none starting another's, of 1 to 8 steps, naming a registered command or an engine command of a mode it has, their keys reading back as shown, within the limits for two layers; every problem is of its kind, reported in the layer it counts against, naming only layers that were read, an override's binding in a layer above the one it replaces, and each layer gives at most `max_modes + 1` about its modes and `2 × max_bindings + 1` about its bindings, however many entries its tables have; reading again gives the same keymap; the engine's stack holds 1 to 32 modes of the keymap and fewer than 8 steps pending, and it resolves only to registered commands with the key's repeat flag; keys that read show in a form that reads back the same, twice, and keys that do not give an offset at a character boundary; no message shows unescaped what `xtask` escapes; nothing but those and `codec`'s errors is returned | `keymaps/` (ADR-0064) |
  | `ignore` | `workspace` | `folder::IgnoreFile::parse` of the input; for a file that parses, `folder::Ignore::is_ignored` of each of the input's first 32 lines as a path, as a file and as a folder, with the file as the root's `.gitignore` and as a `.cargobayignore`; and the input's first line as a pattern against its other lines, with a port of Git's `wildmatch` | a file that parses has at most the limit's patterns, and a refusal is one of the three limits', naming a line the input has; `is_ignored` is exactly "a name is `.git`, or a folder above the path or the path itself is matched to be ignored", the same twice and the same for both kinds of file; the matcher agrees with `wildmatch` wherever the pattern and the path are small enough for backtracking (40 and 64 bytes, at most 6 `*`); no message shows unescaped what `xtask` escapes | — |
  | `settings` | `workspace` | `settings::SettingsFile::from_bytes` of the input as a user's file, `settings::Settings::resolve` of it alone, under the same bytes as a trusted folder's (one in the system's temporary folder, trusted once a run), and as a workspace's file no trusted folder gave, `SettingsFile::set` of each of five scalars to a value a hash of the input picks, and `trust::parse` of the input | every setting holds a value of its kind, in its range and among its choices, from the default or a layer given, the same when resolved again; the untrusted workspace's file gives only the defaults and one warning; the warnings are at most one for the file and two a setting; an edit either fails as `Edit` and leaves the file as it was, or gives settings holding the value from the user's layer, with every other setting as it was; a trust file gives at most 4,096 grants, sorted, each once, absolute and spelled as its names join; no message shows unescaped what `xtask` escapes | — |
  | `session` | `workspace` | `session::parse` of the input; for a session that parses, `Session::to_text`, `session::parse` of that text, and `Session::to_text` again | a session that parses keeps every limit (splits at most 8 deep of 2 to 16 panes with finite weights above 0; at most 64 groups and 1,024 editors; each group's `active` one of its editors, or 0 for none, and `active_group` a group; each editor's path absolute, with 1 to 1,024 cursors and finite scroll offsets from 0); it writes to a text that reads as the same session, and writes that again to the same text; a refusal is `TooLarge`, `Toml`, `Version` or `BadSessionFile`, and no message shows unescaped what `xtask` escapes | — |
  | `regex` | `regex` | the input up to its first NUL byte, as a pattern, compiled with `Regex::with_options`, and the rest, cut to 128 bytes, as a text (the whole input is both without a NUL; each read as its lossy decoding); for a pattern that compiles, `find_iter`, `find`, `is_match` and `captures` of the text, the same searches over the text cut in up to four chunks where a hash of the input says, and `find_at` and `find_in_chunks` from each of the first 16 character boundaries | a refusal is a pattern error whose offset is in the pattern, at a character boundary, 0 for `PatternTooLong` and `TooLarge`, and `PatternTooLong` exactly when the pattern is over 4 KiB; matches are in the text, on character boundaries, in order, not overlapping, with no empty match where the last ended; `find`, `is_match` and group 0 of `captures` agree with the first match, and every group is inside it; the chunked searches give the same results; a search from an offset finds nothing before it | — |

  Later: XML, plist, YAML, CSV, INI, DEFLATE, ZIP, PNG, Markdown, VT parser, JSON-RPC framing, LSP messages, CAP messages, git
  porcelain v2, cargo JSON diagnostics, tool version strings, each with
  its parser's task.
- **Every `cargo test` replays.** A target's test runs, unchanged, every
  saved crash in `fuzz/crashes/<target>/` (in name order), then every seed
  (`fuzz/corpus/<target>/` in name order, then the data it names, in path
  order). So a saved crash is a regression test, and a fixed one keeps
  passing. Hidden files are skipped; a seed over 1 MiB, an empty seed
  directory, and anything that is neither a file nor (for data read in
  place) a directory fail the test. Every directory a target reads seeds
  from is `-text` in `.gitattributes`, so that every checkout gives the
  same bytes, and so the same inputs.
- **Mutation** happens only when `fuzz-smoke` asks, through
  `CARGOBAY_FUZZ_SECS`. Each mutated input is a seed with 1 to 16 changes:
  bit flips, random bytes, runs inserted, deleted or duplicated, splices
  from other seeds, boundary integers, small steps on what may be a
  length, and the target's dictionary tokens. Inputs are at most 64 KiB.
  Input `n` depends on the seed, the target's name, the seeds and `n`
  alone: never on the time, which only decides when to stop, nor on the
  saved crashes. So a run can be replayed exactly.
- **The engine** runs the target on a thread of its own with a 2 MiB
  stack, whatever `RUST_MIN_STACK` says, as a parser has on a worker
  thread (`AGENTS.md` rule 6). The targets of one process run one at a
  time, until a hang, whose stuck thread runs on. The calling thread is a
  watchdog: an input that takes more than 5 s is a hang, and so is one
  that returns after 5 s, whenever the watchdog looked; a hang ends the
  run, since a stuck thread cannot be stopped. Panics inside the target
  are caught with the place they were raised, and panics from one place
  are one finding. When the target caught another panic during the same
  input, the finding is the one that escaped, and also names the caught
  one: an earlier one, or one that a `drop` raised and caught while the
  escaping one unwound (told apart by the escaping panic's message). A
  place in the standard library (`/rustc/…`), such as
  `Vec::with_capacity`'s "capacity overflow", may stand for several places
  in the target, merged into one finding; the report says so. The first
  panic of an input does not print the usual message; every later one,
  and any panic elsewhere, goes to the hook that was installed before. So
  when a panic aborts the process during unwinding (a `drop` that
  panics), only that later panic is printed. The outcome says why the
  run stopped (`stopped=` in the result line): `unchanged`,
  `time`, `target-time`, `wall-cap`, `max-inputs`, `hang` or
  `slow-input`.
- **Memory** (Linux only; elsewhere both checks are skipped, and the
  report says why). From one read of `/proc/self/status`:
  - **Written** (`VmHWM`, the peak resident set): an input that takes it
    more than the target's cap above where it was at the start is a
    finding. Reading costs about 3.4 µs, as much as an input, so mutated
    inputs are read after only once enough of the target's time has passed
    for the peak to have passed the cap, at a rate of 1 MiB a microsecond
    (300 times the rate measured): the input named is still the one that
    took it past, as long as that bound holds. Unchanged inputs and every
    input of a replay are read after one by one.
  - **Reserved** (`VmPeak`, the peak address space, which counts memory
    reserved and never written, such as `Vec::with_capacity(claimed)`):
    a peak more than 256 MiB above the address space in use (`VmSize`)
    once the target's thread has made its first allocation is a finding
    (or above the peak then, if that is higher; the finding says which,
    and the result line's `reserved_baseline` is the larger of `VmSize`
    then and the peak then less the cap). Counting from `VmSize` matters:
    glibc's arena trim leaves `VmPeak` 64 MiB above it, which would
    otherwise add 64 MiB to the cap. Threads move it by tens of MiB,
    so it is checked only when `CARGOBAY_FUZZ_SECS` is set, even to 0: in
    the runs `fuzz-smoke` starts, and in the reproduce command of a saved
    reserved-memory crash, each one target to a process. A plain `cargo
    test` says it was not checked (`not-asked`). It grows at any rate, so a
    read on the budget names the range of inputs since the last read and
    saves none (`ranges=` in the result line); `fuzz-smoke` then prints
    the replay, which names and saves the one as `reserve-<hash>`. Such a
    saved crash is a regression test only where the check runs: its
    report's command sets `CARGOBAY_FUZZ_SECS=0`.
  - A thread left stuck in a target that hung keeps running, and can
    allocate. While one is, later runs in the process check neither
    (`hung-thread`), and when the stuck input returns, nothing more is
    recorded for it.

  The measurements are in the module docs of
  `crates/core/src/testing/fuzz/memory.rs`. Limits: the checks see the
  whole process; the written one is exact to about 2 MiB and rests on the
  measured rate; a reservation smaller than its cap is not seen, so the
  `Limits` checks before allocating remain the guard; a read that fails
  partway keeps what was measured, and says so. An allocation too large to
  make kills the process instead; see the replay below.
- **Findings** are saved to `fuzz/crashes/<target>/<kind>-<hash>`: `panic`,
  `hang`, `memory` or `reserve`, and the input's FNV-1a hash in 16 hex
  digits, written whole through a hidden file and renamed into place. An
  unchanged input that fails is named where it is, not saved again. The
  test then fails with a report: each file (or range), its kind and the
  place, why the run stopped, both memory checks, and the command that
  reproduces it (`cargo test -p <package> --test fuzz -- --exact
  <target>`, which replays the saved crash first). `.gitattributes` keeps
  `fuzz/**` byte for byte.
- **A process that dies** (an allocation too big to make aborts, a stack
  overflow kills) cannot report, nor can a test binary that exits with
  libtest's failure status without a result. `fuzz-smoke` then prints the
  seed and the replay command: `cargo xtask fuzz-smoke --target <target>
  --seed <seed> --secs <N> --replay`. A replay writes each input to the
  hidden `fuzz/crashes/<target>/.last-input` before it runs, so when the
  process dies again, or exits again without a result, the input is
  there, and `fuzz-smoke` keeps it as `died-<hash>`, replacing a file of
  that name, which then holds the input's bytes whatever it held. It keeps
  it only if the replay wrote the file (its modification time changed
  while the replay ran), and nothing when a signal stopped the test (`SIGINT`,
  `SIGTERM`, `SIGHUP`). When the input is already a saved crash, a
  `died-<hash>` or another kind's file of the same hash and bytes, it
  says so, and makes no second copy. From then on the kept input runs
  with the saved crashes.
- **A `.last-input` left over**, by a replay that died or was
  interrupted, is read by the next replay and run first (saved as a
  mutated input is saved, should it fail). Before that first input the
  replay writes it whole under a hidden name and renames it over the old
  file, so it is on disk at every moment, and a replay that fails to
  start leaves it. `fuzz-smoke` notes it before the
  replay starts, with its size and hash and the `mv` command that keeps
  it as `died-<hash>` by hand. That matters when an out-of-memory kill
  took `fuzz-smoke` too, as systemd does to every process of the unit
  unless its `OOMPolicy` is `continue`: nothing was kept, and the
  leftover is likely the input it died on. For a death that may be an
  out-of-memory kill, run the replay as `systemd-run --user --scope -p
  OOMPolicy=continue cargo xtask fuzz-smoke … --replay`. That covers the
  kernel's out-of-memory killer only: `systemd-oomd`, where it runs,
  kills every process of the unit it picks whatever `OOMPolicy` says,
  and then the note's `mv` command keeps the input.
- **A replay's time.** Saving each input and reading the memory after it
  add about 8 µs an input on the development machine, measured with a
  target that does nothing (most of it cutting the file, about 3.6 µs
  when an input is shorter than the one before, and the read, about
  3.4 µs; writing is about 0.5 µs). So a replay's seconds count only the
  time spent inside the target, which the run it replays had less of: it
  usually gets as far, but the target's time varies, so not always. It
  also stops at 20 times its seconds in all, which a target whose normal
  run takes less than about 0.5 µs an input (2 million inputs a second)
  can reach first; more `--secs` then help. A replay that finds nothing
  says why it stopped, and that it may not have reached the input the run
  it replays failed on. It removes its own `.last-input`, and the
  directories it made if they are empty, and nothing else. Run one replay
  of a target at a time: two would share the file.
- **Paths.** Every directory on the way from the root to a target's seed
  and crash directories, and to each directory of seeds read in place, is
  looked at without following a link, and a link is refused; directories
  are made one level at a time, and files with `create_new`. Not covered:
  a directory swapped for a link while the run uses it.
- **Environment** (read by the tests; `fuzz-smoke` sets them):

  | Variable | Meaning | When not set |
  | :- | :- | :- |
  | `CARGOBAY_FUZZ_SECS` | Seconds to make mutated inputs for; set at all, it also turns on the reserved-memory check | Only the unchanged inputs run |
  | `CARGOBAY_FUZZ_SEED` | The seed of the mutations, a `u64` in decimal or `0x` hex, as `CARGOBAY_SEED` | `CARGOBAY_SEED`'s default |
  | `CARGOBAY_FUZZ_REPLAY` | `1` to save each input before it runs, and read the memory after each | `0` |

- **The profile** `fuzz` in the root `Cargo.toml` inherits `release`, with
  `debug-assertions` and `overflow-checks` on (an overflow on a mutated
  input is then a panic the fuzzer sees), no LTO, 16 codegen units, line
  tables, no stripping, and unwinding, which catching a panic needs.
- **`cargo xtask fuzz-smoke [--secs N] [--target T] [--seed S]
  [--replay]`** runs, for each target in table order (or `T`), `cargo test
  --profile fuzz -p <package> --test fuzz -- --exact <target> --nocapture`
  with the variables above and `CARGO_TERM_COLOR=never`: 60 s each unless
  `--secs` says otherwise, and a seed from the clock, printed, unless
  `--seed` gives one. Each test prints one result line (`fuzz-result:
  target=… inputs=… …`), which `fuzz-smoke` reads wherever on its line it
  starts (with one test thread, libtest writes `test json ... ` first). It
  prints, for each target, the inputs, inputs a second, findings, both
  memory checks (or the code of why one was not checked) and the slowest
  input, then a summary table. It exits 1 if a target found something;
  if its result line shows another seed, or, outside a replay or a hang,
  fewer seconds than it was given; if its test failed, did not build or
  did not run; if cargo failed before the test ran; if the test binary
  exited with libtest's failure status without a result; or if the
  test's process died (an allocation too big to make, a stack overflow, a
  kill, or a call to exit). A test binary that cargo could not start (a
  missing runner, no permission to run it) is cargo's failure. For a
  death or an exit without a result outside a replay, it prints the
  replay command, and says that the saved crashes run first (a `died-*`
  among them may be what it died on); for a finding that names a range,
  the replay that names and saves the one; for a finding saved to a file,
  the command that makes the same inputs again where the file is lost, as
  on a CI runner. `ci` does not run it; CI has its own step (below), and
  every `cargo test` already replays the seeds and crashes.

### Benchmarks — `cargobay-bench`

- **Method** (`cargobay-bench`'s `harness`; its rustdoc has the details):
  each suite sets up untimed, then hands the harness one routine, which a
  warm-up runs at least once. Then:
  - a fast routine runs in batches of about 2 ms a sample, so that
    `Instant` is accurate;
  - samples are taken for 1 s, but never fewer than 10, so a 3 s query
    still gets 10;
  - a routine that changes its input gets a new one for every iteration,
    made and dropped outside the timing;
  - inputs and outputs go through `std::hint::black_box`.

  The report is each suite's median and p95 (nearest rank) per iteration,
  in nanoseconds.
- **Priming the allocator** (`harness::prime_allocator`): before the first
  suite, a run allocates and frees one 31 MiB block that it never writes.
  This targets glibc's malloc, which unmaps or trims freed memory until
  freeing a large block raises its dynamic mmap and trim thresholds. So a
  suite run alone or first could fault fresh pages in inside its timing:
  on the reference machine the 10,000-caret keystroke on 400 KB was 1.9
  or 2.2–2.6 ms from run to run, with about 42,000 or 285,000 page faults,
  and never faulted after a 100 MB suite. The block sets both thresholds
  where such a suite leaves them, so every suite's numbers are the same in
  any order (about 2,200 faults every run). It is plain `std` code with
  no `cfg`; with another allocator it is one untouched allocation and one
  free, and harmless. It does nothing about the CPU's clocks: with it, on
  the reference machine, that suite's median still went from 1.71 to
  2.10 ms over eight runs left to the scheduler, and from 1.91 to 1.95 ms
  over eight kept on one core (`taskset -c 4`).
- **Running and comparing:** `cargo xtask bench [FILTER] [--save --machine
  NAME]` runs, in the release profile, the suites whose names contain the
  filter. Names are hierarchical, the first part naming the crate measured
  (`text/history/keystroke_10k_carets/100mb`), and `cargo xtask bench
  --help` lists them. ADR-0035 decides the rest: the child `xtask` starts,
  the arguments, when a run compares with the baseline and marks a slower
  median, and when it exits 1.
- **Baseline:** `bench/baseline.json`, which only `--save` writes. Its
  format, and the rule that one file never mixes machines, are ADR-0035's;
  the `baseline` module's rustdoc shows the file.
- **Suites:** rope edits, position conversions, a 10,000-caret keystroke
  with its undo and redo, typing into 100 MB, and grapheme queries on
  crafted 100 MB lines (M1.9); filling an empty glyph atlas with
  Saira's printable ASCII at 14 px (M2.5); frame build + raster at
  1080p, as the editor view's scroll suites measure it: the view at 1920
  × 1080, scrolled a wheel notch an iteration through a generated
  10,000-line Rust-like file with soft wrap off, and on through a
  variant a fifth of whose lines wrap, each notch's frames built and
  their damage painted with `gui`'s painter (M4.1); the notch that
  first lays out a 10,000-byte line (M4.1); and keystrokes as the main
  loop handles them, each command run and its frames painted: an `x`
  typed at 10,000 carets of a 100 MB file at 1080p, each iteration over
  a rope of its own, so that the keystroke frees the leaves it replaced,
  and seven keystrokes (a cluster and a word either way, a deletion,
  Down and typing) on each of M1.1's crafted 100 MB lines (M4.2,
  ADR-0065); and opening a 100 MB file of short lines into a buffer, as a
  worker and the main loop do, against the open budget of 1 s
  (`workspace/buffers/open/100mb`, M4.11); and project search of
  Cargobay's own repository, warm, against the budget of 300 ms, for a
  word ignoring case and for a regular expression, reading the finder's
  index of the repository, and ranking a made-up index of 100,000 paths
  (`workspace/search/repo_literal`, `repo_regex`,
  `workspace/files/index_repo`, `rank_100k`, M4.15). The `editor` and
  `workspace` suites' rustdoc describes the files. Highlighting a
  10k-line file and startup come with their tasks, which record them
  with `--save` on the reference machine (ADR-0035).
- A change that slows a suite by more than 10% against the baseline must
  say so and why. Repeat a run that marks a suite before reading it as a
  slowdown: the text suites' baseline was recorded from a whole run, and a
  suite run alone, left to the scheduler, landed from −4% to +17% of its
  baseline median over eight runs on the reference machine (roadmap
  M1.9's note); the font suite's was recorded from a run of `font` alone,
  under load, and later runs landed from +2.9% to +15.1% of it (roadmap
  M2.5's note).

### Responsiveness

- A scripted driver feeds keystrokes to `app` with a fake LSP server that
  waits 2 s per request and a mock agent that waits 2 s, and records
  keystroke-to-present time. Budget: p99 ≤ 16 ms (`docs/00-overview.md`).

## `xtask` checks

| Command | Fails when |
| :- | :- |
| `cargo xtask ci` | `deps`, `cargo fmt --check`, clippy `-D warnings`, `cargo test`, `golden`, `layers`, `crates`, `features`, `unsafe-audit`, `headers`, `workflows`, `ucd` or `theme` fails (`tools` joins once implemented) |
| `cargo xtask deps` | A workspace resolves or declares a registry or git package that `xtask/deps-allowlist.txt` doesn't approve (or declares it without `=version`), a `Cargo.lock` has an unapproved `source`, a path package lies outside the repository or isn't a member of the workspace that uses it, a workspace other than the root one and `agents/` exists, a cargo config file holds more than aliases, the repository holds a compiled artifact, a symbolic link or a file `deps` can't read, or cargo can't resolve a workspace offline |
| `cargo xtask layers` | A crate declares a workspace crate its matrix row doesn't allow (normal, dev or build dependency) or a path crate that isn't a member, members and matrix rows don't match, or `docs/01-architecture.md` breaks the rules below for how the matrix is written |
| `cargo xtask unsafe-audit` | `unsafe` outside `sys`/`platform`, a block or `unsafe impl` without `// SAFETY:`, the `unsafe_code` lint relaxed in source outside their crate roots, a `pub unsafe fn` without `# Safety`, an `extern` block outside `sys`, an exported macro in `sys`/`platform` that takes its caller's tokens and holds `unsafe` in any form, a library crate root other than theirs without `#![doc(test(attr(forbid(unsafe_code))))]`, exactly so, at crate level (ADR-0036), a proc-macro crate, `unsafe` in a code block of the documentation outside `sys`/`platform`, or a `doc =` value or included file it cannot read (ADR-0037), an exported macro outside `sys`/`platform` that lets a `tt` or `ident` fragment reach braces or an item it writes, a macro that defines a macro, or `include_str` as a name of its own outside `sys`/`platform` (ADR-0038), or one of the listed ways of bringing in code it did not read |
| `cargo xtask headers` | A source file (Rust, shell script, workflow, HTML, CSS, JavaScript) does not start with the Apache-2.0 header of `LICENSE`'s appendix in its comment syntax, then a blank line (after a script's `#!` line or an HTML file's doctype), unless it is exempt by path; a source file is over 8 MiB or not UTF-8; or anything under the root is a symbolic link (ADR-0021, ADR-0030) |
| `cargo xtask ucd [--check]` | A file in `crates/text/ucd/18.0.0/` or `crates/regex/ucd/18.0.0/` is missing, a symbolic link, not a regular file, over 4 MiB, not UTF-8 or not matching its SHA-256 pin; a property file does not parse (a wrong first line, `@missing` default or `# Total code points:` count, an unknown value, a code point assigned twice); a code point is both ZWJ and Extended_Pictographic; a property name means two things, or a folded value folds again; or, with `--check` (the `ci` step), `crates/text/src/pos/grapheme/tables.rs` or `crates/regex/src/unicode/tables.rs` is missing, a link or not what its files generate. Without `--check` it writes each that changed |
| `cargo xtask tools` | Not yet implemented (M5.1). Planned: a `toolchains/*.toml` descriptor lacks a pinned version, HTTPS official source, SHA-256 (for downloads) or license |
| `cargo xtask theme` | A pair of colors that a theme in `themes/` lists in its `[[contrast.use]]` falls below its minimum, unrounded: 4.5:1 for `normal` text, 3:1 for `large` text and UI glyphs, by WCAG 2.x's formula; a translucent surface is composited over a translucent color; a `solid` value is translucent, given for an opaque value, or more than one level a channel from its value over `bg` as `core` composites it; `colors.bg` is missing or translucent; `[colors]` or `[contrast]` is missing or not a table, a color is not a table, or has no `value` or one that is not a string or does not parse (which is its one violation: what names it adds none), `[contrast]` has a key but `text`, `on` and `use`, its `text`, `on` or `use` is missing, empty or names no color of the file, an entry of `use` is not a table, lacks `text`, `on` or `size`, names in `text` or `over` no color of the file, has a `size` but `normal` and `large` or a key it does not have; a theme does not parse within its limits (1 MiB, 8 levels); `themes/` is missing, a symbolic link or not a directory, holds no `.toml` file, or holds a link, or something named like a theme that is not a regular file or whose name is not UTF-8. It prints each theme's contrast table in the Markdown of `docs/subsystems/ui-and-theme.md` → Contrast, which a test compares with it byte for byte, and how many pairs it checked (ADR-0047). A step of `ci` |
| `cargo xtask golden [--bless <scene>...]` | A scene's command fails; a scene differs from its reference by more than its crate's tolerance, or has no reference, or a reference of another size or that does not decode; a reference no scene drew, or anything else in `tests/golden/`; a scene file that is not a PAM it reads, or a scene name two crates draw; a member with a `golden` test and no row in `SCENES`, or a row whose member has no such test; drawing crates drew nothing and there are no references; `cargo metadata` fails; or `target/golden/`, `tests/golden/` or a directory on the way to either is a symbolic link, or cannot be read or written. With `--bless`, also a name that no scene drew; then nothing is written ("Golden frames", ADR-0044). A step of `ci`, without `--bless`. TUI snapshots join with M7 |
| `cargo xtask fuzz-smoke [--secs N] [--target T] [--seed S] [--replay]` | `fuzz/`, `fuzz/corpus/` or `fuzz/crashes/` is a link or not a directory, a directory in `fuzz/corpus/` or `fuzz/crashes/` has no row in its table, or a row has no seeds (then nothing runs); or a target panics, hangs, takes the written or the reserved memory past its cap, fails its own check, reports another seed or too few seconds, or its test fails, does not build, does not run or dies, or cargo fails before it runs ("Fuzz smoke", above). Not a step of `ci` |
| `cargo xtask bench [filter] [--save --machine NAME]` | Reports only, and is not a step of `ci`: it fails only when cargo cannot build or start `cargobay-bench`, or that binary exits 1 for a bad argument, a filter that matches no suite, a failed suite, or a baseline that cannot be read, parsed or written (or, with `--save`, was recorded on another machine). A median more than 10% slower than the baseline's is marked, not failed ("Benchmarks", ADR-0035) |
| `cargo xtask workflows` | A workflow in `.github/workflows/` has no row in the check's table, uses an action its row does not allow, pins one by anything but a full commit SHA with a `# v…` comment, gives its token more than its row allows, uses `pull_request_target`, or checks out without `persist-credentials: false` (ADR-0022); or it is written in a form the check cannot read line by line (below); or there is no workflow to check, a workflow is over 1 MiB or not UTF-8, an entry there named like a workflow is not a regular file, or a symbolic link is in or on the way to `.github/workflows/` |
| `cargo xtask crates` | A member of the root workspace does not inherit `edition`, `version` and `license` from the workspace (each only `workspace = true`; `cargobay-font` and `cargobay-text` set their own licenses), or `xtask`, `cargobay-testkit` or `cargobay-bench` lacks `publish = false`; another member sets `publish`, lacks a `description` or `readme = "README.md"`, or does not inherit `repository`, `homepage`, `keywords` and `categories`; a published member depends on a member crates.io never gets (but by path, as a dev-dependency), or on one it gets by a requirement other than `^` and its own version; a copy that a crate compiles in (`crates/font/fonts/`, `crates/ui/themes/`, `crates/editor/keymaps/`) is missing or not byte for byte its original; a member has a `[lints]` table that is missing or not only `workspace = true`, or has a target (`[lib]`, `[[bin]]`, `[[test]]`, `[[bench]]`, `[[example]]`) with an `edition` of its own; the root `Cargo.toml` does not set `edition = "2024"` in `[workspace.package]`; a member's `README.md` is missing, a symbolic link or reached through one, not a regular file, over 1 MiB or not UTF-8, does not start with the line `# <package name>`, lacks one of the lines `## Status`, `## Usage`, `## Documentation`, `## Rules`, `## Checks` and `## License` outside code blocks, HTML blocks and comments, has one twice or out of that order, has `## Features` twice or anywhere but between `## Usage` and `## Documentation`, or names a task ID that `docs/roadmap.md` has no task for; a member's `LICENSE` or `NOTICE` is missing, a symbolic link or reached through one, not a regular file, over 1 MiB, not UTF-8 or not byte for byte the root's, or the root's is missing or cannot be read; a manifest that cargo loaded cannot be read or parsed here, or is not under the root; or `docs/roadmap.md` cannot be read or has no task, or `cargo metadata` fails (then it cannot run) (ADR-0023, ADR-0028, ADR-0076) |
| `cargo xtask features` | `docs/features.jsonc` is not one object whose only member is the array `features`, of entries each with a `name`, `area` and `summary` that are not blank and are one line of plain text (no control character, line or paragraph separator or bidirectional control), `tasks` (at least one task ID) and, if any were ticked, `ticked`, each given once, and nothing else; two features share a name; a feature names a task twice, or one `docs/roadmap.md` lacks; a feature's `ticked` names a task its `tasks` does not, or is not the tasks of its `tasks` that the roadmap ticks; a ticked task belongs to no feature; a line of the roadmap looks like a task's but is not one, or has a CR inside it, not ending it, and a part that looks like a task's, or two tasks share an ID; or either file cannot be read (ADR-0030, "`features`" below) |
| `cargo xtask site [--out DIR]` | The output directory is not new, empty or marked by an earlier run, or is marked but holds a directory where `site` writes a file, or a file or a link where it makes a folder; the `CARGOBAY_SITE_*` variables are not all three or none, or one is not valid; `features`, a step of the gate or an example fails, or an example's output is not UTF-8; the test step printed no `test result:` line, one whose counts cannot be read, or more `SKIPPED:` lines than tests libtest passed; a file of `site/` or one of the five files of `diagrams/` the Architecture pages show cannot be read, or a page holds a placeholder `site` does not know; or a diagram in those five files uses Mermaid the renderer does not read (ADR-0080). Then it writes nothing. Otherwise it builds the demo site ("Demo page", under "CI" below). Not a step of `ci` |

`xtask` never uploads, publishes or signs with real credentials. `deps`
never opens a file named like a secret (below); `unsafe-audit` reads every
`.rs` file, whatever the rest of its name, and each file a `doc =
include_str!` names inside its package unless it is named like a secret
(ADR-0037), and `headers` every source file
it checks, though it never prints a line of one. `workflows` reads each
workflow, and quotes only the part of a line it rejects, such as an action's
reference or a permission. `crates` reads the root `Cargo.toml`, `LICENSE` and `NOTICE`,
each member's `Cargo.toml`, `README.md`, `LICENSE` and `NOTICE`, and
`docs/roadmap.md`. Its violations quote no line of them, only paths,
package and target names, sections and task IDs;
a failed `cargo metadata` is relayed as for the other checks ("Secrets in
messages", below). `features` reads `docs/features.jsonc` and
`docs/roadmap.md`, and its violations quote only feature names, task IDs,
task titles, the name of a member it does not know and the character a
JSON parse error names, each escaped on one line. `theme` reads each
`themes/*.toml`, and quotes only color names, keys, the theme's `name` and
the character a TOML parse error names, each escaped on one line. `site` reads `site/`, `rust-toolchain.toml`, `docs/roadmap.md`, the five
files of `diagrams/` its Architecture pages show, `.git` only
as far as HEAD's hash when the `CARGOBAY_SITE_*` variables are not set,
and its examples' output ("Demo page"). It reads other files only
as far as a check needs: the first 1 KiB, to compare with compiled-code
signatures (none of it is kept or printed), or the whole of a file a check
parses. The files it writes in the repository are the generated Unicode
tables, with `cargo xtask ucd` without `--check` (below), and, with
`golden --bless`, the references `tests/golden/<scene>.qoi` of the scenes
named, each written to `.<scene>.qoi.tmp` and renamed over it ("Golden
frames"); the other file it renames is a dead replay's
`fuzz/crashes/<target>/.last-input`, to `died-<hash>`; the fuzz tests that `fuzz-smoke` runs save their findings
to `fuzz/crashes/` ("Fuzz smoke"), and `bench`'s child writes
`bench/baseline.json`, only with `--save` ("Benchmarks"). Besides those,
every `golden` run with a drawing crate, `ci`'s and `site`'s included, empties `target/golden/`
and writes the scenes' files and a failing scene's images there, and
`site` writes the demo site into `target/site`, or its `--out` directory,
and removes there only the files an earlier run wrote. It opens no sockets, and its cargo children run with
`CARGO_NET_OFFLINE=true`. The tests that `ci` runs inherit the environment,
so with a `CARGOBAY_IT_*` variable set, a real-tool test may still reach the
network through its tool.

### Command line and rules

**Command line**

- `cargo xtask <command> [--root DIR]`. Every command takes no other
  argument, except `ucd`, which also accepts `--check` (once);
  `fuzz-smoke`, which accepts `--secs N`, `--target T`, `--seed S` and
  `--replay`, each once ("Fuzz smoke"); `site`, which accepts
  `--out DIR` (once; "Demo page"); and `golden`, which accepts `--bless`
  and the names of the scenes to bless, only with it ("Golden frames").
  An unknown target, or a value that
  does not parse, is a usage error. `bench` is the exception: when it is
  the first argument, `xtask` parses nothing after it and passes every
  argument on to `cargobay-bench`, `--help` and `--root` included
  ("Benchmarks", ADR-0035).
  `--root DIR` checks the repository
  at `DIR` instead of the one `xtask` was built from; xtask's own tests use
  it on generated fixtures. A relative `DIR` is made absolute against the
  directory `xtask` started in, before any check runs
  (`std::path::absolute`). Links are not resolved, and `..` is kept except
  on Windows. `--help`, `-h` or `help` lists the commands.
- Exit status: 0 if every check that ran passed; 1 if a check failed or
  could not run (for `fuzz-smoke`, a target that did not run clean; for
  `bench`, if its child failed, a bad argument to it included); 2 if
  the command line was not understood (no or unknown command, a stray
  argument, `--root` without a value or with an empty one).
- A check prints its notes, one `violation:` line per problem, then
  `<check>: ok` or `<check>: FAILED (N violations)`. A check that cannot run
  prints `<check>: FAILED: <reason>`. A violation or reason that quotes
  cargo's error goes on over the following lines, each starting with
  `  | ` (M0.10, below). So for a check that ran, the verdict is always the
  last line; for one that could not run, the `FAILED:` line may not be.
- Secrets in messages (`AGENTS.md` rule 7): when `xtask` quotes the error
  of a cargo child it reads (`cargo metadata`, `cargo locate-project`), it
  leaves out the source lines cargo quotes (`  4 | token = "…"`). In those
  errors, and wherever it shows a package source, every URL has its user
  information replaced by `…` (`git+https://…@host/repo`). Not covered:
  cargo's message text can still name a value that is not a URL, such as a
  `rustc` path or an `include` file. And `ci`'s fmt, clippy and test steps
  (and `site`'s run of them), `golden`'s `cargo test --package <crate>
  --test golden` of each drawing crate (from `ci`, `site` and `golden`
  itself, ADR-0044), and `fuzz-smoke`'s tests, stream cargo's output as
  cargo prints it, and `bench`'s child passes on as printed both
  cargo's build output and `cargobay-bench`'s own, a panicking suite's
  message included (ADR-0035). So
  keep secrets out of the repository's cargo files; cargo reads
  credentials from `CARGO_HOME`.
- Control characters in output (M0.10): nothing a check reads, a file
  name, a cargo target's name or a line cargo quotes, can start a line of
  its output, which GitHub Actions would read as a workflow command such
  as `::warning::`, or send an escape sequence to a terminal.
  - The characters escaped are the control characters (C0, DEL and C1),
    the line and paragraph separators (U+2028, U+2029) and the
    bidirectional controls (U+061C, U+200E, U+200F, U+202A–U+202E,
    U+2066–U+2069). Each is written as its Rust escape: `\n`, `\r`,
    `\u{1b}`, `\u{202e}`. A backslash and every other character are kept.
  - Wherever a path is shown, cargo's command lines included, all of them
    are escaped.
  - Every note, violation, `skipped:` reason and error a check prints gets
    the same, except newlines and tabs, which a message quoting cargo's
    error over several lines needs. Each line after the first starts with
    `  | `, which is not whitespace once GitHub Actions has trimmed the
    leading spaces it ignores. So every line starts with text `xtask`
    wrote.
  - Not covered by `xtask`: `ci`'s fmt, clippy and test steps (and
    `site`'s run of them), `golden`'s `cargo test` of each drawing crate
    (from `ci`, `site` and `golden`), and `fuzz-smoke`'s tests, stream
    cargo's output as cargo prints it, and the code they build and test
    can print anything. `bench`'s child does the
    same with cargo's build output and `cargobay-bench`'s own, which
    escapes the names it reads from the baseline and the command line but
    not a panicking suite's message, printed by the panic hook as it is
    (ADR-0035). And the runner also reads the older `##[command]`
    form anywhere in a line, so a path in a check's message can still hold
    one (actions/runner v2.338.2, `src/Runner.Common/ActionCommand.cs`:
    `TryParseV2` trims leading whitespace and needs `::` at the start;
    `TryParse` looks for `##[` anywhere). In CI the gate's step pauses
    workflow commands, and so do the fuzz-smoke step and `pages.yml`'s
    build step, so none acts as
    one, though a paused line still shows in the log as printed (M0.11, "CI
    (GitHub Actions)"). Run locally, the streamed steps, `golden` and
    `bench` can still send escape sequences to the terminal. What `fuzz-smoke` quotes of a child's
    line in its own messages is escaped, as any check's message is.
- When every violation `deps` found is an out-of-date lockfile (below), its
  last line is `deps: FAILED (N violations; only out-of-date lockfiles)`
  (`1 violation` when there is one). That line is built from the count and
  fixed text only, never from a violation's text, which may hold a path.
  The Claude Code hook (`.claude/hooks/deps-guard.sh`) relies on it. In
  `ci` the `deps` step line reads the same, but the summary does not
  repeat it.
- Named but not yet implemented: `tools` (M5.1) and `package` (M11.6,
  M12.4, M14.4).
  Each named one exits 1 and
  says it is not yet implemented, whatever other options it gets; only
  `--help`/`-h` (usage text, exit 0) and `--root` without a value (exit 2)
  are handled first. `ci` lists `tools` as "not yet implemented". None is
  ever reported as a pass.
- `xtask` runs `cargo` itself, not through `cargobay-toolchain` (the
  exception named in `AGENTS.md` rule 2, ADR-0017): the cargo that
  started it (`CARGO`, if not empty), or else `cargo` on the `PATH`. Its
  children are `cargo metadata`, `cargo locate-project`, `ci`'s fmt,
  clippy and test steps, `golden`'s `cargo test --package <crate> --test
  golden` of each drawing crate, from `ci`, `site` and `golden` itself,
  which also gets `CARGOBAY_GOLDEN_DIR` (ADR-0044), `fuzz-smoke`'s `cargo
  test` of each target (ADR-0027), which also gets the `CARGOBAY_FUZZ_*`
  variables,
  `site`'s: the same steps as `ci`'s, run in-process, and `cargo run
  --quiet -p <package> --example <name>` of each example the page shows
  (ADR-0030), and `bench`'s `cargo run --release --quiet -p
  cargobay-bench -- <args>`, given every argument after `bench`
  unchanged, `--help` and `--root` included, and whose success is
  `xtask`'s (ADR-0035). It runs no
  other program; the parsers and the golden scenes run in those test
  processes, and the examples and the suites in their own, never in
  `xtask`. Each child is an argv vector, never a shell, and runs in the
  root with standard input closed and `CARGO_NET_OFFLINE=true`. `cargo
  metadata`, `cargo locate-project` and `fuzz-smoke`'s tests, whose output
  `xtask` reads, also get `CARGO_TERM_COLOR=never`, which overrides the
  environment and `term.color` (`fuzz-smoke` reads only the tests' result
  lines and cargo's and libtest's fixed ones in what they print); the fmt,
  clippy and test steps and `golden`'s scenes keep cargo's own colour
  setting. If
  `CARGO_TARGET_DIR` (or else
  `CARGO_BUILD_TARGET_DIR`) is set and not empty, every child gets
  `CARGO_TARGET_DIR` made absolute against the directory `xtask` started in.
  This is provisional: `package` is specified to run `lipo`, `iconutil` and
  `rc.exe` as well (`docs/05-release.md`), which this exception does not
  cover.
- The Claude Code hook (`.claude/hooks/deps-guard.sh`) runs after an edit
  of a manifest, lockfile or cargo configuration file. It checks the
  checkout holding the edited file: a linked worktree of this repository
  inside the project, else the project. Its `PATH` keeps only absolute
  entries, and rustup may not install a toolchain (`RUSTUP_AUTO_INSTALL=0`):
  a toolchain that `rust-toolchain.toml` names but that is missing is
  reported instead.
  - Before it runs cargo, it reads the cargo configuration and the rustup
    toolchain files (`rust-toolchain`, `rust-toolchain.toml`) in that
    checkout and each directory above it, up to the project.
    Configuration may hold only `[alias]` tables; the rules for alias
    values are left to `deps`, which runs later. A toolchain file may hold
    only `[toolchain]` with a plain `channel` and `profile`, `components`
    and `targets`, or a legacy one-line toolchain name. A `path` there
    would run another cargo.
  - It never shows a value. A report gives the file and line, with the
    first part of a table header (`[patch...]`) or a plain key
    (`token = ...`). A line inside a multi-line string or array, including
    one opened after a header, is shown as `...`. Source lines that cargo
    quotes in its errors are left out, and the user information of every
    URL in what it prints, its own lines and `xtask`'s, is replaced by
    `...`.
  - If the root workspace's lockfile is out of date, it checks only what
    the root manifests declare (`cargo metadata --no-deps`) and whether
    `Cargo.lock` names a package source. Then it says how to update the
    lockfile offline and exits 2 without running `xtask`.
  - It builds `xtask` only if `cargo tree` (normal and build edges) shows
    every package it is built from to be a member of the root workspace.
    Each must be in its own directory, reached without a symbolic link and
    holding none (stricter than `deps`, on purpose). Every target's source
    file must lie inside it, and it may have no build script and no
    proc-macro target. So compiling runs no package's code.
  - It builds into the checkout's `target/deps-guard/`, whatever
    `CARGO_TARGET_DIR` or `build.target-dir` says, and refuses a symbolic
    link inside it, so another checkout's build cannot supply the binary.
    It removes the old binary before each build. It keeps a stamp of the
    sources' contents and starts the build afresh when the stamp changes,
    since cargo judges freshness by file times.
  - `xtask` then runs `deps` and `layers`. If `xtask` cannot be built, the
    hook runs `scripts/check-deps.sh` and exits 2 even when that passes,
    because that check is incomplete. A report over 60 lines is cut to its
    first 40 and last 5.
  - Not covered: a file path with a JSON escape in it is not decoded, so
    the project is checked rather than the worktree. On Windows every
    path has one, which M12 must fix.

**Files searched** (`deps`, `unsafe-audit` and `headers`)

- Everything under the root, including hidden directories, nested `.git`
  directories and submodules. Skipped: `.git` directly under the root, the
  `target` directory beside a `Cargo.toml` that `cargo locate-project
  --workspace` reports as a workspace root, and linked worktrees of the
  repository. A `target` beside any other manifest is searched.
- That `target` must be a real directory: a symbolic link there is reported
  like any other link. It is skipped only while cargo can load its
  workspace. If cargo cannot (an invalid manifest, say), `target` is
  searched like any other directory, and what cargo built there fails
  `deps`.
- Build output anywhere else in the repository is searched like source,
  whether `CARGO_TARGET_DIR`, `CARGO_BUILD_TARGET_DIR` or `build.target-dir`
  put it there, so the checks fail on what cargo built or the tests
  generated there; a note says so when the environment named it. Keep the
  build directory outside the repository or at `<root>/target`.
- A worktree is skipped only if it is registered both ways: its `.git` is a
  regular file (not a link) naming an entry in the repository's
  `.git/worktrees/` (found through `commondir` when the root is itself a
  worktree), and that entry's `gitdir` names it back. A note names each
  skipped worktree; run `xtask` in it to check it. If this checkout builds
  code from one, `cargo metadata` still shows a crate there. A root member
  there fails the audit's crate-root rule, and `layers` too when it has no
  row or an edge the matrix forbids. A non-member path package there fails
  `deps`. A worktree inside a member's package directory fails the audit.
- Symbolic links are never followed, and `xtask` itself never resolves
  one (M0.10): every link under the root is a violation in each check,
  whatever its name and wherever it leads, a dangling one included.
  Telling a link to a directory from one to a file would mean resolving it,
  which touches its target. On Windows, a link to a UNC path would make the
  OS contact that host.
  - A linked `Cargo.toml` is not a manifest to the walk, so the `target`
    beside it is searched, and cargo is not asked about its directory.
  - The files a check reads by a fixed name, `xtask/deps-allowlist.txt`
    for `deps`, `docs/01-architecture.md` for `layers`,
    `docs/roadmap.md`, the root `Cargo.toml`, `LICENSE` and `NOTICE`, and
    each member's `Cargo.toml`, `README.md`, `LICENSE` and `NOTICE` for
    `crates`, and `docs/features.jsonc` and `docs/roadmap.md` for
    `features`, are not opened when they, or a directory on the way to them,
    are links: the check fails, naming the link (for `crates`, a linked
    manifest, README or copy is one violation, and the check goes on).
  - Not covered: cargo follows links. `deps`, `layers`, `crates` and
    `unsafe-audit` run `cargo metadata`, which loads every workspace they
    find, and `cargo xtask` itself loads the root one before `xtask`
    starts. A linked member, path dependency, crate root or configuration
    file is resolved by cargo, and the paths cargo reports are resolved
    again by `deps`, `layers` and `unsafe-audit` (`crates` reads them only
    as paths under the root, refusing a link on the way). The link is still
    a violation.
  - The repository holds no links. Git for Windows checks them out as text
    files unless symbolic links are turned on (`core.symlinks`).
- `Cargo.toml`, `Cargo.lock` and `.rs` match in any case, since macOS and
  Windows ignore case. On Linux cargo cannot describe a workspace from a
  `cargo.toml`, so that workspace fails closed.
- Committed test data is checked as the real thing: a file named
  `Cargo.toml` or `Cargo.lock`, `config` or `config.toml` in a `.cargo`
  directory, a file ending in `.rs` (or, for `headers`, `.sh`, `.html`,
  `.css` or `.js`), or one
  named or starting like a compiled artifact (`deps`), in any case. Give samples another suffix
  (`.rs.txt`), or generate them at test time under `<root>/target` or a
  build directory outside the repository. xtask's fixtures use
  `CARGO_TARGET_TMPDIR`, each in a case directory whose `Cargo.toml` is a
  workspace with no members, so what lies above it never matters. Its unit
  tests use `<root>/target/xtask-unit-tmp/`.
- This covers planned test data too: TOML samples and fuzz seeds named
  `Cargo.toml` or `Cargo.lock`, lexer inputs and fuzz seeds named `.rs`,
  trust-test and cargo-task projects, and the Android and iOS sample apps.
- Not covered, in every check that uses this walk: races. A file swapped
  for a link or a FIFO between the walk and its open is followed, or
  blocks the open. A link committed to the repository cannot race.

**`deps`**

- Finds every `Cargo.toml` under the root and resolves the workspace each
  belongs to once, offline and from its lockfile as it is: `cargo metadata
  --format-version 1 --offline --locked`. It never rewrites a lockfile.
  When cargo cannot list a workspace's members (an invalid root manifest
  or configuration), each manifest is tried and reported on its own.
- Only the root workspace and `agents/` (created by M9.2) may exist. The
  members of `agents/` may be only `cb-agent-mock`, `cb-agent-local` and
  `cb-agent-claude`, each in `agents/<name>/`. A manifest under the root
  that belongs to any other workspace fails. This is provisional: approving
  register item #30 (`cargo fuzz` in a `fuzz/` workspace,
  `docs/02-dependency-policy.md`) would need this rule changed, and M9.2 may
  need more members in `agents/` (shared CAP code, a conformance suite).
- A resolved package with a `source` (registry or git) must be approved: an
  allowlist line names it at its exact version, and the source is
  crates.io.
- A path package (`source` null) must lie in the repository (links and `..`
  resolved) and be a member of the workspace whose graph it is in. Vendored
  or copied code that is not a member fails, listed or not: in an
  `exclude`d directory, in another workspace (even one of its own), or
  outside the repository. Another workspace's crates fail too. As coded,
  then, `agents/` cannot use `crates/`, and the root workspace cannot use
  `agents/`. This is provisional: whether the reference agents may use root
  crates such as `core` is an open question for M9.2.
- In the root workspace, vendored code that cargo makes a member passes
  `deps`. Cargo makes a path dependency inside the workspace directory a
  member unless it is `exclude`d. `layers` fails on such a member when it
  has no matrix row, as vendored third-party code has none, but `ci` runs
  `layers` only after clippy and test (`ci`, below). In `agents/` such a
  member fails `deps` unless it is a reference agent in its own directory.
- Every registry or git dependency a member declares, in any table and for
  any target, must be approved, from crates.io, with the exact requirement
  `=version`. An unapproved one fails even when `[patch]`, `[replace]` or
  `[source]` serves it from a directory.
- Every `Cargo.lock` under the root is also read as text, whether a
  workspace uses it or not. A `source = ` line fails unless it is in a
  `[[package]]` entry from crates.io whose name and version are approved;
  with the allowlist empty, any does. A quoted `"source"` or `'source'` key
  counts as one. A `source` key in a dotted key or inline table, and any
  quoted key with an escape, fail.
- Fails closed: a workspace cargo can't resolve this way (a crates.io
  package not available offline, a manifest in no workspace, a lockfile
  that needs updating) is a violation, because its graph was not checked.
  What its members declare is still checked (`--no-deps`): registry, git,
  outside and non-member path dependencies, and members outside the
  repository, are each reported. If those pass and cargo's error is that
  the lockfile is out of date, the message says so and gives an offline
  update that compiles nothing (`cargo metadata --offline --format-version
  1 --manifest-path <manifest>`); run `deps` again after it. Only that
  message counts as an out-of-date lockfile. If every violation `deps`
  found is one, the last line reads `deps: FAILED (N violations; only
  out-of-date lockfiles)`. Any other violation, anywhere, gives the plain
  form.
- A cargo configuration file (`config` or `config.toml` in a `.cargo`
  directory, anywhere under the root, in any case) may hold only comments
  and an `[alias]` table: bare names, each with a one-line `"..."` string
  or array of them, without escapes or `--config`. Any other line fails,
  since it could change what cargo builds or what the checks see. An
  allowed alias can still change what `cargo xtask` runs (another
  manifest, say), so alias changes need review. A value could be a secret
  such as a registry token, so a violation never shows one. It shows the
  first part of a table header when that is a bare name (`[registry]`,
  `[patch.…]`, otherwise `[…]`), or a key when it is a bare or dotted one
  (`token = …`). A line that continues a multi-line string, array or inline
  table, including one opened after a header, is shown as `…`. One UTF-8
  byte-order mark at the start of the file is skipped. Configuration outside the repository (parent
  directories, `CARGO_HOME`, `--config`) is not checked.
- A compiled artifact fails: a file named `.rlib`, `.rmeta`, `.a`, `.o`,
  `.obj`, `.so`, `.dylib`, `.dll`, `.lib`, `.exe` or `.wasm` (in any case),
  or one whose first bytes are ELF, Mach-O (thin, or a 32- or 64-bit
  universal header; a Java class shares the 32-bit one), PE (when its PE
  header lies in the first 1 KiB), an `ar` archive, rustc metadata,
  WebAssembly, or LLVM bitcode, raw or wrapped. A bare COFF object is known
  by name only. A file named like an artifact fails by name
  and is not opened. Files named like secrets (`.env`, `.env.*`,
  `keystore.properties`, `*.jks`, `*.keystore`, `*.p12`, `*.p8`, `*.pem`,
  `*.key`, `*.mobileprovision`, `*.provisionprofile`, in any case) are
  never opened. Of every other file it searches, `deps` reads the first
  1 KiB.
- A file it cannot open or read for that is a violation (it was not
  checked), and the check goes on. A directory it cannot list, or a
  lockfile, cargo configuration file or allowlist it cannot read (missing,
  over 16 MiB or not UTF-8), stops the check: `deps: FAILED: <reason>`.
- `xtask/deps-allowlist.txt` has one `name version ADR-NNNN` per line:
  three fields separated by whitespace, the last `ADR-` and four digits.
  Blank lines and `#` lines are ignored; any other line is a violation. One
  UTF-8 byte-order mark at the start of the file is skipped. A line
  approves that name at that version from crates.io only. The list is empty
  (ADR-0001). A missing allowlist fails the check, and so does a tree with
  no `Cargo.toml` anywhere under the root.

**`layers`**

- Reads the matrix from `docs/01-architecture.md` → "Dependency matrix" on
  every run. A cell is `—` (or `-`), `all crates above`, `any workspace
  crate`, or backticked names (`core` for `cargobay-core`, or an alias such
  as `app`), optionally followed by "(used only as a dev-dependency)".
  Anything else fails, naming the line.
- The document is read close to how GFM renders it, by these rules. Where
  they differ from a renderer, they mostly fail:
  - HTML comments and fenced code blocks (fences indented at most three
    columns) are not read as text. A line a comment touches is not read as
    text either, so a comment on a table row ends the table there, and the
    rows after it fail as a second table.
  - Only fenced code blocks and code spans count as code. An indented code
    block is read as text. A code span counts only if it closes on its
    line.
  - Outside code, the document may hold no raw HTML but comments, as a
    block or inline. A line whose first character after any indentation is
    `<` (other than a comment) counts as an HTML block and fails. So does
    HTML-like text in an indented code block, such as `<root>` or
    `Vec<u8>`.
  - It has one header row of the matrix's shape, with or without outer
    pipes, counting comments and code.
  - The section runs to the next line read as text that starts with `# `
    or `## ` (a setext or indented heading does not end it). Its table is
    the run of lines starting with `|` (not indented) from the first such
    line. The section has exactly one table, with a GFM delimiter row
    (cells such as `:-`, `---` or `-:`), and no other line of it that is
    read as text holds a `|`.
  - Two gaps are known, and each needs crafted text. A line without `|`
    directly under the table, which GFM renders as one more row, is not
    read and does not fail. A backslash before a backtick is not read as
    an escape, so `` \` `` still opens a code span here, and raw HTML after
    it is missed.
- Checks the root workspace only (`cargo metadata --offline --no-deps`); the
  matrix has no rows for `agents/`. Every member needs a row, and every row
  a member.
- Every declared dependency counts: normal, dev and build, for every target
  platform.
- A path dependency is matched to a member by its resolved directory, not
  its name. A path crate that is not a member fails, named by its resolved
  directory relative to the resolved workspace root
  (`vendor/cargobay-core`), or in full if it lies outside that root. A
  registry or git dependency named like a member counts as an edge to it,
  since a `[patch]` can serve the member under that name. Other registry
  and git dependencies are left to `deps`.
- A crate whose row says "(used only as a dev-dependency)" (today only
  `cargobay-testkit`) may be used only from `[dev-dependencies]`. The note
  grants no edge: a crate may use testkit only if its own row allows it.
  Today only `cargobay-bench` ("any workspace crate") does. This is
  provisional: the test plan has the tests of `toolchain`, `vcs`, `mobile`,
  `rpc` and `lang`, among others, use testkit's fakes and transcripts,
  which fails `layers` as the matrix stands. The matrix needs a decision
  before M5.1.

**`crates`**

- Checks the members of the root workspace (`cargo metadata --offline
  --no-deps`) against ADR-0023, ADR-0028 and ADR-0076, each in the
  directory of its `Cargo.toml`. crates.io gets every member but `xtask`,
  `cargobay-testkit` and `cargobay-bench` (`UNPUBLISHED` in
  `xtask/src/crates.rs`), which the release workflow publishes
  (`docs/05-release.md` → "Crate releases").
  A member's manifest must be under the root: cargo's path and the root
  are compared with `.` and `..` taken out, as cargo writes the path, and
  no link resolved. One that is not is a violation and is not checked.
- Cargo loads every manifest first (`cargo metadata`). A manifest that is
  not TOML, or holds a value cargo rejects, in the root or any member,
  makes it fail, and then the check cannot run (below).
- Then each manifest is read whole, at most 1 MiB of UTF-8, and parsed
  with `cargobay_codec::toml` within limits of the check's own (32 levels
  deep, 64 KiB a string, 10,000 entries a table). One violation per rule
  broken:
  - `package.edition`, `package.version` and `package.license` must each
    be a table whose only key is `workspace`, set to `true`, which is what
    `edition.workspace = true` and `edition = { workspace = true }` both
    are. A literal value, a missing key, `workspace = false` or another key
    beside it fails. The exceptions are the `license` of
    `cargobay-font`, which must be exactly the string
    `Apache-2.0 AND OFL-1.1`, and of `cargobay-text` and `cargobay-regex`,
    which must be exactly `Apache-2.0 AND Unicode-3.0` (`OWN_LICENSES`,
    ADR-0084).
  - For `xtask`, `cargobay-testkit` and `cargobay-bench`,
    `package.publish` must be `false`. Missing, `true`, a list of
    registries (`[]` included) and `publish.workspace = true` fail.
  - Every other member must set no `package.publish` at all, and must
    have what crates.io shows: a `description` that is a string with more
    than spaces in it, `readme = "README.md"`, and `repository`,
    `homepage`, `keywords` and `categories` inherited as `edition` is.
    No value is quoted.
  - `[lints]` must be there and hold only `workspace = true`.
  - No target may set an `edition` of its own: an `edition` key in
    `[lib]`, or in any table of `[[bin]]`, `[[test]]`, `[[bench]]` or
    `[[example]]`, is one violation per target, named by its table and its
    `name` if it has one. Cargo 1.100 still accepts one, with a warning, and
    compiles that target under it, whatever the package inherits.
  - The root `Cargo.toml` must set `edition = "2024"` in
    `[workspace.package]`, the edition every member inherits. It is read
    once, also when the root is itself a member, so a problem with it is
    reported once.
  - A manifest that cargo loaded but this check cannot read or parse (a
    link, over 1 MiB, past the limits above) is one violation naming it,
    and the check goes on with the other members.
- A member's README is the `README.md` beside its `Cargo.toml`, that name
  exactly. Missing, a symbolic link or reached through one, not a regular
  file (checked before it is opened, so a FIFO is never opened), over
  1 MiB or not UTF-8 is one violation. Otherwise:
  - its first line, after one leading byte-order mark and one trailing CR,
    must be `# <package name>`. The violation says what the line should
    be, never what it is;
  - its sections are the lines `## Status`, `## Usage`, `## Documentation`,
    `## Rules`, `## Checks` and `## License`, exactly (after one trailing
    CR), that `layers`' reading of a document ("`layers`" above) takes for
    text: outside fenced code blocks, HTML blocks and HTML comments as that
    reading finds them, line by line and at the top level, which is close
    to a renderer's but not the same (Not covered, below). So a fence opens
    at most three columns in, with three or more backticks or tildes (and
    no backtick in a backtick fence's info string), and closes with at
    least as many of the same character, then only spaces and tabs; a
    block that never closes runs to the end; and a fence inside a comment
    or an HTML block opens nothing;
  - each section must be there once, and in that order. One violation for
    each section missing, each one there more than once, and each pair of
    sections that are neighbours in that order, once those missing or there
    more than once are left out, and stand the other way round (the
    violation says which must come before which). So a section moved far
    away is one violation, and the sections all the other way round are
    five;
  - a `## Features` line may be there, once, between `## Usage` and
    `## Documentation` (ADR-0028: only a crate with Cargo features has
    one, and none has today). Twice is one violation; standing before a
    `## Usage` or after a `## Documentation` that is there once is
    another. Other `## ` headings, ADR-0023's `## Design` among them, may
    stand anywhere;
  - every task ID it names, anywhere (in code too), must be a task in
    `docs/roadmap.md`. A task ID is `M`, ASCII digits, `.` and ASCII
    digits, each run of digits as long as it goes, with no ASCII letter,
    digit or `_` just before the `M`: `M1.23` is one ID, not `M1.2`, and
    `xM1.2` is none. Each unknown ID is one violation, once per README, in
    numeric order (`M1.9` before `M1.10`).
- A member that crates.io gets may depend on another member (one of the
  declared dependencies with no registry or git source, matched by name)
  only if crates.io gets that one too, and only by `^` and its own
  version, which `[workspace.dependencies]` gives: a crate of one release
  then never builds against another release's. A dev-dependency by path
  only (the requirement `*`) passes, on any member, as cargo leaves it out
  of the package. One violation per dependency, in the order of the
  members' names; the requirement found is not quoted.
- The files that `font`, `ui` and `editor` compile in from outside their
  folders have copies inside them, which they compile in instead, since
  cargo packages only a crate's folder (`BUNDLED`: the seven fonts and two
  `OFL.txt` in `crates/font/fonts/`, `crates/ui/themes/cargobay-dark.toml`
  and `crates/editor/keymaps/default.toml`). Each copy and its original are
  read as bytes, at most 4 MiB, as a regular file with no link on the way,
  and the copy must be byte for byte the original. One violation per copy
  that is missing, cannot be read or differs, and one per original that
  cannot be read, whose copy is then only read; neither is quoted. Each
  copy is checked where the workspace has the crate that compiles it in,
  so `xtask`'s fixture repositories, which have none of the three, need
  no copies. Tests check that every `include_bytes!` and `include_str!`
  in the three files that compile them in, outside their tests, names a
  copy that `BUNDLED` keeps, and that each copy's crate is the package in
  its folder, so a renamed crate cannot leave its copies unchecked.
- A member's `LICENSE` and `NOTICE` are the files of those names beside
  its `Cargo.toml`, read as its README is (at most 1 MiB of UTF-8, a
  regular file, no link on the way), and each must be byte for byte the
  root's (ADR-0028). One violation per copy that is missing, cannot be read
  or differs; it names the copy and never shows a line of it or of the
  root's. The root's `LICENSE` and `NOTICE` are read once: one that is
  missing (`the workspace has no NOTICE at its root`) or cannot be read is
  one violation, and the members' copies of it are then read but not
  compared. A member at the root is its own copy.
- The tasks are the lines of `docs/roadmap.md` that start
  `- [ ] **M<n>.<m> — ` or `- [x] **M<n>.<m> — `, an em dash between the
  spaces. The roadmap is read as `layers` reads its document (at most
  4 MiB, no link on the way), and must be a regular file.
- If the roadmap cannot be read or has no task, or `cargo metadata` fails,
  the check cannot run: `crates: FAILED: <reason>`, where cargo's error is
  relayed without the source lines it quotes ("Secrets in messages").
- Violations name paths (escaped, as everywhere), package and target
  names, sections and task IDs. Notes give the number of members checked
  and of the roadmap's task IDs.
- Not covered:
  - whether what a README calls built is built, or whether the tasks it
    gives for it are ticked (ADR-0023's Consequences);
  - a file compiled in from outside a crate's folder anywhere but the
    three files the test above reads, and whether a crate packages and
    builds at all: the release's `cargo publish` packages and builds every
    crate before it uploads one, and stops there;
  - the rest of ADR-0028's shape: the paragraphs and the layer line before
    `## Status`, and what each section says; nor whether a README's Rust
    examples run as doc tests, which `cargo test` does only where the
    crate's `src/lib.rs` includes its README;
  - where that reading and a renderer differ, a section is hidden, and
    reported missing, or in one case seen though a browser hides it:
    - only a line that is itself a fence, at most three columns in, opens
      or closes one. A fence after `>` or a list marker on its line, or
      four or more columns in, is not seen. So when a list item opens its
      fence on the marker line (`- ```sh`), its closing fence opens one;
      and a fence that closes four or more columns in, or that its list
      item ends without closing, runs on. Each hides the sections after
      it;
    - every `<!--` outside a fence or an HTML block opens a comment that
      runs to the next `-->` after it, wherever the `<!--` is: in a code
      span, in indented code, after a backslash. `<!-->` and `<!--->` do
      not close. Each hides the sections up to the next `-->`;
    - every line whose first character after its indentation is `<`
      (other than a comment) opens an HTML block, as `layers` reads one,
      and a section in that block is not seen;
    - a `<!--` on a line of an HTML block is not followed, so a section
      after the block counts, though a browser shows it inside that
      comment;
  - the members of `agents/`, a workspace of its own from M9.2;
  - on a file system that ignores case (macOS and Windows by default),
    `readme.md` opens as `README.md`, and `license` as `LICENSE`, and
    passes;
  - races, as in "Files searched".

**`features`**

- Ported from Nadir's check (Nadir's ADR-0029); the rules are ADR-0030's.
  `docs/features.jsonc` lists Cargobay's features as the demo page shows
  them, each with the roadmap tasks it needs. The page marks a feature
  shipped when all of them are ticked, in progress when some are, and
  planned when none are.
- The tasks are the roadmap's task lines as `crates` reads them, with the
  same reader (`- [ ] **M<n>.<m> — ` and `- [x] **M<n>.<m> — `, above).
  A line that looks like a task's but that reader does not take (a list
  item, indented, quoted or numbered or not, with a checkbox of one
  character and the start of a task ID after it, such as `M5.3` or
  `m5.3`, outside a longer word) is a violation, since a task it misses
  would escape the check; so are two tasks with one ID. So is a line that
  still holds a CR once its LF or CR LF ending is taken off, when a part
  of it between CRs looks like a task's: a renderer starts a new line at
  that CR, where the reader does not, so the task a reader sees may be one
  the check misses.
- The file is read as JSONC (`cargobay_codec::json`): one object whose
  only member is `features`, an array of objects. Each has `name`, `area`
  and `summary`, strings that are not blank once trimmed and are one line
  of plain text, with no character that `xtask` escapes in what it prints
  (a control character, a line or paragraph separator or a bidirectional
  control: "Control characters in output", above), so the page shows
  each on one line; `tasks`, an array of at least one task ID; and
  `ticked`, an array of task IDs, left out when none was ticked. Any other
  member fails, and so does a member given twice, since Cargobay's JSON
  parser keeps both. The comment at the top of the file gives the areas
  and how to write a summary; the check does not read it.
- Violations: two features with one name; a feature that names a task
  twice, or one the roadmap does not have; a `ticked` that names a task
  twice, or one its feature's `tasks` does not; a feature whose `ticked`
  is not the tasks of its `tasks` that the roadmap ticks (the summary was
  written for other ticks: rewrite it, then set `ticked`); and a ticked
  task that no feature needs. So the task that ships something adds it to
  a feature, or describes a new one, and brings the summary up to date.
- Both files are read whole as UTF-8, each a regular file reached through
  no link ("Files searched"). A file that cannot be read stops the check:
  `features: FAILED: <reason>`.
- Violations quote feature names, task IDs and task titles, the name of a
  member it does not know, and the character a JSON parse error names,
  each escaped on one line, newlines and tabs too. Notes give how many
  features are shipped, in progress
  and planned, and how many of the roadmap's tasks are ticked.
- Not covered: whether a summary says what its ticked tasks built, which
  only review sees; the check sees only that `ticked` moved with the
  ticks.

**`unsafe-audit`**

- Reads every `.rs` file under the root with its own small lexer. The lexer
  tells code from comments and from string, raw string, byte, C string and
  character literals; it is not a parser. It never fails or panics: text
  that isn't valid Rust still gets an answer, and the compiler reports it.
  A raw identifier (`r#unsafe`) is a name, never a keyword. Like rustc, it
  skips a leading byte-order mark and then a shebang line (`#!` not
  followed by `[`), and its white space is rustc's, vertical tab included;
  read as code, a shebang line could hide what follows it or pass for an
  attribute (M0.15). Every other character outside ASCII is part of a
  word, as rustc either takes it into an identifier or rejects the file:
  `unsafe\u{301}` is no keyword, and a combining mark after `unsafe_code`
  makes the doc-test attribute below an unknown lint, which the audit then
  does not match (ADR-0037). Because it reads text, it covers every `cfg`
  branch and code in macros.
- Violations:
  - `unsafe` in any form (block, `fn`, `impl`, `trait`, `extern`,
    `#[unsafe(...)]`) outside `crates/sys/` and `crates/platform/`. A
    package nested in either directory (a `Cargo.toml` under it other than
    the crate's own) is no part of the crate: its files are outside, for
    this rule and every rule below that names the two crates (ADR-0038).
    Every file is read with its CR LF line breaks as LF, as rustc reads it.
  - In those two, an `unsafe` block or `unsafe impl` with no `//` comment
    starting `SAFETY:` between the end of the previous statement (`;`, `{`
    or `}`) and the keyword. Doc comments and `/* */` don't count.
  - `allow`, `expect` or `warn` of `unsafe_code` (also inside `cfg_attr`)
    anywhere but `crates/sys/src/lib.rs` and `crates/platform/src/lib.rs`.
    Only attributes in source are seen here. A member's `[lints]` table
    cannot relax `unsafe_code` either: `crates` fails one that is anything
    but `workspace = true`. No check reads the root's `[workspace.lints]`,
    whose `unsafe_code = "deny"` every member inherits, or `RUSTFLAGS`;
    review keeps both. So, while that table denies it, `unsafe`
    compiles only in the library targets of `sys` and `platform` (their
    `#[cfg(test)]` modules included), and in those two crates' doc tests.
    Their integration tests, benches, examples and binaries are crates of
    their own, under the workspace's `deny`. Doc tests are crates of their
    own too, but rustdoc does not apply the workspace's lints to them:
    every other library's crate root forbids `unsafe` in its doc tests
    instead (below), and `sys`'s and `platform`'s may use it, as their code
    may (ADR-0036). So M2.2's Xvfb test, which reads pixels back with
    `XGetImage`, is a `#[cfg(test)]` test in `platform`'s library, and
    `platform` exports no read-back for tests (ADR-0039).
  - A function written `pub` or `pub(...)` `unsafe fn` (also `const`,
    `async`, with an `extern` ABI, or in an `extern` block) with no
    `# Safety` line in its outer doc comments and no `# Safety` in its
    `#[doc = "..."]` attributes. An unmarked `pub fn` in an `unsafe extern`
    block is not checked.
  - An `extern` block outside `cargobay-sys`, or one in it not written
    `unsafe extern`.
  - In those two crates, a `#[macro_export]` `macro_rules!` (also through
    `cfg_attr`) whose body holds a metavariable other than `$crate` and
    `unsafe` in any form: a block, `fn`, `impl`, `trait`, `extern` block,
    the attribute form (`#[unsafe(no_mangle)]`) or a bare keyword. Each
    `unsafe` is a violation, wherever the metavariable is. In a calling
    crate, the caller's tokens could run as `unsafe` that neither its lint
    nor the audit sees. A body that does not close runs to the end of the
    file.
  - A crate root of a library target (`[lib]`, of any crate type: `lib`,
    `rlib`, `dylib`, `cdylib` or `staticlib`, as `cargo metadata --offline
    --no-deps` reports it) of a member of any workspace
    under the root, other than `cargobay-sys`'s and `cargobay-platform`'s
    (known by package name and directory both), without
    `#![doc(test(attr(forbid(unsafe_code))))]` as an inner attribute at
    crate level (ADR-0036). rustdoc puts it at the top of every doc test
    of the crate, README examples (through `ReadmeDoctests`) and `///` and
    `//!` examples alike, in place of its default `#![allow(unused)]`, and
    as `forbid`, a doc test's own `allow` is error E0453. The audit matches it token for token at nesting depth 0,
    so whitespace and comments between the tokens don't matter, and any
    other spelling counts as missing: under `cfg_attr`, with another lint
    in the same `attr`, `deny` for `forbid`, as an outer attribute, inside
    a `mod`, or with a raw identifier. Cargo runs no doc tests of a library
    that is only `dylib`, `cdylib` or `staticlib`, but one more crate type
    would start them, so those need the attribute too, as does a library
    with `doctest = false`. Binaries have no doc tests and need nothing.
    The violation names the crate root and the line to add. A crate root
    the audit did not read is reported as that (below), not as this.
  - A target of kind `proc-macro` in any workspace under the root, `sys`
    and `platform` included (ADR-0037): a proc macro can make the
    `unsafe` keyword from a string, with a span for which rustc skips the
    `unsafe_code` lint, and the audit reads only the string. It is this
    violation alone: a proc macro is no library, so the doc-test attribute
    rule above does not ask it for the line.
  - Outside `sys` and `platform`, an exported `macro_rules!`
    (`#[macro_export]`, also under `cfg_attr`) in which, in any
    transcriber, a `tt` or `ident` metavariable, or a repetition that holds
    one, comes right before a token the macro writes itself that `unsafe`
    can come before: `{`, `fn`, `impl`, `trait`, `extern` or `static`; or
    names an attribute it writes (`#[$k ...]`, `#![$k]`, `#[$($k)* ...]`, or
    what a `cfg_attr` in it applies) (ADR-0038). The caller could pass
    `unsafe` there, and rustc skips the `unsafe_code` lint for braces or an
    item from another crate's macro, in doc tests and in code. Each
    metavariable's fragment comes from the matchers; one that no matcher
    declares, or that arms declare differently, is a `tt`. The next token
    is found in every expansion: into a repetition (`$(`), past it when it
    can be empty (`*`, `?`), past the `)` that ends one to what follows or to
    its start again, through its separator, which it writes between rounds,
    and past a `vis` metavariable, which can be empty. Another metavariable
    there, or the end of a group, ends that path. The fix is a fragment
    that cannot be `unsafe` (`path`, `ty`, `vis`), or leaving the `unsafe` to
    the caller. Core's log macros and `assert_approx!` pass: their `tt`
    fragments sit inside `format_args!(...)`.
  - A `macro_rules!` whose body holds `macro_rules`, in any crate, `sys` and
    `platform` included (ADR-0038): a macro it makes, as through the `$`
    token trick, is never written out for a rule to read. So is
    `macro_rules` passed to a macro (`make!(macro_rules, ...)`), which could
    make one with it; the word as any other name is fine.
  - Outside `sys` and `platform`, `include_str` as a name of its own, not
    followed by `!`: `macro_rules! include_str`, `use ... as include_str`,
    `use ...::include_str` (ADR-0038). A macro of that name would take the
    standard one's place in `doc = include_str!(...)`, and the audit would
    read another file than rustdoc does.
  - `unsafe` in a code block of the documentation of a file outside
    `crates/sys/` and `crates/platform/` (ADR-0037), the scope by path of
    the first rule. The attribute above leaves the compiler blind to one
    case: a doc test that passes its own `unsafe` to another crate's
    exported macro, which writes the braces after it, as
    `($k:tt, $($t:tt)*) => { $k { $($t)* } }` does. ADR-0038 bans that
    macro shape at its source (above), so this reader is a second layer: a
    place where it misreads Markdown misses only text that the compiler,
    through the attribute above, already checks. It reads the text rustdoc
    makes doc tests of:
    - doc comments: `///`, `//!`, `/** */` and `/*! */`, a block comment's
      `*` decoration removed as rustdoc removes it;
    - the string of `#[doc = "..."]` and `#![doc = "..."]`, raw or not,
      with its escapes decoded, also under `cfg_attr`;
    - the file `doc = include_str!("...")` names (also through `std::` or
      `core::`), by a relative path from the `.rs` file's directory, with
      `..` allowed, that stays in the package directory of the member that
      holds the file. The path follows the rules of `#[path]` below (no
      `:`, no hidden or `target` component, no `\` or `~`, no escapes), and
      the file must be UTF-8, at most 8 MiB, not reached through a symbolic
      link, and not named like a secret, which `xtask` never opens
      (`AGENTS.md` rule 7). `ReadmeDoctests`' `../README.md` is such a path. A
      violation names the `.rs` file, the line and why.
    - Any other `doc =` value is a violation, as one the audit cannot read:
      a macro's `$x`, `concat!`, `env!`, `stringify!`, or `include_str!` of
      anything but a plain string literal. So is `doc` followed by `$` in an
      attribute, which a macro completes.
    - `doc = "..."` outside an attribute, as in the arguments of a macro
      that makes an attribute of them (`m!(doc = "...")` for `#[$m]`), is
      read as an item of its own.
    An item's pieces are those with only attributes between them, and an
    item's outer docs join the inner docs of the `mod name {` they precede.
    Each item is unindented as rustdoc unindents it, then read as CommonMark
    is, closely enough: every fenced block (three or more backticks or
    tildes, whatever its info string, `ignore`, `text` and `compile_fail`
    too) and every indented one is lexed with the audit's lexer, and each
    `unsafe` word in its code is a violation, on the line of the `.rs` file
    or of the included file and the line that includes it. Hidden `# `
    lines are code. Indented blocks are found as CommonMark finds them: four
    columns past the content of the list item they are in, never
    interrupting a paragraph, so a list item's continuation lines and a
    nested item's are prose. A fence ends with its list item or block
    quote. As rustdoc's parser reads them (ADR-0038): Markdown's structure
    sees only spaces and tabs (blank lines, list markers, headings,
    thematic breaks), and a closing fence is followed only by spaces; a doc
    string and an included file break lines at CR LF, CR and LF; an empty
    list item closes at a blank line; a setext underline (`=` or `-`) ends
    the paragraph above it; a footnote definition (`[^label]:`) is a
    container, as a list item is; and a block doc comment's decoration is
    removed as rustdoc removes it, its lines read as `str::lines` reads
    them. Inline code (`` `unsafe` ``) and plain prose are fine. Notes count
    the code blocks read.
- Fails closed on these ways of bringing in code it did not read:
  - `#[path = "..."]` or `include!(...)` (also in `cfg_attr`, as a raw
    identifier, or through `std::`), unless the argument is one plain or raw
    string literal without escapes, naming a relative `.rs` path inside the
    file's directory. No `:` anywhere. Each `/`-separated component is
    non-empty, doesn't start with `.`, doesn't end in `.` or a space, isn't
    `target` in any case, and has no `\` or `~`.
  - A crate root of a member of any workspace under the root (library,
    binary, test, example, bench or build script, as `cargo metadata
    --offline --no-deps` reports it) that is not a file the audit read, such
    as `[lib] path = "src/lib.txt"`. A workspace cargo can't describe
    offline is a violation.
  - A crate root of such a member, of any kind (build scripts included),
    that does not lie inside its package directory, both with links and
    `..` resolved, such as `[lib] path = "../../lib.rs"`. From outside, a
    plain `mod target;` could compile a directory the audit skips. The
    violation names the target, the crate root and the package directory.
  - A skipped linked worktree inside the package directory of a member of
    any workspace, since a plain `mod` could compile files from it.
  - A symbolic link (above), a file over 8 MiB, or a file that isn't UTF-8.
    A `.rs` file it cannot read stops the audit:
    `unsafe-audit: FAILED: <reason>`.
  - `crates/sys/src/lib.rs` or `crates/platform/src/lib.rs` not found,
    which means the root is wrong.
- Not covered: a workspace root's `target/` inside a member's package
  directory, as when one manifest holds both `[workspace]` and `[package]`.
  A crate root placed directly in that directory (`[lib] path = "lib.rs"`,
  or a `build.rs` beside the manifest) can reach `target/` through a plain
  `mod target;`, and the audit does not see those files. Cargobay's root
  manifest has no `[package]` today.
- Also not covered: unsafe attributes (`#[no_mangle]`, `#[export_name]`,
  `#[link_section]`) written without `unsafe`, as editions before 2024
  allow. Only the `unsafe_code` lint catches those. Members use edition
  2024 and `[lints] workspace = true`, and `cargo xtask crates` verifies
  both: each member inherits the workspace's edition, which the root must
  set to 2024, no target of a member sets an edition of its own, and each
  member inherits the workspace's lints, though no check reads what
  `[workspace.lints]` holds (ADR-0023, "`crates`" above).
- Also not covered: the `// SAFETY:` comments and `# Safety` sections of
  `unsafe` code in `sys`'s and `platform`'s own doc tests, such as
  `cargobay-sys`'s README example (M2.1). The audit reads the
  documentation of other crates only, and only for the keyword, and clippy
  does not lint doc tests either, so review keeps them (ADR-0036,
  ADR-0037).
- Also not covered: where the documentation reader is not rustdoc
  (ADR-0038 writes these down rather than model them). It has no HTML
  blocks, which end paragraphs and hide fence lines; it takes a block quote
  only at the start of a line, not inside a list item, lets list items
  opened in a quote outlive it, keeps a paragraph open into a quote that
  interrupts it, and expands a tab after `>` from the quote's content, not
  its true column; and it joins an item's outer docs only with the inner
  docs of the `mod name {` they precede, not of a fn, impl or trait, nor of
  the file of a `mod name;`. A doc attribute that a `macro_rules!` builds
  from `meta`, `ident` or `path` fragments is read only when its text is a
  `doc = "..."` pair. Each of these matters only with a macro that passes
  the doc test's own `unsafe` into braces or an item it writes, which the
  macro rule above fails; otherwise the attribute's `forbid` sees the
  `unsafe` the doc test writes.
- Also not covered: a pass-through macro exported from `sys` or
  `platform`, such as `k1`'s shape, which puts a `tt` or `ident` before
  braces or an item it writes but holds no `unsafe` itself. The two crates'
  exported-macro rule looks for `unsafe` in the macro, and ADR-0038 scopes
  the rule for that shape to the other crates, so such a macro is left to
  review (ADR-0038). The documentation reader still reads a doc test of
  another crate that calls one. Neither crate exports a macro today.
- Also not covered: a path package that is not a member of its workspace,
  such as one under a workspace root's `target/`, which the walk skips.
  Neither the walk nor the crate-root rules read it; `cargo xtask deps`
  fails such a package, and the audit relies on it (ADR-0037).
- Notes list the `unsafe` uses per crate (review any growth), the files
  scanned, the crate roots checked, how many of them are library crate
  roots that must forbid `unsafe` in doc tests, and how many code blocks
  of documentation were read for `unsafe`.
- It does not check where `#[cfg(target_os)]` appears (`AGENTS.md` rule 5).
  No check does.

**`headers`**

- Source files, found as "Files searched" says: a Rust file (`.rs`), a
  shell script (`.sh`), a workflow (`.yml` or `.yaml` directly in
  `.github/workflows/`, where GitHub reads them), and an HTML (`.html`),
  CSS (`.css`) or JavaScript (`.js`) file, such as the demo page's in
  `site/` (ADR-0030, M0.14), the extension in any case. Configuration
  and data carry no header (ADR-0021): TOML, Markdown, JSON and JSONC
  (`docs/features.jsonc` among them), other YAML (`dependabot.yml`, the
  issue forms, YAML in a folder below `.github/workflows/`), test vectors,
  the Unicode data, `LICENSE` and `NOTICE`, and plain text that is served
  as it is, such as `site/llms.txt`.
- Each starts with the 13 lines of `LICENSE`'s appendix from its copyright
  line, word for word: `// ` before each in Rust and JavaScript, `# ` in
  scripts and workflows, and `//` or `#` alone on an empty one. In HTML
  and CSS they are one comment, as in Nadir's check: a line `<!--` (HTML)
  or `/*` (CSS), the 13 lines each indented by two spaces (an empty one
  left empty), then a line `-->` or `*/`. A blank line follows, unless the
  file ends there. The header starts on line 1, or on line 2 after a
  script's `#!` line or an HTML file's doctype (a first line that starts
  `<!doctype`, in any case). One leading UTF-8 byte-order mark is
  skipped, as `deps` skips one. CR LF line endings, as a Windows checkout
  may have, are accepted; lone CR ones are not. Only those first lines of
  a file are read as lines.
- A violation names the first line that is wrong and what it should be,
  never what it holds: `<file>:<line>: expected `<text>`, line N of the
  Apache-2.0 header in `LICENSE`'s appendix`; in HTML and CSS,
  `<file>:<line>: expected `<!--`, the comment that holds the Apache-2.0
  header` or `<file>:<line>: expected `-->`, the end of the comment that
  holds the Apache-2.0 header` (`/*` and `*/` in CSS); or
  `<file>:<line>: expected a blank line after the Apache-2.0 header`. A
  file over 8 MiB and a file that isn't UTF-8 are violations too, and so
  is every symbolic link (above). A file it cannot read stops the check: `headers: FAILED:
  <reason>`.
- Exempt by path (`EXEMPT` in `xtask/src/headers.rs`, ADR-0021):
  `crates/text/src/pos/grapheme/tables.rs` and
  `crates/regex/src/unicode/tables.rs`, which `ucd` generates and which
  keep the Unicode data's notice instead (ADR-0018, ADR-0084).
- Notes give the number of files whose header was checked (not those too
  large or not UTF-8) and the exempt files found, each with its reason.
- A unit test compares its header with `LICENSE`'s appendix, so a change
  to either fails until the other matches.
- Not covered: a new kind of source file (another extension) is unchecked
  until `kind` in `xtask/src/headers.rs` knows it. The third-party notices
  kept beside other material, such as the IETF Trust's for the RFC 8259
  examples in `crates/codec/tests/json.rs`, are not checked.

**`workflows`**

- Ported from Nadir's check (Nadir's ADR-0032). The rules are ADR-0022's,
  against the table `WORKFLOWS` in `xtask/src/workflows.rs`, whose rows
  "CI (GitHub Actions)" below lists. A workflow is matched to its row by
  its exact file name, so `CI.yml` has none. `pages.yml`'s row is
  ADR-0030's (M0.14), and `release.yml`'s ADR-0076's; M14.4 adds the
  release's packages for each OS to that file.
- The workflows are the `.yml` and `.yaml` files directly in
  `.github/workflows/`, the extension in any case, as `headers` finds them.
  A folder there, and a file with another extension, is not one: GitHub
  reads neither. The check reads only that directory; the links elsewhere
  are reported by `deps`, `unsafe-audit` and `headers`.
- Symbolic links are neither followed nor resolved, as in "Files searched"
  above. `.github` and `.github/workflows` must each be a real directory,
  checked shallowest first; and every link directly in `.github/workflows/`,
  whatever its name and wherever it leads, is a violation and is not read.
  So is an entry named like a workflow that is neither a file, a folder
  nor a link (a FIFO, say), which is not opened.
- Nothing to check fails, as `deps` fails on a tree with no `Cargo.toml`.
  `.github/workflows` missing (the violation asks whether the root is
  right), not a directory, reached through a link, or holding no workflow
  is a violation. So a check of the wrong directory never passes, and
  `xtask`'s own fixture repositories carry a `ci.yml` and a `codeql.yml`
  that keep the rules.
- Each workflow is read whole, within 1 MiB, and must be UTF-8; otherwise
  it is a violation and is not checked. A leading byte-order mark is
  skipped. Lines end at LF or CR LF. Any other line break, which a YAML
  reader also ends a line at (a lone CR, at the end of the file too; and,
  as GitHub's YAML 1.1 reader does, NEL, U+2028 and U+2029), is a
  violation naming its line, and the file is checked no further. A
  workflow it cannot read stops the check: `workflows: FAILED: <reason>`.
- It reads lines, not YAML (ADR-0022). A comment, from a `#` at a line's
  start or after a space or a tab, is left out. A key is found by its
  column, after a list item's dash, and read as YAML ends a plain implicit
  key: the text before the first `:` followed by a space, a tab or the
  line's end (or, for a quoted key, the `:` after its closing quote),
  trimmed, without one pair of matching quotes. So `uses :`, `uses\t:`,
  `"uses":` and `'permissions':` are the keys `uses` and `permissions`.
  The keys it reads by name are `on`, `jobs`, `permissions`, `uses`,
  `with` and `persist-credentials`.
- Where the lines would not say what YAML says, it fails closed. Beyond
  ADR-0022's words:
  - a local action (`./…`) fails like any other its row does not name,
    since the check does not read its steps (Nadir's check passes one);
  - a `uses:` with no action on its line fails;
  - in a job's `permissions:`, a level that is not `read`, `write` or
    `none` once unquoted fails, and so does a `write` in a `permissions:`
    block that is in no job; an empty top-level block fails;
  - a job is found at whatever indentation the file gives its jobs;
  - `persist-credentials: false` counts only as an input of the checkout
    step's `with:`, not in its `env:` or inside another input's value. A
    step starts at the nearest line above its `uses:` that is indented less
    than its keys (not a blank or comment line), so a step whose dash is
    alone on its line (`-`, `- # note`) is not given the step before's
    input; a `uses: actions/checkout` in no step fails. The step must have
    one `with:` and one `persist-credentials` input, reading `false` with
    no more-indented line going on with it: a YAML reader keeps the last of
    two equal keys, and GitHub rejects a workflow that has two;
  - the text `pull_request_target` fails wherever it is on a line before
    its comment, even in a string. A top-level key that is quoted or holds
    a `\` fails, since it could be `on`. In the top-level `on:` section, up
    to the next top-level key, a line whose text (its comment left out, as
    YAML reads one) holds a `\` fails, since an escape could spell the
    event, and so does a line on which a ` #` falls inside a quoted value,
    which this check would read as the start of a comment. A comment that
    names the event, there or elsewhere, is only words;
  - a quoted value, single or double, that does not end on its own line
    fails, since its next lines would be read as keys (`''` and `\"` are
    escapes, and the quote is looked for in the raw line, ` #` included).
    So does a flow collection (`[…]`, `{…}`) that does not end on its line;
  - a mapping written in flow style fails: `{…}` other than `{}`, and
    `key: value` (or `"key":value`) inside `[…]`. A flow sequence of
    scalars, such as `[main]`, is read;
  - an alias or anchor as a value fails: `key: *name`, `key: &name`,
    `- *name`, `<<: *name`, a value on the line after its key, and one
    inside `[…]`. YAML would copy a job, say, without the check crediting
    its permissions to it;
  - a tag (`!…`) or an anchor before one of the keys it reads, an explicit
    key (`? `), and a double-quoted key with an escape (`"u\x73es":`)
    fail;
  - a YAML document marker or directive fails (`---` after the document
    has started, `...`, `%YAML`); one `---` before the document starts it.
  These look at a node's start only, so the text of a `run:` script
  (`exec 2>&1`, `>&2`, `*[!0-9a-f]*`, `tr -d ' \n'`) passes. A script line
  that looks like one of them where a node starts, such as `key: *name`,
  fails.
- A violation names the file, and the line where it has one. What it
  quotes from the workflow is escaped like every line `xtask` prints
  ("Control characters in output" above). Notes give the number of
  workflows checked.
- Not read, but failed: a `uses:` or a `permissions:` key in a flow
  mapping (`- { uses: … }`, `job: { permissions: write-all }`), a value of
  either written as a block scalar (`uses: >-`, `permissions: |`), and the
  forms above. Text that looks like a key inside a block scalar, such as
  `uses:` in a `run:` script, is read as one, so it fails rather than
  passes.
- Not covered: the check is not a YAML parser, and a form that a YAML
  reader accepts beyond those above, and that this check reads otherwise,
  would not be seen; ADR-0022 accepts that cost of reading lines
  (`.claude/rules/ci-workflows.md` → "One key a line"). Nor are the steps
  of a local or composite action; whether each row's workflow exists,
  which a unit test checks for the real repository; and races, as in
  "Files searched".

**`ucd`**

- Inputs: the five files in `crates/text/ucd/18.0.0/` (ADR-0018). They are
  `GraphemeBreakProperty.txt`, `emoji-data.txt`,
  `DerivedCoreProperties.txt`, `GraphemeBreakTest.txt` (read only by
  `cargobay-text`'s tests) and `license.txt`, each pinned by its SHA-256 in
  `xtask/src/ucd.rs`. Before anything is parsed, each must be a regular
  file (a symbolic link is never followed), at most 4 MiB, UTF-8, and match
  its pin. Otherwise it is a violation, and nothing is parsed or written.
  `.gitattributes` keeps git from converting their line endings, which
  would break the pins.
- It packs three properties into one byte per code point, using the
  constants of `class` in `crates/text/src/pos/grapheme.rs`:
  - `Grapheme_Cluster_Break` in bits 0–3;
  - `Indic_Conjunct_Break`, from the `InCB` lines, in bits 4–5;
  - `Extended_Pictographic` in bit 6.
- Each file's first line and its `@missing` default (for `emoji-data.txt`,
  its `# Version:` line) must be the expected ones, and every data line
  must parse. No code point may get one property twice. Each
  `# Total code points: N` line must count the code points kept since the
  previous one, unless none were. Two more things are errors, because the
  grapheme engine relies on them: a code point that is both ZWJ and
  Extended_Pictographic, and a U+000A or U+000D that is not exactly LF or
  CR.
- Output: `crates/text/src/pos/grapheme/tables.rs`. It holds a header
  naming the three sources, their SHA-256s and the Unicode license, then
  `UNICODE_VERSION`, then the sorted ranges of code points whose
  properties are not all defaults, one per line. It has LF line endings
  and the same bytes on every run and OS.
- Without `--check`, it writes the file only when it differs: to a new
  `tables.rs.tmp` beside it (a leftover one is removed first), which is
  then renamed over it. A linked or non-regular output is a violation and is
  not replaced. With `--check` (the `ci` step), a missing, linked or
  different output is a violation that names the first different line.
- Directories: each directory below the repository root on the way to the
  inputs or the output must be a real directory. That is `crates`,
  `crates/text`, `crates/text/ucd`, `crates/text/ucd/18.0.0`,
  `crates/text/src`, `crates/text/src/pos` and
  `crates/text/src/pos/grapheme`. They are checked shallowest first,
  before anything is read.
  - A link is the violation `<dir> is a symbolic link, which ucd does not
    follow`; anything else that is not a directory is `<dir> is not a
    directory`. Either is reported once and stops the run.
  - Without `--check`, the output's directories are checked again just
    before writing. A missing one is made one level at a time, and each is
    checked again once made.
- A second set, `cargobay-regex`'s (ADR-0084, `xtask/src/ucd/regex.rs`),
  is checked and written the same way, after the first, and a violation of
  one does not stop the other:
  - Inputs: `DerivedGeneralCategory.txt`, `Scripts.txt`,
    `ScriptExtensions.txt`, `CaseFolding.txt`, `PropertyValueAliases.txt`
    and `license.txt` in `crates/regex/ucd/18.0.0/`, each pinned.
  - Each file's first line and `@missing` default must be the expected
    ones, every data line must parse and name known values, no code point
    may get one property twice, and each `# Total code points:` line must
    count. A name, matched loosely, may not name both a category and a
    script, and a value a code point folds to may not fold again.
  - Output: `crates/regex/src/unicode/tables.rs`: the names of the
    general categories and their groups, and of the scripts; sorted ranges
    of each code point's general category, its script, and its script
    extensions where they differ from its script; and the case orbits of
    the `C` and `S` lines of `CaseFolding.txt`. Its directories, `crates/regex`,
    `crates/regex/ucd`, `crates/regex/ucd/18.0.0`, `crates/regex/src` and
    `crates/regex/src/unicode`, are checked as the first set's are.
- It opens no sockets and starts no process. Its parsers are not fuzz
  targets, because their inputs are pinned (ADR-0018).
- Not covered:
  - Races. std has no `openat`, so a directory swapped for a link between
    the check and the open is followed. A link committed to the repository
    cannot race.
  - Hard links are not detected.

**`ci`**

- Runs, in this order: `deps`, `cargo fmt --all -- --check`, `cargo clippy
  --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  `golden` (without `--bless`, ADR-0044), `layers`, `crates`, `features`,
  `unsafe-audit`, `headers`, `workflows`, `ucd` (as `ucd --check`),
  `theme`. Each step
  starts with a `== <step>: ...` heading; the cargo steps print cargo's own
  output. `cargo xtask site` runs the same steps, in-process, for the demo
  page ("Demo page", below).
- It keeps going after a failure, so one run reports every problem, with
  one exception. Once `deps` has failed or could not run, clippy, test and
  `golden` are not run, because they would build and run the code `deps`
  rejected
  (build scripts, proc macros, tests). `fmt` only reads source, so it still
  runs. `layers`, `crates`, `features`, `unsafe-audit`, `headers`,
  `workflows`, `ucd` and `theme` are not gates, and run after clippy, test and
  `golden`. So code that `deps` accepts but they reject,
  such as a vendored crate that cargo made a member, is still compiled, and
  its build scripts and tests run, before they report it.
- The cargo steps are cargo children like the others: offline, with
  standard input closed. The test step's output passes through `xtask` as
  it arrives, so by default cargo and libtest print it without colour, and
  the two streams may interleave differently.
- A line of the test step's output, on either stream, that starts with
  `SKIPPED:` (after any indentation) is a skipped test. After the step each
  reason is printed as `skipped: <reason>` (up to 1000; the rest are
  counted), and the step line reads `test: ok (2 SKIPPED)` or `test:
  FAILED (1 violation; 2 SKIPPED)`. A skip does not fail `ci`; it is listed
  and counted, not passed. A test reports one by writing it straight to
  `std::io::stderr()`: libtest captures `println!`/`eprintln!` from a
  passing test, so `ci` never sees those. A write straight to
  `std::io::stdout()` is seen too, but libtest writes its own lines there,
  so such a write should start with a newline. Prefer standard error.
- It ends with a summary: each step's result and time (the test row with
  its `(N SKIPPED)`), "not run (deps failed)" where that applies, and
  `tools` as "not yet implemented". The last line is `ci: ok: N of N
  steps passed` or `ci: FAILED: M of N steps failed: <steps>`, then
  `; not run: <steps>` if any, and `; not yet implemented: tools` while
  that is pending. After skips, `(1 test SKIPPED)`, `(2 tests SKIPPED)`
  and so on follow `ok` or `FAILED`, as in `ci: ok (2 tests SKIPPED): 13
  of 13 steps passed; not yet implemented: tools`.
  Scripts should rely on the exit status, which is 0 only if every step
  passed.

## CI (GitHub Actions)

- `.github/workflows/ci.yml`: matrix Linux, macOS, Windows; `permissions:
  contents: read`; actions pinned by full commit SHA with the tag in a
  comment; cache keyed on the lockfile and toolchain; installs the
  toolchain and runs `cargo xtask ci`, on Linux under `xvfb-run -a` with
  `CARGOBAY_IT_X11=1`, so that the gate runs the window tests, on the
  runner image's own `xvfb`, which depends on `xauth` and brings
  `libX11` (ADR-0041); then, on Linux only, `cargo xtask fuzz-smoke
  --secs 30` (30 s per target; it runs only if the gate passed), all
  three with workflow commands paused (below). macOS and Windows build
  none of `platform`'s window tests yet (they are in its Linux backend),
  so their gate neither runs nor skips them; `gui`'s (M2.6) and the
  binary's (M3.8), which every system builds, print `SKIPPED:` there,
  since nothing sets `CARGOBAY_IT_X11`.
- **Workflow commands are paused** (M0.11) in the toolchain step, whose
  rustup reads `rust-toolchain.toml` and can quote it, and in the gate's
  and the fuzz-smoke steps, which run the repository's code; and so in
  `pages.yml`'s toolchain step and the step that reads the commit with
  `git log` and runs `cargo xtask site` ("Demo page", below), and in
  every step of `release.yml` but its checkouts ("Releases", below). Each step
  makes a token from 16 random bytes, and fails before running anything
  if that is not 32 lowercase hex digits. It joins its
  stderr to stdout (`exec 2>&1`), prints `::stop-commands::<token>`, runs
  its commands, then prints `::<token>::`. In between, the runner acts on
  no workflow command they print, whether `::warning::`, `::add-mask::` or
  `##[error]` (actions/runner v2.338.2,
  `ActionCommandManager.TryProcessCommand`).
  - Stderr joins stdout, bash's own messages included, because the runner
    reads the two pipes on separate tasks and handles each batch's stderr
    lines first (`src/Runner.Sdk/ProcessInvoker.cs`). Apart, a line on
    stderr could be handled before the stop line or after the resume.
  - Only the token resumes them: `::<token>::` at a line's start, after
    any whitespace, or `##[<token>]` at a line's first `##[`, in any case.
    So each step makes its own, in a shell variable it unsets first and
    never exports, and the workflow's text never holds it. The runner masks
    it in the log, as it does any token over 6 characters.
  - A pause ends with its step, so a step that fails needs no resume. Each
    step gets its own handler (`src/Runner.Worker/ActionRunner.cs`), and
    each handler its own command manager (`Handlers/Handler.cs`, through
    `HostContext.CreateService`, which makes a new one on every call).
  - Not covered:
    - A paused line still goes to the log as printed, and the runner
      writes its own groups and messages as lines with the same prefixes.
      So in GitHub's log view a line starting `##[group]` or `##[endgroup]`
      may fold the lines after it, and one starting `##[error]` or
      `##[warning]` may look like the runner's (not checked against the
      viewer), though no annotation, mask or other command follows. The
      runner escapes only `##[start-action` and `##[end-action`
      (`Handlers/OutputManager.cs`).
    - Output from a process that outlives its step's commands can arrive
      after the resume, and is not paused.
    - The pause keeps text from acting as a command. It does not contain
      the code the gate, the fuzz-smoke step and `pages.yml`'s build step
      build and test, or a
      `path` toolchain that `rust-toolchain.toml` names, which run as the
      job. That code can
      write the files the runner reads after a step, even one that failed
      (`ActionRunner.cs`, in a `finally`): `$GITHUB_ENV` and `$GITHUB_PATH`
      reach the later steps, the actions' post steps among them, and
      `$GITHUB_OUTPUT` and `$GITHUB_STEP_SUMMARY` the step's outputs and
      the job's summary. And it can
      read the token from its parent shell: GitHub's hosted runners give
      the job passwordless `sudo` on Linux and macOS, and run it as an
      administrator on Windows (GitHub's docs, "GitHub-hosted runners" →
      "Administrative privileges").
- **Supply chain of CI itself** (ADR-0022, ADR-0030): each workflow uses
  only the actions its row allows (`ci.yml`: `actions/checkout`,
  `actions/cache`; `codeql.yml`: `actions/checkout`,
  `github/codeql-action/init` and `analyze`; `pages.yml`:
  `actions/checkout`, `actions/cache`, `actions/upload-pages-artifact` and
  `actions/deploy-pages`; `release.yml`: `actions/checkout`), each pinned
  by full commit SHA with its tag in a comment; top-level permissions are `{}` or `contents: read`, and only
  two jobs may write: CodeQL's analysis job, to `security-events`, and
  `pages.yml`'s deploy job, to `pages` and `id-token`; no
  `pull_request_target`; every checkout sets `persist-credentials: false`.
  A job may still be granted a read, such as `pages.yml`'s and
  `release.yml`'s gates' `actions: read`. `cargo xtask workflows`
  checks this in `ci` ("`workflows`" above). `codeql.yml`'s pins, and how
  they were looked up, are in roadmap M0.8's note; `ci.yml`'s
  (`actions/checkout`, `actions/cache`) are in M0.4's; `pages.yml`'s are
  in M0.14's; `release.yml` uses `ci.yml`'s pin of `actions/checkout`.
- **Code scanning** (`.github/workflows/codeql.yml`, ADR-0022): CodeQL
  scans `rust` and `actions` (the workflows) with `build-mode: none` and the
  `security-extended` queries, on pushes to `main`, on pull requests,
  weekly (Saturday, 09:35 UTC) and by hand. The token's top-level
  permissions are `{}`; its job, `analyze`, gets `contents: read` and
  `security-events: write`, to upload its results. The checkout sets
  `persist-credentials: false`, and there are no `run:` steps.
  - `build-mode: none` means no build step, not no cargo. In the analyze
    step, which holds that token, the Rust extractor of CodeQL CLI 2.27.3
    (the one codeql-action v4.39.1 pins) loads the workspace through
    rust-analyzer's project model (`ra_ap_*` 0.0.357): `cargo metadata`,
    with `--no-deps` and then in full, and, with no build-script command
    configured, `cargo check --workspace --keep-going` with
    `--compile-time-deps --all-targets` on cargo 1.89 and later, which
    compiles and runs build scripts and compiles proc macros (with their
    dependencies). Cargobay has no build script, proc macro or
    dependency, so that compiles nothing today. The job sets
    `CARGO_NET_OFFLINE`, as `ci.yml` does, so a registry or git
    dependency fails there instead of being fetched and built. Established
    from codeql's `rust/extractor/src/config.rs` at `codeql-cli/v2.27.3`,
    `ra_ap_project_model` 0.0.357 (`build_dependencies.rs`,
    `cargo_workspace.rs`), cargo's documentation of `--compile-time-deps`,
    and the 2026-11-02 run's log, which shows no build-script command, the
    toolchain `rust-toolchain.toml` pins, and 89 of 89 files extracted. That
    log does not show the cargo command lines.
  - CodeQL's `actions` queries catch, among others, injection, untrusted
    checkouts, cache and artifact poisoning, unpinned actions of owners
    other than `actions`, `github` and `advanced-security`, and a job with
    no `permissions:` block. GitHub's own actions pinned by tag, and
    `write` grants, are caught only by `cargo xtask workflows`.
  - It has `ci.yml`'s concurrency rule: a newer run for the same pull
    request, or the same branch, cancels the older one, so on `main` the
    pushes and the weekly run share a group.
- **Dependabot** (`.github/dependabot.yml`, ADR-0022) updates the actions'
  pins and tag comments: `github-actions` only, weekly, for releases at
  least 7 days old (`cooldown`), with the week's updates in one pull
  request whose commits start `ci`. It has no `cargo` entry.
- **Releases** (`.github/workflows/release.yml`, ADR-0076): a pushed
  `v<version>` tag publishes the 23 crates crates.io gets, once a gate
  finds the tag names the workspace's version, is on `main` and passed
  CI. `docs/05-release.md` → "Crate releases" specifies it, with the one
  secret, `CARGO_REGISTRY_TOKEN`, in the `crates-io` environment. The
  crates are packaged and built in a job with no secret, and only
  `cargo publish --no-verify`, which builds nothing, gets the token. No
  job writes. Its steps pause workflow commands as `ci.yml`'s do, and no
  value read from the checkout goes to `$GITHUB_OUTPUT`: the crates job
  takes the version from the tag. `cargo publish` is the one cargo command in CI
  that uses the network; every other runs offline.
- **Demo page** (`.github/workflows/pages.yml`, ADR-0030, M0.14), a site
  of nine pages since ADR-0080 (a home page and four sections, in the
  shape of Nadir's site):
  publishes <https://jabbott.dev/Cargobay/> through GitHub Pages, whose
  source must be "GitHub Actions" in the repository's settings. Until the
  user switches it, Pages' Jekyll build serves the root `README.md` there
  (`build_type` `legacy`, from `main`, `/`). Nadir's demo site
  (<https://jabbott.dev/Nadir/>, its ADR-0029 and ADR-0088) is the model.
  1. **When.** It runs after CI succeeds on a push to
     `jabbott-iii/Cargobay`'s `main` (`workflow_run`), or by hand from
     `main`. A first job, `gate`, which waits for nothing, stops there if
     `main` has moved past the commit: that commit's own run publishes, so
     the site never goes back to an older commit. A run by hand also stops
     there unless CI has a successful run of a push of that commit to
     `main` (`actions: read`). A run from a fork or a pull request never
     gets past it. Only then does a run join the queues below, so a run
     that will not publish never displaces one that will.
     - The build and the deploy each have a queue of their own: one runs
       at a time, and one that waits is replaced by the next one let
       through, a newer commit's. The build checks `main` again when it
       starts, since it may have waited.
     - The build and the deploy run only in the attempt whose gate let
       them through: a re-run of only the failed jobs, which keeps the
       gate's old answer, skips them. "Re-run all jobs", which asks the
       gate again, or a run by hand is how to retry. Each attempt uploads
       an artifact of its own, `github-pages-<attempt>`, since an artifact
       belongs to the whole run and `actions/deploy-pages` refuses two of
       one name (Nadir's ADR-0029).
     - When the newest commit fails CI, the site waits for the next one
       that passes.
  2. **The build**, on `ubuntu-latest` with `contents: read` and
     `CARGO_NET_OFFLINE: "true"`, checks out the commit CI passed, with
     `persist-credentials: false`. It takes the event's own commit
     (`github.sha`), with no `ref` from the gate's output, which CodeQL's
     untrusted-checkout and cache-poisoning queries read as untrusted. The
     gate lets a run through only when the event's commit is the one CI
     passed, and skips it otherwise, as when `main` moved and was forced
     back while the event was made: a re-run keeps the event's commit, so
     a run by hand publishes then. The build step also refuses a checkout
     that is not the gate's commit. The build installs the
     pinned toolchain with rustup, and restores its cache, which only
     `main`'s runs write: a run on the default branch restores no pull
     request's cache (GitHub's docs, "Dependency caching"). Then one
     step, with workflow commands
     paused (above), reads the checked-out commit's hash (`%H`), committer
     date (`%cs`) and subject (`%s`) with `git log -1`, and runs `cargo
     xtask site` with them in `CARGOBAY_SITE_COMMIT`, `CARGOBAY_SITE_DATE`
     and `CARGOBAY_SITE_SUBJECT`, set for that command alone. They never go
     through `$GITHUB_ENV` or `$GITHUB_OUTPUT`, where a subject could reach
     later steps. `actions/upload-pages-artifact` uploads `target/site`.
  3. **The deploy**, the only job with `pages: write` and `id-token:
     write`, publishes the artifact with `actions/deploy-pages`. It checks
     nothing out and runs none of the repository's code.

  **`cargo xtask site [--out DIR]`** builds the site into `target/site`,
  or `DIR`, made absolute as `--root` is. `DIR` must be new, empty, or
  made by an earlier run, which leaves the mark `.cargobay-site`, and a
  run removes only the files an earlier one wrote (Nadir's `MARK` and
  `WRITTEN`), so `--out` can never empty a directory of anything else.
  It writes each page as `<folder>/index.html`, such as
  `features/index.html`, and beside the home page `sitemap.xml`,
  `llms.txt`, `cargobay.css`, `cargobay.js`, `diagrams.css` and
  `favicon.svg`. A directory (not a link) at the name of a file it
  writes, or a file or a link at the name of a folder it makes, is not
  its own: `site` fails, naming it, before anything runs, and removes
  nothing. It checks the folders before the files, so it never looks at
  a file through a link, and makes a folder only where nothing or a
  folder stands. A link at a file's name is removed as a link, never
  followed. It runs no program but `cargo` and makes no network calls;
  the pages load jabbott.dev's files when they are viewed. In order:
  1. It checks `docs/features.jsonc` as `features` does ("`features`"
     above).
  2. It reads the roadmap's milestones, their goals, tasks and `⏳ needs`
     lines, and its backlog; draws every diagram of the five files of
     `diagrams/` the Architecture pages show, failing on Mermaid the
     renderer does not read, with the file and the line; and fills every
     page and `llms.txt` with placeholder values, so that a template or a
     diagram that fails stops the build before the gate's minutes are
     spent.
  3. It runs the gate in-process: the steps of `ci`, in its order, with
     the same rules and output. It records each step's verdict and time,
     and the tests passed, failed and ignored, summed from libtest's `test
     result:` lines, and the `SKIPPED:` lines, counted as `ci` counts
     them. It keeps no other line of the output.
  4. It runs each example Demos and Plans shows, `cargo run --quiet -p <package>
     --example <name>` (a cargo child as above), and keeps its standard
     output: `cargobay-codec`'s `formats`
     (`crates/codec/examples/formats.rs`) and `cargobay-text`'s `editing`
     (`crates/text/examples/editing.rs`). An example runs on fixed inputs
     written in its source and prints only what follows from them, never
     the time, an absolute path or anything else of the machine or the
     environment, so its tab says the same wherever the site is built. An exit
     status other than 0, or output that is not UTF-8, fails the build.
  5. It fills each page, its body from `site/pages/` inside
     `site/layout.html`, and `site/llms.txt`, whose placeholders are names
     in double braces, each defined in the comment at the top of the file
     that holds it; writes `sitemap.xml`; and copies `site/cargobay.css`,
     `site/cargobay.js`, `site/diagrams.css` and `site/favicon.svg` beside
     the home page. Every value filled into the HTML is escaped for HTML,
     and the structured data cannot end its script; into `llms.txt`, its
     control characters are escaped as `xtask`'s messages escape them
     ("Control characters in output", above).

  If any of these fails, `site` fails and writes nothing, so the site
  from an earlier run stays as it was.

  **The commit's facts.** `xtask` starts only `cargo` (ADR-0017), so the
  workflow reads them with `git` and passes them in:

  | Variable | Holds | Valid |
  | :- | :- | :- |
  | `CARGOBAY_SITE_COMMIT` | The commit's hash | 40 lowercase hex digits |
  | `CARGOBAY_SITE_DATE` | Its committer date | `YYYY-MM-DD` |
  | `CARGOBAY_SITE_SUBJECT` | Its subject line | One line, at most 200 characters once trimmed, no control characters (nor line or paragraph separators or bidirectional controls) |

  All three are set, or none is. One or two, or a value that is not
  valid, fails `site`, naming the variable and never showing the value
  unescaped. With none, a local build, `site` reads HEAD's hash from
  `.git` itself: `.git/HEAD`, then the loose ref it names or the ref's
  line in `packed-refs`, without following a link and without running
  `git`. The site then shows the hash, and no date or subject: no page
  gives a `dateModified`, nor the sitemap a `<lastmod>`. The gate,
  the examples, the features and the counts are the working tree's, which
  may hold changes HEAD does not, so where a published site gives the
  subject, a local one says "A local build of the working tree at HEAD; it
  may hold changes HEAD does not.", and `llms.txt` says the same. It names
  who ran the gate and the examples as "a local build of the working
  tree", and marks the features from the ticks "at this build", not at the
  hash. Where HEAD cannot be read that way, as in a linked worktree, whose
  `.git` is a file, the site names the commit unknown and says "A local
  build of the working tree; its HEAD could not be read from `.git`.",
  and `site` prints why (ADR-0030). A blank subject, as `git commit
  --allow-empty-message` makes, is shown as "a commit with no subject".

  **The pages** (ADR-0080; `xtask/src/site/pages.rs` lists them, each
  with its title, description and body):
  - **Home** (`/Cargobay/`): what Cargobay is, the build's facts, and a
    tile for each section below, with what it holds.
  - **Features** (`features/`): the features from `docs/features.jsonc`
    by area, each marked shipped, in progress or planned by the roadmap's
    ticks, with links to its tasks, and filters by words and by status.
  - **Demos and Plans** (`demos-and-plans/`): a panel of three tabs, the
    gate (each step, its verdict and time, and the counts, the skips
    apart from the passes; a line saying where and by whom it ran, from
    `{{platform}}` and `{{runner}}`, which in a published site name the
    Pages job's Linux runner; and the caption's own sentence that the
    site is published only from a commit of `main` that passed CI on
    Linux, macOS and Windows) and what each example printed; the build's
    facts; then the roadmap, every milestone with its goal and every task
    with its state (done, to do, or written and waiting for what its
    `⏳ needs` lines name), and the backlog with each trigger.
  - **Instructions** (`instructions/`): a guide to building and running
    Cargobay on Linux, written by hand in `site/pages/instructions.html`.
    No check compares it with the code, so a change to `cargo cb`, the
    shell's shortcuts, settings or keymaps updates it too.
  - **Architecture** (`architecture/` and `components/`, `classes/`,
    `sequences/` and `data-flow-and-state/` below it): one page for each
    of `diagrams/c4-architecture.md`, `component-diagrams.md`,
    `class-diagrams.md`, `sequence-diagrams.md` and
    `data-flow-and-state.md`, its prose turned into HTML by
    `xtask/src/site/markdown.rs` and each diagram drawn as inline SVG by
    `xtask/src/site/diagram.rs`, ported from Nadir's. Each SVG has a
    title and a description of what it draws, and `site/diagrams.css`
    styles them. `cargo test -p xtask` draws every diagram of those
    files, so the gate fails on one the renderer cannot draw.

  Each page has its own title (60 characters at most) and description
  (160 at most), which a test checks, its canonical address, Open Graph
  and Twitter cards, breadcrumbs below the home page, and one JSON-LD
  graph of the site, its author, Cargobay's source and the page.
  `sitemap.xml` lists the nine pages, each with the commit's date when
  the workflow gives one. `site/llms.txt` says what the pages say in
  plain text for language models, served as it is. Every page loads
  jabbott.dev's own stylesheet
  (`https://jabbott.dev/assets/css/style.css`) and script
  (`https://jabbott.dev/assets/js/site.js`) and Google Fonts as that site
  does, which give it jabbott.dev's backdrop, tiles and theme button, so a
  change to that site's markup may need `site/layout.html` to follow. Its
  header and footer are Cargobay's own, in Nadir's shape.
  `site/cargobay.css` adds the site's own components with that site's
  tokens, in its dark and light themes, and `site/cargobay.js` its own
  behavior: the tabs, the features' filters, and opening the milestone a
  link names. jabbott.dev's Deployments menu finds the site from GitHub by
  itself.

  **What it publishes.** Everything on the site is public. The gate's tab
  holds no line that cargo or a test printed, so a path, a user name or a
  value printed during the gate is never published, and the examples
  print only what their fixed inputs give. The subject is the one text
  from outside the code: checked, then escaped. Visitors' browsers fetch
  jabbott.dev's stylesheet and script and Google's fonts, with no
  integrity hashes, since the page follows the live files.

  Not covered: `cargo test` builds the examples but does not run them, so
  one that fails when run fails only the Pages build, after CI passed;
  and the build runs the gate a second time, on one OS, so the page shows
  that run's times and counts, not CI's.
- Goldens run on every CI runner, as a step of the gate (ADR-0044): the
  CPU rasterizer is deterministic, so the scenes share references. Scenes
  specific to an OS wait for the per-OS references of M11/M12.
- Nightly (later): real-tool jobs. Android on Linux (SDK installed by
  Cargobay's own `toolchain` code, licenses accepted by a human-reviewed
  workflow input), iOS on macOS runners with Xcode.

## Unsafe and FFI review checklist

Use for every change to `sys` or `platform` (the `security-reviewer` agent
runs it).

1. Declarations live only in `sys`, each citing a header or doc URL.
   Each `unsafe` block and declaration is needed: neither `std` nor a
   first-party crate without `unsafe` code does the job without losing
   behavior, and a function that takes no pointer and no file descriptor
   is declared `safe` (ADR-0074).
2. Every `#[repr(C)]` type has `size_of`/`align_of` asserts per target.
3. One unsafe operation per `unsafe` block, each with `// SAFETY:`.
4. Every `pub unsafe fn` has a `# Safety` section.
5. Ownership of every returned pointer is documented and wrapped in RAII.
6. Every return code is checked and converted to a typed error.
7. Objective-C calls go through `msg_send!` with the exact signature.
8. Signal handlers do only async-signal-safe work (write to a self-pipe).
9. Child processes are spawned with an argv vector, never through a shell.
10. If a check can only run on another OS, the summary says which.
