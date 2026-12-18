//! What the widget remembers between runs. The control center changes these.

use crate::crypto;
use crate::desktop;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const CODE_LENGTH: usize = 16;
/// Longer names wouldn't fit on the widget.
pub const PHONE_NAME_LENGTH: usize = 40;
/// No 0/O or 1/I, so the code is easy to copy by hand. 32 symbols, 16 long = 80 bits.
const CODE_ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// Options with a fixed list of choices, in the order the control center shows them. The first is the default.
macro_rules! choices {
    ($($name:ident { $first:ident = $first_label:literal $(, $choice:ident = $label:literal)* $(,)? })+) => {$(
        #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub enum $name { #[default] $first $(, $choice)* }

        impl $name {
            pub const ALL: &[$name] = &[$name::$first $(, $name::$choice)*];
            #[allow(dead_code)] // The places have a picture instead of a menu.
            pub const LABELS: &[&str] = &[$first_label $(, $label)*];
            pub fn index(self) -> usize { self as usize }
            pub fn from_index(index: usize) -> Self { Self::ALL.get(index).copied().unwrap_or_default() }
        }
    )+};
}

choices! {
    Place {
        TopLeft = "Top left", Top = "Top center", TopRight = "Top right",
        Left = "Middle left", Middle = "Center", Right = "Middle right",
        BottomLeft = "Bottom left", Bottom = "Bottom center", BottomRight = "Bottom right",
    }
    Screen { Main = "Main screen", Pointer = "Where the pointer is", Second = "Second screen", Third = "Third screen" }
    From { Auto = "Nearest edge", Left = "Left", Right = "Right", Top = "Top", Bottom = "Bottom" }
    PanelPlace {
        Free = "Where I drag it",
        TopLeft = "Top left", Top = "Top center", TopRight = "Top right",
        Left = "Middle left", Middle = "Center", Right = "Middle right",
        BottomLeft = "Bottom left", Bottom = "Bottom center", BottomRight = "Bottom right",
    }
    Animation { Slide = "Slide", Pop = "Pop", Drop = "Drop", Fade = "Fade", Off = "Off" }
    Theme { Auto = "Same as the desktop", Light = "Light", Dark = "Dark" }
    Glass { Frosted = "Frosted", Clear = "Clear", Tinted = "Tinted", Solid = "Solid" }
    Grouping { App = "By app", Conversation = "By conversation", Off = "Off" }
    Preview { Full = "Everything", Sender = "Only who it's from", App = "Only the app" }
    ClickAction { Widget = "Open the widget", Expand = "Show the whole text", Hide = "Hide the pop-up" }
    SwipeAction { Hide = "Hide the pop-up", Clear = "Clear on the phone too" }
    RuleAction {
        Quiet = "No pop-up", Hide = "Hide completely", Clear = "Clear on the phone",
        Always = "Pop up, even in quiet time", Sound = "Play the sound",
    }
    Hotkey { Off = "Off", CtrlAltN = "Ctrl + Alt + N", CtrlShiftN = "Ctrl + Shift + N", AltN = "Alt + N", CtrlAltSpace = "Ctrl + Alt + Space" }
}

impl PanelPlace {
    /// None where the user dragged it.
    pub fn fixed(self) -> Option<Place> {
        (self != PanelPlace::Free).then(|| Place::from_index(self.index() - 1))
    }

    pub fn at(place: usize) -> Self {
        Self::from_index(place + 1)
    }
}

