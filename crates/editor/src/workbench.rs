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

//! The workbench: the [`Shell`] with a folder's files, the open editors,
//! editor groups and the dialogs that protect the user (M4.13, ADR-0070,
//! ADR-0077). Specification: `docs/subsystems/editor.md` → "Workbench".
//!
//! New in Cargobay.
//!
//! [`Workbench::new`] builds a shell in a `ui` [`Tree`] and adds to it:
//!
//! - in the side panel's Explorer view, the **open editors**, a list of
//!   every editor by its file's name, under an `OPEN EDITORS` eyebrow,
//!   while any is open; and the **files** of the folder
//!   [`open_folder`](Workbench::open_folder) opened, a tree view under a
//!   `FILES` eyebrow;
//! - in the editor area, the **editor groups**: from one to [`MAX_GROUPS`]
//!   side by side, with a `ui` splitter between each two, each a tab strip
//!   of its editors over the one it shows. The welcome shows in their
//!   place while no editor is open, and each group's **find widget**
//!   (M4.16, ADR-0088);
//! - and the **trust prompt** and the **save question**, modal dialogs.
//!
//! The workbench never waits: what needs the file system comes back to
//! its owner as a [`Request`], and the owner, which keeps the
//! [`Buffers`], runs it on a worker and gives the workbench the result
//! (`AGENTS.md` rule 6).
//!
//! # The explorer
//!
//! The files show as [`FileTree::rows`] gives them: every entry of each
//! folder that is open, folders first, those the ignore files ignore
//! dimmed ([`Row::dimmed`](cargobay_ui::widgets::Row::dimmed)), in every
//! folder and whether or not the folder is trusted, so that no file can
//! hide from a user deciding whether to trust it (ADR-0070). Folders stay
//! closed until opened. Each row shows its entry's name, a name that is
//! not UTF-8 with U+FFFD in place of what is not.
//!
//! Opening a folder (Right, or a press on its chevron) asks for its read,
//! [`Request::ReadDir`], the first time; [`finish_read`] shows what the
//! read found. Enter, or a press on a row, opens a folder or closes it, and
//! asks to open a file, [`Request::Open`]: the owner loads it through its
//! [`Buffers`] and gives the buffer to [`open`]. A symbolic link shows,
//! and is never followed or opened.
//!
//! # Editors and groups
//!
//! Each editor is an [`Editor`] over a buffer of the owner's [`Buffers`],
//! which holds the text and its history (ADR-0077): a command edits the
//! buffer, and every other editor of the buffer follows the edit. A buffer
//! that is read-only ([`ReadOnly`](cargobay_workspace::buffers::ReadOnly):
//! a file past 16 MiB, or one that is not text) refuses every edit, and
//! its editors still move and copy.
//!
//! [`open`] shows a buffer in the active group, the one focus was in last:
//! its editor there if it has one, or a new one after the active tab. A
//! group holds at most [`MAX_TABS`] editors. Ctrl+\\
//! ([`Command::SplitEditor`]) splits the active editor to the right: a new
//! group after the active one, with an editor of the same buffer, its
//! selection and its scroll, up to [`MAX_GROUPS`]. Ctrl+1 to Ctrl+4 focus
//! the editor the first to the fourth group shows. A press on a tab shows
//! its editor and focuses it; Left, Right, Home and End on a group's tab
//! strip show the tab they move to, and leave focus on the strip, and
//! Delete closes its tab. Each time their number changes, the groups share
//! the editor area again: each splitter gives the group before it an equal
//! share of the space left (a quarter of four, a third of three, a half of
//! two), so that each divider's width comes out of the groups after it.
//! Closing a tab closes its editor, and closing a group's last one closes
//! the group, unless it is the only one. When the last editor of a buffer
//! closes, the buffer closes too, unless it has changes that are not saved,
//! a save running or a question asked: those the owner keeps (M4.3).
//!
//! [`restore`] lays out a [`Session`]'s groups side by side, in the order
//! [`Session::groups`] gives, whatever their splits: a stacked split's
//! groups too. Groups past the fourth give their editors to the fourth.
//! Each group keeps at most [`MAX_TABS`] editors.
//!
//! While a modal is open, such as a dialog, a file that opens or a group
//! that splits shows its editor but leaves focus where the modal has it.
//!
//! # Events
//!
//! [`handle`] gives each input event to the tree, as [`Shell::handle`]
//! does; then the editors take what is theirs (typing, presses and drags
//! on their text); then the workbench acts on its widgets' actions (tabs,
//! the explorer, the dialogs) and the shell on its own. A key no widget
//! handled and no modal blocked goes to the keymap: the shell runs its own
//! commands, the workbench its [`Command`]s, and the editor whose text has
//! focus the editing commands, as does the palette, which lists every
//! command. A Tab going down while an editor's text has focus is the
//! editor's (it indents), as [`Editor::handle`] keeps it.
//!
//! # The dialogs
//!
//! [`ask_trust`] opens the **trust prompt** for a folder, with what
//! [`trust::check`](cargobay_workspace::trust::check) found (ADR-0070,
//! ADR-0078). It says that trusting a folder trusts every folder inside
//! it. A folder that is never trusted (the root folder, the home folder or
//! one holding it) gets the reason and a single **Close** button; any
//! other gets each warning, as [`Warning`]'s `Display` gives it, and
//! **Don't trust** and **Trust**. Both say what the check does not see
//! ([`TRUST_LIMITS`], [`TRUST_SERVERS`] and [`TRUST_ACLS`], ADR-0078).
//!
//! [`ask_save`] opens the **save question** for a [`SaveQuestion`] that a
//! save asked (ADR-0068, ADR-0070), with its three answers: **In place**
//! ([`SaveQuestion::write_in_place`]), **New file**
//! ([`SaveQuestion::save_as_new_file`]) and **Cancel**.
//!
//! # Find and replace
//!
//! Each group has a find widget, [`FindWidget`], built the first time it
//! opens, a panel floating at the top right of the editor the group
//! shows: the query's field and its three toggles, match case, whole
//! word and regular expression; the replacement's field, **Replace** and
//! **Replace all**, shown once opened for replacing; and the count,
//! **Previous**, **Next** and **Close**. Its [`FindCommand`]s open it
//! (Ctrl+F, Ctrl+H with replace), step through the matches (F3,
//! Shift+F3), turn the toggles on and off, and replace. Every search runs
//! on a worker (ADR-0088): after each event the owner asks [`searches`]
//! for a [`Request::Find`] of each open widget whose editor, buffer version
//! or query changed, and gives what the job found to [`finish_find`],
//! which drops a result for a job it no longer waits for or for an older
//! version of the buffer. The editor paints every match, and the current
//! match is its selection. A replacement is a [`Request::Replace`] the
//! same way, applied by [`finish_replace`] as one undo step only at the
//! version it was made for. [`forget_job`] stops waiting for a job that
//! panicked.
//!
//! A path or a warning shows each character that shows nothing or
//! changes how the text around it reads, such as a bidirectional
//! override, as U+FFFD, as the explorer does, so that a folder's name
//! cannot pass for another's; one longer than [`MAX_PARAGRAPH_LINES`]
//! lines ends in an ellipsis.
//!
//! Each dialog leaves focus on itself, so that Enter or Space alone
//! answers nothing. Its buttons that act, **Trust**, **In place** and
//! **New file**, open disabled, so that keys typed ahead of it, such as
//! Tab, Tab and Space, can only decline or cancel it: they are enabled
//! once [`DIALOG_DELAY`] has passed and no key is held, a key held when
//! the dialog opened or pressed since counting until it comes up, and the
//! window's loss of focus forgetting them (ADR-0079).
//! [`next_deadline`] gives the main loop the delay's end, and [`update`]
//! and [`handle`] enable the buttons. Escape declines or cancels. The
//! answer comes back to the owner as a [`Request`]: [`Request::Trust`] or
//! [`Request::Save`].
//!
//! [`finish_read`]: Workbench::finish_read
//! [`searches`]: Workbench::searches
//! [`finish_find`]: Workbench::finish_find
//! [`finish_replace`]: Workbench::finish_replace
//! [`forget_job`]: Workbench::forget_job
//! [`open`]: Workbench::open
//! [`restore`]: Workbench::restore
//! [`handle`]: Workbench::handle
//! [`next_deadline`]: Workbench::next_deadline
//! [`update`]: Workbench::update
//! [`ask_trust`]: Workbench::ask_trust
//! [`ask_save`]: Workbench::ask_save
//! [`Warning`]: cargobay_workspace::trust::Warning
//! [`MAX_TABS`]: cargobay_ui::widgets::MAX_TABS

