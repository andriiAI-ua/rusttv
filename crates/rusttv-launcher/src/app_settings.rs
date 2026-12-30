//! Settings of other apps on the settings page (APPS.md). An app brings a
//! form in its APK, an adult allows the app once, and the launcher keeps the
//! values in its files directory. The app gets them from the launcher
//! (`AppSettings.kt`), which reads the same files: change both together.
//!
//! A form and a report are another app's text: only the fields known here
//! go to the page, within the limits of APPS.md.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use rusttv_remote::settings::{AppSecret, is_package, is_web_url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::platform::FormApp;
use crate::screensaver::write_atomic;

/// The directory of these files.
const DIR: &str = "apps";
/// `<package>.json`: the app is allowed, and its values. A package has no
/// hyphen, so no package's file is another one's report.
const FILE: &str = ".json";
/// `<package>-report.json`: what the app said last (`AppSettings.kt`).
const REPORT: &str = "-report.json";

const MAX_SECTIONS: usize = 10;
const MAX_FIELDS: usize = 60;
/// The options in a form, and in a list from an app's report.
const MAX_OPTIONS: usize = 100;
const MAX_LISTED: usize = 500;
/// The longest title, hint, option and line, in characters.
const MAX_TITLE: usize = 80;
const MAX_HINT: usize = 300;
const MAX_OPTION: usize = 200;
const MAX_TEXT: usize = 500;
const MAX_LINES: usize = 100;
/// All the values of one app together, in bytes.
const MAX_VALUES: usize = 20 * 1024;

/// A text for the page: one, or one for each language.
#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum Text {
    One(String),
    Each { uk: String, en: String },
}

impl Text {
    fn fits(&self, most: usize) -> bool {
        match self {
            Self::One(text) => is_line(text, most),
            Self::Each { uk, en } => is_line(uk, most) && is_line(en, most),
        }
    }
}

/// Whether `text` is one line of 1 to `most` characters.
fn is_line(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= most && !text.chars().any(char::is_control)
}

/// What a field holds.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Switch,
    Number,
    Choice,
    Choices,
    Text,
    Lines,
    Time,
    Url,
    Secret,
    /// A type that only a newer RustTV knows.
    #[serde(skip_deserializing)]
    Unknown,
}

#[derive(Clone, Serialize, Deserialize)]
struct Choice {
    value: String,
    title: Text,
}

/// The field shows only while the field `key` has the value `is`.
#[derive(Clone, Serialize, Deserialize)]
struct Condition {
    key: String,
    is: Value,
}

/// One setting, as the form has it and as the page gets it.
#[derive(Clone, Serialize, Deserialize)]
struct Field {
    key: String,
    #[serde(rename = "type")]
    kind: Kind,
    title: Text,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default: Option<Value>,
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    only_if: Option<Condition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    step: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<Vec<Choice>>,
    /// The name of a list in the app's report.
    #[serde(skip_serializing_if = "Option::is_none")]
    options_from: Option<String>,
}

/// What every field has, also one of a type that is unknown here.
#[derive(Deserialize)]
struct Head {
    key: String,
    #[serde(rename = "type")]
    kind: Value,
    title: Text,
}

impl Field {
    fn read(value: &Value) -> Result<Self, String> {
        let head = Head::deserialize(value).map_err(|error| error.to_string())?;
        if Kind::deserialize(&head.kind).is_ok() {
            return Self::deserialize(value).map_err(|error| format!("{}: {error}", head.key));
        }
        Ok(Self {
            key: head.key,
            kind: Kind::Unknown,
            title: head.title,
            hint: None,
            default: None,
            only_if: None,
            min: None,
            max: None,
            step: None,
            options: None,
            options_from: None,
        })
    }

    /// The highest number of characters or lines.
    fn most(&self, limit: usize) -> usize {
        self.max
            .and_then(|max| usize::try_from(max).ok())
            .map_or(limit, |max| max.min(limit))
    }

