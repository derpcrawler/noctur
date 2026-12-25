//! Home: the plan, the connection, the address and traffic tiles, and the proxy groups.

use iced::font::Weight;
use iced::widget::{column, container, image, row, scrollable, space, svg};
use iced::{Alignment, Color, Length, Padding};
use noctur_core::api::Group;
use noctur_core::profile::ProfileItem;
use noctur_core::settings::core::Mode;

use super::{
    SIDEBAR, View, delay, details, group_picture, link, scroll_bar, small, surface, update_button, usage,
};
use crate::format;
use crate::lang::fill;
use crate::model::{Action, AddressTile, Busy, Delay, Model, Side, UpdateLine, UpdatePhase, route, selected};
use crate::pictures::{Picture, moon};
use crate::ui::glass::{Glass, PAGE, Under, card, scroll_edge};
use crate::ui::graph::graph;
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::text::{Face, label};

/// The space between the cards, and beside them.
const GAP: f32 = 12.0;
const SIDE: f32 = 22.0;
/// The narrowest group tile.
const TILE: f32 = 176.0;
/// From this many days before its end on, the plan asks for a renewal.
const RENEWAL_DAYS: i64 = 3;
const DAY: i64 = 24 * 3600;

pub fn page(m: &Model) -> View<'_> {
    if !m.ready {
        return space().into();
    }
    // Below the strip at the top that moves the window.
    let below_strip = |page| column![space().height(super::strip(m)), page].into();
    if !m.has_profiles {
        return below_strip(empty(m));
    }
    // Settings, Appearance: the minimal Home, and the groups as a list beside the top apps.
    if m.app.0.str("homeLayout") == Some("minimal") {
        return below_strip(minimal(m));
    }
    // The list scrolls under the strip at the top that moves the window.
    let top = super::strip(m);
    let mut body =
        column![].spacing(GAP).padding(Padding { top: top + 10.0, right: SIDE, bottom: 24.0, left: SIDE });
    if let Some(profile) = &m.profile {
        body = body.push(plan(m, profile));
    }
    if let Some(line) = &m.update {
        body = body.push(update_line(m, line));
    }
    body = body.push(status(m));
    if let Some(tiles) = tiles(m) {
        body = body.push(tiles);
    }
    if !m.groups.is_empty() {
        body = body.push(if m.app.0.str("homeGroups") == Some("list") { list(m) } else { groups(m) });
    }
    let look = m.look;
    let list = scrollable(body)
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))
        .style(move |_, status| scroll_bar(look.fg, status))
        .on_scroll(|_| Action::Scrolled)
        .height(Length::Fill);
    scroll_edge(look, &m.clock, top, list).into()
}

fn empty(m: &Model) -> View<'_> {
    let words = super::empty_words(
        m,
        Some(Icon::WifiOff),
        m.t.no_profiles,
        m.t.no_profiles_hint,
        Some(add_profile(m)),
    );
    container(words).center(Length::Fill).into()
}

/// Add Profile, the way on from a page without profiles.
pub(super) fn add_profile(m: &Model) -> View<'_> {
    let add = row![icon(Icon::CirclePlus, 16.0), label(m.t.add_profile).weight(Weight::Semibold)]
        .spacing(7)
        .align_y(Alignment::Center);
    press(m.look, add).primary().height(28).padding([0, 12]).on_press(Action::AddProfile).into()
}

// The plan.

