//! The Core page, reached from Settings: the core in use and newer ones, the rights it needs for TUN, its
//! log, its ports, what it reads from its environment, and its advanced settings.

use iced::widget::{container, pick_list, row, scrollable};
use iced::{Alignment, Length, Padding};
use noctur_core::config::ports::PORT_KEYS;
use noctur_core::platform::tun_rights::TunRights;

use super::settings::{Row, Section, before, button, line, list_of, toggle, typed, value};
use super::{HEADER, View, icon_button, scroll_bar, segmented};
use crate::lang::fill;
use crate::model::{Action, CoreChange, Model, Page, Typed, Value};
use crate::ui::icon::{Icon, icon};
use crate::ui::text::label;

const SIDE: f32 = 22.0;
/// Where the mixed port stands in `PORT_KEYS`.
const MIXED: usize = 4;
const LEVELS: [&str; 5] = ["silent", "error", "warning", "info", "debug"];
const FINDING: [&str; 3] = ["strict", "off", "always"];
const FINGERPRINTS: [&str; 10] =
    ["", "random", "chrome", "firefox", "safari", "ios", "android", "edge", "360", "qq"];

/// Downloading newer cores, on macOS and Windows.
pub const MANAGES_CORES: bool = cfg!(any(target_os = "macos", windows));
/// Giving the core its rights for TUN: on Windows the app and its core run as administrator.
const TUN_RIGHTS: bool = !cfg!(windows);

pub fn page(m: &Model) -> View<'_> {
    let look = m.look;
    let title = label(m.t.core_title).weight(iced::font::Weight::Bold).size(20.0, 30.0).color(look.fg);
    let top = row![icon_button(m, Icon::Back, false, Some(Action::Go(Page::Settings)), m.t.back), title]
        .spacing(6)
        .align_y(Alignment::Center)
        .padding(Padding { top: super::ROOM, right: 16.0, bottom: 0.0, left: 16.0 })
        .height(HEADER - super::ROOM);
    let top = iced::widget::mouse_area(top).on_press(Action::Drag).on_double_click(Action::Zoom);
    let sections = vec![
        Section { title: m.t.core_section, rows: cores(m), after: MANAGES_CORES.then(|| note(m)) },
        Section { title: m.t.core_kind, rows: running(m), after: None },
        Section { title: m.t.ports_section, rows: ports(m), after: None },
        Section { title: m.t.controller_section, rows: controller(m), after: None },
        Section { title: m.t.env_section, rows: environment(m), after: None },
        Section { title: m.t.core_advanced, rows: advanced(m), after: None },
    ];
    let list = scrollable(list_of(m, sections).padding(Padding {
        top: HEADER,
        right: SIDE,
        bottom: 0.0,
        left: SIDE,
    }))
    .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))
    .style(move |_, status| scroll_bar(look.fg, status))
    .height(Length::Fill);
    super::under_top(m, top, HEADER - super::ROOM, list)
}

fn note(m: &Model) -> View<'_> {
    label(if TUN_RIGHTS { m.t.core_note } else { m.t.core_note_windows })
        .size(12.0, 18.0)
        .color(m.look.fg3)
        .wrapped()
        .width(Length::Fill)
        .into()
}

fn chip<'a>(m: &Model, text: String, accent: bool) -> View<'a> {
    let look = m.look;
    let color = if accent { look.accent } else { look.line_strong };
    container(label(text).face(crate::ui::text::Face::Mono).size(12.0, 16.0).color(look.fg))
        .padding([4, 10])
        .style(move |_| container::Style {
            border: iced::border::rounded(99).width(1).color(color),
            ..Default::default()
        })
        .into()
}

fn core_action(change: CoreChange) -> Action {
    Action::Core(change)
}

