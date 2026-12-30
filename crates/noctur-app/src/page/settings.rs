//! Settings: an index of its sections on the left, and the sections in cards of rows.

use iced::widget::{Space, column, container, row, scrollable, space, stack, tooltip};
use iced::{Alignment, Length, Padding};
use noctur_core::settings::app::Method;

use super::{HEADER, View, header, icon_button, scroll_bar, segmented};
use crate::model::{Action, DockIcon, Model, Page, Typed, Value};
use crate::ui::glass::{Background, card};
use crate::ui::icon::{Icon, icon};
use crate::ui::look::{Look, Skin};
use crate::ui::press::press;
use crate::ui::switch::switch;
use crate::ui::text::{Face, label};

/// The list's name for iced, to scroll it.
pub const LIST: &str = "settings";
const PAGE: &str = "https://github.com/derpcrawler/noctur";

const SIDE: f32 = 22.0;
const INDEX: f32 = 170.0;
const INDEX_GAP: f32 = 18.0;
const ROW: f32 = 48.0;
/// A section's title with the space under it, and the space after its card.
const TITLE: f32 = 22.0;
const AFTER: f32 = 18.0;
/// The card's edge above and below its rows.
const EDGE: f32 = 2.0;
/// The skin's row, with its three pictures, and the room its label takes.
const SKIN_ROW: f32 = 100.0;
const SKIN_LABEL: f32 = 72.0;

/// A row and its height, so that the page knows where each section starts.
pub(super) struct Row<'a> {
    pub view: View<'a>,
    pub height: f32,
}

pub(super) struct Section<'a> {
    pub title: &'a str,
    pub rows: Vec<Row<'a>>,
    /// Text under the card.
    pub after: Option<View<'a>>,
}

pub fn page(m: &Model) -> View<'_> {
    let top = header(
        m,
        m.t.settings_title,
        vec![icon_button(m, Icon::Github, false, Some(Action::OpenLink(PAGE.into())), m.t.github)],
    );
    let sections = sections(m);
    let index = index(m, &sections);
    let look = m.look;
    let body = list_of(m, sections);
    let list = scrollable(body.padding(Padding { top: HEADER, right: SIDE, bottom: 0.0, left: super::ROOM }))
        .id(LIST)
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))
        .style(move |_, status| scroll_bar(look.fg, status))
        .on_scroll(|view| {
            let end = view.content_bounds().height - view.bounds().height;
            Action::SettingsScrolled(view.absolute_offset().y, end)
        })
        .height(Length::Fill);
    // The list scrolls under the title. The index lies over the band with the title, so that the band
    // spans the page.
    let list =
        row![space().width(INDEX), list].spacing(INDEX_GAP - super::ROOM).padding(Padding::ZERO.left(SIDE));
    let index = container(index).padding(Padding::ZERO.top(super::ROOM).left(SIDE));
    let top: View = column![top, index].into();
    super::under_top(m, top, HEADER - super::ROOM, list)
}

/// The sections under each other: a title in capitals, the card, and what stands under it.
pub(super) fn list_of<'a>(m: &'a Model, sections: Vec<Section<'a>>) -> iced::widget::Column<'a, Action> {
    let look = m.look;
    let mut body = column![];
    for section in sections {
        let title = label(section.title.to_uppercase())
            .face(Face::Mono)
            .weight(iced::font::Weight::Semibold)
            .size(11.0, 14.0)
            .color(if look.dark { look.loose_strong } else { look.fg2 })
            .shadowed(look.dark);
        body = body.push(container(title).padding(Padding { top: 0.0, right: 0.0, bottom: 8.0, left: 4.0 }));
        body = body.push(rows_card(m, section.rows));
        body = body.push(section.after.map(|after| container(after).padding(Padding::ZERO.top(12).left(4))));
        body = body.push(space().height(AFTER));
    }
    body
}