/// What to do differently for one app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct AppSettings {
    pub name: String,
    pub popups: bool,
    pub sound: bool,
    pub hide_text: bool,
    /// Comes through in quiet time.
    pub important: bool,
    /// Doesn't show in the widget at all.
    pub hidden: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self { name: String::new(), popups: true, sound: true, hide_text: false, important: false, hidden: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Rule {
    /// Empty means every app.
    pub app: String,
    /// Separated by commas. One of them has to be in the notification. Empty matches everything.
    pub words: String,
    pub action: RuleAction,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Settings {
    /// The pairing code. Only this user can read the file.
    pub pairing_code: Option<String>,
    /// A phone has connected before, so the widget doesn't open on the pairing page.
    pub has_paired: bool,
    /// Where the phone was last time, to ask it to connect again.
    pub phone_address: Option<String>,
    /// What the phone that connected last calls itself, usually its model.
    pub phone: String,
    /// The user's own names for phones, by what each phone calls itself.
    pub phone_names: BTreeMap<String, String>,

    // The widget
    /// Where it was dragged to.
    pub left: Option<f64>,
    pub top: Option<f64>,
    pub panel_place: PanelPlace,
    pub panel_edge_x: f64,
    pub panel_edge_y: f64,
    /// It was hidden when it was last used, so it doesn't show by itself after signing in.
    pub widget_hidden: bool,
    /// Dragging doesn't move the widget.
    pub lock_position: bool,
    pub keep_on_top: bool,
    pub width: f64,
    /// From this many cards on, they're all in one stack until it's clicked. 0 means never.
    pub stack_from: u32,
    /// How cards are stacked once that stack is open. Until 0.5 this was called Grouping.
    #[serde(rename = "GroupBy")]
    pub grouping: Grouping,
    pub show_ongoing: bool,
    pub text_lines: u32,
    pub hotkey: Hotkey,

    // Pop-ups
    pub popups: bool,
    pub place: Place,
    pub screen: Screen,
    pub edge_x: f64,
    pub edge_y: f64,
    /// Until 0.8 the pop-ups were as wide as the widget. Files from then don't have this.
    #[serde(default)]
    pub popup_width: f64,
    /// 0 means until they're dismissed.
    pub seconds: f64,
    pub most: u32,
    pub newest_first: bool,
    pub pause_on_hover: bool,
    /// Up to 1.2.7 this was off and called OverFullScreen. The new name makes it on for everybody.
    #[serde(rename = "InFullScreen")]
    pub over_full_screen: bool,
    pub preview: Preview,
    pub click: ClickAction,
    pub swipe: SwipeAction,
    pub copy_codes: bool,
    /// Calls that ring on the phone show until they stop.
    pub calls: bool,

    // Animation
    pub animation: Animation,
    pub from: From,
    pub speed: f64,
    pub bounce: f64,

    // Look
    pub theme: Theme,
    pub glass: Glass,
    pub blur: f64,
    pub opacity: f64,
    pub tint: u32,
    pub tint_strength: f64,
    pub radius: f64,
    pub text_size: f64,
    pub shadow: bool,
    pub pictures: bool,
    pub color_emoji: bool,

    // Sound
    pub sound: bool,
    pub sound_file: String,
    pub sound_pause: f64,
    /// Plays a ringtone here while a call rings.
    pub ring: bool,
    pub ring_file: String,

    // Quiet time
    pub do_not_disturb: bool,
    pub quiet_hours: bool,
    /// Minutes after midnight.
    pub quiet_from: u32,
    pub quiet_to: u32,
    /// Bit 0 is Sunday.
    pub quiet_days: u32,
    pub allowed_people: String,
    pub allowed_words: String,
    pub quiet_calls: bool,
    pub quiet_summary: bool,

    pub history: bool,
    pub apps: BTreeMap<String, AppSettings>,
    pub rules: Vec<Rule>,

    // Updates
    /// Whether to look for a new version once a day. None means that nobody has been asked yet, so it doesn't.
    pub check_updates: Option<bool>,
    /// When the website last answered, in milliseconds since 1970.
    pub update_checked: i64,
    /// The newest version that a pop-up has told about.
    pub update_told: String,

    // From version 0.4 and earlier.
    #[serde(skip_serializing)]
    pub group_by_app: bool,
    #[serde(skip_serializing)]
    pub solid_cards: bool,

    #[serde(skip)]
    pub path: PathBuf,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            pairing_code: None,
            has_paired: false,
            phone_address: None,
            phone: String::new(),
            phone_names: BTreeMap::new(),
            left: None,
            top: None,
            panel_place: PanelPlace::TopRight,
            panel_edge_x: 12.0,
            panel_edge_y: 12.0,
            widget_hidden: false,
            lock_position: false,
            keep_on_top: false,
            width: 356.0,
            stack_from: 3,
            grouping: Grouping::App,
            show_ongoing: true,
            text_lines: 4,
            hotkey: Hotkey::Off,
            popups: true,
            place: Place::TopLeft,
            screen: Screen::Main,
            edge_x: 20.0,
            edge_y: 12.0,
            popup_width: 356.0,
            seconds: 6.0,
            most: 3,
            newest_first: true,
            pause_on_hover: true,
            over_full_screen: true,
            preview: Preview::Full,
            click: ClickAction::Widget,
            swipe: SwipeAction::Hide,
            copy_codes: true,
            calls: true,
            animation: Animation::Slide,
            from: From::Auto,
            speed: 1.0,
            bounce: 0.35,
            theme: Theme::Auto,
            glass: Glass::Frosted,
            blur: 50.0,
            opacity: 100.0,
            tint: 0x0A84FF,
            tint_strength: 35.0,
            radius: 22.0,
            text_size: 100.0,
            shadow: true,
            pictures: true,
            color_emoji: true,
            sound: false,
            sound_file: "Chime.wav".into(),
            sound_pause: 5.0,
            ring: false,
            ring_file: "Melody.wav".into(),
            do_not_disturb: false,
            quiet_hours: false,
            quiet_from: 23 * 60,
            quiet_to: 7 * 60,
            quiet_days: 0x7F,
            allowed_people: String::new(),
            allowed_words: String::new(),
            quiet_calls: false,
            quiet_summary: true,
            history: true,
            apps: BTreeMap::new(),
            rules: Vec::new(),
            check_updates: None,
            update_checked: 0,
            update_told: String::new(),
            group_by_app: false,
            solid_cards: false,
            path: PathBuf::new(),
        }
    }
}

