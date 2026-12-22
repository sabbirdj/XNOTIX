//! The widget: everything that's on the phone, as cards that float on the desktop.

use crate::gfx::{Canvas, Font, Rect, Text, TextStyle, fade, text};
use crate::glass::{Look, Panes};
use crate::list::CardList;
use crate::phone::Status;
use crate::qr::{self, Squares};
use crate::settings::{Place, Settings};
use crate::spot::{Hit, Spot, State};
use crate::spring::Spring;
use crate::stage::Stage;
use crate::update::WEBSITE;
use crate::win;
use std::sync::LazyLock;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Around the cards, where the shadows are drawn.
const MARGIN: f32 = 20.0;
const EDGE_GAP: f32 = 12.0;
/// The card for an empty widget.
const NOTICE: f32 = 88.0;
/// About as high as the closed stack.
const CLOSED: f32 = 110.0;
const LEAST_HEIGHT: f32 = 320.0;
/// The buttons above the cards, which show while the stack is open.
const BAR: f32 = 40.0;
const BAR_GAP: f32 = 12.0;
/// The list leaves this much free above its first card.
const LIST_SPACE: f32 = 6.0;
/// How far the pointer moves before it drags the widget.
const DRAG_START: f32 = 8.0;
const FADE: f32 = 26.0;

/// What the widget shows apart from the cards.
pub struct Info {
    pub status: Status,
    pub device: String,
    pub can_clear: bool,
    pub has_paired: bool,
    /// Shows how to get the phone app, before the pairing.
    pub is_getting_app: bool,
    pub address: Option<String>,
    pub code: String,
    pub squares: Option<Squares>,
}

impl Info {
    pub fn status_text(&self) -> String {
        match self.status {
            Status::Connected => format!("Connected to {}", self.device),
            Status::Resting => format!("Paired with {}", self.device),
            Status::WrongCode => "Your phone used a different code".into(),
            Status::OldApp => "Update the app on your phone".into(),
            Status::PortInUse => "Close the other widget first".into(),
            Status::Waiting => "Waiting for your phone".into(),
        }
    }

    /// What the widget says when there are no cards.
    fn notice(&self) -> (String, String) {
        match self.status {
            Status::Connected | Status::Resting => ("You're all caught up".into(), format!("New notifications on {} show here.", self.device)),
            Status::Waiting => (self.status_text(), "It connects by itself on the same network.".into()),
            Status::WrongCode => (self.status_text(), "Click here to pair it again.".into()),
            Status::OldApp => (self.status_text(), "Install XNOTIX there. It replaces Phone Notify.".into()),
            Status::PortInUse => (self.status_text(), "Only one can listen to your phone.".into()),
        }
    }
}

/// The pointer is down, and may drag the widget.
pub struct Grab {
    pointer: POINT,
    window: (i32, i32),
    pub is_moving: bool,
}

/// Where the window goes for one of the nine places. The edges are between the cards and the side of the screen.
fn corner(place: Place, width: f32, edge: (f32, f32), area: &RECT, scale: f32) -> (i32, i32) {
    let pixels = |units: f32| (units * scale) as i32;
    let edge_x = edge.0.min(((area.right - area.left) as f32 / scale - width).max(0.0));
    let x = match place.index() % 3 {
        0 => area.left - pixels(MARGIN - edge_x),
        1 => (area.left + area.right - pixels(width + 2.0 * MARGIN)) / 2,
        _ => area.right - pixels(width + MARGIN + edge_x),
    };
    // In the middle and at the bottom, the window is as high as the screen and the cards start further down in it.
    let top = if place.index() / 3 == 0 { edge.1 } else { EDGE_GAP };
    (x, area.top - pixels(MARGIN - top))
}

/// How much further down the cards start, in a window with this much room for them.
fn lowered(row: usize, room: f32, height: f32) -> f32 {
    match row {
        0 => 0.0,
        1 => ((room - height) / 2.0).max(0.0),
        _ => (room - height).max(0.0),
    }
}

