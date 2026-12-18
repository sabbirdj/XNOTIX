//! Small helpers around Windows functions.

use crate::gfx::Picture;
use crate::policy::Clock;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, PCSTR, PCWSTR, PWSTR, w};

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn from_wide(text: &[u16]) -> String {
    String::from_utf16_lossy(&text[..text.iter().position(|c| *c == 0).unwrap_or(text.len())])
}

pub fn known_folder(id: &GUID) -> PathBuf {
    unsafe {
        let Ok(path) = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) else { return PathBuf::new() };
        let text = path.to_string().unwrap_or_default();
        CoTaskMemFree(Some(path.0 as *const _));
        PathBuf::from(text)
    }
}

/// The same folder can have two names, such as RUNNER~1 and runneradmin. This gives the long one, also for
/// files that aren't there yet, or not anymore.
fn long_path(path: &Path) -> PathBuf {
    for part in path.ancestors() {
        let mut long = [0u16; 1024];
        let length = unsafe { GetLongPathNameW(PCWSTR(wide(&part.to_string_lossy()).as_ptr()), Some(&mut long)) } as usize;
        if (1..long.len()).contains(&length) {
            return PathBuf::from(from_wide(&long)).join(path.strip_prefix(part).unwrap_or(Path::new(""))).components().collect();
        }
    }
    path.into()
}

pub fn is_same(one: &Path, other: &Path) -> bool {
    let text = |path: &Path| long_path(path).to_string_lossy().to_lowercase();
    one == other || text(one) == text(other)
}

/// Whether a command line, such as one that starts with Windows, starts this program.
pub fn starts(command: &str, exe: &Path) -> bool {
    command.strip_prefix('"').and_then(|rest| rest.split('"').next()).is_some_and(|program| is_same(Path::new(program), exe))
}

// The running widget

pub const CLASS: PCWSTR = w!("XNOTIX");

/// Asks the running widget to save and quit. It answers 1.
pub const WM_LEAVE: u32 = WM_APP + 4;

/// The title of the widget's hidden window, which finds it for other programs. Each port has its own widget.
pub fn title(port: u16) -> Vec<u16> {
    wide(&format!("XNOTIX-{port}"))
}

// Registry

pub fn registry_text(key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr() as *mut _), Some(&mut size))
    };
    result.is_ok().then(|| from_wide(&buffer))
}

fn registry_number(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut value as *mut _ as *mut _), Some(&mut size)) }.is_ok().then_some(value)
}

/// None removes the value.
pub fn set_registry_text(key: &str, name: &str, value: Option<&str>) {
    let (key, name) = (wide(key), wide(name));
    unsafe {
        match value {
            Some(value) => {
                let value = wide(value);
                let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), REG_SZ.0, Some(value.as_ptr() as *const _), value.len() as u32 * 2);
            }
            None => {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
            }
        }
    }
}

pub fn set_registry_number(key: &str, name: &str, value: u32) {
    let (key, name) = (wide(key), wide(name));
    let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), REG_DWORD.0, Some(&value as *const _ as *const _), 4) };
}

/// Removes the key and everything in it.
pub fn remove_registry_key(key: &str) {
    let key = wide(key);
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr())) };
}

// Windows settings

pub fn is_light_theme() -> bool {
    registry_number(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme")) == Some(1)
}

pub fn animations_are_on() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), Default::default()) };
    on.as_bool()
}

pub fn is_high_contrast() -> bool {
    let mut info = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let ok = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cbSize, Some(&mut info as *mut _ as *mut _), Default::default()) };
    ok.is_ok() && info.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Lets Windows draw this program's menus dark when its apps are dark.
pub fn allow_dark_menus(dark: bool) {
    unsafe {
        // Windows has no public function for this. The number is what Explorer itself uses, since version 1903.
        let Ok(library) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        if let Some(set_mode) = GetProcAddress(library, PCSTR(135 as *const u8)) {
            let set_mode: extern "system" fn(i32) -> i32 = std::mem::transmute(set_mode);
            set_mode(if dark { 2 } else { 3 });
        }
        if let Some(flush) = GetProcAddress(library, PCSTR(136 as *const u8)) {
            let flush: extern "system" fn() = std::mem::transmute(flush);
            flush();
        }
    }
}

/// What Windows says about the user right now.
#[derive(PartialEq)]
pub enum Attention {
    Normal,
    FullScreen,
    Presenting,
    Away,
}

