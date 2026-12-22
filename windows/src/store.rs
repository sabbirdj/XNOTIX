//! What's on the phone right now, sorted into the threads that the widget shows.

use crate::gfx::Picture;
use crate::phone::{Call, ChatMessage, Message};
use crate::settings::Grouping;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// One card: a notification, or one message of a chat. A chat's messages share a single notification
/// on the phone, so several cards can have the same `phone_key`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub key: String,
    pub phone_key: String,
    pub pkg: String,
    pub app: String,
    pub title: String,
    /// The name of the group chat, if it's in one.
    pub subtitle: String,
    pub text: String,
    /// The conversation, or None when this isn't a chat.
    pub conversation: Option<String>,
    /// Only while it's a call that rings.
    pub call: Option<Call>,
    pub posted_at: i64,
    pub ongoing: bool,
    pub clearable: bool,
    pub icon: Option<Rc<Picture>>,
    /// Who it's from. The app icon then becomes a small badge.
    pub photo: Option<Rc<Picture>>,
}

impl Item {
    /// Some apps set only a text, so the app name stands in for the title.
    pub fn heading(&self) -> &str {
        if self.title.is_empty() { &self.app } else { &self.title }
    }

    pub fn is_empty(&self) -> bool {
        self.title.is_empty() && self.text.is_empty()
    }

    fn says(&self) -> (&str, &str, &str) {
        (&self.title, &self.subtitle, &self.text)
    }
}

/// Cards that belong together, such as one conversation.
#[derive(Clone, Debug, Default)]
pub struct Thread {
    pub id: String,
    /// Newest first. Never empty.
    pub items: Vec<Rc<Item>>,
    pub is_open: bool,
}

impl Thread {
    pub fn is_stacked(&self) -> bool {
        self.items.len() > 1 && !self.is_open
    }
}

