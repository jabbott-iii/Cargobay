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

//! Find and replace in a file: the searches and the replacements that the
//! workbench's find widget hands its owner to run on a worker, and how a
//! replacement expands what a regular expression's groups matched (M4.16,
//! ADR-0085, ADR-0088). Specification: `docs/subsystems/editor.md` →
//! "Find and replace".
//!
//! New in Cargobay.
//!
//! # Jobs
//!
//! Every search of a buffer runs on a worker, whatever its size, since
//! some regular expressions take time quadratic in the text (ADR-0088):
//! the workbench gives its owner a [`FindJob`], with the buffer's id, its
//! version, its text (a rope, cloned in O(1)) and a [`JobId`], and takes
//! back the [`FindDone`] it returns. A job keeps at most [`MAX_MATCHES`]
//! (10,000) matches and says when there were more. A replacement is a
//! [`ReplaceJob`] the same way, over matches the search found at the same
//! version, and returns a [`ReplaceDone`] with the edits, which the
//! workbench applies as one undo step. The workbench drops a result for a
//! job it no longer waits for, or for a version of the buffer that is
//! gone, and stops the job a newer one replaces: each reads the text a
//! chunk at a time only while its stop is clear, so it ends within a chunk
//! even inside one slow match.
//!
//! # Replacements
//!
//! With the regular expression toggle off, a [`Replacement`] is its text,
//! as typed. With it on, it expands what each match's groups matched, as
//! Rust's `regex` crate expands a replacement (ADR-0085):
//!
//! - `$name` or `${name}` is group `name`'s text: a number names a group
//!   by its place (`$0` is the whole match), anything else by its name.
//!   Without braces the name is the longest run of ASCII letters, digits
//!   and `_`, so `$1a` names a group `1a`, and `${1}a` is group 1, then
//!   `a`;
//! - a group the pattern does not have, or one that took no part in the
//!   match, expands to nothing;
//! - `$$` is one `$`, and a `$` that starts no name, such as one at the end
//!   or before a space, or `${` with no `}`, is itself.
//!
//! # Example
//!
//! ```
//! use cargobay_editor::find::Replacement;
//! use cargobay_text::Rope;
//! use cargobay_workspace::search::Query;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let mut query = Query::new(r"(?P<key>\w+) = (\d+)");
//! query.regex = true;
//! let pattern = query.compile()?;
//! let text = Rope::from("width = 80\n");
//! let found = pattern.find_iter(&text).next().expect("a match");
//! let swap = Replacement::new("$2 => ${key}$$", &pattern);
//! assert_eq!(swap.expand(&pattern, &text, found).as_deref(), Some("80 => width$"));
//! # Ok(())
//! # }
//! ```

use std::fmt;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cargobay_core::input::TextLength;
use cargobay_text::Rope;
use cargobay_text::rope::Chunks;
use cargobay_workspace::buffers::{BufferId, Version};
use cargobay_workspace::search::{MAX_MATCHES, Pattern};

/// Which job a result is for: the workbench numbers each search and
/// replacement it asks for, so that it can tell the one it waits for from
/// an older one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JobId(u64);

impl JobId {
    /// The id numbered `number`. The workbench numbers the jobs it asks
    /// for itself; an owner makes one only to name a job it was given.
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// The number, as messages show it.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A search of one buffer's text, for a worker to [`run`](Self::run) (the
/// [module documentation](self#jobs)).
pub struct FindJob {
    id: JobId,
    buffer: BufferId,
    version: Version,
    text: Rope,
    pattern: Arc<Pattern>,
    stop: Arc<AtomicBool>,
}

impl FindJob {
    /// A search of `text`, buffer `buffer`'s at `version`, with `pattern`,
    /// which ends once `stop` is set.
    pub(crate) fn new(
        id: JobId,
        (buffer, version): (BufferId, Version),
        text: Rope,
        pattern: Arc<Pattern>,
        stop: Arc<AtomicBool>,
    ) -> Self {
        Self {
            id,
            buffer,
            version,
            text,
            pattern,
            stop,
        }
    }

    /// Its id.
    pub const fn id(&self) -> JobId {
        self.id
    }

    /// The buffer it searches.
    pub const fn buffer(&self) -> BufferId {
        self.buffer
    }

    /// The buffer's version it searches.
    pub const fn version(&self) -> Version {
        self.version
    }

