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

//! The editor view, modal keymaps (including vim mode) and all panels.
//!
//! Specification: `docs/subsystems/editor.md` and
//! `docs/subsystems/vim-mode.md`.
//!
//! Today it has the [`shell`]: the window's frame around the editor, in
//! jabbott.dev's look, built in a `ui` tree and answering its events
//! through `ui` alone, so any frontend can show it (M3.4, ADR-0060); the
//! editor [`view`]: a rope's text with its gutter, cursors, selections,
//! current line, soft wrap and scrolling, which lays out only the lines on
//! screen, in a `ui` tree too (M4.1, ADR-0063); and named [`command`]s
//! with the [`keymap`]s that bind keys to them, read from TOML layers, and
//! the modal engine that resolves keys as they go down, which the shell
//! runs its shortcuts through (M4.6, ADR-0064); [`edit`]ing, an editor
//! over an open buffer of `cargobay_workspace::buffers` that runs the
//! editing commands on every cursor at once (M4.2, ADR-0065, ADR-0077);
//! the [`workbench`]: the shell with the explorer, editor groups side by
//! side with their tabs, the trust prompt and the save question (M4.13,
//! ADR-0070); and [`find`] and replace in a file, the jobs of each
//! group's find widget, which its owner runs on a worker (M4.16,
//! ADR-0088). The view's, the registry's, the keymap reader's, the
//! editor's and most of the workbench's errors are [`EditorError`]s; the
//! shell's, and the workbench's while it builds and updates the shell,
//! are `ui`'s. The other panels' content comes with their tasks, and the
//! binary shows the workbench from M4.3.

// rustdoc does not apply the workspace `unsafe_code = "deny"` to doc tests,
// so this forbids `unsafe` in them, README examples included (ADR-0036).
// `cargo xtask unsafe-audit` enforces that this line is here.
#![doc(test(attr(forbid(unsafe_code))))]

// The README's examples are compiled as doc tests too.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

pub mod command;
pub mod edit;
mod error;
pub mod find;
pub mod keymap;
pub mod shell;
pub mod view;
pub mod workbench;

pub use error::EditorError;
