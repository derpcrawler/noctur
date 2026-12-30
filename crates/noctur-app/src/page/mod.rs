//! The window's content: the moving background, the sidebar, the page, and what lies over them.

mod attributions;
mod caption;
mod connections;
mod core;
mod editor;
mod form;
mod groups;
mod home;
mod logs;
mod menu;
mod profiles;
mod question;
mod resources;
mod rule_editor;
mod rules;
mod settings;
mod sheets;
mod sidebar;
mod toast;
mod update;
mod welcome;

use iced::widget::{column, container, mouse_area, row, scrollable, space, stack};
use iced::{Alignment, Color, Length};

use crate::lang::fill;
use crate::model::{Action, Delay, Model, Page};
use crate::ui::Element;
use crate::ui::glass::{Background, Under, card, pane, scroll_edge};
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::text::{Label, label};
use noctur_core::profile::ProfileItem;

/// The strip at the top that moves the window.
const STRIP: f32 = 22.0;
/// The height of a page's title row, from the window's top.
const HEADER: f32 = 64.0;
/// The room a card's shadow and its growth under the pointer take beyond its edge. A scroll area cuts off
/// what is drawn outside it, so a page's list starts this much higher and keeps it free inside: the cards
/// stay where they were and have room to grow.
pub(super) const ROOM: f32 = 14.0;
/// The sidebar's width, with the line at its edge.
pub const SIDEBAR: f32 = 224.0;

pub use connections::{classic, shown_connections, table_columns};
pub use core::{MANAGES_CORES, joined, valid_controller};
pub use editor::EDITOR;
pub use groups::{LIST as GROUP_LIST, field_id as group_field, offset as group_offset};
pub use menu::{LIST as MENU_LIST, filtered as menu_rows, offset as menu_offset};
pub use resources::{GEO_LINKS, saved_interval, saved_link};
pub use rule_editor::LIST as RULE_LIST;
pub use settings::{LIST as SETTINGS_LIST, go_to_section, scrolled as settings_scrolled};
pub use sheets::new_field;
#[cfg(target_os = "macos")]
pub use update::{note_lines, step as update_step};

type View<'a> = Element<'a, Action>;

/// The strip at the top of Home that moves the window. On Windows Home starts 10 px below the caption
/// buttons, as in 1.5.
fn strip(m: &Model) -> f32 {
    if m.windows_frame { caption::HEIGHT + 10.0 } else { STRIP }
}

/// `text` in the size of secondary text: 12 px in lines of 16.
fn small<'a>(text: impl Into<std::borrow::Cow<'a, str>>) -> Label<'a> {
    label(text).size(12.0, 16.0)
}

