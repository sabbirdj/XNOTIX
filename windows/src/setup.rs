//! The window that installs and removes XNOTIX: a glass card that changes its size and content.
//! The setup program shows it to install. The widget shows it to remove itself, with --uninstall.
//!
//! For testing:
//!   --test [folder]       use this folder and other registry keys instead of the real places
//!   --theme, --wallpaper and --at, like the widget

use crate::firewall::{self, Answer};
use crate::gfx::{Canvas, Color, Font, Picture, Rect, Stamp, TextStyle, fade, text};
use crate::glass::{Colors, Look, Wallpaper, draw_switch};
use crate::install::{self, Choices, NAME, Payload, Places, Report, Step, VERSION};
use crate::settings::Settings;
use crate::spot::{Hit, Spot, State, WM_PRESSED};
use crate::spring::{Motion, Spring};
use crate::stage::{self, Stage, place};
use crate::win::{self, wide};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("XNOTIX-Setup");
const WM_NEWS: u32 = WM_APP + 1;
const CLOSING: usize = 1;

/// The window's size. The card in it is as high as its page needs.
const WINDOW: (f32, f32) = (448.0, 700.0);
const CARD: f32 = 400.0;
const RADIUS: f32 = 34.0;
const PAD: f32 = 24.0;
const ICON: f32 = 84.0;
const GREEN: Color = 0xFF30B454;

const MAIN: Hit = Hit::Row(100, 0);
const SECOND: Hit = Hit::Row(101, 0);
const CLOSE: Hit = Hit::Row(102, 0);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Welcome,
    /// Asks whether the widget may look for new versions.
    Updates,
    Working,
    Done,
    /// The end of an update that the widget started. Closes by itself.
    Updated,
    /// Asks before removing.
    Remove,
    Removed,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Startup,
    Desktop,
    Firewall,
    Folder,
    KeepData,
    ShowApp,
    Nothing,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Switch(bool),
    Button(&'static str),
    Plain,
    Warning,
}

struct Row {
    act: Act,
    label: String,
    note: String,
    /// A path stays on one line.
    is_path: bool,
    kind: Kind,
    rect: Rect,
    part: Rect,
}

/// Where everything on a page is, measured from the card's corner.
struct Layout {
    title: String,
    lines: Vec<String>,
    rows: Vec<Row>,
    bar: Option<Rect>,
    main: Option<(String, Rect)>,
    is_danger: bool,
    second: Option<(String, Rect)>,
    footer: Option<(String, f32)>,
    can_close: bool,
    height: f32,
}

enum News {
    Step(Step),
    Installed(Result<Report, String>),
    Removed(Result<(), String>),
}

/// Waits until the window isn't busy, because Windows calls back meanwhile.
enum Later {
    PickFolder,
    ShowApp,
    Quit,
}

struct Setup {
    stage: Stage,
    is_removing: bool,
    page: Page,
    layout: Layout,
    places: Places,
    payload: Option<&'static Payload>,
    choices: Choices,
    asks_firewall: bool,
    asks_updates: bool,
    /// The widget started this, so there's nothing to ask.
    is_update: bool,
    /// The widget wasn't showing before that.
    was_hidden: bool,
    keep_data: bool,
    installed: Option<String>,
    /// The widget is there with its old name.
    is_renamed: bool,
    has_paired: bool,
    report: Option<Report>,
    problem: String,
    step: Step,
    look: Look,
    icon: Option<Picture>,
    news: Receiver<News>,
    send: Sender<News>,
    /// The result shows once the bar has arrived.
    result: Option<Page>,
    later: Vec<Later>,

    appear: Spring,
    height: Spring,
    content: Spring,
    bar: Spring,
    badge: Spring,
    switches: [Spring; 8],
    /// The page as it was last drawn, and the one that's fading out.
    drawn: Option<Stamp>,
    leaving: Option<Stamp>,
    last_frame: Option<Instant>,
}

impl Setup {
    fn new(window: HWND, options: &Options, payload: Option<&'static Payload>) -> Self {
        let places = options.places.clone();
        let mut wallpaper = Wallpaper::default();
        wallpaper.test_picture = options.wallpaper.clone();
        let look = wallpaper.look(&Settings::default(), options.theme.as_deref());
        let (send, news) = mpsc::channel();
        let installed = places.installed_version();
        let is_renamed = installed.is_none() && places.old.folder().is_some();
        let page = if payload.is_some() { Page::Welcome } else { Page::Remove };
        let settings = Settings::load(&places.data);
        // Only for a widget that's there. Otherwise this is a normal setup program.
        let is_update = options.is_update && installed.is_some();
        let mut setup = Self {
            stage: Stage::new(window, if payload.is_some() { "XNOTIX Setup" } else { "Remove XNOTIX" }),
            is_removing: payload.is_none(),
            page,
            layout: Layout::empty(),
            choices: Choices {
                // On at first. An update keeps what it was.
                startup: if is_renamed { places.old.starts_with_windows() } else { installed.is_none() || places.starts_with_windows() },
                desktop: places.has_desktop_link() || is_renamed && places.old.has_desktop_link(),
                firewall: !is_update,
                updates: None,
            },
            asks_updates: payload.is_some() && settings.check_updates.is_none(),
            is_update,
            was_hidden: options.was_hidden,
            asks_firewall: payload.is_some() && !firewall::is_allowed(&places.exe()),
            keep_data: true,
            has_paired: settings.has_paired,
            installed,
            is_renamed,
            places,
            payload,
            report: None,
            problem: String::new(),
            step: Step::Closing,
            look,
            icon: win::icon_picture(),
            news,
            send,
            result: None,
            later: vec![],
            appear: Spring::fine(0.0).response(0.45),
            height: Spring::new(0.0).response(0.5),
            content: Spring::fine(1.0).calm().response(0.35),
            bar: Spring::fine(0.0).calm().response(0.5),
            badge: Spring::fine(0.0).response(0.45),
            switches: [Spring::fine(0.0).response(0.3); 8],
            drawn: None,
            leaving: None,
            last_frame: None,
        };
        setup.arrange();
        setup.height.jump(setup.layout.height as f64);
        for spring in &mut setup.switches {
            spring.jump(spring.target);
        }
        setup.appear.target = 1.0;
        setup
    }

