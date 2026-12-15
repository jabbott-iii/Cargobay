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

//! The compiler: a [`Hir`] to a [`Program`], the Thompson NFA the Pike VM
//! runs, checking [`Limits::max_size`] as it goes.
//!
//! A program is a list of instructions. A character step ([`Inst::Char`],
//! [`Inst::Class`]) consumes one character and goes on to the next
//! instruction; the empty steps ([`Inst::Split`], [`Inst::Jmp`],
//! [`Inst::Save`], [`Inst::Look`]) consume nothing. A `Split` goes both
//! ways, its first target preferred, which is how alternation and
//! repetition say which match a pattern prefers.

use std::collections::HashMap;
use std::rc::Rc;

use crate::class::Class;
use crate::error::{ErrorKind, RegexError};
use crate::hir::{Hir, Look};
use crate::limits::Limits;
use crate::parse::Parsed;
use crate::vm::Frame;

/// One instruction of a [`Program`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Inst {
    /// Consume this character.
    Char(char),
    /// Consume a character of the program's class with this index.
    Class(u32),
    /// Go on only if the assertion holds here.
    Look(Look),
    /// Record the position here in this capture slot.
    Save(u32),
    /// Go to both, the first preferred.
    Split(u32, u32),
    /// Go to this instruction.
    Jmp(u32),
    /// A match ends here.
    Match,
}

/// A compiled pattern.
#[derive(Clone, Debug)]
pub(crate) struct Program {
    /// The instructions; the program starts at the first.
    pub(crate) insts: Vec<Inst>,
    /// The classes [`Inst::Class`] names, each once.
    pub(crate) classes: Vec<Class>,
    /// The capture slots: a start and an end for each group, the whole
    /// match first.
    pub(crate) slots: usize,
    /// Whether every match starts at the start of the text.
    pub(crate) anchored: bool,
    /// The literal text every match starts with, perhaps empty.
    pub(crate) prefix: String,
    /// The bytes a match can start with, when the pattern has no literal
    /// prefix to search for and cannot match the empty string
    /// ([`Hir::first_bytes`](crate::hir::Hir::first_bytes), ADR-0086).
    pub(crate) starts: Option<Box<[bool; 256]>>,
}

/// `pc` as an index: a `u32` always fits in a `usize` on the 32- and 64-bit
/// targets Cargobay builds for.
pub(crate) fn index(pc: u32) -> usize {
    pc as usize
}

/// The bytes [`Limits::max_size`] counts for each instruction of a program
/// with `slots` capture slots: its own size, its frame on a search's
/// stack, and in each of a search's two thread lists its place in the
/// list and a slot table row. `None` if that overflows a `usize`.
pub(crate) fn instruction_cost(slots: usize) -> Option<usize> {
    let row = slots.checked_mul(size_of::<usize>())?;
    let list = row.checked_add(2 * size_of::<u32>())?;
    list.checked_mul(2)?
        .checked_add(size_of::<Inst>() + size_of::<Frame>())
}

/// Compiles a parsed pattern.
pub(crate) fn compile(parsed: &Parsed, limits: Limits) -> Result<Program, RegexError> {
    let too_large = error();
    let slots = parsed.names.len().checked_mul(2).ok_or(too_large.clone())?;
    let cost = instruction_cost(slots).ok_or(too_large)?;
    let mut compiler = Compiler {
        insts: Vec::new(),
        classes: Vec::new(),
        interned: HashMap::new(),
        size: 0,
        max_size: limits.max_size,
        cost,
    };
    compiler.emit(Inst::Save(0))?;
    compiler.compile(&parsed.hir)?;
    compiler.emit(Inst::Save(1))?;
    compiler.emit(Inst::Match)?;
    let prefix = parsed.hir.prefix();
    let starts = if prefix.is_empty() {
        parsed
            .hir
            .first_bytes()
            .filter(|table| {
                table.iter().take(128).filter(|&&start| start).count() <= MAX_ASCII_STARTS
            })
            .map(Box::new)
    } else {
        None
    };
    Ok(Program {
        insts: compiler.insts,
        classes: compiler.classes,
        slots,
        anchored: parsed.hir.is_anchored(),
        prefix,
        starts,
    })
}

