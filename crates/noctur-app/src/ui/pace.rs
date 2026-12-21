//! Wheel and trackpad scrolling spread evenly over the frames.
//!
//! A trackpad's scroll events come out of step with the display's frames, so one frame gets two and the
//! next none. iced's scroll area applies each event as it comes, and a steady swipe then moves the page 0,
//! 126, 106, 18, 52, 0 points in successive frames, which reads as a low frame rate. `Paced` takes the wheel events over the scroll area
//! inside it and adds them to a distance still to go; on each frame it hands the scroll area one event with
//! that frame's share, which the scroll area applies as usual, with its own ends and clamping. A steady
//! swipe moves the same distance in each frame, about one frame behind the fingers.
//!
//! Only the wheel is paced. Dragging a scroll bar and the app's own jumps (a Settings section, an error
//! line, a rule added at the end) go straight to the place asked for and drop what the wheel still had to
//! go, as does a click. Logs keeps to its end as lines come. Reduce Motion leaves pacing on: it
//! moves the list no further than the fingers did, it only spreads that over the frames.

use std::cell::Cell;
use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::{Focusable, Outcome, Scrollable, TextInput};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::widget::Id;
use iced::widget::scrollable::{AbsoluteOffset, RelativeOffset};
use iced::{Event, Length, Point, Rectangle, Size, Theme, Vector, keyboard, window};

use super::Element;

type Renderer = iced::Renderer;

/// How many points a wheel's line is, as iced's scroll area counts it.
const LINE: f32 = 60.0;

/// What is still to go and what came in the last two frames, in the wheel's own terms: points, positive
/// up and to the left.
#[derive(Debug, Default, Clone, Copy)]
pub struct Pace {
    pending: Vector,
    came: Vector,
    came_before: Vector,
}

impl Pace {
    /// A wheel or trackpad event's movement.
    pub fn add(&mut self, delta: Vector) {
        self.pending += delta;
        self.came += delta;
    }

    /// This frame's movement: at least half of what is still to go, and, while the fingers move, as much
    /// as came in a frame on average over this frame and the one before. Two events in one frame and none
    /// in the next then give two equal steps, and a steady swipe stays one frame behind.
    pub fn step(&mut self) -> Vector {
        let step = Vector::new(
            share(self.pending.x, self.came.x + self.came_before.x),
            share(self.pending.y, self.came.y + self.came_before.y),
        );
        self.pending -= step;
        (self.came_before, self.came) = (self.came, Vector::ZERO);
        step
    }

    /// Whether frames are still needed: there is something to go, or the last frame took movement in, so
    /// that the next one learns that none came.
    pub fn busy(&self) -> bool {
        self.pending != Vector::ZERO || self.came_before != Vector::ZERO || self.came != Vector::ZERO
    }

    /// Drops what is still to go.
    pub fn stop(&mut self) {
        *self = Pace::default();
    }
}

/// One axis's step: see `Pace::step`. The last half point goes with the step before it.
fn share(pending: f32, came_in_two: f32) -> f32 {
    let steady = came_in_two / 2.0;
    let steady = if steady * pending > 0.0 { steady.abs() } else { 0.0 };
    let step = (pending.abs() * 0.5).max(steady).min(pending.abs()).copysign(pending);
    if (pending - step).abs() < 0.5 { pending } else { step }
}

/// Whether wheel events are paced. Only the offscreen check of `picture::scroll_replay` turns it off, to
/// show the movement unpaced.
static PACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_paced(on: bool) {
    PACED.store(on, std::sync::atomic::Ordering::Relaxed);
}

thread_local! {
    /// Set while a `Paced` hands its scroll area a frame's step, so that a `Paced` inside lets it through
    /// instead of pacing it again.
    static HANDING: Cell<bool> = const { Cell::new(false) };
}

pub struct Paced<'a, Message> {
    content: Element<'a, Message>,
}

