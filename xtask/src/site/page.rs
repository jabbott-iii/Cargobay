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

//! What the site shows, and the values its templates take: the build, the
//! gate's run, the examples' output, the roadmap, the features, the
//! diagrams and the guide, each placeholder's value made here from them.
//! Everything taken from them is escaped here. Also the site's `llms.txt`,
//! from `site/llms.txt`: the same, as plain text for language models, with
//! control characters escaped as `xtask` escapes its messages. Which page
//! shows what, and each page's head, are [`super::pages`]'.
//!
//! Ported from nadir xtask `site/page.rs` (Nadir's ADR-0029 and ADR-0088),
//! without its scenes, recordings, download and the guide's examples.
//! Adapted for Cargobay (ADR-0030, ADR-0080): the gate's run and the two
//! examples' output in their place; the commit's facts, given by the
//! workflow or read from `.git`, or unknown; Cargobay's feature areas; and
//! the names and classes of Cargobay's templates (`cb-…`).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use crate::features::{Feature, Status};
use crate::walk;

use super::markdown::{self, Document};

/// The site's address, which every page's lies under.
pub(crate) const SITE_URL: &str = "https://jabbott.dev/Cargobay/";

/// The repository's web address, with no `/` at the end.
pub(crate) const REPOSITORY: &str = "https://github.com/jabbott-iii/Cargobay";

/// Where the facts of the commit the site was built from came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// The workflow gave them, in the `CARGOBAY_SITE_*` variables.
    Live {
        /// The full commit ID, 40 lowercase hex digits.
        commit: String,
        /// The committer date, `YYYY-MM-DD`.
        date: String,
        /// The first line of its message, trimmed.
        subject: String,
    },
    /// A local build: HEAD's commit, if `.git` gave it.
    Local {
        /// The full commit ID, or `None` when it could not be read.
        commit: Option<String>,
    },
}

/// The commit the site was built from, and the workspace at it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Build {
    /// The commit's facts.
    pub(crate) source: Source,
    /// The pinned toolchain, such as `1.99.0`.
    pub(crate) toolchain: String,
    /// The workspace's version, such as `0.1.0`.
    pub(crate) version: String,
    /// The workspace's packages.
    pub(crate) crates: usize,
    /// The packages from outside the workspace.
    pub(crate) third_party: usize,
    /// The OS and architecture the gate and the examples ran on, such as
    /// `Linux x86_64`.
    pub(crate) platform: String,
    /// The year of the commit, or of the build when the commit's date was
    /// not given.
    pub(crate) year: String,
}

impl Build {
    /// The full commit ID, if known.
    pub(crate) fn commit(&self) -> Option<&str> {
        match &self.source {
            Source::Live { commit, .. } => Some(commit),
            Source::Local { commit } => commit.as_deref(),
        }
    }

    /// The commit's first 7 characters, or `unknown`.
    pub(crate) fn short(&self) -> &str {
        self.commit()
            .map_or("unknown", |commit| commit.get(..7).unwrap_or(commit))
    }

    /// What the repository's links name the commit by: its ID, or `HEAD`,
    /// the default branch, when it is unknown.
    pub(crate) fn reference(&self) -> &str {
        self.commit().unwrap_or("HEAD")
    }

    /// The commit's page on GitHub, or the repository's when it is unknown.
    pub(crate) fn commit_url(&self) -> String {
        match self.commit() {
            Some(commit) => format!("{REPOSITORY}/commit/{commit}"),
            None => REPOSITORY.to_string(),
        }
    }

    /// The commit's date, which only the workflow gives.
    pub(crate) fn date(&self) -> Option<&str> {
        match &self.source {
            Source::Live { date, .. } => Some(date),
            Source::Local { .. } => None,
        }
    }

    /// Whether the workflow gave the commit's facts.
    fn is_live(&self) -> bool {
        matches!(self.source, Source::Live { .. })
    }

    /// Where the ticks were read, for the sentence about the features: the
    /// commit, or in a local build its working tree, which may hold
    /// changes HEAD does not.
    fn at(&self) -> String {
        if self.is_live() {
            format!("commit {}", self.short())
        } else {
            "this build".to_string()
        }
    }
}

/// How the gate went, as the site shows it: never a line that cargo or a
/// test printed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct GateRun {
    /// The lines of `ci`'s summary, from `== summary` on, without the last
    /// line break: this tool's own lines.
    pub(crate) summary: String,
    /// The steps that passed, and all of them.
    pub(crate) steps: (usize, usize),
    /// The tests that passed, less those that printed `SKIPPED:`.
    pub(crate) passed: usize,
    /// The tests that failed.
    pub(crate) failed: usize,
    /// The tests marked `#[ignore]`.
    pub(crate) ignored: usize,
    /// The tests that printed `SKIPPED:`.
    pub(crate) skipped: usize,
    /// How long the gate took.
    pub(crate) elapsed: Duration,
}

/// A milestone of the roadmap, and its tasks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Milestone {
    /// Its ID, such as `M1`.
    pub(crate) id: String,
    /// Its title, such as `Text engine and formats (headless)`, in
    /// Markdown.
    pub(crate) title: String,
    /// Its `**Goal:**` paragraph, in Markdown, or empty.
    pub(crate) goal: String,
    /// How many of its tasks are ticked.
    pub(crate) done: usize,
    /// How many tasks it has.
    pub(crate) total: usize,
    /// Its tasks, in the roadmap's order.
    pub(crate) tasks: Vec<RoadmapTask>,
}

impl Milestone {
    /// `done`, `active` (some tasks ticked), or `todo`: a milestone with no
    /// tasks counts as done.
    fn state(&self) -> &'static str {
        if self.done == self.total {
            "done"
        } else if self.done > 0 {
            "active"
        } else {
            "todo"
        }
    }
}

/// A task of the roadmap, as the site lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RoadmapTask {
    /// Its ID, such as `M3.4`.
    pub(crate) id: String,
    /// Its title, in Markdown.
    pub(crate) title: String,
    /// Whether its box is ticked.
    pub(crate) done: bool,
    /// What its `⏳ needs` lines wait for, such as `macOS`, each once: an
    /// open task whose code is written but must still be checked there.
    pub(crate) needs: Vec<String>,
}

/// An item of the roadmap's backlog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BacklogItem {
    /// What would be built, in Markdown.
    pub(crate) item: String,
    /// What would put it on the roadmap, in Markdown.
    pub(crate) trigger: String,
}

/// A file of `diagrams/`, as an Architecture page shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Diagrams {
    /// The page it is on, a key of [`super::pages::PAGES`].
    pub(crate) page: &'static str,
    /// Its path in the repository, such as `diagrams/c4-architecture.md`.
    pub(crate) file: &'static str,
    /// Its prose and its diagrams, drawn.
    pub(crate) document: Document,
}

/// The guide, as the home page counts it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Guide {
    /// Its `<h2>` sections.
    pub(crate) sections: usize,
}

