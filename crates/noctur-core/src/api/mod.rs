//! The core's API, over its socket.

mod client;
mod groups;
mod streams;
mod types;

pub use client::{ApiError, CoreApi, delay_test_limit};
pub use groups::{Group, Member, groups};
pub use streams::{Stream, Streams};
pub use types::*;
