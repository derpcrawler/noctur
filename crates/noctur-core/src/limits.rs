//! How long things may take. The tests pass shorter times.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Limits {
    /// The config check before a start.
    pub check: Duration,
    /// The wait for the core's line that its API listens. After it the API is asked instead, so a
    /// changed log text cannot stop a start.
    pub controller: Duration,
    /// The same for the lines about providers.
    pub providers: Duration,
    /// Attempts to reach the API, `api_pause` apart, before it counts as not answering.
    pub api_attempts: u32,
    pub api_pause: Duration,
    pub stop: StopLimits,
    /// Crashes after which the core is not started again, within `crash_window`.
    pub crashes: usize,
    pub crash_window: Duration,
    /// The pause before a config whose TUN did not start is applied once more. An adapter or address of
    /// the previous core can still be in use.
    pub tun_retry: Duration,
    /// How long nothing more is typed before a setting that needs a reload gets one.
    pub typing: Duration,
    /// Before the system proxy is tried again while the computer is offline.
    pub offline_retry: Duration,
    /// After a wake: the pause before the recovery, and the longest wait for a network.
    pub wake_pause: Duration,
    pub wake_network: Duration,
    /// Between two looks at the network; None for the user's setting.
    pub network_check: Option<Duration>,
    /// From the first ready core to the first look for subscriptions that are due, and between two looks.
    pub first_update_check: Duration,
    pub update_check: Duration,
    /// How long a subscription is left alone after its update failed: once, twice, and every time after that.
    pub update_pauses: [Duration; 3],
    /// All of the shutdown, then the wait for the core to go after SIGKILL.
    pub shutdown: Duration,
    pub kill: Duration,
}

/// Times counted from the first signal.
#[derive(Debug, Clone, Copy)]
pub struct StopLimits {
    pub terminate: Duration,
    pub kill: Duration,
    pub give_up: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        let seconds = Duration::from_secs;
        Limits {
            check: seconds(60),
            controller: seconds(30),
            providers: seconds(30),
            api_attempts: 30,
            api_pause: Duration::from_millis(100),
            stop: StopLimits { terminate: seconds(3), kill: seconds(6), give_up: seconds(8) },
            crashes: 10,
            crash_window: seconds(10 * 60),
            tun_retry: seconds(2),
            typing: seconds(1),
            offline_retry: seconds(5),
            wake_pause: seconds(3),
            wake_network: seconds(30),
            network_check: None,
            first_update_check: seconds(10),
            update_check: seconds(60),
            update_pauses: [seconds(5 * 60), seconds(15 * 60), seconds(60 * 60)],
            shutdown: seconds(4),
            kill: Duration::from_millis(500),
        }
    }
}
