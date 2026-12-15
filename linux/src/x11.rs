//! Windows, the pointer, the keyboard, the clipboard and the screens, through X11.
//!
//! Desktops with Wayland run this through XWayland. Wayland itself doesn't let a program decide where its
//! windows are, and a widget at the edge of the screen can't do without that.

use crate::desktop;
use crate::gfx::Surface;
use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};
use rustix::fd::OwnedFd;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use unicode_normalization::char::compose;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::cursor::Handle as Cursors;
use x11rb::properties::{WmHints, WmSizeHints, WmSizeHintsSpecification};
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xfixes::{self, ConnectionExt as _};
use x11rb::protocol::xinput::{self, ConnectionExt as _, DeviceClassData, Fp3232, PointerEventFlags, ScrollType, XIEventMask};
use x11rb::protocol::xproto::*;
use x11rb::resource_manager;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE};

pub type Window = u32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// A part of the screen, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { left: x, top: y, right: x + w, bottom: y + h }
    }

    fn size(&self) -> (i32, i32) {
        (self.right - self.left, self.bottom - self.top)
    }

    fn common(&self, other: &Self) -> Self {
        Self { left: self.left.max(other.left), top: self.top.max(other.top), right: self.right.min(other.right), bottom: self.bottom.min(other.bottom) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// In physical pixels.
    pub bounds: Area,
    /// Without the bars of the desktop.
    pub area: Area,
    pub is_main: bool,
}

/// What a window is for. It decides who places it, and what's above it.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The widget. The desktop knows it, so other windows can cover it.
    Stack,
    /// Above everything, and never takes the keyboard.
    PopUp,
    Menu,
    /// With a title bar.
    Normal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Left,
    Right,
}

/// Where the pointer is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct At {
    /// In the window.
    pub x: i32,
    pub y: i32,
    pub on_screen: Point,
    /// The Shift key is down.
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Tab,
    Enter,
    Escape,
    Backspace,
    Delete,
    Home,
    End,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Menu,
    Letter(char),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

pub enum Event {
    Press(Button, At),
    Move { at: At, is_down: bool },
    Release(Button, At),
    /// The pointer is somewhere else now.
    Left,
    /// 120 is one step of a wheel, away from the user.
    Wheel(At, f64),
    /// A two-finger swipe on a touchpad. Positive numbers mean the fingers move left.
    Sideways(At, f64),
    Key(Key, Held),
    /// The text that `ask_clipboard` asked for.
    Paste(String),
    Focus(bool),
    Moved(Point),
    Resized(i32, i32),
    Visible(bool),
    Close,
}

/// What other threads and programs say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Message {
    Phone,
    Update,
    Show,
    /// From the key that shows or hides the widget.
    Toggle,
    /// This item of the menu next to the clock.
    Tray(usize),
    Quit,
    TrayReady,
    /// Writes what the windows show to files, for tests.
    #[cfg(feature = "snapshots")]
    Snapshot,
    /// The theme, the wallpaper, the bars or the screens.
    DesktopChanged,
    /// Another window is in use.
    WindowChanged,
    WokeUp,
    /// A screen reader wants to know what's in the windows.
    ReaderStarted,
    /// A screen reader presses the part with this number. `how` is 0 for that, or 1 or -1 to move a slider.
    Pressed { window: Window, number: u64, how: i32 },
}

pub enum Input {
    Window(Window, Event),
    Message(Message),
    Timer(usize),
}

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        WM_PROTOCOLS, WM_DELETE_WINDOW, WM_STATE, UTF8_STRING, CLIPBOARD, TARGETS, TIMESTAMP, TEXT, INCR,
        PLAIN: b"text/plain;charset=utf-8",
        _NET_WM_NAME, _NET_WM_PID, _NET_WM_PING, _NET_WM_ICON, _NET_WM_DESKTOP, _NET_WM_USER_TIME, _NET_ACTIVE_WINDOW,
        _NET_WM_STATE, _NET_WM_STATE_ABOVE, _NET_WM_STATE_SKIP_TASKBAR, _NET_WM_STATE_SKIP_PAGER, _NET_WM_STATE_STICKY, _NET_WM_STATE_FULLSCREEN,
        _NET_WM_WINDOW_TYPE, _NET_WM_WINDOW_TYPE_NORMAL, _NET_WM_WINDOW_TYPE_NOTIFICATION, _NET_WM_WINDOW_TYPE_POPUP_MENU,
        _NET_WORKAREA, _NET_CURRENT_DESKTOP, _NET_CLIENT_LIST, _GTK_THEME_VARIANT, _MOTIF_WM_HINTS, _XROOTPMAP_ID,
        XNOTIX_PASTE,
    }
}

struct Display {
    connection: RustConnection,
    root: Window,
    root_visual: u32,
    visual: u32,
    colormap: u32,
    gc: u32,
    atoms: Atoms,
    /// Never shown. Owns the clipboard.
    hidden: Window,
    /// Who owns this draws see-through windows.
    compositor: Atom,
    arrow: u32,
    beam: u32,
}

struct Shown {
    kind: Kind,
    place: Area,
    /// Where the window begins in its picture. The stack leaves out what would be behind the edge of the screen.
    cut: Point,
    is_mapped: bool,
    is_on_top: bool,
    pixmap: u32,
    /// What the pixmap shows, to send only what's new.
    pixels: Vec<u8>,
    size: (i32, i32),
    shape: Vec<Rectangle>,
    has_beam: bool,
}

/// One direction of a wheel or a touchpad. Its number only says how far it has turned since the start.
struct Wheel {
    device: u16,
    number: u16,
    is_vertical: bool,
    increment: f64,
    last: Option<f64>,
}

#[derive(Default)]
struct State {
    windows: HashMap<Window, Shown>,
    timers: BTreeMap<usize, (Instant, Duration)>,
    queue: VecDeque<Input>,
    wheels: Vec<Wheel>,
    keys: Keys,
    dead: Option<char>,
    copied: Option<String>,
    pastes_into: Window,
    screens: Vec<Screen>,
    scale: f32,
    /// Seconds between two pictures of the fastest screen.
    frame: f64,
    time: u32,
    hotkey: Option<(u16, u8)>,
    /// What's behind an open menu on Wayland, and the menu.
    backdrop: Option<(Window, Window)>,
    changed: bool,
}

static DISPLAY: OnceLock<Display> = OnceLock::new();
static INBOX: Mutex<Vec<Message>> = Mutex::new(vec![]);
static WAKE: OnceLock<OwnedFd> = OnceLock::new();

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn x() -> &'static Display {
    DISPLAY.get().expect("no display")
}

fn state<T>(work: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(work)
}

/// Can be called on every thread.
pub fn send(message: Message) {
    if let Ok(mut inbox) = INBOX.lock() {
        if !inbox.contains(&message) {
            inbox.push(message);
        }
    }
    wake();
}

/// Safe inside a signal handler too.
pub fn wake() {
    if let Some(wake) = WAKE.get() {
        let _ = rustix::io::write(wake, &1u64.to_ne_bytes());
    }
}

// Start

pub fn connect() -> Result<(), String> {
    let _ = WAKE.set(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).map_err(|e| e.to_string())?);
    let display = open().map_err(|e| format!("it can't use the screen: {e}"))?;
    let _ = DISPLAY.set(display);
    state(|s| s.keys = Keys::read());
    refresh_screens();
    Ok(())
}

