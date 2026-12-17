# UML sequence diagrams

These diagrams follow Cargobay's flows through time: who calls whom, in
what order, and what comes back. Sections 1 to 7 are read from the code:
`cargo xtask ci` and its `golden` step, `cargo xtask fuzz-smoke` and its
engine, and loading,
saving, editing and undoing text in `cargobay-text`, with a buffer's save
in `cargobay-workspace`, which looks before it renames (6.2), and so are 8.2 to
8.4, the main loop to the first frame, with the settings of 8.1, and the
workers that open a folder, and so is section 14, a tooltip's delay,
which the shell times. Section 9, a keystroke to pixels, is read from the
code too, but for the work an edit is to send off to the syntax worker,
a language server and an agent. Sections 10 to 13 are the flows the specs
plan, from an LSP request to signing an Android package; most of their
code does not exist yet, and what does is marked (built).

Drawn from the code and docs as of roadmap task M3.4 (2026-11-22, version 0.1), after M2.4, M2.7, M2.8, M2.5, M2.6, M3.1, M3.2, M3.5, M3.6, ADR-0050, M3.7, M3.3 and M3.8. What the code has is drawn solid; what the roadmap plans is dashed and labelled with the task that builds it (ADR-0029).

## Legend

| Style | Means |
| :- | :- |
| A box at the top and bottom of a line | A participant: a process, a thread, a module or a person |
| Stick figure | A person, or a CI job standing in for one |
| Solid arrow, filled head (`->>`) | A call, a request or a message written |
| Dashed arrow, filled head (`-->>`) | Its answer: a return value or an exit status |
| Solid arrow, open head (`-)`) | Sent without waiting: through a channel, a pipe or a new thread |
| `alt` / `else` | One of several paths |
| `opt` | A step that happens only in some runs |
| `loop` | Steps that repeat |
| `par` / `and` | Steps that run at the same time, on different threads |
| Note | What a step means, or the rule or budget it keeps |
| "(planned)" in the section title, and a note at the top naming the tasks | The whole flow is planned: not built yet |
| A task ID in a participant's label, such as "(M3.4)" | That participant is planned, and that task builds it |
| "(built)" in a participant's label | That participant exists in the code now, inside a planned flow |

UML draws an answer as a dashed arrow, and Mermaid cannot dash a
participant's box, so a sequence diagram marks planned work by its title,
its note and its participants' labels instead of by dashes. Names in
messages are the code's (sections 1 to 7, 8.2 to 8.4, the built parts
of 9, and `ui`'s in 14) or the specs' (the rest of sections 8 to 14). Paths are relative to the repository root. A planned flow too long
for one picture is drawn in numbered parts, read in order.

## 1. `cargo xtask ci`

`run_ci` runs its thirteen steps in order and keeps going after a failure,
so one run reports every problem. `deps` is the gate: when it fails,
`clippy`, `test` and `golden`, which compile the workspace and run its
code, are not run, and the summary lists them as "not run"
(`xtask/src/check.rs`). `golden` draws the golden scenes and compares them
with their references (section 1.1, ADR-0044). `deps`, `layers`,
`crates`, `golden` and `unsafe-audit` ask `cargo metadata
--format-version 1 --offline`: `deps` with `--locked`, once for each
workspace; `layers`, `crates` and `golden` with `--no-deps`, for the root
workspace; and `unsafe-audit` with `--no-deps`, once for each workspace.
`crates` checks each member's manifest, and its README: that it starts
with `# <package name>`, has its sections (Status, Usage, an optional
Features, Documentation, Rules, Checks, License) once each and in that
order, and names only task IDs that `docs/roadmap.md` has. It also checks
that each member's copies of `LICENSE` and `NOTICE` are, byte for byte,
the root's (`xtask/src/crates.rs`). `features` checks that every ticked
task belongs to a feature in `docs/features.jsonc`, and that each
feature's `ticked` is what the roadmap ticks (`xtask/src/features.rs`).
`theme`, the last step, reads each `themes/*.toml` with `codec::toml` and
its colors with `core::color`, prints its contrast table, and fails when a
pair the theme lists for text is below WCAG AA (`xtask/src/theme.rs`,
ADR-0047).
`cargo xtask site` runs the same steps through the same runner,
`run_gate` (ADR-0030).

```mermaid
sequenceDiagram
    actor Dev as Developer or CI job
    participant Cli as xtask main
    participant Ci as check run_ci
    participant Own as xtask's own checks
    participant Cargo as cargo children
    participant Repo as Repository files

    Dev->>Cli: cargo xtask ci
    Cli->>Cli: Args::from_env,<br/>the root made<br/>absolute
    Cli->>Ci: run_ci(CI, LATER,<br/>root, stdout)
    Ci->>Dev: == deps: its heading, flushed<br/>before any child writes
    Ci->>Own: deps::run(root)
    Own->>Repo: find every Cargo.toml and Cargo.lock,<br/>read each lockfile as text
    Own->>Cargo: cargo metadata<br/>--locked, for each<br/>workspace
    Cargo-->>Own: the resolved graph,<br/>as JSON, read with<br/>codec json
    Own-->>Ci: a Report:<br/>notes and violations
    Ci->>Dev: the violation lines, then deps: ok,<br/>or deps: FAILED (N violations)
    Ci->>Cargo: cargo fmt --all -- --check, its<br/>output straight to the terminal
    Cargo-->>Ci: exit status
    alt deps passed
        Ci->>Cargo: cargo clippy --workspace<br/>--all-targets -- -D warnings
        Cargo-->>Ci: exit status
        Ci->>Cargo: cargo test --workspace, its output<br/>passed on and read as it comes
        Cargo-->>Ci: exit status, and the lines that<br/>start with SKIPPED (Skips)
        Ci->>Dev: a skipped line for each,<br/>then test: ok (N SKIPPED)
        Ci->>Own: golden::check(root):<br/>the scenes drawn and<br/>compared (section 1.1)
        Own->>Cargo: cargo metadata --no-deps,<br/>then cargo test --package<br/>PACKAGE --test golden for each<br/>of SCENES, CARGOBAY_GOLDEN_DIR set
        Cargo-->>Own: exit status, and each<br/>scene has written<br/>its PAM file
        Own-->>Ci: a Report
        Ci->>Dev: a line for each scene,<br/>then golden: ok
    else deps failed
        Ci->>Dev: clippy: not run, deps failed, and<br/>this step would compile and<br/>run the code it rejected
        Ci->>Dev: test and golden: not run,<br/>for the same reason
    end
    Ci->>Own: layers::run: parse<br/>the dependency matrix<br/>in docs/01-architecture.md
    Own->>Cargo: cargo metadata --no-deps
    Cargo-->>Own: the members and<br/>the dependencies<br/>they declare
    Ci->>Own: crates::run: manifests,<br/>READMEs and LICENSE<br/>and NOTICE copies,<br/>the task IDs of<br/>docs/roadmap.md
    Own->>Cargo: cargo metadata --no-deps,<br/>the root workspace
    Cargo-->>Own: the members and<br/>their manifests
    Ci->>Own: features::run: docs/features.jsonc<br/>against the task lines<br/>of docs/roadmap.md
    Ci->>Own: unsafe_audit::run:<br/>every .rs file<br/>and Cargo.toml
    Own->>Cargo: cargo metadata --no-deps,<br/>for each workspace
    Cargo-->>Own: each member's<br/>crate roots
    Ci->>Own: headers::run: the<br/>Apache-2.0 header of<br/>every source file
    Ci->>Own: workflows::run: the<br/>files in .github/workflows
    Ci->>Own: ucd::check: the UCD<br/>files against their<br/>SHA-256 pins, the<br/>tables against what<br/>they generate
    Ci->>Own: theme::run: each<br/>themes/*.toml, read with<br/>codec toml and core<br/>color, its pairs for<br/>text against WCAG AA
    Own->>Repo: walk and read,<br/>never following a link
    Own-->>Ci: a Report for each,<br/>printed as for deps,<br/>theme's contrast<br/>tables in its notes
    Ci->>Dev: == summary: a row for each step<br/>with its time, not run (deps<br/>failed), or not yet implemented
    Note over Dev,Ci: The last line counts the failed steps and<br/>the skipped tests. A skipped test never<br/>fails ci, and is never a pass. tools (M5.1)<br/>shows as not yet implemented.
    Cli-->>Dev: exit status 0 if<br/>every step passed,<br/>1 if one failed<br/>or did not run
```

A run that passes ends with `ci: ok: 13 of 13 steps passed; not yet
implemented: tools`; one whose gate failed, with `ci: FAILED: 1 of 13
steps failed: deps; not run: clippy, test, golden; not yet implemented:
tools`.

### 1.1 The `golden` step, and `cargo xtask golden --bless`

`golden` asks `cargo metadata` which members have a test target named
`golden`, then runs each one's scenes in a `cargo test` of its own, and
compares what they drew, exactly for `gfx` and `gui` and within 1 for
`font`, with `tests/golden/` (`xtask/src/golden.rs`, ADR-0044,
ADR-0048). The scenes run in test processes, which can draw but not
write QOI; `xtask`, which may not depend on the crates that draw, reads
what they wrote. `ci` runs it as a step, blessing nothing;
`cargo xtask golden` runs the same, and with `--bless` and scene names
also writes those scenes' references.

