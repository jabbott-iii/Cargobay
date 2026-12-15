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

//! The find widget of each editor group (M4.16, ADR-0088): its panel, what
//! it remembers, and the workbench's methods that run it. Specification:
//! `docs/subsystems/editor.md` → "Find and replace".
//!
//! A group's panel is built the first time it opens, as a modeless `ui`
//! overlay beside the vertical scrollbar of the editor the group shows, at
//! its top, so that it floats over the text at the group's top right and
//! the text does not move. It is hidden while closed or while the group
//! shows no editor, and follows the group's editor, its query kept, when
//! the group shows another or is built again. A modal dialog makes it
//! inert with the rest of the window.

use std::fmt;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use cargobay_core::input::{InputEvent, Modifiers, TextLength};
use cargobay_ui::a11y::{Role, Semantics};
use cargobay_ui::input::{Action, ActionKind};
use cargobay_ui::layout::{Align, Axis, Insets, Length, Style};
use cargobay_ui::metrics::TextMetrics;
use cargobay_ui::overlay::{Anchor, OverlayKind, Side};
use cargobay_ui::theme::Token;
use cargobay_ui::widgets::{self, Button, ButtonKind, ButtonSize, Chip, Control, PATH, TextInput};
use cargobay_ui::{Node, NodeId, Tree, UiError};
use cargobay_workspace::WorkspaceError;
use cargobay_workspace::buffers::{Buffers, Version};
use cargobay_workspace::search::{Pattern, Query};

use crate::EditorError;
use crate::find::{self, FindDone, FindJob, JobId, ReplaceDone, ReplaceJob, Replacement, count};
use crate::shell::parts::{Edges, Label, Surface, set_label};

use super::{At, FindCommand, Request, Workbench, groups, refused_or};

/// The space inside the panel's edges, and between its rows and controls.
pub const FIND_PADDING: f32 = 8.0;

/// What the count says while the regular expression is refused.
pub const INVALID_PATTERN: &str = "Invalid pattern";

/// The panel's hairlines: on every edge.
const ALL_EDGES: Edges = Edges {
    top: true,
    right: true,
    bottom: true,
    left: true,
};

/// The nodes of a group's find widget, for an owner or a test to reach
/// its controls ([`Workbench::find_widget`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FindWidget {
    /// The panel: the overlay's root, a group named `Find`.
    pub root: NodeId,
    /// The field of the text to find.
    pub field: NodeId,
    /// The match case toggle, a chip.
    pub match_case: NodeId,
    /// The whole word toggle, a chip.
    pub whole_word: NodeId,
    /// The regular expression toggle, a chip.
    pub regex: NodeId,
    /// The replace row, hidden unless the widget replaces.
    pub replace_row: NodeId,
    /// The field of the replacement.
    pub replace_field: NodeId,
    /// The **Replace** button: replaces the selected match.
    pub replace: NodeId,
    /// The **Replace all** button.
    pub replace_all: NodeId,
    /// The count of the matches.
    pub count: NodeId,
    /// The **Previous** button.
    pub previous: NodeId,
    /// The **Next** button.
    pub next: NodeId,
    /// The **Close** button.
    pub close: NodeId,
}

impl FindWidget {
    /// Opens the panel, hidden, as a modeless overlay beside `scroll_bar`,
    /// an editor's vertical scrollbar.
    fn open(tree: &mut Tree, scroll_bar: NodeId) -> Result<Self, UiError> {
        let root = tree.open_overlay(
            Node::new(
                Style::column()
                    .padding(Insets::all(FIND_PADDING))
                    .gap(FIND_PADDING)
                    .hidden(),
            )
            .with_semantics(Semantics::new(Role::Group, "Find"))
            .with_widget(Surface {
                fill: Some(Token::PanelSolid),
                edges: ALL_EDGES,
            }),
            OverlayKind::Modeless,
            anchor(scroll_bar),
        )?;
        match Self::build(tree, root) {
            Ok(widget) => Ok(widget),
            Err(error) => {
                // Just opened, and an overlay's root, so it can be closed.
                let _ = tree.close_overlay(root);
                Err(error)
            }
        }
    }

