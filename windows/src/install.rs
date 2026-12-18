//! Puts the widget on a PC, and takes it off again. Everything is for the current user only, so it
//! needs no administrator rights, except for the firewall.

use crate::firewall::{self, Answer};
use crate::old_name::{self, OldPlaces};
use crate::settings::{self, RUN_KEY, RUN_NAME, Settings};
use crate::win::{self, wide};
use std::fs;
use std::io::{self, ErrorKind};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR, PWSTR};

pub const EXE: &str = "XNOTIX.exe";
pub const APK: &str = "XNOTIX.apk";
pub const NAME: &str = "XNOTIX";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Where new versions come from.
pub const WEBSITE: &str = "xeroxviper.tech";
const LINK: &str = "XNOTIX.lnk";
const STILL_RUNS: &str = "XNOTIX is still running. Right-click its icon next to the clock, choose Quit, and then try again.";

/// The files that are inside the setup program.
pub struct Payload {
    pub exe: &'static [u8],
    pub apk: &'static [u8],
}

impl Payload {
    pub fn megabytes(&self) -> f64 {
        (self.exe.len() + self.apk.len()) as f64 / 1_000_000.0
    }
}

/// Where everything goes. A test has its own places, so it never touches a real installation.
#[derive(Clone)]
pub struct Places {
    pub folder: PathBuf,
    start_menu: PathBuf,
    desktop: PathBuf,
    pub data: PathBuf,
    run_key: String,
    entry_key: String,
    pub port: u16,
    pub test: Option<PathBuf>,
    /// What's there from when it had another name.
    pub old: OldPlaces,
}

impl Places {
    pub fn new(test: Option<&Path>) -> Self {
        let mut places = match test {
            Some(folder) => Self {
                folder: folder.join("programs").join(NAME),
                start_menu: folder.join("start menu"),
                desktop: folder.join("desktop"),
                data: folder.join("settings"),
                run_key: r"Software\XNOTIX test\Run".into(),
                entry_key: r"Software\XNOTIX test\Uninstall\XNOTIX".into(),
                port: 45999,
                test: Some(folder.to_owned()),
                old: OldPlaces::new(test),
            },
            None => Self {
                folder: win::known_folder(&FOLDERID_UserProgramFiles).join(NAME),
                start_menu: win::known_folder(&FOLDERID_Programs),
                desktop: win::known_folder(&FOLDERID_Desktop),
                data: win::known_folder(&FOLDERID_RoamingAppData).join(NAME),
                run_key: RUN_KEY.into(),
                entry_key: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\XNOTIX".into(),
                port: crate::phone::DEFAULT_PORT,
                test: None,
                old: OldPlaces::new(None),
            },
        };
        // An update goes where the widget already is.
        if let Some(folder) = places.installed_folder() {
            places.folder = folder;
        } else if let Some(next_to) = places.old.folder().and_then(|old| Some(old.parent()?.join(NAME))) {
            places.folder = next_to;
        }
        places
    }

    pub fn exe(&self) -> PathBuf {
        self.folder.join(EXE)
    }

    pub fn apk(&self) -> PathBuf {
        self.folder.join(APK)
    }

    fn installed_folder(&self) -> Option<PathBuf> {
        win::registry_text(&self.entry_key, "InstallLocation").map(PathBuf::from).filter(|folder| folder.join(EXE).is_file())
    }

    /// The version that's installed now.
    pub fn installed_version(&self) -> Option<String> {
        self.installed_folder()?;
        win::registry_text(&self.entry_key, "DisplayVersion")
    }

    pub fn starts_with_windows(&self) -> bool {
        win::registry_text(&self.run_key, RUN_NAME).is_some()
    }

    pub fn has_desktop_link(&self) -> bool {
        self.desktop.join(LINK).is_file()
    }

