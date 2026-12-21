//! Things to click: an area with a surface that answers to the pointer, around any content.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse};
use iced::{Color, Event, Length, Padding, Point, Rectangle, Size, Theme, border, window};

use super::Element;
use super::glass::{Lens, Under, draw_lens, draw_pill, draw_primary, pressed as pressed_glass};
use super::look::{Look, Pill};
use super::motion::{self, Spring, lerp};

/// How much of the primary button's tint gives way to what is behind where its rim bends it.
const PRIMARY_EDGE_CLEAR: f32 = 0.2;

type Renderer = iced::Renderer;

#[derive(Debug, Clone, Copy)]
enum Surface {
    /// Nothing at rest, a faint tint under the pointer.
    Quiet(f32),
    /// Nothing at rest, this colour under the pointer: Windows's close button.
    Fill(Color),
    Glass(Pill),
    /// Glass that rests in place, a chosen tile among others.
    Still(Pill),
    /// The one primary button.
    Primary,
}

pub struct Press<'a, Message> {
    content: Element<'a, Message>,
    look: &'static Look,
    surface: Surface,
    radius: f32,
    /// What a glass button lies on, which its glass shows bent.
    under: Under,
    /// A glass button that takes 1.5.5's resting glass (the plain ones; not Delete's red).
    liquid: bool,
    padding: Padding,
    size: Size<Length>,
    /// The text's colour at rest and under the pointer.
    ink: Option<(Color, Color)>,
    on_press: Option<Box<dyn Fn(Point) -> Message + 'a>>,
}

/// An area without a surface of its own, tinted at 8% under the pointer.
pub fn press<'a, Message>(
    look: &'static Look,
    content: impl Into<Element<'a, Message>>,
) -> Press<'a, Message> {
    Press {
        content: content.into(),
        look,
        surface: Surface::Quiet(0.08),
        radius: 6.0,
        under: Under::Pane(look.card),
        liquid: false,
        padding: Padding::ZERO,
        size: Size::new(Length::Shrink, Length::Shrink),
        ink: None,
        on_press: None,
    }
}

impl<'a, Message> Press<'a, Message> {
    /// Without `message` it cannot be clicked, and shows that.
    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self
    where
        Message: Clone + 'a,
    {
        self.on_press = message.map(|message| Box::new(move |_| message.clone()) as _);
        self
    }

    pub fn on_press(self, message: Message) -> Self
    where
        Message: Clone + 'a,
    {
        self.on_press_maybe(Some(message))
    }

    /// The message gets the pointer's place in the window.
    pub fn on_press_at(mut self, message: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_press = Some(Box::new(message));
        self
    }

    pub fn glass(mut self) -> Self {
        self.surface = Surface::Glass(self.look.button);
        self.radius = f32::INFINITY;
        self.liquid = true;
        self
    }

    pub fn primary(mut self) -> Self {
        self.surface = Surface::Primary;
        self.radius = f32::INFINITY;
        self.ink = Some((self.look.primary_label, self.look.primary_label));
        self
    }

    /// Glass in red with white text, for an action that ends something.
    pub fn danger(mut self) -> Self {
        self.surface = Surface::Glass(self.look.danger);
        self.radius = f32::INFINITY;
        self.ink = Some((Color::WHITE, Color::WHITE));
        self
    }

    pub fn fill(mut self, color: Color) -> Self {
        self.surface = Surface::Fill(color);
        self
    }

    /// Glass that does not swell or rise, so that it stays clear of the tiles beside it: the lens at
    /// rest, or the plain pill without the lens.
    pub fn still(mut self, pill: Pill) -> Self {
        self.surface = Surface::Still(pill);
        self
    }

    pub fn tint(mut self, amount: f32) -> Self {
        self.surface = Surface::Quiet(amount);
        self
    }

    /// Whether the button swells on springs as 1.5.5's glass does: a plain glass button, or the primary
    /// one, which in light 1.5.5 draws as tinted glass in the accent; with Liquid Glass on.
    fn swells(&self) -> bool {
        motion::liquid()
            && match self.surface {
                Surface::Glass(_) => self.liquid,
                Surface::Primary => true,
                _ => false,
            }
    }

    /// What the button lies on: a card's glass unless told otherwise.
    pub fn on(mut self, under: Under) -> Self {
        self.under = under;
        self
    }

