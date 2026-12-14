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

//! The parser: a pattern's text to a [`Hir`], with its flags applied, its
//! capture groups numbered and named, and each [`Limits`] bound but
//! `max_size` checked (the compiler checks that one).
//!
//! The syntax is that of Rust's `regex` crate, with the differences
//! ADR-0084 lists. The parser keeps its open groups and classes on stacks
//! of its own, never the call stack, so a pattern nested too deeply is
//! refused with an error instead of overflowing the stack.
//!
//! The parser makes each distinct class once and shares it ([`Hir::Class`]
//! holds an `Rc`), and it counts the work of making classes against
//! [`Limits::max_size`] (`Budget`), so a pattern of 64 KiB can neither
//! make the same large class thousands of times nor build classes without
//! bound.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::class::Class;
use crate::error::{ErrorKind, RegexError};
use crate::hir::{Hir, Look};
use crate::limits::Limits;
use crate::regex::Options;
use crate::unicode;

/// A parsed pattern.
#[derive(Debug)]
pub(crate) struct Parsed {
    /// The pattern.
    pub(crate) hir: Hir,
    /// Each capture group's name, by its number; group 0, the whole match,
    /// has none.
    pub(crate) names: Vec<Option<String>>,
}

/// Parses `pattern` with `options` as its starting flags.
pub(crate) fn parse(pattern: &str, options: Options, limits: Limits) -> Result<Parsed, RegexError> {
    if pattern.len() > limits.max_pattern_bytes {
        return Err(error(0, ErrorKind::PatternTooLong));
    }
    let flags = Flags {
        case_insensitive: options.case_insensitive,
        multi_line: options.multi_line,
        dot_matches_new_line: options.dot_matches_new_line,
        swap_greed: options.swap_greed,
        ignore_whitespace: options.ignore_whitespace,
    };
    Parser {
        pattern,
        pos: 0,
        limits,
        flags,
        names: vec![None],
        named: HashSet::new(),
        groups: vec![Group::new(0, None, flags)],
        made: HashMap::new(),
        shared: HashSet::new(),
        budget: Budget {
            spent: 0,
            limit: limits.max_size,
        },
    }
    .parse()
}

fn error(offset: usize, kind: ErrorKind) -> RegexError {
    RegexError::Pattern { offset, kind }
}

/// What making the pattern's classes has cost so far, bounded by
/// [`Limits::max_size`]: 8 bytes, the size of a range, for each range an
/// operation on classes reads or writes. Every such operation takes time
/// that grows with those ranges, so the bound holds the time as well as
/// the memory.
#[derive(Debug)]
struct Budget {
    spent: usize,
    limit: usize,
}

impl Budget {
    /// Counts `ranges` more ranges read or written.
    fn charge(&mut self, ranges: usize) -> Result<(), RegexError> {
        self.spent = ranges
            .checked_mul(size_of::<(char, char)>())
            .and_then(|bytes| self.spent.checked_add(bytes))
            .filter(|&spent| spent <= self.limit)
            .ok_or(error(0, ErrorKind::TooLarge))?;
        Ok(())
    }
}

/// A class the parser makes from a name rather than from characters: it
/// is made once for each set of flags, and shared after that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Made {
    /// `\s`
    Space,
    /// `\w`
    Word,
    /// `\p{..}`, and `\d`, which is `\p{Nd}`
    Property(unicode::Property),
    /// `[:name:]`, by its place in [`ASCII_CLASSES`].
    Ascii(usize),
}

/// The flags in force at a place in the pattern.
#[derive(Clone, Copy, Debug)]
struct Flags {
    /// `i`
    case_insensitive: bool,
    /// `m`
    multi_line: bool,
    /// `s`
    dot_matches_new_line: bool,
    /// `U`
    swap_greed: bool,
    /// `x`
    ignore_whitespace: bool,
}

/// An open group, or the whole pattern at the bottom of the stack.
#[derive(Debug)]
struct Group {
    /// Where its `(` is.
    start: usize,
    /// Its number, if it captures.
    capture: Option<u32>,
    /// The flags to restore when it closes.
    outer: Flags,
    /// The alternatives before the last `|`.
    alternatives: Vec<Hir>,
    /// The items of the alternative being read, each with its depth.
    items: Vec<(Hir, usize)>,
    /// The deepest item's depth, over every alternative.
    depth: usize,
    /// Whether the last thing read is an item a repetition may follow.
    repeatable: bool,
}

