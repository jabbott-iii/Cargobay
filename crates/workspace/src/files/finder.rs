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

//! The file finder's index of a folder's files, and its fuzzy ranking
//! (M4.15, ADR-0085): the [module documentation](super#the-file-finder).

use std::ops::{ControlFlow, Range};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::{Reach, Step, walk};
use crate::WorkspaceError;
use crate::folder::{Folder, IgnoreLimits};

/// The most files a [`FileIndex`] keeps: 100,000 (ADR-0085).
pub const MAX_INDEXED: usize = 100_000;

/// The most bytes of paths a [`FileIndex`] keeps: 16 MiB, 168 bytes a
/// file at 100,000 files, where Cargobay's own paths average 45. It bounds
/// the index's memory, and the work of one ranking.
pub const MAX_INDEXED_BYTES: usize = 16 * 1024 * 1024;

/// How many paths a ranking scores between looks at whether a newer query
/// made it stale.
const STALE_EVERY: usize = 256;

/// The most paths one ranking gives: the best 1,000.
const MAX_RANKED: usize = 1_000;

/// The longest query ranked, in characters other than white space: a
/// longer one matches nothing.
const MAX_QUERY_CHARS: usize = 128;

/// The longest path ranked, in characters: a longer one matches only an
/// empty query.
const MAX_PATH_CHARS: usize = 1_024;

/// What each character matched scores.
const MATCH: u32 = 16;
/// What a character matched right after the one before scores more.
const RUN: u32 = 24;
/// What a character at the start of a word scores more: after `_`, `-`,
/// `.` or a space, or a capital after a small letter.
const WORD_START: u32 = 24;
/// What a character at the start of a name scores more: the path's first,
/// or one after a separator.
const NAME_START: u32 = 32;
/// What a character in the file's own name, the path's last, scores more.
const IN_FILE_NAME: u32 = 16;

/// The files of a folder that its ignore rules include, as an
/// [`IndexJob`] found them (the [module
/// documentation](super#the-file-finder)).
#[derive(Clone, Debug, Default)]
pub struct FileIndex {
    paths: Vec<PathBuf>,
    truncated: bool,
    problems: Vec<Arc<WorkspaceError>>,
}

