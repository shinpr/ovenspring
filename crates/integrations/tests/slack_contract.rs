//! The Slack channel against recorded Socket Mode envelopes and Web API responses: what reaches
//! the daemon, what each decision's message holds, and how answers find their decisions.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        reason = "tests fail loudly"
    )
)]

mod common;

use common::Recorded;
use ovenspring_integrations::channel::slack::{
    Conversation, Envelope, Raw, Slack, SlackPart, SlackRefusal, WebApi, catch_up,
    channel_manifest, decision_blocks, direct_message_manifest, notice_blocks, parse_envelope,
};
use ovenspring_integrations::channel::{
    Button, Channel, ChannelEvent, ChannelFile, DecisionKind, DecisionRequest, Image, MessageRef,
    Notice, NoticeKind, NoticeMarker, Origin, Place, Subject, ThreadRoot,
};
use ovenspring_integrations::http::{HttpError, Method, Request, Response, Transport, Unanswered};
use serde_json::{Value, json};

const API: &str = "https://slack.test/api";
const CHANNEL: &str = "C0123456789";
const BOT: &str = "U0BOT00001";

fn slack(t: &Recorded) -> Slack<&Recorded> {
    Slack::with_api(
        t,
        API,
        "xoxb-fixture-0001".into(),
        Place::Channel(CHANNEL.into()),
    )
}

fn message_envelope(event: &Value) -> String {
    json!({"envelope_id": "env-1", "type": "events_api", "accepts_response_payload": false,
           "payload": {"type": "event_callback", "event": event}})
    .to_string()
}

#[test]
fn messages_in_the_channel_reach_the_daemon_and_everything_else_is_only_acknowledged() {
    let reply = json!({"type": "message", "channel": CHANNEL, "user": "U1", "text": "No, active orders only.", "ts": "2.0", "thread_ts": "1.0"});
    assert_eq!(
        parse_envelope(&message_envelope(&reply), CHANNEL, false, BOT),
        Envelope {
            ack: Some("env-1".into()),
            disconnect: false,
            events: vec![Raw::Message {
                user: "U1".into(),
                text: "No, active orders only.".into(),
                ts: "2.0".into(),
                thread_ts: Some("1.0".into()),
                files: vec![],
            }],
        }
    );
    for subtype in ["thread_broadcast", "file_share"] {
        let also = json!({"type": "message", "subtype": subtype, "channel": CHANNEL, "user": "U1",
                          "text": "Drafts too.", "ts": "6.0", "thread_ts": "1.0"});
        assert_eq!(
            parse_envelope(&message_envelope(&also), CHANNEL, false, BOT)
                .events
                .len(),
            1,
            "{subtype}"
        );
    }
    for ignored in [
        json!({"type": "message", "channel": "C-OTHER", "user": "U1", "text": "hi", "ts": "3.0"}),
        json!({"type": "message", "channel": CHANNEL, "bot_id": "B1", "text": "the factory itself", "ts": "4.0"}),
        json!({"type": "message", "subtype": "message_changed", "channel": CHANNEL, "ts": "5.0"}),
    ] {
        let e = parse_envelope(&message_envelope(&ignored), CHANNEL, false, BOT);
        assert_eq!(
            (e.ack.as_deref(), e.events.len()),
            (Some("env-1"), 0),
            "{ignored}"
        );
    }
    let hello = parse_envelope(
        r#"{"type": "hello", "num_connections": 1}"#,
        CHANNEL,
        false,
        BOT,
    );
    assert_eq!(hello, Envelope::default());
    assert!(
        parse_envelope(
            r#"{"type": "disconnect", "reason": "refresh_requested"}"#,
            CHANNEL,
            false,
            BOT
        )
        .disconnect
    );
}

#[test]
fn a_command_is_the_bots_mention_followed_by_a_bang_name_and_plain_text_never_is() {
    let mention = |text: &str, ts: &str, thread: Option<&str>| {
        let mut e = json!({"type": "app_mention", "channel": CHANNEL, "user": "U1", "text": text, "ts": ts});
        if let Some(t) = thread {
            e["thread_ts"] = json!(t);
        }
        parse_envelope(&message_envelope(&e), CHANNEL, false, BOT).events
    };
    let plain = |text: &str| {
        let e =
            json!({"type": "message", "channel": CHANNEL, "user": "U1", "text": text, "ts": "9.0"});
        parse_envelope(&message_envelope(&e), CHANNEL, false, BOT).events
    };
    let cases: Vec<(&str, Vec<Raw>, Vec<Raw>)> = vec![
        (
            "mention then command",
            mention(
                "<@U0BOT00001> !pause  waiting for the release ",
                "3.0",
                None,
            ),
            vec![Raw::Command {
                name: "pause".into(),
                args: "waiting for the release".into(),
                user: "U1".into(),
                ts: "3.0".into(),
                thread_ts: None,
            }],
        ),
        (
            "mention with a label, in a thread",
            mention("<@U0BOT00001|oven-spring> !Pause", "4.0", Some("1.0")),
            vec![Raw::Command {
                name: "pause".into(),
                args: String::new(),
                user: "U1".into(),
                ts: "4.0".into(),
                thread_ts: Some("1.0".into()),
            }],
        ),
        (
            "mention without a command",
            mention("<@U0BOT00001> what is left?", "5.0", None),
            vec![Raw::Mention {
                user: "U1".into(),
                text: "what is left?".into(),
                ts: "5.0".into(),
                thread_ts: None,
                files: vec![],
            }],
        ),
        (
            "someone else mentioned first",
            mention("<@U0OTHER001> <@U0BOT00001> !pause", "6.0", None),
            vec![Raw::Mention {
                user: "U1".into(),
                text: "<@U0OTHER001> <@U0BOT00001> !pause".into(),
                ts: "6.0".into(),
                thread_ts: None,
                files: vec![],
            }],
        ),
        (
            "a longer id that starts with the bot's",
            mention("<@U0BOT000019> !pause <@U0BOT00001>", "7.0", None),
            vec![Raw::Mention {
                user: "U1".into(),
                text: "<@U0BOT000019> !pause <@U0BOT00001>".into(),
                ts: "7.0".into(),
                thread_ts: None,
                files: vec![],
            }],
        ),
        (
            "the same mention as a message event",
            plain("<@U0BOT00001> !pause waiting for the release"),
            vec![],
        ),
        (
            "a command without a mention",
            plain("!pause right now"),
            vec![Raw::Message {
                user: "U1".into(),
                text: "!pause right now".into(),
                ts: "9.0".into(),
                thread_ts: None,
                files: vec![],
            }],
        ),
    ];
    for (case, got, want) in cases {
        assert_eq!(got, want, "{case}");
    }
}

#[test]
fn a_button_press_carries_its_decision_and_who_pressed_it() {
    let pressed = json!({"envelope_id": "env-2", "type": "interactive", "payload": {
        "type": "block_actions", "user": {"id": "U0123456789", "username": "owner"},
        "channel": {"id": CHANNEL}, "container": {"message_ts": "1.0"},
        "actions": [{"action_id": "approve", "value": "ACME-125-merge-4", "type": "button"}]
    }});
    let e = parse_envelope(&pressed.to_string(), CHANNEL, false, BOT);
    assert_eq!(e.ack.as_deref(), Some("env-2"));
    assert_eq!(
        e.events,
        [Raw::Action {
            action: "approve".into(),
            value: "ACME-125-merge-4".into(),
            user: "U0123456789".into(),
            ts: Some("1.0".into()),
        }]
    );
}

fn decision(kind: DecisionKind, text: &str) -> DecisionRequest {
    DecisionRequest {
        id: "ACME-125-merge-4".into(),
        kind,
        issue: Some("ACME-125".into()),
        sha: Some("abc1234".into()),
        title: "ACME-125: Add an index".into(),
        text: text.into(),
        preview: true,
    }
}