/// Everything the site shows.
pub(crate) struct Site<'a> {
    pub(crate) build: &'a Build,
    pub(crate) gate: &'a GateRun,
    /// What `cargobay-codec`'s example `formats` printed.
    pub(crate) formats: &'a str,
    /// What `cargobay-text`'s example `editing` printed.
    pub(crate) editing: &'a str,
    pub(crate) milestones: &'a [Milestone],
    /// The roadmap's tasks that are ticked, and all of them, as `features`
    /// counts them: a task outside every milestone too.
    pub(crate) tasks: (usize, usize),
    pub(crate) backlog: &'a [BacklogItem],
    /// The features, each with how far it has come, in the file's order.
    pub(crate) features: &'a [(Feature, Status)],
    /// The diagram files, one an Architecture page.
    pub(crate) diagrams: &'a [Diagrams],
    pub(crate) guide: Guide,
}

impl Site<'_> {
    /// The diagrams of the page `page`, if it shows a diagram file.
    pub(crate) fn diagrams_of(&self, page: &str) -> Option<&Diagrams> {
        self.diagrams.iter().find(|diagrams| diagrams.page == page)
    }

    /// How many diagrams the Architecture pages draw.
    pub(crate) fn diagram_count(&self) -> usize {
        self.diagrams
            .iter()
            .map(|diagrams| diagrams.document.diagrams)
            .sum()
    }
}

/// `template` with each `{{name}}` replaced by its value. A value is put in
/// as it is, and not searched for placeholders itself.
///
/// # Errors
///
/// Names a placeholder that has no value, or a `{{` left open.
pub(crate) fn fill(template: &str, values: &BTreeMap<&str, String>) -> Result<String, String> {
    let mut out = String::with_capacity(template.len() * 2);
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after
            .find("}}")
            .ok_or_else(|| "the template has a `{{` with no `}}`".to_string())?;
        let name = &after[..end];
        let value = values.get(name).ok_or_else(|| {
            format!(
                "the template's `{{{{{}}}}}` has no value",
                walk::escape_controls(name, |_| false)
            )
        })?;
        out.push_str(value);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// A page body's template without the comments it starts with, its
/// license and what it is, which are for the repository's readers and
/// would otherwise land in the middle of the page.
pub(crate) fn without_leading_comments(template: &str) -> &str {
    let mut rest = template.trim_start();
    while let Some(after) = rest.strip_prefix("<!--") {
        match after.find("-->") {
            Some(end) => rest = after[end + 3..].trim_start(),
            None => return rest,
        }
    }
    rest
}

/// The features by status, and the roadmap's tasks.
pub(crate) struct Counts {
    pub(crate) shipped: usize,
    pub(crate) in_progress: usize,
    pub(crate) planned: usize,
    pub(crate) done: usize,
    pub(crate) total: usize,
}

impl Counts {
    pub(crate) fn of(site: &Site) -> Self {
        let count = |status| {
            site.features
                .iter()
                .filter(|(_, other)| *other == status)
                .count()
        };
        Self {
            shipped: count(Status::Shipped),
            in_progress: count(Status::InProgress),
            planned: count(Status::Planned),
            done: site.tasks.0,
            total: site.tasks.1,
        }
    }

    /// The sentences about the features' statuses, whose ticks were read
    /// `at`.
    fn features_lede(&self, at: &str) -> String {
        format!(
            "{} shipped, {} in progress, and {} planned. Each feature's status comes from the \
             roadmap's ticked tasks at {at}, so the list changes as tasks are done.",
            self.shipped, self.in_progress, self.planned
        )
    }
}

/// The packages from outside the workspace, as the site says it.
fn third_party(build: &Build) -> String {
    match build.third_party {
        0 => "None".to_string(),
        n => thousands(n),
    }
}

/// What the site calls the build.
fn build_kind(build: &Build) -> &'static str {
    if build.is_live() {
        "Live build"
    } else {
        "Local build"
    }
}

/// Who ran the gate and the examples, as the template's sentences name it:
/// "Run on {{platform}} by {{runner}}, …" and "Its output, as {{runner}}
/// ran it on {{platform}}."
fn runner(build: &Build) -> &'static str {
    if build.is_live() {
        "the job that published this site"
    } else {
        "a local build of the working tree"
    }
}

/// Whether `subject`, a commit's, says nothing: `git commit
/// --allow-empty-message` makes one.
fn is_blank(subject: &str) -> bool {
    subject.trim().is_empty()
}

/// The commit's date, or that it was not given.
fn commit_date(build: &Build) -> &str {
    build.date().unwrap_or("Not given")
}

/// The gate's steps, as `11 of 11`.
fn gate_steps(gate: &GateRun) -> String {
    format!("{} of {}", gate.steps.0, gate.steps.1)
}

/// The value of every placeholder the pages' bodies share, as HTML.
pub(crate) fn values(site: &Site) -> BTreeMap<&'static str, String> {
    let build = site.build;
    let gate = site.gate;
    let counts = Counts::of(site);
    let mut values = BTreeMap::new();
    let mut set = |name, value: String| {
        values.insert(name, value);
    };
    set("year", escape(&build.year));
    set("commit", escape(build.reference()));
    set("commit_short", escape(build.short()));
    set("commit_url", escape(&build.commit_url()));
    set("repository_url", escape(REPOSITORY));
    set("version", escape(&build.version));
    set("build_kind", escape(build_kind(build)));
    set("runner", escape(runner(build)));
    set("platform", escape(&build.platform));
    set("commit_date", escape(commit_date(build)));
    set("latest_change", latest_change(build));
    set("toolchain", escape(&build.toolchain));
    set("crates", thousands(build.crates));
    set("third_party", escape(&third_party(build)));
    set("tasks_done", thousands(counts.done));
    set("tasks_total", thousands(counts.total));
    set("gate_summary", escape(&lines(&gate.summary)));
    set("gate_steps", escape(&gate_steps(gate)));
    set("gate_tests", thousands(gate.passed));
    set("gate_skipped", thousands(gate.skipped));
    set("gate_time", escape(&duration(gate.elapsed)));
    set("formats_output", escape(&lines(site.formats)));
    set("editing_output", escape(&lines(site.editing)));
    set("features_count", thousands(site.features.len()));
    set("features_shipped", thousands(counts.shipped));
    set(
        "feature_filters",
        feature_filters(
            site.features.len(),
            counts.shipped,
            counts.in_progress,
            counts.planned,
        ),
    );
    set("features_lede", escape(&counts.features_lede(&build.at())));
    set("feature_areas", feature_areas(site.features));
    set("feature_groups", feature_groups(site.features));
    set("roadmap", roadmap(site.milestones));
    set("backlog", backlog(site.backlog));
    set("guide_sections", thousands(site.guide.sections));
    set("diagram_count", thousands(site.diagram_count()));
    set("diagram_pages", thousands(site.diagrams.len()));
    values
}

/// The paragraph under the build's facts: the commit's subject, or that it
/// has none; or, in a local build, that what the site shows is the working
/// tree's, which may hold changes HEAD does not, and that it was given no
/// date or subject.
fn latest_change(build: &Build) -> String {
    let text = match &build.source {
        Source::Live { subject, .. } if is_blank(subject) => {
            "Latest change: a commit with no subject".to_string()
        }
        Source::Live { subject, .. } => format!(
            "Latest change: <span class=\"cb-mono\">{}</span>",
            escape(subject)
        ),
        Source::Local { commit: Some(_) } => "A local build of the working tree at HEAD; it may \
                                              hold changes HEAD does not. It was given no commit \
                                              date or subject."
            .to_string(),
        Source::Local { commit: None } => "A local build of the working tree; its HEAD could \
                                           not be read from <code>.git</code>. It was given no \
                                           commit date or subject."
            .to_string(),
    };
    format!("        <p class=\"side-panel__text cb-subject\">{text}</p>")
}