fn plan<'a>(m: &'a Model, profile: &'a ProfileItem) -> View<'a> {
    let look = m.look;
    let mut name = row![label(&profile.name).medium().size(16.0, 24.0).color(look.fg)]
        .spacing(8)
        .height(28)
        .align_y(Alignment::Center);
    if profile.is_remote() {
        let busy = m.updating.contains(&profile.id);
        name = name.push(update_button(m, busy, Action::UpdateProfile, Under::Pane(look.card)));
    }
    let mut words = column![name];
    if let Some(announcement) = &profile.announce {
        words = words.push(container(small(announcement).color(look.fg2).wrapped()).width(Length::Fill));
    }
    words = words.push(details(m, profile, 16.0));

    let logo = profile.logo.as_ref().and_then(|logo| m.pictures.get(logo));
    let logo: View = match logo {
        Some(Picture::Raster(logo)) => image(logo.clone()).width(40).height(40).into(),
        Some(Picture::Vector(logo)) => svg(logo.clone()).width(40).height(40).into(),
        None => image(moon(look.dark)).width(40).height(40).into(),
    };
    let mut top = row![logo, space().width(16), words.width(Length::Fill)].align_y(Alignment::Center);

    let info = profile.user_info;
    let (total, used, ends) = info.map_or((0, 0, 0), |info| {
        let used = info.upload.unwrap_or(0) + info.download.unwrap_or(0);
        (info.total.unwrap_or(0), used, info.expire.unwrap_or(0))
    });
    let left_seconds = ends - m.now / 1000;
    let days = left_seconds.max(0) / DAY;
    let mut body = column![].spacing(8).padding([13, 17]);
    if ends > 0 && days <= RENEWAL_DAYS {
        return card(look, &m.clock, body.push(top).push(renewal(m, profile, ends, days))).into();
    }
    if info.is_some() {
        let share = if total > 0 { (used as f32 / total as f32).min(1.0) } else { 0.0 };
        let value = |text: String| label(text).medium().face(Face::Fixed).size(16.0, 24.0).color(look.fg);
        let left: View = if total > 0 {
            let percent = format!("{:.0}%", (1.0 - share) * 100.0);
            row![
                value(format::plan((total - used).max(0))),
                label(percent).face(Face::Fixed).size(16.0, 24.0).color(look.fg2)
            ]
            .spacing(8)
            .into()
        } else {
            value("∞".into()).into()
        };
        let stat = |title: String, value: View<'a>| {
            column![small(title).color(look.fg2), space().width(112).height(2), value]
        };
        let (title, end) = if ends > 0 {
            (m.t.days_left(days), m.t.date(ends))
        } else {
            (m.t.plan.to_owned(), "∞".into())
        };
        let numbers = row![stat(m.t.traffic_left.into(), left), stat(title, value(end).into())].spacing(24);
        // Beside the name, or below it where that leaves the name too little room.
        body = if m.size.width - SIDEBAR - 2.0 * SIDE < 640.0 {
            body.push(top).push(numbers)
        } else {
            top = top.push(space().width(24)).push(numbers);
            body.push(top)
        };
        if total > 0 {
            let words = fill(m.t.used, &[&format::plan(used), &format::plan(total)]);
            body = body.push(usage(m, share)).push(small(words).color(look.fg2));
        }
    } else {
        body = body.push(top);
    }
    card(look, &m.clock, body).into()
}

/// In place of the numbers when the plan ends soon.
fn renewal<'a>(m: &'a Model, profile: &'a ProfileItem, ends: i64, days: i64) -> View<'a> {
    let look = m.look;
    let over = ends * 1000 <= m.now;
    let title = if over {
        m.t.ended.to_owned()
    } else if days == 0 {
        m.t.ends_today.to_owned()
    } else {
        m.t.ends_in(days)
    };
    let hint = if over { m.t.renew_now.to_owned() } else { fill(m.t.renew_before, &[&m.t.date(ends)]) };
    let sign = surface(
        container(icon(Icon::Calendar, 20.0).color(look.bad)).center(40),
        Color { a: 0.15, ..look.bad },
        12.0,
    );
    let words = column![
        label(title).weight(Weight::Semibold).color(look.bad),
        small(hint).color(look.fg2).width(Length::Fill).wrapped()
    ]
    .spacing(2)
    .width(Length::Fill);
    let mut line = row![sign, words].spacing(14).align_y(Alignment::Center);
    let action = match (&profile.home, &profile.home_name, &profile.support_url) {
        (Some(page), Some(name), _) => Some((page, name.as_str())),
        (_, _, Some(page)) => Some((page, m.t.renew)),
        _ => None,
    };
    if let Some((page, name)) = action {
        let content = row![icon(Icon::Card, 16.0), label(name).weight(Weight::Semibold)]
            .spacing(8)
            .align_y(Alignment::Center);
        line = line.push(
            press(look, content)
                .primary()
                .height(28)
                .padding([0, 14])
                .on_press(Action::OpenLink(page.clone())),
        );
    }
    line.into()
}

// The connection.

