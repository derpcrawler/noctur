//! The config the core runs with, built from the profile and the settings.

mod clean;
mod generate;
mod ipv6;
pub mod ports;
pub mod rules;
mod tun_dns;

pub use clean::address_range;
pub use generate::{
    Generated, LogLevel, Sources, generate, is_local_address, keep_providers_apart, main_group,
};
