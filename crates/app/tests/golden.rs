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

//! The golden scenes of the shell (M3.4, ADR-0060) and of the editor view
//! (M4.1, ADR-0063), as ADR-0044 and `docs/04-quality.md` → "Golden
//! frames" describe them: `editor`'s widgets in a `ui` tree, painted by
//! `cargobay-gui`'s [`Painter`]. One test per scene, named after it.
//!
//! - **The shell** (`shell_*`), over jabbott.dev's backdrop, as the window
//!   shows it, with the activity bar's icons registered as the binary
//!   registers them: at 1280 × 800 and 1920 × 1080, with the command
//!   palette open, and at scale 2. The shell is told the time, which
//!   paints nothing: no pointer rests anywhere, so no tooltip opens.
//! - **The editor view** (`editor_view_*`), alone, filling the window. It
//!   is opaque, `editor-bg` under everything it draws, so each scene
//!   paints over the theme's `bg` and checks that over another base it
//!   paints the same pixels. Its texts are written here, not read from
//!   disk: [`fixture`], Rust-like code with tab-indented lines, lines
//!   longer than the window, and a line of hidden characters (NUL, U+202E,
//!   U+200B, U+2028) and the flag of Wales, shown with a selection over
//!   two lines and a second caret, with keyboard focus, at 800 × 480 with
//!   soft wrap off and on, and at 400 × 240 at scale 2; [`ten_thousand`]
//!   lines, scrolled to the end and sideways, with pointer focus, which
//!   shows the cursor and no focus outline; and a line past
//!   [`MAX_LINE_BYTES`], scrolled sideways to its cut marker.
//! - **The workbench** (`workbench_*`, M4.13, ADR-0070), over the
//!   backdrop at 1280 × 800: the explorer of a folder [`project`] writes,
//!   its `src` folder open and its ignored entries dimmed, with `main.rs`
//!   open; two groups, `main.rs` split to the right and `lib.rs` opened
//!   there; the trust prompt over the explorer, for a path written
//!   here, with a warning about each of three folders; and the close
//!   question (M4.3, ADR-0082) over `Cargo.toml` and `README.md`, both
//!   changed: files at the folder's top, whose paths show the same on
//!   every OS. The title strip names the folder, `cargobay`.
//! - **Find and replace** (`workbench_find_*` and `workbench_replace_*`,
//!   M4.16, ADR-0088), in the same workbench over `main.rs`: the find
//!   widget at the top right of the editor, its field focused, searching
//!   for `greeting`, both matches painted in `amber-halo` and the first
//!   selected; and the widget with its replace row, the regular
//!   expression toggle on, `let (\w+)` found once and selected, and
//!   `let mut $1` typed in the focused replacement field. Each search runs
//!   as the binary's workers run it, on this thread.
//!
//! When [`DIR_VAR`] names a directory, each scene writes what it painted
//! there as `<scene>.pam`; `cargo xtask golden` sets it, and compares each
//! file with `tests/golden/<scene>.qoi`, exactly. Unset, as in `cargo
//! test`, the scenes paint and write nothing. The PAM file holds the
//! framebuffer's premultiplied bytes in RGBA order, rows from the top, as
//! `cargobay-gui`'s scenes write it.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use cargobay_core::geom::{DevicePoint, DeviceSize, Point, Scale, Size};
use cargobay_core::input::{InputEvent, Key, Modifiers, ScrollDelta};
use cargobay_editor::shell::{Panels, Shell, View};
use cargobay_editor::view::{CUT_MARKER, EditorView, MAX_LINE_BYTES};
use cargobay_editor::workbench::{self, DIALOG_DELAY, Workbench};
use cargobay_gfx::backdrop::{Backdrop, BackdropStyle};
use cargobay_gfx::framebuffer::Framebuffer;
use cargobay_gui::{Icon, Painter, icons};
use cargobay_text::{Cursor, Rope, Selection};
use cargobay_ui::Tree;
use cargobay_ui::draw::Command;
use cargobay_ui::layout::Axis;
use cargobay_ui::metrics::TextMetrics;
use cargobay_ui::theme::Token;
use cargobay_ui::widgets::ScrollBar;
use cargobay_workspace::buffers::{BufferId, Buffers};
use cargobay_workspace::folder::Folder;
use cargobay_workspace::trust::{Concern, Verdict, Warning};

