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

//! The dialogs that protect the user: the trust prompt and the save
//! question (M4.13, ADR-0068, ADR-0070, ADR-0078), and the close question
//! (M4.3, ADR-0082), modal dialogs of `ui` whose body holds paragraphs
//! that wrap to its width.

use std::borrow::Cow;
use std::fmt;
use std::path::Path;

use cargobay_core::geom::{Point, Size};
use cargobay_core::input::TextLength;
use cargobay_text::pos::grapheme;
use cargobay_ui::a11y::{Role, Semantics};
use cargobay_ui::draw::{DrawList, PaintContext};
use cargobay_ui::input::{Action, ActionKind};
use cargobay_ui::layout::{Length, MAX_EXTENT, Style};
use cargobay_ui::metrics::{TextMetrics, TextStyle};
use cargobay_ui::theme::Token;
use cargobay_ui::widgets::{
    Button, ButtonKind, Control, Modal, PATH, ROW_TEXT, flag_at, is_hidden,
};
use cargobay_ui::{Node, NodeId, Tree, UiError, Widget};
use cargobay_workspace::buffers::SaveQuestion;
use cargobay_workspace::trust::Verdict;

use super::{
    CLOSE_TEXT, CLOSE_TITLE, CloseAnswer, MAX_PARAGRAPH_LINES, NO_WARNINGS, REFUSED_TEXT, Request,
    SAVE_TEXT, SAVE_TITLE, SaveAnswer, TRUST_ACLS, TRUST_LIMITS, TRUST_SERVERS, TRUST_TEXT,
    TRUST_TITLE, TrustAnswer, UNSAVED_HEIGHT, WARNINGS, WARNINGS_HEIGHT,
};

/// The space between the trust prompt's warnings.
const WARNING_GAP: f32 = 4.0;

/// A dialog the workbench has open, with its buttons.
#[derive(Debug)]
pub(super) enum Dialog {
    /// The trust prompt.
    Trust {
        node: NodeId,
        /// **Trust**, unless the folder is never trusted.
        trust: Option<NodeId>,
        /// **Don't trust**, or **Close**.
        decline: NodeId,
    },
    /// The save question.
    Save {
        node: NodeId,
        question: Box<SaveQuestion>,
        in_place: NodeId,
        new_file: NodeId,
        cancel: NodeId,
    },
    /// The close question.
    Close {
        node: NodeId,
        /// **Close anyway**.
        close: NodeId,
        /// **Cancel**.
        cancel: NodeId,
    },
}

impl Dialog {
    /// Its root, the dialog.
    pub(super) const fn node(&self) -> NodeId {
        match self {
            Self::Trust { node, .. } | Self::Save { node, .. } | Self::Close { node, .. } => *node,
        }
    }

    /// The answer `action` gives, if it is a press of one of its buttons
    /// or the dialog's Escape.
    pub(super) fn answer(&self, action: Action) -> Option<Request> {
        let dismissed = action.node == self.node() && action.kind == ActionKind::Dismiss;
        let pressed = |button: NodeId| action.node == button && action.kind == ActionKind::Activate;
        match self {
            Self::Trust { trust, decline, .. } => {
                if trust.is_some_and(pressed) {
                    Some(Request::Trust(TrustAnswer::Trust))
                } else {
                    (dismissed || pressed(*decline)).then_some(Request::Trust(TrustAnswer::Decline))
                }
            }
            Self::Save {
                question,
                in_place,
                new_file,
                cancel,
                ..
            } => {
                let buffer = question.buffer();
                let mode = if pressed(*in_place) {
                    Some(question.write_in_place())
                } else if pressed(*new_file) {
                    Some(question.save_as_new_file())
                } else {
                    None
                };
                match mode {
                    Some(mode) => Some(Request::Save(SaveAnswer::Save { buffer, mode })),
                    None => (dismissed || pressed(*cancel)).then_some(self.declined()),
                }
            }
            Self::Close { close, cancel, .. } => {
                if pressed(*close) {
                    Some(Request::Close(CloseAnswer::Close))
                } else {
                    (dismissed || pressed(*cancel)).then_some(Request::Close(CloseAnswer::Cancel))
                }
            }
        }
    }

    /// Its buttons that act, which open disabled (ADR-0079): **Trust**,
    /// if it has one, **New file** and **In place**, or **Close anyway**.
    pub(super) fn acting(&self) -> Vec<NodeId> {
        match self {
            Self::Trust { trust, .. } => trust.iter().copied().collect(),
            Self::Save {
                new_file, in_place, ..
            } => vec![*new_file, *in_place],
            Self::Close { close, .. } => vec![*close],
        }
    }