```mermaid
sequenceDiagram
    actor Dev as Developer or CI job
    participant Gold as xtask golden
    participant Cargo as cargo children
    participant Test as test process, a<br/>crate's tests/golden.rs
    participant Out as target/golden
    participant Ref as tests/golden

    Dev->>Gold: cargo xtask golden,<br/>with --bless gfx_line,<br/>or ci's golden step
    opt the command, not ci's step
        Gold->>Gold: parse: the names after<br/>--bless, each 1 to 64 of<br/>a-z, 0-9 and _
    end
    Gold->>Cargo: cargo metadata<br/>--offline --no-deps
    Cargo-->>Gold: the members: those with a<br/>golden test, each with a row<br/>in SCENES, or a violation
    Gold->>Out: refuse links, empty it,<br/>make rendered/PACKAGE for each<br/>(left as it is when no crate draws)
    loop each crate with scenes, in SCENES order: cargobay-gfx, tolerance 0, cargobay-font, 1, cargobay-gui, 0, and cargobay, 0
        Gold->>Cargo: cargo test --package PACKAGE<br/>--test golden, CARGOBAY_GOLDEN_DIR=<br/>target/golden/rendered/PACKAGE
        Note over Gold,Cargo: run_with_env: an argv vector,<br/>stdin closed, CARGO_NET_OFFLINE=true,<br/>its output straight to the terminal
        Cargo->>Test: build, run its scene tests: gfx's 14,<br/>font's 8, gui's 61, 16 of them<br/>the controls' (M3.6), 14 the<br/>M3.7 components' and 8 the<br/>overlays' (M3.3), and cargobay's<br/>4, the shell's (M3.4)
        Test->>Out: each scene draws into a Framebuffer<br/>and writes SCENE.pam: premultiplied<br/>RGBA, rows from the top
        Test-->>Cargo: exit status
        Cargo-->>Gold: exit status, a failure<br/>being a violation
    end
    Gold->>Out: read_rendered: parse_pam each<br/>file. A file that is not a scene's,<br/>or a scene two crates drew, is a violation
    Gold->>Ref: read_references: find each SCENE.qoi,<br/>read one at a time as it is compared.<br/>Any other entry is a violation
    Note over Gold,Ref: Blessing writes nothing unless the run is<br/>otherwise sound: every command passed,<br/>every file read, every name a scene's.
    loop each scene drawn or referenced, in name order
        Gold->>Gold: judge: qoi::decode the reference,<br/>its size, then the pixels whose<br/>channel differs by more than<br/>the crate's tolerance
        alt named by --bless, and blessing
            Gold->>Gold: qoi::encode what it drew, to<br/>write once every scene is judged<br/>(unless it is already its reference)
        else Same
            Gold->>Gold: note: SCENE ok
        else Differs, OtherSize, BadReference or NoReference
            Gold->>Out: save_images, links refused again,<br/>each a new file: SCENE.actual.qoi, and<br/>for Differs SCENE.diff.qoi, magenta<br/>where a pixel differs
            Gold->>Gold: a violation, naming<br/>the images to look at
        else NotRendered
            Gold->>Gold: a violation: a reference<br/>that no scene drew
        end
    end
    opt references to bless
        Gold->>Ref: write_blessed, in name order: each to<br/>a new .SCENE.qoi.tmp, renamed over<br/>SCENE.qoi. The first that cannot be<br/>written stops the rest, a violation<br/>naming those written before it
    end
    Gold->>Dev: the notes, the violations, then<br/>golden: ok or golden: FAILED<br/>(N violations), as ci prints a step
    Gold-->>Dev: exit status 0 if it passed,<br/>1 if not, 2 for a usage error
```

- `ci` draws each scene twice: `test` runs the same tests with
  `CARGOBAY_GOLDEN_DIR` unset, so they draw and write nothing, and then
  `golden` draws them again and compares.
- A run whose drawing crates drew nothing, with no references, fails: it
  compared nothing. A workspace with no drawing crate and no references,
  as in `xtask`'s fixtures, passes, and leaves `target/golden` as it is.

## 2. `cargo xtask fuzz-smoke`: `xtask` and its children

`fuzz-smoke` checks that `fuzz/` agrees with its table of targets, then
runs each target's test in its own `cargo test`, and reads the one result
line the test prints (`xtask/src/fuzz.rs`). The parsers run in those test
processes, never in `xtask`. The targets run in table order: `json`,
`toml` and `qoi` (`cargobay-codec`), then `encoding` (`cargobay-text`),
then `ttf` (`cargobay-font`), then `theme` (`cargobay-ui`, M3.2).

```mermaid
sequenceDiagram
    actor Dev as Developer or CI job
    participant Smoke as xtask fuzz run
    participant Fz as fuzz directory
    participant Cargo as cargo test,<br/>one per target
    participant Test as test process,<br/>the crate's tests/fuzz.rs

    Dev->>Smoke: cargo xtask fuzz-smoke<br/>--secs 60
    Smoke->>Smoke: Options::parse: the targets,<br/>the seconds, --replay, the seed<br/>from the clock unless --seed
    Smoke->>Fz: check_table: fuzz/,<br/>fuzz/corpus/ and fuzz/crashes/<br/>against TARGETS, links refused
    alt they disagree
        Smoke->>Dev: the violation lines,<br/>then fuzz-smoke: FAILED,<br/>nothing was run
    else they agree
        Smoke->>Dev: fuzz-smoke: 7 targets, 60 s<br/>each, the seed, and how<br/>to pass it again
        loop each target, in table order
            Smoke->>Dev: == json: the variables<br/>and the command line
            Smoke->>Cargo: cargo test --profile fuzz<br/>-p cargobay-codec --test fuzz<br/>-- --exact json --nocapture
            Note over Smoke,Cargo: An argv vector, stdin closed,<br/>CARGO_NET_OFFLINE=true,<br/>CARGO_TERM_COLOR=never, and<br/>CARGOBAY_FUZZ_SECS, CARGOBAY_FUZZ_SEED<br/>and CARGOBAY_FUZZ_REPLAY
            Cargo->>Test: build in the fuzz profile,<br/>run the one test json
            Test->>Test: the engine runs the<br/>target (section 3)
            Test-)Smoke: fuzz-result: target=json seed=...<br/>inputs=... findings=... stopped=...,<br/>on the pipe xtask reads
            Test-->>Cargo: exit status, a failed test<br/>if anything was found
            Cargo-->>Smoke: exit status, and its own lines,<br/>passed on as they come
            Smoke->>Smoke: keep the KEPT lines,<br/>Summary::parse the result<br/>line, classify the run
            alt Clean
                Smoke->>Dev: json: ok: the inputs, inputs<br/>a second, both memory<br/>checks, the slowest input
            else Found
                Smoke->>Dev: json: FAILED: the findings,<br/>where they were saved, the<br/>command that makes the<br/>same inputs again
            else Died
                Smoke->>Dev: json: DIED: how it ended,<br/>and the replay command<br/>(section 4)
            else ExitedWithoutResult
                Smoke->>Dev: json: FAILED: exited with<br/>libtest's failure status<br/>without a result, and the<br/>replay command (section 4)
            else Failed, NotRun, NotBuilt or CargoFailed
                Smoke->>Dev: json: FAILED, and why
            end
        end
        Smoke->>Dev: the summary table
    end
    Smoke-->>Dev: exit status 0 if every<br/>target ran clean, else 1
```

## 3. One fuzz target's run: the engine

Inside the test process, `Target::run_with` reads the saved crashes and the
seeds, and `engine::run` feeds them to the target on a thread of its own
while the test's thread watches the clock (`crates/core/src/testing/fuzz.rs`,
`fuzz/engine.rs`). A plain `cargo test` runs the same test with no
`CARGOBAY_FUZZ_SECS`: only the unchanged inputs, so every saved crash is a
regression test.

```mermaid
sequenceDiagram
    participant Test as the test json,<br/>crates/codec/tests/fuzz.rs
    participant Tgt as Target run_with
    participant Wd as engine run, the watchdog<br/>on the test's thread
    participant Th as thread fuzz-json,<br/>2 MiB stack
    participant Mem as memory probe,<br/>/proc/self/status
    participant Fz as fuzz directory

    Test->>Tgt: Target::new(ROOT,<br/>json, parse_json),<br/>seeds_in, dictionary,<br/>memory_cap, then run()
    Tgt->>Tgt: Config::from_env reads<br/>CARGOBAY_FUZZ_SECS,<br/>CARGOBAY_FUZZ_SEED and<br/>CARGOBAY_FUZZ_REPLAY
    Tgt->>Tgt: take the lock RUN:<br/>one target of a<br/>process at a time
    Tgt->>Fz: read fuzz/crashes/json/, then<br/>fuzz/corpus/json/, then the seeds_in<br/>tree, in name order, links refused,<br/>at most 1 MiB a file
    Tgt->>Wd: engine::run(Plan)
    Wd-)Th: spawn with<br/>STACK_SIZE, whatever<br/>RUST_MIN_STACK says
    par the target thread
        Th->>Mem: Probe::start: the<br/>baselines of VmHWM,<br/>and of VmSize when<br/>CARGOBAY_FUZZ_SECS<br/>is set
        loop each saved crash, then each seed, unchanged
            Th->>Th: run_target:<br/>catch_unwind around<br/>the target, a panic<br/>kept with its place
            Th->>Mem: read after every<br/>unchanged input
        end
        loop mutated inputs, until CARGOBAY_FUZZ_SECS have passed
            Th->>Th: Pcg32 from the seed,<br/>the name and the input<br/>number: a seed with 1<br/>to 16 changes, at<br/>most 64 KiB
            Th->>Th: run_target
            Th->>Mem: read once enough of<br/>the target's time has<br/>passed, after every<br/>input in a replay
            opt a panic, a return after 5 s, or memory past a cap
                Th->>Fz: save a mutated input as panic-, hang-,<br/>memory- or reserve- and its FNV-1a<br/>hash, written whole through a hidden file
            end
        end
        Th-)Wd: done, through a channel
    and the watchdog
        loop every 50 ms until done, recv_timeout
            Wd->>Wd: has the input running<br/>taken more than<br/>HANG_LIMIT, 5 s?
        end
        opt it has
            Wd->>Fz: record the stuck input as a hang,<br/>the run stops with stopped=hang,<br/>the thread is left running
        end
    end
    Wd-->>Tgt: Ran: the inputs, the<br/>time, the findings, why<br/>it stopped, both<br/>memory readings
    Tgt-->>Test: Outcome
    Test->>Test: print outcome.summary(),<br/>the fuzz-result line
    Test->>Test: assert_clean: panic with<br/>the report and the reproduce<br/>command if anything was found
    Note over Test,Fz: An unchanged input that fails is named where<br/>it is, not saved again. Reserved memory read<br/>on the time budget names a range of inputs<br/>and saves none: the replay names the one.
```

## 4. A death, and the replay that keeps its input

A process that dies, from an allocation too big to make or a stack
overflow, prints no result line. `fuzz-smoke` then prints the replay
command; the replay writes each input to `.last-input` before it runs it,
so the input the process dies on is on disk, and `fuzz-smoke` keeps it as
`died-<hash>` (`xtask/src/fuzz.rs`, `crates/core/src/testing/fuzz/paths.rs`).
When a saved crash of that hash already holds the input (a `panic-`,
`hang-`, `memory-` or `reserve-` file, or an earlier `died-` one),
`keep_died` keeps no second copy, and `fuzz-smoke` says the process died on
that saved crash. A replay that ends without dying can still find
something: a saved crash that still fails, a finding the run it replays
died before reporting, or a reserved-memory input that the replay, reading
the memory after every input, names exactly and saves.

