//! Draws a page into a picture, without a window and without the library, from sample data.

use iced::advanced::graphics::text::font_system;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::{clipboard, mouse};
use iced::{Color, Event, Pixels, Size, Theme, window};
use iced_runtime::user_interface::{Cache, UserInterface};

use crate::page;
use crate::sample;
use crate::ui::glass::Clock;
use crate::ui::text::{FONTS, ONEST};

/// What to draw.
pub struct Wish<'a> {
    /// A state of sample.rs: "home", "menu", "disconnected" and so on.
    pub state: &'a str,
    pub dark: bool,
    pub language: &'a str,
    pub width: f32,
    pub height: f32,
    /// Where the moving background is, in seconds.
    pub clock: f32,
    /// How far the page is scrolled.
    pub scrolled: f32,
    /// Switches and the sidebar's selection held in the middle of their motion (ui::motion).
    pub lens: Option<(f32, f32)>,
    /// Where the pointer is, in points; what it lights has had a second to light up.
    pub pointer: Option<(f32, f32)>,
    /// The pointer's button is held down there.
    pub pressed: bool,
    /// How many frames of a 60th of a second pass after the pointer is placed (60 unless told).
    pub frames: u32,
    /// Pixels per point: 2 as a Mac's screen, 1.25 or 1 as a Windows screen at 125 % or 100 %.
    pub scale: f32,
}

/// The picture at `scale` pixels per point, as its width, its height and its RGBA values.
pub fn draw(wish: &Wish<'_>) -> Result<(u32, u32, Vec<u8>), String> {
    let scale = wish.scale;
    let mut model =
        sample::state(wish.state, wish.dark).ok_or("there is no such state")?.in_language(wish.language);
    model.clock = Clock::at(wish.clock);
    model.size = Size::new(wish.width, wish.height);
    {
        let mut fonts = font_system().write().map_err(|e| e.to_string())?;
        FONTS.iter().for_each(|file| fonts.load_font((*file).into()));
    }
    let runtime = tokio::runtime::Builder::new_current_thread().build().map_err(|e| e.to_string())?;
    let mut renderer = runtime
        .block_on(<iced::Renderer as Headless>::new(ONEST, Pixels(13.0), None))
        .ok_or("there is no graphics processor to draw with")?;
    crate::ui::motion::set(model.liquid_glass(), false);
    crate::ui::motion::hold_for_picture(wish.lens);
    let mut ui = UserInterface::build(page::window(&model), model.size, Cache::new(), &mut renderer);
    let mut events = vec![Event::Window(window::Event::RedrawRequested(std::time::Instant::now()))];
    let mut cursor = mouse::Cursor::Unavailable;
    if wish.scrolled > 0.0 {
        // The page is scrolled with the pointer in its middle, before the pointer goes where it is asked to:
        // over a page's title the wheel scrolls nothing.
        let at = iced::Point::new(wish.width / 2.0 + 100.0, wish.height / 2.0);
        cursor = mouse::Cursor::Available(at);
        let delta = mouse::ScrollDelta::Pixels { x: 0.0, y: -wish.scrolled };
        let mut wheel = vec![Event::Mouse(mouse::Event::WheelScrolled { delta })];
        // The wheel is paced (`ui::pace`): a few frames take the list where the wheel sends it, before a
        // press the wish may make would stop it.
        let now = std::time::Instant::now();
        for frame in 1..=10 {
            let at = now + std::time::Duration::from_secs_f32(frame as f32 / 120.0);
            wheel.push(Event::Window(window::Event::RedrawRequested(at)));
        }
        let _ = ui.update(&wheel, cursor, &mut renderer, &mut clipboard::Null, &mut Vec::new());
        // A second of frames, so that the frosted band has come in.
        let now = std::time::Instant::now();
        for frame in 1..=60 {
            let at = now + std::time::Duration::from_secs_f32(frame as f32 / 60.0);
            events.push(Event::Window(window::Event::RedrawRequested(at)));
        }
    }
    if let Some((x, y)) = wish.pointer {
        let at = iced::Point::new(x, y);
        cursor = mouse::Cursor::Available(at);
        let now = std::time::Instant::now();
        events.insert(0, Event::Mouse(mouse::Event::CursorMoved { position: at }));
        if wish.pressed {
            events.insert(1, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)));
        }
        // A second of frames, so what the pointer sets moving has settled.
        for frame in 1..=wish.frames {
            let at = now + std::time::Duration::from_secs_f32(frame as f32 / 60.0);
            events.push(Event::Window(window::Event::RedrawRequested(at)));
        }
    }
    let _ = ui.update(&events, cursor, &mut renderer, &mut clipboard::Null, &mut Vec::new());
    let style = Style { text_color: model.look.fg };
    let drawn = if wish.pointer.is_some() { cursor } else { mouse::Cursor::Unavailable };
    ui.draw(&mut renderer, &Theme::Dark, &style, drawn);
    let size = Size::new((wish.width * scale).round() as u32, (wish.height * scale).round() as u32);
    let pixels = Headless::screenshot(&mut renderer, size, scale, Color::BLACK);
    Ok((size.width, size.height, pixels))
}

