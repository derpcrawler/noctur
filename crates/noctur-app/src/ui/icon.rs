//! Line icons (Lucide), drawn in one colour, and pictures.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::svg::{Handle, Renderer as _, Svg};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse};
use iced::{Color, Event, Length, Radians, Rectangle, Size, Theme, window};

use super::Element;

type Renderer = iced::Renderer;

macro_rules! icons {
    ($($name:ident = $file:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon {
            $($name,)*
        }

        static HANDLES: LazyLock<Vec<Handle>> = LazyLock::new(|| {
            vec![$(Handle::from_memory(include_bytes!(concat!("../../assets/icons/", $file, ".svg")).as_slice()),)*]
        });
    };
}

icons! {
    House = "house",
    Layers = "layers",
    File = "file-text",
    Arrows = "arrow-left-right",
    Waypoints = "waypoints",
    Scroll = "scroll-text",
    Gear = "settings",
    Route = "route",
    Globe = "globe",
    Refresh = "refresh-ccw",
    Wifi = "wifi",
    UpDown = "arrow-down-up",
    ChevronDown = "chevron-down",
    Check = "check",
    Pointer = "mouse-pointer-click",
    Zap = "zap",
    Shield = "shield",
    Scale = "scale",
    WifiOff = "wifi-off",
    Calendar = "calendar-clock",
    Card = "credit-card",
    Spinner = "loader",
    Close = "x",
    Plus = "plus",
    CirclePlus = "circle-plus",
    More = "ellipsis-vertical",
    Pencil = "pencil",
    Headset = "headset",
    External = "external-link",
    Folder = "folder-open",
    Trash = "trash-2",
    Paste = "clipboard-paste",
    FileUp = "file-up",
    FilePlus = "file-plus-corner",
    FileDown = "file-down",
    ChevronUp = "chevron-up",
    Alert = "circle-alert",
    Gauge = "gauge",
    Search = "search",
    Locate = "locate-fixed",
    Expand = "chevrons-up-down",
    Collapse = "chevrons-down-up",
    Sliders = "sliders-horizontal",
    Failed = "circle-x",
    Pin = "map-pin",
    Straight = "chevrons-right",
    Github = "github",
    Help = "message-circle-question-mark",
    Back = "chevron-left",
    ArrowLeft = "arrow-left",
    ChevronRight = "chevron-right",
    Pause = "pause",
    Play = "play",
    Table = "table-2",
    List = "table-of-contents",
    Ascending = "arrow-down-narrow-wide",
    Descending = "arrow-down-wide-narrow",
    Copy = "copy",
    AppWindow = "app-window",
    Unplug = "unplug",
    History = "history",
    SearchX = "search-x",
    Database = "database",
    FileEdit = "file-pen-line",
    ListTree = "list-tree",
    Code = "code",
    ToStart = "arrow-up-to-line",
    ToEnd = "arrow-down-to-line",
    Restore = "undo-2",
    // Windows's caption buttons.
    Minimize = "caption-minimize",
    Maximize = "caption-maximize",
    Unmaximize = "caption-restore",
    CloseWindow = "caption-close",
}

pub struct Picture {
    icon: Icon,
    size: f32,
    color: Option<Color>,
    /// One turn in this time; None stands still.
    turn: Option<Duration>,
}

/// An icon in the colour of the text around it.
pub fn icon(icon: Icon, size: f32) -> Picture {
    Picture { icon, size, color: None, turn: None }
}

impl Picture {
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Turns while `busy`.
    pub fn spinning(mut self, busy: bool) -> Self {
        self.turn = busy.then_some(Duration::from_millis(900));
        self
    }
}

struct Turning {
    since: Instant,
    now: Instant,
}

impl<Message> Widget<Message, Theme, Renderer> for Picture {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Turning>()
    }

    fn state(&self) -> tree::State {
        let now = Instant::now();
        tree::State::new(Turning { since: now, now })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size), Length::Fixed(self.size))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.size, self.size)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let turning = tree.state.downcast_mut::<Turning>();
            turning.now = *now;
            if self.turn.is_some() {
                shell.request_redraw_at(*now + Duration::from_millis(33));
            } else {
                turning.since = *now;
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let turning = tree.state.downcast_ref::<Turning>();
        let turns = self.turn.map_or(0.0, |turn| {
            turning.now.saturating_duration_since(turning.since).as_secs_f32() / turn.as_secs_f32()
        });
        let color = self.color.unwrap_or(style.text_color);
        // iced tints an icon with the colour's hue only, so its alpha goes in as the opacity.
        let svg = Svg::new(HANDLES[self.icon as usize].clone())
            .color(Color { a: 1.0, ..color })
            .opacity(color.a)
            .rotation(Radians(turns.fract() * std::f32::consts::TAU));
        renderer.draw_svg(svg, layout.bounds(), *viewport);
    }
}

impl<'a, Message: 'a> From<Picture> for Element<'a, Message> {
    fn from(picture: Picture) -> Self {
        Element::new(picture)
    }
}
