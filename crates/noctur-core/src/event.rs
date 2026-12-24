//! What the library tells the interface without being asked.

use std::path::PathBuf;

use crate::error::Error;
use crate::update::UpdateStep;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A core start whose API came up, counted from 1. Delays, groups and rules start over.
    CoreStarted(u64),
    /// The groups and rules may have changed: the core finished starting the providers of a config.
    ProvidersReady,
    /// The core is stopped and stays so: it crashed too often, or a start that no caller waits for failed.
    CoreFailed(Error),
    /// Windows: the system core the user chose is not started, since any program can change it. Noctur's own
    /// runs instead.
    SystemCoreRefused(PathBuf),
    /// The core has no TUN although it was asked for one, so the TUN was switched off.
    TunSwitchedOff(TunProblem),
    /// System Proxy was on and has no port to point at any more, or none after a start, so it was switched off.
    SystemProxySwitchedOff(Error),
    /// The list of profiles, or the one in use.
    ProfilesChanged,
    AppSettingsChanged,
    CoreSettingsChanged,
    /// An update of Noctur goes on.
    Update(UpdateStep),
    /// When the connection came up, in milliseconds since 1970; None when it went off.
    Connected(Option<i64>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TunProblem {
    /// The core has no root rights.
    NotPermitted,
    /// The core's own reason; empty when it gave none.
    Failed(String),
}
