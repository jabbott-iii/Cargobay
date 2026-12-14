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

//! [`Regex`], a compiled pattern, and what its searches give: [`Match`],
//! [`Captures`] and [`FindIter`]; and [`Options`], the flags a pattern
//! starts with.

use std::fmt;
use std::iter::Once;
use std::ops::Range;

use crate::compile::{self, Program};
use crate::error::RegexError;
use crate::input::Haystack;
use crate::limits::Limits;
use crate::parse;
use crate::vm::{self, Cache, Mode, NONE};

/// The flags a pattern starts with, each as if the pattern began with it
/// (`(?i)` and so on). The pattern can still turn each on or off.
///
/// Non-exhaustive: a later task may add options. Start from
/// [`Options::default`], with every flag off, and set the fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Options {
    /// `i`: letters match without regard to case, by Unicode's simple case
    /// folding.
    pub case_insensitive: bool,
    /// `m`: `^` and `$` match at the start and end of each line, not only
    /// of the text. Lines end at LF, CR LF or a lone CR.
    pub multi_line: bool,
    /// `s`: `.` matches every character; without it, every character but
    /// LF and CR.
    pub dot_matches_new_line: bool,
    /// `U`: `*`, `+`, `?` and `{..}` are lazy, and lazy with a `?` after
    /// them.
    pub swap_greed: bool,
    /// `x`: white space in the pattern is ignored, and `#` starts a comment
    /// to the end of the line. Write `\ ` or `\x20` for a space.
    pub ignore_whitespace: bool,
}

/// A compiled regular expression.
///
/// Searching never fails and takes time linear in the text: at most a
/// constant times the text's length times the compiled pattern's size,
/// which [`Limits::max_size`] bounds. Offsets are byte offsets into the
/// whole text.
#[derive(Clone)]
pub struct Regex {
    pattern: String,
    program: Program,
    names: Vec<Option<String>>,
}

impl fmt::Debug for Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Regex").field(&self.pattern).finish()
    }
}

/// Where a match, or a capture group's part of one, is: a range of byte
/// offsets into the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Match {
    start: usize,
    end: usize,
}

impl Match {
    /// The offset of the first byte.
    pub fn start(&self) -> usize {
        self.start
    }

    /// The offset after the last byte.
    pub fn end(&self) -> usize {
        self.end
    }

    /// `start..end`, to slice the text with.
    pub fn range(&self) -> Range<usize> {
        self.start..self.end
    }

    /// The length in bytes.
    pub fn len(&self) -> usize {
        self.end - self.start
    }

    /// Whether the match is empty.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

/// The parts of a match its capture groups matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Captures {
    /// A start and an end for each group, [`NONE`] where it did not match.
    slots: Vec<usize>,
}

impl Captures {
    /// What group `index` matched: group 0 is the whole match, and the
    /// others are numbered by their `(` from the left. `None` for a group
    /// that took no part in the match, or past the last group.
    pub fn get(&self, index: usize) -> Option<Match> {
        let start = *self.slots.get(index.checked_mul(2)?)?;
        let end = *self.slots.get(index.checked_mul(2)?.checked_add(1)?)?;
        (start != NONE && end != NONE).then_some(Match { start, end })
    }
}

impl Regex {
    /// Compiles `pattern` with every flag off and [`Limits::DEFAULT`].
    ///
    /// # Errors
    ///
    /// [`RegexError::Pattern`] when the pattern is malformed, uses syntax
    /// this engine does not support, or exceeds a limit: its
    /// [`ErrorKind`](crate::ErrorKind) says which, and its offset where.
    pub fn new(pattern: &str) -> Result<Self, RegexError> {
        Self::with_options(pattern, Options::default(), Limits::DEFAULT)
    }