    /// Builds the panel's rows under `root`.
    fn build(tree: &mut Tree, root: NodeId) -> Result<Self, UiError> {
        let row = |hidden: bool| {
            let style = Style::row()
                .width(Length::Fill(1.0))
                .gap(FIND_PADDING)
                .align(Align::Start, Align::Center);
            Node::new(Style { hidden, ..style })
        };
        let find = tree.insert(root, row(false))?;
        let field = tree.insert(find, TextInput::new("Find").placeholder("Find").node())?;
        let match_case = tree.insert(find, Chip::new("Case").node())?;
        let whole_word = tree.insert(find, Chip::new("Word").node())?;
        let regex = tree.insert(find, Chip::new("Regex").node())?;
        let replace_row = tree.insert(root, row(true))?;
        let replace_field = tree.insert(
            replace_row,
            TextInput::new("Replace").placeholder("Replace").node(),
        )?;
        let small = |label: &str, kind| Button::new(label, kind).size(ButtonSize::Small).node();
        let replace = tree.insert(replace_row, small("Replace", ButtonKind::Slate))?;
        let replace_all = tree.insert(replace_row, small("Replace all", ButtonKind::Slate))?;
        let status = tree.insert(root, row(false))?;
        let none = count(None, 0, false);
        let count = tree.insert(
            status,
            Node::new(Style::default().width(Length::Fill(1.0)))
                .with_semantics(count_semantics(&none))
                .with_widget(Label::new(none, PATH, Token::Text2)),
        )?;
        let previous = tree.insert(status, small("Previous", ButtonKind::Ghost))?;
        let next = tree.insert(status, small("Next", ButtonKind::Ghost))?;
        let close = tree.insert(status, small("Close", ButtonKind::Ghost))?;
        Ok(Self {
            root,
            field,
            match_case,
            whole_word,
            regex,
            replace_row,
            replace_field,
            replace,
            replace_all,
            count,
            previous,
            next,
            close,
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
}

/// What the count tells assistive technology: a status named `Matches`
/// whose value is what it says.
fn count_semantics(text: &str) -> Semantics {
    Semantics::new(Role::Status, "Matches").with_value(text)
}

/// Where the panel goes: left of the editor's vertical scrollbar, their
/// tops together.
const fn anchor(scroll_bar: NodeId) -> Anchor {
    Anchor::node(scroll_bar, Side::Left, Align::Start, 0.0)
}

/// One of the query's three toggles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Toggle {
    MatchCase,
    WholeWord,
    Regex,
}

/// What a search was made for: the editor (its serial number and its
/// text's node, which a view built again changes), the buffer's version,
/// and the query's revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Made {
    serial: u64,
    text: NodeId,
    version: Version,
    query: u64,
}

/// The search asked for last: what it was made for, and its job and the
/// job's stop, unless no job was needed (an empty or refused query) or it
/// is done.
#[derive(Debug)]
struct Asked {
    made: Made,
    job: Option<(JobId, Arc<AtomicBool>)>,
}

/// When opening find takes its query from the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seed {
    /// Whenever the editor has a selection, or a word at its caret.
    Always,
    /// Only while the query is empty.
    IfEmpty,
}

/// What to select when the next matches come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    /// The first match at or after the selection's start: after the query
    /// changed, the widget opened or a match was replaced.
    Nearest,
    /// Nothing: after an edit, or another editor shown.
    Keep,
}

/// Which replacement a job makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Replacing {
    /// The selected match: the caret goes after the new text.
    One,
    /// Every match found: the selection moves through the edit.
    All,
}

/// A group's find widget: its panel once built, its query, its
/// replacement, and its searches.
pub(super) struct Find {
    widget: Option<FindWidget>,
    open: bool,
    /// Whether the replace row shows.
    replacing: bool,
    query: Query,
    /// Raised each time the query changes.
    revision: u64,
    /// The pattern compiled for a revision of the query, `None` if refused.
    pattern: Option<(u64, Option<Arc<Pattern>>)>,
    replacement: String,
    asked: Option<Asked>,
    /// What the matches the view paints were made for, and whether there
    /// were more.
    found: Option<(Made, bool)>,
    pick: Pick,
    /// The replacement running: its job, what it makes, and its stop.
    replace_job: Option<(JobId, Replacing, Arc<AtomicBool>)>,
    /// The serial number of the editor whose view may paint matches.
    painted: Option<u64>,
}

impl Default for Find {
    fn default() -> Self {
        Self {
            widget: None,
            open: false,
            replacing: false,
            query: Query::default(),
            revision: 0,
            pattern: None,
            replacement: String::new(),
            asked: None,
            found: None,
            pick: Pick::Nearest,
            replace_job: None,
            painted: None,
        }
    }
}

