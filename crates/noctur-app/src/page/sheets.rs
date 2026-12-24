//! System Proxy, TUN, DNS and Sniffer, reached from Settings. Each edits a copy of its settings and
//! shows Save once something changed, as in 1.5.

use iced::font::Weight;
use iced::widget::{Space, column, container, mouse_area, row, scrollable, space};
use iced::{Alignment, Length, Padding};

use super::form::text_field;
use super::settings::{Row, button, rows_card};
use super::{HEADER, View, icon_button, scroll_bar};
use crate::drafts::{
    Draft, Sheet, are_ports, is_cidr, is_dns_server, is_domain_pattern, is_host_target, is_range,
    is_sniffer_range, problems,
};
use crate::model::{Action, DraftChange, Model, Page, Value};
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::switch::switch;
use crate::ui::text::label;

const SIDE: f32 = 22.0;
const ROW: f32 = 48.0;
/// A field of a list, and the space between two.
const FIELD: f32 = 28.0;
const FIELD_GAP: f32 = 8.0;

/// Whether a typed entry reads right.
type Check = fn(&str) -> bool;

fn change(change: DraftChange) -> Action {
    Action::Draft(change)
}

/// The id of a list's empty last field, to put the cursor in it.
pub fn new_field(key: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("new {key}"))
}

pub fn page<'a>(m: &'a Model, draft: &'a Draft) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let title = match draft.sheet {
        Sheet::SysProxy => t.system_proxy,
        Sheet::Tun => t.tun,
        Sheet::Dns => t.dns_title,
        Sheet::Sniffer => t.sniffer_title,
    };
    let title = label(title).weight(Weight::Bold).size(20.0, 30.0).color(look.fg);
    let mut top = row![
        icon_button(m, Icon::Back, false, Some(Action::Go(Page::Settings)), m.t.back),
        title,
        space().width(Length::Fill)
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .padding(Padding { top: super::ROOM, right: SIDE + super::caption::room(m), bottom: 0.0, left: 16.0 })
    .height(HEADER - super::ROOM);
    if draft.changed {
        let ready = !problems(draft);
        // The primary pill, as in the dialogs.
        top =
            top.push(super::editor::save_button(m, t.save, false, ready.then(|| change(DraftChange::Save))));
    }
    let top = mouse_area(top).on_press(Action::Drag).on_double_click(Action::Zoom);
    let cards: Vec<View> = match draft.sheet {
        Sheet::SysProxy => vec![rows_card(m, sys_proxy(m, draft))],
        Sheet::Tun => vec![rows_card(m, tun(m, draft))],
        Sheet::Dns => {
            let section = label(t.more_settings.to_uppercase())
                .face(crate::ui::text::Face::Mono)
                .size(11.0, 16.0)
                .color(look.fg2);
            vec![
                rows_card(m, dns(m, draft)),
                container(section).padding(Padding::ZERO.left(6)).into(),
                rows_card(m, dns_more(m, draft)),
            ]
        }
        Sheet::Sniffer => vec![rows_card(m, sniffer(m, draft))],
    };
    let list = scrollable(container(column(cards).spacing(16)).padding(Padding {
        top: HEADER,
        right: SIDE,
        bottom: 16.0,
        left: SIDE,
    }))
    .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))
    .style(move |_, status| scroll_bar(look.fg, status))
    .height(Length::Fill);
    super::under_top(m, top, HEADER - super::ROOM, list)
}

/// A row's name, dimmed while the page's settings are the profile's.
fn name<'a>(m: &Model, text: &'a str, on: bool) -> crate::ui::text::Label<'a> {
    label(text).medium().size(13.0, 19.5).color(if on { m.look.fg } else { m.look.fg3 })
}

fn row_of<'a>(m: &Model, text: &'a str, on: bool, control: impl Into<View<'a>>) -> Row<'a> {
    let view = row![name(m, text, on), Space::new().width(Length::Fill), control.into()]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([0, 14])
        .height(ROW);
    Row { view: view.into(), height: ROW + 1.0 }
}

fn flag<'a>(m: &Model, draft: &Draft, text: &'a str, key: &'static str, on: bool) -> Row<'a> {
    let toggle = switch(
        m.look,
        draft.flag(key),
        m.look.accent,
        false,
        on.then_some(move |value| change(DraftChange::Flag(key, value))),
    );
    row_of(m, text, on, toggle)
}

#[allow(clippy::too_many_arguments)]
fn text<'a>(
    m: &Model,
    draft: &'a Draft,
    text: &'a str,
    key: &'static str,
    hint: &'a str,
    width: f32,
    good: bool,
    on: bool,
) -> Row<'a> {
    let field = text_field(
        m,
        hint,
        draft.text(key),
        on.then_some(move |typed| change(DraftChange::Text(key, typed))),
        Some(width),
        !good,
        32.0,
    );
    row_of(m, text, on, field)
}

