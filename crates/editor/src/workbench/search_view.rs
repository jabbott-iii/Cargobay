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

//! The Search view of the side panel (M4.4, ADR-0085, ADR-0096): its
//! parts, what it remembers, and the workbench's methods that run it.
//! Specification: `docs/subsystems/editor.md` → "Search view".
//!
//! Its parts are built with the workbench, hidden, after the side panel's
//! other parts, and show while the side panel shows the Search view and a
//! folder is open. A change to its query starts a search
//! [`SEARCH_DELAY`] after the last change; Enter in its field, or a
//! toggle, starts one at once. Each file's matches come back as the search
//! finds them: a row for the file, then a row for each match under it.

use std::collections::BTreeSet;
use std::fmt;
use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cargobay_core::input::{InputEvent, TextLength};
use cargobay_ui::a11y::{Role, Semantics};
use cargobay_ui::input::{Action, ActionKind};
use cargobay_ui::layout::{Align, Length, Style};
use cargobay_ui::theme::Token;
use cargobay_ui::widgets::{self, Chip, Collection, Control, PATH, Row, TextInput};
use cargobay_ui::{Node, NodeId, Tree, UiError};
use cargobay_workspace::buffers::Buffers;
use cargobay_workspace::files::FileTree;
use cargobay_workspace::search::{
    End, FileResults, LineMatch, ProjectSearch, Query, SearchDone, SearchId, SearchSummary,
};

use crate::EditorError;
use crate::find::thousands;
use crate::shell::parts::{Label, set_label};

use super::explorer::pressed_row;
use super::find_widget::INVALID_PATTERN;
use super::groups::set_hidden;
use super::{Request, Reveal, Workbench, emitted, selected_row};

/// How long after the last change to its query the Search view starts a
/// search: Visual Studio Code's `search.searchOnTypeDebouncePeriod`
/// (ADR-0096). Enter in its field, or a toggle, starts one at once.
pub const SEARCH_DELAY: Duration = Duration::from_millis(300);

/// What the Search view's status says while a search runs and has found
/// nothing yet.
pub const SEARCHING: &str = "Searching\u{2026}";

/// What the Search view's status says when a search finds nothing.
pub const NO_RESULTS: &str = "No results";

/// What the Search view's status says when its search failed, which is a
/// bug: the job that ran it panicked.
pub const SEARCH_FAILED: &str = "The search failed";

/// The space between the Search view's parts.
const SEARCH_GAP: f32 = 8.0;

/// The nodes of the Search view, for an owner or a test to reach its
/// controls ([`Workbench::search_panel`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct SearchPanel {
    /// The field of the text to find, a search field named `Search`.
    pub field: NodeId,
    /// The match case toggle, a chip.
    pub match_case: NodeId,
    /// The whole word toggle, a chip.
    pub whole_word: NodeId,
    /// The regular expression toggle, a chip.
    pub regex: NodeId,
    /// What the search found, a status named `Search status`.
    pub status: NodeId,
    /// What the search skipped or could not read, a status named `Search
    /// notes`; hidden while it says nothing.
    pub notes: NodeId,
    /// The results, a tree view named `Search results`: a row for each
    /// file, over a row for each of its matches.
    pub results: NodeId,
}

impl SearchPanel {
    /// Builds the parts, hidden, as the last children of `side`, the side
    /// panel.
    fn insert(tree: &mut Tree, side: NodeId) -> Result<Self, UiError> {
        let mut field = TextInput::search("Search").placeholder("Search").node();
        field.style = field.style.width(Length::Fill(1.0)).hidden();
        let field = tree.insert(side, field)?;
        let toggles = tree.insert(
            side,
            Node::new(
                Style::row()
                    .gap(SEARCH_GAP)
                    .align(Align::Start, Align::Center)
                    .hidden(),
            ),
        )?;
        let match_case = tree.insert(toggles, Chip::new("Case").node())?;
        let whole_word = tree.insert(toggles, Chip::new("Word").node())?;
        let regex = tree.insert(toggles, Chip::new("Regex").node())?;
        let status = tree.insert(side, status_node("Search status"))?;
        let notes = tree.insert(side, status_node("Search notes"))?;
        let mut results = Collection::tree_view("Search results", Vec::<Row>::new()).node();
        results.style = results.style.hidden();
        let results = tree.insert(side, results)?;
        Ok(Self {
            field,
            match_case,
            whole_word,
            regex,
            status,
            notes,
            results,
        })
    }

