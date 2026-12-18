//! The control center: a window with every setting.

use crate::card::{CardView, Face};
use crate::gfx::{Canvas, Color, Font, Picture, Rect, TextStyle, fade, text};
use crate::glass::{Look, Panes, draw_switch};
use crate::install::{VERSION, WEBSITE};
use crate::settings::*;
use crate::spot::{Hit, Spot, State};
use crate::spring::Spring;
use crate::stage::Stage;
use crate::update::{self, Line, Release};
use crate::win;
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Overview,
    PopupPlace,
    StackPlace,
    Look,
    Animation,
    Popups,
    Sound,
    Calls,
    Quiet,
    Apps,
    Rules,
    History,
    Widget,
    Updates,
}

/// Name, icon and the color behind it.
pub const PAGES: [(Page, &str, char, Color); 14] = [
    (Page::Overview, "Overview", '\u{E80F}', 0xFF0A78E6),
    (Page::PopupPlace, "Pop-up position", '\u{E7F4}', 0xFF5856D6),
    (Page::StackPlace, "Stack position", '\u{E81E}', 0xFF8F6A3E),
    (Page::Look, "Glass and look", '\u{E790}', 0xFFB04BD0),
    (Page::Animation, "Animation", '\u{E768}', 0xFFD9377E),
    (Page::Popups, "Pop-ups", '\u{E8BD}', 0xFFD93A32),
    (Page::Sound, "Sound", '\u{E767}', 0xFFC85A00),
    (Page::Calls, "Calls", '\u{E717}', 0xFF248A3D),
    (Page::Quiet, "Quiet time", '\u{E708}', 0xFF4B49B8),
    (Page::Apps, "Apps", '\u{E71D}', 0xFF23813C),
    (Page::Rules, "Rules", '\u{E71C}', 0xFF0E7C86),
    (Page::History, "History", '\u{E81C}', 0xFF6D6D72),
    (Page::Widget, "Widget and system", '\u{E713}', 0xFF6D6D72),
    (Page::Updates, "Updates", '\u{E895}', 0xFF2F7D4F),
];

pub enum Value {
    Number(f64),
    Text(String),
}

impl Value {
    pub fn number(&self) -> f64 {
        if let Value::Number(n) = self { *n } else { 0.0 }
    }
}

pub type Change = Rc<dyn Fn(&mut Settings, &Value)>;

/// What a button does, when it's more than changing a setting.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Preview,
    PreviewMany,
    Pair,
    StartWithWindows,
    ShowWidget,
    TryKnownSound,
    SampleCall,
    OpenApp(String),
    CloseApp,
    /// The stack goes back to where it was dragged.
    PutStackBack,
    AddRule,
    RemoveRule(usize),
    CopyHistory(usize),
    ClearHistory,
    OpenUpdates,
    CheckUpdates,
    InstallUpdate,
    OpenWebsite,
    OpenStore,
    Reset,
    Quit,
}

pub enum Kind {
    Heading,
    Note,
    Switch(bool),
    Slider { value: f64, min: f64, max: f64, step: f64, shown: String },
    /// A few choices next to each other.
    Choice { options: Vec<String>, selected: usize },
    /// Many choices in a menu.
    Menu { options: Vec<String>, selected: usize },
    /// None is selected when it's somewhere else.
    Places(Option<usize>),
    Colors(Color),
    Days(u32),
    /// What it says, and how many letters fit.
    Field(String, usize),
    Buttons(Vec<(String, Act)>),
    /// Opens something. The text is shown before the arrow.
    Link(String, Act),
    Sample,
    Status(Color),
    /// How far something is, from 0 to 1.
    Progress(f64),
}

pub struct Row {
    pub label: String,
    pub note: String,
    pub kind: Kind,
    pub change: Option<Change>,
    pub icon: Option<Rc<Picture>>,
    /// Shows a pop-up after changing it, so the effect can be seen.
    pub previews: bool,
    rect: Rect,
    parts: Vec<Rect>,
}

impl Row {
    fn new(label: impl Into<String>, kind: Kind) -> Self {
        Self { label: label.into(), note: String::new(), kind, change: None, icon: None, previews: false, rect: Rect::default(), parts: vec![] }
    }

    fn note(self, note: impl Into<String>) -> Self {
        Self { note: note.into(), ..self }
    }

    fn previews(self) -> Self {
        Self { previews: true, ..self }
    }

    fn changes(self, change: impl Fn(&mut Settings, &Value) + 'static) -> Self {
        Self { change: Some(Rc::new(change)), ..self }
    }

    /// For text fields: changes with every letter.
    fn types(self, change: impl Fn(&mut Settings, String) + 'static) -> Self {
        self.changes(move |s, v| {
            if let Value::Text(content) = v {
                change(s, content.clone())
            }
        })
    }
}

fn heading(label: &str) -> Row {
    Row::new(label, Kind::Heading)
}

fn note(content: &str) -> Row {
    Row::new(content, Kind::Note)
}

fn switch(label: &str, on: bool, change: impl Fn(&mut Settings, bool) + 'static) -> Row {
    Row::new(label, Kind::Switch(on)).changes(move |s, v| change(s, v.number() != 0.0))
}

fn slider(label: &str, value: f64, (min, max, step): (f64, f64, f64), shown: String, change: impl Fn(&mut Settings, f64) + 'static) -> Row {
    Row::new(label, Kind::Slider { value, min, max, step, shown }).changes(move |s, v| change(s, v.number()))
}

fn labels(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|l| l.to_string()).collect()
}

fn choice(label: &str, options: &[&str], selected: usize, change: impl Fn(&mut Settings, usize) + 'static) -> Row {
    Row::new(label, Kind::Choice { options: labels(options), selected }).changes(move |s, v| change(s, v.number() as usize))
}

fn menu(label: &str, options: Vec<String>, selected: usize, change: impl Fn(&mut Settings, usize) + 'static) -> Row {
    Row::new(label, Kind::Menu { options, selected }).changes(move |s, v| change(s, v.number() as usize))
}

fn field(label: &str, content: &str, example: &str, change: impl Fn(&mut Settings, String) + 'static) -> Row {
    Row::new(label, Kind::Field(content.into(), 500)).note(format!("Separate them with commas, such as: {example}")).types(change)
}

/// What the phone is called here. It can only have a name once it has connected.
fn phone_name(s: &Settings) -> Option<Row> {
    let row = Row::new("Name", Kind::Field(s.phone_name().into(), PHONE_NAME_LENGTH));
    (!s.phone.is_empty()).then(|| row.note(format!("Leave it empty for its own name, {}.", s.phone)).types(|s, name| s.rename_phone(&name)))
}

fn old_phone_app(color: Color) -> Row {
    Row::new("The phone app is too old for calls", Kind::Status(color)).note(format!("Install XNOTIX {CALLS_NEED} or newer on your phone too."))
}

fn buttons(list: &[(&str, Act)]) -> Row {
    Row::new("", Kind::Buttons(list.iter().map(|(label, act)| (label.to_string(), act.clone())).collect()))
}

pub struct HistoryEntry {
    pub time: i64,
    pub app: String,
    pub title: String,
    pub text: String,
}

/// What the pages need to know besides the settings.
pub struct Facts<'a> {
    pub status: String,
    pub status_color: Color,
    pub is_quiet: bool,
    pub starts_with_windows: bool,
    pub can_start_with_windows: bool,
    pub is_switched_off_in_windows: bool,
    pub screens: usize,
    /// Pop-ups and the stack are in the same place.
    pub overlap: bool,
    pub icons: HashMap<String, Rc<Picture>>,
    pub history: &'a [HistoryEntry],
    pub memory: String,
    pub update: update::State,
    pub update_color: Color,
    /// The newer version that the website has.
    pub newest: Option<&'a Release>,
    /// The color for a warning, if the app on the phone is too old to tell the PC about calls.
    pub old_phone_app: Option<Color>,
    /// This is the installed widget, so it can be replaced.
    pub can_install: bool,
    /// The Microsoft Store installed it, and looks after its updates.
    pub is_from_store: bool,
}

