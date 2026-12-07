//! A small mDNS responder (RFC 6762): it answers queries for
//! `<name>.local` with the TV's IPv4 address, so a browser on the home
//! network finds the TV by name (PROFILES.md § 8). It answers only A (and
//! ANY) questions for its one name; it doesn't probe for conflicts, browse
//! or announce services.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};

/// The mDNS port.
pub const MDNS_PORT: u16 = 5353;
/// The mDNS IPv4 group.
const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
/// How long others may keep the answer, in seconds (RFC 6762 § 10: 120 for
/// address records).
const TTL: u32 = 120;
/// Legacy unicast answers say at most this (RFC 6762 § 6.7).
const LEGACY_TTL: u32 = 10;
const TYPE_A: u16 = 1;
const TYPE_ANY: u16 = 255;
const CLASS_IN: u16 = 1;
/// The top bit of a record's class: "flush your cache" in answers, "answer
/// by unicast" in questions.
const TOP_BIT: u16 = 0x8000;
/// How often the thread looks at its stop flag.
const POLL: Duration = Duration::from_millis(500);

/// Whether `label` can be the TV's name: 1–63 of `a`–`z`, `0`–`9` and
/// `-`, not starting or ending with `-`.
pub fn is_host_label(label: &str) -> bool {
    (1..=63).contains(&label.len())
        && label
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !label.starts_with('-')
        && !label.ends_with('-')
}

/// A question that asks for our name: the query's id and the question's
/// own bytes (for a legacy unicast answer, which repeats it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asked {
    id: u16,
    question: Vec<u8>,
}

/// Reads a DNS name at `at`, following compression pointers; returns its
/// labels and where the name ends in the packet.
fn read_name(packet: &[u8], mut at: usize) -> Option<(Vec<String>, usize)> {
    let mut labels = Vec::new();
    let mut end = None;
    // Each pointer must go back, so a loop can't go on for ever; this caps
    // the work as well.
    for _ in 0..64 {
        let length = *packet.get(at)?;
        match length {
            0 => return Some((labels, end.unwrap_or(at + 1))),
            1..=63 => {
                let label = packet.get(at + 1..at + 1 + usize::from(length))?;
                labels.push(String::from_utf8_lossy(label).to_ascii_lowercase());
                at += 1 + usize::from(length);
            }
            0xC0..=0xFF => {
                let low = *packet.get(at + 1)?;
                let target = usize::from(u16::from_be_bytes([length & 0x3F, low]));
                if target >= at {
                    return None;
                }
                end.get_or_insert(at + 2);
                at = target;
            }
            _ => return None,
        }
    }
    None
}

fn word(packet: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*packet.get(at)?, *packet.get(at + 1)?]))
}

/// The question of a query `packet` that asks for `<name>.local` (A or
/// ANY), if one does.
pub(crate) fn asks_for(packet: &[u8], name: &str) -> Option<Asked> {
    let id = word(packet, 0)?;
    let flags = word(packet, 2)?;
    // A standard query (QR 0, opcode 0).
    if flags & 0xF800 != 0 {
        return None;
    }
    let questions = word(packet, 4)?;
    let mut at = 12;
    for _ in 0..questions.min(16) {
        let (labels, end) = read_name(packet, at)?;
        let kind = word(packet, end)?;
        let class = word(packet, end + 2)? & !TOP_BIT;
        let question = packet.get(at..end + 4)?.to_vec();
        at = end + 4;
        if labels.len() == 2
            && labels[0] == name
            && labels[1] == "local"
            && class == CLASS_IN
            && (kind == TYPE_A || kind == TYPE_ANY)
        {
            return Some(Asked { id, question });
        }
    }
    None
}

/// An answer with `address` for `<name>.local`. Multicast answers have id
/// 0 and the cache-flush bit; a legacy unicast answer (`legacy`) repeats
/// the query's id and question and a short TTL. `ttl` 0 says goodbye.
pub(crate) fn answer(name: &str, address: Ipv4Addr, legacy: Option<&Asked>, ttl: u32) -> Vec<u8> {
    let mut packet = Vec::with_capacity(64);
    let id = legacy.map_or(0, |asked| asked.id);
    packet.extend_from_slice(&id.to_be_bytes());
    // A response, authoritative.
    packet.extend_from_slice(&0x8400_u16.to_be_bytes());
    let questions = u16::from(legacy.is_some());
    for count in [questions, 1, 0, 0] {
        packet.extend_from_slice(&count.to_be_bytes());
    }
    if let Some(asked) = legacy {
        packet.extend_from_slice(&asked.question);
    }
    for label in [name, "local"] {
        // `is_host_label` keeps a name at most 63 bytes.
        packet.push(u8::try_from(label.len()).unwrap_or(63));
        packet.extend_from_slice(label.as_bytes());
    }
    packet.push(0);
    packet.extend_from_slice(&TYPE_A.to_be_bytes());
    let class = if legacy.is_some() {
        CLASS_IN
    } else {
        CLASS_IN | TOP_BIT
    };
    packet.extend_from_slice(&class.to_be_bytes());
    let ttl = if legacy.is_some() {
        ttl.min(LEGACY_TTL)
    } else {
        ttl
    };
    packet.extend_from_slice(&ttl.to_be_bytes());
    packet.extend_from_slice(&4_u16.to_be_bytes());
    packet.extend_from_slice(&address.octets());
    packet
}

/// The responder's socket: port 5353 shared with the system's own mDNS
/// (address and port reuse), in the mDNS group.
fn socket() -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(unix)]
    socket.set_reuse_port(true)?;
    socket.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MDNS_PORT).into())?;
    socket.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED)?;
    socket.set_multicast_ttl_v4(255)?;
    socket.set_multicast_loop_v4(false)?;
    socket.set_read_timeout(Some(POLL))?;
    Ok(socket.into())
}

