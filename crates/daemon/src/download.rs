//! The download of a sprint's or an issue's records: one JSON
//! Lines file, every record in time order, for an agent to read or for an audit, with every
//! secret the factory holds or a token format names replaced by `[masked]`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use ovenspring_core::output::StepOutput;
use ovenspring_store::Store;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::DaemonError;
use crate::owner::ApprovalRecord;
use crate::records::{self, LaunchLine};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Sprint(String),
    Issue(String),
}

impl Scope {
    /// `sprint:<id>` or `issue:<key>`.
    pub fn parse(text: &str) -> Option<Scope> {
        match text.split_once(':')? {
            ("sprint", id) if !id.is_empty() => Some(Scope::Sprint(id.to_owned())),
            ("issue", key) if !key.is_empty() => Some(Scope::Issue(key.to_owned())),
            _ => None,
        }
    }

    pub fn name(&self) -> String {
        match self {
            Scope::Sprint(id) => format!("sprint-{id}"),
            Scope::Issue(key) => key.clone(),
        }
    }
}

const MASK: &str = "[masked]";

/// Token formats the design names, masked wherever they start a word.
const PREFIXES: [&str; 8] = [
    "xoxb-",
    "xoxp-",
    "xapp-",
    "github_pat_",
    "ghp_",
    "gho_",
    "lin_api_",
    "sk-",
];

fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn word_start(text: &str, at: usize) -> bool {
    text.get(..at)
        .and_then(|before| before.chars().next_back())
        .is_none_or(|c| !token_char(c))
}

/// The length of a token starting at `at`, when one does.
fn token_at(text: &str, at: usize) -> Option<usize> {
    let rest = text.get(at..)?;
    if !word_start(text, at) {
        return None;
    }
    for prefix in PREFIXES {
        if let Some(body) = rest.strip_prefix(prefix) {
            let len = body.chars().take_while(|c| token_char(*c)).count();
            return (len > 0).then_some(prefix.len() + len);
        }
    }
    let aws = rest.starts_with("AKIA") || rest.starts_with("ASIA");
    if aws {
        let key: String = rest.chars().take(20).collect();
        let tail = rest.chars().nth(20);
        if key.len() == 20
            && key
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            && tail.is_none_or(|c| !c.is_ascii_alphanumeric())
        {
            return Some(20);
        }
    }
    if rest.starts_with("-----BEGIN") {
        let begin = rest.find("PRIVATE KEY-----")?;
        if !rest.get(..begin)?.contains('\n') && !rest.get(..begin)?.contains("\\n") {
            let end_marker = rest.find("-----END")?;
            let end = rest.get(end_marker..)?.find("PRIVATE KEY-----")?;
            return Some(end_marker + end + "PRIVATE KEY-----".len());
        }
    }
    None
}

/// `text` with every value in `secrets` and every token the design's formats name replaced by
/// `[masked]`.
pub fn mask(text: &str, secrets: &[&str]) -> String {
    let mut out = text.to_owned();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        out = out.replace(secret, MASK);
    }
    let mut masked = String::with_capacity(out.len());
    let mut at = 0;
    while let Some(c) = out.get(at..).and_then(|r| r.chars().next()) {
        if let Some(len) = token_at(&out, at) {
            masked.push_str(MASK);
            at += len;
        } else {
            masked.push(c);
            at += c.len_utf8();
        }
    }
    masked
}