/// The index: the section at the top of the page is marked.
/// The index: a menu as the sidebar's, on the page, as 1.5.5's (its glass and lens included).
fn index<'a>(m: &Model, sections: &[Section<'a>]) -> View<'a> {
    let look = m.look;
    let menu = sections.iter().fold(
        crate::ui::choice::rows(look, 32.75, Some(m.section), Action::GoToSection)
            .on(crate::ui::glass::PAGE)
            .corner(8.0),
        |menu, section| {
            let text =
                label(section.title).medium().size(12.5, 18.75).width(Length::Fill).shadowed(look.dark);
            menu.push(container(text).padding([0, 10]), true)
        },
    );
    container(menu)
        .width(INDEX)
        .style(move |_| container::Style { text_color: Some(look.fg2), ..Default::default() })
        .into()
}

/// Where each section starts in the scrolled list, and where the list ends.
fn layout(m: &Model) -> (Vec<f32>, f32) {
    let mut y = 0.0;
    let tops = sections(m)
        .iter()
        .map(|section| {
            let top = y;
            // No line under the last row.
            let rows: f32 = section.rows.iter().map(|row| row.height).sum::<f32>() - 1.0 + 2.0 * EDGE;
            let after = if section.after.is_some() { 12.0 + 2.0 * 18.0 } else { 0.0 };
            y += TITLE + rows + after + AFTER;
            top
        })
        .collect();
    (tops, y)
}

#[cfg(test)]
fn section_tops(m: &Model) -> Vec<f32> {
    layout(m).0
}

/// How far the list scrolls at most: it ends at the bottom of the window. The list says it itself once it was
/// scrolled; before that it is worked out, and texts of another length can put it a little off.
fn bottom(m: &Model, total: f32) -> f32 {
    if let Some(end) = m.settings_end {
        return end;
    }
    let shown = m.size.height - HEADER + super::ROOM;
    (super::ROOM + total - shown).max(0.0)
}

/// The section at the top of the page after the list was scrolled to `at`: the last whose title has
/// passed, or the last one when the list is at its end.
fn section_at(m: &Model, at: f32) -> usize {
    let (tops, total) = layout(m);
    if at > 0.0 && at >= bottom(m, total) - 4.0 {
        return tops.len().saturating_sub(1);
    }
    tops.iter().rposition(|top| *top <= at + 40.0).unwrap_or(0)
}

/// A click on a section in the index: the section is shown as chosen, and the list goes to where it
/// starts, or as far as it can. The answer is that place.
pub fn go_to_section(m: &mut Model, at: usize) -> f32 {
    let (tops, total) = layout(m);
    let target = tops.get(at).copied().unwrap_or(0.0).min(bottom(m, total));
    m.section = at;
    // Already there, the list does not move and says nothing.
    let landed = ((target - m.settings_scrolled).abs() < 1.0).then_some(target);
    m.section_jump = Some(crate::model::Jump { section: at, landed });
    target
}

/// The list was scrolled to `at`. A section chosen in the index stays chosen while the list stays where
/// the click put it: near the end the list cannot bring a short section to the top, so the place alone
/// would name the one above it.
pub fn scrolled(m: &mut Model, at: f32, end: f32) {
    m.settings_scrolled = at;
    m.settings_end = Some(end);
    match &mut m.section_jump {
        Some(jump) if jump.landed.is_none() => {
            jump.landed = Some(at);
            m.section = jump.section;
        }
        Some(jump) if jump.landed.is_some_and(|landed| (landed - at).abs() < 1.0) => m.section = jump.section,
        _ => {
            m.section_jump = None;
            m.section = section_at(m, at);
        }
    }
}

pub(super) fn rows_card<'a>(m: &'a Model, rows: Vec<Row<'a>>) -> View<'a> {
    let look = m.look;
    let count = rows.len();
    let mut list = column![].padding([EDGE, 0.0]);
    for (i, row) in rows.into_iter().enumerate() {
        list = list.push(row.view);
        if i + 1 < count {
            list = list.push(super::divider(look));
        }
    }
    card(look, &m.clock, list).into()
}