    /// The chip of `toggle`.
    const fn chip(&self, toggle: Toggle) -> NodeId {
        match toggle {
            Toggle::MatchCase => self.match_case,
            Toggle::WholeWord => self.whole_word,
            Toggle::Regex => self.regex,
        }
    }

    /// The row of the toggles: the chips' parent.
    fn toggles(&self, tree: &Tree) -> Option<NodeId> {
        tree.parent(self.match_case)
    }

    /// Whether `node` is one of its parts, or inside one: where focus is
    /// when the user works in the Search view.
    fn holds(&self, tree: &Tree, node: NodeId) -> bool {
        let parts = [
            self.field,
            self.match_case,
            self.whole_word,
            self.regex,
            self.results,
        ];
        let mut at = Some(node);
        while let Some(id) = at {
            if parts.contains(&id) {
                return true;
            }
            at = tree.parent(id);
        }
        false
    }
}

/// A status line of the view, hidden and saying nothing: a label as wide
/// as the panel, cut at its edge, which assistive technology reads as a
/// status named `name`.
fn status_node(name: &str) -> Node {
    Node::new(Style::default().width(Length::Fill(1.0)).hidden())
        .with_semantics(Semantics::new(Role::Status, name).with_value(""))
        .with_widget(Label::new("", PATH, Token::Text2))
}

/// One of the query's three toggles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Toggle {
    MatchCase,
    WholeWord,
    Regex,
}

impl Toggle {
    const ALL: [Toggle; 3] = [Toggle::MatchCase, Toggle::WholeWord, Toggle::Regex];
}

/// What a row of the results shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// A file: its place among the files found.
    File(usize),
    /// A match: its file's place, and its place among the file's matches.
    Match(usize, usize),
}

/// Where the search is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// No search: no folder, or an empty query.
    Idle,
    /// The regular expression is refused: no search.
    Refused,
    /// A search runs.
    Running,
    /// The search ended, with what it did and how many files it could not
    /// read.
    Done {
        summary: SearchSummary,
        problems: usize,
    },
    /// The job that ran it panicked.
    Failed,
}

/// One file's matches, as shown.
struct Hits {
    /// Relative to the folder's root.
    path: PathBuf,
    matches: Vec<LineMatch>,
}

/// The Search view: its parts, its query, its search and what that found.
pub(super) struct SearchView {
    panel: SearchPanel,
    /// Whether its parts show: the Search view with a folder open.
    shown: bool,
    query: Query,
    /// Raised each time the query changes, or Enter asks again.
    revision: u64,
    /// The revision the results are for.
    searched: Option<u64>,
    /// When the next search starts.
    due: Option<Instant>,
    search: ProjectSearch,
    files: Vec<Hits>,
    /// The files whose matches are hidden, by their place.
    collapsed: BTreeSet<usize>,
    /// What each row of the results shows.
    rows: Vec<Place>,
    /// The matches shown in all.
    matches: usize,
    state: State,
}