fn buttons(blocks: &Value) -> Vec<(String, String)> {
    blocks
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["type"] == "actions")
        .flat_map(|b| b["elements"].as_array().unwrap().clone())
        .map(|e| {
            (
                e["action_id"].as_str().unwrap().to_owned(),
                e["value"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The review asks the owner to read the result, reply, or close the sprint; closing is not approval of the result.
#[test]
fn a_sprint_review_offers_closing_the_sprint_not_approval() {
    let blocks = decision_blocks(&DecisionRequest {
        issue: None,
        sha: None,
        ..decision(
            DecisionKind::Review,
            "Purpose missed: the export is not public yet.",
        )
    });
    let labels: Vec<&str> = blocks
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["type"] == "actions")
        .flat_map(|b| b["elements"].as_array().unwrap())
        .map(|e| e["text"]["text"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["Close sprint"]);
}

#[test]
fn each_kind_of_decision_gets_its_buttons_and_an_issues_wait_can_cancel_it() {
    let merge = buttons(&decision_blocks(&decision(
        DecisionKind::Merge,
        "Held: a schema change.",
    )));
    assert_eq!(
        merge,
        [
            ("approve".into(), "ACME-125-merge-4".into()),
            ("hold".into(), "ACME-125-merge-4".into()),
            ("preview".into(), "ACME-125".into()),
        ],
        "the answers name the decision; Preview names the issue it starts"
    );
    assert_eq!(
        buttons(&decision_blocks(&decision(
            DecisionKind::Prototype,
            "A new screen"
        ))),
        [("approve".to_owned(), "ACME-125-merge-4".to_owned())],
        "a prototype opens from its link in the dashboard, not from a running app"
    );
    let ready_notice = Notice {
        kind: NoticeKind::ReadyToMerge,
        issue: Some("ACME-125".into()),
        text: "ACME-125 is ready to merge".into(),
        preview: true,
        marker: None,
        thread: None,
        origin: None,
    };
    assert_eq!(
        buttons(&notice_blocks(&ready_notice)),
        [("preview".to_owned(), "ACME-125".to_owned())]
    );
    let no_preview = DecisionRequest {
        preview: false,
        ..decision(DecisionKind::Merge, "Held: a schema change.")
    };
    assert_eq!(
        buttons(&decision_blocks(&no_preview)),
        [
            ("approve".into(), "ACME-125-merge-4".into()),
            ("hold".into(), "ACME-125-merge-4".into()),
        ]
    );
    let ready_without = notice_blocks(&Notice {
        preview: false,
        ..ready_notice
    });
    assert_eq!(buttons(&ready_without), [] as [(String, String); 0]);
    let paused = notice_blocks(&Notice {
        kind: NoticeKind::Paused,
        issue: None,
        text: "Oven Spring paused".into(),
        preview: false,
        marker: None,
        thread: None,
        origin: None,
    });
    assert_eq!(buttons(&paused), [] as [(String, String); 0]);
    assert_eq!(
        buttons(&decision_blocks(&decision(
            DecisionKind::Sprint,
            "Proposal"
        )))
        .len(),
        1
    );
    let question = decision_blocks(&decision(
        DecisionKind::Spec,
        "Should archived orders export?",
    ));
    assert_eq!(
        buttons(&question),
        [("cancel".to_owned(), "ACME-125-merge-4".to_owned())],
        "a question about an issue is answered in its thread, or by canceling the issue"
    );
    assert!(
        question
            .to_string()
            .contains("Reply in this thread to answer.")
    );
    let about_the_sprint = DecisionRequest {
        issue: None,
        ..decision(DecisionKind::Spec, "Which goal comes first?")
    };
    assert_eq!(
        buttons(&decision_blocks(&about_the_sprint)),
        [] as [(String, String); 0]
    );
    for kind in [DecisionKind::Recovery, DecisionKind::Stopped] {
        let ids: Vec<String> = buttons(&decision_blocks(&decision(kind, "A stop")))
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids.last().map(String::as_str), Some("cancel"), "{kind:?}");
    }
}

// Slack draws a `markdown` block's text as Markdown, tables included; a `section` shows `|` rows
// and `##` marks as raw text.
#[test]
fn the_leads_markdown_reaches_slack_as_written_in_a_markdown_block() {
    let text = "## 1. Options\n| Option | Fee |\n|---|---|\n| A | **3.6%** |";
    let blocks = decision_blocks(&decision(DecisionKind::Spec, text));
    assert_eq!(blocks[1], json!({"type": "markdown", "text": text}));
}

#[test]
fn text_longer_than_one_message_holds_follows_in_its_thread() {
    let t = Recorded::new()
        .on(
            (Method::Post, &format!("{API}/chat.postMessage")),
            200,
            &json!({"ok": true, "ts": "1.0"}),
        )
        .on(
            (
                Method::Get,
                &format!("{API}/chat.getPermalink?channel={CHANNEL}&message_ts=1.0"),
            ),
            200,
            &json!({"ok": true, "permalink": "https://norsica.slack.test/p1"}),
        );
    let text = (0..600)
        .map(|i| format!("Line {i} of the sprint review with its evidence."))
        .collect::<Vec<_>>()
        .join("\n");
    slack(&t)
        .post_decision(&decision(DecisionKind::Review, &text))
        .unwrap();
    let posts: Vec<Value> = t
        .sent()
        .into_iter()
        .filter(|r| r.url.ends_with("chat.postMessage"))
        .map(|r| r.body.unwrap())
        .collect();
    let markdown: Vec<String> = posts
        .iter()
        .map(|p| {
            p["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|b| b["type"] == "markdown")
                .map(|b| b["text"].as_str().unwrap())
                .collect()
        })
        .collect();
    assert!(posts.len() > 1);
    assert!(markdown.iter().all(|m| m.chars().count() <= 12_000));
    assert!(
        posts[1..].iter().all(|p| p["thread_ts"] == "1.0"),
        "the rest is in the decision's thread"
    );
    assert_eq!(markdown.join("\n"), text, "nothing is lost");
}

fn history(messages: &Value) -> Value {
    json!({"ok": true, "messages": messages})
}

/// Link previews would bury what a message asks under a card for each pull request it links.
#[test]
fn messages_are_posted_without_link_previews() {
    let t = Recorded::new()
        .on(
            (Method::Post, &format!("{API}/chat.postMessage")),
            200,
            &json!({"ok": true, "ts": "1.0"}),
        )
        .on(
            (
                Method::Get,
                &format!("{API}/chat.getPermalink?channel={CHANNEL}&message_ts=1.0"),
            ),
            200,
            &json!({"ok": true, "permalink": "https://norsica.slack.test/p1"}),
        );
    slack(&t)
        .post_decision(&decision(DecisionKind::Merge, "Held"))
        .unwrap();
    let posted = t.sent()[0].body.clone().unwrap();
    assert_eq!(
        (
            posted["unfurl_links"].clone(),
            posted["unfurl_media"].clone()
        ),
        (json!(false), json!(false))
    );
}

#[test]
fn a_decision_is_posted_with_its_id_in_its_metadata() {
    let t = Recorded::new()
        .on(
            (Method::Post, &format!("{API}/chat.postMessage")),
            200,
            &json!({"ok": true, "ts": "1.0"}),
        )
        .on(
            (
                Method::Get,
                &format!("{API}/chat.getPermalink?channel={CHANNEL}&message_ts=1.0"),
            ),
            200,
            &json!({"ok": true, "permalink": "https://norsica.slack.test/p1"}),
        );
    let m = slack(&t)
        .post_decision(&decision(DecisionKind::Merge, "Held"))
        .unwrap();
    assert_eq!(
        (m.ts.as_str(), m.permalink.as_deref()),
        ("1.0", Some("https://norsica.slack.test/p1"))
    );
    let posted = t.sent()[0].body.clone().unwrap();
    assert_eq!(
        posted["metadata"],
        json!({"event_type": "ovenspring_decision", "event_payload": {"id": "ACME-125-merge-4"}})
    );
    assert_eq!(posted["channel"], CHANNEL);
    assert_eq!(
        t.sent()[0].headers,
        [(
            "authorization".to_owned(),
            "Bearer xoxb-fixture-0001".to_owned()
        )]
    );
}

/// A ready-to-merge notice marked as the factory marks it, recorded at Unix time 1_795_000_000.
fn marked_notice() -> Notice {
    Notice {
        kind: NoticeKind::ReadyToMerge,
        issue: Some("ACME-123".into()),
        text: "ACME-123: Export order history is ready to merge".into(),
        preview: false,
        marker: Some(NoticeMarker {
            id: "ready:ACME-123@2026-11-18T04:26:40Z".into(),
            recorded: 1_795_000_000,
        }),
        thread: None,
        origin: None,
    }
}

/// The history read a marked notice makes first: from an hour before its record.
fn marked_history(cursor: Option<&str>) -> String {
    let page = cursor.map_or(String::new(), |c| format!("&cursor={c}"));
    format!(
        "{API}/conversations.history?channel={CHANNEL}&oldest=1794996400.000000&limit=200&include_all_metadata=true{page}"
    )
}

fn notice_message(ts: &str, id: &str) -> Value {
    json!({"ts": ts, "text": "ACME-123: Export order history is ready to merge",
           "metadata": {"event_type": "ovenspring_notice", "event_payload": {"id": id}}})
}

#[test]
fn a_marked_notice_not_in_the_channel_is_posted_with_its_marker() {
    let decision_with_same_id = json!({"ts": "1794999000.000100", "metadata": {
        "event_type": "ovenspring_decision",
        "event_payload": {"id": "ready:ACME-123@2026-11-18T04:26:40Z"}}});
    let t = Recorded::new()
        .on(
            (Method::Get, &marked_history(None)),
            200,
            &history(&json!([decision_with_same_id])),
        )
        .on(
            (Method::Post, &format!("{API}/chat.postMessage")),
            200,
            &json!({"ok": true, "ts": "1795000001.000100"}),
        )
        .on(
            (
                Method::Get,
                &format!("{API}/chat.getPermalink?channel={CHANNEL}&message_ts=1795000001.000100"),
            ),
            200,
            &json!({"ok": true, "permalink": "https://norsica.slack.test/p1"}),
        );
    let m = slack(&t).post_notice(&marked_notice()).unwrap();
    assert_eq!(m.ts, "1795000001.000100");
    let sent = t.sent();
    assert_eq!(
        sent[0].url,
        marked_history(None),
        "history is read before posting"
    );
    let posts: Vec<Value> = sent
        .iter()
        .filter(|r| r.url.ends_with("/chat.postMessage"))
        .map(|r| r.body.clone().unwrap())
        .collect();
    assert_eq!(posts.len(), 1);
    assert_eq!(
        posts[0]["metadata"],
        json!({"event_type": "ovenspring_notice",
               "event_payload": {"id": "ready:ACME-123@2026-11-18T04:26:40Z"}})
    );
}

#[test]
fn a_marked_notice_already_in_the_channel_is_not_posted_again() {
    let t = Recorded::new().on(
        (Method::Get, &marked_history(None)),
        200,
        &history(&json!([
            notice_message("1795000002.000100", "ready:ACME-124@2026-11-18T04:26:40Z"),
            notice_message("1795000001.000100", "ready:ACME-123@2026-11-18T04:26:40Z"),
        ])),
    );
    let m = slack(&t).post_notice(&marked_notice()).unwrap();
    assert_eq!(
        (m.channel.as_str(), m.ts.as_str()),
        (CHANNEL, "1795000001.000100")
    );
    assert_eq!(t.sent().len(), 1, "only the history was read");
}

/// Slack may answer fewer messages than asked with a cursor to the rest; a lookup that stopped
/// there would post the notice twice.
#[test]
fn a_marked_notice_is_looked_for_on_every_history_page() {
    let t = Recorded::new()
        .on(
            (Method::Get, &marked_history(None)),
            200,
            &json!({"ok": true, "has_more": true,
                    "messages": [{"ts": "1795000009.000100", "text": "hello"}],
                    "response_metadata": {"next_cursor": "bmV4dF90czox"}}),
        )
        .on(
            (Method::Get, &marked_history(Some("bmV4dF90czox"))),
            200,
            &json!({"ok": true, "has_more": false,
                    "messages": [notice_message("1795000001.000100", "ready:ACME-123@2026-11-18T04:26:40Z")],
                    "response_metadata": {"next_cursor": ""}}),
        );
    let m = slack(&t).post_notice(&marked_notice()).unwrap();
    assert_eq!(m.ts, "1795000001.000100");
    let urls: Vec<String> = t.sent().into_iter().map(|r| r.url).collect();
    assert_eq!(
        urls,
        [marked_history(None), marked_history(Some("bmV4dF90czox"))]
    );
}

/// A notice without a marker, as every error notice is, is posted as it is: Slack's history is
/// not searched for an earlier post of it, and its body carries nothing that finds it again.
#[test]
fn an_unmarked_notice_is_posted_without_metadata_and_without_reading_the_channel_history() {
    let t = Recorded::new()
        .on(
            (Method::Post, &format!("{API}/chat.postMessage")),
            200,
            &json!({"ok": true, "ts": "1795000001.000100"}),
        )
        .on(
            (
                Method::Get,
                &format!("{API}/chat.getPermalink?channel={CHANNEL}&message_ts=1795000001.000100"),
            ),
            200,
            &json!({"ok": true, "permalink": "https://norsica.slack.test/p1"}),
        );
    let m = slack(&t)
        .post_notice(&Notice {
            kind: NoticeKind::ErrorStarted,
            issue: None,
            text: "GitHub isn't answering.".into(),
            preview: false,
            marker: None,
            thread: None,
            origin: None,
        })
        .unwrap();
    assert_eq!(m.ts, "1795000001.000100");
    let sent = t.sent();
    let urls: Vec<&str> = sent.iter().map(|r| r.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            format!("{API}/chat.postMessage"),
            format!("{API}/chat.getPermalink?channel={CHANNEL}&message_ts=1795000001.000100"),
        ],
        "one post and its permalink, no conversations.history"
    );
    let body = sent[0].body.clone().unwrap();
    let mut fields: Vec<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort_unstable();
    assert_eq!(
        fields,
        ["blocks", "channel", "text", "unfurl_links", "unfurl_media"]
    );
    assert_eq!(body["channel"], CHANNEL);
    assert_eq!(body["text"], "GitHub isn't answering.");
}

fn in_channel(ts: &str) -> MessageRef {
    MessageRef {
        channel: CHANNEL.into(),
        ts: ts.into(),
        permalink: None,
        place: Place::Channel(CHANNEL.into()),
    }
}

#[test]
fn replies_find_their_decision_with_or_without_a_mention_and_commands_are_answered_where_sent() {
    let t = Recorded::new().on(
        (Method::Get, &format!("{API}/conversations.replies?channel={CHANNEL}&ts=1.0&limit=1&include_all_metadata=true")),
        200,
        &history(&json!([{"ts": "1.0", "metadata": {"event_type": "ovenspring_decision", "event_payload": {"id": "ACME-123-spec-2"}}}])),
    );
    let s = slack(&t);
    s.inbox().lock().unwrap().extend([
        Raw::Message {
            user: "U1".into(),
            text: "No, active orders only.".into(),
            ts: "2.0".into(),
            thread_ts: Some("1.0".into()),
            files: vec![],
        },
        Raw::Command {
            name: "pause".into(),
            args: "waiting for the release".into(),
            user: "U1".into(),
            ts: "3.0".into(),
            thread_ts: None,
        },
        Raw::Message {
            user: "U1".into(),
            text: "!pause right now".into(),
            ts: "4.0".into(),
            thread_ts: None,
            files: vec![],
        },
        Raw::Mention {
            user: "U1".into(),
            text: "and archived ones too".into(),
            ts: "5.0".into(),
            thread_ts: Some("1.0".into()),
            files: vec![],
        },
        Raw::Command {
            name: "status".into(),
            args: String::new(),
            user: "U1".into(),
            ts: "6.0".into(),
            thread_ts: Some("1.0".into()),
        },
        Raw::Mention {
            user: "U1".into(),
            text: "what is left?".into(),
            ts: "7.0".into(),
            thread_ts: None,
            files: vec![],
        },
    ]);
    let at = |ts: &str| Some(in_channel(ts));
    assert_eq!(
        s.events(),
        [
            ChannelEvent::Reply {
                decision: "ACME-123-spec-2".into(),
                text: "No, active orders only.".into(),
                user: "U1".into(),
                thread: at("1.0").unwrap(),
                ts: "2.0".into(),
                files: vec![],
            },
            ChannelEvent::Command {
                name: "pause".into(),
                args: "waiting for the release".into(),
                user: "U1".into(),
                at: at("3.0"),
            },
            ChannelEvent::Reply {
                decision: "ACME-123-spec-2".into(),
                text: "and archived ones too".into(),
                user: "U1".into(),
                thread: at("1.0").unwrap(),
                ts: "5.0".into(),
                files: vec![],
            },
            ChannelEvent::Command {
                name: "status".into(),
                args: String::new(),
                user: "U1".into(),
                at: at("1.0"),
            },
            ChannelEvent::Said {
                text: "what is left?".into(),
                user: "U1".into(),
                thread: at("7.0").unwrap(),
                ts: "7.0".into(),
                mentioned: true,
                root: None,
                files: vec![],
            },
        ]
    );
    assert_eq!(t.sent().len(), 1, "the thread's decision is looked up once");
}

#[test]
fn messages_in_other_threads_reach_the_daemon_as_said_and_one_slack_cannot_look_up_now_waits() {
    let replies = |ts: &str| {
        format!(
            "{API}/conversations.replies?channel={CHANNEL}&ts={ts}&limit=1&include_all_metadata=true"
        )
    };
    let t = Recorded::new()
        .on(
            (Method::Get, &replies("7.0")),
            200,
            &history(&json!([{"ts": "7.0", "text": "<@U0BOT00001> what is left?"}])),
        )
        .on(
            (Method::Get, &replies("9.0")),
            429,
            &json!({"ok": false, "error": "ratelimited"}),
        )
        .on(
            (Method::Get, &replies("12.0")),
            200,
            &json!({"ok": false, "error": "thread_not_found"}),
        );
    let s = slack(&t);
    let message = |ts: &str, thread: &str, text: &str| Raw::Message {
        user: "U1".into(),
        text: text.into(),
        ts: ts.into(),
        thread_ts: Some(thread.into()),
        files: vec![],
    };
    s.inbox().lock().unwrap().extend([
        message("8.0", "7.0", "and the export?"),
        message("10.0", "9.0", "lost for now"),
        Raw::Mention {
            user: "U1".into(),
            text: "one more".into(),
            ts: "11.0".into(),
            thread_ts: Some("7.0".into()),
            files: vec![],
        },
        message("13.0", "12.0", "under a deleted message"),
    ]);
    let thread = MessageRef {
        channel: CHANNEL.into(),
        ts: "7.0".into(),
        permalink: None,
        place: Place::Channel(CHANNEL.into()),
    };
    assert_eq!(
        s.events(),
        [
            ChannelEvent::Said {
                text: "and the export?".into(),
                user: "U1".into(),
                thread: thread.clone(),
                ts: "8.0".into(),
                mentioned: false,
                root: None,
                files: vec![],
            },
            ChannelEvent::Said {
                text: "one more".into(),
                user: "U1".into(),
                thread,
                ts: "11.0".into(),
                mentioned: true,
                root: None,
                files: vec![],
            },
            ChannelEvent::Said {
                text: "under a deleted message".into(),
                user: "U1".into(),
                thread: MessageRef {
                    channel: CHANNEL.into(),
                    ts: "12.0".into(),
                    permalink: None,
                    place: Place::Channel(CHANNEL.into()),
                },
                ts: "13.0".into(),
                mentioned: false,
                root: None,
                files: vec![],
            },
        ]
    );
    assert_eq!(
        s.inbox()
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect::<Vec<_>>(),
        [message("10.0", "9.0", "lost for now")],
        "kept to be read again"
    );
}

#[test]
fn preview_names_the_issue_and_the_message_to_answer_in() {
    let pressed = json!({"envelope_id": "env-3", "type": "interactive", "payload": {
        "type": "block_actions", "user": {"id": "U0123456789"},
        "channel": {"id": CHANNEL}, "container": {"type": "message", "message_ts": "4.0"},
        "actions": [{"action_id": "preview", "value": "ACME-125", "type": "button"}]
    }});
    let t = Recorded::new();
    let s = slack(&t);
    s.inbox()
        .lock()
        .unwrap()
        .extend(parse_envelope(&pressed.to_string(), CHANNEL, false, BOT).events);
    assert_eq!(
        s.events(),
        [ChannelEvent::Preview {
            issue: "ACME-125".into(),
            user: "U0123456789".into(),
            at: MessageRef {
                channel: CHANNEL.into(),
                ts: "4.0".into(),
                permalink: None,
                place: Place::Channel(CHANNEL.into()),
            },
        }]
    );
}

#[test]
fn resolving_keeps_the_content_and_replaces_the_buttons() {
    let original = json!([{"ts": "1.0", "text": "ACME-125: Add an index", "blocks": [
        {"type": "section", "text": {"type": "mrkdwn", "text": "*ACME-125: Add an index*"}},
        {"type": "actions", "elements": []},
        {"type": "context", "elements": []}
    ]}]);
    let t = Recorded::new()
        .on((Method::Get, &format!("{API}/conversations.history?channel={CHANNEL}&latest=1.0&inclusive=true&limit=1&include_all_metadata=true")), 200, &history(&original))
        .on((Method::Post, &format!("{API}/chat.update")), 200, &json!({"ok": true}));
    let m = MessageRef {
        channel: CHANNEL.into(),
        ts: "1.0".into(),
        permalink: None,
        place: Place::Channel(CHANNEL.into()),
    };
    slack(&t)
        .mark_resolved(&m, "Approved by <@U0123456789>.")
        .unwrap();
    let blocks = t.sent()[1].body.clone().unwrap()["blocks"].clone();
    let kinds: Vec<&str> = blocks
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["section", "context"]);
    assert!(blocks.to_string().contains("Approved by"));
}

#[test]
fn a_slack_error_is_an_error() {
    let t = Recorded::new().on(
        (Method::Post, &format!("{API}/chat.postMessage")),
        200,
        &json!({"ok": false, "error": "not_in_channel"}),
    );
    let m = MessageRef {
        channel: CHANNEL.into(),
        ts: "1.0".into(),
        permalink: None,
        place: Place::Channel(CHANNEL.into()),
    };
    let err = slack(&t).reply(&m, "hello").unwrap_err();
    assert!(err.0.contains("not_in_channel"), "{}", err.0);
}

/// An error's clear, with the message that told its start in `channel`.
fn clear_in_thread_of(channel: &str) -> Notice {
    Notice {
        kind: NoticeKind::ErrorCleared,
        issue: None,
        text: "**Cleared: GitHub answers again.** It failed once from 13:26.".into(),
        preview: false,
        marker: None,
        thread: Some(MessageRef {
            channel: channel.into(),
            ts: "1795000001.000100".into(),
            permalink: None,
            place: Place::Channel(channel.into()),
        }),
        origin: None,
    }
}

/// The one `chat.postMessage` body `notice` sends.
fn notice_post(notice: &Notice) -> Value {
    let t = Recorded::new()
        .on(
            (Method::Post, &format!("{API}/chat.postMessage")),
            200,
            &json!({"ok": true, "ts": "1795000002.000100"}),
        )
        .on(
            (
                Method::Get,
                &format!("{API}/chat.getPermalink?channel={CHANNEL}&message_ts=1795000002.000100"),
            ),
            200,
            &json!({"ok": true, "permalink": "https://norsica.slack.test/p2"}),
        );
    slack(&t).post_notice(notice).unwrap();
    let posts: Vec<Value> = t
        .sent()
        .iter()
        .filter(|r| r.url.ends_with("/chat.postMessage"))
        .map(|r| r.body.clone().unwrap())
        .collect();
    assert_eq!(posts.len(), 1, "{posts:?}");
    posts[0].clone()
}

/// What `conversations.replies` answers for the root `ts`, read to learn what a thread is about.
fn root_lookup(ts: &str) -> String {
    format!(
        "{API}/conversations.replies?channel={CHANNEL}&ts={ts}&limit=1&include_all_metadata=true"
    )
}

/// The owner's reply `ts` under the root `thread`.
fn owner_reply(ts: &str, thread: &str) -> Raw {
    Raw::Message {
        user: "U1".into(),
        text: "That assumption is wrong.".into(),
        ts: ts.into(),
        thread_ts: Some(thread.into()),
        files: vec![],
    }
}

#[test]
fn a_notice_open_to_discussion_carries_its_origin_which_a_reply_reads_back_after_a_restart() {
    let preparation = Notice {
        kind: NoticeKind::Preparation,
        issue: Some("ACME-130".into()),
        text: "ACME-130: Export order history\n\nThe export reads archived orders too.".into(),
        preview: false,
        marker: None,
        thread: None,
        origin: Some(Origin {
            factory: "acme/storefront".into(),
            subject: Subject::Issue("ACME-130".into()),
        }),
    };
    let posted = notice_post(&preparation);
    assert_eq!(
        posted["metadata"],
        json!({"event_type": "ovenspring_notice", "event_payload": {
            "kind": "preparation", "factory": "acme/storefront", "issue": "ACME-130"}})
    );

    // Slack keeps what was posted, under the bot that posted it.
    let mut held = posted.clone();
    held["ts"] = json!("1795000002.000100");
    held["bot_id"] = json!("B0BOT00001");
    held["user"] = json!(BOT);
    let t = Recorded::new()
        .on(
            (Method::Get, &root_lookup("1795000002.000100")),
            200,
            &history(&json!([held])),
        )
        .on(
            (Method::Post, &format!("{API}/auth.test")),
            200,
            &json!({"ok": true, "user_id": BOT}),
        );
    let restarted = slack(&t);
    restarted
        .inbox()
        .lock()
        .unwrap()
        .push_back(owner_reply("1795000003.000100", "1795000002.000100"));

    assert_eq!(
        restarted.events(),
        [ChannelEvent::Said {
            text: "That assumption is wrong.".into(),
            user: "U1".into(),
            thread: MessageRef {
                channel: CHANNEL.into(),
                ts: "1795000002.000100".into(),
                permalink: None,
                place: Place::Channel(CHANNEL.into()),
            },
            ts: "1795000003.000100".into(),
            mentioned: false,
            root: Some(ThreadRoot {
                text: "ACME-130: Export order history\n\nThe export reads archived orders too."
                    .into(),
                notice: Some((
                    NoticeKind::Preparation,
                    Origin {
                        factory: "acme/storefront".into(),
                        subject: Subject::Issue("ACME-130".into()),
                    }
                )),
            }),
            files: vec![],
        }]
    );
}

#[test]
fn only_this_bots_own_message_is_a_factory_root_and_an_operational_notice_has_no_origin() {
    let origin_payload = json!({"event_type": "ovenspring_notice", "event_payload": {
        "kind": "preparation", "factory": "acme/storefront", "issue": "ACME-130"}});
    let t = Recorded::new()
        .on(
            (Method::Get, &root_lookup("30.0")),
            200,
            &history(&json!([{"ts": "30.0", "bot_id": "B0BOT00001", "user": BOT,
                              "text": "**Error: GitHub isn't answering.**"}])),
        )
        .on(
            (Method::Get, &root_lookup("31.0")),
            200,
            &history(&json!([{"ts": "31.0", "bot_id": "B0OTHER0001", "user": "U0OTHERBOT",
                              "text": "ACME-130: Export order history", "metadata": origin_payload}])),
        )
        .on(
            (Method::Get, &root_lookup("32.0")),
            200,
            &history(&json!([{"ts": "32.0", "user": "U2",
                              "text": "ACME-130: Export order history", "metadata": origin_payload}])),
        )
        .on(
            (Method::Post, &format!("{API}/auth.test")),
            200,
            &json!({"ok": true, "user_id": BOT}),
        );
    let s = slack(&t);
    s.inbox().lock().unwrap().extend([
        owner_reply("30.1", "30.0"),
        owner_reply("31.1", "31.0"),
        owner_reply("32.1", "32.0"),
    ]);

    let roots: Vec<Option<ThreadRoot>> = s
        .events()
        .into_iter()
        .map(|e| {
            let ChannelEvent::Said { root, .. } = e else {
                panic!("{e:?}")
            };
            root
        })
        .collect();

    assert_eq!(
        roots,
        [
            Some(ThreadRoot {
                text: "**Error: GitHub isn't answering.**".into(),
                notice: None,
            }),
            None,
            None,
        ]
    );
    let asked_who: Vec<_> = t
        .sent()
        .into_iter()
        .filter(|r| r.url.ends_with("/auth.test"))
        .collect();
    assert_eq!(asked_who.len(), 1, "the bot's own id is read once");
}

#[test]
fn a_notice_whose_thread_is_in_the_channel_is_posted_as_a_reply_in_that_thread() {
    let post = notice_post(&clear_in_thread_of(CHANNEL));
    assert_eq!(post["channel"], CHANNEL);
    assert_eq!(post["thread_ts"], "1795000001.000100");
    assert_eq!(post.get("reply_broadcast"), None);
    assert_eq!(
        post["text"],
        "**Cleared: GitHub answers again.** It failed once from 13:26."
    );
}

#[test]
fn a_notice_whose_thread_is_in_another_channel_is_posted_on_its_own_in_the_channel_in_force() {
    let post = notice_post(&clear_in_thread_of("C0OLDCHANNEL"));
    assert_eq!(post["channel"], CHANNEL);
    assert_eq!(post.get("thread_ts"), None);
}

#[test]
fn marking_a_message_ended_adds_a_check_mark_reaction_to_it() {
    let t = Recorded::new().on(
        (Method::Post, &format!("{API}/reactions.add")),
        200,
        &json!({"ok": true}),
    );
    let m = MessageRef {
        channel: CHANNEL.into(),
        ts: "1795000001.000100".into(),
        permalink: None,
        place: Place::Channel(CHANNEL.into()),
    };
    slack(&t).mark_ended(&m).unwrap();
    let sent = t.sent();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].url.ends_with("/reactions.add"), "{}", sent[0].url);
    assert_eq!(
        sent[0].body,
        Some(json!({"channel": CHANNEL, "timestamp": "1795000001.000100",
                    "name": "white_check_mark"}))
    );
}

