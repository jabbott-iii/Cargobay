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

//! [`Class`]: a set of characters, kept as sorted ranges, with the set
//! operations a class in a pattern needs.
//!
//! Every class in a pattern, `.` and each literal under `(?i)` becomes one;
//! the compiler then matches a character against it with a binary search.

use crate::unicode;

/// A set of `char`s: sorted, disjoint, inclusive ranges, no two of which
/// touch. Surrogates are not `char`s, so U+D7FF and U+E000 touch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Class {
    ranges: Vec<(char, char)>,
}

/// The character after `c`, skipping the surrogates.
fn after(c: char) -> Option<char> {
    match c {
        '\u{D7FF}' => Some('\u{E000}'),
        _ => char::from_u32(u32::from(c) + 1),
    }
}

/// The character before `c`, skipping the surrogates.
fn before(c: char) -> Option<char> {
    match c {
        '\u{E000}' => Some('\u{D7FF}'),
        _ => u32::from(c).checked_sub(1).and_then(char::from_u32),
    }
}

impl Class {
    /// The empty class.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Every character.
    pub(crate) fn any() -> Self {
        Self::range('\0', char::MAX)
    }

    /// The characters `first..=last`; empty if `last < first`.
    pub(crate) fn range(first: char, last: char) -> Self {
        let mut class = Self::new();
        class.push(first, last);
        class
    }

    /// The class of `ranges` of code points, given as numbers: the
    /// surrogates in them are left out, and they need not be sorted.
    pub(crate) fn from_code_points(ranges: impl IntoIterator<Item = (u32, u32)>) -> Self {
        let mut class = Self::new();
        for (first, last) in ranges {
            let below = (first, last.min(0xD7FF));
            let above = (first.max(0xE000), last);
            for (first, last) in [below, above] {
                if let (Some(first), Some(last)) = (char::from_u32(first), char::from_u32(last))
                    && first <= last
                {
                    class.ranges.push((first, last));
                }
            }
        }
        class.canonicalize();
        class
    }

    /// The class of `ranges`, which need not be sorted; a range whose last
    /// character is before its first is left out. Sorting once here keeps
    /// a class of many items from being sorted again for each.
    pub(crate) fn from_ranges(mut ranges: Vec<(char, char)>) -> Self {
        ranges.retain(|&(first, last)| first <= last);
        let mut class = Self { ranges };
        class.canonicalize();
        class
    }

    /// The ranges, sorted and disjoint.
    pub(crate) fn ranges(&self) -> &[(char, char)] {
        &self.ranges
    }

    /// Whether `c` is in the class: a binary search.
    pub(crate) fn contains(&self, c: char) -> bool {
        let place = self.ranges.partition_point(|&(_, last)| last < c);
        self.ranges.get(place).is_some_and(|&(first, _)| first <= c)
    }

    /// Adds `first..=last`, nothing if `last < first`.
    pub(crate) fn push(&mut self, first: char, last: char) {
        if first <= last {
            self.ranges.push((first, last));
            self.canonicalize();
        }
    }

    /// Adds every character of `other`: one merge of the two sorted lists,
    /// so a class built up from many others costs only their sizes.
    pub(crate) fn union(&mut self, other: &Self) {
        if other.ranges.is_empty() {
            return;
        }
        if self.ranges.is_empty() {
            self.ranges.clone_from(&other.ranges);
            return;
        }
        let mut merged = Vec::with_capacity(self.ranges.len() + other.ranges.len());
        let (mut mine, mut theirs) = (
            self.ranges.iter().peekable(),
            other.ranges.iter().peekable(),
        );
        loop {
            let next = match (mine.peek(), theirs.peek()) {
                (Some(&&a), Some(&&b)) if a <= b => mine.next().map(|_| a),
                (_, Some(&&b)) => theirs.next().map(|_| b),
                (Some(&&a), None) => mine.next().map(|_| a),
                (None, None) => None,
            };
            let Some(range) = next else {
                break;
            };
            push_merged(&mut merged, range);
        }
        merged.shrink_to_fit();
        self.ranges = merged;
    }

