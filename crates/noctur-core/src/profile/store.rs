//! Adding, changing, updating and removing profiles.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use super::subscription::{Download, Request, download};
use super::{ProfileItem, ProfileList, headers};
use crate::error::Error;
use crate::event::Event;
use crate::files::{core_path, is_core_config, lexical, remove_if_present, write_private};
use crate::noctur::Noctur;
use crate::settings::core::Mode;
use crate::yaml::Map;
use crate::yaml::parse_map;

/// A subscription the user adds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewSubscription {
    pub url: String,
    /// The name to use when the subscription has no title.
    pub name: Option<String>,
    pub user_agent: Option<String>,
    /// Download through Noctur's own proxy port.
    pub use_proxy: bool,
    /// Accept content that is not a mihomo config.
    pub skip_check: bool,
    /// Minutes between updates; a subscription that names its own interval wins.
    pub interval: i64,
    pub no_auto_update: bool,
}

impl Noctur {
    fn change_profiles<T>(&self, change: impl FnOnce(&mut ProfileList) -> T) -> Result<T, Error> {
        let result = self.edit_profiles(|map| {
            let mut list = ProfileList::read(map);
            let result = change(&mut list);
            (list.write(), result)
        })?;
        self.emit(Event::ProfilesChanged);
        Ok(result)
    }

    /// Downloads a subscription, adds it and switches to it. Returns its id.
    pub async fn add_subscription(self: &Arc<Self>, new: NewSubscription) -> Result<String, Error> {
        if !headers::is_web_link(&new.url) {
            return Err(Error::NotALink);
        }
        if self.profiles().items.iter().any(|item| item.url.as_ref() == Some(&new.url)) {
            return Err(Error::DuplicateProfile);
        }
        let named = new.name.is_some();
        let mut item = ProfileItem {
            id: self.new_id(),
            name: new.name.unwrap_or_else(|| "Remote File".into()),
            url: Some(new.url),
            user_agent: new.user_agent.filter(|agent| !agent.is_empty()),
            use_proxy: new.use_proxy,
            verify: !new.skip_check,
            interval: new.interval.max(0),
            auto_update: !new.no_auto_update,
            ..Default::default()
        };
        let download = self.download(&item).await?;
        download.apply(&mut item, named);
        self.add(item, &download.text).await
    }

    /// Adds a profile with this content and switches to it. Returns its id.
    pub async fn add_local_profile(self: &Arc<Self>, name: &str, text: &str) -> Result<String, Error> {
        let name = if name.is_empty() { "Local File" } else { name };
        let item = ProfileItem {
            id: self.new_id(),
            name: name.into(),
            verify: true,
            auto_update: true,
            updated: crate::cache::now_ms(),
            ..Default::default()
        };
        self.add(item, text).await
    }

    async fn add(self: &Arc<Self>, item: ProfileItem, text: &str) -> Result<String, Error> {
        let id = item.id.clone();
        write_private(&self.paths.profile(&id), text)?;
        self.change_profiles(|list| list.items.push(item))?;
        if let Err(e) = self.select_profile(&id).await {
            if matches!(e, Error::ProfileRejected(_)) {
                // A profile the core refuses is not kept, so adding it again once it is fixed is no
                // duplicate.
                self.change_profiles(|list| list.items.retain(|item| item.id != id))?;
                remove_if_present(&self.paths.profile(&id))?;
            }
            return Err(e);
        }
        Ok(id)
    }

    /// The time in hex, as in 1.5. Two profiles added in the same millisecond get different ones.
    fn new_id(&self) -> String {
        let list = self.profiles();
        let mut number = crate::cache::now_ms();
        while list.item(&format!("{number:x}")).is_some() {
            number += 1;
        }
        format!("{number:x}")
    }

    /// Downloads a subscription again. One that is deleted meanwhile stays deleted.
    pub async fn update_subscription(self: &Arc<Self>, id: &str) -> Result<(), Error> {
        let item = self.profiles().item(id).cloned().ok_or(Error::NoSuchProfile)?;
        let download = self.download(&item).await?;
        if self.profiles().item(id).is_none() {
            return Ok(());
        }
        self.set_profile_text(id, &download.text).await?;
        let exists = self.change_profiles(|list| {
            // The entry as it is now: the user may have changed it during the download.
            let item = list.items.iter_mut().find(|item| item.id == id);
            item.map(|item| download.apply(item, true)).is_some()
        })?;
        if !exists {
            remove_if_present(&self.paths.profile(id))?;
        } else if self.profiles().current.as_deref() == Some(id) {
            self.follow_profile_wishes().await?;
        }
        Ok(())
    }

