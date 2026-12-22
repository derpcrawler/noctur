//! What a subscription's server learns about this computer. Panels count devices by the id, so it has to
//! be the one 1.5 sends, or the computer would take a second place.

#[cfg(not(target_os = "linux"))]
use std::time::Duration;

use sha2::{Digest, Sha256};

#[cfg(not(target_os = "linux"))]
use crate::run::Command;
use crate::run::Runner;

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// 16 hex digits that always are the same on this computer. They do not give away its serial number.
    pub id: String,
    pub system: &'static str,
    pub system_version: String,
    pub model: String,
}

impl Device {
    /// The headers of a subscription request.
    pub fn headers(&self) -> [(&'static str, &str); 4] {
        [
            ("x-hwid", &self.id),
            ("x-device-os", self.system),
            ("x-ver-os", &self.system_version),
            ("x-device-model", &self.model),
        ]
    }

    pub async fn read(runner: &dyn Runner) -> Self {
        #[cfg(target_os = "linux")]
        let facts = {
            let _ = runner;
            linux(|file| std::fs::read_to_string(file).unwrap_or_default())
        };
        #[cfg(not(target_os = "linux"))]
        let facts = if cfg!(windows) { windows(runner).await } else { mac(runner).await };
        let source = if facts.id.is_empty() { computer_name() } else { facts.id };
        let hash = Sha256::digest(source.as_bytes());
        Device {
            id: hash.iter().take(8).map(|byte| format!("{byte:02x}")).collect(),
            system: match () {
                () if cfg!(windows) => "Windows",
                () if cfg!(target_os = "linux") => "Linux",
                () => "macOS",
            },
            system_version: header_text(&facts.version),
            model: header_text(&facts.model),
        }
    }
}

struct Facts {
    id: String,
    version: String,
    model: String,
}

/// The machine's id and the distribution's names, from the files 1.5 reads.
#[cfg(target_os = "linux")]
fn linux(read: impl Fn(&str) -> String) -> Facts {
    let ids = ["/etc/machine-id", "/var/lib/dbus/machine-id"].map(&read);
    let id = ids.into_iter().map(|id| id.trim().to_owned()).find(|id| !id.is_empty());
    let release = read("/etc/os-release");
    let named = |name: &str| {
        let value = release.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix('='))?;
        Some(value.trim().trim_matches('"').to_owned()).filter(|value| !value.is_empty())
    };
    let (name, number) = (named("NAME"), named("VERSION_ID"));
    Facts {
        id: id.unwrap_or_default(),
        version: match (&name, number) {
            (Some(name), Some(number)) => format!("{name} {number}"),
            _ => name.clone().unwrap_or_else(|| read("/proc/sys/kernel/osrelease").trim().to_owned()),
        },
        model: named("PRETTY_NAME").or(name).unwrap_or_else(|| "Linux".into()),
    }
}

