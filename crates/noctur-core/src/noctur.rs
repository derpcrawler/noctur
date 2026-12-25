//! The library's one public type. It has a method per action; what happens by itself arrives as events.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tokio::sync::{Notify, OnceCell, broadcast};

use crate::api::{ApiError, CoreApi, Stream, Streams};
use crate::cache::{AddressCache, DelayCache, now_ms};
use crate::config::{Generated, LogLevel, Sources, generate, keep_providers_apart, ports};
use crate::connection::Connection;
use crate::core::leftover::check_older_version;
use crate::core::log::Log;
use crate::core::providers::{ProviderTracker, ProviderWait};
use crate::core::supervisor::{Ready, Supervisor};
use crate::core::tun_check::TunCheck;
use crate::error::Error;
use crate::event::Event;
use crate::files::{CORE_CONFIG, write_private};
use crate::limits::Limits;
use crate::paths::{Locations, Paths};
use crate::platform::network::{Interface, interfaces};
use crate::profile::{Device, ProfileList, updater};
use crate::resume;
use crate::run::{Runner, SystemRunner};
use crate::settings::app::AppSettings;
use crate::settings::core::CoreSettings;
use crate::settings::{SettingsFile, defaults, startup};
use crate::sysproxy::SysProxy;
use crate::yaml::{Map, Node, parse_map};

type Interfaces = Arc<dyn Fn() -> Vec<Interface> + Send + Sync>;

/// What the app passes in at start.
pub struct Options {
    pub locations: Locations,
    /// The app's own version.
    pub version: String,
    /// The core sockets of Noctur 1.5, which must not run at the same time.
    pub older_endpoints: Vec<PathBuf>,
    /// Where releases are asked for.
    pub github: String,
    /// Noctur's own releases, as "owner/name".
    pub update_repository: String,
    pub runner: Arc<dyn Runner>,
    /// Tells which network interfaces are up.
    pub interfaces: Interfaces,
    pub limits: Limits,
}

impl Options {
    pub fn new(locations: Locations, version: impl Into<String>) -> Self {
        Options {
            locations,
            version: version.into(),
            older_endpoints: Vec::new(),
            github: "https://api.github.com".into(),
            update_repository: "derpcrawler/noctur".into(),
            runner: Arc::new(SystemRunner),
            interfaces: Arc::new(interfaces),
            limits: Limits::default(),
        }
    }
}

pub struct Noctur {
    pub(crate) paths: Paths,
    pub(crate) version: String,
    pub(crate) github: String,
    pub(crate) update_repository: String,
    pub(crate) runner: Arc<dyn Runner>,
    pub(crate) interfaces: Interfaces,
    pub(crate) limits: Limits,
    pub(crate) log: Arc<Log>,

    app: Mutex<SettingsFile>,
    core: Mutex<SettingsFile>,
    profiles: Mutex<SettingsFile>,
    /// The config the core was last given. The lock is held while a new one is built and written.
    generated: Mutex<Option<Arc<Generated>>>,

    pub(crate) api: CoreApi,
    pub(crate) streams: Streams,
    pub(crate) delays: DelayCache,
    pub(crate) addresses: AddressCache,
    pub(crate) supervisor: Supervisor,
    pub(crate) providers: ProviderTracker,
    pub(crate) tun_check: TunCheck,
    pub(crate) sysproxy: SysProxy,
    pub(crate) connection: Connection,
    pub(crate) recovering: AtomicBool,
    pub(crate) core_download: tokio::sync::Mutex<()>,
    pub(crate) update_running: tokio::sync::Mutex<()>,
    pub(crate) update_cancel: Notify,

