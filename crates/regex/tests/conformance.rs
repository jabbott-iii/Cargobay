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

//! The regex conformance table: patterns in the syntax of Rust's `regex`
//! crate, each with a text and every match `find_iter` gives, or what each
//! capture group matched, or the error a pattern is refused with
//! (ADR-0084). Offsets are byte offsets.

use cargobay_regex::{ErrorKind, Regex, RegexError};

/// Every match of a pattern in a text, from the left.
type Spans = &'static [(usize, usize)];

/// `(pattern, text, every match from the left)`.
const MATCHES: &[(&str, &str, Spans)] = &[
    // Literals and the empty pattern.
    ("a", "", &[]),
    ("a", "bab", &[(1, 2)]),
    ("abc", "xabcabc", &[(1, 4), (4, 7)]),
    ("", "ab", &[(0, 0), (1, 1), (2, 2)]),
    ("(?:)", "a", &[(0, 0), (1, 1)]),
    ("x*", "€", &[(0, 0), (3, 3)]),
    (r"a\.b\*", "a.b*", &[(0, 4)]),
    (r"\x41\u{42}\U00000043\x{1F600}", "ABC😀", &[(0, 7)]),
    (r"\t\n\r\x0B\x0C\a", "\t\n\r\x0B\x0C\x07", &[(0, 6)]),
    // Leftmost-first: the first alternative that matches wins.
    ("a|ab", "ab", &[(0, 1)]),
    ("ab|a", "ab", &[(0, 2)]),
    ("a||b", "ab", &[(0, 1), (2, 2)]),
    ("(a|aa)*b", "aaab", &[(0, 4)]),
    ("(a|b)*c", "abac", &[(0, 4)]),
    // Repetition, greedy and lazy, and an empty match right after a
    // match, which is skipped.
    ("a*", "baaa", &[(0, 0), (1, 4)]),
    ("a*?", "aa", &[(0, 0), (1, 1), (2, 2)]),
    ("a+", "aaa b aa", &[(0, 3), (6, 8)]),
    ("a+?", "aaa", &[(0, 1), (1, 2), (2, 3)]),
    ("a??b", "ab", &[(0, 2)]),
    ("a{2}", "aaaaa", &[(0, 2), (2, 4)]),
    ("a{2,}", "aaaaa", &[(0, 5)]),
    ("a{2,3}", "aaaaa", &[(0, 3), (3, 5)]),
    ("a{2,3}?", "aaaaa", &[(0, 2), (2, 4)]),
    ("a{0}", "a", &[(0, 0), (1, 1)]),
    ("(a*)*", "b", &[(0, 0), (1, 1)]),
    ("(?U)a+", "aaa", &[(0, 1), (1, 2), (2, 3)]),
    ("(?U)a+?", "aaa", &[(0, 3)]),
    // `.` matches neither LF nor CR without `s` (ADR-0084).
    (".", "a\nb\rc", &[(0, 1), (2, 3), (4, 5)]),
    ("(?s).", "a\n", &[(0, 1), (1, 2)]),
    ("[^a]", "\u{10FFFF}", &[(0, 4)]),
    // Anchors: `^` and `$` are the text's ends without `m`; with it, lines
    // end at LF, CR LF or a lone CR (ADR-0019).
    ("^a", "aa", &[(0, 1)]),
    ("a$", "aa\n", &[]),
    ("a$", "aa", &[(1, 2)]),
    (r"\Aab", "abab", &[(0, 2)]),
    (r"ab\z", "abab", &[(2, 4)]),
    ("(?m)^a", "a\nab\r\na\ra", &[(0, 1), (2, 3), (6, 7), (8, 9)]),
    ("(?m)a$", "a\nba\r\na\ra", &[(0, 1), (3, 4), (6, 7), (8, 9)]),
    ("(?m)^$", "\r\n", &[(0, 0), (2, 2)]),
    ("(?m)^$", "\n\n", &[(0, 0), (1, 1), (2, 2)]),
    // Word boundaries follow Unicode's word characters.
    (r"\bfoo\b", "foo foobar barfoo foo", &[(0, 3), (18, 21)]),
    (r"\Bo\B", "foo", &[(1, 2)]),
    (r"\b\w+\b", "café ñu", &[(0, 5), (6, 9)]),
    // Perl classes follow Unicode.
    (r"\d+", "a1٣45b", &[(1, 6)]),
    (r"\w+", "héllo wörld", &[(0, 6), (7, 13)]),
    (r"\s+", "a \t\u{3000}b", &[(1, 6)]),
    (r"\W", "a b", &[(1, 2)]),
    (r"\D\S", "1ab", &[(1, 3)]),
    // Unicode properties: categories, scripts by Script_Extensions, and
    // `sc=` by Script.
    (r"\p{Lu}\p{Ll}+", "Hello WORLD Привет", &[(0, 5), (12, 24)]),
    (r"\p{Han}+", "abc漢字def", &[(3, 9)]),
    (r"\pN+", "a½3", &[(1, 4)]),
    (r"\P{L}+", "ab12cd", &[(2, 4)]),
    (r"\p{Greek}", "a\u{300}", &[(1, 3)]),
    (r"\p{sc=Greek}", "a\u{300}", &[]),
    (r"\p{Script_Extensions=Hiragana}", "\u{3001}", &[(0, 3)]),
    (r"\p{gc!=Ll}", "aB", &[(1, 2)]),
    // Case-insensitive matching by simple case folding: `ß` and `ẞ` are
    // one, and neither is `SS`.
    ("(?i)straße", "STRASSE STRAẞE straße", &[(8, 16), (17, 24)]),
    ("(?i)k", "kK\u{212A}", &[(0, 1), (1, 2), (2, 5)]),
    // Folded before it is negated: none of the orbit, and the rest.
    ("(?i)[^k]", "kK\u{212A}x", &[(5, 6)]),
    ("(?i)σ", "Σσς", &[(0, 2), (2, 4), (4, 6)]),
    ("(?i)[a-c]+", "xAbCd", &[(1, 4)]),
    ("(?i)[^a]", "aAb", &[(2, 3)]),
    (r"(?i)\p{Lu}", "aB", &[(0, 1), (1, 2)]),
    // An escape or an ASCII class is folded once, then negated, and a set
    // operation takes its folded operands: every cased letter is in the
    // orbit of a lowercase one, so only `あ` is left of `\pL`.
    (r"(?i)\P{Lu}", "aB1", &[(2, 3)]),
    (r"(?i)\W", "aK_ !", &[(3, 4), (4, 5)]),
    (r"(?i)[\pL--\p{Ll}]", "aBあ", &[(2, 5)]),
    ("(?i)[[:^lower:]a]", "aB1\u{212A}ſ", &[(0, 1), (2, 3)]),
    ("a(?i)b|c", "aBC", &[(0, 2), (2, 3)]),
    ("(?i:a)a", "Aa AA", &[(0, 2)]),
    ("(?i)a(?-i)a", "Aa AA", &[(0, 2)]),
    // Bracket classes: ranges, nesting, ASCII classes and set operations.
    (r"[]a]+", "]a]b", &[(0, 3)]),
    (r"[a-]+", "a-b", &[(0, 2)]),
    (r"[a-c[x-z]]+", "abxyzd", &[(0, 5)]),
    (r"[[:digit:][:upper:]]+", "aB3c", &[(1, 3)]),
    (r"[[:^alpha:]]", "a1b", &[(1, 2)]),
    (r"[a-z&&[^aeiou]]+", "abcdefg", &[(1, 4), (5, 7)]),
    (r"[\p{Greek}--\p{Lu}]+", "αβΓδ", &[(0, 4), (6, 8)]),
    (r"[\d~~[0-4]]+", "0158x9", &[(2, 4), (5, 6)]),
    (r"[a&b]+", "a&b", &[(0, 3)]),
    (r"[\[\]]+", "[]", &[(0, 2)]),
    // The `x` flag: white space and comments are ignored, also in classes.
    ("(?x) a b # comment\n c", "abc", &[(0, 3)]),
    (r"(?x)a\ b", "a b", &[(0, 3)]),
    ("(?x)[a b]+", "ab a", &[(0, 2), (3, 4)]),
    ("(?x)a {2}", "aa", &[(0, 2)]),
];