/// A row: the name, maybe with a question mark that explains it, and the control at the right edge.
pub(super) fn line<'a>(
    m: &Model,
    name: &'a str,
    help: Option<&'a str>,
    control: impl Into<View<'a>>,
) -> Row<'a> {
    let look = m.look;
    let mut title = row![label(name).medium().size(13.0, 19.5).color(look.fg)].align_y(Alignment::Center);
    if let Some(help) = help {
        let sign = container(icon(Icon::Help, 16.0).color(look.fg3)).center(28);
        title = title.push(space().width(6)).push(tooltip(sign, tip(m, help), tooltip::Position::Top));
    }
    let view = row![title, Space::new().width(Length::Fill), control.into()]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([0, 14])
        .height(ROW);
    Row { view: view.into(), height: ROW + 1.0 }
}

/// A row whose name has a gear that opens the page of its settings, as in 1.5.
fn line_to<'a>(m: &Model, name: &'a str, page: Page, control: impl Into<View<'a>>) -> Row<'a> {
    let look = m.look;
    let gear = press(look, icon(Icon::Gear, 16.0))
        .width(28)
        .height(28)
        .radius(8.0)
        .ink(look.fg2, look.fg)
        .on_press(Action::Go(page));
    let title = row![label(name).medium().size(13.0, 19.5).color(look.fg), space().width(6), gear]
        .align_y(Alignment::Center);
    let view = row![title, Space::new().width(Length::Fill), control.into()]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([0, 14])
        .height(ROW);
    Row { view: view.into(), height: ROW + 1.0 }
}

pub(super) fn tip<'a>(m: &Model, text: impl Into<std::borrow::Cow<'a, str>>) -> View<'a> {
    let look = m.look;
    container(label(text).size(12.0, 16.0).color(look.fg).wrapped().width(Length::Fixed(280.0)))
        .padding([6, 10])
        .style(move |_| container::Style {
            background: Some(look.menu.into()),
            border: iced::border::rounded(8).width(1).color(look.line_strong),
            shadow: look.menu_shadow,
            ..Default::default()
        })
        .into()
}

pub(super) fn toggle<'a>(m: &Model, on: bool, change: impl Fn(bool) -> Action + 'a) -> View<'a> {
    switch(m.look, on, m.look.accent, false, Some(change)).into()
}

/// A switch for one of the app's settings.
pub(super) fn flag<'a>(m: &Model, key: &'static str) -> View<'a> {
    toggle(m, m.app.flag(key), move |on| Action::Set(key, Value::Bool(on)))
}

/// A switch for a setting that 1.5 counts as on until it is turned off.
pub(super) fn flag_on<'a>(m: &Model, key: &'static str) -> View<'a> {
    toggle(m, m.app.0.bool(key) != Some(false), move |on| Action::Set(key, Value::Bool(on)))
}

pub(super) fn button<'a>(m: &Model, text: &'a str, busy: bool, danger: bool, action: Action) -> View<'a> {
    let look = m.look;
    let ink = if danger { look.bad_text } else { look.fg };
    let content = row![]
        .spacing(6)
        .align_y(Alignment::Center)
        .push(busy.then(|| icon(Icon::Spinner, 12.0).spinning(true)))
        .push(label(text).medium().size(13.0, 18.0));
    press(look, content)
        .glass()
        .ink(ink, ink)
        .height(28)
        .padding([0, 12])
        .on_press_maybe((!busy).then_some(action))
        .into()
}

pub(super) fn value<'a>(m: &Model, text: String) -> View<'a> {
    label(text).face(Face::Fixed).size(13.0, 18.0).color(m.look.fg2).into()
}

