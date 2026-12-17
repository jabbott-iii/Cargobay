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

//! The settings the binary reads, through `workspace::settings` (M4.7,
//! ADR-0067; M3.4, ADR-0060; M4.6, ADR-0064; M4.3, ADR-0082).
//!
//! [`schema`] declares the settings, and [`user_file`] reads the user's
//! `settings.toml` in the user's config folder
//! (`platform::paths::user_dirs`, on Linux `$XDG_CONFIG_HOME/cargobay`),
//! once, before the window opens, as `workspace::settings` reads it (at
//! most 1 MiB, `version = 1` or none). Of it, four keys and a table:
//!
//! ```toml
//! [ui]
//! side_panel = true    # whether the side panel shows at start
//! bottom_panel = true  # whether the bottom panel shows at start
//!
//! [editor]
//! soft_wrap = false    # whether editors wrap lines at their right edge
//! tab_size = 4         # the spaces Tab inserts, from 1 to 16
//!
//! [keymap.insert]      # the user's bindings, over the default keymap's
//! "ctrl+k ctrl+b" = "view.toggleSidePanel"
//! "ctrl+b" = ""        # an empty string unbinds the default's keys
//! ```
//!
//! A trusted folder's `.cargobay/settings.toml`, which a worker reads
//! (`jobs`), goes over the user's: [`resolve`] lays the two files over the
//! defaults. Its `[editor]` values go over the user's, and its `[keymap]`
//! is a layer of its own over the user's bindings. The panels come from the
//! user's file alone, at start (ADR-0082). An untrusted folder's file is
//! never read.
//!
//! A missing file, or a missing key, gives the default. An unknown key is
//! ignored, and kept should the file be written back. A file that cannot be
//! read, is too large, is not valid TOML or has another `version` gives
//! every value from the layers below, and a value of the wrong type, or a
//! tab size out of its range, gives the value below; each logs a warning
//! naming the file and, for a value, its key.
//!
//! The binary writes nothing back yet. Settings changed while it runs take
//! effect at its next start, or when the folder opens again, until M4.5
//! watches the files.
//!
//! `[keymap]`, a table of modes, is a layer of the shell's keymap
//! (`editor::keymap`): [`keymap`] reads the user's and the folder's over
//! the default keymap, against the workbench's commands, and logs what the
//! reading found, each naming its file: a conflict or an error as a
//! warning, and an override at info. A `keymap` that is not a table is
//! left out, with a warning.

use cargobay_codec::toml::Table;
use cargobay_core::log::{info, warn};
use cargobay_editor::command::Registry;
use cargobay_editor::edit::{INDENT_SPACES, MAX_TAB_SIZE};
use cargobay_editor::keymap::{Keymap, Layer, ProblemKind};
use cargobay_editor::shell::Panels;
use cargobay_editor::workbench::EditorSettings;
use cargobay_workspace::folder::{CONFIG_DIR, SETTINGS_FILE};
use cargobay_workspace::settings::{self as layered, Kind, Schema, SettingsFile};

/// Whether the side panel shows at start.
pub(crate) const SIDE_PANEL: &str = "ui.side_panel";

/// Whether the bottom panel shows at start.
pub(crate) const BOTTOM_PANEL: &str = "ui.bottom_panel";

/// Whether editors wrap their lines at their right edge.
pub(crate) const SOFT_WRAP: &str = "editor.soft_wrap";

/// The spaces Tab inserts, and Shift+Tab and an indent of lines remove and
/// add, from 1 to [`MAX_TAB_SIZE`].
pub(crate) const TAB_SIZE: &str = "editor.tab_size";

/// A layer of the keymap, a table of modes.
pub(crate) const KEYMAP: &str = "keymap";

/// The most keymap problems [`keymap`] logs, one line each; one more line
/// says how many it did not. The keymap keeps them all, within its limits
/// (`editor::keymap::Limits`), but a settings file of thousands of bad
/// bindings must not flood the log, whose writer drops lines once its
/// queue is full, nor hold up the start for long.
pub(crate) const MAX_LOGGED_PROBLEMS: usize = 64;

