//! Noctur's window and menu bar item, drawn with iced over the library noctur-core.

mod addresses;
mod app;
mod apps;
mod connections;
#[cfg(not(feature = "release"))]
mod development;
mod drafts;
mod editor;
mod format;
mod frame_log;
mod lang;
#[cfg(target_os = "linux")]
mod linux;
mod logs;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod mac_windows;
mod menu_bar;
mod menus;
mod message;
mod model;
mod page;
mod picture;
mod pictures;
mod place;
#[cfg_attr(not(feature = "release"), allow(dead_code))]
mod release;
mod resources;
mod rule_list;
mod sample;
mod schema;
mod shortcuts;
mod system;
mod this_build;
mod ui;
mod window_log;
#[cfg(windows)]
mod windows;

pub use app::run;
#[doc(hidden)]
pub use page::SETTINGS_LIST;
pub use picture::{Wish, draw, scroll_replay};
#[doc(hidden)]
pub use system::open_file;

/// The library's options of this build (development or packaged), for the Windows test program
/// (`examples/windows_paths.rs`).
#[doc(hidden)]
pub fn build_options() -> noctur_core::Options {
    this_build::options()
}
