//! Waits for the phone to connect and passes on its messages.
//!
//! Each side starts with a line "HI [random]". After that every line is
//! base64(nonce + AES-256-GCM ciphertext + tag). Both random values, the sender and a message number
//! are authenticated with each line, so nothing can be replayed, reordered or sent back.
//! PcConnection.kt is the phone side.
//!
//! Both can also find each other with single UDP packets. The phone asks the whole network
//! "FIND [random]", for when this PC got another address. This PC says "HERE [random] [sealed port]",
//! as an answer or by itself when it starts, so that a sleeping phone connects at once. Only a PC with
//! the same pairing code can seal it.
//!
//! The phone hangs up when it has nothing more to say, so that it can sleep. It says "rest" before, and the
//! answer tells it that everything has arrived. Next time it only sends what's new.

use crate::crypto::{self, Key};
use crate::{old_name, package};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use serde::Deserialize;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream, UdpSocket};
use std::os::windows::io::{AsRawSocket, FromRawSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::*;

pub const DEFAULT_PORT: u16 = 45871;
const PROTOCOL: &str = "xnotix-v3";
const MAX_CONNECTIONS: usize = 8;
const GREETING_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });
/// Big enough for an app icon, small enough that a stranger can't fill the memory.
const MAX_LINE: usize = 512 * 1024;
/// How many messages wait for a phone that isn't connected. After that it's easier to start over.
const MAX_HELD: usize = 200;
/// Threads only wait and copy, so they don't need the usual 2 MB.
const STACK: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Waiting,
    Connected,
    /// It has hung up until there's something new.
    Resting,
    WrongCode,
    OldApp,
    PortInUse,
}

pub enum Event {
    Status(Status, String),
    /// The version of the app on the phone that has just connected. Empty before 1.2.4, which didn't say it yet.
    AppVersion(String),
    Message(Box<Message>),
}

/// Any message from the phone. `kind` says which of the other values are set.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Message {
    #[serde(rename = "type")]
    pub kind: String,

    // hello
    pub device: Option<String>,
    pub version: Option<String>,
    pub test: bool,
    /// hello: the last sync whose changes this PC should have, all of them. sync: a name for this one.
    pub state: Option<String>,

    // sync: every notification that's on the phone when it connects
    pub keys: Option<Vec<String>>,

    // icon
    pub png: Option<String>,

    // posted, removed
    pub key: Option<String>,
    pub pkg: Option<String>,
    pub app: Option<String>,
    pub title: Option<String>,
    pub text: Option<String>,
    pub time: i64,
    pub group: Option<String>,
    pub summary: bool,
    pub ongoing: bool,
    pub clearable: bool,

    /// For a chat: its messages, oldest first. Android puts them all in one notification.
    pub messages: Option<Vec<ChatMessage>>,
    /// For a chat: the same for every notification of that conversation.
    pub thread: Option<String>,
    /// For a group chat: its name.
    pub conversation: Option<String>,
    /// For a chat: a picture of the person or group, as a PNG.
    pub photo: Option<String>,

    /// Only while a call rings.
    pub call: Option<Call>,

    /// The phone made a sound or popped it up, so the PC should too.
    pub alert: bool,
    /// The app asked not to alert again when it updates this notification.
    pub alert_once: bool,
    /// It was already on the phone when it connected, so it isn't news.
    pub initial: bool,
}

/// A call that's ringing on the phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Call {
    /// The phone knows a way to decline it.
    pub decline: bool,
    /// The phone doesn't make a sound for it any more.
    pub silenced: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ChatMessage {
    pub sender: String,
    pub text: String,
    pub time: i64,
}

enum Failure {
    Disconnected,
    WrongCode,
    OldApp,
}

impl From<io::Error> for Failure {
    fn from(_: io::Error) -> Self {
        Failure::Disconnected
    }
}

struct Current {
    id: usize,
    stream: TcpStream,
    outbox: Sender<String>,
}

