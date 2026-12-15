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

//! The Pike VM: runs a [`Program`] over a [`Haystack`] keeping every thread
//! of the NFA at once, so a search takes time linear in the text for every
//! pattern: each character is read once, and each instruction is visited
//! at most once per character.
//!
//! The threads at a position are kept in priority order, the one the
//! pattern prefers first. When a thread reaches [`Inst::Match`], the
//! threads after it can only give matches the pattern likes less, so they
//! are dropped; the ones before it run on in case they give a match the
//! pattern prefers. Once a match is found, no thread starts at a later
//! position, so the match found is the leftmost, as ADR-0084 says.

use crate::compile::{Inst, Program, index};
use crate::hir::Look;
use crate::input::Haystack;
use crate::unicode;

/// A capture slot with no position.
pub(crate) const NONE: usize = usize::MAX;

/// What a search stops at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The first match it reaches, of any length: enough to say whether
    /// the text matches.
    Earliest,
    /// The leftmost match, the one the pattern prefers among those that
    /// start there.
    LeftmostFirst,
}

/// A frame of the stack that follows the empty steps.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Frame {
    /// Follow the instruction here.
    Explore(u32),
    /// Put this slot back as it was before a `Save` on the way here.
    Restore {
        /// The slot.
        slot: u32,
        /// Its value before.
        value: usize,
    },
}

/// A set of instructions in the order they were added, with constant-time
/// insertion, lookup and clearing.
#[derive(Clone, Debug, Default)]
struct SparseSet {
    dense: Vec<u32>,
    sparse: Vec<u32>,
    len: usize,
}

impl SparseSet {
    /// Makes the set empty and able to hold `0..capacity`.
    fn reset(&mut self, capacity: usize) {
        if self.sparse.len() != capacity {
            self.dense = vec![0; capacity];
            self.sparse = vec![0; capacity];
        }
        self.len = 0;
    }

    fn contains(&self, pc: u32) -> bool {
        let place = index(self.sparse[index(pc)]);
        place < self.len && self.dense[place] == pc
    }

    /// Adds `pc`; false if it was there.
    fn insert(&mut self, pc: u32) -> bool {
        if self.contains(pc) {
            return false;
        }
        self.dense[self.len] = pc;
        // `len` is below the capacity, a `u32` instruction count.
        self.sparse[index(pc)] = u32::try_from(self.len).unwrap_or(u32::MAX);
        self.len += 1;
        true
    }
}

/// The threads at one position: the instructions they wait at, and each
/// one's capture slots.
#[derive(Clone, Debug, Default)]
struct Threads {
    set: SparseSet,
    /// `width` slots for each instruction.
    slots: Vec<usize>,
    width: usize,
}

impl Threads {
    fn reset(&mut self, len: usize, width: usize) {
        self.set.reset(len);
        if self.slots.len() != len * width {
            self.slots = vec![NONE; len * width];
        }
        self.width = width;
    }

    fn slots(&self, pc: u32) -> &[usize] {
        let start = index(pc) * self.width;
        &self.slots[start..start + self.width]
    }

    fn slots_mut(&mut self, pc: u32) -> &mut [usize] {
        let start = index(pc) * self.width;
        &mut self.slots[start..start + self.width]
    }
}

/// What a search needs besides the program and the text, kept between
/// searches so that each does not allocate it again.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cache {
    current: Threads,
    next: Threads,
    stack: Vec<Frame>,
    scratch: Vec<usize>,
}

/// Runs `program` from the haystack's position. With
/// [`Mode::LeftmostFirst`], a match's slots are written to `slots`, whose
/// length says how many to track: 2 for the match alone, or the program's
/// `slots` for every group. Returns whether there is a match.
pub(crate) fn search<'h, I: Iterator<Item = &'h str>>(
    program: &Program,
    haystack: &mut Haystack<'h, I>,
    cache: &mut Cache,
    mode: Mode,
    slots: &mut [usize],
) -> bool {
    let len = program.insts.len();
    let width = slots.len();
    cache.current.reset(len, width);
    cache.next.reset(len, width);
    cache.scratch.clear();
    cache.scratch.resize(width, NONE);
    let start = haystack.pos();
    // `\A` holds only at offset 0.
    if program.anchored && start > 0 {
        return false;
    }
    let mut matched = false;
    loop {
        if cache.current.set.len == 0 {
            if matched || (program.anchored && haystack.pos() > start) {
                break;
            }
            if !program.anchored {
                if !program.prefix.is_empty() {
                    haystack.skip_to(&program.prefix);
                } else if let Some(starts) = &program.starts {
                    haystack.skip_to_byte(starts);
                }
            }
        }
        let (at, prev, cur, next) = (
            haystack.pos(),
            haystack.prev(),
            haystack.cur(),
            haystack.next(),
        );
        if !matched && !(program.anchored && at > start) {
            cache.scratch.fill(NONE);
            closure(
                program,
                &mut cache.stack,
                &mut cache.scratch,
                &mut cache.current,
                0,
                Around { at, prev, cur },
            );
        }
        let after = Around {
            at: at + cur.map_or(0, char::len_utf8),
            prev: cur,
            cur: next,
        };
        for place in 0..cache.current.set.len {
            let pc = cache.current.set.dense[place];
            let steps = match program.insts[index(pc)] {
                Inst::Char(c) => cur == Some(c),
                Inst::Class(class) => {
                    cur.is_some_and(|c| program.classes[index(class)].contains(c))
                }
                Inst::Match => {
                    if mode == Mode::Earliest {
                        return true;
                    }
                    slots.copy_from_slice(cache.current.slots(pc));
                    matched = true;
                    haystack.keep(at);
                    break;
                }
                Inst::Look(_) | Inst::Save(_) | Inst::Split(..) | Inst::Jmp(_) => false,
            };
            if steps {
                cache.scratch.copy_from_slice(cache.current.slots(pc));
                closure(
                    program,
                    &mut cache.stack,
                    &mut cache.scratch,
                    &mut cache.next,
                    pc + 1,
                    after,
                );
            }
        }
        std::mem::swap(&mut cache.current, &mut cache.next);
        cache.next.set.len = 0;
        if cur.is_none() {
            break;
        }
        haystack.advance();
    }
    matched
}