/// What the settings say.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Settings {
    /// Which of the shell's panels show at start.
    pub(crate) panels: Panels,
    /// What every editor is given.
    pub(crate) editor: EditorSettings,
    /// The user's layer of the keymap: `[keymap]`, a table of modes, if the
    /// user's file has one.
    pub(crate) keymap: Option<Table>,
    /// The folder's layer of the keymap, if its file has one.
    pub(crate) workspace_keymap: Option<Table>,
}

/// Which warnings [`resolve`] and [`keymap`] log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Logged {
    /// Every one: at start, and when a folder's settings are first used.
    All,
    /// The folder's file's alone: the user's were logged at start.
    Workspace,
}

/// The settings: the two panels, `true` by default, the editor's soft wrap,
/// off, and tab size, 4 from 1 to [`MAX_TAB_SIZE`], and the keymap's table.
pub(crate) fn schema() -> Schema {
    let mut schema = Schema::new();
    let tab_size = Kind::Integer {
        default: i64::try_from(INDENT_SPACES).expect("4 fits"),
        min: 1,
        max: i64::try_from(MAX_TAB_SIZE).expect("16 fits"),
    };
    for (key, kind) in [
        (SIDE_PANEL, Kind::Bool { default: true }),
        (BOTTOM_PANEL, Kind::Bool { default: true }),
        (SOFT_WRAP, Kind::Bool { default: false }),
        (TAB_SIZE, tab_size),
        (KEYMAP, Kind::Table),
    ] {
        schema
            .add(key, kind)
            .expect("the shell's settings are valid keys, declared once");
    }
    schema
}

/// Reads the user's settings file in the user's config folder; `None`,
/// with a warning, if the folder is not known. It blocks on the file
/// system, so the binary calls it once, before the window opens.
pub(crate) fn user_file() -> Option<SettingsFile> {
    match cargobay_platform::paths::user_dirs() {
        Ok(dirs) => Some(SettingsFile::user(&dirs.config)),
        Err(error) => {
            warn!("the settings were not read, as the config folder is not known: {error}");
            None
        }
    }
}

/// The settings `user`, the user's file, and `workspace`, a trusted
/// folder's, give over the defaults, logging the warnings `logged` says.
pub(crate) fn resolve(
    user: Option<&SettingsFile>,
    workspace: Option<&SettingsFile>,
    logged: Logged,
) -> Settings {
    let resolved = layered::Settings::resolve(&schema(), user, workspace);
    for warning in resolved.warnings() {
        let folder_s = workspace.is_some_and(|file| file.path() == warning.file());
        if logged == Logged::All || folder_s {
            warn!("{warning}");
        }
    }
    from_resolved(&resolved)
}

/// What the binary takes from the resolved settings.
fn from_resolved(resolved: &layered::Settings) -> Settings {
    let defaults = Panels::default();
    let editor = EditorSettings::default();
    let layer = |source: layered::Source| {
        resolved
            .table_layers(KEYMAP)
            .iter()
            .find(|(from, _)| *from == source)
            .map(|(_, table)| table.clone())
    };
    Settings {
        panels: Panels {
            side: resolved.bool(SIDE_PANEL).unwrap_or(defaults.side),
            bottom: resolved.bool(BOTTOM_PANEL).unwrap_or(defaults.bottom),
        },
        editor: EditorSettings {
            soft_wrap: resolved.bool(SOFT_WRAP).unwrap_or(editor.soft_wrap),
            tab_size: resolved
                .integer(TAB_SIZE)
                .and_then(|size| usize::try_from(size).ok())
                .unwrap_or(editor.tab_size),
        },
        keymap: layer(layered::Source::User),
        workspace_keymap: layer(layered::Source::Workspace),
    }
}

/// The file a keymap problem of `layer` names.
fn file_of(layer: Layer) -> String {
    match layer {
        Layer::Default => "the default keymap".to_string(),
        Layer::User => layered::FILE_NAME.to_string(),
        Layer::Workspace => format!("{CONFIG_DIR}/{SETTINGS_FILE}"),
    }
}

