//! What stands in the menu of the menu bar item and in the app's own menu, as plain data. menu_bar.rs makes
//! the system's menus from it.

use noctur_core::settings::app::Method;
use noctur_core::settings::core::Mode;

use crate::lang::fill;
use crate::model::{Action, Delay, Folder, Model, selected};

pub const REPOSITORY: &str = "https://github.com/derpcrawler/noctur";

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Item {
        text: String,
        key: Option<&'static str>,
        enabled: bool,
        action: Action,
    },
    /// One of a few, with a mark on the one in use. `note` is a second line under the text.
    Choice {
        text: String,
        note: String,
        chosen: bool,
        enabled: bool,
        action: Action,
    },
    Menu {
        text: String,
        note: String,
        entries: Vec<Entry>,
    },
    Line,
    /// Something the system does by itself, with the text it has in the user's language.
    System(Standard, &'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standard {
    Hide,
    HideOthers,
    ShowAll,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Minimize,
    Close,
    ToFront,
}

fn item(text: &str, action: Action) -> Entry {
    Entry::Item { text: text.into(), key: None, enabled: true, action }
}

fn keyed(text: &str, key: &'static str, action: Action) -> Entry {
    Entry::Item { text: text.into(), key: Some(key), enabled: true, action }
}

/// A setting's item in the menu bar's menu with the value in use: on macOS as its second line, on Windows,
/// whose menus have none, in brackets after the name.
fn with_value(name: &str, bracketed: &str, value: &str, entries: Vec<Entry>) -> Entry {
    if cfg!(target_os = "macos") {
        Entry::Menu { text: name.into(), note: value.into(), entries }
    } else {
        Entry::Menu { text: fill(bracketed, &[value]), note: String::new(), entries }
    }
}

/// The menu of the menu bar item: Show Window and Connect together, the groups, then the profiles, the
/// outbound mode and the connection, each with the one in use, then Restart and Quit.
pub fn bar(m: &Model, with_groups: bool) -> Vec<Entry> {
    let t = m.t;
    let mut menu = vec![
        item(t.show_window, Action::ShowWindow),
        // Off when Home's button is.
        Entry::Item {
            text: (if m.connected { t.disconnect } else { t.connect }).into(),
            key: None,
            enabled: m.can_toggle(),
            action: Action::Connect(!m.connected),
        },
    ];

    if with_groups && !m.groups.is_empty() {
        menu.push(Entry::Line);
        menu.extend(m.groups.iter().map(|group| {
            let name = &group.proxy.name;
            let mut entries = vec![item(t.retest, Action::TestGroup(name.clone())), Entry::Line];
            entries.extend(group.members.iter().map(|member| Entry::Choice {
                text: member.proxy.name.clone(),
                note: written(m, m.measured(member)),
                chosen: member.proxy.name == group.proxy.now,
                // Other groups pick their server themselves.
                enabled: group.proxy.kind == "Selector",
                action: Action::Choose { group: name.clone(), member: member.proxy.name.clone() },
            }));
            let delay = selected(group).map_or(String::new(), |member| written(m, m.measured(member)));
            let parts = [group.proxy.now.as_str(), &delay];
            let note = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
            Entry::Menu { text: name.clone(), note, entries }
        }));
    }

    menu.push(Entry::Line);
    let current = m.profile.as_ref().map(|profile| profile.id.as_str());
    let profiles = m.profiles.iter().map(|item| Entry::Choice {
        text: item.name.clone(),
        note: String::new(),
        chosen: current == Some(item.id.as_str()),
        enabled: true,
        action: Action::SelectProfile(item.id.clone()),
    });
    // The profile in use as the second line, on macOS; Windows's menus have none.
    let note =
        m.profile.as_ref().filter(|_| cfg!(target_os = "macos")).map_or(String::new(), |p| p.name.clone());
    menu.push(Entry::Menu { text: t.profiles.into(), note, entries: profiles.collect() });
    if m.profile.as_ref().is_none_or(|profile| profile.global_mode != Some(false)) {
        let mode = |text: &str, mode| Entry::Choice {
            text: text.into(),
            note: String::new(),
            chosen: m.mode == mode,
            enabled: true,
            action: Action::ChangeMode(mode),
        };
        let now = match m.mode {
            Mode::Rule => t.rule,
            Mode::Global => t.global,
            Mode::Direct => t.direct,
        };
        let modes = vec![mode(t.rule_mode, Mode::Rule), mode(t.global_mode, Mode::Global)];
        menu.push(with_value(t.outbound_mode_item, t.outbound_mode, now, modes));
    }
    let method = |text: &str, method| Entry::Choice {
        text: text.into(),
        note: String::new(),
        chosen: m.method == method,
        enabled: !(m.connected && method == Method::SysProxy && m.proxy_unusable),
        action: Action::ChangeMethod(method),
    };
    let now = if m.method == Method::Tun { t.tun } else { t.system_proxy };
    let methods = vec![method(t.tun, Method::Tun), method(t.system_proxy, Method::SysProxy)];
    menu.push(with_value(t.connection_item, t.connection_by, now, methods));
    // Without an icon in the Dock macOS shows no menu of the app, and the other systems have none.
    menu.push(Entry::Line);
    if cfg!(target_os = "macos") {
        menu.push(item(t.about_noctur, Action::About));
    }
    menu.extend([
        item(t.check_updates_item, Action::CheckForUpdate),
        item(t.settings_item, Action::Go(crate::model::Page::Settings)),
        Entry::Line,
        item(t.restart_app, Action::Restart),
        // Ctrl on Windows, as in 1.5: a Windows menu cannot show the Windows key, and drops the item.
        keyed(t.quit_noctur, "CmdOrCtrl+Q", Action::Quit),
    ]);
    menu
}