fn choice<'a>(
    m: &Model,
    draft: &Draft,
    text: &'a str,
    key: &'static str,
    options: Vec<(&'a str, &'static str)>,
    on: bool,
) -> Row<'a> {
    let chosen = options.iter().position(|(_, value)| *value == draft.text(key));
    let values: Vec<&'static str> = options.iter().map(|(_, value)| *value).collect();
    let names = options.into_iter().map(|(name, _)| name).collect();
    let control = super::segmented_on(
        m,
        names,
        chosen,
        move |at| change(DraftChange::Text(key, values[at].into())),
        on,
        crate::ui::glass::Under::Pane(m.look.card),
    );
    row_of(m, text, on, control)
}

/// A list edited a field at a time, with a trash button on each and an empty field to add one, as
/// 1.5's list.
#[allow(clippy::too_many_arguments)]
fn list<'a>(
    m: &Model,
    draft: &'a Draft,
    title: Option<&'a str>,
    key: &'static str,
    hint: &'a str,
    good: fn(&str) -> bool,
    on: bool,
) -> Row<'a> {
    let look = m.look;
    let items = draft.list(key);
    let mut lines = column![].spacing(FIELD_GAP);
    if let Some(title) = title {
        lines = lines.push(container(name(m, title, on)).padding(Padding::ZERO.top(6)));
    }
    for (at, item) in items.iter().enumerate() {
        let field = text_field(
            m,
            "",
            item,
            on.then_some(move |typed| change(DraftChange::Item { key, at, second: false, text: typed })),
            None,
            !good(item),
            FIELD,
        );
        let trash = press(look, icon(Icon::Trash, 16.0))
            .width(28)
            .height(28)
            .radius(8.0)
            .ink(look.fg2, look.bad)
            .on_press_maybe(on.then(|| change(DraftChange::Remove(key, at))));
        lines = lines.push(row![field, trash].spacing(8).align_y(Alignment::Center));
    }
    let at = items.len();
    let new = text_field(
        m,
        hint,
        "",
        on.then_some(move |typed| change(DraftChange::Item { key, at, second: false, text: typed })),
        None,
        false,
        FIELD,
    )
    .id(new_field(key));
    let add = press(look, icon(Icon::Plus, 16.0))
        .width(28)
        .height(28)
        .radius(8.0)
        .ink(look.fg2, look.fg)
        .on_press_maybe(on.then(|| change(DraftChange::FocusNew(key))));
    lines = lines.push(row![new, add].spacing(8).align_y(Alignment::Center));
    let count = items.len() as f32 + 1.0;
    let height = count * (FIELD + FIELD_GAP) + if title.is_some() { 32.0 } else { 0.0 } + 16.0;
    Row { view: container(lines).padding([10, 14]).into(), height }
}

/// A list of names, each with values split by commas: a DNS policy or the hosts.
#[allow(clippy::too_many_arguments)]
fn pairs<'a>(
    m: &Model,
    draft: &'a Draft,
    title: Option<&'a str>,
    key: &'static str,
    hints: (&'a str, &'a str),
    good: (Check, Check),
    on: bool,
) -> Row<'a> {
    let look = m.look;
    let items = draft.pairs(key);
    let mut lines = column![].spacing(FIELD_GAP);
    if let Some(title) = title {
        lines = lines.push(container(name(m, title, on)).padding(Padding::ZERO.top(6)));
    }
    let line = |at: usize, (first, second): (&'a str, &'a str), new: bool| {
        let part = |text: &'a str, hint: &'a str, is_second: bool, fine: bool, width: Length| {
            text_field(
                m,
                hint,
                text,
                on.then_some(move |typed| {
                    change(DraftChange::Item { key, at, second: is_second, text: typed })
                }),
                None,
                !fine,
                FIELD,
            )
            .width(width)
        };
        let mut first = part(first, hints.0, false, new || good.0(first), Length::FillPortion(1));
        if new {
            first = first.id(new_field(key));
        }
        let second = part(
            second,
            hints.1,
            true,
            new || second.trim().is_empty() || good.1(second),
            Length::FillPortion(2),
        );
        let button = if new {
            press(look, icon(Icon::Plus, 16.0))
                .ink(look.fg2, look.fg)
                .on_press_maybe(on.then(|| change(DraftChange::FocusNew(key))))
        } else {
            press(look, icon(Icon::Trash, 16.0))
                .ink(look.fg2, look.bad)
                .on_press_maybe(on.then(|| change(DraftChange::Remove(key, at))))
        };
        row![
            first,
            label(":").size(13.0, 18.0).color(look.fg2),
            second,
            button.width(28).height(28).radius(8.0)
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    };
    for (at, (first, second)) in items.iter().enumerate() {
        lines = lines.push(line(at, (first.as_str(), second.as_str()), false));
    }
    lines = lines.push(line(items.len(), ("", ""), true));
    let height =
        (items.len() as f32 + 1.0) * (FIELD + FIELD_GAP) + if title.is_some() { 32.0 } else { 0.0 } + 16.0;
    Row { view: container(lines).padding([10, 14]).into(), height }
}