pub fn window(m: &Model) -> View<'_> {
    let background = Background::new(m.look, m.clock.clone(), m.moving, m.fps);
    if let Some(reason) = &m.fatal {
        return stack![background, toast::fatal(m, reason)].into();
    }
    if m.ready && m.app.0.truthy(noctur_core::settings::app::CHOOSE_HOME) {
        let top = mouse_area(space().width(Length::Fill).height(strip(m)))
            .on_press(Action::Drag)
            .on_double_click(Action::Zoom);
        let toasts = (!m.toasts.is_empty()).then(|| toast::toasts(m));
        // A link can bring a profile already.
        let question = m.question.as_ref().map(|question| question::question(m, question));
        let mut layers = stack![background, welcome::page(m), top].push(toasts).push(question);
        if m.windows_frame {
            layers = layers.push(caption::buttons(m)).push(caption::edges(m));
        }
        return layers.into();
    }
    // A page with a title has its own top, which moves the window too.
    let (page, top): (View, f32) = match m.page {
        Page::Home => (home::page(m), 0.0),
        Page::Profiles => (profiles::page(m), 0.0),
        Page::ProxyGroups => (groups::page(m), 0.0),
        Page::Settings => (settings::page(m), 0.0),
        Page::Core => (core::page(m), 0.0),
        Page::Attributions => (attributions::page(m), 0.0),
        Page::Connections => (connections::page(m), 0.0),
        Page::Logs => (logs::page(m), 0.0),
        Page::Rules => (rules::page(m), 0.0),
        Page::Resources => (resources::page(m), 0.0),
        Page::SysProxy | Page::Tun | Page::Dns | Page::Sniffer => match &m.draft {
            Some(draft) => (sheets::page(m, draft), 0.0),
            None => (space().into(), 0.0),
        },
    };
    let content = row![
        pane(m.look, &m.clock, sidebar::sidebar(m)),
        column![space().height(top), page].width(Length::Fill),
    ];
    let mut layers = stack![background, content];
    let width = if m.page == Page::Home { Length::Fill } else { Length::Fixed(SIDEBAR) };
    layers = layers.push(
        mouse_area(space().width(width).height(strip(m)))
            .on_press(Action::Drag)
            .on_double_click(Action::Zoom),
    );
    if m.files_over && m.page == Page::Profiles {
        layers = layers.push(profiles::drop_here(m));
    }
    // Under menus and dialogs.
    if !m.toasts.is_empty() {
        layers = layers.push(toast::toasts(m));
    }
    if let Some(menu) = &m.menu {
        layers = layers.push(menu::menu(m, menu));
    }
    if let Some(menu) = &m.profile_menu {
        layers = layers.push(profiles::menu(m, menu));
    }
    if let Some(fields) = &m.group_settings {
        layers = layers.push(groups::settings(m, fields));
    }
    if m.page == Page::Connections {
        if let Some(at) = m.seen.column_menu {
            layers = layers.push(connections::column_menu(m, at));
        }
        if let Some(interval) = &m.seen.settings {
            layers = layers.push(connections::settings(m, interval));
        }
        if let Some(entry) = &m.seen.detail {
            layers = layers.push(connections::detail(m, entry));
        }
    }
    if let Some(check) = m.update_check.filter(|_| !m.native_update) {
        layers = layers.push(update::update(m, check));
    }
    if let Some(form) = &m.form {
        layers = layers.push(form::form(m, form));
    }
    if let Some(editor) = &m.rule_editor {
        layers = layers.push(rule_editor::rule_editor(m, editor));
    }
    if let Some(view) = &m.editor {
        layers = layers.push(editor::editor(m, view));
    }
    if m.leaving.is_some() && m.draft.is_some() {
        use crate::model::DraftChange;
        let (keep, discard) = (Action::Draft(DraftChange::KeepEditing), Action::Draft(DraftChange::Discard));
        layers = layers.push(editor::discard(m, keep, discard));
    }
    if let Some(question) = &m.question {
        layers = layers.push(question::question(m, question));
    }
    if m.windows_frame {
        layers = layers.push(caption::buttons(m)).push(caption::edges(m));
    }
    layers.into()
}

/// A list under the page's top: the list reaches up to the window's edge and scrolls under `top`, which
/// stands on a frosted band. `cover` is how far down the top reaches; the list keeps that much room above
/// its first row, so that it starts where it would below the top.
fn under_top<'a>(m: &Model, top: impl Into<View<'a>>, cover: f32, list: impl Into<View<'a>>) -> View<'a> {
    let top: View = top.into();
    stack![scroll_edge(m.look, &m.clock, cover, list), top].into()
}

/// The page's top over content that does not scroll under it, `cover` high. The top is the stack's
/// second child here as in `under_top`: when the content changes from one to the other, as a filter
/// empties a list, iced keeps the top's widgets, and the filter field in it keeps the keyboard.
fn over<'a>(top: impl Into<View<'a>>, cover: f32, content: impl Into<View<'a>>) -> View<'a> {
    let top: View = top.into();
    let content =
        container(content).padding(iced::Padding::ZERO.top(cover)).width(Length::Fill).height(Length::Fill);
    stack![content, top].into()
}

