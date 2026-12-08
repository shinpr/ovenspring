//! Slack as the owner's channel: messages through the Web API with the bot token, and buttons,
//! thread replies and commands through Socket Mode with the app-level token, so the factory
//! needs no public address. In a channel, a command is the bot's mention followed by `!name`;
//! plain text there is never one. In a direct message, where every message is to the bot, `!name`
//! alone is a command and top-level text speaks to the bot as a mention does.
//!
//! Each decision's message carries the decision id in its metadata and in every button, so an
//! answer finds its decision after a restart, and a decision posted twice still counts one answer.
//! A notice the owner may discuss carries its kind and origin in its metadata the same way.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::io::ErrorKind;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

use super::{
    Button, Channel, ChannelError, ChannelEvent, ChannelFile, DecisionKind, DecisionRequest, Image,
    MessageRef, Notice, NoticeKind, NoticeMarker, Origin, Place, Subject, ThreadRoot,
};
use crate::http::{HttpError, Method, Request, Response, Transport, check};

pub const API: &str = "https://slack.com/api";
const METADATA_TYPE: &str = "ovenspring_decision";
const NOTICE_METADATA_TYPE: &str = "ovenspring_notice";
/// How far before a marked notice's record its message is looked for: an assumed bound on how far
/// this computer's clock and Slack's can differ.
const CLOCK_MARGIN_SECONDS: i64 = 3600;
/// The most messages one history page returns, as Slack allows.
const HISTORY_PAGE_LIMIT: &str = "200";
/// Slack's limit for the text of all `markdown` blocks in one message.
const MARKDOWN_MAX: usize = 12_000;
/// The image types every agent CLI the factory launches shows to its model.
const VIEWABLE_IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
/// The largest image every agent CLI the factory launches opens (OpenCode's ceiling, the smallest
/// documented), and so the most one image download reads.
const IMAGE_MAX_BYTES: u64 = 20 * 1024 * 1024;
/// The only host the bot token is sent to for a file, as Slack advises.
const FILE_HOST: &str = "files.slack.com";

/// What Socket Mode delivered, before thread replies are matched to their decisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Raw {
    /// A message that does not mention the bot.
    Message {
        user: String,
        text: String,
        ts: String,
        thread_ts: Option<String>,
        /// Its images the agents can open, in Slack's order.
        files: Vec<ChannelFile>,
    },
    /// The bot's mention followed by `!name`.
    Command {
        name: String,
        args: String,
        user: String,
        ts: String,
        thread_ts: Option<String>,
    },
    /// Any other message that mentions the bot, without the mention it starts with.
    Mention {
        user: String,
        text: String,
        ts: String,
        thread_ts: Option<String>,
        /// Its images the agents can open, in Slack's order.
        files: Vec<ChannelFile>,
    },
    Action {
        action: String,
        value: String,
        user: String,
        /// The message the button is on.
        ts: Option<String>,
    },
}

/// One Socket Mode envelope: the id to acknowledge, and what it carried for this channel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Envelope {
    pub ack: Option<String>,
    pub disconnect: bool,
    pub events: Vec<Raw>,
}

/// Reads one Socket Mode frame. Messages from bots (the factory's own included), edits, and
/// anything outside the conversation `conversation` are dropped here. `bot_user` is the bot's
/// Slack user id. In a channel (`direct` false), Slack sends a message that mentions the bot both
/// as `app_mention` and as `message`, and only the `app_mention` is kept. In a direct message
/// (`direct` true) Slack sends only `message`, read by the direct message's rule.
pub fn parse_envelope(text: &str, conversation: &str, direct: bool, bot_user: &str) -> Envelope {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Envelope::default();
    };
    let mut out = Envelope {
        ack: v
            .get("envelope_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
        disconnect: v.get("type").and_then(Value::as_str) == Some("disconnect"),
        events: Vec::new(),
    };
    let payload = v.get("payload").cloned().unwrap_or(Value::Null);
    let conversation = Conversation {
        id: conversation,
        direct,
    };
    match v.get("type").and_then(Value::as_str) {
        Some("events_api") => {
            out.events
                .extend(message_event(payload.get("event"), &conversation, bot_user));
        }
        Some("interactive") => out.events.extend(block_actions(&payload, conversation.id)),
        _ => {}
    }
    out
}

/// The Slack conversation the factory reads, and whether it is a direct message, whose messages
/// are read by the direct message's rule.
#[derive(Debug, Clone, Copy)]
pub struct Conversation<'a> {
    /// A channel's `C…` or a direct message's `D…`.
    pub id: &'a str,
    pub direct: bool,
}

fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// Who sent a message, where it is, and the images it carries.
struct Sent {
    user: String,
    ts: String,
    thread_ts: Option<String>,
    files: Vec<ChannelFile>,
}

fn message_event(
    event: Option<&Value>,
    conversation: &Conversation<'_>,
    bot_user: &str,
) -> Option<Raw> {
    let e = event?;
    let kind = str_at(e, "type")?;
    // A reply also sent to the channel, or with a file, is the owner's message like any other;
    // edits, deletions and the rest are not.
    let reply_kind =
        str_at(e, "subtype").is_none_or(|t| matches!(t, "thread_broadcast" | "file_share"));
    if !matches!(kind, "message" | "app_mention")
        || !reply_kind
        || e.get("bot_id").is_some()
        || str_at(e, "channel")? != conversation.id
    {
        return None;
    }
    let sent = Sent {
        user: str_at(e, "user")?.to_owned(),
        ts: str_at(e, "ts")?.to_owned(),
        thread_ts: str_at(e, "thread_ts").map(str::to_owned),
        files: viewable_images(e),
    };
    let text = str_at(e, "text").unwrap_or_default();
    if conversation.direct {
        return Some(direct_message_event(sent, text, bot_user));
    }
    if kind == "message" {
        return (!mentions(text, bot_user)).then(|| Raw::Message {
            user: sent.user,
            text: text.to_owned(),
            ts: sent.ts,
            thread_ts: sent.thread_ts,
            files: sent.files,
        });
    }
    Some(mention_event(sent, text, bot_user))
}

/// The files of a message the agents can open and the bot token may fetch: Slack-hosted PNG,
/// JPEG, GIF or WebP images no larger than [`IMAGE_MAX_BYTES`], served from [`FILE_HOST`] over
/// `https`, by their `url_private`.
fn viewable_images(event: &Value) -> Vec<ChannelFile> {
    event
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|f| {
            str_at(f, "mode") != Some("external")
                && str_at(f, "mimetype").is_some_and(|t| VIEWABLE_IMAGE_TYPES.contains(&t))
                && f.get("size")
                    .and_then(Value::as_u64)
                    .is_some_and(|size| size <= IMAGE_MAX_BYTES)
        })
        .filter_map(|f| {
            let url = str_at(f, "url_private").filter(|url| on_file_host(url))?;
            Some(ChannelFile {
                id: str_at(f, "id")?.to_owned(),
                url: url.to_owned(),
            })
        })
        .collect()
}

/// Whether `url` is `https` and its authority is exactly [`FILE_HOST`]: no other host, port or
/// user part.
fn on_file_host(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        == Some(FILE_HOST)
}

/// The type of a viewable image, from the signature its bytes start with.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

