//! Accessibility permission, which the active event tap requires.

use objc2_app_kit::NSWorkspace;
use objc2_application_services::{
    kAXTrustedCheckOptionPrompt, AXIsProcessTrusted, AXIsProcessTrustedWithOptions,
};
use objc2_core_foundation::{kCFBooleanTrue, CFBoolean, CFDictionary, CFString};
use objc2_foundation::{ns_string, NSURL};

/// Checks trust and, if untrusted, has macOS show its permission prompt.
/// The prompt is asynchronous; poll `is_trusted` afterwards.
pub fn check_and_prompt() -> bool {
    let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
    let Some(yes) = (unsafe { kCFBooleanTrue }) else {
        return is_trusted();
    };
    let options = CFDictionary::<CFString, CFBoolean>::from_slices(&[key], &[yes]);
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
}

pub fn is_trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// Opens System Settings > Privacy & Security > Accessibility.
pub fn open_settings() {
    let url =
        ns_string!("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility");
    if let Some(url) = NSURL::URLWithString(url) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}
