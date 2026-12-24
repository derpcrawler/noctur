//! Adding, updating and changing profiles, with a web server on this computer and the fake core.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use noctur_core::error::DownloadProblem;
use noctur_core::profile::NewSubscription;
use noctur_core::settings::core::Mode;
use noctur_core::yaml::parse_map;
use noctur_core::{Error, Event, Noctur};
use serde_json::json;

use super::fake::{Fake, eventually, is};
use super::http::Response;
use super::server::Server;

const PROFILE: &str = "proxies:\n  - {name: a, type: socks5, server: 127.0.0.1, port: 1080}\n";
const LINKS: &str = "dmxlc3M6Ly91dWlkQGV4YW1wbGUuY29tOjQ0Mw==";
const REFUSED: &str = "level=error msg=\"bad proxy\"";

fn from(server: &Server) -> NewSubscription {
    NewSubscription { url: format!("{}/sub", server.address), ..Default::default() }
}

/// A data folder with a local profile in use and a subscription next to it.
async fn with_two_profiles(fake: &Fake, server: &Server) -> Arc<Noctur> {
    fake.write_data(
        "profile.yaml",
        &format!(
            "current: used\nitems:\n  - {{id: used, type: local, name: Used}}\n  - {{id: sub, type: remote, name: Sub, interval: 60, url: \"{}/sub\"}}\n",
            server.address
        ),
    );
    fake.write_data("profiles/used.yaml", "proxies: []\n");
    fake.write_data("profiles/sub.yaml", "proxies: []\n");
    fake.open().await
}

fn ids(noctur: &Noctur) -> Vec<String> {
    noctur.profiles().items.iter().map(|item| item.id.clone()).collect()
}

// Guards against a panel that does not know "noctur" (Remnawave by default) giving its users base64 links
// and an error, against asking three times at every update, and against a subscription that loses what its
// headers say.
#[tokio::test]
async fn a_subscription_is_asked_for_by_names_until_one_works() {
    let server = Server::start(|request| {
        if request.header("user-agent").is_some_and(|agent| agent.starts_with("mihomo")) {
            Response::new(200, PROFILE)
                .header("profile-title", "base64:0JzQvtC5IFZQTg==")
                .header("profile-update-interval", "12")
                .header("subscription-userinfo", "upload=1; download=2; total=3; expire=4")
                .header("support-url", "https://example.com/help")
        } else {
            Response::new(200, LINKS)
        }
    })
    .await;
    let fake = Fake::new();
    let noctur = fake.open().await;
    noctur.start_core().await.unwrap();
    let id = noctur.add_subscription(from(&server)).await.unwrap();
    assert_eq!(server.agents(), ["noctur/1.6.0", "mihomo noctur/1.6.0"]);
    let asked = server.requests()[0].clone();
    assert_eq!(asked.header("x-hwid").unwrap().len(), 16);
    let system = if cfg!(target_os = "macos") { "macOS" } else { "Linux" };
    assert_eq!(asked.header("x-device-os"), Some(system));

    let list = noctur.profiles();
    let item = list.current_item().unwrap();
    assert_eq!((item.id.as_str(), item.name.as_str(), item.interval), (id.as_str(), "Мой VPN", 720));
    assert_eq!(item.support_url.as_deref(), Some("https://example.com/help"));
    assert_eq!(noctur.profile_text(&id).unwrap(), PROFILE);
    assert_eq!(fake.reloads(), 1);

    noctur.update_subscription(&id).await.unwrap();
    assert_eq!(server.agents()[2..], ["mihomo noctur/1.6.0"]);
    assert_eq!(noctur.add_subscription(from(&server)).await, Err(Error::DuplicateProfile));
}

