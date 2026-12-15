//! Looks for newer versions and gets them. Nothing here runs before the user has said yes, or presses "Check now".
//!
//! The website only says what's newest. It can't decide what runs on this PC: every new program carries a
//! signature, and the key that makes it isn't on the website. `windows/sign-update.ps1` puts it at the end of the
//! program, before `package.sh` packs that as a .tar.gz:
//!
//!   the program | its version, 16 bytes | signature of everything before | "XNOTIXup"

use crate::crypto;
use crate::install::{self, Places, VERSION, is_newer};
use crate::sys;
use flate2::read::GzDecoder;
use serde::Deserialize;
use std::io::{self, Read};
use std::sync::Arc;
use std::time::Duration;

const ADDRESS: &str = "https://xeroxviper.tech/api/updates/xnotix/linux";
pub const WEBSITE: &str = "https://xeroxviper.tech/apps/xnotix";
/// The modulus of the key that signs updates. It's the one that also signs the phone app.
const KEY: &[u8] = include_bytes!("../../windows/assets/update-key.bin");

const MARK: &[u8] = b"XNOTIXup";
/// Every program for Linux begins with this.
const ELF: &[u8] = b"\x7fELF";
const VERSION_ROOM: usize = 16;

/// How long to wait after the last check, and after one that failed.
pub const DAY: i64 = 24 * 60 * 60_000;
pub const RETRY: i64 = 30 * 60_000;

/// More than the program will ever need. A wrong answer must not fill the memory.
const MOST: usize = 100_000_000;
const MOST_ANSWER: usize = 1_000_000;

/// What the website says about a newer version.
#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub version: String,
    /// What's new, in Markdown.
    #[serde(default)]
    pub notes: String,
    pub file: File,
}

#[derive(Clone, Debug, Deserialize)]
pub struct File {
    pub size: usize,
    pub sha256: String,
    pub url: String,
}

impl Release {
    pub fn megabytes(&self) -> String {
        format!("{:.1} MB", self.file.size as f64 / 1_000_000.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    Offline,
    /// The website answered something else.
    Website,
    /// It has none for Linux.
    Missing,
    /// Somebody changed the file, or it broke on the way.
    NotGenuine,
    Disk,
    /// The PC is too old for the encryption that this uses.
    OldPc,
}

impl Problem {
    pub fn text(self) -> &'static str {
        match self {
            Problem::Offline => "The website can't be reached. Check your internet connection.",
            Problem::Website => "The website gave an answer that XNOTIX doesn't understand. Try again later.",
            Problem::Missing => "The website doesn't have XNOTIX for Linux yet.",
            Problem::NotGenuine => "The file isn't a genuine version of XNOTIX, so it wasn't opened. Nothing was changed.",
            Problem::Disk => "The new version can't be saved. Check whether the drive is full.",
            Problem::OldPc => "XNOTIX can't look for updates on a PC with such an old processor. You can get them from the website instead.",
        }
    }
}

/// What the thread that does the work tells the widget.
pub enum News {
    /// None: this is the newest version.
    Checked { result: Result<Option<Release>, Problem>, by_hand: bool },
    /// How much of the file is there, from 0 to 1.
    Got(f64),
    Failed(Problem),
    /// The new version is there, so the widget starts again.
    Started,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Newest,
    Loading(f64),
    Starting,
    Failed(Problem),
}

/// Where a test copy finds its own website and key. Other copies only know the real ones.
#[derive(Clone, Default)]
pub struct Source {
    address: Option<String>,
    key: Option<Vec<u8>>,
}

impl Source {
    #[cfg(feature = "snapshots")]
    pub fn new(data: Option<&std::path::Path>) -> Self {
        let read = |name: &str| std::fs::read(data?.join(name)).ok();
        Self { address: read("update-address.txt").map(|a| String::from_utf8_lossy(&a).trim().into()), key: read("update-key.bin") }
    }

    #[cfg(not(feature = "snapshots"))]
    pub fn new(_: Option<&std::path::Path>) -> Self {
        Self::default()
    }