/// The status filters, with how many features each shows.
fn feature_filters(all: usize, shipped: usize, in_progress: usize, planned: usize) -> String {
    let filters = [
        ("all", "All", all),
        ("shipped", "Shipped", shipped),
        ("in-progress", "In progress", in_progress),
        ("planned", "Planned", planned),
    ];
    let mut html = String::new();
    for (key, label, count) in filters {
        let active = key == "all";
        let _ = writeln!(
            html,
            "          <button class=\"chip{}\" type=\"button\" data-status-filter=\"{key}\" \
             aria-pressed=\"{active}\">{label} <span class=\"chip__count\">{count}</span></button>",
            if active { " is-active" } else { "" },
        );
    }
    trim_line_end(html)
}

/// The areas of `docs/features.jsonc`, in the order the Features page
/// shows them, each with a sentence on what it covers. An area the file
/// names that this list lacks comes after these, with no sentence.
const AREAS: &[(&str, &str)] = &[
    (
        "Core",
        "The foundations the other crates stand on: errors, the command line, logging, time, \
         random numbers and hashes, geometry, color, input types, and paths.",
    ),
    (
        "Text",
        "The engine every buffer is held in: the rope and its positions, grapheme boundaries, \
         selections and change sets, the undo tree, encodings, and saving that never leaves a \
         half-written file.",
    ),
    (
        "Formats",
        "The file formats Cargobay reads and writes with parsers of its own, each with limits \
         and a fuzz target: JSON and JSONC, TOML, and images and archives.",
    ),
    (
        "Platform",
        "Cargobay's own bindings to each operating system: windows and their events, \
         presenting frames, the clipboard, folders, and files.",
    ),
    (
        "Rendering",
        "Drawing on the CPU with a rasterizer and a font renderer of Cargobay's own, in the \
         same bytes on every OS.",
    ),
    (
        "UI",
        "The toolkit the IDE is built from, in jabbott.dev's look: the widget tree, layout and \
         focus, the theme, the controls and collections, and overlays such as the command \
         palette.",
    ),
    (
        "Editor",
        "Editing in Cargobay itself: the shell, the editor view, commands and keymaps, \
         folders and settings, buffers and sessions, search, and viewers.",
    ),
    (
        "Terminal",
        "A terminal inside the IDE, and the IDE inside a terminal, with vim-style modal \
         editing.",
    ),
    (
        "Languages",
        "Language support through language servers and debug adapters: Rust and Markdown \
         first, then more languages through language packs.",
    ),
    (
        "Toolchains",
        "The outside programs Cargobay finds, installs, updates, and drives through their \
         official channels, such as rust-analyzer, git, and the Android SDK.",
    ),
    (
        "Git",
        "Everyday version control without leaving the editor, through the git that Cargobay \
         manages.",
    ),
    (
        "AI",
        "Language agents that speak the Cargobay Agent Protocol (CAP), with the user's \
         consent for what they see, and predictive text that runs offline.",
    ),
    (
        "Mobile",
        "Building, signing, verifying, and running Android and iOS apps.",
    ),
    (
        "Plugins",
        "Plugins written in Lunaferra, the owner's own language derived from Lua, which reach \
         only what the plugin API gives them.",
    ),
    (
        "Quality",
        "How Cargobay stays correct and fast: no third-party crates, checks on every change, \
         fuzzing, golden frames, performance budgets, diagrams, and this site.",
    ),
    (
        "Release",
        "Getting Cargobay to its users: signed packages for every desktop, and release \
         readiness.",
    ),
];

/// The areas the features belong to, in [`AREAS`]' order, then those it
/// lacks in the order the file first names them.
fn areas(features: &[(Feature, Status)]) -> Vec<&str> {
    let mut areas: Vec<&str> = AREAS
        .iter()
        .map(|(area, _)| *area)
        .filter(|area| features.iter().any(|(feature, _)| feature.area == *area))
        .collect();
    for (feature, _) in features {
        if !areas.contains(&feature.area.as_str()) {
            areas.push(&feature.area);
        }
    }
    areas
}

/// The anchor of an area's group on the Features page.
fn area_id(area: &str) -> String {
    format!("area-{}", markdown::slug(area))
}

/// The anchor of a roadmap task on the Demos and Plans page, such as
/// `task-m3-4` for `M3.4`.
pub(crate) fn task_anchor(id: &str) -> String {
    format!("task-{}", markdown::slug(id))
}

/// The list of areas beside the features, each a link to its group, with
/// how many features it has.
fn feature_areas(features: &[(Feature, Status)]) -> String {
    let mut html = String::new();
    for area in areas(features) {
        let count = features
            .iter()
            .filter(|(feature, _)| feature.area == area)
            .count();
        let _ = writeln!(
            html,
            "          <li><a href=\"#{}\">{}</a> <span class=\"cb-count\">{count}</span></li>",
            area_id(area),
            escape(area),
        );
    }
    trim_line_end(html)
}

/// The anchor of each feature's card, made from its name, one taken
/// already getting `-2` until it is free.
pub(crate) fn feature_ids(features: &[(Feature, Status)]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::with_capacity(features.len());
    for (feature, _) in features {
        let mut id = markdown::slug(&feature.name);
        while ids.contains(&id) {
            id.push_str("-2");
        }
        ids.push(id);
    }
    ids
}

/// A group for each area, with a card for each of its features, which
/// links each of its tasks to the roadmap.
fn feature_groups(features: &[(Feature, Status)]) -> String {
    let ids = feature_ids(features);
    let mut html = String::new();
    for area in areas(features) {
        let intro = AREAS
            .iter()
            .find(|(other, _)| *other == area)
            .map_or(String::new(), |(_, intro)| {
                format!("\n        <p class=\"group__intro\">{}</p>", escape(intro))
            });
        let own: Vec<_> = features
            .iter()
            .zip(&ids)
            .filter(|((feature, _), _)| feature.area == area)
            .collect();
        let _ = write!(
            html,
            "      <section class=\"group\" id=\"{id}\" aria-labelledby=\"{id}-title\" \
             data-group>\n\
             \x20       <div class=\"section-head\">\n\
             \x20         <h2 class=\"section-title\" id=\"{id}-title\">{name}</h2>\n\
             \x20         <span class=\"section-head__count\">{count}</span>\n\
             \x20       </div>{intro}\n\
             \x20       <ul class=\"item-grid\">\n",
            id = area_id(area),
            name = escape(area),
            count = plural(own.len(), "feature"),
        );
        for ((feature, status), id) in own {
            let key = status_key(*status);
            let tasks: Vec<String> = feature
                .tasks
                .iter()
                .map(|task| {
                    format!(
                        "<li><a class=\"tag\" href=\"../demos-and-plans/#{}\">{}</a></li>",
                        task_anchor(task),
                        escape(task)
                    )
                })
                .collect();
            let _ = write!(
                html,
                "          <li class=\"item cb-feature\" id=\"{id}\" data-status=\"{key}\" \
                 data-item>\n\
                 \x20           <p class=\"item__meta\"><span class=\"item__file\">{area}</span>\
                 <span class=\"cb-status cb-status--{key}\">{status}</span></p>\n\
                 \x20           <h3 class=\"item__name\"><a href=\"#{id}\">{name}</a></h3>\n\
                 \x20           <p class=\"item__summary\">{summary}</p>\n\
                 \x20           <ul class=\"tag-list cb-feature__tasks\" aria-label=\"Roadmap \
                 tasks\">{tasks}</ul>\n\
                 \x20         </li>\n",
                area = escape(&feature.area),
                status = status.name(),
                name = escape(&feature.name),
                summary = markdown::inline(&feature.summary),
                tasks = tasks.join(""),
            );
        }
        html.push_str("        </ul>\n      </section>\n");
    }
    trim_line_end(html)
}