impl Group {
    fn new(start: usize, capture: Option<u32>, outer: Flags) -> Self {
        Self {
            start,
            capture,
            outer,
            alternatives: Vec::new(),
            items: Vec::new(),
            depth: 0,
            repeatable: false,
        }
    }

    /// Ends the alternative being read. Its items' depths stay in the
    /// group's, even for an item [`Hir::concat`] leaves out: the limit is
    /// on how deeply the pattern nests as written.
    fn end_alternative(&mut self) {
        let items = std::mem::take(&mut self.items);
        self.alternatives
            .push(Hir::concat(items.into_iter().map(|(hir, _)| hir)));
        self.repeatable = false;
    }

    /// The group's contents and their depth.
    fn finish(mut self) -> (Hir, usize) {
        self.end_alternative();
        let hir = if self.alternatives.len() == 1 {
            self.alternatives.pop().unwrap_or(Hir::Empty)
        } else {
            Hir::Alternate(self.alternatives)
        };
        (hir, self.depth)
    }
}

/// What an escape stands for.
enum Escape {
    Char(char),
    Class(Rc<Class>),
    Look(Look),
}

/// One side of a range in a class, or a class of its own.
enum Primitive {
    Char(char),
    Class(Rc<Class>),
}

/// An item of a class.
enum Item {
    /// A character, `first == last`, or a range.
    Range(char, char),
    /// An escape that stands for a class.
    Class(Rc<Class>),
}

/// A set operation between the parts of a class.
#[derive(Clone, Copy, Debug)]
enum SetOp {
    /// `&&`
    Intersection,
    /// `--`
    Difference,
    /// `~~`
    SymmetricDifference,
}

impl SetOp {
    fn apply(self, mut left: Class, right: &Class) -> Class {
        match self {
            Self::Intersection => left.intersect(right),
            Self::Difference => left.difference(right),
            Self::SymmetricDifference => left.symmetric_difference(right),
        }
        left
    }
}

/// An open `[`.
#[derive(Debug)]
struct ClassFrame {
    /// Where its `[` is.
    start: usize,
    /// Whether it starts `[^`.
    negated: bool,
    /// The characters and ranges written in the operand being read.
    items: Vec<(char, char)>,
    /// The union of the classes in the operand being read: its escapes,
    /// ASCII classes and nested classes. Each is already folded when the
    /// class is, and a folded class folds to itself, so only `items` are
    /// folded at the end.
    classes: Class,
    /// The made classes already in `classes`, by address, so that one
    /// written again costs nothing.
    seen: HashSet<*const Class>,
    /// The operands before the last set operation, combined, and that
    /// operation.
    pending: Option<(Class, SetOp)>,
    /// Whether nothing has been read since the `[` or `[^`, where a `]` is
    /// a literal.
    fresh: bool,
}

impl ClassFrame {
    /// Adds `class` to the operand being read.
    fn add(&mut self, class: &Class, budget: &mut Budget) -> Result<(), RegexError> {
        budget.charge(self.classes.ranges().len() + class.ranges().len())?;
        self.classes.union(class);
        budget.charge(self.classes.ranges().len())?;
        self.fresh = false;
        Ok(())
    }

    /// Adds a made class to the operand being read, once however often it
    /// is written there.
    fn add_made(&mut self, class: &Rc<Class>, budget: &mut Budget) -> Result<(), RegexError> {
        self.fresh = false;
        if self.seen.insert(Rc::as_ptr(class)) {
            self.add(class, budget)?;
        }
        Ok(())
    }

    /// The operand being read: its characters, folded when `fold`, and its
    /// classes.
    fn operand(&mut self, fold: bool, budget: &mut Budget) -> Result<Class, RegexError> {
        let mut class = Class::from_ranges(std::mem::take(&mut self.items));
        if fold {
            budget.charge(class.fold_cost())?;
            class.fold_case();
            budget.charge(class.ranges().len())?;
        }
        let classes = std::mem::take(&mut self.classes);
        self.seen.clear();
        budget.charge(class.ranges().len() + classes.ranges().len())?;
        class.union(&classes);
        budget.charge(class.ranges().len())?;
        Ok(class)
    }