impl FileIndex {
    /// An index of `paths`, relative to a root, as given: not cut short,
    /// with no problems. An [`IndexJob`] makes the index of a folder.
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self {
            paths,
            truncated: false,
            problems: Vec::new(),
        }
    }

    /// The files, relative to the root, in the explorer's order: depth
    /// first, folders before files, each folder's names sorted.
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// How many files it holds.
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    /// Whether it holds no file.
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// Whether the list is cut short: the folder had more files than
    /// [`MAX_INDEXED`], or more bytes of paths than [`MAX_INDEXED_BYTES`],
    /// or a folder more entries than [`MAX_ENTRIES`](super::MAX_ENTRIES),
    /// or one was deeper than [`MAX_WALK_DEPTH`](super::MAX_WALK_DEPTH).
    pub fn is_truncated(&self) -> bool {
        self.truncated
    }

    /// The ignore files that could not be used, and the folders that could
    /// not be read, while the index was read.
    pub fn problems(&self) -> impl Iterator<Item = &WorkspaceError> {
        self.problems.iter().map(Arc::as_ref)
    }

    /// The paths that match `query`, best first, at most 1,000 of them,
    /// and how many matched in all.
    ///
    /// A path matches when it holds every character of the query that is
    /// not white space, in order, compared without case: a *subsequence*
    /// match, so `edws` finds `crates/editor/src/workbench.rs`. A `/` or
    /// `\` in the query matches either separator. Of the ways a path can
    /// match, the one that scores highest counts:
    ///
    /// - each character matched scores 16;
    /// - one at the start of a name (the path's first character, or one
    ///   after a separator) 32 more, or at the start of a word in a name
    ///   (after `_`, `-`, `.` or a space, or a capital after a small
    ///   letter) 24 more;
    /// - one right after the character matched before it 24 more;
    /// - one in the file's own name, the path's last, 16 more.
    ///
    /// Paths that score the same are listed shorter first, then in the
    /// index's order. An empty query matches every path, in the index's
    /// order, with a score of 0. A query of more than 128 characters, and a
    /// path of more than 1,024, match nothing but an empty query.
    ///
    /// The matched ranges are byte ranges of the path as
    /// [`Path::to_string_lossy`](std::path::Path::to_string_lossy) gives it, each run of characters matched
    /// one after another as one range.
    ///
    /// It takes time about the paths' length in all, and for each path that
    /// holds the query its length times the query's, at most 1,024 times
    /// 128, so call it on a worker for a large index ([`Finder::rank`]),
    /// which stops a ranking once a newer query makes it stale.
    pub fn rank(&self, query: &str) -> Ranking {
        self.rank_while(query, || true)
    }

    /// [`FileIndex::rank`], giving up with an empty ranking once `current`
    /// says it is no longer wanted; it asks every 256 paths.
    fn rank_while(&self, query: &str, current: impl Fn() -> bool) -> Ranking {
        let query: Vec<char> = query
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(fold)
            .collect();
        if query.is_empty() {
            let matches = self
                .paths
                .iter()
                .take(MAX_RANKED)
                .map(|path| Ranked {
                    path: path.clone(),
                    score: 0,
                    matched: Vec::new(),
                })
                .collect();
            return Ranking {
                matches,
                total: self.paths.len(),
            };
        }
        if query.len() > MAX_QUERY_CHARS {
            return Ranking::default();
        }
        let mut matcher = Matcher::default();
        // Scores first, for every path; ranges only for the best.
        let mut scored: Vec<(u32, usize, usize)> = Vec::new();
        for (index, path) in self.paths.iter().enumerate() {
            if index % STALE_EVERY == STALE_EVERY - 1 && !current() {
                return Ranking::default();
            }
            let text = path.to_string_lossy();
            if let Some((score, _)) = matcher.best(&query, &text, false) {
                scored.push((score, text.len(), index));
            }
        }
        let total = scored.len();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let matches = scored
            .iter()
            .take(MAX_RANKED)
            .filter_map(|&(score, _, index)| {
                let path = self.paths.get(index)?;
                let (_, matched) = matcher.best(&query, &path.to_string_lossy(), true)?;
                Some(Ranked {
                    path: path.clone(),
                    score,
                    matched,
                })
            })
            .collect();
        Ranking { matches, total }
    }
}

/// What [`FileIndex::rank`] found for a query.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ranking {
    /// The best paths, best first, at most 1,000.
    pub matches: Vec<Ranked>,
    /// How many paths matched in all.
    pub total: usize,
}

/// A path that matches a query, with what it matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranked {
    /// The file, relative to the root.
    pub path: PathBuf,
    /// What its match scored: 0 for an empty query.
    pub score: u32,
    /// The byte ranges of the path, as
    /// [`Path::to_string_lossy`](std::path::Path::to_string_lossy) gives
    /// it, that the query matched, in order.
    pub matched: Vec<Range<usize>>,
}

/// The finder's state, which the owner keeps: the index it ranks, and
/// which read and which query it waits for (the [module
/// documentation](super#the-file-finder)).
#[derive(Debug)]
pub struct Finder {
    next_request: u64,
    reading: Option<u64>,
    /// The running read's stop.
    stop: Option<Arc<AtomicBool>>,
    index: Option<Arc<FileIndex>>,
    /// The latest query's request, shared with its jobs; `u64::MAX` before
    /// the first.
    latest: Arc<AtomicU64>,
}

impl Default for Finder {
    fn default() -> Self {
        Self {
            next_request: 0,
            reading: None,
            stop: None,
            index: None,
            latest: Arc::new(AtomicU64::new(u64::MAX)),
        }
    }
}

impl Finder {
    /// A finder with no index yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The job that reads `folder`'s files into a new index. A read still
    /// running is stopped and becomes stale; the index read before stays
    /// until this one finishes.
    pub fn read(&mut self, folder: &Folder) -> IndexJob {
        self.stop_read();
        let request = self.request();
        let stop = Arc::new(AtomicBool::new(false));
        self.reading = Some(request);
        self.stop = Some(Arc::clone(&stop));
        IndexJob {
            folder: folder.clone(),
            request,
            limits: IgnoreLimits::DEFAULT,
            reach: Reach::DEFAULT,
            max_files: MAX_INDEXED,
            max_bytes: MAX_INDEXED_BYTES,
            stop,
        }
    }

