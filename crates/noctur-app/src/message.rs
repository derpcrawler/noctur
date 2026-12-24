//! What an error says to the user.

use noctur_core::Error;
use noctur_core::api::ApiError;
use noctur_core::error::DownloadProblem;
use noctur_core::event::TunProblem;

use crate::lang::{Texts, fill};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub title: String,
    pub text: String,
    /// A page that can help: the provider's support.
    pub support: Option<String>,
}

fn message(title: &str, text: impl Into<String>) -> Option<Message> {
    Some(Message { title: title.into(), text: text.into(), support: None })
}

/// The message for an error; None for one the user caused or that a newer action made meaningless.
/// `support` is the support page of the profile in use. There is no branch for "any other error", so a new
/// one does not compile until it has a text.
pub fn describe(error: &Error, t: &Texts, support: Option<&str>) -> Option<Message> {
    let with_support = |message: Option<Message>, page: Option<&str>| {
        message.map(|message| Message { support: page.map(str::to_owned), ..message })
    };
    match error {
        Error::Overtaken | Error::ShuttingDown | Error::Declined | Error::Cancelled | Error::Busy => None,
        Error::CoreMissing(path) => {
            let text = if cfg!(target_os = "linux") { t.core_missing_linux } else { t.core_missing_text };
            message(t.core_missing, format!("{text}\n{}", path.display()))
        }
        Error::ProfileRejected(reason) => with_support(message(t.profile_rejected, reason), support),
        Error::CheckTimedOut => message(t.core_failed, t.check_timed_out),
        Error::ProfileUnreadable(reason) => with_support(message(t.profile_unreadable, reason), support),
        // A pipe has no folder that could be missing or closed: when it fails, its name is taken.
        Error::CoreNotListening(reason) if cfg!(windows) => {
            message(t.core_failed, format!("{}\n{reason}", t.core_pipe_taken))
        }
        Error::CoreNotStarted(reason) | Error::CoreNotListening(reason) => message(t.core_failed, reason),
        Error::CoreExited(reason) => message(t.core_crashed, reason),
        Error::TunNotPermitted => message(t.tun_off, t.tun_not_permitted),
        Error::OlderVersionRuns => message(t.older_runs, t.older_runs_text),
        Error::NoProxyPort => message(t.no_port, t.no_port_text),
        Error::ProxyPortClosed { port, reason } => {
            let text = if reason.is_empty() {
                t.port_closed_text.into()
            } else {
                format!("{}\n{reason}", t.port_closed_text)
            };
            message(&fill(t.port_closed, &[&port.to_string()]), text)
        }
        Error::ModeForbidden => message(t.mode_forbidden, t.mode_forbidden_text),
        Error::NotALink => message(t.not_added, t.not_a_link),
        Error::DuplicateProfile => message(t.not_added, t.duplicate),
        Error::NoSuchProfile => message(t.went_wrong, t.no_such_profile),
        Error::DeviceLimit { support } => {
            with_support(message(t.device_limit, t.device_limit_text), support.as_deref())
        }
        Error::NotAProfile(reason) if reason.is_empty() => message(t.not_a_profile, t.not_a_profile_text),
        Error::NotAProfile(reason) => message(t.not_a_profile, format!("{}\n{reason}", t.not_a_profile_text)),
        Error::Download(problem) => message(
            t.download_failed,
            match problem {
                DownloadProblem::TimedOut => t.timed_out.into(),
                DownloadProblem::CertificateExpired => t.certificate_expired.into(),
                DownloadProblem::CertificateNotTrusted => t.certificate_not_trusted.into(),
                DownloadProblem::Status(code) => fill(t.server_answered, &[&code.to_string()]),
                DownloadProblem::TooLarge => t.answer_too_large.into(),
                DownloadProblem::Other(reason) => reason.clone(),
            },
        ),
        Error::Api(ApiError::Refused(reason)) => message(t.core_refused, reason),
        Error::Api(error) => message(t.core_silent, error.to_string()),
        Error::Command(error) => message(t.command_failed, error.to_string()),
        Error::File(reason) => message(t.file_failed, reason),
        Error::NoInstaller => message(t.went_wrong, t.no_installer),
        Error::WrongChecksum => message(t.wrong_checksum, t.wrong_checksum_text),
        Error::CoreNotProtected => message(t.core_not_authorized, t.core_not_authorized_text),
        Error::System(reason) => message(t.went_wrong, reason),
    }
}

/// There is no core to use as the system core.
pub fn no_system_core(t: &Texts) -> Message {
    let text = if cfg!(windows) { t.core_not_found_windows } else { t.core_not_found };
    Message { title: t.core_missing.into(), text: text.into(), support: None }
}

pub fn describe_refused_core(path: &std::path::Path, t: &Texts) -> Message {
    let text = format!("{}\n{}", t.system_core_unsafe_text, path.display());
    Message { title: t.system_core_unsafe.into(), text, support: None }
}

/// Why the core switched the TUN off.
pub fn describe_tun(problem: &TunProblem, t: &Texts) -> Message {
    let text = match problem {
        TunProblem::NotPermitted => t.tun_not_permitted.to_owned(),
        TunProblem::Failed(reason) if reason.is_empty() => t.tun_off_text.to_owned(),
        TunProblem::Failed(reason) => format!("{}\n{reason}", t.tun_off_text),
    };
    Message { title: t.tun_off.into(), text, support: None }
}
