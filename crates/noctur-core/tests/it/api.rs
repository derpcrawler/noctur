//! The client of the core's API against the fake core.

use std::sync::{Arc, Mutex};

use noctur_core::api::{ApiError, CoreApi, ProxyProvider, Stream, Streams, groups};
use noctur_core::cache::DelayCache;
use noctur_core::config::LogLevel;
use noctur_core::settings::core::Mode;
use noctur_core::yaml::parse_map;
use serde_json::json;

use super::fake::{Fake, eventually};

// Guards against groups missing their servers: those of a provider, which the core lists elsewhere, those
// behind a hidden group, and every server when the core sends null for a field.
#[tokio::test]
async fn groups_come_with_their_members() {
    let fake = Fake::new();
    let group = |now: &str, all: &[&str], hidden: bool| json!({"type": "Selector", "all": all, "now": now, "hidden": hidden, "history": null});
    let mut proxies = json!({
        "Main": group("Fast", &["Fast", "Far", "Unknown"], false),
        "Fast": group("DE 1", &["DE 1"], true),
        "GLOBAL": group("Main", &["Main"], false),
        "DE 1": {"type": "Vless", "history": [{"time": "2026-01-01T00:00:00Z", "delay": 40}], "extra": null}
    });
    for (name, proxy) in proxies.as_object_mut().unwrap() {
        proxy["name"] = json!(name);
    }
    fake.answers(json!({
        "GET /proxies": {"body": {"proxies": proxies}},
        "GET /providers/proxies/far%2Faway": {"body": {"name": "far/away", "proxies": [{"name": "Far", "type": "Ss"}]}}
    }));
    let (_core, socket) = fake.start().await;
    let api = CoreApi::new(&socket).unwrap();
    let delays = DelayCache::open(&fake.path().join("delays.json"));
    let config = parse_map(
        "proxies: [{name: DE 1, serverDescription: Paris}]\nproxy-groups:\n  - {name: Fast}\n  - {name: GLOBAL}\n  - {name: Main, url: 'http://t', use: [far/away]}\n",
    )
    .unwrap();

    let shown = groups(&api, Mode::Rule, &config, &delays).await.unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].test_url.as_deref(), Some("http://t"));
    let names: Vec<_> = shown[0].members.iter().map(|m| m.proxy.name.as_str()).collect();
    assert_eq!(names, ["Fast", "Far"]);
    assert_eq!(shown[0].members[0].route_end.as_ref().unwrap().name, "DE 1");
    assert_eq!(shown[0].members[0].delay(), Some(40));

    let global = groups(&api, Mode::Global, &config, &delays).await.unwrap();
    assert_eq!(global[0].proxy.name, "GLOBAL");
    assert!(groups(&api, Mode::Direct, &config, &delays).await.unwrap().is_empty());
}

// Guards against no delay for a group whose route ends on a load-balance group: the core names no server in
// use for it, and drops the group's own result on every reload.
#[tokio::test]
async fn a_load_balance_group_shows_the_delay_of_its_members() {
    let fake = Fake::new();
    let group = |now: Option<&str>, all: &[&str]| {
        let kind = if now.is_some() { "Selector" } else { "LoadBalance" };
        json!({"type": kind, "all": all, "now": now, "history": []})
    };
    let server =
        |time: &str, delay: u32| json!({"type": "Vless", "history": [{"time": time, "delay": delay}]});
    let mut proxies = json!({
        "Social": group(Some("Main"), &["Main"]),
        "Main": group(Some("Balanced"), &["Balanced", "Down", "Tested"]),
        "Balanced": group(None, &["Fast", "NL", "Broken", "DIRECT", "Main", "Untested"]),
        "Fast": group(Some("DE"), &["DE"]),
        "Down": group(None, &["Broken"]),
        "Tested": group(None, &["DE"]),
        "DE": server("2026-01-01T10:00:00Z", 50),
        "NL": server("2026-01-01T10:00:01Z", 90),
        "Broken": server("2026-01-01T10:00:02Z", 0),
        "Untested": {"type": "Vless", "history": []},
        "DIRECT": {"type": "Direct", "history": [{"time": "2026-01-01T10:00:00Z", "delay": 1}]}
    });
    for (name, proxy) in proxies.as_object_mut().unwrap() {
        proxy["name"] = json!(name);
    }
    proxies["Tested"]["history"] = json!([{"time": "2026-01-01T11:00:00Z", "delay": 33}]);
    fake.answers(json!({"GET /proxies": {"body": {"proxies": proxies}}}));
    let (_core, socket) = fake.start().await;
    let api = CoreApi::new(&socket).unwrap();
    let delays = DelayCache::open(&fake.path().join("delays.json"));
    let config = parse_map("proxy-groups: [{name: Social}, {name: Main}]").unwrap();

    let shown = groups(&api, Mode::Rule, &config, &delays).await.unwrap();
    assert_eq!(shown[0].members[0].delay(), Some(70));
    let main: Vec<_> = shown[1].members.iter().map(|m| m.delay()).collect();
    assert_eq!(main, [Some(70), Some(0), Some(33)]);
}

