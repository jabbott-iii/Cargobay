# Cargobay — zero-dependency IDE (Rust; Linux, macOS, Windows)

**Status:** in development, at version 0.2: `cargo cb` opens a window on
Linux and runs the event-driven main loop, showing the workbench in
jabbott.dev's look; `cargo cb -- FOLDER` opens a folder in it, untrusted
until the user trusts it, whose files open from the explorer, are edited
and saved, and whose session is kept (M2.6, M3.8, M3.4, M4.3), with
find and replace in a file (M4.16), and the Search view and the file
finder (M4.4). Language features and the other views come with their
tasks.
`docs/roadmap.md` ticks each task once it is done and verified.

- **Built:** the guarded workspace and its checks (M0.1–M0.4,
  M0.9–M0.11), with doc tests that forbid `unsafe` outside `sys` and
  `platform` (M0.15), the performance budgets, confirmed on the reference machine
  (M0.5), the contribution workflow and a README in every member (M0.6),
  in Nadir's shape with copies of `LICENSE` and `NOTICE` (M0.13),
  diagrams of the design and the code in `diagrams/` (M0.12),
  the CI supply chain and its check (M0.8), license headers on the
  source files and their check (M0.7), the foundations in `cargobay-core`
  (M0.2) and its path helpers (M1.8), JSON and JSONC (M1.4), TOML 1.1 (M1.7) and its document model,
  which writes edits back and keeps the rest (M1.5), in `cargobay-codec`,
  and in `cargobay-text` the rope, positions and grapheme boundaries
  (M1.1), selections, change sets and the undo tree (M1.2), and encodings,
  loading and the atomic save (M1.3); the fuzzer, with `cargo xtask
  fuzz-smoke` and targets for JSON, TOML and the text decoder (M1.6);
  the benchmark harness, with `cargo xtask bench`, the text engine's
  suites and their baseline on the reference machine (M1.9); and in
  `cargobay-sys` the first declarations for the Linux window, its events
  and its presentation: the loader, `poll` and `pipe2` from libc, and
  Xlib's types and a table of its functions to be loaded at run time
  (M2.1); and in `cargobay-platform`, on Linux through X11, a window, its
  events with key codes, typed text and a waker other threads can use,
  and presenting the damaged parts of a frame, over a local Unix socket
  only (M2.2, ADR-0039), with what that needs added to `cargobay-sys`;
  and the clipboard's `CLIPBOARD` and `PRIMARY` selections through the
  window's events, and the user's folders from the XDG variables and the
  tools' from their own (`ANDROID_HOME`, `RUSTUP_HOME`) (M2.7, ADR-0042);
  and in `cargobay-gfx` the CPU rasterizer: a premultiplied BGRA8
  framebuffer, rects, hairlines, borders, brackets and anti-aliased
  polygons, lines, cut corners and pills, blending and layer opacity,
  clipping, image and glyph-mask blits, damage merging and frame diffing,
  and jabbott.dev's backdrop with its blurred copy (M2.3, ADR-0011);
  and QOI in `cargobay-codec`, with its fuzz target, and the golden
  harness: `cargo xtask golden`, a step of `ci`, comparing golden frames
  of every `gfx` primitive and the backdrop with QOI references (M2.4,
  ADR-0044); and in `cargobay-font` the TrueType parser, with glyph ids,
  metrics, names, kerning and composite glyphs checked against its
  limits, and the glyph rasterizer's exact-area coverage, with its fuzz
  target and the bundled Saira and JetBrains Mono files in `assets/fonts/`
  (M2.8), and those faces compiled in, the fallback chain, text layout
  (kerning, letter-spacing, tabs, ellipsis and wrapping) and the glyph
  atlas, with golden scenes of both faces at scale 1 and 2 (M2.5), and a
  `cargobay-bench` suite filling the atlas, with its baseline (M2.5); and
  the first frame, in `cargobay-gui` and the `cargobay` binary: `cargo cb`
  opens a window on Linux and draws the backdrop and a line in each
  bundled face within the startup budget, and `--print-startup-time`
  prints the time it took (M2.6, ADR-0045); and in `cargobay-ui` the
  retained widget tree, with at most one widget in each node and the
  interaction state the tree tracks for it, layout in logical units, focus with `:focus-visible` and
  the tab order, input routed to the focused node or the one under the
  pointer and up through its ancestors, `TextMetrics`, draw lists in
  resolved colors with each frame's damage, and the accessibility tree, in
  which every focusable node has a role and a name (M3.1, ADR-0046); and
  the theme: `themes/cargobay-dark.toml`, jabbott.dev's tokens, read by
  `cargobay-ui`'s `theme` with `codec::toml` and bundled, with a fuzz
  target, which gives the first frame its two text colors, and `cargo xtask
  theme`, a step of `ci`, which
  prints its contrast table and fails when a pair it uses for text falls
  below WCAG AA (M3.2, ADR-0047); and in `cargobay-gui` the draw-list
  painter, `Painter`, which paints `ui`'s frames into a framebuffer with
  `gfx` and `font`, their damage only: every draw command, clips, layers,
  icons (outlines it fills with `font`'s rasterizer) and images
  registered with it; `FontMetrics`, `ui`'s `TextMetrics` with
  `font::layout`; and 23 golden scenes of `ui` trees it paints, compared
  exactly, with property tests that a frame changes only its damage
  (M3.5, ADR-0048); and in `cargobay-ui` the controls, `widgets`: buttons
  (ghost, teal, amber, slate: jabbott.dev's header tiles since ADR-0058),
  chips, the text input and
  search field, edited by grapheme cluster with `cargobay-text`, the
  scrollbar, the focus outline, the status dot, the section title,
  eyebrow, kicker and breadcrumbs, the controls giving their nodes
  their role and name and painting from the theme the tree now holds, with eight more
  tokens for the site's component colors, and 16 golden scenes of them
  in each state that `gui` paints (M3.6, ADR-0049); and in `widgets` the
  collections: the list, tree view and table over a model of rows their
  owner provides, keeping nodes only for the rows on screen, with a
  selection the keyboard moves and scrolls into view, the tab strip, the
  splitter, the card with its tab and the code block, with five more
  tokens and 14 golden scenes of them in each state (M3.7, ADR-0052);
  and in `ui` the overlays: a layer of them over the tree's main root,
  where a modal one makes the rest of the window inert (no hover,
  presses, or focus), keeps Tab within itself, and gives focus back when
  it closes, with the modal dialog, the tooltip, the toast, and the
  command palette, which shows the items its owner ranks, 8 golden
  scenes of them in each state, and a `cargobay-bench` suite repainting
  the palette (M3.3, ADR-0052 to ADR-0056); and the event-driven main
  loop of ADR-0012, in `cargobay-gui` and the binary: it waits on the
  window until the earliest deadline, hands each input event to the `ui`
  tree first, and presents only what changed, so an idle Cargobay uses
  no processor; `gui` paints `ui`'s frames in the window, the first
  frame's lines now a `ui` tree, over jabbott.dev's backdrop, which it
  builds on threads of its own, showing the theme's flat `bg` until the
  backdrop arrives, and the first present waits for it up to 250 ms
  (M3.8, ADR-0059); and in `cargobay-editor` the shell, which the
  binary shows: the title strip, the activity bar with Cargobay's first
  icons (`gui::icons`, registered with `Gui::set_icon`) and a tooltip for
  each view, the side and bottom panels beside splitters, either of which
  can be hidden, the editor area over the backdrop, the status bar, and
  the command palette, which ranks the shell's 13 commands with a
  subsequence matcher; Ctrl+Shift+P or F1 opens it, Ctrl+B and Ctrl+J
  toggle the panels, a tooltip shows 500 ms after the pointer rests, and
  the binary reads `[ui] side_panel` and `bottom_panel` from
  `settings.toml`, read-only (through `workspace::settings` from M4.7);
  with golden scenes of the shell
  at 1280 × 800 and 1920 × 1080, with the palette open and at scale 2,
  drawn by the binary's `tests/golden.rs` (M3.4, ADR-0060). Every view of
  the shell is empty until its task; and in `cargobay-editor` the editor
  view, `editor::view`, over a `text` rope and its selection: a gutter of
  line numbers, the text in JetBrains Mono, selections, cursors while it
  has focus, the current line's wash in `ui`'s new `current-line` token,
  soft wrap (off by default), scrollbars, and hidden characters shown as
  U+FFFD, laying out only the lines on screen and cutting a line at
  10,000 bytes, with five golden scenes drawn by the binary's
  `tests/golden.rs` and `cargobay-bench` suites scrolling a 10,000-line
  file at 1080p, a wheel notch in about 2 ms with soft wrap off and 4 ms
  with it on; the binary shows the view from M4.3 (M4.1, ADR-0063); and
  in `cargobay-editor` the named commands, `editor::command`, whose
  registry the palette ranks, and the keymaps, `editor::keymap`: keys in
  `ctrl+shift+p` notation, the default keymap `keymaps/default.toml`
  compiled in, the user's bindings in `settings.toml`'s `[keymap]`
  tables over it, which the binary reads and whose conflicts it logs, and
  the modal engine, a stack of modes whose started sequences wait for
  their next key, which runs the shell's four shortcuts; with the fuzz
  target `keymap` (M4.6, ADR-0064, ADR-0006); and in `cargobay-editor`
  editing, `editor::edit`: an `Editor` over an editor view, a rope and
  its `History`, running 40 editing commands on every cursor at once
  (motions by grapheme cluster, word, line to a goal column, page and
  the ends, each with a select twin; typing, deletions, new lines with
  the indentation, indent and outdent; one undo step a command, typing
  coalesced a word at a time; copy, cut and paste as requests its owner
  carries out; cursors added above and below; and the mouse), bound in
  the default keymap with Visual Studio Code's Linux keys, reading a line
  past 10,000 bytes in a window either side of each cursor; in
  `cargobay-text` an in-leaf edit counted from the bytes it changes and
  a change set of in-leaf edits applied in one walk of the tree; and
  `cargobay-bench` suites of a keystroke at 10,000 carets of 100 MB,
  about 19 ms, an accepted exception to the keystroke budget, and of
  keystrokes on M1.1's crafted 100 MB lines, each well within a frame;
  the binary shows an editor from M4.3 (M4.2, ADR-0065, ADR-0066); and
  in `cargobay-workspace` folders, trust and settings: `folder`, a root by
  its canonical path, its `.cargobay/` folder, and its `.gitignore`,
  `.cargobayignore` and `.git/info/exclude` files, read as Git reads
  them and matched without backtracking, within limits, a `.git` always
  ignored and nothing inside an ignored folder included again; `trust`,
  the folders the user trusts (ADR-0014) in `trust.toml` in the user data
  folder, each grant trusting the folders inside it, untrusted until
  then; and `settings`, typed settings declared in a `Schema`, in layers
  (the defaults, the user's `settings.toml`, a trusted folder's
  `.cargobay/settings.toml`, never read while it is untrusted), an
  invalid value falling back to the layer below with a logged warning,
  and values written back through `codec::toml`'s document model, keeping
  comments and unknown keys; the binary reads its settings through it;
  with the fuzz targets `ignore` and `settings` (M4.7, ADR-0067); and in
  `cargobay-platform`, on Linux, `file`: a file's link count, owner,
  group and permission bits, links followed, and the owner and group of
  a file the process makes in a folder (the effective user, and the
  folder's group when it has the setgid bit, else the effective group),
  with `geteuid` and `getegid` declared in `cargobay-sys`, which a save
  is to check before it splits a hard link or changes an owner (M4.10,
  ADR-0068); and in `cargobay-workspace` buffers, the file tree and
  sessions: `buffers`, open buffers keyed by canonical path, each a rope
  and its `History`, loaded and saved by jobs a worker runs, each result
  carrying its buffer and version so a stale one is dropped, a file past
  16 MiB read-only until made editable, and a save that writes its
  temporary file, compares it and the file it would replace through
  `platform::file`, and asks before a rename that would split a hard link
  or change the owner or group (write in place, save as a new file, or
  cancel), through `text::file`'s save in two steps, `prepare` and
  `PreparedSave::commit`, and its `write_in_place` (ADR-0069); `files`, a
  folder's tree read a folder at a time by jobs, at most 10,000 entries
  each, with its ignore state, a link shown and never followed; and
  `session`, the editors, splits, selections and scroll of a folder, one
  TOML file a folder in the user data folder's `sessions/`, named from
  the folder's canonical path, which it holds and loading checks, read
  within limits, with the fuzz target `session`; and a `cargobay-bench`
  suite opening a 100 MB file into a buffer (M4.11, ADR-0068); and a
  save's answer bound to its question: in `cargobay-platform` a file's
  identity, `file::FileId` (device, inode number and birth time), also
  of an open file (`file::metadata_of`); in `cargobay-text` a write in
  place that first gives the file it opened to a caller's check
  (`file::write_in_place_if`); and in `workspace::buffers` answers that
  only the question makes, naming its buffer and save, used once, a
  write in place only into the file asked about and a save as a new
  file only when the question asked again is the one answered (M4.12,
  ADR-0070); and folders never trusted and the check before trust: in
  `cargobay-platform` the process's effective user and group
  (`file::process_owner`); in `workspace::trust` the root folder, the
  home folder and a folder holding it never trusted, `TrustStore::load`
  taking the home folder, which it compares as given and by canonical
  path, `trust` refusing one with `WorkspaceError::TrustRefused` and a
  grant of one in the file trusting nothing, and `trust::check`, the
  trust prompt's verdict on a folder: refused, or allowed with a warning
  for each folder from it up to the root that others may write, that an
  access control list may let others write (read through `getxattr`,
  declared in `cargobay-sys`, by `platform::file::acl`), that a group
  other than the user's own private one may write, that another user
  owns, that has the overflow id as owner or group, or that cannot be
  read (M4.14, ADR-0077, ADR-0078); and in `cargobay-editor` the
  workbench, `editor::workbench`: the shell with the explorer, the open
  editors and every entry of a folder, ignored ones dimmed (`ui`'s
  `Row::dimmed`, with its two contrast pairs), trusted or not; editors
  over the owner's `workspace` buffers, every editor of a buffer
  following the others' edits; one to four groups side by side, each a
  tab strip over its editor, Ctrl+\ splitting and Ctrl+1 to Ctrl+4
  focusing them; a session's groups restored side by side; and the trust
  prompt and the save question, modal dialogs whose paths show hidden
  characters as U+FFFD and whose buttons that act stay disabled for
  500 ms after they open, then until no key is held; what needs the file
  system goes back to the owner as a `workbench::Request`, and the
  binary shows the workbench from M4.3; with golden scenes of the
  explorer, two groups and the trust prompt (M4.13, ADR-0070, ADR-0077,
  ADR-0079); and the workbench in the window, in the `cargobay` binary:
  `cargobay [--print-startup-time] [FOLDER]` opens one folder, its trust
  store, the check before trust and its session read on worker threads
  (clamp(cores − 1, 1, 4) of them, whose results wake the loop, at most
  64 taken a turn); the trust prompt for any folder not both trusted and
  clear of warnings, a trusted one keeping its grant until the user
  answers; **Trust** saving the grant and applying the folder's
  `.cargobay/settings.toml` and its `[keymap]` layer
  (`Layer::Workspace`); files opened, edited and saved with Ctrl+S, the save
  question before a save that would split a hard link or change the
  owner or group, a file past 16 MiB read-only; the clipboard through
  the window (`gui`'s `set_selection` and `request_selection`, and its
  `waker` and `metrics`); `editor.soft_wrap` and `editor.tab_size`; the
  close question before closing with unsaved changes; the session saved
  on close and restored when the folder opens, only its files inside the
  folder; with golden scenes of the close question, and window tests
  under Xvfb (M4.3, ADR-0082); and in `cargobay-regex` a regular
  expression engine that takes time linear in the text for every
  pattern, a parser, a compiler to a Thompson NFA and a Pike VM, in the
  syntax of Rust's `regex` crate with its leftmost-first matches:
  `Regex`, compiled within `Limits` (64 KiB of pattern, 128 levels,
  counts to 1,000, and 16 MiB of program and as much again of work
  making its classes, each made once and shared), searching a `&str` or
  `&str` chunks such as a rope's with no copy, with captures by index or
  name, the flags `i`, `m`, `s`, `U` and `x`, and a literal prefix of up
  to 64 bytes found with `str::find`; `.` matching neither LF nor CR without `s`, and `^` and
  `$` with `m` taking LF, CR LF and a lone CR as line ends;
  backreferences and lookaround refused; Unicode's general categories,
  scripts and script extensions and simple case folding, from tables
  that `cargo xtask ucd` generates from five Unicode 18.0.0 files in
  `crates/regex/ucd/18.0.0/`; with a conformance table, a differential
  test against a backtracker, cost-growth tests of pathological patterns
  and the fuzz target `regex` (M4.8, ADR-0084); and in
  `cargobay-workspace` project search and the file finder's index,
  headless: `search`, a `Query` read as Visual Studio Code reads one
  (literal and ignoring case unless match case, whole word or regular
  expression is on) compiled once into a `Pattern`, and a job a worker
  runs over the folder's files the ignore rules include, never through a
  link, in the explorer's order, holding only the ignore files on its
  path, 10,000 entries a folder, 256 folders deep and 100,000 entries
  held at most, stopped between any two entries or within a chunk of
  text, skipping files over 16 MiB and binary ones,
  searching an open
  buffer's unsaved text with its id and version, handing each file's
  matches to its caller as it goes and stopping at 10,000 or when told,
  with `ProjectSearch` dropping an older search's results and an older
  buffer version's; and in `files` the finder's `FileIndex` of at most
  100,000 files and 16 MiB of paths, read by a job, and its ranking for
  a query, run by another that a newer query stops, the latest query's
  kept; in `cargobay-regex` a skip to the
  next byte a match can start with when a pattern has no literal prefix,
  so a search ignoring case meets its budget (ADR-0086); and
  `cargobay-bench` suites searching and indexing Cargobay's repository
  and ranking 100,000 paths (M4.15, ADR-0085). And in
  `cargobay-editor` find and replace in a file, `editor::find` and the
  workbench's find widget: Ctrl+F, or Ctrl+H with the replace row, opens
  a modeless panel at the top right of an editor group, with its query's
  three toggles (Alt+C,
  Alt+W and Alt+R); every match painted in `amber-halo` and the current
  one selected; Enter, Shift+Enter, F3 and Shift+F3 stepping through them,
  wrapping; Replace (Ctrl+Shift+1) and Replace All (Ctrl+Alt+Enter),
  each one undo step, expanding `$1`, `${name}` and `$$` with the regular
  expression on; every search and Replace All a job the binary runs on
  its workers, given as a `workbench::Request`, a newer search stopping
  the one before (`workspace::search`'s `Pattern::find_iter_until`), at
  most 10,000 matches, Replace All going on from there when run again,
  and a result for an older version of the buffer dropped; with golden
  scenes of the widget drawn by the binary's `tests/golden.rs` (M4.16,
  ADR-0088); and reads that stay inside the folder: in `cargobay-sys`
  `openat`, its flags and errors, and `mkfifo` for the tests; in
  `cargobay-platform`, on Linux, `file::open_beneath`, which opens a
  file beneath a folder one folder at a time from a handle on the root,
  following no link and refusing anything but a regular file, without
  waiting on a pipe or a device, and `file::open_regular`, the same
  refusal for a path whose links are followed; and in
  `cargobay-workspace` every read but a buffer's load through them: a
  folder's ignore and settings files and the files a search reads
  beneath its root, and the trust, session and user settings files with
  `open_regular`, a link, pipe or other file swapped in between the
  check and the open refused rather than read (M4.17, ADR-0087,
  ADR-0089, ADR-0090); and the folder's root held open: in
  `cargobay-platform` `file::Root`, one `O_PATH` descriptor its clones
  share, which `file::open_beneath` starts from instead of the root's
  path, opened one name at a time, refusing a link at any name, and in
  `cargobay-workspace` `Folder::open` holding it, so every read beneath
  a folder starts from the folder that opened, and a link put at the
  root's path later cannot make a read come from another folder (M4.18,
  ADR-0091, ADR-0092); and a buffer's load beneath its folder: in
  `cargobay-text` `file::load_opened`, a load of a file its caller
  opened, checked to be a regular file before anything is read; in
  `cargobay-workspace` `Buffers::open_in`, which loads a folder's file
  only when its canonical path is inside the folder, opening it with
  `open_beneath` from the root the folder holds, and `Buffers::open`
  opening any other file beneath its parent folder held open with
  `file::Root` (ADR-0094); and in the binary the
  explorer's opens and a session's restore loading through the folder,
  so a link or a pipe swapped in after a load's check is refused rather
  than read (M4.19, ADR-0090, ADR-0093, ADR-0094); and a buffer's save
  beneath its folder: in `cargobay-sys` `renameat`, `unlinkat`, and
  `openat`'s `O_WRONLY`, `O_CREAT`, `O_EXCL` and mode; in
  `cargobay-platform` `file::Place`, the folder that holds a file
  beneath a held root, opened one name at a time, refusing a link at any
  name, which looks at the file's name, opens it to write, makes a file
  beside it only where nothing is at that name, renames that file over
  the name with `renameat` and removes it with `unlinkat` in the folder
  held, and syncs the folder, and `file::set_permissions`; and in
  `cargobay-workspace` a folder's buffer keeping its folder and saving
  through a `Place` in every `SaveMode`, writing its text with
  `text::encoding::encode`, so a link put at the file's path, or at a
  folder on its way, never makes a save write, rename or remove a file
  outside the folder; a buffer of no folder saves by its path (M4.20,
  ADR-0093, ADR-0095); and the Search view and the file finder, in
  `cargobay-editor`'s workbench and the binary: Ctrl+Shift+F shows the
  Search view, its query the editor's selection or the word at its
  caret, which searches the folder on a worker 300 ms after the last
  change to the query, or at once on Enter or a toggle, each search
  stopping the one before; each file's matches show as the worker finds
  them, grouped by file and collapsible, an older search's results and
  an open buffer's from before it changed dropped; a match opens its
  file beneath the folder with the match selected; Ctrl+P opens the file
  finder over the window, listing the folder's files before a query and
  ranking each query on a worker, an older ranking dropped, and Enter
  opens the file chosen; `ui`'s `Palette::set_empty_text`; with
  `crates/editor/tests/search.rs`, and the project search budget met on
  the reference machine (M4.4, ADR-0096); and file watching without a
  window: in `cargobay-sys` inotify's functions, its event and its bits;
  in `cargobay-platform`, on Linux, `watch`: one inotify instance,
  close-on-exec and non-blocking, one watch a folder, never through a
  link at its name, its events, a wait that a deadline or a waker ends,
  and `Error::WatchLimit`, whose message gives the `sysctl` fix; in
  `cargobay-workspace` `watch`: a `Watcher`, run on a thread of its own,
  watching the folders the ignore rules include, walked as search walks
  them, and the folders of files it is named, following folders made,
  removed and renamed and ignore files changed, gathering changes until
  100 ms pass with none, at most 1 s, and reporting them as paths, or as
  everything past 10,000 or after an overflow, polling every 2 s a
  folder past the system's limit, reported once, or missing, at most
  100,000 folders and 100,000 polled entries; and in `buffers` a file
  changed on disk: `Buffers::check` and `Buffers::reload`, a job that
  reads the file as a load does and compares it with the text last
  loaded or saved, a buffer with no unsaved changes reloaded as one undo
  step, one with them marked `Disk::Changed`, its save refused until the
  answer "overwrite" to that change (`SaveMode::Overwrite`), a file gone
  marked `Disk::Deleted`, and a save refused while a check runs (M4.21,
  ADR-0097).
- **Not built:** everything else. 11 of the 26 workspace members are empty
  crates with a doc comment. Each crate's `README.md` says what it has and
  which tasks add the rest.
- **Releases:** a pushed `v<version>` tag, which the owner's `make release
  VERSION=v<version>` makes, publishes 23 crates on crates.io: every member
  but `xtask`, `cargobay-testkit` and `cargobay-bench`
  (`.github/workflows/release.yml`, ADR-0076). The packages for each OS
  come with M14.4.
- **Next:** the first unticked task whose dependencies are all ticked,
  skipping one whose remaining work needs an OS, tool or person this
  session does not have (`/next-task` picks it). A task's `Decide first`
  line is asked before its code.

This document also describes what is not built yet. Some of what it
mentions does not exist, so check before assuming a crate, module, command
or file is there.

## What we are building

- An IDE with a native GUI in jabbott.dev's design language, and a terminal
  UI with vim-style modal editing.
- **First-class first:** Rust (rust-analyzer, cargo) and Markdown (preview,
  outline, link checks). Other languages follow as language packs.
- **Managed toolchains:** rust-analyzer, git, the JDK, the Android SDK/NDK,
  bundletool and Xcode are installed, updated, configured and driven by
  Cargobay through their official channels (ADR-0002).
- **Mobile:** build, sign and verify Android `.apk`/`.aab` and iOS
  `.app`/`.xcarchive`/`.ipa` (iOS on macOS or a remote Mac).
- **AI:** language agents over the Cargobay Agent Protocol, plus offline
  predictive text.
- **Plugins:** scripts in Lunaferra, the owner's own language derived
  from Lua 5.5, run by Lunaferra's interpreter, that reach only what the
  plugin API gives them (ADR-0061, ADR-0073, M15, planned before the
  release in M14).
- **Targets:** Linux x86_64 (X11/XWayland), macOS 13+ (universal), Windows
  10 1809+ x86_64. Development order Linux → macOS → Windows.
- **Built from the ground up:** zero third-party crates. We write our own OS
  bindings, rasterizer, font renderer, UI toolkit, text engine, parsers,
  protocols, and terminal emulator. Plugins run on Lunaferra, the owner's
  own interpreter, taken from crates.io as first-party code (ADR-0073).

## Read before working

| If you are touching… | Read first |
| :- | :- |
| Anything | `docs/00-overview.md`, then `docs/01-architecture.md`, then the crate's `README.md` |
| Anything, as an agent other than Claude Code | The rules in `.claude/rules/`, which Claude Code loads on its own: six of them are copies of Doctrina's portable rules, with Cargobay's values in their "Project details" (ADR-0071) |
| `Cargo.toml`, `Cargo.lock`, a new crate | `docs/02-dependency-policy.md` |
| `crates/core` | `docs/subsystems/core.md` |
| `crates/sys`, `crates/platform` | `docs/subsystems/sys-and-platform.md`, `docs/03-platforms.md` |
| `crates/text`, `crates/codec`, `crates/regex` | `docs/subsystems/text-and-formats.md` |
| `crates/gfx`, `crates/font`, `assets/fonts` | `docs/subsystems/rendering.md` |
| `crates/ui`, `themes/` | `docs/subsystems/ui-and-theme.md` |
| `crates/gui`, `crates/tui` | `docs/subsystems/frontends.md` |
| `crates/editor`, `crates/workspace`, `keymaps/` | `docs/subsystems/editor.md` |
| Vim mode (`crates/editor/src/vim`) | `docs/subsystems/vim-mode.md` |
| `crates/syntax`, `crates/markdown`, `crates/rpc`, `crates/lang`, `languages/` | `docs/subsystems/languages.md` |
| `crates/toolchain`, `crates/vcs`, `crates/term`, `toolchains/` | `docs/subsystems/toolchains.md` |
| `crates/mobile` | `docs/subsystems/mobile.md` |
| `crates/agent`, `agents/` | `docs/subsystems/agents.md` |
| Tests, CI, `xtask` | `docs/04-quality.md` |
| `.github/` (workflows, Dependabot, templates) | `docs/04-quality.md` ("CI"), ADR-0022 |
| A crate's `README.md` | ADR-0023, ADR-0028 |
| `diagrams/` | `diagrams/README.md`, ADR-0029 |
| The demo site: `site/`, `xtask/src/site/`, `docs/features.jsonc`, `.github/workflows/pages.yml` | `docs/04-quality.md` ("Demo page"), ADR-0030, ADR-0080 |
| `CONTRIBUTING.md`, `SECURITY.md` | This file; they summarize it for people |
| Packaging or releasing Cargobay itself: `.github/workflows/release.yml`, the root `Makefile` | `docs/05-release.md`, ADR-0076 |
| `docs/roadmap.md` | Its "How to use this file", ADR-0024 |
| Why something is the way it is | `docs/decisions.md` |
| An ADR before ADR-0075, or a ticked roadmap task, that names Tidepool, `tidepool-*`, `cargo tp` or TAP | ADR-0075, which renamed the project Cargobay and maps each old name to its new one |

## Working with the owner

These are the repository owner's instructions to any agent; the rules
below hold them too.

- Work as a senior engineer pairing with the owner: explain significant
  decisions briefly, with the risks and assumptions behind them, and help
  the owner review. Decisions stay the owner's: a task's `Decide first`
  questions are asked, and only the owner accepts an ADR.
- Before a non-trivial change, read the code, configuration, tests and
  docs it touches, and the patterns near it.
- Every piece of work, a roadmap task or not, ends with the summary that
  item 5 of "Definition of done" lists.

## Non-negotiable rules

1. **No third-party crates.** Do not add any crate outside this workspace to
   any `[dependencies]`, `[dev-dependencies]` or `[build-dependencies]`
   table, unless `docs/02-dependency-policy.md` lists it as `Approved`. A
   crate whose every owner and whose source are the owner's GitHub
   account, `https://github.com/jabbott-iii`, is first party (ADR-0071): it
   needs no exception, but passes the checks in
   `.claude/rules/dependencies.md`, and the change that adds it lists it in
   `docs/02-dependency-policy.md` too. If you believe a crate is needed,
   stop, run `/evaluate-dependency`, and ask the user. `cargo xtask deps`
   enforces this, and the Claude Code hook runs it after every manifest
   edit.
2. **Outside programs go through `toolchain`.** Only `cargobay-toolchain`
   finds, installs, updates or spawns external programs. The one exception
   is the dev-only `xtask`, which runs `cargo` itself and nothing else
   (ADR-0017). Spawn with an argv vector, never through a shell. Installs
   ask first, verify downloads against pinned SHA-256s, show licenses to
   the user, and never elevate silently. Never bundle a tool's binary
   (ADR-0002).
3. **Layering is one-way.** A crate may depend only on crates listed for it
   in `docs/01-architecture.md` → "Dependency matrix". `cargo xtask layers`
   enforces this, reading the matrix from that document.
4. **`unsafe` lives in two crates only:** `cargobay-sys` and
   `cargobay-platform`. Every other crate inherits `unsafe_code = "deny"`.
   - Even there, `unsafe` is used, and an OS item declared, only where
     neither `std` nor a first-party crate without `unsafe` code does the
     job without losing behavior. A function that takes no pointer and no
     file descriptor is declared `safe`, so calling it needs no `unsafe`
     block (ADR-0074). Review checks this; the audit below does not.
   - Every `unsafe` block carries a `// SAFETY:` comment.
   - Every `pub unsafe fn` has a `# Safety` doc section.
   - Raw OS declarations live only in `cargobay-sys`.
   - Every other library's crate root forbids `unsafe_code` in its doc
     tests, which the workspace lint does not reach:
     `#![doc(test(attr(forbid(unsafe_code))))]` (ADR-0036). Their doc-test
     code may not hold the word `unsafe` at all, and there are no
     proc-macro crates (ADR-0037). An exported macro outside the two
     crates may not put a caller's `tt` or `ident` right before braces,
     `fn`, `impl`, `trait`, `extern` or `static` it writes, and no macro
     may define a macro (ADR-0038).
   - `cargo xtask unsafe-audit` enforces this.
5. **Platform `cfg` lives in few places:** `#[cfg(target_os = ...)]`
   appears only in `sys`, `platform`, `toolchain` install plans and `xtask`
   packaging. The one exception is a `#[cfg(unix)]` in `text::file` that
   creates the save's temp file private and clears setuid and setgid, plus
   `cfg(unix)` in `text`'s tests of modes and links (ADR-0025) and
   `cfg(windows)` in its tests that make links to directories (ADR-0034),
   and
   `cfg(unix)` and `cfg(windows)` in `core::path`'s tests, which build
   paths that are not UTF-8 (ADR-0032). No check enforces this yet; review
   does.
6. **The main thread never waits** on I/O, a child process, an LSP server or
   an agent. Results carry buffer versions; stale ones are dropped.
7. **Secrets never leak.** Keystore passwords, signing identities and API
   keys never go on argv, into logs, settings, test fixtures, snapshots,
   error messages or agent context. No credential, token, private key,
   connection string or other sensitive data is hard-coded in source,
   docs or tests, or shown in output. Never read or print keystores, `.p12`,
   `.p8`, `.pem`, `.key`, `.env` files or provisioning profiles. No
   in-house signing crypto (ADR-0007).
8. **The core binary opens no sockets.** Network access happens only in
   child processes (`curl`, official installers, `git`, `ssh`, agents).
   The one exception is Xlib's connection to the local X server, over a
   Unix socket only: never TCP, and no input method server (ADR-0039).
9. **Honest verification.**
   - Never state that a build, test, benchmark or check passed unless you
     ran it in this session and saw it pass.
   - Never invent a fact, or say a command ran that did not.
   - If a command does not exist yet, say so instead of guessing. Assume
     no technology, command, environment variable, integration,
     deployment method or feature exists without evidence: the
     repository, or an official source checked in this session and cited.
   - Report what you did not run. A `SKIPPED:` test is not a pass.
   - Keep facts, assumptions, recommendations and unknowns apart, and say
     which is which.
10. **Smallest complete change.** No unrelated refactors, renames,
    reformatting, upgrades, new abstractions or "while I'm here" fixes.
    Preserve the compatibility of public APIs, file formats, protocols,
    configuration, data and behavior unless the task authorizes a break;
    record breaks in `docs/decisions.md`.
11. **Agents commit only when the user asks.** Leave all changes
    uncommitted for human review, and propose a commit message. Commit
    only when the user asks for it in the current conversation (ADR-0072):
    stage by path, check what is staged, and use the proposed message. A
    request covers the commits it names, and a subagent commits nothing.
    Never amend, rebase, merge, tag, push, force-push or rewrite history,
    even when asked: those stay the user's.
    - Offer a commit message whenever a piece of work is complete, not only
      at the end of a task.
    - A proposed commit message or pull request description has no
      attribution lines: nothing that credits the agent or tool that wrote
      it, such as a `Co-Authored-By:` trailer for it, a `Claude-Session:`
      trailer or a "Generated with …" line (`CONTRIBUTING.md` → "Commits
      and pull requests"). Naming a tool that the change is about is fine.
    - This is the repository owner's instruction, and it wins over any
      tool's default that adds such lines. `.claude/settings.json` turns
      Claude Code's off.
12. **Never weaken a control to finish a task.** Tests, lints, type checks,
    validation, limits, logging, authentication, authorization, encryption
    and security checks stay as strong as they were. A check that seems
    wrong is raised with the owner, not loosened. Name the security risks
    of a change, with a remediation that can be verified.
13. **State conflicts; never settle them silently.** When instructions,
    specs or code conflict, do not quietly take a path that weakens
    security, breaks compatibility or cannot be undone. Say what
    conflicts, propose the safest option that keeps the rules, and ask.

## Workspace map

| Path | Package | Purpose | `unsafe` |
| :- | :- | :- | :- |
| `crates/core` | `cargobay-core` | Errors, logging, test harness, RNG, hashing (incl. SHA-256 for downloads), CLI, time, geometry, color, input types, paths | deny |
| `crates/sys` | `cargobay-sys` | Hand-written raw FFI declarations (libc, X11, objc/AppKit, Win32, ConPTY) | allowed |
| `crates/platform` | `cargobay-platform` | Windows, events, waker, present, clipboard, terminal raw mode, PTY, processes, file watching, paths | allowed |
| `crates/codec` | `cargobay-codec` | JSON(C), TOML, XML, plist, YAML subset, CSV, INI, DEFLATE, ZIP, PNG, QOI | deny |
| `crates/text` | `cargobay-text` | Rope, positions (UTF-16 too), selections, transactions, undo tree, encodings, atomic save | deny |
| `crates/regex` | `cargobay-regex` | Linear-time regex | deny |
| `crates/gfx` | `cargobay-gfx` | CPU rasterizer, backdrop cache, damage | deny |
| `crates/font` | `cargobay-font` | TrueType, rasterizer, glyph atlas, text layout | deny |
| `crates/markdown` | `cargobay-markdown` | CommonMark + GFM parser | deny |
| `crates/rpc` | `cargobay-rpc` | JSON-RPC transport; LSP, DAP and CAP messages | deny |
| `crates/toolchain` | `cargobay-toolchain` | Managed tools: descriptors, detection, installs, downloads, processes, sessions, secrets | deny |
| `crates/syntax` | `cargobay-syntax` | Lexers (Rust, Markdown, TOML), language packs, brackets, indent | deny |
| `crates/term` | `cargobay-term` | VT parser and terminal grid | deny |
| `crates/workspace` | `cargobay-workspace` | Folders, trust, settings, files, watching, search, buffers, session | deny |
| `crates/ui` | `cargobay-ui` | Widget tree, layout, focus, theme (jabbott.dev), draw lists, accessibility tree | deny |
| `crates/lang` | `cargobay-lang` | Language sessions, LSP features, cargo tasks, Markdown services, DAP | deny |
| `crates/vcs` | `cargobay-vcs` | git over the managed CLI | deny |
| `crates/agent` | `cargobay-agent` | Agent host, CAP, context and consent, predictive text | deny |
| `crates/mobile` | `cargobay-mobile` | Android and iOS build, sign, verify, devices | deny |
| `crates/editor` | `cargobay-editor` | Editor view, modal keymaps and vim mode, all panels | deny |
| `crates/gui` | `cargobay-gui` | GUI frontend | deny |
| `crates/tui` | `cargobay-tui` | Terminal frontend | deny |
| `crates/app` | `cargobay` | The binary: main loop, wiring, startup, crash handling | deny |
| `crates/testkit` | `cargobay-testkit` | Fake LSP server, fake tools, transcripts (dev-only) | deny |
| `xtask` | `xtask` | CI checks, golden frames, Unicode tables, fuzz smoke, the demo site's build and its Mermaid renderer, running the benchmarks, theme contrast; later packaging | deny |
| `bench` | `cargobay-bench` | Own benchmark harness and suites | deny |
| `agents/` | (separate workspace, from M9.2) | Reference language agents: mock, local, Claude | deny |

## Commands

These exist now:

| Command | What it does |
| :- | :- |
| `cargo xtask ci` | The gate, in order: `deps`, `cargo fmt --check`, clippy (`-D warnings`), `cargo test`, `golden`, `layers`, `crates`, `features`, `unsafe-audit`, `headers`, `workflows`, `ucd --check`, `theme`. It ends with a summary; `tools` shows as "not yet implemented" |
| `cargo xtask deps` / `layers` / `crates` / `features` / `unsafe-audit` / `headers` / `workflows` / `theme` | One check each (`docs/04-quality.md` → "`xtask` checks"); `crates` checks the members' manifests, READMEs and copies of `LICENSE` and `NOTICE` (ADR-0023, ADR-0028), and that the 23 crates for crates.io can be published as they are, with byte-identical copies of the files they compile in (ADR-0076); `features` checks that every ticked roadmap task belongs to a feature in `docs/features.jsonc`, and that each feature's `ticked` is what the roadmap ticks (ADR-0030); `theme` prints each theme's contrast table and checks that every pair `themes/*.toml` uses for text meets WCAG AA (ADR-0047) |
| `cargo xtask golden [--bless <scene>...]` | Draws the golden scenes (`cargo test` of each drawing crate's `tests/golden.rs`) and compares each with `tests/golden/<scene>.qoi`, writing `actual` and `diff` images of a failing one to `target/golden/`; `--bless` writes the references of the scenes named, after their images were looked at. A step of `ci`, without `--bless` (ADR-0044, `docs/04-quality.md` → "Golden frames") |
| `cargo xtask ucd [--check]` | Regenerates `cargobay-text`'s grapheme tables and `cargobay-regex`'s property and case folding tables from the pinned Unicode data, or with `--check` verifies them (ADR-0018, ADR-0084) |
| `cargo xtask fuzz-smoke [--secs N] [--target T] [--seed S] [--replay]` | Runs each fuzz target (or `T`) with mutated inputs for `N` seconds, 60 by default; fails on a panic, a hang, over-allocation or a process that died, and prints the replay command for a death (ADR-0027, `docs/04-quality.md` → "Fuzz smoke") |
| `cargo xtask bench [FILTER] [--save --machine NAME]` | Builds `cargobay-bench` in the release profile and runs the suites whose names contain `FILTER`, reporting each median and p95 against `bench/baseline.json` where that was recorded on a machine like this one; a median more than 10% slower is marked, and never fails the run. `--save` writes the measured suites into the baseline, naming the machine. Not a step of `ci` (ADR-0035) |
| `cargo xtask site [--out DIR]` | Builds the demo site into `target/site`, or a new, empty or earlier `DIR`: nine pages in Nadir's shape (a home page, Features, Demos and Plans, Instructions, and five Architecture pages that draw every diagram of `diagrams/` as SVG), with a sitemap and `llms.txt`. It runs the gate and the `cargobay-codec` and `cargobay-text` examples, and fills `site/layout.html` with each body in `site/pages/`, starting only `cargo` and with no network. `pages.yml` publishes it at https://jabbott.dev/Cargobay/ after CI passes on `main` (ADR-0030, ADR-0080) |
| `cargo xtask --help` | Lists the commands |
| `sh scripts/check-deps.sh` | The narrower dependency check the Claude Code hook falls back to when `xtask` cannot be built |
| `cargo cb` | Builds and runs the `cargobay` binary, which opens a window on Linux and shows the workbench until it is closed (M2.6, M3.4, M4.3); `cargo cb -- FOLDER` opens that folder in it, untrusted until the user trusts it (ADR-0082); `cargo cb -- --print-startup-time` also prints the time from the start of `main` to its first frame (ADR-0045) |
| `make release VERSION=v<version> [DRY_RUN=1]` | The owner's only, never an agent's (rule 11): checks that `VERSION` is `v` and HEAD's workspace version, that HEAD is on `origin`'s `main` and that the tag is new, then tags HEAD and pushes the tag, which starts `release.yml` (`docs/05-release.md` → "Crate releases", ADR-0076); `DRY_RUN=1` prints the tag and the push instead |

Planned. Until its task lands, each exits 1 with "not yet implemented":

| Command | Task |
| :- | :- |
| `cargo xtask tools` | M5.1 |
| `cargo xtask package <os>` | M11.6, M12.4, M14.4 |

`cargo cb -- --tui` starts the terminal UI from M7.1; until then the binary
takes only `--print-startup-time` and one folder (a `--` only ends the
options, so what follows it is a folder), and refuses anything else,
exiting 2.

`xtask` never uploads, publishes, signs with real credentials, reads
secrets or opens a socket (`docs/04-quality.md`). Only `release.yml`
publishes, with `cargo publish` in CI (ADR-0076).

## Conventions

- **Toolchain and edition:** Rust edition 2024, stable pinned in
  `rust-toolchain.toml` (1.100.0). `extern` blocks are
  `unsafe extern "C" { ... }`.
- **Errors:** each crate has its own error enum implementing `Display` and
  `std::error::Error`. No `unwrap()` in library code; `expect("why")` only
  for real invariants.
- **Logging:** `cargobay_core::log` macros; `print!`/`eprint!` are denied in
  library crates. Log command lines through the redacting helper.
- **Parsers:** every parser takes `Limits`, never panics on input, and has a
  fuzz target: a test in its crate's `tests/fuzz.rs`, seeds in
  `fuzz/corpus/<target>/` and a row in `fuzz-smoke`'s table (ADR-0027).
- **Text positions** are byte offsets; lines end at LF, CR LF or a lone CR;
  a bad position is an error, never a panic (ADR-0019). Every buffer edit
  goes through its `History` (ADR-0020).
- **UI:** widgets use theme tokens (`cargobay_ui::theme`, ADR-0047),
  never literal colors; chrome labels are uppercase, user content never
  is.
- **Docs:** every `pub` item has a doc comment.
- **License header:** every source file (Rust, shell scripts, workflows,
  and the demo page's HTML, CSS and JavaScript) starts with the Apache-2.0 notice from `LICENSE`'s appendix, in its
  comment syntax, then a blank line; after a `#!` line in a script, and
  after the doctype in an HTML file (ADR-0021, ADR-0030). `cargo xtask headers` checks it, and lists the file it
  exempts by path: the generated Unicode tables of `text` and `regex`,
  which keep the Unicode data's notice instead. The root `NOTICE` holds the project's name and
  copyright line.
- **Crate READMEs:** every member has a `README.md` in Nadir's shape
  (ADR-0023, ADR-0028): `# <package name>`, what it is, how it fits and
  its layer, then `## Status`, `## Usage`, `## Documentation`, `## Rules`,
  `## Checks` and `## License`, in that order. A library's Rust examples
  run as doc tests through the `ReadmeDoctests` item in its `src/lib.rs`;
  a binary's README has no Rust block. Every member also keeps
  byte-for-byte copies of the root's `LICENSE` and `NOTICE`. A change to
  what a crate has built updates its README.
- **Tests:** unit tests beside the code; integration tests in each crate's
  `tests/`; goldens in `tests/golden/`; real-tool tests gated by
  `CARGOBAY_IT_*` and printing `SKIPPED: <reason>` otherwise. Committed
  test data never carries a name the checks read as real (`Cargo.toml`,
  `.rs`; `docs/04-quality.md` → "Files searched").

## Definition of done for a roadmap task

1. Every acceptance criterion for the task in `docs/roadmap.md` is met, and
   its `Decide first` questions were answered by the user and recorded.
2. The task's verification commands were run. Report each command and its
   real result.
3. The checkbox is ticked only after steps 1 and 2.
4. Docs are updated where behavior or design changed: the subsystem spec,
   the crate's `README.md` status, the diagrams that draw it (`diagrams/`,
   ADR-0029), and this file for a new command, crate or rule. If a decision changed, add an ADR in `docs/decisions.md`
   (`/record-decision`). A ticked task belongs to a feature in
   `docs/features.jsonc`, which the demo page lists: add it to one, or
   describe a new one, rewrite that feature's summary for what is built
   now, and update its `ticked` (`cargo xtask features` checks).
5. The final message summarizes:
   - changes and files affected
   - validation performed
   - checks not run, and why
   - assumptions
   - unresolved issues and residual risks
   - a proposed commit message, with no attribution lines (rule 11)
