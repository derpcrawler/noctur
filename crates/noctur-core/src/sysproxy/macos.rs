//! macOS keeps proxy settings per network service (Wi-Fi, Ethernet and so on) and uses those of the
//! service that carries the traffic. Noctur sets every service, so a change from Wi-Fi to Ethernet keeps
//! the proxy, and takes it back from every service.

use std::time::Duration;

use super::{Ours, Target};
use crate::error::Error;
use crate::noctur::Noctur;
use crate::run::Command;

/// One kind of proxy of a service, by the names `networksetup` uses.
struct Kind {
    read: &'static str,
    write: &'static str,
    switch: &'static str,
}

const WEB: Kind = Kind { read: "-getwebproxy", write: "-setwebproxy", switch: "-setwebproxystate" };
const SECURE: Kind =
    Kind { read: "-getsecurewebproxy", write: "-setsecurewebproxy", switch: "-setsecurewebproxystate" };
const SOCKS: Kind = Kind {
    read: "-getsocksfirewallproxy",
    write: "-setsocksfirewallproxy",
    switch: "-setsocksfirewallproxystate",
};
const PROXIES: [Kind; 3] = [WEB, SECURE, SOCKS];
const PAC_READ: &str = "-getautoproxyurl";
const PAC_WRITE: &str = "-setautoproxyurl";
const PAC_SWITCH: &str = "-setautoproxystate";

async fn networksetup(noctur: &Noctur, args: &[&str]) -> Result<String, Error> {
    let command = Command::new("/usr/sbin/networksetup", args).limit(Some(Duration::from_secs(10)));
    Ok(noctur.runner.read(command).await?)
}

/// The services that are not disabled.
async fn services(noctur: &Noctur) -> Result<Vec<String>, Error> {
    let list = networksetup(noctur, &["-listallnetworkservices"]).await?;
    // The first line explains that an asterisk marks a disabled service.
    Ok(list
        .lines()
        .skip(1)
        .filter(|name| !name.is_empty() && !name.starts_with('*'))
        .map(str::to_owned)
        .collect())
}

/// Sets every service, also past one that refuses. That is an error only when the refusing service has an
/// address, so that traffic goes through it, or when no service took the proxy.
pub(super) async fn set(noctur: &Noctur, target: &Target) -> Result<(), Error> {
    let (mut taken, mut in_use, mut unused) = (false, None, None);
    for service in services(noctur).await? {
        let Err(e) = set_service(noctur, &service, target).await else {
            taken = true;
            continue;
        };
        noctur.log.note("System proxy", &format!("{service} refuses it: {e}"));
        let info = networksetup(noctur, &["-getinfo", &service]).await.unwrap_or_default();
        let has_address = !matches!(value(&info, "IP address"), "" | "none");
        *(if has_address { &mut in_use } else { &mut unused }) = Some(e);
    }
    in_use.or(unused.filter(|_| !taken)).map_or(Ok(()), Err)
}

async fn set_service(noctur: &Noctur, service: &str, target: &Target) -> Result<(), Error> {
    match target {
        Target::Proxy { host, port, bypass } => {
            for kind in PROXIES {
                networksetup(noctur, &[kind.write, service, host, &port.to_string()]).await?;
            }
            let mut args = vec!["-setproxybypassdomains", service];
            args.extend(bypass.iter().map(String::as_str));
            if bypass.is_empty() {
                args.push("Empty");
            }
            networksetup(noctur, &args).await?;
            // A PAC script would be used in place of the proxy.
            networksetup(noctur, &[PAC_SWITCH, service, "off"]).await?;
        }
        Target::Pac { url } => {
            networksetup(noctur, &[PAC_WRITE, service, url]).await?;
            for kind in PROXIES {
                networksetup(noctur, &[kind.switch, service, "off"]).await?;
            }
        }
    }
    Ok(())
}

pub(super) async fn clear(noctur: &Noctur, ours: &Ours) -> Result<(), Error> {
    let services = services(noctur).await?;
    // Read side by side, since a quit has little time.
    let reads = services.iter().map(|service| async move {
        let mut switches = Vec::new();
        for kind in PROXIES {
            let text = networksetup(noctur, &[kind.read, service]).await?;
            let is_ours = ours.proxy(value(&text, "Server"), value(&text, "Port"));
            if value(&text, "Enabled") == "Yes" && is_ours {
                switches.push(kind.switch);
            }
        }
        let text = networksetup(noctur, &[PAC_READ, service]).await?;
        if value(&text, "Enabled") == "Yes" && ours.pac(value(&text, "URL")) {
            switches.push(PAC_SWITCH);
        }
        Ok::<_, Error>((service, switches))
    });
    // One service that cannot be read or written does not keep the others on.
    let mut result = Ok(());
    for read in futures_util::future::join_all(reads).await {
        let (service, switches) = match read {
            Ok(read) => read,
            Err(e) => {
                result = Err(e);
                continue;
            }
        };
        for switch in switches {
            if let Err(e) = networksetup(noctur, &[switch, service, "off"]).await {
                result = Err(e);
            }
        }
    }
    result
}

/// The value in a line `Name: value`.
fn value<'a>(text: &'a str, name: &str) -> &'a str {
    text.lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
        .map(str::trim)
        .unwrap_or_default()
}
