//! The app: the window, the library, and what goes between them. It keeps a copy of what the window shows
//! (`Model`) and reads a part of it again when the library says that it changed.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::event::{self, Event};
use iced::keyboard::{self, key};
use iced::widget::{operation, scrollable};
use iced::{Color, Subscription, Task, Theme, theme, window};
use noctur_core::address::{AddressInfo, LookupError};
use noctur_core::api::{Group, Stream, Traffic};
use noctur_core::deep_link::DeepLink;
use noctur_core::platform::instance::{First, Instance};
use noctur_core::platform::relaunch::wait_for_previous;
use noctur_core::platform::tun_rights::TunRights;
use noctur_core::profile::NewSubscription;
use noctur_core::settings::app::Method;
use noctur_core::settings::core::Mode;
use noctur_core::yaml::{Map, Node};
use noctur_core::{Error, Noctur};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{Semaphore, broadcast};
use tokio::task::JoinSet;

use crate::addresses::Lookup;
use crate::lang::fill;
use crate::menu_bar::MenuBar;
use crate::message::{self, Message as Words};
use crate::model::Opened;
use crate::model::{
    Action, Busy, Change, EditorChange, Folder, Form, GroupFields, GroupView, Menu, Model, Page, Pick,
    Purpose, Question, RuleChange, Side, Toast, Typed, UpdateCheck, UpdateLine, UpdatePhase, Value,
    ViewChange, end,
};
use crate::pictures::{self, Picture};
use crate::place::{self, Place};
use crate::system::Told;
use crate::ui::graph::{self, Speed};
use crate::ui::look::{Look, Skin};
use crate::ui::text::{FONTS, ONEST};
use crate::{lang, menus, page, system, this_build};

/// How long a message stays, in seconds the window is in front.
const TOAST_SECONDS: u8 = 12;
/// How many servers are tested at the same time, unless the settings say otherwise.
const TESTS_AT_ONCE: usize = 50;
/// How many groups "Test All" tests at the same time.
const GROUPS_AT_ONCE: usize = 4;
/// A second Command-Q within this time quits without the question, also when the keys are held.
const QUICK_QUIT: Duration = Duration::from_millis(500);
/// How long a copy opened by "Restart App" waits for the old one.
const OLD_COPY: Duration = Duration::from_secs(15);
/// What "Create Empty" puts in a new profile, as in 1.5.
const EMPTY_PROFILE: &str = "proxies: []\nproxy-groups: []\nrules: []";
/// How often Noctur looks for a newer version, as in 1.5: every six hours.
const UPDATE_CHECK_SECONDS: u64 = 6 * 3600;
/// How often the groups are asked for again when the core does not answer.
const GROUP_ATTEMPTS: u8 = 10;

/// The library, as a message can carry it.
#[derive(Clone)]
pub struct Library(Arc<Noctur>);

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Library")
    }
}

/// What is there once the library is open: the library, and the claim that keeps other copies away.
#[derive(Debug, Clone)]
struct Started {
    library: Library,
    claim: Claim,
}

/// Carried by one message, then kept by the stream that hears the later copies.
#[derive(Clone)]
struct Claim(Arc<std::sync::Mutex<Option<First>>>);

impl std::fmt::Debug for Claim {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Claim")
    }
}

/// What an action was for, when it has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    Start,
    Connection,
    Mode,
    Server,
    Setting,
    /// A port was changed: the effective ports are read again.
    Ports,
    /// A typed core setting was saved; nothing is said unless it failed.
    Typed,
    Profile,
    Import,
    /// Windows: the firewall rules were made again.
    #[cfg_attr(not(windows), allow(dead_code))]
    Firewall,
}

#[derive(Debug, Clone)]
enum Message {
    User(Action),
    Window(window::Id, window::Event),
    Opened(window::Id),
    /// A key was pressed. Pages hear it when nothing in the window took it (`passes`); a shortcut being
    /// recorded hears every key.
    Key {
        key: keyboard::Key,
        code: Option<key::Code>,
        modifiers: keyboard::Modifiers,
        passes: bool,
    },
    SystemTheme(theme::Mode),
    Second,
    /// A frame for the light that passes over values under test.
    Frame,
    Opening(Result<Started, Error>),
    /// Another copy runs already.
    AlreadyRunning,
    Told(Told),
    GroupTested,
    Library(noctur_core::Event),
    /// Some events were lost, so everything is read again.
    Missed,
    Traffic(Traffic),
    Connections(Box<noctur_core::api::Connections>),
    Log(noctur_core::api::LogLine),
    /// The name and icon of the app behind a process path.
    AppFound(String, crate::apps::App),
    /// The check mark of a copied row has been shown long enough.
    CopiedShown(usize),
    RulesRead(Result<Vec<noctur_core::api::Rule>, Error>),
    ProvidersRead(Result<(Vec<noctur_core::api::ProxyProvider>, Vec<noctur_core::api::RuleProvider>), Error>),
    ProviderUpdated {
        kind: crate::resources::Kind,
        name: String,
        result: Result<(), Error>,
    },
    GeoUpdated(Result<(), Error>),
    /// The editor's text, or why it could not be read.
    EditorRead(Opened, crate::editor::Kind, Result<String, String>),
    /// The problems the schema check found in this text of the editor.
    EditorChecked(Opened, String, Vec<crate::editor::Problem>),
    EditorSaved(Opened, Result<(), Error>),
    /// Whether the window fills the screen, for Windows's caption button.
    Maximized(bool),
    RulesSaved(Opened, Result<(), Error>),
    Done(Job, Result<(), Error>),
    /// A subscription was downloaded again, or that failed.
    Updated {
        id: String,
        result: Result<(), Error>,
    },
    AllUpdated,
    /// The form's profile was added or changed, or that failed.
    Saved(Result<(), Error>),
    Pasted(Option<String>),
    LoginItem(Result<bool, Error>),
    /// The newest version, if it is newer; an error when nobody could be asked.
    /// The answer about a newer Noctur; `said` when the user asked and hears the answer either way.
    UpdateChecked {
        result: Result<Option<noctur_core::update::Update>, Error>,
        said: bool,
    },
    /// Update was clicked, and this is the version to install.
    UpdateChosen(Result<noctur_core::update::Update, Error>),
    UpdateInstalled(Result<(), Error>),
    CoreVersion(Option<String>),
    /// The About window was asked for, and this core runs.
    About(Option<String>),
    CoreState(noctur_core::core::CoreVersions, TunRights),
    NewestCore(Result<noctur_core::core::CoreRelease, Error>),
    /// A core was switched to, downloaded or removed: the version now in use, if it is a downloaded one.
    CoreUsed(Result<Option<String>, Error>),
    /// The core's rights after a try to change them, and how the try went.
    Rights(TunRights, Result<(), Error>),
    PanelUpdated(Result<(), Error>),
    Groups {
        asked: u64,
        attempt: u8,
        groups: Result<Vec<Group>, Error>,
    },
    Tested {
        server: String,
        shown: String,
        delay: Result<u32, Error>,
    },
    /// The tests of a group's servers ended.
    TestsEnded(String),
    AllTested,
    CheckAddresses,
    Address {
        side: Side,
        server: String,
        info: Result<AddressInfo, LookupError>,
    },
    Ipv6 {
        side: Side,
        server: String,
        ipv6: Option<String>,
    },
    Picture(String, Option<Picture>),
    CopyShown(Side),
    Gone,
}

struct App {
    model: Model,
    window: Option<window::Id>,
    library: Option<Arc<Noctur>>,
    menu_bar: MenuBar,
    /// Something that stands in a menu may have changed.
    menus_stale: bool,
    /// Whether the menus show Connect enabled; they are made again when that changes.
    toggle_shown: bool,
    menu_open: bool,
    place: Place,
    /// A link that came before the library was open.
    link: Option<String>,
    last_quit: Option<Instant>,
    focused: bool,
    dark_system: bool,
    still: bool,
    quitting: bool,

    /// Counts the requests for the groups.
    asked: u64,
    /// For each fresh delay, the last request for the groups made before it came.
    fresh_since: HashMap<String, u64>,
    /// The providers of the running core are ready, so its groups can be tested.
    providers_ready: bool,
    /// The core's first start is under way.
    starting: bool,
    /// The start of the core whose groups have been tested by themselves.
    tested_start: u64,
    shortcuts: crate::shortcuts::Shortcuts,
    /// The newer Noctur on Home, to install it.
    update: Option<noctur_core::update::Update>,
    /// The newest core on GitHub, for Download.
    newest_core: Option<noctur_core::core::CoreRelease>,
    /// The groups Proxy Groups has had, so that only new ones open by themselves.
    seen_groups: HashSet<String>,

    direct: Lookup,
    proxied: Lookup,
    seconds: u64,
    wanted_pictures: HashSet<String>,
    /// Pictures that did not come, asked for again at the next connection.
    failed_pictures: HashSet<String>,
    toasts_made: u64,
    /// The seconds each message still has.
    toast_time: VecDeque<(u64, u8)>,
}

pub fn run() -> iced::Result {
    #[cfg(windows)]
    crate::windows::clean_environment();
    // After "Restart App": the old copy still has the core and the data folder.
    wait_for_previous(std::env::args(), OLD_COPY);
    #[cfg(windows)]
    if crate::windows::start_as_administrator() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    crate::mac::listen_for_links();
    if cfg!(feature = "frame-log") {
        #[cfg(target_os = "macos")]
        let refresh = crate::mac::refresh_rate();
        #[cfg(not(target_os = "macos"))]
        let refresh = None;
        crate::frame_log::start(&crate::this_build::options().locations.data, refresh);
    }
    let mut daemon = iced::daemon(App::start, App::update, App::view)
        .title("Noctur")
        .subscription(App::subscription)
        .theme(App::theme)
        .style(App::style)
        .default_font(ONEST);
    for file in FONTS.iter().copied() {
        daemon = daemon.font(file);
    }
    let _end = LibraryEnd;
    daemon.run()
}

/// The library of this run, for `LibraryEnd`.
static OPENED: std::sync::OnceLock<Arc<Noctur>> = std::sync::OnceLock::new();

/// Ends the library when the app did not quit by itself: after a logout on Linux the desktop is gone from one
/// moment to the next, the drawing may panic, and the system proxy would stay on without Noctur. After a quit
/// there is nothing left to do.
struct LibraryEnd;

impl Drop for LibraryEnd {
    fn drop(&mut self) {
        let Some(library) = OPENED.get() else { return };
        if let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
            runtime.block_on(library.shut_down());
        }
    }
}

/// The stream of a channel of the library, as messages.
fn heard<T: Clone + Send + 'static>(
    mut channel: broadcast::Receiver<T>,
    mut hears: impl FnMut(T) -> Option<Message> + Send + 'static,
    missed: Option<Message>,
) -> Task<Message> {
    Task::stream(iced::stream::channel(
        64,
        async move |mut to: iced::futures::channel::mpsc::Sender<Message>| {
            use iced::futures::SinkExt;
            loop {
                let message = match channel.recv().await {
                    Ok(value) => hears(value),
                    Err(RecvError::Lagged(_)) => missed.clone(),
                    Err(RecvError::Closed) => break,
                };
                if let Some(message) = message
                    && to.send(message).await.is_err()
                {
                    break;
                }
            }
        },
    ))
}

/// The profile of `--profile <link or file>`, for tests, in a development build only: it adds a link or any
/// file without a question, and the packaged app on Windows runs as administrator.
async fn add_asked_profile(noctur: &Arc<Noctur>) -> Result<(), Error> {
    if !this_build::DEVELOPMENT {
        return Ok(());
    }
    let source = std::env::args().skip_while(|arg| arg != "--profile").nth(1);
    let Some(source) = source else { return Ok(()) };
    let added = if noctur_core::profile::is_web_link(&source) {
        noctur.add_subscription(NewSubscription { url: source, ..Default::default() }).await
    } else {
        let name =
            std::path::Path::new(&source).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if noctur.profiles().items.iter().any(|item| item.name == name) {
            return Ok(());
        }
        noctur.add_local_profile(&name, &tokio::fs::read_to_string(&source).await?).await
    };
    match added {
        Ok(_) | Err(Error::DuplicateProfile) => Ok(()),
        Err(e) => Err(e),
    }
}

async fn open_library() -> Message {
    let options = this_build::options();
    let link = DeepLink::among(std::env::args().map(|arg| this_build::link(&arg)));
    let first = match Instance::claim(&options.locations, link.as_deref()).await {
        Ok(Instance::Second) => return Message::AlreadyRunning,
        Ok(Instance::First(first)) => first,
        Err(e) => return Message::Opening(Err(e.into())),
    };
    if let Some(link) = link {
        system::tell(Told::Link(link));
    }
    let opened = async {
        let noctur = Noctur::open(options).await?;
        let _ = OPENED.set(noctur.clone());
        this_build::prepare(&noctur).await?;
        let claim = Claim(Arc::new(std::sync::Mutex::new(Some(first))));
        Ok(Started { library: Library(noctur), claim })
    };
    Message::Opening(opened.await)
}

impl App {
    fn start() -> (Self, Task<Message>) {
        let told = system::listen();
        MenuBar::listen();
        let mut model = Model::new(Look::of(true), lang::texts(None, system::language().as_deref()));
        model.native_update = cfg!(target_os = "macos");
        model.development = this_build::DEVELOPMENT;
        model.now = now();
        let app = App {
            place: Place { size: model.size, corner: None, scale: None },
            model,
            window: None,
            library: None,
            menu_bar: MenuBar::default(),
            menus_stale: false,
            toggle_shown: false,
            menu_open: false,
            link: None,
            last_quit: None,
            focused: false,
            dark_system: system::apps_dark(),
            still: system::reduces_motion(),
            quitting: false,
            asked: 0,
            fresh_since: HashMap::new(),
            providers_ready: false,
            starting: true,
            tested_start: 0,
            seen_groups: HashSet::new(),
            newest_core: None,
            shortcuts: crate::shortcuts::Shortcuts::new(),
            update: None,
            direct: Lookup::default(),
            proxied: Lookup::default(),
            seconds: 0,
            wanted_pictures: HashSet::new(),
            failed_pictures: HashSet::new(),
            toasts_made: 0,
            toast_time: VecDeque::new(),
        };
        let told = iced::futures::stream::unfold(told, async |mut told| {
            let what = told.recv().await?;
            Some((Message::Told(what), told))
        });
        let tasks = [
            iced::system::theme().map(Message::SystemTheme),
            Task::stream(told),
            Task::future(open_library()),
        ];
        (app, Task::batch(tasks))
    }

