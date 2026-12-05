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

//! The `kern` feature of `GPOS`: pair adjustment lookups
//! ([`Font::kerning`](super::Font::kerning) says what is read and checked).

use std::collections::{BTreeMap, BTreeSet};

use super::read::{Span, be16, be16_signed};
use super::{ErrorKind, GlyphId, Tag};
use crate::FontError;

/// The `kern` feature's lookups, as the subtables they hold.
#[derive(Clone, Debug)]
pub(crate) struct Gpos {
    /// Each distinct pair adjustment subtable, once.
    subtables: Vec<PairPos>,
    /// Each distinct lookup table that holds one.
    lookups: Vec<Lookup>,
}

/// A lookup table of pair adjustments.
#[derive(Clone, Debug)]
struct Lookup {
    /// Its subtables, as indices into [`Gpos::subtables`], in order and
    /// each once: a repeat could never apply, since the first would have.
    subtables: Vec<u32>,
    /// How many of the `kern` feature's lookup indices lead to this table:
    /// each applies it.
    times: i64,
}

/// A pair adjustment subtable, checked; offsets are absolute.
#[derive(Clone, Copy, Debug)]
enum PairPos {
    /// Format 1: pairs of glyphs.
    Glyphs {
        at: usize,
        coverage: Coverage,
        value1: u16,
        value2: u16,
        sets: u16,
    },
    /// Format 2: pairs of classes.
    Classes {
        at: usize,
        coverage: Coverage,
        value1: u16,
        value2: u16,
        class1: ClassDef,
        class2: ClassDef,
        class1_count: u16,
        class2_count: u16,
    },
}

/// A coverage table, checked.
#[derive(Clone, Copy, Debug)]
struct Coverage {
    at: usize,
    /// Format 2 (ranges) rather than 1 (a list of glyphs).
    ranges: bool,
    count: u16,
}

/// A class definition, checked.
#[derive(Clone, Copy, Debug)]
enum ClassDef {
    /// Format 1: a class for each of `count` glyphs from `first`.
    List { at: usize, first: u16, count: u16 },
    /// Format 2: ranges of glyphs, each with its class.
    Ranges { at: usize, count: u16 },
}

const KERN: Tag = Tag(*b"kern");
const DFLT: Tag = Tag(*b"DFLT");
const LATN: Tag = Tag(*b"latn");

/// A lookup of pair adjustments, and the extension that wraps another
/// type.
const PAIR_ADJUSTMENT: u16 = 2;
const EXTENSION: u16 = 9;

/// The bit of a value format for `XAdvance`; the two below it come first.
const X_ADVANCE: u16 = 0x0004;

/// The size of a value record of format `format`: 2 bytes for each of its
/// eight fields. The reserved bits are ignored.
fn value_size(format: u16) -> usize {
    2 * (format & 0x00ff).count_ones() as usize
}

impl Gpos {
    /// Reads and checks the `kern` feature's lookups, keeping at most
    /// `max_subtables` (lookup, subtable) entries; `None` when the language
    /// system read has no `kern` feature (or there is none).
    pub(crate) fn read(table: Span<'_>, max_subtables: usize) -> Result<Option<Self>, FontError> {
        let major = table.u16(0, "the major version")?;
        if major != 1 {
            return Err(table.error(
                0,
                ErrorKind::BadVersion {
                    found: u32::from(major),
                },
            ));
        }
        let scripts_at = usize::from(table.u16(4, "the script list's offset")?);
        let features_at = usize::from(table.u16(6, "the feature list's offset")?);
        let lookups_at = usize::from(table.u16(8, "the lookup list's offset")?);
        let mut checker = Checker::new(table);
        let Some(language) = language_system(table.from(scripts_at, "the script list")?)? else {
            return Ok(None);
        };
        let features = table.from(features_at, "the feature list")?;
        let Some(indices) = kern_lookups(table.start(), language, features, &mut checker)? else {
            return Ok(None);
        };

        let lookup_list = table.from(lookups_at, "the lookup list")?;
        let starts = lookup_starts(table, lookup_list, &indices)?;
        drop(indices);
        let mut lookups: Vec<Lookup> = Vec::new();
        let limit = max_subtables;
        let mut entries = 0;
        for group in starts.chunk_by(|a, b| a.0 == b.0) {
            let Some(&(start, _)) = group.first() else {
                continue;
            };
            let lookup = table.from(into_table(start), "a lookup")?;
            let kind = lookup.u16(0, "the lookup's type")?;
            let subtable_count = usize::from(lookup.u16(4, "the number of subtables")?);
            lookup.bytes(6, subtable_count * 2, "the subtables' offsets")?;
            if kind != PAIR_ADJUSTMENT && kind != EXTENSION {
                continue;
            }
            checker.spend(lookup, 6, subtable_count * 2)?;
            let mut subtables = Vec::new();
            // The subtables met in this lookup, by start: a repeat is
            // dropped, since only the first of two can apply.
            let mut seen = BTreeSet::new();
            for number in 0..subtable_count {
                let at = 6 + number * 2;
                let offset = usize::from(lookup.u16(at, "a subtable's offset")?);
                let subtable = lookup.from(offset, "a subtable")?;
                let subtable = if kind == EXTENSION {
                    extended(subtable)?
                } else {
                    Some(subtable)
                };
                let Some(subtable) = subtable else {
                    continue;
                };
                if !seen.insert(subtable.start()) {
                    continue;
                }
                // Before the subtable is checked or kept.
                if entries >= limit {
                    return Err(lookup.error(at, ErrorKind::TooManyKerningSubtables { limit }));
                }
                entries += 1;
                subtables.push(checker.pair_pos(subtable)?);
            }
            if !subtables.is_empty() {
                subtables.shrink_to_fit();
                lookups.push(Lookup {
                    subtables,
                    // At most 65,536 lookup indices.
                    times: i64::try_from(group.len()).unwrap_or(i64::MAX),
                });
            }
        }
        // Exactly what is kept, so that it takes the bytes documented.
        let mut subtables = checker.kept;
        subtables.shrink_to_fit();
        lookups.shrink_to_fit();
        Ok(Some(Self { subtables, lookups }))
    }

    /// The kerning of the pair, in font units: the sum over the lookups of
    /// the value of the first subtable of each that applies, as many times
    /// as lookup indices lead to it. At most `max_kerning_subtables`
    /// subtables are tried, each a few binary searches.
    pub(crate) fn kerning(&self, data: &[u8], left: GlyphId, right: GlyphId) -> i32 {
        let mut total: i64 = 0;
        for lookup in &self.lookups {
            let value = lookup.subtables.iter().find_map(|&position| {
                let subtable = self.subtables.get(usize::try_from(position).ok()?)?;
                subtable.apply(data, left, right)
            });
            if let Some(value) = value {
                total += i64::from(value) * lookup.times;
            }
        }
        // At most 65,535 lookup indices of 16-bit values: within `i32`.
        i32::try_from(total).unwrap_or(if total < 0 { i32::MIN } else { i32::MAX })
    }
}

