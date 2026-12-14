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

//! The second set of `cargo xtask ucd`: `cargobay-regex`'s tables for
//! `\p{..}` and case-insensitive matching (ADR-0084).
//!
//! The inputs are five official Unicode 18.0.0 files in [`DIR`], with the
//! license, each pinned in [`PINS`], and checked and walked as the grapheme
//! set's are. They give:
//!
//! - `PropertyValueAliases.txt`: the names of each General_Category value
//!   (the 30 of [`CATEGORIES`], in that order the bits of a mask) and of
//!   each group of them (`L`, `LC`, ...), whose members its comment lists;
//!   and the names of each script, numbered in the file's order;
//! - `DerivedGeneralCategory.txt`: the category of every code point, each
//!   exactly once;
//! - `Scripts.txt`: the script of every code point it lists, by long name;
//!   the rest are `Unknown`;
//! - `ScriptExtensions.txt`: the scripts, by short name, of each code point
//!   whose Script_Extensions is not just its Script;
//! - `CaseFolding.txt`: its `C` and `S` lines, simple case folding, which
//!   group the code points into orbits: a value and every code point that
//!   folds to it.
//!
//! Each file's first line, and its `@missing` default where it has one,
//! must be the expected ones; every data line must parse and name known
//! values; no code point may get one property twice; and each `# Total code
//! points: N` line must count the code points kept since the one before it.
//! A name, matched loosely (ASCII lowercase, without spaces, `_` and `-`),
//! may not name both a category and a script, nor a category or a script
//! twice with different meanings; and a value that a code point folds to
//! may not fold again.

use std::collections::{BTreeMap, BTreeSet};

use super::{CODE_POINTS, Set, code_point, each_line, fields_error, first_line, has_line, header};
use crate::error::Error;

/// The directory of the inputs, relative to the repository root.
const DIR: &str = "crates/regex/ucd/18.0.0";

/// The generated file, relative to the repository root.
pub(crate) const OUTPUT: &str = "crates/regex/src/unicode/tables.rs";

/// The directory of [`OUTPUT`].
const OUTPUT_DIR: &str = "crates/regex/src/unicode";

/// The Unicode version of [`DIR`].
const VERSION: &str = "18.0.0";

/// The General_Category file.
const CATEGORY_FILE: &str = "DerivedGeneralCategory.txt";

/// The Script file.
const SCRIPT_FILE: &str = "Scripts.txt";

/// The Script_Extensions file.
const EXTENSIONS_FILE: &str = "ScriptExtensions.txt";

/// The case folding file.
const FOLDING_FILE: &str = "CaseFolding.txt";

/// The file of every property value's names.
const ALIASES_FILE: &str = "PropertyValueAliases.txt";

/// Each input and the SHA-256 of the official file, computed once from the
/// bytes downloaded on 2026-12-14 with `sha256sum` and checked here with
/// `cargobay_core::hash::sha256` (ADR-0084). The license is pinned too, so
/// that it cannot change unnoticed either.
const PINS: [(&str, &str); 6] = [
    (
        CATEGORY_FILE,
        "d6b151d2d40ee9b1876d26f417980f45ffae47b6055ccf7203cb31f07a030f94",
    ),
    (
        SCRIPT_FILE,
        "0071fd81b6aeae25f6e8bce8efec3066a6476a91b49bdb2f52dc76e817862a6a",
    ),
    (
        EXTENSIONS_FILE,
        "5c9d34a922f687726f2a8bcf57d49f905987e51f1b21b58c95a00fbe255cec23",
    ),
    (
        FOLDING_FILE,
        "a004797658a457bec4dc11683e39f69249ea3b595b752dbea6721c4c9f587b0d",
    ),
    (
        ALIASES_FILE,
        "06c4c8eaf7b0bf34abe73b113da1215bd784ac254d4c223600b90267caa4bbbd",
    ),
    (
        "license.txt",
        "e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96",
    ),
];

/// The set `cargo xtask ucd` checks and writes.
pub(super) const SET: Set = Set {
    dir: DIR,
    output: OUTPUT,
    output_dir: OUTPUT_DIR,
    pins: &PINS,
    build,
};

/// Every General_Category value, by its short name, in the order of the
/// variants of `cargobay-regex`'s `unicode::GeneralCategory`, which the
/// generated file names: a value's place is its bit in a mask. A value
/// that `PropertyValueAliases.txt` adds or drops is an error, so that the
/// enum is changed with it.
const CATEGORIES: [&str; 30] = [
    "Cc", "Cf", "Cn", "Co", "Cs", "Ll", "Lm", "Lo", "Lt", "Lu", "Mc", "Me", "Mn", "Nd", "Nl", "No",
    "Pc", "Pd", "Pe", "Pf", "Pi", "Po", "Ps", "Sc", "Sk", "Sm", "So", "Zl", "Zp", "Zs",
];

/// The place of `Cn`, unassigned, in [`CATEGORIES`]: the category the
/// generated ranges leave out.
const UNASSIGNED: u8 = 2;

/// The script of each code point `Scripts.txt` does not list.
const UNKNOWN: &str = "Zzzz";

