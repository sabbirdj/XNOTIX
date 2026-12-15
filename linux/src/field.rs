//! A text field with one line. Windows has its own, here it's drawn like everything else.

use crate::gfx::{Canvas, Font, Rect, TextStyle, carets, fade, text};
use crate::glass::Look;
use crate::sys::{Held, Key};
use std::time::{Duration, Instant};

const SIZE: f32 = 13.5;
/// Between the edge of the field and the text.
const PAD: f32 = 10.0;
/// How long the caret can be seen, and then can't.
pub const BLINK: Duration = Duration::from_millis(530);
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

pub struct Field {
    pub row: usize,
    pub text: String,
    /// How many letters fit.
    most: usize,
    /// The caret is before this byte.
    at: usize,
    /// The other end of what's selected.
    from: usize,
    /// How much of the text is out of view on the left.
    scrolled: f32,
    /// When the caret was last used, so it doesn't blink while typing.
    used: Instant,
    clicked: Option<(Instant, u32)>,
}

/// What a key has done.
#[derive(Debug, PartialEq)]
pub enum Typed {
    /// The key is for somebody else.
    Nothing,
    Moved,
    Changed,
    /// This goes into the clipboard.
    Copied(String),
    Cut(String),
    /// Now it needs the clipboard.
    Paste,
}

impl Field {
    pub fn new(row: usize, content: &str, most: usize) -> Self {
        let at = content.len();
        Self { row, text: content.into(), most, at, from: at, scrolled: 0.0, used: Instant::now(), clicked: None }
    }

    /// The letter whose edge is nearest.
    fn place_at(&self, x: f32) -> usize {
        let x = x - PAD + self.scrolled;
        carets(&self.text, SIZE).into_iter().min_by(|(_, a), (_, b)| (a - x).abs().total_cmp(&(b - x).abs())).map_or(0, |(at, _)| at)
    }

    /// `x` starts at the left edge of the field.
    pub fn press(&mut self, x: f32, shift: bool) {
        let now = Instant::now();
        let count = self.clicked.filter(|(last, _)| now - *last < DOUBLE_CLICK).map_or(1, |(_, count)| count + 1);
        self.clicked = Some((now, count));
        self.at = self.place_at(x);
        match count {
            1 if shift => {}
            1 => self.from = self.at,
            2 => (self.from, self.at) = self.word_at(self.at),
            _ => self.select_all(),
        }
        self.used = now;
    }

    pub fn drag(&mut self, x: f32) {
        // After a double click, a small move would lose the word.
        if self.clicked.is_some_and(|(_, count)| count == 1) {
            self.at = self.place_at(x);
            self.used = Instant::now();
        }
    }

    fn word_at(&self, at: usize) -> (usize, usize) {
        let is_part = |c: &char| c.is_alphanumeric() || *c == '_';
        let start = self.text[..at].char_indices().rev().take_while(|(_, c)| is_part(c)).last().map_or(at, |(i, _)| i);
        let end = self.text[at..].char_indices().find(|(_, c)| !is_part(c)).map_or(self.text.len(), |(i, _)| at + i);
        (start, end)
    }

    pub fn select_all(&mut self) {
        (self.from, self.at) = (0, self.text.len());
        self.used = Instant::now();
    }

    pub fn select_nothing(&mut self) {
        self.from = self.at;
    }

    fn selection(&self) -> (usize, usize) {
        (self.from.min(self.at), self.from.max(self.at))
    }

    fn selected(&self) -> &str {
        let (start, end) = self.selection();
        &self.text[start..end]
    }

    /// Puts this in the place of what's selected. Line breaks become spaces.
    pub fn insert(&mut self, new: &str) -> bool {
        let (start, end) = self.selection();
        let left = self.most.saturating_sub(self.text.chars().count() - self.text[start..end].chars().count());
        let new: String = new.trim_end_matches(['\r', '\n']).replace("\r\n", " ").chars().map(|c| if c.is_control() { ' ' } else { c }).take(left).collect();
        if new.is_empty() && start == end {
            return false;
        }
        self.text.replace_range(start..end, &new);
        self.at = start + new.len();
        self.from = self.at;
        self.used = Instant::now();
        true
    }

    /// One letter to the left or right, or one word.
    fn step(&self, forwards: bool, by_word: bool) -> usize {
        let places = carets(&self.text, SIZE);
        let now = places.iter().position(|(at, _)| *at >= self.at).unwrap_or(places.len() - 1);
        if !by_word {
            return places[if forwards { (now + 1).min(places.len() - 1) } else { now.saturating_sub(1) }].0;
        }
        let is_space = |c: char| c.is_whitespace() || c == ',';
        if forwards {
            let rest = &self.text[self.at..];
            let word = rest.find(is_space).unwrap_or(rest.len());
            self.at + rest[word..].find(|c| !is_space(c)).map_or(rest.len(), |i| word + i)
        } else {
            let before = self.text[..self.at].trim_end_matches(is_space);
            before.rfind(is_space).map_or(0, |i| i + before[i..].chars().next().map_or(0, char::len_utf8))
        }
    }