impl Settings {
    pub fn load(folder: &Path) -> Self {
        let path = folder.join("settings.json");
        let read = std::fs::read(&path);
        let mut settings: Settings = match &read {
            Ok(text) => serde_json::from_slice(text).unwrap_or_else(|_| {
                let _ = std::fs::copy(&path, path.with_extension("damaged")); // The next save replaces it.
                Self::rescued(text)
            }),
            Err(_) => Self::default(),
        };
        if std::mem::take(&mut settings.group_by_app) {
            settings.grouping = Grouping::App;
        }
        if std::mem::take(&mut settings.solid_cards) {
            settings.glass = Glass::Solid;
        }
        if settings.popup_width == 0.0 {
            settings.popup_width = settings.width;
        }
        if settings.left.is_none() && settings.panel_place == PanelPlace::Free {
            settings.panel_place = PanelPlace::TopRight; // It was never dragged, so that's where it was.
        }
        settings.limit();
        // Without a path nothing gets saved. A file that can't be read must stay as it is, the first run has none yet.
        if read.err().is_none_or(|e| e.kind() == ErrorKind::NotFound) {
            settings.path = path;
        }
        settings
    }

    /// Takes what's right in a damaged file, such as one that was edited by hand. The rest gets its default.
    fn rescued(text: &[u8]) -> Self {
        let Ok(mut values) = serde_json::from_slice::<Map<String, Value>>(text) else { return Self::default() };
        values.retain(|name, value| serde_json::from_value::<Self>(json!({ name.as_str(): value })).is_ok());
        serde_json::from_value(values.into()).unwrap_or_default()
    }

    /// Someone can edit the file by hand, so numbers may be anything.
    fn limit(&mut self) {
        let d = Settings::default();
        let fix = |value: &mut f64, least: f64, most: f64, usual: f64| {
            *value = if value.is_finite() { value.clamp(least, most) } else { usual };
        };
        fix(&mut self.width, 300.0, 520.0, d.width);
        fix(&mut self.popup_width, 300.0, 520.0, d.popup_width);
        fix(&mut self.panel_edge_x, 0.0, 400.0, d.panel_edge_x);
        fix(&mut self.panel_edge_y, 0.0, 400.0, d.panel_edge_y);
        fix(&mut self.edge_x, 0.0, 400.0, d.edge_x);
        fix(&mut self.edge_y, 0.0, 400.0, d.edge_y);
        fix(&mut self.seconds, 0.0, 60.0, d.seconds);
        fix(&mut self.speed, 0.4, 2.5, d.speed);
        fix(&mut self.bounce, 0.0, 1.0, d.bounce);
        fix(&mut self.blur, 0.0, 100.0, d.blur);
        fix(&mut self.opacity, 35.0, 100.0, d.opacity);
        fix(&mut self.tint_strength, 5.0, 80.0, d.tint_strength);
        fix(&mut self.radius, 4.0, 34.0, d.radius);
        fix(&mut self.text_size, 85.0, 150.0, d.text_size);
        fix(&mut self.sound_pause, 0.0, 120.0, d.sound_pause);
        self.most = self.most.clamp(1, 6);
        self.stack_from = if self.stack_from == 0 { 0 } else { self.stack_from.clamp(2, 10) };
        self.text_lines = self.text_lines.clamp(1, 12);
        self.quiet_from %= 24 * 60;
        self.quiet_to %= 24 * 60;
        // Only a file in the folder for sounds, never a path to somewhere else.
        let is_inside = |file: &str| !file.is_empty() && Path::new(file).components().all(|c| matches!(c, std::path::Component::Normal(_)));
        if !is_inside(&self.ring_file) {
            self.ring_file = d.ring_file;
        }
        if !is_inside(&self.sound_file) {
            self.sound_file = d.sound_file;
        }
    }

