//! Windows: the window has no frame of its own, as 1.5's has none. Its caption buttons stand over the top
//! right corner, 46 by 32 each with the system's symbols in the page's colour, and its edges resize it.

use iced::mouse::Interaction;
use iced::widget::{container, mouse_area, pin, row, space, stack};
use iced::{Color, Length};

use super::View;
use crate::model::{Action, Edge as Direction, Model};
use crate::ui::icon::{Icon, icon};
use crate::ui::look::rgb;
use crate::ui::press::press;

/// The width the three buttons take from the top right corner, which page titles leave free.
pub const WIDTH: f32 = 3.0 * 46.0;
pub const HEIGHT: f32 = 32.0;
/// How far in from an edge the pointer resizes the window.
const EDGE: f32 = 5.0;

/// The room the buttons take on the right of a page's title, where they are.
pub fn room(m: &Model) -> f32 {
    if m.windows_frame { WIDTH } else { 0.0 }
}

pub fn buttons(m: &Model) -> View<'_> {
    // 1.5's symbol colours over a dark or a light page.
    let ink = if m.look.dark { rgb(0xe8ebf2) } else { rgb(0x1d222b) };
    let button = |sign: Icon, action: Action| {
        press(m.look, container(icon(sign, 10.0)).center(Length::Fill))
            .width(46)
            .height(HEIGHT)
            .radius(0.0)
            .tint(if m.look.dark { 0.09 } else { 0.06 })
            .ink(ink, ink)
            .on_press(action)
    };
    let close = press(m.look, container(icon(Icon::CloseWindow, 10.0)).center(Length::Fill))
        .width(46)
        .height(HEIGHT)
        .radius(0.0)
        .fill(rgb(0xc42b1c))
        .ink(ink, Color::WHITE)
        .on_press(Action::CloseWindow);
    let size = if m.maximized { Icon::Unmaximize } else { Icon::Maximize };
    let line = row![button(Icon::Minimize, Action::Minimize), button(size, Action::Zoom), close];
    container(line).align_right(Length::Fill).into()
}

/// Strips along the edges and corners that resize the window; none while it fills the screen.
pub fn edges(m: &Model) -> Option<View<'_>> {
    if !m.windows_frame || m.maximized {
        return None;
    }
    let (width, height) = (m.size.width, m.size.height);
    let strip = |w: f32, h: f32, direction: Direction, pointer: Interaction| {
        mouse_area(space().width(w).height(h)).on_press(Action::Resize(direction)).interaction(pointer)
    };
    Some(
        stack![
            pin(strip(width, EDGE, Direction::North, Interaction::ResizingVertically)),
            pin(strip(width, EDGE, Direction::South, Interaction::ResizingVertically)).y(height - EDGE),
            pin(strip(EDGE, height, Direction::West, Interaction::ResizingHorizontally)),
            pin(strip(EDGE, height, Direction::East, Interaction::ResizingHorizontally)).x(width - EDGE),
            pin(strip(2.0 * EDGE, 2.0 * EDGE, Direction::NorthWest, Interaction::ResizingDiagonallyDown)),
            pin(strip(2.0 * EDGE, 2.0 * EDGE, Direction::NorthEast, Interaction::ResizingDiagonallyUp))
                .x(width - 2.0 * EDGE),
            pin(strip(2.0 * EDGE, 2.0 * EDGE, Direction::SouthWest, Interaction::ResizingDiagonallyUp))
                .y(height - 2.0 * EDGE),
            pin(strip(2.0 * EDGE, 2.0 * EDGE, Direction::SouthEast, Interaction::ResizingDiagonallyDown))
                .x(width - 2.0 * EDGE)
                .y(height - 2.0 * EDGE),
        ]
        .into(),
    )
}
