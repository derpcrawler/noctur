//! What happens to the data folder at each start, before anything else uses it.

use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::{SettingsFile, app, core, defaults};
use crate::config::ports::PORT_KEYS;
use crate::files::{make_private, write_private};
use crate::paths::Paths;
use crate::yaml::{Map, Node};

const GEO_FILES: [&str; 5] = ["country.mmdb", "geoip.metadb", "geoip.dat", "geosite.dat", "ASN.mmdb"];

/// The copy of the settings as the version before 1.6 left them.
const BEFORE: &str = "before-1.6";

/// The opened settings files.
pub struct Opened {
    pub app: SettingsFile,
    pub core: SettingsFile,
    pub profiles: SettingsFile,
}

/// Prepares the data folder and opens the settings.
pub fn prepare(paths: &Paths) -> io::Result<Opened> {
    let new_install = is_new_install(paths);
    copy_old_settings(paths)?;
    for folder in [paths.profiles(), paths.rules(), paths.work(None), paths.logs(), paths.check()] {
        std::fs::create_dir_all(folder)?;
    }
    if !paths.profile("default").exists() {
        write_private(&paths.profile("default"), defaults::EMPTY_PROFILE)?;
    }
    for folder in [paths.work(None), paths.check()] {
        copy_geo_files(&paths.bundled_files(), &folder)?;
    }

    let mut app = SettingsFile::open(paths.app_settings(), app::is_valid, defaults::app);
    let mut core = SettingsFile::open(paths.core_settings(), core::is_valid, defaults::core);
    let profiles = SettingsFile::open(paths.profile_list(), crate::profile::is_valid, defaults::profile_list);

    let filled = filled_core(core.map());
    let mut filled_app = filled_app(app.map(), core.map());
    if new_install {
        filled_app.set(app::CHOOSE_HOME, true);
    }
    if filled != *core.map() || !paths.core_settings().exists() {
        core.save(filled)?;
    }
    if filled_app != *app.map() || !paths.app_settings().exists() {
        app.save(filled_app)?;
    }

    let days = app::AppSettings(app.map().clone()).max_log_days();
    remove_old_files(paths, days);
    Ok(Opened { app, core, profiles })
}

/// Whether no version of Noctur has kept settings here.
fn is_new_install(paths: &Paths) -> bool {
    let app = paths.app_settings();
    ![app.with_extension("yaml.backup"), app, paths.profile_list()].iter().any(|file| file.exists())
}

/// Copies the geo files the app brings along into a work folder that does not have them.
pub fn copy_geo_files(from: &Path, to: &Path) -> io::Result<()> {
    for name in GEO_FILES {
        let (source, target) = (from.join(name), to.join(name));
        if source.exists() && !target.exists() {
            std::fs::copy(source, target)?;
        }
    }
    Ok(())
}

/// Copies the settings of the version before 1.6 once, before anything is written. An install that
/// started with 1.6 gets an empty folder, which marks the copy as done.
fn copy_old_settings(paths: &Paths) -> io::Result<()> {
    let done = paths.data().join(BEFORE);
    if done.exists() {
        return Ok(());
    }
    let unfinished = paths.data().join(format!("{BEFORE}.tmp"));
    if unfinished.exists() {
        std::fs::remove_dir_all(&unfinished)?;
    }
    std::fs::create_dir_all(unfinished.join("rules"))?;
    make_private(&unfinished);
    for file in [paths.app_settings(), paths.core_settings(), paths.profile_list()] {
        if let (true, Some(name)) = (file.is_file(), file.file_name()) {
            std::fs::copy(&file, unfinished.join(name))?;
        }
    }
    if let Ok(entries) = std::fs::read_dir(paths.rules()) {
        for entry in entries.flatten().filter(|e| e.path().is_file()) {
            std::fs::copy(entry.path(), unfinished.join("rules").join(entry.file_name()))?;
        }
    }
    std::fs::rename(unfinished, done)
}

/// Core settings with the keys a newer version added, without the ones the core no longer knows.
fn filled_core(saved: &Map) -> Map {
    let mut map = saved.clone();
    add_missing(&mut map, defaults::core());
    map.remove("external-controller-pipe");
    map.remove("external-controller-unix");
    map
}

fn filled_app(saved: &Map, core: &Map) -> Map {
    let mut map = saved.clone();
    let defaults = defaults::core();
    if !map.contains("customPorts") {
        // Ports follow the profile unless set in Settings. A port saved with another value than the
        // default was set by the user, so it stays theirs.
        let custom: Vec<Node> = PORT_KEYS
            .into_iter()
            .filter(|key| core.get(key).is_some_and(|port| port.as_i64() != defaults.i64(key)))
            .map(Node::from)
            .collect();
        map.set("customPorts", Node::Seq(custom));
    }
    if !map.contains("proxyMode") {
        // Before proxyMode existed, sysProxy.enable was the switch itself.
        let on = map.at(&["sysProxy", "enable"]).and_then(Node::as_bool).unwrap_or(false);
        map.set("proxyMode", on);
        if let Some(proxy) = map.map_mut("sysProxy") {
            proxy.set("enable", true);
        }
    }
    add_missing(&mut map, defaults::app());
    map
}

fn add_missing(map: &mut Map, defaults: Map) {
    for (key, value) in defaults.iter() {
        if !map.contains(key) {
            map.set(key, value.clone());
        }
    }
}

