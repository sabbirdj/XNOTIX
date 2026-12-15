//! A menu like the ones in Windows 11. Every desktop has other menus, so this one is drawn here too.

use crate::gfx::{Canvas, Font, Rect, Surface, TextStyle, text};
use crate::sys::{self, Area, At, Event, Key, Kind, MenuItem, Point, Window};
use std::time::{Duration, Instant};

const ITEM: f32 = 26.0;
const LINE: f32 = 9.0;
/// Above the first and below the last one.
const PAD: f32 = 4.0;
/// Around the menu, where its shadow is.
const ROOM: f32 = 14.0;
const SIZE: f32 = 12.5;
/// Left of the words, where the check mark is.
const MARK: f32 = 34.0;

pub struct Menu {
    pub window: Window,
    items: Vec<MenuItem>,
    /// Of the window, with the room for its shadow.
    place: Area,
    scale: f32,
    is_light: bool,
    /// The one under the pointer, or chosen with the keyboard.
    at: Option<usize>,
    scrolled: f32,
    is_pressed: bool,
    surface: Option<Surface>,
    opened: Instant,
}

/// What to do with the menu now.
#[derive(Debug, PartialEq)]
pub enum Then {
    Stay,
    Close(Option<usize>),
}

fn height_of(item: &MenuItem) -> f32 {
    if item.text.is_empty() { LINE } else { ITEM }
}

/// Where a menu of this size goes. It opens to the other side if there isn't enough room.
fn arrange(point: Point, (w, h): (i32, i32), area: &Area) -> Area {
    let left = if point.x + w <= area.right { point.x } else { point.x - w };
    let top = if point.y + h <= area.bottom { point.y } else { point.y - h };
    // Where neither side has enough, it covers the point.
    let left = left.min(area.right - w).max(area.left);
    let top = if top >= area.top { top } else { (area.bottom - h).max(area.top) };
    Area { left, top, right: left + w, bottom: top + h.min(area.bottom - area.top) }
}

impl Menu {
    pub fn open(items: Vec<MenuItem>, point: Point, is_light: bool) -> Option<Self> {
        let scale = sys::scale();
        let pixels = |units: f32| (units * scale).round() as i32;
        let widest = items.iter().map(|i| text(&i.text, TextStyle::one(Font::Normal, SIZE), 600.0).w).fold(90.0, f32::max);
        let size = (pixels(widest + MARK + 26.0), pixels(items.iter().map(height_of).sum::<f32>() + 2.0 * PAD));
        let box_ = arrange(point, size, &sys::screen_at(point).area);
        let room = pixels(ROOM);
        let place = Area { left: box_.left - room, top: box_.top - room, right: box_.right + room, bottom: box_.bottom + room };
        let window = sys::create(Kind::Menu, "Menu", place)?;
        let mut menu = Self { window, at: None, items, place, scale, is_light, scrolled: 0.0, is_pressed: false, surface: None, opened: Instant::now() };
        if let Some(checked) = menu.items.iter().position(|i| i.checked).filter(|_| menu.limit() > 0.0) {
            let top: f32 = menu.items[..checked].iter().map(height_of).sum();
            menu.scroll(top - (menu.view() - ITEM) / 2.0);
        }
        menu.draw();
        sys::show(window, false);
        sys::grab_input(window);
        Some(menu)
    }

    pub fn close(self) {
        sys::release_input();
        sys::destroy(self.window);
    }

    /// The window in use changes while the menu opens, which must not close it again.
    pub fn is_new(&self) -> bool {
        self.opened.elapsed() < Duration::from_millis(250)
    }

    /// How much of the list can be seen.
    fn view(&self) -> f32 {
        (self.place.bottom - self.place.top) as f32 / self.scale - 2.0 * ROOM - 2.0 * PAD
    }

    fn limit(&self) -> f32 {
        // Rounding to pixels isn't a reason to scroll.
        Some(self.items.iter().map(height_of).sum::<f32>() - self.view()).filter(|l| *l > 1.5).unwrap_or(0.0)
    }

    fn scroll(&mut self, to: f32) {
        self.scrolled = to.clamp(0.0, self.limit());
    }

    fn is_inside(&self, at: At) -> bool {
        let room = (ROOM * self.scale) as i32;
        let (w, h) = (self.place.right - self.place.left, self.place.bottom - self.place.top);
        at.x >= room && at.y >= room && at.x < w - room && at.y < h - room
    }

    fn item_at(&self, at: At) -> Option<usize> {
        if !self.is_inside(at) {
            return None;
        }
        let y = at.y as f32 / self.scale - ROOM - PAD + self.scrolled;
        let mut top = 0.0;
        let index = self.items.iter().position(|item| {
            top += height_of(item);
            y < top
        })?;
        Some(index).filter(|i| y >= 0.0 && !self.items[*i].text.is_empty())
    }

    /// The next one with words, for the keyboard.
    fn next(&self, from: Option<usize>, backwards: bool) -> Option<usize> {
        let count = self.items.len();
        let start = from.unwrap_or(if backwards { 0 } else { count - 1 });
        (1..=count).map(|i| if backwards { (start + count - i) % count } else { (start + i) % count }).find(|i| !self.items[*i].text.is_empty())
    }