/// `(pattern, text, what each group matched in the first match)`.
type Groups = &'static [Option<(usize, usize)>];
const CAPTURES: &[(&str, &str, Groups)] = &[
    ("(a)(b)?", "a", &[Some((0, 1)), Some((0, 1)), None]),
    (
        "(a|ab)(c|bcd)(d*)",
        "abcd",
        &[Some((0, 4)), Some((0, 1)), Some((1, 4)), Some((4, 4))],
    ),
    ("(a*)*", "b", &[Some((0, 0)), Some((0, 0))]),
    ("(a*)+", "b", &[Some((0, 0)), Some((0, 0))]),
    ("(a)*", "aaa", &[Some((0, 3)), Some((2, 3))]),
    ("(a){2}", "aa", &[Some((0, 2)), Some((1, 2))]),
    ("(a){0}b", "b", &[Some((0, 1)), None]),
    ("(a)|(b)", "b", &[Some((0, 1)), None, Some((0, 1))]),
    ("(a)|b", "b", &[Some((0, 1)), None]),
    (
        "((a)|b)+",
        "ab",
        &[Some((0, 2)), Some((1, 2)), Some((0, 1))],
    ),
    (
        "x(a+?)(a*)",
        "xaaa",
        &[Some((0, 4)), Some((1, 2)), Some((2, 4))],
    ),
    (
        r"(\w+)\s(\w+)",
        "hello world",
        &[Some((0, 11)), Some((0, 5)), Some((6, 11))],
    ),
    (
        r"(?<y>\d{4})-(?P<m>\d\d)",
        "on 2026-12",
        &[Some((3, 10)), Some((3, 7)), Some((8, 10))],
    ),
    ("(?:(a)|b)c", "bc", &[Some((0, 2)), None]),
];

