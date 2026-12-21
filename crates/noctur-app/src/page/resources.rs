//! External Resources, reached from Rules: the geo databases, and the proxy and rule providers.

use iced::font::Weight;
use iced::widget::{column, container, mouse_area, row, scrollable, space};
use iced::{Alignment, Length, Padding};

use super::settings::{Row, before, button, line, rows_card, toggle};
use super::{HEADER, View, icon_button, scroll_bar, segmented};
use crate::model::{Action, Model, Page, ResourceChange};
use crate::resources::Kind;
use crate::ui::icon::Icon;
use crate::ui::text::label;

const SIDE: f32 = 22.0;
const ROW: f32 = 48.0;
/// The links mihomo downloads the geo databases from unless the settings name others.
pub const GEO_LINKS: [(&str, &str); 4] = [
    ("geoip", "https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geoip-lite.dat"),
    ("geosite", "https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geosite.dat"),
    ("mmdb", "https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geoip.metadb"),
    ("asn", "https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/GeoLite2-ASN.mmdb"),
];

fn change(change: ResourceChange) -> Action {
    Action::Resource(change)
}

/// A geo link as saved, or mihomo's own.
pub fn saved_link(m: &Model, at: usize) -> String {
    let (key, default) = GEO_LINKS[at];
    m.core.0.map("geox-url").and_then(|links| links.str(key)).unwrap_or(default).to_owned()
}

pub fn saved_interval(m: &Model) -> String {
    m.core.0.i64("geo-update-interval").unwrap_or(24).to_string()
}

pub fn page(m: &Model) -> View<'_> {
    let look = m.look;
    let title = label(m.t.resources_title).weight(Weight::Bold).size(20.0, 30.0).color(look.fg);
    let top = row![icon_button(m, Icon::Back, false, Some(Action::Go(Page::Rules)), m.t.back), title]
        .spacing(6)
        .align_y(Alignment::Center)
        .padding(Padding { top: super::ROOM, right: 16.0, bottom: 0.0, left: 16.0 })
        .height(HEADER - super::ROOM);
    let top = mouse_area(top).on_press(Action::Drag).on_double_click(Action::Zoom);
    let mut cards = column![rows_card(m, geo(m))].spacing(18);
    if !m.resources.proxies.is_empty() {
        cards = cards.push(rows_card(m, proxy_providers(m)));
    }
    if !m.resources.rules.is_empty() {
        cards = cards.push(rows_card(m, rule_providers(m)));
    }
    let list =
        scrollable(container(cards).padding(Padding { top: HEADER, right: SIDE, bottom: 16.0, left: SIDE }))
            .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))
            .style(move |_, status| scroll_bar(look.fg, status))
            .height(Length::Fill);
    super::under_top(m, top, HEADER - super::ROOM, list)
}

fn link_field<'a>(m: &Model, at: usize, text: &'a str, saved: bool) -> View<'a> {
    let field = super::form::text_field(
        m,
        "",
        text,
        Some(move |text| change(ResourceChange::TypeGeo(at, text))),
        Some(620.0),
        false,
        32.0,
    );
    let confirm: Option<View> =
        (!saved).then(|| button(m, m.t.confirm, false, false, change(ResourceChange::ConfirmGeo(at))));
    before(confirm.into_iter().collect(), field)
}

fn geo(m: &Model) -> Vec<Row<'_>> {
    let (t, res) = (m.t, &m.resources);
    let names = [t.geoip_database, t.geosite_database, t.mmdb_database, t.asn_database];
    let mut rows: Vec<Row> = (0..4)
        .map(|at| {
            line(m, names[at], None, link_field(m, at, &res.links[at], res.links[at] == saved_link(m, at)))
        })
        .collect();
    let dat = m.core.0.bool("geodata-mode").unwrap_or(false);
    rows.push(line(
        m,
        t.geo_mode,
        None,
        segmented(m, vec!["db", "dat"], Some(usize::from(dat)), |at| {
            change(ResourceChange::DatMode(at == 1))
        }),
    ));
    let auto = m.core.0.bool("geo-auto-update").unwrap_or(false);
    let update = icon_button(
        m,
        Icon::Refresh,
        res.updating_geo,
        (!res.updating_geo).then(|| change(ResourceChange::UpdateGeo)),
        m.t.update,
    );
    let title = row![label(t.geo_auto_update).medium().size(13.0, 19.5).color(m.look.fg), update]
        .spacing(6)
        .align_y(Alignment::Center);
    let view = row![
        title,
        space().width(Length::Fill),
        toggle(m, auto, |on| change(ResourceChange::AutoUpdate(on)))
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .padding([0, 14])
    .height(ROW);
    rows.push(Row { view: view.into(), height: ROW + 1.0 });
    if auto {
        let field = super::form::text_field(
            m,
            "",
            &res.interval,
            Some(|text| change(ResourceChange::TypeInterval(text))),
            Some(100.0),
            false,
            32.0,
        );
        let confirm: Option<View> = (res.interval != saved_interval(m))
            .then(|| button(m, t.confirm, false, false, change(ResourceChange::ConfirmInterval)));
        rows.push(line(m, t.geo_interval, None, before(confirm.into_iter().collect(), field)));
    }
    rows
}