fn sections(m: &Model) -> Vec<Section<'_>> {
    let t = m.t;
    vec![
        Section { title: t.section_connection, rows: connection(m), after: None },
        Section { title: t.section_general, rows: general(m), after: None },
        Section { title: t.section_appearance, rows: appearance(m), after: None },
        Section { title: t.section_advanced, rows: advanced(m), after: None },
        Section {
            title: t.section_shortcuts,
            rows: shortcuts(m),
            after: crate::system::under_wayland()
                .then(|| label(t.shortcuts_wayland).size(12.0, 18.0).color(m.look.fg3).wrapped().into()),
        },
        Section { title: t.section_about, rows: about(m), after: None },
    ]
}

fn connection(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let methods = [Method::Tun, Method::SysProxy];
    let chosen = methods.iter().position(|method| *method == m.method);
    let on = |method: Method| m.connected && m.method == method;
    let mut proxy = switch(
        m.look,
        on(Method::SysProxy),
        m.look.accent,
        false,
        Some(|on| Action::UseMethod(Method::SysProxy, on)),
    );
    if m.proxy_unusable && !on(Method::SysProxy) {
        proxy = switch(m.look, false, m.look.accent, false, None::<fn(bool) -> Action>);
    }
    vec![
        line(
            m,
            t.main_switch,
            None,
            segmented(m, vec![t.tun, t.system_proxy], chosen, move |at| Action::ChangeMethod(methods[at])),
        ),
        line_to(m, t.tun, Page::Tun, toggle(m, on(Method::Tun), |on| Action::UseMethod(Method::Tun, on))),
        line_to(m, t.system_proxy, Page::SysProxy, proxy),
    ]
}

fn general(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let languages = ["en-US", "ru-RU", "zh-CN"];
    let language = Some(t.language as usize);
    let login = switch(
        m.look,
        m.starts_at_login.unwrap_or(false),
        m.look.accent,
        m.starts_at_login.is_none(),
        Some(Action::StartAtLogin),
    );
    vec![
        line(m, t.auto_start, None, login),
        line(m, t.silent_start, None, flag(m, "silentStart")),
        line(m, t.check_versions, None, flag_on(m, "checkUpdates")),
        line(
            m,
            t.language_label,
            None,
            segmented(m, vec!["English", "Русский", "简体中文"], language, move |at| {
                Action::Set("language", Value::Text(languages[at].into()))
            }),
        ),
    ]
}

fn appearance(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let themes = ["system", "dark", "light"];
    let theme = m
        .app
        .0
        .str("appTheme")
        .and_then(|theme| themes.iter().position(|known| *known == theme))
        .unwrap_or(0);
    let flat = m.look.flat();
    let mut rows = vec![
        line(
            m,
            t.theme,
            None,
            segmented(m, vec![t.theme_auto, t.theme_dark, t.theme_light], Some(theme), move |at| {
                Action::Set("appTheme", Value::Text(themes[at].into()))
            }),
        ),
        Row { view: skins(m), height: SKIN_ROW + 1.0 },
    ];
    // 1.5.5's switch: off, and cannot be turned on, on Plain, which has no moving background to bend.
    let liquid = if flat {
        switch(m.look, false, m.look.accent, false, None::<fn(bool) -> Action>).into()
    } else {
        flag_on(m, "liquidGlass")
    };
    rows.push(line(m, t.liquid_glass, Some(t.liquid_glass_help), liquid));
    if !flat {
        rows.push(frame_rate(m));
    }
    let minimal = m.app.0.str("homeLayout") == Some("minimal");
    rows.push(line(
        m,
        t.home_layout,
        None,
        segmented(m, vec![t.layout_full, t.layout_minimal], Some(usize::from(minimal)), |at| {
            Action::Set("homeLayout", Value::Text(if at == 0 { "full" } else { "minimal" }.into()))
        }),
    ));
    if !minimal {
        let list = m.app.0.str("homeGroups") == Some("list");
        rows.push(line(
            m,
            t.home_groups,
            None,
            segmented(m, vec![t.groups_tiles, t.groups_list], Some(usize::from(list)), |at| {
                Action::Set("homeGroups", Value::Text(if at == 0 { "tiles" } else { "list" }.into()))
            }),
        ));
    }
    rows.extend([
        line(
            m,
            t.addresses_home,
            Some(t.addresses_help),
            toggle(m, m.addresses_allowed == Some(true), |on| Action::Set("addressLookup", Value::Bool(on))),
        ),
        line(m, t.traffic_home, None, flag_on(m, "homeTraffic")),
        line(m, t.nav_icons, None, flag(m, "navIcons")),
        line(
            m,
            t.show_tray,
            None,
            toggle(m, !m.app.flag("disableTray"), |on| Action::Set("disableTray", Value::Bool(!on))),
        ),
    ]);
    if !m.app.flag("disableTray") {
        rows.push(line(m, t.tray_servers, None, flag(m, "proxyInTray")));
    }
    if cfg!(target_os = "macos") {
        let choices = DockIcon::ALL.map(DockIcon::name);
        let chosen = DockIcon::ALL.iter().position(|choice| *choice == DockIcon::read(&m.app));
        rows.push(line(
            m,
            t.dock_icon,
            Some(t.dock_help),
            segmented(m, vec![t.dock_always, t.dock_window, t.dock_never], chosen, move |at| {
                Action::Set("dockIcon", Value::Text(choices[at].into()))
            }),
        ));
    }
    rows.push(line(m, t.on_top, None, toggle(m, m.on_top, Action::OnTop)));
    rows
}

