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

//! The file finder (M4.4, ADR-0085, ADR-0096): a palette over the window
//! that lists the open folder's files, ranked for what the user types, and
//! the workbench's methods that run it. Specification:
//! `docs/subsystems/editor.md` → "File finder".
//!
//! Each time it opens, its owner reads the folder's files into an index on
//! a worker, and each query is ranked on a worker over the index
//! (`workspace::files::Finder`); the main thread never ranks a list.

use std::fmt;
use std::path::PathBuf;

use cargobay_core::input::TextLength;
use cargobay_ui::input::{Action, ActionKind};
use cargobay_ui::widgets::{Palette, Row, ToastKind};
use cargobay_ui::{NodeId, Tree, UiError};
use cargobay_workspace::files::{FileTree, Finder, IndexDone, MAX_INDEXED, RankDone};

use crate::EditorError;
use crate::find::thousands;

use super::{Request, Workbench};

/// The finder's name: its palette's and its field's.
pub const FINDER_NAME: &str = "Go to file";

/// What the finder's field says while it is empty.
pub const FINDER_PLACEHOLDER: &str = "Type a file's name";

/// What the finder says while the folder's files are read.
pub const READING_FILES: &str = "Reading the folder's files\u{2026}";

/// What the finder says when no file matches the query.
pub const NO_FILES: &str = "No files match.";

/// What the finder says with no folder open.
pub const NO_FOLDER_FILES: &str = "Open a folder to find its files.";

/// What the finder says when the folder's files could not be read, which
/// is a bug: the job that read them panicked.
pub const FILES_UNREAD: &str = "The folder's files could not be read.";

/// The finder: its palette while it is open, the index and its queries,
/// the paths it lists, by row, the query last asked to be ranked, and the
/// query whose ranking it lists.
#[derive(Default)]
pub(super) struct FinderPalette {
    node: Option<NodeId>,
    finder: Finder,
    paths: Vec<PathBuf>,
    asked: String,
    shown: Option<String>,
}

/// Shows its state, never a query or a path, which show as their lengths
/// and counts.
impl fmt::Debug for FinderPalette {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FinderPalette")
            .field("node", &self.node)
            .field("finder", &self.finder)
            .field("paths", &self.paths.len())
            .field("asked", &TextLength(&self.asked))
            .field("shown", &self.shown.as_deref().map(TextLength))
            .finish()
    }
}

impl FinderPalette {
    /// The ranking of `query` over the index, if there is one, which
    /// [`finish_rank`](Workbench::finish_rank) then shows.
    fn rank(&mut self, query: &str) -> Option<Request> {
        let job = self.finder.rank(query)?;
        query.clone_into(&mut self.asked);
        Some(Request::Rank(job))
    }

    /// Closes its palette, if it is open, and stops the read running.
    fn close(&mut self, tree: &mut Tree) -> Result<(), UiError> {
        self.finder.stop_read();
        self.paths.clear();
        self.shown = None;
        if let Some(node) = self.node.take()
            && tree.contains(node)
        {
            tree.close_overlay(node)?;
        }
        Ok(())
    }

    /// Forgets the index, as when another folder opens, and closes the
    /// palette.
    pub(super) fn reset(&mut self, tree: &mut Tree) -> Result<(), UiError> {
        self.close(tree)?;
        self.finder = Finder::new();
        Ok(())
    }
}

/// The text of the finder's toast when the folder has more files than it
/// lists.
fn cut_short() -> String {
    format!(
        "The folder has more files than the finder lists: it lists the first {}.",
        thousands(MAX_INDEXED)
    )
}

impl Workbench {
    /// The finder's palette, while it is open.
    pub const fn finder(&self) -> Option<NodeId> {
        self.finder.node
    }

    /// Opens the finder, focused, unless it is open (File: Go to File,
    /// Ctrl+P), and returns what it asks of the owner: the read of the
    /// open folder's files, [`Request::Index`], and, while the index an
    /// earlier read found is kept, the ranking of the empty query over it,
    /// [`Request::Rank`]. With no folder open it says so, and asks nothing.
    pub(super) fn open_finder(&mut self, tree: &mut Tree) -> Result<Vec<Request>, EditorError> {
        if self.finder.node.is_some() {
            return Ok(Vec::new());
        }
        let folder = self.explorer.files().map(FileTree::folder);
        let empty = if folder.is_some() {
            READING_FILES
        } else {
            NO_FOLDER_FILES
        };
        let node = Palette::new(FINDER_NAME)
            .placeholder(FINDER_PLACEHOLDER)
            .empty_text(empty)
            .open(tree)?;
        self.finder.node = Some(node);
        let Some(folder) = folder else {
            return Ok(Vec::new());
        };
        let mut requests = vec![Request::Index(self.finder.finder.read(folder))];
        requests.extend(self.finder.rank(""));
        Ok(requests)
    }

