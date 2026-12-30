//! macOS: the About window and the one of an update, made of the system's own parts.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSBox, NSBoxType, NSButton, NSColor, NSFont, NSFontAttributeName,
    NSFontWeightBold, NSFontWeightSemibold, NSForegroundColorAttributeName, NSGridCellPlacement, NSGridView,
    NSImage, NSImageNameApplicationIcon, NSImageScaling, NSImageView, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSLineBreakMode, NSProgressIndicator, NSProgressIndicatorStyle,
    NSScrollerStyle, NSStackView, NSTextAlignment, NSTextField, NSTextView, NSTitlePosition,
    NSUnderlineStyleAttributeName, NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
    NSWindowTitleVisibility, NSWindowWillCloseNotification,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSEdgeInsets, NSNumber, NSPoint, NSRect, NSSize, NSString,
};

use crate::lang::fill;
use crate::model::{Model, UpdateCheck, UpdateLine, UpdatePhase};
use crate::system::{Told, WindowButton, tell};

/// The width of both windows, that of About This Mac.
const WIDTH: f64 = 280.0;
/// The update window with release notes.
const WIDE: f64 = 380.0;

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[name = "NocturWindowButtons"]
    struct Target;

    impl Target {
        /// A button, told by its tag.
        #[unsafe(method(pressed:))]
        fn pressed(&self, button: &NSButton) {
            if let Some(button) = usize::try_from(button.tag()).ok().and_then(|at| WindowButton::ALL.get(at)) {
                tell(Told::Pressed(*button));
            }
        }
    }

    unsafe impl NSObjectProtocol for Target {}
);

/// The window of an update, kept for the next one.
struct Update {
    window: Retained<NSWindow>,
    /// What it shows; None while it is closed.
    shown: Option<Shown>,
    bar: Option<Retained<NSProgressIndicator>>,
}

/// What decides which parts are in the window.
#[derive(Clone, PartialEq)]
struct Shown {
    check: UpdateCheck,
    phase: Option<UpdatePhase>,
    version: String,
    language: usize,
}

thread_local! {
    /// Lives as long as the app: a button keeps no hold on it.
    // SAFETY: `init` of NSObject.
    static TARGET: Retained<Target> = unsafe { msg_send![Target::alloc(), init] };
    static ABOUT: RefCell<Option<Retained<NSWindow>>> = const { RefCell::new(None) };
    static UPDATE: RefCell<Option<Update>> = const { RefCell::new(None) };
}

/// The About window: the icon, the name, the versions, updates, the source and the licences.
pub fn show_about(m: &Model) {
    let Some(main) = MainThreadMarker::new() else { return };
    let parts = Parts { main };
    let t = m.t;
    let icon = parts.icon(128.0);
    let name = parts.text("Noctur", 24.0, Weight::Bold, false);
    let what = parts.text(t.about_client, 11.0, Weight::Regular, true);
    let mut facts = vec![(t.about_version, m.version.to_string())];
    if let Some(build) = crate::this_build::BUILD {
        facts.push((t.about_build, build.to_owned()));
    }
    let core = m.core_version.as_deref().unwrap_or("–").trim_start_matches('v');
    facts.push((t.about_core, format!("mihomo {core}")));
    let facts = parts.facts(&facts);
    let check = parts.button(t.check_updates_item, WindowButton::CheckForUpdates);
    let links =
        [parts.link("GitHub", WindowButton::Github), parts.link(t.about_licences, WindowButton::Licences)];
    let links = parts.row(&links, 14.0);
    let free = parts.text(t.about_free, 11.0, Weight::Regular, true);
    let content = parts.column(
        &[
            (&icon, 16.0),
            (&name, 2.0),
            (&what, 18.0),
            (&facts, 20.0),
            (&check, 16.0),
            (&links, 4.0),
            (&free, 0.0),
        ],
        WIDTH,
        46.0,
    );
    ABOUT.with_borrow_mut(|about| {
        let window = about.get_or_insert_with(|| parts.window(false));
        window.setTitle(&NSString::from_str(t.about_noctur));
        put(window, &content);
        if !window.isVisible() {
            window.center();
        }
        parts.front(window);
    });
}

