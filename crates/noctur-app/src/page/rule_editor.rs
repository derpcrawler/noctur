//! The rule changes editor, 1.5's "Edit Rules": a form for a new rule on the left, the profile's rules
//! with the user's changes on the right, and the changes as YAML in place of both.

use crate::ui::glass::Under;
use iced::font::Weight;
use iced::widget::{Space, column, container, row, scrollable, space, stack};
use iced::{Alignment, Color, Length};

use super::form::{dialog, text_field};
use super::{View, scroll_bar, search_field, windowed};
use crate::editor::Kind;
use crate::model::{Action, EditorAction, Model, Pick, RuleChange, RuleEditor};
use crate::rule_list::{Item, TYPES, parts, rule_type};
use crate::ui::highlight::{Colours, Settings};
use crate::ui::icon::{Icon, icon};
use crate::ui::press::press;
use crate::ui::switch::switch;
use crate::ui::text::{MONO, label};

/// The list's name for iced, to scroll it.
pub const LIST: &str = "rule changes";
/// The custom rules' green, 1.5's green-500.
const GREEN: Color = Color::from_rgb(0.133, 0.773, 0.369);

fn change(change: RuleChange) -> Action {
    Action::RuleEdit(change)
}

fn scrolled(y: f32) -> Action {
    change(RuleChange::Scrolled(y))
}

/// The rules the search leaves, by their place in the list.
pub fn shown(editor: &RuleEditor) -> Vec<usize> {
    let search = editor.search.to_lowercase();
    (0..editor.items.len()).filter(|&i| editor.items[i].rule.to_lowercase().contains(&search)).collect()
}

pub fn rule_editor<'a>(m: &'a Model, editor: &'a RuleEditor) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let (sign, mode) =
        if editor.yaml.is_some() { (Icon::ListTree, t.visual_mode) } else { (Icon::Code, t.yaml_mode) };
    let switch_mode = super::editor::secondary(
        m,
        row![icon(sign, 16.0), label(mode).medium().size(13.0, 18.0)].spacing(6).align_y(Alignment::Center),
        change(RuleChange::Yaml),
    );
    let top = row![
        label(t.rules_editor_title).weight(Weight::Semibold).size(18.0, 24.0).color(look.fg),
        space().width(Length::Fill),
        switch_mode
    ]
    .align_y(Alignment::Center);
    let body: View = match &editor.yaml {
        Some(document) => {
            let mut parts = column![yaml_area(m, document)].spacing(12).height(Length::Fill);
            if !document.problems.is_empty() {
                // As in Edit File: a problem takes the cursor to its line.
                parts = parts.push(super::editor::problems(m, &document.problems, |line| {
                    change(RuleChange::GoTo(line))
                }));
            }
            parts.into()
        }
        None => row![
            container(form(m, editor)).width(Length::FillPortion(5)).height(Length::Fill),
            container(Space::new().width(1).height(Length::Fill)).style(move |_| look.line.into()),
            container(list(m, editor)).width(Length::FillPortion(7)).height(Length::Fill),
        ]
        .spacing(20)
        .into(),
    };
    let cancel = super::editor::secondary_button(m, t.cancel, change(RuleChange::Close));
    let blocked = editor.load_error.is_some() && editor.yaml.is_none();
    let save =
        super::editor::save_button(m, t.save, editor.busy, (!blocked).then_some(change(RuleChange::Save)));
    let footer = row![space().width(Length::Fill), cancel, save].spacing(8).align_y(Alignment::Center);
    let content = column![top, container(body).height(Length::Fill), footer]
        .spacing(16)
        .height((m.size.height - 111.0 - 48.0).max(360.0));
    let shown = dialog(m, (m.size.width - 100.0).max(640.0), content, change(RuleChange::Close));
    if editor.asking {
        let question =
            super::editor::discard(m, change(RuleChange::KeepEditing), change(RuleChange::Discard));
        return iced::widget::stack![shown, question].into();
    }
    shown
}