/// The core in use, the newest release with Download or Use, and the downloaded ones.
fn cores(m: &Model) -> Vec<Row<'_>> {
    let (t, cores) = (m.t, &m.cores);
    let doing = |what: &str| cores.busy.as_deref() == Some(what);
    let versions = cores.versions.as_ref();
    let active = versions.and_then(|versions| versions.active.clone());
    let built_in = versions.and_then(|versions| versions.built_in.clone());
    let in_use = active.clone().unwrap_or_else(|| match &built_in {
        Some(version) => format!("{} {version}", t.built_in),
        None => t.built_in.into(),
    });
    let mut now = row![chip(m, in_use, true)].spacing(8).align_y(Alignment::Center);
    if active.is_some() {
        now =
            now.push(button(m, t.use_built_in, doing("builtin"), false, core_action(CoreChange::Use(None))));
    }
    let mut rows = vec![line(m, t.core_in_use, None, now)];
    if !MANAGES_CORES {
        return rows;
    }

    let downloaded: &[String] = versions.map_or(&[], |versions| &versions.downloaded);
    let newest: View = match &cores.newest {
        None => icon(Icon::Spinner, 16.0).spinning(true).into(),
        Some(Err(_)) => label(t.github_unreachable).size(12.0, 16.0).color(m.look.fg3).into(),
        Some(Ok(newest)) if active.is_none() && built_in.as_ref() == Some(newest) => {
            chip(m, fill(t.same_as_built_in, &[newest]), false)
        }
        Some(Ok(newest)) if downloaded.contains(newest) => {
            let mut line = row![chip(m, newest.clone(), false)].spacing(8).align_y(Alignment::Center);
            if active.as_ref() != Some(newest) {
                // Its own row below is left out while it is not in use, so Remove goes here.
                let using = core_action(CoreChange::Use(Some(newest.clone())));
                let removing = doing(&format!("remove {newest}"));
                let remove = core_action(CoreChange::Remove(newest.clone()));
                line = line
                    .push(button(m, t.use_core, doing(newest), false, using))
                    .push(button(m, t.remove, removing, false, remove));
            }
            line.into()
        }
        Some(Ok(newest)) => {
            let get = button(m, t.download, doing("download"), false, core_action(CoreChange::Download));
            row![chip(m, newest.clone(), true), get].spacing(8).align_y(Alignment::Center).into()
        }
    };
    rows.push(line(m, t.newest_core, None, newest));
    let newest = cores.newest.as_ref().and_then(|newest| newest.as_ref().ok());
    for version in
        downloaded.iter().filter(|version| Some(*version) != newest || active.as_ref() == Some(*version))
    {
        let mut actions = row![].spacing(8).align_y(Alignment::Center);
        if active.as_ref() != Some(version) {
            actions = actions.push(button(
                m,
                t.use_core,
                doing(version),
                false,
                core_action(CoreChange::Use(Some(version.clone()))),
            ));
        }
        let removing = doing(&format!("remove {version}"));
        actions = actions.push(button(
            m,
            t.remove,
            removing,
            false,
            core_action(CoreChange::Remove(version.clone())),
        ));
        rows.push(line(m, version, None, actions));
    }
    rows
}

