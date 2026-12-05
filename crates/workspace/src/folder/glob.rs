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

//! A glob of an ignore file's pattern, compiled to a few instructions and
//! matched by stepping a set of states through the text.
//!
//! New in Cargobay (M4.7, ADR-0067). It reads globs as Git's `wildmatch`
//! does with `WM_PATHNAME` (Git's `wildmatch.c`), byte by byte, with case
//! kept:
//!
//! - `\` makes the next byte literal; a glob that ends in it never
//!   matches.
//! - `?` is one byte, `*` a run of bytes (maybe none), neither of them `/`.
//! - `[...]` is one byte of a set, never `/`: `!` or `^` first negates it;
//!   a `]` first is a member; `a-z` is a range of bytes, unless the `-` is
//!   first or last; `\` escapes; `[:alpha:]` and its eleven siblings are
//!   ASCII classes. A set that is not closed, or names a class that is not
//!   one, makes the whole glob never match, as `wildmatch` aborts there.
//! - `**` between the start or a `/` and the end or a `/` crosses `/`:
//!   `**/` is nothing or any run that ends in `/`, and a final `**` is any
//!   run at all. Anywhere else, a run of `*` is one `*`. `**/**/` is
//!   compiled as one `**/`, which matches the same, so a pattern of many
//!   costs no more than one.
//!
//! `wildmatch` backtracks, which takes time exponential in the number of
//! `*` for some globs; this steps every live state at once, in time
//! proportional to the text's length times the program's, which has at
//! most one instruction for each byte of the glob.

/// One instruction, 12 bytes. Each one that reads a byte, on a match,
/// goes on to the next; the end of the program is the match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inst {
    /// This byte.
    Byte(u8),
    /// Any byte but `/`.
    One,
    /// A byte of the set at this index of [`Glob::sets`], never `/`.
    Set(u32),
    /// A run of bytes but `/`, maybe empty: it stays here on such a byte,
    /// and can go on to the next instruction without reading one.
    Star,
    /// A run of any bytes, maybe empty, as [`Inst::Star`] runs.
    AnyRun,
    /// Both of these instructions, without reading a byte.
    Split(u32, u32),
}

/// A compiled glob.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Glob {
    /// The instructions, or, for a glob of literal bytes only, nothing:
    /// [`Glob::literal`] says what to compare instead.
    program: Vec<Inst>,
    /// The bytes of a glob with no wildcard, compared as they are.
    literal: Option<Box<[u8]>>,
    /// The sets of `[...]`, each 256 bits, one for each byte.
    sets: Vec<[u64; 4]>,
}

/// Room for the states of one match, kept between matches so that a match
/// allocates nothing once it has grown to the longest program.
#[derive(Debug, Default)]
pub(crate) struct Scratch {
    current: States,
    next: States,
}

/// A set of program positions: the list of those that read a byte, and
/// whether each position, splits included, has been reached.
#[derive(Debug, Default)]
struct States {
    list: Vec<usize>,
    member: Vec<bool>,
    /// Every position marked in `member`, splits too, so that a reset
    /// clears exactly those.
    marked: Vec<usize>,
    /// Positions still to follow through splits and runs.
    stack: Vec<usize>,
}

impl States {
    /// Empties the set, sized for a program of `len` instructions.
    fn reset(&mut self, len: usize) {
        for &pc in &self.marked {
            if let Some(member) = self.member.get_mut(pc) {
                *member = false;
            }
        }
        self.marked.clear();
        self.list.clear();
        if self.member.len() < len + 1 {
            self.member.resize(len + 1, false);
        }
    }

    /// Adds `pc` and every position reached from it without reading a
    /// byte: through splits, and past runs. The position of the end
    /// (`program.len()`) is the match. Calls `step` for each position
    /// taken off the stack, one already in the set too.
    fn add(&mut self, program: &[Inst], pc: usize, step: &mut impl FnMut()) {
        self.stack.push(pc);
        while let Some(pc) = self.stack.pop() {
            step();
            match self.member.get(pc) {
                Some(false) => {}
                _ => continue,
            }
            self.member[pc] = true;
            self.marked.push(pc);
            match program.get(pc) {
                Some(&Inst::Split(first, second)) => {
                    self.stack.push(second as usize);
                    self.stack.push(first as usize);
                }
                Some(Inst::Star | Inst::AnyRun) => {
                    self.list.push(pc);
                    self.stack.push(pc + 1);
                }
                _ => self.list.push(pc),
            }
        }
    }