    /// In the middle of the screen with the pointer. On a small screen everything is a bit smaller.
    fn place(&mut self, at: Option<(i32, i32)>) {
        let screen = win::screen_at(win::pointer());
        let area = screen.area;
        let (width, height) = ((area.right - area.left) as f32, (area.bottom - area.top) as f32);
        self.stage.scale = win::scale_of(&screen).min(height / WINDOW.1).min(width / WINDOW.0).max(0.5);
        let s = self.stage.scale;
        (self.stage.w, self.stage.h) = ((WINDOW.0 * s) as i32, (WINDOW.1 * s) as i32);
        (self.stage.x, self.stage.y) = at.unwrap_or((area.left + (width as i32 - self.stage.w) / 2, area.top + (height as i32 - self.stage.h) / 2));
        self.stage.is_dirty = true;
    }

    // Pages

    fn go(&mut self, page: Page) {
        self.page = page;
        self.leaving = self.drawn.take();
        self.content.jump(0.0);
        self.content.target = 1.0;
        self.badge.target = if matches!(page, Page::Done | Page::Updated | Page::Removed) { 1.0 } else { 0.0 };
        self.stage.hover = None;
        self.stage.focus = None;
        self.arrange();
    }

    fn rows(&self) -> Vec<Row> {
        let row = |act, label: &str, note: &str, kind| Row { act, label: label.into(), note: note.into(), is_path: false, kind, rect: Rect::default(), part: Rect::default() };
        match self.page {
            Page::Welcome => {
                let mut rows = vec![
                    row(Act::Startup, "Start with Windows", "", Kind::Switch(self.choices.startup)),
                    row(Act::Desktop, "Shortcut on the desktop", "", Kind::Switch(self.choices.desktop)),
                ];
                if self.asks_firewall {
                    let note = "Adds a rule to Windows Firewall for devices in your network. Windows will ask you to allow it.";
                    rows.push(row(Act::Firewall, "Let your phone connect", note, Kind::Switch(self.choices.firewall)));
                }
                // An update stays where the widget is.
                let kind = if self.installed.is_some() { Kind::Plain } else { Kind::Button("Change") };
                rows.push(Row { is_path: true, ..row(Act::Folder, "Folder", &self.places.folder.to_string_lossy(), kind) });
                rows
            }
            Page::Done => {
                let mut rows = vec![];
                if matches!(self.report.as_ref().and_then(|r| r.firewall), Some(Answer::Declined | Answer::Failed)) || (self.asks_firewall && !self.choices.firewall) {
                    let note = "The firewall wasn't changed. If Windows asks about the network, choose Allow.";
                    rows.push(row(Act::Nothing, "Your phone may not get through", note, Kind::Warning));
                }
                if self.has_paired {
                    rows.push(row(Act::ShowApp, "Phone app", "To update the app on your phone.", Kind::Button("Show file")));
                } else {
                    rows.push(row(Act::ShowApp, "1. Get the app on your phone", "Copy this file to your Android phone and open it there.", Kind::Button("Show file")));
                    rows.push(row(Act::Nothing, "2. Scan the QR code", "In the app, tap Scan QR code and point your phone at the widget.", Kind::Plain));
                    if self.is_renamed {
                        rows.push(row(Act::Nothing, "3. Remove the old app", "Phone Notify on your phone isn't needed anymore.", Kind::Plain));
                    }
                }
                rows
            }
            Page::Remove => vec![row(Act::KeepData, "Keep my settings and pairing", "They're back if you install it again. Turn this off to delete them.", Kind::Switch(self.keep_data))],
            Page::Updates => {
                let note = "Only the version you have, and nothing about you or your phone. You always decide whether a new version is installed.";
                vec![row(Act::Nothing, "What it sends", note, Kind::Plain)]
            }
            Page::Failed => vec![row(Act::Nothing, "What went wrong", &self.problem, Kind::Plain)],
            Page::Working | Page::Updated | Page::Removed => vec![],
        }
    }

