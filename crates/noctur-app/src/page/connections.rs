//! Connections: the processes with their connections, one process's connections as a list or a table,
//! a connection's details, and the settings of the page.

use crate::ui::glass::Under;
use iced::font::Weight;
use iced::widget::{column, container, mouse_area, opaque, pick_list, pin, row, scrollable, space, stack};
use iced::{Alignment, Color, Length, Padding, Point};
use noctur_core::settings::app::AppSettings;

use super::form::{dialog, ruled, setting, text_field};
use super::{HEADER, SIDEBAR, View, fit, icon_button, scroll_bar};
use crate::connections::{COLUMNS, Entry, OrderBy, Process, cell, matches, sort, sort_table};
use crate::format::{amount, speed};
use crate::model::{Action, Model, Value};
use crate::ui::glass::card;
use crate::ui::icon::{Icon, icon};
use crate::ui::look::Look;
use crate::ui::press::press;
use crate::ui::switch::switch;
use crate::ui::text::{Face, label};

/// The list's name for iced, to scroll it back to the top.
pub const LIST: &str = "connections";

/// A row of the list, and the space under it.
const ROW: f32 = 48.0;
const SIDE: f32 = 22.0;
/// The bar under the title: its height with the space under it.
const BAR: f32 = 40.0;
/// A row of the table, and its header.
const TABLE_ROW: f32 = 48.0;
const TABLE_HEAD: f32 = 40.0;
/// The column of the table that holds the button to close a connection.
const CLOSE_COLUMN: f32 = 48.0;

/// Whether connections are listed without the level of processes.
pub fn classic(app: &AppSettings) -> bool {
    app.get::<String>("connectionListMode").as_deref() == Some("classic")
}

fn table_view(app: &AppSettings) -> bool {
    app.get::<String>("connectionViewMode").as_deref() == Some("table")
}

/// The table's columns that are shown, in the table's order.
pub fn table_columns(app: &AppSettings) -> Vec<&'static str> {
    match app.get::<Vec<String>>("connectionTableColumns") {
        Some(shown) => {
            COLUMNS.iter().map(|(key, ..)| *key).filter(|key| shown.iter().any(|s| s == key)).collect()
        }
        None => COLUMNS.iter().filter(|(.., shown)| *shown).map(|(key, ..)| *key).collect(),
    }
}

fn order(app: &AppSettings) -> (OrderBy, bool) {
    let by = OrderBy::read(app.get::<String>("connectionOrderBy").as_deref());
    (by, app.get::<String>("connectionDirection").as_deref() != Some("desc"))
}

fn shows_icons(m: &Model) -> bool {
    m.app.get::<bool>("displayIcon").unwrap_or(true) && m.core.0.str("find-process-mode") != Some("off")
}

fn shows_names(m: &Model) -> bool {
    m.app.get::<bool>("displayAppName").unwrap_or(true)
}

/// The connections the page shows: of the tab, of the process opened, those the filter leaves, in order.
pub fn shown_connections(m: &Model) -> Vec<&Entry> {
    let (live, seen) = (&m.live, &m.seen);
    let all: Box<dyn Iterator<Item = &Entry>> =
        if seen.closed { Box::new(live.closed.iter()) } else { Box::new(live.active.iter()) };
    let process = seen.process.as_deref().filter(|_| !classic(&m.app));
    let mut list: Vec<&Entry> = all
        .filter(|entry| process.is_none_or(|key| entry.process_key() == key))
        .filter(|entry| matches(entry, &seen.filter))
        .collect();
    if table_view(&m.app) {
        if let Some(column) = m.app.get::<String>("connectionTableSortColumn") {
            let ascending = m.app.get::<String>("connectionTableSortDirection").as_deref() != Some("desc");
            sort_table(&mut list, &column, ascending);
        }
    } else {
        let (by, ascending) = order(&m.app);
        sort(&mut list, by, ascending);
    }
    list
}

fn shown_processes(m: &Model) -> Vec<Process> {
    let filter = m.seen.filter.to_lowercase();
    let mut list = m.live.processes();
    if !filter.is_empty() {
        list.retain(|process| {
            let name = name_of(m, process.key.as_str()).unwrap_or_default();
            format!("{} {} {}", process.name, name, process.key).to_lowercase().contains(&filter)
        });
    }
    list
}

/// The app's name for a process path, when it has been looked up and names are shown.
fn name_of<'a>(m: &'a Model, path: &str) -> Option<&'a str> {
    shows_names(m).then(|| m.apps.get(path)?.name.as_deref()).flatten()
}

/// How far the title and the bar reach down: the lists scroll under them.
const COVER: f32 = HEADER + BAR - super::LIST_ROOM;

pub fn page(m: &Model) -> View<'_> {
    let processes = !classic(&m.app) && m.seen.process.is_none();
    let (content, under) = if processes { process_list(m) } else { connection_list(m) };
    let top = column![top(m, processes), bar(m, processes)];
    if under { super::under_top(m, top, COVER, content) } else { super::over(top, COVER, content) }
}