    pub fn ink(mut self, rest: Color, under_pointer: Color) -> Self {
        self.ink = Some((rest, under_pointer));
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.size.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.size.height = height.into();
        self
    }
}

struct State {
    pressed: bool,
    over: bool,
    /// 1.5.5's glass button: how far into a press it is, how far its glass has swollen sideways and
    /// up and down under the pointer (two springs that wobble out of step, as a drop does), and the scale
    /// its label takes.
    press: Spring,
    grow_x: Spring,
    grow_y: Spring,
    scale: Spring,
    /// The primary button's rise under the pointer, in points (1.5.5's skin: 1 px, eased over 180 ms).
    lift: Spring,
    /// 1.5.5's light under the pointer (LIGHT): how strong it is, and where, which stays put as it fades.
    light: Spring,
    light_at: Option<Point>,
    /// The skin's brightening under the pointer (`--ec-hover-bright`), eased over 180 ms.
    bright: Spring,
    last: Option<std::time::Instant>,
}

impl Default for State {
    fn default() -> Self {
        State {
            pressed: false,
            over: false,
            press: Spring::at(0.0),
            grow_x: Spring::at(0.0),
            grow_y: Spring::at(0.0),
            scale: Spring::at(1.0),
            lift: Spring::at(0.0),
            light: Spring::at(0.0),
            light_at: None,
            bright: Spring::at(0.0),
            last: None,
        }
    }
}

/// 1.5.5's glass button (liquid-glass/glass-layer.tsx), at its full strength: the label grows 4 % under
/// the pointer and 8 % in a press, at most 6 px a side; the glass also swells by 8 % of its height.
const HOVER_SCALE: f32 = 0.04;
const PRESS_SCALE: f32 = 0.08;
const HOVER_GROW: f32 = 0.08;
const MAX_GROW: f32 = 6.0;

/// How strongly a button of this height swells, 0.25 to 1: in full from 40 points (Home's Connect), half
/// at 28 (Settings' buttons), a third at 24. The same swell is much more to the eye on a small button.
fn strength(height: f32) -> f32 {
    ((height - 16.0) / 24.0).clamp(0.25, 1.0)
}

/// The swollen button's scale in a press and under the pointer, at most `MAX_GROW` a side.
fn scales(bounds: Rectangle) -> (f32, f32) {
    let s = strength(bounds.height);
    let most = 1.0 + 2.0 * MAX_GROW / bounds.width.max(1.0);
    ((1.0 + PRESS_SCALE * s).min(most), (1.0 + HOVER_SCALE * s).min(most))
}

/// The glass swollen as its springs say: wider and taller by `HOVER_GROW` of the height under the pointer,
/// scaled in a press.
fn swollen(bounds: Rectangle, state: &State) -> Rectangle {
    let (press, _) = scales(bounds);
    let swell = lerp(1.0, press, state.press.x.clamp(-0.12, 1.15));
    let grow = bounds.height * HOVER_GROW * strength(bounds.height);
    let half_w = bounds.width / 2.0 * swell + grow * state.grow_x.x;
    let half_h = bounds.height / 2.0 * swell + grow * state.grow_y.x;
    let centre = bounds.center();
    Rectangle { x: centre.x - half_w, y: centre.y - half_h, width: 2.0 * half_w, height: 2.0 * half_h }
}

