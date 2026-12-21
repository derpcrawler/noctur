//! The dialog that adds a profile, by its link or from a file, or changes one: 1.5's "Import Remote
//! Config" and "Edit Info".

use crate::ui::glass::Under;
use iced::font::Weight;
use iced::widget::{column, container, mouse_area, opaque, row, space, stack, text_input, tooltip};
use iced::{Alignment, Color, Length};

use super::View;
use crate::lang::fill;
use crate::model::{Action, Change, Form, Model};
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::switch::switch;
use crate::ui::text::{ONEST, label};

const WIDTH: f32 = 480.0;
/// A row of settings.
const ROW: f32 = 48.0;
/// The width of the dialog's text fields, so that they start at one left edge whatever the label: room is
/// left for the longest label, Russian "Пользовательский UA".
const FIELD: f32 = 220.0;

pub fn form<'a>(m: &'a Model, f: &'a Form) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let title = match (&f.id, f.local) {
        (Some(_), _) => t.edit_info,
        (None, true) => t.import_local,
        (None, false) => t.import_remote,
    };
    let mut body = column![label(title).weight(Weight::Semibold).size(18.0, 24.0).color(look.fg)].spacing(12);
    if f.id.is_none() {
        // Remote or Local first, since it decides the rest of the dialog.
        let kind = super::segmented_in_dialog(m, vec![t.remote, t.local], Some(usize::from(f.local)), |at| {
            Action::ChangeForm(Change::Local(at == 1))
        });
        body = body.push(kind).push(source(m, f));
        let chevron = if f.advanced { Icon::ChevronUp } else { Icon::ChevronDown };
        let toggle = row![icon(chevron, 14.0), label(t.advanced).size(12.0, 16.0)]
            .spacing(6)
            .align_y(Alignment::Center);
        body = body.push(
            press(look, toggle)
                .height(24)
                .tint(0.0)
                .ink(look.fg3, look.fg)
                .on_press(Action::ChangeForm(Change::Advanced)),
        );
        if f.advanced {
            let mut rows =
                vec![setting(m, t.name, field(m, "", &f.name, Some(Change::Name), Some(FIELD), false, 32.0))];
            if !f.local {
                rows.extend(subscription(m, f));
            }
            body = body.push(group(m, rows));
        }
    } else {
        let mut rows =
            vec![setting(m, t.name, field(m, "", &f.name, Some(Change::Name), Some(FIELD), false, 32.0))];
        if !f.local {
            let link = setting(
                m,
                t.link_field,
                field(m, "", &f.link, Some(Change::Link), Some(FIELD), f.bad_link(), 32.0),
            );
            // What is wrong with the address stands under its field, in its card.
            rows.push(if f.bad_link() {
                let why = label(t.invalid_link).size(12.0, 16.0).color(look.bad);
                // From the field's left edge.
                let under = container(why).width(FIELD).padding(iced::Padding {
                    left: 2.0,
                    bottom: 10.0,
                    ..Default::default()
                });
                column![link, container(under).padding(iced::Padding::ZERO.right(14))]
                    .align_x(Alignment::End)
                    .into()
            } else {
                link
            });
        }
        body = body.push(group(m, rows));
        if !f.local {
            body = body.push(group(m, subscription(m, f)));
        }
    }

    let cancel = super::editor::secondary_button(m, t.cancel, Action::CloseForm);
    let words = if f.id.is_none() { t.import } else { t.save };
    let save = super::editor::save_button(m, words, f.saving, f.can_save().then_some(Action::SaveForm));
    body = body.push(
        row![space().width(Length::Fill), cancel, save].spacing(8).padding(iced::Padding::ZERO.top(12)),
    );

    dialog(m, WIDTH, body, Action::CloseForm)
}

/// Where a new profile comes from: a link, or a file.
fn source<'a>(m: &'a Model, f: &'a Form) -> View<'a> {
    let (look, t) = (m.look, m.t);
    if f.local {
        let button = |sign, text, action| {
            let content = row![icon(sign, 16.0), label(text).medium().size(13.0, 18.0)]
                .spacing(8)
                .align_y(Alignment::Center);
            press(look, content)
                .glass()
                .on(Under::Solid(look.menu))
                .ink(look.fg, look.fg)
                .width(Length::Fill)
                .height(32)
                .on_press(action)
        };
        let mut part = column![
            row![
                button(Icon::FileUp, t.select_file, Action::ChooseFile),
                button(Icon::FilePlus, t.create_empty, Action::EmptyProfile)
            ]
            .spacing(8)
        ]
        .spacing(8);
        if f.text.is_some() {
            let words = f
                .file
                .as_ref()
                .map_or_else(|| t.blank_profile.to_owned(), |file| fill(t.file_selected, &[file]));
            let done = row![
                icon(Icon::Check, 14.0).color(look.good),
                label(words).size(12.0, 16.0).color(look.good)
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            part = part.push(done);
        }
        return part.into();
    }
    let paste = press(look, icon(Icon::Paste, 16.0))
        .width(28)
        .height(28)
        .radius(8.0)
        .ink(look.fg3, look.fg)
        .on_press(Action::PasteLink);
    let paste = tooltip(paste, super::tip(m, t.paste_link), tooltip::Position::Top);
    // Room on the right for the paste button, and Return adds the link as Import does.
    let input = field(m, t.link_placeholder, &f.link, Some(Change::Link), None, f.bad_link(), 36.0)
        .padding(iced::Padding { top: 9.0, bottom: 9.0, left: 12.0, right: 40.0 })
        .on_submit_maybe(f.can_save().then_some(Action::SaveForm));
    let mut part =
        column![stack![input, container(paste).align_right(Length::Fill).center_y(36).padding([0, 4])]]
            .spacing(6);
    if f.bad_link() {
        part = part.push(label(t.invalid_link).size(12.0, 16.0).color(look.bad));
    }
    part.into()
}

/// What only a subscription has: its User-Agent, the checks and the updates.
fn subscription<'a>(m: &'a Model, f: &'a Form) -> Vec<View<'a>> {
    let (look, t) = (m.look, m.t);
    let toggle = |on: bool, change: fn(bool) -> Change| -> View<'a> {
        switch(look, on, look.accent, false, Some(move |on| Action::ChangeForm(change(on))))
            .on(Under::Solid(look.menu))
            .into()
    };
    let mut rows = vec![
        setting(m, t.custom_agent, field(m, "", &f.agent, Some(Change::Agent), Some(FIELD), false, 32.0)),
        setting(m, t.verify, toggle(f.verify, Change::Verify)),
        setting(m, t.via_proxy, toggle(f.use_proxy, Change::UseProxy)),
        setting(m, t.auto_update, toggle(f.auto_update, Change::AutoUpdate)),
    ];
    if f.auto_update {
        let changes = (!f.locked).then_some(Change::Interval as fn(String) -> Change);
        let minutes = field(m, "", &f.interval, changes, Some(96.0), false, 32.0);
        let minutes: View = if f.locked {
            let why = container(icon(Icon::Alert, 16.0).color(look.fg3)).center(28);
            row![tooltip(why, super::tip(m, t.interval_locked), tooltip::Position::Top), minutes]
                .spacing(4)
                .align_y(Alignment::Center)
                .into()
        } else {
            minutes.into()
        };
        rows.push(setting(m, t.interval, minutes));
    }
    rows
}