/// The first phone app that says which version it is, and that finds the calls of every phone app.
pub const CALLS_NEED: &str = "1.2.4";
const OVERLAP: &str = "Both are in the same place now, so pop-ups cover the stack. Move one of them.";
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const COLORS: [(Color, &str); 10] = [
    (0x0A84FF, "Blue"), (0x5E5CE6, "Indigo"), (0xBF5AF2, "Purple"), (0xFF375F, "Pink"), (0xFF453A, "Red"),
    (0xFF9F0A, "Orange"), (0xFFD60A, "Yellow"), (0x30D158, "Green"), (0x40C8E0, "Teal"), (0x8E8E93, "Gray"),
];

fn percent(value: f64) -> String {
    format!("{value:.0}%")
}

fn pixels(value: f64) -> String {
    format!("{value:.0} px")
}

/// The settings on a page. `app` is the one that's open on the Apps page.
const STACK_FROM: [u32; 6] = [2, 3, 4, 5, 10, 0];

pub fn rows(page: Page, app: Option<&str>, s: &Settings, facts: &Facts) -> Vec<Row> {
    match page {
        Page::Overview => {
            let mut rows = vec![
                Row::new(facts.status.clone(), Kind::Status(facts.status_color)).note(match (facts.is_quiet, s.popups) {
                    (true, _) => "Quiet time is on, so nothing pops up.",
                    (_, false) => "Pop-ups are turned off.",
                    _ => "New notifications pop up on this PC.",
                }),
                switch("Pop-ups", s.popups, |s, on| s.popups = on),
                switch("Do not disturb", s.do_not_disturb, |s, on| s.do_not_disturb = on).note("Nothing pops up until you turn this off."),
                switch("Sound", s.sound, |s, on| s.sound = on),
                heading("Try it"),
                buttons(&[("Show a test pop-up", Act::Preview), ("Show three", Act::PreviewMany)]),
                heading("Phone"),
            ];
            if let Some(newest) = facts.newest {
                let link = Kind::Link(String::new(), Act::OpenUpdates);
                rows.insert(1, Row::new(format!("XNOTIX {} is here", newest.version), link).note("Click to see what's new."));
            }
            rows.extend(phone_name(s));
            rows.extend(facts.old_phone_app.map(old_phone_app));
            rows.push(buttons(&[("Pair a phone", Act::Pair), ("Show the widget", Act::ShowWidget)]));
            if facts.is_from_store {
                rows.push(buttons(&[("Get the app for your phone", Act::OpenWebsite)])); // The setup program brings it along.
            }
            rows.push(note(&facts.memory));
            rows
        }
        Page::PopupPlace => {
            let screens: Vec<String> = Screen::LABELS.iter().take(1 + facts.screens.max(1)).map(|l| l.to_string()).collect();
            let mut rows = vec![
                note(if facts.overlap { OVERLAP } else { "This only moves the pop-ups. The stack has its own page." }),
                heading("Where pop-ups appear"),
                Row::new("Place on the screen", Kind::Places(Some(s.place.index()))).changes(|s, v| s.place = Place::from_index(v.number() as usize)).previews(),
                menu("Screen", screens, s.screen.index(), |s, i| s.screen = Screen::from_index(i)).previews(),
            ];
            if crate::popups::has_side(s.place) {
                rows.push(slider("Distance from the side", s.edge_x, (0.0, 400.0, 4.0), pixels(s.edge_x), |s, v| s.edge_x = v).previews());
            }
            if s.place.index() / 3 != 1 {
                let label = if s.place.index() / 3 == 0 { "Distance from the top" } else { "Distance from the bottom" };
                rows.push(slider(label, s.edge_y, (0.0, 400.0, 4.0), pixels(s.edge_y), |s, v| s.edge_y = v).previews());
            }
            rows.push(heading("Size"));
            rows.push(slider("Width of the pop-ups", s.popup_width, (300.0, 520.0, 4.0), pixels(s.popup_width), |s, v| s.popup_width = v).previews());
            rows
        }
        Page::StackPlace => {
            let place = s.panel_place.fixed();
            let how = match (place, s.lock_position) {
                (None, _) => "It's where you dragged it. Choose a place to move it there.",
                (_, true) => "To drag it somewhere else, unlock it first.",
                _ => "To put it anywhere else, drag a card up or down.",
            };
            let mut rows = vec![
                note(if facts.overlap { OVERLAP } else { "This only moves the stack. The pop-ups have their own page." }),
                heading("Where the stack is"),
                Row::new("Place on the screen", Kind::Places(place.map(Place::index))).note(how).changes(|s, v| s.panel_place = PanelPlace::at(v.number() as usize)),
            ];
            if let Some(place) = place {
                if crate::popups::has_side(place) {
                    rows.push(slider("Distance from the side", s.panel_edge_x, (0.0, 400.0, 4.0), pixels(s.panel_edge_x), |s, v| s.panel_edge_x = v));
                }
                if place.index() / 3 != 1 {
                    let label = if place.index() / 3 == 0 { "Distance from the top" } else { "Distance from the bottom" };
                    rows.push(slider(label, s.panel_edge_y, (0.0, 400.0, 4.0), pixels(s.panel_edge_y), |s, v| s.panel_edge_y = v));
                }
                if s.left.is_some() {
                    rows.push(buttons(&[("Back to where I dragged it", Act::PutStackBack)]));
                }
            }
            rows.extend([
                switch("Lock position", s.lock_position, |s, on| s.lock_position = on).note("Dragging a card doesn't move the stack."),
                switch("Keep on top of other windows", s.keep_on_top, |s, on| s.keep_on_top = on).note("New notifications show there then, without a pop-up."),
                heading("Size"),
                slider("Width of the stack", s.width, (300.0, 520.0, 4.0), pixels(s.width), |s, v| s.width = v),
            ]);
            rows
        }
        Page::Look => {
            let mut rows = vec![
                Row::new("", Kind::Sample),
                heading("Glass"),
                choice("Style", Glass::LABELS, s.glass.index(), |s, i| s.glass = Glass::from_index(i)),
            ];
            if s.glass == Glass::Tinted {
                rows.push(Row::new("Color", Kind::Colors(s.tint)).changes(|s, v| s.tint = COLORS[(v.number() as usize).min(COLORS.len() - 1)].0));
                rows.push(slider("Strength of the color", s.tint_strength, (5.0, 80.0, 1.0), percent(s.tint_strength), |s, v| s.tint_strength = v));
            }
            if s.glass != Glass::Solid {
                rows.push(slider("Blur", s.blur, (0.0, 100.0, 1.0), percent(s.blur), |s, v| s.blur = v));
                rows.push(
                    slider("How solid it is", s.opacity, (35.0, 100.0, 1.0), percent(s.opacity), |s, v| s.opacity = v)
                        .note("Below 100%, windows behind the cards shine through. Text can get harder to read."),
                );
            }
            rows.extend([
                heading("Cards"),
                choice("Light or dark", Theme::LABELS, s.theme.index(), |s, i| s.theme = Theme::from_index(i)),
                slider("Round corners", s.radius, (4.0, 34.0, 1.0), pixels(s.radius), |s, v| s.radius = v),
                slider("Text size", s.text_size, (85.0, 150.0, 5.0), percent(s.text_size), |s, v| s.text_size = v),
                slider("Lines of text", s.text_lines as f64, (1.0, 12.0, 1.0), format!("{}", s.text_lines), |s, v| s.text_lines = v as u32)
                    .note("Click a card to read the whole text."),
                switch("Color emoji", s.color_emoji, |s, on| s.color_emoji = on),
                switch("App icons and photos", s.pictures, |s, on| s.pictures = on),
                switch("Shadow", s.shadow, |s, on| s.shadow = on),
            ]);
            rows
        }
        Page::Animation => {
            let mut rows = vec![
                heading("How pop-ups arrive"),
                choice("Style", Animation::LABELS, s.animation.index(), |s, i| s.animation = Animation::from_index(i)).previews(),
            ];
            if crate::popups::uses_edge(s.animation) {
                rows.push(choice("Come from", From::LABELS, s.from.index(), |s, i| s.from = From::from_index(i)).previews());
            }
            rows.extend([
                heading("How everything moves"),
                slider("Speed", s.speed * 100.0, (40.0, 250.0, 10.0), percent(s.speed * 100.0), |s, v| s.speed = v / 100.0).previews(),
                slider("Bounce", s.bounce * 100.0, (0.0, 100.0, 5.0), percent(s.bounce * 100.0), |s, v| s.bounce = v / 100.0).previews(),
                buttons(&[("Play it again", Act::Preview), ("Show three", Act::PreviewMany)]),
            ]);
            if !win::animations_are_on() {
                rows.push(note("Animation effects are turned off in Windows, so nothing moves. You can turn them on in Windows Settings > Accessibility > Visual effects."));
            }
            rows
        }
        Page::Popups => vec![
            switch("Show pop-ups", s.popups, |s, on| s.popups = on),
            heading("Time"),
            slider(
                "Stay for",
                if s.seconds == 0.0 { 31.0 } else { s.seconds },
                (2.0, 31.0, 1.0),
                if s.seconds == 0.0 { "until closed".into() } else { format!("{:.0} seconds", s.seconds) },
                |s, v| s.seconds = if v > 30.0 { 0.0 } else { v },
            ),
            switch("Wait while I point at one", s.pause_on_hover, |s, on| s.pause_on_hover = on),
            slider("Most at the same time", s.most as f64, (1.0, 6.0, 1.0), format!("{}", s.most), |s, v| s.most = v as u32),
            choice("Newest", &["First", "Last"], !s.newest_first as usize, |s, i| s.newest_first = i == 0),
            heading("Content"),
            menu("Show", labels(Preview::LABELS), s.preview.index(), |s, i| s.preview = Preview::from_index(i)).note("Useful when others can see your screen.").previews(),
            switch("Button to copy one-time codes", s.copy_codes, |s, on| s.copy_codes = on).note("For messages such as \"Your code is 123456\"."),
            heading("What happens"),
            menu("Click", labels(ClickAction::LABELS), s.click.index(), |s, i| s.click = ClickAction::from_index(i)),
            menu("Swipe away", labels(SwipeAction::LABELS), s.swipe.index(), |s, i| s.swipe = SwipeAction::from_index(i)),
            switch("Show over full-screen apps and games", s.over_full_screen, |s, on| s.over_full_screen = on),
        ],
        Page::Sound => {
            let sounds = win::sounds();
            let selected = sounds.iter().position(|n| *n == s.sound_file).unwrap_or(0);
            let names = sounds.iter().map(|n| n.trim_end_matches(".wav").trim_start_matches("Windows ").to_owned()).collect();
            let mut pick = menu("Sound", names, selected, move |s, i| {
                if let Some(name) = win::sounds().get(i) {
                    s.sound_file = name.clone();
                }
            });
            pick.note = "The sounds that come with Windows.".into();
            vec![
                switch("Play a sound with pop-ups", s.sound, |s, on| s.sound = on),
                heading("Sound"),
                pick,
                buttons(&[("Play", Act::TryKnownSound)]),
                heading("Many messages at once"),
                slider(
                    "Wait before the next sound",
                    s.sound_pause,
                    (0.0, 120.0, 5.0),
                    if s.sound_pause == 0.0 { "don't wait".into() } else { format!("{:.0} seconds", s.sound_pause) },
                    |s, v| s.sound_pause = v,
                )
                .note("So a busy group chat makes one sound instead of ten."),
            ]
        }
        Page::Calls => {
            let mut rows = vec![
                switch("Show calls while they ring", s.calls, |s, on| s.calls = on)
                    .note("With buttons to decline the call or to silence the phone. To answer and talk, pick up the phone."),
                buttons(&[("Show an example", Act::SampleCall)]),
            ];
            if let Some(color) = facts.old_phone_app {
                rows.insert(0, old_phone_app(color));
            }
            if s.calls {
                rows.extend([heading("Ringtone"), switch("Ring on this PC too", s.ring, |s, on| s.ring = on)]);
                if s.ring {
                    let sounds = win::ringtones();
                    let selected = sounds.iter().position(|n| *n == s.ring_file).unwrap_or(0);
                    let names = sounds.iter().map(|n| n.trim_end_matches(".wav").replace("Ring0", "Ring 0").replace("Ring1", "Ring 1").replace("Alarm", "Alarm ")).collect();
                    let mut pick = menu("Sound", names, selected, move |s, i| {
                        if let Some(name) = win::ringtones().get(i) {
                            s.ring_file = name.clone();
                        }
                    });
                    pick.note = "The ringtones that come with Windows.".into();
                    rows.push(pick);
                }
                rows.extend([
                    heading("Quiet time"),
                    switch("Show calls then too", s.quiet_calls, |s, on| s.quiet_calls = on)
                        .note("Calls from the people on the Quiet time page always come through."),
                ]);
            }
            rows
        }
        Page::Quiet => {
            let times: Vec<String> = (0..48).map(|i| win::time_of_day(i * 30)).collect();
            let mut rows = vec![
                switch("Do not disturb now", s.do_not_disturb, |s, on| s.do_not_disturb = on),
                switch("Every day at set times", s.quiet_hours, |s, on| s.quiet_hours = on),
            ];
            if s.quiet_hours {
                rows.push(menu("From", times.clone(), (s.quiet_from / 30) as usize, |s, i| s.quiet_from = i as u32 * 30));
                rows.push(menu("To", times, (s.quiet_to / 30) as usize, |s, i| s.quiet_to = i as u32 * 30));
                rows.push(Row::new("Starts on", Kind::Days(s.quiet_days)).changes(|s, v| s.quiet_days ^= 1 << v.number() as u32));
            }
            rows.extend([
                heading("Who and what may still pop up"),
                field("People", &s.allowed_people, "Mum, Sam", |s, t| s.allowed_people = t),
                field("Words", &s.allowed_words, "urgent, call me", |s, t| s.allowed_words = t),
                note("You can also allow a whole app: open it on the Apps page and turn on Important."),
                heading("Afterwards"),
                switch("Tell me how many I missed", s.quiet_summary, |s, on| s.quiet_summary = on),
            ]);
            rows
        }
        Page::Apps => match app {
            None => {
                let mut rows = vec![note("Each app that has sent a notification is listed here. Click one to change it.")];
                let mut apps: Vec<_> = s.apps.iter().collect();
                apps.sort_by_key(|(_, a)| a.name.to_lowercase());
                if apps.is_empty() {
                    rows.push(note("No apps yet. They appear once your phone is connected."));
                }
                for (pkg, a) in apps {
                    let state = match a {
                        _ if a.hidden => "Hidden",
                        _ if a.important => "Important",
                        _ if !a.popups => "No pop-ups",
                        _ if !a.sound || a.hide_text => "Changed",
                        _ => "",
                    };
                    let mut row = Row::new(a.name.clone(), Kind::Link(state.into(), Act::OpenApp(pkg.clone())));
                    row.icon = facts.icons.get(pkg).cloned();
                    rows.push(row);
                }
                rows
            }
            Some(pkg) => {
                let a = s.app(pkg);
                let change = |change: fn(&mut AppSettings, bool)| {
                    let pkg = pkg.to_owned();
                    move |s: &mut Settings, on: bool| change(s.apps.entry(pkg.clone()).or_default(), on)
                };
                vec![
                    buttons(&[("Back to all apps", Act::CloseApp)]),
                    heading(&a.name),
                    switch("Pop-ups", a.popups, change(|a, on| a.popups = on)),
                    switch("Sound", a.sound, change(|a, on| a.sound = on)),
                    switch("Hide the text in pop-ups", a.hide_text, change(|a, on| a.hide_text = on)),
                    switch("Important", a.important, change(|a, on| a.important = on)).note("Pops up even in quiet time."),
                    switch("Leave out of the widget", a.hidden, change(|a, on| a.hidden = on)).note("Its notifications stay on your phone."),
                ]
            }
        },
        Page::Rules => {
            let mut rows = vec![note("Rules do something special with notifications from an app, or with certain words in them.")];
            let mut apps: Vec<(String, String)> = s.apps.iter().map(|(pkg, a)| (pkg.clone(), a.name.clone())).collect();
            apps.sort_by_key(|(_, name)| name.to_lowercase());
            apps.insert(0, (String::new(), "Any app".into()));
            for (i, rule) in s.rules.iter().enumerate() {
                let packages: Vec<String> = apps.iter().map(|(pkg, _)| pkg.clone()).collect();
                let selected = packages.iter().position(|p| *p == rule.app).unwrap_or(0);
                rows.push(heading(&format!("Rule {}", i + 1)));
                rows.push(menu("When it's from", apps.iter().map(|(_, name)| name.clone()).collect(), selected, move |s, n| {
                    if let (Some(rule), Some(pkg)) = (s.rules.get_mut(i), packages.get(n)) {
                        rule.app = pkg.clone();
                    }
                }));
                rows.push(field("And says", &rule.words, "sale, discount", move |s, t| {
                    if let Some(rule) = s.rules.get_mut(i) {
                        rule.words = t;
                    }
                }));
                rows.push(menu("Then", labels(RuleAction::LABELS), rule.action.index(), move |s, n| {
                    if let Some(rule) = s.rules.get_mut(i) {
                        rule.action = RuleAction::from_index(n);
                    }
                }));
                if rule.action == RuleAction::Clear {
                    rows.push(note("Clears new matching notifications on your phone, once you leave this page. That can't be undone, so test the words with \"No pop-up\" first."));
                }
                rows.push(buttons(&[("Remove this rule", Act::RemoveRule(i))]));
            }
            rows.push(heading(""));
            rows.push(buttons(&[("Add a rule", Act::AddRule)]));
            rows
        }
        Page::History => {
            let mut rows = vec![
                switch("Remember what arrived", s.history, |s, on| s.history = on)
                    .note("The last 200 notifications, until you quit. They're never saved on this PC."),
            ];
            if !facts.history.is_empty() {
                rows.push(heading("Newest first. Click one to copy it."));
                let now = win::now();
                for (i, entry) in facts.history.iter().enumerate().rev().take(100) {
                    let title = if entry.title.is_empty() { &entry.app } else { &entry.title };
                    rows.push(
                        Row::new(title.clone(), Kind::Link(win::relative_time(entry.time, now), Act::CopyHistory(i)))
                            .note(format!("{}: {}", entry.app, entry.text.replace('\n', " "))),
                    );
                }
                rows.push(heading(""));
                rows.push(buttons(&[("Forget all of it", Act::ClearHistory)]));
            }
            rows
        }
        Page::Widget => {
            let mut start = Row::new("Start with Windows", Kind::Switch(facts.starts_with_windows)).note("The widget comes back the way you left it, showing or hidden.");
            if !facts.can_start_with_windows {
                start.note = "Not available in a test copy.".into();
            } else if facts.is_switched_off_in_windows {
                start.note = "You switched this off in Windows' settings. Click to open them.".into();
            }
            vec![
                heading("The widget"),
                menu(
                    "Put everything in one stack",
                    STACK_FROM.iter().map(|n| if *n == 0 { "Never".into() } else { format!("From {n} notifications") }).collect(),
                    STACK_FROM.iter().position(|n| *n == s.stack_from).unwrap_or(1),
                    |s, i| s.stack_from = STACK_FROM[i],
                )
                .note("Click the stack to open it. The buttons for clearing and settings show then too."),
                choice("Stacks inside", Grouping::LABELS, s.grouping.index(), |s, i| s.grouping = Grouping::from_index(i)),
                switch("Show ongoing ones", s.show_ongoing, |s, on| s.show_ongoing = on).note("Such as music, downloads and calls."),
                heading("Windows"),
                start,
                menu("Key to show or hide the widget", labels(Hotkey::LABELS), s.hotkey.index(), |s, i| s.hotkey = Hotkey::from_index(i)),
                heading("Start over"),
                buttons(&[("Reset all settings", Act::Reset), ("Quit XNOTIX", Act::Quit)]),
                note("Resetting keeps your phone paired, and its name."),
            ]
        }
        Page::Updates if facts.is_from_store => vec![
            Row::new(format!("You have XNOTIX {VERSION}"), Kind::Status(facts.update_color)).note("The Microsoft Store brings new versions by itself."),
            buttons(&[("Open the Store", Act::OpenStore), ("Open the website", Act::OpenWebsite)]),
        ],
        Page::Updates => {
            let status = |label: String, note: String| Row::new(label, Kind::Status(facts.update_color)).note(note);
            let checked = match s.update_checked {
                0 => "Nobody has looked for a newer one yet.".to_owned(),
                time => format!("Last checked: {}", win::relative_time(time, win::now())),
            };
            let ask = buttons(&[("Check now", Act::CheckUpdates), ("Open the website", Act::OpenWebsite)]);
            let mut rows = match (facts.update, facts.newest) {
                (update::State::Checking, _) => vec![status("Looking for a new version…".into(), format!("Asking {WEBSITE}."))],
                (update::State::Loading(part), Some(newest)) => {
                    vec![Row::new(format!("Getting XNOTIX {}", newest.version), Kind::Progress(part)).note(format!("{:.0}% of {}", part * 100.0, newest.megabytes()))]
                }
                (update::State::Starting, _) => vec![status("Starting the update…".into(), "The widget closes for a moment and comes back.".into())],
                (update::State::Failed(problem), _) => {
                    let again = if facts.newest.is_some() && facts.can_install { Act::InstallUpdate } else { Act::CheckUpdates };
                    vec![
                        status("That didn't work".into(), format!("You still have version {VERSION}.")),
                        buttons(&[("Try again", again), ("Open the website", Act::OpenWebsite)]),
                        note(problem.text()),
                    ]
                }
                (_, Some(newest)) => {
                    let what = status(format!("XNOTIX {} is here", newest.version), format!("You have {VERSION}. The new one is {}.", newest.megabytes()));
                    if facts.can_install {
                        vec![what, buttons(&[("Install it", Act::InstallUpdate), ("Open the website", Act::OpenWebsite)])]
                    } else {
                        vec![what, buttons(&[("Open the website", Act::OpenWebsite)]), note("This copy isn't the installed one, so it can't replace itself.")]
                    }
                }
                (update::State::Newest, None) => vec![status("You have the newest version".into(), format!("XNOTIX {VERSION}. {checked}")), ask],
                _ => vec![status(format!("You have XNOTIX {VERSION}"), checked), ask],
            };
            if let Some(newest) = facts.newest {
                const TITLE: &str = "What's new";
                let lines = update::lines(&newest.notes);
                if !lines.is_empty() {
                    rows.push(heading(TITLE));
                }
                rows.extend(lines.iter().filter(|l| !matches!(l, Line::Heading(text) if text == TITLE)).map(|line| match line {
                    Line::Heading(text) => heading(text),
                    Line::Text(text) => note(text),
                }));
            }
            rows.extend([
                heading("By itself"),
                switch("Look for updates once a day", s.check_updates == Some(true), |s, on| s.check_updates = Some(on))
                    .note(format!("Asks {WEBSITE}. It sends only the version you have. You always decide whether to install something.")),
                note("XNOTIX only opens new versions that carry the signature of its makers."),
            ]);
            rows
        }
    }
}