/// Shows its state, never the query's text or the replacement, which
/// show as their lengths.
impl fmt::Debug for Find {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Find")
            .field("widget", &self.widget)
            .field("open", &self.open)
            .field("replacing", &self.replacing)
            .field("query", &TextLength(&self.query.text))
            .field("match_case", &self.query.match_case)
            .field("whole_word", &self.query.whole_word)
            .field("regex", &self.query.regex)
            .field("revision", &self.revision)
            .field("replacement", &TextLength(&self.replacement))
            .field("asked", &self.asked.as_ref().map(|asked| asked.made))
            .field("found", &self.found)
            .field("pick", &self.pick)
            .field("painted", &self.painted)
            .finish_non_exhaustive()
    }
}

impl Find {
    /// The widget's panel, if built.
    pub(super) const fn widget(&self) -> Option<FindWidget> {
        self.widget
    }

    /// Whether it is open.
    pub(super) const fn is_open(&self) -> bool {
        self.open
    }

    /// Stops its jobs.
    fn stop(&mut self) {
        if let Some(Asked {
            job: Some((_, stop)),
            ..
        }) = self.asked.take()
        {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some((_, _, stop)) = self.replace_job.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Stops its jobs and closes its panel, for a group that is gone.
    pub(super) fn dispose(mut self, tree: &mut Tree) -> Result<(), UiError> {
        self.stop();
        if let Some(widget) = self.widget
            && tree.contains(widget.root)
        {
            tree.close_overlay(widget.root)?;
        }
        Ok(())
    }

    /// The query changed: a search is due, which selects the nearest match.
    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.pick = Pick::Nearest;
    }

    /// The pattern for the query, compiled once a revision; `None` if the
    /// regular expression is refused.
    fn pattern(&mut self) -> Option<Arc<Pattern>> {
        match &self.pattern {
            Some((revision, pattern)) if *revision == self.revision => pattern.clone(),
            _ => {
                let pattern = self.query.compile().ok().map(Arc::new);
                self.pattern = Some((self.revision, pattern.clone()));
                pattern
            }
        }
    }

    /// Whether the regular expression of the query's revision was refused,
    /// as far as it was compiled.
    fn refused(&self) -> bool {
        matches!(&self.pattern, Some((revision, None)) if *revision == self.revision)
    }

    /// Whether `toggle` is on.
    const fn toggle(&self, toggle: Toggle) -> bool {
        match toggle {
            Toggle::MatchCase => self.query.match_case,
            Toggle::WholeWord => self.query.whole_word,
            Toggle::Regex => self.query.regex,
        }
    }

    /// Turns `toggle` on or off.
    fn set_toggle(&mut self, toggle: Toggle, on: bool) {
        if self.toggle(toggle) == on {
            return;
        }
        match toggle {
            Toggle::MatchCase => self.query.match_case = on,
            Toggle::WholeWord => self.query.whole_word = on,
            Toggle::Regex => self.query.regex = on,
        }
        self.changed();
    }
}

impl Workbench {
    /// The find widget of group `group`, once it has opened.
    pub fn find_widget(&self, group: usize) -> Option<FindWidget> {
        self.groups.get(group).and_then(|g| g.find.widget())
    }

    /// Whether group `group`'s find widget is open.
    pub fn find_open(&self, group: usize) -> bool {
        self.groups.get(group).is_some_and(|g| g.find.is_open())
    }

    /// Runs `command` on the find widget of the group focus is in, or else
    /// of the active group (M4.16), measuring with `metrics`, and returns
    /// what it asks of the owner: for [`FindCommand::Replace`] and
    /// [`FindCommand::ReplaceAll`], [`Request::Replace`] with the job, when
    /// there is something to replace. A search the command makes due comes
    /// from [`searches`](Self::searches).
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench, and
    /// [`EditorError::Workspace`] with [`WorkspaceError::NoBuffer`] if an
    /// editor's buffer was closed while the editor was open.
    pub fn run_find(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        command: FindCommand,
        metrics: &dyn TextMetrics,
    ) -> Result<Option<Request>, EditorError> {
        let group = self.find_group(tree);
        // From the editor, its selection is what to find; from the widget,
        // the query stays.
        let seed = if self.focused(tree).is_some() {
            Seed::Always
        } else {
            Seed::IfEmpty
        };
        match command {
            FindCommand::Open => self.open_find(tree, group, false, seed)?,
            FindCommand::OpenReplace => self.open_find(tree, group, true, seed)?,
            FindCommand::Next | FindCommand::Previous => {
                if self.groups[group].find.open {
                    self.step(tree, group, command == FindCommand::Next, metrics)?;
                } else {
                    self.open_find(tree, group, false, Seed::IfEmpty)?;
                }
            }
            FindCommand::ToggleMatchCase => self.flip(tree, group, Toggle::MatchCase)?,
            FindCommand::ToggleWholeWord => self.flip(tree, group, Toggle::WholeWord)?,
            FindCommand::ToggleRegex => self.flip(tree, group, Toggle::Regex)?,
            FindCommand::Replace => return self.replace_one(tree, buffers, group, metrics),
            FindCommand::ReplaceAll => return self.replace_all(tree, buffers, group),
        }
        self.sync_find(tree)?;
        Ok(None)
    }

