//! What the desktop says: its theme, its wallpaper, whether the screen is locked. Every desktop keeps that
//! somewhere else, so this asks the one that's running.

use crate::x11::{Message, send};
use rustix::fs::inotify;
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zbus::proxy::MethodFlags;
use zbus::zvariant::OwnedValue;

// Folders

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into())
}

fn folder(name: &str, usual: &str) -> PathBuf {
    variable(name).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(usual))
}

pub fn config_folder() -> PathBuf {
    folder("XDG_CONFIG_HOME", ".config")
}

pub fn data_folder() -> PathBuf {
    folder("XDG_DATA_HOME", ".local/share")
}

/// Makes a folder that only this user can open. Notifications and the pairing code are nobody else's business.
pub fn private_folder(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
}

/// Writes a file that only this user can read. Replaces an older one in one step, so a power cut can't leave
/// half of it.
pub fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    let _ = std::fs::remove_file(&part); // It could be from somebody with other rights.
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part)?;
    file.write_all(data)?;
    file.sync_all()?;
    std::fs::rename(&part, path)
}

/// For things that are gone after the user has signed out. Nobody else can read it.
pub fn runtime_folder() -> PathBuf {
    let usual = PathBuf::from(format!("/run/user/{}", rustix::process::getuid().as_raw()));
    let folder = variable("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or(usual);
    if folder.is_dir() { folder } else { data_folder().join("xnotix") }
}

// Language and time

/// Such as "en-US".
pub fn language() -> String {
    let all = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|name| variable(name)).unwrap_or_default();
    let name = all.split(['.', '@']).next().unwrap_or_default().replace('_', "-");
    if name.len() < 2 || name == "POSIX" { "en-US".into() } else { name }
}

/// Whether times look like "11:00 PM" instead of "23:00".
pub fn has_twelve_hours() -> bool {
    const PLACES: [&str; 30] = [
        "US", "CA", "AU", "NZ", "PH", "IN", "BD", "PK", "LK", "NP", "EG", "SA", "JO", "AE", "KW", "QA", "BH", "OM", "YE", "IQ", "SY", "LB", "LY", "SD", "MY", "SG", "MX", "CO", "VE", "KR",
    ];
    if let Some(twelve) = info().twelve_hours {
        return twelve;
    }
    let name = ["LC_ALL", "LC_TIME", "LANG"].iter().find_map(|name| variable(name)).unwrap_or_default();
    let place = name.split(['.', '@']).next().and_then(|n| n.split('_').nth(1)).unwrap_or_default().to_owned();
    PLACES.contains(&place.as_str())
}

// What was found out

#[derive(Clone, Default, PartialEq)]
struct Info {
    is_light: bool,
    has_contrast: bool,
    has_no_animations: bool,
    twelve_hours: Option<bool>,
    wallpaper: Option<PathBuf>,
    /// Behind the wallpaper, or instead of it. 0xRRGGBB.
    color: Option<u32>,
}

static INFO: Mutex<Option<Info>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Info>> {
    INFO.lock().unwrap_or_else(PoisonError::into_inner)
}

fn info() -> Info {
    lock().clone().unwrap_or_default()
}

pub fn is_light_theme() -> bool {
    info().is_light
}

pub fn is_high_contrast() -> bool {
    info().has_contrast
}

pub fn animations_are_on() -> bool {
    !info().has_no_animations
}

pub fn wallpaper() -> Option<PathBuf> {
    info().wallpaper
}

pub fn background_color() -> u32 {
    info().color.unwrap_or(0x2C3E50)
}

/// Starts looking. Waits a little for the first answer, so that the widget doesn't change its colors right
/// after it has appeared.
pub fn start() {
    let (first, is_known) = mpsc::channel();
    let (again, asked) = mpsc::channel::<()>();
    watch_files(again.clone());
    std::thread::spawn(move || {
        let session = Connection::session().ok();
        watch_portal(session.clone(), again);
        loop {
            let new = read(session.as_ref());
            let has_changed = lock().replace(new.clone()).as_ref() != Some(&new);
            if first.send(()).is_err() && has_changed {
                send(Message::DesktopChanged);
            }
            if asked.recv().is_err() {
                return;
            }
            // Desktops change several things at once.
            std::thread::sleep(Duration::from_millis(250));
            while asked.try_recv().is_ok() {}
        }
    });
    let _ = is_known.recv_timeout(Duration::from_millis(1200));
    watch_sleep();
}

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_SETTINGS: &str = "org.freedesktop.portal.Settings";
const LOOK: &str = "org.freedesktop.appearance";
const GNOME: &str = "org.gnome.desktop.interface";