/// The language system read: the default one of `latn`, else of `DFLT`,
/// else of the first script; `None` if none of them has one. Text in Latin
/// script uses `latn`'s when the font has it, as the OpenType
/// specification says (`DFLT` is for scripts the font has no table for).
fn language_system(scripts: Span<'_>) -> Result<Option<Span<'_>>, FontError> {
    let count = usize::from(scripts.u16(0, "the number of scripts")?);
    scripts.bytes(2, count * 6, "the script records")?;
    let mut tags = Vec::with_capacity(count);
    for index in 0..count {
        tags.push(scripts.tag(2 + index * 6, "a script's tag")?);
    }
    let position = |tag: Tag| tags.iter().position(|&found| found == tag);
    let first = (count > 0).then_some(0);
    for index in [position(LATN), position(DFLT), first]
        .into_iter()
        .flatten()
    {
        let offset = scripts.u16(2 + index * 6 + 4, "a script's offset")?;
        let script = scripts.from(usize::from(offset), "a script")?;
        let default = script.u16(0, "the default language system's offset")?;
        if default != 0 {
            return Ok(Some(
                script.from(usize::from(default), "a language system")?,
            ));
        }
    }
    Ok(None)
}

/// Where each of `indices` leads in `lookup_list`, as (the lookup table's
/// start, where the index was found), both offsets into `GPOS`, which is
/// `table`, sorted: indices that lead to one table are then together, so
/// that [`Gpos::read`] reads the table once. Checks every index and its
/// lookup's offset, so that `read` has checked them all before it reads any
/// lookup table.
fn lookup_starts(
    table: Span<'_>,
    lookup_list: Span<'_>,
    indices: &[(u16, u32)],
) -> Result<Vec<(u32, u32)>, FontError> {
    let count = lookup_list.u16(0, "the number of lookups")?;
    lookup_list.bytes(2, usize::from(count) * 2, "the lookups' offsets")?;
    let mut starts = Vec::with_capacity(indices.len());
    for &(index, at) in indices {
        if index >= count {
            return Err(table.error(
                into_table(at),
                ErrorKind::IndexOutOfRange {
                    what: "lookup",
                    index,
                    count,
                },
            ));
        }
        let offset = lookup_list.u16(2 + usize::from(index) * 2, "a lookup's offset")?;
        let lookup = lookup_list.from(usize::from(offset), "a lookup")?;
        starts.push((within(table.start(), lookup.start()), at));
    }
    starts.sort_unstable();
    Ok(starts)
}

/// The subtable that `extension`, an extension subtable, wraps, once the
/// extension's own format is checked to be 1. `None` when it wraps a lookup
/// type other than pair adjustment: the extension's offset is then not
/// read.
fn extended(extension: Span<'_>) -> Result<Option<Span<'_>>, FontError> {
    let format = extension.u16(0, "the extension's format")?;
    if format != 1 {
        return Err(extension.error(
            0,
            ErrorKind::BadFormat {
                what: "an extension subtable",
                found: format,
            },
        ));
    }
    if extension.u16(2, "the extension's lookup type")? != PAIR_ADJUSTMENT {
        return Ok(None);
    }
    let offset = extension.u32(4, "the extension's offset")?;
    extension
        .from(
            usize::try_from(offset).unwrap_or(usize::MAX),
            "the extended subtable",
        )
        .map(Some)
}

/// The offset of absolute position `at` from the start of the table that
/// starts at `table`, as a `u32`. What is kept this way always fits,
/// wherever the table is in the file: a lookup starts at most 65,535 +
/// 65,535 bytes into `GPOS`, and a feature's lookup index at most about
/// 262,000 (two 16-bit offsets, then an index of 65,535). A position that
/// did not fit would be kept as `u32::MAX`, which reads past the table's
/// end, and so is reported there.
fn within(table: usize, at: usize) -> u32 {
    u32::try_from(at.saturating_sub(table)).unwrap_or(u32::MAX)
}

/// An offset that [`within`] made, as an index into the table.
fn into_table(offset: u32) -> usize {
    usize::try_from(offset).unwrap_or(usize::MAX)
}

/// A set of 16-bit values, a bit each: 8 KiB.
struct Bits(Vec<u64>);

impl Bits {
    fn new() -> Self {
        Self(vec![0; 1024])
    }

    /// Adds `value`: whether it was not there before.
    fn insert(&mut self, value: u16) -> bool {
        let (word, bit) = (usize::from(value / 64), value % 64);
        let Some(word) = self.0.get_mut(word) else {
            return false;
        };
        let new = *word & (1 << bit) == 0;
        *word |= 1 << bit;
        new
    }
}

/// The lookup indices of the `kern` features `language` names, each once,
/// with where it was first found, as an offset into `GPOS` (which starts
/// at `table`), in ascending order of index; `None` if it names no `kern`
/// feature. At most 65,536, 8 bytes each.
///
/// Each feature table is read once, however many indices name it or
/// records lead to it, and the language system's indices and each
/// feature's lookup indices are charged to `checker`'s budget: so a
/// language system that names one feature many times, or many records of
/// one feature, costs no more than the bytes it takes.
fn kern_lookups(
    table: usize,
    language: Span<'_>,
    features: Span<'_>,
    checker: &mut Checker,
) -> Result<Option<Vec<(u16, u32)>>, FontError> {
    let feature_count = features.u16(0, "the number of features")?;
    features.bytes(2, usize::from(feature_count) * 6, "the feature records")?;
    let required = language.u16(2, "the required feature's index")?;
    let count = usize::from(language.u16(4, "the number of features")?);
    language.bytes(6, count * 2, "the feature indices")?;
    checker.spend(language, 6, count * 2)?;
    let mut kern = false;
    let mut indices = Vec::new();
    let mut named = Bits::new();
    let mut expanded = Bits::new();
    // The required feature first, then the others.
    for number in 0..=count {
        let (index, at) = if number == 0 {
            if required == 0xffff {
                continue;
            }
            (required, 2)
        } else {
            let at = 6 + (number - 1) * 2;
            (language.u16(at, "a feature index")?, at)
        };
        if index >= feature_count {
            return Err(language.error(
                at,
                ErrorKind::IndexOutOfRange {
                    what: "feature",
                    index,
                    count: feature_count,
                },
            ));
        }
        let record = 2 + usize::from(index) * 6;
        if features.tag(record, "a feature's tag")? != KERN {
            continue;
        }
        kern = true;
        let offset = features.u16(record + 4, "a feature's offset")?;
        let feature = features.from(usize::from(offset), "a feature")?;
        if !expanded.insert(offset) {
            continue;
        }
        let lookups = usize::from(feature.u16(2, "the number of lookups")?);
        feature.bytes(4, lookups * 2, "the lookup indices")?;
        checker.spend(feature, 4, lookups * 2)?;
        for number in 0..lookups {
            let at = 4 + number * 2;
            let lookup = feature.u16(at, "a lookup index")?;
            if named.insert(lookup) {
                indices.push((lookup, within(table, feature.absolute(at))));
            }
        }
    }
    indices.sort_unstable_by_key(|&(index, _)| index);
    Ok(kern.then_some(indices))
}

/// Checks the structures the lookups read, each once, within a budget of
/// the table's length in bytes.
struct Checker {
    /// How many more bytes the checks may read.
    left: usize,
    /// The table's length.
    length: usize,
    coverages: BTreeMap<usize, Coverage>,
    classes: BTreeMap<usize, ClassDef>,
    /// The table's start, which `pair_sets` counts from.
    start: usize,
    /// For each byte of the table, the record size a pair set starting
    /// there was checked with, or 0: a byte a byte of the table, allocated
    /// when the first pair set is checked. (A set of what was checked could
    /// hold an entry for every two bytes, several times the table.) A pair
    /// set met again with another record size, which no font has reason to
    /// do, is checked again, and charged again.
    pair_sets: Vec<u8>,
    /// Each subtable checked, by its start: its index in `kept`.
    positions: BTreeMap<usize, u32>,
    /// Each subtable checked, once.
    kept: Vec<PairPos>,
}

impl Checker {
    /// A checker of `table`'s structures, with a budget of its length.
    fn new(table: Span<'_>) -> Self {
        Self {
            left: table.len(),
            length: table.len(),
            coverages: BTreeMap::new(),
            classes: BTreeMap::new(),
            start: table.start(),
            pair_sets: Vec::new(),
            positions: BTreeMap::new(),
            kept: Vec::new(),
        }
    }

    /// Counts `bytes` read at `at` in `span` against the budget.
    fn spend(&mut self, span: Span<'_>, at: usize, bytes: usize) -> Result<(), FontError> {
        match self.left.checked_sub(bytes) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => Err(span.error(at, ErrorKind::OverlappingStructures)),
        }
    }

    /// Checks a pair adjustment subtable, once: its index in `kept`.
    fn pair_pos(&mut self, subtable: Span<'_>) -> Result<u32, FontError> {
        if let Some(&position) = self.positions.get(&subtable.start()) {
            return Ok(position);
        }
        let format = subtable.u16(0, "the subtable's format")?;
        if format != 1 && format != 2 {
            return Err(subtable.error(
                0,
                ErrorKind::BadFormat {
                    what: "a pair adjustment subtable",
                    found: format,
                },
            ));
        }
        let coverage_at = usize::from(subtable.u16(2, "the coverage's offset")?);
        let coverage = self.coverage(subtable.from(coverage_at, "a coverage table")?)?;
        let value1 = subtable.u16(4, "the first value format")?;
        let value2 = subtable.u16(6, "the second value format")?;
        let values = value_size(value1) + value_size(value2);
        let at = subtable.start();
        let checked = if format == 1 {
            let sets = subtable.u16(8, "the number of pair sets")?;
            let offsets = usize::from(sets) * 2;
            subtable.bytes(10, offsets, "the pair sets' offsets")?;
            self.spend(subtable, 10, offsets)?;
            for number in 0..usize::from(sets) {
                let offset = subtable.u16(10 + number * 2, "a pair set's offset")?;
                let set = subtable.from(usize::from(offset), "a pair set")?;
                self.pair_set(set, 2 + values)?;
            }
            PairPos::Glyphs {
                at,
                coverage,
                value1,
                value2,
                sets,
            }
        } else {
            let class1_at = usize::from(subtable.u16(8, "the first class definition's offset")?);
            let class2_at = usize::from(subtable.u16(10, "the second class definition's offset")?);
            let class1_count = subtable.u16(12, "the number of first classes")?;
            let class2_count = subtable.u16(14, "the number of second classes")?;
            let records = usize::from(class1_count)
                .checked_mul(usize::from(class2_count))
                .and_then(|records| records.checked_mul(values))
                .unwrap_or(usize::MAX);
            subtable.bytes(16, records, "the class records")?;
            let class1 = self.class_def(subtable.from(class1_at, "a class definition")?)?;
            let class2 = self.class_def(subtable.from(class2_at, "a class definition")?)?;
            PairPos::Classes {
                at,
                coverage,
                value1,
                value2,
                class1,
                class2,
                class1_count,
                class2_count,
            }
        };
        // Fewer than the table's bytes, so within `u32`.
        let position = u32::try_from(self.kept.len()).unwrap_or(u32::MAX);
        self.kept.push(checked);
        self.positions.insert(at, position);
        Ok(position)
    }

    /// Checks a pair set of records `record` bytes long: inside the table,
    /// and sorted by their second glyph.
    fn pair_set(&mut self, set: Span<'_>, record: usize) -> Result<(), FontError> {
        // A record is at most 2 + 2 × 16 bytes.
        let size = u8::try_from(record).unwrap_or(u8::MAX);
        if self.pair_sets.is_empty() {
            self.pair_sets = vec![0; self.length];
        }
        let at = set.start().saturating_sub(self.start);
        if let Some(seen) = self.pair_sets.get_mut(at) {
            if *seen == size {
                return Ok(());
            }
            *seen = size;
        }
        let count = usize::from(set.u16(0, "the number of pairs")?);
        let bytes = count * record;
        set.bytes(2, bytes, "a pair set's records")?;
        self.spend(set, 2, bytes)?;
        let mut previous = None;
        for index in 0..count {
            let at = 2 + index * record;
            let second = set.u16(at, "a pair's second glyph")?;
            if previous.is_some_and(|previous| second <= previous) {
                return Err(set.error(
                    at,
                    ErrorKind::NotSorted {
                        what: "second glyphs of a pair set",
                    },
                ));
            }
            previous = Some(second);
        }
        Ok(())
    }

    /// Checks a coverage table.
    fn coverage(&mut self, table: Span<'_>) -> Result<Coverage, FontError> {
        if let Some(&checked) = self.coverages.get(&table.start()) {
            return Ok(checked);
        }
        let format = table.u16(0, "the coverage's format")?;
        let count = table.u16(2, "the coverage's count")?;
        let checked = match format {
            1 => {
                let bytes = usize::from(count) * 2;
                table.bytes(4, bytes, "the coverage's glyphs")?;
                self.spend(table, 4, bytes)?;
                let mut previous = None;
                for index in 0..usize::from(count) {
                    let at = 4 + index * 2;
                    let glyph = table.u16(at, "a covered glyph")?;
                    if previous.is_some_and(|previous| glyph <= previous) {
                        return Err(table.error(
                            at,
                            ErrorKind::NotSorted {
                                what: "glyphs of a coverage table",
                            },
                        ));
                    }
                    previous = Some(glyph);
                }
                Coverage {
                    at: table.start(),
                    ranges: false,
                    count,
                }
            }
            2 => {
                self.ranges(
                    table,
                    count,
                    "a coverage table",
                    "ranges of a coverage table",
                )?;
                Coverage {
                    at: table.start(),
                    ranges: true,
                    count,
                }
            }
            found => {
                return Err(table.error(
                    0,
                    ErrorKind::BadFormat {
                        what: "a coverage table",
                        found,
                    },
                ));
            }
        };
        self.coverages.insert(table.start(), checked);
        Ok(checked)
    }

    /// Checks a class definition.
    fn class_def(&mut self, table: Span<'_>) -> Result<ClassDef, FontError> {
        if let Some(&checked) = self.classes.get(&table.start()) {
            return Ok(checked);
        }
        let format = table.u16(0, "the class definition's format")?;
        let checked = match format {
            1 => {
                let first = table.u16(2, "the first glyph")?;
                let count = table.u16(4, "the number of glyphs")?;
                let bytes = usize::from(count) * 2;
                table.bytes(6, bytes, "the glyphs' classes")?;
                self.spend(table, 6, bytes)?;
                ClassDef::List {
                    at: table.start(),
                    first,
                    count,
                }
            }
            2 => {
                let count = table.u16(2, "the number of ranges")?;
                self.ranges(
                    table,
                    count,
                    "a class definition",
                    "ranges of a class definition",
                )?;
                ClassDef::Ranges {
                    at: table.start(),
                    count,
                }
            }
            found => {
                return Err(table.error(
                    0,
                    ErrorKind::BadFormat {
                        what: "a class definition",
                        found,
                    },
                ));
            }
        };
        self.classes.insert(table.start(), checked);
        Ok(checked)
    }

    /// Checks `count` ranges of 6 bytes from byte 4 of `table` (a format 2
    /// coverage table or class definition): each starts no later than it
    /// ends, and after the one before ends.
    fn ranges(
        &mut self,
        table: Span<'_>,
        count: u16,
        part_of: &'static str,
        ranges: &'static str,
    ) -> Result<(), FontError> {
        let bytes = usize::from(count) * 6;
        table.bytes(4, bytes, "the ranges")?;
        self.spend(table, 4, bytes)?;
        let mut previous = None;
        for index in 0..usize::from(count) {
            let at = 4 + index * 6;
            let first = table.u16(at, "a range's first glyph")?;
            let last = table.u16(at + 2, "a range's last glyph")?;
            if last < first {
                return Err(table.error(at, ErrorKind::BackwardRange { what: part_of }));
            }
            if previous.is_some_and(|previous| first <= previous) {
                return Err(table.error(at, ErrorKind::NotSorted { what: ranges }));
            }
            previous = Some(last);
        }
        Ok(())
    }
}

impl PairPos {
    /// The first glyph's `XAdvance` for the pair, if the subtable applies.
    fn apply(&self, data: &[u8], left: GlyphId, right: GlyphId) -> Option<i16> {
        match *self {
            Self::Glyphs {
                at,
                coverage,
                value1,
                value2,
                sets,
            } => {
                let index = coverage.index(data, left)?;
                if index >= u32::from(sets) {
                    return None;
                }
                let offset = be16(data, at + 10 + index as usize * 2)?;
                let set = at + usize::from(offset);
                let count = usize::from(be16(data, set)?);
                let record = 2 + value_size(value1) + value_size(value2);
                let (mut low, mut high) = (0, count);
                while low < high {
                    let middle = low + (high - low) / 2;
                    let pair = set + 2 + middle * record;
                    let second = be16(data, pair)?;
                    if second < right.0 {
                        low = middle + 1;
                    } else if second > right.0 {
                        high = middle;
                    } else {
                        return x_advance(data, value1, pair + 2);
                    }
                }
                None
            }
            Self::Classes {
                at,
                coverage,
                value1,
                value2,
                class1,
                class2,
                class1_count,
                class2_count,
            } => {
                coverage.index(data, left)?;
                let first = class1.class(data, left);
                let second = class2.class(data, right);
                // A second glyph in class 0 is not kerned by this subtable,
                // as HarfBuzz has it (the specification's class 0 records
                // are "no contexts"): the lookup tries its next one. A
                // first glyph in class 0, being covered, is.
                if second == 0 || first >= class1_count || second >= class2_count {
                    return None;
                }
                let index = usize::from(first) * usize::from(class2_count) + usize::from(second);
                let values = value_size(value1) + value_size(value2);
                x_advance(data, value1, at + 16 + index * values)
            }
        }
    }
}

/// The `XAdvance` of the value record at `at` of format `format`: 0 if it
/// has none.
fn x_advance(data: &[u8], format: u16, at: usize) -> Option<i16> {
    if format & X_ADVANCE == 0 {
        return Some(0);
    }
    let before = value_size(format & (X_ADVANCE - 1));
    be16_signed(data, at + before)
}

impl Coverage {
    /// `glyph`'s coverage index, if it is covered.
    fn index(&self, data: &[u8], glyph: GlyphId) -> Option<u32> {
        let count = usize::from(self.count);
        let entries = self.at + 4;
        if !self.ranges {
            let (mut low, mut high) = (0, count);
            while low < high {
                let middle = low + (high - low) / 2;
                let found = be16(data, entries + middle * 2)?;
                if found < glyph.0 {
                    low = middle + 1;
                } else if found > glyph.0 {
                    high = middle;
                } else {
                    return u32::try_from(middle).ok();
                }
            }
            return None;
        }
        let range = find_range(data, entries, count, glyph)?;
        let first = be16(data, range)?;
        let start_index = be16(data, range + 4)?;
        Some(u32::from(start_index) + u32::from(glyph.0 - first))
    }
}

impl ClassDef {
    /// `glyph`'s class: 0 for a glyph not listed.
    fn class(&self, data: &[u8], glyph: GlyphId) -> u16 {
        match *self {
            Self::List { at, first, count } => {
                let Some(index) = glyph.0.checked_sub(first).filter(|&index| index < count) else {
                    return 0;
                };
                be16(data, at + 6 + usize::from(index) * 2).unwrap_or(0)
            }
            Self::Ranges { at, count } => find_range(data, at + 4, usize::from(count), glyph)
                .and_then(|range| be16(data, range + 4))
                .unwrap_or(0),
        }
    }
}

/// The absolute offset of the range of 6 bytes (first glyph, last glyph,
/// value), of the `count` at `entries`, that holds `glyph`.
fn find_range(data: &[u8], entries: usize, count: usize, glyph: GlyphId) -> Option<usize> {
    // The first range whose last glyph is at least `glyph`.
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if be16(data, entries + middle * 6 + 2)? < glyph.0 {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    let range = entries + low * 6;
    (low < count && be16(data, range)? <= glyph.0).then_some(range)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_are_kept_from_the_table_s_start_wherever_it_is() {
        // A table past 4 GiB in the file: its offsets still fit, and come
        // back as they were. (Absolute ones, kept as `u32`, would all have
        // been u32::MAX.)
        let start = 0x1_0000_0010;
        assert_eq!(within(start, start + 0x20), 0x20);
        assert_eq!(within(start, start + 131_070), 131_070);
        assert_eq!(into_table(within(start, start + 262_000)), 262_000);
        // One that does not fit reads past the table's end.
        assert_eq!(within(0, 1 << 40), u32::MAX);
        assert_eq!(within(start, 0), 0);
    }

    #[test]
    fn what_is_kept_is_small() {
        // What `Limits::max_kerning_subtables` documents: a subtable kept
        // takes at most 64 bytes, an entry of a lookup 4, and a lookup 32
        // besides.
        assert!(size_of::<PairPos>() <= 64, "{}", size_of::<PairPos>());
        assert!(size_of::<Lookup>() <= 32, "{}", size_of::<Lookup>());
    }

    #[test]
    fn value_records_take_two_bytes_a_field() {
        assert_eq!(value_size(0), 0);
        assert_eq!(value_size(0x0004), 2);
        assert_eq!(value_size(0x00ff), 16);
        // Reserved bits are ignored.
        assert_eq!(value_size(0xff04), 2);
        // XAdvance comes after XPlacement and YPlacement.
        let data = [0, 1, 0, 2, 0xff, 0xfd];
        assert_eq!(x_advance(&data, 0x0007, 0), Some(-3));
        assert_eq!(x_advance(&data, 0x0005, 0), Some(2));
        assert_eq!(x_advance(&data, 0x0004, 4), Some(-3));
        assert_eq!(x_advance(&data, 0x0003, 0), Some(0));
    }

    #[test]
    fn ranges_are_found_by_binary_search() {
        let mut data = Vec::new();
        for (first, last, value) in [(2u16, 4u16, 0u16), (10, 10, 3), (12, 20, 4)] {
            data.extend(first.to_be_bytes());
            data.extend(last.to_be_bytes());
            data.extend(value.to_be_bytes());
        }
        let find = |glyph| find_range(&data, 0, 3, GlyphId(glyph));
        assert_eq!(find(1), None);
        assert_eq!(find(2), Some(0));
        assert_eq!(find(4), Some(0));
        assert_eq!(find(5), None);
        assert_eq!(find(10), Some(6));
        assert_eq!(find(11), None);
        assert_eq!(find(20), Some(12));
        assert_eq!(find(21), None);
    }

    // `Gpos::read`, on tables built here as bytes.

    use crate::ttf::read::Place;

    /// Where the tests put `GPOS` in the file: after other bytes, so that an
    /// error's offset is the file's, and before more, so that a read past
    /// the table's end fails though the file goes on.
    const AT: usize = 100;

    /// What a [`Gpos`] keeps, comparable: the start of each subtable kept,
    /// from the table's start, in the order they were checked; each lookup's
    /// subtables, as indices into those, and how many times it applies; and
    /// the kerning of glyphs 1 and 2.
    #[derive(Debug, PartialEq)]
    struct Kept {
        subtables: Vec<usize>,
        lookups: Vec<(Vec<u32>, i64)>,
        kerning: i32,
    }

    /// Reads `table` as `GPOS`, at [`AT`] in a file that goes on after it,
    /// keeping at most `limit` entries: what it kept.
    fn read(table: &[u8], limit: usize) -> Result<Option<Kept>, FontError> {
        let mut file: Vec<u8> = vec![0xee; AT];
        file.extend(table);
        file.extend([0xee; 64]);
        let span = Span::new(&file, AT, AT + table.len(), Place::Table(Some(Tag::GPOS)));
        let gpos = Gpos::read(span, limit)?;
        Ok(gpos.map(|gpos| Kept {
            subtables: gpos
                .subtables
                .iter()
                .map(|subtable| match *subtable {
                    PairPos::Glyphs { at, .. } | PairPos::Classes { at, .. } => at - AT,
                })
                .collect(),
            lookups: gpos
                .lookups
                .iter()
                .map(|lookup| (lookup.subtables.clone(), lookup.times))
                .collect(),
            kerning: gpos.kerning(&file, GlyphId(1), GlyphId(2)),
        }))
    }

    /// What a table that keeps nothing gives.
    const NOTHING: Kept = Kept {
        subtables: Vec::new(),
        lookups: Vec::new(),
        kerning: 0,
    };

    /// The error `read` gives `at` bytes into the table.
    fn error(at: usize, kind: ErrorKind) -> FontError {
        FontError::Ttf {
            table: Some(Tag::GPOS),
            offset: AT + at,
            kind,
        }
    }

    /// The error for a table that ends before `expected`, `at` bytes into
    /// it.
    fn cut(at: usize, expected: &'static str) -> FontError {
        error(at, ErrorKind::UnexpectedEnd { expected })
    }

    /// The error for a lookup index past the lookup list, `at` bytes into
    /// the table.
    fn no_lookup(at: usize, index: u16, count: u16) -> FontError {
        error(
            at,
            ErrorKind::IndexOutOfRange {
                what: "lookup",
                index,
                count,
            },
        )
    }

    /// `value` as a `u16`: test data is that small.
    fn small(value: usize) -> u16 {
        u16::try_from(value).expect("test data is small")
    }

    /// `values`, big-endian.
    fn words(values: &[u16]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    }

    /// The `u16` at `at` of `table`.
    fn word(table: &[u8], at: usize) -> usize {
        usize::from(u16::from_be_bytes([table[at], table[at + 1]]))
    }

    /// Writes `value` at `at` of `table`.
    fn patch(table: &mut [u8], at: usize, value: u16) {
        table[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }

    /// A `GPOS` table of version 1.0 whose script `latn` has a default
    /// language system (at 22) naming each of `features` (a tag and its
    /// lookup indices) in order, then the feature list (at 28 + 2 × the
    /// number of features), then `lookups`, the lookup list's bytes as they
    /// are (at the offset in word 8).
    fn gpos(features: &[(&[u8; 4], &[u16])], lookups: &[u8]) -> Vec<u8> {
        let feature_list = 28 + 2 * features.len();
        let mut list = words(&[small(features.len())]);
        let mut tables = Vec::new();
        for (tag, indices) in features {
            list.extend(*tag);
            list.extend(words(&[small(2 + 6 * features.len() + tables.len())]));
            tables.extend(words(&[0, small(indices.len())]));
            tables.extend(words(indices));
        }
        list.extend(tables);
        let lookup_list = feature_list + list.len();
        let mut out = words(&[1, 0, 10, small(feature_list), small(lookup_list)]);
        // The script list at 10, latn's script at 18 and its language
        // system at 22, which names no required feature.
        out.extend(words(&[1]));
        out.extend(*b"latn");
        out.extend(words(&[8, 4, 0, 0, 0xffff, small(features.len())]));
        out.extend(words(&(0..small(features.len())).collect::<Vec<_>>()));
        assert_eq!(out.len(), feature_list);
        out.extend(list);
        out.extend(lookups);
        out
    }

    /// A `GPOS` table whose one feature, `kern`, names `indices`.
    fn kern(indices: &[u16], lookups: &[u8]) -> Vec<u8> {
        gpos(&[(b"kern", indices)], lookups)
    }

    /// Where the lookup list of a table [`gpos`] built starts.
    fn lookup_list_at(table: &[u8]) -> usize {
        word(table, 8)
    }

    /// Where the first lookup index of the first feature of a table
    /// [`gpos`] built is.
    fn first_index_at(table: &[u8]) -> usize {
        let features = word(table, 6);
        features + word(table, features + 6) + 4
    }

    /// A lookup list of `lookups`, each a type and its subtables' bytes,
    /// which follow its offsets.
    fn lookup_list(lookups: &[(u16, &[&[u8]])]) -> Vec<u8> {
        let mut out = words(&[small(lookups.len())]);
        let mut body = Vec::new();
        for (kind, subtables) in lookups {
            out.extend(words(&[small(2 + 2 * lookups.len() + body.len())]));
            body.extend(words(&[*kind, 0, small(subtables.len())]));
            let mut offset = 6 + 2 * subtables.len();
            for subtable in *subtables {
                body.extend(words(&[small(offset)]));
                offset += subtable.len();
            }
            for subtable in *subtables {
                body.extend(*subtable);
            }
        }
        out.extend(body);
        out
    }

    /// A pair adjustment subtable of format 1, 24 bytes, that kerns glyphs
    /// 1 and 2 by -10: its header, the coverage of glyph 1 at 12, and the
    /// pair set at 18.
    fn pairs() -> Vec<u8> {
        words(&[1, 12, 0x0004, 0, 1, 18, 1, 1, 1, 1, 2, 0xfff6])
    }

    /// A table whose kern feature names lookup 0, a lookup of one pair
    /// adjustment subtable, 12 bytes into the lookup list.
    fn one_subtable() -> Vec<u8> {
        kern(&[0], &lookup_list(&[(2, &[&pairs()])]))
    }

    #[test]
    fn read_keeps_a_kern_feature_s_one_subtable() {
        let table = one_subtable();
        let list = lookup_list_at(&table);
        assert_eq!(
            read(&table, 512),
            Ok(Some(Kept {
                subtables: vec![list + 12],
                lookups: vec![(vec![0], 1)],
                kerning: -10,
            }))
        );
    }

    #[test]
    fn read_refuses_a_header_cut_short_at_the_field_it_needs() {
        // A read that starts past the end is reported at the end; the minor
        // version is never read.
        let header = words(&[1, 0, 10, 10, 10]);
        let cases = [
            (0, 0, "the major version"),
            (1, 0, "the major version"),
            (2, 2, "the script list's offset"),
            (3, 3, "the script list's offset"),
            (4, 4, "the script list's offset"),
            (5, 4, "the script list's offset"),
            (6, 6, "the feature list's offset"),
            (7, 6, "the feature list's offset"),
            (8, 8, "the lookup list's offset"),
            (9, 8, "the lookup list's offset"),
        ];
        for (len, at, expected) in cases {
            assert_eq!(read(&header[..len], 512), Err(cut(at, expected)), "{len}");
        }
    }

    #[test]
    fn read_reads_the_whole_header_before_the_script_list() {
        // The script list at 2 is the minor version, 0: no scripts. With
        // the lookup list's offset the table has no language system; cut
        // before it, the header is refused.
        assert_eq!(read(&words(&[1, 0, 2, 0, 0]), 512), Ok(None));
        assert_eq!(
            read(&words(&[1, 0, 2, 0]), 512),
            Err(cut(8, "the lookup list's offset"))
        );
    }

    #[test]
    fn read_refuses_a_major_version_other_than_1_before_the_rest_of_the_header() {
        for major in [0, 2, 0xffff] {
            assert_eq!(
                read(&words(&[major]), 512),
                Err(error(
                    0,
                    ErrorKind::BadVersion {
                        found: u32::from(major),
                    },
                )),
                "{major}"
            );
        }
    }

    #[test]
    fn read_ignores_the_minor_version() {
        let expected = read(&one_subtable(), 512);
        assert!(matches!(expected, Ok(Some(_))), "{expected:?}");
        for minor in [1, 0xffff] {
            let mut table = one_subtable();
            patch(&mut table, 2, minor);
            assert_eq!(read(&table, 512), expected, "{minor}");
        }
    }

    #[test]
    fn read_refuses_a_script_list_past_the_end() {
        // At the end: an empty list, which has no count.
        assert_eq!(
            read(&words(&[1, 0, 10, 0, 0]), 512),
            Err(cut(10, "the number of scripts"))
        );
        for scripts in [11, 0xffff] {
            assert_eq!(
                read(&words(&[1, 0, scripts, 0, 0]), 512),
                Err(cut(10, "the script list")),
                "{scripts}"
            );
        }
    }

    #[test]
    fn no_language_system_is_none_before_the_feature_and_lookup_lists_are_read() {
        // No script, then a script with no default language system; the
        // feature and lookup lists are past the end.
        let no_script = words(&[1, 0, 10, 0xffff, 0xffff, 0]);
        assert_eq!(read(&no_script, 512), Ok(None));
        let mut no_default = words(&[1, 0, 10, 0xffff, 0xffff, 1]);
        no_default.extend(*b"latn");
        no_default.extend(words(&[8, 0, 0]));
        assert_eq!(read(&no_default, 512), Ok(None));
    }

    #[test]
    fn read_refuses_a_feature_list_past_the_end() {
        let table = one_subtable();
        let end = table.len();
        for features in [end + 1, 0xffff] {
            let mut bad = table.clone();
            patch(&mut bad, 6, small(features));
            assert_eq!(read(&bad, 512), Err(cut(end, "the feature list")));
        }
        // At the end: an empty list, which has no count.
        let mut empty = table;
        patch(&mut empty, 6, small(end));
        assert_eq!(read(&empty, 512), Err(cut(end, "the number of features")));
    }

    #[test]
    fn no_kern_feature_is_none_before_the_lookup_list_is_read() {
        let mut table = gpos(&[(b"mark", &[0])], &[]);
        patch(&mut table, 8, 0xffff);
        assert_eq!(read(&table, 512), Ok(None));
    }

    #[test]
    fn read_refuses_a_lookup_list_past_the_end_or_cut_short() {
        // The kern feature names no lookup: the list is checked all the
        // same.
        let none = kern(&[], &[]);
        let list = lookup_list_at(&none);
        assert_eq!(list, none.len());
        assert_eq!(read(&none, 512), Err(cut(list, "the number of lookups")));
        let mut past = none.clone();
        patch(&mut past, 8, small(list + 1));
        assert_eq!(read(&past, 512), Err(cut(list, "the lookup list")));
        for offsets in [words(&[1]), words(&[2, 6])] {
            assert_eq!(
                read(&kern(&[], &offsets), 512),
                Err(cut(list + 2, "the lookups' offsets")),
                "{offsets:?}"
            );
        }
    }

    #[test]
    fn a_kern_feature_of_no_lookups_is_some_and_keeps_nothing() {
        assert_eq!(read(&kern(&[], &words(&[0])), 512), Ok(Some(NOTHING)));
    }

    #[test]
    fn only_the_lookups_a_kern_feature_names_are_read() {
        // The kern feature names no lookup: lookup 0, whose subtable is
        // inside the table and kerns, is not read.
        let list = lookup_list(&[(2, &[&pairs()])]);
        assert_eq!(read(&kern(&[], &list), 512), Ok(Some(NOTHING)));
        // The kern feature names lookup 1 only. Lookup 0 is unnamed, and its
        // subtable is past the end.
        let mut list = words(&[2, 6, 14, 2, 0, 1, 0xffff, 2, 0, 1, 8]);
        list.extend(pairs());
        let table = kern(&[1], &list);
        assert_eq!(
            read(&table, 512),
            Ok(Some(Kept {
                subtables: vec![lookup_list_at(&table) + 22],
                lookups: vec![(vec![0], 1)],
                kerning: -10,
            }))
        );
    }

    #[test]
    fn a_lookup_index_past_the_list_is_refused_where_it_was_found() {
        let empty = kern(&[0], &words(&[0]));
        assert_eq!(
            read(&empty, 512),
            Err(no_lookup(first_index_at(&empty), 0, 0))
        );
        // The indices are checked in ascending order: 2, the second named,
        // is the first past the list.
        let table = kern(&[3, 2, 0], &lookup_list(&[(2, &[&pairs()])]));
        assert_eq!(
            read(&table, 512),
            Err(no_lookup(first_index_at(&table) + 2, 2, 1))
        );
    }

    #[test]
    fn every_lookup_index_and_offset_is_checked_before_any_lookup_is_read() {
        // Lookup 0 holds only its type, at the table's end.
        let list = words(&[1, 4, 2]);
        let alone = kern(&[0], &list);
        assert_eq!(
            read(&alone, 512),
            Err(cut(alone.len(), "the number of subtables"))
        );
        let with_index = kern(&[0, 1], &list);
        assert_eq!(
            read(&with_index, 512),
            Err(no_lookup(first_index_at(&with_index) + 2, 1, 1))
        );
        // And lookup 1's offset is past the list's end.
        let list = words(&[2, 6, 0xff, 2]);
        let alone = kern(&[0], &list);
        assert_eq!(
            read(&alone, 512),
            Err(cut(alone.len(), "the number of subtables"))
        );
        let with_offset = kern(&[0, 1], &list);
        assert_eq!(
            read(&with_offset, 512),
            Err(cut(with_offset.len(), "a lookup"))
        );
    }

    #[test]
    fn read_refuses_a_lookup_at_or_past_the_list_s_end() {
        let past = kern(&[0], &words(&[1, 0xffff]));
        assert_eq!(read(&past, 512), Err(cut(past.len(), "a lookup")));
        let at_end = kern(&[0], &words(&[1, 4]));
        assert_eq!(
            read(&at_end, 512),
            Err(cut(at_end.len(), "the lookup's type"))
        );
    }

    #[test]
    fn a_lookup_is_read_to_its_subtables_offsets_whatever_its_type() {
        for kind in [1, 2, 9, 0xffff] {
            let no_count = kern(&[0], &words(&[1, 4, kind, 0]));
            assert_eq!(
                read(&no_count, 512),
                Err(cut(no_count.len(), "the number of subtables")),
                "{kind}"
            );
            // Two subtables, one offset: at the lookup's 6, 10 into the list.
            let one_offset = kern(&[0], &words(&[1, 4, kind, 0, 2, 10]));
            assert_eq!(
                read(&one_offset, 512),
                Err(cut(
                    lookup_list_at(&one_offset) + 10,
                    "the subtables' offsets"
                )),
                "{kind}"
            );
        }
    }

    #[test]
    fn a_lookup_of_another_type_is_skipped_unread_and_not_kept() {
        // Its one subtable's offset is past the end.
        for kind in [0, 1, 3, 8, 10, 0xffff] {
            let table = kern(&[0], &words(&[1, 4, kind, 0, 1, 0xffff]));
            assert_eq!(read(&table, 512), Ok(Some(NOTHING)), "{kind}");
        }
    }

    #[test]
    fn read_refuses_a_subtable_at_or_past_the_lookup_s_end() {
        for (kind, empty) in [(2, "the subtable's format"), (9, "the extension's format")] {
            let past = kern(&[0], &words(&[1, 4, kind, 0, 1, 0xffff]));
            assert_eq!(
                read(&past, 512),
                Err(cut(past.len(), "a subtable")),
                "{kind}"
            );
            // The lookup is 8 bytes: a subtable at 8 is empty.
            let at_end = kern(&[0], &words(&[1, 4, kind, 0, 1, 8]));
            assert_eq!(read(&at_end, 512), Err(cut(at_end.len(), empty)), "{kind}");
        }
    }

    /// A table whose kern feature names a lookup of type 9 of one subtable,
    /// `extension`, 12 bytes into the lookup list.
    fn extension_lookup(extension: &[u8]) -> Vec<u8> {
        let mut list = words(&[1, 4, 9, 0, 1, 8]);
        list.extend(extension);
        kern(&[0], &list)
    }

    #[test]
    fn read_refuses_an_extension_cut_short_at_the_field_it_needs() {
        let whole = words(&[1, 2, 0, 8]);
        let extension = lookup_list_at(&extension_lookup(&whole)) + 12;
        let cases = [
            (0, 0, "the extension's format"),
            (1, 0, "the extension's format"),
            (2, 2, "the extension's lookup type"),
            (3, 2, "the extension's lookup type"),
            (4, 4, "the extension's offset"),
            (5, 4, "the extension's offset"),
            (6, 4, "the extension's offset"),
            (7, 4, "the extension's offset"),
            // Whole, it wraps an empty subtable at the end.
            (8, 8, "the subtable's format"),
        ];
        for (len, at, expected) in cases {
            assert_eq!(
                read(&extension_lookup(&whole[..len]), 512),
                Err(cut(extension + at, expected)),
                "{len}"
            );
        }
    }

    #[test]
    fn read_refuses_an_extended_subtable_past_the_end() {
        for (high, low) in [(0, 9), (0xffff, 0xffff)] {
            let table = extension_lookup(&words(&[1, 2, high, low]));
            assert_eq!(
                read(&table, 512),
                Err(cut(table.len(), "the extended subtable")),
                "{high:#x} {low:#x}"
            );
        }
    }

    #[test]
    fn an_extension_s_format_is_checked_before_its_type() {
        for format in [0, 2] {
            let table = extension_lookup(&words(&[format, 1, 0, 8]));
            assert_eq!(
                read(&table, 512),
                Err(error(
                    lookup_list_at(&table) + 12,
                    ErrorKind::BadFormat {
                        what: "an extension subtable",
                        found: format,
                    },
                )),
                "{format}"
            );
        }
    }

    #[test]
    fn an_extension_of_another_type_is_skipped_before_its_offset_is_read() {
        assert_eq!(
            read(&extension_lookup(&words(&[1, 1])), 512),
            Ok(Some(NOTHING))
        );
    }

    #[test]
    fn an_extension_s_offset_is_from_the_extension() {
        let mut extension = words(&[1, 2, 0, 8]);
        extension.extend(pairs());
        let table = extension_lookup(&extension);
        assert_eq!(
            read(&table, 512),
            Ok(Some(Kept {
                subtables: vec![lookup_list_at(&table) + 20],
                lookups: vec![(vec![0], 1)],
                kerning: -10,
            }))
        );
    }

    #[test]
    fn extensions_that_wrap_one_subtable_keep_one_entry() {
        // Two extensions, at 10 and 18 into the lookup, both wrap the
        // subtable at 26.
        let mut list = words(&[1, 4, 9, 0, 2, 10, 18, 1, 2, 0, 16, 1, 2, 0, 8]);
        list.extend(pairs());
        let table = kern(&[0], &list);
        assert_eq!(
            read(&table, 1),
            Ok(Some(Kept {
                subtables: vec![lookup_list_at(&table) + 30],
                lookups: vec![(vec![0], 1)],
                kerning: -10,
            }))
        );
    }

    #[test]
    fn an_extension_of_another_type_is_not_counted() {
        // The first extension wraps type 1; the second the subtable at 26.
        let mut list = words(&[1, 4, 9, 0, 2, 10, 18, 1, 1, 0, 0, 1, 2, 0, 8]);
        list.extend(pairs());
        let table = kern(&[0], &list);
        let list = lookup_list_at(&table);
        assert_eq!(
            read(&table, 1),
            Ok(Some(Kept {
                subtables: vec![list + 30],
                lookups: vec![(vec![0], 1)],
                kerning: -10,
            }))
        );
        // With a limit of 0, the second is the first past it: at its
        // offset, 8 into the lookup.
        assert_eq!(
            read(&table, 0),
            Err(error(
                list + 12,
                ErrorKind::TooManyKerningSubtables { limit: 0 }
            ))
        );
    }

    #[test]
    fn a_subtable_two_lookups_share_is_kept_once_and_counted_in_each() {
        // Lookups 0 and 1, at 6 and 14 into the list, each of the one
        // subtable at 22.
        let mut list = words(&[2, 6, 14, 2, 0, 1, 16, 2, 0, 1, 8]);
        list.extend(pairs());
        let table = kern(&[0, 1], &list);
        let list = lookup_list_at(&table);
        assert_eq!(
            read(&table, 2),
            Ok(Some(Kept {
                subtables: vec![list + 22],
                lookups: vec![(vec![0], 1), (vec![0], 1)],
                kerning: -20,
            }))
        );
        // Each limit refuses the first entry past it, at its offset in its
        // lookup.
        for (limit, at) in [(1, 14 + 6), (0, 6 + 6)] {
            assert_eq!(
                read(&table, limit),
                Err(error(
                    list + at,
                    ErrorKind::TooManyKerningSubtables { limit }
                )),
                "{limit}"
            );
        }
    }

    #[test]
    fn lookups_are_read_in_the_order_they_lie_in_the_table() {
        // Lookup 0 is at 14 into the list, of the subtable at 46; lookup 1
        // at 6, of the subtable at 22. Lookup 1 is read first.
        let mut list = words(&[2, 14, 6, 2, 0, 1, 16, 2, 0, 1, 32]);
        list.extend(pairs());
        list.extend(pairs());
        let table = kern(&[0, 1], &list);
        let list = lookup_list_at(&table);
        assert_eq!(
            read(&table, 2),
            Ok(Some(Kept {
                subtables: vec![list + 22, list + 46],
                lookups: vec![(vec![0], 1), (vec![1], 1)],
                kerning: -20,
            }))
        );
        // So lookup 0's subtable is the one past a limit of 1.
        assert_eq!(
            read(&table, 1),
            Err(error(
                list + 14 + 6,
                ErrorKind::TooManyKerningSubtables { limit: 1 }
            ))
        );
    }

    #[test]
    fn indices_that_lead_to_one_lookup_table_apply_it_as_many_times() {
        // Lookups 0 and 2 are the table at 8 into the list, of the subtable
        // at 24; lookup 1 is at 16, of the subtable at 48.
        let mut list = words(&[3, 8, 16, 8, 2, 0, 1, 16, 2, 0, 1, 32]);
        list.extend(pairs());
        list.extend(pairs());
        let table = kern(&[0, 1, 2], &list);
        let list = lookup_list_at(&table);
        assert_eq!(
            read(&table, 2),
            Ok(Some(Kept {
                subtables: vec![list + 24, list + 48],
                lookups: vec![(vec![0], 2), (vec![1], 1)],
                kerning: -30,
            }))
        );
        assert_eq!(
            read(&table, 1),
            Err(error(
                list + 16 + 6,
                ErrorKind::TooManyKerningSubtables { limit: 1 }
            ))
        );
    }

    #[test]
    fn a_lookup_whose_subtables_are_all_skipped_is_not_kept() {
        let list = lookup_list(&[(9, &[&words(&[1, 1, 0, 8])]), (2, &[&pairs()])]);
        let table = kern(&[0, 1], &list);
        // Lookup 0 is 16 bytes from 6 into the list; lookup 1's subtable
        // follows its 8 bytes.
        assert_eq!(
            read(&table, 512),
            Ok(Some(Kept {
                subtables: vec![lookup_list_at(&table) + 30],
                lookups: vec![(vec![0], 1)],
                kerning: -10,
            }))
        );
    }

    /// A table whose language system names feature 0, `kern`, `count`
    /// times, and whose kern feature shares the language system's count
    /// and indices, each naming lookup 0: so `4 × count` bytes are charged
    /// before lookup 0, of type `kind`, is read. The lookup has 10 subtable
    /// offsets, all to the same 8 bytes: an extension subtable that wraps a
    /// lookup of type 1. Of type 9, an extension, the lookup charges its
    /// offsets, 20 bytes, then skips each subtable, since it wraps no pair
    /// adjustment; of a type other than 2 or 9, the lookup is skipped and
    /// charges nothing. The table is `76 + 2 × count` bytes.
    fn charged(count: u16, kind: u16) -> Vec<u8> {
        let lookup_list = 38 + 2 * usize::from(count);
        let mut out = words(&[1, 0, 10, 18, small(lookup_list)]);
        out.extend(words(&[1]));
        out.extend(*b"DFLT");
        out.extend(words(&[18, 1]));
        out.extend(*b"kern");
        out.extend(words(&[16, 0]));
        // The script at 28, its language system at 32; the feature at 34
        // shares the language system's count and indices.
        out.extend(words(&[4, 0, 0, 0xffff, count]));
        out.extend(vec![0; 2 * usize::from(count)]);
        assert_eq!(out.len(), lookup_list);
        out.extend(words(&[1, 4, kind, 0, 10]));
        out.extend(words(&[26; 10]));
        out.extend(words(&[1, 1, 0, 8]));
        assert_eq!(out.len(), 76 + 2 * usize::from(count));
        out
    }

    #[test]
    fn a_lookup_s_subtable_offsets_are_charged_to_the_budget() {
        // At 28 the charges are exactly the table's length; at 29 the
        // lookup's offsets go past it, at the lookup's 6.
        assert_eq!(read(&charged(28, 9), 512), Ok(Some(NOTHING)));
        assert_eq!(
            read(&charged(29, 9), 512),
            Err(error(38 + 2 * 29 + 4 + 6, ErrorKind::OverlappingStructures))
        );
        // Every charge and both lengths above are even. With a byte added
        // at its end, the table at 29 is 135 bytes, one short of the
        // charges, 136: refused all the same, at the same place.
        let mut odd = charged(29, 9);
        odd.push(0);
        assert_eq!(
            read(&odd, 512),
            Err(error(38 + 2 * 29 + 4 + 6, ErrorKind::OverlappingStructures))
        );
        // A lookup of another type is not charged.
        assert_eq!(read(&charged(29, 1), 512), Ok(Some(NOTHING)));
    }
}