pub fn attention() -> Attention {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(QUNS_NOT_PRESENT) => Attention::Away,
        Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN) => Attention::FullScreen,
        Ok(QUNS_PRESENTATION_MODE) => Attention::Presenting,
        _ => Attention::Normal,
    }
}

// Screens

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub handle: isize,
    /// In physical pixels.
    pub bounds: RECT,
    /// Without the taskbar.
    pub area: RECT,
    pub is_main: bool,
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<Screen>)).push(screen(monitor)) };
        TRUE
    }
    let mut list: Vec<Screen> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut list as *mut _ as isize)) };
    list.sort_by_key(|s| (!s.is_main, s.bounds.left, s.bounds.top));
    list
}

fn screen(monitor: HMONITOR) -> Screen {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
    Screen { handle: monitor.0 as isize, bounds: info.rcMonitor, area: info.rcWork, is_main: info.dwFlags & 1 != 0 }
}

pub fn screen_at(point: POINT) -> Screen {
    screen(unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) })
}

pub fn scale_of(screen: &Screen) -> f32 {
    use windows::Win32::UI::HiDpi::*;
    let (mut x, mut y) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(HMONITOR(screen.handle as *mut _), MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    x as f32 / 96.0
}

pub fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

pub fn pointer() -> POINT {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

/// Opens a web page in the user's browser.
pub fn open_page(address: &str) {
    let address = wide(address);
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(address.as_ptr()), None, None, SW_SHOWNORMAL) };
}

/// Starts a program and says its number. Rust's own `Command` would also hand on this program's connections. Then
/// they stay open after it has ended: the phone goes on talking to nobody, and the port isn't free.
pub fn start(exe: &Path, arguments: &[String], folder: Option<&Path>) -> Option<u32> {
    let mut line = quoted(&exe.display().to_string());
    for argument in arguments {
        line += " ";
        line += &quoted(argument);
    }
    let (exe, mut line) = (wide(&exe.display().to_string()), wide(&line));
    let folder = folder.map(|f| wide(&f.display().to_string()));
    let folder = folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr()));
    let look = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut started = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(PCWSTR(exe.as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, folder, &look, &mut started).ok()?;
        let _ = CloseHandle(started.hThread);
        let _ = CloseHandle(started.hProcess);
    }
    Some(started.dwProcessId)
}

/// Programs split their command line at spaces. A backslash only counts as a special one in front of a quote.
fn quoted(argument: &str) -> String {
    if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
        return argument.into();
    }
    let (mut text, mut slashes) = (String::from('"'), 0);
    for c in argument.chars() {
        if c == '"' {
            text += &"\\".repeat(slashes + 1);
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
        text.push(c);
    }
    text + &"\\".repeat(slashes) + "\""
}

// Time

/// Milliseconds since 1970, like the phone's times.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn clock() -> Clock {
    let time = unsafe { GetLocalTime() };
    Clock { minute: time.wHour as u32 * 60 + time.wMinute as u32, day: time.wDayOfWeek as u32 }
}

fn local(time: i64) -> SYSTEMTIME {
    let ticks = (time.max(0) as u64 + 11_644_473_600_000) * 10_000;
    let file_time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut result) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&file_time, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut result);
    }
    result
}

fn format_time(time: &SYSTEMTIME) -> String {
    let mut buffer = [0; 80];
    unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(time), PCWSTR::null(), Some(&mut buffer)) };
    from_wide(&buffer)
}

/// Such as "23:00" or "11:00 PM", as the user has set in Windows.
pub fn time_of_day(minute: u32) -> String {
    format_time(&SYSTEMTIME { wYear: 2026, wMonth: 1, wDay: 1, wHour: (minute / 60 % 24) as u16, wMinute: (minute % 60) as u16, ..Default::default() })
}

/// "now", "5m ago", "2h ago", "Yesterday, 18:30" or "3 Dec".
pub fn relative_time(time: i64, now: i64) -> String {
    let minutes = (now - time) / 60_000;
    let (then, today, yesterday) = (local(time), local(now), local(now - 86_400_000));
    let same_day = |a: &SYSTEMTIME, b: &SYSTEMTIME| (a.wYear, a.wMonth, a.wDay) == (b.wYear, b.wMonth, b.wDay);
    if minutes < 1 {
        "now".into()
    } else if minutes < 60 {
        format!("{minutes}m ago")
    } else if same_day(&then, &today) {
        format!("{}h ago", minutes / 60)
    } else if same_day(&then, &yesterday) {
        format!("Yesterday, {}", format_time(&then))
    } else {
        let mut buffer = [0; 80];
        unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&then), w!("d MMM"), Some(&mut buffer), PCWSTR::null()) };
        from_wide(&buffer)
    }
}