impl<Message> Widget<Message, Theme, Renderer> for Press<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.size
    }

    /// The content is centred in a fixed size.
    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let content = &mut self.content;
        let tree = &mut tree.children[0];
        layout::positioned(
            limits,
            self.size.width,
            self.size.height,
            self.padding,
            |limits| content.as_widget_mut().layout(tree, renderer, &limits.loose()),
            |node, size| {
                let free = size.height - node.size().height;
                let x = if self.size.width == Length::Shrink { 0.0 } else { size.width - node.size().width };
                node.translate(iced::Vector::new((x / 2.0).max(0.0), (free / 2.0).max(0.0)))
            },
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(inner) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], inner, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Some(inner) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                inner,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
        let state = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(layout.bounds());
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.over = over;
                let dt = motion::since(&mut state.last, *now);
                let hovered = over && self.on_press.is_some();
                if matches!(self.surface, Surface::Primary) && !self.swells() {
                    // 1.5.5's primary button rises a point under the pointer, eased, and stays up while
                    // pressed; with reduced motion it is there at once.
                    let target = if hovered { -1.0 } else { 0.0 };
                    if motion::still() {
                        state.lift = Spring::at(target);
                    } else if state.lift.step(target, 30.0, 1.0, dt) {
                        shell.request_redraw();
                    }
                }
                if !self.swells() {
                    *state = State {
                        pressed: state.pressed,
                        over,
                        last: state.last,
                        lift: state.lift,
                        ..State::default()
                    };
                } else {
                    let down = state.pressed && over;
                    let (press, hover) = scales(layout.bounds());
                    let target = if down {
                        press
                    } else if hovered {
                        hover
                    } else {
                        1.0
                    };
                    // 1.5.5's wobble (damping 0.42 and 0.34) on a full-strength button, calmer on a
                    // smaller one, towards 0.7, where it hardly passes its place.
                    let calm = 1.0 - strength(layout.bounds().height);
                    let a = state.press.step(if down { 1.0 } else { 0.0 }, 16.0, 0.6, dt);
                    let b =
                        state.grow_x.step(if hovered { 1.0 } else { 0.0 }, 17.0, lerp(0.42, 0.7, calm), dt);
                    let c =
                        state.grow_y.step(if hovered { 1.0 } else { 0.0 }, 12.0, lerp(0.34, 0.7, calm), dt);
                    let d = state.scale.step(target, 16.0, 0.6, dt);
                    // 1.5.5's light of a press comes up in 0.24 s, 20 % past full, and goes out in 0.42 s.
                    if down {
                        state.light_at = cursor.position();
                    }
                    let tau = std::f32::consts::TAU;
                    let e = if down {
                        state.light.step(1.0, tau / 0.24, 0.8, dt)
                    } else {
                        state.light.step(0.0, tau / 0.42, 1.0, dt)
                    };
                    let f = state.bright.step(if hovered { 1.0 } else { 0.0 }, 30.0, 1.0, dt);
                    if a || b || c || d || e || f {
                        shell.request_redraw();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if over && self.on_press.is_some() && !shell.is_event_captured() =>
            {
                state.pressed = true;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if std::mem::take(&mut state.pressed) =>
            {
                shell.request_redraw();
                if let (true, Some(on_press), Some(at)) = (over, &self.on_press, cursor.position()) {
                    shell.publish(on_press(at));
                    shell.capture_event();
                }
            }
            _ => {}
        }
        if state.over != over {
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
        if self.on_press.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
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
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        let active = self.on_press.is_some();
        // Off: the primary button turns plain glass, and every label and sign is faded below.
        let surface = match self.surface {
            Surface::Primary if !active => Surface::Glass(self.look.button),
            surface => surface,
        };
        let over = active && cursor.is_over(bounds);
        let state = tree.state.downcast_ref::<State>();
        let pressed = over && state.pressed;
        let swells = self.swells();
        // A press lowers a button by a pixel, the pointer raises it by one.
        let mut raised = bounds;
        match surface {
            Surface::Quiet(tint) if over => {
                let quad = Quad {
                    bounds,
                    border: border::rounded(self.radius.min(bounds.height / 2.0)),
                    ..Quad::default()
                };
                renderer.fill_quad(quad, self.look.wash(tint));
            }
            Surface::Fill(color) if over => {
                let quad = Quad {
                    bounds,
                    border: border::rounded(self.radius.min(bounds.height / 2.0)),
                    ..Quad::default()
                };
                renderer.fill_quad(quad, if pressed { Color { a: color.a * 0.9, ..color } } else { color });
            }
            Surface::Quiet(_) | Surface::Fill(_) | Surface::Still(_) => {}
            Surface::Glass(_) | Surface::Primary if swells => {}
            Surface::Primary => raised.y += state.lift.x,
            Surface::Glass(_) => {
                raised.y += if pressed {
                    1.0
                } else if over {
                    -1.0
                } else {
                    0.0
                };
            }
        }
        let radius = self.radius.min(bounds.height / 2.0);
        match surface {
            Surface::Quiet(_) | Surface::Fill(_) => {}
            Surface::Still(pill) => {
                let glow = if over { 1.0 } else { 0.0 };
                if motion::liquid() {
                    let lens = super::glass::resting(self.look, pill.tint, bounds, radius, self.under);
                    draw_lens(renderer, self.look, Lens { hover: glow, ..lens }, cursor.position());
                } else {
                    draw_pill(renderer, self.look, pill, bounds, radius, cursor.position(), glow);
                }
            }
            Surface::Glass(mut pill) => {
                if over && !pressed && !swells {
                    pill.tint.a += (1.0 - pill.tint.a) * if self.look.dark { 0.12 } else { 0.5 };
                }
                if swells {
                    self.draw_swelling(renderer, state, bounds, radius, pill.tint, 0.0, cursor);
                } else {
                    let glow = if over { 1.0 } else { 0.0 };
                    draw_pill(renderer, self.look, pill, raised, radius, cursor.position(), glow);
                }
            }
            // 1.5.5's primary button is glass tinted in a colour of its own, thinning towards its rim.
            Surface::Primary if swells => {
                let tint = Color { a: 1.0, ..self.look.primary_glass };
                self.draw_swelling(renderer, state, bounds, radius, tint, PRIMARY_EDGE_CLEAR, cursor);
            }
            // Without the swell, Eclipse light draws 1.5.5's shaded pill, which rises a point under the
            // pointer and is as bright as it is risen: 5 % more at a point up.
            Surface::Primary if self.look.primary.is_some() => {
                draw_primary(renderer, self.look, raised, -state.lift.x.clamp(-1.0, 0.0));
            }
            // The other looks draw their glass as every button is drawn without the lens, in the same
            // colour, lit as it rises.
            Surface::Primary => {
                let up = -state.lift.x.clamp(-1.0, 0.0);
                let pill = Pill { tint: self.look.primary_glass, ..self.look.button };
                draw_pill(renderer, self.look, pill, raised, radius, cursor.position(), up);
            }
        }
        let ink = match self.ink {
            _ if !active && matches!(self.surface, Surface::Primary) => self.look.fg,
            Some((rest, hot)) => {
                if over {
                    hot
                } else {
                    rest
                }
            }
            None => style.text_color,
        };
        let ink = if active { ink } else { Color { a: ink.a * 0.4, ..ink } };
        let style = renderer::Style { text_color: ink };
        let Some(inner) = layout.children().next() else { return };
        if swells && (state.scale.x - 1.0).abs() > 1e-3 {
            // The label grows with the glass, about its middle.
            let c = bounds.center();
            let grow = iced::Transformation::translate(c.x, c.y)
                * iced::Transformation::scale(state.scale.x)
                * iced::Transformation::translate(-c.x, -c.y);
            renderer.with_transformation(grow, |renderer| {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    &style,
                    inner,
                    cursor,
                    viewport,
                );
            });
            return;
        }
        renderer.with_translation(iced::Vector::new(0.0, raised.y - bounds.y), |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                &style,
                inner,
                cursor,
                viewport,
            );
        });
    }
}