    /// Finds the pattern's matches in the text, from the left, none
    /// overlapping, with whole word's check ([`Pattern::find_iter`]),
    /// keeping the first [`MAX_MATCHES`]. A stopped job ends within a chunk
    /// of text and returns what it found, which the workbench drops.
    pub fn run(self) -> FindDone {
        let mut matches = Vec::new();
        let mut more = false;
        for found in self.pattern.find_iter_until(&self.text, &self.stop) {
            if matches.len() == MAX_MATCHES {
                more = true;
                break;
            }
            matches.push(found);
        }
        FindDone {
            id: self.id,
            buffer: self.buffer,
            version: self.version,
            matches,
            more,
        }
    }
}

/// Shows where and what it searches, never the text or the query: a
/// user's search may be for something secret.
impl fmt::Debug for FindJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FindJob")
            .field("id", &self.id)
            .field("buffer", &self.buffer)
            .field("version", &self.version)
            .field("text", &self.text)
            .field("query", &TextLength(&self.pattern.query().text))
            .finish_non_exhaustive()
    }
}

/// What a [`FindJob`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindDone {
    id: JobId,
    buffer: BufferId,
    version: Version,
    matches: Vec<Range<usize>>,
    more: bool,
}

impl FindDone {
    /// The job's id.
    pub const fn id(&self) -> JobId {
        self.id
    }

    /// The buffer it searched.
    pub const fn buffer(&self) -> BufferId {
        self.buffer
    }

    /// The buffer's version it searched.
    pub const fn version(&self) -> Version {
        self.version
    }

    /// The matches, as byte ranges in order and apart: at most
    /// [`MAX_MATCHES`].
    pub fn matches(&self) -> &[Range<usize>] {
        &self.matches
    }

    /// Whether there were more than [`MAX_MATCHES`], so that the matches
    /// end before the text does.
    pub const fn is_cut_short(&self) -> bool {
        self.more
    }

    /// The matches.
    pub(crate) fn into_matches(self) -> Vec<Range<usize>> {
        self.matches
    }
}

/// A replacement's text, read once for a pattern (the [module
/// documentation](self#replacements)).
#[derive(Clone, PartialEq, Eq)]
pub struct Replacement {
    pieces: Vec<Piece>,
}

/// A piece of a replacement.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    /// Text, as it is.
    Text(String),
    /// What a group matched, by its number.
    Group(usize),
}

impl Replacement {
    /// Reads `text` as the replacement for matches of `pattern`: literal
    /// unless the pattern's query is a regular expression, whose groups
    /// it then names.
    pub fn new(text: &str, pattern: &Pattern) -> Self {
        if !pattern.query().regex {
            return Self::literal(text);
        }
        let regex = pattern.regex();
        let mut pieces = Vec::new();
        let mut literal = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('$') {
            literal.push_str(&rest[..at]);
            let after = &rest[at + 1..];
            if let Some(more) = after.strip_prefix('$') {
                literal.push('$');
                rest = more;
                continue;
            }
            let Some((name, used)) = group_name(after) else {
                literal.push('$');
                rest = after;
                continue;
            };
            rest = &after[used..];
            let group = match name.parse::<usize>() {
                Ok(number) => Some(number),
                Err(_) => regex.capture_index(name),
            };
            if let Some(group) = group.filter(|&group| group < regex.captures_len()) {
                if !literal.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut literal)));
                }
                pieces.push(Piece::Group(group));
            }
        }
        literal.push_str(rest);
        if !literal.is_empty() {
            pieces.push(Piece::Text(literal));
        }
        Self { pieces }
    }

    /// `text`, as it is.
    fn literal(text: &str) -> Self {
        let pieces = if text.is_empty() {
            Vec::new()
        } else {
            vec![Piece::Text(text.to_owned())]
        };
        Self { pieces }
    }

    /// The text it is for every match, when it names no group.
    pub fn as_literal(&self) -> Option<&str> {
        match self.pieces.as_slice() {
            [] => Some(""),
            [Piece::Text(text)] => Some(text),
            _ => None,
        }
    }

    /// What it expands to for `found`, a match of `pattern` in `text`:
    /// `None` when `found` is not where the pattern matches from its start,
    /// as for a range of another text or another pattern. With groups to
    /// expand, it runs the regular expression once more from `found`'s
    /// start: linear in the text from there, so expand on a worker.
    pub fn expand(&self, pattern: &Pattern, text: &Rope, found: Range<usize>) -> Option<String> {
        self.expand_until(pattern, text, found, None)
    }

    /// [`expand`](Self::expand), reading `text` only while `stop` is clear.
    fn expand_until(
        &self,
        pattern: &Pattern,
        text: &Rope,
        found: Range<usize>,
        stop: Option<&AtomicBool>,
    ) -> Option<String> {
        if let Some(literal) = self.as_literal() {
            return Some(literal.to_owned());
        }
        let groups = groups_at(pattern, text, &found, stop)?;
        let mut expanded = String::new();
        for piece in &self.pieces {
            match piece {
                Piece::Text(literal) => expanded.push_str(literal),
                Piece::Group(group) => {
                    if let Some(range) = groups.get(*group).cloned().flatten() {
                        for chunk in text.chunks_in(range).ok()? {
                            expanded.push_str(chunk);
                        }
                    }
                }
            }
        }
        Some(expanded)
    }
}