    fn go_to(&mut self, index: Option<usize>) {
        let Some(index) = index else { return };
        self.at = Some(index);
        let top: f32 = self.items[..index].iter().map(height_of).sum();
        self.scroll(self.scrolled.min(top).max(top + ITEM - self.view()));
        self.draw();
    }

    pub fn handle(&mut self, event: Event) -> Then {
        match event {
            Event::Move { at, .. } => {
                let now = self.item_at(at);
                if now != self.at {
                    self.at = now;
                    self.draw();
                }
            }
            Event::Press(_, at) if !self.is_inside(at) => return Then::Close(None),
            Event::Press(..) => self.is_pressed = true,
            Event::Release(_, at) if std::mem::take(&mut self.is_pressed) => {
                if let Some(chosen) = self.item_at(at) {
                    return Then::Close(Some(chosen));
                }
            }
            Event::Wheel(at, distance) => {
                self.scroll(self.scrolled - distance as f32 * 0.65);
                self.at = self.item_at(at);
                self.draw();
            }
            Event::Key(key, _) => match key {
                Key::Escape | Key::Tab => return Then::Close(None),
                Key::Enter | Key::Letter(' ') => {
                    if self.at.is_some() {
                        return Then::Close(self.at);
                    }
                }
                Key::Down => self.go_to(self.next(self.at, false)),
                Key::Up => self.go_to(self.next(self.at, true)),
                Key::Home => self.go_to(self.next(None, false)),
                Key::End => self.go_to(self.next(None, true)),
                Key::Letter(c) => {
                    let starts = |i: &usize| self.items[*i].text.to_lowercase().starts_with(&*c.to_lowercase().to_string());
                    let (count, from) = (self.items.len(), self.at.map_or(0, |i| i + 1));
                    self.go_to((0..count).map(|i| (from + i) % count).find(starts));
                }
                _ => {}
            },
            Event::Close => return Then::Close(None),
            _ => {}
        }
        Then::Stay
    }

    fn draw(&mut self) {
        let (w, h) = (self.place.right - self.place.left, self.place.bottom - self.place.top);
        let Some(mut surface) = self.surface.take().or_else(|| Surface::new(w, h)) else { return };
        surface.draw(self.scale, false, |canvas| self.draw_on(canvas, w as f32 / self.scale, h as f32 / self.scale));
        sys::present(self.window, self.place.left, self.place.top, &surface);
        self.surface = Some(surface);
    }

    fn draw_on(&self, canvas: &Canvas, w: f32, h: f32) {
        // These are the colors of Windows 11.
        let (back, rim, words, hot, line) = if self.is_light {
            (0xFFF9F9F9, 0x1A000000, 0xFF1B1B1B, 0x0D000000, 0x14000000)
        } else {
            (0xFF2C2C2C, 0x33FFFFFF, 0xFFFFFFFF, 0x12FFFFFF, 0x17FFFFFF)
        };
        let whole = Rect::new(ROOM, ROOM, w - 2.0 * ROOM, h - 2.0 * ROOM);
        canvas.shadow(whole, 8.0, if self.is_light { 0x08000000 } else { 0x10000000 });
        canvas.fill(whole, 8.0, back);
        canvas.stroke(whole, 8.0, 1.0, rim);
        canvas.clip(Rect::new(whole.x, whole.y + PAD, whole.w, whole.h - 2.0 * PAD), || {
            let mut y = whole.y + PAD - self.scrolled;
            for (i, item) in self.items.iter().enumerate() {
                let row = Rect::new(whole.x, y, whole.w, height_of(item));
                y += row.h;
                if row.bottom() < whole.y || row.y > whole.bottom() {
                    continue;
                }
                if item.text.is_empty() {
                    canvas.fill(Rect::new(row.x + 1.0, row.y + 4.0, row.w - 2.0, 1.0), 0.0, line);
                    continue;
                }
                if self.at == Some(i) {
                    canvas.fill(Rect::new(row.x + 4.0, row.y + 1.0, row.w - 8.0, row.h - 2.0), 4.0, hot);
                }
                if item.checked {
                    canvas.icon('\u{E73E}', 11.0, Rect::new(row.x + 4.0, row.y, MARK - 8.0, row.h), words);
                }
                let label = text(&item.text, TextStyle::one(Font::Normal, SIZE), row.w - MARK - 12.0);
                canvas.text(&label, row.x + MARK, row.y + (row.h - label.h) / 2.0, words);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area { left: 0, top: 30, right: 1920, bottom: 1040 };

    #[test]
    fn opens_where_there_is_room() {
        let at = |x: i32, y: i32, h: i32| {
            let place = arrange(Point { x, y }, (200, h), &AREA);
            (place.left, place.top, place.bottom)
        };
        assert_eq!(at(100, 100, 300), (100, 100, 400));
        assert_eq!(at(1900, 1000, 300), (1700, 700, 1000));
        assert_eq!(at(100, 600, 700), (100, 340, 1040), "neither side has enough room");
        assert_eq!(at(50, 500, 1300), (50, 30, 1040), "it has to scroll");
        assert_eq!(at(-20, 100, 50), (0, 100, 150));
    }
}