/// Eclipse and Void with their moving backgrounds, and Plain: the page colour of the skin last chosen.
fn skins(m: &Model) -> View<'_> {
    let look = m.look;
    let skin = if m.app.0.str("palette") == Some("void") { Skin::Void } else { Skin::Eclipse };
    let flat = look.flat();
    let choices = [
        (
            "Eclipse",
            Look::skin(look.dark, Skin::Eclipse, false),
            !flat && skin == Skin::Eclipse,
            Some(Skin::Eclipse),
        ),
        ("Void", Look::skin(look.dark, Skin::Void, false), !flat && skin == Skin::Void, Some(Skin::Void)),
        (m.t.skin_plain, Look::skin(look.dark, skin, true), flat, None),
    ];
    // As wide as 1.5's, narrower where the window leaves less room: the card's inside, less the label.
    let inside =
        m.size.width - super::SIDEBAR - SIDE - INDEX - (INDEX_GAP - super::ROOM) - super::ROOM - SIDE;
    let width = ((inside - 2.0 * 14.0 - SKIN_LABEL - 2.0 * 8.0) / 3.0).clamp(72.0, 112.0);
    let mut pictures = row![].spacing(8);
    for (name, shown, chosen, pick) in choices {
        let picture = container(Background::picture(shown, m.clock.clone(), 10.0)).width(width).height(56);
        let frame = container(space().width(width).height(56)).style(move |_| container::Style {
            border: iced::border::rounded(10).width(if chosen { 2.0 } else { 1.0 }).color(if chosen {
                look.accent
            } else {
                look.line_strong
            }),
            ..Default::default()
        });
        let words = label(name).size(12.0, 16.0).color(if chosen { look.fg } else { look.fg2 });
        let choice = column![stack![picture, frame], words].spacing(6).align_x(Alignment::Center);
        pictures = pictures.push(press(look, choice).radius(10.0).tint(0.0).on_press(Action::Skin(pick)));
    }
    row![label(m.t.skin).medium().size(13.0, 19.5).color(look.fg), Space::new().width(Length::Fill), pictures]
        .align_y(Alignment::Center)
        .padding([0, 14])
        .height(SKIN_ROW)
        .into()
}

