//! What a subscription's server learns about this computer. Panels count devices by the id, so it has to
//! be the one 1.5 sends, or the computer would take a second place.

use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::run::{Command, Runner};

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
        let facts = if cfg!(windows) { windows(runner).await } else { mac(runner).await };
        let source = if facts.id.is_empty() { computer_name() } else { facts.id };
        let hash = Sha256::digest(source.as_bytes());
        Device {
            id: hash.iter().take(8).map(|byte| format!("{byte:02x}")).collect(),
            system: if cfg!(windows) { "Windows" } else { "macOS" },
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

async fn ask(runner: &dyn Runner, program: &str, args: &[&str]) -> String {
    let command = Command::new(program, args).limit(Some(Duration::from_secs(3)));
    runner.read(command).await.map(|text| text.trim().to_owned()).unwrap_or_default()
}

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

    // Guards against Windows 11 reported as Windows 10, and values with spaces cut short.
    #[test]
    fn registry_values_are_read() {
        let text = "\r\nHKEY_LOCAL_MACHINE\\X\r\n    ProductName    REG_SZ    Windows 10 Pro\r\n    CurrentBuildNumber    REG_SZ    1\r\n    CurrentBuild    REG_SZ    26100\r\n";
        assert_eq!(registry_value(text, "ProductName").as_deref(), Some("Windows 10 Pro"));
        assert_eq!(registry_value(text, "CurrentBuild").as_deref(), Some("26100"));
    }
}
