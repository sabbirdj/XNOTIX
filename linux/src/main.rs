//! Shows the notifications of an Android phone on the Linux desktop.
//!
//!   --hidden              start next to the clock, without showing the widget
//!   --startup             the same, but only if it was hidden when it was last used. For the start after signing in.
//!   --toggle              show or hide the widget that's already running, for a key of the desktop
//!   --quit                close the widget that's already running
//!   --install             put the widget into your own programs, and start it from there
//!   --uninstall           take it out again. Asks whether to keep the settings.
//!   --import-code [file]  use the connection test's pairing code if there's none yet
//!   --version             say which version this is
//!
//! For testing:
//!   --data [folder]       keep settings here instead of in ~/.config/XNOTIX
//!   --local               accept connections from this PC only
//!   --port [number]       listen on another port
//!   --theme [light|dark]  ignore the theme of the desktop
//!   --wallpaper [file]    show this picture through the glass
//!   --at [x,y]            put the windows here, even if it's outside the screen
//!   --control             open the control center
//!   --test [folder]       updates go here instead of to the installed widget, and --install only copies files

mod app;
mod card;
mod control;
mod crypto;
mod desktop;
mod emoji;
mod field;
mod gfx;
mod glass;
mod icons;
mod install;
mod list;
mod menu;
mod panel;
mod phone;
mod policy;
mod popups;
mod qr;
mod settings;
mod sound;
mod spot;
mod spring;
mod stage;
mod store;
mod sys;
mod tray;
mod update;
mod x11;

use app::App;
use rustix::fs::{FlockOperation, flock};
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, IsTerminal, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};
use sys::Message;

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
    fn read(arguments: &[String]) -> Self {
        let has = |name: &str| arguments.iter().any(|a| a == name);
        let value = |name: &str| arguments.iter().skip_while(|a| *a != name).nth(1).cloned();
        Self {
            port: value("--port").and_then(|p| p.parse().ok()).unwrap_or(phone::DEFAULT_PORT),
            is_local: has("--local"),
            is_hidden: has("--hidden"),
            is_startup: has("--startup"),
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

/// Where other copies of the widget can say something to the one that runs.
struct Door {
    listener: UnixListener,
    /// Nobody else can have it while this one runs. The system lets go of it, even after a crash.
    _lock: File,
}

/// None if the widget runs already. Then it has been told what to do.
fn open_door(port: u16, wish: &str) -> io::Result<Option<Door>> {
    let folder = sys::runtime_folder();
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(format!("xnotix-{port}.socket"));
    let lock = File::create(folder.join(format!("xnotix-{port}.lock")))?;
    if flock(&lock, FlockOperation::NonBlockingLockExclusive).is_err() {
        UnixStream::connect(&path)?.write_all(wish.as_bytes())?;
        return Ok(None);
    }
    let _ = std::fs::remove_file(&path);
    Ok(Some(Door { listener: UnixListener::bind(&path)?, _lock: lock }))
}

/// Passes on what other copies say.
fn listen(listener: UnixListener) {
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut wish = String::new();
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = (&stream).take(16).read_to_string(&mut wish);
            sys::send(match wish.as_str() {
                "show" => Message::Show,
                "toggle" => Message::Toggle,
                "quit" => Message::Quit,
                #[cfg(feature = "snapshots")]
                "snapshot" => Message::Snapshot,
                _ => continue,
            });
        }
    });
}

/// Signing out and Ctrl+C close it properly, so the settings are saved.
fn hear_signals() {
    for signal in [rustix::process::Signal::TERM, rustix::process::Signal::INT, rustix::process::Signal::HUP] {
        // In a signal only very few things are allowed. Writing to a pipe is one of them.
        let Ok((mut heard, tell)) = UnixStream::pair() else { return };
        let action = move || {
            let _ = rustix::io::write(&tell, b"!");
        };
        if unsafe { signal_hook_registry::register(signal.as_raw(), action) }.is_err() {
            continue;
        }
        std::thread::spawn(move || {
            if heard.read_exact(&mut [0]).is_ok() {
                sys::send(Message::Quit);
            }
        });
    }
}

