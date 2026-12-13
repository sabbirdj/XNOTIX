//! Colors, and panes of glass. The glass shows a small, blurred copy of the desktop wallpaper, which
//! stays still while a pane moves, as if you look through it. That works on every PC, even with
//! transparency effects turned off, and never looks at what's on the screen.

use crate::gfx::{Bitmap, Canvas, Color, Picture, Rect, Stamp, fade};
use crate::settings::{Glass, Settings, Theme};
use crate::win;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;
use windows::Win32::Graphics::Gdi::{COLOR_BACKGROUND, GetSysColor};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub is_light: bool,
    pub solid: Color,
    pub hover: Color,
    pub shadow: Color,
    pub sheen: [Color; 2],
    pub rim: [Color; 4],
    pub control: Color,
    pub control_hover: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub accent: Color,
    pub good: Color,
    pub attention: Color,
    /// The control center: behind everything, and behind each group of settings.
    pub page: Color,
    pub group: Color,
    pub line: Color,
}

const DARK: Colors = Colors {
    is_light: false,
    solid: 0xFF2C2C2E,
    hover: 0x12FFFFFF,
    shadow: 0x0B000000,
    sheen: [0x12FFFFFF, 0x00FFFFFF],
    rim: [0x8CFFFFFF, 0x1FFFFFFF, 0x1AFFFFFF, 0x66FFFFFF],
    control: 0x24FFFFFF,
    control_hover: 0x38FFFFFF,
    text: 0xFFFFFFFF,
    text_secondary: 0xFFDADAE0,
    accent: 0xFF4DA3FF,
    good: 0xFF30D158,
    attention: 0xFFFF9F0A,
    page: 0xFF1C1C1E,
    group: 0xFF2C2C2E,
    line: 0x1FFFFFFF,
};

const LIGHT: Colors = Colors {
    is_light: true,
    solid: 0xFFF7F7FA,
    hover: 0x4DFFFFFF,
    shadow: 0x08000000,
    sheen: [0x66FFFFFF, 0x1AFFFFFF],
    rim: [0xFFFFFFFF, 0x59FFFFFF, 0x33FFFFFF, 0xD9FFFFFF],
    control: 0x1F000000,
    control_hover: 0x2E000000,
    text: 0xFF111113,
    text_secondary: 0xFF48484E,
    accent: 0xFF0057B8,
    good: 0xFF1B7A33,
    attention: 0xFFA34700,
    page: 0xFFF2F2F7,
    group: 0xFFFFFFFF,
    line: 0x1A000000,
};

/// How cards look, worked out from the settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub colors: Colors,
    /// What the glass shows. None means solid cards.
    pub backdrop: Option<Rc<Picture>>,
    pub opacity: f32,
    pub radius: f32,
    pub text: f32,
    pub lines: u32,
    pub shadow: bool,
    pub pictures: bool,
    pub color_emoji: bool,
}

/// Remembers the wallpaper, so that a change of the settings doesn't read it again.
#[derive(Default)]
pub struct Wallpaper {
    /// For testing: a picture to use instead of the real one.
    pub test_picture: Option<PathBuf>,
    read: Option<(PathBuf, SystemTime)>,
    picture: Option<Picture>,
}

const WIDTH: u32 = 320;

impl Wallpaper {
    /// The picture before it's blurred, for the control center's example.
    pub fn sample(&self) -> Option<&Picture> {
        self.picture.as_ref()
    }

    pub fn look(&mut self, settings: &Settings, forced: Option<&str>) -> Look {
        let is_light = match (forced, settings.theme) {
            (Some(theme), _) => theme == "light",
            (None, Theme::Light) => true,
            (None, Theme::Dark) => false,
            (None, Theme::Auto) => win::is_light_theme(),
        };
        let is_solid = settings.glass == Glass::Solid || win::is_high_contrast();
        Look {
            colors: if is_light { LIGHT } else { DARK },
            backdrop: (!is_solid).then(|| Rc::new(self.backdrop(settings, is_light))),
            opacity: if is_solid { 1.0 } else { settings.opacity as f32 / 100.0 },
            radius: settings.radius as f32,
            text: settings.text_size as f32 / 100.0,
            lines: settings.text_lines,
            shadow: settings.shadow,
            pictures: settings.pictures,
            color_emoji: settings.color_emoji,
        }
    }

