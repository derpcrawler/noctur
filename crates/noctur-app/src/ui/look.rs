//! The colours of a skin in dark or light, with the values of Noctur 1.5 (its palettes.ts, eclipse-skin.css
//! and glass code).

use iced::{Color, Shadow, Vector};

pub const fn rgb(value: u32) -> Color {
    rgba(value, 1.0)
}

pub const fn rgba(value: u32, a: f32) -> Color {
    Color {
        r: ((value >> 16) & 0xff) as f32 / 255.0,
        g: ((value >> 8) & 0xff) as f32 / 255.0,
        b: (value & 0xff) as f32 / 255.0,
        a,
    }
}

/// `color` with another opacity.
pub const fn alpha(color: Color, a: f32) -> Color {
    Color { a, ..color }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub dark: bool,
    /// The colours of the moving background.
    pub mesh: [Color; 6],
    pub fg: Color,
    /// The grey of secondary text, and a fainter one.
    pub fg2: Color,
    pub fg3: Color,
    pub accent: Color,
    /// Between the accent and the text colour: the upload in the graph.
    pub accent_text: Color,
    /// Connected: the dot and the sidebar's switch.
    pub on: Color,
    pub dot_on: Color,
    /// Delays.
    pub good: Color,
    pub slow: Color,
    pub bad: Color,
    /// Red words on glass: a Timeout, a button that ends something. Lighter than `bad` in the dark
    /// theme, where the bright background behind the glass washed `bad` out.
    pub bad_text: Color,
    pub line: Color,
    pub line_strong: Color,
    /// Text that stands on the moving background itself.
    pub loose: Color,
    pub loose_strong: Color,

    pub card: Pane,
    pub sidebar: Pane,
    /// The recess behind a segmented control or a bar.
    pub groove: Color,
    pub bar_groove: Color,
    pub bar: [Color; 2],
    pub field: Color,
    /// The chosen segment, the chosen row of a menu, a button.
    pub segment: Pill,
    pub row: Pill,
    pub button: Pill,
    pub danger: Pill,
    /// 1.5.5's shaded primary pill, its shades from its top to its bottom, drawn where the button goes
    /// without its lens (Liquid Glass off, reduced motion). Only Eclipse light has one; the other looks draw
    /// the plain glass pill in `primary_glass` there.
    pub primary: Option<[Color; 4]>,
    /// Words and signs on the accent, such as a count's badge.
    pub primary_fg: Color,
    /// The colour of the primary button's glass lens, and of its label.
    pub primary_glass: Color,
    pub primary_label: Color,
    pub primary_shadow: Color,
    pub knob_shadow: Shadow,
    pub track_off: Color,
    /// A switch's track when on, where the accent is asked for (1.5.5's values.ts, SWITCH_ON).
    pub switch_on: Color,
    pub menu: Color,
    pub menu_shadow: Shadow,
}

/// Glass that shows the moving background through it: how it changes the colours behind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pane {
    /// The alpha is the tint's amount.
    pub tint: Color,
    pub saturation: f32,
    pub shadow: Color,
}

/// Glass on top of a card, the sidebar or the background: a tint with a lit rim.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pill {
    pub tint: Color,
    pub shadow: Color,
    /// How bright the rim is, 1 for a button.
    pub rim: f32,
}

const BLACK: Color = Color::BLACK;
const WHITE: Color = Color::WHITE;

