//! What every window has: its picture, its place and the parts that react.

use crate::gfx::{Canvas, Rect, Surface};
use crate::glass::{Look, Panes};
use crate::spot::{self, Hit, Reader, Spot};
use crate::sys::{self, Area, Point, Window};

pub struct Stage {
    pub window: Window,
    pub is_visible: bool,
    /// Needs to be drawn again.
    pub is_dirty: bool,
    /// Place and size in physical pixels.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub surface: Option<Surface>,
    pub panes: Panes,
    pub spots: Vec<Spot>,
    pub hover: Option<Hit>,
    pub press: Option<Hit>,
    pub focus: Option<Hit>,
    /// The focus ring shows only after using the keyboard.
    pub shows_focus: bool,
    pub reader: Reader,
}

impl Stage {
    pub fn new(window: Window, title: &'static str) -> Self {
        Self {
            window,
            is_visible: false,
            is_dirty: true,
            x: 0,
            y: 0,
            w: 1,
            h: 1,
            scale: 1.0,
            surface: None,
            panes: Panes::default(),
            spots: vec![],
            hover: None,
            press: None,
            focus: None,
            shows_focus: false,
            reader: Reader::new(window, title),
        }
    }

    pub fn width(&self) -> f32 {
        self.w as f32 / self.scale
    }

    pub fn height(&self) -> f32 {
        self.h as f32 / self.scale
    }

    pub fn to_units(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    pub fn to_screen(&self, rect: Rect) -> Area {
        let pixels = |units: f32| (units * self.scale).round() as i32;
        Area { left: self.x + pixels(rect.x), top: self.y + pixels(rect.y), right: self.x + pixels(rect.right()), bottom: self.y + pixels(rect.bottom()) }
    }

    /// Draws into the window's picture, which is made if it isn't there. Returns false if that isn't possible.
    pub fn draw(&mut self, look: &Look, draw: impl FnOnce(&Canvas, &mut Panes)) -> bool {
        if !self.surface.as_ref().is_some_and(|s| (s.w, s.h) == (self.w.max(1), self.h.max(1))) {
            self.panes.forget();
            self.surface = Surface::new(self.w, self.h);
        }
        let Some(surface) = &mut self.surface else { return false };
        let screen = sys::screen_at(Point { x: self.x + self.w / 2, y: self.y + self.h / 2 }).bounds;
        let s = self.scale;
        self.panes.screen = Rect::new(
            (screen.left - self.x) as f32 / s,
            (screen.top - self.y) as f32 / s,
            (screen.right - screen.left) as f32 / s,
            (screen.bottom - screen.top) as f32 / s,
        );
        let panes = &mut self.panes;
        surface.draw(s, look.color_emoji, |canvas| draw(canvas, panes));
        self.is_dirty = false;
        true
    }

    /// Frees the memory while the window is hidden.
    pub fn drop_drawings(&mut self) {
        self.panes.forget();
        self.surface = None;
        self.is_dirty = true;
    }

    pub fn present(&self) {
        if let Some(surface) = &self.surface {
            sys::present(self.window, self.x, self.y, surface);
        }
    }

    pub fn set_spots(&mut self, spots: Vec<Spot>) {
        self.spots = spots;
        let focus = if self.shows_focus { self.focus.as_ref() } else { None };
        let place = Area { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h };
        self.reader.update(&self.spots, focus, self.scale, place);
    }

    /// Follows the pointer. Returns true if something else is under it now.
    pub fn point_at(&mut self, x: f32, y: f32) -> bool {
        self.set_hover(spot::at(&self.spots, x, y).map(|s| s.hit.clone()))
    }

    pub fn pointer_left(&mut self) -> bool {
        self.set_hover(None)
    }

    fn set_hover(&mut self, hover: Option<Hit>) -> bool {
        let changed = self.hover != hover;
        self.hover = hover;
        self.is_dirty |= changed;
        changed
    }

    pub fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        spot::at(&self.spots, x, y).map(|s| s.hit.clone())
    }

    pub fn spot(&self, hit: &Hit) -> Option<&Spot> {
        self.spots.iter().find(|s| s.hit == *hit)
    }

    pub fn find_number(&self, number: u64) -> Option<Hit> {
        self.spots.iter().find(|s| spot::number(&s.hit) == number).map(|s| s.hit.clone())
    }

    pub fn move_focus(&mut self, backwards: bool) {
        self.focus = spot::next(&self.spots, self.focus.as_ref(), backwards);
        self.shows_focus = true;
        self.is_dirty = true;
    }
}