fn open() -> Result<Display, Box<dyn std::error::Error>> {
    let (connection, number) = x11rb::connect(None)?;
    let c = &connection;
    let screen = &c.setup().roots[number];
    let (root, root_visual) = (screen.root, screen.root_visual);
    let is_clear = |v: &&Visualtype| v.class == VisualClass::TRUE_COLOR && v.red_mask == 0xFF0000 && v.blue_mask == 0xFF;
    let visual = screen.allowed_depths.iter().filter(|d| d.depth == 32).flat_map(|d| &d.visuals).find(is_clear).ok_or("The screen has no see-through windows.")?.visual_id;
    let atoms = Atoms::new(c)?.reply()?;
    let compositor = c.intern_atom(false, format!("_NET_WM_CM_S{number}").as_bytes())?.reply()?.atom;

    let colormap = c.generate_id()?;
    c.create_colormap(ColormapAlloc::NONE, colormap, root, visual)?;
    // A graphics context belongs to one depth, which it takes from what it's made for.
    let (pixmap, gc) = (c.generate_id()?, c.generate_id()?);
    c.create_pixmap(32, pixmap, root, 1, 1)?;
    c.create_gc(gc, pixmap, &CreateGCAux::new().graphics_exposures(0))?;
    c.free_pixmap(pixmap)?;
    let hidden = c.generate_id()?;
    c.create_window(COPY_DEPTH_FROM_PARENT, hidden, root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new().override_redirect(1).event_mask(EventMask::PROPERTY_CHANGE))?;

    c.randr_query_version(1, 5)?.reply()?;
    c.randr_select_input(root, randr::NotifyMask::SCREEN_CHANGE)?;
    c.shape_query_version()?.reply()?;
    c.xfixes_query_version(5, 0)?.reply()?;
    c.xfixes_select_selection_input(hidden, compositor, xfixes::SelectionEventMask::SET_SELECTION_OWNER | xfixes::SelectionEventMask::SELECTION_WINDOW_DESTROY)?;
    let pointer = c.xinput_xi_query_version(2, 2)?.reply()?;
    if (pointer.major_version, pointer.minor_version) < (2, 1) {
        return Err("The screen's server is too old. It needs version 2.1 of XInput.".into());
    }
    c.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY))?;

    let database = resource_manager::new_from_default(c)?;
    let cursors = Cursors::new(c, number, &database)?.reply()?;
    let (arrow, beam) = (cursors.load_cursor(c, "left_ptr")?, cursors.load_cursor(c, "xterm")?);
    c.flush()?;
    Ok(Display { root, root_visual, visual, colormap, gc, atoms, hidden, compositor, arrow, beam, connection })
}

// Waiting

/// Starts a timer, or starts it again. It repeats until it's stopped.
pub fn timer(id: usize, milliseconds: u64) {
    let pause = Duration::from_millis(milliseconds);
    state(|s| s.timers.insert(id, (Instant::now() + pause, pause)));
}

pub fn stop_timer(id: usize) {
    state(|s| s.timers.remove(&id));
}

/// The next thing that happened, if there is one.
pub fn next() -> Option<Input> {
    loop {
        if let Some(input) = state(|s| s.queue.pop_front()) {
            return Some(input);
        }
        match x().connection.poll_for_event() {
            Ok(Some(event)) => {
                read(event);
                continue;
            }
            Ok(None) => {}
            // The desktop has ended.
            Err(_) => return Some(Input::Message(Message::Quit)),
        }
        if state(|s| std::mem::take(&mut s.changed)) {
            refresh_screens();
            return Some(Input::Message(Message::DesktopChanged));
        }
        let message = INBOX.lock().ok().filter(|inbox| !inbox.is_empty()).map(|mut inbox| inbox.remove(0));
        if let Some(message) = message {
            return Some(Input::Message(message));
        }
        let now = Instant::now();
        let id = state(|s| {
            let (id, (due, pause)) = s.timers.iter_mut().find(|(_, (due, _))| *due <= now)?;
            *due = now + *pause;
            Some(*id)
        })?;
        if id == SETTLED {
            stop_timer(SETTLED);
            read_places();
            continue;
        }
        return Some(Input::Timer(id));
    }
}

/// Sleeps until something happens, but not longer than until this moment.
pub fn wait(until: Option<Instant>) {
    let connection = &x().connection;
    if connection.flush().is_err() {
        return;
    }
    // Answers can bring events with them, which are already here then.
    if let Ok(Some(event)) = connection.poll_for_event() {
        return read(event);
    }
    let due = state(|s| s.timers.values().map(|(due, _)| *due).chain(until).min());
    let left = due.map(|due| due.saturating_duration_since(Instant::now()));
    let left = left.map(|left| Timespec { tv_sec: left.as_secs() as i64, tv_nsec: left.subsec_nanos() as _ });
    let Some(wake) = WAKE.get() else { return };
    let mut sources = [PollFd::new(connection.stream(), PollFlags::IN), PollFd::new(wake, PollFlags::IN)];
    if poll(&mut sources, left.as_ref()).is_ok() && sources[1].revents().contains(PollFlags::IN) {
        let mut count = [0; 8];
        let _ = rustix::io::read(wake, &mut count);
    }
}

// Windows

fn set_atoms(window: Window, property: impl Into<u32>, atoms: &[u32]) {
    let _ = x().connection.change_property32(PropMode::REPLACE, window, property.into(), AtomEnum::ATOM, atoms);
}

fn set_number(window: Window, property: impl Into<u32>, number: u32) {
    let _ = x().connection.change_property32(PropMode::REPLACE, window, property.into(), AtomEnum::CARDINAL, &[number]);
}

/// Asks the window manager for something.
fn ask(window: Window, kind: Atom, data: [u32; 5]) {
    let event = ClientMessageEvent::new(32, window, kind, data);
    let _ = x().connection.send_event(false, x().root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event);
}

pub fn create(kind: Kind, title: &str, place: Area) -> Option<Window> {
    let d = x();
    let (c, a) = (&d.connection, &d.atoms);
    let window = c.generate_id().ok()?;
    let events = EventMask::KEY_PRESS | EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY | EventMask::FOCUS_CHANGE;
    let mut look = CreateWindowAux::new().event_mask(events).colormap(d.colormap).border_pixel(0).bit_gravity(Gravity::NORTH_WEST).cursor(d.arrow);
    look = look.override_redirect(u32::from(matches!(kind, Kind::PopUp | Kind::Menu)));
    if kind != Kind::Normal {
        look = look.background_pixel(0);
    }
    let (w, h) = ((place.right - place.left).max(1), (place.bottom - place.top).max(1));
    c.create_window(32, window, d.root, place.left as i16, place.top as i16, w as u16, h as u16, 0, WindowClass::INPUT_OUTPUT, d.visual, &look).ok()?;

    let _ = c.change_property8(PropMode::REPLACE, window, AtomEnum::WM_NAME, AtomEnum::STRING, title.as_bytes());
    let _ = c.change_property8(PropMode::REPLACE, window, a._NET_WM_NAME, a.UTF8_STRING, title.as_bytes());
    // The second one is the name of the .desktop file, so desktops know which program it is.
    let _ = c.change_property8(PropMode::REPLACE, window, AtomEnum::WM_CLASS, AtomEnum::STRING, b"xnotix\0xnotix\0");
    set_number(window, a._NET_WM_PID, std::process::id());
    set_atoms(window, a.WM_PROTOCOLS, &[a.WM_DELETE_WINDOW, a._NET_WM_PING]);
    set_atoms(window, a._NET_WM_WINDOW_TYPE, &[match kind {
        Kind::PopUp => a._NET_WM_WINDOW_TYPE_NOTIFICATION,
        Kind::Menu => a._NET_WM_WINDOW_TYPE_POPUP_MENU,
        Kind::Stack | Kind::Normal => a._NET_WM_WINDOW_TYPE_NORMAL,
    }]);
    let _ = WmHints { input: Some(kind != Kind::PopUp), ..Default::default() }.set(c, window);
    if kind == Kind::Stack {
        // No title bar and no border.
        let _ = c.change_property32(PropMode::REPLACE, window, a._MOTIF_WM_HINTS, a._MOTIF_WM_HINTS, &[2, 0, 0, 0, 0]);
    }
    let pointer = XIEventMask::BUTTON_PRESS | XIEventMask::BUTTON_RELEASE | XIEventMask::MOTION | XIEventMask::ENTER | XIEventMask::LEAVE;
    let all_pointers = u8::from(xinput::Device::ALL_MASTER) as u16;
    let _ = c.xinput_xi_select_events(window, &[xinput::EventMask { deviceid: all_pointers, mask: vec![pointer] }]);

    let shown = Shown { kind, place: Area { right: place.left + w, bottom: place.top + h, ..place }, cut: Point::default(), is_mapped: false, is_on_top: false, pixmap: NONE, pixels: vec![], size: (0, 0), shape: vec![], has_beam: false };
    state(|s| s.windows.insert(window, shown));
    Some(window)
}