fn status(m: &Model) -> View<'_> {
    let look = m.look;
    let (state, connects) = match m.busy {
        Some(Busy::Connecting) => (m.t.connecting, true),
        Some(Busy::Disconnecting) => (m.t.disconnecting, false),
        None if m.connected => (m.t.connected, false),
        None => (m.t.disconnected, true),
    };
    let dot = surface(space().width(8).height(8), if m.live() { look.dot_on } else { look.fg3 }, 4.0);
    let mut title = row![dot, label(state).medium().size(24.0, 32.0).color(look.fg)]
        .spacing(8)
        .align_y(Alignment::Center);
    if let (true, Some(since)) = (m.live(), m.since) {
        let time = label(format::clock((m.now - since) / 1000)).face(Face::Fixed).size(13.0, 28.0);
        // A little lower than the middle: level with the small letters of the state.
        title =
            title.push(container(time.color(look.loose).shadowed(look.dark)).padding(Padding::ZERO.top(3)));
    }
    let button = connect(m, connects, 128.0, 36.0, 13.0);
    // The route starts 6 px further left than the title, where its surface begins.
    let words =
        column![container(title).padding(Padding::ZERO.left(6)).height(32), way(m)].width(Length::Fill);
    // The button ends where the cards do, as Test All below it.
    row![words, button]
        .spacing(16)
        .align_y(Alignment::Center)
        .padding(Padding { top: 4.0, right: 0.0, bottom: 4.0, left: 11.0 })
        .height(64)
        .into()
}

/// Connect or Disconnect, with a spinner while it works.
fn connect(m: &Model, connects: bool, width: f32, height: f32, size: f32) -> View<'_> {
    let look = m.look;
    let words = label(if connects { m.t.connect } else { m.t.disconnect })
        .weight(if connects { Weight::Semibold } else { Weight::Medium })
        .size(size, size * 1.5);
    let button = row![]
        .spacing(8)
        .align_y(Alignment::Center)
        .push(m.busy.map(|_| icon(Icon::Spinner, 16.0).spinning(true)))
        .push(words);
    let button = press(look, button).width(width).height(height).padding([0, 14]);
    let button = if connects { button.primary() } else { button.glass().ink(look.fg, look.fg) };
    let button = button.on(crate::ui::glass::PAGE);
    button.on_press_maybe(m.can_toggle().then_some(Action::Connect(!m.connected))).into()
}

/// The minimal Home: the plan on top, the connection in the middle with its button, and the address
/// and Traffic tiles at the bottom. Without the Traffic tile a line of live speeds and the method stays
/// under the button.
fn minimal(m: &Model) -> View<'_> {
    let look = m.look;
    let mut top = column![].spacing(16);
    if let Some(profile) = &m.profile {
        top = top.push(plan(m, profile));
    }
    if let Some(line) = &m.update {
        top = top.push(update_line(m, line));
    }
    let (state, connects) = match m.busy {
        Some(Busy::Connecting) => (m.t.connecting, true),
        Some(Busy::Disconnecting) => (m.t.disconnecting, false),
        None if m.connected => (m.t.connected, false),
        None => (m.t.disconnected, true),
    };
    let dot = surface(space().width(12).height(12), if m.live() { look.dot_on } else { look.fg3 }, 6.0);
    let state = row![dot, label(state).medium().size(40.0, 48.0).color(look.fg)]
        .spacing(12)
        .align_y(Alignment::Center);
    // The same height with the time or without it, so nothing below moves.
    let time: View = match (m.live(), m.since) {
        // As Home's own time, with a shadow in the dark theme to read over the bright background.
        (true, Some(since)) => label(format::clock((m.now - since) / 1000))
            .face(Face::Fixed)
            .size(15.0, 22.0)
            .color(look.loose)
            .shadowed(look.dark)
            .into(),
        _ => space().height(22).into(),
    };
    let mut main = column![state, space().height(8), time, space().height(12), way(m), space().height(24)]
        .push(connect(m, connects, 160.0, 40.0, 14.0))
        .align_x(Alignment::Center);
    let shows_traffic = m.app.0.bool("homeTraffic") != Some(false);
    if !shows_traffic {
        let (down, up) = if m.live() { (m.traffic.down, m.traffic.up) } else { (0, 0) };
        let speed = |arrow, color, bytes| {
            row![
                label(arrow).weight(Weight::Semibold).size(15.0, 22.5).color(color).shadowed(look.dark),
                label(format::speed(bytes))
                    .face(Face::Fixed)
                    .size(15.0, 22.5)
                    .color(look.loose)
                    .shadowed(look.dark)
                    .width(format::SPEED_15)
            ]
            .spacing(4)
        };
        let method = if m.method == noctur_core::settings::app::Method::Tun { m.t.tun } else { m.t.proxy };
        let line = container(space().width(1).height(22)).style(move |_| look.line.into());
        main = main.push(space().height(22)).push(
            row![
                // The accent's blue would vanish into the dark theme's bright background.
                speed("↓", if look.dark { look.accent_text } else { look.accent }, down),
                speed("↑", look.accent_text, up),
                line,
                label(method).size(15.0, 22.5).color(look.loose).shadowed(look.dark)
            ]
            .spacing(18)
            .align_y(Alignment::Center),
        );
    }
    let mut page = column![top, container(main).center(Length::Fill)]
        .spacing(16)
        .height(Length::Fill)
        .padding(Padding { top: 10.0, right: SIDE, bottom: 16.0, left: SIDE });
    if let Some(tiles) = tiles(m) {
        page = page.push(tiles);
    }
    page.into()
}