/// Has the window of an update show what the model says, or go. Called after every change of the model.
pub fn follow_update(m: &Model) {
    let Some(main) = MainThreadMarker::new() else { return };
    let line = m.update.as_ref().filter(|_| m.update_check == Some(UpdateCheck::Found));
    let wanted = m.update_check.map(|check| Shown {
        check,
        // The percents move the bar and nothing else.
        phase: line.map(|line| match line.phase {
            UpdatePhase::Downloading(_) => UpdatePhase::Downloading(0),
            phase => phase,
        }),
        version: line.map(|line| line.version.clone()).unwrap_or_default(),
        language: m.t.language as usize,
    });
    UPDATE.with_borrow_mut(|update| {
        if wanted.is_none() && update.as_ref().is_none_or(|update| update.shown.is_none()) {
            return;
        }
        let parts = Parts { main };
        let update =
            update.get_or_insert_with(|| Update { window: parts.window(true), shown: None, bar: None });
        if update.shown != wanted {
            let opens = update.shown.is_none();
            update.bar = None;
            if let Some(shown) = &wanted {
                update.window.setTitle(&NSString::from_str(m.t.check_update));
                let content = parts.update(m, shown.check, line, &mut update.bar);
                put(&update.window, &content);
                if opens {
                    update.window.center();
                    parts.front(&update.window);
                }
            } else {
                update.window.orderOut(None);
            }
            update.shown = wanted;
        }
        if let (Some(bar), Some(UpdatePhase::Downloading(percent))) =
            (&update.bar, line.map(|line| line.phase))
        {
            bar.setDoubleValue(f64::from(percent));
        }
    });
}

/// Puts new content in a window, whose upper edge and middle stay.
fn put(window: &NSWindow, content: &NSView) {
    // Text of several lines knows its height only once it has its width.
    content.layoutSubtreeIfNeeded();
    let size = content.fittingSize();
    let old = window.frame();
    window.setContentView(Some(content));
    window.setContentSize(size);
    let new = window.frame().size;
    window.setFrameOrigin(NSPoint::new(
        old.origin.x + (old.size.width - new.width) / 2.0,
        old.origin.y + old.size.height - new.height,
    ));
}

#[derive(Clone, Copy, PartialEq)]
enum Weight {
    Regular,
    Semibold,
    Bold,
}

/// Makes the parts of a window.
struct Parts {
    main: MainThreadMarker,
}