    async fn download(&self, item: &ProfileItem) -> Result<Download, Error> {
        let url = item.url.as_deref().ok_or(Error::NotALink)?;
        // While Noctur is disconnected its port is closed, and the download goes out directly, also for a
        // subscription that asks for the proxy: when all its servers have changed, no connection comes up
        // any more, and a download that waited for one would never bring the new servers.
        let port = self.generated().and_then(|g| g.open_mixed_port()).filter(|_| item.use_proxy);
        let http = crate::http::client(port).map_err(|e| Error::File(e.to_string()))?;
        let own_agent = item.user_agent.clone().or_else(|| self.app_settings().user_agent());
        let device = self.device().await;
        let request = Request {
            http,
            url,
            own_agent,
            preferred: item.agent.as_deref(),
            version: &self.version,
            device,
        };
        let download = download(request).await?;
        if headers::is_web_page(&download.headers) {
            return Err(Error::NotAProfile(String::new()));
        }
        if item.verify {
            download.check()?;
        }
        Ok(download)
    }

    /// Saves what the user changed on a profile's entry.
    pub fn edit_profile(&self, changed: ProfileItem) -> Result<(), Error> {
        let found = self.change_profiles(|list| {
            let item = list.items.iter_mut().find(|item| item.id == changed.id);
            item.map(|item| *item = changed).is_some()
        })?;
        if found { Ok(()) } else { Err(Error::NoSuchProfile) }
    }

    /// Puts the profiles in this order. Ids that are missing keep their place after the others.
    pub fn order_profiles(&self, ids: &[String]) -> Result<(), Error> {
        self.change_profiles(|list| {
            let place = |item: &ProfileItem| ids.iter().position(|id| *id == item.id).unwrap_or(ids.len());
            list.items.sort_by_key(place);
        })
    }

    /// Switches to a profile. When the core refuses it, the previous one stays.
    pub async fn select_profile(self: &Arc<Self>, id: &str) -> Result<(), Error> {
        if self.profiles().item(id).is_none() {
            return Err(Error::NoSuchProfile);
        }
        let previous = self.change_profiles(|list| list.current.replace(id.to_owned()))?;
        if let Err(e) = self.apply_profile().await {
            self.change_profiles(|list| {
                if list.current.as_deref() == Some(id) {
                    list.current = previous;
                }
            })?;
            // The config on disk was built from the refused profile.
            let _ = self.generate();
            return Err(e);
        }
        self.follow_profile_wishes().await
    }

    /// Removes a profile with its files. When it was in use, the first of the others is used next.
    pub async fn remove_profile(self: &Arc<Self>, id: &str) -> Result<(), Error> {
        let was_current = self.change_profiles(|list| {
            list.items.retain(|item| item.id != id);
            let was_current = list.current.as_deref() == Some(id);
            if was_current {
                list.current = list.items.first().map(|item| item.id.clone());
            }
            was_current
        })?;
        remove_if_present(&self.paths.profile(id))?;
        remove_if_present(&self.paths.rule_changes(id))?;
        if was_current && let Err(e) = self.apply_profile().await {
            self.emit(Event::CoreFailed(e));
        }
        let folder = self.paths.work(Some(id));
        // On macOS the core makes folders there as root, which the user cannot empty. The profile is gone all
        // the same.
        if folder.is_dir()
            && let Err(e) = std::fs::remove_dir_all(&folder)
        {
            self.log.note("Profiles", &format!("{} stays: {e}", folder.display()));
        }
        Ok(())
    }

    /// Replaces a profile's content. Content the core refuses for the profile in use is not kept, and the
    /// running core is left alone then.
    pub async fn set_profile_text(self: &Arc<Self>, id: &str, text: &str) -> Result<(), Error> {
        self.write_and_apply(id, &self.paths.profile(id), text).await
    }

    /// Writes one of a profile's files. For the profile in use the core takes it over, and a file the core
    /// refuses is put back as it was; a profile removed meanwhile gets none back.
    async fn write_and_apply(self: &Arc<Self>, id: &str, file: &Path, text: &str) -> Result<(), Error> {
        if self.profiles().current.as_deref().unwrap_or("default") != id {
            return Ok(write_private(file, text)?);
        }
        let previous = std::fs::read_to_string(file).ok();
        write_private(file, text)?;
        if let Err(e) = self.apply_profile().await {
            match previous.filter(|_| id == "default" || self.profiles().item(id).is_some()) {
                Some(previous) => write_private(file, &previous)?,
                None => remove_if_present(file)?,
            }
            let _ = self.generate();
            return Err(e);
        }
        Ok(())
    }

