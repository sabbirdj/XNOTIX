//! New notifications slide in at the edge of the screen and leave by themselves.

use crate::card::CardView;
use crate::glass::Look;
use crate::list::{CardList, Entrance, Section};
use crate::settings::{Animation, From, Place, Screen, Settings};
use crate::stage::Stage;
use crate::win;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Popup {
    pub view: CardView,
    pub conversation: Option<String>,
    /// Seconds until it leaves. Endless for a call, which leaves when it stops ringing.
    pub left: f64,
    /// The widget made it, so it's not on the phone.
    pub is_own: bool,
}

pub struct Popups {
    pub stage: Stage,
    pub list: CardList,
    pub shown: Vec<Popup>,
    /// How much lower than the top of the window the first one is.
    down: f64,
    /// Where the pointer was first noticed since a pop-up came, and whether it has moved there since.
    pointer_came_at: Option<(f32, f32)>,
    has_pointer_moved: bool,
}

impl Popups {
    pub fn new(window: HWND) -> Self {
        Self { stage: Stage::new(window, "Phone notification"), list: CardList::new(), shown: vec![], down: 0.0, pointer_came_at: None, has_pointer_moved: false }
    }

    /// Puts the window where the settings say. It's as tall as the screen, but only the cards are visible.
    /// Nothing here depends on where the widget is.
    pub fn place(&mut self, settings: &Settings, test_place: Option<(i32, i32)>) {
        const ROOM: f32 = 30.0; // For the shadow and a little swiping.
        let screens = win::screens();
        let Some(screen) = (match settings.screen {
            Screen::Main => screens.first().copied(),
            Screen::Pointer => Some(win::screen_at(win::pointer())),
            Screen::Second => screens.get(1).or(screens.first()).copied(),
            Screen::Third => screens.get(2).or(screens.first()).copied(),
        }) else {
            return;
        };
        let (area, scale) = (screen.area, win::scale_of(&screen));
        let (column, row) = (settings.place.index() % 3, settings.place.index() / 3);
        let width = settings.popup_width as f32;
        let edge = (settings.edge_x as f32).min(((area.right - area.left) as f32 / scale - width).max(0.0));
        let side = if column == 1 { ROOM } else { edge };

        let s = &mut self.stage;
        s.scale = scale;
        s.w = ((width + ROOM + side) * scale).round() as i32;
        s.h = area.bottom - area.top;
        s.x = match column {
            0 => area.left,
            1 => (area.left + area.right - s.w) / 2,
            _ => area.right - s.w,
        };
        s.y = area.top;
        if let Some((x, y)) = test_place {
            (s.x, s.y) = (x, y);
        }
        s.is_dirty = true;

        let height = s.height() as f64;
        self.list.left = if column == 2 { ROOM } else { side } as f64;
        self.list.width = width as f64;
        self.list.bottom = (row == 2).then_some(height - settings.edge_y + 6.0);
        self.down = match row {
            0 => settings.edge_y - 6.0,
            1 => height * 0.4,
            _ => 0.0,
        };

        // The edge that's nearest, unless another one is chosen.
        let nearest = match (column, row) {
            (0, _) => From::Left,
            (2, _) => From::Right,
            (_, 2) => From::Bottom,
            _ => From::Top,
        };
        let from = if settings.from == From::Auto { nearest } else { settings.from };
        let is_at_edge = match from {
            From::Left => column == 0,
            From::Right => column == 2,
            From::Top => row == 0,
            From::Bottom => row == 2,
            From::Auto => false,
        };
        let (x, y) = match from {
            From::Left => (-1.0, 0.0),
            From::Right => (1.0, 0.0),
            From::Bottom => (0.0, 1.0),
            _ => (0.0, -1.0),
        };
        self.list.entrance = Some(Entrance { animation: settings.animation, x, y: y * (1.0 + self.down / 200.0), fades: !is_at_edge });
    }

    /// About where the first one is on the screen.
    pub fn first_area(&self) -> RECT {
        const HEIGHT: f32 = 90.0;
        let top = self.list.bottom.map_or(self.down as f32 + 6.0, |bottom| bottom as f32 - 6.0 - HEIGHT);
        self.stage.to_screen(crate::gfx::Rect::new(self.list.left as f32, top, self.list.width as f32, HEIGHT))
    }

