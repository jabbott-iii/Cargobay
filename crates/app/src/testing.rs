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

//! What the unit tests share: a scratch folder of their own.

use std::fs;
use std::path::PathBuf;

/// A folder of a test's own under the temporary folder, by its canonical
/// path, removed when dropped. It holds a home folder with a project in
/// it, and a user data folder.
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
        let root = fs::canonicalize(&root).expect("the scratch folder resolves");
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