/// A message in the direct message. One that starts with `!name` is a command, whatever it says
/// after it; one that mentions the bot is read as a mention in a channel is, so an explicit
/// mention means the same in every thread; other top-level text speaks to the bot as a mention
/// does; and a plain reply in a thread is routed by its thread, as a reply in a channel is.
fn direct_message_event(sent: Sent, text: &str, bot_user: &str) -> Raw {
    if let Some(command) = text.trim_start().strip_prefix('!') {
        return command_event(command, sent);
    }
    if mentions(text, bot_user) {
        return mention_event(sent, text, bot_user);
    }
    let Sent {
        user,
        ts,
        thread_ts,
        files,
    } = sent;
    match thread_ts {
        None => Raw::Mention {
            user,
            text: text.to_owned(),
            ts,
            thread_ts: None,
            files,
        },
        Some(_) => Raw::Message {
            user,
            text: text.to_owned(),
            ts,
            thread_ts,
            files,
        },
    }
}

/// A message that mentions the bot: a command when the mention leads into `!name`, otherwise
/// what it says to the bot.
fn mention_event(sent: Sent, text: &str, bot_user: &str) -> Raw {
    let said = match after_leading_mention(text, bot_user) {
        None => text,
        Some(rest) => match rest.strip_prefix('!') {
            Some(command) => return command_event(command, sent),
            None => rest,
        },
    };
    Raw::Mention {
        user: sent.user,
        text: said.to_owned(),
        ts: sent.ts,
        thread_ts: sent.thread_ts,
        files: sent.files,
    }
}

/// `command` is the text after the `!`: its name, then its arguments.
fn command_event(command: &str, sent: Sent) -> Raw {
    let (name, args) = command
        .split_once(char::is_whitespace)
        .unwrap_or((command, ""));
    Raw::Command {
        name: name.to_ascii_lowercase(),
        args: args.trim().to_owned(),
        user: sent.user,
        ts: sent.ts,
        thread_ts: sent.thread_ts,
    }
}

/// Whether `text` mentions `user`, written by Slack as `<@U…>` or `<@U…|name>`.
fn mentions(text: &str, user: &str) -> bool {
    text.match_indices("<@")
        .any(|(i, _)| mention_end(&text[i..], user).is_some())
}

/// The length of `user`'s mention at the start of `text`, if it starts with one.
fn mention_end(text: &str, user: &str) -> Option<usize> {
    let rest = text.strip_prefix("<@")?.strip_prefix(user)?;
    let close = match rest.chars().next()? {
        '>' => 0,
        '|' => rest.find('>')?,
        _ => return None,
    };
    Some(2 + user.len() + close + 1)
}

/// The text after the mention of `user` it starts with, trimmed.
fn after_leading_mention<'a>(text: &'a str, user: &str) -> Option<&'a str> {
    let text = text.trim_start();
    let end = mention_end(text, user)?;
    text.get(end..).map(str::trim)
}

fn block_actions(payload: &Value, conversation: &str) -> Vec<Raw> {
    if str_at(payload, "type") != Some("block_actions")
        || payload.pointer("/channel/id").and_then(Value::as_str) != Some(conversation)
    {
        return Vec::new();
    }
    let user = payload
        .pointer("/user/id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let ts = payload
        .pointer("/container/message_ts")
        .and_then(Value::as_str)
        .map(str::to_owned);
    payload
        .get("actions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Raw::Action {
                action: str_at(a, "action_id")?.to_owned(),
                value: str_at(a, "value")?.to_owned(),
                user: user.to_owned(),
                ts: ts.clone(),
            })
        })
        .collect()
}

/// The lead's Markdown in a block Slack draws as Markdown: headings, bold, lists and tables.
fn markdown(text: &str) -> Value {
    json!({"type": "markdown", "text": text})
}

/// Splits text into pieces Slack accepts in one message, at line breaks where it can.
fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        if current.chars().count() + line.chars().count() + 1 > MARKDOWN_MAX && !current.is_empty()
        {
            out.push(std::mem::take(&mut current));
        }
        let mut rest = line;
        while rest.chars().count() > MARKDOWN_MAX {
            let cut = rest
                .char_indices()
                .nth(MARKDOWN_MAX)
                .map_or(rest.len(), |(i, _)| i);
            out.push(rest[..cut].to_owned());
            rest = &rest[cut..];
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(rest);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn button(label: &str, action: &str, value: &str, primary: bool) -> Value {
    let mut b = json!({"type": "button", "text": {"type": "plain_text", "text": label}, "action_id": action, "value": value});
    if primary && let Some(obj) = b.as_object_mut() {
        obj.insert("style".into(), json!("primary"));
    }
    b
}

/// The id of Preview, which starts the issue's app; it answers no decision, so it carries the
/// issue.
const PREVIEW: &str = "preview";

fn decision_button(label: &str, b: Button, d: &DecisionRequest, primary: bool) -> Value {
    button(label, b.id(), &d.id, primary)
}

fn preview_button(issue: &str) -> Value {
    button("Preview", PREVIEW, issue, false)
}

/// What a decision's button says on its message.
fn label(kind: DecisionKind, b: Button) -> &'static str {
    match b {
        Button::Approve => match kind {
            DecisionKind::Merge => "Approve merge",
            // Close, not Approve: the owner has read the result and has nothing more to say, and
            // closing lets the review's agreement and knowledge changes merge.
            DecisionKind::Review => "Close sprint",
            DecisionKind::Sprint
            | DecisionKind::Spec
            | DecisionKind::Design
            | DecisionKind::Prototype
            | DecisionKind::Prd
            | DecisionKind::Recovery
            | DecisionKind::Stopped => "Approve",
        },
        Button::Hold => "Hold",
        Button::Resolved => "Resolved",
        // What an issue waits on the owner for, they may answer by ending the issue instead.
        Button::Cancel => "Cancel issue",
    }
}

/// The blocks of a decision's message: the title, the content's first piece, and the
/// buttons its kind takes. A question is answered by replying in its thread.
pub fn decision_blocks(d: &DecisionRequest) -> Value {
    let mut blocks = vec![
        json!({"type": "section", "text": {"type": "mrkdwn", "text": format!("*{}*", d.title)}}),
    ];
    blocks.extend(pieces(&d.text).first().map(|t| markdown(t)));
    let mut buttons: Vec<Value> = super::buttons(d.kind, d.issue.is_some())
        .into_iter()
        .enumerate()
        // The first button is the expected answer, unless it only ends the issue.
        .map(|(i, b)| decision_button(label(d.kind, b), b, d, i == 0 && b != Button::Cancel))
        .collect();
    if d.kind == DecisionKind::Merge && d.preview {
        buttons.push(preview_button(d.issue.as_deref().unwrap_or_default()));
    }
    let reply = match d.kind {
        DecisionKind::Spec => "Reply in this thread to answer.",
        // A merge request is answered with its buttons only.
        DecisionKind::Merge => "Hold keeps it unmerged until the sprint review.",
        DecisionKind::Sprint
        | DecisionKind::Prototype
        | DecisionKind::Design
        | DecisionKind::Prd
        | DecisionKind::Review
        | DecisionKind::Recovery
        | DecisionKind::Stopped => "Or reply in this thread.",
    };
    if !buttons.is_empty() {
        blocks.push(json!({"type": "actions", "elements": buttons}));
    }
    blocks.push(json!({"type": "context", "elements": [{"type": "mrkdwn", "text": reply}]}));
    Value::Array(blocks)
}