pub struct Panel {
    pub stage: Stage,
    pub list: CardList,
    pub scroll: Spring,
    pub is_pairing: bool,
    pub step: Step,
    /// The stack is open, so its cards and the buttons above them show.
    pub is_open: bool,
    /// How far those buttons have come in.
    bar: Spring,
    /// × was pressed once on this, so the next press counts.
    pub asking: Option<Hit>,
    ask_all: Spring,
    ask_thread: Spring,
    last_thread: Option<String>,
    empty: Spring,
    pub grab: Option<Grab>,
    /// 0 grows down from the top, 1 stays in the middle and 2 grows up from the bottom.
    row: usize,
    /// Between the lowest card and the bottom of the screen, when it grows up from there.
    edge: f32,
    /// How much further down the cards start because of that.
    down: Spring,
    /// The window is somewhere else now, so the cards don't move there.
    has_jumped: bool,
    pairing_height: f32,
    /// Dragging doesn't move the widget.
    pub is_locked: bool,
}

impl Panel {
    pub fn new(window: HWND) -> Self {
        Self {
            stage: Stage::new(window, "Phone notifications"),
            list: CardList::new(),
            scroll: Spring::new(0.0).calm().response(0.3),
            is_pairing: false,
            step: Step::Pair,
            is_open: false,
            bar: Spring::fine(0.0).response(0.4),
            asking: None,
            ask_all: Spring::fine(0.0).response(0.35),
            ask_thread: Spring::fine(0.0).response(0.35),
            last_thread: None,
            empty: Spring::fine(0.0).calm().response(0.5),
            grab: None,
            row: 0,
            edge: 0.0,
            down: Spring::new(0.0),
            has_jumped: true,
            pairing_height: 0.0,
            is_locked: false,
        }
    }

    /// Uses the place it was dragged to, or one of the nine places. Nothing here depends on the pop-ups.
    pub fn place(&mut self, settings: &Settings, test_place: Option<(i32, i32)>) {
        let screens = win::screens();
        let Some(main) = screens.first() else { return };
        let scale = win::scale_of(main);
        let width = settings.width as f32 + 2.0 * MARGIN;

        let saved = settings.left.zip(settings.top).map(|(x, y)| ((x as f32 * scale) as i32, (y as f32 * scale) as i32));
        // The saved place may be on a screen that's no longer there.
        let is_reachable = |(x, y): &(i32, i32)| {
            let middle = POINT { x: x + (width * scale / 2.0) as i32, y: y + (40.0 * scale) as i32 };
            screens.iter().any(|s| middle.x >= s.bounds.left && middle.x < s.bounds.right && middle.y >= s.bounds.top && middle.y < s.bounds.bottom)
        };
        let dragged = saved.filter(is_reachable).filter(|_| settings.panel_place.fixed().is_none());
        let place = settings.panel_place.fixed().unwrap_or(Place::TopRight);
        let edges = (settings.panel_edge_x as f32, settings.panel_edge_y as f32);
        (self.stage.x, self.stage.y) = test_place.or(dragged).unwrap_or_else(|| corner(place, settings.width as f32, edges, &main.area, scale));
        self.row = if dragged.is_some() { 0 } else { place.index() / 3 };
        self.edge = edges.1;
        self.has_jumped = true;
        self.list.left = MARGIN as f64;
        self.list.width = settings.width;
        self.fit();
    }

    /// Uses the space down to the taskbar. The height stays the same while cards come and go.
    pub fn fit(&mut self) {
        let s = &mut self.stage;
        let screen = win::screen_at(POINT { x: s.x + 60, y: s.y + 60 });
        s.scale = win::scale_of(&screen);
        s.w = ((self.list.width as f32 + 2.0 * MARGIN) * s.scale).round() as i32;
        // Below the lowest card there's only room for its shadow.
        let below = if self.row == 2 { ((self.edge - MARGIN).max(0.0) * s.scale) as i32 } else { 0 };
        s.h = (screen.area.bottom - below - s.y).max((LEAST_HEIGHT * s.scale) as i32);
        s.is_dirty = true;
    }

    /// The room for cards of this height, and for what's above them.
    fn room(&self, above: f32) -> f32 {
        let below = if self.row == 2 { self.edge.min(MARGIN) } else { EDGE_GAP };
        self.stage.height() - MARGIN - above - below
    }

