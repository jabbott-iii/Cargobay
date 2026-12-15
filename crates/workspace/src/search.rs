// Copyright 2026 Joseph Anthony Abbott III
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Project search: a [`Query`] the user types, compiled once into a
//! [`Pattern`], and a [`SearchJob`] that searches a folder's files on a
//! worker, handing each file's matches to its caller as it finds them
//! (M4.15, ADR-0085).
//!
//! New in Cargobay.
//!
//! # Queries
//!
//! A query reads as Visual Studio Code's does. Its text is found
//! literally, ignoring case, unless the toggles say otherwise:
//!
//! - [`Query::match_case`]: letters match only in the case typed;
//! - [`Query::whole_word`]: a match counts only where neither of its edges
//!   falls between two word characters, those `\w` matches (letters,
//!   digits, marks and `_`). Matches are taken from the left, none
//!   overlapping, and one that fails is skipped: `cat` finds the `cat` of
//!   `a cat` and `cat()`, not that of `concat`;
//! - [`Query::regex`]: the text is a regular expression in
//!   `cargobay-regex`'s syntax, which is Rust's `regex` crate's
//!   (ADR-0084), with `^` and `$` matching at each line's start and end.
//!
//! [`Query::compile`] makes the [`Pattern`] that M4.16's find in a file and
//! this module's search share; a regular expression it refuses, or a text
//! past [`Limits::DEFAULT`](cargobay_regex::Limits::DEFAULT), is
//! [`WorkspaceError::Query`]. An empty query matches nothing.
//!
//! # Which files
//!
//! A [`SearchJob`] walks the folder's regular files that its ignore rules
//! include, as the explorer marks them ([`crate::files`]): never into an
//! ignored folder or through a symbolic link, folders first, each folder's
//! names in the explorer's order, holding only the ignore files of the
//! folders on its path. It skips a file of more than
//! [`SearchLimits::max_file_bytes`] (16 MiB by default) without reading
//! it, and a binary file: one with a NUL byte in its first 8 KiB, a test
//! like Git's, unless it starts with a UTF-16 byte-order mark, since
//! UTF-16 text holds NUL bytes. It reads
//! the rest as a buffer loads them ([`cargobay_text::encoding::decode`]),
//! so a match's offsets are those of the file opened in an editor.
//!
//! A file open in a buffer is searched in the buffer's text, so unsaved
//! edits count, and its results name the buffer and the version searched
//! ([`Source::Buffer`]). A buffer of a file the walk does not reach (an
//! ignored file, one outside the folder, one not yet saved) is not
//! searched.
//!
//! A search reads files and runs nothing, so it works in a folder the
//! user has not trusted (ADR-0014, ADR-0085).
//!
//! # Streaming and stopping
//!
//! [`SearchJob::run`] hands each file's [`FileResults`] to its caller's
//! function as soon as the file is searched, and that function can stop
//! the search by returning `Break`. It stops at
//! [`SearchLimits::max_matches`] matches (10,000 by default), keeping
//! that many, and says so ([`End::MatchLimit`]). It returns a
//! [`SearchDone`] with what it searched and skipped.
//!
//! # Current and stale results
//!
//! The owner keeps a [`ProjectSearch`]. [`ProjectSearch::start`] gives the
//! job of a new search and stops the one before, which may still send what
//! it found before it noticed; [`ProjectSearch::accepts`] keeps only
//! results of the latest search, and of a buffer only while the buffer is
//! at the version searched, so results for an older version are dropped.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::ops::{ControlFlow, Range};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use cargobay_regex::{FindIter, Limits, Options, Regex};
use cargobay_text::encoding;
use cargobay_text::rope::{Chunks, Rope};

use crate::WorkspaceError;
use crate::buffers::{BufferId, Buffers, LARGE_FILE_BYTES, Version};
use crate::files::{Reach, Step, walk};
use crate::folder::{Folder, IgnoreLimits};
use crate::read::{self, Links};

/// The most matches one search keeps: 10,000 (ADR-0085).
pub const MAX_MATCHES: usize = 10_000;

/// How much of a file's start is looked at for a NUL byte: 8 KiB.
pub const BINARY_PROBE_BYTES: usize = 8 * 1024;

/// The longest preview of a line, in bytes: a longer line is cut around
/// the match.
pub const MAX_PREVIEW_BYTES: usize = 256;

/// How much of a cut line a preview keeps before the match, in bytes.
const PREVIEW_BEFORE: usize = 64;

/// What the user typed, and the toggles that say how to read it (the
/// [module documentation](self#queries)).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Query {
    /// The text to find.
    pub text: String,
    /// Whether letters match only in the case typed; off by default.
    pub match_case: bool,
    /// Whether a match must not start or end inside a word; off by
    /// default.
    pub whole_word: bool,
    /// Whether the text is a regular expression; off by default.
    pub regex: bool,
}