    /// Whether this field can hold `value`. `listed` answers for a list
    /// that only the app knows.
    fn takes(&self, value: &Value, listed: impl Fn(&str) -> bool) -> bool {
        let offered = |text: &str| match &self.options {
            Some(options) => options.iter().any(|option| option.value == text),
            None => is_line(text, MAX_OPTION) && listed(text),
        };
        // Every entry is a text, and none is there twice.
        let all = |most: usize, fits: &dyn Fn(&str) -> bool| {
            value.as_array().is_some_and(|list| {
                let texts: BTreeSet<&str> = list
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|text| fits(text))
                    .collect();
                list.len() <= most && texts.len() == list.len()
            })
        };
        let text = |fits: &dyn Fn(&str) -> bool| value.as_str().is_some_and(fits);
        match self.kind {
            Kind::Switch => value.is_boolean(),
            Kind::Number => {
                let (Some(min), Some(max)) = (self.min, self.max) else {
                    return false;
                };
                let (min, max) = (i64::from(min), i64::from(max));
                let step = i64::from(self.step.unwrap_or(1));
                value.as_i64().is_some_and(|number| {
                    (min..=max).contains(&number) && (number - min) % step == 0
                })
            }
            Kind::Choice => text(&offered),
            Kind::Choices => all(MAX_LISTED, &offered),
            Kind::Text => text(&|text| is_line(text, self.most(MAX_TEXT))),
            Kind::Lines => all(self.most(MAX_LINES), &|line| is_line(line, MAX_TEXT)),
            Kind::Time => text(&is_time),
            Kind::Url => text(&is_web_url),
            Kind::Secret | Kind::Unknown => false,
        }
    }

    /// What is wrong with the field in the form, whose fields before it are
    /// `earlier`.
    fn check(&self, earlier: &[&Self]) -> Result<(), &'static str> {
        let positive = |number: Option<i32>| number.is_none_or(|number| number > 0);
        if !is_key(&self.key) {
            return Err("a key has a-z, 0-9 and _, and at most 32 characters");
        }
        if earlier.iter().any(|field| field.key == self.key) {
            return Err("the key is there twice");
        }
        if !self.title.fits(MAX_TITLE)
            || self.hint.as_ref().is_some_and(|hint| !hint.fits(MAX_HINT))
        {
            return Err("the title or the hint is empty or too long");
        }
        match self.kind {
            Kind::Number => {
                let fine = self.min.zip(self.max).is_some_and(|(min, max)| min < max);
                if !fine || !positive(self.step) {
                    return Err("a number needs min, max and a positive step");
                }
            }
            Kind::Text | Kind::Lines if !positive(self.max) => return Err("max is positive"),
            Kind::Choice | Kind::Choices => match (&self.options, &self.options_from) {
                (Some(options), None) => {
                    let values: BTreeSet<&str> =
                        options.iter().map(|option| option.value.as_str()).collect();
                    let fine = (1..=MAX_OPTIONS).contains(&options.len())
                        && values.len() == options.len()
                        && options.iter().all(|option| {
                            is_line(&option.value, MAX_OPTION) && option.title.fits(MAX_OPTION)
                        });
                    if !fine {
                        return Err("the options are bad, too many or there twice");
                    }
                }
                (None, Some(name)) if is_key(name) => {}
                _ => return Err("a choice needs options or options_from"),
            },
            _ => {}
        }
        if self.kind != Kind::Unknown
            && self
                .default
                .as_ref()
                .is_some_and(|value| !self.takes(value, |_| true))
        {
            return Err("the default isn't a value of this field");
        }
        if let Some(condition) = &self.only_if {
            // Earlier: so no two fields wait for each other.
            let Some(field) = earlier.iter().find(|field| field.key == condition.key) else {
                return Err("\"if\" needs an earlier field");
            };
            if field.kind != Kind::Unknown && !field.takes(&condition.is, |_| true) {
                return Err("\"if\" has a value that its field can't hold");
            }
        }
        Ok(())
    }
}

