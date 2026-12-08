//! The owner's conversations with the lead in Slack. A thread is one when the owner mentions the
//! bot, or replies under a factory message they may discuss: a preparation notice, a proposal with
//! no issue, a ready-to-merge notice, or a decision that takes no text or is settled. The lead
//! takes the owner's messages one at a time, in order: its turn replies, or chooses an action the
//! daemon carries out and then reports in the thread (`corrections`).
//!
//! A conversation is kept in the isolated directory: the owner messages and the chosen action in
//! it are what the daemon later carries out as the owner's, so no agent may write them. The lead
//! reads the thread from its item.

use std::path::Path;

use ovenspring_core::config::Role;
use ovenspring_core::item::{Front, Item, Status};
use ovenspring_core::output::{ConversationOutput, StepOutput};
use ovenspring_core::step::Step;
use ovenspring_integrations::channel::{
    ChannelFile, MessageRef, NoticeKind, Place, Subject, ThreadRoot,
};
use ovenspring_store::item_name;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::corrections::{Effect, Exposed};
use crate::{Daemon, DaemonError};

/// Who said what in a conversation's thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    /// The owner's Slack user id, [`LEAD`], or [`FACTORY`].
    pub who: String,
    pub text: String,
    pub at: String,
    /// The Slack message, for the owner's: what names the message a turn handles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ts: Option<String>,
    /// Set on the lead's reply and the factory's report until Slack confirms it: each is recorded
    /// before it is sent, and sent until it arrives.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undelivered: bool,
}

pub(crate) const LEAD: &str = "lead";
/// The factory's own report of what it did with an owner's message.
pub(crate) const FACTORY: &str = "factory";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation {
    pub channel: String,
    /// The thread's root message.
    pub thread: String,
    /// The place the thread is in; absent in a record written before places existed, which was
    /// in its channel (`Conversation::place`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// What the thread is about, when it started under a factory message about an issue or a
    /// sprint. An issue's finished work waits while the lead takes a message in its thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<Subject>,
    /// The factory message the thread started under, as the owner read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<Root>,
    pub turns: Vec<Turn>,
    /// The lead's item taking the owner's message `turns[asked - 1]`, while it is on the board.
    pub item: Option<String>,
    /// How many turns are taken or being taken: the owner's messages after them wait their turn.
    pub asked: usize,
    /// What the item on the board may act on, as the daemon showed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposed: Option<Exposed>,
    /// The action the lead chose, from before it changes anything until it has been carried out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
}

/// The factory message a thread started under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Root {
    pub text: String,
    /// When it was posted.
    pub at: String,
}

impl Conversation {
    /// The place the thread is in.
    pub(crate) fn place(&self) -> Place {
        self.place
            .clone()
            .unwrap_or_else(|| Place::Channel(self.channel.clone()))
    }

    /// Records the factory's report of what it did with the message just taken, to be sent.
    pub(crate) fn report(&mut self, text: &str) {
        self.say(FACTORY, text);
    }

    /// Records `who`'s turn on the message just taken, after it in the thread, to be sent.
    fn say(&mut self, who: &str, text: &str) {
        self.turns.insert(
            self.asked,
            Turn {
                who: who.into(),
                text: text.into(),
                at: jiff::Timestamp::now().to_string(),
                ts: None,
                undelivered: true,
            },
        );
        self.asked += 1;
    }

    /// Whether the lead is on the owner's next message, or it waits for a turn: an issue the
    /// thread is about holds its finished work meanwhile.
    pub(crate) fn taking_a_turn(&self) -> bool {
        self.item.is_some() || self.effect.is_some() || self.turns.len() > self.asked
    }
}

fn path(thread: &str) -> String {
    format!("conversations/{thread}.json")
}

/// What a thread under a factory message is about, for the conversation it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Opening {
    pub subject: Subject,
    pub text: String,
}

/// A message the owner sent outside any decision's text answer. `ts` is the message's own.
#[derive(Clone, Copy)]
pub(crate) struct Said<'a> {
    pub text: &'a str,
    pub user: &'a str,
    pub thread: &'a MessageRef,
    pub ts: &'a str,
    pub mentioned: bool,
    /// What the thread is about, when it is under a factory message the owner may discuss.
    pub opening: Option<&'a Opening>,
    /// The images the channel listed on the message, requested only once it is taken in.
    pub files: &'a [ChannelFile],
}

/// The notices whose threads are the owner's to discuss; the others report on the factory itself.
fn discussed(kind: NoticeKind) -> bool {
    match kind {
        NoticeKind::Preparation | NoticeKind::WaitingForIssues | NoticeKind::ReadyToMerge => true,
        NoticeKind::Paused | NoticeKind::ErrorStarted | NoticeKind::ErrorCleared => false,
    }
}

