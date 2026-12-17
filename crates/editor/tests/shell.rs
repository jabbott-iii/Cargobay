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

//! The shell's layout and behavior, headless (M3.4, ADR-0060): the tree
//! [`Shell::new`] builds, node by node, with the panels the settings hide
//! at the start; its areas at the window's sizes, its panels hidden and
//! shown, the activity bar, the bottom panel's tabs, the palette and its
//! ranking, the shortcuts, the tooltip's timer, the accessibility tree and
//! the tab order, and an idle shell drawing nothing; and its keymap (M4.6,
//! ADR-0064): the 14 commands of its registry in the palette, a keymap
//! from its owner in place of the default one, and keys that a widget
//! handled or a modal blocked never reaching it.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use cargobay_codec::toml;
use cargobay_core::geom::{Point, Rect, Size};
use cargobay_core::input::{InputEvent, Key, Modifiers, MouseButton};
use cargobay_editor::keymap::{Keymap, Problem, Resolution};
use cargobay_editor::shell::commands;
use cargobay_editor::shell::parts::{ActivityButton, Edges, Label, Surface, TitleStrip};
use cargobay_editor::shell::{
    ACTIVITY_WIDTH, Area, BOTTOM_MIN_HEIGHT, Command, EDITOR_MIN_HEIGHT, EDITOR_RATIO, Flow,
    MAIN_MIN_WIDTH, NO_FOLDER, PANEL_GAP, PANEL_PADDING, PanelTab, Panels, SIDE_MIN_WIDTH,
    SIDE_RATIO, STATUS_DOT_GAP, STATUS_GAP, STATUS_HEIGHT, STATUS_PADDING, Shell, TITLE_HEIGHT,
    TOOLTIP_DELAY, View, WELCOME_GAP,
};
use cargobay_ui::a11y::{Role, Semantics};
use cargobay_ui::layout::{Align, Axis, Insets, Length, Style};
use cargobay_ui::metrics::FixedMetrics;
use cargobay_ui::theme::Token;
use cargobay_ui::widgets::{
    CARD_TITLE, Collection, Control, Kicker, PATH, Palette, ROW_TEXT, SectionTitle, Splitter,
    Status, StatusDot, Tab, TabKind, TabStrip,
};
use cargobay_ui::{NodeId, Tree};

const SIZES: [Size; 3] = [
    Size::new(800.0, 600.0),
    Size::new(1280.0, 800.0),
    Size::new(1920.0, 1080.0),
];

fn shell_in(size: Size, panels: Panels) -> (Tree, Shell) {
    let mut tree = Tree::new();
    let shell = Shell::new(&mut tree, panels).expect("the shell builds");
    assert!(tree.frame(size, &FixedMetrics::DEFAULT).is_some());
    (tree, shell)
}

fn bounds(tree: &Tree, id: NodeId) -> Rect {
    tree.bounds(id).expect("laid out")
}

fn key(key: Key, modifiers: Modifiers) -> InputEvent {
    InputEvent::KeyDown {
        key,
        modifiers,
        repeat: false,
    }
}

fn ctrl(k: Key) -> InputEvent {
    key(k, Modifiers::CTRL)
}

fn ctrl_shift(k: Key) -> InputEvent {
    key(k, Modifiers::CTRL.union(Modifiers::SHIFT))
}

fn text(text: &str) -> InputEvent {
    InputEvent::Text(text.to_string())
}

fn move_to(point: Point) -> InputEvent {
    InputEvent::MouseMove {
        position: point,
        modifiers: Modifiers::NONE,
    }
}

