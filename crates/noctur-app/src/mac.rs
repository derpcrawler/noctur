//! macOS: what iced and winit leave to the app.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::OnceLock;

use block2::{DynBlock, RcBlock};
use iced::window::raw_window_handle::RawWindowHandle;
use iced::{Point, Rectangle, Size};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{AnyThread, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSApplicationWillTerminateNotification, NSEvent, NSEventModifierFlags, NSEventType, NSMenu,
    NSMenuDidBeginTrackingNotification, NSMenuDidEndTrackingNotification, NSScreen, NSToolbar, NSView,
    NSWindow, NSWindowToolbarStyle, NSWorkspace, NSWorkspaceDidWakeNotification,
};
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSBundle, NSError, NSLocale, NSNotification,
    NSNotificationCenter, NSNotificationName, NSPoint, NSString,
};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest, UNNotificationResponse,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use crate::menu_bar::Note;
use crate::system::{Told, tell};

pub fn language() -> Option<String> {
    Some(NSLocale::preferredLanguages().firstObject()?.to_string())
}

pub fn reduces_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Makes a new window ready. Its three buttons go where Finder has them: with an empty toolbar macOS makes
/// the title bar as high as Finder's, and keeps the buttons there when the window changes its size. And its
/// view learns the commands of the Edit menu.
pub fn prepare_window(window: &dyn iced::window::Window) {
    let Some(main) = MainThreadMarker::new() else { return };
    let Ok(RawWindowHandle::AppKit(handle)) = window.window_handle().map(|handle| handle.as_raw()) else {
        return;
    };
    // SAFETY: winit gives a pointer to its window's view, which lives as long as `window`, and this is the
    // main thread.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    teach_edit_commands(view);
    let Some(window) = view.window() else { return };
    window.setToolbar(Some(&NSToolbar::new(main)));
    window.setToolbarStyle(NSWindowToolbarStyle::Unified);
}

/// Puts the window in front of the others and gives it the keyboard. The first is asked of the window itself, as macOS
/// may refuse to make an app the active one that is not.
pub fn bring_to_front(window: &dyn iced::window::Window) {
    let Some(main) = MainThreadMarker::new() else { return };
    let Ok(RawWindowHandle::AppKit(handle)) = window.window_handle().map(|handle| handle.as_raw()) else {
        return;
    };
    // SAFETY: as in `prepare_window`.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let Some(window) = view.window() else { return };
    window.orderFrontRegardless();
    window.makeKeyWindow();
    #[expect(deprecated, reason = "its successor is only in macOS 14")]
    NSApplication::sharedApplication(main).activateIgnoringOtherApps(true);
}

/// The Edit menu sends its commands to the view that has the keyboard. winit's view does not know them, so
/// the menu's items would do nothing, and their keys might be lost with them. Each command here presses its
/// own keys on the view, which iced's text fields understand.
fn teach_edit_commands(view: &NSView) {
    type Command = extern "C-unwind" fn(&NSView, Sel, *mut AnyObject);
    extern "C-unwind" fn cut(view: &NSView, _: Sel, _: *mut AnyObject) {
        press(view, "x", 7);
    }
    extern "C-unwind" fn copy(view: &NSView, _: Sel, _: *mut AnyObject) {
        press(view, "c", 8);
    }
    extern "C-unwind" fn paste(view: &NSView, _: Sel, _: *mut AnyObject) {
        press(view, "v", 9);
    }
    extern "C-unwind" fn select_all(view: &NSView, _: Sel, _: *mut AnyObject) {
        press(view, "a", 0);
    }
    let commands: [(Sel, Command); 4] =
        [(sel!(cut:), cut), (sel!(copy:), copy), (sel!(paste:), paste), (sel!(selectAll:), select_all)];
    let class: *const AnyClass = view.class();
    for (name, command) in commands {
        // SAFETY: the function has the arguments the types name: the view, the command, the sender. The
        // class has been registered, and a second window only finds the command there already.
        unsafe {
            let command = std::mem::transmute::<Command, objc2::runtime::Imp>(command);
            let _ = objc2::ffi::class_addMethod(class.cast_mut(), name, command, c"v@:@".as_ptr());
        }
    }
}