    /// Keeps the folder's files that a read found, and returns the ranking
    /// of the finder's query over them, [`Request::Rank`], if the read is
    /// the one the finder waits for and it is open. A folder with more
    /// files than [`MAX_INDEXED`] is cut short, which a toast says.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn finish_index(
        &mut self,
        tree: &mut Tree,
        done: IndexDone,
    ) -> Result<Option<Request>, EditorError> {
        let truncated = done.index().is_truncated();
        if !self.finder.finder.finish_read(done) {
            return Ok(None);
        }
        let Some(node) = self.finder.node else {
            return Ok(None);
        };
        Palette::set_empty_text(tree, node, NO_FILES)?;
        if truncated {
            self.notify(tree, ToastKind::Info, &cut_short())?;
        }
        let query = Palette::query(tree, node).unwrap_or_default().to_owned();
        Ok(self.finder.rank(&query))
    }

    /// Lists what a ranking found, and returns whether it did: `false` for
    /// a ranking of an older query, or once the finder closed. A ranking of
    /// a new query selects its first file, the best match, so that Enter
    /// opens it, as Visual Studio Code's finder does; one of the query
    /// listed, as when the read of the files ends, keeps the file the user
    /// selected, as the palette does (ADR-0054).
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn finish_rank(&mut self, tree: &mut Tree, done: RankDone) -> Result<bool, EditorError> {
        let Some(ranking) = self.finder.finder.finish_rank(done) else {
            return Ok(false);
        };
        let Some(node) = self.finder.node else {
            return Ok(false);
        };
        let (rows, paths): (Vec<Row>, Vec<PathBuf>) = ranking
            .matches
            .into_iter()
            .map(|ranked| {
                let row = Row::new(ranked.path.to_string_lossy()).matched(ranked.matched);
                (row, ranked.path)
            })
            .unzip();
        self.finder.paths = paths;
        if self.finder.shown.as_deref() != Some(self.finder.asked.as_str()) {
            // With no items, the palette has no selection to keep.
            Palette::set_items(tree, node, Vec::<Row>::new())?;
            self.finder.shown = Some(self.finder.asked.clone());
        }
        Palette::set_items(tree, node, rows)?;
        Ok(true)
    }

    /// Stops waiting for the read of the folder's files, whose job
    /// panicked, which is a bug: the finder says they could not be read.
    ///
    /// # Errors
    ///
    /// The tree's errors, which would be a bug in the workbench.
    pub fn forget_index(&mut self, tree: &mut Tree) -> Result<(), EditorError> {
        if !self.finder.finder.is_reading() {
            return Ok(());
        }
        self.finder.finder.stop_read();
        if let Some(node) = self.finder.node
            && self.finder.finder.index().is_none()
        {
            Palette::set_empty_text(tree, node, FILES_UNREAD)?;
        }
        Ok(())
    }

    /// Acts on the finder's actions among `actions`: ranks its query anew
    /// as it changes, opens the file chosen, which it asks of the owner,
    /// and closes on Escape.
    pub(super) fn act_finder(
        &mut self,
        tree: &mut Tree,
        actions: &[Action],
    ) -> Result<Vec<Request>, EditorError> {
        let Some(node) = self.finder.node else {
            return Ok(Vec::new());
        };
        let mut requests = Vec::new();
        for &action in actions {
            if Palette::field(tree, node) == Some(action.node) && action.kind == ActionKind::Change
            {
                let query = Palette::query(tree, node).unwrap_or_default().to_owned();
                requests.extend(self.finder.rank(&query));
            } else if action.node == node {
                match action.kind {
                    ActionKind::Activate => {
                        let chosen = Palette::selected(tree, node)
                            .and_then(|index| self.finder.paths.get(index).cloned());
                        let root = self
                            .explorer
                            .files()
                            .map(|files| files.folder().root().to_path_buf());
                        self.finder.close(tree)?;
                        if let (Some(path), Some(root)) = (chosen, root) {
                            self.reveal = None;
                            requests.push(Request::Open(root.join(path)));
                        }
                        break;
                    }
                    ActionKind::Dismiss => {
                        self.finder.close(tree)?;
                        break;
                    }
                    _ => {}
                }
            }
        }
        Ok(requests)
    }
}
