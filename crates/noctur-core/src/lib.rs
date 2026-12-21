//! The logic of Noctur without an interface.

mod actions;
pub mod address;
pub mod api;
pub mod cache;
pub mod config;
pub mod connection;
pub mod core;
pub mod deep_link;
pub mod error;
pub mod event;
pub mod files;
mod github;
pub mod http;
pub mod limits;
pub mod noctur;
pub mod paths;
pub mod platform;
pub mod profile;
mod resume;
pub mod run;
pub mod settings;
mod shutdown;
pub mod sysproxy;
mod task;
pub mod update;
pub mod yaml;

pub use error::Error;
pub use event::Event;
pub use noctur::{Noctur, Options};
