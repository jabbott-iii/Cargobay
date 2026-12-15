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

//! [`Hir`]: a parsed pattern, with its flags applied, and what a search can
//! learn from it before it runs: the literal every match starts with
//! ([`Hir::prefix`]), the bytes every match starts with
//! ([`Hir::first_bytes`]), and whether every match starts where the text
//! does ([`Hir::is_anchored`]).

use std::collections::HashSet;
use std::rc::Rc;

use crate::class::Class;

/// An assertion: it matches no character, only a place between two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Look {
    /// `\A`, and `^` without the `m` flag: the start of the text.
    Start,
    /// `\z`, and `$` without the `m` flag: the end of the text.
    End,
    /// `^` with the `m` flag: the start of the text or of a line. Lines
    /// end at LF, CR LF or a lone CR (ADR-0019), so the place between a CR
    /// and its LF is not a line's start.
    StartLine,
    /// `$` with the `m` flag: the end of the text or of a line, never
    /// between a CR and its LF.
    EndLine,
    /// `\b`: a word character on exactly one side.
    WordBoundary,
    /// `\B`: a word character on both sides or on neither.
    NotWordBoundary,
}

/// The longest literal prefix a search looks for, in bytes. Near the end of
/// each chunk a search steps through the last `MAX_PREFIX - 1` bytes one
/// at a time, where the prefix may start and end in the next chunk, so a
/// longer prefix would cost more there than it saves; 64 bytes is longer
/// than most literals a search starts with.
pub(crate) const MAX_PREFIX: usize = 64;

/// A parsed pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Hir {
    /// Matches the empty string.
    Empty,
    /// One character, exactly.
    Literal(char),
    /// One character of a class. The parser makes each distinct class
    /// once, and every place that uses it shares it, so a class written
    /// many times costs its ranges only once.
    Class(Rc<Class>),
    /// An assertion.
    Look(Look),
    /// `sub` repeated from `min` to `max` times (no bound when `None`),
    /// as many as possible first when `greedy`, else as few.
    Repeat {
        /// What is repeated.
        sub: Box<Hir>,
        /// The fewest repetitions.
        min: u32,
        /// The most repetitions, if bounded.
        max: Option<u32>,
        /// Whether more repetitions are preferred.
        greedy: bool,
    },
    /// Capture group `index` (from 1) around `sub`.
    Capture {
        /// The group's number.
        index: u32,
        /// What the group matches.
        sub: Box<Hir>,
    },
    /// Each in turn.
    Concat(Vec<Hir>),
    /// The first that matches, in order of preference.
    Alternate(Vec<Hir>),
}

impl Hir {
    /// `items` one after another, leaving out each that matches only the
    /// empty string and compiles to nothing ([`Hir::Empty`]): every part
    /// left then compiles to at least one instruction, so compiling a
    /// copy of the whole costs no more than the instructions it counts.
    pub(crate) fn concat(items: impl IntoIterator<Item = Hir>) -> Self {
        let mut items: Vec<Hir> = items
            .into_iter()
            .filter(|item| *item != Self::Empty)
            .collect();
        match items.len() {
            0 => Self::Empty,
            1 => items.pop().unwrap_or(Self::Empty),
            _ => Self::Concat(items),
        }
    }

    /// `sub{min,max}`, written as simply as it matches the same: nothing
    /// for `{0}` and for a repetition of nothing, and `sub` for `{1}`.
    pub(crate) fn repeat(sub: Hir, min: u32, max: Option<u32>, greedy: bool) -> Self {
        match (min, max) {
            _ if sub == Self::Empty => Self::Empty,
            (_, Some(0)) => Self::Empty,
            (1, Some(1)) => sub,
            _ => Self::Repeat {
                sub: Box::new(sub),
                min,
                max,
                greedy,
            },
        }
    }

    /// The literal text every match of the pattern starts with, at most
    /// [`MAX_PREFIX`] bytes of it; empty when there is none to search for.
    pub(crate) fn prefix(&self) -> String {
        let mut prefix = String::new();
        literal_prefix(self, &mut prefix);
        let mut end = prefix.len().min(MAX_PREFIX);
        while !prefix.is_char_boundary(end) {
            end -= 1;
        }
        prefix.truncate(end);
        prefix
    }