/// The blocks of a notice: its text's first piece, and Preview on a pull request ready for the
/// owner to merge when the product can be started.
pub fn notice_blocks(n: &Notice) -> Value {
    let mut blocks: Vec<Value> = pieces(&n.text)
        .first()
        .map(|t| markdown(t))
        .into_iter()
        .collect();
    if let (NoticeKind::ReadyToMerge, Some(issue), true) = (n.kind, &n.issue, n.preview) {
        blocks.push(json!({"type": "actions", "elements": [preview_button(issue)]}));
    }
    Value::Array(blocks)
}

/// The name the manifest gives the app and its bot, until the owner renames it in Slack.
pub const APP_NAME: &str = "Oven Spring";

/// The manifest an owner creates the Slack app from to talk in a channel: Socket Mode, buttons,
/// and the bot scopes and events a channel uses.
pub fn channel_manifest() -> Value {
    json!({
        "display_information": { "name": APP_NAME },
        "features": { "bot_user": { "display_name": APP_NAME, "always_online": true } },
        "oauth_config": { "scopes": { "bot": [
            "app_mentions:read", "channels:history", "groups:history",
            "chat:write", "files:write", "users:read", "reactions:write", "files:read"
        ] } },
        "settings": {
            "event_subscriptions": { "bot_events": ["app_mention", "message.channels", "message.groups"] },
            "interactivity": { "is_enabled": true },
            "socket_mode_enabled": true,
            "org_deploy_enabled": false,
            "token_rotation_enabled": false
        }
    })
}

/// The manifest an owner creates the Slack app from to talk in a direct message with it: the
/// channel's settings, with only the scopes and the event a direct message needs, and the app's
/// Messages tab open for the owner to write in.
pub fn direct_message_manifest() -> Value {
    json!({
        "display_information": { "name": APP_NAME },
        "features": {
            "bot_user": { "display_name": APP_NAME, "always_online": true },
            "app_home": {
                "home_tab_enabled": false,
                "messages_tab_enabled": true,
                "messages_tab_read_only_enabled": false
            }
        },
        "oauth_config": { "scopes": { "bot": [
            "chat:write", "files:read", "files:write", "im:history", "im:write", "reactions:write",
            "users:read"
        ] } },
        "settings": {
            "event_subscriptions": { "bot_events": ["message.im"] },
            "interactivity": { "is_enabled": true },
            "socket_mode_enabled": true,
            "org_deploy_enabled": false,
            "token_rotation_enabled": false
        }
    })
}

/// The bot scopes a manifest asks for.
fn bot_scopes(manifest: &Value) -> Vec<String> {
    manifest
        .pointer("/oauth_config/scopes/bot")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Why the direct message's check refuses a token that cannot message the owner directly.
const CANNOT_MESSAGE_DIRECTLY: &str = "The app cannot message you directly. Paste the manifest for a direct message into the app and reinstall it.";
/// Why it refuses a token still holding a channel scope: Slack keeps a removed scope on a token
/// until the app is removed.
const STILL_HAS_CHANNEL_SCOPES: &str = "This token still has the app's channel permissions. Slack keeps them until the app is removed: remove the app from your workspace, install it again and enter the new bot token.";

/// Why [`Slack::check_setup`] refused, with the value it refused, so a form can show the reason
/// at the field that holds that value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlackRefusal {
    pub part: SlackPart,
    pub why: String,
}

/// The value a Slack check refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlackPart {
    BotToken,
    AppToken,
    Channel,
    Member,
    /// The app cannot open or write the direct message with the member.
    DirectMessage,
    /// The bot token still holds channel scopes the direct message does not ask for.
    ChannelScopes,
}

/// The factory's side of Slack.
pub struct Slack<T> {
    transport: T,
    api: String,
    bot_token: String,
    /// Where it talks; it reads and writes nowhere else.
    place: Place,
    /// The direct message's Slack conversation, once Slack opened it. Shared with the Socket Mode
    /// connection, which may open it first.
    conversation: Arc<OnceLock<String>>,
    inbox: Arc<Mutex<VecDeque<Raw>>>,
    /// Message ts → what its message tells about replies in its thread.
    threads: Mutex<BTreeMap<String, Root>>,
    /// The bot's own user id, once read: what tells this bot's messages from another's.
    bot_user: Mutex<Option<String>>,
    /// Set when this channel is dropped, so its Socket Mode connection closes.
    stop: Arc<AtomicBool>,
    /// The Slack `ts` of the latest message received, or where to read from after a restart:
    /// what arrived after it while no connection was open is read when one opens.
    seen: Arc<Mutex<Option<String>>>,
    /// Why Socket Mode has kept failing to connect, while it has.
    trouble: Arc<Mutex<Option<String>>>,
    /// The bot's name as Slack shows it to people, once read.
    mention: Mutex<Option<String>>,
}

impl<T> Drop for Slack<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl<T: Transport> Slack<T> {
    pub fn new(transport: T, bot_token: String, place: Place) -> Slack<T> {
        Slack::with_api(transport, API, bot_token, place)
    }

    pub fn with_api(transport: T, api: &str, bot_token: String, place: Place) -> Slack<T> {
        Slack {
            transport,
            api: api.trim_end_matches('/').to_owned(),
            bot_token,
            place,
            conversation: Arc::new(OnceLock::new()),
            inbox: Arc::new(Mutex::new(VecDeque::new())),
            threads: Mutex::new(BTreeMap::new()),
            bot_user: Mutex::new(None),
            stop: Arc::new(AtomicBool::new(false)),
            seen: Arc::new(Mutex::new(None)),
            trouble: Arc::new(Mutex::new(None)),
            mention: Mutex::new(None),
        }
    }

    /// The bot's name as people in the workspace see it, which they type to mention it.
    fn bot_name(&self) -> Result<String, ChannelError> {
        let id = self.bot_user()?;
        let user = self.call("users.info", &[("user", &id)], None)?;
        [
            "/user/profile/display_name",
            "/user/real_name",
            "/user/name",
        ]
        .iter()
        .find_map(|p| {
            user.pointer(p)
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
        })
        .map(str::to_owned)
        .ok_or_else(|| ChannelError(format!("users.info: no name for {id}")))
    }

    /// Where to read what the channel received before this client connected, as a Unix time in
    /// microseconds, Slack's own precision: the first connection reads the messages and replies
    /// after it.
    pub fn catch_up_from(&self, unix_microseconds: i64) {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(|| {
                format!(
                    "{}.{:06}",
                    unix_microseconds.div_euclid(1_000_000),
                    unix_microseconds.rem_euclid(1_000_000)
                )
            });
    }

