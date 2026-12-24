//! A list of rows of one height: a click on a row chooses it, and a row dragged by more than 2 px moves
//! to where it is let go. Buttons inside a row keep their own clicks.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse};
use iced::{Color, Event, Length, Point, Rectangle, Size, Theme, Vector, border};

use super::Element;
use super::look::Look;

type Renderer = iced::Renderer;

/// How far the pointer moves before a press becomes a drag, as in 1.5.
const DRAG_FROM: f32 = 2.0;

pub struct Reorder<'a, Message> {
    rows: Vec<Element<'a, Message>>,
    height: f32,
    look: &'static Look,
    on_click: Box<dyn Fn(usize) -> Message + 'a>,
    on_move: Box<dyn Fn(usize, usize) -> Message + 'a>,
}

pub fn reorder<'a, Message>(
    look: &'static Look,
    height: f32,
    rows: Vec<Element<'a, Message>>,
    on_click: impl Fn(usize) -> Message + 'a,
    on_move: impl Fn(usize, usize) -> Message + 'a,
) -> Reorder<'a, Message> {
    Reorder { rows, height, look, on_click: Box::new(on_click), on_move: Box::new(on_move) }
}

#[derive(Default)]
struct State {
    /// The row pressed and where.
    pressed: Option<(usize, Point)>,
    dragging: bool,
    /// The pointer's height while dragging.
    at: f32,
}

/// Where a row lands when it is let go `offset` below where it was pressed.
pub fn landing(from: usize, offset: f32, height: f32, rows: usize) -> usize {
    let to = from as f32 + offset / height;
    (to.round().max(0.0) as usize).min(rows.saturating_sub(1))
}

