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

//! The explorer's parts in the side panel: the open editors and the open
//! folder's files (M4.13, ADR-0070).

use std::path::Path;

use cargobay_core::input::{InputEvent, MouseButton};
use cargobay_ui::input::{Action, ActionKind};
use cargobay_ui::layout::Length;
use cargobay_ui::widgets::{self, Collection, Control, Eyebrow, Row};
use cargobay_ui::{Node, NodeId, Tree, UiError};
use cargobay_workspace::files::{self, EntryKind, FileTree, ReadDirDone, ReadDirJob};
use cargobay_workspace::folder::Folder;

use super::groups::set_hidden;
use super::{Request, emitted, name_of, selected_row};
use crate::EditorError;

/// The explorer's nodes, the open folder's tree of files, and the rows its
/// tree view shows.
#[derive(Debug)]
pub(super) struct Explorer {
    open_title: NodeId,
    open_list: NodeId,
    files_title: NodeId,
    files_node: NodeId,
    files: Option<FileTree>,
    /// What [`FileTree::rows`] gave last, which the tree view shows.
    rows: Vec<files::Row>,
    /// The open editor the list was last made to select: the user's own
    /// moves in the list stay until another editor shows.
    shown: Option<usize>,
}

impl Explorer {
    /// Inserts the explorer's parts, hidden, into the side panel `side`:
    /// the open editors before `side_text`, its line that says no folder
    /// is open, and the files after it.
    pub(super) fn insert(
        tree: &mut Tree,
        side: NodeId,
        side_text: NodeId,
    ) -> Result<Self, UiError> {
        let at = tree
            .children(side)
            .and_then(|children| children.iter().position(|&node| node == side_text))
            .ok_or(UiError::UnknownNode { id: side_text })?;
        let open_title = tree.insert_at(side, at, hidden(Eyebrow::new("Open editors").node()))?;
        let mut list = hidden(Collection::list("Open editors", Vec::<Row>::new()).node());
        // As tall as its rows, so that the files have the rest.
        list.style.height = Length::Content;
        let open_list = tree.insert_at(side, at + 1, list)?;
        let files_title = tree.insert(side, hidden(Eyebrow::new("Files").node()))?;
        let files_node = tree.insert(
            side,
            hidden(Collection::tree_view("Files", Vec::<Row>::new()).node()),
        )?;
        Ok(Self {
            open_title,
            open_list,
            files_title,
            files_node,
            files: None,
            rows: Vec::new(),
            shown: None,
        })
    }

    /// The open folder's tree of files, if a folder is open.
    pub(super) const fn files(&self) -> Option<&FileTree> {
        self.files.as_ref()
    }

    /// The tree view of the files.
    pub(super) const fn files_node(&self) -> NodeId {
        self.files_node
    }

    /// The list of open editors.
    pub(super) const fn open_node(&self) -> NodeId {
        self.open_list
    }

    /// Opens `folder`, in place of the folder open, named in the tree view
    /// by its name, and returns the read of its top folder.
    pub(super) fn open(
        &mut self,
        tree: &mut Tree,
        folder: Folder,
    ) -> Result<Option<ReadDirJob>, EditorError> {
        let name = name_of(folder.root());
        let mut files = FileTree::new(folder);
        let job = files.expand(Path::new(""))?;
        self.files = Some(files);
        self.rows.clear();
        widgets::update(tree, self.files_node, |files: &mut Collection| {
            files.set_name(name);
            files.set_model(Vec::<Row>::new());
        })?;
        Ok(job)
    }

    /// Keeps what a read found, and shows the rows again if it was used.
    pub(super) fn finish(&mut self, tree: &mut Tree, done: ReadDirDone) -> Result<bool, UiError> {
        let Some(files) = &mut self.files else {
            return Ok(false);
        };
        if !files.finish(done) {
            return Ok(false);
        }
        self.refresh(tree)?;
        Ok(true)
    }

    /// Acts on the tree view's `actions`, from `event`, `None` for one the
    /// tree blocked: opens or closes the selected folder, and asks to read
    /// it or to open the selected file.
    pub(super) fn act(
        &mut self,
        tree: &mut Tree,
        actions: &[Action],
        event: Option<&InputEvent>,
    ) -> Result<Vec<Request>, EditorError> {
        let mut requests = Vec::new();
        let node = self.files_node;
        let expand = emitted(actions, node, ActionKind::Expand);
        let collapse = emitted(actions, node, ActionKind::Collapse);
        let activate =
            emitted(actions, node, ActionKind::Activate) || pressed_row(tree, node, event);
        let (Some(files), Some(row)) = (
            &mut self.files,
            selected_row(tree, node).and_then(|index| self.rows.get(index)),
        ) else {
            return Ok(requests);
        };
        let folder = row.kind == EntryKind::Folder;
        // A press on a chevron opens or closes its folder, and selects it:
        // it is not a press on the row too.
        let open = folder && (expand || (activate && !collapse && !row.expanded));
        let close = folder && (collapse || (activate && !expand && row.expanded));
        if open {
            if let Some(job) = files.expand(&row.path)? {
                requests.push(Request::ReadDir(job));
            }
        } else if close {
            files.collapse(&row.path);
        } else if activate && row.kind == EntryKind::File {
            requests.push(Request::Open(files.folder().root().join(&row.path)));
        } else {
            return Ok(requests);
        }
        if open || close {
            self.refresh(tree)?;
        }
        Ok(requests)
    }