    /// Asks whether there's a newer version. Only this version's number goes out.
    pub fn check(&self) -> Result<Option<Release>, Problem> {
        let address = self.address.as_deref().unwrap_or(ADDRESS);
        let answer = get(&format!("{address}?current={VERSION}"), MOST_ANSWER, &|_| {})?;
        if answer.is_empty() {
            return Ok(None);
        }
        let release: Release = serde_json::from_slice(&answer).map_err(|_| Problem::Website)?;
        if !is_version(&release.version) || release.file.size > MOST {
            return Err(Problem::Website);
        }
        Ok(is_newer(&release.version, VERSION).then_some(release))
    }

    /// Gets the new version, makes sure that it's genuine, and puts it in the place of this one. The widget that
    /// runs now isn't touched by that, until it starts again.
    pub fn install(&self, release: &Release, places: &Places, tell: &dyn Fn(f64)) -> Result<(), Problem> {
        let data = get(&release.file.url, release.file.size, &|got| tell(got as f64 / release.file.size.max(1) as f64))?;
        let hash: String = crypto::sha256(&data).iter().map(|b| format!("{b:02x}")).collect();
        if !hash.eq_ignore_ascii_case(&release.file.sha256) {
            return Err(Problem::NotGenuine);
        }
        let program = unpack(&data).ok_or(Problem::NotGenuine)?;
        let signed = signed_version(&program, self.key.as_deref().unwrap_or(KEY));
        // An old version is signed too. The website must not be able to bring one back under a new number.
        if signed.as_deref() != Some(&release.version) || !is_newer(&release.version, VERSION) {
            return Err(Problem::NotGenuine);
        }
        install::replace(&places.exe(), &program).map_err(|_| Problem::Disk)
    }
}

fn is_version(text: &str) -> bool {
    text.len() <= VERSION_ROOM && text.split('.').count() >= 2 && text.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The program in a .tar.gz from `package.sh`. Nothing else in there is needed. Whether the program is genuine
/// isn't known yet, so this only copies it into memory, and never more than `MOST`.
fn unpack(archive: &[u8]) -> Option<Vec<u8>> {
    const BLOCK: usize = 512;
    let mut files = GzDecoder::new(archive).take(MOST as u64);
    let mut header = [0; BLOCK];
    loop {
        // Each file has a block that begins with its name. Its size is there too, written in base 8.
        files.read_exact(&mut header).ok()?;
        let text = |from: usize, length: usize| std::str::from_utf8(header[from..from + length].split(|b| *b == 0).next()?).ok();
        let name = text(0, 100)?;
        let size = usize::from_str_radix(text(124, 12)?.trim(), 8).ok().filter(|size| *size <= MOST)?;
        if name.ends_with("/xnotix") {
            let mut program = vec![];
            files.take(size as u64).read_to_end(&mut program).ok()?;
            return (program.len() == size).then_some(program);
        }
        let rest = size.next_multiple_of(BLOCK) as u64;
        if io::copy(&mut files.by_ref().take(rest), &mut io::sink()).ok()? != rest {
            return None;
        }
    }
}

/// The version that somebody with the key has signed, or None if this isn't a signed program.
pub fn signed_version(file: &[u8], key: &[u8]) -> Option<String> {
    let rest = file.strip_suffix(MARK)?;
    let (signed, signature) = rest.split_at(rest.len().checked_sub(key.len())?);
    if !signed.starts_with(ELF) || signed.len() < ELF.len() + VERSION_ROOM || !crypto::is_signed(key, &crypto::sha256(signed), signature) {
        return None;
    }
    let version = String::from_utf8(signed[signed.len() - VERSION_ROOM..].iter().copied().take_while(|b| *b != 0).collect()).ok()?;
    is_version(&version).then_some(version)
}

// The internet

fn agent() -> Result<ureq::Agent, Problem> {
    #[cfg(target_arch = "x86_64")]
    {
        // Without these the encryption would stop the whole program. Every PC since about 2014 has them.
        let has_all = is_x86_feature_detected!("aes") && is_x86_feature_detected!("pclmulqdq") && is_x86_feature_detected!("bmi1") && is_x86_feature_detected!("adx");
        if !has_all || !is_x86_feature_detected!("avx") || !is_x86_feature_detected!("avx2") {
            return Err(Problem::OldPc);
        }
    }
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(Arc::new(rustls_graviola::default_provider())).build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(!cfg!(any(test, feature = "snapshots")))
        .user_agent(format!("XNOTIX/{VERSION}"))
        .accept("")
        .accept_encoding("")
        .http_status_as_error(false)
        .timeout_resolve(Some(Duration::from_secs(15)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(600)))
        .build();
    Ok(config.into())
}

/// Gets what's at this address. Empty if the website says that there's nothing. Only over HTTPS, also when the
/// website leads somewhere else.
fn get(address: &str, most: usize, tell: &dyn Fn(usize)) -> Result<Vec<u8>, Problem> {
    if !address.starts_with("https://") && !cfg!(any(test, feature = "snapshots")) {
        return Err(Problem::Website);
    }
    let problem = |error: ureq::Error| match error {
        ureq::Error::Io(_) | ureq::Error::Timeout(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => Problem::Offline,
        _ => Problem::Website,
    };
    let answer = agent()?.get(address).call().map_err(problem)?;
    match answer.status().as_u16() {
        200 => {}
        204 => return Ok(vec![]),
        404 => return Err(Problem::Missing),
        _ => return Err(Problem::Website),
    }
    let mut body = answer.into_body().into_reader();
    let (mut data, mut part) = (vec![], vec![0u8; 64 * 1024]);
    loop {
        let length = body.read(&mut part).map_err(|_| Problem::Offline)?;
        if length == 0 {
            return Ok(data);
        }
        data.extend(&part[..length]);
        if data.len() > most {
            return Err(Problem::Website);
        }
        tell(data.len());
    }
}

/// Only the widget in the user's own folder can be replaced. One from a package belongs to the system.
pub fn can_install(places: &Places) -> bool {
    install::this_program().is_some_and(|exe| sys::is_same(&exe, &places.exe()))
}

// What's new

#[derive(Debug, PartialEq)]
pub enum Line {
    Heading(String),
    Text(String),
}

/// Turns the Markdown of the release notes into plain lines. Tables and what comes after them are for the website.
pub fn lines(notes: &str) -> Vec<Line> {
    const MOST_LINES: usize = 14;
    let mut lines: Vec<Line> = vec![];
    let mut is_paragraph = false;
    for line in notes.lines().map(str::trim) {
        if line.starts_with('|') || lines.len() > MOST_LINES {
            // A heading with nothing under it doesn't help.
            while matches!(lines.last(), Some(Line::Heading(_))) {
                lines.pop();
            }
            break;
        }
        let heading = line.trim_start_matches('#');
        let bullet = line.strip_prefix("- ").or(line.strip_prefix("* "));
        match (&mut lines[..], bullet) {
            _ if line.is_empty() => {}
            _ if heading.len() != line.len() => lines.push(Line::Heading(plain(heading.trim()))),
            (_, Some(text)) => lines.push(Line::Text(format!("•  {}", plain(text)))),
            // The same paragraph goes on in the next line.
            ([.., Line::Text(text)], _) if is_paragraph => *text = format!("{text} {}", plain(line)),
            _ => lines.push(Line::Text(plain(line))),
        }
        is_paragraph = !line.is_empty() && heading.len() == line.len();
    }
    lines
}

/// Without the signs for bold and code. Of a link, only its words stay.
fn plain(text: &str) -> String {
    let (mut plain, mut rest) = (String::new(), text);
    while let Some(start) = rest.find('[') {
        let link = rest[start..].find("](").and_then(|middle| Some((middle, rest[start + middle..].find(')')?)));
        let Some((middle, end)) = link else { break };
        plain += &rest[..start];
        plain += &rest[start + 1..start + middle];
        rest = &rest[start + middle + end + 1..];
    }
    (plain + rest).replace("**", "").replace('`', "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    use std::net::TcpListener;

    fn signed(program: &[u8], version: &str, sign: &dyn Fn(&[u8; 32]) -> Vec<u8>) -> Vec<u8> {
        let mut file = program.to_vec();
        file.extend(version.bytes().chain([0; VERSION_ROOM]).take(VERSION_ROOM));
        let signature = sign(&crypto::sha256(&file));
        [file, signature, MARK.to_vec()].concat()
    }

    #[test]
    fn only_signed_programs_count() {
        let (key, sign) = crypto::test_signer();
        let file = signed(b"\x7fELF program", "1.10.2", &sign);
        assert_eq!(signed_version(&file, &key).as_deref(), Some("1.10.2"));
        for place in [0, 5, 12, 40, file.len() - 3] {
            let mut changed = file.clone();
            changed[place] ^= 1;
            assert!(signed_version(&changed, &key).is_none(), "byte {place}");
        }
        assert!(signed_version(&[file.clone(), vec![0]].concat(), &key).is_none());
        assert!(signed_version(&file, &crypto::test_signer().0).is_none() && signed_version(&file, KEY).is_none());
        assert!(signed_version(&signed(b"PK no program", "1.2.0", &sign), &key).is_none());
        assert!(signed_version(&signed(ELF, "newest", &sign), &key).is_none());
        for short in [&b""[..], MARK, b"\x7fELF XNOTIXup"] {
            assert!(signed_version(short, &key).is_none());
        }
    }

    #[test]
    fn the_real_key_is_there() {
        assert_eq!(KEY.len(), 512);
    }

    /// Whether widgets will take the finished .tar.gz: XNOTIX_FILE=dist/XNOTIX-Linux.tar.gz cargo test finished_file
    #[test]
    fn the_finished_file_is_signed() {
        let Some(file) = std::env::var_os("XNOTIX_FILE") else { return };
        let program = unpack(&std::fs::read(file).unwrap()).expect("no program inside");
        assert_eq!(signed_version(&program, KEY).as_deref(), Some(VERSION));
    }

    /// A .tar.gz with these files, the way that `package.sh` makes one.
    fn packed(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tar = GzEncoder::new(vec![], Compression::fast());
        for (name, data) in files {
            let mut header = [0; 512];
            header[..name.len()].copy_from_slice(name.as_bytes());
            header[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            tar.write_all(&header).unwrap();
            tar.write_all(data).unwrap();
            tar.write_all(&vec![0; data.len().next_multiple_of(512) - data.len()]).unwrap();
        }
        tar.write_all(&[0; 1024]).unwrap();
        tar.finish().unwrap()
    }

    #[test]
    fn finds_the_program_in_a_package() {
        let program = [7; 1300];
        let folder: (&str, &[u8]) = ("xnotix-1/", b"");
        let good = packed(&[folder, ("xnotix-1/README.md", &[1; 700]), ("xnotix-1/LICENSE", &[2; 512]), ("xnotix-1/xnotix", &program)]);
        assert_eq!(unpack(&good).as_deref(), Some(&program[..]));
        assert!(unpack(&packed(&[folder, ("xnotix-1/README.md", b"hello")])).is_none(), "no program");
        assert!(unpack(&good[..good.len() / 2]).is_none() && unpack(&program).is_none() && unpack(b"").is_none());
        // One that says it's bigger than it is.
        let mut tar = vec![0; 512];
        tar[..8].copy_from_slice(b"a/xnotix");
        tar[124..135].copy_from_slice(b"00000002000");
        let mut short = GzEncoder::new(vec![], Compression::fast());
        short.write_all(&tar).unwrap();
        short.write_all(&[1; 100]).unwrap();
        assert!(unpack(&short.finish().unwrap()).is_none());
    }

    /// Answers one request after the other, and gives back what was asked.
    fn website(answers: Vec<Vec<u8>>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            answers
                .into_iter()
                .map(|answer| {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut asked = vec![];
                    while !asked.ends_with(b"\r\n\r\n") {
                        let mut byte = [0];
                        stream.read_exact(&mut byte).unwrap();
                        asked.push(byte[0]);
                    }
                    stream.write_all(&answer).unwrap();
                    String::from_utf8(asked).unwrap()
                })
                .collect()
        });
        (address, asked)
    }

    fn answer(status: &str, content: &[u8]) -> Vec<u8> {
        [format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", content.len()).as_bytes(), content].concat()
    }

    #[test]
    fn asks_the_website() {
        let newer = |version: &str| answer("200 OK", format!(r#"{{"version":"{version}","released":"x","notes":"- New","page":"x","file":{{"name":"a","size":3,"sha256":"00","url":"https://a/b"}}}}"#).as_bytes());
        let answers = vec![newer("99.0.0"), newer("1.0.0"), newer("2.0 <b>"), b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".to_vec(), answer("500 Oh", b""), answer("200 OK", b"hello")];
        let (address, asked) = website(answers);
        let source = Source { address: Some(format!("{address}/api")), key: None };
        let release = source.check().unwrap().unwrap();
        assert_eq!((release.version.as_str(), release.notes.as_str(), release.file.size), ("99.0.0", "- New", 3));
        assert!(source.check().unwrap().is_none(), "older");
        assert_eq!(source.check().unwrap_err(), Problem::Website, "not a version");
        assert!(source.check().unwrap().is_none(), "nothing newer");
        assert_eq!(source.check().unwrap_err(), Problem::Website);
        assert_eq!(source.check().unwrap_err(), Problem::Website);
        // Nothing but the version goes out.
        let asked = asked.join().unwrap();
        assert!(asked[0].starts_with(&format!("GET /api?current={VERSION} HTTP/1.1\r\n")), "{}", asked[0]);
        assert!(asked[0].contains(&format!("XNOTIX/{VERSION}\r\n")) && asked[0].lines().filter(|l| l.contains(": ")).count() <= 3, "{}", asked[0]);
        assert_eq!(source.check().unwrap_err(), Problem::Offline);
    }

    #[test]
    fn only_takes_what_is_genuine() {
        let (key, sign) = crypto::test_signer();
        let pack = |program: &[u8]| packed(&[("xnotix/README.md", b"hello"), ("xnotix/xnotix", program)]);
        let program = signed(ELF, "99.0.0", &sign);
        let (good, old, other) = (pack(&program), pack(&signed(ELF, "1.0.0", &sign)), pack(b"\x7fELF other"));
        let more = [&good[..], b"more"].concat();
        let (address, asked) = website([&good, &old, &other, &program, &more, &good].map(|file| answer("200 OK", file)).to_vec());
        let source = Source { address: None, key: Some(key) };
        let hash = |data: &[u8]| crypto::sha256(data).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let places = Places::new(Some(std::path::Path::new("/never")));
        let offer = |sha256: String, size: usize| Release { version: "99.0.0".into(), notes: String::new(), file: File { size, sha256, url: format!("{address}/file") } };
        let install = |release: Release| source.install(&release, &places, &|_| {}).unwrap_err();
        assert_eq!(install(offer(hash(b"something else"), good.len())), Problem::NotGenuine, "another file than announced");
        assert_eq!(install(offer(hash(&old), old.len())), Problem::NotGenuine, "an old version under a new number");
        assert_eq!(install(offer(hash(&other), other.len())), Problem::NotGenuine, "not signed");
        assert_eq!(install(offer(hash(&program), program.len())), Problem::NotGenuine, "not packed");
        assert_eq!(install(offer(hash(&good), good.len())), Problem::Website, "longer than announced");
        assert!(!places.exe().exists());

        // And the genuine one gets in.
        let folder = std::env::temp_dir().join(format!("xnotix-update-{}", std::process::id()));
        let places = Places::new(Some(&folder));
        source.install(&offer(hash(&good), good.len()), &places, &|_| {}).unwrap();
        assert_eq!(std::fs::read(places.exe()).unwrap(), program);
        std::fs::remove_dir_all(&folder).unwrap();
        asked.join().unwrap();
    }

    #[test]
    fn notes_become_plain_lines() {
        let notes = "Hello **you**,\nand [others](https://a.b/c) too.\n\n## What's new\n\n- **One:** `a` [b](c)\n* Two [x]\n\nLast.\n\n## Check\n\n| File | SHA |\n|---|---|\n\nNot this.";
        let text = |t: &str| Line::Text(t.into());
        assert_eq!(lines(notes), [text("Hello you, and others too."), Line::Heading("What's new".into()), text("•  One: a b"), text("•  Two [x]"), text("Last.")]);
        assert!(lines("").is_empty() && lines(&"- a\n".repeat(50)).len() <= 16);
    }
}
