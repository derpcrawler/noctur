//! Starting, watching and stopping the core, with real processes and signals.

use std::time::{Duration, Instant};

use noctur_core::event::TunProblem;
use noctur_core::yaml::parse_map;
use noctur_core::{Error, Event, Noctur};
use serde_json::json;

use super::fake::{Fake, eventually, is, listens, next_event, seen};

const DENIED: &str = if cfg!(target_os = "linux") {
    "level=error msg=\"Start TUN listening error: configure tun interface: operation not permitted\""
} else {
    "level=error msg=\"Start TUN listening error: configure tun interface: Connect: operation not permitted\""
};
const BUSY: &str =
    "level=error msg=\"Start TUN listening error: configure tun interface: device or resource busy\"";
const WITH_TUN: &str = "tun:\n  enable: true\n";

fn off(event: &Event) -> Option<TunProblem> {
    match event {
        Event::TunSwitchedOff(problem) => Some(problem.clone()),
        _ => None,
    }
}

// Guards against a start that reports success without a usable core, a core started with the wrong folder
// or socket, and a core that is left running after a stop.
#[tokio::test]
async fn a_core_starts_and_stops() {
    let fake = Fake::new();
    let noctur = fake.open().await;
    let mut events = noctur.events();
    let ready = noctur.start_core().await.unwrap();
    ready.await.unwrap().unwrap();
    assert!(noctur.core_is_running());
    let start = fake.events().into_iter().find(is("start")).unwrap();
    assert_eq!(start["args"][1], json!(fake.data().join("work")));
    assert_eq!(start["args"][3], json!(noctur.paths().core_endpoint()));
    assert_eq!(start["env"]["SKIP_SYSTEM_IPV6_CHECK"], json!("true"));
    assert!(start["env"]["HOME"].is_null());
    assert_eq!(seen(&mut events)[..], [Event::CoreStarted(1), Event::ProvidersReady]);

    noctur.stop_core().await;
    assert_eq!(fake.alive(), 0);
    assert!(!noctur.core_is_running());
    let signals: Vec<_> = fake.events().into_iter().filter(is("signal")).map(|e| e["name"].clone()).collect();
    assert_eq!(signals, ["INT"]);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(fake.started().len(), 1, "a stopped core came back");
}

// Guards against a start that never ends: a core that prints nothing, one that prints nothing and does
// not answer, one that exits, one whose socket is taken, and a config check that hangs; and against a
// failed start that leaves its core running, taken for a working one.
#[tokio::test]
async fn every_start_ends() {
    async fn outcome(
        script: serde_json::Value,
        change: impl FnOnce(&mut noctur_core::limits::Limits),
    ) -> Result<(), Error> {
        let fake = Fake::new();
        fake.script(script);
        let mut options = fake.options();
        change(&mut options.limits);
        let noctur = Noctur::open(options).await.unwrap();
        let result = noctur.start_core().await;
        if result.is_err() {
            assert!(!noctur.core_is_running(), "{result:?}");
            assert_eq!(fake.alive(), 0, "{result:?}");
        }
        noctur.shut_down().await;
        assert_eq!(fake.alive(), 0);
        result.map(drop)
    }
    let quick = |limits: &mut noctur_core::limits::Limits| {
        limits.controller = Duration::from_millis(300);
        limits.check = Duration::from_millis(300);
    };
    assert_eq!(outcome(json!({"announce": false, "after": []}), quick).await, Ok(()));
    assert!(matches!(outcome(json!({"listen": false}), quick).await, Err(Error::Api(_))));
    assert_eq!(
        outcome(json!({"listen": false, "crash_after_ms": 20}), |_| ()).await,
        Err(Error::CoreExited("code 1".into()))
    );
    let refused =
        json!({"listen": false, "before": ["level=error msg=\"External controller unix listen error: x\""]});
    assert!(matches!(outcome(refused, |_| ()).await, Err(Error::CoreNotListening(_))));
    assert_eq!(outcome(json!({"check_hangs": true}), quick).await, Err(Error::CheckTimedOut));
}