    /// The options that make a test copy of the widget use the test's places.
    fn options(&self) -> Vec<String> {
        let Some(test) = &self.test else { return vec![] };
        let (port, data, test) = (self.port.to_string(), test.join("settings").display().to_string(), test.display().to_string());
        ["--local", "--at", "-1400,0", "--port", &port, "--data", &data, "--test", &test].map(String::from).to_vec()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choices {
    pub startup: bool,
    pub desktop: bool,
    pub firewall: bool,
    /// Whether the widget looks for new versions by itself. None if that wasn't asked now.
    pub updates: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Closing,
    Copying,
    Entering,
    /// Windows asks the user about the firewall.
    Asking,
}

#[derive(Clone, Debug)]
pub struct Report {
    /// None if it wasn't asked.
    pub firewall: Option<Answer>,
    pub was_running: bool,
}

/// Compares the numbers, so that 0.10 is newer than 0.9.
pub fn is_newer(version: &str, than: &str) -> bool {
    let numbers = |text: &str| text.split('.').map(|part| part.parse().unwrap_or(0)).collect::<Vec<u32>>();
    numbers(version) > numbers(than)
}

// Installing

pub fn install(places: &Places, payload: &Payload, choices: Choices, owner: HWND, tell: &dyn Fn(Step)) -> Result<Report, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    tell(Step::Closing);
    let running = close_running(places.port)?.or(close_old(places.port)?);
    tell(Step::Copying);
    if let Err(problem) = copy(places, payload) {
        // What was there before still works.
        if let Some(old) = running.filter(|old| old.is_file()) {
            start_exe(places, &old, true);
        }
        return Err(problem);
    }

    tell(Step::Entering);
    places.old.adopt_settings(&places.data);
    if choices.updates.is_some() {
        let mut settings = Settings::load(&places.data);
        settings.check_updates = choices.updates;
        settings.save();
    }
    let exe = places.exe();
    let startup = choices.startup.then(|| settings::start_command(&exe));
    win::set_registry_text(&places.run_key, RUN_NAME, startup.as_deref());
    enter(places, payload);
    let _ = fs::create_dir_all(&places.start_menu);
    make_link(&places.start_menu.join(LINK), &exe).map_err(|e| format!("The widget is installed, but not its entry in the Start menu: {}", e.message()))?;
    let desktop = places.desktop.join(LINK);
    if choices.desktop {
        let _ = fs::create_dir_all(&places.desktop);
        let _ = make_link(&desktop, &exe);
    } else if leads_to(&desktop, &exe) {
        let _ = fs::remove_file(&desktop);
    }

    let mut answer = None;
    if choices.firewall && places.test.is_none() && !firewall::is_allowed(&exe) {
        tell(Step::Asking);
        answer = Some(std::env::current_exe().map_or(Answer::Failed, |program| firewall::ask(owner, &program, true, &exe)));
    }
    places.old.remove(&places.data);
    Ok(Report { firewall: answer, was_running: running.is_some() })
}

/// In words that say what to do.
fn explain(error: &io::Error, path: &Path) -> String {
    match error.kind() {
        ErrorKind::PermissionDenied => format!("Windows doesn't allow writing to {}. Choose another folder, or close what's using it.", path.display()),
        ErrorKind::StorageFull => "There isn't enough room on this drive. Make some room, or choose another folder.".into(),
        ErrorKind::NotFound => format!("{} isn't there anymore. Choose another folder.", path.display()),
        _ => format!("Can't write to {}: {error}", path.display()),
    }
}

/// The files only differ in their endings, so those stay in the name.
fn part_of(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".new");
    name.into()
}

/// First writes every file next to the old one, then swaps them. So a full drive can't leave half a widget.
fn copy(places: &Places, payload: &Payload) -> Result<(), String> {
    let files = [(places.apk(), payload.apk), (places.exe(), payload.exe)];
    let problem = |e: io::Error| explain(&e, &places.folder);
    fs::create_dir_all(&places.folder).map_err(problem)?;
    let result = files
        .iter()
        .try_for_each(|(file, data)| fs::write(part_of(file), data))
        .and_then(|_| files.iter().try_for_each(|(file, _)| patiently(|| fs::rename(part_of(file), file))));
    if result.is_err() {
        for (file, _) in &files {
            let _ = fs::remove_file(part_of(file));
        }
        let _ = fs::remove_dir(&places.folder); // Only if it's empty.
    }
    result.map_err(problem)
}