/// A position and the characters on either side.
#[derive(Clone, Copy, Debug)]
struct Around {
    at: usize,
    prev: Option<char>,
    cur: Option<char>,
}

/// Adds to `list` every instruction the empty steps reach from `pc` at
/// `around`, in priority order, each with the slots it would have: the
/// thread's, in `scratch`, with the `Save`s on the way.
fn closure(
    program: &Program,
    stack: &mut Vec<Frame>,
    scratch: &mut [usize],
    list: &mut Threads,
    pc: u32,
    around: Around,
) {
    stack.push(Frame::Explore(pc));
    while let Some(frame) = stack.pop() {
        let mut pc = match frame {
            Frame::Explore(pc) => pc,
            Frame::Restore { slot, value } => {
                scratch[index(slot)] = value;
                continue;
            }
        };
        while list.set.insert(pc) {
            match program.insts[index(pc)] {
                Inst::Char(_) | Inst::Class(_) | Inst::Match => {
                    list.slots_mut(pc).copy_from_slice(scratch);
                    break;
                }
                Inst::Jmp(to) => pc = to,
                Inst::Split(first, second) => {
                    stack.push(Frame::Explore(second));
                    pc = first;
                }
                Inst::Look(look) => {
                    if !holds(look, around.prev, around.cur) {
                        break;
                    }
                    pc += 1;
                }
                Inst::Save(slot) => {
                    if let Some(value) = scratch.get_mut(index(slot)) {
                        stack.push(Frame::Restore {
                            slot,
                            value: *value,
                        });
                        *value = around.at;
                    }
                    pc += 1;
                }
            }
        }
    }
}

/// Whether `look` holds between `prev` and `cur`, the characters on
/// either side of a position. Lines end at LF, CR LF or a lone CR
/// (ADR-0019).
pub(crate) fn holds(look: Look, prev: Option<char>, cur: Option<char>) -> bool {
    let word = |c: Option<char>| c.is_some_and(unicode::is_word_char);
    match look {
        Look::Start => prev.is_none(),
        Look::End => cur.is_none(),
        Look::StartLine => match prev {
            None | Some('\n') => true,
            Some('\r') => cur != Some('\n'),
            Some(_) => false,
        },
        Look::EndLine => match cur {
            None | Some('\r') => true,
            Some('\n') => prev != Some('\r'),
            Some(_) => false,
        },
        Look::WordBoundary => word(prev) != word(cur),
        Look::NotWordBoundary => word(prev) == word(cur),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_assertions_treat_cr_lf_as_one_line_end() {
        let starts = [
            (None, Some('a'), true),
            (Some('\n'), Some('a'), true),
            (Some('\r'), Some('a'), true),
            (Some('\r'), Some('\n'), false),
            (Some('\r'), None, true),
            (Some('a'), Some('\n'), false),
        ];
        for (prev, cur, expected) in starts {
            assert_eq!(
                holds(Look::StartLine, prev, cur),
                expected,
                "{prev:?} {cur:?}"
            );
        }
        let ends = [
            (Some('a'), None, true),
            (Some('a'), Some('\r'), true),
            (Some('a'), Some('\n'), true),
            (Some('\r'), Some('\n'), false),
            (Some('\n'), Some('\n'), true),
            (Some('\n'), Some('a'), false),
        ];
        for (prev, cur, expected) in ends {
            assert_eq!(
                holds(Look::EndLine, prev, cur),
                expected,
                "{prev:?} {cur:?}"
            );
        }
    }

    #[test]
    fn word_boundaries_follow_unicode_word_characters() {
        assert!(holds(Look::WordBoundary, None, Some('é')));
        assert!(holds(Look::WordBoundary, Some('ж'), Some(' ')));
        assert!(!holds(Look::WordBoundary, Some('a'), Some('\u{301}')));
        assert!(holds(Look::NotWordBoundary, None, None));
        assert!(holds(Look::NotWordBoundary, Some('-'), Some(' ')));
        assert!(holds(Look::Start, None, Some('a')));
        assert!(!holds(Look::Start, Some('a'), None));
        assert!(holds(Look::End, Some('a'), None));
    }

    #[test]
    fn the_sparse_set_keeps_insertion_order() {
        let mut set = SparseSet::default();
        set.reset(8);
        assert!(set.insert(5));
        assert!(set.insert(1));
        assert!(!set.insert(5));
        assert_eq!(&set.dense[..set.len], [5, 1]);
        assert!(set.contains(1) && !set.contains(0));
        set.reset(8);
        assert!(!set.contains(5));
    }
}
