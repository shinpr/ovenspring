//! The owner's channel and the tracker as the tests play them: what the factory sent or asked is
//! kept, and the events and issues a test gives are handed out.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex};

use ovenspring_integrations::channel::{
    Channel, ChannelError, ChannelEvent, DecisionRequest, MessageRef, Notice,
};
use ovenspring_integrations::http::{HttpError, Response, Unanswered};
use ovenspring_integrations::tracker::{Tracker, TrackerImage, TrackerIssue, TrackerState};

/// The tests' configured channel: a message posted elsewhere is a former place's.
use super::slack_stub::CHANNEL;

/// What a [`RecordingChannel`] was asked to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    Decision(DecisionRequest),
    Notice(Notice),
    Reply {
        thread: String,
        text: String,
    },
    /// One `attach` call: the thread and every `(file name, content)` it shared together.
    Attached {
        thread: String,
        files: Vec<(String, String)>,
    },
    Resolved {
        ts: String,
        resolution: String,
    },
    Ended {
        ts: String,
    },
    Told {
        user: String,
        text: String,
    },
}

/// A channel that keeps what is sent and hands out events a test queues.
#[derive(Default)]
pub struct RecordingChannel {
    sent: Mutex<Vec<Sent>>,
    /// The message each send was answered with, in the order of `sent`.
    messages: Mutex<Vec<MessageRef>>,
    queued: Mutex<VecDeque<ChannelEvent>>,
    /// Owner messages a test has written, which number their `ts`.
    written: AtomicU32,
}

impl RecordingChannel {
    pub fn sent(&self) -> Vec<Sent> {
        self.sent.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn push_event(&self, e: ChannelEvent) {
        if let Ok(mut q) = self.queued.lock() {
            q.push_back(e);
        }
    }

    /// The message the latest send `matching` was answered with.
    pub fn message_of(&self, matching: impl Fn(&Sent) -> bool) -> Option<MessageRef> {
        let sent = self.sent();
        let messages = self.messages.lock().map(|m| m.clone()).unwrap_or_default();
        sent.iter()
            .zip(messages)
            .filter(|(s, _)| matching(s))
            .map(|(_, m)| m)
            .last()
    }

    /// A `ts` for a message the owner writes, unlike any other in the channel.
    pub fn owner_ts(&self) -> String {
        let n = self.written.fetch_add(1, Ordering::Relaxed);
        format!("{}.{:06}", unix_seconds(), 500_000 + n)
    }

    /// The owner `user`'s reply `text` in the thread of decision `decision`'s latest message.
    pub fn reply_to(&self, decision: &str, text: &str, user: &str) -> ChannelEvent {
        let thread = self
            .message_of(|s| matches!(s, Sent::Decision(d) if d.id == decision))
            .unwrap_or_else(|| panic!("{decision} was not delivered"));
        ChannelEvent::Reply {
            decision: decision.into(),
            text: text.into(),
            user: user.into(),
            thread,
            ts: self.owner_ts(),
        }
    }

    fn record(&self, s: Sent) -> MessageRef {
        let mut sent = self
            .sent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        sent.push(s);
        let message = MessageRef {
            channel: CHANNEL.into(),
            // A Slack `ts` is the Unix time it was taken: reminders count their cadence from it.
            ts: format!("{}.{:06}", unix_seconds(), sent.len()),
            permalink: Some(format!(
                "https://slack.test/archives/{CHANNEL}/p{}",
                sent.len()
            )),
            place: ovenspring_integrations::channel::Place::Channel(CHANNEL.into()),
        };
        self.messages
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(message.clone());
        message
    }
}

impl Channel for RecordingChannel {
    fn post_decision(&self, d: &DecisionRequest) -> Result<MessageRef, ChannelError> {
        Ok(self.record(Sent::Decision(d.clone())))
    }

    fn post_notice(&self, n: &Notice) -> Result<MessageRef, ChannelError> {
        Ok(self.record(Sent::Notice(n.clone())))
    }

    fn reply(&self, thread: &MessageRef, text: &str) -> Result<MessageRef, ChannelError> {
        Ok(self.record(Sent::Reply {
            thread: thread.ts.clone(),
            text: text.into(),
        }))
    }

    fn attach(&self, thread: &MessageRef, files: &[(String, String)]) -> Result<(), ChannelError> {
        self.record(Sent::Attached {
            thread: thread.ts.clone(),
            files: files.to_vec(),
        });
        Ok(())
    }

    fn tell(&self, user: &str, text: &str) -> Result<(), ChannelError> {
        self.record(Sent::Told {
            user: user.into(),
            text: text.into(),
        });
        Ok(())
    }

    fn mark_resolved(&self, m: &MessageRef, resolution: &str) -> Result<(), ChannelError> {
        self.record(Sent::Resolved {
            ts: m.ts.clone(),
            resolution: resolution.into(),
        });
        Ok(())
    }