impl Query {
    /// The query for `text`, found literally and ignoring case.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Compiles the query into a [`Pattern`], within
    /// [`Limits::DEFAULT`](cargobay_regex::Limits::DEFAULT).
    ///
    /// # Errors
    ///
    /// [`WorkspaceError::Query`] when the regular expression is refused: it
    /// is malformed, uses syntax `cargobay-regex` does not have, or passes
    /// one of its limits, as a literal text past 64 KiB does too.
    pub fn compile(&self) -> Result<Pattern, WorkspaceError> {
        let source = if self.regex {
            self.text.clone()
        } else {
            escape(&self.text)
        };
        let mut options = Options::default();
        options.case_insensitive = !self.match_case;
        options.multi_line = true;
        let regex = Regex::with_options(&source, options, Limits::DEFAULT)
            .map_err(|source| WorkspaceError::Query { source })?;
        Ok(Pattern {
            query: self.clone(),
            regex,
        })
    }
}

/// A compiled [`Query`], which a worker can share: a `Regex` is plain
/// data.
#[derive(Clone, Debug)]
pub struct Pattern {
    query: Query,
    regex: Regex,
}

impl Pattern {
    /// The query it was compiled from.
    pub fn query(&self) -> &Query {
        &self.query
    }

    /// The regular expression it searches with: the query's text, escaped
    /// unless [`Query::regex`], with the `i` flag unless
    /// [`Query::match_case`], and the `m` flag. Whole word is not in it; it
    /// is a check on each match ([`Pattern::find_iter`]).
    pub fn regex(&self) -> &Regex {
        &self.regex
    }

    /// Whether the query's text is empty, so that it matches nothing.
    pub fn is_empty(&self) -> bool {
        self.query.text.is_empty()
    }

    /// The matches in `text`, from the left, none overlapping, as byte
    /// ranges, with [`Query::whole_word`]'s check applied (the [module
    /// documentation](self#queries)). Nothing for an empty query.
    ///
    /// Each match takes time linear in the text; for some regular
    /// expressions every match together takes time quadratic in it
    /// ([`Regex::find_iter`]), so search a large text on a worker.
    pub fn find_iter<'a>(&'a self, text: &'a Rope) -> Matches<'a> {
        self.find_iter_watched(text, None)
    }

    /// [`Pattern::find_iter`], which ends once `stop` is set: the regular
    /// expression reads `text` a chunk at a time only while it is clear,
    /// so the matches end within a chunk of text, even inside one slow
    /// match. A caller tells that end from the text's by `stop`, which it
    /// reads after the last match. M4.16's find in a file runs its jobs
    /// with it, so that a newer search stops an older one (ADR-0088).
    pub fn find_iter_until<'a>(&'a self, text: &'a Rope, stop: &'a AtomicBool) -> Matches<'a> {
        self.find_iter_watched(text, Some(stop))
    }

    /// [`Pattern::find_iter`], reading `text` only while `stop` is clear: a
    /// search the owner stops ends within a chunk of text, even inside one
    /// slow match, and its caller tells that end from the text's by `stop`.
    fn find_iter_watched<'a>(
        &'a self,
        text: &'a Rope,
        stop: Option<&'a AtomicBool>,
    ) -> Matches<'a> {
        let chunks = Watched {
            chunks: text.chunks(),
            stop,
        };
        Matches {
            text,
            whole_word: self.query.whole_word,
            inner: (!self.is_empty()).then(|| self.regex.find_iter_in_chunks(chunks)),
        }
    }
}

/// A rope's chunks, which end early once `stop` is set.
struct Watched<'a> {
    chunks: Chunks<'a>,
    stop: Option<&'a AtomicBool>,
}

impl<'a> Iterator for Watched<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        // A flag only: `Relaxed` is enough, the next look sees it, and the
        // caller's own look, on this thread, sees what this one saw.
        if self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
            return None;
        }
        self.chunks.next()
    }
}

/// The matches of a [`Pattern`] in a rope ([`Pattern::find_iter`]).
pub struct Matches<'a> {
    text: &'a Rope,
    whole_word: bool,
    inner: Option<FindIter<'a, 'a, Watched<'a>>>,
}

impl fmt::Debug for Matches<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Matches")
            .field("text", self.text)
            .field("whole_word", &self.whole_word)
            .finish_non_exhaustive()
    }
}

impl Matches<'_> {
    /// The next match of the regular expression, and whether it passes
    /// whole word's check, so that a caller can count the matches it
    /// skips too.
    fn next_candidate(&mut self) -> Option<(Range<usize>, bool)> {
        let found = self.inner.as_mut()?.next()?.range();
        let passes = !self.whole_word || is_whole_word(self.text, &found);
        Some((found, passes))
    }
}

impl Iterator for Matches<'_> {
    type Item = Range<usize>;

    fn next(&mut self) -> Option<Range<usize>> {
        loop {
            let (found, passes) = self.next_candidate()?;
            if passes {
                return Some(found);
            }
        }
    }
}

