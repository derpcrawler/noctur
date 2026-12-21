//! Proxy Groups: a row for each group, which opens to the group's servers, and the settings of the page.

use crate::ui::glass::Under;
use iced::font::Weight;
use iced::widget::{column, container, row, scrollable, space, stack, text_input};
use iced::{Alignment, Color, Length, Padding};
use noctur_core::api::{Group, Member};
use noctur_core::settings::core::Mode;

use super::form::{dialog, ruled, setting, text_field};
use super::{View, delay_color, group_picture, header, icon_button, scroll_bar};
use crate::model::{Action, Delay, GroupFields, Lines, Model, Order, ViewChange};
use crate::ui::glass::card;
use crate::ui::icon::{Icon, icon};
use crate::ui::look::{Pill, rgb};
use crate::ui::press::press;
use crate::ui::switch::switch;
use crate::ui::text::{ONEST, label};

/// The list's name for iced, to scroll it.
pub const LIST: &str = "proxy groups";

/// The row of a group, and the space between two rows.
const CARD: f32 = 48.0;
const GAP: f32 = 6.0;
/// Inside an open group: above, between and below the servers, and beside them.
const TRAY_TOP: f32 = 12.0;
const TILE: f32 = 46.0;
const TILE_GAP: f32 = 8.0;
const TRAY_BOTTOM: f32 = 12.0;
const TRAY_SIDE: f32 = 12.0;
/// An open group is further from the next row than a closed one.
const AFTER_TRAY: f32 = 6.0;
/// The line between an open group's row and its servers.
const RULE: f32 = 1.0;
const SIDE: f32 = 22.0;
/// The amber of a server pinned in an automatic group, as in 1.5.
const PINNED: u32 = 0xf59e0b;

pub fn page(m: &Model) -> View<'_> {
    let all_open =
        !m.groups.is_empty() && m.groups.iter().all(|group| m.open_groups.contains(&group.proxy.name));
    let buttons = vec![
        icon_button(
            m,
            if all_open { Icon::Collapse } else { Icon::Expand },
            false,
            Some(Action::ToggleAllGroups),
            if all_open { m.t.collapse_all } else { m.t.expand_all },
        ),
        icon_button(m, Icon::Sliders, false, Some(Action::OpenGroupSettings), m.t.group_settings),
    ];
    let top = header(m, m.t.proxy_groups, buttons);
    if m.mode == Mode::Direct {
        return column![top, direct(m)].into();
    }
    if m.groups.is_empty() {
        return column![top, super::nothing(m, m.t.no_groups, m.t.groups_hint)].into();
    }
    let list = column(m.groups.iter().map(|group| block(m, group))).spacing(GAP).padding(Padding {
        top: super::HEADER,
        right: SIDE,
        bottom: 8.0,
        left: SIDE,
    });
    let look = m.look;
    let list = scrollable(list)
        .id(LIST)
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))
        .style(move |_, status| scroll_bar(look.fg, status))
        .height(Length::Fill);
    super::under_top(m, top, super::HEADER - super::ROOM, list)
}

/// In direct mode no group is used.
fn direct(m: &Model) -> View<'_> {
    let look = m.look;
    let back = press(look, label(m.t.back_to_rule).medium().size(13.0, 18.0))
        .glass()
        .on(crate::ui::glass::PAGE)
        .ink(look.fg, look.fg)
        .height(32)
        .padding([0, 16])
        .on_press(Action::ChangeMode(Mode::Rule))
        .into();
    let words =
        super::empty_words(m, Some(Icon::Straight), m.t.direct_mode, m.t.direct_mode_text, Some(back));
    super::centred(words)
}

/// The servers an open group shows: those the search leaves, in the chosen order.
pub fn shown<'a>(m: &Model, group: &'a Group) -> Vec<&'a Member> {
    let search = m.searches.get(&group.proxy.name).map(|search| search.to_lowercase()).unwrap_or_default();
    let mut members: Vec<&Member> =
        group.members.iter().filter(|member| member.proxy.name.to_lowercase().contains(&search)).collect();
    match m.view.order {
        Order::Default => {}
        // As in 1.5: untested first, then the fastest, timeouts last.
        Order::Delay => members.sort_by_key(|member| match m.measured(member) {
            Delay::None | Delay::Direct => (0, 0),
            Delay::Of(ms) => (1, ms),
            Delay::Timeout => (2, 0),
        }),
        Order::Name => members.sort_by_key(|member| member.proxy.name.to_lowercase()),
    }
    members
}

/// The height of an open group's servers below its row.
fn tray_height(rows: usize) -> f32 {
    RULE + TRAY_TOP + rows as f32 * (TILE + TILE_GAP) - TILE_GAP + TRAY_BOTTOM + AFTER_TRAY
}

