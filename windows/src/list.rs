//! Places cards and headings, and moves everything with springs: stacks open and close, cards make
//! room for new ones, and a card follows the pointer when it's swiped.

use crate::card::{CardView, Face};
use crate::gfx::{Canvas, Font, Rect, Stamp, TextStyle, fade, text};
use crate::glass::{Look, Panes};
use crate::settings::Animation;
use crate::spot::{Hit, Spot};
use crate::spring::{Motion, Spring};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Card(String),
    Thread(String),
    Label(String),
}

/// A part of the list: an optional heading, then cards.
pub struct Section {
    /// What it is, and the text to show.
    pub heading: Option<(Key, String)>,
    pub cards: Vec<CardView>,
    /// Shows the first card on top of the others instead of one below the other.
    pub is_stack: bool,
}

/// How pop-ups come and go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entrance {
    pub animation: Animation,
    /// Where they come from: -1 is left or above, 1 is right or below.
    pub x: f64,
    pub y: f64,
    /// They come out of the middle of the screen, so they have to fade in on the way.
    pub fades: bool,
}

const TOP: f64 = 6.0;
const GAP: f64 = 10.0;
/// How far each card in a stack sticks out under the one above.
const PEEK: f64 = 9.0;
const PEEK_SHRINK: f64 = 0.06;
const STACK_DEPTH: usize = 3;
const HEADING: f64 = 28.0;

const DRAG_START: f64 = 6.0;
const OPEN_DISTANCE: f64 = 88.0;
/// Seconds that a released card would keep moving.
const GLIDE: f64 = 0.18;
const TOUCHPAD_PAUSE: Duration = Duration::from_millis(120);

struct Entry {
    key: Key,
    view: Option<CardView>,
    heading: String,
    x: Spring,
    y: Spring,
    /// Extra way up or down while coming or going.
    shift: Spring,
    height: Spring,
    scale: Spring,
    opacity: Spring,
    content: Spring,
    is_new: bool,
    is_leaving: bool,
    /// The side it was swiped to: -1 for left, 1 for right, 0 if it wasn't.
    swiped_to: i32,
    order: usize,
    is_top: bool,
    face: Option<Face>,
    stamp: Option<Stamp>,
}

impl Entry {
    fn new(key: Key) -> Self {
        Self {
            key,
            view: None,
            heading: String::new(),
            x: Spring::new(0.0),
            y: Spring::new(0.0),
            shift: Spring::new(0.0),
            height: Spring::new(0.0),
            scale: Spring::fine(1.0),
            opacity: Spring::fine(0.0).calm(),
            content: Spring::fine(1.0).calm().response(0.28),
            is_new: true,
            is_leaving: false,
            swiped_to: 0,
            order: 0,
            is_top: true,
            face: None,
            stamp: None,
        }
    }

    fn full_height(&self) -> f64 {
        self.face.as_ref().map_or(HEADING, |f| f.height as f64)
    }

    fn springs(&mut self) -> [&mut Spring; 7] {
        [&mut self.x, &mut self.y, &mut self.shift, &mut self.height, &mut self.scale, &mut self.opacity, &mut self.content]
    }

    fn step(&mut self, seconds: f64, motion: Motion) -> bool {
        // Every spring has to move, so no short-circuiting here.
        self.springs().into_iter().fold(false, |moving, spring| spring.step(seconds, motion) | moving)
    }

    fn is_moving(&self) -> bool {
        [&self.x, &self.y, &self.shift, &self.height, &self.scale, &self.opacity, &self.content].iter().any(|s| !s.is_resting())
    }

    fn start(&mut self, y: f64, height: f64, opacity: f64, scale: f64) {
        self.is_new = false;
        self.y.jump(y);
        self.height.jump(height);
        self.opacity.jump(opacity);
        self.scale.jump(scale);
    }

    /// Comes back if it was on its way out.
    fn stay(&mut self) {
        if self.is_leaving {
            (self.is_leaving, self.swiped_to) = (false, 0);
            (self.x.target, self.shift.target, self.opacity.response) = (0.0, 0.0, 0.42);
        }
    }

    fn card(&self) -> Option<&str> {
        match &self.key {
            Key::Card(key) => Some(key),
            _ => None,
        }
    }
}

struct Swipe {
    card: String,
    clearable: bool,
    together: Vec<Key>,
    start: f64,
    offset: f64,
    is_dragging: bool,
    began: Instant,
    track: Vec<(f64, f64)>,
}