/// Whether neither edge of `found` falls between two word characters.
fn is_whole_word(text: &Rope, found: &Range<usize>) -> bool {
    let before = char_before(text, found.start);
    let after = char_at(text, found.end);
    let (first, last) = if found.is_empty() {
        (after, before)
    } else {
        (char_at(text, found.start), char_before(text, found.end))
    };
    let inside =
        |a: Option<char>, b: Option<char>| a.is_some_and(is_word) && b.is_some_and(is_word);
    !inside(before, first) && !inside(last, after)
}

/// The character that ends at byte `at`, if any.
fn char_before(text: &Rope, at: usize) -> Option<char> {
    let start = text.floor_char_boundary(at.checked_sub(1)?);
    text.chars_in(start..at).ok()?.next()
}

/// The character that starts at byte `at`, if any.
fn char_at(text: &Rope, at: usize) -> Option<char> {
    text.chars_in(at..text.len()).ok()?.next()
}

/// Whether `c` is a word character: one `\w` matches.
fn is_word(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric() || c == '_';
    }
    static WORD: OnceLock<Option<Regex>> = OnceLock::new();
    WORD.get_or_init(|| Regex::new(r"\A\w\z").ok())
        .as_ref()
        .is_some_and(|word| word.is_match(c.encode_utf8(&mut [0; 4])))
}

/// `text` with every character a regular expression gives a meaning
/// escaped, as Rust's `regex::escape` escapes them.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// The bounds on one search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SearchLimits {
    /// The largest file read, in bytes; a larger one is skipped without
    /// being read ([`SearchSummary::large`]).
    pub max_file_bytes: u64,
    /// The most matches kept; the search stops at the next one
    /// ([`End::MatchLimit`]).
    pub max_matches: usize,
}

impl SearchLimits {
    /// 16 MiB a file ([`LARGE_FILE_BYTES`]) and [`MAX_MATCHES`] matches.
    pub const DEFAULT: Self = Self {
        max_file_bytes: LARGE_FILE_BYTES,
        max_matches: MAX_MATCHES,
    };
}

impl Default for SearchLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Which search a result is from: each [`ProjectSearch::start`] makes a
/// new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SearchId(u64);

/// What a file's matches were found in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// The file, read from the disk.
    File,
    /// An open buffer's text, at a version.
    Buffer {
        /// The buffer.
        id: BufferId,
        /// The version searched.
        version: Version,
    },
}

/// One match, with the line it starts on. Its `Debug` shows the preview's
/// length, not its text, which may hold a secret.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LineMatch {
    /// The match's bytes in the text.
    pub range: Range<usize>,
    /// The line it starts on, counted from 0. Lines end at LF, CR LF or a
    /// lone CR (ADR-0019).
    pub line: usize,
    /// Where it starts in that line, in bytes.
    pub column: usize,
    /// The line, without its line break, or the part of it around the
    /// match when it is longer than [`MAX_PREVIEW_BYTES`].
    pub preview: String,
    /// The match's bytes in `preview`, cut at the preview's end: a match
    /// can go on past it, into later lines.
    pub preview_range: Range<usize>,
}

impl fmt::Debug for LineMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LineMatch")
            .field("range", &self.range)
            .field("line", &self.line)
            .field("column", &self.column)
            .field("preview_bytes", &self.preview.len())
            .field("preview_range", &self.preview_range)
            .finish()
    }
}

/// One file's matches, in the order they are in the file. Its `Debug`
/// shows its matches' places, not their text ([`LineMatch`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileResults {
    search: SearchId,
    path: PathBuf,
    source: Source,
    matches: Vec<LineMatch>,
}

impl FileResults {
    /// The search that found them.
    pub fn search(&self) -> SearchId {
        self.search
    }

    /// The file, relative to the folder's root.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What was searched: the file, or its open buffer.
    pub fn source(&self) -> Source {
        self.source
    }

    /// The matches, at least one.
    pub fn matches(&self) -> &[LineMatch] {
        &self.matches
    }

    /// The matches, taken.
    pub fn into_matches(self) -> Vec<LineMatch> {
        self.matches
    }
}

/// Why a search ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum End {
    /// It searched every file it reaches.
    #[default]
    Finished,
    /// The owner or the caller's function stopped it.
    Stopped,
    /// It found more matches than [`SearchLimits::max_matches`], and kept
    /// that many.
    MatchLimit,
}

/// What a search did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SearchSummary {
    /// The files searched, open buffers among them.
    pub files: usize,
    /// The files with a match.
    pub files_with_matches: usize,
    /// The matches kept.
    pub matches: usize,
    /// The files skipped for their size.
    pub large: usize,
    /// The files skipped as binary.
    pub binary: usize,
    /// Whether the walk cut its list of files short: a folder had more
    /// than [`MAX_ENTRIES`](crate::files::MAX_ENTRIES) entries, of which it
    /// took that many, as the explorer does, or a folder was deeper than
    /// [`MAX_WALK_DEPTH`](crate::files::MAX_WALK_DEPTH).
    pub truncated: bool,
    /// Why it ended.
    pub end: End,
}