#[test]
fn a_check_mark_without_the_reaction_permission_is_an_error() {
    let t = Recorded::new().on(
        (Method::Post, &format!("{API}/reactions.add")),
        200,
        &json!({"ok": false, "error": "missing_scope"}),
    );
    let m = MessageRef {
        channel: CHANNEL.into(),
        ts: "1795000001.000100".into(),
        permalink: None,
        place: Place::Channel(CHANNEL.into()),
    };
    let err = slack(&t).mark_ended(&m).unwrap_err();
    assert_eq!(err.0, "Slack reactions.add: missing_scope");
}

#[test]
fn the_channels_manifest_asks_for_exactly_the_channel_scopes_reading_images_included() {
    let expected = json!({
        "display_information": { "name": "Oven Spring" },
        "features": { "bot_user": { "display_name": "Oven Spring", "always_online": true } },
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
    });

    assert_eq!(channel_manifest(), expected);
}

#[test]
fn the_direct_messages_manifest_asks_only_for_what_a_direct_message_needs() {
    assert_eq!(
        direct_message_manifest(),
        json!({
            "display_information": { "name": "Oven Spring" },
            "features": {
                "bot_user": { "display_name": "Oven Spring", "always_online": true },
                "app_home": {
                    "home_tab_enabled": false,
                    "messages_tab_enabled": true,
                    "messages_tab_read_only_enabled": false
                }
            },
            "oauth_config": { "scopes": { "bot": [
                "chat:write", "files:read", "files:write", "im:history", "im:write",
                "reactions:write", "users:read"
            ] } },
            "settings": {
                "event_subscriptions": { "bot_events": ["message.im"] },
                "interactivity": { "is_enabled": true },
                "socket_mode_enabled": true,
                "org_deploy_enabled": false,
                "token_rotation_enabled": false
            }
        })
    );
}