struct Edit {
    window: HWND,
    row: usize,
}

pub struct Control {
    pub stage: Stage,
    pub page: Page,
    pub app: Option<String>,
    pub rows: Vec<Row>,
    /// The slider that's being dragged.
    pub sliding: Option<usize>,
    /// Reset and Quit ask once more.
    pub asking: Option<(usize, usize)>,
    /// There's a newer version, so that page gets a dot.
    pub has_update: bool,
    scroll: Spring,
    height: f32,
    edits: Vec<Edit>,
    font: HFONT,
    field_color: HBRUSH,
    switches: HashMap<String, Spring>,
}

const SIDEBAR: f32 = 212.0;
const PAD: f32 = 24.0;
const NAV: f32 = 36.0;
const NAV_TOP: f32 = 18.0;

impl Control {
    pub fn new(window: HWND, page: Page) -> Self {
        let mut stage = Stage::new(window, "XNOTIX control center");
        stage.is_visible = true;
        Self {
            stage,
            page,
            app: None,
            rows: vec![],
            sliding: None,
            asking: None,
            has_update: false,
            scroll: Spring::new(0.0).calm().response(0.25),
            height: 0.0,
            edits: vec![],
            font: HFONT::default(),
            field_color: HBRUSH::default(),
            switches: HashMap::new(),
        }
    }