    /// The searches that are due, one for each group whose find widget is
    /// open and whose editor, buffer version or query changed since its
    /// last search: [`Request::Find`], whose job the owner runs on a worker
    /// and gives back to [`finish_find`](Self::finish_find). Each stops the
    /// group's search before it. Call it after each event and each result
    /// given to the workbench; the binary calls it once a turn of its loop.
    /// An empty query, or a regular expression `cargobay-regex` refuses,
    /// asks for no search and clears the matches.
    ///
    /// # Errors
    ///
    /// As for [`run_find`](Self::run_find).
    pub fn searches(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
    ) -> Result<Vec<Request>, EditorError> {
        let mut requests = Vec::new();
        for group in 0..self.groups.len() {
            let Some(at) = self.shown_at(group) else {
                continue;
            };
            let slot = self.editor(at);
            let (serial, id, view) = (slot.serial, slot.editor.buffer(), slot.editor.view());
            let buffer = buffers.get(id).ok_or(WorkspaceError::NoBuffer { id })?;
            let find = &mut self.groups[group].find;
            if !find.open {
                continue;
            }
            let made = Made {
                serial,
                text: view.text_node(),
                version: buffer.version(),
                query: find.revision,
            };
            if find.asked.as_ref().map(|asked| asked.made) == Some(made) {
                continue;
            }
            if let Some(Asked {
                job: Some((_, stop)),
                ..
            }) = find.asked.take()
            {
                stop.store(true, Ordering::Relaxed);
            }
            let pattern = if find.query.text.is_empty() {
                None
            } else {
                find.pattern()
            };
            let Some(pattern) = pattern else {
                find.asked = Some(Asked { made, job: None });
                find.found = Some((made, false));
                find.painted = Some(serial);
                view.set_highlights(tree, Vec::new())?;
                continue;
            };
            let stop = Arc::new(AtomicBool::new(false));
            let job_id = JobId::new(self.next_job);
            self.next_job = self.next_job.wrapping_add(1);
            let find = &mut self.groups[group].find;
            find.asked = Some(Asked {
                made,
                job: Some((job_id, Arc::clone(&stop))),
            });
            requests.push(Request::Find(FindJob::new(
                job_id,
                (id, made.version),
                buffer.text().clone(),
                pattern,
                stop,
            )));
        }
        self.sync_find(tree)?;
        Ok(requests)
    }

    /// Shows what a search found, and returns whether it was used: `false`
    /// for a search the group no longer waits for, as a newer one replaced
    /// it, the widget closed, or the group shows another editor, and for a
    /// version of the buffer that is gone. Its matches are painted, and
    /// after the query changed or the widget opened, the first at or after
    /// the selection's start, or else the first, is selected and scrolled
    /// into view, measuring with `metrics`.
    ///
    /// # Errors
    ///
    /// As for [`run_find`](Self::run_find).
    pub fn finish_find(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        done: FindDone,
        metrics: &dyn TextMetrics,
    ) -> Result<bool, EditorError> {
        let waiting = self.groups.iter().position(|group| {
            matches!(
                &group.find.asked,
                Some(Asked { job: Some((id, _)), .. }) if *id == done.id()
            )
        });
        let Some(group) = waiting else {
            return Ok(false);
        };
        let Some(at) = self.shown_at(group) else {
            return Ok(false);
        };
        let slot = self.editor(at);
        let (serial, id, view) = (slot.serial, slot.editor.buffer(), slot.editor.view());
        let buffer = buffers.get(id).ok_or(WorkspaceError::NoBuffer { id })?;
        let find = &self.groups[group].find;
        let current = Made {
            serial,
            text: view.text_node(),
            version: buffer.version(),
            query: find.revision,
        };
        let fresh = find.open
            && id == done.buffer()
            && buffer.version() == done.version()
            && find.asked.as_ref().map(|asked| asked.made) == Some(current);
        if !fresh {
            return Ok(false);
        }
        let more = done.is_cut_short();
        let matches = done.into_matches();
        view.set_highlights(tree, matches)?;
        let find = &mut self.groups[group].find;
        if let Some(asked) = &mut find.asked {
            asked.job = None;
        }
        find.found = Some((current, more));
        find.painted = Some(serial);
        let pick = std::mem::replace(&mut find.pick, Pick::Keep);
        if pick == Pick::Nearest {
            let from = self.editor(at).editor.selection(tree)?.primary().start();
            let matches = view.highlights(tree)?;
            if let Some(found) = find::nearest(matches, from).map(|index| matches[index].clone()) {
                self.groups[at.group].slots[at.slot]
                    .editor
                    .select_found(tree, found, metrics)?;
            }
        }
        self.sync_find(tree)?;
        Ok(true)
    }