    /// Compiles `pattern` starting with `options`' flags, within `limits`.
    ///
    /// # Errors
    ///
    /// As [`Regex::new`].
    pub fn with_options(
        pattern: &str,
        options: Options,
        limits: Limits,
    ) -> Result<Self, RegexError> {
        let parsed = parse::parse(pattern, options, limits)?;
        let program = compile::compile(&parsed, limits)?;
        Ok(Self {
            pattern: pattern.to_owned(),
            program,
            names: parsed.names,
        })
    }

    /// The pattern, as given.
    pub fn as_str(&self) -> &str {
        &self.pattern
    }

    /// How many capture groups the pattern has, counting group 0, the whole
    /// match.
    pub fn captures_len(&self) -> usize {
        self.names.len()
    }

    /// The number of the group named `name`, if there is one.
    pub fn capture_index(&self, name: &str) -> Option<usize> {
        self.names
            .iter()
            .position(|other| other.as_deref() == Some(name))
    }

    /// Each group's name, by number: `None` for group 0 and for each group
    /// without a name.
    pub fn capture_names(&self) -> impl Iterator<Item = Option<&str>> {
        self.names.iter().map(Option::as_deref)
    }

    /// Whether `text` holds a match. It may stop at the first match it
    /// reaches, so it can be faster than [`Regex::find`].
    pub fn is_match(&self, text: &str) -> bool {
        let mut haystack = Haystack::new(std::iter::once(text));
        vm::search(
            &self.program,
            &mut haystack,
            &mut Cache::default(),
            Mode::Earliest,
            &mut [],
        )
    }

    /// The leftmost match in `text`: the one that starts first, and of the
    /// matches that start there, the one the pattern prefers.
    pub fn find(&self, text: &str) -> Option<Match> {
        let mut haystack = Haystack::new(std::iter::once(text));
        self.run(&mut haystack, &mut Cache::default(), 2)
            .map(|slots| Match {
                start: slots[0],
                end: slots[1],
            })
    }

    /// The leftmost match in `text` that starts at `start` or after. The
    /// text before `start` still counts for `^`, `\b` and the others: `\A`
    /// never matches past offset 0.
    ///
    /// # Errors
    ///
    /// [`RegexError::StartPastEnd`] if `start` is past the end of `text`,
    /// and [`RegexError::StartInsideChar`] if it is inside a character.
    pub fn find_at(&self, text: &str, start: usize) -> Result<Option<Match>, RegexError> {
        self.find_in_chunks(std::iter::once(text), start)
    }