impl<Message> Reorder<'_, Message> {
    /// How far each row is moved while one is dragged.
    fn shift(&self, state: &State, row: usize) -> f32 {
        let Some((from, pressed)) = state.pressed.filter(|_| state.dragging) else { return 0.0 };
        let offset = state.at - pressed.y;
        if row == from {
            let top = -(from as f32) * self.height;
            let bottom = (self.rows.len() - 1 - from) as f32 * self.height;
            return offset.clamp(top, bottom);
        }
        let to = landing(from, offset, self.height, self.rows.len());
        if from < row && row <= to {
            -self.height
        } else if to <= row && row < from {
            self.height
        } else {
            0.0
        }
    }

    fn row_at(&self, layout: Layout<'_>, point: Point) -> Option<usize> {
        layout.children().position(|row| row.bounds().contains(point))
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Reorder<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.rows.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        // The row under the pointer can go while it is dragged, when a deletion that was running is done.
        let state = tree.state.downcast_mut::<State>();
        if state.pressed.is_some_and(|(row, _)| row >= self.rows.len()) {
            *state = State::default();
        }
        tree.diff_children(&self.rows);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let width = limits.max().width;
        let row_limits = layout::Limits::new(Size::ZERO, Size::new(width, self.height));
        let children = self
            .rows
            .iter_mut()
            .zip(&mut tree.children)
            .enumerate()
            .map(|(i, (row, tree))| {
                let node = row.as_widget_mut().layout(tree, renderer, &row_limits);
                node.move_to(Point::new(0.0, i as f32 * self.height))
            })
            .collect();
        layout::Node::with_children(Size::new(width, self.rows.len() as f32 * self.height), children)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        for ((row, tree), layout) in self.rows.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            row.as_widget_mut().operate(tree, layout, renderer, operation);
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
        let dragging = tree.state.downcast_ref::<State>().dragging;
        // While a row is dragged, the buttons in the rows do not light up under it.
        let inner = if dragging { mouse::Cursor::Unavailable } else { cursor };
        for ((row, tree), layout) in self.rows.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            row.as_widget_mut().update(tree, event, layout, inner, renderer, clipboard, shell, viewport);
        }
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if !shell.is_event_captured() => {
                let Some(at) = cursor.position_over(layout.bounds()) else { return };
                if let Some(row) = self.row_at(layout, at) {
                    state.pressed = Some((row, at));
                    state.at = at.y;
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let Some((_, pressed)) = state.pressed else { return };
                state.at = position.y;
                if !state.dragging
                    && (position.y - pressed.y).abs().max((position.x - pressed.x).abs()) > DRAG_FROM
                {
                    state.dragging = true;
                }
                if state.dragging {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let Some((from, pressed)) = state.pressed.take() else { return };
                let dragged = std::mem::take(&mut state.dragging);
                shell.request_redraw();
                if dragged {
                    let to = landing(from, state.at - pressed.y, self.height, self.rows.len());
                    if to != from {
                        shell.publish((self.on_move)(from, to));
                    }
                } else if cursor.position().and_then(|at| self.row_at(layout, at)) == Some(from) {
                    shell.publish((self.on_click)(from));
                }
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if tree.state.downcast_ref::<State>().dragging {
            return mouse::Interaction::Grabbing;
        }
        let inner = self
            .rows
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((row, tree), layout)| {
                row.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default();
        if inner == mouse::Interaction::None && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            inner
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
        let state = tree.state.downcast_ref::<State>();
        let look = self.look;
        let bounds = layout.bounds();
        // The lines between the places stay where they are.
        for i in 1..self.rows.len() {
            let line = Rectangle { y: bounds.y + i as f32 * self.height, height: 1.0, ..bounds };
            renderer.fill_quad(Quad { bounds: line, ..Quad::default() }, look.line);
        }
        let inner = if state.dragging { mouse::Cursor::Unavailable } else { cursor };
        let dragged = state.pressed.filter(|_| state.dragging).map(|(row, _)| row);
        let rows = self.rows.iter().zip(&tree.children).zip(layout.children()).enumerate();
        for (i, ((row, tree), layout)) in rows {
            if Some(i) == dragged {
                continue;
            }
            let shift = self.shift(state, i);
            let place = layout.bounds() + Vector::new(0.0, shift);
            if !state.dragging && cursor.is_over(place) {
                renderer.fill_quad(Quad { bounds: place, ..Quad::default() }, look.wash(0.04));
            }
            renderer.with_translation(Vector::new(0.0, shift), |renderer| {
                row.as_widget().draw(tree, renderer, theme, style, layout, inner, viewport);
            });
        }
        // The dragged row goes over the others, on a surface of its own.
        if let Some(i) = dragged {
            let shift = self.shift(state, i);
            let (row, layout) = (&self.rows[i], layout.children().nth(i).expect("a row for each place"));
            let place = layout.bounds() + Vector::new(0.0, shift);
            renderer.with_layer(
                Rectangle { height: place.height + 24.0, y: place.y - 12.0, ..place },
                |renderer| {
                    let surface = Quad {
                        bounds: place,
                        border: border::rounded(10).width(1).color(look.line_strong),
                        shadow: look.menu_shadow,
                        ..Quad::default()
                    };
                    renderer.fill_quad(surface, Color { a: 0.96, ..look.menu });
                    renderer.with_translation(Vector::new(0.0, shift), |renderer| {
                        row.as_widget().draw(
                            &tree.children[i],
                            renderer,
                            theme,
                            style,
                            layout,
                            inner,
                            viewport,
                        );
                    });
                },
            );
        }
    }
}

impl<'a, Message: 'a> From<Reorder<'a, Message>> for Element<'a, Message> {
    fn from(list: Reorder<'a, Message>) -> Self {
        Element::new(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a row that jumps two places when dragged by just over half a row, and one that
    // lands outside the list.
    #[test]
    fn a_row_lands_on_the_nearest_place() {
        assert_eq!(landing(0, 20.0, 57.0, 3), 0);
        assert_eq!(landing(0, 30.0, 57.0, 3), 1);
        assert_eq!(landing(2, -30.0, 57.0, 3), 1);
        assert_eq!(landing(1, 500.0, 57.0, 3), 2);
        assert_eq!(landing(1, -500.0, 57.0, 3), 0);
    }

    // Guards against the app ending when a row is dragged while another deletion makes the list shorter.
    #[test]
    fn a_dragged_row_that_is_gone_is_let_go() {
        let list = |rows: usize| -> Element<'static, ()> {
            let rows = (0..rows).map(|_| iced::widget::space().into()).collect();
            reorder(Look::of(true), 57.0, rows, |_| (), |_, _| ()).into()
        };
        let mut tree = Tree::new(list(3));
        *tree.state.downcast_mut::<State>() =
            State { pressed: Some((2, Point::ORIGIN)), dragging: true, at: 0.0 };
        tree.diff(list(3));
        assert!(tree.state.downcast_ref::<State>().pressed.is_some());
        tree.diff(list(2));
        assert!(tree.state.downcast_ref::<State>().pressed.is_none());
    }
}