/// Shows its state, never the query's text or a match's, which show as
/// their lengths.
impl fmt::Debug for SearchView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SearchView")
            .field("panel", &self.panel)
            .field("shown", &self.shown)
            .field("query", &TextLength(&self.query.text))
            .field("match_case", &self.query.match_case)
            .field("whole_word", &self.query.whole_word)
            .field("regex", &self.query.regex)
            .field("revision", &self.revision)
            .field("searched", &self.searched)
            .field("due", &self.due)
            .field("search", &self.search)
            .field("files", &self.files.len())
            .field("collapsed", &self.collapsed)
            .field("matches", &self.matches)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl SearchView {
    /// Builds its parts, hidden, as the last children of `side`, the side
    /// panel.
    pub(super) fn insert(tree: &mut Tree, side: NodeId) -> Result<Self, UiError> {
        Ok(Self {
            panel: SearchPanel::insert(tree, side)?,
            shown: false,
            query: Query::default(),
            revision: 0,
            searched: None,
            due: None,
            search: ProjectSearch::new(),
            files: Vec::new(),
            collapsed: BTreeSet::new(),
            rows: Vec::new(),
            matches: 0,
            state: State::Idle,
        })
    }

    /// When its next search starts, if one is due.
    pub(super) const fn due(&self) -> Option<Instant> {
        self.due
    }

    /// Whether focus is in it: `focused`, the node with focus, is one of
    /// its parts or inside one.
    pub(super) fn holds_focus(&self, tree: &Tree) -> bool {
        tree.focused()
            .is_some_and(|node| self.panel.holds(tree, node))
    }

    /// The query changed, or Enter asks again: a search is due at `at`.
    fn changed(&mut self, at: Instant) {
        self.revision = self.revision.wrapping_add(1);
        self.due = Some(at);
    }

    /// Turns `toggle` on or off, and makes a search due at `now`.
    fn set_toggle(&mut self, toggle: Toggle, on: bool, now: Instant) {
        let query = &mut self.query;
        let value = match toggle {
            Toggle::MatchCase => &mut query.match_case,
            Toggle::WholeWord => &mut query.whole_word,
            Toggle::Regex => &mut query.regex,
        };
        if *value != on {
            *value = on;
            self.changed(now);
        }
    }

    /// Whether `toggle` is on.
    const fn toggle(&self, toggle: Toggle) -> bool {
        match toggle {
            Toggle::MatchCase => self.query.match_case,
            Toggle::WholeWord => self.query.whole_word,
            Toggle::Regex => self.query.regex,
        }
    }

    /// Forgets the folder's search and what it found, as when another
    /// folder opens: the query stays, and searches again at `due`.
    pub(super) fn reset(&mut self, tree: &mut Tree) -> Result<(), UiError> {
        self.search.clear();
        self.searched = None;
        self.due = None;
        self.state = State::Idle;
        self.clear_results(tree)?;
        self.show_status(tree)
    }

    /// Shows no results.
    fn clear_results(&mut self, tree: &mut Tree) -> Result<(), UiError> {
        self.files.clear();
        self.collapsed.clear();
        self.rows.clear();
        self.matches = 0;
        widgets::update(tree, self.panel.results, |results: &mut Collection| {
            results.set_model(Vec::<Row>::new());
        })
    }

    /// Shows its parts or hides them, as `shown` says.
    pub(super) fn sync(&mut self, tree: &mut Tree, shown: bool) -> Result<(), UiError> {
        self.shown = shown;
        let panel = self.panel;
        set_hidden(tree, panel.field, !shown)?;
        if let Some(toggles) = panel.toggles(tree) {
            set_hidden(tree, toggles, !shown)?;
        }
        set_hidden(tree, panel.results, !shown)?;
        self.show_status(tree)
    }

    /// Shows what the search found in its status, and what it skipped in
    /// its notes, each hidden while it says nothing or the view is hidden.
    fn show_status(&self, tree: &mut Tree) -> Result<(), UiError> {
        let panel = self.panel;
        for (node, name, text) in [
            (panel.status, "Search status", self.status()),
            (panel.notes, "Search notes", self.notes()),
        ] {
            set_label(tree, node, &text);
            let semantics = Semantics::new(Role::Status, name).with_value(text.as_str());
            if tree.semantics(node) != Some(&semantics) {
                tree.set_semantics(node, semantics)?;
            }
            set_hidden(tree, node, !self.shown || text.is_empty())?;
        }
        Ok(())
    }

    /// What its status says.
    fn status(&self) -> String {
        let files = self.files.len();
        match self.state {
            State::Idle => String::new(),
            State::Refused => INVALID_PATTERN.to_owned(),
            State::Failed => SEARCH_FAILED.to_owned(),
            State::Running if self.matches == 0 => SEARCHING.to_owned(),
            State::Running => format!("{}\u{2026}", results(self.matches, files, false)),
            State::Done { .. } if self.matches == 0 => NO_RESULTS.to_owned(),
            State::Done { summary, .. } => {
                results(self.matches, files, summary.end == End::MatchLimit)
            }
        }
    }

    /// What its notes say: once the search is done, the files it skipped
    /// for their size or as binary, whether the walk was cut short, and
    /// what it could not read, which the owner logs.
    fn notes(&self) -> String {
        let State::Done { summary, problems } = self.state else {
            return String::new();
        };
        let mut notes = Vec::new();
        let mut skipped = Vec::new();
        if summary.large > 0 {
            skipped.push(format!("{} over 16 MiB", files(summary.large)));
        }
        if summary.binary > 0 {
            skipped.push(count(summary.binary, "binary file", "binary files"));
        }
        if !skipped.is_empty() {
            notes.push(format!("Skipped {}.", skipped.join(" and ")));
        }
        if summary.truncated {
            notes.push("Some folders were too large or too deep to search whole.".to_owned());
        }
        if problems > 0 {
            notes.push(format!(
                "{} could not be read; the log says why.",
                count(problems, "file or folder", "files or folders")
            ));
        }
        notes.join(" ")
    }

    /// The rows of the results, and what each shows: each file's, over
    /// its matches' unless it is collapsed.
    fn model(&self) -> (Vec<Row>, Vec<Place>) {
        let mut rows = Vec::new();
        let mut places = Vec::new();
        for (file, hits) in self.files.iter().enumerate() {
            self.file_rows(file, hits, rows.len(), &mut rows, &mut places);
        }
        (rows, places)
    }

    /// Adds the rows of the file at `file`, `hits`, the first at `at`, to
    /// `rows` and `places`.
    fn file_rows(
        &self,
        file: usize,
        hits: &Hits,
        at: usize,
        rows: &mut Vec<Row>,
        places: &mut Vec<Place>,
    ) {
        let expanded = !self.collapsed.contains(&file);
        let label = format!(
            "{} ({})",
            hits.path.to_string_lossy(),
            thousands(hits.matches.len())
        );
        rows.push(Row::new(label).expanded(expanded));
        places.push(Place::File(file));
        if !expanded {
            return;
        }
        for (index, found) in hits.matches.iter().enumerate() {
            let (label, matched) = match_label(&found.preview, &found.preview_range, found.line);
            rows.push(Row::new(label).depth(1).parent(at).matched([matched]));
            places.push(Place::Match(file, index));
        }
    }

    /// Shows the matches of the file at `file`, whose row is `row`, or
    /// hides them, as `expand` says, saying which rows came or went, so
    /// that the selection stays on its row and the rows stay scrolled.
    fn set_expanded(
        &mut self,
        tree: &mut Tree,
        file: usize,
        row: usize,
        expand: bool,
    ) -> Result<(), UiError> {
        if expand {
            self.collapsed.remove(&file);
        } else {
            self.collapsed.insert(file);
        }
        let count = self.files[file].matches.len();
        let (rows, places) = self.model();
        self.rows = places;
        widgets::update(tree, self.panel.results, |results: &mut Collection| {
            if let Some(shown) = results.model_mut::<Vec<Row>>() {
                *shown = rows;
            }
            let after = row.saturating_add(1);
            if expand {
                results.rows_inserted(after, count);
            } else {
                results.rows_removed(after..after.saturating_add(count));
            }
        })
    }
}