/// The most ASCII bytes a table of first bytes may hold for a search to
/// skip with it (ADR-0086). With more, as for `.`, a search stops at
/// nearly every byte of most text, and the skip costs more than it saves:
/// over Cargobay's 15 MB of text, `.+x` searched 5% slower with it, and
/// `\w+`, whose table holds 63, 25% faster.
const MAX_ASCII_STARTS: usize = 64;

fn error() -> RegexError {
    RegexError::Pattern {
        offset: 0,
        kind: ErrorKind::TooLarge,
    }
}

struct Compiler {
    insts: Vec<Inst>,
    classes: Vec<Class>,
    /// Each class's index in `classes`, by the address of the one copy the
    /// parser shares between every place that uses it: finding it costs
    /// the same for every copy of a repetition, however large the class.
    interned: HashMap<*const Class, u32>,
    /// The bytes counted so far.
    size: usize,
    max_size: usize,
    /// What each instruction counts.
    cost: usize,
}

impl Compiler {
    /// Counts `bytes` more against the limit.
    fn count(&mut self, bytes: usize) -> Result<(), RegexError> {
        self.size = self
            .size
            .checked_add(bytes)
            .filter(|&size| size <= self.max_size)
            .ok_or(error())?;
        Ok(())
    }

    /// Adds `inst` and returns its place.
    fn emit(&mut self, inst: Inst) -> Result<u32, RegexError> {
        self.count(self.cost)?;
        let pc = self.next()?;
        self.insts.push(inst);
        Ok(pc)
    }

    /// The place of the next instruction.
    fn next(&self) -> Result<u32, RegexError> {
        u32::try_from(self.insts.len()).map_err(|_| error())
    }

    /// Replaces the placeholder at `pc`.
    fn patch(&mut self, pc: u32, inst: Inst) {
        if let Some(slot) = self.insts.get_mut(index(pc)) {
            *slot = inst;
        }
    }

    /// The index of `class`, adding it the first time.
    fn intern(&mut self, class: &Rc<Class>) -> Result<u32, RegexError> {
        if let Some(&index) = self.interned.get(&Rc::as_ptr(class)) {
            return Ok(index);
        }
        self.count(
            class
                .ranges()
                .len()
                .saturating_mul(size_of::<(char, char)>()),
        )?;
        let index = u32::try_from(self.classes.len()).map_err(|_| error())?;
        self.classes.push(Class::clone(class));
        self.interned.insert(Rc::as_ptr(class), index);
        Ok(index)
    }

    /// A split to `body` and `out`, `body` first when `greedy`.
    fn split(greedy: bool, body: u32, out: u32) -> Inst {
        if greedy {
            Inst::Split(body, out)
        } else {
            Inst::Split(out, body)
        }
    }

    fn compile(&mut self, hir: &Hir) -> Result<(), RegexError> {
        match hir {
            Hir::Empty => {}
            Hir::Literal(c) => {
                self.emit(Inst::Char(*c))?;
            }
            Hir::Class(class) => {
                let index = self.intern(class)?;
                self.emit(Inst::Class(index))?;
            }
            Hir::Look(look) => {
                self.emit(Inst::Look(*look))?;
            }
            Hir::Capture { index, sub } => {
                self.emit(Inst::Save(2 * index))?;
                self.compile(sub)?;
                self.emit(Inst::Save(2 * index + 1))?;
            }
            Hir::Concat(items) => {
                for item in items {
                    self.compile(item)?;
                }
            }
            Hir::Alternate(items) => self.alternate(items)?,
            Hir::Repeat {
                sub,
                min,
                max,
                greedy,
            } => self.repeat(sub, *min, *max, *greedy)?,
        }
        Ok(())
    }

