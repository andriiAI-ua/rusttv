//! The listener (REMOTE.md § 3): the page over HTTP/1.1 and one WebSocket
//! per phone, on std sockets, with every length, connection and rate capped.
//!
//! [`Remote::start`] binds the port and starts the accept thread; each
//! admitted connection gets a short-lived thread of its own (at most
//! [`MAX_CONNECTED`] phones plus one connection still authenticating). The
//! launcher talks to it only through [`Remote`]: it takes [`Event`]s and
//! pushes [`TvMessage`]s. Phones never reach the launcher's state any other
//! way.
//!
//! A connection reads with a 100 ms timeout so that it can also send the
//! latest view the launcher pushed; the cost of those wakeups is measured
//! with the rest (REMOTE.md § 7).

use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use rustls::sign::CertifiedKey;
use sha2::{Digest, Sha256};
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Message, WebSocket};

use crate::RemoteError;
use crate::auth::{self, Phone, PhoneId, PhoneKeys, Phones};
use crate::crypto::{NONCE_LEN, Session, TAG_LEN};
use crate::protocol::{MAX_PHONE_MESSAGE, PhoneMessage, TvMessage, parse_phone};
use crate::settings::{self, Answer, Reply, Request};
use crate::tls::{Authority, Certificates};

/// The fixed port (owner decision 9).
pub const PORT: u16 = 8484;
/// The page over HTTPS, for phones that trust the TV.
pub const SECURE_PORT: u16 = 8485;
/// Most phones connected at once.
pub const MAX_CONNECTED: usize = 4;
/// Most connections still authenticating at once.
const MAX_PENDING: usize = 1;
/// Connection attempts allowed per minute, then a minute of silence.
const ATTEMPTS_PER_MINUTE: usize = 30;
const SILENCE: Duration = Duration::from_secs(60);
/// Most messages a phone may send per second (D-pad repeat is ~30).
const MAX_PER_SECOND: u32 = 200;
/// Largest HTTP request head (request line and headers).
const MAX_HEAD: usize = 4 * 1024;
const MAX_HEADERS: usize = 32;
/// Time to finish HTTP, the upgrade and authentication.
const HANDSHAKE_TIME: Duration = Duration::from_secs(10);
const WRITE_TIME: Duration = Duration::from_secs(5);
/// How often an idle authenticated connection wakes to send pushed views.
const POLL: Duration = Duration::from_millis(100);
/// How often it wakes for a while after the phone sent something: the
/// view that answers it goes out within this instead of up to [`POLL`]
/// (measured on the Philips: a phone input's answer took 115 ms).
const POLL_BUSY: Duration = Duration::from_millis(5);
/// How long the connection stays at [`POLL_BUSY`] after a phone message.
const BUSY_FOR: Duration = Duration::from_millis(500);
const PING_EVERY: Duration = Duration::from_secs(20);
/// Dropped after two missed pongs.
const PONG_DEADLINE: Duration = Duration::from_secs(45);
/// How long a pairing QR code works.
pub const PAIRING_TIME: Duration = Duration::from_secs(120);
/// Failed pairings in a row that close the pairing screen.
const MAX_PAIRING_FAILURES: u8 = 3;
/// How long a handover token works (REMOTE.md § 1 "Add to Home Screen"):
/// a Home Screen icon is usually opened right after it is added.
const HANDOVER_TIME: Duration = Duration::from_secs(24 * 3600);
/// Handover tokens kept per phone, newest first: each page load makes one.
const HANDOVERS_PER_PHONE: usize = 3;

/// Fills a buffer with secure random bytes (Kotlin's `SecureRandom` on the
/// TV).
pub type Random = Arc<dyn Fn(&mut [u8]) + Send + Sync>;
/// Unix seconds, for `paired_at` and `last_seen`.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// How to start the listener.
pub struct Options {
    /// [`PORT`] on the TV; 0 in tests for any free port.
    pub port: u16,
    /// [`SECURE_PORT`] on the TV, for HTTPS; 0 in tests.
    pub secure_port: u16,
    /// The TV's certificate authority: with it, the page is also served over
    /// HTTPS on `secure_port` (REMOTE.md § 2 "Trusting the TV").
    pub authority: Option<Arc<Authority>>,
    /// The page served at `/` ([`PAGE`](crate::PAGE)): its `<!--i18n.js-->`,
    /// `<!--crypto.js-->` and `<!--app.js-->` markers become inline scripts,
    /// allowed by their hashes in the page's Content-Security-Policy.
    pub page: &'static str,
    pub random: Random,
    pub clock: Clock,
    /// Serve the settings page at `/settings` ([`crate::settings`]); its
    /// requests reach the launcher as [`Event::Settings`].
    pub settings: bool,
    /// The certificate from the home network's own authority, served to
    /// browsers that ask by name ([`crate::lan`]); with it, HTTPS runs
    /// even without `authority`.
    pub lan: Option<Arc<CertifiedKey>>,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("port", &self.port)
            .field("secure_port", &self.secure_port)
            .finish_non_exhaustive()
    }
}

/// What happened, for the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event {
    /// A phone proved it read the QR code: show "Allow *name*? Code NN" and
    /// answer with [`Remote::answer_pairing`].
    PairRequest {
        request: u64,
        name: String,
        code: u8,
    },
    /// The person allowed it: save the phones file and record the history
    /// entry.
    Paired(PhoneId),
    /// Too many failed pairings: close the pairing screen.
    PairingClosed,
    Connected(PhoneId),
    Disconnected(PhoneId),
    /// A checked message from an authenticated phone.
    Input {
        phone: PhoneId,
        message: PhoneMessage,
    },
    /// A checked request from the settings page: answer it with `reply`
    /// within [`SETTINGS_WAIT`]. Only `Login` and `NasRing` come without a
    /// session.
    Settings {
        request: Request,
        reply: Reply,
    },
}

/// How long the listener waits for the launcher's answer to a settings
/// request.
pub const SETTINGS_WAIT: Duration = Duration::from_secs(10);

/// The running listener. Dropping it stops the listener and closes every
/// connection.
pub struct Remote {
    shared: Arc<Shared>,
    events: Receiver<Event>,
    address: SocketAddr,
}

/// A connection, plain or over TLS.
enum Conn {
    Plain(TcpStream),
    Secure(Box<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>),
}

impl Conn {
    fn tcp(&self) -> &TcpStream {
        match self {
            Self::Plain(stream) => stream,
            Self::Secure(stream) => &stream.sock,
        }
    }

    fn is_secure(&self) -> bool {
        matches!(self, Self::Secure(_))
    }
}

impl Read for Conn {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buffer),
            Self::Secure(stream) => stream.read(buffer),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(bytes),
            Self::Secure(stream) => stream.write(bytes),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            Self::Secure(stream) => stream.flush(),
        }
    }
}

impl std::fmt::Debug for Remote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Remote")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

/// Sends messages to single phones ([`Remote::outlet`]); usable from any
/// thread, and harmless after the listener stops.
#[derive(Clone)]
pub struct Outlet {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Outlet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outlet").finish_non_exhaustive()
    }
}

impl Outlet {
    /// Sends `message` to `phone`'s connections, after the views and
    /// messages before it; nothing if it isn't connected.
    pub fn send_to(&self, phone: &PhoneId, message: &TvMessage) -> Result<(), RemoteError> {
        let bytes = message.to_bytes()?;
        let state = self.shared.lock();
        for connection in state.connections.iter().filter(|c| c.phone == *phone) {
            let _ = connection.outbox.send(Outgoing::Once(bytes.clone()));
        }
        Ok(())
    }
}