    /// Stops the running read, as when the finder closes, so it ends at
    /// its next look; its result is stale.
    pub fn stop_read(&mut self) {
        if let Some(stop) = self.stop.take() {
            // A flag only: `Relaxed` is enough, the job sees it at its
            // next look.
            stop.store(true, Ordering::Relaxed);
        }
        self.reading = None;
    }

    /// Keeps the index a read found, and returns whether it was used:
    /// `false` for a stale read, which a later one replaced or the owner
    /// stopped.
    pub fn finish_read(&mut self, done: IndexDone) -> bool {
        if self.reading != Some(done.request) {
            return false;
        }
        self.reading = None;
        self.stop = None;
        self.index = Some(Arc::new(done.index));
        true
    }

    /// The index, once a read has finished.
    pub fn index(&self) -> Option<&FileIndex> {
        self.index.as_deref()
    }

    /// Whether a read is running.
    pub fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    /// The job that ranks the index for `query`, which makes every earlier
    /// query's result stale, and stops a ranking still running for one;
    /// `None` while there is no index, when the owner asks again after
    /// [`Finder::finish_read`].
    pub fn rank(&mut self, query: &str) -> Option<RankJob> {
        let index = Arc::clone(self.index.as_ref()?);
        let request = self.request();
        // A number only: no data is passed through it, so `Relaxed` is
        // enough; a running job sees it at its next look.
        self.latest.store(request, Ordering::Relaxed);
        Some(RankJob {
            index,
            query: query.to_owned(),
            request,
            latest: Arc::clone(&self.latest),
        })
    }

    /// The ranking a job found, if it is for the latest query; `None` for a
    /// stale one, which the owner drops.
    pub fn finish_rank(&mut self, done: RankDone) -> Option<Ranking> {
        (self.latest.load(Ordering::Relaxed) == done.request).then_some(done.ranking)
    }

    /// A number no read or query had before.
    fn request(&mut self) -> u64 {
        let request = self.next_request;
        self.next_request = self.next_request.saturating_add(1);
        request
    }
}

/// A read of a folder's files into a [`FileIndex`], for a worker to run
/// ([`Finder::read`]).
#[derive(Clone, Debug)]
pub struct IndexJob {
    folder: Folder,
    request: u64,
    limits: IgnoreLimits,
    reach: Reach,
    /// The most files kept.
    max_files: usize,
    /// The most bytes of paths kept.
    max_bytes: usize,
    stop: Arc<AtomicBool>,
}

impl IndexJob {
    /// Walks the folder's files, until the owner stops it
    /// ([`Finder::stop_read`], or a new [`Finder::read`]). It blocks on the
    /// file system, so run it on a worker, never on the main thread.
    pub fn run(self) -> IndexDone {
        let mut paths = Vec::new();
        let mut bytes = 0_usize;
        let mut cut = false;
        let walked = walk(
            &self.folder,
            &self.limits,
            self.reach,
            &self.stop,
            |step| match step {
                Step::Folder(_) => ControlFlow::Continue(()),
                Step::File(path) => {
                    let more = bytes.saturating_add(path.as_os_str().len());
                    if paths.len() == self.max_files || more > self.max_bytes {
                        cut = true;
                        return ControlFlow::Break(());
                    }
                    bytes = more;
                    paths.push(path.to_path_buf());
                    ControlFlow::Continue(())
                }
            },
        );
        IndexDone {
            request: self.request,
            index: FileIndex {
                paths,
                truncated: cut || walked.truncated,
                problems: walked.problems.into_iter().map(Arc::new).collect(),
            },
        }
    }
}

/// What an [`IndexJob`] found, for [`Finder::finish_read`].
#[derive(Debug)]
pub struct IndexDone {
    request: u64,
    index: FileIndex,
}

impl IndexDone {
    /// The index read.
    pub fn index(&self) -> &FileIndex {
        &self.index
    }
}

