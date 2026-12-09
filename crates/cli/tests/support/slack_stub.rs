//! Slack for the integration tests: the Web API answered in memory, keeping what the factory
//! posted so later reads (permalinks, a message's metadata, its blocks) find it, and Socket Mode
//! envelopes as Slack sends them, from a channel or a direct message, read by the channel's own
//! parser into its inbox.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ovenspring_integrations::channel::Place;
use ovenspring_integrations::channel::slack::{Slack, parse_envelope};
use ovenspring_integrations::http::{HttpError, Request, Response, Transport, Unanswered};
use serde_json::{Value, json};

pub const API: &str = "https://slack.test/api";
pub const CHANNEL: &str = "C0123456789";
pub const BOT: &str = "U0BOT00001";
/// Where Slack serves the files it hosts.
pub const FILES: &str = "https://files.slack.com/";

/// One Web API call: the method and its body or query.
#[derive(Debug, Clone)]
pub struct Call {
    pub method: String,
    pub args: Value,
}

#[derive(Default)]
struct State {
    calls: Vec<Call>,
    /// Every message posted, with the `ts` Slack gave it.
    messages: Vec<Value>,
    failing: BTreeSet<String>,
    /// Methods Slack carries out but whose answer never arrives.
    losing: BTreeSet<String>,
    /// The latest `ts` given, in microseconds since the epoch.
    last_ts: u64,
    /// What Slack's file host answers `200` with for each URL: `content-type` and body.
    served: BTreeMap<String, (String, Vec<u8>)>,
}

#[derive(Clone, Default)]
pub struct SlackStub(Arc<Mutex<State>>);

fn query(url: &str) -> Value {
    let pairs = url.split_once('?').map_or("", |(_, q)| q);
    Value::Object(
        pairs
            .split('&')
            .filter_map(|p| p.split_once('='))
            .map(|(k, v)| (k.to_owned(), Value::String(v.to_owned())))
            .collect(),
    )
}

impl Transport for SlackStub {
    fn send(&self, request: &Request) -> Result<Response, HttpError> {
        if request.url.starts_with(FILES) {
            return self.download(request);
        }
        let path = request.url.strip_prefix(API).unwrap_or(&request.url);
        let method = path
            .trim_start_matches('/')
            .split('?')
            .next()
            .unwrap_or_default()
            .to_owned();
        let args = request
            .body
            .clone()
            .or_else(|| {
                request
                    .raw
                    .as_ref()
                    .map(|b| Value::String(String::from_utf8_lossy(b).into_owned()))
            })
            .unwrap_or_else(|| query(&request.url));
        let mut st = self.0.lock().unwrap();
        st.calls.push(Call {
            method: method.clone(),
            args: args.clone(),
        });
        let body = if st.failing.contains(&method) {
            json!({"ok": false, "error": "service_unavailable"})
        } else {
            answer(&mut st, &method, &args)
        };
        if st.losing.contains(&method) {
            return Err(HttpError::transient(
                Unanswered::NoConnection,
                format!("{method}: the answer was lost"),
            ));
        }
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: body.to_string().into(),
        })
    }
}

impl SlackStub {
    /// Slack's file host: what [`SlackStub::serve_file`] set for the URL, or `404`. A body longer
    /// than the request's `limit` fails as the real transport's read does.
    fn download(&self, request: &Request) -> Result<Response, HttpError> {
        let mut st = self.0.lock().unwrap();
        st.calls.push(Call {
            method: request.url.clone(),
            args: Value::Null,
        });
        let Some((content_type, body)) = st.served.get(&request.url).cloned() else {
            return Ok(Response {
                status: 404,
                headers: Vec::new(),
                body: b"file_not_found".to_vec(),
            });
        };
        if request
            .limit
            .is_some_and(|limit| u64::try_from(body.len()).unwrap_or(u64::MAX) > limit)
        {
            return Err(HttpError::transient(
                Unanswered::NoConnection,
                format!("GET {}: the body exceeds the limit", request.url),
            ));
        }
        Ok(Response {
            status: 200,
            headers: vec![("content-type".into(), content_type)],
            body,
        })
    }
}