/// How far the list is scrolled to have the server `member` of `group` at the top, its group open.
pub fn offset(m: &Model, group: &str, member: &str) -> f32 {
    let columns = m.view.columns_for(m.size.width);
    let mut y = 0.0;
    for shown_group in &m.groups {
        let members = shown(m, shown_group);
        if shown_group.proxy.name == group {
            let at = members.iter().position(|shown| shown.proxy.name == member).unwrap_or(0);
            return y + CARD + RULE + TRAY_TOP + (at / columns) as f32 * (TILE + TILE_GAP);
        }
        y += CARD + GAP;
        if m.open_groups.contains(&shown_group.proxy.name) {
            y += tray_height(members.len().div_ceil(columns));
        }
    }
    0.0
}

fn block<'a>(m: &'a Model, group: &'a Group) -> View<'a> {
    let name = &group.proxy.name;
    let row = card(m.look, &m.clock, group_row(m, group)).on_press({
        let name = name.clone();
        move |_| Action::ToggleGroup(name.clone())
    });
    let row = container(row).height(CARD);
    if !m.open_groups.contains(name) {
        return row.into();
    }
    // Open, the row and its servers are one glass card, with a line between them.
    let look = m.look;
    let head = press(look, group_row(m, group))
        .width(Length::Fill)
        .tint(0.03)
        .radius(14.0)
        .on_press(Action::ToggleGroup(name.clone()));
    let divider =
        container(container(space().height(RULE)).width(Length::Fill).style(move |_| look.line.into()))
            .padding([0, 12]);
    let open = card(look, &m.clock, column![head, divider, tray(m, group)]);
    container(open).padding(Padding::ZERO.bottom(AFTER_TRAY)).into()
}

fn group_row<'a>(m: &'a Model, group: &'a Group) -> View<'a> {
    let look = m.look;
    let name = &group.proxy.name;
    let open = m.open_groups.contains(name);
    let title = label(name).weight(Weight::Semibold).size(14.0, 17.5).color(look.fg);
    let now = label(&group.proxy.now).size(12.0, 15.0).color(look.fg2);
    let words: View = match m.view.group_lines {
        Lines::Double => column![title, now].spacing(2).into(),
        Lines::Single => row![title, now].spacing(8).align_y(Alignment::Center).into(),
        Lines::Hidden => title.into(),
    };
    let mut line =
        row![group_picture(m, group, 30.0, true), space().width(12), container(words).width(Length::Fill)]
            .align_y(Alignment::Center);
    // Search and locate act on what an open group shows; a closed one has only its test.
    if open {
        let search: View = match m.searches.get(name) {
            Some(search) => search_field(m, name, search),
            None => icon_button(
                m,
                Icon::Search,
                false,
                Some(Action::SearchGroup(name.clone(), Some(String::new()))),
                m.t.search,
            ),
        };
        line = line.push(search).push(icon_button(
            m,
            Icon::Locate,
            false,
            Some(Action::LocateServer(name.clone())),
            m.t.locate,
        ));
    }
    let testing = m.testing_groups.contains(name);
    let test = (!testing).then(|| Action::TestServers(name.clone()));
    let chevron = if open { Icon::ChevronUp } else { Icon::ChevronDown };
    line = line
        .push(icon_button(
            m,
            if testing { Icon::Spinner } else { Icon::Gauge },
            testing,
            test,
            m.t.delay_test,
        ))
        .push(container(icon(chevron, 20.0).color(look.fg)).padding(Padding::ZERO.left(4)));
    container(line).padding([0, 12]).center_y(CARD).into()
}

