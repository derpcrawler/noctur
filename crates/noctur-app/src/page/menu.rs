//! The menu of a proxy group: its servers with their delays, at the pointer.

use iced::widget::{column, container, mouse_area, opaque, pin, row, scrollable, space, stack, text_input};
use iced::{Alignment, Color, Length};
use noctur_core::api::{Group, Member};

use super::{View, delay, fit, small};
use crate::model::{Action, Delay, Menu, Model, selected};
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::text::{ONEST, label};

const WIDTH: f32 = 300.0;
const HIGHEST: f32 = 300.0;
const ROW: f32 = 30.0;
const ROW_GAP: f32 = 1.0;
/// The border and the space inside it.
const FRAME: f32 = 6.0;
/// A group with more servers than this has a search field.
const SEARCH_FROM: usize = 12;
/// The list's name for iced, to scroll it.
pub const LIST: &str = "group menu";

/// The members the search leaves.
pub fn filtered<'a>(group: &'a Group, search: &str) -> Vec<&'a Member> {
    let search = search.to_lowercase();
    group.members.iter().filter(|member| member.proxy.name.to_lowercase().contains(&search)).collect()
}

/// The height of what stands above the list.
fn above(group: &Group) -> f32 {
    let search = if group.members.len() > SEARCH_FROM { 32.0 } else { 0.0 };
    let note = if group.proxy.kind == "Selector" { 0.0 } else { 26.0 };
    search + note
}

fn list_height(rows: usize) -> f32 {
    rows.max(1) as f32 * (ROW + ROW_GAP) - ROW_GAP
}

/// How far the list is scrolled to have a row in its middle.
pub fn offset(group: &Group, rows: usize, at: usize) -> f32 {
    let room = (HIGHEST - 2.0 * FRAME - above(group)).min(list_height(rows));
    (at as f32 * (ROW + ROW_GAP) - (room - ROW) / 2.0).clamp(0.0, (list_height(rows) - room).max(0.0))
}

/// How strong a value is while its server is being tested: at 32%, with a light that passes over the
/// whole column every 1.25 s.
fn light(menu: &Menu) -> f32 {
    let phase = menu.since.elapsed().as_secs_f32() / 1.25 % 1.0;
    let near = 1.0 - ((phase - 0.5).abs() / 0.22).min(1.0);
    0.32 + 0.68 * near * near * (3.0 - 2.0 * near)
}

pub fn menu<'a>(m: &'a Model, menu: &'a Menu) -> View<'a> {
    let look = m.look;
    let Some(group) = m.groups.iter().find(|group| group.proxy.name == menu.group) else {
        return space().into();
    };
    let selectable = group.proxy.kind == "Selector";
    let shown = filtered(group, &menu.search);
    let current = selected(group).map(|member| member.proxy.name.as_str());

    let mut list = column![].spacing(ROW_GAP);
    for (i, member) in shown.iter().enumerate() {
        let name = member.proxy.name.as_str();
        let chosen = current == Some(name);
        let waiting = m.live() && m.waiting.contains(name);
        let value = m.delay(member);
        let strength = match value {
            _ if !waiting => 1.0,
            Delay::Timeout => 0.4,
            _ => light(menu),
        };
        let mark: View =
            if chosen { icon(Icon::Check, 13.0).color(look.accent).into() } else { space().width(13).into() };
        let ink = if chosen { look.fg } else { look.fg2 };
        let line = row![
            mark,
            label(name).size(13.0, 20.0).color(ink).width(Length::Fill),
            delay(m, value, 20.0, strength)
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .padding(iced::Padding::ZERO.left(8).right(if value == Delay::Timeout { 2.0 } else { 8.0 }));
        let choose = Action::Choose { group: menu.group.clone(), member: name.to_owned() };
        let back = look.wash(if chosen { 0.11 } else { 0.0 });
        let focused = menu.focused == Some(i);
        let surface = container(
            press(look, line)
                .width(Length::Fill)
                .height(ROW)
                .radius(8.0)
                .tint(0.06)
                .on_press_maybe(selectable.then_some(choose)),
        )
        .style(move |_| container::Style {
            background: Some(back.into()),
            border: iced::border::rounded(8).width(if focused { 2.0 } else { 0.0 }).color(look.accent),
            ..Default::default()
        });
        list = list.push(surface);
    }
    if shown.is_empty() {
        list = list.push(container(small(m.t.no_matches).color(look.fg2)).padding([7, 8]));
    }

    let mut body = column![].padding(FRAME);
    if group.members.len() > SEARCH_FROM {
        let field = text_input(m.t.search, &menu.search)
            .id("group search")
            .on_input(Action::Search)
            .font(ONEST)
            .size(13)
            .padding([5, 8])
            .style(move |_, status| text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: iced::border::rounded(8).width(1).color(
                    if matches!(status, text_input::Status::Focused { .. }) {
                        look.accent
                    } else {
                        look.line_strong
                    },
                ),
                icon: look.fg3,
                placeholder: look.fg3,
                value: look.fg,
                selection: Color { a: 0.35, ..look.accent },
            });
        body = body.push(container(field).height(28)).push(space().height(4));
    }
    if !selectable {
        body = body.push(container(small(m.t.picks_itself).color(look.fg2)).padding([4, 8]).height(26));
    }
    let height = (above(group) + list_height(shown.len()) + 2.0 * FRAME).min(HIGHEST);
    body = body.push(crate::ui::pace::paced(
        scrollable(list)
            .id(LIST)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(0).scroller_width(0),
            ))
            .height(height - above(group) - 2.0 * FRAME),
    ));
    let surface = container(body).width(WIDTH).height(height).style(move |_| container::Style {
        border: iced::border::rounded(14).width(1).color(look.line_strong),
        ..Default::default()
    });
    let surface = crate::ui::frost::frosted(look, 14.0, surface);
    let at = fit(m, menu.at, WIDTH, height);
    // A press outside closes the menu.
    stack![
        mouse_area(space().width(Length::Fill).height(Length::Fill)).on_press(Action::CloseMenu),
        pin(opaque(surface)).x(at.x).y(at.y)
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Point;

    // Guards against a menu that runs out of the window near its edges, and one that covers the sidebar.
    #[test]
    fn the_menu_stays_inside_the_page() {
        let m = crate::sample::home(true);
        let corner = fit(&m, Point::new(1170.0, 750.0), 300.0, 228.0);
        assert_eq!(corner, Point::new(1180.0 - 8.0 - 300.0, 760.0 - 8.0 - 228.0));
        assert_eq!(fit(&m, Point::new(226.0, 10.0), 300.0, 228.0), Point::new(232.0, 30.0));
        assert_eq!(fit(&m, Point::new(400.0, 300.0), 300.0, 228.0), Point::new(400.0, 300.0));
    }
}