/// A ranking of the shared index for one query, for a worker to run
/// ([`Finder::rank`]).
#[derive(Clone, Debug)]
pub struct RankJob {
    index: Arc<FileIndex>,
    query: String,
    request: u64,
    latest: Arc<AtomicU64>,
}

impl RankJob {
    /// The query.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Ranks the index ([`FileIndex::rank`]), giving up early once a newer
    /// query makes it stale. It takes time with the index's size, so run
    /// it on a worker.
    pub fn run(self) -> RankDone {
        let current = || self.latest.load(Ordering::Relaxed) == self.request;
        RankDone {
            request: self.request,
            ranking: self.index.rank_while(&self.query, current),
        }
    }
}

/// What a [`RankJob`] found, for [`Finder::finish_rank`].
#[derive(Debug)]
pub struct RankDone {
    request: u64,
    ranking: Ranking,
}

impl RankDone {
    /// The ranking found.
    pub fn ranking(&self) -> &Ranking {
        &self.ranking
    }
}

/// The tables one ranking reuses for every path.
#[derive(Debug, Default)]
struct Matcher {
    chars: Vec<(usize, char)>,
    bonus: Vec<u32>,
    /// `score[i * n + j]`: the best score of matching `query[..=i]` with
    /// `query[i]` at `chars[j]`, 0 for none (a match scores at least
    /// [`MATCH`]).
    score: Vec<u32>,
    /// `from[i * n + j]`: where `query[i - 1]` went for that score.
    from: Vec<u32>,
}

impl Matcher {
    /// The best way `query` (folded, not empty) matches `path` as a
    /// subsequence: its score, and the byte ranges matched when `ranges`;
    /// `None` if it does not match.
    fn best(
        &mut self,
        query: &[char],
        path: &str,
        ranges: bool,
    ) -> Option<(u32, Vec<Range<usize>>)> {
        // A character takes at most four bytes, so a path longer than this
        // holds too many characters, and is never scanned.
        if path.len() > 4 * MAX_PATH_CHARS || !holds(query, path) {
            return None;
        }
        self.chars.clear();
        self.chars
            .extend(path.char_indices().map(|(at, c)| (at, fold(c))));
        let (m, n) = (query.len(), self.chars.len());
        if n > MAX_PATH_CHARS || m > n {
            return None;
        }
        self.bonuses(path);
        self.score.clear();
        self.score.resize(m * n, 0);
        self.from.clear();
        self.from.resize(m * n, 0);
        for (i, &wanted) in query.iter().enumerate() {
            // The best of row `i - 1` at any column before the one before
            // `j`, and where: a match there is not a run.
            let mut before: Option<(u32, usize)> = None;
            for j in 0..n {
                if i > 0 && j >= 2 {
                    let s = self.score[(i - 1) * n + j - 2];
                    if s > 0 && before.is_none_or(|(b, _)| s > b) {
                        before = Some((s, j - 2));
                    }
                }
                if !same(wanted, self.chars[j].1) {
                    continue;
                }
                let own = MATCH + self.bonus[j];
                if i == 0 {
                    self.score[j] = own;
                    continue;
                }
                let run = j.checked_sub(1).and_then(|k| {
                    let s = self.score[(i - 1) * n + k];
                    (s > 0).then_some((s + RUN, k))
                });
                let candidate = match (run, before) {
                    (Some(r), Some(b)) => Some(if r.0 >= b.0 { r } else { b }),
                    (r, b) => r.or(b),
                };
                if let Some((s, k)) = candidate {
                    self.score[i * n + j] = s + own;
                    // `k` is below `n`, at most 1,024.
                    self.from[i * n + j] = u32::try_from(k).unwrap_or(u32::MAX);
                }
            }
        }
        // The best end; the first of equal ends, so matches lean left.
        let last = &self.score[(m - 1) * n..m * n];
        let (mut j, best) = last.iter().enumerate().filter(|&(_, &s)| s > 0).fold(
            None,
            |acc: Option<(usize, u32)>, (j, &s)| match acc {
                Some((_, b)) if b >= s => acc,
                _ => Some((j, s)),
            },
        )?;
        if !ranges {
            return Some((best, Vec::new()));
        }
        let mut at = vec![0usize; m];
        for i in (0..m).rev() {
            at[i] = j;
            j = usize::try_from(self.from[i * n + j]).unwrap_or(0);
        }
        let mut matched: Vec<Range<usize>> = Vec::new();
        for &j in &at {
            let start = self.chars[j].0;
            let end = path[start..]
                .chars()
                .next()
                .map_or(start, |c| start + c.len_utf8());
            match matched.last_mut() {
                Some(last) if last.end == start => last.end = end,
                _ => matched.push(start..end),
            }
        }
        Some((best, matched))
    }