    /// The answer it gives when it closes unanswered: declined, or
    /// canceled.
    pub(super) fn declined(&self) -> Request {
        match self {
            Self::Trust { .. } => Request::Trust(TrustAnswer::Decline),
            Self::Save { question, .. } => Request::Save(SaveAnswer::Cancel {
                buffer: question.buffer(),
            }),
            Self::Close { .. } => Request::Close(CloseAnswer::Cancel),
        }
    }
}

/// Opens the trust prompt for `folder`, as `verdict` says.
pub(super) fn trust(tree: &mut Tree, folder: &Path, verdict: &Verdict) -> Result<Dialog, UiError> {
    let text = match verdict {
        Verdict::Refused(_) => REFUSED_TEXT,
        Verdict::Allowed(_) => TRUST_TEXT,
    };
    let node = Modal::new(TRUST_TITLE).text(text).open(tree)?;
    match fill_trust(tree, node, folder, verdict) {
        Ok((trust, decline)) => Ok(Dialog::Trust {
            node,
            trust,
            decline,
        }),
        Err(error) => {
            // Opened just now, so it closes.
            let _ = tree.close_overlay(node);
            Err(error)
        }
    }
}

/// Fills the trust prompt `dialog`: the folder, why it is refused or what
/// may change it, what the check does not see, and the buttons, **Trust**
/// disabled (ADR-0079). Returns **Trust**, if there is one, and **Don't
/// trust** or **Close**.
fn fill_trust(
    tree: &mut Tree,
    dialog: NodeId,
    folder: &Path,
    verdict: &Verdict,
) -> Result<(Option<NodeId>, NodeId), UiError> {
    let body = Modal::body(tree, dialog)?;
    tree.insert(
        body,
        Paragraph::node(&folder.to_string_lossy(), PATH, Token::Text),
    )?;
    match verdict {
        Verdict::Refused(refusal) => {
            tree.insert(
                body,
                Paragraph::node(
                    &format!("Cargobay never trusts it: {refusal}."),
                    ROW_TEXT,
                    Token::Text,
                ),
            )?;
        }
        Verdict::Allowed(warnings) if warnings.is_empty() => {
            tree.insert(body, Paragraph::node(NO_WARNINGS, ROW_TEXT, Token::Text2))?;
        }
        Verdict::Allowed(warnings) => {
            tree.insert(body, Paragraph::node(WARNINGS, ROW_TEXT, Token::Text))?;
            let list = tree.insert(
                body,
                Node::new(
                    Style::column()
                        .width(Length::Fill(1.0))
                        .max(Size::new(MAX_EXTENT, WARNINGS_HEIGHT))
                        .gap(WARNING_GAP)
                        .scroll(false, true)
                        .clip(),
                )
                .with_semantics(Semantics::new(Role::List, "Warnings")),
            )?;
            for warning in warnings {
                tree.insert(
                    list,
                    Paragraph::node(&warning.to_string(), ROW_TEXT, Token::Text),
                )?;
            }
        }
    }
    tree.insert(body, Paragraph::node(TRUST_LIMITS, ROW_TEXT, Token::Text2))?;
    tree.insert(body, Paragraph::node(TRUST_SERVERS, ROW_TEXT, Token::Text2))?;
    tree.insert(body, Paragraph::node(TRUST_ACLS, ROW_TEXT, Token::Text2))?;
    let actions = Modal::actions(tree, dialog).ok_or(UiError::WrongWidget { id: dialog })?;
    Ok(match verdict {
        Verdict::Refused(_) => {
            let close = tree.insert(actions, Button::new("Close", ButtonKind::Ghost).node())?;
            (None, close)
        }
        Verdict::Allowed(_) => {
            let decline = tree.insert(
                actions,
                Button::new("Don't trust", ButtonKind::Ghost).node(),
            )?;
            let trust = tree.insert(
                actions,
                Button::new("Trust", ButtonKind::Teal).node().disabled(),
            )?;
            (Some(trust), decline)
        }
    })
}

/// Opens the save question for `question`, naming its file `shown`.
pub(super) fn save(
    tree: &mut Tree,
    shown: &Path,
    question: SaveQuestion,
) -> Result<Dialog, UiError> {
    let node = Modal::new(SAVE_TITLE).text(SAVE_TEXT).open(tree)?;
    match fill_save(tree, node, shown, &question) {
        Ok([cancel, new_file, in_place]) => Ok(Dialog::Save {
            node,
            question: Box::new(question),
            in_place,
            new_file,
            cancel,
        }),
        Err(error) => {
            // Opened just now, so it closes.
            let _ = tree.close_overlay(node);
            Err(error)
        }
    }
}