    /// Applies what a replacement made, as one undo step, at `now`,
    /// measuring with `metrics`, and returns whether it was used: `false`
    /// for one the group no longer waits for, one that was stopped, and
    /// one for a version of the buffer that is gone, as when the text was
    /// edited while it ran. Replacing the selected match leaves the caret
    /// after the new text, and the search that comes next selects the
    /// match after it; replacing all of them moves the selection through
    /// the edit. Every other editor of the buffer follows the edit.
    ///
    /// # Errors
    ///
    /// As for [`run_find`](Self::run_find). A read-only buffer refuses the
    /// edit, which is no error: nothing changes.
    pub fn finish_replace(
        &mut self,
        tree: &mut Tree,
        buffers: &mut Buffers,
        done: ReplaceDone,
        now: Instant,
        metrics: &dyn TextMetrics,
    ) -> Result<bool, EditorError> {
        let waiting = self.groups.iter().position(
            |group| matches!(&group.find.replace_job, Some((id, _, _)) if *id == done.id()),
        );
        let Some(group) = waiting else {
            return Ok(false);
        };
        let replacing = self.groups[group]
            .find
            .replace_job
            .take()
            .map(|(_, replacing, _)| replacing);
        let Some(at) = self.shown_at(group) else {
            return Ok(false);
        };
        let id = self.editor(at).editor.buffer();
        let buffer = buffers.get_mut(id).ok_or(WorkspaceError::NoBuffer { id })?;
        if !self.groups[group].find.open
            || done.is_stopped()
            || id != done.buffer()
            || buffer.version() != done.version()
        {
            return Ok(false);
        }
        let one = replacing == Some(Replacing::One);
        let slot = &mut self.groups[at.group].slots[at.slot];
        let outcome =
            refused_or(
                slot.editor
                    .replace(tree, buffer, done.into_edits(), one, now, metrics),
            )?;
        let changed = !outcome.changes.is_empty();
        if changed {
            self.groups[group].find.pick = if one { Pick::Nearest } else { Pick::Keep };
        }
        let mut requests = Vec::new();
        self.after(tree, buffers, at, outcome, &mut requests)?;
        self.sync_find(tree)?;
        Ok(changed)
    }

    /// Stops waiting for the find job `id`, a search or a replacement that
    /// will send nothing back, as it panicked. A search is not asked again
    /// until the editor, its text or the query changes, and the group can
    /// replace again.
    pub fn forget_job(&mut self, id: JobId) {
        for group in &mut self.groups {
            let find = &mut group.find;
            if let Some(asked) = &mut find.asked
                && asked.job.as_ref().is_some_and(|(job, _)| *job == id)
            {
                asked.job = None;
            }
            if find
                .replace_job
                .as_ref()
                .is_some_and(|(job, _, _)| *job == id)
            {
                find.replace_job = None;
            }
        }
    }