/// `(pattern, the error's kind, its offset)`.
const ERRORS: &[(&str, ErrorKind, usize)] = &[
    ("(", ErrorKind::GroupUnclosed, 0),
    ("a(b(c)", ErrorKind::GroupUnclosed, 1),
    ("(?", ErrorKind::GroupUnclosed, 0),
    ("(?i", ErrorKind::GroupUnclosed, 0),
    (")", ErrorKind::GroupUnopened, 0),
    ("a)", ErrorKind::GroupUnopened, 1),
    ("*", ErrorKind::RepetitionMissing, 0),
    ("a|*", ErrorKind::RepetitionMissing, 2),
    ("(*)", ErrorKind::RepetitionMissing, 1),
    ("(?i)*", ErrorKind::RepetitionMissing, 4),
    ("{2}", ErrorKind::RepetitionMissing, 0),
    ("a{", ErrorKind::RepetitionCountInvalid, 1),
    ("a{x}", ErrorKind::RepetitionCountInvalid, 1),
    ("a{,3}", ErrorKind::RepetitionCountInvalid, 1),
    ("a{3,2}", ErrorKind::RepetitionCountInvalid, 1),
    ("a{2", ErrorKind::RepetitionCountInvalid, 1),
    ("a{1001}", ErrorKind::RepetitionCountTooLarge, 1),
    ("a{1,1001}", ErrorKind::RepetitionCountTooLarge, 1),
    ("a{99999999999}", ErrorKind::RepetitionCountTooLarge, 1),
    ("(?P<n>a)(?P<n>b)", ErrorKind::GroupNameDuplicate, 12),
    ("(?<1a>x)", ErrorKind::GroupNameInvalid, 3),
    ("(?<>x)", ErrorKind::GroupNameInvalid, 3),
    ("(?<a", ErrorKind::GroupNameInvalid, 3),
    ("(?<a-b>x)", ErrorKind::GroupNameInvalid, 3),
    ("(?)", ErrorKind::FlagsInvalid, 2),
    ("(?-)", ErrorKind::FlagsInvalid, 3),
    ("(?ii)", ErrorKind::FlagsInvalid, 3),
    ("(?i-i)", ErrorKind::FlagsInvalid, 4),
    ("(?--i)", ErrorKind::FlagsInvalid, 3),
    ("(?-:a)", ErrorKind::FlagsInvalid, 3),
    ("(?u)", ErrorKind::FlagUnrecognized('u'), 2),
    ("(?R)", ErrorKind::FlagUnrecognized('R'), 2),
    ("(?#c)", ErrorKind::FlagUnrecognized('#'), 2),
    ("(?>a)", ErrorKind::FlagUnrecognized('>'), 2),
    ("(?Px)", ErrorKind::FlagUnrecognized('P'), 2),
    ("\\", ErrorKind::EscapeUnexpectedEnd, 0),
    ("a\\", ErrorKind::EscapeUnexpectedEnd, 1),
    ("\\q", ErrorKind::EscapeUnrecognized('q'), 0),
    ("\\é", ErrorKind::EscapeUnrecognized('é'), 0),
    ("\\0", ErrorKind::EscapeUnrecognized('0'), 0),
    ("[\\b]", ErrorKind::EscapeUnrecognized('b'), 1),
    ("[\\A]", ErrorKind::EscapeUnrecognized('A'), 1),
    ("\\xZZ", ErrorKind::EscapeHexInvalid, 0),
    ("\\x4", ErrorKind::EscapeHexInvalid, 0),
    ("\\x{}", ErrorKind::EscapeHexInvalid, 0),
    ("\\x{41", ErrorKind::EscapeHexInvalid, 0),
    ("\\x{110000}", ErrorKind::EscapeHexInvalid, 0),
    ("\\x{123456789}", ErrorKind::EscapeHexInvalid, 0),
    ("\\u{D800}", ErrorKind::EscapeHexInvalid, 0),
    ("\\u12", ErrorKind::EscapeHexInvalid, 0),
    ("\\UFFFFFFFF", ErrorKind::EscapeHexInvalid, 0),
    ("[a", ErrorKind::ClassUnclosed, 0),
    ("[a[b]", ErrorKind::ClassUnclosed, 0),
    ("a[b[c", ErrorKind::ClassUnclosed, 3),
    ("[]", ErrorKind::ClassUnclosed, 0),
    ("[^]", ErrorKind::ClassUnclosed, 0),
    ("[z-a]", ErrorKind::ClassRangeInvalid, 1),
    ("[\\d-z]", ErrorKind::ClassRangeInvalid, 1),
    ("[a-\\d]", ErrorKind::ClassRangeInvalid, 1),
    ("\\p{", ErrorKind::PropertyInvalid, 0),
    ("\\p{}", ErrorKind::PropertyInvalid, 0),
    ("\\p", ErrorKind::PropertyInvalid, 0),
    ("\\p{Klingon}", ErrorKind::PropertyUnknown, 0),
    ("\\pZ\\p{Foo}", ErrorKind::PropertyUnknown, 3),
    ("\\p{Block=Basic_Latin}", ErrorKind::PropertyUnknown, 0),
    ("(a)\\1", ErrorKind::BackreferenceUnsupported, 3),
    ("(?P<n>a)(?P=n)", ErrorKind::BackreferenceUnsupported, 8),
    ("\\k<n>", ErrorKind::BackreferenceUnsupported, 0),
    ("(?=a)", ErrorKind::LookaroundUnsupported, 0),
    ("(?!a)", ErrorKind::LookaroundUnsupported, 0),
    ("(?<=a)", ErrorKind::LookaroundUnsupported, 0),
    ("(?<!a)", ErrorKind::LookaroundUnsupported, 0),
    ("\\b{start}", ErrorKind::AssertionUnsupported, 0),
    ("x\\B{end}", ErrorKind::AssertionUnsupported, 1),
    ("\\<", ErrorKind::AssertionUnsupported, 0),
    ("\\>", ErrorKind::AssertionUnsupported, 0),
];

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| panic!("{pattern:?}: {error}"))
}

