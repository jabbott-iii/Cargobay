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

//! A search over chunks gives what the same search over the whole text
//! gives, however the text is split (ADR-0084).

use cargobay_core::rng::Pcg32;
use cargobay_core::testing::check;
use cargobay_regex::{Match, Regex};

/// Patterns that use what a chunk seam could break: literal prefixes the
/// search skips to, assertions that look at the characters on either side,
/// CR LF, folding and captures.
const PATTERNS: &[&str] = &[
    "ab",
    "aé",
    "\r\n",
    "a+b?",
    "(?i)σa",
    r"\bab\b",
    r"\Bé",
    "(?m)^a",
    "(?m)b$",
    "(?m)^$",
    r"\Aa",
    r"b\z",
    "(a|é)(b*)",
    "x*",
    "[^a]+?b",
    "(?s).a",
    r"\w+",
    "é{2,3}",
    "(?:ab)*",
    "a(?:b|\r)",
];

/// The characters the texts are made of.
const ALPHABET: &[&str] = &["a", "b", "é", "Σ", "σ", " ", "\r", "\n", "x"];

/// A random text, and random places to cut it, at character boundaries.
fn text_and_cuts(rng: &mut Pcg32) -> (String, Vec<usize>) {
    let mut text = String::new();
    for _ in 0..rng.range(0..14u32) {
        text.push_str(rng.choose(ALPHABET).copied().unwrap_or("a"));
    }
    let boundaries: Vec<usize> = (0..=text.len())
        .filter(|&i| text.is_char_boundary(i))
        .collect();
    let mut cuts: Vec<usize> = (0..rng.range(0..6u32))
        .filter_map(|_| rng.choose(&boundaries).copied())
        .collect();
    cuts.sort_unstable();
    (text, cuts)
}

/// `text` cut at `cuts`, with an empty chunk at each repeated cut.
fn chunks<'t>(text: &'t str, cuts: &[usize]) -> Vec<&'t str> {
    let mut chunks = Vec::new();
    let mut last = 0;
    for &cut in cuts {
        chunks.push(&text[last..cut]);
        last = cut;
    }
    chunks.push(&text[last..]);
    chunks
}

fn spans(matches: impl Iterator<Item = Match>) -> Vec<(usize, usize)> {
    matches.map(|m| (m.start(), m.end())).collect()
}

#[test]
fn chunked_searches_agree_with_whole_ones() {
    check(
        "chunked searches agree with whole ones",
        2_000,
        |rng| {
            let (text, cuts) = text_and_cuts(rng);
            let pattern = rng.choose(PATTERNS).copied().unwrap_or("a");
            (pattern, text, cuts)
        },
        |(pattern, text, cuts)| {
            let regex = Regex::new(pattern).map_err(|error| error.to_string())?;
            let pieces = chunks(text, cuts);
            let whole = spans(regex.find_iter(text));
            let chunked = spans(regex.find_iter_in_chunks(pieces.iter().copied()));
            if whole != chunked {
                return Err(format!("find_iter: whole {whole:?}, chunked {chunked:?}"));
            }
            for start in 0..=text.len() + 1 {
                let whole = regex.find_at(text, start);
                let chunked = regex.find_in_chunks(pieces.iter().copied(), start);
                if whole != chunked {
                    return Err(format!(
                        "find at {start}: whole {whole:?}, chunked {chunked:?}"
                    ));
                }
                let whole = regex.captures_at(text, start);
                let chunked = regex.captures_in_chunks(pieces.iter().copied(), start);
                if whole != chunked {
                    return Err(format!(
                        "captures at {start}: whole {whole:?}, chunked {chunked:?}"
                    ));
                }
            }
            Ok(())
        },
    );
}

#[test]
fn a_rope_like_text_of_many_chunks_is_searched_in_place() {
    // About 64 KB in 1 KB chunks, with the match across a seam.
    let mut text = "ab".repeat(16 * 1024 + 300);
    text.push_str("needle");
    let pieces: Vec<&str> = text
        .as_bytes()
        .chunks(1024)
        .map(|bytes| std::str::from_utf8(bytes).unwrap())
        .collect();
    let regex = Regex::new("ne+dle").unwrap();
    let found = regex
        .find_in_chunks(pieces.iter().copied(), 0)
        .unwrap()
        .unwrap();
    assert_eq!(found.range(), text.len() - 6..text.len());
    let all = regex.find_iter_in_chunks(pieces.iter().copied()).count();
    assert_eq!(all, 1);
}
