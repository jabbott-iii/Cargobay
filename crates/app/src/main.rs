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

//! The Cargobay binary: main loop, wiring, startup and crash handling.
//!
//! Specification: `docs/01-architecture.md` → "The main loop".
//!
//! It reads the user's settings through `workspace::settings`
//! ([`settings`], M4.7, ADR-0067), opens the GUI's window, starts the
//! [`workers`], builds the workbench in a `ui` tree ([`app`],
//! `editor::workbench`, M4.13, ADR-0079) with the activity bar's icons
//! registered with the window and the user's bindings over the default
//! keymap (M4.6, ADR-0064), opens the folder the command line names, if it
//! names one (M4.3, ADR-0082), and runs the event-driven main loop (M3.8,
//! ADR-0012, ADR-0059) until the window closes.
//!
//! Each turn waits on the window until something happens, a worker wakes
//! it, or the earliest deadline passes (`gui`'s, the most the first present
//! waits for the backdrop; the workbench's, a tooltip's or a dialog's
//! delay, or the Search view's search; and, while closing, the end of the wait for the saves). It hands
//! every event to the app, which gives input to the tree before anything
//! else; takes at most [`workers::MAX_RESULTS_PER_TURN`] of the workers'
//! results; starts the Search view's search if it is due; sends the
//! workers the jobs the app queued and gives the window its clipboard
//! requests; ends once closing is done; fires the timers; and then
//! renders, which presents only what changed, rendering again if a match
//! the Search view opened scrolls into view once its editor is laid out. So an idle Cargobay
//! waits and draws nothing, and the main thread never waits on the file
//! system (`AGENTS.md` rule 6).
//!
//! `--print-startup-time` prints, on standard output, the time from the
//! start of `main` to the return of the first present (ADR-0045).

mod app;
mod jobs;
mod settings;
#[cfg(test)]
mod testing;
mod workers;

use std::ffi::OsString;
use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cargobay_core::cli::Args;
use cargobay_core::log::info;
use cargobay_editor::EditorError;
use cargobay_editor::shell::View;
use cargobay_gui::{Gui, GuiError, Icon, icons};
use cargobay_platform::clipboard::Selection;
use cargobay_platform::window::WindowConfig;
use cargobay_ui::UiError;
use cargobay_ui::metrics::TextMetrics;

use crate::app::{App, Dirs, WindowRequest};
use crate::settings::Logged;
use crate::workers::{MAX_RESULTS_PER_TURN, Wake, Workers};

/// The exit code for a command line that was not understood.
const EXIT_USAGE: u8 = 2;

/// What the command line accepts.
const USAGE: &str = "usage: cargobay [--print-startup-time] [FOLDER]";

fn main() -> ExitCode {
    let start = Instant::now();
    let result = utf8_arguments(std::env::args_os().skip(1).map(OsString::into_string))
        .and_then(|args| Args::new(args).map_err(|error| error.to_string()))
        .and_then(Options::parse)
        .map_err(Error::Usage)
        .and_then(|options| run(&options, start, &mut io::stdout()));
    // If standard error is closed, there is nobody left to tell; the exit
    // status still says what happened.
    let mut err = io::stderr();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error @ Error::Usage(_)) => {
            let _ = writeln!(err, "cargobay: {}\n{USAGE}", printable(&error.to_string()));
            ExitCode::from(EXIT_USAGE)
        }
        Err(error) => {
            let _ = writeln!(err, "cargobay: {}", printable(&error.to_string()));
            ExitCode::FAILURE
        }
    }
}

/// The command line, understood.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    /// `--print-startup-time`.
    print_startup_time: bool,
    /// The folder to open, if one is named.
    folder: Option<PathBuf>,
}

/// The arguments, each as UTF-8, or an error naming the first that is
/// not. `Args::from_env` would read it lossily, so that `proj\xff` would
/// name another folder, `proj\u{FFFD}`, which anyone may make (ADR-0083).
fn utf8_arguments(
    args: impl IntoIterator<Item = Result<String, OsString>>,
) -> Result<Vec<String>, String> {
    args.into_iter()
        .enumerate()
        .map(|(n, arg)| {
            arg.map_err(|raw| {
                format!(
                    "argument {} is not UTF-8: `{}`",
                    n + 1,
                    raw.to_string_lossy()
                )
            })
        })
        .collect()
}

impl Options {
    /// Reads `args`: the flag, and at most one folder; an error says which
    /// argument was not understood.
    fn parse(mut args: Args) -> Result<Self, String> {
        let print_startup_time = args.flag("--print-startup-time");
        let mut positional = args
            .finish()
            .map_err(|error| error.to_string())?
            .into_iter();
        let folder = positional.next().map(PathBuf::from);
        if let Some(argument) = positional.next() {
            return Err(format!(
                "unexpected argument `{argument}`: Cargobay opens one folder"
            ));
        }
        Ok(Self {
            print_startup_time,
            folder,
        })
    }
}