    /// The place among the open editors of the one the user chose, by
    /// Enter or a press, among `actions` from `event`, `None` for one the
    /// tree blocked.
    pub(super) fn chosen_editor(
        &self,
        tree: &Tree,
        actions: &[Action],
        event: Option<&InputEvent>,
    ) -> Option<usize> {
        let node = self.open_list;
        (emitted(actions, node, ActionKind::Activate) || pressed_row(tree, node, event))
            .then(|| selected_row(tree, node))
            .flatten()
    }

    /// Shows the explorer's parts as the side panel's view, `explorer`
    /// when it is the Explorer, says: the open editors, `names`, while any
    /// is open, selecting the one at `selected` when it is another than
    /// last time or the names changed, and the files while a folder is
    /// open.
    pub(super) fn sync(
        &mut self,
        tree: &mut Tree,
        explorer: bool,
        names: &[&str],
        selected: Option<usize>,
    ) -> Result<(), UiError> {
        let editors = explorer && !names.is_empty();
        set_hidden(tree, self.open_title, !editors)?;
        set_hidden(tree, self.open_list, !editors)?;
        let folder = explorer && self.files.is_some();
        set_hidden(tree, self.files_title, !folder)?;
        set_hidden(tree, self.files_node, !folder)?;
        let list = tree
            .widget::<Collection>(self.open_list)
            .ok_or(UiError::WrongWidget { id: self.open_list })?;
        let same = list.model_as::<Vec<Row>>().is_some_and(|rows| {
            rows.len() == names.len()
                && rows
                    .iter()
                    .zip(names)
                    .all(|(row, name)| row.label() == *name)
        });
        if same && self.shown == selected {
            return Ok(());
        }
        self.shown = selected;
        widgets::update(tree, self.open_list, |list: &mut Collection| {
            if !same && let Some(rows) = list.model_mut::<Vec<Row>>() {
                *rows = names.iter().map(|&name| Row::new(name)).collect();
            }
            if list.selected() != selected {
                list.select(selected);
            }
        })
    }

    /// Shows the tree's rows again, the selection staying on its entry.
    fn refresh(&mut self, tree: &mut Tree) -> Result<(), UiError> {
        let Some(files) = &self.files else {
            return Ok(());
        };
        let selected = selected_row(tree, self.files_node)
            .and_then(|index| self.rows.get(index))
            .map(|row| row.path.clone());
        self.rows = files.rows();
        let model = rows_of(&self.rows);
        let index = selected.and_then(|path| self.rows.iter().position(|row| row.path == path));
        widgets::update(tree, self.files_node, |files: &mut Collection| {
            if let Some(rows) = files.model_mut::<Vec<Row>>() {
                *rows = model;
            }
            if files.selected() != index {
                files.select(index);
            }
        })
    }
}

/// `node`, hidden.
fn hidden(node: Node) -> Node {
    Node {
        style: node.style.hidden(),
        ..node
    }
}

/// Whether `event` is a press of the primary button on a row of the
/// collection at `node`: a node in its body, which its rows are. A press
/// the tree blocked, `None`, is on no row.
pub(super) fn pressed_row(tree: &Tree, node: NodeId, event: Option<&InputEvent>) -> bool {
    let Some(&InputEvent::MouseDown {
        button: MouseButton::Left,
        position,
        ..
    }) = event
    else {
        return false;
    };
    tree.hit_test(position)
        .and_then(|hit| tree.parent(hit))
        .and_then(|body| tree.parent(body))
        == Some(node)
}

/// The tree view's rows for `rows`, which [`FileTree::rows`] gave: each
/// entry's name at its depth under its folder, a folder expanded or not,
/// and an ignored entry dimmed.
fn rows_of(rows: &[files::Row]) -> Vec<Row> {
    // The open folder at each depth on the way to the row, by its place.
    let mut folders: Vec<usize> = Vec::new();
    rows.iter()
        .enumerate()
        .map(|(index, entry)| {
            folders.truncate(entry.depth);
            let mut row = Row::new(name_of(&entry.path))
                .depth(u16::try_from(entry.depth).unwrap_or(u16::MAX))
                .dimmed(entry.ignored);
            if let Some(&parent) = folders.last() {
                row = row.parent(parent);
            }
            if entry.kind == EntryKind::Folder {
                row = row.expanded(entry.expanded);
                folders.push(index);
            }
            row
        })
        .collect()
}