/// Shows its pieces' sizes, never their text.
impl fmt::Debug for Replacement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = f.debug_list();
        for piece in &self.pieces {
            match piece {
                Piece::Text(text) => list.entry(&TextLength(text)),
                Piece::Group(group) => list.entry(group),
            };
        }
        list.finish()
    }
}

/// The name a `$` before `after` starts, and how many bytes of `after` it
/// takes: `{name}`, or the longest run of ASCII letters, digits and `_`.
fn group_name(after: &str) -> Option<(&str, usize)> {
    if let Some(braced) = after.strip_prefix('{') {
        let end = braced.find('}')?;
        return Some((&braced[..end], end + 2));
    }
    let len = after
        .bytes()
        .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        .count();
    (len > 0).then(|| (&after[..len], len))
}

/// What each group of `pattern` matched in the match at `found`, by
/// number, if the pattern matches exactly `found` from its start.
fn groups_at(
    pattern: &Pattern,
    text: &Rope,
    found: &Range<usize>,
    stop: Option<&AtomicBool>,
) -> Option<Vec<Option<Range<usize>>>> {
    // From the character before, so that `^`, `\b` and the like see it,
    // and not from the text's start, so that it costs what the match does.
    let from = found
        .start
        .checked_sub(1)
        .map_or(0, |before| text.floor_char_boundary(before));
    let chunks = Watched {
        chunks: text.chunks_in(from..text.len()).ok()?,
        stop,
    };
    let regex = pattern.regex();
    let captures = regex
        .captures_in_chunks(chunks, found.start - from)
        .ok()??;
    let whole = captures.get(0)?;
    if whole.start() + from != found.start || whole.end() + from != found.end {
        return None;
    }
    Some(
        (0..regex.captures_len())
            .map(|group| {
                captures
                    .get(group)
                    .map(|part| part.start() + from..part.end() + from)
            })
            .collect(),
    )
}

/// A rope's chunks, which end early once `stop` is set.
struct Watched<'a> {
    chunks: Chunks<'a>,
    stop: Option<&'a AtomicBool>,
}

impl<'a> Iterator for Watched<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        // A flag only: `Relaxed` is enough, and the job reads it again,
        // on this thread, before it hands anything back.
        if self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
            return None;
        }
        self.chunks.next()
    }
}

/// A replacement of matches of one buffer's text, for a worker to
/// [`run`](Self::run) (the [module documentation](self#jobs)).
pub struct ReplaceJob {
    id: JobId,
    buffer: BufferId,
    version: Version,
    text: Rope,
    pattern: Arc<Pattern>,
    replacement: Replacement,
    matches: Vec<Range<usize>>,
    stop: Arc<AtomicBool>,
}

impl ReplaceJob {
    /// A replacement of `matches`, matches of `pattern` in `text`, buffer
    /// `buffer`'s at `version`, with `replacement`, which ends once `stop`
    /// is set.
    pub(crate) fn new(
        id: JobId,
        (buffer, version): (BufferId, Version),
        text: Rope,
        pattern: Arc<Pattern>,
        replacement: Replacement,
        matches: Vec<Range<usize>>,
        stop: Arc<AtomicBool>,
    ) -> Self {
        Self {
            id,
            buffer,
            version,
            text,
            pattern,
            replacement,
            matches,
            stop,
        }
    }

    /// Its id.
    pub const fn id(&self) -> JobId {
        self.id
    }

    /// The buffer whose matches it replaces.
    pub const fn buffer(&self) -> BufferId {
        self.buffer
    }

