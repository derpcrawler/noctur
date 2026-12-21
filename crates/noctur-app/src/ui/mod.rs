//! What the pages are made of: the colours, the glass, the text and the controls.

pub mod choice;
pub mod frost;
pub mod glass;
pub mod graph;
pub mod highlight;
pub mod icon;
pub mod look;
pub mod motion;
pub mod pace;
pub mod press;
pub mod reorder;
pub mod switch;
pub mod text;

pub type Element<'a, Message> = iced::Element<'a, Message, iced::Theme, iced::Renderer>;