/// Scrolls the list `list` of the sample state `state` with the wheel, frame by frame at 120 frames a
/// second, and gives how far it moved in each frame. `frames` holds the wheel events that come before
/// each frame, in points down the list. With `paced` off the wheel is not paced (`ui::pace`), to show the
/// movement as it was without it.
pub fn scroll_replay(
    state: &str,
    list: &'static str,
    frames: &[Vec<f32>],
    paced: bool,
) -> Result<Vec<f32>, String> {
    use iced::advanced::widget::Operation;

    struct Offset(&'static str, Option<f32>);

    impl Operation for Offset {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            id: Option<&iced::widget::Id>,
            _bounds: iced::Rectangle,
            _content_bounds: iced::Rectangle,
            translation: iced::Vector,
            _state: &mut dyn iced::advanced::widget::operation::Scrollable,
        ) {
            if id == Some(&iced::widget::Id::new(self.0)) {
                self.1 = Some(translation.y);
            }
        }
    }

    let (width, height) = (1180.0, 760.0);
    let mut model = sample::state(state, true).ok_or("there is no such state")?;
    model.size = Size::new(width, height);
    {
        let mut fonts = font_system().write().map_err(|e| e.to_string())?;
        FONTS.iter().for_each(|file| fonts.load_font((*file).into()));
    }
    let runtime = tokio::runtime::Builder::new_current_thread().build().map_err(|e| e.to_string())?;
    let mut renderer = runtime
        .block_on(<iced::Renderer as Headless>::new(ONEST, Pixels(13.0), None))
        .ok_or("there is no graphics processor to draw with")?;
    let mut ui = UserInterface::build(page::window(&model), model.size, Cache::new(), &mut renderer);
    let cursor = mouse::Cursor::Available(iced::Point::new(width / 2.0 + 100.0, height / 2.0));
    crate::ui::pace::set_paced(paced);
    let start = std::time::Instant::now();
    let mut offsets = Vec::new();
    // The frames asked for, then a quarter of a second more for what is still to go.
    for (n, frame) in frames.iter().map(Vec::as_slice).chain(std::iter::repeat_n(&[][..], 30)).enumerate() {
        let mut events: Vec<Event> = frame
            .iter()
            .map(|down| {
                Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -down },
                })
            })
            .collect();
        let at = start + std::time::Duration::from_secs_f64(n as f64 / 120.0);
        events.push(Event::Window(window::Event::RedrawRequested(at)));
        let _ = ui.update(&events, cursor, &mut renderer, &mut clipboard::Null, &mut Vec::new());
        let mut offset = Offset(list, None);
        ui.operate(&renderer, &mut offset);
        offsets.push(offset.1.ok_or("the list is not on the page")?);
    }
    crate::ui::pace::set_paced(true);
    let mut moved: Vec<f32> =
        std::iter::once(offsets[0]).chain(offsets.windows(2).map(|w| w[1] - w[0])).collect();
    while moved.last() == Some(&0.0) {
        moved.pop();
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::{Wish, draw, scroll_replay};

    /// The card of an open group with 300 servers is over 8,192 pixels high, the most the graphics driver
    /// takes as one area: drawn whole, it ended the program.
    #[test]
    fn a_card_taller_than_the_driver_allows_is_drawn() {
        let wish = Wish {
            state: "groups-long",
            dark: true,
            language: "en-US",
            width: 1180.0,
            height: 760.0,
            clock: 150.0,
            scrolled: 3000.0,
            lens: None,
            pointer: None,
            pressed: false,
            frames: 60,
            scale: 2.0,
        };
        if let Err(e) = draw(&wish) {
            eprintln!("skipped: {e}");
        }
    }

    /// A trackpad's events come out of step with the frames: two in one frame, none in the next.
    #[test]
    fn a_swipe_moves_the_list_in_every_frame() {
        let frames: Vec<Vec<f32>> =
            (0..16).map(|n| if n % 2 == 0 { vec![20.0, 20.0] } else { vec![] }).collect();
        let moved = match scroll_replay("settings", crate::page::SETTINGS_LIST, &frames, true) {
            Ok(moved) => moved,
            Err(e) => return eprintln!("skipped: {e}"),
        };
        assert_eq!(moved.iter().sum::<f32>(), 320.0, "{moved:?}");
        assert!(moved.iter().all(|&step| step > 0.0), "a frame mid-swipe did not move: {moved:?}");
    }
}