#[derive(Debug)]
pub enum Change {
    /// A new card that should get attention.
    Alerted(Rc<Item>),
    /// A card that's gone, so its pop-up should go too.
    Removed(String),
    /// The user cleared these, so the phone should too. With the time of each, because the phone may have newer ones.
    Cleared(Vec<(String, i64)>),
    /// New, but not necessarily worth a pop-up.
    Arrived(Rc<Item>),
    /// A call begins to ring.
    Rings(Rc<Item>),
    /// Something about it has changed, such as the caller's name.
    StillRings(Rc<Item>),
    /// It was answered, here or on the phone, or it ended.
    StopsRinging(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Summary {
    /// It repeats notifications that are showing.
    #[default]
    Hidden,
    /// It's alone, but the notifications it sums up may still be on their way.
    Waiting,
    Shown,
}

/// A notification on the phone, and the cards that show it.
#[derive(Default)]
struct Posted {
    key: String,
    message: Message,
    /// Newest first.
    cards: Vec<Rc<Item>>,
    summary: Summary,
    alerts_when_shown: bool,
}

impl Posted {
    /// True if this is one of the notifications that the summary is about.
    fn is_part_of(&self, summary: &Posted) -> bool {
        !self.message.summary
            && self.message.group == summary.message.group
            && self.message.pkg == summary.message.pkg
            && (self.cards.is_empty() || self.cards.iter().any(|c| !c.is_empty()))
    }
}

/// What was cleared here under one key, so that it doesn't come back.
#[derive(Default)]
struct ClearedHere {
    /// When the cleared notification was posted, until the phone confirms that it's gone.
    dismissed_at: Option<i64>,
    /// Messages cleared one by one, while others in the chat stayed.
    messages: HashSet<String>,
    /// The time of the newest message when the whole chat was cleared. Chat apps repeat old ones later.
    read_up_to: i64,
}

#[derive(Default)]
pub struct Store {
    phone: Vec<Posted>,
    cleared: HashMap<String, ClearedHere>,
    icons: HashMap<String, Rc<Picture>>,
    open: HashSet<String>,
    snoozed: HashMap<String, i64>,
    grouping: Grouping,
    hidden: HashSet<String>,
    changes: Vec<Change>,

    /// The thread with the newest card first.
    pub threads: Vec<Thread>,
    /// Without the calls that ring.
    pub ongoing: Vec<Rc<Item>>,
    pub ringing: Vec<Rc<Item>>,
    /// A summary is waiting. Call `settle_summaries` after a moment.
    pub needs_settling: bool,
}

impl Store {
    pub fn is_empty(&self) -> bool {
        self.threads.is_empty() && self.ongoing.is_empty() && self.ringing.is_empty()
    }

    /// How many cards there are, including ongoing ones. A call that rings is never part of a stack, so it doesn't count.
    pub fn count(&self) -> usize {
        self.ongoing.len() + self.threads.iter().map(|t| t.items.len()).sum::<usize>()
    }

    /// Every card, newest first, then the ongoing ones.
    pub fn all(&self) -> Vec<Rc<Item>> {
        let mut items: Vec<_> = self.threads.iter().flat_map(|t| &t.items).cloned().collect();
        items.sort_by_key(|i| std::cmp::Reverse(i.posted_at));
        items.extend(self.ongoing.iter().cloned());
        items
    }

    pub fn close_all(&mut self) {
        self.open.clear();
        self.arrange();
    }

    pub fn can_clear(&self) -> bool {
        self.threads.iter().any(|t| t.items.iter().any(|i| i.clearable))
    }

    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    pub fn thread_of(&self, key: &str) -> Option<&Thread> {
        self.threads.iter().find(|t| t.items.iter().any(|i| i.key == key))
    }

    pub fn item(&self, key: &str) -> Option<&Rc<Item>> {
        self.phone.iter().flat_map(|p| &p.cards).find(|c| c.key == key)
    }

    pub fn icon(&self, pkg: &str) -> Option<&Rc<Picture>> {
        self.icons.get(pkg)
    }

    pub fn set_open(&mut self, thread: &str, open: bool) {
        if open { self.open.insert(thread.into()) } else { self.open.remove(thread) };
        self.arrange();
    }

    pub fn set_grouping(&mut self, grouping: Grouping) {
        self.grouping = grouping;
        self.arrange();
    }

    /// Leaves out the cards that the user doesn't want to see.
    pub fn filter(&mut self, is_listed: impl Fn(&Item) -> bool) {
        self.hidden = self.phone.iter().flat_map(|p| &p.cards).filter(|c| !is_listed(c)).map(|c| c.key.clone()).collect();
        self.arrange();
    }

    pub fn apply(&mut self, message: Message, is_listed: impl Fn(&Item) -> bool) {
        match (message.kind.as_str(), message.key.clone()) {
            ("sync", _) => {
                let Some(keys) = &message.keys else { return };
                let showing: HashSet<&String> = keys.iter().collect();
                let mut gone: Vec<String> = self.phone.iter().map(|p| &p.key).chain(self.cleared.keys()).filter(|k| !showing.contains(k)).cloned().collect();
                gone.sort();
                gone.dedup();
                for key in gone {
                    self.gone(&key);
                }
            }
            ("icon", _) => {
                let (Some(pkg), Some(png)) = (&message.pkg, &message.png) else { return };
                // Without one, the card shows the app's first letter instead.
                let Some(icon) = Picture::from_base64(png) else { return };
                let icon = Rc::new(icon);
                for card in self.phone.iter_mut().flat_map(|p| &mut p.cards).filter(|c| c.pkg == *pkg) {
                    Rc::make_mut(card).icon = Some(icon.clone());
                }
                self.icons.insert(pkg.clone(), icon);
            }
            ("posted", Some(key)) => return self.post(key, message, is_listed),
            ("removed", Some(key)) => self.gone(&key),
            _ => return,
        }
        self.arrange();
    }

    /// Clears cards here. The phone clears a chat when none of its messages are left.
    pub fn clear(&mut self, unwanted: &[String]) {
        let mut finished: Vec<String> = vec![];
        for posted in &mut self.phone {
            let (gone, kept): (Vec<_>, Vec<_>) = posted.cards.drain(..).partition(|c| c.clearable && unwanted.contains(&c.key));
            posted.cards = kept;
            if gone.is_empty() {
                continue;
            }
            let memory = self.cleared.entry(posted.key.clone()).or_default();
            for card in gone {
                memory.messages.insert(card.key.clone());
                self.changes.push(Change::Removed(card.key.clone()));
            }
            if posted.cards.is_empty() {
                finished.push(posted.key.clone());
            }
        }

        // Without the notifications it sums up, a summary would be left behind on the phone.
        let leftover: Vec<String> = self
            .phone
            .iter()
            .filter(|p| p.message.summary && p.summary == Summary::Hidden && p.message.clearable)
            .filter(|s| self.phone.iter().any(|o| finished.contains(&o.key) && o.is_part_of(s)))
            .filter(|s| !self.phone.iter().any(|o| !finished.contains(&o.key) && o.is_part_of(s)))
            .map(|p| p.key.clone())
            .collect();
        finished.extend(leftover);

        let mut cleared = vec![];
        for key in &finished {
            let Some(index) = self.phone.iter().position(|p| p.key == *key) else { continue };
            let message = self.phone.remove(index).message;
            let memory = self.cleared.entry(key.clone()).or_default();
            memory.dismissed_at = Some(message.time);
            cleared.push((key.clone(), message.time));
            memory.read_up_to = message.messages.iter().flatten().map(|m| time_of(&message, m)).max().unwrap_or(0);
        }
        self.arrange();
        if !cleared.is_empty() {
            self.changes.push(Change::Cleared(cleared));
        }
    }

    pub fn clear_all(&mut self) {
        let all: Vec<String> = self.threads.iter().flat_map(|t| &t.items).map(|i| i.key.clone()).collect();
        self.clear(&all);
    }

    /// The phone is gone, so nobody can say when its calls stop ringing. It sends everything again when it's back.
    pub fn stop_ringing(&mut self) {
        for call in std::mem::take(&mut self.ringing) {
            self.gone(&call.phone_key);
        }
        self.arrange();
    }

    /// Takes cards away until later. They stay on the phone.
    pub fn snooze(&mut self, keys: &[String], until: i64) {
        for key in keys {
            self.snoozed.insert(key.clone(), until);
            self.changes.push(Change::Removed(key.clone()));
        }
        self.arrange();
    }

    /// Brings back what was snoozed until now.
    pub fn wake(&mut self, now: i64) {
        let due: Vec<String> = self.snoozed.iter().filter(|(_, until)| **until <= now).map(|(key, _)| key.clone()).collect();
        if due.is_empty() {
            return;
        }
        for key in &due {
            self.snoozed.remove(key);
        }
        self.arrange();
        // One pop-up per conversation is enough.
        let newest: Vec<_> = self.threads.iter().filter_map(|t| t.items.iter().find(|i| due.contains(&i.key)).cloned()).collect();
        self.changes.extend(newest.into_iter().map(Change::Alerted));
    }

    /// Shows summaries that are still alone after waiting.
    pub fn settle_summaries(&mut self) {
        self.needs_settling = false;
        for posted in self.phone.iter_mut().filter(|p| p.summary == Summary::Waiting) {
            posted.summary = Summary::Shown;
        }
        self.arrange();
        for posted in self.phone.iter_mut().filter(|p| p.summary == Summary::Shown && p.alerts_when_shown) {
            posted.alerts_when_shown = false;
            if let Some(card) = posted.cards.first() {
                self.changes.push(Change::Alerted(card.clone()));
            }
        }
    }

    fn post(&mut self, key: String, message: Message, is_listed: impl Fn(&Item) -> bool) {
        if let Some(memory) = self.cleared.get_mut(&key) {
            if let Some(dismissed_at) = memory.dismissed_at {
                if message.time <= dismissed_at {
                    // The phone hasn't heard that this was cleared, so say it again.
                    self.changes.push(Change::Cleared(vec![(key, dismissed_at)]));
                    return;
                }
                memory.dismissed_at = None;
            }
        }
        let index = self.phone.iter().position(|p| p.key == key).unwrap_or_else(|| {
            self.phone.push(Posted { key: key.clone(), ..Default::default() });
            self.phone.len() - 1
        });

        let did_ring = self.phone[index].cards.iter().any(|c| c.call.is_some());
        let mut before: HashMap<String, Rc<Item>> = self.phone[index].cards.drain(..).map(|c| (c.key.clone(), c)).collect();
        let memory = self.cleared.get(&key);
        let photo = message.photo.as_deref().and_then(Picture::from_base64).map(Rc::new);
        let mut news = None;
        let mut cards = vec![];
        for (card_key, chat) in cards_for(&key, &message) {
            if let (Some(chat), Some(memory)) = (chat, memory) {
                if time_of(&message, chat) <= memory.read_up_to || memory.messages.contains(&card_key) {
                    continue;
                }
            }
            let mut card = describe(&card_key, &key, &message, chat);
            card.icon = self.icons.get(&card.pkg).cloned();
            card.photo = photo.clone();
            let old = before.remove(&card_key);
            let is_new = old.is_none();
            let changed = old.is_none_or(|old| old.says() != card.says());
            let card = Rc::new(card);
            if is_new || (changed && chat.is_none() && !message.alert_once) {
                news = Some(card.clone());
            }
            if !is_listed(&card) {
                self.hidden.insert(card_key);
            } else {
                self.hidden.remove(&card_key);
            }
            cards.insert(0, card); // Newest first.
        }
        let (alert, initial, ongoing, summary) = (message.alert, message.initial, message.ongoing, message.summary);
        let posted = &mut self.phone[index];
        posted.cards = cards;
        posted.message = message;

        self.arrange();
        self.changes.extend(before.into_keys().map(Change::Removed));
        let rings = self.phone[index].cards.first().filter(|c| c.call.is_some()).cloned();
        match (did_ring, &rings) {
            // Also when the phone connects in the middle of it.
            (false, Some(card)) if alert => self.changes.push(Change::Rings(card.clone())),
            (true, Some(card)) => self.changes.push(Change::StillRings(card.clone())),
            (true, None) => self.changes.extend(self.phone[index].cards.first().map(|c| Change::StopsRinging(c.key.clone()))),
            _ => {}
        }

        let Some(news) = news.filter(|n| !n.is_empty()) else { return };
        if initial {
            return;
        }
        if !summary {
            self.changes.push(Change::Arrived(news.clone()));
        }
        if !alert || ongoing || rings.is_some() || did_ring {
            return;
        }
        let posted = &mut self.phone[index];
        if !summary || posted.summary == Summary::Shown {
            self.changes.push(Change::Alerted(news));
        } else {
            posted.alerts_when_shown = posted.summary == Summary::Waiting;
        }
    }

    /// The phone no longer has it.
    fn gone(&mut self, key: &str) {
        if let Some(index) = self.phone.iter().position(|p| p.key == key) {
            let posted = self.phone.remove(index);
            self.changes.extend(posted.cards.iter().map(|c| Change::Removed(c.key.clone())));
        }
        if let Some(memory) = self.cleared.get_mut(key) {
            memory.dismissed_at = None;
            memory.messages.clear();
            if memory.read_up_to == 0 {
                self.cleared.remove(key);
            }
        }
    }

    fn arrange(&mut self) {
        self.sort_out_summaries();

        let mut visible: Vec<Rc<Item>> = self
            .phone
            .iter()
            .filter(|p| !p.message.summary || p.summary == Summary::Shown)
            .flat_map(|p| &p.cards)
            .filter(|c| !c.is_empty() && !self.hidden.contains(&c.key) && !self.snoozed.contains_key(&c.key))
            .cloned()
            .collect();
        visible.sort_by_key(|c| std::cmp::Reverse(c.posted_at));

        (self.ringing, self.ongoing) = visible.iter().filter(|c| c.ongoing).cloned().partition(|c| c.call.is_some());
        self.threads.clear();
        for card in visible.into_iter().filter(|c| !c.ongoing) {
            let id = match (self.grouping, &card.conversation) {
                (Grouping::Off, _) => card.key.clone(),
                (Grouping::Conversation, Some(conversation)) => format!("{}|{conversation}", card.pkg),
                _ => card.pkg.clone(),
            };
            match self.threads.iter_mut().find(|t| t.id == id) {
                Some(thread) => thread.items.push(card),
                None => self.threads.push(Thread { id, items: vec![card], is_open: false }),
            }
        }
        for thread in &mut self.threads {
            thread.is_open = thread.items.len() > 1 && self.open.contains(&thread.id);
        }
        // A stack that has shrunk to one card closes, so it doesn't spring open later.
        self.open.retain(|id| self.threads.iter().any(|t| t.id == *id && t.is_open));

        // Forget what's no longer on the phone.
        let exists = |key: &String| self.phone.iter().any(|p| p.cards.iter().any(|c| c.key == *key));
        self.hidden.retain(exists);
        self.snoozed.retain(|key, _| exists(key));
    }

    /// Android adds a summary above bundled notifications. It repeats what they say, so it only
    /// shows when it has been alone for a moment.
    fn sort_out_summaries(&mut self) {
        for index in 0..self.phone.len() {
            let summary = &self.phone[index];
            if !summary.message.summary {
                continue;
            }
            let has_parts = self.phone.iter().any(|p| p.is_part_of(summary));
            let summary = &mut self.phone[index];
            if has_parts {
                summary.summary = Summary::Hidden;
                summary.alerts_when_shown = false;
            } else if summary.summary == Summary::Hidden {
                summary.summary = Summary::Waiting;
                self.needs_settling = true;
            }
        }
    }
}

/// When a chat message was sent, or when it was posted if the app doesn't say.
fn time_of(message: &Message, chat: &ChatMessage) -> i64 {
    if chat.time > 0 { chat.time } else { message.time }
}

/// The cards that a notification becomes, oldest first, with a key that stays the same on updates.
fn cards_for<'a>(key: &str, message: &'a Message) -> Vec<(String, Option<&'a ChatMessage>)> {
    let mut chats: Vec<&ChatMessage> = message.messages.iter().flatten().collect();
    if chats.is_empty() {
        return vec![(key.into(), None)];
    }
    chats.sort_by_key(|m| time_of(message, m));
    let mut seen = HashSet::new();
    chats
        .into_iter()
        .map(|chat| {
            let mut card_key = format!("{key}|{}|{}", chat.time, chat.text);
            while !seen.insert(card_key.clone()) {
                card_key.push('+'); // "ok" twice in the same second.
            }
            (card_key, Some(chat))
        })
        .collect()
}

fn describe(key: &str, phone_key: &str, message: &Message, chat: Option<&ChatMessage>) -> Item {
    let trimmed = |text: &Option<String>| text.as_deref().unwrap_or("").trim().to_owned();
    let pkg = message.pkg.clone().unwrap_or_default();
    let mut item = Item {
        key: key.into(),
        phone_key: phone_key.into(),
        app: message.app.clone().unwrap_or_else(|| pkg.clone()),
        pkg,
        title: trimmed(&message.title),
        text: trimmed(&message.text),
        posted_at: message.time,
        call: message.call,
        ongoing: message.ongoing || message.call.is_some(),
        clearable: message.clearable && message.call.is_none(),
        ..Default::default()
    };
    if item.call.is_some() && item.text.is_empty() {
        item.text = "Incoming call".into(); // The app leaves it to Android to say so.
    }
    if let Some(chat) = chat {
        let name = trimmed(&message.conversation);
        let name = without_count(&name, message.messages.as_ref().map_or(0, Vec::len));
        (item.title, item.text) = (chat.sender.trim().into(), chat.text.trim().into());
        item.subtitle = if name == item.title { String::new() } else { name.into() };
        item.conversation = Some(message.thread.clone().unwrap_or_else(|| phone_key.into()));
        item.posted_at = time_of(message, chat);
    }
    item
}

/// Some apps write "Family (3 messages)". The stack already shows how many there are.
fn without_count(name: &str, messages: usize) -> &str {
    let Some((before, inside)) = name.strip_suffix(')').and_then(|n| n.rsplit_once('(')) else { return name };
    let digits = inside.chars().take_while(|c| c.is_numeric()).count();
    let rest: String = inside.chars().skip(digits).collect();
    let number = inside.chars().take(digits).try_fold(0usize, |n, c| Some(n * 10 + digit(c)?));
    let is_count = (1..=4).contains(&digits) && rest.starts_with(char::is_whitespace) && !rest.trim().is_empty() && !rest.contains(')');
    match number {
        Some(number) if is_count && number >= messages.max(2) => before.trim_end(),
        _ => name,
    }
}

/// Reads a digit in any common script, such as "৩".
fn digit(c: char) -> Option<usize> {
    const ZEROS: [u32; 15] =
        [0x30, 0x660, 0x6F0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xE50, 0x1040, 0xFF10];
    ZEROS.iter().find(|zero| (**zero..**zero + 10).contains(&(c as u32))).map(|zero| (c as u32 - zero) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: &Item) -> bool {
        true
    }

    fn plain(key: &str, pkg: &str, title: &str, time: i64) -> Message {
        Message {
            kind: "posted".into(),
            key: Some(key.into()),
            pkg: Some(pkg.into()),
            app: Some(pkg.into()),
            title: Some(title.into()),
            text: Some("text".into()),
            group: Some(pkg.into()),
            time,
            clearable: true,
            alert: true,
            ..Default::default()
        }
    }

    fn chat(key: &str, messages: &[(&str, &str, i64)]) -> Message {
        Message {
            thread: Some(key.into()),
            time: messages.last().unwrap().2,
            messages: Some(messages.iter().map(|(sender, text, time)| ChatMessage { sender: (*sender).into(), text: (*text).into(), time: *time }).collect()),
            ..plain(key, "wa", "", 0)
        }
    }

    fn summary(key: &str, pkg: &str) -> Message {
        Message { summary: true, ..plain(key, pkg, "3 new messages", 5) }
    }

    fn alerts(store: &mut Store) -> Vec<String> {
        store.take_changes().into_iter().filter_map(|c| if let Change::Alerted(i) = c { Some(i.text.clone()) } else { None }).collect()
    }

    fn dismissed(store: &mut Store) -> Vec<String> {
        store.take_changes().into_iter().flat_map(|c| if let Change::Cleared(gone) = c { gone } else { vec![] }).map(|(key, _)| key).collect()
    }

    fn shape(store: &Store) -> Vec<usize> {
        store.threads.iter().map(|t| t.items.len()).collect()
    }

    #[test]
    fn one_stack_per_conversation() {
        let mut s = Store::default();
        s.set_grouping(Grouping::Conversation);
        s.apply(chat("sam", &[("Sam", "a", 1), ("Sam", "b", 2)]), all);
        s.apply(chat("lee", &[("Lee", "c", 3)]), all);
        s.apply(plain("m1", "mail", "x", 4), all);
        s.apply(plain("m2", "mail", "y", 5), all);
        assert_eq!(shape(&s), [2, 1, 2]);
        assert_eq!(s.all().iter().map(|i| i.posted_at).collect::<Vec<_>>(), [5, 4, 3, 2, 1]);
        assert_eq!(s.count(), 5);
        s.set_grouping(Grouping::App);
        assert_eq!(shape(&s), [2, 3]);
        s.set_grouping(Grouping::Off);
        assert_eq!(shape(&s), [1; 5]);
    }

    #[test]
    fn only_new_messages_alert() {
        let mut s = Store::default();
        s.apply(chat("sam", &[("Sam", "a", 1)]), all);
        assert_eq!(alerts(&mut s), ["a"]);
        s.apply(chat("sam", &[("Sam", "a", 1)]), all);
        assert!(alerts(&mut s).is_empty());
        s.apply(chat("sam", &[("Sam", "a", 1), ("Sam", "b", 2)]), all);
        assert_eq!(alerts(&mut s), ["b"]);
        s.apply(Message { initial: true, ..plain("m", "mail", "x", 1) }, all);
        s.apply(Message { ongoing: true, ..plain("o", "music", "x", 1) }, all);
        s.apply(Message { alert: false, ..plain("q", "quiet", "x", 1) }, all);
        assert!(alerts(&mut s).is_empty());
        assert_eq!(s.ongoing.len(), 1);
    }

    #[test]
    fn summary_waits_and_hides() {
        let mut s = Store::default();
        s.apply(summary("s", "mail"), all);
        assert!(s.needs_settling && s.is_empty());
        s.apply(plain("m1", "mail", "x", 4), all);
        s.settle_summaries();
        assert_eq!(shape(&s), [1]);
        assert_eq!(alerts(&mut s), ["text"]);
        // Clearing the last one takes the summary with it.
        s.clear(&["m1".into()]);
        assert_eq!(dismissed(&mut s), ["m1", "s"]);
    }

    #[test]
    fn lonely_summary_shows() {
        let mut s = Store::default();
        s.apply(summary("s", "mail"), all);
        s.settle_summaries();
        assert_eq!(shape(&s), [1]);
        assert_eq!(alerts(&mut s).len(), 1);
    }

    #[test]
    fn clearing_one_message_keeps_the_chat() {
        let mut s = Store::default();
        s.apply(chat("sam", &[("Sam", "a", 1), ("Sam", "b", 2)]), all);
        let key = s.threads[0].items[1].key.clone();
        s.clear(&[key]);
        assert!(dismissed(&mut s).is_empty());
        s.apply(chat("sam", &[("Sam", "a", 1), ("Sam", "b", 2), ("Sam", "c", 3)]), all);
        assert_eq!(s.threads[0].items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["c", "b"]);
        s.clear_all();
        assert_eq!(dismissed(&mut s), ["sam"]);
        // The app repeats the old ones with the next message.
        s.apply(Message { kind: "removed".into(), key: Some("sam".into()), ..Default::default() }, all);
        s.apply(chat("sam", &[("Sam", "b", 2), ("Sam", "c", 3), ("Sam", "d", 4)]), all);
        assert_eq!(shape(&s), [1]);
    }

    #[test]
    fn clears_again_if_the_phone_missed_it() {
        let mut s = Store::default();
        s.apply(plain("m", "mail", "x", 4), all);
        s.clear_all();
        s.take_changes();
        s.apply(plain("m", "mail", "x", 4), all);
        assert!(s.is_empty());
        assert_eq!(dismissed(&mut s), ["m"]);
        s.apply(plain("m", "mail", "newer", 5), all);
        assert_eq!(shape(&s), [1]);
    }

    #[test]
    fn ongoing_is_never_cleared() {
        let mut s = Store::default();
        s.apply(Message { clearable: false, ..plain("m", "mail", "x", 4) }, all);
        s.clear_all();
        assert_eq!(shape(&s), [1]);
    }

    #[test]
    fn sync_removes_what_is_gone() {
        let mut s = Store::default();
        s.apply(plain("a", "x", "x", 4), all);
        s.apply(plain("b", "y", "x", 5), all);
        s.apply(Message { kind: "sync".into(), keys: Some(vec!["b".into()]), ..Default::default() }, all);
        assert_eq!(s.threads[0].items[0].key, "b");
        assert_eq!(shape(&s), [1]);
    }

    #[test]
    fn calls_ring_until_they_are_answered() {
        fn ringing(store: &mut Store) -> Vec<&'static str> {
            let name = |c| match c {
                Change::Rings(_) => Some("rings"),
                Change::StillRings(_) => Some("still rings"),
                Change::StopsRinging(_) => Some("stops"),
                Change::Removed(_) => Some("removed"),
                Change::Alerted(_) => Some("alerted"),
                _ => None,
            };
            store.take_changes().into_iter().filter_map(name).collect()
        }
        let call = |call| Message { call, text: None, ongoing: true, ..plain("c", "dialer", "Sam", 4) };
        let mut s = Store::default();
        s.apply(call(Some(Call::default())), all);
        assert_eq!(ringing(&mut s), ["rings"]);
        assert_eq!((s.ringing[0].text.as_str(), s.can_clear(), s.count()), ("Incoming call", false, 0));
        s.apply(call(Some(Call { silenced: true, ..Default::default() })), all);
        assert_eq!(ringing(&mut s), ["still rings"]);
        s.apply(Message { title: Some("Sam, 0:01".into()), ..call(None) }, all);
        assert_eq!(ringing(&mut s), ["stops"], "an answered call doesn't pop up again");
        assert_eq!((s.ringing.len(), s.ongoing.len()), (0, 1));
        s.apply(Message { kind: "removed".into(), key: Some("c".into()), ..Default::default() }, all);
        assert_eq!(ringing(&mut s), ["removed"]);

        // The phone connects while it rings, and then the connection breaks.
        s.apply(Message { initial: true, ..call(Some(Call::default())) }, all);
        assert_eq!(ringing(&mut s), ["rings"]);
        s.stop_ringing();
        assert_eq!(ringing(&mut s), ["removed"]);
        assert!(s.is_empty());
        s.apply(Message { initial: true, ..call(Some(Call::default())) }, all);
        assert_eq!(ringing(&mut s), ["rings"], "it comes back with the phone");

        // Do Not Disturb on the phone keeps the call quiet there.
        let mut s = Store::default();
        s.apply(Message { alert: false, ..call(Some(Call::default())) }, all);
        assert!(ringing(&mut s).is_empty());
    }

