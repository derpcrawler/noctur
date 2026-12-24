//! The mihomo process: starting, watching and stopping it.

mod download;
mod install;
mod launch;
pub(crate) mod leftover;
pub mod log;
mod process;
pub(crate) mod providers;
mod search;
pub(crate) mod supervisor;
pub(crate) mod tun_check;

pub(crate) use tun_check::core_error;

pub use download::{CoreRelease, CoreVersions};
pub use process::Priority;
