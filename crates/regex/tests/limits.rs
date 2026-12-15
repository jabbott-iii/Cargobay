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

//! Each [`Limits`] bound refuses the first value over it, and searches of
//! pathological patterns take time linear in the text (ADR-0084, ADR-0081).

use cargobay_core::testing::cost::check_ratio;
use cargobay_regex::{ErrorKind, Limits, Options, Regex, RegexError};

fn with_limits(pattern: &str, set: impl FnOnce(&mut Limits)) -> Result<Regex, RegexError> {
    let mut limits = Limits::DEFAULT;
    set(&mut limits);
    Regex::with_options(pattern, Options::default(), limits)
}

fn refused(offset: usize, kind: ErrorKind) -> Result<(), RegexError> {
    Err(RegexError::Pattern { offset, kind })
}

#[test]
fn the_pattern_length_is_bounded() {
    let set = |limits: &mut Limits| limits.max_pattern_bytes = 4;
    assert!(with_limits("abcd", set).is_ok());
    assert_eq!(
        with_limits("abcde", set).map(drop),
        refused(0, ErrorKind::PatternTooLong)
    );
    // Counted in bytes: `é` is two.
    assert_eq!(
        with_limits("abcé", set).map(drop),
        refused(0, ErrorKind::PatternTooLong)
    );
    let long = "a".repeat(Limits::DEFAULT.max_pattern_bytes + 1);
    assert_eq!(
        Regex::new(&long).map(drop),
        refused(0, ErrorKind::PatternTooLong)
    );
}

#[test]
fn nesting_is_bounded() {
    let two = |limits: &mut Limits| limits.max_depth = 2;
    assert!(with_limits("((a))", two).is_ok());
    assert!(with_limits("(a)*", two).is_ok());
    assert!(with_limits("[[a]]", two).is_ok());
    assert_eq!(
        with_limits("(((a)))", two).map(drop),
        refused(2, ErrorKind::NestingTooDeep)
    );
    assert_eq!(
        with_limits("((a)*)", two).map(drop),
        refused(4, ErrorKind::NestingTooDeep)
    );
    assert_eq!(
        with_limits("a**", |l| l.max_depth = 1).map(drop),
        refused(2, ErrorKind::NestingTooDeep)
    );
    assert_eq!(
        with_limits("([a])", |l| l.max_depth = 1).map(drop),
        refused(1, ErrorKind::NestingTooDeep)
    );
    assert_eq!(
        with_limits("[[[a]]]", two).map(drop),
        refused(2, ErrorKind::NestingTooDeep)
    );
    assert_eq!(
        with_limits("(a)", |l| l.max_depth = 0).map(drop),
        refused(0, ErrorKind::NestingTooDeep)
    );
    // The default, 128, at the edge.
    let depth = Limits::DEFAULT.max_depth;
    let nested = |n: usize| format!("{}a{}", "(".repeat(n), ")".repeat(n));
    assert!(Regex::new(&nested(depth)).is_ok());
    assert_eq!(
        Regex::new(&nested(depth + 1)).map(drop),
        refused(depth, ErrorKind::NestingTooDeep)
    );
}

#[test]
fn counted_repetition_is_bounded() {
    let five = |limits: &mut Limits| limits.max_repeat = 5;
    assert!(with_limits("a{5}", five).is_ok());
    assert!(with_limits("a{0,5}", five).is_ok());
    assert_eq!(
        with_limits("a{6}", five).map(drop),
        refused(1, ErrorKind::RepetitionCountTooLarge)
    );
    assert_eq!(
        with_limits("a{1,6}", five).map(drop),
        refused(1, ErrorKind::RepetitionCountTooLarge)
    );
    assert_eq!(
        with_limits("a{6,}", five).map(drop),
        refused(1, ErrorKind::RepetitionCountTooLarge)
    );
    assert!(Regex::new("a{1000}").is_ok());
}