fn frame_rate(m: &Model) -> Row<'_> {
    let t = m.t;
    const PRESETS: [u32; 3] = [24, 30, 60];
    let custom = m.fields.fps.is_some();
    let chosen = if custom { 3 } else { PRESETS.iter().position(|fps| *fps == m.fps).unwrap_or(0) };
    let choice =
        segmented(m, vec!["24", "30", "60", t.fps_custom], Some(chosen), move |at| match PRESETS.get(at) {
            Some(fps) => Action::Set("backgroundFps", Value::Number((*fps).into())),
            None => Action::Type(Typed::Fps, String::new()),
        });
    let mut control = row![].spacing(8).align_y(Alignment::Center);
    if let Some(text) = &m.fields.fps {
        control = control.push(typed(m, Typed::Fps, text, t.fps_unit, 96.0));
    }
    line(m, t.fps, None, control.push(choice))
}

/// A field for a number or a list, with its unit after it.
pub(super) fn typed<'a>(m: &Model, which: Typed, text: &'a str, unit: &'a str, width: f32) -> View<'a> {
    let look = m.look;
    let ranges = matches!(which, Typed::LanAllowed | Typed::LanDenied | Typed::SkipAuthentication);
    let field = super::form::text_field(
        m,
        "",
        text,
        Some(move |text| Action::Type(which, text)),
        Some(width),
        ranges && !crate::drafts::are_ranges(text),
        32.0,
    );
    let unit = label(unit).size(13.0, 18.0).color(look.fg3);
    row![field, unit].spacing(6).align_y(Alignment::Center).into()
}

fn advanced(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let mut rows = vec![
        line(m, t.core_settings, None, button(m, t.open, false, false, Action::Go(Page::Core))),
        super::core::allow_lan(m),
        line_to(m, t.take_dns, Page::Dns, flag(m, "controlDns")),
        line_to(m, t.take_sniffer, Page::Sniffer, flag(m, "controlSniff")),
        line(m, t.work_folders, Some(t.work_folders_help), flag(m, "diffWorkDir")),
        line(m, t.hot_reload, Some(t.hot_reload_help), flag(m, "useHotReloadProfile")),
        line(m, t.stop_core, Some(t.stop_core_help), flag(m, "networkDetection")),
    ];
    if m.app.flag("networkDetection") {
        rows.push(line(
            m,
            t.detect_interval,
            None,
            typed(m, Typed::DetectInterval, &m.fields.interval, t.seconds, 96.0),
        ));
        rows.push(line(m, t.detect_bypass, None, typed(m, Typed::DetectBypass, &m.fields.bypass, "", 260.0)));
    }
    rows
}

fn shortcuts(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let names = [
        t.shortcut_window,
        t.shortcut_proxy,
        t.shortcut_tun,
        t.shortcut_rule,
        t.shortcut_global,
        t.shortcut_direct,
        t.restart_app,
    ];
    crate::shortcuts::KEYS
        .iter()
        .zip(names)
        .map(|(setting, name)| line(m, name, None, shortcut(m, setting)))
        .collect()
}

/// A shortcut as the keys of a keyboard; a click waits for new keys, and Confirm saves them.
fn shortcut<'a>(m: &'a Model, setting: &'static str) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let saved = m.app.0.str(setting).unwrap_or_default();
    let recording = m.recording.as_ref().filter(|(at, _)| *at == setting).map(|(_, keys)| keys.as_str());
    let shown = recording.unwrap_or(saved);
    let keys: View = if shown.is_empty() {
        let words = if recording.is_some() { t.press_keys } else { t.not_set };
        label(words).size(13.0, 18.0).color(look.fg3).into()
    } else {
        let chip = |key: &'a str| {
            container(label(key).face(Face::Mono).size(12.0, 16.0).color(look.fg)).padding([2, 6]).style(
                move |_| container::Style {
                    background: Some(look.wash(0.08).into()),
                    border: iced::border::rounded(5).width(1).color(look.line_strong),
                    ..Default::default()
                },
            )
        };
        row(shown.split('+').filter(|key| !key.is_empty()).map(|key| chip(key).into())).spacing(4).into()
    };
    let edge = if recording.is_some() { look.accent } else { look.line_strong };
    let field = press(look, container(keys).padding([0, 12]).center_y(32))
        .radius(99.0)
        .tint(0.05)
        .on_press(Action::RecordShortcut(setting));
    let field = container(field).style(move |_| container::Style {
        border: iced::border::rounded(99).width(1).color(edge),
        ..Default::default()
    });
    let confirm = recording
        .is_some_and(|keys| keys != saved)
        .then(|| button(m, t.confirm, false, false, Action::SaveShortcut));
    before(confirm.into_iter().collect(), field)
}