fn search_field<'a>(m: &Model, group: &str, search: &str) -> View<'a> {
    let look = m.look;
    let changes = {
        let group = group.to_owned();
        move |text| Action::SearchGroup(group.clone(), Some(text))
    };
    let field = text_input(m.t.search_servers, search)
        .id(field_id(group))
        .on_input(changes)
        .font(ONEST)
        .size(13)
        .padding(iced::Padding { top: 4.0, right: 28.0, bottom: 4.0, left: 8.0 })
        .width(180)
        .style(move |_, status| text_input::Style {
            background: look.field.into(),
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
    let close = press(look, icon(Icon::Close, 14.0))
        .width(24)
        .height(24)
        .radius(6.0)
        .ink(look.fg3, look.fg)
        .on_press(Action::SearchGroup(group.to_owned(), None));
    stack![field, container(close).align_right(180).center_y(28).padding(Padding::ZERO.right(2))].into()
}

/// The id of a group's search field, to give it the focus.
pub fn field_id(group: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("search {group}"))
}

/// The servers of an open group, under its row on the group's card.
fn tray<'a>(m: &'a Model, group: &'a Group) -> View<'a> {
    let columns = m.view.columns_for(m.size.width);
    let members = shown(m, group);
    let mut grid = column![].spacing(TILE_GAP);
    for line in members.chunks(columns) {
        let mut tiles = row![].spacing(TILE_GAP);
        for member in line {
            tiles = tiles.push(tile(m, group, member));
        }
        for _ in line.len()..columns {
            tiles = tiles.push(space().width(Length::Fill));
        }
        grid = grid.push(tiles);
    }
    container(grid)
        .padding(Padding { top: TRAY_TOP, right: TRAY_SIDE, bottom: TRAY_BOTTOM, left: TRAY_SIDE })
        .width(Length::Fill)
        .into()
}

fn tile<'a>(m: &'a Model, group: &'a Group, member: &'a Member) -> View<'a> {
    let look = m.look;
    let server = &member.proxy.name;
    let chosen = group.proxy.now == *server;
    let pinned = !group.proxy.fixed.is_empty() && group.proxy.fixed == *server;
    let kind = member.description.as_deref().unwrap_or(&member.proxy.kind);
    let title = label(server.as_str()).size(13.0, 18.0).color(look.fg);
    let title = if chosen { title.medium() } else { title };
    let words: View = match m.view.server_lines {
        Lines::Double => column![title, label(kind).size(11.0, 14.0).color(look.fg2)].into(),
        Lines::Single => row![title, label(kind).size(12.0, 16.0).color(look.fg2)]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        Lines::Hidden => title.into(),
    };
    let mut line = row![container(words).width(Length::Fill)].spacing(2).align_y(Alignment::Center);
    if pinned {
        let amber = rgb(PINNED);
        let unpin = press(look, icon(Icon::Pin, 12.0))
            .width(24)
            .height(24)
            .radius(6.0)
            .ink(Color { a: 0.6, ..amber }, amber)
            .on_press(Action::Unpin(group.proxy.name.clone()));
        line = line.push(unpin);
    }
    line = line.push(test_button(m, group, member));
    let choose = Action::Choose { group: group.proxy.name.clone(), member: server.clone() };
    let content = container(line).padding([0, 12]).center_y(TILE).width(Length::Fill);
    // The server in use is glass resting on the card, as a chosen segment is; a pinned one keeps its amber.
    if chosen && !pinned {
        // On Plain's light page the segment's white is the card's own colour, so there it takes a little
        // of the accent to stand apart.
        let pill = if look.flat() && !look.dark {
            let towards = |white: f32, accent: f32| white + (accent - white) * 0.16;
            let accent = look.accent;
            let tint = Color {
                r: towards(1.0, accent.r),
                g: towards(1.0, accent.g),
                b: towards(1.0, accent.b),
                a: look.segment.tint.a,
            };
            Pill { tint, ..look.segment }
        } else {
            look.segment
        };
        return press(look, content)
            .still(pill)
            .width(Length::Fill)
            .height(TILE)
            .radius(10.0)
            .on_press(choose)
            .into();
    }
    // The others lie in the card: dark pockets in dark, a soft recess in light.
    let (fill, edge) = if pinned {
        let amber = rgb(PINNED);
        (Color { a: 0.08, ..amber }, Color { a: 0.4, ..amber })
    } else if look.dark {
        (Color { a: 0.22, ..Color::BLACK }, look.line)
    } else {
        (look.groove, look.line)
    };
    let press =
        press(look, content).width(Length::Fill).height(TILE).radius(10.0).tint(0.05).on_press(choose);
    container(press)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: iced::border::rounded(10).width(1).color(edge),
            ..Default::default()
        })
        .into()
}

/// The delay as a button that tests the server again; the word Direct for a route without a server.
fn test_button<'a>(m: &Model, group: &Group, member: &Member) -> View<'a> {
    let look = m.look;
    let delay = m.measured(member);
    if delay == Delay::Direct {
        return container(label(m.t.direct).size(12.0, 16.0).color(look.fg2)).padding([0, 6]).into();
    }
    let waiting = m.waiting.contains(&member.proxy.name);
    let shown: View = match delay {
        _ if waiting => icon(Icon::Spinner, 12.0).spinning(true).into(),
        Delay::Of(ms) => label(ms.to_string()).medium().size(12.0, 16.0).color(delay_color(look, ms)).into(),
        Delay::Timeout => icon(Icon::Failed, 14.0).color(look.bad).into(),
        Delay::None | Delay::Direct => icon(Icon::Gauge, 14.0).color(look.accent).into(),
    };
    let test = Action::TestServer { group: group.proxy.name.clone(), server: member.proxy.name.clone() };
    press(look, container(shown).center_x(Length::Fill))
        .width(32)
        .height(28)
        .radius(6.0)
        .on_press_maybe((!waiting).then_some(test))
        .into()
}

