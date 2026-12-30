//! Sample data for pictures and tests: what the preview of 1.5 shows with `?demo=readme`, so the two can
//! be laid side by side. No real server, address or account is in it.

use std::collections::HashMap;
use std::sync::Arc;

use noctur_core::address::AddressInfo;
use noctur_core::api::{DelayResult, Group, Member, Proxy, Traffic};
use noctur_core::profile::{ProfileItem, UserInfo};

use crate::lang;
use crate::model::{AddressTile, Change, Form, Model};
use crate::pictures::Picture;
use crate::ui::graph::{LENGTH, Speed};
use crate::ui::look::Look;

const FASTEST: &str = "⚡️ Fastest";
const SERVERS: [(&str, &str, u32); 6] = [
    ("🇯🇵 Tokyo — Hysteria2", "Hysteria2", 34),
    ("🇯🇵 Tokyo — Reality", "Vless", 53),
    ("🇸🇬 Singapore — Reality", "Vless", 71),
    ("🇺🇸 Los Angeles — Hysteria2", "Hysteria2", 124),
    ("🇬🇧 London — Reality", "Vless", 236),
    ("🇩🇪 Berlin — Hysteria2", "Hysteria2", 0),
];

macro_rules! sample_icon {
    ($name:literal) => {
        include_bytes!(concat!("../assets/sample/", $name, ".png"))
    };
}

/// The groups: the name, the server in use, the icon.
const GROUPS: [(&str, &str, &[u8]); 8] = [
    ("Proxy", FASTEST, sample_icon!("proxy")),
    ("YouTube", SERVERS[1].0, sample_icon!("youtube")),
    ("Streaming", SERVERS[1].0, sample_icon!("streaming")),
    ("Spotify", SERVERS[2].0, sample_icon!("spotify")),
    ("Discord", SERVERS[0].0, sample_icon!("discord")),
    ("Messengers", SERVERS[2].0, sample_icon!("messengers")),
    ("Apple", SERVERS[3].0, sample_icon!("apple")),
    ("Game clients", SERVERS[4].0, sample_icon!("game-clients")),
];

fn server((name, kind, delay): (&str, &str, u32)) -> Proxy {
    Proxy {
        name: name.into(),
        kind: kind.into(),
        history: vec![DelayResult { time: "2026-12-17T12:00:00Z".into(), delay }],
        ..Default::default()
    }
}

fn member(server: Proxy) -> Member {
    Member { proxy: server.into(), description: None, route_end: None, balanced: None }
}