/// A plain coloured area behind `content`.
fn surface<'a>(content: impl Into<View<'a>>, color: Color, radius: f32) -> container::Container<'a, Action> {
    container(content).style(move |_| container::Style {
        background: Some(color.into()),
        border: iced::border::rounded(radius),
        ..Default::default()
    })
}

/// A delay as the pages show it, in its colour.
fn delay<'a>(m: &Model, delay: Delay, line: f32, strength: f32) -> View<'a> {
    let look = m.look;
    let colored = |text: String, color: Color| {
        let text = label(text).size(12.0, line).color(Color { a: color.a * strength, ..color });
        // Dark letters on a pale page need more body for their colour to show.
        if look.dark { text } else { text.medium() }
    };
    match delay {
        Delay::None => space().height(line).into(),
        Delay::Direct => label(m.t.direct).size(12.0, line).color(look.fg2).into(),
        Delay::Timeout => surface(
            container(
                label(m.t.timeout).medium().size(12.0, 18.0).color(Color { a: strength, ..look.bad_text }),
            )
            .padding([0, 6]),
            // Stronger in the dark theme, where the bright background behind the glass washed it out.
            Color { a: if look.dark { 0.24 } else { 0.16 } * strength, ..look.bad },
            4.0,
        )
        .into(),
        Delay::Of(ms) => colored(format!("{ms} ms"), delay_color(look, ms)).into(),
    }
}

/// A menu's corner: where it is asked for, moved only as far as keeps it 8 px inside the page.
fn fit(m: &Model, corner: iced::Point, width: f32, height: f32) -> iced::Point {
    const EDGE: f32 = 8.0;
    iced::Point::new(
        corner.x.min(m.size.width - EDGE - width).max(SIDEBAR + EDGE).round(),
        corner.y.min(m.size.height - EDGE - height).max(STRIP + EDGE).round(),
    )
}

/// Green below 200 ms, orange to 350 ms, red above.
fn delay_color(look: &crate::ui::look::Look, ms: u32) -> Color {
    match ms {
        ..200 => look.good,
        200..=350 => look.slow,
        // The dark theme's lighter red, as Timeout's: the plain one blurs on the bright glass.
        _ if look.dark => look.bad_text,
        _ => look.bad,
    }
}

/// A page with nothing to show: a line and a hint, in the middle of the room under the page's top.
pub(super) fn nothing<'a>(m: &Model, title: &'a str, hint: &'a str) -> View<'a> {
    centred(empty_words(m, None, title, hint, None))
}

/// An empty page's content in the middle of the room under the page's top.
pub(super) fn centred<'a>(content: impl Into<View<'a>>) -> View<'a> {
    container(content).center(Length::Fill).padding(iced::Padding::ZERO.bottom(HEADER)).into()
}

/// What every empty page shows: a sign in a frame where there is one, a line, a hint, and a button where
/// there is one. In the dark theme the title takes the main colour and the hint `loose`, both with Home's
/// soft shadow, and the frame a dark fill, to read over the bright background.
pub(super) fn empty_words<'a>(
    m: &Model,
    sign: Option<Icon>,
    title: &'a str,
    hint: &'a str,
    button: Option<View<'a>>,
) -> View<'a> {
    let look = m.look;
    let mut words = column![].spacing(8).max_width(420).align_x(Alignment::Center);
    if let Some(sign) = sign {
        let frame = container(icon(sign, 28.0).color(if look.dark { look.fg2 } else { look.fg3 }))
            .center(64)
            .style(move |_| container::Style {
                background: Some(
                    if look.dark { crate::ui::look::rgba(0x14161e, 0.36) } else { look.wash(0.04) }.into(),
                ),
                border: iced::border::rounded(18).width(1).color(look.line_strong),
                ..Default::default()
            });
        words = words.push(frame).push(space().height(4));
    }
    words = words
        .push(
            label(title)
                .medium()
                .size(18.0, 28.0)
                .color(if look.dark { look.fg } else { look.fg3 })
                .shadowed(look.dark),
        )
        .push(
            label(hint)
                .size(14.0, 20.0)
                .color(if look.dark { look.loose } else { look.fg3 })
                .shadowed(look.dark)
                .wrapped()
                .align(iced::advanced::text::Alignment::Center),
        );
    if let Some(button) = button {
        words = words.push(container(button).padding(iced::Padding::ZERO.top(8)));
    }
    words.into()
}