fn yaml_area<'a>(m: &Model, document: &'a crate::editor::Document) -> View<'a> {
    use iced::widget::text_editor;
    let look = m.look;
    text_editor(&document.content)
        .id(super::EDITOR)
        .on_action(|action| change(RuleChange::InYaml(EditorAction(action))))
        .font(MONO)
        .size(13)
        .height(Length::Fill)
        .padding(12)
        .highlight_with::<Colours>(
            Settings { kind: Kind::Yaml, dark: look.dark, changes: None },
            |color, _| iced::advanced::text::highlighter::Format { color: Some(*color), font: None },
        )
        .style(move |_, _| text_editor::Style {
            background: look.field.into(),
            border: iced::border::rounded(10).width(1).color(look.line_strong),
            placeholder: look.fg3,
            value: look.fg,
            selection: Color { a: 0.35, ..look.accent },
        })
        .into()
}

fn caption<'a>(m: &Model, text: &'a str) -> View<'a> {
    label(text).medium().size(14.0, 20.0).color(m.look.fg).into()
}

/// A field that opens a list under it: the rule type, or the proxy with its own text.
fn chooser<'a>(m: &'a Model, editor: &'a RuleEditor, pick: Pick) -> View<'a> {
    let look = m.look;
    let open = editor.open == Some(pick);
    let next = change(RuleChange::Open((!open).then_some(pick)));
    let chevron = icon(if open { Icon::ChevronUp } else { Icon::ChevronDown }, 16.0).color(look.fg2);
    let field: View = match pick {
        Pick::Kind => {
            let words = row![
                label(editor.kind).size(14.0, 20.0).color(look.fg),
                space().width(Length::Fill),
                chevron
            ]
            .align_y(Alignment::Center);
            press(look, words)
                .width(Length::Fill)
                .height(36)
                .padding([0, 12])
                .radius(10.0)
                .glass()
                .on(Under::Solid(look.menu))
                .ink(look.fg, look.fg)
                .on_press(next)
                .into()
        }
        Pick::Target => {
            let input = text_field(
                m,
                m.t.proxy_placeholder,
                &editor.target,
                Some(|text| change(RuleChange::Target(text))),
                None,
                false,
                36.0,
            )
            // Room on the right for the button that opens the list.
            .padding(iced::Padding { top: 9.0, bottom: 9.0, left: 12.0, right: 40.0 });
            let toggle = press(look, chevron).width(28).height(28).radius(6.0).on_press(next);
            stack![
                input,
                container(toggle)
                    .align_right(Length::Fill)
                    .center_y(36)
                    .padding(iced::Padding::ZERO.right(4))
            ]
            .into()
        }
    };
    if !open {
        return field;
    }
    let names: Vec<&str> = match pick {
        Pick::Kind => TYPES.iter().map(|kind| kind.name).collect(),
        Pick::Target => editor.targets.iter().map(String::as_str).collect(),
    };
    let chosen = match pick {
        Pick::Kind => editor.kind,
        Pick::Target => editor.target.as_str(),
    };
    let rows = column(names.into_iter().map(|name| {
        let words = row![
            label(name).size(13.0, 18.0),
            space().width(Length::Fill),
            (name == chosen).then(|| icon(Icon::Check, 14.0).color(look.accent))
        ]
        .align_y(Alignment::Center);
        let action = match pick {
            Pick::Kind => change(RuleChange::Kind(rule_type(name).name)),
            Pick::Target => change(RuleChange::Target(name.to_owned())),
        };
        press(look, words)
            .width(Length::Fill)
            .height(30)
            .padding([0, 10])
            .radius(6.0)
            .tint(0.06)
            .ink(look.fg, look.fg)
            .on_press(action)
            .into()
    }));
    let list = scrollable(rows)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(6).scroller_width(6).margin(1),
        ))
        .style(move |_, status| scroll_bar(look.fg, status));
    let surface =
        container(crate::ui::pace::paced(list)).padding(4).max_height(220).width(Length::Fill).style(
            move |_| container::Style {
                background: Some(look.menu.into()),
                border: iced::border::rounded(10).width(1).color(look.line_strong),
                ..Default::default()
            },
        );
    column![field, surface].spacing(4).into()
}