/// Each milestone, with a bar of its ticked tasks, its goal, and its
/// tasks. Those in progress are open; the others open when chosen, or
/// when a link names one of their tasks (`cargobay.js`).
fn roadmap(milestones: &[Milestone]) -> String {
    let mut html = String::new();
    for milestone in milestones {
        let state = milestone.state();
        let percent = (milestone.done * 100)
            .checked_div(milestone.total)
            .unwrap_or(100);
        let id = markdown::slug(&milestone.id);
        let goal = if milestone.goal.is_empty() {
            String::new()
        } else {
            format!(
                "\n            <p class=\"cb-stage__goal\"><strong>Goal:</strong> {}</p>",
                markdown::inline(&milestone.goal)
            )
        };
        let mut tasks = String::new();
        for task in &milestone.tasks {
            let (mark, label) = match (task.done, task.needs.is_empty()) {
                (true, _) => ("done", "Done".to_string()),
                (false, false) => ("needs", format!("Written; needs {}", task.needs.join(", "))),
                (false, true) => ("todo", "To do".to_string()),
            };
            let needs = if task.done || task.needs.is_empty() {
                String::new()
            } else {
                format!(
                    " <span class=\"cb-task__needs\">needs {}</span>",
                    escape(&task.needs.join(", "))
                )
            };
            let _ = writeln!(
                tasks,
                "              <li class=\"cb-task\" id=\"{anchor}\" data-state=\"{mark}\">\
                 <span class=\"cb-task__mark\" data-state=\"{mark}\" role=\"img\" \
                 aria-label=\"{label}\"></span><span class=\"cb-task__id\">{id}</span> \
                 <span class=\"cb-task__title\">{title}</span>{needs}</li>",
                anchor = task_anchor(&task.id),
                label = escape(&label),
                id = escape(&task.id),
                title = markdown::inline(&task.title),
            );
        }
        let _ = write!(
            html,
            "      <li class=\"cb-stage\" id=\"{id}\" data-state=\"{state}\">\n\
             \x20       <details{open}>\n\
             \x20         <summary>\
             <span class=\"cb-stage__id\">{milestone_id}</span>\
             <span class=\"cb-stage__name\">{title}</span>\
             <span class=\"cb-stage__count\">{done}/{total}</span>\
             <span class=\"cb-stage__bar\" aria-hidden=\"true\"><span style=\"width: \
             {percent}%\"></span></span></summary>\n\
             \x20         <div class=\"cb-stage__body\">{goal}\n\
             \x20           <ul class=\"cb-tasks\">\n{tasks}\
             \x20           </ul>\n\
             \x20         </div>\n\
             \x20       </details>\n\
             \x20     </li>\n",
            open = if state == "active" { " open" } else { "" },
            milestone_id = escape(&milestone.id),
            title = markdown::inline(&milestone.title),
            done = milestone.done,
            total = milestone.total,
        );
    }
    trim_line_end(html)
}

/// The backlog's items, each with its trigger.
fn backlog(items: &[BacklogItem]) -> String {
    let mut html = String::new();
    for item in items {
        let _ = writeln!(
            html,
            "        <li class=\"cb-backlog__item panel\"><p class=\"cb-backlog__what\">{}</p>\
             <p class=\"cb-backlog__trigger\"><span class=\"cb-backlog__label\">Trigger</span> \
             {}</p></li>",
            markdown::inline(&item.item),
            markdown::inline(&item.trigger),
        );
    }
    trim_line_end(html)
}

/// The value of every placeholder of `llms.txt`, as plain text: the names
/// the pages have that are not HTML, with the features, the milestones and
/// the diagrams as Markdown lists, and `build_line` and `gate_line`.
/// Control characters are escaped, but for the line breaks and tabs of the
/// outputs.
pub(crate) fn text_values(site: &Site) -> BTreeMap<&'static str, String> {
    let build = site.build;
    let gate = site.gate;
    let counts = Counts::of(site);
    let values = BTreeMap::from([
        ("year", build.year.clone()),
        ("commit", build.reference().to_string()),
        ("commit_short", build.short().to_string()),
        ("commit_url", build.commit_url()),
        ("repository_url", REPOSITORY.to_string()),
        ("version", build.version.clone()),
        ("build_kind", build_kind(build).to_string()),
        ("runner", runner(build).to_string()),
        ("platform", build.platform.clone()),
        ("commit_date", commit_date(build).to_string()),
        ("toolchain", build.toolchain.clone()),
        ("crates", thousands(build.crates)),
        ("third_party", third_party(build)),
        ("tasks_done", thousands(counts.done)),
        ("tasks_total", thousands(counts.total)),
        ("gate_summary", gate.summary.clone()),
        ("gate_steps", gate_steps(gate)),
        ("gate_tests", thousands(gate.passed)),
        ("gate_skipped", thousands(gate.skipped)),
        ("gate_time", duration(gate.elapsed)),
        ("formats_output", site.formats.to_string()),
        ("editing_output", site.editing.to_string()),
        ("features_count", thousands(site.features.len())),
        ("features_shipped", thousands(counts.shipped)),
        ("features_lede", counts.features_lede(&build.at())),
        ("features", features_text(site.features)),
        ("milestones", milestones_text(site.milestones)),
        ("guide_sections", thousands(site.guide.sections)),
        ("diagram_count", thousands(site.diagram_count())),
        ("diagram_pages", thousands(site.diagrams.len())),
        ("diagrams", diagrams_text(site.diagrams)),
        ("build_line", build_line(site)),
        ("gate_line", gate_line(site)),
    ]);
    values
        .into_iter()
        .map(|(name, value)| (name, lines(&value).into_owned()))
        .collect()
}

/// The site as plain text, for language models: `template` with each
/// `{{name}}` replaced, unescaped but for control characters.
///
/// # Errors
///
/// As [`fill`].
pub(crate) fn render_text(template: &str, site: &Site) -> Result<String, String> {
    fill(template, &text_values(site))
}

/// `text` with its control characters escaped as `xtask` escapes them in
/// what it prints ([`walk::escape_controls`]), but for line breaks and
/// tabs: an output's lines stay lines.
fn lines(text: &str) -> Cow<'_, str> {
    walk::escape_controls(text, |c| matches!(c, '\n' | '\t'))
}

