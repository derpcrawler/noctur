//! What the window shows, as plain data. The app fills it from the library (app.rs); a picture without a
//! window fills it with sample data (sample.rs). The pages read nothing else.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use iced::{Point, Size};
use noctur_core::address::AddressInfo;
use noctur_core::api::{Group, Member, Proxy, Traffic};
use noctur_core::platform::tun_rights::TunRights;
use noctur_core::profile::{ProfileItem, is_web_link};
use noctur_core::settings::app::{AppSettings, Method};
use noctur_core::settings::core::Mode;

use crate::lang::Texts;
use crate::message::Message;
use crate::pictures::Picture;
use crate::ui::glass::Clock;
use crate::ui::graph::Speed;
use crate::ui::look::Look;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    ProxyGroups,
    Profiles,
    Connections,
    Rules,
    Logs,
    Settings,
    /// The core's settings, reached from Settings.
    Core,
    /// Open-Source Attributions, reached from Settings, About.
    Attributions,
    /// The geo databases and the providers, reached from Rules.
    Resources,
    /// Reached from Settings: System Proxy's and the TUN's settings, DNS, and the sniffer.
    SysProxy,
    Tun,
    Dns,
    Sniffer,
}

impl Page {
    /// The page that edits a copy of its settings, saved with Save.
    pub fn sheet(self) -> Option<crate::drafts::Sheet> {
        use crate::drafts::Sheet;
        match self {
            Page::SysProxy => Some(Sheet::SysProxy),
            Page::Tun => Some(Sheet::Tun),
            Page::Dns => Some(Sheet::Dns),
            Page::Sniffer => Some(Sheet::Sniffer),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    Connecting,
    Disconnecting,
}

/// The two address tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Direct,
    Proxied,
}

#[derive(Debug, Clone, Default)]
pub struct AddressTile {
    pub info: Option<AddressInfo>,
    pub busy: bool,
    /// The last lookup failed.
    pub failed: bool,
    pub copied: bool,
}

/// The open menu of a group.
#[derive(Debug, Clone)]
pub struct Menu {
    pub group: String,
    pub at: Point,
    pub search: String,
    /// The row the arrow keys are on.
    pub focused: Option<usize>,
    /// Since when the menu is open, for the light over the values that are being tested.
    pub since: Instant,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub message: Message,
    /// Something failed or was refused, so it is marked in red; else a plain notice.
    pub problem: bool,
}

/// Something the user has to answer first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    Quit,
    /// A link asks to add this subscription. The name may come later, from its server.
    Import {
        url: String,
        name: Option<String>,
    },
    DeleteProfile {
        id: String,
        name: String,
    },
}

/// How much a row of Proxy Groups says about a group or a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lines {
    Hidden,
    Single,
    Double,
}

/// The order of the servers in an open group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Default,
    Delay,
    Name,
}

/// How Proxy Groups shows the groups, from the settings, with 1.5's defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupView {
    /// None for as many as the window's width allows.
    pub columns: Option<u8>,
    pub order: Order,
    pub group_lines: Lines,
    pub server_lines: Lines,
    pub close_on_switch: bool,
    pub expand: bool,
}

/// When Noctur is in the Dock on macOS, and with it has a menu in the menu bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockIcon {
    Always,
    /// While its window is open.
    WithWindow,
    Never,
}

impl DockIcon {
    pub const ALL: [Self; 3] = [Self::Always, Self::WithWindow, Self::Never];

    /// Its name in the settings.
    pub fn name(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::WithWindow => "window",
            Self::Never => "never",
        }
    }

    /// Until one is chosen, the switch of the versions up to 1.6.0 counts.
    pub fn read(app: &AppSettings) -> Self {
        let chosen =
            app.0.str("dockIcon").and_then(|name| Self::ALL.into_iter().find(|icon| icon.name() == name));
        let switch = if app.0.bool("useDockIcon") == Some(false) { Self::Never } else { Self::Always };
        chosen.unwrap_or(switch)
    }
}

impl GroupView {
    pub fn read(app: &AppSettings) -> Self {
        let lines = |key: &str| match app.get::<String>(key).as_deref() {
            Some("hidden") => Lines::Hidden,
            Some("single") => Lines::Single,
            _ => Lines::Double,
        };
        GroupView {
            columns: app
                .get::<String>("proxyCols")
                .and_then(|n| n.parse().ok())
                .filter(|n| (1..=4).contains(n)),
            order: match app.get::<String>("proxyDisplayOrder").as_deref() {
                Some("delay") => Order::Delay,
                Some("name") => Order::Name,
                _ => Order::Default,
            },
            group_lines: lines("groupDisplayLayout"),
            server_lines: lines("proxyDisplayLayout"),
            close_on_switch: app.closes_connections(),
            expand: app.expand_proxy_groups().unwrap_or(false),
        }
    }

    /// The columns of servers in a window this wide, as 1.5 counts them.
    pub fn columns_for(&self, window: f32) -> usize {
        match self.columns {
            Some(n) => n.into(),
            None if window >= 1536.0 => 5,
            None if window >= 1280.0 => 4,
            None if window >= 1024.0 => 3,
            None => 2,
        }
    }
}