/// What a loose name names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    /// General_Category values: one bit for each of [`CATEGORIES`].
    Categories(u32),
    /// A script, by its number.
    Script(u8),
}

/// What `PropertyValueAliases.txt` says about the two properties.
#[derive(Debug, PartialEq, Eq)]
struct Aliases {
    /// Every loose name and what it names, sorted.
    names: BTreeMap<String, Named>,
    /// Each script's short and long name, by number.
    scripts: Vec<(String, String)>,
}

/// [`SET`]'s tables from its six inputs, in [`PINS`]' order, and their
/// note.
///
/// # Errors
///
/// [`Error::Doc`] naming the file and line for anything a file must not
/// have (see the module docs), or naming [`DIR`] (line 0) for a code point
/// without a category.
fn build(texts: &[String]) -> Result<(String, String), Error> {
    let [categories, scripts, extensions, folding, aliases, _] = texts else {
        unreachable!("`generate` passes one text for each of the six pins");
    };
    let aliases = parse_aliases(aliases)?;
    let categories = parse_categories(categories)?;
    let scripts = parse_scripts(scripts, &aliases)?;
    let extensions = parse_extensions(extensions, &aliases)?;
    let orbits = parse_folding(folding)?;
    let tables = Tables {
        categories: ranges(&categories, |value| value != UNASSIGNED),
        scripts: ranges(&scripts, |value| value != NO_SCRIPT),
        extensions: extension_ranges(&extensions),
        orbits,
    };
    let note = format!(
        "{} category ranges, {} script ranges, {} script extension ranges, {} case orbit \
         entries (Unicode {VERSION})",
        tables.categories.len(),
        tables.scripts.len(),
        tables.extensions.len(),
        tables.orbits.len()
    );
    Ok((render(&tables, &aliases), note))
}

/// The generated ranges.
#[derive(Debug, PartialEq, Eq)]
struct Tables {
    /// `(first, last, category)`, without `Cn`.
    categories: Vec<(u32, u32, u8)>,
    /// `(first, last, script)`, without `Unknown`.
    scripts: Vec<(u32, u32, u8)>,
    /// `(first, last, scripts)`.
    extensions: Vec<(u32, u32, Vec<u8>)>,
    /// `(code point, next in its orbit)`, sorted.
    orbits: Vec<(u32, u32)>,
}

/// The loose form of a property value's name: ASCII lowercase, without
/// spaces, `_` and `-`. `cargobay-regex` matches `\p{..}` names this way.
fn loose(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The `gc` and `sc` lines of `PropertyValueAliases.txt`.
///
/// # Errors
///
/// [`Error::Doc`] for a wrong first line; a `gc` or `sc` line with fewer
/// than three fields; a category not in [`CATEGORIES`], or one of them
/// missing or listed twice; a group whose comment does not list known
/// categories; a name that is not ASCII, or that names two things; more
/// than 255 scripts, or no [`UNKNOWN`].
fn parse_aliases(text: &str) -> Result<Aliases, Error> {
    first_line(
        DIR,
        ALIASES_FILE,
        text,
        &format!("# PropertyValueAliases-{VERSION}.txt"),
    )?;
    let doc = |line: usize, detail: String| Error::Doc {
        path: format!("{DIR}/{ALIASES_FILE}"),
        line,
        detail,
    };
    let mut aliases = Aliases {
        names: BTreeMap::new(),
        scripts: Vec::new(),
    };
    let mut seen = [false; CATEGORIES.len()];
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let (data, comment) = line.split_once('#').unwrap_or((line, ""));
        let fields: Vec<&str> = data.trim().split(';').map(str::trim).collect();
        let property = fields[0];
        if property != "gc" && property != "sc" {
            continue;
        }
        let [_, short, long, ..] = fields.as_slice() else {
            return Err(doc(number, fields_error(3, fields.len())));
        };
        let named = if property == "gc" {
            match CATEGORIES.iter().position(|value| value == short) {
                Some(place) if seen[place] => {
                    return Err(doc(number, format!("category `{short}` is listed twice")));
                }
                Some(place) => {
                    seen[place] = true;
                    Named::Categories(1 << place)
                }
                None => Named::Categories(group(short, comment).map_err(|e| doc(number, e))?),
            }
        } else {
            // `NO_SCRIPT` is not a script's number.
            let script = match u8::try_from(aliases.scripts.len()) {
                Ok(script) if script != NO_SCRIPT => script,
                _ => return Err(doc(number, "more than 255 scripts".to_string())),
            };
            aliases
                .scripts
                .push(((*short).to_string(), (*long).to_string()));
            Named::Script(script)
        };
        for name in &fields[1..] {
            add_name(&mut aliases.names, name, named).map_err(|e| doc(number, e))?;
        }
    }
    if let Some(place) = seen.iter().position(|&seen| !seen) {
        return Err(doc(
            0,
            format!("category `{}` is not listed", CATEGORIES[place]),
        ));
    }
    if !aliases.scripts.iter().any(|(short, _)| short == UNKNOWN) {
        return Err(doc(0, format!("script `{UNKNOWN}` is not listed")));
    }
    Ok(aliases)
}