    /// Has the core take over the current profile: by a reload, or by a restart when the user turned
    /// reloads off or the core does not answer. Before a restart the core checks the config, so an error
    /// here means that the running core goes on with its previous config.
    async fn apply_profile(self: &Arc<Self>) -> Result<(), Error> {
        if self.app_settings().hot_reload() {
            match self.reload_config().await {
                Ok(()) => return Ok(()),
                Err(Error::ProfileRejected(reason)) => return Err(Error::ProfileRejected(reason)),
                Err(_) => {}
            }
        }
        self.generate()?;
        // A missing core is reported by the start.
        if let Ok(program) = self.core_program().await {
            self.check_config(&program).await?;
        }
        if let Err(e) = self.restart_core().await {
            self.emit(Event::CoreFailed(e));
        }
        Ok(())
    }

    /// Settings a subscription decides for its user: no global mode, and whether groups start open.
    async fn follow_profile_wishes(self: &Arc<Self>) -> Result<(), Error> {
        let list = self.profiles();
        let Some(item) = list.current_item() else { return Ok(()) };
        if item.global_mode == Some(false) && self.core_settings().mode() == Mode::Global {
            self.set_mode(Mode::Rule).await?;
        }
        if let Some(expand) = item.expand_proxy_groups
            && self.app_settings().expand_proxy_groups() != Some(expand)
        {
            self.change_app_settings(&[("expandProxyGroups", expand)].into_iter().collect::<Map>())?;
        }
        Ok(())
    }

    /// The user's rule changes for a profile; empty when there are none.
    pub fn rule_changes(&self, id: &str) -> Result<String, Error> {
        match std::fs::read_to_string(self.paths.rule_changes(id)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            text => Ok(text?),
        }
    }

    /// Saves them. The core takes over those of the profile in use; changes it refuses are not kept.
    pub async fn set_rule_changes(self: &Arc<Self>, id: &str, text: &str) -> Result<(), Error> {
        parse_map(text)?;
        self.write_and_apply(id, &self.paths.rule_changes(id), text).await
    }

    /// Reads a provider's file. A path that is not absolute is in the core's work folder.
    pub fn provider_file(&self, path: &Path) -> Result<String, Error> {
        Ok(std::fs::read_to_string(self.provider_path(path)?)?)
    }

    pub fn set_provider_file(&self, path: &Path, text: &str) -> Result<(), Error> {
        let path = self.provider_path(path)?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        Ok(std::fs::write(path, text)?)
    }

    /// Where a provider's file may be, as the core allows it: in its work folder, or in a folder the user
    /// lists in Safe Paths. The path comes from the subscription, and the file is shown, saved and
    /// converted from here, so a path that leads anywhere else, or climbs out with "..", is refused.
    fn provider_path(&self, path: &Path) -> Result<PathBuf, Error> {
        let full = core_path(&self.work_folder(), path);
        if is_core_config(&self.work_folder(), &full) {
            return Err(Error::File(format!("{} is the core's own config", path.display())));
        }
        let safe = self.app_settings().safe_paths().into_iter().map(PathBuf::from);
        if std::iter::once(self.work_folder()).chain(safe).any(|folder| full.starts_with(lexical(&folder))) {
            Ok(full)
        } else {
            Err(Error::File(format!("{} is outside the core's folders", path.display())))
        }
    }

    /// The text of a rule set in the core's binary format. `behavior` comes from the subscription, so only
    /// the values the core knows are passed on.
    pub async fn read_binary_rules(&self, path: &Path, behavior: &str) -> Result<String, Error> {
        if !["domain", "ipcidr", "classical"].contains(&behavior) {
            return Err(Error::File(format!("unknown kind of rule set: {behavior}")));
        }
        let program = self.core_program().await?;
        let folder = self.paths.check();
        let target = folder.join(format!("rules-{:x}.txt", crate::cache::now_ms()));
        let converted = async {
            let mut command = tokio::process::Command::new(program);
            command.args(["convert-ruleset", behavior, "mrs"]).arg(self.provider_path(path)?).arg(&target);
            command.stdin(std::process::Stdio::null()).kill_on_drop(true);
            crate::run::hide_console(&mut command);
            let output = tokio::time::timeout(Duration::from_secs(60), command.output())
                .await
                .map_err(|_| Error::File("the core did not convert the rule set in time".into()))??;
            if !output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout).into_owned();
                return Err(Error::File(text));
            }
            Ok(std::fs::read_to_string(&target)?)
        }
        .await;
        let _ = std::fs::remove_file(&target);
        converted
    }
}
