//! What the pages do with the running core: choosing servers, the mode, delay tests and the address tiles.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::address::{self, AddressInfo, LookupError};
use crate::api::{CoreApi, Group, delay_test_limit, groups};
use crate::cache::SeenAddress;
use crate::error::Error;
use crate::noctur::{Noctur, lock};
use crate::settings::core::Mode;
use crate::yaml::Map;

/// The shortest time between two delay tests that start by themselves.
const AUTOMATIC_TEST_GAP: Duration = Duration::from_secs(10);

impl Noctur {
    /// The core's API, for requests that need nothing else.
    pub fn api(&self) -> &CoreApi {
        &self.api
    }

    /// The groups to show, with their members.
    pub async fn groups(&self) -> Result<Vec<Group>, Error> {
        let generated = self.generated();
        let empty = Map::new();
        let config = generated.as_ref().map_or(&empty, |generated| &generated.config);
        Ok(groups(&self.api, self.core_settings().mode(), config, &self.delays).await?)
    }

    /// Has a group use a server. Open connections of the group are closed, unless the user turned that off,
    /// so that they move to the new server.
    pub async fn select_proxy(&self, group: &str, member: &str) -> Result<(), Error> {
        self.api.select(group, member).await?;
        if self.app_settings().closes_connections() {
            self.api.close_connections_through(group).await?;
        }
        Ok(())
    }

    /// Changes between rule, global and direct. A subscription can forbid the global mode.
    pub async fn set_mode(self: &Arc<Self>, mode: Mode) -> Result<(), Error> {
        if mode == Mode::Global
            && self.profiles().current_item().is_some_and(|item| item.global_mode == Some(false))
        {
            return Err(Error::ModeForbidden);
        }
        self.change_core_settings(&[("mode", mode.name())].into_iter().collect::<Map>()).await?;
        if self.app_settings().closes_connections() && self.core_is_running() {
            self.api.close_all_connections().await?;
        }
        Ok(())
    }

    /// Tests one server and remembers the result.
    pub async fn test_proxy(
        &self,
        name: &str,
        provider: Option<&str>,
        url: Option<&str>,
    ) -> Result<u32, Error> {
        let (url, limit) = self.delay_test(url);
        let delay = self.api.test_proxy(name, provider, url.as_deref(), limit).await?;
        self.delays.remember([(name, delay)]);
        Ok(delay)
    }

    /// Tests every member of a group and remembers the results.
    pub async fn test_group(&self, name: &str, url: Option<&str>) -> Result<HashMap<String, u32>, Error> {
        let (url, limit) = self.delay_test(url);
        let delays = self.api.test_group(name, url.as_deref(), limit).await?;
        self.delays.remember(delays.iter().map(|(name, delay)| (name.as_str(), *delay)));
        Ok(delays)
    }

    fn delay_test(&self, url: Option<&str>) -> (Option<String>, u64) {
        let app = self.app_settings();
        let url = url.map(str::to_owned).or_else(|| app.delay_test_url());
        (url, delay_test_limit(app.delay_test_timeout_ms()))
    }

    /// Whether a delay test nobody asked for may start now, such as the one after a core start. It counts as
    /// started then. Tests a person starts do not ask.
    pub fn may_test_by_itself(&self) -> bool {
        let mut last = lock(&self.automatic_test);
        let free = last.is_none_or(|last: Instant| last.elapsed() >= AUTOMATIC_TEST_GAP);
        if free {
            *last = Some(Instant::now());
        }
        free
    }

    /// Looks up the address sites see without the proxy.
    pub async fn your_ip(&self) -> Result<AddressInfo, LookupError> {
        address::your_ip(&self.address_client()?).await
    }

    /// Looks up the address sites see behind the proxy, and keeps it for `server`, the one in use.
    pub async fn proxy_ip(&self, server: &str) -> Result<AddressInfo, LookupError> {
        let info = address::proxy_ip(&self.address_client()?).await?;
        self.addresses.remember(server, info.clone());
        Ok(info)
    }

    /// The IPv6 address of either side; None when there is none.
    pub async fn ipv6(&self, proxied: bool) -> Option<String> {
        address::ipv6(&self.address_client().ok()?, proxied).await
    }

    /// Keeps the IPv6 line of the proxy address seen with this server; it comes by a request of its own.
    pub fn keep_proxy_ipv6(&self, server: &str, ipv6: String) {
        if let Some(mut seen) = self.addresses.get(server) {
            seen.info.ipv6 = Some(ipv6);
            self.addresses.remember(server, seen.info);
        }
    }

    /// The last proxy address seen with this server, to show until a new lookup has ended.
    pub fn last_proxy_ip(&self, server: &str) -> Option<SeenAddress> {
        self.addresses.get(server)
    }

    /// A client that takes the way of any other app: through the system proxy while that is on. With the
    /// TUN nothing special is needed.
    fn address_client(&self) -> Result<reqwest::Client, LookupError> {
        let port = self.generated().and_then(|g| g.open_mixed_port()).filter(|_| self.writes_system_proxy());
        crate::http::client(port).map_err(|e| LookupError(crate::http::describe(&e)))
    }
}