type Values = HashMap<String, HashMap<String, OwnedValue>>;

fn ask_portal(session: &Connection) -> Option<Values> {
    let portal = Proxy::new(session, PORTAL, PORTAL_PATH, PORTAL_SETTINGS).ok()?;
    portal.call("ReadAll", &(vec![LOOK, GNOME, "org.gnome.desktop.a11y.interface"],)).ok()
}

/// Hears at once when the theme changes.
fn watch_portal(session: Option<Connection>, again: mpsc::Sender<()>) {
    let Some(session) = session else { return };
    std::thread::spawn(move || {
        let Ok(portal) = Proxy::new(&session, PORTAL, PORTAL_PATH, PORTAL_SETTINGS) else { return };
        let Ok(changes) = portal.receive_signal("SettingChanged") else { return };
        for _ in changes {
            if again.send(()).is_err() {
                return;
            }
        }
    });
}

/// Looks at the files where desktops keep their settings.
fn watch_files(again: mpsc::Sender<()>) {
    std::thread::spawn(move || {
        let Ok(watcher) = inotify::init(inotify::CreateFlags::CLOEXEC) else { return };
        let flags = inotify::WatchFlags::CLOSE_WRITE | inotify::WatchFlags::MOVED_TO;
        let config = config_folder();
        for folder in ["", "dconf", "xfce4/xfconf/xfce-perchannel-xml", "pcmanfm-qt/lxqt"] {
            let _ = inotify::add_watch(&watcher, config.join(folder), flags);
        }
        let mut buffer = [const { std::mem::MaybeUninit::uninit() }; 4096];
        let mut events = inotify::Reader::new(&watcher, &mut buffer);
        const FILES: [&str; 5] = ["user", "kdeglobals", "plasma-org.kde.plasma.desktop-appletsrc", "xfce4-desktop.xml", "settings.conf"];
        while let Ok(event) = events.next() {
            let is_ours = event.file_name().is_some_and(|name| FILES.iter().any(|f| f.as_bytes() == name.to_bytes()));
            if is_ours && again.send(()).is_err() {
                return;
            }
        }
    });
}

/// Hears when the PC wakes up.
fn watch_sleep() {
    std::thread::spawn(|| {
        let Ok(system) = Connection::system() else { return };
        let Ok(manager) = Proxy::new(&system, "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager") else { return };
        let Ok(signals) = manager.receive_signal("PrepareForSleep") else { return };
        for signal in signals {
            if signal.body().deserialize::<bool>() == Ok(false) {
                send(Message::WokeUp);
            }
        }
    });
}

/// Whether the screen is locked. Asks only when it matters, which isn't often.
pub fn is_locked() -> bool {
    // Somebody who doesn't answer must not stop the widget.
    let (send, answer) = mpsc::channel();
    std::thread::spawn(move || send.send(ask_whether_locked()));
    answer.recv_timeout(Duration::from_millis(400)).unwrap_or(false)
}

fn ask_whether_locked() -> bool {
    let by_system = || {
        let system = Connection::system().ok()?;
        let session = Proxy::new(&system, "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session").ok()?;
        session.get_property::<bool>("LockedHint").ok()
    };
    by_system() == Some(true)
        || LOCK_PROGRAMS.iter().any(|(desktop, name)| desktop_is(desktop) && Connection::session().is_ok_and(|session| covers_screen(&session, name)))
}

/// The lock programs of these desktops don't tell the system, or only newer ones do. All answer the same question.
const LOCK_PROGRAMS: [(&str, &str); 4] = [
    ("KDE", "org.freedesktop.ScreenSaver"),
    ("XFCE", "org.xfce.ScreenSaver"),
    ("MATE", "org.mate.ScreenSaver"),
    ("X-Cinnamon", "org.cinnamon.ScreenSaver"),
];

fn covers_screen(session: &Connection, name: &str) -> bool {
    let Ok(program) = Proxy::new(session, name, format!("/{}", name.replace('.', "/")), name) else { return false };
    // One that isn't running covers nothing. Asking must not start it.
    program.call_with_flags("GetActive", MethodFlags::NoAutoStart.into(), &()).is_ok_and(|answer| answer == Some(true))
}

