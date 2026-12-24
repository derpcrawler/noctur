//! GNOME and the desktops made from it keep the proxy in GSettings, which most programs on other desktops
//! read too. KDE has a file of its own beside that, `kioslaverc`. Noctur writes GSettings where it is there,
//! and KDE's file as well on KDE.

use std::time::Duration;

use super::{Ours, Target};
use crate::error::Error;
use crate::noctur::Noctur;
use crate::run::Command;

const GNOME: &str = "org.gnome.system.proxy";
const KINDS: [&str; 3] = ["http", "https", "socks"];
/// The group of `kioslaverc`, and its keys beside the kinds' own.
const KDE_GROUP: &str = "Proxy Settings";
const KDE_KIND: &str = "ProxyType";
const KDE_SCRIPT: &str = "Proxy Config Script";
const KDE_OFF: &str = "0";
const KDE_MANUAL: &str = "1";
const KDE_PAC: &str = "2";

async fn run(noctur: &Noctur, program: &str, args: &[&str]) -> Result<String, Error> {
    let command = Command::new(program, args).limit(Some(Duration::from_secs(10)));
    Ok(noctur.runner.read(command).await?.trim().to_owned())
}

/// The tools of KDE Plasma 6 or 5, on KDE only.
fn kde_tools() -> Option<(&'static str, &'static str)> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if !desktop.split(':').any(|name| name.eq_ignore_ascii_case("KDE")) {
        return None;
    }
    let five = std::env::var("KDE_SESSION_VERSION").is_ok_and(|version| version == "5");
    Some(if five { ("kreadconfig5", "kwriteconfig5") } else { ("kreadconfig6", "kwriteconfig6") })
}

async fn kde_write(noctur: &Noctur, tool: &str, values: &[(&str, &str)]) -> Result<(), Error> {
    for (key, value) in values {
        run(noctur, tool, &["--file", "kioslaverc", "--group", KDE_GROUP, "--key", key, value]).await?;
    }
    // Programs that are open read the file again.
    let told =
        ["--type=signal", "/KIO/Scheduler", "org.kde.KIO.Scheduler.reparseSlaveConfiguration", "string:"];
    let _ = run(noctur, "dbus-send", &told).await;
    Ok(())
}

pub(super) async fn set(noctur: &Noctur, target: &Target) -> Result<(), Error> {
    let gnome = set_gnome(noctur, target).await;
    let Some((_, write)) = kde_tools() else { return gnome };
    // KDE can be without GSettings, and its own programs do not need it.
    if let Err(e) = gnome {
        noctur.log.note("System proxy", &format!("not set in GSettings: {e}"));
    }
    match target {
        Target::Proxy { host, port, bypass } => {
            let (web, socks) = (format!("http://{host} {port}"), format!("socks://{host} {port}"));
            let bypass = kde_bypass(bypass);
            let values = [
                ("httpProxy", web.as_str()),
                ("httpsProxy", &web),
                ("socksProxy", &socks),
                ("NoProxyFor", &bypass),
                (KDE_KIND, KDE_MANUAL),
            ];
            kde_write(noctur, write, &values).await
        }
        Target::Pac { url } => kde_write(noctur, write, &[(KDE_SCRIPT, url), (KDE_KIND, KDE_PAC)]).await,
    }
}

async fn set_gnome(noctur: &Noctur, target: &Target) -> Result<(), Error> {
    match target {
        Target::Proxy { host, port, bypass } => {
            for kind in KINDS {
                let part = format!("{GNOME}.{kind}");
                run(noctur, "gsettings", &["set", &part, "host", &text(host)]).await?;
                run(noctur, "gsettings", &["set", &part, "port", &port.to_string()]).await?;
            }
            run(noctur, "gsettings", &["set", GNOME, "ignore-hosts", &gnome_bypass(bypass)]).await?;
            // Last, so that nothing uses a proxy that is half written.
            run(noctur, "gsettings", &["set", GNOME, "mode", "'manual'"]).await?;
        }
        Target::Pac { url } => {
            run(noctur, "gsettings", &["set", GNOME, "autoconfig-url", &text(url)]).await?;
            run(noctur, "gsettings", &["set", GNOME, "mode", "'auto'"]).await?;
        }
    }
    Ok(())
}