// Guards against failures the user can act on arriving as a nameless error, and against a refused config
// that still starts a core.
#[tokio::test]
async fn a_missing_core_and_a_refused_profile_are_named() {
    let fake = Fake::new();
    fake.script(json!({"check_code": 1, "check_output": "time=\"x\" level=info msg=\"a\"\ntime=\"x\" level=error msg=\"proxy 3: missing type\"\n"}));
    let noctur = fake.open().await;
    let refused = noctur.start_core().await.map(drop);
    assert_eq!(refused, Err(Error::ProfileRejected("msg=\"proxy 3: missing type\"".into())));
    assert_eq!(fake.started().len(), 0);

    std::fs::remove_file(fake.program()).unwrap();
    assert_eq!(noctur.start_core().await.map(drop), Err(Error::CoreMissing(fake.program())));
}

// Guards against an app that cannot start because the core the user once chose was removed.
#[tokio::test]
async fn a_chosen_core_that_is_gone_gives_way_to_the_built_in_one() {
    let fake = Fake::new();
    fake.write_data(
        "config.yaml",
        "core: system\nsystemCorePath: /nonexistent/mihomo\nsysProxy: {enable: true}\n",
    );
    let noctur = fake.open().await;
    noctur.start_core().await.unwrap();
    assert!(noctur.app_settings().own_core());
}

// Guards against two cores at once, or a long stall, after quick restarts, also when the old core takes
// its time to stop.
#[tokio::test]
async fn quick_restarts_end_with_one_core() {
    let fake = Fake::new();
    fake.script(json!({"exit_delay_ms": 100}));
    let noctur = fake.open().await;
    noctur.start_core().await.unwrap();
    let begin = Instant::now();
    let (first, second, third) =
        tokio::join!(noctur.restart_core(), noctur.start_core(), noctur.restart_core());
    first.unwrap();
    assert!(matches!(second.map(drop), Ok(()) | Err(Error::Overtaken)));
    third.unwrap();
    assert!(begin.elapsed() < Duration::from_secs(3));
    assert_eq!(fake.alive(), 1);
    assert!(noctur.core_is_running());

    // A start next to a running core replaces it, and lets it close its TUN first.
    let stopped = fake.count(is("exit"));
    noctur.start_core().await.unwrap();
    assert_eq!(fake.alive(), 1);
    assert_eq!(fake.count(is("exit")), stopped + 1);
}

// Guards against a Disconnect or quit that waits for a start to finish, and a core that comes up after it.
#[tokio::test]
async fn a_stop_ends_a_start_under_way() {
    let fake = Fake::new();
    fake.script(json!({"listen": false}));
    let noctur = fake.open().await;
    let starting = tokio::spawn({
        let noctur = noctur.clone();
        async move { noctur.start_core().await.map(drop) }
    });
    eventually("the core runs", || fake.started().len() == 1).await;
    let begin = Instant::now();
    noctur.stop_core().await;
    assert!(begin.elapsed() < Duration::from_secs(1));
    assert_eq!(starting.await.unwrap(), Err(Error::Overtaken));
    assert_eq!(fake.alive(), 0);
}

// Guards against a crashed core staying down, and against a core that keeps crashing being started
// without end. In 1.5 the count began anew with each start that came up.
#[tokio::test]
async fn a_crashed_core_comes_back_a_limited_number_of_times() {
    let fake = Fake::new();
    fake.script(json!({"crash_after_ms": 100}));
    let noctur = fake.open().await;
    let mut events = noctur.events();
    noctur.start_core().await.unwrap();
    let reason =
        next_event(&mut events, |e| if let Event::CoreFailed(e) = e { Some(e.clone()) } else { None }).await;
    assert_eq!(reason, Error::CoreExited("code 1".into()));
    assert_eq!(fake.started().len(), 4); // the first start and three more
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fake.started().len(), 4);

    // The user's own start counts from zero.
    fake.script(json!({}));
    noctur.restart_core().await.unwrap();
    assert_eq!(fake.alive(), 1);
    unsafe { libc::kill(*fake.started().last().unwrap(), libc::SIGKILL) };
    eventually("the core comes back", || fake.started().len() == 6 && fake.alive() == 1).await;
}

