//! Why an action failed. The interface turns these into text in the user's language; the texts here are
//! for the log.

use std::path::PathBuf;

use crate::api::ApiError;
use crate::run::RunError;

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum Error {
    /// Often an antivirus has moved it away.
    #[error("the core file is missing: {}", .0.display())]
    CoreMissing(PathBuf),
    /// The core refused the config, in its check before a start or in a reload.
    #[error("the core does not accept the profile: {0}")]
    ProfileRejected(String),
    #[error("the core did not check the profile in time")]
    CheckTimedOut,
    /// The profile's file is not valid YAML.
    #[error("the profile cannot be read: {0}")]
    ProfileUnreadable(String),
    #[error("the core could not be started: {0}")]
    CoreNotStarted(String),
    #[error("the core's API could not be opened: {0}")]
    CoreNotListening(String),
    #[error("the core exited ({0})")]
    CoreExited(String),
    /// The core may not create a TUN: it has no root rights. The TUN is switched off by then.
    #[error("the core may not create a TUN")]
    TunNotPermitted,
    /// Another start, or a stop, came in between.
    #[error("overtaken by a newer start or stop")]
    Overtaken,
    #[error("Noctur is shutting down")]
    ShuttingDown,
    /// Noctur 1.5 runs with the same data folder.
    #[error("an older Noctur is running")]
    OlderVersionRuns,
    /// System Proxy cannot work: the proxy port is 0.
    #[error("there is no proxy port")]
    NoProxyPort,
    /// The core could not open the proxy port, most often since another program has it. The reason is the
    /// core's, or empty.
    #[error("the proxy port {port} is not open: {reason}")]
    ProxyPortClosed { port: u16, reason: String },
    /// The subscription does not allow the global mode.
    #[error("the subscription does not allow this mode")]
    ModeForbidden,
    #[error("the address is not a web link")]
    NotALink,
    #[error("this subscription was added already")]
    DuplicateProfile,
    #[error("there is no such profile")]
    NoSuchProfile,
    /// The subscription has its full number of devices. `support` is the provider's support page.
    #[error("the subscription does not accept another device")]
    DeviceLimit { support: Option<String> },
    /// The answer is a web page, node links or something else. The text is YAML's complaint, if any.
    #[error("the answer is not a mihomo profile: {0}")]
    NotAProfile(String),
    #[error("the download failed: {0}")]
    Download(DownloadProblem),
    #[error(transparent)]
    Api(#[from] ApiError),
    #[error(transparent)]
    Command(#[from] RunError),
    #[error("{0}")]
    File(String),
    /// The user declined the system's prompt for administrator rights.
    #[error("the prompt was declined")]
    Declined,
    #[error("cancelled")]
    Cancelled,
    /// The release has no installer for this system.
    #[error("there is no installer for this system")]
    NoInstaller,
    /// The same action is running already.
    #[error("already running")]
    Busy,
    /// A downloaded file is not the one that was published, or changed before it was installed.
    #[error("the file does not match its SHA-256")]
    WrongChecksum,
    /// macOS: the core gets no root rights, since other programs can change its file or its folder.
    #[error("other programs can change the core")]
    CoreNotProtected,
    /// Something the system or a release did not do as expected.
    #[error("{0}")]
    System(String),
}

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum DownloadProblem {
    #[error("the connection timed out or was reset")]
    TimedOut,
    #[error("the server's certificate has expired")]
    CertificateExpired,
    #[error("the server's certificate is not trusted")]
    CertificateNotTrusted,
    #[error("the server answered {0}")]
    Status(u16),
    #[error("the answer is larger than any subscription")]
    TooLarge,
    #[error("{0}")]
    Other(String),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::File(e.to_string())
    }
}

impl From<crate::yaml::YamlError> for Error {
    fn from(e: crate::yaml::YamlError) -> Self {
        Error::ProfileUnreadable(e.0)
    }
}