// Guards against problems of a subscription shown without their reason, against asking again where that
// cannot help, against an entry for a subscription that never worked, and against an answer that fills
// the memory.
#[tokio::test]
async fn problems_of_a_subscription_are_named() {
    async fn add(response: Response) -> (Result<String, Error>, usize) {
        let server = Server::start(move |_| response.clone()).await;
        let fake = Fake::new();
        let noctur = fake.open().await;
        let result = noctur.add_subscription(from(&server)).await;
        assert!(result.is_ok() || ids(&noctur).is_empty());
        (result, server.requests().len())
    }
    let status = |status| Err(Error::Download(DownloadProblem::Status(status)));
    assert_eq!(add(Response::new(404, "")).await, (status(404), 1));
    assert_eq!(add(Response::new(502, "")).await, (status(502), 1));
    assert_eq!(add(Response::new(403, "")).await, (status(403), 3));
    let limit = Response::new(200, PROFILE)
        .header("x-hwid-max-devices-reached", "true")
        .header("support-url", "https://example.com/help");
    let support = Some("https://example.com/help".to_owned());
    assert_eq!(add(limit).await, (Err(Error::DeviceLimit { support }), 1));
    assert!(matches!(add(Response::new(200, LINKS)).await, (Err(Error::NotAProfile(_)), 3)));
    let page = Response::new(200, "proxies: []").header("content-type", "text/html; charset=utf-8");
    assert!(matches!(add(page).await.0, Err(Error::NotAProfile(_))));
    // A server that answers without end would fill the memory.
    let endless = Response::new(200, vec![b'#'; 33 * 1024 * 1024]);
    assert_eq!(add(endless).await.0, Err(Error::Download(DownloadProblem::TooLarge)));

    let fake = Fake::new();
    let noctur = fake.open().await;
    let new = NewSubscription { url: "file:///etc/passwd".into(), ..Default::default() };
    assert_eq!(noctur.add_subscription(new).await, Err(Error::NotALink));
}

// Guards against a deleted subscription coming back, in use even, when its update was under way, and
// against an update undoing what the user changed meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn an_update_respects_what_happened_meanwhile() {
    let (asked, waiting) = std::sync::mpsc::channel::<()>();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let released = std::sync::Mutex::new(released);
    let server = Server::start(move |_| {
        asked.send(()).unwrap();
        tokio::task::block_in_place(|| released.lock().unwrap().recv().unwrap());
        Response::new(200, PROFILE)
    })
    .await;
    let fake = Fake::new();
    let noctur = with_two_profiles(&fake, &server).await;
    let update = || {
        let noctur = noctur.clone();
        tokio::spawn(async move { noctur.update_subscription("sub").await })
    };
    let running = update();
    tokio::task::block_in_place(|| waiting.recv().unwrap());
    let mut item = noctur.profiles().item("sub").unwrap().clone();
    item.interval = 1440;
    noctur.edit_profile(item).unwrap();
    release.send(()).unwrap();
    running.await.unwrap().unwrap();
    let item = noctur.profiles().item("sub").unwrap().clone();
    assert_eq!((item.interval, item.updated > 0), (1440, true));

    let running = update();
    tokio::task::block_in_place(|| waiting.recv().unwrap());
    noctur.remove_profile("sub").await.unwrap();
    release.send(()).unwrap();
    running.await.unwrap().unwrap();
    assert_eq!(ids(&noctur), ["used"]);
    assert_eq!(noctur.profiles().current.as_deref(), Some("used"));
    assert!(!fake.data().join("profiles/sub.yaml").exists());
}

// Guards against the same when the profile goes while the core reloads it.
#[tokio::test]
async fn a_profile_removed_during_its_reload_stays_removed() {
    let server = Server::start(|_| Response::new(200, PROFILE)).await;
    let fake = Fake::new();
    let noctur = with_two_profiles(&fake, &server).await;
    noctur.start_core().await.unwrap();
    noctur.select_profile("sub").await.unwrap();
    fake.answers(json!({"PUT /configs": {"delay_ms": 200}}));
    let reloads = fake.reloads();
    let running = tokio::spawn({
        let noctur = noctur.clone();
        async move { noctur.update_subscription("sub").await }
    });
    eventually("the reload", || fake.reloads() > reloads).await;
    noctur.remove_profile("sub").await.unwrap();
    running.await.unwrap().unwrap();
    assert_eq!(ids(&noctur), ["used"]);
    assert_eq!(noctur.profiles().current.as_deref(), Some("used"));
    assert!(!fake.data().join("profiles/sub.yaml").exists());
}