    /// Whether `pc` is in the set.
    fn has(&self, pc: usize) -> bool {
        self.member.get(pc).copied().unwrap_or(false)
    }
}

impl Glob {
    /// Compiles `glob`, or `None` for one that never matches: one that ends
    /// in a `\`, or has a set that is not closed or names a class that is
    /// not one.
    pub(crate) fn compile(glob: &[u8]) -> Option<Glob> {
        let mut program = Vec::new();
        let mut sets = Vec::new();
        let mut wild = false;
        // Where the last `**/` ended in the program, so that the next one,
        // right after it, adds nothing.
        let mut dirs_end = None;
        let mut at = 0;
        while let Some(&byte) = glob.get(at) {
            match byte {
                b'\\' => {
                    program.push(Inst::Byte(*glob.get(at + 1)?));
                    at += 2;
                }
                b'?' => {
                    wild = true;
                    program.push(Inst::One);
                    at += 1;
                }
                b'[' => {
                    wild = true;
                    let (set, end) = set(glob, at)?;
                    program.push(Inst::Set(u32::try_from(sets.len()).ok()?));
                    sets.push(set);
                    at = end + 1;
                }
                b'*' => {
                    wild = true;
                    let mut end = at;
                    while glob.get(end) == Some(&b'*') {
                        end += 1;
                    }
                    let after_slash = at == 0 || glob[at - 1] == b'/';
                    let next = glob.get(end).copied();
                    let escaped_slash = next == Some(b'\\') && glob.get(end + 1) == Some(&b'/');
                    let double = end - at >= 2 && after_slash;
                    if double && next == Some(b'/') {
                        // `**/`: nothing, or any run that ends in `/`.
                        if dirs_end != Some(program.len()) {
                            let split = u32::try_from(program.len()).ok()?;
                            program.push(Inst::Split(split + 1, split + 3));
                            program.push(Inst::AnyRun);
                            program.push(Inst::Byte(b'/'));
                            dirs_end = Some(program.len());
                        }
                        at = end + 1;
                    } else if double && (next.is_none() || escaped_slash) {
                        // `wildmatch` tries "nothing" only before a plain
                        // `/`: before `\/` the `**` crosses `/`, and the
                        // escaped slash must follow.
                        program.push(Inst::AnyRun);
                        at = end;
                    } else {
                        program.push(Inst::Star);
                        at = end;
                    }
                }
                _ => {
                    program.push(Inst::Byte(byte));
                    at += 1;
                }
            }
        }
        let literal = (!wild).then(|| {
            program
                .iter()
                .filter_map(|inst| match inst {
                    Inst::Byte(byte) => Some(*byte),
                    _ => None,
                })
                .collect()
        });
        if literal.is_some() {
            program = Vec::new();
        }
        program.shrink_to_fit();
        sets.shrink_to_fit();
        Some(Glob {
            program,
            literal,
            sets,
        })
    }

    /// Whether the glob matches all of `text`.
    pub(crate) fn matches(&self, text: &[u8], scratch: &mut Scratch) -> bool {
        self.run(text, scratch, &mut || {})
    }

    /// [`Glob::matches`], calling `step` for each program position it
    /// handles, so that tests bound a match's work by counting it: the
    /// time a match takes on a loaded machine says little.
    ///
    /// For a program of `p` instructions and a text of `n` bytes, that is
    /// at most `4 × (p + 1) × (n + 1)` calls. Each of the `n + 1` sets
    /// marks each of the `p + 1` positions at most once. Filling one takes
    /// at most `3 × (p + 1)` positions off [`States::add`]'s stack: one for
    /// each call of `add`, made once for each position the set before it
    /// lists, and at most two more for each position marked. Stepping one
    /// over a byte handles each position it lists, at most `p + 1`.
    fn run(&self, text: &[u8], scratch: &mut Scratch, step: &mut impl FnMut()) -> bool {
        if let Some(literal) = &self.literal {
            return **literal == *text;
        }
        let program = &self.program;
        let end = program.len();
        let Scratch { current, next } = scratch;
        current.reset(end);
        next.reset(end);
        current.add(program, 0, step);
        for &byte in text {
            if current.list.is_empty() {
                return false;
            }
            for &pc in &current.list {
                step();
                if let Some(to) = self.advance(pc, byte) {
                    next.add(program, to, step);
                }
            }
            std::mem::swap(current, next);
            next.reset(end);
        }
        current.has(end)
    }