// Guards against pages that keep showing the groups and rules of the config before a reload, refresh
// before the providers have their servers, or refresh for a reload that failed.
#[tokio::test]
async fn a_reload_is_announced_when_its_providers_have_started() {
    let fake = Fake::new();
    let profile = "rule-providers: {ads: {type: http}}\nproxy-providers: {sub: {type: http}}\n";
    let noctur = fake.open().await;
    noctur.start_core().await.unwrap().await.unwrap().unwrap();
    let mut events = noctur.events();
    let announced = |events: &mut _| seen(events).iter().filter(|e| **e == Event::ProvidersReady).count();

    fake.write_data("profiles/default.yaml", profile);
    noctur.reload_config().await.unwrap();
    assert!(fake.requests().contains(&"PUT /configs?force=true".into()));
    fake.say("level=info msg=\"Start initial provider ads\"");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(announced(&mut events), 0);
    fake.say("level=info msg=\"Start initial provider sub\"");
    next_event(&mut events, |e| (*e == Event::ProvidersReady).then_some(())).await;

    fake.answers(
        json!({"PUT /configs": {"status": 400, "body": {"message": "proxy group[0]: missing name"}}}),
    );
    let refused = noctur.reload_config().await;
    assert_eq!(refused, Err(Error::ProfileRejected("proxy group[0]: missing name".into())));
    fake.say("level=info msg=\"Start initial provider ads\"\nlevel=info msg=\"Start initial provider sub\"");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(announced(&mut events), 0);
}

// Guards against showing Connected while the core has no TUN and traffic goes out directly.
#[tokio::test]
async fn a_tun_that_does_not_start_is_switched_off() {
    let fake = Fake::new();
    fake.write_data("mihomo.yaml", WITH_TUN);
    fake.answers(json!({"GET /configs": {"body": {"tun": {"enable": false}}}}));
    fake.script(json!({"after": [BUSY, "Start initial compatible provider default"]}));
    let noctur = fake.open().await;
    let mut events = noctur.events();
    let ready = noctur.start_core().await.unwrap();
    assert!(noctur.connected_since().is_some());
    ready.await.unwrap().unwrap();
    let problem = next_event(&mut events, off).await;
    assert_eq!(problem, TunProblem::Failed("configure tun interface: device or resource busy".into()));
    assert_eq!(fake.reloads(), 1, "the config is applied once more before the TUN is given up");
    assert!(!noctur.core_settings().tun());
    assert_eq!(noctur.connected_since(), None);
}

// Guards against giving up a TUN that only needed a moment.
#[tokio::test]
async fn a_tun_that_starts_on_the_second_try_stays() {
    let fake = Fake::new();
    fake.write_data("mihomo.yaml", WITH_TUN);
    let answer = |on: bool| json!({"GET /configs": {"body": {"tun": {"enable": on}}}, "PUT /configs": {"delay_ms": 200}});
    fake.answers(answer(false));
    let noctur = fake.open().await;
    let ready = noctur.start_core().await.unwrap();
    eventually("the second try", || fake.reloads() == 1).await;
    fake.answers(answer(true));
    ready.await.unwrap().unwrap();
    assert!(noctur.core_settings().tun());
}

// Guards against a check of an earlier reload applying its config again, or switching the TUN off, after
// the user has disconnected or while the core is busy with a newer config.
#[tokio::test]
async fn an_outdated_tun_check_does_nothing() {
    let fake = Fake::new();
    let mut options = fake.options();
    options.limits.tun_retry = Duration::from_millis(150);
    let noctur = Noctur::open(options).await.unwrap();
    noctur.start_core().await.unwrap().await.unwrap().unwrap();
    let mut events = noctur.events();
    let tun = |on: bool| parse_map(&format!("tun: {{enable: {on}}}")).unwrap();
    let reload = || {
        let noctur = noctur.clone();
        tokio::spawn(async move { noctur.reload_config().await })
    };
    let checks = || fake.requests().iter().filter(|r| *r == "GET /configs").count();

    fake.answers(json!({"GET /configs": {"body": {"tun": {"enable": false}}}}));
    noctur.change_core_settings(&tun(true)).await.unwrap();
    let first = reload();
    eventually("the first check", || checks() == 1).await;
    noctur.change_core_settings(&tun(false)).await.unwrap();
    first.await.unwrap().unwrap();
    assert_eq!(fake.reloads(), 1);

    noctur.change_core_settings(&tun(true)).await.unwrap();
    let older = reload();
    eventually("the second check", || checks() == 2).await;
    fake.answers(json!({
        "GET /configs": {"body": {"tun": {"enable": false}}}, "PUT /configs": {"delay_ms": 400}
    }));
    let newer = reload();
    eventually("the newer reload", || fake.reloads() == 3).await;
    older.await.unwrap().unwrap();
    assert_eq!(fake.reloads(), 3);
    fake.answers(json!({"GET /configs": {"body": {"tun": {"enable": true}}}}));
    newer.await.unwrap().unwrap();
    assert!(noctur.core_settings().tun());
    assert!(!seen(&mut events).iter().any(|e| off(e).is_some()));
}

