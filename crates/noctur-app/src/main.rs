// A windowed program on Windows: as a console program it opens a terminal window of its own.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> iced::Result {
    noctur_app::run()
}
