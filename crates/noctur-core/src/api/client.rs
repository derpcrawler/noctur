//! Requests to the core.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Method;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::types::*;
use crate::config::LogLevel;

/// How long a request waits for the core's answer.
const ANSWER_LIMIT_MS: u64 = 15_000;
/// The largest answer that is read. The longest honest ones list each server again for every group, or some
/// hundred thousand rules.
const MAX_ANSWER: usize = 128 * 1024 * 1024;
/// The largest list of servers and groups. Its many short names take several times as much memory once read.
const MAX_PROXIES: usize = 64 * 1024 * 1024;
const DELAY_TEST_DEFAULT_MS: u64 = 5_000;
const TEST_URL: &str = "https://www.gstatic.com/generate_204";

/// The time limit of a delay test for the user's setting. It stays a second below the wait for the
/// answer, or every slow test would end with Noctur's own error before the core can report it.
pub fn delay_test_limit(setting: Option<i64>) -> u64 {
    match setting.and_then(|ms| u64::try_from(ms).ok()) {
        Some(ms) if ms > 0 => ms.min(ANSWER_LIMIT_MS - 1_000),
        _ => DELAY_TEST_DEFAULT_MS,
    }
}

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum ApiError {
    /// The core answered that it does not accept the request.
    #[error("{0}")]
    Refused(String),
    /// No answer, or one that cannot be read.
    #[error("the core does not answer: {0}")]
    Unreachable(String),
}

impl From<reqwest::Error> for ApiError {
    fn from(e: reqwest::Error) -> Self {
        ApiError::Unreachable(crate::http::describe(&e))
    }
}

#[derive(Clone)]
pub struct CoreApi {
    http: reqwest::Client,
    endpoint: PathBuf,
}