/// The settings of Proxy Groups that are typed, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupFields {
    pub url: String,
    pub at_once: String,
    pub timeout: String,
}

/// A value of the app's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Bool(bool),
    Text(String),
    Number(i64),
}

/// The settings that are typed on the Settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    Fps,
    DetectInterval,
    DetectBypass,
    LogDays,
    /// One of `noctur_core::config::ports::PORT_KEYS`.
    Port(usize),
    LanAllowed,
    LanDenied,
    Authentication,
    SkipAuthentication,
    TrustedPaths,
    KeepAliveInterval,
    KeepAliveIdle,
    Controller,
    Secret,
    Origins,
}

/// The typed settings of the Core page, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoreFields {
    pub log_days: String,
    /// By the place of their key in `PORT_KEYS`.
    pub ports: [String; 5],
    pub lan_allowed: String,
    pub lan_denied: String,
    pub authentication: String,
    pub skip_authentication: String,
    pub trusted_paths: String,
    pub keep_alive_interval: String,
    pub keep_alive_idle: String,
    /// The address of the external controller, and its secret, saved with Confirm.
    pub controller: String,
    pub secret: String,
    pub origins: String,
}

/// A newer Noctur, and where its installation is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateLine {
    pub version: String,
    pub notes: String,
    pub page: String,
    /// Without an installer for this system, the release's page is all there is.
    pub installable: bool,
    pub phase: UpdatePhase,
    pub notes_open: bool,
}

/// How a check for updates that was asked for stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateCheck {
    Looking,
    UpToDate,
    Failed,
    /// A newer version is there, in the model's `update`.
    Found,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePhase {
    Offered,
    /// Update was clicked, and Noctur asks for the newest version.
    Checking,
    /// Percent.
    Downloading(u8),
    /// The system asks for the password.
    Confirm,
    Installing,
    Restarting,
    /// The installation failed, or else the download.
    Failed {
        install: bool,
    },
}

/// What the Core page knows about cores.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cores {
    pub versions: Option<noctur_core::core::CoreVersions>,
    /// The newest release on GitHub; an error when GitHub could not be asked.
    pub newest: Option<Result<String, String>>,
    /// The work under way: "download", "builtin", or a version being used or removed.
    pub busy: Option<String>,
    /// Cores installed on the system, for "Use System Core".
    pub found: Vec<String>,
    /// None while it is being checked.
    pub tun_rights: Option<TunRights>,
    pub interfaces: Vec<String>,
    pub ports: Vec<noctur_core::config::ports::Port>,
}

/// What the Core page asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum CoreChange {
    /// A downloaded core by its version, or the built-in one.
    Use(Option<String>),
    Download,
    Remove(String),
    /// The core shipped with Noctur or one found on the system.
    System(bool),
    SystemPath(String),
    GrantRights,
    RevokeRights,
    /// A core setting by its path, such as ["profile", "store-selected"].
    Set(&'static [&'static str], Value),
    /// A switch of the app's settings that the core reads when it starts.
    Switch(&'static str, bool),
    ConfirmPort(usize),
    ResetPort(usize),
    ConfirmController,
    ConfirmSecret,
    ConfirmOrigins,
    /// A new random secret in the field, not saved yet.
    NewSecret,
    OpenPanel,
    UpdatePanel,
}

/// The typed settings of the Settings page, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SettingsFields {
    /// Some while a frame rate of one's own is chosen.
    pub fps: Option<String>,
    pub interval: String,
    pub bypass: String,
}

/// A change in the settings of Proxy Groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewChange {
    Columns(Option<u8>),
    Order(Order),
    GroupLines(Lines),
    ServerLines(Lines),
    CloseOnSwitch(bool),
    Expand(bool),
    Url(String),
    AtOnce(String),
    Timeout(String),
}

/// The open menu of a profile in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileMenu {
    pub id: String,
    pub at: Point,
}

/// The dialog that adds a profile or changes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    /// The profile it changes; none while a new one is added.
    pub id: Option<String>,
    pub local: bool,
    pub link: String,
    /// The link has been typed in, so a wrong one is pointed out.
    pub touched: bool,
    pub name: String,
    pub agent: String,
    pub verify: bool,
    pub use_proxy: bool,
    pub auto_update: bool,
    /// Minutes, as typed.
    pub interval: String,
    /// The subscription sets the interval itself.
    pub locked: bool,
    pub advanced: bool,
    /// A new local profile's content, and the file it came from.
    pub text: Option<String>,
    pub file: Option<String>,
    pub saving: bool,
}

/// A change in the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Link(String),
    Name(String),
    Agent(String),
    Verify(bool),
    UseProxy(bool),
    AutoUpdate(bool),
    Interval(String),
    Local(bool),
    Advanced,
}

