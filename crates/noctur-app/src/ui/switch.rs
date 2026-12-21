//! The switch: a track with a white knob, moved by 1.5.5's springs. With Liquid Glass on, the knob swells
//! into a clear lens while it is pressed or crosses the track (1.5.5's liquid-glass/controls/Switch.tsx),
//! and settles back into the white knob. The knob can be dragged, and a flick sends it the way it went.

use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse};
use iced::{Color, Event, Length, Point, Rectangle, Size, Theme, border, window};

use super::Element;
use super::glass::{Lens, Under, draw_lens};
use super::look::{Look, alpha};
use super::motion::{self, Spring, lerp};

type Renderer = iced::Renderer;

const SIZE: Size = Size::new(50.0, 22.0);
const KNOB: Size = Size::new(25.0, 18.5);
/// How far the knob's left edge travels.
const WAY: f32 = SIZE.width - KNOB.width - 2.0;
/// The lens is this much larger than the knob.
const LENS_SCALE: f32 = 1.55;
/// Let go while the knob still moves this fast (points per millisecond, over the last 80 ms), and it
/// goes the way it was flicked, wherever it is.
const FLICK: f32 = 0.11;
const FLICK_WINDOW: f32 = 0.08;
/// A press that moves less than this is a click.
const SLOP: f32 = 3.0;

pub struct Switch<'a, Message> {
    on: bool,
    color: Color,
    look: &'static Look,
    busy: bool,
    under: Under,
    on_toggle: Option<Box<dyn Fn(bool) -> Message + 'a>>,
}

/// `color` is the track's colour while on. Without `on_toggle` the switch cannot be used.
pub fn switch<'a, Message>(
    look: &'static Look,
    on: bool,
    color: Color,
    busy: bool,
    on_toggle: Option<impl Fn(bool) -> Message + 'a>,
) -> Switch<'a, Message> {
    // 1.5.5's switches are a deeper blue than its accent.
    let color = if color == look.accent { look.switch_on } else { color };
    Switch {
        on,
        color,
        look,
        busy,
        under: Under::Pane(look.card),
        on_toggle: on_toggle.map(|f| Box::new(f) as _),
    }
}

impl<Message> Switch<'_, Message> {
    /// What the switch lies on, which its lens shows bent: a card's glass unless told otherwise.
    pub fn on(mut self, under: Under) -> Self {
        self.under = under;
        self
    }
}

struct Drag {
    from_x: f32,
    from: f32,
    moved: bool,
    /// Where the pointer was lately, and when.
    trail: Vec<(f32, Instant)>,
}

struct State {
    /// Where the knob is: 0 off, 1 on.
    place: Spring,
    /// How far it has swollen into the lens.
    swell: Spring,
    last: Option<Instant>,
    pressed: bool,
    drag: Option<Drag>,
    /// Where a drag holds the knob.
    held: Option<f32>,
}

impl State {
    fn target(&self, on: bool) -> f32 {
        self.held.unwrap_or(if on { 1.0 } else { 0.0 })
    }
}

/// Where the switch goes when a drag is let go: the way of a flick, else the side the knob is on.
pub(crate) fn let_go(place: f32, trail: &[(f32, Instant)]) -> bool {
    if let (Some(first), Some(last)) = (trail.first(), trail.last()) {
        let ms = last.1.saturating_duration_since(first.1).as_secs_f32() * 1000.0;
        if ms > 0.0 {
            let speed = (last.0 - first.0) / ms;
            if speed.abs() >= FLICK {
                return speed > 0.0;
            }
        }
    }
    place > 0.5
}

