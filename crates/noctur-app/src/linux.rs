//! What the app asks a Linux desktop for, and what it hears from it, over D-Bus: the desktop's portal for its
//! settings and the file panel, its notification service, the tray, and logind for waking up. A desktop
//! without one of these services answers with an error, and the app goes on without that part.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator, Proxy, connection};
use zbus::export::serde::Serialize;
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Value};

use crate::system::{Told, tell};

/// The name of the app's desktop file, by which a desktop finds its icon and groups its windows.
pub const APP_ID: &str = "noctur";

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const NOTICES: &str = "org.freedesktop.Notifications";
const NOTICES_PATH: &str = "/org/freedesktop/Notifications";
/// What shows tray icons. GNOME has it only with an extension.
const TRAY: &str = "org.kde.StatusNotifierWatcher";

/// The user's own bus. An answer that takes longer than a moment counts as none, since the window waits.
fn session() -> Option<&'static Connection> {
    static SESSION: OnceLock<Option<Connection>> = OnceLock::new();
    let connect = || connection::Builder::session()?.method_timeout(Duration::from_secs(2)).build();
    SESSION.get_or_init(|| connect().ok()).as_ref()
}

/// The user's first language, such as "ru-RU".
pub fn language() -> Option<String> {
    let set = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
    language_of(&["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(set)?)
}

/// "ru-RU" of "ru_RU.UTF-8". None for "C", which names no language.
fn language_of(locale: &str) -> Option<String> {
    let name = locale.split(['.', '@']).next().unwrap_or_default();
    (!matches!(name, "" | "C" | "POSIX")).then(|| name.replace('_', "-"))
}

/// A setting of the desktop, as its portal gives it.
fn setting(group: &str, key: &str) -> Option<OwnedValue> {
    let portal = Proxy::new(session()?, PORTAL, PORTAL_PATH, "org.freedesktop.portal.Settings").ok()?;
    portal.call("ReadOne", &(group, key)).ok()
}

/// Whether the desktop asks for dark apps. GNOME's light style says "no preference".
pub fn apps_dark() -> bool {
    const DARK: u32 = 1;
    setting("org.freedesktop.appearance", "color-scheme").and_then(|value| u32::try_from(value).ok())
        == Some(DARK)
}

/// GNOME's Animations switch is off.
pub fn reduces_motion() -> bool {
    setting("org.gnome.desktop.interface", "enable-animations").and_then(|value| bool::try_from(value).ok())
        == Some(false)
}

/// Whether the desktop shows tray icons now. Without one, a closed window would leave nothing to open or quit
/// Noctur with.
pub fn shows_tray_icons() -> bool {
    let known = || {
        let bus = zbus::blocking::fdo::DBusProxy::new(session()?).ok()?;
        bus.name_has_owner(TRAY.try_into().ok()?).ok()
    };
    known().unwrap_or(false)
}

/// The number of the notification on the screen.
static NOTICE: AtomicU32 = AtomicU32::new(0);

/// Shows a notification in place of the last one. Away from the window, as the service may be slow to start.
pub fn notify(title: &str, text: &str) {
    let (title, text) = (title.to_owned(), text.to_owned());
    std::thread::spawn(move || {
        let show = || -> zbus::Result<u32> {
            let session = session().ok_or(zbus::Error::InterfaceNotFound)?;
            let service = Proxy::new(session, NOTICES, NOTICES_PATH, NOTICES)?;
            let last = NOTICE.load(Ordering::SeqCst);
            service.call("Notify", &notice(last, &title, &text))
        };
        match show() {
            Ok(number) => NOTICE.store(number, Ordering::SeqCst),
            Err(e) => crate::window_log::note(&format!("no notification: {e}")),
        }
    });
}

/// What `Notify` takes: a notification in place of `last` that goes by itself, and whose click is told.
fn notice(last: u32, title: &str, text: &str) -> impl Serialize + DynamicType {
    // The service may read the text as markup.
    let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let hints = HashMap::from([("desktop-entry", Value::from(APP_ID))]);
    let by_itself = -1_i32;
    ("Noctur", last, APP_ID, title.to_owned(), text, vec!["default", ""], hints, by_itself)
}

/// Hears a click on a notification and the computer waking up, each on a thread of its own.
pub fn listen() {
    std::thread::spawn(|| -> Option<()> {
        let service = Proxy::new(session()?, NOTICES, NOTICES_PATH, NOTICES).ok()?;
        for click in service.receive_signal("ActionInvoked").ok()? {
            let (number, _action): (u32, String) = click.body().deserialize().ok()?;
            if number == NOTICE.load(Ordering::SeqCst) {
                tell(Told::NoticeClicked);
            }
        }
        None
    });
    std::thread::spawn(|| -> Option<()> {
        let system = Connection::system().ok()?;
        let logind = Proxy::new(
            &system,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .ok()?;
        for change in logind.receive_signal("PrepareForSleep").ok()? {
            let falls_asleep: bool = change.body().deserialize().ok()?;
            if !falls_asleep {
                tell(Told::WokeUp);
            }
        }
        None
    });
}

/// Asks for a profile file in the desktop's own panel, on a thread of its own as it waits for the answer,
/// which comes back as `Told::FileChosen`.
pub fn choose_file(title: String) {
    std::thread::spawn(move || tell(Told::FileChosen(ask_for_file(&title).ok().flatten())));
}

fn ask_for_file(title: &str) -> zbus::Result<Option<PathBuf>> {
    static ASKED: AtomicU32 = AtomicU32::new(0);
    let session = session().ok_or(zbus::Error::InterfaceNotFound)?;
    let token = format!("noctur{}", ASKED.fetch_add(1, Ordering::SeqCst));
    // The portal answers from an object whose path follows from the caller's name and the token. Listened to
    // before the question, so that the answer cannot come first.
    let caller = session.unique_name().map(|name| name.trim_start_matches(':').replace('.', "_"));
    let answers = format!("{PORTAL_PATH}/request/{}/{token}", caller.unwrap_or_default());
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")?
        .member("Response")?
        .path(answers)?
        .build();
    let mut answers = MessageIterator::for_match_rule(rule, session, None)?;
    let portal = Proxy::new(session, PORTAL, PORTAL_PATH, "org.freedesktop.portal.FileChooser")?;
    let options = HashMap::from([("handle_token", Value::from(token))]);
    let _: OwnedObjectPath = portal.call("OpenFile", &("", title, options))?;
    let Some(answer) = answers.next() else { return Ok(None) };
    let answer = answer?;
    let (_code, mut chosen): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    let files = chosen.remove("uris").and_then(|files| Vec::<String>::try_from(files).ok());
    Ok(files.and_then(|files| path_of(files.first()?)))
}

/// The path in a link such as "file:///home/a%20b/c.yaml".
fn path_of(link: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let path = link.strip_prefix("file://")?;
    Some(std::ffi::OsString::from_vec(percent_encoding::percent_decode_str(path).collect()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against an app in English on a Russian system, and a file whose name has spaces or Russian
    // letters that cannot be opened.
    #[test]
    fn locales_and_links_are_read() {
        assert_eq!(language_of("ru_RU.UTF-8").as_deref(), Some("ru-RU"));
        assert_eq!(language_of("de@euro").as_deref(), Some("de"));
        assert_eq!(language_of("C.UTF-8"), None);
        assert_eq!(path_of("file:///home/a%20b/%D1%8F.yaml"), Some("/home/a b/я.yaml".into()));
        assert_eq!(path_of("https://example.com"), None);
    }

    // Guards against a notification the service refuses because its parts are not of the types it takes.
    #[test]
    fn a_notification_has_the_types_the_service_takes() {
        let call = zbus::Message::method_call("/", "Notify").unwrap().build(&notice(0, "a", "b")).unwrap();
        assert_eq!(call.body().signature().to_string(), "(susssasa{sv}i)");
    }
}