/// The names in this variable say which desktop is running.
fn desktop_is(name: &str) -> bool {
    variable("XDG_CURRENT_DESKTOP").is_some_and(|all| all.split(':').any(|one| one.eq_ignore_ascii_case(name)))
}

/// Then this program runs through XWayland.
pub fn is_wayland() -> bool {
    variable("WAYLAND_DISPLAY").is_some()
}

fn is_gnome() -> bool {
    desktop_is("GNOME") || desktop_is("ubuntu")
}

fn run(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program).args(arguments).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// A setting of GNOME or a desktop that's made from it.
fn gsetting(schema: &str, key: &str) -> Option<String> {
    let value = run("gsettings", &["get", schema, key])?;
    Some(value.trim_matches(['\'', '"']).to_owned()).filter(|v| !v.is_empty())
}

fn read(session: Option<&Connection>) -> Info {
    let values = session.and_then(ask_portal).unwrap_or_default();
    let number = |group: &str, key: &str| values.get(group).and_then(|g| g.get(key)).and_then(|v| u32::try_from(v).ok());
    let word = |group: &str, key: &str| values.get(group).and_then(|g| g.get(key)).and_then(|v| <&str>::try_from(v).ok()).map(str::to_owned);
    let switch = |group: &str, key: &str| values.get(group).and_then(|g| g.get(key)).and_then(|v| bool::try_from(v).ok());
    let is_kde = desktop_is("KDE");
    let globals = if is_kde { std::fs::read_to_string(config_folder().join("kdeglobals")).unwrap_or_default() } else { String::new() };

    let is_dark = match number(LOOK, "color-scheme") {
        Some(1) => true,
        Some(2) => false,
        // Nothing was chosen, or nobody has answered.
        _ if is_kde => ini_value(&globals, "Colors:Window", "BackgroundNormal").and_then(color_of_numbers).is_some_and(|c| brightness(c) < 128),
        _ => {
            let schema = if desktop_is("X-Cinnamon") { "org.cinnamon.desktop.interface" } else if desktop_is("MATE") { "org.mate.interface" } else { GNOME };
            let theme = word(GNOME, "gtk-theme").filter(|_| schema == GNOME).or_else(|| gsetting(schema, "gtk-theme")).unwrap_or_default();
            let scheme = word(GNOME, "color-scheme").or_else(|| gsetting(schema, "color-scheme")).unwrap_or_default();
            scheme == "prefer-dark" || theme.to_lowercase().contains("dark")
        }
    };
    let mut info = Info {
        is_light: !is_dark,
        has_contrast: number(LOOK, "contrast") == Some(1) || switch("org.gnome.desktop.a11y.interface", "high-contrast") == Some(true),
        has_no_animations: number(LOOK, "reduced-motion") == Some(1)
            || switch(GNOME, "enable-animations") == Some(false)
            || ini_value(&globals, "KDE", "AnimationDurationFactor").and_then(|v| v.parse::<f32>().ok()) == Some(0.0),
        twelve_hours: word(GNOME, "clock-format").filter(|_| is_gnome()).map(|format| format == "12h"),
        ..Default::default()
    };
    (info.wallpaper, info.color) = find_wallpaper(is_dark);
    info
}

fn brightness(color: u32) -> u32 {
    ((color >> 16 & 0xFF) * 299 + (color >> 8 & 0xFF) * 587 + (color & 0xFF) * 114) / 1000
}

/// "46,52,64" as 0xRRGGBB.
fn color_of_numbers(text: &str) -> Option<u32> {
    let parts: Vec<u32> = text.split(',').take(3).filter_map(|p| p.trim().parse().ok()).collect();
    matches!(parts[..], [r, g, b] if r < 256 && g < 256 && b < 256).then(|| parts[0] << 16 | parts[1] << 8 | parts[2])
}

/// "#2e3440", "#2e2e34344040" or "rgb(46,52,64)" as 0xRRGGBB.
fn color_of(text: &str) -> Option<u32> {
    if let Some(numbers) = text.strip_prefix("rgb(").and_then(|t| t.strip_suffix(')')) {
        return color_of_numbers(numbers);
    }
    let digits = text.strip_prefix('#').filter(|d| d.is_ascii())?;
    let part = digits.len() / 3;
    if !matches!(digits.len(), 6 | 12) {
        return None;
    }
    let byte = |i: usize| u32::from_str_radix(&digits[i * part..i * part + 2], 16).ok();
    Some(byte(0)? << 16 | byte(1)? << 8 | byte(2)?)
}