mod dialogs;
mod explorer;
mod find_widget;
mod finder;
mod groups;
mod search_view;

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cargobay_core::input::{InputEvent, Key};
use cargobay_text::{ChangeSet, Cursor, Selection};
use cargobay_ui::input::{Action, ActionKind, Response};
use cargobay_ui::metrics::TextMetrics;
use cargobay_ui::widgets::{self, Collection, MAX_TABS, Tab, TabStrip, Toast, ToastKind};
use cargobay_ui::{NodeId, Tree, UiError};
use cargobay_workspace::WorkspaceError;
use cargobay_workspace::buffers::{BufferId, Buffers, SaveMode, SaveQuestion};
use cargobay_workspace::files::{FileTree, IndexJob, RankJob, ReadDirDone, ReadDirJob};
use cargobay_workspace::folder::Folder;
use cargobay_workspace::search::SearchJob;
use cargobay_workspace::session::{self, EditorState, Layout, Pane, Scroll, Session, Split};
use cargobay_workspace::trust::Verdict;

use crate::EditorError;
use crate::command::Registry;
use crate::edit::{self, Editor, INDENT_SPACES, Kept, MAX_TAB_SIZE, Outcome};
use crate::find::{FindJob, ReplaceJob};
use crate::shell::{Area, Flow, Panels, Shell, View};
use crate::view::ScrollPosition;

use dialogs::Dialog;
use explorer::Explorer;
use finder::FinderPalette;
use groups::{Group, GroupPlan, Slot};
use search_view::{SearchView, Toggle};

pub use find_widget::{FIND_PADDING, FindWidget, INVALID_PATTERN};
pub use finder::{
    FILES_UNREAD, FINDER_NAME, FINDER_PLACEHOLDER, NO_FILES, NO_FOLDER_FILES, READING_FILES,
};
pub use search_view::{NO_RESULTS, SEARCH_DELAY, SEARCH_FAILED, SEARCHING, SearchPanel};

/// The most editor groups side by side.
pub const MAX_GROUPS: usize = 4;

/// The trust prompt's title.
pub const TRUST_TITLE: &str = "Trust this folder?";

/// The trust prompt's text for a folder that may be trusted: a dialog's
/// lines are cut to its width, so they are short.
pub const TRUST_TEXT: &str = "Trusting a folder trusts every folder\n\
                              inside it, and lets their code run:\n\
                              tasks, build scripts and plugins.";

/// The trust prompt's text for a folder that is never trusted.
pub const REFUSED_TEXT: &str = "Trusting a folder trusts every folder\n\
                                inside it, so Cargobay never trusts\n\
                                this one. It opens untrusted.";

/// What the trust prompt says when the check found nothing to warn about.
pub const NO_WARNINGS: &str =
    "Nothing was found that someone else may change, in it or the folders above it.";

/// What the trust prompt says over its warnings.
pub const WARNINGS: &str = "Someone else may change it, or a folder above it:";

/// What the trust prompt says the check does not see about paths
/// (ADR-0078).
pub const TRUST_LIMITS: &str = "The check compares paths, so another path to the home \
                                folder, such as a bind mount or a spelling in another \
                                case, is not refused. It follows links, and describes \
                                each folder as it was when it ran.";

/// What the trust prompt says the check does not see on a network or
/// FUSE file system (ADR-0078).
pub const TRUST_SERVERS: &str = "On a network or FUSE file system the server decides who \
                                 may write, which the check may not see.";

/// What the trust prompt says about access control lists that warn
/// (ADR-0078).
pub const TRUST_ACLS: &str = "The check sees whether a folder has an access control list, \
                              not what the list allows, so one that lets others only read \
                              warns too.";

/// The save question's title.
pub const SAVE_TITLE: &str = "Save this file?";

/// The save question's text, which its reasons follow.
pub const SAVE_TEXT: &str = "Saving it as a new file would change\n\
                             its names, owner or group. Writing it\n\
                             in place keeps them, but a crash in the\n\
                             write can leave it part-written.";

/// The most lines a paragraph of a dialog's body shows: a path or a
/// warning longer than that is cut, its last line ending in an ellipsis,
/// and the accessibility tree has all of it.
pub const MAX_PARAGRAPH_LINES: usize = 6;

/// The most height the trust prompt's warnings take before they scroll.
pub const WARNINGS_HEIGHT: f32 = 160.0;

/// How long a dialog's buttons that act, **Trust**, **In place**, **New
/// file** and **Close anyway**, stay disabled after it opens; after it,
/// they stay so until no key is held (ADR-0079).
pub const DIALOG_DELAY: Duration = Duration::from_millis(500);

/// The close question's title (ADR-0082).
pub const CLOSE_TITLE: &str = "Close with unsaved changes?";

/// The close question's text, which the files with unsaved changes
/// follow.
pub const CLOSE_TEXT: &str = "These files have changes that are not\n\
                              saved. Closing Cargobay loses them.";

/// The most height the close question's files take before they scroll.
pub const UNSAVED_HEIGHT: f32 = 160.0;

/// The lines a match opened from the Search view shows above it: its
/// editor scrolls its line to that many below its top (M4.4).
pub const REVEAL_LINES: usize = 3;

/// The editor's settings, which the workbench gives every editor
/// (ADR-0082): `editor.soft_wrap` and `editor.tab_size` in the settings
/// files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EditorSettings {
    /// Whether each editor wraps its lines at its right edge (ADR-0063).
    pub soft_wrap: bool,
    /// The spaces Tab inserts, to the next multiple of it, and the spaces
    /// Shift+Tab and an indent of lines remove and add, from 1 to
    /// [`MAX_TAB_SIZE`] ([`Editor::set_tab_size`]).
    pub tab_size: usize,
}

impl Default for EditorSettings {
    /// Soft wrap off, and Tab's 4 spaces ([`INDENT_SPACES`]).
    fn default() -> Self {
        Self {
            soft_wrap: false,
            tab_size: INDENT_SPACES,
        }
    }
}

/// One of the workbench's commands, from a key or the palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    /// Splits the active editor to the right (Ctrl+\\): a new group after
    /// the active one, with an editor of the same buffer, unless there are
    /// [`MAX_GROUPS`] already.
    SplitEditor,
    /// Focuses the editor the first group shows (Ctrl+1).
    FocusFirstGroup,
    /// Focuses the editor the second group shows (Ctrl+2).
    FocusSecondGroup,
    /// Focuses the editor the third group shows (Ctrl+3).
    FocusThirdGroup,
    /// Focuses the editor the fourth group shows (Ctrl+4).
    FocusFourthGroup,
    /// Saves the file of the editor whose text has focus, or else of the
    /// one the active group shows (Ctrl+S): [`Request::SaveFile`]
    /// (ADR-0082).
    Save,
}

impl Command {
    /// Every command, in the order the shell's registry holds them, after
    /// the editing commands.
    pub const ALL: [Command; 6] = [
        Command::SplitEditor,
        Command::FocusFirstGroup,
        Command::FocusSecondGroup,
        Command::FocusThirdGroup,
        Command::FocusFourthGroup,
        Command::Save,
    ];

    /// Its id, which keymaps bind keys to (ADR-0064).
    pub const fn id(self) -> &'static str {
        match self {
            Self::SplitEditor => "view.splitEditor",
            Self::FocusFirstGroup => "view.focusGroup1",
            Self::FocusSecondGroup => "view.focusGroup2",
            Self::FocusThirdGroup => "view.focusGroup3",
            Self::FocusFourthGroup => "view.focusGroup4",
            Self::Save => "file.save",
        }
    }

    /// Its title in the palette.
    pub const fn title(self) -> &'static str {
        match self {
            Self::SplitEditor => "View: Split Editor",
            Self::FocusFirstGroup => "View: Focus First Editor Group",
            Self::FocusSecondGroup => "View: Focus Second Editor Group",
            Self::FocusThirdGroup => "View: Focus Third Editor Group",
            Self::FocusFourthGroup => "View: Focus Fourth Editor Group",
            Self::Save => "File: Save",
        }
    }

    /// The command whose id is `id`, if it is one of the workbench's.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.id() == id)
    }

    /// The group it focuses, from 0, if it focuses one.
    pub const fn group(self) -> Option<usize> {
        match self {
            Self::SplitEditor | Self::Save => None,
            Self::FocusFirstGroup => Some(0),
            Self::FocusSecondGroup => Some(1),
            Self::FocusThirdGroup => Some(2),
            Self::FocusFourthGroup => Some(3),
        }
    }

    /// Registers every command in `registry`, in [`Command::ALL`]'s order.
    ///
    /// # Errors
    ///
    /// [`EditorError::TakenCommandId`] if `registry` has one of the ids
    /// already; the commands before it stay registered.
    pub fn register(registry: &mut Registry) -> Result<(), EditorError> {
        for command in Self::ALL {
            registry.register(command.id(), command.title())?;
        }
        Ok(())
    }
}

/// One of find's commands, from a key or the palette (M4.16, ADR-0088).
/// Each acts on the find widget of the group focus is in, its editor or
/// the widget itself, or else of the active group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FindCommand {
    /// Opens the find widget over the editor the group shows (Ctrl+F),
    /// its query the editor's selection, or the word at its caret, and
    /// focuses its field.
    Open,
    /// Opens it with its replace row (Ctrl+H), focusing the replacement's
    /// field once the query has text.
    OpenReplace,
    /// Selects the match after the selection, wrapping around (F3, or
    /// Enter in the find field); opens the widget if it is closed.
    Next,
    /// Selects the match before the selection, wrapping around (Shift+F3,
    /// or Shift+Enter in the find field); opens the widget if it is
    /// closed.
    Previous,
    /// Turns match case on or off (Alt+C).
    ToggleMatchCase,
    /// Turns whole word on or off (Alt+W).
    ToggleWholeWord,
    /// Turns the regular expression toggle on or off (Alt+R).
    ToggleRegex,
    /// Replaces the selected match, or selects the next one if the
    /// selection is none (Ctrl+Shift+1, or Enter in the replacement's
    /// field).
    Replace,
    /// Replaces every match found, as one undo step (Ctrl+Alt+Enter).
    ReplaceAll,
}