    /// `items[0] | items[1] | ...`: each but the last behind a split that
    /// prefers it, each jumping past the rest once it matches.
    fn alternate(&mut self, items: &[Hir]) -> Result<(), RegexError> {
        let mut jumps = Vec::new();
        let last = items.len().saturating_sub(1);
        for (n, item) in items.iter().enumerate() {
            if n == last {
                self.compile(item)?;
                break;
            }
            let split = self.emit(Inst::Split(0, 0))?;
            self.compile(item)?;
            jumps.push(self.emit(Inst::Jmp(0))?);
            let next = self.next()?;
            self.patch(split, Inst::Split(split + 1, next));
        }
        let end = self.next()?;
        for jump in jumps {
            self.patch(jump, Inst::Jmp(end));
        }
        Ok(())
    }

    /// `sub{min,max}`, `max` unbounded when `None`.
    fn repeat(
        &mut self,
        sub: &Hir,
        min: u32,
        max: Option<u32>,
        greedy: bool,
    ) -> Result<(), RegexError> {
        // The required copies; the last of them loops when `max` is
        // unbounded and `min` is not 0.
        let required = match max {
            None => min.saturating_sub(1),
            Some(_) => min,
        };
        self.copies(sub, required)?;
        match max {
            Some(max) => {
                // `sub?` nested `max - min` times: each copy is tried only
                // after the one before it matched.
                let mut splits = Vec::new();
                for _ in min..max {
                    splits.push(self.emit(Inst::Split(0, 0))?);
                    self.compile(sub)?;
                }
                let end = self.next()?;
                for split in splits {
                    self.patch(split, Self::split(greedy, split + 1, end));
                }
            }
            None if min > 0 => {
                // `sub+`: the body, then a split back to it.
                let body = self.next()?;
                self.compile(sub)?;
                let split = self.emit(Inst::Split(0, 0))?;
                let end = self.next()?;
                self.patch(split, Self::split(greedy, body, end));
            }
            None if !sub.can_be_empty() => {
                // `sub*`: a split into the body or past it, and a jump back.
                let split = self.emit(Inst::Split(0, 0))?;
                self.compile(sub)?;
                self.emit(Inst::Jmp(split))?;
                let end = self.next()?;
                self.patch(split, Self::split(greedy, split + 1, end));
            }
            None => {
                // `sub*` where `sub` can match the empty string is compiled
                // as `(sub+)?`, as Rust's `regex` does: the form above
                // would let an empty pass through `sub` cut the loop short
                // and lose its captures (rust-lang/regex#779).
                let question = self.emit(Inst::Split(0, 0))?;
                self.compile(sub)?;
                let plus = self.emit(Inst::Split(0, 0))?;
                let end = self.next()?;
                self.patch(plus, Self::split(greedy, question + 1, end));
                self.patch(question, Self::split(greedy, question + 1, end));
            }
        }
        Ok(())
    }