fn answer(st: &mut State, method: &str, args: &Value) -> Value {
    let named = |st: &State| -> Option<Value> {
        let ts = args.get("ts").or_else(|| args.get("latest"))?.as_str()?;
        st.messages.iter().find(|m| m["ts"] == ts).cloned()
    };
    match method {
        "chat.postMessage" => {
            // Now, to the microsecond, as Slack stamps a message, so a read from a recorded time
            // finds it; and unique in the channel, as Slack's are.
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros();
            st.last_ts = u64::try_from(now).unwrap_or(u64::MAX).max(st.last_ts + 1);
            let ts = format!("{}.{:06}", st.last_ts / 1_000_000, st.last_ts % 1_000_000);
            let mut message = args.clone();
            message["ts"] = json!(ts);
            // Slack names the bot as the author of what the factory posts.
            message["user"] = json!(BOT);
            message["bot_id"] = json!("B0BOT00001");
            st.messages.push(message);
            json!({"ok": true, "channel": args["channel"], "ts": ts})
        }
        "chat.getPermalink" => json!({"ok": true, "permalink": format!(
            "https://acme.slack.test/archives/{}/p{}",
            args["channel"].as_str().unwrap_or(CHANNEL),
            args["message_ts"].as_str().unwrap_or_default().replace('.', "")
        )}),
        "conversations.open" => json!({"ok": true, "channel": {
            "id": direct_message_of(args["users"].as_str().unwrap_or_default())
        }}),
        "conversations.history" if args.get("ts").or_else(|| args.get("latest")).is_none() => {
            history_page(st, args)
        }
        "conversations.history" | "conversations.replies" => {
            let found = named(st).map_or_else(
                || vec![json!({"ts": args.get("ts").cloned().unwrap_or_default()})],
                |m| vec![m],
            );
            json!({"ok": true, "messages": found})
        }
        "auth.test" => json!({"ok": true, "user_id": BOT}),
        "files.getUploadURLExternal" => json!({
            "ok": true,
            "upload_url": "https://files.slack.test/upload/v1/F0FILE0001",
            "file_id": "F0FILE0001"
        }),
        _ => json!({"ok": true}),
    }
}

/// The channel's messages from `oldest` on, newest first, `limit` to a page, the next page named by
/// `next_cursor` as Slack does.
fn history_page(st: &State, args: &Value) -> Value {
    let arg = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default();
    let ts = |m: &Value| {
        m["ts"]
            .as_str()
            .unwrap_or_default()
            .parse::<f64>()
            .unwrap_or(0.0)
    };
    let oldest: f64 = arg("oldest").parse().unwrap_or(0.0);
    let limit: usize = arg("limit").parse().unwrap_or(100);
    let start: usize = arg("cursor").parse().unwrap_or(0);
    let mut messages: Vec<Value> = st
        .messages
        .iter()
        .filter(|m| m["channel"] == arg("channel") && m.get("thread_ts").is_none())
        .filter(|m| ts(m) >= oldest)
        .cloned()
        .collect();
    messages.sort_by(|a, b| ts(b).total_cmp(&ts(a)));
    let end = messages.len().min(start + limit);
    let next = if end < messages.len() {
        end.to_string()
    } else {
        String::new()
    };
    json!({"ok": true, "messages": messages.get(start..end).unwrap_or_default(),
           "response_metadata": {"next_cursor": next}})
}

/// The direct message `conversations.open` opens with `member`: always the same for a member, and
/// another for another member.
pub fn direct_message_of(member: &str) -> String {
    format!("D{}", member.get(1..).unwrap_or_default())
}

/// The Web API methods that write in a conversation, with the argument naming it.
const WRITES: [(&str, &str); 4] = [
    ("chat.postMessage", "channel"),
    ("chat.update", "channel"),
    ("files.completeUploadExternal", "channel_id"),
    ("reactions.add", "channel"),
];