    /// The bytes a match's first character can start with, as a table by
    /// byte; `None` when the pattern can match the empty string, which can
    /// start anywhere. Every byte in it starts a character in UTF-8: an
    /// ASCII byte or a lead byte, never a continuation byte, so a search
    /// that skips to one lands on a character boundary (M4.15, ADR-0086).
    ///
    /// It may hold bytes no match starts with, since a class's ranges are
    /// taken whole, but never leaves out one a match starts with.
    pub(crate) fn first_bytes(&self) -> Option<[bool; 256]> {
        let mut bytes = [false; 256];
        let can_be_empty = first_bytes(self, &mut bytes, &mut HashSet::new());
        (!can_be_empty).then_some(bytes)
    }

    /// Whether the pattern can match the empty string.
    pub(crate) fn can_be_empty(&self) -> bool {
        match self {
            Self::Empty | Self::Look(_) => true,
            Self::Literal(_) | Self::Class(_) => false,
            Self::Repeat { sub, min, .. } => *min == 0 || sub.can_be_empty(),
            Self::Capture { sub, .. } => sub.can_be_empty(),
            Self::Concat(items) => items.iter().all(Self::can_be_empty),
            Self::Alternate(items) => items.iter().any(Self::can_be_empty),
        }
    }

    /// Whether every match starts at the start of the text (`\A`).
    pub(crate) fn is_anchored(&self) -> bool {
        match self {
            Self::Look(Look::Start) => true,
            Self::Capture { sub, .. } => sub.is_anchored(),
            Self::Repeat { sub, min, .. } => *min > 0 && sub.is_anchored(),
            Self::Concat(items) => items.first().is_some_and(Self::is_anchored),
            Self::Alternate(items) => items.iter().all(Self::is_anchored),
            Self::Empty | Self::Literal(_) | Self::Class(_) | Self::Look(_) => false,
        }
    }
}

/// Marks in `bytes` the bytes a match of `hir` can start with, and returns
/// whether `hir` can match the empty string, so that what follows it can
/// start the match too. Assertions match no text, so they are passed
/// over: the search still checks them where it stops.
///
/// A class the pattern shares in several places, as the parser shares
/// `\pL` each time it is written, is marked once: `marked` holds those
/// already marked, as the compiler's interning holds them, so a pattern of
/// many copies costs no more here than in the compiler.
fn first_bytes(hir: &Hir, bytes: &mut [bool; 256], marked: &mut HashSet<*const Class>) -> bool {
    match hir {
        Hir::Empty | Hir::Look(_) => true,
        Hir::Literal(c) => {
            mark(bytes, *c, *c);
            false
        }
        Hir::Class(class) => {
            if marked.insert(Rc::as_ptr(class)) {
                for &(first, last) in class.ranges() {
                    mark(bytes, first, last);
                }
            }
            false
        }
        Hir::Capture { sub, .. } => first_bytes(sub, bytes, marked),
        Hir::Repeat { sub, min, .. } => first_bytes(sub, bytes, marked) || *min == 0,
        Hir::Concat(items) => items.iter().all(|item| first_bytes(item, bytes, marked)),
        Hir::Alternate(items) => {
            // Every branch marks its bytes, even after one that can match
            // the empty string.
            let mut empty = false;
            for item in items {
                empty |= first_bytes(item, bytes, marked);
            }
            empty
        }
    }
}

/// Marks in `bytes` the first byte, in UTF-8, of every character from
/// `first` to `last`. A first byte grows with the character, so these are
/// the bytes from `first`'s to `last`'s, less those that never start a
/// character: continuation bytes and the overlong leads `0xC0` and `0xC1`.
fn mark(bytes: &mut [bool; 256], first: char, last: char) {
    let lead = |c: char| c.encode_utf8(&mut [0; 4]).as_bytes()[0];
    for byte in lead(first)..=lead(last) {
        if !(0x80..=0xC1).contains(&byte) {
            bytes[usize::from(byte)] = true;
        }
    }
}

