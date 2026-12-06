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

//! The site's pages (ADR-0080): where each one goes, what its head says to
//! search engines and link previews, its structured data, the navigation
//! between them, and the sitemap that lists them. Each page is its body,
//! from `site/pages/`, inside `site/layout.html`.
//!
//! Ported from nadir xtask `site/pages.rs` (Nadir's ADR-0088). Adapted for
//! Cargobay: its pages, five of them Architecture pages; no recordings or
//! download, so no video or application in the structured data, and
//! jabbott.dev's portrait as the picture of every page; and a commit date
//! only when the workflow gave one.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use cargobay_codec::json::{self, Number, Value};

use super::markdown;
use super::page::{self, REPOSITORY, SITE_URL, Site, escape};

/// jabbott.dev's own nodes in the structured data, which this site's refer
/// to, as Nadir's and Doctrina's do.
const PARENT_SITE_ID: &str = "https://jabbott.dev/#website";
const PERSON_ID: &str = "https://jabbott.dev/#person";

/// What Cargobay is, in the structured data.
const SOFTWARE: &str = "A zero-dependency IDE for Linux, macOS, and Windows, written in Rust \
                        from the ground up with no third-party crates: its own OS bindings, \
                        rasterizer, font renderer, UI toolkit, text engine, parsers, protocols, \
                        and terminal emulator.";

/// The picture every page gives link previews: the author's portrait, as
/// jabbott.dev's pages give it, since Cargobay records no screens yet.
const IMAGE: &str = "https://avatars.githubusercontent.com/u/84321953?v=4";

/// A page of the site.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Spec {
    /// What names it in code, the stylesheet (`page--<key>`), and the
    /// navigation.
    pub(crate) key: &'static str,
    /// Its folder below the site's root, with a `/` at the end, or empty
    /// for the home page.
    pub(crate) path: &'static str,
    /// Its name in the navigation and the breadcrumbs.
    pub(crate) name: &'static str,
    /// Its `<title>`: 60 characters at most, so search results show it
    /// whole.
    pub(crate) title: &'static str,
    /// What it is, for search results and link previews: 160 characters at
    /// most.
    pub(crate) description: &'static str,
    /// Its body's template, relative to the workspace.
    pub(crate) body: &'static str,
    /// The diagram file it shows, if it is an Architecture page.
    pub(crate) diagrams: Option<&'static str>,
    /// The page above it in the breadcrumbs, besides the home page.
    pub(crate) parent: Option<&'static str>,
    /// Whether the navigation and the footer list it.
    pub(crate) in_nav: bool,
}

/// The shell of every page, relative to the workspace root.
pub(crate) const LAYOUT: &str = "site/layout.html";

/// The template of every Architecture page's body.
const ARCHITECTURE_BODY: &str = "site/pages/architecture.html";

/// The site's pages, in the order of its navigation and sitemap.
pub(crate) const PAGES: &[Spec] = &[
    Spec {
        key: "home",
        path: "",
        name: "Home",
        title: "Cargobay: An IDE in Rust with No Third-Party Crates",
        description: "Cargobay is an IDE written in Rust from the ground up with no third-party \
                      crates. See its features, its gate on each commit, its guide, and its \
                      architecture.",
        body: "site/pages/home.html",
        diagrams: None,
        parent: None,
        in_nav: true,
    },
    Spec {
        key: "features",
        path: "features/",
        name: "Features",
        title: "Features of Cargobay, a Zero-Dependency IDE in Rust",
        description: "Every feature of Cargobay, an IDE in Rust, from its text engine and UI \
                      to toolchains, Git, AI, and mobile builds, each shipped, in progress, or \
                      planned.",
        body: "site/pages/features.html",
        diagrams: None,
        parent: None,
        in_nav: true,
    },
    Spec {
        key: "demos-and-plans",
        path: "demos-and-plans/",
        name: "Demos and Plans",
        title: "Cargobay Demos and Roadmap: Its Gate, Runs, and Plans",
        description: "Cargobay's gate and two of its libraries, run on the latest commit of \
                      main that passed CI, then its roadmap: every milestone and task, done and \
                      to come.",
        body: "site/pages/demos-and-plans.html",
        diagrams: None,
        parent: None,
        in_nav: true,
    },
    Spec {
        key: "instructions",
        path: "instructions/",
        name: "Instructions",
        title: "Build and Run Cargobay: A Guide to the Rust IDE",
        description: "How to build Cargobay from source and run it on Linux: what it needs, \
                      cargo cb, the shell's shortcuts and command palette, settings, keymaps, \
                      and the checks.",
        body: "site/pages/instructions.html",
        diagrams: None,
        parent: None,
        in_nav: true,
    },
    Spec {
        key: "architecture",
        path: "architecture/",
        name: "Architecture",
        title: "Cargobay Architecture: C4 Diagrams of a Rust IDE",
        description: "C4 diagrams of Cargobay, an IDE in Rust: its programs among the people \
                      and systems around them, the components inside them, and its crates by \
                      layer.",
        body: ARCHITECTURE_BODY,
        diagrams: Some("diagrams/c4-architecture.md"),
        parent: None,
        in_nav: true,
    },
    Spec {
        key: "components",
        path: "architecture/components/",
        name: "Components",
        title: "Cargobay's Components: Inside Each Part of a Rust IDE",
        description: "Component diagrams of Cargobay, an IDE in Rust: the subsystems and what \
                      each offers the others, from text and formats to the OS layer, languages, \
                      and agents.",
        body: ARCHITECTURE_BODY,
        diagrams: Some("diagrams/component-diagrams.md"),
        parent: Some("architecture"),
        in_nav: false,
    },
    Spec {
        key: "classes",
        path: "architecture/classes/",
        name: "The main types",
        title: "Cargobay's Types: Class Diagrams of a Rust IDE",
        description: "Class diagrams of Cargobay's main types, crate by crate: the rope and \
                      undo tree, the parsers, the rasterizer and fonts, the UI toolkit, and the \
                      editor.",
        body: ARCHITECTURE_BODY,
        diagrams: Some("diagrams/class-diagrams.md"),
        parent: Some("architecture"),
        in_nav: false,
    },
    Spec {
        key: "sequences",
        path: "architecture/sequences/",
        name: "Sequences",
        title: "Cargobay in Motion: Sequence Diagrams of a Rust IDE",
        description: "Sequence diagrams of Cargobay, an IDE in Rust: the gate, fuzzing, \
                      loading and saving a file, undo, startup to the first frame, and what is \
                      planned.",
        body: ARCHITECTURE_BODY,
        diagrams: Some("diagrams/sequence-diagrams.md"),
        parent: Some("architecture"),
        in_nav: false,
    },
    Spec {
        key: "data-flow-and-state",
        path: "architecture/data-flow-and-state/",
        name: "Data flow and state",
        title: "Cargobay's Data Flow and State Diagrams",
        description: "Data flow and state diagrams of Cargobay, an IDE in Rust: how files, \
                      buffers, and fuzz runs move through it, and the states of its saves, \
                      trust, and more.",
        body: ARCHITECTURE_BODY,
        diagrams: Some("diagrams/data-flow-and-state.md"),
        parent: Some("architecture"),
        in_nav: false,
    },
];