struct Shared {
    state: Mutex<State>,
    events: Mutex<Sender<Event>>,
    random: Random,
    clock: Clock,
    page: Page,
    authority: Option<Arc<Authority>>,
    /// The HTTPS listener's port, when there is one.
    secure_port: Option<u16>,
    stopped: AtomicBool,
    next_id: AtomicU64,
    /// The settings page, when it is served.
    settings: Option<Page>,
    /// The page behind the links of the kids' letter (PROFILES.md § 2c).
    more: Page,
    /// The home authority's certificate ([`Remote::set_lan`]).
    lan: RwLock<Option<Arc<CertifiedKey>>>,
    /// Signed-in settings sessions: token (hex) and when it ends (Unix
    /// seconds).
    sessions: Mutex<VecDeque<(String, u64)>>,
    /// The kids' profile is in use ([`Remote::set_kids`]).
    kids: AtomicBool,
}

#[derive(Default)]
struct State {
    phones: Phones,
    pairing: Option<Pairing>,
    /// The latest view, sent to a phone as soon as it authenticates.
    view: Option<Arc<Vec<u8>>>,
    connections: Vec<Connection>,
    pending: usize,
    attempts: VecDeque<Instant>,
    silent_until: Option<Instant>,
    /// Handover tokens, in memory only: a restart forgets them.
    handovers: Vec<Handover>,
}

/// A one-time token a phone's Home Screen icon may trade for its keys.
struct Handover {
    phone: PhoneId,
    token: [u8; 32],
    until: Instant,
}

struct Pairing {
    secret: [u8; 32],
    until: Instant,
    failures: u8,
    /// The connection waiting for the person's answer.
    waiting: Option<(u64, Sender<bool>)>,
}

struct Connection {
    id: u64,
    phone: PhoneId,
    outbox: Sender<Outgoing>,
}

enum Outgoing {
    /// The latest view: a newer one replaces it before it is sent.
    View(Arc<Vec<u8>>),
    /// A message for this phone only, sent in order (tile pictures).
    Once(Vec<u8>),
    Close,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic while holding the lock leaves plain data behind; carry on
        // rather than take Home down.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn emit(&self, event: Event) {
        let sender = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        // The launcher dropped its receiver: nobody is listening any more.
        let _ = sender.send(event);
    }

    fn random<const N: usize>(&self) -> [u8; N] {
        let mut bytes = [0; N];
        (self.random)(&mut bytes);
        bytes
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

impl Remote {
    /// Binds the port and starts listening. A taken port is
    /// [`RemoteError::PortTaken`]; the listener doesn't start.
    pub fn start(options: Options, phones: Phones) -> Result<Self, RemoteError> {
        let listener = TcpListener::bind(("0.0.0.0", options.port)).map_err(|error| {
            if error.kind() == ErrorKind::AddrInUse {
                RemoteError::PortTaken(options.port)
            } else {
                RemoteError::Io(error.to_string())
            }
        })?;
        let address = listener
            .local_addr()
            .map_err(|error| RemoteError::Io(error.to_string()))?;
        // HTTPS is extra: without it (no certificate, or its port is taken)
        // phones use the page over plain HTTP as before.
        let has_certificate = options.authority.is_some() || options.lan.is_some();
        let secure = has_certificate.then_some(()).and_then(|()| {
            match TcpListener::bind(("0.0.0.0", options.secure_port)) {
                Ok(listener) => Some(listener),
                Err(error) => {
                    log::warn!(
                        "RustTV Remote: no HTTPS on port {}: {error}",
                        options.secure_port
                    );
                    None
                }
            }
        });
        let secure_port = secure
            .as_ref()
            .and_then(|listener| listener.local_addr().ok())
            .map(|address| address.port());
        let (sender, events) = mpsc::channel();
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                phones,
                ..State::default()
            }),
            events: Mutex::new(sender),
            random: options.random,
            clock: options.clock,
            page: Page::build(
                options.page,
                &[
                    ("<!--i18n.js-->", crate::I18N_JS),
                    ("<!--crypto.js-->", crate::CRYPTO_JS),
                    ("<!--app.js-->", crate::APP_JS),
                ],
            ),
            authority: options.authority.filter(|_| secure_port.is_some()),
            secure_port,
            stopped: AtomicBool::new(false),
            next_id: AtomicU64::new(1),
            settings: options.settings.then(settings_page),
            more: Page::build(
                settings::MORE_PAGE,
                &[("<!--more.js-->", settings::MORE_SCRIPT)],
            ),
            lan: RwLock::new(options.lan),
            sessions: Mutex::default(),
            kids: AtomicBool::new(false),
        });
        let accepting = Arc::clone(&shared);
        thread::Builder::new()
            .name("rusttv-remote".to_owned())
            .spawn(move || accept(&listener, &accepting, false))
            .map_err(|error| RemoteError::Io(error.to_string()))?;
        if let Some(listener) = secure {
            let accepting = Arc::clone(&shared);
            thread::Builder::new()
                .name("rusttv-remote-tls".to_owned())
                .spawn(move || accept(&listener, &accepting, true))
                .map_err(|error| RemoteError::Io(error.to_string()))?;
        }
        Ok(Self {
            shared,
            events,
            address,
        })
    }

    /// Serves `certificate` from the home network's own authority to
    /// browsers that ask by name, from the next connection on; `None`
    /// stops. Without an HTTPS listener (none was started) it does nothing.
    pub fn set_lan(&self, certificate: Option<Arc<CertifiedKey>>) {
        *self
            .shared
            .lan
            .write()
            .unwrap_or_else(PoisonError::into_inner) = certificate;
    }

    /// Sets what `/kids` answers: whether the kids' profile is in use.
    pub fn set_kids(&self, on: bool) {
        self.shared.kids.store(on, Ordering::Relaxed);
    }

    /// The bound address (the port matters in tests).
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The HTTPS listener's port, when it runs.
    pub fn secure_port(&self) -> Option<u16> {
        self.shared.secure_port
    }

    /// Hands the events to a thread that waits on them (the launcher
    /// forwards them to its UI thread, so nothing polls while nobody
    /// connects). Afterwards [`Remote::try_event`] and [`Remote::wait_event`]
    /// return nothing.
    pub fn take_events(&mut self) -> Receiver<Event> {
        std::mem::replace(&mut self.events, mpsc::channel().1)
    }

    /// The next event, if any.
    pub fn try_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }

    /// The next event, waiting at most `timeout`.
    pub fn wait_event(&self, timeout: Duration) -> Option<Event> {
        self.events.recv_timeout(timeout).ok()
    }

    /// Opens pairing with a fresh secret (the QR code's) for
    /// [`PAIRING_TIME`]; one phone can pair with it.
    pub fn open_pairing(&self, secret: [u8; 32]) {
        self.shared.lock().pairing = Some(Pairing {
            secret,
            until: Instant::now() + PAIRING_TIME,
            failures: 0,
            waiting: None,
        });
    }

    /// Closes pairing (the pairing screen closed); a phone waiting for an
    /// answer is refused.
    pub fn close_pairing(&self) {
        self.shared.lock().pairing = None;
    }

    /// The person's answer to [`Event::PairRequest`]: OK or Back on the TV.
    pub fn answer_pairing(&self, request: u64, allow: bool) {
        let mut state = self.shared.lock();
        if let Some(pairing) = &mut state.pairing
            && let Some((waiting, answer)) = pairing.waiting.take()
        {
            if waiting == request {
                let _ = answer.send(allow);
            } else {
                pairing.waiting = Some((waiting, answer));
            }
        }
    }

    /// Sends a view to every authenticated phone and keeps it for phones
    /// that connect later.
    pub fn push(&self, message: &TvMessage) -> Result<(), RemoteError> {
        let bytes = Arc::new(message.to_bytes()?);
        let mut state = self.shared.lock();
        state.view = Some(Arc::clone(&bytes));
        for connection in &state.connections {
            let _ = connection.outbox.send(Outgoing::View(Arc::clone(&bytes)));
        }
        Ok(())
    }

    /// Sends to single phones from another thread.
    pub fn outlet(&self) -> Outlet {
        Outlet {
            shared: Arc::clone(&self.shared),
        }
    }

    /// The paired phones now (with `last_seen`), for the phones file.
    pub fn phones(&self) -> Phones {
        self.shared.lock().phones.clone()
    }

    /// Unpairs a phone and closes its connection.
    pub fn revoke(&self, id: &PhoneId) -> Option<Phone> {
        let mut state = self.shared.lock();
        for connection in state.connections.iter().filter(|c| c.phone == *id) {
            let _ = connection.outbox.send(Outgoing::Close);
        }
        state.handovers.retain(|handover| handover.phone != *id);
        state.phones.remove(id)
    }

    /// Renames a phone.
    pub fn rename(&self, id: &PhoneId, name: &str) -> Result<(), RemoteError> {
        self.shared.lock().phones.rename(id, name)
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Relaxed);
        let state = self.shared.lock();
        for connection in &state.connections {
            let _ = connection.outbox.send(Outgoing::Close);
        }
        drop(state);
        // Wake the accept threads so they see the flag.
        let ports = [Some(self.address.port()), self.shared.secure_port];
        for port in ports.into_iter().flatten() {
            let _ = TcpStream::connect_timeout(
                &SocketAddr::from(([127, 0, 0, 1], port)),
                Duration::from_millis(200),
            );
        }
    }
}