/// The line under the state: the group in between, the server in use, its protocol and its delay.
fn way(m: &Model) -> View<'_> {
    let look = m.look;
    let Some((group, route)) = m.groups.first().and_then(|group| Some((group, route(group)?))) else {
        let ready = label(m.t.ready).size(13.0, 20.0).color(look.loose).shadowed(look.dark);
        return container(ready).padding([2, 6]).into();
    };
    let mut names = match route.through {
        Some(through) => label(through).color(look.loose).then(": ", Weight::Normal, look.loose).then(
            route.server.name.as_str(),
            Weight::Medium,
            look.loose_strong,
        ),
        None => label(route.server.name.as_str()).medium().color(look.loose_strong),
    };
    let shown = m.group_delay(group);
    if let Some(protocol) = route.protocol() {
        names = names.then(format!(" · {protocol}"), Weight::Normal, look.loose);
    }
    if shown != Delay::None {
        names = names.then(" ·", Weight::Normal, look.loose);
    }
    let line = row![
        names.size(13.0, 20.0).shadowed(look.dark),
        delay(m, shown, 20.0, 1.0),
        icon(Icon::ChevronDown, 14.0).color(look.fg2)
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let name = group.proxy.name.clone();
    press(look, line)
        .height(24)
        .padding([2, 6])
        .tint(0.06)
        .on_press_at(move |at| Action::OpenMenu { group: name.clone(), at })
        .into()
}

// The tiles.

const TILE_HEIGHT: f32 = 132.0;

fn tiles(m: &Model) -> Option<View<'_>> {
    // Settings, Appearance can leave out the Traffic tile.
    let shows_traffic = m.app.0.bool("homeTraffic") != Some(false);
    let traffic = traffic(m);
    let addresses: View = match m.addresses_allowed {
        Some(false) => return shows_traffic.then(|| traffic.into()),
        None => question(m).into(),
        Some(true) => {
            let t = m.t;
            let global = m.mode == Mode::Global;
            let direct = if global {
                address(m, Side::Direct, None, ("", t.not_in_global), false)
            } else {
                address(m, Side::Direct, m.direct.info.as_ref(), note(m, &m.direct), true)
            };
            let proxied = if m.live() {
                address(m, Side::Proxied, m.proxied.info.as_ref(), note(m, &m.proxied), true)
            } else {
                address(m, Side::Proxied, None, ("", t.while_connected), false)
            };
            row![direct, proxied].spacing(GAP).into()
        }
    };
    if !shows_traffic {
        return Some(addresses);
    }
    // As wide as two tiles and the gap between them.
    Some(if m.size.width > 900.0 {
        let third = (m.size.width - SIDEBAR - 2.0 * SIDE - 2.0 * GAP) / 3.0;
        row![container(addresses).width(2.0 * third + GAP), traffic].spacing(GAP).into()
    } else {
        column![addresses, traffic].spacing(GAP).into()
    })
}

/// What stands in a tile without an address: a line in its place and one below.
fn note(m: &Model, tile: &AddressTile) -> (&'static str, &'static str) {
    if tile.failed && !tile.busy { (m.t.could_not_check, m.t.check_again) } else { (m.t.checking, "") }
}

fn head<'a>(m: &Model, sign: Icon, title: &'a str, end: Option<View<'a>>) -> View<'a> {
    row![icon(sign, 18.0).color(m.look.accent), label(title).medium().color(m.look.fg).width(Length::Fill)]
        .push(end)
        .spacing(8)
        .align_y(Alignment::Center)
        .height(24)
        .into()
}

fn tile<'a>(m: &Model, content: impl Into<View<'a>>) -> Glass<'a, Action> {
    let content = container(content).padding(Padding { top: 11.0, right: 15.0, bottom: 11.0, left: 15.0 });
    card(m.look, &m.clock, content.width(Length::Fill).height(TILE_HEIGHT))
}

