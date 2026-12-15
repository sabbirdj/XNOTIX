//! Sounds for notifications and calls. Windows' own can't be given away, so XNOTIX makes some itself. The
//! ones that come with the desktop can be chosen too.

use crate::desktop::runtime_folder;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const RATE: u32 = 48_000;
const SYSTEM: &str = "/usr/share/sounds";

/// When a note starts, how high it is, how long it can be heard, and how loud.
type Note = (f32, f32, f32, f32);

/// What a note is made of: how much higher each part is, how loud, and how much faster it fades.
type Voice = &'static [(f32, f32, f32)];

const BELL: Voice = &[(1.0, 1.0, 1.0), (2.0, 0.35, 1.6), (2.76, 0.22, 2.4), (5.4, 0.10, 4.5)];
const WOOD: Voice = &[(1.0, 1.0, 1.0), (3.98, 0.30, 4.0), (9.2, 0.08, 9.0)];
const SOFT: Voice = &[(1.0, 1.0, 1.0), (2.0, 0.12, 1.5)];

struct Sound {
    name: &'static str,
    voice: Voice,
    notes: &'static [Note],
    /// How long the whole sound is. A ringtone starts again after that.
    seconds: f32,
}

const MESSAGES: [Sound; 7] = [
    Sound { name: "Chime.wav", voice: BELL, notes: &[(0.0, 1318.5, 0.5, 0.8), (0.11, 1760.0, 0.9, 1.0)], seconds: 1.1 },
    Sound { name: "Bell.wav", voice: BELL, notes: &[(0.0, 1046.5, 1.3, 1.0)], seconds: 1.4 },
    Sound { name: "Marimba.wav", voice: WOOD, notes: &[(0.0, 784.0, 0.35, 0.9), (0.1, 1046.5, 0.35, 0.9), (0.2, 1318.5, 0.6, 1.0)], seconds: 0.9 },
    Sound { name: "Knock.wav", voice: WOOD, notes: &[(0.0, 392.0, 0.18, 1.0), (0.13, 392.0, 0.25, 0.8)], seconds: 0.5 },
    Sound { name: "Glass.wav", voice: SOFT, notes: &[(0.0, 2093.0, 0.4, 0.5), (0.06, 2637.0, 0.4, 0.45), (0.12, 3136.0, 0.8, 0.5)], seconds: 1.0 },
    Sound { name: "Soft.wav", voice: SOFT, notes: &[(0.0, 659.3, 0.5, 0.9), (0.14, 880.0, 0.8, 0.9)], seconds: 1.1 },
    Sound { name: "Drop.wav", voice: SOFT, notes: &[(0.0, 1174.7, 0.16, 1.0), (0.07, 1568.0, 0.3, 0.8)], seconds: 0.5 },
];

const RINGS: [Sound; 3] = [
    Sound {
        name: "Melody.wav",
        voice: BELL,
        notes: &[
            (0.0, 659.3, 0.6, 0.8), (0.18, 784.0, 0.6, 0.8), (0.36, 987.8, 0.6, 0.8), (0.54, 1318.5, 1.0, 1.0), (0.9, 1174.7, 0.6, 0.8), (1.08, 987.8, 0.6, 0.8), (1.26, 784.0, 1.0, 0.9),
            (1.62, 880.0, 0.6, 0.8), (1.8, 987.8, 0.6, 0.8), (1.98, 1174.7, 1.2, 1.0),
        ],
        seconds: 3.4,
    },
    Sound {
        name: "Marimba ring.wav",
        voice: WOOD,
        notes: &[
            (0.0, 523.3, 0.4, 1.0), (0.15, 659.3, 0.4, 0.9), (0.3, 784.0, 0.4, 0.9), (0.45, 659.3, 0.4, 0.9), (0.6, 1046.5, 0.6, 1.0), (0.9, 784.0, 0.4, 0.9), (1.05, 659.3, 0.6, 0.9),
            (1.35, 587.3, 0.4, 1.0), (1.5, 698.5, 0.4, 0.9), (1.65, 880.0, 0.4, 0.9), (1.8, 784.0, 0.8, 1.0),
        ],
        seconds: 3.0,
    },
    Sound {
        name: "Classic ring.wav",
        voice: SOFT,
        notes: &[
            (0.0, 1046.5, 0.09, 1.0), (0.05, 1318.5, 0.09, 1.0), (0.1, 1046.5, 0.09, 1.0), (0.15, 1318.5, 0.09, 1.0), (0.2, 1046.5, 0.09, 1.0), (0.25, 1318.5, 0.09, 1.0), (0.3, 1046.5, 0.09, 1.0), (0.35, 1318.5, 0.25, 1.0),
            (0.7, 1046.5, 0.09, 1.0), (0.75, 1318.5, 0.09, 1.0), (0.8, 1046.5, 0.09, 1.0), (0.85, 1318.5, 0.09, 1.0), (0.9, 1046.5, 0.09, 1.0), (0.95, 1318.5, 0.09, 1.0), (1.0, 1046.5, 0.09, 1.0), (1.05, 1318.5, 0.25, 1.0),
        ],
        seconds: 3.0,
    },
];

