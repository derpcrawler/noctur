//! The last minute of download and upload as two filled curves on one scale from zero.
//!
//! The core sends a speed about once a second. The newest one starts a step outside the right edge and the
//! curves slide by that step over the next second, so they move instead of jumping. The scale changes at
//! powers of two only, so a new peak does not move the curves.

use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse};
use iced::{Event, Length, Rectangle, Size, Theme};

use super::Element;
use super::glass::{Curves, MOMENTS, draw_curves};
use super::look::Look;

type Renderer = iced::Renderer;

/// How many speeds the graph shows.
pub const LENGTH: usize = MOMENTS;
const HEIGHT: f32 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Speed {
    pub down: u64,
    pub up: u64,
}

pub struct Graph<'a, Message> {
    speeds: &'a [Speed],
    /// When the newest speed came.
    newest: Option<Instant>,
    look: &'static Look,
    on_point: Box<dyn Fn(Option<usize>) -> Message + 'a>,
}

/// `on_point` gets the speed under the pointer, by its index.
pub fn graph<'a, Message>(
    look: &'static Look,
    speeds: &'a [Speed],
    newest: Option<Instant>,
    on_point: impl Fn(Option<usize>) -> Message + 'a,
) -> Graph<'a, Message> {
    Graph { speeds, newest, look, on_point: Box::new(on_point) }
}

/// The slopes a smooth curve through heights a step of 1 apart has at each of them, such that it stays
/// between its points and a quiet second does not dip below zero (monotone cubic, Fritsch and Carlson).
fn tangents(heights: &[f32]) -> Vec<f32> {
    let slopes: Vec<f32> = heights.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let (Some(first), Some(last)) = (slopes.first(), slopes.last()) else { return vec![0.0; heights.len()] };
    let mut tangents = vec![*first];
    tangents
        .extend(slopes.windows(2).map(|s| if s[0] * s[1] <= 0.0 { 0.0 } else { f32::midpoint(s[0], s[1]) }));
    tangents.push(*last);
    for (i, slope) in slopes.iter().enumerate() {
        if *slope == 0.0 {
            tangents[i] = 0.0;
            tangents[i + 1] = 0.0;
            continue;
        }
        let (a, b) = (tangents[i] / slope, tangents[i + 1] / slope);
        let length = a.hypot(b);
        if length > 3.0 {
            tangents[i] = 3.0 / length * a * slope;
            tangents[i + 1] = 3.0 / length * b * slope;
        }
    }
    tangents
}

impl<Message> Graph<'_, Message> {
    fn first(&self) -> usize {
        LENGTH - self.speeds.len().min(LENGTH)
    }

    fn pointed(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let at = cursor.position_in(bounds)?;
        let place = (at.x / step(bounds.width)).round() as usize;
        place.checked_sub(self.first()).filter(|i| *i < self.speeds.len())
    }
}

fn step(width: f32) -> f32 {
    width / (LENGTH - 1) as f32
}

impl<Message> Widget<Message, Theme, Renderer> for Graph<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Option<usize>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(None::<usize>)
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, HEIGHT)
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
        if matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft)) {
            let shown = tree.state.downcast_mut::<Option<usize>>();
            let pointed = self.pointed(layout.bounds(), cursor);
            if *shown != pointed {
                *shown = pointed;
                shell.publish((self.on_point)(pointed));
            }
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
        if self.pointed(layout.bounds(), cursor).is_some() {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let step = step(bounds.width);
        let slid = self.newest.map_or(1.0, |newest| newest.elapsed().as_secs_f32().min(1.0));
        let from = (self.first() as f32 + 1.0 - slid) * step;
        let peak = self.speeds.iter().map(|speed| speed.down.max(speed.up)).max().unwrap_or(0).max(1);
        let top = (peak as f32 * 1.1).log2().ceil().exp2();
        let height = |speed: u64| 1.0 + speed as f32 / top * (HEIGHT - 3.0);
        let down: Vec<f32> = self.speeds.iter().map(|speed| height(speed.down)).collect();
        let up: Vec<f32> = self.speeds.iter().map(|speed| height(speed.up)).collect();
        let slopes = tangents(&down).into_iter().zip(tangents(&up));
        let points = down.iter().zip(&up).zip(slopes).map(|((d, u), (a, b))| [*d, *u, a / step, b / step]);
        let hair = self.pointed(bounds, cursor).map(|i| from + i as f32 * step);
        draw_curves(renderer, self.look, Curves { points: points.collect(), from, step, hair }, bounds);
    }
}

impl<'a, Message: 'a> From<Graph<'a, Message>> for Element<'a, Message> {
    fn from(graph: Graph<'a, Message>) -> Self {
        Element::new(graph)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a curve that dips below zero beside a peak.
    #[test]
    fn a_curve_stays_between_its_points() {
        let heights = [1.0, 1.0, 29.0, 1.0, 2.0, 28.0, 28.0];
        let slopes = tangents(&heights);
        for i in 0..heights.len() - 1 {
            let (low, high) = (heights[i].min(heights[i + 1]), heights[i].max(heights[i + 1]));
            // The control points of the same curve, a third of the way from each end.
            for control in [heights[i] + slopes[i] / 3.0, heights[i + 1] - slopes[i + 1] / 3.0] {
                assert!((low - 1e-4..=high + 1e-4).contains(&control), "{control} outside {low} to {high}");
            }
        }
    }
}
