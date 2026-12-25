//! The first start of a new install: Home in full or minimalistic. Each choice shows a small drawing of it.

use iced::widget::{column, container, row, space, stack};
use iced::{Alignment, Color, Length, Padding};

use super::{View, surface};
use crate::model::{Action, Model};
use crate::ui::glass::Background;
use crate::ui::look::Look;
use crate::ui::press::press;
use crate::ui::text::label;

const WIDTH: f32 = 272.0;
const HEIGHT: f32 = 176.0;
const RADIUS: f32 = 14.0;

pub fn page(m: &Model) -> View<'_> {
    let (look, t) = (m.look, m.t);
    let choice = |minimal: bool, name, about| {
        let chosen = m.wants_minimal == minimal;
        let ground =
            container(Background::picture(look, m.clock.clone(), RADIUS)).width(WIDTH).height(HEIGHT);
        let frame =
            container(space().width(WIDTH).height(HEIGHT)).style(move |_| container::Style {
                border: iced::border::rounded(RADIUS)
                    .width(if chosen { 2.0 } else { 1.0 })
                    .color(if chosen { look.accent } else { look.line_strong }),
                ..Default::default()
            });
        let words = column![
            label(name).medium().size(15.0, 22.0).color(if chosen { look.loose_strong } else { look.loose }),
            label(about).size(12.0, 16.0).color(look.loose)
        ]
        .spacing(2)
        .align_x(Alignment::Center);
        let content = column![stack![ground, drawing(look, minimal), frame], words]
            .spacing(12)
            .align_x(Alignment::Center);
        press(look, content).radius(RADIUS).tint(0.0).on_press(Action::PickHome(minimal))
    };
    let choices =
        row![choice(false, t.layout_full, t.welcome_full), choice(true, t.layout_minimal, t.welcome_minimal)]
            .spacing(24);
    let next = press(look, label(t.welcome_continue).weight(iced::font::Weight::Semibold).size(14.0, 21.0))
        .primary()
        .width(160)
        .height(40)
        .on(crate::ui::glass::PAGE)
        .on_press(Action::KeepHome);
    let content = column![
        iced::widget::image(crate::pictures::moon(look.dark)).width(56).height(56),
        space().height(20),
        label(t.welcome).medium().size(28.0, 36.0).color(look.fg),
        space().height(6),
        label(t.welcome_text).size(14.0, 20.0).color(look.loose).shadowed(look.dark),
        space().height(32),
        choices,
        space().height(36),
        next
    ]
    .align_x(Alignment::Center);
    container(content).center(Length::Fill).into()
}

/// Home as plain shapes: the sidebar, the plan, the connection with its button, and in full the tiles.
fn drawing<'a>(look: &'static Look, minimal: bool) -> View<'a> {
    let glass = if look.dark { Color { a: 0.12, ..Color::WHITE } } else { Color { a: 0.62, ..Color::WHITE } };
    let ink = |strength: f32| Color { a: strength, ..look.fg };
    let bar =
        |width: f32, height: f32, color| surface(space().width(width).height(height), color, height / 2.0);
    let pane = |height: f32| surface(space().width(Length::Fill).height(height), glass, 4.0);

    let mut rows = column![bar(30.0, 5.0, ink(0.7)), space().height(3)].spacing(7);
    for at in 0..5 {
        rows = rows.push(bar(26.0, 4.0, ink(if at == 0 { 0.6 } else { 0.25 })));
    }
    let shade = if look.dark { Color { a: 0.25, ..Color::BLACK } } else { Color { a: 0.35, ..Color::WHITE } };
    let sidebar =
        container(rows).padding([12, 9]).width(56).height(Length::Fill).style(move |_| container::Style {
            background: Some(shade.into()),
            border: iced::border::rounded(iced::border::left(RADIUS)),
            ..Default::default()
        });
    let dot = |size: f32| surface(space().width(size).height(size), look.dot_on, size / 2.0);

    let page: View = if minimal {
        let middle = column![
            row![dot(6.0), bar(70.0, 9.0, ink(0.8))].spacing(5).align_y(Alignment::Center),
            bar(34.0, 4.0, ink(0.35)),
            bar(56.0, 4.0, ink(0.35)),
            space().height(1),
            bar(52.0, 13.0, look.accent),
            space().height(1),
            bar(64.0, 4.0, ink(0.35)),
        ]
        .spacing(7)
        .align_x(Alignment::Center);
        column![pane(20.0), container(middle).center(Length::Fill)].into()
    } else {
        let status = row![
            dot(4.0),
            bar(44.0, 6.0, ink(0.8)),
            space().width(Length::Fill),
            bar(34.0, 11.0, look.accent)
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        let tiles = |height: f32, count: usize| {
            (0..count).fold(row![].spacing(5), |tiles, _| tiles.push(pane(height)))
        };
        column![pane(24.0), status, tiles(38.0, 3), tiles(25.0, 4), tiles(25.0, 4)].spacing(7).into()
    };
    row![sidebar, container(page).padding(Padding::from(10)).width(Length::Fill)]
        .width(WIDTH)
        .height(HEIGHT)
        .into()
}
