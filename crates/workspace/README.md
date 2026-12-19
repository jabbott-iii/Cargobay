# cargobay-workspace

The project model under the editor: workspace folders and ignore rules,
workspace trust, layered settings, the file tree, project search, open
buffers and session state.

It is part of [Cargobay](https://github.com/jabbott-iii/Cargobay), where
`editor`, `lang` and `agent` use it; its buffers are `cargobay-text`
documents, and its settings are TOML read with `cargobay-codec`.

Layer 2, services. It may use `core`, `platform`, `codec`, `text` and
`regex`, as its row of the dependency matrix in
[`docs/01-architecture.md`](../../docs/01-architecture.md) says, and it
uses each of them.

## Status

Version 0.2, which a release tag publishes on crates.io (ADR-0076): the
API changes as the roadmap needs.

Built, with the roadmap task that built it:

- `folder`: a workspace root opened by its canonical path, its
  `.cargobay/` folder, and its ignore files: a `.gitignore` or a
  `.cargobayignore` in any folder, and the root's `.git/info/exclude`,
  read as gitignore(5) says Git reads them, on bytes, with case kept.
  `.git` is always ignored, nothing inside an ignored folder can be
  included again, and a `.cargobayignore` wins over every `.gitignore`.
  Each pattern is matched without backtracking, in time proportional to
  the path's length times the pattern's. An ignore file is untrusted
  input: it must be a regular file, in a folder reached from the root,
  neither through a symbolic link, of at most 256 KiB, 10,000 patterns
  and 4,096 bytes a pattern, and the files one `Ignore` holds at most
  1 MiB together — M4.7 (ADR-0067).
- `trust`: the folders the user trusts (ADR-0014), in `trust.toml` in the
  user data folder; a grant trusts its folder and every folder inside it,
  a folder is untrusted until then, and a trust file that cannot be used
  grants nothing and is never overwritten — M4.7.
- the folders `trust` never trusts: the root folder, the home folder,
  which the store learns when it is loaded and compares as given and by
  canonical path, and a folder that holds it. Trusting one fails with
  `WorkspaceError::TrustRefused` and writes nothing, and a grant of one
  written into the file by hand trusts nothing, is logged at each read
  and can be revoked. `trust::check` gives the trust prompt its verdict
  on a folder: refused, or allowed with a warning for each folder from
  it up to the root that someone else may change (others may write it,
  an access control list may let others write it, a group other than
  the user's own private one may write it, another user owns it, its
  owner or group is the overflow id, or its metadata cannot be read),
  read through `platform::file`. Only an absolute home folder counts.
  The check compares paths and looks once, so a bind mount of the home
  folder is not refused — M4.14 (ADR-0070, ADR-0077, ADR-0078).
- `settings`: typed settings that each part of Cargobay declares in a
  `Schema` (a boolean, a whole number in a range, a string from a list of
  choices, or a table), in layers: the defaults, the user's
  `settings.toml`, and a folder's `.cargobay/settings.toml`, which is not
  even read until the folder is trusted, and never through a symbolic
  link. A value that is not valid falls
  back to the layer below with a warning naming the file and the key; a
  value written back goes through `codec::toml`'s document model, so the
  file keeps its comments and unknown keys, and is saved through a
  temporary file and a rename — M4.7.
- two fuzz targets, `ignore` and `settings` (which also reads its input
  as a trust file), in `tests/fuzz.rs` — M4.7.
- `buffers`: open buffers keyed by canonical path, each a rope and its
  undo history, loaded and saved by jobs that a worker runs, so the main
  thread never waits on a file, each result carrying the buffer and
  version it was made for so that a stale one is dropped. A file of more
  than 16 MiB opens read-only until made editable, and one with bytes
  that are not text stays read-only. A save writes a temporary file, then
  compares the file it would replace (its link count, owner and group,
  through `platform::file`) with the temporary file's real owner and
  group, and when the rename would split a hard link or change the owner
  or group, or it cannot tell, it removes the temporary file and asks:
  write in place, save as a new file, or cancel — M4.11 (ADR-0068,
  ADR-0069).
- an answer to a save's question is for that question alone: only the
  question makes one (`SaveQuestion::write_in_place` and
  `save_as_new_file`), naming its buffer and save; the buffer keeps the
  question until its next save, which takes it, so an answer is used
  once, any other runs as a checked save, and another buffer's is
  refused; "write in place" writes only into the file asked about, by the
  identity of the file it opened (device, inode number and birth time,
  `platform::file::FileId`), and "save as a new file" renames only when
  the question asked again is the one answered — M4.12 (ADR-0070).
- `files`: a folder's file tree, read a folder at a time by jobs, each
  entry with its kind (a link shown, never followed) and its ignore state
  from the ignore files above it, at most 10,000 entries a folder —
  M4.11.
- `session`: the editors a folder had open, their splits, selections and
  scroll, in one TOML file a folder under `sessions/` in the user data
  folder, named from the folder's canonical path, which the file holds
  and loading checks; read within limits, never panicking, with the fuzz
  target `session` — M4.11 (ADR-0068).
- `search`: project search, a job a worker runs over the folder's files
  that the ignore rules include, never through a link, in the explorer's
  order, with queries read as Visual Studio Code reads them (literal and
  ignoring case unless match case, whole word or regular expression is
  on); it skips files over 16 MiB and binary files, searches an open
  buffer's unsaved text, hands each file's matches to its caller as it
  goes, stops at 10,000 matches or when told, and drops results of an
  older search or an older buffer version; the walk holds only the
  ignore files on its path, keeps the explorer's 10,000 entries a
  folder, goes at most 256 folders deep, holds at most 100,000 entries
  at once, and can be stopped between any two entries, or within a
  chunk of a file's text — M4.15 (ADR-0085).
- the file finder's index in `files`: every file the ignore rules
  include, at most 100,000 and 16 MiB of paths, read by a job the next
  read stops, and a ranking of it for each query, run by another that a
  newer query stops, which prefers the file's name, word starts and
  runs, keeping only the latest query's — M4.15 (ADR-0085).
- `search::Pattern::find_iter_until`, the matches in a rope until a stop
  flag is set, which `cargobay-editor`'s find in a file runs its jobs
  with, so a newer search stops an older one — M4.16 (ADR-0088).
- every file read but a buffer's load through `cargobay-platform`'s
  opens: a folder's files
  (search's, its ignore files and its `.cargobay/settings.toml`) beneath
  its root, refusing a symbolic link at every name, so that a link or a
  pipe that another program swaps in after a file's check is never
  followed or waited on; the user's own settings, the session and the
  trust store following links as before, but never waiting on a pipe;
  and a file past its size limit never read. Off Linux, until M11.8 and
  M12.2, a file is still read by name after its check — M4.17
  (ADR-0087, ADR-0089).
- the folder's root held open: `Folder::open` holds it with
  `cargobay-platform`'s `file::Root`, one descriptor its clones share,
  and every read beneath it starts there rather than from the root's
  path, so a program that swaps the whole root for a link after it opened
  cannot make a read come from another folder; the root is opened one
  name at a time, refusing a link at any name of its canonical path, so
  the folder held is the one that path named; two folders are equal when
  their canonical paths are. Off Linux, until M11.8 and M12.2, a folder
  holds no root — M4.18 (ADR-0090, ADR-0091, ADR-0092).
- a buffer's load beneath its folder's root: `Buffers::open_in` loads a
  folder's file only when its canonical path is inside the folder
  (`WorkspaceError::NotInFolder`), opening it from the root the folder
  holds open, refusing a symbolic link at every name and never waiting
  on a pipe, then decoding it with `cargobay-text`'s `load_opened`; a
  file of no folder (`Buffers::open`), its path's links followed when it
  is canonicalized, opens beneath its parent folder held open the same
  way, so a buffer holds the text of the file it is named after. Off
  Linux, until M11.8 and M12.2, both load by the canonical path — M4.19
  (ADR-0090, ADR-0094).
- a buffer's save beneath its folder's root: a buffer that
  `Buffers::open_in` opened or found keeps its folder, and its saves, in
  every `SaveMode`, take the checked save's steps through
  `cargobay-platform`'s `file::Place`, writing the text with
  `cargobay-text`'s `encoding::encode`, so a symbolic link that another
  program puts at the file's path, or at a folder on its way, cannot make
  a save write, rename or remove a file outside the folder; a link or
  anything but a regular file at the file's name is
  `WorkspaceError::NotRegularFile`, and a link on its way
  `WorkspaceError::NotBrowsable`. A buffer of no folder saves by its
  path, following links; so does every buffer off Linux, until M11.8 and
  M12.2 — M4.20 (ADR-0093, ADR-0095).
- `watch`: a `Watcher`, run on a thread of its own, that watches the
  folders a folder's ignore rules include, walked as search walks them,
  and the folders of files it is given, for those names alone; it
  follows folders made, removed and renamed and ignore files changed;
  gathers changes until 100 ms pass with none, at most 1 s, and reports
  them as paths, or as everything past 10,000 or after an overflow; and
  polls every 2 s a folder past the system's limit on watches, which it
  reports once with the fix, or a folder that is missing; at most 100,000
  folders and 100,000 polled entries. And in
  `buffers`, a file changed on disk: `Buffers::check` and
  `Buffers::reload`, a job that reads the file as a load does and
  compares it with the text last loaded or saved; a buffer with no
  unsaved changes reloaded as one undo step; one with them marked
  `Disk::Changed`, its save refused with `WorkspaceError::ChangedOnDisk`
  until the answer "overwrite" to that change (`SaveMode::Overwrite`);
  a file gone marked `Disk::Deleted`, and made again by a save — M4.21
  (ADR-0097).

Not yet, with the roadmap task that adds it:

- the watcher's thread in the binary, the question in the window,
  reloading the settings, and the explorer and the finder following
  changes — M4.5.

Tasks and their state are in [`docs/roadmap.md`](../../docs/roadmap.md).

## Usage

A buffer opened, edited through its history, and saved. Each job runs on
a worker in the binary; here they run in place. A real file's save may
come back as `SaveReport::Asks`, which the caller answers by saving again
with the mode the question makes for the user's answer
(`SaveQuestion::write_in_place` or `save_as_new_file`), so that it is for
the file asked about.

```rust
use std::time::Instant;
use cargobay_text::{Group, Place, Selection, Transaction};
use cargobay_workspace::buffers::{Buffers, SaveMode, SaveReport};

let dir = std::env::temp_dir().join(format!("cargobay-readme-{}", std::process::id()));
std::fs::create_dir_all(&dir)?;
let path = dir.join("notes.md");
std::fs::write(&path, "# Notes\n")?;

let mut buffers = Buffers::new();
let job = buffers.open(&path); // a worker calls `job.run()`
let id = buffers.finish_load(job.run())?.id;

let buffer = buffers.get_mut(id).expect("open");
let (text, history) = buffer.edit()?;
let caret = Selection::caret(text.len());
let typed = Transaction::change_each(text, &caret, |at| {
    Some((at.head..at.head, "more\n", Place::End))
})?;
history.commit(text, typed, &caret, Instant::now(), Group::New)?;

let job = buffers.save(id, SaveMode::Check)?; // a worker calls `job.run()`
match buffers.finish_save(job.run()) {
    SaveReport::Saved { .. } => assert_eq!(std::fs::read_to_string(&path)?, "# Notes\nmore\n"),
    // On a system whose file metadata `platform` cannot read yet: the
    // user's answer, made from the question.
    SaveReport::Asks { question, .. } => {
        let job = buffers.save(id, question.save_as_new_file())?;
        assert!(matches!(buffers.finish_save(job.run()), SaveReport::Saved { .. }));
    }
    other => panic!("{other:?}"),
}
std::fs::remove_dir_all(&dir)?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

A schema, the user's settings over the defaults, and a value written back
in memory with the file's comment kept. `SettingsFile::user` and
`SettingsFile::write` do the same with the files on disk, on a worker.

```rust
use cargobay_workspace::settings::{Kind, Schema, Scope, Settings, SettingsFile, Source, Value};

let mut schema = Schema::new();
schema.add("ui.side_panel", Kind::Bool { default: true })?;
schema.add("editor.tab_size", Kind::Integer { default: 4, min: 1, max: 16 })?;

let text = "# mine\n[editor]\ntab_size = 99\n";
let mut user = SettingsFile::from_bytes(Scope::User, "settings.toml", Some(text.as_bytes()));
let settings = Settings::resolve(&schema, Some(&user), None);
assert_eq!(settings.integer("editor.tab_size"), Some(4)); // 99 is out of range
assert_eq!(settings.warnings().len(), 1);

user.set(&schema, "editor.tab_size", &Value::Integer(2))?;
let saved = user.document().map(|document| document.as_str());
assert_eq!(saved, Some("version = 1\n\n# mine\n[editor]\ntab_size = 2\n"));
let settings = Settings::resolve(&schema, Some(&user), None);
assert_eq!(settings.source("editor.tab_size"), Some(Source::User));
# Ok::<(), cargobay_workspace::WorkspaceError>(())
```

A project search, run in place here and on a worker in the binary. Each
file's matches reach the caller's function as the search finds them; the
owner keeps only those `ProjectSearch::accepts`.

```rust
use std::ops::ControlFlow;
use cargobay_workspace::buffers::Buffers;
use cargobay_workspace::folder::Folder;
use cargobay_workspace::search::{End, ProjectSearch, Query};

let dir = std::env::temp_dir().join(format!("cargobay-readme-search-{}", std::process::id()));
std::fs::create_dir_all(&dir)?;
std::fs::write(dir.join("notes.md"), "a rope\nRopes\n")?;

let mut query = Query::new("rope");
query.whole_word = true;
let buffers = Buffers::new();
let mut search = ProjectSearch::new();
let job = search.start(&Folder::open(&dir)?, query.compile()?, &buffers);
let mut found = Vec::new();
let done = job.run(|results| {
    if search.accepts(&results, &buffers) {
        found.extend(results.matches().iter().map(|m| (m.line, m.column)));
    }
    ControlFlow::Continue(())
});
assert_eq!(found, [(0, 2)]); // `Ropes` is not the whole word
assert!(search.finish(&done));
assert_eq!(done.summary().end, End::Finished);
std::fs::remove_dir_all(&dir)?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Documentation

- Design: [`docs/subsystems/editor.md`](../../docs/subsystems/editor.md)
  → `cargobay-workspace`
- Decisions in [`docs/decisions.md`](../../docs/decisions.md): ADR-0067
  (M4.7's folders, ignore files, trust and settings); ADR-0068 (sessions
  in the user data folder; a save that would change a file's links, owner
  or group asks; large files load whole and open read-only); ADR-0069 (the
  save compares its own temporary file with the file just before the
  rename); ADR-0070, ADR-0077 and ADR-0078 (the folders never trusted,
  and the check of a folder before it is trusted); ADR-0014
  (untrusted until trusted); ADR-0013 (settings are TOML); ADR-0031
  (the document model keeps the text it does not change); ADR-0025 (the
  atomic save follows links).
- API reference: `cargo doc -p cargobay-workspace --open`

## Rules

- `unsafe` is denied by the workspace lint, and in doc tests by the crate
  root's `#![doc(test(attr(forbid(unsafe_code))))]` (ADR-0036);
  `cargo xtask unsafe-audit` checks both.
- Ignore files, settings, trust and session files are parsers of
  untrusted input: they take limits, never panic, and have fuzz targets
  (ADR-0027). A workspace's own settings are read only once it is trusted
  (ADR-0014).
- The root folder, the home folder and a folder holding it are never
  trusted, whatever a caller or the trust file asks (ADR-0077).
- Reading and writing files blocks, so it runs on workers, never on the
  main thread (`AGENTS.md` rule 6): `buffers` and `files` hand out jobs
  for that, and never touch the file system themselves.
- The file tree reads a folder only when it is reached from the root
  without a symbolic link, as Git reads ignore files.
- Path-scoped rules in `.claude/rules/`:
  [`dependencies.md`](../../.claude/rules/dependencies.md) for its
  `Cargo.toml`.

## Checks

```bash
cargo test -p cargobay-workspace
cargo xtask fuzz-smoke --target ignore
cargo xtask fuzz-smoke --target settings
cargo xtask fuzz-smoke --target session
cargo xtask bench workspace
```

`cargo xtask ci` runs the whole gate.

## License

Apache License 2.0: see [LICENSE](LICENSE) and [NOTICE](NOTICE).