pub const DARK: Look = Look {
    dark: true,
    mesh: [rgb(0x0b0b0e), rgb(0x121318), rgb(0x2c385c), rgb(0x647cc4), rgb(0x101115), rgb(0x0b0b0e)],
    fg: rgb(0xededed),
    // Light enough for the brightest blue that passes under a card.
    fg2: rgb(0xd6d7dd),
    fg3: rgb(0x9d9ea6),
    accent: rgb(0x8fa8ff),
    accent_text: rgb(0xbecbf6),
    on: rgb(0x4cc38a),
    dot_on: rgb(0x4cc38a),
    good: rgb(0x4ade80),
    slow: rgb(0xfbbf24),
    bad: rgb(0xf87171),
    bad_text: rgb(0xfca5a5),
    line: rgba(0xededed, 0.08),
    line_strong: rgba(0xededed, 0.14),
    loose: rgb(0xececee),
    loose_strong: WHITE,
    card: Pane { tint: rgba(0x30333e, 0.5), saturation: 1.8, shadow: alpha(BLACK, 0.22) },
    sidebar: Pane { tint: rgba(0x232325, 0.4), saturation: 1.3, shadow: Color::TRANSPARENT },
    groove: alpha(BLACK, 0.28),
    bar_groove: alpha(BLACK, 0.28),
    bar: [rgb(0x6f84c9), rgb(0xa9bcff)],
    field: rgba(0x060810, 0.36),
    segment: Pill { tint: rgba(0x7c7f8a, 0.24), shadow: alpha(BLACK, 0.3), rim: 1.0 },
    row: Pill { tint: rgba(0x646772, 0.24), shadow: alpha(BLACK, 0.2), rim: 0.85 },
    button: Pill { tint: rgba(0x30333e, 0.22), shadow: alpha(BLACK, 0.35), rim: 0.8 },
    danger: Pill { tint: rgb(0xb3262b), shadow: alpha(BLACK, 0.35), rim: 0.8 },
    primary: None,
    primary_fg: rgb(0x181a21),
    // A step brighter than light's accent, so it stands out on the dark page.
    primary_glass: rgb(0x4a64c8),
    primary_label: WHITE,
    primary_shadow: alpha(BLACK, 0.34),
    knob_shadow: shadow(alpha(BLACK, 0.25), 1.0, 3.0),
    track_off: rgba(0x060810, 0.38),
    switch_on: rgb(0x5b76f7),
    menu: rgb(0x1d1e22),
    menu_shadow: shadow(alpha(BLACK, 0.52), 16.0, 42.0),
};

/// Dark without the bright blue behind it, for Void and Plain: clearer cards and a quieter grey.
const DARK_CALM: Look =
    Look { fg2: rgb(0xb9bac1), card: Pane { tint: rgba(0x30333e, 0.34), ..DARK.card }, ..DARK };

pub const LIGHT: Look = Look {
    dark: false,
    mesh: [rgb(0xeef1f8), rgb(0xa3b7ee), rgb(0xbba9ee), rgb(0xf4f6fb), rgb(0xd9e2f6), rgb(0xe8ebf5)],
    fg: rgb(0x171717),
    fg2: rgb(0x525252),
    fg3: rgb(0x737373),
    accent: rgb(0x3f5bb8),
    accent_text: rgb(0x2b3967),
    on: rgb(0x4cc38a),
    dot_on: rgb(0x16a34a),
    good: rgb(0x087030),
    slow: rgb(0xb45309),
    bad: rgb(0xb91c1c),
    bad_text: rgb(0xb91c1c),
    line: rgba(0x171717, 0.08),
    line_strong: rgba(0x171717, 0.14),
    loose: rgb(0x525252),
    loose_strong: rgb(0x171717),
    card: Pane { tint: alpha(WHITE, 0.3), saturation: 1.6, shadow: rgba(0x2d3755, 0.08) },
    sidebar: Pane { tint: alpha(WHITE, 0.45), saturation: 1.0, shadow: Color::TRANSPARENT },
    groove: rgba(0x232d4e, 0.06),
    bar_groove: alpha(WHITE, 0.5),
    bar: [rgb(0x3f5bb8), rgb(0x738bda)],
    field: alpha(WHITE, 0.55),
    segment: Pill { tint: alpha(WHITE, 0.8), shadow: rgba(0x1e243a, 0.16), rim: 1.0 },
    row: Pill { tint: alpha(WHITE, 0.8), shadow: rgba(0x1e243a, 0.14), rim: 1.0 },
    button: Pill { tint: alpha(WHITE, 0.8), shadow: rgba(0x1e243a, 0.2), rim: 1.0 },
    danger: Pill { tint: rgb(0xb91c1c), shadow: rgba(0x1e243a, 0.2), rim: 0.3 },
    primary: Some([rgb(0x344ca1), rgb(0x3750a7), rgb(0x3a54ae), rgb(0x3e59b5)]),
    primary_fg: WHITE,
    primary_glass: rgb(0x3f5bb8),
    primary_label: WHITE,
    primary_shadow: rgba(0x232a42, 0.24),
    knob_shadow: shadow(rgba(0x232d4e, 0.22), 1.0, 3.0),
    track_off: rgba(0x232d4e, 0.07),
    switch_on: rgb(0x5a78e0),
    menu: rgb(0xfbfbfd),
    menu_shadow: shadow(rgba(0x232a42, 0.22), 16.0, 38.0),
};

