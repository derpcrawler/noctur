//! System-wide shortcuts, saved in 1.5's settings and in 1.5's way of writing them ("Ctrl+Shift+A",
//! "Command+Up"), so those of 1.5 keep working.

use std::collections::HashMap;
use std::str::FromStr;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use iced::keyboard::{Modifiers, key};

use crate::system::{Told, tell};

/// The settings that hold a shortcut, in the order of Settings, Shortcuts.
pub const KEYS: [&str; 7] = [
    "showWindowShortcut",
    "triggerSysProxyShortcut",
    "triggerTunShortcut",
    "ruleModeShortcut",
    "globalModeShortcut",
    "directModeShortcut",
    "restartAppShortcut",
];

/// The shortcuts that are registered with the system, by the setting that holds each.
#[derive(Default)]
pub struct Shortcuts {
    manager: Option<GlobalHotKeyManager>,
    registered: HashMap<&'static str, HotKey>,
}

impl Shortcuts {
    /// On the main thread, once. A press of a shortcut comes as `Told::Shortcut`.
    pub fn new() -> Self {
        GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed {
                tell(Told::Shortcut(event.id));
            }
        }));
        Shortcuts { manager: GlobalHotKeyManager::new().ok(), registered: HashMap::new() }
    }

    /// Replaces the shortcut of a setting. An empty text takes it away. The old one stays when the new one cannot
    /// be registered.
    pub fn set(&mut self, key: &'static str, text: &str) -> Result<(), String> {
        let manager = self.manager.as_ref().ok_or("no shortcuts on this system")?;
        let mut new = None;
        if !text.is_empty() {
            let hotkey = HotKey::from_str(text).map_err(|e| e.to_string())?;
            if self.registered.get(key) == Some(&hotkey) {
                return Ok(());
            }
            manager.register(hotkey).map_err(|e| e.to_string())?;
            new = Some(hotkey);
        }
        let old = match new {
            Some(hotkey) => self.registered.insert(key, hotkey),
            None => self.registered.remove(key),
        };
        if let Some(old) = old {
            let _ = manager.unregister(old);
        }
        Ok(())
    }

    /// The setting whose shortcut was pressed.
    pub fn which(&self, id: u32) -> Option<&'static str> {
        self.registered.iter().find(|(_, hotkey)| hotkey.id() == id).map(|(key, _)| *key)
    }
}

/// A key pressed with its modifiers, written as 1.5 writes it. Backspace clears; a modifier alone gives
/// the modifiers so far.
pub fn written(code: key::Code, modifiers: Modifiers) -> String {
    if code == key::Code::Backspace {
        return String::new();
    }
    let mut parts: Vec<String> = Vec::new();
    if modifiers.control() {
        parts.push("Ctrl".into());
    }
    if modifiers.shift() {
        parts.push("Shift".into());
    }
    if modifiers.logo() {
        parts.push(if cfg!(target_os = "macos") { "Command" } else { "Super" }.into());
    }
    if modifiers.alt() {
        parts.push("Alt".into());
    }
    if let Some(name) = key_name(code) {
        parts.push(name);
    }
    parts.join("+")
}

/// The name 1.5 gives a key; none for a modifier or a key it does not take.
fn key_name(code: key::Code) -> Option<String> {
    let name = format!("{code:?}");
    let named = [
        ("Backquote", "`"),
        ("Backslash", "\\"),
        ("BracketLeft", "["),
        ("BracketRight", "]"),
        ("Comma", ","),
        ("Equal", "="),
        ("Minus", "-"),
        ("Period", "."),
        ("Quote", "'"),
        ("Semicolon", ";"),
        ("Slash", "/"),
        ("CapsLock", "Capslock"),
        ("ContextMenu", "Contextmenu"),
        ("Space", "Space"),
        ("Tab", "Tab"),
        ("Convert", "Convert"),
        ("Delete", "Delete"),
        ("End", "End"),
        ("Help", "Help"),
        ("Home", "Home"),
        ("PageDown", "Pagedown"),
        ("PageUp", "Pageup"),
        ("Escape", "Esc"),
        ("PrintScreen", "Printscreen"),
        ("ScrollLock", "Scrolllock"),
        ("Pause", "Pause"),
        ("Insert", "Insert"),
        ("Suspend", "Suspend"),
    ];
    if let Some((_, short)) = named.iter().find(|(long, _)| *long == name) {
        return Some((*short).into());
    }
    for prefix in ["Key", "Digit", "Arrow", "Intl"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            return Some(rest.into());
        }
    }
    if let Some(rest) = name.strip_prefix("Numpad").filter(|rest| rest.len() == 1) {
        return Some(format!("Num{rest}"));
    }
    let function =
        name.strip_prefix('F').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    function.then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a shortcut written another way than 1.5 writes it, which 1.5 and the system parser
    // would not read back, and one written from a modifier key itself.
    #[test]
    fn a_shortcut_is_written_as_1_5_writes_it() {
        let both = Modifiers::CTRL | Modifiers::SHIFT;
        assert_eq!(written(key::Code::KeyK, both), "Ctrl+Shift+K");
        assert_eq!(written(key::Code::ArrowUp, Modifiers::ALT), "Alt+Up");
        assert_eq!(written(key::Code::Digit5, Modifiers::empty()), "5");
        assert_eq!(written(key::Code::Escape, Modifiers::CTRL), "Ctrl+Esc");
        assert_eq!(written(key::Code::ShiftLeft, Modifiers::SHIFT), "Shift");
        assert!(HotKey::from_str(&written(key::Code::KeyK, both)).is_ok());
    }
}