#[test]
fn every_match_is_as_the_table_says() {
    for &(pattern, text, expected) in MATCHES {
        let regex = compile(pattern);
        let found: Vec<(usize, usize)> = regex
            .find_iter(text)
            .map(|m| (m.start(), m.end()))
            .collect();
        assert_eq!(found, expected, "{pattern:?} in {text:?}");
        // The first match, and whether there is one, agree.
        let first = regex.find(text).map(|m| (m.start(), m.end()));
        assert_eq!(first, expected.first().copied(), "{pattern:?} in {text:?}");
        assert_eq!(
            regex.is_match(text),
            !expected.is_empty(),
            "{pattern:?} in {text:?}"
        );
    }
}

#[test]
fn every_capture_is_as_the_table_says() {
    for &(pattern, text, expected) in CAPTURES {
        let regex = compile(pattern);
        assert_eq!(regex.captures_len(), expected.len(), "{pattern:?}");
        let captures = regex
            .captures(text)
            .unwrap_or_else(|| panic!("{pattern:?} does not match {text:?}"));
        let found: Vec<Option<(usize, usize)>> = (0..expected.len())
            .map(|index| captures.get(index).map(|m| (m.start(), m.end())))
            .collect();
        assert_eq!(found, expected, "{pattern:?} in {text:?}");
        assert_eq!(captures.get(expected.len()), None, "{pattern:?}");
    }
}