/// `n` of a thing, `one` or `many` of them, as prose counts them.
fn count(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{} {many}", thousands(n)),
    }
}

/// `n` files, as prose counts them.
fn files(n: usize) -> String {
    count(n, "file", "files")
}

/// What the status says of `matches` in `files`, with a `+` after the
/// count when there were `more`.
fn results(matches: usize, files_found: usize, more: bool) -> String {
    let plus = if more { "+" } else { "" };
    let noun = if matches == 1 && !more {
        "result"
    } else {
        "results"
    };
    format!(
        "{}{plus} {noun} in {}",
        thousands(matches),
        files(files_found)
    )
}

/// A match's row: the number of `line`, its line from 0, counted from 1,
/// and `preview`, its line's preview, with the white space before it left
/// out and each tab a space, so that the row shows what the line holds;
/// and the bytes of that which `matched`, the match's bytes in `preview`,
/// are, cut to it.
fn match_label(preview: &str, matched: &Range<usize>, line: usize) -> (String, Range<usize>) {
    let trimmed = preview.trim_start();
    let cut = preview.len() - trimmed.len();
    let prefix = format!("{}: ", thousands(line.saturating_add(1)));
    let start = matched.start.saturating_sub(cut);
    let end = matched.end.saturating_sub(cut);
    let preview = trimmed;
    // A tab and a space are each one byte: the range still fits.
    let label = format!("{prefix}{}", preview.replace('\t', " "));
    (label, prefix.len() + start..prefix.len() + end)
}