/// Why Cargobay stopped.
#[derive(Debug)]
enum Error {
    /// The command line was not understood: what was wrong with it.
    Usage(String),
    /// The window could not be opened or drawn.
    Gui(GuiError),
    /// The tree refused a change, which would be a bug.
    Ui(UiError),
    /// The workbench failed, which would be a bug.
    Editor(EditorError),
    /// Not one worker thread could be started.
    Workers(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(error) => write!(f, "{error}"),
            Self::Gui(error) => write!(f, "{error}"),
            Self::Ui(error) => write!(f, "the shell failed: {error}"),
            Self::Editor(error) => write!(f, "the workbench failed: {error}"),
            Self::Workers(error) => write!(f, "no worker thread started: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Usage(_) => None,
            Self::Gui(error) => Some(error),
            Self::Ui(error) => Some(error),
            Self::Editor(error) => Some(error),
            Self::Workers(error) => Some(error),
        }
    }
}

/// Reads the settings, opens the window, starts the workers, builds the
/// workbench, opens the folder `options` names, and runs the main loop
/// until the window closes, writing the startup time to `out` after the
/// first present if `options` asks.
fn run(options: &Options, start: Instant, out: &mut dyn Write) -> Result<(), Error> {
    let user = settings::user_file();
    let settings = settings::resolve(user.as_ref(), None, Logged::All);
    let mut gui = Gui::open(&WindowConfig::default()).map_err(Error::Gui)?;
    for view in View::ALL {
        gui.set_icon(view.icon(), icon(view));
    }
    let waker = gui.waker();
    let wake: Wake = Arc::new(move || waker.wake());
    let workers = Workers::start(workers::count(), &wake).map_err(Error::Workers)?;
    info!("{} worker threads started", workers.started());
    let mut app = App::new(&settings, user, Dirs::find()).map_err(Error::Editor)?;
    if let Some(folder) = &options.folder {
        app.open_folder(folder.clone());
    }
    let mut events = Vec::with_capacity(64);
    let mut first = true;
    let mut more = false;
    loop {
        events.clear();
        // Results left from the last turn: no waiting.
        let deadline = if more {
            Some(Instant::now())
        } else {
            earliest(gui.next_deadline(), app.next_deadline())
        };
        gui.wait_events(deadline, &mut events).map_err(Error::Gui)?;
        let now = Instant::now();
        {
            let metrics = gui.metrics();
            for event in &events {
                app.handle(event, now, &metrics).map_err(Error::Editor)?;
            }
            more = take_results(&mut app, &workers, now, &metrics).map_err(Error::Editor)?;
        }
        // The Search view's search may be due with no event (M4.4).
        app.tick(now).map_err(Error::Editor)?;
        for job in app.take_jobs() {
            workers.send(job);
        }
        for request in app.take_window() {
            match request {
                WindowRequest::Copy(text) => gui.set_selection(Selection::Clipboard, &text),
                WindowRequest::Paste => gui.request_selection(Selection::Clipboard),
            }
        }
        if app.finished(Instant::now()) {
            return Ok(());
        }
        app.update(Instant::now()).map_err(Error::Ui)?;
        let mut presented = gui.render(app.tree_mut()).map_err(Error::Gui)?;
        // An editor a match of the Search view opened in is laid out now,
        // so it can scroll the match into view (M4.4).
        let revealed = app.after_frame(&gui.metrics()).map_err(Error::Editor)?;
        // A layout can move a node under the pointer at rest, which opens
        // or closes a tooltip: drawn at once, not at the next event.
        if app.update(Instant::now()).map_err(Error::Ui)? || revealed {
            presented |= gui.render(app.tree_mut()).map_err(Error::Gui)?;
        }
        if presented && first {
            first = false;
            if options.print_startup_time {
                // If standard output is closed, there is nobody to tell,
                // and the window stays open.
                let _ = out
                    .write_all(startup_line(start.elapsed()).as_bytes())
                    .and_then(|()| out.flush());
            }
        }
    }
}

/// Gives `app` the workers' results waiting, at `now`, measuring with
/// `metrics`, the frames' metrics, at most [`MAX_RESULTS_PER_TURN`] of
/// them; returns whether more may wait.
fn take_results(
    app: &mut App,
    workers: &Workers,
    now: Instant,
    metrics: &dyn TextMetrics,
) -> Result<bool, EditorError> {
    for _ in 0..MAX_RESULTS_PER_TURN {
        let Some(done) = workers.try_recv() else {
            return Ok(false);
        };
        app.finish(done, now, metrics)?;
    }
    Ok(true)
}

