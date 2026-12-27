//! The persisted on/off switch and the system Natural scrolling setting.
//!
//! Both live in atomics because the event tap callback reads them on every
//! scroll event and must not touch preferences itself.

use std::sync::atomic::{AtomicBool, Ordering};

use objc2_core_foundation::{
    kCFPreferencesAnyApplication, CFPreferencesAppSynchronize, CFPreferencesGetAppBooleanValue,
    CFString,
};
use objc2_foundation::{ns_string, NSUserDefaults};

static ENABLED: AtomicBool = AtomicBool::new(true);
static NATURAL: AtomicBool = AtomicBool::new(true);

/// Loads both settings; call once at startup.
pub fn load() {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = ns_string!("Enabled");
    // Default is on, so only a stored value can turn it off.
    let enabled = defaults.objectForKey(key).is_none() || defaults.boolForKey(key);
    ENABLED.store(enabled, Ordering::Relaxed);
    refresh_natural_scrolling();
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
    NSUserDefaults::standardUserDefaults().setBool_forKey(enabled, ns_string!("Enabled"));
}

pub fn natural_scrolling() -> bool {
    NATURAL.load(Ordering::Relaxed)
}

/// Re-reads `com.apple.swipescrolldirection` from the global domain.
/// Returns true if the value changed.
pub fn refresh_natural_scrolling() -> bool {
    let any_app = unsafe { kCFPreferencesAnyApplication };
    CFPreferencesAppSynchronize(any_app);
    let key = CFString::from_static_str("com.apple.swipescrolldirection");
    let mut valid = 0;
    let value = unsafe { CFPreferencesGetAppBooleanValue(&key, any_app, &mut valid) };
    // An absent key means the macOS default, which is Natural.
    let natural = valid == 0 || value;
    NATURAL.swap(natural, Ordering::Relaxed) != natural
}