    fn backdrop(&mut self, settings: &Settings, is_light: bool) -> Picture {
        self.refresh();
        let mut picture = self.picture.clone().unwrap_or_else(|| {
            let color = unsafe { GetSysColor(COLOR_BACKGROUND) };
            Picture { w: 1, h: 1, pixels: vec![(color >> 16) as u8, (color >> 8) as u8, color as u8, 255] }
        });
        let clear = settings.glass == Glass::Clear;
        // Clear glass blurs about a third as much.
        let radius = (settings.blur / 100.0 * if clear { 6.0 } else { 16.0 }).round() as usize;
        let (w, h) = (picture.w as usize, picture.h as usize);
        if radius > 0 && w > 1 && h > 1 {
            for _ in 0..3 {
                blur(&mut picture.pixels, w, h, 4, w * 4, radius);
                blur(&mut picture.pixels, h, w, w * 4, 4, radius);
            }
        }
        let tint = (settings.glass == Glass::Tinted).then_some((settings.tint, settings.tint_strength as f32 / 100.0));
        finish(&mut picture.pixels, is_light, clear, tint);
        picture
    }

    /// Reads the wallpaper again if it has changed.
    fn refresh(&mut self) {
        let path = self.test_picture.clone().or_else(|| {
            win::registry_text(r"Control Panel\Desktop", "WallPaper").filter(|w| !w.is_empty())?;
            // Windows' own copy, which is there for every kind of wallpaper.
            Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
        });
        let stamp = path.and_then(|p| Some((p.clone(), p.metadata().ok()?.modified().ok()?)));
        if stamp == self.read && (stamp.is_none() || self.picture.is_some()) {
            return;
        }
        self.picture = stamp.as_ref().and_then(|(path, _)| Picture::from_file(path, WIDTH)).map(|picture| {
            let shape = win::screens().first().map_or(16.0 / 9.0, |s| (s.bounds.right - s.bounds.left) as f64 / (s.bounds.bottom - s.bounds.top).max(1) as f64);
            crop(picture, shape)
        });
        self.read = stamp;
    }
}

/// Windows fills the screen and cuts off what doesn't fit.
fn crop(picture: Picture, shape: f64) -> Picture {
    let w = picture.w.min((picture.h as f64 * shape) as u32).max(1);
    let h = picture.h.min((picture.w as f64 / shape) as u32).max(1);
    let (left, top) = ((picture.w - w) / 2, (picture.h - h) / 2);
    let pixels = (top..top + h)
        .flat_map(|y| {
            let start = ((y * picture.w + left) * 4) as usize;
            picture.pixels[start..start + w as usize * 4].iter().copied()
        })
        .collect();
    Picture { w, h, pixels }
}

/// Averages each pixel with its neighbors. Three passes look like a camera blur.
fn blur(pixels: &mut [u8], length: usize, lines: usize, step: usize, line: usize, radius: usize) {
    let mut row = vec![0u32; length];
    let last = length - 1;
    for channel in 0..3 {
        for y in 0..lines {
            let start = y * line + channel;
            for (x, value) in row.iter_mut().enumerate() {
                *value = pixels[start + x * step] as u32;
            }
            let mut sum: u32 = row[0] * radius as u32 + (0..=radius).map(|x| row[x.min(last)]).sum::<u32>();
            for x in 0..length {
                pixels[start + x * step] = (sum / (2 * radius as u32 + 1)) as u8;
                sum = sum + row[(x + radius + 1).min(last)] - row[x.saturating_sub(radius)];
            }
        }
    }
}