pub fn destroy(window: Window) {
    if let Some(shown) = state(|s| s.windows.remove(&window)) {
        if shown.pixmap != NONE {
            let _ = x().connection.free_pixmap(shown.pixmap);
        }
        let _ = x().connection.destroy_window(window);
    }
}

/// The icon in the task bar, as 0xAARRGGBB numbers after the width and the height.
pub fn set_icon(window: Window, icons: &[u32]) {
    let a = &x().atoms;
    let _ = x().connection.change_property32(PropMode::REPLACE, window, a._NET_WM_ICON, AtomEnum::CARDINAL, icons);
}

/// Dark or light title bar.
pub fn set_dark(window: Window, dark: bool) {
    let a = &x().atoms;
    let _ = x().connection.change_property8(PropMode::REPLACE, window, a._GTK_THEME_VARIANT, a.UTF8_STRING, if dark { b"dark" } else { b"light" });
}

/// The window can't be made smaller than this.
pub fn set_least_size(window: Window, w: i32, h: i32) {
    let Some(place) = state(|s| s.windows.get(&window).map(|s| s.place)) else { return };
    let hints = WmSizeHints {
        position: Some((WmSizeHintsSpecification::UserSpecified, place.left, place.top)),
        size: Some((WmSizeHintsSpecification::ProgramSpecified, place.right - place.left, place.bottom - place.top)),
        min_size: Some((w, h)),
        ..Default::default()
    };
    let _ = hints.set_normal_hints(&x().connection, window);
}

/// A window of the widget always has exactly the size that it wants.
fn fix_size(window: Window, place: &Area) {
    let (w, h) = (place.right - place.left, place.bottom - place.top);
    let hints = WmSizeHints {
        position: Some((WmSizeHintsSpecification::UserSpecified, place.left, place.top)),
        size: Some((WmSizeHintsSpecification::UserSpecified, w, h)),
        min_size: Some((w, h)),
        max_size: Some((w, h)),
        win_gravity: Some(Gravity::STATIC),
        ..Default::default()
    };
    let _ = hints.set_normal_hints(&x().connection, window);
}

/// The part of the stack's window that can be seen. Many desktops push a window back in if it reaches over the
/// edge, but the stack's shadow does that, because it's wider than the space around the cards.
fn visible_part(place: Area, screens: &[Screen], scale: f32) -> Area {
    let margin = (24.0 * scale) as i32;
    let near = |edge: i32, inner: i32, outer: i32| if (edge - inner).abs() <= margin { inner } else { outer };
    let parts = screens.iter().filter_map(|screen| {
        let (all, free) = (&screen.bounds, &screen.area);
        let limits = Area {
            left: near(place.left, free.left, all.left),
            // Nothing can be above the work area. That's where title bars go.
            top: free.top,
            right: near(place.right, free.right, all.right),
            bottom: near(place.bottom, free.bottom, all.bottom),
        };
        let part = place.common(&limits);
        (part.left < part.right && part.top < part.bottom).then_some(part)
    });
    let both = |a: Area, b: Area| Area { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) };
    parts.reduce(both).unwrap_or(place)
}

/// While the widget moves, the desktop's answers come late. So its place is read a little later.
const SETTLED: usize = usize::MAX;

fn move_to(window: Window, place: &Area) {
    let (w, h) = ((place.right - place.left).max(1) as u32, (place.bottom - place.top).max(1) as u32);
    let _ = x().connection.configure_window(window, &ConfigureWindowAux::new().x(place.left).y(place.top).width(w).height(h));
}

fn read_places() {
    let d = x();
    let stacks: Vec<(Window, Area, Point)> = state(|s| s.windows.iter().filter(|(_, s)| s.kind == Kind::Stack && s.is_mapped).map(|(w, s)| (*w, s.place, s.cut)).collect());
    for (window, place, cut) in stacks {
        let Some(now) = d.connection.translate_coordinates(window, d.root, 0, 0).ok().and_then(|r| r.reply().ok()) else { continue };
        let now = Point { x: now.dst_x as i32, y: now.dst_y as i32 };
        if now != (Point { x: place.left, y: place.top }) {
            state(|s| {
                if let Some(shown) = s.windows.get_mut(&window) {
                    shown.place = Area::new(now.x, now.y, place.right - place.left, place.bottom - place.top);
                }
                s.queue.push_back(Input::Window(window, Event::Moved(Point { x: now.x - cut.x, y: now.y - cut.y })));
            });
        }
    }
}

/// What time it is for the screen's server. Desktops compare it with the last key or click, so that no window takes
/// the keyboard away from somebody who's typing.
fn server_time() -> u32 {
    let d = x();
    // Every change of a property is reported together with the time.
    let _ = d.connection.change_property8(PropMode::REPLACE, d.hidden, AtomEnum::WM_NAME, AtomEnum::STRING, b"XNOTIX");
    if d.connection.flush().is_err() {
        return CURRENT_TIME;
    }
    while let Ok(event) = d.connection.wait_for_event() {
        match event {
            x11rb::protocol::Event::PropertyNotify(e) if e.window == d.hidden && e.atom == u32::from(AtomEnum::WM_NAME) => return e.time,
            other => read(other),
        }
    }
    CURRENT_TIME
}

