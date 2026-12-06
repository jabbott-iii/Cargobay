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

//! Mermaid state diagrams, `stateDiagram-v2`, which draw how a file, a
//! history, a toast or a tool moves from state to state: states as rounded
//! boxes, the transitions between them with their labels, where each scope
//! starts and ends (Mermaid's `[*]`), choices, composite states framed
//! around the states inside them, notes beside a state, and the colors a
//! `classDef` gives a state.
//!
//! They are laid out as flowcharts are, by [`flowchart::place_graph`]: a
//! composite state is a frame, laid out alone first when it has a
//! direction of its own, and a note sits beside its state, in its rank.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::flowchart::{self, Style};
use super::layout::{self, Direction, End, Point, Rect, Side};
use super::svg::{self, Anchor, Line, Marker};
use super::text::{breaks, generics, identifier, num, quoted, unknown, widest, wrap};

/// The size of a note's text.
const NOTE_SIZE: f64 = 12.0;
/// The height of a line of a note.
const NOTE_LINE: f64 = 15.0;
/// How many characters a line of a note holds before it wraps.
const NOTE_WRAP: usize = 60;
/// How far a note's corner folds over.
const FOLD: f64 = 9.0;
/// The diameter of a start's dot.
const START: f64 = 14.0;
/// The diameter of an end's ring.
const END: f64 = 18.0;
/// The diameter of the dot inside an end's ring.
const END_DOT: f64 = 10.0;
/// The width and height of a choice's diamond.
const CHOICE: f64 = 28.0;

/// What a state is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `state "label" as id`, or a name a transition brings in: a rounded
    /// box.
    State,
    /// `[*]` that a transition leaves: where its scope starts, a dot.
    Start,
    /// `[*]` that a transition enters: where its scope ends, a ringed dot.
    End,
    /// `state id <<choice>>`: a diamond, where the transitions out of it
    /// choose the way on.
    Choice,
}

/// A state, in the composite state it sits in, if any.
#[derive(Clone, Debug, PartialEq)]
struct State {
    id: String,
    label: String,
    kind: Kind,
    parent: Option<usize>,
    /// The `classDef` it is drawn with, and the line that gave it.
    style: Option<(String, usize)>,
}

/// A composite state, `state "label" as id { … }`: a titled frame around
/// the states inside it, inside the frame of the one it sits in, if any.
#[derive(Clone, Debug, PartialEq)]
struct Composite {
    id: String,
    label: String,
    direction: Option<Direction>,
    parent: Option<usize>,
}

/// An end of a transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    State(usize),
    Composite(usize),
}

/// A transition, `a --> b` or `a --> b: label`.
#[derive(Clone, Debug, PartialEq)]
struct Transition {
    from: Target,
    to: Target,
    label: Option<String>,
}

/// A note, `note right of id` or `note left of id`, its lines, then
/// `end note`.
#[derive(Clone, Debug, PartialEq)]
struct Note {
    state: usize,
    /// Right is after the state in its rank, left before it.
    side: Side,
    lines: Vec<String>,
}

/// A parsed state diagram.
#[derive(Clone, Debug, PartialEq)]
struct Diagram {
    direction: Direction,
    states: Vec<State>,
    composites: Vec<Composite>,
    transitions: Vec<Transition>,
    notes: Vec<Note>,
    styles: BTreeMap<String, Style>,
}

/// Draws the state diagram whose lines after the first are `body`.
pub(super) fn render(body: &[(usize, &str)], id: &str, title: &str) -> Result<String, String> {
    let diagram = parse(body)?;
    Ok(draw(&diagram, id, title))
}

/// Reads the diagram's lines.
fn parse(body: &[(usize, &str)]) -> Result<Diagram, String> {
    let mut diagram = Diagram {
        direction: Direction::Down,
        states: Vec::new(),
        composites: Vec::new(),
        transitions: Vec::new(),
        notes: Vec::new(),
        styles: BTreeMap::new(),
    };
    // The composite states open at this line, the innermost last.
    let mut open: Vec<usize> = Vec::new();
    // The note being read, and the line it started on.
    let mut note: Option<(usize, Note)> = None;
    for &(line, text) in body {
        if let Some((_, reading)) = &mut note {
            if text == "end note" {
                if let Some((_, done)) = note.take() {
                    diagram.notes.push(done);
                }
            } else {
                reading.lines.push(text.to_string());
            }
            continue;
        }
        let scope = open.last().copied();
        if text == "}" {
            if open.pop().is_none() {
                return Err(format!("line {line}: `}}` closes no composite state"));
            }
        } else if let Some(rest) = text.strip_prefix("direction ") {
            let direction =
                flowchart::parse_direction(rest.trim()).ok_or_else(|| unknown(line, text))?;
            match scope {
                None => diagram.direction = direction,
                Some(c) => {
                    // A composite state with its own direction is laid out
                    // alone, which one inside another, or around one, cannot
                    // be.
                    let nested = diagram.composites[c].parent.is_some()
                        || diagram.composites.iter().any(|o| o.parent == Some(c));
                    if nested {
                        return Err(format!(
                            "line {line}: a direction in a composite state inside or around \
                             another is not supported: `{text}`"
                        ));
                    }
                    diagram.composites[c].direction = Some(direction);
                }
            }
        } else if let Some(rest) = text.strip_prefix("state ") {
            if let Some(composite) = parse_state(&mut diagram, rest.trim(), scope, line, text)? {
                open.push(composite);
            }
        } else if let Some(rest) = text.strip_prefix("note ") {
            note = Some((line, parse_note(&mut diagram, rest, scope, line, text)?));
        } else if let Some(rest) = text.strip_prefix("classDef ") {
            let (name, props) = rest
                .trim()
                .split_once(' ')
                .ok_or_else(|| unknown(line, text))?;
            let style = flowchart::parse_style(props).ok_or_else(|| unknown(line, text))?;
            diagram.styles.insert(name.to_string(), style);
        } else if let Some(rest) = text.strip_prefix("class ") {
            parse_class(&mut diagram, rest.trim(), line, text)?;
        } else {
            parse_transition(&mut diagram, text, scope).ok_or_else(|| unknown(line, text))?;
        }
    }
    if let Some((line, _)) = note {
        return Err(format!("line {line}: a note is not closed with `end note`"));
    }
    if !open.is_empty() {
        return Err("a composite state is not closed with `}`".to_string());
    }
    for state in &diagram.states {
        if let Some((name, line)) = &state.style
            && !diagram.styles.contains_key(name)
        {
            return Err(format!(
                "line {line}: no `classDef {name}` for `{}`",
                state.id
            ));
        }
    }
    Ok(diagram)
}