/// A small glass button, on `under`; off while `busy` or without an action.
fn link<'a>(
    m: &Model,
    text: &'a str,
    sign: Option<Icon>,
    busy: bool,
    action: Option<Action>,
    under: Under,
) -> View<'a> {
    let mut content = row![].spacing(4).align_y(Alignment::Center);
    if busy {
        content = content.push(icon(Icon::Spinner, 12.0).spinning(true));
    } else if let Some(sign) = sign {
        content = content.push(icon(sign, 14.0));
    }
    press(m.look, content.push(small(text).medium()))
        .glass()
        .on(under)
        .height(24)
        .padding([0, 10])
        .ink(m.look.fg, m.look.fg)
        .on_press_maybe(action.filter(|_| !busy))
        .into()
}

/// A subscription's Update: the refresh sign alone in a small round glass button, as high as the small
/// text buttons, with "Update" under the pointer. While the update runs the button is off and the sign
/// turns in full colour; with reduced motion it stands still, faded as an off button's is.
fn update_button<'a>(m: &Model, busy: bool, action: Action, under: Under) -> View<'a> {
    let turns = busy && !crate::ui::motion::still();
    let sign = icon(Icon::Refresh, 14.0).spinning(turns);
    // A colour of its own keeps the turning sign from the off button's fading.
    let sign = if turns { sign.color(m.look.fg) } else { sign };
    let button = press(m.look, sign)
        .glass()
        .on(under)
        .width(24)
        .height(24)
        .ink(m.look.fg, m.look.fg)
        .on_press_maybe((!busy).then_some(action));
    iced::widget::tooltip(button, tip(m, m.t.update), iced::widget::tooltip::Position::Bottom).gap(4).into()
}

/// The scroll bar shows only while the pointer is on it or drags it.
fn scroll_bar(color: Color, status: scrollable::Status) -> scrollable::Style {
    let strength = match status {
        scrollable::Status::Active { .. } => 0.0,
        scrollable::Status::Hovered { is_vertical_scrollbar_hovered, .. } => {
            if is_vertical_scrollbar_hovered { 0.4 } else { 0.18 }
        }
        scrollable::Status::Dragged { .. } => 0.45,
    };
    let rail = scrollable::Rail {
        background: None,
        border: iced::Border::default(),
        scroller: scrollable::Scroller {
            background: Color { a: strength, ..color }.into(),
            border: iced::border::rounded(3),
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Color::TRANSPARENT.into(),
            border: iced::Border::default(),
            shadow: iced::Shadow::default(),
            icon: Color::TRANSPARENT,
        },
    }
}