    /// Keeps only the characters that are also in `other`.
    pub(crate) fn intersect(&mut self, other: &Self) {
        let mut kept = Vec::new();
        let (mut a, mut b) = (0, 0);
        while let (Some(&(first_a, last_a)), Some(&(first_b, last_b))) =
            (self.ranges.get(a), other.ranges.get(b))
        {
            let (first, last) = (first_a.max(first_b), last_a.min(last_b));
            if first <= last {
                kept.push((first, last));
            }
            if last_a < last_b {
                a += 1;
            } else {
                b += 1;
            }
        }
        self.ranges = kept;
    }

    /// Removes every character of `other`.
    pub(crate) fn difference(&mut self, other: &Self) {
        let mut rest = other.clone();
        rest.negate();
        self.intersect(&rest);
    }

    /// Keeps the characters in exactly one of the two classes.
    pub(crate) fn symmetric_difference(&mut self, other: &Self) {
        let mut both = self.clone();
        both.intersect(other);
        self.union(other);
        self.difference(&both);
    }

    /// Makes the class every character it did not have.
    pub(crate) fn negate(&mut self) {
        let mut gaps = Vec::with_capacity(self.ranges.len() + 1);
        let mut next = Some('\0');
        for &(first, last) in &self.ranges {
            if let Some(start) = next
                && let Some(end) = before(first)
                && start <= end
            {
                gaps.push((start, end));
            }
            next = after(last);
        }
        if let Some(start) = next {
            gaps.push((start, char::MAX));
        }
        self.ranges = gaps;
    }

    /// At least the work [`Class::fold_case`] does: each range, and each
    /// entry of the table of orbits inside one, which adds at most
    /// [`unicode::MAX_ORBIT`] characters. A caller counts it before folding,
    /// since a class that folds back to a few ranges, as `[A-\u{FFFF}]`
    /// does, may read thousands of entries.
    pub(crate) fn fold_cost(&self) -> usize {
        let table = unicode::case_orbit_entries();
        let inside: usize = self
            .ranges
            .iter()
            .map(|&(first, last)| {
                let start = table.partition_point(|&(from, _)| from < u32::from(first));
                let end = table.partition_point(|&(from, _)| from <= u32::from(last));
                end.saturating_sub(start)
            })
            .sum();
        self.ranges
            .len()
            .saturating_add(inside.saturating_mul(1 + unicode::MAX_ORBIT))
    }

    /// Adds, for each character, every character simple case folding
    /// makes equal to it (ADR-0084): `[a-c]` becomes `[a-cA-C]`.
    pub(crate) fn fold_case(&mut self) {
        // The table of orbits is sorted, so a binary search finds where each
        // range starts in it: the work grows with the ranges and the
        // characters in them that have an orbit, not with the table.
        let table = unicode::case_orbit_entries();
        let mut added = Vec::new();
        for &(first, last) in &self.ranges {
            let start = table.partition_point(|&(from, _)| from < u32::from(first));
            let inside = table
                .get(start..)
                .unwrap_or(&[])
                .iter()
                .take_while(|&&(from, _)| from <= u32::from(last));
            for &(code_point, _) in inside {
                if let Some(c) = char::from_u32(code_point) {
                    // A member already in the class adds nothing, and
                    // leaving it out keeps the sort below small.
                    unicode::for_each_in_orbit(c, |other| {
                        if !self.contains(other) {
                            added.push((other, other));
                        }
                    });
                }
            }
        }
        if !added.is_empty() {
            self.ranges.extend(added);
            self.canonicalize();
        }
    }

    /// Sorts the ranges and merges those that overlap or touch, keeping no
    /// room beyond what the merged ranges take.
    fn canonicalize(&mut self) {
        self.ranges.sort_unstable();
        let mut merged: Vec<(char, char)> = Vec::with_capacity(self.ranges.len());
        for &range in &self.ranges {
            push_merged(&mut merged, range);
        }
        merged.shrink_to_fit();
        self.ranges = merged;
    }
}