impl Daemon {
    /// What the thread under `root` is about, when the root is a message of this factory's the
    /// owner may discuss: one carrying this factory's origin. One posted without an origin is
    /// discussed through a mention.
    pub(crate) fn opening(&self, root: Option<&ThreadRoot>) -> Option<Opening> {
        let root = root?;
        let (kind, origin) = root.notice.as_ref()?;
        let ours = self.factory.as_deref() == Some(origin.factory.as_str());
        (ours && discussed(*kind)).then(|| Opening {
            subject: origin.subject.clone(),
            text: root.text.clone(),
        })
    }

    /// Starts a conversation from a mention or a reply under a factory message the owner may
    /// discuss, or continues the one its thread holds; anything else said in the channel is not
    /// the factory's business.
    pub(crate) fn on_said(&self, said: &Said<'_>) -> Result<(), DaemonError> {
        if !self.is_owner(said.user) {
            return self.event(&json!({"event": "ignored-message", "user": said.user}));
        }
        let known: Option<Conversation> = self.store.read_isolated(&path(&said.thread.ts))?;
        let mut c = match known {
            Some(c) => c,
            None if said.mentioned || said.opening.is_some() => {
                let root = said.opening.map(|opening| Root {
                    text: opening.text.clone(),
                    at: crate::owner::delivered_at(&said.thread.ts)
                        .map(|t| t.to_string())
                        .unwrap_or_default(),
                });
                Conversation {
                    channel: said.thread.channel.clone(),
                    thread: said.thread.ts.clone(),
                    place: Some(said.thread.place.clone()),
                    subject: said.opening.map(|o| o.subject.clone()),
                    root,
                    turns: Vec::new(),
                    item: None,
                    asked: 0,
                    exposed: None,
                    effect: None,
                }
            }
            None => return Ok(()),
        };
        // Slack can hand a message over again, as when it is read again after a restart.
        if c.turns.iter().any(|t| t.ts.as_deref() == Some(said.ts)) {
            return Ok(());
        }
        let Some(text) = self.owner_text(said)? else {
            return Ok(());
        };
        c.turns.push(Turn {
            who: said.user.into(),
            text,
            at: jiff::Timestamp::now().to_string(),
            ts: Some(said.ts.into()),
            undelivered: false,
        });
        if c.item.is_none() && c.effect.is_none() {
            self.file_turn(&mut c)?;
        }
        self.save_conversation(&c)
    }

    pub(crate) fn save_conversation(&self, c: &Conversation) -> Result<(), DaemonError> {
        self.store.write_isolated(&path(&c.thread), c)?;
        Ok(())
    }

    /// Files the lead's turn on the owner's next message, `turns[asked]`, with the turns before it
    /// as context; nothing when no message waits.
    pub(crate) fn file_turn(&self, c: &mut Conversation) -> Result<(), DaemonError> {
        let Some(message) = c.turns.get(c.asked).cloned() else {
            return Ok(());
        };
        // The thread and the turn's place name each item, so a thread's turns sort in the order
        // taken.
        let name = self.new_item_name(&format!(
            "conversation-{}-{}",
            c.thread.replace('.', "-"),
            c.asked
        ));
        // What the owner sees on the dashboard at this turn.
        let now = self.store.write_record(
            &format!("sources/conversations/{name}-now.json"),
            &crate::overview::of_repo(&self.store, &self.paths.repo)?,
        )?;
        let exposed = self.expose(
            c.subject.as_ref(),
            &c.thread,
            message.ts.as_deref().unwrap_or_default(),
        )?;
        let targets = self.write_source(
            &format!("conversations/{name}-targets.json"),
            serde_json::to_string_pretty(&exposed.shown()).unwrap_or_default(),
        )?;
        let mut thread = Vec::new();
        if let Some(root) = &c.root {
            thread.push(format!(
                "**The factory's message the thread started under**, {}:\n\n{}",
                root.at, root.text
            ));
        }
        thread.extend(c.turns.iter().take(c.asked).map(turn_text));
        let item = Item {
            front: Front {
                step: Step::Conversation,
                to: Role::Lead,
                status: Status::Open,
                issue: None,
                sprint: None,
                round: None,
                unit: None,
                refs: vec![now.display().to_string(), targets],
                out: self.store.output_path(&name).display().to_string(),
                prepare: false,
                resume: None,
            },
            body: format!(
                "Take your turn on the owner's message under Message; the thread before it is context.\n\n## Thread\n\n{}\n\n## Message\n\nChannel {}, thread {}, message {}, from the owner <@{}> at {}:\n\n{}\n\n## Result\n",
                if thread.is_empty() {
                    "(The message starts the thread.)".to_owned()
                } else {
                    thread.join("\n\n")
                },
                c.channel,
                c.thread,
                message.ts.as_deref().unwrap_or_default(),
                message.who,
                message.at,
                message.text,
            ),
        };
        self.store.file_item(&name, &item)?;
        c.item = Some(name.clone());
        c.asked += 1;
        c.exposed = Some(exposed);
        self.event(&json!({"event": "filed", "conversation": c.thread, "item": name, "step": Step::Conversation}))
    }

