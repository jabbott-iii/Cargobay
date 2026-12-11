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

//! What the unit tests share: a scratch folder of their own, and absolute
//! paths spelled for the OS the tests run on.

use std::fs;
use std::path::{Path, PathBuf};

use cargobay_core::path;

/// A folder of a test's own under the temporary folder, removed when
/// dropped. It holds a home folder with a project in it, and a user data
/// folder.
///
/// It is held by its canonical path as [`path::canonicalize`] spells it,
/// which is how the app holds a folder and finds a file's buffer.
/// `std::fs::canonicalize` spells it differently on Windows, with the
/// verbatim prefix (`\\?\C:\…`), so no buffer would be found by it.
#[derive(Debug)]
pub(crate) struct Scratch {
    root: PathBuf,
}

impl Scratch {
    /// Makes the folder for the test `name`, empty, with `home/project`
    /// and `data` in it.
    pub(crate) fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("cargobay-app-{name}-{}", std::process::id()));
        // A folder left by a run that stopped early is not this run's.
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("home").join("project")).expect("the scratch folder");
        fs::create_dir_all(root.join("data")).expect("the data folder");
        let root = path::canonicalize(&root).expect("the scratch folder resolves");
        Self { root }
    }

    /// The home folder.
    pub(crate) fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// The project, a folder in the home folder.
    pub(crate) fn project(&self) -> PathBuf {
        self.home().join("project")
    }

    /// The user data folder, which holds `trust.toml` and `sessions/`.
    pub(crate) fn data(&self) -> PathBuf {
        self.root.join("data")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // Best effort: the temporary folder is the system's to clean too.
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The Unix-style absolute `path`, such as `/home/me`, as an absolute path
/// here. Where Windows' path rules apply, `/home/me` has no drive and is
/// not absolute; there it is `C:\home\me`. Decided at run time, as the
/// binary has no platform `cfg` (`AGENTS.md` rule 5).
pub(crate) fn absolute_path(path: &str) -> PathBuf {
    if Path::new("/").is_absolute() {
        PathBuf::from(path)
    } else {
        PathBuf::from(format!("C:{}", path.replace('/', r"\")))
    }
}
