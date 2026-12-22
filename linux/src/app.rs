//! Connects the parts: the phone, the widget, the pop-ups and the control center.

use crate::card::{Asked, CallView, CardView};
use crate::control::{self, Act, Control, Facts, HistoryEntry, Kind, PAGES, Page, Value};
use crate::field::{BLINK, Typed};
use crate::glass::{Look, Wallpaper};
use crate::install::{Places, VERSION, is_newer, this_program};
use crate::list::{self, Section};
use crate::menu::{self, Menu};
use crate::panel::{Info, Panel, Step};
use crate::phone::{Call, Event, Server, Status};
use crate::policy;
use crate::popups::{Popup, Popups};
use crate::settings::{self, ClickAction, Hotkey, PanelPlace, Settings, SwipeAction};
use crate::spot::{Hit, State};
use crate::spring::Motion;
use crate::stage::Stage;
use crate::store::{Change, Item, Store};
use crate::sys::{self, Area, Attention, Button, Event as Happened, Held, Input, Key, MenuItem, Message, Point, Window};
use crate::tray::Tray;
use crate::update::{self, News, Release, Source};
use crate::{Options, qr};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

const EVERY_MINUTE: usize = 1;
const SETTLE: usize = 2;
const COUNT_DOWN: usize = 3;
const ASK_TIMEOUT: usize = 4;
const SAVE: usize = 5;
const PREVIEW: usize = 6;
/// The caret in a text field.
const CARET: usize = 7;
const KNOCK: usize = 8;
/// How often it knocks at a sleeping phone, once a second, before it takes the phone for gone.
const KNOCKS: u32 = 12;
const COPIED: usize = 9;
const ASKED: usize = 10;

const COUNT_STEP: f64 = 0.25;
const HISTORY: usize = 200;
/// The pop-up about a new version.
const UPDATE: &str = "update";
/// The made-up call, to see what one looks like.
const SAMPLE_CALL: &str = "sample call";

/// Waits until everything else is done.
enum Later {
    Menu { items: Vec<MenuItem>, place: Point, then: Then },
    Quit,
}

enum Then {
    Card(String),
    /// Whether the menu begins with the update.
    Main { has_update: bool },
    Row(usize),
    /// The text field in use.
    Field,
}

pub struct App {
    options: Options,
    settings: Settings,
    store: Store,
    server: Server,
    events: Receiver<Event>,
    code: String,
    status: Status,
    /// How often it has knocked for the message that waits.
    knocks: u32,
    /// The version of the phone app, once a phone has connected.
    phone_app: Option<String>,
    address: Option<String>,
    squares: Option<qr::Squares>,
    wallpaper: Wallpaper,
    look: Look,
    panel: Panel,
    popups: Popups,
    control: Option<Control>,
    menu: Option<(Menu, Then)>,
    tray: Tray,
    history: Vec<HistoryEntry>,
    held_back: u32,
    /// The connection problem that was last shown.
    told: Option<Status>,
    was_quiet: bool,
    last_sound: Option<Instant>,
    last_frame: Option<Instant>,
    previews: u32,
    /// The card whose code was just copied, and whether that worked.
    copied: Option<(String, bool)>,
    /// The call that the phone should decline or silence, until it has.
    asked: Option<(String, Asked)>,
    /// The call that the ringtone plays for.
    rings_for: Option<String>,
    places: Places,
    source: Source,
    update: update::State,
    newest: Option<Release>,
    /// Not before this time, in milliseconds since 1970. After a check that failed.
    next_check: i64,
    update_news: Receiver<News>,
    tell_news: Sender<News>,
    later: Vec<Later>,
    pub has_quit: bool,
    /// A new version has taken the place of this one.
    pub restarts: bool,
    /// How long each frame took, in microseconds, for tests.
    #[cfg(feature = "snapshots")]
    frames: Vec<u128>,
}

impl App {
    /// None if the desktop doesn't give it any windows.
    pub fn new(options: Options) -> Option<Self> {
        let nowhere = Area { left: 0, top: 0, right: 1, bottom: 1 };
        let panel = sys::create(sys::Kind::Stack, "Phone notifications", nowhere)?;
        // Clicking a pop-up doesn't take the keyboard away from the app in use.
        let popups = sys::create(sys::Kind::PopUp, "Phone notification", nowhere)?;
        let folder = options.data.clone().unwrap_or_else(|| sys::config_folder().join("XNOTIX"));
        let mut settings = Settings::load(&folder);
        let code = settings.code(options.import_code.as_deref());
        let server = Server::new(options.port, options.is_local);
        server.use_code(&code);
        let mut wallpaper = Wallpaper::default();
        wallpaper.test_picture = options.wallpaper.clone();
        let look = wallpaper.look(&settings, options.theme.as_deref());

        let (send, events) = mpsc::channel();
        server.start(move |event| {
            let _ = send.send(event);
            sys::send(Message::Phone);
        });

        let (tell_news, update_news) = mpsc::channel();
        let mut app = Self {
            places: Places::new(options.test.as_deref()),
            source: Source::new(options.data.as_deref()),
            update: update::State::Idle,
            newest: None,
            next_check: 0,
            update_news,
            tell_news,
            store: Store::default(),
            server,
            events,
            code,
            status: Status::Waiting,
            knocks: 0,
            phone_app: None,
            address: None,
            squares: None,
            wallpaper,
            look,
            panel: Panel::new(panel),
            popups: Popups::new(popups),
            control: None,
            menu: None,
            tray: Tray::default(),
            history: vec![],
            held_back: 0,
            told: None,
            was_quiet: policy::is_quiet(&settings, sys::clock()),
            last_sound: None,
            last_frame: None,
            previews: 0,
            copied: None,
            asked: None,
            rings_for: None,
            later: vec![],
            has_quit: false,
            restarts: false,
            #[cfg(feature = "snapshots")]
            frames: vec![],
            options,
            settings,
        };
        app.panel.is_pairing = !app.settings.has_paired;
        app.panel.step = if app.panel.is_pairing { Step::First } else { Step::Pair };
        app.store.set_grouping(app.settings.grouping);
        app.refresh_address();
        app.apply_settings();
        sys::timer(EVERY_MINUTE, 30_000);
        sys::timer(KNOCK, 1_500);
        // After signing in, it's the way the user left it, and doesn't get in the way of other programs.
        let Options { is_hidden, is_startup, .. } = app.options;
        if !is_hidden && !(is_startup && app.settings.widget_hidden) {
            app.panel.show(app.options.place.is_none() && !is_startup);
            app.settings.widget_hidden = false;
            app.save_soon();
        }
        if app.options.opens_control {
            app.open_control(Page::Overview);
        }
        Some(app)
    }

    // Drawing and moving

    pub fn needs_frame(&self) -> bool {
        self.is_moving()
            || (self.panel.stage.is_dirty && self.panel.stage.is_visible)
            || (self.popups.stage.is_dirty && self.popups.stage.is_visible)
            || self.control.as_ref().is_some_and(|c| c.stage.is_dirty && c.stage.is_visible)
    }

    pub fn is_moving(&self) -> bool {
        self.panel.is_moving() || self.popups.is_moving() || self.control.as_ref().is_some_and(|c| c.is_moving())
    }

    pub fn frame(&mut self) {
        // After a pause, continue from here instead of jumping ahead.
        let now = Instant::now();
        let seconds = self.last_frame.map_or(1.0 / 60.0, |last| (now - last).as_secs_f64().min(1.0 / 30.0));
        self.last_frame = Some(now);

        if let Some(card) = self.panel.list.finish_touchpad() {
            self.clear_card(&card);
        }
        if let Some(card) = self.popups.list.finish_touchpad() {
            self.popup_swiped(&card);
        }
        if self.panel.is_moving() || self.store.is_empty() {
            self.panel.step(seconds, self.store.is_empty());
        }
        if self.popups.is_moving() {
            self.popups.step(seconds);
        }
        let motion = self.motion();
        if let Some(control) = self.control.as_mut().filter(|c| c.is_moving()) {
            control.step(seconds, motion);
        }
        self.draw();
        #[cfg(feature = "snapshots")]
        self.frames.push(now.elapsed().as_micros());
        if !self.is_moving() {
            self.last_frame = None;
        }
    }

    fn draw(&mut self) {
        if self.panel.stage.is_visible && self.panel.stage.is_dirty {
            let info = self.info();
            self.panel.draw(&self.look, &info);
        }
        if self.popups.stage.is_visible && self.popups.stage.is_dirty {
            self.popups.draw(&self.look);
            if !self.popups.stage.is_visible {
                sys::stop_timer(COUNT_DOWN);
            }
        }
        if let Some(control) = self.control.as_mut().filter(|c| c.stage.is_dirty) {
            control.draw(&self.look, self.wallpaper.sample());
            control.stage.present();
        }
    }

    fn motion(&self) -> Motion {
        Motion { speed: self.settings.speed, bounce: self.settings.bounce, is_on: sys::animations_are_on() }
    }

    fn info(&self) -> Info {
        Info {
            status: self.status,
            device: self.settings.phone_name().into(),
            can_clear: self.store.can_clear(),
            has_paired: self.settings.has_paired,
            is_getting_app: self.panel.step.is_getting_app(self.status),
            address: self.address.clone(),
            code: self.code.clone(),
            squares: if self.panel.is_pairing { self.squares.clone() } else { None },
        }
    }

