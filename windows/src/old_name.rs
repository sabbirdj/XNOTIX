//! Until version 0.9 this was called Phone Notify. Its settings move along, and its widget makes room.

use crate::install::leads_to;
use crate::settings::{RUN_KEY, Settings};
use crate::win::{self, wide};
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::UI::Shell::*;
use windows::core::{PCWSTR, w};

/// What the phone app said when it had the old name.
pub const PROTOCOL: &str = "phone-notify-v2";
pub const CLASS: PCWSTR = w!("PhoneNotify");
const NAME: &str = "Phone Notify";
const EXE: &str = "PhoneNotify.exe";
const APK: &str = "Phone Notify.apk";
const LINK: &str = "Phone Notify.lnk";

/// The title of the old widget's hidden window.
pub fn title(port: u16) -> Vec<u16> {
    wide(&format!("PhoneNotify-{port}"))
}

/// Where the old one put everything.
#[derive(Clone)]
pub struct OldPlaces {
    start_menu: PathBuf,
    desktop: PathBuf,
    data: PathBuf,
    run_key: String,
    entry_key: String,
}

impl OldPlaces {
    pub fn new(test: Option<&Path>) -> Self {
        match test {
            Some(folder) => Self {
                start_menu: folder.join("start menu"),
                desktop: folder.join("desktop"),
                data: folder.join("data"),
                run_key: r"Software\Phone Notify test\Run".into(),
                entry_key: r"Software\Phone Notify test\Uninstall\PhoneNotify".into(),
            },
            None => Self {
                start_menu: win::known_folder(&FOLDERID_Programs),
                desktop: win::known_folder(&FOLDERID_Desktop),
                data: win::known_folder(&FOLDERID_RoamingAppData).join(NAME),
                run_key: RUN_KEY.into(),
                entry_key: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PhoneNotify".into(),
            },
        }
    }

    /// Where it's installed, if it is.
    pub fn folder(&self) -> Option<PathBuf> {
        win::registry_text(&self.entry_key, "InstallLocation").map(PathBuf::from).filter(|folder| folder.join(EXE).is_file())
    }

    pub fn exe(&self) -> Option<PathBuf> {
        Some(self.folder()?.join(EXE))
    }

    pub fn starts_with_windows(&self) -> bool {
        win::registry_text(&self.run_key, NAME).is_some()
    }

    pub fn has_desktop_link(&self) -> bool {
        self.desktop.join(LINK).is_file()
    }

    /// Copies the settings, unless there are some under the new name. The phone app is a new one too, so it
    /// has to be paired once more.
    pub fn adopt_settings(&self, data: &Path) {
        if data.join("settings.json").exists() || !self.data.join("settings.json").is_file() {
            return;
        }
        let mut settings = Settings::load(&self.data);
        settings.has_paired = false;
        settings.save_in(data);
    }

    /// Takes the old widget off the PC. It must not run anymore, and its settings must have been copied.
    pub fn remove(&self, data: &Path) {
        let Some(folder) = self.folder() else { return };
        let exe = folder.join(EXE);
        if crate::install::patiently(|| fs::remove_file(&exe)).is_err() {
            return; // It stays in Windows' list of apps, where it can be removed later.
        }
        let _ = fs::remove_file(folder.join(APK));
        let _ = fs::remove_dir(&folder); // Only if it's empty.
        for link in [self.start_menu.join(LINK), self.desktop.join(LINK)] {
            if leads_to(&link, &exe) {
                let _ = fs::remove_file(link);
            }
        }
        // Another copy may have set itself to start with Windows.
        let ours = format!("\"{}\"", exe.display()).to_lowercase();
        if win::registry_text(&self.run_key, NAME).is_some_and(|command| command.to_lowercase().starts_with(&ours)) {
            win::set_registry_text(&self.run_key, NAME, None);
        }
        win::remove_registry_key(&self.entry_key);
        if data.join("settings.json").is_file() {
            let _ = fs::remove_file(self.data.join("settings.json"));
            let _ = fs::remove_dir(&self.data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_move_along_once() {
        let test = std::env::temp_dir().join(format!("xnotix-old-name-{}", std::process::id()));
        let (old, new) = (OldPlaces::new(Some(&test)), test.join("settings"));
        old.adopt_settings(&new);
        assert!(!new.exists(), "there was nothing to copy");

        let mut settings = Settings::load(&old.data);
        (settings.has_paired, settings.phone, settings.width) = (true, "Google Pixel 9".into(), 400.0);
        settings.rename_phone("My phone");
        let code = settings.code(None);
        old.adopt_settings(&new);
        let mut moved = Settings::load(&new);
        assert_eq!((moved.phone_name(), moved.width, moved.has_paired), ("My phone", 400.0, false));
        assert_eq!(moved.code(None), code, "the pairing code changed");

        // A second time it keeps what the new one has.
        moved.width = 500.0;
        moved.save();
        old.adopt_settings(&new);
        assert_eq!(Settings::load(&new).width, 500.0);
        fs::remove_dir_all(&test).unwrap();
    }
}