    /// Combines the operands read so far.
    fn combined(&mut self, fold: bool, budget: &mut Budget) -> Result<Class, RegexError> {
        let operand = self.operand(fold, budget)?;
        let Some((left, op)) = self.pending.take() else {
            return Ok(operand);
        };
        budget.charge(left.ranges().len() + operand.ranges().len())?;
        let combined = op.apply(left, &operand);
        budget.charge(combined.ranges().len())?;
        Ok(combined)
    }

    /// Starts the operand after `op`.
    fn operator(&mut self, op: SetOp, fold: bool, budget: &mut Budget) -> Result<(), RegexError> {
        let left = self.combined(fold, budget)?;
        self.pending = Some((left, op));
        self.fresh = false;
        Ok(())
    }

    /// The class, at its `]`.
    fn finish(mut self, fold: bool, budget: &mut Budget) -> Result<Class, RegexError> {
        let mut class = self.combined(fold, budget)?;
        if self.negated {
            class.negate();
            budget.charge(class.ranges().len())?;
        }
        Ok(class)
    }
}

/// The ASCII classes a bracket class may hold, as `[:alpha:]`.
const ASCII_CLASSES: [(&str, &[(char, char)]); 14] = [
    ("alnum", &[('0', '9'), ('A', 'Z'), ('a', 'z')]),
    ("alpha", &[('A', 'Z'), ('a', 'z')]),
    ("ascii", &[('\0', '\x7F')]),
    ("blank", &[('\t', '\t'), (' ', ' ')]),
    ("cntrl", &[('\0', '\x1F'), ('\x7F', '\x7F')]),
    ("digit", &[('0', '9')]),
    ("graph", &[('!', '~')]),
    ("lower", &[('a', 'z')]),
    ("print", &[(' ', '~')]),
    ("punct", &[('!', '/'), (':', '@'), ('[', '`'), ('{', '~')]),
    ("space", &[('\t', '\r'), (' ', ' ')]),
    ("upper", &[('A', 'Z')]),
    ("word", &[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')]),
    ("xdigit", &[('0', '9'), ('A', 'F'), ('a', 'f')]),
];

struct Parser<'p> {
    pattern: &'p str,
    /// The offset of the next character to read.
    pos: usize,
    limits: Limits,
    flags: Flags,
    /// Each capture group's name so far, by number.
    names: Vec<Option<String>>,
    /// The names in `names`, to find a duplicate without comparing a name
    /// with every other.
    named: HashSet<&'p str>,
    /// The open groups, the whole pattern first.
    groups: Vec<Group>,
    /// The classes made from names so far, by name and by the flags `i`
    /// and negation they were made with.
    made: HashMap<(Made, bool, bool), Rc<Class>>,
    /// Every distinct class the pattern uses, shared by each place that
    /// uses it.
    shared: HashSet<Rc<Class>>,
    budget: Budget,
}

impl<'p> Parser<'p> {
    fn parse(mut self) -> Result<Parsed, RegexError> {
        loop {
            self.skip_whitespace();
            let at = self.pos;
            let Some(c) = self.bump() else {
                break;
            };
            match c {
                '(' => self.open_group(at)?,
                ')' => self.close_group(at)?,
                '|' => self.group().end_alternative(),
                '*' => self.repeat(at, 0, None)?,
                '+' => self.repeat(at, 1, None)?,
                '?' => self.repeat(at, 0, Some(1))?,
                '{' => self.counted_repeat(at)?,
                '[' => {
                    let (class, depth) = self.class(at)?;
                    let class = self.share(class);
                    self.push(Hir::Class(class), depth);
                }
                '.' => {
                    let dot = self.dot()?;
                    self.push(Hir::Class(dot), 0);
                }
                '^' => {
                    let look = if self.flags.multi_line {
                        Look::StartLine
                    } else {
                        Look::Start
                    };
                    self.push(Hir::Look(look), 0);
                }
                '$' => {
                    let look = if self.flags.multi_line {
                        Look::EndLine
                    } else {
                        Look::End
                    };
                    self.push(Hir::Look(look), 0);
                }
                '\\' => match self.escape(at)? {
                    Escape::Char(c) => self.literal(c)?,
                    Escape::Class(class) => self.push(Hir::Class(class), 0),
                    Escape::Look(look) => self.push(Hir::Look(look), 0),
                },
                c => self.literal(c)?,
            }
        }
        if self.groups.len() > 1
            && let Some(open) = self.groups.last()
        {
            return Err(error(open.start, ErrorKind::GroupUnclosed));
        }
        let Some(top) = self.groups.pop() else {
            return Err(error(0, ErrorKind::GroupUnclosed));
        };
        let (hir, _) = top.finish();
        Ok(Parsed {
            hir,
            names: self.names,
        })
    }

    fn rest(&self) -> &'p str {
        self.pattern.get(self.pos..).unwrap_or("")
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// The character after the next.
    fn peek_second(&self) -> Option<char> {
        self.rest().chars().nth(1)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    /// Reads `c` if it is next.
    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.pos += c.len_utf8();
        }
        found
    }

    /// With the `x` flag, skips white space and `#` comments to the end of
    /// their line.
    fn skip_whitespace(&mut self) {
        if !self.flags.ignore_whitespace {
            return;
        }
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                Some('#') => {
                    let rest = self.rest();
                    self.pos += rest.find('\n').map_or(rest.len(), |end| end + 1);
                }
                _ => break,
            }
        }
    }

    /// The innermost open group.
    fn group(&mut self) -> &mut Group {
        let last = self.groups.len() - 1;
        &mut self.groups[last]
    }

    /// How many groups are open.
    fn open_groups(&self) -> usize {
        self.groups.len() - 1
    }

    fn push(&mut self, hir: Hir, depth: usize) {
        let group = self.group();
        group.depth = group.depth.max(depth);
        group.items.push((hir, depth));
        group.repeatable = true;
    }

    fn literal(&mut self, c: char) -> Result<(), RegexError> {
        if self.flags.case_insensitive {
            let orbit = unicode::orbit(c);
            if orbit.len() > 1 {
                let class = Class::from_ranges(orbit.into_iter().map(|c| (c, c)).collect());
                self.budget.charge(class.ranges().len())?;
                let class = self.share(class);
                self.push(Hir::Class(class), 0);
                return Ok(());
            }
        }
        self.push(Hir::Literal(c), 0);
        Ok(())
    }

    /// `.`: any character but LF and CR, or any at all with `s`.
    fn dot(&mut self) -> Result<Rc<Class>, RegexError> {
        let class = if self.flags.dot_matches_new_line {
            Class::any()
        } else {
            Class::from_ranges(vec![('\0', '\t'), ('\x0B', '\x0C'), ('\x0E', char::MAX)])
        };
        self.budget.charge(class.ranges().len())?;
        Ok(self.share(class))
    }

    /// The one copy of `class` that every place using it shares.
    fn share(&mut self, class: Class) -> Rc<Class> {
        if let Some(shared) = self.shared.get(&class) {
            return Rc::clone(shared);
        }
        let shared = Rc::new(class);
        self.shared.insert(Rc::clone(&shared));
        shared
    }

    /// The class `made` names, folded with `i` and then negated when
    /// `negated`, as Rust's `regex` does: `(?i)\P{Lu}` has no letter with a
    /// case. Made the first time it is asked for with these flags.
    fn made(&mut self, made: Made, negated: bool) -> Result<Rc<Class>, RegexError> {
        let fold = self.flags.case_insensitive;
        if let Some(class) = self.made.get(&(made, fold, negated)) {
            return Ok(Rc::clone(class));
        }
        let mut class = match made {
            Made::Space => unicode::space().clone(),
            Made::Word => unicode::word().clone(),
            Made::Property(property) => {
                self.budget.charge(property.rows())?;
                property.class()
            }
            Made::Ascii(place) => {
                let ranges = ASCII_CLASSES
                    .get(place)
                    .map_or(&[][..], |(_, ranges)| ranges);
                Class::from_ranges(ranges.to_vec())
            }
        };
        self.budget.charge(class.ranges().len())?;
        if fold {
            self.budget.charge(class.fold_cost())?;
            class.fold_case();
            self.budget.charge(class.ranges().len())?;
        }
        if negated {
            class.negate();
            self.budget.charge(class.ranges().len())?;
        }
        let class = self.share(class);
        self.made.insert((made, fold, negated), Rc::clone(&class));
        Ok(class)
    }

    /// A group, after its `(` at `at`.
    fn open_group(&mut self, at: usize) -> Result<(), RegexError> {
        if self.groups.len() > self.limits.max_depth {
            return Err(error(at, ErrorKind::NestingTooDeep));
        }
        if !self.eat('?') {
            let index = self.new_capture(None)?;
            return self.open(at, Some(index), self.flags);
        }
        match self.peek() {
            None => Err(error(at, ErrorKind::GroupUnclosed)),
            Some(':') => {
                self.bump();
                self.open(at, None, self.flags)
            }
            Some('=' | '!') => Err(error(at, ErrorKind::LookaroundUnsupported)),
            Some('<') => {
                self.bump();
                match self.peek() {
                    Some('=' | '!') => Err(error(at, ErrorKind::LookaroundUnsupported)),
                    _ => self.named_group(at),
                }
            }
            Some('P') => {
                let p_at = self.pos;
                self.bump();
                match self.peek() {
                    Some('<') => {
                        self.bump();
                        self.named_group(at)
                    }
                    Some('=') => Err(error(at, ErrorKind::BackreferenceUnsupported)),
                    None => Err(error(at, ErrorKind::GroupUnclosed)),
                    Some(_) => Err(error(p_at, ErrorKind::FlagUnrecognized('P'))),
                }
            }
            Some(_) => self.flag_group(at),
        }
    }

    fn open(&mut self, at: usize, capture: Option<u32>, outer: Flags) -> Result<(), RegexError> {
        self.groups.push(Group::new(at, capture, outer));
        Ok(())
    }

    /// Numbers a new capture group.
    fn new_capture(&mut self, name: Option<String>) -> Result<u32, RegexError> {
        // Its slots are numbered `2 × index` and `2 × index + 1`.
        let index = u32::try_from(self.names.len())
            .ok()
            .filter(|&index| index < u32::MAX / 2)
            .ok_or(error(0, ErrorKind::TooLarge))?;
        self.names.push(name);
        Ok(index)
    }

    /// A named group, after its `(?<` or `(?P<` at `at`.
    fn named_group(&mut self, at: usize) -> Result<(), RegexError> {
        let name_at = self.pos;
        let rest = self.rest();
        let Some(end) = rest.find('>') else {
            return Err(error(name_at, ErrorKind::GroupNameInvalid));
        };
        let name = &rest[..end];
        let mut chars = name.chars();
        let valid = chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
            && chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '[' | ']'));
        if !valid {
            return Err(error(name_at, ErrorKind::GroupNameInvalid));
        }
        if !self.named.insert(name) {
            return Err(error(name_at, ErrorKind::GroupNameDuplicate));
        }
        let name = name.to_owned();
        self.pos += end + 1;
        let index = self.new_capture(Some(name))?;
        self.open(at, Some(index), self.flags)
    }

    /// Flags, after the `(?` at `at`: `(?flags)` sets them for the rest of
    /// the group around it, `(?flags:...)` only inside.
    fn flag_group(&mut self, at: usize) -> Result<(), RegexError> {
        let mut flags = self.flags;
        let mut seen = 0u8;
        let mut negated = false;
        let mut after_dash = false;
        loop {
            let flag_at = self.pos;
            let Some(c) = self.bump() else {
                return Err(error(at, ErrorKind::GroupUnclosed));
            };
            let (bit, field) = match c {
                ')' | ':' => {
                    if (seen == 0 && !negated) || after_dash {
                        return Err(error(flag_at, ErrorKind::FlagsInvalid));
                    }
                    let outer = self.flags;
                    self.flags = flags;
                    if c == ':' {
                        return self.open(at, None, outer);
                    }
                    self.group().repeatable = false;
                    return Ok(());
                }
                '-' => {
                    if negated {
                        return Err(error(flag_at, ErrorKind::FlagsInvalid));
                    }
                    negated = true;
                    after_dash = true;
                    continue;
                }
                'i' => (1, &mut flags.case_insensitive),
                'm' => (2, &mut flags.multi_line),
                's' => (4, &mut flags.dot_matches_new_line),
                'U' => (8, &mut flags.swap_greed),
                'x' => (16, &mut flags.ignore_whitespace),
                c => return Err(error(flag_at, ErrorKind::FlagUnrecognized(c))),
            };
            if seen & bit != 0 {
                return Err(error(flag_at, ErrorKind::FlagsInvalid));
            }
            seen |= bit;
            *field = !negated;
            after_dash = false;
        }
    }

    /// A `)` at `at`.
    fn close_group(&mut self, at: usize) -> Result<(), RegexError> {
        if self.groups.len() == 1 {
            return Err(error(at, ErrorKind::GroupUnopened));
        }
        let Some(group) = self.groups.pop() else {
            return Err(error(at, ErrorKind::GroupUnopened));
        };
        self.flags = group.outer;
        let capture = group.capture;
        let (sub, depth) = group.finish();
        let hir = match capture {
            Some(index) => Hir::Capture {
                index,
                sub: Box::new(sub),
            },
            None => sub,
        };
        self.push(hir, depth + 1);
        Ok(())
    }

    /// `*`, `+` or `?` at `at`, with the `?` after it that makes it lazy.
    fn repeat(&mut self, at: usize, min: u32, max: Option<u32>) -> Result<(), RegexError> {
        if !self.group().repeatable {
            return Err(error(at, ErrorKind::RepetitionMissing));
        }
        self.apply_repeat(at, min, max)
    }

    /// A counted repetition at `at`: `{n}`, `{n,}` or `{n,m}`.
    fn counted_repeat(&mut self, at: usize) -> Result<(), RegexError> {
        if !self.group().repeatable {
            return Err(error(at, ErrorKind::RepetitionMissing));
        }
        self.skip_whitespace();
        let min = self
            .count(at)?
            .ok_or(error(at, ErrorKind::RepetitionCountInvalid))?;
        self.skip_whitespace();
        let max = if self.eat(',') {
            self.skip_whitespace();
            let max = self.count(at)?;
            self.skip_whitespace();
            max
        } else {
            Some(min)
        };
        if !self.eat('}') || max.is_some_and(|max| max < min) {
            return Err(error(at, ErrorKind::RepetitionCountInvalid));
        }
        self.apply_repeat(at, min, max)
    }

    /// The decimal number next, if there is one.
    fn count(&mut self, at: usize) -> Result<Option<u32>, RegexError> {
        let mut value: Option<u32> = None;
        let mut overflowed = false;
        while let Some(digit) = self.peek().and_then(|c| c.to_digit(10)) {
            self.bump();
            match value
                .unwrap_or(0)
                .checked_mul(10)
                .and_then(|v| v.checked_add(digit))
            {
                Some(next) => value = Some(next),
                None => overflowed = true,
            }
        }
        if overflowed || value.is_some_and(|value| value > self.limits.max_repeat) {
            return Err(error(at, ErrorKind::RepetitionCountTooLarge));
        }
        Ok(value)
    }

    /// Repeats the last item, reading the `?` that makes it lazy.
    fn apply_repeat(&mut self, at: usize, min: u32, max: Option<u32>) -> Result<(), RegexError> {
        self.skip_whitespace();
        let lazy = self.eat('?');
        let greedy = lazy == self.flags.swap_greed;
        let open = self.open_groups();
        let max_depth = self.limits.max_depth;
        let group = self.group();
        let Some((sub, depth)) = group.items.pop() else {
            return Err(error(at, ErrorKind::RepetitionMissing));
        };
        if open + depth + 1 > max_depth {
            return Err(error(at, ErrorKind::NestingTooDeep));
        }
        self.push(Hir::repeat(sub, min, max, greedy), depth + 1);
        Ok(())
    }

    /// What follows the `\` at `at`.
    fn escape(&mut self, at: usize) -> Result<Escape, RegexError> {
        let Some(c) = self.bump() else {
            return Err(error(at, ErrorKind::EscapeUnexpectedEnd));
        };
        let escape = match c {
            'a' => Escape::Char('\x07'),
            'f' => Escape::Char('\x0C'),
            't' => Escape::Char('\t'),
            'n' => Escape::Char('\n'),
            'r' => Escape::Char('\r'),
            'v' => Escape::Char('\x0B'),
            'x' => Escape::Char(self.hex(at, 2)?),
            'u' => Escape::Char(self.hex(at, 4)?),
            'U' => Escape::Char(self.hex(at, 8)?),
            'd' => Escape::Class(self.made(Made::Property(unicode::DIGIT), false)?),
            'D' => Escape::Class(self.made(Made::Property(unicode::DIGIT), true)?),
            's' => Escape::Class(self.made(Made::Space, false)?),
            'S' => Escape::Class(self.made(Made::Space, true)?),
            'w' => Escape::Class(self.made(Made::Word, false)?),
            'W' => Escape::Class(self.made(Made::Word, true)?),
            'p' => Escape::Class(self.property(at, false)?),
            'P' => Escape::Class(self.property(at, true)?),
            'A' => Escape::Look(Look::Start),
            'z' => Escape::Look(Look::End),
            'b' | 'B' => {
                if self.peek() == Some('{')
                    && self.peek_second().is_some_and(|c| c.is_ascii_alphabetic())
                {
                    return Err(error(at, ErrorKind::AssertionUnsupported));
                }
                Escape::Look(if c == 'b' {
                    Look::WordBoundary
                } else {
                    Look::NotWordBoundary
                })
            }
            '<' | '>' => return Err(error(at, ErrorKind::AssertionUnsupported)),
            '1'..='9' | 'k' => return Err(error(at, ErrorKind::BackreferenceUnsupported)),
            c if c.is_ascii() && !c.is_ascii_alphanumeric() => Escape::Char(c),
            c => return Err(error(at, ErrorKind::EscapeUnrecognized(c))),
        };
        Ok(escape)
    }

    /// A hex escape's value, after its `\x`, `\u` or `\U` at `at`: exactly
    /// `digits` hex digits, or one to eight in braces.
    fn hex(&mut self, at: usize, digits: usize) -> Result<char, RegexError> {
        let invalid = error(at, ErrorKind::EscapeHexInvalid);
        let mut value: u32 = 0;
        if self.eat('{') {
            let mut count = 0;
            loop {
                let digit = match self.bump() {
                    Some('}') if count > 0 => break,
                    Some(c) => c.to_digit(16).ok_or(invalid.clone())?,
                    None => return Err(invalid),
                };
                count += 1;
                if count > 8 {
                    return Err(invalid);
                }
                value = value * 16 + digit;
            }
        } else {
            for _ in 0..digits {
                let digit = self
                    .bump()
                    .and_then(|c| c.to_digit(16))
                    .ok_or(invalid.clone())?;
                value = value * 16 + digit;
            }
        }
        char::from_u32(value).ok_or(invalid)
    }

    /// `\p` or `\P` (`negated`), after its letter; the `\` is at `at`.
    fn property(&mut self, at: usize, negated: bool) -> Result<Rc<Class>, RegexError> {
        let name_at = self.pos;
        let name = if self.eat('{') {
            let rest = self.rest();
            let Some(end) = rest.find('}') else {
                return Err(error(at, ErrorKind::PropertyInvalid));
            };
            self.pos += end + 1;
            &rest[..end]
        } else {
            if self.bump().is_none() {
                return Err(error(at, ErrorKind::PropertyInvalid));
            }
            self.pattern.get(name_at..self.pos).unwrap_or("")
        };
        if name.is_empty() {
            return Err(error(at, ErrorKind::PropertyInvalid));
        }
        let property = unicode::property(name).ok_or(error(at, ErrorKind::PropertyUnknown))?;
        self.made(Made::Property(property), negated)
    }

    /// A bracket class, after its `[` at `at`, and its depth: how deeply
    /// its brackets nest.
    fn class(&mut self, at: usize) -> Result<(Class, usize), RegexError> {
        let open = self.open_groups();
        if open + 1 > self.limits.max_depth {
            return Err(error(at, ErrorKind::NestingTooDeep));
        }
        let fold = self.flags.case_insensitive;
        let mut stack = vec![self.class_frame(at)];
        let mut depth = 1;
        loop {
            self.skip_whitespace();
            let item_at = self.pos;
            let Some(frame) = stack.last_mut() else {
                return Err(error(at, ErrorKind::ClassUnclosed));
            };
            let Some(c) = self.peek() else {
                return Err(error(frame.start, ErrorKind::ClassUnclosed));
            };
            let op = match c {
                '&' => Some(SetOp::Intersection),
                '-' => Some(SetOp::Difference),
                '~' => Some(SetOp::SymmetricDifference),
                _ => None,
            };
            if c == ']' && !frame.fresh {
                self.bump();
                let Some(frame) = stack.pop() else {
                    return Err(error(at, ErrorKind::ClassUnclosed));
                };
                let class = frame.finish(fold, &mut self.budget)?;
                match stack.last_mut() {
                    Some(parent) => parent.add(&class, &mut self.budget)?,
                    None => return Ok((class, depth)),
                }
            } else if c == '[' {
                if let Some(class) = self.ascii_class()? {
                    let Some(frame) = stack.last_mut() else {
                        return Err(error(at, ErrorKind::ClassUnclosed));
                    };
                    frame.add_made(&class, &mut self.budget)?;
                    continue;
                }
                frame.fresh = false;
                if open + stack.len() + 1 > self.limits.max_depth {
                    return Err(error(item_at, ErrorKind::NestingTooDeep));
                }
                self.bump();
                let inner = self.class_frame(item_at);
                stack.push(inner);
                depth = depth.max(stack.len());
            } else if let Some(op) = op
                && !frame.fresh
                && self.peek_second() == Some(c)
            {
                self.pos += 2 * c.len_utf8();
                frame.operator(op, fold, &mut self.budget)?;
            } else {
                let item = self.class_item()?;
                let Some(frame) = stack.last_mut() else {
                    return Err(error(at, ErrorKind::ClassUnclosed));
                };
                match item {
                    Item::Range(first, last) => {
                        self.budget.charge(1)?;
                        frame.items.push((first, last));
                        frame.fresh = false;
                    }
                    Item::Class(class) => frame.add_made(&class, &mut self.budget)?,
                }
            }
        }
    }

    /// A class's frame, after its `[` at `start`, reading its `^`.
    fn class_frame(&mut self, start: usize) -> ClassFrame {
        ClassFrame {
            start,
            negated: self.eat('^'),
            items: Vec::new(),
            classes: Class::new(),
            seen: HashSet::new(),
            pending: None,
            fresh: true,
        }
    }

    /// `[:name:]` or `[:^name:]`, if that is next; otherwise nothing is
    /// read, and the `[` opens a class inside the class.
    fn ascii_class(&mut self) -> Result<Option<Rc<Class>>, RegexError> {
        let Some(rest) = self.rest().strip_prefix("[:") else {
            return Ok(None);
        };
        let (negated, rest) = match rest.strip_prefix('^') {
            Some(rest) => (true, rest),
            None => (false, rest),
        };
        let Some(place) = ASCII_CLASSES.iter().position(|(name, _)| {
            rest.strip_prefix(name)
                .is_some_and(|after| after.starts_with(":]"))
        }) else {
            return Ok(None);
        };
        let name = ASCII_CLASSES.get(place).map_or("", |(name, _)| name);
        self.pos += 2 + usize::from(negated) + name.len() + 2;
        self.made(Made::Ascii(place), negated).map(Some)
    }

    /// An item of a class: a character, a range or an escaped class.
    fn class_item(&mut self) -> Result<Item, RegexError> {
        let at = self.pos;
        let first = self.class_primitive()?;
        let range_follows =
            self.peek() == Some('-') && !matches!(self.peek_second(), None | Some(']' | '-'));
        match first {
            Primitive::Class(class) => {
                if range_follows {
                    return Err(error(at, ErrorKind::ClassRangeInvalid));
                }
                Ok(Item::Class(class))
            }
            Primitive::Char(first) => {
                if !range_follows {
                    return Ok(Item::Range(first, first));
                }
                self.bump();
                let Primitive::Char(last) = self.class_primitive()? else {
                    return Err(error(at, ErrorKind::ClassRangeInvalid));
                };
                if last < first {
                    return Err(error(at, ErrorKind::ClassRangeInvalid));
                }
                Ok(Item::Range(first, last))
            }
        }
    }

    /// A character of a class, or an escape that stands for a class.
    fn class_primitive(&mut self) -> Result<Primitive, RegexError> {
        let at = self.pos;
        let Some(c) = self.bump() else {
            return Err(error(at, ErrorKind::ClassUnclosed));
        };
        if c != '\\' {
            return Ok(Primitive::Char(c));
        }
        let letter = self.peek().unwrap_or('\\');
        match self.escape(at)? {
            Escape::Char(c) => Ok(Primitive::Char(c)),
            Escape::Class(class) => Ok(Primitive::Class(class)),
            // An assertion matches no character, so it has no place in a
            // class.
            Escape::Look(_) => Err(error(at, ErrorKind::EscapeUnrecognized(letter))),
        }
    }
}
