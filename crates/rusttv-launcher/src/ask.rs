//! The kids ask for more time by letter (PROFILES.md § 2c): the mail account
//! (`mail.json`), the code in the letter's links (`kids-ask.json`), both in
//! the launcher's files directory, and the letter itself. `Mail.kt` sends it.

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use rusttv_remote::hex;
use rusttv_remote::settings::{MORE_CODE_LEN, MailSettings};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::profile::LocalTime;
use crate::screensaver::write_atomic;

const MAIL_FILE: &str = "mail.json";
const ASK_FILE: &str = "kids-ask.json";

/// Another letter goes out only this long after the last one.
const WAIT_MS: i64 = 5 * 60 * 1000;

/// A letter sent just before midnight can be answered after it, this long.
const NIGHT_MS: i64 = 60 * 60 * 1000;

/// An encoded word of a letter's head holds at most this many bytes of text:
/// 75 characters with its frame (RFC 2047).
const WORD_BYTES: usize = 45;

fn load<T: DeserializeOwned>(dir: &Path, file: &str) -> Option<T> {
    let text = std::fs::read(dir.join(file)).ok()?;
    serde_json::from_slice(&text)
        .inspect_err(|error| log::warn!("ignoring {file}: {error}"))
        .ok()
}

fn save<T: Serialize>(dir: &Path, file: &str, value: &T) -> io::Result<()> {
    let text = serde_json::to_vec(value).map_err(io::Error::other)?;
    write_atomic(&dir.join(file), &text)
}

fn remove(dir: &Path, file: &str) -> io::Result<()> {
    match std::fs::remove_file(dir.join(file)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The mail account with its password. No `Debug`: a log line can't hold it.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Account {
    pub server: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub to: String,
}

impl Account {
    /// The stored account; `None` without one.
    pub fn load(dir: &Path) -> Option<Self> {
        load(dir, MAIL_FILE)
    }

    /// What the page asks for, with the password the TV has when the page
    /// sends none; `None`: the TV has none. The password goes only to the
    /// server and the user it was entered for.
    pub fn asked(asked: MailSettings, old: Option<Self>) -> Option<Self> {
        let password = asked.password.or_else(|| {
            old.filter(|old| {
                old.server == asked.server && old.port == asked.port && old.user == asked.user
            })
            .map(|old| old.password)
        })?;
        Some(Self {
            server: asked.server,
            port: asked.port,
            user: asked.user,
            password,
            to: asked.to,
        })
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        save(dir, MAIL_FILE, self)
    }

    /// Off: the password goes with the file.
    pub fn remove(dir: &Path) -> io::Result<()> {
        remove(dir, MAIL_FILE)
    }

    /// The account for the page, without the password.
    pub fn for_page(&self) -> serde_json::Value {
        json!({
            "server": self.server,
            "port": self.port,
            "user": self.user,
            "to": self.to,
        })
    }

    /// The sender: the user, or the receiver when the user isn't an address.
    pub fn from(&self) -> &str {
        if self.user.contains('@') {
            &self.user
        } else {
            &self.to
        }
    }
}

/// Today's request for more time. All letters of a day have the same code, so
/// a second letter doesn't break the links of the first one. The code works
/// once: an adult adds time or refuses.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ask {
    pub code: String,
    /// The local day of the code ([`LocalTime::day`]).
    day: i64,
    /// When the last letter went out ([`LocalTime::absolute`]).
    #[serde(default)]
    sent_ms: Option<i64>,
    /// When an adult refused the last request. The code is a new one, for the
    /// next letter.
    #[serde(default)]
    refused_ms: Option<i64>,
}

impl Ask {
    /// Today's request, if there is one and its links weren't used.
    pub fn load(dir: &Path, now: LocalTime) -> Option<Self> {
        load(dir, ASK_FILE)
            .filter(|ask: &Self| ask.day == now.day || ask.sent_within(NIGHT_MS, now))
    }