    pub fn show(&mut self, popup: Popup, settings: &Settings, test_place: Option<(i32, i32)>) {
        // A conversation uses one pop-up, which always shows its newest message.
        self.shown.retain(|p| p.view.key != popup.view.key && (popup.conversation.is_none() || p.conversation != popup.conversation));
        if !self.is_pointed_at() {
            (self.pointer_came_at, self.has_pointer_moved) = (None, false);
        }
        // They stay together on one screen until the last one is gone.
        if !self.stage.is_visible {
            self.place(settings, test_place);
        }
        if settings.newest_first { self.shown.insert(0, popup) } else { self.shown.push(popup) };
        // A call that rings comes first, and the others never push it out.
        self.shown.sort_by_key(|p| p.view.call.is_none());
        let calls = self.shown.iter().filter(|p| p.view.call.is_some()).count();
        let most = calls.max(settings.most as usize);
        if settings.newest_first {
            self.shown.truncate(most);
        } else {
            let extra = self.shown.len().saturating_sub(most);
            self.shown.drain(calls..calls + extra);
        }
        self.arrange();
        if !self.stage.is_visible {
            self.stage.is_visible = true;
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = unsafe { SetWindowPos(self.stage.window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
        }
    }

    pub fn arrange(&mut self) {
        self.list.show(self.shown.iter().map(|p| Section { heading: None, cards: vec![p.view.clone()], is_stack: false }).collect(), false);
        self.stage.is_dirty = true;
    }

    pub fn remove(&mut self, key: &str) {
        let before = self.shown.len();
        self.shown.retain(|p| p.view.key != key);
        if self.shown.len() != before {
            self.arrange();
        }
    }

    /// Something about a call has changed.
    pub fn update(&mut self, view: CardView) {
        if let Some(popup) = self.shown.iter_mut().find(|p| p.view.key == view.key) {
            popup.view = view;
            self.arrange();
        }
    }

    /// The button on this pop-up says whether its code was copied.
    pub fn set_copied(&mut self, key: &str, worked: bool) {
        for popup in self.shown.iter_mut().filter(|p| p.view.key == key) {
            popup.view.copied = Some(worked);
        }
        self.arrange();
    }

    /// Pop-ups whose code was copied leave. The others can be pressed again.
    pub fn forget_copied(&mut self) {
        self.shown.retain(|p| p.view.copied != Some(true));
        for popup in &mut self.shown {
            popup.view.copied = None;
        }
        self.arrange();
    }

    pub fn remove_all(&mut self) {
        self.shown.clear();
        self.arrange();
    }

    /// Follows the pointer. The system also tells about one that rests where a pop-up appears.
    pub fn point_at(&mut self, x: f32, y: f32) {
        self.has_pointer_moved |= *self.pointer_came_at.get_or_insert((x, y)) != (x, y);
        self.stage.point_at(x, y);
    }

    /// A pointer that only rests there doesn't count. Otherwise one would stay during a whole film.
    fn is_pointed_at(&self) -> bool {
        self.stage.hover.is_some() && self.has_pointer_moved
    }

    /// Time passes. They stay while somebody points at one, so there's time to read or click.
    pub fn count_down(&mut self, seconds: f64, settings: &Settings) {
        let is_paused = settings.pause_on_hover && self.is_pointed_at() || self.stage.press.is_some();
        if is_paused || settings.seconds == 0.0 {
            return;
        }
        for popup in &mut self.shown {
            popup.left -= seconds;
        }
        let before = self.shown.len();
        self.shown.retain(|p| p.left > 0.0);
        if self.shown.len() != before {
            self.arrange();
        }
    }

    pub fn in_list(&self, x: f32, y: f32) -> (f64, f64) {
        (x as f64, y as f64 - self.down)
    }

    pub fn is_moving(&self) -> bool {
        self.stage.is_visible && self.list.is_moving()
    }

    pub fn step(&mut self, seconds: f64) {
        self.list.step(seconds);
        self.stage.is_dirty = true;
    }

    pub fn draw(&mut self, look: &Look) {
        if !self.stage.is_visible {
            return;
        }
        if self.list.is_empty() {
            self.hide();
            return;
        }
        let view = crate::gfx::Rect::new(0.0, 0.0, self.stage.width(), self.stage.height());
        let up = -self.down as f32;
        let spots = self.list.spots(up, view);
        self.stage.set_spots(spots);
        let hover = self.stage.hover.clone();
        let list = &mut self.list;
        if self.stage.draw(look, |canvas, panes| list.draw(canvas, look, panes, up, view, hover.as_ref())) {
            self.stage.present();
        } else {
            self.list.forget_drawings();
        }
    }

    fn hide(&mut self) {
        self.stage.is_visible = false;
        (self.stage.hover, self.stage.press) = (None, None);
        let _ = unsafe { ShowWindow(self.stage.window, SW_HIDE) };
        self.stage.set_spots(vec![]);
        self.stage.drop_drawings();
    }
}

/// Whether the choice of an edge means anything.
pub fn uses_edge(animation: Animation) -> bool {
    animation == Animation::Slide
}

/// The middle of the screen has no edge nearby.
pub fn has_side(place: Place) -> bool {
    place.index() % 3 != 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Rect;
    use crate::spot::{Hit, Spot};

    #[test]
    fn a_resting_pointer_does_not_hold_them() {
        let settings = Settings { seconds: 6.0, ..Default::default() };
        let popup = |key: &str| Popup { view: CardView { key: key.into(), ..Default::default() }, conversation: None, left: 6.0, is_own: false };
        let mut popups = Popups::new(HWND::default());
        popups.stage.is_visible = true; // Nothing here needs a screen then.
        popups.show(popup("first"), &settings, None);
        popups.stage.spots = vec![Spot::button(Hit::Card("first".into()), Rect::new(0.0, 0.0, 300.0, 90.0), "")];

        // It appears where the pointer rests. That can be told more than once.
        popups.point_at(50.0, 50.0);
        popups.point_at(50.0, 50.0);
        popups.count_down(5.0, &settings);
        assert_eq!(popups.shown[0].left, 1.0);

        // Somebody points at it, and goes on reading while another one comes.
        popups.point_at(51.0, 50.0);
        popups.show(popup("second"), &settings, None);
        popups.count_down(5.0, &settings);
        assert_eq!(popups.shown.len(), 2);

        popups.stage.pointer_left();
        popups.count_down(5.0, &settings);
        assert_eq!(popups.shown.iter().map(|p| p.view.key.as_str()).collect::<Vec<_>>(), ["second"]);

        // For a new one, where the pointer was before doesn't matter.
        popups.show(popup("third"), &settings, None);
        popups.point_at(51.0, 50.0);
        popups.count_down(5.0, &settings);
        assert_eq!(popups.shown.iter().map(|p| p.view.key.as_str()).collect::<Vec<_>>(), ["third"]);
    }
}