    // What's shown

    /// Takes over every setting. Quick enough to do while a slider moves.
    fn apply_settings(&mut self) {
        self.look = self.wallpaper.look(&self.settings, self.options.theme.as_deref());
        let motion = self.motion();
        (self.panel.list.motion, self.popups.list.motion) = (motion, motion);

        self.panel.place(&self.settings, self.options.place);
        self.panel.set_on_top(self.settings.keep_on_top);
        self.panel.is_locked = self.settings.lock_position;
        self.panel.stage.panes.forget();
        self.panel.list.restyle(&self.look);

        self.popups.place(&self.settings, self.options.place);
        self.popups.stage.panes.forget();
        self.popups.list.restyle(&self.look);

        let settings = &self.settings;
        self.store.set_grouping(settings.grouping);
        self.store.filter(|item| policy::is_listed(settings, item));
        self.register_hotkey();
        self.show_cards();
        if let Some(control) = &mut self.control {
            control.stage.panes.forget();
            control.stage.is_dirty = true;
        }
    }

    fn register_hotkey(&self) {
        const N: u32 = 0x6E;
        const SPACE: u32 = 0x20;
        let (ctrl, alt, both) = (Held { ctrl: true, ..Held::default() }, Held { alt: true, ..Held::default() }, Held { ctrl: true, alt: true, shift: false });
        sys::set_hotkey(match self.settings.hotkey {
            Hotkey::Off => None,
            Hotkey::CtrlAltN => Some((both, N)),
            Hotkey::CtrlShiftN => Some((Held { shift: true, ..ctrl }, N)),
            Hotkey::AltN => Some((alt, N)),
            Hotkey::CtrlAltSpace => Some((both, SPACE)),
        });
    }

    fn view_of(&self, item: &Item, now: i64) -> CardView {
        CardView {
            key: item.key.clone(),
            app: item.app.clone(),
            title: item.heading().into(),
            subtitle: item.subtitle.clone(),
            text: item.text.clone(),
            when: sys::relative_time(item.posted_at, now),
            more: None,
            code: self.settings.copy_codes.then(|| policy::one_time_code(&item.text)).flatten(),
            copied: self.copied.as_ref().filter(|(key, _)| *key == item.key).map(|(_, worked)| *worked),
            call: item.call.map(|call| CallView {
                can_decline: call.decline,
                is_silenced: call.silenced,
                asked: self.asked.as_ref().filter(|(key, _)| *key == item.key).map(|(_, asked)| *asked),
            }),
            is_expanded: self.panel_expanded(&item.key),
            clearable: item.clearable,
            icon: item.icon.clone(),
            photo: item.photo.clone(),
        }
    }

    fn panel_expanded(&self, key: &str) -> bool {
        self.options.expanded.borrow().contains(key)
    }

    /// Everything is in one closed stack.
    fn is_piled(&self) -> bool {
        self.settings.stack_from > 0 && !self.panel.is_open && self.store.count() >= self.settings.stack_from as usize
    }

    /// There are only a few, so they show one by one.
    fn is_flat(&self) -> bool {
        self.settings.stack_from > 0 && !self.panel.is_open && !self.is_piled()
    }

    /// Opens the stack: one smaller stack for each app, and the buttons above them.
    fn unfold(&mut self) {
        self.panel.is_open = true;
        self.panel.scroll.jump(0.0);
        // With a single app there's nothing to choose from.
        if let [only] = &self.store.threads[..] {
            let id = only.id.clone();
            self.store.set_open(&id, true);
        }
        self.show_cards();
    }

    fn fold(&mut self) {
        self.panel.is_open = false;
        self.panel.ask(None);
        self.panel.scroll.target = 0.0;
        self.store.close_all();
        self.show_cards();
    }

    fn show_panel(&mut self) {
        self.panel.show(true);
        self.settings.widget_hidden = false;
        self.save_soon();
    }

    fn hide_panel(&mut self) {
        self.panel.hide();
        self.fold();
        self.settings.widget_hidden = true;
        self.save_soon();
    }

    /// Updates the widget's list from the store.
    fn show_cards(&mut self) {
        // Once only a few are left there's no stack to go back to. Not while someone is busy with them.
        let is_busy = self.panel.stage.hover.is_some() || self.panel.stage.shows_focus;
        if self.panel.is_open && (self.store.is_empty() || (!is_busy && self.store.count() < self.settings.stack_from as usize)) {
            self.panel.is_open = false;
            self.store.close_all();
        }

        let now = sys::now();
        let is_piled = self.is_piled();
        // A call that rings is above everything else, also above the stack.
        let calls = self.store.ringing.iter().map(|i| Section { heading: None, cards: vec![self.view_of(i, now)], is_stack: false });
        let mut sections: Vec<Section> = calls.collect();
        if is_piled {
            let mut cards: Vec<CardView> = self.store.all().iter().map(|i| self.view_of(i, now)).collect();
            cards[0].more = Some(format!("{} more", cards.len() - 1));
            cards[0].clearable = self.store.can_clear();
            sections.push(Section { heading: None, cards, is_stack: true });
        } else if self.is_flat() {
            let items = self.store.threads.iter().flat_map(|t| &t.items);
            let mut cards: Vec<(i64, CardView)> = items.map(|i| (i.posted_at, self.view_of(i, now))).collect();
            cards.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
            sections.extend(cards.into_iter().map(|(_, card)| Section { heading: None, cards: vec![card], is_stack: false }));
        } else {
            for thread in &self.store.threads {
                let mut cards: Vec<CardView> = thread.items.iter().map(|i| self.view_of(i, now)).collect();
                if thread.is_stacked() {
                    cards[0].more = Some(format!("{} more", cards.len() - 1));
                }
                let heading = thread.is_open.then(|| (list::Key::Thread(thread.id.clone()), thread.items[0].app.clone()));
                sections.push(Section { heading, cards, is_stack: thread.is_stacked() });
            }
        }
        if !self.store.ongoing.is_empty() && !is_piled {
            let cards = self.store.ongoing.iter().map(|i| self.view_of(i, now)).collect();
            sections.push(Section { heading: Some((list::Key::Label("ongoing".into()), "Ongoing".into())), cards, is_stack: false });
        }
        self.panel.list.show(sections, is_piled);
        self.panel.stage.is_dirty = true;
        if self.store.needs_settling {
            self.store.needs_settling = false;
            sys::timer(SETTLE, 700);
        }
    }
    /// Handles everything that changed in the store.
    fn react(&mut self) {
        loop {
            let changes = self.store.take_changes();
            if changes.is_empty() {
                break;
            }
            for change in changes {
                match change {
                    Change::Arrived(item) => self.arrived(&item),
                    Change::Alerted(item) => self.alerted(&item),
                    Change::Rings(item) => self.call_rings(&item),
                    Change::StillRings(item) => self.call_changed(&item),
                    Change::Removed(key) | Change::StopsRinging(key) => {
                        self.popups.remove(&key);
                        self.call_ends(&key);
                    }
                    Change::Cleared(gone) => {
                        let (keys, times): (Vec<_>, Vec<_>) = gone.into_iter().unzip();
                        self.tell_phone(serde_json::json!({ "type": "dismiss", "keys": keys, "times": times }));
                    }
                }
            }
        }
        self.show_cards();
    }

    fn arrived(&mut self, item: &Rc<Item>) {
        if self.settings.history {
            self.history.push(HistoryEntry { time: item.posted_at, app: item.app.clone(), title: item.title.clone(), text: item.text.clone() });
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
            if self.control.as_ref().is_some_and(|c| c.page == Page::History) {
                self.refresh_control();
            }
        }
        // Half a word that is still being typed could match anything, and clearing can't be undone.
        let is_writing_rules = self.control.as_ref().is_some_and(|c| c.page == Page::Rules);
        if !is_writing_rules && policy::clears_itself(&self.settings, item) {
            self.store.clear(std::slice::from_ref(&item.key));
        }
    }

    fn alerted(&mut self, item: &Rc<Item>) {
        let decision = policy::decide(&self.settings, item, sys::clock());
        if decision.held_back {
            self.held_back += 1;
        }
        let attention = sys::attention();
        let is_blocked = match attention {
            Attention::Away => true,
            Attention::FullScreen => !self.settings.over_full_screen,
            Attention::Normal => false,
        };
        // The test copy must also work while someone plays a game.
        if is_blocked && self.options.data.is_none() {
            return;
        }
        if decision.sound {
            self.play_sound();
        }
        if !decision.popup || self.is_in_view(&attention) {
            return;
        }
        let view = self.popup_view_of(item);
        self.pop_up(Popup { view, conversation: item.conversation.as_ref().map(|c| format!("{}|{c}", item.pkg)), left: self.settings.seconds, is_own: false });
    }

    /// Whether the widget itself shows what's new, so nobody needs a pop-up. Some desktops, such as KDE Plasma
    /// and MATE, put a program in full screen in front of every window that's kept on top.
    fn is_in_view(&self, attention: &Attention) -> bool {
        self.panel.stage.is_visible && self.settings.keep_on_top && *attention != Attention::FullScreen
    }

