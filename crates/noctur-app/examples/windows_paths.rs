//! Runs the paths behind Noctur's buttons that need a click, without the window, for test runs on a
//! Windows computer. Build it as the packaged app is built, with the feature `release`, so
//! that it works on the installed app's places, and run it with administrator rights, as the app runs,
//! while the app itself is not running:
//!
//!     windows_paths core [seconds]
//!         Starts the core as the app does (with the TUN when the settings have it on), then what the Core
//!         page's Download does: the newest mihomo on GitHub, downloaded and checked into the install
//!         folder's cores, and switched to. Then the firewall button's rules. Keeps the downloaded core
//!         `seconds` (60 unless given) so that traffic can be checked, then switches back to the built-in
//!         core, removes the downloaded one, and shuts down as the app does.
//!
//!     windows_paths firewall
//!         Only the firewall button's rules. Run without administrator rights it shows that a rule Windows
//!         refuses is reported.
//!
//!     windows_paths update
//!         What Update Noctur on Home does: the newest release (NOCTUR_UPDATE_API names a stand-in for
//!         GitHub), its installer downloaded and checked, and the update helper started; then it ends, as
//!         the app does, and the helper installs and opens the new version.
//!
//!     windows_paths system-core <program>...
//!         Whether each program may be used as the system core, and its folder as a trusted path; the cores found on this computer, and what a
//!         Noctur with the first program in its settings starts. Its data folder is a new one, so the installed
//!         app can go on running.
//!
//!     windows_paths pipe [seconds]
//!         Runs the built-in core for `seconds` (20 unless given) with a data folder and a pipe of its own, to
//!         try the pipe with and without administrator rights, and with its name taken. Prints what
//!         Noctur logged about cores of other runs. 1.5 is looked for at `noctur-core-test-older`.
//!
//!     windows_paths instance [seconds] [link]
//!         Starts as a copy of the app does, with the data folder and the pipe of `pipe`: the first copy prints
//!         every link it is handed for `seconds` (20 unless given), a later one hands over `link` and ends.
//!
//!     windows_paths open <file>
//!         Opens the file as Open File on a profile does: with the user's ordinary rights, also when this runs as
//!         administrator.
//!
//!     windows_paths provider-paths
//!         Which paths a downloaded provider may keep, by the names only Windows has for a place. Changes nothing.
//!
//! The places are the installed app's in C:\Program Files\Noctur (its core, its cores folder, and the app the
//! firewall rule and the helper name), not this program's own folder. Each step is printed with the time.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use noctur_core::Noctur;

fn say(text: impl std::fmt::Display) {
    println!("{} {text}", chrono::Local::now().format("%H:%M:%S%.3f"));
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread().enable_all().build() else {
        return std::process::ExitCode::FAILURE;
    };
    let done = runtime.block_on(async {
        let mut options = noctur_app::build_options();
        // The installed app's places, which the release build takes from its own path.
        let installed = PathBuf::from(r"C:\Program Files\Noctur");
        options.locations.executable = installed.join("Noctur.exe");
        options.locations.resources = installed.join("resources");
        options.locations.downloaded_cores = installed.join("cores");
        if args.first().map(String::as_str) == Some("system-core") {
            return system_core(options, &args[1..]).await;
        }
        if let [open, file] = &args[..]
            && open == "open"
        {
            noctur_app::open_file(file.as_ref());
            // It opens on a thread of its own.
            tokio::time::sleep(Duration::from_secs(5)).await;
            return Ok(());
        }
        if args.first().map(String::as_str) == Some("provider-paths") {
            provider_paths();
            return Ok(());
        }
        if args.first().map(String::as_str) == Some("pipe") {
            return pipe(options, args.get(1).and_then(|s| s.parse().ok()).unwrap_or(20)).await;
        }
        if args.first().map(String::as_str) == Some("instance") {
            let seconds = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(20);
            return instance(options, seconds, args.get(2).map(String::as_str)).await;
        }
        say(format!("data folder {}", options.locations.data.display()));
        let noctur = Noctur::open(options).await.map_err(|e| format!("open: {e}"))?;
        let done = match args.first().map(String::as_str) {
            Some("core") => core(&noctur, args.get(1).and_then(|s| s.parse().ok()).unwrap_or(60)).await,
            Some("update") => update(&noctur).await,
            Some("firewall") => noctur.set_up_firewall().await.map_err(|e| format!("set_up_firewall: {e}")),
            _ => Err("say core, firewall or update".into()),
        };
        noctur.shut_down().await;
        say("shut down");
        done
    });
    match done {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(problem) => {
            say(format!("FAILED: {problem}"));
            std::process::ExitCode::FAILURE
        }
    }
}