impl SlackStub {
    /// The channel the daemon talks through, as configuration builds it, on this stub.
    pub fn channel(&self) -> Arc<Slack<SlackStub>> {
        self.channel_on(CHANNEL)
    }

    /// As [`SlackStub::channel`], configured for the Slack channel `id`, as after the owner
    /// changes it.
    pub fn channel_on(&self, id: &str) -> Arc<Slack<SlackStub>> {
        Arc::new(Slack::with_api(
            self.clone(),
            API,
            "xoxb-test-0001".into(),
            Place::Channel(id.into()),
        ))
    }

    /// The adapter the daemon talks through when the configuration names the direct message with
    /// `member`, on this stub.
    pub fn direct_message_with(&self, member: &str) -> Arc<Slack<SlackStub>> {
        Arc::new(Slack::with_api(
            self.clone(),
            API,
            "xoxb-test-0001".into(),
            Place::DirectMessage(member.into()),
        ))
    }

    /// Every write (a post or reply, an update, an upload shared, a reaction) by the conversation
    /// it went to, each in the order Slack received it.
    pub fn written(&self) -> BTreeMap<String, Vec<Call>> {
        let mut written: BTreeMap<String, Vec<Call>> = BTreeMap::new();
        for call in self.requests() {
            let Some((_, key)) = WRITES.iter().find(|(method, _)| *method == call.method) else {
                continue;
            };
            let conversation = call.args[key].as_str().unwrap_or_default().to_owned();
            written.entry(conversation).or_default().push(call);
        }
        written
    }

    /// Makes `method` answer as Slack does while it cannot serve it, until `fail(method, false)`.
    pub fn fail(&self, method: &str, failing: bool) {
        let mut st = self.0.lock().unwrap();
        if failing {
            st.failing.insert(method.into());
        } else {
            st.failing.remove(method);
        }
    }

    /// Makes Slack carry out `method` but lose its answer, as when the connection drops after the
    /// request arrived, until `lose_answer(method, false)`.
    pub fn lose_answer(&self, method: &str, losing: bool) {
        let mut st = self.0.lock().unwrap();
        if losing {
            st.losing.insert(method.into());
        } else {
            st.losing.remove(method);
        }
    }

    /// Makes Slack's file host answer `url` with `200`, `content_type` and `body`.
    pub fn serve_file(&self, url: &str, content_type: &str, body: &[u8]) {
        self.0
            .lock()
            .unwrap()
            .served
            .insert(url.into(), (content_type.into(), body.to_vec()));
    }

    /// Every request to Slack's file host, by URL, in the order received.
    pub fn file_requests(&self) -> Vec<String> {
        self.requests()
            .into_iter()
            .map(|c| c.method)
            .filter(|url| url.starts_with(FILES))
            .collect()
    }

    /// Every Web API call, in the order Slack received them.
    pub fn requests(&self) -> Vec<Call> {
        self.0.lock().unwrap().calls.clone()
    }

    pub fn calls(&self, method: &str) -> Vec<Value> {
        self.0
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| c.method == method)
            .map(|c| c.args.clone())
            .collect()
    }

    /// The messages posted, with their `ts`.
    pub fn posted(&self) -> Vec<Value> {
        self.0.lock().unwrap().messages.clone()
    }

    /// The posted message carrying decision `id` in its metadata.
    pub fn message_of(&self, id: &str) -> Value {
        self.posted()
            .into_iter()
            .find(|m| m["metadata"]["event_payload"]["id"] == id)
            .unwrap_or_else(|| panic!("no message for decision {id}"))
    }
}

/// Puts what Socket Mode delivers into the channel's inbox, as its connection does.
pub fn deliver(slack: &Slack<SlackStub>, envelopes: &[Value]) {
    deliver_from(slack, CHANNEL, false, envelopes);
}

/// As [`deliver`], for the adapter on the direct message with `member`.
pub fn deliver_direct(slack: &Slack<SlackStub>, member: &str, envelopes: &[Value]) {
    deliver_from(slack, &direct_message_of(member), true, envelopes);
}