fn sys_proxy<'a>(m: &'a Model, d: &'a Draft) -> Vec<Row<'a>> {
    let t = m.t;
    let on_switch = switch(
        m.look,
        d.flag("enable"),
        m.look.accent,
        false,
        Some(|on| change(DraftChange::SysProxyOn(on))),
    );
    let mut rows = vec![
        row_of(m, t.system_proxy, true, on_switch),
        text(m, d, t.proxy_host, "host", t.proxy_host_hint, 440.0, true, true),
        choice(m, d, t.proxy_mode, "mode", vec![(t.manual, "manual"), (t.pac, "auto")], true),
    ];
    if d.text("mode") == "auto" {
        rows.push(row_of(
            m,
            t.pac_script,
            true,
            button(m, t.edit_pac, false, false, change(DraftChange::OpenText("pacScript"))),
        ));
    } else {
        rows.push(row_of(
            m,
            t.default_bypass,
            true,
            button(m, t.add, false, false, change(DraftChange::AddDefaultBypass)),
        ));
        rows.push(row_of(
            m,
            t.bypass_list,
            true,
            button(m, t.edit_list, false, false, change(DraftChange::OpenText("bypass"))),
        ));
        rows.push(list(m, d, None, "bypass", t.example_bypass, |_| true, true));
    }
    if cfg!(windows) {
        rows.push(row_of(
            m,
            t.uwp_tool,
            true,
            button(m, t.open_uwp_tool, false, false, Action::OpenLoopbackTool),
        ));
    }
    rows
}

/// The page's own Take Over switch, as on Settings: it applies at once, and the rows under it follow it.
fn take_over<'a>(m: &Model, text: &'a str, key: &'static str, on: bool) -> Row<'a> {
    let take = switch(m.look, on, m.look.accent, false, Some(move |on| Action::Set(key, Value::Bool(on))));
    row_of(m, text, true, take)
}

fn tun<'a>(m: &'a Model, d: &'a Draft) -> Vec<Row<'a>> {
    let t = m.t;
    let on = m.app.control_tun();
    let take = switch(m.look, on, m.look.accent, false, Some(|on| change(DraftChange::ControlTun(on))));
    let mut rows = vec![row_of(m, t.take_tun, true, take)];
    if cfg!(windows) {
        let reset = button(m, t.reset_firewall, m.resetting_firewall, false, Action::ResetFirewall);
        rows.push(row_of(m, t.reset_firewall, true, reset));
    }
    if cfg!(target_os = "macos") {
        let sets = switch(
            m.look,
            m.app.tun_sets_dns(),
            m.look.accent,
            false,
            on.then_some(|on| change(DraftChange::TunSetsDns(on))),
        );
        rows.push(row_of(m, t.tun_sets_dns, on, sets));
    }
    rows.push(choice(
        m,
        d,
        t.tun_stack,
        "stack",
        vec![("gVisor", "gvisor"), ("Mixed", "mixed"), ("System", "system"), ("MIPS", "mips")],
        on,
    ));
    if !cfg!(target_os = "macos") {
        rows.push(text(m, d, t.tun_device, "device", "", 100.0, true, on));
        rows.push(flag(m, d, t.strict_route, "strict-route", on));
    }
    rows.push(flag(m, d, t.auto_route, "auto-route", on));
    rows.push(flag(m, d, t.auto_exit, "auto-detect-interface", on));
    // 1.5 shows ICMP forwarding as on when its setting to turn it off is off.
    let icmp = switch(
        m.look,
        !d.flag("disable-icmp-forwarding"),
        m.look.accent,
        false,
        on.then_some(|value: bool| change(DraftChange::Flag("disable-icmp-forwarding", !value))),
    );
    rows.push(row_of(m, t.icmp, on, icmp));
    let mtu = d.text("mtu").trim();
    rows.push(text(m, d, "MTU", "mtu", "", 100.0, mtu.is_empty() || mtu.parse::<u16>().is_ok(), on));
    rows.push(text(m, d, t.dns_hijack, "dns-hijack", "", 440.0, true, on));
    rows.push(list(m, d, Some(t.exclude_networks), "route-exclude-address", t.example_network, is_range, on));
    rows
}