#[cfg(not(target_os = "linux"))]
async fn ask(runner: &dyn Runner, program: &str, args: &[&str]) -> String {
    let command = Command::new(program, args).limit(Some(Duration::from_secs(3)));
    runner.read(command).await.map(|text| text.trim().to_owned()).unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
async fn mac(runner: &dyn Runner) -> Facts {
    let registry = ask(runner, "/usr/sbin/ioreg", &["-rd1", "-c", "IOPlatformExpertDevice"]).await;
    let id = registry.lines().find_map(|line| {
        let (_, value) = line.split_once("\"IOPlatformUUID\"")?;
        value.split('"').nth(1).map(str::to_owned)
    });
    let model = ask(runner, "/usr/sbin/sysctl", &["-n", "hw.model"]).await;
    let chip = ask(runner, "/usr/sbin/sysctl", &["-n", "machdep.cpu.brand_string"]).await;
    let chip = chip.strip_prefix("Apple ").filter(|chip| chip.starts_with('M'));
    Facts {
        id: id.unwrap_or_default(),
        version: ask(runner, "/usr/bin/sw_vers", &["-productVersion"]).await,
        model: match chip {
            _ if model.is_empty() => "Mac".into(),
            Some(chip) => format!("{model} ({})", chip.trim()),
            None => model,
        },
    }
}

#[cfg(not(target_os = "linux"))]
async fn windows(runner: &dyn Runner) -> Facts {
    let machine =
        ask(runner, "reg", &["query", r"HKLM\SOFTWARE\Microsoft\Cryptography", "/v", "MachineGuid"]).await;
    let system = ask(runner, "reg", &["query", r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion"]).await;
    let build = registry_value(&system, "CurrentBuild").unwrap_or_default();
    let release = format!("10.0.{build}");
    let model = match registry_value(&system, "ProductName") {
        // Windows 11 still calls itself 10 there.
        Some(name) if build.parse::<u32>().is_ok_and(|b| b >= 22000) => {
            name.replace("Windows 10", "Windows 11")
        }
        Some(name) => name,
        None => format!("Windows {release}"),
    };
    Facts {
        id: registry_value(&machine, "MachineGuid").unwrap_or_default(),
        version: registry_value(&system, "DisplayVersion").unwrap_or(release),
        model,
    }
}

/// The text of `    Name    REG_SZ    value` in what `reg query` prints.
#[cfg(not(target_os = "linux"))]
fn registry_value(output: &str, name: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let value = line.trim().strip_prefix(name)?.trim_start().strip_prefix("REG_SZ")?.trim();
        (!value.is_empty()).then(|| value.to_owned())
    })
}

fn computer_name() -> String {
    ["COMPUTERNAME", "HOSTNAME", "USER"].iter().find_map(|name| std::env::var(name).ok()).unwrap_or_default()
}

/// A header can only hold printable ASCII.
fn header_text(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii() && !c.is_ascii_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against the panel counting this computer as a new device after the update from 1.5. The
    // expected id is what 1.5's code gives for the same registry output.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn the_id_is_the_one_of_1_5() {
        struct Canned;
        impl Runner for Canned {
            fn start(&self, _: Command) -> Result<(), crate::run::RunError> {
                unreachable!()
            }

            fn run(&self, command: Command) -> crate::run::Running<'_> {
                let text = match command.args.last().and_then(|a| a.to_str()).unwrap() {
                    "IOPlatformExpertDevice" => {
                        "+-o J514s\n    {\n      \"IOPlatformUUID\" = \"00000000-1111-2222-3333-444444444444\"\n    }\n"
                    }
                    "hw.model" => "Mac15,6\n",
                    "machdep.cpu.brand_string" => "Apple M3 Pro\n",
                    _ => "27.2\n",
                };
                let output = crate::run::Output { code: Some(0), stdout: text.into(), stderr: String::new() };
                Box::pin(async move { Ok(output) })
            }
        }
        let device = Device::read(&Canned).await;
        assert_eq!(device.id, "d16fe322fd5b8ed6");
        assert_eq!(device.model, "Mac15,6 (M3 Pro)");
        assert_eq!(device.system_version, "27.2");
    }

    // Guards against the panel counting a Linux computer as a new device after the update from 1.5, which
    // hashes the id without its line break.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_machine_id_is_read_as_1_5_reads_it() {
        let facts = linux(|file| match file {
            "/etc/machine-id" => "0123456789abcdef0123456789abcdef\n".into(),
            "/etc/os-release" => {
                "PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nNAME=\"Debian GNU/Linux\"\nVERSION_ID=\"13\"\n"
                    .into()
            }
            _ => String::new(),
        });
        assert_eq!(facts.id, "0123456789abcdef0123456789abcdef");
        assert_eq!(facts.version, "Debian GNU/Linux 13");
        assert_eq!(facts.model, "Debian GNU/Linux 13 (trixie)");
    }

    // Guards against Windows 11 reported as Windows 10, and values with spaces cut short.
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn registry_values_are_read() {
        let text = "\r\nHKEY_LOCAL_MACHINE\\X\r\n    ProductName    REG_SZ    Windows 10 Pro\r\n    CurrentBuildNumber    REG_SZ    1\r\n    CurrentBuild    REG_SZ    26100\r\n";
        assert_eq!(registry_value(text, "ProductName").as_deref(), Some("Windows 10 Pro"));
        assert_eq!(registry_value(text, "CurrentBuild").as_deref(), Some("26100"));
    }
}
