//! Decides what happens with a notification: apps, rules and quiet time.

use crate::settings::{Preview, RuleAction, Settings};
use crate::store::Item;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Decision {
    pub popup: bool,
    pub sound: bool,
    /// Kept back by quiet time, so it counts for the summary afterwards.
    pub held_back: bool,
}

/// The local time, as far as quiet hours need it.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub minute: u32,
    /// 0 is Sunday.
    pub day: u32,
}

/// Whether the words, separated by commas, include one that's in the text. Ignores upper and lower case.
fn has_word(words: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    words.split(',').map(|w| w.trim().to_lowercase()).any(|w| !w.is_empty() && text.contains(&w))
}

fn actions<'a>(settings: &'a Settings, item: &'a Item) -> impl Iterator<Item = RuleAction> + 'a {
    let text = format!("{}\n{}\n{}", item.title, item.subtitle, item.text);
    settings
        .rules
        .iter()
        // A rule without an app or words is one that's still being written.
        .filter(|r| !(r.app.is_empty() && r.words.trim().is_empty()))
        .filter(move |r| (r.app.is_empty() || r.app == item.pkg) && (r.words.trim().is_empty() || has_word(&r.words, &text)))
        .map(|r| r.action)
}

/// False for what the user doesn't want to see in the widget.
pub fn is_listed(settings: &Settings, item: &Item) -> bool {
    !settings.apps.get(&item.pkg).is_some_and(|a| a.hidden)
        && (settings.show_ongoing || !item.ongoing || item.call.is_some())
        && !actions(settings, item).any(|a| a == RuleAction::Hide)
}

pub fn clears_itself(settings: &Settings, item: &Item) -> bool {
    item.clearable && actions(settings, item).any(|a| a == RuleAction::Clear)
}

pub fn is_quiet(settings: &Settings, now: Clock) -> bool {
    if settings.do_not_disturb {
        return true;
    }
    if !settings.quiet_hours || settings.quiet_from == settings.quiet_to {
        return false;
    }
    let is_on = |day: u32| settings.quiet_days >> (day % 7) & 1 != 0;
    if settings.quiet_from < settings.quiet_to {
        return is_on(now.day) && (settings.quiet_from..settings.quiet_to).contains(&now.minute);
    }
    // Over midnight, the morning still belongs to the day before.
    (now.minute >= settings.quiet_from && is_on(now.day)) || (now.minute < settings.quiet_to && is_on(now.day + 6))
}

/// What to do with something new.
pub fn decide(settings: &Settings, item: &Item, now: Clock) -> Decision {
    if !is_listed(settings, item) || clears_itself(settings, item) {
        return Decision::default();
    }
    let actions: Vec<_> = actions(settings, item).collect();
    let app = settings.app(&item.pkg);
    let always = actions.contains(&RuleAction::Always);
    let comes_through = always
        || app.important
        || has_word(&settings.allowed_people, &item.title)
        || has_word(&settings.allowed_words, &format!("{}\n{}", item.title, item.text));
    let held_back = is_quiet(settings, now) && !comes_through;
    let popup = always || (settings.popups && app.popups && !held_back && !actions.contains(&RuleAction::Quiet));
    let sound = !held_back && (actions.contains(&RuleAction::Sound) || (settings.sound && app.sound && popup));
    Decision { popup, sound, held_back }
}

/// What to do with a call that begins to ring. It's shown until it stops, so it has its own settings.
pub fn decide_call(settings: &Settings, item: &Item, now: Clock) -> Decision {
    let app = settings.app(&item.pkg);
    let actions: Vec<_> = actions(settings, item).collect();
    if !settings.calls || app.hidden || actions.contains(&RuleAction::Hide) {
        return Decision::default();
    }
    let always = actions.contains(&RuleAction::Always);
    let comes_through = always || settings.quiet_calls || app.important || has_word(&settings.allowed_people, &item.title);
    let is_silent = is_quiet(settings, now) && !comes_through;
    let popup = always || (settings.popups && app.popups && !is_silent && !actions.contains(&RuleAction::Quiet));
    // The phone's notification about the missed call is what counts as held back.
    Decision { popup, sound: popup && settings.ring, held_back: false }
}