/// The shell's keymap: the default one, with the user's layer from
/// `settings` over it and the folder's over both, read against `registry`,
/// the workbench's commands. Logs the first [`MAX_LOGGED_PROBLEMS`] of the
/// problems `logged` says, naming each one's settings file, a conflict or
/// an error as a warning and an override at info, and then, if there were
/// more, one warning saying how many it did not log.
pub(crate) fn keymap(registry: &Registry, settings: &Settings, logged: Logged) -> Keymap {
    let keymap = Keymap::bundled(
        registry,
        settings.keymap.as_ref(),
        settings.workspace_keymap.as_ref(),
    );
    let problems: Vec<_> = keymap
        .problems()
        .iter()
        .filter(|problem| logged == Logged::All || problem.layer() == Layer::Workspace)
        .collect();
    for problem in problems.iter().take(MAX_LOGGED_PROBLEMS) {
        let file = file_of(problem.layer());
        match problem.kind() {
            ProblemKind::Override => info!("{file} [keymap]: {problem}"),
            ProblemKind::Conflict | ProblemKind::Error => {
                warn!("{file} [keymap]: {problem}");
            }
        }
    }
    let unlogged = problems.len().saturating_sub(MAX_LOGGED_PROBLEMS);
    if unlogged > 0 {
        warn!(
            "[keymap]: {unlogged} more problems were not logged; the first \
             {MAX_LOGGED_PROBLEMS} were"
        );
    }
    keymap
}

#[cfg(test)]
mod tests {
    use std::fs;

    use std::path::Path;

    use cargobay_core::log;
    use cargobay_workspace::folder::Folder;
    use cargobay_workspace::settings::Scope;
    use cargobay_workspace::trust::TrustStore;

    use super::*;
    use crate::testing::Scratch;

    /// The settings `bytes` give, and the message of each warning.
    fn from_bytes(bytes: &[u8]) -> (Settings, Vec<String>) {
        let file = SettingsFile::from_bytes(Scope::User, layered::FILE_NAME, Some(bytes));
        let resolved = layered::Settings::resolve(&schema(), Some(&file), None);
        let warnings = resolved
            .warnings()
            .iter()
            .map(|warning| warning.message().to_string())
            .collect();
        (from_resolved(&resolved), warnings)
    }

    fn settings(text: &str) -> (Settings, Vec<String>) {
        from_bytes(text.as_bytes())
    }

    /// The settings of `settings.toml` in `config_dir`, logging them all.
    fn load_from(config_dir: &Path) -> Settings {
        resolve(Some(&SettingsFile::user(config_dir)), None, Logged::All)
    }

    /// A trusted folder in `scratch` whose settings file holds `text`.
    fn workspace(scratch: &Scratch, text: &str) -> SettingsFile {
        let folder = Folder::open(scratch.project()).unwrap();
        let mut store = TrustStore::load(&scratch.data(), Some(&scratch.home()));
        store.trust(&folder).expect("trusted");
        SettingsFile::workspace_from_bytes(&folder, &store, Some(text.as_bytes()))
            .expect("trusted, so given")
    }

    #[test]
    fn the_schema_declares_the_shell_s_settings() {
        let schema = schema();
        assert_eq!(
            schema.keys().collect::<Vec<_>>(),
            [SOFT_WRAP, TAB_SIZE, KEYMAP, BOTTOM_PANEL, SIDE_PANEL]
        );
    }

    fn panels(side: bool, bottom: bool) -> Settings {
        Settings {
            panels: Panels { side, bottom },
            editor: EditorSettings::default(),
            keymap: None,
            workspace_keymap: None,
        }
    }

    fn editor(soft_wrap: bool, tab_size: usize) -> Settings {
        Settings {
            editor: EditorSettings {
                soft_wrap,
                tab_size,
            },
            ..panels(true, true)
        }
    }

    #[test]
    fn both_panels_show_by_default() {
        assert_eq!(Settings::default(), panels(true, true));
        assert_eq!(settings(""), (panels(true, true), vec![]));
        assert_eq!(settings("[ui]\n"), (panels(true, true), vec![]));
    }

    #[test]
    fn the_two_keys_say_which_panels_show() {
        assert_eq!(
            settings("[ui]\nside_panel = false\n"),
            (panels(false, true), vec![])
        );
        assert_eq!(
            settings("ui.bottom_panel = false\nui.side_panel = true\n"),
            (panels(true, false), vec![])
        );
        assert_eq!(
            settings("ui = { side_panel = false, bottom_panel = false }\n"),
            (panels(false, false), vec![])
        );
    }

