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

//! The editor groups: their nodes, side by side in the editor area with a
//! splitter between each two, and the editors each holds (M4.13).
//!
//! A tree cannot move a node to another parent, so a change in the number
//! of groups builds every group's nodes again, and each editor's view in
//! its new group, keeping what the view showed ([`Editor::rebuild`]).

use cargobay_ui::a11y::{Role, Semantics};
use cargobay_ui::layout::{Axis, Style};
use cargobay_ui::theme::Token;
use cargobay_ui::widgets::{Control, Splitter, TabKind, TabStrip};
use cargobay_ui::{Node, NodeId, Tree, UiError};
use cargobay_workspace::buffers::{Buffer, BufferId};

use crate::EditorError;
use crate::edit::{Editor, Kept};

use super::EditorSettings;
use super::find_widget::Find;
use crate::shell::parts::{Edges, Surface};

/// Each first pane's share of a split of the groups still to place, by
/// how many there are, less one, so that every group is as wide as the
/// others: a half of two, a third of three, a quarter of four.
const SHARES: [f32; 3] = [1.0 / 2.0, 1.0 / 3.0, 1.0 / 4.0];

/// The node in the editor area that holds the groups: a row that fills
/// it, hidden until an editor opens.
pub(super) fn area() -> Node {
    Node::new(Style::row().fill().hidden())
}

/// The nodes of one group.
#[derive(Clone, Copy, Debug)]
pub(super) struct Nodes {
    /// The group: its tab strip over its body.
    pub(super) node: NodeId,
    /// Its tab strip.
    pub(super) tabs: NodeId,
    /// Where its editors' views are, the one it shows alone not hidden.
    pub(super) body: NodeId,
}

/// One editor of a group: the editor, the name its tab and view show, and
/// its serial number, which no other editor of the workbench has.
#[derive(Debug)]
pub(super) struct Slot {
    pub(super) editor: Editor,
    pub(super) name: String,
    pub(super) serial: u64,
}

/// A group of editors, shown as tabs.
#[derive(Debug)]
pub(super) struct Group {
    pub(super) node: NodeId,
    pub(super) tabs: NodeId,
    pub(super) body: NodeId,
    /// Its editors, in tab order.
    pub(super) slots: Vec<Slot>,
    /// The place of the editor it shows; 0 when it has none.
    pub(super) active: usize,
    /// Its find widget (M4.16).
    pub(super) find: Find,
}

impl Group {
    /// The group of `nodes` holding `slots`, showing the one at `active`,
    /// with `find`, its find widget.
    pub(super) fn new(nodes: Nodes, slots: Vec<Slot>, active: usize, find: Find) -> Self {
        Self {
            node: nodes.node,
            tabs: nodes.tabs,
            body: nodes.body,
            slots,
            active,
            find,
        }
    }
}

/// A group to build: its editors, the one it shows, and its find widget,
/// which keeps its panel and its query.
#[derive(Debug, Default)]
pub(super) struct GroupPlan {
    pub(super) slots: Vec<PlannedSlot>,
    pub(super) active: usize,
    pub(super) find: Find,
}

/// An editor to place in a group: one that was open, whose view is built
/// again, or a new one.
#[derive(Debug)]
pub(super) struct PlannedSlot {
    editor: Option<Editor>,
    pub(super) buffer: BufferId,
    name: String,
    serial: u64,
    kept: Kept,
}

impl PlannedSlot {
    /// A new editor of `buffer`, named `name`, showing what `kept` holds.
    pub(super) fn new(buffer: BufferId, name: String, serial: u64, kept: Kept) -> Self {
        Self {
            editor: None,
            buffer,
            name,
            serial,
            kept,
        }
    }

    /// The editor of `slot`, whose view showed what `kept` holds.
    pub(super) fn existing(slot: Slot, kept: Kept) -> Self {
        Self {
            buffer: slot.editor.buffer(),
            editor: Some(slot.editor),
            name: slot.name,
            serial: slot.serial,
            kept,
        }
    }