    /// The title, the lines under it, the main button and the second button.
    fn words(&self) -> (String, Vec<String>, Option<&'static str>, Option<&'static str>) {
        let lines = |lines: &[&str]| lines.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        match self.page {
            Page::Welcome => match &self.installed {
                None if self.is_renamed => (NAME.into(), lines(&["Phone Notify has a new name.", "Your settings move along."]), Some("Update"), None),
                None => (NAME.into(), lines(&["Your phone's notifications,", "right on your desktop."]), Some("Install"), None),
                Some(old) if install::is_newer(old, VERSION) => {
                    (format!("Go back to {VERSION}?"), vec![format!("The newer version {old} is installed."), "Your settings stay.".into()], Some("Install older version"), None)
                }
                Some(old) if old == VERSION => ("Install again?".into(), vec![format!("Version {old} is already installed."), "Your settings stay.".into()], Some("Install again"), None),
                Some(old) => ("Update XNOTIX".into(), vec![format!("From version {old} to {VERSION}."), "Your settings stay.".into()], Some("Update"), None),
            },
            Page::Updates => {
                let first = format!("XNOTIX can ask {} once a day", install::WEBSITE);
                ("Look for updates?".into(), vec![first, "whether there's a new version.".into()], Some("Yes, once a day"), Some("No, thanks"))
            }
            Page::Working => {
                let step = match (self.step, self.is_removing) {
                    (Step::Closing, _) => "Closing the running widget",
                    (Step::Copying, false) => "Copying files",
                    (Step::Copying, true) => "Removing files",
                    (Step::Entering, _) => "Updating the Start menu",
                    (Step::Asking, _) => "Windows is asking for permission",
                };
                (if self.is_removing { "Removing…" } else if self.is_update { "Updating…" } else { "Installing…" }.into(), lines(&[step]), None, None)
            }
            Page::Updated => ("All set".into(), vec![format!("XNOTIX is now version {VERSION}."), "Everything else is as you left it.".into()], None, None),
            Page::Done if self.has_paired => ("All set".into(), lines(&["XNOTIX is installed.", "Your phone is still paired."]), Some("Open XNOTIX"), None),
            Page::Done => {
                let left = if self.is_renamed { "Three steps on your phone are left." } else { "Two steps on your phone are left." };
                ("All set".into(), lines(&["XNOTIX is installed.", left]), Some("Open XNOTIX"), None)
            }
            Page::Remove => ("Remove XNOTIX?".into(), lines(&["This takes the widget off this PC.", "The app on your phone stays."]), Some("Remove"), Some("Cancel")),
            Page::Removed => ("Removed".into(), lines(&["XNOTIX is off this PC.", "You can delete the app on your phone too."]), Some("Done"), None),
            Page::Failed => ("That didn't work".into(), vec![], Some("Try again"), Some("Close")),
        }
    }

    fn arrange(&mut self) {
        let (title, lines, main, second) = self.words();
        let mut rows = self.rows();
        let width = CARD - 2.0 * PAD;
        let mut y = 36.0 + ICON + 16.0 + 36.0 + lines.len() as f32 * 20.0;

        let bar = (self.page == Page::Working).then(|| Rect::new((CARD - 220.0) / 2.0, y + 22.0, 220.0, 6.0));
        if bar.is_some() {
            y += 28.0;
        }
        if !rows.is_empty() {
            y += 18.0;
        }
        for row in &mut rows {
            let inner = width - 32.0;
            let button = match row.kind {
                Kind::Button(label) => text(label, TextStyle::one(Font::Bold, 13.0), 200.0).w + 26.0,
                _ => 0.0,
            };
            let reserved = if button > 0.0 { button + 12.0 } else if matches!(row.kind, Kind::Switch(_)) { 60.0 } else if row.kind == Kind::Warning { 30.0 } else { 0.0 };
            let notes = if row.note.is_empty() { 0.0 } else { text(&row.note, note_style(row), inner - reserved).h };
            let height = if notes > 0.0 { 10.0 + 20.0 + notes + 11.0 } else { 46.0 };
            row.rect = Rect::new(PAD, y, width, height);
            row.part = match row.kind {
                Kind::Switch(_) => Rect::new(PAD + 16.0 + inner - 46.0, y + (height - 26.0) / 2.0, 46.0, 26.0),
                Kind::Button(_) => Rect::new(PAD + 16.0 + inner - button, y + (height - 30.0) / 2.0, button, 30.0),
                _ => Rect::default(),
            };
            y += height;
        }
        let mut button = |label: Option<&str>, gap: f32, height: f32| {
            label.map(|label| {
                let rect = Rect::new(PAD, y + gap, width, height);
                y = rect.bottom();
                (label.to_string(), rect)
            })
        };
        let main = button(main, 20.0, 46.0);
        let second = button(second, 8.0, 40.0);
        let footer = (self.page == Page::Welcome).then(|| {
            y += 30.0;
            (format!("Version {VERSION} · needs {:.1} MB", self.payload.map_or(0.0, Payload::megabytes)), y - 18.0)
        });
        for (spring, row) in self.switches.iter_mut().zip(&rows) {
            if let Kind::Switch(on) = row.kind {
                spring.target = on as i32 as f64;
            }
        }
        self.layout = Layout {
            title,
            lines,
            rows,
            bar,
            main,
            is_danger: self.page == Page::Remove,
            second,
            footer,
            can_close: self.page != Page::Working,
            height: y + if self.page == Page::Working { 44.0 } else { PAD },
        };
        self.height.target = self.layout.height as f64;
        self.drawn = None;
        self.stage.is_dirty = true;
    }