    device: OnceCell<Device>,
    /// The last delay test that started by itself.
    pub(crate) automatic_test: Mutex<Option<Instant>>,
    core_starts: AtomicU64,
    /// Counts the calls of `reload_after_typing`.
    typed: AtomicU64,
    connected_since: Mutex<Option<i64>>,
    pub(crate) shutting_down: AtomicBool,
    pub(crate) shutdown: OnceCell<()>,
    events: broadcast::Sender<Event>,
    live: broadcast::Sender<Stream>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Noctur {
    /// Opens the data folder. The core is not started yet.
    pub async fn open(options: Options) -> Result<Arc<Self>, Error> {
        let Options {
            locations,
            version,
            older_endpoints,
            github,
            update_repository,
            runner,
            interfaces,
            limits,
        } = options;
        // Before anything is written.
        check_older_version(&older_endpoints, limits.stop).await?;
        let paths = Paths::prepare(locations)?;
        let opened = startup::prepare(&paths)?;
        let api = CoreApi::new(paths.core_endpoint())?;
        // The log alone can bring hundreds of lines a second, so it does not share a channel with the
        // events, where a slow reader would lose them.
        let (events, _) = broadcast::channel(256);
        let (live, _) = broadcast::channel(1024);
        let send_live = live.clone();
        let noctur = Arc::new_cyclic(|noctur| Noctur {
            streams: Streams::new(paths.core_endpoint(), move |message| {
                let _ = send_live.send(message);
            }),
            delays: DelayCache::open(&paths.delays()),
            addresses: AddressCache::open(&paths.addresses()),
            log: Arc::new(Log::new(paths.logs())),
            supervisor: Supervisor::start(noctur.clone()),
            paths,
            version,
            github,
            update_repository,
            runner,
            interfaces,
            limits,
            app: Mutex::new(opened.app),
            core: Mutex::new(opened.core),
            profiles: Mutex::new(opened.profiles),
            generated: Mutex::new(None),
            api,
            providers: ProviderTracker::default(),
            tun_check: TunCheck::default(),
            sysproxy: SysProxy::default(),
            connection: Connection::default(),
            recovering: AtomicBool::new(false),
            core_download: tokio::sync::Mutex::new(()),
            update_running: tokio::sync::Mutex::new(()),
            update_cancel: Notify::new(),
            device: OnceCell::new(),
            automatic_test: Mutex::new(None),
            core_starts: AtomicU64::new(0),
            typed: AtomicU64::new(0),
            connected_since: Mutex::new(None),
            shutting_down: AtomicBool::new(false),
            shutdown: OnceCell::new(),
            events,
            live,
        });
        noctur.stop_leftover_core().await;
        // A run that was killed can have left the system proxy on. When the system should point here, that
        // waits for the core's start (`start_core`), so that it never points at a port that is not open; the
        // clean-up is finished first then, so that it cannot come after the start and undo it.
        if noctur.writes_system_proxy() {
            if let Err(e) = noctur.set_system_proxy(false).await {
                noctur.log.note("System proxy", &format!("switching it off failed: {e}"));
            }
        } else {
            noctur.system_proxy_in_background(false);
        }
        tokio::spawn(updater::run(Arc::downgrade(&noctur), noctur.events()));
        tokio::spawn(resume::watch_network(Arc::downgrade(&noctur)));
        Ok(noctur)
    }

    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Traffic, memory, connections and the core's log.
    pub fn live(&self) -> broadcast::Receiver<Stream> {
        self.live.subscribe()
    }

    pub(crate) fn emit(&self, event: Event) {
        // An error only means that nobody listens.
        let _ = self.events.send(event);
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    // Settings.

    pub fn app_settings(&self) -> AppSettings {
        AppSettings(lock(&self.app).map().clone())
    }

    pub fn core_settings(&self) -> CoreSettings {
        CoreSettings(lock(&self.core).map().clone())
    }

    /// Merges `patch` into the app's settings.
    pub fn change_app_settings(&self, patch: &Map) -> Result<(), Error> {
        {
            let mut file = lock(&self.app);
            let mut map = file.map().clone();
            map.merge(patch);
            file.save(map)?;
        }
        if patch.contains("connectionInterval") {
            self.streams.set_interval(self.app_settings().connection_interval_ms());
        }
        self.emit(Event::AppSettingsChanged);
        Ok(())
    }

    /// Lets Noctur's own settings for DNS, sniffing or the TUN apply (`controlDns`, `controlSniff`,
    /// `controlTun`), or the profile's again.
    pub async fn take_over(self: &Arc<Self>, key: &str, on: bool) -> Result<(), Error> {
        self.change_app_settings(&[(key, on)].into_iter().collect::<Map>())?;
        if on || key == "controlTun" {
            // The settings may have been left out while the profile decided: this puts them back.
            self.change_core_settings(&Map::new()).await?;
        }
        if self.core_is_running() { self.reload_config().await } else { Ok(()) }
    }

    /// Merges `patch` into the core's settings and hands the change to the running core. What the core
    /// cannot change while it runs applies with the next reload or start.
    pub async fn change_core_settings(self: &Arc<Self>, patch: &Map) -> Result<(), Error> {
        let app = self.app_settings();
        {
            let mut file = lock(&self.core);
            let mut settings = CoreSettings(file.map().clone());
            settings.patch(patch, &app);
            file.save(settings.0)?;
        }
        self.emit(Event::CoreSettingsChanged);
        let generated = self.generate()?;

        // The running core gets the values of the new config, not the change itself: while disconnected the
        // config keeps every port closed, and the profile can decide a value the user set. A port the config
        // leaves out is closed.
        let level = patch.get("log-level");
        let mut live = Map::default();
        for key in patch.keys().filter(|key| *key != "log-level") {
            match generated.config.get(key) {
                Some(value) => live.set(key, value.clone()),
                None if ports::PORT_KEYS.contains(&key) => live.set(key, 0_i64),
                // The config leaves out the core's default mode, rule; the core would keep the old one.
                None if key == "mode" => live.set(key, "rule"),
                None => {}
            }
        }
        self.before_port_opens(&generated).await;
        if !live.is_empty() {
            let _ = self.api.patch_config(Node::Map(live).to_json()).await;
        }
        if level.is_some() {
            self.apply_log_level(generated.log_level).await;
        }
        self.follow_port().await;
        Ok(())
    }

    pub fn profiles(&self) -> ProfileList {
        ProfileList::read(lock(&self.profiles).map())
    }

    /// Replaces the list of profiles in one step, so changes from two places cannot undo each other.
    pub(crate) fn edit_profiles<T>(&self, change: impl FnOnce(&Map) -> (Map, T)) -> Result<T, Error> {
        let mut file = lock(&self.profiles);
        let (map, result) = change(file.map());
        file.save(map)?;
        Ok(result)
    }

    /// What subscriptions learn about this computer.
    pub(crate) async fn device(&self) -> &Device {
        self.device.get_or_init(|| Device::read(&*self.runner)).await
    }

    // The config.

    /// The folder the core works in.
    pub(crate) fn work_folder(&self) -> PathBuf {
        if self.app_settings().separate_work_folders() {
            self.paths.work(Some(&self.current_profile()))
        } else {
            self.paths.work(None)
        }
    }

    pub(crate) fn config_file(&self) -> PathBuf {
        self.work_folder().join(CORE_CONFIG)
    }

    fn current_profile(&self) -> String {
        self.profiles().current.unwrap_or_else(|| "default".into())
    }

    /// The content of a profile. One without a file is empty.
    pub fn profile_text(&self, id: &str) -> Result<String, Error> {
        match std::fs::read_to_string(self.paths.profile(id)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(defaults::EMPTY_PROFILE.into()),
            text => Ok(text?),
        }
    }

    /// The proxy port, whether it is open now or not.
    pub fn mixed_port(&self) -> Result<u16, Error> {
        let profile = parse_map(&self.profile_text(&self.current_profile())?)?;
        Ok(ports::mixed_port(&profile, &self.core_settings(), &self.app_settings()))
    }

    /// Builds the core's config from the current profile and settings and writes it for the core.
    pub(crate) fn generate(&self) -> Result<Arc<Generated>, Error> {
        let mut latest = lock(&self.generated);
        let id = self.current_profile();
        let rule_changes = match std::fs::read_to_string(self.paths.rule_changes(&id)) {
            Ok(text) => Some(parse_map(&text)?),
            Err(_) => None,
        };
        let mut generated = generate(Sources {
            profile: parse_map(&self.profile_text(&id)?)?,
            rule_changes,
            core: &self.core_settings(),
            app: &self.app_settings(),
        });
        let folder = self.work_folder();
        keep_providers_apart(&mut generated.config, &folder);
        let generated = Arc::new(generated);
        if !folder.exists() {
            std::fs::create_dir_all(&folder)?;
            startup::copy_geo_files(&self.paths.work(None), &folder)?;
        }
        write_private(&folder.join(CORE_CONFIG), &generated.config.to_yaml())?;
        *latest = Some(generated.clone());
        Ok(generated)
    }

    /// The config the core was last given.
    pub fn generated(&self) -> Option<Arc<Generated>> {
        lock(&self.generated).clone()
    }

    // The core.

    /// Starts the core. Returns once its API listens; `Ready` ends when its providers have started too.
    /// The system proxy, when Noctur sets it, points here once the core listens, and is taken back when
    /// the core cannot start, so that the system is never left pointing at a port nothing answers.
    pub async fn start_core(self: &Arc<Self>) -> Result<Ready, Error> {
        let started = self.supervisor.start_core().await;
        if !matches!(started, Err(Error::Overtaken)) {
            self.proxy_follows_core(started.is_ok()).await;
        }
        started
    }

    /// Points the system here while a core runs, and nowhere when none does, after a start that came up or
    /// failed. The time of the connection follows too. A start also brings back what another program changed in
    /// the system's settings meanwhile. A core that goes on after a refused restart keeps its port, whatever
    /// port the refused config names.
    pub(crate) async fn proxy_follows_core(self: &Arc<Self>, started: bool) {
        let running = self.core_is_running();
        if !running {
            self.note_connection();
        } else if !started {
            return;
        }
        if !self.writes_system_proxy() || !(running || self.points_here().await) {
            return;
        }
        if running && self.points_here().await {
            // Most often nothing changes, so the restart does not wait for it.
            return self.system_proxy_in_background(true);
        }
        let followed =
            if running { self.renew_system_proxy().await } else { self.set_system_proxy(false).await };
        if let Err(e) = followed {
            self.log.note("System proxy", &format!("following the core's start failed: {e}"));
        }
    }

    /// The core keeps failing and is not started again: the system no longer points at its port.
    pub(crate) fn core_given_up(self: &Arc<Self>, error: Error) {
        self.emit(Event::CoreFailed(error));
        self.note_connection();
        if self.writes_system_proxy() {
            self.system_proxy_in_background(false);
        }
    }

    /// Starts the core anew, and waits until it is ready. A core that runs goes on when the new config is
    /// refused. A restart that a newer one overtakes is no error, nor is one that meets the app's shutdown.
    /// A TUN the core may not create has its own event.
    pub async fn restart_core(self: &Arc<Self>) -> Result<(), Error> {
        let result = match self.start_core().await {
            Ok(ready) => ready.await.unwrap_or(Err(Error::Overtaken)),
            Err(e) => Err(e),
        };
        match result {
            Err(Error::Overtaken | Error::ShuttingDown | Error::TunNotPermitted) => Ok(()),
            other => other,
        }
    }

    pub async fn stop_core(&self) {
        self.supervisor.stop_core().await;
    }

    pub fn core_is_running(&self) -> bool {
        self.supervisor.is_running()
    }

    /// How often a core has started. A window that opens late compares it with `Event::CoreStarted`.
    pub fn core_starts(&self) -> u64 {
        self.core_starts.load(Ordering::SeqCst)
    }

    /// Has the running core take over the current profile and settings, without a restart. A core whose
    /// work folder is another one by now is restarted: it refuses a config from outside its own folder.
    pub async fn reload_config(self: &Arc<Self>) -> Result<(), Error> {
        if self.core_is_running() && !self.supervisor.started_in(&self.work_folder()) {
            return self.restart_core().await;
        }
        let generated = self.generate()?;
        self.close_port_not_ours().await;
        self.before_port_opens(&generated).await;
        let wait = self.providers.expect(generated.providers());
        let ticket = self.tun_check.begin();
        self.api.apply_config(&self.config_file()).await.map_err(|e| match e {
            // The core keeps its previous config.
            ApiError::Refused(reason) => Error::ProfileRejected(reason),
            other => other.into(),
        })?;
        let noctur = self.clone();
        tokio::spawn(async move { noctur.providers_ready(wait).await });
        self.follow_port().await;
        // Before the profile's log level, which can hide the core's reason.
        self.check_tun(ticket).await;
        self.apply_log_level(generated.log_level).await;
        Ok(())
    }

    /// Reloads the config once no newer call has come for a moment. For a setting that is saved with every key
    /// typed and that the core takes only with a reload, as it does the users of its proxy.
    pub async fn reload_after_typing(self: &Arc<Self>) -> Result<(), Error> {
        let typed = self.typed.fetch_add(1, Ordering::SeqCst) + 1;
        tokio::time::sleep(self.limits.typing).await;
        let latest = self.typed.load(Ordering::SeqCst) == typed;
        if latest && self.core_is_running() && !self.is_shutting_down() {
            self.reload_config().await
        } else {
            Ok(())
        }
    }

    /// Waits for the providers of a start or reload, then announces them.
    pub(crate) async fn providers_ready(&self, wait: ProviderWait) -> Result<(), Error> {
        wait.finished(self.limits.providers).await?;
        self.wait_for_api().await?;
        self.emit(Event::ProvidersReady);
        Ok(())
    }

    pub(crate) async fn wait_for_api(&self) -> Result<(), Error> {
        let mut attempts = self.limits.api_attempts;
        loop {
            match self.api.version().await {
                Ok(_) => return Ok(()),
                Err(e) if attempts <= 1 => return Err(e.into()),
                Err(_) => attempts -= 1,
            }
            tokio::time::sleep(self.limits.api_pause).await;
        }
    }

    /// A core start whose API has come up.
    pub(crate) fn core_listens(&self, level: LogLevel) {
        let count = self.core_starts.fetch_add(1, Ordering::SeqCst) + 1;
        self.emit(Event::CoreStarted(count));
        self.note_connection();
        self.streams.start(level, self.app_settings().connection_interval_ms());
    }

    /// Gives the core the log level the user or the profile asks for, once its start has been read.
    pub(crate) async fn apply_log_level(&self, level: LogLevel) {
        if self.generated().is_some_and(|generated| generated.start_log_level() != level) {
            let _ = self.api.set_log_level(level).await;
        }
        self.streams.set_log_level(level);
    }

    // The connection.

    /// When the connection came up, in milliseconds since 1970; None while it is off or no core runs.
    pub fn connected_since(&self) -> Option<i64> {
        *lock(&self.connected_since)
    }

    /// Records whether the connection is on. Called after whole actions only, never between their steps,
    /// so a change of method while connected keeps the time.
    pub(crate) fn note_connection(&self) {
        let on = self.core_is_running() && (self.core_settings().tun() || self.app_settings().proxy_mode());
        let mut since = lock(&self.connected_since);
        let next = on.then(|| since.unwrap_or_else(now_ms));
        if *since != next {
            *since = next;
            self.emit(Event::Connected(next));
        }
    }
}
