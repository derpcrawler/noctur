//! One choice out of a few: a segmented control, or the sidebar's menu. A pill of glass marks the chosen
//! option and slides to a new one. With Liquid Glass on, the pill moves on 1.5.5's springs and swells into
//! a clear lens while it travels (1.5.5's liquid-glass/glass-lens.tsx); a label under the lens reads in the
//! chosen colour.

use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse};
use iced::{Color, Event, Length, Point, Rectangle, Size, Theme, border, window};

use super::Element;
use super::glass::{Lens, Under, draw_groove, draw_lens, draw_pill, resting};
use super::look::{Look, Pill};
use super::motion::{self, Spring, lerp};

type Renderer = iced::Renderer;

pub struct Choice<'a, Message> {
    options: Vec<Element<'a, Message>>,
    /// Whether each option can be chosen now.
    enabled: Vec<bool>,
    chosen: Option<usize>,
    look: &'static Look,
    pill: Pill,
    groove: Option<(Color, f32)>,
    vertical: bool,
    padding: f32,
    gap: f32,
    /// The size of one option across the direction they are laid out in.
    thickness: f32,
    radius: f32,
    /// What the control lies on, which the lens shows bent: a card unless told otherwise.
    lens: Under,
    on_choose: Box<dyn Fn(usize) -> Message + 'a>,
}

/// Options side by side in a groove.
pub fn segments<'a, Message>(
    look: &'static Look,
    thickness: f32,
    chosen: Option<usize>,
    on_choose: impl Fn(usize) -> Message + 'a,
) -> Choice<'a, Message> {
    Choice {
        options: Vec::new(),
        enabled: Vec::new(),
        chosen,
        look,
        pill: look.segment,
        groove: Some((look.groove, 11.0)),
        vertical: false,
        padding: 4.0,
        gap: 0.0,
        thickness,
        radius: 8.0,
        lens: Under::Pane(look.card),
        on_choose: Box::new(on_choose),
    }
}

/// Rows under each other, as in the sidebar.
pub fn rows<'a, Message>(
    look: &'static Look,
    thickness: f32,
    chosen: Option<usize>,
    on_choose: impl Fn(usize) -> Message + 'a,
) -> Choice<'a, Message> {
    Choice {
        pill: look.row,
        groove: None,
        vertical: true,
        padding: 0.0,
        gap: 2.0,
        radius: 10.0,
        lens: Under::Pane(look.sidebar),
        ..segments(look, thickness, chosen, on_choose)
    }
}

impl<'a, Message> Choice<'a, Message> {
    pub fn on(mut self, under: Under) -> Self {
        self.lens = under;
        self
    }

    /// A pill in a round groove, 2 px in: 1.5.5's tabs, as in Settings (the sidebar's two keep their
    /// corners).
    pub fn pill(mut self) -> Self {
        self.padding = 2.0;
        self.radius = self.thickness / 2.0;
        self.groove = self.groove.map(|(color, _)| (color, self.thickness / 2.0 + self.padding));
        self
    }