/// What a [`SearchJob`] did, when it ends.
#[derive(Debug)]
pub struct SearchDone {
    search: SearchId,
    summary: SearchSummary,
    problems: Vec<WorkspaceError>,
}

impl SearchDone {
    /// The search.
    pub fn search(&self) -> SearchId {
        self.search
    }

    /// What it searched, skipped and found.
    pub fn summary(&self) -> SearchSummary {
        self.summary
    }

    /// What it could not read: ignore files that left no rules, folders,
    /// and files other than those that went away while it ran.
    pub fn problems(&self) -> &[WorkspaceError] {
        &self.problems
    }
}

/// The owner's side of project search: which search is current, and how
/// to stop it (the [module documentation](self#current-and-stale-results)).
#[derive(Debug, Default)]
pub struct ProjectSearch {
    next: u64,
    current: Option<SearchId>,
    stop: Option<Arc<AtomicBool>>,
}

impl ProjectSearch {
    /// No search yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The job of a new search of `folder` for `pattern`, with every open
    /// buffer of a file in the folder searched in its text at its current
    /// version, within [`SearchLimits::DEFAULT`]. It stops the search
    /// before, whose results are now stale.
    pub fn start(&mut self, folder: &Folder, pattern: Pattern, buffers: &Buffers) -> SearchJob {
        self.stop();
        let search = SearchId(self.next);
        self.next = self.next.saturating_add(1);
        let stop = Arc::new(AtomicBool::new(false));
        self.current = Some(search);
        self.stop = Some(Arc::clone(&stop));
        let open = buffers
            .iter()
            .filter_map(|buffer| {
                let path = folder.relative(buffer.path())?.to_path_buf();
                let text = BufferText {
                    id: buffer.id(),
                    version: buffer.version(),
                    text: buffer.text().clone(),
                };
                Some((path, text))
            })
            .collect();
        SearchJob {
            search,
            folder: folder.clone(),
            pattern,
            buffers: open,
            stop,
            limits: SearchLimits::DEFAULT,
        }
    }

    /// Stops the running search, if one is. What it already sent stays
    /// current.
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            // A flag only: no data is passed through it, so `Relaxed` is
            // enough; the job sees it at its next look.
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Stops the running search and makes every result stale, as when the
    /// user clears the query.
    pub fn clear(&mut self) {
        self.stop();
        self.current = None;
    }

    /// The current search: the latest started, unless cleared.
    pub fn current(&self) -> Option<SearchId> {
        self.current
    }

    /// Whether the current search is still running: started, and neither
    /// stopped nor [finished](ProjectSearch::finish).
    pub fn is_running(&self) -> bool {
        self.stop.is_some()
    }

    /// Whether to show `results`: they are from the current search, and,
    /// for a buffer's, the buffer is still at the version searched. A
    /// result of a file read from the disk stays current even if the file
    /// was opened and edited since.
    pub fn accepts(&self, results: &FileResults, buffers: &Buffers) -> bool {
        self.current == Some(results.search)
            && match results.source {
                Source::File => true,
                Source::Buffer { id, version } => buffers.is_current(id, version),
            }
    }

    /// Notes that a search ended, and returns whether it is the current
    /// one, whose summary to show.
    pub fn finish(&mut self, done: &SearchDone) -> bool {
        if self.current != Some(done.search) {
            return false;
        }
        self.stop = None;
        true
    }
}

/// An open buffer's text, as a search found it when it started.
struct BufferText {
    id: BufferId,
    version: Version,
    text: Rope,
}

/// A search of a folder, for a worker to run ([`ProjectSearch::start`]).
pub struct SearchJob {
    search: SearchId,
    folder: Folder,
    pattern: Pattern,
    /// By path relative to the root.
    buffers: BTreeMap<PathBuf, BufferText>,
    stop: Arc<AtomicBool>,
    limits: SearchLimits,
}