impl Swipe {
    /// Units per second just now. 0 if the pointer rested before letting go.
    fn speed(&self) -> f64 {
        // Long enough that one late frame doesn't matter.
        const SPEED_TIME: f64 = 0.1;
        let now = self.began.elapsed().as_secs_f64();
        let recent: Vec<_> = self.track.iter().filter(|(time, _)| now - time <= SPEED_TIME).collect();
        match (recent.first(), recent.last()) {
            (Some(first), Some(last)) if recent.len() > 1 => (last.1 - first.1) / (now - first.0).max(0.001),
            _ => 0.0,
        }
    }
}

pub struct CardList {
    entries: Vec<Entry>,
    sections: Vec<Section>,
    extent: Spring,
    pressed: Option<(String, f64, f64)>,
    swipe: Option<Swipe>,
    touchpad_until: Option<Instant>,
    /// Everything is in one closed stack. Clearing that needs a second press, because it's a lot at once.
    is_pile: bool,
    /// Where the closed stack was when it opened, so that the cards in it come out from there.
    source: Option<(f64, f64)>,
    look: Option<Look>,
    /// Where the cards are in the window.
    pub left: f64,
    pub width: f64,
    /// Set for pop-ups. Without it, this is the widget's own list.
    pub entrance: Option<Entrance>,
    /// Pop-ups at the bottom of the screen grow upwards from here.
    pub bottom: Option<f64>,
    /// The thread whose × was pressed once, and how far the button has opened.
    pub asking: Option<(String, f64)>,
    pub motion: Motion,
}

