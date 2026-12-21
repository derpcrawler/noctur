//! Messages at the bottom right, and the page that says why Noctur did not start.

use iced::widget::{column, container, row, space};
use iced::{Alignment, Length};

use super::{View, small};
use crate::message::Message;
use crate::model::{Action, Model};
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::text::label;

const WIDTH: f32 = 360.0;

pub fn toasts(m: &Model) -> View<'_> {
    let look = m.look;
    let mut list = column![].spacing(8);
    for toast in &m.toasts {
        let close = press(look, icon(Icon::Close, 14.0)).width(24).height(24).ink(look.fg3, look.fg);
        // A problem is marked by a red sign before its title, and a red edge.
        let sign = toast.problem.then(|| icon(Icon::Alert, 16.0).color(look.bad));
        let title = row![]
            .push(sign)
            .push(label(&toast.message.title).medium().color(look.fg).width(Length::Fill))
            .push(close.on_press(Action::Dismiss(toast.id)))
            .spacing(8)
            .align_y(Alignment::Center);
        let words = small(&toast.message.text).color(look.fg2).wrapped().width(Length::Fill);
        // Under the title, past the sign.
        let indent = if toast.problem { 24.0 } else { 0.0 };
        let mut body = column![title].spacing(4);
        if !toast.message.text.is_empty() {
            body = body.push(container(words).padding(iced::Padding::ZERO.right(8).left(indent)));
        }
        if let Some(page) = &toast.message.support {
            // The dialogs' second button, made for the frosted glass under it rather than a dialog's
            // solid colour. It keeps an edge on the light theme.
            let button = super::editor::secondary_on(
                m,
                label(m.t.support).medium().size(13.0, 18.0),
                Action::OpenLink(page.clone()),
                crate::ui::glass::Under::Pane(look.card),
            );
            body = body
                .push(space().height(4))
                .push(container(button).padding(iced::Padding::ZERO.left(indent)));
        }
        // On frosted glass, which draws the fill and the shadow.
        // The red edge is soft enough to leave the glass's lit rim showing.
        let edge = if toast.problem {
            iced::Color { a: if look.dark { 0.32 } else { 0.28 }, ..look.bad }
        } else {
            look.line_strong
        };
        // The title's letters sit as far from the top as the last line's from the bottom.
        let card = container(body.padding(iced::Padding { top: 12.0, right: 8.0, bottom: 14.0, left: 16.0 }))
            .width(WIDTH)
            .style(move |_| container::Style {
                border: iced::border::rounded(14).width(1).color(edge),
                ..Default::default()
            });
        list = list.push(crate::ui::frost::frosted(look, 14.0, card));
    }
    container(list)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16)
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .into()
}

pub fn fatal<'a>(m: &'a Model, reason: &'a Message) -> View<'a> {
    let look = m.look;
    let quit = press(look, label(m.t.quit).weight(iced::font::Weight::Semibold)).primary();
    let words = column![
        label(&reason.title).medium().size(18.0, 28.0).color(look.fg),
        label(&reason.text)
            .color(look.fg2)
            .wrapped()
            .width(420)
            .align(iced::advanced::text::Alignment::Center),
        space().height(6),
        quit.width(128).height(36).on_press(Action::Quit),
    ];
    container(words.spacing(8).align_x(Alignment::Center)).center(Length::Fill).into()
}