/// The places of a Noctur beside the installed one, with a name of its own.
fn set_apart(options: &mut noctur_core::Options) {
    options.locations.name = "noctur-core-test".into();
    options.locations.data = std::env::temp_dir().join("noctur-core-test");
    options.older_endpoints = vec![PathBuf::from(r"\\.\pipe\noctur-core-test-older\mihomo")];
}

/// Opens such a Noctur with a new data folder.
async fn open_apart(mut options: noctur_core::Options, settings: &str) -> Result<Arc<Noctur>, String> {
    set_apart(&mut options);
    let _ = std::fs::remove_dir_all(&options.locations.data);
    std::fs::create_dir_all(&options.locations.data).map_err(|e| e.to_string())?;
    std::fs::write(options.locations.data.join("config.yaml"), settings).map_err(|e| e.to_string())?;
    Noctur::open(options).await.map_err(|e| format!("open: {e}"))
}

async fn close_apart(noctur: Arc<Noctur>) -> Result<(), String> {
    noctur.shut_down().await;
    let _ = std::fs::remove_dir_all(noctur.paths().data());
    Ok(())
}

/// Runs the built-in core with a pipe of its own.
async fn pipe(options: noctur_core::Options, seconds: u64) -> Result<(), String> {
    let noctur = open_apart(options, "sysProxy: {enable: false}\nproxyMode: false\n").await?;
    let started = noctur.start_core().await.map(drop);
    say(format!("start {started:?}, pipe {}", noctur.paths().core_endpoint().display()));
    say(format!("Noctur itself reads {:?}", noctur.api().version().await));
    for file in std::fs::read_dir(noctur.paths().logs()).into_iter().flatten().flatten() {
        let log = std::fs::read_to_string(file.path()).unwrap_or_default();
        log.lines().filter(|line| line.contains("Manager")).for_each(|line| say(format!("log: {line}")));
    }
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    close_apart(noctur).await
}

/// The claim a copy of the app makes at its start.
async fn instance(mut options: noctur_core::Options, seconds: u64, link: Option<&str>) -> Result<(), String> {
    use noctur_core::platform::instance::Instance;
    set_apart(&mut options);
    let who =
        if noctur_core::platform::elevate::is_administrator() { "administrator" } else { "ordinary user" };
    match Instance::claim(&options.locations, link).await.map_err(|e| format!("claim, {who}: {e}"))? {
        Instance::Second => say(format!("later copy, {who}: handed over {link:?}")),
        Instance::First(mut first) => {
            say(format!("first copy, {who}"));
            let told = async {
                while let Some(link) = first.opened.recv().await {
                    say(format!("told {link:?}"));
                }
            };
            let _ = tokio::time::timeout(Duration::from_secs(seconds), told).await;
            say("first copy ends");
        }
    }
    Ok(())
}