fn center(rect: Rect) -> Point {
    Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

/// Clicks the middle of `id`.
fn click(tree: &mut Tree, shell: &mut Shell, id: NodeId, now: Instant) -> Flow {
    let at = center(bounds(tree, id));
    let mut flow = Flow::Continue;
    for event in [
        move_to(at),
        InputEvent::MouseDown {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::NONE,
        },
        InputEvent::MouseUp {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::NONE,
        },
    ] {
        if shell.handle(tree, &event, now).expect("handled") == Flow::Quit {
            flow = Flow::Quit;
        }
    }
    flow
}

/// Sends `events` at `now`, laying out after each, as the loop does.
fn send(
    tree: &mut Tree,
    shell: &mut Shell,
    size: Size,
    events: &[InputEvent],
    now: Instant,
) -> Flow {
    let mut flow = Flow::Continue;
    for event in events {
        if shell.handle(tree, event, now).expect("handled") == Flow::Quit {
            flow = Flow::Quit;
        }
        let _ = tree.frame(size, &FixedMetrics::DEFAULT);
    }
    flow
}

fn side_title(tree: &Tree, shell: &Shell) -> String {
    let side = shell.area(Area::SidePanel);
    let first = tree.children(side).expect("children")[0];
    tree.widget::<SectionTitle>(first)
        .expect("a title")
        .text()
        .to_string()
}

fn side_text(tree: &Tree, shell: &Shell) -> String {
    let side = shell.area(Area::SidePanel);
    let second = tree.children(side).expect("children")[1];
    tree.widget::<Label>(second)
        .expect("a label")
        .text()
        .to_string()
}

fn within(inner: Rect, outer: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width + 0.001
        && inner.y + inner.height <= outer.y + outer.height + 0.001
}

#[test]
fn the_areas_tile_the_window_at_each_size() {
    for size in SIZES {
        let (tree, shell) = shell_in(size, Panels::default());
        let window = Rect::new(0.0, 0.0, size.width, size.height);
        let activity = bounds(&tree, shell.area(Area::ActivityBar));
        let side = bounds(&tree, shell.area(Area::SidePanel));
        let editor = bounds(&tree, shell.area(Area::Editor));
        let bottom = bounds(&tree, shell.area(Area::BottomPanel));
        let status = bounds(&tree, shell.area(Area::StatusBar));
        for area in [activity, side, editor, bottom, status] {
            assert!(within(area, window), "{size:?}: {area:?}");
        }
        // The title strip above, the status bar below, at their heights.
        assert_eq!(activity.y, TITLE_HEIGHT, "{size:?}");
        assert_eq!(status.height, STATUS_HEIGHT);
        assert_eq!(status.y + status.height, size.height);
        assert_eq!(activity.y + activity.height, status.y);
        // The bar, the side panel and the rest, left to right.
        assert_eq!((activity.x, activity.width), (0.0, ACTIVITY_WIDTH));
        assert!(
            side.x >= ACTIVITY_WIDTH && side.width >= SIDE_MIN_WIDTH,
            "{size:?}: {side:?}"
        );
        assert!(editor.x > side.x + side.width, "a divider between them");
        assert!(editor.width >= MAIN_MIN_WIDTH);
        assert!((editor.x + editor.width - size.width).abs() < 0.001);
        // The editor area above the bottom panel.
        assert_eq!(editor.width, bottom.width);
        assert!(
            bottom.y > editor.y + editor.height,
            "a divider between them"
        );
        assert!(editor.height >= EDITOR_MIN_HEIGHT && bottom.height >= BOTTOM_MIN_HEIGHT);
        assert!((bottom.y + bottom.height - status.y).abs() < 0.001);
    }
}

#[test]
fn a_window_smaller_than_the_shell_keeps_every_area_inside_it() {
    for size in [
        Size::new(320.0, 240.0),
        Size::new(1.0, 1.0),
        Size::new(0.0, 0.0),
    ] {
        // A window with no area has nothing to draw, so it is laid out
        // without asking for a frame.
        let mut tree = Tree::new();
        let shell = Shell::new(&mut tree, Panels::default()).expect("the shell builds");
        tree.layout(size, &FixedMetrics::DEFAULT);
        let window = Rect::new(0.0, 0.0, size.width.max(1.0), size.height.max(1.0));
        for area in [
            Area::ActivityBar,
            Area::SidePanel,
            Area::Editor,
            Area::BottomPanel,
            Area::StatusBar,
        ] {
            let rect = bounds(&tree, shell.area(area));
            assert!(
                within(rect, window) || rect.width == 0.0 || rect.height == 0.0,
                "{size:?} {area:?}: {rect:?}"
            );
        }
    }
}

#[test]
fn hidden_panels_give_their_space_to_the_rest() {
    let size = Size::new(1280.0, 800.0);
    let (tree, shell) = shell_in(
        size,
        Panels {
            side: false,
            bottom: false,
        },
    );
    assert_eq!(
        shell.panels(),
        Panels {
            side: false,
            bottom: false
        }
    );
    let side = bounds(&tree, shell.area(Area::SidePanel));
    let bottom = bounds(&tree, shell.area(Area::BottomPanel));
    let editor = bounds(&tree, shell.area(Area::Editor));
    assert_eq!((side.width, bottom.height), (0.0, 0.0), "hidden");
    assert_eq!(editor.x, ACTIVITY_WIDTH);
    assert_eq!(editor.width, size.width - ACTIVITY_WIDTH);
    assert_eq!(editor.height, size.height - TITLE_HEIGHT - STATUS_HEIGHT);
}

#[test]
fn ctrl_b_and_ctrl_j_toggle_the_panels() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    let now = Instant::now();
    send(&mut tree, &mut shell, size, &[ctrl(Key::B)], now);
    assert!(!shell.panels().side);
    assert_eq!(bounds(&tree, shell.area(Area::Editor)).x, ACTIVITY_WIDTH);
    send(&mut tree, &mut shell, size, &[ctrl(Key::J)], now);
    assert!(!shell.panels().bottom);
    send(
        &mut tree,
        &mut shell,
        size,
        &[ctrl(Key::B), ctrl(Key::J)],
        now,
    );
    assert_eq!(shell.panels(), Panels::default());
    let side = bounds(&tree, shell.area(Area::SidePanel));
    assert!(
        side.width >= SIDE_MIN_WIDTH,
        "shown again at its width: {side:?}"
    );
    // Only those exact keys: no Shift, no repeat.
    send(&mut tree, &mut shell, size, &[ctrl_shift(Key::B)], now);
    let repeat = InputEvent::KeyDown {
        key: Key::B,
        modifiers: Modifiers::CTRL,
        repeat: true,
    };
    send(&mut tree, &mut shell, size, &[repeat], now);
    assert_eq!(shell.panels(), Panels::default());
}

#[test]
fn the_activity_bar_switches_views_and_hides_the_shown_one() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    let now = Instant::now();
    assert_eq!(
        (shell.view(), side_title(&tree, &shell)),
        (View::Explorer, "EXPLORER".into())
    );
    let search = shell.button(View::Search);
    click(&mut tree, &mut shell, search, now);
    let _ = tree.frame(size, &FixedMetrics::DEFAULT);
    assert_eq!(shell.view(), View::Search);
    assert_eq!(side_title(&tree, &shell), "SEARCH");
    assert_eq!(side_text(&tree, &shell), View::Search.empty_text());
    // The active view's button is the selected tab.
    let snapshot = tree.accessibility();
    let tab = |name: &str| {
        snapshot
            .nodes()
            .iter()
            .find(|node| node.role == Role::Tab && node.name == name)
            .expect("a tab")
            .selected
    };
    assert!(tab("Search") && !tab("Explorer"));
    // Its view shown already: the side panel hides, and shows again.
    click(&mut tree, &mut shell, search, now);
    let _ = tree.frame(size, &FixedMetrics::DEFAULT);
    assert!(!shell.panels().side);
    click(&mut tree, &mut shell, search, now);
    let _ = tree.frame(size, &FixedMetrics::DEFAULT);
    assert!(shell.panels().side && shell.view() == View::Search);
    // Enter on a focused button shows its view too.
    tree.set_focus(shell.button(View::Agents), true)
        .expect("focusable");
    send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::Enter, Modifiers::NONE)],
        now,
    );
    assert_eq!(shell.view(), View::Agents);
}

#[test]
fn the_palette_ranks_the_commands_as_the_query_changes_and_runs_the_first() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    let now = Instant::now();
    send(&mut tree, &mut shell, size, &[ctrl_shift(Key::P)], now);
    let palette = shell.palette().expect("open");
    assert_eq!(tree.modal(), Some(palette));
    assert_eq!(Palette::query(&tree, palette), Some(""));
    send(
        &mut tree,
        &mut shell,
        size,
        &[text("t"), text("s"), text("p")],
        now,
    );
    assert_eq!(Palette::query(&tree, palette), Some("tsp"));
    assert_eq!(Palette::selected(&tree, palette), Some(0));
    // Shortcuts are blocked while it is open.
    send(&mut tree, &mut shell, size, &[ctrl(Key::J)], now);
    assert!(shell.panels().bottom);
    // Enter runs the first-ranked command, and closes the palette.
    send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::Enter, Modifiers::NONE)],
        now,
    );
    assert_eq!(shell.palette(), None);
    assert_eq!(tree.modal(), None);
    assert!(!shell.panels().side, "View: Toggle Side Panel ran");
}

#[test]
fn escape_closes_the_palette_and_f1_opens_it() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    let now = Instant::now();
    send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::F1, Modifiers::NONE)],
        now,
    );
    assert!(shell.palette().is_some());
    // A second opening keeps the one open.
    let open = shell.palette();
    shell.open_palette(&mut tree).expect("opens");
    assert_eq!(shell.palette(), open);
    send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::Escape, Modifiers::NONE)],
        now,
    );
    assert_eq!(shell.palette(), None);
    assert_eq!(shell.panels(), Panels::default(), "nothing ran");
}