fn top(m: &Model, processes: bool) -> View<'_> {
    let (look, t) = (m.look, m.t);
    let title: View = match (&m.seen.process, processes) {
        (Some(key), false) if !classic(&m.app) => {
            let name = name_of(m, key)
                .map(str::to_owned)
                .or_else(|| m.live.processes().into_iter().find(|p| &p.key == key).map(|p| p.name))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| t.unknown_process.to_owned());
            let mut line = row![].spacing(8).align_y(Alignment::Center);
            if shows_icons(m) {
                line = line.push(app_icon(m, key, &name, 24.0, 6.0, 10.0));
            }
            line.push(label(name).weight(Weight::Bold).size(20.0, 30.0).color(look.fg)).into()
        }
        _ => label(t.connections).weight(Weight::Bold).size(20.0, 30.0).color(look.fg).into(),
    };
    // An open process shows its own traffic, as its card in the list of processes does.
    let open = m.seen.process.as_ref().filter(|_| !processes && !classic(&m.app));
    let (down, up) = open
        .and_then(|key| m.live.processes().into_iter().find(|p| &p.key == key))
        .map_or((m.live.down_total, m.live.up_total), |p| (p.down, p.up));
    let totals = down_up(look, amount(down), amount(up), look.fg2, (16.0, 24.0), 12.0);
    let mut line = row![title, space().width(Length::Fill), container(totals).padding([0, 4])]
        .spacing(4)
        .align_y(Alignment::Center);
    if !processes {
        let sign = if table_view(&m.app) { Icon::List } else { Icon::Table };
        let other = if table_view(&m.app) { "list" } else { "table" };
        line = line.push(icon_button(
            m,
            sign,
            false,
            Some(Action::Set("connectionViewMode", Value::Text(other.into()))),
            if table_view(&m.app) { t.to_list } else { t.to_table },
        ));
    }
    let pause = if m.live.paused { Icon::Play } else { Icon::Pause };
    line = line.push(icon_button(
        m,
        pause,
        false,
        Some(Action::PauseConnections),
        if m.live.paused { t.resume } else { t.pause },
    ));
    if !processes {
        let sign = if m.seen.closed { Icon::Trash } else { Icon::Close };
        let count = shown_connections(m).len();
        // The count sits in the button's top right corner, and is left out when there is nothing to close.
        let badge = (count > 0).then(|| {
            let badge = container(
                label(count.to_string()).medium().face(Face::Fixed).size(8.0, 8.0).color(look.primary_fg),
            )
            .center(12)
            .style(move |_| container::Style {
                background: Some(look.accent.into()),
                border: iced::border::rounded(6),
                ..Default::default()
            });
            container(badge).align_right(28)
        });
        let button = icon_button(
            m,
            sign,
            false,
            Some(Action::CloseShownConnections),
            if m.seen.closed { t.clear_closed } else { t.close_all },
        );
        line = line.push(stack![button].push(badge));
    }
    line = line.push(icon_button(
        m,
        Icon::Sliders,
        false,
        Some(Action::ConnectionSettings(true)),
        t.connection_settings,
    ));
    mouse_area(
        container(line)
            .padding(Padding { top: 0.0, right: SIDE + super::caption::room(m), bottom: 0.0, left: SIDE })
            .height(HEADER)
            .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(Action::Drag)
    .on_double_click(Action::Zoom)
    .into()
}

/// A count in a pill: the accent for open connections, red for closed ones. No closed connections is
/// a quiet outlined pill, as in the list of processes.
fn badge<'a>(look: &'static Look, count: usize, closed: bool, size: f32) -> View<'a> {
    let (fill, ink, edge) = match (closed, count) {
        (true, 0) => (Color::TRANSPARENT, look.fg2, look.line_strong),
        (true, _) => (Color { a: 0.6, ..look.bad }, Color::WHITE, Color::TRANSPARENT),
        (false, _) => (look.accent, look.primary_fg, Color::TRANSPARENT),
    };
    container(label(count.to_string()).medium().face(Face::Fixed).size(size, size).color(ink))
        .padding([3, 6])
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: iced::border::rounded(99).width(1).color(edge),
            ..Default::default()
        })
        .into()
}

fn bar(m: &Model, processes: bool) -> View<'_> {
    let (look, t) = (m.look, m.t);
    let mut line = row![].spacing(8).align_y(Alignment::Center).height(32);
    if processes {
        line = line
            .push(label(t.processes).size(14.0, 20.0).color(look.fg2))
            .push(badge(look, m.live.processes().len(), false, 12.0))
            .push(super::search_field(m, &m.seen.filter, 180.0, Action::FilterConnections));
    } else {
        if !classic(&m.app) {
            let back = row![icon(Icon::ArrowLeft, 16.0), label(t.back).medium().size(13.0, 18.0)]
                .spacing(6)
                .align_y(Alignment::Center);
            line = line.push(
                press(look, back)
                    .glass()
                    .on(crate::ui::glass::PAGE)
                    .height(28)
                    .padding([0, 12])
                    .ink(look.fg, look.fg)
                    .on_press(Action::OpenProcess(None)),
            );
        }
        line =
            line.push(tabs(m)).push(super::search_field(m, &m.seen.filter, 180.0, Action::FilterConnections));
        if table_view(&m.app) {
            let columns = row![icon(Icon::Sliders, 16.0), label(t.table_columns).medium().size(13.0, 18.0)]
                .spacing(6)
                .align_y(Alignment::Center);
            line = line.push(
                press(look, columns)
                    .glass()
                    .on(crate::ui::glass::PAGE)
                    .height(28)
                    .padding([0, 12])
                    .ink(look.fg, look.fg)
                    .on_press_at(|at| Action::ColumnMenu(Some(at))),
            );
        } else {
            line = line.push(order_list(m));
        }
    }
    container(line)
        .padding(Padding { top: 0.0, right: SIDE, bottom: BAR - 32.0 - super::LIST_ROOM, left: SIDE })
        .into()
}

/// Active and Closed, each with its count.
fn tabs(m: &Model) -> View<'_> {
    let (look, t, live) = (m.look, m.t, &m.live);
    let process = m.seen.process.as_deref().filter(|_| !classic(&m.app));
    let counted = |list: &mut dyn Iterator<Item = &Entry>| {
        list.filter(|entry| process.is_none_or(|key| entry.process_key() == key)).count()
    };
    let active = counted(&mut live.active.iter());
    let closed = counted(&mut live.closed.iter());
    let tab = |count: usize, name: &'static str, closed: bool| {
        row![badge(look, count, closed, 12.0), label(name).medium().size(12.0, 16.0)]
            .spacing(8)
            .align_y(Alignment::Center)
    };
    // On the page's own background.
    let page = Under::Pane(crate::ui::look::Pane {
        tint: Color::TRANSPARENT,
        saturation: 1.0,
        shadow: Color::TRANSPARENT,
    });
    let tabs = crate::ui::choice::segments(look, 28.0, Some(usize::from(m.seen.closed)), |at| {
        Action::ConnectionsTab(at == 1)
    })
    .on(page)
    .pill()
    .push(container(tab(active, t.conn_active, false)).padding([0, 10]), true)
    .push(container(tab(closed, t.conn_closed, true)).padding([0, 10]), true);
    // As wide as the longer tab needs, each tab half of it.
    let need = |count: usize, name: &str| {
        let digits = count.to_string().len() as f32;
        20.0 + (digits * 7.0 + 12.0).max(20.0)
            + 8.0
            + name.chars().map(|c| if c > '\u{2e80}' { 12.0 } else { 6.9 }).sum::<f32>()
    };
    let width = 2.0 * need(active, t.conn_active).max(need(closed, t.conn_closed)) + 8.0;
    container(tabs).width(width).into()
}