/// "Updated 5 minutes ago · every 6h · Support", in lines of `line` px.
pub(super) fn details<'a>(m: &'a Model, profile: &'a ProfileItem, line: f32) -> Option<View<'a>> {
    let look = m.look;
    let small = |text: std::borrow::Cow<'a, str>| label(text).size(12.0, line);
    let mut words = Vec::new();
    if profile.is_remote() && profile.updated > 0 {
        words.push(fill(m.t.updated, &[&m.t.ago(m.now - profile.updated)]));
    }
    if profile.is_remote() && profile.interval > 0 {
        let interval = match profile.interval {
            minutes @ 1440.. => format!("{}{}", minutes / 1440, m.t.days_short),
            minutes @ 60.. => format!("{}{}", minutes / 60, m.t.hours_short),
            minutes => format!("{minutes}{}", m.t.minutes_short),
        };
        words.push(fill(m.t.every, &[&interval]));
    }
    let mut row = row![].spacing(4);
    if let Some(page) = &profile.support_url {
        if !words.is_empty() {
            words.push(String::new());
        }
        let underline =
            container(space().height(1)).width(Length::Fill).style(move |_| look.line_strong.into());
        let support = stack![small(m.t.support.into()), column![space().height(line - 2.0), underline]];
        row = row.push(
            press(look, support).tint(0.0).ink(look.fg2, look.fg).on_press(Action::OpenLink(page.clone())),
        );
        let words = small(words.join(" · ").trim_end().to_owned().into()).color(look.fg2);
        return Some(row![words, row].spacing(3).into());
    }
    (!words.is_empty()).then(|| row.push(small(words.join(" · ").into()).color(look.fg2)).into())
}

/// iced divides a row by whole numbers.
pub(super) fn portion(share: f32) -> u16 {
    (share * 1000.0).round() as u16
}

/// A plan's use: a groove, filled from the left with the accent's gradient.
fn usage<'a>(m: &Model, share: f32) -> View<'a> {
    let [from, to] = m.look.bar;
    let filled = container(space().height(4))
        .style(move |_| container::Style {
            background: Some(
                iced::gradient::Linear::new(iced::Degrees(90.0)).add_stop(0.0, from).add_stop(1.0, to).into(),
            ),
            border: iced::border::rounded(2),
            ..Default::default()
        })
        .width(Length::FillPortion(portion(share)));
    // iced lays out a part of FillPortion(0) at the whole width, so a part with no share is left out.
    let mut bar = row![];
    if portion(share) > 0 {
        bar = bar.push(filled);
    }
    if portion(1.0 - share) > 0 {
        bar = bar.push(space().width(Length::FillPortion(portion(1.0 - share))));
    }
    surface(bar, m.look.bar_groove, 2.0).height(4).into()
}

/// The top of a page: its title, and its buttons on the right. It moves the window like the strip does.
fn header<'a>(m: &Model, title: &'a str, buttons: Vec<View<'a>>) -> View<'a> {
    let title = label(title).weight(iced::font::Weight::Bold).size(20.0, 30.0).color(m.look.fg);
    let line = row![title, space().width(Length::Fill)].extend(buttons).spacing(4).align_y(Alignment::Center);
    let padding = iced::Padding { top: ROOM, right: 22.0 + caption::room(m), bottom: 0.0, left: 22.0 };
    mouse_area(
        container(line).padding(padding).height(HEADER - ROOM).align_y(iced::alignment::Vertical::Center),
    )
    .on_press(Action::Drag)
    .on_double_click(Action::Zoom)
    .into()
}

/// A button of 28 by 28 with one icon, which says what it does under the pointer.
fn icon_button<'a>(m: &Model, sign: Icon, busy: bool, action: Option<Action>, says: &'a str) -> View<'a> {
    iced::widget::tooltip(
        plain_icon_button(m, sign, busy, action),
        tip(m, says),
        iced::widget::tooltip::Position::Bottom,
    )
    .gap(4)
    .into()
}

/// The same without words, for a caller that gives its own.
fn plain_icon_button<'a>(m: &Model, sign: Icon, busy: bool, action: Option<Action>) -> View<'a> {
    let sign = icon(sign, 16.0).spinning(busy);
    press(m.look, sign)
        .width(28)
        .height(28)
        .radius(8.0)
        .ink(m.look.fg, m.look.fg)
        .on_press_maybe(action)
        .into()
}

