//! Downloading cores, with a local server in place of GitHub and without root.

use std::io::Write;
use std::sync::{Arc, Mutex};

use noctur_core::error::DownloadProblem;
use noctur_core::update::UpdateStep;
use noctur_core::{Error, Event, Noctur};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::fake::{Fake, eventually};
use super::http::{Request, Response};
use super::mac::Mac;
use super::server::Server;

const VERSION: &str = "v1.19.99";
const CORE: &str = "#!/bin/sh\necho \"Mihomo Meta v1.19.99 darwin arm64\"\n";

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn packed() -> Vec<u8> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(CORE.as_bytes()).unwrap();
    gz.finish().unwrap()
}

/// A release whose file has this digest.
async fn github(digest: String) -> Server {
    github_sized(digest, packed().len()).await
}

/// A release whose file has this digest and, by GitHub's word, this size.
async fn github_sized(digest: String, size: usize) -> Server {
    Server::start(move |request: &Request| {
        if request.path().ends_with("/releases/latest") {
            let processor = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64-v1" };
            let host = request.header("host").unwrap();
            Response::new(
                200,
                json!({"tag_name": VERSION, "assets": [{
                    "name": format!("mihomo-darwin-{processor}-{VERSION}.gz"),
                    "browser_download_url": format!("http://{host}/core.gz"),
                    "digest": format!("sha256:{digest}"),
                    "size": size
                }]})
                .to_string(),
            )
        } else {
            Response::new(200, packed())
        }
    })
    .await
}

async fn open(fake: &Fake, mac: &Arc<Mac>, github: &Server) -> Arc<Noctur> {
    let mut options = fake.options();
    options.runner = mac.clone();
    options.github = github.address.clone();
    Noctur::open(options).await.unwrap()
}

fn leftovers(fake: &Fake) -> usize {
    std::fs::read_dir(fake.data().join("tmp")).map(Iterator::count).unwrap_or(0)
}

// Guards against a declined password prompt that leaves files or a changed setting behind or blocks the next
// attempt, a second download next to the first, and a script that checks the wrong file.
#[tokio::test]
async fn a_core_is_downloaded_installed_and_used() {
    let (fake, mac, github) = (Fake::new(), Mac::new(&[]), github(sha256(&packed())).await);
    let noctur = open(&fake, &mac, &github).await;
    let release = noctur.latest_core().await.unwrap();

    // Left by a download that was cut off.
    fake.write_data("tmp/core-1/mihomo", "");
    mac.answer_scripts(|_| Err("execution error: User canceled. (-128)".into()));
    assert_eq!(noctur.download_core(&release).await, Err(Error::Declined));
    assert_eq!((leftovers(&fake), noctur.app_settings().downloaded_core()), (0, None));

    // The part that runs as root is tested by itself (core/install.rs). Here its result is put in place.
    let cores = fake.path().join("cores");
    std::fs::create_dir(&cores).unwrap();
    std::os::unix::fs::symlink(fake.resources().join("sidecar/control"), cores.join("control")).unwrap();
    let (program, target) = (fake.program(), cores.join("mihomo-v1.19.99"));
    let scripts = Arc::new(Mutex::new(Vec::new()));
    let seen = scripts.clone();
    mac.answer_scripts(move |script| {
        seen.lock().unwrap().push(script.to_owned());
        std::os::unix::fs::symlink(std::fs::canonicalize(&program).unwrap(), &target).unwrap();
        Ok(String::new())
    });
    let (first, second) = tokio::join!(noctur.download_core(&release), noctur.download_core(&release));
    assert_eq!((first, second), (Ok(()), Err(Error::Busy)));
    let script = scripts.lock().unwrap().join("");
    assert!(script.contains(&sha256(CORE.as_bytes())) && script.contains("administrator privileges"));
    assert_eq!(leftovers(&fake), 0);

    // The release says one version and the file another.
    let mut other = release.clone();
    other.version = "v1.19.98".into();
    assert!(matches!(noctur.download_core(&other).await, Err(Error::System(_))));
    assert_eq!(scripts.lock().unwrap().len(), 1);

    let versions = noctur.core_versions().await;
    assert_eq!(versions.active.as_deref(), Some(VERSION));
    assert_eq!(versions.built_in.as_deref(), Some("v1.19.35"));
    assert!(noctur.core_is_running());
    // A core that refuses the config does not become the one in use while the other goes on.
    fake.script(json!({"check_code": 1, "check_output": "level=error msg=\"no\"\n"}));
    assert!(matches!(noctur.use_core(None).await, Err(Error::ProfileRejected(_))));
    assert_eq!(noctur.core_versions().await.active.as_deref(), Some(VERSION));
    fake.script(json!({}));
    noctur.use_core(None).await.unwrap();
    assert_eq!(noctur.core_versions().await.active, None);
    assert!(matches!(noctur.use_core(Some("v9.9.9")).await, Err(Error::CoreMissing(_))));
}