/// A virus scanner can hold on to a file for a moment.
pub fn patiently(mut work: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..15 {
        match work() {
            Err(error) if error.kind() == ErrorKind::PermissionDenied || error.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32) => std::thread::sleep(Duration::from_millis(200)),
            result => return result,
        }
    }
    work()
}

/// Windows' list of installed apps.
fn enter(places: &Places, payload: &Payload) {
    let exe = places.exe().display().to_string();
    let test = places.test.as_ref().map_or(String::new(), |t| format!(" --test \"{}\"", t.display()));
    let uninstall = format!("\"{exe}\" --uninstall{test}");
    let text = [
        ("DisplayName", NAME),
        ("DisplayVersion", VERSION),
        ("DisplayIcon", &exe),
        ("Publisher", NAME),
        ("InstallLocation", &places.folder.display().to_string()),
        ("UninstallString", &uninstall),
        ("QuietUninstallString", &format!("{uninstall} --silent")),
    ];
    for (name, value) in text {
        win::set_registry_text(&places.entry_key, name, Some(value));
    }
    win::set_registry_number(&places.entry_key, "EstimatedSize", (payload.megabytes() * 1000.0 / 1.024) as u32);
    win::set_registry_number(&places.entry_key, "NoModify", 1);
    win::set_registry_number(&places.entry_key, "NoRepair", 1);
}

// Shortcuts

fn make_link(file: &Path, exe: &Path) -> windows::core::Result<()> {
    let (file, folder, exe) = (wide(&file.to_string_lossy()), wide(&exe.parent().unwrap_or(exe).to_string_lossy()), wide(&exe.to_string_lossy()));
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(exe.as_ptr()))?;
        link.SetWorkingDirectory(PCWSTR(folder.as_ptr()))?;
        link.SetDescription(windows::core::w!("Your phone's notifications on your desktop"))?;
        link.cast::<IPersistFile>()?.Save(PCWSTR(file.as_ptr()), true)
    }
}

/// Somebody can have made a shortcut with the same name to another copy. That one stays.
pub fn leads_to(file: &Path, exe: &Path) -> bool {
    let file = wide(&file.to_string_lossy());
    let mut target = [0u16; 1024];
    let mut read = || unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(PCWSTR(file.as_ptr()), STGM_READ)?;
        link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
    };
    read().is_ok() && win::is_same(Path::new(&from_wide(&target)), exe)
}

fn from_wide(text: &[u16]) -> String {
    String::from_utf16_lossy(&text[..text.iter().position(|c| *c == 0).unwrap_or(text.len())])
}

// The running widget

/// Ends the running widget, after it has saved. Returns where it was started from.
fn close_running(port: u16) -> Result<Option<PathBuf>, String> {
    close(win::CLASS, &win::title(port))
}

fn close_old(port: u16) -> Result<Option<PathBuf>, String> {
    close(old_name::CLASS, &old_name::title(port)).map_err(|_| STILL_RUNS.replace(NAME, "Phone Notify"))
}

fn close(class: PCWSTR, title: &[u16]) -> Result<Option<PathBuf>, String> {
    unsafe {
        let Ok(window) = FindWindowW(class, PCWSTR(title.as_ptr())) else { return Ok(None) };
        let mut process = 0;
        let thread = GetWindowThreadProcessId(window, Some(&mut process));
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, process) else { return Err(STILL_RUNS.into()) };
        let (mut path, mut length) = ([0u16; 1024], 1024);
        let _ = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);

        let mut answer = 0;
        SendMessageTimeoutW(window, win::WM_LEAVE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 3_000, Some(&mut answer));
        if answer != 1 {
            // Versions before 0.7 don't know this message. Windows' own message for shutting down makes
            // them save, and then their loop can end.
            SendMessageTimeoutW(window, WM_ENDSESSION, WPARAM(1), LPARAM(0), SMTO_ABORTIFHUNG, 3_000, None);
            let icon = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..Default::default() };
            let _ = Shell_NotifyIconW(NIM_DELETE, &icon);
            let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let ended = WaitForSingleObject(process, 6_000) == WAIT_OBJECT_0;
        let _ = CloseHandle(process);
        if ended { Ok(Some(PathBuf::from(from_wide(&path)))) } else { Err(STILL_RUNS.into()) }
    }
}