// Sound

fn media_folder() -> std::path::PathBuf {
    Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("Media")
}

/// The sounds that come with Windows, leaving out the long ones for alarms and ringtones.
pub fn sounds() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(media_folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.metadata().is_ok_and(|m| m.is_file() && m.len() < 700_000))
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_lowercase().ends_with(".wav") && !n.starts_with("Alarm") && !n.starts_with("Ring"))
        .collect();
    // The ones made for messages first.
    names.sort_by_key(|n| (!n.contains("Notify"), n.clone()));
    names
}

/// The long ones, for calls.
pub fn ringtones() -> Vec<String> {
    let files = std::fs::read_dir(media_folder()).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned());
    let mut names: Vec<String> = files.filter(|n| n.to_lowercase().ends_with(".wav") && (n.starts_with("Alarm") || n.starts_with("Ring"))).collect();
    names.sort_by_key(|n| (!n.starts_with("Ring"), n.clone()));
    names
}

pub fn play(file: &str) {
    play_sound(file, SND_FLAGS(0));
}

/// Plays a ringtone again and again, until `stop_sound`.
pub fn ring(file: &str) {
    play_sound(file, SND_LOOP);
}

fn play_sound(file: &str, how: SND_FLAGS) {
    let path = wide(&media_folder().join(file).to_string_lossy());
    let _ = unsafe { PlaySoundW(PCWSTR(path.as_ptr()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM | how) };
}

pub fn stop_sound() {
    let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)) };
}

// Clipboard and menus

/// Returns whether the text is in the clipboard now.
pub fn copy(window: HWND, text: &str) -> bool {
    const TRIES: u32 = 10;
    let text = wide(text);
    unsafe {
        // Only one program at a time can open it. Others do that for a moment, such as ones that remember what was copied.
        let is_open = (0..TRIES).any(|i| {
            std::thread::sleep(std::time::Duration::from_millis(if i == 0 { 0 } else { 25 }));
            OpenClipboard(Some(window)).is_ok()
        });
        if !is_open {
            return false;
        }
        let is_copied = EmptyClipboard().is_ok() && fill_clipboard(&text);
        let _ = CloseClipboard();
        is_copied
    }
}

unsafe fn fill_clipboard(text: &[u16]) -> bool {
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, size_of_val(text)) else { return false };
        let target = GlobalLock(memory) as *mut u16;
        if !target.is_null() {
            std::ptr::copy_nonoverlapping(text.as_ptr(), target, text.len());
            let _ = GlobalUnlock(memory);
            // Windows owns the memory from here on.
            if SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))).is_ok() {
                return true;
            }
        }
        let _ = GlobalFree(Some(memory));
        false
    }
}

pub struct MenuItem {
    pub text: String,
    pub checked: bool,
}

impl MenuItem {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), checked: false }
    }

    pub fn checked(text: impl Into<String>, checked: bool) -> Self {
        Self { text: text.into(), checked }
    }

    pub fn line() -> Self {
        Self::new("")
    }
}

/// Shows a menu and waits. Returns the index of the chosen item.
pub fn menu(window: HWND, items: &[MenuItem], place: POINT) -> Option<usize> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (index, item) in items.iter().enumerate() {
            let text = wide(&item.text.replace('&', "&&"));
            let flags = if item.text.is_empty() { MF_SEPARATOR } else if item.checked { MF_STRING | MF_CHECKED } else { MF_STRING };
            let _ = AppendMenuW(menu, flags, index + 1, PCWSTR(text.as_ptr()));
        }
        // Otherwise clicking elsewhere doesn't close it.
        let _ = SetForegroundWindow(window);
        let chosen = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, place.x, place.y, window, None);
        let _ = DestroyMenu(menu);
        (chosen.0 > 0).then(|| chosen.0 as usize - 1)
    }
}

// Windows

