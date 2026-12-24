//! A question over the whole window: before quitting, before a link adds a subscription, and before a
//! profile is deleted.

use iced::font::Weight;
use iced::widget::{column, container, mouse_area, opaque, row, space, stack};
use iced::{Color, Length};

use noctur_core::deep_link::DeepLink;

use super::{View, small};
use crate::lang::fill;
use crate::model::{Action, Model, Question};
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::text::label;

const WIDTH: f32 = 420.0;

pub fn question<'a>(m: &'a Model, question: &'a Question) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let mut body = column![].spacing(6);
    let title = |text| label(text).weight(Weight::Semibold).size(16.0, 24.0).color(look.fg).wrapped();
    let yes = match question {
        Question::Quit => {
            body = body
                .push(title(t.quit_question))
                .push(label(t.quit_warning).color(look.fg2).wrapped().width(Length::Fill));
            if cfg!(target_os = "macos") {
                body = body.push(small(t.quit_hint).color(look.fg3).wrapped().width(Length::Fill));
            }
            press(look, label(t.quit).weight(Weight::Semibold)).danger()
        }
        Question::Import { url, name } => {
            body = body.push(title(t.import_question));
            // On one line, so that the end of a long name cannot stand below as a line of its own.
            if let Some(name) = name {
                body = body.push(label(fill(t.import_name, &[name])).color(look.fg2).width(Length::Fill));
            }
            // The server is shown whole: the end of its name tells whose it is.
            let server = DeepLink::server(url);
            body = body
                .push(label(fill(t.import_server, &[&server])).color(look.fg2).wrapped().width(Length::Fill));
            if DeepLink::is_unprotected(url) {
                body = body.push(small(t.import_http).color(look.bad).wrapped().width(Length::Fill));
            }
            body = body.push(small(t.import_warning).color(look.slow).wrapped().width(Length::Fill));
            press(look, label(t.import).weight(Weight::Semibold))
                .primary()
                .on(crate::ui::glass::Under::Solid(look.menu))
        }
        Question::DeleteProfile { name, .. } => {
            body = body
                .push(icon(Icon::Trash, 32.0).color(look.bad))
                .push(space().height(4))
                .push(title(t.delete_question))
                .push(label(name.as_str()).color(look.fg2).width(Length::Fill));
            press(look, label(t.delete).weight(Weight::Semibold)).danger()
        }
    };
    let no = super::editor::secondary_button(m, t.cancel, Action::Answer(false));
    let buttons = row![
        space().width(Length::Fill),
        no,
        yes.height(28).padding([0, 14]).on_press(Action::Answer(true)),
    ]
    .spacing(8);
    let body = body.push(space().height(8)).push(buttons);
    let surface = container(body).padding(22).width(WIDTH).style(move |_| container::Style {
        background: Some(look.menu.into()),
        border: iced::border::rounded(18).width(1).color(look.line_strong),
        shadow: look.menu_shadow,
        ..Default::default()
    });
    let veil = container(space().width(Length::Fill).height(Length::Fill))
        .style(move |_| Color { a: if look.dark { 0.5 } else { 0.25 }, ..Color::BLACK }.into());
    stack![
        crate::ui::frost::Behind,
        // Nothing under the question can be pressed.
        opaque(mouse_area(veil).on_press(Action::Answer(false))),
        container(opaque(crate::ui::glass::rimmed(look, 18.0, surface))).center(Length::Fill)
    ]
    .into()
}