#[test]
fn the_compiled_size_is_bounded() {
    // `a` is four instructions (two saves, the character and the match),
    // each counting 76 bytes without groups on a 64-bit target.
    let at_most = |bytes: usize| move |limits: &mut Limits| limits.max_size = bytes;
    assert!(with_limits("a", at_most(4 * 76)).is_ok());
    assert_eq!(
        with_limits("a", at_most(4 * 76 - 1)).map(drop),
        refused(0, ErrorKind::TooLarge)
    );
    // A class counts 8 bytes for each of its ranges.
    assert!(with_limits("[ac]", at_most(4 * 76 + 16)).is_ok());
    assert_eq!(
        with_limits("[ac]", at_most(4 * 76 + 15)).map(drop),
        refused(0, ErrorKind::TooLarge)
    );
    // A group's slots count in every instruction.
    assert!(with_limits("(a)", at_most(6 * 108)).is_ok());
    assert_eq!(
        with_limits("(a)", at_most(6 * 108 - 1)).map(drop),
        refused(0, ErrorKind::TooLarge)
    );
    // Copies of counted repetitions multiply.
    assert_eq!(
        Regex::new("a{1000}{1000}").map(drop),
        refused(0, ErrorKind::TooLarge)
    );
    assert_eq!(
        Regex::new(r"\w{1000}{1000}").map(drop),
        refused(0, ErrorKind::TooLarge)
    );
}

/// `count` copies of `unit`.
fn text(unit: &str, count: usize) -> String {
    unit.repeat(count)
}

/// Checks that searching ten times the text takes less than 30 times as
/// long, where a backtracking engine takes exponential time.
fn linear(name: &str, pattern: &str, unit: &str) {
    let regex = Regex::new(pattern).unwrap_or_else(|error| panic!("{pattern}: {error}"));
    let (small, large) = (text(unit, 2_000), text(unit, 20_000));
    check_ratio(name, 30.0, || regex.find(&small), || regex.find(&large));
}

#[test]
fn nested_stars_take_linear_time() {
    linear("(a*)*b on a run of a", "(a*)*b", "a");
}

#[test]
fn overlapping_alternatives_take_linear_time() {
    linear("(a|a)*b on a run of a", "(a|a)*b", "a");
    linear("(a|aa)+c on a run of a", "(a|aa)+c", "a");
}

#[test]
fn nested_pluses_take_linear_time() {
    linear("(x+x+)+y on a run of x", "(x+x+)+y", "x");
}

#[test]
fn optional_prefixes_take_linear_time() {
    // `a?{n}a{n}` on `a{n}` is exponential for a backtracker.
    linear("(?:a?){20}a{20}b on a run of a", "(?:a?){20}a{20}b", "a");
}

#[test]
fn unicode_classes_take_linear_time() {
    linear(r"(\w+\s?)*! on words", r"(\w+\s?)*!", "héllo wörld ");
}

#[test]
fn many_matches_take_linear_time() {
    let regex = Regex::new("a").unwrap();
    let (small, large) = (text("ab", 20_000), text("ab", 200_000));
    check_ratio(
        "find_iter over one match in every two bytes",
        30.0,
        || regex.find_iter(&small).count(),
        || regex.find_iter(&large).count(),
    );
}

#[test]
fn chunked_searches_take_linear_time() {
    let regex = Regex::new("(a|aa)*b").unwrap();
    let (small, large) = (text("a", 4_000), text("a", 40_000));
    let chunks = |text: &str| -> Vec<String> {
        text.as_bytes()
            .chunks(64)
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
            .collect()
    };
    let (small, large) = (chunks(&small), chunks(&large));
    check_ratio(
        "(a|aa)*b over 64-byte chunks",
        30.0,
        || regex.find_in_chunks(small.iter().map(String::as_str), 0),
        || regex.find_in_chunks(large.iter().map(String::as_str), 0),
    );
}

/// Checks that compiling `hostile` gives `expected` and takes less than
/// ten times as long as compiling `plain`, a pattern of the same length
/// without what made `hostile` costly, which compiles.
fn costs_as_little_as(name: &str, plain: &str, hostile: &str, expected: Result<(), ErrorKind>) {
    assert!(Regex::new(plain).is_ok(), "{name}: the plain pattern");
    let outcome = Regex::new(hostile).map(drop).map_err(|error| match error {
        RegexError::Pattern { kind, .. } => kind,
        other => panic!("{name}: {other}"),
    });
    assert_eq!(outcome, expected, "{name}");
    check_ratio(name, 10.0, || Regex::new(plain), || Regex::new(hostile));
}