/// Whether `text` is a field's key or a list's name, `[a-z][a-z0-9_]{0,31}`.
fn is_key(text: &str) -> bool {
    text.len() <= 32
        && text.starts_with(|first: char| first.is_ascii_lowercase())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Whether `text` is a time of the day, `HH:MM`.
fn is_time(text: &str) -> bool {
    let two = |part: &str, below: u8| {
        part.len() == 2
            && part.bytes().all(|b| b.is_ascii_digit())
            && part.parse::<u8>().is_ok_and(|number| number < below)
    };
    text.split_once(':')
        .is_some_and(|(hours, minutes)| two(hours, 24) && two(minutes, 60))
}

#[derive(Serialize)]
struct Section {
    title: Text,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<Text>,
    fields: Vec<Field>,
}

/// The form of one app.
#[derive(Serialize)]
struct Form {
    /// The form is for a newer RustTV: something in it may be missing here.
    newer: bool,
    sections: Vec<Section>,
}

impl Form {
    /// The form in `text`, as the app's APK has it, or what is wrong.
    fn parse(text: Option<&str>) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct RawForm {
            version: u32,
            sections: Vec<RawSection>,
        }
        #[derive(Deserialize)]
        struct RawSection {
            title: Text,
            hint: Option<Text>,
            fields: Vec<Value>,
        }
        let text = text.ok_or("no form, or one longer than 32 KiB")?;
        let raw: RawForm = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let mut sections = Vec::new();
        for section in raw.sections {
            let fits = section.title.fits(MAX_TITLE)
                && section.hint.as_ref().is_none_or(|hint| hint.fits(MAX_HINT));
            if !fits {
                return Err("the title or the hint of a section is empty or too long".to_owned());
            }
            let fields = section.fields.iter().map(Field::read);
            sections.push(Section {
                title: section.title,
                hint: section.hint,
                fields: fields.collect::<Result<_, _>>()?,
            });
        }
        let form = Self {
            newer: raw.version > 1,
            sections,
        };
        let fields: Vec<&Field> = form.fields().collect();
        if form.sections.len() > MAX_SECTIONS || fields.len() > MAX_FIELDS {
            return Err(format!(
                "more than {MAX_SECTIONS} sections or {MAX_FIELDS} fields"
            ));
        }
        for (index, field) in fields.iter().enumerate() {
            field
                .check(&fields[..index])
                .map_err(|wrong| format!("{}: {wrong}", field.key))?;
        }
        Ok(form)
    }

    fn fields(&self) -> impl Iterator<Item = &Field> {
        self.sections.iter().flat_map(|section| &section.fields)
    }

    fn field(&self, key: &str) -> Option<&Field> {
        self.fields().find(|field| field.key == key)
    }
}

/// What the launcher keeps for an app that an adult allowed. No `Debug`: a
/// log line can't hold the secrets.
#[derive(Default, Serialize, Deserialize)]
struct Stored {
    /// The app's certificate when the adult allowed it ([`FormApp`]).
    certificate: String,
    #[serde(default)]
    values: BTreeMap<String, Value>,
    #[serde(default)]
    secrets: BTreeMap<String, String>,
}

/// One of an app's files. `package` is a package's name ([`is_package`]).
fn file(dir: &Path, package: &str, suffix: &str) -> PathBuf {
    dir.join(DIR).join(format!("{package}{suffix}"))
}

fn read<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    let text = std::fs::read(path).ok()?;
    serde_json::from_slice(&text)
        .inspect_err(|error| {
            // Not the error's text: it can quote a value.
            log::warn!("ignoring {}: line {}", path.display(), error.line());
        })
        .ok()
}

impl Stored {
    fn load(dir: &Path, package: &str) -> Option<Self> {
        read(&file(dir, package, FILE))
    }

    fn save(&self, dir: &Path, package: &str) -> io::Result<()> {
        let text = serde_json::to_vec(self).map_err(io::Error::other)?;
        write_atomic(&file(dir, package, FILE), &text)
    }
}

/// An entry of a list that only the app knows (its cameras, its rooms).
#[derive(Serialize, Deserialize)]
struct Listed {
    value: String,
    title: String,
}

/// What the app says about itself.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Report {
    /// The lists for `options_from`.
    options: BTreeMap<String, Vec<Listed>>,
    status: String,
}

