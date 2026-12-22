//! The system's menus, made from the plain data of menus.rs: the menu bar item (the tray on Windows) and, on
//! macOS, the app's own menu. A menu is made anew only when what stands in it has changed.

use std::collections::HashMap;

use tray_icon::menu::{
    AboutMetadata, CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::menus::{Entry, Standard};
use crate::model::Action;
use crate::system::{self, Told};

#[derive(Default)]
pub struct MenuBar {
    item: Option<TrayIcon>,
    entries: Vec<Entry>,
    connected: bool,
    /// What each item does, by the id it has in the system's menu.
    actions: HashMap<String, Action>,
    /// The same for the menu before this one: a click on it can arrive after the change.
    before: HashMap<String, Action>,
    app: Option<AppMenu>,
    /// Counts the menus made, so that no two items ever have the same id.
    made: u32,
}

struct AppMenu {
    /// The system shows it as long as this exists.
    _menu: Menu,
    entries: Vec<Entry>,
    actions: HashMap<String, Action>,
}

/// The GPL asks a changed version to name what it comes from. Settings, About, Open-Source Attributions
/// says the same at more length; ATTRIBUTIONS.md has the full list.
const CREDITS: &str = "Noctur is free software under GPL-3.0. It is a rewrite in Rust of Noctur 1.5, which was \
    based on mihomo by MetaCubeX, Mihomo Party by pompurin404, Sparkle by xishang0128 and Koala Clash by \
    coolcoala. The full list with licences is in ATTRIBUTIONS.md in Noctur's source.";

impl MenuBar {
    /// Sends clicks on the items and on the icon to the app. Once, at the start.
    pub fn listen() {
        let chosen = |event: MenuEvent| system::tell(Told::Chosen(event.id.0));
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(chosen)));
        TrayIconEvent::set_event_handler(Some(|event| {
            // The other button opens the menu.
            let toggles = if cfg!(target_os = "macos") { MouseButton::Right } else { MouseButton::Left };
            if let TrayIconEvent::Click { button, button_state: MouseButtonState::Up, .. } = event
                && button == toggles
            {
                system::tell(Told::IconClicked);
            }
        }));
    }

    pub fn action(&self, id: &str) -> Option<Action> {
        let app = self.app.as_ref().map(|app| &app.actions);
        [Some(&self.actions), Some(&self.before), app]
            .into_iter()
            .flatten()
            .find_map(|known| known.get(id))
            .cloned()
    }

    fn builder(&mut self) -> Builder {
        self.made += 1;
        Builder { menu: self.made, actions: HashMap::new() }
    }

    /// Shows the icon with this menu, or takes it away for None.
    pub fn show(&mut self, entries: Option<Vec<Entry>>, connected: bool) {
        let Some(entries) = entries else {
            *self = MenuBar { app: self.app.take(), made: self.made, ..MenuBar::default() };
            return;
        };
        if self.item.is_none() || self.entries != entries {
            let menu = Menu::new();
            let mut builder = self.builder();
            let items = builder.items(&entries);
            items.iter().for_each(|item| drop(menu.append(item.as_ref())));
            add_notes(&menu, &entries);
            match &self.item {
                Some(item) => item.set_menu(Some(Box::new(menu))),
                None => {
                    let mut item = TrayIconBuilder::new()
                        .with_tooltip("Noctur")
                        .with_menu(Box::new(menu))
                        .with_menu_on_left_click(!cfg!(windows))
                        .with_menu_on_right_click(cfg!(windows));
                    if let Some(icon) = icon(connected) {
                        #[cfg(target_os = "macos")]
                        let with_icon = item.with_icon_templated(icon);
                        #[cfg(not(target_os = "macos"))]
                        let with_icon = item.with_icon(icon);
                        item = with_icon;
                    }
                    self.item = item.build().ok();
                    self.connected = connected;
                }
            }
            self.entries = entries;
            self.before = std::mem::replace(&mut self.actions, builder.actions);
        }
        if self.connected != connected
            && let Some(item) = &self.item
        {
            // On macOS the system colours it like the other icons in the menu bar.
            #[cfg(target_os = "macos")]
            let _ = item.set_icon_templated(icon(connected));
            #[cfg(not(target_os = "macos"))]
            let _ = item.set_icon(icon(connected));
            self.connected = connected;
        }
    }

    /// Sets the app's menu at the top of the screen, which only macOS has.
    pub fn show_app_menu(&mut self, entries: Vec<Entry>) {
        if self.app.as_ref().is_some_and(|app| app.entries == entries) {
            return;
        }
        let menu = Menu::new();
        let mut builder = self.builder();
        let items = builder.items(&entries);
        items.iter().for_each(|item| drop(menu.append(item.as_ref())));
        #[cfg(target_os = "macos")]
        menu.init_for_nsapp();
        self.app = Some(AppMenu { _menu: menu, entries, actions: builder.actions });
    }
}