#[test]
fn a_class_escape_is_built_once_however_often_it_is_written() {
    // Each `\w` was made and folded anew: 8,000 `(?i)\w` took 1,737 times
    // as long as 8,000 `(?i)x`.
    // Each pattern is 60,000 bytes of `unit`, the plain one of `x`.
    let fill = |unit: &str| unit.repeat(60_000 / unit.len());
    for unit in [r"\w", r"\p{L}", r"\p{Greek}", r"\pL\p{gc=L}\p{Letter}"] {
        let hostile = fill(unit);
        let plain = "x".repeat(hostile.len());
        let (hostile, plain) = (format!("(?i){hostile}"), format!("(?i){plain}"));
        costs_as_little_as(&format!("(?i){unit}"), &plain, &hostile, Ok(()));
    }
    // In a class too.
    costs_as_little_as(
        r"(?i)[\w\w...]",
        &format!("(?i)[{}]", "x".repeat(60_000)),
        &format!("(?i)[{}]", fill(r"\w")),
        Ok(()),
    );
}

#[test]
fn a_class_shared_by_many_branches_is_looked_at_once_for_its_first_bytes() {
    // Each branch's copy of the class marked its ranges again when the
    // compiler found the bytes a match can start with: in a test build,
    // `(?:\w|\w|...)` took 89 times as long to compile as `(?:xx|xx|...)`.
    // Each pattern is about 60,000 bytes, the plain one of literals as long
    // as the class escape.
    let branches = |unit: &str| {
        let count = 60_000 / (unit.len() + 1);
        format!("(?:{})", vec![unit; count].join("|"))
    };
    for unit in [r"\w", r"\pL"] {
        costs_as_little_as(
            &format!("(?:{unit}|{unit}|...)"),
            &branches(&"x".repeat(unit.len())),
            &branches(unit),
            Ok(()),
        );
    }
}

#[test]
fn making_classes_is_bounded_by_the_size_limit() {
    // Each class written with `\w` and another item is made anew from
    // `\w`'s 817 ranges, though `[\wx]` comes to `\w` itself: about 640 of
    // them reach the limit, which refuses the pattern as soon as it does.
    let brackets = |unit: &str| unit.repeat(4_000);
    costs_as_little_as(
        r"(?i)[\wx]",
        &format!("(?i){}", brackets("[yx]")),
        &format!("(?i){}", brackets(r"[\wx]")),
        Err(ErrorKind::TooLarge),
    );
    // Set operations between large classes count too.
    costs_as_little_as(
        r"[\w--\d--\d...]",
        &format!("[a{}]", "--b".repeat(8_000)),
        &format!("[\\w{}]", r"--\d".repeat(8_000)),
        Err(ErrorKind::TooLarge),
    );
    // Under the limit, the same classes are made.
    let at_most = |bytes: usize| move |limits: &mut Limits| limits.max_size = bytes;
    assert!(with_limits(r"[\wx][\wy]", at_most(1 << 20)).is_ok());
    assert_eq!(
        with_limits(r"[\wx][\wy]", at_most(8 << 10)).map(drop),
        refused(0, ErrorKind::TooLarge)
    );
}

#[test]
fn folding_a_class_counts_against_the_size_limit() {
    // Folding `[A-\u{FFFF}]` reads every orbit in its range, thousands of
    // them, though it comes back as a few ranges: uncounted, these took
    // 1.1 s, 232 times as long as the plain pattern, optimized. Each class
    // here has its own range, so none is the same class as another.
    let ends: Vec<char> = (0x800..=0xFFFFu32)
        .rev()
        .filter_map(char::from_u32)
        .take(7_500)
        .collect();
    let range = |n: usize, high: char| format!("{}-{high}", (b'A' + (n % 26) as u8) as char);
    let classes: String = ends
        .iter()
        .enumerate()
        .map(|(n, &high)| format!("[{}]", range(n, high)))
        .collect();
    costs_as_little_as(
        r"(?i)[A-\u{FFFF}]...",
        &format!("(?i){}", "[yxwvu]".repeat(7_500)),
        &format!("(?i){classes}"),
        Err(ErrorKind::TooLarge),
    );
    // And as the operands of one class.
    let operands: Vec<String> = ends
        .iter()
        .enumerate()
        .map(|(n, &high)| range(n, high))
        .collect();
    costs_as_little_as(
        r"(?i)[A-\u{FFFF}&&...]",
        &format!("(?i)[{}]", vec!["yxwvu"; 7_500].join("&&")),
        &format!("(?i)[{}]", operands.join("&&")),
        Err(ErrorKind::TooLarge),
    );
    // Without `i` nothing is folded, so the same classes cost little.
    assert!(Regex::new(&classes).is_ok());
}

