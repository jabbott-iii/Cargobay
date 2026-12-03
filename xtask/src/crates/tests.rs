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

//! Tests of `crates`: each rule for a member's manifest, the root edition,
//! the README and the roadmap, on text; the reading of each file, on a
//! scratch tree; and the real workspace.

use std::io::Write as _;

use super::*;
use crate::metadata::{Dependency, Kind, Package};
use crate::walk::testing::{TempTree, symlink};

/// Where the manifest in these tests is, as a violation shows it.
const SHOWN: &str = "crates/core/Cargo.toml";

/// The violations of the manifest `text` of the member `name`: one if it
/// does not parse, else those of [`member_rules`].
fn member_violations(shown: &str, name: &str, text: &str) -> Vec<String> {
    match parse(shown, text) {
        Ok(document) => member_rules(shown, name, &document),
        Err(problem) => vec![problem],
    }
}

/// [`member_violations`] of `cargobay-core`, which crates.io gets.
fn manifest_violations(shown: &str, text: &str) -> Vec<String> {
    member_violations(shown, "cargobay-core", text)
}

/// The violations of the root manifest `text`, as [`manifest_violations`]
/// gives a member's.
fn workspace_violations(shown: &str, text: &str) -> Vec<String> {
    match parse(shown, text) {
        Ok(document) => workspace_rules(shown, &document),
        Err(problem) => vec![problem],
    }
}

/// The manifest of a member that crates.io gets, which keeps every rule.
const MANIFEST_OK: &str = "[package]\n\
    name = \"cargobay-core\"\n\
    edition.workspace = true\n\
    version.workspace = true\n\
    license.workspace = true\n\
    description = \"Foundations of a test.\"\n\
    readme = \"README.md\"\n\
    repository.workspace = true\n\
    homepage.workspace = true\n\
    keywords.workspace = true\n\
    categories.workspace = true\n\
    \n\
    [dependencies]\n\
    \n\
    [lints]\n\
    workspace = true\n";

/// The violations of [`MANIFEST_OK`] with `from` replaced by `to`.
fn manifest(from: &str, to: &str) -> Vec<String> {
    assert!(
        MANIFEST_OK.contains(from),
        "`{from}` is not in the manifest"
    );
    manifest_violations(SHOWN, &MANIFEST_OK.replacen(from, to, 1))
}

fn not_inherited(key: &str) -> String {
    format!(
        "{SHOWN} does not inherit `package.{key}` from the workspace: write `{key}.workspace = \
         true` in `[package]`, and nothing else for `{key}`"
    )
}

fn no_key(key: &str) -> String {
    format!(
        "{SHOWN} has no `package.{key}`: write `{key}.workspace = true` in `[package]`, to \
         inherit it from the workspace"
    )
}

/// Where the manifest of a member that crates.io never gets is, as a
/// violation shows it.
const SHOWN_UNPUBLISHED: &str = "crates/testkit/Cargo.toml";

/// The manifest of a member that crates.io never gets, which keeps every
/// rule: it needs nothing that crates.io shows.
const UNPUBLISHED_OK: &str = "[package]\n\
    name = \"cargobay-testkit\"\n\
    edition.workspace = true\n\
    version.workspace = true\n\
    license.workspace = true\n\
    publish = false\n\
    \n\
    [lints]\n\
    workspace = true\n";

/// The violations of [`UNPUBLISHED_OK`] with `from` replaced by `to`.
fn unpublished(from: &str, to: &str) -> Vec<String> {
    assert!(
        UNPUBLISHED_OK.contains(from),
        "`{from}` is not in the manifest"
    );
    member_violations(
        SHOWN_UNPUBLISHED,
        "cargobay-testkit",
        &UNPUBLISHED_OK.replacen(from, to, 1),
    )
}

const NO_PUBLISH: &str = "crates/testkit/Cargo.toml has no `package.publish`: write `publish = \
                          false` in `[package]`, since crates.io never gets this member \
                          (ADR-0076)";
const WRONG_PUBLISH: &str = "crates/testkit/Cargo.toml sets `package.publish` to something other \
                             than `false`: write `publish = false` in `[package]`, since \
                             crates.io never gets this member (ADR-0076)";
const SETS_PUBLISH: &str = "crates/core/Cargo.toml sets `package.publish`: remove it, since \
                            crates.io gets every member but `cargobay-bench`, `cargobay-testkit` \
                            and `xtask` (ADR-0076)";
const NO_DESCRIPTION: &str = "crates/core/Cargo.toml has no `package.description`, which \
                              crates.io requires and shows: write one plain sentence in \
                              `[package]`";
const WRONG_DESCRIPTION: &str = "crates/core/Cargo.toml sets `package.description` to something \
                                 other than a sentence: write one plain sentence, which crates.io \
                                 shows";
const NO_README: &str = "crates/core/Cargo.toml has no `package.readme`: write `readme = \
                         \"README.md\"` in `[package]`, the page crates.io shows";
const WRONG_README: &str = "crates/core/Cargo.toml sets `package.readme` to something other than \
                            \"README.md\": write `readme = \"README.md\"` in `[package]`, the \
                            page crates.io shows";
const NO_LINTS: &str = "crates/core/Cargo.toml has no `[lints]` table: write `[lints]` with \
                        `workspace = true` and nothing else in it";
const WRONG_LINTS: &str = "crates/core/Cargo.toml does not take its lints only from the \
                           workspace: write `[lints]` with `workspace = true` and nothing else \
                           in it";

#[test]
fn a_manifest_that_inherits_everything_passes_in_any_toml_form() {
    assert_eq!(
        manifest_violations(SHOWN, MANIFEST_OK),
        Vec::<String>::new()
    );
    // An inline table, a table of its own, and a dotted `lints` key are the
    // same TOML.
    assert_eq!(
        manifest("edition.workspace = true", "edition = { workspace = true }"),
        Vec::<String>::new()
    );
    let tables = format!(
        "lints.workspace = true\n{}",
        MANIFEST_OK
            .replace("license.workspace = true\n", "")
            .replace("[lints]\nworkspace = true\n", "")
            .replace("[dependencies]\n", "[package.license]\nworkspace = true\n")
    );
    assert_eq!(manifest_violations(SHOWN, &tables), Vec::<String>::new());
    // CR LF line endings and a byte-order mark change nothing.
    let crlf = format!("\u{feff}{}", MANIFEST_OK.replace('\n', "\r\n"));
    assert_eq!(manifest_violations(SHOWN, &crlf), Vec::<String>::new());
}

#[test]
fn edition_version_and_license_must_each_be_inherited() {
    // A literal value.
    assert_eq!(
        manifest("edition.workspace = true", "edition = \"2024\""),
        [not_inherited("edition")]
    );
    // A missing key.
    assert_eq!(
        manifest("version.workspace = true\n", ""),
        [no_key("version")]
    );
    // `workspace = false`.
    assert_eq!(
        manifest(
            "license.workspace = true",
            "license = { workspace = false }"
        ),
        [not_inherited("license")]
    );
    // An extra key beside `workspace`.
    assert_eq!(
        manifest(
            "edition.workspace = true",
            "edition = { workspace = true, path = \"x\" }"
        ),
        [not_inherited("edition")]
    );
    assert_eq!(
        manifest(
            "version.workspace = true",
            "version.workspace = true\nversion.extra = 1"
        ),
        [not_inherited("version")]
    );
    // `true` as a string is not `true`.
    assert_eq!(
        manifest("license.workspace = true", "license.workspace = \"true\""),
        [not_inherited("license")]
    );
    // An empty table.
    assert_eq!(
        manifest("edition.workspace = true", "edition = {}"),
        [not_inherited("edition")]
    );
}

#[test]
fn an_unpublished_member_must_set_publish_to_the_boolean_false() {
    for name in UNPUBLISHED {
        assert_eq!(
            member_violations(
                SHOWN_UNPUBLISHED,
                name,
                &UNPUBLISHED_OK.replace("cargobay-testkit", name)
            ),
            Vec::<String>::new(),
            "{name}"
        );
    }
    assert_eq!(unpublished("publish = false\n", ""), [NO_PUBLISH]);
    for publish in [
        "publish = true",
        "publish = []",
        "publish = [\"crates-io\"]",
        "publish.workspace = true",
        "publish = \"false\"",
        "publish = 0",
    ] {
        assert_eq!(
            unpublished("publish = false", publish),
            [WRONG_PUBLISH],
            "{publish}"
        );
    }
}

#[test]
fn every_member_but_the_three_is_published() {
    for name in [
        "cargobay",
        "cargobay-core",
        "cargobay-font",
        "cargobay-tui",
        "bench",
    ] {
        assert!(published(name), "{name}");
    }
    for name in ["cargobay-bench", "cargobay-testkit", "xtask"] {
        assert!(!published(name), "{name}");
    }
}

#[test]
fn a_published_member_sets_no_publish() {
    for publish in [
        "publish = false",
        "publish = true",
        "publish = []",
        "publish = [\"crates-io\"]",
        "publish.workspace = true",
    ] {
        assert_eq!(
            manifest("readme = ", &format!("{publish}\nreadme = ")),
            [SETS_PUBLISH],
            "{publish}"
        );
    }
}

#[test]
fn a_published_member_has_what_crates_io_shows() {
    let description = "description = \"Foundations of a test.\"";
    assert_eq!(manifest(&format!("{description}\n"), ""), [NO_DESCRIPTION]);
    for wrong in [
        "description = \"\"",
        "description = \" \\t \"",
        "description = 1",
        "description = [\"a\"]",
        "description.workspace = true",
    ] {
        assert_eq!(manifest(description, wrong), [WRONG_DESCRIPTION], "{wrong}");
    }
    let readme = "readme = \"README.md\"";
    assert_eq!(manifest(&format!("{readme}\n"), ""), [NO_README]);
    for wrong in [
        "readme = \"readme.md\"",
        "readme = \"../README.md\"",
        "readme = false",
        "readme.workspace = true",
    ] {
        assert_eq!(manifest(readme, wrong), [WRONG_README], "{wrong}");
    }
    for key in SHOWN_ON_CRATES_IO {
        let inherited = format!("{key}.workspace = true");
        assert_eq!(
            manifest(&format!("{inherited}\n"), ""),
            [no_key(key)],
            "{key}"
        );
        assert_eq!(
            manifest(&inherited, &format!("{key} = [\"x\"]")),
            [not_inherited(key)],
            "{key}"
        );
    }
}