/// The page `key`.
fn spec(key: &str) -> Option<&'static Spec> {
    PAGES.iter().find(|spec| spec.key == key)
}

/// The full address of the page `key`, or the site's if there is none.
pub(crate) fn url_of(key: &str) -> String {
    format!("{SITE_URL}{}", spec(key).map_or("", |spec| spec.path))
}

/// The way from `spec`'s folder to the site's root: `./`, or a `../` for
/// each folder down.
fn root(spec: &Spec) -> String {
    match spec.path.matches('/').count() {
        0 => "./".to_string(),
        depth => "../".repeat(depth),
    }
}

/// The icon of each page in the navigation: a 24-unit path, stroked.
fn icon(key: &str) -> &'static str {
    match key {
        "home" => "M3 11.5 12 4l9 7.5M5.5 9.5V20h13V9.5M10 20v-5.5h4V20",
        "features" => "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
        "demos-and-plans" => "M3 5h18v14H3zM10 9l5 3-5 3z",
        "instructions" => {
            "M4 5.5h6a2 2 0 0 1 2 2V20a2 2 0 0 0-2-2H4zM20 5.5h-6a2 2 0 0 0-2 2V20a2 2 0 0 1 \
             2-2h6z"
        }
        _ => "M12 3 3 7.5l9 4.5 9-4.5zM3 12l9 4.5 9-4.5M3 16.5 12 21l9-4.5",
    }
}

/// The page the navigation marks as current for `spec`: itself, or the
/// page above it.
fn section_of(spec: &Spec) -> &'static str {
    spec.parent.unwrap_or(spec.key)
}

/// The navigation's tiles, the current one marked.
fn nav(spec: &Spec) -> String {
    let root = root(spec);
    let current = section_of(spec);
    let mut html = String::new();
    for page in PAGES.iter().filter(|page| page.in_nav) {
        let is_current = page.key == current;
        let modifier = if page.key == "home" {
            "nav-tile--neutral".to_string()
        } else {
            format!("nav-tile--{}", page.key)
        };
        let _ = writeln!(
            html,
            "      <a class=\"nav-tile {modifier}{current_class}\"{aria} href=\"{root}{path}\">\n\
             \x20       <span class=\"nav-tile__fx\"></span>\n\
             \x20       <span class=\"nav-tile__icon\"><svg class=\"icon\" viewBox=\"0 0 24 24\" \
             width=\"18\" height=\"18\" aria-hidden=\"true\" focusable=\"false\" fill=\"none\" \
             stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"square\"><path \
             d=\"{icon}\"/></svg></span>\n\
             \x20       <span>{name}</span>\n\
             \x20     </a>",
            current_class = if is_current { " is-current" } else { "" },
            aria = if page.key == spec.key {
                " aria-current=\"page\""
            } else {
                ""
            },
            path = page.path,
            icon = icon(page.key),
            name = page.name,
        );
    }
    html.trim_end().to_string()
}

