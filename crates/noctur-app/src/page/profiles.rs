//! Profiles: one card with a row for each profile, its plan and its actions, and the menu of a row.

use iced::widget::{column, container, image, mouse_area, opaque, pin, row, scrollable, space, stack, svg};
use iced::{Alignment, Color, Length, Padding, Point};
use noctur_core::profile::ProfileItem;

use super::{
    HEADER, SIDEBAR, View, details, fit, header, icon_button, link, scroll_bar, small, surface, usage,
};
use crate::format;
use crate::lang::fill;
use crate::model::{Action, Model, ProfileMenu};
use crate::pictures::{Picture, moon};
use crate::ui::glass::card;
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::reorder::reorder;
use crate::ui::text::label;

/// Every row is this tall.
const ROW: f32 = 57.0;
/// The space beside the card, from the sidebar and the window's edge.
const SIDE: f32 = 22.0;
/// Below these widths of the card the date goes, then the interval, Support and the labels of the actions.
const NO_DATE: f32 = 760.0;
const NARROW: f32 = 600.0;
const DAY: i64 = 24 * 3600;

const MENU_ITEM: f32 = 32.0;
const MENU_FRAME: f32 = 4.0;

pub fn page(m: &Model) -> View<'_> {
    let buttons = vec![
        icon_button(m, Icon::Plus, false, Some(Action::AddProfile), m.t.add_profile),
        // With no profile there is nothing to update.
        icon_button(
            m,
            Icon::Refresh,
            m.updating_all,
            (!m.updating_all && !m.profiles.is_empty()).then_some(Action::UpdateAll),
            m.t.update_all,
        ),
    ];
    let top = header(m, m.t.profiles_title, buttons);
    if m.profiles.is_empty() {
        return column![top, empty(m)].into();
    }
    let wide = m.size.width - SIDEBAR - 2.0 * SIDE;
    let rows = m.profiles.iter().map(|item| line(m, item, wide)).collect();
    let ids: Vec<String> = m.profiles.iter().map(|item| item.id.clone()).collect();
    let list = reorder(
        m.look,
        ROW,
        rows,
        move |at| Action::SelectProfile(ids[at].clone()),
        |from, to| Action::MoveProfile { from, to },
    );
    let look = m.look;
    // The card's edge takes a pixel above and below the rows, as in 1.5.
    let body = container(card(look, &m.clock, container(list).padding([1, 0]))).padding(Padding {
        top: HEADER,
        right: SIDE,
        bottom: 8.0,
        left: SIDE,
    });
    let list = scrollable(body)
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))
        .style(move |_, status| scroll_bar(look.fg, status))
        .height(Length::Fill);
    super::under_top(m, top, HEADER - super::ROOM, list)
}

fn empty(m: &Model) -> View<'_> {
    let add = super::home::add_profile(m);
    super::centred(super::empty_words(
        m,
        Some(Icon::FilePlus),
        m.t.no_profiles,
        m.t.no_profiles_hint,
        Some(add),
    ))
}

/// One profile: the mark of the one in use, the logo, the name over one line of details, the traffic
/// left with its bar, the end date, then Update or Edit and the menu.
fn line<'a>(m: &'a Model, item: &'a ProfileItem, wide: f32) -> View<'a> {
    let look = m.look;
    let remote = item.is_remote();
    // The profile being switched to is shown fainter until it is in use.
    let switching = m.switching.as_deref() == Some(item.id.as_str());
    let name_color = if switching { Color { a: 0.6, ..look.fg } } else { look.fg };
    let name = label(&item.name).medium().size(13.0, 19.0).color(name_color);
    let meta: Option<View> = if remote {
        details(m, item, 18.0)
    } else {
        let mut words = m.t.local_file.to_owned();
        if item.updated > 0 {
            words = format!("{words} · {}", fill(m.t.edited, &[&m.t.ago(m.now - item.updated)]));
        }
        Some(label(words).size(12.0, 18.0).color(look.fg2).into())
    };
    let main = column![name].push(meta).width(Length::Fill);
    let mut line = row![mark(m, m.current_is(&item.id)), logo(m, item), main]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([10, 14])
        .height(ROW);
    if remote {
        line = line.push(traffic(m, item, if wide <= NARROW { 150.0 } else { 190.0 }));
        if wide > NO_DATE {
            line = line.push(ends(m, item));
        }
    }
    line.push(actions(m, item, wide > NARROW)).into()
}

