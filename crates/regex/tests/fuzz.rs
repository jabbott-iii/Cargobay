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

//! The fuzz target of `cargobay-regex`: `regex`, one test named after it
//! (ADR-0027, ADR-0084, `docs/04-quality.md` → "Fuzz smoke").
//!
//! A plain `cargo test` runs its saved crashes (`fuzz/crashes/regex/`) and
//! its seeds unchanged, the hand-made ones in `fuzz/corpus/regex/`.
//! `cargo xtask fuzz-smoke` runs them with mutated inputs too, in an
//! optimized profile with overflow checks.
//!
//! An input is a pattern, a NUL byte and a text, each read as
//! `String::from_utf8_lossy` gives it; without a NUL, the whole input is
//! both. The text is cut to [`MAX_TEXT`] bytes. The pattern is compiled
//! with small [`Limits`] ([`LIMITS`]), and among the seeds are patterns
//! that sit exactly at each limit (`edge-*`), so that one mutation takes an
//! input over it and into the check. Beyond "no panic", it checks what the
//! crate's documentation promises:
//!
//! - a refused pattern's error is a pattern error whose offset is in the
//!   pattern at a character boundary, 0 for the kinds that concern the
//!   whole pattern, and `PatternTooLong` exactly when the pattern is over
//!   its limit;
//! - a compiled pattern's matches, from `find_iter`, are in the text, on
//!   character boundaries, in order and not overlapping, with no empty
//!   match where the last one ended; `find`, `is_match` and group 0 of
//!   `captures` agree with the first; every group's match is inside the
//!   whole match;
//! - the same searches over the text cut into chunks where the input's hash
//!   says give the same results, from the start and from each of the
//!   first [`MAX_STARTS`] offsets, and a search from an offset finds no
//!   match before it.

use cargobay_core::testing::fuzz::{Outcome, Target};
use cargobay_regex::{ErrorKind, Limits, Match, Options, Regex, RegexError};

/// The repository root, where `fuzz/` is.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The limits the target compiles with: patterns of 4 KiB, 32 levels, 64
/// repetitions and 1,700 instructions without groups (76 bytes each on a
/// 64-bit target), so that a search of [`MAX_TEXT`] bytes takes
/// microseconds. Built from the defaults, so that a field added later
/// keeps its default.
const LIMITS: Limits = {
    let mut limits = Limits::DEFAULT;
    limits.max_pattern_bytes = 4 * 1024;
    limits.max_depth = 32;
    limits.max_repeat = 64;
    limits.max_size = 1_700 * 76;
    limits
};

/// The longest text searched, in bytes.
const MAX_TEXT: usize = 128;

/// How many start offsets are searched from.
const MAX_STARTS: usize = 16;

/// The cap on the rise of the written peak, as for the other targets.
const MEMORY_CAP: u64 = 16 * 1024 * 1024;

/// The syntax's pieces, and characters whose folding or width matters.
const TOKENS: &[&[u8]] = &[
    b"\0",
    b"(",
    b")",
    b"(?:",
    b"(?i)",
    b"(?m)",
    b"(?s)",
    b"(?x)",
    b"(?U)",
    b"(?-i:",
    b"(?<n>",
    b"(?P<n>",
    b"|",
    b"*",
    b"+",
    b"?",
    b"*?",
    b"{2}",
    b"{1,3}",
    b"{0,}",
    b"[",
    b"]",
    b"[^",
    b"&&",
    b"--",
    b"~~",
    b"[:alpha:]",
    b"[:^digit:]",
    b".",
    b"^",
    b"$",
    b"\\d",
    b"\\W",
    b"\\s",
    b"\\b",
    b"\\B",
    b"\\A",
    b"\\z",
    b"\\p{L}",
    b"\\p{Greek}",
    b"\\P{sc=Han}",
    b"\\pN",
    b"\\x{10FFFF}",
    b"\\u{D800}",
    b"\\x41",
    b"\\1",
    b"(?=",
    b"\r\n",
    "é".as_bytes(),
    "ß".as_bytes(),
    "Σ".as_bytes(),
    "\u{212A}".as_bytes(),
];

/// A run's result line for `fuzz-smoke`, then the verdict.
#[expect(
    clippy::print_stdout,
    reason = "`cargo xtask fuzz-smoke` reads the result line from the test's output; libtest \
              shows it only with --nocapture or when the test fails"
)]
fn report(outcome: &Outcome) {
    println!("{}", outcome.summary());
    outcome.assert_clean();
}

/// `text` cut to at most `max` bytes, at a character boundary.
fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// `regex`: the input's pattern compiled and its text searched, with the
/// checks of the module documentation.
fn search(input: &[u8]) {
    let (pattern, text) = match input.iter().position(|&byte| byte == 0) {
        Some(nul) => (&input[..nul], &input[nul + 1..]),
        None => (input, input),
    };
    let pattern = String::from_utf8_lossy(pattern);
    let text = String::from_utf8_lossy(text);
    let text = cut(&text, MAX_TEXT);
    match Regex::with_options(&pattern, Options::default(), LIMITS) {
        Ok(regex) => check_searches(&regex, text, input),
        Err(RegexError::Pattern { offset, kind }) => {
            assert!(
                offset <= pattern.len() && pattern.is_char_boundary(offset),
                "{kind:?} at {offset} in a {}-byte pattern",
                pattern.len()
            );
            if matches!(kind, ErrorKind::PatternTooLong | ErrorKind::TooLarge) {
                assert_eq!(offset, 0, "{kind:?}");
            }
            assert_eq!(
                kind == ErrorKind::PatternTooLong,
                pattern.len() > LIMITS.max_pattern_bytes,
                "{kind:?} for a {}-byte pattern",
                pattern.len()
            );
        }
        Err(other) => panic!("compiling gave {other:?}"),
    }
}