/// Which core runs, the rights it has for TUN, and its log.
fn running(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let system = m.app.0.str("core") == Some("system");
    let kind = segmented(m, vec![t.built_in_stable, t.system_core], Some(usize::from(system)), |at| {
        core_action(CoreChange::System(at == 1))
    });
    let mut rows = vec![line(m, t.core_kind, None, kind)];
    if system {
        let found = &m.cores.found;
        let path: View = if found.is_empty() {
            label(if cfg!(windows) { t.core_not_found_windows } else { t.core_not_found })
                .size(12.0, 16.0)
                .color(m.look.bad)
                .wrapped()
                .width(Length::Fixed(320.0))
                .into()
        } else {
            let chosen = m.app.0.str("systemCorePath").map(str::to_owned);
            styled(
                m,
                pick_list(found.clone(), chosen, |path| core_action(CoreChange::SystemPath(path))),
                320.0,
            )
        };
        rows.push(line(m, t.system_core_path, None, path));
    }
    let rights = |state: &'static str, words: &'static str, change: CoreChange| -> View {
        row![value(m, state.into()), button(m, words, false, false, core_action(change))]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
    };
    let revoke = || rights(t.rights_given, t.revoke_rights, CoreChange::RevokeRights);
    if TUN_RIGHTS {
        let in_use = match m.cores.tun_rights {
            // Noctur gives the rights to its own cores only.
            _ if system => value(m, t.rights_of_system_core.into()),
            None => value(m, t.rights_checking.into()),
            Some(TunRights { in_use: true, .. }) => revoke(),
            Some(_) => rights(t.rights_missing, t.grant_rights, CoreChange::GrantRights),
        };
        rows.push(line(m, t.rights, None, in_use));
        // Revoking takes the rights from every core, so one button is enough while the core in use has them.
        if m.cores.tun_rights.is_some_and(|given| {
            if system { given.in_use || given.other } else { !given.in_use && given.other }
        }) {
            rows.push(line(m, t.other_cores, None, revoke()));
        }
    }
    rows.push(line(m, t.log_days, None, typed(m, Typed::LogDays, &m.core_fields.log_days, "", 96.0)));
    let level = m.core.0.str("log-level").and_then(|level| LEVELS.iter().position(|known| *known == level));
    let names = vec![t.level_silent, t.level_error, t.level_warning, t.level_info, t.level_debug];
    rows.push(line(
        m,
        t.log_level,
        None,
        segmented(m, names, level.or(Some(3)), |at| {
            core_action(CoreChange::Set(&["log-level"], Value::Text(LEVELS[at].into())))
        }),
    ));
    rows
}

fn ports(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let names = [t.http_port, t.socks_port, t.redir_port, "", t.mixed_port];
    // The order of 1.5: mixed, SOCKS, HTTP, redir. TProxy is Linux's.
    let mut rows = Vec::new();
    for at in [MIXED, 1, 0, 2] {
        let port = m.cores.ports.iter().find(|port| port.key == PORT_KEYS[at]);
        let mut name = row![label(names[at]).medium().size(13.0, 19.5).color(m.look.fg)]
            .spacing(8)
            .align_y(Alignment::Center);
        if port.is_some_and(|port| port.from_profile) {
            name = name.push(label(t.from_profile).size(12.0, 16.0).color(m.look.fg3));
        }
        let view = row![name, iced::widget::Space::new().width(Length::Fill), port_field(m, at)]
            .spacing(12)
            .align_y(Alignment::Center)
            .padding([0, 14])
            .height(48);
        rows.push(Row { view: view.into(), height: 49.0 });
    }
    rows.push(line(m, t.allow_lan, None, lan_switch(m)));
    if lan_allowed(m) {
        let fields = &m.core_fields;
        rows.push(line(m, t.lan_allowed, None, typed(m, Typed::LanAllowed, &fields.lan_allowed, "", 320.0)));
        rows.push(line(m, t.lan_denied, None, typed(m, Typed::LanDenied, &fields.lan_denied, "", 320.0)));
    }
    let fields = &m.core_fields;
    rows.push(line(
        m,
        t.authentication,
        None,
        typed(m, Typed::Authentication, &fields.authentication, "", 320.0),
    ));
    rows.push(line(
        m,
        t.skip_authentication,
        None,
        typed(m, Typed::SkipAuthentication, &fields.skip_authentication, "", 320.0),
    ));
    rows
}

fn lan_allowed(m: &Model) -> bool {
    m.core.0.bool("allow-lan").unwrap_or(false)
}

/// The switch that opens the proxy ports to the network.
fn lan_switch(m: &Model) -> View<'_> {
    toggle(m, lan_allowed(m), |on| core_action(CoreChange::Set(&["allow-lan"], Value::Bool(on))))
}

/// The same switch for Settings, Advanced, with the mixed port before it while it is on.
pub(super) fn allow_lan(m: &Model) -> Row<'_> {
    let port = lan_allowed(m).then(|| port_field(m, MIXED));
    line(m, m.t.allow_lan, None, before(port.into_iter().collect(), lan_switch(m)))
}

