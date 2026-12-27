//! Launch at Login through `SMAppService.mainApp` (macOS 13+). Only works
//! from a signed `.app` bundle, not from `cargo run`.

use objc2::rc::Retained;
use objc2_foundation::NSError;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Enabled,
    /// Registered, but the user must still allow it in Login Items.
    RequiresApproval,
    Disabled,
}

pub fn status() -> Status {
    match unsafe { SMAppService::mainAppService().status() } {
        SMAppServiceStatus::Enabled => Status::Enabled,
        SMAppServiceStatus::RequiresApproval => Status::RequiresApproval,
        _ => Status::Disabled,
    }
}

pub fn register() -> Result<(), Retained<NSError>> {
    unsafe { SMAppService::mainAppService().registerAndReturnError() }
}

pub fn unregister() -> Result<(), Retained<NSError>> {
    unsafe { SMAppService::mainAppService().unregisterAndReturnError() }
}

/// Opens System Settings > General > Login Items.
pub fn open_settings() {
    unsafe { SMAppService::openSystemSettingsLoginItems() }
}