fn address<'a>(
    m: &'a Model,
    side: Side,
    info: Option<&'a noctur_core::address::AddressInfo>,
    note: (&'a str, &'a str),
    can_check: bool,
) -> View<'a> {
    let look = m.look;
    let (sign, title, state) = match side {
        Side::Direct => (Icon::Wifi, m.t.your_ip, &m.direct),
        Side::Proxied => (Icon::Globe, m.t.proxy_ip, &m.proxied),
    };
    let again = can_check.then(|| {
        press(look, icon(Icon::Refresh, 14.0).spinning(state.busy))
            .width(24)
            .height(24)
            .ink(look.fg3, look.fg)
            .on_press_maybe((!state.busy).then_some(Action::CheckAddress(side)))
            .into()
    });
    let copy = |text: &'a str, size: f32, line: f32, color: Color| {
        let text_label = label(text).face(Face::Mono).size(size, line);
        let text_label = if size > 12.0 { text_label.medium() } else { text_label };
        press(look, text_label)
            .tint(0.0)
            .ink(color, look.accent)
            .on_press(Action::Copy(side, text.to_owned()))
    };
    let (address, ipv6, provider, place): (View, View, View, View) = match info {
        Some(info) => (
            copy(&info.ip, 15.0, 20.0, if state.busy { look.fg3 } else { look.fg }).into(),
            match &info.ipv6 {
                Some(ipv6) => copy(ipv6, 11.0, 14.0, look.fg2).into(),
                None => space().height(14).into(),
            },
            small(if state.copied { m.t.copied } else { info.provider.as_deref().unwrap_or_default() })
                .color(look.fg)
                .width(Length::Fill)
                .into(),
            place(m, info),
        ),
        None => (
            // Without a word in the address's place the line below moves up into it.
            if note.0.is_empty() {
                space().into()
            } else {
                label(note.0).medium().size(15.0, 20.0).color(look.fg3).into()
            },
            space().height(14).into(),
            small(note.1).color(look.fg2).width(Length::Fill).into(),
            space().height(16).into(),
        ),
    };
    let content = column![
        head(m, sign, title, again),
        space().height(6),
        address,
        space().height(2),
        ipv6,
        space().height(4),
        provider,
        space().height(2),
        place
    ];
    tile(m, content).into()
}

/// "New York, US 🇺🇸". A long city ends in an ellipsis; the country and the flag stay whole.
fn place<'a>(m: &Model, info: &'a noctur_core::address::AddressInfo) -> View<'a> {
    let color = m.look.fg2;
    // Without the district some services add: "Newcastle upon Tyne (Jesmond)".
    let city = info.city.as_deref().unwrap_or_default();
    let city = match city.rfind('(') {
        Some(at) if city.ends_with(')') && !city[..at].trim().is_empty() => city[..at].trim(),
        _ => city,
    };
    let rest =
        [info.country.as_deref(), info.flag.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    if city.is_empty() || rest.is_empty() {
        return small(format!("{city}{rest}")).color(color).width(Length::Fill).into();
    }
    let rest = small(format!(", {rest}")).color(color);
    // The row asks its last part for its width first.
    row![container(small(city).color(color)).width(Length::Shrink), rest].into()
}

fn question(m: &Model) -> Glass<'_, Action> {
    let look = m.look;
    let button = |text, yes| {
        let button = press(look, label(text).medium()).height(28).padding([0, 14]);
        let button = if yes { button.primary() } else { button.glass().ink(look.fg, look.fg) };
        button.on_press(Action::ShowAddresses(yes))
    };
    let content = column![
        head(m, Icon::Globe, m.t.ask_title, None),
        space().height(6),
        small(m.t.ask_text).color(look.fg2).wrapped().width(Length::Fill),
        space().height(8),
        row![button(m.t.ask_yes, true), button(m.t.ask_no, false)].spacing(8),
    ];
    tile(m, content)
}

fn traffic(m: &Model) -> Glass<'_, Action> {
    let look = m.look;
    let pointed = m.pointed_speed.and_then(|i| Some((i, m.speeds.get(i)?)));
    let (down, up) = match pointed {
        Some((_, speed)) => (speed.down, speed.up),
        None if m.live() => (m.traffic.down, m.traffic.up),
        None => (0, 0),
    };
    // Each readout as wide as the widest speed, so the upload one keeps its place as the download one
    // changes its unit.
    let speed = |arrow, color, bytes| {
        row![
            label(arrow).medium().size(15.0, 20.0).color(color),
            label(format::speed(bytes))
                .medium()
                .face(Face::Fixed)
                .size(15.0, 20.0)
                .color(look.fg)
                .width(format::SPEED_15)
        ]
        .spacing(4)
    };
    let words = match pointed {
        Some((i, _)) => m.t.seconds_ago((m.speeds.len() - 1 - i) as i64),
        None => fill(m.t.this_session, &[&format::amount(m.traffic.down_total + m.traffic.up_total)]),
    };
    let content = column![
        head(m, Icon::UpDown, m.t.traffic, None),
        space().height(6),
        row![speed("↓", look.accent, down), speed("↑", look.accent_text, up)].spacing(12),
        space().height(2),
        small(words).color(look.fg2),
        space().height(8),
        graph(look, &m.speeds, m.newest_speed, Action::PointAtSpeed),
    ];
    tile(m, content)
}