fn ini_value<'a>(text: &'a str, group: &str, key: &str) -> Option<&'a str> {
    let mut is_inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            is_inside = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) == Some(group);
        } else if is_inside {
            if let Some((_, value)) = line.split_once('=').filter(|(name, _)| name.trim() == key) {
                return Some(value.trim());
            }
        }
    }
    None
}

// The wallpaper

fn find_wallpaper(is_dark: bool) -> (Option<PathBuf>, Option<u32>) {
    if desktop_is("KDE") {
        return plasma_wallpaper(is_dark);
    }
    if desktop_is("XFCE") {
        let file = config_folder().join("xfce4/xfconf/xfce-perchannel-xml/xfce4-desktop.xml");
        return (std::fs::read_to_string(file).ok().and_then(|text| xfce_wallpaper(&text)), None);
    }
    if desktop_is("LXQt") {
        let text = std::fs::read_to_string(config_folder().join("pcmanfm-qt/lxqt/settings.conf")).unwrap_or_default();
        let path = ini_value(&text, "Desktop", "Wallpaper").map(PathBuf::from).filter(|p| p.is_file());
        return (path, ini_value(&text, "Desktop", "BgColor").and_then(color_of));
    }
    if desktop_is("MATE") {
        let path = gsetting("org.mate.background", "picture-filename").and_then(|p| picture_in(Path::new(&p)));
        return (path, gsetting("org.mate.background", "primary-color").and_then(|c| color_of(&c)));
    }
    let schema = if desktop_is("X-Cinnamon") { "org.cinnamon.desktop.background" } else { "org.gnome.desktop.background" };
    let color = gsetting(schema, "primary-color").and_then(|c| color_of(&c));
    if gsetting(schema, "picture-options").as_deref() == Some("none") {
        return (None, color);
    }
    let address = Some("picture-uri-dark").filter(|_| is_dark && schema.starts_with("org.gnome")).and_then(|key| gsetting(schema, key));
    let address = address.or_else(|| gsetting(schema, "picture-uri"));
    (address.and_then(|a| picture_in(&path_of(&a)?)), color)
}

/// The path in an address such as "file:///home/me/My%20picture.jpg".
fn path_of(address: &str) -> Option<PathBuf> {
    let path = address.strip_prefix("file://").unwrap_or(address);
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = vec![];
    let mut rest = path.as_bytes();
    while let [first, others @ ..] = rest {
        let code = others.get(..2).filter(|_| *first == b'%').and_then(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &others[2..] } else { others };
    }
    Some(PathBuf::from(String::from_utf8(bytes).ok()?))
}

/// The picture itself. Some desktops have a list of them, with one for each size or time of the day.
fn picture_in(path: &Path) -> Option<PathBuf> {
    if path.extension().is_none_or(|e| e != "xml") {
        return path.is_file().then(|| path.into());
    }
    let text = std::fs::read_to_string(path).ok()?;
    let pictures = text.split('>').filter_map(|part| part.split('<').next()).map(str::trim).filter(|p| p.starts_with('/'));
    let pictures: Vec<PathBuf> = pictures.map(PathBuf::from).filter(|p| p.is_file()).collect();
    // The one for the most usual shape of a screen.
    pictures.iter().find(|p| p.to_string_lossy().contains("1920x1080")).or(pictures.first()).cloned()
}

fn plasma_wallpaper(is_dark: bool) -> (Option<PathBuf>, Option<u32>) {
    let text = std::fs::read_to_string(config_folder().join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap_or_default();
    let (mut group, mut picture, mut color) = ("", None, None);
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            group = line;
        } else if let Some((key, value)) = line.split_once('=') {
            if group.contains("[Wallpaper][org.kde.image]") && key == "Image" {
                picture = Some(value);
            } else if group.contains("[Wallpaper][org.kde.color]") && key == "Color" {
                color = color_of_numbers(value);
            }
        }
    }
    let found = picture.and_then(path_of).and_then(|p| if p.is_dir() { package_picture(&p, is_dark) } else { picture_in(&p) });
    // Plasma writes nothing down while its first wallpaper is in use.
    (found.or_else(|| package_picture(Path::new("/usr/share/wallpapers/Next"), is_dark)), color)
}