// Guards against a choice or a test that does nothing for names with spaces, slashes or emoji, and against
// the core's reason for a refusal getting lost.
#[tokio::test]
async fn requests_name_the_right_thing_and_refusals_keep_their_reason() {
    let fake = Fake::new();
    fake.answers(json!({
        "GET /proxies/DE%2F1%20%F0%9F%87%A9%F0%9F%87%AA/delay": {"body": {"delay": 31}},
        "PUT /configs": {"status": 400, "body": {"message": "proxy 3: missing type"}},
        "GET /connections": {"body": {"connections": [
            {"id": "a", "chains": ["DE/1", "Main"]}, {"id": "b", "chains": ["DIRECT"]}, {"id": "c", "chains": null}
        ]}}
    }));
    let (_core, socket) = fake.start().await;
    let api = CoreApi::new(&socket).unwrap();
    assert_eq!(api.test_proxy("DE/1 🇩🇪", None, None, 3000).await.unwrap(), 31);
    let refused = api.apply_config(&fake.path().join("c.yaml")).await;
    assert_eq!(refused, Err(ApiError::Refused("proxy 3: missing type".into())));
    api.close_connections_through("Main").await.unwrap();
    let closed: Vec<_> = fake.requests().into_iter().filter(|r| r.starts_with("DELETE")).collect();
    assert_eq!(closed, ["DELETE /connections/a"]);

    drop(_core);
    let gone = CoreApi::new(&fake.path().join("nobody.sock")).unwrap().version().await;
    assert!(matches!(gone, Err(ApiError::Unreachable(_))));
}

// Guards against the traffic display standing still after the core closed a stream once, and against a
// stopped core's streams going on.
#[tokio::test]
async fn streams_come_back_until_stopped() {
    let fake = Fake::new();
    fake.answers(json!({
        "GET /traffic": {"messages": [{"up": 1, "down": 2}], "close": true},
        "GET /logs": {"messages": [{"type": "info", "payload": "hello"}]}
    }));
    let (_core, socket) = fake.start().await;
    let seen: Arc<Mutex<Vec<Stream>>> = Arc::default();
    let sink = seen.clone();
    let streams = Streams::new(&socket, move |message| sink.lock().unwrap().push(message));
    streams.start(LogLevel::Info, 20);
    let traffic =
        |seen: &[Stream]| seen.iter().filter(|s| matches!(s, Stream::Traffic(t) if t.down == 2)).count();
    eventually("the closed stream came back", || traffic(&seen.lock().unwrap()) >= 3).await;

    streams.set_log_level(LogLevel::Debug);
    eventually("the log follows its level", || fake.requests().iter().any(|r| r == "GET /logs?level=debug"))
        .await;

    streams.stop();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let count = seen.lock().unwrap().len();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(seen.lock().unwrap().len(), count);
}

// Guards against connections that stay on the old server after the user chose another, against closing
// those of other groups, and against a core that stays in Global or Direct when the user goes back to Rule.
#[tokio::test]
async fn choosing_a_server_moves_the_connections_of_its_group() {
    let fake = Fake::new();
    let noctur = fake.open().await;
    noctur.start_core().await.unwrap();
    fake.answers(json!({"GET /connections": {"body": {"connections": [
        {"id": "a", "chains": ["DE", "Main"]}, {"id": "b", "chains": ["DE", "Other"]}
    ]}}}));
    let closed = || fake.requests().into_iter().filter(|r| r.starts_with("DELETE")).collect::<Vec<_>>();
    noctur.select_proxy("Main", "NL").await.unwrap();
    assert!(fake.events().iter().any(|e| e["target"] == "/proxies/Main" && e["body"]["name"] == "NL"));
    assert_eq!(closed(), ["DELETE /connections/a"]);
    noctur.set_mode(Mode::Direct).await.unwrap();
    assert!(fake.events().iter().any(|e| e["method"] == "PATCH" && e["body"]["mode"] == "direct"));
    assert_eq!(closed(), ["DELETE /connections/a", "DELETE /connections"]);
    // Rule, the core's default, is left out of the config, yet the core has to hear of it.
    noctur.set_mode(Mode::Rule).await.unwrap();
    assert!(fake.events().iter().any(|e| e["method"] == "PATCH" && e["body"]["mode"] == "rule"));
    let closed_now = closed().len();

    noctur.change_app_settings(&parse_map("autoCloseConnection: false").unwrap()).unwrap();
    noctur.select_proxy("Main", "DE").await.unwrap();
    assert_eq!(closed().len(), closed_now);
}

// Guards against a provider whose server names more traffic than a number holds: upload and download
// together overflow on the Resources page.
#[test]
fn impossible_traffic_of_a_provider_is_ignored() {
    let provider: ProxyProvider = serde_json::from_value(json!({
        "name": "sub",
        "subscriptionInfo": {"Upload": i64::MAX, "Download": i64::MAX, "Total": 5, "Expire": null}
    }))
    .unwrap();
    let traffic = provider.traffic.unwrap();
    assert_eq!((traffic.upload.checked_add(traffic.download), traffic.total), (Some(0), 5));
}
