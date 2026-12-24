//! The HTTP client for everything outside the computer: subscriptions, GitHub, address lookups.

use std::time::Duration;

/// A client that asks through Noctur's own proxy port, or directly. The system's proxy settings and the
/// environment are not used, so the way a request takes is always the one the caller chose.
pub fn client(proxy_port: Option<u16>) -> reqwest::Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        // The address a redirect comes from can hold a secret, which the next server has no use for.
        .referer(false)
        .connect_timeout(Duration::from_secs(20))
        // Between two pieces of an answer.
        .read_timeout(Duration::from_secs(30));
    if let Some(port) = proxy_port {
        builder = builder.proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{port}"))?);
    }
    builder.build()
}

/// An error with its causes. The outer message alone only names the address. Of an address only the host
/// stays: the rest of a subscription's is its secret, and the text goes to the log and into messages.
pub fn describe(error: &(dyn std::error::Error + 'static)) -> String {
    let mut text = without_paths(error);
    let mut source = error.source();
    while let Some(cause) = source {
        let cause_text = without_paths(cause);
        if !text.contains(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    text
}

fn without_paths(error: &(dyn std::error::Error + 'static)) -> String {
    let text = error.to_string();
    match error.downcast_ref::<reqwest::Error>().and_then(reqwest::Error::url) {
        Some(url) => text.replace(url.as_str(), url.host_str().unwrap_or_default()),
        None => text,
    }
}