#[test]
fn a_member_with_a_license_of_its_own_sets_exactly_that_license() {
    let font = |license: &str| {
        member_violations(
            "crates/font/Cargo.toml",
            "cargobay-font",
            &MANIFEST_OK
                .replace("cargobay-core", "cargobay-font")
                .replace("license.workspace = true\n", license),
        )
    };
    assert_eq!(
        font("license = \"Apache-2.0 AND OFL-1.1\"\n"),
        Vec::<String>::new()
    );
    let advice = "write `license = \"Apache-2.0 AND OFL-1.1\"` in `[package]`, the license of what \
                  its package holds (ADR-0076)";
    assert_eq!(
        font(""),
        [format!(
            "crates/font/Cargo.toml has no `package.license`: {advice}"
        )]
    );
    for wrong in [
        "license.workspace = true\n",
        "license = \"Apache-2.0\"\n",
        "license = \"apache-2.0 and ofl-1.1\"\n",
        "license = 1\n",
    ] {
        assert_eq!(
            font(wrong),
            [format!(
                "crates/font/Cargo.toml sets `package.license` to something other than \
                 \"Apache-2.0 AND OFL-1.1\": {advice}"
            )],
            "{wrong}"
        );
    }
    // `cargobay-text`'s is its own too.
    assert_eq!(
        member_violations(
            "crates/text/Cargo.toml",
            "cargobay-text",
            &MANIFEST_OK
                .replace("cargobay-core", "cargobay-text")
                .replace(
                    "license.workspace = true",
                    "license = \"Apache-2.0 AND Unicode-3.0\""
                ),
        ),
        Vec::<String>::new()
    );
    // Every other member inherits the workspace's.
    assert_eq!(
        manifest(
            "license.workspace = true",
            "license = \"Apache-2.0 AND OFL-1.1\""
        ),
        [not_inherited("license")]
    );
}

#[test]
fn lints_must_be_only_workspace_true() {
    assert_eq!(manifest("[lints]\nworkspace = true\n", ""), [NO_LINTS]);
    assert_eq!(
        manifest("[lints]\nworkspace = true", "[lints]\nworkspace = false"),
        [WRONG_LINTS]
    );
    // An extra key, here a table of lints of its own.
    assert_eq!(
        manifest(
            "[lints]\nworkspace = true",
            "[lints]\nworkspace = true\n\n[lints.rust]\nunsafe_code = \"allow\""
        ),
        [WRONG_LINTS]
    );
    assert_eq!(
        manifest(
            "[lints]\nworkspace = true",
            "[lints.rust]\nunsafe_code = \"allow\""
        ),
        [WRONG_LINTS]
    );
    // `lints` inside `[package]` is not the `[lints]` table.
    assert_eq!(
        manifest(
            "categories.workspace = true\n",
            "categories.workspace = true\nlints.workspace = true\n"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        manifest(
            "categories.workspace = true\n\n[dependencies]\n\n[lints]\nworkspace = true\n",
            "categories.workspace = true\nlints.workspace = true\n"
        ),
        [NO_LINTS]
    );
}

/// The violation for a target that sets its own edition: `which` is how
/// the message names it.
fn target_edition(which: &str) -> String {
    format!(
        "{SHOWN}: {which} sets an `edition` of its own: remove it, so that the target uses the \
         package's edition, which it inherits from the workspace"
    )
}

#[test]
fn a_target_with_an_edition_of_its_own_fails() {
    // `[lib]`, without and with a name.
    assert_eq!(
        manifest_violations(
            SHOWN,
            &format!("{MANIFEST_OK}\n[lib]\nedition = \"2021\"\n")
        ),
        [target_edition("the `[lib]` target")]
    );
    assert_eq!(
        manifest_violations(
            SHOWN,
            &format!("{MANIFEST_OK}\n[lib]\nname = \"core\"\nedition = \"2021\"\n")
        ),
        [target_edition("the `[lib]` target `core`")]
    );
    // One violation per target of an array, in the order they are written;
    // a target without one passes.
    let targets = format!(
        "{MANIFEST_OK}\n\
         [[bin]]\nname = \"tool\"\nedition = \"2021\"\n\n\
         [[bin]]\nname = \"fine\"\n\n\
         [[test]]\nedition = \"2018\"\n\n\
         [[bench]]\nname = \"speed\"\nedition = \"2024\"\n\n\
         [[example]]\nname = \"demo\"\nedition.workspace = true\n"
    );
    assert_eq!(
        manifest_violations(SHOWN, &targets),
        [
            target_edition("the `[[bin]]` target `tool`"),
            target_edition("a `[[test]]` target with no `name`"),
            target_edition("the `[[bench]]` target `speed`"),
            target_edition("the `[[example]]` target `demo`"),
        ]
    );
    // An array written as a value is the same TOML, and the value is never
    // quoted.
    let inline =
        format!("bin = [{{ name = \"tool\", edition = \"value-from-the-file\" }}]\n{MANIFEST_OK}");
    let violations = manifest_violations(SHOWN, &inline);
    assert_eq!(violations, [target_edition("the `[[bin]]` target `tool`")]);
    assert!(
        violations
            .iter()
            .all(|violation| !violation.contains("value-from-the-file")),
        "{violations:?}"
    );
    // The package's own edition, or `edition` in another table, is not a
    // target's.
    assert_eq!(
        manifest_violations(
            SHOWN,
            &format!("{MANIFEST_OK}\n[package.metadata.x]\nedition = \"2021\"\n")
        ),
        Vec::<String>::new()
    );
}

#[test]
fn each_broken_rule_is_one_violation_in_the_order_of_the_rules() {
    let text = "[package]\nname = \"cargobay-core\"\nedition = \"2024\"\nversion = \"0.1.0\"\n";
    assert_eq!(
        manifest_violations(SHOWN, text),
        [
            not_inherited("edition"),
            not_inherited("version"),
            no_key("license"),
            NO_DESCRIPTION.to_string(),
            NO_README.to_string(),
            no_key("repository"),
            no_key("homepage"),
            no_key("keywords"),
            no_key("categories"),
            NO_LINTS.to_string(),
        ]
    );
    // A member that crates.io never gets needs none of what it shows.
    assert_eq!(
        member_violations(SHOWN_UNPUBLISHED, "cargobay-testkit", text),
        [
            not_inherited("edition").replace(SHOWN, SHOWN_UNPUBLISHED),
            not_inherited("version").replace(SHOWN, SHOWN_UNPUBLISHED),
            no_key("license").replace(SHOWN, SHOWN_UNPUBLISHED),
            NO_PUBLISH.to_string(),
            NO_LINTS.replace(SHOWN, SHOWN_UNPUBLISHED),
        ]
    );
}

#[test]
fn a_manifest_that_does_not_parse_or_has_no_package_is_named() {
    let violations = manifest_violations(SHOWN, "[package\nname = \"a\"\n");
    assert_eq!(violations.len(), 1, "{violations:?}");
    assert!(
        violations[0].starts_with("crates/core/Cargo.toml cannot be parsed: TOML error at line 1"),
        "{violations:?}"
    );
    // The limits are this check's own: a manifest nested deeper than any
    // real one is not parsed.
    let deep = format!("a{} = 1\n{MANIFEST_OK}", ".b".repeat(40));
    let violations = manifest_violations(SHOWN, &deep);
    assert_eq!(violations.len(), 1, "{violations:?}");
    assert!(
        violations[0].starts_with("crates/core/Cargo.toml cannot be parsed: "),
        "{violations:?}"
    );
    assert_eq!(
        manifest_violations(SHOWN, "[lints]\nworkspace = true\n"),
        [
            "crates/core/Cargo.toml has no `[package]` table, so it cannot inherit `edition`, \
          `version` and `license` or say whether crates.io gets it"
        ]
    );
    assert_eq!(
        manifest_violations(SHOWN, "package = 1\n[lints]\nworkspace = true\n").len(),
        1
    );
}

#[test]
fn a_violation_never_quotes_a_value_from_the_manifest() {
    let text = MANIFEST_OK
        .replace(
            "edition.workspace = true",
            "edition = \"value-from-the-file\"",
        )
        .replace(
            "description = \"Foundations of a test.\"",
            "description = [\"value-from-the-file\"]",
        )
        .replace("readme = \"README.md\"", "readme = \"value-from-the-file\"");
    let violations = manifest_violations(SHOWN, &text);
    assert_eq!(violations.len(), 3, "{violations:?}");
    assert!(
        violations
            .iter()
            .all(|violation| !violation.contains("value-from-the-file")),
        "{violations:?}"
    );
}

/// The root manifest's violations with `edition` written as given.
fn root(package: &str) -> Vec<String> {
    workspace_violations(
        "Cargo.toml",
        &format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/core\"]\n\n{package}"),
    )
}

#[test]
fn the_root_workspace_must_set_edition_2024() {
    let advice = "write `edition = \"2024\"` in `[workspace.package]`, the edition every member \
                  inherits";
    assert_eq!(
        root("[workspace.package]\nedition = \"2024\"\nversion = \"0.1.0\"\n"),
        Vec::<String>::new()
    );
    for wrong in ["\"2021\"", "2024", "\"2024 \"", "{ workspace = true }"] {
        assert_eq!(
            root(&format!("[workspace.package]\nedition = {wrong}\n")),
            [format!(
                "Cargo.toml sets `workspace.package.edition` to something other than \"2024\": \
                 {advice}"
            )],
            "{wrong}"
        );
    }
    let missing = [format!(
        "Cargo.toml has no `edition` in `[workspace.package]`: {advice}"
    )];
    assert_eq!(root("[workspace.package]\nversion = \"0.1.0\"\n"), missing);
    assert_eq!(root(""), missing);
    // The member's own `[package] edition` is not the workspace's.
    assert_eq!(root("[package]\nedition = \"2024\"\n"), missing);
    assert_eq!(
        workspace_violations("Cargo.toml", "[workspace\n").len(),
        1,
        "a root manifest that does not parse is one violation"
    );
}