/// Serves `listener`'s connections; `secure`: over TLS.
fn accept(listener: &TcpListener, shared: &Arc<Shared>, secure: bool) {
    for stream in listener.incoming() {
        if shared.stopped() {
            return;
        }
        let Ok(stream) = stream else { continue };
        if !admit(shared) {
            continue;
        }
        let serving = Arc::clone(shared);
        let spawned = thread::Builder::new()
            .name("rusttv-remote-phone".to_owned())
            .spawn(move || {
                let mut guard = Admitted {
                    shared: &serving,
                    connection: None,
                    pending: true,
                };
                // Every error just ends this connection.
                let _ = serve(stream, secure, &mut guard);
            });
        if spawned.is_err() {
            shared.lock().pending -= 1;
        }
    }
}

/// Rate and connection caps, before reading a byte.
fn admit(shared: &Shared) -> bool {
    let now = Instant::now();
    let mut state = shared.lock();
    if state.silent_until.is_some_and(|until| now < until) {
        return false;
    }
    state.silent_until = None;
    while state
        .attempts
        .front()
        .is_some_and(|&at| now.duration_since(at) > Duration::from_secs(60))
    {
        state.attempts.pop_front();
    }
    state.attempts.push_back(now);
    if state.attempts.len() > ATTEMPTS_PER_MINUTE {
        state.attempts.clear();
        state.silent_until = Some(now + SILENCE);
        return false;
    }
    if state.pending >= MAX_PENDING || state.connections.len() >= MAX_CONNECTED {
        return false;
    }
    state.pending += 1;
    true
}

/// A connection's bookkeeping, undone when its thread ends.
struct Admitted<'a> {
    shared: &'a Shared,
    connection: Option<(u64, PhoneId)>,
    pending: bool,
}

impl Admitted<'_> {
    fn release(&mut self) {
        if self.pending {
            self.shared.lock().pending -= 1;
            self.pending = false;
        }
    }

    fn authenticated(&mut self, phone: PhoneId) -> Receiver<Outgoing> {
        let (outbox, inbox) = mpsc::channel();
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        let now = (self.shared.clock)();
        let mut state = self.shared.lock();
        state.pending -= 1;
        self.pending = false;
        state.phones.seen(&phone, now);
        state.connections.push(Connection { id, phone, outbox });
        drop(state);
        self.connection = Some((id, phone));
        self.shared.emit(Event::Connected(phone));
        inbox
    }
}

impl Drop for Admitted<'_> {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        if self.pending {
            state.pending -= 1;
        }
        if let Some((id, phone)) = self.connection {
            state.connections.retain(|connection| connection.id != id);
            drop(state);
            self.shared.emit(Event::Disconnected(phone));
        }
    }
}

type Socket = WebSocket<Conn>;

fn serve(stream: TcpStream, secure: bool, guard: &mut Admitted<'_>) -> Result<(), RemoteError> {
    let deadline = Instant::now() + HANDSHAKE_TIME;
    stream.set_nodelay(true).map_err(io)?;
    stream.set_write_timeout(Some(WRITE_TIME)).map_err(io)?;
    let mut stream = if secure {
        // By name, the home authority's certificate; by address, the TV's
        // own for the address the phone connected to. The handshake runs
        // with the first read, under the deadline.
        let ip = stream.local_addr().map_err(io)?.ip();
        // Not for addresses outside the home network.
        let own = guard
            .shared
            .authority
            .as_ref()
            .and_then(|authority| authority.certified(ip).ok());
        let lan = guard
            .shared
            .lan
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if own.is_none() && lan.is_none() {
            return Err(RemoteError::Invalid("no tls".to_owned()));
        }
        let config = crate::tls::server_config(Arc::new(Certificates { lan, own }))?;
        let connection = rustls::ServerConnection::new(config)
            .map_err(|error| RemoteError::Invalid(format!("tls: {error}")))?;
        Conn::Secure(Box::new(rustls::StreamOwned::new(connection, stream)))
    } else {
        Conn::Plain(stream)
    };
    let (head, rest) = read_head(&mut stream, deadline)?;
    let Some(key) = route(&mut stream, guard.shared, &head, &rest)? else {
        return Ok(());
    };
    let answer = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        accept_key(&key)?
    );
    stream.write_all(answer.as_bytes()).map_err(io)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_PHONE_MESSAGE + NONCE_LEN + TAG_LEN))
        .max_frame_size(Some(MAX_PHONE_MESSAGE + NONCE_LEN + TAG_LEN));
    let mut socket = WebSocket::from_partially_read(stream, rest, Role::Server, Some(config));
    let (phone, keys, challenge) = match authenticate(&mut socket, guard.shared, deadline) {
        Ok(authenticated) => authenticated,
        Err(error) => {
            // Free the pending slot before the phone hears "denied", so its
            // next try isn't refused by the cap.
            guard.release();
            deny(&mut socket);
            return Err(error);
        }
    };
    let inbox = guard.authenticated(phone);
    let mut session = Session::tv(&auth::session_key(&keys.key, &challenge));
    send_text(&mut socket, &TvMessage::Ok)?;
    talk(&mut socket, guard.shared, phone, &mut session, &inbox)
}

/// The request head (up to the blank line) and any bytes after it.
fn read_head(stream: &mut Conn, deadline: Instant) -> Result<(Vec<u8>, Vec<u8>), RemoteError> {
    let mut buffer = Vec::with_capacity(1024);
    let mut chunk = [0; 1024];
    loop {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or(RemoteError::Io("handshake timed out".to_owned()))?;
        stream.tcp().set_read_timeout(Some(left)).map_err(io)?;
        let read = stream.read(&mut chunk).map_err(io)?;
        if read == 0 {
            return Err(RemoteError::Io("closed".to_owned()));
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buffer.split_off(end + 4);
            return Ok((buffer, rest));
        }
        if buffer.len() > MAX_HEAD {
            return Err(RemoteError::TooLong("request head"));
        }
    }
}