```mermaid
sequenceDiagram
    actor Dev as Developer or CI job
    participant Smoke as xtask fuzz run
    participant Cargo as cargo test
    participant Test as test process<br/>and its engine
    participant Fz as fuzz/crashes/json/

    Dev->>Smoke: cargo xtask fuzz-smoke
    Smoke->>Cargo: cargo test for json,<br/>CARGOBAY_FUZZ_REPLAY=0
    Cargo->>Test: run the test json
    Test->>Test: an input aborts the<br/>process, or overflows<br/>the stack
    Cargo-->>Smoke: process didn't exit<br/>successfully, how it ended,<br/>and no result line
    Smoke->>Smoke: classify: Died
    Smoke->>Dev: json: DIED. The saved crashes<br/>run first, and a died- file<br/>among them may be the one
    Smoke->>Dev: cargo xtask fuzz-smoke<br/>--target json --seed 0x...<br/>--secs 60 --replay
    Dev->>Smoke: that command
    opt a .last-input left by an earlier replay
        Smoke->>Fz: read it, and print its size, its hash and<br/>the mv command that keeps it by hand
    end
    Smoke->>Cargo: cargo test for json,<br/>CARGOBAY_FUZZ_REPLAY=1
    Cargo->>Test: run the test json
    Test->>Fz: write a leftover .last-input<br/>whole under a hidden name,<br/>rename it over the old one,<br/>run it first
    loop the same inputs as the<br/>run it replays, time<br/>counted only inside<br/>the target
        Test->>Fz: write the input<br/>to .last-input
        Test->>Test: run it, then<br/>read the memory
    end
    alt the process dies again, or exits with<br/>libtest's status 101 without a result
        Cargo-->>Smoke: died, or exited with status<br/>101 (json: FAILED), no result line
        Smoke->>Fz: the replay wrote .last-input,<br/>so keep_died reads it
        alt no saved crash holds its bytes
            Smoke->>Fz: rename it to died- and its hash
            Smoke->>Dev: the input it died on is<br/>kept, and runs with the<br/>saved crashes from now on
        else a saved crash of that hash holds them
            Smoke->>Fz: remove .last-input, or rename<br/>it over that died- file
            Smoke->>Dev: it died on that saved crash,<br/>which every run replays first:<br/>fix what it shows, or remove it
        end
    else a signal stopped it: SIGINT, SIGTERM or SIGHUP
        Smoke->>Dev: not kept, the next<br/>replay runs it first
    else it ends without dying
        Test->>Fz: remove its own .last-input,<br/>and the directories it<br/>made if empty
        alt it found nothing
            Smoke->>Dev: json: ok, it may not have<br/>reached that input,<br/>try more --secs
        else it found something
            Smoke->>Dev: json: FAILED: the findings,<br/>where they were saved, and<br/>the replay command that<br/>makes them again
        end
    end
```

## 5. Loading a file into `cargobay-text`

`text::file::load` reads a regular file in 64 KiB blocks into a streaming
`Decoder`, which picks the encoding from a byte-order mark alone
(`crates/text/src/file.rs`, `encoding.rs`). Nothing is written. A file
with bytes that are not text loads read-only, with those bytes kept beside
the text. `text::file::load_opened` reads and decodes a file its caller
has opened the same way, once the open file's own metadata says it is a
regular file (M4.19, ADR-0090). The caller is a `workspace::buffers`
`LoadJob`, which a worker runs, or a test (M4.11): `Buffers::open_in`, for
a file of a folder, or `Buffers::open`, for any other, gives the job;
`LoadJob::run` canonicalizes the path, opens the file through
`platform::file`, beneath the folder's held root or, for a file of no
folder, its parent folder held for the load (ADR-0094), and calls
`load_opened` (M4.19), or `load` by the path
where `platform` cannot open it so (macOS until M11.8, Windows until
M12.2); and `Buffers::finish_load` makes the buffer, read-only when
`is_large` or with no `Format`, or finds the one already open under that
canonical path.

```mermaid
sequenceDiagram
    participant Caller as caller: a buffers<br/>LoadJob on a worker,<br/>or a test
    participant Plat as platform file
    participant Load as text file load
    participant Dec as text encoding Decoder
    participant Fs as file system

    alt a folder's file, Buffers::open_in (M4.19)
        Caller->>Caller: the canonical path inside<br/>the folder, else<br/>WorkspaceError::NotInFolder
        Caller->>Plat: open_beneath(root, relative),<br/>from the root the folder<br/>holds open (M4.18)
        Plat->>Fs: openat each name, no link<br/>followed; fstat; open to read,<br/>never waiting on a pipe
        Plat-->>Caller: the File, or refused: a link,<br/>a pipe, not a regular file
        Caller->>Load: load_opened(file)
        Load->>Fs: fstat
    else any other file, Buffers::open (M4.19)
        Caller->>Plat: Root::open(parent), then<br/>open_beneath(root, name),<br/>no link followed (ADR-0094)
        Plat-->>Caller: the File, or refused: a link,<br/>a pipe, not a regular file
        Caller->>Load: load_opened(file)
        Load->>Fs: fstat
    else a test, or where platform cannot open so
        Caller->>Load: load(path)
        Load->>Fs: fs::metadata(path),<br/>following links
    end
    Fs-->>Load: metadata
    Load->>Load: check_regular, else<br/>TextError::NotRegularFile,<br/>so a FIFO never blocks the read
    opt load(path)
        Load->>Fs: File::open(path)
    end
    loop 64 KiB blocks, until a read returns 0
        Load->>Fs: read
        Fs-->>Load: bytes
        Load->>Dec: push(bytes)
    end
    Note over Load,Dec: The first bytes pick the format: EF BB BF<br/>is UTF-8 with a BOM, FF FE UTF-16 LE,<br/>FE FF UTF-16 BE, and anything else UTF-8<br/>without one. There are no other heuristics.
    Load->>Dec: finish()
    Dec-->>Load: Decoded: the text as a Rope,<br/>the detected Format, the<br/>runs of replaced bytes
    Load->>Load: LineEndings::of(text),<br/>the trailing break,<br/>the bytes read
    Load-->>Caller: Loaded
    Caller->>Load: is_large()
    Load-->>Caller: true above LARGE_FILE_BYTES,<br/>16 MiB: the buffer opens<br/>read-only (M4.11)
    Caller->>Load: format()
    alt bytes were replaced
        Load-->>Caller: None, and read_only() is true:<br/>the file is not to be<br/>written back
        Note over Caller,Load: decoded().original_bytes()<br/>still gives back the input exactly
    else the text decoded cleanly
        Load-->>Caller: the detected Format,<br/>to save in
    end
```

## 6. The atomic save

`text::file::save` replaces a file so that it holds either its old bytes
or exactly the new ones, even after a crash (ADR-0025). The caller seals
the revision first with `History::checkpoint`, and records success with
`mark_saved`; saves of one file are serialized by the caller. The
directory sync after the rename is skipped where the directory cannot be
opened (always on Windows, where `std` cannot open one; on Unix, one the
user may not read) or the file system refuses to sync one (`EINVAL`,
`ENOTSUP`); any other error syncing it fails the save, with the new text
already in place. 6.1 draws the save, which is also two public steps,
`prepare` and `PreparedSave::commit` (ADR-0069), 6.2 how a buffer
uses those steps to look before it renames (M4.11), and 6.3 how a
folder's buffer takes the same steps beneath the folder's root, never
through a link (M4.20).

### 6.1 The save, in its two steps

```mermaid
sequenceDiagram
    participant Caller as caller: a buffers<br/>SaveJob on a worker,<br/>or a test
    participant Hist as text History
    participant Save as text file save,<br/>or prepare then commit
    participant Fs as file system

    Caller->>Hist: checkpoint()
    Hist-->>Caller: Checkpoint: the sealed<br/>revision and its exact text
    Caller->>Save: save(path, checkpoint.text(), format),<br/>or prepare with the same
    loop at most 40 symbolic links
        Save->>Fs: symlink_metadata, read_link,<br/>where Windows' rules apply<br/>canonicalize the link's directory
    end
    Note over Save,Fs: The target is the file at the end<br/>of the links, each relative link read<br/>from its own directory as the OS<br/>reaches it (ADR-0034). It need not<br/>exist yet, unless it ends in a separator.
    opt the target exists
        Save->>Save: check_regular,<br/>else NotRegularFile
        Save->>Fs: open it for writing,<br/>without creating or truncating it
        Fs-->>Save: ok, or TextError::NotWritable
    end
    Save->>Fs: create_new a temp file named<br/>.cargobay-save- and a fixed-length<br/>suffix, in the target's directory
    Note over Save,Fs: Mode 0600 on Unix for an existing<br/>target, so no other process opens it<br/>first: the one cfg(unix) in the library<br/>of text. Up to 16 names are tried.
    Save->>Fs: encode(text, format) through a<br/>64 KiB BufWriter, the BOM first<br/>if the format has one
    opt save, not prepare
        Save->>Fs: the target's permissions, less<br/>setuid and setgid on Unix
    end
    Save->>Fs: sync_all
    alt every step so far succeeded
        opt the caller called prepare
            Save-->>Caller: a PreparedSave: target(),<br/>temp_path(), replaces(), the<br/>temp file still 0600 on Unix
            Note over Caller,Save: The caller may look at both files<br/>now (6.2), while no one else can read<br/>the temp file. Dropping the PreparedSave<br/>removes it, and the target stays<br/>as it was.
            Caller->>Save: commit()
            Save->>Fs: the target's permissions, less<br/>setuid and setgid on Unix, then<br/>sync_all again
        end
        Save->>Fs: close the temp file, rename it over<br/>the target, so links stay links
        Save->>Fs: sync the directory, skipped where<br/>it cannot be opened or the file<br/>system refuses (EINVAL, ENOTSUP)
        alt the directory synced, or the sync was skipped
            Save-->>Caller: Ok
            Caller->>Hist: mark_saved(checkpoint)
            Note over Caller,Hist: is_modified() is now false exactly<br/>at this revision, on any branch
        else any other error syncing the directory
            Save-->>Caller: TextError::Io at FileStep::SyncDirectory:<br/>the new text is already in place,<br/>and the caller does not mark_saved
        end
    else a step failed before the rename
        Save->>Fs: remove the temp file
        Save-->>Caller: TextError::Io with its FileStep,<br/>the target as it was
    end
```

### 6.2 A buffer's save, which looks before the rename (M4.11, M4.12, M4.13)

The rename puts a new file at the path: it splits a hard link, and the
new file takes the owner and group the file system gives a file made
there. So a save in `SaveMode::Check`, the default, reads the target and
its own temporary file between the two steps, and stops to ask when the
rename would change the file's links, owner or group, or it cannot tell
(ADR-0068, ADR-0069). The answer is for the file asked about: before it
writes, the job compares that file's identity with the one the path
reaches now (M4.12, ADR-0070). The binary's `App` owns the `Buffers` on
the main thread, and each job runs on one of the binary's workers, which
sends the result back on a channel (M4.3, ADR-0082, 8.4); the tests of
`cargobay-workspace` run each job on a thread of their own. On Ctrl+S
the workbench asks its owner for the save (`Request::SaveFile`, M4.3).
It asks the question in a modal dialog, and the answer it gives back
carries the `SaveMode` the question makes (M4.13, ADR-0070).