impl CoreApi {
    pub fn new(endpoint: &Path) -> Result<Self, ApiError> {
        let builder = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_millis(ANSWER_LIMIT_MS))
            // A connection kept from before a core restart is dead.
            .pool_max_idle_per_host(0);
        #[cfg(unix)]
        let builder = builder.unix_socket(endpoint);
        #[cfg(windows)]
        let builder = builder.windows_named_pipe(endpoint);
        Ok(CoreApi { http: builder.build()?, endpoint: endpoint.into() })
    }

    pub fn endpoint(&self) -> &Path {
        &self.endpoint
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<reqwest::Response, ApiError> {
        let mut request = self.http.request(method, format!("http://localhost{path}")).query(query);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        #[derive(Deserialize)]
        struct Refusal {
            message: String,
        }
        let refusal = response.json::<Refusal>().await;
        Err(ApiError::Refused(refusal.map_or_else(|_| status.to_string(), |r| r.message)))
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T, ApiError> {
        self.get_within(path, query, MAX_ANSWER).await
    }

    async fn get_within<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
        max: usize,
    ) -> Result<T, ApiError> {
        let too_long = || ApiError::Unreachable("the answer is too long".into());
        let answer = self.send(Method::GET, path, query, None).await?;
        let body =
            crate::profile::capped(answer, max).await.map_err(|e| e.map_or_else(too_long, Into::into))?;
        serde_json::from_slice(&body).map_err(|e| ApiError::Unreachable(e.to_string()))
    }

    /// Asks for `{key: content}` and gives the content.
    async fn get_inside<T: DeserializeOwned + Default>(&self, path: &str, key: &str) -> Result<T, ApiError> {
        let mut answer: HashMap<String, Value> = self.get(path, &[]).await?;
        let content = answer.remove(key).unwrap_or_default();
        let content: Option<T> =
            serde_json::from_value(content).map_err(|e| ApiError::Unreachable(e.to_string()))?;
        Ok(content.unwrap_or_default())
    }

    async fn act(&self, method: Method, path: &str, body: Option<Value>) -> Result<(), ApiError> {
        self.send(method, path, &[], body).await.map(drop)
    }

    pub async fn version(&self) -> Result<Version, ApiError> {
        self.get("/version", &[]).await
    }

    pub async fn config(&self) -> Result<RunningConfig, ApiError> {
        self.get("/configs", &[]).await
    }

    /// Changes keys of the running config.
    pub async fn patch_config(&self, patch: Value) -> Result<(), ApiError> {
        self.act(Method::PATCH, "/configs", Some(patch)).await
    }

    pub async fn set_log_level(&self, level: LogLevel) -> Result<(), ApiError> {
        self.patch_config(json!({"log-level": level.name()})).await
    }

    /// Has the core apply a config file. The core answers once it has, its TUN included.
    pub async fn apply_config(&self, file: &Path) -> Result<(), ApiError> {
        let body = json!({"path": file.to_string_lossy()});
        self.send(Method::PUT, "/configs", &[("force", "true")], Some(body)).await.map(drop)
    }

    pub async fn proxies(&self) -> Result<Proxies, ApiError> {
        self.get_within("/proxies", &[], MAX_PROXIES).await
    }

    pub async fn proxy_providers(&self) -> Result<HashMap<String, ProxyProvider>, ApiError> {
        self.get_inside("/providers/proxies", "providers").await
    }

    pub async fn proxy_provider(&self, name: &str) -> Result<ProxyProvider, ApiError> {
        self.get(&format!("/providers/proxies/{}", part(name)), &[]).await
    }

    pub async fn update_proxy_provider(&self, name: &str) -> Result<(), ApiError> {
        self.act(Method::PUT, &format!("/providers/proxies/{}", part(name)), None).await
    }

    pub async fn rule_providers(&self) -> Result<HashMap<String, RuleProvider>, ApiError> {
        self.get_inside("/providers/rules", "providers").await
    }

    pub async fn update_rule_provider(&self, name: &str) -> Result<(), ApiError> {
        self.act(Method::PUT, &format!("/providers/rules/{}", part(name)), None).await
    }

    pub async fn rules(&self) -> Result<Vec<Rule>, ApiError> {
        self.get_inside("/rules", "rules").await
    }

    /// Has a group use one of its members.
    pub async fn select(&self, group: &str, member: &str) -> Result<(), ApiError> {
        self.act(Method::PUT, &format!("/proxies/{}", part(group)), Some(json!({"name": member}))).await
    }

    /// Gives an automatic group its own choice back.
    pub async fn unpin(&self, group: &str) -> Result<(), ApiError> {
        self.act(Method::DELETE, &format!("/proxies/{}", part(group)), None).await
    }

    /// Tests one server; `provider` names the provider it comes from. 0 ms when the test failed.
    pub async fn test_proxy(
        &self,
        name: &str,
        provider: Option<&str>,
        url: Option<&str>,
        limit_ms: u64,
    ) -> Result<u32, ApiError> {
        let path = match provider {
            Some(provider) => format!("/providers/proxies/{}/{}/healthcheck", part(provider), part(name)),
            None => format!("/proxies/{}/delay", part(name)),
        };
        let limit = limit_ms.to_string();
        let query = [("url", url.unwrap_or(TEST_URL)), ("timeout", &limit)];
        Ok(self.get::<DelayResult>(&path, &query).await?.delay)
    }

    /// Tests every member of a group. Members that failed are missing from the answer.
    pub async fn test_group(
        &self,
        name: &str,
        url: Option<&str>,
        limit_ms: u64,
    ) -> Result<HashMap<String, u32>, ApiError> {
        let limit = limit_ms.to_string();
        let query = [("url", url.unwrap_or(TEST_URL)), ("timeout", &limit)];
        self.get(&format!("/group/{}/delay", part(name)), &query).await
    }

    pub async fn connections(&self) -> Result<Connections, ApiError> {
        self.get("/connections", &[]).await
    }

    pub async fn close_connection(&self, id: &str) -> Result<(), ApiError> {
        self.act(Method::DELETE, &format!("/connections/{}", part(id)), None).await
    }

    pub async fn close_all_connections(&self) -> Result<(), ApiError> {
        self.act(Method::DELETE, "/connections", None).await
    }

    /// Closes the connections that go through a server or group.
    pub async fn close_connections_through(&self, name: &str) -> Result<(), ApiError> {
        for connection in self.connections().await?.connections {
            if connection.chains.iter().any(|link| link == name) {
                // One that ended by itself meanwhile is no failure.
                let _ = self.close_connection(&connection.id).await;
            }
        }
        Ok(())
    }

    pub async fn update_geo_files(&self) -> Result<(), ApiError> {
        self.act(Method::POST, "/upgrade/geo", None).await
    }

    pub async fn update_panel(&self) -> Result<(), ApiError> {
        self.act(Method::POST, "/upgrade/ui", None).await
    }
}

/// One part of a path. Names of servers and groups hold spaces, slashes and emoji.
fn part(name: &str) -> impl std::fmt::Display {
    const KEPT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');
    utf8_percent_encode(name, KEPT)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a long limit in Settings making every slow test end with Noctur's own error.
    #[test]
    fn a_delay_test_ends_before_the_request_does() {
        assert!(delay_test_limit(Some(20_000)) < ANSWER_LIMIT_MS);
        assert_eq!(delay_test_limit(Some(3_000)), 3_000);
        for unset in [None, Some(0), Some(-5)] {
            assert_eq!(delay_test_limit(unset), DELAY_TEST_DEFAULT_MS);
        }
    }
}