#[test]
fn the_channel_names_its_bot_as_people_in_the_workspace_see_it() {
    let t = Recorded::new()
        .on(
            (Method::Post, &format!("{API}/auth.test")),
            200,
            &json!({"ok": true, "user_id": BOT}),
        )
        .on(
            (Method::Get, &format!("{API}/users.info?user={BOT}")),
            200,
            &json!({"ok": true, "user": {"name": "oven_spring", "real_name": "Oven Spring",
                     "profile": {"display_name": "Oven Spring (shop)"}}}),
        );
    assert_eq!(slack(&t).mention().as_deref(), Some("Oven Spring (shop)"));
}

#[test]
fn setup_check_confirms_both_tokens_the_channel_and_the_owner() {
    let routes = |history: Value| {
        Recorded::new()
            .on(
                (Method::Post, &format!("{API}/auth.test")),
                200,
                &json!({"ok": true, "user_id": BOT}),
            )
            .on(
                (
                    Method::Get,
                    &format!("{API}/conversations.history?channel={CHANNEL}&limit=1"),
                ),
                200,
                &history,
            )
            .on(
                (Method::Get, &format!("{API}/users.info?user=U0123456789")),
                200,
                &json!({"ok": true, "user": {"name": "kai", "real_name": "Kai Moreno"}}),
            )
            .on(
                (Method::Post, &format!("{API}/apps.connections.open")),
                200,
                &json!({"ok": true, "url": "wss://wss.slack.test/link"}),
            )
    };
    let t = routes(json!({"ok": true, "messages": []}));
    assert_eq!(
        slack(&t).check_setup("xapp-fixture-0001", "U0123456789"),
        Ok(format!("Connected to channel {CHANNEL}, as Kai Moreno."))
    );
    let open = t
        .sent()
        .into_iter()
        .find(|r| r.url.ends_with("apps.connections.open"))
        .unwrap();
    assert_eq!(
        open.headers,
        [(
            "authorization".to_owned(),
            "Bearer xapp-fixture-0001".to_owned()
        )],
        "the app-level token, not the bot token, opens Socket Mode"
    );

    let t = routes(json!({"ok": false, "error": "not_in_channel"}));
    assert_eq!(
        slack(&t).check_setup("xapp-fixture-0001", "U0123456789"),
        Err(SlackRefusal {
            part: SlackPart::Channel,
            why: format!("The app is not in channel {CHANNEL}; invite it there."),
        })
    );
}