    pub fn open(&mut self, page: Page, app: Option<String>) {
        (self.page, self.app, self.asking, self.sliding) = (page, app, None, None);
        self.scroll.jump(0.0);
        self.switches.clear();
        self.drop_edits();
    }

    /// Takes over the rows. Text fields stay, because the user may be typing in one.
    pub fn set_rows(&mut self, rows: Vec<Row>) {
        let fields = |rows: &[Row]| rows.iter().enumerate().filter(|(_, r)| matches!(r.kind, Kind::Field(..))).map(|(i, _)| i).collect::<Vec<_>>();
        if fields(&rows) != fields(&self.rows) {
            self.drop_edits();
        }
        self.rows = rows;
        self.arrange();
    }

    fn content(&self) -> Rect {
        let width = (self.stage.width() - SIDEBAR - 2.0 * PAD).clamp(300.0, 620.0);
        Rect::new(SIDEBAR + PAD, 0.0, width, self.stage.height())
    }

    /// Works out where everything is, at the top of the page.
    pub fn arrange(&mut self) {
        let content = self.content();
        let (x, width) = (content.x, content.w);
        let mut y = 70.0;
        let mut was_heading = true;
        for row in &mut self.rows {
            let inner = (x + 16.0, width - 32.0);
            let note_height = |width: f32| if row.note.is_empty() { 0.0 } else { text(&row.note, TextStyle::many(Font::Normal, 12.0, 2), width).h + 2.0 };
            row.parts.clear();
            match &row.kind {
                Kind::Heading => {
                    y += if was_heading { 0.0 } else { 18.0 };
                    let height = if row.label.is_empty() { 0.0 } else { 26.0 };
                    row.rect = Rect::new(x, y, width, height);
                    y += height;
                }
                Kind::Note => {
                    let height = text(&row.label, TextStyle::many(Font::Normal, 12.5, 0), width - 8.0).h;
                    row.rect = Rect::new(x + 4.0, y + 8.0, width - 8.0, height);
                    y += height + 16.0;
                }
                Kind::Sample => {
                    row.rect = Rect::new(x, y, width, 190.0);
                    y += 200.0;
                }
                kind => {
                    // Wide controls go below their label.
                    let is_wide = match kind {
                        Kind::Choice { options, .. } => {
                            let widest = options.iter().map(|o| text(o, TextStyle::one(Font::Bold, 12.5), 300.0).w).fold(0.0, f32::max);
                            width < 420.0 || widest + 18.0 > 290.0 / options.len() as f32
                        }
                        Kind::Places(_) | Kind::Colors(_) | Kind::Days(_) => true,
                        _ => false,
                    };
                    let reserved = match kind {
                        Kind::Switch(_) => 60.0,
                        Kind::Slider { .. } | Kind::Menu { .. } | Kind::Field(..) => 250.0,
                        Kind::Choice { .. } if !is_wide => 300.0,
                        Kind::Link(..) => 110.0,
                        _ => 0.0,
                    };
                    let notes = if matches!(kind, Kind::Link(..)) && !row.note.is_empty() { 17.0 } else { note_height(inner.1 - reserved) };
                    let has_label = !row.label.is_empty();
                    let top = if has_label { (46.0f32).max(26.0 + notes + if notes > 0.0 { 12.0 } else { 0.0 }) } else { 8.0 };
                    let middle = |height: f32| y + (top - height) / 2.0;
                    let right = inner.0 + inner.1;
                    let mut height = top;
                    match kind {
                        Kind::Switch(_) => row.parts.push(Rect::new(right - 46.0, middle(26.0), 46.0, 26.0)),
                        Kind::Slider { .. } => row.parts.push(Rect::new(right - 236.0, middle(28.0), 150.0, 28.0)),
                        Kind::Menu { .. } => row.parts.push(Rect::new(right - 236.0, middle(30.0), 236.0, 30.0)),
                        Kind::Field(..) => row.parts.push(Rect::new(right - 236.0, middle(30.0), 236.0, 30.0)),
                        Kind::Link(..) => row.parts.push(Rect::new(x, y, width, top)),
                        Kind::Choice { options, .. } => {
                            let (left, all, top) = if is_wide { (inner.0, inner.1, y + top - 4.0) } else { (right - 290.0, 290.0, middle(32.0)) };
                            let part = all / options.len() as f32;
                            row.parts.extend((0..options.len()).map(|i| Rect::new(left + part * i as f32, top, part, 32.0)));
                            if is_wide {
                                height += 42.0;
                            }
                        }
                        Kind::Places(_) => {
                            let (w, h) = (264.0, 150.0);
                            let left = inner.0 + (inner.1 - w) / 2.0;
                            row.parts.extend((0..9).map(|i| {
                                let (column, line) = ((i % 3) as f32, (i / 3) as f32);
                                Rect::new(left + column * w / 3.0, y + top + line * h / 3.0, w / 3.0, h / 3.0)
                            }));
                            height += h + 18.0;
                        }
                        Kind::Colors(_) => {
                            row.parts.extend((0..COLORS.len()).map(|i| Rect::new(inner.0 + i as f32 * 38.0, y + top - 4.0, 30.0, 30.0)));
                            height += 40.0;
                        }
                        Kind::Days(_) => {
                            let part = (inner.1 + 6.0) / 7.0;
                            row.parts.extend((0..7).map(|i| Rect::new(inner.0 + i as f32 * part, y + top - 4.0, part - 6.0, 32.0)));
                            height += 42.0;
                        }
                        Kind::Buttons(list) => {
                            let mut left = inner.0;
                            for (label, _) in list {
                                let w = text(label, TextStyle::one(Font::Bold, 13.0), 300.0).w.max(text("Click again to confirm", TextStyle::one(Font::Bold, 13.0), 300.0).w * is_risky(label)) + 28.0;
                                row.parts.push(Rect::new(left, y + 8.0, w, 32.0));
                                left += w + 8.0;
                            }
                            height = 48.0;
                        }
                        Kind::Status(_) => height = 64.0,
                        Kind::Progress(_) => height = 74.0,
                        _ => {}
                    }
                    row.rect = Rect::new(x, y, width, height);
                    y += height;
                }
            }
            was_heading = matches!(row.kind, Kind::Heading);
        }
        self.height = y + 30.0;
        let limit = self.scroll_limit();
        if self.scroll.target > limit {
            self.scroll.jump(limit);
        }
        self.stage.is_dirty = true;
    }