    pub fn key(&mut self, key: Key, held: Held) -> Typed {
        self.used = Instant::now();
        let (has_selection, before) = (self.from != self.at, (self.from, self.at));
        let target = match key {
            Key::Letter(c) if held.ctrl && !held.alt => match c.to_ascii_lowercase() {
                'a' => {
                    self.select_all();
                    return Typed::Moved;
                }
                'c' if has_selection => return Typed::Copied(self.selected().into()),
                'x' if has_selection => {
                    let cut = self.selected().to_owned();
                    self.insert("");
                    return Typed::Cut(cut);
                }
                'v' => return Typed::Paste,
                _ => return Typed::Nothing,
            },
            Key::Letter(c) => return if self.insert(c.encode_utf8(&mut [0; 4])) { Typed::Changed } else { Typed::Moved },
            Key::Backspace | Key::Delete => {
                if !has_selection {
                    self.from = self.step(key == Key::Delete, held.ctrl);
                }
                return if self.insert("") { Typed::Changed } else { Typed::Moved };
            }
            Key::Left if has_selection && !held.shift => self.selection().0,
            Key::Right if has_selection && !held.shift => self.selection().1,
            Key::Left => self.step(false, held.ctrl),
            Key::Right => self.step(true, held.ctrl),
            Key::Home => 0,
            Key::End => self.text.len(),
            _ => return Typed::Nothing,
        };
        self.at = target;
        if !held.shift {
            self.from = target;
        }
        debug_assert!(self.text.is_char_boundary(before.0.min(self.text.len())));
        Typed::Moved
    }

    /// Whether the caret is in the half of its time when it can be seen.
    fn shows_caret(&self) -> bool {
        (self.used.elapsed().as_millis() / BLINK.as_millis()).is_multiple_of(2)
    }

    /// `is_used` means that the keyboard writes here.
    pub fn draw(&mut self, canvas: &Canvas, look: &Look, rect: Rect, is_used: bool) {
        let places = carets(&self.text, SIZE);
        let x_of = |byte: usize| places.iter().find(|(at, _)| *at >= byte).or(places.last()).map_or(0.0, |(_, x)| *x);
        let (room, caret, end) = (rect.w - 2.0 * PAD, x_of(self.at), places.iter().map(|(_, x)| *x).fold(0.0, f32::max));
        // The caret is always in view, and there's no empty space while text is hidden on the left.
        self.scrolled = if is_used { self.scrolled.min(caret).max(caret + 1.5 - room) } else { 0.0 };
        self.scrolled = self.scrolled.min(end + 1.5 - room).max(0.0);

        let colors = &look.colors;
        let left = rect.x + PAD - self.scrolled;
        let (top, height) = (rect.y + (rect.h - 18.0) / 2.0, 18.0);
        canvas.clip(Rect::new(rect.x + PAD - 1.0, rect.y, room + 2.0, rect.h), || {
            if is_used && self.from != self.at {
                // In text with both directions, what's selected can be in two places. One box is close enough.
                let (a, b) = (x_of(self.from), x_of(self.at));
                canvas.fill(Rect::new(left + a.min(b), top, (a - b).abs(), height), 2.0, fade(colors.accent, 0.45));
            }
            let content = text(&self.text, TextStyle::one(Font::Normal, SIZE), 100_000.0);
            canvas.text(&content, left, rect.y + (rect.h - content.h) / 2.0, colors.text);
            if is_used && self.shows_caret() {
                canvas.fill(Rect::new(left + caret, top, 1.0, height), 0.0, colors.text);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Held = Held { shift: false, ctrl: false, alt: false };
    const SHIFT: Held = Held { shift: true, ..PLAIN };
    const CTRL: Held = Held { ctrl: true, ..PLAIN };

    #[test]
    fn writes_and_deletes_whole_letters() {
        let mut f = Field::new(0, "Mum", 10);
        for c in [',', ' ', 'é'] {
            assert_eq!(f.key(Key::Letter(c), PLAIN), Typed::Changed);
        }
        assert_eq!(f.text, "Mum, é");
        f.insert("👍🏽");
        assert_eq!(f.key(Key::Backspace, PLAIN), Typed::Changed);
        assert_eq!(f.text, "Mum, é", "a thumb with its color is one letter");
        f.key(Key::Home, PLAIN);
        assert_eq!(f.key(Key::Backspace, PLAIN), Typed::Moved, "nothing is there");
        f.key(Key::Delete, PLAIN);
        assert_eq!(f.text, "um, é");
    }

    #[test]
    fn selects_copies_and_replaces() {
        let mut f = Field::new(0, "urgent, call me", 100);
        assert_eq!(f.key(Key::Letter('c'), CTRL), Typed::Nothing);
        f.key(Key::Left, Held { shift: true, ..CTRL });
        assert_eq!(f.key(Key::Letter('C'), CTRL), Typed::Copied("me".into()));
        assert_eq!(f.key(Key::Letter('x'), CTRL), Typed::Cut("me".into()));
        f.key(Key::Left, SHIFT);
        f.insert(" us\r\n");
        assert_eq!(f.text, "urgent, call us");
        f.key(Key::Letter('a'), CTRL);
        f.key(Key::Letter('x'), PLAIN);
        assert_eq!(f.text, "x");
        assert_eq!(f.key(Key::Letter('v'), CTRL), Typed::Paste);
    }

    #[test]
    fn has_a_limit() {
        let mut f = Field::new(0, "", 5);
        assert!(f.insert("ab\ncdefg"));
        assert_eq!(f.text, "ab cd");
        assert!(!f.insert("x"));
        f.key(Key::Left, SHIFT);
        assert!(f.insert("xyz"));
        assert_eq!(f.text, "ab cx");
    }

    #[test]
    fn moves_by_words() {
        let mut f = Field::new(0, "Mum, Sam  Lee", 100);
        let mut places = vec![];
        for _ in 0..4 {
            f.key(Key::Left, CTRL);
            places.push(f.at);
        }
        assert_eq!(places, [10, 5, 0, 0]);
        f.key(Key::Right, CTRL);
        assert_eq!(f.at, 5);
        f.press(10_000.0, false);
        f.press(10_000.0, false);
        assert_eq!(f.selected(), "Lee");
    }
}