#[test]
fn a_setup_check_refusal_names_the_value_slack_refused() {
    let ok = (200, json!({"ok": true}));
    let refused = |error: &str| (200, json!({"ok": false, "error": error}));
    let routes =
        |auth: &(u16, Value), history: &(u16, Value), user: &(u16, Value), open: &(u16, Value)| {
            Recorded::new()
                .on((Method::Post, &format!("{API}/auth.test")), auth.0, &auth.1)
                .on(
                    (
                        Method::Get,
                        &format!("{API}/conversations.history?channel={CHANNEL}&limit=1"),
                    ),
                    history.0,
                    &history.1,
                )
                .on(
                    (Method::Get, &format!("{API}/users.info?user=U0123456789")),
                    user.0,
                    &user.1,
                )
                .on(
                    (Method::Post, &format!("{API}/apps.connections.open")),
                    open.0,
                    &open.1,
                )
        };
    let cases = [
        (
            routes(&refused("invalid_auth"), &ok, &ok, &ok),
            SlackPart::BotToken,
            "Slack refused the bot token (Slack auth.test: invalid_auth).".to_owned(),
        ),
        (
            routes(&ok, &refused("channel_not_found"), &ok, &ok),
            SlackPart::Channel,
            format!(
                "The bot cannot read channel {CHANNEL} (Slack conversations.history: channel_not_found)."
            ),
        ),
        (
            routes(&ok, &ok, &refused("user_not_found"), &ok),
            SlackPart::Member,
            "Slack has no member U0123456789 (Slack users.info: user_not_found).".to_owned(),
        ),
        (
            routes(&ok, &ok, &ok, &refused("invalid_auth")),
            SlackPart::AppToken,
            "Slack refused the app-level token (invalid_auth).".to_owned(),
        ),
        (
            routes(&ok, &ok, &ok, &(503, json!({}))),
            SlackPart::AppToken,
            format!("POST {API}/apps.connections.open: HTTP 503"),
        ),
    ];
    for (t, part, why) in cases {
        assert_eq!(
            slack(&t).check_setup("xapp-fixture-0001", "U0123456789"),
            Err(SlackRefusal { part, why })
        );
    }
}

/// Answers from the recorded routes, except that opening Socket Mode gets no answer at all.
struct SocketModeUnreachable(Recorded);

impl Transport for SocketModeUnreachable {
    fn send(&self, request: &Request) -> Result<Response, HttpError> {
        if request.url.ends_with("/apps.connections.open") {
            return Err(HttpError::transient(
                Unanswered::NoConnection,
                "connection reset by peer".into(),
            ));
        }
        (&self.0).send(request)
    }
}

#[test]
fn a_setup_check_that_cannot_reach_socket_mode_names_the_app_level_token() {
    let ok = json!({"ok": true});
    let t = SocketModeUnreachable(
        Recorded::new()
            .on((Method::Post, &format!("{API}/auth.test")), 200, &ok)
            .on(
                (
                    Method::Get,
                    &format!("{API}/conversations.history?channel={CHANNEL}&limit=1"),
                ),
                200,
                &ok,
            )
            .on(
                (Method::Get, &format!("{API}/users.info?user=U0123456789")),
                200,
                &ok,
            ),
    );

    let checked = Slack::with_api(
        t,
        API,
        "xoxb-fixture-0001".into(),
        Place::Channel(CHANNEL.into()),
    )
    .check_setup("xapp-fixture-0001", "U0123456789");

    assert_eq!(
        checked,
        Err(SlackRefusal {
            part: SlackPart::AppToken,
            why: "connection reset by peer".into(),
        })
    );
}

#[test]
fn what_arrived_while_no_connection_was_open_is_read_when_one_opens() {
    let history = json!({"ok": true, "messages": [
        {"type": "message", "user": "U1", "text": "Is ACME-3 next?", "ts": "150.0"},
        {"type": "message", "bot_id": "B1", "text": "ACME-2: may the export include drafts?", "ts": "50.0",
         "reply_count": 2, "latest_reply": "120.0"},
        {"type": "message", "user": "U1", "text": "old news", "ts": "40.0"}
    ]});
    let replies = json!({"ok": true, "messages": [
        {"type": "message", "bot_id": "B1", "text": "ACME-2: may the export include drafts?", "ts": "50.0"},
        {"type": "message", "user": "U1", "text": "No drafts.", "ts": "120.0", "thread_ts": "50.0"}
    ]});
    let t = Recorded::new()
        .on(
            (Method::Get, &format!("{API}/conversations.history?channel={CHANNEL}&limit=200")),
            200,
            &history,
        )
        .on(
            (Method::Get, &format!("{API}/conversations.replies?channel={CHANNEL}&ts=50.0&oldest=100.000000&limit=200")),
            200,
            &replies,
        );
    let api = WebApi {
        transport: &&t,
        base: API,
        bot_token: "xoxb-fixture-0001",
    };
    let missed = catch_up(
        &api,
        Conversation {
            id: CHANNEL,
            direct: false,
        },
        BOT,
        "100.000000",
    )
    .unwrap();
    assert_eq!(
        missed,
        [
            Raw::Message {
                user: "U1".into(),
                text: "No drafts.".into(),
                ts: "120.0".into(),
                thread_ts: Some("50.0".into()),
                files: vec![],
            },
            Raw::Message {
                user: "U1".into(),
                text: "Is ACME-3 next?".into(),
                ts: "150.0".into(),
                thread_ts: None,
                files: vec![],
            },
        ]
    );
}

const PRD_A: (&str, &str) = ("ACME-130-prd.md", "# ACME-130 PRD\n");
const PRD_B: (&str, &str) = ("product-wide-prd.md", "# Product-wide PRD\n");

/// Slack's routes for uploading the two PRDs: each file gets its own upload address and ID.
fn two_uploads() -> Recorded {
    let address = |(name, content): (&str, &str)| {
        format!(
            "{API}/files.getUploadURLExternal?filename={name}&length={}",
            content.len()
        )
    };
    Recorded::new()
        .on(
            (Method::Get, &address(PRD_A)),
            200,
            &json!({"ok": true, "upload_url": "https://files.slack.test/upload/a", "file_id": "F0A"}),
        )
        .on(
            (Method::Get, &address(PRD_B)),
            200,
            &json!({"ok": true, "upload_url": "https://files.slack.test/upload/b", "file_id": "F0B"}),
        )
        .on((Method::Post, "https://files.slack.test/upload/a"), 200, &json!({}))
        .on(
            (Method::Post, "https://files.slack.test/upload/b"),
            200,
            &json!({}),
        )
        .on(
            (Method::Post, &format!("{API}/files.completeUploadExternal")),
            200,
            &json!({"ok": true}),
        )
}

fn files() -> Vec<(String, String)> {
    [PRD_A, PRD_B]
        .iter()
        .map(|(n, c)| ((*n).to_owned(), (*c).to_owned()))
        .collect()
}

fn thread() -> MessageRef {
    MessageRef {
        channel: CHANNEL.into(),
        ts: "1.0".into(),
        permalink: None,
        place: Place::Channel(CHANNEL.into()),
    }
}

/// Each request as its method and the URL without its query, in the order sent.
fn calls(t: &Recorded) -> Vec<String> {
    t.sent()
        .iter()
        .map(|r| {
            let url = r.url.split('?').next().unwrap_or_default();
            format!("{} {url}", r.method.as_str())
        })
        .collect()
}

#[test]
fn every_attached_file_is_uploaded_then_all_are_shared_in_one_call() {
    let t = two_uploads();

    slack(&t).attach(&thread(), &files()).unwrap();

    assert_eq!(
        calls(&t),
        [
            format!("GET {API}/files.getUploadURLExternal"),
            "POST https://files.slack.test/upload/a".to_owned(),
            format!("GET {API}/files.getUploadURLExternal"),
            "POST https://files.slack.test/upload/b".to_owned(),
            format!("POST {API}/files.completeUploadExternal"),
        ]
    );
    let sent = t.sent();
    assert_eq!(sent[1].raw.as_deref(), Some(PRD_A.1.as_bytes()));
    assert_eq!(sent[3].raw.as_deref(), Some(PRD_B.1.as_bytes()));
    assert_eq!(
        sent[4].body,
        Some(json!({
            "files": [
                {"id": "F0A", "title": "ACME-130-prd.md"},
                {"id": "F0B", "title": "product-wide-prd.md"},
            ],
            "channel_id": CHANNEL,
            "thread_ts": "1.0",
        }))
    );
}

const MEMBER: &str = "U0123456789";
const DIRECT: &str = "D0DIRECT001";

/// Slack's answer when the app opens its direct message with `MEMBER`.
fn opens_direct_message(t: Recorded) -> Recorded {
    t.on(
        (Method::Post, &format!("{API}/conversations.open")),
        200,
        &json!({"ok": true, "channel": {"id": DIRECT}}),
    )
}

fn direct_slack(t: &Recorded) -> Slack<&Recorded> {
    Slack::with_api(
        t,
        API,
        "xoxb-fixture-0001".into(),
        Place::DirectMessage(MEMBER.into()),
    )
}

fn in_direct_message(ts: &str) -> MessageRef {
    MessageRef {
        channel: DIRECT.into(),
        ts: ts.into(),
        permalink: None,
        place: Place::DirectMessage(MEMBER.into()),
    }
}

/// A message the owner sends in the direct message, as Slack delivers `message.im`.
fn im_envelope(text: &str, ts: &str, thread_ts: Option<&str>) -> String {
    let mut e = json!({"type": "message", "channel": DIRECT, "channel_type": "im",
                       "user": MEMBER, "text": text, "ts": ts});
    if let Some(t) = thread_ts {
        e["thread_ts"] = json!(t);
    }
    message_envelope(&e)
}

fn count(t: &Recorded, method: &str) -> usize {
    t.sent()
        .iter()
        .filter(|r| r.url.split('?').next().unwrap_or_default() == format!("{API}/{method}"))
        .count()
}

#[test]
fn a_record_written_before_places_existed_reads_as_its_channel_and_places_are_always_written() {
    let legacy: MessageRef =
        serde_json::from_value(json!({"channel": "C0123456789", "ts": "1.0", "permalink": null}))
            .unwrap();
    assert_eq!(legacy.place, Place::Channel("C0123456789".into()));

    let direct = in_direct_message("2.0");
    let written = serde_json::to_value(&direct).unwrap();
    assert_eq!(
        written,
        json!({"channel": DIRECT, "ts": "2.0", "permalink": null,
               "place": {"directMessage": MEMBER}})
    );
    assert_eq!(
        serde_json::from_value::<MessageRef>(written).unwrap(),
        direct
    );
    assert_eq!(
        serde_json::to_value(&legacy).unwrap()["place"],
        json!({"channel": "C0123456789"})
    );
}

