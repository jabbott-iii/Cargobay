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

//! [`Haystack`]: the text a search reads, as a sequence of `&str` chunks
//! (one, for a `&str`), read a character at a time with the characters on
//! either side known, as the assertions need.
//!
//! Chunks are borrowed, never copied. A chunk never splits a character,
//! since each is a `&str`, so a character is always whole in one chunk.
//! The haystack keeps the chunks it may still need: the one holding the
//! position a later search may start from (the end of the last match) and
//! those after it.

use std::collections::VecDeque;
use std::iter::Fuse;

use crate::error::RegexError;

/// Chunks of text and a position in them.
#[derive(Debug)]
pub(crate) struct Haystack<'h, I> {
    /// The chunks not read yet.
    rest: Fuse<I>,
    /// The chunks read and kept, none empty.
    chunks: VecDeque<&'h str>,
    /// The offset in the text of `chunks[0]`.
    first: usize,
    /// The chunk holding `cur`; `chunks.len()` at the end of the text.
    k: usize,
    /// The offset of `cur` in its chunk.
    i: usize,
    /// The offset of `cur` in the text.
    pos: usize,
    /// The character before the position, if any.
    prev: Option<char>,
    /// The character at the position, if any.
    cur: Option<char>,
    /// The character after `cur`, if any.
    next: Option<char>,
    /// The end of the last match the search in progress found: a later
    /// search may start there.
    keep: Option<usize>,
}