    /// Acts on the find widgets' actions among `actions`, from `event`, and
    /// returns what they ask of the owner.
    pub(super) fn act_find(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        actions: &[Action],
        event: &InputEvent,
        metrics: &dyn TextMetrics,
    ) -> Result<Vec<Request>, EditorError> {
        let mut requests = Vec::new();
        let shift = matches!(
            event,
            InputEvent::KeyDown { modifiers, .. } if modifiers.contains(Modifiers::SHIFT)
        );
        for &action in actions {
            let Some((group, widget)) = self.groups.iter().enumerate().find_map(|(group, g)| {
                g.find
                    .widget()
                    .filter(|widget| holds(widget, action.node))
                    .map(|widget| (group, widget))
            }) else {
                continue;
            };
            let node = action.node;
            match action.kind {
                ActionKind::Change if node == widget.field => {
                    let text = field_text(tree, widget.field);
                    let find = &mut self.groups[group].find;
                    if find.query.text != text {
                        find.query.text = text;
                        find.changed();
                    }
                }
                ActionKind::Change if node == widget.replace_field => {
                    self.groups[group].find.replacement = field_text(tree, widget.replace_field);
                }
                ActionKind::Change => {
                    let toggle = [Toggle::MatchCase, Toggle::WholeWord, Toggle::Regex]
                        .into_iter()
                        .find(|&toggle| widget.chip(toggle) == node);
                    if let Some(toggle) = toggle {
                        let on = tree.widget::<Chip>(node).is_some_and(Chip::is_selected);
                        self.groups[group].find.set_toggle(toggle, on);
                    }
                }
                ActionKind::Submit if node == widget.field => {
                    self.step(tree, group, !shift, metrics)?;
                }
                ActionKind::Submit if node == widget.replace_field => {
                    requests.extend(self.replace_one(tree, buffers, group, metrics)?);
                }
                ActionKind::Dismiss => self.close_find(tree, group, true)?,
                ActionKind::Activate if node == widget.close => {
                    self.close_find(tree, group, true)?;
                }
                ActionKind::Activate if node == widget.previous || node == widget.next => {
                    self.step(tree, group, node == widget.next, metrics)?;
                }
                ActionKind::Activate if node == widget.replace => {
                    requests.extend(self.replace_one(tree, buffers, group, metrics)?);
                }
                ActionKind::Activate if node == widget.replace_all => {
                    requests.extend(self.replace_all(tree, buffers, group)?);
                }
                _ => {}
            }
        }
        if !requests.is_empty() || !actions.is_empty() {
            self.sync_find(tree)?;
        }
        Ok(requests)
    }

    /// Closes the find widget of the group whose editor's text has focus,
    /// if it is open, and returns whether it did: Escape in an editor
    /// closes it before it does anything else.
    pub(super) fn cancel_find(&mut self, tree: &mut Tree) -> Result<bool, EditorError> {
        let Some(at) = self.focused(tree) else {
            return Ok(false);
        };
        if !self.groups[at.group].find.open {
            return Ok(false);
        }
        self.close_find(tree, at.group, false)?;
        Ok(true)
    }

    /// The group whose find widget a command acts on: the one focus is
    /// in, its editor or its find widget, or else the active one.
    fn find_group(&self, tree: &Tree) -> usize {
        tree.focused()
            .and_then(|node| self.group_holding(tree, node))
            .unwrap_or(self.active)
    }

    /// The place of the editor group `group` shows, if it has one.
    fn shown_at(&self, group: usize) -> Option<At> {
        let g = self.groups.get(group)?;
        (g.active < g.slots.len()).then_some(At {
            group,
            slot: g.active,
        })
    }

    /// Opens group `group`'s find widget, with its replace row if
    /// `replace`, unless the group shows no editor. Its query becomes the
    /// editor's selection, or the word at its caret ([`Editor::find_seed`]),
    /// as `seed` says; focus goes to its field, or the replacement's for
    /// Ctrl+H with a query, with all of it selected. A widget that was
    /// closed opens without its replace row unless `replace`.
    ///
    /// [`Editor::find_seed`]: crate::edit::Editor::find_seed
    fn open_find(
        &mut self,
        tree: &mut Tree,
        group: usize,
        replace: bool,
        seed: Seed,
    ) -> Result<(), EditorError> {
        let Some(at) = self.shown_at(group) else {
            return Ok(());
        };
        let editor = &self.editor(at).editor;
        let empty = self.groups[group].find.query.text.is_empty();
        let seed = if seed == Seed::Always || empty {
            editor.find_seed(tree)?
        } else {
            None
        };
        let scroll_bar = editor.view().scroll_bar(Axis::Vertical);
        let find = &mut self.groups[group].find;
        let widget = match find.widget {
            Some(widget) => widget,
            None => {
                let widget = FindWidget::open(tree, scroll_bar)?;
                find.widget = Some(widget);
                widget
            }
        };
        if let Some(seed) = seed
            && find.query.text != seed
        {
            find.query.text = seed;
            find.changed();
            widgets::update(tree, widget.field, |field: &mut TextInput| {
                field.set_text(&find.query.text);
            })?;
        }
        if find.open {
            find.replacing |= replace;
        } else {
            find.pick = Pick::Nearest;
            find.replacing = replace;
        }
        find.open = true;
        let target = if replace && !find.query.text.is_empty() {
            widget.replace_field
        } else {
            widget.field
        };
        // Shown first: a hidden node takes no focus.
        self.sync_find(tree)?;
        widgets::update(tree, target, TextInput::select_all)?;
        if tree.inert(target) == Some(false) {
            tree.set_focus(target, true)?;
        }
        Ok(())
    }