#[test]
fn what_the_owner_sends_in_the_direct_message_means_what_its_channel_counterpart_means() {
    let decision_root = json!([{"ts": "1.0", "metadata": {"event_type": "ovenspring_decision",
                                "event_payload": {"id": "ACME-123-spec-2"}}}]);
    let pause_notice = json!([{"ts": "20.0", "bot_id": "B0BOT00001", "user": BOT,
                               "text": "Paused: GitHub isn't answering. Send me `!resume`."}]);
    let replies = |ts: &str| {
        format!(
            "{API}/conversations.replies?channel={DIRECT}&ts={ts}&limit=1&include_all_metadata=true"
        )
    };
    let t = opens_direct_message(Recorded::new())
        .on(
            (Method::Get, &replies("1.0")),
            200,
            &history(&decision_root),
        )
        .on(
            (Method::Get, &replies("20.0")),
            200,
            &history(&pause_notice),
        )
        .on(
            (Method::Post, &format!("{API}/auth.test")),
            200,
            &json!({"ok": true, "user_id": BOT}),
        );
    let s = direct_slack(&t);
    let envelopes = [
        im_envelope("!pause x", "3.0", None),
        im_envelope("<@U0BOT00001> !resume", "4.0", None),
        im_envelope("what is left?", "5.0", None),
        im_envelope("No, active orders only.", "6.0", Some("1.0")),
        im_envelope("ok", "21.0", Some("20.0")),
        // Elsewhere, or the factory's own: not the owner's message in this direct message.
        message_envelope(
            &json!({"type": "message", "channel": CHANNEL, "user": MEMBER,
                                 "text": "in the old channel", "ts": "7.0"}),
        ),
        message_envelope(
            &json!({"type": "message", "channel": DIRECT, "channel_type": "im",
                                 "bot_id": "B0BOT00001", "user": BOT, "text": "the factory", "ts": "8.0"}),
        ),
    ];
    for e in &envelopes {
        s.inbox()
            .lock()
            .unwrap()
            .extend(parse_envelope(e, DIRECT, true, BOT).events);
    }

    assert_eq!(
        s.events(),
        [
            ChannelEvent::Command {
                name: "pause".into(),
                args: "x".into(),
                user: MEMBER.into(),
                at: Some(in_direct_message("3.0")),
            },
            ChannelEvent::Command {
                name: "resume".into(),
                args: String::new(),
                user: MEMBER.into(),
                at: Some(in_direct_message("4.0")),
            },
            ChannelEvent::Said {
                text: "what is left?".into(),
                user: MEMBER.into(),
                thread: in_direct_message("5.0"),
                ts: "5.0".into(),
                mentioned: true,
                root: None,
                files: vec![],
            },
            ChannelEvent::Reply {
                decision: "ACME-123-spec-2".into(),
                text: "No, active orders only.".into(),
                user: MEMBER.into(),
                thread: in_direct_message("1.0"),
                ts: "6.0".into(),
                files: vec![],
            },
            ChannelEvent::Said {
                text: "ok".into(),
                user: MEMBER.into(),
                thread: in_direct_message("20.0"),
                ts: "21.0".into(),
                mentioned: false,
                root: Some(ThreadRoot {
                    text: "Paused: GitHub isn't answering. Send me `!resume`.".into(),
                    notice: None,
                }),
                files: vec![],
            },
        ]
    );
    assert_eq!(count(&t, "conversations.open"), 1);
}

#[test]
fn in_the_direct_message_a_mention_reads_as_in_a_channel_and_a_command_works_in_a_thread() {
    let parse = |text: &str, thread: Option<&str>| {
        parse_envelope(&im_envelope(text, "9.0", thread), DIRECT, true, BOT).events
    };
    let cases: Vec<(&str, Vec<Raw>, Raw)> = vec![
        (
            "a mention in a thread speaks to the bot",
            parse("<@U0BOT00001> and the export?", Some("1.0")),
            Raw::Mention {
                user: MEMBER.into(),
                text: "and the export?".into(),
                ts: "9.0".into(),
                thread_ts: Some("1.0".into()),
                files: vec![],
            },
        ),
        (
            "a command in a thread",
            parse("!pause  waiting ", Some("1.0")),
            Raw::Command {
                name: "pause".into(),
                args: "waiting".into(),
                user: MEMBER.into(),
                ts: "9.0".into(),
                thread_ts: Some("1.0".into()),
            },
        ),
        (
            "a leading command that mentions the bot later",
            parse("!pause waiting for <@U0BOT00001>", None),
            Raw::Command {
                name: "pause".into(),
                args: "waiting for <@U0BOT00001>".into(),
                user: MEMBER.into(),
                ts: "9.0".into(),
                thread_ts: None,
            },
        ),
        (
            "someone else mentioned first",
            parse("<@U0OTHER001> <@U0BOT00001> !pause", None),
            Raw::Mention {
                user: MEMBER.into(),
                text: "<@U0OTHER001> <@U0BOT00001> !pause".into(),
                ts: "9.0".into(),
                thread_ts: None,
                files: vec![],
            },
        ),
    ];
    for (case, got, want) in cases {
        assert_eq!(got, [want], "{case}");
    }
}

#[test]
fn posts_go_to_the_direct_message_after_opening_it_once() {
    let t = opens_direct_message(Recorded::new())
        .on(
            (Method::Post, &format!("{API}/chat.postMessage")),
            200,
            &json!({"ok": true, "ts": "1795000002.000100"}),
        )
        .on(
            (
                Method::Get,
                &format!("{API}/chat.getPermalink?channel={DIRECT}&message_ts=1795000002.000100"),
            ),
            200,
            &json!({"ok": true, "permalink": "https://norsica.slack.test/p2"}),
        );
    let s = direct_slack(&t);

    let decision = s
        .post_decision(&decision(DecisionKind::Design, "The design."))
        .unwrap();
    let notice = s
        .post_notice(&Notice {
            kind: NoticeKind::ReadyToMerge,
            issue: Some("ACME-125".into()),
            text: "ACME-125 is ready to merge.".into(),
            preview: false,
            marker: None,
            thread: None,
            origin: None,
        })
        .unwrap();

    let posted_to: Vec<Value> = t
        .sent()
        .iter()
        .filter(|r| r.url.ends_with("/chat.postMessage"))
        .map(|r| r.body.clone().unwrap()["channel"].clone())
        .collect();
    assert_eq!(posted_to, [json!(DIRECT), json!(DIRECT)]);
    assert_eq!(count(&t, "conversations.open"), 1);
    assert_eq!(
        t.sent()
            .iter()
            .find(|r| r.url.ends_with("/conversations.open"))
            .unwrap()
            .body,
        Some(json!({"users": MEMBER}))
    );
    for m in [decision, notice] {
        assert_eq!(
            (m.channel.as_str(), &m.place, m.permalink.as_deref()),
            (
                DIRECT,
                &Place::DirectMessage(MEMBER.into()),
                Some("https://norsica.slack.test/p2")
            )
        );
    }
}

#[test]
fn a_direct_message_slack_will_not_open_now_is_an_error_to_retry() {
    let t = Recorded::new().on(
        (Method::Post, &format!("{API}/conversations.open")),
        200,
        &json!({"ok": false, "error": "ratelimited"}),
    );

    let err = direct_slack(&t)
        .post_decision(&decision(DecisionKind::Design, "The design."))
        .unwrap_err();

    assert_eq!(err.0, "Slack conversations.open: ratelimited");
    assert_eq!(count(&t, "chat.postMessage"), 0);
}

#[test]
fn nothing_is_written_to_a_message_in_a_place_the_factory_no_longer_talks_in() {
    let in_channel = MessageRef {
        channel: CHANNEL.into(),
        ts: "1.0".into(),
        permalink: None,
        place: Place::Channel(CHANNEL.into()),
    };
    let in_old_channel = MessageRef {
        channel: "C0OLDCHANNEL".into(),
        ts: "1.0".into(),
        permalink: None,
        place: Place::Channel("C0OLDCHANNEL".into()),
    };
    let with_another_member = MessageRef {
        channel: "D0DIRECT002".into(),
        ts: "1.0".into(),
        permalink: None,
        place: Place::DirectMessage("U0OTHER001".into()),
    };
    let t = Recorded::new();
    let (direct, channel) = (direct_slack(&t), slack(&t));
    let writes: [(&dyn Channel, &MessageRef); 3] = [
        (&direct, &in_channel),
        (&direct, &with_another_member),
        (&channel, &in_old_channel),
    ];

    for (s, m) in writes {
        let refused = [
            s.reply(m, "hello").map(drop),
            s.attach(m, &files()),
            s.mark_resolved(m, "Approved."),
            s.mark_ended(m),
        ];
        for r in refused {
            let err = r.unwrap_err();
            assert!(
                err.0
                    .ends_with("is in a place the factory no longer talks in"),
                "{}",
                err.0
            );
        }
    }
    assert!(t.sent().is_empty(), "{:?}", t.sent());
}

#[test]
fn a_notice_threads_only_into_a_message_in_the_direct_message() {
    let t = opens_direct_message(Recorded::new())
        .on(
            (Method::Post, &format!("{API}/chat.postMessage")),
            200,
            &json!({"ok": true, "ts": "1795000002.000100"}),
        )
        .on(
            (
                Method::Get,
                &format!("{API}/chat.getPermalink?channel={DIRECT}&message_ts=1795000002.000100"),
            ),
            200,
            &json!({"ok": true, "permalink": "https://norsica.slack.test/p2"}),
        );
    let s = direct_slack(&t);
    let clear = |thread: MessageRef| Notice {
        thread: Some(thread),
        ..clear_in_thread_of(CHANNEL)
    };

    s.post_notice(&clear(in_direct_message("1795000001.000100")))
        .unwrap();
    s.post_notice(&clear(MessageRef {
        channel: CHANNEL.into(),
        ts: "1795000001.000100".into(),
        permalink: None,
        place: Place::Channel(CHANNEL.into()),
    }))
    .unwrap();

    let posts: Vec<Value> = t
        .sent()
        .iter()
        .filter(|r| r.url.ends_with("/chat.postMessage"))
        .map(|r| r.body.clone().unwrap())
        .collect();
    assert_eq!(
        posts
            .iter()
            .map(|p| (p["channel"].clone(), p.get("thread_ts").cloned()))
            .collect::<Vec<_>>(),
        [
            (json!(DIRECT), Some(json!("1795000001.000100"))),
            (json!(DIRECT), None),
        ]
    );
}

#[test]
fn presses_in_the_direct_message_reach_the_daemon_as_the_owners() {
    let pressed = |action: &str, value: &str| {
        json!({"envelope_id": "env-3", "type": "interactive", "payload": {
            "type": "block_actions", "user": {"id": MEMBER},
            "channel": {"id": DIRECT}, "container": {"type": "message", "message_ts": "4.0"},
            "actions": [{"action_id": action, "value": value, "type": "button"}]
        }})
        .to_string()
    };
    let t = opens_direct_message(Recorded::new());
    let s = direct_slack(&t);
    for e in [
        pressed("preview", "ACME-125"),
        pressed("approve", "ACME-125-merge-4"),
    ] {
        s.inbox()
            .lock()
            .unwrap()
            .extend(parse_envelope(&e, DIRECT, true, BOT).events);
    }

    assert_eq!(
        s.events(),
        [
            ChannelEvent::Preview {
                issue: "ACME-125".into(),
                user: MEMBER.into(),
                at: in_direct_message("4.0"),
            },
            ChannelEvent::Action {
                decision: "ACME-125-merge-4".into(),
                button: Button::Approve,
                user: MEMBER.into(),
            },
        ]
    );
}