impl FindCommand {
    /// Every command, in the order the shell's registry holds them, after
    /// the workbench's [`Command`]s.
    pub const ALL: [FindCommand; 9] = [
        FindCommand::Open,
        FindCommand::OpenReplace,
        FindCommand::Next,
        FindCommand::Previous,
        FindCommand::ToggleMatchCase,
        FindCommand::ToggleWholeWord,
        FindCommand::ToggleRegex,
        FindCommand::Replace,
        FindCommand::ReplaceAll,
    ];

    /// Its id, which keymaps bind keys to (ADR-0064).
    pub const fn id(self) -> &'static str {
        match self {
            Self::Open => "find.open",
            Self::OpenReplace => "find.openReplace",
            Self::Next => "find.next",
            Self::Previous => "find.previous",
            Self::ToggleMatchCase => "find.toggleMatchCase",
            Self::ToggleWholeWord => "find.toggleWholeWord",
            Self::ToggleRegex => "find.toggleRegex",
            Self::Replace => "find.replace",
            Self::ReplaceAll => "find.replaceAll",
        }
    }

    /// Its title in the palette.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Open => "Find: Open",
            Self::OpenReplace => "Find: Open with Replace",
            Self::Next => "Find: Next Match",
            Self::Previous => "Find: Previous Match",
            Self::ToggleMatchCase => "Find: Toggle Match Case",
            Self::ToggleWholeWord => "Find: Toggle Whole Word",
            Self::ToggleRegex => "Find: Toggle Regular Expression",
            Self::Replace => "Find: Replace",
            Self::ReplaceAll => "Find: Replace All",
        }
    }

    /// The command whose id is `id`, if it is one of find's.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.id() == id)
    }

    /// Registers every command in `registry`, in [`FindCommand::ALL`]'s
    /// order.
    ///
    /// # Errors
    ///
    /// [`EditorError::TakenCommandId`] if `registry` has one of the ids
    /// already; the commands before it stay registered.
    pub fn register(registry: &mut Registry) -> Result<(), EditorError> {
        for command in Self::ALL {
            registry.register(command.id(), command.title())?;
        }
        Ok(())
    }
}

/// One of the commands of project search and the file finder, from a key
/// or the palette (M4.4, ADR-0096).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchCommand {
    /// Shows the Search view and focuses its field, its query the
    /// editor's selection, or the word at its caret, when an editor has
    /// focus (Ctrl+Shift+F).
    FindInFiles,
    /// Opens the file finder over the window (Ctrl+P).
    GoToFile,
}

impl SearchCommand {
    /// Every command, in the order the shell's registry holds them, after
    /// find's [`FindCommand`]s.
    pub const ALL: [SearchCommand; 2] = [SearchCommand::FindInFiles, SearchCommand::GoToFile];

    /// Its id, which keymaps bind keys to (ADR-0064).
    pub const fn id(self) -> &'static str {
        match self {
            Self::FindInFiles => "search.findInFiles",
            Self::GoToFile => "file.goTo",
        }
    }

    /// Its title in the palette.
    pub const fn title(self) -> &'static str {
        match self {
            Self::FindInFiles => "Search: Find in Files",
            Self::GoToFile => "File: Go to File",
        }
    }

    /// The command whose id is `id`, if it is one of these.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.id() == id)
    }

    /// Registers every command in `registry`, in [`SearchCommand::ALL`]'s
    /// order.
    ///
    /// # Errors
    ///
    /// [`EditorError::TakenCommandId`] if `registry` has one of the ids
    /// already; the commands before it stay registered.
    pub fn register(registry: &mut Registry) -> Result<(), EditorError> {
        for command in Self::ALL {
            registry.register(command.id(), command.title())?;
        }
        Ok(())
    }
}

/// The user's answer to the trust prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrustAnswer {
    /// Trust the folder, and every folder inside it.
    Trust,
    /// Leave it untrusted: **Don't trust**, **Close**, or Escape.
    Decline,
}

/// The user's answer to the close question (ADR-0082).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloseAnswer {
    /// Close, losing the changes that are not saved: **Close anyway**.
    Close,
    /// Stay open: **Cancel**, or Escape.
    Cancel,
}

/// The user's answer to the save question.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveAnswer {
    /// Save `buffer` again in `mode`: [`SaveMode::InPlace`] or
    /// [`SaveMode::NewFile`], for the question asked alone, which the
    /// owner gives to [`Buffers::save`].
    Save {
        /// The buffer whose save asked.
        buffer: BufferId,
        /// The answer.
        mode: SaveMode,
    },
    /// Save nothing: **Cancel**, or Escape.
    Cancel {
        /// The buffer whose save asked.
        buffer: BufferId,
    },
}

/// What the workbench asks its owner to do.
#[derive(Debug)]
#[non_exhaustive]
pub enum Request {
    /// Read a folder of the explorer: run the job on a worker, then give
    /// what it did to [`Workbench::finish_read`].
    ReadDir(ReadDirJob),
    /// Open the file at this path, a file of the open folder: load it
    /// through [`Buffers::open`] on a worker, then give the buffer to
    /// [`Workbench::open`].
    Open(PathBuf),
    /// The clipboard, for the editor that asked: put text on it, or read
    /// it and give the text to [`Workbench::paste`].
    Clipboard(edit::Request),
    /// The user answered the trust prompt.
    Trust(TrustAnswer),
    /// The user answered the save question.
    Save(SaveAnswer),
    /// The user answered the close question.
    Close(CloseAnswer),
    /// Save this buffer ([`Command::Save`], ADR-0082): start
    /// [`Buffers::save`] in [`SaveMode::Check`], run its job on a worker,
    /// and give what it did to [`Buffers::finish_save`], opening the save
    /// question with [`Workbench::ask_save`] if it asks.
    SaveFile(BufferId),
    /// Search a buffer for a find widget (M4.16, ADR-0088): run the job on
    /// a worker, then give what it found to [`Workbench::finish_find`].
    Find(FindJob),
    /// Replace matches for a find widget (M4.16, ADR-0088): run the job on
    /// a worker, then give what it made to [`Workbench::finish_replace`].
    Replace(ReplaceJob),
    /// Search the open folder for the Search view (M4.4, ADR-0096): run
    /// the job on a worker, giving each file's matches it hands on to
    /// [`Workbench::search_found`] as they come, and what it did once it
    /// ends to [`Workbench::finish_search`].
    Search(SearchJob),
    /// Read the open folder's files for the file finder (M4.4): run the
    /// job on a worker, then give what it read to
    /// [`Workbench::finish_index`].
    Index(IndexJob),
    /// Rank the file finder's files for its query (M4.4): run the job on a
    /// worker, then give what it found to [`Workbench::finish_rank`].
    Rank(RankJob),
}

/// What came of an event ([`Workbench::handle`]).
#[derive(Debug)]
#[non_exhaustive]
pub struct Reply {
    /// Whether the main loop goes on.
    pub flow: Flow,
    /// What the owner is to do, in order.
    pub requests: Vec<Request>,
}

/// What an open dialog's buttons that act wait for before they are
/// enabled (ADR-0079).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Guard {
    /// The end of [`DIALOG_DELAY`].
    Until(Instant),
    /// The delay over, the release of every key held.
    Keys,
}

/// A match the Search view opened (M4.4): selected once its file shows,
/// then scrolled to once its editor is laid out.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Reveal {
    /// Waiting for the buffer of `path` to show: the match's bytes in the
    /// text searched, and the line it starts on, from 0.
    Open {
        path: PathBuf,
        range: Range<usize>,
        line: usize,
    },
    /// Waiting for the editor numbered `serial` to be laid out, to scroll
    /// its selection into view.
    Scroll { serial: u64 },
}

/// Where an editor is: its group and its place among the group's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct At {
    group: usize,
    slot: usize,
}

/// The workbench (the [module documentation](self)).
#[derive(Debug)]
pub struct Workbench {
    shell: Shell,
    explorer: Explorer,
    /// The node in the editor area that holds the groups.
    area: NodeId,
    /// From one to [`MAX_GROUPS`].
    groups: Vec<Group>,
    /// The active group's place.
    active: usize,
    /// The dialog open, if any.
    dialog: Option<Dialog>,
    /// While the open dialog's buttons that act are disabled, what they
    /// wait for.
    guard: Option<Guard>,
    /// The keys down: each that went down in an event the workbench was
    /// given and has not come up since, or since the window lost focus.
    held: BTreeSet<Key>,
    /// The next editor's serial number.
    next_serial: u64,
    /// The serial number of the editor that asked for the clipboard's
    /// text last.
    paste_to: Option<u64>,
    /// What every editor is given.
    settings: EditorSettings,
    /// The next find job's number (M4.16).
    next_job: u64,
    /// The Search view (M4.4).
    search: SearchView,
    /// The file finder (M4.4).
    finder: FinderPalette,
    /// A match the Search view opened, until it shows.
    reveal: Option<Reveal>,
}

