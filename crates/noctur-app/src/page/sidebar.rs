//! The sidebar: the mark, the pages, and at the bottom Rule or Global and the connection.

use crate::ui::glass::Under;
use iced::widget::{column, container, image, mouse_area, pin, row, space, stack};
use iced::{Alignment, Length};
use noctur_core::settings::app::Method;
use noctur_core::settings::core::Mode;

use super::{SIDEBAR, View, small, surface};
use crate::format;
use crate::model::{Action, Busy, Model, Page};
use crate::pictures::mark;
use crate::ui::choice::{rows, segments};
use crate::ui::icon::{Icon, icon};
use crate::ui::switch::switch;
use crate::ui::text::{Face, label};

const PAGES: [(Page, Icon); 7] = [
    (Page::Home, Icon::House),
    (Page::ProxyGroups, Icon::Layers),
    (Page::Profiles, Icon::File),
    (Page::Connections, Icon::Arrows),
    (Page::Rules, Icon::Waypoints),
    (Page::Logs, Icon::Scroll),
    (Page::Settings, Icon::Gear),
];

fn name(m: &Model, page: Page) -> &'static str {
    match page {
        Page::Home => m.t.home,
        Page::ProxyGroups => m.t.proxy_groups,
        Page::Profiles => m.t.profiles,
        Page::Connections => m.t.connections,
        Page::Rules | Page::Resources => m.t.rules,
        Page::Logs => m.t.logs,
        Page::Settings
        | Page::Core
        | Page::Attributions
        | Page::SysProxy
        | Page::Tun
        | Page::Dns
        | Page::Sniffer => m.t.settings,
    }
}

pub fn sidebar(m: &Model) -> View<'_> {
    let look = m.look;
    // Without a profile only these three have something to show.
    let pages: Vec<(Page, Icon)> = PAGES
        .into_iter()
        .filter(|(page, _)| m.has_profiles || matches!(page, Page::Home | Page::Profiles | Page::Settings))
        .collect();
    // The Core page belongs to Settings, and Resources to Rules.
    let here = match m.page {
        Page::Core | Page::Attributions | Page::SysProxy | Page::Tun | Page::Dns | Page::Sniffer => {
            Page::Settings
        }
        Page::Resources => Page::Rules,
        page => page,
    };
    let chosen = pages.iter().position(|(page, _)| *page == here);
    let order: Vec<Page> = pages.iter().map(|(page, _)| *page).collect();
    let mut nav = rows(look, 36.0, chosen, move |i| Action::Go(order[i]));
    for (page, sign) in pages {
        let mut sign = icon(sign, 16.0);
        if page == here {
            sign = sign.color(look.accent);
        }
        // Settings, Appearance can leave the icons out.
        let sign = m.app.flag("navIcons").then_some(sign);
        let mut item = row![].push(sign).push(label(name(m, page)).medium().width(Length::Fill));
        if page == Page::Connections && m.connections > 0 {
            item = item.push(small(m.connections.to_string()).face(Face::Fixed).color(look.fg3));
        }
        let item = item.spacing(8).padding([0, 12]).align_y(Alignment::Center);
        nav = nav.push(container(item).height(Length::Fill).center_y(Length::Fill), true);
    }
    let nav =
        container(nav).style(move |_| container::Style { text_color: Some(look.fg3), ..Default::default() });

    let mut brand = label("Noctur").weight(iced::font::Weight::Bold).size(15.0, 22.5).color(look.fg);
    if m.development {
        brand = brand.then("  dev", iced::font::Weight::Normal, look.fg3);
    }
    let lift = if m.windows_frame { 30.0 } else { 0.0 };
    let top = mouse_area(
        // Windows has no buttons beside the name, so it stands 30 px higher, level with the titles (1.5).
        stack![
            pin(image(mark(look.dark)).width(41).height(41)).x(13.5).y(45.0 - lift),
            pin(brand).x(56).y(54.0 - lift),
        ]
        .width(Length::Fill)
        .height(97.0 - lift),
    )
    .on_press(Action::Drag)
    .on_double_click(Action::Zoom);

    let mut foot = column![].spacing(10);
    let global = m.profile.as_ref().is_none_or(|profile| profile.global_mode != Some(false));
    if m.has_profiles && global {
        foot = foot.push(mode(m));
    }
    let body = column![
        top,
        column![nav, space().height(Length::Fill), foot.push(connection(m))].padding([0, 12]),
        space().height(12)
    ];
    // With Liquid Glass the pane's own rim is the edge (ui::glass): a hairline, so no line here.
    let line = container(space().width(1).height(Length::Fill)).style(move |_| {
        if crate::ui::motion::liquid() { iced::Color::TRANSPARENT.into() } else { look.line.into() }
    });
    row![body.width(SIDEBAR - 1.0), line].height(Length::Fill).into()
}

fn mode(m: &Model) -> View<'_> {
    let look = m.look;
    let option = |sign, text| {
        row![icon(sign, 14.0), label(text).medium().size(12.0, 18.0)].spacing(6).align_y(Alignment::Center)
    };
    let chosen = match m.mode {
        Mode::Rule => Some(0),
        Mode::Global => Some(1),
        Mode::Direct => None,
    };
    let choice =
        segments(look, 30.0, chosen, |i| Action::ChangeMode(if i == 0 { Mode::Rule } else { Mode::Global }))
            .on(Under::Pane(look.sidebar))
            .push(option(Icon::Route, m.t.rule), m.ready)
            .push(option(Icon::Globe, m.t.global), m.ready);
    container(choice)
        .style(move |_| container::Style { text_color: Some(look.fg3), ..Default::default() })
        .into()
}

fn connection(m: &Model) -> View<'_> {
    let look = m.look;
    let (state, on) = match m.busy {
        Some(Busy::Connecting) => (m.t.connecting, true),
        Some(Busy::Disconnecting) => (m.t.disconnecting, false),
        None if m.connected => (m.t.connected, true),
        None => (m.t.disconnected, false),
    };
    let toggle = m.can_toggle().then_some(Action::Connect);
    let top = row![
        label(state).medium().color(look.fg).width(Length::Fill),
        switch(look, on, look.on, m.busy.is_some(), toggle).on(Under::Pane(look.sidebar)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let free = m.ready && m.busy.is_none() && m.has_profiles;
    let chosen = Some(usize::from(m.method == Method::SysProxy));
    let method = segments(look, 26.0, chosen, |i| {
        Action::ChangeMethod(if i == 0 { Method::Tun } else { Method::SysProxy })
    })
    .on(Under::Pane(look.sidebar))
    .push(label(m.t.tun).size(12.0, 18.0), free)
    .push(label(m.t.proxy).size(12.0, 18.0), free && !(m.connected && m.proxy_unusable));
    let method = container(method)
        .style(move |_| container::Style { text_color: Some(look.fg2), ..Default::default() });

    let speed = |arrow, bytes: u64| {
        let text = format::speed(if m.connected { bytes } else { 0 });
        row![small(arrow).color(look.fg3), small(text).face(Face::Fixed).color(look.fg)]
            .spacing(4)
            .width(Length::Fill)
    };
    let speeds = row![speed("↓", m.traffic.down), speed("↑", m.traffic.up)].spacing(8);
    surface(column![top, method, speeds].spacing(8).padding(12), look.wash(0.06), 14.0).into()
}