fn text_of(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn record(kind: &str, at: &str, mut body: Value) -> Value {
    if let Some(obj) = body.as_object_mut() {
        obj.insert("type".into(), json!(kind));
        obj.insert("at".into(), json!(at));
    }
    body
}

/// The JSON Lines of `scope`, in time order, masked with the credentials in `secrets`.
pub fn download(store: &Store, scope: &Scope, secrets: &[&str]) -> Result<String, DaemonError> {
    // A sprint's records are the lines that name the sprint, so another sprint's run of one of its
    // issues stays out; an issue's are the lines that name the key, every run of it.
    let ours = |v: &Value| match scope {
        Scope::Sprint(id) => text_of(v, "sprint").as_deref() == Some(id.as_str()),
        Scope::Issue(key) => text_of(v, "issue").as_deref() == Some(key.as_str()),
    };
    let mut out: Vec<Value> = Vec::new();
    for v in records::lines(store, "events.jsonl")? {
        if ours(&v) {
            out.push(record("event", &text_of(&v, "at").unwrap_or_default(), v));
        }
    }
    let launches = records::lines(store, records::LAUNCHES)?;
    // Ends carry only the item name. Keep the raw records (including extra fields),
    // but only a decodable start or end can set the item's time, in file order.
    let mut items: BTreeMap<String, String> = launches
        .iter()
        .filter(|v| ours(v))
        .filter_map(|v| Some((text_of(v, "item")?, String::new())))
        .collect();
    for v in launches {
        if let Some(at) = v
            .get("item")
            .and_then(Value::as_str)
            .and_then(|i| items.get_mut(i))
        {
            if let Ok(line) = LaunchLine::deserialize(&v) {
                *at = match line {
                    LaunchLine::Start(start) => start.at,
                    LaunchLine::End(end) => end.at,
                };
            }
            out.push(record("launch", &text_of(&v, "at").unwrap_or_default(), v));
        }
    }
    let mut decisions = BTreeSet::new();
    for d in records::decisions(store)? {
        let ours = match scope {
            Scope::Sprint(id) => d.sprint.as_ref() == Some(id),
            Scope::Issue(key) => d.issue.as_ref() == Some(key),
        };
        if ours {
            let at = d.answer.as_ref().map(|a| a.at.clone()).unwrap_or_default();
            out.push(record("decision", &at, json_of(&d)?));
            decisions.insert(d.id);
        }
    }
    for id in store.isolated_names("approvals")? {
        if let Some(a) = store.read_isolated::<ApprovalRecord>(&crate::owner::approval_path(&id))?
            && decisions.contains(&a.decision)
        {
            let at = a.at.clone();
            out.push(record("approval", &at, json_of(&a)?));
        }
    }
    for (name, at) in items {
        out.extend(item_record(store, &name, &at)?);
    }
    out.sort_by_key(|v| text_of(v, "at"));
    let text = out.iter().fold(String::new(), |mut text, v| {
        text.push_str(&v.to_string());
        text.push('\n');
        text
    });
    Ok(mask(&text, secrets))
}

fn json_of(value: &impl serde::Serialize) -> Result<Value, DaemonError> {
    serde_json::to_value(value)
        .map_err(|e| DaemonError::Launch(format!("a record does not serialize: {e}")))
}

/// An item's result and output at its last recorded launch time.
fn item_record(store: &Store, name: &str, at: &str) -> Result<Option<Value>, DaemonError> {
    let Some(path) = store.find_item(name) else {
        return Ok(None);
    };
    let item = store.read_item(&path)?;
    let result = item
        .body
        .split_once("## Result")
        .map(|(_, r)| r.trim().to_owned())
        .unwrap_or_default();
    let output = fs::read_to_string(&item.front.out)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| StepOutput::parse(item.front.step, v.clone()).is_ok());
    Ok(Some(record(
        "item",
        at,
        json!({"item": name, "step": item.front.step, "role": item.front.to.as_str(),
               "issue": item.front.issue, "result": result, "output": output}),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_token_format_and_held_secret_is_masked_where_a_word_starts() {
        let cases = [
            ("bot xoxb-1234-abcd done", "bot [masked] done"),
            ("user xoxp-9 app xapp-1-A2", "user [masked] app [masked]"),
            (
                "gh ghp_ABC123 pat github_pat_11A_x oauth gho_z",
                "gh [masked] pat [masked] oauth [masked]",
            ),
            ("linear lin_api_Q1w2", "linear [masked]"),
            ("openai \"sk-proj-abc\"", "openai \"[masked]\""),
            ("aws AKIAABCDEFGHIJKLMNOP.", "aws [masked]."),
            (
                "key -----BEGIN RSA PRIVATE KEY-----\\nMIIE\\n-----END RSA PRIVATE KEY----- end",
                "key [masked] end",
            ),
            (
                "the held value s3cr3t-v4lue here",
                "the held value [masked] here",
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(mask(text, &["s3cr3t-v4lue"]), expected, "{text}");
        }
    }

    #[test]
    fn words_that_only_contain_a_prefix_stay() {
        for text in [
            "task-list",
            "desk-top",
            "AKIA123",
            "AKIAABCDEFGHIJKLMNOPQ",
            "sk-",
        ] {
            assert_eq!(mask(text, &[]), text);
        }
    }

    #[test]
    fn a_scope_is_a_sprint_or_an_issue() {
        assert_eq!(
            Scope::parse("sprint:20261121-0905"),
            Some(Scope::Sprint("20261121-0905".into()))
        );
        assert_eq!(
            Scope::parse("issue:ACME-1"),
            Some(Scope::Issue("ACME-1".into()))
        );
        assert_eq!(Scope::parse("issue:"), None);
        assert_eq!(Scope::parse("all"), None);
    }
}