    /// Builds its view as the last child of `body`, over `buffer`, its
    /// buffer. A new editor takes `settings`' tab size, and its soft wrap
    /// unless what it keeps says otherwise; an editor built again keeps its
    /// own.
    pub(super) fn place(
        self,
        tree: &mut Tree,
        body: NodeId,
        buffer: &Buffer,
        settings: EditorSettings,
    ) -> Result<Slot, EditorError> {
        let editor = match self.editor {
            Some(mut editor) => {
                editor.rebuild(tree, body, &self.name, buffer, self.kept)?;
                editor
            }
            None => {
                let mut editor = Editor::insert(tree, body, self.name.clone(), buffer)?;
                editor.set_tab_size(settings.tab_size);
                let kept = Kept {
                    wrap: self.kept.wrap.or(Some(settings.soft_wrap)),
                    ..self.kept
                };
                editor.apply(tree, kept)?;
                editor
            }
        };
        Ok(Slot {
            editor,
            name: self.name,
            serial: self.serial,
        })
    }
}

/// Builds `count` groups side by side in `area`, each with an empty tab
/// strip over an empty body: one alone, or a split of the first and the
/// rest, a split again, until two are left.
pub(super) fn build(tree: &mut Tree, area: NodeId, count: usize) -> Result<Vec<Nodes>, UiError> {
    let mut built = Vec::with_capacity(count);
    let mut parent = area;
    for index in 0..count {
        let left = count - index;
        let share = left.checked_sub(2).and_then(|at| SHARES.get(at));
        let Some(&share) = share else {
            let node = tree.insert(parent, group(index))?;
            built.push(fill(tree, node)?);
            break;
        };
        let name = format!("Editor group {}", index + 1);
        let splitter = Splitter::new(Axis::Horizontal, name, share);
        let split = splitter.insert(tree, parent, group(index), Node::new(Style::row().fill()))?;
        let Some(&[first, _, rest]) = tree.children(split) else {
            return Err(UiError::UnknownNode { id: split });
        };
        built.push(fill(tree, first)?);
        parent = rest;
    }
    Ok(built)
}

/// The node of the group at `index`: a column on `panel`, a pane named by
/// its place from 1.
fn group(index: usize) -> Node {
    Node::new(Style::column().fill().clip())
        .with_semantics(Semantics::new(
            Role::Pane,
            format!("Editor group {}", index + 1),
        ))
        .with_widget(Surface {
            fill: Some(Token::Panel),
            edges: Edges::NONE,
        })
}

/// Inserts a group's empty tab strip and body into its node.
fn fill(tree: &mut Tree, node: NodeId) -> Result<Nodes, UiError> {
    let strip = TabStrip::new("Editors", TabKind::Content, Vec::new());
    let tabs = tree.insert(node, strip.node())?;
    let body = tree.insert(node, Node::new(Style::row().fill()))?;
    Ok(Nodes { node, tabs, body })
}

/// Hides the node `id`, or shows it, unless it is so already, so that a
/// node that does not change is not laid out or painted again.
pub(super) fn set_hidden(tree: &mut Tree, id: NodeId, hidden: bool) -> Result<(), UiError> {
    let style = *tree.style(id).ok_or(UiError::UnknownNode { id })?;
    if style.hidden != hidden {
        tree.set_style(id, Style { hidden, ..style })?;
    }
    Ok(())
}

/// Names a group's body, the panel its selected tab shows, for the
/// accessibility tree, unless it is so named already.
pub(super) fn name_body(tree: &mut Tree, body: NodeId, name: &str) -> Result<(), UiError> {
    let semantics = Semantics::new(Role::TabPanel, name);
    if tree.semantics(body) != Some(&semantics) {
        tree.set_semantics(body, semantics)?;
    }
    Ok(())
}