#[test]
fn a_command_in_the_direct_message_is_answered_in_its_thread_there() {
    let t = opens_direct_message(Recorded::new())
        .on(
            (Method::Post, &format!("{API}/chat.postMessage")),
            200,
            &json!({"ok": true, "ts": "3.5"}),
        )
        .on(
            (
                Method::Get,
                &format!("{API}/chat.getPermalink?channel={DIRECT}&message_ts=3.5"),
            ),
            200,
            &json!({"ok": true, "permalink": "https://norsica.slack.test/p3"}),
        );
    let s = direct_slack(&t);
    s.inbox()
        .lock()
        .unwrap()
        .extend(parse_envelope(&im_envelope("!pause x", "3.0", None), DIRECT, true, BOT).events);
    let events = s.events();
    let [ChannelEvent::Command { at: Some(at), .. }] = events.as_slice() else {
        panic!("not one command with a place to answer");
    };

    s.reply(at, "Paused.").unwrap();

    let post = t
        .sent()
        .into_iter()
        .find(|r| r.url.ends_with("/chat.postMessage"))
        .unwrap()
        .body
        .unwrap();
    assert_eq!(
        (&post["channel"], &post["thread_ts"]),
        (&json!(DIRECT), &json!("3.0"))
    );
}

#[test]
fn documents_are_attached_in_the_direct_messages_thread() {
    let t = two_uploads();

    direct_slack(&t)
        .attach(&in_direct_message("1.0"), &files())
        .unwrap();

    let shared = t
        .sent()
        .into_iter()
        .find(|r| r.url.ends_with("/files.completeUploadExternal"))
        .unwrap()
        .body
        .unwrap();
    assert_eq!(
        (&shared["channel_id"], &shared["thread_ts"]),
        (&json!(DIRECT), &json!("1.0"))
    );
}

#[test]
fn what_arrived_in_the_direct_message_while_no_connection_was_open_is_read_by_its_rule() {
    let history = json!({"ok": true, "messages": [
        {"type": "message", "user": MEMBER, "text": "Is ACME-3 next?", "ts": "150.0"},
        {"type": "message", "user": MEMBER, "text": "!pause lunch", "ts": "140.0"}
    ]});
    let t = Recorded::new().on(
        (
            Method::Get,
            &format!("{API}/conversations.history?channel={DIRECT}&limit=200"),
        ),
        200,
        &history,
    );
    let api = WebApi {
        transport: &&t,
        base: API,
        bot_token: "xoxb-fixture-0001",
    };

    let missed = catch_up(
        &api,
        Conversation {
            id: DIRECT,
            direct: true,
        },
        BOT,
        "100.000000",
    )
    .unwrap();

    assert_eq!(
        missed,
        [
            Raw::Command {
                name: "pause".into(),
                args: "lunch".into(),
                user: MEMBER.into(),
                ts: "140.0".into(),
                thread_ts: None,
            },
            Raw::Mention {
                user: MEMBER.into(),
                text: "Is ACME-3 next?".into(),
                ts: "150.0".into(),
                thread_ts: None,
                files: vec![],
            },
        ]
    );
}

const DIRECT_MESSAGE_SCOPES: &str =
    "chat:write,files:read,files:write,im:history,im:write,reactions:write,users:read";

/// Slack's answers for the direct message's check, with the bot token holding `scopes`.
fn direct_check_routes(scopes: &str) -> Recorded {
    opens_direct_message(Recorded::new().on_with(
        (Method::Post, &format!("{API}/auth.test")),
        &[("x-oauth-scopes", scopes)],
        &json!({"ok": true, "user_id": BOT}),
    ))
    .on(
        (Method::Get, &format!("{API}/users.info?user={MEMBER}")),
        200,
        &json!({"ok": true, "user": {"name": "kai", "real_name": "Kai Moreno"}}),
    )
    .on(
        (Method::Get, &format!("{API}/users.info?user={BOT}")),
        200,
        &json!({"ok": true, "user": {"name": "oven_spring", "real_name": "Oven Spring",
                 "profile": {"display_name": "Oven Spring"}}}),
    )
    .on(
        (Method::Post, &format!("{API}/apps.connections.open")),
        200,
        &json!({"ok": true, "url": "wss://wss.slack.test/link"}),
    )
}

#[test]
fn the_direct_messages_check_confirms_the_scopes_the_member_the_direct_message_and_socket_mode() {
    let t = direct_check_routes(&format!(" {} ", DIRECT_MESSAGE_SCOPES.replace(',', ", ")));

    assert_eq!(
        direct_slack(&t).check_setup("xapp-fixture-0001", MEMBER),
        Ok("Connected as Oven Spring. It talks with Kai Moreno in a direct message.".into())
    );
    assert_eq!(count(&t, "conversations.open"), 1);
    assert_eq!(count(&t, "conversations.history"), 0);
}

#[test]
fn the_direct_messages_check_refuses_a_token_without_its_scopes_before_any_further_call() {
    let cannot = SlackRefusal {
        part: SlackPart::DirectMessage,
        why: "The app cannot message you directly. Paste the manifest for a direct message into the app and reinstall it.".into(),
    };
    for scopes in [
        "files:read,files:write,im:history,im:write,reactions:write,users:read",
        "",
        "channels:history,files:read,files:write,im:history,im:write,reactions:write,users:read",
        // The list before reading images: an app installed from it is asked to reinstall.
        "chat:write,files:write,im:history,im:write,reactions:write,users:read",
    ] {
        let t = direct_check_routes(scopes);

        let checked = direct_slack(&t).check_setup("xapp-fixture-0001", MEMBER);

        assert_eq!(checked, Err(cannot.clone()), "{scopes}");
        assert_eq!(calls(&t), [format!("POST {API}/auth.test")], "{scopes}");
    }
}

#[test]
fn the_direct_messages_check_refuses_a_token_that_still_has_channel_scopes() {
    for extra in ["channels:history", "groups:history", "app_mentions:read"] {
        let t = direct_check_routes(&format!("{DIRECT_MESSAGE_SCOPES},{extra}"));

        assert_eq!(
            direct_slack(&t).check_setup("xapp-fixture-0001", MEMBER),
            Err(SlackRefusal {
                part: SlackPart::ChannelScopes,
                why: "This token still has the app's channel permissions. Slack keeps them until the app is removed: remove the app from your workspace, install it again and enter the new bot token.".into(),
            }),
            "{extra}"
        );
    }
}

#[test]
fn the_direct_messages_check_names_the_member_the_direct_message_or_the_token_slack_refused() {
    let refused = |error: &str| json!({"ok": false, "error": error});
    let cases = [
        (
            Recorded::new().on(
                (Method::Post, &format!("{API}/auth.test")),
                200,
                &refused("invalid_auth"),
            ),
            SlackRefusal {
                part: SlackPart::BotToken,
                why: "Slack refused the bot token (Slack auth.test: invalid_auth).".into(),
            },
        ),
        (
            Recorded::new()
                .on(
                    (Method::Get, &format!("{API}/users.info?user={MEMBER}")),
                    200,
                    &refused("user_not_found"),
                )
                .on_with(
                    (Method::Post, &format!("{API}/auth.test")),
                    &[("x-oauth-scopes", DIRECT_MESSAGE_SCOPES)],
                    &json!({"ok": true, "user_id": BOT}),
                ),
            SlackRefusal {
                part: SlackPart::Member,
                why: format!("Slack has no member {MEMBER} (Slack users.info: user_not_found)."),
            },
        ),
        (
            Recorded::new()
                .on(
                    (Method::Post, &format!("{API}/conversations.open")),
                    200,
                    &refused("cannot_dm_bot"),
                )
                .on_with(
                    (Method::Post, &format!("{API}/auth.test")),
                    &[("x-oauth-scopes", DIRECT_MESSAGE_SCOPES)],
                    &json!({"ok": true, "user_id": BOT}),
                )
                .on(
                    (Method::Get, &format!("{API}/users.info?user={MEMBER}")),
                    200,
                    &json!({"ok": true, "user": {"name": "kai"}}),
                ),
            SlackRefusal {
                part: SlackPart::DirectMessage,
                why: "The app cannot message you directly. Paste the manifest for a direct message into the app and reinstall it.".into(),
            },
        ),
        (
            Recorded::new()
                .on(
                    (Method::Post, &format!("{API}/apps.connections.open")),
                    200,
                    &refused("invalid_auth"),
                )
                .on(
                    (Method::Post, &format!("{API}/conversations.open")),
                    200,
                    &json!({"ok": true, "channel": {"id": DIRECT}}),
                )
                .on_with(
                    (Method::Post, &format!("{API}/auth.test")),
                    &[("x-oauth-scopes", DIRECT_MESSAGE_SCOPES)],
                    &json!({"ok": true, "user_id": BOT}),
                )
                .on(
                    (Method::Get, &format!("{API}/users.info?user={MEMBER}")),
                    200,
                    &json!({"ok": true, "user": {"name": "kai"}}),
                ),
            SlackRefusal {
                part: SlackPart::AppToken,
                why: "Slack refused the app-level token (invalid_auth).".into(),
            },
        ),
    ];
    for (t, refusal) in cases {
        assert_eq!(
            direct_slack(&t).check_setup("xapp-fixture-0001", MEMBER),
            Err(refusal)
        );
    }
}

// =============================================================================================
// GH-163: the images an owner's message carries, and the scope to read them
// =============================================================================================
//
// Test skeleton (GH-163). Governing design: `docs/design/slack-reply-images-design.md`
// (Acceptance Criteria "Images reach the agents" fifth and seventh bullets, "Failures" first and
// second bullets, "Permissions"; Verification Strategy, Verification method and Early
// Verification Point). PRDs: `docs/prd/owner-decisions-in-slack-prd.md` AC-110, AC-035;
// `docs/prd/install-and-set-up-prd.md` AC-107.
//
// Tests C1 and C2 are added in the adapter task (design Implementation Order step 2); the
// manifest and setup-check changes in the manifests task (step 4). Harness: the real `Slack`
// adapter, `parse_envelope` / `catch_up` and `Slack::image` over `Recorded` (Slack's documented
// file object and download answers); no live workspace. Fixture file objects carry `id`,
// `mimetype`, `mode`, `size`, `url_private` and `url_private_download`, as Slack documents.
//
// Test C1. AC-110 (design AC "Images reach the agents" fifth and seventh bullets; FR1 listing).
// Test C2. AC-110, finding I002 (design AC "Failures" first and second bullets; Data Contracts
// `Channel::image`).

const MIB: u64 = 1024 * 1024;

/// A file object as Slack documents it, hosted by Slack unless `mode` says otherwise.
fn file_object(id: &str, mimetype: &str, size: u64, url_private: &str) -> Value {
    json!({"id": id, "name": format!("{id}.bin"), "mimetype": mimetype, "mode": "hosted",
           "size": size, "url_private": url_private,
           "url_private_download": format!("{url_private}?download=1")})
}