fn start_exe(places: &Places, exe: &Path, hidden: bool) {
    let mut command = Command::new(exe);
    command.args(places.options());
    if hidden {
        command.arg("--hidden");
    }
    let _ = command.spawn();
}

/// Starts the installed widget.
pub fn start(places: &Places, hidden: bool) {
    if unsafe { IsUserAnAdmin() }.as_bool() && places.test.is_none() {
        // Explorer starts it without the administrator rights that somebody gave the setup program.
        let _ = Command::new("explorer.exe").arg(places.start_menu.join(LINK)).spawn();
    } else {
        start_exe(places, &places.exe(), hidden);
    }
}

// Removing

/// The firewall comes first, because asking needs the installed program. Without an `owner` nobody is there to answer.
pub fn remove(places: &Places, with_data: bool, owner: Option<HWND>, tell: &dyn Fn(Step)) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let exe = places.exe();
    tell(Step::Closing);
    close_running(places.port)?;
    if places.test.is_none() && exe.is_file() && firewall::has_rules(&exe) {
        tell(Step::Asking);
        // Without permission the rule stays. It does nothing once the program is gone.
        match owner {
            Some(owner) => _ = firewall::ask(owner, &exe, false, &exe),
            // Only works if this already runs as administrator.
            None => _ = firewall::helper("forget", &exe),
        }
    }

    tell(Step::Copying);
    if exe.is_file() {
        patiently(|| fs::remove_file(&exe)).map_err(|_| format!("{} is still in use. Close XNOTIX and try again.", exe.display()))?;
    }
    for file in [places.apk(), part_of(&places.apk()), part_of(&exe)] {
        let _ = fs::remove_file(file);
    }
    // Only if it's empty, so that nothing else is ever lost.
    let _ = fs::remove_dir(&places.folder);

    tell(Step::Entering);
    for link in [places.start_menu.join(LINK), places.desktop.join(LINK)] {
        if leads_to(&link, &exe) {
            let _ = fs::remove_file(link);
        }
    }
    // Another copy of the widget may have set itself to start with Windows.
    if win::registry_text(&places.run_key, RUN_NAME).is_some_and(|command| win::starts(&command, &exe)) {
        win::set_registry_text(&places.run_key, RUN_NAME, None);
    }
    win::remove_registry_key(&places.entry_key);
    if with_data {
        for file in ["settings.json", "settings.part", "settings.damaged"] {
            let _ = fs::remove_file(places.data.join(file));
        }
        let _ = fs::remove_dir(&places.data);
    }
    Ok(())
}

const COPY: &str = "xnotix-uninstall-";
/// The widget gives this name to a setup program that it got from the website.
pub const UPDATE_COPY: &str = "xnotix-update-";

/// A program can't delete its own file while it runs. So a copy in the temporary folder does the work.
/// Returns false if this already is the copy.
pub fn continue_elsewhere(places: &Places, arguments: &[String]) -> bool {
    let Ok(here) = std::env::current_exe() else { return false };
    if !win::is_same(&here, &places.exe()) {
        return false;
    }
    let copy = std::env::temp_dir().join(format!("{COPY}{}.exe", std::process::id()));
    if fs::copy(&here, &copy).is_err() {
        return false;
    }
    match Command::new(&copy).args(arguments).spawn() {
        Ok(child) => {
            let _ = unsafe { AllowSetForegroundWindow(child.id()) };
            true
        }
        Err(_) => false,
    }
}

