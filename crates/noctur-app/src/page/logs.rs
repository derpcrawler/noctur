//! Logs: the core's messages as they come, with a filter.

use iced::font::Weight;
use iced::widget::{column, container, mouse_area, row, scrollable, space};
use iced::{Alignment, Length, Padding};

use super::{HEADER, View, scroll_bar};
use crate::logs::Line;
use crate::model::{Action, Model};
use crate::ui::glass::card;
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::text::label;

const SIDE: f32 = 22.0;

pub fn page(m: &Model) -> View<'_> {
    let look = m.look;
    let title = label(m.t.logs_title).weight(Weight::Bold).size(20.0, 30.0).color(look.fg);
    // Keeps the newest line in view: the sign of going to the end.
    let follow = press(look, icon(Icon::ToEnd, 16.0))
        .width(28)
        .height(28)
        .radius(8.0)
        .ink(if m.logs.follow { look.accent } else { look.fg2 }, look.fg)
        .on_press(Action::FollowLogs);
    let clear = press(look, icon(Icon::Trash, 16.0))
        .width(28)
        .height(28)
        .radius(8.0)
        .ink(look.fg2, look.bad)
        .on_press(Action::ClearLogs);
    let said = |button, words| {
        iced::widget::tooltip(button, super::tip(m, words), iced::widget::tooltip::Position::Bottom).gap(4)
    };
    let (follow, clear) = (said(follow, m.t.auto_scroll), said(clear, m.t.clear_logs));
    // The page's buttons in its header, as on the other pages, and the filter across the page below.
    let top = row![title, space().width(Length::Fill), follow, clear].spacing(4).align_y(Alignment::Center);
    let top = mouse_area(
        container(top)
            .padding(Padding { top: 0.0, right: SIDE + super::caption::room(m), bottom: 0.0, left: SIDE })
            .height(HEADER)
            .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(Action::Drag)
    .on_double_click(Action::Zoom);
    let bar = super::search_field(m, &m.log_filter, Length::Fill, Action::FilterLogs);
    const BELOW: f32 = 16.0;
    let bar = container(bar).padding(Padding { top: 0.0, right: SIDE, bottom: BELOW, left: SIDE });
    let shown: Vec<&Line> = m.logs.shown(&m.log_filter).collect();
    let cover = HEADER + super::FIELD + BELOW;
    if m.log_filter.is_empty() && m.logs.lines.is_empty() {
        // As every page with nothing to show.
        return super::over(column![top, bar], cover, super::nothing(m, m.t.no_logs, m.t.logs_hint));
    }
    if shown.is_empty() {
        let nothing =
            container(label(m.t.no_matches).size(14.0, 20.0).color(look.fg3)).padding([8.0, SIDE + 2.0]);
        return super::over(column![top, bar], cover, nothing);
    }
    // One card for the whole log, with a line between its entries: they are read, not clicked.
    let mut entries = column![].padding([2, 0]);
    for (i, line) in shown.into_iter().enumerate() {
        if i > 0 {
            entries = entries.push(super::divider(look));
        }
        entries = entries.push(entry(m, line));
    }
    let list = container(card(look, &m.clock, entries).still()).padding(Padding {
        top: cover,
        right: SIDE,
        bottom: 12.0,
        left: SIDE,
    });
    let mut list = scrollable(list)
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))
        .style(move |_, status| scroll_bar(look.fg, status))
        .height(Length::Fill);
    // Following keeps the newest line in view as lines come, as 1.5's list does.
    if m.logs.follow {
        list = list.anchor_bottom();
    }
    super::under_top(m, column![top, bar], cover, list)
}

fn entry<'a>(m: &'a Model, line: &'a Line) -> View<'a> {
    let look = m.look;
    let color = match line.level.as_str() {
        "error" => look.bad,
        "warning" => look.slow,
        "info" => look.accent,
        _ => look.fg3,
    };
    // The level as a small tag beside the time, the message under them: the message is what is read.
    let tag =
        container(label(line.level.to_uppercase()).weight(Weight::Semibold).size(10.5, 14.0).color(color))
            .padding([1, 6])
            .style(move |_| container::Style {
                background: Some(iced::Color { a: 0.14, ..color }.into()),
                border: iced::border::rounded(4),
                ..Default::default()
            });
    let head = row![tag, label(line.time.as_str()).size(12.0, 16.0).color(look.fg2)]
        .spacing(8)
        .align_y(Alignment::Center);
    let words =
        column![head, label(line.payload.as_str()).size(13.5, 19.0).color(look.fg).wrapped()].spacing(4);
    container(words).padding([8, 14]).width(Length::Fill).into()
}