/// The categories of a group, `short`, from its line's `comment`: its
/// members, separated by `|`, each one of [`CATEGORIES`].
fn group(short: &str, comment: &str) -> Result<u32, String> {
    let members: Vec<&str> = comment.split('|').map(str::trim).collect();
    let mut mask = 0;
    for member in &members {
        let Some(place) = CATEGORIES.iter().position(|value| value == member) else {
            return Err(format!(
                "`{short}` is not a category, and its comment does not list categories separated \
                 by `|`"
            ));
        };
        mask |= 1 << place;
    }
    Ok(mask)
}

/// Adds `name`'s loose form, naming `named`, to `names`.
fn add_name(names: &mut BTreeMap<String, Named>, name: &str, named: Named) -> Result<(), String> {
    if name.is_empty() || !name.is_ascii() {
        return Err(format!("`{name}` is not an ASCII name"));
    }
    match names.insert(loose(name), named) {
        Some(before) if before != named => Err(format!(
            "`{name}` names both {} and {}",
            describe(before),
            describe(named)
        )),
        _ => Ok(()),
    }
}

/// What `named` is, for a message.
fn describe(named: Named) -> String {
    match named {
        Named::Categories(mask) => format!("categories {mask:#010X}"),
        Named::Script(script) => format!("script {script}"),
    }
}

/// The category of every code point, as its place in [`CATEGORIES`], from
/// `DerivedGeneralCategory.txt`.
///
/// # Errors
///
/// [`Error::Doc`] for a wrong first line, a line that does not parse or
/// names no category of [`CATEGORIES`], a code point listed twice, a wrong
/// total, or a code point not listed at all.
fn parse_categories(text: &str) -> Result<Vec<u8>, Error> {
    first_line(
        DIR,
        CATEGORY_FILE,
        text,
        &format!("# DerivedGeneralCategory-{VERSION}.txt"),
    )?;
    let mut values = vec![NOT_LISTED; CODE_POINTS];
    each_line(DIR, CATEGORY_FILE, text, |first, last, fields| {
        let [_, name] = fields else {
            return Err(fields_error(2, fields.len()));
        };
        let Some(place) = CATEGORIES.iter().position(|value| value == name) else {
            return Err(format!("unknown General_Category value `{name}`"));
        };
        assign(&mut values, first, last, place as u8)?;
        Ok(true)
    })?;
    if let Some(code_point) = values.iter().position(|&value| value == NOT_LISTED) {
        return Err(Error::Doc {
            path: format!("{DIR}/{CATEGORY_FILE}"),
            line: 0,
            detail: format!("U+{code_point:04X} has no General_Category"),
        });
    }
    Ok(values)
}

/// A code point no line has listed yet.
const NOT_LISTED: u8 = u8::MAX;

/// The value of a code point that `Scripts.txt` does not list: its script
/// is [`UNKNOWN`].
const NO_SCRIPT: u8 = u8::MAX;

/// Sets `values[first..=last]` to `value`, unless one of them is already
/// set.
fn assign(values: &mut [u8], first: u32, last: u32, value: u8) -> Result<(), String> {
    for code_point in first..=last {
        let slot = &mut values[code_point as usize];
        if *slot != NOT_LISTED {
            return Err(format!(
                "U+{code_point:04X} is assigned this property twice"
            ));
        }
        *slot = value;
    }
    Ok(())
}

/// The script of every code point, by number, or [`NO_SCRIPT`], from
/// `Scripts.txt`, which names scripts by their long names.
///
/// # Errors
///
/// [`Error::Doc`] for a wrong first line or default, a line that does not
/// parse or names no script, a code point listed twice or a wrong total.
fn parse_scripts(text: &str, aliases: &Aliases) -> Result<Vec<u8>, Error> {
    first_line(DIR, SCRIPT_FILE, text, &format!("# Scripts-{VERSION}.txt"))?;
    has_line(DIR, SCRIPT_FILE, text, "# @missing: 0000..10FFFF; Unknown")?;
    let mut values = vec![NOT_LISTED; CODE_POINTS];
    each_line(DIR, SCRIPT_FILE, text, |first, last, fields| {
        let [_, name] = fields else {
            return Err(fields_error(2, fields.len()));
        };
        let Some(script) = aliases.scripts.iter().position(|(_, long)| long == name) else {
            return Err(format!("unknown script `{name}`"));
        };
        assign(&mut values, first, last, script as u8)?;
        Ok(true)
    })?;
    // `NOT_LISTED` and `NO_SCRIPT` are the same value: what is left is
    // `Unknown`.
    Ok(values)
}