    /// Every match in `text`, from the left, none overlapping: each search
    /// starts where the last match ended. An empty match right where the
    /// last match ended is skipped, as Rust's `regex` skips it.
    ///
    /// Each search takes time linear in the text, but it may read past the
    /// match it gives, to learn that no match the pattern prefers is
    /// longer, and the next search reads that text again. For some patterns
    /// all the matches together take time quadratic in the text: `.*b|a` on
    /// a text of `a`s reads to the end for each `a`. Rust's `regex` has the
    /// same worst case.
    pub fn find_iter<'r, 'h>(&'r self, text: &'h str) -> FindIter<'r, 'h, Once<&'h str>> {
        self.find_iter_in_chunks(std::iter::once(text))
    }

    /// [`Regex::find`], with what each capture group matched.
    pub fn captures(&self, text: &str) -> Option<Captures> {
        let mut haystack = Haystack::new(std::iter::once(text));
        self.run(&mut haystack, &mut Cache::default(), self.program.slots)
            .map(|slots| Captures { slots })
    }

    /// [`Regex::find_at`], with what each capture group matched.
    ///
    /// # Errors
    ///
    /// As [`Regex::find_at`].
    pub fn captures_at(&self, text: &str, start: usize) -> Result<Option<Captures>, RegexError> {
        self.captures_in_chunks(std::iter::once(text), start)
    }

    /// [`Regex::find_at`] over a text given as `&str` chunks, such as a
    /// rope's. The chunks are read in turn, each once, and never copied;
    /// offsets count from the start of the first chunk.
    ///
    /// # Errors
    ///
    /// As [`Regex::find_at`]; for [`RegexError::StartPastEnd`], every chunk
    /// is read to learn the text's length.
    pub fn find_in_chunks<'h>(
        &self,
        chunks: impl IntoIterator<Item = &'h str>,
        start: usize,
    ) -> Result<Option<Match>, RegexError> {
        let mut haystack = Haystack::new(chunks.into_iter());
        haystack.seek(start)?;
        Ok(self
            .run(&mut haystack, &mut Cache::default(), 2)
            .map(|slots| Match {
                start: slots[0],
                end: slots[1],
            }))
    }

    /// [`Regex::captures_at`] over a text given as `&str` chunks, as
    /// [`Regex::find_in_chunks`] reads them.
    ///
    /// # Errors
    ///
    /// As [`Regex::find_in_chunks`].
    pub fn captures_in_chunks<'h>(
        &self,
        chunks: impl IntoIterator<Item = &'h str>,
        start: usize,
    ) -> Result<Option<Captures>, RegexError> {
        let mut haystack = Haystack::new(chunks.into_iter());
        haystack.seek(start)?;
        Ok(self
            .run(&mut haystack, &mut Cache::default(), self.program.slots)
            .map(|slots| Captures { slots }))
    }

    /// [`Regex::find_iter`] over a text given as `&str` chunks. It keeps
    /// the chunks it has read past the last match until the next search,
    /// since that search starts where the match ended.
    pub fn find_iter_in_chunks<'r, 'h, I: IntoIterator<Item = &'h str>>(
        &'r self,
        chunks: I,
    ) -> FindIter<'r, 'h, I::IntoIter> {
        FindIter {
            program: &self.program,
            haystack: Haystack::new(chunks.into_iter()),
            cache: Cache::default(),
            last_end: None,
            done: false,
        }
    }

    /// Searches from the haystack's position, tracking `width` slots.
    fn run<'h, I: Iterator<Item = &'h str>>(
        &self,
        haystack: &mut Haystack<'h, I>,
        cache: &mut Cache,
        width: usize,
    ) -> Option<Vec<usize>> {
        let mut slots = vec![NONE; width];
        vm::search(
            &self.program,
            haystack,
            cache,
            Mode::LeftmostFirst,
            &mut slots,
        )
        .then_some(slots)
    }
}

/// The matches of a [`Regex`] in a text, from the left: what
/// [`Regex::find_iter`] and [`Regex::find_iter_in_chunks`] return.
pub struct FindIter<'r, 'h, I: Iterator<Item = &'h str>> {
    program: &'r Program,
    haystack: Haystack<'h, I>,
    cache: Cache,
    /// The end of the last match given.
    last_end: Option<usize>,
    done: bool,
}

impl<'h, I: Iterator<Item = &'h str>> fmt::Debug for FindIter<'_, 'h, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FindIter")
            .field("last_end", &self.last_end)
            .field("done", &self.done)
            .finish_non_exhaustive()
    }
}

impl<'h, I: Iterator<Item = &'h str>> Iterator for FindIter<'_, 'h, I> {
    type Item = Match;

    fn next(&mut self) -> Option<Match> {
        while !self.done {
            let mut slots = [NONE; 2];
            let found = vm::search(
                self.program,
                &mut self.haystack,
                &mut self.cache,
                Mode::LeftmostFirst,
                &mut slots,
            );
            let [start, end] = slots;
            // Each search goes on from where the last match ended; these
            // seeks only go back to the end the search just kept.
            if !found || self.haystack.seek(end).is_err() {
                self.done = true;
                return None;
            }
            if start == end && self.last_end == Some(end) {
                // An empty match where the last one ended: search again
                // from the next character.
                if self.haystack.cur().is_none() {
                    self.done = true;
                    return None;
                }
                self.haystack.advance();
                continue;
            }
            self.last_end = Some(end);
            return Some(Match { start, end });
        }
        None
    }
}

#[cfg(test)]
mod tests;