#[test]
fn the_palette_runs_a_tab_and_closes_the_window() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(
        size,
        Panels {
            side: true,
            bottom: false,
        },
    );
    let now = Instant::now();
    let events: Vec<InputEvent> = [ctrl_shift(Key::P)]
        .into_iter()
        .chain("terminal".chars().map(|c| text(&c.to_string())))
        .chain([key(Key::Enter, Modifiers::NONE)])
        .collect();
    send(&mut tree, &mut shell, size, &events, now);
    assert_eq!(shell.tab(), PanelTab::Terminal);
    assert!(shell.panels().bottom, "showing a tab shows the panel");
    let events: Vec<InputEvent> = [ctrl_shift(Key::P)]
        .into_iter()
        .chain("wclose".chars().map(|c| text(&c.to_string())))
        .collect();
    send(&mut tree, &mut shell, size, &events, now);
    let flow = send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::Enter, Modifiers::NONE)],
        now,
    );
    assert_eq!(flow, Flow::Quit);
}

#[test]
fn every_command_runs_from_the_shell() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    for command in Command::ALL {
        let flow = shell.run(&mut tree, command).expect("runs");
        let _ = tree.frame(size, &FixedMetrics::DEFAULT);
        match command {
            Command::Show(view) => assert!(shell.view() == view && shell.panels().side),
            Command::ShowTab(tab) => assert!(shell.tab() == tab && shell.panels().bottom),
            Command::CloseWindow => assert_eq!(flow, Flow::Quit),
            Command::OpenPalette => assert!(shell.palette().is_some()),
            Command::ToggleSidePanel | Command::ToggleBottomPanel => {}
        }
    }
}

#[test]
fn a_tooltip_shows_after_the_delay_for_the_pointer_and_at_once_for_focus() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    let start = Instant::now();
    let git = shell.button(View::SourceControl);
    let on_git = move_to(center(bounds(&tree, git)));
    send(&mut tree, &mut shell, size, &[on_git], start);
    assert_eq!(shell.next_deadline(), Some(start + TOOLTIP_DELAY));
    assert!(
        !shell
            .update(&mut tree, start + TOOLTIP_DELAY - Duration::from_millis(1))
            .unwrap()
    );
    assert_eq!(shell.tooltip(), None);
    assert!(
        shell.update(&mut tree, start + TOOLTIP_DELAY).unwrap(),
        "it opened"
    );
    let tip = shell.tooltip().expect("open");
    assert_eq!(shell.next_deadline(), None);
    let _ = tree.frame(size, &FixedMetrics::DEFAULT);
    // The pointer leaves: it closes.
    let later = start + Duration::from_secs(1);
    send(
        &mut tree,
        &mut shell,
        size,
        &[move_to(Point::new(800.0, 300.0))],
        later,
    );
    assert_eq!(shell.tooltip(), None);
    assert!(!tree.contains(tip));
    // Keyboard focus, shown: at once.
    tree.set_focus(shell.button(View::Toolchains), true)
        .expect("focusable");
    assert!(shell.update(&mut tree, later).unwrap());
    assert!(shell.tooltip().is_some());
}

#[test]
fn the_accessibility_tree_names_the_shell_s_parts() {
    let (tree, _shell) = shell_in(Size::new(1280.0, 800.0), Panels::default());
    let snapshot = tree.accessibility();
    let has = |role: Role, name: &str| {
        snapshot
            .nodes()
            .iter()
            .any(|node| node.role == role && node.name == name)
    };
    assert!(has(Role::Heading, "Cargobay"));
    assert!(has(Role::TabList, "Views"));
    for view in View::ALL {
        assert!(has(Role::Tab, view.name()), "{view:?}");
    }
    assert!(
        has(Role::Pane, "Explorer") && has(Role::Pane, "Editor") && has(Role::Pane, "Bottom panel")
    );
    assert!(has(Role::StatusBar, "Status"));
    assert!(has(Role::Splitter, "Side panel") && has(Role::Splitter, "Bottom panel"));
    assert!(has(Role::TabList, "Bottom panel"));
    let tooltips: Vec<_> = snapshot
        .nodes()
        .iter()
        .filter(|node| node.role == Role::Tab && node.description.is_some())
        .map(|node| node.description.clone().unwrap())
        .collect();
    assert_eq!(tooltips, View::ALL.map(|view| view.name().to_string()));
}

#[test]
fn an_idle_shell_draws_nothing_and_a_change_draws_only_what_changed() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    assert!(tree.frame(size, &FixedMetrics::DEFAULT).is_none(), "idle");
    shell
        .run(&mut tree, Command::ShowTab(PanelTab::Output))
        .expect("runs");
    let frame = tree
        .frame(size, &FixedMetrics::DEFAULT)
        .expect("the tab changed");
    let window = size.width * size.height;
    let damaged: f32 = frame.damage.iter().map(|r| r.width * r.height).sum();
    assert!(damaged < window / 2.0, "{:?}", frame.damage);
    assert!(
        tree.frame(size, &FixedMetrics::DEFAULT).is_none(),
        "idle again"
    );
}

/// How many rows the open palette lists.
fn palette_rows(tree: &Tree, shell: &Shell) -> usize {
    let palette = shell.palette().expect("open");
    let list = Palette::list(tree, palette).expect("a list");
    tree.widget::<Collection>(list).expect("a collection").len()
}

#[test]
fn the_palette_lists_the_shell_s_fourteen_commands_opening_it_among_them() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    let now = Instant::now();
    // The registry holds the editing commands (M4.2), the workbench's
    // (M4.13, and its save from M4.3), find's (M4.16) and search's (M4.4)
    // too, which a shell's own palette does not list: a workbench's, which
    // runs them, does.
    assert_eq!(shell.registry().len(), 14 + 40 + 6 + 9 + 2);
    send(&mut tree, &mut shell, size, &[ctrl_shift(Key::P)], now);
    assert_eq!(palette_rows(&tree, &shell), Command::ALL.len());
    let undo: Vec<InputEvent> = "edit undo".chars().map(|c| text(&c.to_string())).collect();
    send(&mut tree, &mut shell, size, &undo, now);
    assert_eq!(palette_rows(&tree, &shell), 0, "no editing command yet");
    send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::Escape, Modifiers::NONE)],
        now,
    );
    send(&mut tree, &mut shell, size, &[ctrl_shift(Key::P)], now);
    let events: Vec<InputEvent> = "command palette"
        .chars()
        .map(|c| text(&c.to_string()))
        .collect();
    send(&mut tree, &mut shell, size, &events, now);
    assert_eq!(palette_rows(&tree, &shell), 1);
    let before = shell.palette();
    send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::Enter, Modifiers::NONE)],
        now,
    );
    // It ran: the palette closed, and opened again, its query empty.
    let palette = shell.palette().expect("open again");
    assert_ne!(Some(palette), before);
    assert_eq!(Palette::query(&tree, palette), Some(""));
    assert_eq!(palette_rows(&tree, &shell), 14);
}