pub fn show(window: Window, activate: bool) {
    let d = x();
    let (c, a) = (&d.connection, &d.atoms);
    // 0 means: don't take the keyboard away from the window in use.
    let time = if activate { server_time().max(1) } else { 0 };
    let Some((kind, is_mapped, is_on_top, place)) = state(|s| s.windows.get_mut(&window).map(|s| (s.kind, std::mem::replace(&mut s.is_mapped, true), s.is_on_top, s.place))) else { return };
    if !is_mapped {
        if kind == Kind::Stack {
            // Window managers forget these while a window is hidden.
            let mut states = vec![a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER, a._NET_WM_STATE_STICKY];
            states.extend(is_on_top.then_some(a._NET_WM_STATE_ABOVE));
            set_atoms(window, a._NET_WM_STATE, &states);
            set_number(window, a._NET_WM_DESKTOP, u32::MAX);
            fix_size(window, &place);
        }
        set_number(window, a._NET_WM_USER_TIME, time);
        let _ = c.map_window(window);
        if kind == Kind::Stack {
            move_to(window, &place);
            timer(SETTLED, 300);
        }
    }
    if matches!(kind, Kind::PopUp | Kind::Menu) {
        let _ = c.configure_window(window, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
    }
    if activate {
        // 2 is what task bars say. Others are refused sometimes.
        ask(window, a._NET_ACTIVE_WINDOW, [2, time, 0, 0, 0]);
    }
    let _ = c.flush();
}

pub fn hide(window: Window) {
    let d = x();
    let was_mapped = state(|s| {
        let shown = s.windows.get_mut(&window)?;
        if shown.pixmap != NONE {
            let _ = d.connection.free_pixmap(shown.pixmap);
        }
        (shown.pixmap, shown.pixels, shown.size, shown.shape) = (NONE, vec![], (0, 0), vec![]);
        Some(std::mem::take(&mut shown.is_mapped))
    });
    if was_mapped == Some(true) {
        let _ = d.connection.unmap_window(window);
        // Tells the window manager that it's not just minimized.
        let event = UnmapNotifyEvent { response_type: UNMAP_NOTIFY_EVENT, sequence: 0, event: d.root, window, from_configure: false };
        let _ = d.connection.send_event(false, d.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event);
        let _ = d.connection.flush();
    }
}

pub fn set_on_top(window: Window, on_top: bool) {
    let a = &x().atoms;
    let is_mapped = state(|s| s.windows.get_mut(&window).filter(|s| s.is_on_top != on_top).is_some_and(|s| {
        s.is_on_top = on_top;
        s.is_mapped
    }));
    if is_mapped {
        ask(window, a._NET_WM_STATE, [u32::from(on_top), a._NET_WM_STATE_ABOVE, 0, 1, 0]);
    }
}

/// The pointer looks like a text cursor, or like an arrow.
pub fn set_beam(window: Window, on: bool) {
    let has_changed = state(|s| s.windows.get_mut(&window).is_some_and(|s| std::mem::replace(&mut s.has_beam, on) != on));
    if has_changed {
        let cursor = if on { x().beam } else { x().arrow };
        let _ = x().connection.change_window_attributes(window, &ChangeWindowAttributesAux::new().cursor(cursor));
    }
}

/// Menus close when something else is clicked, so they hear about every click.
pub fn grab_input(window: Window) {
    if desktop::is_wayland() {
        catch_clicks_behind(window);
    }
    let (c, time) = (&x().connection, CURRENT_TIME);
    let _ = c.grab_keyboard(true, window, time, GrabMode::ASYNC, GrabMode::ASYNC);
    // The same kind of events that windows get, all of them for this one.
    let mask = XIEventMask::BUTTON_PRESS | XIEventMask::BUTTON_RELEASE | XIEventMask::MOTION;
    let pointer = main_pointer();
    let _ = c.xinput_xi_grab_device(window, time, x().arrow, pointer, GrabMode::ASYNC, GrabMode::ASYNC, xinput::GrabOwner::NO_OWNER, &[u32::from(mask)]);
    let _ = c.flush();
}

/// On Wayland, nobody hears about clicks on other programs. So a window that can't be seen is behind the menu.
fn catch_clicks_behind(menu: Window) {
    let d = x();
    let (c, a) = (&d.connection, &d.atoms);
    let bounds = state(|s| s.screens.iter().map(|s| s.bounds).reduce(|a, b| Area { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }));
    let (Some(all), Ok(window)) = (bounds, c.generate_id()) else { return };
    // One as large as the screen would count as a program in full screen, and GNOME would hide its bar.
    let (w, h) = (all.right - all.left - 1, all.bottom - all.top - 1);
    let look = CreateWindowAux::new().colormap(d.colormap).border_pixel(0).background_pixel(0).cursor(d.arrow).override_redirect(1);
    let _ = c.create_window(32, window, d.root, all.left as i16, all.top as i16, w as u16, h as u16, 0, WindowClass::INPUT_OUTPUT, d.visual, &look);
    set_atoms(window, a._NET_WM_WINDOW_TYPE, &[a._NET_WM_WINDOW_TYPE_POPUP_MENU]);
    let _ = WmHints { input: Some(false), ..Default::default() }.set(c, window);
    let all_pointers = u8::from(xinput::Device::ALL_MASTER) as u16;
    let _ = c.xinput_xi_select_events(window, &[xinput::EventMask { deviceid: all_pointers, mask: vec![XIEventMask::BUTTON_PRESS] }]);
    let _ = c.map_window(window);
    let _ = c.configure_window(menu, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
    state(|s| s.backdrop = Some((window, menu)));
}

/// The number of the device that stands for all mice and touchpads.
fn main_pointer() -> u16 {
    x().connection.xinput_xi_get_client_pointer(NONE).ok().and_then(|r| r.reply().ok()).filter(|r| r.set).map_or(2, |r| r.deviceid)
}

pub fn release_input() {
    if let Some((window, _)) = state(|s| s.backdrop.take()) {
        let _ = x().connection.destroy_window(window);
    }
    let _ = x().connection.xinput_xi_ungrab_device(CURRENT_TIME, main_pointer());
    let _ = x().connection.ungrab_keyboard(CURRENT_TIME);
    let _ = x().connection.flush();
}

/// Puts the picture on the screen. Clicks pass through where it's fully see-through, like on Windows.
pub fn present(window: Window, left: i32, top: i32, surface: &Surface) {
    let d = x();
    let c = &d.connection;
    let has_compositor = c.get_selection_owner(d.compositor).ok().and_then(|o| o.reply().ok()).is_none_or(|o| o.owner != NONE);
    let mut has_moved = false;
    state(|s| {
        let Some(shown) = s.windows.get_mut(&window) else { return };
        let (w, h) = (surface.w, surface.h);
        let stride = w as usize * 4;
        let pixels = surface.pixels();
        let is_new = shown.size != (w, h) || shown.pixmap == NONE;
        if is_new {
            if shown.pixmap != NONE {
                let _ = c.free_pixmap(shown.pixmap);
            }
            let Ok(pixmap) = c.generate_id() else { return };
            let _ = c.create_pixmap(32, pixmap, d.root, w as u16, h as u16);
            (shown.pixmap, shown.size) = (pixmap, (w, h));
        }

        let picture = Area::new(left, top, w, h);
        let place = if shown.kind == Kind::Stack { visible_part(picture, &s.screens, s.scale) } else { picture };
        let cut = Point { x: place.left - left, y: place.top - top };
        // Then everything has to be drawn again, not only what's new.
        let is_other_part = cut != shown.cut || place.size() != shown.place.size();

        // Only the rows that are different.
        let is_same = |row: usize| !is_new && pixels[row * stride..][..stride] == shown.pixels[row * stride..][..stride];
        let first = (0..h as usize).find(|row| !is_same(*row));
        let end = first.map(|first| (first..h as usize).rev().find(|row| !is_same(*row)).map_or(first, |row| row) + 1);
        if let (Some(first), Some(end)) = (first, end) {
            let most = ((c.maximum_request_bytes().min(1 << 20) - 64) / stride).max(1);
            for start in (first..end).step_by(most) {
                let rows = most.min(end - start);
                let data = &pixels[start * stride..(start + rows) * stride];
                let _ = c.put_image(ImageFormat::Z_PIXMAP, shown.pixmap, d.gc, w as u16, rows as u16, 0, start as i16, 0, 32, data);
            }
            shown.pixels.clear();
            shown.pixels.extend_from_slice(pixels);
        }
        shown.cut = cut;
        if shown.kind != Kind::Normal && (first.is_some() || is_other_part) {
            let shape = outline(pixels, w as usize, if has_compositor { 1 } else { 128 });
            let is_other = shape.len() != shown.shape.len() || shape.iter().zip(&shown.shape).any(|(a, b)| (a.x, a.y, a.width, a.height) != (b.x, b.y, b.width, b.height));
            if is_other || is_new || is_other_part {
                let (x, y) = (-cut.x as i16, -cut.y as i16);
                let _ = c.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::YX_BANDED, window, x, y, &shape);
                if !has_compositor {
                    let _ = c.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::YX_BANDED, window, x, y, &shape);
                }
                shown.shape = shape;
            }
        }
        if place != shown.place && shown.kind != Kind::Normal {
            if shown.kind == Kind::Stack && place.size() != shown.place.size() {
                fix_size(window, &place);
            }
            move_to(window, &place);
            shown.place = place;
            has_moved |= shown.kind == Kind::Stack;
        }
        let rows = if is_other_part { Some((0, h as usize)) } else { first.zip(end) };
        if let Some((first, end)) = rows {
            let _ = c.copy_area(shown.pixmap, window, d.gc, cut.x as i16, first as i16, 0, first as i16 - cut.y as i16, w as u16, (end - first) as u16);
        }
    });
    if has_moved {
        timer(SETTLED, 300);
    }
    let _ = c.flush();
}