/// A text field of the form. Without `change` it cannot be changed.
fn field<'a>(
    m: &Model,
    placeholder: &'a str,
    value: &'a str,
    change: Option<fn(String) -> Change>,
    width: Option<f32>,
    bad: bool,
    height: f32,
) -> iced::widget::TextInput<'a, Action> {
    let changes = change.map(|change| move |text| Action::ChangeForm(change(text)));
    text_field(m, placeholder, value, changes, width, bad, height)
}

/// A text field of a dialog. Without `changes` it cannot be changed.
pub(super) fn text_field<'a>(
    m: &Model,
    placeholder: &'a str,
    value: &'a str,
    changes: Option<impl Fn(String) -> Action + 'a>,
    width: Option<f32>,
    bad: bool,
    height: f32,
) -> iced::widget::TextInput<'a, Action> {
    let look = m.look;
    let mut input = text_input(placeholder, value)
        .font(ONEST)
        .size(13)
        .line_height(iced::widget::text::LineHeight::Absolute(18.into()))
        .padding([(height - 18.0) / 2.0, 12.0])
        .style(move |_, status| text_input::Style {
            background: look.field.into(),
            border: iced::border::rounded(10).width(1).color(match status {
                _ if bad => look.bad,
                text_input::Status::Focused { .. } => look.accent,
                _ => look.line_strong,
            }),
            icon: look.fg3,
            placeholder: look.fg3,
            value: if matches!(status, text_input::Status::Disabled) { look.fg3 } else { look.fg },
            selection: Color { a: 0.35, ..look.accent },
        });
    if let Some(changes) = changes {
        input = input.on_input(changes);
    }
    input.width(width.map_or(Length::Fill, Length::Fixed))
}

/// A row of settings: the name on the left, the control on the right. `ruled` puts the lines between rows.
pub(super) fn setting<'a>(m: &Model, name: &'a str, control: impl Into<View<'a>>) -> View<'a> {
    let look = m.look;
    let control = control.into();
    // A text field takes the room left; anything else stands at the right edge.
    let spacer = (control.as_widget().size().width != Length::Fill).then(|| space().width(Length::Fill));
    let line = row![label(name).medium().size(13.0, 19.0).color(look.fg)]
        .push(spacer)
        .push(control)
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([0, 14])
        .height(ROW);
    line.into()
}

/// Rows of settings with a line between each two.
pub(super) fn ruled<'a>(m: &Model, rows: Vec<View<'a>>) -> iced::widget::Column<'a, Action> {
    let look = m.look;
    let mut list = column![];
    for (at, row) in rows.into_iter().enumerate() {
        if at > 0 {
            list =
                list.push(container(space().height(1)).width(Length::Fill).style(move |_| look.line.into()));
        }
        list = list.push(row);
    }
    list
}

/// Rows of settings on a faint surface.
fn group<'a>(m: &Model, rows: Vec<View<'a>>) -> View<'a> {
    let look = m.look;
    container(ruled(m, rows))
        .padding(12)
        .style(move |_| container::Style {
            background: Some(look.wash(0.03).into()),
            border: iced::border::rounded(12).width(1).color(look.line),
            ..Default::default()
        })
        .into()
}

/// A dialog in the middle of the window over a dimmed page; a press beside it closes it.
pub(super) fn dialog<'a>(m: &Model, width: f32, body: impl Into<View<'a>>, close: Action) -> View<'a> {
    let look = m.look;
    let surface = container(body).padding(24).width(width).style(move |_| container::Style {
        background: Some(look.menu.into()),
        border: iced::border::rounded(16).width(1).color(look.line_strong),
        shadow: look.menu_shadow,
        ..Default::default()
    });
    let veil = container(space().width(Length::Fill).height(Length::Fill))
        .style(move |_| Color { a: if look.dark { 0.5 } else { 0.25 }, ..Color::BLACK }.into());
    let surface = crate::ui::glass::rimmed(look, 16.0, surface);
    let behind = crate::ui::frost::Behind;
    stack![behind, opaque(mouse_area(veil).on_press(close)), container(opaque(surface)).center(Length::Fill)]
        .into()
}
