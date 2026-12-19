# Subsystem: `cargobay-editor` and `cargobay-workspace`

`editor` is where features live: the editor view, the keymap engine
(including vim mode), and every panel. It renders through `ui` and never
knows which frontend is drawing. `workspace` is the project model under it.

## `cargobay-workspace`

| Module | Provides |
| :- | :- |
| `folder` | Workspace roots, `.cargobay/` directory, `.cargobayignore` and `.gitignore` matching |
| `trust` | Trust state per folder (ADR-0014), stored in user data |
| `settings` | Defaults → user `settings.toml` → workspace `.cargobay/settings.toml`; unknown keys preserved; invalid values fall back with a warning |
| `files` | File tree model, fuzzy file finder index (M4.15) |
| `watch` | The folders the ignore rules include and the folders of named files, watched through `platform::watch`, changes gathered and reported as paths, with a polling fallback (M4.21, ADR-0097) |
| `search` | Project search on workers with `cargobay-regex`; streaming results |
| `buffers` | Open buffers keyed by canonical path, loaded and saved on workers; a file changed on disk found by a check job, a clean buffer reloaded and a modified one's save refused until the answer to the change (M4.21, ADR-0097); the question in the window is M4.5's, a merge is in the backlog |
| `session` | Open editors, layout, cursors; restored on start |

What is built (M4.7, ADR-0067): `folder`, `trust` and `settings`. Their
rustdoc is authoritative for the rules, names and limits; in short:

- **A folder is one root,** opened by its canonical path, so that trust
  and every comparison of paths see one spelling. Its own files are in
  `.cargobay/` under it. A workspace of several roots holds one `Folder`
  for each. `Folder::open` also holds the root open (`platform`'s
  `file::Root`, one `O_PATH` descriptor its clones share, opened one name
  at a time, refusing a link at any name of the canonical path), and
  every read beneath it starts there, never from the root's path (M4.18,
  ADR-0091, ADR-0092).
  Two folders are equal when their canonical paths are.
- **Ignore files follow gitignore(5).** A `.gitignore` or
  `.cargobayignore` in any folder applies below it, and the root's
  `.git/info/exclude` beneath them all. A `.git` is always ignored;
  nothing inside an ignored folder can be included again; then the
  `.cargobayignore` files decide, the deepest first, then the
  `.gitignore` files, then the exclude file, so a `.cargobayignore` can
  include again what a `.gitignore` ignores. Patterns are matched on
  bytes with case kept, by stepping a set of states through the path
  rather than by backtracking, so a hostile pattern such as `*a*a*a…b`
  costs the path's length times its own, not time exponential in its
  stars. Each file is untrusted input: a regular file in a folder reached
  from the root, neither through a symbolic link (as Git reads them), of
  at most 256 KiB, 10,000 patterns and 4,096 bytes a pattern, and all the
  files one `Ignore` holds at most 1 MiB together, since a lookup costs
  about the path's length times every pattern on its way. Files above the
  root, and Git's global excludes file, are not read.
- **Trust is a list of grants** in `trust.toml` in the user data folder.
  A folder is trusted when it is a grant or inside one, since trusting a
  folder already runs the build scripts of the folders in it; declining
  the prompt stores nothing. A trust file that cannot be used grants
  nothing and is never overwritten.
- **Some folders are never trusted** (M4.14, ADR-0077): the root folder,
  the home folder and a folder that holds it, since a grant of one would
  trust nearly everything the user has. The store learns the home folder
  when it is loaded, keeps it only when it is an absolute path, and
  compares a folder with it both as given and as `core::path::resolve`
  gives it (ADR-0078). `trust` refuses such a folder with
  `WorkspaceError::TrustRefused` and writes nothing; a grant of one that
  someone wrote into the file by hand trusts nothing, is logged at each
  read, and can still be revoked.
- **A folder is checked before it is trusted** (M4.14, ADR-0070,
  ADR-0077). A grant is a path, so whoever may change a folder on that
  path can later put a folder of their own under the trusted name.
  `trust::check` reads the folder and every folder above it, up to `/`,
  through `platform::file`, and gives a `Verdict`: refused, as above, or
  allowed with a warning for each folder that others may write; that an
  access control list may let others write (a POSIX list whose mask
  allows writing, or any NFSv4 or SMB list); that a group may write other
  than the process's own private group, its effective group when that is
  numbered as its user (ADR-0078); that a user other than the process's
  and root owns; whose owner or group is the overflow id; or whose
  metadata or list cannot be read. Where the system cannot read them yet
  (macOS until M11.8, Windows until M12.2), it warns once. A warning
  never refuses: the prompt shows it and the user decides. The check
  compares paths and looks once: another path to the home folder (a
  bind mount) is not refused, and a change to the path after the check
  is seen when the folder next opens. It reads whether a folder has an
  access control list, not what the list says, so a list that lets
  others only read a group-writable folder warns; and on a network or
  FUSE file system the server decides, so a list it enforces may go
  unseen (ADR-0078).
- **Settings are typed and layered.** Each part of Cargobay declares its
  settings in a `Schema`: a boolean, a whole number in a range, a string
  from a list of choices, or a table its owner reads (the keymap). A value
  comes from the defaults, then the user's `settings.toml`, then the
  folder's `.cargobay/settings.toml`, which is not even read until the
  folder is trusted, since a project's settings can bind keys and, later,
  name programs to run. A value that is not valid falls back to the layer
  below with a warning naming the file and the key; a file that cannot be
  used (not TOML, larger than 1 MiB, of a `version` other than 1) gives
  none of its values. A missing `version` means 1.
- **Writing back** reads the file again, sets one value through
  `codec::toml`'s document model, which keeps every other byte, comments
  and unknown keys included, and saves it through `text::file::save`. A
  file that cannot be used is never replaced, and a workspace's file is
  read and written only at `.cargobay/settings.toml` itself, never
  through a symbolic link, so a setting never edits another of the
  project's files. `Settings::resolve` uses a workspace's file only when
  a constructor that asks the trust store made it.

The binary reads its panel settings and `[keymap]` through `settings`
(M4.7). M4.13 builds the trust prompt, which shows `trust::check`'s
verdict and the check's limits (ADR-0077, ADR-0078). From M4.3
(ADR-0082) the binary opens a folder named on its command line, passes
the home folder to `TrustStore::load`, and runs the check on a worker
each time a folder opens, a trusted one too: a trusted folder the check
finds nothing about is trusted at once, and any other shows the prompt,
a trusted one the check now warns about keeping its grant until the
user answers. It declares the editor's settings, `editor.soft_wrap` and
`editor.tab_size` (1 to 16, default 4), and gives the keymap a trusted
folder's `[keymap]` layer, logging only that file's warnings and
problems when the folder is trusted. M4.5 reloads settings when
`watch` reports the file changed (M4.21 watches both settings files).

Also built (M4.11, ADR-0068, ADR-0069): `buffers`, the file tree model of
`files`, and `session`. Their rustdoc is authoritative; in short:

- **Work goes to workers as jobs.** `Buffers` and `FileTree` never touch
  the file system. They hand out jobs (`LoadJob`, `SaveJob`,
  `ReadDirJob`), plain values a worker thread runs, and take back what
  each did. A result carries the buffer and its version, or the folder
  and its read, so a stale one is dropped: a save for a buffer since
  closed, or a folder's read that a later read replaced. The binary runs
  them on its workers, whose results wake the main loop (M4.3,
  `docs/01-architecture.md` → "Main loop").
- **A buffer is one file,** keyed by its canonical path, so two spellings
  of a path or a link and its target open one buffer. It holds a rope and
  the `History` every edit goes through; each `Buffer::edit` raises its
  version. A file of more than 16 MiB loads whole, on a worker, and opens
  read-only until `make_editable`; a file with bytes that are not text
  stays read-only, since saving would lose them.
- **A folder's file loads beneath the folder** (M4.19, ADR-0090).
  `Buffers::open_in(folder, path)` gives a load that canonicalizes the
  path, refuses a file whose canonical path is not inside the folder
  (`WorkspaceError::NotInFolder`), then opens it with
  `platform::file::open_beneath` from the root the folder holds open
  (M4.18) and decodes the open file (`text::file::load_opened`). A link
  or a pipe that another program puts at a name between the
  canonicalizing and the open is refused, as a search's reads refuse
  them: a link at the file's name, or anything but a regular file, is
  `WorkspaceError::NotRegularFile`, and a link on its way
  `WorkspaceError::NotBrowsable`. So no buffer holds the text of a file
  outside the folder under an inside file's path. `Buffers::open(path)`,
  for a file of no folder, follows the path's links as it canonicalizes
  it, then holds the canonical path's parent folder with
  `platform::file::Root::open` and opens the file's name in it with
  `open_beneath`, so a link swapped in at any name since is refused and
  a buffer always holds the text of the file it is named after
  (ADR-0094). A folder is `WorkspaceError::Load` with
  `TextError::NotRegularFile`, through either load. Where `platform` cannot
  open a file that way (macOS until M11.8, Windows until M12.2), both
  load by the canonical path, as before. A buffer of a folder's file
  saves beneath the root too ("A folder's file saves beneath its root"
  below, M4.20).