/// Appends to `prefix` the literal text every match of `hir` starts with,
/// and returns whether all of `hir` was literal, so that what follows it
/// extends the prefix too.
///
/// Assertions match no text, so they neither end nor extend the prefix: a
/// search that finds the literal still checks them where it found it.
fn literal_prefix(hir: &Hir, prefix: &mut String) -> bool {
    match hir {
        Hir::Empty | Hir::Look(_) => true,
        Hir::Literal(c) => {
            prefix.push(*c);
            true
        }
        Hir::Capture { sub, .. } => literal_prefix(sub, prefix),
        Hir::Concat(items) => items.iter().all(|item| literal_prefix(item, prefix)),
        Hir::Class(_) | Hir::Repeat { .. } | Hir::Alternate(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(text: &str) -> Vec<Hir> {
        text.chars().map(Hir::Literal).collect()
    }

    #[test]
    fn the_prefix_is_the_leading_literals() {
        let mut items = lit("ab");
        items.push(Hir::Look(Look::WordBoundary));
        items.push(Hir::Capture {
            index: 1,
            sub: Box::new(Hir::Concat(lit("cd"))),
        });
        items.push(Hir::Class(Rc::new(Class::range('0', '9'))));
        items.extend(lit("ef"));
        assert_eq!(Hir::Concat(items).prefix(), "abcd");
        assert_eq!(
            Hir::Alternate(vec![Hir::Literal('a'), Hir::Literal('b')]).prefix(),
            ""
        );
        let repeat = Hir::Repeat {
            sub: Box::new(Hir::Literal('a')),
            min: 1,
            max: None,
            greedy: true,
        };
        assert_eq!(Hir::Concat(vec![Hir::Literal('x'), repeat]).prefix(), "x");
    }

    #[test]
    fn the_prefix_stops_at_its_limit_on_a_character_boundary() {
        let long = Hir::Concat(lit(&"a".repeat(MAX_PREFIX + 10)));
        assert_eq!(long.prefix(), "a".repeat(MAX_PREFIX));
        // `é` is two bytes: one that would cross the limit is left out.
        let mut items = lit(&"a".repeat(MAX_PREFIX - 1));
        items.extend(lit("éb"));
        assert_eq!(Hir::Concat(items).prefix(), "a".repeat(MAX_PREFIX - 1));
        let mut items = lit(&"a".repeat(MAX_PREFIX - 2));
        items.extend(lit("éb"));
        let mut expected = "a".repeat(MAX_PREFIX - 2);
        expected.push('é');
        assert_eq!(Hir::Concat(items).prefix(), expected);
    }

    /// The bytes marked in a [`Hir::first_bytes`] table.
    fn marked(table: Option<[bool; 256]>) -> Option<Vec<u8>> {
        table.map(|table| (0..=255u8).filter(|&b| table[usize::from(b)]).collect())
    }

    #[test]
    fn first_bytes_are_those_a_match_can_start_with() {
        let class =
            |ranges: &[(char, char)]| Hir::Class(Rc::new(Class::from_ranges(ranges.to_vec())));
        // `(?i)r`'s class, then a literal: only the class starts a match.
        let rope = Hir::Concat(vec![class(&[('R', 'R'), ('r', 'r')]), Hir::Literal('o')]);
        assert_eq!(marked(rope.first_bytes()), Some(vec![b'R', b'r']));
        // `(?i)k` holds the Kelvin sign, U+212A, which starts with `0xE2`.
        let k = class(&[('K', 'K'), ('k', 'k'), ('\u{212A}', '\u{212A}')]);
        assert_eq!(marked(k.first_bytes()), Some(vec![b'K', b'k', 0xE2]));
        // An assertion is passed over; an optional part adds what follows.
        let optional = Hir::Repeat {
            sub: Box::new(Hir::Literal('a')),
            min: 0,
            max: Some(1),
            greedy: true,
        };
        let items = vec![Hir::Look(Look::WordBoundary), optional, Hir::Literal('é')];
        assert_eq!(
            marked(Hir::Concat(items).first_bytes()),
            Some(vec![b'a', 0xC3])
        );
        // Each branch of an alternation.
        let either = Hir::Alternate(vec![Hir::Literal('x'), Hir::Literal('😀')]);
        assert_eq!(marked(either.first_bytes()), Some(vec![b'x', 0xF0]));
        // Every branch, even after one that matches the empty string, as
        // in `(?:a*|b)c`, which matches `bc`.
        let any_a = Hir::Repeat {
            sub: Box::new(Hir::Literal('a')),
            min: 0,
            max: None,
            greedy: true,
        };
        let either = Hir::Alternate(vec![any_a, Hir::Literal('b')]);
        let items = vec![either, Hir::Literal('c')];
        assert_eq!(
            marked(Hir::Concat(items).first_bytes()),
            Some(vec![b'a', b'b', b'c'])
        );
    }

    #[test]
    fn first_bytes_of_a_range_skip_bytes_that_never_start_a_character() {
        let all = Hir::Class(Rc::new(Class::any()));
        let bytes = marked(all.first_bytes()).unwrap();
        let expected: Vec<u8> = (0..=0x7F).chain(0xC2..=0xF4).collect();
        assert_eq!(bytes, expected);
        let wide = Hir::Class(Rc::new(Class::range('\u{7F}', '\u{800}')));
        assert_eq!(
            marked(wide.first_bytes()),
            Some((0x7F..=0x7F).chain(0xC2..=0xE0).collect())
        );
    }

    #[test]
    fn a_pattern_that_can_match_nothing_has_no_first_bytes() {
        assert_eq!(Hir::Empty.first_bytes(), None);
        assert_eq!(Hir::Look(Look::StartLine).first_bytes(), None);
        let star = Hir::Repeat {
            sub: Box::new(Hir::Literal('a')),
            min: 0,
            max: None,
            greedy: true,
        };
        assert_eq!(star.first_bytes(), None);
        let either = Hir::Alternate(vec![Hir::Literal('a'), Hir::Empty]);
        assert_eq!(either.first_bytes(), None);
        // One that cannot is not changed by an empty group around it.
        let group = Hir::Capture {
            index: 1,
            sub: Box::new(Hir::Literal('a')),
        };
        assert_eq!(marked(group.first_bytes()), Some(vec![b'a']));
    }

    #[test]
    fn anchored_means_every_branch_starts_at_the_start() {
        let start = || Hir::Look(Look::Start);
        assert!(Hir::Concat(vec![start(), Hir::Literal('a')]).is_anchored());
        assert!(Hir::Alternate(vec![start(), start()]).is_anchored());
        assert!(!Hir::Alternate(vec![start(), Hir::Literal('a')]).is_anchored());
        assert!(!Hir::Look(Look::StartLine).is_anchored());
        let optional = Hir::Repeat {
            sub: Box::new(start()),
            min: 0,
            max: Some(1),
            greedy: true,
        };
        assert!(!optional.is_anchored());
        assert!(!Hir::Concat(vec![]).is_anchored());
    }

    #[test]
    fn a_concatenation_leaves_out_what_compiles_to_nothing() {
        assert_eq!(Hir::concat([]), Hir::Empty);
        assert_eq!(Hir::concat([Hir::Empty, Hir::Empty]), Hir::Empty);
        assert_eq!(
            Hir::concat([Hir::Empty, Hir::Literal('a'), Hir::Empty]),
            Hir::Literal('a')
        );
        assert_eq!(
            Hir::concat([Hir::Literal('a'), Hir::Empty, Hir::Look(Look::End)]),
            Hir::Concat(vec![Hir::Literal('a'), Hir::Look(Look::End)])
        );
    }

    #[test]
    fn a_repetition_is_written_as_simply_as_it_matches() {
        let a = || Hir::Literal('a');
        assert_eq!(Hir::repeat(a(), 0, Some(0), true), Hir::Empty);
        assert_eq!(Hir::repeat(a(), 0, Some(0), false), Hir::Empty);
        assert_eq!(Hir::repeat(Hir::Empty, 0, None, true), Hir::Empty);
        assert_eq!(Hir::repeat(Hir::Empty, 3, Some(5), true), Hir::Empty);
        assert_eq!(Hir::repeat(a(), 1, Some(1), false), a());
        let kept = |min, max| Hir::Repeat {
            sub: Box::new(a()),
            min,
            max,
            greedy: true,
        };
        for (min, max) in [
            (0, Some(1)),
            (1, None),
            (0, None),
            (2, Some(2)),
            (1, Some(2)),
        ] {
            assert_eq!(Hir::repeat(a(), min, max, true), kept(min, max));
        }
        // A group is not nothing, even around nothing: it records where it
        // matched.
        let group = Hir::Capture {
            index: 1,
            sub: Box::new(Hir::Empty),
        };
        assert_eq!(Hir::repeat(group.clone(), 0, Some(0), true), Hir::Empty);
        assert!(matches!(
            Hir::repeat(group, 0, None, true),
            Hir::Repeat { .. }
        ));
    }
}