    /// Takes the lead's finished turn: its reply, or the report of its action, is recorded and
    /// then sent in the thread, and the owner's next message, if one waits, gets its turn. The item
    /// leaves the board only once the conversation records the turn taken: until then, a stop
    /// leaves the finished item to be taken again.
    pub(crate) fn consume_conversation_item(
        &mut self,
        file: &Path,
        item: &Item,
    ) -> Result<(), DaemonError> {
        let name = item_name(file);
        let output = match item.front.status {
            Status::Done => match self.read_output(item)? {
                Some(StepOutput::Conversation(c)) => Some(c),
                _ => None,
            },
            Status::Blocked | Status::Failed => None,
            Status::Open | Status::Doing => return Ok(()),
        };
        let Some(mut c) = self
            .conversations()?
            .into_iter()
            .find(|c| c.item.as_deref() == Some(name.as_str()))
        else {
            self.store.archive_item(file)?;
            return Ok(());
        };
        c.item = None;
        let exposed = c.exposed.take();
        match output {
            Some(ConversationOutput::Reply(r)) => c.say(LEAD, &r.reply),
            Some(ConversationOutput::Act(action)) => {
                self.judged(&mut c, &action, exposed.as_ref())?;
            }
            None => c.say(
                LEAD,
                "I could not answer this time; the launch is in the dashboard's logs. Write again to ask once more.",
            ),
        }
        if c.item.is_none() && c.effect.is_none() {
            self.file_turn(&mut c)?;
        }
        self.save_conversation(&c)?;
        self.store.archive_item(file)?;
        self.deliver(&mut c)
    }

    /// Sends each turn Slack has not confirmed, and records what it confirmed. A turn that does
    /// not arrive is sent again on a later pass; the failure is logged. While Slack is not chosen,
    /// or the thread is not in the place in force, the turns stay undelivered.
    fn deliver(&self, c: &mut Conversation) -> Result<(), DaemonError> {
        let Some(channel) = &self.services.channel else {
            return self.save_conversation(c);
        };
        let thread = MessageRef {
            channel: c.channel.clone(),
            ts: c.thread.clone(),
            permalink: None,
            place: c.place(),
        };
        // A thread in a former place gets nothing; its turns are sent if that place is in force
        // again.
        if self.place_in_force() != Some(&thread.place) {
            return self.save_conversation(c);
        }
        let mut failed = None;
        for turn in c.turns.iter_mut().filter(|t| t.undelivered) {
            match channel.reply(&thread, &turn.text) {
                Ok(_) => turn.undelivered = false,
                Err(e) => {
                    failed = Some(e.0);
                    break;
                }
            }
        }
        self.save_conversation(c)?;
        match failed {
            Some(error) => self.event(
                &json!({"event": "channel-error", "conversation": c.thread, "error": error}),
            ),
            None => Ok(()),
        }
    }

    /// Every conversation the factory holds.
    pub(crate) fn conversations(&self) -> Result<Vec<Conversation>, DaemonError> {
        let mut all = Vec::new();
        for id in self.store.isolated_names("conversations")? {
            if let Some(c) = self.store.read_isolated::<Conversation>(&path(&id))? {
                all.push(c);
            }
        }
        Ok(all)
    }

    /// Finishes what a stop or a failure left: an action chosen and not yet carried out is carried
    /// out, and turns Slack has not confirmed are sent again.
    pub(crate) fn settle_conversations(&mut self) -> Result<(), DaemonError> {
        for mut c in self.conversations()? {
            let unsent = c.turns.iter().any(|t| t.undelivered);
            if c.effect.is_none() && !unsent {
                continue;
            }
            if c.effect.is_some() {
                self.carry_out(&mut c)?;
                if c.item.is_none() && c.effect.is_none() {
                    self.file_turn(&mut c)?;
                }
                self.save_conversation(&c)?;
            }
            self.deliver(&mut c)?;
        }
        Ok(())
    }
}

/// One turn as the lead reads it, attributed.
pub(crate) fn turn_text(t: &Turn) -> String {
    let who = match t.who.as_str() {
        LEAD => "You (the lead)".to_owned(),
        FACTORY => "The factory".to_owned(),
        owner => format!("The owner (<@{owner}>)"),
    };
    format!("**{who}**, {}:\n\n{}", t.at, t.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_recorded_before_places_existed_is_in_its_channel() {
        let recorded = json!({"channel": "C0123456789", "thread": "1800000010.000001",
                              "turns": [], "item": null, "asked": 0});

        let c: Conversation = serde_json::from_value(recorded).unwrap();

        assert_eq!(c.place(), Place::Channel("C0123456789".into()));
    }
}