    #[test]
    fn snoozed_cards_come_back_once() {
        let mut s = Store::default();
        s.apply(chat("sam", &[("Sam", "a", 1), ("Sam", "b", 2)]), all);
        let keys: Vec<_> = s.threads[0].items.iter().map(|i| i.key.clone()).collect();
        s.take_changes();
        s.snooze(&keys, 100);
        assert!(s.is_empty());
        s.wake(99);
        assert!(s.is_empty());
        s.wake(100);
        assert_eq!(shape(&s), [2]);
        assert_eq!(alerts(&mut s), ["b"]);
    }

    #[test]
    fn filtered_cards_stay_out() {
        let mut s = Store::default();
        let no_mail = |i: &Item| i.pkg != "mail";
        s.apply(plain("a", "mail", "x", 4), no_mail);
        assert!(s.is_empty());
        s.filter(all);
        assert_eq!(shape(&s), [1]);
        s.filter(no_mail);
        assert!(s.is_empty());
    }

    #[test]
    fn counts_in_names() {
        assert_eq!(without_count("Family (3 messages)", 3), "Family");
        assert_eq!(without_count("পরিবার (৩ টি বার্তা)", 3), "পরিবার");
        assert_eq!(without_count("Class (2 groups)", 3), "Class (2 groups)");
        assert_eq!(without_count("Trip (2026)", 3), "Trip (2026)");
        assert_eq!(without_count("Trip", 3), "Trip");
    }
}