fn deliver_from(slack: &Slack<SlackStub>, conversation: &str, direct: bool, envelopes: &[Value]) {
    let inbox = slack.inbox();
    let mut inbox = inbox.lock().unwrap();
    for e in envelopes {
        inbox.extend(parse_envelope(&e.to_string(), conversation, direct, BOT).events);
    }
}

/// `user` presses the button `action` with `value` on the message `ts`.
pub fn press(action: &str, value: &str, user: &str, ts: &str) -> Value {
    json!({"envelope_id": format!("press-{ts}-{action}-{user}"), "type": "interactive", "payload": {
        "type": "block_actions", "user": {"id": user},
        "channel": {"id": CHANNEL}, "container": {"type": "message", "message_ts": ts},
        "actions": [{"action_id": action, "value": value, "type": "button"}]
    }})
}

/// The button `action` on the posted message `message`, pressed by `user`.
pub fn press_on(message: &Value, action: &str, user: &str) -> Value {
    let value = message["blocks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["type"] == "actions")
        .flat_map(|b| b["elements"].as_array().cloned().unwrap_or_default())
        .find(|e| e["action_id"] == action)
        .unwrap_or_else(|| panic!("no {action} button on {message}"))["value"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut pressed = press(action, &value, user, message["ts"].as_str().unwrap());
    // In the conversation the message is in, a channel's or a direct message's.
    pressed["payload"]["channel"]["id"] = message["channel"].clone();
    pressed
}

/// A message event as Slack delivers it in an envelope.
fn event(kind: &str, message: Value) -> Value {
    event_in(CHANNEL, kind, message)
}

fn event_in(conversation: &str, kind: &str, mut message: Value) -> Value {
    message["type"] = json!(kind);
    message["channel"] = json!(conversation);
    let ts = message["ts"].as_str().unwrap_or_default().to_owned();
    json!({"envelope_id": format!("{kind}-{ts}"), "type": "events_api",
           "payload": {"type": "event_callback", "event": message}})
}

fn said(user: &str, text: &str, ts: &str, thread_ts: Option<&str>) -> Value {
    let mut m = json!({"user": user, "text": text, "ts": ts});
    if let Some(t) = thread_ts {
        m["thread_ts"] = json!(t);
    }
    m
}

/// A message from `user` that mentions the bot first: Slack sends it as `app_mention` and as
/// `message`.
pub fn mention(user: &str, text: &str, ts: &str, thread_ts: Option<&str>) -> Vec<Value> {
    let m = said(user, &format!("<@{BOT}> {text}"), ts, thread_ts);
    vec![event("app_mention", m.clone()), event("message", m)]
}

/// A message from `user` that does not mention the bot.
pub fn message(user: &str, text: &str, ts: &str, thread_ts: Option<&str>) -> Value {
    event("message", said(user, text, ts, thread_ts))
}

/// A message from `member` in the direct message with them, as Slack's `message.im` event
/// delivers it: only as `message`, whether or not it mentions the bot.
pub fn direct_message(member: &str, text: &str, ts: &str, thread_ts: Option<&str>) -> Value {
    let mut said = said(member, text, ts, thread_ts);
    said["channel_type"] = json!("im");
    event_in(&direct_message_of(member), "message", said)
}

/// Where Slack serves the contents of file `id`, its `url_private`.
pub fn file_url(id: &str) -> String {
    format!("{FILES}files-pri/T0TEAM0001-{id}/image.png")
}

/// A PNG of `size` bytes Slack hosts, as a message's `files` lists it.
pub fn png_file(id: &str, size: u64) -> Value {
    json!({"id": id, "name": "image.png", "mimetype": "image/png", "filetype": "png",
           "mode": "hosted", "size": size, "url_private": file_url(id),
           "url_private_download": format!("{}/download", file_url(id))})
}

/// `envelope`'s message event, carrying `files` as Slack lists them.
pub fn with_files(mut envelope: Value, files: &[Value]) -> Value {
    envelope["payload"]["event"]["files"] = json!(files);
    envelope
}