/// An outline ring, filled with the accent around a dot on the profile in use.
fn mark<'a>(m: &Model, on: bool) -> View<'a> {
    let color = if on { m.look.accent } else { m.look.fg3 };
    let dot: View = if on { surface(space().width(3).height(3), color, 1.5).into() } else { space().into() };
    container(dot)
        .center(10)
        .style(move |_| container::Style {
            border: iced::border::rounded(5).width(1.5).color(color),
            ..Default::default()
        })
        .into()
}

fn logo<'a>(m: &'a Model, item: &ProfileItem) -> View<'a> {
    let shown: View = if !item.is_remote() {
        icon(Icon::File, 22.0).color(m.look.fg2).into()
    } else {
        match item.logo.as_ref().and_then(|logo| m.pictures.get(logo)) {
            Some(Picture::Raster(logo)) => image(logo.clone()).width(32).height(32).border_radius(8).into(),
            Some(Picture::Vector(logo)) => svg(logo.clone()).width(32).height(32).into(),
            None => image(moon(m.look.dark)).width(32).height(32).into(),
        }
    };
    container(shown).center(32).into()
}

/// The traffic used over its bar, as on Home, or ∞ over an empty bar.
fn traffic<'a>(m: &Model, item: &ProfileItem, width: f32) -> View<'a> {
    let look = m.look;
    let info = item.user_info.unwrap_or_default();
    let total = info.total.unwrap_or(0);
    let used = info.upload.unwrap_or(0) + info.download.unwrap_or(0);
    let share = if total > 0 { (used as f32 / total as f32).min(1.0) } else { 0.0 };
    let words = if total > 0 {
        let spent = label(format::plan(used.max(0))).medium().size(12.0, 16.0).color(look.fg).then(
            format!(" {}", m.t.used_word),
            iced::font::Weight::Normal,
            look.fg2,
        );
        row![spent, space().width(Length::Fill), small(format!("{:.0}%", share * 100.0)).color(look.fg2)]
    } else {
        let endless = label("∞").weight(iced::font::Weight::Bold).size(12.0, 16.0).color(look.fg);
        row![small(m.t.traffic_left).color(look.fg2), space().width(Length::Fill), endless]
    };
    column![words, usage(m, share)].spacing(5).width(width).into()
}

/// The days left over the end date, or Plan over ∞.
fn ends<'a>(m: &Model, item: &ProfileItem) -> View<'a> {
    let look = m.look;
    let ends = item.user_info.and_then(|info| info.expire).unwrap_or(0);
    let (title, value) = if ends > 0 {
        (m.t.days_left((ends - m.now / 1000).max(0) / DAY), m.t.date(ends))
    } else {
        (m.t.plan.to_owned(), "∞".to_owned())
    };
    column![small(title).color(look.fg2), small(value).color(look.fg)]
        .width(120)
        .align_x(Alignment::End)
        .into()
}

fn actions<'a>(m: &'a Model, item: &'a ProfileItem, labelled: bool) -> View<'a> {
    let look = m.look;
    let busy = m.updating.contains(&item.id);
    let first = if item.is_remote() {
        // As on Home's plan.
        let action = Action::UpdateSubscription(item.id.clone());
        super::update_button(m, busy, action, crate::ui::glass::Under::Pane(m.look.card))
    } else if labelled {
        let action = Some(Action::EditFile(item.id.clone()));
        link(
            m,
            m.t.edit_action,
            Some(Icon::Pencil),
            false,
            action,
            crate::ui::glass::Under::Pane(m.look.card),
        )
    } else {
        icon_button(m, Icon::Pencil, false, Some(Action::EditFile(item.id.clone())), m.t.edit_action)
    };
    let id = item.id.clone();
    let more = press(look, icon(Icon::More, 16.0).color(look.fg3))
        .width(28)
        .height(28)
        .radius(8.0)
        .on_press_at(move |at| Action::OpenProfileMenu { id: id.clone(), at });
    row![first, more].spacing(2).align_y(Alignment::Center).into()
}