/// A few words in a tooltip.
fn tip<'a>(m: &Model, text: &'a str) -> View<'a> {
    let look = m.look;
    container(label(text).size(12.0, 16.0).color(look.fg))
        .padding([6, 10])
        .style(move |_| container::Style {
            background: Some(look.menu.into()),
            border: iced::border::rounded(8).width(1).color(look.line_strong),
            shadow: look.menu_shadow,
            ..Default::default()
        })
        .into()
}

/// A group's own picture, or the sign of its kind: grey on Home, in the kind's colour on Proxy Groups as
/// in 1.5.
fn group_picture<'a>(m: &'a Model, group: &noctur_core::api::Group, size: f32, tinted: bool) -> View<'a> {
    use crate::pictures::Picture;
    use iced::widget::{image, svg};
    match m.pictures.get(&group.proxy.icon) {
        Some(Picture::Raster(picture)) => image(picture.clone()).width(size).height(size).into(),
        Some(Picture::Vector(picture)) => svg(picture.clone()).width(size).height(size).into(),
        None => {
            let (sign, hue) = match group.proxy.kind.as_str() {
                "Selector" => (Icon::Pointer, 0x3b82f6),
                "Fallback" => (Icon::Shield, 0xf59e0b),
                "LoadBalance" => (Icon::Scale, 0x8b5cf6),
                "Relay" => (Icon::Route, 0xf43f5e),
                _ => (Icon::Zap, 0x10b981),
            };
            let hue = crate::ui::look::rgb(hue);
            let (ink, fill) =
                if tinted { (hue, Color { a: 0.08, ..hue }) } else { (m.look.fg2, m.look.wash(0.08)) };
            let sign = container(icon(sign, 16.0).color(ink)).center(size);
            let border = if tinted { Color { a: 0.4, ..hue } } else { Color::TRANSPARENT };
            sign.style(move |_| container::Style {
                background: Some(fill.into()),
                border: iced::border::rounded(6).width(1).color(border),
                ..Default::default()
            })
            .into()
        }
    }
}

/// A segmented choice as wide as its labels need: they share the width equally, so it follows the
/// longest.
fn segmented<'a>(
    m: &Model,
    options: Vec<&'a str>,
    chosen: Option<usize>,
    choose: impl Fn(usize) -> Action + 'a,
) -> View<'a> {
    segmented_on(m, options, chosen, choose, true, Under::Pane(m.look.card))
}

/// The same in a dialog, whose colour its lens shows.
fn segmented_in_dialog<'a>(
    m: &Model,
    options: Vec<&'a str>,
    chosen: Option<usize>,
    choose: impl Fn(usize) -> Action + 'a,
) -> View<'a> {
    segmented_on(m, options, chosen, choose, true, Under::Solid(m.look.menu))
}

/// The same, which can be turned off.
fn segmented_on<'a>(
    m: &Model,
    options: Vec<&'a str>,
    chosen: Option<usize>,
    choose: impl Fn(usize) -> Action + 'a,
    enabled: bool,
    under: Under,
) -> View<'a> {
    let widest =
        options.iter().map(|text| text.chars().map(|c| if c > '\u{2e80}' { 1.8 } else { 1.0 }).sum::<f32>());
    let widest = widest.fold(0.0, f32::max);
    let width = options.len() as f32 * (widest * 7.5 + 24.0).max(44.0) + 4.0;
    let control = options.into_iter().fold(
        crate::ui::choice::segments(m.look, 26.0, chosen, choose).on(under).pill(),
        |control, option| control.push(label(option).size(13.0, 18.0), enabled),
    );
    container(control).width(width).into()
}

/// The space between a list of rows and what is above it, kept inside the list's scroll area: a row that
/// grows under the pointer is cut off at the area's edge, and this leaves room for that.
pub(super) const LIST_ROOM: f32 = 8.0;

/// The line between two rows of one card.
fn divider<'a>(look: &'static crate::ui::look::Look) -> View<'a> {
    container(space().height(1)).width(Length::Fill).style(move |_| look.line.into()).into()
}