fn pick_lines(at: usize) -> Lines {
    [Lines::Hidden, Lines::Single, Lines::Double][at.min(2)]
}

/// The settings of Proxy Groups.
pub fn settings<'a>(m: &'a Model, fields: &'a GroupFields) -> View<'a> {
    let (look, t, view) = (m.look, m.t, &m.view);
    let change = |change: ViewChange| Action::ChangeView(change);
    let choice = |options: Vec<&'a str>, chosen: usize, pick: fn(usize) -> ViewChange| -> View<'a> {
        super::segmented_in_dialog(m, options, Some(chosen), move |at| change(pick(at)))
    };
    let lines = |lines: Lines| match lines {
        Lines::Hidden => 0,
        Lines::Single => 1,
        Lines::Double => 2,
    };
    let line_names = vec![t.lines_hidden, t.lines_single, t.lines_double];
    let toggle = |on: bool, pick: fn(bool) -> ViewChange| -> View<'a> {
        switch(look, on, look.accent, false, Some(move |on| change(pick(on))))
            .on(Under::Solid(look.menu))
            .into()
    };
    let rows = vec![
        setting(
            m,
            t.columns,
            choice(vec![t.columns_auto, "1", "2", "3", "4"], view.columns.map_or(0, usize::from), |at| {
                ViewChange::Columns((at > 0).then_some(at as u8))
            }),
        ),
        setting(
            m,
            t.sort,
            choice(vec![t.sort_default, t.sort_delay, t.sort_name], view.order as usize, |at| {
                ViewChange::Order([Order::Default, Order::Delay, Order::Name][at.min(2)])
            }),
        ),
        setting(
            m,
            t.group_details,
            choice(line_names.clone(), lines(view.group_lines), |at| ViewChange::GroupLines(pick_lines(at))),
        ),
        setting(
            m,
            t.server_details,
            choice(line_names, lines(view.server_lines), |at| ViewChange::ServerLines(pick_lines(at))),
        ),
        setting(m, t.close_on_switch, toggle(view.close_on_switch, ViewChange::CloseOnSwitch)),
        setting(m, t.expand_groups, toggle(view.expand, ViewChange::Expand)),
        setting(
            m,
            t.test_url,
            text_field(
                m,
                t.test_url_default,
                &fields.url,
                Some(|text| Action::ChangeView(ViewChange::Url(text))),
                None,
                false,
                32.0,
            ),
        ),
        setting(
            m,
            t.tests_at_once,
            text_field(
                m,
                t.tests_at_once_default,
                &fields.at_once,
                Some(|text| Action::ChangeView(ViewChange::AtOnce(text))),
                Some(160.0),
                false,
                32.0,
            ),
        ),
        setting(
            m,
            t.test_timeout,
            text_field(
                m,
                t.test_timeout_default,
                &fields.timeout,
                Some(|text| Action::ChangeView(ViewChange::Timeout(text))),
                Some(160.0),
                false,
                32.0,
            ),
        ),
    ];
    let close = super::editor::secondary_button(m, t.close, Action::CloseGroupSettings);
    let body = column![
        label(t.group_settings).weight(Weight::Semibold).size(18.0, 24.0).color(look.fg),
        ruled(m, rows),
        row![space().width(Length::Fill), close],
    ]
    .spacing(12);
    dialog(m, 640.0, body, Action::CloseGroupSettings)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against Locate scrolling to the wrong place when groups above it are open.
    #[test]
    fn locate_counts_the_open_groups_above() {
        let mut m = crate::sample::home(true);
        m.size.width = 1180.0;
        let second = m.groups[1].proxy.name.clone();
        let last = m.groups[1].members.last().map(|member| member.proxy.name.clone()).unwrap_or_default();
        assert_eq!(offset(&m, &second, &last), CARD + GAP + CARD + RULE + TRAY_TOP + (TILE + TILE_GAP));
        let first = m.groups[0].proxy.name.clone();
        m.open_groups.insert(first);
        // Seven servers in three columns: three rows.
        let rows = m.groups[0].members.len().div_ceil(3);
        assert_eq!(rows, 3);
        let expected = CARD + GAP + tray_height(rows) + CARD + RULE + TRAY_TOP + (TILE + TILE_GAP);
        assert_eq!(offset(&m, &second, &last), expected);
    }
}
