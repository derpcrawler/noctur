//! One line of text, or several with `wrapped`. What iced's own text does not do:
//!
//! - Each part is drawn in a font that has it. iced picks a substitute by itself when the font lacks a
//!   sign, and takes a black and white one for some emoji and two different ones within a Chinese word.
//! - A line that is too long ends in "…".
//! - Digits of one width, for numbers that change in place.
//! - A soft dark shadow under the letters, for text on the moving background.

use std::borrow::Cow;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::text::{self, Paragraph as _, Renderer as _, Span};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Widget, mouse};
use iced::font::{Family, Weight};
use iced::{Color, Font, Length, Pixels, Point, Rectangle, Size, Theme, alignment};
use unicode_segmentation::UnicodeSegmentation;

use super::Element;

type Renderer = iced::Renderer;
type Paragraph = <Renderer as text::Renderer>::Paragraph;

/// 1.5's emoji font, built into the program where the system may have none, or none with flags: Windows draws
/// a flag as two letters.
#[cfg(not(target_os = "macos"))]
const TWEMOJI: &str = "Twemoji Mozilla";
#[cfg(target_os = "macos")]
const FAMILIES: [&str; 3] = ["Apple Color Emoji", "Apple Color Emoji", "PingFang SC"];
#[cfg(windows)]
const FAMILIES: [&str; 3] = ["Segoe UI Emoji", TWEMOJI, "Microsoft YaHei UI"];
#[cfg(target_os = "linux")]
const FAMILIES: [&str; 3] = [TWEMOJI, TWEMOJI, "Noto Sans CJK SC"];
const EMOJI: &str = FAMILIES[0];
const FLAGS: &str = FAMILIES[1];
const CHINESE: &str = FAMILIES[2];

/// The font files built into the program.
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../../assets/fonts/onest-400.ttf"),
    include_bytes!("../../assets/fonts/onest-500.ttf"),
    include_bytes!("../../assets/fonts/onest-600.ttf"),
    include_bytes!("../../assets/fonts/onest-700.ttf"),
    include_bytes!("../../assets/fonts/onest-fixed-400.ttf"),
    include_bytes!("../../assets/fonts/onest-fixed-500.ttf"),
    include_bytes!("../../assets/fonts/jetbrains-mono-400.ttf"),
    include_bytes!("../../assets/fonts/jetbrains-mono-500.ttf"),
    #[cfg(not(target_os = "macos"))]
    include_bytes!("../../assets/fonts/twemoji.ttf"),
];

pub const ONEST: Font = font(Face::Text.name(), Weight::Normal);
/// Addresses and files.
pub const MONO: Font = font(Face::Mono.name(), Weight::Normal);

const fn font(name: &'static str, weight: Weight) -> Font {
    Font { family: Family::Name(name), weight, ..Font::DEFAULT }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Text,
    /// Digits of one width.
    Fixed,
    /// Addresses.
    Mono,
}

impl Face {
    const fn name(self) -> &'static str {
        match self {
            Face::Text => "Noctur Text",
            Face::Fixed => "Noctur Fixed",
            Face::Mono => "Noctur Mono",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Piece<'a> {
    text: Cow<'a, str>,
    weight: Weight,
    color: Option<Color>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Label<'a> {
    pieces: Vec<Piece<'a>>,
    face: Face,
    size: f32,
    line: f32,
    color: Option<Color>,
    width: Length,
    align: text::Alignment,
    wrapped: bool,
    shadowed: bool,
    underlined: bool,
}

/// Text of 13 px in lines of 19.5 px, the size of the interface.
pub fn label<'a>(text: impl Into<Cow<'a, str>>) -> Label<'a> {
    Label {
        pieces: vec![Piece { text: text.into(), weight: Weight::Normal, color: None }],
        face: Face::Text,
        size: 13.0,
        line: 19.5,
        color: None,
        width: Length::Shrink,
        align: text::Alignment::Left,
        wrapped: false,
        shadowed: false,
        underlined: false,
    }
}

impl<'a> Label<'a> {
    /// The font size and the line's height.
    pub fn size(mut self, size: f32, line: f32) -> Self {
        self.size = size;
        self.line = line;
        self
    }