```mermaid
sequenceDiagram
    participant Owner as app App, the Buffers'<br/>owner, on the main thread
    participant Bufs as workspace Buffers
    participant WB as editor Workbench<br/>(M4.13)
    participant Worker as a worker thread<br/>of the binary:<br/>SaveJob run
    participant TFile as text file
    participant PFile as platform file metadata

    WB-->>Owner: in handle's Reply, on Ctrl+S,<br/>Request::SaveFile: the buffer of<br/>the editor whose text has focus,<br/>or the active group's (M4.3)
    Owner->>Bufs: save(id, SaveMode::Check)
    Bufs->>Bufs: refuse a read-only buffer<br/>(ReadOnlyBuffer) or one<br/>being saved (SaveInFlight),<br/>then History::checkpoint
    Bufs-->>Owner: a SaveJob: the buffer, its<br/>version, a ticket, the<br/>checkpoint's text, the Format;<br/>a refusal is shown as a toast
    Owner-)Worker: the SaveJob, as a Job::Save<br/>the loop sends on the<br/>job channel (M4.3)
    Worker->>TFile: prepare(path, text, format)
    TFile-->>Worker: a PreparedSave, its temp file<br/>written and synced (6.1),<br/>or a TextError
    Worker->>PFile: metadata(target())
    PFile-->>Worker: its link count, owner<br/>and group, or an error
    alt the target did not exist, replaces() is false, and none is there now
        Worker->>TFile: commit()
    else the rename would replace a file, or one appeared since prepare
        Worker->>PFile: metadata(temp_path())
        PFile-->>Worker: the owner and group the file<br/>system gave the new file
        Worker->>Worker: a SaveQuestion when a file appeared,<br/>more than one link, another user<br/>or group, an error, or OVERFLOW_ID,<br/>65534
        alt no question
            Worker->>TFile: commit(): rename,<br/>sync the directory
        else a question
            Worker->>Worker: drop the PreparedSave,<br/>which removes the temp file
        end
    end
    Worker-)Owner: a SaveDone: the buffer, the ticket,<br/>the version, and Saved, Asks<br/>or Failed, on the result channel,<br/>then the window's Waker (M4.3)
    Owner->>Bufs: finish_save(done)
    alt the buffer was closed, or waits for another save
        Bufs-->>Owner: SaveReport::Stale
    else saved
        Bufs->>Bufs: History::mark_saved(checkpoint)
        Bufs-->>Owner: SaveReport::Saved with the version
    else asks
        Bufs-->>Owner: SaveReport::Asks with<br/>the SaveQuestion
        Bufs->>Bufs: the buffer keeps the<br/>question until its next save
        Owner->>WB: ask_save(tree, question, now)
        WB->>WB: a modal dialog: write in place,<br/>save as a new file, or cancel,<br/>which is doing nothing; the first<br/>two disabled until DIALOG_DELAY<br/>has passed and no key is held<br/>(ADR-0079)
        opt the user answers
            WB-->>Owner: in handle's Reply, Request::Save<br/>(SaveAnswer::Save): the buffer, and<br/>the SaveMode the question made,<br/>write_in_place() or save_as_new_file()
            Owner->>Bufs: save(id, mode), InPlace or<br/>NewFile naming the buffer<br/>and its save (M4.12)
            Bufs->>Bufs: take the buffer's question: an<br/>answer to it keeps its mode, any<br/>other runs in Check mode; another<br/>buffer's is AnswerToAnotherBuffer
            Bufs-->>Owner: a new SaveJob
            Owner-)Worker: the SaveJob
            alt InPlace
                Worker->>TFile: write_in_place_if(path, text,<br/>format, check)
                alt no file at the path
                    TFile-->>Worker: Io NotFound at Metadata,<br/>the check not asked
                    Worker->>Worker: run as in Check mode,<br/>which makes the file anew
                else a file opened for writing
                    TFile->>PFile: check: metadata_of(the opened file)
                    PFile-->>TFile: its FileId
                    alt the asked FileId, or nothing<br/>known where nothing can be
                        TFile-->>Worker: Written
                    else another file, or a failed look
                        TFile-->>Worker: Refused, nothing written
                        Worker->>Worker: run as in Check mode, above:<br/>commit, or ask again about<br/>the file there now
                    end
                end
            else NewFile
                Worker->>TFile: prepare, then metadata of<br/>target() and temp_path()
                alt nothing to ask, or the same<br/>question as the one answered
                    Worker->>TFile: commit()
                else another question
                    Worker->>Worker: drop the PreparedSave,<br/>and ask the new question
                end
            end
            Worker-)Owner: a SaveDone, which<br/>finish_save takes as above
        end
    else failed
        Bufs->>Bufs: History::clear_saved after a failure<br/>at WriteInPlace, SetLength,<br/>SyncInPlace or SyncDirectory
        Bufs-->>Owner: SaveReport::Failed with<br/>the WorkspaceError
        Owner->>WB: notify: an error toast<br/>naming the file (M4.3)
    end
```

- `write_in_place` follows the links as `save` does, refuses anything but
  an existing regular file the user may write, opens it without creating
  or truncating it, writes the encoded text over it, cuts it to the new
  length and syncs it. The file keeps its links, owner, group, permission
  bits, access list and extended attributes, but a crash or a full disk
  during the write leaves the new text's start over the old text's end.