    fn sent_within(&self, ms: i64, now: LocalTime) -> bool {
        within(self.sent_ms, ms, now)
    }

    /// A request with a new code.
    fn new(now: LocalTime) -> io::Result<Self> {
        let mut bytes = [0; MORE_CODE_LEN / 2];
        getrandom::fill(&mut bytes).map_err(io::Error::other)?;
        Ok(Self {
            code: hex::encode(&bytes),
            day: now.day,
            sent_ms: None,
            refused_ms: None,
        })
    }

    /// Today's request for the next letter, a new one if there is none. What
    /// an adult refused before is over.
    pub fn open(dir: &Path, now: LocalTime) -> io::Result<Self> {
        let ask = match Self::load(dir, now) {
            Some(ask) if ask.refused_ms.is_none() => return Ok(ask),
            Some(ask) => Self {
                refused_ms: None,
                ..ask
            },
            None => Self::new(now)?,
        };
        save(dir, ASK_FILE, &ask)?;
        Ok(ask)
    }

    /// A letter with this code went out.
    pub fn sent(mut self, dir: &Path, now: LocalTime) -> io::Result<()> {
        self.sent_ms = Some(now.absolute());
        save(dir, ASK_FILE, &self)
    }

    /// When the last letter went out, in seconds of the TV's local time.
    pub fn sent_at(&self) -> Option<i64> {
        self.sent_ms.map(|ms| ms.div_euclid(1000))
    }

    /// When an adult refused, in seconds of the TV's local time.
    pub fn refused_at(&self) -> Option<i64> {
        self.refused_ms.map(|ms| ms.div_euclid(1000))
    }

    /// The last letter, or an adult's "no", is too fresh for another letter.
    pub fn waits(&self, now: LocalTime) -> bool {
        self.sent_within(WAIT_MS, now) || within(self.refused_ms, WAIT_MS, now)
    }

    /// Whether `code` is the one of today's letters.
    fn is_todays(dir: &Path, code: &str, now: LocalTime) -> bool {
        Self::load(dir, now).is_some_and(|ask| {
            // Each byte counts, so the time of the answer tells nothing.
            ask.code
                .bytes()
                .zip(code.bytes())
                .fold(ask.code.len() ^ code.len(), |sum, (a, b)| {
                    sum | usize::from(a ^ b)
                })
                == 0
        })
    }

    /// A link with `code` adds time: whether it is today's. It works only
    /// once, so the request goes; an error keeps it, and nothing may be added.
    pub fn take(dir: &Path, code: &str, now: LocalTime) -> io::Result<bool> {
        if !Self::is_todays(dir, code, now) {
            return Ok(false);
        }
        remove(dir, ASK_FILE)?;
        Ok(true)
    }

    /// The link with `code` that refuses: whether it is today's. The letter's
    /// other links end with it, too, and the kids can ask again later.
    pub fn refuse(dir: &Path, code: &str, now: LocalTime) -> io::Result<bool> {
        if !Self::is_todays(dir, code, now) {
            return Ok(false);
        }
        let next = Self {
            refused_ms: Some(now.absolute()),
            ..Self::new(now)?
        };
        save(dir, ASK_FILE, &next)?;
        Ok(true)
    }
}

/// `at` ([`LocalTime::absolute`]) was less than `ms` ago.
fn within(at: Option<i64>, ms: i64, now: LocalTime) -> bool {
    at.is_some_and(|at| (0..ms).contains(&(now.absolute() - at)))
}

/// A button of the letter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Button {
    /// On the button: "✅ 15 min".
    pub label: String,
    /// In the plain text, before the address: "Add 15 min".
    pub line: String,
    pub url: String,
}

/// A letter in the TV's language.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Letter {
    pub subject: String,
    pub text: String,
    /// The rows of buttons: the first adds time, the next one refuses.
    pub buttons: Vec<Vec<Button>>,
    /// Under the buttons.
    pub note: String,
    /// The text of the message that a mail bot shows in Telegram in place of the
    /// letter, with the same buttons; empty: the letter itself.
    pub telegram: String,
}