/// A README of `cargobay-core` in ADR-0028's shape.
const README_OK: &str = "# cargobay-core\n\
    \n\
    Errors, logging and the rest of the foundations.\n\
    \n\
    ## Status\n\
    \n\
    Built: the errors — M0.2. Not yet: paths — M1.8.\n\
    \n\
    ## Usage\n\
    \n\
    Nothing to use yet: paths land in M1.8.\n\
    \n\
    ## Documentation\n\
    \n\
    - Design: `docs/subsystems/core.md`.\n\
    \n\
    ## Rules\n\
    \n\
    No `unsafe`.\n\
    \n\
    ## Checks\n\
    \n\
    `cargo test -p cargobay-core`.\n\
    \n\
    ## License\n\
    \n\
    Apache License 2.0: see [LICENSE](LICENSE) and [NOTICE](NOTICE).\n";

/// The roadmap's tasks in these tests.
fn tasks() -> BTreeSet<String> {
    ["M0.2", "M1.2", "M1.8", "M1.10"]
        .into_iter()
        .map(String::from)
        .collect()
}

fn readme(text: &str) -> Vec<String> {
    readme_violations("crates/core/README.md", "cargobay-core", text, &tasks())
}

const FIRST_LINE: &str = "crates/core/README.md: its first line is not `# cargobay-core`, the \
                          package name as a heading";
const NO_STATUS: &str = "crates/core/README.md has no `## Status` line outside code blocks, HTML \
                         blocks and comments";
const NO_DOCUMENTATION: &str = "crates/core/README.md has no `## Documentation` line outside code \
                                blocks, HTML blocks and comments";

/// The violation for a README of `cargobay-core` without `section`.
fn missing(section: &str) -> String {
    format!(
        "crates/core/README.md has no `{section}` line outside code blocks, HTML blocks and comments"
    )
}

/// The violations for a README of `cargobay-core` with none of the sections.
fn every_section_missing() -> Vec<String> {
    SECTIONS.iter().map(|section| missing(section)).collect()
}

/// The violation for a README of `cargobay-core` with `section` more than
/// once.
fn twice(section: &str) -> String {
    format!(
        "crates/core/README.md has more than one `{section}` line outside code blocks, HTML \
         blocks and comments: a README has each section once"
    )
}

/// The violation for a README of `cargobay-core` with `then` before
/// `first`.
fn out_of_order(first: &str, then: &str) -> String {
    format!("crates/core/README.md: `{first}` must come before `{then}`, but comes after it")
}

const FEATURES_MISPLACED: &str = "crates/core/README.md: `## Features` may stand only between \
                                  `## Usage` and `## Documentation`";

/// A README of `cargobay-core` whose sections are the lines `sections`, in
/// that order, each with a line of text under it.
fn with_sections(sections: &[&str]) -> String {
    let mut text = "# cargobay-core\n\nErrors and the rest.\n".to_string();
    for section in sections {
        text.push_str(&format!("\n{section}\n\nText — M0.2.\n"));
    }
    text
}

#[test]
fn a_readme_in_the_shape_passes_with_a_bom_or_crlf() {
    assert_eq!(readme(README_OK), Vec::<String>::new());
    assert_eq!(
        readme(&format!("\u{feff}{README_OK}")),
        Vec::<String>::new()
    );
    assert_eq!(
        readme(&README_OK.replace('\n', "\r\n")),
        Vec::<String>::new()
    );
    // Without a final newline too.
    assert_eq!(
        readme(README_OK.trim_end_matches('\n')),
        Vec::<String>::new()
    );
}

#[test]
fn the_first_line_must_be_the_package_name_as_a_heading() {
    for first in [
        "# Cargobay core",
        "# cargobay-core ",
        "#  cargobay-core",
        "## cargobay-core",
        " # cargobay-core",
        "# cargobay-cor",
        "",
    ] {
        let text = README_OK.replacen("# cargobay-core", first, 1);
        let violations = readme(&text);
        assert_eq!(violations, [FIRST_LINE], "{first:?}");
    }
    // The heading on the second line is not the first line.
    assert_eq!(readme(&format!("\n{README_OK}")), [FIRST_LINE]);
    // One byte-order mark and one CR are skipped, no more.
    assert_eq!(
        readme(&format!("\u{feff}\u{feff}{README_OK}")),
        [FIRST_LINE]
    );
    assert_eq!(
        readme(&README_OK.replacen("# cargobay-core\n", "# cargobay-core\r\r\n", 1)),
        [FIRST_LINE]
    );
    // What the line holds is never quoted.
    let violations = readme(&README_OK.replacen("cargobay-core", "Text-from-the-file", 1));
    assert!(
        violations
            .iter()
            .all(|violation| !violation.contains("Text-from-the-file")),
        "{violations:?}"
    );
    // An empty README breaks every rule of its shape.
    let mut expected = vec![FIRST_LINE.to_string()];
    expected.extend(every_section_missing());
    assert_eq!(readme(""), expected);
}

#[test]
fn a_section_counts_only_as_its_exact_line_outside_fenced_code() {
    // Only inside a fence: backticks, tildes, a fence indented three
    // spaces, a longer closing fence.
    for (open, close) in [
        ("```", "```"),
        ("~~~", "~~~"),
        ("   ```text", "```"),
        ("~~~", "~~~~"),
    ] {
        let text = README_OK.replace("## Status\n", &format!("{open}\n## Status\n{close}\n"));
        assert_eq!(readme(&text), [NO_STATUS], "{open:?} {close:?}");
    }
    // A fence that never closes hides everything after it.
    let text = README_OK.replace("## Status\n", "````\n## Status\n```\n");
    assert_eq!(readme(&text), every_section_missing());
    // A closing fence of the other character, or indented four spaces,
    // does not close it.
    let text = README_OK.replace("## Status\n", "```\n~~~\n    ```\n## Status\n");
    assert_eq!(readme(&text), every_section_missing());
    // Not fences: indented four spaces or a tab (indented code), and
    // backticks with a backtick in the info string (inline code). The
    // section after each counts.
    for not_a_fence in ["    ```", "\t```", "``` `x`"] {
        let text = README_OK.replace("## Status\n", &format!("{not_a_fence}\n## Status\n"));
        assert_eq!(readme(&text), Vec::<String>::new(), "{not_a_fence:?}");
    }
    // After the fence closes, a section counts again.
    let text = README_OK.replace("## Status\n", "```\n## Status\n```\n\n## Status\n");
    assert_eq!(readme(&text), Vec::<String>::new());
    // Only the exact line counts.
    for near in [
        "## Documentations",
        "## Documentation ",
        "##  Documentation",
        " ## Documentation",
        "### Documentation",
        "## documentation",
        "Documentation\n-------------",
    ] {
        let text = README_OK.replace("## Documentation", near);
        assert_eq!(readme(&text), [NO_DOCUMENTATION], "{near:?}");
    }
    // With a CR before the LF it is still exact.
    let text = README_OK.replace("## Documentation\n", "## Documentation\r\n");
    assert_eq!(readme(&text), Vec::<String>::new());
}

#[test]
fn a_section_counts_only_where_a_reader_sees_it_as_text() {
    // A fence opener inside an HTML comment opens nothing, so the sections
    // after it count: over several lines, or on one.
    let text = README_OK.replace("## Status\n", "<!--\n```\n-->\n\n## Status\n");
    assert_eq!(readme(&text), Vec::<String>::new());
    let text = README_OK.replace("## Status\n", "<!-- ``` -->\n## Status\n");
    assert_eq!(readme(&text), Vec::<String>::new());
    // Nor does one inside an HTML block.
    let text = README_OK.replace("## Status\n", "<div>\n~~~\n</div>\n\n## Status\n");
    assert_eq!(readme(&text), Vec::<String>::new());
    // A section only inside a comment, or an HTML block, is not seen.
    let text = README_OK.replace("## Status\n", "<!--\n## Status\n-->\n");
    assert_eq!(readme(&text), [NO_STATUS]);
    let text = README_OK.replace(
        "## Documentation\n",
        "<details>\n## Documentation\n</details>\n",
    );
    assert_eq!(readme(&text), [NO_DOCUMENTATION]);
    // A comment on the line makes it another line than the section.
    let text = README_OK.replace("## Status\n", "## Status<!-- -->\n");
    assert_eq!(readme(&text), [NO_STATUS]);
}

#[test]
fn each_section_must_be_there() {
    for section in SECTIONS {
        let text = README_OK.replace(&format!("{section}\n"), "");
        assert_eq!(readme(&text), [missing(section)], "{section}");
    }
    // ADR-0023's `## Design` is no longer one: README_OK has none.
    assert!(!README_OK.contains("## Design"));
    assert_eq!(readme(README_OK), Vec::<String>::new());
}

#[test]
fn each_section_must_be_there_only_once() {
    for section in SECTIONS {
        let text = format!("{README_OK}\n{section}\n\nAgain.\n");
        assert_eq!(readme(&text), [twice(section)], "{section}");
    }
    // Three times is one violation too.
    let text = format!("{README_OK}\n## Rules\n\n## Rules\n");
    assert_eq!(readme(&text), [twice("## Rules")]);
    // A copy inside a code block or a comment is not a second one.
    let text = format!("{README_OK}\n```markdown\n## Rules\n```\n\n<!--\n## Checks\n-->\n");
    assert_eq!(readme(&text), Vec::<String>::new());
}

#[test]
fn the_sections_must_stand_in_order_one_violation_per_pair() {
    // Two neighbours swapped.
    let swapped = with_sections(&[
        "## Status",
        "## Documentation",
        "## Usage",
        "## Rules",
        "## Checks",
        "## License",
    ]);
    assert_eq!(
        readme(&swapped),
        [out_of_order("## Usage", "## Documentation")]
    );
    // One section moved far is one violation, at the pair it breaks.
    let first = with_sections(&[
        "## License",
        "## Status",
        "## Usage",
        "## Documentation",
        "## Rules",
        "## Checks",
    ]);
    assert_eq!(readme(&first), [out_of_order("## Checks", "## License")]);
    let last = with_sections(&[
        "## Usage",
        "## Documentation",
        "## Rules",
        "## Checks",
        "## License",
        "## Status",
    ]);
    assert_eq!(readme(&last), [out_of_order("## Status", "## Usage")]);
    // All of them the other way round: every pair of neighbours.
    let mut reversed = SECTIONS;
    reversed.reverse();
    assert_eq!(
        readme(&with_sections(&reversed)),
        SECTIONS
            .windows(2)
            .map(|pair| out_of_order(pair[0], pair[1]))
            .collect::<Vec<_>>()
    );
    // A section missing leaves the ones on either side of it compared.
    let gap = with_sections(&[
        "## Status",
        "## Rules",
        "## Usage",
        "## Checks",
        "## License",
    ]);
    assert_eq!(
        readme(&gap),
        [
            missing("## Documentation"),
            out_of_order("## Usage", "## Rules")
        ]
    );
    // A section there twice is reported as such, and not as out of order.
    let doubled = with_sections(&[
        "## Usage",
        "## Status",
        "## Usage",
        "## Documentation",
        "## Rules",
        "## Checks",
        "## License",
    ]);
    assert_eq!(readme(&doubled), [twice("## Usage")]);
}