/// The roadmap's count and the commit, as a sentence of `llms.txt`: with
/// its date and subject, or in a local build as [`latest_change`] says it.
fn build_line(site: &Site) -> String {
    let build = site.build;
    let counts = Counts::of(site);
    let tasks = format!(
        "{} of {} roadmap tasks done",
        thousands(counts.done),
        thousands(counts.total)
    );
    match &build.source {
        Source::Live { date, subject, .. } if is_blank(subject) => format!(
            "{tasks} at commit {} of {date}, a commit with no subject.",
            build.short()
        ),
        Source::Live { date, subject, .. } => {
            format!("{tasks} at commit {} of {date} ({subject}).", build.short())
        }
        Source::Local { commit: Some(_) } => format!(
            "{tasks}, in a local build of the working tree at HEAD, commit {}; it may hold \
             changes HEAD does not. It was given no commit date or subject.",
            build.short()
        ),
        Source::Local { commit: None } => format!(
            "{tasks}, in a local build of the working tree; its HEAD could not be read from \
             .git. It was given no commit date or subject."
        ),
    }
}

/// The gate's steps, tests, skipped tests and time, and where it ran, as
/// a clause of `llms.txt`.
fn gate_line(site: &Site) -> String {
    let gate = site.gate;
    format!(
        "{} steps passed; {} tests passed, {} failed and {} ignored, and {} printed SKIPPED \
         (not passes); in {}, on {}, run by {}",
        gate_steps(gate),
        thousands(gate.passed),
        thousands(gate.failed),
        thousands(gate.ignored),
        thousands(gate.skipped),
        duration(gate.elapsed),
        site.build.platform,
        runner(site.build)
    )
}

/// The features, as `llms.txt` lists them: under a heading for each status
/// that has any, in the file's order.
fn features_text(features: &[(Feature, Status)]) -> String {
    let mut text = String::new();
    for status in [Status::Shipped, Status::InProgress, Status::Planned] {
        let mut first = true;
        for (feature, _) in features.iter().filter(|(_, other)| *other == status) {
            if first {
                if !text.is_empty() {
                    text.push('\n');
                }
                let _ = writeln!(text, "### {}\n", status.name());
                first = false;
            }
            let _ = writeln!(
                text,
                "- {} ({}): {} Roadmap tasks: {}.",
                feature.name,
                feature.area,
                feature
                    .summary
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
                feature.tasks.join(", "),
            );
        }
    }
    trim_line_end(text)
}

/// The milestones, as `llms.txt` lists them, each with its tasks still
/// open.
fn milestones_text(milestones: &[Milestone]) -> String {
    let mut text = String::new();
    for milestone in milestones {
        let _ = writeln!(
            text,
            "- {}, {}: {} of {} tasks done",
            milestone.id,
            markdown::plain(&milestone.title),
            milestone.done,
            milestone.total
        );
        for task in milestone.tasks.iter().filter(|task| !task.done) {
            let needs = if task.needs.is_empty() {
                String::new()
            } else {
                format!(" (written; needs {})", task.needs.join(", "))
            };
            let _ = writeln!(
                text,
                "  - {}: {}{needs}",
                task.id,
                markdown::plain(&task.title)
            );
        }
    }
    trim_line_end(text)
}

/// The Architecture pages, as `llms.txt` lists them: each file, with its
/// sections.
fn diagrams_text(diagrams: &[Diagrams]) -> String {
    let mut text = String::new();
    for file in diagrams {
        let document = &file.document;
        let _ = writeln!(
            text,
            "- {} ({}, {}): {}",
            document.title,
            file.file,
            plural(document.diagrams, "diagram"),
            document
                .sections
                .iter()
                .map(|section| section.heading.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    trim_line_end(text)
}

/// The status as the site's filters and classes name it.
fn status_key(status: Status) -> &'static str {
    match status {
        Status::Shipped => "shipped",
        Status::InProgress => "in-progress",
        Status::Planned => "planned",
    }
}

/// `count` and `noun`, with an `s` unless it is one.
pub(crate) fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{} {noun}s", thousands(count))
    }
}

/// `text` with the characters HTML gives a meaning replaced.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// `n` with commas between its thousands.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// How long something took, as the site says it: tenths of a second under
/// a minute, then whole minutes and seconds.
fn duration(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs_f64();
    if seconds < 59.95 {
        format!("{seconds:.1} s")
    } else {
        let whole = elapsed.as_secs() + u64::from(elapsed.subsec_millis() >= 500);
        format!("{} min {} s", whole / 60, whole % 60)
    }
}

/// `html` without the line break after its last line.
fn trim_line_end(mut html: String) -> String {
    while html.ends_with('\n') {
        html.pop();
    }
    html
}

/// A site to render in tests: two milestones and the backlog, two
/// features, one shipped and one planned, and a small diagram file for
/// each Architecture page, with text that HTML must escape throughout.
#[cfg(test)]
pub(crate) mod fixture {
    use std::time::Duration;

    use crate::features::{Feature, Status};

    use super::super::markdown;
    use super::super::pages::PAGES;
    use super::{
        BacklogItem, Build, Diagrams, GateRun, Guide, Milestone, RoadmapTask, Site, Source,
    };

    /// The commit a live build names.
    pub(crate) const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    /// The facts the workflow gives, with a subject HTML must escape.
    pub(crate) fn live() -> Source {
        Source::Live {
            commit: COMMIT.to_string(),
            date: "2026-11-08".to_string(),
            subject: "site: the demo page <M0.14> & its \"gate\"".to_string(),
        }
    }

    fn build(source: Source) -> Build {
        Build {
            source,
            toolchain: "1.99.0".to_string(),
            version: "0.1.0".to_string(),
            crates: 26,
            third_party: 0,
            platform: "Linux x86_64".to_string(),
            year: "2026".to_string(),
        }
    }

    fn gate() -> GateRun {
        GateRun {
            summary: "== summary\ndeps          ok            0.4 s\ntest          ok (1 \
                      SKIPPED)  120.3 s\nci: ok (1 test SKIPPED): 11 of 11 steps passed; not \
                      yet implemented: tools"
                .to_string(),
            steps: (11, 11),
            passed: 1_234,
            failed: 0,
            ignored: 0,
            skipped: 1,
            elapsed: Duration::from_millis(192_400),
        }
    }

    /// A feature of the area `area`.
    pub(crate) fn feature(name: &str, area: &str, tasks: &[&str]) -> Feature {
        Feature {
            name: name.to_string(),
            area: area.to_string(),
            summary: "Reads \"things\" <fast>.".to_string(),
            tasks: tasks.iter().map(|id| (*id).to_string()).collect(),
            ticked: Vec::new(),
        }
    }

    fn task(id: &str, title: &str, done: bool, needs: &[&str]) -> RoadmapTask {
        RoadmapTask {
            id: id.to_string(),
            title: title.to_string(),
            done,
            needs: needs.iter().map(|need| (*need).to_string()).collect(),
        }
    }