fn order_list(m: &Model) -> View<'_> {
    let t = m.t;
    let (by, ascending) = order(&m.app);
    let name = move |order: OrderBy| match order {
        OrderBy::Download => t.by_download,
        OrderBy::Upload => t.by_upload,
        OrderBy::DownloadSpeed => t.by_download_speed,
        OrderBy::UploadSpeed => t.by_upload_speed,
        OrderBy::Time => t.by_time,
        OrderBy::Process => t.by_process,
    };
    let names: Vec<&'static str> = OrderBy::ALL.iter().map(|order| name(*order)).collect();
    let list = pick_list(names, Some(name(by)), move |chosen| {
        let order = OrderBy::ALL.into_iter().find(|order| name(*order) == chosen).unwrap_or_default();
        Action::Set("connectionOrderBy", Value::Text(order.key().into()))
    });
    let direction = if ascending { Icon::Ascending } else { Icon::Descending };
    let flip = Action::Set("connectionDirection", Value::Text(if ascending { "desc" } else { "asc" }.into()));
    let look = m.look;
    let flip = container(icon_button(m, direction, false, Some(flip), m.t.reverse_order)).style(move |_| {
        container::Style {
            background: Some(look.wash(0.04).into()),
            border: iced::border::rounded(8).width(1).color(look.line_strong),
            ..Default::default()
        }
    });
    row![super::core::styled(m, list, 200.0), flip].spacing(8).align_y(Alignment::Center).into()
}

/// A list of rows of one height, drawn only near what is in view, as 1.5's virtual list; with `true` when
/// it scrolls under the page's top.
fn process_list(m: &Model) -> (View<'_>, bool) {
    let list = shown_processes(m);
    if list.is_empty() {
        let nothing = if m.seen.filter.is_empty() {
            empty(m, Icon::AppWindow, m.t.empty_processes, m.t.empty_processes_text, None)
        } else {
            no_match(m)
        };
        return (nothing, false);
    }
    let list = std::rc::Rc::new(list);
    let count = list.len();
    let rows = super::windowed(
        m,
        LIST,
        m.seen.scrolled,
        HEADER + BAR,
        COVER,
        22.0,
        Action::ConnectionsScrolled,
        count,
        move |i| process_row(m, &list[i]),
    );
    (rows, true)
}

fn process_row<'a>(m: &'a Model, process: &Process) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let name = name_of(m, &process.key).map(str::to_owned).unwrap_or_else(|| {
        if process.name.is_empty() { t.unknown_process.to_owned() } else { process.name.clone() }
    });
    let mut title = row![label(name.clone()).medium().size(14.0, 20.0).color(look.fg)]
        .spacing(8)
        .align_y(Alignment::Center);
    if process.active > 0 {
        title = title.push(round_badge(look, process.active, false));
    }
    if process.closed > 0 {
        title = title.push(round_badge(look, process.closed, true));
    }
    let amounts = down_up(look, amount(process.down), amount(process.up), look.fg2, ROW_TEXT, 10.0);
    let mut second = row![amounts].spacing(6);
    if process.down_speed > 0 || process.up_speed > 0 {
        let ink = if process.active > 0 { live(look) } else { look.fg2 };
        second = second.push(label("|").size(12.0, 16.0).color(Color { a: 0.4, ..look.fg3 })).push(down_up(
            look,
            speed(process.down_speed),
            speed(process.up_speed),
            ink,
            ROW_TEXT,
            10.0,
        ));
    }
    let mut line = row![].align_y(Alignment::Center);
    if shows_icons(m) {
        line = line.push(
            container(app_icon(m, &process.key, &name, 32.0, 8.0, 12.0)).padding(Padding::ZERO.left(12)),
        );
    }
    let words = column![title, second].width(Length::Fill);
    line = line
        .push(container(words).padding(Padding {
            top: 0.0,
            right: 4.0,
            bottom: 0.0,
            left: if shows_icons(m) { 12.0 } else { 16.0 },
        }))
        .push(
            container(icon(Icon::ChevronRight, 16.0).color(Color { a: 0.5, ..look.fg3 }))
                .padding(Padding::ZERO.right(12)),
        );
    let key = process.key.clone();
    card(look, &m.clock, container(line).center_y(ROW).width(Length::Fill))
        .on_press(move |_| Action::OpenProcess(Some(key.clone())))
        .into()
}

/// A count 20 px high, as on a process's row: a circle for one digit, a pill for more.
fn round_badge<'a>(look: &'static Look, count: usize, closed: bool) -> View<'a> {
    let (fill, ink, edge) = if closed {
        (Color::TRANSPARENT, look.fg2, look.line_strong)
    } else {
        (look.accent, look.primary_fg, Color::TRANSPARENT)
    };
    let number = label(count.to_string()).medium().face(Face::Fixed).size(11.0, 16.5).color(ink);
    let badge = if count < 10 {
        container(number).center(20)
    } else {
        container(number).center_y(20).padding([0, 6])
    };
    badge
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: iced::border::rounded(10).width(1).color(edge),
            ..Default::default()
        })
        .into()
}

/// The size and line height of the second line of a row.
const ROW_TEXT: (f32, f32) = (12.0, 16.0);

/// The colour of a live speed: the accent, lighter in dark, where the accent's blue would sink into the
/// bright background behind the glass.
fn live(look: &Look) -> Color {
    if look.dark { look.accent_text } else { look.accent }
}

/// Down and up, each a quiet arrow beside its number, with a gap between the two.
fn down_up<'a>(
    look: &'static Look,
    down: String,
    up: String,
    ink: Color,
    (size, line): (f32, f32),
    gap: f32,
) -> View<'a> {
    let one = |arrow: &'static str, number: String| {
        row![
            label(arrow).size(size, line).color(look.fg3),
            label(number).face(Face::Fixed).size(size, line).color(ink)
        ]
        .spacing(3)
        .align_y(Alignment::Center)
    };
    row![one("↓", down), one("↑", up)].spacing(gap).align_y(Alignment::Center).into()
}