/// A `state` line after the word, `rest`: `"label" as id`, the same
/// followed by `{`, which opens a composite state, or `id <<choice>>`.
/// Gives the composite state it opens, if any.
fn parse_state(
    diagram: &mut Diagram,
    rest: &str,
    scope: Option<usize>,
    line: usize,
    text: &str,
) -> Result<Option<usize>, String> {
    let fail = || unknown(line, text);
    let twice = |id: &str| format!("line {line}: `{id}` is named twice: `{text}`");
    let Some((label, after)) = quoted(rest) else {
        let (id, tail) = identifier(rest).ok_or_else(fail)?;
        if tail.trim() != "<<choice>>" {
            return Err(fail());
        }
        if find_composite(diagram, id).is_some() {
            return Err(twice(id));
        }
        declare(diagram, id, id, Kind::Choice, scope);
        return Ok(None);
    };
    let after = after.trim_start().strip_prefix("as ").ok_or_else(fail)?;
    let (id, tail) = identifier(after.trim_start()).ok_or_else(fail)?;
    match tail.trim() {
        "" => {
            if find_composite(diagram, id).is_some() {
                return Err(twice(id));
            }
            declare(diagram, id, label, Kind::State, scope);
            Ok(None)
        }
        "{" => {
            if scope.is_some_and(|c| diagram.composites[c].direction.is_some()) {
                return Err(format!(
                    "line {line}: a composite state inside one with its own direction is not \
                     supported: `{text}`"
                ));
            }
            if find_composite(diagram, id).is_some() || find_state(diagram, id).is_some() {
                return Err(twice(id));
            }
            diagram.composites.push(Composite {
                id: id.to_string(),
                label: label.to_string(),
                direction: None,
                parent: scope,
            });
            Ok(Some(diagram.composites.len() - 1))
        }
        _ => Err(fail()),
    }
}

/// Declares the state `id`, drawn as `label`, of the kind `kind`, in the
/// scope `scope`; a state a transition named before takes the declaration,
/// as Mermaid's do.
fn declare(diagram: &mut Diagram, id: &str, label: &str, kind: Kind, scope: Option<usize>) {
    let index = state_index(diagram, id, scope);
    let state = &mut diagram.states[index];
    state.label = label.to_string();
    state.kind = kind;
    if scope.is_some() {
        state.parent = scope;
    }
}

/// A `note` line after the word, `rest`: `right of id` or `left of id`,
/// whose lines follow until `end note`.
fn parse_note(
    diagram: &mut Diagram,
    rest: &str,
    scope: Option<usize>,
    line: usize,
    text: &str,
) -> Result<Note, String> {
    let (side, name) = if let Some(name) = rest.strip_prefix("right of ") {
        (Side::After, name)
    } else if let Some(name) = rest.strip_prefix("left of ") {
        (Side::Before, name)
    } else {
        return Err(unknown(line, text));
    };
    let (id, tail) = identifier(name.trim()).ok_or_else(|| unknown(line, text))?;
    if !tail.trim().is_empty() {
        return Err(unknown(line, text));
    }
    if find_composite(diagram, id).is_some() {
        return Err(format!(
            "line {line}: a note on a composite state is not supported: `{text}`"
        ));
    }
    Ok(Note {
        state: state_index(diagram, id, scope),
        side,
        lines: Vec::new(),
    })
}

