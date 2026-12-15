//! Puts the widget into the user's own folders, and takes it out again. Needs no administrator rights.
//! Packages for a whole PC bring the same files, but to other places.

use crate::sys;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Where new versions come from.
pub const WEBSITE: &str = "xeroxviper.tech";

/// Where everything goes. A test has its own places, so it never touches a real installation.
#[derive(Clone)]
pub struct Places {
    programs: PathBuf,
    share: PathBuf,
}

impl Places {
    pub fn new(test: Option<&Path>) -> Self {
        match test {
            Some(folder) => Self { programs: folder.join("bin"), share: folder.join("share") },
            None => Self { programs: sys::home().join(".local/bin"), share: sys::data_folder() },
        }
    }

    pub fn exe(&self) -> PathBuf {
        self.programs.join("xnotix")
    }

    fn entry(&self) -> PathBuf {
        self.share.join("applications/xnotix.desktop")
    }

    fn icon(&self) -> PathBuf {
        self.share.join("icons/hicolor/256x256/apps/xnotix.png")
    }

    /// Copies the program that runs now, and tells the desktop about it.
    pub fn install(&self) -> io::Result<()> {
        let exe = self.exe();
        // Through this, the system still finds it if somebody has moved the file.
        replace(&exe, &std::fs::read("/proc/self/exe")?)?;
        for file in [self.entry(), self.icon()] {
            std::fs::create_dir_all(file.parent().unwrap_or(Path::new("/")))?;
        }
        std::fs::write(self.icon(), sys::icon_file())?;
        std::fs::write(self.entry(), entry(&exe.to_string_lossy()))?;
        self.tell_desktop();
        Ok(())
    }

    /// The settings stay.
    pub fn remove(&self) {
        for file in [self.entry(), self.icon(), self.exe()] {
            let _ = std::fs::remove_file(file);
        }
        self.tell_desktop();
    }

    fn tell_desktop(&self) {
        // Most desktops look by themselves. The others need this.
        sys::launch(Command::new("update-desktop-database").arg("-q").arg(self.share.join("applications")));
    }
}

/// Where the program that runs now is.
pub fn this_program() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?;
    // Linux says this after an update has put a new file there.
    let text = path.to_str().and_then(|text| text.strip_suffix(" (deleted)"));
    Some(text.map(PathBuf::from).filter(|p| p.exists()).unwrap_or(path))
}

/// Puts a program in the place of an older one, which can still be running.
pub fn replace(exe: &Path, data: &[u8]) -> io::Result<()> {
    std::fs::create_dir_all(exe.parent().unwrap_or(Path::new("/")))?;
    let part = exe.with_extension("part");
    std::fs::write(&part, data)?;
    std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))?;
    std::fs::rename(&part, exe).inspect_err(|_| drop(std::fs::remove_file(&part)))
}

/// What desktops need to know to show the program in their menus.
pub fn entry(exe: &str) -> String {
    const ENTRY: &str = include_str!("../assets/xnotix.desktop");
    ENTRY.replace("Exec=xnotix", &format!("Exec={}", sys::quoted(exe)))
}

/// Compares the numbers, so that 0.10 is newer than 0.9.
pub fn is_newer(version: &str, than: &str) -> bool {
    let numbers = |text: &str| text.split('.').map(|part| part.parse().unwrap_or(0)).collect::<Vec<u32>>();
    numbers(version) > numbers(than)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_versions() {
        assert!(is_newer("0.10.0", "0.9.5") && is_newer("1.0.0", "0.99.99") && is_newer("1.2.7", "1.2.6"));
        assert!(!is_newer("1.2.7", "1.2.7") && !is_newer("1.2.0", "1.10.0") && !is_newer("", "1.0"));
    }

    #[test]
    fn installs_and_removes() {
        let folder = std::env::temp_dir().join(format!("xnotix install {}", std::process::id()));
        let places = Places::new(Some(&folder));
        places.install().unwrap();
        places.install().unwrap(); // Over an older one.
        assert_eq!(places.exe().metadata().unwrap().permissions().mode() & 0o777, 0o755);
        let text = std::fs::read_to_string(places.entry()).unwrap();
        assert!(text.contains(&format!("Exec=\"{}\"\n", places.exe().display())) && text.contains("Icon=xnotix\n"), "{text}");
        places.remove();
        assert!(!places.exe().exists() && !places.entry().exists() && !places.icon().exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