/// The app's icon, or the first two letters of its name on a grey square.
fn app_icon<'a>(m: &'a Model, path: &str, name: &str, size: f32, radius: f32, letters: f32) -> View<'a> {
    if let Some(picture) = m.apps.get(path).and_then(|app| app.icon.clone()) {
        return iced::widget::image(picture).width(size).height(size).into();
    }
    let look = m.look;
    let initials: String = name.chars().take(2).collect::<String>().to_uppercase();
    container(label(initials).weight(Weight::Semibold).size(letters, letters + 4.0).color(look.fg2))
        .center(size)
        .style(move |_| container::Style {
            background: Some(look.wash(0.08).into()),
            border: iced::border::rounded(radius),
            ..Default::default()
        })
        .into()
}

/// The connections as rows, or in a table in a frame of its own; with `true` when they scroll under the
/// page's top.
fn connection_list(m: &Model) -> (View<'_>, bool) {
    let list = shown_connections(m);
    if list.is_empty() {
        return (empty_connections(m), false);
    }
    if table_view(&m.app) {
        return (table(m, list), false);
    }
    let list = std::rc::Rc::new(list);
    let count = list.len();
    let rows = super::windowed(
        m,
        LIST,
        m.seen.scrolled,
        HEADER + BAR,
        COVER,
        22.0,
        Action::ConnectionsScrolled,
        count,
        move |i| connection_row(m, list[i]),
    );
    (rows, true)
}

fn connection_row<'a>(m: &'a Model, entry: &'a Entry) -> View<'a> {
    let look = m.look;
    let in_process = !classic(&m.app) && m.seen.process.is_some();
    let process_name = name_of(m, &entry.item.metadata.process_path).unwrap_or(entry.process_name());
    let title = if in_process {
        entry.destination().to_owned()
    } else {
        format!("{process_name} → {}", entry.destination())
    };
    let ago = m.t.ago(m.now - entry.started() * 1000);
    let close = if entry.active {
        let amber = crate::ui::look::rgb(0xf59e0b);
        press(look, icon(Icon::Close, 16.0)).ink(amber, amber)
    } else {
        press(look, icon(Icon::Trash, 16.0)).ink(look.bad, look.bad)
    };
    let close =
        close.width(28).height(28).radius(8.0).on_press(Action::CloseConnection(entry.item.id.clone()));
    let top = row![
        label(title).medium().size(14.0, 20.0).color(look.fg).width(Length::Fill),
        label(ago).size(11.0, 16.5).color(look.fg2),
        close
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let divider = || label("|").size(12.0, 16.0).color(Color { a: 0.4, ..look.fg3 });
    let mut second = row![
        label(entry.kind()).size(12.0, 16.0).color(look.fg2),
        divider(),
        label(entry.item.chains.first().cloned().unwrap_or_default()).size(12.0, 16.0).color(look.fg2),
        divider(),
        down_up(look, amount(entry.item.download), amount(entry.item.upload), look.fg2, ROW_TEXT, 10.0),
    ]
    .spacing(6);
    if entry.down_speed > 0 || entry.up_speed > 0 {
        let ink = if entry.active { live(look) } else { look.fg2 };
        second = second.push(divider()).push(down_up(
            look,
            speed(entry.down_speed),
            speed(entry.up_speed),
            ink,
            ROW_TEXT,
            10.0,
        ));
    }
    let mut line = row![].align_y(Alignment::Center);
    let with_icon = shows_icons(m) && !in_process;
    if with_icon {
        let path = &entry.item.metadata.process_path;
        line = line.push(
            container(app_icon(m, path, process_name, 32.0, 8.0, 12.0)).padding(Padding::ZERO.left(12)),
        );
    }
    let words = column![top, second].width(Length::Fill);
    line = line.push(container(words).padding(Padding {
        top: 0.0,
        right: 12.0,
        bottom: 0.0,
        left: if with_icon { 12.0 } else { 16.0 },
    }));
    let id = entry.item.id.clone();
    card(look, &m.clock, container(line).center_y(ROW).width(Length::Fill))
        .on_press(move |_| Action::ShowConnection(Some(id.clone())))
        .into()
}

fn no_match(m: &Model) -> View<'_> {
    let t = m.t;
    empty(
        m,
        Icon::SearchX,
        t.empty_filter,
        t.empty_filter_text,
        Some((t.clear_filter, Action::FilterConnections(String::new()))),
    )
}

fn empty_connections(m: &Model) -> View<'_> {
    let t = m.t;
    if !m.seen.filter.is_empty() {
        return no_match(m);
    }
    if m.seen.closed {
        return empty(m, Icon::History, t.empty_closed, t.empty_closed_text, None);
    }
    // An app with only closed connections opens on an empty Active tab: offer the way out.
    let process = m.seen.process.as_deref().filter(|_| !classic(&m.app));
    let closed = m.live.closed.iter().any(|entry| process.is_none_or(|key| entry.process_key() == key));
    let action = closed.then_some((t.show_closed, Action::ConnectionsTab(true)));
    empty(m, Icon::Unplug, t.empty_active, t.empty_active_text, action)
}

fn empty<'a>(
    m: &Model,
    sign: Icon,
    title: &'a str,
    text: &'a str,
    action: Option<(&'a str, Action)>,
) -> View<'a> {
    let look = m.look;
    let button = action.map(|(name, action)| {
        press(look, label(name).medium().size(13.0, 18.0))
            .glass()
            .on(crate::ui::glass::PAGE)
            .height(28)
            .padding([0, 12])
            .ink(look.fg, look.fg)
            .on_press(action)
            .into()
    });
    container(super::empty_words(m, Some(sign), title, text, button))
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(Padding::ZERO.top(super::LIST_ROOM))
        .into()
}