    /// What each character of `path` scores beyond [`MATCH`].
    fn bonuses(&mut self, path: &str) {
        let name_at = path.rfind(is_separator).map_or(0, |at| at + 1);
        self.bonus.clear();
        let mut previous: Option<char> = None;
        for (at, c) in path.char_indices() {
            let start = match previous {
                None => NAME_START,
                Some(p) if is_separator(p) => NAME_START,
                Some('_' | '-' | '.' | ' ') => WORD_START,
                Some(p) if p.is_lowercase() && c.is_uppercase() => WORD_START,
                Some(_) => 0,
            };
            let name = if at >= name_at { IN_FILE_NAME } else { 0 };
            self.bonus.push(start + name);
            previous = Some(c);
        }
    }
}

/// Whether `path` holds `query` (folded) as a subsequence: the quick check
/// before the scoring.
fn holds(query: &[char], path: &str) -> bool {
    let mut wanted = query.iter();
    let mut next = wanted.next();
    for c in path.chars() {
        match next {
            Some(&w) if same(w, fold(c)) => next = wanted.next(),
            Some(_) => {}
            None => break,
        }
    }
    next.is_none()
}

/// Whether a query's character, folded, matches a path's, folded: equal,
/// or both separators.
fn same(wanted: char, c: char) -> bool {
    wanted == c || (is_separator(wanted) && is_separator(c))
}

/// Whether `c` separates a path's names, on any system.
fn is_separator(c: char) -> bool {
    c == '/' || c == '\\'
}