/// Plasma's wallpapers are folders with one picture in many sizes.
fn package_picture(folder: &Path, is_dark: bool) -> Option<PathBuf> {
    let names = if is_dark { ["images_dark", "images"] } else { ["images", "images"] };
    names.iter().find_map(|name| {
        let pictures = std::fs::read_dir(folder.join("contents").join(name)).ok()?.flatten().map(|f| f.path());
        let size = |p: &PathBuf| p.file_stem().and_then(|s| s.to_str()?.split_once('x').and_then(|(w, h)| Some((w.parse::<i64>().ok()?, h.parse::<i64>().ok()?))));
        // Close to a wide screen, and not larger than necessary.
        pictures.filter_map(|p| size(&p).map(|(w, h)| ((w * 9 - h * 16).abs() / h.max(1), (w - 1920).abs(), p))).min().map(|(.., p)| p)
    })
}

fn xfce_wallpaper(text: &str) -> Option<PathBuf> {
    let value = |line: &str| line.split("value=\"").nth(1).and_then(|v| v.split('"').next()).map(|v| PathBuf::from(v.replace("&amp;", "&")));
    let pictures = text.lines().filter(|l| l.contains("name=\"last-image\"")).filter_map(value);
    pictures.filter(|p| p.is_file()).last()
}

// Other programs

/// A path for the "Exec" line of a .desktop file.
pub fn quoted(path: &str) -> String {
    let mut text = String::from('"');
    for c in path.chars() {
        match c {
            // Inside quotes these need a backslash, and the file needs two to mean one.
            '"' | '`' | '$' => text.extend(['\\', '\\', c]),
            '\\' => text.push_str(r"\\\\"),
            '%' => text.push_str("%%"),
            _ => text.push(c),
        }
    }
    text + "\""
}

/// Starts a program and forgets about it.
pub fn launch(command: &mut Command) -> bool {
    let child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    // Somebody has to notice when it ends, or it stays in the list of programs.
    child.map(|mut child| std::thread::spawn(move || child.wait())).is_ok()
}

/// Opens a web page in the user's browser.
pub fn open_page(address: &str) {
    launch(Command::new("xdg-open").arg(address));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lock program for tests, with a session of its own to run in.
    struct LockProgram(bool);

    #[zbus::interface(name = "org.xfce.ScreenSaver")]
    impl LockProgram {
        fn get_active(&self) -> bool {
            self.0
        }
    }

    #[test]
    fn asks_the_lock_program() {
        let daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address"]).stdout(Stdio::piped()).spawn();
        let Ok(mut daemon) = daemon else { return eprintln!("Skipped, because there's no dbus-daemon here.") };
        let mut address = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(daemon.stdout.take().unwrap()), &mut address).unwrap();
        let connect = || zbus::blocking::connection::Builder::address(address.trim()).unwrap();
        let widget = connect().build().unwrap();

        let name = LOCK_PROGRAMS.iter().find(|(desktop, _)| *desktop == "XFCE").unwrap().1;
        assert!(!covers_screen(&widget, name), "it isn't running");
        let program = connect().serve_at("/org/xfce/ScreenSaver", LockProgram(false)).unwrap().name(name).unwrap().build().unwrap();
        assert!(!covers_screen(&widget, name));
        program.object_server().interface::<_, LockProgram>("/org/xfce/ScreenSaver").unwrap().get_mut().0 = true;
        assert!(covers_screen(&widget, name));

        daemon.kill().unwrap();
        daemon.wait().unwrap();
    }

    #[test]
    fn reads_addresses() {
        assert_eq!(path_of("file:///home/me/My%20picture.jpg"), Some("/home/me/My picture.jpg".into()));
        assert_eq!(path_of("/usr/100%.png"), Some("/usr/100%.png".into()));
        assert_eq!(path_of("image.png"), None);
    }

    #[test]
    fn reads_colors() {
        assert_eq!(color_of("#023c88"), Some(0x023C88));
        assert_eq!(color_of("#02023c3c8888"), Some(0x023C88));
        assert_eq!(color_of("rgb(2,60,136)"), Some(0x023C88));
        assert_eq!((color_of("#12"), color_of("blue"), color_of_numbers("1,2")), (None, None, None));
    }

    #[test]
    fn reads_settings_files() {
        let text = "[General]\nColorScheme=BreezeDark\n\n[Colors:Window]\nBackgroundAlternate=1,1,1\nBackgroundNormal=32,35,38\n";
        assert_eq!(ini_value(text, "Colors:Window", "BackgroundNormal"), Some("32,35,38"));
        assert_eq!(ini_value(text, "General", "BackgroundNormal"), None);
    }
}