fn column_name(m: &Model, key: &str) -> &'static str {
    let t = m.t;
    match key {
        "status" => t.column_status,
        "establishTime" => t.column_established,
        "type" => t.column_type,
        "host" => t.column_host,
        "sniffHost" => t.column_sniff_host,
        "process" => t.column_process,
        "processPath" => t.column_process_path,
        "rule" => t.column_rule,
        "proxyChain" => t.column_chain,
        "sourceIP" => t.column_source_ip,
        "sourcePort" => t.column_source_port,
        "destinationPort" => t.column_destination_port,
        "inboundIP" => t.column_inbound_ip,
        "inboundPort" => t.column_inbound_port,
        "downloadSpeed" => t.column_down_speed,
        "uploadSpeed" => t.column_up_speed,
        "download" => t.column_download,
        "upload" => t.column_upload,
        "dscp" => t.column_dscp,
        "remoteDestination" => t.column_remote,
        _ => t.column_dns_mode,
    }
}

fn table<'a>(m: &'a Model, list: Vec<&'a Entry>) -> View<'a> {
    let look = m.look;
    let columns = table_columns(&m.app);
    let width_of =
        |key: &str| COLUMNS.iter().find(|(name, ..)| *name == key).map_or(100.0, |(_, width, _)| *width);
    let sorted = m.app.get::<String>("connectionTableSortColumn");
    let down = m.app.get::<String>("connectionTableSortDirection").as_deref() == Some("desc");
    let mut head = row![].height(TABLE_HEAD).align_y(Alignment::Center);
    for key in &columns {
        let mut name = label(column_name(m, key)).weight(Weight::Semibold).size(12.0, 16.0);
        if sorted.as_deref() == Some(*key) {
            name = name.then(if down { " ↓" } else { " ↑" }, Weight::Semibold, look.fg3);
        }
        let key: &'static str = key;
        head = head.push(
            press(
                look,
                aligned(key, container(name).padding([0, 12]).center_y(TABLE_HEAD).width(Length::Fill)),
            )
            .width(width_of(key))
            .height(TABLE_HEAD)
            .radius(0.0)
            .ink(look.fg3, look.fg)
            .on_press(Action::SortTable(key)),
        );
    }
    head = head.push(space().width(CLOSE_COLUMN));
    let rule = move || container(space().height(1)).width(Length::Fill).style(move |_| look.line.into());
    // No tint under the head: a tint's square corners would show past the card's round ones.
    let mut body = column![head];
    for entry in list {
        body = body.push(rule());
        let mut line = row![].height(TABLE_ROW).align_y(Alignment::Center);
        for key in &columns {
            let cell_view: View = if *key == "status" {
                status(m, entry.active)
            } else {
                let text = cell(entry, key, |started| m.t.ago(m.now - started * 1000)).text().to_owned();
                let size = if *key == "type" { 12.0 } else { 13.0 };
                label(text).face(face_of(key)).size(size, 20.0).color(look.fg).into()
            };
            line = line
                .push(aligned(key, container(cell_view).padding([0, 12]).width(width_of(key)).clip(true)));
        }
        let close = if entry.active {
            let amber = crate::ui::look::rgb(0xf59e0b);
            press(look, icon(Icon::Close, 16.0)).ink(amber, amber)
        } else {
            press(look, icon(Icon::Trash, 16.0)).ink(look.bad, look.bad)
        };
        line = line.push(
            container(
                close
                    .width(28)
                    .height(28)
                    .radius(14.0)
                    .on_press(Action::CloseConnection(entry.item.id.clone())),
            )
            .center_x(CLOSE_COLUMN),
        );
        let id = entry.item.id.clone();
        // The card's edge closes the last row.
        body = body.push(press(look, line).radius(0.0).tint(0.05).on_press(Action::ShowConnection(Some(id))));
    }
    let scroll = scrollable(body)
        .id(LIST)
        .direction(scrollable::Direction::Both {
            vertical: scrollable::Scrollbar::new().width(6).scroller_width(6).margin(3),
            horizontal: scrollable::Scrollbar::new().width(6).scroller_width(6).margin(3),
        })
        .style(move |_, status| scroll_bar(look.fg, status));
    // A glass card as tall as its rows, which scroll once they fill the page.
    let room = (m.size.height - COVER - super::LIST_ROOM - 12.0).max(200.0);
    let frame = container(crate::ui::pace::paced(scroll)).width(Length::Fill).max_height(room).clip(true);
    container(card(look, &m.clock, frame))
        .padding(Padding { top: super::LIST_ROOM, right: SIDE, bottom: 12.0, left: SIDE })
        .into()
}

/// Columns of numbers, which line up on their right edge, head and cells.
fn numeric(key: &str) -> bool {
    matches!(
        key,
        "downloadSpeed"
            | "uploadSpeed"
            | "download"
            | "upload"
            | "dscp"
            | "sourcePort"
            | "destinationPort"
            | "inboundPort"
    )
}

fn aligned<'a>(key: &str, cell: container::Container<'a, Action>) -> container::Container<'a, Action> {
    if numeric(key) { cell.align_x(iced::alignment::Horizontal::Right) } else { cell }
}

/// The face of a table column: digits of one width for amounts and speeds, the addresses' face for
/// addresses and ports, as Home's address tiles have.
fn face_of(key: &str) -> Face {
    match key {
        "downloadSpeed" | "uploadSpeed" | "download" | "upload" | "dscp" => Face::Fixed,
        "sourceIP" | "sourcePort" | "destinationPort" | "inboundIP" | "inboundPort" | "remoteDestination" => {
            Face::Mono
        }
        _ => Face::Text,
    }
}

fn status<'a>(m: &Model, active: bool) -> View<'a> {
    let look = m.look;
    let dot = container(space()).width(6).height(6).style(move |_| container::Style {
        background: Some((if active { look.accent } else { look.bad }).into()),
        border: iced::border::rounded(3),
        ..Default::default()
    });
    let name = if active { m.t.status_active } else { m.t.status_closed };
    container(
        row![dot, label(name).medium().size(12.0, 16.0).color(look.fg)].spacing(6).align_y(Alignment::Center),
    )
    .padding([2, 8])
    .style(move |_| container::Style {
        border: iced::border::rounded(4).width(1).color(look.line_strong),
        ..Default::default()
    })
    .into()
}