    /// Expands the replacement for each match, in order: a literal
    /// replacement is one rope, shared. A match the pattern no longer
    /// matches exactly is left out. A stopped job returns no edits, and
    /// says it stopped.
    pub fn run(self) -> ReplaceDone {
        let literal = self.replacement.as_literal().map(Rope::from);
        let mut edits = Vec::with_capacity(self.matches.len());
        for found in self.matches {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            let new = match &literal {
                Some(rope) => rope.clone(),
                None => {
                    let expanded = self.replacement.expand_until(
                        &self.pattern,
                        &self.text,
                        found.clone(),
                        Some(&self.stop),
                    );
                    match expanded {
                        Some(expanded) => Rope::from(expanded),
                        None => continue,
                    }
                }
            };
            edits.push((found, new));
        }
        let stopped = self.stop.load(Ordering::Relaxed);
        if stopped {
            edits.clear();
        }
        ReplaceDone {
            id: self.id,
            buffer: self.buffer,
            version: self.version,
            edits,
            stopped,
        }
    }
}

/// Shows where and how much it replaces, never the text, the query or the
/// replacement.
impl fmt::Debug for ReplaceJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReplaceJob")
            .field("id", &self.id)
            .field("buffer", &self.buffer)
            .field("version", &self.version)
            .field("text", &self.text)
            .field("query", &TextLength(&self.pattern.query().text))
            .field("replacement", &self.replacement)
            .field("matches", &self.matches.len())
            .finish_non_exhaustive()
    }
}

/// The edits a [`ReplaceJob`] made: each match's range and its new text.
#[derive(Clone)]
pub struct ReplaceDone {
    id: JobId,
    buffer: BufferId,
    version: Version,
    edits: Vec<(Range<usize>, Rope)>,
    stopped: bool,
}

impl ReplaceDone {
    /// The job's id.
    pub const fn id(&self) -> JobId {
        self.id
    }

    /// The buffer whose matches it replaces.
    pub const fn buffer(&self) -> BufferId {
        self.buffer
    }

    /// The buffer's version the edits are for.
    pub const fn version(&self) -> Version {
        self.version
    }

    /// The edits, in order and apart.
    pub fn edits(&self) -> &[(Range<usize>, Rope)] {
        &self.edits
    }

    /// Whether the job stopped before it was done, so that it has no
    /// edits.
    pub const fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// The edits.
    pub(crate) fn into_edits(self) -> Vec<(Range<usize>, Rope)> {
        self.edits
    }
}

/// Shows where it replaces and the new texts' sizes, never their text.
impl fmt::Debug for ReplaceDone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ranges: Vec<_> = self.edits.iter().map(|(range, _)| range).collect();
        let bytes: usize = self.edits.iter().map(|(_, new)| new.len()).sum();
        f.debug_struct("ReplaceDone")
            .field("id", &self.id)
            .field("buffer", &self.buffer)
            .field("version", &self.version)
            .field("ranges", &ranges)
            .field("new_bytes", &bytes)
            .field("stopped", &self.stopped)
            .finish()
    }
}

/// The match that is `selected` exactly, if one is.
pub(crate) fn current(matches: &[Range<usize>], selected: &Range<usize>) -> Option<usize> {
    let at = matches.partition_point(|found| found.start < selected.start);
    (0..2)
        .map(|step| at + step)
        .find(|&index| matches.get(index) == Some(selected))
}

/// The match after `selected`: the first that starts at or after its end
/// and is not `selected` itself, or else the first, wrapping around.
pub(crate) fn next(matches: &[Range<usize>], selected: &Range<usize>) -> Option<usize> {
    let at = matches.partition_point(|found| found.start < selected.end);
    let after = (at..matches.len()).find(|&index| matches.get(index) != Some(selected));
    after.or_else(|| (!matches.is_empty()).then_some(0))
}

/// The match before `selected`: the last that starts before its start,
/// or else the last, wrapping around.
pub(crate) fn previous(matches: &[Range<usize>], selected: &Range<usize>) -> Option<usize> {
    let at = matches.partition_point(|found| found.start < selected.start);
    at.checked_sub(1).or_else(|| matches.len().checked_sub(1))
}