- **A save asks before it changes a file's identity.** A save writes a
  temporary file beside the file (`text::file::prepare`), then reads the
  file it would replace (after its links) and the temporary file through
  `platform::file::metadata`. When the file has more than one name (a
  hard link), or the temporary file's owner or group differ from the
  file's, or either cannot be read or is the overflow id 65534, it
  removes the temporary file, changes nothing, and returns a
  `SaveQuestion`. The answer is a save in `SaveMode::InPlace`, which
  writes over the file and keeps its identity but is not atomic, or
  `SaveMode::NewFile`, the atomic save; doing nothing cancels. An
  answer is for its question alone (M4.12, ADR-0070): only the question
  makes one, naming its buffer and save; the buffer keeps the question
  until its next save, which takes it, so an answer is used once and any
  other runs as a checked save; "write in place" writes only into the
  file asked about, by the identity (device, inode number and birth
  time) of the file it opened, and "save as a new file" renames only when
  the question asked again is the one answered. The
  temporary file stays private (0600 on Unix) until the rename, so no one
  reads the new text while the save looks, and a file that appeared at a
  new file's path while the save wrote is asked about, not replaced. Saves
  of a buffer are serialized through `History::checkpoint` and
  `mark_saved`.
  On systems whose metadata `platform` cannot read yet (macOS until
  M11.8, Windows until M12.2), every save over a file asks.
- **A folder's file saves beneath its root** (M4.20, ADR-0093,
  ADR-0095). A buffer that `Buffers::open_in` loaded keeps its `Folder`,
  and so does one opened with `Buffers::open` once a folder's load finds
  it. Every save of it, in every `SaveMode`, runs the steps above beneath
  the root the folder holds open, never through a symbolic link: a
  `platform::file::Place` holds the folder the file is in, reached from
  the root one name at a time, refusing a link at any name. The save
  looks at the file's own name without following a link, refusing
  anything but a regular file, and opens it to check the user may write
  it. It then makes the temporary file beside it, named with
  `text::file::TEMP_PREFIX`, only where nothing is at that name, and
  writes the text with `text::encoding::encode`. It looks at the file and
  the temporary file, gives the temporary file the file's permission
  bits less setuid and setgid, and renames it over the file's name with
  `renameat`, which replaces the name itself, a link put there included,
  never the file such a link names. Last, it syncs the folder. "Write in
  place" opens the file beneath the root too and writes only into the
  file asked about. So a link that another program puts at the file's
  path, or at a folder on its way, cannot make a save write, rename or
  remove a file outside the folder: the save fails, or writes in the
  folder it held, wherever that folder's name now is. A link or anything
  but a regular file at the file's name is
  `WorkspaceError::NotRegularFile`, a folder there `WorkspaceError::Save`
  with `TextError::NotRegularFile`, and a link or a file where a folder
  on the way was `WorkspaceError::NotBrowsable`, as for a load. The
  order of these steps lives twice, in `text::file`'s save by path and
  in `workspace::buffers`' save beneath a root, which `text` cannot
  reach, since `text` may not depend on `platform` (ADR-0095); a change
  to one changes the other. A buffer of no folder, and every buffer on
  a system where `platform` holds no folder open (macOS until M11.8,
  Windows until M12.2), saves by its path, following its links.
- **The file tree reads a folder at a time,** when it is opened, at most
  10,000 entries, folders first, each with its kind and its ignore state
  from the ignore files above it. Ignored entries are kept and marked,
  which the explorer shows dimmed, in every folder (M4.13, ADR-0070).
  A symbolic link shows as a
  link and is never followed.
- **A session** is one TOML file a folder in `sessions/` in the user data
  folder, named by the SHA-256 of the folder's canonical path, which it
  also holds and loading checks. It keeps a tree of splits (side by side
  or stacked, at most 8 deep, 16 panes a split) whose leaves are groups
  of editors (64 groups and 1,024 editors at most), each editor's path,
  cursors (1,024 at most), primary cursor and scroll. It is read as
  untrusted input, within its limits, never panicking.

Also built (M4.15, ADR-0085, ADR-0086, ADR-0087): `search`, and the file finder's
index and ranking in `files`, headless; the Search view, the finder and
the binary's jobs that run them are M4.4's ("Search view and file
finder" below). Find and replace in a file uses its
`Query` and `Pattern` ("Find and replace" below, M4.16). Their rustdoc
is authoritative; in short:

- **A query reads as Visual Studio Code's does.** Its text is found
  literally and ignoring case unless the user turns on match case, whole
  word or regular expression (`cargobay-regex`'s syntax, Rust's `regex`
  crate's, ADR-0084, with `^` and `$` at each line's ends). Whole word
  keeps a match only where neither edge falls between two `\w`
  characters; matches are taken from the left, none overlapping, and one
  that fails is skipped, so `cat` finds `a cat` and `cat()` but not
  `concat`. `Query::compile` makes the `Pattern` that search and M4.16's
  find in a file share; a pattern the regex refuses is
  `WorkspaceError::Query`.
- **A search walks what the explorer includes.** `SearchJob::run`, on a
  worker, walks the folder's regular files that the ignore rules include,
  depth first and folders first in the explorer's order, never into an
  ignored folder or through a symbolic link, each folder checked before
  and after it is listed as the file tree checks it. It holds only the
  ignore files of the folders on its path, dropping a folder's when it
  leaves it, so the 1 MiB budget of one `Ignore` applies to one path at a
  time. It skips a file over 16 MiB without reading it, and a binary
  file, one with a NUL byte in its first 8 KiB that does not start with a
  UTF-16 byte-order mark; it reads the rest as a buffer loads them
  (`text::encoding::decode`), so offsets match the file opened in an
  editor. It reads and runs nothing, so it works before the folder is
  trusted.
- **A walk is bounded and can be stopped.** Like the explorer, it keeps
  at most 10,000 entries of one folder (`files::MAX_ENTRIES`); it goes at
  most 256 folders deep (`files::MAX_WALK_DEPTH`), since walking a tree
  costs about its depth cubed; and it holds at most 100,000 entries at
  once, still to take, in the folders on its path, about 25 MB. Past any
  of these it says it cut the list short. Its owner can stop it between
  any two entries, a folder's listing included. A search looks at its
  stop after every match of the regular expression, those whole word
  skips included, and the regular expression reads a file a chunk at a
  time only while the search is not stopped. So a pattern whose matches
  take time quadratic in a file stops within a chunk, and a folder whose
  ignore rules cost seconds to apply within one entry's lookup.
- **No read leaves the folder through a link inside it, or waits on a
  pipe, but a buffer's load** (M4.17, ADR-0087, ADR-0089). Every file
  this crate reads but a buffer goes through `read::bounded`, which opens
  it through `cargobay-platform`'s `file`. A folder's files
  (what search reads, its ignore files and its
  `.cargobay/settings.toml`) are opened with `file::open_beneath` from
  the root the `Folder` holds open (M4.18, ADR-0091), never from its
  path, so a program that can write in the folder above the root and
  swaps the whole root for a link after it opened cannot make a read come
  from another folder (a folder's settings may fall back to the defaults,
  since `.cargobay` is checked by path first):
  the walk lists the names at the root's path (ADR-0090's backlog item),
  and each is read from the folder held, or is not there. Then each
  folder on the way is opened by its name in the one
  before it, refusing a symbolic link at every name, then the file's own
  name, checked to be a regular file in a way that opens no pipe or
  device, then opened to read and checked to be the same file. So a link
  or a pipe that another program swaps in after the walk listed a file is
  refused: a link at the file's name, or a pipe, is
  `WorkspaceError::NotRegularFile`, a link on its way
  `WorkspaceError::NotBrowsable`, and search counts the file as gone. The
  user's own files (their settings, the session and the trust store),
  which dotfile managers often link, are opened with `file::open_regular`,
  which follows links but never waits on a pipe. A file whose size is
  past the limit is not read at all. A buffer of the folder's file loads
  the same way, from the held root (`Buffers::open_in`, M4.19,
  ADR-0090), and saves beneath it (M4.20, ADR-0095).
  On systems without these opens (macOS until M11.8, Windows until M12.2) a
  folder holds no root, and a read still
  checks a name, and with a folder's files each folder on the way, then
  opens it by name, as before M4.17.
- **Results stream, and stale ones are dropped.** Each file's matches go
  to the caller's function as soon as the file is searched, each with its
  line, column and a preview of at most 256 bytes of its line; the caller
  stops the search by returning `Break`. A search keeps at most 10,000
  matches and then says it stopped there (`End::MatchLimit`). The `Debug`
  of a result shows where each match is and its preview's length, never
  the file's text. A file open
  in a buffer is searched in the buffer's text, unsaved edits included,
  and its results carry the buffer's id and version. The owner's
  `ProjectSearch` starts a search, which stops the one before, and
  `accepts` keeps only the latest search's results, and a buffer's only
  while the buffer is at the version searched.