/// The field of the port at `at` in `PORT_KEYS`, with Confirm while it differs from the port in use, and the
/// way back to the profile's port.
fn port_field(m: &Model, at: usize) -> View<'_> {
    let typed_text = &m.core_fields.ports[at];
    let mut extras: Vec<iced::Element<'_, Action>> = Vec::new();
    if let Some(port) = m.cores.ports.iter().find(|port| port.key == PORT_KEYS[at]) {
        if !port.from_profile
            && let Some(in_profile) = port.in_profile
        {
            let words = fill(m.t.profile_port, &[&in_profile.to_string()]);
            let reset = iced::widget::tooltip(
                super::plain_icon_button(
                    m,
                    Icon::Refresh,
                    false,
                    Some(core_action(CoreChange::ResetPort(at))),
                ),
                super::settings::tip(m, words),
                iced::widget::tooltip::Position::Top,
            );
            extras.push(reset.into());
        }
        if typed_text.parse::<u16>().ok() != Some(port.value) {
            extras.push(button(m, m.t.confirm, false, false, core_action(CoreChange::ConfirmPort(at))));
        }
    }
    before(extras, typed(m, Typed::Port(at), typed_text, "", 96.0))
}

/// Switches of the app's settings that the core reads from its environment when it starts.
fn environment(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let switch =
        |key: &'static str| toggle(m, m.app.flag(key), move |on| core_action(CoreChange::Switch(key, on)));
    vec![
        line(m, t.no_system_ca, None, switch("disableSystemCA")),
        line(m, t.no_built_in_ca, None, switch("disableEmbedCA")),
        line(m, t.no_loopback_check, None, switch("disableLoopbackDetector")),
        line(
            m,
            t.trusted_paths,
            None,
            typed(m, Typed::TrustedPaths, &m.core_fields.trusted_paths, "", 320.0),
        ),
    ]
}

fn advanced(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let core = &m.core.0;
    let set =
        |path: &'static [&'static str]| move |on: bool| core_action(CoreChange::Set(path, Value::Bool(on)));
    let profile = core.map("profile");
    let finding =
        core.str("find-process-mode").and_then(|mode| FINDING.iter().position(|known| *known == mode));
    let fingerprint = core.str("global-client-fingerprint").unwrap_or("");
    let fingerprint_name = |value: &str| match value {
        "" => t.fingerprint_off.to_owned(),
        "random" => t.fingerprint_random.to_owned(),
        "ios" => "iOS".into(),
        "qq" => "QQ".into(),
        other => {
            let mut name = other.to_owned();
            if let Some(first) = name.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            name
        }
    };
    let fingerprints: Vec<String> = FINGERPRINTS.iter().map(|value| fingerprint_name(value)).collect();
    let chosen_fingerprint = Some(fingerprint_name(fingerprint));
    let names_back = fingerprints.clone();
    let interfaces: Vec<String> =
        std::iter::once(t.fingerprint_off.to_owned()).chain(m.cores.interfaces.iter().cloned()).collect();
    let interface = core
        .str("interface-name")
        .filter(|name| !name.is_empty())
        .map_or_else(|| t.fingerprint_off.to_owned(), str::to_owned);
    let off = t.fingerprint_off.to_owned();
    vec![
        line(
            m,
            t.find_process,
            None,
            segmented(m, vec![t.find_auto, t.find_off, t.find_always], finding.or(Some(2)), |at| {
                core_action(CoreChange::Set(&["find-process-mode"], Value::Text(FINDING[at].into())))
            }),
        ),
        line(
            m,
            t.store_selected,
            None,
            toggle(
                m,
                profile.and_then(|p| p.bool("store-selected")).unwrap_or(false),
                set(&["profile", "store-selected"]),
            ),
        ),
        line(
            m,
            t.store_fake_ip,
            None,
            toggle(
                m,
                profile.and_then(|p| p.bool("store-fake-ip")).unwrap_or(false),
                set(&["profile", "store-fake-ip"]),
            ),
        ),
        line(
            m,
            t.unified_delay,
            Some(t.unified_delay_help),
            toggle(m, core.bool("unified-delay").unwrap_or(false), set(&["unified-delay"])),
        ),
        line(
            m,
            t.tcp_concurrent,
            Some(t.tcp_concurrent_help),
            toggle(m, core.bool("tcp-concurrent").unwrap_or(false), set(&["tcp-concurrent"])),
        ),
        line(
            m,
            t.no_keep_alive,
            None,
            toggle(m, core.bool("disable-keep-alive").unwrap_or(false), set(&["disable-keep-alive"])),
        ),
        line(
            m,
            t.keep_alive_interval,
            None,
            typed(m, Typed::KeepAliveInterval, &m.core_fields.keep_alive_interval, "", 96.0),
        ),
        line(
            m,
            t.keep_alive_idle,
            None,
            typed(m, Typed::KeepAliveIdle, &m.core_fields.keep_alive_idle, "", 96.0),
        ),
        line(
            m,
            t.fingerprint,
            None,
            styled(
                m,
                pick_list(fingerprints, chosen_fingerprint, move |name| {
                    let at = names_back.iter().position(|known| *known == name).unwrap_or(0);
                    core_action(CoreChange::Set(
                        &["global-client-fingerprint"],
                        Value::Text(FINGERPRINTS[at].into()),
                    ))
                }),
                160.0,
            ),
        ),
        line(
            m,
            t.outbound_interface,
            None,
            styled(
                m,
                pick_list(interfaces, Some(interface), move |name| {
                    let name = if name == off { String::new() } else { name };
                    core_action(CoreChange::Set(&["interface-name"], Value::Text(name)))
                }),
                240.0,
            ),
        ),
    ]
}