/// A field with buttons or a note on its left. The field stays the second child whatever comes and
/// goes before it, so iced keeps its focus while a Confirm button appears.
pub fn before<'a>(
    extras: Vec<iced::Element<'a, Action>>,
    field: impl Into<iced::Element<'a, Action>>,
) -> iced::Element<'a, Action> {
    row![iced::widget::Row::from_vec(extras).spacing(8).align_y(Alignment::Center), field.into()]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

fn about(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let core = m.core_version.clone().unwrap_or_else(|| "–".into());
    vec![
        line(
            m,
            t.check_update,
            None,
            button(
                m,
                t.check_update,
                m.update_check == Some(crate::model::UpdateCheck::Looking),
                false,
                Action::CheckForUpdate,
            ),
        ),
        line(m, t.quit_app, None, button(m, t.quit_app, false, true, Action::AskToQuit)),
        line(m, t.core_version, None, value(m, core)),
        line(m, t.app_version, None, value(m, app_version(m))),
        line(m, t.attributions, None, button(m, t.open, false, false, Action::Go(Page::Attributions))),
    ]
}

/// "v1.6.0", and for a packaged build its number and commit: internal builds all carry 1.6.0.
fn app_version(m: &Model) -> String {
    match crate::this_build::BUILD {
        Some(build) => format!("v{} ({build})", m.version),
        None => format!("v{}", m.version),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against an index that marks a section other than the one at the top of the page.
    #[test]
    fn the_index_follows_the_page() {
        let m = crate::sample::home(true);
        let tops = section_tops(&m);
        assert_eq!(tops.len(), 6);
        assert!(tops.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(section_at(&m, 0.0), 0);
        assert_eq!(section_at(&m, tops[2] + 5.0), 2);
        assert_eq!(section_at(&m, tops[3] - 100.0), 2);
    }

    // Guards against the index naming another section than the one clicked: About, too short to reach the
    // top, must not be shown as Shortcuts once the list stops at its end, and a click on Shortcuts there
    // must not show About.
    #[test]
    fn a_section_clicked_in_the_index_stays_chosen() {
        let mut m = crate::sample::home(true);
        let (tops, total) = layout(&m);
        let last = tops.len() - 1;
        // A window that shows the last two sections whole: neither can reach the top.
        m.size.height = HEADER + total - tops[last - 1] + 60.0;
        let end = bottom(&m, total);
        assert!(tops[last - 1] > end);
        for clicked in [last, last - 1] {
            m.section_jump = None;
            let landed = go_to_section(&mut m, clicked);
            scrolled(&mut m, landed, end);
            assert_eq!(m.section, clicked);
            // Scrolled by hand, the place decides again.
            scrolled(&mut m, 0.0, end);
            assert_eq!(m.section, 0);
        }
    }

    // Guards against Shortcuts marked at the end of the page: where that is, the list knows, and a sum of the rows is
    // some points off.
    #[test]
    fn the_last_section_is_marked_at_the_end() {
        let mut m = crate::sample::home(true);
        let (tops, total) = layout(&m);
        for off in [-20.0, 0.0, 20.0] {
            m.settings_end = None;
            let end = bottom(&m, total) + off;
            scrolled(&mut m, end, end);
            assert_eq!(m.section, tops.len() - 1, "{off}");
        }
    }
}