- **The finder lists every file and ranks on workers.** `Finder::read`
  gives an `IndexJob` that walks the folder as a search does, keeping at
  most 100,000 files and 16 MiB of their paths
  (`files::MAX_INDEXED_BYTES`), and says when it cut the list short. A
  new read, or `Finder::stop_read` when the finder closes, stops the one
  running. `Finder::rank` gives a `RankJob` over the shared index for one
  query, which gives up with nothing once a newer query makes it stale,
  and
  `finish_rank` keeps only the latest query's ranking. A path matches
  when it holds the query's characters in order, ignoring case and white
  space; it scores more for characters at the start of a name or a word,
  for runs, and for characters in the file's own name, and the best 1,000
  are listed with the ranges they matched. A path past 1,024 characters,
  or a query past 128, matches nothing, so scoring one path costs at most
  their product.
- **Its budget is measured.** `cargo xtask bench workspace/search`
  searches Cargobay's own repository, warm, for `docs/00-overview.md`'s
  300 ms budget, and `workspace/files` reads its index and ranks a made-up
  index of 100,000 paths. Searching ignoring case without a literal
  prefix met the budget only once `cargobay-regex` learned to skip to a
  byte that can start a match (ADR-0086).

Also built (M4.21, ADR-0097): `watch`, and the change on disk in
`buffers`, headless; the watcher's thread in the binary, the question in
the window, reloading the settings, and the explorer and the finder
following changes are M4.5's. Their rustdoc is authoritative; in short:

- **The watcher watches what the user works on, not what a build
  writes.** `Watching::set_folder` gives `watch::Watcher` a folder, which
  it walks as search walks it (into every folder the ignore rules
  include, never through a link, within search's reach) and watches
  folder by folder through `platform::watch`, each before it is listed,
  so nothing made between the two is missed. Ignored folders, such as
  `target/` and `.git`, are not watched. `Watching::set_files` names
  files besides, such as an open buffer's file in an ignored folder or
  outside, and the two settings files: their folders are watched, and
  only those names reported.
- **What is watched follows the folder.** A folder made or moved in is
  walked and watched if the ignore rules include it, and every file
  found in it is reported, since it may have been written before its
  watch began; a folder removed or moved out is no longer watched, since
  a watch holds a folder, not its path; and a change to a `.gitignore`
  or `.cargobayignore` walks its folder again once the events at hand
  are handled, watching what it now includes and no longer what it
  ignores. A change inside `.git`, `.git/info/exclude` included, is not
  seen.
- **Changes are gathered, then reported as paths.** `Watcher::run`, the
  body of a thread of its own, gathers paths until 100 ms pass with none
  new, or 1 s since the first, and reports `Report::Changed` with them,
  sorted; past 10,000 paths, or when the system's queue overflowed (after
  which the folder is walked again), it reports everything instead. A
  folder reported stands for everything in it (`Changes::affects`). It
  reports `Report::Ready` once it watches what it was last given, and
  nothing after `Watching::stop`.
- **Past a limit, folders are polled.** A folder the system will not
  watch, past `fs.inotify.max_user_watches`, or past
  `WatchOptions::most_watches`, is polled every 2 s: listed again and
  compared by each entry's kind, length and modification time, and
  watched once it can be. The limit is reported once (`Report::Limited`),
  with the fix in its message (`sysctl`, and a file in `/etc/sysctl.d/`).
  A missing folder, such as a settings file's before it is made, is
  polled too. A watcher with nothing to poll waits without using the
  processor.
- **What it holds is bounded.** It watches or polls at most 100,000
  folders of the folder (`WatchOptions::most_folders`), as many as the
  finder indexes files, and leaves out the rest, reported once
  (`WorkspaceError::TooManyFolders`); the folders of named files are
  never left out. The listings it polls hold at most 100,000 entries in
  all (`WatchOptions::most_polled`): a folder past them is not listed,
  only tried again to watch, and reported changed once it is watched
  (`WorkspaceError::TooManyPolled`). A folder made deeper than search's
  walk goes (256 folders) is reported but not watched, and the overflows
  in one batch of events walk the folder once.
- **A change on disk is found by reading the file.** `Buffers::check`
  gives a `CheckJob` that reads the file as its load did, beneath the
  folder's held root for a folder's file, never through a link, and
  compares its text and format with the ones each buffer keeps from its
  last load, save or reload; so Cargobay's own save is no change.
  `Buffers::finish_check` then reloads a buffer with no unsaved changes
  as one undo step, replacing only the span between the two texts'
  common start and end, so editors' cursors outside it stay where they
  were, and every editor follows the change sets it reports; the
  reloaded revision is marked saved. A buffer with unsaved changes keeps
  them, marked `Disk::Changed`, and its next save is refused
  (`WorkspaceError::ChangedOnDisk`) until the answer "overwrite" to that
  change (`DiskChange::overwrite`, `SaveMode::Overwrite`), or a reload
  (`Buffers::reload`), which undo can take back. A change to another
  text since asks again. A file gone is `Disk::Deleted`, and a save makes
  it again. A check and a save of one buffer never overlap: a save
  while a check runs is refused (`WorkspaceError::CheckInFlight`), as a
  check while a save runs is (`SaveInFlight`), so no answer to a save's
  question writes over a change a check was finding. A check made before
  another is stale.

## `cargobay-editor`

### Editor view

- Renders a rope through `syntax` highlights, with gutter (line numbers,
  git markers, diagnostics, breakpoints), folding, soft wrap, rulers,
  indent guides, inlay hints, ghost text, minimap (later).
- Multi-cursor and rectangular selection.
- Large-file mode above 16 MB: read-only by default, no highlighting or
  LSP; the file loads whole, on a worker (ADR-0068).
- Images (PNG) and binary files (hex view) open in viewers instead (M13.4).

What is built (M4.1, ADR-0063): `editor::view::EditorView` shows a
`text` rope in a `ui` tree, painted through draw lists alone, so `gui`
and `tui` can both show it; the binary shows one for each file opened,
from M4.3. The rustdoc of `editor::view` is authoritative for its sizes and
behavior; in short:

