//! Rules: the rules the core runs with, with a filter.

use iced::font::Weight;
use iced::widget::{column, container, mouse_area, row, space};
use iced::{Alignment, Length, Padding};
use noctur_core::api::Rule;

use super::{HEADER, View, icon_button, search_field, windowed};
use crate::model::{Action, Model, Page};
use crate::ui::glass::card;
use crate::ui::icon::Icon;
use crate::ui::text::label;

/// The list's name for iced, to scroll it.
pub const LIST: &str = "rules";
const SIDE: f32 = 22.0;
/// The filter's row under the title, with the space under it.
const BAR: f32 = 40.0;

pub fn page(m: &Model) -> View<'_> {
    let look = m.look;
    let title = label(m.t.rules_title).weight(Weight::Bold).size(20.0, 30.0).color(look.fg);
    let edit = icon_button(m, Icon::Pencil, false, Some(Action::EditRules(None)), m.t.edit_rules);
    let resources =
        icon_button(m, Icon::Database, false, Some(Action::Go(Page::Resources)), m.t.resources_title);
    let top = row![title, space().width(Length::Fill), edit, resources].spacing(4).align_y(Alignment::Center);
    let top = mouse_area(
        container(top)
            .padding(Padding { top: 0.0, right: SIDE + super::caption::room(m), bottom: 0.0, left: SIDE })
            .height(HEADER)
            .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(Action::Drag)
    .on_double_click(Action::Zoom);
    let below = BAR - 32.0 - super::LIST_ROOM;
    let bar = container(search_field(m, &m.rule_filter, Length::Fill, Action::FilterRules))
        .padding(Padding { top: 0.0, right: SIDE, bottom: below, left: SIDE });
    let rules = m.rules.as_deref().unwrap_or_default();
    let shown = crate::resources::filtered(rules, &m.rule_filter);
    let cover = HEADER + super::FIELD + below;
    if shown.is_empty() && !m.rule_filter.is_empty() {
        let nothing = container(label(m.t.no_matches).size(14.0, 20.0).color(look.fg3)).padding(Padding {
            top: 8.0 + super::LIST_ROOM,
            right: SIDE + 2.0,
            bottom: 8.0,
            left: SIDE + 2.0,
        });
        return super::over(column![top, bar], cover, nothing);
    }
    if rules.is_empty() {
        return super::over(column![top, bar], cover, super::nothing(m, m.t.no_rules, m.t.rules_hint));
    }
    let count = shown.len();
    let list = windowed(
        m,
        LIST,
        m.rules_scrolled,
        HEADER + BAR,
        cover,
        22.0,
        Action::RulesScrolled,
        count,
        move |i| rule_row(m, shown[i]),
    );
    super::under_top(m, column![top, bar], cover, list)
}

fn rule_row<'a>(m: &'a Model, rule: &'a Rule) -> View<'a> {
    let look = m.look;
    // The final rule, Match, has no payload: it says what it covers.
    let payload = if rule.payload.is_empty() {
        label(m.t.everything_else).size(14.0, 20.0).color(look.fg3)
    } else {
        label(rule.payload.as_str()).size(14.0, 20.0).color(look.fg)
    };
    let tag = |text: &'a str| {
        container(label(text).medium().size(11.0, 16.0).color(look.fg)).padding([0, 6]).style(move |_| {
            container::Style {
                border: iced::border::rounded(6).width(1).color(look.line_strong),
                ..Default::default()
            }
        })
    };
    let words = column![payload, space().height(1), row![tag(&rule.kind), tag(&rule.proxy)].spacing(6)];
    card(look, &m.clock, container(words).padding([0, 12]).center_y(48).width(Length::Fill)).into()
}