/// The parts of a picture that are at least this solid, as few rectangles.
fn outline(pixels: &[u8], w: usize, least: u8) -> Vec<Rectangle> {
    let mut all: Vec<Rectangle> = vec![];
    let mut above: Vec<(u16, u16)> = vec![];
    let mut height = 0u16;
    let mut runs = vec![];
    let finish = |all: &mut Vec<Rectangle>, above: &[(u16, u16)], bottom: usize, height: u16| {
        all.extend(above.iter().map(|(start, end)| Rectangle { x: *start as i16, y: (bottom - height as usize) as i16, width: end - start, height }));
    };
    let rows = pixels.len() / (w * 4).max(1);
    for (y, row) in pixels.chunks_exact((w * 4).max(4)).enumerate() {
        runs.clear();
        let mut start = None;
        for (x, pixel) in row.chunks_exact(4).enumerate() {
            match (pixel[3] >= least, start) {
                (true, None) => start = Some(x),
                (false, Some(from)) => {
                    runs.push((from as u16, x as u16));
                    start = None;
                }
                _ => {}
            }
        }
        runs.extend(start.map(|from| (from as u16, w as u16)));
        if runs == above {
            height += 1;
        } else {
            finish(&mut all, &above, y, height);
            std::mem::swap(&mut above, &mut runs);
            height = 1;
        }
    }
    finish(&mut all, &above, rows, height);
    all
}

// Screens

fn numbers(window: Window, property: Atom) -> Vec<u32> {
    let reply = x().connection.get_property(false, window, property, AtomEnum::ANY, 0, 4096).ok().and_then(|r| r.reply().ok());
    reply.and_then(|r| r.value32().map(Iterator::collect)).unwrap_or_default()
}

fn refresh_screens() {
    let d = x();
    let c = &d.connection;
    let dpi = resource_manager::new_from_default(c).ok().and_then(|db| db.get_value::<f32>("Xft.dpi", "Xft.Dpi").ok().flatten());
    let monitors = c.randr_get_monitors(d.root, true).ok().and_then(|r| r.reply().ok()).map(|r| r.monitors).unwrap_or_default();
    let mut bounds: Vec<(Area, bool)> = monitors.iter().map(|m| (Area::new(m.x as i32, m.y as i32, m.width as i32, m.height as i32), m.primary)).collect();
    if bounds.is_empty() {
        let whole = c.get_geometry(d.root).ok().and_then(|g| g.reply().ok()).map_or((1920, 1080), |g| (g.width as i32, g.height as i32));
        bounds = vec![(Area::new(0, 0, whole.0, whole.1), true)];
    }
    let desktop = numbers(d.root, d.atoms._NET_CURRENT_DESKTOP).first().copied().unwrap_or(0) as usize;
    let areas = |numbers: &[u32]| numbers.chunks_exact(4).map(|n| Area::new(n[0] as i32, n[1] as i32, n[2] as i32, n[3] as i32)).collect::<Vec<_>>();
    // GNOME has one for each screen. The usual one is for all of them together.
    let name = format!("_GTK_WORKAREAS_D{desktop}");
    let each = c.intern_atom(true, name.as_bytes()).ok().and_then(|a| a.reply().ok()).map(|a| numbers(d.root, a.atom)).map(|n| areas(&n)).unwrap_or_default();
    let whole = areas(&numbers(d.root, d.atoms._NET_WORKAREA)).get(desktop).copied();
    let has_main = bounds.iter().any(|(_, is_main)| *is_main);
    let mut screens: Vec<Screen> = bounds
        .iter()
        .enumerate()
        .map(|(i, (bounds, is_main))| {
            let usable = |area: &Area| {
                let area = area.common(bounds);
                // It has to make sense, or the whole screen is used.
                ((area.right - area.left) * 2 > bounds.right - bounds.left && (area.bottom - area.top) * 2 > bounds.bottom - bounds.top).then_some(area)
            };
            let area = each.iter().find_map(usable).or_else(|| whole.as_ref().and_then(usable)).unwrap_or(*bounds);
            Screen { bounds: *bounds, area, is_main: *is_main || (!has_main && i == 0) }
        })
        .collect();
    screens.sort_by_key(|s| (!s.is_main, s.bounds.left, s.bounds.top));
    let frame = read_frame_time();
    state(|s| {
        s.frame = frame;
        s.screens = screens;
        s.scale = dpi.filter(|dpi| (48.0..=768.0).contains(dpi)).map_or(1.0, |dpi| (dpi / 96.0).max(1.0));
    });
}

pub fn screens() -> Vec<Screen> {
    state(|s| s.screens.clone())
}

/// The screen with this point, or the one that's nearest.
pub fn screen_at(point: Point) -> Screen {
    let distance = |s: &Screen| {
        let away = |v: i32, from: i32, to: i32| (from - v).max(v - to + 1).max(0) as i64;
        let (dx, dy) = (away(point.x, s.bounds.left, s.bounds.right), away(point.y, s.bounds.top, s.bounds.bottom));
        dx * dx + dy * dy
    };
    let nearest = state(|s| s.screens.iter().min_by_key(|s| distance(s)).copied());
    nearest.unwrap_or(Screen { bounds: Area::new(0, 0, 1920, 1080), area: Area::new(0, 0, 1920, 1080), is_main: true })
}

/// How many pixels one unit has. X11 has one number for all screens.
pub fn scale() -> f32 {
    state(|s| s.scale).max(1.0)
}

pub fn pointer() -> Point {
    let answer = x().connection.query_pointer(x().root).ok().and_then(|p| p.reply().ok());
    answer.map_or(Point::default(), |p| Point { x: p.root_x as i32, y: p.root_y as i32 })
}

pub fn frame_time() -> f64 {
    state(|s| s.frame).max(1.0 / 240.0)
}

fn read_frame_time() -> f64 {
    let d = x();
    let rate = || {
        let all = d.connection.randr_get_screen_resources_current(d.root).ok()?.reply().ok()?;
        let used: Vec<u32> = all.crtcs.iter().filter_map(|crtc| Some(d.connection.randr_get_crtc_info(*crtc, all.config_timestamp).ok()?.reply().ok()?.mode)).collect();
        let modes = all.modes.iter().filter(|m| used.contains(&m.id) && m.htotal > 0 && m.vtotal > 0);
        modes.map(|m| m.dot_clock as f64 / (m.htotal as f64 * m.vtotal as f64)).reduce(f64::max)
    };
    1.0 / rate().filter(|r| (20.0..=1000.0).contains(r)).unwrap_or(60.0)
}

/// Whether the window in use covers a whole screen, such as a game or a video.
pub fn is_full_screen() -> bool {
    let d = x();
    let active = numbers(d.root, d.atoms._NET_ACTIVE_WINDOW).first().copied().unwrap_or(NONE);
    active != NONE && numbers(active, d.atoms._NET_WM_STATE).contains(&d.atoms._NET_WM_STATE_FULLSCREEN)
}