// Guards against a bad edit or update that replaces a working profile, or stops the running core: one the
// core refuses in a reload, one it refuses in the check before a restart, and one that is not YAML. Rule
// changes are held to the same.
#[tokio::test]
async fn content_the_core_refuses_is_not_kept() {
    let server = Server::start(|_| Response::new(200, PROFILE)).await;
    for hot_reload in [true, false] {
        let fake = Fake::new();
        let noctur = with_two_profiles(&fake, &server).await;
        let setting = parse_map(&format!("useHotReloadProfile: {hot_reload}")).unwrap();
        noctur.change_app_settings(&setting).unwrap();
        noctur.start_core().await.unwrap().await.unwrap().unwrap();
        fake.answers(json!({"PUT /configs": {"status": 400, "body": {"message": "bad proxy"}}}));
        fake.script(json!({"check_code": 1, "check_output": REFUSED}));

        let rejected = noctur.set_profile_text("used", "proxies: [1]\n").await;
        assert!(matches!(rejected, Err(Error::ProfileRejected(why)) if why.contains("bad proxy")));
        assert!(matches!(noctur.set_profile_text("used", "a: [").await, Err(Error::ProfileUnreadable(_))));
        assert_eq!(noctur.profile_text("used").unwrap(), "proxies: []\n");
        let rules = "prepend:\n  - DOMAIN,example.com,Nowhere\n";
        let rejected = noctur.set_rule_changes("used", rules).await;
        assert!(matches!(rejected, Err(Error::ProfileRejected(why)) if why.contains("bad proxy")));
        assert!(matches!(noctur.set_rule_changes("used", "a: [").await, Err(Error::ProfileUnreadable(_))));
        assert_eq!(noctur.rule_changes("used").unwrap(), "");
        let config = std::fs::read_to_string(fake.data().join("work/config.yaml")).unwrap();
        assert!(!config.contains("proxies"), "the config on disk still has the refused content");

        assert!(noctur.select_profile("sub").await.is_err());
        assert_eq!(noctur.profiles().current.as_deref(), Some("used"));
        assert_eq!((fake.started().len(), fake.alive()), (1, 1));
    }
}

// Guards against a user whose only profile stopped the core from starting and who cannot switch to a good
// one, since there is no core to reload it.
#[tokio::test]
async fn a_good_profile_starts_a_core_that_was_down() {
    let server = Server::start(|_| Response::new(200, PROFILE)).await;
    let fake = Fake::new();
    let noctur = with_two_profiles(&fake, &server).await;
    assert!(!noctur.core_is_running());
    noctur.select_profile("sub").await.unwrap();
    assert!(noctur.core_is_running());
    assert_eq!(noctur.profiles().current.as_deref(), Some("sub"));
}

// Guards against "Separate Work Directory per Profile" with which no profile can be chosen or added: the core
// refuses to reload a config from outside the folder it was started in, so another folder needs a restart.
#[tokio::test]
async fn a_profile_with_its_own_work_folder_gets_a_core_started_there() {
    let fake = Fake::new();
    fake.write_data("config.yaml", "sysProxy: {enable: true}\ndiffWorkDir: true\n");
    let list = "current: used\nitems:\n  - {id: used, type: local, name: A}\n  - {id: other, type: local, name: B}\n";
    fake.write_data("profile.yaml", list);
    let noctur = fake.open().await;
    noctur.start_core().await.unwrap().await.unwrap().unwrap();
    fake.answers(json!({"PUT /configs": {"status": 400, "body": {"message": "path is not subpath"}}}));
    noctur.select_profile("other").await.unwrap();
    assert_eq!((fake.started().len(), fake.alive(), fake.reloads()), (2, 1, 0));

    // In the same folder a reload is enough.
    fake.answers(json!({}));
    noctur.set_profile_text("other", "proxies: []\n").await.unwrap();
    assert_eq!((fake.started().len(), fake.reloads()), (2, 1));
}