impl Parts {
    /// `closes` tells the app when the user closes it.
    fn window(&self, closes: bool) -> Retained<NSWindow> {
        let style =
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::FullSizeContentView;
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDTH, 100.0));
        // SAFETY: closing does not release it; it is kept until the end.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(self.main),
                frame,
                style,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setTitlebarAppearsTransparent(true);
        window.setMovableByWindowBackground(true);
        if closes {
            // SAFETY: a constant of AppKit.
            let name = unsafe { NSWindowWillCloseNotification };
            crate::mac::observe_of(name, &window, || tell(Told::Pressed(WindowButton::Close)));
        }
        window
    }

    fn front(&self, window: &NSWindow) {
        window.makeKeyAndOrderFront(None);
        #[expect(deprecated, reason = "its successor is only in macOS 14")]
        NSApplication::sharedApplication(self.main).activateIgnoringOtherApps(true);
    }

    fn icon(&self, size: f64) -> Retained<NSView> {
        let view = NSImageView::new(self.main);
        // SAFETY: the name of the icon of the running app.
        if let Some(icon) = unsafe { NSImage::imageNamed(NSImageNameApplicationIcon) } {
            // A copy: the size would change for everyone who asks for this name.
            let icon: Retained<NSImage> = objc2_foundation::NSCopying::copy(&*icon);
            icon.setSize(NSSize::new(size, size));
            view.setImage(Some(&icon));
        }
        // The system loads the icon later and gives it as 32 points until then, so the place has a fixed size.
        view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        view.widthAnchor().constraintEqualToConstant(size).setActive(true);
        view.heightAnchor().constraintEqualToConstant(size).setActive(true);
        view.into_super().into_super()
    }

    fn font(size: f64, weight: Weight) -> Retained<NSFont> {
        // SAFETY: constants of AppKit.
        match weight {
            Weight::Regular => NSFont::systemFontOfSize(size),
            Weight::Semibold => NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightSemibold }),
            Weight::Bold => NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightBold }),
        }
    }

    fn label(&self, text: &str, size: f64, weight: Weight, quiet: bool) -> Retained<NSTextField> {
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text), self.main);
        label.setFont(Some(&Self::font(size, weight)));
        label.setAlignment(NSTextAlignment::Center);
        if quiet {
            label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        }
        label
    }

    /// Text in the middle, over several lines when it is long.
    fn text(&self, text: &str, size: f64, weight: Weight, quiet: bool) -> Retained<NSView> {
        self.label(text, size, weight, quiet).into_super().into_super()
    }

    /// Names at the right of one line, their values at the left of the other, as in About This Mac.
    fn facts(&self, facts: &[(&str, String)]) -> Retained<NSView> {
        let rows: Vec<Retained<NSArray<NSView>>> = facts
            .iter()
            .map(|(name, value)| {
                let name = self.label(name, 11.0, Weight::Regular, false);
                name.setAlignment(NSTextAlignment::Right);
                let value = self.label(value, 11.0, Weight::Regular, true);
                value.setAlignment(NSTextAlignment::Left);
                // On one line: the grid makes text that may wrap narrower than it has to be. A value too long
                // for the window is cut, a name never.
                for (text, keeps) in [(&name, 1000.0), (&value, 999.0)] {
                    text.setUsesSingleLineMode(true);
                    text.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                    text.setContentCompressionResistancePriority_forOrientation(
                        keeps,
                        NSLayoutConstraintOrientation::Horizontal,
                    );
                }
                NSArray::from_retained_slice(&[name, value].map(|text| text.into_super().into_super()))
            })
            .collect();
        let grid = NSGridView::gridViewWithViews(&NSArray::from_retained_slice(&rows), self.main);
        grid.setColumnSpacing(10.0);
        grid.setRowSpacing(3.0);
        grid.columnAtIndex(0).setXPlacement(NSGridCellPlacement::Trailing);
        grid.columnAtIndex(1).setXPlacement(NSGridCellPlacement::Leading);
        grid.setContentHuggingPriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
        grid.into_super()
    }

    fn plain_button(&self, text: &str, tells: WindowButton) -> Retained<NSButton> {
        // SAFETY: the target has the method and lives until the end.
        let button = TARGET.with(|target| unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text),
                Some(target),
                Some(sel!(pressed:)),
                self.main,
            )
        });
        button.setTag(WindowButton::ALL.iter().position(|known| *known == tells).unwrap_or(0) as isize);
        button
    }

    fn button(&self, text: &str, tells: WindowButton) -> Retained<NSView> {
        self.plain_button(text, tells).into_super().into_super()
    }

    /// The button that Return presses, in the accent colour.
    fn main_button(&self, text: &str, tells: WindowButton) -> Retained<NSView> {
        let button = self.plain_button(text, tells);
        button.setKeyEquivalent(&NSString::from_str("\r"));
        button.into_super().into_super()
    }

    /// The button that Escape presses.
    fn way_out(&self, text: &str, tells: WindowButton) -> Retained<NSView> {
        let button = self.plain_button(text, tells);
        button.setKeyEquivalent(&NSString::from_str("\u{1b}"));
        button.into_super().into_super()
    }

    /// Small underlined text to press.
    fn link(&self, text: &str, tells: WindowButton) -> Retained<NSView> {
        let button = self.plain_button(text, tells);
        button.setBordered(false);
        let font = Self::font(11.0, Weight::Regular);
        let color = NSColor::secondaryLabelColor();
        let line = NSNumber::new_isize(1);
        // SAFETY: constants of AppKit, each with a value of the kind it takes.
        let text = unsafe {
            let names = [NSFontAttributeName, NSForegroundColorAttributeName, NSUnderlineStyleAttributeName];
            let values: [&objc2::runtime::AnyObject; 3] = [&font, &color, &line];
            NSAttributedString::new_with_attributes(
                &NSString::from_str(text),
                &NSDictionary::from_slices(&names, &values),
            )
        };
        button.setAttributedTitle(&text);
        button.into_super().into_super()
    }

    fn row(&self, views: &[Retained<NSView>], space: f64) -> Retained<NSView> {
        let row = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(views), self.main);
        row.setSpacing(space);
        // As wide as what is in it, or the column pulls it to its whole width with the views at the left.
        row.setHuggingPriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
        row.into_super()
    }

    /// Views under each other in the middle, each with the space under it.
    fn column(&self, views: &[(&Retained<NSView>, f64)], width: f64, top: f64) -> Retained<NSView> {
        const SIDE: f64 = 24.0;
        let all: Vec<Retained<NSView>> = views.iter().map(|(view, _)| (*view).clone()).collect();
        let column = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&all), self.main);
        column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        column.setAlignment(NSLayoutAttribute::CenterX);
        for (view, space) in views {
            column.setCustomSpacing_afterView(*space, view);
            view.widthAnchor().constraintLessThanOrEqualToConstant(width - 2.0 * SIDE).setActive(true);
        }
        column.setEdgeInsets(NSEdgeInsets { top, left: SIDE, bottom: 24.0, right: SIDE });
        column.widthAnchor().constraintEqualToConstant(width).setActive(true);
        column.into_super()
    }

    fn spinner(&self) -> Retained<NSView> {
        let spinner = NSProgressIndicator::new(self.main);
        spinner.setStyle(NSProgressIndicatorStyle::Spinning);
        // SAFETY: nobody is named as the sender.
        unsafe { spinner.startAnimation(None) };
        spinner.widthAnchor().constraintEqualToConstant(24.0).setActive(true);
        spinner.heightAnchor().constraintEqualToConstant(24.0).setActive(true);
        spinner.into_super()
    }

    /// The release's notes in a box of another shade, with a scroll bar that always shows that there is more.
    fn notes(&self, text: &str) -> Retained<NSView> {
        let field = NSTextView::scrollableTextView(self.main);
        if let Some(view) = field.documentView().and_then(|view| view.downcast::<NSTextView>().ok()) {
            view.setString(&NSString::from_str(""));
            view.setEditable(false);
            view.setDrawsBackground(false);
            // SAFETY: the text belongs to the view, and this is its thread.
            if let Some(storage) = unsafe { view.textStorage() } {
                for (heading, line) in crate::page::note_lines(text) {
                    storage.appendAttributedString(&Self::note_line(heading, &line));
                }
            }
            view.setTextContainerInset(NSSize::new(6.0, 8.0));
        }
        field.setDrawsBackground(false);
        field.setHasVerticalScroller(true);
        field.setAutohidesScrollers(false);
        // The other kind hides itself whatever the line above says.
        field.setScrollerStyle(NSScrollerStyle::Legacy);
        let shade = NSBox::new(self.main);
        shade.setBoxType(NSBoxType::Custom);
        shade.setTitlePosition(NSTitlePosition::NoTitle);
        shade.setCornerRadius(8.0);
        shade.setBorderWidth(1.0);
        shade.setBorderColor(&NSColor::separatorColor());
        shade.setFillColor(&NSColor::quaternaryLabelColor());
        shade.setContentViewMargins(NSSize::new(1.0, 1.0));
        shade.setContentView(Some(&field));
        shade.widthAnchor().constraintEqualToConstant(WIDE - 48.0).setActive(true);
        shade.heightAnchor().constraintEqualToConstant(160.0).setActive(true);
        shade.into_super()
    }

    fn note_line(heading: bool, line: &str) -> Retained<NSAttributedString> {
        let font = Self::font(12.0, if heading { Weight::Semibold } else { Weight::Regular });
        let color = if heading { NSColor::labelColor() } else { NSColor::secondaryLabelColor() };
        // SAFETY: constants of AppKit, each with a value of the kind it takes.
        unsafe {
            let names = [NSFontAttributeName, NSForegroundColorAttributeName];
            let values: [&objc2::runtime::AnyObject; 2] = [&font, &color];
            NSAttributedString::new_with_attributes(
                &NSString::from_str(&format!("{line}\n")),
                &NSDictionary::from_slices(&names, &values),
            )
        }
    }

    fn update(
        &self,
        m: &Model,
        check: UpdateCheck,
        line: Option<&UpdateLine>,
        moving: &mut Option<Retained<NSProgressIndicator>>,
    ) -> Retained<NSView> {
        use WindowButton::{Cancel, CheckForUpdates, Close, Install, Release};
        let t = m.t;
        let icon = self.icon(72.0);
        let title = |text: &str| self.text(text, 15.0, Weight::Semibold, false);
        let quiet = |text: &str| self.text(text, 11.0, Weight::Regular, true);
        let mut views = vec![(icon, 12.0)];
        let mut width = WIDTH;
        match (check, line) {
            (UpdateCheck::Looking, _) => {
                views.push((title(t.checking), 14.0));
                views.push((self.spinner(), 18.0));
                views.push((self.way_out(t.cancel, Close), 0.0));
            }
            (UpdateCheck::Failed, _) => {
                views.push((title(t.update_check_failed), 18.0));
                let buttons = [self.way_out(t.close, Close), self.main_button(t.try_again, CheckForUpdates)];
                views.push((self.row(&buttons, 8.0), 0.0));
            }
            (UpdateCheck::Found, Some(line)) => match line.phase {
                UpdatePhase::Offered => {
                    views.push((title(&fill(t.new_version, &[&line.version])), 4.0));
                    let notes = line.notes.trim();
                    let space = if notes.is_empty() { 18.0 } else { 14.0 };
                    views.push((quiet(&fill(t.you_have, &[&m.version])), space));
                    if !notes.is_empty() {
                        width = WIDE;
                        views.push((self.notes(notes), 8.0));
                        views.push((self.link(t.on_github, Release), 16.0));
                    }
                    let install = if line.installable { t.update_noctur } else { t.download };
                    let buttons = [self.way_out(t.ask_no, Close), self.main_button(install, Install)];
                    views.push((self.row(&buttons, 8.0), 0.0));
                }
                UpdatePhase::Failed { .. } => {
                    views.push((title(&crate::page::update_step(m, line)), 18.0));
                    let buttons = [self.way_out(t.close, Close), self.main_button(t.try_again, Install)];
                    views.push((self.row(&buttons, 8.0), 10.0));
                    views.push((self.link(t.from_github, Release), 0.0));
                }
                phase => {
                    views.push((title(&crate::page::update_step(m, line)), 14.0));
                    if let UpdatePhase::Downloading(_) = phase {
                        let bar = NSProgressIndicator::new(self.main);
                        bar.setIndeterminate(false);
                        bar.widthAnchor().constraintEqualToConstant(WIDTH - 48.0).setActive(true);
                        views.push((bar.clone().into_super(), 16.0));
                        *moving = Some(bar);
                    } else {
                        views.push((self.spinner(), 16.0));
                    }
                    // Later the system asks for the password, and then Noctur closes.
                    if matches!(phase, UpdatePhase::Checking | UpdatePhase::Downloading(_)) {
                        views.push((self.way_out(t.cancel, Cancel), 0.0));
                    }
                }
            },
            (UpdateCheck::UpToDate | UpdateCheck::Found, _) => {
                views.push((title(t.up_to_date), 4.0));
                views.push((quiet(&fill(t.you_have, &[&m.version])), 18.0));
                views.push((self.main_button(t.close, Close), 0.0));
            }
        }
        let views: Vec<(&Retained<NSView>, f64)> = views.iter().map(|(view, space)| (view, *space)).collect();
        self.column(&views, width, 40.0)
    }
}