    /// `count` copies of `sub`, one after another.
    fn copies(&mut self, sub: &Hir, count: u32) -> Result<(), RegexError> {
        for _ in 0..count {
            let before = self.insts.len();
            self.compile(sub)?;
            // A part that compiles to nothing does so every time, so the
            // other copies would only spend time.
            if self.insts.len() == before {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse;
    use crate::regex::Options;

    fn program(pattern: &str) -> Program {
        let parsed = parse(pattern, Options::default(), Limits::DEFAULT).unwrap();
        compile(&parsed, Limits::DEFAULT).unwrap()
    }

    /// The bytes a program skips to, if any.
    fn starts(program: &Program) -> Option<Vec<u8>> {
        let table = program.starts.as_deref()?;
        Some((0..=255u8).filter(|&b| table[usize::from(b)]).collect())
    }

    #[test]
    fn a_program_skips_to_its_first_bytes_only_without_a_prefix() {
        // Folding leaves no literal prefix, so the search skips to `r`s.
        let folded = program("(?i)rope");
        assert_eq!(folded.prefix, "");
        assert_eq!(starts(&folded), Some(vec![b'R', b'r']));
        // A prefix is searched for instead.
        let literal = program("rope");
        assert_eq!((literal.prefix.as_str(), starts(&literal)), ("rope", None));
        // A pattern that can match nothing can start anywhere.
        assert_eq!(starts(&program("a*")), None);
        assert_eq!(starts(&program("(?m)^")), None);
        assert_eq!(
            starts(&program(r"\w+")).map(|b| b.contains(&b'_')),
            Some(true)
        );
        // `.` would stop at nearly every byte: no skip.
        assert_eq!(starts(&program(".+x")), None);
        assert_eq!(starts(&program("[^a]")), None);
        // 64 ASCII bytes are kept, 65 are not.
        let sixty_four = program("[\x00-\x3F]");
        assert_eq!(starts(&sixty_four).map(|b| b.len()), Some(64));
        assert_eq!(starts(&program("[\x00-\x40]")), None);
    }

    #[test]
    fn a_literal_is_saved_around() {
        let program = program("ab");
        assert_eq!(
            program.insts,
            [
                Inst::Save(0),
                Inst::Char('a'),
                Inst::Char('b'),
                Inst::Save(1),
                Inst::Match
            ]
        );
        assert_eq!(program.slots, 2);
        assert_eq!(program.prefix, "ab");
        assert!(!program.anchored);
    }

    #[test]
    fn alternation_prefers_the_first_branch() {
        let program = program("a|b|c");
        assert_eq!(
            program.insts,
            [
                Inst::Save(0),
                Inst::Split(2, 4),
                Inst::Char('a'),
                Inst::Jmp(8),
                Inst::Split(5, 7),
                Inst::Char('b'),
                Inst::Jmp(8),
                Inst::Char('c'),
                Inst::Save(1),
                Inst::Match,
            ]
        );
    }

    #[test]
    fn repetitions_compile_to_loops_and_copies() {
        assert_eq!(
            program("a*").insts[1..4],
            [Inst::Split(2, 4), Inst::Char('a'), Inst::Jmp(1)]
        );
        assert_eq!(
            program("a*?").insts[1..4],
            [Inst::Split(4, 2), Inst::Char('a'), Inst::Jmp(1)]
        );
        assert_eq!(
            program("a+").insts[1..3],
            [Inst::Char('a'), Inst::Split(1, 3)]
        );
        assert_eq!(
            program("a{2,3}").insts[1..5],
            [
                Inst::Char('a'),
                Inst::Char('a'),
                Inst::Split(4, 5),
                Inst::Char('a')
            ]
        );
        // An empty-matching body loops as `(x+)?`.
        assert_eq!(
            program("(?:a?)*").insts[1..5],
            [
                Inst::Split(2, 5),
                Inst::Split(3, 4),
                Inst::Char('a'),
                Inst::Split(2, 5)
            ]
        );
    }

    #[test]
    fn classes_are_stored_once() {
        let program = program("[ab][ab][cd]");
        assert_eq!(program.classes.len(), 2);
        assert_eq!(
            program.insts[1..4],
            [Inst::Class(0), Inst::Class(0), Inst::Class(1)]
        );
    }

    #[test]
    fn groups_have_two_slots_each() {
        let program = program("(a)(?<b>b)");
        assert_eq!(program.slots, 6);
        assert_eq!(
            program.insts[1..7],
            [
                Inst::Save(2),
                Inst::Char('a'),
                Inst::Save(3),
                Inst::Save(4),
                Inst::Char('b'),
                Inst::Save(5)
            ]
        );
    }

    #[test]
    fn copies_of_an_empty_part_are_skipped() {
        let program = program("(?:(?:(?:){1000}){1000}){1000}");
        assert_eq!(program.insts, [Inst::Save(0), Inst::Save(1), Inst::Match]);
    }

    #[test]
    fn the_cost_of_an_instruction_matches_the_limits_doc() {
        // Limits::DEFAULT's documentation gives these counts.
        let cost = instruction_cost(2).unwrap();
        assert_eq!(cost, 76);
        assert_eq!(Limits::DEFAULT.max_size / cost, 220_752);
        let cost = instruction_cost(202).unwrap();
        assert_eq!(cost, 3_276);
        assert_eq!(Limits::DEFAULT.max_size / cost, 5_121);
        assert_eq!(instruction_cost(usize::MAX), None);
    }
}