/// Presses and releases a key together with Command.
fn press(view: &NSView, key: &str, code: u16) {
    let Some(window) = view.window() else { return };
    let key = NSString::from_str(key);
    let event = |kind, flags| {
        NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            kind, NSPoint::ZERO, flags, 0.0, window.windowNumber(), None, &key, &key, false, code,
        )
    };
    if let Some(down) = event(NSEventType::KeyDown, NSEventModifierFlags::Command) {
        view.keyDown(&down);
    }
    if let Some(up) = event(NSEventType::KeyUp, NSEventModifierFlags::empty()) {
        view.keyUp(&up);
    }
}

/// The main screen's refresh rate in frames a second, for the development build's frame log.
pub fn refresh_rate() -> Option<f64> {
    let main = MainThreadMarker::new()?;
    let rate = NSScreen::mainScreen(main)?.maximumFramesPerSecond();
    (rate > 0).then_some(rate as f64)
}

/// The screens, in the points windows are placed in: from the main screen's top left corner, down.
pub fn screens() -> Vec<Rectangle> {
    let Some(main) = MainThreadMarker::new() else { return Vec::new() };
    let frames: Vec<_> = NSScreen::screens(main).iter().map(|screen| screen.frame()).collect();
    // AppKit counts up from the main screen's lower edge.
    let Some(top) = frames.first().map(|first| first.size.height) else { return Vec::new() };
    let turned = |frame: &objc2_foundation::NSRect| {
        let corner = Point::new(frame.origin.x as f32, (top - frame.origin.y - frame.size.height) as f32);
        Rectangle::new(corner, Size::new(frame.size.width as f32, frame.size.height as f32))
    };
    frames.iter().map(turned).collect()
}

/// Shows the app in the Dock, or only in the menu bar. macOS draws the menu of an app when it comes to the
/// front: one that is there already, as after a click on its menu bar item, gets no menu by joining the Dock. So
/// the app whose menu still shows comes to the front for a moment.
pub fn show_in_dock(shown: bool) {
    let Some(main) = MainThreadMarker::new() else { return };
    let policy =
        if shown { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
    let app = NSApplication::sharedApplication(main);
    if app.activationPolicy() != policy {
        app.setActivationPolicy(policy);
        let owner = NSWorkspace::sharedWorkspace().menuBarOwningApplication();
        if let Some(owner) = owner.filter(|owner| {
            shown && app.isActive() && owner.processIdentifier() != std::process::id().cast_signed()
        }) {
            owner.activateWithOptions(NSApplicationActivationOptions::empty());
            #[expect(deprecated, reason = "its successor is only in macOS 14")]
            app.activateIgnoringOtherApps(true);
        }
    }
}

/// Writes a second line under the items of a menu, and of the menus under it.
pub fn write_second_lines(menu: *mut c_void, notes: &[Note]) {
    // SAFETY: `muda` gives the menu it has just made, and this is its thread.
    let Some(menu) = (unsafe { menu.cast::<NSMenu>().as_ref() }) else { return };
    second_lines(menu, notes);
}

fn second_lines(menu: &NSMenu, notes: &[Note]) {
    for (item, note) in menu.itemArray().iter().zip(notes) {
        // Since macOS 14.4.
        if !note.text.is_empty() && item.respondsToSelector(sel!(setSubtitle:)) {
            item.setSubtitle(Some(&NSString::from_str(&note.text)));
        }
        if let Some(under) = item.submenu() {
            second_lines(&under, &note.under);
        }
    }
}

fn observe(center: &NSNotificationCenter, name: &NSNotificationName, heard: impl Fn() + 'static) {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| heard());
    // SAFETY: these notifications come on the main thread, where the block was made, and need no object.
    let observer =
        unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
    // It is needed until the very end.
    std::mem::forget(observer);
}

/// The same for what one window tells. The window is kept until the end.
pub fn observe_of(name: &NSNotificationName, window: &NSWindow, heard: impl Fn() + 'static) {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| heard());
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: as in `observe`, and the object is a window.
    let observer =
        unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), Some(window), None, &block) };
    std::mem::forget(observer);
}