    fn view(&self, _window: window::Id) -> crate::ui::Element<'_, Message> {
        let timer = crate::frame_log::time(crate::frame_log::Part::View);
        crate::ui::motion::set(self.model.liquid_glass(), self.still);
        let page = page::window(&self.model).map(Message::User);
        drop(timer);
        crate::frame_log::note_view(self.model.page, self.model.moving);
        page
    }

    fn theme(&self, _window: window::Id) -> Theme {
        if self.model.look.dark { Theme::Dark } else { Theme::Light }
    }

    fn style(&self, _theme: &Theme) -> theme::Style {
        // Seen for a moment at the edge while the window grows.
        let background_color =
            Color { a: 1.0, ..self.model.look.mesh[if self.model.look.dark { 1 } else { 4 }] };
        theme::Style { background_color, text_color: self.model.look.fg }
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = event::listen_with(|event, status, window| match event {
            Event::Window(window::Event::RedrawRequested(_)) => None,
            Event::Window(event) => Some(Message::Window(window, event)),
            // Escape also goes to a text field, which only gives up its focus.
            Event::Keyboard(keyboard::Event::KeyPressed { key, physical_key, modifiers, .. }) => {
                let passes = status == event::Status::Ignored
                    || key == keyboard::Key::Named(key::Named::Escape)
                    || matches!(
                        key,
                        keyboard::Key::Named(key::Named::ArrowDown | key::Named::ArrowUp | key::Named::Enter)
                    );
                let code = match physical_key {
                    key::Physical::Code(code) => Some(code),
                    key::Physical::Unidentified(_) => None,
                };
                Some(Message::Key { key, code, modifiers, passes })
            }
            _ => None,
        });
        let mut all = vec![
            events,
            iced::system::theme_changes().map(Message::SystemTheme),
            iced::time::every(Duration::from_secs(1)).map(|_| Message::Second),
        ];
        if self.model.menu.is_some() && !self.model.waiting.is_empty() && !self.still {
            all.push(iced::time::every(Duration::from_millis(33)).map(|_| Message::Frame));
        }
        Subscription::batch(all)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let _timer = crate::frame_log::time(crate::frame_log::Part::Update);
        let task = self.take(message);
        if self.model.can_toggle() != self.toggle_shown {
            self.toggle_shown = self.model.can_toggle();
            self.menus_stale = true;
        }
        // A menu that changes while it is open would close, or move under the pointer.
        if self.menus_stale && !self.menu_open && self.library.is_some() {
            self.menus_stale = false;
            self.show_menus();
        }
        #[cfg(target_os = "macos")]
        crate::mac_windows::follow_update(&self.model);
        task
    }

    fn take(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::User(action) => return self.act(action),
            Message::Window(id, event) if self.window == Some(id) => return self.on_window(event),
            Message::Opened(id) => {
                #[cfg(target_os = "macos")]
                let buttons = window::run(id, crate::mac::prepare_window).discard();
                #[cfg(windows)]
                let buttons = window::run(id, crate::windows::prepare_window).discard();
                #[cfg(target_os = "linux")]
                let buttons = Task::none();
                return Task::batch([buttons, window::gain_focus(id)]);
            }
            Message::Key { key, code, modifiers, passes } => {
                if let Some((_, keys)) = &mut self.model.recording {
                    // Escape alone stops the recording; with a modifier it is a key like any other.
                    if key == keyboard::Key::Named(key::Named::Escape) && modifiers.is_empty() {
                        self.model.recording = None;
                    } else if let Some(code) = code {
                        *keys = crate::shortcuts::written(code, modifiers);
                    }
                    return Task::none();
                }
                // Elsewhere than macOS, whose Edit menu has them: Undo and Redo of the editors by their keys.
                let editing = self.model.editor.is_some() || self.model.rule_editor.is_some();
                if !cfg!(target_os = "macos")
                    && editing
                    && modifiers.command()
                    && let keyboard::Key::Character(letter) = &key
                {
                    match letter.to_lowercase().as_str() {
                        "z" if modifiers.shift() => return self.act(Action::Redo),
                        "z" => return self.act(Action::Undo),
                        "y" => return self.act(Action::Redo),
                        _ => {}
                    }
                }
                if passes {
                    return self.on_key(&key);
                }
            }
            // On Windows this lags one change behind; `Told::AppsDark` says it there.
            Message::SystemTheme(mode) if !cfg!(windows) => {
                // On Linux a new window comes with no mode, whatever the desktop's is, so the desktop is asked.
                self.dark_system =
                    if cfg!(target_os = "linux") { system::apps_dark() } else { mode != theme::Mode::Light };
                self.choose_look();
            }
            Message::SystemTheme(_) => {}
            Message::Second => return self.on_second(),
            Message::Maximized(on) => {
                self.model.maximized = on;
                #[cfg(target_os = "linux")]
                if !on {
                    self.place.size = self.model.size;
                }
            }
            Message::Opening(Ok(Started { library, claim })) => return self.begin(library.0, &claim),
            Message::Told(what) => return self.on_told(what),
            Message::Opening(Err(e)) => {
                let t = self.model.t;
                self.model.fatal = message::describe(&e, t, None).map(|words| Words {
                    title: if matches!(e, Error::OlderVersionRuns) {
                        words.title
                    } else {
                        t.could_not_open.into()
                    },
                    ..words
                });
                return self.show_window("a problem at the start to show");
            }
            Message::AlreadyRunning | Message::Gone => {
                // On Windows iced's event loop does not end while no window is open, so the process ends
                // itself: a second copy has handed over, and a quitting one has stopped the core already.
                if cfg!(windows) {
                    std::process::exit(0);
                }
                return iced::exit();
            }
            Message::Library(event) => return self.on_library(event),
            Message::Missed => {
                self.read();
                return self.ask_groups();
            }
            Message::Traffic(traffic) => self.take_traffic(traffic),
            Message::Connections(list) => return self.take_connections(*list),
            Message::Log(line) => {
                let time = self.model.t.log_time(chrono::Local::now());
                self.model.logs.take(line.level, line.payload, time);
            }
            Message::RulesRead(result) => match result {
                Ok(rules) => self.model.rules = Some(rules),
                Err(e) => self.complain(&e),
            },
            Message::ProvidersRead(result) => match result {
                Ok((proxies, rules)) => {
                    self.model.resources.proxies = proxies;
                    self.model.resources.rules = rules;
                }
                Err(e) => self.complain(&e),
            },
            Message::ProviderUpdated { kind, name, result } => {
                self.model.resources.updating.remove(&(kind, name.clone()));
                if let Err(e) = result {
                    let t = self.model.t;
                    let text = message::describe(&e, t, None)
                        .map_or_else(String::new, |words| words.title.to_string());
                    self.warn(Words { title: fill(t.provider_failed, &[&name]), text, support: None });
                }
                if let Some(library) = self.library.clone() {
                    return read_providers(library);
                }
            }
            Message::GeoUpdated(result) => {
                self.model.resources.updating_geo = false;
                match result {
                    Ok(()) => {
                        let t = self.model.t;
                        self.say(Words { title: t.geo_updated.into(), text: String::new(), support: None });
                    }
                    Err(e) => self.complain(&e),
                }
            }
            Message::EditorRead(opened, kind, result) => {
                if let Some(view) = self.model.editor_of(opened) {
                    let read_only =
                        !matches!(view.purpose, Purpose::ProfileFile(_) | Purpose::Provider(Some(_)));
                    match result {
                        Ok(text) => {
                            view.document = Some(crate::editor::Document::new(&text, kind, read_only))
                        }
                        Err(why) => view.note = Some(why),
                    }
                }
            }
            Message::EditorChecked(opened, text, problems) => {
                if let Some(view) = self.model.editor_of(opened) {
                    // The check is over. When the text changed meanwhile, its result is for an old text,
                    // and the next Save checks the new one.
                    view.busy = false;
                    if let Some(document) = view.document.as_mut()
                        && document.text() == text
                    {
                        if problems.is_empty() {
                            return self.write_editor(text);
                        }
                        document.problems = problems;
                        view.checked = Some(text);
                    }
                }
            }
            Message::RulesSaved(opened, result) => match result {
                Ok(()) => {
                    self.model.rule_editor.take_if(|editor| editor.opened == opened);
                    if self.model.page == Page::Rules
                        && let Some(library) = self.library.clone()
                    {
                        return read_rules(library);
                    }
                }
                Err(e) => {
                    if let Some(editor) = self.model.rule_editor.as_mut().filter(|e| e.opened == opened) {
                        editor.busy = false;
                    }
                    self.complain(&e);
                }
            },
            Message::EditorSaved(opened, result) => match result {
                Ok(()) => drop(self.model.editor.take_if(|editor| editor.opened == opened)),
                Err(e) => {
                    if let Some(view) = self.model.editor_of(opened) {
                        view.busy = false;
                    }
                    self.complain(&e);
                }
            },
            Message::CopiedShown(row) => {
                if self.model.seen.copied == Some(row) {
                    self.model.seen.copied = None;
                }
            }
            Message::AppFound(path, app) => {
                self.model.apps.insert(path, app);
            }
            Message::Done(job, result) => return self.on_done(job, result),
            Message::Updated { id, result } => {
                self.model.updating.remove(&id);
                self.read();
                if let Err(e) = result {
                    self.complain_about(&e, Some(&id));
                }
            }
            Message::AllUpdated => self.model.updating_all = false,
            Message::Saved(result) => {
                self.read();
                match result {
                    Ok(()) => self.model.form = None,
                    Err(e) => {
                        let id = self.model.form.as_mut().and_then(|form| {
                            form.saving = false;
                            form.id.clone()
                        });
                        self.complain_about(&e, id.as_deref());
                    }
                }
            }
            Message::LoginItem(result) => match result {
                Ok(on) => self.model.starts_at_login = Some(on),
                Err(e) => {
                    self.model.starts_at_login = Some(false);
                    self.complain(&e);
                }
            },
            Message::UpdateChecked { result, said } => {
                // A check whose dialog was closed says nothing more.
                if said && self.model.update_check == Some(UpdateCheck::Looking) {
                    self.model.update_check = Some(match &result {
                        Ok(Some(_)) => UpdateCheck::Found,
                        Ok(None) => UpdateCheck::UpToDate,
                        Err(_) => UpdateCheck::Failed,
                    });
                }
                // A failed check shows nothing on Home, as in 1.5.
                if let Ok(Some(update)) = result
                    && !self.updating()
                {
                    self.offer(update);
                }
            }
            Message::UpdateChosen(result) => {
                let Some(library) = self.library.clone() else { return Task::none() };
                let Ok(update) = result else {
                    if let Some(line) = &mut self.model.update {
                        line.phase = UpdatePhase::Offered;
                    }
                    return Task::none();
                };
                self.offer(update.clone());
                if !update.installable() {
                    system::open_link(&update.page);
                    return Task::none();
                }
                if let Some(line) = &mut self.model.update {
                    line.phase = UpdatePhase::Downloading(0);
                }
                return Task::future(async move {
                    Message::UpdateInstalled(library.install_update(&update).await)
                });
            }
            Message::UpdateInstalled(result) => {
                let Some(line) = &mut self.model.update else { return Task::none() };
                match result {
                    // The new version opens by itself once this one has quit.
                    Ok(()) => {
                        line.phase = UpdatePhase::Restarting;
                        return self.quit();
                    }
                    Err(Error::Cancelled) => line.phase = UpdatePhase::Offered,
                    Err(_) => {
                        let install = matches!(line.phase, UpdatePhase::Confirm | UpdatePhase::Installing);
                        line.phase = UpdatePhase::Failed { install };
                    }
                }
            }
            Message::CoreVersion(version) => self.model.core_version = version,
            Message::About(core) => {
                self.model.core_version = core;
                #[cfg(target_os = "macos")]
                crate::mac_windows::show_about(&self.model);
            }
            Message::CoreState(versions, rights) => {
                self.model.cores.versions = Some(versions);
                self.model.cores.tun_rights = Some(rights);
            }
            Message::NewestCore(result) => {
                self.model.cores.newest =
                    Some(result.as_ref().map(|release| release.version.clone()).map_err(|e| e.to_string()));
                self.newest_core = result.ok();
            }
            Message::CoreUsed(result) => {
                self.model.cores.busy = None;
                match result {
                    Ok(Some(version)) => {
                        let t = self.model.t;
                        self.say(Words {
                            title: fill(t.core_in_use_now, &[&version]),
                            text: String::new(),
                            support: None,
                        });
                    }
                    Ok(None) => {}
                    Err(e) => self.complain(&e),
                }
                let front = self.after_password();
                if let Some(library) = self.library.clone() {
                    let state = Task::future(async move {
                        Message::CoreState(library.core_versions().await, library.tun_rights().await)
                    });
                    return Task::batch([front, state]);
                }
            }
            Message::PanelUpdated(result) => {
                self.model.cores.busy = None;
                match result {
                    Ok(()) => {
                        let t = self.model.t;
                        self.say(Words { title: t.panel_updated.into(), text: String::new(), support: None });
                    }
                    Err(e) => self.complain(&e),
                }
            }
            Message::Rights(rights, result) => {
                self.model.cores.tun_rights = Some(rights);
                if let Err(e) = result {
                    self.complain(&e);
                }
                return self.after_password();
            }
            Message::Pasted(text) => {
                if let (Some(form), Some(text)) = (&mut self.model.form, text) {
                    form.change(Change::Link(text.trim().to_owned()));
                }
            }
            Message::Groups { asked, attempt, groups } => return self.take_groups(asked, attempt, groups),
            Message::Tested { server, shown, delay } => {
                self.model.waiting.remove(&server);
                if let Ok(delay) = delay {
                    self.fresh_since.insert(shown.clone(), self.asked);
                    self.model.fresh.insert(shown, delay);
                    self.menus_stale = true;
                }
            }
            Message::TestsEnded(group) => {
                self.model.testing_groups.remove(&group);
                return self.ask_groups();
            }
            Message::GroupTested => return self.ask_groups(),
            Message::AllTested => {
                self.model.testing_all = false;
                return self.ask_groups();
            }
            Message::CheckAddresses => {
                return Task::batch([self.check(Side::Direct, false), self.check(Side::Proxied, false)]);
            }
            Message::Address { side, server, info } => return self.take_address(side, &server, info.ok()),
            Message::Ipv6 { side, server, ipv6 } => {
                let (lookup, tile) = self.tile(side);
                if lookup.answer_ipv6(tile, &server, ipv6.clone())
                    && let (Side::Proxied, Some(ipv6), Some(library)) = (side, ipv6, &self.library)
                {
                    library.keep_proxy_ipv6(&server, ipv6);
                }
            }
            Message::Picture(link, Some(picture)) => {
                self.model.pictures.insert(link, picture);
            }
            Message::CopyShown(side) => self.model.address(side).copied = false,
            // A picture that did not come is asked for again once Noctur is connected, through the proxy.
            Message::Picture(link, None) => {
                self.failed_pictures.insert(link);
            }
            Message::Window(..) | Message::Frame => {}
        }
        Task::none()
    }

    // The window.

    fn on_window(&mut self, event: window::Event) -> Task<Message> {
        match event {
            window::Event::Opened { size, position } => {
                crate::window_log::note("window opened");
                self.model.size = size;
                self.place = Place { size, corner: position.or(self.place.corner), ..self.place };
            }
            window::Event::Resized(size) => {
                self.model.size = size;
                self.model.settings_end = None;
                // Maximized, it keeps the size and place it had before.
                #[cfg(windows)]
                if self.note_corner() {
                    self.place.size = size;
                }
                // On Linux once the window has said that it is not maximized.
                #[cfg(target_os = "macos")]
                {
                    self.place.size = size;
                }
                self.model.menu = None;
                // A double click on the title or Windows's snapping also maximizes it.
                if self.model.windows_frame
                    && let Some(id) = self.window
                {
                    return window::is_maximized(id).map(Message::Maximized);
                }
            }
            #[cfg(windows)]
            window::Event::Moved(_) => {
                self.note_corner();
            }
            #[cfg(not(windows))]
            window::Event::Moved(corner) => self.place.corner = Some(corner),
            window::Event::Focused | window::Event::Unfocused => {
                self.focused = event == window::Event::Focused;
                crate::window_log::note(if self.focused { "window focused" } else { "window unfocused" });
                self.still = system::reduces_motion();
                self.model.moving = self.focused && !self.still && !self.model.look.flat();
            }
            window::Event::CloseRequested => {
                return self.close_window("close request (the close button, Cmd+W or the system)");
            }
            window::Event::Closed => crate::window_log::note("window closed"),
            window::Event::FileHovered(_) => self.model.files_over = true,
            window::Event::FilesHoveredLeft => self.model.files_over = false,
            window::Event::FileDropped(file) => {
                self.model.files_over = false;
                if self.model.page == Page::Profiles {
                    return self.import_file(file);
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn place_file(&self) -> Option<std::path::PathBuf> {
        Some(self.library.as_ref()?.paths().data().join("window-state.json"))
    }

    /// Once the system's password prompt is gone, macOS leaves the window behind those of other apps.
    fn after_password(&self) -> Task<Message> {
        #[cfg(target_os = "macos")]
        if let Some(id) = self.window.filter(|_| !self.focused) {
            return window::run(id, crate::mac::bring_to_front).discard();
        }
        Task::none()
    }

    /// Brings the window to the front, and makes one when there is none. `why` goes to the window's log.
    fn show_window(&mut self, why: &str) -> Task<Message> {
        let open = if self.window.is_some() { "to the front" } else { "open" };
        crate::window_log::note(&format!("show window ({open}): {why}"));
        // The core tests the members of its automatic groups on its own while the window is away, so what it
        // holds is read again. Before the first groups come, the core's start asks for them.
        let read = if self.model.groups.is_empty() { Task::none() } else { self.ask_groups() };
        if let Some(id) = self.window {
            return Task::batch([window::minimize(id, false), window::gain_focus(id), read]);
        }
        if let Some(place) = self.place_file().and_then(|file| place::read(&file)) {
            self.place = place;
        }
        #[cfg(windows)]
        let position = crate::windows::position(self.place);
        #[cfg(not(windows))]
        let position = {
            #[cfg(target_os = "macos")]
            let screens = crate::mac::screens();
            // The desktop places the window: under Wayland no app can, and what X11 is asked for it moves onto
            // a screen itself.
            #[cfg(target_os = "linux")]
            let screens = Vec::new();
            self.place = self.place.on(&screens);
            self.place.corner.map_or(window::Position::Centered, window::Position::Specific)
        };
        self.model.size = self.place.size;
        if let Ok(mut color) = iced_wgpu::window::compositor::BASE_COLOR.lock() {
            // Eclipse's dark indigo is near the average of its Home; the light skins' is their off-white.
            *color = Some(self.model.look.mesh[if self.model.look.dark { 2 } else { 3 }]);
        }
        let (id, opened) = window::open(window::Settings {
            size: self.place.size,
            position,
            min_size: Some(place::SMALLEST),
            exit_on_close_request: false,
            #[cfg(target_os = "macos")]
            platform_specific: window::settings::PlatformSpecific {
                title_hidden: true,
                titlebar_transparent: true,
                fullsize_content_view: true,
            },
            // No frame: the window draws its caption buttons (page/caption.rs).
            #[cfg(not(target_os = "macos"))]
            decorations: false,
            #[cfg(target_os = "linux")]
            platform_specific: window::settings::PlatformSpecific {
                application_id: crate::linux::APP_ID.into(),
                ..Default::default()
            },
            #[cfg(windows)]
            platform_specific: window::settings::PlatformSpecific {
                undecorated_shadow: true,
                corner_preference: window::settings::platform::CornerPreference::Round,
                ..Default::default()
            },
            ..window::Settings::default()
        });
        self.window = Some(id);
        #[cfg(target_os = "macos")]
        self.follow_dock();
        Task::batch([opened.map(Message::Opened), read])
    }

    /// Where the window is now, with its screen's scaling. False, and nothing noted, while it is maximized or
    /// minimized.
    #[cfg(windows)]
    fn note_corner(&mut self) -> bool {
        let now = crate::windows::corner();
        if let Some((corner, scale)) = now {
            self.place = Place { corner: Some(corner), scale: Some(scale), ..self.place };
        }
        now.is_some()
    }

    fn keep_place(&mut self) {
        #[cfg(windows)]
        self.note_corner();
        if let (Some(_), Some(file)) = (self.window, self.place_file()) {
            // The next window opens in the middle then.
            let _ = place::write(&file, self.place);
        }
    }

    /// The window goes, with its memory; the core and the menu bar item stay. `why` goes to the window's log.
    fn close_window(&mut self, why: &str) -> Task<Message> {
        crate::window_log::note(&format!("close window: {why}"));
        // Nothing would be left without the library.
        if self.library.is_none() {
            return self.quit();
        }
        #[cfg(target_os = "linux")]
        if !crate::linux::shows_tray_icons() {
            // The question tells what quitting does; a second try to close the window quits.
            let asked = matches!(self.model.question, Some(Question::Quit));
            return if asked { self.quit() } else { self.act(Action::AskToQuit) };
        }
        self.keep_place();
        self.model.menu = None;
        self.model.question = None;
        self.model.moving = false;
        self.focused = false;
        let close = self.window.take().map_or(Task::none(), window::close);
        #[cfg(target_os = "macos")]
        self.follow_dock();
        close
    }

    /// Does what a menu or the About window asks for, with the window to show it in.
    fn act_in_window(&mut self, action: Action) -> Task<Message> {
        Task::batch([self.act(action), self.show_window("a menu item that needs it")])
    }

    fn on_told(&mut self, what: Told) -> Task<Message> {
        match what {
            Told::Chosen(id) => match self.menu_bar.action(&id) {
                // The pages and dialogs of the menus need a window.
                Some(action @ Action::Go(_)) => self.act_in_window(action),
                // On macOS the answer has a window of its own.
                Some(action @ Action::CheckForUpdate) if !self.model.native_update => {
                    self.act_in_window(action)
                }
                Some(action) => self.act(action),
                None => Task::none(),
            },
            Told::IconClicked if icon_click_hides(self.window.is_some(), cfg!(windows)) => {
                self.close_window("menu bar icon click")
            }
            Told::IconClicked => self.show_window("menu bar icon click"),
            Told::Reopened => self.show_window("opened again (the Dock, the Finder or a second start)"),
            Told::NoticeClicked => self.show_window("notification click"),
            Told::MenuOpen(open) => {
                self.menu_open = open;
                Task::none()
            }
            Told::Link(link) => self.on_link(link),
            Told::Pressed(button) => {
                use system::WindowButton;
                let action = match button {
                    WindowButton::Licences => return self.act_in_window(Action::Go(Page::Attributions)),
                    WindowButton::CheckForUpdates => Action::CheckForUpdate,
                    WindowButton::Github => Action::OpenLink(menus::REPOSITORY.into()),
                    WindowButton::Install => Action::InstallUpdate,
                    WindowButton::Cancel => Action::CancelUpdate,
                    WindowButton::Close => Action::CloseUpdateCheck,
                    WindowButton::Release => match &self.model.update {
                        Some(line) => Action::OpenLink(line.page.clone()),
                        None => return Task::none(),
                    },
                };
                self.act(action)
            }
            Told::QuitAsked => self.act(Action::AskToQuit),
            Told::Shortcut(id) => match self.shortcuts.which(id) {
                Some(setting) => self.on_shortcut(setting),
                None => Task::none(),
            },
            Told::FileChosen(file) => {
                if let (Some(file), Some(form)) = (file, &mut self.model.form) {
                    match std::fs::read_to_string(&file) {
                        Ok(text) => {
                            let name = file.file_name().map(|name| name.to_string_lossy().into_owned());
                            if form.name.is_empty() {
                                form.name = name.clone().unwrap_or_default();
                            }
                            form.text = Some(text);
                            form.file = name;
                        }
                        Err(e) => self.complain(&e.into()),
                    }
                }
                Task::none()
            }
            Told::NotOpened(problem) => {
                self.complain(&Error::System(problem));
                Task::none()
            }
            Told::AppsDark(dark) => {
                self.dark_system = dark;
                self.choose_look();
                Task::none()
            }
            Told::WokeUp => match self.library.clone() {
                Some(library) => Task::future(async move { library.woke_up().await }).discard(),
                None => Task::none(),
            },
        }
    }

    /// Asks before a link adds anything: any web page can open one.
    fn on_link(&mut self, link: String) -> Task<Message> {
        if self.library.is_none() {
            self.link = Some(link);
            return Task::none();
        }
        // Nothing is asked of the link's server before the user agrees; adding it reads the name.
        if let Some(DeepLink::AddSubscription { url, name }) = DeepLink::read(&this_build::link(&link)) {
            self.model.ask_to_import(url, name);
        }
        self.show_window("a link opened")
    }

    fn show_menus(&mut self) {
        let Some(library) = &self.library else { return };
        let app = library.app_settings();
        let shown = app.get::<bool>("disableTray") != Some(true);
        let groups = app.get::<bool>("proxyInTray") != Some(false);
        let entries = shown.then(|| menus::bar(&self.model, groups));
        self.menu_bar.show(entries, self.model.connected);
        if cfg!(target_os = "macos") {
            self.menu_bar.show_app_menu(menus::app(&self.model));
        }
        #[cfg(target_os = "macos")]
        self.follow_dock();
    }

    /// Shows the app in the Dock or takes it out, as the settings and the window say. With Never, a click on the
    /// app in the Dock's recent apps or in the Finder still puts it into the Dock, and taking it out sends its
    /// window behind those of other apps, so that waits until the window is closed.
    #[cfg(target_os = "macos")]
    fn follow_dock(&self) {
        use crate::model::DockIcon;
        let Some(library) = &self.library else { return };
        let open = self.window.is_some();
        match DockIcon::read(&library.app_settings()) {
            DockIcon::Always => crate::mac::show_in_dock(true),
            DockIcon::WithWindow => crate::mac::show_in_dock(open),
            DockIcon::Never if open => {}
            DockIcon::Never => crate::mac::show_in_dock(false),
        }
    }

    fn on_key(&mut self, key: &keyboard::Key) -> Task<Message> {
        let escape = *key == keyboard::Key::Named(key::Named::Escape);
        if self.model.question.is_some() {
            return if escape { self.act(Action::Answer(false)) } else { Task::none() };
        }
        if let Some(view) = &self.model.editor {
            let close = if view.asking { EditorChange::KeepEditing } else { EditorChange::Close };
            return if escape { self.act(Action::Editor(close)) } else { Task::none() };
        }
        if let Some(editor) = &self.model.rule_editor {
            let close = if editor.asking { RuleChange::KeepEditing } else { RuleChange::Close };
            return if escape { self.act(Action::RuleEdit(close)) } else { Task::none() };
        }
        if self.model.update_check.is_some() && !self.model.native_update {
            return if escape { self.act(Action::CloseUpdateCheck) } else { Task::none() };
        }
        if self.model.leaving.is_some() {
            let keep = Action::Draft(crate::model::DraftChange::KeepEditing);
            return if escape { self.act(keep) } else { Task::none() };
        }
        // The popups and dialogs of Connections, the innermost first.
        let seen = &self.model.seen;
        let connections = if seen.copy_menu.is_some() {
            Some(Action::CopyMenu(None))
        } else if seen.column_menu.is_some() {
            Some(Action::ColumnMenu(None))
        } else if seen.settings.is_some() {
            Some(Action::ConnectionSettings(false))
        } else if seen.detail.is_some() {
            Some(Action::ShowConnection(None))
        } else {
            None
        };
        if self.model.page == Page::Connections
            && let Some(close) = connections
        {
            return if escape { self.act(close) } else { Task::none() };
        }
        if self.model.form.is_some()
            || self.model.profile_menu.is_some()
            || self.model.group_settings.is_some()
        {
            if escape {
                self.model.form = None;
                self.model.profile_menu = None;
                self.model.group_settings = None;
            }
            return Task::none();
        }
        let Some(menu) = &mut self.model.menu else { return Task::none() };
        let Some(group) = self.model.groups.iter().find(|group| group.proxy.name == menu.group) else {
            return Task::none();
        };
        let rows = page::menu_rows(group, &menu.search);
        let now =
            menu.focused.or_else(|| rows.iter().position(|member| member.proxy.name == group.proxy.now));
        match key {
            keyboard::Key::Named(key::Named::Escape) => self.model.menu = None,
            keyboard::Key::Named(named @ (key::Named::ArrowDown | key::Named::ArrowUp))
                if !rows.is_empty() =>
            {
                let last = rows.len() - 1;
                let next = match (now, named) {
                    (None, _) => 0,
                    (Some(at), key::Named::ArrowDown) => (at + 1).min(last),
                    (Some(at), _) => at.saturating_sub(1),
                };
                let y = page::menu_offset(group, rows.len(), next);
                menu.focused = Some(next);
                return operation::scroll_to(page::MENU_LIST, scrollable::AbsoluteOffset { x: 0.0, y });
            }
            keyboard::Key::Named(key::Named::Enter) if group.proxy.kind == "Selector" => {
                // After a search, Enter takes the first one found.
                let at = menu.focused.or((!menu.search.is_empty()).then_some(0));
                if let Some(member) = at.and_then(|at| rows.get(at)) {
                    let (group, member) = (menu.group.clone(), member.proxy.name.clone());
                    return self.act(Action::Choose { group, member });
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn on_second(&mut self) -> Task<Message> {
        self.seconds += 1;
        self.model.now = now();
        if self.focused {
            for (_, left) in &mut self.toast_time {
                *left -= 1;
            }
            let gone: Vec<u64> =
                self.toast_time.iter().filter(|(_, left)| *left == 0).map(|(id, _)| *id).collect();
            gone.into_iter().for_each(|id| self.dismiss(id));
        }
        if self.seconds.is_multiple_of(UPDATE_CHECK_SECONDS) {
            return self.check_for_update();
        }
        if self.seconds.is_multiple_of(60) && self.model.page == Page::Home {
            return Task::done(Message::CheckAddresses);
        }
        Task::none()
    }

    fn quit(&mut self) -> Task<Message> {
        if std::mem::replace(&mut self.quitting, true) {
            return Task::none();
        }
        crate::window_log::note("quit");
        self.keep_place();
        match self.library.clone() {
            Some(library) => Task::future(async move {
                library.shut_down().await;
                Message::Gone
            }),
            None => iced::exit(),
        }
    }

    fn choose_look(&mut self) {
        let theme =
            self.library.as_ref().and_then(|library| library.app_settings().get::<String>("appTheme"));
        let dark = match theme.as_deref() {
            Some("dark") => true,
            Some("light") => false,
            _ => self.dark_system,
        };
        let app = &self.model.app;
        let skin = if app.0.str("palette") == Some("void") { Skin::Void } else { Skin::Eclipse };
        let flat = app.0.str("background") == Some("flat");
        self.model.look = Look::skin(dark, skin, flat);
        self.model.moving = self.focused && !self.still && !flat;
    }

    // Messages.

    /// Shows a notice in the window.
    fn say(&mut self, words: Words) {
        self.post(words, false);
    }

    /// Shows that something failed or was refused, marked as such.
    fn warn(&mut self, words: Words) {
        self.post(words, true);
    }

    /// Shows a message in the window. When the window is not in front the message waits in it, and the
    /// system shows it too.
    fn post(&mut self, words: Words, problem: bool) {
        // The same failure from two places is said once.
        if self.model.toasts.iter().any(|toast| toast.message == words) {
            return;
        }
        if !self.focused {
            system::notify(&words.title, &words.text);
        }
        self.toasts_made += 1;
        self.model.toasts.push(Toast { id: self.toasts_made, message: words, problem });
        self.toast_time.push_back((self.toasts_made, TOAST_SECONDS));
        if self.model.toasts.len() > 3 {
            let oldest = self.model.toasts[0].id;
            self.dismiss(oldest);
        }
    }

    fn complain(&mut self, error: &Error) {
        self.complain_about(error, None);
    }

    /// The support page in the message is the profile's, or else the one in use.
    fn complain_about(&mut self, error: &Error, profile: Option<&str>) {
        let profile = match profile {
            Some(id) => self.model.profiles.iter().find(|item| item.id == id),
            None => self.model.profile.as_ref(),
        };
        let support = profile.and_then(|profile| profile.support_url.clone());
        if let Some(words) = message::describe(error, self.model.t, support.as_deref()) {
            self.warn(words);
        }
    }

    fn dismiss(&mut self, id: u64) {
        self.model.toasts.retain(|toast| toast.id != id);
        self.toast_time.retain(|(toast, _)| *toast != id);
    }

    // The library.

    fn begin(&mut self, noctur: Arc<Noctur>, claim: &Claim) -> Task<Message> {
        crate::window_log::start(noctur.paths().logs());
        crate::window_log::note("app started");
        #[cfg(target_os = "macos")]
        {
            crate::mac::listen();
            let (library, runtime) = (noctur.clone(), tokio::runtime::Handle::current());
            crate::mac::before_the_end(move || runtime.block_on(library.shut_down()));
        }
        #[cfg(target_os = "linux")]
        crate::linux::listen();
        #[cfg(windows)]
        {
            crate::windows::name_the_app();
            crate::windows::allow_dark_menus();
            tokio::spawn(crate::windows::settle(noctur.clone()));
            let (library, runtime) = (noctur.clone(), tokio::runtime::Handle::current());
            crate::windows::watch(move || runtime.block_on(library.shut_down()));
        }
        // Heard from here on, before anything is started that they tell about.
        let events = heard(noctur.events(), |event| Some(Message::Library(event)), Some(Message::Missed));
        // The list of connections comes twice a second, and is kept whichever page is open, as 1.5 keeps
        // the closed ones.
        let live = move |value| match value {
            Stream::Traffic(traffic) => Some(Message::Traffic(traffic)),
            Stream::Connections(list) => Some(Message::Connections(Box::new(list))),
            Stream::Log(line) => Some(Message::Log(line)),
            Stream::Memory(_) => None,
        };
        let live = heard(noctur.live(), live, None);
        self.library = Some(noctur.clone());
        self.model.ready = true;
        // A saved shortcut that cannot be registered now is left alone, as in 1.5.
        let app = noctur.app_settings();
        for setting in crate::shortcuts::KEYS {
            if let Some(keys) = app.0.str(setting).filter(|keys| !keys.is_empty()) {
                let _ = self.shortcuts.set(setting, keys);
            }
        }
        self.read();
        let start = async move {
            let ready = noctur.start_core().await?;
            ready.await.unwrap_or(Err(Error::Overtaken))?;
            add_asked_profile(&noctur).await
        };
        // A later copy passes on its link, or an empty text, and ends.
        let first = claim.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        let copies = first.map_or(Task::none(), |first| {
            Task::stream(iced::futures::stream::unfold(first, async |mut first| {
                let link = first.opened.recv().await?;
                let what = if link.is_empty() { Told::Reopened } else { Told::Link(link) };
                Some((Message::Told(what), first))
            }))
        });
        let silent = self.library.as_ref().and_then(|library| library.app_settings().get("silentStart"));
        let window = if silent == Some(true) { Task::none() } else { self.show_window("start") };
        let link = self.link.take().map_or(Task::none(), |link| self.on_link(link));
        Task::batch([
            window,
            link,
            copies,
            events,
            live,
            self.work(Job::Start, start),
            stop_signals(),
            self.pictures(),
            Task::done(Message::CheckAddresses),
            self.check_for_update(),
        ])
    }

    fn work(
        &self,
        job: Job,
        work: impl Future<Output = Result<(), Error>> + Send + 'static,
    ) -> Task<Message> {
        Task::perform(work, move |result| Message::Done(job, result))
    }

    /// Reads the settings, the profile and the connection again.
    fn read(&mut self) {
        let Some(library) = self.library.clone() else { return };
        let (app, core, profiles) = (library.app_settings(), library.core_settings(), library.profiles());
        self.model.app = app.clone();
        self.model.core = core.clone();
        let proxy = app.sys_proxy();
        self.model.t = lang::texts(app.get::<String>("language").as_deref(), system::language().as_deref());
        self.model.fps = app.get("backgroundFps").unwrap_or(24);
        crate::frame_log::note_settings(self.model.fps, self.model.liquid_glass());
        self.model.since = library.connected_since();
        // While the core first starts, the window shows what it starts for; later only what runs.
        self.model.connected =
            (core.tun() || app.proxy_mode()) && (self.starting || self.model.since.is_some());
        if self.model.busy.is_none() {
            self.model.method = app.method();
            self.model.mode = core.mode();
        }
        self.model.proxy_unusable = proxy.enable && proxy.needs_port() && library.mixed_port() == Ok(0);
        self.model.has_profiles = !profiles.items.is_empty();
        self.model.profile = profiles.current_item().cloned();
        self.model.profiles = profiles.items;
        self.menus_stale = true;
        self.model.addresses_allowed = app.get("addressLookup");
        let view = GroupView::read(&app);
        // Turning "Expand Groups by Default" on or off, here or by a subscription, applies to every group.
        if view.expand != self.model.view.expand {
            self.model.open_groups = if view.expand {
                self.model.groups.iter().map(|group| group.proxy.name.clone()).collect()
            } else {
                HashSet::new()
            };
        }
        self.model.view = view;
        // An open page that edits a copy follows the settings until it is changed.
        if let Some(sheet) = self.model.page.sheet()
            && self.model.draft.as_ref().is_none_or(|draft| !draft.changed)
        {
            self.model.draft = Some(crate::drafts::read(sheet, &app, &core));
        }
        self.choose_look();
    }

    fn on_library(&mut self, event: noctur_core::Event) -> Task<Message> {
        use noctur_core::Event as Heard;
        match event {
            Heard::CoreStarted(_) => {
                self.model.fresh.clear();
                self.fresh_since.clear();
                self.model.waiting.clear();
                self.providers_ready = false;
                return self.ask_groups();
            }
            Heard::ProvidersReady => {
                self.providers_ready = true;
                // The rules and providers may have changed with the config.
                let mut tasks = vec![self.ask_groups()];
                if let Some(library) = self.library.clone() {
                    match self.model.page {
                        Page::Rules => tasks.push(read_rules(library)),
                        Page::Resources => tasks.push(read_providers(library)),
                        _ => {}
                    }
                }
                return Task::batch(tasks);
            }
            Heard::CoreFailed(e) | Heard::SystemProxySwitchedOff(e) => {
                self.read();
                self.complain(&e);
            }
            Heard::SystemCoreRefused(path) => {
                self.read();
                self.warn(message::describe_refused_core(&path, self.model.t));
            }
            Heard::TunSwitchedOff(problem) => {
                self.read();
                let words = message::describe_tun(&problem, self.model.t);
                self.warn(words);
            }
            Heard::ProfilesChanged => {
                self.read();
                return self.pictures();
            }
            Heard::AppSettingsChanged | Heard::CoreSettingsChanged => self.read(),
            Heard::Connected(since) => {
                self.read();
                if since.is_some() {
                    for link in std::mem::take(&mut self.failed_pictures) {
                        self.wanted_pictures.remove(&link);
                    }
                    return Task::batch([self.test_by_itself(), self.check_soon(), self.pictures()]);
                }
            }
            Heard::Update(step) => {
                if let Some(line) = &mut self.model.update {
                    line.phase = match step {
                        noctur_core::update::UpdateStep::Downloading(percent) => {
                            UpdatePhase::Downloading(percent)
                        }
                        noctur_core::update::UpdateStep::Confirm => UpdatePhase::Confirm,
                        noctur_core::update::UpdateStep::Installing => UpdatePhase::Installing,
                    };
                }
            }
        }
        Task::none()
    }

    fn on_done(&mut self, job: Job, result: Result<(), Error>) -> Task<Message> {
        match job {
            Job::Connection => self.model.busy = None,
            Job::Profile => self.model.switching = None,
            Job::Firewall => self.model.resetting_firewall = false,
            Job::Start => self.starting = false,
            _ => {}
        }
        // Shows what is so now, also where the window went ahead of it.
        self.read();
        if let Err(e) = &result {
            self.complain(e);
        }
        match job {
            Job::Connection => Task::batch([self.test_by_itself(), self.check_soon()]),
            Job::Mode | Job::Server => Task::batch([self.ask_groups(), self.check_soon()]),
            Job::Setting => Task::done(Message::CheckAddresses),
            Job::Ports => {
                if let Some(library) = self.library.clone() {
                    self.read_ports(&library);
                }
                Task::none()
            }
            Job::Import if result.is_ok() => {
                let name = self.model.profile.as_ref().map_or(String::new(), |profile| profile.name.clone());
                self.say(Words { title: self.model.t.imported.into(), text: name, support: None });
                Task::none()
            }
            Job::Firewall if result.is_ok() => {
                self.say(Words {
                    title: self.model.t.firewall_reset.into(),
                    text: String::new(),
                    support: None,
                });
                Task::none()
            }
            Job::Start | Job::Import | Job::Profile | Job::Typed | Job::Firewall => Task::none(),
        }
    }

    fn act(&mut self, action: Action) -> Task<Message> {
        let Some(library) = self.library.clone() else {
            return match action {
                Action::Quit | Action::AskToQuit => self.quit(),
                Action::Drag => self.window.map_or(Task::none(), window::drag),
                _ => Task::none(),
            };
        };
        // Whatever is pressed next closes the menu of a profile.
        if !matches!(action, Action::OpenProfileMenu { .. }) {
            self.model.profile_menu = None;
        }
        match action {
            Action::ConnectionsTab(_)
            | Action::OpenProcess(_)
            | Action::FilterConnections(_)
            | Action::ShowConnection(_)
            | Action::CloseConnection(_)
            | Action::CloseShownConnections
            | Action::PauseConnections
            | Action::CopyText(..)
            | Action::CopyMenu(_)
            | Action::ConnectionSettings(_)
            | Action::ConnectionInterval(_)
            | Action::ColumnMenu(_)
            | Action::ToggleColumn(_)
            | Action::SortTable(_)
            | Action::ConnectionsScrolled(_)
            | Action::FilterLogs(_)
            | Action::FollowLogs
            | Action::ClearLogs => return self.on_connections(library, action),
            Action::FilterRules(text) => self.model.rule_filter = text,
            Action::RulesScrolled(to) => self.model.rules_scrolled = to,
            Action::Resource(change) => return self.on_resource(library, change),
            Action::Draft(change) => return self.on_draft(library, change),
            Action::Editor(change) => return self.on_editor(library, change),
            Action::Undo | Action::Redo
                if self.model.editor.is_none() && self.model.rule_editor.is_some() =>
            {
                return self.on_rules(
                    library,
                    if action == Action::Undo { RuleChange::Undo } else { RuleChange::Redo },
                );
            }
            Action::Undo => return self.on_editor(library, EditorChange::Undo),
            Action::Redo => return self.on_editor(library, EditorChange::Redo),
            Action::EditRules(id) => {
                let id = id.unwrap_or_else(|| library.profiles().current.unwrap_or_else(|| "default".into()));
                self.model.rule_editor = Some(rule_editor(&library, id));
            }
            Action::RuleEdit(change) => return self.on_rules(library, change),
            Action::EditFile(id) => {
                let t = self.model.t;
                let (document, note) = match library.profile_text(&id) {
                    Ok(text) => {
                        (Some(crate::editor::Document::new(&text, crate::editor::Kind::Yaml, false)), None)
                    }
                    Err(e) => (None, Some(t.with_reason(t.file_unreadable, &e.to_string()))),
                };
                self.model.editor = Some(crate::model::EditorView {
                    opened: crate::model::Opened::next(),
                    purpose: Purpose::ProfileFile(id),
                    title: t.edit_subscription.into(),
                    document,
                    note,
                    busy: false,
                    checked: None,
                    changes: None,
                    asking: false,
                });
            }
            Action::Go(page) => {
                // From the app's menu only, since an editor covers the window: the page would change
                // behind it.
                if self.model.editor.is_some() || self.model.rule_editor.is_some() {
                    return Task::none();
                }
                let unsaved = self.model.page.sheet().is_some()
                    && self.model.draft.as_ref().is_some_and(|draft| draft.changed);
                if unsaved && page != self.model.page {
                    self.model.leaving = Some(page);
                    return Task::none();
                }
                if !self.model.native_update {
                    self.model.update_check = None;
                }
                self.model.page = page;
                self.model.seen.scrolled = 0.0;
                self.model.menu = None;
                if page == Page::Settings {
                    return self.open_settings(library);
                }
                if page == Page::Core {
                    return self.open_core(library);
                }
                if page == Page::Rules {
                    return read_rules(library);
                }
                self.model.editor = None;
                self.model.draft = page.sheet().map(|sheet| {
                    crate::drafts::read(sheet, &library.app_settings(), &library.core_settings())
                });
                if page == Page::Resources {
                    let m = &mut self.model;
                    m.resources.links = std::array::from_fn(|at| crate::page::saved_link(m, at));
                    m.resources.interval = crate::page::saved_interval(m);
                    return read_providers(library);
                }
            }
            Action::Connect(on) => {
                if on && self.model.method == Method::Tun && self.refuses_tun() {
                    return Task::none();
                }
                self.model.busy = Some(if on { Busy::Connecting } else { Busy::Disconnecting });
                return self.work(Job::Connection, async move {
                    if on { library.connect().await } else { library.disconnect().await }
                });
            }
            Action::ChangeMethod(method) => {
                if self.model.connected && method == Method::Tun && self.refuses_tun() {
                    return Task::none();
                }
                if self.model.connected {
                    self.model.busy = Some(Busy::Connecting);
                }
                self.model.method = method;
                return self.work(Job::Connection, async move { library.change_method(method).await });
            }
            Action::ChangeMode(mode) => {
                self.model.mode = mode;
                return self.work(Job::Mode, async move { library.set_mode(mode).await });
            }
            Action::UpdateProfile => {
                let Some(id) = self.model.profile.as_ref().map(|profile| profile.id.clone()) else {
                    return Task::none();
                };
                return self.act(Action::UpdateSubscription(id));
            }
            Action::UpdateSubscription(id) => {
                if !self.model.updating.insert(id.clone()) {
                    return Task::none();
                }
                return Task::future(async move {
                    let result = library.update_subscription(&id).await;
                    Message::Updated { id, result }
                });
            }
            Action::UpdateAll => return self.update_all(library),
            Action::AddProfile => {
                self.model.menu = None;
                self.model.form = Some(Form::new());
            }
            Action::EditProfile(id) => {
                self.model.form = self.model.profiles.iter().find(|item| item.id == id).map(Form::of);
            }
            Action::ChangeForm(change) => {
                if let Some(form) = &mut self.model.form {
                    form.change(change);
                }
            }
            Action::PasteLink => return iced::clipboard::read().map(Message::Pasted),
            Action::ChooseFile => system::choose_file(self.model.t.select_file),
            Action::EmptyProfile => {
                let blank = self.model.t.blank_profile;
                if let Some(form) = &mut self.model.form {
                    form.text = Some(EMPTY_PROFILE.into());
                    form.file = None;
                    if form.name.is_empty() {
                        form.name = blank.into();
                    }
                }
            }
            Action::SaveForm => return self.save_form(library),
            Action::CloseForm => self.model.form = None,
            Action::OpenProfileMenu { id, at } => {
                let open = self.model.profile_menu.take().is_some_and(|menu| menu.id == id);
                if !open {
                    self.model.profile_menu = Some(crate::model::ProfileMenu { id, at });
                }
            }
            Action::CloseProfileMenu => {}
            Action::AskToDelete(id) => {
                let name =
                    self.model.profiles.iter().find(|item| item.id == id).map(|item| item.name.clone());
                if let Some(name) = name {
                    self.model.question = Some(Question::DeleteProfile { id, name });
                }
            }
            Action::OpenProfileFile(id) => system::open_file(&library.paths().profile(&id)),
            Action::MoveProfile { from, to } => {
                if from >= self.model.profiles.len() || to >= self.model.profiles.len() {
                    return Task::none();
                }
                // Shown at once; the library's event brings the saved order.
                let moved = self.model.profiles.remove(from);
                self.model.profiles.insert(to, moved);
                let ids: Vec<String> = self.model.profiles.iter().map(|item| item.id.clone()).collect();
                if let Err(e) = library.order_profiles(&ids) {
                    self.complain(&e);
                    self.read();
                }
            }
            Action::OpenLink(link) => system::open_link(&link),
            Action::ToggleGroup(name) => {
                if !self.model.open_groups.remove(&name) {
                    self.model.open_groups.insert(name);
                }
            }
            Action::ToggleAllGroups => {
                let names = self.model.groups.iter().map(|group| group.proxy.name.clone());
                let all = names.clone().all(|name| self.model.open_groups.contains(&name));
                self.model.open_groups = if all { HashSet::new() } else { names.collect() };
            }
            Action::SearchGroup(name, None) => {
                self.model.searches.remove(&name);
            }
            Action::SearchGroup(name, Some(search)) => {
                let new = self.model.searches.insert(name.clone(), search).is_none();
                if new {
                    return operation::focus(page::group_field(&name));
                }
            }
            Action::LocateServer(name) => {
                let Some(now) = self
                    .model
                    .groups
                    .iter()
                    .find(|group| group.proxy.name == name)
                    .map(|group| group.proxy.now.clone())
                else {
                    return Task::none();
                };
                self.model.open_groups.insert(name.clone());
                let y = page::group_offset(&self.model, &name, &now);
                return operation::scroll_to(page::GROUP_LIST, scrollable::AbsoluteOffset { x: 0.0, y });
            }
            Action::TestServers(name) => {
                if !self.model.testing_groups.insert(name.clone()) {
                    return Task::none();
                }
                return self.test_servers(&name);
            }
            Action::TestServer { group, server } => return self.test_server(&group, &server),
            Action::Unpin(group) => {
                return self.work(Job::Server, async move { Ok(library.api().unpin(&group).await?) });
            }
            Action::OpenGroupSettings => {
                let app = library.app_settings();
                let number = |key: &str| app.get::<i64>(key).map(|n| n.to_string()).unwrap_or_default();
                self.model.group_settings = Some(GroupFields {
                    url: app.get::<String>("delayTestUrl").unwrap_or_default(),
                    at_once: number("delayTestConcurrency"),
                    timeout: number("delayTestTimeout"),
                });
            }
            Action::CloseGroupSettings => self.model.group_settings = None,
            Action::ChangeView(change) => self.change_view(&library, change),
            Action::Set(key, value) => return self.set(library, key, value),
            Action::Type(which @ (Typed::Fps | Typed::DetectInterval | Typed::DetectBypass), text) => {
                return self.type_setting(&library, which, text);
            }
            Action::Type(which, text) => return self.type_core_setting(&library, which, text),
            Action::Core(change) => return self.change_core(library, change),
            Action::InstallUpdate => {
                let Some(update) = self.update.clone() else { return Task::none() };
                if let Some(line) = &mut self.model.update {
                    line.phase = UpdatePhase::Checking;
                    line.notes_open = false;
                }
                return Task::future(
                    async move { Message::UpdateChosen(library.newest_update(&update).await) },
                );
            }
            Action::CancelUpdate => library.cancel_update(),
            Action::ToggleNotes => {
                if let Some(line) = &mut self.model.update {
                    line.notes_open = !line.notes_open;
                }
            }
            Action::RecordShortcut(setting) => {
                let saved = self.model.app.0.str(setting).unwrap_or_default().to_owned();
                self.model.recording = Some((setting, saved));
            }
            Action::SaveShortcut => {
                let Some((setting, keys)) = self.model.recording.take() else { return Task::none() };
                match self.shortcuts.set(setting, &keys) {
                    Ok(()) => return self.set(library, setting, Value::Text(keys)),
                    Err(_) => {
                        let t = self.model.t;
                        self.warn(Words { title: t.shortcut_failed.into(), text: keys, support: None });
                    }
                }
            }
            Action::PickHome(minimal) => self.model.wants_minimal = minimal,
            Action::KeepHome => {
                let minimal = self.model.wants_minimal;
                let mut patch = Map::new();
                patch.set(noctur_core::settings::app::CHOOSE_HOME, false);
                patch.set("homeLayout", if minimal { "minimal" } else { "full" });
                if minimal {
                    // Settings, Appearance turns them on again.
                    patch.set("homeTraffic", false);
                    patch.set("addressLookup", false);
                }
                if let Err(e) = library.change_app_settings(&patch) {
                    self.complain(&e);
                }
            }
            Action::Skin(skin) => {
                let mut patch = Map::new();
                match skin {
                    Some(skin) => {
                        patch.set("palette", if skin == Skin::Void { "void" } else { "eclipse" });
                        patch.set("background", "gradient");
                    }
                    None => patch.set("background", "flat"),
                }
                if let Err(e) = library.change_app_settings(&patch) {
                    self.complain(&e);
                }
            }
            Action::StartAtLogin(on) => {
                self.model.starts_at_login = None;
                return Task::future(async move {
                    let result = match library.set_start_at_login(on).await {
                        Ok(()) => library.starts_at_login().await,
                        Err(e) => Err(e),
                    };
                    Message::LoginItem(result)
                });
            }
            Action::UseMethod(method, on) => {
                if !on {
                    let used = self.model.connected && self.model.method == method;
                    return if used { self.act(Action::Connect(false)) } else { Task::none() };
                }
                if method == Method::Tun && self.refuses_tun() {
                    return Task::none();
                }
                if self.model.connected {
                    return self.act(Action::ChangeMethod(method));
                }
                self.model.busy = Some(Busy::Connecting);
                self.model.method = method;
                return self.work(Job::Connection, async move {
                    library.change_method(method).await?;
                    library.connect().await
                });
            }
            Action::OnTop(on) => {
                self.model.on_top = on;
                let level = if on { window::Level::AlwaysOnTop } else { window::Level::Normal };
                return self.window.map_or(Task::none(), |id| window::set_level(id, level));
            }
            Action::CloseUpdateCheck => self.model.update_check = None,
            Action::About => {
                // The core in use may have changed since its version was read.
                return Task::future(async move {
                    Message::About(library.api().version().await.ok().map(|version| version.version))
                });
            }
            Action::CheckForUpdate => {
                // One that is under way is what there is to show.
                if self.updating() {
                    self.model.update_check = Some(UpdateCheck::Found);
                    return Task::none();
                }
                self.model.update_check = Some(UpdateCheck::Looking);
                return Task::future(async move {
                    let update = library.check_for_update().await;
                    Message::UpdateChecked { result: update, said: true }
                });
            }
            #[cfg(windows)]
            Action::ResetFirewall => {
                self.model.resetting_firewall = true;
                return self.work(Job::Firewall, async move { library.set_up_firewall().await });
            }
            #[cfg(windows)]
            Action::OpenLoopbackTool => {
                return self.work(Job::Typed, async move { library.open_loopback_tool().await });
            }
            #[cfg(not(windows))]
            Action::ResetFirewall | Action::OpenLoopbackTool => {}
            Action::GoToSection(at) => {
                let y = page::go_to_section(&mut self.model, at);
                return operation::scroll_to(page::SETTINGS_LIST, scrollable::AbsoluteOffset { x: 0.0, y });
            }
            Action::SettingsScrolled(y, end) => page::settings_scrolled(&mut self.model, y, end),
            Action::OpenMenu { group, at } => return self.open_menu(group, at),
            Action::CloseMenu => self.model.menu = None,
            Action::Search(search) => {
                if let Some(menu) = &mut self.model.menu {
                    menu.search = search;
                    menu.focused = None;
                }
            }
            Action::Choose { group, member } => {
                self.model.menu = None;
                let Some(shown) = self.model.groups.iter_mut().find(|shown| shown.proxy.name == group) else {
                    return Task::none();
                };
                if shown.proxy.now == member {
                    return Task::none();
                }
                Arc::make_mut(&mut shown.proxy).now.clone_from(&member);
                return self.work(Job::Server, async move { library.select_proxy(&group, &member).await });
            }
            Action::TestAll => return self.test_all(),
            Action::ShowAddresses(yes) => {
                let patch: Map = [("addressLookup", yes)].into_iter().collect();
                return self.work(Job::Setting, async move { library.change_app_settings(&patch) });
            }
            Action::CheckAddress(side) => return self.check(side, true),
            Action::Copy(side, text) => {
                self.model.address(side).copied = true;
                let shown = Task::future(async move {
                    tokio::time::sleep(Duration::from_millis(1200)).await;
                    Message::CopyShown(side)
                });
                return Task::batch([iced::clipboard::write(text), shown]);
            }
            Action::PointAtSpeed(speed) => self.model.pointed_speed = speed,
            Action::Scrolled => self.model.menu = None,
            Action::Drag => return self.window.map_or(Task::none(), window::drag),
            Action::Zoom => {
                let Some(id) = self.window else { return Task::none() };
                return window::toggle_maximize::<Message>(id)
                    .chain(window::is_maximized(id).map(Message::Maximized));
            }
            Action::Minimize => return self.window.map_or(Task::none(), |id| window::minimize(id, true)),
            Action::CloseWindow => return self.close_window("the window's own close button"),
            Action::Resize(direction) => {
                return self.window.map_or(Task::none(), |id| window::drag_resize(id, direction.direction()));
            }
            Action::Dismiss(id) => self.dismiss(id),
            Action::Answer(yes) => return self.answer(yes),
            Action::ShowWindow => return self.show_window("Show Window"),
            Action::SelectProfile(id) => {
                if self.model.current_is(&id) || self.model.switching.is_some() {
                    return Task::none();
                }
                self.model.switching = Some(id.clone());
                return self.work(Job::Profile, async move { library.select_profile(&id).await });
            }
            Action::TestGroup(name) => {
                let group = self.model.groups.iter().find(|group| group.proxy.name == name);
                let url = group.and_then(|group| group.test_url.clone());
                return Task::future(async move {
                    // What failed shows in the groups, which are read again after this.
                    let _ = library.test_group(&name, url.as_deref()).await;
                    Message::GroupTested
                });
            }
            Action::ShowFolder(folder) => system::open_folder(&match folder {
                Folder::Logs => library.paths().logs(),
                Folder::Data => library.paths().data().to_owned(),
            }),
            Action::Restart => match library.open_again() {
                Ok(()) => return self.quit(),
                Err(e) => self.complain(&e),
            },
            Action::AskToQuit => {
                let quick =
                    self.last_quit.replace(Instant::now()).is_some_and(|at| at.elapsed() < QUICK_QUIT);
                if self.window.is_none() || quick {
                    return self.quit();
                }
                self.model.menu = None;
                self.model.question = Some(Question::Quit);
                return self.show_window("the question before quitting");
            }
            Action::Quit => return self.quit(),
        }
        Task::none()
    }

    fn answer(&mut self, yes: bool) -> Task<Message> {
        match self.model.question.take().filter(|_| yes) {
            Some(Question::Quit) => self.quit(),
            Some(Question::Import { url, name }) => {
                let Some(library) = self.library.clone() else { return Task::none() };
                self.work(Job::Import, async move {
                    library.add_subscription(NewSubscription { url, name, ..Default::default() }).await?;
                    Ok(())
                })
            }
            Some(Question::DeleteProfile { id, .. }) => {
                let Some(library) = self.library.clone() else { return Task::none() };
                self.work(Job::Profile, async move { library.remove_profile(&id).await })
            }
            None => Task::none(),
        }
    }

    /// Shows a newer Noctur on Home.
    /// An update was started, and has not ended.
    fn updating(&self) -> bool {
        self.model.update.as_ref().is_some_and(|line| line.phase != UpdatePhase::Offered)
    }

    fn offer(&mut self, update: noctur_core::update::Update) {
        self.model.update = Some(UpdateLine {
            version: update.version.clone(),
            notes: update.notes.clone(),
            page: update.page.clone(),
            installable: update.installable(),
            phase: UpdatePhase::Offered,
            notes_open: false,
        });
        self.update = Some(update);
    }

    /// Looks for a newer Noctur, unless Settings says not to. Nothing is said about the answer: a newer
    /// version shows on Home.
    fn check_for_update(&self) -> Task<Message> {
        let Some(library) = self.library.clone() else { return Task::none() };
        if library.app_settings().0.bool("checkUpdates") == Some(false) {
            return Task::none();
        }
        Task::future(async move {
            Message::UpdateChecked { result: library.check_for_update().await, said: false }
        })
    }

    /// What a system-wide shortcut does, as in 1.5.
    fn on_shortcut(&mut self, setting: &str) -> Task<Message> {
        let used = |method| self.model.connected && self.model.method == method;
        let action = match setting {
            "showWindowShortcut" if self.window.is_some() && self.focused => {
                return self.close_window("the show-window shortcut");
            }
            "showWindowShortcut" => return self.show_window("the show-window shortcut"),
            "triggerSysProxyShortcut" => Action::UseMethod(Method::SysProxy, !used(Method::SysProxy)),
            "triggerTunShortcut" => Action::UseMethod(Method::Tun, !used(Method::Tun)),
            "ruleModeShortcut" => Action::ChangeMode(Mode::Rule),
            // A subscription can forbid the global mode; 1.5 then does nothing.
            "globalModeShortcut"
                if self.model.profile.as_ref().is_some_and(|p| p.global_mode == Some(false)) =>
            {
                return Task::none();
            }
            "globalModeShortcut" => Action::ChangeMode(Mode::Global),
            "directModeShortcut" => Action::ChangeMode(Mode::Direct),
            "restartAppShortcut" => Action::Restart,
            _ => return Task::none(),
        };
        self.act(action)
    }

    // The Core page.

    /// Reads what the Core page shows: the cores, the rights for TUN, the ports, the network interfaces.
    fn open_core(&mut self, library: Arc<Noctur>) -> Task<Message> {
        let (app, core) = (library.app_settings(), library.core_settings());
        let list = crate::page::joined;
        let defaults = noctur_core::settings::defaults::core();
        let number = |key: &str| {
            core.0.i64(key).or_else(|| defaults.i64(key)).map(|n| n.to_string()).unwrap_or_default()
        };
        self.model.core_fields = crate::model::CoreFields {
            log_days: app.max_log_days().to_string(),
            ports: Default::default(),
            lan_allowed: list(core.0.get("lan-allowed-ips")),
            lan_denied: list(core.0.get("lan-disallowed-ips")),
            authentication: list(core.0.get("authentication")),
            skip_authentication: list(core.0.get("skip-auth-prefixes")),
            trusted_paths: app.safe_paths().join(", "),
            keep_alive_interval: number("keep-alive-interval"),
            keep_alive_idle: number("keep-alive-idle"),
            controller: core.0.str("external-controller").unwrap_or_default().to_owned(),
            secret: core.0.str("secret").unwrap_or_default().to_owned(),
            origins: list(core.0.map("external-controller-cors").and_then(|cors| cors.get("allow-origins"))),
        };
        self.read_ports(&library);
        let mut names: Vec<String> = noctur_core::platform::network::interfaces()
            .into_iter()
            .map(|interface| interface.name)
            .collect();
        names.dedup();
        self.model.cores.interfaces = names;
        self.find_cores(&library);
        self.model.cores.tun_rights = None;
        let (state, newest) = (library.clone(), library);
        let state =
            Task::future(
                async move { Message::CoreState(state.core_versions().await, state.tun_rights().await) },
            );
        if !crate::page::MANAGES_CORES {
            return state;
        }
        Task::batch([state, Task::future(async move { Message::NewestCore(newest.latest_core().await) })])
    }

    /// The ports the core gets, from the profile in use and the settings.
    fn read_ports(&mut self, library: &Noctur) {
        let current = library.profiles().current.unwrap_or_else(|| "default".into());
        let profile =
            library.profile_text(&current).ok().and_then(|text| noctur_core::yaml::parse_map(&text).ok());
        let profile = profile.unwrap_or_default();
        let ports =
            noctur_core::config::ports::ports(&profile, &library.core_settings(), &library.app_settings());
        for port in &ports {
            if let Some(at) = noctur_core::config::ports::PORT_KEYS.iter().position(|key| *key == port.key) {
                self.model.core_fields.ports[at] = port.value.to_string();
            }
        }
        self.model.cores.ports = ports.to_vec();
    }

    fn find_cores(&mut self, library: &Noctur) {
        let found = library.find_cores();
        self.model.cores.found = found.iter().map(|path| path.to_string_lossy().into_owned()).collect();
    }

    fn change_core(&mut self, library: Arc<Noctur>, change: crate::model::CoreChange) -> Task<Message> {
        use crate::model::CoreChange;
        use noctur_core::config::ports::PORT_KEYS;
        let app_patch = |pairs: &[(&str, Node)]| -> Map {
            let mut patch = Map::new();
            for (key, value) in pairs {
                patch.set(*key, value.clone());
            }
            patch
        };
        let restart = |library: Arc<Noctur>, patch: Map| async move {
            library.change_app_settings(&patch)?;
            library.restart_core().await
        };
        let done = |task: Task<Message>| task;
        match change {
            CoreChange::Use(version) => {
                self.model.cores.busy = Some(version.clone().unwrap_or_else(|| "builtin".into()));
                done(Task::future(async move {
                    let result = library.use_core(version.as_deref()).await.map(|()| version);
                    Message::CoreUsed(result)
                }))
            }
            CoreChange::Download => {
                let Some(release) = self.newest_core.clone() else { return Task::none() };
                self.model.cores.busy = Some("download".into());
                Task::future(async move {
                    let result =
                        library.download_core(&release).await.map(|()| Some(release.version.clone()));
                    Message::CoreUsed(result)
                })
            }
            CoreChange::Remove(version) => {
                self.model.cores.busy = Some(format!("remove {version}"));
                Task::future(async move {
                    let result = library.remove_core(&version).await.map(|()| None);
                    Message::CoreUsed(result.map(|_: Option<String>| None))
                })
            }
            CoreChange::System(on) => {
                let mut pairs = vec![("core", Node::from(if on { "system" } else { "mihomo" }))];
                let chosen = library.app_settings().0.str("systemCorePath").map(str::to_owned);
                if on && chosen.is_none_or(|path| path.is_empty()) {
                    // Looked for again, as the user may just have put one there.
                    self.find_cores(&library);
                    let Some(first) = self.model.cores.found.first() else {
                        self.warn(message::no_system_core(self.model.t));
                        return Task::none();
                    };
                    pairs.push(("systemCorePath", Node::from(first.as_str())));
                }
                self.work(Job::Setting, restart(library, app_patch(&pairs)))
            }
            CoreChange::SystemPath(path) => {
                self.work(Job::Setting, restart(library, app_patch(&[("systemCorePath", Node::from(path))])))
            }
            CoreChange::GrantRights | CoreChange::RevokeRights => {
                let grant = change == CoreChange::GrantRights;
                self.model.cores.tun_rights = None;
                Task::future(async move {
                    let result = if grant {
                        library.grant_tun_rights().await
                    } else {
                        library.revoke_tun_rights().await
                    };
                    Message::Rights(library.tun_rights().await, result)
                })
            }
            CoreChange::Set(path, value) => {
                let value = match value {
                    Value::Bool(on) => Node::from(on),
                    Value::Text(text) => Node::from(text),
                    Value::Number(n) => Node::from(n),
                };
                // mihomo reads the external controller, its panel and CORS only when it starts.
                if path[0].starts_with("external-") {
                    self.work(Job::Setting, restart_with(library, nested(path, value)))
                } else {
                    self.work(Job::Setting, apply_core(library, nested(path, value)))
                }
            }
            CoreChange::ConfirmOrigins => {
                let origins = &self.model.core_fields.origins;
                let list = Node::Seq(
                    origins
                        .split(',')
                        .map(str::trim)
                        .filter(|item| !item.is_empty())
                        .map(Node::from)
                        .collect(),
                );
                let patch = nested(&["external-controller-cors", "allow-origins"], list);
                self.work(Job::Setting, restart_with(library, patch))
            }
            CoreChange::Switch(key, on) => {
                self.work(Job::Setting, restart(library, app_patch(&[(key, Node::from(on))])))
            }
            CoreChange::ConfirmPort(at) => {
                let Ok(port) = self.model.core_fields.ports[at].parse::<u16>() else { return Task::none() };
                let key = PORT_KEYS[at];
                let mut custom = library.app_settings().custom_ports();
                if !custom.iter().any(|known| known == key) {
                    custom.push(key.into());
                }
                let custom = Node::Seq(custom.iter().map(|key| Node::from(key.as_str())).collect());
                if let Err(e) = library.change_app_settings(&app_patch(&[("customPorts", custom)])) {
                    self.complain(&e);
                    return Task::none();
                }
                self.work(Job::Ports, apply_core(library, nested(&[key], Node::from(i64::from(port)))))
            }
            CoreChange::ConfirmController => {
                let address = self.model.core_fields.controller.trim().to_owned();
                if !crate::page::valid_controller(&address) {
                    return Task::none();
                }
                let mut patch = nested(&["external-controller"], Node::from(address.as_str()));
                let saved = library.core_settings();
                if needs_secret(&address, saved.0.str("secret").unwrap_or_default()) {
                    // What stands in the field and was not confirmed yet is the user's own choice.
                    let typed = Some(self.model.core_fields.secret.clone()).filter(|typed| !typed.is_empty());
                    // Without one the controller stays as it is.
                    let Some(secret) = typed.or_else(random_secret) else { return Task::none() };
                    patch.set("secret", secret.as_str());
                    self.model.core_fields.secret = secret;
                }
                self.work(Job::Setting, restart_with(library, patch))
            }
            CoreChange::ConfirmSecret => {
                let secret = self.model.core_fields.secret.clone();
                self.work(Job::Setting, restart_with(library, nested(&["secret"], Node::from(secret))))
            }
            CoreChange::NewSecret => {
                if let Some(secret) = random_secret() {
                    self.model.core_fields.secret = secret;
                }
                Task::none()
            }
            CoreChange::OpenPanel => {
                let core = library.core_settings();
                let text = |key| core.0.str(key).unwrap_or_default();
                system::open_link(&panel_link(
                    text("external-controller"),
                    text("secret"),
                    text("external-ui-url"),
                ));
                Task::none()
            }
            CoreChange::UpdatePanel => {
                self.model.cores.busy = Some("panel".into());
                Task::future(async move {
                    Message::PanelUpdated(library.api().update_panel().await.map_err(Error::from))
                })
            }
            CoreChange::ResetPort(at) => {
                let key = PORT_KEYS[at];
                let custom = library.app_settings().custom_ports();
                let custom = Node::Seq(
                    custom.iter().filter(|known| *known != key).map(|key| Node::from(key.as_str())).collect(),
                );
                if let Err(e) = library.change_app_settings(&app_patch(&[("customPorts", custom)])) {
                    self.complain(&e);
                    return Task::none();
                }
                self.work(Job::Ports, apply_core(library, Map::new()))
            }
        }
    }

    fn type_core_setting(&mut self, library: &Noctur, which: Typed, text: String) -> Task<Message> {
        let digits: String = text.chars().filter(char::is_ascii_digit).take(5).collect();
        let list = |text: &str| {
            Node::Seq(
                text.split(',').map(str::trim).filter(|item| !item.is_empty()).map(Node::from).collect(),
            )
        };
        // Shown in red until every address reads as one.
        let ranges = |text: &str| crate::drafts::are_ranges(text).then(|| list(text));
        let fields = &mut self.model.core_fields;
        let core_patch = match which {
            Typed::LogDays => {
                fields.log_days = digits.clone();
                if let Ok(days) = digits.parse::<i64>().map(|days| days.max(1)) {
                    let mut patch = Map::new();
                    patch.set("maxLogDays", days);
                    if let Err(e) = library.change_app_settings(&patch) {
                        self.complain(&e);
                    }
                }
                return Task::none();
            }
            Typed::Port(at) => {
                // Saved with Confirm, as in 1.5.
                fields.ports[at] = digits
                    .chars()
                    .take(5)
                    .collect::<String>()
                    .parse::<u32>()
                    .map_or(String::new(), |n| n.min(65535).to_string());
                return Task::none();
            }
            Typed::TrustedPaths => {
                fields.trusted_paths = text.clone();
                let mut patch = Map::new();
                patch.set("safePaths", list(&text));
                if let Err(e) = library.change_app_settings(&patch) {
                    self.complain(&e);
                }
                return Task::none();
            }
            Typed::LanAllowed => {
                fields.lan_allowed = text.clone();
                let Some(allowed) = ranges(&text) else { return Task::none() };
                nested(&["lan-allowed-ips"], allowed)
            }
            Typed::LanDenied => {
                fields.lan_denied = text.clone();
                let Some(denied) = ranges(&text) else { return Task::none() };
                nested(&["lan-disallowed-ips"], denied)
            }
            Typed::Authentication => {
                fields.authentication = text.clone();
                nested(&["authentication"], list(&text))
            }
            Typed::SkipAuthentication => {
                fields.skip_authentication = text.clone();
                let Some(skipped) = ranges(&text) else { return Task::none() };
                nested(&["skip-auth-prefixes"], skipped)
            }
            Typed::KeepAliveInterval | Typed::KeepAliveIdle => {
                let key =
                    if which == Typed::KeepAliveIdle { "keep-alive-idle" } else { "keep-alive-interval" };
                if which == Typed::KeepAliveIdle {
                    fields.keep_alive_idle = digits.clone();
                } else {
                    fields.keep_alive_interval = digits.clone();
                }
                match digits.parse::<i64>() {
                    Ok(n) => nested(&[key], Node::from(n)),
                    Err(_) => return Task::none(),
                }
            }
            Typed::Controller => {
                fields.controller = text;
                return Task::none();
            }
            Typed::Secret => {
                fields.secret = text;
                return Task::none();
            }
            Typed::Origins => {
                fields.origins = text;
                return Task::none();
            }
            Typed::Fps | Typed::DetectInterval | Typed::DetectBypass => return Task::none(),
        };
        // What is typed is saved for the next start and reload, without reloading the core at every key.
        let Some(library) = self.library.clone() else { return Task::none() };
        self.work(Job::Typed, async move {
            library.change_core_settings(&core_patch).await?;
            // The ports would stay open without the new password until something else reloads the config.
            if which == Typed::Authentication { library.reload_after_typing().await } else { Ok(()) }
        })
    }

    // Settings.

    /// Reads what Settings shows that the saved settings do not hold.
    fn open_settings(&mut self, library: Arc<Noctur>) -> Task<Message> {
        let app = library.app_settings();
        let fps = self.model.fps;
        self.model.fields.fps = (![24, 30, 60].contains(&fps)).then(|| fps.to_string());
        self.model.fields.interval = app.network_detection_seconds().to_string();
        self.model.fields.bypass = app.network_detection_bypass().join(", ");
        self.model.section = 0;
        self.model.settings_end = None;
        self.read_ports(&library);
        let login = library.clone();
        Task::batch([
            Task::future(async move { Message::LoginItem(login.starts_at_login().await) }),
            Task::future(async move {
                Message::CoreVersion(library.api().version().await.ok().map(|version| version.version))
            }),
        ])
    }

    fn set(&mut self, library: Arc<Noctur>, key: &'static str, value: Value) -> Task<Message> {
        let mut patch = Map::new();
        match value {
            Value::Bool(on) => patch.set(key, on),
            Value::Text(text) => patch.set(key, text),
            Value::Number(n) => patch.set(key, n),
        }
        if key == "backgroundFps" {
            self.model.fields.fps = None;
        }
        if let ("controlDns" | "controlSniff", Some(on)) = (key, patch.bool(key)) {
            return self.work(Job::Setting, async move { library.take_over(key, on).await });
        }
        if let Err(e) = library.change_app_settings(&patch) {
            self.complain(&e);
        }
        Task::none()
    }

    fn type_setting(&mut self, library: &Noctur, which: Typed, text: String) -> Task<Message> {
        let digits: String = text.chars().filter(char::is_ascii_digit).take(5).collect();
        let fields = &mut self.model.fields;
        let (key, value) = match which {
            Typed::Fps if text.is_empty() && fields.fps.is_none() => {
                // "Custom" was chosen: the rate in use stays until another is typed.
                fields.fps = Some(self.model.fps.to_string());
                return Task::none();
            }
            Typed::Fps => {
                fields.fps = Some(digits.clone());
                // As in 1.5: from 1 to 120.
                match digits.parse::<i64>() {
                    Ok(n) => ("backgroundFps", Node::from(n.clamp(1, 120))),
                    Err(_) => return Task::none(),
                }
            }
            Typed::DetectInterval => {
                fields.interval = digits.clone();
                match digits.parse::<i64>() {
                    Ok(n) if n >= 1 => ("networkDetectionInterval", Node::from(n)),
                    _ => return Task::none(),
                }
            }
            Typed::DetectBypass => {
                let names = text.split(',').map(str::trim).filter(|name| !name.is_empty());
                let list = Node::Seq(names.map(Node::from).collect());
                fields.bypass = text;
                ("networkDetectionBypass", list)
            }
            _ => return Task::none(),
        };
        let mut patch = Map::new();
        patch.set(key, value);
        if let Err(e) = library.change_app_settings(&patch) {
            self.complain(&e);
        }
        Task::none()
    }

    // Profiles.

    /// Downloads every subscription again, one after the other, the one in use last as in 1.5.
    fn update_all(&mut self, library: Arc<Noctur>) -> Task<Message> {
        if std::mem::replace(&mut self.model.updating_all, true) {
            return Task::none();
        }
        let current = self.model.profile.as_ref().map(|profile| profile.id.clone());
        let mut ids: Vec<String> = self
            .model
            .profiles
            .iter()
            .filter(|item| item.is_remote() && Some(&item.id) != current.as_ref())
            .map(|item| item.id.clone())
            .collect();
        ids.extend(self.model.profile.iter().filter(|item| item.is_remote()).map(|item| item.id.clone()));
        Task::stream(iced::stream::channel(
            4,
            async move |mut to: iced::futures::channel::mpsc::Sender<Message>| {
                use iced::futures::SinkExt;
                for id in ids {
                    let result = library.update_subscription(&id).await;
                    let _ = to.send(Message::Updated { id, result }).await;
                }
                let _ = to.send(Message::AllUpdated).await;
            },
        ))
    }

    fn save_form(&mut self, library: Arc<Noctur>) -> Task<Message> {
        let Some(form) = self.model.form.as_mut().filter(|form| form.can_save()) else { return Task::none() };
        form.saving = true;
        let form = form.clone();
        let name = form.name.trim().to_owned();
        let edited = form.id.as_ref().and_then(|id| self.model.profiles.iter().find(|item| item.id == *id));
        let edited = edited.map(|item| form.apply(item));
        let current = form.id.as_ref().is_some_and(|id| self.model.current_is(id));
        let saved = async move {
            match (edited, form.local, form.text.clone()) {
                (Some(item), ..) => {
                    library.edit_profile(item)?;
                    // As in 1.5, which reloads the profile in use after its entry changes.
                    if current && library.core_is_running() {
                        library.reload_config().await?;
                    }
                }
                (None, true, Some(text)) => {
                    library.add_local_profile(&name, &text).await?;
                }
                (None, ..) => {
                    let subscription = NewSubscription {
                        url: form.link.trim().to_owned(),
                        name: Some(name).filter(|name| !name.is_empty()),
                        user_agent: Some(form.agent.trim().to_owned()).filter(|agent| !agent.is_empty()),
                        use_proxy: form.use_proxy,
                        skip_check: !form.verify,
                        interval: form.minutes(),
                        no_auto_update: !form.auto_update,
                    };
                    library.add_subscription(subscription).await?;
                }
            }
            Ok(())
        };
        Task::perform(saved, Message::Saved)
    }

    /// A file dropped on Profiles becomes a local profile, named after it.
    fn import_file(&mut self, file: std::path::PathBuf) -> Task<Message> {
        let Some(library) = self.library.clone() else { return Task::none() };
        let known = file.extension().and_then(|end| end.to_str()).is_some_and(|end| {
            ["yml", "yaml", "json", "jsonc", "json5", "txt"].contains(&end.to_lowercase().as_str())
        });
        if !known {
            let t = self.model.t;
            self.warn(Words { title: t.unsupported_file.into(), text: String::new(), support: None });
            return Task::none();
        }
        let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        self.work(Job::Profile, async move {
            let text = tokio::fs::read_to_string(&file).await?;
            library.add_local_profile(&name, &text).await.map(drop)
        })
    }

    /// The development build keeps the TUN off, and says so.
    fn refuses_tun(&mut self) -> bool {
        if !self.model.development {
            return false;
        }
        let t = self.model.t;
        self.warn(Words { title: t.tun_off.into(), text: t.no_tun_in_development.into(), support: None });
        true
    }

    // The groups and their delays.

    fn ask_groups(&mut self) -> Task<Message> {
        self.asked += 1;
        self.request_groups(0)
    }

    fn request_groups(&self, attempt: u8) -> Task<Message> {
        let (Some(library), asked) = (self.library.clone(), self.asked) else { return Task::none() };
        Task::future(async move {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Message::Groups { asked, attempt, groups: library.groups().await }
        })
    }

    fn take_groups(&mut self, asked: u64, attempt: u8, groups: Result<Vec<Group>, Error>) -> Task<Message> {
        // A newer request is under way.
        if asked != self.asked {
            return Task::none();
        }
        let Ok(groups) = groups else {
            return if attempt < GROUP_ATTEMPTS { self.request_groups(attempt + 1) } else { Task::none() };
        };
        for group in &groups {
            if self.seen_groups.insert(group.proxy.name.clone()) && self.model.view.expand {
                self.model.open_groups.insert(group.proxy.name.clone());
            }
        }
        self.model.groups = groups;
        self.menus_stale = true;
        // Results that came before the request was made are in the answer.
        self.fresh_since.retain(|_, since| *since >= asked);
        self.model.fresh.retain(|server, _| self.fresh_since.contains_key(server));
        Task::batch([self.pictures(), self.test_by_itself(), Task::done(Message::CheckAddresses)])
    }

    /// Tests all groups once for each start of the core, as soon as they can be tested.
    fn test_by_itself(&mut self) -> Task<Message> {
        let Some(library) = &self.library else { return Task::none() };
        let start = library.core_starts();
        let due = self.model.live() && self.providers_ready && !self.model.groups.is_empty();
        if !due || self.tested_start == start || !library.may_test_by_itself() {
            return Task::none();
        }
        self.tested_start = start;
        self.test_all()
    }

    fn test_all(&mut self) -> Task<Message> {
        let Some(library) = self.library.clone() else { return Task::none() };
        if std::mem::replace(&mut self.model.testing_all, true) {
            return Task::none();
        }
        let groups: Vec<_> = self
            .model
            .groups
            .iter()
            .map(|group| (group.proxy.name.clone(), group.test_url.clone()))
            .collect();
        Task::future(async move {
            let free = Arc::new(Semaphore::new(GROUPS_AT_ONCE));
            let mut tests = JoinSet::new();
            for (name, url) in groups {
                let (library, free) = (library.clone(), free.clone());
                tests.spawn(async move {
                    let _turn = free.acquire().await;
                    // What failed shows in the groups, which are read again after this.
                    let _ = library.test_group(&name, url.as_deref()).await;
                });
            }
            while tests.join_next().await.is_some() {}
            Message::AllTested
        })
    }

    /// Opens a group's menu, or closes it when it is open, and tests the group's servers one by one, so
    /// that each value shows as soon as it is known.
    fn open_menu(&mut self, name: String, at: iced::Point) -> Task<Message> {
        if self.model.menu.take().is_some_and(|menu| menu.group == name) {
            return Task::none();
        }
        let Some(group) = self.model.groups.iter().find(|group| group.proxy.name == name) else {
            return Task::none();
        };
        let current =
            group.members.iter().position(|member| member.proxy.name == group.proxy.now).unwrap_or(0);
        let y = page::menu_offset(group, group.members.len(), current);
        let show = operation::scroll_to(page::MENU_LIST, scrollable::AbsoluteOffset { x: 0.0, y });
        self.model.menu = Some(Menu {
            group: name.clone(),
            at,
            search: String::new(),
            focused: None,
            since: Instant::now(),
        });
        if !self.model.live() {
            return show;
        }
        Task::batch([show, self.test_servers(&name)])
    }

    /// Tests a group's servers one by one, so that each value shows as soon as it is known.
    fn test_servers(&mut self, name: &str) -> Task<Message> {
        let Some(library) = self.library.clone() else { return Task::none() };
        let Some(group) = self.model.groups.iter().find(|group| group.proxy.name == name) else {
            return Task::none();
        };
        let url = group.test_url.clone();
        let servers: Vec<_> = group
            .members
            .iter()
            .filter(|member| !member.is_direct() && !self.model.waiting.contains(&member.proxy.name))
            .map(|member| {
                (member.proxy.name.clone(), end(member).name.clone(), member.proxy.provider.clone())
            })
            .collect();
        self.model.waiting.extend(servers.iter().map(|(name, ..)| name.clone()));
        let at_once = library.app_settings().get::<usize>("delayTestConcurrency").filter(|n| *n > 0);
        let free = Arc::new(Semaphore::new(at_once.unwrap_or(TESTS_AT_ONCE)));
        let group = name.to_owned();
        let tests =
            iced::stream::channel(16, async move |mut to: iced::futures::channel::mpsc::Sender<Message>| {
                use iced::futures::SinkExt;
                let mut tests = JoinSet::new();
                for (server, shown, provider) in servers {
                    let (library, free, url) = (library.clone(), free.clone(), url.clone());
                    tests.spawn(async move {
                        let _turn = free.acquire().await;
                        let provider = Some(provider.as_str()).filter(|provider| !provider.is_empty());
                        let delay = library.test_proxy(&server, provider, url.as_deref()).await;
                        Message::Tested { server, shown, delay }
                    });
                }
                while let Some(tested) = tests.join_next().await {
                    if let Ok(message) = tested {
                        let _ = to.send(message).await;
                    }
                }
                let _ = to.send(Message::TestsEnded(group)).await;
            });
        Task::stream(tests)
    }

    /// Tests one server of a group again.
    fn test_server(&mut self, group: &str, server: &str) -> Task<Message> {
        let Some(library) = self.library.clone() else { return Task::none() };
        let Some(group) = self.model.groups.iter().find(|shown| shown.proxy.name == group) else {
            return Task::none();
        };
        let Some(member) = group.members.iter().find(|member| member.proxy.name == server) else {
            return Task::none();
        };
        if !self.model.waiting.insert(server.to_owned()) {
            return Task::none();
        }
        let (server, shown) = (server.to_owned(), end(member).name.clone());
        let provider = Some(member.proxy.provider.clone()).filter(|provider| !provider.is_empty());
        let url = group.test_url.clone();
        Task::future(async move {
            let delay = library.test_proxy(&server, provider.as_deref(), url.as_deref()).await;
            Message::Tested { server, shown, delay }
        })
    }

    /// Saves a setting of Proxy Groups. The typed ones keep what was typed.
    fn change_view(&mut self, library: &Noctur, change: ViewChange) {
        let lines = |lines| match lines {
            crate::model::Lines::Hidden => "hidden",
            crate::model::Lines::Single => "single",
            crate::model::Lines::Double => "double",
        };
        let number = |text: &str, most: u64| -> (String, Node) {
            let digits: String = text.chars().filter(char::is_ascii_digit).take(6).collect();
            match digits.parse::<u64>() {
                Ok(n) if n > most => (most.to_string(), Node::from(most as i64)),
                Ok(n) => (digits, Node::from(n as i64)),
                Err(_) => (digits, Node::null()),
            }
        };
        let fields = self.model.group_settings.get_or_insert_with(GroupFields::default);
        let mut patch = Map::new();
        match change {
            ViewChange::Columns(n) => {
                patch.set("proxyCols", n.map_or_else(|| "auto".to_owned(), |n| n.to_string()))
            }
            ViewChange::Order(order) => patch.set(
                "proxyDisplayOrder",
                match order {
                    crate::model::Order::Default => "default",
                    crate::model::Order::Delay => "delay",
                    crate::model::Order::Name => "name",
                },
            ),
            ViewChange::GroupLines(shown) => patch.set("groupDisplayLayout", lines(shown)),
            ViewChange::ServerLines(shown) => patch.set("proxyDisplayLayout", lines(shown)),
            ViewChange::CloseOnSwitch(on) => patch.set("autoCloseConnection", on),
            ViewChange::Expand(on) => patch.set("expandProxyGroups", on),
            ViewChange::Url(text) => {
                patch.set("delayTestUrl", text.trim());
                fields.url = text;
            }
            ViewChange::AtOnce(text) => {
                let (shown, value) = number(&text, 1000);
                patch.set("delayTestConcurrency", value);
                fields.at_once = shown;
            }
            ViewChange::Timeout(text) => {
                // No longer than Noctur waits for the core's answer, as in 1.5.
                let (shown, value) = number(&text, noctur_core::api::delay_test_limit(Some(i64::MAX)));
                patch.set("delayTestTimeout", value);
                fields.timeout = shown;
            }
        }
        if let Err(e) = library.change_app_settings(&patch) {
            self.complain(&e);
        }
    }

    // Connections and the log.

    fn take_connections(&mut self, list: noctur_core::api::Connections) -> Task<Message> {
        self.model.live.take(list, Instant::now());
        self.model.connections = self.model.live.active.len();
        let app = &self.model.app;
        if !app.get::<bool>("displayIcon").unwrap_or(true)
            && !app.get::<bool>("displayAppName").unwrap_or(true)
        {
            return Task::none();
        }
        // Each app is looked up once, away from the window; an empty entry stands for it meanwhile.
        let mut tasks = Vec::new();
        for entry in &self.model.live.active {
            let path = &entry.item.metadata.process_path;
            if path.is_empty() || self.model.apps.contains_key(path) {
                continue;
            }
            self.model.apps.insert(path.clone(), crate::apps::App::default());
            let path = path.clone();
            tasks.push(Task::future(async move {
                let looked = path.clone();
                let app = tokio::task::spawn_blocking(move || crate::apps::look_up(&looked))
                    .await
                    .unwrap_or_default();
                Message::AppFound(path, app)
            }));
        }
        Task::batch(tasks)
    }

    fn on_connections(&mut self, library: Arc<Noctur>, action: Action) -> Task<Message> {
        let seen = &mut self.model.seen;
        match action {
            Action::ConnectionsTab(closed) => {
                seen.closed = closed;
                seen.scrolled = 0.0;
            }
            Action::OpenProcess(process) => {
                seen.process = process;
                seen.filter.clear();
                seen.closed = false;
                seen.scrolled = 0.0;
            }
            Action::FilterConnections(text) => seen.filter = text,
            Action::ShowConnection(id) => {
                seen.copy_menu = None;
                let live = &self.model.live;
                seen.detail = id.and_then(|id| {
                    live.active
                        .iter()
                        .chain(&live.closed)
                        .find(|entry| entry.item.id == id)
                        .cloned()
                        .map(Box::new)
                });
            }
            Action::CloseConnection(id) => return self.close_connections(library, vec![id], false),
            Action::CloseShownConnections => {
                let ids = crate::page::shown_connections(&self.model)
                    .iter()
                    .map(|entry| entry.item.id.clone())
                    .collect();
                return self.close_connections(library, ids, true);
            }
            Action::PauseConnections => self.model.live.paused = !self.model.live.paused,
            Action::CopyText(row, text) => {
                seen.copy_menu = None;
                seen.copied = Some(row);
                let shown = Task::future(async move {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    Message::CopiedShown(row)
                });
                return Task::batch([iced::clipboard::write(text), shown]);
            }
            Action::CopyMenu(menu) => seen.copy_menu = menu,
            Action::ConnectionSettings(open) => {
                seen.settings = open.then(|| library.app_settings().connection_interval_ms().to_string());
            }
            Action::ConnectionInterval(text) => {
                // As in 1.5: anything that is not a number is the default, and less than 100 ms is 100.
                let digits: String = text.chars().filter(char::is_ascii_digit).take(6).collect();
                let interval = digits.parse::<i64>().unwrap_or(500).max(100);
                seen.settings = Some(digits);
                let mut patch = Map::new();
                patch.set("connectionInterval", interval);
                if let Err(e) = library.change_app_settings(&patch) {
                    self.complain(&e);
                }
            }
            Action::ColumnMenu(at) => seen.column_menu = at,
            Action::ToggleColumn(column) => {
                let mut shown = crate::page::table_columns(&self.model.app);
                if shown.contains(&column) {
                    shown.retain(|shown| *shown != column);
                } else {
                    shown.push(column);
                }
                let mut patch = Map::new();
                patch.set("connectionTableColumns", Node::Seq(shown.into_iter().map(Node::from).collect()));
                if let Err(e) = library.change_app_settings(&patch) {
                    self.complain(&e);
                }
            }
            Action::SortTable(column) => {
                // A new column sorts up; the same one again turns the order around.
                let app = &self.model.app;
                let same = app.get::<String>("connectionTableSortColumn").as_deref() == Some(column);
                let up =
                    !same || app.get::<String>("connectionTableSortDirection").as_deref() == Some("desc");
                let mut patch = Map::new();
                patch.set("connectionTableSortColumn", column);
                patch.set("connectionTableSortDirection", if up { "asc" } else { "desc" });
                if let Err(e) = library.change_app_settings(&patch) {
                    self.complain(&e);
                }
            }
            Action::ConnectionsScrolled(to) => seen.scrolled = to,
            Action::FilterLogs(text) => self.model.log_filter = text,
            Action::FollowLogs => {
                let follow = !self.model.logs.follow;
                self.model.logs.set_follow(follow);
            }
            Action::ClearLogs => self.model.logs.clear(),
            _ => {}
        }
        Task::none()
    }

    fn on_resource(&mut self, library: Arc<Noctur>, change: crate::model::ResourceChange) -> Task<Message> {
        use crate::model::ResourceChange as Do;
        use crate::resources::{Kind, Source};
        let saved: [String; 4] = std::array::from_fn(|at| crate::page::saved_link(&self.model, at));
        let saved_interval = crate::page::saved_interval(&self.model);
        let res = &mut self.model.resources;
        match change {
            Do::TypeGeo(at, text) => res.links[at] = text,
            Do::ConfirmGeo(at) => {
                // The four links together, as 1.5 writes them.
                let links: Map = (0..4)
                    .map(|i| {
                        let link = if i == at { res.links[i].trim().to_owned() } else { saved[i].clone() };
                        (crate::page::GEO_LINKS[i].0, Node::from(link))
                    })
                    .collect();
                return self
                    .work(Job::Setting, apply_core(library, nested(&["geox-url"], Node::from(links))));
            }
            Do::DatMode(dat) => {
                return self
                    .work(Job::Setting, apply_core(library, nested(&["geodata-mode"], Node::from(dat))));
            }
            Do::AutoUpdate(on) => {
                return self
                    .work(Job::Setting, apply_core(library, nested(&["geo-auto-update"], Node::from(on))));
            }
            Do::TypeInterval(text) => {
                res.interval = text.chars().filter(char::is_ascii_digit).take(5).collect()
            }
            Do::ConfirmInterval => {
                let Some(hours) = res.interval.parse::<i64>().ok().filter(|hours| *hours > 0) else {
                    res.interval = saved_interval;
                    return Task::none();
                };
                return self.work(
                    Job::Setting,
                    apply_core(library, nested(&["geo-update-interval"], Node::from(hours))),
                );
            }
            Do::UpdateGeo => {
                res.updating_geo = true;
                return Task::future(async move {
                    Message::GeoUpdated(library.api().update_geo_files().await.map_err(Error::from))
                });
            }
            Do::UpdateProvider(kind, name) => return self.update_provider(library, kind, name),
            Do::UpdateAll(kind) => {
                let names: Vec<String> = match kind {
                    Kind::Proxies => res.proxies.iter().map(|provider| provider.name.clone()).collect(),
                    Kind::Rules => res.rules.iter().map(|provider| provider.name.clone()).collect(),
                };
                let tasks: Vec<_> =
                    names.into_iter().map(|name| self.update_provider(library.clone(), kind, name)).collect();
                return Task::batch(tasks);
            }
            Do::View(kind, name) => {
                let provider = |name: &str| match kind {
                    Kind::Rules => res
                        .rules
                        .iter()
                        .find(|p| p.name == name)
                        .map(|p| (p.source.clone(), p.format.clone(), p.behavior.clone())),
                    Kind::Proxies => res
                        .proxies
                        .iter()
                        .find(|p| p.name == name)
                        .map(|p| (p.source.clone(), String::new(), String::new())),
                };
                let (source_kind, format, behavior) = provider(&name).unwrap_or_default();
                let t = self.model.t;
                let source = library.generated().and_then(|generated| {
                    let app = library.app_settings();
                    let current = library.profiles().current.unwrap_or_else(|| "default".into());
                    let work = library.paths().work(app.separate_work_folders().then_some(current.as_str()));
                    crate::resources::source(&generated.config, &work, kind, &name)
                });
                let mrs = format == "MrsRule";
                // A file of the profile's own can be changed; a downloaded one is replaced at its next update.
                let editable = source_kind == "File" && !mrs;
                let text_kind = if format == "TextRule" || mrs {
                    crate::editor::Kind::Text
                } else {
                    crate::editor::Kind::Yaml
                };
                let path = match &source {
                    Some(Source::File(path)) if editable => Some(path.clone()),
                    _ => None,
                };
                let mut view = crate::model::EditorView {
                    opened: crate::model::Opened::next(),
                    purpose: Purpose::Provider(path),
                    title: name,
                    document: Some(crate::editor::Document::new("", text_kind, true)),
                    note: None,
                    busy: false,
                    checked: None,
                    changes: None,
                    asking: false,
                };
                let unreadable = t.file_unreadable;
                let task = match source {
                    None => {
                        view.note = Some(unreadable.into());
                        Task::none()
                    }
                    Some(Source::Text(text)) => {
                        view.document = Some(crate::editor::Document::new(&text, text_kind, true));
                        Task::none()
                    }
                    Some(Source::File(path)) => {
                        view.document = None;
                        let (behavior, opened) = (behavior.to_lowercase(), view.opened);
                        Task::future(async move {
                            let read = if mrs {
                                library
                                    .read_binary_rules(&path, &behavior)
                                    .await
                                    .map_err(|e| format!("{unreadable}: {e}"))
                            } else {
                                library.provider_file(&path).map_err(|e| format!("{unreadable}: {e}"))
                            };
                            Message::EditorRead(opened, text_kind, read)
                        })
                    }
                };
                self.model.editor = Some(view);
                return task;
            }
        }
        Task::none()
    }

    fn on_draft(&mut self, library: Arc<Noctur>, change: crate::model::DraftChange) -> Task<Message> {
        use crate::drafts::{Field, Save, Sheet, patch};
        use crate::model::DraftChange as Do;

        let Some(draft) = self.model.draft.as_mut() else { return Task::none() };
        match change {
            Do::KeepEditing => self.model.leaving = None,
            Do::Discard => {
                draft.changed = false;
                if let Some(page) = self.model.leaving.take() {
                    return self.act(Action::Go(page));
                }
            }
            Do::Flag(key, on) => draft.set(key, Field::Flag(on)),
            Do::Text(key, text) => draft.set(key, Field::Text(text)),
            Do::Item { key, at, second, text } => draft.edit_item(key, at, second, text),
            Do::Remove(key, at) => draft.remove_item(key, at),
            Do::FocusNew(key) => return operation::focus(crate::page::new_field(key)),
            Do::AddDefaultBypass => {
                let mut list = noctur_core::sysproxy::default_bypass();
                for item in draft.list("bypass") {
                    if !list.contains(item) {
                        list.push(item.clone());
                    }
                }
                draft.set("bypass", Field::List(list));
            }
            Do::Save => {
                if crate::drafts::problems(draft) {
                    return Task::none();
                }
                draft.changed = false;
                let sheet = draft.sheet;
                return match patch(draft) {
                    Save::App(patch) => {
                        if let Err(e) = library.change_app_settings(&patch) {
                            self.complain(&e);
                            return Task::none();
                        }
                        if sheet == Sheet::SysProxy {
                            return self
                                .work(Job::Setting, async move { library.refresh_system_proxy().await });
                        }
                        Task::none()
                    }
                    Save::Core(patch) => self.work(Job::Setting, apply_core(library, patch)),
                };
            }
            Do::SysProxyOn(on) => {
                // At once, with what the page holds, as 1.5 does.
                draft.set("enable", Field::Flag(on));
                draft.changed = false;
                let Save::App(patch) = patch(draft) else { return Task::none() };
                if let Err(e) = library.change_app_settings(&patch) {
                    self.complain(&e);
                    return Task::none();
                }
                return self.work(Job::Setting, async move { library.refresh_system_proxy().await });
            }
            Do::ControlTun(on) => {
                // Either way the TUN stays as it is: on or off, it is the connection's switch. Only whose
                // TUN settings apply changes, Noctur's or the profile's. 1.5 switches the TUN off here.
                return self.work(Job::Setting, async move { library.take_over("controlTun", on).await });
            }
            Do::TunSetsDns(on) => {
                let mut patch = Map::new();
                patch.set("autoSetDNSMode", if on { "exec" } else { "none" });
                if let Err(e) = library.change_app_settings(&patch) {
                    self.complain(&e);
                    return Task::none();
                }
                return self.work(Job::Setting, apply_core(library, Map::new()));
            }
            Do::OpenText(key) => {
                let t = self.model.t;
                let (purpose, title, text, kind) = if key == "bypass" {
                    let mut shown = Map::new();
                    shown.set(
                        "bypass",
                        Node::Seq(
                            draft.list("bypass").iter().map(|item| Node::from(item.as_str())).collect(),
                        ),
                    );
                    (Purpose::Bypass, t.edit_bypass, shown.to_yaml(), crate::editor::Kind::Yaml)
                } else {
                    (Purpose::Pac, t.edit_pac, draft.text(key).to_owned(), crate::editor::Kind::Script)
                };
                self.model.editor = Some(crate::model::EditorView {
                    opened: crate::model::Opened::next(),
                    purpose,
                    title: title.into(),
                    document: Some(crate::editor::Document::new(&text, kind, false)),
                    note: None,
                    busy: false,
                    checked: None,
                    changes: None,
                    asking: false,
                });
            }
        }
        Task::none()
    }

    fn on_editor(&mut self, library: Arc<Noctur>, change: crate::model::EditorChange) -> Task<Message> {
        use crate::model::EditorChange as Do;
        let _ = &library;
        let Some(view) = self.model.editor.as_mut() else { return Task::none() };
        match change {
            Do::Act(crate::model::EditorAction(action)) => {
                if let Some(document) = view.document.as_mut() {
                    document.perform(action);
                }
            }
            Do::Undo => {
                if let Some(document) = view.document.as_mut() {
                    document.undo();
                }
            }
            Do::Redo => {
                if let Some(document) = view.document.as_mut() {
                    document.redo();
                }
            }
            Do::InChanges(crate::model::EditorAction(action)) => {
                if !action.is_edit()
                    && let Some((content, _)) = view.changes.as_mut()
                {
                    content.perform(action);
                }
            }
            Do::ShowChanges(on) => {
                view.changes = None;
                if on && let Some(document) = &view.document {
                    let text = document.text();
                    let changes = crate::editor::changes(&document.original, &text);
                    let marks: Vec<crate::editor::Change> =
                        changes.iter().map(|(change, _)| *change).collect();
                    let shown: Vec<String> = changes
                        .iter()
                        .map(|(change, line)| {
                            let sign = match change {
                                crate::editor::Change::Same => ' ',
                                crate::editor::Change::Removed => '-',
                                crate::editor::Change::Added => '+',
                            };
                            format!("{sign} {line}")
                        })
                        .collect();
                    view.changes = Some((
                        iced::widget::text_editor::Content::with_text(&shown.join("\n")),
                        Arc::new(marks),
                    ));
                }
            }
            Do::GoTo(line) => {
                view.changes = None;
                if let Some(document) = view.document.as_mut() {
                    document.go_to(line);
                }
                return operation::focus(crate::page::EDITOR);
            }
            Do::Close => {
                let changed =
                    view.document.as_ref().is_some_and(|document| !document.read_only && document.changed());
                if changed {
                    view.asking = true;
                } else {
                    self.model.editor = None;
                }
            }
            Do::Discard => self.model.editor = None,
            Do::KeepEditing => view.asking = false,
            Do::Save => {
                let Some(document) = view.document.as_mut() else { return Task::none() };
                if document.read_only || view.busy {
                    return Task::none();
                }
                let text = document.text();
                match view.purpose.clone() {
                    Purpose::Pac => {
                        if let Some(draft) = self.model.draft.as_mut() {
                            draft.set("pacScript", crate::drafts::Field::Text(text));
                        }
                        self.model.editor = None;
                    }
                    Purpose::Bypass => {
                        let list = noctur_core::yaml::parse_map(&text).ok().and_then(|map| {
                            map.get("bypass").and_then(Node::as_seq).map(|items| {
                                items
                                    .iter()
                                    .filter_map(|item| item.as_scalar().map(|s| s.text.clone()))
                                    .collect::<Vec<_>>()
                            })
                        });
                        match list {
                            Some(list) => {
                                if let Some(draft) = self.model.draft.as_mut() {
                                    draft.set("bypass", crate::drafts::Field::List(list));
                                }
                                self.model.editor = None;
                            }
                            None => {
                                document.problems = vec![crate::editor::Problem {
                                    line: 1,
                                    message: self.model.t.yaml_format_error.into(),
                                }];
                            }
                        }
                    }
                    Purpose::ProfileFile(_) | Purpose::Provider(_) => {
                        // A YAML file is checked against mihomo's schema first; Save again saves it anyway.
                        if document.kind == crate::editor::Kind::Yaml
                            && view.checked.as_deref() != Some(text.as_str())
                        {
                            view.busy = true;
                            let (t, opened) = (self.model.t, view.opened);
                            return Task::future(async move {
                                let checked = text.clone();
                                let problems =
                                    tokio::task::spawn_blocking(move || crate::schema::check(&checked, t))
                                        .await
                                        .unwrap_or_default();
                                Message::EditorChecked(opened, text, problems)
                            });
                        }
                        return self.write_editor(text);
                    }
                }
            }
        }
        Task::none()
    }

    fn on_rules(&mut self, library: Arc<Noctur>, change: RuleChange) -> Task<Message> {
        use crate::rule_list::{add, compose, load, rule_type, save};
        let t = self.model.t;
        let Some(editor) = self.model.rule_editor.as_mut() else { return Task::none() };
        // A step of the list that Undo takes back.
        let keep = |editor: &mut crate::model::RuleEditor| {
            editor.undo.push(editor.items.clone());
            if editor.undo.len() > 200 {
                editor.undo.remove(0);
            }
            editor.redo.clear();
        };
        match change {
            RuleChange::Kind(kind) => {
                editor.kind = kind;
                editor.open = None;
                if !rule_type(kind).options {
                    editor.no_resolve = false;
                    editor.src = false;
                }
            }
            RuleChange::Payload(text) => editor.payload = text,
            RuleChange::Target(text) => {
                // A name from the list closes it; typing keeps it open.
                if editor.targets.contains(&text) && editor.open == Some(Pick::Target) {
                    editor.open = None;
                }
                editor.target = text;
            }
            RuleChange::NoResolve(on) => editor.no_resolve = on,
            RuleChange::Src(on) => editor.src = on,
            RuleChange::Add(first) => {
                if let Some(rule) =
                    compose(editor.kind, &editor.payload, &editor.target, editor.no_resolve, editor.src)
                    && !editor.target.trim().is_empty()
                {
                    keep(editor);
                    add(&mut editor.items, rule, first);
                    editor.payload.clear();
                    editor.search.clear();
                    let to = if first { 0.0 } else { f32::MAX };
                    editor.scrolled = if first { 0.0 } else { editor.scrolled };
                    return operation::scroll_to(
                        crate::page::RULE_LIST,
                        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: to },
                    );
                }
            }
            RuleChange::Toggle(at) => {
                if at < editor.items.len() {
                    keep(editor);
                    editor.items[at].deleted = !editor.items[at].deleted;
                }
            }
            RuleChange::Undo => {
                if let Some(document) = editor.yaml.as_mut() {
                    document.undo();
                } else if let Some(items) = editor.undo.pop() {
                    editor.redo.push(std::mem::replace(&mut editor.items, items));
                }
            }
            RuleChange::Redo => {
                if let Some(document) = editor.yaml.as_mut() {
                    document.redo();
                } else if let Some(items) = editor.redo.pop() {
                    editor.undo.push(std::mem::replace(&mut editor.items, items));
                }
            }
            RuleChange::Search(text) => {
                editor.search = text;
                editor.scrolled = 0.0;
            }
            RuleChange::Scrolled(y) => editor.scrolled = y,
            RuleChange::Open(pick) => editor.open = pick,
            RuleChange::Instructions => editor.instructions = !editor.instructions,
            RuleChange::GoTo(line) => {
                if let Some(document) = editor.yaml.as_mut() {
                    document.go_to(line);
                }
                return operation::focus(crate::page::EDITOR);
            }
            RuleChange::InYaml(crate::model::EditorAction(action)) => {
                if let Some(document) = editor.yaml.as_mut() {
                    document.perform(action);
                }
            }
            RuleChange::Yaml => match editor.yaml.take() {
                None => {
                    let text =
                        if editor.load_error.is_some() { editor.raw.clone() } else { save(&editor.items) };
                    editor.yaml = Some(crate::editor::Document::new(&text, crate::editor::Kind::Yaml, false));
                }
                Some(mut document) => {
                    let text = document.text();
                    match noctur_core::yaml::parse_map(&text) {
                        Ok(changes) if editor.load_error.is_none() || !editor.profile.is_empty() => {
                            editor.items = load(&editor.profile, &changes);
                            editor.raw = text;
                            editor.load_error = None;
                            editor.undo.clear();
                            editor.redo.clear();
                        }
                        Ok(_) => editor.yaml = Some(document),
                        Err(e) => {
                            let line = crate::schema::broken(&text).map_or(1, |problem| problem.line);
                            document.problems = vec![crate::editor::Problem {
                                line,
                                message: t.with_reason(t.invalid_yaml, &e.to_string()),
                            }];
                            editor.yaml = Some(document);
                        }
                    }
                }
            },
            RuleChange::Save => {
                if editor.busy || (editor.load_error.is_some() && editor.yaml.is_none()) {
                    return Task::none();
                }
                let text = match editor.yaml.as_mut() {
                    Some(document) => {
                        let text = document.text();
                        if let Some(problem) = crate::schema::broken(&text) {
                            document.problems = vec![problem];
                            return Task::none();
                        }
                        text
                    }
                    None => save(&editor.items),
                };
                editor.busy = true;
                let (id, opened) = (editor.id.clone(), editor.opened);
                return Task::future(async move {
                    Message::RulesSaved(opened, library.set_rule_changes(&id, &text).await)
                });
            }
            RuleChange::Close if editor.changed() => editor.asking = true,
            RuleChange::Close | RuleChange::Discard => self.model.rule_editor = None,
            RuleChange::KeepEditing => editor.asking = false,
        }
        Task::none()
    }

    /// Saves the editor's text where it belongs; the core checks a profile in use.
    fn write_editor(&mut self, text: String) -> Task<Message> {
        let (Some(library), Some(view)) = (self.library.clone(), self.model.editor.as_mut()) else {
            return Task::none();
        };
        view.busy = true;
        let opened = view.opened;
        match view.purpose.clone() {
            Purpose::ProfileFile(id) => Task::future(async move {
                Message::EditorSaved(opened, library.set_profile_text(&id, &text).await)
            }),
            Purpose::Provider(Some(path)) => {
                Task::future(
                    async move { Message::EditorSaved(opened, library.set_provider_file(&path, &text)) },
                )
            }
            _ => {
                view.busy = false;
                Task::none()
            }
        }
    }

    fn update_provider(
        &mut self,
        library: Arc<Noctur>,
        kind: crate::resources::Kind,
        name: String,
    ) -> Task<Message> {
        if !self.model.resources.updating.insert((kind, name.clone())) {
            return Task::none();
        }
        Task::future(async move {
            let api = library.api();
            let result = match kind {
                crate::resources::Kind::Proxies => api.update_proxy_provider(&name).await,
                crate::resources::Kind::Rules => api.update_rule_provider(&name).await,
            };
            Message::ProviderUpdated { kind, name, result: result.map_err(Error::from) }
        })
    }

    /// Closes open connections through the core, and forgets closed ones.
    /// Closes the connections `ids`; `shown` when they are all the list shows (the button above it).
    fn close_connections(&mut self, library: Arc<Noctur>, ids: Vec<String>, shown: bool) -> Task<Message> {
        if self.model.seen.closed {
            for id in &ids {
                self.model.live.forget_closed(id);
            }
            return Task::none();
        }
        // The whole list with nothing filtered out: all of them at once, as 1.5 does.
        let everything = shown
            && self.model.seen.filter.is_empty()
            && (self.model.seen.process.is_none() || crate::page::classic(&self.model.app));
        self.work(Job::Setting, async move {
            if everything {
                return library.api().close_all_connections().await.map_err(Error::from);
            }
            for id in ids {
                library.api().close_connection(&id).await.map_err(Error::from)?;
            }
            Ok(())
        })
    }

    // Traffic, addresses, pictures.

    fn take_traffic(&mut self, traffic: Traffic) {
        self.model.traffic = traffic;
        self.model.speeds.push(Speed { down: traffic.down, up: traffic.up });
        if self.model.speeds.len() > graph::LENGTH {
            self.model.speeds.remove(0);
        }
        self.model.newest_speed = Some(Instant::now());
    }

    fn tile(&mut self, side: Side) -> (&mut Lookup, &mut crate::model::AddressTile) {
        match side {
            Side::Direct => (&mut self.direct, &mut self.model.direct),
            Side::Proxied => (&mut self.proxied, &mut self.model.proxied),
        }
    }

    /// A check a second from now, when a new route has had time to come up.
    fn check_soon(&self) -> Task<Message> {
        Task::future(async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            Message::CheckAddresses
        })
    }

    fn check(&mut self, side: Side, forced: bool) -> Task<Message> {
        let Some(library) = self.library.clone() else { return Task::none() };
        if self.model.addresses_allowed != Some(true) {
            return Task::none();
        }
        let server = match side {
            // In global mode the core sends this lookup through the server too.
            Side::Direct if self.model.mode == Mode::Global => return Task::none(),
            Side::Direct => String::new(),
            Side::Proxied => {
                let server = self.model.server().map(|server| server.name.clone());
                match server.filter(|_| self.model.live()) {
                    Some(server) => server,
                    None => return Task::none(),
                }
            }
        };
        let known = || library.last_proxy_ip(&server).map(|seen| (seen.info, seen.at));
        let known = if side == Side::Proxied { known() } else { None };
        let now = now();
        let (lookup, tile) = self.tile(side);
        lookup.turn_to(tile, &server, known);
        let questions = lookup.check(side, tile, now, forced);
        let mut tasks = Vec::new();
        if questions.address {
            let (library, server) = (library.clone(), server.clone());
            tasks.push(Task::future(async move {
                let info = match side {
                    Side::Direct => library.your_ip().await,
                    Side::Proxied => library.proxy_ip(&server).await,
                };
                Message::Address { side, server, info }
            }));
        }
        if questions.ipv6 {
            tasks.push(ask_ipv6(library, side, server));
        }
        Task::batch(tasks)
    }

    fn take_address(&mut self, side: Side, server: &str, info: Option<AddressInfo>) -> Task<Message> {
        let now = now();
        let (lookup, tile) = self.tile(side);
        let ask = lookup.answer(side, tile, server, info, now);
        if ask && let Some(library) = self.library.clone() {
            return ask_ipv6(library, side, server.to_owned());
        }
        // The server may have changed while this was asked.
        if side == Side::Proxied && self.model.server().is_some_and(|now| now.name != server) {
            return self.check(side, false);
        }
        Task::none()
    }

    /// Gets the pictures that are shown and not known yet.
    fn pictures(&mut self) -> Task<Message> {
        let Some(library) = &self.library else { return Task::none() };
        let folder = library.paths().data().join("pictures");
        let generated = library.generated();
        let port = generated.as_ref().and_then(|generated| generated.open_mixed_port());
        // The TUN takes every request, so with it the direct way tells nobody the user's address.
        let tun = generated.is_some_and(|generated| generated.tun());
        // The groups are those of the profile in use.
        let by_proxy = !tun && self.model.profile.as_ref().is_some_and(|profile| profile.use_proxy);
        let icons = self.model.groups.iter().map(|group| (&group.proxy.icon, pictures::ICON, by_proxy));
        let logo =
            self.model.profiles.iter().filter_map(|profile| {
                Some((profile.logo.as_ref()?, pictures::LOGO, !tun && profile.use_proxy))
            });
        let mut tasks = Vec::new();
        for (link, size, by_proxy) in icons.chain(logo).filter(|(link, ..)| !link.is_empty()) {
            if self.wanted_pictures.insert(link.clone()) {
                let (link, folder, ways) = (link.clone(), folder.clone(), pictures::ways(port, by_proxy));
                tasks.push(Task::future(async move {
                    let picture = pictures::load(link.clone(), size, folder, &ways).await;
                    Message::Picture(link, picture)
                }));
            }
        }
        Task::batch(tasks)
    }
}

fn ask_ipv6(library: Arc<Noctur>, side: Side, server: String) -> Task<Message> {
    Task::future(async move {
        let ipv6 = library.ipv6(side == Side::Proxied).await;
        Message::Ipv6 { side, server, ipv6 }
    })
}

/// Control-C in a terminal, and the system's request to end, quit as the window's button does.
fn stop_signals() -> Task<Message> {
    #[cfg(unix)]
    let stopped = async {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut terminated) = signal(SignalKind::terminate()) else { return std::future::pending().await };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminated.recv() => {}
        }
    };
    #[cfg(not(unix))]
    let stopped = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    Task::future(async move {
        stopped.await;
        Message::User(Action::Quit)
    })
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// A patch that sets one value at a path of keys, such as ["profile", "store-selected"].
fn nested(path: &[&str], value: Node) -> Map {
    let mut value = value;
    for key in path.iter().skip(1).rev() {
        let mut inner = Map::new();
        inner.set(*key, value);
        value = Node::Map(inner);
    }
    let mut patch = Map::new();
    patch.set(path[0], value);
    patch
}

/// Saves core settings and has the running core take them, as 1.5 does with a reload.
async fn apply_core(library: Arc<Noctur>, patch: Map) -> Result<(), Error> {
    library.change_core_settings(&patch).await?;
    if library.core_is_running() { library.reload_config().await } else { Ok(()) }
}

/// The link that opens the web panel `ui_url` names, logged in to the controller at `address`. The values
/// in the query are encoded, so a secret with `&`, `#` or `%` arrives whole.
fn panel_link(address: &str, secret: &str, ui_url: &str) -> String {
    use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
    // All but the characters a URL never needs to encode.
    const VALUE: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');
    let (host, port) = address.rsplit_once(':').unwrap_or((address, ""));
    // A controller that listens at every address of the computer is opened at the computer itself.
    let everywhere = host.is_empty()
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_unspecified());
    let host = if everywhere { "127.0.0.1" } else { host };
    let start =
        if ["zashboard", "metacubexd"].iter().any(|name| ui_url.contains(name)) { "#/setup" } else { "" };
    let [name, number, secret] = [host, port, secret].map(|value| utf8_percent_encode(value, VALUE));
    format!("http://{host}:{port}/ui/{start}?hostname={name}&port={number}&secret={secret}")
}

/// Saves core settings that mihomo reads only when it starts, and restarts it.
async fn restart_with(library: Arc<Noctur>, patch: Map) -> Result<(), Error> {
    library.change_core_settings(&patch).await?;
    if library.core_is_running() { library.restart_core().await } else { Ok(()) }
}

/// The rule changes editor for a profile, with what could be read of the profile and its changes.
fn rule_editor(library: &Noctur, id: String) -> crate::model::RuleEditor {
    use noctur_core::yaml::{Map, parse_map};
    let mut load_error = None;
    let profile = match library
        .profile_text(&id)
        .map_err(|e| e.to_string())
        .and_then(|text| parse_map(&text).map_err(|e| e.to_string()))
    {
        Ok(profile) => profile,
        Err(why) => {
            load_error = Some(why);
            Map::new()
        }
    };
    let raw = library.rule_changes(&id).unwrap_or_default();
    let changes = if raw.trim().is_empty() {
        Map::new()
    } else {
        parse_map(&raw).unwrap_or_else(|e| {
            load_error.get_or_insert(e.to_string());
            Map::new()
        })
    };
    let rules = crate::rule_list::profile_rules(&profile);
    crate::model::RuleEditor {
        opened: crate::model::Opened::next(),
        id,
        items: crate::rule_list::load(&rules, &changes),
        profile: rules,
        targets: crate::rule_list::targets(&profile),
        kind: "DOMAIN",
        payload: String::new(),
        target: "DIRECT".into(),
        no_resolve: false,
        src: false,
        search: String::new(),
        scrolled: 0.0,
        open: None,
        instructions: false,
        yaml: None,
        load_error,
        raw,
        busy: false,
        undo: Vec::new(),
        redo: Vec::new(),
        asking: false,
    }
}

fn read_rules(library: Arc<Noctur>) -> Task<Message> {
    Task::future(async move { Message::RulesRead(library.api().rules().await.map_err(Error::from)) })
}

/// The providers in 1.5's order: files, then inline ones, then downloaded ones. A proxy provider of the
/// profile's own servers is left out.
fn read_providers(library: Arc<Noctur>) -> Task<Message> {
    use crate::resources::source_order;
    Task::future(async move {
        let api = library.api();
        let read = async {
            let mut proxies: Vec<_> = api
                .proxy_providers()
                .await?
                .into_values()
                .filter(|provider| provider.source != "Compatible")
                .collect();
            proxies
                .sort_by(|a, b| (source_order(&a.source), &a.name).cmp(&(source_order(&b.source), &b.name)));
            let mut rules: Vec<_> = api.rule_providers().await?.into_values().collect();
            rules.sort_by(|a, b| (source_order(&a.source), &a.name).cmp(&(source_order(&b.source), &b.name)));
            Ok((proxies, rules))
        };
        Message::ProvidersRead(read.await.map_err(|e: noctur_core::api::ApiError| Error::from(e)))
    })
}

/// A new secret for the external controller: 32 letters and digits, as 1.5 makes them. None when the system
/// gives no random bytes.
fn random_secret() -> Option<String> {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| SIGNS[usize::from(*b) % SIGNS.len()] as char).collect())
}

/// Whether the external controller gets a secret by itself when `address` is saved: other devices could reach it
/// and it has none.
fn needs_secret(address: &str, secret: &str) -> bool {
    !address.is_empty() && secret.is_empty() && !noctur_core::config::is_local_address(address)
}

/// Whether a click on the tray icon hides the open window. On macOS the menu bar icon's other click shows
/// and hides it. On Windows a click only shows it and brings it forward, as Windows's tray icons do: a
/// double click is two clicks there, which would open the window and close it at once.
fn icon_click_hides(open: bool, windows: bool) -> bool {
    open && !windows
}

#[cfg(test)]
mod tests {
    // Guards against a double click on Windows's tray icon opening the window and closing it at once: two
    // clicks in a row leave it open; on macOS the second click hides it.
    #[test]
    fn two_clicks_on_the_tray_icon_leave_the_window_open_on_windows() {
        let after = |windows: bool| (0..2).fold(false, |open, _| !super::icon_click_hides(open, windows));
        assert!(after(true));
        assert!(!after(false));
    }

    use super::*;

    // Guards against a secret with `&`, `#` or `%` reaching the web panel cut or changed, so that its login
    // failed.
    #[test]
    fn the_panel_gets_the_secret_whole() {
        let link = panel_link(":9090", "a&b#c%d e", "https://example.com/zashboard/dist.zip");
        assert_eq!(
            link,
            "http://127.0.0.1:9090/ui/#/setup?hostname=127.0.0.1&port=9090&secret=a%26b%23c%25d%20e"
        );
    }

    // Guards against a controller that every device on the network can use without a password, and against one
    // that asks for a password on a personal computer or after the user has chosen their own.
    #[test]
    fn a_controller_open_to_the_network_gets_a_secret() {
        for open in [":9090", "0.0.0.0:9090", "[::]:9090", "192.168.1.5:9090"] {
            assert!(needs_secret(open, ""), "{open}");
            assert!(!needs_secret(open, "own"), "{open}");
        }
        for closed in ["", "127.0.0.1:9090", "[::1]:9090", "localhost:9090"] {
            assert!(!needs_secret(closed, ""), "{closed}");
        }
    }

    // Guards against a panel opened at `0.0.0.0`, which is where the controller listens and no address a
    // browser on Windows can open.
    #[test]
    fn a_controller_open_to_the_network_is_opened_on_this_computer() {
        let here = panel_link(":9090", "", "");
        assert_eq!(panel_link("0.0.0.0:9090", "", ""), here);
        assert_eq!(panel_link("[::]:9090", "", ""), here);
        assert_eq!(
            panel_link("[::1]:9090", "", ""),
            "http://[::1]:9090/ui/?hostname=%5B%3A%3A1%5D&port=9090&secret="
        );
    }

    // Guards against a core setting under another key, such as `store-selected` at the top in place of
    // under `profile`, where mihomo ignores it.
    #[test]
    fn a_nested_setting_lands_under_its_parent() {
        let patch = nested(&["profile", "store-selected"], Node::from(true));
        assert_eq!(patch.map("profile").and_then(|profile| profile.bool("store-selected")), Some(true));
        assert!(patch.get("store-selected").is_none());
        assert_eq!(nested(&["allow-lan"], Node::from(false)).bool("allow-lan"), Some(false));
    }
}