/// The menu of the table's columns, each with a check mark when shown.
pub fn column_menu(m: &Model, at: Point) -> View<'_> {
    let look = m.look;
    let shown = table_columns(&m.app);
    let mut list = column![];
    for (key, ..) in COLUMNS {
        let on = shown.contains(&key);
        let mark: View =
            if on { icon(Icon::Check, 16.0).color(look.fg).into() } else { space().width(16).into() };
        let content = row![mark, label(column_name(m, key)).size(14.0, 20.0), space().width(Length::Fill)]
            .spacing(8)
            .align_y(Alignment::Center);
        list = list.push(
            press(look, content)
                .width(Length::Fill)
                .height(32)
                .padding([0, 8])
                .radius(8.0)
                .tint(0.06)
                .ink(look.fg, look.fg)
                .on_press(Action::ToggleColumn(key)),
        );
    }
    let (width, height) = (256.0, COLUMNS.len() as f32 * 32.0 + 10.0);
    // Below the button that opened it, scrolling in the room left there, so it does not cover the button.
    let room = (m.size.height - (at.y + 20.0) - 16.0).max(160.0);
    let surface = container(crate::ui::pace::paced(scrollable(list).height(Length::Shrink)))
        .padding(5)
        .width(width)
        .max_height(room)
        .style(move |_| container::Style {
            border: iced::border::rounded(12).width(1).color(look.line_strong),
            ..Default::default()
        });
    let surface = crate::ui::frost::frosted(look, 12.0, surface);
    let at = fit(m, Point::new(at.x - 20.0, at.y + 20.0), width, height.min(room));
    stack![
        mouse_area(space().width(Length::Fill).height(Length::Fill)).on_press(Action::ColumnMenu(None)),
        pin(opaque(surface)).x(at.x).y(at.y)
    ]
    .into()
}

/// The settings of Connections.
pub fn settings<'a>(m: &'a Model, interval: &'a str) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let set = |key: &'static str| move |on: bool| Action::Set(key, Value::Bool(on));
    let toggle = |on: bool, key: &'static str| -> View<'a> {
        switch(look, on, look.accent, false, Some(set(key))).on(Under::Solid(look.menu)).into()
    };
    let mode = super::segmented_in_dialog(
        m,
        vec![t.classic_view, t.process_view],
        Some(usize::from(!classic(&m.app))),
        |at| {
            Action::Set("connectionListMode", Value::Text(if at == 0 { "classic" } else { "process" }.into()))
        },
    );
    let unit = label(t.ms).size(13.0, 18.0).color(look.fg3);
    let field = text_field(
        m,
        t.refresh_default,
        interval,
        Some(Action::ConnectionInterval),
        Some(150.0),
        false,
        32.0,
    );
    // Beside the field: over it, the unit covered the end of a longer hint.
    let interval = row![field, unit].spacing(8).align_y(Alignment::Center);
    let mut rows = vec![
        setting(m, t.list_mode, mode),
        setting(m, t.show_app_icon, toggle(m.app.get("displayIcon").unwrap_or(true), "displayIcon")),
    ];
    if cfg!(target_os = "macos") {
        rows.push(setting(m, t.show_app_name, toggle(shows_names(m), "displayAppName")));
    }
    rows.push(setting(m, t.refresh_interval, interval));
    let close = super::editor::secondary_button(m, t.close, Action::ConnectionSettings(false));
    let body = column![
        label(t.connection_settings).weight(Weight::Semibold).size(18.0, 24.0).color(look.fg),
        ruled(m, rows),
        row![space().width(Length::Fill), close],
    ]
    .spacing(12);
    dialog(m, 576.0, body, Action::ConnectionSettings(false))
}

/// What a row of the details copies: the value as shown, and the rules made from it.
fn rule_forms(value: &[String], prefixes: &[&str]) -> Vec<String> {
    let sub_domains = |domain: &str| -> Vec<String> {
        let parts: Vec<&str> = domain.split('.').collect();
        if parts.len() <= 2 {
            vec![domain.to_owned()]
        } else {
            (0..parts.len() - 1).map(|i| parts[i..].join(".")).collect()
        }
    };
    let forms = |prefix: &str, value: &str| -> Vec<String> {
        if prefix.is_empty() || value.is_empty() {
            return Vec::new();
        }
        match prefix {
            "DOMAIN-SUFFIX" => sub_domains(value).into_iter().map(|sub| format!("{prefix},{sub}")).collect(),
            "IP-ASN" | "SRC-IP-ASN" => vec![format!("{prefix},{}", value.split(' ').next().unwrap_or(value))],
            "IP-CIDR" | "SRC-IP-CIDR" => {
                vec![format!("{prefix},{value}{}", if value.contains(':') { "/128" } else { "/32" })]
            }
            _ => vec![format!("{prefix},{value}")],
        }
    };
    if value.len() > 1 {
        value.iter().zip(prefixes).flat_map(|(value, prefix)| forms(prefix, value)).collect()
    } else {
        let value = value.first().map_or("", String::as_str);
        prefixes.iter().flat_map(|prefix| forms(prefix, value)).collect()
    }
}

/// A row of the details: its name, what it shows, what it copies, and the rules made from it.
struct Detail {
    name: &'static str,
    shown: String,
    copies: Option<(String, Vec<String>)>,
    face: Face,
}