/// A drop-down list in the look of the text fields, with its menu in the look of the menus.
pub(super) fn styled<'a, T>(
    m: &Model,
    list: iced::widget::PickList<'a, T, Vec<T>, T, Action>,
    width: f32,
) -> View<'a>
where
    T: ToString + PartialEq + Clone + 'a,
{
    let look = m.look;
    list.text_size(13)
        .font(crate::ui::text::ONEST)
        .padding([7, 12])
        .width(width)
        .style(move |_, status| pick_list::Style {
            text_color: look.fg,
            placeholder_color: look.fg3,
            handle_color: look.fg3,
            background: look.field.into(),
            border: iced::border::rounded(10).width(1).color(
                if matches!(status, pick_list::Status::Opened { .. }) {
                    look.accent
                } else {
                    look.line_strong
                },
            ),
        })
        .menu_style(move |_| iced::overlay::menu::Style {
            background: look.menu.into(),
            border: iced::border::rounded(10).width(1).color(look.line_strong),
            text_color: look.fg,
            selected_text_color: look.fg,
            selected_background: look.wash(0.1).into(),
            shadow: look.menu_shadow,
        })
        .into()
}

/// The panels 1.5 offers, by name and download.
const PANELS: [(&str, &str); 5] = [
    ("zashboard", "https://github.com/Zephyruso/zashboard/releases/latest/download/dist.zip"),
    ("metacubexd", "https://github.com/MetaCubeX/metacubexd/archive/refs/heads/gh-pages.zip"),
    ("Yacd-meta", "https://github.com/MetaCubeX/Yacd-meta/archive/refs/heads/gh-pages.zip"),
    ("yacd", "https://github.com/haishanh/yacd/archive/refs/heads/gh-pages.zip"),
    ("Razord-meta", "https://github.com/MetaCubeX/Razord-meta/archive/refs/heads/gh-pages.zip"),
];

/// "host:port" or ":port"; empty turns the controller off.
pub fn valid_controller(text: &str) -> bool {
    text.is_empty()
        || text.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok_and(|port| port > 0))
}

