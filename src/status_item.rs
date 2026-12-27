//! The status item: penguin icon, double-click toggle, right-click menu.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSControlStateValueOff,
    NSControlStateValueOn, NSEventMask, NSEventModifierFlags, NSEventType, NSMenu, NSMenuItem,
    NSModalResponse, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{ns_string, NSObjectProtocol, NSString};

use crate::event_tap::EventTap;
use crate::login_item::{self, Status};
use crate::uninstall::Installation;
use crate::{icon, permissions, settings};

pub struct Ivars {
    item: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    status_line: Retained<NSMenuItem>,
    grant_item: Retained<NSMenuItem>,
    login_item: Retained<NSMenuItem>,
    /// Shared with the housekeeping timer in main.rs, which manages it.
    tap: Rc<RefCell<Option<EventTap>>>,
    /// False while the event tap is missing, i.e. Accessibility is not granted.
    has_tap: Cell<bool>,
    /// Natural scrolling as last shown; Flipy has nothing to do while it's off.
    natural: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FlipyStatusController"]
    #[ivars = Ivars]
    pub struct StatusController;

    unsafe impl NSObjectProtocol for StatusController {}

    impl StatusController {
        #[unsafe(method(statusItemClicked:))]
        fn status_item_clicked(&self, _sender: Option<&AnyObject>) {
            let mtm = self.mtm();
            let Some(event) = NSApplication::sharedApplication(mtm).currentEvent() else {
                return;
            };
            let control = event.modifierFlags().contains(NSEventModifierFlags::Control);
            match event.r#type() {
                NSEventType::RightMouseUp => self.show_menu(),
                NSEventType::LeftMouseUp if control => self.show_menu(),
                // Fires on the second click's mouse-up; single clicks do nothing.
                NSEventType::LeftMouseUp if event.clickCount() == 2 => self.toggle(),
                _ => {}
            }
        }

        #[unsafe(method(grantAccessibility:))]
        fn grant_accessibility(&self, _sender: Option<&AnyObject>) {
            permissions::open_settings();
        }

        #[unsafe(method(toggleLaunchAtLogin:))]
        fn toggle_launch_at_login(&self, _sender: Option<&AnyObject>) {
            match login_item::status() {
                Status::Enabled => {
                    if let Err(err) = login_item::unregister() {
                        self.alert("Couldn't turn off Launch at Login", &err.localizedDescription());
                    }
                }
                Status::RequiresApproval => self.ask_for_login_approval(),
                Status::Disabled => {
                    let result = login_item::register();
                    if login_item::status() == Status::RequiresApproval {
                        self.ask_for_login_approval();
                    } else if let Err(err) = result {
                        self.alert("Couldn't turn on Launch at Login", &err.localizedDescription());
                    }
                }
            }
        }

        #[unsafe(method(uninstall:))]
        fn uninstall(&self, _sender: Option<&AnyObject>) {
            let Some(installation) = Installation::current() else {
                return;
            };
            if !self.confirm_uninstall() {
                return;
            }
            *self.ivars().tap.borrow_mut() = None;
            let left = installation.remove();
            if !left.is_empty() {
                let message = format!("To finish uninstalling:\n\n• {}", left.join("\n• "));
                self.alert("Flipy couldn't remove everything", &NSString::from_str(&message));
            }
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
    }
);

impl StatusController {
    pub fn new(mtm: MainThreadMarker, tap: Rc<RefCell<Option<EventTap>>>) -> Retained<Self> {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);

        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let status_line = menu_item(mtm, "", None);
        status_line.setEnabled(false);
        menu.addItem(&status_line);
        let grant_item = menu_item(
            mtm,
            "Grant Accessibility Permission…",
            Some(sel!(grantAccessibility:)),
        );
        menu.addItem(&grant_item);
        let login_item = menu_item(mtm, "Launch at Login", Some(sel!(toggleLaunchAtLogin:)));
        menu.addItem(&login_item);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let uninstall_item = menu_item(mtm, "Uninstall Flipy…", Some(sel!(uninstall:)));
        uninstall_item.setHidden(Installation::current().is_none());
        menu.addItem(&uninstall_item);
        // Nil target: `terminate:` travels the responder chain to NSApp.
        menu.addItem(&menu_item(mtm, "Quit Flipy", Some(sel!(terminate:))));