    /// M0, in progress: one task done and one written that needs two OSes;
    /// M1, not started, with no goal.
    pub(crate) fn milestones() -> Vec<Milestone> {
        vec![
            Milestone {
                id: "M0".to_string(),
                title: "Foundation and guardrails".to_string(),
                goal: "Guard the **workspace** & its `checks`.".to_string(),
                done: 1,
                total: 2,
                tasks: vec![
                    task("M0.1", "Workspace and guards", true, &[]),
                    task("M0.2", "Core `foundations`", false, &["macOS", "Windows"]),
                ],
            },
            Milestone {
                id: "M1".to_string(),
                title: "Text engine & formats (headless)".to_string(),
                goal: String::new(),
                done: 0,
                total: 1,
                tasks: vec![task("M1.1", "The rope <fast>", false, &[])],
            },
        ]
    }

    /// A diagram file for each Architecture page, each drawing one
    /// diagram.
    pub(crate) fn diagrams() -> Vec<Diagrams> {
        PAGES
            .iter()
            .filter_map(|spec| {
                let file = spec.diagrams?;
                let source = format!(
                    "# Views of `{}`\n\nWhat the code has & plans.\n\n## First view\n\n\
                     Its prose.\n\n```mermaid\nflowchart LR\n  a --> b\n```\n\n## Second view\n\n\
                     More prose.\n",
                    spec.key
                );
                let document =
                    markdown::document(&source, |_, id, _| Ok(format!("<svg id=\"{id}\"></svg>")))
                        .expect("the fixture's Markdown reads");
                Some(Diagrams {
                    page: spec.key,
                    file,
                    document,
                })
            })
            .collect()
    }