impl Letter {
    /// The letter as the server takes it (RFC 5322), ASCII only. `unix` is the
    /// time now in seconds, `id` a random name for this letter.
    ///
    /// The buttons are links in the HTML part and addresses in the plain one.
    /// For a mail bot they are in the attachment `telegram.json`, and in
    /// `X-Telegram-Button` heads for a version that doesn't know it.
    pub fn message(&self, account: &Account, unix: i64, id: &str) -> String {
        let mut plain = format!("{}\r\n\r\n", self.text);
        let mut buttons = String::new();
        let mut heads = String::new();
        for (index, row) in self.buttons.iter().enumerate() {
            let color = if index == 0 { "#f5a524" } else { "#e5e7eb" };
            buttons.push_str("<p>");
            for Button { label, line, url } in row {
                let _ = write!(plain, "{line}: {url}\r\n");
                let _ = write!(heads, "X-Telegram-Button: {}\r\n <{url}>\r\n", words(label));
                let _ = write!(
                    buttons,
                    "<a href=\"{}\" style=\"display:inline-block;margin:0 8px 8px 0;\
                     padding:12px 20px;border-radius:8px;background:{color};color:#0e1014;\
                     font-weight:600;text-decoration:none\">{}</a>\r\n",
                    escaped(url),
                    escaped(label)
                );
            }
            buttons.push_str("</p>\r\n");
        }
        if !self.note.is_empty() {
            let _ = write!(plain, "\r\n{}\r\n", self.note);
        }
        let html = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"></head>\
             <body style=\"font:16px/1.5 sans-serif\">\r\n<p>{}</p>\r\n{buttons}\
             <p style=\"color:#6b7280;font-size:14px\">{}</p>\r\n</body></html>\r\n",
            escaped(&self.text),
            escaped(&self.note)
        );
        let from = account.from();
        let domain = from.rsplit('@').next().unwrap_or("localhost");
        let mut body = format!(
            "Content-Type: multipart/alternative; boundary=\"rusttv-{id}\"\r\n\r\n\
             {plain}{html}--rusttv-{id}--\r\n",
            plain = part(&format!("rusttv-{id}"), "text/plain; charset=utf-8", &plain),
            html = part(&format!("rusttv-{id}"), "text/html; charset=utf-8", &html),
        );
        if !self.telegram.is_empty() {
            // No name of a boundary may begin with the other one (RFC 2046).
            body = format!(
                "Content-Type: multipart/mixed; boundary=\"letter-{id}\"\r\n\r\n\
                 --letter-{id}\r\n{body}{json}--letter-{id}--\r\n",
                json = part(
                    &format!("letter-{id}"),
                    "application/json\r\n\
                     Content-Disposition: attachment; filename=\"telegram.json\"",
                    &self.telegram_json(),
                ),
            );
        }
        format!(
            "From: RustTV <{from}>\r\nTo: <{to}>\r\nSubject: {subject}\r\nDate: {date}\r\n\
             Message-ID: <{id}@{domain}>\r\nAuto-Submitted: auto-generated\r\n{heads}\
             MIME-Version: 1.0\r\n{body}",
            to = account.to,
            subject = words(&self.subject),
            date = date(unix),
        )
    }

    /// The message for Telegram: its text and its rows of buttons.
    fn telegram_json(&self) -> String {
        let rows: Vec<Vec<_>> = self
            .buttons
            .iter()
            .map(|row| {
                row.iter()
                    .map(|button| json!({ "text": button.label, "url": button.url }))
                    .collect()
            })
            .collect();
        json!({ "text": self.telegram, "buttons": rows }).to_string()
    }
}