/// Keeps the colors but narrows the brightness, so text is readable on any wallpaper.
fn finish(pixels: &mut [u8], is_light: bool, clear: bool, tint: Option<(u32, f32)>) {
    let (darkest, range, color) = match (is_light, clear) {
        (true, false) => (208.0, 0.16, 0.30),
        (false, false) => (36.0, 0.19, 0.40),
        (true, true) => (192.0, 0.24, 0.45),
        (false, true) => (18.0, 0.27, 0.48),
    };
    let brightness = |c: [f32; 3]| 0.114 * c[0] + 0.587 * c[1] + 0.299 * c[2];
    // The tint is made as bright as the glass, so it only changes the color.
    let tint = tint.map(|(rgb, strength)| {
        let c = [(rgb & 0xFF) as f32, (rgb >> 8 & 0xFF) as f32, (rgb >> 16 & 0xFF) as f32];
        let own = brightness(c);
        let reach = if is_light { 0.45 } else { 0.55 };
        (c.map(|v| (v - own) * reach), strength)
    });
    for pixel in pixels.chunks_exact_mut(4) {
        let c = [pixel[0] as f32, pixel[1] as f32, pixel[2] as f32];
        let own = brightness(c);
        let level = darkest + range * own;
        let mut result = [0.0; 3];
        for channel in 0..3 {
            let mut value = color * (c[channel] - own);
            if let Some((tint, strength)) = tint {
                value = value * (1.0 - strength) + tint[channel] * strength * 1.6;
            }
            result[channel] = (level + value).clamp(0.0, 255.0);
        }
        let result = keep_readable(result, is_light);
        for channel in 0..3 {
            pixel[channel] = result[channel] as u8;
        }
        pixel[3] = 255;
    }
}

/// Strong colors can be brighter or darker than they seem, so this moves the last few back to where
/// the gray text still has a contrast of 4.5 to 1.
fn keep_readable(color: [f32; 3], is_light: bool) -> [f32; 3] {
    let light = |c: [f32; 3]| {
        let l = c.map(|v| (v / 255.0).powf(2.2));
        0.0722 * l[0] + 0.7152 * l[1] + 0.2126 * l[2]
    };
    let now = light(color);
    if is_light && now < 0.50 {
        // Mixes in white until it's bright enough.
        let mut color = color;
        while light(color) < 0.50 {
            color = color.map(|v| v + (255.0 - v) * 0.08);
        }
        color
    } else if !is_light && now > 0.105 {
        color.map(|v| v * (0.105 / now).powf(1.0 / 2.2))
    } else {
        color
    }
}

/// What a window keeps ready for drawing its panes.
#[derive(Default)]
pub struct Panes {
    backdrop: Option<(Rc<Picture>, Bitmap)>,
    frames: HashMap<(u32, u32, u32), Stamp>,
    /// The whole screen, seen from the window.
    pub screen: Rect,
}

/// Room around a pane for its shadow.
const SPREAD: f32 = 13.0;

impl Panes {
    pub fn forget(&mut self) {
        self.backdrop = None;
        self.frames.clear();
    }

    /// `rect` is already scaled. `scale` only says how much, for the edge.
    pub fn draw(&mut self, canvas: &Canvas, look: &Look, rect: Rect, radius: f32, scale: f32, opacity: f32, is_hot: bool) {
        if rect.w < 2.0 || rect.h < 2.0 || opacity <= 0.0 {
            return;
        }
        let radius = radius.min(rect.w / scale / 2.0).min(rect.h / scale / 2.0);
        match &look.backdrop {
            Some(picture) => {
                if !self.backdrop.as_ref().is_some_and(|(shown, _)| Rc::ptr_eq(shown, picture)) {
                    self.backdrop = canvas.bitmap(picture).map(|bitmap| (picture.clone(), bitmap));
                }
                if let Some((_, bitmap)) = &self.backdrop {
                    canvas.window_onto(bitmap, self.screen, rect, radius * scale, opacity * look.opacity);
                }
            }
            None => canvas.fill(rect, radius * scale, fade(look.colors.solid, opacity)),
        }
        if is_hot {
            canvas.fill(rect, radius * scale, fade(look.colors.hover, opacity));
        }

        let (w, h) = (rect.w / scale, rect.h / scale);
        let pixels = |v: f32| (v * canvas.scale).round() as u32;
        if self.frames.len() > 24 {
            self.frames.clear(); // Cards that change their height need a new one on every frame.
        }
        let key = (pixels(w), pixels(h), pixels(radius));
        let frame = match self.frames.entry(key) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => match frame(canvas, look, w, h, radius) {
                Some(frame) => entry.insert(frame),
                None => return,
            },
        };
        canvas.stamp(frame, rect.x - SPREAD * scale, rect.y - SPREAD * scale, scale, f32::MAX, opacity);
    }
}