/// Adds `(first, last)` to `merged`, sorted ranges none of which starts
/// after it, merging it with the last when they overlap or touch.
fn push_merged(merged: &mut Vec<(char, char)>, (first, last): (char, char)) {
    match merged.last_mut() {
        Some((_, end)) if after(*end).is_none_or(|next| first <= next) => {
            *end = (*end).max(last);
        }
        _ => merged.push((first, last)),
    }
}

#[cfg(test)]
mod tests {
    use cargobay_core::testing::check;

    use super::*;

    /// A set operation's name, the operation, and what it does to one
    /// character's membership.
    type Op = (&'static str, fn(&mut Class, &Class), fn(bool, bool) -> bool);

    fn class(ranges: &[(char, char)]) -> Class {
        let mut class = Class::new();
        for &(first, last) in ranges {
            class.push(first, last);
        }
        class
    }

    /// A model of a class: one flag for each code point up to U+017F.
    fn model(class: &Class) -> Vec<bool> {
        (0..0x180u32)
            .map(|c| class.contains(char::from_u32(c).unwrap()))
            .collect()
    }

    #[test]
    fn ranges_merge_when_they_overlap_or_touch() {
        let c = class(&[('d', 'f'), ('a', 'c'), ('x', 'z'), ('e', 'h')]);
        assert_eq!(c.ranges(), [('a', 'h'), ('x', 'z')]);
        assert!(class(&[('b', 'a')]).ranges().is_empty());
        // Across the surrogates.
        let c = class(&[('\u{E000}', '\u{E001}'), ('\u{D700}', '\u{D7FF}')]);
        assert_eq!(c.ranges(), [('\u{D700}', '\u{E001}')]);
    }

    #[test]
    fn contains_finds_the_edges_and_nothing_between() {
        let c = class(&[('b', 'd'), ('x', 'x')]);
        let found: String = ('a'..='z').filter(|&ch| c.contains(ch)).collect();
        assert_eq!(found, "bcdx");
        assert!(!Class::new().contains('a'));
        assert!(Class::any().contains(char::MAX));
        assert!(Class::any().contains('\0'));
    }

    #[test]
    fn negation_skips_the_surrogates_and_reaches_both_ends() {
        let mut c = class(&[
            ('\0', 'a'),
            ('\u{D7FF}', '\u{E000}'),
            (char::MAX, char::MAX),
        ]);
        c.negate();
        assert_eq!(c.ranges(), [('b', '\u{D7FE}'), ('\u{E001}', '\u{10FFFE}')]);
        let mut empty = Class::new();
        empty.negate();
        assert_eq!(empty, Class::any());
        empty.negate();
        assert!(empty.ranges().is_empty());
    }

    #[test]
    fn code_points_leave_out_the_surrogates() {
        let c = Class::from_code_points([(0xD000, 0xE00F), (0x41, 0x41)]);
        assert_eq!(c.ranges(), [('A', 'A'), ('\u{D000}', '\u{E00F}')]);
        assert!(
            Class::from_code_points([(0xD800, 0xDFFF)])
                .ranges()
                .is_empty()
        );
        // A range wholly below the surrogates adds nothing above them.
        assert_eq!(
            Class::from_code_points([(0x41, 0x5A)]).ranges(),
            [('A', 'Z')]
        );
    }

    #[test]
    fn set_operations_agree_with_a_model() {
        let random_class = |rng: &mut cargobay_core::rng::Pcg32| {
            let mut c = Class::new();
            for _ in 0..rng.range(0..5u32) {
                let first = rng.range(0..0x180u32);
                let last = first + rng.range(0..40u32);
                c.push(
                    char::from_u32(first).unwrap(),
                    char::from_u32(last.min(0x17F)).unwrap(),
                );
            }
            c
        };
        check(
            "class set operations match a model",
            500,
            |rng| (random_class(rng), random_class(rng)),
            |(a, b)| {
                let (ma, mb) = (model(a), model(b));
                let ops: [Op; 4] = [
                    ("union", Class::union, |x, y| x || y),
                    ("intersect", Class::intersect, |x, y| x && y),
                    ("difference", Class::difference, |x, y| x && !y),
                    ("symmetric", Class::symmetric_difference, |x, y| x != y),
                ];
                for (name, op, want) in ops {
                    let mut got = a.clone();
                    op(&mut got, b);
                    let expected: Vec<bool> =
                        ma.iter().zip(&mb).map(|(&x, &y)| want(x, y)).collect();
                    if model(&got) != expected {
                        return Err(format!("{name}: {got:?}"));
                    }
                    // Still sorted, disjoint and not touching.
                    if got
                        .ranges()
                        .windows(2)
                        .any(|w| after(w[0].1).is_none_or(|next| next >= w[1].0))
                    {
                        return Err(format!("{name}: not canonical: {got:?}"));
                    }
                }
                Ok(())
            },
        );
    }

    #[test]
    fn folding_adds_every_member_of_each_orbit() {
        let mut c = class(&[('k', 'k')]);
        c.fold_case();
        assert_eq!(
            c.ranges(),
            [('K', 'K'), ('k', 'k'), ('\u{212A}', '\u{212A}')]
        );
        // From any member of the orbit: the final sigma alone brings both
        // other sigmas.
        let mut c = class(&[('\u{3C2}', '\u{3C2}')]);
        c.fold_case();
        assert_eq!(c.ranges(), [('\u{3A3}', '\u{3A3}'), ('\u{3C2}', '\u{3C3}')]);
        // Characters without a case are left alone.
        let mut c = class(&[('0', '9')]);
        c.fold_case();
        assert_eq!(c.ranges(), [('0', '9')]);
    }

    #[test]
    fn the_cost_of_folding_counts_the_orbits_inside_each_range() {
        // `k` and `s` are one entry each; `0-9` holds none.
        assert_eq!(class(&[('k', 'k')]).fold_cost(), 1 + 5);
        assert_eq!(
            class(&[('0', '9'), ('k', 'k'), ('s', 's')]).fold_cost(),
            3 + 2 * 5
        );
        assert_eq!(Class::new().fold_cost(), 0);
        // Every entry of the table, for a class of every character.
        let all = unicode::case_orbit_entries().len();
        assert_eq!(Class::any().fold_cost(), 1 + all * 5);
        // The range's ends are inside it.
        assert_eq!(class(&[('a', 'z')]).fold_cost(), 1 + 26 * 5);
        assert_eq!(class(&[('b', 'y')]).fold_cost(), 1 + 24 * 5);
    }

    #[test]
    fn folding_agrees_with_a_model() {
        // A character is in the folded class when a member of its orbit is
        // in the class: checked up to U+017F, where ranges start and end
        // inside and outside runs of cased letters.
        check(
            "folding matches a model",
            500,
            |rng| {
                let mut c = Class::new();
                for _ in 0..rng.range(0..5u32) {
                    let first = rng.range(0..0x180u32);
                    let last = (first + rng.range(0..40u32)).min(0x17F);
                    c.push(
                        char::from_u32(first).unwrap(),
                        char::from_u32(last).unwrap(),
                    );
                }
                c
            },
            |original| {
                let mut folded = original.clone();
                folded.fold_case();
                for c in (0..0x180u32).filter_map(char::from_u32) {
                    let want = unicode::orbit(c).into_iter().any(|o| original.contains(o));
                    if folded.contains(c) != want {
                        return Err(format!("{c:?}: {folded:?}"));
                    }
                }
                // Folding again adds nothing.
                let mut again = folded.clone();
                again.fold_case();
                if again != folded {
                    return Err(format!("not closed: {folded:?}"));
                }
                Ok(())
            },
        );
    }
}