fn form<'a>(m: &'a Model, editor: &'a RuleEditor) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let kind = rule_type(editor.kind);
    let mut form = column![caption(m, t.rule_type), chooser(m, editor, Pick::Kind)].spacing(8);
    if kind.name != "MATCH" {
        let payload = editor.payload.trim();
        let bad = !payload.is_empty() && !(kind.valid)(payload);
        let field = text_field(
            m,
            if kind.example.is_empty() { t.payload_placeholder } else { kind.example },
            &editor.payload,
            Some(|text| change(RuleChange::Payload(text))),
            None,
            bad,
            36.0,
        );
        form = form.push(space().height(4)).push(caption(m, t.rule_payload)).push(field);
        if bad {
            form = form.push(
                label(format!("{}. {}: {}", t.invalid_payload, t.expected_format, kind.example))
                    .size(11.0, 15.0)
                    .color(look.bad)
                    .wrapped(),
            );
        }
    }
    form = form.push(space().height(4)).push(caption(m, t.rule_proxy)).push(chooser(m, editor, Pick::Target));
    if kind.options {
        let option = |text: &'a str, on: bool, act: fn(bool) -> RuleChange| {
            row![
                switch(look, on, look.accent, false, Some(move |on| change(act(on))))
                    .on(Under::Solid(look.menu)),
                label(text).size(13.0, 18.0).color(look.fg)
            ]
            .spacing(10)
            .align_y(Alignment::Center)
        };
        form = form
            .push(space().height(4))
            .push(option(t.no_resolve, editor.no_resolve, RuleChange::NoResolve))
            .push(option(t.match_src, editor.src, RuleChange::Src));
    }
    let ready = crate::rule_list::compose(editor.kind, &editor.payload, &editor.target, false, false)
        .is_some()
        && !editor.target.trim().is_empty();
    let add = |text: &'a str, sign: Icon, first: bool| {
        let words = row![icon(sign, 16.0), label(text).medium().size(14.0, 20.0)]
            .spacing(8)
            .align_y(Alignment::Center);
        let mut press =
            press(look, container(words).center_x(Length::Fill)).width(Length::Fill).height(36).radius(18.0);
        press = if first {
            // Off, glass on the dialog's surface (`editor::save_button`).
            press.primary().on(Under::Solid(look.menu))
        } else {
            press.glass().on(Under::Solid(look.menu)).ink(look.fg, look.fg)
        };
        press.on_press_maybe(ready.then_some(change(RuleChange::Add(first))))
    };
    form = form.push(space().height(8)).push(
        row![add(t.add_rule_start, Icon::ToStart, true), add(t.add_rule_end, Icon::ToEnd, false)].spacing(10),
    );
    if let Some(why) = &editor.load_error {
        let words = column![
            label(t.rules_load_error).medium().size(13.0, 18.0).color(look.bad),
            label(why.as_str()).size(12.0, 16.0).color(look.fg2).wrapped(),
            label(t.rules_load_hint).size(12.0, 16.0).color(look.fg2).wrapped(),
        ]
        .spacing(4);
        form = form.push(space().height(8)).push(
            container(words).padding([8, 12]).width(Length::Fill).style(move |_| container::Style {
                background: Some(Color { a: 0.1, ..look.bad }.into()),
                border: iced::border::rounded(10).width(1).color(Color { a: 0.3, ..look.bad }),
                ..Default::default()
            }),
        );
    }
    let chevron =
        icon(if editor.instructions { Icon::ChevronUp } else { Icon::ChevronDown }, 16.0).color(look.fg2);
    let toggle = press(
        look,
        row![label(t.instructions).medium().size(14.0, 20.0), space().width(Length::Fill), chevron]
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(32)
    .tint(0.0)
    .ink(look.fg, look.fg)
    .on_press(change(RuleChange::Instructions));
    let mut help = column![toggle].spacing(4);
    if editor.instructions {
        for line in [t.instructions_1, t.instructions_2, t.instructions_3] {
            help = help.push(label(line).size(13.0, 18.0).color(look.fg2).wrapped());
        }
    }
    // The instructions scroll with the form, so opening them does not take room from an open list.
    let form = form.push(space().height(8)).push(help);
    crate::ui::pace::paced(
        scrollable(form)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(6).scroller_width(6).margin(1),
            ))
            .style(move |_, status| scroll_bar(look.fg, status))
            .height(Length::Fill),
    )
    .into()
}