#[test]
fn every_refused_pattern_gives_its_error() {
    for &(pattern, kind, offset) in ERRORS {
        assert_eq!(
            Regex::new(pattern).map(|regex| regex.as_str().to_owned()),
            Err(RegexError::Pattern { offset, kind }),
            "{pattern:?}"
        );
    }
}

#[test]
fn groups_are_found_by_name() {
    let regex = compile(r"(?<year>\d+)-(\d+)-(?P<day>\d+)");
    assert_eq!(regex.capture_index("year"), Some(1));
    assert_eq!(regex.capture_index("day"), Some(3));
    assert_eq!(regex.capture_index("month"), None);
    assert_eq!(
        regex.capture_names().collect::<Vec<_>>(),
        [None, Some("year"), None, Some("day")]
    );
    assert_eq!(regex.as_str(), r"(?<year>\d+)-(\d+)-(?P<day>\d+)");
    assert_eq!(
        format!("{regex:?}"),
        r#"Regex("(?<year>\\d+)-(\\d+)-(?P<day>\\d+)")"#
    );
}

#[test]
fn a_start_offset_keeps_the_text_before_it() {
    let regex = compile(r"\bb");
    // `\b` sees the `a` before offset 1, so `b` there is not at a boundary.
    assert_eq!(regex.find_at("ab b", 1), Ok(Some(found(3, 4))));
    let start = compile(r"\Ab");
    assert_eq!(start.find_at("ab", 1), Ok(None));
    let line = compile("(?m)^b");
    assert_eq!(line.find_at("a\nb", 1), Ok(Some(found(2, 3))));
    assert_eq!(compile("").find_at("ab", 2), Ok(Some(found(2, 2))));
}

#[test]
fn a_start_outside_the_text_is_an_error() {
    let regex = compile("a");
    assert_eq!(
        regex.find_at("aé", 4),
        Err(RegexError::StartPastEnd { start: 4, len: 3 })
    );
    assert_eq!(
        regex.find_at("aé", 2),
        Err(RegexError::StartInsideChar { start: 2 })
    );
    assert_eq!(
        regex.captures_at("aé", 9),
        Err(RegexError::StartPastEnd { start: 9, len: 3 })
    );
    assert_eq!(
        regex.find_in_chunks(["a", "é"], 2),
        Err(RegexError::StartInsideChar { start: 2 })
    );
}

fn found(start: usize, end: usize) -> cargobay_regex::Match {
    compile(&format!("(?s).{{{}}}", end - start))
        .find_at(&"x".repeat(end), start)
        .ok()
        .flatten()
        .unwrap_or_else(|| panic!("no match {start}..{end}"))
}

#[test]
fn a_match_reports_its_range() {
    let m = compile("bc").find("abcd").unwrap();
    assert_eq!(
        (m.start(), m.end(), m.range(), m.len(), m.is_empty()),
        (1, 3, 1..3, 2, false)
    );
    let empty = compile("x*").find("ab").unwrap();
    assert_eq!(
        (empty.range(), empty.len(), empty.is_empty()),
        (0..0, 0, true)
    );
}

#[test]
fn options_are_the_flags_at_the_start() {
    use cargobay_regex::{Limits, Options};
    let with = |set: fn(&mut Options), pattern: &str| {
        let mut options = Options::default();
        set(&mut options);
        Regex::with_options(pattern, options, Limits::DEFAULT).unwrap()
    };
    assert!(with(|o| o.case_insensitive = true, "abc").is_match("ABC"));
    assert!(with(|o| o.multi_line = true, "^b").is_match("a\nb"));
    assert!(with(|o| o.dot_matches_new_line = true, "a.b").is_match("a\nb"));
    assert_eq!(
        with(|o| o.swap_greed = true, "a+")
            .find("aaa")
            .unwrap()
            .range(),
        0..1
    );
    assert!(with(|o| o.ignore_whitespace = true, "a b").is_match("ab"));
    // The pattern can still turn a flag off.
    assert!(!with(|o| o.case_insensitive = true, "(?-i)abc").is_match("ABC"));
}

#[test]
fn a_regex_is_shared_between_threads() {
    let regex = Regex::new(r"\d+").unwrap();
    let texts = ["a 1", "22 b", "c"];
    let found: Vec<Option<(usize, usize)>> = std::thread::scope(|scope| {
        let workers: Vec<_> = texts
            .iter()
            .map(|text| scope.spawn(|| regex.find(text).map(|m| (m.start(), m.end()))))
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect()
    });
    assert_eq!(found, [Some((2, 3)), Some((0, 2)), None]);
}