/// The first match that holds `from` or starts at or after it, or else
/// the first, wrapping around: with the caret inside a match, that match.
pub(crate) fn nearest(matches: &[Range<usize>], from: usize) -> Option<usize> {
    // Apart and in order, so their ends are in order too.
    let at = matches.partition_point(|found| found.start < from && found.end <= from);
    if at < matches.len() {
        Some(at)
    } else {
        (!matches.is_empty()).then_some(0)
    }
}

/// What the widget's count says: `No results`, or the current match's
/// place among them (`?` when the selection is on none), with a `+` when
/// there are more than were kept.
pub(crate) fn count(current: Option<usize>, total: usize, more: bool) -> String {
    if total == 0 {
        return "No results".to_owned();
    }
    let place = current.map_or_else(|| "?".to_owned(), |index| thousands(index + 1));
    let plus = if more { "+" } else { "" };
    format!("{place} of {}{plus}", thousands(total))
}

/// `n` with a comma between each three digits, as prose writes counts.
pub(crate) fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cargobay_workspace::search::Query;

    fn regex(text: &str) -> Pattern {
        let mut query = Query::new(text);
        query.regex = true;
        query.match_case = true;
        query.compile().unwrap()
    }

    /// `replacement` expanded for the first match of `pattern` in `text`.
    fn expanded(pattern: &str, text: &str, replacement: &str) -> Option<String> {
        let pattern = regex(pattern);
        let text = Rope::from(text);
        let found = pattern.find_iter(&text).next()?;
        Replacement::new(replacement, &pattern).expand(&pattern, &text, found)
    }

    #[test]
    fn groups_expand_by_number_and_by_name_and_dollars_by_two() {
        let pattern = r"(?P<first>\w+) (\w+)";
        let text = "hello world";
        assert_eq!(
            expanded(pattern, text, "$2 $1").as_deref(),
            Some("world hello")
        );
        assert_eq!(
            expanded(pattern, text, "${first}!").as_deref(),
            Some("hello!")
        );
        assert_eq!(expanded(pattern, text, "$first").as_deref(), Some("hello"));
        assert_eq!(
            expanded(pattern, text, "<$0>").as_deref(),
            Some("<hello world>")
        );
        assert_eq!(expanded(pattern, text, "$$1").as_deref(), Some("$1"));
        assert_eq!(expanded(pattern, text, "$$$1").as_deref(), Some("$hello"));
    }

    #[test]
    fn a_name_is_the_longest_run_and_braces_end_it() {
        let pattern = r"(\w+) (\w+)";
        let text = "hello world";
        // `1a` names no group, so it expands to nothing.
        assert_eq!(expanded(pattern, text, "$1a").as_deref(), Some(""));
        assert_eq!(expanded(pattern, text, "${1}a").as_deref(), Some("helloa"));
        assert_eq!(expanded(pattern, text, "$1_x$2").as_deref(), Some("world"));
    }

    #[test]
    fn a_dollar_that_starts_no_name_is_itself() {
        let pattern = r"(\w+)";
        let text = "cost";
        assert_eq!(expanded(pattern, text, "$").as_deref(), Some("$"));
        assert_eq!(expanded(pattern, text, "$ $1").as_deref(), Some("$ cost"));
        assert_eq!(expanded(pattern, text, "${1").as_deref(), Some("${1"));
        assert_eq!(expanded(pattern, text, "$-1").as_deref(), Some("$-1"));
        assert_eq!(expanded(pattern, text, "a$").as_deref(), Some("a$"));
    }

    #[test]
    fn missing_and_unmatched_groups_expand_to_nothing() {
        let pattern = r"(a)|(b)";
        assert_eq!(expanded(pattern, "b", "[$1][$2]").as_deref(), Some("[][b]"));
        assert_eq!(
            expanded(pattern, "b", "[$3][${nope}][${}]").as_deref(),
            Some("[][][]")
        );
        assert_eq!(
            expanded(pattern, "b", "[$99999999999999999999999]").as_deref(),
            Some("[]")
        );
    }

    #[test]
    fn a_literal_replacement_is_as_typed_and_names_nothing() {
        let mut query = Query::new("(a)");
        query.match_case = true;
        let pattern = query.compile().unwrap();
        let text = Rope::from("x(a)y");
        let found = pattern.find_iter(&text).next().unwrap();
        let replacement = Replacement::new("$1 $$", &pattern);
        assert_eq!(replacement.as_literal(), Some("$1 $$"));
        assert_eq!(
            replacement.expand(&pattern, &text, found).as_deref(),
            Some("$1 $$")
        );
        assert_eq!(Replacement::new("", &pattern).as_literal(), Some(""));
    }

    #[test]
    fn a_range_that_is_not_a_match_from_its_start_expands_to_none() {
        let pattern = regex(r"(b+)");
        let text = Rope::from("abbb c");
        let replacement = Replacement::new("<$1>", &pattern);
        assert_eq!(
            replacement.expand(&pattern, &text, 1..4).as_deref(),
            Some("<bbb>")
        );
        assert_eq!(replacement.expand(&pattern, &text, 1..3), None);
        assert_eq!(replacement.expand(&pattern, &text, 0..4), None);
        assert_eq!(replacement.expand(&pattern, &text, 4..6), None);
    }

    #[test]
    fn groups_see_the_character_before_the_match() {
        // `\b` and `^` look at the character before the match, which the
        // expansion reads from, not from the text's start.
        let pattern = regex(r"^(\w)|\b(x)");
        let text = Rope::from("ab x\ncd");
        let found: Vec<_> = pattern.find_iter(&text).collect();
        assert_eq!(found, vec![0..1, 3..4, 5..6]);
        let replacement = Replacement::new("[$1|$2]", &pattern);
        let each: Vec<_> = found
            .into_iter()
            .map(|found| replacement.expand(&pattern, &text, found).unwrap())
            .collect();
        assert_eq!(each, ["[a|]", "[|x]", "[c|]"]);
    }

    #[test]
    fn debug_shows_sizes_never_text() {
        let pattern = regex(r"secret(\d)");
        let replacement = Replacement::new("hunter$1", &pattern);
        let shown = format!("{replacement:?}");
        assert_eq!(shown, "[<6 bytes>, 1]");
    }

    #[test]
    fn moves_between_matches_wrap_around() {
        let matches = [2..4, 6..8, 10..12];
        assert_eq!(next(&matches, &(2..4)), Some(1));
        assert_eq!(next(&matches, &(10..12)), Some(0));
        assert_eq!(next(&matches, &(5..5)), Some(1));
        assert_eq!(next(&matches, &(6..6)), Some(1));
        assert_eq!(next(&matches, &(13..13)), Some(0));
        assert_eq!(previous(&matches, &(6..8)), Some(0));
        assert_eq!(previous(&matches, &(2..4)), Some(2));
        assert_eq!(previous(&matches, &(7..7)), Some(1));
        assert_eq!(previous(&matches, &(0..0)), Some(2));
        assert_eq!(nearest(&matches, 5), Some(1));
        assert_eq!(nearest(&matches, 6), Some(1));
        assert_eq!(nearest(&matches, 7), Some(1), "the match the caret is in");
        assert_eq!(nearest(&matches, 8), Some(2), "a match ends before its end");
        assert_eq!(nearest(&matches, 13), Some(0));
        assert_eq!(nearest(&[3..3, 5..5], 3), Some(0), "an empty match there");
        assert_eq!(nearest(&[3..3, 5..5], 4), Some(1));
        assert_eq!(current(&matches, &(6..8)), Some(1));
        assert_eq!(current(&matches, &(6..7)), None);
        for moved in [next, previous] {
            assert_eq!(moved(&[], &(0..0)), None);
        }
        assert_eq!(nearest(&[], 0), None);
    }

    #[test]
    fn moves_pass_an_empty_match_at_the_caret() {
        // `^` matches at each line's start: empty matches.
        let matches = [0..0, 4..4, 8..8];
        assert_eq!(next(&matches, &(0..0)), Some(1));
        assert_eq!(next(&matches, &(8..8)), Some(0));
        assert_eq!(previous(&matches, &(4..4)), Some(0));
        assert_eq!(current(&matches, &(4..4)), Some(1));
        // A match that ends where the next, empty one starts.
        let touching = [0..2, 2..2];
        assert_eq!(next(&touching, &(0..2)), Some(1));
        assert_eq!(current(&touching, &(2..2)), Some(1));
        assert_eq!(current(&touching, &(0..2)), Some(0));
    }

    #[test]
    fn the_count_says_where_and_how_many() {
        assert_eq!(count(None, 0, false), "No results");
        assert_eq!(count(Some(0), 3, false), "1 of 3");
        assert_eq!(count(None, 3, false), "? of 3");
        assert_eq!(count(Some(9_999), 10_000, true), "10,000 of 10,000+");
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
}