/// Where a subscription's provider may be saved, by the names only Windows has for a place.
fn provider_paths() {
    let work = std::path::Path::new(r"C:\Users\u\AppData\Roaming\noctur\work");
    let refused = [
        "/config.yaml",
        r"\config.yaml",
        "/ui/index.html",
        "/geosite.dat",
        "C:config.yaml",
        "C:ui/x",
        "./UI./x",
        "ui::$INDEX_ALLOCATION/x",
        "rules/../config.yaml",
        r"c:\users\U\appdata\roaming\NOCTUR\work\ui\x",
    ];
    let kept = ["./rules/a.yaml", "/rules/a.yaml", r"rules\a.mrs", r"D:\rules\a.yaml"];
    for (paths, wanted) in [(&refused[..], false), (&kept[..], true)] {
        for path in paths {
            let allowed = noctur_core::files::is_download_place(work, path.as_ref());
            say(format!(
                "{} {path}: {}",
                if allowed == wanted { "ok" } else { "WRONG" },
                if allowed { "kept" } else { "refused" }
            ));
        }
    }
}

async fn system_core(options: noctur_core::Options, programs: &[String]) -> Result<(), String> {
    for program in programs {
        use noctur_core::platform::protected::{administrators_core, ordinary_programs_write};
        let safe = administrators_core(program.as_ref()).is_some();
        // As a trusted folder the other way round: only where the user's programs can write themselves.
        let trusted = std::path::Path::new(program).parent().is_some_and(ordinary_programs_write);
        let folder = if trusted { "kept" } else { "left out" };
        say(format!("{}, trusted folder {folder}: {program}", if safe { "allowed" } else { "refused" }));
    }
    let Some(first) = programs.first() else { return Ok(()) };
    let settings =
        format!("core: system\nsystemCorePath: '{first}'\nsysProxy: {{enable: false}}\nproxyMode: false\n");
    let noctur = open_apart(options, &settings).await?;
    let mut events = noctur.events();
    say(format!("found {:?}", noctur.find_cores()));
    let started = noctur.start_core().await.map(drop);
    let mut told = Vec::new();
    while let Ok(event) = events.try_recv() {
        told.extend(matches!(event, noctur_core::Event::SystemCoreRefused(_)).then(|| format!("{event:?}")));
    }
    say(format!("start {started:?}, Noctur's own core: {}, told {told:?}", noctur.app_settings().own_core()));
    close_apart(noctur).await
}

async fn core(noctur: &Arc<Noctur>, seconds: u64) -> Result<(), String> {
    let ready = noctur.start_core().await.map_err(|e| format!("start_core: {e}"))?;
    let _ = ready.await;
    say(format!("core started; versions {:?}", noctur.core_versions().await));
    let release = noctur.latest_core().await.map_err(|e| format!("latest_core: {e}"))?;
    say(format!("newest core {} ({} bytes)", release.version, release.size));
    noctur.download_core(&release).await.map_err(|e| format!("download_core: {e}"))?;
    let versions = noctur.core_versions().await;
    say(format!("downloaded and in use; versions {versions:?}"));
    if versions.active.as_deref() != Some(release.version.as_str()) {
        return Err("the downloaded core is not the one in use".into());
    }
    match noctur.set_up_firewall().await {
        Ok(()) => say("firewall rules made"),
        Err(e) => say(format!("firewall rules failed, reported: {e}")),
    }
    say(format!("keeping the downloaded core for {seconds} s"));
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    noctur.use_core(None).await.map_err(|e| format!("use_core(None): {e}"))?;
    say(format!("back on the built-in core; versions {:?}", noctur.core_versions().await));
    noctur.remove_core(&release.version).await.map_err(|e| format!("remove_core: {e}"))?;
    say(format!("downloaded core removed; versions {:?}", noctur.core_versions().await));
    Ok(())
}

async fn update(noctur: &Arc<Noctur>) -> Result<(), String> {
    let mut steps = noctur.events();
    tokio::spawn(async move {
        while let Ok(event) = steps.recv().await {
            if let noctur_core::Event::Update(step) = event {
                say(format!("update step {step:?}"));
            }
        }
    });
    let update = noctur.check_for_update().await.map_err(|e| format!("check_for_update: {e}"))?;
    let update = update.ok_or("no newer version offered")?;
    say(format!("offered {} (installer: {})", update.version, update.installable()));
    noctur.install_update(&update).await.map_err(|e| format!("install_update: {e}"))?;
    say("installer downloaded and checked; the update helper has started and waits for this program");
    Ok(())
}
