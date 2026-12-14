//! What's on a card: who it's from, the text and the pictures.

use crate::gfx::{Canvas, Color, Font, Picture, Rect, Text, TextStyle, text};
use crate::glass::Look;
use std::rc::Rc;

/// Everything a card shows, worked out beforehand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardView {
    pub key: String,
    pub app: String,
    pub title: String,
    pub subtitle: String,
    pub text: String,
    pub when: String,
    /// "2 more" on the top card of a stack.
    pub more: Option<String>,
    /// A one-time code that can be copied.
    pub code: Option<String>,
    /// The button for it was just pressed, and whether that worked.
    pub copied: Option<bool>,
    /// It's a call that rings, with buttons to answer it.
    pub call: Option<CallView>,
    pub is_expanded: bool,
    pub clearable: bool,
    pub icon: Option<Rc<Picture>>,
    pub photo: Option<Rc<Picture>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CallView {
    pub can_decline: bool,
    pub is_silenced: bool,
    /// The button that was pressed, until the phone has done it.
    pub asked: Option<Asked>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asked {
    Decline,
    Silence,
    /// The phone should have declined it by now.
    DeclineFailed,
}

impl CallView {
    /// What the button says and whether it can be pressed.
    fn decline(&self) -> Option<(&'static str, bool)> {
        self.can_decline.then_some(match self.asked {
            Some(Asked::Decline) => ("Declining…", false),
            Some(Asked::DeclineFailed) => ("Try again", true),
            _ => ("Decline", true),
        })
    }

    fn silence(&self) -> (&'static str, bool) {
        match self.asked {
            _ if self.is_silenced => ("Silenced", false),
            Some(Asked::Silence) => ("Silencing…", false),
            _ => ("Silence", true),
        }
    }
}

impl CardView {
    pub fn spoken(&self) -> String {
        let title = if self.title == self.app { "" } else { &self.title };
        let parts = [&self.app, title, &self.subtitle, &self.text, &self.when, self.more.as_deref().unwrap_or("")];
        parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
    }

    /// What the button for the code says.
    pub fn code_label(&self) -> Option<String> {
        let code = self.code.as_ref()?;
        Some(match self.copied {
            None => format!("Copy {code}"),
            Some(true) => "Copied".into(),
            Some(false) => "Try again".into(),
        })
    }
}

const LEFT: f32 = 14.0;
const TOP: f32 = 13.0;
const RIGHT: f32 = 16.0;
const BOTTOM: f32 = 14.0;
const PICTURE: f32 = 40.0;

/// Dark enough for white text, on light and dark cards.
const DECLINE: Color = 0xFFD70015;

const CALL_GAP: f32 = 8.0;
/// Room for the sign on a button.
const CALL_ICON: f32 = 21.0;

pub struct CallButton {
    pub rect: Rect,
    pub label: &'static str,
    pub is_active: bool,
    pub declines: bool,
    text: Text,
}

/// A card's texts, measured for one width.
pub struct Face {
    pub height: f32,
    /// Where the button for copying the code is, on the card.
    pub code_button: Option<Rect>,
    pub call_buttons: Vec<CallButton>,
    column: f32,
    column_height: f32,
    title: Text,
    when: Text,
    subtitle: Option<Text>,
    text: Option<Text>,
    more: Option<Text>,
    code: Option<Text>,
}

impl Face {
    pub fn new(view: &CardView, look: &Look, width: f32) -> Self {
        let size = look.text;
        let column = if look.pictures { LEFT + PICTURE + 12.0 } else { 18.0 };
        let room = (width - column - RIGHT).max(40.0);

        let when = text(&view.when, TextStyle::one(Font::Normal, 12.0 * size), room);
        let title = text(&view.title, TextStyle::one(Font::Bold, 14.0 * size), room - when.w - 10.0);
        let some = |content: &str, style, width| (!content.is_empty()).then(|| text(content, style, width));
        let subtitle = some(&view.subtitle, TextStyle::one(Font::Bold, 14.0 * size), room);
        let lines = if view.is_expanded { 0 } else { look.lines };
        let body = some(&view.text, TextStyle::many(Font::Normal, 14.0 * size, lines.max(if lines == 1 { 1 } else { 0 })), room);
        let more = view.more.as_deref().map(|m| text(m, TextStyle::one(Font::Normal, 12.0 * size), room));
        let label = |content: &str| text(content, TextStyle::one(Font::Bold, 13.0 * size), room - 28.0);
        let code = view.code_label().map(|c| label(&c));
        // The button keeps its size while it says something else.
        let code_width = view.code.as_deref().map_or(0.0, |c| label(&format!("Copy {c}")).w);

        let mut height = title.h;
        height += subtitle.as_ref().map_or(0.0, |t| t.h) + body.as_ref().map_or(0.0, |t| t.h);
        height += more.as_ref().map_or(0.0, |t| t.h + 2.0);
        let call: Vec<_> = view.call.iter().flat_map(|c| [c.decline().map(|b| (true, b)), Some((false, c.silence()))]).flatten().collect();
        let call_text = |label| text(label, TextStyle::one(Font::Bold, 13.0 * size), room / call.len() as f32 - CALL_ICON - 16.0);
        let call_top = height + 9.0;
        let mut call_buttons: Vec<CallButton> = vec![];
        for (i, (declines, (label, is_active))) in call.iter().copied().enumerate() {
            // Next to each other, as wide as the text above.
            let (text, width) = (call_text(label), (room - CALL_GAP * (call.len() - 1) as f32) / call.len() as f32);
            let rect = Rect::new(column + i as f32 * (width + CALL_GAP), 0.0, width, (text.h + 14.0).ceil());
            height = call_top + rect.h + 1.0;
            call_buttons.push(CallButton { rect, label, is_active, declines, text });
        }
        let code_top = height + 7.0;
        if let Some(code) = &code {
            height = code_top + code.h + 10.0;
        }
        let total = height.max(if look.pictures { PICTURE } else { 0.0 }) + TOP + BOTTOM;
        let top = (total + TOP - BOTTOM - height) / 2.0;
        for button in &mut call_buttons {
            button.rect.y = top + call_top;
        }
        Self {
            height: total.ceil(),
            code_button: code.as_ref().map(|c| Rect::new(column, top + code_top, code_width + 28.0, c.h + 10.0)),
            call_buttons,
            column,
            column_height: height,
            title,
            when,
            subtitle,
            text: body,
            more,
            code,
        }
    }

    pub fn draw(&self, canvas: &Canvas, view: &CardView, look: &Look, width: f32) {
        let colors = &look.colors;
        if look.pictures {
            self.draw_picture(canvas, view, look, (self.height + TOP - BOTTOM - PICTURE) / 2.0);
        }
        let mut y = (self.height + TOP - BOTTOM - self.column_height) / 2.0;
        canvas.text(&self.title, self.column, y, colors.text);
        canvas.text(&self.when, width - RIGHT - self.when.w, y + (self.title.h - self.when.h) / 2.0 + 0.5, colors.text_secondary);
        y += self.title.h;
        for (part, color, gap) in [(&self.subtitle, colors.text, 0.0), (&self.text, colors.text, 0.0), (&self.more, colors.text_secondary, 2.0)] {
            if let Some(part) = part {
                canvas.text(part, self.column, y + gap, color);
                y += part.h + gap;
            }
        }
        if let (Some(code), Some(button)) = (&self.code, self.code_button) {
            canvas.fill(button, button.h / 2.0, colors.control);
            canvas.text_centered(code, button, colors.text);
        }
        for CallButton { rect, is_active, declines, text, .. } in &self.call_buttons {
            let (back, front) = match (declines, is_active) {
                (true, true) => (DECLINE, 0xFFFFFFFF),
                (_, true) => (colors.control, colors.text),
                (_, false) => (colors.control, colors.text_secondary),
            };
            canvas.fill(*rect, rect.h / 2.0, back);
            let x = rect.x + (rect.w - CALL_ICON - text.w) / 2.0;
            canvas.icon(if *declines { '\u{E778}' } else { '\u{E74F}' }, 13.0, Rect::new(x - 3.0, rect.y, CALL_ICON, rect.h), front);
            canvas.text(text, x + CALL_ICON, rect.y + (rect.h - text.h) / 2.0, front);
        }
    }

    fn draw_picture(&self, canvas: &Canvas, view: &CardView, look: &Look, y: f32) {
        let place = Rect::new(LEFT, y, PICTURE, PICTURE);
        if let Some(photo) = &view.photo {
            canvas.picture(photo, place, PICTURE / 2.0);
            if let Some(icon) = &view.icon {
                canvas.picture(icon, Rect::new(place.right() - 15.0, place.bottom() - 16.0, 18.0, 18.0), 5.0);
            }
        } else if let Some(icon) = &view.icon {
            canvas.picture(icon, place, 10.0);
        } else {
            // The app's first letter, until its icon arrives.
            let letter = view.app.chars().next().map_or("?".into(), |c| c.to_uppercase().to_string());
            canvas.fill(place, 10.0, look.colors.control);
            canvas.text_centered(&text(&letter, TextStyle::one(Font::Bold, 18.0), PICTURE), place, look.colors.text);
        }
    }
}
