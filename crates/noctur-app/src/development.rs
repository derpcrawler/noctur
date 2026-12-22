//! What makes this a development build, the kind every build is unless the cargo feature `release` makes
//! the packaged app (`release.rs`, `this_build.rs`).
//!
//! The Mac this runs on usually has an installed Noctur that carries its network. So a development build
//! has a name and a data folder of its own, its own proxy port, no TUN, and a runner that writes down the
//! commands that would change the system and starts none of them. Connect with System Proxy then works in
//! every way except that the system does not use the port.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use noctur_core::paths::Locations;
use noctur_core::run::{Command, Output, RunError, Runner, Running, SystemRunner};
use noctur_core::yaml::{Map, parse_map};
use noctur_core::{Error, Noctur, Options};

const NAME: &str = "noctur-dev";
/// The name Windows knows this build by, for its notifications; the installed Noctur is
/// `app.noctur.desktop`, as 1.5. Windows shows them only once the name is registered.
#[cfg_attr(not(windows), expect(dead_code))]
pub const APP_ID: &str = "app.noctur.development";

/// Programs that only read: what a subscription learns about this computer.
const READERS: [&str; 5] = ["ioreg", "sysctl", "sw_vers", "reg", "reg.exe"];

pub fn options() -> Options {
    let home = std::env::home_dir().unwrap_or_default();
    let base = home.join(if cfg!(windows) {
        "AppData/Roaming"
    } else if cfg!(target_os = "linux") {
        ".config"
    } else {
        "Library/Application Support"
    });
    let data = std::env::var_os("NOCTUR_DATA").map_or_else(|| base.join(NAME), PathBuf::from);
    // The core and the geo files of 1.5's source folder, beside this one. A build from a git worktree elsewhere
    // gets the folder from scripts/dev-app.sh.
    let resources = option_env!("NOCTUR_DESKTOP_EXTRA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../noctur-desktop/extra"),
        PathBuf::from,
    );
    let resources = std::env::var_os("NOCTUR_RESOURCES").map_or(resources, PathBuf::from);
    let locations = Locations {
        name: NAME.into(),
        resources: resources.canonicalize().unwrap_or(resources),
        downloaded_cores: data.join("cores"),
        executable: std::env::current_exe().unwrap_or_default(),
        temporary: std::env::temp_dir(),
        tasks: data.join("tasks"),
        data,
    };
    let mut options = Options::new(locations, env!("CARGO_PKG_VERSION"));
    options.runner = Arc::new(Recorder);
    options
}

/// The scheme of links meant for this build. `noctur://` and the others stay with the installed Noctur.
const SCHEME: &str = "noctur-dev://";

/// A link as the library reads it.
pub fn link(link: &str) -> String {
    match link.strip_prefix(SCHEME) {
        Some(rest) => format!("noctur://{rest}"),
        None => link.to_owned(),
    }
}

/// Its own proxy port, whatever the profile says, and no other: the installed Noctur has the usual ones.
/// Before the core starts.
pub async fn prepare(noctur: &Arc<Noctur>) -> Result<(), Error> {
    let patch = |text: &str| -> Result<Map, Error> { Ok(parse_map(text)?) };
    let ports =
        patch("customPorts: [mixed-port, port, socks-port, redir-port, tproxy-port]\ncontrolTun: true")?;
    noctur.change_app_settings(&ports)?;
    let patch = patch(
        "{mixed-port: 17890, port: 0, socks-port: 0, redir-port: 0, tproxy-port: 0, tun: {enable: false}}",
    )?;
    noctur.change_core_settings(&patch).await
}

struct Recorder;

impl Runner for Recorder {
    fn run(&self, command: Command) -> Running<'_> {
        let program = Path::new(&command.program).file_name().unwrap_or_default().to_string_lossy();
        if READERS.contains(&program.as_ref()) {
            return SystemRunner.run(command);
        }
        note(&command);
        Box::pin(async { Ok(Output { code: Some(0), ..Output::default() }) })
    }

    fn start(&self, command: Command) -> Result<(), RunError> {
        // "Restart App" opens this build again.
        if command.program == "/usr/bin/open" {
            return SystemRunner.start(command);
        }
        note(&command);
        Ok(())
    }

    fn allows(&self, change: &str) -> bool {
        eprintln!("not run: {change}");
        false
    }
}

fn note(command: &Command) {
    let words: Vec<_> = command.args.iter().map(|arg| arg.to_string_lossy()).collect();
    eprintln!("not run: {} {}", command.program.to_string_lossy(), words.join(" "));
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a development build that changes the Mac's network or asks for a password.
    #[tokio::test]
    async fn commands_that_change_the_system_are_not_started() {
        let folder = std::env::temp_dir().join(format!("noctur-dev-test-{}", std::process::id()));
        let touch = Command::new("/usr/bin/touch", [&folder]);
        assert!(Recorder.run(touch.clone()).await.unwrap().ok());
        Recorder.start(touch).unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!folder.exists());
    }
}
