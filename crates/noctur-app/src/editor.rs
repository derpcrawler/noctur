//! A text being edited, with undo and redo, which iced's editor does not have.
//!
//! A step of undo takes back one run of typing, one run of deleting, or one other change (a paste, a
//! line break, an indent), as editors usually do. Moving the cursor ends a run.

use iced::widget::text_editor::{Action, Content, Cursor, Edit};

/// How many steps can be taken back.
const KEPT: usize = 200;

/// What kind of file the text is: it decides the colours and whether the schema is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Yaml,
    Script,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    Typing,
    Deleting,
}

#[derive(Debug, Clone)]
struct Snapshot {
    text: String,
    cursor: Cursor,
}

/// A problem found when the text is saved, on its line (counted from 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub message: String,
}

#[derive(Debug)]
pub struct Document {
    pub content: Content,
    pub kind: Kind,
    pub read_only: bool,
    /// The text as it was read, to tell whether it changed and to show the changes.
    pub original: String,
    pub problems: Vec<Problem>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    run: Option<Run>,
}

impl Document {
    pub fn new(text: &str, kind: Kind, read_only: bool) -> Self {
        Document {
            content: Content::with_text(text),
            kind,
            read_only,
            original: text.to_owned(),
            problems: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            run: None,
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { text: self.content.text(), cursor: self.content.cursor() }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.content = Content::with_text(&snapshot.text);
        self.content.move_to(snapshot.cursor);
    }

    pub fn perform(&mut self, action: Action) {
        let Action::Edit(edit) = &action else {
            // Selecting, moving and scrolling end a run of typing.
            if !matches!(action, Action::Scroll { .. }) {
                self.run = None;
            }
            self.content.perform(action);
            return;
        };
        if self.read_only {
            return;
        }
        let run = match edit {
            Edit::Insert(c) if !c.is_whitespace() => Some(Run::Typing),
            Edit::Backspace | Edit::Delete => Some(Run::Deleting),
            _ => None,
        };
        // A selection replaced by typing is a change of its own.
        let continues = run.is_some() && run == self.run && self.content.selection().is_none();
        if !continues {
            self.undo.push(self.snapshot());
            if self.undo.len() > KEPT {
                self.undo.remove(0);
            }
        }
        self.run = run;
        self.redo.clear();
        self.problems.clear();
        self.content.perform(action);
    }

    pub fn undo(&mut self) {
        if let Some(earlier) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.restore(earlier);
            self.run = None;
            self.problems.clear();
        }
    }

    pub fn redo(&mut self) {
        if let Some(later) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.restore(later);
            self.run = None;
            self.problems.clear();
        }
    }

    #[cfg(test)]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    #[cfg(test)]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn text(&self) -> String {
        self.content.text()
    }

    pub fn changed(&self) -> bool {
        self.text() != self.original
    }

    /// Puts the cursor at the start of a line, counted from 1.
    pub fn go_to(&mut self, line: usize) {
        use iced::widget::text_editor::Position;
        let line = line.saturating_sub(1).min(self.content.line_count().saturating_sub(1));
        self.content.move_to(Cursor { position: Position { line, column: 0 }, selection: None });
        self.run = None;
    }
}

/// A line of the changes between two texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Same,
    Removed,
    Added,
}

/// The most cells the comparison of the changed middle may take; a larger middle shows as removed and
/// added whole, which stays correct, only less precise.
const COMPARED: usize = 4_000_000;

/// The lines of `old` and `new`, each kept, removed or added: the longest run of common lines is kept.
pub fn changes<'a>(old: &'a str, new: &'a str) -> Vec<(Change, &'a str)> {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let front = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let back = old[front..].iter().rev().zip(new[front..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[front..old.len() - back], &new[front..new.len() - back]);
    let mut out: Vec<(Change, &str)> = old[..front].iter().map(|line| (Change::Same, *line)).collect();
    if a.len() * b.len() > COMPARED {
        out.extend(a.iter().map(|line| (Change::Removed, *line)));
        out.extend(b.iter().map(|line| (Change::Added, *line)));
    } else {
        // Common lines from each point to the end, then a walk from the start.
        let width = b.len() + 1;
        let mut common = vec![0u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                common[i * width + j] = if a[i] == b[j] {
                    common[(i + 1) * width + j + 1] + 1
                } else {
                    common[(i + 1) * width + j].max(common[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                out.push((Change::Same, a[i]));
                i += 1;
                j += 1;
            } else if i < a.len()
                && (j == b.len() || common[(i + 1) * width + j] >= common[i * width + j + 1])
            {
                out.push((Change::Removed, a[i]));
                i += 1;
            } else {
                out.push((Change::Added, b[j]));
                j += 1;
            }
        }
    }
    out.extend(old[old.len() - back..].iter().map(|line| (Change::Same, *line)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against Show Changes marking the wrong lines: an edited line shows as removed and added,
    // and the lines around it as kept.
    #[test]
    fn changes_mark_only_the_changed_lines() {
        let shown =
            changes("mode: rule\nport: 1\nlog: info\n", "mode: rule\nport: 2\nlog: info\nipv6: true\n");
        assert_eq!(
            shown,
            [
                (Change::Same, "mode: rule"),
                (Change::Removed, "port: 1"),
                (Change::Added, "port: 2"),
                (Change::Same, "log: info"),
                (Change::Added, "ipv6: true"),
            ]
        );
    }

    fn typed(document: &mut Document, text: &str) {
        for c in text.chars() {
            let edit = if c == '\n' { Edit::Enter } else { Edit::Insert(c) };
            document.perform(Action::Edit(edit));
        }
    }

    // Guards against an undo that takes back one letter at a time, or everything at once: each word is
    // one step, and redo brings it back.
    #[test]
    fn undo_takes_back_a_word_and_redo_brings_it_back() {
        let mut document = Document::new("", Kind::Yaml, false);
        typed(&mut document, "mode rule");
        assert_eq!(document.text(), "mode rule");
        document.undo();
        assert_eq!(document.text(), "mode ");
        document.undo();
        assert_eq!(document.text(), "mode");
        document.undo();
        assert_eq!(document.text(), "");
        assert!(!document.can_undo());
        document.redo();
        document.redo();
        assert_eq!(document.text(), "mode ");
    }

    // Guards against redoing a change the user has typed over: a new edit after an undo drops what was
    // undone.
    #[test]
    fn a_new_edit_after_undo_drops_the_redo() {
        let mut document = Document::new("a", Kind::Yaml, false);
        document.perform(Action::Move(iced::widget::text_editor::Motion::DocumentEnd));
        typed(&mut document, "bc");
        document.undo();
        typed(&mut document, "x");
        assert!(!document.can_redo());
        assert_eq!(document.text(), "ax");
    }

    // Guards against a read-only view changing: edits are ignored there.
    #[test]
    fn a_read_only_text_does_not_change() {
        let mut document = Document::new("payload: []", Kind::Yaml, true);
        typed(&mut document, "x");
        document.perform(Action::Edit(Edit::Backspace));
        assert_eq!(document.text(), "payload: []");
        assert!(!document.can_undo());
    }
}