/// A `class` line after the word, `rest`: the states, separated by commas,
/// then the `classDef` to draw them with.
fn parse_class(diagram: &mut Diagram, rest: &str, line: usize, text: &str) -> Result<(), String> {
    let (ids, name) = rest.rsplit_once(' ').ok_or_else(|| unknown(line, text))?;
    if identifier(name).is_none_or(|(_, tail)| !tail.is_empty()) {
        return Err(unknown(line, text));
    }
    for id in ids.split(',').map(str::trim) {
        let index = find_state(diagram, id)
            .ok_or_else(|| format!("line {line}: `{id}` is not a state: `{text}`"))?;
        diagram.states[index].style = Some((name.to_string(), line));
    }
    Ok(())
}

/// A transition's line: `a --> b`, `a --> b: label`, either end perhaps
/// `[*]`. `None` when it is not one.
fn parse_transition(diagram: &mut Diagram, text: &str, scope: Option<usize>) -> Option<()> {
    let (from, rest) = endpoint(text)?;
    let rest = rest.trim_start().strip_prefix("-->")?;
    let (to, rest) = endpoint(rest.trim_start())?;
    let label = match rest.trim() {
        "" => None,
        tail => {
            let label = tail.strip_prefix(':')?.trim();
            if label.is_empty() {
                return None;
            }
            Some(label.to_string())
        }
    };
    let from = target(diagram, from, scope, Kind::Start);
    let to = target(diagram, to, scope, Kind::End);
    diagram.transitions.push(Transition { from, to, label });
    Some(())
}

/// The name at the start of `text`, `[*]` or an identifier, and what
/// follows it.
fn endpoint(text: &str) -> Option<(&str, &str)> {
    match text.strip_prefix("[*]") {
        Some(rest) => Some(("[*]", rest)),
        None => identifier(text),
    }
}

/// The state or composite state that `name` names in the scope `scope`:
/// for `[*]`, the scope's start or its end, as `pseudo` says; for a name
/// not seen yet, a new state.
fn target(diagram: &mut Diagram, name: &str, scope: Option<usize>, pseudo: Kind) -> Target {
    if name == "[*]" {
        let found = diagram
            .states
            .iter()
            .position(|state| state.kind == pseudo && state.parent == scope);
        return Target::State(found.unwrap_or_else(|| {
            diagram.states.push(State {
                id: name.to_string(),
                label: name.to_string(),
                kind: pseudo,
                parent: scope,
                style: None,
            });
            diagram.states.len() - 1
        }));
    }
    match find_composite(diagram, name) {
        Some(composite) => Target::Composite(composite),
        None => Target::State(state_index(diagram, name, scope)),
    }
}

/// The state named `id`, a box or a choice.
fn find_state(diagram: &Diagram, id: &str) -> Option<usize> {
    diagram
        .states
        .iter()
        .position(|state| state.id == id && matches!(state.kind, Kind::State | Kind::Choice))
}

/// The composite state named `id`.
fn find_composite(diagram: &Diagram, id: &str) -> Option<usize> {
    diagram.composites.iter().position(|c| c.id == id)
}

/// The state named `id`, adding one in the scope `scope` when there is
/// none.
fn state_index(diagram: &mut Diagram, id: &str, scope: Option<usize>) -> usize {
    find_state(diagram, id).unwrap_or_else(|| {
        diagram.states.push(State {
            id: id.to_string(),
            label: id.to_string(),
            kind: Kind::State,
            parent: scope,
            style: None,
        });
        diagram.states.len() - 1
    })
}

/// A composite state's title: its label on one line.
fn title_of(composite: &Composite) -> String {
    breaks(&generics(&composite.label)).join(" ")
}

/// The size a state takes.
fn state_size(state: &State) -> (f64, f64) {
    match state.kind {
        Kind::State => flowchart::box_size(&state.label),
        Kind::Start => (START, START),
        Kind::End => (END, END),
        Kind::Choice => (CHOICE, CHOICE),
    }
}

/// A note's lines, each line written cut at Mermaid's breaks and wrapped,
/// and the size of its box.
fn note_lines(note: &Note) -> (Vec<String>, (f64, f64)) {
    // Each line of the source keeps a line of its own, as Mermaid draws
    // it. A line longer than NOTE_WRAP wraps into as few lines as it takes
    // at that width, each as narrow as that allows, so that the last is
    // not left with a word or two.
    let lines: Vec<String> = note
        .lines
        .iter()
        .flat_map(|line| breaks(&generics(line)))
        .flat_map(|piece| {
            let rows = wrap(&piece, NOTE_WRAP).len();
            (1..=NOTE_WRAP)
                .map(|max| wrap(&piece, max))
                .find(|lines| lines.len() == rows)
                .unwrap_or_else(|| wrap(&piece, NOTE_WRAP))
        })
        .collect();
    let size = (
        widest(&lines, NOTE_SIZE) + 20.0,
        lines.len() as f64 * NOTE_LINE + 12.0,
    );
    (lines, size)
}