fn badge<'a>(text: String, ink: Color, edge: Option<Color>) -> View<'a> {
    container(label(text).medium().size(12.0, 16.0).color(ink))
        .padding([2, 8])
        .style(move |_| container::Style {
            background: Some(Color { a: 0.12, ..ink }.into()),
            border: iced::border::rounded(10)
                .width(if edge.is_some() { 1 } else { 0 })
                .color(edge.unwrap_or(ink)),
            ..Default::default()
        })
        .into()
}

fn list<'a>(m: &'a Model, editor: &'a RuleEditor) -> View<'a> {
    let (look, t) = (m.look, m.t);
    let custom = editor.items.iter().filter(|item| item.custom() && !item.deleted).count();
    let mut head = row![
        label(t.current_rules).weight(Weight::Semibold).size(18.0, 24.0).color(look.fg),
        badge(editor.items.iter().filter(|item| !item.deleted).count().to_string(), look.fg, None),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if custom > 0 {
        head = head.push(badge(format!("+{custom}"), GREEN, Some(Color { a: 0.5, ..GREEN })));
    }
    head = head.push(search_field(m, &editor.search, Length::Fill, |text| change(RuleChange::Search(text))));
    let shown = shown(editor);
    let rows: View = if shown.is_empty() {
        let note = if editor.search.is_empty() { t.no_rules } else { t.no_matching_rules };
        container(label(note).size(14.0, 20.0).color(look.fg3))
            .center(Length::Fill)
            .padding(iced::Padding::ZERO.top(super::LIST_ROOM))
            .into()
    } else {
        let count = shown.len();
        // The list starts under the dialog's title and the list's head.
        let above = (m.size.height - (m.size.height - 111.0 - 48.0).max(360.0)) / 2.0 + 24.0 + 40.0 + 48.0;
        windowed(m, LIST, editor.scrolled, above, 0.0, 0.0, scrolled, count, move |i| {
            rule_row(m, &editor.items[shown[i]], shown[i])
        })
    };
    column![head, rows].spacing(12.0 - super::LIST_ROOM).into()
}

fn kind_is_match(rule: &str) -> bool {
    rule.split(',').next().is_some_and(|kind| kind.trim() == "MATCH")
}

fn rule_row<'a>(m: &'a Model, item: &'a Item, at: usize) -> View<'a> {
    let look = m.look;
    let (kind, payload, target) = parts(&item.rule);
    let faded = |color: Color| if item.deleted { Color { a: color.a * 0.6, ..color } } else { color };
    let pill = container(label(kind).medium().size(12.0, 16.0).color(faded(look.fg))).padding([2, 8]).style(
        move |_| container::Style {
            background: Some(Color { a: 0.08, ..look.fg }.into()),
            border: iced::border::rounded(8),
            ..Default::default()
        },
    );
    let shown = if payload.is_empty() { target.clone() } else { payload };
    let words = column![label(shown).medium().size(14.0, 19.0).color(faded(look.fg))]
        .push((!kind_is_match(&item.rule)).then(|| label(target).size(12.0, 16.0).color(faded(look.fg2))));
    let (sign, tip_ink) = if item.deleted { (Icon::Restore, GREEN) } else { (Icon::Trash, look.bad) };
    let toggle = press(look, icon(sign, 15.0))
        .width(28)
        .height(28)
        .radius(6.0)
        .ink(Color { a: 0.7, ..tip_ink }, tip_ink)
        .on_press(change(RuleChange::Toggle(at)));
    let says = if item.deleted { m.t.restore_rule } else { m.t.delete_rule };
    let toggle =
        iced::widget::tooltip(toggle, super::tip(m, says), iced::widget::tooltip::Position::Left).gap(4);
    let content =
        row![pill, words, space().width(Length::Fill), toggle].spacing(10).align_y(Alignment::Center);
    let (fill, edge) = if item.deleted {
        (Color { a: 0.10, ..look.bad }, Color { a: 0.2, ..look.bad })
    } else if item.custom() {
        (Color { a: 0.08, ..GREEN }, Color { a: 0.2, ..GREEN })
    } else {
        (Color { a: 0.04, ..look.fg }, Color::TRANSPARENT)
    };
    container(content)
        .padding([0, 10])
        .height(Length::Fill)
        .width(Length::Fill)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: iced::border::rounded(12).width(1).color(edge),
            ..Default::default()
        })
        .into()
}