    /// The corners of the chosen option's pill.
    pub fn corner(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn push(mut self, option: impl Into<Element<'a, Message>>, enabled: bool) -> Self {
        self.options.push(option.into());
        self.enabled.push(enabled);
        self
    }
}

const SLIDE: Duration = Duration::from_millis(260);

struct State {
    chosen: Option<usize>,
    /// Where the pill started its way, in options, and when.
    from: f32,
    since: Option<Instant>,
    now: Instant,
    pressed: Option<usize>,
    hovered: Option<usize>,
    /// The lens: where it is in options, how far it has swollen, and where it was pressed.
    place: Spring,
    swell: Spring,
    last: Option<Instant>,
    press_at: Option<Point>,
}

impl State {
    /// Where the pill is, in options: 0.5 is halfway from the first to the second.
    fn place(&self) -> Option<f32> {
        let to = self.chosen? as f32;
        let Some(since) = self.since else { return Some(to) };
        let t = self.now.saturating_duration_since(since).as_secs_f32() / SLIDE.as_secs_f32();
        let eased = 1.0 - (1.0 - t.min(1.0)).powi(3);
        Some(self.from + (to - self.from) * eased)
    }
}

impl<Message> Choice<'_, Message> {
    fn option_at(&self, layout: Layout<'_>, cursor: mouse::Cursor) -> Option<usize> {
        let at = layout.children().position(|option| cursor.is_over(option.bounds()))?;
        self.enabled[at].then_some(at)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Choice<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            chosen: self.chosen,
            from: 0.0,
            since: None,
            now: Instant::now(),
            pressed: None,
            hovered: None,
            place: Spring::at(
                motion::picture()
                    .and_then(|(place, _)| Some(self.chosen? as f32 - place))
                    .or(self.chosen.map(|at| at as f32))
                    .unwrap_or(0.0),
            ),
            swell: Spring::at(motion::picture().map_or(0.0, |(_, swell)| swell)),
            last: None,
            press_at: None,
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.options.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.options);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        for ((option, tree), slot) in self.options.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            if let Some(content) = slot.children().next() {
                option.as_widget_mut().operate(tree, content, renderer, operation);
            }
        }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let count = self.options.len() as f32;
        let width = limits.max().width;
        let inner = width - 2.0 * self.padding;
        let gaps = self.gap * (count - 1.0).max(0.0);
        let size = if self.vertical {
            Size::new(inner, self.thickness)
        } else {
            Size::new((inner - gaps) / count.max(1.0), self.thickness)
        };
        let mut nodes = Vec::with_capacity(self.options.len());
        for (i, (option, tree)) in self.options.iter_mut().zip(&mut tree.children).enumerate() {
            let content =
                option.as_widget_mut().layout(tree, renderer, &layout::Limits::new(Size::ZERO, size));
            let free = size.height - content.size().height;
            let across = if self.vertical { 0.0 } else { size.width - content.size().width };
            let content = content.move_to(Point::new(across / 2.0, free / 2.0));
            let step = i as f32 * (self.gap + if self.vertical { size.height } else { size.width });
            let (x, y) = if self.vertical { (0.0, step) } else { (step, 0.0) };
            nodes.push(
                layout::Node::with_children(size, vec![content])
                    .move_to(Point::new(self.padding + x, self.padding + y)),
            );
        }
        let height =
            if self.vertical { size.height * count + gaps } else { size.height } + 2.0 * self.padding;
        layout::Node::with_children(Size::new(width, height), nodes)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let over = self.option_at(layout, cursor);
        let springs = motion::liquid();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) if springs => {
                let dt = motion::since(&mut state.last, *now);
                state.now = *now;
                state.hovered = over;
                state.chosen = self.chosen;
                state.since = None;
                let Some(target) = self.chosen.map(|at| at as f32) else { return };
                // 1.5.5's slide; in the sidebar without an overshoot, and stiffer for it. The lens stays
                // clear until it is within 6 % of an option from where it goes.
                let (omega, zeta) = if self.vertical { (19.0, 1.0) } else { (14.0, 0.75) };
                let a = state.place.step(target, omega, zeta, dt);
                let travelling = (state.place.x - target).abs() > 0.06;
                let pressed_here = state.pressed.is_some() && state.pressed == self.chosen;
                let b = state.swell.step(if travelling || pressed_here { 1.0 } else { 0.0 }, 16.0, 0.6, dt);
                if a || b {
                    shell.request_redraw();
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.last = Some(*now);
                if let Some(chosen) = self.chosen {
                    state.place = Spring::at(chosen as f32);
                    state.swell = Spring::at(0.0);
                }
                if state.chosen != self.chosen {
                    // Away from where the pill is now, also in the middle of a slide.
                    state.since = state.place().map(|place| {
                        state.from = place;
                        *now
                    });
                    state.chosen = self.chosen;
                }
                state.now = *now;
                state.hovered = over;
                if state.since.is_some_and(|since| now.saturating_duration_since(since) < SLIDE) {
                    shell.request_redraw();
                } else {
                    state.since = None;
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if over.is_some() && !shell.is_event_captured() =>
            {
                state.pressed = over;
                state.press_at = cursor.position();
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.pressed.is_some() {
                    shell.request_redraw();
                }
                state.press_at = None;
                if let Some(pressed) = state.pressed.take().filter(|pressed| over == Some(*pressed)) {
                    if self.chosen != Some(pressed) {
                        shell.publish((self.on_choose)(pressed));
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
        if state.hovered != over {
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        match self.option_at(layout, cursor) {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::None,
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some((color, radius)) = self.groove {
            draw_groove(renderer, self.look, color, layout.bounds(), radius);
        }
        let over = self.option_at(layout, cursor);
        let options: Vec<Rectangle> = layout.children().map(|option| option.bounds()).collect();
        if let (Some(at), true) = (over.filter(|at| self.chosen != Some(*at)), self.groove.is_none()) {
            let quad = Quad { bounds: options[at], border: border::rounded(self.radius), ..Quad::default() };
            renderer.fill_quad(quad, self.look.wash(0.06));
        }
        let state = tree.state.downcast_ref::<State>();
        // A chosen option that cannot be changed now fades with the labels: its pill is fainter, its rim
        // dimmer, and the pointer does not light it.
        let active = self.chosen.is_some_and(|i| self.enabled.get(i).copied().unwrap_or(false));
        let (fade, rim_fade) = if active { (1.0, 1.0) } else { (0.45, 0.4) };
        let tint = Color { a: self.pill.tint.a * fade, ..self.pill.tint };
        let lit = |on: bool| if on && active { 1.0 } else { 0.0 };
        let springs = motion::liquid();
        let place = if springs { self.chosen.map(|_| state.place.x) } else { state.place() };
        let mut lens_body = None;
        if let (Some(place), Some(first), Some(last)) = (place, options.first(), options.last()) {
            let part = place / (options.len() - 1).max(1) as f32;
            let pill = Rectangle {
                x: first.x + (last.x - first.x) * part,
                y: first.y + (last.y - first.y) * part,
                ..*first
            };
            match self.lens {
                under if springs && state.swell.x > 0.01 => {
                    let press = state.press_at.filter(|_| state.pressed.is_some());
                    let groove = self.groove.map(|(color, radius)| (layout.bounds(), color, radius));
                    let lens = self.lens(under, pill, state.swell.x, press, groove);
                    lens_body = Some(lens.body);
                    let hover = lit(cursor.position().is_some());
                    draw_lens(
                        renderer,
                        self.look,
                        Lens { hover, rim: lens.rim * rim_fade, ..lens },
                        cursor.position(),
                    );
                }
                under if springs => {
                    let lens = resting(self.look, tint, pill, self.radius, under);
                    let hover = lit(cursor.position().is_some());
                    draw_lens(
                        renderer,
                        self.look,
                        Lens { hover, rim: lens.rim * rim_fade, ..lens },
                        cursor.position(),
                    );
                }
                _ => {
                    let glow = lit(cursor.is_over(pill));
                    let faded = Pill { tint, rim: self.pill.rim * rim_fade, ..self.pill };
                    draw_pill(renderer, self.look, faded, pill, self.radius, cursor.position(), glow);
                }
            }
        }
        // In a layer of their own: iced draws plain rectangles before the glass shapes of the same layer,
        // so a count's badge on the chosen option would lie under the pill.
        renderer.with_layer(layout.bounds(), |renderer| {
            for (i, ((option, tree), layout)) in
                self.options.iter().zip(&tree.children).zip(layout.children()).enumerate()
            {
                let Some(content) = layout.children().next() else { continue };
                let lit = self.chosen == Some(i) || over == Some(i);
                let ink = if lit { self.look.fg } else { style.text_color };
                // An option that cannot be chosen now is clearly faded, also the chosen one.
                let ink = if self.enabled[i] { ink } else { Color { a: ink.a * 0.4, ..ink } };
                option.as_widget().draw(
                    tree,
                    renderer,
                    theme,
                    &renderer::Style { text_color: ink },
                    content,
                    cursor,
                    viewport,
                );
            }
        });
        // Under the lens every label reads in the chosen colour, cut to the lens.
        if let Some(body) = lens_body {
            renderer.with_layer(body, |renderer| {
                for ((option, tree), layout) in self.options.iter().zip(&tree.children).zip(layout.children())
                {
                    let Some(content) = layout.children().next() else { continue };
                    if layout.bounds().intersects(&body) {
                        let style = renderer::Style { text_color: self.look.fg };
                        // Text is cut to the viewport a widget is given, not to the layer.
                        let inside = body.intersection(viewport).unwrap_or(body);
                        option.as_widget().draw(tree, renderer, theme, &style, content, cursor, &inside);
                    }
                }
            });
        }
    }
}

impl<Message> Choice<'_, Message> {
    /// The chosen option's pill as 1.5.5's lens, `swell` of the way to clear glass, over the groove a
    /// segmented control lies in. 1.5.5 designs an option 80 units tall; in the sidebar the lens swells by
    /// 30 % of its usual and bends by half.
    fn lens(
        &self,
        under: Under,
        pill: Rectangle,
        swell: f32,
        press: Option<Point>,
        groove: Option<(Rectangle, Color, f32)>,
    ) -> Lens {
        const UNITS: f32 = 80.0;
        let optics = UNITS * 1.35 / 120.0;
        let (swell_by, bend_by) = if self.vertical { (0.3, 0.5) } else { (1.0, 1.0) };
        // A list's selection casts a smaller shadow, close under it: the segments' shadow is too large under
        // a row of the sidebar.
        let (soft_by, down_by) = if self.vertical { (0.55, 0.4) } else { (1.0, 1.0) };
        let unit = pill.height / UNITS;
        let grow = swell.clamp(-0.12, 1.15);
        let clear = swell.clamp(0.0, 1.0);
        let tall = 1.0 + 0.35 * swell_by * grow;
        let width = pill.width * (1.0 + 0.12 * swell_by * grow);
        let height = pill.height * tall;
        let centre = pill.center();
        let body = Rectangle { x: centre.x - width / 2.0, y: centre.y - height / 2.0, width, height };
        let radius = (self.radius * tall).min(width / 2.0).min(height / 2.0);
        let bevel = lerp(UNITS * 0.42, 62.0 * optics, clear).min(radius / unit * 1.2);
        Lens {
            body,
            radius,
            under,
            track: groove,
            bevel: bevel * unit,
            refraction: lerp(0.0, 37.0, clear) * optics * lerp(0.06, 1.0, clear) * 0.6 * bend_by * unit,
            dispersion: 0.0,
            frost: 1.0 - clear,
            // As the resting glass it settles into, lit at full strength.
            rim: 0.55,
            top: 0.3,
            caustic: 0.08,
            inner: if self.look.dark { 0.1 } else { 0.04 },
            shadow: Color { a: 0.12 * clear * clear, ..self.pill.shadow },
            shadow_softness: 34.0 * optics * unit * lerp(0.6, 1.0, clear) * soft_by,
            shadow_offset: 22.0 * optics * unit * lerp(0.5, 1.0, clear) * down_by,
            magnification: 0.12 * swell_by * clear,
            blur: lerp(1.0, 3.0, 1.0 - clear),
            rest: self.pill.tint,
            rest_edge: 0.0,
            press_light: press.map(|at| (at, 0.2 * clear, height)),
            hover: 0.0,
            unit,
            cover: 0.0,
            edge_clear: 0.0,
            brightness: 1.0,
        }
    }
}

impl<'a, Message: 'a> From<Choice<'a, Message>> for Element<'a, Message> {
    fn from(choice: Choice<'a, Message>) -> Self {
        Element::new(choice)
    }
}