/// The scripts of every code point `ScriptExtensions.txt` lists, by
/// number, ascending.
///
/// # Errors
///
/// [`Error::Doc`] for a wrong first line or default, a line that does not
/// parse or names no script, or a code point listed twice.
fn parse_extensions(text: &str, aliases: &Aliases) -> Result<BTreeMap<u32, Vec<u8>>, Error> {
    first_line(
        DIR,
        EXTENSIONS_FILE,
        text,
        &format!("# ScriptExtensions-{VERSION}.txt"),
    )?;
    has_line(
        DIR,
        EXTENSIONS_FILE,
        text,
        "# @missing: 0000..10FFFF; <script>",
    )?;
    let mut lists = BTreeMap::new();
    each_line(DIR, EXTENSIONS_FILE, text, |first, last, fields| {
        let [_, names] = fields else {
            return Err(fields_error(2, fields.len()));
        };
        let mut scripts = BTreeSet::new();
        for name in names.split_ascii_whitespace() {
            let Some(script) = aliases.scripts.iter().position(|(short, _)| short == name) else {
                return Err(format!("unknown script `{name}`"));
            };
            scripts.insert(script as u8);
        }
        if scripts.is_empty() {
            return Err("no scripts are listed".to_string());
        }
        let scripts: Vec<u8> = scripts.into_iter().collect();
        for code_point in first..=last {
            if lists.insert(code_point, scripts.clone()).is_some() {
                return Err(format!(
                    "U+{code_point:04X} is assigned this property twice"
                ));
            }
        }
        Ok(true)
    })?;
    Ok(lists)
}

/// The orbits of simple case folding, from the `C` and `S` lines of
/// `CaseFolding.txt`: each code point of an orbit, sorted, with the next
/// one, the last followed by the first.
///
/// # Errors
///
/// [`Error::Doc`] for a wrong first line, a line that does not parse, an
/// unknown status, a `C` or `S` line that maps to more than one code
/// point, a code point given two simple foldings, or a value folded to that
/// folds again.
fn parse_folding(text: &str) -> Result<Vec<(u32, u32)>, Error> {
    first_line(
        DIR,
        FOLDING_FILE,
        text,
        &format!("# CaseFolding-{VERSION}.txt"),
    )?;
    let mut folds: BTreeMap<u32, u32> = BTreeMap::new();
    each_line(DIR, FOLDING_FILE, text, |first, last, fields| {
        let [_, status, mapping, ""] = fields else {
            return Err(
                "expected 3 fields, each followed by `;`: a code point, its status and its mapping"
                    .to_string(),
            );
        };
        if first != last {
            return Err("a folding is given for one code point, not a range".to_string());
        }
        match *status {
            "C" | "S" => {}
            "F" | "T" => return Ok(false),
            _ => return Err(format!("unknown status `{status}`")),
        }
        let Some(target) = code_point(mapping) else {
            return Err(format!(
                "`{mapping}` is not one code point, as a simple folding must be"
            ));
        };
        if folds.insert(first, target).is_some() {
            return Err(format!("U+{first:04X} has two simple foldings"));
        }
        Ok(true)
    })?;
    let mut orbits: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (&from, &target) in &folds {
        if folds.contains_key(&target) {
            return Err(Error::Doc {
                path: format!("{DIR}/{FOLDING_FILE}"),
                line: 0,
                detail: format!("U+{from:04X} folds to U+{target:04X}, which folds again"),
            });
        }
        orbits.entry(target).or_default().extend([from, target]);
    }
    let mut next = Vec::new();
    for members in orbits.values() {
        let members: Vec<u32> = members.iter().copied().collect();
        for (place, &member) in members.iter().enumerate() {
            next.push((member, members[(place + 1) % members.len()]));
        }
    }
    next.sort_unstable();
    Ok(next)
}

/// The sorted, disjoint, inclusive ranges of code points whose value is
/// `kept`, with adjacent code points of equal value merged.
fn ranges(values: &[u8], kept: impl Fn(u8) -> bool) -> Vec<(u32, u32, u8)> {
    let mut ranges: Vec<(u32, u32, u8)> = Vec::new();
    for (code_point, &value) in (0..).zip(values) {
        if !kept(value) {
            continue;
        }
        match ranges.last_mut() {
            Some((_, last, same)) if *same == value && *last + 1 == code_point => {
                *last = code_point;
            }
            _ => ranges.push((code_point, code_point, value)),
        }
    }
    ranges
}

/// [`ranges`] for the script extensions: adjacent code points with the
/// same scripts are merged.
fn extension_ranges(lists: &BTreeMap<u32, Vec<u8>>) -> Vec<(u32, u32, Vec<u8>)> {
    let mut ranges: Vec<(u32, u32, Vec<u8>)> = Vec::new();
    for (&code_point, scripts) in lists {
        match ranges.last_mut() {
            Some((_, last, same)) if same == scripts && *last + 1 == code_point => {
                *last = code_point;
            }
            _ => ranges.push((code_point, code_point, scripts.clone())),
        }
    }
    ranges
}