/// Only a clear no deletes them. Without a terminal nobody is there to answer.
fn keeps_settings() -> bool {
    if !io::stdin().is_terminal() {
        return true;
    }
    print!("Keep your settings and pairing? They're back if you install it again. [Y/n] ");
    let _ = io::stdout().flush();
    let mut answer = String::new();
    let _ = io::stdin().read_line(&mut answer);
    !matches!(answer.trim().to_lowercase().as_str(), "n" | "no")
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|a| a == name);
    if has("--version") {
        println!("XNOTIX {}", install::VERSION);
        return ExitCode::SUCCESS;
    }
    let options = Options::read(&arguments);
    let places = install::Places::new(options.test.as_deref());
    let wish = if has("--toggle") { "toggle" } else if has("--quit") || has("--install") || has("--uninstall") { "quit" } else if has("--snapshot") { "snapshot" } else { "show" };
    let mut door = match open_door(options.port, wish) {
        Ok(door) => door,
        Err(problem) => return fail(&format!("it can't use its folder for running programs: {problem}")),
    };
    if has("--install") || has("--uninstall") {
        // The one that was running needs a moment to close.
        for _ in 0..50 {
            if door.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            door = open_door(options.port, "quit").unwrap_or(None);
        }
        drop(door);
        if has("--uninstall") {
            if options.test.is_none() {
                settings::set_starts_by_itself(None);
            }
            places.remove();
            // A test never touches the real settings.
            let folder = options.data.or(options.test.map(|test| test.join("data"))).unwrap_or_else(|| sys::config_folder().join("XNOTIX"));
            if !folder.exists() {
                println!("XNOTIX is removed.");
            } else if keeps_settings() {
                println!("XNOTIX is removed. Your settings are still in {}.", folder.display());
            } else {
                settings::delete(&folder);
                println!("XNOTIX and its settings are removed.");
            }
            return ExitCode::SUCCESS;
        }
        let is_first = !places.exe().exists();
        return match places.install() {
            Ok(()) => {
                println!("XNOTIX is installed as {}. You can also start it from your desktop's menu.", places.exe().display());
                if options.test.is_some() {
                    return ExitCode::SUCCESS;
                }
                if is_first {
                    settings::set_starts_by_itself(Some(&places.exe()));
                    println!("It starts when you sign in. You can turn that off in the control center, under Widget and system.");
                }
                let problem = Command::new(places.exe()).args(arguments.iter().filter(|a| *a != "--install")).exec();
                fail(&format!("the installed copy doesn't start: {problem}"))
            }
            Err(problem) => fail(&format!("it can't be installed: {problem}")),
        };
    }
    let Some(door) = door else { return ExitCode::SUCCESS };
    if wish == "quit" {
        return ExitCode::SUCCESS; // Nothing was running.
    }

    if let Err(problem) = sys::connect() {
        return fail(&problem);
    }
    if options.data.is_none() && options.test.is_none() {
        settings::renew_start_file();
    }
    desktop::start();
    hear_signals();
    listen(door.listener);
    let Some(mut app) = App::new(options) else { return fail("the desktop doesn't give it any windows") };
    run(&mut app);
    app.close();
    if app.restarts {
        drop(door._lock);
        app.restart();
    }
    ExitCode::SUCCESS
}

fn fail(problem: &str) -> ExitCode {
    eprintln!("XNOTIX doesn't start: {problem}");
    ExitCode::FAILURE
}

/// Handles what happens, and draws a frame whenever something has changed.
fn run(app: &mut App) {
    let mut next_frame = Instant::now();
    loop {
        while let Some(input) = sys::next() {
            app.handle(input);
            if app.has_quit {
                return;
            }
        }
        app.refresh_tray();
        if !app.needs_frame() {
            sys::wait(None);
            continue;
        }
        let now = Instant::now();
        if now < next_frame {
            sys::wait(Some(next_frame));
            continue;
        }
        app.frame();
        // Frames keep their distance, also when one took a little longer.
        let pause = Duration::from_secs_f64(sys::frame_time());
        next_frame = if now - next_frame < pause { next_frame + pause } else { now + pause };
    }
}
