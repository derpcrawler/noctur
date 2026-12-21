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