/// Runs `last` before macOS ends the app, as at a logout. This does not reach the app's own messages.
pub fn before_the_end(last: impl Fn() + 'static) {
    // SAFETY: a constant of AppKit.
    let name = unsafe { NSApplicationWillTerminateNotification };
    observe(&NSNotificationCenter::defaultCenter(), name, last);
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[name = "NocturListener"]
    struct Listener;

    impl Listener {
        #[unsafe(method(link:reply:))]
        fn link(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            // SAFETY: the method takes a code of four letters and returns an event or nothing.
            let link: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![event, paramDescriptorForKeyword: code(*b"----")] };
            if let Some(link) = link.and_then(|link| link.stringValue()) {
                tell(Told::Link(link.to_string()));
            }
        }

        #[unsafe(method(reopen:reply:))]
        fn reopen(&self, _event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            tell(Told::Reopened);
        }

        #[unsafe(method(quit:reply:))]
        fn quit(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            // A logout, a restart or a shutdown gives a reason, and waits for no question.
            // SAFETY: as above.
            let reason: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![event, attributeDescriptorForKeyword: code(*b"why?")] };
            match (reason, MainThreadMarker::new()) {
                (Some(_), Some(main)) => NSApplication::sharedApplication(main).terminate(None),
                _ => tell(Told::QuitAsked),
            }
        }
    }

    unsafe impl NSObjectProtocol for Listener {}

    unsafe impl UNUserNotificationCenterDelegate for Listener {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn clicked(
            &self,
            _center: &UNUserNotificationCenter,
            _response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            tell(Told::NoticeClicked);
            done.call(());
        }
    }
);

impl Listener {
    fn new() -> Retained<Self> {
        // SAFETY: `init` of NSObject.
        unsafe { msg_send![Self::alloc(), init] }
    }
}

const fn code(name: [u8; 4]) -> u32 {
    u32::from_be_bytes(name)
}

thread_local! {
    /// Lives as long as the app: the system keeps no hold on it.
    static LISTENER: Retained<Listener> = Listener::new();
    static LISTENING: Cell<bool> = const { Cell::new(false) };
}

fn handle(selector: Sel, class: [u8; 4], event: [u8; 4]) {
    LISTENER.with(|listener| {
        let target: &AnyObject = listener;
        let events = NSAppleEventManager::sharedAppleEventManager();
        // objc2 offers this method only together with the whole of CoreServices.
        // SAFETY: the target has the methods and lives until the end.
        let () = unsafe {
            msg_send![
                &events,
                setEventHandler: target,
                andSelector: selector,
                forEventClass: code(class),
                andEventID: code(event)
            ]
        };
    });
}

/// Hears links. Before the app has finished launching, or the link it was opened with is lost.
pub fn listen_for_links() {
    handle(sel!(link:reply:), *b"GURL", *b"GURL");
}

/// Hears the Dock, sleep and the menus. After the app has launched: AppKit sets its own handlers then.
pub fn listen() {
    if LISTENING.replace(true) {
        return;
    }
    handle(sel!(reopen:reply:), *b"aevt", *b"rapp");
    handle(sel!(quit:reply:), *b"aevt", *b"quit");
    // SAFETY: constants of AppKit.
    let (woke, opens, closes) = unsafe {
        (NSWorkspaceDidWakeNotification, NSMenuDidBeginTrackingNotification, NSMenuDidEndTrackingNotification)
    };
    observe(&NSWorkspace::sharedWorkspace().notificationCenter(), woke, || tell(Told::WokeUp));
    let center = NSNotificationCenter::defaultCenter();
    observe(&center, opens, || tell(Told::MenuOpen(true)));
    observe(&center, closes, || tell(Told::MenuOpen(false)));
    if let Some(center) = notifications() {
        LISTENER.with(|listener| center.setDelegate(Some(ProtocolObject::from_ref(&**listener))));
    }
}