#[derive(Default)]
struct State {
    code: String,
    current: Option<Current>,
    /// Where the phone was when it last connected.
    phone: Option<IpAddr>,
    finder: Option<UdpSocket>,
    /// The phone has hung up by itself and listens for a knock.
    is_resting: bool,
    /// The last sync from the phone, see `Message::state`.
    got: Option<String>,
    /// Messages for a phone that isn't connected.
    held: Vec<String>,
}

#[derive(Clone)]
pub struct Server {
    port: u16,
    local_only: bool,
    state: Arc<Mutex<State>>,
}

impl Server {
    pub fn new(port: u16, local_only: bool) -> Self {
        Self { port, local_only, state: Arc::default() }
    }

    /// Sets the pairing code. A phone that was connected with another code is dropped.
    pub fn use_code(&self, code: &str) {
        let mut state = self.state.lock().unwrap();
        state.code = code.into();
        (state.is_resting, state.got) = (false, None);
        state.held.clear();
        if let Some(current) = &state.current {
            let _ = current.stream.shutdown(Shutdown::Both);
        }
    }

    /// Where the phone was when it last connected.
    pub fn phone_address(&self) -> Option<String> {
        self.state.lock().unwrap().phone.map(|p| p.to_string())
    }

    /// Asks a phone that isn't connected to connect now.
    pub fn knock(&self, phone: &str) {
        let state = self.state.lock().unwrap();
        let Some(finder) = state.finder.as_ref().filter(|_| state.current.is_none()) else { return };
        let target = if phone.contains(':') { phone.to_owned() } else { format!("{phone}:{DEFAULT_PORT}") };
        let _ = finder.send_to(here(&state.code, "knock", self.port).as_bytes(), target);
    }

    /// Answers phones that look for this PC.
    fn answer_searches(&self) {
        let server = self.clone();
        spawn(move || {
            // Pairing works without this. After an update, the setup program can still have the port for a moment.
            let address = (if server.local_only { "127.0.0.1" } else { "0.0.0.0" }, server.port);
            let socket = loop {
                match UdpSocket::bind(address) {
                    Ok(socket) => break socket,
                    Err(_) => thread::sleep(Duration::from_secs(1)),
                }
            };
            server.state.lock().unwrap().finder = socket.try_clone().ok();
            let mut packet = [0; 256];
            loop {
                // An error can also mean that an earlier answer didn't arrive, so it's no reason to stop.
                let Ok((length, from)) = socket.recv_from(&mut packet) else {
                    thread::sleep(Duration::from_millis(200));
                    continue;
                };
                let label = std::str::from_utf8(&packet[..length]).ok().and_then(|p| p.strip_prefix(PROTOCOL)?.strip_prefix(" FIND "));
                if let Some(label) = label.filter(|l| (16..=64).contains(&l.len()) && BASE64.decode(l).is_ok() && may_call(from.ip())) {
                    let code = server.state.lock().unwrap().code.clone();
                    let _ = socket.send_to(here(&code, label, server.port).as_bytes(), from);
                }
            }
        });
    }

    /// Sends a message, or keeps it for a phone that isn't connected.
    pub fn send(&self, message: serde_json::Value) {
        let mut state = self.state.lock().unwrap();
        if let Some(current) = &state.current {
            let _ = current.outbox.send(message.to_string());
        } else if state.held.len() < MAX_HELD {
            state.held.push(message.to_string());
        } else {
            // The phone then sends everything again, and the store what it has cleared.
            state.held.clear();
            state.got = None;
        }
    }

    /// Whether something waits for a phone that isn't connected.
    pub fn is_holding(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.current.is_none() && !state.held.is_empty()
    }

    /// The phone may be gone, or it couldn't reach this PC.
    pub fn stop_resting(&self) {
        self.state.lock().unwrap().is_resting = false;
    }

    /// The address for the phone app, or None when this PC isn't on a network.
    pub fn address(&self) -> Option<String> {
        let address = if self.local_only { Some("127.0.0.1".into()) } else { local_address() }?;
        Some(if self.port == DEFAULT_PORT { address } else { format!("{address}:{}", self.port) })
    }