fn check_searches(regex: &Regex, text: &str, input: &[u8]) {
    let matches: Vec<Match> = regex.find_iter(text).collect();
    let mut last_end: Option<usize> = None;
    for m in &matches {
        assert!(
            m.start() <= m.end() && m.end() <= text.len(),
            "{m:?} in {} bytes",
            text.len()
        );
        assert!(
            text.is_char_boundary(m.start()) && text.is_char_boundary(m.end()),
            "{m:?}"
        );
        assert!(
            last_end.is_none_or(|end| m.start() >= end),
            "{m:?} after {last_end:?}"
        );
        assert!(
            !(m.is_empty() && last_end == Some(m.end())),
            "{m:?} at the last end"
        );
        last_end = Some(m.end());
    }
    let first = matches.first().copied();
    assert_eq!(regex.find(text), first);
    assert_eq!(regex.is_match(text), first.is_some());
    let captures = regex.captures(text);
    assert_eq!(captures.as_ref().and_then(|c| c.get(0)), first);
    if let (Some(captures), Some(whole)) = (&captures, first) {
        for index in 1..regex.captures_len() {
            if let Some(group) = captures.get(index) {
                assert!(
                    whole.start() <= group.start()
                        && group.start() <= group.end()
                        && group.end() <= whole.end(),
                    "group {index}: {group:?} outside {whole:?}"
                );
            }
        }
    }
    let pieces = chunks(text, input);
    let chunked: Vec<Match> = regex.find_iter_in_chunks(pieces.iter().copied()).collect();
    assert_eq!(chunked, matches, "chunks {pieces:?}");
    assert_eq!(
        regex.captures_in_chunks(pieces.iter().copied(), 0),
        Ok(captures)
    );
    for start in (0..=text.len())
        .filter(|&start| text.is_char_boundary(start))
        .take(MAX_STARTS)
    {
        let found = regex.find_at(text, start);
        assert_eq!(regex.find_in_chunks(pieces.iter().copied(), start), found);
        if let Ok(Some(m)) = found {
            assert!(m.start() >= start, "{m:?} from {start}");
        }
    }
}

/// `text` cut in up to four chunks, at character boundaries the input's
/// hash picks.
fn chunks<'t>(text: &'t str, input: &[u8]) -> Vec<&'t str> {
    let hash = input.iter().fold(0xCBF2_9CE4_8422_2325_u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
    });
    let boundaries: Vec<usize> = (0..=text.len())
        .filter(|&i| text.is_char_boundary(i))
        .collect();
    let count = u64::try_from(boundaries.len()).unwrap_or(1);
    let mut cuts: Vec<usize> = (0..3)
        .map(|n| {
            let place = (hash >> (16 * n)) % count;
            boundaries[usize::try_from(place).unwrap_or(0)]
        })
        .collect();
    cuts.sort_unstable();
    let mut pieces = Vec::new();
    let mut last = 0;
    for cut in cuts {
        pieces.push(&text[last..cut]);
        last = cut;
    }
    pieces.push(&text[last..]);
    pieces
}

#[test]
fn regex() {
    let outcome = Target::new(ROOT, "regex", search)
        .dictionary(TOKENS)
        .memory_cap(MEMORY_CAP)
        .run();
    report(&outcome);
}

/// Each `edge-*` seed's pattern compiles within [`LIMITS`], and one step
/// more is refused with the limit's error.
#[test]
fn the_edge_seeds_sit_exactly_at_each_limit() {
    let pattern = |name: &str| {
        let path = format!("{ROOT}/fuzz/corpus/regex/{name}");
        let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
        let nul = bytes
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(bytes.len());
        String::from_utf8(bytes[..nul].to_vec()).unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    let compile =
        |pattern: &str| Regex::with_options(pattern, Options::default(), LIMITS).map(drop);
    let refused = |offset, kind| Err(RegexError::Pattern { offset, kind });
    let bytes = pattern("edge-pattern-bytes");
    assert_eq!(bytes.len(), LIMITS.max_pattern_bytes);
    assert_eq!(compile(&bytes), Ok(()));
    assert_eq!(
        compile(&format!("{bytes}c")),
        refused(0, ErrorKind::PatternTooLong)
    );
    let depth = pattern("edge-depth");
    assert_eq!(compile(&depth), Ok(()));
    // One group around it: the innermost `(?:`, after `(` and 31 more,
    // is the 33rd level.
    assert_eq!(
        compile(&format!("({depth})")),
        refused(1 + 3 * 31, ErrorKind::NestingTooDeep)
    );
    let repeat = pattern("edge-repeat");
    assert_eq!(compile(&repeat), Ok(()));
    assert_eq!(
        compile("a{65}"),
        refused(1, ErrorKind::RepetitionCountTooLarge)
    );
    let size = pattern("edge-size");
    assert_eq!(compile(&size), Ok(()));
    assert_eq!(
        compile(&format!("{size}a")),
        refused(0, ErrorKind::TooLarge)
    );
}