/// The outline `view`'s button shows, from `gui`'s icons (ADR-0060).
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

/// The earlier of two deadlines, `None` meaning none.
fn earliest(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// The line `--print-startup-time` prints: the time to the first frame, in
/// milliseconds to a tenth.
fn startup_line(elapsed: Duration) -> String {
    format!("first frame: {:.1} ms\n", elapsed.as_secs_f64() * 1000.0)
}

/// `text` with every control character, bidirectional control and line
/// or paragraph separator escaped (`\u{1b}`), as `xtask` escapes them, so
/// that an argument shown in a message cannot move the terminal's cursor,
/// change its colors, reorder the line or start another.
fn printable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_escaped(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether [`printable`] escapes `c`.
fn is_escaped(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}'
                | '\u{2029}'
                | '\u{061c}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(Args::new(args.iter().copied()).expect("within the limits"))
    }

    fn options(print_startup_time: bool, folder: Option<&str>) -> Options {
        Options {
            print_startup_time,
            folder: folder.map(PathBuf::from),
        }
    }

    #[test]
    fn the_earliest_deadline_wins() {
        let now = Instant::now();
        let later = now + Duration::from_millis(5);
        assert_eq!(earliest(None, None), None);
        assert_eq!(earliest(Some(now), None), Some(now));
        assert_eq!(earliest(None, Some(later)), Some(later));
        assert_eq!(earliest(Some(later), Some(now)), Some(now));
    }

    #[test]
    fn every_view_has_its_own_icon() {
        let mut seen: Vec<Icon> = Vec::new();
        for view in View::ALL {
            let icon = icon(view);
            assert!(!seen.contains(&icon), "{view:?}");
            seen.push(icon);
        }
    }

    #[test]
    fn an_argument_that_is_not_utf8_is_refused_by_its_place() {
        let given = |args: &[&str]| -> Vec<Result<String, OsString>> {
            args.iter().map(|arg| Ok((*arg).to_string())).collect()
        };
        assert_eq!(
            utf8_arguments(given(&["--print-startup-time", "proj"])),
            Ok(vec!["--print-startup-time".to_string(), "proj".to_string()])
        );
        assert_eq!(utf8_arguments(given(&[])), Ok(Vec::new()));
        // `OsString::into_string` gives back the argument it could not
        // read; this one stands for `proj\xff`, whose lossy form it is.
        let mut refused = given(&["--print-startup-time"]);
        refused.push(Err(OsString::from("proj\u{FFFD}")));
        refused.push(Err(OsString::from("other")));
        assert_eq!(
            utf8_arguments(refused),
            Err("argument 2 is not UTF-8: `proj\u{FFFD}`".to_string()),
            "the first is named"
        );
    }

    #[test]
    fn the_command_line_takes_the_startup_flag_and_one_folder() {
        assert_eq!(parse(&[]), Ok(options(false, None)));
        assert_eq!(parse(&["--print-startup-time"]), Ok(options(true, None)));
        assert_eq!(parse(&["project"]), Ok(options(false, Some("project"))));
        assert_eq!(
            parse(&["/home/me/project", "--print-startup-time"]),
            Ok(options(true, Some("/home/me/project")))
        );
        assert_eq!(
            parse(&["--tui"]),
            Err("unexpected argument `--tui` (argument 1)".to_string())
        );
        assert_eq!(
            parse(&["--print-startup-time", "one", "two"]),
            Err("unexpected argument `two`: Cargobay opens one folder".to_string())
        );
    }

    #[test]
    fn after_two_dashes_an_argument_is_a_folder() {
        assert_eq!(
            parse(&["--", "--print-startup-time"]),
            Ok(options(false, Some("--print-startup-time")))
        );
    }

    #[test]
    fn the_startup_line_is_in_milliseconds_to_a_tenth() {
        assert_eq!(
            startup_line(Duration::from_micros(123_456)),
            "first frame: 123.5 ms\n"
        );
        assert_eq!(startup_line(Duration::ZERO), "first frame: 0.0 ms\n");
    }

    #[test]
    fn control_characters_are_shown_escaped() {
        assert_eq!(printable("a\u{1b}[31mb\n"), "a\\u{1b}[31mb\\u{a}");
        assert_eq!(printable("plain `--tui`"), "plain `--tui`");
    }

    #[test]
    fn bidirectional_controls_and_separators_are_shown_escaped() {
        assert_eq!(printable("abc\u{202e}fed"), "abc\\u{202e}fed");
        assert_eq!(printable("\u{2066}x\u{2069}"), "\\u{2066}x\\u{2069}");
        assert_eq!(printable("a\u{2028}b"), "a\\u{2028}b");
        assert_eq!(printable("مرحبا é"), "مرحبا é", "other text is left alone");
    }
}