#[test]
fn a_keymap_from_the_owner_replaces_the_default_one() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    let now = Instant::now();
    let settings = toml::parse(
        r#"
[keymap.insert]
"ctrl+b" = ""
"ctrl+k ctrl+b" = "view.toggleSidePanel"
"alt+t" = "panel.showTerminal"
"alt+w" = "window.close"
"#,
        cargobay_codec::Limits::DEFAULT,
    )
    .expect("TOML");
    let user = settings
        .get("keymap")
        .and_then(|keymap| keymap.as_table())
        .expect("a table");
    let keymap = Keymap::bundled(shell.registry(), Some(user), None);
    // Ctrl+B unbound, and Alt+W, find's whole word toggle by default
    // (M4.16), bound to another command.
    assert_eq!(keymap.problems().len(), 2, "the two overrides");
    assert!(
        keymap
            .problems()
            .iter()
            .all(|problem| matches!(problem, Problem::Override { .. })),
        "{:?}",
        keymap.problems()
    );
    shell.set_keymap(keymap);
    assert_eq!(shell.keymap_engine().mode(), "insert");

    send(&mut tree, &mut shell, size, &[ctrl(Key::B)], now);
    assert!(shell.panels().side, "Ctrl+B is unbound");
    send(&mut tree, &mut shell, size, &[ctrl(Key::K)], now);
    assert_eq!(shell.keymap_engine().pending().len(), 1, "waiting");
    send(&mut tree, &mut shell, size, &[ctrl(Key::B)], now);
    assert!(!shell.panels().side, "Ctrl+K Ctrl+B toggled it");
    let alt = |k| key(k, Modifiers::ALT);
    send(&mut tree, &mut shell, size, &[alt(Key::T)], now);
    assert_eq!(shell.tab(), PanelTab::Terminal);
    // The default's other keys still work, and an auto-repeat of a
    // window command does nothing.
    let repeat = InputEvent::KeyDown {
        key: Key::J,
        modifiers: Modifiers::CTRL,
        repeat: true,
    };
    send(&mut tree, &mut shell, size, &[repeat], now);
    assert!(shell.panels().bottom, "a repeat is ignored");
    send(&mut tree, &mut shell, size, &[ctrl(Key::J)], now);
    assert!(!shell.panels().bottom);
    let flow = send(&mut tree, &mut shell, size, &[alt(Key::W)], now);
    assert_eq!(flow, Flow::Quit);
}

#[test]
fn keys_a_widget_handled_or_a_modal_blocked_never_reach_the_keymap() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    let now = Instant::now();
    let settings = toml::parse(
        "[keymap.insert]\n\"ctrl+k ctrl+b\" = \"view.toggleSidePanel\"\n\"ctrl+k enter\" = \"window.close\"\n",
        cargobay_codec::Limits::DEFAULT,
    )
    .expect("TOML");
    let user = settings.get("keymap").and_then(|keymap| keymap.as_table());
    shell.set_keymap(Keymap::bundled(shell.registry(), user, None));
    // Enter on a focused button is the button's: after Ctrl+K, it shows
    // the button's view, and does not finish `ctrl+k enter`.
    tree.set_focus(shell.button(View::Search), true)
        .expect("focusable");
    send(&mut tree, &mut shell, size, &[ctrl(Key::K)], now);
    assert_eq!(shell.keymap_engine().pending().len(), 1);
    let flow = send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::Enter, Modifiers::NONE)],
        now,
    );
    assert_eq!((flow, shell.view()), (Flow::Continue, View::Search));
    assert_eq!(shell.keymap_engine().pending().len(), 1, "still waiting");
    shell.set_keymap(Keymap::bundled(shell.registry(), user, None));
    // While the palette is open, keys are blocked: the engine never sees
    // Ctrl+K, so nothing is pending when it closes.
    send(&mut tree, &mut shell, size, &[ctrl_shift(Key::P)], now);
    send(&mut tree, &mut shell, size, &[ctrl(Key::K)], now);
    assert_eq!(shell.keymap_engine().pending(), []);
    send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::Escape, Modifiers::NONE)],
        now,
    );
    assert_eq!(shell.palette(), None);
    send(&mut tree, &mut shell, size, &[ctrl(Key::B)], now);
    assert!(!shell.panels().side, "Ctrl+B, the default's, still works");
    send(
        &mut tree,
        &mut shell,
        size,
        &[ctrl(Key::K), ctrl(Key::B)],
        now,
    );
    assert!(shell.panels().side, "and so does the chord");
    // A modifier key going down alone is nothing to the keymap.
    let mut keys = shell.keymap_engine().clone();
    assert_eq!(
        keys.handle(&key(Key::LeftControl, Modifiers::CTRL)),
        Resolution::Ignored
    );
}

// What `Shell::new` builds, before any layout: each node's style,
// semantics, focus, tooltip, children and widget as the tree holds them,
// the nodes in the order it builds them, the shell's start state, and
// panels hidden at the start and shown again. The sections after these
// tests check the tree laid out and the wiring of tabs and views.

/// Every way the panels can show at the start.
const PANELS: [Panels; 4] = [
    Panels {
        side: true,
        bottom: true,
    },
    Panels {
        side: false,
        bottom: true,
    },
    Panels {
        side: true,
        bottom: false,
    },
    Panels {
        side: false,
        bottom: false,
    },
];

/// The shell in a new tree, as [`Shell::new`] leaves it: never laid out.
fn built(panels: Panels) -> (Tree, Shell) {
    let mut tree = Tree::new();
    let shell = Shell::new(&mut tree, panels).expect("the shell builds");
    (tree, shell)
}

/// The `N` children of `id`, in order.
fn children<const N: usize>(tree: &Tree, id: NodeId) -> [NodeId; N] {
    let children = tree.children(id).expect("in the tree");
    <[NodeId; N]>::try_from(children)
        .unwrap_or_else(|_| panic!("{id}: {N} children, not {}", children.len()))
}

/// A node of the tree but for its widget: its style as given, its
/// semantics, its own flags, its tooltip and how many children it has.
#[derive(Debug, PartialEq)]
struct Shape {
    style: Style,
    semantics: Semantics,
    focusable: bool,
    enabled: bool,
    tooltip: Option<String>,
    children: usize,
}

impl Shape {
    /// A node with `style`, `semantics` and `children`, enabled, taking no
    /// focus, with no tooltip.
    fn new(style: Style, semantics: Semantics, children: usize) -> Self {
        Self {
            style,
            semantics,
            focusable: false,
            enabled: true,
            tooltip: None,
            children,
        }
    }

    /// A node with `style` and `children`, and no semantics.
    fn plain(style: Style, children: usize) -> Self {
        Self::new(style, Semantics::default(), children)
    }

    /// The same, focusable.
    fn focusable(self) -> Self {
        Self {
            focusable: true,
            ..self
        }
    }