/// The external controller: its address and secret, a web panel, and CORS.
fn controller(m: &Model) -> Vec<Row<'_>> {
    let (t, core, fields) = (m.t, &m.core.0, &m.core_fields);
    let saved = core.str("external-controller").unwrap_or_default();
    let note: Option<iced::Element<'_, Action>> = (fields.controller != saved).then(|| {
        if valid_controller(&fields.controller) {
            button(m, t.confirm, false, false, core_action(CoreChange::ConfirmController))
        } else {
            label(t.format_error).size(12.0, 16.0).color(m.look.bad).into()
        }
    });
    let address =
        before(note.into_iter().collect(), typed(m, Typed::Controller, &fields.controller, "", 200.0));
    let mut rows = vec![line(m, t.listen_address, None, address)];
    if saved.is_empty() {
        return rows;
    }
    let mut extras: Vec<iced::Element<'_, Action>> =
        vec![icon_button(m, Icon::Refresh, false, Some(core_action(CoreChange::NewSecret)), t.new_secret)];
    if fields.secret != core.str("secret").unwrap_or_default() {
        extras.push(button(m, t.confirm, false, false, core_action(CoreChange::ConfirmSecret)));
    }
    let secret = before(extras, typed(m, Typed::Secret, &fields.secret, "", 260.0));
    rows.push(line(m, t.access_secret, None, secret));
    let panel_on = core.str("external-ui") == Some("ui");
    rows.push(line(
        m,
        t.enable_panel,
        None,
        toggle(m, panel_on, |on| {
            core_action(CoreChange::Set(&["external-ui"], Value::Text(if on { "ui" } else { "" }.into())))
        }),
    ));
    if panel_on {
        let url = core.str("external-ui-url").unwrap_or_default();
        let chosen = PANELS.iter().find(|(_, link)| *link == url).map(|(name, _)| (*name).to_owned());
        let names: Vec<String> = PANELS.iter().map(|(name, _)| (*name).to_owned()).collect();
        let list = styled(
            m,
            pick_list(names, chosen, |name| {
                let link = PANELS.iter().find(|(known, _)| *known == name).map_or("", |(_, link)| link);
                core_action(CoreChange::Set(&["external-ui-url"], Value::Text(link.into())))
            }),
            160.0,
        );
        let buttons = row![
            button(
                m,
                t.update_panel,
                m.cores.busy.as_deref() == Some("panel"),
                false,
                core_action(CoreChange::UpdatePanel)
            ),
            button(m, t.open_in_browser, false, false, core_action(CoreChange::OpenPanel)),
            list
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        rows.push(line(m, t.panel, None, buttons));
    }
    let cors = core.map("external-controller-cors");
    let private = cors.and_then(|cors| cors.bool("allow-private-network")).unwrap_or(true);
    rows.push(line(
        m,
        t.allow_private_network,
        None,
        toggle(m, private, |on| {
            core_action(CoreChange::Set(
                &["external-controller-cors", "allow-private-network"],
                Value::Bool(on),
            ))
        }),
    ));
    let saved = joined(cors.and_then(|cors| cors.get("allow-origins")));
    let confirm = (fields.origins != saved).then(|| {
        iced::Element::from(button(m, t.confirm, false, false, core_action(CoreChange::ConfirmOrigins)))
    });
    let origins = before(confirm.into_iter().collect(), typed(m, Typed::Origins, &fields.origins, "", 320.0));
    rows.push(line(m, t.allowed_origins, None, origins));
    rows
}

/// A list from the core settings as one line, items split by commas.
pub fn joined(node: Option<&noctur_core::yaml::Node>) -> String {
    node.and_then(noctur_core::yaml::Node::as_seq)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_scalar().map(|s| s.text.clone()))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against saving an address the core refuses, which would leave it without a config.
    #[test]
    fn only_a_host_and_port_pass_as_a_controller_address() {
        assert!(valid_controller(""));
        assert!(valid_controller("127.0.0.1:9090"));
        assert!(valid_controller(":9090"));
        assert!(!valid_controller("127.0.0.1"));
        assert!(!valid_controller("127.0.0.1:"));
        assert!(!valid_controller("127.0.0.1:99999"));
        assert!(!valid_controller("localhost:0"));
    }
}
