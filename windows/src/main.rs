//! Shows the notifications of an Android phone on the Windows desktop.
//!
//!   --hidden              start next to the clock, without showing the widget
//!   --startup             the same, but only if it was hidden when it was last used. For the start after signing in.
//!   --import-code [file]  use the connection test's pairing code if there's none yet
//!   --uninstall           remove the widget from this PC. With --silent, without asking.
//!
//! For testing:
//!   --data [folder]       keep settings here instead of in AppData
//!   --local               accept connections from this PC only
//!   --port [number]       listen on another port
//!   --theme [light|dark]  ignore the Windows theme
//!   --wallpaper [file]    show this picture through the glass
//!   --at [x,y]            put the windows here, even if it's outside the screen
//!   --control             open the control center
//!   --test [folder]       updates go here instead of to the installed widget

#![windows_subsystem = "windows"]

mod app;
mod card;
mod control;
mod crypto;
#[allow(dead_code)] // The setup program uses the rest.
mod firewall;
mod gfx;
mod glass;
#[allow(dead_code)]
mod install;
mod list;
mod panel;
mod old_name;
mod package;
mod phone;
mod policy;
mod popups;
mod qr;
mod settings;
#[allow(dead_code)]
mod setup;
mod spot;
mod spring;
mod stage;
mod store;
mod update;
mod win;

use app::{App, Later};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub use win::CLASS;

#[derive(Default)]
pub struct Options {
    pub port: u16,
    pub is_local: bool,
    pub is_hidden: bool,
    pub is_startup: bool,
    pub opens_control: bool,
    pub data: Option<PathBuf>,
    pub test: Option<PathBuf>,
    pub import_code: Option<PathBuf>,
    pub theme: Option<String>,
    pub wallpaper: Option<PathBuf>,
    pub place: Option<(i32, i32)>,
    /// Cards that show their whole text.
    pub expanded: RefCell<HashSet<String>>,
}

impl Options {
    fn read() -> Self {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let has = |name: &str| arguments.iter().any(|a| a == name);
        let value = |name: &str| arguments.iter().skip_while(|a| *a != name).nth(1).cloned();
        Self {
            port: value("--port").and_then(|p| p.parse().ok()).unwrap_or(phone::DEFAULT_PORT),
            is_local: has("--local"),
            is_hidden: has("--hidden"),
            is_startup: has("--startup") || package::is_startup(),
            opens_control: has("--control"),
            data: value("--data").map(PathBuf::from),
            test: value("--test").map(PathBuf::from),
            import_code: value("--import-code").map(PathBuf::from),
            theme: value("--theme"),
            wallpaper: value("--wallpaper").map(PathBuf::from),
            place: value("--at").and_then(|at| at.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))),
            expanded: RefCell::default(),
        }
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Windows sometimes calls back while the app is still busy with something else. Then this does nothing.
fn with_app<T>(work: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(work))
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let result = with_app(|app| app.handle(window, message, w, l)).flatten();
    do_later();
    result.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, w, l) })
}

/// Opens menus, now that the app isn't busy. Windows calls back while they're open.
fn do_later() {
    while let Some(later) = with_app(|app| app.later.pop()).flatten() {
        match later {
            Later::Menu { items, place, then } => {
                let Some(owner) = with_app(|app| app.menu_opens()) else { return };
                let chosen = win::menu(owner, &items, place);
                with_app(|app| app.menu_chosen(then, chosen));
            }
            Later::Quit => {
                with_app(App::close);
                unsafe { PostQuitMessage(0) };
            }
        }
    }
}

fn main() {
    if setup::takes_over(None) {
        return;
    }
    let options = Options::read();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Starting it again shows the widget that's already running.
        let name = win::title(options.port);
        let mutex = win::wide(&format!(r"Local\XNOTIX-native-{}", options.port));
        let _running = CreateMutexW(None, false, PCWSTR(mutex.as_ptr()));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(other) = FindWindowW(CLASS, PCWSTR(name.as_ptr())) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = PostMessageW(Some(other), app::WM_SHOW, WPARAM(0), LPARAM(0));
            }
            return;
        }

        let instance = GetModuleHandleW(None).expect("no module");
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let create = |title: PCWSTR, extra: WINDOW_EX_STYLE| {
            CreateWindowExW(extra, CLASS, title, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None).expect("no window")
        };
        let hidden = create(PCWSTR(name.as_ptr()), WS_EX_TOOLWINDOW);
        let panel = create(w!("Phone notifications"), WS_EX_LAYERED | WS_EX_TOOLWINDOW);
        // Clicking a pop-up doesn't take the keyboard away from the app in use.
        let popups = create(w!("Phone notification"), WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE);
        let app = App::new(options, hidden, panel, popups);
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        run();
    }
    // The settings are saved. A normal exit can take seconds while Windows waits for screen readers.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
}

/// Handles messages, and draws a frame whenever something has changed.
unsafe fn run() {
    let mut message = MSG::default();
    loop {
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return;
                }
                if with_app(|app| app.takes_key(&message)) == Some(true) {
                    continue;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if with_app(|app| app.needs_frame()) != Some(true) {
                let _ = WaitMessage();
                continue;
            }
            let start = Instant::now();
            with_app(App::frame);
            if with_app(|app| app.is_moving()) == Some(true) {
                // Waits until the screen has shown it.
                let _ = DwmFlush();
                if start.elapsed() < Duration::from_millis(4) {
                    std::thread::sleep(Duration::from_millis(8)); // Nothing is shown, such as on the lock screen.
                }
            }
        }
    }
}