    /// The same, with a tooltip saying `text`.
    fn tooltip(self, text: &str) -> Self {
        Self {
            tooltip: Some(text.to_string()),
            ..self
        }
    }
}

/// What the tree holds for `id`.
fn shape(tree: &Tree, id: NodeId) -> Shape {
    Shape {
        style: *tree.style(id).expect("in the tree"),
        semantics: tree.semantics(id).expect("in the tree").clone(),
        focusable: tree.focusable(id).expect("in the tree"),
        enabled: tree.enabled(id).expect("in the tree"),
        tooltip: tree.tooltip(id).map(str::to_string),
        children: tree.children(id).expect("in the tree").len(),
    }
}

/// The side panel's style, shown.
fn side_style() -> Style {
    Style::column()
        .fill()
        .min(Size::new(SIDE_MIN_WIDTH, 0.0))
        .padding(Insets::all(PANEL_PADDING))
        .gap(PANEL_GAP)
        .clip()
}

/// The bottom panel's style, shown.
fn bottom_style() -> Style {
    Style::column()
        .fill()
        .min(Size::new(0.0, BOTTOM_MIN_HEIGHT))
        .clip()
}

/// The side panel's splitter, as built.
fn side_splitter() -> Splitter {
    Splitter::new(Axis::Horizontal, "Side panel", SIDE_RATIO)
}

/// The bottom panel's splitter, as built.
fn bottom_splitter() -> Splitter {
    Splitter::new(Axis::Vertical, "Bottom panel", EDITOR_RATIO)
}

/// The split around an area: its parent.
fn split_of(tree: &Tree, shell: &Shell, area: Area) -> NodeId {
    tree.parent(shell.area(area)).expect("in a split")
}

/// The line of text under the bottom panel's tabs.
fn bottom_line(tree: &Tree, shell: &Shell) -> Label {
    let [_, body] = children(tree, shell.area(Area::BottomPanel));
    let [line] = children(tree, body);
    tree.widget::<Label>(line).expect("a label").clone()
}

/// The bottom panel's tab strip.
fn tab_strip(tree: &Tree, shell: &Shell) -> NodeId {
    let [tabs, _] = children(tree, shell.area(Area::BottomPanel));
    tabs
}

#[test]
fn the_root_is_a_column_of_the_title_strip_the_middle_and_the_status_bar() {
    let (tree, shell) = built(Panels::default());
    let root = tree.root();
    assert_eq!(shape(&tree, root), Shape::plain(Style::column().fill(), 3));
    let [_, middle, status] = children(&tree, root);
    assert_eq!(
        (tree.parent(shell.area(Area::ActivityBar)), status),
        (Some(middle), shell.area(Area::StatusBar))
    );
}

#[test]
fn the_title_strip_is_a_heading_named_cargobay_that_shows_no_folder() {
    let (tree, _shell) = built(Panels::default());
    let [title, _, _] = children(&tree, tree.root());
    assert_eq!(
        shape(&tree, title),
        Shape::new(
            Style::default()
                .width(Length::Fill(1.0))
                .height(Length::Fixed(TITLE_HEIGHT)),
            Semantics::new(Role::Heading, "Cargobay"),
            0
        )
    );
    assert_eq!(
        tree.widget::<TitleStrip>(title),
        Some(&TitleStrip::new(NO_FOLDER))
    );
    assert_eq!(
        tree.widget::<TitleStrip>(title).map(TitleStrip::workspace),
        Some("NO FOLDER")
    );
}

#[test]
fn the_middle_row_holds_the_activity_bar_then_the_side_split() {
    let (tree, shell) = built(Panels::default());
    let [_, middle, _] = children(&tree, tree.root());
    assert_eq!(shape(&tree, middle), Shape::plain(Style::row().fill(), 2));
    assert_eq!(
        children(&tree, middle),
        [
            shell.area(Area::ActivityBar),
            split_of(&tree, &shell, Area::SidePanel)
        ]
    );
}

#[test]
fn the_activity_bar_has_a_button_for_each_view_with_its_tooltip_and_explorer_active() {
    let (tree, shell) = built(Panels::default());
    let activity = shell.area(Area::ActivityBar);
    assert_eq!(
        shape(&tree, activity),
        Shape::new(
            Style::column()
                .width(Length::Fixed(ACTIVITY_WIDTH))
                .height(Length::Fill(1.0)),
            Semantics::new(Role::TabList, "Views"),
            6
        )
    );
    assert_eq!(
        tree.widget::<Surface>(activity),
        Some(&Surface {
            fill: Some(Token::Panel),
            edges: Edges::RIGHT,
        })
    );
    assert_eq!(
        children::<6>(&tree, activity),
        View::ALL.map(|view| shell.button(view))
    );
    for view in View::ALL {
        let button = shell.button(view);
        let active = view == View::Explorer;
        let semantics = Semantics::new(Role::Tab, view.name());
        let semantics = if active {
            semantics.selected()
        } else {
            semantics
        };
        assert_eq!(
            shape(&tree, button),
            Shape::new(
                Style::stack().fixed(ACTIVITY_WIDTH, ACTIVITY_WIDTH),
                semantics,
                0
            )
            .focusable()
            .tooltip(view.name()),
            "{view:?}"
        );
        assert_eq!(
            tree.widget::<ActivityButton>(button),
            Some(&ActivityButton::new(view, active)),
            "{view:?}"
        );
    }
}

#[test]
fn the_side_split_holds_the_side_panel_its_divider_and_the_main_column() {
    let (tree, shell) = built(Panels::default());
    let split = split_of(&tree, &shell, Area::SidePanel);
    assert_eq!(
        shape(&tree, split),
        Shape::plain(Style::split(Axis::Horizontal, SIDE_RATIO).fill(), 3)
    );
    let [side, divider, main] = children(&tree, split);
    assert_eq!(
        (side, Splitter::divider(&tree, split)),
        (shell.area(Area::SidePanel), Some(divider))
    );
    let splitter = side_splitter();
    assert_eq!(
        shape(&tree, divider),
        Shape::new(
            Control::style(&splitter),
            Semantics::new(Role::Splitter, "Side panel").with_value("22%"),
            0
        )
        .focusable()
    );
    assert_eq!(tree.widget::<Splitter>(divider), Some(&splitter));
    assert_eq!(
        shape(&tree, main),
        Shape::plain(
            Style::column().fill().min(Size::new(MAIN_MIN_WIDTH, 0.0)),
            1
        )
    );
    assert_eq!(
        children(&tree, main),
        [split_of(&tree, &shell, Area::Editor)]
    );
}