    // Working

    fn work(&mut self) {
        (self.result, self.step) = (None, Step::Closing);
        self.bar.jump(0.0);
        self.bar.target = 0.12;
        self.go(Page::Working);
        let (places, payload, choices, keep_data) = (self.places.clone(), self.payload, self.choices, self.keep_data);
        let (send, window) = (self.send.clone(), self.stage.window.0 as isize);
        std::thread::spawn(move || {
            let window = HWND(window as *mut _);
            let tell = |news| {
                let _ = send.send(news);
                let _ = unsafe { PostMessageW(Some(window), WM_NEWS, WPARAM(0), LPARAM(0)) };
            };
            let step = |step| tell(News::Step(step));
            tell(match payload {
                Some(payload) => News::Installed(install::install(&places, payload, choices, window, &step)),
                None => News::Removed(install::remove(&places, !keep_data, Some(window), &step)),
            });
        });
    }

    fn hear(&mut self) {
        while let Ok(news) = self.news.try_recv() {
            let result = match news {
                News::Step(step) => {
                    self.step = step;
                    self.bar.target = match step {
                        Step::Closing => 0.12,
                        Step::Copying => 0.45,
                        Step::Entering => 0.7,
                        Step::Asking => 0.85,
                    };
                    self.arrange();
                    continue;
                }
                News::Installed(Ok(report)) => {
                    self.report = Some(report);
                    Ok(Page::Done)
                }
                News::Removed(Ok(())) => Ok(Page::Removed),
                News::Installed(Err(problem)) | News::Removed(Err(problem)) => Err(problem),
            };
            match result {
                Ok(page) => {
                    self.bar.target = 1.0;
                    self.result = Some(page);
                }
                Err(problem) => {
                    self.problem = problem;
                    self.go(Page::Failed);
                }
            }
        }
    }

    fn press(&mut self, hit: Hit) {
        if self.page == Page::Updates && (hit == MAIN || hit == SECOND) {
            (self.choices.updates, self.asks_updates) = (Some(hit == MAIN), false);
            return self.work();
        }
        if hit == CLOSE || hit == SECOND {
            return self.leave();
        }
        if hit == MAIN {
            return match self.page {
                Page::Welcome if self.asks_updates => self.go(Page::Updates),
                Page::Welcome | Page::Remove => self.work(),
                Page::Failed => self.go(if self.is_removing { Page::Remove } else { Page::Welcome }),
                Page::Done => {
                    install::start(&self.places, false);
                    self.report = None;
                    self.later.push(Later::Quit);
                }
                _ => self.leave(),
            };
        }
        let Hit::Row(index, _) = hit else { return };
        let Some(act) = self.layout.rows.get(index).map(|r| r.act) else { return };
        match act {
            Act::Startup => self.choices.startup = !self.choices.startup,
            Act::Desktop => self.choices.desktop = !self.choices.desktop,
            Act::Firewall => self.choices.firewall = !self.choices.firewall,
            Act::KeepData => self.keep_data = !self.keep_data,
            Act::Folder => self.later.push(Later::PickFolder),
            Act::ShowApp => self.later.push(Later::ShowApp),
            Act::Nothing => {}
        }
        self.arrange();
    }

    /// Goes to work without showing the first page.
    fn start_update(&mut self) {
        if self.is_update {
            self.work();
            self.leaving = None;
            self.content.jump(1.0);
            self.height.jump(self.layout.height as f64);
        }
    }

    /// Starts the new widget, shows for a moment that it worked, and closes.
    fn finish_update(&mut self) {
        self.report = None;
        install::start(&self.places, self.was_hidden);
        unsafe { SetTimer(Some(self.stage.window), CLOSING, 1_800, None) };
        self.go(Page::Updated);
    }

    fn leave(&mut self) {
        if !self.layout.can_close {
            return;
        }
        // The widget was running before the update, so it runs again afterwards.
        if self.report.take().is_some_and(|r| r.was_running) {
            install::start(&self.places, true);
        }
        self.later.push(Later::Quit);
    }