/// A provider's row: its name and count, how long ago it was updated, and its two buttons.
fn provider_row<'a>(
    m: &'a Model,
    kind: Kind,
    name: &'a str,
    count: u64,
    updated: Option<&str>,
    file: bool,
    detail: Option<(String, String)>,
) -> Row<'a> {
    let look = m.look;
    let badge = container(label(count.to_string()).medium().size(12.0, 16.0).color(look.primary_fg))
        .padding([2, 8])
        .style(move |_| container::Style {
            background: Some(look.accent.into()),
            border: iced::border::rounded(99),
            ..Default::default()
        });
    let title = row![label(name).medium().size(13.0, 19.5).color(look.fg), badge]
        .spacing(8)
        .align_y(Alignment::Center);
    let ago = updated
        .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
        .map(|at| m.t.ago(m.now - at.timestamp_millis()))
        .unwrap_or_default();
    let busy = m.resources.updating.contains(&(kind, name.to_owned()));
    let view = row![
        title,
        space().width(Length::Fill),
        label(ago).size(12.0, 16.0).color(look.fg2),
        icon_button(
            m,
            if file { Icon::FileEdit } else { Icon::File },
            false,
            Some(change(ResourceChange::View(kind, name.into()))),
            m.t.view_file,
        ),
        icon_button(
            m,
            Icon::Refresh,
            busy,
            (!busy).then(|| change(ResourceChange::UpdateProvider(kind, name.into()))),
            m.t.update,
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    // The provider's plan or its format on a second line of the same row, in the size of the time.
    let Some((left, right)) = detail else {
        let view = container(view).padding([0, 14]).height(ROW).align_y(iced::alignment::Vertical::Center);
        return Row { view: view.into(), height: ROW + 1.0 };
    };
    let second = row![
        label(left).size(12.0, 16.0).color(look.fg2),
        space().width(Length::Fill),
        label(right).size(12.0, 16.0).color(look.fg2),
        // Under the time, past the two buttons.
        space().width(2.0 * 28.0 + 2.0 * 8.0),
    ]
    .spacing(8);
    let height = ROW + 16.0;
    let view = container(column![view, second].spacing(2))
        .padding([0, 14])
        .height(height)
        .align_y(iced::alignment::Vertical::Center);
    Row { view: view.into(), height: height + 1.0 }
}

fn heading<'a>(m: &Model, name: &'a str, kind: Kind) -> Row<'a> {
    let busy = m.resources.updating.iter().any(|(updating, _)| *updating == kind);
    line(
        m,
        name,
        None,
        button(m, m.t.update_all_providers, busy, false, change(ResourceChange::UpdateAll(kind))),
    )
}

fn proxy_providers(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let mut rows = vec![heading(m, t.proxy_provider, Kind::Proxies)];
    for provider in &m.resources.proxies {
        let count = provider.proxies.len() as u64;
        let plan = provider.traffic.as_ref().map(|plan| {
            // A provider's plan as Home and Profiles show a profile's.
            let used = crate::format::plan(plan.upload + plan.download);
            let total = crate::format::plan(plan.total);
            let ends =
                chrono::DateTime::from_timestamp(plan.expire, 0).filter(|_| plan.expire > 0).map_or_else(
                    || t.long_term.to_owned(),
                    |at| at.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string(),
                );
            (format!("{used} / {total}"), ends)
        });
        rows.push(provider_row(
            m,
            Kind::Proxies,
            &provider.name,
            count,
            provider.updated_at.as_deref(),
            provider.source == "File",
            plan,
        ));
    }
    rows
}

fn rule_providers(m: &Model) -> Vec<Row<'_>> {
    let t = m.t;
    let mut rows = vec![heading(m, t.rule_provider, Kind::Rules)];
    for provider in &m.resources.rules {
        let format =
            if provider.format.is_empty() { "InlineRule".to_owned() } else { provider.format.clone() };
        rows.push(provider_row(
            m,
            Kind::Rules,
            &provider.name,
            provider.rule_count,
            provider.updated_at.as_deref(),
            provider.source == "File",
            Some((format, format!("{}::{}", provider.source, provider.behavior))),
        ));
    }
    rows
}
