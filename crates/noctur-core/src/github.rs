//! Releases on GitHub: new cores and new versions of Noctur.

use std::io::Write;
use std::path::Path;

use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::{DownloadProblem, Error};
use crate::noctur::Noctur;

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    /// "sha256:" and the digest GitHub computed for the file.
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub size: u64,
}

impl Asset {
    pub fn sha256(&self) -> Option<String> {
        let digest = self.digest.as_deref()?.strip_prefix("sha256:")?.to_ascii_lowercase();
        (digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())).then_some(digest)
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn failed(e: &reqwest::Error) -> Error {
    let problem = match e.status() {
        Some(status) => DownloadProblem::Status(status.as_u16()),
        None if e.is_timeout() => DownloadProblem::TimedOut,
        None => DownloadProblem::Other(crate::http::describe(e)),
    };
    Error::Download(problem)
}

impl Noctur {
    /// The ways to GitHub in the order to try them: through Noctur's own proxy port while it is open,
    /// since GitHub may be blocked otherwise, then directly.
    fn routes(&self) -> Result<Vec<Client>, Error> {
        let port = self.generated().and_then(|g| g.open_mixed_port()).filter(|_| self.core_is_running());
        let ports = port.map(Some).into_iter().chain([None]);
        ports.map(|port| crate::http::client(port).map_err(|e| failed(&e))).collect()
    }

    /// GitHub's latest release: the newest that is neither a draft nor a pre-release.
    pub(crate) async fn latest_release(&self, repository: &str) -> Result<Release, Error> {
        self.github_json(&format!("{}/repos/{repository}/releases/latest", self.github)).await
    }

    /// The newest releases, pre-releases and, for those who may see them, drafts included.
    pub(crate) async fn releases(&self, repository: &str) -> Result<Vec<Release>, Error> {
        self.github_json(&format!("{}/repos/{repository}/releases?per_page=30", self.github)).await
    }

    async fn github_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T, Error> {
        let mut problem = None;
        for http in self.routes()? {
            let get = http
                .get(url)
                .header("accept", "application/vnd.github+json")
                // GitHub refuses requests without a name.
                .header("user-agent", "noctur")
                .timeout(std::time::Duration::from_secs(30));
            match async { get.send().await?.error_for_status()?.json().await }.await {
                Ok(release) => return Ok(release),
                Err(e) => problem = Some(failed(&e)),
            }
        }
        Err(problem.unwrap_or(Error::Download(DownloadProblem::Other("no route".into()))))
    }

    /// Downloads a file and checks its SHA-256 while writing. A file that does not match, or an incomplete
    /// one, is removed. `progress` gets the percentage.
    pub(crate) async fn download_checked(
        &self,
        asset: &Asset,
        sha256: &str,
        to: &Path,
        progress: impl Fn(u8),
    ) -> Result<(), Error> {
        let partial = Partial(to);
        let mut problem = None;
        for http in self.routes()? {
            match download(&http, asset, to, &progress).await {
                Ok(actual) if actual == sha256 => {
                    std::mem::forget(partial);
                    return Ok(());
                }
                Ok(_) => return Err(Error::WrongChecksum),
                Err(e) => problem = Some(e),
            }
        }
        Err(problem.unwrap_or(Error::Download(DownloadProblem::Other("no route".into()))))
    }
}

/// Removes the file when it is dropped, also when the download is cancelled.
struct Partial<'a>(&'a Path);

impl Drop for Partial<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0);
    }
}

async fn download(http: &Client, asset: &Asset, to: &Path, progress: &impl Fn(u8)) -> Result<String, Error> {
    let get = http.get(&asset.browser_download_url).header("user-agent", "noctur");
    let mut answer =
        get.send().await.and_then(reqwest::Response::error_for_status).map_err(|e| failed(&e))?;
    let total = answer.content_length().filter(|n| *n > 0).unwrap_or(asset.size);
    let mut file = std::fs::File::create(to)?;
    let mut hash = Sha256::new();
    let (mut done, mut shown) = (0_u64, None);
    while let Some(chunk) = answer.chunk().await.map_err(|e| failed(&e))? {
        // No more than GitHub says the file has.
        if asset.size > 0 && done + chunk.len() as u64 > asset.size {
            return Err(Error::Download(DownloadProblem::TooLarge));
        }
        file.write_all(&chunk)?;
        hash.update(&chunk);
        done += chunk.len() as u64;
        let percent = (done * 100).checked_div(total).map_or(0, |p| p.min(100) as u8);
        if shown != Some(percent) {
            shown = Some(percent);
            progress(percent);
        }
    }
    file.sync_all()?;
    Ok(hex(&hash.finalize()))
}