#[test]
fn features_may_stand_once_between_usage_and_documentation() {
    // In its place, it passes; without it, too (README_OK).
    let in_place = README_OK.replace(
        "## Documentation\n",
        "## Features\n\nNone.\n\n## Documentation\n",
    );
    assert_eq!(readme(&in_place), Vec::<String>::new());
    // Anywhere else is one violation.
    let elsewhere: [[&str; 7]; 4] = [
        [
            "## Status",
            "## Features",
            "## Usage",
            "## Documentation",
            "## Rules",
            "## Checks",
            "## License",
        ],
        [
            "## Status",
            "## Usage",
            "## Documentation",
            "## Features",
            "## Rules",
            "## Checks",
            "## License",
        ],
        [
            "## Status",
            "## Usage",
            "## Documentation",
            "## Rules",
            "## Checks",
            "## License",
            "## Features",
        ],
        [
            "## Features",
            "## Status",
            "## Usage",
            "## Documentation",
            "## Rules",
            "## Checks",
            "## License",
        ],
    ];
    for sections in elsewhere {
        assert_eq!(
            readme(&with_sections(&sections)),
            [FEATURES_MISPLACED],
            "{sections:?}"
        );
    }
    // Twice, both in its place, is one violation.
    let doubled = README_OK.replace(
        "## Documentation\n",
        "## Features\n\n## Features\n\n## Documentation\n",
    );
    assert_eq!(readme(&doubled), [twice("## Features")]);
    // With `## Usage` missing, it is judged against `## Documentation` only.
    let no_usage = with_sections(&[
        "## Status",
        "## Features",
        "## Documentation",
        "## Rules",
        "## Checks",
        "## License",
    ]);
    assert_eq!(readme(&no_usage), [missing("## Usage")]);
}

#[test]
fn other_headings_may_stand_anywhere() {
    // ADR-0023's `## Design` among them, before, between and after the
    // sections, and a `### ` heading under one.
    let text = README_OK
        .replace("## Status\n", "## Overview\n\nMore.\n\n## Status\n")
        .replace("## Rules\n", "## Design\n\n### Examples\n\n## Rules\n");
    let text = format!("{text}\n## Appendix\n\nLast.\n");
    assert_eq!(readme(&text), Vec::<String>::new());
}

/// The rank of `section` in [`SECTIONS`], or `None`.
fn rank(section: &str) -> Option<usize> {
    SECTIONS.iter().position(|&known| known == section)
}

#[test]
fn the_section_rule_agrees_with_a_model_of_it() {
    // Headings a README may have, and the sections' own lines.
    const OTHER: &str = "## Examples";
    cargobay_core::testing::check_sized(
        "crates_sections",
        3000,
        |rng, size| {
            // From the shape, with or without Features, then a few changes.
            let mut sections: Vec<&str> = SECTIONS.to_vec();
            if rng.range(0..2u32) == 1 {
                sections.insert(2, FEATURES);
            }
            for _ in 0..rng.range(0..size / 20 + 1) {
                let len = u32::try_from(sections.len()).unwrap_or(u32::MAX);
                let at = rng.range(0..len + 1) as usize;
                let any = *rng
                    .choose(&[SECTIONS.as_slice(), &[FEATURES, OTHER]].concat())
                    .unwrap_or(&OTHER);
                match rng.range(0..3u32) {
                    0 if at < sections.len() => {
                        sections.remove(at);
                    }
                    1 if !sections.is_empty() => {
                        let other = rng.range(0..len) as usize;
                        let last = sections.len() - 1;
                        sections.swap(at.min(last), other);
                    }
                    _ => sections.insert(at, any),
                }
            }
            sections
        },
        |sections| {
            let violations = readme(&with_sections(sections));
            let count = |section: &str| sections.iter().filter(|&&s| s == section).count();
            let found: Vec<&str> = sections.iter().copied().filter(|&s| s != OTHER).collect();
            let mut with_features = SECTIONS.to_vec();
            with_features.insert(2, FEATURES);
            let valid = found == SECTIONS || found == with_features;
            if valid != violations.is_empty() {
                return Err(format!("valid: {valid}, violations: {violations:?}"));
            }
            for section in SECTIONS.iter().chain([&FEATURES]) {
                let is_missing = violations.contains(&missing(section));
                if is_missing != (count(section) == 0 && *section != FEATURES) {
                    return Err(format!("missing {section} wrong: {violations:?}"));
                }
                if violations.contains(&twice(section)) != (count(section) > 1) {
                    return Err(format!("twice {section} wrong: {violations:?}"));
                }
            }
            // In order: the sections there once, as they stand, rise in rank.
            let ranks: Vec<usize> = found
                .iter()
                .filter(|&&s| count(s) == 1)
                .filter_map(|&s| rank(s))
                .collect();
            let ordered = ranks.windows(2).all(|pair| pair[0] < pair[1]);
            let order_violations = violations
                .iter()
                .filter(|v| v.contains("must come before"))
                .count();
            if ordered != (order_violations == 0) || order_violations >= SECTIONS.len() {
                return Err(format!("order wrong: {violations:?}"));
            }
            // Features: misplaced only when there once, and before a Usage
            // or after a Documentation there once.
            let at = |section: &str| sections.iter().position(|&s| s == section);
            let misplaced = count(FEATURES) == 1
                && at(FEATURES).is_some_and(|features| {
                    (count(USAGE) == 1 && at(USAGE).is_some_and(|usage| features < usage))
                        || (count(DOCUMENTATION) == 1
                            && at(DOCUMENTATION).is_some_and(|doc| features > doc))
                });
            if violations.contains(&FEATURES_MISPLACED.to_string()) != misplaced {
                return Err(format!("features wrong: {violations:?}"));
            }
            Ok(())
        },
    );
}

#[test]
fn unknown_task_ids_are_reported_once_each_in_numeric_order() {
    let text = format!("{README_OK}\nAlso M9.10, M9.9, M0.2, M9.9 again and M10.1.\n");
    let unknown = |id: &str| {
        format!("crates/core/README.md names the task {id}, which docs/roadmap.md does not have")
    };
    assert_eq!(
        readme(&text),
        [unknown("M9.9"), unknown("M9.10"), unknown("M10.1")]
    );
    // An ID is checked wherever it is: in a code block too.
    let text = format!("{README_OK}\n```\nM7.7\n```\n");
    assert_eq!(readme(&text), [unknown("M7.7")]);
}

#[test]
fn task_ids_follow_the_boundary_rule() {
    // `M1.2` inside `M1.23` is not named: the digits run on. `xM1.2`,
    // `_M1.2` and `1M1.2` name nothing; a non-ASCII letter before the `M`
    // does not join it.
    assert_eq!(
        task_ids("xM1.2 _M1.2 1M1.2 M1.23 (M1.2) M1.2.3 ÄM1.2 M1. M.1 M1x.2 MM1.2 M01.2"),
        ["M1.23", "M1.2", "M1.2", "M1.2", "M01.2"]
    );
    assert_eq!(task_ids("M1.2M3.4"), ["M1.2"]);
    assert_eq!(task_ids("**M0.9 —"), ["M0.9"]);
    assert_eq!(task_ids(""), Vec::<&str>::new());
    assert_eq!(task_ids("M"), Vec::<&str>::new());
    assert_eq!(task_ids("M12"), Vec::<&str>::new());
    // So with `M1.2` a task, `M1.23` is still unknown, and the other forms
    // name nothing to check.
    let mut only = BTreeSet::new();
    only.insert("M1.2".to_string());
    assert_eq!(unknown_ids("xM1.23 M1.23 M1.2 M1.2", &only), ["M1.23"]);
    // Numeric order, and the same number written another way is another ID.
    assert_eq!(
        unknown_ids("M1.10 M1.9 M10.0 M2.0 M01.9", &only),
        ["M01.9", "M1.9", "M1.10", "M2.0", "M10.0"]
    );
}

#[test]
fn the_roadmap_s_tasks_are_its_task_lines() {
    let text = "# Roadmap\n\
        \n\
        - [ ] **M0.1 — area: open**\n\
        - [x] **M0.10 — area: done**\n\
        - [x] **M2.3 — area: CR LF**\r\n\
        Mentions M3.3 in a sentence.\n\
        \x20 - [ ] **M5.5 — indented**\n\
        - [X] **M6.6 — capital X**\n\
        - [ ] **M7.7 - hyphen**\n\
        - [ ] **M8.8—no spaces**\n\
        - [ ] M9.9 — not bold\n\
        * [ ] **M4.4 — a star**\n\
        - [ ] **M1.2.3 — three parts**\n\
        - [ ] **M1.5**\n";
    let tasks = roadmap_tasks(text).expect("the roadmap has tasks");
    assert_eq!(
        tasks.iter().map(String::as_str).collect::<Vec<_>>(),
        ["M0.1", "M0.10", "M2.3"]
    );
}

#[test]
fn a_roadmap_without_a_task_is_an_error() {
    for text in [
        "",
        "# Roadmap\n\nM1.1 is mentioned, but no line is a task.\n",
    ] {
        let error = roadmap_tasks(text).expect_err("no task");
        assert!(matches!(error, Error::Doc { line: 0, .. }), "{error:?}");
        assert_eq!(
            error.to_string(),
            "docs/roadmap.md: no line starts `- [ ] **M<n>.<m> — ` or `- [x] **M<n>.<m> — `, \
             so there is no task for a README to name; is the root right?"
        );
    }
}

/// A member of a workspace whose manifest is at `manifest`.
fn member(name: &str, manifest: PathBuf) -> Package {
    Package {
        name: name.to_string(),
        version: "0.1.0".to_string(),
        source: None,
        manifest_path: manifest,
        is_member: true,
        dependencies: Vec::new(),
        targets: Vec::new(),
    }
}