fn details(m: &Model, entry: &Entry) -> Vec<(&'static str, Vec<Detail>)> {
    let t = m.t;
    let info = &entry.item.metadata;
    let plain = |name, shown: String| Detail { name, shown, copies: None, face: Face::Text };
    let copy = |name, shown: String, value: Vec<String>, prefixes: &[&str]| {
        let raw = value.join(", ");
        Detail { name, shown, copies: Some((raw, rule_forms(&value, prefixes))), face: Face::Text }
    };
    let fixed = |detail: Detail| Detail { face: Face::Fixed, ..detail };
    let address = |detail: Detail| Detail { face: Face::Mono, ..detail };
    let one =
        |name, value: &str, prefixes: &[&str]| copy(name, value.to_owned(), vec![value.to_owned()], prefixes);
    let mut sections = vec![
        (
            t.section_traffic,
            vec![
                fixed(plain(t.download_speed, speed(entry.down_speed))),
                fixed(plain(t.upload_speed, speed(entry.up_speed))),
                fixed(plain(t.download_amount, amount(entry.item.download))),
                fixed(plain(t.upload_amount, amount(entry.item.upload))),
            ],
        ),
        (
            t.section_routing,
            vec![
                {
                    let rule = if entry.item.rule.is_empty() { t.no_rule.to_owned() } else { entry.rule() };
                    one(t.column_rule, &rule, &[])
                },
                plain(t.proxy_chain, entry.item.chains.iter().rev().cloned().collect::<Vec<_>>().join(" → ")),
                copy(
                    t.connection_type,
                    entry.kind(),
                    vec![info.kind.clone(), info.network.clone()],
                    &["IN-TYPE", "NETWORK"],
                ),
            ],
        ),
    ];
    let mut network = Vec::new();
    let add = |rows: &mut Vec<Detail>, name, value: &str, prefixes: &[&str]| {
        if !value.is_empty() {
            rows.push(one(name, value, prefixes));
        }
    };
    let add_address = |rows: &mut Vec<Detail>, name, value: &str, prefixes: &[&str]| {
        if !value.is_empty() {
            rows.push(address(one(name, value, prefixes)));
        }
    };
    add(&mut network, t.host, &info.host, &["DOMAIN", "DOMAIN-SUFFIX"]);
    add(&mut network, t.sniff_host, &info.sniff_host, &["DOMAIN", "DOMAIN-SUFFIX"]);
    add_address(&mut network, t.destination_ip, &info.destination_ip, &["IP-CIDR"]);
    if !info.destination_geo_ip.is_empty() {
        network.push(copy(
            t.destination_geoip,
            info.destination_geo_ip.join(", "),
            info.destination_geo_ip.clone(),
            &["GEOIP"],
        ));
    }
    add(&mut network, t.destination_asn, &info.destination_ip_asn, &["IP-ASN"]);
    add_address(&mut network, t.source_ip, &info.source_ip, &["SRC-IP-CIDR"]);
    if !info.source_geo_ip.is_empty() {
        network.push(copy(
            t.source_geoip,
            info.source_geo_ip.join(", "),
            info.source_geo_ip.clone(),
            &["SRC-GEOIP"],
        ));
    }
    add(&mut network, t.source_asn, &info.source_ip_asn, &["SRC-IP-ASN"]);
    add_address(&mut network, t.source_port, &info.source_port, &["SRC-PORT"]);
    add_address(&mut network, t.destination_port, &info.destination_port, &["DST-PORT"]);
    add_address(&mut network, t.remote_destination, &info.remote_destination, &["IP-CIDR"]);
    if !network.is_empty() {
        sections.push((t.section_network, network));
    }
    if !info.process.is_empty() && info.kind != "Inner" {
        let mut process = Vec::new();
        let (shown, value, prefixes) = if info.uid > 0 {
            (
                format!("{}({})", info.process, info.uid),
                vec![info.process.clone(), info.uid.to_string()],
                vec!["PROCESS-NAME", "UID"],
            )
        } else {
            (info.process.clone(), vec![info.process.clone()], vec!["PROCESS-NAME"])
        };
        process.push(copy(t.process_name, shown, value, &prefixes));
        add(&mut process, t.process_path, &info.process_path, &["PROCESS-PATH"]);
        sections.push((t.section_process, process));
    }
    let mut inbound = Vec::new();
    add_address(&mut inbound, t.inbound_ip, &info.inbound_ip, &["SRC-IP-CIDR"]);
    if info.inbound_port != "0" {
        // 1.5 shows the row when the port is empty too; there is nothing to copy then.
        inbound.push(address(one(t.inbound_port, &info.inbound_port, &["SRC-PORT"])));
    }
    add(&mut inbound, t.inbound_name, &info.inbound_name, &["IN-NAME"]);
    add(&mut inbound, t.inbound_user, &info.inbound_user, &["IN-USER"]);
    if !inbound.is_empty() {
        sections.push((t.section_inbound, inbound));
    }
    let mut other = Vec::new();
    if info.dscp != 0 {
        other.push(fixed(one("DSCP", &info.dscp.to_string(), &["DSCP"])));
    }
    if !info.dns_mode.is_empty() {
        other.push(plain(t.dns_mode, info.dns_mode.clone()));
    }
    if !info.special_proxy.is_empty() {
        other.push(plain(t.special_proxy, info.special_proxy.clone()));
    }
    if !info.special_rules.is_empty() {
        other.push(plain(t.special_rule, info.special_rules.clone()));
    }
    if !other.is_empty() {
        sections.push((t.section_other, other));
    }
    sections
}

/// A connection's details as they were when opened.
pub fn detail<'a>(m: &'a Model, entry: &'a Entry) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let process = entry.process_name();
    let mut title = label(String::new()).weight(Weight::Semibold).size(16.0, 20.0).color(look.fg);
    if !process.is_empty() {
        title = label(process.to_owned())
            .weight(Weight::Semibold)
            .size(16.0, 20.0)
            .color(look.fg)
            .then(" → ", Weight::Normal, look.fg3)
            .then(entry.destination().to_owned(), Weight::Semibold, look.fg);
    } else {
        title = title.then(entry.destination().to_owned(), Weight::Semibold, look.fg);
    }
    let (state_fill, state_ink, state) = if entry.active {
        (look.accent, look.primary_fg, t.detail_active)
    } else {
        (Color { a: 0.6, ..look.bad }, Color::WHITE, t.detail_closed)
    };
    let state =
        container(label(state).medium().size(10.0, 15.0).color(state_ink)).padding([1, 6]).style(move |_| {
            container::Style {
                background: Some(state_fill.into()),
                border: iced::border::rounded(99),
                ..Default::default()
            }
        });
    let kind = container(label(entry.kind()).medium().size(10.0, 15.0).color(look.fg)).padding([1, 6]).style(
        move |_| container::Style {
            border: iced::border::rounded(6).width(1).color(look.line_strong),
            ..Default::default()
        },
    );
    let ago = label(t.ago(m.now - entry.started() * 1000)).size(11.0, 16.5).color(look.fg3);
    let badges = row![state, kind, ago].spacing(6).align_y(Alignment::Center);
    let mut sections = column![].spacing(12);
    let mut at = 0;
    for (name, rows) in details(m, entry) {
        let mut list = column![];
        let count = rows.len();
        for (i, row_data) in rows.into_iter().enumerate() {
            list = list.push(detail_row(m, at, row_data));
            if i + 1 < count {
                list = list.push(
                    container(space().height(1))
                        .width(Length::Fill)
                        .style(move |_| Color { a: 0.5, ..look.line }.into()),
                );
            }
            at += 1;
        }
        let surface = container(list).padding([4, 12]).width(Length::Fill).style(move |_| container::Style {
            background: Some(look.wash(0.03).into()),
            border: iced::border::rounded(8),
            ..Default::default()
        });
        sections = sections.push(
            column![
                label(name.to_uppercase()).medium().size(12.0, 16.0).color(Color { a: 0.7, ..look.fg3 }),
                surface
            ]
            .spacing(4),
        );
    }
    // As tall as its sections, up to a little over half the window, between two lines that rows scroll
    // behind, so a row the lower line cuts reads as one that goes on below.
    let scroll =
        scrollable(container(sections).padding(Padding { top: 6.0, right: 10.0, bottom: 8.0, left: 0.0 }))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(6).scroller_width(6).margin(1),
            ))
            .style(move |_, status| scroll_bar(look.fg, status));
    let scroll = container(crate::ui::pace::paced(scroll)).max_height((m.size.height * 0.55).round());
    let close = super::editor::secondary_button(m, t.close, Action::ShowConnection(None));
    let line =
        move || container(space().height(1)).width(Length::Fill).style(move |_| look.line_strong.into());
    let body = column![
        column![title.wrapped(), badges].spacing(8),
        column![line(), scroll, line()].spacing(0),
        row![space().width(Length::Fill), close]
    ]
    .spacing(16);
    let mut layers = stack![dialog(m, 510.0, body, Action::ShowConnection(None))];
    if let Some((row_at, at)) = m.seen.copy_menu
        && let Some(forms) = copy_forms(m, entry, row_at)
    {
        layers = layers.push(copy_menu(m, row_at, forms, at));
    }
    layers.into()
}