impl Report {
    fn load(dir: &Path, package: &str) -> Option<Self> {
        let mut report: Self = read(&file(dir, package, REPORT))?;
        for list in report.options.values_mut() {
            list.retain(|entry| {
                is_line(&entry.value, MAX_OPTION) && is_line(&entry.title, MAX_OPTION)
            });
            list.truncate(MAX_LISTED);
        }
        report.status = report
            .status
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(MAX_OPTION)
            .collect();
        Some(report)
    }
}

/// Lets `app` read its settings. The settings of an app with another
/// certificate go first: they were for another author's app.
pub(crate) fn allow(dir: &Path, app: &FormApp) -> io::Result<()> {
    if Stored::load(dir, &app.package).is_some_and(|stored| stored.certificate == app.certificate) {
        return Ok(());
    }
    forget(dir, &app.package)?;
    std::fs::create_dir_all(dir.join(DIR))?;
    let stored = Stored {
        certificate: app.certificate.clone(),
        ..Stored::default()
    };
    stored.save(dir, &app.package)
}

/// Takes the permission of `package` back, with its settings and secrets.
pub(crate) fn forget(dir: &Path, package: &str) -> io::Result<()> {
    for suffix in [FILE, REPORT] {
        match std::fs::remove_file(file(dir, package, suffix)) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

/// The packages that an adult allowed.
pub(crate) fn allowed(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir.join(DIR)) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            let package = name.strip_suffix(FILE)?;
            is_package(package).then(|| package.to_owned())
        })
        .collect()
}

/// Why the launcher didn't keep an app's settings.
pub(crate) enum Refusal {
    /// The adult didn't allow the app as it is now.
    NoAccess,
    /// The app's form is bad: nothing can be checked with it.
    BadForm,
    /// The field with this key can't hold its value, or there is none.
    BadValue(String),
    TooLong,
    Storage(io::Error),
}

/// Keeps the page's settings of `app`, checked with the `form` that its APK
/// has now. Without a value the field's default is in force; without a
/// secret the TV keeps the one it has, and `None` drops it.
pub(crate) fn save(
    dir: &Path,
    app: &FormApp,
    form: Option<&str>,
    values: BTreeMap<String, Value>,
    secrets: BTreeMap<String, Option<AppSecret>>,
) -> Result<(), Refusal> {
    let old = Stored::load(dir, &app.package)
        .filter(|stored| stored.certificate == app.certificate)
        .ok_or(Refusal::NoAccess)?;
    let form = Form::parse(form).map_err(|_| Refusal::BadForm)?;
    let report = Report::load(dir, &app.package).unwrap_or_default();
    for (key, value) in &values {
        // An option that the app's list lost stays while nobody changes it.
        let had = |option: &str| match old.values.get(key) {
            Some(Value::Array(list)) => list.iter().any(|entry| entry == option),
            Some(value) => value == option,
            None => false,
        };
        let fits = form.field(key).is_some_and(|field| {
            let list = field
                .options_from
                .as_ref()
                .and_then(|name| report.options.get(name));
            field.takes(value, |option| {
                had(option)
                    || list.is_some_and(|list| list.iter().any(|entry| entry.value == option))
            })
        });
        if !fits {
            return Err(Refusal::BadValue(key.clone()));
        }
    }
    let is = |key: &str, kind: Kind| form.field(key).is_some_and(|field| field.kind == kind);
    let mut new = Stored {
        certificate: old.certificate,
        values,
        secrets: old.secrets,
    };
    // Settings that only a newer RustTV can change stay.
    let kept = old.values.into_iter();
    new.values
        .extend(kept.filter(|(key, _)| is(key, Kind::Unknown)));
    for (key, secret) in secrets {
        if !is(&key, Kind::Secret) {
            return Err(Refusal::BadValue(key));
        }
        match secret {
            Some(secret) => new.secrets.insert(key, secret.0),
            None => new.secrets.remove(&key),
        };
    }
    new.secrets
        .retain(|key, _| is(key, Kind::Secret) || is(key, Kind::Unknown));
    let length = serde_json::to_vec(&(&new.values, &new.secrets)).map_or(usize::MAX, |t| t.len());
    if length > MAX_VALUES {
        return Err(Refusal::TooLong);
    }
    new.save(dir, &app.package).map_err(Refusal::Storage)
}