impl Sound {
    fn samples(&self) -> Vec<f32> {
        let mut all = vec![0.0f32; (self.seconds * RATE as f32) as usize];
        for &(start, pitch, length, loud) in self.notes {
            let first = (start * RATE as f32) as usize;
            for (i, sample) in all.iter_mut().skip(first).enumerate() {
                let time = i as f32 / RATE as f32;
                // At the end of its length only a thousandth is left.
                let fading = -6.9 * time / length;
                if fading < -9.0 {
                    break;
                }
                let begin = (time / 0.003).min(1.0); // Without this it clicks.
                let wave: f32 = self.voice.iter().map(|(higher, part, faster)| part * (fading * faster).exp() * (std::f32::consts::TAU * pitch * higher * time).sin()).sum();
                *sample += wave * loud * begin;
            }
        }
        let loudest = all.iter().fold(0.01f32, |most, s| most.max(s.abs()));
        let end = all.len();
        for (i, sample) in all.iter_mut().enumerate() {
            let left = ((end - i) as f32 / (0.02 * RATE as f32)).min(1.0);
            *sample *= 0.5 / loudest * left;
        }
        all
    }

    fn wav(&self) -> Vec<u8> {
        let data: Vec<u8> = self.samples().iter().flat_map(|s| ((s * 32_767.0) as i16).to_le_bytes()).collect();
        let mut file = vec![];
        file.extend(b"RIFF");
        file.extend((36 + data.len() as u32).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        // Plain numbers, one channel.
        file.extend([1u16, 1].iter().flat_map(|n| n.to_le_bytes()));
        file.extend([RATE, RATE * 2].iter().flat_map(|n| n.to_le_bytes()));
        file.extend([2u16, 16].iter().flat_map(|n| n.to_le_bytes()));
        file.extend(b"data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        file
    }
}

/// The desktop's own sounds, as paths below its folder.
fn system_sounds(fits: impl Fn(&str, u64) -> bool) -> Vec<String> {
    let mut found = vec![];
    for folder in ["freedesktop/stereo", "ocean/stereo", "oxygen/stereo", "Yaru/stereo", "gnome/default/alerts", "LinuxMint/stereo", "Pop/stereo/notification"] {
        let files = std::fs::read_dir(Path::new(SYSTEM).join(folder)).into_iter().flatten().flatten();
        found.extend(files.filter_map(|file| {
            let (name, size) = (file.file_name().into_string().ok()?, file.metadata().ok()?.len());
            let is_sound = [".oga", ".ogg", ".wav"].iter().any(|end| name.ends_with(end));
            (is_sound && fits(&name, size)).then(|| format!("{folder}/{name}"))
        }));
    }
    found.sort();
    found
}

fn is_for_calls(name: &str) -> bool {
    ["phone", "alarm", "ring", "call"].iter().any(|word| name.contains(word))
}

/// The ones for messages, its own first.
pub fn sounds() -> Vec<String> {
    const WORDS: [&str; 9] = ["message", "bell", "complete", "information", "notification", "attention", "outcome", "click", "hum"];
    let others = system_sounds(|name, size| size < 120_000 && !is_for_calls(name) && WORDS.iter().any(|word| name.contains(word)));
    MESSAGES.iter().map(|s| s.name.into()).chain(others).collect()
}

/// The long ones, for calls.
pub fn ringtones() -> Vec<String> {
    RINGS.iter().map(|s| s.name.into()).chain(system_sounds(|name, _| is_for_calls(name) && !name.contains("outgoing"))).collect()
}

/// What the list of sounds says, such as "Message new instant (freedesktop)".
pub fn label(sound: &str) -> String {
    let (folder, file) = sound.rsplit_once('/').unwrap_or(("", sound));
    let words = file.rsplit_once('.').map_or(file, |(name, _)| name).replace(['-', '_'], " ");
    let mut letters = words.chars();
    let name: String = letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default();
    match folder.split('/').next() {
        Some(theme) if !theme.is_empty() => format!("{name} ({theme})"),
        _ => name,
    }
}

fn path_of(sound: &str) -> Option<PathBuf> {
    match MESSAGES.iter().chain(&RINGS).find(|s| s.name == sound) {
        Some(own) => {
            let folder = runtime_folder();
            let path = folder.join(format!("xnotix {}", own.name));
            if !path.exists() {
                std::fs::create_dir_all(&folder).ok()?;
                std::fs::write(&path, own.wav()).ok()?;
            }
            Some(path)
        }
        // Settings could have been copied from another PC.
        None => Some(Path::new(SYSTEM).join(sound)).filter(|p| !sound.contains("..") && p.is_file()),
    }
}

/// Only one sound plays at a time. Each has a number, and an older one stops when there's a newer one.
static NEWEST: AtomicU64 = AtomicU64::new(0);
static PLAYER: Mutex<Option<Child>> = Mutex::new(None);

pub fn play(sound: &str) {
    start(sound, false);
}

/// Plays a ringtone again and again, until `stop_sound`.
pub fn ring(sound: &str) {
    start(sound, true);
}

pub fn stop_sound() {
    NEWEST.fetch_add(1, Ordering::SeqCst);
    if let Some(mut child) = PLAYER.lock().ok().and_then(|mut player| player.take()) {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn start(sound: &str, again: bool) {
    stop_sound();
    let number = NEWEST.load(Ordering::SeqCst);
    let sound = sound.to_owned();
    std::thread::spawn(move || {
        let Some(path) = path_of(&sound) else { return };
        while play_once(&path, number) && again {}
    });
}

/// Returns false if nothing could play it, or if it was stopped.
fn play_once(path: &Path, number: u64) -> bool {
    // At least one of them is on every desktop.
    const PLAYERS: [(&str, &[&str]); 6] = [
        ("pw-play", &["--media-role=Notification"]),
        ("paplay", &["--property=media.role=event"]),
        ("aplay", &["-q"]),
        ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
        ("mpv", &["--no-video", "--really-quiet"]),
        ("play", &["-q"]),
    ];
    for (program, arguments) in PLAYERS {
        if program == "aplay" && path.extension().is_none_or(|e| e != "wav") {
            continue;
        }
        let Ok(child) = Command::new(program).args(arguments).arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { continue };
        if let Ok(mut player) = PLAYER.lock() {
            *player = Some(child);
        }
        loop {
            std::thread::sleep(Duration::from_millis(30));
            let Ok(mut player) = PLAYER.lock() else { return false };
            if NEWEST.load(Ordering::SeqCst) != number {
                // Stopped. If that was a moment too early for this one, it's still here.
                return false;
            }
            match player.as_mut().map(Child::try_wait) {
                Some(Ok(None)) => {}
                Some(Ok(Some(status))) => {
                    *player = None;
                    if status.success() {
                        return true;
                    }
                    break; // It can't, for example because its server isn't running.
                }
                _ => return false,
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_loud_enough_but_not_too_loud() {
        for sound in MESSAGES.iter().chain(&RINGS) {
            let samples = sound.samples();
            let loudest = samples.iter().fold(0.0f32, |most, s| most.max(s.abs()));
            assert!((0.3..=0.55).contains(&loudest), "{}: {loudest}", sound.name);
            assert!(samples[0].abs() < 0.01 && samples.last().unwrap().abs() < 0.01);
            assert_eq!(sound.wav().len(), 44 + samples.len() * 2);
        }
    }

    #[test]
    fn labels() {
        assert_eq!(label("Marimba ring.wav"), "Marimba ring");
        assert_eq!(label("freedesktop/stereo/message-new-instant.oga"), "Message new instant (freedesktop)");
    }
}