    // Moving and drawing

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        [&mut self.appear, &mut self.height, &mut self.content, &mut self.bar, &mut self.badge].into_iter().chain(&mut self.switches)
    }

    fn is_moving(&mut self) -> bool {
        self.result.is_some() || self.springs().any(|s| !s.is_resting())
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let seconds = self.last_frame.map_or(1.0 / 60.0, |last| (now - last).as_secs_f64().min(1.0 / 30.0));
        self.last_frame = Some(now);
        let motion = Motion { is_on: win::animations_are_on(), ..Motion::default() };
        for spring in self.springs() {
            spring.step(seconds, motion);
        }
        if self.content.is_resting() {
            self.leaving = None;
        }
        if self.bar.is_resting() {
            match self.result.take() {
                Some(Page::Done) if self.is_update => self.finish_update(),
                Some(page) => self.go(page),
                None => {}
            }
        }
        self.draw();
        if !self.is_moving() {
            self.last_frame = None;
        }
    }

    fn card(&self) -> Rect {
        let height = self.height.value as f32;
        Rect::new((WINDOW.0 - CARD) / 2.0, (WINDOW.1 - height) / 2.0, CARD, height)
    }

    fn spots(&self) -> Vec<Spot> {
        let (card, layout) = (self.card(), &self.layout);
        let put = |rect: Rect| rect.moved(card.x, card.y);
        let words = [vec![layout.title.clone()], layout.lines.clone()].concat().join(" ");
        let mut spots = vec![Spot { state: State::Text, ..Spot::button(Hit::Info(0), put(Rect::new(0.0, 0.0, CARD, 160.0)), words) }];
        for (index, row) in layout.rows.iter().enumerate() {
            let name = if row.note.is_empty() { row.label.clone() } else { format!("{}. {}", row.label, row.note) };
            spots.push(match row.kind {
                // The whole line works, not just the switch.
                Kind::Switch(on) => Spot { state: State::Switch(on), ..Spot::button(Hit::Row(index, 0), put(row.rect), name) },
                Kind::Button(label) => Spot::button(Hit::Row(index, 0), put(row.part), format!("{label}. {name}")),
                Kind::Plain | Kind::Warning => Spot { state: State::Text, ..Spot::button(Hit::Info(index + 1), put(row.rect), name) },
            });
        }
        for (button, hit) in [(&layout.main, MAIN), (&layout.second, SECOND)] {
            spots.extend(button.as_ref().map(|(label, rect)| Spot::button(hit, put(*rect), label.clone())));
        }
        if layout.can_close {
            spots.push(Spot::button(CLOSE, put(close_rect()), "Close"));
        }
        spots
    }

    fn draw(&mut self) {
        let spots = self.spots();
        self.stage.set_spots(spots);
        let card = self.card();
        let focus = self.stage.focus.as_ref().filter(|_| self.stage.shows_focus).and_then(|f| self.stage.spot(f)).cloned();
        let (hover, press) = (self.stage.hover.clone(), self.stage.press.clone());
        let opacity = (self.appear.value as f32).clamp(0.0, 1.0);
        let scale = 0.9 + 0.1 * self.appear.value as f32;
        let (content, badge, bar) = (self.content.value as f32, self.badge.value as f32, self.bar.value as f32);
        let switches = self.switches.map(|s| s.value as f32);
        let (look, layout, icon, page) = (&self.look, &self.layout, &self.icon, self.page);
        let (drawn, leaving) = (&mut self.drawn, &self.leaving);

        // Everything grows from the middle of the card while the window opens.
        let middle = (card.x + card.w / 2.0, card.y + card.h / 2.0);
        let grown = move |r: Rect| Rect::new(middle.0 + (r.x - middle.0) * scale, middle.1 + (r.y - middle.1) * scale, r.w * scale, r.h * scale);
        let ok = self.stage.draw(look, |canvas, panes| {
            let pane = grown(card);
            panes.draw(canvas, look, pane, RADIUS, scale, opacity, false);
            *drawn = canvas.prepare(CARD, layout.height, |canvas| draw_page(canvas, &look.colors, layout, bar, &switches, hover.as_ref(), press.as_ref()));
            canvas.clip(pane, || {
                if let Some(old) = leaving {
                    canvas.stamp(old, pane.x, pane.y - 10.0 * content, scale, f32::MAX, opacity * (1.0 - 2.5 * content).max(0.0));
                }
                if let Some(new) = drawn {
                    canvas.stamp(new, pane.x, pane.y + 14.0 * (1.0 - content), scale, f32::MAX, opacity * content);
                }
                // The icon stays where it is while the pages change.
                let place = grown(Rect::new(card.x + (CARD - ICON) / 2.0, card.y + 36.0, ICON, ICON));
                if let (Some(icon), true) = (icon, opacity > 0.5) {
                    canvas.picture(icon, place, ICON * 0.22 * scale);
                }
                if badge > 0.01 && matches!(page, Page::Done | Page::Updated | Page::Removed) {
                    let (x, y, r) = (place.right() - 5.0, place.bottom() - 5.0, 15.0 * badge.max(0.0));
                    canvas.circle(x, y + 1.0, r + 1.0, 0x33000000);
                    canvas.circle(x, y, r, GREEN);
                    canvas.icon('\u{E73E}', 15.0 * badge.max(0.1), Rect::new(x - 15.0, y - 15.0, 30.0, 30.0), 0xFFFFFFFF);
                }
            });
            if let Some(spot) = &focus {
                // A whole row gets its ring inside the box, a button around it.
                let is_row = matches!(spot.state, State::Switch(_));
                let (grow, radius) = if is_row { (-3.0, 15.0) } else { (3.0, spot.rect.h / 2.0 + 3.0) };
                canvas.stroke(spot.rect.grow(grow), radius, 2.0, look.colors.accent);
            }
        });
        if ok {
            self.stage.present();
        } else {
            (self.drawn, self.leaving) = (None, None);
        }
    }

    // Windows' messages

    fn handle(&mut self, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let (px, py) = place(l);
        let (x, y) = self.stage.to_units(px, py);
        let s = &mut self.stage;
        match message {
            #[cfg(feature = "snapshots")]
            SNAPSHOT => {
                if let (Some(surface), Some(test)) = (&s.surface, &self.places.test) {
                    surface.save(&test.join("snapshot"));
                }
            }
            WM_NEWS => self.hear(),
            WM_TIMER if w.0 == CLOSING => self.later.push(Later::Quit),
            WM_LBUTTONDOWN => {
                s.shows_focus = false;
                s.press = s.hit_at(x, y);
                s.is_dirty = true;
                if s.press.is_some() {
                    unsafe { SetCapture(s.window) };
                } else {
                    GRAB.set(Some((px, py)));
                    unsafe { SetCapture(s.window) };
                }
            }
            WM_MOUSEMOVE => match GRAB.get() {
                // Anywhere else moves the window, and the glass shows what's behind its new place.
                Some((from_x, from_y)) => {
                    (s.x, s.y) = (s.x + px - from_x, s.y + py - from_y);
                    s.is_dirty = true;
                }
                None => {
                    s.point_at(x, y);
                }
            },
            WM_LBUTTONUP => {
                let _ = unsafe { ReleaseCapture() };
                GRAB.set(None);
                s.is_dirty = true;
                if let Some(hit) = s.press.take().filter(|hit| s.hit_at(x, y).as_ref() == Some(hit)) {
                    self.press(hit);
                }
            }
            WM_CAPTURECHANGED => {
                GRAB.set(None);
                s.press = None;
                s.is_dirty = true;
            }
            stage::LEFT_WINDOW => {
                s.pointer_left();
            }
            WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) {
                VK_TAB => s.move_focus(stage::is_shift_down()),
                VK_RETURN | VK_SPACE => {
                    let focus = s.focus.clone().filter(|_| s.shows_focus);
                    // Enter presses the big button, except the one that removes everything.
                    let usual = (VIRTUAL_KEY(w.0 as u16) == VK_RETURN && !self.layout.is_danger && self.layout.main.is_some()).then_some(MAIN);
                    if let Some(hit) = focus.or(usual) {
                        self.press(hit);
                    }
                }
                VK_ESCAPE => self.leave(),
                _ => return None,
            },
            WM_SETFOCUS | WM_KILLFOCUS => s.reader.set_active(message == WM_SETFOCUS),
            WM_GETOBJECT => {
                let focus = s.focus.clone().filter(|_| s.shows_focus);
                return s.reader.answer(w, l, &s.spots, focus.as_ref(), s.scale);
            }
            WM_PRESSED => {
                if let Some(hit) = s.find_number(w.0) {
                    self.press(hit);
                }
            }
            WM_CLOSE => self.leave(),
            WM_DPICHANGED => {
                let at = (s.x, s.y);
                self.place(Some(at));
                self.arrange();
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

#[cfg(feature = "snapshots")]
const SNAPSHOT: u32 = WM_APP + 30;

impl Layout {
    fn empty() -> Self {
        Self { title: String::new(), lines: vec![], rows: vec![], bar: None, main: None, is_danger: false, second: None, footer: None, can_close: true, height: 0.0 }
    }
}

fn close_rect() -> Rect {
    Rect::new(CARD - 18.0 - 30.0, 18.0, 30.0, 30.0)
}

fn note_style(row: &Row) -> TextStyle {
    if row.is_path { TextStyle::one(Font::Normal, 12.0) } else { TextStyle::many(Font::Normal, 12.0, 6) }
}

fn draw_page(canvas: &Canvas, colors: &Colors, layout: &Layout, bar: f32, switches: &[f32], hover: Option<&Hit>, press: Option<&Hit>) {
    let centered = |content: &str, style: TextStyle, y: f32, color: Color| {
        let line = text(content, style, CARD - 2.0 * PAD);
        canvas.text(&line, (CARD - line.w) / 2.0, y, color);
    };
    let is_hot = |hit: &Hit| hover == Some(hit);
    let pressed = |hit: &Hit| press == Some(hit) && is_hot(hit);

    let mut y = 36.0 + ICON + 14.0;
    centered(&layout.title, TextStyle::one(Font::Bold, 25.0), y, colors.text);
    y += 38.0;
    for line in &layout.lines {
        centered(line, TextStyle::one(Font::Normal, 14.0), y, colors.text_secondary);
        y += 20.0;
    }

    if let Some(track) = layout.bar {
        canvas.fill(track, 3.0, colors.control_hover);
        canvas.fill(Rect::new(track.x, track.y, (track.w * bar.clamp(0.0, 1.0)).max(6.0), track.h), 3.0, colors.accent);
    }

    if let (Some(first), Some(last)) = (layout.rows.first(), layout.rows.last()) {
        canvas.fill(Rect::new(first.rect.x, first.rect.y, first.rect.w, last.rect.bottom() - first.rect.y), 18.0, if colors.is_light { 0x66FFFFFF } else { 0x1AFFFFFF });
    }
    for (index, row) in layout.rows.iter().enumerate() {
        let (rect, hit) = (row.rect, Hit::Row(index, 0));
        if index > 0 {
            canvas.fill(Rect::new(rect.x + 16.0, rect.y, rect.w - 16.0, 1.0), 0.0, colors.line);
        }
        let mut left = rect.x + 16.0;
        if row.kind == Kind::Warning {
            canvas.icon('\u{E7BA}', 17.0, Rect::new(left - 2.0, rect.y + 10.0, 22.0, 20.0), colors.attention);
            left += 30.0;
        }
        let right = if row.part.w > 0.0 { row.part.x - 12.0 } else { rect.right() - 16.0 };
        let label = text(&row.label, TextStyle::one(Font::Normal, 14.0), right - left);
        if row.note.is_empty() {
            canvas.text(&label, left, rect.y + (rect.h - label.h) / 2.0, colors.text);
        } else {
            canvas.text(&label, left, rect.y + 10.0, colors.text);
            canvas.text(&text(&row.note, note_style(row), right - left), left, rect.y + 30.0, colors.text_secondary);
        }
        match row.kind {
            Kind::Switch(_) => draw_switch(canvas, colors, row.part, switches.get(index).copied().unwrap_or(0.0)),
            Kind::Button(label) => {
                canvas.fill(row.part, 15.0, if is_hot(&hit) { colors.control_hover } else { colors.control });
                canvas.text_centered(&text(label, TextStyle::one(Font::Bold, 13.0), row.part.w), row.part, colors.text);
            }
            _ => {}
        }
    }

    if let Some((label, rect)) = &layout.main {
        let (fill, on_fill) = match (layout.is_danger, colors.is_light) {
            (false, true) => (colors.accent, 0xFFFFFFFF),
            (false, false) => (colors.accent, 0xFF000000),
            (true, true) => (0xFFC4001D, 0xFFFFFFFF),
            (true, false) => (0xFFFF6961, 0xFF000000),
        };
        canvas.fill(*rect, 23.0, fill);
        if pressed(&MAIN) {
            canvas.fill(*rect, 23.0, 0x33000000);
        } else if is_hot(&MAIN) {
            canvas.fill(*rect, 23.0, 0x1FFFFFFF);
        }
        canvas.text_centered(&text(label, TextStyle::one(Font::Bold, 16.0), rect.w), *rect, on_fill);
    }
    if let Some((label, rect)) = &layout.second {
        canvas.fill(*rect, 20.0, if is_hot(&SECOND) { colors.control_hover } else { colors.control });
        canvas.text_centered(&text(label, TextStyle::one(Font::Bold, 14.0), rect.w), *rect, colors.text);
    }
    if let Some((content, y)) = &layout.footer {
        centered(content, TextStyle::one(Font::Normal, 12.0), *y, colors.text_secondary);
    }
    if layout.can_close {
        let rect = close_rect();
        canvas.fill(rect, 15.0, if is_hot(&CLOSE) { colors.control_hover } else { colors.control });
        canvas.icon('\u{E711}', 10.0, rect, fade(colors.text, 0.8));
    }
}

// Starting

struct Options {
    places: Places,
    theme: Option<String>,
    wallpaper: Option<PathBuf>,
    at: Option<(i32, i32)>,
    is_silent: bool,
    is_update: bool,
    was_hidden: bool,
}

/// Does what the setup program, the uninstaller or the firewall helper are for, and returns true. The
/// widget has no payload, so it returns false there unless it was started with one of their options.
pub fn takes_over(payload: Option<&'static Payload>) -> bool {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|a| a == name);
    let value = |name: &str| arguments.iter().skip_while(|a| *a != name).nth(1).cloned();
    let firewall = value("--firewall");
    if payload.is_none() && firewall.is_none() && !has("--uninstall") {
        return false;
    }
    // Parts of Windows load more libraries later on. Those must not come from this folder either, see
    // .cargo\config.toml.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if let Some(what) = firewall {
        let code = arguments.last().map_or(2, |exe| firewall::helper(&what, Path::new(exe)));
        std::process::exit(code);
    }

    let mut places = Places::new(value("--test").map(PathBuf::from).as_deref());
    if let (Some(folder), None) = (value("--folder"), places.installed_version()) {
        places.folder = PathBuf::from(folder);
    }
    if payload.is_none() && install::continue_elsewhere(&places, &arguments) {
        return true;
    }
    let options = Options {
        places,
        theme: value("--theme"),
        wallpaper: value("--wallpaper").map(PathBuf::from),
        at: value("--at").and_then(|at| at.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))),
        is_silent: has("--silent"),
        is_update: has("--update"),
        was_hidden: has("--hidden"),
    };
    if options.is_silent {
        // Nobody is there to answer Windows' question about the firewall.
        let result = match payload {
            Some(payload) => {
                let choices = Choices { startup: !has("--no-startup"), desktop: has("--desktop"), firewall: false, updates: has("--check-updates").then_some(true) };
                install::install(&options.places, payload, choices, HWND::default(), &|_| {}).map(|report| {
                    if report.was_running {
                        install::start(&options.places, true);
                    }
                })
            }
            None => install::remove(&options.places, !has("--keep-settings"), None, &|_| {}),
        };
        if payload.is_none() {
            install::erase_copy();
        }
        std::process::exit(result.is_err() as i32);
    }
    unsafe { show(&options, payload) };
    install::erase_copy();
    // A normal exit can take seconds while Windows waits for screen readers.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
    true
}

