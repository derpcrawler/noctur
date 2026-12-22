//! The library's tests that need more than one module. They run without a window and change nothing on
//! the computer: data folders and sockets are temporary and outside commands go to a recorder.

#[cfg(unix)]
mod api;
#[cfg(target_os = "macos")]
mod config;
#[cfg(target_os = "macos")]
mod connection;
#[cfg(target_os = "macos")]
mod downloads;
#[cfg(unix)]
mod fake;
#[cfg(unix)]
mod http;
#[cfg(unix)]
mod lifecycle;
#[cfg(unix)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod mac;
#[cfg(unix)]
mod profiles;
#[cfg(target_os = "macos")]
mod real_core;
#[cfg(unix)]
mod server;
#[cfg(target_os = "macos")]
mod system;