#[test]
fn the_side_panel_shows_the_explorer_s_title_and_empty_line() {
    let (tree, shell) = built(Panels::default());
    let side = shell.area(Area::SidePanel);
    assert_eq!(
        shape(&tree, side),
        Shape::new(side_style(), Semantics::new(Role::Pane, "Explorer"), 2)
    );
    assert_eq!(
        tree.widget::<Surface>(side),
        Some(&Surface {
            fill: Some(Token::Panel),
            edges: Edges::NONE,
        })
    );
    let [title, line] = children(&tree, side);
    assert_eq!(
        shape(&tree, title),
        Shape::new(
            Style::default(),
            Semantics::new(Role::Heading, "EXPLORER"),
            0
        )
    );
    assert_eq!(
        tree.widget::<SectionTitle>(title),
        Some(&SectionTitle::new("EXPLORER"))
    );
    assert_eq!(shape(&tree, line), Shape::plain(Style::default(), 0));
    assert_eq!(
        tree.widget::<Label>(line),
        Some(&Label::new("No folder is open.", ROW_TEXT, Token::Text2))
    );
}

#[test]
fn the_bottom_split_holds_the_editor_area_its_divider_and_the_bottom_panel() {
    let (tree, shell) = built(Panels::default());
    let split = split_of(&tree, &shell, Area::Editor);
    assert_eq!(
        shape(&tree, split),
        Shape::plain(Style::split(Axis::Vertical, EDITOR_RATIO).fill(), 3)
    );
    let [editor, divider, bottom] = children(&tree, split);
    assert_eq!(
        (editor, bottom, Splitter::divider(&tree, split)),
        (
            shell.area(Area::Editor),
            shell.area(Area::BottomPanel),
            Some(divider)
        )
    );
    let splitter = bottom_splitter();
    assert_eq!(
        shape(&tree, divider),
        Shape::new(
            Control::style(&splitter),
            Semantics::new(Role::Splitter, "Bottom panel").with_value("70%"),
            0
        )
        .focusable()
    );
    assert_eq!(tree.widget::<Splitter>(divider), Some(&splitter));
}

#[test]
fn the_editor_area_shows_the_welcome_over_the_backdrop() {
    let (tree, shell) = built(Panels::default());
    let editor = shell.area(Area::Editor);
    assert_eq!(
        shape(&tree, editor),
        Shape::new(
            Style::column()
                .fill()
                .min(Size::new(0.0, EDITOR_MIN_HEIGHT))
                .align(Align::Center, Align::Center)
                .gap(WELCOME_GAP)
                .clip(),
            Semantics::new(Role::Pane, "Editor"),
            3
        )
    );
    assert_eq!(
        tree.widget::<Surface>(editor),
        None,
        "nothing fills it, so the backdrop shows"
    );
    let [kicker, name, hint] = children(&tree, editor);
    assert_eq!(
        shape(&tree, kicker),
        Shape::new(
            Style::default(),
            Semantics::new(Role::Label, "No folder open"),
            0
        )
    );
    assert_eq!(
        tree.widget::<Kicker>(kicker),
        Some(&Kicker::new("No folder open"))
    );
    assert_eq!(shape(&tree, name), Shape::plain(Style::default(), 0));
    assert_eq!(
        tree.widget::<Label>(name),
        Some(&Label::new("Cargobay", CARD_TITLE, Token::Text))
    );
    assert_eq!(shape(&tree, hint), Shape::plain(Style::default(), 0));
    assert_eq!(
        tree.widget::<Label>(hint),
        Some(&Label::new(
            "Ctrl+Shift+P opens the command palette.",
            ROW_TEXT,
            Token::Text2
        ))
    );
}

#[test]
fn the_bottom_panel_has_the_four_tabs_with_problems_selected_over_its_empty_line() {
    let (tree, shell) = built(Panels::default());
    let bottom = shell.area(Area::BottomPanel);
    assert_eq!(
        shape(&tree, bottom),
        Shape::new(
            bottom_style(),
            Semantics::new(Role::Pane, "Bottom panel"),
            2
        )
    );
    assert_eq!(
        tree.widget::<Surface>(bottom),
        Some(&Surface {
            fill: Some(Token::Panel),
            edges: Edges::NONE,
        })
    );
    let [tabs, body] = children(&tree, bottom);
    let strip = tree.widget::<TabStrip>(tabs).expect("a tab strip");
    assert_eq!(
        (strip.name(), strip.kind(), strip.selected(), strip.target()),
        ("Bottom panel", TabKind::Chrome, Some(0), None)
    );
    assert_eq!(
        strip.tabs(),
        ["PROBLEMS", "TERMINAL", "OUTPUT", "DEVICES"].map(Tab::new)
    );
    assert_eq!(
        shape(&tree, tabs),
        Shape::new(
            Control::style(strip),
            Semantics::new(Role::TabList, "Bottom panel").with_value("tab 1 of 4"),
            0
        )
        .focusable()
    );
    assert_eq!(
        shape(&tree, body),
        Shape::plain(Style::column().padding(Insets::all(PANEL_PADDING)), 1)
    );
    let [line] = children(&tree, body);
    assert_eq!(shape(&tree, line), Shape::plain(Style::default(), 0));
    assert_eq!(
        tree.widget::<Label>(line),
        Some(&Label::new(
            "No problems have been found.",
            ROW_TEXT,
            Token::Text2
        ))
    );
}

#[test]
fn the_status_bar_shows_rust_analyzer_and_git_off_and_the_palette_s_shortcut_at_the_end() {
    let (tree, shell) = built(Panels::default());
    let status = shell.area(Area::StatusBar);
    assert_eq!(
        shape(&tree, status),
        Shape::new(
            Style::row()
                .width(Length::Fill(1.0))
                .height(Length::Fixed(STATUS_HEIGHT))
                .padding(Insets::symmetric(STATUS_PADDING, 0.0))
                .gap(STATUS_GAP)
                .align(Align::Start, Align::Center)
                .clip(),
            Semantics::new(Role::StatusBar, "Status"),
            4
        )
    );
    assert_eq!(
        tree.widget::<Surface>(status),
        Some(&Surface {
            fill: Some(Token::Bar),
            edges: Edges::TOP,
        })
    );
    let [analyzer, git, spacer, hint] = children(&tree, status);
    for (item, name) in [(analyzer, "rust-analyzer"), (git, "git")] {
        assert_eq!(
            shape(&tree, item),
            Shape::plain(
                Style::row()
                    .gap(STATUS_DOT_GAP)
                    .align(Align::Start, Align::Center),
                2
            ),
            "{name}"
        );
        let [dot, label] = children(&tree, item);
        assert_eq!(
            shape(&tree, dot),
            Shape::new(
                Style::default(),
                Semantics::new(Role::Status, name).with_value("off"),
                0
            ),
            "{name}"
        );
        assert_eq!(
            tree.widget::<StatusDot>(dot),
            Some(&StatusDot::new(name, Status::Off)),
            "{name}"
        );
        assert_eq!(
            shape(&tree, label),
            Shape::plain(Style::default(), 0),
            "{name}"
        );
        assert_eq!(
            tree.widget::<Label>(label),
            Some(&Label::new(name, PATH, Token::Text2)),
            "{name}"
        );
    }
    assert_eq!(
        shape(&tree, spacer),
        Shape::plain(Style::default().width(Length::Fill(1.0)), 0)
    );
    assert_eq!(shape(&tree, hint), Shape::plain(Style::default(), 0));
    assert_eq!(
        tree.widget::<Label>(hint),
        Some(&Label::new("Ctrl+Shift+P: commands", PATH, Token::Text2))
    );
}

