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

//! The backend of a system that has no window yet: every system but Linux,
//! until macOS (M11.7, M11.8) and Windows (M12.1, M12.2) get theirs.
//!
//! New in Cargobay. Opening a window fails with [`Error::Unsupported`], so
//! no window, and no waker, ever exists here: both types are empty, and
//! their methods cannot be called. The user's and the tools' folders, the
//! file metadata a save checks, the opens of a file that a read uses, and
//! a folder watcher (M4.21), fail the same way.

use core::convert::Infallible;
use std::path::{Path, PathBuf};
use std::time::Instant;

use cargobay_core::geom::{DeviceRect, DeviceSize, Scale};

use crate::Error;
use crate::clipboard::Selection;
use crate::events::Event;
use crate::file::{Acl, Metadata, NewFile, Owner};
use crate::paths::UserDirs;
use crate::surface::Pixels;
use crate::window::{CursorShape, WindowConfig};

/// The error for `what`, which this system does not have yet.
fn unsupported(what: &'static str) -> Error {
    Error::Unsupported {
        what,
        os: std::env::consts::OS,
    }
}

/// Fails: this system has no user folders yet.
pub(crate) fn user_dirs() -> Result<UserDirs, Error> {
    Err(unsupported("user folders"))
}

/// Fails: this system has no tool folders yet.
pub(crate) fn android_sdk() -> Result<PathBuf, Error> {
    Err(unsupported("tool folders"))
}

/// Fails: this system has no tool folders yet.
pub(crate) fn rustup_home() -> Result<PathBuf, Error> {
    Err(unsupported("tool folders"))
}

/// Fails: this system has no file metadata yet.
pub(crate) fn file_metadata(_path: &Path) -> Result<Metadata, Error> {
    Err(unsupported("file metadata"))
}

/// Fails: this system has no file metadata yet.
pub(crate) fn new_file_owner(_folder: &Path) -> Result<Owner, Error> {
    Err(unsupported("file metadata"))
}

/// Fails: this system has no file metadata yet.
pub(crate) fn open_file_metadata(_file: &std::fs::File) -> Result<Metadata, Error> {
    Err(unsupported("file metadata"))
}

/// Fails: this system has no file metadata, and so no owners, yet.
pub(crate) fn process_owner() -> Result<Owner, Error> {
    Err(unsupported("file metadata"))
}

/// Fails: this system has no file metadata, and so no access control
/// lists, yet.
pub(crate) fn file_acl(_path: &Path) -> Result<Option<Acl>, Error> {
    Err(unsupported("file metadata"))
}

/// A folder held open, which cannot exist here.
#[derive(Debug)]
pub(crate) struct Root {
    never: Infallible,
}

/// Fails: this system has no opens beneath a folder yet, so it holds no
/// folder open to open beneath.
pub(crate) fn hold_root(_path: &Path) -> Result<Root, Error> {
    Err(unsupported("opens beneath a folder"))
}

/// Cannot be called: no [`Root`] exists here.
pub(crate) fn open_beneath(root: &Root, _relative: &Path) -> Result<std::fs::File, Error> {
    match root.never {}
}

/// Fails: this system has no opens of regular files yet.
pub(crate) fn open_regular(_path: &Path) -> Result<std::fs::File, Error> {
    Err(unsupported("opens of regular files"))
}

/// A file's place beneath a folder held open, which cannot exist here.
#[derive(Debug)]
pub(crate) struct Place {
    never: Infallible,
}

/// Cannot be called: no [`Root`] exists here.
pub(crate) fn place(root: &Root, _relative: &Path) -> Result<Place, Error> {
    match root.never {}
}

impl Place {
    pub(crate) fn look(&self) -> Result<Option<Metadata>, Error> {
        match self.never {}
    }

    pub(crate) fn open_to_write(&self) -> Result<std::fs::File, Error> {
        match self.never {}
    }

    pub(crate) fn create_beside(
        &self,
        _name: &std::ffi::OsStr,
        _new: NewFile,
    ) -> Result<std::fs::File, Error> {
        match self.never {}
    }

    pub(crate) fn replace_with(&self, _name: &std::ffi::OsStr) -> Result<(), Error> {
        match self.never {}
    }

    pub(crate) fn remove_beside(&self, _name: &std::ffi::OsStr) -> Result<(), Error> {
        match self.never {}
    }

    pub(crate) fn sync_folder(&self) -> Result<(), Error> {
        match self.never {}
    }
}

/// Fails: this system has no file metadata, and so no permission bits,
/// yet.
pub(crate) fn set_permissions(_file: &std::fs::File, _permissions: u32) -> Result<(), Error> {
    Err(unsupported("file metadata"))
}

/// A window that cannot exist.
pub(crate) struct Window {
    never: Infallible,
}

impl Window {
    /// Fails: this system has no window yet.
    pub(crate) fn open(_config: &WindowConfig) -> Result<Self, Error> {
        Err(unsupported("window"))
    }