    /// Closes group `group`'s find widget: its searches stop, its matches
    /// are no longer painted, and with `refocus` focus goes back to the
    /// editor the group shows.
    fn close_find(
        &mut self,
        tree: &mut Tree,
        group: usize,
        refocus: bool,
    ) -> Result<(), EditorError> {
        let find = &mut self.groups[group].find;
        find.stop();
        find.open = false;
        find.found = None;
        let painted = find.painted.take();
        if let Some(at) = painted.and_then(|serial| self.find(serial)) {
            self.editor(at)
                .editor
                .view()
                .set_highlights(tree, Vec::new())?;
        }
        self.sync_find(tree)?;
        if refocus && let Some(at) = self.shown_at(group) {
            let text = self.editor(at).editor.view().text_node();
            if tree.inert(text) == Some(false) {
                tree.set_focus(text, true)?;
            }
        }
        Ok(())
    }

    /// Turns `toggle` of group `group`'s query on or off, as its chip
    /// shows.
    fn flip(&mut self, tree: &mut Tree, group: usize, toggle: Toggle) -> Result<(), EditorError> {
        let find = &mut self.groups[group].find;
        let on = !find.toggle(toggle);
        find.set_toggle(toggle, on);
        if let Some(widget) = find.widget {
            widgets::update(tree, widget.chip(toggle), |chip: &mut Chip| {
                chip.set_selected(on);
            })?;
        }
        Ok(())
    }

    /// Selects the match after the selection of the editor group `group`
    /// shows, or with `forward` off the one before it, wrapping around,
    /// among the matches its view paints.
    fn step(
        &mut self,
        tree: &mut Tree,
        group: usize,
        forward: bool,
        metrics: &dyn TextMetrics,
    ) -> Result<(), EditorError> {
        let Some(at) = self.shown_at(group) else {
            return Ok(());
        };
        let Some(found) = self.adjacent(tree, at, forward)? else {
            return Ok(());
        };
        self.groups[at.group].slots[at.slot]
            .editor
            .select_found(tree, found, metrics)?;
        Ok(())
    }

    /// The match after the selection of the editor at `at`, or before it,
    /// among those its view paints.
    fn adjacent(
        &self,
        tree: &Tree,
        at: At,
        forward: bool,
    ) -> Result<Option<Range<usize>>, EditorError> {
        let editor = &self.editor(at).editor;
        let matches = editor.view().highlights(tree)?;
        let primary = editor.selection(tree)?.primary();
        let selected = primary.start()..primary.end();
        let index = if forward {
            find::next(matches, &selected)
        } else {
            find::previous(matches, &selected)
        };
        Ok(index.map(|index| matches[index].clone()))
    }