/// Lays out the diagram: the states, then the notes, each beside its
/// state, in the composite states' frames.
fn place(diagram: &Diagram) -> flowchart::Placed {
    let mut nodes: Vec<layout::Node> = diagram
        .states
        .iter()
        .map(|state| {
            let (width, height) = state_size(state);
            layout::Node {
                width,
                height,
                cluster: state.parent,
                beside: None,
            }
        })
        .collect();
    for note in &diagram.notes {
        let (_, (width, height)) = note_lines(note);
        nodes.push(layout::Node {
            width,
            height,
            cluster: diagram.states[note.state].parent,
            beside: Some((note.state, note.side)),
        });
    }
    let end = |target: Target| match target {
        Target::State(i) => End::Node(i),
        Target::Composite(c) => End::Cluster(c),
    };
    let graph = layout::Graph {
        direction: diagram.direction,
        nodes,
        edges: diagram
            .transitions
            .iter()
            .map(|transition| layout::Edge {
                from: end(transition.from),
                to: end(transition.to),
                label: transition
                    .label
                    .as_deref()
                    .map(|label| flowchart::label_lines(label).1),
            })
            .collect(),
        clusters: diagram
            .composites
            .iter()
            .map(|composite| layout::Cluster {
                title: flowchart::frame_title(&title_of(composite)),
                parent: composite.parent,
            })
            .collect(),
    };
    let directions: Vec<Option<Direction>> = diagram
        .composites
        .iter()
        .map(|composite| composite.direction)
        .collect();
    flowchart::place_graph(&graph, &directions)
}

/// The ends of the line from a state to its note: the middles of the sides
/// that face each other.
fn note_link(state: Rect, note: Rect) -> [Point; 2] {
    let (s, n) = (state.center(), note.center());
    if note.x >= state.right() {
        [
            Point {
                x: state.right(),
                y: s.y,
            },
            Point { x: note.x, y: n.y },
        ]
    } else if note.right() <= state.x {
        [
            Point { x: state.x, y: s.y },
            Point {
                x: note.right(),
                y: n.y,
            },
        ]
    } else if note.y >= state.bottom() {
        [
            Point {
                x: s.x,
                y: state.bottom(),
            },
            Point { x: n.x, y: note.y },
        ]
    } else {
        [
            Point { x: s.x, y: state.y },
            Point {
                x: n.x,
                y: note.bottom(),
            },
        ]
    }
}

/// The SVG of the diagram.
fn draw(diagram: &Diagram, id: &str, title: &str) -> String {
    let placed = place(diagram);
    let defs = svg::marker(id, Marker::Arrow, "");
    let mut body = String::from("<g class=\"dg-frames\">\n");
    for (composite, frame) in diagram.composites.iter().zip(&placed.frames) {
        body.push_str(&flowchart::draw_frame(
            "dg-frame dg-frame--state",
            *frame,
            &title_of(composite),
        ));
    }
    body.push_str("</g>\n<g class=\"dg-edges\">\n");
    for (points, _) in &placed.routes {
        let _ = writeln!(
            body,
            "<path class=\"dg-edge\" d=\"{}\" marker-end=\"{}\"/>",
            svg::curve(points, diagram.direction),
            svg::marker_url(id, Marker::Arrow, ""),
        );
    }
    let states = diagram.states.len();
    for (index, note) in diagram.notes.iter().enumerate() {
        let ends = note_link(placed.nodes[note.state], placed.nodes[states + index]);
        let _ = writeln!(
            body,
            "<path class=\"dg-note-link\" d=\"{}\"/>",
            svg::polyline(&ends),
        );
    }
    body.push_str("</g>\n<g class=\"dg-nodes\" font-size=\"12\">\n");
    for (state, rect) in diagram.states.iter().zip(&placed.nodes) {
        body.push_str(&draw_state(diagram, state, *rect));
    }
    for (index, note) in diagram.notes.iter().enumerate() {
        body.push_str(&draw_note(note, placed.nodes[states + index]));
    }
    body.push_str("</g>\n<g class=\"dg-labels\">\n");
    for (transition, (_, label)) in diagram.transitions.iter().zip(&placed.routes) {
        if let (Some(text), Some(at)) = (&transition.label, label) {
            body.push_str(&flowchart::draw_label(text, *at, false));
        }
    }
    body.push_str("</g>\n");
    svg::root(
        "state",
        id,
        title,
        &describe(diagram),
        (placed.width, placed.height),
        &defs,
        &body,
    )
}

/// One state's SVG: a rounded box with its label, a start's dot, an end's
/// ringed dot, or a choice's diamond.
fn draw_state(diagram: &Diagram, state: &State, rect: Rect) -> String {
    let style = state
        .style
        .as_ref()
        .and_then(|(name, _)| diagram.styles.get(name));
    let (shape_attrs, text_attrs) = flowchart::style_attributes(style);
    let styled = if style.is_some() {
        " dg-node--styled"
    } else {
        ""
    };
    let center = rect.center();
    let (cx, cy) = (num(center.x), num(center.y));
    match state.kind {
        Kind::State => format!(
            "<g class=\"dg-node dg-node--state{styled}\"><rect class=\"dg-node__shape\" x=\"{}\" \
             y=\"{}\" width=\"{}\" height=\"{}\" rx=\"10\"{shape_attrs}/>{}</g>\n",
            num(rect.x),
            num(rect.y),
            num(rect.w),
            num(rect.h),
            flowchart::centered_text(&state.label, rect, &text_attrs),
        ),
        Kind::Start => format!(
            "<g class=\"dg-node dg-node--start\"><circle class=\"dg-node__dot\" cx=\"{cx}\" \
             cy=\"{cy}\" r=\"{}\"/></g>\n",
            num(START / 2.0),
        ),
        Kind::End => format!(
            "<g class=\"dg-node dg-node--end\"><circle class=\"dg-node__ring\" cx=\"{cx}\" \
             cy=\"{cy}\" r=\"{}\"/><circle class=\"dg-node__dot\" cx=\"{cx}\" cy=\"{cy}\" \
             r=\"{}\"/></g>\n",
            num(END / 2.0),
            num(END_DOT / 2.0),
        ),
        Kind::Choice => format!(
            "<g class=\"dg-node dg-node--choice{styled}\"><path class=\"dg-node__shape\" \
             d=\"M{cx} {}L{} {cy}L{cx} {}L{} {cy}Z\"{shape_attrs}/></g>\n",
            num(rect.y),
            num(rect.right()),
            num(rect.bottom()),
            num(rect.x),
        ),
    }
}