    fn mark_ended(&self, m: &MessageRef) -> Result<(), ChannelError> {
        self.record(Sent::Ended { ts: m.ts.clone() });
        Ok(())
    }

    fn events(&self) -> Vec<ChannelEvent> {
        self.queued
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A tracker that serves the issues a test gives it and keeps what it was asked to do.
#[derive(Default)]
pub struct RecordingTracker {
    pub calls: Mutex<Vec<(String, String)>>,
    pub issues: Mutex<Vec<TrackerIssue>>,
    /// While set, reading the open issues fails as if the tracker could not be reached.
    pub unreachable: std::sync::atomic::AtomicBool,
    /// While set, reading the open issues is refused, as with a revoked key.
    pub refused: std::sync::atomic::AtomicBool,
    /// How `image` answers each link; a link without an answer is refused with 404.
    pub image_answers: Mutex<HashMap<String, ImageAnswer>>,
    /// Every `image` request, recorded as it arrives, before any hold.
    pub image_calls: Mutex<Vec<TrackerImage>>,
    /// Links whose `image` request waits until the test releases it.
    held_images: Mutex<HashSet<String>>,
    released: Condvar,
}

/// How [`RecordingTracker`] answers an `image` request.
#[derive(Debug, Clone)]
pub enum ImageAnswer {
    /// A 200 answer with this `content-type` and these bytes.
    Served {
        content_type: String,
        bytes: Vec<u8>,
    },
    /// The tracker refuses with this HTTP status.
    Refused(u16),
}

impl RecordingTracker {
    pub fn calls(&self) -> Vec<(String, String)> {
        self.calls.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// Answers `image` for `link` with `answer` from now on.
    pub fn answer_image(&self, link: &str, answer: ImageAnswer) {
        self.image_answers
            .lock()
            .unwrap()
            .insert(link.to_owned(), answer);
    }

    /// The next `image` requests for `link` wait until [`Self::release_image`], or at most
    /// [`super::PATIENCE`].
    pub fn hold_image(&self, link: &str) {
        self.held_images.lock().unwrap().insert(link.to_owned());
    }

    /// Lets the waiting and later `image` requests for `link` answer.
    pub fn release_image(&self, link: &str) {
        self.held_images.lock().unwrap().remove(link);
        self.released.notify_all();
    }

    pub fn image_calls(&self) -> Vec<TrackerImage> {
        self.image_calls.lock().unwrap().clone()
    }

    fn record(&self, key: &str, what: String) {
        if let Ok(mut c) = self.calls.lock() {
            c.push((key.to_owned(), what));
        }
    }
}

impl Tracker for RecordingTracker {
    fn open_issues(&self) -> Result<Vec<TrackerIssue>, HttpError> {
        if self.unreachable.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(HttpError::transient(
                Unanswered::NoConnection,
                "connection timed out".into(),
            ));
        }
        if self.refused.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(HttpError::Status {
                method: "POST",
                url: "https://api.linear.app/graphql".into(),
                status: 401,
                message: "Authentication required".into(),
            });
        }
        Ok(self.issues.lock().map(|i| i.clone()).unwrap_or_default())
    }

    fn comment(&self, key: &str, body: &str) -> Result<(), HttpError> {
        self.record(key, format!("comment: {body}"));
        Ok(())
    }

    fn start(&self, key: &str) -> Result<(), HttpError> {
        self.record(key, "start".into());
        Ok(())
    }

    fn set_state(&self, key: &str, state: TrackerState) -> Result<(), HttpError> {
        self.record(key, format!("state: {state:?}"));
        Ok(())
    }

    fn image(&self, image: &TrackerImage) -> Result<Response, HttpError> {
        self.image_calls.lock().unwrap().push(image.clone());
        // A hold ends after PATIENCE, so a daemon that waits on the request fails its test's
        // assertions instead of hanging it.
        let held = self.held_images.lock().unwrap();
        drop(
            self.released
                .wait_timeout_while(held, super::PATIENCE, |held| held.contains(&image.link))
                .unwrap(),
        );
        let answer = self.image_answers.lock().unwrap().get(&image.link).cloned();
        match answer {
            Some(ImageAnswer::Served {
                content_type,
                bytes,
            }) => Ok(Response {
                status: 200,
                headers: vec![("content-type".into(), content_type)],
                body: bytes,
            }),
            Some(ImageAnswer::Refused(status)) => Err(refused_image(image, status)),
            None => Err(refused_image(image, 404)),
        }
    }
}

fn refused_image(image: &TrackerImage, status: u16) -> HttpError {
    HttpError::Status {
        method: "GET",
        url: image.link.clone(),
        status,
        message: "refused by the test".into(),
    }
}
