//! Small helpers around the system, like `win.rs` in the Windows version.

use crate::gfx::Picture;
use crate::policy::Clock;
use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};
use std::path::Path;

pub use crate::desktop::*;
pub use crate::sound::{play, ring, ringtones, sounds, stop_sound};
pub use crate::x11::*;

pub fn is_same(one: &Path, other: &Path) -> bool {
    one == other || one.canonicalize().is_ok_and(|one| other.canonicalize().is_ok_and(|other| one == other))
}

/// What the system says about the user right now.
#[derive(PartialEq)]
pub enum Attention {
    Normal,
    FullScreen,
    Away,
}

pub fn attention() -> Attention {
    if is_locked() {
        Attention::Away
    } else if is_full_screen() {
        Attention::FullScreen
    } else {
        Attention::Normal
    }
}

pub fn overlap(a: &Area, b: &Area) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

// Time

/// Milliseconds since 1970, like the phone's times.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn local(time: i64) -> ZonedDateTime {
    Timestamp::from_millisecond(time).unwrap_or_default().to_zoned_datetime(TimeZone::system())
}

pub fn clock() -> Clock {
    let time = local(now());
    Clock { minute: time.hour() as u32 * 60 + time.minute() as u32, day: time.weekday().to_sunday_zero_offset() as u32 }
}

/// Such as "23:00" or "11:00 PM", as the user's desktop has it.
pub fn time_of_day(minute: u32) -> String {
    format_time(minute, has_twelve_hours())
}

fn format_time(minute: u32, twelve: bool) -> String {
    let (hour, minute) = (minute / 60 % 24, minute % 60);
    if twelve {
        format!("{}:{minute:02} {}", (hour + 11) % 12 + 1, if hour < 12 { "AM" } else { "PM" })
    } else {
        format!("{hour:02}:{minute:02}")
    }
}

/// "now", "5m ago", "2h ago", "Yesterday, 18:30" or "3 Dec".
pub fn relative_time(time: i64, now: i64) -> String {
    let minutes = (now - time) / 60_000;
    let (then, today) = (local(time), local(now).date());
    if minutes < 1 {
        "now".into()
    } else if minutes < 60 {
        format!("{minutes}m ago")
    } else if then.date() == today {
        format!("{}h ago", minutes / 60)
    } else if today.yesterday().is_ok_and(|yesterday| then.date() == yesterday) {
        format!("Yesterday, {}", time_of_day(then.hour() as u32 * 60 + then.minute() as u32))
    } else {
        then.strftime("%-d %b").to_string()
    }
}

// Menus

pub struct MenuItem {
    pub text: String,
    pub checked: bool,
}

impl MenuItem {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), checked: false }
    }

    pub fn checked(text: impl Into<String>, checked: bool) -> Self {
        Self { text: text.into(), checked }
    }

    pub fn line() -> Self {
        Self::new("")
    }
}

// The program's icon

/// The smallest picture in the icon file that's big enough.
fn icon_data(size: u32) -> Option<&'static [u8]> {
    const FILE: &[u8] = include_bytes!("../assets/app.ico");
    let count = u16::from_le_bytes([FILE[4], FILE[5]]) as usize;
    let entry = |i: usize| &FILE[6 + 16 * i..22 + 16 * i];
    let width = |e: &[u8]| if e[0] == 0 { 256 } else { e[0] as u32 };
    let best = (0..count).map(entry).filter(|e| width(e) >= size).min_by_key(|e| width(e)).or_else(|| (0..count).map(entry).next_back())?;
    let number = |at: usize| u32::from_le_bytes([best[at], best[at + 1], best[at + 2], best[at + 3]]) as usize;
    Some(&FILE[number(12)..number(12) + number(8)])
}

/// At this size, from the file that's built in.
pub fn icon(size: u32) -> Option<Picture> {
    Picture::from_png(icon_data(256)?, size)
}

/// The biggest one, as a file.
pub fn icon_file() -> &'static [u8] {
    icon_data(256).unwrap_or_default()
}

/// 0xAARRGGBB numbers whose colors aren't multiplied by alpha, which is what task bars want.
pub fn icon_numbers(size: u32) -> Vec<u32> {
    let Some(picture) = icon(size) else { return vec![] };
    let number = |p: &[u8]| {
        let alpha = p[3] as u32;
        let part = |v: u8| (v as u32 * 255 + alpha / 2).checked_div(alpha).unwrap_or(0).min(255);
        alpha << 24 | part(p[2]) << 16 | part(p[1]) << 8 | part(p[0])
    };
    picture.pixels.chunks_exact(4).map(number).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_times() {
        let now = now();
        assert_eq!(relative_time(now - 10_000, now), "now");
        assert_eq!(relative_time(now + 10_000, now), "now");
        assert_eq!(relative_time(now - 5 * 60_000, now), "5m ago");
        assert!(relative_time(now - 10 * 86_400_000, now).len() >= 5);
    }

    #[test]
    fn both_kinds_of_clocks() {
        assert_eq!((format_time(23 * 60, false), format_time(23 * 60, true)), ("23:00".into(), "11:00 PM".into()));
        assert_eq!((format_time(5, false), format_time(5, true)), ("00:05".into(), "12:05 AM".into()));
        assert_eq!(format_time(12 * 60 + 30, true), "12:30 PM");
    }

    #[test]
    fn has_an_icon() {
        assert_eq!(icon(256).map(|p| (p.w, p.h)), Some((256, 256)));
        assert_eq!((icon_numbers(22).len(), icon_file().starts_with(b"\x89PNG")), (22 * 22, true));
    }
}