/// One note's SVG: a sheet with its corner folded, and its lines.
fn draw_note(note: &Note, rect: Rect) -> String {
    let (lines, _) = note_lines(note);
    let rows: Vec<Line> = lines
        .iter()
        .map(|line| Line {
            text: line,
            class: "",
            height: NOTE_LINE,
        })
        .collect();
    format!(
        "<g class=\"dg-note\"><path class=\"dg-note__box\" d=\"M{x} {y}H{xf}L{xr} {yf}V{yb}H{x}Z\"/>{}</g>\n",
        svg::text(
            "dg-note__text",
            rect.x + 10.0,
            rect.y + 6.0,
            Anchor::Start,
            &rows,
            &format!(" font-size=\"{NOTE_SIZE}\""),
        )
        .trim_end(),
        x = num(rect.x),
        y = num(rect.y),
        xf = num(rect.right() - FOLD),
        xr = num(rect.right()),
        yf = num(rect.y + FOLD),
        yb = num(rect.bottom()),
    )
}

/// What the diagram shows, in words.
fn describe(diagram: &Diagram) -> String {
    let title = |c: usize| title_of(&diagram.composites[c]);
    let name = |index: usize| {
        let state = &diagram.states[index];
        let scope = state
            .parent
            .map_or(String::new(), |c| format!(" of {}", title(c)));
        match state.kind {
            Kind::State => breaks(&generics(&state.label))
                .first()
                .cloned()
                .unwrap_or_default(),
            Kind::Start => format!("the start{scope}"),
            Kind::End => format!("the end{scope}"),
            Kind::Choice => state.id.clone(),
        }
    };
    let target = |target: Target| match target {
        Target::State(i) => name(i),
        Target::Composite(c) => title(c),
    };
    let mut text = format!(
        "A state diagram, {}. States: ",
        match diagram.direction {
            Direction::Down => "top to bottom",
            Direction::Right => "left to right",
        }
    );
    let states: Vec<String> = (0..diagram.states.len())
        .filter(|&i| matches!(diagram.states[i].kind, Kind::State | Kind::Choice))
        .map(|i| {
            let state = &diagram.states[i];
            let kind = if state.kind == Kind::Choice {
                " (a choice)"
            } else {
                ""
            };
            let style = state
                .style
                .as_ref()
                .map_or(String::new(), |(style, _)| format!(" [{style}]"));
            let pieces = breaks(&generics(&state.label));
            let rest = pieces.get(1..).unwrap_or_default().join("; ");
            if rest.is_empty() || state.kind == Kind::Choice {
                format!("{}{kind}{style}", name(i))
            } else {
                format!("{}{kind}{style}: {rest}", name(i))
            }
        })
        .collect();
    text.push_str(&states.join(". "));
    text.push('.');
    for (index, _) in diagram.composites.iter().enumerate() {
        let inner = diagram
            .composites
            .iter()
            .enumerate()
            .filter(|(_, c)| c.parent == Some(index))
            .map(|(c, _)| format!("the composite state {}", title(c)));
        let members: Vec<String> = inner
            .chain(
                (0..diagram.states.len())
                    .filter(|&i| {
                        diagram.states[i].parent == Some(index)
                            && matches!(diagram.states[i].kind, Kind::State | Kind::Choice)
                    })
                    .map(name),
            )
            .collect();
        let _ = write!(
            text,
            " The composite state {} holds {}.",
            title(index),
            members.join(", ")
        );
    }
    let transitions: Vec<String> = diagram
        .transitions
        .iter()
        .map(|transition| {
            let mut words = format!("{} to {}", target(transition.from), target(transition.to));
            if let Some(label) = &transition.label {
                let _ = write!(words, ": {}", breaks(&generics(label)).join(" "));
            }
            words
        })
        .collect();
    if !transitions.is_empty() {
        let _ = write!(text, " Transitions: {}.", transitions.join("; "));
    }
    for note in &diagram.notes {
        let side = match note.side {
            Side::Before => "left",
            Side::After => "right",
        };
        let (lines, _) = note_lines(note);
        let _ = write!(
            text,
            " A note {side} of {}: {}",
            name(note.state),
            lines.join(" ")
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<(usize, &str)> {
        text.lines()
            .enumerate()
            .map(|(at, line)| (at + 2, line.trim()))
            .filter(|(_, line)| !line.is_empty())
            .collect()
    }

    /// The states as (id, label, kind, parent).
    fn states(diagram: &Diagram) -> Vec<(&str, &str, Kind, Option<usize>)> {
        diagram
            .states
            .iter()
            .map(|s| (s.id.as_str(), s.label.as_str(), s.kind, s.parent))
            .collect()
    }

    const SAMPLE: &str = "\
        state \"Loading<br/>a job\" as loading\n\
        state check <<choice>>\n\
        state \"Live, in reach\" as live {\n\
        direction LR\n\
        state \"Not held\" as free\n\
        [*] --> free\n\
        free --> holding: the pointer<br/>comes onto it\n\
        }\n\
        [*] --> loading: open\n\
        loading --> check\n\
        check --> live: room\n\
        check --> loading\n\
        live --> [*]\n\
        holding --> [*]: closed\n\
        note right of loading\n\
        Read on a worker.\n\
        Never on the main thread.\n\
        end note\n\
        note left of check\n\
        One way on.\n\
        end note\n\
        classDef built fill:#1168bd,stroke:#0b4884,color:#ffffff\n\
        class loading, free built";

    #[test]
    fn states_composites_transitions_and_notes_read_in_their_scopes() {
        let diagram = parse(&lines(SAMPLE)).unwrap();
        assert_eq!(diagram.direction, Direction::Down);
        assert_eq!(
            states(&diagram),
            [
                ("loading", "Loading<br/>a job", Kind::State, None),
                ("check", "check", Kind::Choice, None),
                ("free", "Not held", Kind::State, Some(0)),
                ("[*]", "[*]", Kind::Start, Some(0)),
                ("holding", "holding", Kind::State, Some(0)),
                ("[*]", "[*]", Kind::Start, None),
                ("[*]", "[*]", Kind::End, None),
            ]
        );
        assert_eq!(
            diagram.composites,
            [Composite {
                id: "live".to_string(),
                label: "Live, in reach".to_string(),
                direction: Some(Direction::Right),
                parent: None,
            }]
        );
        let transition = |from, to, label: Option<&str>| Transition {
            from,
            to,
            label: label.map(String::from),
        };
        use Target::{Composite as C, State as S};
        assert_eq!(
            diagram.transitions,
            [
                transition(S(3), S(2), None),
                transition(S(2), S(4), Some("the pointer<br/>comes onto it")),
                transition(S(5), S(0), Some("open")),
                transition(S(0), S(1), None),
                transition(S(1), C(0), Some("room")),
                transition(S(1), S(0), None),
                transition(C(0), S(6), None),
                // The end of the scope the line is in: the diagram's.
                transition(S(4), S(6), Some("closed")),
            ]
        );
        assert_eq!(
            diagram.notes,
            [
                Note {
                    state: 0,
                    side: Side::After,
                    lines: vec![
                        "Read on a worker.".to_string(),
                        "Never on the main thread.".to_string()
                    ],
                },
                Note {
                    state: 1,
                    side: Side::Before,
                    lines: vec!["One way on.".to_string()],
                },
            ]
        );
        let styled: Vec<Option<&str>> = diagram
            .states
            .iter()
            .map(|s| s.style.as_ref().map(|(name, _)| name.as_str()))
            .collect();
        assert_eq!(
            styled,
            [Some("built"), None, Some("built"), None, None, None, None]
        );
        assert_eq!(diagram.styles.len(), 1);
    }

    #[test]
    fn a_state_named_before_its_declaration_takes_it() {
        let diagram = parse(&lines(
            "a --> b\nstate \"Bee\" as b\nstate \"C\" as c {\nstate \"A\" as a\n}\ndirection LR",
        ))
        .unwrap();
        assert_eq!(
            states(&diagram),
            [
                ("a", "A", Kind::State, Some(0)),
                ("b", "Bee", Kind::State, None),
            ]
        );
        assert_eq!(diagram.direction, Direction::Right);
    }

    #[test]
    fn unknown_and_misplaced_lines_fail_with_their_numbers() {
        let fail = |text: &str| parse(&lines(text)).unwrap_err();
        assert_eq!(fail("a -> b"), "line 2: cannot read `a -> b`");
        assert_eq!(fail("a --> b:"), "line 2: cannot read `a --> b:`");
        assert_eq!(fail("a --> b c"), "line 2: cannot read `a --> b c`");
        assert_eq!(fail("state \"A\" a"), "line 2: cannot read `state \"A\" a`");
        assert_eq!(
            fail("state \"A\" as a b"),
            "line 2: cannot read `state \"A\" as a b`"
        );
        assert_eq!(
            fail("state f <<fork>>"),
            "line 2: cannot read `state f <<fork>>`"
        );
        assert_eq!(fail("state plain"), "line 2: cannot read `state plain`");
        assert_eq!(fail("}"), "line 2: `}` closes no composite state");
        assert_eq!(
            fail("state \"C\" as c {"),
            "a composite state is not closed with `}`"
        );
        assert_eq!(
            fail("state \"C\" as c {\n}\nstate \"D\" as c {\n}"),
            "line 4: `c` is named twice: `state \"D\" as c {`"
        );
        assert_eq!(
            fail("state \"C\" as c {\n}\nstate c <<choice>>"),
            "line 4: `c` is named twice: `state c <<choice>>`"
        );
        assert_eq!(fail("direction BT"), "line 2: cannot read `direction BT`");
        assert_eq!(
            fail("state \"C\" as c {\ndirection LR\nstate \"D\" as d {\n}\n}"),
            "line 4: a composite state inside one with its own direction is not supported: \
             `state \"D\" as d {`"
        );
        assert_eq!(
            fail("state \"C\" as c {\nstate \"D\" as d {\ndirection LR\n}\n}"),
            "line 4: a direction in a composite state inside or around another is not \
             supported: `direction LR`"
        );
        assert_eq!(fail("note over a"), "line 2: cannot read `note over a`");
        assert_eq!(
            fail("note right of a : one line"),
            "line 2: cannot read `note right of a : one line`"
        );
        assert_eq!(
            fail("a --> b\nnote left of a\ntext"),
            "line 3: a note is not closed with `end note`"
        );
        assert_eq!(
            fail("state \"C\" as c {\n}\nnote right of c\nx\nend note"),
            "line 4: a note on a composite state is not supported: `note right of c`"
        );
        assert_eq!(
            fail("classDef x glow:#fff"),
            "line 2: cannot read `classDef x glow:#fff`"
        );
        assert_eq!(fail("class a"), "line 2: cannot read `class a`");
        assert_eq!(
            fail("a --> b\nclass a, z built"),
            "line 3: `z` is not a state: `class a, z built`"
        );
        assert_eq!(
            fail("a --> b\nclass a red"),
            "line 3: no `classDef red` for `a`"
        );
    }

    #[test]
    fn a_note_sits_beside_its_state_on_its_side() {
        let diagram = parse(&lines(
            "[*] --> a\na --> b\nnote right of a\nAfter a.\nend note\nnote left of b\nBefore b.\nend note",
        ))
        .unwrap();
        let placed = place(&diagram);
        let (a, b) = (placed.nodes[1], placed.nodes[2]);
        let (right, left) = (placed.nodes[3], placed.nodes[4]);
        assert!(right.x > a.right(), "{right:?} {a:?}");
        assert!((right.center().y - a.center().y).abs() < 0.01);
        assert!(left.right() < b.x, "{left:?} {b:?}");
        assert!((left.center().y - b.center().y).abs() < 0.01);
        let svg = draw(&diagram, "s", "T");
        let link = format!(
            "<path class=\"dg-note-link\" d=\"M{} {}L{} {}\"/>",
            num(a.right()),
            num(a.center().y),
            num(right.x),
            num(right.center().y)
        );
        assert!(svg.contains(&link), "{link} in {svg}");
        assert!(
            svg.contains("<g class=\"dg-note\"><path class=\"dg-note__box\" d=\"M"),
            "{svg}"
        );
        assert!(svg.contains(">After a.</tspan>"), "{svg}");
    }

    #[test]
    fn composite_states_frame_their_states() {
        let diagram = parse(&lines(
            "state \"Outer\" as outer {\nstate \"Inner\" as inner {\n[*] --> a\n}\nb --> c\n}\n\
             d --> outer\ninner --> d",
        ))
        .unwrap();
        assert_eq!(diagram.composites[1].parent, Some(0));
        let placed = place(&diagram);
        let (outer, inner) = (placed.frames[0], placed.frames[1]);
        let holds = |frame: Rect, rect: Rect| {
            rect.x >= frame.x
                && rect.right() <= frame.right()
                && rect.y >= frame.y
                && rect.bottom() <= frame.bottom()
        };
        assert!(holds(outer, inner), "{inner:?} in {outer:?}");
        for (state, rect) in diagram.states.iter().zip(&placed.nodes) {
            match state.parent {
                Some(1) => assert!(holds(inner, *rect), "{}", state.id),
                Some(_) => assert!(holds(outer, *rect) && !holds(inner, *rect), "{}", state.id),
                None => assert!(!holds(outer, *rect), "{}", state.id),
            }
        }
        let svg = draw(&diagram, "s", "T");
        assert!(
            svg.contains("<g class=\"dg-frame dg-frame--state\"><rect class=\"dg-frame__box\""),
            "{svg}"
        );
        assert!(
            svg.contains(
                " The composite state Outer holds the composite state Inner, b, c. The \
                 composite state Inner holds a."
            ),
            "{svg}"
        );
    }

    #[test]
    fn a_composite_with_its_own_direction_is_laid_out_alone() {
        let diagram = parse(&lines(
            "state \"Stopped, for one of the reasons\" as stopped {\ndirection LR\n\
             state \"Time\" as time\nstate \"Hang\" as hang\n}\nrun --> stopped\nstopped --> out",
        ))
        .unwrap();
        let placed = place(&diagram);
        let frame = placed.frames[0];
        let (time, hang) = (placed.nodes[0], placed.nodes[1]);
        // With no transition between them, left to right puts both in one
        // rank: one above the other.
        assert!((time.x - hang.x).abs() < 0.01, "{time:?} {hang:?}");
        for rect in [time, hang] {
            assert!(
                rect.x >= frame.x
                    && rect.right() <= frame.right()
                    && rect.y >= frame.y
                    && rect.bottom() <= frame.bottom()
            );
        }
        // The frame is as wide as its title.
        let (title_width, _) = flowchart::frame_title("Stopped, for one of the reasons");
        assert!(frame.w >= title_width + 24.0, "{frame:?}");
    }

    #[test]
    fn a_self_transition_loops_beside_its_state_and_its_label_lands_on_no_box() {
        let source = "[*] --> a\na --> a: again, with a label long enough to wrap\na --> b";
        for (extra, out_right) in [("", true), ("\nnote right of a\nA note.\nend note", false)] {
            let diagram = parse(&lines(&format!("{source}{extra}"))).unwrap();
            let placed = place(&diagram);
            let a = placed.nodes[1];
            let (points, label) = &placed.routes[1];
            let label = label.unwrap();
            let (_, (w, h)) = flowchart::label_lines("again, with a label long enough to wrap");
            let label_box = Rect {
                x: label.x - w / 2.0,
                y: label.y - h / 2.0,
                w,
                h,
            };
            for rect in &placed.nodes {
                assert!(
                    label_box.right() <= rect.x
                        || label_box.x >= rect.right()
                        || label_box.bottom() <= rect.y
                        || label_box.y >= rect.bottom(),
                    "{label_box:?} on {rect:?}"
                );
            }
            // The loop leaves and enters the side its label is on.
            let side = if out_right { a.right() } else { a.x };
            assert!((points[0].x - side).abs() < 0.01, "{points:?} {a:?}");
            assert_eq!(out_right, label.x > a.right(), "{label:?} {a:?}");
        }
    }

    #[test]
    fn a_note_keeps_its_lines_and_wraps_a_long_one_evenly() {
        let note = Note {
            state: 0,
            side: Side::After,
            lines: vec![
                "Short line one.".to_string(),
                // 62 characters: two lines at 60, the last of one word,
                // unless both are made narrower.
                "rust-analyzer runs without build scripts or proc macros, M6.7;".to_string(),
                "A<br/>B".to_string(),
            ],
        };
        let (lines, (w, h)) = note_lines(&note);
        assert_eq!(
            lines,
            [
                "Short line one.",
                "rust-analyzer runs without build",
                "scripts or proc macros, M6.7;",
                "A",
                "B"
            ]
        );
        // 32 characters at 12 px, and five lines.
        assert!((w - (32.0 * 12.0 * 0.6 + 20.0)).abs() < 1e-9, "{w}");
        assert_eq!(h, 5.0 * NOTE_LINE + 12.0);
    }

    #[test]
    fn the_drawing_marks_each_kind_of_state_and_says_what_it_shows() {
        let diagram = parse(&lines(SAMPLE)).unwrap();
        let svg = draw(&diagram, "s", "T");
        assert!(svg.starts_with("<svg class=\"dg dg--state\""), "{svg}");
        assert!(
            svg.contains(
                "<g class=\"dg-node dg-node--state dg-node--styled\"><rect class=\"dg-node__shape\""
            ),
            "{svg}"
        );
        assert!(
            svg.contains("rx=\"10\" fill=\"#1168bd\" stroke=\"#0b4884\"/>"),
            "{svg}"
        );
        assert!(
            svg.contains("<g class=\"dg-node dg-node--state\"><rect class=\"dg-node__shape\""),
            "an unstyled state: {svg}"
        );
        assert_eq!(
            svg.matches("<g class=\"dg-node dg-node--start\"><circle class=\"dg-node__dot\"")
                .count(),
            2,
            "{svg}"
        );
        assert!(
            svg.contains("<g class=\"dg-node dg-node--end\"><circle class=\"dg-node__ring\""),
            "{svg}"
        );
        assert!(
            svg.contains("<g class=\"dg-node dg-node--choice\"><path class=\"dg-node__shape\""),
            "{svg}"
        );
        assert!(svg.contains(">Loading</tspan>"), "{svg}");
        assert!(svg.contains(">the pointer</tspan>"), "{svg}");
        assert!(!svg.contains("br/"), "{svg}");
        assert_eq!(svg.matches("<path class=\"dg-edge\"").count(), 8, "{svg}");
        assert_eq!(svg.matches("<path class=\"dg-note-link\"").count(), 2);
        assert!(
            svg.contains(
                "<desc id=\"s-desc\">A state diagram, top to bottom. States: Loading [built]: a \
                 job. check (a choice). Not held [built]. holding. The composite state Live, in \
                 reach holds Not held, holding. Transitions: the start of Live, in reach to Not \
                 held; Not held to holding: the pointer comes onto it; the start to Loading: \
                 open; Loading to check; check to Live, in reach: room; check to Loading; Live, \
                 in reach to the end; holding to the end: closed. A note right of Loading: Read \
                 on a worker. Never on the main thread. A note left of check: One way \
                 on.</desc>"
            ),
            "{svg}"
        );
    }
}