impl<Message> Press<'_, Message> {
    /// The button's glass swollen as its springs say, in `tint`.
    #[allow(clippy::too_many_arguments)]
    fn draw_swelling(
        &self,
        renderer: &mut Renderer,
        state: &State,
        bounds: Rectangle,
        radius: f32,
        tint: Color,
        edge_clear: f32,
        cursor: mouse::Cursor,
    ) {
        let body = swollen(bounds, state);
        let radius =
            if radius >= bounds.height / 2.0 { f32::INFINITY } else { radius * body.height / bounds.height };
        let lens = pressed_glass(self.look, tint, body, radius, self.under, state.press.x, bounds.height);
        // 1.5.5's light under the pointer: white, as far as 0.9 of the button's longer side (36 to 180 px),
        // stronger on a light page.
        let reach = (0.9 * bounds.width.max(bounds.height)).clamp(36.0, 180.0);
        let white = if self.look.dark { 0.16 } else { 0.3 };
        let press_light = state
            .light_at
            .filter(|_| state.light.x > 0.005)
            .map(|at| (at, white * state.light.x.max(0.0), reach));
        let brightness = 1.0 + if self.look.dark { 0.09 } else { 0.02 } * state.bright.x.max(0.0);
        let hover = if cursor.position().is_some() { 1.0 } else { 0.0 };
        draw_lens(
            renderer,
            self.look,
            Lens { hover, press_light, edge_clear, brightness, ..lens },
            cursor.position(),
        );
    }
}

impl<'a, Message: 'a> From<Press<'a, Message>> for Element<'a, Message> {
    fn from(press: Press<'a, Message>) -> Self {
        Element::new(press)
    }
}