/// Home, connected.
pub fn home(dark: bool) -> Model {
    let mut m = Model::new(Look::of(dark), lang::texts(Some("en-US"), None));
    let names: Vec<String> = SERVERS.iter().map(|server| server.0.into()).collect();
    for (i, (name, now, icon)) in GROUPS.into_iter().enumerate() {
        let mut members: Vec<Member> = SERVERS.map(|s| member(server(s))).into();
        let mut all = names.clone();
        if i == 0 {
            let fastest = Proxy {
                name: FASTEST.into(),
                kind: "URLTest".into(),
                now: SERVERS[0].0.into(),
                all: Some(names.clone()),
                ..Default::default()
            };
            members.insert(0, Member { route_end: Some(server(SERVERS[0]).into()), ..member(fastest) });
            all.insert(0, FASTEST.into());
        }
        let proxy = Proxy {
            name: name.into(),
            kind: "Selector".into(),
            now: now.into(),
            all: Some(all),
            icon: name.into(),
            ..Default::default()
        };
        m.groups.push(Group { proxy: proxy.into(), test_url: None, members });
        m.pictures.insert(name.into(), raster(icon));
    }

    const GB: i64 = 1024 * 1024 * 1024;
    m.now = 1_797_580_000_000;
    m.ready = true;
    m.has_profiles = true;
    let mut profile = ProfileItem::default();
    profile.id = "sample".into();
    profile.name = "My subscription".into();
    profile.url = Some("https://example.com/sub".into());
    profile.interval = 360;
    profile.verify = true;
    profile.auto_update = true;
    profile.updated = m.now - 5 * 60_000;
    profile.support_url = Some("https://example.com/support".into());
    profile.user_info = Some(UserInfo {
        upload: Some(0),
        download: Some(2409 * GB / 10),
        total: Some(500 * GB),
        expire: Some(m.now / 1000 + 40 * 24 * 3600 + 7200),
    });
    let mut local = ProfileItem::default();
    local.id = "local".into();
    local.name = "Local test.yaml".into();
    local.updated = m.now - 24 * 3_600_000;
    m.profiles = vec![profile.clone(), local];
    m.profile = Some(profile);
    m.connected = true;
    m.since = Some(m.now - 8_077_000);
    m.addresses_allowed = Some(true);
    let tile = |ip: &str, ipv6: &str, provider: &str, city: &str, country: &str, flag: &str| AddressTile {
        info: Some(AddressInfo {
            ip: ip.into(),
            ipv6: Some(ipv6.into()),
            provider: Some(provider.into()),
            city: Some(city.into()),
            country: Some(country.into()),
            flag: Some(flag.into()),
        }),
        ..Default::default()
    };
    m.direct = tile("72.229.xxx.xx", "2600:4040:xxxx:xxxx::xx", "Spectrum", "New York", "US", "🇺🇸");
    m.proxied = tile("45.76.xxx.xx", "2401:c080:xxxx:xxxx::x", "Vultr", "Tokyo", "Japan", "🇯🇵");
    m.connections = 4;
    m.speeds = (0..LENGTH as u64)
        .map(|i| {
            let wave = |n: u64| (i * n % 17 + i * i % 11) * 40_000;
            Speed { down: 1_100_000 + wave(5), up: 90_000 + wave(3) / 12 }
        })
        .collect();
    m.traffic =
        Traffic { down: 2_076_180, up: 167_936, down_total: 108 * 1024 * 1024, up_total: 3 * 1024 * 1024 };
    m
}

fn raster(png: &[u8]) -> Picture {
    let picture = ::image::load_from_memory(png).map(|picture| picture.to_rgba8()).unwrap_or_default();
    Picture::Raster(iced::widget::image::Handle::from_rgba(
        picture.width(),
        picture.height(),
        picture.into_raw(),
    ))
}