/// A manifest of `name` that keeps every rule: [`UNPUBLISHED_OK`]'s for a
/// member [`UNPUBLISHED`] names, else [`MANIFEST_OK`]'s, with the license
/// [`OWN_LICENSES`] gives it, if any.
fn manifest_of(name: &str) -> String {
    if !published(name) {
        return UNPUBLISHED_OK.replace("cargobay-testkit", name);
    }
    let manifest = MANIFEST_OK.replace("cargobay-core", name);
    match OWN_LICENSES.iter().find(|(member, _)| *member == name) {
        Some((_, license)) => manifest.replace(
            "license.workspace = true",
            &format!("license = \"{license}\""),
        ),
        None => manifest,
    }
}

/// A README of `name` in the shape.
fn readme_of(name: &str) -> String {
    README_OK.replace("cargobay-core", name)
}

/// Stand-ins for the root's `LICENSE` and `NOTICE` in these trees, each
/// with a line that no violation may quote.
const LICENSE_TEXT: &str = "Apache License\nVersion 2.0, January 2004\n\
                            A line of LICENSE that must never be printed.\n";
const NOTICE_TEXT: &str = "Cargobay\nA line of NOTICE that must never be printed.\n";

/// Writes [`LICENSE_TEXT`] and [`NOTICE_TEXT`] into the directory `dir` of
/// `tree` (`""` for its root).
fn add_license_files(tree: &TempTree, dir: &str) {
    tree.write(&beside(dir, "LICENSE"), LICENSE_TEXT);
    tree.write(&beside(dir, "NOTICE"), NOTICE_TEXT);
}

/// Writes the member `crates/<dir>`, named `cargobay-<dir>`, with a manifest
/// and README that keep every rule and copies of the root's `LICENSE` and
/// `NOTICE`, and returns it.
fn add_member(tree: &TempTree, dir: &str) -> Package {
    let name = format!("cargobay-{dir}");
    tree.write(&format!("crates/{dir}/Cargo.toml"), manifest_of(&name));
    tree.write(&format!("crates/{dir}/README.md"), readme_of(&name));
    add_license_files(tree, &format!("crates/{dir}"));
    member(&name, tree.path().join(format!("crates/{dir}/Cargo.toml")))
}

/// A scratch repository: a root manifest, `LICENSE` and `NOTICE`, and
/// members in `dirs` that keep every rule.
fn repository(name: &str, dirs: &[&str]) -> (TempTree, Vec<Package>) {
    let tree = TempTree::new(name);
    tree.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n",
    );
    add_license_files(&tree, "");
    let packages = dirs.iter().map(|dir| add_member(&tree, dir)).collect();
    (tree, packages)
}

fn graph(tree: &TempTree, packages: Vec<Package>) -> Metadata {
    Metadata {
        workspace_root: tree.path().to_path_buf(),
        packages,
    }
}

#[test]
fn every_member_is_checked_and_counted() {
    let (tree, mut packages) = repository("crates-pass", &["core", "text"]);
    // A package that is not a member is not checked.
    packages.push(Package {
        is_member: false,
        ..member("left-pad", tree.path().join("vendor/left-pad/Cargo.toml"))
    });
    let report = check(tree.path(), &graph(&tree, packages), &tasks(), &[]);
    assert_eq!(report.violations, Vec::<String>::new());
    assert_eq!(
        report.notes,
        ["members checked: 2, task IDs in docs/roadmap.md: 4"]
    );
}

#[test]
fn a_root_given_with_dot_dot_finds_the_members_cargo_names() {
    // Cargo writes the members' paths with `..` taken out; the root keeps
    // it, as `std::path::absolute` leaves it.
    let (tree, packages) = repository("crates-dotdot", &["core", "text"]);
    let root = tree.path().join("crates/..");
    let report = check(&root, &graph(&tree, packages), &tasks(), &[]);
    assert_eq!(report.violations, Vec::<String>::new());
    assert_eq!(
        report.notes,
        ["members checked: 2, task IDs in docs/roadmap.md: 4"]
    );
}

#[test]
fn each_file_that_cannot_be_read_is_a_violation_and_the_check_goes_on() {
    let (tree, mut packages) = repository(
        "crates-unread",
        &["core", "sys", "text", "gfx", "font", "ui"],
    );
    // Missing.
    fs::remove_file(tree.path().join("crates/sys/README.md")).unwrap();
    // Not a regular file.
    fs::remove_file(tree.path().join("crates/text/README.md")).unwrap();
    fs::create_dir(tree.path().join("crates/text/README.md")).unwrap();
    // Not UTF-8.
    tree.write("crates/gfx/README.md", b"# cargobay-gfx\n\xff\n");
    // Over 1 MiB.
    tree.write(
        "crates/font/README.md",
        format!("{}{}", readme_of("cargobay-font"), "x".repeat(1024 * 1024)),
    );
    // A manifest that is missing (cargo would have said so; the check
    // does not crash).
    fs::remove_file(tree.path().join("crates/ui/Cargo.toml")).unwrap();
    // A member whose manifest is not under the root.
    packages.push(member(
        "cargobay-far",
        PathBuf::from("/elsewhere/far/Cargo.toml"),
    ));

    let report = check(tree.path(), &graph(&tree, packages), &tasks(), &[]);
    let far = walk::shown(Path::new("/elsewhere/far/Cargo.toml"));
    assert_eq!(
        report.violations,
        [
            format!(
                "workspace member `cargobay-far` has its manifest at {far}, which is not under \
                 the root, so it was not checked"
            ),
            "crates/font/README.md cannot be read: the file is larger than the 1048576-byte \
             limit"
                .to_string(),
            "crates/gfx/README.md cannot be read: the file is not UTF-8".to_string(),
            "crates/sys/README.md is missing".to_string(),
            "crates/text/README.md cannot be read: it is not a regular file".to_string(),
            "crates/ui/Cargo.toml is missing".to_string(),
        ]
    );
    assert_eq!(
        report.notes,
        [
            "members checked: 6, task IDs in docs/roadmap.md: 4",
            "ADR-0023, ADR-0028 and ADR-0076 (docs/decisions.md) give the shape of a member's \
             manifest, README and copies, and docs/04-quality.md (`crates`) the rules this check \
             applies.",
        ]
    );
}

#[test]
fn a_linked_readme_manifest_or_member_directory_is_never_read() {
    let (tree, packages) = repository("crates-linked", &["core", "sys", "text"]);
    // Each link leads to a file that keeps the rules, so only the link can
    // fail.
    let outside = TempTree::new("crates-linked-target");
    outside.write("README.md", readme_of("cargobay-core"));
    outside.write("Cargo.toml", manifest_of("cargobay-sys"));
    outside.write("text/Cargo.toml", manifest_of("cargobay-text"));
    outside.write("text/README.md", readme_of("cargobay-text"));
    add_license_files(&outside, "text");
    fs::remove_file(tree.path().join("crates/core/README.md")).unwrap();
    fs::remove_file(tree.path().join("crates/sys/Cargo.toml")).unwrap();
    fs::remove_dir_all(tree.path().join("crates/text")).unwrap();
    for (link, target) in [
        ("crates/core/README.md", outside.path().join("README.md")),
        ("crates/sys/Cargo.toml", outside.path().join("Cargo.toml")),
        ("crates/text", outside.path().join("text")),
    ] {
        if let Err(reason) = symlink(&tree, link, &target) {
            let _ = writeln!(
                io::stderr(),
                "SKIPPED: a_linked_readme_manifest_or_member_directory_is_never_read: {reason}"
            );
            return;
        }
    }
    let report = check(tree.path(), &graph(&tree, packages), &tasks(), &[]);
    let link = |rel: &str, path: &str| {
        format!("{rel} cannot be read: {path} is a symbolic link, which xtask does not follow")
    };
    assert_eq!(
        report.violations,
        [
            link("crates/core/README.md", "crates/core/README.md"),
            link("crates/sys/Cargo.toml", "crates/sys/Cargo.toml"),
            link("crates/text/Cargo.toml", "crates/text"),
            link("crates/text/README.md", "crates/text"),
            link("crates/text/LICENSE", "crates/text"),
            link("crates/text/NOTICE", "crates/text"),
        ]
    );
}

#[test]
fn the_root_manifest_and_each_member_are_checked_in_path_order() {
    let (tree, mut packages) = repository("crates-order", &["text", "core"]);
    tree.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2021\"\n",
    );
    tree.write(
        "crates/text/README.md",
        readme_of("cargobay-text").replace("## Documentation", "## Documentations"),
    );
    tree.write(
        "crates/core/Cargo.toml",
        manifest_of("cargobay-core").replace("readme = ", "publish = false\nreadme = "),
    );
    packages.reverse();
    let report = check(tree.path(), &graph(&tree, packages), &tasks(), &[]);
    assert_eq!(
        report.violations,
        [
            "Cargo.toml sets `workspace.package.edition` to something other than \"2024\": write \
             `edition = \"2024\"` in `[workspace.package]`, the edition every member inherits",
            SETS_PUBLISH,
            "crates/text/README.md has no `## Documentation` line outside code blocks, HTML blocks \
             and comments",
        ]
    );
}

#[test]
fn a_member_at_the_root_reads_the_root_s_files() {
    let tree = TempTree::new("crates-root-member");
    tree.write(
        "Cargo.toml",
        format!(
            "{}\n[workspace]\n\n[workspace.package]\nedition = \"2024\"\n",
            manifest_of("solo")
        ),
    );
    tree.write("README.md", readme_of("solo"));
    add_license_files(&tree, "");
    let packages = || vec![member("solo", tree.path().join("Cargo.toml"))];
    let report = check(tree.path(), &graph(&tree, packages()), &tasks(), &[]);
    assert_eq!(report.violations, Vec::<String>::new());
    assert_eq!(
        report.notes,
        ["members checked: 1, task IDs in docs/roadmap.md: 4"]
    );
    // The member is its own copy: a NOTICE missing at the root is one
    // violation, not also one for the member's copy.
    fs::remove_file(tree.path().join("NOTICE")).unwrap();
    let report = check(tree.path(), &graph(&tree, packages()), &tasks(), &[]);
    assert_eq!(
        report.violations,
        ["the workspace has no NOTICE at its root"]
    );
}

/// Reports a part of a test that cannot run here: never a pass.
fn skipped(test: &str, reason: &str) {
    let _ = writeln!(io::stderr(), "SKIPPED: {test}: {reason}");
}

/// The violation for a root manifest that is a symbolic link.
const LINKED_ROOT: &str =
    "Cargo.toml cannot be read: Cargo.toml is a symbolic link, which xtask does not follow";