// Guards against a removed profile that stays in use, and files it leaves behind: in 1.5 the work folder
// of the profile in use stayed after a reload, and its rule changes stay for good.
#[tokio::test]
async fn removing_the_profile_in_use_goes_on_with_another() {
    let server = Server::start(|_| Response::new(200, PROFILE)).await;
    let fake = Fake::new();
    fake.write_data("config.yaml", "sysProxy: {enable: true}\ndiffWorkDir: true\n");
    let noctur = with_two_profiles(&fake, &server).await;
    noctur.start_core().await.unwrap();
    assert!(fake.data().join("work/used/config.yaml").exists());
    noctur.set_rule_changes("used", "prepend: []\n").await.unwrap();
    assert!(fake.data().join("rules/used.yaml").exists());
    noctur.remove_profile("used").await.unwrap();
    assert!(!fake.data().join("rules/used.yaml").exists());
    assert_eq!(noctur.profiles().current.as_deref(), Some("sub"));
    assert!(!fake.data().join("work/used").exists());
    assert!(!fake.data().join("profiles/used.yaml").exists());
    assert!(fake.data().join("work/sub/config.yaml").exists());
    noctur.remove_profile("sub").await.unwrap();
    assert_eq!(noctur.profiles().current, None);
}

// Guards against a subscription that forbids the global mode still running in it, and one that only wants
// its groups open changing other settings.
#[tokio::test]
async fn a_subscription_decides_about_mode_and_groups() {
    let server = Server::start(|_| {
        Response::new(200, PROFILE).header("global-mode", "false").header("expand-proxy-groups", "true")
    })
    .await;
    let fake = Fake::new();
    let noctur = fake.open().await;
    noctur.change_core_settings(&parse_map("mode: global").unwrap()).await.unwrap();
    let before = noctur.app_settings();
    noctur.add_subscription(from(&server)).await.unwrap();
    assert_eq!(noctur.core_settings().mode(), Mode::Rule);
    assert_eq!(noctur.set_mode(Mode::Global).await, Err(Error::ModeForbidden));
    let mut expected = before;
    expected.0.set("expandProxyGroups", true);
    assert_eq!(noctur.app_settings(), expected);
}

// Guards against subscriptions that never update by themselves, updates before the core can carry them,
// and an update at every look.
#[tokio::test]
async fn due_subscriptions_update_by_themselves() {
    let count = Arc::new(AtomicUsize::new(0));
    let counter = count.clone();
    let server = Server::start(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
        Response::new(200, PROFILE)
    })
    .await;
    let fake = Fake::new();
    let noctur = with_two_profiles(&fake, &server).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(count.load(Ordering::SeqCst), 0);
    let mut events = noctur.events();
    noctur.start_core().await.unwrap();
    eventually("the update", || count.load(Ordering::SeqCst) == 1).await;
    super::fake::next_event(&mut events, |e| (*e == Event::ProfilesChanged).then_some(())).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert_eq!(noctur.profile_text("sub").unwrap(), PROFILE);
    assert_eq!(fake.count(is("start")), 1);
}

// Guards against a subscription whose provider path leads out of the core's folders, or to the core's own
// config: Noctur would show, save or convert that file.
#[tokio::test]
async fn a_provider_file_stays_in_the_cores_folders() {
    let fake = Fake::new();
    let noctur = fake.open().await;
    let outside = fake.path().join("outside.yaml");
    let config = std::path::PathBuf::from("./Config.yaml");
    for path in [std::path::PathBuf::from("../../outside.yaml"), outside.clone(), config] {
        assert!(matches!(noctur.set_provider_file(&path, "payload: []\n"), Err(Error::File(_))), "{path:?}");
        assert!(matches!(noctur.provider_file(&path), Err(Error::File(_))), "{path:?}");
    }
    assert!(!outside.exists());
    let inside = std::path::Path::new("rules/own.yaml");
    noctur.set_provider_file(inside, "payload: []\n").unwrap();
    assert_eq!(noctur.provider_file(inside).unwrap(), "payload: []\n");
}