    pub fn weight(mut self, weight: Weight) -> Self {
        for piece in &mut self.pieces {
            piece.weight = weight;
        }
        self
    }

    pub fn medium(self) -> Self {
        self.weight(Weight::Medium)
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn face(mut self, face: Face) -> Self {
        self.face = face;
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn align(mut self, align: text::Alignment) -> Self {
        self.align = align;
        self
    }

    /// Continues the line in another weight and colour.
    pub fn then(mut self, text: impl Into<Cow<'a, str>>, weight: Weight, color: Color) -> Self {
        self.pieces.push(Piece { text: text.into(), weight, color: Some(color) });
        self
    }

    /// Several lines, broken between words, and within a word that is longer than a line.
    pub fn wrapped(mut self) -> Self {
        self.wrapped = true;
        self
    }

    pub fn shadowed(mut self, shadowed: bool) -> Self {
        self.shadowed = shadowed;
        self
    }

    pub fn underlined(mut self) -> Self {
        self.underlined = true;
        self
    }

    /// The text as one paragraph, cut after `keep` characters with an ellipsis.
    fn paragraph(&self, bounds: Size, keep: Option<usize>) -> Paragraph {
        let mut left = keep.unwrap_or(usize::MAX);
        let mut spans: Vec<Span<'_, (), Font>> = Vec::new();
        for piece in &self.pieces {
            let shown = match piece.text.grapheme_indices(true).nth(left) {
                Some((end, _)) => &piece.text[..end],
                None => piece.text.as_ref(),
            };
            left -= left.min(shown.graphemes(true).count());
            let mut rest = shown;
            for (script, part) in runs(shown) {
                rest = &rest[part.len()..];
                let mut span = Span::new(part).font(script.font(self.face, piece.weight));
                span.color = piece.color;
                spans.push(span);
                // A letter right after an emoji stands closer to it than elsewhere on the system. A space in
                // the text is gap enough.
                if script == Script::Emoji && rest.chars().next().is_some_and(|next| !next.is_whitespace()) {
                    spans.push(Span::new("\u{2009}\u{2009}").font(ONEST));
                }
            }
            if left == 0 && keep.is_some() {
                let mut end = Span::new("…").font(font(self.face.name(), piece.weight));
                end.color = piece.color;
                spans.push(end);
                break;
            }
        }
        Paragraph::with_spans(text::Text {
            content: spans.as_slice(),
            bounds,
            size: Pixels(self.size),
            line_height: text::LineHeight::Absolute(Pixels(self.line)),
            font: font(self.face.name(), Weight::Normal),
            align_x: self.align,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: if self.wrapped { text::Wrapping::WordOrGlyph } else { text::Wrapping::None },
        })
    }

    /// The paragraph that fits into `width`.
    fn fitted(&self, width: f32) -> Paragraph {
        if self.wrapped {
            return self.paragraph(Size::new(width, f32::INFINITY), None);
        }
        let free = Size::new(f32::INFINITY, self.line);
        let whole = self.paragraph(free, None);
        if whole.min_width() <= width + 0.5 {
            return whole;
        }
        let all: usize = self.pieces.iter().map(|piece| piece.text.graphemes(true).count()).sum();
        let (mut fits, mut too_long) = (0, all);
        while too_long - fits > 1 {
            let middle = usize::midpoint(fits, too_long);
            if self.paragraph(free, Some(middle)).min_width() <= width {
                fits = middle;
            } else {
                too_long = middle;
            }
        }
        self.paragraph(free, Some(fits))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Plain,
    Emoji,
    /// Two regional letters that stand for a country.
    Flag,
    Chinese,
}

impl Script {
    fn font(self, face: Face, weight: Weight) -> Font {
        match self {
            Script::Plain => font(face.name(), weight),
            Script::Emoji => font(EMOJI, Weight::Normal),
            Script::Flag => font(FLAGS, Weight::Normal),
            // Its boldest weight is the semibold one.
            Script::Chinese if weight == Weight::Bold => font(CHINESE, Weight::Semibold),
            Script::Chinese => font(CHINESE, weight),
        }
    }

    fn of(grapheme: &str) -> Self {
        let first = grapheme.chars().next().map_or(0, u32::from);
        if (0x1f1e6..=0x1f1ff).contains(&first) {
            return Script::Flag;
        }
        // A sign that can be both is an emoji when a variation selector asks for it.
        if grapheme.contains('\u{fe0f}') || is_emoji(first) {
            Script::Emoji
        } else if matches!(
            first,
            0x2e80..=0x303f | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x323af
        ) {
            Script::Chinese
        } else {
            Script::Plain
        }
    }
}

/// Characters that are emoji without a variation selector (Unicode's Emoji_Presentation).
fn is_emoji(c: u32) -> bool {
    matches!(
        c,
        0x1f000..=0x1faff
            | 0x231a..=0x231b
            | 0x23e9..=0x23ec
            | 0x23f0
            | 0x23f3
            | 0x25fd..=0x25fe
            | 0x2614..=0x2615
            | 0x2648..=0x2653
            | 0x267f
            | 0x2693
            | 0x26a1
            | 0x26aa..=0x26ab
            | 0x26bd..=0x26be
            | 0x26c4..=0x26c5
            | 0x26ce
            | 0x26d4
            | 0x26ea
            | 0x26f2..=0x26f3
            | 0x26f5
            | 0x26fa
            | 0x26fd
            | 0x2705
            | 0x270a..=0x270b
            | 0x2728
            | 0x274c
            | 0x274e
            | 0x2753..=0x2755
            | 0x2757
            | 0x2795..=0x2797
            | 0x27b0
            | 0x27bf
            | 0x2b1b..=0x2b1c
            | 0x2b50
            | 0x2b55
    )
}

/// Splits a text into parts of one script each.
fn runs(text: &str) -> Vec<(Script, &str)> {
    let mut runs: Vec<(Script, &str)> = Vec::new();
    let mut start = 0;
    let mut current = None;
    for (at, grapheme) in text.grapheme_indices(true) {
        let script = Script::of(grapheme);
        if current.is_some_and(|current| current != script) {
            runs.extend(current.map(|current| (current, &text[start..at])));
            start = at;
        }
        current = Some(script);
    }
    runs.extend(current.map(|current| (current, &text[start..])));
    runs
}

/// The paragraph of the last layout, and what it was made from.
#[derive(Default)]
struct Shaped {
    from: Option<(Label<'static>, f32)>,
    paragraph: Paragraph,
    /// The same in the colour of the shadow.
    shadow: Option<Paragraph>,
}

const SHADOW: Color = Color { a: 0.18, ..Color::BLACK };

impl Label<'_> {
    fn to_static(&self) -> Label<'static> {
        let pieces = self.pieces.iter().map(|piece| Piece {
            text: Cow::Owned(piece.text.clone().into_owned()),
            weight: piece.weight,
            color: piece.color,
        });
        Label { pieces: pieces.collect(), ..*self }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Label<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Shaped>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Shaped::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let shaped = tree.state.downcast_mut::<Shaped>();
        let width = limits.width(self.width).max().width;
        let same = |(label, at): &(Label<'static>, f32)| label == self && *at == width;
        if !shaped.from.as_ref().is_some_and(same) {
            shaped.paragraph = self.fitted(width);
            shaped.shadow = self.shadowed.then(|| self.recolored(SHADOW).fitted(width));
            shaped.from = Some((self.to_static(), width));
        }
        let text = shaped.paragraph.min_bounds();
        // A line keeps its height without any text.
        let height = if self.wrapped { text.height } else { self.line };
        layout::atomic(
            &limits.width(self.width),
            if self.width == Length::Shrink { Length::Fixed(text.width.ceil()) } else { self.width },
            Length::Fixed(height),
        )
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
        let bounds = layout.bounds();
        let Some(clip) = bounds.expand(4.0).intersection(viewport) else { return };
        let Shaped { paragraph, shadow, .. } = tree.state.downcast_ref::<Shaped>();
        let free = bounds.width - paragraph.min_width();
        let x = match self.align {
            text::Alignment::Center => bounds.x + free / 2.0,
            text::Alignment::Right => bounds.x + free,
            _ => bounds.x,
        };
        let at = Point::new(x, bounds.y);
        if let Some(shadow) = shadow {
            // Two copies a little below the letters darken the background under them.
            for (dx, dy) in [(0.0, 0.8), (0.0, 1.6)] {
                renderer.fill_paragraph(shadow, Point::new(at.x + dx, at.y + dy), SHADOW, clip);
            }
        }
        let color = self.color.unwrap_or(style.text_color);
        renderer.fill_paragraph(paragraph, at, color, clip);
        // iced draws a span's underline only in its own rich text widget, so it is drawn here: a line of
        // one pixel just under the letters of the first line.
        if self.underlined {
            let y = (at.y + (self.line + self.size) / 2.0).round();
            let line = Rectangle { x: at.x, y, width: paragraph.min_width(), height: 1.0 };
            renderer::Renderer::fill_quad(
                renderer,
                renderer::Quad { bounds: line, ..Default::default() },
                color,
            );
        }
    }
}

impl Label<'_> {
    fn recolored(&self, color: Color) -> Label<'static> {
        let mut label = self.to_static();
        for piece in &mut label.pieces {
            piece.color = Some(color);
        }
        label
    }
}

impl<'a, Message: 'a> From<Label<'a>> for Element<'a, Message> {
    fn from(label: Label<'a>) -> Self {
        Element::new(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against ⚡ drawn without colour, a flag torn into its two letters or drawn with the letters
    // Windows's emoji font has for it, and the typed "#" or a digit taken for an emoji.
    #[test]
    fn each_part_gets_the_font_that_has_it() {
        let parts = runs("⚡️ Fastest: 🇩🇪 Берлин 节点选择，#1 ↓");
        let expected = [
            (Script::Emoji, "⚡️"),
            (Script::Plain, " Fastest: "),
            (Script::Flag, "🇩🇪"),
            (Script::Plain, " Берлин "),
            (Script::Chinese, "节点选择，"),
            (Script::Plain, "#1 ↓"),
        ];
        assert_eq!(parts, expected);
        assert_eq!(runs("⚡"), [(Script::Emoji, "⚡")]);
        assert_eq!(runs(""), []);
    }

    // Guards against a name with a space after its emoji drawn as if it had two, and a letter that touches
    // the emoji before it.
    #[test]
    fn an_emoji_gets_a_gap_only_without_a_space() {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        FONTS.iter().for_each(|file| fonts.load_font(Cow::Borrowed(file)));
        drop(fonts);
        let width = |text: &'static str| label(text).size(100.0, 150.0).fitted(9000.0).min_width();
        let added = |after: &'static str, whole: &'static str| width(whole) - width("🌿") - width(after);
        assert!(added(" Oracle", "🌿 Oracle").abs() < 1.0, "{}", added(" Oracle", "🌿 Oracle"));
        assert!(added("Oracle", "🌿Oracle") > 15.0, "{}", added("Oracle", "🌿Oracle"));
    }

    // Guards against a long name that runs over the delay beside it, and one cut in the middle of a flag.
    #[test]
    fn a_long_line_ends_in_an_ellipsis() {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        FONTS.iter().for_each(|file| fonts.load_font(Cow::Borrowed(file)));
        drop(fonts);
        let name = label("Paris with a long name").medium();
        let whole = name.fitted(1000.0).min_width();
        let cut = name.fitted(whole / 2.0).min_width();
        assert!(cut <= whole / 2.0 && cut > whole / 3.0, "{cut} of {whole}");
    }

    // Guards against the end of a server's long name running off the question that asks whether to trust it.
    #[test]
    fn a_word_longer_than_the_line_goes_on_below() {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        FONTS.iter().for_each(|file| fonts.load_font(Cow::Borrowed(file)));
        drop(fonts);
        let server = label(format!("Server: panel.{}.example", "a".repeat(200))).wrapped().fitted(376.0);
        assert!(server.min_width() <= 376.0, "{}", server.min_width());
    }
}