    pub fn save(&self) {
        let Some(folder) = self.path.parent() else { return };
        let _ = desktop::private_folder(folder);
        if let Ok(text) = serde_json::to_vec_pretty(self) {
            let _ = desktop::write_private(&self.path, &text);
        }
    }

    /// Everything back to how it was at first, except the pairing, the phone's name, where the widget is and
    /// whether it may look for updates.
    pub fn reset(&mut self) {
        *self = Self {
            pairing_code: self.pairing_code.take(),
            has_paired: self.has_paired,
            phone_address: self.phone_address.take(),
            phone: std::mem::take(&mut self.phone),
            phone_names: std::mem::take(&mut self.phone_names),
            left: self.left,
            top: self.top,
            panel_place: self.panel_place,
            panel_edge_x: self.panel_edge_x,
            panel_edge_y: self.panel_edge_y,
            widget_hidden: self.widget_hidden,
            check_updates: self.check_updates,
            update_checked: self.update_checked,
            update_told: std::mem::take(&mut self.update_told),
            path: std::mem::take(&mut self.path),
            ..Self::default()
        };
    }

    /// What to call the phone that connected last.
    pub fn phone_name(&self) -> &str {
        self.phone_names.get(&self.phone).unwrap_or(&self.phone)
    }

    /// Without a name, or with its own, the phone is called what it calls itself.
    pub fn rename_phone(&mut self, name: &str) {
        let name: String = name.trim().chars().take(PHONE_NAME_LENGTH).collect();
        let name = name.trim_end();
        if name.is_empty() || name == self.phone {
            self.phone_names.remove(&self.phone);
        } else {
            self.phone_names.insert(self.phone.clone(), name.into());
        }
    }

    pub fn app(&self, pkg: &str) -> AppSettings {
        self.apps.get(pkg).cloned().unwrap_or_default()
    }

    /// `import_from` is a code file from the connection test, used if there's no code yet.
    pub fn code(&mut self, import_from: Option<&Path>) -> String {
        let is_code = |code: &String| code.len() == CODE_LENGTH && code.bytes().all(|b| CODE_ALPHABET.contains(&b));
        if let Some(code) = self.pairing_code.clone().filter(is_code) {
            return code;
        }
        let imported = import_from.and_then(|file| std::fs::read_to_string(file).ok()).map(|text| text.trim().to_owned());
        match imported.filter(is_code) {
            Some(code) => self.keep_code(code),
            _ => self.new_code(),
        }
    }

    pub fn new_code(&mut self) -> String {
        let mut random = [0; CODE_LENGTH];
        crypto::random(&mut random);
        // 32 symbols divide 256 evenly, so each one is as likely as the others.
        self.keep_code(random.iter().map(|b| CODE_ALPHABET[(b % 32) as usize] as char).collect())
    }

    fn keep_code(&mut self, code: String) -> String {
        self.pairing_code = Some(code.clone());
        self.save();
        code
    }
}

/// Desktops start everything in this folder after signing in.
fn start_file() -> PathBuf {
    desktop::config_folder().join("autostart/xnotix.desktop")
}

pub fn starts_by_itself() -> bool {
    // Some desktops switch an entry off instead of deleting it.
    std::fs::read_to_string(start_file()).is_ok_and(|text| !text.lines().any(|l| l == "Hidden=true" || l == "X-GNOME-Autostart-enabled=false"))
}

