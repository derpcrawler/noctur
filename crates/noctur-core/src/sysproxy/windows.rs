//! Windows, through sysproxy-rs, which also covers dial-up and VPN connections.

use sysproxy::{Autoproxy, Sysproxy};

use super::{Ours, Target};
use crate::error::Error;
use crate::noctur::Noctur;

fn failed(e: sysproxy::Error) -> Error {
    Error::File(format!("the system proxy could not be changed: {e}"))
}

async fn blocking(work: impl FnOnce() -> Result<(), Error> + Send + 'static) -> Result<(), Error> {
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| Err(Error::File(e.to_string())))
}

pub(super) async fn set(noctur: &Noctur, target: &Target) -> Result<(), Error> {
    if !noctur.runner.allows(&format!("system proxy: {target:?}")) {
        return Ok(());
    }
    let target = target.clone();
    blocking(move || match target {
        Target::Proxy { host, port, bypass } => {
            Sysproxy { enable: true, host, port, bypass: bypass.join(";") }.set_system_proxy().map_err(failed)
        }
        Target::Pac { url } => Autoproxy { enable: true, url }.set_auto_proxy().map_err(failed),
    })
    .await
}

pub(super) async fn clear(noctur: &Noctur, ours: &Ours) -> Result<(), Error> {
    if !noctur.runner.allows("system proxy: off") {
        return Ok(());
    }
    let ours = ours.clone();
    blocking(move || {
        let proxy = Sysproxy::get_system_proxy().map_err(failed)?;
        let pac = Autoproxy::get_auto_proxy().map_err(failed)?;
        let proxy = proxy.enable && ours.proxy(&proxy.host, &proxy.port.to_string());
        if proxy || (pac.enable && ours.pac(&pac.url)) {
            // One setting holds both, so this switches off either.
            Sysproxy::default().set_system_proxy().map_err(failed)?;
        }
        Ok(())
    })
    .await
}