    fn scroll_limit(&self) -> f64 {
        (self.height - self.stage.height()).max(0.0) as f64
    }

    pub fn scroll_by(&mut self, distance: f64) {
        self.scroll.target = (self.scroll.target + distance).clamp(0.0, self.scroll_limit());
        self.stage.is_dirty = true;
    }

    /// Scrolls so that the part with the keyboard focus is in view.
    pub fn reveal(&mut self) {
        let Some(Hit::Row(row, _)) = self.stage.focus else { return };
        let Some(rect) = self.rows.get(row).map(|r| r.rect) else { return };
        let (top, bottom) = (rect.y as f64 - 60.0, rect.bottom() as f64 + 30.0 - self.stage.height() as f64);
        self.scroll.target = self.scroll.target.min(top).max(bottom).clamp(0.0, self.scroll_limit());
    }

    pub fn is_moving(&self) -> bool {
        !self.scroll.is_resting() || self.switches.values().any(|s| !s.is_resting())
    }

    pub fn step(&mut self, seconds: f64, motion: crate::spring::Motion) {
        self.scroll.step(seconds, crate::spring::Motion { speed: 1.0, ..motion });
        for spring in self.switches.values_mut() {
            spring.step(seconds, crate::spring::Motion { speed: 1.0, bounce: 0.2, ..motion });
        }
        self.stage.is_dirty = true;
    }

