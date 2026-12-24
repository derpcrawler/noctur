//! Downloading a subscription.

use std::time::Duration;

use base64::Engine;
use reqwest::header::{CONTENT_TYPE, HeaderMap};
use reqwest::{Client, StatusCode};

use super::device::Device;
use super::{ProfileItem, headers};
use crate::error::{DownloadProblem, Error};
use crate::yaml::parse_map;

/// All of one download.
const LIMIT: Duration = Duration::from_secs(60);
const LOGO_LIMIT: Duration = Duration::from_secs(10);
/// The logo is saved in the list of profiles, so a large one stays a link.
const LOGO_MAX_BYTES: usize = 1024 * 1024;
/// The largest subscription. Real ones, with thousands of servers and rules, stay well under it; a server
/// cannot fill the memory with a longer answer or one that unpacks to more.
const MAX_BYTES: usize = 32 * 1024 * 1024;

/// Panels pick the format by the User-Agent. Remnawave sends mihomo YAML to the names it lists and base64
/// links, which the core cannot read, to others. Noctur asks by its own name first, so a panel can list
/// it, then by names that panels know.
const AGENTS: [&str; 3] = ["noctur", "mihomo", "clashMeta"];

fn agent_header(agent: &str, version: &str) -> String {
    match agent {
        "mihomo" => format!("mihomo noctur/{version}"),
        "clashMeta" => format!("clash.meta noctur/{version}"),
        _ => format!("noctur/{version}"),
    }
}

/// A downloaded subscription.
pub struct Download {
    pub text: String,
    pub headers: HeaderMap,
    /// The User-Agent name that got a mihomo profile. The next update asks by it first.
    pub agent: Option<String>,
    /// The logo itself as a data: link, or its address.
    pub logo: Option<String>,
}

pub struct Request<'a> {
    pub http: Client,
    pub url: &'a str,
    /// The user's own User-Agent. It is the only one asked with then.
    pub own_agent: Option<String>,
    /// The name that worked last time.
    pub preferred: Option<&'a str>,
    pub version: &'a str,
    pub device: &'a Device,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
}

/// Downloads a subscription. Without an own User-Agent each name is asked with in turn, until one gets a
/// mihomo profile. A network error, a server error, 404, 410 and 429 end the attempts, since another name
/// would not change them. When no name got a profile, the first answer is returned and the check of its
/// content names the problem.
pub async fn download(request: Request<'_>) -> Result<Download, Error> {
    let mut agents: Vec<(Option<&str>, String)> = match &request.own_agent {
        Some(own) => vec![(None, own.clone())],
        None => AGENTS.iter().map(|agent| (Some(*agent), agent_header(agent, request.version))).collect(),
    };
    // A stable sort: the preferred name moves to the front.
    agents.sort_by_key(|(agent, _)| agent.is_none() || *agent != request.preferred);

    let mut first = None;
    let mut refused = None;
    for (agent, header) in &agents {
        let answer = ask(&request, header).await?;
        if headers::device_limit_reached(&answer.headers) {
            return Err(Error::DeviceLimit { support: headers::support_link(&answer.headers) });
        }
        if !answer.status.is_success() {
            let status = answer.status.as_u16();
            let problem = Error::Download(DownloadProblem::Status(status));
            if !answer.status.is_client_error() || matches!(status, 404 | 410 | 429) {
                return Err(problem);
            }
            refused = Some(problem);
            continue;
        }
        if agent.is_some() && is_profile(&answer.text) {
            first = Some((answer, *agent));
            break;
        }
        first.get_or_insert((answer, None));
    }
    let Some((answer, agent)) = first else {
        return Err(refused.unwrap_or(Error::Download(DownloadProblem::Other("no answer".into()))));
    };
    let logo = match headers::logo_link(&answer.headers) {
        Some(link) => Some(logo(&request.http, &link).await.unwrap_or(link)),
        None => None,
    };
    Ok(Download { text: answer.text, headers: answer.headers, agent: agent.map(str::to_owned), logo })
}

async fn ask(request: &Request<'_>, agent: &str) -> Result<Answer, Error> {
    let mut get = request.http.get(request.url).timeout(LIMIT).header("user-agent", agent);
    for (name, value) in request.device.headers() {
        get = get.header(name, value);
    }
    let answer = get.send().await.map_err(problem)?;
    let (status, headers) = (answer.status(), answer.headers().clone());
    let bytes = capped(answer, MAX_BYTES)
        .await
        .map_err(|e| e.map_or(Error::Download(DownloadProblem::TooLarge), problem))?;
    Ok(Answer { status, headers, text: String::from_utf8_lossy(&bytes).into_owned() })
}

/// The body of `answer`, as it arrives and after unpacking; `Err(None)` once it passes `max` bytes.
pub async fn capped(mut answer: reqwest::Response, max: usize) -> Result<Vec<u8>, Option<reqwest::Error>> {
    if answer.content_length().is_some_and(|length| length > max as u64) {
        return Err(None);
    }
    let mut body = Vec::new();
    while let Some(chunk) = answer.chunk().await.map_err(Some)? {
        if body.len() + chunk.len() > max {
            return Err(None);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn problem(error: reqwest::Error) -> Error {
    let text = crate::http::describe(&error);
    let lower = text.to_ascii_lowercase();
    Error::Download(if error.is_timeout() || lower.contains("reset") {
        DownloadProblem::TimedOut
    } else if lower.contains("certificate") && lower.contains("expired") {
        DownloadProblem::CertificateExpired
    } else if lower.contains("certificate") {
        DownloadProblem::CertificateNotTrusted
    } else {
        DownloadProblem::Other(text)
    })
}

/// A mihomo profile has servers of its own or providers of servers.
fn is_profile(text: &str) -> bool {
    parse_map(text).is_ok_and(|map| map.contains("proxies") || map.contains("proxy-providers"))
}

async fn logo(http: &Client, link: &str) -> Option<String> {
    let answer = http.get(link).timeout(LOGO_LIMIT).send().await.ok()?.error_for_status().ok()?;
    let kind = answer.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("image/png");
    let kind = kind.to_owned();
    let bytes = capped(answer, LOGO_MAX_BYTES).await.ok()?;
    Some(format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

impl Download {
    /// Refuses an answer that is not a config: a web page, or links instead of YAML.
    pub fn check(&self) -> Result<(), Error> {
        const KEYS: [&str; 8] = [
            "proxies",
            "proxy-providers",
            "proxy-groups",
            "rules",
            "rule-providers",
            "dns",
            "tun",
            "mixed-port",
        ];
        let map = parse_map(&self.text).map_err(|e| Error::NotAProfile(e.0))?;
        if KEYS.iter().any(|key| map.contains(key)) { Ok(()) } else { Err(Error::NotAProfile(String::new())) }
    }

    /// Puts what the download says about the subscription on its entry in the list. `named` tells that the
    /// entry has a name already, which only a title of the subscription replaces.
    pub fn apply(&self, item: &mut ProfileItem, named: bool) {
        headers::apply(&self.headers, item, named);
        item.agent = self.agent.clone();
        item.logo = self.logo.clone();
        item.updated = crate::cache::now_ms();
    }
}