/// What a request asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route {
    /// The page, for this `Host`.
    Page(String),
    /// A valid WebSocket upgrade from the page itself, with its key.
    Upgrade(String),
    /// The TV's certificate, for phones to trust it (`/tv.crt`).
    Certificate,
    /// An empty answer: over HTTPS, it tells the page the phone trusts the
    /// TV (`/ok`).
    Ok,
    /// The Home Screen icon (`/icon.png`).
    Icon,
    /// Whether the kids' profile is in use, for the home's own automations
    /// (`/kids`, PROFILES.md § 10).
    Kids,
    /// The settings page (`/settings`).
    SettingsPage,
    /// Its service worker ([`settings::WORKER_PATH`]).
    SettingsWorker,
    /// A request of the settings page (`POST /settings/api`) from the page
    /// itself, with its body's length and its session cookie.
    SettingsApi {
        length: usize,
        session: Option<String>,
    },
    /// The page behind a link of the kids' letter (PROFILES.md § 2c).
    MorePage,
    /// That page's request (`POST`): its body's length, the link's code and
    /// minutes; no minutes: the link refuses.
    More {
        length: usize,
        code: String,
        minutes: Option<u32>,
    },
    BadRequest,
    NotFound,
    NotAllowed,
}

/// Reads a request head (pure, so it can be fuzzed); `secure`: it came over
/// HTTPS.
pub(crate) fn classify(head: &[u8], secure: bool) -> Result<Route, RemoteError> {
    if head.len() > MAX_HEAD {
        return Err(RemoteError::TooLong("request head"));
    }
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut request = httparse::Request::new(&mut headers);
    let parsed = request
        .parse(head)
        .map_err(|error| RemoteError::Invalid(error.to_string()))?;
    if parsed.is_partial() {
        return Err(RemoteError::Invalid("partial request".to_owned()));
    }
    let header = |name: &str| {
        request
            .headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .and_then(|header| std::str::from_utf8(header.value).ok())
    };
    let scheme = if secure { "https" } else { "http" };
    let more = request.path.and_then(more_link);
    if request.method == Some("POST") && (request.path == Some("/settings/api") || more.is_some()) {
        // Only the page itself: same origin, our header (which another
        // site's page can't send without a CORS preflight, never
        // answered), JSON, and a body within the cap.
        let same_origin = header("Host").is_some_and(|host| {
            is_host(host) && header("Origin") == Some(format!("{scheme}://{host}").as_str())
        });
        let marked = header(settings::HEADER) == Some("settings");
        let json =
            header("Content-Type").is_some_and(|kind| kind.trim().starts_with("application/json"));
        let length = header("Content-Length").and_then(|value| value.trim().parse::<usize>().ok());
        return Ok(match length {
            Some(length) if same_origin && marked && json && length <= settings::MAX_BODY => {
                match more {
                    Some((code, minutes)) => Route::More {
                        length,
                        code: code.to_owned(),
                        minutes,
                    },
                    None => Route::SettingsApi {
                        length,
                        session: header("Cookie").and_then(session_cookie),
                    },
                }
            }
            _ => Route::BadRequest,
        });
    }
    if request.method != Some("GET") {
        return Ok(Route::NotAllowed);
    }
    if more.is_some() {
        return Ok(Route::MorePage);
    }
    Ok(match request.path {
        Some("/") => match header("Host") {
            Some(host) if is_host(host) => Route::Page(host.to_owned()),
            _ => Route::BadRequest,
        },
        Some("/ws") => {
            let host = header("Host").unwrap_or_default();
            let upgrade = header("Upgrade").is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
            let connection = header("Connection").is_some_and(|v| {
                v.split(',')
                    .any(|part| part.trim().eq_ignore_ascii_case("upgrade"))
            });
            // Only the page itself may open the socket: another site's page
            // in the phone's browser has another Origin.
            let same_origin = header("Origin") == Some(format!("{scheme}://{host}").as_str());
            let version = header("Sec-WebSocket-Version") == Some("13");
            match header("Sec-WebSocket-Key") {
                Some(key) if upgrade && connection && same_origin && version && key.len() <= 64 => {
                    Route::Upgrade(key.to_owned())
                }
                _ => Route::BadRequest,
            }
        }
        Some("/tv.crt") => Route::Certificate,
        Some("/ok") => Route::Ok,
        Some("/icon.png") => Route::Icon,
        Some("/kids") => Route::Kids,
        Some("/settings") => Route::SettingsPage,
        Some(path) if path.split('?').next() == Some(settings::WORKER_PATH) => {
            Route::SettingsWorker
        }
        _ => Route::NotFound,
    })
}

/// The code and the minutes of a link in the kids' letter
/// (`/more/<code>/<minutes>`); no minutes: the link refuses
/// (`/more/<code>/no`).
fn more_link(path: &str) -> Option<(&str, Option<u32>)> {
    let (code, answer) = path.strip_prefix("/more/")?.split_once('/')?;
    let minutes = if answer == settings::MORE_REFUSE {
        None
    } else {
        let mut known = settings::MORE_MINUTES.into_iter();
        Some(known.find(|minutes| minutes.to_string() == answer)?)
    };
    (code.len() == settings::MORE_CODE_LEN
        && code.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
    .then_some((code, minutes))
}

/// The settings session token in a `Cookie` header: 64 hex digits.
fn session_cookie(header: &str) -> Option<String> {
    header.split(';').find_map(|part| {
        let token = part
            .trim()
            .strip_prefix(settings::COOKIE)?
            .strip_prefix('=')?;
        (token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| token.to_ascii_lowercase())
    })
}

/// The page with its scripts inlined, and the hashes that allow exactly
/// those scripts.
struct Page {
    html: String,
    script_hashes: String,
}

impl Page {
    /// `template` with each marker replaced by its script.
    fn build(template: &str, scripts: &[(&str, &str)]) -> Self {
        let mut html = template.to_owned();
        let mut hashes = Vec::new();
        for &(marker, script) in scripts {
            html = html.replace(marker, &format!("<script>{script}</script>"));
            hashes.push(format!(
                "'sha256-{}'",
                crate::hex::base64(&Sha256::digest(script.as_bytes()))
            ));
        }
        Self {
            html,
            script_hashes: hashes.join(" "),
        }
    }
}

fn settings_page() -> Page {
    Page::build(settings::PAGE, &[("<!--settings.js-->", settings::SCRIPT)])
}

/// The settings page as the listener serves it, for its copy on the NAS
/// (NAS_PAGE.md § 2).
pub fn settings_html() -> String {
    settings_page().html
}

/// A `Host` header we put into the page's policy: a name or address and a
/// port, nothing else.
fn is_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 255
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
}

/// Where the page learns the HTTPS port (its `content`), filled in per
/// request; scripts are hashed, the HTML isn't.
const SECURE_PORT_META: &str = r#"<meta name="rusttv-secure-port" content="">"#;

fn respond(
    stream: &mut Conn,
    status: &str,
    kind: &str,
    policy: &str,
    extra: &str,
    body: &[u8],
) -> Result<(), RemoteError> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: {policy}\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).map_err(io)?;
    stream.write_all(body).map_err(io)?;
    stream.flush().map_err(io)
}

/// The host part of a `Host` header, without the port.
fn host_name(host: &str) -> &str {
    match host.rfind(':') {
        Some(colon) if !host[colon..].contains(']') => &host[..colon],
        _ => host,
    }
}