/// The picture that older desktops keep of the wallpaper, made this small.
pub fn root_picture(width: u32) -> Option<crate::gfx::Picture> {
    let d = x();
    let pixmap = *numbers(d.root, d.atoms._XROOTPMAP_ID).first().filter(|p| **p != NONE)?;
    let size = d.connection.get_geometry(pixmap).ok()?.reply().ok()?;
    if size.depth != 24 && size.depth != 32 {
        return None;
    }
    let _ = d.root_visual;
    // Every few rows are enough for something so small.
    let height = (size.height as u32 * width / size.width.max(1) as u32).max(1);
    let mut pixels = vec![];
    for row in 0..height {
        let y = (row * size.height as u32 / height) as i16;
        let line = d.connection.get_image(ImageFormat::Z_PIXMAP, pixmap, 0, y, size.width, 1, !0).ok()?.reply().ok()?;
        for column in 0..width {
            let at = (column * size.width as u32 / width) as usize * 4;
            let pixel = line.data.get(at..at + 3)?;
            pixels.extend([pixel[0], pixel[1], pixel[2], 255]);
        }
    }
    Some(crate::gfx::Picture { w: width, h: height, pixels })
}

// What happens

fn read(event: x11rb::protocol::Event) {
    use x11rb::protocol::Event as X;
    let d = x();
    let a = &d.atoms;
    let add = |window: Window, event: Event| state(|s| s.queue.push_back(Input::Window(window, event)));
    let tell = |message: Message| state(|s| s.queue.push_back(Input::Message(message)));
    match event {
        X::XinputButtonPress(e) => match state(|s| s.backdrop.filter(|(window, _)| *window == e.event)) {
            Some((_, menu)) => add(menu, Event::Close),
            None => pointer_button(&e, true),
        },
        X::XinputButtonRelease(e) => pointer_button(&e, false),
        X::XinputMotion(e) => pointer_motion(&e),
        X::XinputEnter(e) => {
            read_wheels(e.deviceid);
            let at = At { x: e.event_x >> 16, y: e.event_y >> 16, on_screen: Point { x: e.root_x >> 16, y: e.root_y >> 16 }, shift: false };
            if e.mode == xinput::NotifyMode::NORMAL {
                add(e.event, Event::Move { at, is_down: e.buttons.first().is_some_and(|mask| mask & 2 != 0) });
            }
        }
        X::XinputLeave(e) if e.mode != xinput::NotifyMode::GRAB => add(e.event, Event::Left),
        #[cfg(feature = "snapshots")]
        X::Error(e) => eprintln!("{e:?}"),
        X::KeyPress(e) => {
            state(|s| s.time = e.time);
            if e.event == d.root {
                return tell(Message::Toggle);
            }
            if let Some((key, held)) = state(|s| s.read_key(e.detail, u16::from(e.state))) {
                add(e.event, Event::Key(key, held));
            }
        }
        X::MappingNotify(_) => {
            let keys = Keys::read();
            state(|s| s.keys = keys);
        }
        X::FocusIn(e) if !matches!(e.mode, NotifyMode::GRAB | NotifyMode::UNGRAB) && e.detail != NotifyDetail::POINTER => add(e.event, Event::Focus(true)),
        X::FocusOut(e) if !matches!(e.mode, NotifyMode::GRAB | NotifyMode::UNGRAB) && e.detail != NotifyDetail::POINTER => add(e.event, Event::Focus(false)),
        X::Expose(e) => state(|s| {
            if let Some(shown) = s.windows.get(&e.window).filter(|s| s.pixmap != NONE) {
                let _ = d.connection.copy_area(shown.pixmap, e.window, d.gc, e.x as i16 + shown.cut.x as i16, e.y as i16 + shown.cut.y as i16, e.x as i16, e.y as i16, e.width, e.height);
            }
        }),
        X::MapNotify(e) if e.window != d.root => add(e.window, Event::Visible(true)),
        X::UnmapNotify(e) if e.window != d.root => add(e.window, Event::Visible(false)),
        X::ConfigureNotify(e) if e.window == d.root => state(|s| s.changed = true),
        X::ConfigureNotify(e) => configured(&e),
        X::PropertyNotify(e) if e.window == d.root => {
            if e.atom == a._NET_ACTIVE_WINDOW {
                tell(Message::WindowChanged);
            } else if [a._NET_WORKAREA, a._NET_CURRENT_DESKTOP, a._XROOTPMAP_ID, u32::from(AtomEnum::RESOURCE_MANAGER)].contains(&e.atom) {
                state(|s| s.changed = true);
            }
        }
        X::RandrScreenChangeNotify(_) | X::XfixesSelectionNotify(_) => state(|s| {
            // Without someone who draws see-through windows, they need another shape.
            s.windows.values_mut().for_each(|shown| shown.pixels.iter_mut().take(4).for_each(|p| *p = !*p));
            s.changed = true;
        }),
        X::ClientMessage(e) if e.type_ == a.WM_PROTOCOLS && e.format == 32 => {
            let data = e.data.as_data32();
            if data[0] == a.WM_DELETE_WINDOW {
                add(e.window, Event::Close);
            } else if data[0] == a._NET_WM_PING {
                let answer = ClientMessageEvent { window: d.root, ..e };
                let _ = d.connection.send_event(false, d.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, answer);
            }
        }
        X::SelectionRequest(e) => answer_clipboard(&e),
        X::SelectionClear(e) if e.selection == a.CLIPBOARD => state(|s| s.copied = None),
        X::SelectionNotify(e) if e.property != NONE => {
            let reply = d.connection.get_property(true, d.hidden, a.XNOTIX_PASTE, AtomEnum::ANY, 0, 1 << 18).ok().and_then(|r| r.reply().ok());
            if let Some(reply) = reply.filter(|r| r.type_ != a.INCR && r.format == 8) {
                add(state(|s| s.pastes_into), Event::Paste(String::from_utf8_lossy(&reply.value).into_owned()));
            }
        }
        _ => {}
    }
}

fn configured(e: &ConfigureNotifyEvent) {
    let Some((kind, before, cut)) = state(|s| s.windows.get(&e.window).map(|s| (s.kind, s.place, s.cut))) else { return };
    if matches!(kind, Kind::PopUp | Kind::Menu) {
        return;
    }
    // Only what the window manager sends itself has the place on the screen. Others are from inside a frame.
    let is_on_screen = e.response_type & 0x80 != 0;
    let (mut left, mut top) = (e.x as i32, e.y as i32);
    if !is_on_screen {
        let d = x();
        let Some(place) = d.connection.translate_coordinates(e.window, d.root, 0, 0).ok().and_then(|r| r.reply().ok()) else { return };
        (left, top) = (place.dst_x as i32, place.dst_y as i32);
    }
    let place = Area::new(left, top, e.width as i32, e.height as i32);
    if kind == Kind::Stack && (place == before || state(|s| s.timers.contains_key(&SETTLED))) {
        return;
    }
    state(|s| {
        if let Some(shown) = s.windows.get_mut(&e.window) {
            shown.place = place;
        }
        s.queue.push_back(Input::Window(e.window, Event::Moved(Point { x: left - cut.x, y: top - cut.y })));
        if kind == Kind::Normal {
            s.queue.push_back(Input::Window(e.window, Event::Resized(e.width as i32, e.height as i32)));
        }
    });
}

// The pointer

fn at(e: &xinput::ButtonPressEvent) -> At {
    At { x: e.event_x >> 16, y: e.event_y >> 16, on_screen: Point { x: e.root_x >> 16, y: e.root_y >> 16 }, shift: e.mods.effective & 1 != 0 }
}