/// Fills the save question `dialog`: the file, what a save as a new file
/// would change, and the buttons **Cancel**, **New file** and **In
/// place**, the last two disabled (ADR-0079), which it returns.
fn fill_save(
    tree: &mut Tree,
    dialog: NodeId,
    shown: &Path,
    question: &SaveQuestion,
) -> Result<[NodeId; 3], UiError> {
    let body = Modal::body(tree, dialog)?;
    tree.insert(
        body,
        Paragraph::node(&shown.to_string_lossy(), PATH, Token::Text),
    )?;
    for reason in reasons(question) {
        tree.insert(body, Paragraph::node(&reason, ROW_TEXT, Token::Text))?;
    }
    let actions = Modal::actions(tree, dialog).ok_or(UiError::WrongWidget { id: dialog })?;
    let cancel = tree.insert(actions, Button::new("Cancel", ButtonKind::Ghost).node())?;
    let new_file = tree.insert(
        actions,
        Button::new("New file", ButtonKind::Slate).node().disabled(),
    )?;
    let in_place = tree.insert(
        actions,
        Button::new("In place", ButtonKind::Teal).node().disabled(),
    )?;
    Ok([cancel, new_file, in_place])
}

/// Opens the close question for the files named `unsaved`, each as it
/// shows (a path inside the open folder from it).
pub(super) fn close(tree: &mut Tree, unsaved: &[String]) -> Result<Dialog, UiError> {
    let node = Modal::new(CLOSE_TITLE).text(CLOSE_TEXT).open(tree)?;
    match fill_close(tree, node, unsaved) {
        Ok([cancel, close]) => Ok(Dialog::Close {
            node,
            close,
            cancel,
        }),
        Err(error) => {
            // Opened just now, so it closes.
            let _ = tree.close_overlay(node);
            Err(error)
        }
    }
}

/// Fills the close question `dialog`: the files with unsaved changes, in
/// a column that scrolls past [`UNSAVED_HEIGHT`], and the buttons
/// **Cancel** and **Close anyway**, the second disabled (ADR-0079), which
/// it returns.
fn fill_close(tree: &mut Tree, dialog: NodeId, unsaved: &[String]) -> Result<[NodeId; 2], UiError> {
    let body = Modal::body(tree, dialog)?;
    let list = tree.insert(
        body,
        Node::new(
            Style::column()
                .width(Length::Fill(1.0))
                .max(Size::new(MAX_EXTENT, UNSAVED_HEIGHT))
                .gap(WARNING_GAP)
                .scroll(false, true)
                .clip(),
        )
        .with_semantics(Semantics::new(Role::List, "Unsaved files")),
    )?;
    for file in unsaved {
        tree.insert(list, Paragraph::node(file, PATH, Token::Text))?;
    }
    let actions = Modal::actions(tree, dialog).ok_or(UiError::WrongWidget { id: dialog })?;
    let cancel = tree.insert(actions, Button::new("Cancel", ButtonKind::Ghost).node())?;
    let close = tree.insert(
        actions,
        Button::new("Close anyway", ButtonKind::Amber)
            .node()
            .disabled(),
    )?;
    Ok([cancel, close])
}

/// Why `question` asks, a sentence for each reason, in the order its
/// methods give them.
pub(super) fn reasons(question: &SaveQuestion) -> Vec<String> {
    let mut reasons = Vec::new();
    if question.appeared() {
        reasons.push(
            "A file appeared at this path while it was being saved: either answer replaces it."
                .to_string(),
        );
    }
    if question.splits_link()
        && let Some(links) = question.links()
    {
        reasons.push(format!(
            "It has {links} names (hard links): a new file leaves the others with the old text."
        ));
    }
    match question.changes_user() {
        Some(true) => reasons.push("A new file would have another owner.".to_string()),
        Some(false) => {}
        None => reasons.push("Whether a new file would keep its owner is not known.".to_string()),
    }
    match question.changes_group() {
        Some(true) => reasons.push("A new file would have another group.".to_string()),
        Some(false) => {}
        None => reasons.push("Whether a new file would keep its group is not known.".to_string()),
    }
    reasons
}

/// A paragraph: text broken into lines to fit its width, at spaces, or
/// between grapheme clusters within a word wider than that, at most
/// [`MAX_PARAGRAPH_LINES`] of them, the last ending in an ellipsis when
/// the text goes on. It is static text in the accessibility tree, named by
/// all of its text. It shows and names its text as [`shown`] makes it.
struct Paragraph {
    text: String,
    style: TextStyle,
    token: Token,
}