/// Other files in there aren't ours, so they and the folder stay.
pub fn delete(folder: &Path) {
    for file in ["settings.json", "settings.part", "settings.damaged"] {
        let _ = std::fs::remove_file(folder.join(file));
    }
    let _ = std::fs::remove_dir(folder); // Only if it's empty.
}

/// Starts this program after signing in, or none.
pub fn set_starts_by_itself(exe: Option<&Path>) {
    let file = start_file();
    let Some(exe) = exe else {
        let _ = std::fs::remove_file(file);
        return;
    };
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(Path::new("/")));
    let _ = std::fs::write(file, start_entry(exe));
}

/// Up to 1.2.7 the widget always started hidden.
pub fn renew_start_file() {
    if let Ok(text) = std::fs::read_to_string(start_file())
        && text.contains(" --hidden\n")
    {
        let _ = std::fs::write(start_file(), text.replace(" --hidden\n", " --startup\n"));
    }
}

fn start_entry(exe: &Path) -> String {
    let exe = desktop::quoted(&exe.to_string_lossy());
    format!("[Desktop Entry]\nType=Application\nName=XNOTIX\nComment=Phone notifications\nExec={exe} --startup\nIcon=xnotix\nTerminal=false\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_phone(phone: &str) -> Settings {
        Settings { phone: phone.into(), ..Default::default() }
    }

    #[test]
    fn a_phone_can_be_renamed() {
        let mut settings = with_phone("Google Pixel 9");
        assert_eq!(settings.phone_name(), "Google Pixel 9");
        settings.rename_phone("  My phone ");
        assert_eq!(settings.phone_name(), "My phone");

        // It's still there after a restart, and after resetting the settings.
        let text = serde_json::to_vec(&settings).unwrap();
        let mut settings: Settings = serde_json::from_slice(&text).unwrap();
        settings.reset();
        assert_eq!(settings.phone_name(), "My phone");
    }

    #[test]
    fn without_a_name_the_phone_keeps_its_own() {
        let mut settings = with_phone("Google Pixel 9");
        for name in ["", "   ", "Google Pixel 9"] {
            settings.rename_phone("My phone");
            settings.rename_phone(name);
            assert_eq!(settings.phone_name(), "Google Pixel 9");
            assert!(settings.phone_names.is_empty());
        }
    }

    #[test]
    fn another_phone_does_not_get_the_name() {
        let mut settings = with_phone("Google Pixel 9");
        settings.rename_phone("My phone");
        settings.phone = "Samsung SM-A556E".into();
        assert_eq!(settings.phone_name(), "Samsung SM-A556E");
        settings.rename_phone("Work");
        assert_eq!(settings.phone_name(), "Work");
        settings.phone = "Google Pixel 9".into();
        assert_eq!(settings.phone_name(), "My phone");
    }

    #[test]
    fn long_names_are_cut_between_letters() {
        let mut settings = with_phone("Google Pixel 9");
        settings.rename_phone(&"é📱".repeat(40));
        assert_eq!(settings.phone_name().chars().count(), PHONE_NAME_LENGTH);
    }

    #[test]
    fn full_screen_is_on_also_after_an_update() {
        assert!(loaded(r#"{"OverFullScreen":false}"#).over_full_screen);
        let off = Settings { over_full_screen: false, ..Default::default() };
        assert!(!loaded(&serde_json::to_string(&off).unwrap()).over_full_screen);
    }

    fn test_folder() -> PathBuf {
        static NUMBER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("xnotix-settings-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_wrong_value_costs_only_itself() {
        let folder = test_folder();
        let text = r#"{"Width":"wide","HasPaired":true,"Theme":"FromTheFuture","Phone":"Google Pixel 9"}"#;
        std::fs::write(folder.join("settings.json"), text).unwrap();
        let settings = Settings::load(&folder);
        assert_eq!((settings.has_paired, settings.phone.as_str(), settings.width), (true, "Google Pixel 9", Settings::default().width));
        settings.save();
        assert_eq!(std::fs::read_to_string(folder.join("settings.damaged")).unwrap(), text);
        assert!(Settings::load(&folder).has_paired);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn deleting_leaves_other_files() {
        let folder = test_folder();
        for file in ["settings.json", "settings.damaged", "mine.txt"] {
            std::fs::write(folder.join(file), "{}").unwrap();
        }
        delete(&folder);
        assert!(!folder.join("settings.json").exists() && !folder.join("settings.damaged").exists() && folder.join("mine.txt").exists());
        std::fs::remove_file(folder.join("mine.txt")).unwrap();
        delete(&folder);
        assert!(!folder.exists());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_replaced() {
        let folder = test_folder();
        let file = folder.join("settings.json");
        std::os::unix::fs::symlink(&file, &file).unwrap(); // It leads to itself, so not even root can read it.
        Settings::load(&folder).new_code();
        assert!(file.is_symlink());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    fn loaded(text: &str) -> Settings {
        let folder = test_folder();
        std::fs::write(folder.join("settings.json"), text).unwrap();
        let settings = Settings::load(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        settings
    }

    #[test]
    fn older_settings_look_the_same() {
        // One width was for both.
        let s = loaded(r#"{"Width":420.0,"PanelPlace":"TopLeft","Place":"BottomRight","EdgeX":40.0}"#);
        assert_eq!((s.width, s.popup_width), (420.0, 420.0));
        assert_eq!((s.panel_place, s.panel_edge_x, s.panel_edge_y), (PanelPlace::TopLeft, 12.0, 12.0));
        assert_eq!((s.place, s.edge_x, s.edge_y), (Place::BottomRight, 40.0, 12.0));
        // Dragged somewhere, and never dragged.
        assert_eq!(loaded(r#"{"PanelPlace":"Free","Left":700.0,"Top":300.0}"#).panel_place, PanelPlace::Free);
        assert_eq!(loaded(r#"{"PanelPlace":"Free","Left":null,"Top":null}"#).panel_place, PanelPlace::TopRight);
        // The first start, and later ones.
        assert_eq!((loaded("").popup_width, loaded("").panel_place), (356.0, PanelPlace::TopRight));
        let s = loaded(r#"{"Width":420.0,"PopupWidth":300.0}"#);
        assert_eq!((s.width, s.popup_width), (420.0, 300.0));
    }

    #[test]
    fn resetting_leaves_the_stack_where_it_is() {
        let mut s = Settings { panel_place: PanelPlace::BottomLeft, panel_edge_y: 80.0, left: Some(5.0), place: Place::Top, ..Default::default() };
        s.reset();
        assert_eq!((s.panel_place, s.panel_edge_y, s.left, s.place), (PanelPlace::BottomLeft, 80.0, Some(5.0), Place::TopLeft));
    }

    #[test]
    fn nobody_is_asked_twice_about_updates() {
        assert_eq!(loaded(r#"{"HasPaired":true}"#).check_updates, None);
        for answer in [true, false] {
            let mut s = Settings { check_updates: Some(answer), update_told: "1.2.0".into(), ..Default::default() };
            s.reset();
            assert_eq!((s.check_updates, s.update_told.as_str()), (Some(answer), "1.2.0"));
        }
    }

    #[test]
    fn both_have_the_same_nine_places() {
        assert_eq!(PanelPlace::Free.fixed(), None);
        for (i, place) in Place::ALL.iter().enumerate() {
            assert_eq!(PanelPlace::at(i).fixed(), Some(*place));
            assert_eq!(PanelPlace::LABELS[i + 1], Place::LABELS[i]);
        }
    }

    #[test]
    fn strange_folders_can_start_too() {
        assert!(start_entry(Path::new("/opt/my apps/XNOTIX")).contains("\nExec=\"/opt/my apps/XNOTIX\" --startup\n"));
        assert!(start_entry(Path::new(r"/a$b\c/100%")).contains(r#"Exec="/a\\$b\\\\c/100%%" --startup"#));
    }

    #[test]
    fn sounds_stay_in_their_folder() {
        assert_eq!(loaded(r#"{"SoundFile":"../../etc/passwd","RingFile":"/etc/passwd"}"#).sound_file, "Chime.wav");
        assert_eq!(loaded(r#"{"SoundFile":"freedesktop/stereo/bell.oga"}"#).sound_file, "freedesktop/stereo/bell.oga");
    }

    #[test]
    fn older_settings_have_no_phone_yet() {
        let settings: Settings = serde_json::from_str(r#"{"HasPaired":true,"PhoneAddress":"192.168.0.20"}"#).unwrap();
        assert!(settings.has_paired && settings.phone.is_empty() && settings.phone_name().is_empty());
    }
}