/// The states a page can be in, for pictures.
pub fn state(name: &str, dark: bool) -> Option<Model> {
    // Any state with Liquid Glass off, which draws as reduced motion does: its name and "-no-lens".
    if let Some(base) = name.strip_suffix("-no-lens") {
        let mut m = state(base, dark)?;
        m.app.0.set("liquidGlass", false);
        return Some(m);
    }
    let mut m = home(dark);
    match name {
        "home" => {}
        "windows-home" | "windows-profiles" | "windows-light" => {
            m.windows_frame = true;
            if name == "windows-profiles" {
                m.page = crate::model::Page::Profiles;
            }
        }
        "home-list" | "home-list-empty" => {
            m.app.0.set("homeGroups", "list");
            if name == "home-list" {
                m.live.take(connections(m.now), std::time::Instant::now());
            }
        }
        "home-minimal" | "home-minimal-off" | "home-minimal-bare" => {
            m.app.0.set("homeLayout", "minimal");
            if name != "home-minimal" {
                m.app.0.set("homeTraffic", false);
            }
            if name == "home-minimal-bare" {
                m.addresses_allowed = Some(false);
            }
        }
        "menu" => {
            m.menu = Some(crate::model::Menu {
                group: "Proxy".into(),
                at: iced::Point::new(307.0, 443.0),
                search: String::new(),
                focused: None,
                since: std::time::Instant::now(),
            });
        }
        // Home disconnected, also in the Void skin, and in Plain, which draws every glass without the lens.
        "disconnected" | "void" | "plain" => {
            match name {
                "void" => m.look = Look::skin(dark, crate::ui::look::Skin::Void, false),
                "plain" => m.look = Look::skin(dark, crate::ui::look::Skin::Eclipse, true),
                _ => {}
            }
            m.connected = false;
            m.since = None;
            m.speeds.clear();
            m.traffic = Traffic::default();
            m.connections = 0;
        }
        "ask" => m.addresses_allowed = None,
        "ending" => {
            let soon = m.now / 1000 + 2 * 24 * 3600 + 60;
            let info = m.profile.as_mut()?.user_info.as_mut()?;
            info.expire = Some(soon);
        }
        "timeout" => {
            m.fresh = SERVERS.iter().map(|s| (s.0.to_owned(), 0)).collect::<HashMap<_, _>>();
            m.fresh.insert(SERVERS[1].0.into(), 260);
            m.fresh.insert(SERVERS[2].0.into(), 420);
        }
        "toast" => {
            let error = noctur_core::Error::ProfileRejected("proxy 0: missing type".into());
            let message = crate::message::describe(&error, m.t, Some("https://example.com/support"))?;
            let notice = crate::message::Message {
                title: m.t.imported.into(),
                text: "My subscription".into(),
                support: None,
            };
            m.toasts.push(crate::model::Toast { id: 1, message: notice, problem: false });
            m.toasts.push(crate::model::Toast { id: 0, message, problem: true });
        }
        "quit" => m.question = Some(crate::model::Question::Quit),
        "import" | "import-http" | "import-long" => {
            let (url, name) = match name {
                "import-http" => ("http://panel.example.com/api/sub/token".into(), "My subscription".into()),
                // The longest server and name a link can bring.
                "import-long" => (
                    format!(
                        "https://panel.example.com.{}.example.net:8443/sub",
                        ["a"; 3].map(|a| a.repeat(63)).join(".")
                    ),
                    format!("{}…", "Subscription ".repeat(8).trim_end()),
                ),
                _ => (
                    "https://panel.example.com/api/sub/a-rather-long-token-that-does-not-fit".into(),
                    "My subscription".into(),
                ),
            };
            m.question = Some(crate::model::Question::Import { url, name: Some(name) });
        }
        "welcome" | "welcome-minimal" => {
            m.app.0.set(noctur_core::settings::app::CHOOSE_HOME, true);
            m.wants_minimal = name == "welcome-minimal";
        }
        "empty" | "profiles-empty" => {
            m.has_profiles = false;
            m.profile = None;
            m.profiles.clear();
            m.connected = false;
            m.groups.clear();
            m.connections = 0;
        }
        "profiles" => {}
        "home-updating" | "profiles-updating" => {
            if let Some(profile) = &m.profile {
                m.updating.insert(profile.id.clone());
            }
        }
        "profile-menu" => {
            m.profile_menu =
                Some(crate::model::ProfileMenu { id: "sample".into(), at: iced::Point::new(1129.0, 93.0) });
        }
        "delete" => {
            m.question = Some(crate::model::Question::DeleteProfile {
                id: "local".into(),
                name: "Local test.yaml".into(),
            });
        }
        "add" | "add-advanced" | "add-long" => {
            let mut form = Form::new();
            form.advanced = name == "add-advanced";
            if name == "add-long" {
                form.change(Change::Link(
                    "https://panel.example.com/api/sub/a-rather-long-token-that-goes-on".into(),
                ));
            }
            m.form = Some(form);
        }
        "add-local" => {
            let mut form = Form::new();
            form.advanced = true;
            form.change(Change::Local(true));
            form.text = Some(String::new());
            form.name = m.t.blank_profile.into();
            m.form = Some(form);
        }
        "edit" | "edit-bad-link" => {
            m.form = m.profile.as_ref().map(Form::of);
            if let Some(form) = m.form.as_mut().filter(|_| name == "edit-bad-link") {
                form.change(Change::Link("panel.example.com/sub".into()));
            }
        }
        "groups" => {}
        "groups-open" | "groups-open-single" | "groups-open-hidden" => {
            m.open_groups.insert("Proxy".into());
            m.view.server_lines = match name {
                "groups-open-single" => crate::model::Lines::Single,
                "groups-open-hidden" => crate::model::Lines::Hidden,
                _ => crate::model::Lines::Double,
            };
        }
        // An open group in the Void and Plain skins, and every group open in a profile with many.
        "groups-void" | "groups-plain" | "groups-many" => {
            match name {
                "groups-void" => m.look = Look::skin(dark, crate::ui::look::Skin::Void, false),
                "groups-plain" => m.look = Look::skin(dark, crate::ui::look::Skin::Eclipse, true),
                _ => {
                    let first = m.groups[0].clone();
                    m.groups = (0..40)
                        .map(|i| {
                            let mut group = first.clone();
                            Arc::make_mut(&mut group.proxy).name = format!("Group {i}");
                            group
                        })
                        .collect();
                }
            }
            for group in &m.groups {
                m.open_groups.insert(group.proxy.name.clone());
            }
            if name != "groups-many" {
                m.open_groups.retain(|group| group == "Proxy");
            }
        }
        // An automatic group with a server pinned, which marks it in amber.
        "groups-long" => {
            // A subscription with hundreds of servers.
            m.open_groups.insert("Proxy".into());
            let group = &mut m.groups[0];
            let one = group.members[1].clone();
            group.members.extend((1..=300).map(|n| {
                let mut proxy = (*one.proxy).clone();
                proxy.name = format!("Server {n}");
                noctur_core::api::Member { proxy: std::sync::Arc::new(proxy), ..one.clone() }
            }));
        }
        "groups-pinned" => {
            let group = &mut m.groups[0];
            let proxy = Arc::make_mut(&mut group.proxy);
            proxy.kind = "URLTest".into();
            proxy.fixed = SERVERS[2].0.into();
            proxy.now = SERVERS[2].0.into();
            m.open_groups.insert("Proxy".into());
        }
        "groups-settings" => m.group_settings = Some(crate::model::GroupFields::default()),
        "groups-direct" => m.mode = noctur_core::settings::core::Mode::Direct,
        "core" | "core-system" => {
            if name == "core-system" {
                m.app.0.set("core", "system");
                m.app.0.set("systemCorePath", "/opt/homebrew/bin/mihomo");
                m.cores.found = vec!["/opt/homebrew/bin/mihomo".into()];
            }
            m.cores.versions = Some(noctur_core::core::CoreVersions {
                active: None,
                downloaded: vec!["v1.19.30".into()],
                built_in: Some("v1.19.35".into()),
            });
            m.cores.newest = Some(Ok("v1.19.36".into()));
            m.cores.tun_rights =
                Some(noctur_core::platform::tun_rights::TunRights { in_use: true, other: false });
            m.cores.interfaces = vec!["en0".into(), "utun4".into()];
            m.core_fields.log_days = "7".into();
            m.core.0.set("external-controller", "127.0.0.1:9090");
            m.core.0.set("external-ui", "ui");
            m.core_fields.controller = "127.0.0.1:9090".into();
            m.core_fields.secret = "s3cret".into();
            mixed_port(&mut m, "7897");
        }
        "update" | "update-notes" | "update-downloading" => {
            m.update = Some(crate::model::UpdateLine {
                version: "1.6.1".into(),
                notes: "### New\n\n- macOS: native About and update windows.\n- Rules and Logs show their rows on one card.\n- Dark theme: text on the glass cards is easier to read over the bright part of the background.\n- Settings: Core Settings are in Advanced.\n\n### Fixed\n\n- Corrected texts in the Chinese translation.\n- Small interface improvements and tweaks.\n- Faster start.\n- Profiles can be dragged.\n- Less memory in the menu bar.\n- Fewer requests.".into(),
                page: "https://example.com/release".into(),
                installable: true,
                phase: if name == "update-downloading" {
                    crate::model::UpdatePhase::Downloading(42)
                } else {
                    crate::model::UpdatePhase::Offered
                },
                notes_open: name == "update-notes",
            });
        }
        "update-dialog" | "update-dialog-downloading" | "update-dialog-none" => {
            m = state(
                if name == "update-dialog-downloading" { "update-downloading" } else { "update" },
                dark,
            )?;
            m.page = crate::model::Page::Settings;
            m.update_check = Some(if name == "update-dialog-none" {
                crate::model::UpdateCheck::UpToDate
            } else {
                crate::model::UpdateCheck::Found
            });
        }
        "settings" => {}
        "settings-lan" | "settings-lan-typed" => {
            m.core.0.set("allow-lan", true);
            mixed_port(&mut m, if name == "settings-lan" { "7897" } else { "9977" });
        }
        "settings-shortcuts" => {
            m.app.0.set("showWindowShortcut", "Command+Shift+N");
            m.recording = Some(("triggerTunShortcut", "Ctrl+Alt+T".into()));
        }
        "settings-end" => m.section = 4,
        "attributions" => {}
        "connections"
        | "connections-process"
        | "connections-table"
        | "connections-table-full"
        | "connections-detail"
        | "connections-settings"
        | "connections-columns" => {
            m.live.take(connections(m.now), std::time::Instant::now());
            let safari = "/Applications/Safari.app/Contents/MacOS/Safari";
            match name {
                "connections-process" => m.seen.process = Some(safari.into()),
                "connections-table" => {
                    m.seen.process = Some(safari.into());
                    m.app.0.set("connectionViewMode", "table");
                }
                // More rows than the page holds, so the table scrolls.
                "connections-table-full" => {
                    let mut many = connections(m.now);
                    let one = many.connections[0].clone();
                    many.connections = (0..24)
                        .map(|i| noctur_core::api::Connection { id: format!("full-{i}"), ..one.clone() })
                        .collect();
                    m.live.take(many, std::time::Instant::now());
                    m.seen.process = Some(safari.into());
                    m.app.0.set("connectionViewMode", "table");
                }
                "connections-columns" => {
                    m.seen.process = Some(safari.into());
                    m.app.0.set("connectionViewMode", "table");
                    m.seen.column_menu = Some(iced::Point::new(760.0, 78.0));
                }
                "connections-detail" => {
                    m.seen.process = Some(safari.into());
                    m.seen.detail = m.live.active.first().cloned().map(Box::new);
                }
                "connections-settings" => m.seen.settings = Some(String::new()),
                _ => {}
            }
        }
        // With live speeds, from two lists a second apart, and a table of the columns with numbers.
        "connections-live" | "connections-process-live" | "connections-table-numbers" => {
            let then = std::time::Instant::now();
            let mut before = connections(m.now);
            let per_second = [(2_076_180, 41_000), (512, 0), (1_022_976, 167_936), (0, 0)];
            for (item, (down, up)) in before.connections.iter_mut().zip(per_second) {
                item.download -= down;
                item.upload -= up;
            }
            m.live.take(before, then);
            m.live.take(connections(m.now), then + std::time::Duration::from_secs(1));
            if name != "connections-live" {
                m.seen.process = Some("/Applications/Safari.app/Contents/MacOS/Safari".into());
            }
            if name == "connections-table-numbers" {
                m.app.0.set("connectionViewMode", "table");
                let columns = [
                    "host",
                    "sourceIP",
                    "destinationPort",
                    "downloadSpeed",
                    "uploadSpeed",
                    "download",
                    "upload",
                ];
                m.app.0.set(
                    "connectionTableColumns",
                    noctur_core::yaml::Node::Seq(columns.map(noctur_core::yaml::Node::from).into()),
                );
            }
        }
        "connections-empty" => {
            m.live.take(noctur_core::api::Connections::default(), std::time::Instant::now())
        }
        "logs" => {
            let lines = [
                ("info", "Start initial configuration in progress"),
                ("info", "Mixed(http+socks) proxy listening at: 127.0.0.1:7897"),
                ("warning", "dial Paris — Reality error: context deadline exceeded"),
                (
                    "info",
                    "[TCP] 198.18.0.1:52144 --> www.youtube.com:443 match DomainSuffix(youtube.com) using VPN[Paris — Reality]",
                ),
                ("error", "Proxy provider Netflix pull error: Get \"https://example.com/sub\": EOF"),
                ("debug", "[DNS] resolve www.youtube.com A from udp://1.1.1.1:53"),
            ];
            for (level, payload) in lines {
                m.logs.take(level.into(), payload.into(), "12/18/2026 12:25:10 AM".into());
            }
        }
        "logs-empty" => {}
        "editor" | "editor-problems" | "editor-changes" | "editor-pac" => {
            use crate::editor::{Document, Kind};
            use crate::model::{EditorView, Purpose};
            let text = "mixed-port: 7890\nmode: rule\n# Servers\nproxies:\n  - {name: Tokyo, type: socks5, server: 127.0.0.1, port: 1080}\n  - name: \"Berlin\"\n    type: ss\n    server: 1.2.3.4\n    port: 8388\n    cipher: nonsense\n    password: secret\nrules:\n  - DOMAIN-SUFFIX,example.com,Proxy\n  - MATCH,DIRECT\n";
            let (purpose, kind, title, text) = if name == "editor-pac" {
                (
                    Purpose::Pac,
                    Kind::Script,
                    m.t.edit_pac,
                    noctur_core::sysproxy::pac::DEFAULT_SCRIPT.to_owned(),
                )
            } else {
                (Purpose::ProfileFile("default".into()), Kind::Yaml, m.t.edit_subscription, text.to_owned())
            };
            let mut document = Document::new(&text, kind, false);
            let mut checked = None;
            if name == "editor-problems" {
                document.problems = crate::schema::check(&text, m.t);
                checked = Some(text.clone());
            }
            if name == "editor-changes" {
                document.original =
                    text.replace("mode: rule", "mode: global").replace("  - MATCH,DIRECT\n", "");
            }
            m.page = crate::model::Page::Profiles;
            m.editor = Some(EditorView {
                opened: crate::model::Opened::next(),
                purpose,
                title: title.into(),
                document: Some(document),
                note: None,
                busy: false,
                checked,
                changes: None,
                asking: false,
            });
        }
        "rule-editor"
        | "rule-editor-yaml"
        | "rule-editor-yaml-problem"
        | "rule-editor-ip"
        | "rule-editor-discard" => {
            use noctur_core::yaml::parse_map;
            let profile = parse_map("proxies:\n  - {name: Tokyo, type: socks5, server: 127.0.0.1, port: 1080}\nproxy-groups:\n  - {name: Proxy, type: select, proxies: [Tokyo, DIRECT]}\nrules:\n  - DOMAIN-SUFFIX,google.com,Proxy\n  - GEOIP,CN,DIRECT\n  - AND,((DOMAIN,baidu.com),(NETWORK,UDP)),REJECT\n  - MATCH,Proxy\n").unwrap();
            let changes = parse_map("prepend:\n  - DOMAIN,example.com,DIRECT\nappend:\n  - DOMAIN-KEYWORD,ads,REJECT\ndelete:\n  - GEOIP,CN,DIRECT\n").unwrap();
            let rules = crate::rule_list::profile_rules(&profile);
            let items = crate::rule_list::load(&rules, &changes);
            let mut editor = crate::model::RuleEditor {
                opened: crate::model::Opened::next(),
                id: "default".into(),
                items,
                profile: rules,
                targets: crate::rule_list::targets(&profile),
                kind: "DOMAIN",
                payload: String::new(),
                target: "DIRECT".into(),
                no_resolve: false,
                src: false,
                search: String::new(),
                scrolled: 0.0,
                open: None,
                instructions: false,
                yaml: None,
                load_error: None,
                raw: String::new(),
                busy: false,
                undo: Vec::new(),
                redo: Vec::new(),
                asking: false,
            };
            // Cancel after a change.
            if name == "rule-editor-discard" {
                editor.undo.push(editor.items.clone());
                editor.asking = true;
            }
            if name == "rule-editor-yaml" || name == "rule-editor-yaml-problem" {
                let text = crate::rule_list::save(&editor.items);
                let mut document = crate::editor::Document::new(&text, crate::editor::Kind::Yaml, false);
                if name == "rule-editor-yaml-problem" {
                    document.problems = vec![crate::editor::Problem {
                        line: 3,
                        message: "did not find expected node content".into(),
                    }];
                }
                editor.yaml = Some(document);
            }
            if name == "rule-editor-ip" {
                editor.kind = "IP-CIDR";
                editor.payload = "10.0.0".into();
                editor.open = Some(crate::model::Pick::Target);
                editor.instructions = true;
            }
            m.page = crate::model::Page::Profiles;
            m.rule_editor = Some(editor);
        }
        "resources-viewer" => {
            use crate::editor::{Document, Kind};
            m.page = crate::model::Page::Resources;
            let text = "payload:\n  - '+.doubleclick.net'\n  - '+.googlesyndication.com'\n  - '+.adservice.google.com'\n";
            m.editor = Some(crate::model::EditorView {
                opened: crate::model::Opened::next(),
                purpose: crate::model::Purpose::Provider(None),
                title: "ads".into(),
                document: Some(Document::new(text, Kind::Yaml, true)),
                note: None,
                busy: false,
                checked: None,
                changes: None,
                asking: false,
            });
        }
        "sysproxy" | "sysproxy-pac" | "tun" | "tun-discard" | "dns" | "sniffer" => {
            use crate::drafts::{Field, Sheet};
            let sheet = match name {
                "tun" | "tun-discard" => Sheet::Tun,
                "dns" => Sheet::Dns,
                "sniffer" => Sheet::Sniffer,
                _ => Sheet::SysProxy,
            };
            let mut draft = crate::drafts::read(sheet, &m.app, &m.core);
            draft.changed = false;
            if name == "sysproxy-pac" {
                draft.set("mode", Field::Text("auto".into()));
            }
            if name == "tun-discard" {
                draft.set("mtu", Field::Text("1400".into()));
                m.leaving = Some(crate::model::Page::Settings);
            }

            m.page = match sheet {
                Sheet::Tun => crate::model::Page::Tun,
                Sheet::Dns => crate::model::Page::Dns,
                Sheet::Sniffer => crate::model::Page::Sniffer,
                Sheet::SysProxy => crate::model::Page::SysProxy,
            };
            m.draft = Some(draft);
        }
        "rules-empty" => m.rules = Some(Vec::new()),
        "groups-empty" => m.groups.clear(),
        "rules" => {
            let rule = |kind: &str, payload: &str, proxy: &str| noctur_core::api::Rule {
                kind: kind.into(),
                payload: payload.into(),
                proxy: proxy.into(),
                size: -1,
            };
            m.rules = Some(vec![
                rule("DomainSuffix", "youtube.com", "Proxy"),
                rule("DomainSuffix", "googlevideo.com", "Proxy"),
                rule("DomainKeyword", "telegram", "Telegram"),
                rule("GeoSite", "category-ru", "DIRECT"),
                rule("GeoIP", "RU", "DIRECT"),
                rule("DomainSuffix", "netflix.com", "Netflix"),
                rule("DomainSuffix", "discord.com", "Discord"),
                rule("IPCIDR", "91.108.4.0/22", "Telegram"),
                rule("ProcessName", "Steam", "DIRECT"),
                rule("Match", "", "Proxy"),
            ]);
        }
        "resources" | "resources-end" => {
            let ago = |minutes: i64| {
                chrono::DateTime::from_timestamp_millis(m.now - minutes * 60_000).map(|at| at.to_rfc3339())
            };
            let res = &mut m.resources;
            res.links = std::array::from_fn(|at| crate::page::GEO_LINKS[at].1.to_owned());
            res.interval = "24".into();
            res.proxies = vec![
                noctur_core::api::ProxyProvider {
                    name: "Local".into(),
                    source: "File".into(),
                    proxies: vec![Default::default(); 3],
                    updated_at: ago(60),
                    traffic: None,
                },
                noctur_core::api::ProxyProvider {
                    name: "Main".into(),
                    source: "HTTP".into(),
                    proxies: vec![Default::default(); 12],
                    updated_at: ago(5),
                    traffic: Some(noctur_core::api::ProviderTraffic {
                        upload: 1_073_741_824,
                        download: 21_474_836_480,
                        total: 107_374_182_400,
                        expire: 1_800_000_000,
                    }),
                },
            ];
            res.rules = vec![
                noctur_core::api::RuleProvider {
                    name: "cn".into(),
                    behavior: "IPCIDR".into(),
                    format: "MrsRule".into(),
                    rule_count: 8603,
                    source: "File".into(),
                    updated_at: ago(180),
                },
                noctur_core::api::RuleProvider {
                    name: "ads".into(),
                    behavior: "Domain".into(),
                    format: "YamlRule".into(),
                    rule_count: 41250,
                    source: "HTTP".into(),
                    updated_at: ago(5),
                },
            ];
        }
        _ => return None,
    }
    if name.starts_with("profile")
        || ["add", "add-advanced", "add-long", "add-local", "edit", "edit-bad-link", "delete"].contains(&name)
    {
        m.page = crate::model::Page::Profiles;
    }
    if name.starts_with("core") {
        m.page = crate::model::Page::Core;
    }
    if name == "attributions" {
        m.page = crate::model::Page::Attributions;
    }
    if name.starts_with("settings") {
        m.page = crate::model::Page::Settings;
    }
    if name.starts_with("connections") {
        m.page = crate::model::Page::Connections;
    }
    if name.starts_with("rules") {
        m.page = crate::model::Page::Rules;
    }
    if name.starts_with("resources") {
        m.page = crate::model::Page::Resources;
    }
    if name.starts_with("logs") {
        m.page = crate::model::Page::Logs;
    }
    if name.starts_with("groups") {
        m.page = crate::model::Page::ProxyGroups;
    }
    Some(m)
}