/// Answers a page request itself; for a WebSocket upgrade returns the key.
/// `rest`: the bytes read after the head (the start of a body).
fn route(
    stream: &mut Conn,
    shared: &Shared,
    head: &[u8],
    rest: &[u8],
) -> Result<Option<String>, RemoteError> {
    let none = "default-src 'none'";
    let secure = stream.is_secure();
    match classify(head, secure)? {
        Route::Upgrade(key) => return Ok(Some(key)),
        Route::SettingsPage => match &shared.settings {
            Some(page) => {
                let policy = format!(
                    "default-src 'none'; script-src {}; style-src 'unsafe-inline'; connect-src 'self'; \
                     worker-src 'self'; img-src 'self' blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
                    page.script_hashes
                );
                respond(
                    stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    &policy,
                    "",
                    page.html.as_bytes(),
                )?;
            }
            None => respond(stream, "404 Not Found", "text/plain", none, "", b"")?,
        },
        // The policy is the worker's own: it may only fetch the page.
        Route::SettingsWorker if shared.settings.is_some() => respond(
            stream,
            "200 OK",
            "text/javascript; charset=utf-8",
            "default-src 'none'; connect-src 'self'",
            "",
            settings::WORKER.as_bytes(),
        )?,
        Route::SettingsWorker => respond(stream, "404 Not Found", "text/plain", none, "", b"")?,
        Route::MorePage | Route::More { .. } if shared.settings.is_none() => {
            respond(stream, "404 Not Found", "text/plain", none, "", b"")?;
        }
        // It only shows itself: the time changes with the page's request.
        Route::MorePage => {
            let policy = format!(
                "default-src 'none'; script-src {}; style-src 'unsafe-inline'; connect-src 'self'; \
                 base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
                shared.more.script_hashes
            );
            respond(
                stream,
                "200 OK",
                "text/html; charset=utf-8",
                &policy,
                "",
                shared.more.html.as_bytes(),
            )?;
        }
        Route::More {
            length,
            code,
            minutes,
        } => {
            // The body says nothing. It is read, so that the answer isn't lost
            // when the connection closes.
            read_body(stream, rest, length)?;
            let answer = ask_launcher(shared, Request::KidsMore { code, minutes });
            respond(
                stream,
                status_line(answer.status),
                "application/json",
                none,
                "",
                answer.json.as_bytes(),
            )?;
        }
        Route::SettingsApi { length, session } => {
            if shared.settings.is_none() {
                respond(stream, "404 Not Found", "text/plain", none, "", b"")?;
                return Ok(None);
            }
            let body = read_body(stream, rest, length)?;
            let (answer, cookie) = settings_request(shared, &body, session.as_deref(), secure);
            let cookie =
                cookie.map_or_else(String::new, |cookie| format!("Set-Cookie: {cookie}\r\n"));
            respond(
                stream,
                status_line(answer.status),
                "application/json",
                none,
                &cookie,
                answer.json.as_bytes(),
            )?;
        }
        Route::Page(host) => {
            // Only the inlined scripts run; the page may only open its own
            // socket, and over plain HTTP ask the HTTPS page whether the
            // phone trusts the TV.
            let connect = match (secure, shared.secure_port) {
                (true, _) => format!("wss://{host}"),
                (false, Some(port)) => format!("ws://{host} https://{}:{port}", host_name(&host)),
                (false, None) => format!("ws://{host}"),
            };
            let policy = format!(
                "default-src 'none'; script-src {}; style-src 'unsafe-inline'; img-src 'self' data: blob:; \
                 connect-src {connect}; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
                shared.page.script_hashes
            );
            let port = shared
                .secure_port
                .map(|port| port.to_string())
                .unwrap_or_default();
            let meta = SECURE_PORT_META.replace(r#"content="""#, &format!(r#"content="{port}""#));
            let html = shared.page.html.replacen(SECURE_PORT_META, &meta, 1);
            respond(
                stream,
                "200 OK",
                "text/html; charset=utf-8",
                &policy,
                "",
                html.as_bytes(),
            )?;
        }
        Route::Certificate => match &shared.authority {
            // A certificate download makes iOS offer it as a profile.
            Some(authority) => respond(
                stream,
                "200 OK",
                "application/x-x509-ca-cert",
                none,
                &format!(
                    "Content-Disposition: attachment; filename=\"{}.crt\"\r\n",
                    authority.name()
                ),
                authority.certificate_der(),
            )?,
            None => respond(stream, "404 Not Found", "text/plain", none, "", b"")?,
        },
        Route::Ok => respond(stream, "204 No Content", "text/plain", none, "", b"")?,
        Route::Icon => respond(stream, "200 OK", "image/png", none, "", crate::ICON)?,
        Route::Kids => {
            let kids = shared.kids.load(Ordering::Relaxed);
            let json = format!(r#"{{"kids":{kids}}}"#);
            respond(
                stream,
                "200 OK",
                "application/json",
                none,
                "",
                json.as_bytes(),
            )?;
        }
        Route::BadRequest => respond(stream, "400 Bad Request", "text/plain", none, "", b"")?,
        Route::NotFound => respond(stream, "404 Not Found", "text/plain", none, "", b"")?,
        Route::NotAllowed => respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            none,
            "",
            b"",
        )?,
    }
    Ok(None)
}

/// A request body of `length` bytes: `rest` and then the stream.
fn read_body(stream: &mut Conn, rest: &[u8], length: usize) -> Result<Vec<u8>, RemoteError> {
    let deadline = Instant::now() + HANDSHAKE_TIME;
    let mut body = rest
        .get(..length.min(rest.len()))
        .unwrap_or_default()
        .to_vec();
    let mut chunk = [0; 4096];
    while body.len() < length {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or(RemoteError::Io("body timed out".to_owned()))?;
        stream.tcp().set_read_timeout(Some(left)).map_err(io)?;
        let read = stream.read(&mut chunk).map_err(io)?;
        if read == 0 {
            return Err(RemoteError::Io("closed".to_owned()));
        }
        body.extend_from_slice(&chunk[..read.min(length - body.len())]);
    }
    Ok(body)
}

/// One settings request: the sessions here, the rest by the launcher.
/// Returns the answer and a `Set-Cookie` value, if any.
fn settings_request(
    shared: &Shared,
    body: &[u8],
    session: Option<&str>,
    secure: bool,
) -> (Answer, Option<String>) {
    let Ok(request) = Request::parse(body) else {
        return (Answer::refused(400, "bad_request"), None);
    };
    // Home Assistant's token (SCREENSAVER.md § 6) and Kodi's lock code
    // (PROFILES.md § 9) cross the network only over TLS.
    if !secure && request.carries_secret() {
        return (Answer::refused(403, "https_only"), None);
    }
    let now = (shared.clock)();
    let attributes = format!(
        "Path=/settings; HttpOnly; SameSite=Strict{}",
        if secure { "; Secure" } else { "" }
    );
    let mut sessions = shared
        .sessions
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    sessions.retain(|(_, until)| *until > now);
    match request {
        Request::Logout {} => {
            if let Some(token) = session {
                sessions.retain(|(known, _)| known != token);
            }
            let cookie = format!("{}=; Max-Age=0; {attributes}", settings::COOKIE);
            (Answer::ok("{}".to_owned()), Some(cookie))
        }
        Request::Login { .. } => {
            drop(sessions);
            let answer = ask_launcher(shared, request);
            if answer.status != 200 {
                return (answer, None);
            }
            let token = crate::hex::encode(&shared.random::<32>());
            let mut sessions = shared
                .sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            sessions.push_back((token.clone(), now + settings::SESSION_IDLE));
            while sessions.len() > settings::MAX_SESSIONS {
                sessions.pop_front();
            }
            let cookie = format!(
                "{}={token}; Max-Age={}; {attributes}",
                settings::COOKIE,
                settings::SESSION_IDLE
            );
            (answer, Some(cookie))
        }
        // The launcher checks the token, and the ring shows nothing.
        request if !request.needs_session() => {
            drop(sessions);
            (ask_launcher(shared, request), None)
        }
        request => {
            let known = session.and_then(|token| {
                sessions
                    .iter_mut()
                    .find(|(known, _)| known.as_str() == token)
            });
            let Some(found) = known else {
                return (Answer::refused(401, "login"), None);
            };
            found.1 = now + settings::SESSION_IDLE;
            drop(sessions);
            (ask_launcher(shared, request), None)
        }
    }
}

/// Hands a settings request to the launcher and waits for its answer.
fn ask_launcher(shared: &Shared, request: Request) -> Answer {
    let (sender, answers) = mpsc::channel();
    shared.emit(Event::Settings {
        request,
        reply: Reply(sender),
    });
    answers
        .recv_timeout(SETTINGS_WAIT)
        .unwrap_or_else(|_| Answer::refused(503, "busy"))
}

fn status_line(status: u16) -> &'static str {
    match status {
        200 => "200 OK",
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        409 => "409 Conflict",
        410 => "410 Gone",
        423 => "423 Locked",
        429 => "429 Too Many Requests",
        503 => "503 Service Unavailable",
        _ => "500 Internal Server Error",
    }
}