impl Workbench {
    /// The Search view's parts.
    pub const fn search_panel(&self) -> SearchPanel {
        self.search.panel
    }

    /// The Search view's search, if one is due at `now` and a folder is
    /// open: [`Request::Search`], whose job the owner runs on a worker,
    /// giving the matches of each file it hands on as it goes to
    /// [`search_found`](Self::search_found), and what it did once it ends
    /// to [`finish_search`](Self::finish_search). It stops the search
    /// before it, whose results are cleared. An empty query asks for none
    /// and clears the results; so does a regular expression
    /// `cargobay-regex` refuses, which the status says. Call it after each
    /// event and each result, and when [`next_deadline`] passes: a change
    /// to the query is due [`SEARCH_DELAY`] after it.
    ///
    /// The search reads the folder's files that its ignore files include,
    /// and the text of each file open in `buffers` in place of the file
    /// (`workspace::search`, ADR-0085).
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    ///
    /// [`next_deadline`]: Self::next_deadline
    pub fn start_search(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        now: Instant,
    ) -> Result<Option<Request>, EditorError> {
        let view = &mut self.search;
        if view.due.is_none_or(|due| now < due) {
            return Ok(None);
        }
        view.due = None;
        let Some(folder) = self.explorer.files().map(FileTree::folder) else {
            return Ok(None);
        };
        if view.searched == Some(view.revision) {
            return Ok(None);
        }
        view.searched = Some(view.revision);
        let job = if view.query.text.is_empty() {
            view.search.clear();
            view.state = State::Idle;
            None
        } else if let Ok(pattern) = view.query.compile() {
            view.state = State::Running;
            Some(view.search.start(folder, pattern, buffers))
        } else {
            view.search.clear();
            view.state = State::Refused;
            None
        };
        view.clear_results(tree)?;
        view.show_status(tree)?;
        Ok(job.map(Request::Search))
    }