    /// The matches of the editor at `at`, if they are what a search of
    /// its text as it is found with the query as it is.
    fn fresh_matches<'t>(
        &self,
        tree: &'t Tree,
        buffers: &Buffers,
        at: At,
    ) -> Result<Option<&'t [Range<usize>]>, EditorError> {
        let slot = self.editor(at);
        let (id, view) = (slot.editor.buffer(), slot.editor.view());
        let buffer = buffers.get(id).ok_or(WorkspaceError::NoBuffer { id })?;
        let find = &self.groups[at.group].find;
        let current = Made {
            serial: slot.serial,
            text: view.text_node(),
            version: buffer.version(),
            query: find.revision,
        };
        let fresh = find.open
            && find.replace_job.is_none()
            && find.found.is_some_and(|(made, _)| made == current);
        Ok(if fresh {
            Some(view.highlights(tree)?)
        } else {
            None
        })
    }

    /// Replaces the selected match of the editor group `group` shows, if
    /// the selection is one, or else selects the next match.
    fn replace_one(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        group: usize,
        metrics: &dyn TextMetrics,
    ) -> Result<Option<Request>, EditorError> {
        let Some(at) = self.shown_at(group) else {
            return Ok(None);
        };
        let Some(matches) = self.fresh_matches(tree, buffers, at)? else {
            return Ok(None);
        };
        let primary = self.editor(at).editor.selection(tree)?.primary();
        let selected = primary.start()..primary.end();
        let Some(index) = find::current(matches, &selected) else {
            self.step(tree, group, true, metrics)?;
            return Ok(None);
        };
        let found = vec![matches[index].clone()];
        self.replace_job(buffers, at, found, Replacing::One)
    }

    /// Replaces every match the editor group `group` shows has, as one
    /// undo step.
    fn replace_all(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        group: usize,
    ) -> Result<Option<Request>, EditorError> {
        let Some(at) = self.shown_at(group) else {
            return Ok(None);
        };
        let Some(matches) = self.fresh_matches(tree, buffers, at)? else {
            return Ok(None);
        };
        if matches.is_empty() {
            return Ok(None);
        }
        let all = matches.to_vec();
        self.replace_job(buffers, at, all, Replacing::All)
    }

    /// The job replacing `matches` of the editor at `at`'s buffer.
    fn replace_job(
        &mut self,
        buffers: &Buffers,
        at: At,
        matches: Vec<Range<usize>>,
        replacing: Replacing,
    ) -> Result<Option<Request>, EditorError> {
        let id = self.editor(at).editor.buffer();
        let buffer = buffers.get(id).ok_or(WorkspaceError::NoBuffer { id })?;
        let job_id = JobId::new(self.next_job);
        self.next_job = self.next_job.wrapping_add(1);
        let find = &mut self.groups[at.group].find;
        let Some(pattern) = find.pattern() else {
            return Ok(None);
        };
        let replacement = Replacement::new(&find.replacement, &pattern);
        let stop = Arc::new(AtomicBool::new(false));
        find.replace_job = Some((job_id, replacing, Arc::clone(&stop)));
        Ok(Some(Request::Replace(ReplaceJob::new(
            job_id,
            (id, buffer.version()),
            buffer.text().clone(),
            pattern,
            replacement,
            matches,
            stop,
        ))))
    }

    /// Brings the find widgets in step: each shows while open over an
    /// editor, beside the one its group shows, with its replace row if it
    /// replaces, and its count; an editor its group no longer shows stops
    /// painting matches, and the one shown gets a search of its own.
    pub(super) fn sync_find(&mut self, tree: &mut Tree) -> Result<(), EditorError> {
        for group in 0..self.groups.len() {
            let shown = self.shown_at(group);
            let serial = shown.map(|at| self.editor(at).serial);
            let painted = self.groups[group].find.painted;
            if painted.is_some() && painted != serial {
                if let Some(at) = painted.and_then(|serial| self.find(serial)) {
                    self.editor(at)
                        .editor
                        .view()
                        .set_highlights(tree, Vec::new())?;
                }
                let find = &mut self.groups[group].find;
                find.painted = None;
                find.found = None;
                find.pick = Pick::Keep;
            }
            let find = &self.groups[group].find;
            let Some(widget) = find.widget else {
                continue;
            };
            groups::set_hidden(tree, widget.root, !find.open || shown.is_none())?;
            groups::set_hidden(tree, widget.replace_row, !find.replacing)?;
            let Some(at) = shown else {
                continue;
            };
            let view = self.editor(at).editor.view();
            let anchor = anchor(view.scroll_bar(Axis::Vertical));
            if tree.overlay_anchor(widget.root) != Some(anchor) {
                tree.set_overlay_anchor(widget.root, anchor)?;
            }
            if !find.open {
                continue;
            }
            let text = if find.query.text.is_empty() {
                count(None, 0, false)
            } else if find.refused() {
                INVALID_PATTERN.to_owned()
            } else {
                let matches = view.highlights(tree)?;
                let primary = self.editor(at).editor.selection(tree)?.primary();
                let current = find::current(matches, &(primary.start()..primary.end()));
                let more = find.found.is_some_and(|(_, more)| more);
                count(current, matches.len(), more)
            };
            set_label(tree, widget.count, &text);
            let semantics = count_semantics(&text);
            if tree.semantics(widget.count) != Some(&semantics) {
                tree.set_semantics(widget.count, semantics)?;
            }
        }
        Ok(())
    }
}

/// Whether `node` is one of `widget`'s controls.
fn holds(widget: &FindWidget, node: NodeId) -> bool {
    [
        widget.field,
        widget.match_case,
        widget.whole_word,
        widget.regex,
        widget.replace_field,
        widget.replace,
        widget.replace_all,
        widget.previous,
        widget.next,
        widget.close,
    ]
    .contains(&node)
}

/// The text of the field at `id`.
fn field_text(tree: &Tree, id: NodeId) -> String {
    tree.widget::<TextInput>(id)
        .map(|field| field.text().to_owned())
        .unwrap_or_default()
}