/// The smallest picture in the icon file that's big enough.
fn icon_data(size: i32) -> Option<&'static [u8]> {
    const FILE: &[u8] = include_bytes!("../assets/app.ico");
    let count = u16::from_le_bytes([FILE[4], FILE[5]]) as usize;
    let entry = |i: usize| &FILE[6 + 16 * i..22 + 16 * i];
    let width = |e: &[u8]| if e[0] == 0 { 256 } else { e[0] as i32 };
    let best = (0..count).map(entry).filter(|e| width(e) >= size).min_by_key(|e| width(e)).or_else(|| (0..count).map(entry).next_back())?;
    let number = |at: usize| u32::from_le_bytes([best[at], best[at + 1], best[at + 2], best[at + 3]]) as usize;
    Some(&FILE[number(12)..number(12) + number(8)])
}

/// The program's icon at this size, from the file that's built in.
pub fn icon(size: i32) -> Option<HICON> {
    unsafe { CreateIconFromResourceEx(icon_data(size)?, true, 0x30000, size, size, LR_DEFAULTCOLOR) }.ok()
}

/// The biggest one, for drawing.
pub fn icon_picture() -> Option<Picture> {
    Picture::from_png(icon_data(256)?, 256)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libraries_come_only_from_windows() {
        // A table in every Windows program. .cargo\config.toml sets the number at 78 bytes, DependentLoadFlags.
        unsafe extern "C" {
            static _load_config_used: [u16; 40];
        }
        assert_eq!(unsafe { _load_config_used[39] } as u32, LOAD_LIBRARY_SEARCH_SYSTEM32.0);
    }

    #[test]
    fn relative_times() {
        let now = now();
        assert_eq!(relative_time(now - 10_000, now), "now");
        assert_eq!(relative_time(now + 10_000, now), "now");
        assert_eq!(relative_time(now - 5 * 60_000, now), "5m ago");
        assert!(relative_time(now - 10 * 86_400_000, now).len() >= 5);
        assert!(!time_of_day(23 * 60).is_empty());
    }

    #[test]
    fn knows_both_names_of_a_folder() {
        let folder = std::env::temp_dir().join(format!("xnotix with a long name {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut short = [0u16; 1024];
        unsafe { GetShortPathNameW(PCWSTR(wide(&folder.to_string_lossy()).as_ptr()), Some(&mut short)) };
        // Some drives don't make short names. Then both are the same.
        let short = PathBuf::from(from_wide(&short));
        for file in ["", "missing.exe", r"not\there.exe"] {
            assert!(is_same(&short.join(file), &folder.join(file)), "{} {file}", short.display());
        }
        assert!(!is_same(&short.join("one.exe"), &folder.join("other.exe")));
        let exe = folder.join("XNOTIX.exe");
        assert!(starts(&format!("\"{}\" --hidden", short.join("xnotix.EXE").display()), &exe));
        assert!(!starts(&format!("\"{}.old\"", exe.display()), &exe) && !starts("", &exe));
        std::fs::remove_dir(&folder).unwrap();
    }

    #[test]
    fn has_sounds_and_icon() {
        assert!(sounds()[0].contains("Notify"));
        assert!(icon(16).is_some() && icon(40).is_some());
        assert_eq!(icon_picture().map(|p| (p.w, p.h)), Some((256, 256)));
    }

    #[test]
    fn a_started_program_gets_no_connections() {
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let (address, copy) = (socket.local_addr().unwrap(), socket.try_clone().unwrap());
        let arguments = ["/d", "/c", "ping -n 4 127.0.0.1 >nul"].map(String::from);
        let number = start(&known_folder(&FOLDERID_System).join("cmd.exe"), &arguments, None).unwrap();
        drop((socket, copy));
        let is_free = std::net::UdpSocket::bind(address).is_ok();
        let program = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, number) }.expect("it ended too early");
        assert_eq!(unsafe { WaitForSingleObject(program, 0) }, WAIT_TIMEOUT, "it ended too early");
        let _ = unsafe { CloseHandle(program) };
        assert!(is_free, "the program has the port");
    }

    #[test]
    fn arguments_arrive_as_they_are() {
        let sent = ["plain", "", "two words", r"C:\My folder\", r"C:\a\b", r#"say "hi""#, r#"\" \\"#, "tab\there"];
        let line = wide(&format!("program {}", sent.map(quoted).join(" ")));
        let mut count = 0;
        let parts = unsafe { CommandLineToArgvW(PCWSTR(line.as_ptr()), &mut count) };
        let arrived: Vec<String> = (1..count as usize).map(|i| unsafe { (*parts.add(i)).to_string().unwrap() }).collect();
        assert_eq!(arrived, sent);
    }
}