const fn shadow(color: Color, down: f32, blur: f32) -> Shadow {
    Shadow { color, offset: Vector { x: 0.0, y: down }, blur_radius: blur }
}

/// 1.5's second skin: the same glass in greys, with a white or black accent (palettes.ts).
pub const VOID_DARK: Look = Look {
    mesh: [rgb(0x0e0e0f), rgb(0x2a2a2c), rgb(0x3b3b3d), rgb(0x161617), rgb(0x313133), rgb(0x0b0b0c)],
    fg2: rgb(0xa1a1a6),
    fg3: rgb(0x85858b),
    accent: rgb(0xe5e5e5),
    accent_text: rgb(0xd4d4d4),
    bar: [rgb(0xa1a1a6), rgb(0xe5e5e5)],
    // The primary button is glass in the skin's accent, as in light.
    primary_glass: rgb(0xe5e5e5),
    primary_label: rgb(0x181a21),
    ..DARK_CALM
};

pub const VOID_LIGHT: Look = Look {
    mesh: [rgb(0xf2f2f3), rgb(0xd8d8da), rgb(0xe4e4e6), rgb(0xfafafa), rgb(0xdddddf), rgb(0xececed)],
    accent: rgb(0x262626),
    accent_text: rgb(0x404040),
    bar: [rgb(0x525252), rgb(0x262626)],
    primary_glass: rgb(0x262626),
    // Eclipse light's shaded pill is indigo; Void's own primary is the plain pill in its accent.
    primary: None,
    ..LIGHT
};

/// Plain: a skin's colours on its flat page colour. With one colour everywhere the background and the
/// glass that is computed from it come out flat.
const fn plain(look: Look, page: Color) -> Look {
    Look { mesh: [page; 6], ..look }
}

const PAGE_DARK: Color = rgb(0x141415);
const PAGE_LIGHT: Color = rgb(0xfafafa);
static PLAIN: [Look; 4] = [
    plain(DARK_CALM, PAGE_DARK),
    plain(LIGHT, PAGE_LIGHT),
    plain(VOID_DARK, PAGE_DARK),
    plain(VOID_LIGHT, PAGE_LIGHT),
];

/// The skins of 1.5's Appearance settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skin {
    Eclipse,
    Void,
}

impl Look {
    pub const fn of(dark: bool) -> &'static Look {
        Look::skin(dark, Skin::Eclipse, false)
    }

    /// A skin, moving or plain.
    pub const fn skin(dark: bool, skin: Skin, flat: bool) -> &'static Look {
        match (skin, dark, flat) {
            (Skin::Eclipse, true, false) => &DARK,
            (Skin::Eclipse, false, false) => &LIGHT,
            (Skin::Void, true, false) => &VOID_DARK,
            (Skin::Void, false, false) => &VOID_LIGHT,
            (Skin::Eclipse, true, true) => &PLAIN[0],
            (Skin::Eclipse, false, true) => &PLAIN[1],
            (Skin::Void, true, true) => &PLAIN[2],
            (Skin::Void, false, true) => &PLAIN[3],
        }
    }

    /// Whether the background is one colour, so that nothing has to move.
    pub fn flat(&self) -> bool {
        self.mesh.iter().all(|color| *color == self.mesh[0])
    }

    /// The text colour at a low opacity, as a surface under the pointer has it.
    pub const fn wash(&self, a: f32) -> Color {
        alpha(self.fg, a)
    }
}