/// How `windowed` shows its rows.
#[derive(Clone, Copy, PartialEq)]
enum Rows {
    /// Cards of their own, 6 px apart: rows that can be clicked.
    Cards,
    /// All on one card with a line between them: rows that are only read.
    OneCard,
}

/// A list of rows of one height, drawn only near what is in view, as 1.5's virtual lists. `above` is how far from the window's top the first row is; the list begins with
/// `LIST_ROOM`, and `under` more when it scrolls under the page's top (`under_top`).
#[allow(clippy::too_many_arguments)]
fn windowed<'a>(
    m: &'a Model,
    id: &'static str,
    scrolled: f32,
    above: f32,
    under: f32,
    side: f32,
    on_scroll: fn(f32) -> Action,
    count: usize,
    rows: Rows,
    row_at: impl Fn(usize) -> View<'a>,
) -> View<'a> {
    let one_card = rows == Rows::OneCard;
    let (height, gap) = if one_card { (50.0, 1.0) } else { (48.0, 6.0) };
    let step = height + gap;
    let visible = (m.size.height - above).max(step);
    let first = ((scrolled / step) as usize).saturating_sub(4).min(count);
    let last = (first + (visible / step) as usize + 10).min(count);
    let mut list = column![space().height(first as f32 * step)];
    for i in first..last {
        let after = if one_card && i + 1 < count { divider(m.look) } else { space().height(gap).into() };
        list = list.push(container(row_at(i)).height(height)).push(after);
    }
    let list = list.push(space().height((count - last) as f32 * step));
    let list: View = if one_card { card(m.look, &m.clock, list).still().into() } else { list.into() };
    let list = container(list).padding(iced::Padding {
        top: LIST_ROOM + under,
        right: side,
        bottom: if one_card { 12.0 } else { 0.0 },
        left: side,
    });
    let look = m.look;
    let list = scrollable(list)
        .id(id)
        .on_scroll(move |viewport| on_scroll(viewport.absolute_offset().y))
        // Under the page's top the scroll bar is drawn by `ScrollEdge`, below the top.
        .direction(scrollable::Direction::Vertical(if under > 0.0 {
            scrollable::Scrollbar::hidden()
        } else {
            scrollable::Scrollbar::new().width(6).scroller_width(6).margin(3)
        }))
        .style(move |_, status| scroll_bar(look.fg, status))
        .height(Length::Fill);
    // Under the page's top `ScrollEdge` paces the wheel.
    if under > 0.0 { list.into() } else { crate::ui::pace::paced(list).into() }
}

/// The height of a filter field: a line of 13 px text in lines of 1.3, and 6 px above and below.
const FIELD: f32 = 13.0 * 1.3 + 12.0;

/// A filter field with a magnifier, and a cross that empties it.
fn search_field<'a>(
    m: &Model,
    value: &'a str,
    width: impl Into<Length>,
    on_input: fn(String) -> Action,
) -> View<'a> {
    use iced::widget::text_input;
    let (look, width) = (m.look, width.into());
    let field = text_input(m.t.filter, value)
        .on_input(on_input)
        .font(crate::ui::text::ONEST)
        .size(13)
        .padding(iced::Padding { top: 6.0, right: 28.0, bottom: 6.0, left: 30.0 })
        .width(width)
        .style(move |_, status| text_input::Style {
            background: look.field.into(),
            border: iced::border::rounded(10).width(1).color(
                if matches!(status, text_input::Status::Focused { .. }) {
                    look.accent
                } else {
                    look.line_strong
                },
            ),
            icon: look.fg3,
            placeholder: look.fg3,
            value: look.fg,
            selection: Color { a: 0.35, ..look.accent },
        });
    let sign =
        container(icon(Icon::Search, 16.0).color(look.fg2)).center_y(30).padding(iced::Padding::ZERO.left(9));
    let mut layers = stack![field, sign];
    if !value.is_empty() {
        let clear = press(look, icon(Icon::Close, 14.0))
            .width(24)
            .height(24)
            .radius(6.0)
            .ink(look.fg3, look.fg)
            .on_press(on_input(String::new()));
        layers = layers
            .push(container(clear).align_right(width).center_y(30).padding(iced::Padding::ZERO.right(3)));
    }
    container(layers).width(width).into()
}

