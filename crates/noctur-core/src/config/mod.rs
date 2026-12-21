//! The config the core runs with, built from the profile and the settings.

mod clean;
mod generate;
mod ipv6;
pub mod ports;
pub mod rules;
mod tun_dns;

pub use generate::{Generated, LogLevel, Sources, generate, keep_providers_off_the_config, main_group};