/// Paces the wheel over the scroll area in `content`: the first one inside it.
pub fn paced<'a, Message>(content: impl Into<Element<'a, Message>>) -> Paced<'a, Message> {
    Paced { content: content.into() }
}

#[derive(Default)]
struct State {
    pace: Pace,
    /// Where the pointer was when the last wheel event came: the steps go to the scroll area under it.
    at: Option<Point>,
    /// The frame that last took a step: iced sends a frame's redraw again after messages, and a frame
    /// takes one step.
    frame: Option<Instant>,
    shift: bool,
}

/// The first scroll area inside: how far it is scrolled, its size and its content's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub translation: Vector,
    pub shown: Size,
    pub whole: Size,
}

struct First(Option<Seen>);

impl Operation for First {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if self.0.is_none() {
            operate(self);
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.0.get_or_insert(Seen { translation, shown: bounds.size(), whole: content_bounds.size() });
    }
}

/// What the first scroll area in `content` says of itself.
pub fn first_scroll<Message>(
    content: &mut Element<'_, Message>,
    tree: &mut Tree,
    layout: Layout<'_>,
    renderer: &Renderer,
) -> Option<Seen> {
    let mut first = First(None);
    content.as_widget_mut().operate(tree, layout, renderer, &mut first);
    first.0
}

impl<Message> Paced<'_, Message> {
    /// Hands the scroll area this frame's step, as one wheel event of that many points, with the pointer
    /// where the wheel was.
    #[allow(clippy::too_many_arguments)]
    fn hand(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let list = &mut tree.children[0];
        let before = first_scroll(&mut self.content, list, layout, renderer);
        let state = tree.state.downcast_mut::<State>();
        let step = state.pace.step();
        if step == Vector::ZERO {
            return;
        }
        let at = state.at.unwrap_or_else(|| layout.bounds().center());
        let wheel = Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: step.x, y: step.y },
        });
        // A shell of its own, so that the step being taken does not mark the frame's redraw as taken.
        let mut messages = Vec::new();
        let mut inner = Shell::new(&mut messages);
        HANDING.set(true);
        let list = &mut tree.children[0];
        self.content.as_widget_mut().update(
            list,
            &wheel,
            layout,
            mouse::Cursor::Available(at),
            renderer,
            clipboard,
            &mut inner,
            viewport,
        );
        HANDING.set(false);
        let taken = inner.is_event_captured();
        let (layout_invalid, widgets_invalid) = (inner.is_layout_invalid(), inner.are_widgets_invalid());
        let redraw = inner.redraw_request();
        drop(inner);
        messages.into_iter().for_each(|message| shell.publish(message));
        if layout_invalid {
            shell.invalidate_layout();
        }
        if widgets_invalid {
            shell.invalidate_widgets();
        }
        if let window::RedrawRequest::At(at) = redraw {
            shell.request_redraw_at(at);
        } else if redraw == window::RedrawRequest::NextFrame {
            shell.request_redraw();
        }
        let after = first_scroll(&mut self.content, &mut tree.children[0], layout, renderer);
        let pace = &mut tree.state.downcast_mut::<State>().pace;
        // Nothing took the step: the rest would go nowhere either.
        if !taken {
            pace.stop();
            return;
        }
        // The list came to its end part way through the step: what is left is past the end.
        if let (Some(before), Some(after)) = (before, after) {
            let moved = after.translation - before.translation;
            let short = |moved: f32, asked: f32| moved.abs() > 0.01 && moved.abs() + 0.5 < asked.abs();
            if short(moved.x, step.x) {
                pace.pending.x = 0.0;
            }
            if short(moved.y, step.y) {
                pace.pending.y = 0.0;
            }
        }
    }
}