/// The generated file. LF line endings, one entry per line, and nothing
/// that depends on when or where it is generated.
fn render(tables: &Tables, aliases: &Aliases) -> String {
    let mut text = header(DIR, &PINS[..5]);
    let unknown = aliases
        .scripts
        .iter()
        .position(|(short, _)| short == UNKNOWN)
        .unwrap_or_default();
    let short = |script: u8| aliases.scripts[usize::from(script)].0.as_str();
    text.push_str(&format!(
        "//! The Unicode properties of `\\p{{..}}` and simple case folding (ADR-0084); \
         `super` reads them.\n\
         \n\
         use super::GeneralCategory::{{self, *}};\n\
         \n\
         /// The Unicode version of these tables.\n\
         pub(crate) const UNICODE_VERSION: (u8, u8, u8) = ({});\n\
         \n\
         /// Sorted, disjoint, inclusive `(first, last, category)` ranges of every code point \
         whose\n\
         /// General_Category is not `Cn` (unassigned); adjacent ranges of one category are \
         merged.\n\
         pub(crate) static GENERAL_CATEGORIES: [(u32, u32, GeneralCategory); {}] = [\n",
        VERSION.replace('.', ", "),
        tables.categories.len()
    ));
    for &(first, last, value) in &tables.categories {
        text.push_str(&format!(
            "    ({first:#06X}, {last:#06X}, {}),\n",
            CATEGORIES[usize::from(value)]
        ));
    }
    let categories: Vec<(&String, u32)> = aliases
        .names
        .iter()
        .filter_map(|(name, named)| match named {
            Named::Categories(mask) => Some((name, *mask)),
            Named::Script(_) => None,
        })
        .collect();
    text.push_str(&format!(
        "];\n\
         \n\
         /// Every name of a General_Category value or group, in its loose form (ASCII \
         lowercase,\n\
         /// without spaces, `_` and `-`), sorted, with the categories it names: bit \
         `category as u32`\n\
         /// for each.\n\
         pub(crate) static GENERAL_CATEGORY_NAMES: [(&str, u32); {}] = [\n",
        categories.len()
    ));
    for (name, mask) in &categories {
        text.push_str(&format!("    (\"{name}\", {mask:#010X}),\n"));
    }
    let scripts: Vec<(&String, u8)> = aliases
        .names
        .iter()
        .filter_map(|(name, named)| match named {
            Named::Script(script) => Some((name, *script)),
            Named::Categories(_) => None,
        })
        .collect();
    text.push_str(&format!(
        "];\n\
         \n\
         /// `{UNKNOWN}`, `Unknown`: the script of every code point [`SCRIPTS`] does not list.\n\
         pub(crate) const UNKNOWN: u8 = {unknown};\n\
         \n\
         /// Every name of a script, in its loose form, sorted, with its number.\n\
         pub(crate) static SCRIPT_NAMES: [(&str, u8); {}] = [\n",
        scripts.len()
    ));
    for (name, script) in &scripts {
        text.push_str(&format!("    (\"{name}\", {script}),\n"));
    }
    text.push_str(&format!(
        "];\n\
         \n\
         /// Sorted, disjoint, inclusive `(first, last, script)` ranges of every code point \
         whose\n\
         /// Script is not [`UNKNOWN`]; adjacent ranges of one script are merged.\n\
         pub(crate) static SCRIPTS: [(u32, u32, u8); {}] = [\n",
        tables.scripts.len()
    ));
    for &(first, last, script) in &tables.scripts {
        text.push_str(&format!(
            "    ({first:#06X}, {last:#06X}, {script}), // {}\n",
            short(script)
        ));
    }
    text.push_str(&format!(
        "];\n\
         \n\
         /// Sorted, disjoint, inclusive `(first, last, scripts)` ranges of every code point \
         whose\n\
         /// Script_Extensions is not only its Script, with those scripts in ascending order.\n\
         pub(crate) static SCRIPT_EXTENSIONS: [(u32, u32, &[u8]); {}] = [\n",
        tables.extensions.len()
    ));
    for (first, last, scripts) in &tables.extensions {
        let numbers: Vec<String> = scripts.iter().map(u8::to_string).collect();
        let names: Vec<&str> = scripts.iter().map(|&script| short(script)).collect();
        text.push_str(&format!(
            "    ({first:#06X}, {last:#06X}, &[{}]), // {}\n",
            numbers.join(", "),
            names.join(" ")
        ));
    }
    text.push_str(&format!(
        "];\n\
         \n\
         /// Each code point that simple case folding makes equal to another, sorted, with the \
         next\n\
         /// in its orbit: the code points that fold to one value, with that value, ascending, \
         the\n\
         /// last followed by the first.\n\
         pub(crate) static CASE_ORBITS: [(u32, u32); {}] = [\n",
        tables.orbits.len()
    ));
    for &(code_point, next) in &tables.orbits {
        text.push_str(&format!("    ({code_point:#06X}, {next:#06X}),\n"));
    }
    text.push_str("];\n");
    text
}

#[cfg(test)]
mod tests {
    use std::fs;

    use cargobay_core::hash::{sha256, to_hex};

    use super::*;
    use crate::ucd::{check_set, write_set};
    use crate::walk::testing::TempTree;

    /// The smallest alias file that passes: every category once, the eight
    /// groups, and three scripts.
    fn aliases_text() -> String {
        let mut text = String::from("# PropertyValueAliases-18.0.0.txt\n# A comment.\n");
        for value in CATEGORIES {
            text.push_str(&format!("gc ; {value} ; Long_{value}\n"));
        }
        text.push_str(
            "gc ; L ; Letter # Ll | Lm | Lo | Lt | Lu\n\
             gc ; Nd ; Decimal_Number ; digit\n\
             sc ; Grek ; Greek\n\
             sc ; Latn ; Latin\n\
             sc ; Zzzz ; Unknown\n\
             blk ; ASCII ; Basic_Latin\n",
        );
        // `Nd` is listed twice above: drop the plain line.
        text.replace("gc ; Nd ; Long_Nd\n", "")
    }