// Guards against a core without root rights: the app would retry and show a puzzling reason, or show the
// same problem twice.
#[tokio::test]
async fn a_tun_the_core_may_not_create_is_reported_once() {
    let fake = Fake::new();
    fake.write_data("mihomo.yaml", WITH_TUN);
    let noctur = fake.open().await;
    let mut events = noctur.events();
    noctur.start_core().await.unwrap().await.unwrap().unwrap();
    fake.answers(json!({"GET /configs": {"body": {"tun": {"enable": false}}}}));
    fake.script(json!({"after": [DENIED]}));
    // The core prints the line for a change of one setting too; the reload that follows reports it.
    fake.say(DENIED);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(noctur.core_settings().tun());
    noctur.restart_core().await.unwrap();
    assert_eq!(next_event(&mut events, off).await, TunProblem::NotPermitted);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!seen(&mut events).iter().any(|e| off(e).is_some()));
    assert!(!noctur.core_settings().tun());
}

// Guards against a core that outlives the app: one that ignores the stop, one that is still starting, and
// one a late request would start.
#[tokio::test]
async fn nothing_survives_a_shutdown() {
    let fake = Fake::new();
    fake.script(json!({"ignore": ["INT", "TERM"]}));
    let mut options = fake.options();
    options.limits.stop.kill = Duration::from_secs(60);
    options.limits.stop.give_up = Duration::from_secs(60);
    let noctur = Noctur::open(options).await.unwrap();
    noctur.start_core().await.unwrap();
    let begin = Instant::now();
    tokio::join!(noctur.shut_down(), noctur.shut_down());
    assert!(begin.elapsed() < Duration::from_secs(2));
    assert_eq!(fake.alive(), 0);
    assert!(matches!(noctur.start_core().await.map(drop), Err(Error::ShuttingDown)));
    assert_eq!(noctur.restart_core().await, Ok(()));
    assert_eq!(fake.started().len(), 1);
}

// Guards against a restart that is between the old and the new core when the app quits.
#[tokio::test]
async fn a_restart_does_not_start_a_core_behind_a_shutdown() {
    let fake = Fake::new();
    fake.script(json!({"exit_delay_ms": 150}));
    let noctur = fake.open().await;
    noctur.start_core().await.unwrap();
    let restart = tokio::spawn({
        let noctur = noctur.clone();
        async move { noctur.restart_core().await }
    });
    eventually("the old core is stopping", || fake.count(is("signal")) == 1).await;
    noctur.shut_down().await;
    assert_eq!(restart.await.unwrap(), Ok(()));
    assert_eq!((fake.started().len(), fake.alive()), (1, 0));
}

// Guards against a second core next to one that a killed Noctur left behind, and against writing the
// settings while 1.5 uses them.
#[tokio::test]
async fn cores_of_other_runs_are_noticed() {
    let fake = Fake::new();
    let (mut older, older_socket) = fake.start().await;
    let mut options = fake.options();
    options.older_endpoints = vec![older_socket];
    assert_eq!(Noctur::open(options).await.map(drop), Err(Error::OlderVersionRuns));
    assert!(!fake.data().exists(), "the settings of the older version were touched");
    assert!(older.try_wait().unwrap().is_none());
    older.kill().await.unwrap();

    let endpoint = fake.open().await.paths().core_endpoint().to_owned();
    let mut leftover = tokio::process::Command::new(fake.program())
        .args(["-d", "/nonexistent", "-ext-ctl-unix"])
        .arg(&endpoint)
        .stdout(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    eventually("the leftover core listens", || listens(&endpoint)).await;
    let noctur = fake.open().await;
    let ended = tokio::time::timeout(Duration::from_secs(2), leftover.wait()).await;
    assert!(ended.is_ok(), "the leftover core still runs");
    noctur.start_core().await.unwrap();
    assert_eq!(fake.alive(), 1);
}