fn dns<'a>(m: &'a Model, d: &'a Draft) -> Vec<Row<'a>> {
    let t = m.t;
    let on = m.app.control_dns();
    let mut rows = vec![
        take_over(m, t.take_dns, "controlDns", on),
        flag(m, d, "IPv6", "ipv6", on),
        choice(
            m,
            d,
            t.domain_mapping,
            "enhanced-mode",
            vec![(t.fake_ip, "fake-ip"), (t.real_ip, "redir-host"), (t.mapping_off, "normal")],
            on,
        ),
    ];
    if d.text("enhanced-mode") == "fake-ip" {
        let hint4: &'a str = "198.18.0.1/16";
        rows.push(text(
            m,
            d,
            t.fake_range4,
            "fake-ip-range",
            hint4,
            360.0,
            is_cidr(d.text("fake-ip-range"), false),
            on,
        ));
        if d.flag("ipv6") {
            rows.push(text(
                m,
                d,
                t.fake_range6,
                "fake-ip-range6",
                "fc00::/18",
                360.0,
                is_cidr(d.text("fake-ip-range6"), true),
                on,
            ));
        }
        rows.push(list(m, d, Some(t.fake_filter), "fake-ip-filter", t.example_lan, is_domain_pattern, on));
    }
    rows.push(list(
        m,
        d,
        Some(t.base_server),
        "default-nameserver",
        t.example_dns,
        |server| is_dns_server(server, true),
        on,
    ));
    rows.push(list(
        m,
        d,
        Some(t.default_resolver),
        "nameserver",
        t.example_tls,
        |server| is_dns_server(server, false),
        on,
    ));
    rows
}

fn servers(text: &str) -> bool {
    text.split(',').map(str::trim).filter(|part| !part.is_empty()).all(|part| is_dns_server(part, false))
}

fn dns_more<'a>(m: &'a Model, d: &'a Draft) -> Vec<Row<'a>> {
    let t = m.t;
    let on = m.app.control_dns();
    // Rules need a server for the proxies' own names, as in 1.5.
    let can_respect = on && !d.list("proxy-server-nameserver").is_empty();
    let respect = switch(
        m.look,
        d.flag("respect-rules") && can_respect,
        m.look.accent,
        false,
        can_respect.then_some(|value| change(DraftChange::Flag("respect-rules", value))),
    );
    let mut rows = vec![
        row_of(m, t.respect_rules, on, respect),
        list(
            m,
            d,
            Some(t.direct_resolver),
            "direct-nameserver",
            t.example_tls,
            |server| is_dns_server(server, false),
            on,
        ),
        list(
            m,
            d,
            Some(t.proxy_resolver),
            "proxy-server-nameserver",
            t.example_tls,
            |server| is_dns_server(server, false),
            on,
        ),
        pairs(
            m,
            d,
            Some(t.resolution_policy),
            "nameserver-policy",
            (t.domain, t.servers_commas),
            (is_domain_pattern, servers),
            on,
        ),
        flag(m, d, t.system_hosts, "use-system-hosts", on),
        flag(m, d, t.custom_hosts, "use-hosts", on),
    ];
    if d.flag("use-hosts") {
        rows.push(pairs(
            m,
            d,
            None,
            "hosts",
            (t.domain, t.hosts_commas),
            (is_domain_pattern, is_host_target),
            on,
        ));
    }
    rows
}

fn sniffer<'a>(m: &'a Model, d: &'a Draft) -> Vec<Row<'a>> {
    let t = m.t;
    let on = m.app.control_sniffer();
    vec![
        take_over(m, t.take_sniffer, "controlSniff", on),
        flag(m, d, t.override_destination, "override-destination", on),
        flag(m, d, t.sniff_mapping, "force-dns-mapping", on),
        flag(m, d, t.sniff_pure_ip, "parse-pure-ip", on),
        text(m, d, t.http_ports, "HTTP", t.ports_hint, 440.0, are_ports(d.text("HTTP")), on),
        text(m, d, t.tls_ports, "TLS", t.ports_hint, 440.0, are_ports(d.text("TLS")), on),
        text(m, d, t.quic_ports, "QUIC", t.ports_hint, 440.0, are_ports(d.text("QUIC")), on),
        list(m, d, Some(t.skip_domains), "skip-domain", t.example_push, |_| true, on),
        list(m, d, Some(t.force_domains), "force-domain", t.example_domain, |_| true, on),
        list(m, d, Some(t.skip_destinations), "skip-dst-address", t.example_cidr, is_sniffer_range, on),
        list(m, d, Some(t.skip_sources), "skip-src-address", t.example_cidr, is_sniffer_range, on),
    ]
}