    /// The slider's value for a place of the pointer.
    pub fn slide_to(&self, row: usize, x: f32) -> Option<f64> {
        let row = self.rows.get(row)?;
        let Kind::Slider { min, max, step, .. } = row.kind else { return None };
        let track = row.parts[0];
        let along = ((x - track.x - 9.0) / (track.w - 18.0)).clamp(0.0, 1.0) as f64;
        Some((min + ((max - min) * along / step).round() * step).clamp(min, max))
    }

    fn spots(&self) -> Vec<Spot> {
        let up = -self.scroll.value as f32;
        let mut spots: Vec<Spot> = PAGES
            .iter()
            .enumerate()
            .map(|(i, (page, name, ..))| {
                let name = if *page == Page::Updates && self.has_update { "Updates. There's a new version.".into() } else { name.to_string() };
                Spot { state: State::Choice(*page == self.page), ..Spot::button(Hit::Page(i), nav_rect(i), name) }
            })
            .collect();
        for (index, row) in self.rows.iter().enumerate() {
            let mut add = |part: usize, rect: Rect, name: String, state: State| {
                let rect = rect.moved(0.0, up);
                if rect.bottom() > 0.0 && rect.y < self.stage.height() {
                    spots.push(Spot { hit: Hit::Row(index, part), rect, name, state });
                }
            };
            let full = if row.note.is_empty() { row.label.clone() } else { format!("{}. {}", row.label, row.note) };
            match &row.kind {
                Kind::Heading | Kind::Note | Kind::Status(_) | Kind::Progress(_) => {
                    if !row.label.is_empty() {
                        add(0, row.rect, full, State::Text);
                    }
                }
                Kind::Sample => add(0, row.rect, "How a card looks".into(), State::Text),
                // The whole line works, not just the switch.
                Kind::Switch(on) => add(0, row.rect, full, State::Switch(*on)),
                Kind::Slider { value, min, max, step, .. } => {
                    add(0, row.parts[0].grow(4.0), full, State::Slider { value: *value, min: *min, max: *max, step: *step })
                }
                Kind::Menu { options, selected } => {
                    add(0, row.parts[0], format!("{}: {}", row.label, options.get(*selected).map_or("", |o| o)), State::Button)
                }
                Kind::Choice { options, selected } => {
                    for (i, option) in options.iter().enumerate() {
                        add(i, row.parts[i], format!("{}: {option}", row.label), State::Choice(i == *selected));
                    }
                }
                Kind::Places(selected) => {
                    for i in 0..9 {
                        add(i, row.parts[i], Place::LABELS[i].into(), State::Choice(Some(i) == *selected));
                    }
                }
                Kind::Colors(selected) => {
                    for (i, (color, name)) in COLORS.iter().enumerate() {
                        add(i, row.parts[i], (*name).into(), State::Choice(color == selected));
                    }
                }
                Kind::Days(days) => {
                    for i in 0..7 {
                        add(i, row.parts[i], DAYS[i].into(), State::Switch(days >> i & 1 != 0));
                    }
                }
                Kind::Buttons(list) => {
                    for (i, (label, _)) in list.iter().enumerate() {
                        let name = if self.asking == Some((index, i)) { "Click again to confirm".to_owned() } else { label.clone() };
                        add(i, row.parts[i], name, State::Button);
                    }
                }
                Kind::Link(value, _) => add(0, row.rect, [full.as_str(), value].join(", "), State::Button),
                // Windows' own text field speaks for itself.
                Kind::Field(..) => add(0, Rect::new(row.rect.x, row.rect.y, row.rect.w - 260.0, row.rect.h), full, State::Text),
            }
        }
        spots
    }

    pub fn draw(&mut self, look: &Look, wallpaper: Option<&Picture>) {
        let spots = self.spots();
        self.stage.set_spots(spots);
        let up = -self.scroll.value as f32;
        for row in &self.rows {
            if let Kind::Switch(on) = row.kind {
                let target = if on { 1.0 } else { 0.0 };
                self.switches.entry(row.label.clone()).or_insert_with(|| Spring::fine(target).response(0.3)).target = target;
            }
        }
        let hover = self.stage.hover.clone();
        let focus = self.stage.focus.as_ref().filter(|_| self.stage.shows_focus).and_then(|f| self.stage.spot(f)).cloned();
        let (rows, switches, page, asking, has_update) = (&self.rows, &self.switches, self.page, self.asking, self.has_update);
        let (width, height, content) = (self.stage.width(), self.stage.height(), self.content());
        let colors = look.colors;
        self.stage.draw(look, |canvas, panes| {
            canvas.fill(Rect::new(0.0, 0.0, width, height), 0.0, colors.page);
            let title = PAGES.iter().find(|(p, ..)| *p == page).map_or("", |(_, name, ..)| name);
            canvas.text(&text(title, TextStyle::one(Font::Bold, 26.0), content.w), content.x + 4.0, 22.0 + up, colors.text);

            // Settings between two headings share one rounded box.
            let mut group: Option<Rect> = None;
            let finish = |group: &mut Option<Rect>| {
                if let Some(rect) = group.take() {
                    canvas.fill(rect.moved(0.0, up), 14.0, colors.group);
                }
            };
            for row in rows {
                if matches!(row.kind, Kind::Heading | Kind::Note | Kind::Sample) {
                    finish(&mut group);
                } else {
                    group = Some(group.map_or(row.rect, |g| Rect::new(g.x, g.y, g.w, row.rect.bottom() - g.y)));
                }
            }
            finish(&mut group);

            let mut follows = false;
            for (index, row) in rows.iter().enumerate() {
                let is_line = !matches!(row.kind, Kind::Heading | Kind::Note | Kind::Sample);
                let rect = row.rect.moved(0.0, up);
                if rect.bottom() >= -20.0 && rect.y <= height + 20.0 {
                    if follows && is_line {
                        canvas.fill(Rect::new(rect.x + 16.0, rect.y, rect.w - 16.0, 1.0), 0.0, colors.line);
                    }
                    draw_row(canvas, look, panes, row, index, up, hover.as_ref(), switches, asking, wallpaper);
                }
                follows = is_line;
            }

            canvas.fill(Rect::new(0.0, 0.0, SIDEBAR, height), 0.0, if colors.is_light { 0xFFE9E9EF } else { 0xFF252527 });
            for (i, (p, name, icon, color)) in PAGES.iter().enumerate() {
                let rect = nav_rect(i);
                let is_selected = *p == page;
                if is_selected || hover == Some(Hit::Page(i)) {
                    canvas.fill(rect, 9.0, if is_selected { colors.control } else { fade(colors.control, 0.5) });
                }
                let badge = Rect::new(rect.x + 8.0, rect.y + 6.0, 24.0, 24.0);
                canvas.fill(badge, 7.0, *color);
                canvas.icon(*icon, 13.0, badge, 0xFFFFFFFF);
                let font = if is_selected { Font::Bold } else { Font::Normal };
                let label = text(name, TextStyle::one(font, 13.5), rect.w - 46.0);
                canvas.text(&label, rect.x + 41.0, rect.y + (rect.h - label.h) / 2.0, colors.text);
                if *p == Page::Updates && has_update {
                    canvas.circle(rect.right() - 16.0, rect.y + rect.h / 2.0, 4.0, colors.accent);
                }
            }
            if let Some(spot) = &focus {
                canvas.stroke(spot.rect.grow(2.0), (spot.rect.h / 2.0 + 2.0).min(12.0), 2.0, colors.accent);
            }
        });
        self.place_edits();
    }

    // Text fields

    /// The fields come back with what the rows say now.
    pub fn drop_edits(&mut self) {
        for edit in self.edits.drain(..) {
            let _ = unsafe { DestroyWindow(edit.window) };
        }
    }

