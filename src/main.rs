/// Logs to stderr when `FLIPY_DEBUG=1`. Arguments are not evaluated otherwise.
macro_rules! debug_log {
    ($($arg:tt)*) => {
        if $crate::debug_enabled() {
            eprintln!("[flipy] {}", format_args!($($arg)*));
        }
    };
}

mod classify;
mod event_tap;
mod icon;
mod login_item;
mod permissions;
mod settings;
mod status_item;

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::OnceLock;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_core_graphics::CGPreflightListenEventAccess;
use objc2_foundation::{
    ns_string, NSDistributedNotificationCenter, NSNotification, NSOperationQueue, NSTimer,
};

use event_tap::EventTap;

/// How often to re-check Accessibility trust and Natural scrolling.
const HOUSEKEEPING_INTERVAL: f64 = 2.0;

fn debug_enabled() -> bool {
    static DEBUG: OnceLock<bool> = OnceLock::new();
    *DEBUG.get_or_init(|| std::env::var_os("FLIPY_DEBUG").is_some_and(|v| v == "1"))
}

fn main() {
    let mtm = MainThreadMarker::new().expect("Flipy must start on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    // Menu-bar only: no Dock icon, no app-switcher entry.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    settings::load();
    let controller = status_item::StatusController::new(mtm);

    let trusted = permissions::check_and_prompt();
    debug_log!(
        "accessibility={} input_monitoring={} natural={} enabled={}",
        trusted,
        CGPreflightListenEventAccess(),
        settings::natural_scrolling(),
        settings::is_enabled(),
    );
    let tap = RefCell::new(if trusted { EventTap::install() } else { None });
    controller.sync(tap.borrow().is_some());

    // Picks up a granted (or revoked) permission without a relaunch, and
    // backs up the Natural scrolling notification below.
    let housekeeping = RcBlock::new(move |_timer: NonNull<NSTimer>| {
        let trusted = permissions::is_trusted();
        let mut tap = tap.borrow_mut();
        if trusted && tap.is_none() {
            *tap = EventTap::install();
        } else if !trusted && tap.is_some() {
            debug_log!("accessibility revoked");
            *tap = None;
        }
        if settings::refresh_natural_scrolling() {
            debug_log!("natural={}", settings::natural_scrolling());
        }
        controller.sync(tap.is_some());
    });
    let _timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            HOUSEKEEPING_INTERVAL,
            true,
            &housekeeping,
        )
    };

    // System Settings posts this when the Natural scrolling switch flips.
    let on_direction_change = RcBlock::new(|_note: NonNull<NSNotification>| {
        if settings::refresh_natural_scrolling() {
            debug_log!("natural={}", settings::natural_scrolling());
        }
    });
    let _observer = unsafe {
        NSDistributedNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(ns_string!("SwipeScrollDirectionDidChangeNotification")),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &on_direction_change,
        )
    };

    app.run();
}