pub(super) async fn clear(noctur: &Noctur, ours: &Ours) -> Result<(), Error> {
    // A desktop without GSettings has nothing to take back there. A failure there does not keep KDE's proxy
    // on, and is still told, so that the next start tries again.
    let gnome = clear_gnome(noctur, ours).await;
    match kde_tools() {
        Some((read, write)) => clear_kde(noctur, ours, read, write).await.and(gnome),
        None => gnome,
    }
}

async fn clear_kde(noctur: &Noctur, ours: &Ours, read: &str, write: &str) -> Result<(), Error> {
    let read = |key: &'static str| async move {
        run(noctur, read, &["--file", "kioslaverc", "--group", KDE_GROUP, "--key", key]).await
    };
    let is_ours = match read(KDE_KIND).await?.as_str() {
        KDE_MANUAL => {
            kde_address(&read("httpProxy").await?).is_some_and(|(host, port)| ours.proxy(host, port))
        }
        KDE_PAC => ours.pac(&read(KDE_SCRIPT).await?),
        _ => false,
    };
    if is_ours { kde_write(noctur, write, &[(KDE_KIND, KDE_OFF)]).await } else { Ok(()) }
}

async fn clear_gnome(noctur: &Noctur, ours: &Ours) -> Result<(), Error> {
    let read = |part: String, key: &'static str| async move {
        let value = run(noctur, "gsettings", &["get", &part, key]).await?;
        Ok::<_, Error>(value.trim_matches('\'').to_owned())
    };
    let mode = match read(GNOME.into(), "mode").await {
        Ok(mode) => mode,
        // Without GSettings or its proxy settings nothing can have been set.
        Err(_) => return Ok(()),
    };
    let is_ours = match mode.as_str() {
        "manual" => {
            let part = format!("{GNOME}.http");
            ours.proxy(&read(part.clone(), "host").await?, &read(part, "port").await?)
        }
        "auto" => ours.pac(&read(GNOME.into(), "autoconfig-url").await?),
        _ => false,
    };
    if is_ours {
        run(noctur, "gsettings", &["set", GNOME, "mode", "'none'"]).await?;
        // The tool reports no error when the service that writes for it is away, as at the end of a session.
        if read(GNOME.into(), "mode").await? != "none" {
            return Err(Error::System("the desktop did not take the change of the proxy".into()));
        }
    }
    Ok(())
}

/// Text as GSettings reads it.
fn text(value: &str) -> String {
    format!("'{}'", value.replace('\\', r"\\").replace('\'', r"\'"))
}

/// The hosts without the proxy, but for `<local>`, which only Windows and macOS know.
fn named(bypass: &[String]) -> impl Iterator<Item = &str> {
    bypass.iter().map(String::as_str).filter(|host| !host.starts_with('<'))
}

fn gnome_bypass(bypass: &[String]) -> String {
    let hosts: Vec<String> = named(bypass).map(text).collect();
    // An empty list needs its type.
    if hosts.is_empty() { "@as []".into() } else { format!("[{}]", hosts.join(", ")) }
}

/// KDE writes ".local" for what is "*.local" elsewhere.
fn kde_bypass(bypass: &[String]) -> String {
    named(bypass).map(|host| host.strip_prefix('*').unwrap_or(host)).collect::<Vec<_>>().join(",")
}

/// The host and the port in "http://127.0.0.1 7890", or with a colon as older versions write it.
fn kde_address(value: &str) -> Option<(&str, &str)> {
    let address = value.split_once("://").map_or(value, |(_, address)| address).trim_end_matches('/');
    address.rsplit_once([' ', ':'])
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a list of exceptions that GSettings refuses, which would leave the proxy off, and
    // against KDE's address not recognised as Noctur's, which would leave the proxy on after Quit.
    #[test]
    fn values_are_written_and_read_as_the_desktops_do() {
        let hosts = ["10.0.0.0/8", "*.local", "it's", "<local>"].map(String::from);
        assert_eq!(gnome_bypass(&hosts), r"['10.0.0.0/8', '*.local', 'it\'s']");
        assert_eq!(gnome_bypass(&[]), "@as []");
        assert_eq!(kde_bypass(&hosts), "10.0.0.0/8,.local,it's");
        assert_eq!(kde_address("http://127.0.0.1 7890"), Some(("127.0.0.1", "7890")));
        assert_eq!(kde_address("http://127.0.0.1:7890/"), Some(("127.0.0.1", "7890")));
        assert_eq!(kde_address(""), None);
    }
}
