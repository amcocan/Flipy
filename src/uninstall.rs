//! Removes everything Flipy leaves on the Mac: its login item, privacy
//! permissions, saved settings and the app itself.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use objc2::rc::Retained;
use objc2_foundation::{NSBundle, NSFileManager, NSHomeDirectory, NSString, NSUserDefaults, NSURL};

use crate::login_item;

/// The installed app that would be removed.
pub struct Installation {
    id: Retained<NSString>,
    app: Retained<NSURL>,
}

impl Installation {
    /// `None` unless running from a `.app`. Under `cargo run` the permission
    /// belongs to the terminal, so there is nothing of Flipy's to remove.
    pub fn current() -> Option<Self> {
        let bundle = NSBundle::mainBundle();
        let id = bundle.bundleIdentifier()?;
        let app = bundle.bundleURL();
        let is_app = app.pathExtension().is_some_and(|e| e.to_string() == "app");
        // An empty ID would make `tccutil` reset every app on the Mac.
        (is_app && !id.is_empty()).then_some(Self { id, app })
    }

    /// Removes everything, carrying on past failures. Returns what is left
    /// for the user to do by hand. Drop the event tap first: revoking
    /// Accessibility under a live one can stall input.
    pub fn remove(&self) -> Vec<String> {
        let mut left = Vec::new();

        if login_item::status() != login_item::Status::Disabled && login_item::unregister().is_err()
        {
            left.push("Remove Flipy in System Settings > General > Login Items.".into());
        }

        // Before the app moves: tccutil looks the ID up among installed apps.
        if !self.reset_permissions() {
            left.push(
                "Remove Flipy in System Settings > Privacy & Security > Accessibility.".into(),
            );
        }

        self.remove_settings();

        let trashed =
            NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&self.app, None);
        if let Err(err) = trashed {
            debug_log!("trash failed: {}", err.localizedDescription());
            left.push("Move Flipy.app to the Trash.".into());
        }
        left
    }

    fn remove_settings(&self) {
        let defaults = NSUserDefaults::standardUserDefaults();
        defaults.removePersistentDomainForName(&self.id);
        let file = format!("Library/Preferences/{}.plist", self.id);
        delete_empty_plist_later(&Path::new(&NSHomeDirectory().to_string()).join(file));
    }

    /// Clears every privacy decision macOS has stored for Flipy's ID.
    fn reset_permissions(&self) -> bool {
        let output = Command::new("/usr/bin/tccutil")
            .args(["reset", "All", &self.id.to_string()])
            .output();
        debug_log!("tccutil: {:?}", output);
        output.is_ok_and(|o| o.status.success())
    }
}

/// macOS writes an empty settings file about ten seconds after the settings
/// are removed, when Flipy has already quit. Leaves a small shell process
/// behind to delete it, unless a new install has saved settings by then.
fn delete_empty_plist_later(file: &Path) {
    const EMPTY_PLIST_BYTES: &str = "42";
    let script = r#"sleep 20; [ "$(stat -f %z "$1")" = "$2" ] && rm -f "$1""#;
    let result = Command::new("/bin/sh")
        .args(["-c", script, "sh"])
        .arg(file)
        .arg(EMPTY_PLIST_BYTES)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Its own group, so it isn't stopped along with Flipy.
        .process_group(0)
        .spawn();
    debug_log!("settings cleanup: {:?}", result);
}