- The check runs just before the rename, so another process can change
  the target unseen only for as long as the two `stat` calls take
  (ADR-0069). The temporary file stays private until the commit gives it
  the target's permissions, so its group, which may not be the target's,
  never reads the new text (M4.11's security review).
- An answer is for its question alone (M4.12, ADR-0070): only the
  question makes the answer's `SaveMode`, which names the buffer and the
  save that asked, and the buffer's next save takes the question, so an
  answer is used once. A write in place checks the `FileId` (device,
  inode number and birth time where the file system reports one) of the
  file it opened, before a byte is written, so no window is left; a save
  as a new file looks just before its commit, which still sets the
  temporary file's permissions and syncs it before the rename. A file
  another program renamed over the path, or deleted and made again,
  while the user decided, is not written: the save asks again, or saves
  as a checked save would.
- Where `platform` cannot read metadata yet (macOS until M11.8, Windows
  until M12.2), every save over an existing file asks.
- A folder's buffer takes these steps beneath the folder's root instead
  of by its path (6.3, M4.20).

### 6.3 A folder's buffer saves beneath its root (M4.20)

`text::file`'s save follows the links at the buffer's path, so a link
that another program puts there, or at a folder on the way, could send
the save outside the folder. A buffer that `Buffers::open_in` loaded
keeps its `Folder`, and its `SaveJob` takes 6.2's steps through a
`platform::file::Place` instead (ADR-0093, ADR-0095): the folder that
holds the file, opened from the root the folder holds open (M4.18) one
name at a time, refusing a link at any name, and kept open while the
save runs. `text` writes only the bytes, with `encoding::encode`, since
`text` may not depend on `platform`. Where `platform` holds no folder
open (macOS until M11.8, Windows until M12.2), and for a buffer of no
folder, the save goes by its path, as 6.2 draws.

```mermaid
sequenceDiagram
    participant Worker as a worker thread:<br/>SaveJob run
    participant Place as platform file Place,<br/>the file's folder held
    participant Enc as text encoding encode
    participant Fs as file system

    Worker->>Place: Place::open(the folder's Root,<br/>the path relative to it)
    Place->>Fs: openat each folder on the way,<br/>O_NOFOLLOW, from the held root
    alt a link or a file where a folder was
        Place-->>Worker: refused: NotBrowsable,<br/>nothing written
    else the folder that holds the file
        Place-->>Worker: the Place
    end
    alt InPlace, the answer to a question
        Worker->>Place: open_to_write()
        Place->>Fs: look at the name with O_PATH and<br/>O_NOFOLLOW, then open it to write<br/>and check it is the file looked at
        alt a link, a pipe or another file there
            Place-->>Worker: refused: NotRegularFile,<br/>nothing written
        else the file asked about, by its FileId
            Worker->>Enc: encode over it, cut it to<br/>the new length, sync_all
        else another file, or none
            Worker->>Worker: run as in Check mode, below
        end
    else Check, or NewFile
        Worker->>Place: look(), then open_to_write()<br/>to check it may be written
        Place-->>Worker: a regular file, none,<br/>or refused: NotRegularFile
        Worker->>Place: create_beside(a .cargobay-save- name,<br/>Private 0600 over a file, else Usual)
        Place->>Fs: openat with O_CREAT, O_EXCL<br/>and O_NOFOLLOW: never over a name
        Worker->>Enc: encode into the temp file<br/>through a 64 KiB BufWriter
        Worker->>Fs: sync_all
        Worker->>Place: look() again, and the<br/>temp file's metadata
        alt nothing to ask, or the question answered
            Worker->>Fs: set_permissions: the file's,<br/>less setuid and setgid; sync_all
            Worker->>Place: replace_with(the temp name)
            Place->>Fs: renameat in the held folder: it<br/>replaces the name, a link there<br/>included, never what a link names
            Worker->>Place: sync_folder()
        else a question, or a link or anything but<br/>a regular file at the name now, refused:<br/>NotRegularFile, as the first look refuses it
            Worker->>Place: remove_beside(the temp name)
            Place->>Fs: unlinkat in the held folder
        end
    end
    Worker-->>Worker: a SaveDone: Saved, Asks<br/>or Failed, as in 6.2
```

- Each step names a file in the folder the `Place` holds, so a link put
  at the file's name after the look is what the rename replaces, and a
  link put at a folder on the way after `Place::open` leaves the save in
  the folder it held, wherever that folder's name now is: no step
  writes, renames or removes a file outside the folder (the tests in
  `crates/workspace/src/buffers.rs` and
  `crates/workspace/tests/buffers.rs`).
- The temporary file is made only where nothing is at its name, a
  dangling link included, and stays private until the commit, as in
  6.1. A save that fails or asks removes it by its name in the held
  folder.
- The order of these steps lives twice, in `text::file`'s save and in
  `workspace::buffers`' save beneath a root (ADR-0095).

## 7. An edit, its undo and its redo

Every edit of a buffer goes through its `History` (ADR-0020): a
`Transaction` is built from the cursors, `commit` applies it to the rope
and keeps its inverse, and `undo` and `redo` apply one or the other. Each
call changes both the rope and the history or neither, and returns a
`Step`, whose change sets LSP and syntax are to read (planned M6.7,
M6.2) (`crates/text/src/transaction.rs`, `history.rs`). A commit joins the
current revision when that revision is open and the group matches: the
same `Command` id, or `Coalesce` with the same kind, inside the window,
with the cursors unmoved.

```mermaid
sequenceDiagram
    participant Caller as caller: editor::edit's<br/>commands (M4.2), through<br/>Buffer::edit (M4.13), tests
    participant Tx as Transaction
    participant Cs as ChangeSet
    participant Hist as History
    participant Buf as the buffer's Rope

    Caller->>Hist: History::new(text)
    Caller->>Tx: Transaction::change_each(text,<br/>selection, an edit per cursor)
    Tx->>Tx: sort the edits, collapse<br/>identical ones, merge<br/>overlapping deletions
    Tx->>Cs: the canonical ChangeSet,<br/>with each cursor<br/>mapped or placed
    Tx-->>Caller: a Transaction, its ChangeSet<br/>and the Selection after,<br/>or OverlappingEdits
    Caller->>Hist: commit(text, transaction,<br/>selection before, now, group)
    Hist->>Buf: same_tree: the rope must be<br/>the one the history last<br/>produced, else HistoryMismatch
    alt the change set changes nothing
        Hist-->>Caller: a Step with no change<br/>sets, nothing recorded
    else it changes the text
        Hist->>Cs: invert(text)
        Cs-->>Hist: the inverse
        alt the current revision is open and the group matches
            Hist->>Hist: join it: push the piece,<br/>merge the pieces like<br/>a binary counter
        else Group::New, or no match
            Hist->>Hist: a new revision, a child<br/>of the current one
        end
        Hist->>Cs: apply to a clone of the<br/>rope, then validate the<br/>selection after
        Hist->>Buf: replace the rope<br/>with the edited one
        Hist-->>Caller: a Step: the revision, the text<br/>before, the change sets,<br/>the selection
    end
    Caller->>Hist: undo(text)
    Hist->>Hist: check the rope, fold the<br/>open revision's pieces,<br/>close it
    Hist->>Cs: the inverse,<br/>applied to a clone
    Hist->>Buf: replace the rope
    Hist-->>Caller: Some(Step) at the parent, with<br/>the selection the edit was made from
    Caller->>Hist: redo(text)
    Hist->>Cs: the child's change set,<br/>applied to a clone
    Hist->>Buf: replace the rope
    Hist-->>Caller: Some(Step) at the child created<br/>or visited last, with its selection after
    Note over Caller,Buf: Undo at the root and redo with no child give None. A commit after an<br/>undo starts a branch and keeps the old one, which jump_to reaches<br/>through the lowest common ancestor.
```

## 8. Startup to the first frame

From `cargo cb` to the first frame. 8.1 draws the settings, read since
the shell (M3.4, ADR-0060), and the choice of a frontend, which the
terminal UI brings (M7.1). 8.2 to 8.4 draw what the binary does today,
read from the code: the event-driven main loop (M3.8, ADR-0012,
ADR-0059), which opens the GUI's window, builds jabbott.dev's backdrop on
threads of its own, and shows `editor`'s workbench (M4.13) in the shell
(M3.4), a `ui` tree that `gui`'s painter paints (M3.5, ADR-0048), in
`ui`'s bundled theme (M3.2, ADR-0047), over the folder the command line
names, with worker threads for what touches the file system (M4.3,
ADR-0082). `platform`'s window and events
are built (M2.2), and so are `gfx` (the framebuffer and the backdrop,
M2.3) and `font` (the bundled faces, layout and the atlas, M2.5), which
the painter calls: drawn as one participant.

### 8.1 Settings and the frontend's choice

```mermaid
sequenceDiagram
    actor User
    participant Cli as cargobay main<br/>(built, M3.8)
    participant Cfg as app settings (built, M3.4, M4.3),<br/>through workspace settings (built, M4.7)
    participant Fe as gui Gui (built, M3.8),<br/>tui Terminal (M7.1)

    Note over User,Fe: The settings are built (M3.4, M4.7, M4.3), read-only,<br/>and the TUI is planned (M7.1). Built: core's Args<br/>(M0.2), and the loop and Gui::open of 8.2 (M3.8).
    User->>Cli: cargo cb, or cargobay [FOLDER]
    Cli->>Cli: Args::from_env,<br/>core cli (built)
    Cli->>Cfg: settings::user_file()
    Cfg->>Cfg: platform user_dirs: the<br/>config folder's settings.toml,<br/>SettingsFile::user, at most 1 MiB
    Cli->>Cfg: settings::resolve(the user's<br/>file, no folder's yet)
    Cfg->>Cfg: Settings::resolve over<br/>the schema's defaults
    Cfg-->>Cli: [ui] side_panel and<br/>bottom_panel, [editor] soft_wrap<br/>and tab_size (M4.3), and [keymap],<br/>a bad value its default,<br/>with a warning in the log
    alt --tui, or no display
        Cli->>Fe: open a tui Terminal (M7.1),<br/>first frame within 150 ms
    else the GUI, by default
        Cli->>Fe: Gui::open, as in 8.2 (built)
    end
```

### 8.2 Opening the window and building the backdrop (M3.8)

Read from the code: `crates/app/src/main.rs` and `cargobay-gui`'s
`frontend.rs` (ADR-0059), and the workers and `App` of M4.3 (ADR-0082).
The backdrop is built off the main thread, at
most two builds at once; until the one of the window's size arrives the
base is the flat `bg`, and the first present waits for it, at most 250 ms
after the window opened.

```mermaid
sequenceDiagram
    actor User
    participant Main as cargobay main
    participant Gui as gui Gui
    participant Plat as platform window<br/>and events
    participant Disp as X server,<br/>through XWayland
    participant Build as backdrop builder<br/>threads, at most 2
    participant Draw as gfx and font

    User->>Main: cargo cb -- --print-startup-time
    Main->>Main: Instant::now, then<br/>Args::from_env, the flag and<br/>at most one FOLDER (M4.3):<br/>any other argument exits 2
    Main->>Gui: Gui::open(WindowConfig::default())
    Gui->>Plat: Window::open: Cargobay,<br/>1280 x 800 logical px
    Plat->>Disp: one Display over unix/:N,<br/>XCreateWindow, mapped
    Plat->>Plat: the scale<br/>from Xft.dpi
    Gui->>Draw: Painter::new: the bundled<br/>faces and an atlas
    Gui->>Build: a build for the window's<br/>size and scale, on a<br/>thread of its own
    Build->>Draw: Backdrop::new,<br/>ensure(size, scale,<br/>jabbott_dev style)
    Gui-->>Main: the Gui, the window<br/>opened at t0
    Main->>Gui: set_icon for each View (M3.4),<br/>then waker() for the workers (M4.3)
    Main->>Main: Workers::start: 1 to 4 threads;<br/>App::new: the Workbench in a ui<br/>Tree, with the settings; open_folder<br/>queues a job, if FOLDER is named (M4.3)
    Note over Build,Draw: 100 to 250 ms a build in a release build<br/>on the reference machine (ADR-0045)
    Draw-->>Build: the Backdrop
    Build-->>Gui: size, scale and Backdrop<br/>over a channel
    Build->>Plat: Waker::wake
    Note over Main,Draw: A resize asks for another build at once, as COSMIC's 1 ms<br/>after the first expose does: both run at once, and the<br/>stale one's result is dropped when it lands.
```

### 8.3 The main loop (M3.8, M4.3)

Read from the code: `crates/app/src/main.rs` and `app.rs`,
`cargobay-gui`'s `frontend.rs` (ADR-0012, ADR-0059), and
`cargobay-editor`'s `workbench.rs` and `shell.rs` (ADR-0060, ADR-0082).
No theme file is read from disk: the theme is compiled into `ui`. Before
the loop, `main` reads the settings (8.1), opens the window, starts the
workers and builds the workbench in a tree with `App::new` (8.2). `App`
holds the tree, the workbench, the buffers, the folder's trust and the
settings, and never blocks: it queues what needs the file system as jobs
for the workers, and what needs the window, the clipboard, as window
requests. The loop turns until closing is done: after a close request,
and the close question if a buffer has changes, the session's save and
any file saves have finished, or 2 s have passed (`SHUTDOWN_WAIT`); a
save that writes in place, which is not atomic, is waited for however
long it takes (ADR-0083).

```mermaid
sequenceDiagram
    actor User
    participant Main as cargobay main
    participant App as app App: the<br/>Workbench, Buffers,<br/>trust, settings
    participant Tree as ui Tree
    participant Gui as gui Gui
    participant Draw as gui Painter,<br/>gfx and font
    participant Plat as platform window<br/>and events
    participant Disp as X server,<br/>through XWayland
    participant Wk as app Workers: two<br/>channels, 1 to 4 threads

    loop until closing is done
        Main->>Gui: next_deadline(): t0 + 250 ms<br/>until the first present or<br/>the backdrop, then None
        Main->>App: next_deadline(): the workbench's,<br/>a tooltip's or a dialog's delay;<br/>while closing, the wait's end
        Main->>Gui: wait_events(the earlier, events),<br/>or no wait if results were left
        Gui->>Plat: wait_events: poll on the<br/>X connection and the<br/>Waker's self-pipe
        Plat-->>Gui: input, exposes, a resize,<br/>a close request, a paste,<br/>a wake, or the deadline
        Gui->>Gui: keeps the exposes, and for<br/>a resize asks for a backdrop<br/>and goes back to the flat bg,<br/>then takes finished builds,<br/>dropping stale ones
        Gui-->>Main: every event
        Main->>App: handle(event, now, Gui::metrics()),<br/>for each event, in order;<br/>none once closing started
        App->>Tree: Workbench::handle: the input to<br/>the tree first, then its actions,<br/>then a key to the keymap engine<br/>(M4.6) if none handled or blocked it
        opt a close request, or the Close Window command
            App->>App: the close question first if a<br/>buffer is modified; then closing<br/>starts, the session's save queued
        end
        Main->>Wk: try_recv, at most 64<br/>results a turn
        Wk-->>Main: a Done each, from<br/>the result channel
        Main->>App: finish(done, now): each result,<br/>its stale ones dropped
        Main-)Wk: send each job App queued,<br/>on the job channel
        Main->>Gui: set_selection or request_selection<br/>of CLIPBOARD, for each window<br/>request App queued
        opt closing started, no save writes in place, and its saves are done or 2 s have passed
            Main-->>User: exit status 0
        end
        Main->>App: update(now): the tooltip's<br/>timer, the dialogs' delay
        Main->>Gui: render(tree)
        opt nothing presented yet, no backdrop, and before t0 + 250 ms
            Gui-->>Main: false: nothing presented
        end
        Gui->>Tree: invalidate_all, for a new<br/>framebuffer or base
        Gui->>Tree: frame(logical size,<br/>FontMetrics at the scale)
        Tree-->>Gui: a Frame, its draw list<br/>and damage, or None<br/>when nothing changed
        opt a Frame
            Gui->>Draw: paint(framebuffer, base,<br/>frame, scale): the damage<br/>over the backdrop or flat bg
        end
        opt painted rects or exposes
            Gui->>Plat: present(Pixels view, rects)
            Plat->>Disp: XPutImage of each rect
        end
        Gui-->>Main: whether it presented
        Main->>App: update(now) again, as the<br/>layout may move a node under<br/>the pointer: render again if it<br/>opened or closed a tooltip
        opt the first present, with --print-startup-time
            Main-->>User: first frame: 131.5 ms, on stdout
        end
    end
    Note over Main,Wk: Idle, wait_events sleeps in poll with no deadline, the tree<br/>gives no frame, and the process uses no CPU.
```

- The loop takes the workers' results after the turn's input, so typing
  never waits behind them, and at most 64 a turn
  (`MAX_RESULTS_PER_TURN`), so a burst of them does not hold up a frame;
  while more are left, the next turn does not wait.
- `App::handle` gives a paste of the clipboard to the editor that asked
  for it (`Workbench::paste`): the window reports it as `Event::Pasted`
  on a later wait (ADR-0042).

### 8.4 The workers, and opening a folder (M4.3)

Read from the code: `crates/app/src/workers.rs`, `jobs.rs` and `app.rs`
(ADR-0082, ADR-0078). What touches the file system is a `Job`, which
`App` queues and the loop sends to the workers: one fewer than the
processors, from 1 to 4 plain `std` threads, sharing one job channel.
Each worker runs its job, sends a `Done` back on the result channel, and
calls the window's `Waker`, which ends `wait_events` with `Event::Woken`.
Both channels are unbounded, so the main thread never waits to send;
each job comes from something the user did. The threads are not joined.
Opening the folder that `cargobay FOLDER` names is one job, drawn here;
the others are a file's load and save, a folder's read for the explorer,
trusting the folder, and saving its session.

```mermaid
sequenceDiagram
    participant Main as cargobay main
    participant App as app App
    participant WB as editor Workbench
    participant Wk as a worker thread
    participant WS as workspace folder,<br/>trust, session, settings
    participant Plat as platform Waker

    Main->>App: open_folder(FOLDER)
    App->>App: queue Job::OpenFolder: the path,<br/>the user data folder, and the<br/>home folder if it is absolute
    Main-)Wk: the job, on the job channel
    Wk->>WS: Folder::open(path):<br/>its canonical path
    Wk->>WS: TrustStore::load(data, home),<br/>then trust::check(folder, home)
    Wk->>WS: Session::load(data, folder)
    Wk->>WS: SettingsFile::workspace(folder,<br/>store): read only if a grant<br/>covers the folder and the<br/>check found nothing (ADR-0083)
    Wk-)Main: Done::Folder, on the result channel
    Wk->>Plat: wake(): wait_events<br/>returns Event::Woken
    Main->>App: finish(done, now), on the next turn
    alt the folder did not open
        App->>WB: notify: an error toast; the<br/>title strip stays NO FOLDER
    else it opened, untrusted until trusted below
        App->>WB: open_folder(tree, folder): the<br/>explorer, and the folder's name<br/>in the title strip
        WB-->>App: the top folder's ReadDirJob,<br/>queued as a job
        opt the folder has a session
            App->>App: a Job::Load for each of its files<br/>inside the folder; restore once<br/>every one has come back
        end
        alt no user data folder, so no store
            App->>WB: notify: a warning toast;<br/>untrusted, with no prompt
        else a grant covers it, and check found nothing
            App->>WB: trusted: set_editor_settings and<br/>a keymap with the folder's layer,<br/>its settings over the user's
        else no grant, refused, or a grant but check warns
            App->>WB: ask_trust(tree, root, verdict, now)
            WB-->>App: later, in a Reply,<br/>Request::Trust
            opt TrustAnswer::Trust
                App-)Wk: Job::Trust, through the loop:<br/>TrustStore::trust saves the grant<br/>in trust.toml, then the folder's<br/>settings are read
                Wk-)App: Done::Trusted, through the loop;<br/>its settings used as above
            end
        end
    end
    Note over Main,Plat: A job that panics sends Done::Panicked with its kind, shown<br/>as an error toast, and its worker goes on.
```

- **Don't trust** writes nothing: a grant that covers the folder, which
  may be a folder above it, stays in `trust.toml` (ADR-0082). The check
  runs each time a folder opens, since it looks only when it runs
  (ADR-0078).
- A session restores only its files inside the folder, by absolute paths
  with no `..`; a file that does not load is left out, with a warning in
  the log. The files the user opens meanwhile show after the restore.

## 9. A keystroke to pixels, on the main thread (built, and planned where an edit's work is sent off)

One key press, from the X server to the pixels on screen, all on the main
thread, which never waits on I/O, a child, a server or an agent
(`AGENTS.md` rule 6, `docs/01-architecture.md` → "Data flow"). Work that
could wait goes to other threads with a rope snapshot and the buffer's
version, and comes back as a message the loop reads on a later turn. The
binary shows `editor`'s workbench in the window and gives it the
window's input (M4.3, ADR-0082), so the flow is built, but for the work
an edit is to send to the syntax worker, a language server and an agent
(M6.2, M6.7, M9.4). Built are the main loop that waits on the window,
hands the workbench its input and renders (M3.8, ADR-0059, 8.3), and its
workers, whose results come back on a channel (M4.3, 8.4); the
workbench, which routes keys to its editors and has the other editors of
a buffer follow each edit (M4.13, ADR-0077); `Transaction` and `History`
(M1.2); the keymap engine, which resolves a key in its mode to a named
command (M4.6, ADR-0064); the editing commands, which run on every
cursor and commit through the history (M4.2, ADR-0065); the buffers,
whose `Buffer::edit` raises a buffer's version before an edit (M4.11);
the editor view (M4.1, ADR-0063); core's `InputEvent` (M0.2);
`platform`'s events (M2.2); `ui`'s routing of an event and its frames
with their damage (M3.1, ADR-0046); and `gui`'s painter of those frames
(M3.5, ADR-0048).

### 9.1 The key, to the focused editor

```mermaid
sequenceDiagram
    actor User
    participant Disp as X server
    participant Plat as platform events<br/>(built)
    participant Fe as gui Gui<br/>(built, M3.8)
    participant ML as app main loop and<br/>App (built, M3.8, M4.3)
    participant WB as editor workbench<br/>(built, M4.13)
    participant Ui as ui Tree: input<br/>and focus (built)

    Note over User,Ui: Built: the binary shows the workbench and gives it<br/>the window's input (M4.3), with core's InputEvent (M0.2),<br/>platform's events (M2.2), ui's routing (M3.1), the loop<br/>(M3.8), the view (M4.1), editing (M4.2) and the<br/>workbench (M4.13).
    ML->>Fe: wait_events(deadline,<br/>events)
    Fe->>Plat: wait_events: poll on<br/>the X connection<br/>and the self-pipe
    User->>Disp: presses a key
    Disp->>Plat: a key event on<br/>the X connection
    Plat-->>Fe: Event::Input: the Key from<br/>the key code, then the text<br/>from Xutf8LookupString
    Fe-->>ML: Event::Input with an<br/>InputEvent, core input (built)
    ML->>Fe: metrics(): the painter's<br/>FontMetrics at the window's<br/>scale (M4.3)
    ML->>WB: App::handle, then Workbench::handle(tree,<br/>buffers, event, now, metrics) (M4.3)
    WB->>Ui: Tree::handle(event)
    Ui->>Ui: to the focused node's Widget::event,<br/>the editor view's (M4.1), which leaves keys<br/>to the keymap (M4.2), then up through<br/>its ancestors until one handles it
    Ui-->>WB: a Response: the actions widgets<br/>emitted, and whether it was handled
    WB->>WB: typed text goes to the editor<br/>whose text has focus; the tabs',<br/>explorer's and dialogs' actions<br/>are the workbench's (M4.13)
```

### 9.2 The edit, and the work sent off

```mermaid
sequenceDiagram
    participant ML as app main loop and<br/>App (built, M3.8, M4.3)
    participant WB as editor workbench<br/>(built, M4.13)
    participant Keys as editor keymap<br/>engine (built, M4.6)
    participant Cmd as editor Editor (built, M4.2)<br/>and its Buffer (built, M4.11)
    participant Txt as text Transaction<br/>and History (built)
    participant Bg as syntax worker, lang,<br/>agent (M6.2, M6.7, M9.4)

    Note over ML,Bg: Built but the last send: Transaction and History (M1.2),<br/>the loop (M3.8), the keymap engine (M4.6), the editing<br/>commands (M4.2), the buffers (M4.11) and the workbench<br/>(M4.13), in the window (M4.3). Planned: M6.2, M6.7, M9.4.
    WB->>Keys: through the shell, a key no<br/>widget handled, in the current<br/>mode: the default keymap<br/>has one, vim mode adds<br/>the rest (M7.2)
    Keys-->>WB: a command id the shell<br/>does not run, such as<br/>editor.deleteLeft
    WB->>Cmd: Editor::run(tree, buffer, command,<br/>now, metrics), on the editor<br/>whose text has focus
    Cmd->>Cmd: Buffer::edit: the buffer's<br/>version goes up by one, and<br/>its Rope and History are lent
    Cmd->>Txt: Transaction::change_each(text,<br/>selection, an edit per cursor)
    Txt-->>Cmd: a Transaction
    Cmd->>Txt: History::commit(text, transaction,<br/>selection before, now,<br/>Group::Coalesce)
    Txt-->>Cmd: a Step: the change<br/>sets and the selection
    Cmd-->>WB: an Outcome with<br/>the change sets
    WB->>Cmd: follow(tree, buffer, changes) on<br/>each other editor of the buffer<br/>(M4.13, ADR-0077)
    WB-->>ML: a Reply: the Flow, and the requests<br/>App carries out: a job for the<br/>workers, or the window's clipboard (M4.3)
    Cmd-)Bg: a rope snapshot, a cheap clone,<br/>with the version: highlight,<br/>didChange, agent request
    Note over ML,Bg: The main thread sends, and never waits.<br/>A slow LSP server or agent adds 0 ms.
```

### 9.3 The frame, and a result on a later turn

```mermaid
sequenceDiagram
    participant ML as app main loop and<br/>App (built, M3.8, M4.3)
    participant View as editor view (built, M4.1)<br/>and ui Tree::frame (built)
    participant Fe as gui Gui: render<br/>(built, M3.8)
    participant Plat as platform events<br/>(built)
    participant Disp as X server
    participant Wk as app workers<br/>(built, M4.3)
    participant Bg as syntax worker, lang,<br/>agent (M6.2, M6.7, M9.4)

    Note over ML,Bg: Built but Bg: the binary shows the view (M4.3).<br/>The view (M4.1), ui's Tree::frame (M3.1), platform's present<br/>and Waker (M2.2), gfx (M2.3), font (M2.5), gui's painter<br/>(M3.5) and render (M3.8), and the workers (M4.3).
    ML->>Fe: render(tree)
    Fe->>View: Tree::frame(logical size,<br/>FontMetrics at the scale)
    View-->>Fe: a Frame: the draw<br/>list in logical units,<br/>and its damage, or None<br/>when nothing is damaged
    Fe->>Fe: Painter::paint: only<br/>the damaged rects, with<br/>gfx and font (M3.5)
    Fe->>Plat: present(the framebuffer's<br/>Pixels view, damage rects)
    Plat->>Disp: XPutImage
    Note over ML,Disp: Keystroke to pixels: p99 within 16 ms<br/>at 1920x1080 on the reference machine
    Wk-)ML: a Done, such as a save's with the version<br/>it was made for, on an mpsc channel, and<br/>the window's Waker, from Gui::waker,<br/>ends wait_events (M4.3)
    ML->>ML: App::finish on a later turn, after the<br/>input, at most 64 a turn (M4.3): a stale<br/>one is dropped, such as a save of a closed<br/>buffer, SaveReport::Stale (M4.11)
    Bg-)ML: a Msg with the version it was made<br/>for, and the Waker ends wait_events<br/>(M6.2, M6.7, M9.4)
    ML->>ML: handle_message on a later turn<br/>(M6.2, M6.7, M9.4): a result for an<br/>older version is dropped, as<br/>Buffers::is_current tells (M4.11)
```

## 10. An LSP request and a stale result (planned)

A completion request to rust-analyzer while the user goes on typing. Every
request carries the buffer version it was made for, and the loop drops a
result for an older version (`docs/01-architecture.md` → "The main loop",
`docs/subsystems/languages.md`). The flow is planned in M5.2, M6.1, M6.3
and M6.7, on the loop of M3.8, which since M4.3 takes the results its
workers send on a channel, woken by the window's `Waker`, after the
turn's input (8.3, 8.4). Earlier, the session started rust-analyzer as a child of
`toolchain`'s sessions (M5.2) and sent `initialize` with
`positionEncoding`, `utf-8` preferred and `utf-16` by default.

### 10.1 The requests, and a cancellation

```mermaid
sequenceDiagram
    actor User
    participant Ed as editor and completion<br/>popup (M6.3)
    participant Lang as lang session<br/>(M6.7)
    participant Txt as text positions<br/>(built)
    participant Rpc as rpc JSON-RPC<br/>client (M6.1)
    participant Ra as rust-analyzer, a child of<br/>toolchain sessions (M5.2)

    Note over User,Ra: planned M5.2, M6.1, M6.3, M6.7.<br/>The session has already sent initialize.
    User->>Ed: types, and the buffer<br/>is at version 8
    Ed->>Lang: the Step's change<br/>sets, version 8
    Lang->>Txt: byte offsets to LSP<br/>positions: byte_to_line_col<br/>with Unit::Utf16, or<br/>Unit::Byte for utf-8
    Lang->>Rpc: textDocument/didChange,<br/>version 8, incremental
    Rpc->>Ra: Content-Length framed,<br/>on its stdin
    Ed->>Lang: completion at the<br/>cursor, for version 8
    Lang->>Rpc: textDocument/completion,<br/>request A, made for version 8
    Rpc->>Ra: request A
    User->>Ed: types again, and the<br/>buffer is at version 9
    Ed->>Lang: the change sets,<br/>version 9
    Lang->>Rpc: didChange for version 9,<br/>then $/cancelRequest for A
    Rpc->>Ra: didChange,<br/>$/cancelRequest
    Lang->>Rpc: textDocument/completion,<br/>request B, made for version 9
    Rpc->>Ra: request B
```

### 10.2 The answers, and the stale one dropped

```mermaid
sequenceDiagram
    actor User
    participant Ed as editor and completion<br/>popup (M6.3)
    participant ML as app main loop<br/>(built, M3.8, M4.3)
    participant Rd as reader of the server's<br/>stdout (M6.1)
    participant Ra as rust-analyzer, a child of<br/>toolchain sessions (M5.2)

    Note over User,Ra: planned M5.2, M6.1, M6.3. codec json (M1.4),<br/>the loop (M3.8), and its workers' channel of<br/>results and the Waker (M4.3) are built.
    Ra-->>Rd: the answer to A, or<br/>its cancellation error
    Rd->>Rd: framing, and parsing<br/>with codec json and<br/>its limits (built)
    Rd-)ML: a Msg: the result<br/>of A, for version 8
    ML->>ML: the buffer is at<br/>version 9, so it<br/>is dropped
    Ra-->>Rd: the answer to B
    Rd-)ML: a Msg: the result<br/>of B, for version 9
    ML->>Ed: the items, their ranges<br/>converted back to byte<br/>offsets through text
    Ed->>User: the completion popup
```

## 11. Installing a managed tool (planned)

Installing rustup from the Toolchains panel (ADR-0002,
`docs/subsystems/toolchains.md`): the plan and its licenses first, nothing
before the user confirms, the download through a `curl` child, and the
SHA-256 check before anything from it runs. `editor`'s row in the
dependency matrix does not list `toolchain`, so the panel reaches it
through `app`, which may use every crate. The flow is planned in M3.4,
M5.1, M5.2, M5.3, M5.4, M5.5 and M5.6; SHA-256 in `core::hash` is built
(M0.2, ADR-0016). The core binary opens no sockets: `curl` does the HTTPS
(`AGENTS.md` rule 8). rust-analyzer then comes from `rustup component add
rust-analyzer` (M5.5).

A step that needs `sudo` or an admin prompt, such as git's package-manager
plan (M5.5), is never elevated silently: `app` puts the command in the
integrated terminal (`editor`'s terminal panel, M5.4), where the user
reads it, presses Run and answers the prompt there.

### 11.1 The plan, and the user's answer

```mermaid
sequenceDiagram
    actor User
    participant Panel as editor Toolchains<br/>panel (M5.6)
    participant App as app wiring<br/>(M3.4)
    participant Plan as toolchain install<br/>(M5.3)
    participant Reg as toolchain descriptor,<br/>detect, registry (M5.1)

    Note over User,Reg: planned M3.4, M5.1, M5.3, M5.6
    User->>Panel: Install, on<br/>the rustup card
    Panel->>App: the action
    App->>Plan: a plan for rustup
    Plan->>Reg: rustup's descriptor in<br/>toolchains/: the source,<br/>its SHA-256 pin, where<br/>its license text is
    Reg-->>Plan: the descriptor
    Plan-->>App: the steps, sources,<br/>sizes and licenses
    App->>Panel: the plan
    Panel->>User: every step and the<br/>license text, before<br/>anything runs
    alt the user cancels
        Panel->>Panel: nothing runs
    else the user confirms
        Panel->>App: run the plan
        App->>Plan: run it, on a worker (11.2)
    end
```

### 11.2 The download, and its check

```mermaid
sequenceDiagram
    participant Plan as toolchain install<br/>(M5.3)
    participant Dl as toolchain download<br/>(M5.3)
    participant Hash as core hash<br/>Sha256 (built)
    participant Proc as toolchain process<br/>(M5.2)
    participant Curl as curl

    Note over Plan,Curl: planned M5.2, M5.3. SHA-256 in<br/>core hash is built (M0.2, ADR-0016).
    Plan->>Dl: download rustup-init<br/>from its official URL
    Dl->>Proc: Spawn curl: an argv vector,<br/>an explicit environment,<br/>a timeout
    Proc->>Curl: --proto =https --tlsv1.2<br/>--fail --location,<br/>to a temp file
    Curl-->>Proc: exit status
    Proc-->>Dl: the temp file
    Dl->>Hash: the file's SHA-256
    Hash-->>Dl: the digest
    alt the digest is not the descriptor's pin
        Dl->>Dl: delete the file
        Dl-->>Plan: a checksum mismatch, and<br/>nothing from the file runs
    else it matches
        Dl-->>Plan: the checked file (11.3)
    end
```

### 11.3 The install, and the result

```mermaid
sequenceDiagram
    participant Panel as editor Toolchains<br/>panel (M5.6)
    participant App as app wiring<br/>(M3.4)
    participant Plan as toolchain install<br/>(M5.3)
    participant Proc as toolchain process<br/>(M5.2)
    participant Inst as rustup-init
    participant Reg as toolchain descriptor,<br/>detect, registry (M5.1)

    Note over Panel,Reg: planned M3.4, M5.1, M5.2, M5.3, M5.6
    Plan->>Proc: run rustup-init as the<br/>user, never elevated
    Proc->>Inst: an argv vector, an<br/>explicit environment
    Inst-->>Proc: exit status
    Plan->>Reg: detect again: rustup<br/>--version, with a timeout
    Reg-->>Plan: Found, with its<br/>path and version
    Plan-)App: the result, as a message<br/>to the main loop
    App->>Panel: the card's new state
```

## 12. An agent's edit proposal (planned)

An edit proposal from a language agent over CAP (ADR-0009, Proposed until
M9.1; `docs/subsystems/agents.md`). Cargobay assembles every byte the agent
sees, the agent can only propose, and the user reviews the proposal as a
diff before it touches the buffer. The flow is planned in M5.2, M6.1,
M9.3, M9.5 and M9.6; the agent was spawned through `toolchain`'s sessions
and sent `initialize` with `tapVersion` 0.1.

### 12.1 Consent, and the context

```mermaid
sequenceDiagram
    actor User
    participant Chat as editor chat panel<br/>and proposals (M9.5)
    participant Host as agent host<br/>and cap (M9.3)
    participant Cons as agent consent<br/>(M9.3)
    participant Ctx as agent context<br/>(M9.3)

    Note over User,Ctx: planned M9.3, M9.5
    User->>Chat: an instruction, for<br/>a range of the buffer
    Chat->>Host: propose edits: the<br/>instruction, the uri,<br/>the range
    Host->>Cons: is proposeEdits granted<br/>to this agent in<br/>this workspace?
    alt no grant yet
        Cons-->>Host: not yet
        Host-->>Chat: consent needed
        Chat->>User: once, always<br/>or never?
        User-->>Chat: the answer
        Chat->>Cons: record it, for this<br/>workspace and agent
    end
    Host->>Ctx: build the request's<br/>context
    Ctx->>Ctx: prefix and suffix windows,<br/>open buffers and symbols<br/>only when granted, size caps
    Ctx->>Ctx: leave out what<br/>.cargobayignore or<br/>the deny-list matches
    Note over Ctx: Deny-list: .env*, *.pem, *.key,<br/>*.jks, *.keystore, *.p12, *.p8,<br/>*.mobileprovision, id_*,<br/>keystore.properties, .git/, and<br/>files the user marks private.<br/>An untrusted workspace (ADR-0014)<br/>sends only the focused buffer,<br/>with consent.
    Ctx-->>Host: the context (12.2)
```

### 12.2 The request, and the user's review

```mermaid
sequenceDiagram
    actor User
    participant Chat as editor chat panel<br/>and proposals (M9.5)
    participant Host as agent host<br/>and cap (M9.3)
    participant Rpc as rpc JSON-RPC<br/>(M6.1)
    participant Agt as agent process, such<br/>as cb-agent-claude (M9.6)
    participant Hist as text History<br/>(built)

    Note over User,Hist: planned M5.2, M6.1, M9.3, M9.5, M9.6.<br/>History is built (M1.2).
    Host->>Rpc: cap/proposeEdits with<br/>instruction, uri and range
    Rpc->>Agt: Content-Length framed,<br/>on the agent's stdin
    Agt-->>Rpc: an LSP-shaped<br/>WorkspaceEdit
    Rpc-->>Host: the parsed result
    Host->>Host: validate its sizes, ranges<br/>and document version,<br/>never run or render its text
    alt invalid, or for an older version
        Host-->>Chat: dropped
    else valid
        Host-->>Chat: the proposal
        Chat->>User: shows it as a diff
        alt the user accepts
            Chat->>Hist: commit it as one Transaction,<br/>with Group::Command:<br/>one undo step
        else the user rejects
            Chat->>Chat: the buffer<br/>is unchanged
        end
    end
```

## 13. Building and signing an Android APK (planned)

A release APK from the Gradle-free pipeline, signed by `apksigner`
(ADR-0007, Proposed until M10.3; `docs/subsystems/mobile.md`). The
keystore password stays in memory as a `SecretArg` and reaches `apksigner`
on its standard input, never on argv. The flow is planned in M5.2, M10.1,
M10.2, M10.3, M10.5 and M10.6. An AAB uses `bundletool build-bundle`,
then `jarsigner` with `-storepass:env NAME`, then `jarsigner -verify`.

### 13.1 Building the APK

```mermaid
sequenceDiagram
    actor User
    participant Panel as editor build<br/>artifacts panel (M10.6)
    participant Direct as mobile android<br/>direct (M10.5)
    participant Sign as mobile android<br/>sign (M10.3)
    participant Proc as toolchain process<br/>(M5.2)
    participant Sdk as JDK and SDK<br/>build-tools,<br/>managed (M10.1)

    Note over User,Sdk: planned M5.2, M10.1, M10.2, M10.3, M10.5, M10.6
    User->>Panel: build a release APK
    Panel->>Direct: run the pipeline of<br/>cargobay-android.toml
    Direct->>Proc: aapt2 compile the resources,<br/>aapt2 link against android.jar
    Proc->>Sdk: argv vectors
    Direct->>Proc: javac, then d8. A Rust app:<br/>cargo build --release with<br/>the NDK's clang as linker
    Proc->>Sdk: argv vectors
    Direct->>Direct: assemble the APK zip,<br/>codec zip (M10.2)
    Direct->>Proc: zipalign -p 4
    Proc->>Sdk: zipalign
    Direct->>Sign: sign the aligned<br/>APK, with the keystore<br/>and key alias (13.2)
```

### 13.2 Signing it, and verifying the signature

```mermaid
sequenceDiagram
    actor User
    participant Panel as editor build<br/>artifacts panel (M10.6)
    participant Sign as mobile android<br/>sign (M10.3)
    participant Sec as toolchain secret<br/>(M5.2)
    participant Proc as toolchain process<br/>(M5.2)
    participant Sdk as JDK and SDK<br/>build-tools,<br/>managed (M10.1)

    Note over User,Sdk: planned M5.2, M10.1, M10.3, M10.6
    Sign-->>Panel: the keystore password<br/>is needed
    Panel->>User: asks for it,<br/>once a session
    User-->>Panel: the password
    Panel->>Sign: the password
    Sign->>Sec: hold it as a SecretArg,<br/>in memory only, redacted<br/>in logs and Debug
    Sign->>Proc: apksigner sign<br/>--ks-pass stdin
    Proc->>Sdk: start apksigner, with<br/>no secret on its argv
    Proc->>Sdk: the password,<br/>on its stdin
    Sdk-->>Proc: exit status
    Sign->>Proc: apksigner verify<br/>--verbose
    Proc->>Sdk: apksigner verify
    Sdk-->>Proc: the verifier's<br/>output and status
    Proc-->>Sign: the result
    Sign-->>Panel: the signed APK and<br/>its verification
    Note over User,Sdk: Cargobay never reads the keystore. A test checks<br/>that no constructed argv holds a secret (M10.3).
```

## 14. A tooltip's delay and its owner's timer (M3.4)

`ui` has no clock (ADR-0052), so the delay before a tooltip shows is its
owner's timer, one of the deadlines of the main loop's `next_deadline`
(`docs/01-architecture.md` → "The main loop"). After each event it
handles and each frame it draws, the owner asks `Tree::tooltip_target`
which node's tooltip should show now, and compares it with the target it
saw last. `ui`'s side is built (M3.3), as `Tooltip`'s rustdoc describes
it, and so is its owner: `editor`'s shell (M3.4, ADR-0060), whose
`Shell::update` the app's main loop (M3.8) calls after each event and
each frame, and whose `next_deadline` it waits for. Read from
`crates/editor/src/shell.rs`: the delay is 500 ms for the pointer, and
none for keyboard focus.

```mermaid
sequenceDiagram
    actor User
    participant ML as editor Shell, from<br/>the app's main loop
    participant Ui as ui Tree
    participant Tip as ui Tooltip

    User->>ML: the pointer comes to rest<br/>on a button with a tooltip
    ML->>Ui: handle(MouseMove)
    Ui-->>ML: a Response
    ML->>Ui: tooltip_target()
    Ui-->>ML: a TooltipTarget: the button,<br/>TooltipCause::Pointer
    Note over ML,Ui: The target changed from none, so update sets the<br/>timer in next_deadline: 500 ms for the pointer,<br/>none for focus (TOOLTIP_DELAY).
    loop each turn before the deadline
        ML->>Ui: handle(event), then frame
        ML->>Ui: tooltip_target()
        Ui-->>ML: the same target, so<br/>the timer runs on
    end
    ML->>ML: update at the deadline:<br/>the timer fired
    ML->>Ui: tooltip_target()
    Ui-->>ML: still the button
    ML->>Tip: Tooltip::open(tree, button)
    Tip->>Ui: open_overlay(its view, Modeless,<br/>Anchor::node(button, Below,<br/>Start, TOOLTIP_GAP))
    Ui-->>Tip: the overlay's root
    Tip-->>ML: the tooltip
    Note over Ui,Tip: The pointer on the tooltip counts as on its<br/>button, so the target stays (WCAG 1.4.13).
    alt the pointer leaves the button and its tooltip, or focus moves to another node
        ML->>Ui: handle(MouseMove elsewhere)
        ML->>Ui: tooltip_target()
        Ui-->>ML: none, or another node
        ML->>Ui: close_overlay(the tooltip)
    else the user presses Escape
        ML->>Ui: handle(KeyDown Escape)
        Ui->>Tip: Escape first, to the open<br/>tooltip still anchored to its node
        Tip-->>Ui: emits Dismiss
        Ui-->>ML: a Response: Dismiss<br/>from the tooltip
        ML->>Ui: tooltip_target()
        Ui-->>ML: none, until the pointer or<br/>focus moves to another node
        ML->>Ui: close_overlay(the tooltip)
    end
```

- The workbench shows toasts since M4.3 (`Workbench::notify`,
  ADR-0082), but gives them no timeout, which no task names yet: each
  stays until the user closes it, or a newer one closes it when four
  show. A timeout would run the same way: its
  owner asks `Toast::held` after each turn, holds off its timer while
  that is true, and closes the toast with `Toast::close` when the timer
  fires ([`data-flow-and-state.md`](data-flow-and-state.md), section 14).
- The shell inside the workbench keeps this timer: `Workbench::update`
  and `Workbench::next_deadline` call the shell's, which the main loop
  reaches through `App` since M4.3.

## Sources

- `xtask/src/main.rs`, `check.rs`, `cargo.rs`, `deps.rs`, `layers.rs`,
  `crates.rs`, `metadata.rs`, `ucd.rs`, `workflows.rs`, `fuzz.rs`,
  `golden.rs`, `theme.rs`
- `crates/core/src/testing/fuzz.rs`, `fuzz/engine.rs`, `fuzz/paths.rs`
- `crates/codec/tests/fuzz.rs`, `crates/text/tests/fuzz.rs`,
  `crates/gfx/tests/golden.rs`, `crates/font/tests/golden.rs`,
  `crates/gui/tests/golden.rs`, `crates/gui/tests/controls/mod.rs`,
  `crates/gui/tests/components/mod.rs`, `crates/gui/tests/overlays/mod.rs`
- `crates/text/src/file.rs`, `encoding.rs`, `transaction.rs`,
  `history.rs`, `pos.rs`, `lib.rs`
- `crates/workspace/src/buffers.rs`, `crates/workspace/tests/buffers.rs`;
  `crates/platform/src/file.rs`
- `crates/editor/src/edit.rs`, `workbench.rs`, `workbench/dialogs.rs`
- `crates/core/src/cli.rs`, `input.rs`, `hash.rs`
- `crates/app/src/main.rs`, `app.rs`, `jobs.rs`, `workers.rs`,
  `settings.rs`, `crates/app/README.md`
- `crates/gui/src/frontend.rs`, `first_frame.rs`, `paint.rs`
- `crates/ui/src/input.rs`, `draw.rs`, `tree.rs`, `theme.rs`,
  `overlay.rs`, `widgets/tooltip.rs`, `widgets/toast.rs`;
  `themes/cargobay-dark.toml`
- `AGENTS.md` (rules 2, 6, 7 and 8)
- `docs/00-overview.md` → "Performance budgets"
- `docs/01-architecture.md` → "Dependency matrix", "The main loop", "Data
  flow", "Threading model"
- `docs/03-platforms.md` → "Linux"
- `docs/04-quality.md` → "Golden frames", "Fuzz smoke", "`xtask` checks"
- `docs/subsystems/frontends.md`, `sys-and-platform.md`, `rendering.md`,
  `ui-and-theme.md`, `editor.md`, `languages.md`, `toolchains.md`,
  `agents.md`, `mobile.md`
- `docs/decisions.md`: ADR-0002, ADR-0007, ADR-0009, ADR-0012, ADR-0014,
  ADR-0016, ADR-0017, ADR-0020, ADR-0025, ADR-0027, ADR-0029, ADR-0044,
  ADR-0045, ADR-0046, ADR-0047, ADR-0048, ADR-0052, ADR-0068, ADR-0069,
  ADR-0070, ADR-0077, ADR-0078, ADR-0082
- `docs/roadmap.md`: the tasks named in each section