/// Shows the text's length only, as it may be the user's: a path.
impl fmt::Debug for Paragraph {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Paragraph")
            .field("text", &TextLength(&self.text))
            .finish_non_exhaustive()
    }
}

impl Paragraph {
    /// A node holding `text`, as [`shown`] makes it, in `style` and
    /// `token`, as wide as its parent.
    fn node(text: &str, style: TextStyle, token: Token) -> Node {
        let text = shown(text);
        Node::new(Style::default().width(Length::Fill(1.0)))
            .with_semantics(Semantics::new(Role::Label, text.as_str()))
            .with_widget(Self { text, style, token })
    }
}

impl Widget for Paragraph {
    fn measure(&self, available: Size, metrics: &dyn TextMetrics) -> Size {
        let lines = lines(&self.text, available.width, metrics, &self.style);
        let widest = lines
            .iter()
            .map(|line| metrics.width(line, &self.style))
            .fold(0.0, f32::max);
        Size::new(
            widest,
            metrics.line(&self.style).height * count(lines.len()),
        )
    }

    fn paint(&self, cx: &PaintContext<'_>, list: &mut DrawList) {
        let b = cx.bounds();
        if b.width <= 0.0 || b.height <= 0.0 {
            return;
        }
        let metrics = cx.metrics();
        let line = metrics.line(&self.style);
        let color = cx.theme().color(self.token);
        list.push_clip(b);
        for (place, text) in lines(&self.text, b.width, metrics, &self.style)
            .into_iter()
            .enumerate()
        {
            let top = b.y + line.height * count(place);
            let baseline = top + (line.height - (line.ascent + line.descent)) / 2.0 + line.ascent;
            list.text(Point::new(b.x, baseline), text.as_ref(), self.style, color);
        }
        list.pop_clip();
    }
}

/// `text` as a paragraph shows and names it: each character that shows
/// nothing or changes how the text around it reads ([`is_hidden`]: a
/// control character, a bidirectional formatting character or an
/// invisible format character) made U+FFFD, the replacement character, as
/// a collection shows a file name, but those of the flags of England,
/// Scotland and Wales, kept whole ([`flag_at`]). A path or a warning names
/// the user's folders, so a folder named `a\u{202E}b` shows where the
/// override is, and cannot pass for another.
pub(super) fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let taken = if let Some(flag) = flag_at(rest) {
            out.push_str(flag);
            flag.len()
        } else {
            out.push(if is_hidden(c) { '\u{FFFD}' } else { c });
            c.len_utf8()
        };
        rest = rest.get(taken..).unwrap_or("");
    }
    out
}

/// `n` as an `f32`: at most [`MAX_PARAGRAPH_LINES`], so exact.
fn count(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

/// `text` broken into lines no wider than `width` in `style`, as
/// [`Paragraph`] shows it: at most [`MAX_PARAGRAPH_LINES`], each at
/// least one grapheme cluster, the spaces it breaks at left out. When the
/// text goes on past the last, that line ends in an ellipsis
/// ([`ellipsized`]), so a cut path never passes for a shorter one.
fn lines<'t>(
    text: &'t str,
    width: f32,
    metrics: &dyn TextMetrics,
    style: &TextStyle,
) -> Vec<Cow<'t, str>> {
    let mut lines = Vec::new();
    let mut rest = text.trim_start_matches(' ');
    while !rest.is_empty() && lines.len() < MAX_PARAGRAPH_LINES {
        let end = fit(rest, width, metrics, style);
        let (line, after) = rest.split_at(end);
        lines.push(Cow::Borrowed(line.trim_end_matches(' ')));
        rest = after.trim_start_matches(' ');
    }
    if !rest.is_empty()
        && let Some(last) = lines.pop()
    {
        lines.push(Cow::Owned(ellipsized(&last, width, metrics, style)));
    }
    lines
}

/// `line` with an ellipsis after as many of its whole grapheme clusters
/// as leave room for it within `width`, its spaces at the end left out:
/// the ellipsis alone if none do.
fn ellipsized(line: &str, width: f32, metrics: &dyn TextMetrics, style: &TextStyle) -> String {
    let mut end = line.len();
    loop {
        let kept = line.get(..end).unwrap_or("").trim_end_matches(' ');
        let cut = format!("{kept}\u{2026}");
        if kept.is_empty() || !width.is_finite() || metrics.width(&cut, style) <= width {
            return cut;
        }
        end = grapheme::prev_boundary(line, end).unwrap_or(0);
    }
}