/// The footer's links to `pages`.
fn footer_links<'a>(spec: &Spec, pages: impl Iterator<Item = &'a Spec>) -> String {
    let root = root(spec);
    pages
        .map(|page| {
            format!(
                "          <li><a href=\"{root}{}\">{}</a></li>",
                page.path,
                tab_name(page)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the Architecture pages' tabs and the footer call `page`.
fn tab_name(page: &Spec) -> &'static str {
    match page.key {
        "architecture" if page.diagrams.is_some() => "C4 views and crates",
        _ => page.name,
    }
}

/// The pages from the home page down to `spec`, each with its address.
fn trail(spec: &Spec) -> Vec<(&'static str, String)> {
    let mut trail = vec![("Cargobay", SITE_URL.to_string())];
    if let Some(parent) = spec.parent.and_then(self::spec) {
        trail.push((parent.name, url_of(parent.key)));
    }
    if spec.key != "home" {
        trail.push((spec.name, url_of(spec.key)));
    }
    trail
}

/// The breadcrumbs above a page's heading: the trail, the last one the
/// page itself.
fn breadcrumbs(spec: &Spec) -> String {
    let trail = trail(spec);
    let root = root(spec);
    let mut items = String::new();
    for (index, (name, url)) in trail.iter().enumerate() {
        if index + 1 == trail.len() {
            let _ = write!(items, "<li aria-current=\"page\">{}</li>", escape(name));
        } else {
            let path = url.strip_prefix(SITE_URL).unwrap_or(url);
            let _ = write!(
                items,
                "<li><a href=\"{root}{path}\">{}</a></li>",
                escape(name)
            );
        }
    }
    format!("  <nav class=\"breadcrumbs\" aria-label=\"Breadcrumb\"><ol>{items}</ol></nav>")
}

/// The page `spec` of `site`: its body's `template`, without the comments
/// it starts with, filled with `values` and its own, in `layout`.
///
/// # Errors
///
/// The file at fault, [`LAYOUT`] or the page's body, and what is wrong: a
/// placeholder with no value, or a page that names a diagram file `site`
/// lacks.
pub(crate) fn render(
    layout: &str,
    template: &str,
    spec: &Spec,
    site: &Site,
    values: &BTreeMap<&'static str, String>,
) -> Result<String, (&'static str, String)> {
    let mut values = values.clone();
    values.insert("breadcrumbs", breadcrumbs(spec));
    if spec.diagrams.is_some() {
        architecture_values(spec, site, &mut values).map_err(|detail| (spec.body, detail))?;
    }
    let content = page::fill(page::without_leading_comments(template), &values)
        .map_err(|detail| (spec.body, detail))?;
    let build = site.build;
    let root = root(spec);
    let extra_head = if spec.diagrams.is_some() {
        format!(
            "<link rel=\"stylesheet\" href=\"{root}diagrams.css?v={}\">\n",
            escape(build.short())
        )
    } else {
        String::new()
    };
    let social_title = spec
        .title
        .split_once(": ")
        .filter(|_| spec.key != "home")
        .map_or(spec.title, |(_, rest)| rest);
    let mut head = BTreeMap::new();
    head.insert("content", content);
    head.insert("title", escape(spec.title));
    head.insert("social_title", escape(social_title));
    head.insert("description", escape(spec.description));
    head.insert("url", escape(&url_of(spec.key)));
    head.insert(
        "og_type",
        if spec.key == "home" {
            "website"
        } else {
            "article"
        }
        .to_string(),
    );
    head.insert("image", IMAGE.to_string());
    head.insert("image_alt", "Joseph Abbott III".to_string());
    head.insert("structured_data", structured_data(spec, site));
    head.insert("extra_head", extra_head);
    head.insert("root", root);
    head.insert("page", spec.key.to_string());
    head.insert("nav", nav(spec));
    head.insert(
        "footer_links",
        footer_links(spec, PAGES.iter().filter(|page| page.in_nav)),
    );
    head.insert(
        "footer_diagrams",
        footer_links(spec, PAGES.iter().filter(|page| page.diagrams.is_some())),
    );
    for name in ["commit_short", "commit_url", "repository_url", "year"] {
        if let Some(value) = values.get(name) {
            head.insert(name, value.clone());
        }
    }
    page::fill(layout, &head).map_err(|detail| (LAYOUT, detail))
}

/// The placeholders of an Architecture page: its diagram file's title,
/// lede, contents, and sections, and the tabs between the Architecture
/// pages.
fn architecture_values(
    spec: &Spec,
    site: &Site,
    values: &mut BTreeMap<&'static str, String>,
) -> Result<(), String> {
    let diagrams = site
        .diagrams_of(spec.key)
        .ok_or_else(|| format!("no diagram file for the page `{}`", spec.key))?;
    let document = &diagrams.document;
    let root = root(spec);
    let mut tabs = String::new();
    for page in PAGES.iter().filter(|page| page.diagrams.is_some()) {
        let current = page.key == spec.key;
        let _ = writeln!(
            tabs,
            "      <li><a class=\"chip{}\" href=\"{root}{}\"{}>{}</a></li>",
            if current { " is-active" } else { "" },
            page.path,
            if current {
                " aria-current=\"page\""
            } else {
                ""
            },
            tab_name(page),
        );
    }
    let mut toc = String::new();
    let mut body = String::new();
    for section in &document.sections {
        let _ = writeln!(
            toc,
            "        <li><a href=\"#{}\">{}</a></li>",
            section.id, section.heading_html
        );
        let _ = write!(
            body,
            "      <section class=\"cb-arch__section\" aria-labelledby=\"{id}\">\n\
             <h2 id=\"{id}\">{heading}</h2>\n{content}      </section>\n",
            id = section.id,
            heading = section.heading_html,
            content = section.body,
        );
    }
    values.insert("arch_heading", escape(&document.title));
    values.insert("arch_lede", document.lede.trim_end().to_string());
    values.insert("arch_tabs", tabs.trim_end().to_string());
    values.insert("arch_toc", toc.trim_end().to_string());
    values.insert("arch_body", body.trim_end().to_string());
    values.insert("arch_count", page::plural(document.diagrams, "diagram"));
    values.insert("arch_source", escape(diagrams.file));
    values.insert(
        "arch_source_url",
        escape(&format!(
            "{REPOSITORY}/blob/{}/{}",
            site.build.reference(),
            diagrams.file
        )),
    );
    Ok(())
}

/// A JSON string.
fn text(text: &str) -> Value {
    Value::String(text.to_string())
}

/// A JSON number.
fn int(n: usize) -> Value {
    Value::Number(Number::from(i64::try_from(n).unwrap_or(i64::MAX)))
}

/// A JSON object of `members`, in their order.
fn object(members: Vec<(&str, Value)>) -> Value {
    Value::Object(
        members
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// A reference to the node `id`.
fn reference(id: &str) -> Value {
    object(vec![("@id", text(id))])
}

/// A list of `items`, in their order.
fn item_list(items: Vec<Value>) -> Value {
    let count = items.len();
    object(vec![
        ("@type", text("ItemList")),
        ("numberOfItems", int(count)),
        (
            "itemListElement",
            Value::Array(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(index, item)| {
                        object(vec![
                            ("@type", text("ListItem")),
                            ("position", int(index + 1)),
                            ("item", item),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

/// The page's structured data: one JSON-LD graph of the site, its author,
/// Cargobay's source, and the page, with what the page holds (its
/// sections, its features, or its article). The site is part of
/// jabbott.dev's, whose author is the same person, by their `@id`.
fn structured_data(spec: &Spec, site: &Site) -> String {
    let build = site.build;
    let url = url_of(spec.key);
    let page_id = format!("{url}#webpage");
    let software_id = format!("{SITE_URL}#software");
    let person = || reference(PERSON_ID);
    let crumbs: Vec<Value> = trail(spec)
        .into_iter()
        .enumerate()
        .map(|(index, (name, item))| {
            object(vec![
                ("@type", text("ListItem")),
                ("position", int(index + 1)),
                ("name", text(name)),
                ("item", text(&item)),
            ])
        })
        .collect();
    let kind = match spec.key {
        "home" | "features" => "CollectionPage",
        "demos-and-plans" => "WebPage",
        _ => "TechArticle",
    };
    let mut page_node = vec![
        ("@type", text(kind)),
        ("@id", text(&page_id)),
        ("url", text(&url)),
        ("name", text(spec.title)),
        ("description", text(spec.description)),
        ("inLanguage", text("en-US")),
        ("isPartOf", reference(&format!("{SITE_URL}#website"))),
        ("about", reference(&software_id)),
        ("author", person()),
        ("publisher", person()),
    ];
    if let Some(date) = build.date() {
        page_node.push(("dateModified", text(date)));
    }
    page_node.push((
        "breadcrumb",
        object(vec![
            ("@type", text("BreadcrumbList")),
            ("itemListElement", Value::Array(crumbs)),
        ]),
    ));
    if kind == "TechArticle" {
        page_node.push(("headline", text(spec.title)));
        page_node.push(("proficiencyLevel", text("Beginner")));
    }
    match spec.key {
        "home" => {
            page_node.push(("mainEntity", reference(&software_id)));
            let sections = PAGES
                .iter()
                .filter(|page| page.in_nav && page.key != "home")
                .map(|page| {
                    object(vec![
                        ("@type", text("WebPage")),
                        ("@id", text(&format!("{}#webpage", url_of(page.key)))),
                        ("url", text(&url_of(page.key))),
                        ("name", text(page.name)),
                        ("description", text(page.description)),
                    ])
                })
                .collect();
            page_node.push(("hasPart", item_list(sections)));
        }
        "features" => {
            let ids = page::feature_ids(site.features);
            let features = site
                .features
                .iter()
                .zip(&ids)
                .map(|((feature, status), id)| {
                    object(vec![
                        ("@type", text("Thing")),
                        ("name", text(&feature.name)),
                        (
                            "description",
                            text(&format!(
                                "{} ({})",
                                markdown::plain(&feature.summary),
                                status.name()
                            )),
                        ),
                        ("url", text(&format!("{url}#{id}"))),
                    ])
                })
                .collect();
            page_node.push(("mainEntity", item_list(features)));
        }
        "demos-and-plans" => page_node.push(("mainEntity", reference(&software_id))),
        _ => {
            if let Some(diagrams) = spec.diagrams.and(site.diagrams_of(spec.key)) {
                page_node.push((
                    "articleSection",
                    Value::Array(
                        diagrams
                            .document
                            .sections
                            .iter()
                            .map(|section| text(&section.heading))
                            .collect(),
                    ),
                ));
            }
        }
    }
    let mut software = vec![
        ("@type", text("SoftwareSourceCode")),
        ("@id", text(&software_id)),
        ("name", text("Cargobay")),
        ("description", text(SOFTWARE)),
        ("url", text(SITE_URL)),
        ("codeRepository", text(REPOSITORY)),
        ("programmingLanguage", text("Rust")),
        ("runtimePlatform", text("Linux, macOS, Windows")),
        ("version", text(&build.version)),
        // Apache-2.0, as the workspace's `Cargo.toml` says.
        (
            "license",
            text("https://www.apache.org/licenses/LICENSE-2.0"),
        ),
        ("creativeWorkStatus", text("In development")),
    ];
    if let Some(date) = build.date() {
        software.push(("dateModified", text(date)));
    }
    software.push((
        "keywords",
        Value::Array(
            [
                "IDE",
                "code editor",
                "Rust",
                "vim",
                "terminal UI",
                "text engine",
                "no dependencies",
            ]
            .map(text)
            .to_vec(),
        ),
    ));
    if spec.key == "features" {
        software.push((
            "featureList",
            Value::Array(
                site.features
                    .iter()
                    .map(|(feature, _)| text(&feature.name))
                    .collect(),
            ),
        ));
    }
    software.push(("author", person()));
    let graph = vec![
        object(vec![
            ("@type", text("WebSite")),
            ("@id", text(&format!("{SITE_URL}#website"))),
            ("url", text(SITE_URL)),
            ("name", text("Cargobay")),
            ("description", text(SOFTWARE)),
            ("inLanguage", text("en-US")),
            ("isPartOf", reference(PARENT_SITE_ID)),
            ("author", person()),
            ("publisher", person()),
        ]),
        object(vec![
            ("@type", text("Person")),
            ("@id", text(PERSON_ID)),
            ("name", text("Joseph Abbott III")),
            ("url", text("https://jabbott.dev/")),
            (
                "sameAs",
                Value::Array(
                    [
                        "https://github.com/jabbott-iii",
                        "https://www.linkedin.com/in/josephabbottiii/",
                        "https://x.com/jabbottiii",
                    ]
                    .map(text)
                    .to_vec(),
                ),
            ),
        ]),
        object(software),
        object(page_node),
    ];
    let data = object(vec![
        ("@context", text("https://schema.org")),
        ("@graph", Value::Array(graph)),
    ]);
    script_safe(&json::to_string_pretty(&data))
}

/// `json` as it may stand in a `<script>`: `<`, `>` and `&`, which can
/// stand only in its strings, written as escapes, so that no `</script>`
/// or `<!--` ends or changes the element early.
fn script_safe(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if matches!(c, '<' | '>' | '&') {
            let _ = write!(out, "\\u{:04x}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

/// `sitemap.xml`: every page, each changed when the commit was, if the
/// workflow gave its date.
pub(crate) fn sitemap(site: &Site) -> String {
    let lastmod = site.build.date().map_or(String::new(), |date| {
        format!("<lastmod>{}</lastmod>", escape(date))
    });
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for spec in PAGES {
        let _ = writeln!(
            xml,
            "  <url><loc>{}</loc>{lastmod}</url>",
            escape(&url_of(spec.key))
        );
    }
    xml.push_str("</urlset>\n");
    xml
}

#[cfg(test)]
mod tests {
    use cargobay_codec::Limits;
    use cargobay_codec::json::Dialect;

    use super::super::page::fixture::{COMMIT, live, with_site};
    use super::super::page::{Diagrams, Source, values};
    use super::*;

    /// The layout in the repository.
    const LAYOUT_HTML: &str = include_str!("../../../site/layout.html");

    /// The body of `spec` in the repository.
    fn body(spec: &Spec) -> &'static str {
        match spec.body {
            "site/pages/home.html" => include_str!("../../../site/pages/home.html"),
            "site/pages/features.html" => include_str!("../../../site/pages/features.html"),
            "site/pages/demos-and-plans.html" => {
                include_str!("../../../site/pages/demos-and-plans.html")
            }
            "site/pages/instructions.html" => {
                include_str!("../../../site/pages/instructions.html")
            }
            ARCHITECTURE_BODY => include_str!("../../../site/pages/architecture.html"),
            other => panic!("no body {other} in the tests"),
        }
    }

    /// The page `key` of `site`, from the repository's templates.
    fn page_of(site: &Site, key: &str) -> String {
        let spec = spec(key).expect(key);
        render(LAYOUT_HTML, body(spec), spec, site, &values(site))
            .unwrap_or_else(|(file, detail)| panic!("{file}: {detail}"))
    }

    #[test]
    fn the_pages_are_unique_and_their_heads_fit_search_results() {
        assert_eq!(PAGES[0].key, "home");
        assert_eq!(PAGES[0].path, "");
        for (index, spec) in PAGES.iter().enumerate() {
            for other in &PAGES[index + 1..] {
                assert_ne!(spec.key, other.key);
                assert_ne!(spec.path, other.path);
            }
            assert!(
                spec.key == "home" || spec.path.ends_with('/'),
                "{}",
                spec.path
            );
            assert!(spec.title.chars().count() <= 60, "{}", spec.title);
            assert!(
                spec.description.chars().count() <= 160,
                "{}",
                spec.description
            );
            // A page below another is one level down, under a page the
            // navigation lists.
            if let Some(parent) = spec.parent {
                let parent = super::spec(parent).expect(parent);
                assert!(parent.in_nav && parent.parent.is_none(), "{}", spec.key);
                assert!(spec.path.starts_with(parent.path), "{}", spec.path);
            }
            assert_eq!(
                spec.diagrams.is_some(),
                spec.body == ARCHITECTURE_BODY,
                "{}",
                spec.key
            );
            // Every body is in the repository.
            let _ = body(spec);
        }
    }

    #[test]
    fn every_page_fills_the_layout_with_its_head_navigation_and_body() {
        with_site(live(), |site| {
            for spec in PAGES {
                let html = page_of(site, spec.key);
                assert!(!html.contains("{{"), "{}: a placeholder is left", spec.key);
                assert!(html.starts_with("<!doctype html>"), "{}", spec.key);
                let root = root(spec);
                for expected in [
                    format!("<title>{}</title>", escape(spec.title)),
                    format!(
                        "<meta name=\"description\" content=\"{}\">",
                        escape(spec.description)
                    ),
                    format!("<link rel=\"canonical\" href=\"{}\">", url_of(spec.key)),
                    format!("<body class=\"page--{}\">", spec.key),
                    format!("<link rel=\"stylesheet\" href=\"{root}cargobay.css?v=0123456\">"),
                    format!("<script src=\"{root}cargobay.js?v=0123456\" defer></script>"),
                    format!("href=\"{root}favicon.svg?v=0123456\""),
                    format!("<li><a href=\"{root}features/\">Features</a></li>"),
                    format!("<li><a href=\"{root}architecture/\">C4 views and crates</a></li>"),
                    format!("<li><a href=\"{root}architecture/classes/\">The main types</a></li>"),
                ] {
                    assert!(
                        html.contains(&expected),
                        "{}: missing {expected:?}",
                        spec.key
                    );
                }
                let og_type = if spec.key == "home" {
                    "website"
                } else {
                    "article"
                };
                assert!(html.contains(&format!(
                    "<meta property=\"og:type\" content=\"{og_type}\">"
                )));
                // Only an Architecture page loads the diagrams' stylesheet.
                assert_eq!(
                    html.contains("diagrams.css"),
                    spec.diagrams.is_some(),
                    "{}",
                    spec.key
                );
                // The navigation marks the section, and names the page only
                // when it is the page itself.
                let section = section_of(spec);
                assert!(
                    html.contains(&format!("nav-tile--{section} is-current\""))
                        || section == "home",
                    "{}",
                    spec.key
                );
                assert_eq!(
                    html.matches(" aria-current=\"page\" href=").count(),
                    usize::from(spec.in_nav),
                    "{}",
                    spec.key
                );
                assert_eq!(html.matches("is-current").count(), 1, "{}", spec.key);
            }
        });
    }

    #[test]
    fn the_breadcrumbs_lead_from_the_home_page_down() {
        let components = spec("components").expect("components");
        assert_eq!(
            breadcrumbs(components),
            "  <nav class=\"breadcrumbs\" aria-label=\"Breadcrumb\"><ol><li><a \
             href=\"../../\">Cargobay</a></li><li><a \
             href=\"../../architecture/\">Architecture</a></li><li \
             aria-current=\"page\">Components</li></ol></nav>"
        );
        assert_eq!(
            breadcrumbs(spec("features").expect("features")),
            "  <nav class=\"breadcrumbs\" aria-label=\"Breadcrumb\"><ol><li><a \
             href=\"../\">Cargobay</a></li><li aria-current=\"page\">Features</li></ol></nav>"
        );
        assert_eq!(root(spec("home").expect("home")), "./");
        assert_eq!(root(components), "../../");
    }

    #[test]
    fn the_home_page_counts_what_each_section_holds() {
        with_site(live(), |site| {
            let html = page_of(site, "home");
            for expected in [
                "<li>Version <strong>0.1.0</strong></li>",
                "<li><strong>1</strong> of 3 roadmap tasks done</li>",
                "<li>Third-party crates: <strong>None</strong></li>",
                "<li>Live build of <a class=\"cb-mono\" \
                 href=\"https://github.com/jabbott-iii/Cargobay/commit/\
                 0123456789abcdef0123456789abcdef01234567\">0123456</a></li>",
                "<span>2 features · 1 shipped</span>",
                "<span>The gate and 2 libraries · 1/3 tasks</span>",
                "<span>11 sections</span>",
                "<span>5 diagrams · 5 pages</span>",
                "<span>&copy; 2026 Joseph Abbott III",
            ] {
                assert!(html.contains(expected), "missing {expected:?}");
            }
            assert!(!html.contains("class=\"breadcrumbs\""));
        });
    }

    #[test]
    fn the_demos_page_shows_the_runs_the_build_and_the_roadmap_escaped() {
        with_site(live(), |site| {
            let html = page_of(site, "demos-and-plans");
            // The runs become tab panels only when the script shows the tabs.
            assert!(!html.contains("role=\"tabpanel\""));
            for expected in [
                "Live build <span class=\"kicker__sep\">//</span> <a class=\"cb-mono\" \
                 href=\"https://github.com/jabbott-iii/Cargobay/commit/\
                 0123456789abcdef0123456789abcdef01234567\">0123456</a>",
                "<p class=\"side-panel__text cb-subject\">Latest change: <span \
                 class=\"cb-mono\">site: the demo page &lt;M0.14&gt; &amp; its \
                 &quot;gate&quot;</span></p>",
                "<dd><a href=\"#roadmap\">1 of 3 tasks</a></dd>",
                "<dd>None</dd>",
                "<dd>2026-11-08</dd>",
                "<dd>1.99.0</dd>",
                "<dd>26 in the workspace</dd>",
                "<dd>11 of 11 passed</dd>",
                "<dd>1,234 passed</dd>",
                "<div><dt>Skipped</dt><dd>1</dd></div>",
                "<dd>3 min 12 s</dd>",
                "Run on Linux x86_64 by the job that published this site, with Rust 1.99.0.",
                "Its output, as the job that published this site ran it on Linux x86_64.",
                // The gate's summary, after the elided step output.
                "…each step's output…</span>\n== summary\ndeps          ok            0.4 s\n",
                "not yet implemented: tools</pre>",
                // The outputs, escaped, their lines kept, a control written out.
                "--example formats\n== JSONC → JSON ==\njson │ {&quot;a&quot;:&quot;&lt;b&gt;\
                 &quot;}\n\tcafé 🌊</pre>",
                "--example editing\ntext  &quot;a\\r\\nb&quot;\n👩\u{200d}💻 \\u{1b}[31mred</pre>",
                "<li class=\"cb-stage\" id=\"m0\" data-state=\"active\">",
                "<span class=\"cb-task__needs\">needs macOS, Windows</span>",
                "<span class=\"section-head__count\">1 of 3 tasks done</span>",
                "<p class=\"cb-backlog__trigger\"><span class=\"cb-backlog__label\">Trigger</span> \
                 Someone asks for one &amp; says why</p>",
                "href=\"https://github.com/jabbott-iii/Cargobay/blob/\
                 0123456789abcdef0123456789abcdef01234567/docs/roadmap.md\"",
            ] {
                assert!(html.contains(expected), "missing {expected:?}");
            }
            // The demos come before the roadmap.
            let at = |id: &str| html.find(&format!("id=\"{id}\"")).expect(id);
            assert!(at("build-title") < at("plans-title"));
            assert!(at("plans-title") < at("backlog-title"));
        });
    }

    #[test]
    fn the_features_page_lists_each_feature_by_area_with_its_filters() {
        with_site(live(), |site| {
            let html = page_of(site, "features");
            for expected in [
                "<li><a href=\"../\">Cargobay</a></li><li aria-current=\"page\">Features</li>",
                "1 shipped, 0 in progress, and 1 planned. Each feature&#39;s status comes from \
                 the roadmap&#39;s ticked tasks at commit 0123456,",
                "data-status-filter=\"shipped\" aria-pressed=\"false\">Shipped <span \
                 class=\"chip__count\">1</span>",
                "<li><a href=\"#area-text\">Text</a> <span class=\"cb-count\">2</span></li>",
                "<span class=\"cb-status cb-status--planned\">Planned</span>",
                "<li><a class=\"tag\" href=\"../demos-and-plans/#task-m4-4\">M4.4</a></li>",
            ] {
                assert!(html.contains(expected), "missing {expected:?}");
            }
        });
        // A local build reads its ticks from the working tree.
        with_site(Source::Local { commit: None }, |site| {
            let html = page_of(site, "features");
            assert!(html.contains("ticked tasks at this build,"));
            assert!(!html.contains("ticks at unknown"));
        });
    }

    #[test]
    fn an_architecture_page_draws_its_file_with_tabs_to_the_others() {
        with_site(live(), |site| {
            let html = page_of(site, "components");
            for expected in [
                "<link rel=\"stylesheet\" href=\"../../diagrams.css?v=0123456\">",
                "<h1 class=\"section-title section-title--xl\">Views of components</h1>",
                "What the code has &amp; plans.",
                "<li><a class=\"chip is-active\" href=\"../../architecture/components/\" \
                 aria-current=\"page\">Components</a></li>",
                "<li><a class=\"chip\" href=\"../../architecture/\">C4 views and crates</a></li>",
                "<li><a href=\"#first-view\">First view</a></li>",
                "<section class=\"cb-arch__section\" aria-labelledby=\"first-view\">\n<h2 \
                 id=\"first-view\">First view</h2>",
                "<svg id=\"",
                "1 diagram, drawn by the site&#39;s build from the Mermaid in <a \
                 href=\"https://github.com/jabbott-iii/Cargobay/blob/\
                 0123456789abcdef0123456789abcdef01234567/diagrams/component-diagrams.md\"><code>\
                 diagrams/component-diagrams.md</code></a>",
            ] {
                assert!(html.contains(expected), "missing {expected:?}");
            }
            assert_eq!(html.matches("cb-arch__section\"").count(), 2);
        });
    }

    #[test]
    fn an_architecture_page_without_its_diagram_file_fails() {
        with_site(live(), |site| {
            let none = Site {
                diagrams: &[] as &[Diagrams],
                ..*site
            };
            let spec = spec("classes").expect("classes");
            assert_eq!(
                render(LAYOUT_HTML, body(spec), spec, &none, &values(&none)),
                Err((
                    ARCHITECTURE_BODY,
                    "no diagram file for the page `classes`".to_string()
                ))
            );
        });
    }

    #[test]
    fn a_placeholder_with_no_value_is_blamed_on_its_file() {
        with_site(live(), |site| {
            let spec = spec("instructions").expect("instructions");
            let values = values(site);
            assert_eq!(
                render("{{content}}{{nope}}", "body", spec, site, &values),
                Err((LAYOUT, "the template's `{{nope}}` has no value".to_string()))
            );
            assert_eq!(
                render(LAYOUT_HTML, "<p>{{nope}}</p>", spec, site, &values),
                Err((
                    "site/pages/instructions.html",
                    "the template's `{{nope}}` has no value".to_string()
                ))
            );
            // The body's leading comments are left out.
            assert_eq!(
                render("[{{content}}]", "<!-- a -->\n<p>b</p>", spec, site, &values),
                Ok("[<p>b</p>]".to_string())
            );
        });
    }

    /// The node of type `kind` in `graph`.
    fn node<'a>(graph: &'a [Value], kind: &str) -> &'a Value {
        graph
            .iter()
            .find(|node| node.get("@type").and_then(Value::as_str) == Some(kind))
            .unwrap_or_else(|| panic!("no {kind} node"))
    }

    /// The string `key` of the object `value`.
    fn string<'a>(value: &'a Value, key: &str) -> &'a str {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("no string `{key}`"))
    }

    /// The structured data of the page `html`, and the text it stands in.
    fn data_of(html: &str) -> (Value, &str) {
        let (_, rest) = html
            .split_once("<script type=\"application/ld+json\">")
            .expect("the structured data");
        let (data, _) = rest.split_once("</script>").expect("its end");
        let value = json::parse(data, Dialect::Json, Limits::DEFAULT).expect("JSON");
        (value, data)
    }

    /// The nodes of `data`'s `@graph`.
    fn nodes_of(data: &Value) -> &[Value] {
        data.get("@graph")
            .and_then(Value::as_array)
            .expect("a graph")
    }

    #[test]
    fn the_structured_data_is_json_ld_of_the_page_and_cargobay_s_source() {
        with_site(live(), |site| {
            let html = page_of(site, "home");
            let (data, text) = data_of(&html);
            assert!(!text.contains(['<', '>', '&']), "{text}");
            assert_eq!(string(&data, "@context"), "https://schema.org");
            let graph = nodes_of(&data);
            let referred = |value: &Value| string(value, "@id").to_string();

            let home = node(graph, "CollectionPage");
            assert_eq!(string(home, "url"), "https://jabbott.dev/Cargobay/");
            assert_eq!(string(home, "@id"), "https://jabbott.dev/Cargobay/#webpage");
            assert_eq!(string(home, "name"), PAGES[0].title);
            assert_eq!(string(home, "description"), PAGES[0].description);
            assert_eq!(string(home, "dateModified"), "2026-11-08");
            assert_eq!(
                home.get("isPartOf").map(referred).as_deref(),
                Some("https://jabbott.dev/Cargobay/#website")
            );
            assert_eq!(
                home.get("author").map(referred).as_deref(),
                Some("https://jabbott.dev/#person")
            );
            assert_eq!(
                home.get("mainEntity").map(referred).as_deref(),
                Some("https://jabbott.dev/Cargobay/#software")
            );
            let sections = home
                .get("hasPart")
                .and_then(|list| list.get("itemListElement"))
                .and_then(Value::as_array)
                .expect("the sections");
            let names: Vec<&str> = sections
                .iter()
                .map(|item| string(item.get("item").expect("an item"), "name"))
                .collect();
            assert_eq!(
                names,
                [
                    "Features",
                    "Demos and Plans",
                    "Instructions",
                    "Architecture"
                ]
            );

            let software = node(graph, "SoftwareSourceCode");
            assert_eq!(
                string(software, "@id"),
                "https://jabbott.dev/Cargobay/#software"
            );
            assert_eq!(string(software, "name"), "Cargobay");
            assert_eq!(
                string(software, "codeRepository"),
                "https://github.com/jabbott-iii/Cargobay"
            );
            assert_eq!(string(software, "programmingLanguage"), "Rust");
            assert_eq!(
                string(software, "license"),
                "https://www.apache.org/licenses/LICENSE-2.0"
            );
            assert_eq!(string(software, "version"), "0.1.0");
            assert_eq!(string(software, "creativeWorkStatus"), "In development");
            assert_eq!(string(software, "dateModified"), "2026-11-08");
            assert!(software.get("featureList").is_none());

            let website = node(graph, "WebSite");
            assert_eq!(
                string(website, "@id"),
                "https://jabbott.dev/Cargobay/#website"
            );
            assert_eq!(
                website.get("isPartOf").map(referred).as_deref(),
                Some("https://jabbott.dev/#website")
            );
            assert_eq!(
                string(node(graph, "Person"), "@id"),
                "https://jabbott.dev/#person"
            );

            // A page below another has its whole trail, and an
            // Architecture page its sections.
            let html = page_of(site, "sequences");
            let (data, _) = data_of(&html);
            let article = node(nodes_of(&data), "TechArticle");
            let crumbs = article
                .get("breadcrumb")
                .and_then(|list| list.get("itemListElement"))
                .and_then(Value::as_array)
                .expect("the breadcrumbs");
            let names: Vec<&str> = crumbs.iter().map(|crumb| string(crumb, "name")).collect();
            assert_eq!(names, ["Cargobay", "Architecture", "Sequences"]);
            assert_eq!(
                string(&crumbs[2], "item"),
                "https://jabbott.dev/Cargobay/architecture/sequences/"
            );
            assert_eq!(crumbs[2].get("position").and_then(Value::as_i64), Some(3));
            let sections: Vec<&str> = article
                .get("articleSection")
                .and_then(Value::as_array)
                .expect("the sections")
                .iter()
                .filter_map(Value::as_str)
                .collect();
            assert_eq!(sections, ["First view", "Second view"]);

            // The Features page lists them, each with its status.
            let html = page_of(site, "features");
            let (data, _) = data_of(&html);
            let graph = nodes_of(&data);
            let features = node(graph, "CollectionPage")
                .get("mainEntity")
                .and_then(|list| list.get("itemListElement"))
                .and_then(Value::as_array)
                .expect("the features");
            let first = features[0].get("item").expect("an item");
            assert_eq!(string(first, "name"), "The rope");
            assert_eq!(
                string(first, "description"),
                "Reads \"things\" <fast>. (Shipped)"
            );
            assert_eq!(
                string(first, "url"),
                "https://jabbott.dev/Cargobay/features/#the-rope"
            );
            let list: Vec<&str> = node(graph, "SoftwareSourceCode")
                .get("featureList")
                .and_then(Value::as_array)
                .expect("the feature list")
                .iter()
                .filter_map(Value::as_str)
                .collect();
            assert_eq!(list, ["The rope", "Regex"]);
            assert!(page_of(site, "demos-and-plans").contains("\"@type\": \"WebPage\""));
        });
        // A local build gives no date.
        with_site(Source::Local { commit: None }, |site| {
            let html = page_of(site, "home");
            let (data, _) = data_of(&html);
            let graph = nodes_of(&data);
            assert!(node(graph, "CollectionPage").get("dateModified").is_none());
            assert!(
                node(graph, "SoftwareSourceCode")
                    .get("dateModified")
                    .is_none()
            );
        });
    }

    #[test]
    fn text_in_a_script_cannot_end_it() {
        let text = "</script><!-- & -->";
        let json = json::to_string_compact(&Value::String(text.to_string()));
        let safe = script_safe(&json);
        assert!(!safe.contains(['<', '>', '&']), "{safe}");
        assert_eq!(
            json::parse(&safe, Dialect::Json, Limits::DEFAULT),
            Ok(Value::String(text.to_string()))
        );
    }

    #[test]
    fn the_sitemap_lists_every_page_with_the_commit_s_date_when_given() {
        with_site(live(), |site| {
            let xml = sitemap(site);
            assert!(xml.starts_with(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset \
                 xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n  \
                 <url><loc>https://jabbott.dev/Cargobay/</loc><lastmod>2026-11-08</lastmod></url>\n"
            ));
            assert!(xml.contains(
                "  <url><loc>https://jabbott.dev/Cargobay/architecture/data-flow-and-state/</loc>\
                 <lastmod>2026-11-08</lastmod></url>\n</urlset>\n"
            ));
            assert_eq!(xml.matches("<url>").count(), PAGES.len());
        });
        with_site(
            Source::Local {
                commit: Some(COMMIT.to_string()),
            },
            |site| {
                let xml = sitemap(site);
                assert!(!xml.contains("lastmod"), "{xml}");
                assert_eq!(xml.matches("<url>").count(), PAGES.len());
            },
        );
    }
}