#[test]
fn a_root_that_is_a_member_has_its_manifest_read_and_reported_once() {
    let tree = TempTree::new("crates-root-once");
    tree.write("README.md", readme_of("solo"));
    add_license_files(&tree, "");
    let packages = || vec![member("solo", tree.path().join("Cargo.toml"))];
    // A manifest that does not parse: one violation, not one as the
    // workspace's and one as the member's.
    tree.write("Cargo.toml", "[package\nname = \"solo\"\n");
    let report = check(tree.path(), &graph(&tree, packages()), &tasks(), &[]);
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    assert!(
        report.violations[0].starts_with("Cargo.toml cannot be parsed: TOML error at line 1"),
        "{:?}",
        report.violations
    );
    // A linked one, which would pass if it were read.
    let outside = TempTree::new("crates-root-once-target");
    outside.write(
        "Cargo.toml",
        format!(
            "{}\n[workspace]\n\n[workspace.package]\nedition = \"2024\"\n",
            manifest_of("solo")
        ),
    );
    fs::remove_file(tree.path().join("Cargo.toml")).unwrap();
    if let Err(reason) = symlink(&tree, "Cargo.toml", &outside.path().join("Cargo.toml")) {
        skipped(
            "a_root_that_is_a_member_has_its_manifest_read_and_reported_once (link)",
            &reason,
        );
        return;
    }
    let report = check(tree.path(), &graph(&tree, packages()), &tasks(), &[]);
    assert_eq!(report.violations, [LINKED_ROOT]);
    assert_eq!(
        report.notes[0],
        "members checked: 1, task IDs in docs/roadmap.md: 4"
    );
}

#[test]
fn a_linked_root_manifest_is_a_violation_and_the_members_are_still_checked() {
    let (tree, mut packages) = repository("crates-root-linked", &["core", "text"]);
    let outside = TempTree::new("crates-root-linked-target");
    outside.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n",
    );
    fs::remove_file(tree.path().join("Cargo.toml")).unwrap();
    if let Err(reason) = symlink(&tree, "Cargo.toml", &outside.path().join("Cargo.toml")) {
        skipped(
            "a_linked_root_manifest_is_a_violation_and_the_members_are_still_checked",
            &reason,
        );
        return;
    }
    tree.write(
        "crates/text/Cargo.toml",
        manifest_of("cargobay-text").replace("readme = ", "publish = false\nreadme = "),
    );
    packages.reverse();
    let report = check(tree.path(), &graph(&tree, packages), &tasks(), &[]);
    assert_eq!(
        report.violations,
        [
            LINKED_ROOT,
            &SETS_PUBLISH.replace("crates/core", "crates/text"),
        ]
    );
}

/// The violation for the member copy `rel` of the root's `name` that is not
/// the same bytes.
fn differs(rel: &str, name: &str) -> String {
    format!("{rel} is not byte for byte the root's {name}: copy the root's {name} over it")
}

/// Asserts that no violation quotes a line of [`LICENSE_TEXT`] or
/// [`NOTICE_TEXT`].
fn quotes_no_license_line(violations: &[String]) {
    assert!(
        violations
            .iter()
            .all(|violation| !violation.contains("must never be printed")
                && !violation.contains("January 2004")),
        "{violations:?}"
    );
}

#[test]
fn each_member_keeps_copies_of_license_and_notice_byte_for_byte() {
    let (tree, packages) = repository(
        "crates-copies",
        &["core", "sys", "text", "gfx", "font", "ui"],
    );
    // Missing.
    fs::remove_file(tree.path().join("crates/core/LICENSE")).unwrap();
    // CR LF line endings: other bytes, the same text to a reader.
    tree.write("crates/sys/NOTICE", NOTICE_TEXT.replace('\n', "\r\n"));
    // Not a regular file.
    fs::remove_file(tree.path().join("crates/text/NOTICE")).unwrap();
    fs::create_dir(tree.path().join("crates/text/NOTICE")).unwrap();
    // Not UTF-8.
    tree.write("crates/gfx/LICENSE", b"Apache License\n\xff\n");
    // One byte short: without its last newline.
    tree.write(
        "crates/font/LICENSE",
        LICENSE_TEXT.strip_suffix('\n').unwrap(),
    );
    // Over 1 MiB, starting with the root's text.
    tree.write(
        "crates/ui/NOTICE",
        format!("{NOTICE_TEXT}{}", "x".repeat(1024 * 1024)),
    );
    let report = check(tree.path(), &graph(&tree, packages), &tasks(), &[]);
    assert_eq!(
        report.violations,
        [
            "crates/core/LICENSE is missing".to_string(),
            differs("crates/font/LICENSE", "LICENSE"),
            "crates/gfx/LICENSE cannot be read: the file is not UTF-8".to_string(),
            differs("crates/sys/NOTICE", "NOTICE"),
            "crates/text/NOTICE cannot be read: it is not a regular file".to_string(),
            "crates/ui/NOTICE cannot be read: the file is larger than the 1048576-byte limit"
                .to_string(),
        ]
    );
    quotes_no_license_line(&report.violations);
    assert_eq!(
        report.notes[0],
        "members checked: 6, task IDs in docs/roadmap.md: 4"
    );
}

#[test]
fn a_linked_copy_is_never_read() {
    let (tree, packages) = repository("crates-copy-linked", &["core", "text"]);
    // The link leads to the root's bytes, so only the link can fail.
    let outside = TempTree::new("crates-copy-linked-target");
    outside.write("LICENSE", LICENSE_TEXT);
    fs::remove_file(tree.path().join("crates/text/LICENSE")).unwrap();
    if let Err(reason) = symlink(
        &tree,
        "crates/text/LICENSE",
        &outside.path().join("LICENSE"),
    ) {
        skipped("a_linked_copy_is_never_read", &reason);
        return;
    }
    let report = check(tree.path(), &graph(&tree, packages), &tasks(), &[]);
    assert_eq!(
        report.violations,
        [
            "crates/text/LICENSE cannot be read: crates/text/LICENSE is a symbolic link, which \
             xtask does not follow"
        ]
    );
}

#[test]
fn a_root_without_license_or_notice_is_one_violation_each() {
    let (tree, packages) = repository("crates-root-copies", &["core", "text"]);
    let metadata = graph(&tree, packages);
    // Without the root's NOTICE, the members' copies of it are not compared,
    // even one that differs; their LICENSE still is.
    fs::remove_file(tree.path().join("NOTICE")).unwrap();
    tree.write("crates/text/NOTICE", "Another notice.\n");
    tree.write("crates/text/LICENSE", "Another license.\n");
    let report = check(tree.path(), &metadata, &tasks(), &[]);
    assert_eq!(
        report.violations,
        [
            "the workspace has no NOTICE at its root".to_string(),
            differs("crates/text/LICENSE", "LICENSE"),
        ]
    );
    // A copy that is missing is still missing.
    fs::remove_file(tree.path().join("crates/core/NOTICE")).unwrap();
    let report = check(tree.path(), &metadata, &tasks(), &[]);
    assert_eq!(
        report.violations,
        [
            "the workspace has no NOTICE at its root".to_string(),
            "crates/core/NOTICE is missing".to_string(),
            differs("crates/text/LICENSE", "LICENSE"),
        ]
    );
    // A root LICENSE that cannot be read is one violation, and no copy of it
    // is compared.
    fs::remove_file(tree.path().join("LICENSE")).unwrap();
    fs::create_dir(tree.path().join("LICENSE")).unwrap();
    let report = check(tree.path(), &metadata, &tasks(), &[]);
    assert_eq!(
        report.violations,
        [
            "LICENSE cannot be read: it is not a regular file",
            "the workspace has no NOTICE at its root",
            "crates/core/NOTICE is missing",
        ]
    );
    // A linked root NOTICE is named, and not read.
    let outside = TempTree::new("crates-root-copies-target");
    outside.write("NOTICE", NOTICE_TEXT);
    if let Err(reason) = symlink(&tree, "NOTICE", &outside.path().join("NOTICE")) {
        skipped(
            "a_root_without_license_or_notice_is_one_violation_each (link)",
            &reason,
        );
        return;
    }
    let report = check(tree.path(), &metadata, &tasks(), &[]);
    assert_eq!(
        report.violations,
        [
            "LICENSE cannot be read: it is not a regular file",
            "NOTICE cannot be read: NOTICE is a symbolic link, which xtask does not follow",
            "crates/core/NOTICE is missing",
        ]
    );
    quotes_no_license_line(&report.violations);
}

#[test]
fn the_check_cannot_run_without_a_readable_roadmap() {
    // The roadmap is read before cargo is asked anything.
    let tree = TempTree::new("crates-no-roadmap");
    let error = run(tree.path()).expect_err("there is no roadmap");
    assert!(
        matches!(&error, Error::Read { source, .. } if source.kind() == io::ErrorKind::NotFound),
        "{error:?}"
    );
    assert!(error.to_string().starts_with("cannot read `"), "{error}");

    tree.write("docs/roadmap.md", "# Roadmap\n\nNothing planned.\n");
    let error = run(tree.path()).expect_err("there is no task");
    assert!(
        error
            .to_string()
            .starts_with("docs/roadmap.md: no line starts "),
        "{error}"
    );

    fs::remove_file(tree.path().join("docs/roadmap.md")).unwrap();
    fs::create_dir(tree.path().join("docs/roadmap.md")).unwrap();
    let error = run(tree.path()).expect_err("the roadmap is a directory");
    assert!(
        error.to_string().ends_with(": it is not a regular file"),
        "{error}"
    );

    // A linked roadmap is named, and not read.
    let outside = TempTree::new("crates-roadmap-target");
    outside.write(
        "roadmap.md",
        "- [ ] **M0.1 — this line must never be printed**\n",
    );
    fs::remove_dir(tree.path().join("docs/roadmap.md")).unwrap();
    if let Err(reason) = symlink(&tree, "docs/roadmap.md", &outside.path().join("roadmap.md")) {
        let _ = writeln!(
            io::stderr(),
            "SKIPPED: the_check_cannot_run_without_a_readable_roadmap (link): {reason}"
        );
        return;
    }
    let error = run(tree.path()).expect_err("the roadmap is a link");
    let message = error.to_string();
    assert!(
        message.ends_with(": docs/roadmap.md is a symbolic link, which xtask does not follow"),
        "{message}"
    );
    assert!(!message.contains("must never be printed"), "{message}");
}