/// The length of the first line of `text` no wider than `width`: all of
/// it if it fits, else up to its last space that leaves the line within
/// `width`, else as many whole grapheme clusters as fit, at least one.
fn fit(text: &str, width: f32, metrics: &dyn TextMetrics, style: &TextStyle) -> usize {
    if !width.is_finite() || metrics.width(text, style) <= width {
        return text.len();
    }
    let mut at_space = None;
    for (space, _) in text.match_indices(' ') {
        let Some(before) = text.get(..space) else {
            break;
        };
        if metrics.width(before, style) > width {
            break;
        }
        at_space = Some(space);
    }
    if let Some(space) = at_space.filter(|&space| space > 0) {
        return space;
    }
    let mut end = grapheme::next_boundary(text, 0).unwrap_or(text.len());
    while let Some(next) = grapheme::next_boundary(text, end) {
        let fits = text
            .get(..next)
            .is_some_and(|line| metrics.width(line, style) <= width);
        if !fits {
            break;
        }
        end = next;
    }
    end
}

#[cfg(test)]
mod tests {
    use cargobay_ui::metrics::FixedMetrics;

    use super::*;

    /// The flag of England: a black flag, the tags of `gbeng`, and the
    /// cancel tag.
    const ENGLAND: &str = "\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}";

    #[test]
    fn shown_makes_each_hidden_character_a_replacement_character() {
        assert_eq!(shown("/srv/a\u{202E}gpj.exe"), "/srv/a\u{FFFD}gpj.exe");
        assert_eq!(
            shown("a\tb\nc\u{200B}d\u{2066}e\u{E0041}"),
            "a\u{FFFD}b\u{FFFD}c\u{FFFD}d\u{FFFD}e\u{FFFD}"
        );
        // The zero width joiner stays, as emoji need it.
        assert_eq!(shown("a\u{200D}b"), "a\u{200D}b");
        assert_eq!(shown(""), "");
    }

    #[test]
    fn shown_keeps_a_flag_whole_and_replaces_tags_outside_one() {
        assert_eq!(shown(&format!("x{ENGLAND}y")), format!("x{ENGLAND}y"));
        // The same tags without their black flag are replaced, each.
        assert_eq!(
            shown("\u{E0067}\u{E0062}\u{E007F}"),
            "\u{FFFD}\u{FFFD}\u{FFFD}"
        );
    }

    #[test]
    fn a_paragraph_that_goes_on_past_its_last_line_ends_in_an_ellipsis() {
        let metrics = FixedMetrics::DEFAULT;
        let width = metrics.width("0123456789", &ROW_TEXT);
        // Seven words of ten: six lines, the last cut to make room.
        let text = "aaaaaaaaaa bbbbbbbbbb cccccccccc dddddddddd eeeeeeeeee ffffffffff gg";
        assert_eq!(
            lines(text, width, &metrics, &ROW_TEXT),
            [
                "aaaaaaaaaa",
                "bbbbbbbbbb",
                "cccccccccc",
                "dddddddddd",
                "eeeeeeeeee",
                "fffffffff\u{2026}",
            ]
        );
        // Six lines exactly: nothing goes on, so no ellipsis.
        let six = "aaaaaaaaaa bbbbbbbbbb cccccccccc dddddddddd eeeeeeeeee ffffffffff";
        assert_eq!(
            lines(six, width, &metrics, &ROW_TEXT)
                .last()
                .map(AsRef::as_ref),
            Some("ffffffffff")
        );
        // A path with no spaces, cut between clusters.
        let path = "/".repeat(70);
        let cut = lines(&path, width, &metrics, &ROW_TEXT);
        assert_eq!(cut.len(), MAX_PARAGRAPH_LINES);
        assert_eq!(cut.last().map(AsRef::as_ref), Some("/////////\u{2026}"));
    }

    #[test]
    fn an_ellipsis_leaves_out_the_spaces_before_it_and_stands_alone_in_no_room() {
        let metrics = FixedMetrics::DEFAULT;
        let width = metrics.width("0123", &ROW_TEXT);
        assert_eq!(ellipsized("ab  ", width, &metrics, &ROW_TEXT), "ab\u{2026}");
        assert_eq!(
            ellipsized("abcd", width, &metrics, &ROW_TEXT),
            "abc\u{2026}"
        );
        assert_eq!(ellipsized("abcd", 0.0, &metrics, &ROW_TEXT), "\u{2026}");
    }
}