thread_local! {
    static SETUP: RefCell<Option<Setup>> = const { RefCell::new(None) };
    /// Where the pointer holds the window while it's being moved.
    static GRAB: std::cell::Cell<Option<(i32, i32)>> = const { std::cell::Cell::new(None) };
}

/// Windows sometimes calls back while the window is still busy with something else. Then this does nothing.
fn with_setup<T>(work: impl FnOnce(&mut Setup) -> T) -> Option<T> {
    SETUP.with(|setup| setup.try_borrow_mut().ok()?.as_mut().map(work))
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let result = with_setup(|setup| setup.handle(message, w, l)).flatten();
    while let Some(later) = with_setup(|setup| setup.later.pop()).flatten() {
        match later {
            Later::Quit => unsafe { PostQuitMessage(0) },
            Later::ShowApp => {
                if let Some(file) = with_setup(|setup| setup.places.apk()) {
                    show_in_explorer(&file);
                }
            }
            Later::PickFolder => {
                if let Some(folder) = pick_folder(window) {
                    with_setup(|setup| {
                        setup.places.folder = folder;
                        setup.arrange();
                    });
                }
            }
        }
    }
    result.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, w, l) })
}

unsafe fn show(options: &Options, payload: Option<&'static Payload>) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Starting it again shows the one that's already open.
        let mutex = if options.places.test.is_some() { w!(r"Local\XNOTIX-Setup-test") } else { w!(r"Local\XNOTIX-Setup") };
        let _open = CreateMutexW(None, false, mutex);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(other) = FindWindowW(CLASS, None) {
                let _ = SetForegroundWindow(other);
            }
            return;
        }
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: instance.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&class);
        let title = if payload.is_some() { w!("XNOTIX Setup") } else { w!("Remove XNOTIX") };
        let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX;
        let Ok(window) = CreateWindowExW(WS_EX_LAYERED | WS_EX_APPWINDOW, CLASS, title, style, 0, 0, 1, 1, None, None, Some(instance.into()), None) else { return };
        for (size, kind) in [(SM_CXSMICON, ICON_SMALL), (SM_CXICON, ICON_BIG)] {
            if let Some(icon) = win::icon(GetSystemMetrics(size)) {
                SendMessageW(window, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize)));
            }
        }

        let mut setup = Setup::new(window, options, payload);
        setup.place(options.at);
        setup.stage.is_visible = true;
        setup.draw();
        SETUP.with(|cell| *cell.borrow_mut() = Some(setup));
        if options.at.is_some() {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        } else {
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
        }
        if options.is_update {
            with_setup(Setup::start_update);
        }
        run();
    }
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
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if with_setup(|s| s.is_moving() || s.stage.is_dirty) != Some(true) {
                let _ = WaitMessage();
                continue;
            }
            let start = Instant::now();
            with_setup(Setup::frame);
            let _ = DwmFlush();
            if start.elapsed() < Duration::from_millis(4) {
                std::thread::sleep(Duration::from_millis(8)); // Nothing is shown, such as on the lock screen.
            }
        }
    }
}