#[test]
fn lexical_takes_out_dot_and_dot_dot_without_the_file_system() {
    assert_eq!(lexical(Path::new("/a/./b/../c/")), PathBuf::from("/a/c"));
    assert_eq!(lexical(Path::new("/a/b/../../..")), PathBuf::from("/"));
    assert_eq!(
        member_dir(Path::new("/r"), Path::new("/r/crates/x/../y/Cargo.toml")),
        Some("crates/y".to_string())
    );
    assert_eq!(
        member_dir(Path::new("/r"), Path::new("/r/Cargo.toml")),
        Some(String::new())
    );
    assert_eq!(
        member_dir(Path::new("/r"), Path::new("/r/../s/Cargo.toml")),
        None
    );
    assert_eq!(
        member_dir(Path::new("/r"), Path::new("/rx/Cargo.toml")),
        None
    );
}

#[test]
fn the_real_workspace_passes() {
    // `..`, as in the root `layers` is tested on: the members are found
    // all the same.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let report = run(&root).expect("the check runs on the real workspace");
    assert_eq!(report.violations, Vec::<String>::new());
    assert!(
        report.notes[0].starts_with("members checked: 26, task IDs in docs/roadmap.md: "),
        "{:?}",
        report.notes
    );
}

/// Whether a task ID starts at byte `at` of `text`, by the definition
/// written out again (not through [`leading_id`]): `M` with no ASCII letter,
/// digit or `_` before it, then digits, `.` and digits, each run as long as
/// it goes. Returns its length.
fn model_id_at(text: &[u8], at: usize) -> Option<usize> {
    if text.get(at) != Some(&b'M') {
        return None;
    }
    if at > 0 && matches!(text.get(at - 1), Some(b) if b.is_ascii_alphanumeric() || *b == b'_') {
        return None;
    }
    let mut end = at + 1;
    while text.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if end == at + 1 || text.get(end) != Some(&b'.') {
        return None;
    }
    end += 1;
    let minor = end;
    while text.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    (end > minor).then_some(end - at)
}

#[test]
fn the_scanners_keep_their_rules_on_generated_text() {
    // Pieces that make task IDs, near misses, fences, sections, task lines,
    // line endings and characters that no message may hold.
    const PIECES: &[&str] = &[
        "M",
        "1",
        "23",
        ".",
        "x",
        "_",
        "Ä",
        " ",
        "\n",
        "\r\n",
        "\r",
        "\u{feff}",
        "```",
        "~~~",
        "    ",
        "\t",
        "## Status",
        "## Usage",
        "## Features",
        "## Documentation",
        "## Rules",
        "## Checks",
        "## License",
        "## Design",
        "# cargobay-core",
        "- [ ] **",
        "- [x] **",
        " — ",
        "—",
        "`",
        "M1.2",
        "M0.10",
    ];
    cargobay_core::testing::check_sized(
        "crates_scanners",
        2000,
        |rng, size| {
            let mut text = String::new();
            for _ in 0..rng.range(0..size + 1) {
                text.push_str(rng.choose(PIECES).copied().unwrap_or(""));
            }
            text
        },
        |text| {
            // Every ID the model finds, and nothing else, in order.
            let bytes = text.as_bytes();
            let expected: Vec<&str> = (0..bytes.len())
                .filter_map(|at| Some(&text[at..at + model_id_at(bytes, at)?]))
                .collect();
            let found = task_ids(text);
            if found != expected {
                return Err(format!("task_ids gave {found:?}, the model {expected:?}"));
            }
            // Unknown IDs: each once, strictly in numeric order.
            let unknown = unknown_ids(text, &tasks());
            if let Some(pair) = unknown
                .windows(2)
                .find(|pair| numeric_order(pair[0]) >= numeric_order(pair[1]))
            {
                return Err(format!("unknown IDs out of order or repeated: {pair:?}"));
            }
            // Each roadmap task is an ID on a task line.
            if let Ok(found) = roadmap_tasks(text) {
                for task in &found {
                    let on_a_line = text.split('\n').any(|line| {
                        ["- [ ] **", "- [x] **"]
                            .iter()
                            .any(|prefix| line.starts_with(&format!("{prefix}{task} — ")))
                    });
                    if leading_id(task) != Some(task.as_str()) || !on_a_line {
                        return Err(format!("{task} is not a task line's ID"));
                    }
                }
            }
            // A README's violations quote nothing of it: none of these
            // characters is in a message, a path, the name or an ID.
            let violations = readme(text);
            if let Some(violation) = violations
                .iter()
                .find(|violation| violation.contains(['Ä', '~', '_', '\r', '\n', '\u{feff}', '\t']))
            {
                return Err(format!("a violation quotes the text: {violation:?}"));
            }
            let first = text.strip_prefix('\u{feff}').unwrap_or(text);
            let first = first.split('\n').next().unwrap_or("");
            let first_ok = first.strip_suffix('\r').unwrap_or(first) == "# cargobay-core";
            if violations.contains(&FIRST_LINE.to_string()) == first_ok {
                return Err(format!("the first-line rule is wrong for {first:?}"));
            }
            Ok(())
        },
    );
}

/// A dependency of `kind` on the workspace member `name`, by `req`, as
/// `cargo metadata` gives a path dependency.
fn on(name: &str, req: &str, kind: Kind) -> Dependency {
    Dependency {
        name: name.to_string(),
        source: None,
        req: req.to_string(),
        path: Some(PathBuf::from(format!("/w/{name}"))),
        kind,
    }
}

/// The member `name`, at version 0.1.0, declaring `dependencies`.
fn with(name: &str, dependencies: Vec<Dependency>) -> Package {
    Package {
        dependencies,
        ..member(name, PathBuf::from(format!("/w/{name}/Cargo.toml")))
    }
}

/// [`dependency_violations`] of a workspace of `packages`.
fn dependencies_of(packages: Vec<Package>) -> Vec<String> {
    dependency_violations(&Metadata {
        workspace_root: PathBuf::from("/w"),
        packages,
    })
}

/// The violation for `from`'s dependency of `kind` on the published `to` by
/// another requirement than `^0.1.0`.
fn other_requirement(from: &str, to: &str, kind: &str) -> String {
    format!(
        "`{from}` has `{to}` as a {kind} by a requirement other than `^0.1.0`, its own version: \
         write `{to}.workspace = true`, with the workspace's version in \
         `[workspace.dependencies]`"
    )
}

/// The violation for `from`'s dependency of `kind` on `to`, which crates.io
/// never gets.
fn never_published(from: &str, to: &str, kind: &str) -> String {
    format!(
        "`{from}` has `{to}` as a {kind}, but crates.io never gets `{to}` (ADR-0076): a \
         published crate's dependency is published too, or, as a dev-dependency, named by path \
         only, which cargo leaves out of the package"
    )
}

#[test]
fn a_published_crate_depends_on_published_members_by_its_own_version() {
    assert_eq!(
        dependencies_of(vec![
            with("cargobay-core", Vec::new()),
            with(
                "cargobay-text",
                vec![
                    on("cargobay-core", "^0.1.0", Kind::Normal),
                    on("cargobay-core", "^0.1.0", Kind::Build),
                    on("cargobay-core", "^0.1.0", Kind::Dev),
                ],
            ),
            with("cargobay-testkit", Vec::new()),
            // A dev-dependency by path only, on any member: cargo leaves it
            // out of the package.
            with(
                "cargobay-ui",
                vec![
                    on("cargobay-testkit", "*", Kind::Dev),
                    on("cargobay-core", "*", Kind::Dev),
                ],
            ),
        ]),
        Vec::<String>::new()
    );
}

#[test]
fn a_dependency_by_another_requirement_fails_but_a_dev_dependency_by_path() {
    for req in ["*", "^0.0.9", "=0.1.0", "^0.1", "0.1.0", "^0.2.0"] {
        let violations = dependencies_of(vec![
            with("cargobay-core", Vec::new()),
            with(
                "cargobay-text",
                vec![
                    on("cargobay-core", req, Kind::Normal),
                    on("cargobay-core", req, Kind::Build),
                    on("cargobay-core", req, Kind::Dev),
                ],
            ),
        ]);
        let mut wanted = vec![
            other_requirement("cargobay-text", "cargobay-core", "normal dependency"),
            other_requirement("cargobay-text", "cargobay-core", "build-dependency"),
        ];
        if req != "*" {
            wanted.push(other_requirement(
                "cargobay-text",
                "cargobay-core",
                "dev-dependency",
            ));
        }
        assert_eq!(violations, wanted, "{req}");
        // The requirement found is never quoted.
        assert!(
            violations
                .iter()
                .all(|violation| !violation.contains(&format!("`{req}`"))),
            "{violations:?}"
        );
    }
}

#[test]
fn a_published_crate_never_depends_on_an_unpublished_member() {
    for unpublished in UNPUBLISHED {
        let violations = dependencies_of(vec![
            with(unpublished, Vec::new()),
            with(
                "cargobay-text",
                vec![
                    on(unpublished, "^0.1.0", Kind::Normal),
                    on(unpublished, "^0.1.0", Kind::Build),
                    on(unpublished, "^0.1.0", Kind::Dev),
                    on(unpublished, "*", Kind::Dev),
                ],
            ),
        ]);
        assert_eq!(
            violations,
            [
                never_published("cargobay-text", unpublished, "normal dependency"),
                never_published("cargobay-text", unpublished, "build-dependency"),
                never_published("cargobay-text", unpublished, "dev-dependency"),
            ],
            "{unpublished}"
        );
    }
}

#[test]
fn only_what_published_members_declare_on_members_is_checked() {
    let registry = Dependency {
        source: Some(metadata::CRATES_IO.to_string()),
        ..on("cargobay-core", "=9.9.9", Kind::Normal)
    };
    let not_member = on("left-pad", "*", Kind::Normal);
    assert_eq!(
        dependencies_of(vec![
            with("cargobay-core", Vec::new()),
            // crates.io never gets `cargobay-bench`, so nothing it declares
            // is checked.
            with(
                "cargobay-bench",
                vec![on("cargobay-core", "*", Kind::Normal)],
            ),
            // A registry dependency named like a member, and a path that is
            // not a member, are `deps`' business.
            with("cargobay-text", vec![registry, not_member]),
            Package {
                is_member: false,
                ..with("left-pad", vec![on("cargobay-testkit", "*", Kind::Normal)])
            },
        ]),
        Vec::<String>::new()
    );
}