// The groups.

/// Test All, off while disconnected: Home shows delays only while connected.
fn test_all<'a>(m: &Model, under: Under) -> View<'a> {
    link(m, m.t.test_all, None, m.testing_all, m.live().then_some(Action::TestAll), under)
}

fn groups(m: &Model) -> View<'_> {
    let look = m.look;
    let title = row![label(m.t.proxy_groups).medium().color(look.fg).width(Length::Fill), test_all(m, PAGE)]
        .align_y(Alignment::Center)
        .padding(Padding::ZERO.left(4))
        .height(24);
    let width = m.size.width - SIDEBAR - 2.0 * SIDE;
    let columns = (((width + GAP) / (TILE + GAP)).floor() as usize).max(1);
    let mut grid = column![].spacing(GAP);
    for line in m.groups.chunks(columns) {
        let mut tiles = row![].spacing(GAP);
        for group in line {
            tiles = tiles.push(group_tile(m, group));
        }
        for _ in line.len()..columns {
            tiles = tiles.push(space().width(Length::Fill));
        }
        grid = grid.push(tiles);
    }
    column![title, grid].spacing(8).into()
}

/// The groups as a list, with the apps that sent the most beside it, as tall as the list.
fn list(m: &Model) -> View<'_> {
    let look = m.look;
    let head = |title: &'static str, end: View<'static>| {
        row![label(title).medium().size(13.0, 19.5).color(look.fg).width(Length::Fill), end]
            .align_y(Alignment::Center)
            .height(40)
            .padding(Padding { top: 4.0, right: 8.0, bottom: 4.0, left: 16.0 })
    };
    let test = test_all(m, Under::Pane(look.card));
    let mut rows = column![].padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 4.0 });
    for group in &m.groups {
        rows = rows.push(group_line(m, group));
    }
    let limit = (m.groups.len() as f32 * 1.05).floor().clamp(4.0, 12.0) as usize;
    let top = top_apps(&m.live.active, limit);
    // Both as tall as the taller, as 1.5's grid stretches them: an app's row is 26 px with 12 between.
    let apps_height = 40.0 + 4.0 + (top.len().max(1) as f32 * 38.0 - 12.0) + 16.0;
    let height = (40.0 + m.groups.len() as f32 * ROW + 8.0).max(apps_height);
    let groups = card(look, &m.clock, column![head(m.t.proxy_groups, test), rows].height(height));

    let all = link(
        m,
        m.t.all_apps,
        None,
        false,
        Some(Action::Go(crate::model::Page::Connections)),
        Under::Pane(look.card),
    );
    let mut apps = column![].spacing(12).padding(Padding { top: 4.0, right: 16.0, bottom: 16.0, left: 16.0 });
    let most = top.first().map_or(1, |(_, bytes)| (*bytes).max(1));
    if top.is_empty() {
        apps = apps.push(label(m.t.no_connections_yet).size(13.0, 20.0).color(look.fg2));
    }
    for (i, (name, bytes)) in top.into_iter().enumerate() {
        let share = (bytes as f32 / most as f32).max(0.02);
        let bar = container(space().height(2)).width(Length::FillPortion((share * 1000.0) as u16)).style(
            move |_| container::Style {
                background: Some((if i == 0 { look.accent } else { look.fg3 }).into()),
                border: iced::border::rounded(2),
                ..Default::default()
            },
        );
        // A filler of no width would take the row's space from the bar.
        let rest = (share < 1.0)
            .then(|| space().width(Length::FillPortion(((1.0 - share) * 1000.0) as u16)).height(2));
        let track = container(row![bar].push(rest)).width(Length::Fill).style(move |_| container::Style {
            background: Some(Color { a: 0.08, ..look.fg }.into()),
            border: iced::border::rounded(2),
            ..Default::default()
        });
        let line = row![
            label(name).size(13.0, 20.0).color(look.fg).width(Length::Fill),
            label(format::plan(bytes as i64)).face(Face::Fixed).size(13.0, 20.0).color(look.fg2)
        ]
        .spacing(8);
        apps = apps.push(column![line, track].spacing(4));
    }
    let apps = card(look, &m.clock, column![head(m.t.top_apps, all), apps].height(height));
    if m.size.width <= 900.0 {
        return column![groups, apps].spacing(GAP).into();
    }
    // 1.5's columns: five parts to two.
    row![container(groups).width(Length::FillPortion(5)), container(apps).width(Length::FillPortion(2))]
        .spacing(GAP)
        .into()
}