    /// The `Error::Doc` of `result`, as (path, line, detail).
    fn doc<T: std::fmt::Debug>(result: Result<T, Error>) -> (String, usize, String) {
        match result {
            Err(Error::Doc { path, line, detail }) => (path, line, detail),
            other => panic!("expected a document error, got {other:?}"),
        }
    }

    fn path(file: &str) -> String {
        format!("{DIR}/{file}")
    }

    fn real(file: &str) -> String {
        fs::read_to_string(crate::repository_root().join(DIR).join(file)).unwrap()
    }

    #[test]
    fn loose_names_drop_case_spaces_underscores_and_hyphens() {
        assert_eq!(loose("Uppercase_Letter"), "uppercaseletter");
        assert_eq!(loose("Old Italic-x"), "olditalicx");
        assert_eq!(loose("LC"), "lc");
    }

    #[test]
    fn the_smallest_alias_file_parses() {
        let aliases = parse_aliases(&aliases_text()).unwrap();
        assert_eq!(
            aliases.scripts,
            [
                ("Grek".to_string(), "Greek".to_string()),
                ("Latn".to_string(), "Latin".to_string()),
                ("Zzzz".to_string(), "Unknown".to_string()),
            ]
        );
        assert_eq!(aliases.names.get("lu"), Some(&Named::Categories(1 << 9)));
        assert_eq!(
            aliases.names.get("digit"),
            Some(&Named::Categories(1 << 13))
        );
        assert_eq!(aliases.names.get("letter"), Some(&Named::Categories(0x3E0)));
        assert_eq!(aliases.names.get("greek"), Some(&Named::Script(0)));
        assert_eq!(aliases.names.get("zzzz"), Some(&Named::Script(2)));
        // Other properties are not read.
        assert_eq!(aliases.names.get("basiclatin"), None);
    }

    #[test]
    fn alias_errors_name_their_line() {
        let base = aliases_text();
        // The line appended to `base`.
        let next = base.lines().count() + 1;
        let cases = [
            (
                base.replace("# PropertyValueAliases-18.0.0.txt", "# Other"),
                1,
                "the first line must be `# PropertyValueAliases-18.0.0.txt`",
            ),
            (
                format!("{base}gc ; Xx\n"),
                next,
                "expected 3 fields separated by `;`, found 2",
            ),
            (
                format!("{base}gc ; Lu ; Again\n"),
                next,
                "category `Lu` is listed twice",
            ),
            (
                format!("{base}gc ; Q ; Quux # Lu | Qq\n"),
                next,
                "`Q` is not a category, and its comment does not list categories separated by `|`",
            ),
            (
                format!("{base}gc ; Q ; Quux\n"),
                next,
                "`Q` is not a category, and its comment does not list categories separated by `|`",
            ),
            (
                format!("{base}sc ; Latn2 ; Greek\n"),
                next,
                "`Greek` names both script 0 and script 3",
            ),
            (
                format!("{base}sc ; Lu2 ; Lu\n"),
                next,
                "`Lu` names both categories 0x00000200 and script 3",
            ),
            (
                format!("{base}sc ; Grk2 ; Gr\u{e9}k\n"),
                next,
                "`Gr\u{e9}k` is not an ASCII name",
            ),
            (
                base.replace("gc ; Zs ; Long_Zs\n", ""),
                0,
                "category `Zs` is not listed",
            ),
            (
                base.replace("sc ; Zzzz ; Unknown\n", ""),
                0,
                "script `Zzzz` is not listed",
            ),
        ];
        for (text, line, detail) in cases {
            assert_eq!(
                doc(parse_aliases(&text)),
                (path(ALIASES_FILE), line, detail.to_string()),
                "{detail}"
            );
        }
    }

    #[test]
    fn more_than_255_scripts_are_an_error() {
        let mut text = aliases_text();
        for script in 0..253 {
            text.push_str(&format!("sc ; S{script:03} ; Script_{script}\n"));
        }
        let lines = text.lines().count();
        assert!(parse_aliases(&text).is_err_and(|error| matches!(
            error,
            Error::Doc { line, ref detail, .. } if line == lines && detail == "more than 255 scripts"
        )));
    }