    /// Where the state at program position `pc` goes on `byte`: the next
    /// position, the same one for a run, or `None` where it ends. It ends
    /// where `byte` doesn't match, where `pc` is the end of the program,
    /// and at a split, which [`States::add`] never lists.
    fn advance(&self, pc: usize, byte: u8) -> Option<usize> {
        let slash = byte == b'/';
        match *self.program.get(pc)? {
            Inst::Byte(want) => (byte == want).then_some(pc + 1),
            Inst::One => (!slash).then_some(pc + 1),
            Inst::Set(index) => {
                let member = !slash
                    && self
                        .sets
                        .get(index as usize)
                        .is_some_and(|set| has(set, byte));
                member.then_some(pc + 1)
            }
            Inst::Star => (!slash).then_some(pc),
            Inst::AnyRun => Some(pc),
            // `States::add` follows a split and never lists it.
            Inst::Split(..) => None,
        }
    }
}

/// Whether `byte` is a member of `set`.
fn has(set: &[u64; 4], byte: u8) -> bool {
    (set[usize::from(byte >> 6)] >> (byte & 63)) & 1 == 1
}

/// The set of the `[` at `open`, and the index of its `]`; `None` if it is
/// not closed or names a class that is not one. Follows `wildmatch`'s
/// reading, step for step.
fn set(glob: &[u8], open: usize) -> Option<([u64; 4], usize)> {
    let mut members = [0u64; 4];
    let mut add = |byte: u8| members[usize::from(byte >> 6)] |= 1 << (byte & 63);
    let mut at = open + 1;
    let negated = matches!(glob.get(at), Some(b'!' | b'^'));
    if negated {
        at += 1;
    }
    // The byte before, for a range; none after a range or a class.
    let mut previous: Option<u8> = None;
    let mut first = true;
    loop {
        let byte = *glob.get(at)?;
        if byte == b']' && !first {
            break;
        }
        first = false;
        if byte == b'\\' {
            at += 1;
            let escaped = *glob.get(at)?;
            add(escaped);
            previous = Some(escaped);
        } else if let (b'-', Some(low)) = (byte, previous)
            && glob.get(at + 1).is_some_and(|&next| next != b']')
        {
            at += 1;
            let mut high = glob[at];
            if high == b'\\' {
                at += 1;
                high = *glob.get(at)?;
            }
            for member in low..=high {
                add(member);
            }
            previous = None;
        } else if byte == b'[' && glob.get(at + 1) == Some(&b':') {
            let start = at + 2;
            let close = start + glob.get(start..)?.iter().position(|&b| b == b']')?;
            if close > start && glob[close - 1] == b':' {
                for member in 0..=u8::MAX {
                    if in_class(&glob[start..close - 1], member)? {
                        add(member);
                    }
                }
                at = close;
                previous = None;
            } else {
                // No `:]`: the `[` is a member, and the `:` comes next.
                add(b'[');
                previous = Some(b'[');
            }
        } else {
            add(byte);
            previous = Some(byte);
        }
        at += 1;
    }
    if negated {
        for word in &mut members {
            *word = !*word;
        }
    }
    Some((members, at))
}