    /// What a pop-up may show of it.
    fn popup_view_of(&self, item: &Item) -> CardView {
        let mut view = self.view_of(item, sys::now());
        (view.title, view.subtitle, view.text) = policy::preview(&self.settings, item);
        if view.text != item.text || view.title != item.heading() {
            (view.code, view.photo) = (None, None);
        }
        (view.is_expanded, view.copied) = (false, None);
        view
    }

    // Calls

    fn call_rings(&mut self, item: &Rc<Item>) {
        let decision = policy::decide_call(&self.settings, item, sys::clock());
        let attention = sys::attention();
        let is_blocked = match attention {
            Attention::FullScreen => !self.settings.over_full_screen,
            // It may still ring when the user comes back and unlocks the PC.
            Attention::Away | Attention::Normal => false,
        };
        if !decision.popup || (is_blocked && self.options.data.is_none()) {
            return;
        }
        if decision.sound && attention != Attention::Away && !item.call.is_some_and(|c| c.silenced) {
            self.play_ringtone(&item.key);
        }
        if self.is_in_view(&attention) {
            self.panel.scroll.target = 0.0; // That's where it appears.
            return;
        }
        let view = self.popup_view_of(item);
        self.pop_up(Popup { view, conversation: None, left: f64::INFINITY, is_own: false });
    }

    fn call_changed(&mut self, item: &Rc<Item>) {
        let is_silenced = item.call.is_some_and(|c| c.silenced);
        if is_silenced {
            self.stop_ringtone(&item.key);
            if self.asked.as_ref().is_some_and(|(key, asked)| *key == item.key && *asked == Asked::Silence) {
                self.asked = None;
            }
        }
        self.popups.update(self.popup_view_of(item));
    }

    /// The next call can use the same key, so nothing may be left of this one.
    fn call_ends(&mut self, key: &str) {
        self.stop_ringtone(key);
        self.asked.take_if(|(asked, _)| asked == key);
    }

    fn answer_call(&mut self, key: &str, asked: Asked) {
        self.stop_ringtone(key);
        if key == SAMPLE_CALL {
            return self.answer_sample(asked);
        }
        let Some(item) = self.store.item(key).filter(|i| i.call.is_some()).cloned() else { return };
        let action = if asked == Asked::Silence { "silence" } else { "decline" };
        self.tell_phone(serde_json::json!({ "type": "call", "key": item.phone_key, "action": action }));
        self.asked = Some((key.into(), asked));
        sys::timer(ASKED, 4000);
        self.call_changed(&item);
        self.show_cards();
    }

    /// The phone hasn't done it, so the buttons can be pressed again.
    fn forget_asked(&mut self) {
        let Some((key, asked)) = self.asked.take() else { return };
        let Some(item) = self.store.item(&key).cloned() else { return };
        if asked != Asked::Silence {
            self.asked = Some((key, Asked::DeclineFailed));
        }
        self.call_changed(&item);
        self.show_cards();
    }

    fn play_ringtone(&mut self, key: &str) {
        self.rings_for = Some(key.into());
        sys::ring(&self.settings.ring_file);
    }

    fn stop_ringtone(&mut self, key: &str) {
        if self.rings_for.as_deref() == Some(key) {
            self.rings_for = None;
            sys::stop_sound();
        }
    }

    /// Shows a made-up call, to try the settings.
    fn sample_call(&mut self) {
        let item = Item { app: "Phone".into(), title: "Sam".into(), text: "Incoming call".into(), call: Some(Call { decline: true, silenced: false }), ..Default::default() };
        let view = CardView { key: SAMPLE_CALL.into(), when: "now".into(), ..self.popup_view_of(&item) };
        if self.settings.ring {
            self.play_ringtone(SAMPLE_CALL);
        }
        self.pop_up(Popup { view, conversation: None, left: 20.0, is_own: true });
    }

    fn answer_sample(&mut self, asked: Asked) {
        let sample = self.popups.shown.iter().find(|p| p.view.key == SAMPLE_CALL).map(|p| p.view.clone());
        match sample {
            Some(view) if asked == Asked::Silence => {
                let call = view.call.map(|c| CallView { is_silenced: true, ..c });
                self.popups.update(CardView { call, ..view });
            }
            _ => self.popups.remove(SAMPLE_CALL),
        }
    }

    fn pop_up(&mut self, popup: Popup) {
        self.popups.show(popup, &self.settings, self.options.place);
        sys::timer(COUNT_DOWN, (COUNT_STEP * 1000.0) as u64);
    }

    fn play_sound(&mut self) {
        // Only one sound plays at a time, and the ringtone is more important.
        if self.rings_for.is_some() {
            return;
        }
        let pause = Duration::from_secs_f64(self.settings.sound_pause);
        if self.last_sound.is_none_or(|last| last.elapsed() >= pause) {
            self.last_sound = Some(Instant::now());
            sys::play(&self.settings.sound_file);
        }
    }

    /// A made-up notification, to try the settings.
    fn preview(&mut self) {
        const SAMPLES: [(&str, &str, &str); 3] = [
            ("Messages", "Sam", "Dinner at 7? 🍕😀 I found a new place near the station ❤️"),
            ("Calendar", "Project review", "Today, 4:00 – 4:30 PM 📅"),
            ("Mail", "Your parcel arrives tomorrow 📦", "The driver will call before delivery."),
        ];
        let (app, title, content) = SAMPLES[self.previews as usize % SAMPLES.len()];
        self.previews += 1;
        let item = Item { pkg: app.into(), app: app.into(), title: title.into(), text: content.into(), ..Default::default() };
        let (title, subtitle, text) = policy::preview(&self.settings, &item);
        let view = CardView { key: format!("preview {}", self.previews), app: app.into(), title, subtitle, text, when: "now".into(), ..Default::default() };
        let seconds = if self.settings.seconds == 0.0 { 6.0 } else { self.settings.seconds };
        self.pop_up(Popup { view, conversation: None, left: seconds, is_own: true });
    }

    /// Tells how many were held back, once quiet time ends.
    fn check_quiet(&mut self) {
        let is_quiet = policy::is_quiet(&self.settings, sys::clock());
        if self.was_quiet && !is_quiet {
            let count = std::mem::take(&mut self.held_back);
            if count > 0 && self.settings.quiet_summary && self.settings.popups {
                let text = if count == 1 { "1 notification arrived. Click to see it.".into() } else { format!("{count} notifications arrived. Click to see them.") };
                let view = CardView { key: "quiet summary".into(), app: "🌙".into(), title: "While it was quiet".into(), text, when: "now".into(), ..Default::default() };
                self.pop_up(Popup { view, conversation: None, left: self.settings.seconds.max(10.0), is_own: true });
            }
        }
        self.was_quiet = is_quiet;
    }

    // The phone

