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

//! [`Limits`]: the bounds a pattern must stay within, so that a hostile
//! pattern cannot take unbounded time to compile or unbounded memory.

/// Bounds on what a pattern may ask for. A pattern past one is refused
/// with the [`ErrorKind`](crate::ErrorKind) each field names.
///
/// A search takes time linear in the text for every pattern that compiles
/// (ADR-0084): at most a constant times the text's length times the size of
/// the compiled pattern, which [`max_size`](Self::max_size) bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
    /// The longest pattern, in bytes, checked before anything is parsed
    /// ([`ErrorKind::PatternTooLong`](crate::ErrorKind::PatternTooLong)).
    pub max_pattern_bytes: usize,
    /// How deeply groups, classes and repetitions may nest
    /// ([`ErrorKind::NestingTooDeep`](crate::ErrorKind::NestingTooDeep)): `a`
    /// has depth 0, `(a)` and `a*` depth 1, `((a)*)` depth 3.
    ///
    /// Compiling and dropping a pattern recurse a few levels per level of
    /// nesting. Patterns nested 256 deep, twice the default, compile,
    /// search and drop within a 2 MiB thread's stack in an unoptimized
    /// build, as a test checks; 500 overflowed it. Test a higher limit on
    /// the stack the pattern will be compiled on.
    pub max_depth: usize,
    /// The largest count of a counted repetition, `{n}`, `{n,}` or
    /// `{n,m}`
    /// ([`ErrorKind::RepetitionCountTooLarge`](crate::ErrorKind::RepetitionCountTooLarge)).
    pub max_repeat: u32,
    /// The most bytes the compiled pattern and what a search keeps for it
    /// may take together
    /// ([`ErrorKind::TooLarge`](crate::ErrorKind::TooLarge)). Each
    /// instruction counts its own size, an entry of the stack a search
    /// follows the pattern's branches with, and, in each of the search's
    /// two thread lists, a slot for every capture group's start and end and
    /// its place in the list; each range of a class counts 8 bytes. A
    /// counted repetition is compiled as that many copies, so this is what
    /// bounds `a{1000}{1000}`.
    ///
    /// Making the pattern's classes counts against this too, apart from the
    /// program, at 8 bytes a unit: a unit for each range an operation on
    /// classes reads or writes and for each row of the Unicode tables read
    /// to make a class from a property, and five for each entry of the
    /// table of case orbits that folding a class reads (the entry, and the
    /// at most four characters of its orbit). Folding and reading the
    /// tables are counted before they run, and every other operation takes
    /// time that grows with what it reads, counted before it, so the bound
    /// holds the time too. A class named by an escape (`\w`, `\p{Greek}`) is made
    /// once however often the pattern writes it. About 640 bracket classes
    /// that hold `\w` and another item, such as `[\wx]`, each made anew
    /// from `\w`'s 817 ranges, reach the default; and under a limit of a
    /// few hundred KiB, folding the largest classes, such as `(?i)\w`,
    /// which reads some 3,000 entries, does not fit.
    pub max_size: usize,
}

impl Limits {
    /// The defaults:
    ///
    /// - `max_pattern_bytes`: 64 KiB, far above a search typed by hand or a
    ///   language pack's lexer rule.
    /// - `max_depth`: 128, as `cargobay-codec`'s `Limits` allows its formats.
    /// - `max_repeat`: 1,000, as RE2 allows.
    /// - `max_size`: 16 MiB: on a 64-bit target, about 220,000
    ///   instructions of a pattern with no groups (76 bytes each), or about
    ///   5,000 of one with 100 (3,276 bytes each).
    pub const DEFAULT: Self = Self {
        max_pattern_bytes: 64 * 1024,
        max_depth: 128,
        max_repeat: 1_000,
        max_size: 16 * 1024 * 1024,
    };
}

impl Default for Limits {
    /// [`Limits::DEFAULT`].
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_documented_values() {
        let limits = Limits::default();
        assert_eq!(limits, Limits::DEFAULT);
        assert_eq!(limits.max_pattern_bytes, 65_536);
        assert_eq!(limits.max_depth, 128);
        assert_eq!(limits.max_repeat, 1_000);
        assert_eq!(limits.max_size, 16_777_216);
    }
}