/// A wheel event's movement in points, as iced's scroll area reads it: lines are 60 points, and away from
/// macOS (which does it itself) Shift turns a line wheel sideways.
fn points(delta: mouse::ScrollDelta, shift: bool) -> Vector {
    match delta {
        mouse::ScrollDelta::Lines { x, y } => {
            let (x, y) = if shift && !cfg!(target_os = "macos") { (y, x) } else { (x, y) };
            Vector::new(x, y) * LINE
        }
        mouse::ScrollDelta::Pixels { x, y } => Vector::new(x, y),
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Paced<'_, Message> {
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
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let mut watch = Watch { inner: operation, moved: false };
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, &mut watch);
        if watch.moved {
            tree.state.downcast_mut::<State>().pace.stop();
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
        if !HANDING.get() && PACED.load(std::sync::atomic::Ordering::Relaxed) {
            match event {
                Event::Mouse(mouse::Event::WheelScrolled { delta }) if !shell.is_event_captured() => {
                    let over = cursor.position_over(layout.bounds());
                    let seen = first_scroll(&mut self.content, &mut tree.children[0], layout, renderer);
                    let scrolls = seen.is_some_and(|seen| {
                        seen.whole.height > seen.shown.height + 0.5
                            || seen.whole.width > seen.shown.width + 0.5
                    });
                    if let (Some(at), true) = (over, scrolls) {
                        let state = tree.state.downcast_mut::<State>();
                        let delta = points(*delta, state.shift);
                        state.pace.add(delta);
                        state.at = Some(at);
                        crate::frame_log::note_wheel(-delta.y);
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }
                }
                Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                    tree.state.downcast_mut::<State>().pace.stop()
                }
                Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                    tree.state.downcast_mut::<State>().shift = modifiers.shift();
                }
                Event::Window(window::Event::RedrawRequested(now)) => {
                    let state = tree.state.downcast_mut::<State>();
                    if state.pace.busy() && state.frame != Some(*now) {
                        state.frame = Some(*now);
                        self.hand(tree, layout, renderer, clipboard, shell, viewport);
                    }
                    if tree.state.downcast_ref::<State>().pace.busy() {
                        shell.request_redraw();
                    }
                }
                _ => {}
            }
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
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
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Paced<'a, Message>> for Element<'a, Message> {
    fn from(paced: Paced<'a, Message>) -> Self {
        Element::new(paced)
    }
}

/// Passes an operation through and notes whether it moved a scroll area: a jump the app or a scroll bar
/// asked for, which ends what the wheel still had to go.
struct Watch<'a> {
    inner: &'a mut dyn Operation,
    moved: bool,
}

impl Operation for Watch<'_> {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let moved = &mut self.moved;
        self.inner.traverse(&mut |inner| {
            let mut watch = Watch { inner, moved: false };
            operate(&mut watch);
            *moved |= watch.moved;
        });
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        self.inner.container(id, bounds);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        let mut state = Moves { inner: state, moved: false };
        self.inner.scrollable(id, bounds, content_bounds, translation, &mut state);
        self.moved |= state.moved;
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        self.inner.focusable(id, bounds, state);
    }

    fn text_input(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn TextInput) {
        self.inner.text_input(id, bounds, state);
    }

    fn text(&mut self, id: Option<&Id>, bounds: Rectangle, text: &str) {
        self.inner.text(id, bounds, text);
    }

    fn custom(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn std::any::Any) {
        self.inner.custom(id, bounds, state);
    }

    fn finish(&self) -> Outcome<()> {
        self.inner.finish()
    }
}

struct Moves<'a> {
    inner: &'a mut dyn Scrollable,
    moved: bool,
}

impl Scrollable for Moves<'_> {
    fn snap_to(&mut self, offset: RelativeOffset<Option<f32>>) {
        self.moved = true;
        self.inner.snap_to(offset);
    }

    fn scroll_to(&mut self, offset: AbsoluteOffset<Option<f32>>) {
        self.moved = true;
        self.inner.scroll_to(offset);
    }

    fn scroll_by(&mut self, offset: AbsoluteOffset, bounds: Rectangle, content_bounds: Rectangle) {
        self.moved = true;
        self.inner.scroll_by(offset, bounds, content_bounds);
    }
}