/// Names the directory the scenes write to; `cargo xtask golden` sets it.
const DIR_VAR: &str = "CARGOBAY_GOLDEN_DIR";

/// The outline `view`'s button shows, as the binary registers it.
fn icon(view: View) -> Icon {
    match view {
        View::Explorer => icons::files(),
        View::Search => icons::search(),
        View::SourceControl => icons::branch(),
        View::Toolchains => icons::wrench(),
        View::Devices => icons::device(),
        View::Agents => icons::spark(),
    }
}

/// A painter with the activity bar's icons.
fn painter() -> Painter {
    let mut painter = Painter::new().expect("the bundled faces load");
    for view in View::ALL {
        painter.set_icon(view.icon(), icon(view));
    }
    painter
}

/// Builds the shell, lets `prepare` act on it after a first layout, with
/// the painter's metrics, and paints the whole window of `size` logical units at `factor` over the
/// backdrop, as `name`.
fn render(
    name: &str,
    size: Size,
    factor: f32,
    prepare: impl FnOnce(&mut Tree, &mut Shell, &dyn TextMetrics, Size),
) {
    let scale = Scale::new(factor).expect("a scale");
    let mut painter = painter();
    let mut tree = Tree::new();
    let mut shell = Shell::new(&mut tree, Panels::default()).expect("the shell builds");
    let _ = tree.frame(size, &painter.metrics(scale));
    prepare(&mut tree, &mut shell, &painter.metrics(scale), size);
    tree.invalidate_all();
    let frame = tree
        .frame(size, &painter.metrics(scale))
        .expect("a whole frame");
    let device = DeviceSize::new((size.width * factor) as i32, (size.height * factor) as i32);
    let mut backdrop = Backdrop::new();
    backdrop
        .ensure(device, scale, &BackdropStyle::jabbott_dev())
        .expect("a backdrop");
    let mut target = Framebuffer::new(device).expect("a window");
    let painted = painter
        .paint(&mut target, &backdrop.base().view(), &frame, scale)
        .expect("painted");
    assert_eq!(painted.rects(), [target.bounds()], "the frame is whole");
    assert!(
        tree.frame(size, &painter.metrics(scale)).is_none(),
        "the shell is idle after it"
    );
    assert_ne!(
        target.pixel(DevicePoint::new(device.width / 2, 4)),
        backdrop.base().pixel(DevicePoint::new(device.width / 2, 4)),
        "the title strip covers the backdrop"
    );
    save(name, &target);
}

/// Writes `frame` as `<name>.pam` into the directory [`DIR_VAR`] names, if
/// it names one.
fn save(name: &str, frame: &Framebuffer) {
    let Some(dir) = env::var_os(DIR_VAR).filter(|dir| !dir.is_empty()) else {
        return;
    };
    let path = PathBuf::from(dir).join(format!("{name}.pam"));
    fs::write(&path, pam(frame)).unwrap_or_else(|error| {
        panic!("cannot write {}: {error}", path.display());
    });
}

/// `frame` as a PAM file: RGBA, rows from the top, the premultiplied bytes
/// unchanged.
fn pam(frame: &Framebuffer) -> Vec<u8> {
    let size = frame.size();
    let mut file = format!(
        "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
        size.width, size.height
    )
    .into_bytes();
    let row_bytes = frame.stride();
    for row in frame.bytes().chunks_exact(row_bytes) {
        for &[b, g, r, a] in row.as_chunks::<4>().0 {
            file.extend_from_slice(&[r, g, b, a]);
        }
    }
    file
}

#[test]
fn shell_1280x800() {
    render(
        "shell_1280x800",
        Size::new(1280.0, 800.0),
        1.0,
        |_, _, _, _| {},
    );
}

#[test]
fn shell_1920x1080() {
    render(
        "shell_1920x1080",
        Size::new(1920.0, 1080.0),
        1.0,
        |_, _, _, _| {},
    );
}