    fn place_edits(&mut self) {
        let up = -self.scroll.value as f32;
        let s = self.stage.scale;
        for (index, row) in self.rows.iter().enumerate() {
            let Kind::Field(content, most) = &row.kind else { continue };
            let rect = row.parts[0].moved(0.0, up);
            let window = match self.edits.iter().find(|e| e.row == index) {
                Some(edit) => edit.window,
                None => unsafe {
                    let style = WS_CHILD | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
                    let content = win::wide(content);
                    let Ok(window) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), PCWSTR(content.as_ptr()), style, 0, 0, 10, 10, Some(self.stage.window), None, None, None) else { continue };
                    if self.font.is_invalid() {
                        self.font = CreateFontW(-(13.5 * s).round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
                    }
                    SendMessageW(window, WM_SETFONT, Some(WPARAM(self.font.0 as usize)), Some(LPARAM(1)));
                    SendMessageW(window, 0x00C5 /* EM_LIMITTEXT */, Some(WPARAM(*most)), None);
                    self.edits.push(Edit { window, row: index });
                    window
                },
            };
            unsafe {
                let height = 20.0;
                let place = Rect::new(rect.x + 10.0, rect.y + (rect.h - height) / 2.0, rect.w - 20.0, height);
                let _ = SetWindowPos(
                    window,
                    None,
                    (place.x * s) as i32,
                    (place.y * s) as i32,
                    (place.w * s) as i32,
                    (place.h * s) as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    /// The row of a text field, and what it says now.
    pub fn edited(&self, window: HWND) -> Option<(usize, String)> {
        let edit = self.edits.iter().find(|e| e.window == window)?;
        let mut buffer = [0u16; 512];
        let length = unsafe { GetWindowTextW(window, &mut buffer) };
        Some((edit.row, String::from_utf16_lossy(&buffer[..length.max(0) as usize])))
    }

    pub fn is_edit(&self, window: HWND) -> bool {
        self.edits.iter().any(|e| e.window == window)
    }

    /// Colors for a text field, in answer to WM_CTLCOLOREDIT.
    pub fn color_edit(&mut self, dc: HDC, look: &Look) -> LRESULT {
        let back = field_color(look);
        let swap = |c: Color| COLORREF((c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF);
        unsafe {
            SetTextColor(dc, swap(look.colors.text));
            SetBkColor(dc, swap(back));
            if !self.field_color.is_invalid() {
                let _ = DeleteObject(self.field_color.into());
            }
            self.field_color = CreateSolidBrush(swap(back));
        }
        LRESULT(self.field_color.0 as isize)
    }

    /// After the theme or the scale changed.
    pub fn refresh_edits(&mut self, scale_changed: bool) {
        if scale_changed {
            self.drop_edits();
            unsafe {
                let _ = DeleteObject(self.font.into());
            }
            self.font = HFONT::default();
        }
        for edit in &self.edits {
            let _ = unsafe { InvalidateRect(Some(edit.window), None, true) };
        }
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.field_color.into());
        }
    }
}

/// 1 for buttons that ask once more, so there's room for the question.
fn is_risky(label: &str) -> f32 {
    if label.starts_with("Reset") || label.starts_with("Quit") { 1.0 } else { 0.0 }
}

fn nav_rect(index: usize) -> Rect {
    Rect::new(12.0, NAV_TOP + index as f32 * (NAV + 3.0), SIDEBAR - 24.0, NAV)
}

/// Text fields need a color that isn't see-through.
fn field_color(look: &Look) -> Color {
    if look.colors.is_light { 0xFFEDEDF1 } else { 0xFF3D3D40 }
}

#[allow(clippy::too_many_arguments)]
fn draw_row(
    canvas: &Canvas,
    look: &Look,
    panes: &mut Panes,
    row: &Row,
    index: usize,
    up: f32,
    hover: Option<&Hit>,
    switches: &HashMap<String, Spring>,
    asking: Option<(usize, usize)>,
    wallpaper: Option<&Picture>,
) {
    let colors = &look.colors;
    let rect = row.rect.moved(0.0, up);
    let part = |i: usize| row.parts[i].moved(0.0, up);
    let is_hot = |i: usize| hover == Some(&Hit::Row(index, i));
    let on_accent = if colors.is_light { 0xFFFFFFFF } else { 0xFF000000 };
    match &row.kind {
        Kind::Heading => {
            return canvas.text(&text(&row.label, TextStyle::one(Font::Bold, 13.0), rect.w), rect.x + 4.0, rect.y + 3.0, colors.text_secondary);
        }
        Kind::Note => {
            return canvas.text(&text(&row.label, TextStyle::many(Font::Normal, 12.5, 0), rect.w), rect.x, rect.y, colors.text_secondary);
        }
        Kind::Sample => return draw_sample(canvas, look, panes, rect, wallpaper),
        Kind::Status(color) => {
            canvas.circle(rect.x + 25.0, rect.y + 24.0, 6.0, *color);
            canvas.text(&text(&row.label, TextStyle::one(Font::Bold, 15.0), rect.w - 60.0), rect.x + 42.0, rect.y + 13.0, colors.text);
            canvas.text(&text(&row.note, TextStyle::one(Font::Normal, 12.5), rect.w - 60.0), rect.x + 42.0, rect.y + 35.0, colors.text_secondary);
            return;
        }
        Kind::Progress(part) => {
            let note = text(&row.note, TextStyle::one(Font::Normal, 12.5), 200.0);
            canvas.text(&text(&row.label, TextStyle::one(Font::Bold, 15.0), rect.w - 48.0 - note.w), rect.x + 16.0, rect.y + 14.0, colors.text);
            canvas.text(&note, rect.right() - 16.0 - note.w, rect.y + 16.0, colors.text_secondary);
            let track = Rect::new(rect.x + 16.0, rect.y + 46.0, rect.w - 32.0, 6.0);
            canvas.fill(track, 3.0, colors.control_hover);
            canvas.fill(Rect::new(track.x, track.y, (track.w * part.clamp(0.0, 1.0) as f32).max(6.0), track.h), 3.0, colors.accent);
            return;
        }
        _ => {}
    }

    // The label and the note under it.
    let mut left = rect.x + 16.0;
    if let Kind::Link(_, Act::OpenApp(_)) = row.kind {
        let place = Rect::new(left, rect.y + 9.0, 28.0, 28.0);
        match &row.icon {
            Some(icon) => canvas.picture(icon, place, 7.0),
            None => {
                canvas.fill(place, 7.0, colors.control);
                let letter: String = row.label.chars().take(1).flat_map(char::to_uppercase).collect();
                canvas.text_centered(&text(&letter, TextStyle::one(Font::Bold, 14.0), 28.0), place, colors.text);
            }
        }
        left += 40.0;
    }
    let reserved = match &row.kind {
        Kind::Switch(_) => 64.0,
        Kind::Slider { .. } | Kind::Menu { .. } | Kind::Field(..) => 250.0,
        Kind::Choice { .. } if row.parts[0].y < row.rect.y + 12.0 => 300.0,
        Kind::Link(..) => 130.0,
        _ => 0.0,
    };
    let room = rect.right() - 16.0 - left - reserved;
    if !row.label.is_empty() {
        let label = text(&row.label, TextStyle::one(Font::Normal, 14.0), room);
        if row.note.is_empty() {
            canvas.text(&label, left, rect.y + (46.0 - label.h) / 2.0, colors.text);
        } else {
            canvas.text(&label, left, rect.y + 8.0, colors.text);
            let lines = if matches!(row.kind, Kind::Link(..)) { 1 } else { 2 };
            let style = if lines == 1 { TextStyle::one(Font::Normal, 12.0) } else { TextStyle::many(Font::Normal, 12.0, 2) };
            canvas.text(&text(&row.note, style, if lines == 1 { rect.w - 32.0 } else { room }), left, rect.y + 8.0 + label.h + 1.0, colors.text_secondary);
        }
    }

    match &row.kind {
        Kind::Switch(on) => {
            let along = switches.get(&row.label).map_or(if *on { 1.0 } else { 0.0 }, |s| s.value) as f32;
            draw_switch(canvas, colors, part(0), along);
        }
        Kind::Slider { value, min, max, shown, .. } => {
            let track = part(0);
            let along = ((value - min) / (max - min)).clamp(0.0, 1.0) as f32;
            let (y, x) = (track.y + track.h / 2.0, track.x + 9.0 + (track.w - 18.0) * along);
            canvas.fill(Rect::new(track.x, y - 2.0, track.w, 4.0), 2.0, colors.control_hover);
            canvas.fill(Rect::new(track.x, y - 2.0, x - track.x, 4.0), 2.0, colors.accent);
            canvas.circle(x, y + 0.5, 9.5, 0x33000000);
            canvas.circle(x, y, if is_hot(0) { 9.5 } else { 9.0 }, 0xFFFFFFFF);
            let shown = text(shown, TextStyle::one(Font::Normal, 13.0), 84.0);
            canvas.text(&shown, rect.right() - 16.0 - shown.w, y - shown.h / 2.0, colors.text_secondary);
        }
        Kind::Menu { options, selected } => {
            let button = part(0);
            canvas.fill(button, 8.0, if is_hot(0) { colors.control_hover } else { colors.control });
            let label = text(options.get(*selected).map_or("", |o| o), TextStyle::one(Font::Normal, 13.0), button.w - 42.0);
            canvas.text(&label, button.x + 12.0, button.y + (button.h - label.h) / 2.0, colors.text);
            canvas.icon('\u{E70D}', 10.0, Rect::new(button.right() - 30.0, button.y, 24.0, button.h), colors.text_secondary);
        }
        Kind::Choice { options, selected } => {
            let all = Rect::new(part(0).x, part(0).y, part(0).w * options.len() as f32, 32.0);
            canvas.fill(all, 9.0, colors.control);
            for (i, option) in options.iter().enumerate() {
                let place = part(i).grow(-3.0);
                let is_selected = i == *selected;
                if is_selected {
                    canvas.fill(place, 7.0, colors.accent);
                } else if is_hot(i) {
                    canvas.fill(place, 7.0, colors.control);
                }
                let label = text(option, TextStyle::one(if is_selected { Font::Bold } else { Font::Normal }, 12.5), place.w - 4.0);
                canvas.text_centered(&label, place, if is_selected { on_accent } else { colors.text });
            }
        }
        Kind::Places(selected) => {
            // A little screen. The card in it stands where the pop-ups will be.
            let screen = Rect::new(part(0).x, part(0).y, part(0).w * 3.0, part(0).h * 3.0);
            canvas.fill(screen, 12.0, if colors.is_light { 0xFFDCE6F5 } else { 0xFF1F2A3A });
            canvas.fill(Rect::new(screen.x + 80.0, screen.bottom() - 9.0, screen.w - 160.0, 5.0), 2.5, colors.control_hover);
            for i in 0..9 {
                let place = part(i);
                let (w, h) = (60.0, 20.0);
                let x = [place.x + 10.0, place.x + (place.w - w) / 2.0, place.right() - w - 10.0][i % 3];
                let y = [place.y + 10.0, place.y + (place.h - h) / 2.0, place.bottom() - h - 14.0][i / 3];
                let card = Rect::new(x, y, w, h);
                if Some(i) == *selected {
                    canvas.fill(card, 6.0, colors.accent);
                    canvas.circle(x + 10.0, y + h / 2.0, 5.0, on_accent);
                    canvas.fill(Rect::new(x + 20.0, y + 5.5, 30.0, 3.0), 1.5, on_accent);
                    canvas.fill(Rect::new(x + 20.0, y + 11.5, 22.0, 3.0), 1.5, on_accent);
                } else {
                    canvas.fill(card, 6.0, if is_hot(i) { fade(colors.text_secondary, 0.55) } else { fade(colors.text_secondary, 0.22) });
                }
            }
            canvas.stroke(screen, 12.0, 1.0, colors.line);
        }
        Kind::Colors(selected) => {
            for (i, (color, _)) in COLORS.iter().enumerate() {
                let place = part(i);
                if color == selected {
                    canvas.stroke(place, 15.0, 2.0, colors.text);
                }
                canvas.fill(place.grow(if is_hot(i) { -3.5 } else { -4.5 }), 15.0, 0xFF000000 | color);
            }
        }
        Kind::Days(days) => {
            for (i, name) in DAYS.iter().enumerate() {
                let on = days >> i & 1 != 0;
                canvas.fill(part(i), 8.0, if on { colors.accent } else if is_hot(i) { colors.control_hover } else { colors.control });
                canvas.text_centered(&text(name, TextStyle::one(if on { Font::Bold } else { Font::Normal }, 12.5), part(i).w), part(i), if on { on_accent } else { colors.text });
            }
        }
        Kind::Field(..) => {
            canvas.fill(part(0), 8.0, field_color(look));
            canvas.stroke(part(0), 8.0, 1.0, colors.line);
        }
        Kind::Buttons(list) => {
            for (i, (label, act)) in list.iter().enumerate() {
                let asks = asking == Some((index, i));
                let is_main = *act == Act::InstallUpdate;
                canvas.fill(part(i), 9.0, if asks { colors.attention } else if is_main { colors.accent } else if is_hot(i) { colors.control_hover } else { colors.control });
                if is_main && is_hot(i) {
                    canvas.fill(part(i), 9.0, 0x1FFFFFFF);
                }
                let label = if asks { "Click again to confirm" } else { label };
                canvas.text_centered(&text(label, TextStyle::one(Font::Bold, 13.0), part(i).w), part(i), if asks || is_main { on_accent } else { colors.text });
            }
        }
        Kind::Link(value, act) => {
            if is_hot(0) {
                canvas.fill(rect, 10.0, fade(colors.control, 0.4));
            }
            let value = text(value, TextStyle::one(Font::Normal, 12.5), 120.0);
            let has_arrow = matches!(act, Act::OpenApp(_) | Act::OpenUpdates);
            let right = rect.right() - if has_arrow { 34.0 } else { 16.0 };
            let y = if row.note.is_empty() { rect.y + (rect.h - value.h) / 2.0 } else { rect.y + 9.0 };
            canvas.text(&value, right - value.w, y, colors.text_secondary);
            if has_arrow {
                canvas.icon('\u{E76C}', 10.0, Rect::new(rect.right() - 30.0, rect.y, 16.0, rect.h), colors.text_secondary);
            }
        }
        _ => {}
    }
}

/// A card on the wallpaper, with the chosen look.
fn draw_sample(canvas: &Canvas, look: &Look, panes: &mut Panes, rect: Rect, wallpaper: Option<&Picture>) {
    match wallpaper.and_then(|w| canvas.bitmap(w).map(|b| (w, b))) {
        Some((picture, bitmap)) => {
            let height = rect.w * picture.h as f32 / picture.w as f32;
            let whole = Rect::new(rect.x, rect.y + (rect.h - height) / 2.0, rect.w, height);
            canvas.window_onto(&bitmap, whole, rect, 16.0, 1.0);
            // The glass looks through to this picture instead of the real wallpaper.
            panes.screen = whole;
        }
        None => canvas.fill(rect, 16.0, 0xFF4A6A8A),
    }
    let view = CardView {
        app: "Messages".into(),
        title: "Sam".into(),
        text: "Dinner at 7? 🍕😀🎉 I found a new place near the station ❤️".into(),
        when: "now".into(),
        ..Default::default()
    };
    let width = 356.0f32.min(rect.w - 40.0);
    let face = Face::new(&view, look, width);
    let card = Rect::new(rect.x + (rect.w - width) / 2.0, rect.y + (rect.h - face.height) / 2.0, width, face.height);
    panes.draw(canvas, look, card, look.radius, 1.0, 1.0, false);
    if let Some(stamp) = canvas.prepare(width, face.height, |c| face.draw(c, &view, look, width)) {
        canvas.stamp(&stamp, card.x, card.y, 1.0, card.h, 1.0);
    }
}
