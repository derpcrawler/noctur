//! The editor over the page: a profile's file, a provider's servers or rules, the PAC script or the
//! bypass list, with undo and redo, YAML colours, and the problems of the last check.

use crate::ui::glass::Under;
use iced::font::Weight;
use iced::widget::{column, container, row, scrollable, space, text_editor};
use iced::{Alignment, Color, Length, Padding};

use super::form::dialog;
use super::{View, scroll_bar};
use crate::editor::Kind;
use crate::model::{Action, EditorAction, EditorChange, EditorView, Model, Purpose};
use crate::ui::highlight::{Colours, Settings};
use crate::ui::icon::icon;
use crate::ui::press::press;
use crate::ui::switch::switch;
use crate::ui::text::{MONO, label};

/// The editor's name for iced, to put the cursor in it.
pub const EDITOR: &str = "editor";

fn change(change: EditorChange) -> Action {
    Action::Editor(change)
}

fn text_area<'a>(
    m: &Model,
    content: &'a text_editor::Content,
    settings: Settings,
    on_action: impl Fn(EditorAction) -> Action + 'a,
    id: Option<&'static str>,
) -> View<'a> {
    let look = m.look;
    let mut area = text_editor(content);
    if let Some(id) = id {
        area = area.id(id);
    }
    area.on_action(move |action| on_action(EditorAction(action)))
        .font(MONO)
        .size(13)
        .height(Length::Fill)
        .padding(12)
        .highlight_with::<Colours>(settings, |color, _| iced::advanced::text::highlighter::Format {
            color: Some(*color),
            font: None,
        })
        .style(move |_, _| text_editor::Style {
            background: look.field.into(),
            border: iced::border::rounded(10).width(1).color(look.line_strong),
            placeholder: look.fg3,
            value: look.fg,
            selection: Color { a: 0.35, ..look.accent },
        })
        .into()
}

pub fn editor<'a>(m: &'a Model, view: &'a EditorView) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let dark = look.dark;
    let body: View = match (&view.document, &view.note) {
        (_, Some(note)) => container(label(note.as_str()).size(14.0, 20.0).color(look.fg2).wrapped())
            .center(Length::Fill)
            .into(),
        (None, None) => {
            container(label(t.loading).size(14.0, 20.0).color(look.fg2)).center(Length::Fill).into()
        }
        (Some(document), None) => match &view.changes {
            Some((content, marks)) => text_area(
                m,
                content,
                Settings { kind: Kind::Text, dark, changes: Some(marks.clone()) },
                |action| change(EditorChange::InChanges(action)),
                None,
            ),
            None => text_area(
                m,
                &document.content,
                Settings { kind: document.kind, dark, changes: None },
                |action| change(EditorChange::Act(action)),
                Some(EDITOR),
            ),
        },
    };
    let mut main = column![
        label(view.title.as_str()).weight(Weight::Semibold).size(18.0, 24.0).color(look.fg),
        container(body).height(Length::Fill),
    ]
    .spacing(12);
    if let Some(document) = &view.document
        && !document.problems.is_empty()
    {
        main = main.push(problems(m, &document.problems, |line| change(EditorChange::GoTo(line))));
    }
    let read_only = view.document.as_ref().is_none_or(|document| document.read_only);
    let mut footer = row![].spacing(8).align_y(Alignment::Center);
    if matches!(view.purpose, Purpose::ProfileFile(_)) && view.document.is_some() {
        let shown = view.changes.is_some();
        footer = footer
            .push(
                switch(look, shown, look.accent, false, Some(|on| change(EditorChange::ShowChanges(on))))
                    .on(Under::Solid(look.menu)),
            )
            .push(label(t.show_changes).size(13.0, 18.0).color(look.fg));
    }
    footer = footer.push(space().width(Length::Fill));
    if read_only {
        footer = footer.push(secondary_button(m, t.close, change(EditorChange::Close)));
    } else {
        footer = footer.push(secondary_button(m, t.cancel, change(EditorChange::Close)));
        let anyway = view.checked.is_some()
            && view.document.as_ref().is_some_and(|document| !document.problems.is_empty());
        let text = match view.purpose {
            Purpose::Pac | Purpose::Bypass => t.confirm,
            _ if anyway => t.save_anyway,
            _ => t.save,
        };
        footer = footer.push(save_button(m, text, view.busy, Some(change(EditorChange::Save))));
    }
    main = main.push(footer);
    let body = column![main].height((m.size.height - 111.0 - 48.0).max(300.0));
    let mut layers =
        iced::widget::stack![dialog(m, (m.size.width - 100.0).max(480.0), body, change(EditorChange::Close))];
    if view.asking {
        layers = layers.push(discard(m, change(EditorChange::KeepEditing), change(EditorChange::Discard)));
    }
    layers.into()
}