- the text in JetBrains Mono 14 px / 1.5 on `editor-bg`, with a gutter of
  right-aligned line numbers that does not scroll sideways (`text-3`, and
  `text-2` on a line with a cursor's head), each selection in `teal-glow`
  behind its text, a steady `teal` bar at each cursor's head while the
  view has focus, and the `current-line` wash on a line holding a caret
  with nothing selected, so never under a selection;
- tabs to stops four spaces apart; each hidden character `ui`'s
  `is_hidden` names, but the tab, as a U+FFFD marker in `error`, the
  flags of England, Scotland and Wales whole; a line past 10,000 bytes
  cut at a grapheme cluster boundary (what a reader sees as one
  character), with a `text-3` ellipsis where it is cut;
- soft wrap, off at first and on per view, which breaks a line after the
  last space or tab that fits, or else at a cluster boundary, numbering
  only its first row;
- scrolling that costs what is on screen: only the lines shown are laid
  out, and kept until the text, the wrap, the width or the metrics
  change; the wheel scrolls three rows a notch, sideways with Shift or a
  horizontal delta, and at most a view's height an event; `ui`'s
  scrollbars count lines down and units across (the widest line laid
  out so far);
- points map to byte offsets and back, and an offset scrolls into view,
  which editing (M4.2) places and follows carets with; a bad position or
  selection is an `EditorError`, never a panic (ADR-0019).

### Commands and keymaps

- Every action is a named command (`editor.action.copy`,
  `workspace.openFile`, `git.stage`…) with a palette entry.
- **The keymap engine is modal** (ADR-0006): a mode stack plus a key
  sequence parser. The default keymap (M4) uses one mode; vim mode (M7) adds
  the rest (`docs/subsystems/vim-mode.md`).
- Keymaps are TOML; user bindings override defaults; conflicts are listed
  in the keymap viewer.

What is built (M4.6, ADR-0064): `editor::command`, a registry of named
commands, and `editor::keymap`, keymaps read from TOML layers and the
modal engine that resolves keys as they go down, which the shell runs its
shortcuts through. The rustdoc of the two modules is authoritative for
their rules, names and limits; in short:

- a command is an id and its palette title. An id is one or more segments
  joined by `.`, each of ASCII letters and digits and starting with a
  lowercase letter, at most 128 bytes; registering a bad id, a taken one,
  or one whose first segment is `mode` (the engine's) is an error. The
  registry runs nothing itself: its owner runs a command by its id, so a
  plugin's commands (M15.6) can come and go. The palette ranks the
  registry's titles with M3.4's subsequence matcher, which moved into
  `editor::command`;
- the shell registers its 14 commands, `view.showExplorer` to
  `window.close` and `palette.open` ("Command Palette: Show"), from M4.2
  the 40 editing commands after them ("Editing" below), and from M4.13
  the workbench's 5 after those, `view.splitEditor` and
  `view.focusGroup1` to `view.focusGroup4`, and from M4.3 its sixth,
  `file.save` ("Workbench" below);
- keys are steps separated by one space, each its modifiers (`ctrl`,
  `shift`, `alt`, `super`, each at most once, in any order) and one key,
  joined by `+`: `ctrl+shift+p`, `ctrl+k ctrl+s`. A key is named by its
  unshifted US-layout label (`a`, `1`, `/`) or by `core::input::Key`'s
  name in lowercase (`f1`, `pageup`); a modifier key (`leftshift`) ends no
  step. Names are matched without regard to case, and keys are shown in
  one form, `Ctrl+Shift+P`, which reads back the same. A step matches a
  key going down with exactly its modifiers;
- a keymap file has `version = 1`, its `start` mode, and `[keymap.<mode>]`
  tables of `"keys" = "command id"`. The default keymap is
  `keymaps/default.toml`, compiled in from `cargobay-editor`'s copy of it,
  `crates/editor/keymaps/default.toml`, which `cargo xtask crates` keeps
  byte for byte the same (ADR-0076): `start = "insert"`, and
  `[keymap.insert]` with the four shortcuts the shell had, from M4.2
  the editing commands' 41 bindings, from M4.13 the workbench's five:
  Ctrl+\ and Ctrl+1 to Ctrl+4, and from M4.3 Ctrl+S. The user's
  bindings are `settings.toml`'s `[keymap.<mode>]` tables, a layer over
  it, read once at start by the binary, where an empty string unbinds the
  default's keys. A trusted folder's `.cargobay/settings.toml` may have
  `[keymap.<mode>]` tables too, a third layer over both by the same
  rules (`keymap::Layer::Workspace`, M4.3, ADR-0082), which the binary
  gives only while the folder is trusted;
- a binding may name `mode.enter.<mode>`, which pushes a mode the keymap
  has, or `mode.leave`, which pops one, never the last; the stack holds at
  most 32 modes;
- the engine looks keys up in the top mode only. A started sequence waits
  for its next key with no timeout; a key that continues no binding
  cancels it and is consumed; a modifier key going down alone changes
  nothing; a change of mode clears the pending steps; and an auto-repeat
  resolves like a press, saying so, so the shell ignores repeats of its
  commands while M4.2's editing commands can repeat;
- reading never fails for a binding: each problem is kept with the
  keymap, naming the layer, the mode and the keys. Conflicts (the same
  keys twice in one mode and layer, where the first wins; keys that start
  another binding's in one mode, in any layer, where the shorter wins)
  and errors (keys that do not read, a value that is not a string, an
  unknown command or mode, a bad mode, a layer past its limits) are logged
  by the binary as warnings, and overrides (a binding of keys a layer
  below binds) at info, the first 64 and then how many more there were;
- reading takes its limits, by default 4,096 bindings and 32 modes a layer,
  each layer within them on its own, and 8 steps a sequence, never panics, and has a fuzz target, `keymap`.
  Every entry of a layer counts toward its limits before it is looked at,
  so a layer gives at most `max_modes + 1` problems about its modes and
  `2 × max_bindings + 1` about its bindings, however large its tables.

Nothing shows a pending sequence or the problems on screen yet: no task
builds the keymap viewer, and the status bar shows a mode from vim mode on
(M7.2).

### Editing

What is built (M4.2, ADR-0065): `editor::edit::Editor`, an editor view
over an open buffer of `workspace::buffers`, which runs the editing
commands on every cursor at once, answers typed text and the mouse, and
asks its owner for the clipboard. The rustdoc of `editor::edit` is
authoritative for its rules; in short:

- the text and its `History` are the buffer's, not the editor's, since
  ADR-0077 (an open file's text lives in its buffer, which every editor of
  it edits): its owner gives each call the editor's buffer, an edit goes
  through `Buffer::edit`, and the changes come back for the owner to have
  every other editor of the buffer `follow`, its selection moved through
  them. A read-only buffer refuses edits, and its editors still move and
  copy. An editor given another buffer, or one that changed without it,
  returns `EditorError::OutOfStep`;
- 40 commands with `editor.` ids (`editor.cursorWordLeftSelect`,
  `editor.deleteLeft`, `editor.undo`, `editor.copy`…), registered by the
  shell after its own 14, so that the default keymap binds them. The
  shell's palette lists only the commands the shell runs; the
  workbench's lists every one ("Workbench" below);
- motions, each with a `…Select` twin: a grapheme cluster (what a reader
  sees as one character) left or right, a selection collapsing to its
  start or end; a word, a run of word characters or of Visual Studio
  Code's separators (`` `~!@#$%^&*()-=+[{]}\|;:'",.<>/? ``), staying on
  the line; a line up or down to a goal column (a tab to its next stop
  of 4, any other cluster one), by line also with soft wrap on; Home to
  the indentation's end or the line's start; End; the text's start and
  end; and a page, as many lines as rows fit;
- edits: typed text replacing each selection; deleting each selection or
  the cluster or word before or after each caret, a CR LF as one; Enter
  with the line's indentation and the editor's line break (the text's
  first, or LF); Tab to the next stop with spaces, or 4 spaces at the
  start of each line a selection spans; Shift+Tab removing a tab or up to
  4 spaces;
- one undo step a command, typing coalesced within 1 s
  (`TYPING_WINDOW`) with the cursors where it left them, a word at a time,
  and repeated deletions coalesced the same way; undo and redo restore the
  selection of their step;
- the clipboard as requests the owner carries out: a copy or a cut hands
  over a rope; carets copy their whole lines, which paste above the
  caret's line; several cursors copy their selections joined by the line
  break, and a paste of as many lines as cursors gives each one line;
- cursors added a line above or below at the goal column, Alt+click, and
  Escape back to one; a click places the caret, Shift extends, a drag
  selects, a double click selects a word;
- on a line longer than `view::MAX_LINE_BYTES` (10,000 bytes), a motion or
  a deletion reads at most that many bytes either side of the cursor, so
  no keystroke reads more than about 20 KB for each cursor; inside a
  cluster or a word
  longer than that, it stops at the edge, on a char boundary;
- Tab and Shift+Tab stay with a focused editor instead of moving focus,
  for the owner's keymap.

The default keymap binds them as Visual Studio Code does on Linux:
arrows, Ctrl+arrows, Home and End, Ctrl+Home and Ctrl+End, Page Up and
Page Down, each with Shift to select; Backspace, Delete, Ctrl+Backspace and
Ctrl+Delete; Enter, Tab and Shift+Tab; Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y;
Ctrl+C, Ctrl+X and Ctrl+V; Ctrl+A; Shift+Alt+Up and Shift+Alt+Down; and
Escape. From M4.3 the binary puts the workbench in the window and routes
the window's clipboard to it. An editor's tab size, from the
`editor.tab_size` setting (`Editor::set_tab_size`, kept from 1 to 16, 4
by default), sets the spaces Tab and an indent of lines add and the
spaces Shift+Tab removes; a tab character still shows 4 columns wide
(ADR-0082).

### Workbench

What is built (M4.13, ADR-0070, ADR-0077): `editor::workbench::Workbench`,
the shell with a folder's files, the open editors, editor groups, and the
trust prompt and the save question. Its owner keeps the
`workspace::buffers::Buffers`: the workbench never touches the file
system, and hands what needs it back as a `Request` (read a folder, open
a file, the clipboard, an answer), which the owner runs on a worker
(`AGENTS.md` rule 6). The rustdoc of `editor::workbench` is authoritative
for its rules; in short:

- **The explorer.** The Explorer view shows the open editors, a list
  under an `OPEN EDITORS` eyebrow while any is open, and the open
  folder's files, a tree view under a `FILES` eyebrow, as
  `workspace::files` gives them: every entry, folders first, those the
  ignore files leave out dimmed (`Row::dimmed`, `text-3`, `text-2` while
  selected) in every folder, trusted or not, so no file hides from a user
  deciding whether to trust the folder (ADR-0070). Folders stay closed
  until opened, and each is read once, the first time. Enter or a press
  opens or closes a folder and asks to open a file. A symbolic link shows
  and is never followed or opened. The open editors list keeps the
  user's own moves in it until another editor shows. A file's name, in a
  tab, the open editors or the files, shows each hidden character as
  U+FFFD.
- **Editors and groups.** Each editor is an `edit::Editor` over a buffer
  ("Editing" above), and every other editor of the buffer follows its
  edits. The editor area holds one to `MAX_GROUPS` (4) groups side by
  side, with a `ui` splitter between each two, each a tab strip of at
  most `ui::widgets::MAX_TABS` editors over the one it shows; the welcome
  shows while no editor is open. A file opens in the active group, the
  one focus was in last: its editor there, or a new one after the active
  tab. Ctrl+\ splits the active editor to the right, into a new group
  after the active one, with the same buffer, selection and scroll.
  Ctrl+1 to Ctrl+4 focus the editor a group shows. A press on a tab shows
  and focuses its editor; Left, Right, Home and End on a tab strip show
  the tab they move to and leave focus on the strip; Delete or the close
  control closes a tab, and a group's last tab closes the group, unless
  it is the only one. Each time the number of groups changes, each
  splitter gives the group before it an equal share of the space left
  (a quarter of four, a third of three, a half of two), so each divider
  comes out of the groups after it. When a buffer's last editor closes,
  the buffer closes too, unless it has unsaved changes, a save running or
  a question asked, which the owner keeps (M4.3).
- **Sessions.** `Workbench::restore` lays out a `workspace::session`'s
  groups side by side in the order the session gives, a stacked split's
  too, with each editor's selection and scroll; a fifth group's editors
  and later ones go to the fourth, and each group keeps at most
  `MAX_TABS` editors.
- **Events.** Each input event goes to the `ui` tree first, then to the
  editors (typing, presses and drags on their text), then to the
  workbench's widgets (tabs, the explorer, the dialogs) and the shell's.
  A key no widget handled and no modal blocked goes to the keymap: the
  shell runs its commands, the workbench its six, and the editor whose
  text has focus the editing commands, as the palette does, which lists
  every command.
- **The trust prompt.** `Workbench::ask_trust` opens a modal dialog for a
  folder with what `workspace::trust::check` found (ADR-0078, the check
  before trust): its title "Trust this folder?", that trusting a folder
  trusts every folder inside it and lets their code run, the folder's
  path, and either the reason it is never trusted (the root folder, the
  home folder or one holding it) with a single **Close** button, or each
  warning, as `trust::Warning`'s `Display` gives it, in a column that
  scrolls past 160 units, or a line saying none was found, with **Don't
  trust** and **Trust**. Both say what the check does not see (ADR-0078):
  it compares paths, so another path to the home folder, such as a bind
  mount or a spelling in another case, is not refused; it follows links,
  and describes each folder as it was when it ran; on a network or FUSE
  file system the server decides who may write; and it sees whether a
  folder has an access control list, not what the list allows.
- **The save question.** `Workbench::ask_save` opens a modal dialog for a
  `workspace::buffers::SaveQuestion` a save asked (ADR-0068, ADR-0070):
  the file's path, from the open folder when it is inside it, why it asks
  (another hard link, another owner or group for a new file, or a file
  that appeared at the path), and its three answers, **In place**, **New
  file** and **Cancel**. An answer comes back as `Request::Save`, with
  the `SaveMode` that only that question makes, for the owner to give to
  `Buffers::save`.
- Each dialog leaves focus on itself, so Enter or Space alone answers
  nothing. Its buttons that act, **Trust**, **In place** and **New file**,
  open disabled, so keys typed ahead of it, such as Tab, Tab and Space,
  pass over them and can only decline or cancel it, and a press on them
  does nothing (ADR-0079, the dialogs' delay). They are enabled once
  `workbench::DIALOG_DELAY`, 500 ms from the time `ask_trust` or
  `ask_save` is given, has passed and no key is held: a key held when the
  dialog opened, or pressed since, counts until it comes up, a modifier
  too, and the window's loss of focus forgets them, as their releases go
  to another window. `Workbench::next_deadline` gives the main loop the
  delay's end, and `update` and `handle` enable the buttons, without
  moving focus. Escape declines or cancels, and a dialog opened over
  another closes the first, declined or canceled, giving that answer
  back, and starts a delay of its own. A press the tree blocks after a
  dialog closes (ADR-0055) opens no row of the explorer. While a modal is
  open, a file that opens or a group that splits shows its editor and
  leaves focus on the modal. A
  path shows each character that shows nothing or changes how the text
  around it reads (`ui::widgets::is_hidden`: a control, bidirectional
  formatting or invisible format character) as U+FFFD, as the explorer
  does, so `invoice\u{202E}fdp.exe` cannot pass for `invoiceexe.pdf`; a
  warning's `Display` writes such a character as an escape already. A
  paragraph longer than `MAX_PARAGRAPH_LINES` (6) lines is cut on screen,
  its last line ending in an ellipsis, and the accessibility tree has all
  of it.

Also built (M4.3, ADR-0082), for the binary, which shows the workbench
in the window:

- **Save.** `file.save` ("File: Save"), on Ctrl+S, asks the owner to
  save the buffer of the editor with focus, or else the active group's,
  as `Request::SaveFile`.
- **The folder's name.** `Shell::set_folder` names the open folder in the
  title strip as it is, user content, never uppercase, its hidden
  characters shown as U+FFFD; with none it says `NO FOLDER`.
- **Toasts.** `Workbench::notify` shows a toast, its text shown the same
  way, for what the owner reports: a folder that did not open, a file
  that opened read-only or did not save.
- **The session.** `Workbench::session` captures the open folder's
  groups, side by side, with each editor's path, selection and scroll
  and the active group, for the owner to save; `restore` of it lays the
  same workbench out again.
- **Editor settings.** `workbench::EditorSettings`, soft wrap and the
  tab size, which `Workbench::set_editor_settings` gives every editor
  open and each one opened after.
- **The close question.** `Workbench::ask_close` opens a modal dialog
  listing the files with unsaved changes, from the open folder when
  inside it, with **Cancel** and **Close anyway**; the answer comes back
  as `Request::Close`. **Close anyway** acts, so it opens disabled and
  follows the delay and the keys held as **Trust** does; Escape and
  **Cancel** keep the window open.

Left for later: no prompt yet asks to discard a modified
buffer whose last editor closes (the owner keeps it open). `restore`
ignores a split's axis and weights, and a split or a close shares the
space anew rather than keeping the user's splitter positions. Tabs show
no modified or read-only mark, and the open editors list names two
editors of one file the same, with no group. A folder's read that was
cut short or failed shows no message yet.

### Find and replace

What is built (M4.16, ADR-0085, ADR-0088): find and replace in a file,
in each editor group's find widget (`editor::workbench`), with the
searches and replacements it hands its owner to run on a worker
(`editor::find`), which the binary runs. Their rustdoc is
authoritative; in short:

- **The widget.** Each editor group has one find widget, built the first
  time it opens: a modeless overlay, a `panel-solid` panel at the top
  right of the editor the group shows, left of its vertical scrollbar,
  over the text, so the text does not move when it opens (ADR-0088). Its
  first row holds the query's field and three chips, **Case**, **Word**
  and **Regex**, the query's match case, whole word and regular
  expression (`workspace::search::Query`, which reads as Visual Studio
  Code's does, ADR-0085). A second row, shown once the widget is opened
  for replacing and until it closes, holds the replacement's field and
  **Replace** and **Replace all**. The last row holds the count, then
  **Previous**, **Next** and **Close**. The count says `No results`,
  `2 of 7`, `? of 7` while the selection is on no match, `1 of 10,000+`
  past the limit, or `Invalid pattern` for a regular expression the
  engine refuses. The widget follows the editor its group shows and
  keeps its query when it closes, when the group shows another editor
  and when the groups are laid out again; a group a split makes starts
  with its widget closed, and closing a group closes its widget.
- **Opening it.** `find.open` (Ctrl+F) opens the widget of the group
  with focus, or else the active one; `find.openReplace` (Ctrl+H) opens
  it with its replace row. Opened from an editor, the query becomes the
  editor's primary selection if it lies on one line and has at most
  4,096 bytes (`ui::widgets::MAX_INPUT_BYTES`), or with a caret the word
  it is in or before; opened from elsewhere, only an empty query is
  filled. Focus goes to the query's field, its text selected to type
  over, or for Ctrl+H with a query, to the replacement's field.
- **Keys.** In the default keymap, F3 and Shift+F3 select the next and
  previous match (`find.next`, `find.previous`), and open the widget if
  it is closed; Alt+C, Alt+W and Alt+R turn the three toggles on and off
  (`find.toggleMatchCase`, `find.toggleWholeWord`, `find.toggleRegex`);
  Ctrl+Shift+1 replaces (`find.replace`) and Ctrl+Alt+Enter replaces all
  (`find.replaceAll`). In the query's field Enter selects the next match
  and Shift+Enter the previous, and in the replacement's field Enter
  replaces. Escape in the widget closes it and gives focus back to the
  editor; Escape in the editor while the widget is open closes it before
  doing anything else. The palette lists the nine commands, `Find: …`.
- **Every search runs on a worker** (ADR-0088), whatever the buffer's
  size, since some regular expressions take time quadratic in the text:
  `.*b|a` took 6.0 s over 16 KiB on the reference machine. After each
  event the owner asks `Workbench::searches`, which gives a
  `Request::Find`, an `editor::find::FindJob`, for each open widget whose
  editor, buffer version or query changed since its last search, and
  sets the stop of the job that one replaces. A query that is empty or
  that the engine refuses asks for none. `FindJob::run` keeps at most
  `MAX_MATCHES` (10,000) matches, reading the text a chunk at a time only
  while its stop is clear (`Pattern::find_iter_until`), and
  `Workbench::finish_find` drops a result for a job the widget no longer
  waits for, a closed widget, another buffer, or an older version of the
  buffer.
- **Matches.** The editor paints every match in `amber-halo` behind its
  text, under the selection, which is painted in their place where it
  covers them; the current match is the editor's selection, in
  `teal-glow`. When the search that follows the widget's opening or a
  change of its query comes back, the match the caret is in, or else the
  first one after it, is selected and scrolled into view; a search for
  an editor the group shows anew leaves its selection where it was. Next
  and Previous wrap around. An edit
  drops the matches whose text it touched, which may no longer match,
  and moves the rest until the next search's come.
- **Replacing.** **Replace** replaces the selected match, when the
  selection is exactly one of the current search's matches, and selects
  the next one; otherwise it only selects the next. **Replace all**
  replaces every match the search kept, so running it again goes on past
  10,000. Each is a `Request::Replace`, an `editor::find::ReplaceJob`
  that expands each match's replacement on a worker, and
  `Workbench::finish_replace` applies its edits as one undo step only
  while the buffer is at the version they were made for. With the
  regular expression toggle off, the replacement is its text; with it
  on, `$1`, `$name` and `${name}` expand to what a group matched and
  `$$` to `$`, as Rust's `regex` crate expands them
  (`editor::find::Replacement`).
- **The accessibility tree** names the panel a group, `Find`, its fields
  `Find` and `Replace`, its chips toggle buttons by their labels, and the
  count a status, `Matches`, whose value is the count.

Left for later: no preserve case, find in the selection or history of
queries; the count does not say how many of the matches lie before the
caret while it is on none.

### Search view and file finder

What is built (M4.4, ADR-0085, ADR-0096): the Search view of the side
panel and the file finder, in `editor::workbench`, over M4.15's
`workspace::search` and `files::Finder`, with the jobs that run them on
the binary's workers. Their rustdoc is authoritative; in short:

- **The Search view.** While the side panel shows the Search view and a
  folder is open, the view holds a search field named `Search`; the
  chips **Case**, **Word** and **Regex** in a row of their own, since the
  panel can be 160 wide; a status line, `Search status`; a line of notes,
  `Search notes`; and the results, a tree view named `Search results`.
  With no folder open, the view's line says to open one, as before.
  **Search: Find in Files** (`search.findInFiles`, Ctrl+Shift+F) shows the
  view and focuses its field, its text selected to type over; from an
  editor, the editor's selection, or the word at its caret, becomes the
  query, as find's does.
- **When it searches** (ADR-0096, the user's choice on 2026-12-17): 300 ms
  (`SEARCH_DELAY`, Visual Studio Code's `search.searchOnTypeDebouncePeriod`)
  after the last change to the query, or at once on Enter in its field or
  a toggle; Alt+C, Alt+W and Alt+R turn the toggles on and off while
  focus is in the view, and a find widget's otherwise. The workbench's
  `next_deadline` includes the delay, and the owner asks
  `Workbench::start_search` after each event and result and once a turn,
  as the delay can pass with no event; it gives a `Request::Search` when
  a search is due. Each search stops the one before and clears the
  results. An empty query searches nothing and clears them; a regular
  expression the engine refuses searches nothing, and the status says
  `Invalid pattern`.
- **Results as they come.** The owner runs the search on a worker, which
  hands each file's matches back as it finds them (`SearchJob::run`), in
  the explorer's order, and the workbench shows them at once
  (`Workbench::search_found`): a row for the file, `path (count)`, its
  path from the folder's root, over a row for each match, `line: text`,
  its line numbered from 1 with the white space before it left out and
  each tab a space, the match marked as a palette marks what a query
  matched (`Row::matched`). A result of an older search, or of an open
  buffer whose version changed since the search took its text, is
  dropped (`ProjectSearch::accepts`). The status says `Searching…`, then
  `N results in F files…` while the search runs, and once it ends
  `N results in F files`, `10,000+ results in F files` at
  `MAX_MATCHES`, or `No results`; the notes say how many files were
  skipped as over 16 MiB or binary, whether a folder was too large or too
  deep to search whole, and how many files or folders could not be read,
  which the binary logs, at most 16 of them a search. A search whose job
  panicked says `The search failed`.
- **Rows.** A press or Enter on a file's row, or Left and Right, collapses
  and expands its matches, as the explorer opens and closes a folder; the
  rows below move, and the selection stays on its row. A press or Enter
  on a match asks to open its file (`Request::Open`), which the binary
  loads beneath the folder's held root as the explorer's opens are
  (M4.19). When that file shows, its editor selects the match and puts
  its line `REVEAL_LINES` (3) below the top; once laid out, it scrolls the
  match into view whole (`Workbench::reveal`, which the binary calls
  after each frame). A match that no longer fits the file, as it changed
  since the search, puts the caret at the start of its line. Another
  file that loads first leaves the match waiting for its own; a file
  opened from the explorer or the finder drops it.
- **The file finder.** **File: Go to File** (`file.goTo`, Ctrl+P) opens a
  palette named `Go to file` over the window, focused, and asks the
  owner to read the folder's files into an index on a worker
  (`Request::Index`), keeping an earlier index, ranked at once, until the
  read ends. Each change to its query is ranked on a worker
  (`Request::Rank`), and a ranking of an older query is dropped. Before
  a query it lists every file, at most 1,000, in the explorer's order
  (ADR-0096); after one, the best matches first, their matched letters
  marked. A ranking of a new query selects its first file, so Enter opens
  the best match; a ranking of the same query again, as when the read
  ends, keeps the file the user selected (ADR-0054). Enter opens the file
  selected (`Request::Open`) and closes the finder; Escape closes it. Its
  empty line says `Reading the folder's files…` until the read ends, `No
  files match.` after, `Open a folder to find its files.` with no folder
  open, and `The folder's files could not be read.` if the read's job
  panicked; a folder with more than `MAX_INDEXED` (100,000) files says
  so in a toast.
- **The accessibility tree** names the view's field `Search`, its chips
  toggle buttons by their labels, its two lines statuses, `Search status`
  and `Search notes`, whose value is their text, and its results' rows
  tree items by their text; the finder is a palette named `Go to file`.

Left for later: replacing across files (ADR-0096, in the backlog); no
include or exclude patterns, history of queries, or search in open
editors only; a file's row shows its path, not its name with its folder
dimmed; the results do not follow edits made after the search, which
runs again only when asked; and the finder has no recently opened files.

### Shell layout (jabbott.dev look, `docs/subsystems/ui-and-theme.md`)

```
┌─ CARGOBAY ── workspace ─────────────────────────── title strip, teal glow rule ─┐
│ ▣ │ EXPLORER            │ breadcrumb / path                                        │
│ ⌕ │ ▌OPEN EDITORS       │                                                          │
│ ⑂ │  main.rs            │                editor (editor-bg)                         │
│ ⚙ │ ▌CARGOBAY           │                                                          │
│ ⬡ │  crates/            ├──────────────────────────────────────────────────────────┤
│ ✦ │  docs/              │ PROBLEMS  TERMINAL  OUTPUT  DEVICES     bottom panel       │
├───┴─────────────────────┴──────────────────────────────────────────────────────────┤
│ ● rust-analyzer  ● git main  NORMAL  Ln 12, Col 4  UTF-8  LF  Rust     status bar   │
└────────────────────────────────────────────────────────────────────────────────────┘
```

Activity bar views: Explorer, Search, Source Control, Toolchains, Devices
(Android/iOS), Agents.

What is built (M3.4, ADR-0060): `editor::shell` builds this frame in a `ui`
tree, and the `cargobay` binary shows it in `gui`'s window. The rustdoc of
`editor::shell` is authoritative for its sizes and behavior; in short:

- a title strip 40 high, with the brand, the workspace's line (`NO
  FOLDER`, or from M4.3 the open folder's name) and the header's `teal`
  glow rule; an
  activity bar 48 wide with an outline icon for each view (`gui::icons`)
  and a tooltip naming it; a status bar 24 high on `bar`, with
  rust-analyzer's and git's status dots, off until their tasks, and the
  palette's shortcut;
- the side panel beside a splitter, at 22% of the space beside the bar
  and at least 160 wide, and the bottom panel under one, the editor area
  above it at 70% of the height; each panel can be hidden, and its space
  goes to the editor area;
- every view and bottom tab empty until its task, saying so in a line,
  the Explorer and, with a folder open, the Search view built since
  (M4.13, M4.4); the editor area shows the backdrop, with a welcome line;
- the command palette lists the 14 commands of the shell's command
  registry (M4.6), and in the workbench every command of it, ranked by a
  subsequence matcher that scores word starts
  and runs higher; in the default keymap, Ctrl+Shift+P or F1 opens it,
  and Ctrl+B and Ctrl+J toggle the panels, on a key going down, for a key
  no widget handled and no modal blocked;
- a tooltip shows 500 ms after the pointer rests on its node, and at once
  for keyboard focus, through the main loop's deadline;
- the settings `[ui] side_panel` and `bottom_panel` in `settings.toml`
  say which panels show at start, read by the binary through
  `workspace::settings` (M4.7), read-only.

### Panels

| Panel | Backed by | Milestone |
| :- | :- | :- |
| Explorer, Open editors | `workspace` | M4 |
| Search (project) | `workspace::search` | M4 |
| Problems | `lang` diagnostics, cargo tasks | M6 |
| Terminal | `term` | M5 |
| Toolchains | `toolchain` | M5 |
| Outline, Markdown preview | `lang`, `markdown` | M6 |
| Source control, diff, blame | `vcs` | M8 |
| Agents, chat, edit proposals | `agent` | M9 |
| SDK manager, Devices, Logcat, Build artifacts | `mobile`, `toolchain` | M10 |
| Simulators, Signing identities | `mobile` | M11 |
| Debug (variables, stack, breakpoints, console) | `lang::dap` | M13 |

### Dialogs that protect the user

- **Trust prompt** when opening a folder (built in M4.13, "Workbench"
  above; the window shows it from M4.3).
- **Close question** when the window closes with unsaved changes (built
  in M4.3, ADR-0082).
- **Save question** when a save would split a hard link or change a
  file's owner or group (built in M4.13, ADR-0068, ADR-0070).
- **Install plan** before any managed install (steps, sources, licenses).
- **Edit proposal** diff before any agent change.
- **Signing** password prompts that never echo and never persist.

## Tests

- Command tests drive `editor` headlessly and assert buffer, cursor and
  view state.
- Golden frames of the shell at 1280×800 and 1920×1080, with the palette
  open, and at scale 2, drawn by the `cargobay` binary's `tests/golden.rs`
  over the backdrop (M3.4, ADR-0060); TUI snapshots of the same layout
  (M7.5).
- Golden frames of the editor view alone, drawn by the same
  `tests/golden.rs` (M4.1, ADR-0063): a Rust-like text with tab-indented
  lines, hidden characters' markers, a selection over two lines and a
  second caret, with keyboard focus, at 800 × 480 with soft wrap off and
  on, and at 400 × 240 at scale 2; 10,000 lines scrolled to their end
  and sideways, with pointer focus (the cursor, and no focus outline);
  and a line past 10,000 bytes scrolled to its cut marker.
- The scrolling budget (M4.1): `cargobay-bench`'s `editor` suites scroll
  the view a wheel notch at a time through 10,000 lines at 1920 × 1080,
  with soft wrap off, and on through lines a fifth of which wrap,
  painting each frame's damage, and time the notch that first lays out
  a 10,000-byte line (`docs/04-quality.md` → "Benchmarks").
- The shell's behavior, headless (`crates/editor/tests/shell.rs`, M3.4):
  its layout at three sizes, hidden panels, the activity bar, the palette
  and its ranking, the shortcuts, the tooltip's timer, the accessibility
  tree, and idleness; and from M4.6 the palette's 14 commands, a keymap
  from the shell's owner in place of the default one, and keys a widget
  handled or a modal blocked never reaching the keymap.
- Keymaps and the engine, headless (`crates/editor/tests/keymap.rs`,
  M4.6): the default keymap, with no problems and every binding naming a
  registered command; a keymap of two modes switching between them;
  pending sequences, their cancel, auto-repeats and modifier keys; the
  user's layer, its overrides and its modes; from M4.3 a trusted
  folder's layer over both, with its own limits; each conflict and error
  reported, naming its layer; the limits at their defaults; the file's
  errors; and a property test of the engine's bounds. Unit tests check the notation
  (with a property test that any spelling of keys reads back the same),
  the command ids and the registry. The fuzz target `keymap`
  (`crates/editor/tests/fuzz.rs`) reads any text as a keymap file, as the
  user's layer, split between the user's and the workspace layers, and as
  keys (`docs/04-quality.md` → "Fuzz smoke").
- The editor view's behavior, headless (`crates/editor/tests/view.rs`,
  M4.1): the gutter, tab stops, hidden characters' markers, selections and
  cursors, the current line, scrolling with soft wrap off and on, the
  scrollbars, the long-line cut, a 10,000-line file scrolled to its end in
  bounded frames, points and byte offsets round-tripping (a property
  test), bad selections, the accessibility tree, and idleness.
- The editing commands, headless (`crates/editor/tests/edit.rs`, M4.2,
  ADR-0065): every motion, with its goal column and on CR LF and
  clusters of several chars; typing, deleting, new lines, indenting and
  outdenting; undo steps, a word of typing at a time, and the selection
  they restore; 1,000 carets typing together; the clipboard's requests,
  whole lines and spread pastes; the mouse; Tab kept from the tree;
  every command at the ends of four small texts; motions bounded on a
  200 KB cluster and on 200 KB of regional indicators; and a property
  test, which prints its seed when it fails, that random commands keep
  the selection in the text and undo brings the first text back. Unit
  tests check the bounded motions on long lines.
- The keystroke budgets (M4.2): `cargobay-bench`'s `editor/keystroke`
  suite types at 10,000 carets of 100 MB at 1920 × 1080, and its
  `editor/crafted` suites run seven keystrokes on each of M1.1's crafted
  100 MB lines, each painting its frame (`docs/04-quality.md` →
  "Benchmarks").
- Folders, trust and settings, headless (`crates/workspace/tests/`,
  M4.7): `folder.rs` matches 98 cases whose answers Git 2.43.0's `git
  check-ignore` gave, the precedence of the three kinds of ignore file
  on a tree, a walker's reading, files past each limit and past the
  budget of all of them, a linked `.gitignore` and a linked folder left
  unread, and hostile patterns in linear time;
  `trust.rs` the untrusted default, grants that persist and cover their
  subfolders, revoking, another store's grant kept, unusable files never
  overwritten, the limits, and a link out of a trusted folder; since
  M4.14 the root, the home folder and a folder holding it refused, the
  home folder reached through a link refused by its canonical path, only
  the root refused with no home folder known, a hand-written grant of a
  refused folder that trusts nothing, is logged and can be revoked, the
  check refusing what the store refuses, the check's warning about a
  folder others may write on the real file system, a home folder through
  a missing name and `..` refused where it leads, and one that is not
  absolute refusing only the root and logged (unit tests in `trust.rs`
  give each concern on a made-up path up to the root, the process's own
  group exempt only when numbered as its user, each kind of access
  control list with and without a mask that allows writing, a list that
  cannot be read, an unreadable folder, an unsupported system, and the
  sentences each shows); and
  `settings.rs` the layers, each kind's fallback and its logged warning,
  unusable files, an untrusted workspace's file never read, writing back
  with comments and unknown keys kept, writes refused unchanged, a
  workspace's file or `.cargobay` that is a link (to a file outside the
  folder, or to its own `Cargo.toml`) neither read nor written, and a
  workspace's file that no trusted folder gave left unused. The fuzz targets `ignore` and
  `settings` (`crates/workspace/tests/fuzz.rs`) check the precedence
  rules and compare the matcher with a port of Git's `wildmatch`, and
  resolve, edit and read settings and trust files
  (`docs/04-quality.md` → "Fuzz smoke").
- Buffers, the file tree and sessions, headless
  (`crates/workspace/tests/`, M4.11): `buffers.rs` opens, edits and saves
  files byte for byte with the jobs on other threads, one buffer a file
  however it is spelled, a large file read-only until made editable and a
  file that is not text read-only for good, a file with a second hard link
  stopping the save and each answer doing what it says, an ordinary file
  saving without a question where `platform` can tell, serialized saves,
  stale results and failures; a unit test makes the temporary file read
  as another group, as a setgid folder would, and checks that the save
  asks and each answer works. From M4.12 (ADR-0070), `buffers.rs` also
  renames other programs' files over the path, twice, deletes the file
  and makes it again, deletes it for good, and renames an ordinary file
  over it, while the question waits: no answer writes into the file there
  now, and the save asks again or saves as a checked save; unit tests
  compare identities and questions, use an answer twice, after another
  save and for another buffer, change a group between the question and
  "save as a new file", and answer a question where nothing can be read,
  and where a look failed. `files.rs` reads a tree with its ignore
  files, opens and closes folders, drops a stale read, reports a folder
  that cannot be read and an ignore file that cannot be used, refuses
  paths out of the tree, and shows a link without following it.
  `session.rs` round-trips a session through the user data folder,
  refuses another folder's, the documented example reads, files that are
  not sessions are refused, a session past a limit is not written, and a
  selection is restored only where it fits the file. The fuzz target
  `session` (`crates/workspace/tests/fuzz.rs`) reads any bytes as a
  session file (`docs/04-quality.md` → "Fuzz smoke").
- Reads beneath a folder (M4.17, ADR-0087): unit tests in `read.rs`,
  each run through both ways of reading (`platform`'s opens and the one
  by name that other systems keep), read within each limit, refuse a
  link at the file's name beneath the root and follow it for the user's
  own files, refuse a link and a file where a folder is on the way with
  the folders down to it, refuse a path outside the root, up out of it
  or the root itself, and read a missing folder, or a root deleted after
  it opened, as no file. `search.rs`'s
  `a_link_swapped_in_while_searching_never_shows_a_file_outside` runs
  2,000 searches while another thread swaps a folder of 32 files and a
  file for links outside the folder and back: no match comes from
  outside. Read by name, as before M4.17, the same test failed in each of
  six runs, so it prints `SKIPPED:` where `platform` has no opens yet
  (macOS until M11.8, Windows until M12.2). `cargobay-platform`'s own tests swap each name between each
  step of an open (`docs/subsystems/sys-and-platform.md` → Tests).
- Watching and changes on disk, headless (M4.21, ADR-0097):
  `crates/workspace/tests/watch.rs` runs a watcher on real folders, with
  the system's watches and short times, waiting each time for the path
  it changed last: a change in an included folder reported, alone; a
  folder made with a file written at once, both reported, and the file
  reported again when written later; nothing from an ignored folder or
  `.git`; an ignore file's change watching the folder it no longer
  ignores, and no longer the one it ignores again; a named file reported
  alone, outside the folder and in an ignored one; past a test's limit
  of one watch, the limit reported once and a polled folder's changes,
  a folder made in it included; a removed folder reported, and one made
  again at its path watched; a renamed folder watched at its new path; a
  named file's missing folder polled until it is made, then watched; no
  folder given, no longer watched; and nothing after a stop. On a system
  that cannot watch yet, each checks that the watcher says so. Unit tests
  in `watch.rs` check the gathering with made-up times (quiet, at most,
  past 10,000 paths, and options past what an `Instant` holds), which
  paths a report affects, how two listings differ, two overflows walking
  the folder again once, and the folder itself gone, polled, and walked
  again when it comes back; and, from the security review, the folders
  past `most_folders` left out with the limit reported once and a named
  file's folder still watched, a folder past `most_polled` not listed
  until it can be watched and then reported changed, a folder made one
  deeper than the walk goes not watched, and a problem reported again
  once its folder was forgotten. `buffers.rs` checks a clean buffer reloaded as one
  undo step that undo takes back, replacing only the span that changed;
  a buffer's own save and a file written with the same bytes as no
  change; a format changed alone; a modified buffer marked and its save
  refused until the answer to that change, the answer kept for the same
  change and not for another, refused for another buffer, and used once;
  a reload dropping unsaved changes that undo brings back; a deleted file
  marked, cleared when it comes back, and made again by a save; a check
  made before another dropped, a save refused while a check runs and a
  check while a save runs, a check of a buffer closed meanwhile dropped,
  and, from the security review, a save started during a check of a file
  with a second name, whose answer would have written over the other
  program's text, refused, and a save's question answered after a change
  on disk refused; a buffer edited while its check ran marked, or checked again; a
  folder's file checked beneath its root, a link swapped in refused; and
  `Debug` that never shows the text. Unit tests check the reload's span
  in 12 cases, on whole and chunked ropes, and a property test of 2,000
  pairs of texts that the change always makes the new text, on char
  boundaries.
- The root held open (M4.18, ADR-0091): `search.rs`'s
  `a_root_swapped_for_a_link_after_it_opened_is_still_the_one_read`
  moves the whole root aside after `Folder::open` and puts a link to a
  folder outside at its path: a search then finds only the held folder's
  file, its `.gitignore` still leaves a file out, and a name only the
  folder outside has is not there.
  `a_root_swapped_while_searching_never_shows_a_file_outside` runs 2,000
  searches while another thread swaps the root for a link outside and
  back: no match comes from outside. `settings.rs`'s
  `a_folder_swapped_for_a_link_after_it_opened_has_its_own_settings_read`
  reads the held folder's `.cargobay/settings.toml` after the same swap.
  Before M4.18, the first and last of these read the folder outside, and
  the second found 138 matches from outside in one run; each prints
  `SKIPPED:` where `platform` holds no root (macOS until M11.8, Windows
  until M12.2). `folder.rs`'s
  `folders_are_equal_by_their_root_and_a_clone_reads_once_the_first_drops`
  compares folders by their root and reads a clone's ignore files after
  the folder it came from is dropped. From M4.19 (ADR-0090), `buffers.rs`
  loads a folder's file beneath it as the one buffer of the file; refuses
  a file outside the folder, by its path or through a link in the
  folder, the root itself, and a folder at a file's name; loads nothing
  through a root swapped for a link after the folder opened; and runs
  4,000 loads while another thread swaps the file, and a folder on
  another file's path, for links outside and back: none loads text from
  outside, and each returns. Before M4.19 that test loaded the file
  outside 2 to 12 times a run. From ADR-0094, it also follows a link in
  the path `Buffers::open` is given, and runs 40,000 such loads while the
  same swaps run: no buffer holds the text of a file other than the one
  it is named after; with `open_regular` in its place, 4 of 5 runs found
  one. A FIFO swapped in is refused by
  `platform`'s own tests of `open_beneath` and `open_regular` (M4.17),
  since `workspace`'s tests cannot make one without `unsafe` or a
  platform `cfg`.
- The open budget (M4.11): `cargobay-bench`'s `workspace/buffers/open/100mb`
  opens a 100 MB file as a worker and the main loop would
  (`docs/04-quality.md` → "Benchmarks").
- The workbench, headless (`crates/editor/tests/workbench.rs`, M4.13):
  a folder's entries in the explorer with ignored ones dimmed, in trusted
  and untrusted folders, a nested ignore file's entries too, and a link
  shown and never opened; a folder opened and closed, and a file
  asked to be opened; tabs opening, switching and closing, the open
  editors following; Ctrl+\ splitting up to four groups side by side,
  each with its exact share, and Ctrl+1 to Ctrl+4 focusing them; a split
  keeping the selection and the scroll, and a paste reaching the editor
  that asked; a read-only buffer refusing typing while its editor moves;
  a session's stacked groups, and more than four, restoring side by
  side; the trust prompt refusing the root, the home folder and one
  holding it, warning about each concern, saying when it found none and
  that subfolders are trusted too, a bidirectional override in a path
  shown as U+FFFD, and its answers; a file opened and a group split under
  a dialog leaving focus on it; a press the tree blocks after a dialog
  closes opening no row; a restored group kept to `MAX_TABS` editors,
  showing its selected tab; a tab naming a file with a hidden character
  by U+FFFD; the save question
  with its file and reasons, each of its three answers reported to the
  owner and carried out through `Buffers` (in place writing through both
  names of a hard link, a new file splitting it, and Cancel, Escape and
  another dialog saving nothing); the palette listing all 69 commands
  and running the workbench's; and the explorer's parts showing only in
  the Explorer view. From M4.3: Ctrl+S and `file.save` asking to save
  the right buffer; the title strip naming the folder; a session holding
  each group's editors and restoring to itself; a toast's hidden
  characters and its close; the editor settings reaching every editor;
  and the close question, its files, its delay and each answer. Unit tests in `workbench/dialogs.rs` check a
  paragraph's hidden characters made U+FFFD, the three flags kept whole,
  and the ellipsis that ends a cut paragraph.
- Find and replace, headless (`crates/editor/tests/workbench.rs`, M4.16,
  ADR-0088), each search and replacement run on a thread of its own as
  the binary's workers run it: Ctrl+F filling the query with the word at
  the caret, painting every match and selecting the one the caret is in,
  the panel at the top right of the editor; each toggle by its key and
  by its chip, and from the palette; Enter, Shift+Enter, F3, Shift+F3,
  **Next** and **Previous** stepping through the matches and wrapping;
  Ctrl+H and the replacement's field, `$2`, `${key}` and `$$` expanded
  with the regular expression toggle on and kept as typed with it off,
  Enter, Ctrl+Shift+1 and **Replace**; **Replace all** and
  Ctrl+Alt+Enter as one undo step, undone and redone whole; a search and
  a replacement for an older version of the buffer dropped, and a newer
  search stopping the one before; Escape, in the widget and in the
  editor, and **Close**; the widget following the editor its group
  shows, a split and a closed group, and a pattern the engine refuses;
  and 10,000 matches kept, with **Replace all** going on past them. Unit
  tests in `find.rs` check the replacement's expansion, moving between
  matches, the count, and the jobs, stopped and not; unit tests in
  `view/area.rs` check the matches an edit drops and moves. The
  binary's unit tests (`crates/app/src/app/tests.rs`) run a search and
  **Replace all** through its jobs, undone in one step, and check that a
  replacement that panicked is no longer waited for. Golden
  frames of the widget, searching and with its replace row, are drawn by
  the binary's `tests/golden.rs` (`workbench_find_1280x800` and
  `workbench_replace_1280x800`).
- The Search view and the file finder, headless
  (`crates/editor/tests/search.rs`, M4.4, ADR-0096), each search, read
  and ranking run on a thread of its own as the binary's workers run
  them: Ctrl+Shift+F showing the view, its field focused and the word at
  the caret searched; a search 300 ms after the last change to the
  query, and not a millisecond before, and at once on Enter, a chip, or
  Alt+C, Alt+W and Alt+R in the view; a refused pattern; each file's
  matches shown as they come, in the explorer's order, with the status
  counting them and the notes naming a binary file skipped; an older
  search's results dropped; an open buffer searched, and its results
  dropped once it changes; an empty query clearing the results; files
  collapsed and expanded by press, Enter, Left and Right, the selection
  on its row; a match opened, selected and its line near the top, scrolled
  into view on a long line, put at its line when it no longer fits, kept
  waiting while another file loads and dropped by the explorer's open; a
  search that panicked; no folder; the palette running both commands;
  and the finder listing every file before a query, ranking each query,
  an older ranking dropped, its best match selected and a refresh keeping
  the user's pick, Enter and Escape, no folder, and a read that panicked.
  Unit tests in `workbench/search_view.rs` check a match's row and the
  status's counts. The binary's unit tests run a search through its
  jobs, streamed before it ends and started once typing stops, open a
  match beneath the folder, run the finder's read and rankings and open
  its file, and check that a search or a read that panicked says so
  (`crates/app/src/app/tests.rs`); its jobs' tests check that a search
  hands each file's matches on and stops once they have nowhere to go
  (`jobs.rs`), and its workers' that each is sent as it comes, waking the
  loop (`workers.rs`).
- Golden frames of the workbench at 1280 × 800, drawn by the binary's
  `tests/golden.rs` (M4.13): the explorer with a folder open, ignored
  entries dimmed and a file open; two groups after a split, a file in
  each; and the trust prompt with three warnings; from M4.3, which names
  the folder in each, the close question over two changed files.
- Responsiveness suite with slow fakes (`docs/04-quality.md`).