/// A row of a group in the list: its picture, its name with the server in use, its delay.
const ROW: f32 = 41.0;

fn group_line<'a>(m: &'a Model, group: &'a Group) -> View<'a> {
    let look = m.look;
    let now = selected(group).map_or(group.proxy.now.as_str(), |member| member.proxy.name.as_str());
    let words = column![
        label(&group.proxy.name).medium().size(13.0, 18.0).color(look.fg),
        label(now).size(12.0, 15.0).color(look.fg2)
    ]
    .width(Length::Fill);
    let line = row![group_picture(m, group, 24.0, false), words, delay(m, m.group_delay(group), 18.0, 1.0)]
        .spacing(10)
        .align_y(Alignment::Center);
    let name = group.proxy.name.clone();
    press(look, line)
        .width(Length::Fill)
        .height(ROW)
        .padding([4, 12])
        .radius(8.0)
        .tint(0.06)
        .on_press_at(move |at| Action::OpenMenu { group: name.clone(), at })
        .into()
}

/// The apps with the most traffic over their open connections, most first: an app by its process, or
/// the host or address where the core names none, as 1.5 counts them.
pub fn top_apps(active: &[crate::connections::Entry], limit: usize) -> Vec<(String, u64)> {
    let mut by: Vec<(String, u64)> = Vec::new();
    for entry in active {
        let info = &entry.item.metadata;
        let name = [&info.process, &info.host, &info.destination_ip]
            .into_iter()
            .find(|text| !text.is_empty())
            .map_or("?", String::as_str);
        let bytes = entry.item.upload + entry.item.download;
        match by.iter_mut().find(|(known, _)| known == name) {
            Some((_, total)) => *total += bytes,
            None => by.push((name.to_owned(), bytes)),
        }
    }
    by.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    by.truncate(limit);
    by
}

fn group_tile<'a>(m: &'a Model, group: &'a Group) -> View<'a> {
    let look = m.look;
    let shown = m.group_delay(group);
    // The word of a timeout ends where the "ms" of the others does: its tint reaches further.
    let edge = if shown == Delay::Timeout { 9.0 } else { 15.0 };
    let content = column![
        row![group_picture(m, group, 24.0, false), space().width(Length::Fill), delay(m, shown, 18.0, 1.0)]
            .align_y(Alignment::Center)
            .height(24)
            .padding(Padding::ZERO.right(edge)),
        space().height(10),
        container(label(&group.proxy.name).medium().color(look.fg).width(Length::Fill))
            .padding(Padding::ZERO.right(15)),
        space().height(2),
        container(
            small(selected(group).map_or(group.proxy.now.as_str(), |member| member.proxy.name.as_str()))
                .color(look.fg2)
                .width(Length::Fill)
        )
        .padding(Padding::ZERO.right(15)),
    ]
    .padding(Padding { top: 13.0, right: 0.0, bottom: 13.0, left: 15.0 });
    let name = group.proxy.name.clone();
    card(look, &m.clock, content).on_press(move |at| Action::OpenMenu { group: name.clone(), at }).into()
}

// The update.