impl fmt::Debug for SearchJob {
    /// The buffers' count only, never their text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SearchJob")
            .field("search", &self.search)
            .field("folder", &self.folder)
            .field("pattern", &self.pattern)
            .field("buffers", &self.buffers.len())
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl SearchJob {
    /// The search it runs.
    pub fn search(&self) -> SearchId {
        self.search
    }

    /// The job, searching within `limits` instead.
    #[must_use]
    pub fn with_limits(mut self, limits: SearchLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Searches the folder (the [module documentation](self)), handing
    /// each file's matches to `found` as soon as the file is searched, and
    /// stopping when `found` returns `Break`, when the owner stops the
    /// search, or at the match limit. It blocks on the file system, so run
    /// it on a worker, never on the main thread.
    pub fn run(self, mut found: impl FnMut(FileResults) -> ControlFlow<()>) -> SearchDone {
        let mut summary = SearchSummary::default();
        let mut problems = Vec::new();
        if self.pattern.is_empty() {
            return SearchDone {
                search: self.search,
                summary,
                problems,
            };
        }
        let root = self.folder.root();
        let reach = Reach::DEFAULT;
        let walked = walk(
            &self.folder,
            &IgnoreLimits::DEFAULT,
            reach,
            &self.stop,
            |step| {
                let Step::File(path) = step else {
                    return ControlFlow::Continue(());
                };
                let left = self.limits.max_matches.saturating_sub(summary.matches);
                let (source, searched) = match self.buffers.get(path) {
                    Some(buffer) => {
                        let source = Source::Buffer {
                            id: buffer.id,
                            version: buffer.version,
                        };
                        (source, self.search_text(&buffer.text, left))
                    }
                    None => match read_text(&root.join(path), self.limits.max_file_bytes) {
                        Ok(Text::Rope(text)) => (Source::File, self.search_text(&text, left)),
                        Ok(Text::Large) => {
                            summary.large += 1;
                            return ControlFlow::Continue(());
                        }
                        Ok(Text::Binary) => {
                            summary.binary += 1;
                            return ControlFlow::Continue(());
                        }
                        Ok(Text::Gone) => return ControlFlow::Continue(()),
                        Err(error) => {
                            problems.push(error);
                            return ControlFlow::Continue(());
                        }
                    },
                };
                summary.files += 1;
                let Searched { matches, more } = searched;
                if !matches.is_empty() {
                    summary.files_with_matches += 1;
                    summary.matches += matches.len();
                    let results = FileResults {
                        search: self.search,
                        path: path.to_path_buf(),
                        source,
                        matches,
                    };
                    if found(results).is_break() {
                        summary.end = End::Stopped;
                        return ControlFlow::Break(());
                    }
                }
                match more {
                    More::No => ControlFlow::Continue(()),
                    More::PastLimit => {
                        summary.end = End::MatchLimit;
                        ControlFlow::Break(())
                    }
                    More::Stopped => {
                        summary.end = End::Stopped;
                        ControlFlow::Break(())
                    }
                }
            },
        );
        // The owner's stop, which the walk saw between two files.
        if walked.stopped && summary.end == End::Finished {
            summary.end = End::Stopped;
        }
        summary.truncated = walked.truncated;
        problems.extend(walked.problems);
        SearchDone {
            search: self.search,
            summary,
            problems,
        }
    }

    /// The matches in `text`, at most `left` of them. The regular
    /// expression reads the text a chunk at a time while the search is not
    /// stopped, and the stop is looked at after each match, those whole
    /// word skips included, and at the end, so a stop ends the search
    /// within a chunk, even inside one slow match.
    fn search_text(&self, text: &Rope, left: usize) -> Searched {
        let mut matches = Vec::new();
        let mut candidates = self.pattern.find_iter_watched(text, Some(&self.stop));
        while let Some((found, passes)) = candidates.next_candidate() {
            // A flag only: `Relaxed` is enough, the next look sees it.
            if self.stop.load(Ordering::Relaxed) {
                return Searched {
                    matches,
                    more: More::Stopped,
                };
            }
            if !passes {
                continue;
            }
            if matches.len() == left {
                return Searched {
                    matches,
                    more: More::PastLimit,
                };
            }
            if let Some(found) = line_match(text, found) {
                matches.push(found);
            }
        }
        // The text may have ended early, at a stop.
        let more = if self.stop.load(Ordering::Relaxed) {
            More::Stopped
        } else {
            More::No
        };
        Searched { matches, more }
    }
}

/// One text's matches, and whether the search should go on.
struct Searched {
    matches: Vec<LineMatch>,
    more: More,
}

/// Why a text's search left matches behind.
enum More {
    /// It did not: it took every match.
    No,
    /// One more match than the search had room for.
    PastLimit,
    /// The owner stopped the search.
    Stopped,
}

/// `found`, with its line and a preview of it.
fn line_match(text: &Rope, found: Range<usize>) -> Option<LineMatch> {
    let line = text.byte_to_line(found.start).ok()?;
    let span = text.line_span(line).ok()?;
    let (start, end) = (span.start, span.content_end.max(span.start));
    let (from, to) = if end - start <= MAX_PREVIEW_BYTES {
        (start, end)
    } else {
        let from = text.floor_char_boundary(found.start.saturating_sub(PREVIEW_BEFORE).max(start));
        let to = text.floor_char_boundary(from.saturating_add(MAX_PREVIEW_BYTES).min(end));
        (from, to)
    };
    let preview: String = text.chunks_in(from..to).ok()?.collect();
    let in_preview = |at: usize| at.saturating_sub(from).min(preview.len());
    Some(LineMatch {
        line,
        column: found.start.saturating_sub(start),
        preview_range: in_preview(found.start)..in_preview(found.end),
        preview,
        range: found,
    })
}

/// A file as a search reads it.
enum Text {
    /// Its text, decoded as a buffer decodes it.
    Rope(Rope),
    /// Larger than the limit: not read.
    Large,
    /// Binary: not searched.
    Binary,
    /// No longer a regular file there: it went away, or changed into
    /// something else, while the search ran.
    Gone,
}

/// Reads the file at `path`, not following a link, if it is at most
/// `max_bytes` and not binary.
fn read_text(path: &Path, max_bytes: u64) -> Result<Text, WorkspaceError> {
    // The size first, so a large file is never read.
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => return Ok(Text::Gone),
        Ok(metadata) if metadata.len() > max_bytes => return Ok(Text::Large),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Text::Gone),
        Err(source) => {
            return Err(WorkspaceError::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    }
    let bytes = match read::bounded(path, max_bytes, Links::Refuse) {
        Ok(Some(bytes)) => bytes,
        Ok(None) | Err(WorkspaceError::NotRegularFile { .. }) => return Ok(Text::Gone),
        // It grew past the limit after its size was read.
        Err(WorkspaceError::TooLarge { .. }) => return Ok(Text::Large),
        Err(error) => return Err(error),
    };
    if is_binary(&bytes) {
        return Ok(Text::Binary);
    }
    Ok(Text::Rope(encoding::decode(&bytes).into_text()))
}

/// Whether `bytes` are binary: a NUL byte in the first
/// [`BINARY_PROBE_BYTES`], unless they start with a UTF-16 byte-order
/// mark, whose text holds NUL bytes.
fn is_binary(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return false;
    }
    bytes.iter().take(BINARY_PROBE_BYTES).any(|&b| b == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rope(text: &str) -> Rope {
        let mut rope = Rope::new();
        rope.insert(0, text).unwrap();
        rope
    }

    fn found(query: &Query, text: &str) -> Vec<String> {
        let pattern = query.compile().unwrap();
        let rope = rope(text);
        pattern
            .find_iter(&rope)
            .map(|range| text[range].to_string())
            .collect()
    }

    fn query(text: &str, match_case: bool, whole_word: bool, regex: bool) -> Query {
        Query {
            text: text.to_string(),
            match_case,
            whole_word,
            regex,
        }
    }

    #[test]
    fn a_new_query_is_literal_and_ignores_case() {
        let q = Query::new("A.b");
        assert_eq!(q, query("A.b", false, false, false));
        assert_eq!(found(&q, "a.B axb A.b"), ["a.B", "A.b"]);
    }

    #[test]
    fn every_character_with_a_meaning_is_escaped() {
        let all = "\\.+*?()|[]{}^$#&-~";
        assert_eq!(found(&Query::new(all), &format!("x{all}y")), [all]);
        assert_eq!(escape("a.b"), r"a\.b");
        assert_eq!(escape("é ü"), "é ü");
    }

    #[test]
    fn match_case_keeps_the_case_typed() {
        let q = query("Rope", true, false, false);
        assert_eq!(found(&q, "rope Rope ROPE"), ["Rope"]);
    }

    #[test]
    fn regex_reads_the_text_as_a_regular_expression() {
        let q = query(r"fn \w+\(", false, false, true);
        assert_eq!(found(&q, "fn main() FN Go("), ["fn main(", "FN Go("]);
        let q = query(r"fn \w+\(", true, false, true);
        assert_eq!(found(&q, "fn main() FN Go("), ["fn main("]);
    }

    #[test]
    fn caret_and_dollar_match_at_each_line() {
        let q = query("^a|b$", true, false, true);
        assert_eq!(found(&q, "ab\nab\r\nab\rx"), ["a", "b", "a", "b", "a", "b"]);
    }

    #[test]
    fn whole_word_skips_matches_inside_words() {
        let q = query("cat", false, true, false);
        assert_eq!(
            found(&q, "a cat, concat, cats, cat() _cat cat"),
            ["cat", "cat", "cat"]
        );
    }

    #[test]
    fn whole_word_allows_an_edge_beside_a_character_that_is_not_a_word_one() {
        // `foo(` ends in `(`, so the word after it does not matter.
        let q = query("foo(", false, true, false);
        assert_eq!(found(&q, "foo(x) xfoo(x)"), ["foo("]);
        let q = query("(x", false, true, false);
        assert_eq!(found(&q, "f(x) f(xy"), ["(x"]);
    }

    #[test]
    fn whole_word_reads_letters_beyond_ascii_as_word_characters() {
        let q = query("été", false, true, false);
        assert_eq!(found(&q, "été étéx xété à été"), ["été", "été"]);
        // A combining mark continues a word.
        let q = query("e", false, true, false);
        assert_eq!(found(&q, "e\u{301} e"), ["e"]);
    }

    #[test]
    fn whole_word_skips_a_failed_match_without_overlapping_it() {
        // As Visual Studio Code: `aa` in `aaa` fails, and the search goes on
        // after it, so the `aa` starting inside it is not tried.
        let q = query("a+", true, true, true);
        assert_eq!(found(&q, "baa aa"), ["aa"]);
    }

    #[test]
    fn whole_word_judges_an_empty_match_at_its_one_edge() {
        let q = query(r"\b", true, true, true);
        let rope = rope("ab cd");
        let pattern = q.compile().unwrap();
        let ranges: Vec<_> = pattern.find_iter(&rope).collect();
        // Every `\b` is between a word character and another kind.
        assert_eq!(ranges, [0..0, 2..2, 3..3, 5..5]);
        let q = query(r"\B", true, true, true);
        let pattern = q.compile().unwrap();
        // Inside `ab` and `cd` both sides are word characters.
        assert_eq!(
            pattern.find_iter(&rope).collect::<Vec<_>>(),
            Vec::<Range<usize>>::new()
        );
    }

    #[test]
    fn whole_word_and_match_case_combine() {
        let q = query("Cat", true, true, false);
        assert_eq!(found(&q, "Cat cat Cats Cat"), ["Cat", "Cat"]);
        let q = query("c.t", true, true, true);
        assert_eq!(found(&q, "cat cot Cat acat"), ["cat", "cot"]);
    }

    #[test]
    fn an_empty_query_matches_nothing() {
        assert!(found(&Query::new(""), "abc").is_empty());
        assert!(found(&query("", true, true, true), "abc").is_empty());
    }

    #[test]
    fn a_refused_regex_is_a_query_error() {
        for bad in ["(", r"\1", "(?=a)", "a{2,1}"] {
            let error = query(bad, false, false, true).compile().unwrap_err();
            assert!(
                matches!(error, WorkspaceError::Query { .. }),
                "{bad}: {error}"
            );
            assert!(
                error
                    .to_string()
                    .starts_with("the search pattern is not valid: ")
            );
            assert!(std::error::Error::source(&error).is_some());
        }
        // The same text, literal, is fine.
        assert!(Query::new("(").compile().is_ok());
    }

    #[test]
    fn a_literal_past_the_pattern_limit_is_refused() {
        let long = "a".repeat(Limits::DEFAULT.max_pattern_bytes + 1);
        assert!(matches!(
            Query::new(long).compile(),
            Err(WorkspaceError::Query { .. })
        ));
    }

    #[test]
    fn a_line_match_gives_the_line_column_and_preview() {
        let text = rope("one\r\ntwo three\rfour");
        let m = line_match(&text, 9..14).unwrap();
        assert_eq!(m.line, 1);
        assert_eq!(m.column, 4);
        assert_eq!(m.preview, "two three");
        assert_eq!(&m.preview[m.preview_range.clone()], "three");
        let m = line_match(&text, 15..19).unwrap();
        assert_eq!((m.line, m.column, m.preview.as_str()), (2, 0, "four"));
    }

    #[test]
    fn a_match_past_its_line_is_cut_at_the_preview_end() {
        let text = rope("ab\ncd");
        let m = line_match(&text, 1..4).unwrap();
        assert_eq!(m.preview, "ab");
        assert_eq!(m.preview_range, 1..2);
        // A match of the line break itself.
        let m = line_match(&text, 2..3).unwrap();
        assert_eq!((m.line, m.column, m.preview_range.clone()), (0, 2, 2..2));
    }

    #[test]
    fn a_long_line_is_cut_around_the_match_on_character_boundaries() {
        let line = format!("{}needle{}", "é".repeat(200), "x".repeat(400));
        let text = rope(&line);
        let start = line.find("needle").unwrap();
        let m = line_match(&text, start..start + 6).unwrap();
        assert!(m.preview.len() <= MAX_PREVIEW_BYTES, "{}", m.preview.len());
        assert_eq!(&m.preview[m.preview_range.clone()], "needle");
        // 64 bytes before the match, which here are 32 `é`s.
        assert_eq!(m.preview_range.start, PREVIEW_BEFORE);
        assert_eq!(m.column, start);
        // A cut that would fall inside a character moves back to its start.
        let line = format!("x{}needle", "é".repeat(200));
        let text = rope(&line);
        let start = line.find("needle").unwrap();
        let m = line_match(&text, start..start + 6).unwrap();
        assert_eq!(&m.preview[m.preview_range.clone()], "needle");
        assert!(m.preview.starts_with('é'));
    }

    #[test]
    fn binary_means_a_nul_in_the_first_8_kib_without_a_utf16_mark() {
        assert!(is_binary(b"a\0b"));
        assert!(!is_binary(b"abc"));
        assert!(!is_binary(&[0xFF, 0xFE, b'a', 0]));
        assert!(!is_binary(&[0xFE, 0xFF, 0, b'a']));
        let mut late = vec![b'a'; BINARY_PROBE_BYTES];
        late.push(0);
        assert!(!is_binary(&late));
        late[BINARY_PROBE_BYTES - 1] = 0;
        assert!(is_binary(&late));
    }

    #[test]
    fn the_owner_tells_current_results_from_stale_ones() {
        let folder = Folder::open(std::env::temp_dir()).unwrap();
        let buffers = Buffers::new();
        let mut search = ProjectSearch::new();
        assert_eq!(search.current(), None);
        let first = search.start(&folder, Query::new("a").compile().unwrap(), &buffers);
        assert!(search.is_running());
        let second = search.start(&folder, Query::new("b").compile().unwrap(), &buffers);
        assert!(
            first.stop.load(Ordering::Relaxed),
            "a new search stops the one before"
        );
        assert!(!second.stop.load(Ordering::Relaxed));
        let results = |search| FileResults {
            search,
            path: PathBuf::from("a.rs"),
            source: Source::File,
            matches: Vec::new(),
        };
        assert!(!search.accepts(&results(first.search()), &buffers));
        assert!(search.accepts(&results(second.search()), &buffers));
        let done = |search| SearchDone {
            search,
            summary: SearchSummary::default(),
            problems: Vec::new(),
        };
        assert!(!search.finish(&done(first.search())));
        assert!(search.is_running());
        assert!(search.finish(&done(second.search())));
        assert!(!search.is_running());
        // Results of a search that finished stay current until cleared.
        assert!(search.accepts(&results(second.search()), &buffers));
        search.clear();
        assert!(!search.accepts(&results(second.search()), &buffers));
        assert_eq!(search.current(), None);
    }

    #[test]
    fn a_stop_is_seen_among_matches_whole_word_skips() {
        // Every `a` is inside a word, so whole word skips them all; the
        // stop is still seen, after the first.
        let folder = Folder::open(std::env::temp_dir()).unwrap();
        let mut search = ProjectSearch::new();
        let mut query = Query::new("a");
        query.whole_word = true;
        let job = search.start(&folder, query.compile().unwrap(), &Buffers::new());
        let text = rope(&"ab ".repeat(1_000));
        let searched = job.search_text(&text, MAX_MATCHES);
        assert!(matches!(searched.more, More::No));
        search.stop();
        let searched = job.search_text(&text, MAX_MATCHES);
        assert!(matches!(searched.more, More::Stopped));
        assert!(searched.matches.is_empty());
    }

    #[test]
    fn a_stop_ends_the_text_the_regex_reads_and_the_search_says_so() {
        // Far more than one chunk.
        let text = rope(&"line of text\n".repeat(100_000));
        let chunks = text.chunks().count();
        assert!(chunks > 10, "{chunks} chunks");
        let stop = AtomicBool::new(false);
        let mut watched = Watched {
            chunks: text.chunks(),
            stop: Some(&stop),
        };
        assert!(watched.next().is_some());
        stop.store(true, Ordering::Relaxed);
        assert_eq!(watched.next(), None);
        let unwatched = Watched {
            chunks: text.chunks(),
            stop: None,
        };
        assert_eq!(unwatched.count(), chunks);
        // A search stopped before it reads finds nothing and says it
        // stopped, though no match came back for it to look at the stop.
        let folder = Folder::open(std::env::temp_dir()).unwrap();
        let mut search = ProjectSearch::new();
        let job = search.start(&folder, Query::new("z").compile().unwrap(), &Buffers::new());
        assert!(matches!(job.search_text(&text, MAX_MATCHES).more, More::No));
        search.stop();
        let searched = job.search_text(&text, MAX_MATCHES);
        assert!(matches!(searched.more, More::Stopped));
        assert!(searched.matches.is_empty());
    }

    #[test]
    fn a_line_match_debug_shows_places_not_text() {
        let text = rope("let key = \"hunter2\";\n");
        let found = Query::new("hunter2")
            .compile()
            .unwrap()
            .find_iter(&text)
            .next()
            .unwrap();
        let line = line_match(&text, found).unwrap();
        assert_eq!(line.preview, "let key = \"hunter2\";");
        let shown = format!(
            "{:?}",
            FileResults {
                search: SearchId(0),
                path: PathBuf::from("a.rs"),
                source: Source::File,
                matches: vec![line],
            }
        );
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(!shown.contains("let key"), "{shown}");
        assert!(shown.contains("preview_bytes: 20"), "{shown}");
    }

    #[test]
    fn stop_keeps_results_already_sent() {
        let folder = Folder::open(std::env::temp_dir()).unwrap();
        let buffers = Buffers::new();
        let mut search = ProjectSearch::new();
        let job = search.start(&folder, Query::new("a").compile().unwrap(), &buffers);
        search.stop();
        assert!(job.stop.load(Ordering::Relaxed));
        assert!(!search.is_running());
        assert_eq!(search.current(), Some(job.search()));
    }
}