    pub(crate) fn set_title(&mut self, _title: &str) {
        match self.never {}
    }

    pub(crate) fn size(&self) -> DeviceSize {
        match self.never {}
    }

    pub(crate) fn scale(&self) -> Scale {
        match self.never {}
    }

    pub(crate) fn set_cursor(&mut self, _shape: CursorShape) {
        match self.never {}
    }

    pub(crate) fn is_focused(&self) -> bool {
        match self.never {}
    }

    pub(crate) fn wait_events(
        &mut self,
        _deadline: Option<Instant>,
        _events: &mut Vec<Event>,
    ) -> Result<(), Error> {
        match self.never {}
    }

    pub(crate) fn waker(&self) -> Waker {
        match self.never {}
    }

    pub(crate) fn present(
        &mut self,
        _pixels: &Pixels<'_>,
        _damage: &[DeviceRect],
    ) -> Result<(), Error> {
        match self.never {}
    }

    pub(crate) fn set_selection(&mut self, _selection: Selection, _text: &str) {
        match self.never {}
    }

    pub(crate) fn request_selection(&mut self, _selection: Selection) {
        match self.never {}
    }
}

/// A waker of a window or watcher that cannot exist.
#[derive(Clone)]
pub(crate) struct Waker {
    never: Infallible,
}

impl Waker {
    pub(crate) fn wake(&self) {
        match self.never {}
    }
}

/// A folder watcher, which cannot exist here.
pub(crate) struct Watcher {
    never: Infallible,
}

impl Watcher {
    /// Fails: this system has no file watching yet.
    pub(crate) fn new() -> Result<Self, Error> {
        Err(unsupported("file watching"))
    }

    pub(crate) fn watch(&mut self, _folder: &Path) -> Result<i32, Error> {
        match self.never {}
    }

    pub(crate) fn unwatch(&mut self, _wd: i32) -> Result<(), Error> {
        match self.never {}
    }

    pub(crate) fn wait(
        &mut self,
        _deadline: Option<Instant>,
        _events: &mut Vec<crate::watch::Event>,
    ) -> Result<(), Error> {
        match self.never {}
    }

    pub(crate) fn waker(&self) -> Waker {
        match self.never {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_does_not_open_and_says_why() {
        let error = Window::open(&WindowConfig::default()).err();
        assert!(
            matches!(
                error,
                Some(Error::Unsupported { what: "window", os }) if os == std::env::consts::OS
            ),
            "{error:?}"
        );
    }

    #[test]
    fn the_folders_are_not_found_and_say_why() {
        let os = std::env::consts::OS;
        assert!(
            matches!(user_dirs(), Err(Error::Unsupported { what: "user folders", os: o }) if o == os)
        );
        for found in [android_sdk(), rustup_home()] {
            assert!(
                matches!(found, Err(Error::Unsupported { what: "tool folders", os: o }) if o == os),
                "{found:?}"
            );
        }
    }

    #[test]
    fn no_watcher_is_made_and_it_says_why() {
        let found = Watcher::new().err();
        assert!(
            matches!(
                found,
                Some(Error::Unsupported { what: "file watching", os }) if os == std::env::consts::OS
            ),
            "{found:?}"
        );
    }

    #[test]
    fn file_metadata_is_not_read_and_says_why() {
        let os = std::env::consts::OS;
        let here = Path::new(".");
        let found = file_metadata(here);
        assert!(
            matches!(found, Err(Error::Unsupported { what: "file metadata", os: o }) if o == os),
            "{found:?}"
        );
        let found = new_file_owner(here);
        assert!(
            matches!(found, Err(Error::Unsupported { what: "file metadata", os: o }) if o == os),
            "{found:?}"
        );
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let opened = std::fs::File::open(manifest).expect("open a file to read");
        let found = open_file_metadata(&opened);
        assert!(
            matches!(found, Err(Error::Unsupported { what: "file metadata", os: o }) if o == os),
            "{found:?}"
        );
        let found = process_owner();
        assert!(
            matches!(found, Err(Error::Unsupported { what: "file metadata", os: o }) if o == os),
            "{found:?}"
        );
        let found = file_acl(here);
        assert!(
            matches!(found, Err(Error::Unsupported { what: "file metadata", os: o }) if o == os),
            "{found:?}"
        );
    }

    #[test]
    fn files_are_not_opened_and_say_why() {
        let os = std::env::consts::OS;
        let found = hold_root(Path::new("."));
        assert!(
            matches!(&found, Err(Error::Unsupported { what: "opens beneath a folder", os: o }) if *o == os),
            "{found:?}"
        );
        let found = open_regular(Path::new("Cargo.toml"));
        assert!(
            matches!(&found, Err(Error::Unsupported { what: "opens of regular files", os: o }) if *o == os),
            "{found:?}"
        );
    }
}