    /// Setup's check, by place. In a channel: the bot token works, the bot can read the channel,
    /// the owner is a member of the workspace, and the app-level token opens Socket Mode. In a
    /// direct message: the bot token holds exactly the direct message's scopes, the owner is a
    /// member, the app can open the direct message with them, and the app-level token opens Socket
    /// Mode. Answers what it found, or why it failed, in one sentence each for the owner.
    pub fn check_setup(&self, app_token: &str, owner: &str) -> Result<String, SlackRefusal> {
        let bot_token_refused = |e: ChannelError| SlackRefusal {
            part: SlackPart::BotToken,
            why: format!("Slack refused the bot token ({}).", e.0),
        };
        match &self.place {
            Place::Channel(channel) => {
                self.call("auth.test", &[], Some(json!({})))
                    .map_err(bot_token_refused)?;
                self.call(
                    "conversations.history",
                    &[("channel", channel), ("limit", "1")],
                    None,
                )
                .map_err(|e| SlackRefusal {
                    part: SlackPart::Channel,
                    why: if e.0.ends_with("not_in_channel") {
                        format!("The app is not in channel {channel}; invite it there.")
                    } else {
                        format!("The bot cannot read channel {channel} ({}).", e.0)
                    },
                })?;
                let name = self.member_name(owner)?;
                self.check_app_token(app_token)?;
                Ok(format!("Connected to channel {channel}, as {name}."))
            }
            Place::DirectMessage(_) => {
                let granted = self.granted_scopes().map_err(bot_token_refused)?;
                check_direct_message_scopes(&granted)?;
                let name = self.member_name(owner)?;
                self.conversation().map_err(|_| SlackRefusal {
                    part: SlackPart::DirectMessage,
                    why: CANNOT_MESSAGE_DIRECTLY.into(),
                })?;
                self.check_app_token(app_token)?;
                let bot = self.bot_name().map_err(bot_token_refused)?;
                Ok(format!(
                    "Connected as {bot}. It talks with {name} in a direct message."
                ))
            }
        }
    }

