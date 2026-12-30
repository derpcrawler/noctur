//! The answer to a check for updates the user asked for: a dialog that says how it stands, and installs the new
//! version.

use iced::font::Weight;
use iced::widget::{column, container, image, row, scrollable, space};
use iced::{Alignment, Length};

use super::editor::{save_button, secondary_button};
use super::form::dialog;
use super::{View, scroll_bar, usage};
use crate::lang::fill;
use crate::model::{Action, Model, UpdateCheck, UpdateLine, UpdatePhase};
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::text::{Face, label};

const WIDTH: f32 = 420.0;

/// What an update under way says, here and on Home.
pub fn step(m: &Model, line: &UpdateLine) -> String {
    let t = m.t;
    let text = match line.phase {
        UpdatePhase::Offered => t.update_available,
        UpdatePhase::Checking => t.checking,
        UpdatePhase::Downloading(_) => t.downloading_update,
        UpdatePhase::Failed { install: true } => t.update_install_failed,
        UpdatePhase::Failed { install: false } => t.update_download_failed,
        _ if cfg!(windows) => t.closing_for_update,
        UpdatePhase::Confirm => t.confirm_update,
        UpdatePhase::Installing => t.installing_update,
        UpdatePhase::Restarting => t.restarting_update,
    };
    fill(text, &[&line.version])
}

pub fn update<'a>(m: &'a Model, check: UpdateCheck) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let close = Action::CloseUpdateCheck;
    let shut = |text: &'a str| secondary_button(m, text, Action::CloseUpdateCheck);
    let title = |text: String| {
        label(text).weight(Weight::Semibold).size(16.0, 22.0).color(look.fg).wrapped().width(Length::Fill)
    };
    let quiet = |text: String| label(text).size(13.0, 19.0).color(look.fg2).wrapped().width(Length::Fill);
    let moon: View = image(crate::pictures::moon(look.dark)).width(44).height(44).into();
    let mut words = column![].spacing(4).width(Length::Fill);
    let mut below: Option<View> = None;
    let mut buttons = row![space().width(Length::Fill)].spacing(8).align_y(Alignment::Center);
    match (check, &m.update) {
        (UpdateCheck::Looking, _) => {
            let line = row![icon(Icon::Spinner, 16.0).spinning(true), title(t.checking.into())];
            words = words.push(line.spacing(8).align_y(Alignment::Center));
            buttons = buttons.push(shut(t.cancel));
        }
        (UpdateCheck::Found, Some(line)) => {
            words = words.push(title(step(m, line)));
            match line.phase {
                UpdatePhase::Offered => {
                    words = words.push(quiet(fill(t.you_have, &[&m.version])));
                    if !line.notes.trim().is_empty() {
                        below = Some(notes(m, line));
                    }
                    let install = if line.installable { t.update_noctur } else { t.download };
                    buttons = buttons.push(shut(t.ask_no)).push(save_button(
                        m,
                        install,
                        false,
                        Some(Action::InstallUpdate),
                    ));
                }
                UpdatePhase::Checking => {
                    buttons = buttons.push(secondary_button(m, t.cancel, Action::CancelUpdate))
                }
                UpdatePhase::Downloading(percent) => {
                    let percents =
                        label(format!("{percent}%")).face(Face::Mono).size(12.0, 16.0).color(look.fg2);
                    let bar = container(usage(m, f32::from(percent) / 100.0)).width(Length::Fill);
                    below = Some(row![bar, percents].spacing(10).align_y(Alignment::Center).into());
                    buttons = buttons.push(secondary_button(m, t.cancel, Action::CancelUpdate));
                }
                UpdatePhase::Failed { .. } => {
                    buttons = buttons
                        .push(shut(t.close))
                        .push(secondary_button(m, t.from_github, Action::OpenLink(line.page.clone())))
                        .push(save_button(m, t.try_again, false, Some(Action::InstallUpdate)));
                }
                // The system asks for the password, or Noctur is about to close: nothing to press.
                UpdatePhase::Confirm | UpdatePhase::Installing | UpdatePhase::Restarting => {
                    let sign = icon(Icon::Spinner, 16.0).spinning(true).color(look.fg2);
                    buttons = buttons.push(container(sign).center_y(28));
                }
            }
        }
        (UpdateCheck::Failed, _) => {
            words = words.push(title(t.update_check_failed.into()));
            buttons = buttons.push(shut(t.close)).push(save_button(
                m,
                t.try_again,
                false,
                Some(Action::CheckForUpdate),
            ));
        }
        (UpdateCheck::UpToDate | UpdateCheck::Found, _) => {
            words = words.push(title(t.up_to_date.into())).push(quiet(fill(t.you_have, &[&m.version])));
            buttons = buttons.push(shut(t.close));
        }
    }
    let head = row![moon, words].spacing(16).align_y(Alignment::Center);
    let body = column![head].push(below).push(buttons).spacing(16);
    dialog(m, WIDTH, body, close)
}

/// The lines of a release's notes without the marks of Markdown, each with whether it is a heading.
pub fn note_lines(notes: &str) -> impl Iterator<Item = (bool, String)> {
    notes.trim().lines().map(|line| {
        let line = line.trim_end();
        match (line.strip_prefix('#'), line.strip_prefix("- ").or_else(|| line.strip_prefix("* "))) {
            (Some(heading), _) => (true, heading.trim_start_matches('#').trim_start().to_owned()),
            (_, Some(item)) => (false, format!("• {item}")),
            _ => (false, line.to_owned()),
        }
    })
}

/// The same as the pages show them.
pub fn note_text<'a>(m: &Model, notes: &str) -> View<'a> {
    let look = m.look;
    column(note_lines(notes).map(|(heading, line)| {
        let line = label(line).size(12.5, 18.0).wrapped().width(Length::Fill);
        if heading { line.weight(Weight::Semibold).color(look.fg) } else { line.color(look.fg2) }.into()
    }))
    .into()
}

/// The release's notes, with the way to its page.
fn notes<'a>(m: &'a Model, line: &'a UpdateLine) -> View<'a> {
    let look = m.look;
    // The bar always shows, as the sign that there is more to read.
    let list = scrollable(container(note_text(m, &line.notes)).padding(iced::Padding::ZERO.right(12)))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(6).scroller_width(6).margin(2),
        ))
        .style(move |_, status| {
            let still = scrollable::Status::Hovered {
                is_horizontal_scrollbar_hovered: false,
                is_vertical_scrollbar_hovered: false,
                is_horizontal_scrollbar_disabled: false,
                is_vertical_scrollbar_disabled: false,
            };
            scroll_bar(look.fg, if let scrollable::Status::Active { .. } = status { still } else { status })
        });
    let surface = container(crate::ui::pace::paced(list))
        .padding(iced::Padding { top: 10.0, right: 4.0, bottom: 10.0, left: 14.0 })
        .max_height((m.size.height - 330.0).clamp(140.0, 260.0))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(look.wash(0.06).into()),
            border: iced::border::rounded(10).width(1).color(look.line),
            ..Default::default()
        });
    let page = press(look, label(m.t.on_github).size(12.5, 18.0).underlined())
        .tint(0.0)
        .ink(look.fg2, look.fg)
        .on_press(Action::OpenLink(line.page.clone()));
    column![surface, page].spacing(6).into()
}