/// `c` without case: its lowercase form when that is one character.
fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// `path` as the finder matches it.
    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    fn index_of(paths: &[&str]) -> FileIndex {
        FileIndex {
            paths: paths.iter().map(PathBuf::from).collect(),
            truncated: false,
            problems: Vec::new(),
        }
    }

    fn ranked(index: &FileIndex, query: &str) -> Vec<String> {
        index
            .rank(query)
            .matches
            .iter()
            .map(|ranked| text(&ranked.path))
            .collect()
    }

    #[test]
    fn a_path_matches_when_it_holds_the_query_in_order_without_case() {
        let index = index_of(&[
            "crates/editor/src/workbench.rs",
            "README.md",
            "docs/roadmap.md",
        ]);
        assert_eq!(ranked(&index, "EDWS"), ["crates/editor/src/workbench.rs"]);
        assert_eq!(ranked(&index, "readme"), ["README.md"]);
        assert!(ranked(&index, "swde").is_empty());
        assert_eq!(index.rank("edws").total, 1);
    }

    #[test]
    fn white_space_in_the_query_is_left_out() {
        let index = index_of(&["crates/text/src/rope.rs"]);
        assert_eq!(ranked(&index, " text  rope "), ["crates/text/src/rope.rs"]);
    }

    #[test]
    fn either_separator_in_the_query_matches_either_in_the_path() {
        let index = index_of(&["a/b.rs", "a\\c.rs"]);
        assert_eq!(ranked(&index, "a\\b"), ["a/b.rs"]);
        assert_eq!(ranked(&index, "a/c"), ["a\\c.rs"]);
    }

    #[test]
    fn a_match_in_the_file_name_beats_one_in_a_folder() {
        let index = index_of(&["rope/notes.txt", "notes/rope.rs"]);
        assert_eq!(ranked(&index, "rope"), ["notes/rope.rs", "rope/notes.txt"]);
    }

    #[test]
    fn word_starts_and_runs_beat_scattered_characters() {
        // `fb` at the starts of two words, against `f` and `b` inside them.
        let index = index_of(&["offbeat.rs", "foo_bar.rs", "fooBar.rs"]);
        let ranking = index.rank("fb");
        let order: Vec<String> = ranking.matches.iter().map(|r| text(&r.path)).collect();
        assert_eq!(order, ["fooBar.rs", "foo_bar.rs", "offbeat.rs"]);
        // A run of the whole query in one word beats it scattered.
        let index = index_of(&["s/t/a/t/e.rs", "state.rs"]);
        assert_eq!(ranked(&index, "state"), ["state.rs", "s/t/a/t/e.rs"]);
    }

    #[test]
    fn scores_follow_the_documented_weights() {
        let index = index_of(&["ab", "a/b", "xab"]);
        let ranking = index.rank("ab");
        let score = |path: &str| {
            ranking
                .matches
                .iter()
                .find(|r| text(&r.path) == path)
                .map(|r| r.score)
        };
        // `a` starts the path and the name; `b` follows it in a run.
        let name = MATCH + NAME_START + IN_FILE_NAME;
        let run = MATCH + RUN + IN_FILE_NAME;
        assert_eq!(score("ab"), Some(name + run));
        // `a` starts the path but is in a folder; `b` starts the name.
        assert_eq!(score("a/b"), Some(MATCH + NAME_START + name));
        // `a` is inside the name, `b` follows it.
        assert_eq!(score("xab"), Some(MATCH + IN_FILE_NAME + run));
    }

    #[test]
    fn equal_scores_list_shorter_paths_first_then_the_index_order() {
        let index = index_of(&["b/longer/x.rs", "c/x.rs", "a/x.rs"]);
        assert_eq!(ranked(&index, "x"), ["c/x.rs", "a/x.rs", "b/longer/x.rs"]);
    }

    #[test]
    fn matched_ranges_are_byte_ranges_of_runs() {
        let index = index_of(&["src/été/main.rs"]);
        let ranking = index.rank("étém");
        let ranked = &ranking.matches[0];
        let path = text(&ranked.path);
        let parts: Vec<&str> = ranked.matched.iter().map(|r| &path[r.clone()]).collect();
        assert_eq!(parts, ["été", "m"]);
    }

    #[test]
    fn letters_match_without_case_beyond_ascii() {
        let index = index_of(&["ÉTÉ/x.rs"]);
        assert_eq!(ranked(&index, "été"), ["ÉTÉ/x.rs"]);
    }

    #[test]
    fn an_empty_query_lists_every_path_in_order() {
        let index = index_of(&["b.rs", "a.rs"]);
        let ranking = index.rank("  ");
        assert_eq!(ranking.total, 2);
        let order: Vec<String> = ranking.matches.iter().map(|r| text(&r.path)).collect();
        assert_eq!(order, ["b.rs", "a.rs"]);
        assert!(
            ranking
                .matches
                .iter()
                .all(|r| r.score == 0 && r.matched.is_empty())
        );
    }

    #[test]
    fn a_ranking_gives_at_most_a_thousand_paths_and_counts_them_all() {
        let paths: Vec<String> = (0..1_500).map(|i| format!("f{i:04}.rs")).collect();
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let index = index_of(&refs);
        let ranking = index.rank("f");
        assert_eq!(ranking.total, 1_500);
        assert_eq!(ranking.matches.len(), MAX_RANKED);
        let ranking = index.rank("");
        assert_eq!(ranking.total, 1_500);
        assert_eq!(ranking.matches.len(), MAX_RANKED);
    }

    #[test]
    fn a_query_or_path_past_its_limit_matches_nothing() {
        let long_query = "a".repeat(MAX_QUERY_CHARS + 1);
        let path = "a".repeat(MAX_QUERY_CHARS + 1);
        let index = index_of(&[&path]);
        assert!(index.rank(&long_query).matches.is_empty());
        assert_eq!(index.rank(&long_query[1..]).total, 1);

        let long_path = format!("{}b", "a".repeat(MAX_PATH_CHARS));
        let at_limit = format!("{}b", "a".repeat(MAX_PATH_CHARS - 1));
        let index = index_of(&[&long_path, &at_limit]);
        assert_eq!(ranked(&index, "b"), [at_limit.as_str()]);

        // Counted in characters, not bytes: 1,024 of three bytes match, and
        // 1,025 of four bytes, past four bytes a character, are never read.
        let wide_at_limit = format!("{}b", "€".repeat(MAX_PATH_CHARS - 1));
        let wide_long = format!("{}b", "😀".repeat(MAX_PATH_CHARS));
        let index = index_of(&[&wide_long, &wide_at_limit]);
        assert_eq!(ranked(&index, "b"), [wide_at_limit.as_str()]);
    }

    #[test]
    fn a_ranking_for_an_older_query_is_dropped() {
        let mut finder = Finder::new();
        assert!(finder.rank("a").is_none(), "no index yet");
        let read = finder.read(&folder());
        let done = IndexDone {
            request: read.request,
            index: index_of(&["a.rs", "b.rs"]),
        };
        assert!(finder.finish_read(done));
        let first = finder.rank("a").unwrap();
        let second = finder.rank("b").unwrap();
        let (first, second) = (first.run(), second.run());
        assert_eq!(finder.finish_rank(first), None);
        let ranking = finder.finish_rank(second).unwrap();
        assert_eq!(ranking.matches[0].path, PathBuf::from("b.rs"));
    }

    #[test]
    fn a_stale_read_is_dropped_and_the_index_before_stays() {
        let mut finder = Finder::new();
        let first = finder.read(&folder());
        let second = finder.read(&folder());
        assert!(finder.is_reading());
        let stale = IndexDone {
            request: first.request,
            index: index_of(&["old.rs"]),
        };
        assert!(!finder.finish_read(stale));
        assert!(finder.index().is_none());
        let fresh = IndexDone {
            request: second.request,
            index: index_of(&["new.rs"]),
        };
        assert!(finder.finish_read(fresh));
        assert!(!finder.is_reading());
        assert_eq!(finder.index().unwrap().paths(), [PathBuf::from("new.rs")]);
    }

    /// A scratch folder holding `a/1`, `b/2`, `e/f/g` and `c`.
    fn tree(name: &str) -> PathBuf {
        let root = std::env::temp_dir()
            .join("cargobay-workspace-finder-unit")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for path in ["a/1", "b/2", "e/f/g", "c"] {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        root
    }

    /// The relative `path`, written with `/`, as an index read here spells
    /// it: with `\` where Windows' path rules apply. Decided at run time,
    /// as `workspace` has no platform `cfg` (`AGENTS.md` rule 5).
    fn native(path: &str) -> String {
        path.replace('/', std::path::MAIN_SEPARATOR_STR)
    }

    #[test]
    fn a_read_keeps_its_most_files_bytes_entries_and_depth_and_says_when_it_cut_short() {
        let root = tree("limits");
        let read = |max_files: usize, max_bytes: usize, entries: usize, depth: usize| {
            let job = IndexJob {
                folder: Folder::open(&root).unwrap(),
                request: 0,
                limits: IgnoreLimits::DEFAULT,
                reach: Reach {
                    entries,
                    depth,
                    held: usize::MAX,
                },
                max_files,
                max_bytes,
                stop: Arc::new(AtomicBool::new(false)),
            };
            let index = job.run().index;
            let paths: Vec<String> = index
                .paths()
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect();
            (paths, index.is_truncated())
        };
        let all = usize::MAX;
        let every: Vec<String> = ["a/1", "b/2", "e/f/g", "c"].map(native).into();
        let first_three = every[..3].to_vec();
        // Exactly the most files, or bytes (3 + 3 + 5 + 1), is not cut
        // short; one more is, and the last in the explorer's order is left
        // out.
        assert_eq!(read(4, all, all, all), (every.clone(), false));
        assert_eq!(read(3, all, all, all), (first_three.clone(), true));
        assert_eq!(read(all, 12, all, all), (every.clone(), false));
        assert_eq!(read(all, 11, all, all), (first_three, true));
        // `e/f` is two folders deep.
        assert_eq!(read(all, all, all, 2), (every, false));
        let shallow: Vec<String> = ["a/1", "b/2", "c"].map(native).into();
        assert_eq!(read(all, all, all, 1), (shallow, true));
        // A folder with one entry more than the most: which entries it
        // keeps is the order the system lists them in.
        let (paths, truncated) = read(all, all, 4, all);
        assert_eq!((paths.len(), truncated), (4, false));
        let (paths, truncated) = read(all, all, 3, all);
        assert_eq!((paths.len(), truncated), (3, true));
        std::fs::remove_dir_all(&root).unwrap();
        // `Finder::read` keeps 100,000 files and 16 MiB of paths, and walks
        // as the explorer lists, 256 folders deep at most.
        let job = Finder::new().read(&folder());
        assert_eq!((job.max_files, job.max_bytes), (100_000, 16 * 1024 * 1024));
        let reach = Reach {
            entries: 10_000,
            depth: 256,
            held: 100_000,
        };
        assert_eq!(job.reach, reach);
    }

    #[test]
    fn a_read_holds_at_most_so_many_entries_in_the_folders_on_its_path() {
        let root = std::env::temp_dir()
            .join("cargobay-workspace-finder-unit")
            .join(format!("held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for path in ["a/1", "a/2", "b"] {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        let read = |held: usize| {
            let job = IndexJob {
                folder: Folder::open(&root).unwrap(),
                request: 0,
                limits: IgnoreLimits::DEFAULT,
                reach: Reach {
                    entries: usize::MAX,
                    depth: usize::MAX,
                    held,
                },
                max_files: usize::MAX,
                max_bytes: usize::MAX,
                stop: Arc::new(AtomicBool::new(false)),
            };
            let index = job.run().index;
            (index.len(), index.is_truncated())
        };
        // The root's two entries, then `a`'s two while `b` waits: three.
        assert_eq!(read(3), (3, false));
        // With two, `a` has room for one entry beside `b`.
        assert_eq!(read(2), (2, true));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_read_the_owner_stopped_ends_at_once_and_is_stale() {
        let root = tree("stop");
        let folder = Folder::open(&root).unwrap();
        let mut finder = Finder::new();
        let first = finder.read(&folder);
        // A new read stops the one before.
        let second = finder.read(&folder);
        assert!(first.stop.load(Ordering::Relaxed));
        assert!(!second.stop.load(Ordering::Relaxed));
        let done = first.run();
        assert!(done.index().is_empty());
        assert!(!finder.finish_read(done));
        // So does closing the finder.
        finder.stop_read();
        assert!(second.stop.load(Ordering::Relaxed));
        assert!(!finder.is_reading());
        let done = second.run();
        assert!(done.index().is_empty());
        assert!(!finder.finish_read(done));
        assert!(finder.index().is_none());
        // A read left to run keeps every file.
        let third = finder.read(&folder);
        assert!(finder.finish_read(third.run()));
        assert_eq!(finder.index().unwrap().len(), 4);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_ranking_stops_once_a_newer_query_makes_it_stale() {
        let paths: Vec<String> = (0..1_000).map(|i| format!("f{i}.rs")).collect();
        let index = FileIndex::new(paths.iter().map(PathBuf::from).collect());
        // It asks every 256 paths, after the 256th, 512th and 768th here.
        let asked = std::cell::Cell::new(0);
        let ranking = index.rank_while("rs", || {
            asked.set(asked.get() + 1);
            true
        });
        assert_eq!((ranking.total, asked.get()), (1_000, 3));
        // It gives up at the first `false`, with nothing.
        asked.set(0);
        let ranking = index.rank_while("rs", || {
            asked.set(asked.get() + 1);
            false
        });
        assert_eq!((ranking, asked.get()), (Ranking::default(), 1));
        let mut finder = Finder::new();
        finder.index = Some(Arc::new(index));
        let older = finder.rank("rs").unwrap();
        let newer = finder.rank("f1").unwrap();
        let older = older.run();
        assert_eq!(older.ranking(), &Ranking::default());
        assert_eq!(finder.finish_rank(older), None);
        // 271 of the numbers to 999 have a 1.
        let ranking = finder.finish_rank(newer.run()).unwrap();
        assert_eq!(ranking.total, 271);
    }

    /// A folder for the finder's bookkeeping, which never reads it.
    fn folder() -> Folder {
        Folder::open(std::env::temp_dir()).unwrap()
    }
}