impl Workbench {
    /// Builds the workbench in `tree`, under its main root: a shell with
    /// `panels` showing ([`Shell::new`]), no folder and one empty group.
    ///
    /// # Errors
    ///
    /// The tree's errors, as when it has too few nodes left
    /// ([`UiError::TooManyNodes`]).
    pub fn new(tree: &mut Tree, panels: Panels) -> Result<Self, UiError> {
        let mut shell = Shell::new(tree, panels)?;
        shell.list_every_command();
        let explorer = Explorer::insert(tree, shell.area(Area::SidePanel), shell.side_text())?;
        let search = SearchView::insert(tree, shell.area(Area::SidePanel))?;
        let area = tree.insert(shell.area(Area::Editor), groups::area())?;
        let built = groups::build(tree, area, 1)?;
        let groups = built
            .into_iter()
            .map(|nodes| Group::new(nodes, Vec::new(), 0, find_widget::Find::default()))
            .collect();
        let mut workbench = Self {
            shell,
            explorer,
            area,
            groups,
            active: 0,
            dialog: None,
            guard: None,
            held: BTreeSet::new(),
            next_serial: 0,
            paste_to: None,
            settings: EditorSettings::default(),
            next_job: 0,
            search,
            finder: FinderPalette::default(),
            reveal: None,
        };
        workbench.sync(tree)?;
        Ok(workbench)
    }

    /// The shell around it.
    pub const fn shell(&self) -> &Shell {
        &self.shell
    }

    /// The shell around it, to give it a keymap
    /// ([`Shell::set_keymap`]) or run its commands.
    pub const fn shell_mut(&mut self) -> &mut Shell {
        &mut self.shell
    }

    /// The open folder's tree of files, if a folder is open.
    pub const fn folder(&self) -> Option<&FileTree> {
        self.explorer.files()
    }

    /// The explorer's tree view of the folder's files.
    pub const fn files(&self) -> NodeId {
        self.explorer.files_node()
    }

    /// The explorer's list of open editors.
    pub const fn open_editors(&self) -> NodeId {
        self.explorer.open_node()
    }

    /// How many editor groups there are: from one to [`MAX_GROUPS`].
    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    /// The active group's place, from 0: where [`open`](Self::open) opens.
    pub const fn active_group(&self) -> usize {
        self.active
    }

    /// The editors of group `group`, in tab order; none if there is no
    /// such group.
    pub fn editors(&self, group: usize) -> impl Iterator<Item = &Editor> {
        self.groups
            .get(group)
            .into_iter()
            .flat_map(|group| group.slots.iter().map(|slot| &slot.editor))
    }

    /// The editor group `group` shows, if it has any.
    pub fn shown(&self, group: usize) -> Option<&Editor> {
        let group = self.groups.get(group)?;
        group.slots.get(group.active).map(|slot| &slot.editor)
    }

    /// The tab strip of group `group`.
    pub fn tabs(&self, group: usize) -> Option<NodeId> {
        self.groups.get(group).map(|group| group.tabs)
    }

    /// The node of group `group`: its tab strip over the editor it shows.
    pub fn group(&self, group: usize) -> Option<NodeId> {
        self.groups.get(group).map(|group| group.node)
    }

    /// The open dialog's root, if the trust prompt or the save question is
    /// open.
    pub fn dialog(&self) -> Option<NodeId> {
        self.dialog.as_ref().map(Dialog::node)
    }

    /// When the next timer fires: the shell's ([`Shell::next_deadline`]),
    /// the end of an open dialog's [`DIALOG_DELAY`], or the Search view's
    /// next search ([`SEARCH_DELAY`]), whichever comes first. The main loop
    /// waits no longer than this.
    pub fn next_deadline(&self) -> Option<Instant> {
        let delay = match self.guard {
            Some(Guard::Until(end)) => Some(end),
            Some(Guard::Keys) | None => None,
        };
        [self.shell.next_deadline(), delay, self.search.due()]
            .into_iter()
            .flatten()
            .min()
    }