    #[test]
    fn unknown_keys_are_ignored() {
        assert_eq!(
            settings(
                "[ui]\ntheme = \"cargobay-dark\"\nbottom_panel = false\n[editor]\nkeymap = \"vim\"\n"
            ),
            (panels(true, false), vec![])
        );
    }

    #[test]
    fn a_value_of_the_wrong_type_gives_its_default_with_a_warning() {
        let (got, warnings) = settings("[ui]\nside_panel = \"no\"\nbottom_panel = false\n");
        assert_eq!(got, panels(true, false), "the other key still counts");
        assert_eq!(warnings, ["`ui.side_panel` is not `true` or `false`"]);
        let (got, warnings) = settings("ui = 3\n");
        assert_eq!(got, panels(true, true));
        assert_eq!(warnings, ["`ui` is not a table"]);
    }

    #[test]
    fn a_file_that_is_not_toml_gives_every_default_with_a_warning() {
        for text in [
            "[ui\n",
            "side_panel = = true",
            "[ui]\nside_panel = false\nside_panel = true\n",
        ] {
            let (got, warnings) = settings(text);
            assert_eq!(got, panels(true, true), "{text:?}");
            assert_eq!(warnings.len(), 1, "{text:?}");
            assert!(warnings[0].contains("is not valid TOML: "), "{warnings:?}");
        }
        let (got, warnings) = from_bytes(b"[ui]\nside_panel = false # \xff\n");
        assert_eq!(got, panels(true, true), "not UTF-8");
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn files_are_read_missing_too_large_and_logged() {
        let dir = std::env::temp_dir().join(format!("cargobay-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        log::set_stderr(false);

        assert_eq!(load_from(&dir.join("missing")), Settings::default());

        let file = dir.join(layered::FILE_NAME);
        fs::write(&file, "[ui]\nbottom_panel = false\n").unwrap();
        assert_eq!(load_from(&dir), panels(true, false));

        fs::write(&file, "[ui]\nside_panel = 1\n").unwrap();
        assert_eq!(load_from(&dir), panels(true, true));
        let logged = log::tail(50).join("\n");
        assert!(
            logged.contains("`ui.side_panel` is not `true` or `false`; using the default"),
            "{logged}"
        );
        assert!(
            logged.contains(layered::FILE_NAME),
            "the warning names the file: {logged}"
        );

        let mut big = b"[ui]\nside_panel = false\n".to_vec();
        big.resize(usize::try_from(layered::MAX_FILE_BYTES).unwrap() + 1, b' ');
        fs::write(&file, &big).unwrap();
        assert_eq!(load_from(&dir), Settings::default(), "too large to read");
        assert!(log::tail(5).join("\n").contains("larger than"));

        // A folder where the file should be cannot be read.
        fs::remove_file(&file).unwrap();
        fs::create_dir_all(&file).unwrap();
        assert_eq!(load_from(&dir), Settings::default());
        assert!(log::tail(5).join("\n").contains("is not a regular file"));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_keymap_table_is_the_user_s_layer() {
        let (got, warnings) = settings(
            "[ui]\nside_panel = false\n[keymap.insert]\n\"ctrl+b\" = \"\"\n\"alt+b\" = \"view.toggleSidePanel\"\n",
        );
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(
            got.panels,
            Panels {
                side: false,
                bottom: true
            }
        );
        let table = got.keymap.as_ref().expect("a table");
        let insert = table
            .get("insert")
            .and_then(|v| v.as_table())
            .expect("a mode");
        assert_eq!(insert.len(), 2);
        assert_eq!(settings("").0.keymap, None, "none in an empty file");
        let (got, warnings) = settings("keymap = \"vim\"\n[ui]\nbottom_panel = false\n");
        assert_eq!(got, panels(true, false), "the rest still counts");
        assert_eq!(warnings, ["`keymap` is not a table"]);
    }

    #[test]
    fn the_user_s_layer_goes_over_the_default_keymap_and_its_problems_are_logged() {
        log::set_stderr(false);
        let registry = cargobay_editor::shell::commands::registry();
        let none = keymap(&registry, &Settings::default(), Logged::All);
        assert_eq!(none.problems(), [], "the default alone");
        // The shell's 4, the editing commands' 41 (M4.2), the workbench's
        // 5 (M4.13), its save, Ctrl+S (M4.3), find's 9 (M4.16), and
        // search's and the finder's 2 (M4.4).
        assert_eq!(none.bindings("insert").len(), 62);

        let (got, _) = settings(
            "[keymap.insert]\n\"ctrl+b\" = \"window.close\"\n\"alt+q\" = \"window.quit\"\n\"ctrl+j ctrl+j\" = \"panel.showOutput\"\n",
        );
        let keymap = keymap(&registry, &got, Logged::All);
        let kinds: Vec<ProblemKind> = keymap.problems().iter().map(|p| p.kind()).collect();
        assert_eq!(
            kinds,
            [
                ProblemKind::Error,
                ProblemKind::Override,
                ProblemKind::Conflict
            ]
        );
        let logged = log::tail(50).join("\n");
        let line = |needle: &str| {
            logged
                .lines()
                .rev()
                .find(|line| line.contains(needle))
                .unwrap_or_else(|| panic!("no line with {needle:?} in {logged}"))
                .to_string()
        };
        let unknown = line("no command is named `window.quit`");
        assert!(
            unknown.contains(" WARN ") && unknown.contains("settings.toml [keymap]: "),
            "{unknown}"
        );
        let over = line("`ctrl+b`: overrides default layer");
        assert!(over.contains(" INFO "), "{over}");
        let prefix = line("`ctrl+j ctrl+j`: starts with the keys of");
        assert!(prefix.contains(" WARN "), "{prefix}");
        let binding = keymap
            .bindings("insert")
            .iter()
            .find(|binding| binding.keys().to_string() == "Ctrl+B")
            .expect("bound");
        assert_eq!(binding.command(), "window.close");
    }

    #[test]
    fn at_most_the_cap_of_keymap_problems_is_logged_then_how_many_were_not() {
        log::set_stderr(false);
        let registry = cargobay_editor::shell::commands::registry();
        // 100 bindings of commands no registry has, each named so that its
        // line can be told from other tests' lines.
        let mut text = String::from("[keymap.insert]\n");
        for n in 0..100 {
            text.push_str(&format!(
                "\"alt+f{} {}\" = \"logcap.test{n}\"\n",
                n % 12 + 1,
                char::from(b'a' + n % 26)
            ));
        }
        let (got, warnings) = settings(&text);
        assert_eq!(warnings, Vec::<String>::new());
        let keymap = keymap(&registry, &got, Logged::All);
        let problems = keymap.problems().len();
        assert!(problems > MAX_LOGGED_PROBLEMS, "{problems} problems");
        let logged = log::tail(log::RING_CAPACITY);
        let lines = logged
            .iter()
            .filter(|line| line.contains("no command is named `logcap.test"))
            .count();
        assert_eq!(lines, MAX_LOGGED_PROBLEMS);
        let summary = format!(
            "{} more problems were not logged; the first {MAX_LOGGED_PROBLEMS} were",
            problems - MAX_LOGGED_PROBLEMS
        );
        let summary = logged
            .iter()
            .find(|line| line.contains(&summary))
            .unwrap_or_else(|| panic!("no line with {summary:?}"));
        assert!(summary.contains(" WARN "), "{summary}");
    }

    #[test]
    fn the_editor_keys_set_soft_wrap_and_the_tab_size() {
        assert_eq!(settings(""), (editor(false, 4), vec![]));
        assert_eq!(
            settings("[editor]\nsoft_wrap = true\ntab_size = 2\n"),
            (editor(true, 2), vec![])
        );
        assert_eq!(
            settings("editor.tab_size = 1\n"),
            (editor(false, 1), vec![])
        );
        assert_eq!(
            settings("editor.tab_size = 16\n"),
            (editor(false, 16), vec![])
        );
    }

    #[test]
    fn a_tab_size_out_of_range_gives_the_default_with_a_warning() {
        for text in [
            "editor.tab_size = 0\n",
            "editor.tab_size = 17\n",
            "editor.tab_size = -4\n",
        ] {
            let (got, warnings) = settings(text);
            assert_eq!(got, editor(false, 4), "{text:?}");
            assert_eq!(warnings.len(), 1, "{text:?}: {warnings:?}");
            assert!(warnings[0].contains("`editor.tab_size`"), "{warnings:?}");
        }
        let (got, warnings) = settings("editor.tab_size = \"8\"\neditor.soft_wrap = 1\n");
        assert_eq!(got, editor(false, 4));
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn a_trusted_folder_s_settings_go_over_the_user_s() {
        let scratch = Scratch::new("settings-layers");
        let user = SettingsFile::from_bytes(
            Scope::User,
            layered::FILE_NAME,
            Some(b"[editor]\nsoft_wrap = true\ntab_size = 2\n[ui]\nside_panel = false\n[keymap.insert]\n\"alt+b\" = \"view.toggleSidePanel\"\n"),
        );
        let folder = workspace(
            &scratch,
            "[editor]\ntab_size = 8\n[ui]\nside_panel = true\n[keymap.insert]\n\"alt+j\" = \"view.toggleBottomPanel\"\n",
        );
        let got = resolve(Some(&user), Some(&folder), Logged::All);
        assert_eq!(
            got.editor,
            EditorSettings {
                soft_wrap: true,
                tab_size: 8
            },
            "the folder's tab size, the user's soft wrap"
        );
        let insert = |table: &Option<Table>| {
            table
                .as_ref()
                .and_then(|keymap| keymap.get("insert"))
                .and_then(|mode| mode.as_table())
                .cloned()
                .expect("an insert mode")
        };
        let (user_s, folder_s) = (insert(&got.keymap), insert(&got.workspace_keymap));
        assert!(
            user_s.len() == 1 && user_s.contains_key("alt+b"),
            "{user_s:?}"
        );
        assert!(
            folder_s.len() == 1 && folder_s.contains_key("alt+j"),
            "{folder_s:?}"
        );
        let registry = cargobay_editor::shell::commands::registry();
        let keymap = keymap(&registry, &got, Logged::All);
        assert_eq!(keymap.problems(), [], "two new keys, both bound");
        assert_eq!(keymap.bindings("insert").len(), 62 + 2);
        let alt_j = keymap
            .bindings("insert")
            .iter()
            .find(|binding| binding.keys().to_string() == "Alt+J")
            .expect("the folder's binding");
        assert_eq!(alt_j.layer(), Layer::Workspace);
    }

    #[test]
    fn an_untrusted_folder_s_file_is_not_used() {
        let file = SettingsFile::from_bytes(
            Scope::Workspace,
            "/project/.cargobay/settings.toml",
            Some(b"editor.tab_size = 8\n[keymap.insert]\n\"alt+j\" = \"view.toggleBottomPanel\"\n"),
        );
        let got = resolve(None, Some(&file), Logged::All);
        assert_eq!(got, editor(false, 4));
    }

    #[test]
    fn when_a_folder_is_trusted_only_its_file_s_warnings_and_problems_are_logged() {
        log::set_stderr(false);
        let scratch = Scratch::new("settings-logged");
        // A path no other test's file has, so the shared log can be
        // searched for it.
        let user = SettingsFile::from_bytes(
            Scope::User,
            "/logged-test-user-only/settings.toml",
            Some(b"editor.tab_size = 99\n[keymap.insert]\n\"alt+u\" = \"logged.userOnly\"\n"),
        );
        let folder = workspace(
            &scratch,
            "editor.soft_wrap = 3\n[keymap.insert]\n\"alt+w\" = \"logged.folderOnly\"\n",
        );
        let got = resolve(Some(&user), Some(&folder), Logged::Workspace);
        let _ = keymap(
            &cargobay_editor::shell::commands::registry(),
            &got,
            Logged::Workspace,
        );
        let logged = log::tail(log::RING_CAPACITY);
        let folder_s = folder.path().to_string_lossy().into_owned();
        assert!(
            logged
                .iter()
                .any(|line| line.contains(&folder_s) && line.contains("`editor.soft_wrap`")),
            "{logged:?}"
        );
        assert!(
            logged
                .iter()
                .any(|line| line.contains(".cargobay/settings.toml [keymap]: ")
                    && line.contains("no command is named `logged.folderOnly`")),
            "{logged:?}"
        );
        assert!(
            !logged
                .iter()
                .any(|line| line.contains("/logged-test-user-only/")),
            "the user's warning is not logged again: {logged:?}"
        );
        assert!(
            !logged.iter().any(|line| line.contains("logged.userOnly")),
            "{logged:?}"
        );
    }
}