        let this = Self::alloc(mtm).set_ivars(Ivars {
            item,
            menu,
            status_line,
            grant_item,
            login_item,
            tap,
            has_tap: Cell::new(false),
            natural: Cell::new(settings::natural_scrolling()),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        unsafe {
            this.ivars().grant_item.setTarget(Some(&this));
            this.ivars().login_item.setTarget(Some(&this));
            uninstall_item.setTarget(Some(&this));
        }

        if let Some(button) = this.ivars().item.button(mtm) {
            unsafe {
                button.setTarget(Some(&this));
                button.setAction(Some(sel!(statusItemClicked:)));
            }
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        }
        this.refresh();
        this
    }

    /// Refreshes the icon and tooltip if the tap or Natural scrolling changed.
    pub fn sync(&self, has_tap: bool) {
        let natural = settings::natural_scrolling();
        let ivars = self.ivars();
        let tap_changed = ivars.has_tap.replace(has_tap) != has_tap;
        let natural_changed = ivars.natural.replace(natural) != natural;
        if tap_changed || natural_changed {
            self.refresh();
        }
    }

    fn toggle(&self) {
        settings::set_enabled(!settings::is_enabled());
        self.refresh();
    }

    /// Syncs the icon, tooltip and menu with the current state.
    fn refresh(&self) {
        let ivars = self.ivars();
        let enabled = settings::is_enabled();
        let has_tap = ivars.has_tap.get();
        let natural = ivars.natural.get();
        let (status, tooltip) = match (enabled, has_tap, natural) {
            (false, _, _) => (ns_string!("Flipy is Off"), ns_string!("Flipy: Off")),
            (true, false, _) => (
                ns_string!("Flipy is On (needs Accessibility permission)"),
                ns_string!("Flipy: On (needs Accessibility permission)"),
            ),
            // Mice already scroll classic, so there is nothing to reverse.
            (true, true, false) => (
                ns_string!("Flipy is On (idle: Natural scrolling is off)"),
                ns_string!("Flipy: On (idle: Natural scrolling is off)"),
            ),
            (true, true, true) => (ns_string!("Flipy is On"), ns_string!("Flipy: On")),
        };
        ivars.status_line.setTitle(status);
        ivars.grant_item.setHidden(has_tap);
        let variant = if has_tap {
            icon::Variant::Normal
        } else {
            icon::Variant::NeedsPermission
        };
        if let Some(button) = ivars.item.button(self.mtm()) {
            button.setImage(Some(&icon::penguin(variant)));
            // Dims the template image when off.
            button.setAppearsDisabled(!enabled);
            button.setToolTip(Some(tooltip));
        }
    }

    fn refresh_login_item(&self) {
        // Read from SMAppService each time: the user can change it in System Settings.
        let state = if login_item::status() == Status::Enabled {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        };
        self.ivars().login_item.setState(state);
    }

    fn ask_for_login_approval(&self) {
        self.alert(
            "Approve Flipy in System Settings",
            &NSString::from_str(
                "Turn on Flipy in System Settings > General > Login Items. \
                 Flipy will open that pane for you.",
            ),
        );
        login_item::open_settings();
    }

    fn confirm_uninstall(&self) -> bool {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(ns_string!("Uninstall Flipy?"));
        alert.setInformativeText(ns_string!(
            "This removes Flipy's Accessibility permission, Launch at Login and saved \
             settings, moves the app to the Trash, and quits. Your mouse goes back to \
             the system scroll direction."
        ));
        let uninstall = alert.addButtonWithTitle(ns_string!("Uninstall"));
        uninstall.setHasDestructiveAction(true);
        // The first button answers Return by default; require a real click.
        uninstall.setKeyEquivalent(ns_string!(""));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        self.run_modal(&alert) == NSAlertFirstButtonReturn
    }

    fn alert(&self, title: &str, message: &NSString) {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(message);
        self.run_modal(&alert);
    }

    fn run_modal(&self, alert: &NSAlert) -> NSModalResponse {
        // An accessory app isn't frontmost; without this the alert hides.
        // `activate` would be cleaner, but it needs macOS 14.
        #[allow(deprecated)]
        NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
        alert.runModal()
    }

    /// Pops the menu for this click only. Leaving it attached would make
    /// every left click open it too.
    fn show_menu(&self) {
        self.refresh();
        self.refresh_login_item();
        let ivars = self.ivars();
        ivars.item.setMenu(Some(&ivars.menu));
        if let Some(button) = ivars.item.button(self.mtm()) {
            unsafe { button.performClick(None) };
        }
        ivars.item.setMenu(None);
    }
}

fn menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<objc2::runtime::Sel>,
) -> Retained<NSMenuItem> {
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            ns_string!(""),
        )
    }
}