#[test]
fn shell_palette_1280x800() {
    render(
        "shell_palette_1280x800",
        Size::new(1280.0, 800.0),
        1.0,
        |tree, shell, metrics, size| {
            let now = Instant::now();
            let open = InputEvent::KeyDown {
                key: Key::P,
                modifiers: Modifiers::CTRL.union(Modifiers::SHIFT),
                repeat: false,
            };
            shell.handle(tree, &open, now).expect("handled");
            let _ = tree.frame(size, metrics);
            for c in ["t", "o", "g"] {
                shell
                    .handle(tree, &InputEvent::Text(c.to_string()), now)
                    .expect("handled");
                let _ = tree.frame(size, metrics);
            }
            assert!(shell.palette().is_some());
        },
    );
}

#[test]
fn shell_960x600_scale_2() {
    render(
        "shell_960x600_scale_2",
        Size::new(960.0, 600.0),
        2.0,
        |_, _, _, _| {},
    );
}

/// The flag of Wales: a black flag, five tag characters and a cancel tag,
/// one grapheme cluster.
const WALES: &str = "\u{1F3F4}\u{E0067}\u{E0062}\u{E0077}\u{E006C}\u{E0073}\u{E007F}";

/// The editor view's scenes' Rust-like code, 23 lines with no line break
/// at the end: two lines indented with a tab (8 and 9); a line of hidden
/// characters, NUL, U+202E (right-to-left override), U+200B (zero-width
/// space) and U+2028 (line separator), each shown as a marker, and the
/// flag of Wales, shown whole (4); a line of prose longer than an 800-unit
/// window, which soft wrap breaks at a space (19); and a line of digits
/// with no space in its string, which it breaks after `= ` and then inside
/// the string (20). The selection and the caret [`mark`] puts are in the
/// first eleven lines, which every scene of it shows.
fn fixture() -> String {
    let hidden = format!(
        "const HIDDEN: &str = \"nul \0, rlo \u{202E}, zwsp \u{200B}, ls \u{2028}, {WALES}\";"
    );
    [
        "use std::fmt;",
        "",
        "/// Characters that would hide or reorder code show as markers.",
        hidden.as_str(),
        "",
        "/// A point on the grid, its fields indented with a tab.",
        "struct Point {",
        "\tx: i32,",
        "\ty: i32,",
        "}",
        "",
        "impl fmt::Display for Point {",
        "    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {",
        "        write!(f, \"({}, {})\", self.x, self.y)",
        "    }",
        "}",
        "",
        "fn main() {",
        "    let message = \"This line runs past the right edge of the window, so the view \
         scrolls sideways to show the rest of it.\";",
        "    let digits = \"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\
         0123456789abcdef0123456789abcdef\";",
        "    let origin = Point { x: 0, y: 0 };",
        "    println!(\"{origin} {message} {digits} {HIDDEN}\");",
        "}",
    ]
    .join("\n")
}

/// Puts the fixture's selection and gives the view keyboard focus: a
/// selection over two lines, from `Point` on line 7 to after the `x` on
/// line 8, its head there; and a second caret after `use std::` on line
/// 1.
fn mark(tree: &mut Tree, view: EditorView) {
    let text = view.text(tree).expect("its text").to_string();
    let anchor = text.find("Point {").expect("line 7");
    let head = text.find("\tx: i32").expect("line 8") + "\tx".len();
    let caret = text.find("std::").expect("line 1") + "std::".len();
    view.set_selection(
        tree,
        Selection::new(Cursor::new(anchor, head), [Cursor::caret(caret)]),
    )
    .expect("a selection over two lines and a caret");
    tree.set_focus(view.text_node(), true)
        .expect("keyboard focus");
}