    /// Calls `check` with the site built from `source`.
    pub(crate) fn with_site(source: Source, check: impl FnOnce(&Site)) {
        let build = build(source);
        let gate = gate();
        let milestones = milestones();
        let backlog = [BacklogItem {
            item: "A *plugin* store".to_string(),
            trigger: "Someone asks for one & says why".to_string(),
        }];
        let features = [
            (feature("The rope", "Text", &["M1.1"]), Status::Shipped),
            (feature("Regex", "Text", &["M4.4", "M4.5"]), Status::Planned),
        ];
        let diagrams = diagrams();
        check(&Site {
            build: &build,
            gate: &gate,
            formats: "== JSONC → JSON ==\njson │ {\"a\":\"<b>\"}\n\tcafé 🌊",
            editing: "text  \"a\\r\\nb\"\n👩\u{200d}💻 \u{1b}[31mred",
            milestones: &milestones,
            tasks: (1, 3),
            backlog: &backlog,
            features: &features,
            diagrams: &diagrams,
            guide: Guide { sections: 11 },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{COMMIT, feature, live, with_site};
    use super::*;

    #[test]
    fn placeholders_are_filled_and_an_unknown_or_open_one_fails() {
        let values = BTreeMap::from([("a", "1".to_string()), ("b", "<b>".to_string())]);
        assert_eq!(
            fill("x{{a}}y{{b}}{{a}}", &values),
            Ok("x1y<b>1".to_string())
        );
        assert_eq!(
            fill("no placeholders", &values),
            Ok("no placeholders".to_string())
        );
        // A value is not searched for placeholders.
        let values_with_braces = BTreeMap::from([("a", "{{b}}".to_string())]);
        assert_eq!(fill("{{a}}", &values_with_braces), Ok("{{b}}".to_string()));
        assert_eq!(
            fill("{{c}}", &values),
            Err("the template's `{{c}}` has no value".to_string())
        );
        assert_eq!(
            fill("{{a", &values),
            Err("the template has a `{{` with no `}}`".to_string())
        );
        // A name is quoted escaped, as `xtask` prints every message.
        assert_eq!(
            fill("{{a\u{1b}[2K}}", &values),
            Err("the template's `{{a\\u{1b}[2K}}` has no value".to_string())
        );
    }

    #[test]
    fn a_body_s_leading_comments_are_left_out() {
        assert_eq!(
            without_leading_comments("<!--\n  license\n-->\n\n<!-- what -->\n<div>a</div>\n"),
            "<div>a</div>\n"
        );
        // A comment later in the body stays.
        assert_eq!(
            without_leading_comments("<div><!-- kept --></div>"),
            "<div><!-- kept --></div>"
        );
        // An open one is left for the reader to see.
        assert_eq!(without_leading_comments("  <!-- open"), "<!-- open");
    }

    #[test]
    fn text_is_escaped_and_numbers_are_grouped() {
        assert_eq!(escape("a<b>&\"c'"), "a&lt;b&gt;&amp;&quot;c&#39;");
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(10_203), "10,203");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(plural(0, "diagram"), "0 diagrams");
        assert_eq!(plural(1, "diagram"), "1 diagram");
        assert_eq!(plural(1_200, "diagram"), "1,200 diagrams");
        assert_eq!(duration(Duration::from_millis(340)), "0.3 s");
        assert_eq!(duration(Duration::from_millis(59_940)), "59.9 s");
        assert_eq!(duration(Duration::from_millis(59_960)), "1 min 0 s");
        assert_eq!(duration(Duration::from_millis(192_400)), "3 min 12 s");
        assert_eq!(duration(Duration::from_millis(192_500)), "3 min 13 s");
        assert_eq!(lines("a\n\tb\u{1b}[2K\r"), "a\n\tb\\u{1b}[2K\\r");
        assert_eq!(task_anchor("M3.4"), "task-m3-4");
    }

    #[test]
    fn the_values_are_the_site_s_facts_as_escaped_html() {
        with_site(live(), |site| {
            let values = values(site);
            let value = |name: &str| values.get(name).map(String::as_str);
            for (name, expected) in [
                ("year", "2026"),
                ("commit", COMMIT),
                ("commit_short", "0123456"),
                (
                    "commit_url",
                    "https://github.com/jabbott-iii/Cargobay/commit/\
                     0123456789abcdef0123456789abcdef01234567",
                ),
                ("repository_url", "https://github.com/jabbott-iii/Cargobay"),
                ("version", "0.1.0"),
                ("build_kind", "Live build"),
                ("runner", "the job that published this site"),
                ("platform", "Linux x86_64"),
                ("commit_date", "2026-11-08"),
                (
                    "latest_change",
                    "        <p class=\"side-panel__text cb-subject\">Latest change: <span \
                     class=\"cb-mono\">site: the demo page &lt;M0.14&gt; &amp; its \
                     &quot;gate&quot;</span></p>",
                ),
                ("toolchain", "1.99.0"),
                ("crates", "26"),
                ("third_party", "None"),
                ("tasks_done", "1"),
                ("tasks_total", "3"),
                ("gate_steps", "11 of 11"),
                ("gate_tests", "1,234"),
                ("gate_skipped", "1"),
                ("gate_time", "3 min 12 s"),
                (
                    "formats_output",
                    "== JSONC → JSON ==\njson │ {&quot;a&quot;:&quot;&lt;b&gt;&quot;}\n\tcafé 🌊",
                ),
                (
                    "editing_output",
                    "text  &quot;a\\r\\nb&quot;\n👩\u{200d}💻 \\u{1b}[31mred",
                ),
                ("features_count", "2"),
                ("features_shipped", "1"),
                (
                    "features_lede",
                    "1 shipped, 0 in progress, and 1 planned. Each feature&#39;s status comes \
                     from the roadmap&#39;s ticked tasks at commit 0123456, so the list changes \
                     as tasks are done.",
                ),
                ("guide_sections", "11"),
                ("diagram_count", "5"),
                ("diagram_pages", "5"),
            ] {
                assert_eq!(value(name), Some(expected), "{name}");
            }
            assert!(
                value("gate_summary")
                    .is_some_and(|summary| summary.starts_with("== summary\ndeps ")
                        && summary.ends_with("not yet implemented: tools")),
                "{values:?}"
            );
        });
    }

    #[test]
    fn a_local_build_names_head_or_says_its_commit_is_unknown() {
        with_site(
            Source::Local {
                commit: Some(COMMIT.to_string()),
            },
            |site| {
                let values = values(site);
                assert_eq!(values["build_kind"], "Local build");
                assert_eq!(values["runner"], "a local build of the working tree");
                assert_eq!(values["commit_date"], "Not given");
                assert_eq!(values["commit_short"], "0123456");
                // What the site shows is the working tree's, not HEAD's.
                assert_eq!(
                    values["latest_change"],
                    "        <p class=\"side-panel__text cb-subject\">A local build of the \
                     working tree at HEAD; it may hold changes HEAD does not. It was given no \
                     commit date or subject.</p>"
                );
                assert!(values["features_lede"].contains("ticked tasks at this build,"));
                let text = text_values(site);
                assert_eq!(
                    text["build_line"],
                    "1 of 3 roadmap tasks done, in a local build of the working tree at HEAD, \
                     commit 0123456; it may hold changes HEAD does not. It was given no commit \
                     date or subject."
                );
                assert!(
                    text["gate_line"]
                        .ends_with("on Linux x86_64, run by a local build of the working tree"),
                    "{}",
                    text["gate_line"]
                );
            },
        );
        with_site(Source::Local { commit: None }, |site| {
            let values = values(site);
            assert_eq!(values["commit"], "HEAD");
            assert_eq!(values["commit_short"], "unknown");
            assert_eq!(
                values["commit_url"],
                "https://github.com/jabbott-iii/Cargobay"
            );
            assert_eq!(
                values["latest_change"],
                "        <p class=\"side-panel__text cb-subject\">A local build of the working \
                 tree; its HEAD could not be read from <code>.git</code>. It was given no commit \
                 date or subject.</p>"
            );
            assert_eq!(
                text_values(site)["build_line"],
                "1 of 3 roadmap tasks done, in a local build of the working tree; its HEAD could \
                 not be read from .git. It was given no commit date or subject."
            );
        });
    }

    #[test]
    fn a_commit_with_no_subject_is_said_to_have_none() {
        // `git commit --allow-empty-message`; `given` trims a blank one to
        // nothing.
        for subject in ["", "  "] {
            let source = Source::Live {
                commit: COMMIT.to_string(),
                date: "2026-11-08".to_string(),
                subject: subject.to_string(),
            };
            with_site(source, |site| {
                assert_eq!(
                    values(site)["latest_change"],
                    "        <p class=\"side-panel__text cb-subject\">Latest change: a commit \
                     with no subject</p>",
                    "{subject:?}"
                );
                assert_eq!(
                    text_values(site)["build_line"],
                    "1 of 3 roadmap tasks done at commit 0123456 of 2026-11-08, a commit with no \
                     subject.",
                    "{subject:?}"
                );
            });
        }
    }

    #[test]
    fn the_roadmap_shows_each_milestone_s_goal_and_tasks_with_their_state() {
        let html = roadmap(&fixture::milestones());
        for expected in [
            // M0 is in progress, so it is open.
            "<li class=\"cb-stage\" id=\"m0\" data-state=\"active\">\n        <details open>",
            "<span class=\"cb-stage__id\">M0</span><span class=\"cb-stage__name\">Foundation and \
             guardrails</span><span class=\"cb-stage__count\">1/2</span><span \
             class=\"cb-stage__bar\" aria-hidden=\"true\"><span style=\"width: \
             50%\"></span></span></summary>",
            "<p class=\"cb-stage__goal\"><strong>Goal:</strong> Guard the \
             <strong>workspace</strong> &amp; its <code>checks</code>.</p>",
            "<li class=\"cb-task\" id=\"task-m0-1\" data-state=\"done\"><span \
             class=\"cb-task__mark\" data-state=\"done\" role=\"img\" \
             aria-label=\"Done\"></span><span class=\"cb-task__id\">M0.1</span> <span \
             class=\"cb-task__title\">Workspace and guards</span></li>",
            "<li class=\"cb-task\" id=\"task-m0-2\" data-state=\"needs\"><span \
             class=\"cb-task__mark\" data-state=\"needs\" role=\"img\" aria-label=\"Written; \
             needs macOS, Windows\"></span><span class=\"cb-task__id\">M0.2</span> <span \
             class=\"cb-task__title\">Core <code>foundations</code></span> <span \
             class=\"cb-task__needs\">needs macOS, Windows</span></li>",
            // M1 has not started: closed, with no goal.
            "<li class=\"cb-stage\" id=\"m1\" data-state=\"todo\">\n        <details>",
            "<span class=\"cb-stage__name\">Text engine &amp; formats (headless)</span>",
            "style=\"width: 0%\"",
            "<li class=\"cb-task\" id=\"task-m1-1\" data-state=\"todo\"><span \
             class=\"cb-task__mark\" data-state=\"todo\" role=\"img\" aria-label=\"To \
             do\"></span><span class=\"cb-task__id\">M1.1</span> <span \
             class=\"cb-task__title\">The rope &lt;fast&gt;</span></li>",
        ] {
            assert!(html.contains(expected), "missing {expected:?} in\n{html}");
        }
        assert_eq!(html.matches("cb-stage__goal").count(), 1, "{html}");
        assert!(!html.ends_with('\n'));
    }

    #[test]
    fn a_milestone_with_no_tasks_counts_as_done() {
        let milestone = |done, total| Milestone {
            id: "M9".to_string(),
            title: "Later".to_string(),
            goal: String::new(),
            done,
            total,
            tasks: Vec::new(),
        };
        let html = roadmap(&[milestone(0, 0)]);
        assert!(html.contains("data-state=\"done\""), "{html}");
        assert!(html.contains("width: 100%"), "{html}");
        let html = roadmap(&[milestone(0, 4)]);
        assert!(html.contains("data-state=\"todo\""), "{html}");
        assert!(html.contains("width: 0%"), "{html}");
        let html = roadmap(&[milestone(4, 4)]);
        assert!(html.contains("data-state=\"done\""), "{html}");
        assert!(html.contains("<details>"), "{html}");
    }

    #[test]
    fn the_backlog_lists_each_item_with_its_trigger() {
        let html = backlog(&[BacklogItem {
            item: "A **plugin** store for `lf` scripts".to_string(),
            trigger: "Someone asks for one & says why".to_string(),
        }]);
        assert_eq!(
            html,
            "        <li class=\"cb-backlog__item panel\"><p class=\"cb-backlog__what\">A \
             <strong>plugin</strong> store for <code>lf</code> scripts</p><p class=\"cb-backlog__trigger\"><span \
             class=\"cb-backlog__label\">Trigger</span> Someone asks for one &amp; says \
             why</p></li>"
        );
        assert_eq!(backlog(&[]), "");
    }

    #[test]
    fn the_features_are_grouped_by_area_with_links_to_their_tasks() {
        // `Odd` is an area the list lacks: it comes last, with no
        // sentence. Two features of one name get different anchors.
        let features = [
            (feature("Odd one", "Odd", &["M9.1"]), Status::InProgress),
            (feature("The rope", "Text", &["M1.1"]), Status::Shipped),
            (
                feature("The rope", "Text", &["M4.4", "M4.5"]),
                Status::Planned,
            ),
        ];
        assert_eq!(areas(&features), ["Text", "Odd"]);
        assert_eq!(
            feature_ids(&features),
            ["odd-one", "the-rope", "the-rope-2"]
        );
        assert_eq!(
            feature_areas(&features),
            "          <li><a href=\"#area-text\">Text</a> <span class=\"cb-count\">2</span></li>\n\
             \x20         <li><a href=\"#area-odd\">Odd</a> <span class=\"cb-count\">1</span></li>"
        );
        let html = feature_groups(&features);
        for expected in [
            "<section class=\"group\" id=\"area-text\" aria-labelledby=\"area-text-title\" \
             data-group>",
            "<span class=\"section-head__count\">2 features</span>\n        </div>\n        <p \
             class=\"group__intro\">The engine every buffer is held in:",
            "<span class=\"section-head__count\">1 feature</span>\n        </div>\n        <ul \
             class=\"item-grid\">",
            "<li class=\"item cb-feature\" id=\"the-rope-2\" data-status=\"planned\" data-item>",
            "<span class=\"cb-status cb-status--planned\">Planned</span>",
            "<span class=\"cb-status cb-status--shipped\">Shipped</span>",
            "<span class=\"cb-status cb-status--in-progress\">In progress</span>",
            "<h3 class=\"item__name\"><a href=\"#the-rope-2\">The rope</a></h3>",
            "<p class=\"item__summary\">Reads &quot;things&quot; &lt;fast&gt;.</p>",
            "<ul class=\"tag-list cb-feature__tasks\" aria-label=\"Roadmap tasks\"><li><a \
             class=\"tag\" href=\"../demos-and-plans/#task-m4-4\">M4.4</a></li><li><a \
             class=\"tag\" href=\"../demos-and-plans/#task-m4-5\">M4.5</a></li></ul>",
        ] {
            assert!(html.contains(expected), "missing {expected:?} in\n{html}");
        }
        let at = |text: &str| html.find(text).expect(text);
        assert!(at("id=\"area-text\"") < at("id=\"area-odd\""));
        assert_eq!(
            feature_filters(3, 1, 1, 1).lines().next(),
            Some(
                "          <button class=\"chip is-active\" type=\"button\" \
                 data-status-filter=\"all\" aria-pressed=\"true\">All <span \
                 class=\"chip__count\">3</span></button>"
            )
        );
        assert!(feature_filters(3, 1, 1, 1).contains(
            "data-status-filter=\"in-progress\" aria-pressed=\"false\">In progress <span \
             class=\"chip__count\">1</span>"
        ));
    }

    #[test]
    fn the_text_template_in_the_repository_fills_without_escaping() {
        with_site(live(), |site| {
            let text = render_text(include_str!("../../../site/llms.txt"), site)
                .expect("every placeholder has a value");
            assert!(!text.contains("{{"), "a placeholder is left");
            assert!(!text.contains("&amp;") && !text.contains("&lt;"), "{text}");
            for expected in [
                "# Cargobay\n\n> Cargobay is a zero-dependency IDE",
                "built by `cargo xtask site` from commit 0123456,",
                "- Version: 0.1.0\n",
                "(roadmap task M4.3). 1 of 3 roadmap tasks done at commit 0123456 of 2026-11-08 \
                 (site: the demo page <M0.14> & its \"gate\").\n",
                "Rust 1.99.0, edition 2024; 26 crates in the workspace; third-party crates: None",
                "in 11 sections\n",
                "all 5 of Cargobay's diagrams, drawn from the Mermaid in the repository's \
                 diagrams/ folder at this commit, on 5 pages\n",
                "Here: 11 of 11 steps passed; 1,234 tests passed, 0 failed and 0 ignored, and 1 \
                 printed SKIPPED (not passes); in 3 min 12 s, on Linux x86_64, run by the job \
                 that published this site. Its summary:",
                "```\n== summary\ndeps          ok            0.4 s\n",
                "not yet implemented: tools\n```",
                "```\n== JSONC → JSON ==\njson │ {\"a\":\"<b>\"}\n\tcafé 🌊\n```",
                "```\ntext  \"a\\r\\nb\"\n👩\u{200d}💻 \\u{1b}[31mred\n```",
                "https://github.com/jabbott-iii/Cargobay/tree/\
                 0123456789abcdef0123456789abcdef01234567/diagrams as SVG",
                "- Views of components (diagrams/component-diagrams.md, 1 diagram): First view; \
                 Second view\n",
                "1 shipped, 0 in progress, and 1 planned. Each feature's status comes from the \
                 roadmap's ticked tasks at commit 0123456,",
                "### Shipped\n\n- The rope (Text): Reads \"things\" <fast>. Roadmap tasks: M1.1.\n\n\
                 ### Planned\n\n- Regex (Text): Reads \"things\" <fast>. Roadmap tasks: M4.4, \
                 M4.5.\n\n## Roadmap",
                "- M0, Foundation and guardrails: 1 of 2 tasks done\n  - M0.2: Core foundations \
                 (written; needs macOS, Windows)\n- M1, Text engine & formats (headless): 0 of 1 \
                 tasks done\n  - M1.1: The rope <fast>\n\n## Optional",
                "https://github.com/jabbott-iii/Cargobay/blob/\
                 0123456789abcdef0123456789abcdef01234567/docs/roadmap.md",
            ] {
                assert!(text.contains(expected), "missing {expected:?} in\n{text}");
            }
            assert!(!text.contains("### In progress"), "{text}");
            assert!(!text.contains('\u{1b}'), "{text}");
            assert!(!text.contains("M0.1:"), "a ticked task is listed:\n{text}");
        });
    }

    #[test]
    fn every_name_the_text_template_may_use_is_one_the_pages_have() {
        // `llms.txt` takes the pages' names that are not markup, and its
        // own lists and sentences.
        with_site(live(), |site| {
            let html: Vec<&str> = values(site).into_keys().collect();
            let text: Vec<&str> = text_values(site).into_keys().collect();
            let html_only = [
                "backlog",
                "feature_areas",
                "feature_filters",
                "feature_groups",
                "latest_change",
                "roadmap",
            ];
            let text_only = [
                "build_line",
                "diagrams",
                "features",
                "gate_line",
                "milestones",
            ];
            for name in &html {
                assert_eq!(
                    text.contains(name),
                    !html_only.contains(name),
                    "{name} in llms.txt"
                );
            }
            for name in &text {
                assert_eq!(
                    html.contains(name),
                    !text_only.contains(name),
                    "{name} in the pages"
                );
            }
        });
    }
}