// Guards against a subscription the core refuses staying in the list with its file, so that adding it
// again once the panel fixed it was refused as a duplicate.
#[tokio::test]
async fn a_refused_subscription_is_not_kept() {
    let server = Server::start(|_| Response::new(200, PROFILE)).await;
    let fake = Fake::new();
    let noctur = fake.open().await;
    noctur.start_core().await.unwrap();
    let files = || std::fs::read_dir(fake.data().join("profiles")).map_or(0, |files| files.count());
    let before = files();
    fake.answers(json!({"PUT /configs": {"status": 400, "body": {"message": "no"}}}));
    assert_eq!(noctur.add_subscription(from(&server)).await, Err(Error::ProfileRejected("no".into())));
    assert!(ids(&noctur).is_empty());
    assert_eq!(files(), before);
    fake.answers(json!({}));
    noctur.add_subscription(from(&server)).await.unwrap();
}

// Guards against a redirect that tells another server the address of the subscription, which is its secret, and
// against a panel with a device limit that refuses everyone who comes to it by way of a short link.
#[tokio::test]
async fn a_redirect_brings_the_device_and_not_the_address() {
    let next = Server::start(|_| Response::new(200, PROFILE)).await;
    let elsewhere = next.address.replace("127.0.0.1", "localhost") + "/file";
    let server = Server::start(move |_| Response::new(302, "").header("location", elsewhere.as_str())).await;
    let fake = Fake::new();
    let noctur = fake.open().await;
    let id = noctur.add_subscription(from(&server)).await.unwrap();
    assert_eq!(noctur.profile_text(&id).unwrap(), PROFILE);
    let asked = next.requests();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].header("referer").is_none() && asked[0].header("x-hwid").is_some());
    assert_eq!(asked[0].header("user-agent"), Some("noctur/1.6.0"));
}

// Guards against a redirect without end.
#[tokio::test]
async fn redirects_end() {
    let server = Server::start(|_| Response::new(302, "").header("location", "/sub")).await;
    let fake = Fake::new();
    let noctur = fake.open().await;
    let result = noctur.add_subscription(from(&server)).await;
    assert!(matches!(result, Err(Error::Download(DownloadProblem::Other(_)))), "{result:?}");
    assert_eq!(server.requests().len(), 11);
}

// Guards against a log that gives the subscription away to whoever gets to read it: its address is its
// secret, and a failed download names the address.
#[tokio::test]
async fn the_address_of_a_subscription_stays_out_of_the_log() {
    let fake = Fake::new();
    let list = "items:\n  - {id: sub, type: remote, name: Sub, interval: 60, url: \"http://127.0.0.1:1/sub/secret?token=secret\"}\n";
    fake.write_data("profile.yaml", list);
    let noctur = fake.open().await;
    noctur.start_core().await.unwrap();
    let log = || {
        let files = std::fs::read_dir(fake.data().join("logs")).unwrap().flatten();
        files.map(|file| std::fs::read_to_string(file.path()).unwrap()).collect::<String>()
    };
    eventually("the failed update", || log().contains("updating sub failed")).await;
    assert!(log().contains("127.0.0.1") && !log().contains("secret"), "{}", log());
}

// Guards against a subscription that has ended being asked for at every look, for which a panel can block the
// address; and against its pause holding up the user, or a new connection that may reach the server.
#[tokio::test]
async fn a_failing_subscription_is_asked_for_less_and_less() {
    let server = Server::start(|_| Response::new(404, "")).await;
    let fake = Fake::new();
    with_two_profiles(&fake, &server).await.shut_down().await;
    let mut options = fake.options();
    let hour = Duration::from_secs(60 * 60);
    options.limits.update_pauses = [Duration::from_millis(100), hour, hour];
    let noctur = Noctur::open(options).await.unwrap();
    let asked = || server.requests().len();
    let still = async |count: usize| {
        eventually("the next request", || asked() >= count).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(asked(), count);
    };
    noctur.start_core().await.unwrap();
    still(2).await;
    assert!(noctur.update_subscription("sub").await.is_err());
    still(3).await;
    noctur.connect().await.unwrap();
    still(5).await;
    noctur.disconnect().await.unwrap();
    still(7).await;
}