impl<Message> Widget<Message, Theme, Renderer> for Switch<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        let (place, swell) = motion::picture().unwrap_or((if self.on { 1.0 } else { 0.0 }, 0.0));
        tree::State::new(State {
            place: Spring::at(place),
            swell: Spring::at(swell),
            last: None,
            pressed: false,
            drag: None,
            held: None,
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SIZE.width), Length::Fixed(SIZE.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, SIZE.width, SIZE.height)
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
        let bounds = layout.bounds();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let dt = motion::since(&mut state.last, *now);
                let target = state.target(self.on);
                if motion::still() {
                    state.place = Spring::at(target);
                    state.swell = Spring::at(0.0);
                    return;
                }
                let travelling = state.held.is_none() && (state.place.x - target).abs() > 0.08;
                let (omega, zeta) = match (state.held.is_some(), motion::liquid()) {
                    (true, _) => (40.0, 1.0),
                    (false, true) => (15.0, 0.7),
                    // Without the lens the knob slides as 1.5.5's frosted switch does, without a bounce.
                    (false, false) => (15.0, 1.0),
                };
                let a = state.place.step(target, omega, zeta, dt);
                let open = motion::liquid() && !self.busy && (state.pressed || travelling);
                let b = state.swell.step(if open { 1.0 } else { 0.0 }, 16.0, 0.6, dt);
                if a || b {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) && self.on_toggle.is_some() && !shell.is_event_captured() =>
            {
                let x = cursor.position().map_or(0.0, |at| at.x);
                state.pressed = true;
                state.drag = Some(Drag {
                    from_x: x,
                    from: if self.on { 1.0 } else { 0.0 },
                    moved: false,
                    trail: vec![(x, Instant::now())],
                });
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(drag) = &mut state.drag {
                    let now = Instant::now();
                    drag.trail.push((position.x, now));
                    drag.trail
                        .retain(|(_, at)| now.saturating_duration_since(*at).as_secs_f32() <= FLICK_WINDOW);
                    let dx = position.x - drag.from_x;
                    drag.moved |= dx.abs() > SLOP;
                    if drag.moved {
                        state.held = Some((drag.from + dx / WAY).clamp(0.0, 1.0));
                        shell.request_redraw();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed => {
                state.pressed = false;
                let drag = state.drag.take();
                let held = state.held.take();
                shell.request_redraw();
                let Some(on_toggle) = &self.on_toggle else { return };
                let on = match (drag, held) {
                    (Some(drag), Some(held)) if drag.moved => let_go(held, &drag.trail),
                    _ if cursor.is_over(bounds) => !self.on,
                    _ => return,
                };
                if on != self.on {
                    shell.publish(on_toggle(on));
                }
                shell.capture_event();
            }
            _ => {}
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
        if self.on_toggle.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let at = state.place.x.clamp(0.0, 1.0);
        // Working: a little faded. Off, so that it cannot be used: clearly faded.
        let dim = match (self.busy, self.on_toggle.is_some()) {
            (true, _) => 0.7,
            (false, true) => 1.0,
            (false, false) => 0.4,
        };
        let off = self.look.track_off;
        let mix = |a: f32, b: f32| a + (b - a) * at;
        let track = Color {
            r: mix(off.r, self.color.r),
            g: mix(off.g, self.color.g),
            b: mix(off.b, self.color.b),
            a: mix(off.a, 1.0) * dim,
        };
        let quad = Quad { bounds, border: border::rounded(SIZE.height / 2.0), ..Quad::default() };
        renderer.fill_quad(quad, track);
        let centre = Point::new(bounds.x + 1.0 + KNOB.width / 2.0 + WAY * state.place.x, bounds.center_y());
        if state.swell.x > 0.01 && motion::liquid() {
            let track = (bounds, track, SIZE.height / 2.0);
            let lens = knob_lens(self.look, self.under, centre, state.swell.x, track);
            let hover = if cursor.position().is_some() { 1.0 } else { 0.0 };
            draw_lens(renderer, self.look, Lens { hover, ..lens }, cursor.position());
            return;
        }
        let knob = Rectangle {
            x: centre.x - KNOB.width / 2.0,
            y: centre.y - KNOB.height / 2.0,
            width: KNOB.width,
            height: KNOB.height,
        };
        let quad = Quad {
            bounds: knob,
            border: border::rounded(KNOB.height / 2.0),
            shadow: self.look.knob_shadow,
            ..Quad::default()
        };
        renderer.fill_quad(quad, alpha(Color::WHITE, dim));
    }
}

/// The knob as 1.5.5's lens, `swell` of the way from the white knob to clear glass. 1.5.5 designs its
/// switch on a 60-unit track (22 pt here) and its optics for a 120-unit lens.
fn knob_lens(
    look: &'static Look,
    under: Under,
    centre: Point,
    swell: f32,
    track: (Rectangle, Color, f32),
) -> Lens {
    let unit = SIZE.height / 60.0;
    let optics = 51.0 * LENS_SCALE / 120.0;
    let grow = swell.clamp(-0.12, 1.15);
    let clear = swell.clamp(0.0, 1.0);
    let width = lerp(KNOB.width, KNOB.width * LENS_SCALE, grow);
    let height = lerp(KNOB.height, KNOB.height * LENS_SCALE, grow);
    let body = Rectangle { x: centre.x - width / 2.0, y: centre.y - height / 2.0, width, height };
    Lens {
        body,
        radius: width.min(height) / 2.0 - 0.25,
        under,
        track: Some(track),
        bevel: lerp(KNOB.height * 0.42, 62.0 * optics * unit, clear).max(1.0),
        refraction: lerp(6.0 * optics * unit, 26.0 * unit, clear) * lerp(0.06, 1.0, clear),
        dispersion: 0.12 * clear,
        frost: 1.0 - clear,
        rim: 0.55 * lerp(0.04, 1.0, clear),
        top: 0.3 * clear,
        caustic: 0.08 * clear,
        inner: 0.1 * clear,
        shadow: Color { a: 0.12 * lerp(0.55, 1.0, clear) * clear, ..look.knob_shadow.color },
        shadow_softness: 34.0 * optics * unit * lerp(0.6, 1.0, clear),
        shadow_offset: 22.0 * optics * unit * lerp(0.5, 1.0, clear),
        magnification: 0.0,
        blur: lerp(1.5, 3.0, 1.0 - clear),
        rest: Color::WHITE,
        rest_edge: 0.08,
        press_light: None,
        hover: 0.0,
        unit,
        cover: 0.0,
        edge_clear: 0.0,
        brightness: 1.0,
    }
}

impl<'a, Message: 'a> From<Switch<'a, Message>> for Element<'a, Message> {
    fn from(switch: Switch<'a, Message>) -> Self {
        Element::new(switch)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::let_go;

    // Guards against a drag deciding by the knob's place alone: a quick flick back towards off, let go
    // while the knob is still past the middle, must turn the switch off, as in 1.5.5.
    #[test]
    fn a_flick_wins_over_where_the_knob_is() {
        let t = Instant::now();
        let flick = [(40.0, t), (30.0, t + Duration::from_millis(40))];
        assert!(!let_go(0.8, &flick));
        let slow = [(40.0, t), (39.0, t + Duration::from_millis(40))];
        assert!(let_go(0.8, &slow));
    }
}