/// The shadow and the light on the glass.
fn frame(canvas: &Canvas, look: &Look, w: f32, h: f32, radius: f32) -> Option<Stamp> {
    canvas.prepare(w + 2.0 * SPREAD, h + 2.0 * SPREAD, |canvas| {
        let rect = Rect::new(SPREAD, SPREAD, w, h);
        let colors = &look.colors;
        if look.shadow {
            canvas.shadow(rect, radius, colors.shadow);
        }
        if look.backdrop.is_some() {
            canvas.fill_gradient(rect, radius, &[(0.0, colors.sheen[0]), (0.5, colors.sheen[1])]);
        }
        canvas.stroke_gradient(rect, radius, &[(0.0, colors.rim[0]), (0.35, colors.rim[1]), (0.7, colors.rim[2]), (1.0, colors.rim[3])]);
    })
}

/// A switch that's 46 wide and 26 high. `along` goes from 0 for off to 1 for on.
pub fn draw_switch(canvas: &Canvas, colors: &Colors, track: Rect, along: f32) {
    canvas.fill(track, 13.0, if colors.is_light { 0xFFC9C9CF } else { 0xFF5A5A5F });
    canvas.fill(track, 13.0, fade(if colors.is_light { 0xFF1F9A40 } else { 0xFF30D158 }, along));
    let x = track.x + 13.0 + (track.w - 26.0) * along.clamp(-0.05, 1.05);
    canvas.circle(x, track.y + 13.5, 11.5, 0x22000000);
    canvas.circle(x, track.y + 13.0, 11.0, 0xFFFFFFFF);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
        let light = |c: [f32; 3]| {
            let l = c.map(|v| if v / 255.0 <= 0.03928 { v / 255.0 / 12.92 } else { ((v / 255.0 + 0.055) / 1.055).powf(2.4) });
            0.0722 * l[0] + 0.7152 * l[1] + 0.2126 * l[2]
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Text has to stay readable on every wallpaper color, with every glass style.
    #[test]
    fn text_is_readable() {
        let bgr = |c: Color| [(c & 0xFF) as f32, (c >> 8 & 0xFF) as f32, (c >> 16 & 0xFF) as f32];
        let mut worst = f32::MAX;
        for colors in [DARK, LIGHT] {
            for (clear, tint) in [(false, None), (true, None), (false, Some(0xFF0000)), (false, Some(0x0A84FF)), (false, Some(0xFFD60A)), (false, Some(0xFFFFFF))] {
                for strength in [0.05, 0.8] {
                    for wallpaper in [[0, 0, 0], [255, 255, 255], [255, 0, 0], [0, 255, 0], [0, 0, 255], [0, 255, 255], [255, 255, 0], [128, 128, 128]] {
                        let mut pixel = [wallpaper[0], wallpaper[1], wallpaper[2], 255];
                        finish(&mut pixel, colors.is_light, clear, tint.map(|t| (t, strength)));
                        let back = [pixel[0] as f32, pixel[1] as f32, pixel[2] as f32];
                        let ratio = contrast(bgr(colors.text_secondary), back);
                        worst = worst.min(ratio);
                        assert!(ratio >= 4.5, "{ratio:.1} for {wallpaper:?}, light {}, clear {clear}, tint {tint:?} {strength}", colors.is_light);
                    }
                }
            }
        }
        println!("worst contrast {worst:.1}");
    }

    #[test]
    fn blur_keeps_a_plain_picture() {
        let mut pixels = [10, 20, 30, 255].repeat(50 * 20);
        blur(&mut pixels, 50, 20, 4, 200, 16);
        blur(&mut pixels, 20, 50, 200, 4, 16);
        assert!(pixels.chunks(4).all(|p| p == [10, 20, 30, 255]));
    }

    #[test]
    fn crop_keeps_the_middle() {
        let picture = Picture { w: 4, h: 1, pixels: vec![0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3] };
        assert_eq!(crop(picture, 2.0).pixels, [1, 1, 1, 1, 2, 2, 2, 2]);
    }
}