/// The last thing that a program in the temporary folder does: a hidden command line tries to delete it until it
/// has ended. The name has no spaces, and the folder isn't part of the command, so nothing in a path can be
/// misread. Programs with any other name stay.
pub fn erase_copy() {
    let Ok(here) = std::env::current_exe() else { return };
    let (Some(folder), Some(name)) = (here.parent(), here.file_name().and_then(|n| n.to_str())) else { return };
    let number = name.strip_prefix(COPY).or(name.strip_prefix(UPDATE_COPY)).and_then(|rest| rest.strip_suffix(".exe"));
    if !number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        return;
    }
    let delete = format!("/d /c for /l %i in (1,1,15) do @(del {name} 2>nul & if not exist {name} exit & ping -n 2 127.0.0.1 >nul)");
    let _ = Command::new("cmd.exe").raw_arg(delete).current_dir(folder).creation_flags(CREATE_NO_WINDOW.0).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, PoisonError};

    /// They share the entries of an installation with the old name.
    static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn versions_are_numbers() {
        assert!(is_newer("0.10.0", "0.9.3") && is_newer("1.0", "0.99.99"));
        assert!(!is_newer("0.7.0", "0.7.0") && !is_newer("0.6.1", "0.7.0"));
    }

    /// Installs, updates and removes in a folder of its own, without starting anything.
    #[test]
    fn installs_and_removes() {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let test = std::env::temp_dir().join(format!("xnotix-install-{}", std::process::id()));
        let mut places = Places::new(Some(&test));
        // Different from the one that the whole program is tested with.
        (places.run_key, places.entry_key, places.port) = (r"Software\XNOTIX unit test\Run".into(), r"Software\XNOTIX unit test\Uninstall\XNOTIX".into(), 45998);
        let payload = Payload { exe: b"one", apk: b"app" };
        let choices = Choices { startup: true, desktop: true, firewall: true, updates: Some(true) };
        let steps = std::cell::RefCell::new(vec![]);
        let report = install(&places, &payload, choices, HWND::default(), &|step| steps.borrow_mut().push(step)).unwrap();
        assert!(!report.was_running && report.firewall.is_none());
        assert_eq!(*steps.borrow(), [Step::Closing, Step::Copying, Step::Entering]);
        assert_eq!(fs::read(places.exe()).unwrap(), b"one");
        assert_eq!(fs::read(places.apk()).unwrap(), b"app");
        assert!(places.starts_with_windows() && places.has_desktop_link());
        assert!(leads_to(&places.start_menu.join(LINK), &places.exe()) && !leads_to(&places.start_menu.join(LINK), Path::new(r"C:\other.exe")));
        assert_eq!(places.installed_version().as_deref(), Some(VERSION));
        assert_eq!(Settings::load(&places.data).check_updates, Some(true));

        // An update with other choices.
        let payload = Payload { exe: b"two", apk: b"app" };
        install(&places, &payload, Choices { startup: false, desktop: false, firewall: false, updates: None }, HWND::default(), &|_| {}).unwrap();
        assert_eq!(fs::read(places.exe()).unwrap(), b"two");
        assert_eq!(Settings::load(&places.data).check_updates, Some(true), "what was said before stays");
        assert!(!places.starts_with_windows() && !places.has_desktop_link());
        assert!(fs::read_dir(&places.folder).unwrap().count() == 2, "leaves parts behind");

        // Removing keeps the settings, files of the user and the startup entry of another copy.
        fs::create_dir_all(&places.data).unwrap();
        fs::write(places.data.join("settings.json"), "{}").unwrap();
        fs::write(places.folder.join("mine.txt"), "mine").unwrap();
        win::set_registry_text(&places.run_key, RUN_NAME, Some(r#""C:\other\XNOTIX.exe" --hidden"#));
        remove(&places, false, None, &|_| {}).unwrap();
        assert!(!places.exe().exists() && !places.apk().exists() && !places.start_menu.join(LINK).exists());
        assert!(places.folder.join("mine.txt").exists() && places.data.join("settings.json").exists() && places.starts_with_windows());
        assert!(places.installed_version().is_none());

        // Once more, with the settings.
        fs::remove_file(places.folder.join("mine.txt")).unwrap();
        install(&places, &payload, choices, HWND::default(), &|_| {}).unwrap();
        remove(&places, true, None, &|_| {}).unwrap();
        assert!(!places.folder.exists() && !places.data.exists() && !places.starts_with_windows());

        win::remove_registry_key(r"Software\XNOTIX unit test");
        fs::remove_dir_all(&test).unwrap();
    }

    /// The widget with the old name goes, and everything that was set stays.
    #[test]
    fn replaces_the_old_name() {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let test = std::env::temp_dir().join(format!("xnotix-renamed-{}", std::process::id()));
        let (run, entry) = (r"Software\Phone Notify test\Run", r"Software\Phone Notify test\Uninstall\PhoneNotify");
        let old = test.join("apps").join("Phone Notify");
        let (exe, link) = (old.join("PhoneNotify.exe"), test.join("start menu").join("Phone Notify.lnk"));
        for folder in [&old, &test.join("start menu"), &test.join("data")] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::write(&exe, "old").unwrap();
        fs::write(old.join("Phone Notify.apk"), "old").unwrap();
        fs::write(test.join("data").join("settings.json"), r#"{"HasPaired":true,"Width":400.0,"Phone":"Pixel"}"#).unwrap();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        make_link(&link, &exe).unwrap();
        win::set_registry_text(entry, "InstallLocation", Some(&old.display().to_string()));
        win::set_registry_text(run, "Phone Notify", Some(&format!("\"{}\" --hidden", exe.display())));

        let mut places = Places::new(Some(&test));
        assert_eq!(places.folder, test.join("apps").join(NAME), "it goes next to the old one");
        assert!(places.old.starts_with_windows() && places.installed_version().is_none());
        (places.run_key, places.entry_key, places.port) = (r"Software\XNOTIX rename test\Run".into(), r"Software\XNOTIX rename test\Uninstall\XNOTIX".into(), 45996);
        install(&places, &Payload { exe: b"new", apk: b"app" }, Choices { startup: true, desktop: false, firewall: false, updates: Some(false) }, HWND::default(), &|_| {}).unwrap();
        assert!(places.exe().is_file() && places.start_menu.join(LINK).is_file() && places.starts_with_windows());
        assert!(!old.exists() && !link.exists() && !test.join("data").exists());
        assert!(win::registry_text(entry, "InstallLocation").is_none() && win::registry_text(run, "Phone Notify").is_none());
        let text = fs::read_to_string(places.data.join("settings.json")).unwrap();
        assert!(text.contains("\"Width\": 400") && text.contains("Pixel") && text.contains("\"HasPaired\": false") && text.contains("\"CheckUpdates\": false"), "{text}");

        win::remove_registry_key(r"Software\XNOTIX rename test");
        win::remove_registry_key(r"Software\Phone Notify test");
        fs::remove_dir_all(&test).unwrap();
    }

    #[test]
    fn says_why_it_cannot_write() {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let test = std::env::temp_dir().join(format!("xnotix-blocked-{}", std::process::id()));
        fs::create_dir_all(&test).unwrap();
        fs::write(test.join("programs"), "a file where the folder should be").unwrap();
        let mut places = Places::new(Some(&test));
        places.port = 45997;
        places.entry_key = r"Software\XNOTIX blocked test".into();
        places.folder = test.join("programs").join(NAME);
        let choices = Choices { startup: false, desktop: false, firewall: false, updates: Some(true) };
        let error = install(&places, &Payload { exe: b"", apk: b"" }, choices, HWND::default(), &|_| {}).unwrap_err();
        assert!(error.contains("programs"), "{error}");
        assert!(places.installed_version().is_none());
        fs::remove_dir_all(&test).unwrap();
    }
}