/// The running responder; dropping it says goodbye and stops it.
pub struct Announcer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Announcer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Announcer").finish_non_exhaustive()
    }
}

impl Announcer {
    /// Answers for `<name>.local` with the address `address` gives at the
    /// time (the TV's address can change), after announcing it twice.
    pub fn start(
        name: String,
        address: impl Fn() -> Option<Ipv4Addr> + Send + 'static,
    ) -> io::Result<Self> {
        if !is_host_label(&name) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad name"));
        }
        let socket = socket()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("rusttv-mdns".to_owned())
            .spawn(move || serve(&socket, &name, &address, &stopping))?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Announcer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(
    socket: &UdpSocket,
    name: &str,
    address: &dyn Fn() -> Option<Ipv4Addr>,
    stop: &AtomicBool,
) {
    let group = SocketAddr::V4(SocketAddrV4::new(GROUP, MDNS_PORT));
    let send = |packet: &[u8], to: SocketAddr| {
        if let Err(error) = socket.send_to(packet, to) {
            log::debug!("mDNS: sending failed: {error}");
        }
    };
    // Announce twice, a second apart (RFC 6762 § 8.3).
    for _ in 0..2 {
        if let Some(ip) = address() {
            send(&answer(name, ip, None, TTL), group);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    let mut buffer = [0; 1500];
    while !stop.load(Ordering::SeqCst) {
        let Ok((length, from)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        let Some(asked) = asks_for(&buffer[..length], name) else {
            continue;
        };
        let Some(ip) = address() else {
            continue;
        };
        if from.port() == MDNS_PORT {
            send(&answer(name, ip, None, TTL), group);
        } else {
            send(&answer(name, ip, Some(&asked), TTL), from);
        }
    }
    // Goodbye: others drop the name at once (RFC 6762 § 10.1).
    if let Some(ip) = address() {
        send(&answer(name, ip, None, 0), group);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(name: &[&str], kind: u16, id: u16) -> Vec<u8> {
        let mut packet = Vec::new();
        packet.extend_from_slice(&id.to_be_bytes());
        packet.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        for label in name {
            packet.push(u8::try_from(label.len()).unwrap());
            packet.extend_from_slice(label.as_bytes());
        }
        packet.push(0);
        packet.extend_from_slice(&kind.to_be_bytes());
        packet.extend_from_slice(&(CLASS_IN | TOP_BIT).to_be_bytes());
        packet
    }

    #[test]
    fn names_are_lowercase_labels() {
        assert!(is_host_label("rusttv"));
        assert!(is_host_label("living-room-2"));
        for bad in ["", "-tv", "tv-", "Tv", "tv.lan", "тв", &"a".repeat(64)] {
            assert!(!is_host_label(bad), "{bad}");
        }
    }

    #[test]
    fn answers_only_its_own_name_and_address_questions() {
        let asked = asks_for(&query(&["RustTV", "local"], TYPE_A, 7), "rusttv").unwrap();
        assert_eq!(asked.id, 7);
        assert!(asks_for(&query(&["rusttv", "local"], TYPE_ANY, 1), "rusttv").is_some());
        assert!(
            asks_for(&query(&["rusttv", "local"], 28, 1), "rusttv").is_none(),
            "AAAA"
        );
        assert!(asks_for(&query(&["other", "local"], TYPE_A, 1), "rusttv").is_none());
        assert!(asks_for(&query(&["rusttv", "lan"], TYPE_A, 1), "rusttv").is_none());
        let mut response = query(&["rusttv", "local"], TYPE_A, 1);
        response[2] = 0x84;
        assert!(asks_for(&response, "rusttv").is_none(), "a response");
        assert!(asks_for(&[0; 5], "rusttv").is_none());
    }

    #[test]
    fn compression_pointers_must_go_back() {
        // A second question pointing back at the first one's name.
        let mut packet = query(&["other", "local"], TYPE_A, 1);
        packet[5] = 2;
        packet.extend_from_slice(&[6, b'r', b'u', b's', b't', b't', b'v', 0xC0, 18]);
        packet.extend_from_slice(&TYPE_A.to_be_bytes());
        packet.extend_from_slice(&CLASS_IN.to_be_bytes());
        assert!(asks_for(&packet, "rusttv").is_some());
        // A pointer to itself is refused.
        let mut looping = query(&["x"], TYPE_A, 1);
        looping[12] = 0xC0;
        looping[13] = 12;
        assert!(asks_for(&looping, "rusttv").is_none());
    }

    #[test]
    fn answers_carry_the_address() {
        let ip = Ipv4Addr::new(192, 168, 1, 20);
        let multicast = answer("rusttv", ip, None, TTL);
        assert_eq!(&multicast[..4], &[0, 0, 0x84, 0]);
        assert_eq!(&multicast[multicast.len() - 4..], &ip.octets());
        assert_eq!(word(&multicast, 6), Some(1), "one answer");
        let asked = asks_for(&query(&["rusttv", "local"], TYPE_A, 42), "rusttv").unwrap();
        let unicast = answer("rusttv", ip, Some(&asked), TTL);
        assert_eq!(word(&unicast, 0), Some(42));
        assert_eq!(word(&unicast, 4), Some(1), "the question again");
        let ttl = &unicast[unicast.len() - 10..unicast.len() - 6];
        assert_eq!(u32::from_be_bytes(ttl.try_into().unwrap()), LEGACY_TTL);
    }
}