fn pointer_button(e: &xinput::ButtonPressEvent, is_down: bool) {
    let at = at(e);
    let add = |event: Event| state(|s| s.queue.push_back(Input::Window(e.event, event)));
    state(|s| s.time = e.time);
    match e.detail {
        1 => add(if is_down { Event::Press(Button::Left, at) } else { Event::Release(Button::Left, at) }),
        3 => add(if is_down { Event::Press(Button::Right, at) } else { Event::Release(Button::Right, at) }),
        // Wheels that only know whole steps. The others are in the motion events.
        4 | 5 if is_down && !e.flags.contains(PointerEventFlags::POINTER_EMULATED) => add(Event::Wheel(at, if e.detail == 4 { 120.0 } else { -120.0 })),
        _ => {}
    }
}

fn number(value: &Fp3232) -> f64 {
    value.integral as f64 + value.frac as f64 / 4_294_967_296.0
}

fn pointer_motion(e: &xinput::ButtonPressEvent) {
    let at = at(e);
    let is_down = e.button_mask.first().is_some_and(|mask| mask & 2 != 0);
    let (mut up, mut aside) = (0.0, 0.0);
    let mut has_wheel = false;
    state(|s| {
        s.time = e.time;
        // One bit for each number that's in the list of values.
        let mut values = e.axisvalues.iter();
        for (word, mask) in e.valuator_mask.iter().enumerate() {
            for bit in (0..32).filter(|bit| mask >> bit & 1 != 0) {
                let Some(value) = values.next().map(number) else { return };
                let index = (word * 32 + bit) as u16;
                if let Some(wheel) = s.wheels.iter_mut().find(|w| w.device == e.sourceid && w.number == index) {
                    has_wheel = true;
                    let steps = wheel.last.replace(value).map_or(0.0, |last| (value - last) / wheel.increment);
                    if wheel.is_vertical { up -= steps * 120.0 } else { aside += steps * 120.0 }
                }
            }
        }
    });
    let add = |event: Event| state(|s| s.queue.push_back(Input::Window(e.event, event)));
    if up != 0.0 {
        add(Event::Wheel(at, up));
    }
    // A wheel that tilts always moves whole steps. Only a touchpad can swipe.
    if aside != 0.0 && (aside % 120.0).abs() > 0.01 {
        add(Event::Sideways(at, aside));
    }
    if !has_wheel {
        add(Event::Move { at, is_down });
    }
}

/// Notes how far every wheel has turned until now. It may have turned over another window.
fn read_wheels(device: u16) {
    let Some(info) = x().connection.xinput_xi_query_device(u16::from(u8::from(xinput::Device::ALL))).ok().and_then(|r| r.reply().ok()) else { return };
    let mut wheels = vec![];
    for device in info.infos.iter().filter(|i| i.deviceid != device || i.attachment != 0) {
        for class in &device.classes {
            let DeviceClassData::Scroll(scroll) = &class.data else { continue };
            let increment = number(&scroll.increment);
            if increment == 0.0 {
                continue;
            }
            let last = device.classes.iter().find_map(|c| match &c.data {
                DeviceClassData::Valuator(v) if v.number == scroll.number => Some(number(&v.value)),
                _ => None,
            });
            wheels.push(Wheel { device: class.sourceid, number: scroll.number, is_vertical: scroll.scroll_type == ScrollType::VERTICAL, increment, last });
        }
    }
    state(|s| s.wheels = wheels);
}

// The keyboard

#[derive(Default)]
struct Keys {
    first: u8,
    /// How many letters each key has.
    each: usize,
    letters: Vec<u32>,
    /// The bits that say whether AltGr and Num Lock are on.
    alt_gr: u16,
    num_lock: u16,
}

const ALT_GR: [u32; 2] = [0xFE03, 0xFF7E];
const NUM_LOCK: u32 = 0xFF7F;

impl Keys {
    fn read() -> Self {
        let c = &x().connection;
        let (first, last) = (c.setup().min_keycode, c.setup().max_keycode);
        let mapping = c.get_keyboard_mapping(first, last - first + 1).ok().and_then(|r| r.reply().ok());
        let modifiers = c.get_modifier_mapping().ok().and_then(|r| r.reply().ok());
        let (Some(mapping), Some(modifiers)) = (mapping, modifiers) else { return Self::default() };
        let mut keys = Self { first, each: mapping.keysyms_per_keycode as usize, letters: mapping.keysyms, ..Default::default() };
        let each = modifiers.keycodes_per_modifier() as usize;
        for (i, code) in modifiers.keycodes.iter().enumerate().filter(|(_, code)| **code >= first) {
            let bit = 1 << (i / each.max(1));
            let symbols = keys.of(*code).to_vec();
            if symbols.iter().any(|s| ALT_GR.contains(s)) {
                keys.alt_gr |= bit;
            }
            if symbols.contains(&NUM_LOCK) {
                keys.num_lock |= bit;
            }
        }
        keys
    }

    fn of(&self, code: u8) -> &[u32] {
        let start = (code as usize).saturating_sub(self.first as usize) * self.each;
        self.letters.get(start..start + self.each).unwrap_or(&[])
    }

    /// The symbol that a key stands for right now.
    fn symbol(&self, code: u8, held: u16, group: usize) -> u32 {
        let symbols = self.of(code);
        let at = |i: usize| symbols.get(i).copied().unwrap_or(0);
        let shift = usize::from(held & 1 != 0);
        let is_number_pad = |symbol: u32| (0xFF80..=0xFFBD).contains(&symbol);
        if held & self.num_lock != 0 && is_number_pad(at(1)) && shift == 0 {
            return at(1);
        }
        // Two symbols for each of the two layouts, then the ones with AltGr.
        let third = if held & self.alt_gr != 0 { 4 } else { 0 };
        let choices = [third + group * 2 + shift, third + group * 2, third + shift, group * 2 + shift, group * 2, shift, 0];
        choices.into_iter().map(at).find(|s| *s != 0).unwrap_or(0)
    }

    fn code_of(&self, symbol: u32) -> Option<u8> {
        let place = self.letters.chunks(self.each.max(1)).position(|symbols| symbols.contains(&symbol))?;
        Some(self.first + place as u8)
    }
}

/// The mark that a dead key puts on the next letter.
fn mark(symbol: u32) -> Option<char> {
    const MARKS: [(u32, char); 16] = [
        (0xFE50, '\u{300}'),
        (0xFE51, '\u{301}'),
        (0xFE52, '\u{302}'),
        (0xFE53, '\u{303}'),
        (0xFE54, '\u{304}'),
        (0xFE55, '\u{306}'),
        (0xFE56, '\u{307}'),
        (0xFE57, '\u{308}'),
        (0xFE58, '\u{30A}'),
        (0xFE59, '\u{30B}'),
        (0xFE5A, '\u{30C}'),
        (0xFE5B, '\u{327}'),
        (0xFE5C, '\u{328}'),
        (0xFE60, '\u{323}'),
        (0xFE61, '\u{309}'),
        (0xFE62, '\u{31B}'),
    ];
    MARKS.iter().find(|(s, _)| *s == symbol).map(|(_, mark)| *mark)
}