// Guards against installing a file that is not the published one.
#[tokio::test]
async fn a_download_with_another_digest_is_refused() {
    let (fake, mac, github) = (Fake::new(), Mac::new(&[]), github(sha256(b"something else")).await);
    let noctur = open(&fake, &mac, &github).await;
    let release = noctur.latest_core().await.unwrap();
    assert_eq!(noctur.download_core(&release).await, Err(Error::WrongChecksum));
    assert_eq!(leftovers(&fake), 0);
}

// Guards against a download that goes on past the size GitHub gives for the file, filling the disk.
#[tokio::test]
async fn a_download_larger_than_its_release_is_stopped() {
    let (fake, mac) = (Fake::new(), Mac::new(&[]));
    let github = github_sized(sha256(&packed()), packed().len() - 1).await;
    let noctur = open(&fake, &mac, &github).await;
    let release = noctur.latest_core().await.unwrap();
    assert_eq!(noctur.download_core(&release).await, Err(Error::Download(DownloadProblem::TooLarge)));
    assert_eq!(leftovers(&fake), 0);
}

// Guards against GitHub being out of reach where it is blocked although the proxy is on, and against a
// proxy that does not work blocking the direct way.
#[tokio::test]
async fn github_is_asked_through_the_proxy_first() {
    let (fake, mac, github) = (Fake::new(), Mac::new(&[]), github(sha256(&packed())).await);
    let proxy = Server::start(|_| Response::new(200, json!({"tag_name": "v0.0.1"}).to_string())).await;
    let port = proxy.address.rsplit(':').next().unwrap().to_owned();
    fake.write_data("config.yaml", "sysProxy: {enable: false}\nproxyMode: true\n");
    fake.write_data("profiles/default.yaml", &format!("mixed-port: {port}\n"));
    let noctur = open(&fake, &mac, &github).await;
    noctur.start_core().await.unwrap();

    assert!(noctur.latest_core().await.is_err(), "the proxy's answer has no file");
    assert!(proxy.requests()[0].target.starts_with(&github.address));
    assert_eq!(github.requests().len(), 0);

    drop(proxy);
    eventually("the proxy is gone", || std::net::TcpStream::connect(format!("127.0.0.1:{port}")).is_err())
        .await;
    assert_eq!(noctur.latest_core().await.unwrap().version, VERSION);
}