fn hosted_url(id: &str, name: &str) -> String {
    format!("https://files.slack.com/files-pri/T0TEAM0001-{id}/{name}")
}

fn png_object(id: &str, size: u64) -> Value {
    file_object(id, "image/png", size, &hosted_url(id, "shot.png"))
}

fn listed(id: &str, name: &str) -> ChannelFile {
    ChannelFile {
        id: id.into(),
        url: hosted_url(id, name),
    }
}

/// The files of one message: a PNG of exactly 20 MiB, then every kind of file the agents cannot
/// open or the token must not reach, then an in-range JPEG.
fn mixed_files() -> Value {
    let mut external = png_object("F0EXTERNAL", MIB);
    external["mode"] = json!("external");
    json!([
        png_object("F0PNG00001", 20 * MIB),
        file_object(
            "F0HEIC0001",
            "image/heic",
            MIB,
            &hosted_url("F0HEIC0001", "photo.heic")
        ),
        file_object(
            "F0PDF00001",
            "application/pdf",
            MIB,
            &hosted_url("F0PDF00001", "spec.pdf")
        ),
        png_object("F0BIGPNG01", 20 * MIB + 1),
        external,
        file_object(
            "F0EVILHOST",
            "image/png",
            MIB,
            "https://files.slack.com.evil.test/files-pri/T0TEAM0001-F0EVILHOST/shot.png"
        ),
        file_object(
            "F0PLAINHTT",
            "image/png",
            MIB,
            "http://files.slack.com/files-pri/T0TEAM0001-F0PLAINHTT/shot.png"
        ),
        file_object(
            "F0JPEG0001",
            "image/jpeg",
            2 * MIB,
            &hosted_url("F0JPEG0001", "photo.jpg")
        ),
    ])
}

fn mixed_listed() -> Vec<ChannelFile> {
    vec![
        listed("F0PNG00001", "shot.png"),
        listed("F0JPEG0001", "photo.jpg"),
    ]
}

fn files_of(raw: &[Raw]) -> Vec<Vec<ChannelFile>> {
    raw.iter()
        .map(|r| match r {
            Raw::Message { files, .. } | Raw::Mention { files, .. } => files.clone(),
            other @ (Raw::Command { .. } | Raw::Action { .. }) => {
                panic!("not a message: {other:?}")
            }
        })
        .collect()
}

fn no_file_request(t: &Recorded) -> bool {
    t.sent().iter().all(|r| !r.url.contains("files.slack.com"))
}

#[test]
fn a_message_lists_only_the_slack_hosted_images_agents_can_open_by_their_url_private() {
    let channel_message = |subtype: Option<&str>, files: Value| {
        let mut e = json!({"type": "message", "channel": CHANNEL, "user": "U1",
                           "text": "Like this.", "ts": "2.0", "thread_ts": "1.0", "files": files});
        if let Some(subtype) = subtype {
            e["subtype"] = json!(subtype);
        }
        parse_envelope(&message_envelope(&e), CHANNEL, false, BOT).events
    };

    for subtype in [None, Some("file_share")] {
        assert_eq!(
            files_of(&channel_message(
                subtype,
                json!([png_object("F0PNG00001", 20 * MIB)])
            )),
            [vec![listed("F0PNG00001", "shot.png")]],
            "a PNG of exactly 20 MiB, subtype {subtype:?}"
        );
    }
    for excluded in &mixed_files().as_array().unwrap()[1..7] {
        assert_eq!(
            files_of(&channel_message(None, json!([excluded]))),
            [Vec::<ChannelFile>::new()],
            "not listed: {excluded}"
        );
    }
    assert_eq!(
        files_of(&channel_message(Some("file_share"), mixed_files())),
        [mixed_listed()],
        "every listable image, in Slack's order"
    );

    let mention = json!({"type": "app_mention", "channel": CHANNEL, "user": "U1",
                         "text": "<@U0BOT00001> like this", "ts": "3.0", "files": mixed_files()});
    assert_eq!(
        files_of(&parse_envelope(&message_envelope(&mention), CHANNEL, false, BOT).events),
        [mixed_listed()],
        "a mention"
    );

    let mut im = json!({"type": "message", "subtype": "file_share", "channel": DIRECT,
                        "channel_type": "im", "user": MEMBER, "text": "", "ts": "4.0",
                        "files": mixed_files()});
    assert_eq!(
        files_of(&parse_envelope(&message_envelope(&im), DIRECT, true, BOT).events),
        [mixed_listed()],
        "a top-level message in the direct message"
    );
    im["thread_ts"] = json!("1.0");
    assert_eq!(
        files_of(&parse_envelope(&message_envelope(&im), DIRECT, true, BOT).events),
        [mixed_listed()],
        "a reply in the direct message"
    );

    let history = json!({"ok": true, "messages": [
        {"type": "message", "user": "U1", "text": "", "ts": "150.0", "files": mixed_files()},
        {"type": "message", "bot_id": "B1", "text": "ACME-2: which layout?", "ts": "50.0",
         "reply_count": 1, "latest_reply": "120.0"}
    ]});
    let replies = json!({"ok": true, "messages": [
        {"type": "message", "bot_id": "B1", "text": "ACME-2: which layout?", "ts": "50.0"},
        {"type": "message", "user": "U1", "text": "This one.", "ts": "120.0", "thread_ts": "50.0",
         "files": mixed_files()}
    ]});
    let t = Recorded::new()
        .on(
            (Method::Get, &format!("{API}/conversations.history?channel={CHANNEL}&limit=200")),
            200,
            &history,
        )
        .on(
            (Method::Get, &format!("{API}/conversations.replies?channel={CHANNEL}&ts=50.0&oldest=100.000000&limit=200")),
            200,
            &replies,
        );
    let api = WebApi {
        transport: &&t,
        base: API,
        bot_token: "xoxb-fixture-0001",
    };
    let missed = catch_up(
        &api,
        Conversation {
            id: CHANNEL,
            direct: false,
        },
        BOT,
        "100.000000",
    )
    .unwrap();
    assert_eq!(
        files_of(&missed),
        [mixed_listed(), mixed_listed()],
        "read back from replies and history"
    );
    assert!(no_file_request(&t), "catch-up requests no file");
}

#[test]
fn the_daemon_receives_a_messages_listed_images_on_its_reply_or_said() {
    let decision_root = json!([{"ts": "1.0", "metadata": {"event_type": "ovenspring_decision",
                                "event_payload": {"id": "ACME-123-spec-2"}}}]);
    // A thread the factory started that asks no decision: replies continue a conversation.
    let conversation_root = json!([{"type": "message", "bot_id": "B0BOT00001", "user": BOT,
                                    "text": "the factory", "ts": "5.0"}]);
    let t = Recorded::new()
        .on(
            (Method::Get, &root_lookup("1.0")),
            200,
            &history(&decision_root),
        )
        .on(
            (Method::Get, &root_lookup("5.0")),
            200,
            &history(&conversation_root),
        )
        .on(
            (Method::Post, &format!("{API}/auth.test")),
            200,
            &json!({"ok": true, "user_id": BOT}),
        );
    let s = slack(&t);
    let reply = json!({"type": "message", "subtype": "file_share", "channel": CHANNEL,
                       "user": "U1", "text": "", "ts": "2.0", "thread_ts": "1.0",
                       "files": mixed_files()});
    let mention = json!({"type": "app_mention", "channel": CHANNEL, "user": "U1",
                         "text": "<@U0BOT00001> like this", "ts": "3.0", "files": mixed_files()});
    let continued = json!({"type": "message", "subtype": "file_share", "channel": CHANNEL,
                           "user": "U1", "text": "and this", "ts": "6.0", "thread_ts": "5.0",
                           "files": mixed_files()});
    for e in [reply, mention, continued] {
        s.inbox()
            .lock()
            .unwrap()
            .extend(parse_envelope(&message_envelope(&e), CHANNEL, false, BOT).events);
    }

    let files: Vec<(&str, Vec<ChannelFile>)> = s
        .events()
        .into_iter()
        .map(|e| match e {
            ChannelEvent::Reply { files, .. } => ("reply", files),
            ChannelEvent::Said {
                files, root: None, ..
            } => ("mention", files),
            ChannelEvent::Said {
                files,
                root: Some(_),
                ..
            } => ("conversation reply", files),
            other @ (ChannelEvent::Action { .. }
            | ChannelEvent::Preview { .. }
            | ChannelEvent::Command { .. }) => panic!("unexpected {other:?}"),
        })
        .collect();

    assert_eq!(
        files,
        [
            ("reply", mixed_listed()),
            ("mention", mixed_listed()),
            ("conversation reply", mixed_listed())
        ]
    );
    assert!(no_file_request(&t), "taking events requests no file");
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01";
const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00\x01";
const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00";
const WEBP: &[u8] = b"RIFF\x24\x00\x00\x00WEBPVP8 \x18\x00\x00\x00";
const SIGN_IN: &[u8] = b"<!DOCTYPE html><html><body>Sign in to Slack</body></html>";

#[test]
fn image_downloads_url_private_with_the_bearer_token_and_accepts_it_by_its_leading_bytes() {
    let file = listed("F0PNG00001", "shot.png");
    let served = |content_type: &str, body: &[u8]| {
        Recorded::new().on_bytes(
            (Method::Get, &file.url),
            &[("content-type", content_type)],
            body,
        )
    };
    let image = |content_type: &str, bytes: &[u8]| {
        Some(Image {
            content_type: content_type.into(),
            bytes: bytes.to_vec(),
        })
    };
    let cases = [
        (
            "PNG as a forced download",
            served("application/force-download", PNG),
            image("image/png", PNG),
        ),
        (
            "PNG as image/png",
            served("image/png", PNG),
            image("image/png", PNG),
        ),
        (
            "JPEG",
            served("application/octet-stream", JPEG),
            image("image/jpeg", JPEG),
        ),
        (
            "GIF",
            served("application/octet-stream", GIF),
            image("image/gif", GIF),
        ),
        (
            "WebP",
            served("application/octet-stream", WEBP),
            image("image/webp", WEBP),
        ),
        (
            "a sign-in page",
            served("text/html; charset=utf-8", SIGN_IN),
            None,
        ),
        // An image body, so only the status can refuse it.
        ("403", served("image/png", PNG).status(403), None),
    ];
    for (case, t, expected) in cases {
        let got = slack(&t).image(&file);

        assert_eq!(got.as_ref().ok(), expected.as_ref(), "{case}: {got:?}");
        assert_eq!(
            t.sent(),
            [Request {
                method: Method::Get,
                url: file.url.clone(),
                headers: vec![("authorization".into(), "Bearer xoxb-fixture-0001".into())],
                body: None,
                raw: None,
                limit: Some(20 * MIB),
            }],
            "{case}: one bearer GET of url_private, read to at most 20 MiB"
        );
    }
}
