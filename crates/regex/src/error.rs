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

//! The crate's error type, [`RegexError`], and what is wrong with a
//! pattern, [`ErrorKind`].

use std::fmt;

/// Errors produced by `cargobay-regex`.
///
/// Non-exhaustive: a later task may add variants.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RegexError {
    /// A pattern is malformed, uses syntax this engine does not support,
    /// or exceeds a [`Limits`](crate::Limits) bound.
    Pattern {
        /// The byte offset in the pattern of the problem, always at the
        /// start of a character. For a group, class or escape that the
        /// pattern ends inside, it is where that construct starts. For
        /// [`ErrorKind::PatternTooLong`] and [`ErrorKind::TooLarge`], which
        /// concern the whole pattern, it is 0.
        offset: usize,
        /// What is wrong.
        kind: ErrorKind,
    },
    /// A search was asked to start past the end of the text.
    StartPastEnd {
        /// The start asked for, in bytes.
        start: usize,
        /// The length of the text in bytes.
        len: usize,
    },
    /// A search was asked to start inside a character, not between two.
    StartInsideChar {
        /// The start asked for, in bytes.
        start: usize,
    },
}

/// What is wrong with a pattern.
///
/// Non-exhaustive: a later task may add kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The pattern is longer than
    /// [`Limits::max_pattern_bytes`](crate::Limits::max_pattern_bytes).
    PatternTooLong,
    /// Groups, classes and repetitions nest deeper than
    /// [`Limits::max_depth`](crate::Limits::max_depth).
    NestingTooDeep,
    /// The compiled pattern, with what a search of it holds, would take
    /// more than [`Limits::max_size`](crate::Limits::max_size) bytes, or
    /// making its classes would cost more than that.
    TooLarge,
    /// A repetition operator (`*`, `+`, `?` or `{..}`) has nothing before
    /// it to repeat.
    RepetitionMissing,
    /// A counted repetition is malformed: `{` not followed by `n}`,
    /// `n,}` or `n,m}` of decimal digits, or `n` greater than `m`.
    RepetitionCountInvalid,
    /// A counted repetition's count is greater than
    /// [`Limits::max_repeat`](crate::Limits::max_repeat).
    RepetitionCountTooLarge,
    /// A `(` has no `)`.
    GroupUnclosed,
    /// A `)` has no `(`.
    GroupUnopened,
    /// A group's name is empty, unclosed, or not a letter or `_` followed
    /// by letters, digits, `_`, `.`, `[` and `]`.
    GroupNameInvalid,
    /// Two groups have the same name.
    GroupNameDuplicate,
    /// A flag group is empty, ends with `-`, has two `-` or gives a flag
    /// twice.
    FlagsInvalid,
    /// A flag is not one of `i`, `m`, `s`, `U` and `x`. Rust's `regex`
    /// crate also has `u` and `R`, which this engine refuses (ADR-0084).
    FlagUnrecognized(char),
    /// A `\` ends the pattern.
    EscapeUnexpectedEnd,
    /// A `\` is followed by a character that has no meaning after it.
    EscapeUnrecognized(char),
    /// A `\x`, `\u` or `\U` escape is malformed, or names a value that is
    /// not a Unicode scalar value (a surrogate, or past U+10FFFF).
    EscapeHexInvalid,
    /// A `[` has no `]`.
    ClassUnclosed,
    /// A range in a class ends before it starts, or one of its ends is not
    /// a single character.
    ClassRangeInvalid,
    /// A `\p` or `\P` is malformed: no name, or `{` with no `}`.
    PropertyInvalid,
    /// A `\p` or `\P` names no property or value this engine knows.
    PropertyUnknown,
    /// A backreference (`\1` to `\9`, `\k<name>`, `(?P=name)`), which this
    /// engine does not support.
    BackreferenceUnsupported,
    /// Lookahead or lookbehind (`(?=`, `(?!`, `(?<=`, `(?<!`), which this
    /// engine does not support.
    LookaroundUnsupported,
    /// A word boundary assertion this engine does not support: `\b{..}`,
    /// `\B{..}`, `\<` or `\>`.
    AssertionUnsupported,
}

impl fmt::Display for RegexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pattern { offset, kind } => {
                write!(f, "regex pattern: {kind} at byte {offset}")
            }
            Self::StartPastEnd { start, len } => write!(
                f,
                "regex search: start {start} is past the end of the {len}-byte text"
            ),
            Self::StartInsideChar { start } => {
                write!(f, "regex search: start {start} is inside a character")
            }
        }
    }
}

impl std::error::Error for RegexError {}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PatternTooLong => f.write_str("the pattern is longer than the limit"),
            Self::NestingTooDeep => f.write_str("the pattern nests deeper than the limit"),
            Self::TooLarge => {
                f.write_str("the pattern would take more than the size limit to compile")
            }
            Self::RepetitionMissing => f.write_str("a repetition operator has nothing to repeat"),
            Self::RepetitionCountInvalid => f.write_str("a counted repetition is malformed"),
            Self::RepetitionCountTooLarge => {
                f.write_str("a counted repetition's count is larger than the limit")
            }
            Self::GroupUnclosed => f.write_str("a group is not closed"),
            Self::GroupUnopened => f.write_str("a `)` has no `(`"),
            Self::GroupNameInvalid => f.write_str("a group name is invalid"),
            Self::GroupNameDuplicate => f.write_str("two groups have the same name"),
            Self::FlagsInvalid => f.write_str("a flag group is malformed"),
            Self::FlagUnrecognized(flag) => write!(f, "the flag `{flag}` is not supported"),
            Self::EscapeUnexpectedEnd => f.write_str("the pattern ends with `\\`"),
            Self::EscapeUnrecognized(c) => write!(f, "the escape `\\{c}` is not recognized"),
            Self::EscapeHexInvalid => {
                f.write_str("a hex escape is malformed or not a Unicode scalar value")
            }
            Self::ClassUnclosed => f.write_str("a class is not closed"),
            Self::ClassRangeInvalid => f.write_str("a class range is invalid"),
            Self::PropertyInvalid => f.write_str("a Unicode property is malformed"),
            Self::PropertyUnknown => f.write_str("a Unicode property is not known"),
            Self::BackreferenceUnsupported => f.write_str("backreferences are not supported"),
            Self::LookaroundUnsupported => {
                f.write_str("lookahead and lookbehind are not supported")
            }
            Self::AssertionUnsupported => {
                f.write_str("this word boundary assertion is not supported")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_name_the_problem_and_its_place() {
        let pattern = RegexError::Pattern {
            offset: 3,
            kind: ErrorKind::EscapeUnrecognized('q'),
        };
        assert_eq!(
            pattern.to_string(),
            "regex pattern: the escape `\\q` is not recognized at byte 3"
        );
        assert_eq!(
            RegexError::StartPastEnd { start: 9, len: 4 }.to_string(),
            "regex search: start 9 is past the end of the 4-byte text"
        );
        assert_eq!(
            RegexError::StartInsideChar { start: 1 }.to_string(),
            "regex search: start 1 is inside a character"
        );
        assert_eq!(
            ErrorKind::FlagUnrecognized('R').to_string(),
            "the flag `R` is not supported"
        );
        assert_eq!(
            ErrorKind::TooLarge.to_string(),
            "the pattern would take more than the size limit to compile"
        );
    }
}