fn copy_forms(m: &Model, entry: &Entry, row_at: usize) -> Option<(String, Vec<String>)> {
    details(m, entry).into_iter().flat_map(|(_, rows)| rows).nth(row_at)?.copies
}

fn detail_row<'a>(m: &Model, at: usize, row_data: Detail) -> View<'a> {
    let look = m.look;
    let name = container(label(row_data.name).size(12.0, 16.0).color(look.fg3)).width(Length::Shrink);
    let value = label(row_data.shown)
        .face(row_data.face)
        .size(14.0, 20.0)
        .color(look.fg)
        .wrapped()
        .align(iced::advanced::text::Alignment::Right);
    let mut line = row![name, space().width(Length::Fill)].spacing(8).align_y(Alignment::Center);
    if let Some((raw, forms)) = row_data.copies {
        let copied = m.seen.copied == Some(at);
        let sign = if copied { icon(Icon::Check, 12.0).color(look.good) } else { icon(Icon::Copy, 12.0) };
        let button = press(look, sign).width(20).height(20).radius(5.0).ink(look.fg3, look.fg);
        let button = if forms.is_empty() {
            button.on_press(Action::CopyText(at, raw))
        } else {
            button.on_press_at(move |point| Action::CopyMenu(Some((at, point))))
        };
        line = line.push(button);
    }
    container(line.push(container(value).max_width(300))).padding([6, 0]).into()
}

fn copy_menu<'a>(m: &'a Model, row_at: usize, (raw, forms): (String, Vec<String>), at: Point) -> View<'a> {
    let look = m.look;
    let mut list = column![];
    let mut items = vec![(raw.clone(), raw)];
    items.extend(forms.into_iter().map(|form| (form.clone(), form)));
    let count = items.len();
    let widest = items.iter().map(|(shown, _)| shown.chars().count()).max().unwrap_or(10) as f32;
    // Room for capitals, which rules are written in.
    let width = (widest * 8.6 + 40.0).clamp(160.0, 460.0);
    for (shown, copies) in items {
        list = list.push(
            press(
                look,
                row![label(shown).size(14.0, 20.0), space().width(Length::Fill)].align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(32)
            .padding([0, 8])
            .radius(8.0)
            .tint(0.06)
            .ink(look.fg, look.fg)
            .on_press(Action::CopyText(row_at, copies)),
        );
    }
    let surface = container(list).padding(5).width(width).style(move |_| container::Style {
        border: iced::border::rounded(12).width(1).color(look.line_strong),
        ..Default::default()
    });
    let surface = crate::ui::frost::frosted(look, 12.0, surface);
    // Its right edge under the button, as 1.5's menu is aligned to the end.
    let corner = Point::new(at.x + 10.0 - width, at.y + 14.0);
    let height = count as f32 * 32.0 + 10.0;
    let corner = Point::new(
        corner.x.max(SIDEBAR + 8.0).min(m.size.width - 8.0 - width),
        corner.y.min(m.size.height - 8.0 - height),
    );
    stack![
        mouse_area(space().width(Length::Fill).height(Length::Fill)).on_press(Action::CopyMenu(None)),
        pin(opaque(surface)).x(corner.x).y(corner.y)
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against copying a rule that mihomo reads wrongly: a domain gives each of its parent
    // domains, an address gets its mask, an ASN loses its organization name.
    #[test]
    fn rows_copy_the_rules_made_from_their_value() {
        let one = |value: &str| vec![value.to_owned()];
        assert_eq!(
            rule_forms(&one("www.youtube.com"), &["DOMAIN", "DOMAIN-SUFFIX"]),
            ["DOMAIN,www.youtube.com", "DOMAIN-SUFFIX,www.youtube.com", "DOMAIN-SUFFIX,youtube.com"]
        );
        assert_eq!(rule_forms(&one("2001:db8::1"), &["IP-CIDR"]), ["IP-CIDR,2001:db8::1/128"]);
        assert_eq!(rule_forms(&one("142.250.74.46"), &["IP-CIDR"]), ["IP-CIDR,142.250.74.46/32"]);
        assert_eq!(rule_forms(&one("AS15169 Google LLC"), &["IP-ASN"]), ["IP-ASN,AS15169"]);
        assert_eq!(
            rule_forms(&["Safari".into(), "501".into()], &["PROCESS-NAME", "UID"]),
            ["PROCESS-NAME,Safari", "UID,501"]
        );
    }
}