    /// What the QR code says. Pairing.kt reads it.
    pub fn pairing_link(address: &str, code: &str) -> String {
        format!("xnotix://pair?pc={}&code={code}", address.replace(':', "%3A"))
    }

    /// `report` is called on other threads.
    pub fn start(&self, report: impl Fn(Event) + Send + Sync + 'static) {
        let server = self.clone();
        let report: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(report);
        spawn(move || {
            let mut complained = false;
            let listener = loop {
                match listen(server.port, server.local_only) {
                    Ok(listener) => break listener,
                    Err(_) => {
                        // Another program has the port, such as the old widget. Wait for it to close.
                        if !complained {
                            report(Event::Status(Status::PortInUse, String::new()));
                        }
                        complained = true;
                        thread::sleep(Duration::from_secs(3));
                    }
                }
            };
            if complained {
                report(Event::Status(Status::Waiting, String::new()));
            }
            server.answer_searches();
            let open = Arc::new(AtomicUsize::new(0));
            for id in 0.. {
                // An error means that the caller hung up before it was answered.
                let Ok((stream, from)) = listener.accept() else { continue };
                if open.load(Ordering::SeqCst) >= MAX_CONNECTIONS || !may_call(from.ip()) {
                    continue;
                }
                open.fetch_add(1, Ordering::SeqCst);
                let (server, report, open) = (server.clone(), report.clone(), open.clone());
                spawn(move || {
                    server.serve(id, stream, &*report);
                    open.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
    }

    /// No phone is connected or resting.
    fn is_free(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.current.is_none() && !state.is_resting
    }

    fn serve(&self, id: usize, stream: TcpStream, report: &dyn Fn(Event)) {
        match self.talk(id, &stream, report) {
            Err(Failure::WrongCode) if self.is_free() => report(Event::Status(Status::WrongCode, String::new())),
            Err(Failure::OldApp) if self.is_free() => report(Event::Status(Status::OldApp, String::new())),
            // Otherwise the phone left the network or went to sleep. It connects again by itself.
            _ => {}
        }
        let _ = stream.shutdown(Shutdown::Both);
        let mut state = self.state.lock().unwrap();
        if state.current.as_ref().is_some_and(|c| c.id == id) {
            state.current = None;
            drop(state);
            report(Event::Status(Status::Waiting, String::new()));
        }
    }

    fn talk(&self, id: usize, stream: &TcpStream, report: &dyn Fn(Event)) -> Result<(), Failure> {
        stream.set_nodelay(true)?;
        keep_alive(stream);

        let code = self.state.lock().unwrap().code.clone();
        let mut lines = Lines { stream: stream.try_clone()?, buffer: vec![], deadline: Some(Instant::now() + GREETING_TIMEOUT) };
        let (mut reader, mut writer) = greet(&mut lines, stream, &code)?;
        let hello = match reader.receive(&mut lines) {
            Err(problem @ (Failure::WrongCode | Failure::OldApp)) => {
                (&mut &*stream).write_all(b"NO\n")?;
                return Err(problem);
            }
            other => other?,
        };
        if hello.kind != "hello" {
            return Ok(());
        }
        let has_the_rest = hello.state.is_some() && hello.state == self.state.lock().unwrap().got;
        // The name is for the phone's screen, such as "Connected to MY-PC".
        writer.send(&serde_json::json!({ "type": "welcome", "name": std::env::var("COMPUTERNAME").unwrap_or_default(), "rests": true, "resumed": has_the_rest }).to_string())?;
        if hello.test {
            // Pairing works now, so an earlier complaint about the code or the app is out of date.
            if self.is_free() {
                report(Event::Status(Status::Waiting, String::new()));
            }
            return Ok(());
        }

        let (outbox, waiting) = mpsc::channel::<String>();
        let closing = stream.try_clone()?;
        spawn(move || {
            for message in waiting {
                if writer.send(&message).is_err() {
                    let _ = closing.shutdown(Shutdown::Both);
                    return;
                }
            }
        });

        // The newest connection wins. The phone opens a new one when it thinks the old one is dead.
        let current = Current { id, stream: stream.try_clone()?, outbox: outbox.clone() };
        let previous = {
            let mut state = self.state.lock().unwrap();
            if state.code != code {
                return Ok(()); // The code was changed during the greeting.
            }
            state.phone = stream.peer_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_loopback());
            state.is_resting = false;
            let held = std::mem::take(&mut state.held);
            if has_the_rest {
                held.into_iter().for_each(|message| drop(outbox.send(message)));
            } // Otherwise it sends everything, and the store says again what it has cleared.
            state.current.replace(current)
        };
        if let Some(previous) = previous {
            let _ = previous.stream.shutdown(Shutdown::Both);
        }
        report(Event::AppVersion(hello.version.unwrap_or_default()));
        let device = hello.device.unwrap_or_else(|| "your phone".into());
        report(Event::Status(Status::Connected, device.clone()));

        // From here on the phone may be silent for hours.
        lines.deadline = None;
        lines.stream.set_read_timeout(None)?;
        loop {
            let message = reader.receive(&mut lines)?;
            let mut state = self.state.lock().unwrap();
            if state.current.as_ref().is_none_or(|c| c.id != id) {
                return Ok(());
            }
            match message.kind.as_str() {
                "ping" => drop(outbox.send(r#"{"type":"pong"}"#.into())),
                "rest" => {
                    // What this PC says from now on waits for the next connection.
                    (state.current, state.is_resting) = (None, true);
                    drop(state);
                    report(Event::Status(Status::Resting, device));
                    let _ = outbox.send(r#"{"type":"rest"}"#.into());
                    // The phone hangs up when it has the answer.
                    lines.deadline = Some(Instant::now() + GREETING_TIMEOUT);
                    while reader.receive(&mut lines).is_ok() {}
                    return Ok(());
                }
                _ => {
                    if message.kind == "sync" {
                        state.got = message.state.clone();
                    }
                    drop(state);
                    report(Event::Message(Box::new(message)));
                }
            }
        }
    }
}

fn spawn(work: impl FnOnce() + Send + 'static) {
    // If Windows can't start a thread, that connection is dropped and the phone tries again.
    let _ = thread::Builder::new().stack_size(STACK).spawn(work);
}

/// Says where this PC is, so that only a phone with the same code believes it.
fn here(code: &str, label: &str, port: u16) -> String {
    let sealed = session_key(code).seal(port.to_string().as_bytes(), format!("{PROTOCOL}:here:{label}").as_bytes());
    format!("{PROTOCOL} HERE {label} {}", BASE64.encode(sealed))
}

fn session_key(code: &str) -> Key {
    key_for(PROTOCOL, code)
}

fn key_for(protocol: &str, code: &str) -> Key {
    Key::new(&crypto::sha256(format!("{protocol}:{code}").as_bytes()))
}

fn greet(lines: &mut Lines, stream: &TcpStream, code: &str) -> Result<(Reader, Writer), Failure> {
    let mut random = [0; 16];
    crypto::random(&mut random);
    let mine = BASE64.encode(random);
    // Windows keeps time limits for each copy of a connection, not for the connection.
    let mut output = stream.try_clone()?;
    output.set_write_timeout(Some(GREETING_TIMEOUT))?;
    output.write_all(format!("HI {mine}\n").as_bytes())?;

    let line = lines.next()?;
    let theirs = line.strip_prefix("HI ").ok_or(Failure::OldApp)?;
    let session = format!("{mine}:{theirs}");
    let key = Arc::new(session_key(code));
    Ok((
        Reader { key: key.clone(), old: Some(key_for(old_name::PROTOCOL, code)), session: session.clone(), count: 0 },
        Writer { key, session, count: 0, output },
    ))
}

struct Reader {
    key: Arc<Key>,
    /// Recognizes the app from when it had another name, by its first line.
    old: Option<Key>,
    session: String,
    count: u64,
}

impl Reader {
    fn receive(&mut self, lines: &mut Lines) -> Result<Message, Failure> {
        let line = lines.next()?;
        let data = BASE64.decode(line).map_err(|_| Failure::WrongCode)?;
        let label = |protocol| format!("{protocol}:phone:{}:{}", self.session, self.count);
        let old = self.old.take();
        let Some(plain) = self.key.open(&data, label(PROTOCOL).as_bytes()) else {
            let is_old = old.is_some_and(|key| key.open(&data, label(old_name::PROTOCOL).as_bytes()).is_some());
            return Err(if is_old { Failure::OldApp } else { Failure::WrongCode });
        };
        self.count += 1;
        serde_json::from_slice(&plain).map_err(|_| Failure::Disconnected)
    }
}

struct Writer {
    key: Arc<Key>,
    session: String,
    count: u64,
    output: TcpStream,
}

impl Writer {
    fn send(&mut self, message: &str) -> io::Result<()> {
        let label = format!("{PROTOCOL}:pc:{}:{}", self.session, self.count);
        self.count += 1;
        let line = BASE64.encode(self.key.seal(message.as_bytes(), label.as_bytes())) + "\n";
        self.output.write_all(line.as_bytes())
    }
}

struct Lines {
    stream: TcpStream,
    buffer: Vec<u8>,
    deadline: Option<Instant>,
}

impl Lines {
    fn next(&mut self) -> io::Result<String> {
        let mut searched = 0;
        loop {
            if let Some(end) = self.buffer[searched..].iter().position(|b| *b == b'\n') {
                let mut line: Vec<u8> = self.buffer.drain(..=searched + end).collect();
                line.pop();
                if self.buffer.is_empty() {
                    self.buffer.shrink_to(8 * 1024); // After a big icon.
                }
                return String::from_utf8(line).map_err(|_| ErrorKind::InvalidData.into());
            }
            searched = self.buffer.len();
            if searched >= MAX_LINE {
                return Err(ErrorKind::InvalidData.into());
            }
            if let Some(deadline) = self.deadline {
                let left = deadline.saturating_duration_since(Instant::now());
                self.stream.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
                if left.is_zero() {
                    return Err(ErrorKind::TimedOut.into());
                }
            }
            let mut part = [0; 8 * 1024];
            let read = self.stream.read(&mut part)?;
            if read == 0 {
                return Err(ErrorKind::UnexpectedEof.into());
            }
            self.buffer.extend_from_slice(&part[..read]);
        }
    }
}

/// Like TcpListener::bind, but no other program can take over the port.
fn listen(port: u16, local_only: bool) -> io::Result<TcpListener> {
    drop(TcpListener::bind("127.0.0.1:0")?); // Starts Windows networking, once per process.
    unsafe {
        let socket = WSASocketW(AF_INET.0 as i32, SOCK_STREAM.0, IPPROTO_TCP.0, None, 0, WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT)
            .map_err(|_| io::Error::last_os_error())?;
        let listener = TcpListener::from_raw_socket(socket.0 as _); // Closes it on every way out.
        let address = SOCKADDR_IN {
            sin_family: AF_INET,
            sin_port: port.to_be(),
            sin_addr: IN_ADDR { S_un: IN_ADDR_0 { S_addr: if local_only { u32::from_ne_bytes([127, 0, 0, 1]) } else { 0 } } },
            ..Default::default()
        };
        let ok = setsockopt(socket, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, Some(&1i32.to_ne_bytes())) == 0
            && bind(socket, &address as *const _ as *const SOCKADDR, size_of::<SOCKADDR_IN>() as i32) == 0
            && windows::Win32::Networking::WinSock::listen(socket, 16) == 0;
        if ok { Ok(listener) } else { Err(io::Error::last_os_error()) }
    }
}

/// Notices when the phone has gone without saying so. Patient, because a sleeping phone's Wi-Fi can
/// take minutes to answer, and the phone checks the connection by itself too.
fn keep_alive(stream: &TcpStream) {
    let socket = SOCKET(stream.as_raw_socket() as _);
    for (level, name, value) in [
        (SOL_SOCKET, SO_KEEPALIVE, 1i32),
        (IPPROTO_TCP.0, TCP_KEEPIDLE, 120),
        (IPPROTO_TCP.0, TCP_KEEPINTVL, 30),
        (IPPROTO_TCP.0, TCP_KEEPCNT, 12),
    ] {
        unsafe { setsockopt(socket, level, name, Some(&value.to_ne_bytes())) };
    }
}

/// The setup program's firewall rule only lets devices in the same network through. A package's rule can't say that,
/// so the Store version looks by itself.
fn may_call(from: IpAddr) -> bool {
    !package::is_packaged() || is_near(from)
}

fn is_near(from: IpAddr) -> bool {
    let IpAddr::V4(from) = from else { return false };
    let is_here = |a: &IP_ADAPTER_ADDRESSES_LH| addresses(a).any(|(own, prefix)| is_same_network(own, from, prefix)).then_some(());
    from.is_loopback() || find_adapter(is_here).is_some()
}

fn is_same_network(one: Ipv4Addr, other: Ipv4Addr, prefix: u8) -> bool {
    (u32::from(one) ^ u32::from(other)).leading_zeros() >= prefix as u32
}

/// This PC's address on the network that leads to the router.
fn local_address() -> Option<String> {
    find_adapter(|a| if a.FirstGatewayAddress.is_null() { None } else { addresses(a).next() }).map(|(address, _)| address.to_string())
}

/// An adapter's addresses, and how many bits of each belong to the network.
fn addresses(adapter: &IP_ADAPTER_ADDRESSES_LH) -> impl Iterator<Item = (Ipv4Addr, u8)> {
    // They live as long as the adapter, and only those for IPv4 were asked for.
    std::iter::successors(unsafe { adapter.FirstUnicastAddress.as_ref() }, |a| unsafe { a.Next.as_ref() }).map(|a| unsafe {
        let address = &*(a.Address.lpSockaddr as *const SOCKADDR_IN);
        (Ipv4Addr::from(address.sin_addr.S_un.S_addr.to_ne_bytes()), a.OnLinkPrefixLength)
    })
}

/// The first answer for an adapter that's connected.
fn find_adapter<T>(look: impl Fn(&IP_ADAPTER_ADDRESSES_LH) -> Option<T>) -> Option<T> {
    unsafe {
        let mut size = 16 * 1024;
        for _ in 0..4 {
            let mut buffer = vec![0u64; size as usize / 8 + 1];
            let first = buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
            match GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(first), &mut size) {
                0 => {
                    let mut adapter = first as *const IP_ADAPTER_ADDRESSES_LH;
                    while let Some(a) = adapter.as_ref() {
                        if let Some(answer) = Some(a).filter(|a| a.OperStatus.0 == 1).and_then(&look) {
                            return Some(answer);
                        }
                        adapter = a.Next;
                    }
                    return None;
                }
                111 => {} // It needs more room, and `size` says how much.
                _ => return None,
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    struct Phone {
        stream: TcpStream,
        input: BufReader<TcpStream>,
        key: Key,
        session: String,
        sent: u64,
        received: u64,
    }

    impl Phone {
        fn call(port: u16, code: &str) -> Self {
            let stream = (0..50)
                .find_map(|_| TcpStream::connect(("127.0.0.1", port)).inspect_err(|_| thread::sleep(Duration::from_millis(50))).ok())
                .expect("nothing listens");
            let mut input = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            input.read_line(&mut line).unwrap();
            (&stream).write_all(b"HI dGVzdA==\n").unwrap();
            let session = format!("{}:dGVzdA==", line.trim().strip_prefix("HI ").unwrap());
            let key = Key::new(&crypto::sha256(format!("{PROTOCOL}:{code}").as_bytes()));
            Self { stream, input, key, session, sent: 0, received: 0 }
        }

        fn send(&mut self, message: &str) {
            let label = format!("{PROTOCOL}:phone:{}:{}", self.session, self.sent);
            self.sent += 1;
            let line = BASE64.encode(self.key.seal(message.as_bytes(), label.as_bytes())) + "\n";
            (&self.stream).write_all(line.as_bytes()).unwrap();
        }

        fn receive(&mut self) -> Option<String> {
            let mut line = String::new();
            if self.input.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let label = format!("{PROTOCOL}:pc:{}:{}", self.session, self.received);
            self.received += 1;
            let plain = self.key.open(&BASE64.decode(line.trim()).ok()?, label.as_bytes())?;
            String::from_utf8(plain).ok()
        }
    }

    fn server(port: u16) -> mpsc::Receiver<Event> {
        let server = Server::new(port, true);
        server.use_code("ABCDEFGHJKLMNPQR");
        let (send, events) = mpsc::channel();
        server.start(move |event| drop(send.send(event)));
        events
    }

    #[test]
    fn stays_connected_while_the_phone_is_silent() {
        let events = server(45871 + 101);
        let mut phone = Phone::call(45871 + 101, "ABCDEFGHJKLMNPQR");
        phone.send(r#"{"type":"hello","device":"Test","version":"1.2.1"}"#);
        assert!(phone.receive().unwrap().contains("welcome"));
        assert!(matches!(events.recv_timeout(Duration::from_secs(2)), Ok(Event::AppVersion(version)) if version == "1.2.1"));
        assert!(matches!(events.recv_timeout(Duration::from_secs(2)), Ok(Event::Status(Status::Connected, device)) if device == "Test"));
        // Longer than the limit for the greeting.
        assert!(events.recv_timeout(GREETING_TIMEOUT * 5 / 2).is_err(), "the widget hung up");
        phone.send(r#"{"type":"ping"}"#);
        assert_eq!(phone.receive().as_deref(), Some(r#"{"type":"pong"}"#));
    }

    #[test]
    fn lets_the_phone_sleep() {
        let port = 45871 + 105;
        let server = Server::new(port, true);
        server.use_code("ABCDEFGHJKLMNPQR");
        let (send, events) = mpsc::channel();
        server.start(move |event| drop(send.send(event)));
        let next_status = || loop {
            if let Event::Status(status, _) = events.recv_timeout(Duration::from_secs(2)).unwrap() {
                return status;
            }
        };
        let call = |hello: &str| {
            let mut phone = Phone::call(port, "ABCDEFGHJKLMNPQR");
            phone.send(hello);
            let welcome = phone.receive().unwrap();
            assert_eq!(next_status(), Status::Connected);
            (phone, welcome.contains(r#""resumed":true"#))
        };
        let rest = |mut phone: Phone| {
            phone.send(r#"{"type":"rest"}"#);
            assert_eq!(phone.receive().as_deref(), Some(r#"{"type":"rest"}"#));
            drop(phone);
            assert_eq!(next_status(), Status::Resting);
        };
        // This PC doesn't know the phone yet, so it needs everything.
        let (mut phone, resumed) = call(r#"{"type":"hello","device":"Test","state":"one"}"#);
        assert!(!resumed);
        phone.send(r#"{"type":"sync","keys":[],"state":"two"}"#);
        rest(phone);
        // What it says to a sleeping phone waits, and comes once.
        server.send(serde_json::json!({ "type": "dismiss" }));
        assert!(server.is_holding());
        let (mut phone, resumed) = call(r#"{"type":"hello","device":"Test","state":"two"}"#);
        assert!(resumed && !server.is_holding());
        assert_eq!(phone.receive().as_deref(), Some(r#"{"type":"dismiss"}"#));
        rest(phone);
        let (mut phone, resumed) = call(r#"{"type":"hello","device":"Test","state":"two"}"#);
        phone.send(r#"{"type":"ping"}"#);
        assert!(resumed);
        assert_eq!(phone.receive().as_deref(), Some(r#"{"type":"pong"}"#));
        // A phone that starts over gets nothing old.
        rest(phone);
        server.send(serde_json::json!({ "type": "dismiss" }));
        let (mut phone, resumed) = call(r#"{"type":"hello","device":"Test"}"#);
        phone.send(r#"{"type":"ping"}"#);
        assert!(!resumed);
        assert_eq!(phone.receive().as_deref(), Some(r#"{"type":"pong"}"#));
        // One that only disappears isn't resting.
        drop(phone);
        assert_eq!(next_status(), Status::Waiting);
    }

    #[test]
    fn says_where_it_is() {
        let port = 45871 + 103;
        let server = Server::new(port, true);
        server.use_code("ABCDEFGHJKLMNPQR");
        server.start(|_| ());
        let key = session_key("ABCDEFGHJKLMNPQR");
        let phone = || {
            let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
            socket.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
            socket
        };
        let opens = |phone: &UdpSocket, label: &str| {
            let mut packet = [0; 256];
            let (length, _) = phone.recv_from(&mut packet).ok()?;
            let sealed = std::str::from_utf8(&packet[..length]).ok()?.strip_prefix(&format!("{PROTOCOL} HERE {label} "))?.to_owned();
            key.open(&BASE64.decode(sealed).ok()?, format!("{PROTOCOL}:here:{label}").as_bytes())
        };
        let label = BASE64.encode([7; 16]);
        let searching = phone();
        let answer = (0..40).find_map(|_| {
            searching.send_to(format!("{PROTOCOL} FIND {label}").as_bytes(), ("127.0.0.1", port)).unwrap();
            // Until the server listens, Windows says at once that nobody is there.
            opens(&searching, &label).or_else(|| {
                thread::sleep(Duration::from_millis(50));
                None
            })
        });
        assert_eq!(answer.as_deref(), Some(port.to_string().as_bytes()));
        // Another one, because late answers may still arrive at the first.
        let other = phone();
        other.send_to(b"hello?", ("127.0.0.1", port)).unwrap();
        assert!(opens(&other, &label).is_none(), "it answered nonsense");
        server.knock(&other.local_addr().unwrap().to_string());
        assert_eq!(opens(&other, "knock").as_deref(), Some(port.to_string().as_bytes()));
    }

    #[test]
    fn knows_its_own_networks() {
        assert!(is_same_network([192, 168, 1, 20].into(), [192, 168, 1, 200].into(), 24));
        assert!(!is_same_network([192, 168, 1, 20].into(), [192, 168, 2, 20].into(), 24));
        assert!(is_same_network([10, 0, 1, 1].into(), [10, 0, 2, 1].into(), 16) && !is_same_network([10, 0, 1, 1].into(), [10, 0, 1, 2].into(), 32));
        assert!(is_near([127, 0, 0, 1].into()) && !is_near([8, 8, 8, 8].into()));
        assert!(local_address().is_none_or(|a| is_near(a.parse().unwrap())));
    }

    #[test]
    fn hangs_up_on_strangers() {
        let events = server(45871 + 102);
        let mut silent = Phone::call(45871 + 102, "ABCDEFGHJKLMNPQR");
        assert_eq!(silent.receive(), None);
        let mut wrong = Phone::call(45871 + 102, "ABCDEFGHJKLMNPQS");
        wrong.send(r#"{"type":"hello","device":"Test"}"#);
        assert_eq!(wrong.receive(), None);
        assert!(matches!(events.recv_timeout(Duration::from_secs(2)), Ok(Event::Status(Status::WrongCode, _))));
    }

    #[test]
    fn knows_the_app_with_the_old_name() {
        let events = server(45871 + 104);
        let mut old = Phone::call(45871 + 104, "ABCDEFGHJKLMNPQR");
        let hello = key_for(old_name::PROTOCOL, "ABCDEFGHJKLMNPQR").seal(br#"{"type":"hello","device":"Test"}"#, format!("{}:phone:{}:0", old_name::PROTOCOL, old.session).as_bytes());
        (&old.stream).write_all((BASE64.encode(hello) + "\n").as_bytes()).unwrap();
        assert_eq!(old.receive(), None);
        assert!(matches!(events.recv_timeout(Duration::from_secs(2)), Ok(Event::Status(Status::OldApp, _))));
    }
}