#[cfg(test)]
mod tests {
    use iced::advanced::widget::Tree;
    use iced::advanced::widget::tree::Tag;
    use iced::widget::text_input;

    use crate::model::Model;

    type Field = text_input::State<<iced::Renderer as iced::advanced::text::Renderer>::Paragraph>;

    /// Whether each text field in the tree has the keyboard, in the tree's order; with `focus` each is
    /// given it first.
    fn fields(tree: &mut Tree, found: &mut Vec<bool>, focus: bool) {
        if tree.tag == Tag::of::<Field>() {
            let field = tree.state.downcast_mut::<Field>();
            if focus {
                field.focus();
            }
            found.push(field.is_focused());
        }
        for child in &mut tree.children {
            fields(child, found, focus);
        }
    }

    /// Types `texts` one after the other into a page's filter, as iced sees it: the window's widgets
    /// before, with the field focused, against the window after.
    fn keeps_the_keyboard(m: &mut Model, filter: fn(&mut Model) -> &mut String, texts: &[&str]) {
        for typed in texts {
            let mut tree = Tree::new(super::window(m));
            let mut found = Vec::new();
            fields(&mut tree, &mut found, true);
            assert!(!found.is_empty(), "no field on {:?}", m.page);
            let before = std::mem::replace(filter(m), (*typed).into());
            tree.diff(super::window(m));
            let mut after = Vec::new();
            fields(&mut tree, &mut after, false);
            assert_eq!(after, found, "{:?}: from {before:?} to {typed:?}", m.page);
        }
    }

    const TYPED: [&str; 8] = ["s", "si", "six", "sixq", "si", "", "qq", ""];

    // Guards against a filter that loses the keyboard when nothing matches (as in a long Rules list,
    // where most pairs of letters match nothing): if the page puts its top in another widget, iced makes
    // the field again, without the keyboard.
    #[test]
    fn a_filter_keeps_the_keyboard_when_nothing_matches() {
        let mut rules = crate::sample::state("rules", true).unwrap();
        // Enough rules that the list shows only some of them.
        rules.rules.as_mut().unwrap().extend((0..3000).map(|i| noctur_core::api::Rule {
            kind: "DomainSuffix".into(),
            payload: format!("site{i}.example"),
            proxy: "Proxy".into(),
            size: -1,
        }));
        keeps_the_keyboard(&mut rules, |m| &mut m.rule_filter, &TYPED);

        let mut logs = crate::sample::state("logs", true).unwrap();
        logs.logs.lines.extend((0..50).map(|i| crate::logs::Line {
            number: i,
            level: "info".into(),
            payload: format!("[TCP] six{i}.example:443 match DomainSuffix using Proxy"),
            time: "12:00:00".into(),
        }));
        keeps_the_keyboard(&mut logs, |m| &mut m.log_filter, &TYPED);

        let mut connections = crate::sample::state("connections", true).unwrap();
        keeps_the_keyboard(
            &mut connections,
            |m| &mut m.seen.filter,
            &["s", "sa", "saf", "safq", "", "qq", ""],
        );

        let mut groups = crate::sample::state("groups-open", true).unwrap();
        groups.searches.insert("Proxy".into(), String::new());
        keeps_the_keyboard(&mut groups, |m| m.searches.get_mut("Proxy").unwrap(), &TYPED);

        let mut editor = crate::sample::state("rule-editor", true).unwrap();
        keeps_the_keyboard(&mut editor, |m| &mut m.rule_editor.as_mut().unwrap().search, &TYPED);
    }
}