impl Form {
    pub fn new() -> Self {
        Form {
            id: None,
            local: false,
            link: String::new(),
            touched: false,
            name: String::new(),
            agent: String::new(),
            verify: true,
            use_proxy: false,
            auto_update: true,
            interval: String::new(),
            locked: false,
            advanced: false,
            text: None,
            file: None,
            saving: false,
        }
    }

    pub fn of(item: &ProfileItem) -> Self {
        Form {
            id: Some(item.id.clone()),
            local: !item.is_remote(),
            link: item.url.clone().unwrap_or_default(),
            name: item.name.clone(),
            agent: item.user_agent.clone().unwrap_or_default(),
            verify: item.verify,
            use_proxy: item.use_proxy,
            auto_update: item.auto_update,
            interval: item.interval.to_string(),
            locked: item.locked,
            ..Form::new()
        }
    }

    pub fn change(&mut self, change: Change) {
        match change {
            Change::Link(link) => {
                self.link = link;
                self.touched = true;
            }
            Change::Name(name) => self.name = name,
            Change::Agent(agent) => self.agent = agent,
            Change::Verify(on) => self.verify = on,
            Change::UseProxy(on) => self.use_proxy = on,
            Change::AutoUpdate(on) => self.auto_update = on,
            // A field for minutes takes digits only.
            Change::Interval(text) => {
                self.interval = text.chars().filter(char::is_ascii_digit).take(7).collect()
            }
            Change::Local(local) if local != self.local => {
                self.local = local;
                self.touched = false;
                self.text = None;
                self.file = None;
            }
            Change::Local(_) => {}
            Change::Advanced => self.advanced = !self.advanced,
        }
    }

    /// A link that is typed in and is not one.
    pub fn bad_link(&self) -> bool {
        !self.local && self.touched && !self.link.trim().is_empty() && !is_web_link(self.link.trim())
    }

    pub fn can_save(&self) -> bool {
        match (&self.id, self.local) {
            _ if self.saving => false,
            (Some(_), true) => true,
            (None, true) => self.text.is_some(),
            (_, false) => is_web_link(self.link.trim()),
        }
    }

    pub fn minutes(&self) -> i64 {
        self.interval.parse().unwrap_or(0)
    }

    /// The profile with what the form changed. The link stays a link.
    pub fn apply(&self, item: &ProfileItem) -> ProfileItem {
        let mut item = item.clone();
        item.name = self.name.trim().to_owned();
        if item.name.is_empty() {
            item.name = if item.is_remote() { "Remote File" } else { "Local File" }.into();
        }
        if item.is_remote() {
            let link = self.link.trim();
            if is_web_link(link) {
                item.url = Some(link.to_owned());
            }
            item.user_agent = Some(self.agent.trim().to_owned()).filter(|agent| !agent.is_empty());
            item.verify = self.verify;
            item.use_proxy = self.use_proxy;
            item.auto_update = self.auto_update;
            if !item.locked {
                item.interval = self.minutes();
            }
        }
        item
    }
}

/// A folder to show in the file manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    Logs,
    Data,
}