/// The connections of 1.5's preview: two of Safari, one of Telegram, one of Discord, a minute old.
pub fn connections(now: i64) -> noctur_core::api::Connections {
    let start =
        chrono::DateTime::from_timestamp_millis(now - 60_000).map(|at| at.to_rfc3339()).unwrap_or_default();
    let connection = |id: &str, process: &str, host: &str, chain: &str, up: u64, down: u64| {
        let mut item = noctur_core::api::Connection {
            id: id.into(),
            upload: up,
            download: down,
            start: start.clone(),
            chains: vec![chain.into(), "VPN".into()],
            rule: "DomainSuffix".into(),
            rule_payload: host.into(),
            ..Default::default()
        };
        let info = &mut item.metadata;
        info.network = "tcp".into();
        info.kind = "Tun".into();
        info.source_ip = "198.18.0.1".into();
        info.destination_ip = "142.250.74.46".into();
        info.destination_geo_ip = vec!["US".into()];
        info.destination_ip_asn = "AS15169".into();
        info.source_port = "52144".into();
        info.destination_port = "443".into();
        info.inbound_name = "tun".into();
        info.host = host.into();
        info.dns_mode = "fake-ip".into();
        info.uid = 501;
        info.process = process.into();
        info.process_path = format!("/Applications/{process}.app/Contents/MacOS/{process}");
        item
    };
    let paris = "Paris — Reality";
    noctur_core::api::Connections {
        download_total: 98_000_000,
        upload_total: 5_900_000,
        memory: 0,
        connections: vec![
            connection("1", "Safari", "www.youtube.com", paris, 312_000, 38_100_000),
            connection("2", "Safari", "i.ytimg.com", paris, 41_000, 4_600_000),
            connection("3", "Telegram", "api.telegram.org", "Helsinki — Reality", 3_400_000, 28_100_000),
            connection("4", "Discord", "gateway.discord.gg", paris, 860_000, 6_200_000),
        ],
    }
}

impl Model {
    /// The same in another language.
    pub fn in_language(mut self, language: &str) -> Self {
        self.t = lang::texts(Some(language), None);
        self
    }
}

/// The core on mixed port 7897, with `typed` in the port's field.
fn mixed_port(m: &mut Model, typed: &str) {
    m.core_fields.ports = ["0".into(), "0".into(), "0".into(), "0".into(), typed.into()];
    m.cores.ports = noctur_core::config::ports::PORT_KEYS
        .iter()
        .map(|key| noctur_core::config::ports::Port {
            key,
            value: if *key == "mixed-port" { 7897 } else { 0 },
            in_profile: None,
            from_profile: false,
        })
        .collect();
}