/// One part of the letter, in base64. `kind`: its type, and more of its head.
fn part(boundary: &str, kind: &str, text: &str) -> String {
    let mut part = format!(
        "--{boundary}\r\nContent-Type: {kind}\r\n\
         Content-Transfer-Encoding: base64\r\n\r\n"
    );
    // 57 bytes are one full line of 76 characters.
    for line in text.as_bytes().chunks(57) {
        part.push_str(&hex::base64(line));
        part.push_str("\r\n");
    }
    part
}

/// Text for the letter's head, as encoded words of whole characters (RFC 2047).
fn words(text: &str) -> String {
    let mut words = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = (1..=rest.len().min(WORD_BYTES))
            .rev()
            .find(|end| rest.is_char_boundary(*end))
            .unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        words.push(format!("=?UTF-8?B?{}?=", hex::base64(word.as_bytes())));
        rest = after;
    }
    words.join("\r\n ")
}

/// Text for HTML and its attributes.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// The `Date` of a letter, in UTC (RFC 5322).
fn date(unix: i64) -> String {
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let weekday = LocalTime::new(unix.saturating_mul(1000), 0).weekday();
    // "2026-12-28 18:05"
    let time = crate::ui::format_time(unix);
    let month = time[5..7].parse::<usize>().map_or(0, |month| month - 1);
    format!(
        "{}, {} {} {} {}:{:02} +0000",
        DAYS[weekday],
        &time[8..10],
        MONTHS[month],
        &time[..4],
        &time[11..],
        unix.rem_euclid(60)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENING: LocalTime = LocalTime {
        day: 20_815,
        ms: 18 * 60 * 60 * 1000,
    };

    fn later(ms: i64) -> LocalTime {
        LocalTime::new(EVENING.absolute() + ms, 0)
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rusttv-ask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn account() -> Account {
        Account {
            server: "mail.example.com".to_owned(),
            port: 465,
            user: "tv@example.com".to_owned(),
            password: "hush".to_owned(),
            to: "family@example.com".to_owned(),
        }
    }

    /// The bytes of `text` in base64, for the test's own reading of a letter.
    fn unbase64(text: &str) -> Vec<u8> {
        const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let digits: Vec<u32> = text
            .chars()
            .filter(|c| !matches!(c, '=' | '\r' | '\n'))
            .map(|c| u32::try_from(ALPHABET.find(c).unwrap()).unwrap())
            .collect();
        digits
            .chunks(4)
            .flat_map(|chunk| {
                let n =
                    chunk.iter().fold(0, |n, digit| (n << 6) | digit) << (6 * (4 - chunk.len()));
                n.to_be_bytes()[1..chunk.len()].to_vec()
            })
            .collect()
    }

    #[test]
    fn the_code_lasts_a_day_and_works_once() {
        let dir = dir("code");
        assert!(!Ask::take(&dir, "", EVENING).unwrap(), "nobody asked");
        let first = Ask::open(&dir, EVENING).unwrap();
        assert_eq!(first.code.len(), MORE_CODE_LEN);
        assert!(!first.waits(EVENING) && first.sent_at().is_none());
        let code = first.code.clone();
        first.sent(&dir, EVENING).unwrap();
        let again = Ask::open(&dir, later(WAIT_MS)).unwrap();
        assert_eq!(again.code, code, "the first letter's links still work");
        assert!(again.waits(later(WAIT_MS - 1)));
        assert!(!again.waits(later(WAIT_MS)));
        assert!(!again.waits(later(-1)), "the clock went back");

        assert!(!Ask::take(&dir, &code[1..], EVENING).unwrap());
        assert!(!Ask::take(&dir, &"0".repeat(MORE_CODE_LEN), EVENING).unwrap());
        let day = 24 * 60 * 60 * 1000;
        assert!(!Ask::take(&dir, &code, later(day)).unwrap(), "the next day");
        assert!(Ask::take(&dir, &code, later(60_000)).unwrap());
        assert!(!Ask::take(&dir, &code, later(60_000)).unwrap(), "once");
        assert_ne!(Ask::open(&dir, EVENING).unwrap().code, code);

        // "No" ends the links, too. The next letter waits, and has a new code.
        let ask = Ask::open(&dir, EVENING).unwrap();
        let code = ask.code.clone();
        ask.sent(&dir, EVENING).unwrap();
        let minutes = |minutes: i64| later(minutes * 60_000);
        assert!(!Ask::refuse(&dir, &"0".repeat(MORE_CODE_LEN), minutes(4)).unwrap());
        assert!(Ask::refuse(&dir, &code, minutes(4)).unwrap());
        assert!(!Ask::take(&dir, &code, minutes(4)).unwrap());
        assert!(!Ask::refuse(&dir, &code, minutes(4)).unwrap());
        let refused = Ask::load(&dir, minutes(8)).unwrap();
        assert_eq!(refused.refused_at(), Some(minutes(4).absolute() / 1000));
        assert!(refused.waits(minutes(8)) && !refused.waits(minutes(9)));
        let next = Ask::open(&dir, minutes(9)).unwrap();
        assert!(next.code == refused.code && next.code != code);
        assert!(next.refused_at().is_none() && !next.waits(minutes(9)));
        assert_eq!(Ask::load(&dir, minutes(9)), Some(next));
        remove(&dir, ASK_FILE).unwrap();

        // A letter from 23:50 also works at 0:40, not at 1:00.
        let night = later(6 * 60 * 60 * 1000 - 10 * 60_000);
        let ask = Ask::open(&dir, night).unwrap();
        let code = ask.code.clone();
        ask.sent(&dir, night).unwrap();
        let after = |minutes: i64| LocalTime::new(night.absolute() + minutes * 60_000, 0);
        assert_eq!(after(50).day, night.day + 1);
        assert!(Ask::load(&dir, after(60)).is_none());
        assert!(Ask::take(&dir, &code, after(50)).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_password_stays_with_its_server_and_user() {
        let asked = |server: &str, user: &str, password: Option<&str>| MailSettings {
            server: server.to_owned(),
            port: 465,
            user: user.to_owned(),
            password: password.map(str::to_owned),
            to: "other@example.com".to_owned(),
        };
        let kept = Account::asked(
            asked("mail.example.com", "tv@example.com", None),
            Some(account()),
        );
        let kept = kept.unwrap();
        assert_eq!(
            (kept.password.as_str(), kept.to.as_str()),
            ("hush", "other@example.com")
        );
        for (server, user) in [
            ("mail.evil.example", "tv@example.com"),
            ("mail.example.com", "other"),
        ] {
            assert!(Account::asked(asked(server, user, None), Some(account())).is_none());
            assert!(Account::asked(asked(server, user, Some("new")), Some(account())).is_some());
        }
        assert!(Account::asked(asked("mail.example.com", "tv@example.com", None), None).is_none());
        assert!(!account().for_page().to_string().contains("hush"));
    }

    /// The letter for a mail program, a plain reader and a mail bot: ASCII lines
    /// of a legal length, the links in both parts, in the heads and in the
    /// message for Telegram.
    #[test]
    fn the_letter_has_its_links_in_all_parts_and_in_the_heads() {
        let url = "https://rusttv.example.lan:8485/more/0123456789abcdef0123456789abcdef/15";
        let no = "https://rusttv.example.lan:8485/more/0123456789abcdef0123456789abcdef/no";
        let letter = Letter {
            subject: "RustTV: діти просять ще час, і це доволі довгий заголовок листа".to_owned(),
            text: "Час <дітей> закінчився.".to_owned(),
            buttons: vec![
                vec![Button {
                    label: "✅ 15 хв".to_owned(),
                    line: "Додати 15 хв".to_owned(),
                    url: url.to_owned(),
                }],
                vec![Button {
                    label: "❌ Відмовити".to_owned(),
                    line: "Відмовити".to_owned(),
                    url: no.to_owned(),
                }],
            ],
            note: "Один раз.".to_owned(),
            telegram: "🙋 Запит на \"час\"".to_owned(),
        };
        let message = letter.message(&account(), 1_798_481_105, "abcd");
        assert!(message.is_ascii());
        assert!(
            message
                .split("\r\n")
                .all(|line| line.len() <= 100 && !line.contains('\n'))
        );
        let (head, body) = message.split_once("\r\n\r\n").unwrap();
        for line in [
            "From: RustTV <tv@example.com>",
            "To: <family@example.com>",
            "Date: Mon, 28 Dec 2026 18:05:05 +0000",
            "Message-ID: <abcd@example.com>",
            "MIME-Version: 1.0",
            "Content-Type: multipart/mixed; boundary=\"letter-abcd\"",
        ] {
            assert!(
                head.split("\r\n").any(|found| found == line),
                "{line}\n{head}"
            );
        }
        let decoded = |field: &str| {
            let start = head.find(field).unwrap() + field.len();
            let end = head[start..]
                .match_indices("\r\n")
                .find(|(at, _)| !head[start + at + 2..].starts_with(' '))
                .map_or(head.len(), |(at, _)| start + at);
            let bytes: Vec<u8> = head[start..end]
                .split("\r\n ")
                .filter_map(|word| word.trim().strip_prefix("=?UTF-8?B?")?.strip_suffix("?="))
                .flat_map(unbase64)
                .collect();
            String::from_utf8(bytes).unwrap()
        };
        assert_eq!(decoded("Subject: "), letter.subject);
        assert_eq!(decoded("X-Telegram-Button: "), "✅ 15 хв");
        assert!(head.contains(&format!("?=\r\n <{url}>\r\n")));
        assert!(!head.contains("hush"));
        let (texts, attached) = body
            .strip_prefix("--letter-abcd\r\n")
            .and_then(|body| body.strip_suffix("--letter-abcd--\r\n"))
            .and_then(|body| body.split_once("--letter-abcd\r\n"))
            .unwrap();
        let (kind, json) = attached.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            kind,
            "Content-Type: application/json\r\n\
             Content-Disposition: attachment; filename=\"telegram.json\"\r\n\
             Content-Transfer-Encoding: base64"
        );
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&unbase64(json)).unwrap(),
            json!({
                "text": "🙋 Запит на \"час\"",
                "buttons": [
                    [{ "text": "✅ 15 хв", "url": url }],
                    [{ "text": "❌ Відмовити", "url": no }],
                ],
            })
        );

        // The parts for a mail program are a whole letter without Telegram's.
        let texts = texts
            .strip_prefix("Content-Type: multipart/alternative; boundary=\"rusttv-abcd\"\r\n\r\n")
            .unwrap();
        assert!(texts.ends_with("--rusttv-abcd--\r\n"));
        let plain = Letter {
            telegram: String::new(),
            ..letter
        };
        let plain = plain.message(&account(), 1_798_481_105, "abcd");
        assert!(plain.ends_with(&format!("boundary=\"rusttv-abcd\"\r\n\r\n{texts}")));
        assert!(!plain.contains("letter-abcd"));
        let parts: Vec<String> = texts
            .split("--rusttv-abcd")
            .filter_map(|part| part.split_once("\r\n\r\n"))
            .map(|(_, text)| String::from_utf8(unbase64(text)).unwrap())
            .collect();
        assert_eq!(
            parts[0],
            format!(
                "Час <дітей> закінчився.\r\n\r\nДодати 15 хв: {url}\r\nВідмовити: {no}\r\n\r\n\
                 Один раз.\r\n"
            )
        );
        assert!(parts[1].contains("Час &lt;дітей&gt; закінчився."));
        assert!(parts[1].contains(&format!("<a href=\"{url}\"")));
        assert!(parts[1].contains(">✅ 15 хв</a>"));
        assert!(parts[1].contains(">❌ Відмовити</a>"));
    }
}