impl<'h, I: Iterator<Item = &'h str>> Haystack<'h, I> {
    /// A haystack at the start of `chunks`.
    pub(crate) fn new(chunks: I) -> Self {
        let mut haystack = Self {
            rest: chunks.fuse(),
            chunks: VecDeque::new(),
            first: 0,
            k: 0,
            i: 0,
            pos: 0,
            prev: None,
            cur: None,
            next: None,
            keep: None,
        };
        haystack.load();
        haystack
    }

    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    pub(crate) fn prev(&self) -> Option<char> {
        self.prev
    }

    pub(crate) fn cur(&self) -> Option<char> {
        self.cur
    }

    pub(crate) fn next(&self) -> Option<char> {
        self.next
    }

    /// Notes that a later search may start at `end`, so the chunk holding
    /// the character before it must be kept.
    pub(crate) fn keep(&mut self, end: usize) {
        self.keep = Some(end);
    }

    /// Chunk `k`, reading chunks until it is there.
    fn chunk(&mut self, k: usize) -> Option<&'h str> {
        while self.chunks.len() <= k {
            let chunk = self.rest.find(|chunk| !chunk.is_empty())?;
            self.chunks.push_back(chunk);
        }
        self.chunks.get(k).copied()
    }

    /// Reads `cur` and `next` at chunk `k`, offset `i`, moving to the next
    /// chunk when `i` is at the end of chunk `k`.
    fn load(&mut self) {
        if let Some(chunk) = self.chunk(self.k)
            && self.i >= chunk.len()
        {
            self.k += 1;
            self.i = 0;
            self.forget();
        }
        self.cur = self
            .chunk(self.k)
            .and_then(|chunk| chunk.get(self.i..))
            .and_then(|rest| rest.chars().next());
        self.next = self.after_cur();
    }

    /// The character after `cur`.
    fn after_cur(&mut self) -> Option<char> {
        let c = self.cur?;
        let after = self.i + c.len_utf8();
        match self
            .chunks
            .get(self.k)
            .and_then(|chunk| chunk.get(after..))
            .and_then(|rest| rest.chars().next())
        {
            Some(next) => Some(next),
            None => self
                .chunk(self.k + 1)
                .and_then(|chunk| chunk.chars().next()),
        }
    }

    /// Moves past `cur`; nothing at the end of the text.
    pub(crate) fn advance(&mut self) {
        let Some(c) = self.cur else {
            return;
        };
        self.pos += c.len_utf8();
        self.i += c.len_utf8();
        self.prev = Some(c);
        if self
            .chunks
            .get(self.k)
            .is_some_and(|chunk| self.i >= chunk.len())
        {
            self.k += 1;
            self.i = 0;
            self.forget();
        }
        self.cur = self.next;
        self.next = self.after_cur();
    }

    /// Drops the chunks before the one holding the character before the
    /// position a later search may start from.
    fn forget(&mut self) {
        let mark = self.keep.unwrap_or(self.pos);
        while self.k > 0 {
            let Some(&front) = self.chunks.front() else {
                break;
            };
            if self.first + front.len() >= mark {
                break;
            }
            self.first += front.len();
            self.chunks.pop_front();
            self.k -= 1;
        }
    }

    /// Moves to `start`, which is at or after the position a search may
    /// start from: the start of the text, or the end of the last match.
    ///
    /// # Errors
    ///
    /// [`RegexError::StartPastEnd`] when `start` is past the end of the
    /// text, [`RegexError::StartInsideChar`] when it is inside a character.
    pub(crate) fn seek(&mut self, start: usize) -> Result<(), RegexError> {
        self.keep = None;
        let mut k = 0;
        let mut offset = self.first;
        let i = loop {
            let Some(chunk) = self.chunk(k) else {
                if start == offset {
                    break 0;
                }
                return Err(RegexError::StartPastEnd { start, len: offset });
            };
            let end = offset + chunk.len();
            if start < end {
                let i = start.saturating_sub(offset);
                if !chunk.is_char_boundary(i) {
                    return Err(RegexError::StartInsideChar { start });
                }
                break i;
            }
            if end < start && k == 0 {
                // Not needed: the character before `start` is further on.
                self.first = end;
                self.chunks.pop_front();
            } else {
                k += 1;
            }
            offset = end;
        };
        self.k = k;
        self.i = i;
        self.pos = start;
        self.prev = if i > 0 {
            self.chunks
                .get(k)
                .and_then(|chunk| chunk.get(..i))
                .and_then(|before| before.chars().next_back())
        } else if k > 0 {
            self.chunks
                .get(k - 1)
                .and_then(|chunk| chunk.chars().next_back())
        } else {
            None
        };
        self.load();
        Ok(())
    }

    /// Moves to the first place, from the position on in its chunk, where
    /// `prefix` may start: where the chunk holds it, or else the last few
    /// characters of the chunk, where it may start and end in the next.
    /// Nothing moves if neither is past the position.
    pub(crate) fn skip_to(&mut self, prefix: &str) {
        let Some(chunk) = self.chunks.get(self.k).copied() else {
            return;
        };
        let rest = chunk.get(self.i..).unwrap_or("");
        // Too short to hold it: `find` would only spend time on `prefix`.
        // The position is then already at or past `limit` below.
        if rest.len() < prefix.len() {
            return;
        }
        let target = match rest.find(prefix) {
            Some(found) => self.i + found,
            None => {
                // A match of `prefix` that starts before `limit` would end
                // in this chunk, where `find` would have seen it.
                let mut limit = chunk.len().saturating_sub(prefix.len().saturating_sub(1));
                while !chunk.is_char_boundary(limit) {
                    limit -= 1;
                }
                limit
            }
        };
        if target <= self.i {
            return;
        }
        self.pos += target - self.i;
        self.prev = chunk
            .get(..target)
            .and_then(|before| before.chars().next_back());
        self.i = target;
        self.load();
    }

    /// Moves to the first place, from the position on in its chunk, whose
    /// byte `starts` holds, or else to the end of the chunk, from where the
    /// next chunk is read (ADR-0086). Nothing moves if the position's own
    /// byte is in it. `starts` holds only bytes that start a character
    /// ([`Hir::first_bytes`](crate::hir::Hir::first_bytes)), so the place
    /// is a character boundary; were it not, nothing moves.
    pub(crate) fn skip_to_byte(&mut self, starts: &[bool; 256]) {
        let Some(chunk) = self.chunks.get(self.k).copied() else {
            return;
        };
        let rest = chunk.as_bytes().get(self.i..).unwrap_or(&[]);
        let found = rest
            .iter()
            .position(|&byte| starts[usize::from(byte)])
            .unwrap_or(rest.len());
        let target = self.i + found;
        if found == 0 || !chunk.is_char_boundary(target) {
            return;
        }
        self.pos += found;
        self.prev = chunk
            .get(..target)
            .and_then(|before| before.chars().next_back());
        self.i = target;
        self.load();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every position the haystack walks, with the characters around it.
    /// A position, and the characters before it, at it and after that.
    type Seen = (usize, Option<char>, Option<char>, Option<char>);

    fn walk(chunks: &[&str]) -> Vec<Seen> {
        let mut haystack = Haystack::new(chunks.iter().copied());
        let mut seen = Vec::new();
        loop {
            seen.push((
                haystack.pos(),
                haystack.prev(),
                haystack.cur(),
                haystack.next(),
            ));
            if haystack.cur().is_none() {
                return seen;
            }
            haystack.advance();
        }
    }

    #[test]
    fn walking_crosses_chunks_and_skips_empty_ones() {
        let whole = walk(&["aé€"]);
        assert_eq!(
            whole,
            [
                (0, None, Some('a'), Some('é')),
                (1, Some('a'), Some('é'), Some('€')),
                (3, Some('é'), Some('€'), None),
                (6, Some('€'), None, None),
            ]
        );
        assert_eq!(walk(&["", "a", "", "é", "€", ""]), whole);
        assert_eq!(walk(&[]), [(0, None, None, None)]);
        assert_eq!(walk(&["", ""]), [(0, None, None, None)]);
    }

    #[test]
    fn seeking_finds_the_characters_around_the_start() {
        let mut haystack = Haystack::new(["ab", "c", "dé"].into_iter());
        haystack.seek(3).unwrap();
        assert_eq!(
            (
                haystack.pos(),
                haystack.prev(),
                haystack.cur(),
                haystack.next()
            ),
            (3, Some('c'), Some('d'), Some('é'))
        );
        let mut haystack = Haystack::new(["ab", "c", "dé"].into_iter());
        haystack.seek(6).unwrap();
        assert_eq!((haystack.prev(), haystack.cur()), (Some('é'), None));
        let mut haystack = Haystack::new(["ab", "c", "dé"].into_iter());
        assert_eq!(
            haystack.seek(5),
            Err(RegexError::StartInsideChar { start: 5 })
        );
        let mut haystack = Haystack::new(["ab", "c", "dé"].into_iter());
        assert_eq!(
            haystack.seek(7),
            Err(RegexError::StartPastEnd { start: 7, len: 6 })
        );
    }

    #[test]
    fn a_kept_end_survives_reading_on() {
        let mut haystack = Haystack::new(["ab", "cd", "ef", "gh"].into_iter());
        haystack.seek(1).unwrap();
        haystack.advance();
        haystack.keep(2);
        for _ in 0..4 {
            haystack.advance();
        }
        assert_eq!(haystack.pos(), 6);
        haystack.seek(2).unwrap();
        assert_eq!((haystack.prev(), haystack.cur()), (Some('b'), Some('c')));
    }

    #[test]
    fn skipping_to_a_byte_stops_at_it_or_at_the_chunk_end() {
        let mut starts = [false; 256];
        starts[usize::from(b'r')] = true;
        starts[0xC3] = true;
        let mut haystack = Haystack::new(["xyzr", "ééq", "abc"].into_iter());
        haystack.skip_to_byte(&starts);
        assert_eq!(
            (haystack.pos(), haystack.prev(), haystack.cur()),
            (3, Some('z'), Some('r'))
        );
        // At a byte it holds: nothing moves.
        haystack.skip_to_byte(&starts);
        assert_eq!(haystack.pos(), 3);
        haystack.advance();
        // At the next chunk's start, which holds `é`.
        haystack.skip_to_byte(&starts);
        assert_eq!((haystack.pos(), haystack.cur()), (4, Some('é')));
        haystack.advance();
        haystack.advance();
        // Nothing in the rest of `ééq`: to its end, the start of `abc`.
        haystack.skip_to_byte(&starts);
        assert_eq!(
            (haystack.pos(), haystack.prev(), haystack.cur()),
            (9, Some('q'), Some('a'))
        );
        haystack.skip_to_byte(&starts);
        assert_eq!(
            (haystack.pos(), haystack.prev(), haystack.cur()),
            (12, Some('c'), None)
        );
    }

    #[test]
    fn skipping_to_a_continuation_byte_moves_nothing() {
        let mut starts = [false; 256];
        starts[0xA9] = true;
        let mut haystack = Haystack::new(["xé"].into_iter());
        haystack.skip_to_byte(&starts);
        assert_eq!((haystack.pos(), haystack.cur()), (0, Some('x')));
    }

    #[test]
    fn skipping_stops_at_the_prefix_or_before_a_seam() {
        let mut haystack = Haystack::new(["xxabxx", "xab"].into_iter());
        haystack.skip_to("ab");
        assert_eq!(
            (haystack.pos(), haystack.prev(), haystack.cur()),
            (2, Some('x'), Some('a'))
        );
        haystack.advance();
        haystack.advance();
        haystack.skip_to("ab");
        // Not in the rest of this chunk: the last character may start one.
        assert_eq!((haystack.pos(), haystack.cur()), (5, Some('x')));
        haystack.advance();
        haystack.skip_to("ab");
        assert_eq!(
            (haystack.pos(), haystack.prev(), haystack.cur()),
            (7, Some('x'), Some('a'))
        );
    }
}