/// What the menu of a profile offers.
fn entries<'a>(m: &'a Model, item: &'a ProfileItem) -> Vec<(Icon, &'a str, Action)> {
    let mut list = Vec::new();
    if let Some(home) = &item.home {
        list.push((Icon::External, m.t.homepage, Action::OpenLink(home.clone())));
    }
    if let Some(support) = &item.support_url {
        list.push((Icon::Headset, m.t.support_item, Action::OpenLink(support.clone())));
    }
    list.push((Icon::Pencil, m.t.edit_info, Action::EditProfile(item.id.clone())));
    list.push((Icon::File, m.t.edit_file, Action::EditFile(item.id.clone())));
    list.push((Icon::ListTree, m.t.edit_rules, Action::EditRules(Some(item.id.clone()))));
    list.push((Icon::Folder, m.t.open_file, Action::OpenProfileFile(item.id.clone())));
    list.push((Icon::Trash, m.t.delete, Action::AskToDelete(item.id.clone())));
    list
}

/// Wide enough for the longest label: iced cannot size a column to its widest row and fill the others.
/// Cyrillic letters are wider than Latin ones in Onest, Chinese ones a full square.
fn menu_width(labels: &[&str]) -> f32 {
    let letter = |c: char| match c {
        '\u{2e80}'.. => 14.0,
        '\u{0400}'..='\u{04ff}' => 8.6,
        _ => 7.6,
    };
    let widest = labels.iter().map(|text| text.chars().map(letter).sum::<f32>());
    (widest.fold(0.0, f32::max) + 16.0 + 8.0 + 2.0 * 8.0 + 2.0 * MENU_FRAME).clamp(140.0, 320.0)
}

pub fn menu<'a>(m: &'a Model, menu: &'a ProfileMenu) -> View<'a> {
    let look = m.look;
    let Some(item) = m.profiles.iter().find(|item| item.id == menu.id) else { return space().into() };
    let entries = entries(m, item);
    let labels: Vec<&str> = entries.iter().map(|(_, text, _)| *text).collect();
    let width = menu_width(&labels);
    let last = entries.len() - 1;
    let mut list = column![];
    for (i, (sign, text, action)) in entries.into_iter().enumerate() {
        let ink = if i == last { look.bad } else { look.fg };
        if i == last {
            let line = container(space().height(1)).width(Length::Fill).style(move |_| look.line.into());
            list = list.push(container(line).padding([4, 0]));
        }
        let content = row![
            icon(sign, 16.0).color(if i == last { ink } else { look.fg2 }),
            label(text).size(14.0, 20.0),
            space().width(Length::Fill)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        list = list.push(
            press(look, content)
                .width(Length::Fill)
                .height(MENU_ITEM)
                .padding([0, 8])
                .radius(8.0)
                .tint(0.06)
                .ink(ink, ink)
                .on_press(action),
        );
    }
    let height = labels.len() as f32 * MENU_ITEM + 9.0 + 2.0 * MENU_FRAME;
    let surface = container(list).padding(MENU_FRAME).width(width).style(move |_| container::Style {
        border: iced::border::rounded(12).width(1).color(look.line_strong),
        ..Default::default()
    });
    let surface = crate::ui::frost::frosted(look, 12.0, surface);
    // Below the pointer, with its right edge near it.
    let at = fit(m, Point::new(menu.at.x + 14.0 - width, menu.at.y + 18.0), width, height);
    stack![
        mouse_area(space().width(Length::Fill).height(Length::Fill)).on_press(Action::CloseProfileMenu),
        pin(opaque(surface)).x(at.x).y(at.y)
    ]
    .into()
}

/// Over the page while files are dragged over the window.
pub fn drop_here(m: &Model) -> View<'_> {
    let look = m.look;
    let words = column![
        icon(Icon::FileDown, 40.0).color(look.accent),
        label(m.t.drop_file).medium().size(14.0, 20.0).color(look.accent)
    ]
    .spacing(12)
    .align_x(Alignment::Center);
    let frame = container(words).padding([32, 48]).style(move |_| container::Style {
        background: Some(Color { a: 0.05, ..look.accent }.into()),
        border: iced::border::rounded(12).width(2).color(Color { a: 0.5, ..look.accent }),
        ..Default::default()
    });
    let veil = container(frame).center(Length::Fill).style(move |_| Color { a: 0.8, ..look.mesh[1] }.into());
    container(veil).padding(Padding::ZERO.left(SIDEBAR)).into()
}