/// Whether `byte` is in the class named `name`, as Git's `sane_ctype`
/// classifies ASCII; `None` for a name that is not a class. Git's space is
/// tab, line feed, carriage return and space, not vertical tab or form
/// feed.
fn in_class(name: &[u8], byte: u8) -> Option<bool> {
    let space = matches!(byte, b'\t' | b'\n' | b'\r' | b' ');
    Some(match name {
        b"alnum" => byte.is_ascii_alphanumeric(),
        b"alpha" => byte.is_ascii_alphabetic(),
        b"blank" => matches!(byte, b' ' | b'\t'),
        b"cntrl" => byte.is_ascii_control(),
        b"digit" => byte.is_ascii_digit(),
        b"graph" => (0x20..0x7f).contains(&byte) && !space,
        b"lower" => byte.is_ascii_lowercase(),
        b"print" => (0x20..0x7f).contains(&byte),
        b"punct" => byte.is_ascii_punctuation(),
        b"space" => space,
        b"upper" => byte.is_ascii_uppercase(),
        b"xdigit" => byte.is_ascii_hexdigit(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use cargobay_core::Pcg32;
    use cargobay_core::testing::check_sized;

    use super::*;

    fn matches(glob: &str, text: &str) -> bool {
        Glob::compile(glob.as_bytes())
            .is_some_and(|glob| glob.matches(text.as_bytes(), &mut Scratch::default()))
    }

    #[test]
    fn literals_and_wildcards() {
        assert!(matches("abc", "abc"));
        assert!(!matches("abc", "abcd"));
        assert!(matches("a?c", "abc"));
        assert!(!matches("a?c", "a/c"));
        assert!(matches("*.log", "x.log"));
        assert!(matches("*.log", ".log"));
        assert!(!matches("*.log", "a/x.log"));
        assert!(matches(r"\*", "*"));
        assert!(!matches(r"\*", "x"));
        assert!(!matches("bs\\", "bs\\"), "a final backslash never matches");
        assert!(!matches("bs\\", "bs"));
    }

    #[test]
    fn double_stars_cross_slashes_only_between_them() {
        assert!(matches("x**y", "xzy"));
        assert!(!matches("x**y", "x/y"));
        assert!(matches("**/deep", "deep"));
        assert!(matches("**/deep", "a/b/deep"));
        assert!(!matches("**/deep", "adeep"));
        assert!(matches("top/**", "top/a"));
        assert!(matches("top/**", "top/a/b"));
        assert!(!matches("top/**", "top"));
        assert!(matches("mid/**/end", "mid/end"));
        assert!(matches("mid/**/end", "mid/a/b/end"));
        assert!(!matches("mid/**/end", "mid/aend"));
        assert!(matches("**", "a/b/c"));
        assert!(matches("***/x", "a/x"));
        assert!(matches("a/**b", "a/xb"), "`**b` is `*b`");
        assert!(!matches("a/**b", "a/x/b"));
        assert!(matches(r"**\/x", "a/x"));
        assert!(
            !matches(r"**\/x", "x"),
            "nothing is tried before a plain `/` only"
        );
    }

    #[test]
    fn sets_follow_wildmatch() {
        assert!(!matches("a[/]b", "a/b"));
        assert!(matches("[!a]x", "bx"));
        assert!(!matches("[!a]x", "ax"));
        assert!(matches("[^b]y", "cy"));
        assert!(matches("[]]z", "]z"));
        assert!(matches("[a-]w", "-w"));
        assert!(matches("[a-]w", "aw"));
        assert!(!matches("[a-]w", "bw"));
        assert!(matches("[a-c]", "b"));
        assert!(!matches("[c-a]", "b"), "a reversed range is empty");
        assert!(matches(r"[\]]", "]"));
        assert!(matches("[[:digit:]]n", "5n"));
        assert!(matches("[[:space:]]", "\r"));
        assert!(!matches("[[:space:]]", "\u{b}"));
        assert!(
            !matches("[[:nope:]]", "n"),
            "an unknown class never matches"
        );
        assert!(!matches("un[closed", "un[closed"));
        assert!(matches("[[:a]", ":"), "no `:]`, so `[` and `:` are members");
        assert!(matches("[[:a]", "["));
        assert!(
            !matches("[!a]", "/"),
            "a negated set does not take `/` either"
        );
        assert!(matches("\u{e9}", "\u{e9}"));
        assert!(!matches("?", "\u{e9}"), "`?` is one byte, as in Git");
        assert!(matches("??", "\u{e9}"));
    }

    #[test]
    fn repeated_double_star_slashes_compile_as_one() {
        let one = Glob::compile(b"**/x").unwrap();
        let many = Glob::compile(
            &b"**/"
                .repeat(1000)
                .into_iter()
                .chain(*b"x")
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(many.program, one.program);
        assert!(matches("**/**/x", "x"));
        assert!(matches("**/**/x", "a/b/x"));
        assert!(matches("a/**/**/b", "a/b"));
        assert!(matches("a/**/**/b", "a/x/y/b"));
        assert!(!matches("a/**/**/b", "a/xb"));
    }

    #[test]
    fn a_literal_keeps_no_program() {
        let literal = Glob::compile(b"target").unwrap();
        assert_eq!(literal.program.capacity(), 0);
    }

    #[test]
    fn room_reused_across_globs_and_texts_keeps_no_state() {
        let mut scratch = Scratch::default();
        let deep = Glob::compile(b"**/deep").unwrap();
        let star = Glob::compile(b"*.log").unwrap();
        for _ in 0..3 {
            assert!(!deep.matches(b"a", &mut scratch));
            assert!(deep.matches(b"a/b/deep", &mut scratch));
            assert!(star.matches(b"x.log", &mut scratch));
            assert!(deep.matches(b"deep", &mut scratch));
        }
    }

    #[test]
    fn an_instruction_is_12_bytes() {
        assert_eq!(std::mem::size_of::<Inst>(), 12);
    }

    /// Whether `glob` matches `text`, the steps [`Glob::run`] took, and the
    /// bound on them it states.
    fn steps(glob: &str, text: &str) -> (bool, usize, usize) {
        let glob = Glob::compile(glob.as_bytes()).unwrap();
        let mut steps = 0;
        let matched = glob.run(text.as_bytes(), &mut Scratch::default(), &mut || steps += 1);
        let bound = 4 * (glob.program.len() + 1) * (text.len() + 1);
        (matched, steps, bound)
    }

    #[test]
    fn each_position_handled_is_a_step() {
        // `a*` is `Byte(a) Star`. The start takes 0 off the stack; `a`
        // steps 0, then takes 1 and the end, 2, off; `b` steps 1, takes 1
        // and 2 off, and steps 2, which reads nothing.
        assert_eq!(steps("a*", "ab"), (true, 8, 36));
        // `**/x` is `Split(1, 3) AnyRun Byte(/) Byte(x)`. The start takes
        // 0 to 3 off the stack; `x` steps 1 and takes 1 and 2 off, steps
        // 2, then steps 3 and takes the end, 4, off.
        assert_eq!(steps("**/x", "x"), (true, 10, 40));
        assert_eq!(steps("abc", "abc"), (true, 0, 16), "a literal is compared");
    }

    #[test]
    fn hostile_globs_take_steps_in_proportion_to_text_times_program() {
        // `wildmatch` backtracks through these in time exponential in the
        // number of `*` or `**/`, and a matcher that kept a position twice
        // in one set would grow as fast. The short texts come first, so
        // that such a matcher fails on one of them before a long one runs
        // out of memory.
        for (glob, unit) in [
            ("*a".repeat(200) + "b", "a"),
            ("**/a/".repeat(100) + "b", "a/"),
        ] {
            for count in [0, 1, 4, 16, 64, 256, 4000 / unit.len()] {
                let text = unit.repeat(count);
                let (matched, steps, bound) = steps(&glob, &text);
                assert!(!matched);
                assert!(
                    steps <= bound,
                    "{count} of `{unit}`: {steps} steps, past {bound}"
                );
            }
        }
    }

    #[test]
    fn one_byte_steps_on_a_byte_and_stops_at_a_slash() {
        // `?` is `One`. The start takes 0 off the stack; `a` steps 0 and
        // takes the end, 1, off. `/` steps 0 and goes nowhere.
        assert_eq!(steps("?", "a"), (true, 3, 16));
        assert_eq!(steps("?", "/"), (false, 2, 16));
    }

    #[test]
    fn a_set_steps_as_one_byte_does() {
        // `[ab]` is `Set(0)`, counted as `?` is: a member goes on to the
        // end, and a byte that is not one, or `/`, goes nowhere.
        assert_eq!(steps("[ab]", "b"), (true, 3, 16));
        assert_eq!(steps("[ab]", "c"), (false, 2, 16));
        assert_eq!(steps("[!a]", "/"), (false, 2, 16));
    }

    #[test]
    fn a_set_index_past_the_sets_matches_no_byte() {
        // `compile` never makes one; `run` reads it as a set without
        // members instead of panicking.
        let glob = Glob {
            program: vec![Inst::Set(1)],
            literal: None,
            sets: vec![[u64::MAX; 4]],
        };
        let mut steps = 0;
        let matched = glob.run(b"a", &mut Scratch::default(), &mut || steps += 1);
        assert_eq!((matched, steps), (false, 2));
    }

    #[test]
    fn a_star_stops_at_a_slash_where_a_double_star_crosses_it() {
        // `*` is `Star`, `**` is `AnyRun`. The start takes 0 and the end,
        // 1, off the stack. On `/` both step 0 and then 1; only `AnyRun`
        // stays, taking 0 and 1 off again.
        assert_eq!(steps("*", "/"), (false, 4, 16));
        assert_eq!(steps("**", "/"), (true, 6, 16));
    }

    #[test]
    fn a_double_star_slash_steps_through_each_folder() {
        // `Split(1, 3) AnyRun Byte(/) Byte(x)`. The start takes 0 to 3
        // off: 4 steps. `a` steps 1, 2 and 3, and only `AnyRun` stays (1
        // and 2 off): 5. `/` steps 1 (1 and 2 off) and 2, which goes on
        // to 3 (3 off): 5. `x` steps 1 (1 and 2 off), 2, and 3, which
        // reaches the end (4 off): 6. That is 4 + 5 + 5 + 6 = 20.
        assert_eq!(steps("**/x", "a/x"), (true, 20, 80));
    }

    #[test]
    fn a_position_reached_twice_in_one_set_is_a_step_each_time() {
        // `*?*` is `Star One Star`. The start takes 0 and 1 off; `x` steps
        // 0 (0 and 1 off) and 1 (2 and the end, 3, off). `y` steps 0 (0
        // and 1 off), 1 (2 and 3 off), 2, whose `Star` takes 2 off again,
        // already in the set, and 3.
        assert_eq!(steps("*?*", "xy"), (true, 17, 48));
    }

    #[test]
    fn an_empty_text_takes_only_the_first_set() {
        assert_eq!(steps("*", ""), (true, 2, 8));
        assert_eq!(steps("?", ""), (false, 1, 8));
        assert_eq!(steps("**/x", ""), (false, 4, 20));
    }

    #[test]
    fn a_text_that_leaves_no_state_takes_no_more_steps() {
        // `x*` dies on `a`, after one step for the start and one for 0.
        assert_eq!(steps("x*", "abc"), (false, 2, 48));
        // `a*` takes 8 steps over `ab`, as above, then steps 1 and the end
        // on `/`, where both die; the bytes after it take none.
        assert_eq!(steps("a*", "ab/"), (false, 10, 48));
        assert_eq!(steps("a*", "ab/cdef"), (false, 10, 96));
    }

    #[test]
    fn a_literal_that_differs_takes_no_steps() {
        assert_eq!(steps("abc", "abd"), (false, 0, 16));
        assert_eq!(steps("abc", "ab"), (false, 0, 12));
    }

    /// Where each buffer of `scratch`'s two sets is and how much room it
    /// has, in an order that does not depend on which set is which: a
    /// match swaps them once a byte.
    fn buffers(scratch: &Scratch) -> [[(usize, usize); 4]; 2] {
        let of = |states: &States| {
            [
                (states.list.as_ptr().addr(), states.list.capacity()),
                (states.member.as_ptr().addr(), states.member.capacity()),
                (states.marked.as_ptr().addr(), states.marked.capacity()),
                (states.stack.as_ptr().addr(), states.stack.capacity()),
            ]
        };
        let mut both = [of(&scratch.current), of(&scratch.next)];
        both.sort_unstable();
        both
    }

    #[test]
    fn a_warm_scratch_keeps_its_buffers_and_its_step_count() {
        let glob = Glob::compile(b"**/x").unwrap();
        let run = |scratch: &mut Scratch| {
            let mut steps = 0;
            let matched = glob.run(b"a/x", scratch, &mut || steps += 1);
            (matched, steps)
        };
        assert_eq!(run(&mut Scratch::default()), (true, 20));
        // Warm a scratch with longer programs and texts than that match,
        // so that every buffer has more room than the match needs. A match
        // that let any buffer go and allocated anew, even into the same
        // block, would show as a smaller capacity. Each warming text has an
        // odd length, so each of the two sets holds the states after an
        // even number of bytes in one match and after an odd number in the
        // next: after two matches, both have room for either.
        let mut scratch = Scratch::default();
        // 100 instructions over 61 bytes grow the lists, members and marks.
        let long = Glob::compile("**/a/".repeat(20).as_bytes()).unwrap();
        let long_text = "a/".repeat(30) + "b";
        assert_eq!(long.program.len(), 100);
        assert!(!long.matches(long_text.as_bytes(), &mut scratch));
        assert!(!long.matches(long_text.as_bytes(), &mut scratch));
        // No compiled glob stacks more than two positions, which fit in the
        // room a first push makes, so a chain of 20 splits, each to the
        // next, grows the stacks: it stacks 21.
        let splits = Glob {
            program: (1..=20).map(|to| Inst::Split(to, to)).collect(),
            literal: None,
            sets: Vec::new(),
        };
        assert!(!splits.matches(b"a", &mut scratch));
        assert!(!splits.matches(b"a", &mut scratch));
        let warm = buffers(&scratch);
        // As many steps as in a fresh scratch, and no buffer replaced.
        assert_eq!(run(&mut scratch), (true, 20));
        assert_eq!(buffers(&scratch), warm);
        assert_eq!(run(&mut scratch), (true, 20));
        assert_eq!(buffers(&scratch), warm);
    }

    /// A glob of up to `size / 10` pieces, each a byte or a wildcard, so
    /// that every instruction is made, and a text of up to `size / 6`
    /// bytes, from those the pieces name.
    fn generated(rng: &mut Pcg32, size: u32) -> (String, String) {
        const PIECES: &[&str] = &[
            "a",
            "b",
            "/",
            "-",
            ":",
            "!",
            "[",
            "]",
            "\\",
            "*",
            "**",
            "**/",
            "?",
            "[ab]",
            "[!a]",
            "[a-b]",
            "[[:alpha:]]",
        ];
        let pieces = rng.range(0..size / 10 + 1);
        let glob = (0..pieces)
            .map(|_| *rng.choose(PIECES).unwrap())
            .collect::<String>();
        let bytes = rng.range(0..size / 6 + 1);
        let text = (0..bytes)
            .map(|_| char::from(*rng.choose(b"ab/-:").unwrap()))
            .collect::<String>();
        (glob, text)
    }

    #[test]
    fn generated_globs_step_within_the_bound_and_alike_in_a_used_scratch() {
        check_sized(
            "a glob's steps keep the bound, and a used scratch changes none",
            2000,
            |rng, size| (generated(rng, size), generated(rng, size)),
            |((used_glob, used_text), (glob, text))| {
                let Some(compiled) = Glob::compile(glob.as_bytes()) else {
                    return Ok(());
                };
                let mut steps = 0;
                let matched =
                    compiled.run(text.as_bytes(), &mut Scratch::default(), &mut || steps += 1);
                let bound = 4 * (compiled.program.len() + 1) * (text.len() + 1);
                if steps > bound {
                    return Err(format!("{steps} steps, past {bound}"));
                }
                // A scratch that another match left its states in.
                let mut scratch = Scratch::default();
                if let Some(used) = Glob::compile(used_glob.as_bytes()) {
                    used.matches(used_text.as_bytes(), &mut scratch);
                }
                let mut again = 0;
                let rematched = compiled.run(text.as_bytes(), &mut scratch, &mut || again += 1);
                if (rematched, again) != (matched, steps) {
                    return Err(format!(
                        "fresh: {matched} in {steps} steps; used: {rematched} in {again}"
                    ));
                }
                Ok(())
            },
        );
    }
}