/// Removes update packages older versions left in the data folder, and logs past their time.
fn remove_old_files(paths: &Paths, log_days: i64) {
    let files = |folder: &Path| {
        std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>()
    };
    for file in files(paths.data()) {
        if file.extension().is_some_and(|e| e == "exe" || e == "pkg" || e == "7z") {
            let _ = std::fs::remove_file(file);
        }
    }
    let keep = Duration::from_secs(u64::try_from(log_days).unwrap_or(0).saturating_mul(24 * 60 * 60));
    for file in files(&paths.logs()) {
        // The time of the last line, so that a file's name does not have to be understood.
        let written = file.metadata().and_then(|meta| meta.modified());
        if written.is_ok_and(|at| SystemTime::now().duration_since(at).is_ok_and(|age| age > keep)) {
            let _ = std::fs::remove_file(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Locations;
    use std::path::PathBuf;

    struct Fixture {
        _dir: tempfile::TempDir,
        data: PathBuf,
        paths: Paths,
    }

    fn fixture(files: &[(&str, &str)]) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        for (name, text) in files {
            let path = data.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let paths = Paths::prepare(Locations {
            name: "noctur-test".into(),
            data: data.clone(),
            resources: dir.path().join("resources"),
            downloaded_cores: dir.path().join("cores"),
            executable: dir.path().join("app"),
            temporary: dir.path().into(),
            tasks: dir.path().join("tasks"),
        })
        .unwrap();
        Fixture { _dir: dir, data, paths }
    }

    const OLD_APP: &str = "sysProxy:\n  enable: true\nfutureKey: {a: 1}\n";
    const OLD_CORE: &str = "mixed-port: 7000\ntun:\n  enable: true\nexternal-controller-unix: /tmp/x\n";

    // Guards against a user who cannot go back to 1.5, and against the copy being replaced later by
    // settings 1.6 has already changed.
    #[test]
    fn the_settings_before_1_6_are_copied_once() {
        let f = fixture(&[
            ("config.yaml", OLD_APP),
            ("mihomo.yaml", OLD_CORE),
            ("profile.yaml", "items: []\n"),
            ("rules/a.yaml", "prepend: []\n"),
        ]);
        prepare(&f.paths).unwrap();
        prepare(&f.paths).unwrap();
        let copy = |name: &str| std::fs::read_to_string(f.data.join("before-1.6").join(name)).unwrap();
        assert_eq!(copy("config.yaml"), OLD_APP);
        assert_eq!(copy("mihomo.yaml"), OLD_CORE);
        assert_eq!(copy("rules/a.yaml"), "prepend: []\n");

        let fresh = fixture(&[]);
        prepare(&fresh.paths).unwrap();
        prepare(&fresh.paths).unwrap();
        assert!(!fresh.data.join("before-1.6/config.yaml").exists());
    }

    // Guards against a start that turns the connection off, gives the user's port to the profile, or
    // drops a setting another version wrote.
    #[test]
    fn a_start_keeps_what_the_user_set() {
        let f = fixture(&[("config.yaml", OLD_APP), ("mihomo.yaml", OLD_CORE)]);
        prepare(&f.paths).unwrap();
        let opened = prepare(&f.paths).unwrap();
        let app = app::AppSettings(opened.app.map().clone());
        assert_eq!(app.custom_ports(), ["mixed-port"]);
        assert!(app.proxy_mode() && app.sys_proxy().enable);
        assert_eq!(app.0.at(&["futureKey", "a"]).unwrap().as_i64(), Some(1));
        assert!(app.hot_reload());
        let core = core::CoreSettings(opened.core.map().clone());
        assert!(core.tun());
        assert_eq!(core.0.i64("mixed-port"), Some(7000));
        assert_eq!(core.mode(), core::Mode::Rule);
        assert!(!core.0.contains("external-controller-unix"));
    }

    // Guards against the question of the first start put to someone who has used Noctur, or lost before it is answered.
    #[test]
    fn only_a_new_install_asks_how_home_looks() {
        let asks = |f: &Fixture| prepare(&f.paths).unwrap().app.map().truthy(app::CHOOSE_HOME);
        let new = fixture(&[]);
        assert!(asks(&new) && asks(&new));
        for used in ["config.yaml", "config.yaml.backup"] {
            assert!(!asks(&fixture(&[(used, OLD_APP)])), "{used}");
        }
        assert!(!asks(&fixture(&[("profile.yaml", "items: []\n")])));
    }

    // Guards against a system proxy that was off before proxyMode existed turning itself on.
    #[test]
    fn an_old_switch_that_was_off_stays_off() {
        let f = fixture(&[("config.yaml", "sysProxy:\n  enable: false\n")]);
        let app = app::AppSettings(prepare(&f.paths).unwrap().app.map().clone());
        assert!(!app.proxy_mode() && app.sys_proxy().enable);
    }

    // Guards against logs filling the disk, and against removing today's.
    #[test]
    fn old_logs_and_packages_go() {
        let f = fixture(&[
            ("logs/2020-1-5.log", "old"),
            ("logs/2099-1-1.log", "new"),
            ("Noctur_1.5.5_arm64.pkg", ""),
            ("notes.txt", ""),
        ]);
        let week_ago = SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60);
        std::fs::File::open(f.data.join("logs/2020-1-5.log")).unwrap().set_modified(week_ago).unwrap();
        prepare(&f.paths).unwrap();
        assert!(!f.data.join("logs/2020-1-5.log").exists());
        assert!(f.data.join("logs/2099-1-1.log").exists());
        assert!(!f.data.join("Noctur_1.5.5_arm64.pkg").exists());
        assert!(f.data.join("notes.txt").exists());
    }

    // Guards against a hand-written "keep logs 0 days" removing every log, today's too, at each start.
    #[test]
    fn todays_logs_stay_whatever_the_setting() {
        let f = fixture(&[
            ("config.yaml", "sysProxy: {enable: false}\nmaxLogDays: 0\n"),
            ("logs/2099-1-1.log", "new"),
        ]);
        prepare(&f.paths).unwrap();
        assert!(f.data.join("logs/2099-1-1.log").exists());
    }
}