    /// The scopes the bot token holds, from `auth.test`'s `x-oauth-scopes` header; none when it
    /// sends no header, since then no scope can be shown to be held. Notes the bot's own id.
    fn granted_scopes(&self) -> Result<Vec<String>, ChannelError> {
        let response = self.send_api("auth.test", &[], Some(json!({})))?;
        let me = ok_answer("auth.test", &response.body)?;
        if let Some(id) = str_at(&me, "user_id") {
            *self.bot_user.lock().unwrap_or_else(PoisonError::into_inner) = Some(id.to_owned());
        }
        Ok(response
            .header("x-oauth-scopes")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|scope| !scope.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// The owner's name as Slack gives it, or why Slack has no such member.
    fn member_name(&self, owner: &str) -> Result<String, SlackRefusal> {
        let user = self
            .call("users.info", &[("user", owner)], None)
            .map_err(|e| SlackRefusal {
                part: SlackPart::Member,
                why: format!("Slack has no member {owner} ({}).", e.0),
            })?;
        Ok(["/user/real_name", "/user/name"]
            .iter()
            .find_map(|p| {
                user.pointer(p)
                    .and_then(Value::as_str)
                    .filter(|n| !n.is_empty())
            })
            .unwrap_or(owner)
            .to_owned())
    }

    /// Whether the app-level token opens Socket Mode.
    fn check_app_token(&self, app_token: &str) -> Result<(), SlackRefusal> {
        let request = Request {
            method: Method::Post,
            url: format!("{}/apps.connections.open", self.api),
            headers: vec![("authorization".into(), format!("Bearer {app_token}"))],
            body: Some(json!({})),
            raw: None,
            limit: None,
        };
        let app_token_refused = |why: String| SlackRefusal {
            part: SlackPart::AppToken,
            why,
        };
        let opened = self
            .transport
            .send(&request)
            .and_then(|r| check(&request, r))
            .map_err(|e| e.to_string())
            .and_then(|r| serde_json::from_slice::<Value>(&r.body).map_err(|e| e.to_string()))
            .map_err(app_token_refused)?;
        if opened.get("ok").and_then(Value::as_bool) != Some(true) {
            let why = str_at(&opened, "error").unwrap_or("unexpected answer");
            return Err(app_token_refused(format!(
                "Slack refused the app-level token ({why})."
            )));
        }
        Ok(())
    }

    /// The Slack conversation this channel talks in, opening the direct message with its member
    /// the first time it is needed.
    fn conversation(&self) -> Result<String, ChannelError> {
        let member = match &self.place {
            Place::Channel(id) => return Ok(id.clone()),
            Place::DirectMessage(member) => member,
        };
        if let Some(id) = self.conversation.get() {
            return Ok(id.clone());
        }
        let id = open_direct_message(&self.transport, &self.api, &self.bot_token, member)
            .map_err(|e| ChannelError(format!("Slack {e}")))?;
        Ok(self.conversation.get_or_init(|| id).clone())
    }

    /// Refuses a write to a message in another place: the factory no longer talks there.
    fn in_place(&self, m: &MessageRef) -> Result<(), ChannelError> {
        if m.place == self.place {
            Ok(())
        } else {
            Err(ChannelError(format!(
                "the message {} in {} is in a place the factory no longer talks in",
                m.ts, m.channel
            )))
        }
    }

    /// Keeps a Socket Mode connection open on its own thread until this channel is dropped,
    /// acknowledging each envelope at once and putting what it carried in the inbox
    /// [`Channel::events`] reads. A dropped connection is opened again, waiting longer after each
    /// failure up to a minute.
    pub fn listen(
        &self,
        transport: Arc<dyn Transport>,
        app_token: String,
    ) -> std::thread::JoinHandle<()> {
        let tokens = SocketTokens {
            app: app_token,
            bot: self.bot_token.clone(),
        };
        let socket = Socket {
            place: self.place.clone(),
            conversation: Arc::clone(&self.conversation),
            inbox: Arc::clone(&self.inbox),
            stop: Arc::clone(&self.stop),
            seen: Arc::clone(&self.seen),
            trouble: Arc::clone(&self.trouble),
        };
        std::thread::spawn(move || {
            let mut wait = 1;
            let mut failures = 0;
            while !socket.stop.load(Ordering::Relaxed) {
                match run_socket(transport.as_ref(), &tokens, &socket) {
                    Ok(()) => {
                        wait = 1;
                        failures = 0;
                    }
                    Err(e) => {
                        eprintln!("ovenspring: Slack connection: {e}");
                        wait = (wait * 2).min(60);
                        failures += 1;
                        // A dropped connection that opens again is no trouble; one that keeps
                        // failing is the owner's to see.
                        if failures >= 3 {
                            *socket
                                .trouble
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner) = Some(e);
                        }
                    }
                }
                for _ in 0..wait {
                    if socket.stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        })
    }

    /// Where Socket Mode puts what it receives; [`Channel::events`] takes it from here.
    pub fn inbox(&self) -> Arc<Mutex<VecDeque<Raw>>> {
        Arc::clone(&self.inbox)
    }

    /// Slack's answer to a Web API call, whether or not it is `ok`.
    fn answer(
        &self,
        method: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<Value, ChannelError> {
        let response = self.send_api(method, query, body)?;
        serde_json::from_slice(&response.body)
            .map_err(|e| ChannelError(format!("Slack {method}: {e}")))
    }

    /// Slack's HTTP response to a Web API call, its headers included.
    fn send_api(
        &self,
        method: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<Response, ChannelError> {
        let mut url = format!("{}/{method}", self.api);
        if !query.is_empty() {
            let q: Vec<String> = query
                .iter()
                .map(|(k, v)| format!("{k}={}", encode(v)))
                .collect();
            url.push('?');
            url.push_str(&q.join("&"));
        }
        let request = Request {
            method: if body.is_some() {
                Method::Post
            } else {
                Method::Get
            },
            url,
            headers: vec![("authorization".into(), format!("Bearer {}", self.bot_token))],
            body,
            raw: None,
            limit: None,
        };
        self.transport
            .send(&request)
            .and_then(|r| check(&request, r))
            .map_err(|e| ChannelError(format!("Slack {method}: {e}")))
    }

    fn call(
        &self,
        method: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<Value, ChannelError> {
        let value = self.answer(method, query, body)?;
        ok_value(method, value)
    }

    /// Sends one file's bytes to the upload address Slack hands out for it; its file ID, not yet
    /// shared anywhere.
    fn upload(&self, name: &str, content: &str) -> Result<String, ChannelError> {
        let length = content.len().to_string();
        let upload = self.call(
            "files.getUploadURLExternal",
            &[("filename", name), ("length", &length)],
            None,
        )?;
        let (Some(url), Some(file)) = (
            upload.get("upload_url").and_then(Value::as_str),
            upload.get("file_id").and_then(Value::as_str),
        ) else {
            return Err(ChannelError(
                "Slack files.getUploadURLExternal: no upload address in its answer".into(),
            ));
        };
        let request = Request {
            method: Method::Post,
            url: url.to_owned(),
            headers: Vec::new(),
            body: None,
            raw: Some(content.as_bytes().to_vec()),
            limit: None,
        };
        self.transport
            .send(&request)
            .and_then(|r| check(&request, r))
            .map_err(|e| ChannelError(format!("Slack file upload: {e}")))?;
        Ok(file.to_owned())
    }

    fn post(&self, body: &Value) -> Result<MessageRef, ChannelError> {
        // A preview for every pull request link would bury the line that says what to do.
        let mut body = body.clone();
        if let Some(fields) = body.as_object_mut() {
            fields.insert("unfurl_links".into(), json!(false));
            fields.insert("unfurl_media".into(), json!(false));
        }
        let v = self.call("chat.postMessage", &[], Some(body))?;
        let ts = str_at(&v, "ts").unwrap_or_default().to_owned();
        let mut m = self.at(ts)?;
        m.permalink = self
            .call(
                "chat.getPermalink",
                &[("channel", &m.channel), ("message_ts", &m.ts)],
                None,
            )
            .ok()
            .and_then(|p| str_at(&p, "permalink").map(str::to_owned));
        Ok(m)
    }

    /// Text longer than one message holds: its first piece is in the message, the rest follows
    /// in its thread.
    fn reply_rest(&self, m: &MessageRef, text: &str) -> Result<(), ChannelError> {
        self.post_replies(m, pieces(text).into_iter().skip(1))
            .map(drop)
    }

    /// Posts each piece as a reply in the thread; the first reply's reference.
    fn post_replies(
        &self,
        thread: &MessageRef,
        pieces: impl Iterator<Item = String>,
    ) -> Result<Option<MessageRef>, ChannelError> {
        let mut first = None;
        for piece in pieces {
            let m = self.post(&json!({
                "channel": thread.channel, "thread_ts": thread.ts,
                "text": piece, "blocks": [markdown(&piece)],
            }))?;
            first.get_or_insert(m);
        }
        Ok(first)
    }

    fn remember(&self, ts: &str, root: Root) {
        self.threads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(ts.to_owned(), root);
    }

    /// What a thread's root tells about the replies in it, read from Slack once per thread.
    /// `Err` when Slack could not be asked now; a root Slack no longer has tells nothing.
    fn root_of(&self, ts: &str) -> Result<Root, ChannelError> {
        if let Some(known) = self
            .threads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(ts)
        {
            return Ok(known.clone());
        }
        let conversation = self.conversation()?;
        let v = self.answer(
            "conversations.replies",
            &[
                ("channel", &conversation),
                ("ts", ts),
                ("limit", "1"),
                ("include_all_metadata", "true"),
            ],
            None,
        )?;
        let root = match v
            .get("messages")
            .and_then(Value::as_array)
            .and_then(|m| m.first())
        {
            Some(m) => Root {
                decision: metadata_id(m, METADATA_TYPE).map(str::to_owned),
                posted: self.posted_by_this_bot(m)?,
            },
            None => Root::default(),
        };
        self.remember(ts, root.clone());
        Ok(root)
    }

    /// The message as a thread root, when this bot posted it: another bot's message, or a
    /// person's, is no factory message to discuss. Only a bot's message needs the bot's own id.
    fn posted_by_this_bot(&self, message: &Value) -> Result<Option<ThreadRoot>, ChannelError> {
        if message.get("bot_id").is_none() || str_at(message, "user") != Some(&self.bot_user()?) {
            return Ok(None);
        }
        Ok(Some(ThreadRoot {
            text: str_at(message, "text").unwrap_or_default().to_owned(),
            notice: notice_origin(message),
        }))
    }

    /// The bot's own user id, read from Slack once.
    fn bot_user(&self) -> Result<String, ChannelError> {
        let mut known = self.bot_user.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(id) = known.as_ref() {
            return Ok(id.clone());
        }
        let me = self.call("auth.test", &[], Some(json!({})))?;
        let id = str_at(&me, "user_id")
            .ok_or_else(|| ChannelError("auth.test: no user_id".into()))?
            .to_owned();
        *known = Some(id.clone());
        Ok(id)
    }

    /// The channel's message carrying `marker`, searched from shortly before its record on, every
    /// history page read: Slack may answer a short page that still has a next one.
    fn marked_message(&self, marker: &NoticeMarker) -> Result<Option<MessageRef>, ChannelError> {
        let conversation = self.conversation()?;
        let oldest = format!("{}.000000", marker.recorded - CLOCK_MARGIN_SECONDS);
        let mut cursor: Option<String> = None;
        loop {
            let mut query = vec![
                ("channel", conversation.as_str()),
                ("oldest", oldest.as_str()),
                ("limit", HISTORY_PAGE_LIMIT),
                ("include_all_metadata", "true"),
            ];
            if let Some(c) = cursor.as_deref() {
                query.push(("cursor", c));
            }
            let page = self.call("conversations.history", &query, None)?;
            let found = page
                .get("messages")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|m| metadata_id(m, NOTICE_METADATA_TYPE) == Some(marker.id.as_str()))
                .and_then(|m| str_at(m, "ts"));
            if let Some(ts) = found {
                return self.at(ts.to_owned()).map(Some);
            }
            cursor = page
                .pointer("/response_metadata/next_cursor")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(str::to_owned);
            if cursor.is_none() {
                return Ok(None);
            }
        }
    }

    /// The message `ts` in this channel's conversation.
    fn at(&self, ts: String) -> Result<MessageRef, ChannelError> {
        Ok(self.message_in(self.conversation()?, ts))
    }

    fn message_in(&self, conversation: String, ts: String) -> MessageRef {
        MessageRef {
            channel: conversation,
            ts,
            permalink: None,
            place: self.place.clone(),
        }
    }

    /// What one received message or press means to the daemon. `Err` gives the message back when
    /// its thread could not be looked up, to be read again on the next call.
    fn event_of(&self, raw: Raw) -> Result<Option<ChannelEvent>, Raw> {
        let conversation = match self.conversation() {
            Ok(conversation) => conversation,
            Err(e) => {
                eprintln!("ovenspring: {e}; the message is read again later");
                return Err(raw);
            }
        };
        let at = |ts: String| self.message_in(conversation.clone(), ts);
        Ok(match raw {
            Raw::Action {
                action,
                value,
                user,
                ts,
            } => match ts.filter(|_| action == PREVIEW) {
                Some(ts) => Some(ChannelEvent::Preview {
                    issue: value,
                    user,
                    at: at(ts),
                }),
                // Only the factory's own buttons reach it.
                None => Button::of(&action).map(|button| ChannelEvent::Action {
                    decision: value,
                    button,
                    user,
                }),
            },
            Raw::Command {
                name,
                args,
                user,
                ts,
                thread_ts,
            } => Some(ChannelEvent::Command {
                name,
                args,
                user,
                at: Some(at(thread_ts.unwrap_or(ts))),
            }),
            Raw::Mention {
                user,
                text,
                ts,
                thread_ts: None,
                files,
            } => Some(ChannelEvent::Said {
                text,
                user,
                thread: at(ts.clone()),
                ts,
                mentioned: true,
                root: None,
                files,
            }),
            Raw::Message {
                thread_ts: None, ..
            } => None,
            Raw::Message {
                ref user,
                ref text,
                ref ts,
                thread_ts: Some(ref parent),
                ref files,
            }
            | Raw::Mention {
                ref user,
                ref text,
                ref ts,
                thread_ts: Some(ref parent),
                ref files,
            } => match self.root_of(parent) {
                Ok(Root {
                    decision: Some(decision),
                    ..
                }) => Some(ChannelEvent::Reply {
                    decision,
                    text: text.clone(),
                    user: user.clone(),
                    thread: at(parent.clone()),
                    ts: ts.clone(),
                    files: files.clone(),
                }),
                Ok(Root {
                    decision: None,
                    posted,
                }) => Some(ChannelEvent::Said {
                    text: text.clone(),
                    user: user.clone(),
                    thread: at(parent.clone()),
                    ts: ts.clone(),
                    mentioned: matches!(raw, Raw::Mention { .. }),
                    root: posted,
                    files: files.clone(),
                }),
                Err(e) => {
                    eprintln!("ovenspring: {e}; the message is read again later");
                    return Err(raw);
                }
            },
        })
    }
}

/// What a thread's root tells about the replies in it.
#[derive(Debug, Clone, Default)]
struct Root {
    /// The decision it asks, from its metadata: replies answer it.
    decision: Option<String>,
    /// The root itself, when this bot posted it.
    posted: Option<ThreadRoot>,
}

/// A notice's metadata: its marker's id, and its kind and origin when the owner may discuss it.
fn notice_metadata(n: &Notice) -> Option<Value> {
    let mut payload = serde_json::Map::new();
    if let Some(marker) = &n.marker {
        payload.insert("id".into(), json!(marker.id));
    }
    if let Some(origin) = &n.origin {
        payload.insert("kind".into(), json!(n.kind));
        payload.insert("factory".into(), json!(origin.factory));
        let (field, value) = match &origin.subject {
            Subject::Issue(key) => ("issue", key),
            Subject::Sprint(id) => ("sprint", id),
        };
        payload.insert(field.into(), json!(value));
    }
    (!payload.is_empty())
        .then(|| json!({"event_type": NOTICE_METADATA_TYPE, "event_payload": payload}))
}

/// The kind and origin a notice's metadata carries; none for a notice posted without an origin.
fn notice_origin(message: &Value) -> Option<(NoticeKind, Origin)> {
    let meta = message.get("metadata")?;
    if str_at(meta, "event_type")? != NOTICE_METADATA_TYPE {
        return None;
    }
    let payload = meta.get("event_payload")?;
    let kind = serde_json::from_value(payload.get("kind")?.clone()).ok()?;
    let subject = match (str_at(payload, "issue"), str_at(payload, "sprint")) {
        (Some(key), None) => Subject::Issue(key.to_owned()),
        (None, Some(id)) => Subject::Sprint(id.to_owned()),
        _ => return None,
    };
    let factory = str_at(payload, "factory")?.to_owned();
    Some((kind, Origin { factory, subject }))
}

/// The id a message's metadata carries when the metadata is of `event_type`.
fn metadata_id<'a>(message: &'a Value, event_type: &str) -> Option<&'a str> {
    let meta = message.get("metadata")?;
    (str_at(meta, "event_type")? == event_type)
        .then(|| meta.pointer("/event_payload/id").and_then(Value::as_str))?
}

/// A Web API answer when it is `ok`; otherwise the error Slack named.
fn ok_value(method: &str, value: Value) -> Result<Value, ChannelError> {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(value)
    } else {
        let error = value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("unknown error");
        Err(ChannelError(format!("Slack {method}: {error}")))
    }
}

/// A Web API answer's body when it is `ok`.
fn ok_answer(method: &str, body: &[u8]) -> Result<Value, ChannelError> {
    let value =
        serde_json::from_slice(body).map_err(|e| ChannelError(format!("Slack {method}: {e}")))?;
    ok_value(method, value)
}

/// Refuses a bot token for the direct message unless it holds every scope the direct message's
/// manifest asks for and none of the channel's that it does not. A missing scope is told first:
/// pasting the direct message's manifest and reinstalling comes before removing the app.
fn check_direct_message_scopes(granted: &[String]) -> Result<(), SlackRefusal> {
    let needed = bot_scopes(&direct_message_manifest());
    if needed.iter().any(|scope| !granted.contains(scope)) {
        return Err(SlackRefusal {
            part: SlackPart::DirectMessage,
            why: CANNOT_MESSAGE_DIRECTLY.into(),
        });
    }
    let mut channel_only = bot_scopes(&channel_manifest())
        .into_iter()
        .filter(|scope| !needed.contains(scope));
    if channel_only.any(|scope| granted.contains(&scope)) {
        return Err(SlackRefusal {
            part: SlackPart::ChannelScopes,
            why: STILL_HAS_CHANNEL_SCOPES.into(),
        });
    }
    Ok(())
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

impl<T: Transport> Channel for Slack<T> {
    fn trouble(&self) -> Option<String> {
        self.trouble
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn mention(&self) -> Option<String> {
        let mut known = self.mention.lock().unwrap_or_else(PoisonError::into_inner);
        if known.is_none() {
            *known = self.bot_name().ok();
        }
        known.clone()
    }

    fn post_decision(&self, d: &DecisionRequest) -> Result<MessageRef, ChannelError> {
        let m = self.post(&json!({
            "channel": self.conversation()?,
            "text": d.title,
            "blocks": decision_blocks(d),
            "metadata": {"event_type": METADATA_TYPE, "event_payload": {"id": d.id}},
        }))?;
        self.remember(
            &m.ts,
            Root {
                decision: Some(d.id.clone()),
                posted: None,
            },
        );
        self.reply_rest(&m, &d.text)?;
        Ok(m)
    }

    /// A notice goes in its `thread` only while that message is in this channel's place: once the
    /// owner moved the factory, the notice goes where they now read. A marked notice is posted
    /// only when the conversation has no message carrying its marker yet, so a retry after Slack
    /// accepted it, its answer lost, finds that message instead.
    fn post_notice(&self, n: &Notice) -> Result<MessageRef, ChannelError> {
        let mut body =
            json!({"channel": self.conversation()?, "text": n.text, "blocks": notice_blocks(n)});
        if let Some(marker) = &n.marker
            && let Some(found) = self.marked_message(marker)?
        {
            return Ok(found);
        }
        if let Some(metadata) = notice_metadata(n)
            && let Some(fields) = body.as_object_mut()
        {
            fields.insert("metadata".into(), metadata);
        }
        if let Some(thread) = n.thread.as_ref().filter(|t| t.place == self.place)
            && let Some(fields) = body.as_object_mut()
        {
            fields.insert("thread_ts".into(), json!(thread.ts));
        }
        let m = self.post(&body)?;
        if let Some(origin) = &n.origin {
            self.remember(
                &m.ts,
                Root {
                    decision: None,
                    posted: Some(ThreadRoot {
                        text: n.text.clone(),
                        notice: Some((n.kind, origin.clone())),
                    }),
                },
            );
        }
        self.reply_rest(&m, &n.text)?;
        Ok(m)
    }

    /// Posts the text as replies in the thread, one per piece Slack accepts in a message.
    fn reply(&self, thread: &MessageRef, text: &str) -> Result<MessageRef, ChannelError> {
        self.in_place(thread)?;
        self.post_replies(thread, pieces(text).into_iter())?
            .ok_or_else(|| ChannelError("an empty reply was not posted".into()))
    }

    /// Slack's external upload: each file's bytes sent to its own upload address, then every
    /// uploaded file shared into the thread by one `files.completeUploadExternal`.
    fn attach(&self, thread: &MessageRef, files: &[(String, String)]) -> Result<(), ChannelError> {
        self.in_place(thread)?;
        let mut uploaded = Vec::with_capacity(files.len());
        for (name, content) in files {
            let id = self.upload(name, content)?;
            uploaded.push(json!({"id": id, "title": name}));
        }
        self.call(
            "files.completeUploadExternal",
            &[],
            Some(json!({
                "files": uploaded,
                "channel_id": thread.channel,
                "thread_ts": thread.ts,
            })),
        )
        .map(drop)
    }

    fn tell(&self, user: &str, text: &str) -> Result<(), ChannelError> {
        self.call(
            "chat.postEphemeral",
            &[],
            Some(json!({"channel": self.conversation()?, "user": user, "text": text})),
        )
        .map(drop)
    }

    /// Keeps the message's content, replaces its buttons with how it was resolved.
    fn mark_resolved(&self, m: &MessageRef, resolution: &str) -> Result<(), ChannelError> {
        self.in_place(m)?;
        let v = self.call(
            "conversations.history",
            &[
                ("channel", &m.channel),
                ("latest", &m.ts),
                ("inclusive", "true"),
                ("limit", "1"),
                ("include_all_metadata", "true"),
            ],
            None,
        )?;
        let original = v
            .get("messages")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .cloned()
            .unwrap_or(Value::Null);
        let mut blocks: Vec<Value> = original
            .get("blocks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|b| !matches!(str_at(b, "type"), Some("actions" | "context")))
            .cloned()
            .collect();
        blocks
            .push(json!({"type": "context", "elements": [{"type": "mrkdwn", "text": resolution}]}));
        self.call(
            "chat.update",
            &[],
            Some(json!({
                "channel": m.channel, "ts": m.ts,
                "text": str_at(&original, "text").unwrap_or(resolution),
                "blocks": blocks,
            })),
        )
        .map(drop)
    }

    fn mark_ended(&self, m: &MessageRef) -> Result<(), ChannelError> {
        self.in_place(m)?;
        self.call(
            "reactions.add",
            &[],
            Some(json!({"channel": m.channel, "timestamp": m.ts, "name": "white_check_mark"})),
        )
        .map(drop)
    }

    /// Button presses, replies in decisions' threads (with or without a mention), commands, and
    /// what owners say to the factory elsewhere, oldest first. A command is answered in its
    /// thread's root when sent in a thread, as Slack asks of replies. A message whose thread
    /// could not be looked up stays for the next call.
    fn events(&self) -> Vec<ChannelEvent> {
        let raw: Vec<Raw> = self
            .inbox
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain(..)
            .collect();
        let mut events = Vec::new();
        let mut later = Vec::new();
        for r in raw {
            match self.event_of(r) {
                Ok(e) => events.extend(e),
                Err(r) => later.push(r),
            }
        }
        if !later.is_empty() {
            let mut inbox = self.inbox.lock().unwrap_or_else(PoisonError::into_inner);
            for r in later.into_iter().rev() {
                inbox.push_front(r);
            }
        }
        events
    }

    /// Downloads the file's `url_private` with the bot token, reading at most
    /// [`IMAGE_MAX_BYTES`]. The answer is accepted by the image signature its bytes start with,
    /// not by its `content-type`: Slack serves correct downloads as `application/force-download`,
    /// and a sign-in page as `200 text/html`.
    fn image(&self, file: &ChannelFile) -> Result<Image, ChannelError> {
        let request = Request {
            method: Method::Get,
            url: file.url.clone(),
            headers: vec![("authorization".into(), format!("Bearer {}", self.bot_token))],
            body: None,
            raw: None,
            limit: Some(IMAGE_MAX_BYTES),
        };
        let response = self
            .transport
            .send(&request)
            .and_then(|r| check(&request, r))
            .map_err(|e| ChannelError(format!("Slack file download: {e}")))?;
        let content_type = image_type(&response.body)
            .ok_or_else(|| ChannelError("Slack file download: not a viewable image".into()))?;
        Ok(Image {
            content_type: content_type.to_owned(),
            bytes: response.body,
        })
    }
}

/// The two tokens Socket Mode needs: the app-level token opens the connection, the bot token
/// names the bot whose mentions are commands.
struct SocketTokens {
    pub app: String,
    pub bot: String,
}

/// Calls a Web API method that takes no arguments and returns the field `key` of its answer.
fn note_seen(seen: &Mutex<Option<String>>, events: &[Raw]) {
    let latest = events
        .iter()
        .filter_map(|r| match r {
            Raw::Message { ts, .. } | Raw::Command { ts, .. } | Raw::Mention { ts, .. } => {
                Some(ts.clone())
            }
            Raw::Action { .. } => None,
        })
        .max_by(|a, b| ts_value(a).total_cmp(&ts_value(b)));
    if let Some(latest) = latest {
        let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        if seen
            .as_deref()
            .is_none_or(|s| ts_value(s) < ts_value(&latest))
        {
            *seen = Some(latest);
        }
    }
}

fn ts_value(ts: &str) -> f64 {
    ts.parse().unwrap_or(0.0)
}

/// Where Web API reads go: the transport, the API's base address and the bot token.
pub struct WebApi<'a> {
    pub transport: &'a dyn Transport,
    pub base: &'a str,
    pub bot_token: &'a str,
}

/// The conversation's messages and thread replies after `since`, oldest first, as Socket Mode
/// would have delivered them: the latest messages of the conversation, and the replies in the
/// threads of those with replies after `since` (a decision asked days ago is answered in its
/// thread). A direct message's are read by its rule, as [`parse_envelope`] reads them.
pub fn catch_up(
    api: &WebApi<'_>,
    conversation: Conversation<'_>,
    bot_user: &str,
    since: &str,
) -> Result<Vec<Raw>, String> {
    let channel = conversation.id;
    let after =
        |m: &Value, key: &str| str_at(m, key).is_some_and(|t| ts_value(t) > ts_value(since));
    let as_event = |m: &Value| {
        let mut e = m.clone();
        if let Some(fields) = e.as_object_mut() {
            fields.insert("channel".into(), json!(channel));
            if str_at(m, "text").is_some_and(|t| mentions(t, bot_user)) {
                fields.insert("type".into(), json!("app_mention"));
            }
        }
        message_event(Some(&e), &conversation, bot_user)
    };
    let history = get(
        api,
        "conversations.history",
        &[("channel", channel), ("limit", "200")],
    )?;
    let mut missed = Vec::new();
    for m in history
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if after(m, "ts") {
            missed.extend(as_event(m));
        }
        let Some(parent) = str_at(m, "ts") else {
            continue;
        };
        if !after(m, "latest_reply") {
            continue;
        }
        let replies = get(
            api,
            "conversations.replies",
            &[
                ("channel", channel),
                ("ts", parent),
                ("oldest", since),
                ("limit", "200"),
            ],
        )?;
        for r in replies
            .get("messages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if str_at(r, "ts") != Some(parent) && after(r, "ts") {
                missed.extend(as_event(r));
            }
        }
    }
    missed.sort_by(|a, b| ts_of(a).total_cmp(&ts_of(b)));
    Ok(missed)
}

fn ts_of(raw: &Raw) -> f64 {
    match raw {
        Raw::Message { ts, .. } | Raw::Command { ts, .. } | Raw::Mention { ts, .. } => ts_value(ts),
        Raw::Action { .. } => 0.0,
    }
}

fn get(api: &WebApi<'_>, method: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let q: Vec<String> = query
        .iter()
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect();
    let request = Request {
        method: Method::Get,
        url: format!("{}/{method}?{}", api.base, q.join("&")),
        headers: vec![("authorization".into(), format!("Bearer {}", api.bot_token))],
        body: None,
        raw: None,
        limit: None,
    };
    let response = api
        .transport
        .send(&request)
        .and_then(|r| check(&request, r))
        .map_err(|e: HttpError| format!("{method}: {e}"))?;
    let v: Value = serde_json::from_slice(&response.body).map_err(|e| format!("{method}: {e}"))?;
    if v.get("ok").and_then(Value::as_bool) == Some(false) {
        return Err(format!(
            "{method}: {}",
            str_at(&v, "error").unwrap_or("unexpected answer")
        ));
    }
    Ok(v)
}

fn api_field(
    transport: &dyn Transport,
    method: &str,
    token: &str,
    key: &str,
) -> Result<String, String> {
    let request = Request {
        method: Method::Post,
        url: format!("{API}/{method}"),
        headers: vec![("authorization".into(), format!("Bearer {token}"))],
        body: Some(json!({})),
        raw: None,
        limit: None,
    };
    let response = transport
        .send(&request)
        .and_then(|r| check(&request, r))
        .map_err(|e: HttpError| format!("{method}: {e}"))?;
    let v: Value = serde_json::from_slice(&response.body).map_err(|e| format!("{method}: {e}"))?;
    str_at(&v, key).map(str::to_owned).ok_or_else(|| {
        format!(
            "{method}: {}",
            str_at(&v, "error").unwrap_or("unexpected answer")
        )
    })
}

/// Opens the direct message with `member` through the Web API at `api`; its conversation ID.
/// The Web API side and the Socket Mode connection both open it with this, whichever needs it
/// first, and keep it in the conversation they share.
fn open_direct_message(
    transport: &dyn Transport,
    api: &str,
    token: &str,
    member: &str,
) -> Result<String, String> {
    let request = Request {
        method: Method::Post,
        url: format!("{api}/conversations.open"),
        headers: vec![("authorization".into(), format!("Bearer {token}"))],
        body: Some(json!({"users": member})),
        raw: None,
        limit: None,
    };
    let response = transport
        .send(&request)
        .and_then(|r| check(&request, r))
        .map_err(|e: HttpError| format!("conversations.open: {e}"))?;
    let opened: Value =
        serde_json::from_slice(&response.body).map_err(|e| format!("conversations.open: {e}"))?;
    if opened.get("ok").and_then(Value::as_bool) != Some(true) {
        let why = str_at(&opened, "error").unwrap_or("unknown error");
        return Err(format!("conversations.open: {why}"));
    }
    opened
        .pointer("/channel/id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "conversations.open: no conversation in its answer".to_owned())
}

/// Where one Socket Mode connection delivers, and when it stops.
struct Socket {
    place: Place,
    /// The direct message's conversation, shared with the Web API side.
    conversation: Arc<OnceLock<String>>,
    inbox: Arc<Mutex<VecDeque<Raw>>>,
    stop: Arc<AtomicBool>,
    seen: Arc<Mutex<Option<String>>>,
    trouble: Arc<Mutex<Option<String>>>,
}

fn run_socket(
    transport: &dyn Transport,
    tokens: &SocketTokens,
    socket: &Socket,
) -> Result<(), String> {
    use rustls_platform_verifier::ConfigVerifierExt as _;
    use tungstenite::Message;
    let Socket {
        place,
        conversation,
        inbox,
        stop,
        seen,
        trouble,
    } = socket;

    // Known before the connection opens, so no envelope is read without it.
    let bot_user = api_field(transport, "auth.test", &tokens.bot, "user_id")?;
    let (channel, direct) = match place {
        Place::Channel(id) => (id.clone(), false),
        Place::DirectMessage(member) => {
            let id = match conversation.get() {
                Some(id) => id.clone(),
                None => open_direct_message(transport, API, &tokens.bot, member)?,
            };
            (conversation.get_or_init(|| id).clone(), true)
        }
    };
    let channel = channel.as_str();
    let url = api_field(transport, "apps.connections.open", &tokens.app, "url")?;
    let host = url
        .strip_prefix("wss://")
        .and_then(|r| r.split(['/', '?']).next())
        .ok_or_else(|| {
            format!(
                "unexpected Socket Mode URL scheme in {}",
                url.split('?').next().unwrap_or("")
            )
        })?
        .to_owned();
    let tcp = TcpStream::connect((host.as_str(), 443)).map_err(|e| e.to_string())?;
    // Slack pings every few seconds; a long silence means the connection is gone.
    tcp.set_read_timeout(Some(Duration::from_secs(120)))
        .map_err(|e| e.to_string())?;
    let config = rustls::ClientConfig::with_platform_verifier().map_err(|e| e.to_string())?;
    let name = rustls::pki_types::ServerName::try_from(host.clone()).map_err(|e| e.to_string())?;
    let tls = rustls::ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
    let stream = rustls::StreamOwned::new(tls, tcp);
    let (mut socket, _) = tungstenite::client(url.as_str(), stream).map_err(|e| e.to_string())?;
    *trouble.lock().unwrap_or_else(PoisonError::into_inner) = None;
    // What arrived while no connection was open; a press is not kept by Slack and is pressed again.
    let since = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(since) = since {
        let api = WebApi {
            transport,
            base: API,
            bot_token: &tokens.bot,
        };
        let missed = catch_up(
            &api,
            Conversation {
                id: channel,
                direct,
            },
            &bot_user,
            &since,
        )?;
        note_seen(seen, &missed);
        inbox
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(missed);
    }
    // Slack's pings arrive every few seconds, so a stop is seen within seconds.
    loop {
        if stop.load(Ordering::Relaxed) {
            let _closed = socket.close(None);
            return Ok(());
        }
        let text = match socket.read() {
            Ok(Message::Text(t)) => t.to_string(),
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => continue,
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                return Err("no traffic from Slack for two minutes".into());
            }
            Err(e) => return Err(e.to_string()),
        };
        let envelope = parse_envelope(&text, channel, direct, &bot_user);
        note_seen(seen, &envelope.events);
        if let Some(id) = &envelope.ack {
            socket
                .send(Message::text(json!({"envelope_id": id}).to_string()))
                .map_err(|e| e.to_string())?;
        }
        inbox
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(envelope.events);
        if envelope.disconnect {
            return Ok(());
        }
    }
}
