//! Open-Source Attributions, reached from Settings, About: the projects Noctur comes from, mihomo first, and
//! what it includes, software first and icons and fonts last, each with its author and its part. The full
//! list, with licences and the Rust libraries, is ATTRIBUTIONS.md in the source.

use iced::widget::{column, row, scrollable, space};
use iced::{Alignment, Length, Padding};

use super::{HEADER, View, icon_button, scroll_bar};
use crate::model::{Action, Model, Page};
use crate::ui::glass::card;
use crate::ui::icon::Icon;
use crate::ui::text::{Face, label};

const SIDE: f32 = 22.0;

struct Project {
    name: &'static str,
    author: &'static str,
    /// What it is for Noctur, in the interface's language.
    part: fn(&crate::lang::Texts) -> &'static str,
}

/// What Noctur 1.5 was based on, mihomo first and Koala Clash, the closest, last.
const BASED_ON: [Project; 4] = [
    Project { name: "mihomo", author: "MetaCubeX", part: |t| t.attr_mihomo },
    Project { name: "Mihomo Party", author: "pompurin404", part: |t| t.attr_party },
    Project { name: "Sparkle", author: "xishang0128", part: |t| t.attr_sparkle },
    Project { name: "Koala Clash", author: "coolcoala", part: |t| t.attr_koala },
];

/// Software first, then icons and fonts. sysproxy-rs is in the Windows program only, and Twemoji
/// not in the one for macOS.
fn included() -> Vec<Project> {
    let mut list =
        vec![Project { name: "iced", author: "Héctor Ramón and contributors", part: |t| t.attr_iced }];
    if cfg!(windows) {
        list.push(Project {
            name: "sysproxy-rs",
            author: "zzzgydi and the Clash Verge Rev team",
            part: |t| t.attr_sysproxy,
        });
    }
    list.extend([
        Project { name: "tray-icon, muda", author: "Tauri", part: |t| t.attr_tray },
        Project { name: "Lucide", author: "Lucide Contributors", part: |t| t.attr_lucide },
        Project { name: "Onest", author: "The Onest Project Authors", part: |t| t.attr_onest },
        Project { name: "JetBrains Mono", author: "JetBrains", part: |t| t.attr_mono },
    ]);
    if !cfg!(target_os = "macos") {
        list.push(Project {
            name: "Twemoji",
            author: "Twitter; the font by Mozilla",
            part: |t| t.attr_twemoji,
        });
    }
    list
}

pub fn page(m: &Model) -> View<'_> {
    let look = m.look;
    let title = label(m.t.attributions).weight(iced::font::Weight::Bold).size(20.0, 30.0).color(look.fg);
    let top = row![icon_button(m, Icon::Back, false, Some(Action::Go(Page::Settings)), m.t.back), title]
        .spacing(6)
        .align_y(Alignment::Center)
        .padding(Padding { top: super::ROOM, right: 16.0, bottom: 0.0, left: 16.0 })
        .height(HEADER - super::ROOM);
    let top = iced::widget::mouse_area(top).on_press(Action::Drag).on_double_click(Action::Zoom);
    let heading = |text: &'static str| {
        label(text.to_uppercase())
            .face(Face::Mono)
            .weight(iced::font::Weight::Semibold)
            .size(11.0, 14.0)
            .color(look.fg2)
    };
    let mut text =
        column![label(m.t.attributions_intro).size(13.0, 20.0).color(look.fg).wrapped()].spacing(6);
    text = text.push(space().height(6)).push(heading(m.t.attributions_based_on));
    for project in &BASED_ON {
        text = text.push(bullet(m, project));
    }
    text = text.push(space().height(6)).push(heading(m.t.attributions_included));
    for project in &included() {
        text = text.push(bullet(m, project));
    }
    text = text
        .push(space().height(6))
        .push(label(m.t.attributions_full).size(12.0, 18.0).color(look.fg2).wrapped());
    let body = card(look, &m.clock, iced::widget::container(text).padding(18).width(Length::Fill));
    let list = scrollable(iced::widget::container(body).padding(Padding {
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

/// A project: a bullet, its name, its author and what it does here.
fn bullet<'a>(m: &Model, project: &Project) -> View<'a> {
    let look = m.look;
    let words = format!("{} · {}", project.author, (project.part)(m.t));
    row![
        label("•").size(13.0, 20.0).color(look.fg3),
        label(project.name).medium().size(13.0, 20.0).color(look.fg),
        label(words).size(13.0, 20.0).color(look.fg2).wrapped().width(Length::Fill),
    ]
    .spacing(8)
    .into()
}
