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

//! A differential test: the Pike VM against a backtracking reference that
//! reads the same parsed patterns, on random patterns and texts.
//!
//! A backtracker tries the ways a pattern can match in the order the
//! pattern prefers them and stops at the first that works, which is the
//! leftmost-first rule by definition. It agrees with the Pike VM whenever
//! no repeated part can match the empty string, so the generated patterns
//! are kept to those.

use cargobay_core::rng::Pcg32;
use cargobay_core::testing::check;

use super::*;
use crate::hir::Hir;
use crate::vm::holds;

/// What the backtracker does once a part has matched up to an offset.
type Next<'a> = &'a mut dyn FnMut(usize, &mut Vec<usize>) -> bool;

fn walk(hir: &Hir, text: &str, pos: usize, slots: &mut Vec<usize>, next: Next<'_>) -> bool {
    let rest = &text[pos..];
    match hir {
        Hir::Empty => next(pos, slots),
        Hir::Literal(c) => rest.starts_with(*c) && next(pos + c.len_utf8(), slots),
        Hir::Class(class) => match rest.chars().next() {
            Some(c) if class.contains(c) => next(pos + c.len_utf8(), slots),
            _ => false,
        },
        Hir::Look(look) => {
            holds(*look, text[..pos].chars().next_back(), rest.chars().next()) && next(pos, slots)
        }
        Hir::Capture { index, sub } => {
            let (start, end) = (2 * *index as usize, 2 * *index as usize + 1);
            let old_start = slots[start];
            slots[start] = pos;
            let found = walk(sub, text, pos, slots, &mut |at, slots: &mut Vec<usize>| {
                let old_end = slots[end];
                slots[end] = at;
                if next(at, slots) {
                    return true;
                }
                slots[end] = old_end;
                false
            });
            if !found {
                slots[start] = old_start;
            }
            found
        }
        Hir::Concat(items) => concat(items, text, pos, slots, next),
        Hir::Alternate(items) => items
            .iter()
            .any(|item| walk(item, text, pos, slots, &mut *next)),
        Hir::Repeat {
            sub,
            min,
            max,
            greedy,
        } => repeat(sub, (*min, *max, *greedy), 0, text, pos, slots, next),
    }
}

fn concat(items: &[Hir], text: &str, pos: usize, slots: &mut Vec<usize>, next: Next<'_>) -> bool {
    match items.split_first() {
        None => next(pos, slots),
        Some((first, rest)) => walk(
            first,
            text,
            pos,
            slots,
            &mut |at, slots: &mut Vec<usize>| concat(rest, text, at, slots, &mut *next),
        ),
    }
}

fn repeat(
    sub: &Hir,
    (min, max, greedy): (u32, Option<u32>, bool),
    count: u32,
    text: &str,
    pos: usize,
    slots: &mut Vec<usize>,
    next: Next<'_>,
) -> bool {
    let again = |slots: &mut Vec<usize>, next: Next<'_>| {
        max.is_none_or(|max| count < max)
            && walk(sub, text, pos, slots, &mut |at, slots: &mut Vec<usize>| {
                repeat(
                    sub,
                    (min, max, greedy),
                    count + 1,
                    text,
                    at,
                    slots,
                    &mut *next,
                )
            })
    };
    if count < min {
        again(slots, next)
    } else if greedy {
        again(slots, &mut *next) || next(pos, slots)
    } else {
        next(pos, slots) || again(slots, next)
    }
}

/// The leftmost-first match's slots, by backtracking.
fn reference(hir: &Hir, slots: usize, text: &str) -> Option<Vec<usize>> {
    for start in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
        let mut found = None;
        let mut current = vec![NONE; slots];
        current[0] = start;
        let matched = walk(hir, text, start, &mut current, &mut |end,
                                                                 current: &mut Vec<
            usize,
        >| {
            let mut whole = current.clone();
            whole[1] = end;
            found = Some(whole);
            true
        });
        if matched {
            return found;
        }
    }
    None
}

/// Whether some repeated part of `hir` can match the empty string.
fn has_empty_loop(hir: &Hir) -> bool {
    match hir {
        Hir::Empty | Hir::Literal(_) | Hir::Class(_) | Hir::Look(_) => false,
        Hir::Repeat { sub, .. } => sub.can_be_empty() || has_empty_loop(sub),
        Hir::Capture { sub, .. } => has_empty_loop(sub),
        Hir::Concat(items) | Hir::Alternate(items) => items.iter().any(has_empty_loop),
    }
}

fn pattern(rng: &mut Pcg32, depth: u32) -> String {
    let alternatives = rng.range(1..4u32);
    (0..alternatives)
        .map(|_| {
            (0..rng.range(1..4u32))
                .map(|_| item(rng, depth))
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn item(rng: &mut Pcg32, depth: u32) -> String {
    const ATOMS: [&str; 13] = [
        "a", "b", "é", ".", "[ab]", "[^a]", r"\b", r"\B", "^", "$", "(?m:^)", "(?m:$)", "(?i:a)",
    ];
    const REPEATS: [&str; 10] = ["", "", "", "*", "+", "?", "{1,2}", "{2}", "*?", "+?"];
    let atom = if depth > 0 && rng.range(0..3u32) == 0 {
        let inner = pattern(rng, depth - 1);
        if rng.range(0..2u32) == 0 {
            format!("({inner})")
        } else {
            format!("(?:{inner})")
        }
    } else {
        rng.choose(&ATOMS).copied().unwrap_or("a").to_owned()
    };
    atom + rng.choose(&REPEATS).copied().unwrap_or("")
}

fn text(rng: &mut Pcg32) -> String {
    const ALPHABET: [&str; 6] = ["a", "b", "é", "A", "\n", " "];
    (0..rng.range(0..8u32))
        .map(|_| rng.choose(&ALPHABET).copied().unwrap_or("a"))
        .collect()
}

#[test]
fn the_vm_agrees_with_a_backtracker() {
    check(
        "the Pike VM agrees with a backtracking reference",
        5_000,
        |rng| loop {
            let pattern = pattern(rng, 2);
            let Ok(parsed) = parse::parse(&pattern, Options::default(), Limits::DEFAULT) else {
                continue;
            };
            if !has_empty_loop(&parsed.hir) {
                return (pattern, text(rng));
            }
        },
        |(pattern, text)| {
            let parsed = parse::parse(pattern, Options::default(), Limits::DEFAULT)
                .map_err(|error| error.to_string())?;
            let regex = Regex::new(pattern).map_err(|error| error.to_string())?;
            let expected = reference(&parsed.hir, regex.program.slots, text);
            let found = regex.captures(text).map(|captures| captures.slots);
            if found != expected {
                return Err(format!("VM {found:?}, backtracker {expected:?}"));
            }
            Ok(())
        },
    );
}