impl State {
    fn read_key(&mut self, code: u8, bits: u16) -> Option<(Key, Held)> {
        let held = Held { shift: bits & 1 != 0, ctrl: bits & 4 != 0, alt: bits & 8 != 0 };
        let group = (bits >> 13 & 3) as usize;
        let symbol = self.keys.symbol(code, bits, group.min(1));
        let key = match symbol {
            0xFF09 | 0xFE20 => Key::Tab,
            0xFF0D | 0xFF8D => Key::Enter,
            0xFF1B => Key::Escape,
            0xFF08 => Key::Backspace,
            0xFFFF | 0xFF9F => Key::Delete,
            0xFF50 | 0xFF95 => Key::Home,
            0xFF51 | 0xFF96 => Key::Left,
            0xFF52 | 0xFF97 => Key::Up,
            0xFF53 | 0xFF98 => Key::Right,
            0xFF54 | 0xFF99 => Key::Down,
            0xFF55 | 0xFF9A => Key::PageUp,
            0xFF56 | 0xFF9B => Key::PageDown,
            0xFF57 | 0xFF9C => Key::End,
            0xFF67 => Key::Menu,
            _ => {
                if let Some(mark) = mark(symbol) {
                    self.dead = Some(mark);
                    return None;
                }
                let mut letter = xkeysym::Keysym::new(symbol).key_char().filter(|c| !c.is_control())?;
                // Shortcuts are the same on every keyboard layout.
                if held.ctrl && !letter.is_ascii() {
                    letter = xkeysym::Keysym::new(self.keys.symbol(code, 0, 0)).key_char()?;
                }
                let has_caps_lock = bits & 2 != 0;
                if has_caps_lock && letter.is_alphabetic() {
                    let mut other = if held.shift { letter.to_lowercase().to_string() } else { letter.to_uppercase().to_string() };
                    if other.chars().count() == 1 {
                        letter = other.remove(0);
                    }
                }
                if let Some(mark) = self.dead.take() {
                    letter = compose(letter, mark).unwrap_or(letter);
                }
                Key::Letter(letter)
            }
        };
        Some((key, held))
    }
}

/// The key that works everywhere: which keys have to be held, and the symbol. X11 only tells about it while
/// no window of Wayland has the keyboard.
pub fn set_hotkey(hotkey: Option<(Held, u32)>) {
    let d = x();
    let c = &d.connection;
    let wanted = hotkey.and_then(|(held, symbol)| {
        let bits = u16::from(held.shift) | u16::from(held.ctrl) << 2 | u16::from(held.alt) << 3;
        Some((bits, state(|s| s.keys.code_of(symbol))?))
    });
    let (before, num_lock) = state(|s| (std::mem::replace(&mut s.hotkey, wanted), s.keys.num_lock));
    if before == wanted {
        return;
    }
    // The locks don't matter. It's reported to the root window, even while one of these windows is in use.
    let ways = |bits: u16| [0, 2, num_lock, 2 | num_lock].map(|lock| ModMask::from(bits | lock));
    if let Some((bits, code)) = before {
        ways(bits).into_iter().for_each(|way| drop(c.ungrab_key(code, d.root, way)));
    }
    if let Some((bits, code)) = wanted {
        ways(bits).into_iter().for_each(|way| drop(c.grab_key(false, d.root, way, code, GrabMode::ASYNC, GrabMode::ASYNC)));
    }
    let _ = c.flush();
}

// The clipboard

/// Returns whether the text is in the clipboard now.
pub fn copy(text: &str) -> bool {
    let d = x();
    let time = state(|s| {
        s.copied = Some(text.into());
        s.time
    });
    let _ = d.connection.set_selection_owner(d.hidden, d.atoms.CLIPBOARD, time);
    let owner = d.connection.get_selection_owner(d.atoms.CLIPBOARD).ok().and_then(|r| r.reply().ok());
    owner.is_some_and(|o| o.owner == d.hidden)
}

/// Sends the clipboard's text to this window, as `Event::Paste`.
pub fn ask_clipboard(window: Window) {
    let d = x();
    let own = state(|s| {
        s.pastes_into = window;
        s.copied.clone()
    });
    match own {
        Some(text) => state(|s| s.queue.push_back(Input::Window(window, Event::Paste(text)))),
        None => drop(d.connection.convert_selection(d.hidden, d.atoms.CLIPBOARD, d.atoms.UTF8_STRING, d.atoms.XNOTIX_PASTE, state(|s| s.time))),
    }
}

fn answer_clipboard(e: &SelectionRequestEvent) {
    let d = x();
    let (c, a) = (&d.connection, &d.atoms);
    let property = if e.property == NONE { e.target } else { e.property };
    let text = state(|s| s.copied.clone()).unwrap_or_default();
    let text_kinds = [a.UTF8_STRING, a.PLAIN, a.TEXT, u32::from(AtomEnum::STRING)];
    let is_given = if e.target == a.TARGETS {
        let kinds = [&[a.TARGETS, a.TIMESTAMP][..], &text_kinds].concat();
        c.change_property32(PropMode::REPLACE, e.requestor, property, AtomEnum::ATOM, &kinds).is_ok()
    } else if e.target == a.TIMESTAMP {
        c.change_property32(PropMode::REPLACE, e.requestor, property, AtomEnum::INTEGER, &[e.time]).is_ok()
    } else if text_kinds.contains(&e.target) {
        let kind = if e.target == a.TEXT { a.UTF8_STRING } else { e.target };
        c.change_property8(PropMode::REPLACE, e.requestor, property, kind, text.as_bytes()).is_ok()
    } else {
        false
    };
    let answer = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: e.time,
        requestor: e.requestor,
        selection: e.selection,
        target: e.target,
        property: if is_given { property } else { NONE },
    };
    let _ = c.send_event(false, e.requestor, EventMask::NO_EVENT, answer);
    let _ = c.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_what_is_behind_the_edge() {
        let screen = |x: i32| Screen { bounds: Area::new(x, 0, 1920, 1080), area: Area::new(x, 27, 1920, 1053), is_main: x == 0 };
        let one = [screen(0)];
        let two = [screen(0), screen(1920)];
        // Next to the top right corner, the shadow is too wide for the space around it.
        assert_eq!(visible_part(Area::new(1532, 19, 396, 1061), &one, 1.0), Area::new(1532, 27, 388, 1053));
        // Nothing is cut where another screen goes on.
        assert_eq!(visible_part(Area::new(1532, 19, 396, 1061), &two, 1.0), Area::new(1532, 27, 396, 1053));
        // In the middle of everything, or nowhere near it.
        assert_eq!(visible_part(Area::new(500, 300, 396, 500), &one, 1.0), Area::new(500, 300, 396, 500));
        assert_eq!(visible_part(Area::new(-6000, 100, 396, 500), &one, 1.0), Area::new(-6000, 100, 396, 500));
    }

    #[test]
    fn finds_the_outline() {
        let pixel = |on: bool| if on { [9, 9, 9, 200] } else { [0; 4] };
        let rows = ["..##", "..##", "#..#", "...."];
        let pixels: Vec<u8> = rows.iter().flat_map(|r| r.chars()).flat_map(|c| pixel(c == '#')).collect();
        let shape: Vec<_> = outline(&pixels, 4, 1).iter().map(|r| (r.x, r.y, r.width, r.height)).collect();
        assert_eq!(shape, [(2, 0, 2, 2), (0, 2, 1, 1), (3, 2, 1, 1)]);
        assert!(outline(&pixels, 4, 201).is_empty());
    }

    #[test]
    fn knows_which_letter_a_key_is() {
        // A German keyboard: a, then dead acute, then q with @ as the third one.
        let letters = [0x61, 0x41, 0x61, 0x41, 0, 0, 0, 0, 0xFE51, 0xFE50, 0, 0, 0, 0, 0, 0, 0x71, 0x51, 0, 0, 0x40, 0, 0, 0].to_vec();
        let mut state = State { keys: Keys { first: 8, each: 8, letters, alt_gr: 0x80, num_lock: 0x10 }, ..Default::default() };
        let mut key = |code: u8, bits: u16| state.read_key(code, bits).map(|(key, _)| key);
        assert_eq!(key(8, 0), Some(Key::Letter('a')));
        assert_eq!(key(8, 1), Some(Key::Letter('A')));
        assert_eq!(key(8, 2), Some(Key::Letter('A')));
        assert_eq!(key(10, 0x80), Some(Key::Letter('@')));
        assert_eq!((key(9, 0), key(8, 0)), (None, Some(Key::Letter('á'))));
        assert_eq!(key(8, 0), Some(Key::Letter('a')));
    }
}