    /// Shows one file's matches that the running search handed on, after
    /// those it showed, and returns whether it did: `false` for results
    /// that are stale, as a newer search replaced theirs, or as they are a
    /// buffer's whose version is gone ([`ProjectSearch::accepts`]).
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn search_found(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        results: FileResults,
    ) -> Result<bool, EditorError> {
        let view = &mut self.search;
        if !view.search.accepts(&results, buffers) {
            return Ok(false);
        }
        let hits = Hits {
            path: results.path().to_path_buf(),
            matches: results.into_matches(),
        };
        let (file, at) = (view.files.len(), view.rows.len());
        let (mut rows, mut places) = (Vec::new(), Vec::new());
        view.file_rows(file, &hits, at, &mut rows, &mut places);
        view.matches = view.matches.saturating_add(hits.matches.len());
        view.files.push(hits);
        view.rows.extend(places);
        let count = rows.len();
        widgets::update(tree, view.panel.results, |results: &mut Collection| {
            if let Some(shown) = results.model_mut::<Vec<Row>>() {
                shown.extend(rows);
            }
            results.rows_inserted(at, count);
        })?;
        view.show_status(tree)?;
        Ok(true)
    }

    /// Shows what the search did once it ended, and returns whether it was
    /// the current one: `false` for a search a newer one replaced.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn finish_search(
        &mut self,
        tree: &mut Tree,
        done: &SearchDone,
    ) -> Result<bool, EditorError> {
        let view = &mut self.search;
        if !view.search.finish(done) {
            return Ok(false);
        }
        view.state = State::Done {
            summary: done.summary(),
            problems: done.problems().len(),
        };
        view.show_status(tree)?;
        Ok(true)
    }

    /// Stops waiting for the search `search`, whose job panicked, which
    /// is a bug: if it is the current one, the status says it failed.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn forget_search(&mut self, tree: &mut Tree, search: SearchId) -> Result<(), EditorError> {
        let view = &mut self.search;
        if view.search.current() == Some(search) && view.search.is_running() {
            view.search.stop();
            view.state = State::Failed;
            view.show_status(tree)?;
        }
        Ok(())
    }

    /// Shows the Search view, its field focused and its text selected, so
    /// that the user types over it: Search: Find in Files (Ctrl+Shift+F).
    /// From an editor, its selection, or the word at its caret, becomes
    /// the query, as find's does, and a search of it is due at `now`.
    pub(super) fn find_in_files(
        &mut self,
        tree: &mut Tree,
        now: Instant,
    ) -> Result<(), EditorError> {
        let seed = match self.focused(tree) {
            Some(at) => self.editor(at).editor.find_seed(tree)?,
            None => None,
        };
        self.shell.run(
            tree,
            crate::shell::Command::Show(crate::shell::View::Search),
        )?;
        // Shown first: a hidden node takes no focus.
        self.refresh(tree)?;
        if self.explorer.files().is_none() {
            return Ok(());
        }
        let view = &mut self.search;
        let field = view.panel.field;
        if let Some(seed) = seed
            && view.query.text != seed
        {
            view.query.text = seed;
            view.changed(now);
            widgets::update(tree, field, |input: &mut TextInput| {
                input.set_text(&view.query.text);
            })?;
        }
        widgets::update(tree, field, TextInput::select_all)?;
        if tree.inert(field) == Some(false) {
            tree.set_focus(field, true)?;
        }
        Ok(())
    }

    /// Turns `toggle` of the Search view's query on or off, as its chip
    /// shows, with a search due at `now`: Alt+C, Alt+W and Alt+R while
    /// focus is in the view.
    pub(super) fn flip_search(
        &mut self,
        tree: &mut Tree,
        toggle: Toggle,
        now: Instant,
    ) -> Result<(), EditorError> {
        let view = &mut self.search;
        let on = !view.toggle(toggle);
        view.set_toggle(toggle, on, now);
        widgets::update(tree, view.panel.chip(toggle), |chip: &mut Chip| {
            chip.set_selected(on);
        })?;
        Ok(())
    }

    /// Acts on the Search view's actions among `actions`, from `event`,
    /// `None` for one the tree blocked, at `now`: its field's and chips'
    /// changes, Enter in its field, and its results' rows, a file's
    /// opening or closing and a match's opening, which it asks of the
    /// owner.
    pub(super) fn act_search(
        &mut self,
        tree: &mut Tree,
        actions: &[Action],
        event: Option<&InputEvent>,
        now: Instant,
    ) -> Result<Vec<Request>, EditorError> {
        let panel = self.search.panel;
        for &action in actions {
            let node = action.node;
            match action.kind {
                ActionKind::Change if node == panel.field => {
                    let text = tree
                        .widget::<TextInput>(panel.field)
                        .map(|field| field.text().to_owned())
                        .unwrap_or_default();
                    let view = &mut self.search;
                    if view.query.text != text {
                        view.query.text = text;
                        view.changed(now + SEARCH_DELAY);
                    }
                }
                ActionKind::Change => {
                    if let Some(toggle) = Toggle::ALL
                        .into_iter()
                        .find(|&toggle| panel.chip(toggle) == node)
                    {
                        let on = tree.widget::<Chip>(node).is_some_and(Chip::is_selected);
                        self.search.set_toggle(toggle, on, now);
                    }
                }
                ActionKind::Submit if node == panel.field => self.search.changed(now),
                _ => {}
            }
        }
        self.act_results(tree, actions, event)
    }

    /// Acts on the results' actions among `actions`, from `event`: opens or
    /// closes the selected file's matches, or asks to open the selected
    /// match's file, its match selected once it shows.
    fn act_results(
        &mut self,
        tree: &mut Tree,
        actions: &[Action],
        event: Option<&InputEvent>,
    ) -> Result<Vec<Request>, EditorError> {
        let node = self.search.panel.results;
        let expand = emitted(actions, node, ActionKind::Expand);
        let collapse = emitted(actions, node, ActionKind::Collapse);
        let activate =
            emitted(actions, node, ActionKind::Activate) || pressed_row(tree, node, event);
        let Some((row, place)) = selected_row(tree, node)
            .and_then(|row| Some((row, self.search.rows.get(row).copied()?)))
        else {
            return Ok(Vec::new());
        };
        match place {
            Place::File(file) => {
                let view = &mut self.search;
                let expanded = !view.collapsed.contains(&file);
                // As the explorer opens and closes a folder.
                let open = expand || (activate && !collapse && !expanded);
                let close = collapse || (activate && !expand && expanded);
                if open && !expanded {
                    view.set_expanded(tree, file, row, true)?;
                } else if close && expanded {
                    view.set_expanded(tree, file, row, false)?;
                }
                Ok(Vec::new())
            }
            Place::Match(file, index) if activate => {
                let Some(root) = self.explorer.files().map(|files| files.folder().root()) else {
                    return Ok(Vec::new());
                };
                let hits = &self.search.files[file];
                let found = &hits.matches[index];
                let path = root.join(&hits.path);
                self.reveal = Some(Reveal::Open {
                    path: path.clone(),
                    range: found.range.clone(),
                    line: found.line,
                });
                Ok(vec![Request::Open(path)])
            }
            Place::Match(..) => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_shows_its_line_number_and_its_line_trimmed() {
        let (label, matched) = match_label("\t    let cat = 1;", &(9..12), 41);
        assert_eq!(label, "42: let cat = 1;");
        assert_eq!(&label[matched], "cat");
        // A tab inside the line is a space, and the range still fits.
        let (label, matched) = match_label("a\tcat", &(2..5), 9_999);
        assert_eq!(label, "10,000: a cat");
        assert_eq!(&label[matched], "cat");
        // A match in the white space left out is cut to what shows.
        let (label, matched) = match_label("    x", &(2..5), 0);
        assert_eq!(label, "1: x");
        assert_eq!(&label[matched], "x");
    }

    #[test]
    fn the_status_counts_results_and_files_as_prose_does() {
        assert_eq!(results(1, 1, false), "1 result in 1 file");
        assert_eq!(results(2, 1, false), "2 results in 1 file");
        assert_eq!(results(12_345, 40, false), "12,345 results in 40 files");
        assert_eq!(results(10_000, 3, true), "10,000+ results in 3 files");
        assert_eq!(results(1, 1, true), "1+ results in 1 file");
    }
}