/// Releases of Noctur as GitHub lists them, newest first: a tag, whether it is a pre-release and whether it
/// is a draft. "latest" is GitHub's latest release, the newest that is neither.
async fn releases(list: &[(&'static str, bool, bool)]) -> Server {
    let list = list.to_vec();
    Server::start(move |request: &Request| {
        let host = request.header("host").unwrap();
        let release = |&(tag, prerelease, draft): &(&str, bool, bool)| {
            let version = tag.trim_start_matches('v');
            let assets: Vec<_> = ["arm64.pkg", "x64-setup.exe"]
                .map(|suffix| {
                    json!({
                        "name": format!("Noctur_{version}_{suffix}"),
                        "browser_download_url": format!("http://{host}/package"),
                        "digest": format!("sha256:{}", "a".repeat(64))
                    })
                })
                .into();
            json!({"tag_name": tag, "prerelease": prerelease, "draft": draft, "html_url": "", "assets": assets})
        };
        match request.path() {
            "/repos/derpcrawler/noctur/releases" => {
                Response::new(200, serde_json::Value::from(list.iter().map(release).collect::<Vec<_>>()).to_string())
            }
            "/repos/derpcrawler/noctur/releases/latest" => match list.iter().find(|(_, pre, draft)| !pre && !draft) {
                Some(latest) => Response::new(200, release(latest).to_string()),
                None => Response::new(404, "{}"),
            },
            _ => Response::new(404, "{}"),
        }
    })
    .await
}

/// The version an app of `version` is offered by these releases.
async fn offered_to(version: &str, list: &[(&'static str, bool, bool)]) -> Option<String> {
    let (fake, mac, github) = (Fake::new(), Mac::new(&[]), releases(list).await);
    let mut options = fake.options();
    options.runner = mac.clone();
    options.github = github.address.clone();
    options.version = version.into();
    let noctur = Noctur::open(options).await.unwrap();
    let update = noctur.check_for_update().await.unwrap();
    update.map(|update| {
        assert!(update.installable(), "{}", update.version);
        update.version
    })
}

const BETA: bool = true;
const DRAFT: bool = true;

// Guards against a beta that reads only GitHub's latest release, which is never a pre-release: it would
// never see the next beta, and would wait for the final version.
#[tokio::test]
async fn a_beta_is_offered_the_next_beta_and_the_final_version() {
    let next = [("v1.6.0-beta.2", BETA, false), ("v1.5.5", false, false)];
    assert_eq!(offered_to("1.6.0-beta.1", &next).await.as_deref(), Some("1.6.0-beta.2"));
    let last = [("v1.6.0", false, false), ("v1.6.0-beta.2", BETA, false), ("v1.5.5", false, false)];
    assert_eq!(offered_to("1.6.0-beta.2", &last).await.as_deref(), Some("1.6.0"));
}

// Guards against a final version that installs a beta, newer by its numbers.
#[tokio::test]
async fn a_final_version_is_never_offered_a_beta() {
    let list = [("v1.6.1-beta.1", BETA, false), ("v1.6.1-rc.1", false, false), ("v1.6.0", false, false)];
    assert_eq!(offered_to("1.6.0", &list).await, None);
}

// Guards against versions sorted as text, where beta.10 comes before beta.9 and is never offered.
#[tokio::test]
async fn beta_10_comes_after_beta_9() {
    let list = [("v1.6.0-beta.9", BETA, false), ("v1.6.0-beta.10", BETA, false)];
    assert_eq!(offered_to("1.6.0-beta.9", &list).await.as_deref(), Some("1.6.0-beta.10"));
}

// Guards against offering a draft, which is not published and whose files may change.
#[tokio::test]
async fn a_draft_is_never_offered() {
    let list = [("v1.6.0-beta.3", BETA, DRAFT), ("v1.6.0-beta.2", BETA, false)];
    assert_eq!(offered_to("1.6.0-beta.1", &list).await.as_deref(), Some("1.6.0-beta.2"));
}

/// A list of releases that grows, and with it a Noctur that was offered beta 2 before beta 3 came.
async fn offered_beta_2(
    then: impl Fn(&Request) -> Response + Send + Sync + 'static,
) -> (Fake, Arc<Noctur>, Server) {
    let (fake, mac) = (Fake::new(), Mac::new(&[]));
    let asked = std::sync::atomic::AtomicBool::new(false);
    let github = Server::start(move |request: &Request| {
        if asked.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return then(request);
        }
        beta(request, "2", true)
    })
    .await;
    let mut options = fake.options();
    options.runner = mac;
    options.github = github.address.clone();
    options.version = "1.6.0-beta.1".into();
    let noctur = Noctur::open(options).await.unwrap();
    (fake, noctur, github)
}

/// A list with one beta, with or without its files.
fn beta(request: &Request, number: &str, files: bool) -> Response {
    let host = request.header("host").unwrap();
    let assets: Vec<_> = ["arm64.pkg", "x64-setup.exe"]
        .iter()
        .filter(|_| files)
        .map(|suffix| {
            json!({
                "name": format!("Noctur_1.6.0-beta.{number}_{suffix}"),
                "browser_download_url": format!("http://{host}/package"),
                "digest": format!("sha256:{}", "a".repeat(64))
            })
        })
        .collect();
    let release = json!({"tag_name": format!("v1.6.0-beta.{number}"), "prerelease": true, "assets": assets});
    Response::new(200, json!([release]).to_string())
}

// Guards against an update that installs the version of an old offer, hours after a newer one came. Guards
// also against an update that cannot go on because GitHub does not answer, or answers with a release whose
// files are still on their way.
#[tokio::test]
async fn an_old_offer_becomes_the_newest_version() {
    type Answer = fn(&Request) -> Response;
    let cases: [(Answer, &str); 3] = [
        (|request| beta(request, "3", true), "1.6.0-beta.3"),
        (|request| beta(request, "3", false), "1.6.0-beta.2"),
        (|_| Response::new(500, ""), "1.6.0-beta.2"),
    ];
    for (then, expected) in cases {
        let (_fake, noctur, _github) = offered_beta_2(then).await;
        let offer = noctur.check_for_update().await.unwrap().unwrap();
        assert_eq!(offer.version, "1.6.0-beta.2");
        assert_eq!(noctur.newest_update(&offer).await.unwrap().version, expected);
    }
}

fn app_release(digest: String) -> impl Fn(&Request) -> Response {
    move |request| {
        if request.path() == "/repos/derpcrawler/noctur/releases/latest" {
            let host = request.header("host").unwrap();
            let asset = json!({
                "name": "Noctur_1.7.0_arm64.pkg",
                "browser_download_url": format!("http://{host}/pkg"),
                "digest": format!("sha256:{digest}")
            });
            Response::new(200, json!({"tag_name": "v1.7.0", "html_url": "", "assets": [asset]}).to_string())
        } else {
            Response::new(200, "package")
        }
    }
}

// Guards against an update that ends without a running app: the new copy has to wait for this one. Guards
// also against a declined password or a wrong file that reports success, and packages left on the disk.
#[tokio::test]
async fn an_update_installs_and_opens_the_new_version() {
    let (fake, mac) = (Fake::new(), Mac::new(&[]));
    let github = Server::start(app_release(sha256(b"package"))).await;
    let noctur = open(&fake, &mac, &github).await;
    let update = noctur.check_for_update().await.unwrap().unwrap();
    assert!(update.installable() && update.version == "1.7.0");

    mac.answer_scripts(|_| Err("execution error: User canceled. (-128)".into()));
    assert_eq!(noctur.install_update(&update).await, Err(Error::Declined));
    mac.answer_scripts(|_| Err("execution error: (12)".into()));
    assert_eq!(noctur.install_update(&update).await, Err(Error::WrongChecksum));
    assert!(mac.started.lock().unwrap().is_empty());

    let mut events = noctur.events();
    let updates = fake.data().join("updates");
    let folder = updates.clone();
    mac.answer_scripts(move |script| {
        assert!(script.contains(&sha256(b"package")));
        assert_eq!(std::fs::read(folder.join("Noctur_1.7.0_arm64.pkg")).unwrap(), b"package");
        Ok(String::new())
    });
    noctur.install_update(&update).await.unwrap();
    let expected = format!(
        "/usr/bin/open -n {}/Noctur.app --args --noctur-after-pid={}",
        fake.path().display(),
        std::process::id()
    );
    assert_eq!(mac.started.lock().unwrap()[..], [expected]);
    let steps = super::fake::seen(&mut events);
    assert!(steps.contains(&Event::Update(UpdateStep::Downloading(100))));
    assert!(steps.contains(&Event::Update(UpdateStep::Confirm)));
    assert_eq!(std::fs::read_dir(updates).unwrap().count(), 0);
}

// Guards against a package that was altered on the way staying where it could be opened.
#[tokio::test]
async fn an_altered_update_is_removed() {
    let (fake, mac) = (Fake::new(), Mac::new(&[]));
    let github = Server::start(app_release(sha256(b"the real package"))).await;
    let noctur = open(&fake, &mac, &github).await;
    let update = noctur.check_for_update().await.unwrap().unwrap();
    assert_eq!(noctur.install_update(&update).await, Err(Error::WrongChecksum));
    assert_eq!(std::fs::read_dir(fake.data().join("updates")).unwrap().count(), 0);
}

// Guards against a Cancel that does nothing or leaves half a package. The package is held back until the
// test lets it go, after Cancel, so the download is always under way when Cancel comes. A fixed wait that
// blocked the server's thread made it a draw: the download's task, woken by Cancel, could only run once the
// package had come too, and then took either.
#[tokio::test(flavor = "multi_thread")]
async fn an_update_can_be_cancelled_while_it_downloads() {
    let (fake, mac) = (Fake::new(), Mac::new(&[]));
    let answer = app_release(sha256(b"package"));
    let (release, held) = std::sync::mpsc::channel::<()>();
    let held = Mutex::new(held);
    let github = Server::start(move |request| {
        if request.path() == "/pkg" {
            // Until the test lets it go, or ends; at most 10 s, so that a fault cannot hang the run. Out of
            // the runtime's way: a worker blocked here kept the download's task, woken by Cancel, from running.
            let _ = tokio::task::block_in_place(|| {
                held.lock().unwrap().recv_timeout(std::time::Duration::from_secs(10))
            });
        }
        answer(request)
    })
    .await;
    let noctur = open(&fake, &mac, &github).await;
    let update = noctur.check_for_update().await.unwrap().unwrap();
    let installing = tokio::spawn({
        let (noctur, update) = (noctur.clone(), update.clone());
        async move { noctur.install_update(&update).await }
    });
    eventually("the download", || github.requests().len() == 2).await;
    noctur.cancel_update();
    let ended = tokio::time::timeout(std::time::Duration::from_secs(5), installing).await;
    drop(release);
    assert!(matches!(ended, Ok(Ok(Err(Error::Cancelled)))), "{ended:?}");
    assert_eq!(std::fs::read_dir(fake.data().join("updates")).unwrap().count(), 0);
}
