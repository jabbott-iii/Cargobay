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

//! `workspace::trust`: untrusted by default, grants that persist and cover
//! the folders under them, and a file that is never overwritten when it
//! cannot be used (M4.7, ADR-0014, ADR-0067); the root folder, the home
//! folder and the folders that hold it never trusted, a home folder that
//! is not absolute left out, and the check of a folder before it is
//! trusted on the real file system (M4.14, ADR-0070, ADR-0077,
//! ADR-0078).

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use cargobay_core::log;
use cargobay_workspace::WorkspaceError;
use cargobay_workspace::folder::Folder;
use cargobay_workspace::trust::{self, Concern, Refusal, TrustStore, Verdict, Warning};

/// A fresh scratch folder for one test, with `data/` for the store and
/// `work/` for folders, removed when it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("cargobay-trust-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("work")).expect("make the work folder");
        Scratch(dir)
    }

    /// The user data folder, which does not exist until a grant is saved.
    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    /// The folder `work/<path>`, made and opened.
    fn folder(&self, path: &str) -> Folder {
        let dir = self.0.join("work").join(path);
        fs::create_dir_all(&dir).expect("make the folder");
        Folder::open(dir).expect("open the folder")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The Unix-style absolute `path`, such as `/g/1`, spelled as an absolute
/// path here and quoted as a TOML string. Where Windows' path rules apply,
/// `/g/1` has no drive and is not absolute, so a trust file refuses it;
/// there it is `C:\g\1`. Decided at run time, as `workspace` has no
/// platform `cfg` (`AGENTS.md` rule 5).
fn toml_path(path: &str) -> String {
    let spelled = if Path::new("/").is_absolute() {
        path.to_string()
    } else {
        format!("C:{}", path.replace('/', r"\"))
    };
    format!("\"{}\"", spelled.replace('\\', r"\\"))
}

#[test]
fn a_folder_is_untrusted_until_it_is_trusted() {
    let scratch = Scratch::new("default");
    let store = TrustStore::load(&scratch.data(), None);
    assert!(store.problem().is_none());
    assert!(store.grants().is_empty());
    assert!(!store.is_trusted(&scratch.folder("repo")));
    assert_eq!(store.file(), scratch.data().join(trust::FILE_NAME));
}

#[test]
fn a_grant_persists_and_covers_the_folders_under_it() {
    let scratch = Scratch::new("persist");
    let repo = scratch.folder("repo");
    let mut store = TrustStore::load(&scratch.data(), None);
    store.trust(&repo).unwrap();
    assert!(store.is_trusted(&repo));

    // A later run reads it back.
    let store = TrustStore::load(&scratch.data(), None);
    assert!(store.problem().is_none(), "{:?}", store.problem());
    assert_eq!(store.grants(), [repo.root().to_path_buf()]);
    assert!(store.is_trusted(&repo));
    let inner = scratch.folder("repo/crates/core");
    assert!(store.is_trusted(&inner), "a folder inside a grant");
    assert_eq!(store.grant_for(&inner), Some(repo.root()));
    assert!(
        !store.is_trusted(&scratch.folder("repo-other")),
        "a sibling sharing a prefix"
    );
    assert!(!store.is_trusted(&scratch.folder("")), "the folder above");

    let text = fs::read_to_string(store.file()).unwrap();
    assert!(
        text.starts_with("# The folders the user trusts (ADR-0014)."),
        "{text}"
    );
    assert!(text.contains("version = 1\n"), "{text}");
}

#[test]
fn trusting_a_trusted_folder_writes_nothing_and_the_nearest_grant_wins() {
    let scratch = Scratch::new("nearest");
    let mut store = TrustStore::load(&scratch.data(), None);
    let outer = scratch.folder("a");
    let inner = scratch.folder("a/b");
    store.trust(&inner).unwrap();
    store.trust(&outer).unwrap();
    let written = fs::read(store.file()).unwrap();
    store.trust(&scratch.folder("a/b/c")).unwrap();
    assert_eq!(fs::read(store.file()).unwrap(), written, "already trusted");
    assert_eq!(store.grants().len(), 2);
    assert_eq!(
        store.grant_for(&scratch.folder("a/b/c")),
        Some(inner.root())
    );
}

#[test]
fn revoking_removes_one_grant_exactly() {
    let scratch = Scratch::new("revoke");
    let mut store = TrustStore::load(&scratch.data(), None);
    let outer = scratch.folder("a");
    let inner = scratch.folder("a/b");
    store.trust(&inner).unwrap();
    store.trust(&outer).unwrap();
    assert!(store.revoke(outer.root()).unwrap());
    assert!(!store.is_trusted(&outer));
    assert!(store.is_trusted(&inner), "its own grant stays");
    assert!(
        !store.revoke(outer.root()).unwrap(),
        "no such grant any more"
    );
    assert!(!store.revoke(&scratch.0.join("never")).unwrap());
    let reread = TrustStore::load(&scratch.data(), None);
    assert_eq!(reread.grants(), [inner.root().to_path_buf()]);
}

#[test]
fn a_grant_another_store_saved_since_is_kept() {
    let scratch = Scratch::new("merge");
    let mut first = TrustStore::load(&scratch.data(), None);
    let mut second = TrustStore::load(&scratch.data(), None);
    first.trust(&scratch.folder("one")).unwrap();
    second.trust(&scratch.folder("two")).unwrap();
    let reread = TrustStore::load(&scratch.data(), None);
    assert_eq!(reread.grants().len(), 2, "{:?}", reread.grants());
    assert_eq!(second.grants().len(), 2, "the store holds what is on disk");
}

#[test]
fn a_file_that_cannot_be_used_grants_nothing_and_is_never_overwritten() {
    for (name, text) in [
        ("newer", "version = 2\nfolders = [\"/x\"]\n"),
        ("broken", "version = 1\nfolders = [\"/x\"\n"),
        ("relative", "version = 1\nfolders = [\"x\"]\n"),
        ("noversion", "folders = [\"/x\"]\n"),
    ] {
        let scratch = Scratch::new(name);
        fs::create_dir_all(scratch.data()).unwrap();
        let file = scratch.data().join(trust::FILE_NAME);
        fs::write(&file, text).unwrap();
        let mut store = TrustStore::load(&scratch.data(), None);
        assert!(store.problem().is_some(), "{name}");
        assert!(store.grants().is_empty(), "{name}");
        let error = store.trust(&scratch.folder("repo")).unwrap_err();
        assert!(
            matches!(error, WorkspaceError::Unwritable { .. }),
            "{name}: {error}"
        );
        assert!(error.to_string().contains("trust.toml"), "{error}");
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            text,
            "{name}: unchanged"
        );
        assert!(!store.is_trusted(&scratch.folder("repo")), "{name}");
        // Once the user removes it, trusting works.
        fs::remove_file(&file).unwrap();
        store.trust(&scratch.folder("repo")).unwrap();
        assert!(store.problem().is_none());
    }
}

#[test]
fn a_store_past_its_limits_is_refused() {
    let scratch = Scratch::new("limits");
    fs::create_dir_all(scratch.data()).unwrap();
    let file = scratch.data().join(trust::FILE_NAME);
    let mut text = String::from("version = 1\nfolders = [");
    for n in 0..trust::MAX_GRANTS {
        text.push_str(&format!("{}, ", toml_path(&format!("/g/{n}"))));
    }
    text.push_str("]\n");
    fs::write(&file, &text).unwrap();
    let mut store = TrustStore::load(&scratch.data(), None);
    assert_eq!(store.grants().len(), trust::MAX_GRANTS);
    assert!(matches!(
        store.trust(&scratch.folder("repo")),
        Err(WorkspaceError::TooManyGrants { limit: 4096 })
    ));
    assert_eq!(fs::read_to_string(&file).unwrap(), text);

    let big = vec![b' '; usize::try_from(trust::MAX_FILE_BYTES).unwrap() + 1];
    assert!(matches!(
        trust::parse(&big, &file),
        Err(WorkspaceError::TooLarge { .. })
    ));
}

/// Makes a symbolic link at `at` to `target`, or says why it cannot.
fn link(target: &Path, at: &Path) -> Result<(), String> {
    // `fs::soft_link` is deprecated in favour of one function per OS, but
    // those would need a platform `cfg`, which `workspace` must not have
    // (`AGENTS.md` rule 5); this one works wherever links do.
    #[allow(deprecated)]
    fs::soft_link(target, at).map_err(|error| error.to_string())
}

#[test]
fn a_link_out_of_a_trusted_folder_is_not_trusted() {
    let scratch = Scratch::new("link");
    let mut store = TrustStore::load(&scratch.data(), None);
    let trusted = scratch.folder("trusted");
    let outside = scratch.folder("outside");
    store.trust(&trusted).unwrap();
    let at = trusted.root().join("escape");
    if let Err(reason) = link(outside.root(), &at) {
        let _ = writeln!(
            io::stderr(),
            "SKIPPED: a_link_out_of_a_trusted_folder_is_not_trusted: no link: {reason}"
        );
        return;
    }
    // On Windows `link` makes a file link, which Windows does not follow
    // to a directory (`core::path::canonicalize`'s errors).
    if let Err(error) = fs::read_dir(&at) {
        let _ = writeln!(
            io::stderr(),
            "SKIPPED: a_link_out_of_a_trusted_folder_is_not_trusted: the link to a directory \
             cannot be followed here: {error}"
        );
        return;
    }
    // Opened through the link, the folder is the link's target.
    let through = Folder::open(&at).unwrap();
    assert_eq!(through.root(), outside.root());
    assert!(!store.is_trusted(&through));
}

/// Says on standard error, as the gate counts it, that `test` skipped.
fn skipped(test: &str, reason: &str) {
    let _ = writeln!(io::stderr(), "SKIPPED: {test}: {reason}");
}

/// The root folder of the file system that holds `dir`: `/` on Unix.
fn root_of(dir: &Path) -> Folder {
    let root = dir.ancestors().last().expect("a path has a first ancestor");
    Folder::open(root).expect("open the root folder")
}

/// Whether `result` is the refusal of `folder` for `refusal`.
fn refused(result: Result<(), WorkspaceError>, folder: &Folder, refusal: Refusal) -> bool {
    matches!(
        result,
        Err(WorkspaceError::TrustRefused { path, refusal: why })
            if path == folder.root() && why == refusal
    )
}

#[test]
fn the_root_the_home_folder_and_a_folder_holding_it_are_never_trusted() {
    let scratch = Scratch::new("refused");
    let home = scratch.folder("home");
    let work = scratch.folder("");
    let root = root_of(&scratch.0);
    let mut store = TrustStore::load(&scratch.data(), Some(home.root()));
    for (folder, refusal) in [
        (&root, Refusal::Root),
        (&home, Refusal::Home),
        (&work, Refusal::HoldsHome),
    ] {
        assert_eq!(store.refusal(folder), Some(refusal));
        assert!(refused(store.trust(folder), folder, refusal), "{refusal:?}");
        assert!(!store.is_trusted(folder));
    }
    assert!(!store.file().exists(), "a refusal writes nothing");
    assert!(store.grants().is_empty());

    // A folder in the home folder, and one beside it, can be trusted.
    for name in ["home/repo", "elsewhere"] {
        let folder = scratch.folder(name);
        assert_eq!(store.refusal(&folder), None, "{name}");
        store.trust(&folder).unwrap();
        assert!(store.is_trusted(&folder), "{name}");
    }
}

#[test]
fn the_home_folder_reached_through_a_link_is_refused_by_its_canonical_path() {
    let scratch = Scratch::new("homelink");
    let home = scratch.folder("users/me");
    let at = scratch.0.join("home-link");
    if let Err(reason) = link(home.root(), &at) {
        skipped(
            "the_home_folder_reached_through_a_link_is_refused_by_its_canonical_path",
            &format!("no link: {reason}"),
        );
        return;
    }
    if let Err(error) = fs::read_dir(&at) {
        skipped(
            "the_home_folder_reached_through_a_link_is_refused_by_its_canonical_path",
            &format!("the link to a directory cannot be followed here: {error}"),
        );
        return;
    }
    // The home folder is given as the link, as `HOME` may name it.
    let mut store = TrustStore::load(&scratch.data(), Some(&at));
    let users = scratch.folder("users");
    assert!(refused(store.trust(&home), &home, Refusal::Home));
    assert!(refused(store.trust(&users), &users, Refusal::HoldsHome));
    assert_eq!(
        trust::check(&home, Some(&at)),
        Verdict::Refused(Refusal::Home)
    );
    store.trust(&scratch.folder("users/me/repo")).unwrap();
}

#[test]
fn with_no_home_folder_known_only_the_root_is_refused() {
    let scratch = Scratch::new("nohome");
    let mut store = TrustStore::load(&scratch.data(), None);
    let root = root_of(&scratch.0);
    assert!(refused(store.trust(&root), &root, Refusal::Root));
    let work = scratch.folder("");
    assert_eq!(store.refusal(&work), None);
    store.trust(&work).unwrap();
    assert!(store.is_trusted(&work));
}

#[test]
fn a_home_folder_through_a_missing_name_and_back_is_refused_where_it_leads() {
    let scratch = Scratch::new("homedots");
    let home = scratch.folder("users/me");
    // `missing` does not exist, so the path cannot be canonicalized; the
    // `..` after it cancels it, as it will once it is made.
    let given = scratch.0.join("work/users/missing/../me");
    let store = TrustStore::load(&scratch.data(), Some(&given));
    assert_eq!(store.refusal(&home), Some(Refusal::Home));
    assert_eq!(
        store.refusal(&scratch.folder("users")),
        Some(Refusal::HoldsHome)
    );
    assert_eq!(store.refusal(&scratch.folder("users/me/repo")), None);
    assert_eq!(
        trust::check(&home, Some(&given)),
        Verdict::Refused(Refusal::Home)
    );
}

#[test]
fn a_home_folder_that_is_not_absolute_refuses_only_the_root_and_is_logged() {
    let scratch = Scratch::new("relhome");
    let work = scratch.folder("");
    for home in [Path::new("."), Path::new("work"), Path::new("")] {
        let store = TrustStore::load(&scratch.data(), Some(home));
        assert_eq!(store.refusal(&root_of(&scratch.0)), Some(Refusal::Root));
        assert_eq!(store.refusal(&work), None, "{home:?}");
        assert!(matches!(
            trust::check(&work, Some(home)),
            Verdict::Allowed(_)
        ));
        let needle = format!(
            "the home folder `{}` is not an absolute path",
            home.display()
        );
        assert!(
            log::tail(64).iter().any(|line| line.contains(&needle)),
            "{needle}"
        );
    }
}

#[test]
fn a_grant_of_a_folder_never_trusted_trusts_nothing_is_logged_and_can_be_revoked() {
    let scratch = Scratch::new("handwritten");
    let users = scratch.folder("users");
    let home = scratch.folder("users/me");
    let other = scratch.folder("other");
    // Grants written while no home folder was known, as a hand-written
    // file could hold them: the inner one first, or the outer one would
    // already cover it.
    let mut before = TrustStore::load(&scratch.data(), None);
    for folder in [&home, &users, &other] {
        before.trust(folder).unwrap();
    }

    log::set_stderr(false);
    let mut store = TrustStore::load(&scratch.data(), Some(home.root()));
    assert!(store.problem().is_none());
    assert_eq!(store.grants().len(), 3, "kept in the file and the store");
    let repo = scratch.folder("users/me/repo");
    assert!(
        !store.is_trusted(&repo),
        "the two grants that cover it count for nothing"
    );
    assert_eq!(store.grant_for(&repo), None);
    assert!(!store.is_trusted(&home));
    assert_eq!(store.grant_for(&other), Some(other.root()));

    let logged = log::tail(200);
    for (grant, why) in [
        (&users, "it holds the home folder"),
        (&home, "it is the home folder"),
    ] {
        let wanted = format!(
            "`{}` in `{}` trusts nothing: {why}",
            cargobay_core::path::display(grant.root()),
            cargobay_core::path::display(store.file())
        );
        let line = logged
            .iter()
            .rev()
            .find(|line| line.contains(&wanted))
            .unwrap_or_else(|| panic!("not logged: {wanted}\n{}", logged.join("\n")));
        assert!(line.contains(" WARN "), "{line}");
    }

    // Trusting the folder in the home folder writes its own grant, since
    // the ones that cover it count for nothing.
    store.trust(&repo).unwrap();
    assert!(store.is_trusted(&repo));
    assert_eq!(store.grants().len(), 4);
    assert_eq!(store.grant_for(&repo), Some(repo.root()));

    // The refused grants can be revoked, and are gone from the file.
    assert!(store.revoke(users.root()).unwrap());
    assert!(store.revoke(home.root()).unwrap());
    let reread = TrustStore::load(&scratch.data(), Some(home.root()));
    let mut left = vec![other.root().to_path_buf(), repo.root().to_path_buf()];
    left.sort();
    assert_eq!(reread.grants(), left);
}

#[test]
fn the_check_refuses_what_the_store_refuses() {
    let scratch = Scratch::new("checkrefused");
    let home = scratch.folder("home");
    for (folder, refusal) in [
        (root_of(&scratch.0), Refusal::Root),
        (scratch.folder("home"), Refusal::Home),
        (scratch.folder(""), Refusal::HoldsHome),
    ] {
        assert_eq!(
            trust::check(&folder, Some(home.root())),
            Verdict::Refused(refusal)
        );
    }
    assert_eq!(
        trust::check(&root_of(&scratch.0), None),
        Verdict::Refused(Refusal::Root)
    );
    assert!(matches!(
        trust::check(&scratch.folder("home/repo"), Some(home.root())),
        Verdict::Allowed(_)
    ));
}

/// The warnings `verdict` holds about `folder`, and those about others.
fn split(verdict: &Verdict, folder: &Path) -> (Vec<Concern>, Vec<Warning>) {
    let Verdict::Allowed(warnings) = verdict else {
        panic!("refused: {verdict:?}");
    };
    let (mine, others): (Vec<&Warning>, Vec<&Warning>) = warnings
        .iter()
        .partition(|warning| warning.folder == folder);
    (
        mine.into_iter().map(|warning| warning.concern).collect(),
        others.into_iter().cloned().collect(),
    )
}

#[test]
fn the_check_warns_about_a_folder_others_may_write_on_the_real_file_system() {
    let scratch = Scratch::new("check");
    let folder = scratch.folder("shared");
    if cargobay_platform::file::process_owner().is_err() {
        // This system's metadata cannot be read yet: one warning, about
        // the folder itself.
        assert_eq!(
            trust::check(&folder, None),
            Verdict::Allowed(vec![Warning {
                folder: folder.root().to_path_buf(),
                concern: Concern::NotSupported,
            }])
        );
        return;
    }
    // Read-only, a folder this process made can be changed by no one else:
    // `set_readonly(true)` clears every write bit on Unix.
    let mut permissions = fs::metadata(folder.root()).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(folder.root(), permissions.clone()).unwrap();
    let alone = trust::check(&folder, None);
    let (mine, above) = split(&alone, folder.root());
    assert_eq!(mine, [], "{alone:?}");
    assert!(
        above
            .iter()
            .all(|warning| folder.root().starts_with(&warning.folder)),
        "every warning is about a folder on its path: {above:?}"
    );

    // Writable by others, it warns about that alone; the folders above warn
    // as before.
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the test makes the folder writable by everyone, which on Unix this does"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(folder.root(), permissions).unwrap();
    let shared = trust::check(&folder, None);
    let (mine, others) = split(&shared, folder.root());
    assert_eq!(mine, [Concern::OthersWrite], "{shared:?}");
    assert_eq!(others, above);
}