/// The filled button that saves a dialog, as 1.5's; without an action it cannot be pressed.
pub(super) fn save_button<'a>(m: &Model, text: &'a str, busy: bool, action: Option<Action>) -> View<'a> {
    let look = m.look;
    let content = row![]
        .spacing(6)
        .align_y(Alignment::Center)
        .push(busy.then(|| icon(crate::ui::icon::Icon::Spinner, 12.0).spinning(true)))
        .push(label(text).medium().size(13.0, 18.0));
    // Off, it is glass on the dialog's surface, as the second button is, not on what lies behind the dialog.
    press(look, content)
        .primary()
        .on(Under::Solid(look.menu))
        .height(28)
        .padding([0, 14])
        .radius(14.0)
        .on_press_maybe(action.filter(|_| !busy))
        .into()
}

/// The second button of a dialog, Cancel or Close: glass, with an edge in the light theme, where glass
/// on the dialog's white would not show. The first is `save_button`.
pub(super) fn secondary_button<'a>(m: &Model, text: &'a str, action: Action) -> View<'a> {
    secondary(m, label(text).medium().size(13.0, 18.0), action)
}

/// The same with other content, an icon beside the words.
pub(super) fn secondary<'a>(m: &Model, content: impl Into<View<'a>>, action: Action) -> View<'a> {
    secondary_on(m, content, action, Under::Solid(m.look.menu))
}

/// The second button over another surface than a dialog's, such as a frosted message's glass.
pub(super) fn secondary_on<'a>(
    m: &Model,
    content: impl Into<View<'a>>,
    action: Action,
    under: Under,
) -> View<'a> {
    let look = m.look;
    let button = press(look, content)
        .glass()
        .on(under)
        .ink(look.fg, look.fg)
        .height(28)
        .padding([0, 14])
        .on_press(action);
    let edge = if look.dark { Color::TRANSPARENT } else { look.line_strong };
    container(button)
        .style(move |_| container::Style {
            border: iced::border::rounded(14).width(1).color(edge),
            ..Default::default()
        })
        .into()
}

/// The question before changes are thrown away, as 1.5 asks it, with what each answer does.
/// A document's problems, each a button that puts the cursor on its line.
pub(super) fn problems<'a>(
    m: &Model,
    problems: &'a [crate::editor::Problem],
    go_to: impl Fn(usize) -> Action,
) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let lines = column(problems.iter().map(|problem| {
        let words = row![
            label(crate::lang::fill(t.line_number, &[&problem.line.to_string()]))
                .medium()
                .size(12.0, 16.0)
                .color(look.bad),
            label(problem.message.as_str()).size(12.0, 16.0).color(look.fg).wrapped().width(Length::Fill),
        ]
        .spacing(10);
        press(look, container(words).padding([4, 8]).width(Length::Fill))
            .width(Length::Fill)
            .radius(6.0)
            .tint(0.05)
            .on_press(go_to(problem.line))
            .into()
    }));
    let list = scrollable(lines)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(6).scroller_width(6).margin(1),
        ))
        .style(move |_, status| scroll_bar(look.fg, status));
    container(crate::ui::pace::paced(list))
        .max_height(132)
        .width(Length::Fill)
        .padding(4)
        .style(move |_| container::Style {
            background: Some(Color { a: 0.08, ..look.bad }.into()),
            border: iced::border::rounded(10).width(1).color(Color { a: 0.35, ..look.bad }),
            ..Default::default()
        })
        .into()
}

pub(super) fn discard(m: &Model, keep_editing: Action, discard: Action) -> View<'_> {
    let (look, t) = (m.look, m.t);
    let keep = secondary_button(m, t.keep_editing, keep_editing.clone());
    let body = column![
        label(t.discard_title).weight(Weight::Semibold).size(16.0, 22.0).color(look.fg),
        label(t.unsaved_changes).size(13.0, 19.0).color(look.fg2).wrapped(),
        row![space().width(Length::Fill), keep, discard_button(m, discard)].spacing(8),
    ]
    .spacing(12)
    .padding(Padding::ZERO);
    dialog(m, 420.0, body, keep_editing)
}

/// Red glass, as Quit and Delete in the questions: the answer that throws something away.
fn discard_button(m: &Model, discard: Action) -> View<'_> {
    press(m.look, label(m.t.discard_changes).weight(Weight::Semibold))
        .danger()
        .height(28)
        .padding([0, 14])
        .on_press(discard)
        .into()
}