    /// Follows the tree's tooltip target at `now` ([`Shell::update`]), and
    /// enables an open dialog's buttons that act once its delay is over
    /// and no key is held (ADR-0079). Call it after each frame and when
    /// the deadline passes. Returns whether the tree has a new frame to
    /// draw.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn update(&mut self, tree: &mut Tree, now: Instant) -> Result<bool, UiError> {
        let enabled = self.release_guard(tree, now)?;
        Ok(self.shell.update(tree, now)? || enabled)
    }

    /// Opens `folder` in the explorer, in place of the one open, names it
    /// in the title strip by the last name of its path, its hidden
    /// characters shown as U+FFFD ([`Shell::set_folder`]), and returns the
    /// read of its top folder, for a worker to run.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn open_folder(
        &mut self,
        tree: &mut Tree,
        folder: Folder,
    ) -> Result<Option<ReadDirJob>, EditorError> {
        let name = name_of(folder.root());
        let job = self.explorer.open(tree, folder)?;
        self.search.reset(tree)?;
        self.finder.reset(tree)?;
        self.reveal = None;
        self.shell.set_folder(tree, Some(&name))?;
        self.refresh(tree)?;
        Ok(job)
    }

    /// Shows what a read of the explorer found, and returns whether it was
    /// used: `false` for a stale one, or with no folder open
    /// ([`FileTree::finish`]).
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn finish_read(&mut self, tree: &mut Tree, done: ReadDirDone) -> Result<bool, EditorError> {
        Ok(self.explorer.finish(tree, done)?)
    }

    /// Shows the buffer `id` in the active group, and focuses its editor:
    /// the group's editor of it, or a new one after the active tab, which
    /// shows its text from the start. Returns `false`, and changes nothing,
    /// if the group holds [`MAX_TABS`] editors.
    ///
    /// # Errors
    ///
    /// [`EditorError::Workspace`] with [`WorkspaceError::NoBuffer`] if `id`
    /// is not open; the tree's errors otherwise.
    pub fn open(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        id: BufferId,
    ) -> Result<bool, EditorError> {
        let buffer = buffers.get(id).ok_or(WorkspaceError::NoBuffer { id })?;
        // A match waits for its own file: another that loads meanwhile
        // leaves it waiting.
        let reveal = match &self.reveal {
            Some(Reveal::Open { path, .. }) if path.as_path() == buffer.path() => {
                self.reveal.take()
            }
            Some(_) | None => None,
        };
        let active = self.active;
        let open = self.groups[active]
            .slots
            .iter()
            .position(|slot| slot.editor.buffer() == id);
        if let Some(slot) = open {
            let at = At {
                group: active,
                slot,
            };
            self.select(tree, at, true)?;
            self.show_match(tree, at, reveal)?;
            self.refresh(tree)?;
            return Ok(true);
        }
        let serial = self.serial();
        let group = &mut self.groups[active];
        if group.slots.len() >= MAX_TABS {
            return Ok(false);
        }
        let at = if group.slots.is_empty() {
            0
        } else {
            group.active + 1
        };
        let name = name_of(buffer.path());
        let mut editor = Editor::insert(tree, group.body, name.clone(), buffer)?;
        configure(tree, &mut editor, self.settings)?;
        widgets::update(tree, group.tabs, |strip: &mut TabStrip| {
            strip.insert(at, Tab::new(name.clone()).closable())
        })?;
        group.slots.insert(
            at,
            Slot {
                editor,
                name,
                serial,
            },
        );
        // The first editor shows the groups: a hidden node takes no focus.
        self.refresh(tree)?;
        let at = At {
            group: active,
            slot: at,
        };
        self.select(tree, at, true)?;
        self.show_match(tree, at, reveal)?;
        self.refresh(tree)?;
        Ok(true)
    }

    /// Selects the match the Search view opened, `reveal`, in the editor at
    /// `at`, which shows its file, and scrolls its line to [`REVEAL_LINES`]
    /// below the top; [`reveal`](Self::reveal) then scrolls it into view
    /// once the editor is laid out. A match that no longer fits the text,
    /// as the file changed since the search, puts the caret at the start of
    /// its line, or of the last line.
    fn show_match(
        &mut self,
        tree: &mut Tree,
        at: At,
        reveal: Option<Reveal>,
    ) -> Result<(), EditorError> {
        let Some(Reveal::Open { range, line, .. }) = reveal else {
            return Ok(());
        };
        let slot = &mut self.groups[at.group].slots[at.slot];
        let selection = Selection::single(Cursor::new(range.start, range.end));
        if slot.editor.set_selection(tree, selection).is_err() {
            let text = slot.editor.view().text(tree)?;
            let last = text.len_lines().saturating_sub(1);
            let start = text.line_to_byte(line.min(last)).unwrap_or(0);
            slot.editor.set_selection(tree, Selection::caret(start))?;
        }
        slot.editor.view().set_position(
            tree,
            ScrollPosition {
                line: line.saturating_sub(REVEAL_LINES),
                ..ScrollPosition::default()
            },
        )?;
        self.reveal = Some(Reveal::Scroll {
            serial: slot.serial,
        });
        Ok(())
    }

    /// Scrolls the editor a match of the Search view opened in to show the
    /// match whole, measuring with `metrics`, and returns whether it
    /// scrolled (M4.4). Call it after each frame: the editor is laid out
    /// then, unless it is hidden, when the scroll is dropped; either way it
    /// is done.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn reveal(
        &mut self,
        tree: &mut Tree,
        metrics: &dyn TextMetrics,
    ) -> Result<bool, EditorError> {
        let Some(Reveal::Scroll { serial }) = self.reveal else {
            return Ok(false);
        };
        self.reveal = None;
        let Some(at) = self.find(serial) else {
            return Ok(false);
        };
        let view = self.editor(at).editor.view();
        let laid_out = tree
            .bounds(view.text_node())
            .is_some_and(|bounds| bounds.width > 0.0 && bounds.height > 0.0);
        if !laid_out {
            return Ok(false);
        }
        let head = view.selection(tree)?.primary().head;
        view.scroll_into_view(tree, head, metrics)
    }

    /// Closes the editor at `index` among group `group`'s tabs, and returns
    /// whether there was one: the group then shows the tab in its place,
    /// or closes if it was its last and is not the only group. The buffer
    /// closes too if no other editor shows it and it has no changes to
    /// save, no save running and no question asked.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn close(
        &mut self,
        tree: &mut Tree,
        buffers: &mut Buffers,
        group: usize,
        index: usize,
    ) -> Result<bool, EditorError> {
        let Some(g) = self.groups.get_mut(group) else {
            return Ok(false);
        };
        if index >= g.slots.len() {
            return Ok(false);
        }
        let slot = g.slots.remove(index);
        let (empty, tabs) = (g.slots.is_empty(), g.tabs);
        let focused = tree.focused() == Some(slot.editor.view().text_node());
        tree.remove(slot.editor.view().node())?;
        widgets::update(tree, tabs, |strip: &mut TabStrip| strip.remove(index))?;
        if empty && self.groups.len() > 1 {
            let mut plans = self.plans(tree)?;
            plans.remove(group).find.dispose(tree)?;
            if self.active > group || self.active == plans.len() {
                self.active -= 1;
            }
            self.lay_out(tree, buffers, plans, focused)?;
        } else if !empty {
            let shown = tree
                .widget::<TabStrip>(tabs)
                .and_then(TabStrip::selected)
                .unwrap_or(0);
            self.select(tree, At { group, slot: shown }, focused)?;
        }
        let id = slot.editor.buffer();
        if self.paste_to == Some(slot.serial) {
            self.paste_to = None;
        }
        let shown_elsewhere = self
            .groups
            .iter()
            .any(|group| group.slots.iter().any(|slot| slot.editor.buffer() == id));
        let kept = buffers.get(id).is_some_and(|buffer| {
            buffer.is_modified() || buffer.is_saving() || buffer.asked().is_some()
        });
        if !shown_elsewhere && !kept {
            buffers.close(id);
        }
        self.refresh(tree)?;
        Ok(true)
    }

    /// Runs `command`, and returns what it asks of the owner: for
    /// [`Command::Save`], [`Request::SaveFile`] with the buffer to save,
    /// if an editor is open.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench, and
    /// [`EditorError::Workspace`] with [`WorkspaceError::NoBuffer`] if an
    /// editor's buffer was closed while the editor was open.
    pub fn run(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        command: Command,
    ) -> Result<Option<Request>, EditorError> {
        match command {
            Command::Save => return Ok(self.to_save(tree).map(Request::SaveFile)),
            Command::SplitEditor => self.split(tree, buffers)?,
            Command::FocusFirstGroup
            | Command::FocusSecondGroup
            | Command::FocusThirdGroup
            | Command::FocusFourthGroup => {
                let slot = command.group().and_then(|group| {
                    self.groups
                        .get(group)
                        .filter(|g| !g.slots.is_empty())
                        .map(|g| At {
                            group,
                            slot: g.active,
                        })
                });
                if let Some(at) = slot {
                    self.select(tree, at, true)?;
                    self.refresh(tree)?;
                }
            }
        }
        Ok(None)
    }

    /// Runs `command` at `now` (M4.4), and returns what it asks of the
    /// owner: for [`SearchCommand::GoToFile`], the read of the folder's
    /// files for the finder, [`Request::Index`], and the ranking of an
    /// index an earlier read found, [`Request::Rank`]. The search that
    /// [`SearchCommand::FindInFiles`] makes due comes from
    /// [`start_search`](Self::start_search).
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn run_search(
        &mut self,
        tree: &mut Tree,
        command: SearchCommand,
        now: Instant,
    ) -> Result<Vec<Request>, EditorError> {
        match command {
            SearchCommand::FindInFiles => {
                self.find_in_files(tree, now)?;
                Ok(Vec::new())
            }
            SearchCommand::GoToFile => self.open_finder(tree),
        }
    }

    /// The buffer [`Command::Save`] saves: the one of the editor whose
    /// text has focus, or else of the one the active group shows.
    fn to_save(&self, tree: &Tree) -> Option<BufferId> {
        let at = self.focused(tree).or_else(|| {
            let group = self.groups.get(self.active)?;
            (group.active < group.slots.len()).then_some(At {
                group: self.active,
                slot: group.active,
            })
        })?;
        Some(self.editor(at).editor.buffer())
    }

    /// Gives `event` to `tree`, and acts on what came of it, as the
    /// [module documentation](self#events) says, at `now`, measuring with
    /// `metrics`, the metrics the frames are drawn with.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench;
    /// [`EditorError::Workspace`] with [`WorkspaceError::NoBuffer`] if an
    /// editor's buffer was closed while the editor was open, and
    /// [`EditorError::OutOfStep`] if an editor's buffer changed without
    /// it. An edit a read-only buffer refuses is not an error: it does
    /// nothing.
    pub fn handle(
        &mut self,
        tree: &mut Tree,
        buffers: &mut Buffers,
        event: &InputEvent,
        now: Instant,
        metrics: &dyn TextMetrics,
    ) -> Result<Reply, EditorError> {
        let mut requests = Vec::new();
        self.track(event);
        let keeps_tab = self
            .focused(tree)
            .is_some_and(|at| self.editor(at).editor.keeps_tab(tree, event));
        let mut response = if keeps_tab {
            Response::default()
        } else {
            tree.handle(event)
        };
        for at in self.shown_editors() {
            self.editor(at)
                .editor
                .view()
                .update(tree, &response.actions, metrics)?;
            let slot = &mut self.groups[at.group].slots[at.slot];
            let id = slot.editor.buffer();
            let buffer = buffers.get_mut(id).ok_or(WorkspaceError::NoBuffer { id })?;
            let outcome =
                refused_or(
                    slot.editor
                        .answer(tree, buffer, event, &mut response, now, metrics),
                )?;
            self.after(tree, buffers, at, outcome, &mut requests)?;
        }
        self.act(tree, buffers, &response, event, &mut requests)?;
        let found = self.act_find(tree, buffers, &response.actions, event, metrics)?;
        requests.extend(found);
        // A press the tree blocked, as after a dialog closes, reaches no
        // row (ADR-0055).
        let pressed = if response.blocked { None } else { Some(event) };
        requests.extend(self.act_search(tree, &response.actions, pressed, now)?);
        requests.extend(self.act_finder(tree, &response.actions)?);
        let (flow, others) = self.shell.respond(tree, event, &response)?;
        for id in others {
            self.run_id(tree, buffers, &id, now, metrics, &mut requests)?;
        }
        // The group focus is in is the active one, where a file opens.
        if let Some(group) = tree
            .focused()
            .and_then(|node| self.group_holding(tree, node))
        {
            self.active = group;
        }
        self.refresh(tree)?;
        self.release_guard(tree, now)?;
        self.shell.update(tree, now)?;
        Ok(Reply { flow, requests })
    }

    /// Pastes `pasted`, the clipboard's text, into the editor that asked
    /// for it last ([`Request::Clipboard`] with
    /// [`edit::Request::Paste`]), if it is still open, at `now`.
    ///
    /// # Errors
    ///
    /// As for [`handle`](Self::handle).
    pub fn paste(
        &mut self,
        tree: &mut Tree,
        buffers: &mut Buffers,
        pasted: &str,
        now: Instant,
        metrics: &dyn TextMetrics,
    ) -> Result<Vec<Request>, EditorError> {
        let mut requests = Vec::new();
        let Some(at) = self.paste_to.take().and_then(|serial| self.find(serial)) else {
            return Ok(requests);
        };
        let slot = &mut self.groups[at.group].slots[at.slot];
        let id = slot.editor.buffer();
        let buffer = buffers.get_mut(id).ok_or(WorkspaceError::NoBuffer { id })?;
        let outcome = refused_or(slot.editor.paste(tree, buffer, pasted, now, metrics))?;
        self.after(tree, buffers, at, outcome, &mut requests)?;
        Ok(requests)
    }

    /// Lays out `session`'s groups side by side, in the order
    /// [`Session::groups`] gives, in place of the groups there are: each
    /// editor of a buffer open in `buffers` ([`Buffers::find`] by its
    /// path), with its selection, if it fits the text, and its scroll;
    /// an editor whose file is not open, or that its group has already,
    /// is left out, and so is a group left with none. The editors of
    /// groups past the fourth go to the fourth. The group and the editor
    /// that were active are, or the nearest before them that is kept.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn restore(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        session: &Session,
    ) -> Result<(), EditorError> {
        let mut plans: Vec<GroupPlan> = Vec::new();
        let mut active = 0;
        for (index, group) in session.groups().into_iter().enumerate() {
            let mut plan = GroupPlan::default();
            for (place, state) in group.editors.iter().enumerate() {
                let Some(id) = buffers.find(&state.path) else {
                    continue;
                };
                let Some(buffer) = buffers.get(id) else {
                    continue;
                };
                if plan.slots.iter().any(|slot| slot.buffer == id) {
                    continue;
                }
                if plan.slots.len() == MAX_TABS {
                    break;
                }
                if place <= group.active {
                    plan.active = plan.slots.len();
                }
                let scroll = state.scroll;
                plan.slots.push(groups::PlannedSlot::new(
                    id,
                    name_of(buffer.path()),
                    self.serial(),
                    Kept {
                        selection: state.selection_in(buffer.text()),
                        position: ScrollPosition {
                            line: scroll.line,
                            row: scroll.row,
                            y: scroll.y,
                            x: scroll.x,
                        },
                        wrap: None,
                    },
                ));
            }
            if plan.slots.is_empty() {
                continue;
            }
            if index <= session.active_group {
                active = plans.len().min(MAX_GROUPS - 1);
            }
            if plans.len() == MAX_GROUPS {
                let last = &mut plans[MAX_GROUPS - 1];
                for slot in plan.slots {
                    if !last.slots.iter().any(|kept| kept.buffer == slot.buffer)
                        && last.slots.len() < MAX_TABS
                    {
                        last.slots.push(slot);
                    }
                }
            } else {
                plans.push(plan);
            }
        }
        if plans.is_empty() {
            plans.push(GroupPlan::default());
        }
        for group in std::mem::take(&mut self.groups) {
            for slot in group.slots {
                if self.paste_to == Some(slot.serial) {
                    self.paste_to = None;
                }
            }
            group.find.dispose(tree)?;
        }
        self.active = active;
        self.lay_out(tree, buffers, plans, false)?;
        self.refresh(tree)?;
        Ok(())
    }

    /// The editor's settings every editor is given.
    pub const fn editor_settings(&self) -> EditorSettings {
        self.settings
    }

    /// Gives every editor, and each one opened from now on, `settings`:
    /// its soft wrap ([`EditorView::set_wrap`](crate::view::EditorView::set_wrap))
    /// and its tab size ([`Editor::set_tab_size`], kept from 1 to
    /// [`MAX_TAB_SIZE`]), as the settings files say (ADR-0082).
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn set_editor_settings(
        &mut self,
        tree: &mut Tree,
        settings: EditorSettings,
    ) -> Result<(), EditorError> {
        self.settings = EditorSettings {
            tab_size: settings.tab_size.clamp(1, MAX_TAB_SIZE),
            ..settings
        };
        for group in &mut self.groups {
            for slot in &mut group.slots {
                configure(tree, &mut slot.editor, self.settings)?;
            }
        }
        Ok(())
    }

    /// Shows `text` in a toast of `kind` at the window's bottom-right
    /// corner, each line's hidden characters as U+FFFD as a dialog shows
    /// them, and returns its node (ADR-0082). It stays until its close
    /// control, or Escape in it, closes it, or a fifth toast takes the
    /// place of the oldest ([`Toast::show`]); it takes no focus.
    ///
    /// # Errors
    ///
    /// [`Toast::show`]'s: a text that is blank, or a tree with no room.
    pub fn notify(
        &mut self,
        tree: &mut Tree,
        kind: ToastKind,
        text: &str,
    ) -> Result<NodeId, EditorError> {
        let shown: Vec<String> = text.split('\n').map(dialogs::shown).collect();
        Ok(Toast::new(shown.join("\n")).kind(kind).show(tree)?)
    }

    /// The layout of the editors, to restore when the folder opens again
    /// ([`restore`](Self::restore), ADR-0082): one group, or the groups
    /// side by side as a row split of equal weights, each editor with its
    /// file, its selection and its scroll, and the active group. `None`
    /// while no folder is open.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench, and
    /// [`EditorError::Workspace`] with [`WorkspaceError::NoBuffer`] if an
    /// editor's buffer was closed while the editor was open.
    pub fn session(&self, tree: &Tree, buffers: &Buffers) -> Result<Option<Session>, EditorError> {
        let Some(files) = self.explorer.files() else {
            return Ok(None);
        };
        let mut groups = Vec::with_capacity(self.groups.len());
        for group in &self.groups {
            let mut editors = Vec::with_capacity(group.slots.len());
            for slot in &group.slots {
                let id = slot.editor.buffer();
                let buffer = buffers.get(id).ok_or(WorkspaceError::NoBuffer { id })?;
                let position = slot.editor.view().position(tree)?;
                editors.push(EditorState {
                    path: buffer.path().to_path_buf(),
                    selection: slot.editor.selection(tree)?.clone(),
                    scroll: Scroll {
                        line: position.line,
                        row: position.row,
                        y: position.y,
                        x: position.x,
                    },
                });
            }
            let active = if editors.is_empty() { 0 } else { group.active };
            groups.push(session::Group { editors, active });
        }
        let layout = if groups.len() == 1 {
            Layout::Group(groups.remove(0))
        } else {
            Layout::Split(Split {
                axis: session::Axis::Row,
                panes: groups
                    .into_iter()
                    .map(|group| Pane {
                        weight: 1.0,
                        layout: Layout::Group(group),
                    })
                    .collect(),
            })
        };
        Ok(Some(Session {
            folder: files.folder().root().to_path_buf(),
            layout,
            active_group: self.active,
        }))
    }

    /// Opens the close question at `now` (ADR-0082): it names each buffer
    /// of `buffers` that is modified, by its path from the open folder
    /// when it is inside it, with **Cancel** and **Close anyway**, which is
    /// disabled until [`DIALOG_DELAY`] has passed and no key is held. A
    /// dialog the workbench had open closes first, declined or canceled:
    /// the answer it gives is returned. The answer comes back as
    /// [`Request::Close`].
    ///
    /// # Errors
    ///
    /// The tree's errors, as when it has too few nodes left.
    pub fn ask_close(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        now: Instant,
    ) -> Result<Option<Request>, EditorError> {
        let closed = self.close_dialog(tree)?;
        let unsaved: Vec<String> = buffers
            .iter()
            .filter(|buffer| buffer.is_modified())
            .map(|buffer| self.shown_path(buffer.path()))
            .collect();
        self.dialog = Some(dialogs::close(tree, &unsaved)?);
        self.guard = Some(Guard::Until(now + DIALOG_DELAY));
        Ok(closed)
    }

    /// Whether the close question is open.
    pub fn asks_close(&self) -> bool {
        matches!(self.dialog, Some(Dialog::Close { .. }))
    }

    /// Opens the trust prompt for the folder at `folder` at `now`, with
    /// `verdict`, what [`trust::check`](cargobay_workspace::trust::check)
    /// found (the [module documentation](self#the-dialogs)), **Trust**
    /// disabled until [`DIALOG_DELAY`] has passed and no key is held. A
    /// dialog the workbench had open closes first, declined or canceled:
    /// the answer it gives is returned.
    ///
    /// # Errors
    ///
    /// The tree's errors, as when it has too few nodes left.
    pub fn ask_trust(
        &mut self,
        tree: &mut Tree,
        folder: &Path,
        verdict: &Verdict,
        now: Instant,
    ) -> Result<Option<Request>, EditorError> {
        let closed = self.close_dialog(tree)?;
        self.dialog = Some(dialogs::trust(tree, folder, verdict)?);
        self.guard = Some(Guard::Until(now + DIALOG_DELAY));
        Ok(closed)
    }

    /// Opens the save question for `question` at `now`, which a save of
    /// a buffer in `buffers` asked (the [module
    /// documentation](self#the-dialogs)), **In place** and **New file**
    /// disabled until [`DIALOG_DELAY`] has passed and no key is held. A
    /// dialog the workbench had open closes first, declined or canceled:
    /// the answer it gives is returned.
    ///
    /// # Errors
    ///
    /// The tree's errors, as when it has too few nodes left.
    pub fn ask_save(
        &mut self,
        tree: &mut Tree,
        question: SaveQuestion,
        now: Instant,
    ) -> Result<Option<Request>, EditorError> {
        let closed = self.close_dialog(tree)?;
        let shown = self
            .explorer
            .files()
            .and_then(|files| files.folder().relative(question.target()))
            .map_or_else(
                || question.target().to_path_buf(),
                std::borrow::ToOwned::to_owned,
            );
        self.dialog = Some(dialogs::save(tree, &shown, question)?);
        self.guard = Some(Guard::Until(now + DIALOG_DELAY));
        Ok(closed)
    }

    /// `path` as the close question names it: from the open folder when it
    /// is inside it, else whole.
    fn shown_path(&self, path: &Path) -> String {
        self.explorer
            .files()
            .and_then(|files| files.folder().relative(path))
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned()
    }

    /// Closes the dialog open, if any, and returns the answer that gives:
    /// declined, or canceled.
    fn close_dialog(&mut self, tree: &mut Tree) -> Result<Option<Request>, UiError> {
        self.guard = None;
        let Some(dialog) = self.dialog.take() else {
            return Ok(None);
        };
        if tree.contains(dialog.node()) {
            tree.close_overlay(dialog.node())?;
        }
        Ok(Some(dialog.declined()))
    }

    /// Keeps the keys down as `event` puts them down or lets them up. The
    /// window's loss of focus forgets them, as their releases go to
    /// another window.
    fn track(&mut self, event: &InputEvent) {
        match *event {
            InputEvent::KeyDown { key, .. } => {
                self.held.insert(key);
            }
            InputEvent::KeyUp { key, .. } => {
                self.held.remove(&key);
            }
            InputEvent::FocusLost => self.held.clear(),
            InputEvent::Text(_)
            | InputEvent::MouseMove { .. }
            | InputEvent::MouseDown { .. }
            | InputEvent::MouseUp { .. }
            | InputEvent::Wheel { .. }
            | InputEvent::FocusGained => {}
        }
    }

    /// Enables the open dialog's buttons that act once its delay is over
    /// at `now` and no key is held (ADR-0079), and returns whether it did.
    fn release_guard(&mut self, tree: &mut Tree, now: Instant) -> Result<bool, UiError> {
        if let Some(Guard::Until(end)) = self.guard
            && now >= end
        {
            self.guard = Some(Guard::Keys);
        }
        if self.guard != Some(Guard::Keys) || !self.held.is_empty() {
            return Ok(false);
        }
        self.guard = None;
        let Some(dialog) = &self.dialog else {
            return Ok(false);
        };
        let mut enabled = false;
        for button in dialog.acting() {
            if tree.contains(button) {
                tree.set_enabled(button, true)?;
                enabled = true;
            }
        }
        Ok(enabled)
    }

    /// Acts on the widgets' actions in `response` that are the
    /// workbench's, from `event`: its tabs', the explorer's and its
    /// dialog's.
    fn act(
        &mut self,
        tree: &mut Tree,
        buffers: &mut Buffers,
        response: &Response,
        event: &InputEvent,
        requests: &mut Vec<Request>,
    ) -> Result<(), EditorError> {
        let actions = response.actions.as_slice();
        // A press the tree blocked, as after a dialog closes, reaches no
        // row (ADR-0055).
        let pressed = if response.blocked { None } else { Some(event) };
        if let Some(dialog) = &self.dialog {
            let answer = actions.iter().find_map(|&action| dialog.answer(action));
            if let Some(answer) = answer {
                self.guard = None;
                if let Some(dialog) = self.dialog.take()
                    && tree.contains(dialog.node())
                {
                    tree.close_overlay(dialog.node())?;
                }
                requests.push(answer);
            }
        }
        for action in actions {
            if action.kind == ActionKind::Dismiss
                && let Some(toast) = Toast::of(tree, action.node)
            {
                Toast::close(tree, toast)?;
            }
        }
        let opened = self.explorer.act(tree, actions, pressed)?;
        if opened
            .iter()
            .any(|request| matches!(request, Request::Open(_)))
        {
            // The user opened another file since: no match waits.
            self.reveal = None;
        }
        requests.extend(opened);
        if let Some(index) = self.explorer.chosen_editor(tree, actions, pressed) {
            let mut seen = 0;
            for (group, g) in self.groups.iter().enumerate() {
                if index < seen + g.slots.len() {
                    let at = At {
                        group,
                        slot: index - seen,
                    };
                    self.select(tree, at, true)?;
                    break;
                }
                seen += g.slots.len();
            }
        }
        for &action in actions {
            let Some(group) = self.groups.iter().position(|g| g.tabs == action.node) else {
                continue;
            };
            let target = tree
                .widget::<TabStrip>(action.node)
                .and_then(TabStrip::target);
            let Some(slot) = target else {
                continue;
            };
            match action.kind {
                ActionKind::Select => {
                    // A press on a tab is to work in its editor; keys on the
                    // strip move along the tabs, and focus stays there.
                    let pressed = matches!(event, InputEvent::MouseDown { .. });
                    self.select(tree, At { group, slot }, pressed)?;
                }
                ActionKind::Dismiss => {
                    let count = self.groups.len();
                    self.close(tree, buffers, group, slot)?;
                    // Closing a group builds the groups again: the actions
                    // after it are of nodes that are gone.
                    if self.groups.len() != count {
                        break;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Runs the command whose id is `id`, which the shell resolved and is
    /// not its own: the workbench's, or an editing command on the editor
    /// whose text has focus.
    fn run_id(
        &mut self,
        tree: &mut Tree,
        buffers: &mut Buffers,
        id: &str,
        now: Instant,
        metrics: &dyn TextMetrics,
        requests: &mut Vec<Request>,
    ) -> Result<(), EditorError> {
        if let Some(command) = Command::from_id(id) {
            requests.extend(self.run(tree, buffers, command)?);
            return Ok(());
        }
        if let Some(command) = SearchCommand::from_id(id) {
            requests.extend(self.run_search(tree, command, now)?);
            return Ok(());
        }
        if let Some(command) = FindCommand::from_id(id) {
            // While focus is in the Search view, Alt+C, Alt+W and Alt+R
            // turn its toggles on and off, not a find widget's.
            let toggle = match command {
                FindCommand::ToggleMatchCase => Some(Toggle::MatchCase),
                FindCommand::ToggleWholeWord => Some(Toggle::WholeWord),
                FindCommand::ToggleRegex => Some(Toggle::Regex),
                FindCommand::Open
                | FindCommand::OpenReplace
                | FindCommand::Next
                | FindCommand::Previous
                | FindCommand::Replace
                | FindCommand::ReplaceAll => None,
            };
            if let Some(toggle) = toggle
                && self.search.holds_focus(tree)
            {
                return self.flip_search(tree, toggle, now);
            }
            requests.extend(self.run_find(tree, buffers, command, metrics)?);
            return Ok(());
        }
        let (Some(command), Some(at)) = (edit::Command::from_id(id), self.focused(tree)) else {
            return Ok(());
        };
        // Escape closes an open find widget before it does anything else.
        if command == edit::Command::Cancel && self.cancel_find(tree)? {
            return Ok(());
        }
        let slot = &mut self.groups[at.group].slots[at.slot];
        let buffer_id = slot.editor.buffer();
        let buffer = buffers
            .get_mut(buffer_id)
            .ok_or(WorkspaceError::NoBuffer { id: buffer_id })?;
        let outcome = refused_or(slot.editor.run(tree, buffer, command, now, metrics))?;
        self.after(tree, buffers, at, outcome, requests)
    }

    /// Passes on what came of an edit by the editor at `at`: its clipboard
    /// request, and its changes to the buffer's other editors, which
    /// follow them.
    fn after(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        at: At,
        outcome: Outcome,
        requests: &mut Vec<Request>,
    ) -> Result<(), EditorError> {
        let slot = self.editor(at);
        let (id, serial) = (slot.editor.buffer(), slot.serial);
        if let Some(request) = outcome.request {
            if request == edit::Request::Paste {
                self.paste_to = Some(serial);
            }
            requests.push(Request::Clipboard(request));
        }
        self.follow(tree, buffers, at, id, &outcome.changes)
    }

    /// Makes every editor of the buffer `id` but the one at `from` follow
    /// `changes`.
    fn follow(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        from: At,
        id: BufferId,
        changes: &[ChangeSet],
    ) -> Result<(), EditorError> {
        if changes.is_empty() {
            return Ok(());
        }
        let buffer = buffers.get(id).ok_or(WorkspaceError::NoBuffer { id })?;
        for (group, g) in self.groups.iter_mut().enumerate() {
            for (place, slot) in g.slots.iter_mut().enumerate() {
                if (At { group, slot: place }) != from && slot.editor.buffer() == id {
                    slot.editor.follow(tree, buffer, changes)?;
                }
            }
        }
        Ok(())
    }

    /// Splits the active editor to the right ([`Command::SplitEditor`]).
    fn split(&mut self, tree: &mut Tree, buffers: &Buffers) -> Result<(), EditorError> {
        if self.groups.len() >= MAX_GROUPS {
            return Ok(());
        }
        let group = &self.groups[self.active];
        let Some(slot) = group.slots.get(group.active) else {
            return Ok(());
        };
        let kept = slot.editor.keep(tree)?;
        let (buffer, name) = (slot.editor.buffer(), slot.name.clone());
        let serial = self.serial();
        let mut plans = self.plans(tree)?;
        plans.insert(
            self.active + 1,
            GroupPlan {
                slots: vec![groups::PlannedSlot::new(buffer, name, serial, kept)],
                active: 0,
                find: find_widget::Find::default(),
            },
        );
        self.active += 1;
        self.lay_out(tree, buffers, plans, true)?;
        self.refresh(tree)?;
        Ok(())
    }

    /// Takes the groups' editors out, each with what its view shows, for
    /// [`lay_out`](Self::lay_out) to build again.
    fn plans(&mut self, tree: &Tree) -> Result<Vec<GroupPlan>, EditorError> {
        let mut plans = Vec::with_capacity(self.groups.len());
        for group in &self.groups {
            let mut slots = Vec::with_capacity(group.slots.len());
            for slot in &group.slots {
                slots.push(slot.editor.keep(tree)?);
            }
            plans.push(slots);
        }
        Ok(std::mem::take(&mut self.groups)
            .into_iter()
            .zip(plans)
            .map(|(group, kept)| GroupPlan {
                active: group.active,
                find: group.find,
                slots: group
                    .slots
                    .into_iter()
                    .zip(kept)
                    .map(|(slot, kept)| groups::PlannedSlot::existing(slot, kept))
                    .collect(),
            })
            .collect())
    }

    /// Builds the groups `plans` describes, side by side, in place of the
    /// nodes there were, with the active group's editor focused if
    /// `focus`.
    fn lay_out(
        &mut self,
        tree: &mut Tree,
        buffers: &Buffers,
        plans: Vec<GroupPlan>,
        focus: bool,
    ) -> Result<(), EditorError> {
        for child in tree.children(self.area).unwrap_or_default().to_vec() {
            tree.remove(child)?;
        }
        let built = groups::build(tree, self.area, plans.len())?;
        let mut laid = Vec::with_capacity(plans.len());
        for (plan, nodes) in plans.into_iter().zip(built) {
            let mut slots = Vec::with_capacity(plan.slots.len());
            for planned in plan.slots {
                let buffer = buffers
                    .get(planned.buffer)
                    .ok_or(WorkspaceError::NoBuffer { id: planned.buffer })?;
                slots.push(planned.place(tree, nodes.body, buffer, self.settings)?);
            }
            let active = plan.active.min(slots.len().saturating_sub(1));
            widgets::update(tree, nodes.tabs, |strip: &mut TabStrip| {
                for slot in &slots {
                    strip.insert(strip.len(), Tab::new(slot.name.clone()).closable());
                }
                strip.select(active);
            })?;
            laid.push(Group::new(nodes, slots, active, plan.find));
        }
        self.groups = laid;
        // Each selection makes its group the active one, until the last.
        let active = self.active.min(self.groups.len() - 1);
        for group in 0..self.groups.len() {
            let slot = self.groups[group].active;
            if slot < self.groups[group].slots.len() {
                self.select(tree, At { group, slot }, focus && group == active)?;
            }
        }
        self.active = active;
        Ok(())
    }

    /// Shows the editor at `at` in its group, makes the group active, and
    /// focuses the editor's text if `focus` and no modal makes it inert.
    fn select(&mut self, tree: &mut Tree, at: At, focus: bool) -> Result<(), EditorError> {
        let group = &mut self.groups[at.group];
        group.active = at.slot;
        for (place, slot) in group.slots.iter().enumerate() {
            groups::set_hidden(tree, slot.editor.view().node(), place != at.slot)?;
        }
        if tree
            .widget::<TabStrip>(group.tabs)
            .and_then(TabStrip::selected)
            != Some(at.slot)
        {
            widgets::update(tree, group.tabs, |strip: &mut TabStrip| {
                strip.select(at.slot);
            })?;
        }
        let slot = &group.slots[at.slot];
        groups::name_body(tree, group.body, &slot.name)?;
        let text = slot.editor.view().text_node();
        self.active = at.group;
        // A modal open, such as a dialog, keeps focus: the editor is
        // shown, and focused once the user picks it again.
        if focus && tree.inert(text) == Some(false) {
            tree.set_focus(text, false)?;
        }
        Ok(())
    }

    /// Brings what shows in sync with the workbench's state: the side
    /// panel's parts for the view shown and the folder, the open editors,
    /// and the editor area's groups or welcome.
    fn sync(&mut self, tree: &mut Tree) -> Result<(), UiError> {
        let editors = self.groups.iter().any(|group| !group.slots.is_empty());
        let explorer = self.shell.view() == View::Explorer;
        let searching = self.shell.view() == View::Search;
        let folder = self.explorer.files().is_some();
        groups::set_hidden(
            tree,
            self.shell.side_text(),
            (explorer || searching) && folder,
        )?;
        self.search.sync(tree, searching && folder)?;
        let names: Vec<&str> = self
            .groups
            .iter()
            .flat_map(|group| group.slots.iter().map(|slot| slot.name.as_str()))
            .collect();
        let selected = editors.then(|| {
            self.groups[..self.active]
                .iter()
                .map(|group| group.slots.len())
                .sum::<usize>()
                + self.groups[self.active].active
        });
        self.explorer.sync(tree, explorer, &names, selected)?;
        groups::set_hidden(tree, self.area, !editors)?;
        let welcome = tree
            .children(self.shell.area(Area::Editor))
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|&node| node != self.area)
            .collect::<Vec<_>>();
        for (place, node) in welcome.into_iter().enumerate() {
            // The kicker says that no folder is open.
            let hidden = editors || (place == 0 && folder);
            groups::set_hidden(tree, node, hidden)?;
        }
        Ok(())
    }

    /// Brings what shows in sync, as [`sync`](Self::sync) does, and the
    /// find widgets too.
    fn refresh(&mut self, tree: &mut Tree) -> Result<(), EditorError> {
        self.sync(tree)?;
        self.sync_find(tree)
    }

    /// The editor whose text has focus, if one has.
    fn focused(&self, tree: &Tree) -> Option<At> {
        let focused = tree.focused()?;
        self.groups.iter().enumerate().find_map(|(group, g)| {
            g.slots
                .iter()
                .position(|slot| slot.editor.view().text_node() == focused)
                .map(|slot| At { group, slot })
        })
    }

    /// The group whose node or find widget holds `node`, if one does.
    fn group_holding(&self, tree: &Tree, node: NodeId) -> Option<usize> {
        let mut at = Some(node);
        while let Some(id) = at {
            let holds =
                |g: &Group| g.node == id || g.find.widget().is_some_and(|widget| widget.root == id);
            if let Some(group) = self.groups.iter().position(holds) {
                return Some(group);
            }
            at = tree.parent(id);
        }
        None
    }

    /// The editor each group shows.
    fn shown_editors(&self) -> Vec<At> {
        self.groups
            .iter()
            .enumerate()
            .filter(|(_, group)| !group.slots.is_empty())
            .map(|(group, g)| At {
                group,
                slot: g.active,
            })
            .collect()
    }

    /// The editor at `at`.
    fn editor(&self, at: At) -> &Slot {
        &self.groups[at.group].slots[at.slot]
    }

    /// Where the editor numbered `serial` is, if it is open.
    fn find(&self, serial: u64) -> Option<At> {
        self.groups.iter().enumerate().find_map(|(group, g)| {
            g.slots
                .iter()
                .position(|slot| slot.serial == serial)
                .map(|slot| At { group, slot })
        })
    }

    /// A new editor's serial number.
    fn serial(&mut self) -> u64 {
        let serial = self.next_serial;
        self.next_serial += 1;
        serial
    }
}

/// Gives `editor` the editor's `settings`: its tab size and its view's
/// soft wrap.
fn configure(
    tree: &mut Tree,
    editor: &mut Editor,
    settings: EditorSettings,
) -> Result<(), EditorError> {
    editor.set_tab_size(settings.tab_size);
    editor.view().set_wrap(tree, settings.soft_wrap)
}

/// What an editor's command or answer came to, an edit that a read-only
/// buffer refused being nothing.
fn refused_or(result: Result<Outcome, EditorError>) -> Result<Outcome, EditorError> {
    match result {
        Err(EditorError::Workspace(WorkspaceError::ReadOnlyBuffer { .. })) => {
            Ok(Outcome::default())
        }
        other => other,
    }
}

/// The name `path` shows by, in a tab, the open editors and the
/// explorer: its last component, or all of it if it has none, with each
/// hidden character made U+FFFD as a dialog shows it
/// ([`dialogs::shown`]), so that a file's name cannot pass for another's
/// in a tab either.
fn name_of(path: &Path) -> String {
    let name = path
        .file_name()
        .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy());
    dialogs::shown(&name)
}

/// Whether a collection at `node` emitted an action of `kind` among
/// `actions`.
fn emitted(actions: &[Action], node: NodeId, kind: ActionKind) -> bool {
    actions
        .iter()
        .any(|action| action.node == node && action.kind == kind)
}

/// The selected row of the collection at `node`.
fn selected_row(tree: &Tree, node: NodeId) -> Option<usize> {
    tree.widget::<Collection>(node)
        .and_then(Collection::selected)
}