/// None for a program that is not in an app bundle: macOS ends such a program when it asks.
fn notifications() -> Option<Retained<UNUserNotificationCenter>> {
    static BUNDLED: OnceLock<bool> = OnceLock::new();
    let bundled = BUNDLED.get_or_init(|| NSBundle::mainBundle().bundleIdentifier().is_some());
    bundled.then(UNUserNotificationCenter::currentNotificationCenter)
}

/// The first one makes macOS ask the user whether Noctur may send notifications.
pub fn notify(title: &str, text: &str) {
    let Some(center) = notifications() else { return };
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(text));
    // A name of its own, or it would take the place of the one before.
    let name = NSString::from_str(&format!("noctur-{}", chrono::Utc::now().timestamp_micros()));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&name, &content, None);
    let send = {
        let center = center.clone();
        RcBlock::new(move |allowed: objc2::runtime::Bool, error: *mut NSError| {
            if allowed.as_bool() {
                let sent = RcBlock::new(|error: *mut NSError| note("send the notification", error));
                center.addNotificationRequest_withCompletionHandler(&request, Some(&sent));
            } else {
                note("ask for notifications", error);
            }
        })
    };
    center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &send);
}

/// The message is in the window anyway, so a notification that does not come is only noted.
fn note(what: &str, error: *mut NSError) {
    // SAFETY: macOS gives an error that lives as long as the call, or null.
    if let Some(error) = unsafe { error.as_ref() } {
        eprintln!("could not {what}: {}", error.localizedDescription());
    }
}

/// Asks for a profile file with the system's panel; the answer comes as `Told::FileChosen`.
pub fn choose_file() {
    let Some(main) = MainThreadMarker::new() else { return };
    let panel = objc2_app_kit::NSOpenPanel::openPanel(main);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    let types = objc2_foundation::NSArray::from_retained_slice(&[
        NSString::from_str("yml"),
        NSString::from_str("yaml"),
    ]);
    // The replacement takes UTTypes, which need another framework for two file name endings.
    #[allow(deprecated)]
    panel.setAllowedFileTypes(Some(&types));
    let asked = panel.clone();
    let answered = RcBlock::new(move |response: isize| {
        let chosen = (response == objc2_app_kit::NSModalResponseOK)
            .then(|| asked.URL()?.path().map(|path| std::path::PathBuf::from(path.to_string())))
            .flatten();
        tell(Told::FileChosen(chosen));
    });
    panel.beginWithCompletionHandler(&answered);
}

/// The name Finder shows for an app bundle, without ".app".
pub fn app_name(bundle: &str) -> Option<String> {
    let name =
        objc2_foundation::NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(bundle));
    let name = name.to_string();
    let name = name.strip_suffix(".app").unwrap_or(&name).to_owned();
    (!name.is_empty()).then_some(name)
}

/// The icon of an app bundle as a PNG of `size` by `size` pixels.
pub fn app_icon(bundle: &str, size: u32) -> Option<Vec<u8>> {
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace,
        NSGraphicsContext,
    };
    use objc2_foundation::{NSDictionary, NSRect, NSSize};
    let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(bundle));
    let pixels = size as isize;
    // SAFETY: a null plane pointer has AppKit allocate the bitmap itself.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            pixels,
            pixels,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    let all = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(f64::from(size), f64::from(size)));
    image.drawInRect_fromRect_operation_fraction(all, NSRect::ZERO, NSCompositingOperation::Copy, 1.0);
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    // SAFETY: an empty dictionary is a valid set of properties.
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(png.to_vec())
}
