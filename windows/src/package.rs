//! What's different in the version from the Microsoft Store. It's the same program in a package that build-store.ps1
//! makes: Windows installs, updates and removes it, and its manifest opens the firewall and starts it after signing in.

use crate::win;
use std::sync::OnceLock;
use windows::ApplicationModel::Activation::ActivationKind;
use windows::ApplicationModel::{AppInstance, StartupTask, StartupTaskState};
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::core::{Result, h};

pub fn is_packaged() -> bool {
    static ANSWER: OnceLock<bool> = OnceLock::new();
    // With a package, Windows asks for room for its name.
    *ANSWER.get_or_init(|| unsafe { GetCurrentPackageFullName(&mut 0, None) } == ERROR_INSUFFICIENT_BUFFER)
}

/// Windows can't add "--startup" here, so it says it this way.
pub fn is_startup() -> bool {
    is_packaged() && AppInstance::GetActivatedEventArgs().and_then(|a| a.Kind()).is_ok_and(|kind| kind == ActivationKind::StartupTask)
}

/// The name is in the manifest too.
fn task() -> Result<StartupTask> {
    StartupTask::GetAsync(h!("XNOTIX"))?.join()
}

fn state() -> StartupTaskState {
    task().and_then(|t| t.State()).unwrap_or(StartupTaskState::Disabled)
}

pub fn starts_with_windows() -> bool {
    matches!(state(), StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy)
}

/// Once the user has switched it off in Windows, only Windows can switch it on again.
pub fn is_switched_off_in_windows() -> bool {
    is_packaged() && state() == StartupTaskState::DisabledByUser
}

pub fn set_starts_with_windows(on: bool) {
    if on && is_switched_off_in_windows() {
        return win::open_page("ms-settings:startupapps");
    }
    let _ = task().and_then(|t| if on { t.RequestEnableAsync()?.join().map(|_| ()) } else { t.Disable() });
}