/// Windows and Linux show 1.5's coloured icons, Windows at the size the screen's scaling asks for. A Linux
/// desktop scales the icon itself.
#[cfg(not(target_os = "macos"))]
fn icon(connected: bool) -> Option<Icon> {
    let file: &[u8] = if connected {
        include_bytes!("../assets/images/tray-on.ico")
    } else {
        include_bytes!("../assets/images/tray-off.ico")
    };
    #[cfg(windows)]
    let size = crate::windows::tray_icon_size();
    #[cfg(target_os = "linux")]
    let size = 48;
    let picture = image::load_from_memory(file).ok()?;
    let picture = picture.resize_exact(size, size, image::imageops::FilterType::Lanczos3).into_rgba8();
    Icon::from_rgba(picture.to_vec(), size, size).ok()
}

#[cfg(target_os = "macos")]
fn icon(connected: bool) -> Option<Icon> {
    let file: &[u8] = if connected {
        include_bytes!("../assets/images/bar-on.png")
    } else {
        include_bytes!("../assets/images/bar-off.png")
    };
    let picture = image::load_from_memory(file).ok()?.into_rgba8();
    // `tray-icon` draws an icon 22 pt high. With clear space above and below it the mark is 18 pt, the size of
    // the system's own.
    let room = picture.height() * 22 / 18;
    let mut higher = image::RgbaImage::new(picture.width(), room);
    let above = i64::from((room - picture.height()) / 2);
    image::imageops::overlay(&mut higher, &picture, 0, above);
    Icon::from_rgba(higher.to_vec(), higher.width(), higher.height()).ok()
}

struct Builder {
    menu: u32,
    actions: HashMap<String, Action>,
}

impl Builder {
    fn id(&mut self, action: &Action) -> String {
        let id = format!("{}-{}", self.menu, self.actions.len());
        self.actions.insert(id.clone(), action.clone());
        id
    }

    fn items(&mut self, entries: &[Entry]) -> Vec<Box<dyn IsMenuItem>> {
        entries.iter().map(|entry| self.item(entry)).collect()
    }

    fn item(&mut self, entry: &Entry) -> Box<dyn IsMenuItem> {
        match entry {
            Entry::Item { text, key, enabled, action } => {
                let key = key.and_then(|key| key.parse().ok());
                Box::new(MenuItem::with_id(self.id(action), plain(text), *enabled, key))
            }
            Entry::Choice { text, chosen, enabled, action, .. } => {
                Box::new(CheckMenuItem::with_id(self.id(action), plain(text), *enabled, *chosen, None))
            }
            Entry::Menu { text, entries, .. } => {
                let menu = Submenu::new(plain(text), true);
                self.items(entries).iter().for_each(|item| drop(menu.append(item.as_ref())));
                Box::new(menu)
            }
            Entry::Line => Box::new(PredefinedMenuItem::separator()),
            Entry::System(what, text) => Box::new(standard(*what, text)),
        }
    }
}

/// `muda` takes a single "&" for the mark of a shortcut letter.
fn plain(text: &str) -> String {
    text.replace('&', "&&")
}

fn standard(what: Standard, text: &str) -> PredefinedMenuItem {
    let text = Some(text);
    match what {
        Standard::About => {
            let about = AboutMetadata {
                name: Some("Noctur".into()),
                version: Some(env!("CARGO_PKG_VERSION").into()),
                credits: Some(CREDITS.into()),
                ..Default::default()
            };
            PredefinedMenuItem::about(text, Some(about))
        }
        Standard::Hide => PredefinedMenuItem::hide(text),
        Standard::HideOthers => PredefinedMenuItem::hide_others(text),
        Standard::ShowAll => PredefinedMenuItem::show_all(text),
        Standard::Cut => PredefinedMenuItem::cut(text),
        Standard::Copy => PredefinedMenuItem::copy(text),
        Standard::Paste => PredefinedMenuItem::paste(text),
        Standard::SelectAll => PredefinedMenuItem::select_all(text),
        Standard::Minimize => PredefinedMenuItem::minimize(text),
        Standard::Close => PredefinedMenuItem::close_window(text),
        Standard::ToFront => PredefinedMenuItem::bring_all_to_front(text),
    }
}

/// Writes the second lines. `muda` has none.
#[cfg(target_os = "macos")]
fn add_notes(menu: &Menu, entries: &[Entry]) {
    use tray_icon::menu::ContextMenu;
    let notes = entries.iter().map(notes_of).collect::<Vec<_>>();
    crate::mac::write_second_lines(menu.ns_menu(), &notes);
}

#[cfg(not(target_os = "macos"))]
fn add_notes(_menu: &Menu, _entries: &[Entry]) {}

/// The second line of an item, and those of the menu under it.
#[cfg(target_os = "macos")]
pub struct Note {
    pub text: String,
    pub under: Vec<Note>,
}

#[cfg(target_os = "macos")]
fn notes_of(entry: &Entry) -> Note {
    match entry {
        Entry::Choice { note, .. } => Note { text: note.clone(), under: Vec::new() },
        Entry::Menu { note, entries, .. } => {
            Note { text: note.clone(), under: entries.iter().map(notes_of).collect() }
        }
        _ => Note { text: String::new(), under: Vec::new() },
    }
}