/// A plain line on the page when a newer Noctur is on GitHub, with the app's moon so it does not read as a
/// notice of the subscription. The same line shows the download, the system's question and a failure.
fn update_line<'a>(m: &'a Model, line: &'a UpdateLine) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let version = line.version.as_str();
    let mark: View = image(moon(look.dark)).width(18).height(18).into();
    let words = |text: String| label(text).size(13.0, 20.0).color(look.fg);
    let link = |text: &'a str, action: Action| {
        press(look, label(text).size(13.0, 20.0).underlined())
            .tint(0.0)
            .ink(look.fg2, look.fg)
            .on_press(action)
    };
    let main = |text: &'a str, action: Action| {
        press(look, label(text).medium().size(13.0, 18.0))
            .primary()
            .height(28)
            .padding([0, 12])
            .on_press(action)
    };
    let mut row = row![].spacing(10).align_y(Alignment::Center).padding([0, 4]).height(28);
    match line.phase {
        UpdatePhase::Checking => {
            row = row
                .push(mark)
                .push(icon(Icon::Spinner, 14.0).spinning(true))
                .push(words(t.checking.into()))
                .push(link(t.cancel, Action::CancelUpdate));
        }
        UpdatePhase::Downloading(percent) => {
            let share = f32::from(percent) / 100.0;
            row = row
                .push(mark)
                .push(words(fill(t.downloading_update, &[version])))
                .push(container(usage(m, share)).width(140))
                .push(label(format!("{percent}%")).face(Face::Mono).size(11.5, 16.0).color(look.fg2))
                .push(link(t.cancel, Action::CancelUpdate));
        }
        UpdatePhase::Confirm | UpdatePhase::Installing | UpdatePhase::Restarting => {
            let text = match line.phase {
                _ if cfg!(windows) => fill(t.closing_for_update, &[version]),
                UpdatePhase::Confirm => fill(t.confirm_update, &[version]),
                UpdatePhase::Installing => fill(t.installing_update, &[version]),
                _ => t.restarting_update.into(),
            };
            row = row.push(mark).push(icon(Icon::Spinner, 14.0).spinning(true)).push(words(text));
        }
        UpdatePhase::Failed { install } => {
            let text = if install { t.update_install_failed } else { t.update_download_failed };
            row = row
                .push(icon(Icon::Alert, 16.0).color(look.slow))
                .push(words(fill(text, &[version])))
                .push(link(t.from_github, Action::OpenLink(line.page.clone())))
                .push(main(t.try_again, Action::InstallUpdate));
        }
        UpdatePhase::Offered => {
            let text = label(fill(t.update_available, &[""]).trim_end().to_owned())
                .size(13.0, 20.0)
                .color(look.fg)
                .then(format!(" {version}"), Weight::Semibold, look.fg);
            row = row.push(mark).push(text);
            if !line.notes.trim().is_empty() {
                row = row.push(link(t.whats_new, Action::ToggleNotes));
            }
            row = row.push(main(
                if line.installable { t.update_noctur } else { t.download },
                Action::InstallUpdate,
            ));
        }
    }
    if !line.notes_open || line.phase != UpdatePhase::Offered {
        return row.into();
    }
    // The notes under the line, in place of 1.5's popover. They are shown as written, without Markdown.
    let notes = column![
        label(fill(t.notes_title, &[version])).weight(Weight::Semibold).size(13.0, 20.0).color(look.fg),
        label(line.notes.trim()).size(12.5, 18.0).color(look.fg2).wrapped().width(Length::Fill),
        // The line above holds the update's button; the notes add only the release page.
        row![space().width(Length::Fill), link(t.on_github, Action::OpenLink(line.page.clone()))]
            .align_y(Alignment::Center),
    ]
    .spacing(8);
    // A glass card in the page like the others, as the notes are part of the page rather than a popup.
    let notes = card(look, &m.clock, container(notes).padding([14, 16]).max_width(420));
    column![row, notes].spacing(8).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against an app counted once for each connection, or put below a smaller one: the bytes of
    // one process add up, and an app without a process name is named by its host.
    #[test]
    fn top_apps_add_up_their_connections() {
        let mut m = crate::sample::home(true);
        m.live.take(crate::sample::connections(m.now), std::time::Instant::now());
        let mut active = m.live.active.clone();
        let first = active[0].clone();
        let mut again = first.clone();
        again.item.id = "again".into();
        active.push(again);
        let mut nameless = first.clone();
        nameless.item.id = "nameless".into();
        nameless.item.metadata.process.clear();
        nameless.item.metadata.host = "example.com".into();
        active.push(nameless);

        let top = top_apps(&active, 12);
        let bytes = first.item.upload + first.item.download;
        let name = first.item.metadata.process.clone();
        let total: u64 = m
            .live
            .active
            .iter()
            .filter(|entry| entry.item.metadata.process == name)
            .map(|entry| entry.item.upload + entry.item.download)
            .sum();
        assert!(top.contains(&(name.clone(), total + bytes)), "{top:?}");
        assert!(top.contains(&("example.com".into(), bytes)), "{top:?}");
        assert!(top.windows(2).all(|pair| pair[0].1 >= pair[1].1), "{top:?}");
        assert_eq!(top.iter().filter(|(known, _)| *known == name).count(), 1);
    }
}