    #[test]
    fn categories_must_cover_every_code_point_once() {
        let head = "# DerivedGeneralCategory-18.0.0.txt\n";
        let all = format!("{head}0000..10FFFF ; Cn\n# Total code points: 1114112\n");
        assert_eq!(parse_categories(&all).unwrap(), vec![2; CODE_POINTS]);
        let cases = [
            (
                format!("{head}0000..10FFFE ; Cn\n"),
                0,
                "U+10FFFF has no General_Category".to_string(),
            ),
            (
                format!("{head}0000..10FFFF ; Cn\n0041 ; Lu\n"),
                3,
                "U+0041 is assigned this property twice".to_string(),
            ),
            (
                format!("{head}0000..10FFFF ; Xx\n"),
                2,
                "unknown General_Category value `Xx`".to_string(),
            ),
            (
                format!("{head}0000..10FFFF ; Cn ; Extra\n"),
                2,
                "expected 2 fields separated by `;`, found 3".to_string(),
            ),
            (
                format!("{head}0000..10FFFF ; Cn\n# Total code points: 5\n"),
                3,
                "the total is 5 code points, but the lines since the previous total have 1114112"
                    .to_string(),
            ),
        ];
        for (text, line, detail) in cases {
            assert_eq!(
                doc(parse_categories(&text)),
                (path(CATEGORY_FILE), line, detail.clone()),
                "{detail}"
            );
        }
        assert_eq!(
            doc(parse_categories("# Other\n")).2,
            "the first line must be `# DerivedGeneralCategory-18.0.0.txt`"
        );
    }

    #[test]
    fn scripts_are_read_by_long_name_and_the_rest_are_unknown() {
        let aliases = parse_aliases(&aliases_text()).unwrap();
        let head = "# Scripts-18.0.0.txt\n# @missing: 0000..10FFFF; Unknown\n";
        let values = parse_scripts(
            &format!("{head}0041..0042 ; Latin\n0391 ; Greek\n# Total code points: 3\n"),
            &aliases,
        )
        .unwrap();
        assert_eq!((values[0x41], values[0x42], values[0x391]), (1, 1, 0));
        assert_eq!(values[0x40], NO_SCRIPT);
        assert_eq!(
            ranges(&values, |value| value != NO_SCRIPT),
            [(0x41, 0x42, 1), (0x391, 0x391, 0)]
        );
        assert_eq!(
            doc(parse_scripts(&format!("{head}0041 ; Grek\n"), &aliases)),
            (path(SCRIPT_FILE), 3, "unknown script `Grek`".to_string())
        );
        assert_eq!(
            doc(parse_scripts("# Scripts-18.0.0.txt\n", &aliases)),
            (
                path(SCRIPT_FILE),
                0,
                "no line is `# @missing: 0000..10FFFF; Unknown`".to_string()
            )
        );
    }

    #[test]
    fn extensions_are_read_by_short_name_sorted_and_merged() {
        let aliases = parse_aliases(&aliases_text()).unwrap();
        let head = "# ScriptExtensions-18.0.0.txt\n# @missing: 0000..10FFFF; <script>\n";
        let lists = parse_extensions(
            &format!("{head}00B7 ; Latn Grek # Po\n00B8..00B9 ; Grek Latn\n0300 ; Grek\n"),
            &aliases,
        )
        .unwrap();
        assert_eq!(
            extension_ranges(&lists),
            [(0xB7, 0xB9, vec![0, 1]), (0x300, 0x300, vec![0])]
        );
        for (line, detail) in [
            ("00B7 ; Greek", "unknown script `Greek`"),
            ("00B7 ; ", "no scripts are listed"),
        ] {
            assert_eq!(
                doc(parse_extensions(&format!("{head}{line}\n"), &aliases)),
                (path(EXTENSIONS_FILE), 3, detail.to_string())
            );
        }
        assert_eq!(
            doc(parse_extensions(
                &format!("{head}00B7 ; Grek\n00B7 ; Latn\n"),
                &aliases
            )),
            (
                path(EXTENSIONS_FILE),
                4,
                "U+00B7 is assigned this property twice".to_string()
            )
        );
    }

    #[test]
    fn folding_keeps_c_and_s_lines_as_orbits() {
        let head = "# CaseFolding-18.0.0.txt\n";
        let orbits = parse_folding(&format!(
            "{head}0041; C; 0061; # A\n\
             03A3; C; 03C3; # SIGMA\n\
             03C2; C; 03C3; # FINAL SIGMA\n\
             1E9E; F; 0073 0073; # SHARP S\n\
             1E9E; S; 00DF; # SHARP S\n\
             0049; T; 0131; # Turkic I\n"
        ))
        .unwrap();
        assert_eq!(
            orbits,
            [
                (0x41, 0x61),
                (0x61, 0x41),
                (0xDF, 0x1E9E),
                (0x3A3, 0x3C2),
                (0x3C2, 0x3C3),
                (0x3C3, 0x3A3),
                (0x1E9E, 0xDF),
            ]
        );
        let cases = [
            (
                "0041; C; 0061 0062;",
                "`0061 0062` is not one code point, as a simple folding must be",
            ),
            ("0041; X; 0061;", "unknown status `X`"),
            (
                "0041; C; 0061",
                "expected 3 fields, each followed by `;`: a code point, its status and its mapping",
            ),
            (
                "0041..0042; C; 0061;",
                "a folding is given for one code point, not a range",
            ),
        ];
        for (line, detail) in cases {
            assert_eq!(
                doc(parse_folding(&format!("{head}{line}\n"))),
                (path(FOLDING_FILE), 2, detail.to_string()),
                "{line}"
            );
        }
        assert_eq!(
            doc(parse_folding(&format!(
                "{head}0041; C; 0061;\n0041; S; 0062;\n"
            ))),
            (
                path(FOLDING_FILE),
                3,
                "U+0041 has two simple foldings".to_string()
            )
        );
        assert_eq!(
            doc(parse_folding(&format!(
                "{head}0041; C; 0061;\n0061; C; 0062;\n"
            ))),
            (
                path(FOLDING_FILE),
                0,
                "U+0041 folds to U+0061, which folds again".to_string()
            )
        );
    }