#[test]
fn dependency_violations_come_in_the_order_of_the_members_names() {
    assert_eq!(
        dependencies_of(vec![
            with("cargobay-ui", vec![on("cargobay-core", "*", Kind::Normal)]),
            with("cargobay-core", Vec::new()),
            with(
                "cargobay-text",
                vec![
                    on("cargobay-testkit", "^0.1.0", Kind::Normal),
                    on("cargobay-core", "*", Kind::Normal),
                ],
            ),
            with("cargobay-testkit", Vec::new()),
        ]),
        [
            never_published("cargobay-text", "cargobay-testkit", "normal dependency"),
            other_requirement("cargobay-text", "cargobay-core", "normal dependency"),
            other_requirement("cargobay-ui", "cargobay-core", "normal dependency"),
        ]
    );
}

/// Bundled files of a scratch tree: a font that is not UTF-8, and a theme.
const PAIRS: [Bundled; 2] = [
    Bundled {
        owner: "cargobay-font",
        original: "assets/fonts/a.ttf",
        copy: "crates/font/fonts/a.ttf",
    },
    Bundled {
        owner: "cargobay-ui",
        original: "themes/t.toml",
        copy: "crates/ui/themes/t.toml",
    },
];

/// The members that own [`PAIRS`].
const OWNERS: [&str; 2] = ["cargobay-font", "cargobay-ui"];

/// The bytes of the font in [`PAIRS`]: not UTF-8.
const FONT: &[u8] = b"\x00\x01\x00\x00\xff\xfe a line of a font that must never be printed\n";

/// The text of the theme in [`PAIRS`].
const THEME: &str = "[theme]\nname = \"a line of a theme that must never be printed\"\n";

/// A scratch tree with each file of [`PAIRS`] and its copy, the same bytes.
fn bundled_tree(name: &str) -> TempTree {
    let tree = TempTree::new(name);
    for Bundled { original, copy, .. } in &PAIRS {
        let bytes: &[u8] = if original.ends_with(".ttf") {
            FONT
        } else {
            THEME.as_bytes()
        };
        tree.write(original, bytes);
        tree.write(copy, bytes);
    }
    tree
}

#[test]
fn copies_byte_for_byte_their_originals_pass() {
    let tree = bundled_tree("crates-bundled-same");
    assert_eq!(
        bundled_violations(tree.path(), &PAIRS, &OWNERS),
        Vec::<String>::new()
    );
    assert_eq!(
        bundled_violations(tree.path(), &[], &OWNERS),
        Vec::<String>::new()
    );
}

#[test]
fn only_the_copies_of_the_workspace_s_members_are_checked() {
    let tree = bundled_tree("crates-bundled-owners");
    fs::remove_file(tree.path().join("crates/font/fonts/a.ttf")).unwrap();
    fs::remove_file(tree.path().join("themes/t.toml")).unwrap();
    // A workspace without `cargobay-ui` compiles its theme in nowhere.
    assert_eq!(
        bundled_violations(tree.path(), &PAIRS, &["cargobay-font", "cargobay-core"]),
        ["crates/font/fonts/a.ttf is missing"]
    );
    assert_eq!(
        bundled_violations(tree.path(), &PAIRS, &["cargobay-ui"]),
        ["themes/t.toml is missing"]
    );
    assert_eq!(
        bundled_violations(tree.path(), &PAIRS, &[]),
        Vec::<String>::new()
    );
}

#[test]
fn each_copy_that_differs_or_cannot_be_read_is_one_violation() {
    let differs = |copy: &str, original: &str| {
        format!(
            "{copy} is not byte for byte {original}: copy {original} over it, since the crate \
             compiles its copy in"
        )
    };
    // One byte changed, at the end.
    let tree = bundled_tree("crates-bundled-byte");
    let mut changed = FONT.to_vec();
    if let Some(last) = changed.last_mut() {
        *last = b'\r';
    }
    tree.write("crates/font/fonts/a.ttf", &changed);
    // CR LF line endings: other bytes, the same text to a reader.
    tree.write("crates/ui/themes/t.toml", THEME.replace('\n', "\r\n"));
    let violations = bundled_violations(tree.path(), &PAIRS, &OWNERS);
    assert_eq!(
        violations,
        [
            differs("crates/font/fonts/a.ttf", "assets/fonts/a.ttf"),
            differs("crates/ui/themes/t.toml", "themes/t.toml"),
        ]
    );
    assert!(
        violations
            .iter()
            .all(|violation| !violation.contains("must never be printed")),
        "{violations:?}"
    );

    // A missing copy, and a copy that is a directory.
    let tree = bundled_tree("crates-bundled-missing");
    fs::remove_file(tree.path().join("crates/font/fonts/a.ttf")).unwrap();
    fs::remove_file(tree.path().join("crates/ui/themes/t.toml")).unwrap();
    fs::create_dir(tree.path().join("crates/ui/themes/t.toml")).unwrap();
    assert_eq!(
        bundled_violations(tree.path(), &PAIRS, &OWNERS),
        [
            "crates/font/fonts/a.ttf is missing",
            "crates/ui/themes/t.toml cannot be read: it is not a regular file",
        ]
    );

    // A missing original: one violation, and its copy is only read.
    let tree = bundled_tree("crates-bundled-original");
    fs::remove_file(tree.path().join("themes/t.toml")).unwrap();
    tree.write("crates/ui/themes/t.toml", "another theme\n");
    assert_eq!(
        bundled_violations(tree.path(), &PAIRS, &OWNERS),
        ["themes/t.toml is missing"]
    );
}

#[test]
fn a_linked_copy_or_original_is_never_read() {
    let tree = bundled_tree("crates-bundled-linked");
    let outside = TempTree::new("crates-bundled-linked-target");
    outside.write("a.ttf", FONT);
    outside.write("themes/t.toml", THEME);
    fs::remove_file(tree.path().join("crates/font/fonts/a.ttf")).unwrap();
    fs::remove_dir_all(tree.path().join("themes")).unwrap();
    for (link, target) in [
        ("crates/font/fonts/a.ttf", outside.path().join("a.ttf")),
        ("themes", outside.path().join("themes")),
    ] {
        if let Err(reason) = symlink(&tree, link, &target) {
            skipped("a_linked_copy_or_original_is_never_read", &reason);
            return;
        }
    }
    let link = |rel: &str, path: &str| {
        format!("{rel} cannot be read: {path} is a symbolic link, which xtask does not follow")
    };
    assert_eq!(
        bundled_violations(tree.path(), &PAIRS, &OWNERS),
        [
            link("crates/font/fonts/a.ttf", "crates/font/fonts/a.ttf"),
            link("themes/t.toml", "themes"),
        ]
    );
}

#[test]
fn read_bytes_reads_a_file_up_to_its_limit() {
    let tree = TempTree::new("crates-read-bytes");
    tree.write("a.bin", [0xff_u8; 8]);
    assert_eq!(read_bytes(tree.path(), "a.bin", 8).unwrap(), [0xff_u8; 8]);
    let error = read_bytes(tree.path(), "a.bin", 7).unwrap_err();
    assert_eq!(
        unreadable(tree.path(), "a.bin", &error),
        "a.bin cannot be read: the file is larger than the 7-byte limit"
    );
}

#[test]
fn the_check_reports_dependencies_and_copies_after_the_members() {
    let (tree, mut packages) = repository("crates-check-rules", &["core", "text"]);
    // Copies that `cargobay-text` and `cargobay-font` would own: only the
    // member's are checked.
    let pairs = [
        Bundled {
            owner: "cargobay-text",
            original: "assets/fonts/a.ttf",
            copy: "crates/font/fonts/a.ttf",
        },
        Bundled {
            owner: "cargobay-text",
            original: "themes/t.toml",
            copy: "crates/ui/themes/t.toml",
        },
        Bundled {
            owner: "cargobay-font",
            original: "themes/t.toml",
            copy: "crates/font/t.toml",
        },
    ];
    tree.write("assets/fonts/a.ttf", FONT);
    tree.write("themes/t.toml", FONT);
    tree.write("crates/font/fonts/a.ttf", FONT);
    packages[1]
        .dependencies
        .push(on("cargobay-core", "*", Kind::Normal));
    let report = check(tree.path(), &graph(&tree, packages), &tasks(), &pairs);
    assert_eq!(
        report.violations,
        [
            other_requirement("cargobay-text", "cargobay-core", "normal dependency"),
            "crates/ui/themes/t.toml is missing".to_string(),
        ]
    );
    assert_eq!(
        report.notes[1],
        "ADR-0023, ADR-0028 and ADR-0076 (docs/decisions.md) give the shape of a member's \
         manifest, README and copies, and docs/04-quality.md (`crates`) the rules this check \
         applies."
    );
}

#[test]
fn the_real_bundled_files_are_the_ones_the_crates_compile_in() {
    // Every file `include_bytes!` or `include_str!` names in `font`, `ui`
    // and `editor` outside a test is a copy that [`BUNDLED`] keeps.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for (source, prefix) in [
        ("crates/font/src/bundled.rs", "crates/font/"),
        ("crates/ui/src/theme.rs", "crates/ui/"),
        ("crates/editor/src/keymap.rs", "crates/editor/"),
    ] {
        let text = fs::read_to_string(root.join(source)).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap_or_default();
        let included: Vec<String> = code
            .split("include_")
            .skip(1)
            .filter_map(|rest| rest.split('"').nth(1))
            .map(|path| format!("{prefix}{}", path.trim_start_matches("../")))
            .collect();
        assert!(!included.is_empty(), "{source}");
        for path in included {
            assert!(
                BUNDLED.iter().any(|entry| entry.copy == path),
                "{source} compiles in {path}, which BUNDLED does not keep"
            );
        }
    }
    // Each copy's owner is the package in the folder it is in, so that a
    // renamed member cannot leave its copies unchecked.
    for entry in &BUNDLED {
        let dir: String = entry.copy.split('/').take(2).collect::<Vec<_>>().join("/");
        let manifest = fs::read_to_string(root.join(&dir).join("Cargo.toml")).unwrap();
        assert!(
            manifest.contains(&format!("\nname = \"{}\"\n", entry.owner)),
            "{} is in {dir}, which is not {}",
            entry.copy,
            entry.owner
        );
    }
}