/// What a click, a key or a menu item asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Go(Page),
    Connect(bool),
    ChangeMethod(Method),
    ChangeMode(Mode),
    /// The profile in use.
    UpdateProfile,
    UpdateSubscription(String),
    UpdateAll,
    AddProfile,
    EditProfile(String),
    ChangeForm(Change),
    PasteLink,
    ChooseFile,
    EmptyProfile,
    SaveForm,
    CloseForm,
    OpenProfileMenu {
        id: String,
        at: Point,
    },
    CloseProfileMenu,
    AskToDelete(String),
    OpenProfileFile(String),
    MoveProfile {
        from: usize,
        to: usize,
    },
    ToggleGroup(String),
    ToggleAllGroups,
    /// Opens a group's search field, changes it, or closes it with None.
    SearchGroup(String, Option<String>),
    LocateServer(String),
    /// Tests the servers of a group one by one.
    TestServers(String),
    TestServer {
        group: String,
        server: String,
    },
    Unpin(String),
    OpenGroupSettings,
    CloseGroupSettings,
    ChangeView(ViewChange),
    /// Saves one of the app's settings.
    Set(&'static str, Value),
    /// A typed setting of the Settings page, saved when it reads as a number.
    Type(Typed, String),
    StartAtLogin(bool),
    /// Connects or disconnects with one method, as the switches of Settings, Connection do.
    UseMethod(Method, bool),
    OnTop(bool),
    /// Looks for a newer Noctur, and says so in a dialog.
    CheckForUpdate,
    CloseUpdateCheck,
    /// macOS: opens the About window.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    About,
    /// Windows: lets the app and its cores through the firewall again.
    ResetFirewall,
    /// Windows: the tool that lets Store apps reach the proxy.
    OpenLoopbackTool,
    GoToSection(usize),
    /// The first start: the picture of a Home was clicked, true for the minimalistic one, and then Continue.
    PickHome(bool),
    KeepHome,
    /// Eclipse or Void with its moving background, or with None the flat page colour of the skin in use.
    Skin(Option<crate::ui::look::Skin>),
    /// How far, and how far it can go.
    SettingsScrolled(f32, f32),
    Core(CoreChange),
    /// Waits for the keys of a shortcut, for the setting that holds it.
    RecordShortcut(&'static str),
    InstallUpdate,
    CancelUpdate,
    ToggleNotes,
    SaveShortcut,
    OpenLink(String),
    OpenMenu {
        group: String,
        at: Point,
    },
    CloseMenu,
    Search(String),
    Choose {
        group: String,
        member: String,
    },
    TestAll,
    ShowAddresses(bool),
    CheckAddress(Side),
    Copy(Side, String),
    PointAtSpeed(Option<usize>),
    /// Home was scrolled.
    Scrolled,
    Drag,
    Zoom,
    Dismiss(u64),
    Answer(bool),
    ShowWindow,
    SelectProfile(String),
    TestGroup(String),
    ShowFolder(Folder),
    Restart,
    /// Connections: the Closed tab or the Active one.
    ConnectionsTab(bool),
    /// Opens one process's connections, or with None goes back to the list of processes.
    OpenProcess(Option<String>),
    FilterConnections(String),
    /// Opens the details of a connection by its id, or closes them with None.
    ShowConnection(Option<String>),
    /// Closes an open connection, or forgets a closed one.
    CloseConnection(String),
    /// Closes, or forgets, every connection the page shows.
    CloseShownConnections,
    PauseConnections,
    /// Copies text from a row of a connection's details, which shows a check mark for a moment.
    CopyText(usize, String),
    /// The menu of what to copy from a row of a connection's details.
    CopyMenu(Option<(usize, Point)>),
    ConnectionSettings(bool),
    ConnectionInterval(String),
    /// Opens the menu of the table's columns where it was asked for, or closes it.
    ColumnMenu(Option<Point>),
    ToggleColumn(&'static str),
    SortTable(&'static str),
    ConnectionsScrolled(f32),
    FilterLogs(String),
    FollowLogs,
    ClearLogs,
    FilterRules(String),
    RulesScrolled(f32),
    Resource(ResourceChange),
    Draft(DraftChange),
    Editor(EditorChange),
    /// Opens a profile's file in the editor.
    EditFile(String),
    /// Opens the rule changes of a profile, or of the one in use.
    EditRules(Option<String>),
    RuleEdit(RuleChange),
    /// Windows's caption buttons and edges.
    Minimize,
    CloseWindow,
    Resize(Edge),
    /// The Edit menu's Undo and Redo, for the open editor.
    Undo,
    Redo,
    /// Asks first when a window can show the question.
    AskToQuit,
    Quit,
}

/// What is done on the System Proxy, TUN, DNS and Sniffer pages.
#[derive(Debug, Clone, PartialEq)]
pub enum DraftChange {
    Flag(&'static str, bool),
    Text(&'static str, String),
    /// An entry of a list as typed: one past the end adds it, emptying it removes it.
    Item {
        key: &'static str,
        at: usize,
        second: bool,
        text: String,
    },
    Remove(&'static str, usize),
    /// Puts the cursor in a list's empty last field.
    FocusNew(&'static str),
    AddDefaultBypass,
    Save,
    /// Applied at once, as in 1.5: System Proxy's own switch, Take Over TUN Settings, Auto Set System DNS.
    SysProxyOn(bool),
    ControlTun(bool),
    TunSetsDns(bool),
    /// The bypass list or the PAC script as plain text.
    OpenText(&'static str),
    /// The answers to the question whether to leave the page without saving.
    Discard,
    KeepEditing,
}

/// What is done on the Resources page.
#[derive(Debug, Clone, PartialEq)]
pub enum ResourceChange {
    /// A link of a geo database as typed: GeoIP, GeoSite, MMDB, ASN.
    TypeGeo(usize, String),
    ConfirmGeo(usize),
    /// The geo data mode: dat when true, db otherwise.
    DatMode(bool),
    AutoUpdate(bool),
    TypeInterval(String),
    ConfirmInterval,
    UpdateGeo,
    UpdateProvider(crate::resources::Kind, String),
    UpdateAll(crate::resources::Kind),
    View(crate::resources::Kind, String),
}

/// An action of iced's text editor, which cannot be compared; two are never taken as the same.
#[derive(Debug, Clone)]
pub struct EditorAction(pub iced::widget::text_editor::Action);

impl PartialEq for EditorAction {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

/// What the Resources page shows besides the core's settings.
#[derive(Debug, Default)]
pub struct Resources {
    pub proxies: Vec<noctur_core::api::ProxyProvider>,
    pub rules: Vec<noctur_core::api::RuleProvider>,
    /// The providers being updated, by kind and name.
    pub updating: HashSet<(crate::resources::Kind, String)>,
    pub updating_geo: bool,
    /// The geo links as typed: GeoIP, GeoSite, MMDB, ASN; and the update interval.
    pub links: [String; 4],
    pub interval: String,
}

/// What an open editor edits, and where its text goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Purpose {
    ProfileFile(String),
    /// A provider's servers or rules; a path for a file that can be saved, none to only look.
    Provider(Option<std::path::PathBuf>),
    /// The PAC script or the bypass list of the System Proxy page, which keeps them until its Save.
    Pac,
    Bypass,
}

/// Tells the editors apart that were opened one after the other, so that a slow answer for one that is closed
/// does not reach the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opened(u64);

impl Opened {
    pub fn next() -> Self {
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        Opened(LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

/// The editor over the page: a file, a provider, or a text of the System Proxy page.
#[derive(Debug)]
pub struct EditorView {
    pub opened: Opened,
    pub purpose: Purpose,
    pub title: String,
    /// None while the text is read.
    pub document: Option<crate::editor::Document>,
    /// Why there is nothing to show.
    pub note: Option<String>,
    pub busy: bool,
    /// The text whose problems are shown: Save then saves it anyway.
    pub checked: Option<String>,
    /// The changes since the text was read, shown in place of the editor.
    pub changes: Option<(iced::widget::text_editor::Content, std::sync::Arc<Vec<crate::editor::Change>>)>,
    /// Closing with changes asks first.
    pub asking: bool,
}

/// The rule changes editor: 1.5's "Edit Rules".
#[derive(Debug)]
pub struct RuleEditor {
    pub opened: Opened,
    pub id: String,
    pub items: Vec<crate::rule_list::Item>,
    /// The profile's rules, to show the changes typed as YAML.
    pub profile: Vec<String>,
    pub targets: Vec<String>,
    /// The form for a new rule.
    pub kind: &'static str,
    pub payload: String,
    pub target: String,
    pub no_resolve: bool,
    pub src: bool,
    pub search: String,
    pub scrolled: f32,
    pub open: Option<Pick>,
    pub instructions: bool,
    /// The changes as YAML, while that editor is open.
    pub yaml: Option<crate::editor::Document>,
    /// Why the profile or the changes could not be read; the list then cannot be saved.
    pub load_error: Option<String>,
    /// The changes as read, for the YAML editor when they could not be read as rules.
    pub raw: String,
    pub busy: bool,
    pub undo: Vec<Vec<crate::rule_list::Item>>,
    pub redo: Vec<Vec<crate::rule_list::Item>>,
    /// The question before the changes are thrown away is open.
    pub asking: bool,
}

impl RuleEditor {
    /// Whether closing would throw something away: a change to the list, or to its YAML.
    pub fn changed(&self) -> bool {
        !self.undo.is_empty() || self.yaml.as_ref().is_some_and(crate::editor::Document::changed)
    }
}

/// The list open under a field of the rule form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Kind,
    Target,
}

/// What is done in the rule changes editor.
#[derive(Debug, Clone, PartialEq)]
pub enum RuleChange {
    Kind(&'static str),
    Payload(String),
    Target(String),
    NoResolve(bool),
    Src(bool),
    /// Adds the form's rule: at the start when true.
    Add(bool),
    /// Takes a rule out, or puts it back.
    Toggle(usize),
    Search(String),
    Scrolled(f32),
    Open(Option<Pick>),
    Instructions,
    Undo,
    Redo,
    /// Switches between the list and the YAML.
    Yaml,
    InYaml(EditorAction),
    /// Puts the cursor of the YAML editor on a line.
    GoTo(usize),
    Save,
    /// Closes it, after the question when something would be thrown away.
    Close,
    Discard,
    KeepEditing,
}

/// An edge or a corner of the window that resizes it, for iced's `Direction`, which cannot be compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

impl Edge {
    pub fn direction(self) -> iced::window::Direction {
        use iced::window::Direction;
        match self {
            Edge::North => Direction::North,
            Edge::South => Direction::South,
            Edge::East => Direction::East,
            Edge::West => Direction::West,
            Edge::NorthEast => Direction::NorthEast,
            Edge::NorthWest => Direction::NorthWest,
            Edge::SouthEast => Direction::SouthEast,
            Edge::SouthWest => Direction::SouthWest,
        }
    }
}

/// A section chosen in Settings' index, and where the list stopped after it, once it has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Jump {
    pub section: usize,
    pub landed: Option<f32>,
}

/// What is done in the editor.
#[derive(Debug, Clone, PartialEq)]
pub enum EditorChange {
    Act(EditorAction),
    Undo,
    Redo,
    Save,
    Close,
    Discard,
    KeepEditing,
    ShowChanges(bool),
    /// Puts the cursor on a problem's line.
    GoTo(usize),
    /// Moves in the changes, which do not change.
    InChanges(EditorAction),
}

/// What the Connections page shows besides the connections.
#[derive(Debug, Clone, Default)]
pub struct ConnectionsView {
    /// The Closed tab.
    pub closed: bool,
    /// The process whose connections are open.
    pub process: Option<String>,
    pub filter: String,
    /// The connection whose details are open, as it was when they opened.
    pub detail: Option<Box<crate::connections::Entry>>,
    /// The row of the details whose copy menu is open, and where.
    pub copy_menu: Option<(usize, Point)>,
    /// The refresh interval as typed, while the settings are open.
    pub settings: Option<String>,
    pub column_menu: Option<Point>,
    /// The row of the details just copied from.
    pub copied: Option<usize>,
    pub scrolled: f32,
}

pub struct Model {
    pub look: &'static Look,
    pub t: &'static Texts,
    pub clock: Clock,
    /// Whether the background moves: only while the window is in front.
    pub moving: bool,
    pub fps: u32,
    pub size: Size,
    /// The time, in milliseconds since 1970.
    pub now: i64,
    pub development: bool,

    pub page: Page,
    /// None until the settings have been read.
    pub ready: bool,
    pub method: Method,
    pub mode: Mode,
    pub connected: bool,
    pub since: Option<i64>,
    pub busy: Option<Busy>,
    /// System Proxy cannot carry traffic, as there is no port for it.
    pub proxy_unusable: bool,
    pub has_profiles: bool,
    pub profiles: Vec<ProfileItem>,
    /// The one in use.
    pub profile: Option<ProfileItem>,
    /// The subscriptions that are being downloaded again.
    pub updating: HashSet<String>,
    pub updating_all: bool,
    /// The profile that is being switched to.
    pub switching: Option<String>,
    pub profile_menu: Option<ProfileMenu>,
    pub form: Option<Form>,
    /// Files are dragged over the window.
    pub files_over: bool,

    pub view: GroupView,
    pub open_groups: HashSet<String>,
    /// The search of each group whose field is open.
    pub searches: HashMap<String, String>,
    /// The groups whose servers are being tested one by one.
    pub testing_groups: HashSet<String>,
    pub group_settings: Option<GroupFields>,

    /// The app's settings as they are saved.
    pub app: AppSettings,
    pub fields: SettingsFields,
    /// The section of Settings at the top, and how far the page is scrolled.
    pub section: usize,
    /// The section last chosen in the index, while the list stays where that put it.
    pub section_jump: Option<Jump>,
    pub settings_scrolled: f32,
    /// How far the page can be scrolled, once it was.
    pub settings_end: Option<f32>,
    /// None until the system has been asked.
    pub starts_at_login: Option<bool>,
    pub on_top: bool,
    /// The first start: the minimalistic Home is picked.
    pub wants_minimal: bool,
    /// The dialog about a check for updates that was asked for.
    pub update_check: Option<UpdateCheck>,
    /// The system shows it in a window of its own, so the pages do not.
    pub native_update: bool,
    /// Windows: the firewall rules are being made again.
    pub resetting_firewall: bool,
    /// The running core's version.
    pub core_version: Option<String>,
    pub version: String,
    pub core: noctur_core::settings::core::CoreSettings,
    pub core_fields: CoreFields,
    pub cores: Cores,
    /// A newer Noctur, once one was found.
    pub update: Option<UpdateLine>,
    /// The shortcut being recorded, with the keys pressed so far.
    pub recording: Option<(&'static str, String)>,

    pub groups: Vec<Group>,
    /// Results of single tests that came after the groups were read, by server.
    pub fresh: HashMap<String, u32>,
    /// The servers whose test goes on.
    pub waiting: HashSet<String>,
    pub testing_all: bool,
    pub menu: Option<Menu>,
    /// Pictures of groups and profiles, by their link.
    pub pictures: HashMap<String, Picture>,

    pub traffic: Traffic,
    pub speeds: Vec<Speed>,
    pub newest_speed: Option<Instant>,
    pub pointed_speed: Option<usize>,
    pub connections: usize,
    pub live: crate::connections::Tracker,
    pub seen: ConnectionsView,
    /// The apps behind processes, by process path, once looked up.
    pub apps: HashMap<String, crate::apps::App>,
    pub logs: crate::logs::Logs,
    pub log_filter: String,
    /// None until the core's rules have been read.
    pub rules: Option<Vec<noctur_core::api::Rule>>,
    pub rule_filter: String,
    pub rules_scrolled: f32,
    pub resources: Resources,
    /// The copy the open System Proxy, TUN, DNS or Sniffer page edits.
    pub draft: Option<crate::drafts::Draft>,
    /// The page the user asked for while that page had unsaved changes, until they choose to discard them
    /// or keep editing.
    pub leaving: Option<Page>,
    pub editor: Option<EditorView>,
    pub rule_editor: Option<RuleEditor>,
    /// Windows: the window draws its own caption buttons and resizes from its edges.
    pub windows_frame: bool,
    pub maximized: bool,

    /// None while the user has not been asked.
    pub addresses_allowed: Option<bool>,
    pub direct: AddressTile,
    pub proxied: AddressTile,

    pub question: Option<Question>,
    pub toasts: Vec<Toast>,
    /// Why Noctur could not start. Nothing else is shown then.
    pub fatal: Option<Message>,
}

impl Model {
    /// Whether the switches and the sidebar draw 1.5.5's lens: the Liquid Glass setting (unset: on), on a
    /// moving background.
    pub fn liquid_glass(&self) -> bool {
        self.app.0.bool("liquidGlass") != Some(false) && !self.look.flat()
    }

    pub fn new(look: &'static Look, t: &'static Texts) -> Self {
        Model {
            look,
            t,
            clock: Clock::default(),
            moving: false,
            fps: 24,
            size: Size::new(1180.0, 760.0),
            now: 0,
            development: false,
            page: Page::Home,
            ready: false,
            method: Method::Tun,
            mode: Mode::Rule,
            connected: false,
            since: None,
            busy: None,
            proxy_unusable: false,
            has_profiles: false,
            profiles: Vec::new(),
            profile: None,
            updating: HashSet::new(),
            updating_all: false,
            switching: None,
            profile_menu: None,
            form: None,
            files_over: false,
            view: GroupView {
                columns: None,
                order: Order::Default,
                group_lines: Lines::Double,
                server_lines: Lines::Double,
                close_on_switch: true,
                expand: false,
            },
            open_groups: HashSet::new(),
            searches: HashMap::new(),
            testing_groups: HashSet::new(),
            group_settings: None,
            app: AppSettings(noctur_core::yaml::Map::new()),
            fields: SettingsFields::default(),
            section: 0,
            section_jump: None,
            settings_scrolled: 0.0,
            settings_end: None,
            starts_at_login: None,
            on_top: false,
            wants_minimal: false,
            update_check: None,
            native_update: false,
            resetting_firewall: false,
            core_version: None,
            version: env!("CARGO_PKG_VERSION").into(),
            core: noctur_core::settings::core::CoreSettings(noctur_core::yaml::Map::new()),
            core_fields: CoreFields::default(),
            cores: Cores::default(),
            recording: None,
            update: None,
            groups: Vec::new(),
            fresh: HashMap::new(),
            waiting: HashSet::new(),
            testing_all: false,
            menu: None,
            pictures: HashMap::new(),
            traffic: Traffic::default(),
            speeds: Vec::new(),
            newest_speed: None,
            pointed_speed: None,
            connections: 0,
            live: crate::connections::Tracker::default(),
            seen: ConnectionsView::default(),
            apps: HashMap::new(),
            logs: crate::logs::Logs::default(),
            log_filter: String::new(),
            rules: None,
            rule_filter: String::new(),
            rules_scrolled: 0.0,
            resources: Resources::default(),
            draft: None,
            leaving: None,
            editor: None,
            rule_editor: None,
            windows_frame: !cfg!(target_os = "macos"),
            maximized: false,
            addresses_allowed: None,
            direct: AddressTile::default(),
            proxied: AddressTile::default(),
            question: None,
            toasts: Vec::new(),
            fatal: None,
        }
    }

    /// Connected, with no change under way.
    pub fn live(&self) -> bool {
        self.connected && self.busy.is_none()
    }

    pub fn can_toggle(&self) -> bool {
        self.ready
            && self.busy.is_none()
            && (self.connected || self.has_profiles)
            && !(self.method == Method::SysProxy && self.proxy_unusable)
    }

    pub fn current_is(&self, id: &str) -> bool {
        self.profile.as_ref().is_some_and(|profile| profile.id == id)
    }

    pub fn address(&mut self, side: Side) -> &mut AddressTile {
        match side {
            Side::Direct => &mut self.direct,
            Side::Proxied => &mut self.proxied,
        }
    }

    /// The server traffic leaves through now, by the first group.
    pub fn server(&self) -> Option<&Proxy> {
        self.groups.first().and_then(route).map(|route| route.server)
    }

    /// What to show as a member's delay: nothing while disconnected.
    pub fn delay(&self, member: &Member) -> Delay {
        if self.live() { self.measured(member) } else { Delay::None }
    }

    /// The last result of a member, connected or not.
    pub fn measured(&self, member: &Member) -> Delay {
        if member.is_direct() {
            return Delay::Direct;
        }
        match self.fresh.get(&end(member).name).copied().or_else(|| member.delay()) {
            None => Delay::None,
            Some(0) => Delay::Timeout,
            Some(ms) => Delay::Of(ms),
        }
    }

    pub fn group_delay(&self, group: &Group) -> Delay {
        selected(group).map_or(Delay::None, |member| self.delay(member))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delay {
    None,
    /// The route ends on the direct connection: a measurement would say nothing about a proxy.
    Direct,
    Timeout,
    Of(u32),
}

/// The server a member stands for: itself, or where its route ends.
pub fn end(member: &Member) -> &Proxy {
    member.route_end.as_ref().unwrap_or(&member.proxy)
}

/// The member a group uses.
pub fn selected(group: &Group) -> Option<&Member> {
    group.members.iter().find(|member| member.proxy.name == group.proxy.now)
}

pub struct Route<'a> {
    /// The group in between, when the main group uses another group.
    pub through: Option<&'a str>,
    pub server: &'a Proxy,
}

/// The way from a group to the server in use.
pub fn route(group: &Group) -> Option<Route<'_>> {
    let member = selected(group)?;
    let server = end(member);
    let through = (server.name != member.proxy.name).then_some(member.proxy.name.as_str());
    Some(Route { through, server })
}

impl Route<'_> {
    /// The server's protocol, unless its name says it already, with or without the version ("London
    /// Hysteria" for Hysteria2).
    pub fn protocol(&self) -> Option<&str> {
        let kind = self.server.kind.as_str();
        let bare = kind.trim_end_matches(|c: char| c.is_ascii_digit()).to_lowercase();
        (!bare.is_empty() && !self.server.name.to_lowercase().contains(&bare)).then_some(kind)
    }
}

impl Model {
    /// The open editor, when it is the one a message is for.
    pub fn editor_of(&mut self, opened: Opened) -> Option<&mut EditorView> {
        self.editor.as_mut().filter(|editor| editor.opened == opened)
    }

    /// Asks whether to add the subscription of a link, unless something is asked already: any web page can
    /// open a link at any moment, also while the user is about to press a button of the first question. The
    /// later link is dropped; one kept for afterwards would come up under the same press.
    pub fn ask_to_import(&mut self, url: String, name: Option<String>) {
        let asked = self.question.is_some()
            || self.leaving.is_some()
            || self.editor.as_ref().is_some_and(|editor| editor.asking)
            || self.rule_editor.as_ref().is_some_and(|editor| editor.asking);
        if !asked {
            self.question = Some(Question::Import { url, name });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against an update that puts Noctur back into the Dock of those who took it out.
    #[test]
    fn a_dock_icon_turned_off_in_an_earlier_version_stays_off() {
        let mut app = crate::sample::state("home", true).unwrap().app;
        assert_eq!(DockIcon::read(&app), DockIcon::Always);
        app.0.set("useDockIcon", false);
        assert_eq!(DockIcon::read(&app), DockIcon::Never);
        app.0.set("dockIcon", "window");
        assert_eq!(DockIcon::read(&app), DockIcon::WithWindow);
    }

    // Guards against a web page that opens a second link while the user answers the first, so that the yes
    // adds the second one's subscription.
    #[test]
    fn a_link_does_not_replace_a_question() {
        let mut model = crate::sample::state("home", true).unwrap();
        let ask = |model: &mut Model, url: &str| model.ask_to_import(url.into(), None);
        ask(&mut model, "https://first.example/sub");
        let first = model.question.clone();
        assert!(first.is_some());
        ask(&mut model, "https://second.example/sub");
        assert_eq!(model.question, first);
        model.question = None;
        model.leaving = Some(Page::Home);
        ask(&mut model, "https://second.example/sub");
        assert_eq!(model.question, None);
    }

    // Guards against the text of one editor in another: closed while its file was read, with a profile opened
    // since, whose Save would then write that text.
    #[test]
    fn an_answer_reaches_only_its_own_editor() {
        let mut model = crate::sample::state("editor", true).unwrap();
        let first = model.editor.as_ref().unwrap().opened;
        assert!(model.editor_of(first).is_some());
        model.editor = crate::sample::state("editor", true).unwrap().editor;
        assert!(model.editor.is_some() && model.editor_of(first).is_none());
    }

    fn named(name: &str, kind: &str) -> Proxy {
        Proxy { name: name.into(), kind: kind.into(), ..Default::default() }
    }

    // Guards against Edit Info closing as saved with a link that is not one, while the old link was kept
    // without a word.
    #[test]
    fn a_wrong_link_is_not_saved() {
        let mut item = ProfileItem::default();
        item.id = "a".into();
        item.url = Some("https://example.com/sub".into());
        let mut form = Form::of(&item);
        assert!(form.can_save());
        form.change(Change::Link("example.com/sub".into()));
        assert!(form.bad_link() && !form.can_save());
    }

    // Guards against "Tokyo Hysteria · Hysteria2", and a protocol missing beside a plain name.
    #[test]
    fn a_protocol_is_not_said_twice() {
        let protocol = |name: &str, kind: &str| {
            let server = named(name, kind);
            Route { through: None, server: &server }.protocol().map(str::to_owned)
        };
        assert_eq!(protocol("Tokyo Hysteria", "Hysteria2"), None);
        assert_eq!(protocol("Tokyo", "Hysteria2").as_deref(), Some("Hysteria2"));
        assert_eq!(protocol("Tokyo", ""), None);
    }

    // Guards against a subscription that loses its link to a mistyped one, and an interval the
    // subscription sets that the form overwrites.
    #[test]
    fn saving_the_form_keeps_what_it_may_not_change() {
        let mut item = ProfileItem::default();
        item.url = Some("https://example.com/sub".into());
        item.interval = 60;
        item.locked = true;
        let mut form = Form::of(&item);
        form.change(Change::Link("example.com/sub".into()));
        form.change(Change::Interval("5x".into()));
        form.change(Change::Name("  ".into()));
        let saved = form.apply(&item);
        assert_eq!(saved.url.as_deref(), Some("https://example.com/sub"));
        assert_eq!(saved.interval, 60);
        assert_eq!(saved.name, "Remote File");
        assert!(form.bad_link());
    }
}