/// `Sec-WebSocket-Accept`: base64 of SHA-1 over the key and RFC 6455's GUID.
pub(crate) fn accept_key(key: &str) -> Result<String, RemoteError> {
    let mut input = Vec::with_capacity(key.len() + 36);
    input.extend_from_slice(key.as_bytes());
    input.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let digest: [u8; 20] = sha1dc::digest(&input)
        .map_err(|_| RemoteError::Invalid("websocket key".to_owned()))?
        .into();
    Ok(crate::hex::base64(&digest))
}

/// Pairing (if the phone pairs), then the challenge. The phone, its keys and
/// the challenge the session key comes from; on an error the caller answers
/// "denied".
fn authenticate(
    socket: &mut Socket,
    shared: &Shared,
    deadline: Instant,
) -> Result<(PhoneId, PhoneKeys, [u8; 32]), RemoteError> {
    let mut message = read_text(socket, deadline)?;
    if let PhoneMessage::Pair {
        phone_nonce,
        name,
        proof,
    } = &message
    {
        let phone = pair(shared, &phone_nonce.0, name, &proof.0);
        let Some(phone) = phone else {
            return Err(RemoteError::Decrypt);
        };
        send_text(socket, &TvMessage::Paired { phone_id: phone })?;
        // The person took time to press OK; the phone now authenticates as
        // usual.
        message = read_text(socket, Instant::now() + HANDSHAKE_TIME)?;
    } else if let PhoneMessage::Redeem {
        phone_id,
        phone_nonce,
        proof,
    } = &message
    {
        let Some((token, keys)) = redeem(shared, phone_id, &phone_nonce.0, &proof.0) else {
            return Err(RemoteError::Decrypt);
        };
        let reply = TvMessage::Keys {
            auth: crate::protocol::Bytes32(keys.auth),
            key: crate::protocol::Bytes32(keys.key),
        }
        .to_bytes()?;
        let frame = Session::tv(&auth::handover_key(&token, &phone_nonce.0))
            .seal(&reply, shared.random())?;
        socket.send(Message::binary(frame)).map_err(ws)?;
        // The icon now has the keys and authenticates as usual.
        message = read_text(socket, deadline)?;
    }
    let PhoneMessage::Hello { phone_id } = message else {
        return Err(RemoteError::Invalid("expected hello".to_owned()));
    };
    let Some(keys) = shared.lock().phones.get(&phone_id).map(|p| p.keys.clone()) else {
        return Err(RemoteError::Decrypt);
    };
    let challenge: [u8; 32] = shared.random();
    send_text(
        socket,
        &TvMessage::Challenge {
            nonce: crate::protocol::Bytes32(challenge),
        },
    )?;
    let PhoneMessage::Auth { hmac } =
        read_text(socket, deadline.max(Instant::now() + HANDSHAKE_TIME))?
    else {
        return Err(RemoteError::Invalid("expected auth".to_owned()));
    };
    if !auth::verify_auth(&keys.auth, &challenge, &phone_id, &hmac.0) {
        return Err(RemoteError::Decrypt);
    }
    Ok((phone_id, keys, challenge))
}

/// Spends the handover token the proof is for; the token and the phone's
/// keys, `None` if no live token of this phone matches.
fn redeem(
    shared: &Shared,
    phone: &PhoneId,
    phone_nonce: &[u8; 32],
    proof: &[u8; 32],
) -> Option<([u8; 32], PhoneKeys)> {
    let now = Instant::now();
    let mut state = shared.lock();
    state.handovers.retain(|handover| handover.until > now);
    let index = state.handovers.iter().position(|handover| {
        handover.phone == *phone
            && auth::verify_handover_proof(&handover.token, phone_nonce, phone, proof)
    })?;
    let token = state.handovers.remove(index).token;
    let keys = state.phones.get(phone)?.keys.clone();
    Some((token, keys))
}

/// Keeps a phone's new handover token, dropping its oldest past
/// [`HANDOVERS_PER_PHONE`].
fn keep_handover(shared: &Shared, phone: PhoneId, token: [u8; 32]) {
    let now = Instant::now();
    let mut state = shared.lock();
    state
        .handovers
        .retain(|handover| handover.until > now && handover.token != token);
    state.handovers.push(Handover {
        phone,
        token,
        until: now + HANDOVER_TIME,
    });
    let mine = state.handovers.iter().filter(|h| h.phone == phone).count();
    if let Some(excess) = mine.checked_sub(HANDOVERS_PER_PHONE).filter(|&n| n > 0) {
        let mut dropped = 0;
        state.handovers.retain(|handover| {
            let drop = handover.phone == phone && dropped < excess;
            dropped += usize::from(drop);
            !drop
        });
    }
}

/// Checks a pairing request and waits for the person's answer; the new
/// phone's id if they allowed it.
fn pair(shared: &Shared, phone_nonce: &[u8; 32], name: &str, proof: &[u8; 32]) -> Option<PhoneId> {
    let request = shared.next_id.fetch_add(1, Ordering::Relaxed);
    let (answer, answered) = mpsc::channel();
    let (secret, until) = {
        let mut state = shared.lock();
        let pairing = state.pairing.as_mut()?;
        if Instant::now() >= pairing.until || pairing.waiting.is_some() {
            return None;
        }
        if !auth::verify_pairing_proof(&pairing.secret, phone_nonce, name, proof) {
            pairing.failures += 1;
            if pairing.failures >= MAX_PAIRING_FAILURES {
                state.pairing = None;
                drop(state);
                shared.emit(Event::PairingClosed);
            }
            return None;
        }
        pairing.waiting = Some((request, answer));
        (pairing.secret, pairing.until)
    };
    shared.emit(Event::PairRequest {
        request,
        name: name.to_owned(),
        code: auth::match_code(&secret, phone_nonce),
    });
    let left = until.saturating_duration_since(Instant::now());
    let allowed = matches!(answered.recv_timeout(left), Ok(true));
    let mut state = shared.lock();
    // One use: whatever the answer, this QR code is spent.
    if state
        .pairing
        .as_ref()
        .is_some_and(|pairing| pairing.secret == secret)
    {
        state.pairing = None;
    }
    if !allowed {
        return None;
    }
    let id = PhoneId(shared.random());
    let phone = Phone {
        id,
        name: name.to_owned(),
        keys: PhoneKeys::derive(&secret, phone_nonce),
        paired_at: (shared.clock)(),
        last_seen: None,
    };
    state.phones.add(phone).ok()?;
    drop(state);
    shared.emit(Event::Paired(id));
    Some(id)
}