    fn phone_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Status(status, phone) => {
                    self.status = status;
                    self.panel.step.hear(status);
                    if status == Status::Connected {
                        if self.settings.phone != phone {
                            self.settings.phone = phone;
                            self.save_soon();
                            // The field for the name still has the other phone's.
                            if let Some(control) = &mut self.control {
                                control.drop_fields();
                            }
                        }
                        self.panel.is_pairing = false;
                        if !self.settings.has_paired {
                            self.settings.has_paired = true;
                            self.settings.save();
                        }
                        let address = self.server.phone_address();
                        if address.is_some() && address != self.settings.phone_address {
                            self.settings.phone_address = address;
                            self.save_soon();
                        }
                    }
                    if status != Status::Connected {
                        self.store.stop_ringing();
                    }
                    self.tell_problem();
                    self.panel.stage.is_dirty = true;
                    self.refresh_control();
                }
                Event::AppVersion(version) => self.phone_app = Some(version),
                Event::Message(mut message) => {
                    if !self.settings.calls {
                        message.call = None;
                    }
                    if let (Some(pkg), Some(name), "posted") = (&message.pkg, &message.app, message.kind.as_str()) {
                        if self.settings.apps.get(pkg).is_none_or(|a| a.name != *name) {
                            self.settings.apps.entry(pkg.clone()).or_default().name = name.clone();
                            self.save_soon();
                        }
                    }
                    let is_icon = message.kind == "icon";
                    let settings = &self.settings;
                    self.store.apply(*message, |item| policy::is_listed(settings, item));
                    if is_icon && self.control.as_ref().is_some_and(|c| c.page == Page::Apps) {
                        self.refresh_control();
                    }
                }
            }
        }
        self.react();
    }

    /// Says once when the phone can't connect until the user does something. An empty widget shows it by itself.
    fn tell_problem(&mut self) {
        if self.status == Status::Connected {
            self.told = None;
        }
        if !matches!(self.status, Status::WrongCode | Status::OldApp) || self.told == Some(self.status) || self.store.is_empty() {
            return;
        }
        self.told = Some(self.status);
        let text = if self.status == Status::OldApp { "Install XNOTIX there. It replaces Phone Notify." } else { "Open the widget's menu and choose Pair a phone." };
        let view = CardView { key: "problem".into(), app: "!".into(), title: self.status_text(), text: text.into(), when: "now".into(), ..Default::default() };
        self.pop_up(Popup { view, conversation: None, left: self.settings.seconds.max(10.0), is_own: true });
    }

    fn refresh_address(&mut self) {
        let address = self.server.address();
        self.squares = address.as_ref().and_then(|a| qr::encode(&Server::pairing_link(a, &self.code)));
        self.address = address;
        if self.panel.is_pairing {
            self.panel.stage.is_dirty = true;
        }
    }

    /// Asks the phone to connect, so that it doesn't have to find out by itself that this PC is on.
    fn knock(&self) {
        let is_needed = self.status == Status::Waiting || self.server.is_holding();
        if let (true, Some(phone)) = (is_needed, &self.settings.phone_address) {
            self.server.knock(phone);
        }
    }

    /// Sends it now, or wakes a sleeping phone for it.
    fn tell_phone(&mut self, message: serde_json::Value) {
        self.server.send(message);
        if self.status == Status::Resting {
            self.knocks = 0;
            self.knock();
            sys::timer(KNOCK, 1_000);
        }
    }

    /// The phone sleeps, but maybe not in this network any more.
    fn expect_phone(&mut self) {
        if self.status == Status::Resting {
            self.server.stop_resting();
            self.status = Status::Waiting;
            self.refresh_tray();
            self.panel.stage.is_dirty = true;
            self.refresh_control();
        }
    }

    fn new_code(&mut self) {
        self.code = self.settings.new_code();
        self.server.use_code(&self.code);
        self.refresh_address();
    }

    fn pair(&mut self) {
        self.panel.is_pairing = true;
        self.panel.step = Step::Pair;
        self.refresh_address();
        self.show_panel();
    }

    // Updates

    fn is_updating(&self) -> bool {
        matches!(self.update, update::State::Checking | update::State::Loading(_) | update::State::Starting)
    }

    /// Does something slow with the website, away from the windows.
    fn update_in_background(&mut self, state: update::State, work: impl FnOnce(&Source, &dyn Fn(News)) + Send + 'static) {
        if self.is_updating() {
            return;
        }
        self.update = state;
        let (source, send) = (self.source.clone(), self.tell_news.clone());
        std::thread::spawn(move || {
            work(&source, &|news| {
                let _ = send.send(news);
                sys::send(Message::Update);
            });
        });
        self.refresh_control();
    }

    fn check_updates(&mut self, by_hand: bool) {
        self.update_in_background(update::State::Checking, move |source, tell| tell(News::Checked { result: source.check(), by_hand }));
    }

    /// Looks once a day, but only if the user said yes to that.
    fn check_daily(&mut self) {
        if self.settings.check_updates != Some(true) || sys::now() < self.next_check {
            return;
        }
        let since = sys::now() - self.settings.update_checked;
        // After a restart, the widget doesn't know anymore what's in the version that it told about.
        let has_forgotten = self.newest.is_none() && self.update != update::State::Newest && is_newer(&self.settings.update_told, VERSION);
        if !(0..update::DAY).contains(&since) || has_forgotten {
            self.check_updates(false);
        }
    }

    fn install_update(&mut self) {
        let Some(release) = self.newest.clone().filter(|_| update::can_install(&self.places)) else { return };
        let places = self.places.clone();
        self.update_in_background(update::State::Loading(0.0), move |source, tell| {
            let result = source.install(&release, &places, &|part| tell(News::Got(part)));
            tell(result.map_or_else(News::Failed, |_| News::Started));
        });
    }

    fn hear_update(&mut self) {
        while let Ok(news) = self.update_news.try_recv() {
            self.update = match news {
                News::Checked { result: Ok(newest), .. } => {
                    self.settings.update_checked = sys::now();
                    self.save_soon();
                    self.newest = newest;
                    if self.newest.is_some() { update::State::Idle } else { update::State::Newest }
                }
                News::Checked { result: Err(problem), by_hand } => {
                    self.next_check = sys::now() + update::RETRY;
                    // Nobody has asked, so nobody needs to know.
                    if by_hand { update::State::Failed(problem) } else { update::State::Idle }
                }
                News::Got(part) => update::State::Loading(part),
                News::Failed(problem) => update::State::Failed(problem),
                News::Started => {
                    self.restarts = true;
                    self.later.push(Later::Quit);
                    update::State::Starting
                }
            };
        }
        self.tell_update();
        self.refresh_control();
    }

    /// Says once that there's a new version, when it doesn't disturb.
    fn tell_update(&mut self) {
        let Some(version) = self.newest.as_ref().map(|n| n.version.clone()).filter(|v| *v != self.settings.update_told) else { return };
        let is_seen = self.control.as_ref().is_some_and(|c| c.page == Page::Updates);
        if !is_seen {
            let is_busy = sys::attention() != Attention::Normal && self.options.data.is_none();
            if is_busy || !self.settings.popups || policy::is_quiet(&self.settings, sys::clock()) {
                return;
            }
            let (title, text) = (format!("XNOTIX {version} is here"), "Click to see what's new.".into());
            let view = CardView { key: UPDATE.into(), app: "✨".into(), title, text, when: "now".into(), ..Default::default() };
            self.pop_up(Popup { view, conversation: None, left: self.settings.seconds.max(10.0), is_own: true });
        }
        self.settings.update_told = version;
        self.save_soon();
    }

    // What the user does

    fn clear(&mut self, keys: &[String]) {
        self.store.clear(keys);
        self.react();
        self.panel.list.put_back();
    }

    /// The top card of a closed stack stands for the whole stack.
    fn together(&self, key: &str) -> Vec<String> {
        if self.is_piled() {
            return self.store.all().iter().map(|i| i.key.clone()).collect();
        }
        if self.is_flat() {
            return vec![key.into()];
        }
        match self.store.thread_of(key) {
            Some(thread) if thread.is_stacked() => thread.items.iter().map(|i| i.key.clone()).collect(),
            _ => vec![key.into()],
        }
    }

    fn clear_card(&mut self, key: &str) {
        self.clear(&self.together(key));
    }

    fn popup_swiped(&mut self, key: &str) {
        if self.settings.swipe == SwipeAction::Clear {
            self.store.clear(&[key.into()]);
        }
        // Otherwise the notification stays in the widget, like on an iPhone.
        self.popups.remove(key);
        self.stop_ringtone(key);
        self.react();
    }

    /// Asks for a second press, because clearing can't be undone.
    fn confirmed(&mut self, hit: Hit) -> bool {
        if self.panel.asking.as_ref() == Some(&hit) {
            self.panel.ask(None);
            sys::stop_timer(ASK_TIMEOUT);
            return true;
        }
        self.panel.ask(Some(hit));
        sys::timer(ASK_TIMEOUT, 4000);
        false
    }

    fn press_panel(&mut self, hit: Hit) {
        match hit {
            Hit::Card(key) if self.store.item(&key).is_some_and(|i| i.call.is_some()) => {}
            Hit::CallDecline(key) => self.answer_call(&key, Asked::Decline),
            Hit::CallSilence(key) => self.answer_call(&key, Asked::Silence),
            Hit::Card(_) if self.is_piled() => self.unfold(),
            Hit::CardClear(key) if self.is_piled() => self.panel.list.offer_clear(&key),
            Hit::Fold => self.fold(),
            Hit::Pair => self.pair(),
            Hit::Card(key) => {
                let stack = self.store.thread_of(&key).filter(|t| t.is_stacked() && !self.is_flat()).map(|t| t.id.clone());
                match stack {
                    Some(thread) => self.store.set_open(&thread, true),
                    None => {
                        let mut expanded = self.options.expanded.borrow_mut();
                        if !expanded.remove(&key) {
                            expanded.insert(key);
                        }
                    }
                }
                self.show_cards();
            }
            Hit::CardClear(key) => self.clear_card(&key),
            Hit::CardCode(key) => self.copy_code(&key, self.panel.list.code_on(&key)),
            Hit::SwipeClear => {
                if let Some(card) = self.panel.list.press_clear() {
                    self.clear_card(&card);
                }
            }
            // With a single app, its stack is the whole stack.
            Hit::ShowLess(_) if self.panel.is_open && self.store.threads.len() == 1 && self.store.ongoing.is_empty() => self.fold(),
            Hit::ShowLess(thread) => {
                self.store.set_open(&thread, false);
                self.show_cards();
            }
            Hit::ThreadClear(id) => {
                if self.confirmed(Hit::ThreadClear(id.clone())) {
                    let keys: Vec<String> = self.store.threads.iter().filter(|t| t.id == id).flat_map(|t| &t.items).map(|i| i.key.clone()).collect();
                    self.clear(&keys);
                }
            }
            Hit::ClearAll => {
                if self.confirmed(Hit::ClearAll) {
                    self.store.clear_all();
                    self.react();
                }
            }
            Hit::Menu => self.open_control(Page::Overview),
            Hit::NewCode => self.new_code(),
            Hit::OpenAppPage => sys::open_page(update::WEBSITE),
            Hit::GetApp | Hit::HaveApp => {
                self.panel.step = if hit == Hit::GetApp { Step::GetApp } else { Step::Pair };
                self.panel.stage.is_dirty = true;
            }
            Hit::PairingDone => {
                self.panel.is_pairing = false;
                self.panel.stage.is_dirty = true;
            }
            _ => {}
        }
    }

    /// Copies the code that the pressed button shows, and lets the button say so for a moment.
    fn copy_code(&mut self, key: &str, code: Option<String>) {
        let Some(code) = code else { return };
        let worked = sys::copy(&code);
        self.copied = Some((key.into(), worked));
        self.popups.set_copied(key, worked);
        self.show_cards();
        sys::timer(COPIED, if worked { 1300 } else { 2500 });
    }

    /// The button says "Copy" again. A pop-up has done its job once its code is copied.
    fn forget_copied(&mut self) {
        self.copied = None;
        self.popups.forget_copied();
        self.show_cards();
    }

    fn press_popup(&mut self, hit: Hit) {
        match hit {
            Hit::Card(key) if key == UPDATE => {
                self.popups.remove(&key);
                self.open_control(Page::Updates);
            }
            // Only its buttons do something, so that a call doesn't disappear by accident.
            Hit::Card(key) if self.popups.shown.iter().any(|p| p.view.key == key && p.view.call.is_some()) => {}
            Hit::CallDecline(key) => self.answer_call(&key, Asked::Decline),
            Hit::CallSilence(key) => self.answer_call(&key, Asked::Silence),
            Hit::Card(key) => match self.settings.click {
                ClickAction::Expand if !self.popups.shown.iter().any(|p| p.view.key == key && p.is_own) => {
                    for popup in self.popups.shown.iter_mut().filter(|p| p.view.key == key) {
                        popup.view.is_expanded = !popup.view.is_expanded;
                    }
                    self.popups.arrange();
                }
                ClickAction::Hide => self.popups.remove(&key),
                _ => {
                    self.popups.remove(&key);
                    self.show_panel();
                }
            },
            Hit::CardClear(key) => self.clear(&[key]),
            Hit::CardCode(key) => self.copy_code(&key, self.popups.list.code_on(&key)),
            _ => {}
        }
    }

    fn card_menu(&mut self, key: String, place: Point) {
        let Some(item) = self.store.item(&key).filter(|i| i.call.is_none()) else { return };
        let mut items = vec![MenuItem::new("Copy text"), MenuItem::line()];
        items.extend(["Remind me in 10 minutes", "Remind me in 1 hour", "Remind me this evening", "Remind me tomorrow morning"].map(MenuItem::new));
        items.extend([MenuItem::line(), MenuItem::new(format!("No pop-ups from {}", item.app)), MenuItem::new(format!("Settings for {}", item.app)), MenuItem::new("Control center")]);
        if item.clearable {
            items.extend([MenuItem::line(), MenuItem::new(if self.together(&key).len() > 1 { "Clear all of these" } else { "Clear" })]);
        }
        self.later.push(Later::Menu { items, place, then: Then::Card(key) });
    }

    fn card_menu_chosen(&mut self, key: &str, chosen: usize) {
        let Some(item) = self.store.item(key).cloned() else { return };
        let now = sys::now();
        let clock = sys::clock();
        let until = |minute: u32, next_day: bool| {
            let mut minutes = minute as i64 - clock.minute as i64;
            if next_day || minutes <= 0 {
                minutes += 24 * 60;
            }
            now + minutes * 60_000
        };
        let time = match chosen {
            0 => {
                sys::copy(&[item.title.as_str(), &item.text].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join("\n"));
                return;
            }
            2 => now + 10 * 60_000,
            3 => now + 60 * 60_000,
            4 => until(18 * 60, false),
            5 => until(8 * 60, clock.minute >= 8 * 60),
            7 => {
                self.settings.apps.entry(item.pkg.clone()).or_default().popups = false;
                return self.settings_changed();
            }
            8 => {
                self.open_control(Page::Apps);
                return self.do_act(Act::OpenApp(item.pkg.clone()));
            }
            9 => return self.open_control(Page::Overview),
            11 => return self.clear_card(key),
            _ => return,
        };
        // From the stack with everything, only the one on top.
        let keys = if self.is_piled() { vec![key.into()] } else { self.together(key) };
        self.store.snooze(&keys, time);
        self.react();
    }

    fn main_menu(&mut self, place: Point) {
        let (items, has_update) = self.main_items();
        self.later.push(Later::Menu { items, place, then: Then::Main { has_update } });
    }

    /// What's in the menu, and whether it begins with the update.
    fn main_items(&self) -> (Vec<MenuItem>, bool) {
        let mut items = match &self.newest {
            Some(newest) => vec![MenuItem::new(format!("Update to {}", newest.version)), MenuItem::line()],
            None => vec![],
        };
        let has_update = !items.is_empty();
        items.extend([
            MenuItem::new(if self.panel.stage.is_visible { "Hide widget" } else { "Show widget" }),
            MenuItem::new("Control center"),
            MenuItem::line(),
            MenuItem::checked("Do not disturb", self.settings.do_not_disturb),
            MenuItem::checked("Keep on top", self.settings.keep_on_top),
            MenuItem::checked("Lock position", self.settings.lock_position),
            MenuItem::new("Pair a phone"),
            MenuItem::line(),
            MenuItem::new("Quit"),
        ]);
        (items, has_update)
    }

    fn menu_chosen(&mut self, then: Then, chosen: Option<usize>) {
        let Some(chosen) = chosen else { return };
        match then {
            Then::Card(key) => self.card_menu_chosen(&key, chosen),
            Then::Row(row) => self.change(row, Value::Number(chosen as f64), true),
            Then::Field => {
                if let Some(letter) = ['x', 'c', 'v', ' ', 'a'].get(chosen) {
                    self.type_key(Key::Letter(*letter), Held { ctrl: true, ..Held::default() });
                }
            }
            Then::Main { has_update: true } if chosen < 2 => self.open_control(Page::Updates),
            Then::Main { has_update } => match chosen - if has_update { 2 } else { 0 } {
                0 if self.panel.stage.is_visible => self.hide_panel(),
                0 => self.show_panel(),
                1 => self.open_control(Page::Overview),
                3 => {
                    self.settings.do_not_disturb = !self.settings.do_not_disturb;
                    self.settings_changed();
                }
                4 => {
                    self.settings.keep_on_top = !self.settings.keep_on_top;
                    self.settings_changed();
                }
                5 => {
                    self.settings.lock_position = !self.settings.lock_position;
                    self.settings_changed();
                }
                6 => self.pair(),
                8 => self.later.push(Later::Quit),
                _ => {}
            },
        }
    }

    /// Does what had to wait.
    fn do_later(&mut self) {
        for later in std::mem::take(&mut self.later) {
            match later {
                Later::Menu { items, place, then } => {
                    self.close_menu(None);
                    self.menu = Menu::open(items, place, self.look.colors.is_light).map(|menu| (menu, then));
                }
                Later::Quit => self.has_quit = true,
            }
        }
    }

    fn close_menu(&mut self, chosen: Option<usize>) {
        if let Some((menu, then)) = self.menu.take() {
            menu.close();
            self.menu_chosen(then, chosen);
        }
    }

    // The control center

    fn open_control(&mut self, page: Page) {
        if self.control.is_none() {
            let Some((window, place)) = self.create_control() else { return };
            let mut control = Control::new(window, page);
            control.stage.scale = sys::scale();
            (control.stage.x, control.stage.y) = (place.left, place.top);
            (control.stage.w, control.stage.h) = (place.right - place.left, place.bottom - place.top);
            self.control = Some(control);
        }
        let control = self.control.as_mut().unwrap();
        control.open(page, None);
        self.refresh_control();
        if let Some(control) = &mut self.control {
            control.arrange();
            let window = control.stage.window;
            self.draw();
            sys::show(window, true);
        }
    }

    fn create_control(&self) -> Option<(Window, Area)> {
        let area = sys::screen_at(Point { x: self.panel.stage.x, y: self.panel.stage.y }).area;
        let scale = sys::scale();
        let pixels = |units: f32| (units * scale) as i32;
        // The title bar needs some room too.
        let (w, h) = (pixels(880.0).min(area.right - area.left), pixels(660.0).min(area.bottom - area.top - pixels(40.0)));
        let (left, top) = ((area.left + area.right - w) / 2, (area.top + area.bottom - h) / 2);
        let place = Area { left, top, right: left + w, bottom: top + h };
        let window = sys::create(sys::Kind::Normal, "XNOTIX control center", place)?;
        sys::set_least_size(window, pixels(640.0), pixels(580.0));
        let icons: Vec<u32> = [16, 32, 48, 128].iter().flat_map(|size| [*size, *size].into_iter().chain(sys::icon_numbers(*size))).collect();
        sys::set_icon(window, &icons);
        sys::set_dark(window, !self.look.colors.is_light);
        Some((window, place))
    }

    fn status_text(&self) -> String {
        self.info().status_text()
    }

    /// Builds the page again, after something changed.
    fn refresh_control(&mut self) {
        let Some(mut control) = self.control.take() else { return };
        let colors = &self.look.colors;
        let facts = Facts {
            status: self.status_text(),
            status_color: match self.status {
                Status::Connected | Status::Resting => colors.good,
                Status::Waiting => colors.text_secondary,
                _ => colors.attention,
            },
            is_quiet: policy::is_quiet(&self.settings, sys::clock()),
            starts_by_itself: settings::starts_by_itself(),
            can_start_by_itself: self.options.data.is_none(),
            screens: sys::screens().len(),
            overlap: self.panel.stage.is_visible && sys::overlap(&self.panel.closed_area(), &self.popups.first_area()),
            icons: self.settings.apps.keys().filter_map(|pkg| Some((pkg.clone(), self.store.icon(pkg)?.clone()))).collect(),
            history: &self.history,
            memory: format!("XNOTIX {VERSION}, made in Rust."),
            update: self.update,
            update_color: match self.update {
                update::State::Failed(_) => colors.attention,
                update::State::Newest => colors.good,
                _ if self.newest.is_some() => colors.accent,
                _ => colors.text_secondary,
            },
            newest: self.newest.as_ref(),
            old_phone_app: self.phone_app.as_ref().is_some_and(|version| is_newer(control::CALLS_NEED, version)).then_some(colors.attention),
            can_install: update::can_install(&self.places),
            hotkey_note: if sys::is_wayland() { "If it doesn't work everywhere, let your desktop run this for a key: xnotix --toggle" } else { "" },
        };
        control.has_update = self.newest.is_some();
        control.set_rows(control::rows(control.page, control.app.as_deref(), &self.settings, &facts));
        self.control = Some(control);
    }

    fn settings_changed(&mut self) {
        let was_light = self.look.colors.is_light;
        self.apply_settings();
        if !self.settings.ring {
            self.stop_ringtone(&self.rings_for.clone().unwrap_or_default());
        }
        self.react();
        self.check_quiet();
        self.save_soon();
        if was_light != self.look.colors.is_light {
            self.recolor_control();
        }
        self.refresh_control();
    }

    fn recolor_control(&mut self) {
        if let Some(control) = &mut self.control {
            sys::set_dark(control.stage.window, !self.look.colors.is_light);
            control.stage.is_dirty = true;
        }
    }

    fn save_soon(&self) {
        sys::timer(SAVE, 600);
    }

    /// Changes the setting in this row. `is_final` is false while a slider still moves.
    fn change(&mut self, row: usize, value: Value, is_final: bool) {
        let Some((change, previews)) = self.control.as_ref().and_then(|c| c.rows.get(row)).map(|r| (r.change.clone(), r.previews)) else { return };
        if let Some(change) = change {
            change(&mut self.settings, &value);
            self.settings_changed();
            if previews && is_final {
                self.popups.remove_all();
                // A moment later, so that the old one is out of the way.
                sys::timer(PREVIEW, 350);
            }
        }
    }

    fn press_control(&mut self, hit: Hit) {
        let Some(control) = &mut self.control else { return };
        let (row, part) = match hit {
            Hit::Page(index) => {
                control.open(PAGES[index].0, None);
                return self.refresh_control();
            }
            Hit::Row(row, part) => (row, part),
            _ => return,
        };
        let Some(r) = control.rows.get(row) else { return };
        match &r.kind {
            Kind::Switch(on) => {
                if r.change.is_none() {
                    return self.do_act(Act::StartByItself);
                }
                let on = *on;
                self.change(row, Value::Number(if on { 0.0 } else { 1.0 }), true);
            }
            Kind::Choice { .. } | Kind::Places(_) | Kind::Colors(_) | Kind::Days(_) => self.change(row, Value::Number(part as f64), true),
            Kind::Menu { options, selected } => {
                let items = options.iter().enumerate().map(|(i, o)| MenuItem::checked(o.clone(), i == *selected)).collect();
                let Some(rect) = control.stage.spot(&Hit::Row(row, 0)).map(|s| s.rect) else { return };
                let s = control.stage.scale;
                let place = Point { x: control.stage.x + (rect.x * s) as i32, y: control.stage.y + ((rect.bottom() + 2.0) * s) as i32 };
                self.later.push(Later::Menu { items, place, then: Then::Row(row) });
            }
            Kind::Buttons(list) => {
                let Some((_, act)) = list.get(part) else { return };
                let act = act.clone();
                if matches!(act, Act::Reset | Act::Quit) && control.asking != Some((row, part)) {
                    control.asking = Some((row, part));
                    control.stage.is_dirty = true;
                    return sys::timer(ASK_TIMEOUT, 4000);
                }
                control.asking = None;
                self.do_act(act);
            }
            Kind::Link(_, act) => {
                let act = act.clone();
                self.do_act(act);
            }
            _ => {}
        }
    }

    fn do_act(&mut self, act: Act) {
        match act {
            Act::Preview => self.preview(),
            Act::PreviewMany => {
                for _ in 0..3 {
                    self.preview();
                }
            }
            Act::Pair => self.pair(),
            Act::ShowWidget => self.show_panel(),
            Act::SampleCall => self.sample_call(),
            Act::TryKnownSound => sys::play(&self.settings.sound_file),
            Act::StartByItself => {
                // A test copy must not change how the real one starts.
                if self.options.data.is_none() {
                    settings::set_starts_by_itself(this_program().as_deref().filter(|_| !settings::starts_by_itself()));
                }
            }
            Act::OpenApp(pkg) => {
                if let Some(control) = &mut self.control {
                    control.open(Page::Apps, Some(pkg));
                }
            }
            Act::CloseApp => {
                if let Some(control) = &mut self.control {
                    control.open(Page::Apps, None);
                }
            }
            Act::PutStackBack => {
                self.settings.panel_place = PanelPlace::Free;
                self.settings_changed();
            }
            Act::AddRule => {
                self.settings.rules.push(Default::default());
                self.settings_changed();
            }
            Act::RemoveRule(index) => {
                if index < self.settings.rules.len() {
                    self.settings.rules.remove(index);
                }
                if let Some(control) = &mut self.control {
                    control.open(Page::Rules, None); // The text fields belong to other rules now.
                }
                self.settings_changed();
            }
            Act::CopyHistory(index) => {
                if let Some(entry) = self.history.get(index) {
                    sys::copy(&[entry.title.as_str(), &entry.text].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join("\n"));
                }
            }
            Act::ClearHistory => self.history.clear(),
            Act::OpenUpdates => self.open_control(Page::Updates),
            Act::CheckUpdates => self.check_updates(true),
            Act::InstallUpdate => self.install_update(),
            Act::OpenWebsite => sys::open_page(update::WEBSITE),
            Act::Reset => {
                let apps: Vec<(String, String)> = self.settings.apps.iter().map(|(pkg, a)| (pkg.clone(), a.name.clone())).collect();
                self.settings.reset();
                for (pkg, name) in apps {
                    self.settings.apps.entry(pkg).or_default().name = name;
                }
                self.settings_changed();
            }
            Act::Quit => self.later.push(Later::Quit),
        }
        self.refresh_control();
    }

    // What happens

    pub fn handle(&mut self, input: Input) {
        match input {
            Input::Timer(id) => self.timer(id),
            Input::Message(message) => self.hear(message),
            Input::Window(window, event) => {
                // On Wayland, the window in use still gets the keys while a menu is open.
                let is_key = matches!(event, Happened::Key(..));
                if let Some((menu, _)) = self.menu.as_mut().filter(|(menu, _)| menu.window == window || is_key) {
                    if let menu::Then::Close(chosen) = menu.handle(event) {
                        self.close_menu(chosen);
                    }
                } else if window == self.panel.stage.window {
                    self.handle_panel(event);
                } else if window == self.popups.stage.window {
                    self.handle_popups(event);
                } else if self.control.as_ref().is_some_and(|c| c.stage.window == window) {
                    self.handle_control(event);
                }
            }
        }
        self.do_later();
    }

    fn hear(&mut self, message: Message) {
        match message {
            Message::Phone => self.phone_events(),
            Message::Update => self.hear_update(),
            Message::Show => self.show_panel(),
            Message::Toggle if self.panel.stage.is_visible => self.hide_panel(),
            Message::Toggle => self.show_panel(),
            Message::Tray(chosen) => self.menu_chosen(Then::Main { has_update: self.newest.is_some() }, Some(chosen)),
            Message::TrayReady => {}
            Message::Quit => self.later.push(Later::Quit),
            Message::WindowChanged => {
                if self.menu.as_ref().is_some_and(|(menu, _)| !menu.is_new()) {
                    self.close_menu(None);
                }
            }
            Message::DesktopChanged => self.desktop_changed(),
            // The PC woke up. Its network needs a moment.
            Message::WokeUp => {
                self.expect_phone(); // It may have tried while this PC slept.
                sys::timer(KNOCK, 4_000);
            }
            Message::ReaderStarted => {
                for stage in self.stages() {
                    stage.is_dirty = true;
                }
            }
            Message::Pressed { window, number, how } => {
                let Some(hit) = self.stages().into_iter().find(|s| s.window == window).and_then(|s| s.find_number(number)) else { return };
                if window == self.panel.stage.window {
                    self.press_panel(hit);
                } else if window == self.popups.stage.window {
                    self.press_popup(hit);
                } else if how != 0 {
                    self.nudge(hit, how as f64);
                } else if self.control.as_ref().is_some_and(|c| c.is_field(Some(&hit))) {
                    self.type_into(Some(hit));
                } else {
                    self.press_control(hit);
                }
            }
            #[cfg(feature = "snapshots")]
            Message::Snapshot => {
                let folder = self.options.data.clone().unwrap_or_default();
                for (name, stage) in ["panel", "popups", "control"].into_iter().zip(self.stages()) {
                    if let Some(surface) = &stage.surface {
                        surface.save(&folder.join(format!("snapshot-{name}")));
                    }
                }
                let _ = std::fs::write(folder.join("frames"), std::mem::take(&mut self.frames).iter().map(|f| f.to_string()).collect::<Vec<_>>().join("\n"));
            }
        }
    }

    fn stages(&mut self) -> Vec<&mut Stage> {
        [Some(&mut self.panel.stage), Some(&mut self.popups.stage), self.control.as_mut().map(|c| &mut c.stage)].into_iter().flatten().collect()
    }

    /// The theme, the wallpaper, the bars or the screens.
    fn desktop_changed(&mut self) {
        let was_light = self.look.colors.is_light;
        self.apply_settings();
        if was_light != self.look.colors.is_light {
            self.recolor_control();
        }
        if let Some(control) = self.control.as_mut().filter(|c| c.stage.scale != sys::scale()) {
            control.stage.scale = sys::scale();
            control.stage.drop_drawings();
            control.arrange();
        }
        self.refresh_control();
    }

    fn timer(&mut self, id: usize) {
        match id {
            EVERY_MINUTE => {
                // The address can change, for example when the network comes up after signing in.
                self.refresh_address();
                self.knock();
                self.store.wake(sys::now());
                self.react();
                self.check_quiet();
                self.check_daily();
                self.tell_update();
            }
            KNOCK => {
                sys::stop_timer(KNOCK);
                self.knock();
                if self.status == Status::Resting && self.server.is_holding() {
                    self.knocks += 1;
                    if self.knocks < KNOCKS {
                        sys::timer(KNOCK, 1_000);
                    } else {
                        self.expect_phone();
                    }
                }
            }
            SETTLE => {
                sys::stop_timer(SETTLE);
                self.store.settle_summaries();
                self.react();
            }
            COUNT_DOWN => {
                self.popups.count_down(COUNT_STEP, &self.settings);
                if !self.popups.shown.iter().any(|p| p.view.key == SAMPLE_CALL) {
                    self.stop_ringtone(SAMPLE_CALL);
                }
            }
            ASKED => {
                sys::stop_timer(ASKED);
                self.forget_asked();
            }
            ASK_TIMEOUT => {
                sys::stop_timer(ASK_TIMEOUT);
                self.panel.ask(None);
                if let Some(control) = &mut self.control {
                    control.asking = None;
                    control.stage.is_dirty = true;
                }
            }
            SAVE => {
                sys::stop_timer(SAVE);
                self.settings.save();
            }
            PREVIEW => {
                sys::stop_timer(PREVIEW);
                self.preview();
            }
            COPIED => {
                sys::stop_timer(COPIED);
                self.forget_copied();
            }
            CARET => match self.control.as_mut().filter(|c| c.is_typing()) {
                Some(control) => control.stage.is_dirty = true,
                None => sys::stop_timer(CARET),
            },
            _ => {}
        }
    }

    fn handle_panel(&mut self, event: Happened) {
        let p = &mut self.panel;
        let on_stage = |stage: &Stage, at: sys::At| (at.on_screen.x - stage.x, at.on_screen.y - stage.y);
        match event {
            Happened::Press(Button::Left, at) => {
                let (px, py) = on_stage(&p.stage, at);
                let (x, y) = p.stage.to_units(px, py);
                p.stage.shows_focus = false;
                let hit = p.stage.hit_at(x, y);
                p.grab(px, py);
                if !p.is_pairing && hit != Some(Hit::SwipeClear) {
                    let (lx, ly) = p.in_list(x, y);
                    let is_used = !matches!(hit, Some(Hit::Fold | Hit::ClearAll | Hit::Menu)) && p.list.press(lx, ly);
                    p.stage.press = hit.filter(|_| !is_used);
                } else {
                    p.stage.press = hit;
                }
                p.stage.is_dirty = true;
            }
            Happened::Move { at, is_down } => {
                let (px, py) = on_stage(&p.stage, at);
                let (x, y) = p.stage.to_units(px, py);
                // Something else has taken the pointer, so nobody said that it was let go.
                if !is_down && (p.grab.take().is_some() | p.stage.press.take().is_some()) {
                    p.list.cancel_swipe();
                    p.stage.is_dirty = true;
                }
                let is_moving = p.grab.as_ref().is_some_and(|g| g.is_moving);
                let (lx, ly) = p.in_list(x, y);
                if is_down && !is_moving && p.list.drag(lx, ly) {
                    // Sideways swipes a card. Any other way moves the widget.
                    p.grab = None;
                    p.stage.press = None;
                    p.stage.is_dirty = true;
                } else if !p.drag(px, py) {
                    p.stage.point_at(x, y);
                }
            }
            Happened::Release(Button::Left, at) => {
                let (px, py) = on_stage(&p.stage, at);
                let (x, y) = p.stage.to_units(px, py);
                if p.drop() {
                    return self.panel_moved();
                }
                let swiped = p.list.release();
                let pressed = p.stage.press.take().filter(|hit| p.stage.hit_at(x, y).as_ref() == Some(hit));
                p.stage.is_dirty = true;
                if let Some(card) = swiped {
                    self.clear_card(&card);
                } else if let Some(hit) = pressed {
                    self.press_panel(hit);
                }
            }
            Happened::Release(Button::Right, at) => {
                let (px, py) = on_stage(&p.stage, at);
                let (x, y) = p.stage.to_units(px, py);
                match p.stage.hit_at(x, y).as_ref().and_then(Hit::card) {
                    Some(key) => self.card_menu(key.clone(), at.on_screen),
                    None => self.main_menu(at.on_screen),
                }
            }
            Happened::Wheel(_, distance) if !p.is_pairing => p.scroll_by(-distance * 0.9),
            Happened::Sideways(at, distance) if !p.is_pairing => {
                let (px, py) = on_stage(&p.stage, at);
                let (x, y) = p.stage.to_units(px, py);
                let (lx, ly) = p.in_list(x, y);
                p.list.swipe_sideways(lx, ly, distance);
                p.stage.is_dirty = true;
            }
            Happened::Left => {
                p.stage.pointer_left();
            }
            Happened::Key(key, held) => self.panel_key(key, held),
            Happened::Focus(has_it) => {
                p.stage.reader.set_active(has_it);
                if !has_it {
                    p.stage.shows_focus = false;
                    p.stage.is_dirty = true;
                }
            }
            // The desktop has the last word on where windows are.
            Happened::Moved(place) if p.grab.as_ref().is_none_or(|g| !g.is_moving) => (p.stage.x, p.stage.y) = (place.x, place.y),
            // Alt+F4 hides the widget. Quit is in the menu.
            Happened::Close => self.hide_panel(),
            _ => {}
        }
    }

    fn panel_moved(&mut self) {
        if self.options.place.is_some() {
            return;
        }
        let scale = sys::scale() as f64;
        (self.settings.left, self.settings.top) = (Some(self.panel.stage.x as f64 / scale), Some(self.panel.stage.y as f64 / scale));
        self.settings.panel_place = PanelPlace::Free;
        self.settings_changed();
    }

    fn panel_key(&mut self, key: Key, held: Held) {
        let p = &mut self.panel;
        let focus = p.stage.focus.clone().filter(|_| p.stage.shows_focus);
        match (key, focus) {
            (Key::Tab, _) => {
                p.stage.move_focus(held.shift);
                if let Some(hit) = p.stage.focus.clone() {
                    p.reveal(&hit);
                }
            }
            (Key::Enter | Key::Letter(' '), Some(hit)) => self.press_panel(hit),
            (Key::Delete, Some(Hit::Card(key) | Hit::CardClear(key) | Hit::CardCode(key))) => self.press_panel(Hit::CardClear(key)),
            (Key::Menu, Some(Hit::Card(key))) => {
                let place = Point { x: p.stage.x + 80, y: p.stage.y + 120 };
                self.card_menu(key, place);
            }
            (Key::Escape, _) if p.asking.is_some() => p.ask(None),
            (Key::Escape, _) if p.is_open => self.fold(),
            (Key::Down, _) => p.scroll_by(80.0),
            (Key::Up, _) => p.scroll_by(-80.0),
            (Key::PageDown, _) => p.scroll_by(500.0),
            (Key::PageUp, _) => p.scroll_by(-500.0),
            (Key::Home, _) => p.scroll_by(-1e9),
            (Key::End, _) => p.scroll_by(1e9),
            _ => {}
        }
    }

    fn handle_popups(&mut self, event: Happened) {
        let p = &mut self.popups;
        let units = |stage: &Stage, at: sys::At| stage.to_units(at.on_screen.x - stage.x, at.on_screen.y - stage.y);
        match event {
            Happened::Press(Button::Left, at) => {
                let (x, y) = units(&p.stage, at);
                let (lx, ly) = p.in_list(x, y);
                p.stage.press = p.stage.hit_at(x, y);
                p.list.press(lx, ly);
                p.stage.is_dirty = true;
            }
            Happened::Move { at, is_down } => {
                let (x, y) = units(&p.stage, at);
                let (lx, ly) = p.in_list(x, y);
                if !is_down && p.stage.press.take().is_some() {
                    p.list.cancel_swipe();
                    p.stage.is_dirty = true;
                }
                if is_down && p.list.drag(lx, ly) {
                    p.stage.press = None;
                    p.stage.is_dirty = true;
                } else {
                    p.point_at(x, y);
                }
            }
            Happened::Release(Button::Left, at) => {
                let (x, y) = units(&p.stage, at);
                let swiped = p.list.release();
                let pressed = p.stage.press.take().filter(|hit| p.stage.hit_at(x, y).as_ref() == Some(hit));
                p.stage.is_dirty = true;
                if let Some(card) = swiped {
                    self.popup_swiped(&card);
                } else if let Some(hit) = pressed {
                    self.press_popup(hit);
                }
            }
            Happened::Release(Button::Right, at) => {
                let (x, y) = units(&p.stage, at);
                if let Some(key) = p.stage.hit_at(x, y).as_ref().and_then(Hit::card) {
                    self.card_menu(key.clone(), at.on_screen);
                }
            }
            Happened::Sideways(at, distance) => {
                let (x, y) = units(&p.stage, at);
                let (lx, ly) = p.in_list(x, y);
                p.list.swipe_sideways(lx, ly, distance);
                p.stage.is_dirty = true;
            }
            Happened::Left => {
                p.stage.pointer_left();
            }
            Happened::Close => p.remove_all(),
            _ => {}
        }
    }

    fn handle_control(&mut self, event: Happened) {
        let Some(c) = &mut self.control else { return };
        match event {
            Happened::Visible(is_visible) => {
                c.stage.is_visible = is_visible;
                if is_visible { c.stage.is_dirty = true } else { c.stage.drop_drawings() }
            }
            Happened::Resized(w, h) if (w, h) != (c.stage.w, c.stage.h) => {
                (c.stage.w, c.stage.h) = (w, h);
                c.arrange();
            }
            Happened::Moved(place) => (c.stage.x, c.stage.y) = (place.x, place.y),
            Happened::Press(Button::Left, at) => {
                let (x, y) = c.stage.to_units(at.x, at.y);
                c.stage.shows_focus = false;
                c.stage.press = c.stage.hit_at(x, y);
                let hit = c.stage.press.clone().filter(|hit| c.is_field(Some(hit)));
                self.type_into(hit);
                let Some(c) = &mut self.control else { return };
                let along = c.in_field(x);
                if let Some(field) = c.field() {
                    return field.press(along, at.shift);
                }
                if let Some(Hit::Row(row, _)) = c.stage.press {
                    if let Some(value) = c.slide_to(row, x) {
                        c.sliding = Some(row);
                        self.change(row, Value::Number(value), false);
                    }
                }
            }
            Happened::Move { at, is_down } => {
                let (x, y) = c.stage.to_units(at.x, at.y);
                if !is_down && (c.sliding.take().is_some() | c.stage.press.take().is_some()) {
                    c.stage.is_dirty = true;
                }
                if let Some(row) = c.sliding {
                    let now = matches!(c.rows.get(row).map(|r| &r.kind), Some(Kind::Slider { value, .. }) if c.slide_to(row, x) == Some(*value));
                    if let Some(value) = c.slide_to(row, x).filter(|_| !now) {
                        self.change(row, Value::Number(value), false);
                    }
                    return;
                }
                if is_down && c.is_typing() && c.is_field(c.stage.press.as_ref()) {
                    let along = c.in_field(x);
                    c.stage.is_dirty = true;
                    return c.field().into_iter().for_each(|field| field.drag(along));
                }
                c.stage.point_at(x, y);
                sys::set_beam(c.stage.window, c.is_field(c.stage.hover.as_ref()));
            }
            Happened::Release(Button::Left, at) => {
                let (x, y) = c.stage.to_units(at.x, at.y);
                let pressed = c.stage.press.take().filter(|hit| c.stage.hit_at(x, y).as_ref() == Some(hit));
                if let Some(row) = c.sliding.take() {
                    if let Some(value) = c.slide_to(row, x) {
                        self.change(row, Value::Number(value), true);
                    }
                } else if let Some(hit) = pressed {
                    self.press_control(hit);
                }
            }
            Happened::Release(Button::Right, at) => {
                let (x, y) = c.stage.to_units(at.x, at.y);
                let hit = c.stage.hit_at(x, y).filter(|hit| c.is_field(Some(hit)));
                if hit.is_some() {
                    self.type_into(hit);
                    let items = vec![MenuItem::new("Cut"), MenuItem::new("Copy"), MenuItem::new("Paste"), MenuItem::line(), MenuItem::new("Select all")];
                    self.later.push(Later::Menu { items, place: at.on_screen, then: Then::Field });
                }
            }
            Happened::Wheel(_, distance) => c.scroll_by(-distance * 0.9),
            Happened::Left => {
                c.stage.pointer_left();
            }
            Happened::Key(key, held) => self.control_key(key, held),
            Happened::Paste(content) => {
                let Some(field) = c.field().filter(|_| !content.is_empty()) else { return };
                if field.insert(&content) {
                    let (row, content) = (field.row, field.text.clone());
                    c.stage.is_dirty = true;
                    self.change(row, Value::Text(content), true);
                }
            }
            Happened::Focus(has_it) => {
                c.stage.reader.set_active(has_it);
                if !has_it {
                    self.type_into(None);
                }
            }
            Happened::Close => {
                let window = c.stage.window;
                self.control = None;
                self.settings.save();
                sys::destroy(window);
            }
            _ => {}
        }
    }

    /// Moves a slider with the keyboard or a screen reader.
    fn nudge(&mut self, hit: Hit, steps: f64) {
        let Hit::Row(row, _) = hit else { return };
        let Some(Kind::Slider { value, min, max, step, .. }) = self.control.as_ref().and_then(|c| c.rows.get(row)).map(|r| &r.kind) else { return };
        let value = (value + step * steps).clamp(*min, *max);
        self.change(row, Value::Number(value), true);
    }

    fn control_key(&mut self, key: Key, held: Held) {
        let Some(c) = &mut self.control else { return };
        if c.is_typing() && key != Key::Tab {
            if matches!(key, Key::Escape | Key::Enter) {
                return self.type_into(None);
            }
            if self.type_key(key, held) || matches!(key, Key::Letter(_)) {
                return;
            }
        }
        let Some(c) = &mut self.control else { return };
        let focus = c.stage.focus.clone().filter(|_| c.stage.shows_focus);
        let on_slider = focus.as_ref().and_then(|f| c.stage.spot(f)).is_some_and(|s| matches!(s.state, State::Slider { .. }));
        match (key, focus) {
            (Key::Tab, _) => {
                c.stage.move_focus(held.shift);
                c.reveal();
                let hit = c.stage.focus.clone().filter(|hit| c.is_field(Some(hit)));
                self.type_into(hit);
                if let Some(field) = self.control.as_mut().and_then(|c| c.field()) {
                    field.select_all();
                }
            }
            (Key::Left | Key::Right, Some(hit)) if on_slider => self.nudge(hit, if key == Key::Left { -1.0 } else { 1.0 }),
            (Key::Enter | Key::Letter(' '), Some(hit)) if c.is_field(Some(&hit)) => self.type_into(Some(hit)),
            (Key::Enter | Key::Letter(' '), Some(hit)) => self.press_control(hit),
            (Key::Down, _) => c.scroll_by(60.0),
            (Key::Up, _) => c.scroll_by(-60.0),
            (Key::PageDown, _) => c.scroll_by(400.0),
            (Key::PageUp, _) => c.scroll_by(-400.0),
            _ => {}
        }
    }

    /// This text field gets the keyboard, or none.
    fn type_into(&mut self, hit: Option<Hit>) {
        let Some(c) = &mut self.control else { return };
        if c.type_into(hit.as_ref()).is_some() {
            // The Tab key goes on from here.
            c.stage.focus = hit;
            c.stage.is_dirty = true;
            sys::timer(CARET, BLINK.as_millis() as u64);
        }
    }

    /// Returns false if the text field has no use for this key.
    fn type_key(&mut self, key: Key, held: Held) -> bool {
        let Some(c) = &mut self.control else { return false };
        let window = c.stage.window;
        c.stage.is_dirty = true;
        let Some(field) = c.field() else { return false };
        let typed = field.key(key, held);
        let (row, content) = (field.row, field.text.clone());
        sys::timer(CARET, BLINK.as_millis() as u64);
        match typed {
            Typed::Nothing => return false,
            Typed::Moved => {}
            Typed::Copied(text) => {
                sys::copy(&text);
            }
            Typed::Cut(text) => {
                sys::copy(&text);
                self.change(row, Value::Text(content), true);
            }
            Typed::Changed => self.change(row, Value::Text(content), true),
            Typed::Paste => sys::ask_clipboard(window),
        }
        true
    }

    /// Keeps the icon next to the clock up to date.
    pub fn refresh_tray(&mut self) {
        let (tip, (items, _)) = (self.status_text(), self.main_items());
        self.tray.set(tip, &items);
    }

    pub fn close(&mut self) {
        sys::stop_sound();
        self.settings.save();
        self.tray.remove();
    }

    /// Starts the new version in the place of this one. Returns only if that didn't work.
    pub fn restart(&self) {
        use std::os::unix::process::CommandExt;
        let mut command = std::process::Command::new(self.places.exe());
        command.args(std::env::args_os().skip(1).filter(|a| a != "--hidden" && a != "--control"));
        if !self.panel.stage.is_visible {
            command.arg("--hidden");
        }
        let _ = command.exec();
    }
}