impl CardList {
    pub fn new() -> Self {
        Self {
            entries: vec![],
            sections: vec![],
            extent: Spring::new(0.0).calm(),
            pressed: None,
            swipe: None,
            touchpad_until: None,
            is_pile: false,
            source: None,
            look: None,
            left: 20.0,
            width: 356.0,
            entrance: None,
            bottom: None,
            asking: None,
            motion: Motion::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn height(&self) -> f64 {
        self.extent.target
    }

    /// From the top of the first card to the bottom of the last one. None without any cards.
    pub fn cards_height(&self) -> Option<f64> {
        let last = self.sections.last()?;
        let below = if last.heading.is_some() { GAP * 1.5 } else { GAP };
        Some(self.extent.target - 2.0 * TOP - below)
    }

    pub fn show(&mut self, sections: Vec<Section>, is_pile: bool) {
        let top = self.sections.iter().find(|s| s.is_stack).and_then(|s| s.cards.first()).and_then(|c| self.card_index(c));
        self.source = top.filter(|_| self.is_pile && !is_pile).map(|i| (self.entries[i].y.value, self.entries[i].height.value));
        self.is_pile = is_pile;
        let mut keep: Vec<(Key, Option<CardView>, String)> = vec![];
        for section in &sections {
            if let Some((key, text)) = &section.heading {
                keep.push((key.clone(), None, text.clone()));
            }
            // The rest of a closed stack is invisible, so it isn't created until the stack opens.
            let count = if section.is_stack { STACK_DEPTH } else { usize::MAX };
            keep.extend(section.cards.iter().take(count).map(|c| (Key::Card(c.key.clone()), Some(c.clone()), String::new())));
        }
        self.sections = sections;

        for index in 0..self.entries.len() {
            if !keep.iter().any(|(key, ..)| *key == self.entries[index].key) {
                self.leave(index);
            }
        }
        for (key, view, heading) in keep {
            let index = self.entries.iter().position(|e| e.key == key).unwrap_or_else(|| {
                // Otherwise finishing the swipe could clear a message that only just arrived.
                self.cancel_swipe();
                self.entries.push(Entry::new(key));
                self.entries.len() - 1
            });
            let entry = &mut self.entries[index];
            entry.stay();
            if entry.view != view || entry.heading != heading {
                (entry.view, entry.heading, entry.face, entry.stamp) = (view, heading, None, None);
            }
        }
        self.place_all();
        self.source = None;
    }

    /// Measures and draws everything again, after the look or the width has changed.
    pub fn restyle(&mut self, look: &Look) {
        self.look = Some(look.clone());
        self.forget_drawings();
        for entry in &mut self.entries {
            entry.face = None;
        }
        self.place_all();
    }

    /// The drawings belong to a window's surface, so they go with it.
    pub fn forget_drawings(&mut self) {
        for entry in &mut self.entries {
            entry.stamp = None;
        }
    }

    /// Lets the cards rise into place, for when the window opens.
    pub fn play_entrance(&mut self) {
        if !self.motion.is_on {
            return;
        }
        for entry in self.entries.iter_mut().filter(|e| !e.is_leaving) {
            entry.y.set(entry.y.target + 24.0 + (entry.y.target * 0.12).min(80.0));
            entry.opacity.set(0.0);
            entry.scale.set(entry.scale.target * 0.94);
        }
    }

    /// Returns false once everything is at rest.
    pub fn step(&mut self, seconds: f64) -> bool {
        let motion = self.motion;
        let mut moving = self.extent.step(seconds, motion) | self.touchpad_until.is_some();
        for entry in &mut self.entries {
            moving |= entry.step(seconds, motion);
        }
        self.entries.retain(|e| !(e.is_leaving && (!e.is_moving() || e.opacity.value < 0.01)));
        if let Some(swipe) = &self.swipe {
            let parts = || self.entries.iter().filter(|e| swipe.together.contains(&e.key));
            if parts().next().is_none() || (!swipe.is_dragging && parts().all(|e| e.x.is_resting() && e.x.value == 0.0)) {
                self.swipe = None;
            }
        }
        moving
    }

    pub fn is_moving(&self) -> bool {
        !self.extent.is_resting() || self.touchpad_until.is_some() || self.entries.iter().any(|e| e.is_moving() || e.is_leaving)
    }

    // Placing

    fn index(&self, key: &Key) -> Option<usize> {
        self.entries.iter().position(|e| e.key == *key)
    }

    fn card_index(&self, card: &CardView) -> Option<usize> {
        self.entries.iter().position(|e| e.card() == Some(&card.key))
    }

    /// Decides where everything belongs. The springs take it there.
    fn place_all(&mut self) {
        let Some(look) = self.look.take() else { return };
        for entry in &mut self.entries {
            if let (Some(view), None) = (&entry.view, &entry.face) {
                entry.face = Some(Face::new(view, &look, self.width as f32));
            }
        }
        self.look = Some(look);

        let sections = std::mem::take(&mut self.sections);
        let mut y = TOP;
        let mut order = 0;
        for section in &sections {
            if let Some(index) = section.heading.as_ref().and_then(|(key, _)| self.index(key)) {
                self.place(index, &mut order, y, HEADING, 1.0, 1.0, true);
                y += HEADING + GAP;
            }
            y = if section.is_stack { self.place_stack(section, &mut order, y) } else { self.place_cards(section, &mut order, y) };
            if section.heading.is_some() {
                y += GAP / 2.0;
            }
        }
        self.sections = sections;
        self.extent.target = y + TOP;
        if self.extent.target > self.extent.value {
            self.extent.jump(y + TOP); // Grows at once, so nothing is cut off, but shrinks with the cards.
        }
    }

    fn place_cards(&mut self, section: &Section, order: &mut usize, mut y: f64) -> f64 {
        // A card that was hidden in the closed stack comes out from behind the first one.
        let first = match &section.heading {
            Some((Key::Thread(_), _)) => section.cards.first().and_then(|c| self.card_index(c)).filter(|i| !self.entries[*i].is_new),
            _ => None,
        };
        for card in &section.cards {
            let Some(index) = self.card_index(card) else { continue };
            let height = self.entries[index].full_height();
            let place = self.bottom.map_or(y, |bottom| bottom - y - height);
            if self.entries[index].is_new {
                if let Some(entrance) = self.entrance {
                    self.enter(index, entrance, place, height);
                } else if let Some(first) = first.filter(|first| *first != index) {
                    let (from, from_height) = (self.entries[first].y.value, self.entries[first].height.value);
                    let depth = (STACK_DEPTH - 1) as f64;
                    self.entries[index].start(from + depth * PEEK, from_height, 0.0, 1.0 - depth * PEEK_SHRINK);
                }
            }
            self.place(index, order, place, height, 1.0, 1.0, true);
            y += height + GAP;
        }
        y
    }

    /// A pop-up arrives.
    fn enter(&mut self, index: usize, entrance: Entrance, y: f64, height: f64) {
        let travel = self.travel(entrance, y, height);
        let entry = &mut self.entries[index];
        match entrance.animation {
            Animation::Slide => {
                entry.start(y, height, if entrance.fades { 0.0 } else { 1.0 }, 1.0);
                entry.x.set(travel.0);
                entry.shift.set(travel.1);
            }
            Animation::Pop => entry.start(y, height, 0.0, 0.6),
            Animation::Drop => {
                entry.start(y, height, 0.0, 1.0);
                entry.shift.set(if self.bottom.is_some() { 70.0 } else { -70.0 });
            }
            Animation::Fade => entry.start(y, height, 0.0, 1.0),
            Animation::Off => entry.start(y, height, 1.0, 1.0),
        }
    }

    /// How far it is to the place outside the screen.
    fn travel(&self, entrance: Entrance, y: f64, height: f64) -> (f64, f64) {
        if entrance.fades {
            return (entrance.x * 120.0, entrance.y * 90.0);
        }
        let down = self.bottom.map_or(y + height + 60.0, |bottom| bottom - y + 60.0);
        (entrance.x * (self.width + 2.0 * self.left.max(20.0)), entrance.y * down)
    }

    fn place_stack(&mut self, section: &Section, order: &mut usize, y: f64) -> f64 {
        let Some(height) = section.cards.first().and_then(|c| self.card_index(c)).map(|i| self.entries[i].full_height()) else { return y };
        for (i, card) in section.cards.iter().enumerate() {
            // Cards deeper down have no entry, unless the stack is just closing.
            let Some(index) = self.card_index(card) else { continue };
            let depth = i.min(STACK_DEPTH - 1) as f64;
            let scale = 1.0 - depth * PEEK_SHRINK;
            let opacity = [1.0, 0.92, 0.7].get(i).copied().unwrap_or(0.0);
            self.place(index, order, y + height + depth * PEEK - height * scale, height, scale, opacity, i == 0);
        }
        y + height + (section.cards.len() - 1).min(STACK_DEPTH - 1) as f64 * PEEK + GAP
    }

    #[allow(clippy::too_many_arguments)]
    fn place(&mut self, index: usize, order: &mut usize, y: f64, height: f64, scale: f64, opacity: f64, is_top: bool) {
        let is_pressed = self.swipe.is_none() && self.pressed.as_ref().is_some_and(|(card, ..)| self.entries[index].card() == Some(card));
        let entry = &mut self.entries[index];
        let depth = (STACK_DEPTH - 1) as f64;
        if let (true, Some((from, from_height))) = (entry.is_new, self.source) {
            entry.start(from + depth * PEEK, from_height, 0.0, 1.0 - depth * PEEK_SHRINK);
        } else if entry.is_new {
            // Something new drops in from slightly above, but not from outside the list, where it's cut off.
            entry.start((y - 26.0).max(TOP), height, 0.0, scale * 0.9);
        }
        entry.y.target = y.round();
        entry.height.target = height;
        entry.scale.target = if is_pressed { scale * 0.97 } else { scale };
        entry.opacity.target = opacity;
        entry.content.target = if is_top { 1.0 } else { 0.0 };
        (entry.is_top, entry.order) = (is_top, *order);
        *order += 1;
    }

    fn leave(&mut self, index: usize) {
        if self.entries[index].is_leaving {
            return;
        }
        let (width, travel) = (self.width, self.entrance.map(|e| (e, self.travel(e, self.entries[index].y.target, self.entries[index].height.target))));
        let entry = &mut self.entries[index];
        entry.is_leaving = true;
        entry.opacity.response = 0.3;
        if entry.swiped_to != 0 {
            entry.x.target = entry.swiped_to as f64 * (width + 60.0);
            entry.opacity.target = 0.0;
            entry.opacity.response = 0.4;
            return;
        }
        match travel {
            Some((e, (x, y))) if e.animation == Animation::Slide => {
                (entry.x.target, entry.shift.target) = (x, y);
                if e.fades {
                    entry.opacity.target = 0.0;
                }
            }
            Some((e, _)) if e.animation == Animation::Off => entry.opacity.jump(0.0),
            Some((e, _)) if e.animation == Animation::Drop => {
                entry.shift.target = if self.bottom.is_some() { 50.0 } else { -50.0 };
                entry.opacity.target = 0.0;
            }
            _ => {
                entry.scale.target *= 0.86;
                entry.opacity.target = 0.0;
            }
        }
    }

    // Swiping. Places are in the list, without scrolling.

    fn card_at(&self, x: f64, y: f64) -> Option<usize> {
        (0..self.entries.len())
            .filter(|i| {
                let e = &self.entries[*i];
                let left = self.left + e.x.value;
                e.card().is_some() && e.is_top && !e.is_leaving && x >= left && x < left + self.width && y >= e.y.value && y < e.y.value + e.height.value
            })
            .min_by_key(|i| self.entries[*i].order)
    }

    /// Returns true if the press only closed an open card.
    pub fn press(&mut self, x: f64, y: f64) -> bool {
        let card = self.card_at(x, y);
        let mut is_used = false;
        if let Some(open) = self.swipe.as_ref().filter(|s| !s.is_dragging) {
            let is_open = self.entries.iter().any(|e| open.together.contains(&e.key) && !e.is_leaving && e.x.target != 0.0);
            if is_open {
                // The open card itself can also be dragged further.
                is_used = true;
                if card.is_none_or(|c| !open.together.contains(&self.entries[c].key)) {
                    self.close_swipe();
                }
            }
        }
        self.pressed = card.and_then(|c| self.entries[c].card().map(|key| (key.to_owned(), x, y)));
        self.place_all();
        is_used
    }

    /// The pointer moves while it's down. Returns true while it's swiping a card.
    pub fn drag(&mut self, x: f64, y: f64) -> bool {
        let Some((card, from_x, from_y)) = self.pressed.clone() else { return false };
        let (dx, dy) = (x - from_x, y - from_y);
        if !self.swipe.as_ref().is_some_and(|s| s.is_dragging) {
            if dx.abs() < DRAG_START || dx.abs() < dy.abs() {
                return false;
            }
            self.start_swipe(&card);
        }
        self.move_swipe(dx);
        true
    }

    /// Returns the card that was swiped away, if it was.
    pub fn release(&mut self) -> Option<String> {
        self.pressed.take()?;
        let result = if self.swipe.as_ref().is_some_and(|s| s.is_dragging) {
            self.release_swipe()
        } else {
            self.close_swipe();
            None
        };
        self.place_all();
        result
    }

    /// A two-finger swipe on a touchpad.
    pub fn swipe_sideways(&mut self, x: f64, y: f64, distance: f64) {
        if !self.swipe.as_ref().is_some_and(|s| s.is_dragging) {
            let Some(card) = self.card_at(x, y).and_then(|i| self.entries[i].card().map(str::to_owned)) else { return };
            self.start_swipe(&card);
        }
        let offset = self.swipe.as_ref().map_or(0.0, |s| s.offset);
        self.move_swipe(offset - distance);
        self.touchpad_until = Some(Instant::now() + TOUCHPAD_PAUSE);
    }

    /// Whether the touchpad swipe has ended, and what it swiped away.
    pub fn finish_touchpad(&mut self) -> Option<String> {
        if self.touchpad_until.is_some_and(|until| Instant::now() >= until) { self.release_swipe() } else { None }
    }

    fn start_swipe(&mut self, card: &str) {
        self.close_swipe();
        let section = self.sections.iter().find(|s| s.cards.iter().any(|c| c.key == card));
        // A closed stack moves as a whole.
        let together = match section {
            Some(s) if s.is_stack => s.cards.iter().map(|c| Key::Card(c.key.clone())).filter(|k| self.index(k).is_some()).collect(),
            _ => vec![Key::Card(card.into())],
        };
        let Some(entry) = self.index(&Key::Card(card.into())).map(|i| &self.entries[i]) else { return };
        let start = entry.x.value;
        self.swipe = Some(Swipe {
            card: card.into(),
            clearable: entry.view.as_ref().is_some_and(|v| v.clearable),
            together,
            start,
            offset: 0.0,
            is_dragging: true,
            began: Instant::now(),
            track: vec![(0.0, start)],
        });
        self.place_all();
    }

    fn move_swipe(&mut self, distance: f64) {
        let is_popup = self.entrance.is_some();
        let Some(swipe) = &mut self.swipe else { return };
        swipe.offset = distance;
        let mut x = swipe.start + distance;
        // What can't be cleared only gives way a little.
        if !is_popup && !swipe.clearable {
            x = x.signum() * 46.0 * (1.0 - 1.0 / (x.abs() * 0.012 + 1.0));
        }
        swipe.track.push((swipe.began.elapsed().as_secs_f64(), x));
        if swipe.track.len() > 64 {
            swipe.track.drain(..32);
        }
        let together = swipe.together.clone();
        for entry in self.entries.iter_mut().filter(|e| together.contains(&e.key)) {
            entry.x.jump(x);
        }
    }

    fn release_swipe(&mut self) -> Option<String> {
        self.touchpad_until = None;
        let is_popup = self.entrance.is_some();
        let width = self.width;
        let swipe = self.swipe.as_mut().filter(|s| s.is_dragging)?;
        swipe.is_dragging = false;
        let (speed, clearable, together) = (swipe.speed(), swipe.clearable, swipe.together.clone());
        let x = self.index(&together[0]).map_or(0.0, |i| self.entries[i].x.value);
        for entry in self.entries.iter_mut().filter(|e| together.contains(&e.key)) {
            entry.x.velocity = speed;
        }
        // Left and right do the same.
        let end = x + speed * GLIDE;
        let far_enough = if is_popup { width * 0.25 } else { width * 0.55 };
        if end.abs() > far_enough && (is_popup || clearable && !self.is_pile) {
            return self.finish_swipe(end.signum() as i32);
        }
        let stays_open = !is_popup && clearable && end.abs() > OPEN_DISTANCE * 0.5;
        self.move_to(if stays_open { OPEN_DISTANCE.copysign(end) } else { 0.0 });
        None
    }

    /// Moves the card aside to show the button that clears it.
    pub fn offer_clear(&mut self, card: &str) {
        self.start_swipe(card);
        if let Some(swipe) = &mut self.swipe {
            swipe.is_dragging = false;
            self.move_to(-OPEN_DISTANCE);
        }
    }

    /// The button next to the card was pressed, so the card goes on to the side it was moved to.
    pub fn press_clear(&mut self) -> Option<String> {
        let index = self.index(&self.swipe.as_ref()?.together[0])?;
        self.finish_swipe(if self.entries[index].x.target > 0.0 { 1 } else { -1 })
    }

    /// The card is on its way out. The caller removes it, or calls `put_back`.
    fn finish_swipe(&mut self, direction: i32) -> Option<String> {
        let swipe = self.swipe.as_mut()?;
        swipe.is_dragging = false;
        let (card, together) = (swipe.card.clone(), swipe.together.clone());
        for entry in self.entries.iter_mut().filter(|e| together.contains(&e.key)) {
            entry.swiped_to = direction;
        }
        Some(card)
    }

    /// If it's still here, such as a notification that can't be cleared, it goes back.
    pub fn put_back(&mut self) {
        for entry in self.entries.iter_mut().filter(|e| !e.is_leaving && e.swiped_to != 0) {
            entry.swiped_to = 0;
            entry.x.target = 0.0;
        }
    }

    fn close_swipe(&mut self) {
        if let Some(swipe) = &mut self.swipe {
            swipe.is_dragging = false;
            self.move_to(0.0);
        }
    }

    /// Stops a swipe, even if the pointer is still down.
    pub fn cancel_swipe(&mut self) {
        (self.pressed, self.touchpad_until) = (None, None);
        self.close_swipe();
    }

    fn move_to(&mut self, x: f64) {
        let Some(together) = self.swipe.as_ref().map(|s| s.together.clone()) else { return };
        for entry in self.entries.iter_mut().filter(|e| together.contains(&e.key) && !e.is_leaving) {
            entry.x.target = x;
        }
    }

    /// The button that grows out of the space that the card leaves behind.
    fn swipe_button(&self) -> Option<(Rect, f32, bool)> {
        let swipe = self.swipe.as_ref().filter(|s| s.clearable && self.entrance.is_none())?;
        let entry = &self.entries[self.index(&swipe.together[0])?];
        let space = (entry.x.value.abs() - GAP).min(self.width);
        if space <= 4.0 {
            return None;
        }
        let opacity = (space / 50.0).clamp(0.0, 1.0) * if entry.is_leaving { entry.opacity.value.clamp(0.0, 1.0) } else { 1.0 };
        let left = if entry.x.value > 0.0 { self.left } else { self.left + self.width - space };
        let rect = Rect::new(left as f32, entry.y.value as f32, space as f32, entry.height.value as f32);
        Some((rect, opacity as f32, swipe.together.len() > 1))
    }

    // Drawing

    fn rect_of(&self, entry: &Entry) -> Rect {
        let scale = entry.scale.value;
        let width = self.width * scale;
        let grown_from_middle = if self.entrance.is_some() { entry.height.value * (1.0 - scale) / 2.0 } else { 0.0 };
        Rect::new(
            (self.left + entry.x.value + (self.width - width) / 2.0) as f32,
            (entry.y.value + entry.shift.value + grown_from_middle) as f32,
            width as f32,
            (entry.height.value * scale).max(0.0) as f32,
        )
    }

    fn heading_parts(&self, entry: &Entry) -> (Rect, Rect, Rect) {
        let rect = self.rect_of(entry);
        let asking = match (&entry.key, &self.asking) {
            (Key::Thread(id), Some((other, open))) if id == other => *open as f32,
            _ => 0.0,
        };
        let close = 28.0 + 40.0 * asking;
        let clear = Rect::new(rect.right() - close, rect.y, close, rect.h);
        (rect, Rect::new(clear.x - 8.0 - 84.0, rect.y, 84.0, rect.h), clear)
    }

    /// Draws everything, `up` units higher than it is in the list.
    pub fn draw(&mut self, canvas: &Canvas, look: &Look, panes: &mut Panes, up: f32, view: Rect, hover: Option<&Hit>) {
        if let Some((rect, opacity, all)) = self.swipe_button() {
            let rect = rect.moved(0.0, -up);
            panes.draw(canvas, look, rect, look.radius, 1.0, opacity, hover == Some(&Hit::SwipeClear));
            let label = text(if all { "Clear All" } else { "Clear" }, TextStyle::one(Font::Bold, 13.0), rect.w);
            canvas.clip(rect, || canvas.text_centered(&label, rect, fade(look.colors.text, opacity)));
        }

        let mut order: Vec<usize> = (0..self.entries.len()).collect();
        // The last one is drawn first. What's leaving goes below the rest.
        order.sort_by_key(|i| std::cmp::Reverse((self.entries[*i].is_leaving, self.entries[*i].order)));
        for index in order {
            let rect = self.rect_of(&self.entries[index]).moved(0.0, -up);
            let opacity = self.entries[index].opacity.value.clamp(0.0, 1.0) as f32;
            if opacity <= 0.0 || rect.bottom() < view.y - 14.0 || rect.y > view.bottom() + 14.0 {
                continue;
            }
            if self.entries[index].card().is_none() {
                self.draw_heading(canvas, look, panes, &self.entries[index], up, opacity, hover);
                continue;
            }
            let width = self.width as f32;
            let entry = &mut self.entries[index];
            let (Some(view), Some(face)) = (&entry.view, &entry.face) else { continue };
            let scale = entry.scale.value as f32;
            let is_hot = entry.is_top && hover.and_then(Hit::card) == Some(&view.key);
            panes.draw(canvas, look, rect, look.radius, scale, opacity, is_hot);

            let content = entry.content.value.clamp(0.0, 1.0) as f32;
            if content <= 0.0 {
                continue;
            }
            if entry.stamp.is_none() {
                entry.stamp = canvas.prepare(width, face.height, |c| face.draw(c, view, look, width));
            }
            if let Some(stamp) = &entry.stamp {
                canvas.stamp(stamp, rect.x, rect.y, scale, entry.height.value as f32, opacity * content);
            }
            if is_hot && view.clearable && !entry.is_leaving {
                let clear = clear_button(rect);
                panes.draw(canvas, look, clear, 11.0, 1.0, opacity * content, hover == Some(&Hit::CardClear(view.key.clone())));
                canvas.icon('\u{E711}', 8.0, clear, fade(look.colors.text, opacity * content));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_heading(&self, canvas: &Canvas, look: &Look, panes: &mut Panes, entry: &Entry, up: f32, opacity: f32, hover: Option<&Hit>) {
        let (rect, less, clear) = self.heading_parts(entry);
        let (rect, less, clear) = (rect.moved(0.0, -up), less.moved(0.0, -up), clear.moved(0.0, -up));
        let color = fade(look.colors.text, opacity);
        let mut pill = |rect: Rect, label: &str, is_hot: bool| {
            panes.draw(canvas, look, rect, 14.0, 1.0, opacity, is_hot);
            canvas.text_centered(&text(label, TextStyle::one(Font::Bold, 13.0), rect.w), rect, color);
        };
        let Key::Thread(id) = &entry.key else {
            let width = text(&entry.heading, TextStyle::one(Font::Bold, 13.0), rect.w).w + 28.0;
            return pill(Rect::new(rect.x, rect.y, width, rect.h), &entry.heading, false);
        };
        let room = less.x - rect.x - 8.0;
        let width = (text(&entry.heading, TextStyle::one(Font::Bold, 13.0), room - 28.0).w + 28.0).min(room);
        let name = text(&entry.heading, TextStyle::one(Font::Bold, 13.0), width - 28.0);
        let name_rect = Rect::new(rect.x, rect.y, width, rect.h);
        pill(less, "Show less", hover == Some(&Hit::ShowLess(id.clone())));
        panes.draw(canvas, look, name_rect, 14.0, 1.0, opacity, false);
        canvas.text_centered(&name, name_rect, color);
        panes.draw(canvas, look, clear, 14.0, 1.0, opacity, hover == Some(&Hit::ThreadClear(id.clone())));
        if clear.w > 52.0 {
            canvas.text_centered(&text("Clear", TextStyle::one(Font::Bold, 13.0), clear.w), clear, color);
        } else {
            canvas.icon('\u{E711}', 9.0, clear, color);
        }
    }

    /// The parts that can be pressed, in reading order. The ones on top come later.
    pub fn spots(&self, up: f32, view: Rect) -> Vec<Spot> {
        let mut spots = vec![];
        let mut entries: Vec<&Entry> = self.entries.iter().filter(|e| e.is_top && !e.is_leaving).collect();
        entries.sort_by_key(|e| e.order);
        for entry in entries {
            let rect = self.rect_of(entry).moved(0.0, -up);
            if let Some(card) = &entry.view {
                // Pop-ups are read out by themselves, and the rest of the list can be reached by scrolling.
                spots.push(Spot::button(Hit::Card(card.key.clone()), rect, card.spoken()));
                if let (Some(label), Some(button)) = (card.code_label(), entry.face.as_ref().and_then(|f| f.code_button)) {
                    spots.push(Spot::button(Hit::CardCode(card.key.clone()), button.moved(rect.x, rect.y), label));
                }
                for button in entry.face.iter().flat_map(|f| &f.call_buttons).filter(|b| b.is_active) {
                    let hit = if button.declines { Hit::CallDecline(card.key.clone()) } else { Hit::CallSilence(card.key.clone()) };
                    spots.push(Spot::button(hit, button.rect.moved(rect.x, rect.y), button.label));
                }
                if card.clearable {
                    spots.push(Spot::button(Hit::CardClear(card.key.clone()), clear_button(rect), "Clear"));
                }
            } else if let Key::Thread(id) = &entry.key {
                let (_, less, clear) = self.heading_parts(entry);
                let asks = self.asking.as_ref().is_some_and(|(other, _)| other == id);
                spots.push(Spot::button(Hit::ShowLess(id.clone()), less.moved(0.0, -up), "Show less"));
                spots.push(Spot::button(Hit::ThreadClear(id.clone()), clear.moved(0.0, -up), if asks { "Clear on phone too" } else { "Clear these" }));
            }
        }
        if let Some((rect, _, all)) = self.swipe_button().filter(|_| !self.swipe.as_ref().is_some_and(|s| s.is_dragging)) {
            spots.push(Spot::button(Hit::SwipeClear, rect.moved(0.0, -up), if all { "Clear this stack" } else { "Clear this one" }));
        }
        // Only what's in view reacts.
        spots.retain(|s| s.rect.bottom() > view.y && s.rect.y < view.bottom());
        spots
    }

    /// The one-time code that a card shows.
    pub fn code_on(&self, card: &str) -> Option<String> {
        self.entries.iter().find(|e| e.card() == Some(card) && !e.is_leaving)?.view.as_ref()?.code.clone()
    }

    /// Where a card will be once everything has settled, as its top and bottom.
    pub fn place_of(&self, hit: &Hit) -> Option<(f64, f64)> {
        let entry = self.entries.iter().find(|e| match hit {
            Hit::ShowLess(id) | Hit::ThreadClear(id) => matches!(&e.key, Key::Thread(other) if other == id),
            _ => hit.card().is_some_and(|key| e.card() == Some(key)),
        })?;
        Some((entry.y.target, entry.y.target + entry.height.target))
    }
}

/// The small × on a card's corner.
fn clear_button(card: Rect) -> Rect {
    Rect::new(card.x - 6.0, card.y - 6.0, 22.0, 22.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass::Wallpaper;
    use crate::settings::{Glass, Settings};

    fn list(clearable: bool, is_pile: bool) -> CardList {
        let mut list = CardList::new();
        // Solid cards don't need a wallpaper.
        list.restyle(&Wallpaper::default().look(&Settings { glass: Glass::Solid, ..Default::default() }, Some("dark")));
        let card = CardView { key: "a".into(), title: "Sam".into(), text: "Hey!".into(), clearable, ..Default::default() };
        list.show(vec![Section { heading: None, cards: vec![card], is_stack: is_pile }], is_pile);
        list
    }

    /// Swipes slowly. Returns what was swiped away, where the card goes and where the button is.
    fn swipe(list: &mut CardList, distance: f64) -> (Option<String>, f64, Option<Rect>) {
        list.press(200.0, 40.0);
        assert!(list.drag(200.0 + distance, 40.0));
        std::thread::sleep(Duration::from_millis(130));
        let button = list.swipe_button().map(|(rect, ..)| rect);
        (list.release(), list.entries[0].x.target, button)
    }

    #[test]
    fn left_and_right_do_the_same() {
        for side in [-1.0, 1.0] {
            assert_eq!(swipe(&mut list(true, false), side * 250.0).0.as_deref(), Some("a"), "a long swipe clears");

            let mut open = list(true, false);
            let (cleared, x, button) = swipe(&mut open, side * 60.0);
            assert_eq!((cleared, x), (None, side * OPEN_DISTANCE), "a short one shows the button");
            let button = button.unwrap();
            assert_eq!((button.x, button.w), (if side > 0.0 { 20.0 } else { 20.0 + 356.0 - 50.0 }, 50.0), "in the gap");
            assert_eq!(open.press_clear().as_deref(), Some("a"));
            assert_eq!(open.entries[0].swiped_to, side as i32, "it leaves on the side it was moved to");

            assert_eq!(swipe(&mut list(true, false), side * 30.0).1, 0.0, "a very short one does nothing");
            let (cleared, x, button) = swipe(&mut list(false, false), side * 300.0);
            assert!(cleared.is_none() && x == 0.0 && button.is_none(), "ongoing things stay");
            let (cleared, x, _) = swipe(&mut list(true, true), side * 300.0);
            assert_eq!((cleared, x), (None, side * OPEN_DISTANCE), "everything at once always asks");
        }
    }
}