/// The tree under its root, a node a line in pre-order: its id, then its
/// role and name if it has a role.
fn outline(tree: &Tree) -> String {
    let mut out = String::new();
    let mut stack = vec![(tree.root(), 0)];
    while let Some((id, depth)) = stack.pop() {
        let semantics = tree.semantics(id).expect("in the tree");
        out.push_str(&"  ".repeat(depth));
        write!(out, "{id}").expect("a string takes it");
        if semantics.role != Role::None {
            write!(out, " {} \"{}\"", semantics.role, semantics.name).expect("a string takes it");
        }
        out.push('\n');
        let below = tree.children(id).expect("in the tree");
        stack.extend(below.iter().rev().map(|&child| (child, depth + 1)));
    }
    out
}

#[test]
fn the_shell_builds_its_34_nodes_in_order_whatever_panels_show() {
    for panels in PANELS {
        let (tree, _shell) = built(panels);
        assert_eq!(
            tree.node_count(),
            35,
            "{panels:?}: the root and the shell's 34"
        );
        assert_eq!(
            outline(&tree),
            "\
0v0
  1v0 heading \"Cargobay\"
  2v0
    3v0 tab list \"Views\"
      4v0 tab \"Explorer\"
      5v0 tab \"Search\"
      6v0 tab \"Source Control\"
      7v0 tab \"Toolchains\"
      8v0 tab \"Devices\"
      9v0 tab \"Agents\"
    10v0
      11v0 pane \"Explorer\"
        14v0 heading \"EXPLORER\"
        15v0
      12v0 splitter \"Side panel\"
      13v0
        16v0
          17v0 pane \"Editor\"
            20v0 label \"No folder open\"
            21v0
            22v0
          18v0 splitter \"Bottom panel\"
          19v0 pane \"Bottom panel\"
            23v0 tab list \"Bottom panel\"
            24v0
              25v0
  26v0 status bar \"Status\"
    27v0
      28v0 status \"rust-analyzer\"
      29v0
    30v0
      31v0 status \"git\"
      32v0
    33v0
    34v0
",
            "{panels:?}"
        );
    }
}

#[test]
fn a_new_shell_shows_the_explorer_and_problems_with_nothing_open() {
    for panels in PANELS {
        let (tree, shell) = built(panels);
        assert_eq!(
            (shell.view(), shell.tab(), shell.panels()),
            (View::Explorer, PanelTab::Problems, panels)
        );
        assert_eq!(
            (shell.palette(), shell.tooltip(), shell.next_deadline()),
            (None, None, None),
            "{panels:?}"
        );
        assert_eq!(
            (tree.overlays(), tree.modal(), tree.focused()),
            (Vec::new(), None, None),
            "{panels:?}"
        );
    }
}

#[test]
fn a_new_shell_has_the_shell_s_registry_and_the_bundled_keymap_in_its_start_mode() {
    let (_tree, shell) = built(Panels::default());
    let registry = commands::registry();
    assert_eq!(shell.registry().entries(), registry.entries());
    let bundled = Keymap::bundled(&registry, None, None);
    let engine = shell.keymap_engine();
    assert_eq!(engine.keymap(), &bundled);
    assert_eq!(engine.stack().collect::<Vec<_>>(), [bundled.start()]);
    assert_eq!(engine.pending(), []);
}

#[test]
fn a_side_panel_hidden_at_the_start_hides_it_and_its_divider_and_makes_its_split_a_row() {
    let (tree, shell) = built(Panels {
        side: false,
        bottom: true,
    });
    let split = split_of(&tree, &shell, Area::SidePanel);
    let [side, divider, _] = children(&tree, split);
    assert_eq!(tree.style(split), Some(&Style::row().fill()));
    assert_eq!(tree.style(side), Some(&side_style().hidden()));
    assert_eq!(
        tree.style(divider),
        Some(&Control::style(&side_splitter()).hidden())
    );
    assert_eq!(tree.widget::<Splitter>(divider), Some(&side_splitter()));
    // The bottom panel's split is as built.
    let split = split_of(&tree, &shell, Area::Editor);
    let [_, divider, bottom] = children(&tree, split);
    assert_eq!(
        tree.style(split),
        Some(&Style::split(Axis::Vertical, EDITOR_RATIO).fill())
    );
    assert_eq!(tree.style(bottom), Some(&bottom_style()));
    assert_eq!(
        tree.style(divider),
        Some(&Control::style(&bottom_splitter()))
    );
}

#[test]
fn a_bottom_panel_hidden_at_the_start_hides_it_and_its_divider_and_makes_its_split_a_column() {
    let (tree, shell) = built(Panels {
        side: true,
        bottom: false,
    });
    let split = split_of(&tree, &shell, Area::Editor);
    let [_, divider, bottom] = children(&tree, split);
    assert_eq!(tree.style(split), Some(&Style::column().fill()));
    assert_eq!(tree.style(bottom), Some(&bottom_style().hidden()));
    assert_eq!(
        tree.style(divider),
        Some(&Control::style(&bottom_splitter()).hidden())
    );
    assert_eq!(tree.widget::<Splitter>(divider), Some(&bottom_splitter()));
    // The side panel's split is as built.
    let split = split_of(&tree, &shell, Area::SidePanel);
    let [side, divider, _] = children(&tree, split);
    assert_eq!(
        tree.style(split),
        Some(&Style::split(Axis::Horizontal, SIDE_RATIO).fill())
    );
    assert_eq!(tree.style(side), Some(&side_style()));
    assert_eq!(tree.style(divider), Some(&Control::style(&side_splitter())));
}

#[test]
fn panels_hidden_at_the_start_show_again_split_at_their_ratios() {
    let (mut tree, mut shell) = built(Panels {
        side: false,
        bottom: false,
    });
    for command in [Command::ToggleSidePanel, Command::ToggleBottomPanel] {
        assert_eq!(shell.run(&mut tree, command), Ok(Flow::Continue));
    }
    assert_eq!(shell.panels(), Panels::default());
    let split = split_of(&tree, &shell, Area::SidePanel);
    let [side, divider, _] = children(&tree, split);
    assert_eq!(
        [tree.style(split), tree.style(side), tree.style(divider)],
        [
            Some(&Style::split(Axis::Horizontal, SIDE_RATIO).fill()),
            Some(&side_style()),
            Some(&Control::style(&side_splitter()))
        ]
    );
    let split = split_of(&tree, &shell, Area::Editor);
    let [_, divider, bottom] = children(&tree, split);
    assert_eq!(
        [tree.style(split), tree.style(bottom), tree.style(divider)],
        [
            Some(&Style::split(Axis::Vertical, EDITOR_RATIO).fill()),
            Some(&bottom_style()),
            Some(&Control::style(&bottom_splitter()))
        ]
    );
}