    /// Decides how far down the cards start. They stay at their edge of the screen while they come, go and open.
    fn settle(&mut self) {
        let above = if self.is_open && !self.is_pairing { BAR + BAR_GAP } else { 0.0 };
        let height = if self.is_pairing { self.pairing_height } else { self.list.cards_height().map_or(NOTICE, |h| h as f32) };
        self.down.target = lowered(self.row, self.room(above), height) as f64;
        if std::mem::take(&mut self.has_jumped) {
            self.down.jump(self.down.target);
        }
    }

    /// About where the closed stack is on the screen.
    pub fn closed_area(&self) -> RECT {
        let s = &self.stage;
        let top = MARGIN + lowered(self.row, self.room(0.0), CLOSED);
        s.to_screen(Rect::new(self.list.left as f32, top, self.list.width as f32, CLOSED))
    }

    pub fn show(&mut self, activate: bool) {
        let was_visible = self.stage.is_visible;
        self.stage.is_visible = true;
        self.stage.is_dirty = true;
        if !was_visible {
            self.has_jumped = true;
            self.list.play_entrance();
        }
        unsafe {
            let _ = ShowWindow(self.stage.window, SW_SHOWNOACTIVATE);
            if activate {
                let _ = SetWindowPos(self.stage.window, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                let _ = SetForegroundWindow(self.stage.window);
            }
        }
    }

    pub fn hide(&mut self) {
        self.stage.is_visible = false;
        self.grab = None;
        let _ = unsafe { ShowWindow(self.stage.window, SW_HIDE) };
        self.list.cancel_swipe();
        self.list.forget_drawings();
        self.stage.drop_drawings();
    }

    pub fn set_on_top(&self, on_top: bool) {
        let place = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = unsafe { SetWindowPos(self.stage.window, Some(place), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    pub fn ask(&mut self, hit: Option<Hit>) {
        self.ask_all.target = if hit == Some(Hit::ClearAll) { 1.0 } else { 0.0 };
        self.ask_thread.target = 0.0;
        if let Some(Hit::ThreadClear(id)) = &hit {
            if self.last_thread.as_ref() != Some(id) {
                self.ask_thread.jump(0.0);
            }
            self.last_thread = Some(id.clone());
            self.ask_thread.target = 1.0;
        }
        self.asking = hit;
        self.stage.is_dirty = true;
    }

    fn list_top(&self) -> f32 {
        MARGIN - LIST_SPACE + (BAR + BAR_GAP) * self.bar.value as f32 + self.down.value as f32
    }

    fn view(&self) -> Rect {
        Rect::new(0.0, self.list_top(), self.stage.width(), (self.stage.height() - self.list_top()).max(0.0))
    }

    // Dragging the widget

    pub fn grab(&mut self, x: i32, y: i32) {
        let s = &self.stage;
        self.grab = Some(Grab { pointer: POINT { x: x + s.x, y: y + s.y }, window: (s.x, s.y), is_moving: false });
    }

    /// The pointer moved while it's down. Returns true while that moves the widget.
    pub fn drag(&mut self, x: i32, y: i32) -> bool {
        let Some(grab) = &mut self.grab else { return false };
        let s = &mut self.stage;
        let (dx, dy) = (x + s.x - grab.pointer.x, y + s.y - grab.pointer.y);
        if !grab.is_moving && (dx as f32).hypot(dy as f32) < DRAG_START * s.scale {
            return false;
        }
        if self.is_locked {
            // It stays, and letting go after that isn't a click.
            s.press = None;
            return false;
        }
        if !grab.is_moving {
            grab.is_moving = true;
            // Where it's dragged to, it grows down from the top again. The cards stay under the pointer.
            grab.window.1 += (self.down.value as f32 * s.scale).round() as i32;
            self.row = 0;
            self.down.jump(0.0);
            s.press = None;
            self.list.cancel_swipe();
        }
        (s.x, s.y) = (grab.window.0 + dx, grab.window.1 + dy);
        s.is_dirty = true;
        true
    }

    /// Returns true if the widget was dragged.
    pub fn drop(&mut self) -> bool {
        self.grab.take().is_some_and(|g| g.is_moving)
    }

    fn scroll_limit(&self) -> f64 {
        if self.down.target > 0.0 {
            return 0.0; // There's room left.
        }
        (self.list.height() + 14.0 - self.view().h as f64).max(0.0)
    }

    pub fn scroll_by(&mut self, distance: f64) {
        self.scroll.target = (self.scroll.target + distance).clamp(0.0, self.scroll_limit());
        self.stage.is_dirty = true;
    }

    /// Scrolls so that this is in view, for the keyboard.
    pub fn reveal(&mut self, hit: &Hit) {
        if let Some((top, bottom)) = self.list.place_of(hit) {
            let height = self.view().h as f64;
            if top - 20.0 < self.scroll.target {
                self.scroll.target = (top - 20.0).max(0.0);
            } else if bottom + 30.0 > self.scroll.target + height {
                self.scroll.target = (bottom + 30.0 - height).min(self.scroll_limit());
            }
        }
    }

    /// A place in the window as a place in the list.
    pub fn in_list(&self, x: f32, y: f32) -> (f64, f64) {
        (x as f64, (y - self.list_top()) as f64 + self.scroll.value)
    }

    pub fn is_moving(&self) -> bool {
        self.stage.is_visible
            && (self.list.is_moving() || [&self.scroll, &self.bar, &self.down, &self.ask_all, &self.ask_thread, &self.empty].iter().any(|s| !s.is_resting()))
    }

    pub fn step(&mut self, seconds: f64, is_empty: bool) {
        let motion = self.list.motion;
        self.list.step(seconds);
        self.scroll.target = self.scroll.target.min(self.scroll_limit());
        self.scroll.step(seconds, motion);
        self.bar.target = if self.is_open && !self.is_pairing { 1.0 } else { 0.0 };
        self.bar.step(seconds, motion);
        self.settle();
        self.down.step(seconds, motion);
        self.ask_all.step(seconds, motion);
        self.ask_thread.step(seconds, motion);
        // Waits until the last card is gone.
        self.empty.target = if is_empty && !self.is_pairing && !self.is_open && self.list.is_empty() { 1.0 } else { 0.0 };
        if self.empty.target == 0.0 {
            self.empty.jump(0.0);
        }
        self.empty.step(seconds, motion);
        self.list.asking = self.last_thread.clone().map(|id| (id, self.ask_thread.value.max(0.0)));
        self.stage.is_dirty = true;
    }

    /// The buttons above the cards: show less, clear all and the control center.
    fn bar_rects(&self, info: &Info) -> (Rect, Option<Rect>, Rect) {
        let right = self.stage.width() - MARGIN;
        let y = MARGIN + self.down.value as f32 - 14.0 * (1.0 - self.bar.value as f32);
        let menu = Rect::new(right - BAR, y, BAR, BAR);
        let clear = info.can_clear.then(|| {
            let width = BAR + 24.0 * self.ask_all.value.max(0.0) as f32;
            Rect::new(menu.x - 8.0 - width, y, width, BAR)
        });
        (Rect::new(MARGIN, y, 112.0, BAR), clear, menu)
    }

    pub fn draw(&mut self, look: &Look, info: &Info) {
        if !self.stage.is_visible {
            return;
        }
        if self.is_pairing {
            self.pairing_height = Pairing::new(self.view(), info).card.h;
        }
        self.settle();
        let (fold, clear, menu) = self.bar_rects(info);
        let view = self.view();
        let bar = self.bar.value.clamp(0.0, 1.0) as f32;
        // Without the buttons there's nothing above the cards, so their shadows may reach up there.
        let edge = view.y * bar;
        let shown = Rect::new(0.0, edge, view.w, self.stage.height() - edge);
        let up = (self.scroll.value - view.y as f64) as f32;
        let empty = self.empty.value as f32;
        let notice = info.notice();
        let notice_rect = Rect::new(MARGIN, view.y + LIST_SPACE, view.w - 2.0 * MARGIN, NOTICE);

        // What can be pressed is worked out first, so that the focus ring is in the right place.
        let mut spots = vec![];
        if self.is_pairing {
            spots.extend(Pairing::new(view, info).spots(info));
        } else {
            if self.is_open {
                let asks = self.asking == Some(Hit::ClearAll);
                spots.push(Spot { state: State::Text, ..Spot::button(Hit::Info(0), menu, info.status_text()) });
                spots.push(Spot::button(Hit::Fold, fold, "Show less"));
                spots.extend(clear.map(|c| Spot::button(Hit::ClearAll, c, if asks { "Clear on phone too" } else { "Clear all" })));
                spots.push(Spot::button(Hit::Menu, menu, "Control center"));
            }
            spots.extend(self.list.spots(up, view));
            if empty > 0.5 {
                let spot = Spot::button(Hit::Pair, notice_rect, format!("{}. {}", notice.0, notice.1));
                spots.push(if info.status == Status::WrongCode { spot } else { Spot { hit: Hit::Info(1), state: State::Text, ..spot } });
            }
        }
        self.stage.set_spots(spots);

        let hover = self.stage.hover.clone();
        let hover = hover.as_ref();
        let colors = look.colors;
        let is_pairing = self.is_pairing;
        let list = &mut self.list;
        let focus = self.stage.focus.as_ref().filter(|_| self.stage.shows_focus).and_then(|f| self.stage.spot(f)).cloned();
        let drawn = self.stage.draw(look, |canvas, panes| {
            if is_pairing {
                Pairing::new(view, info).draw(canvas, look, panes, info, hover);
            } else {
                canvas.clip(shown, || list.draw(canvas, look, panes, up, view, hover));
                if empty > 0.0 {
                    draw_notice(canvas, look, panes, notice_rect, &notice, empty, hover == Some(&Hit::Pair));
                }
            }
            if bar > 0.0 {
                let color = fade(colors.text, bar);
                let mut pane = |rect: Rect, hit: Hit| panes.draw(canvas, look, rect, BAR / 2.0, 1.0, bar, hover == Some(&hit));
                pane(fold, Hit::Fold);
                canvas.icon('\u{E70E}', 10.0, Rect::new(fold.x + 10.0, fold.y, 16.0, fold.h), color);
                canvas.text_centered(&text("Show less", TextStyle::one(Font::Bold, 13.0), fold.w), Rect::new(fold.x + 20.0, fold.y, fold.w - 20.0, fold.h), color);
                if let Some(clear) = clear {
                    pane(clear, Hit::ClearAll);
                    if clear.w > BAR + 12.0 {
                        canvas.text_centered(&text("Clear", TextStyle::one(Font::Bold, 13.0), clear.w), clear, color);
                    } else {
                        canvas.icon('\u{E711}', 11.0, clear, color);
                    }
                }
                pane(menu, Hit::Menu);
                canvas.icon('\u{E713}', 15.0, menu, color);
                // Only when something is missing, so that it means something.
                if !matches!(info.status, Status::Connected | Status::Resting) {
                    let dot = if info.status == Status::Waiting { colors.text_secondary } else { colors.attention };
                    canvas.circle(menu.right() - 5.0, menu.y + 5.0, 4.5, fade(dot, bar));
                }
            }
            if let Some(spot) = &focus {
                let radius = if matches!(spot.hit, Hit::Card(_) | Hit::Pair) { look.radius + 3.0 } else { spot.rect.h / 2.0 + 3.0 };
                canvas.stroke(spot.rect.grow(3.0), radius, 2.0, colors.accent);
            }
        });
        if !drawn {
            self.list.forget_drawings();
            return;
        }

        // Cards fade out at the edges when there are more above or below.
        let (above, below) = if is_pairing { (0.0, 0.0) } else { (self.scroll.value, self.scroll_limit() - self.scroll.value) };
        let s = self.stage.scale;
        let rows = (FADE * s) as i32;
        let bottom = self.stage.h;
        if let Some(surface) = &mut self.stage.surface {
            if above > 0.5 {
                // The buttons above the list have to stay.
                surface.fade_rows((edge * s) as i32, rows, false, (above as f32 / FADE).min(1.0));
            }
            if below > 0.5 {
                surface.fade_rows(bottom - rows, rows, true, (below as f32 / FADE).min(1.0));
            }
        }
        self.stage.present();
    }
}

/// The card that shows when there are no others.
fn draw_notice(canvas: &Canvas, look: &Look, panes: &mut Panes, rect: Rect, (title, note): &(String, String), opacity: f32, is_hot: bool) {
    panes.draw(canvas, look, rect, look.radius, 1.0, opacity, is_hot);
    let title = text(title, TextStyle::one(Font::Bold, 14.0), rect.w - 24.0);
    let note = text(note, TextStyle::one(Font::Normal, 13.0), rect.w - 24.0);
    canvas.text(&title, rect.x + (rect.w - title.w) / 2.0, rect.y + 23.0, fade(look.colors.text, opacity));
    canvas.text(&note, rect.x + (rect.w - note.w) / 2.0, rect.y + 45.0, fade(look.colors.text_secondary, opacity));
}
/// What the card with the QR code is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    /// Getting the phone app, because no phone was ever paired.
    First,
    /// The same, because the user asked for it. That counts whatever the phone does.
    GetApp,
    Pair,
}

impl Step {
    pub fn is_getting_app(self, status: Status) -> bool {
        self == Step::GetApp || self == Step::First && status == Status::Waiting
    }

    /// A phone that calls has the app already.
    pub fn hear(&mut self, status: Status) {
        if *self == Step::First && !matches!(status, Status::Waiting | Status::PortInUse) {
            *self = Step::Pair;
        }
    }
}

/// The card with a QR code. A new user needs the phone app first, and then pairs it.
struct Pairing {
    card: Rect,
    qr: Option<Rect>,
    /// Where the lines below the QR code start.
    below: f32,
    buttons: Vec<(Rect, &'static str, Hit)>,
}

const SQUARE: f32 = 5.0;
const GET_APP: &str = "XNOTIX needs its free app on your Android phone. Scan this with your phone's camera to get it.";
const THEN: &str = "Install it, open it and turn on its steps.";
const HELP: &str = "In the XNOTIX app, tap Scan QR code and point your phone here. Both must be on the same network.";
/// Opens the page with the phone app.
static APP_PAGE: LazyLock<Option<Squares>> = LazyLock::new(|| qr::encode(WEBSITE));

impl Pairing {
    fn new(view: Rect, info: &Info) -> Self {
        // Two lines of text, or more in a narrow widget.
        let help = Self::help_text(info, view.w - 2.0 * MARGIN - 40.0).h;
        let mut y = view.y + 6.0 + 40.0 + help.max(40.0);
        let qr = Self::squares(info).map(|squares| {
            let side = squares.len() as f32 * SQUARE + 40.0;
            let rect = Rect::new((view.w - side) / 2.0, y + 10.0, side, side);
            y = rect.bottom();
            rect
        });
        let below = y + 14.0;
        let row = below + 82.0;
        let mut left = MARGIN + 20.0;
        let mut button = |width: f32, label, hit| {
            let rect = Rect::new(left, row, width, 30.0);
            left = rect.right() + 8.0;
            (rect, label, hit)
        };
        // Together they fit into the narrowest widget.
        let buttons = if info.is_getting_app {
            vec![button(118.0, "I have the app", Hit::HaveApp), button(112.0, "Open the page", Hit::OpenAppPage)]
        } else {
            let done = info.has_paired.then(|| button(62.0, "Done", Hit::PairingDone));
            done.into_iter().chain([button(84.0, "New code", Hit::NewCode), button(98.0, "Get the app", Hit::GetApp)]).collect()
        };
        let card = Rect::new(MARGIN, view.y + 6.0, view.w - 2.0 * MARGIN, row + 50.0 - view.y - 6.0);
        Self { card, qr, below, buttons }
    }

    fn squares(info: &Info) -> Option<&Squares> {
        if info.is_getting_app { APP_PAGE.as_ref() } else { info.squares.as_ref() }
    }

    fn title(info: &Info) -> &'static str {
        match (info.is_getting_app, info.has_paired) {
            (true, false) => "Step 1 of 2: Get the phone app",
            (true, true) => "Get the phone app",
            (false, false) => "Step 2 of 2: Pair your phone",
            (false, true) => "Pair your phone",
        }
    }

    /// What to do, or what's wrong.
    fn help(info: &Info) -> &'static str {
        match info.status {
            _ if info.is_getting_app => GET_APP,
            Status::WrongCode => "Your phone used a different code. Scan this one in the XNOTIX app.",
            Status::OldApp => "The app on your phone is too old. Install XNOTIX there first. It replaces Phone Notify.",
            Status::PortInUse => "Another widget is already listening to your phone. Close it first.",
            _ => HELP,
        }
    }

    fn help_text(info: &Info, width: f32) -> Text {
        text(Self::help(info), TextStyle::many(Font::Normal, 13.0, 0), width)
    }

    fn code(info: &Info) -> String {
        info.code.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
    }

    /// The page without the part that nobody has to type.
    fn page() -> &'static str {
        WEBSITE.trim_start_matches("https://")
    }

    fn spots(&self, info: &Info) -> Vec<Spot> {
        let words = |n, name: String| Spot { state: State::Text, ..Spot::button(Hit::Info(n), self.card, name) };
        let (first, second) = if info.is_getting_app {
            (format!("Or open this page on your phone: {}", Self::page()), THEN.into())
        } else {
            (format!("PC address {}", info.address.as_deref().unwrap_or("Not on a network")), format!("Pairing code {}", Self::code(info)))
        };
        let mut spots = vec![words(2, Self::title(info).into()), words(3, Self::help(info).into()), words(4, first), words(5, second)];
        spots.extend(self.buttons.iter().map(|(rect, label, hit)| Spot::button(hit.clone(), *rect, *label)));
        spots
    }

    fn draw(&self, canvas: &Canvas, look: &Look, panes: &mut Panes, info: &Info, hover: Option<&Hit>) {
        let colors = &look.colors;
        let card = self.card;
        panes.draw(canvas, look, card, look.radius, 1.0, 1.0, false);
        let (x, width) = (card.x + 20.0, card.w - 40.0);
        let say = |content: &str, font, size, x: f32, y: f32, color| canvas.text(&text(content, TextStyle::one(font, size), width), x, y, color);
        say(Self::title(info), Font::Bold, 15.0, x, card.y + 16.0, colors.text);
        let help = Self::help(info);
        let color = if help == HELP || help == GET_APP { colors.text_secondary } else { colors.text };
        canvas.text(&Self::help_text(info, width), x, card.y + 40.0, color);

        if let (Some(rect), Some(squares)) = (self.qr, Self::squares(info)) {
            // Always black on white, in both themes, with a border four squares wide. Scanners need both.
            canvas.fill(rect, 18.0, 0xFFFFFFFF);
            for (row, line) in squares.iter().enumerate() {
                let mut column = 0;
                while column < line.len() {
                    let length = line[column..].iter().take_while(|d| **d).count();
                    if length > 0 {
                        let (x, y) = (rect.x + 20.0 + column as f32 * SQUARE, rect.y + 20.0 + row as f32 * SQUARE);
                        // A little overlap, so that no thin lines show between the rows.
                        canvas.fill(Rect::new(x, y, length as f32 * SQUARE, SQUARE + 0.2), 0.0, 0xFF000000);
                    }
                    column += length.max(1);
                }
            }
        }

        let y = self.below;
        if info.is_getting_app {
            say("Or open this page on your phone", Font::Normal, 12.0, x, y, colors.text_secondary);
            say(Self::page(), Font::Bold, 16.0, x, y + 21.0, colors.text);
            say(THEN, Font::Normal, 13.0, x, y + 48.0, colors.text);
        } else {
            say("Or enter these by hand", Font::Normal, 12.0, x, y, colors.text_secondary);
            say("PC address", Font::Normal, 13.0, x, y + 24.0, colors.text);
            say(info.address.as_deref().unwrap_or("Not on a network"), Font::Bold, 16.0, x + 86.0, y + 21.0, colors.text);
            say("Pairing code", Font::Normal, 13.0, x, y + 48.0, colors.text);
            say(&Self::code(info), Font::Bold, 16.0, x + 86.0, y + 45.0, colors.text);
        }
        for (rect, label, hit) in &self.buttons {
            // The one that goes on stands out.
            let (font, fill, color) = match hit {
                Hit::HaveApp => (Font::Bold, colors.accent, if colors.is_light { 0xFFFFFFFF } else { 0xFF000000 }),
                hit if hover == Some(hit) => (Font::Normal, colors.control_hover, colors.text),
                _ => (Font::Normal, colors.control, colors.text),
            };
            canvas.fill(*rect, 15.0, fill);
            canvas.text_centered(&text(label, TextStyle::one(font, 13.0), rect.w), *rect, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_can_always_be_asked_for() {
        let all = [Status::Waiting, Status::Connected, Status::Resting, Status::WrongCode, Status::OldApp, Status::PortInUse];
        for status in all {
            let mut asked = Step::GetApp;
            asked.hear(status);
            assert!(asked.is_getting_app(status), "{status:?}");
            assert!(!Step::Pair.is_getting_app(status), "{status:?}");
        }
        // A new user sees it until a phone calls, and not again once it has.
        let mut first = Step::First;
        first.hear(Status::PortInUse);
        assert!(first.is_getting_app(Status::Waiting) && !first.is_getting_app(Status::PortInUse));
        first.hear(Status::WrongCode);
        assert!(!first.is_getting_app(Status::Waiting));
    }

    #[test]
    fn the_steps_fit_into_the_narrowest_widget() {
        let info = |is_getting_app, has_paired| Info {
            status: Status::Waiting,
            device: String::new(),
            can_clear: false,
            has_paired,
            is_getting_app,
            address: None,
            code: "ABCDEFGHJKLMNPQR".into(),
            squares: None,
        };
        assert!(APP_PAGE.is_some());
        for (is_getting_app, has_paired) in [(true, false), (true, true), (false, false), (false, true)] {
            let info = info(is_getting_app, has_paired);
            let step = Pairing::new(Rect::new(0.0, 0.0, 300.0 + 2.0 * MARGIN, 900.0), &info);
            assert_eq!(step.qr.is_some(), is_getting_app);
            let names: Vec<&str> = step.buttons.iter().map(|b| b.1).collect();
            let expected: &[&str] = match (is_getting_app, has_paired) {
                (true, _) => &["I have the app", "Open the page"],
                (false, false) => &["New code", "Get the app"],
                (false, true) => &["Done", "New code", "Get the app"],
            };
            assert_eq!(names, expected);
            assert!(step.buttons.iter().all(|b| b.0.right() <= step.card.right() - 20.0 && b.0.bottom() < step.card.bottom()));
        }
    }

    const SCREEN: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };

    /// The cards' place on the screen, as left, right and top, in units.
    fn cards(place: Place, width: f32, edge: (f32, f32), scale: f32) -> (f32, f32, f32) {
        let (x, y) = corner(place, width, edge, &SCREEN, scale);
        let left = x as f32 / scale + MARGIN;
        (left, left + width, y as f32 / scale + MARGIN)
    }

    #[test]
    fn nine_places_keep_their_distance() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let right = 1920.0 / scale;
            for place in Place::ALL {
                let (from, to, top) = cards(*place, 356.0, (30.0, 50.0), scale);
                let is_close = |a: f32, b: f32| assert!((a - b).abs() < 2.0, "{place:?} at {scale}: {a} {b}");
                match place.index() % 3 {
                    0 => is_close(from, 30.0),
                    1 => is_close(from, right - to),
                    _ => is_close(to, right - 30.0),
                }
                is_close(top, if place.index() < 3 { 50.0 } else { EDGE_GAP });
            }
        }
    }

    #[test]
    fn a_big_distance_stays_on_a_small_screen() {
        let small = RECT { left: 0, top: 0, right: 600, bottom: 800 };
        let (x, _) = corner(Place::TopRight, 356.0, (400.0, 12.0), &small, 1.0);
        assert!(x as f32 + MARGIN >= 0.0);
    }

    #[test]
    fn cards_stay_at_their_edge() {
        // The bottom of the cards is always in the same place at the bottom, and the middle in the middle.
        for height in [88.0, 200.0, 640.0] {
            assert_eq!(lowered(0, 700.0, height), 0.0);
            assert_eq!(lowered(1, 700.0, height) + height / 2.0, 350.0);
            assert_eq!(lowered(2, 700.0, height) + height, 700.0);
        }
        // With too many, they start at the top and scroll.
        assert_eq!((lowered(1, 700.0, 900.0), lowered(2, 700.0, 900.0)), (0.0, 0.0));
    }
}