/// `app` for the page. Without the adult's permission only its name; the
/// secrets only as the keys that the TV has.
pub(crate) fn for_page(dir: &Path, app: &FormApp, form: impl FnOnce() -> Option<String>) -> Value {
    let mut page = json!({
        "package": app.package,
        "label": app.label,
        "certificate": app.certificate,
        "access": "none",
    });
    let Some(stored) = Stored::load(dir, &app.package) else {
        return page;
    };
    if stored.certificate != app.certificate {
        page["access"] = "other".into();
        return page;
    }
    page["access"] = "allowed".into();
    page["report"] = json!(Report::load(dir, &app.package));
    match Form::parse(form().as_deref()) {
        Ok(form) => {
            // A value of an earlier form: the default is in force.
            let values: BTreeMap<&str, &Value> = form
                .fields()
                .filter_map(|field| {
                    let value = stored.values.get(&field.key)?;
                    field
                        .takes(value, |_| true)
                        .then_some((field.key.as_str(), value))
                })
                .collect();
            page["values"] = json!(values);
            page["secrets"] = json!(stored.secrets.keys().collect::<Vec<_>>());
            page["form"] = json!(form);
        }
        Err(wrong) => page["error"] = wrong.into(),
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(fields: &str) -> Result<Form, String> {
        Form::parse(Some(&format!(
            r#"{{"version":1,"sections":[{{"title":"A","fields":[{fields}]}}]}}"#
        )))
    }

    /// The form of one field: whether it takes a value.
    fn takes(field: &str, value: &Value) -> bool {
        let form = form(&field.replacen('{', r#"{"key":"a","title":"A","#, 1)).unwrap();
        form.field("a")
            .unwrap()
            .takes(value, |option| option != "gone")
    }

    /// The form that APPS.md shows is a good one.
    #[test]
    fn the_documents_form_is_good() {
        let document = include_str!("../../../APPS.md").replace("\r\n", "\n");
        let start = document.find("```json\n{\n  \"version\"").unwrap() + "```json\n".len();
        let text = &document[start..][..document[start..].find("```").unwrap()];
        let form = Form::parse(Some(text)).unwrap_or_else(|wrong| panic!("{wrong}"));
        assert!(!form.newer);
        assert_eq!(form.fields().count(), 6);
    }

    #[test]
    fn values_are_checked_with_their_field() {
        let number = r#"{"type":"number","min":5,"max":300,"step":5}"#;
        let choice = r#"{"type":"choice","options":[{"value":"a","title":"A"},{"value":"b","title":{"uk":"Б","en":"B"}}]}"#;
        let choices = r#"{"type":"choices","options_from":"cameras"}"#;
        for (field, good, bad) in [
            (
                r#"{"type":"switch"}"#,
                vec![json!(true)],
                vec![json!(1), json!("true")],
            ),
            (
                number,
                vec![json!(5), json!(300), json!(20)],
                vec![json!(0), json!(305), json!(7), json!(20.5), json!("20")],
            ),
            (
                choice,
                vec![json!("b")],
                vec![json!("c"), json!(["a"]), json!("")],
            ),
            (
                choices,
                vec![json!([]), json!(["yard", "gate"])],
                vec![
                    json!("yard"),
                    json!(["yard", "yard"]),
                    json!(["gone"]),
                    json!([1]),
                ],
            ),
            (
                r#"{"type":"text","max":3}"#,
                vec![json!("їжа")],
                vec![json!("abcd"), json!(" "), json!("a\nb")],
            ),
            (
                r#"{"type":"lines","max":2}"#,
                vec![json!([]), json!(["a", "b c"])],
                vec![json!(["a", "b", "c"]), json!(["a", "a"]), json!([""])],
            ),
            (
                r#"{"type":"time"}"#,
                vec![json!("00:00"), json!("23:59")],
                vec![
                    json!("24:00"),
                    json!("7:30"),
                    json!("07:60"),
                    json!("+7:30"),
                ],
            ),
            (
                r#"{"type":"url"}"#,
                vec![
                    json!("http://nas.example.lan:81/a"),
                    json!("https://example.com"),
                ],
                vec![json!("http://example.com"), json!("file:///a")],
            ),
            (r#"{"type":"secret"}"#, vec![], vec![json!("a")]),
        ] {
            for value in good {
                assert!(takes(field, &value), "{field} {value}");
            }
            for value in bad {
                assert!(!takes(field, &value), "{field} {value}");
            }
        }
    }

    #[test]
    fn a_bad_form_says_what_is_wrong() {
        let title = r#""title":"A""#;
        for (fields, wrong) in [
            (
                format!(r#"{{"key":"A","type":"switch",{title}}}"#),
                "a key has",
            ),
            (
                format!(r#"{{"key":"../a","type":"switch",{title}}}"#),
                "a key has",
            ),
            (
                format!(
                    r#"{{"key":"a","type":"switch",{title}}},{{"key":"a","type":"time",{title}}}"#
                ),
                "twice",
            ),
            (r#"{"key":"a","type":"switch"}"#.to_owned(), "title"),
            (
                r#"{"key":"a","type":"switch","title":{"uk":"А"}}"#.to_owned(),
                "",
            ),
            (
                format!(r#"{{"key":"a","type":"number","max":5,{title}}}"#),
                "min",
            ),
            (
                format!(r#"{{"key":"a","type":"number","min":0,"max":5,"step":0,{title}}}"#),
                "step",
            ),
            (
                format!(r#"{{"key":"a","type":"choice",{title}}}"#),
                "options",
            ),
            (
                format!(r#"{{"key":"a","type":"choice","options":[],{title}}}"#),
                "options",
            ),
            (
                format!(r#"{{"key":"a","type":"number","min":0,"max":5,"default":6,{title}}}"#),
                "default",
            ),
            (
                format!(r#"{{"key":"a","type":"secret","default":"x",{title}}}"#),
                "default",
            ),
            (
                format!(
                    r#"{{"key":"a","type":"switch","if":{{"key":"b","is":true}},{title}}},{{"key":"b","type":"switch",{title}}}"#
                ),
                "earlier",
            ),
            (
                format!(
                    r#"{{"key":"b","type":"switch",{title}}},{{"key":"a","type":"switch","if":{{"key":"b","is":"on"}},{title}}}"#
                ),
                "can't hold",
            ),
            (
                (0..=MAX_FIELDS)
                    .map(|n| format!(r#"{{"key":"a{n}","type":"switch",{title}}}"#))
                    .collect::<Vec<_>>()
                    .join(","),
                "more than",
            ),
        ] {
            let error = form(&fields).err().unwrap_or_else(|| panic!("{fields}"));
            assert!(error.contains(wrong), "{fields}: {error}");
        }
        for text in [
            None,
            Some(""),
            Some("{}"),
            Some(r#"{"version":"1","sections":[]}"#),
        ] {
            assert!(Form::parse(text).is_err(), "{text:?}");
        }
    }

    /// A field of a type that a later RustTV brings doesn't spoil the others.
    #[test]
    fn a_newer_form_shows_what_is_known() {
        let form = Form::parse(Some(
            r#"{"version":2,"sections":[{"title":"A","new":1,"fields":[
                {"key":"a","type":"color","title":"A","min":0.5,"default":"red"},
                {"key":"b","type":"switch","title":"B","unit":"s","if":{"key":"a","is":"red"}}]}]}"#,
        ))
        .unwrap();
        assert!(form.newer);
        assert_eq!(
            json!(form.sections[0].fields),
            json!([
                { "key": "a", "type": "unknown", "title": "A" },
                { "key": "b", "type": "switch", "title": "B", "if": { "key": "a", "is": "red" } },
            ])
        );
    }
}