/// The authenticated conversation: sealed messages in, pushed views out.
fn talk(
    socket: &mut Socket,
    shared: &Shared,
    phone: PhoneId,
    session: &mut Session,
    inbox: &Receiver<Outgoing>,
) -> Result<(), RemoteError> {
    socket
        .get_mut()
        .tcp()
        .set_read_timeout(Some(POLL))
        .map_err(io)?;
    let mut poll = POLL;
    let mut busy_until = Instant::now();
    let mut pending = shared.lock().view.clone();
    let mut once = VecDeque::new();
    let mut window = (Instant::now(), 0_u32);
    let mut last_ping = Instant::now();
    let mut last_pong = Instant::now();
    loop {
        loop {
            match inbox.try_recv() {
                Ok(Outgoing::View(view)) => pending = Some(view),
                Ok(Outgoing::Once(message)) => once.push_back(message),
                Ok(Outgoing::Close) | Err(mpsc::TryRecvError::Disconnected) => {
                    return close(socket);
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if shared.stopped() {
            return close(socket);
        }
        if let Some(view) = pending.take() {
            let frame = session.seal(&view, shared.random())?;
            socket.send(Message::binary(frame)).map_err(ws)?;
        }
        while let Some(message) = once.pop_front() {
            let frame = session.seal(&message, shared.random())?;
            socket.send(Message::binary(frame)).map_err(ws)?;
        }
        let now = Instant::now();
        if now.duration_since(last_pong) > PONG_DEADLINE {
            return close(socket);
        }
        if now.duration_since(last_ping) >= PING_EVERY {
            socket.send(Message::Ping(Vec::new().into())).map_err(ws)?;
            last_ping = now;
        }
        let wanted = if now < busy_until { POLL_BUSY } else { POLL };
        if wanted != poll {
            socket
                .get_mut()
                .tcp()
                .set_read_timeout(Some(wanted))
                .map_err(io)?;
            poll = wanted;
        }
        match socket.read() {
            Ok(Message::Binary(frame)) => {
                busy_until = Instant::now() + BUSY_FOR;
                if now.duration_since(window.0) >= Duration::from_secs(1) {
                    window = (now, 0);
                }
                window.1 += 1;
                if window.1 > MAX_PER_SECOND {
                    return close(socket);
                }
                let plaintext = session.open(&frame, MAX_PHONE_MESSAGE)?;
                let message = parse_phone(&plaintext)?;
                match message {
                    PhoneMessage::Pair { .. }
                    | PhoneMessage::Hello { .. }
                    | PhoneMessage::Auth { .. }
                    | PhoneMessage::Redeem { .. } => return close(socket),
                    PhoneMessage::Handover { token } => keep_handover(shared, phone, token.0),
                    message => shared.emit(Event::Input { phone, message }),
                }
            }
            Ok(Message::Pong(_)) => last_pong = Instant::now(),
            Ok(Message::Ping(_) | Message::Frame(_)) => {}
            // After authentication every message is sealed.
            Ok(Message::Text(_) | Message::Close(_)) => return close(socket),
            Err(tungstenite::Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => return Err(ws(error)),
        }
    }
}

fn read_text(socket: &mut Socket, deadline: Instant) -> Result<PhoneMessage, RemoteError> {
    loop {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or(RemoteError::Io("handshake timed out".to_owned()))?;
        socket
            .get_mut()
            .tcp()
            .set_read_timeout(Some(left))
            .map_err(io)?;
        match socket.read() {
            Ok(Message::Text(text)) => return parse_phone(text.as_bytes()),
            Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {}
            Ok(Message::Binary(_) | Message::Close(_)) => {
                return Err(RemoteError::Invalid("expected a text message".to_owned()));
            }
            Err(tungstenite::Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => return Err(ws(error)),
        }
    }
}

fn send_text(socket: &mut Socket, message: &TvMessage) -> Result<(), RemoteError> {
    let bytes = message.to_bytes()?;
    let text = String::from_utf8(bytes).map_err(|_| RemoteError::Invalid("utf-8".to_owned()))?;
    socket.send(Message::text(text)).map_err(ws)
}

fn deny(socket: &mut Socket) {
    let _ = send_text(socket, &TvMessage::Denied);
    let _ = close(socket);
}

fn close(socket: &mut Socket) -> Result<(), RemoteError> {
    let _ = socket.close(None);
    let _ = socket.flush();
    Ok(())
}

fn io(error: std::io::Error) -> RemoteError {
    RemoteError::Io(error.to_string())
}

fn ws(error: tungstenite::Error) -> RemoteError {
    RemoteError::Io(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_opens_only_from_the_page_of_the_same_scheme() {
        let upgrade = |origin: &str| {
            format!(
                "GET /ws HTTP/1.1\r\nHost: tv:8485\r\nOrigin: {origin}\r\nUpgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: a2V5\r\n\r\n"
            )
        };
        let https = upgrade("https://tv:8485");
        let http = upgrade("http://tv:8485");
        assert!(matches!(
            classify(https.as_bytes(), true),
            Ok(Route::Upgrade(_))
        ));
        assert_eq!(
            classify(https.as_bytes(), false).unwrap(),
            Route::BadRequest
        );
        assert!(matches!(
            classify(http.as_bytes(), false),
            Ok(Route::Upgrade(_))
        ));
        assert_eq!(classify(http.as_bytes(), true).unwrap(), Route::BadRequest);
        assert_eq!(host_name("192.168.1.20:8484"), "192.168.1.20");
        assert_eq!(host_name("[fd00::1]:8484"), "[fd00::1]");
        assert_eq!(host_name("[fd00::1]"), "[fd00::1]");
        assert_eq!(host_name("tv"), "tv");
    }

    #[test]
    fn accept_key_matches_rfc_6455() {
        // RFC 6455 § 1.3.
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ==").unwrap(),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    fn shared() -> Shared {
        let (sender, _) = mpsc::channel();
        Shared {
            state: Mutex::new(State::default()),
            events: Mutex::new(sender),
            random: Arc::new(|_: &mut [u8]| {}),
            clock: Arc::new(|| 0),
            page: Page::build("", &[]),
            authority: None,
            secure_port: None,
            stopped: AtomicBool::new(false),
            next_id: AtomicU64::new(1),
            settings: Some(Page::build(settings::PAGE, &[])),
            more: Page::build(settings::MORE_PAGE, &[]),
            lan: RwLock::new(None),
            sessions: Mutex::default(),
            kids: AtomicBool::new(false),
        }
    }

    #[test]
    fn settings_requests_come_only_from_the_page_itself() {
        let post = |origin: &str, extra: &str| {
            format!(
                "POST /settings/api HTTP/1.1\r\nHost: rusttv.example.lan:8485\r\nOrigin: {origin}\r\n\
                 Content-Type: application/json\r\nContent-Length: 16\r\n{extra}\r\n"
            )
        };
        let good = post("https://rusttv.example.lan:8485", "X-RustTV: settings\r\n");
        assert_eq!(
            classify(good.as_bytes(), true).unwrap(),
            Route::SettingsApi {
                length: 16,
                session: None
            }
        );
        let cookie = format!(
            "X-RustTV: settings\r\nCookie: a=b; rusttv_settings={}\r\n",
            "ab".repeat(32)
        );
        let with_cookie = post("https://rusttv.example.lan:8485", &cookie);
        assert!(matches!(
            classify(with_cookie.as_bytes(), true).unwrap(),
            Route::SettingsApi { session: Some(token), .. } if token == "ab".repeat(32)
        ));
        for bad in [
            post("https://evil.example", "X-RustTV: settings\r\n"),
            post("https://rusttv.example.lan:8485", ""),
            post("http://rusttv.example.lan:8485", "X-RustTV: settings\r\n"),
        ] {
            assert_eq!(classify(bad.as_bytes(), true).unwrap(), Route::BadRequest);
        }
        let get = "GET /settings HTTP/1.1\r\nHost: rusttv.example.lan\r\n\r\n";
        assert_eq!(
            classify(get.as_bytes(), false).unwrap(),
            Route::SettingsPage
        );
        let get = |path: &str| {
            let head = format!("GET {path} HTTP/1.1\r\nHost: rusttv.example.lan\r\n\r\n");
            classify(head.as_bytes(), true).unwrap()
        };
        assert_eq!(get("/settings-worker.js"), Route::SettingsWorker);
        assert_eq!(
            get("/settings-worker.js?nas=https%3A%2F%2Fnas.example.lan%3A8487%2Fsettings"),
            Route::SettingsWorker
        );
        assert_eq!(get("/settings-worker.json"), Route::NotFound);
    }

    /// A link of the kids' letter (PROFILES.md § 2c): reading it changes
    /// nothing, and only its own page adds the time.
    #[test]
    fn a_link_of_the_letter_adds_time_only_from_its_page() {
        let code = "0123456789abcdef".repeat(2);
        let head = |method: &str, path: &str, extra: &str| {
            format!("{method} {path} HTTP/1.1\r\nHost: rusttv.example.lan:8485\r\n{extra}\r\n")
        };
        let link = format!("/more/{code}/15");
        let own = "Origin: https://rusttv.example.lan:8485\r\nX-RustTV: settings\r\n\
                   Content-Type: application/json\r\nContent-Length: 2\r\n";
        for (answer, minutes) in [("15", Some(15)), ("60", Some(60)), ("no", None)] {
            let link = format!("/more/{code}/{answer}");
            assert_eq!(
                classify(head("GET", &link, "").as_bytes(), true).unwrap(),
                Route::MorePage
            );
            assert_eq!(
                classify(head("POST", &link, own).as_bytes(), true).unwrap(),
                Route::More {
                    length: 2,
                    code: code.clone(),
                    minutes
                }
            );
        }
        for bad in [
            own.replace("rusttv.example.lan", "evil.example"),
            own.replace("X-RustTV: settings\r\n", ""),
            own.replace("application/json", "text/plain"),
        ] {
            assert_eq!(
                classify(head("POST", &link, &bad).as_bytes(), true).unwrap(),
                Route::BadRequest
            );
        }
        for path in [
            format!("/more/{code}/16"),
            format!("/more/{code}/015"),
            format!("/more/{code}/0"),
            format!("/more/{code}/No"),
            format!("/more/{code}/15/"),
            format!("/more/{}/15", code.to_uppercase()),
            format!("/more/{}/15", &code[1..]),
            "/more/".to_owned(),
        ] {
            assert_eq!(
                classify(head("GET", &path, "").as_bytes(), true).unwrap(),
                Route::NotFound,
                "{path}"
            );
            assert_eq!(
                classify(head("POST", &path, own).as_bytes(), true).unwrap(),
                Route::NotAllowed,
                "{path}"
            );
        }
    }

    #[test]
    fn settings_need_a_session_from_a_right_pin() {
        let mut shared = shared();
        let (sender, events) = mpsc::channel();
        shared.events = Mutex::new(sender);
        shared.random = Arc::new(|bytes: &mut [u8]| bytes.fill(7));
        // The launcher: a right PIN is 1234; the state is `{}`.
        let launcher = thread::spawn(move || {
            for event in events {
                if let Event::Settings { request, reply } = event {
                    reply.send(match request {
                        Request::Login { pin } if pin == "1234" => Answer::ok("{}".to_owned()),
                        Request::Login { .. } => Answer::refused(403, "wrong"),
                        _ => Answer::ok(r#"{"kids":true}"#.to_owned()),
                    });
                }
            }
        });
        let state = br#"{"op":"state"}"#;
        assert_eq!(settings_request(&shared, state, None, true).0.status, 401);
        let wrong = settings_request(&shared, br#"{"op":"login","pin":"0000"}"#, None, true);
        assert_eq!((wrong.0.status, wrong.1), (403, None));
        let (answer, cookie) =
            settings_request(&shared, br#"{"op":"login","pin":"1234"}"#, None, true);
        assert_eq!(answer.status, 200);
        let cookie = cookie.unwrap();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
        assert!(cookie.contains("; Secure"));
        let token = "07".repeat(32);
        assert!(cookie.starts_with(&format!("rusttv_settings={token};")));
        let (answer, _) = settings_request(&shared, state, Some(&token), true);
        assert_eq!(answer.json, r#"{"kids":true}"#);
        // The NAS rings without a session, but only over TLS.
        let ring = format!(r#"{{"op":"nas_ring","token":"{token}"}}"#);
        let rung = |secure| settings_request(&shared, ring.as_bytes(), None, secure).0;
        assert_eq!((rung(true).status, rung(false).status), (200, 403));
        settings_request(&shared, br#"{"op":"logout"}"#, Some(&token), true);
        assert_eq!(
            settings_request(&shared, state, Some(&token), true)
                .0
                .status,
            401
        );
        drop(shared);
        let _ = launcher.join();
    }

    #[test]
    fn a_home_assistant_token_needs_tls() {
        let shared = shared();
        let body = br#"{"op":"screensaver","interval_s":20,"pan_zoom":false,"ambient":true,"clock":true,"date":true,"lists":[],"weather":{"url":"http://homeassistant.example.lan:8123","token":"secret","weather":"weather.home"}}"#;
        let (answer, cookie) = settings_request(&shared, body, None, false);
        assert_eq!((answer.status, cookie), (403, None));
        assert!(answer.json.contains("https_only"));
        assert_eq!(
            settings_request(&shared, body, None, true).0.status,
            401,
            "over TLS it goes on to the session check"
        );
    }

    #[test]
    fn admits_one_pending_connection_at_a_time() {
        let shared = shared();
        assert!(admit(&shared));
        assert!(!admit(&shared));
        shared.lock().pending = 0;
        assert!(admit(&shared));
    }

    #[test]
    fn caps_connected_phones() {
        let shared = shared();
        for id in 0..MAX_CONNECTED {
            let (outbox, _) = mpsc::channel();
            shared.lock().connections.push(Connection {
                id: id as u64,
                phone: PhoneId([0; 16]),
                outbox,
            });
        }
        assert!(!admit(&shared));
    }

    #[test]
    fn goes_silent_after_too_many_attempts() {
        let shared = shared();
        for _ in 0..ATTEMPTS_PER_MINUTE {
            shared.lock().pending = 0;
            assert!(admit(&shared));
        }
        shared.lock().pending = 0;
        assert!(!admit(&shared));
        // Silent for a minute, even though nothing else is pending.
        assert!(!admit(&shared));
        assert!(shared.lock().silent_until.is_some());
    }
}