/// 10,000 lines of Rust-like code, with no line break at the end: a
/// function every ten lines, each a signature, a comment of 112 to 115
/// bytes, seven `let`s of 57 to 60, and a closing brace.
fn ten_thousand() -> String {
    (0..10_000)
        .map(|n: usize| match n % 10 {
            0 => format!("fn step_{n}(input: &[u32]) -> u32 {{"),
            1 => format!(
                "    // Step {n} folds the values of its input, each times its place, into the \
                 one number that the next step reads."
            ),
            9 => "}".to_string(),
            k => format!("    let value_{k} = input.get({k}).copied().unwrap_or({n}) * {k};"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Draws frames and updates the view, as the main loop does, until
/// neither has anything left to do.
fn settle(tree: &mut Tree, view: EditorView, size: Size, metrics: &dyn TextMetrics) {
    for _ in 0..8 {
        let drew = tree.frame(size, metrics).is_some();
        let changed = view.update(tree, &[], metrics).expect("updated");
        if !drew && !changed {
            return;
        }
    }
    panic!("the view never settled");
}

/// A wheel event at the middle of the view's text area: `x` notches
/// across and `y` down.
fn notch(tree: &Tree, view: EditorView, x: f32, y: f32) -> InputEvent {
    let area = tree.bounds(view.text_node()).expect("laid out");
    InputEvent::Wheel {
        delta: ScrollDelta::Lines { x, y },
        position: Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0),
        modifiers: Modifiers::NONE,
    }
}

/// The offset of the view's scrollbar on `axis`, and the most it can be.
fn bar(tree: &Tree, view: EditorView, axis: Axis) -> (f32, f32) {
    let bar = tree
        .widget::<ScrollBar>(view.scroll_bar(axis))
        .expect("a scrollbar");
    (bar.offset(), bar.max_offset())
}

/// Builds a view of `text` filling a window of `size` logical units, lets
/// `prepare` act on it after a first layout, with the painter's metrics,
/// settles it, and paints the whole window at `factor` as `name`. The
/// view is opaque, so over the theme's `bg` and over `teal` it paints the
/// same pixels.
fn render_view(
    name: &str,
    size: Size,
    factor: f32,
    text: &str,
    prepare: impl FnOnce(&mut Tree, EditorView, &dyn TextMetrics),
) {
    let scale = Scale::new(factor).expect("a scale");
    let mut painter = Painter::new().expect("the bundled faces load");
    let mut tree = Tree::new();
    let root = tree.root();
    let view =
        EditorView::insert(&mut tree, root, "main.rs", Rope::from(text)).expect("the view builds");
    {
        let metrics = painter.metrics(scale);
        let _ = tree.frame(size, &metrics);
        prepare(&mut tree, view, &metrics);
        settle(&mut tree, view, size, &metrics);
    }
    tree.invalidate_all();
    let frame = tree
        .frame(size, &painter.metrics(scale))
        .expect("a whole frame");
    let device = DeviceSize::new((size.width * factor) as i32, (size.height * factor) as i32);
    let paint = |painter: &mut Painter, token: Token| {
        let mut base = Framebuffer::new(device).expect("a base");
        base.clear(tree.theme().color(token).premultiply());
        let mut target = Framebuffer::new(device).expect("a window");
        let painted = painter
            .paint(&mut target, &base.view(), &frame, scale)
            .expect("painted");
        assert_eq!(painted.rects(), [target.bounds()], "the frame is whole");
        (target, base)
    };
    let (target, base) = paint(&mut painter, Token::Bg);
    let (over_teal, _) = paint(&mut painter, Token::Teal);
    assert_ne!(target, base, "the view drew something");
    assert!(
        target == over_teal,
        "nothing of the base shows through the view"
    );
    let metrics = painter.metrics(scale);
    assert!(tree.frame(size, &metrics).is_none(), "idle after it");
    assert!(
        !view.update(&mut tree, &[], &metrics).expect("updated"),
        "idle after it"
    );
    save(name, &target);
}

#[test]
fn editor_view_800x480() {
    render_view(
        "editor_view_800x480",
        Size::new(800.0, 480.0),
        1.0,
        &fixture(),
        |tree, view, _| {
            mark(tree, view);
            let state = tree.state(view.text_node()).expect("a state");
            assert!(state.focused && state.focus_visible, "{state:?}");
        },
    );
}

#[test]
fn editor_view_wrap_800x480() {
    render_view(
        "editor_view_wrap_800x480",
        Size::new(800.0, 480.0),
        1.0,
        &fixture(),
        |tree, view, _| {
            mark(tree, view);
            view.set_wrap(tree, true).expect("wrap");
            let hidden = tree
                .style(view.scroll_bar(Axis::Horizontal))
                .map(|style| style.hidden);
            assert_eq!(hidden, Some(true), "no horizontal scrollbar");
        },
    );
}

#[test]
fn editor_view_scrolled_800x480() {
    render_view(
        "editor_view_scrolled_800x480",
        Size::new(800.0, 480.0),
        1.0,
        &ten_thousand(),
        |tree, view, metrics| {
            let rope = view.text(tree).expect("its text").clone();
            assert_eq!(rope.len_lines(), 10_000);
            // A caret 40 bytes into line 9,996, a `let`, and pointer focus.
            let caret = rope.line_to_byte(9_995).expect("line 9,996") + 40;
            view.set_selection(tree, Selection::caret(caret))
                .expect("a caret");
            tree.set_focus(view.text_node(), false).expect("focus");
            // The last line at the bottom, then two notches sideways.
            assert!(
                view.scroll_into_view(tree, rope.len(), metrics)
                    .expect("the end")
            );
            settle(tree, view, Size::new(800.0, 480.0), metrics);
            for _ in 0..2 {
                view.handle(tree, &notch(tree, view, 1.0, 0.0), metrics)
                    .expect("handled");
                settle(tree, view, Size::new(800.0, 480.0), metrics);
            }
            let position = view.position(tree).expect("a position");
            assert_eq!(position.x, 2.0 * 3.0 * 21.0, "{position:?}");
            assert!(position.line > 9_970, "{position:?}");
            let (offset, most) = bar(tree, view, Axis::Vertical);
            assert_eq!(offset, most, "the vertical thumb at its end");
            let (offset, most) = bar(tree, view, Axis::Horizontal);
            assert!(offset > 0.0 && offset < most, "{offset} of {most}");
            let state = tree.state(view.text_node()).expect("a state");
            assert!(state.focused && !state.focus_visible, "{state:?}");
        },
    );
}

#[test]
fn editor_view_cut_800x480() {
    // `static TABLE: [u16; 2600] = [0, 1, …, 2599];`: 14,519 bytes of
    // ASCII, cut at byte 10,000.
    let numbers: Vec<String> = (0..2600).map(|n: u32| n.to_string()).collect();
    let table = format!("static TABLE: [u16; 2600] = [{}];", numbers.join(", "));
    assert!(table.len() > MAX_LINE_BYTES + 4_000, "{}", table.len());
    let text = format!("/// The first 2,600 numbers.\n{table}\n\nfn main() {{}}");
    render_view(
        "editor_view_cut_800x480",
        Size::new(800.0, 480.0),
        1.0,
        &text,
        |tree, view, metrics| {
            // A caret at the table's end, past the cut, shows at the
            // marker; then a notch on, to the line's end.
            let end = text.find("];").expect("the table's end") + "];".len();
            view.set_selection(tree, Selection::caret(end))
                .expect("a caret");
            tree.set_focus(view.text_node(), true).expect("focus");
            assert!(view.scroll_into_view(tree, end, metrics).expect("the end"));
            settle(tree, view, Size::new(800.0, 480.0), metrics);
            view.handle(tree, &notch(tree, view, 1.0, 0.0), metrics)
                .expect("handled");
            settle(tree, view, Size::new(800.0, 480.0), metrics);
            let (offset, most) = bar(tree, view, Axis::Horizontal);
            assert!(offset > 0.0 && offset == most, "{offset} of {most}");
            tree.invalidate_all();
            let frame = tree
                .frame(Size::new(800.0, 480.0), metrics)
                .expect("a frame");
            let cut = frame.list.commands().iter().any(|command| {
                matches!(command, Command::Text { text, color, .. }
                    if text == CUT_MARKER && *color == tree.theme().color(Token::Text3))
            });
            assert!(cut, "the cut marker shows");
        },
    );
}

#[test]
fn editor_view_400x240_scale_2() {
    render_view(
        "editor_view_400x240_scale_2",
        Size::new(400.0, 240.0),
        2.0,
        &fixture(),
        |tree, view, _| mark(tree, view),
    );
}

/// A folder of its own for a scene, holding the folder the workbench
/// opens, `cargobay`, whose path no scene paints; removed when dropped
/// unless the scene failed.
struct Scratch(PathBuf);

impl Scratch {
    fn new(scene: &str) -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = env::temp_dir().join(format!(
            "cargobay-golden-{scene}-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        // A folder left by an earlier run with the same process id.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("cargobay")).expect("make a scratch folder");
        Self(dir)
    }

    /// The folder the workbench opens.
    fn project(&self) -> PathBuf {
        self.0.join("cargobay")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            // Best effort: a folder left behind is only clutter.
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// `main.rs` of [`project`].
const MAIN: &str =
    "fn main() {\n    let greeting = \"Hello, Cargobay\";\n    println!(\"{greeting}\");\n}\n";

/// `lib.rs` of [`project`].
const LIB: &str =
    "//! Adds numbers.\n\npub fn add(left: u64, right: u64) -> u64 {\n    left + right\n}\n";

/// Writes a small Rust project in `dir`: an ignore file, an ignored
/// folder and file, `src` with `main.rs` and `lib.rs`, and a manifest and
/// a README.
fn project(dir: &Path) {
    let files: [(&str, &str); 7] = [
        (".gitignore", "target/\n*.log\n"),
        ("Cargo.toml", "[package]\nname = \"hello\"\n"),
        ("README.md", "# Hello\n"),
        ("build.log", ""),
        ("src/main.rs", MAIN),
        ("src/lib.rs", LIB),
        ("target/debug/hello", ""),
    ];
    for (path, text) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("make the folders");
        fs::write(path, text).expect("write the file");
    }
}

/// The workbench of a scene, with the owner's buffers and the painter's
/// metrics, which events are handled with.
struct Bench<'m> {
    tree: Tree,
    workbench: Workbench,
    buffers: Buffers,
    metrics: &'m dyn TextMetrics,
    size: Size,
}

impl Bench<'_> {
    /// Gives `event` to the workbench at `now`, then lays out.
    fn send(&mut self, event: &InputEvent, now: Instant) -> Vec<workbench::Request> {
        let reply = self
            .workbench
            .handle(&mut self.tree, &mut self.buffers, event, now, self.metrics)
            .expect("handled");
        let _ = self.tree.frame(self.size, self.metrics);
        reply.requests
    }

    /// Opens `folder` in the explorer, its top folder read, then `src`.
    fn open_folder(&mut self, folder: &Path, now: Instant) {
        let folder = Folder::open(folder).expect("a folder");
        let job = self
            .workbench
            .open_folder(&mut self.tree, folder)
            .expect("opens")
            .expect("a read");
        let done = job.run();
        assert!(
            self.workbench
                .finish_read(&mut self.tree, done)
                .expect("shown")
        );
        let _ = self.tree.frame(self.size, self.metrics);
        self.tree
            .set_focus(self.workbench.files(), false)
            .expect("focusable");
        let keys = [Key::Home, Key::Right];
        let mut requests = Vec::new();
        for key in keys {
            let modifiers = Modifiers::NONE;
            let down = InputEvent::KeyDown {
                key,
                modifiers,
                repeat: false,
            };
            requests.extend(self.send(&down, now));
            // Let go, as a keyboard does: a key held keeps a dialog's
            // buttons that act disabled (ADR-0079).
            requests.extend(self.send(&InputEvent::KeyUp { key, modifiers }, now));
        }
        let [workbench::Request::ReadDir(job)] = <[_; 1]>::try_from(requests).expect("a read")
        else {
            panic!("a read of `src`");
        };
        assert!(
            self.workbench
                .finish_read(&mut self.tree, job.run())
                .expect("shown")
        );
        let _ = self.tree.frame(self.size, self.metrics);
    }

    /// Presses `key` with `modifiers` at `now` and lets it go.
    fn key(&mut self, key: Key, modifiers: Modifiers, now: Instant) {
        let down = InputEvent::KeyDown {
            key,
            modifiers,
            repeat: false,
        };
        assert!(self.send(&down, now).is_empty(), "nothing to carry out");
        let up = InputEvent::KeyUp { key, modifiers };
        assert!(self.send(&up, now).is_empty(), "nothing to carry out");
    }

    /// Types `text` at `now`.
    fn typed(&mut self, text: &str, now: Instant) {
        let event = InputEvent::Text(text.to_string());
        assert!(self.send(&event, now).is_empty(), "nothing to carry out");
    }

    /// Runs the find searches that are due, as the binary's workers do,
    /// and gives the workbench what each found, until none is due.
    fn search(&mut self) {
        for _ in 0..8 {
            let requests = self
                .workbench
                .searches(&mut self.tree, &self.buffers)
                .expect("searches");
            if requests.is_empty() {
                return;
            }
            for request in requests {
                let workbench::Request::Find(job) = request else {
                    panic!("only searches are due: {request:?}");
                };
                let found = self
                    .workbench
                    .finish_find(&mut self.tree, &self.buffers, job.run(), self.metrics)
                    .expect("shown");
                assert!(found, "the result of the search asked for is used");
            }
            let _ = self.tree.frame(self.size, self.metrics);
        }
        panic!("the searches never settled");
    }

    /// Loads the file at `path` and opens it in the active group.
    fn open(&mut self, path: &Path) -> BufferId {
        let id = self
            .buffers
            .finish_load(self.buffers.open(path).run())
            .expect("loads")
            .id;
        assert!(
            self.workbench
                .open(&mut self.tree, &self.buffers, id)
                .expect("opens")
        );
        let _ = self.tree.frame(self.size, self.metrics);
        id
    }

    /// Draws frames and updates each group's editor, as the main loop
    /// does, until nothing is left to do.
    fn settle(&mut self) {
        for _ in 0..8 {
            let drew = self.tree.frame(self.size, self.metrics).is_some();
            let mut changed = false;
            for group in 0..self.workbench.group_count() {
                if let Some(editor) = self.workbench.shown(group) {
                    changed |= editor
                        .view()
                        .update(&mut self.tree, &[], self.metrics)
                        .expect("updated");
                }
            }
            if !drew && !changed {
                return;
            }
        }
        panic!("the workbench never settled");
    }
}

/// Builds the workbench with a folder [`project`] writes, lets `prepare`
/// act on it after a first layout, settles it, and paints the window of
/// 1280 × 800 over the backdrop, as `name`.
fn render_workbench(name: &str, prepare: impl FnOnce(&mut Bench<'_>, &Path, Instant)) {
    let size = Size::new(1280.0, 800.0);
    let scale = Scale::new(1.0).expect("a scale");
    let scratch = Scratch::new(name);
    project(&scratch.project());
    let mut painter = painter();
    let frame = {
        let metrics = painter.metrics(scale);
        let mut tree = Tree::new();
        let workbench = Workbench::new(&mut tree, Panels::default()).expect("builds");
        let mut bench = Bench {
            tree,
            workbench,
            buffers: Buffers::new(),
            metrics: &metrics,
            size,
        };
        let _ = bench.tree.frame(size, &metrics);
        prepare(&mut bench, &scratch.project(), Instant::now());
        bench.settle();
        bench.tree.invalidate_all();
        let frame = bench.tree.frame(size, &metrics).expect("a whole frame");
        assert!(
            bench.tree.frame(size, &metrics).is_none(),
            "the workbench is idle after it"
        );
        frame
    };
    let device = DeviceSize::new(size.width as i32, size.height as i32);
    let mut backdrop = Backdrop::new();
    backdrop
        .ensure(device, scale, &BackdropStyle::jabbott_dev())
        .expect("a backdrop");
    let mut target = Framebuffer::new(device).expect("a window");
    let painted = painter
        .paint(&mut target, &backdrop.base().view(), &frame, scale)
        .expect("painted");
    assert_eq!(painted.rects(), [target.bounds()], "the frame is whole");
    save(name, &target);
}

#[test]
fn workbench_explorer_1280x800() {
    render_workbench("workbench_explorer_1280x800", |bench, project, now| {
        bench.open_folder(project, now);
        bench.open(&project.join("src").join("main.rs"));
        assert_eq!(bench.workbench.group_count(), 1);
    });
}

#[test]
fn workbench_groups_1280x800() {
    render_workbench("workbench_groups_1280x800", |bench, project, now| {
        bench.open_folder(project, now);
        let main = bench.open(&project.join("src").join("main.rs"));
        let split = InputEvent::KeyDown {
            key: Key::Backslash,
            modifiers: Modifiers::CTRL,
            repeat: false,
        };
        assert!(bench.send(&split, now).is_empty());
        let lib = bench.open(&project.join("src").join("lib.rs"));
        assert_eq!(bench.workbench.group_count(), 2);
        assert_eq!(bench.workbench.shown(0).map(|e| e.buffer()), Some(main));
        assert_eq!(bench.workbench.shown(1).map(|e| e.buffer()), Some(lib));
    });
}

#[test]
fn workbench_trust_1280x800() {
    render_workbench("workbench_trust_1280x800", |bench, project, now| {
        bench.open_folder(project, now);
        // A path written here, so that the scene is the same wherever it
        // runs.
        let folder = Path::new("/home/me/src/cargobay");
        let warnings = vec![
            Warning {
                folder: folder.to_path_buf(),
                concern: Concern::OthersWrite,
            },
            Warning {
                folder: PathBuf::from("/home/me/src"),
                concern: Concern::GroupWrites { group: 100 },
            },
            Warning {
                folder: PathBuf::from("/home"),
                concern: Concern::OtherOwner { user: 1001 },
            },
        ];
        let closed = bench
            .workbench
            .ask_trust(&mut bench.tree, folder, &Verdict::Allowed(warnings), now)
            .expect("asks");
        assert!(closed.is_none());
        assert!(bench.workbench.dialog().is_some());
        // Its delay over, with no key held, **Trust** is enabled, as the
        // user sees it once they have read the prompt (ADR-0079).
        assert!(
            bench
                .workbench
                .update(&mut bench.tree, now + DIALOG_DELAY)
                .expect("updated")
        );
    });
}

#[test]
fn workbench_close_1280x800() {
    render_workbench("workbench_close_1280x800", |bench, project, now| {
        bench.open_folder(project, now);
        for file in ["Cargo.toml", "README.md"] {
            bench.open(&project.join(file));
            let typed = InputEvent::Text("Changed.".to_string());
            assert!(bench.send(&typed, now).is_empty());
            let (key, modifiers) = (Key::Enter, Modifiers::NONE);
            let enter = InputEvent::KeyDown {
                key,
                modifiers,
                repeat: false,
            };
            assert!(bench.send(&enter, now).is_empty());
            // Let go, as a keyboard does: a key held keeps the dialog's
            // **Close anyway** disabled (ADR-0079).
            assert!(
                bench
                    .send(&InputEvent::KeyUp { key, modifiers }, now)
                    .is_empty()
            );
        }
        assert_eq!(bench.buffers.iter().filter(|b| b.is_modified()).count(), 2);
        let closed = bench
            .workbench
            .ask_close(&mut bench.tree, &bench.buffers, now)
            .expect("asks");
        assert!(closed.is_none());
        assert!(bench.workbench.asks_close());
        // Its delay over, with no key held, **Close anyway** is enabled,
        // as the user sees it once they have read the question.
        assert!(
            bench
                .workbench
                .update(&mut bench.tree, now + DIALOG_DELAY)
                .expect("updated")
        );
    });
}

#[test]
fn workbench_find_1280x800() {
    render_workbench("workbench_find_1280x800", |bench, project, now| {
        bench.open_folder(project, now);
        bench.open(&project.join("src").join("main.rs"));
        bench.key(Key::F, Modifiers::CTRL, now);
        bench.typed("greeting", now);
        bench.search();
        let editor = bench.workbench.shown(0).expect("an editor");
        let matches = editor.view().highlights(&bench.tree).expect("its matches");
        assert_eq!(matches, [20..28, 65..73]);
        let selection = editor.selection(&bench.tree).expect("its selection");
        assert_eq!(selection.primary(), Cursor::new(20, 28), "the first match");
        let widget = bench.workbench.find_widget(0).expect("a find widget");
        assert_eq!(bench.tree.focused(), Some(widget.field));
    });
}

#[test]
fn workbench_replace_1280x800() {
    render_workbench("workbench_replace_1280x800", |bench, project, now| {
        bench.open_folder(project, now);
        bench.open(&project.join("src").join("main.rs"));
        bench.key(Key::H, Modifiers::CTRL, now);
        // Ctrl+H seeded the query with `fn`, the word at the caret, and
        // went to the replacement; Ctrl+F goes back to the query.
        bench.key(Key::F, Modifiers::CTRL, now);
        bench.typed(r"let (\w+)", now);
        bench.key(Key::R, Modifiers::ALT, now);
        bench.key(Key::H, Modifiers::CTRL, now);
        bench.typed("let mut $1", now);
        bench.search();
        let editor = bench.workbench.shown(0).expect("an editor");
        let matches = editor.view().highlights(&bench.tree).expect("its matches");
        assert_eq!(matches, std::slice::from_ref(&(16..28)), "one match");
        let selection = editor.selection(&bench.tree).expect("its selection");
        assert_eq!(selection.primary(), Cursor::new(16, 28), "the match");
        let widget = bench.workbench.find_widget(0).expect("a find widget");
        assert_eq!(bench.tree.focused(), Some(widget.replace_field));
    });
}