/// Title, subtitle and text as a pop-up may show them.
pub fn preview(settings: &Settings, item: &Item) -> (String, String, String) {
    let preview = match settings.preview {
        Preview::Full if settings.app(&item.pkg).hide_text => Preview::Sender,
        other => other,
    };
    match preview {
        Preview::Full => (item.heading().into(), item.subtitle.clone(), item.text.clone()),
        // Only what a call says is the same for every call.
        Preview::Sender if item.call.is_some() => (item.heading().into(), String::new(), item.text.clone()),
        Preview::App if item.call.is_some() => (item.app.clone(), String::new(), "Incoming call".into()),
        Preview::Sender => (item.heading().into(), item.subtitle.clone(), "New notification".into()),
        Preview::App => (item.app.clone(), String::new(), "New notification".into()),
    }
}

/// The code in a message such as "Your code is 123 456", or None.
pub fn one_time_code(text: &str) -> Option<String> {
    const HINTS: [&str; 12] =
        ["code", "otp", "passcode", "one-time", "verification", "verify", "pin", "কোড", "ওটিপি", "código", "कोड", "رمز"];
    let lower = text.to_lowercase();
    let has_hint = lower.split(|c: char| !c.is_alphanumeric() && c != '-' && !is_mark(c)).any(|word| HINTS.iter().any(|h| word.starts_with(h)));
    if !has_hint {
        return None;
    }
    let characters: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < characters.len() {
        if !characters[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        let mut digits = String::new();
        while i < characters.len() {
            if characters[i].is_ascii_digit() {
                digits.push(characters[i]);
            } else if !(digits.len() == 3
                && matches!(characters[i], ' ' | '-')
                && characters.get(i + 1..i + 4).is_some_and(|next| next.iter().all(char::is_ascii_digit)))
            {
                break;
            }
            i += 1;
        }
        let before = start.checked_sub(1).map(|b| characters[b]);
        let after = characters.get(i).copied();
        // Not part of an amount, a phone number, a time, a date or a longer word.
        let stands_alone = !before.is_some_and(|c| c.is_alphanumeric() && c != 'G' || matches!(c, '$' | '€' | '£' | '৳' | '+' | '/' | ':' | '.' | ',' | '#'))
            && !after.is_some_and(|c| c.is_alphanumeric() || matches!(c, '/' | ':' | '%'))
            && !(matches!(after, Some('.' | ',')) && characters.get(i + 1).is_some_and(char::is_ascii_digit));
        if stands_alone && (4..=8).contains(&digits.len()) {
            return Some(digits);
        }
    }
    None
}

/// Vowel signs, which some scripts write as separate characters.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0900}'..='\u{0DFF}' | '\u{200C}' | '\u{200D}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{AppSettings, Rule};

    fn item(app: &str, title: &str, text: &str) -> Item {
        Item { pkg: app.into(), app: app.into(), title: title.into(), text: text.into(), clearable: true, ..Default::default() }
    }

    const NOON: Clock = Clock { minute: 12 * 60, day: 3 };

    #[test]
    fn normal_notifications_pop_up_silently() {
        assert_eq!(decide(&Settings::default(), &item("a", "Sam", "Hi"), NOON), Decision { popup: true, sound: false, held_back: false });
    }

    #[test]
    fn quiet_hours_go_over_midnight() {
        let mut s = Settings { quiet_hours: true, quiet_days: 1 << 3, ..Default::default() };
        assert!(is_quiet(&s, Clock { minute: 23 * 60 + 30, day: 3 }));
        assert!(is_quiet(&s, Clock { minute: 60, day: 4 }));
        assert!(!is_quiet(&s, Clock { minute: 60, day: 3 }));
        assert!(!is_quiet(&s, Clock { minute: 7 * 60, day: 4 }));
        assert!(!is_quiet(&s, NOON));
        (s.quiet_from, s.quiet_to) = (11 * 60, 13 * 60);
        assert!(is_quiet(&s, NOON));
        assert!(!is_quiet(&s, Clock { minute: 12 * 60, day: 4 }));
    }

    #[test]
    fn people_words_and_apps_come_through() {
        let mut s = Settings { do_not_disturb: true, allowed_people: "Mum, lee".into(), allowed_words: "urgent".into(), ..Default::default() };
        assert_eq!(decide(&s, &item("a", "Sam", "Hi"), NOON), Decision { popup: false, sound: false, held_back: true });
        assert!(decide(&s, &item("a", "Lee Wong", "Hi"), NOON).popup);
        assert!(decide(&s, &item("a", "Sam", "It's URGENT"), NOON).popup);
        s.apps.insert("bank".into(), AppSettings { important: true, ..Default::default() });
        assert!(decide(&s, &item("bank", "x", "y"), NOON).popup);
    }

    #[test]
    fn calls() {
        let sam = Item { call: Some(Default::default()), ongoing: true, ..item("dialer", "Sam", "Incoming call") };
        let shows = |s: &Settings| decide_call(s, &sam, NOON);
        let usual = Settings::default();
        assert_eq!(shows(&usual), Decision { popup: true, sound: false, held_back: false });
        assert!(shows(&Settings { ring: true, ..usual.clone() }).sound);
        assert!(is_listed(&Settings { show_ongoing: false, ..usual.clone() }, &sam), "that's for music and downloads");
        assert!(!shows(&Settings { calls: false, ..usual.clone() }).popup);
        assert!(!shows(&Settings { popups: false, ..usual.clone() }).popup);
        let quiet = Settings { do_not_disturb: true, ring: true, ..usual.clone() };
        assert_eq!(shows(&quiet), Decision::default());
        assert!(shows(&Settings { quiet_calls: true, ..quiet.clone() }).popup);
        assert!(shows(&Settings { allowed_people: "sam".into(), ..quiet }).popup);
        assert_eq!(preview(&Settings { preview: Preview::App, ..usual }, &sam), ("dialer".into(), "".into(), "Incoming call".into()));
    }

    #[test]
    fn rules() {
        let with = |app: &str, words: &str, action| Settings { rules: vec![Rule { app: app.into(), words: words.into(), action }], ..Default::default() };
        let sale = item("shop", "Big SALE", "50% off");
        assert!(!decide(&with("", "sale", RuleAction::Quiet), &sale, NOON).popup);
        assert!(decide(&with("mail", "sale", RuleAction::Quiet), &sale, NOON).popup);
        assert!(!is_listed(&with("shop", "", RuleAction::Hide), &sale));
        assert!(clears_itself(&with("shop", "off", RuleAction::Clear), &sale));
        assert!(is_listed(&with("", "", RuleAction::Hide), &sale), "an unfinished rule must not match everything");
        assert!(is_listed(&with("", " , ", RuleAction::Hide), &sale));
        let mut s = with("", "sale", RuleAction::Always);
        s.do_not_disturb = true;
        assert!(decide(&s, &sale, NOON).popup);
    }

    #[test]
    fn hidden_text() {
        let mut s = Settings { preview: Preview::Sender, ..Default::default() };
        let i = item("Chat", "Sam", "secret");
        assert_eq!(preview(&s, &i), ("Sam".into(), "".into(), "New notification".into()));
        s.preview = Preview::App;
        assert_eq!(preview(&s, &i).0, "Chat");
        s.preview = Preview::Full;
        s.apps.insert("Chat".into(), AppSettings { hide_text: true, ..Default::default() });
        assert_eq!(preview(&s, &i).2, "New notification");
    }

    #[test]
    fn codes() {
        let code = |text| one_time_code(text);
        assert_eq!(code("Your verification code is 123456.").as_deref(), Some("123456"));
        assert_eq!(code("G-482913 is your Google verification code").as_deref(), Some("482913"));
        assert_eq!(code("WhatsApp code: 123-456").as_deref(), Some("123456"));
        assert_eq!(code("আপনার কোড 4821").as_deref(), Some("4821"));
        assert_eq!(code("OTP 9921 for $1500.00").as_deref(), Some("9921"));
        assert_eq!(code("Meet at 1930, opinions welcome"), None);
        assert_eq!(code("Use code SAVE2024 before 12/05/2026"), None);
        assert_eq!(code("Call +8801712345678 to verify"), None);
        assert_eq!(code("Pay $1500 to verify"), None);
    }
}