fn written(m: &Model, delay: Delay) -> String {
    match delay {
        Delay::None => String::new(),
        Delay::Direct => m.t.direct.into(),
        Delay::Timeout => m.t.timeout.into(),
        Delay::Of(ms) => format!("{ms} ms"),
    }
}

/// The app's own menu on macOS.
pub fn app(m: &Model) -> Vec<Entry> {
    use Standard::{Close, Copy, Cut, Hide, HideOthers, Minimize, Paste, SelectAll, ShowAll, ToFront};
    let t = m.t;
    let menu = |text: &str, entries| Entry::Menu { text: text.into(), note: String::new(), entries };
    vec![
        menu(
            "Noctur",
            vec![
                item(t.about_noctur, Action::About),
                item(t.check_updates_item, Action::CheckForUpdate),
                Entry::Line,
                keyed(t.settings_item, "Cmd+,", Action::Go(crate::model::Page::Settings)),
                Entry::Line,
                Entry::System(Hide, t.hide_noctur),
                Entry::System(HideOthers, t.hide_others),
                Entry::System(ShowAll, t.show_all),
                Entry::Line,
                item(t.restart_app, Action::Restart),
                keyed(t.quit_noctur, "Cmd+Q", Action::AskToQuit),
            ],
        ),
        menu(
            t.edit,
            vec![
                // For the editors; iced's text fields have no undo of their own.
                keyed(t.undo, "Cmd+Z", Action::Undo),
                keyed(t.redo, "Shift+Cmd+Z", Action::Redo),
                Entry::Line,
                Entry::System(Cut, t.cut),
                Entry::System(Copy, t.copy),
                Entry::System(Paste, t.paste),
                Entry::System(SelectAll, t.select_all),
            ],
        ),
        menu(
            t.window,
            vec![
                Entry::System(Minimize, t.minimize),
                Entry::System(Close, t.close),
                Entry::Line,
                Entry::System(ToFront, t.to_front),
            ],
        ),
        menu(
            t.help,
            vec![
                item(t.learn_more, Action::OpenLink(REPOSITORY.into())),
                item(t.report_issue, Action::OpenLink(format!("{REPOSITORY}/issues"))),
                Entry::Line,
                item(t.show_logs, Action::ShowFolder(Folder::Logs)),
                item(t.show_data, Action::ShowFolder(Folder::Data)),
            ],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(menu: &'a [Entry], name: &str) -> &'a Entry {
        let named = |entry: &&Entry| match entry {
            Entry::Item { text, .. } | Entry::Choice { text, .. } | Entry::Menu { text, .. } => text == name,
            _ => false,
        };
        menu.iter().find(named).unwrap()
    }

    // Guards against a group that shows its own test result, or none, where its server's is meant, and
    // against servers of a group that picks for itself offered as a choice.
    #[test]
    fn a_group_shows_its_server_and_the_delay() {
        let mut m = crate::sample::home(true);
        std::sync::Arc::make_mut(&mut m.groups[1].proxy).kind = "URLTest".into();
        m.connected = false;
        let menu = bar(&m, true);
        let Entry::Menu { note, entries, .. } = find(&menu, "Proxy") else { panic!() };
        assert_eq!(note, "⚡️ Fastest · 34 ms");
        assert!(matches!(&entries[2], Entry::Choice { chosen: true, enabled: true, .. }));
        let Entry::Menu { entries, .. } = find(&menu, "YouTube") else { panic!() };
        assert!(matches!(&entries[2], Entry::Choice { enabled: false, .. }));
        assert!(!bar(&m, false).iter().any(|e| matches!(e, Entry::Menu { text, .. } if text == "Proxy")));
    }

    // Guards against the menu bar's Connect working where Home's is off: with no profile it would connect an
    // empty config, and while a connection is being made it would start a second one.
    #[test]
    fn connect_is_off_when_homes_is() {
        let mut m = crate::sample::home(true);
        m.connected = false;
        let connect = |m: &Model| {
            bar(m, false).into_iter().find(|e| matches!(e, Entry::Item { action: Action::Connect(_), .. }))
        };
        assert!(matches!(connect(&m), Some(Entry::Item { enabled: true, .. })));
        m.has_profiles = false;
        assert!(matches!(connect(&m), Some(Entry::Item { enabled: false, .. })));
        m.has_profiles = true;
        m.busy = Some(crate::model::Busy::Connecting);
        assert!(matches!(connect(&m), Some(Entry::Item { enabled: false, .. })));
    }

    // Guards against an item that Windows leaves out of the menu by the clock: a shortcut with the Command
    // key alone means the Windows key there, which a Windows menu cannot show, so Quit went missing.
    #[test]
    fn the_menu_by_the_clock_has_shortcuts_windows_can_show() {
        fn keys(entries: &[Entry]) -> Vec<&'static str> {
            entries
                .iter()
                .flat_map(|entry| match entry {
                    Entry::Item { key: Some(key), .. } => vec![*key],
                    Entry::Menu { entries, .. } => keys(entries),
                    _ => Vec::new(),
                })
                .collect()
        }
        let m = crate::sample::home(true);
        let shortcuts = keys(&bar(&m, true));
        assert!(!shortcuts.is_empty());
        assert!(shortcuts.iter().all(|key| !key.starts_with("Cmd+")), "{shortcuts:?}");
    }
}
