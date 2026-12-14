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

//! A regular expression engine that takes time linear in the text for
//! every pattern: a parser, a Thompson NFA and a Pike VM, with Unicode's
//! general categories, scripts and simple case folding.
//!
//! It is part of Cargobay, where search, vim mode and the language packs'
//! lexers use it; it depends on nothing but `std`. The design is in
//! `docs/subsystems/text-and-formats.md`, and ADR-0084 records its syntax,
//! its input and its Unicode data.
//!
//! # The parts
//!
//! - [`Regex`]: a compiled pattern, and its searches: [`Regex::is_match`],
//!   [`Regex::find`], [`Regex::find_iter`] and [`Regex::captures`], each
//!   over a `&str`, and [`Regex::find_in_chunks`],
//!   [`Regex::captures_in_chunks`] and [`Regex::find_iter_in_chunks`] over
//!   a text given as `&str` chunks, such as a rope's.
//! - [`Match`] and [`Captures`]: what a search found, as byte offsets into
//!   the whole text.
//! - [`Options`]: the flags a pattern starts with.
//! - [`Limits`]: the bounds a pattern must stay within.
//! - [`RegexError`] and [`ErrorKind`]: what went wrong.
//!
//! # Example
//!
//! ```
//! use cargobay_regex::Regex;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let date = Regex::new(r"(?<year>\d{4})-(?<month>\d{2})")?;
//! let text = "Released 2026-12, patched 2027-01.";
//! let found: Vec<&str> = date.find_iter(text).map(|m| &text[m.range()]).collect();
//! assert_eq!(found, ["2026-12", "2027-01"]);
//!
//! let captures = date.captures(text).ok_or("no match")?;
//! let year = date.capture_index("year").and_then(|i| captures.get(i));
//! assert_eq!(year.map(|m| &text[m.range()]), Some("2026"));
//!
//! // The same search over a text in pieces, as a rope holds it.
//! let chunks = ["Released 20", "26-1", "2, patched"];
//! let first = date.find_in_chunks(chunks, 0)?.ok_or("no match")?;
//! assert_eq!(first.range(), 9..16);
//! # Ok(())
//! # }
//! ```
//!
//! # Syntax
//!
//! Patterns follow the syntax of Rust's `regex` crate, and its rule for
//! which match wins: the leftmost, and of those starting there, the one
//! the pattern prefers (the first alternative; the most repetitions for a
//! greedy operator, the fewest for a lazy one). `\d`, `\s`, `\w` and `\b`
//! follow Unicode. The differences (ADR-0084):
//!
//! - `.` matches neither LF nor CR without the `s` flag, and with `m`, `^`
//!   and `$` treat LF, CR LF and a lone CR as line ends, as Cargobay's
//!   lines do (ADR-0019).
//! - Backreferences, lookahead and lookbehind are refused, which is what
//!   keeps every search linear; so are the flags `u` and `R`, and `\b{..}`,
//!   `\B{..}`, `\<` and `\>`.
//!
//! # Limits
//!
//! Every pattern is compiled within a [`Limits`]: its length, how deeply it
//! nests, its counted repetitions, and the size of its program and of the
//! work of making its classes. The time and memory a hostile pattern takes
//! to compile grow only with those, and a pattern past one is refused with
//! an [`ErrorKind`]. Searching never fails, and a start offset past the end
//! or inside a character is an error, never a panic.

// rustdoc does not apply the workspace `unsafe_code = "deny"` to doc tests,
// so this forbids `unsafe` in them, README examples included (ADR-0036).
// `cargo xtask unsafe-audit` enforces that this line is here.
#![doc(test(attr(forbid(unsafe_code))))]

mod class;
mod compile;
mod error;
mod hir;
mod input;
mod limits;
mod parse;
mod regex;
mod unicode;
mod vm;

pub use error::{ErrorKind, RegexError};
pub use limits::Limits;
pub use regex::{Captures, FindIter, Match, Options, Regex};

/// The version of Unicode whose properties and case folding patterns
/// follow: Unicode 18.0.0, `std`'s on Rust 1.100.0 (ADR-0084).
pub const UNICODE_VERSION: (u8, u8, u8) = unicode::UNICODE_VERSION;

// The README's examples are compiled as doc tests too.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