#[test]
fn a_class_is_not_looked_up_again_for_each_copy() {
    // Each copy of `\w` hashed its class: `\w{1000}{20}` took 286 times as
    // long as `[a]{1000}{20}`.
    costs_as_little_as(r"\w{1000}{20}", "[a]{1000}{20}", r"\w{1000}{20}", Ok(()));
}

#[test]
fn parts_that_match_only_the_empty_string_cost_nothing_in_each_copy() {
    // Each copy walked every part again: 2,000 `a{0}` took 2,227 times as
    // long as none.
    let copies = |inside: String| format!("(?:{inside}a){{1000}}{{20}}");
    let plain = copies(String::new());
    for (name, unit) in [("a{0}", "a{0}"), ("(?:)", "(?:)"), ("(?:a{0})", "(?:a{0})")] {
        costs_as_little_as(name, &plain, &copies(unit.repeat(2_000)), Ok(()));
    }
    // Nor does `{1}`, however deeply it nests.
    costs_as_little_as(
        "a{1}{1}...",
        &plain,
        &format!("(?:a{}){{1000}}{{20}}", "{1}".repeat(100)),
        Ok(()),
    );
}

#[test]
fn named_groups_take_linear_time_to_compile() {
    // Each name is checked against the others for a duplicate.
    let groups = |count: usize| -> String { (0..count).map(|n| format!("(?<g{n}>a)")).collect() };
    let (small, large) = (groups(600), groups(6_000));
    check_ratio(
        "6,000 named groups against 600",
        30.0,
        || Regex::new(&small),
        || Regex::new(&large),
    );
}

#[test]
fn a_long_literal_prefix_costs_no_more_than_the_vm() {
    // The skip looked for the whole prefix at each place near a chunk's
    // end: this took 27.8 times as long as the search without a prefix.
    let literal = "a".repeat(1_000);
    let with_prefix = Regex::new(&literal).unwrap();
    let without = Regex::new(&format!("[a]{}", &literal[1..])).unwrap();
    // 1,024 chunks: since ADR-0086 the search without a prefix skips to the
    // bytes a match can start with, so over 64 chunks it took under a
    // millisecond, too short a yardstick on a busy machine. The ratio does
    // not depend on how many chunks there are.
    let chunks = vec!["b".repeat(3_000); 1_024];
    let search = |regex: &Regex| regex.find_in_chunks(chunks.iter().map(String::as_str), 0);
    assert_eq!(search(&with_prefix), Ok(None));
    assert_eq!(search(&without), Ok(None));
    check_ratio(
        "a 1,000-byte literal over 3,000-byte chunks",
        5.0,
        || search(&without),
        || search(&with_prefix),
    );
}

#[test]
fn the_deepest_patterns_fit_a_worker_threads_stack() {
    // Compiling and dropping a pattern recurse a few levels for each level
    // of nesting. A spawned thread has a 2 MiB stack, and this test runs
    // unoptimized, where frames are largest. `Limits::max_depth` documents
    // 256 as the most this holds for: twice the default.
    let depth = 256;
    let limits = {
        let mut limits = Limits::DEFAULT;
        limits.max_depth = depth;
        limits
    };
    let half = depth / 2;
    let patterns = [
        format!("{}a{}", "(".repeat(depth), ")".repeat(depth)),
        format!("a{}", "*".repeat(depth)),
        format!("{}b{}", "(?:a|".repeat(depth), ")".repeat(depth)),
        format!("{}a{}", "[".repeat(depth), "]".repeat(depth)),
        format!("{}a{}", "(".repeat(half), ")*".repeat(half)),
        format!("{}a{}", "(?i:".repeat(half), ")?".repeat(half)),
        format!("{}b{}", "(xa|y".repeat(half), ")*".repeat(half)),
    ];
    let worker = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            for pattern in &patterns {
                let regex = Regex::with_options(pattern, Options::default(), limits)
                    .unwrap_or_else(|error| panic!("{pattern}: {error}"));
                assert!(regex.find("xaab").is_some(), "{pattern}");
                assert!(regex.captures("xaab").is_some(), "{pattern}");
                drop(regex);
                // One more level is refused before anything recurses.
                let deeper = format!("({pattern})");
                assert!(
                    Regex::with_options(&deeper, Options::default(), limits).is_err(),
                    "{deeper}"
                );
            }
        })
        .unwrap();
    worker.join().unwrap();
}