    #[test]
    fn the_pins_are_the_files_in_the_repository() {
        let dir = crate::repository_root().join(DIR);
        for (file, pin) in PINS {
            let bytes = fs::read(dir.join(file)).unwrap();
            assert_eq!(to_hex(&sha256(&bytes)), pin, "{file}");
        }
        assert!(DIR.ends_with(VERSION));
    }

    #[test]
    fn spot_checks_against_the_unicode_data() {
        let aliases = parse_aliases(&real(ALIASES_FILE)).unwrap();
        let categories = parse_categories(&real(CATEGORY_FILE)).unwrap();
        let place = |value| CATEGORIES.iter().position(|&c| c == value).unwrap() as u8;
        assert_eq!(categories[usize::from(b'A')], place("Lu"));
        assert_eq!(categories[0x3C3], place("Ll"));
        assert_eq!(categories[0x0378], place("Cn"));
        assert_eq!(categories[0xD800], place("Cs"));
        assert_eq!(categories[0xE000], place("Co"));
        let number = |short: &str| match aliases.names.get(&loose(short)) {
            Some(Named::Script(script)) => *script,
            other => panic!("{short}: {other:?}"),
        };
        let scripts = parse_scripts(&real(SCRIPT_FILE), &aliases).unwrap();
        assert_eq!(scripts[usize::from(b'A')], number("Latn"));
        assert_eq!(scripts[0x3A9], number("Grek"));
        assert_eq!(scripts[0x3001], number("Zyyy"));
        assert_eq!(scripts[0x0378], NO_SCRIPT);
        let extensions = parse_extensions(&real(EXTENSIONS_FILE), &aliases).unwrap();
        let ideographic = [number("Hani"), number("Hira"), number("Kana")];
        assert!(
            ideographic
                .iter()
                .all(|script| extensions[&0x3001].contains(script)),
            "{:?}",
            extensions[&0x3001]
        );
        let orbits = parse_folding(&real(FOLDING_FILE)).unwrap();
        let next = |code_point: u32| {
            orbits
                .binary_search_by_key(&code_point, |&(from, _)| from)
                .map(|place| orbits[place].1)
                .unwrap()
        };
        // K, k and the Kelvin sign; S, s and the long s; the three sigmas.
        assert_eq!((next(0x4B), next(0x6B), next(0x212A)), (0x6B, 0x212A, 0x4B));
        assert_eq!((next(0x53), next(0x73), next(0x17F)), (0x73, 0x17F, 0x53));
        assert_eq!(
            (next(0x3A3), next(0x3C2), next(0x3C3)),
            (0x3C2, 0x3C3, 0x3A3)
        );
    }

    #[test]
    fn the_repository_tables_are_what_the_data_generates() {
        let report = check_set(&crate::repository_root(), &SET).unwrap();
        assert_eq!(report.violations, Vec::<String>::new());
        let [checked, generated] = report.notes.as_slice() else {
            panic!("expected two notes: {:?}", report.notes);
        };
        assert_eq!(
            checked,
            &format!("checked 6 files in {DIR} against their SHA-256 pins")
        );
        assert!(
            generated.starts_with(&format!("{OUTPUT}: "))
                && generated.ends_with(" case orbit entries (Unicode 18.0.0)"),
            "{generated}"
        );
    }

    #[test]
    fn rendering_is_deterministic_with_lf_line_endings() {
        let texts: Vec<String> = PINS.iter().map(|(file, _)| real(file)).collect();
        let (first, _) = build(&texts).unwrap();
        let (second, _) = build(&texts).unwrap();
        assert_eq!(first, second);
        assert!(!first.contains('\r'));
        assert!(first.starts_with(&format!(
            "// @generated by `cargo xtask ucd` from {DIR}. Do not edit by hand.\n"
        )));
        assert!(first.contains("\nuse super::GeneralCategory::{self, *};\n"));
        assert!(first.contains("\npub(crate) const UNICODE_VERSION: (u8, u8, u8) = (18, 0, 0);\n"));
        assert!(first.contains("    (0x0041, 0x005A, Lu),\n"));
        assert!(first.ends_with("];\n"));
    }

    #[test]
    fn a_missing_input_is_a_violation_and_nothing_is_written() {
        let tree = TempTree::new("ucd-regex-missing");
        let report = write_set(tree.path(), &SET).unwrap();
        let expected: Vec<String> = PINS
            .iter()
            .map(|(file, _)| format!("{DIR}/{file} is missing"))
            .collect();
        assert_eq!(report.violations, expected);
        assert!(!tree.path().join(OUTPUT).exists());
    }
}
