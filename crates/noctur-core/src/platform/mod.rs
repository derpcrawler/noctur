//! What differs between macOS and Windows, and what the library asks the system.

pub mod autostart;
pub mod elevate;
#[cfg(windows)]
pub mod environment;
pub mod instance;
pub mod network;
pub mod protected;
pub mod relaunch;
pub mod tun_rights;
pub mod windows;