// A new shell laid out at 1280 × 800: its accessibility tree and its tab
// order, for each way the panels can show.

/// The accessibility tree's lines for the title strip and the activity
/// bar.
const A11Y_TOP: &str = "\
heading \"Cargobay\"
tab list \"Views\"
  tab \"Explorer\" description \"Explorer\" focusable selected
  tab \"Search\" description \"Search\" focusable
  tab \"Source Control\" description \"Source Control\" focusable
  tab \"Toolchains\" description \"Toolchains\" focusable
  tab \"Devices\" description \"Devices\" focusable
  tab \"Agents\" description \"Agents\" focusable
";

/// Its lines for the side panel and its divider.
const A11Y_SIDE: &str = "\
pane \"Explorer\"
  heading \"EXPLORER\"
splitter \"Side panel\" = \"22%\" focusable
";

/// Its lines for the editor area.
const A11Y_EDITOR: &str = "\
pane \"Editor\"
  label \"No folder open\"
";

/// Its lines for the bottom panel and its divider, laid out, so that the
/// strip has its tabs' nodes.
const A11Y_BOTTOM: &str = "\
splitter \"Bottom panel\" = \"70%\" focusable
pane \"Bottom panel\"
  tab list \"Bottom panel\" = \"tab 1 of 4\" focusable
    tab \"PROBLEMS\" selected
    tab \"TERMINAL\"
    tab \"OUTPUT\"
    tab \"DEVICES\"
";

/// Its lines for the status bar.
const A11Y_STATUS: &str = "\
status bar \"Status\"
  status \"rust-analyzer\" = \"off\"
  status \"git\" = \"off\"
";

#[test]
fn the_accessibility_tree_of_a_new_shell_holds_its_parts_and_only_the_shown_panels() {
    for panels in PANELS {
        let (tree, _shell) = shell_in(Size::new(1280.0, 800.0), panels);
        let mut expected = A11Y_TOP.to_string();
        if panels.side {
            expected.push_str(A11Y_SIDE);
        }
        expected.push_str(A11Y_EDITOR);
        if panels.bottom {
            expected.push_str(A11Y_BOTTOM);
        }
        expected.push_str(A11Y_STATUS);
        assert_eq!(tree.accessibility().to_string(), expected, "{panels:?}");
    }
}

#[test]
fn the_tab_order_runs_through_the_buttons_then_the_shown_dividers_and_tab_strip() {
    for panels in PANELS {
        let (tree, shell) = shell_in(Size::new(1280.0, 800.0), panels);
        let mut expected = View::ALL.map(|view| shell.button(view)).to_vec();
        if panels.side {
            let [_, divider, _] = children(&tree, split_of(&tree, &shell, Area::SidePanel));
            expected.push(divider);
        }
        if panels.bottom {
            let [_, divider, _] = children(&tree, split_of(&tree, &shell, Area::Editor));
            expected.extend([divider, tab_strip(&tree, &shell)]);
        }
        assert_eq!(tree.tab_order(), expected, "{panels:?}");
    }
}

// The wiring of tabs and views through the nodes the shell keeps: a tab
// chosen in the strip by a key, laid out, and a tab and a view shown by
// command, before any layout.

#[test]
fn choosing_a_tab_in_the_strip_selects_it_and_shows_its_line() {
    let size = Size::new(1280.0, 800.0);
    let (mut tree, mut shell) = shell_in(size, Panels::default());
    let tabs = tab_strip(&tree, &shell);
    tree.set_focus(tabs, true).expect("focusable");
    let flow = send(
        &mut tree,
        &mut shell,
        size,
        &[key(Key::Right, Modifiers::NONE)],
        Instant::now(),
    );
    assert_eq!((flow, shell.tab()), (Flow::Continue, PanelTab::Terminal));
    assert_eq!(
        tree.widget::<TabStrip>(tabs).and_then(TabStrip::selected),
        Some(1)
    );
    assert_eq!(
        bottom_line(&tree, &shell),
        Label::new("No terminal is open.", ROW_TEXT, Token::Text2)
    );
}

#[test]
fn showing_a_tab_by_command_selects_it_in_the_strip_and_shows_its_line() {
    let (mut tree, mut shell) = built(Panels::default());
    assert_eq!(
        shell.run(&mut tree, Command::ShowTab(PanelTab::Output)),
        Ok(Flow::Continue)
    );
    assert_eq!(shell.tab(), PanelTab::Output);
    let tabs = tab_strip(&tree, &shell);
    assert_eq!(
        tree.widget::<TabStrip>(tabs).and_then(TabStrip::selected),
        Some(2)
    );
    assert_eq!(
        tree.semantics(tabs)
            .and_then(|semantics| semantics.value.clone()),
        Some("tab 3 of 4".to_string())
    );
    assert_eq!(
        bottom_line(&tree, &shell),
        Label::new("Nothing has been written yet.", ROW_TEXT, Token::Text2)
    );
}

#[test]
fn showing_a_view_renames_the_side_panel_and_marks_only_its_button_active() {
    let (mut tree, mut shell) = built(Panels::default());
    let side = shell.area(Area::SidePanel);
    let [title, line] = children(&tree, side);
    assert_eq!(
        shell.run(&mut tree, Command::Show(View::Search)),
        Ok(Flow::Continue)
    );
    assert_eq!(
        tree.semantics(side),
        Some(&Semantics::new(Role::Pane, "Search"))
    );
    // A new title first, as a section title's text is set when it is made;
    // the same line after it, saying something else.
    let [new_title, same_line] = children(&tree, side);
    assert!(!tree.contains(title), "the old title is gone");
    assert_eq!(
        (
            tree.widget::<SectionTitle>(new_title),
            tree.semantics(new_title)
        ),
        (
            Some(&SectionTitle::new("SEARCH")),
            Some(&Semantics::new(Role::Heading, "SEARCH"))
        )
    );
    assert_eq!(same_line, line);
    assert_eq!(
        tree.widget::<Label>(line),
        Some(&Label::new(
            "Open a folder to search it.",
            ROW_TEXT,
            Token::Text2
        ))
    );
    for view in View::ALL {
        let button = shell.button(view);
        let active = view == View::Search;
        assert_eq!(
            (
                tree.widget::<ActivityButton>(button)
                    .map(ActivityButton::is_active),
                tree.semantics(button).map(|semantics| semantics.selected)
            ),
            (Some(active), Some(active)),
            "{view:?}"
        );
    }
}