/// Opens the folder with the file selected.
fn show_in_explorer(file: &Path) {
    let path = wide(&file.to_string_lossy());
    unsafe {
        let mut item = std::ptr::null_mut();
        if SHParseDisplayName(PCWSTR(path.as_ptr()), None, &mut item, 0, None).is_ok() {
            let _ = SHOpenFolderAndSelectItems(item, None, 0);
            ILFree(Some(item));
        }
    }
}

/// XNOTIX gets a folder of its own inside the chosen one, so that it's never mixed with other files.
fn pick_folder(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = dialog.SetTitle(w!("Where should XNOTIX go?"));
        dialog.Show(Some(owner)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let folder = PathBuf::from(path.to_string().unwrap_or_default());
        CoTaskMemFree(Some(path.0 as *const _));
        Some(own_folder(folder))
    }
}

fn own_folder(chosen: PathBuf) -> PathBuf {
    if chosen.file_name().is_some_and(|name| name.eq_ignore_ascii_case(NAME)) { chosen } else { chosen.join(NAME) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gets_its_own_folder() {
        assert_eq!(own_folder(r"D:\Apps".into()), Path::new(r"D:\Apps\XNOTIX"));
        assert_eq!(own_folder(r"D:\Apps\xnotix".into()), Path::new(r"D:\Apps\xnotix"));
        assert_eq!(own_folder(r"D:\".into()), Path::new(r"D:\XNOTIX"));
    }
}
