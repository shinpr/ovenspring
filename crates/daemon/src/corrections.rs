//! What an owner's message in a conversation does to the factory's work. Each lead turn is shown
//! what it may act on; the action it chooses is checked against the work as it is now, kept
//! before anything changes, carried out once, and reported in the thread as what actually
//! happened.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ovenspring_core::flow::{self, Fact, Stage};
use ovenspring_core::item::Item;
use ovenspring_core::output::{ConversationAction, CorrectionTarget, Revision, Scale};
use ovenspring_core::step::Step;
use ovenspring_integrations::channel::Subject;
use ovenspring_store::item_name;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::conversation::{Conversation, Turn, turn_text};
use crate::issues::{Correction, IssueRecord, Resume, record_path};
use crate::owner::{By, DecisionStatus, TextAnswer, decision_path, reply_reaches};
use crate::{Daemon, DaemonError};

/// What a failure to carry out an owner's action is recorded as.
const OPERATION: &str = "giving the owner's words to its work";

/// What one lead turn may act on, as the daemon showed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exposed {
    /// Open questions and requests that take a text answer.
    pub decisions: Vec<ShownDecision>,
    pub issues: Vec<IssueView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownDecision {
    pub decision: String,
    pub issue: Option<String>,
    pub title: String,
    pub question: String,
}

/// An issue as a turn was shown it: what can take a correction, and what it is observed by. The
/// action is carried out only while the issue still shows the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueView {
    pub issue: String,
    /// When the run shown began: an action reaches only that run.
    pub begun_at: String,
    pub title: String,
    pub stage: Stage,
    /// The head the factory last pushed.
    pub head: Option<String>,
    /// The issue's record, for its outputs and history.
    pub record: String,
    pub assignments: Vec<Assignment>,
    /// The documents the owner's words can send the issue back to.
    pub revisions: Vec<Revision>,
}

/// Work that can take an owner's correction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "takes", rename_all = "kebab-case")]
pub enum Assignment {
    /// An item on the board: it is replaced by one that runs its step again with the words.
    Item {
        name: String,
        step: Step,
        unit: Option<usize>,
        /// The item's file, with its request and inputs.
        item: String,
    },
    /// The findings an executor judges, identified by the item that received them even after it ends.
    Judgment {
        reference: String,
        findings: Vec<String>,
    },
    /// The issue has not started: its first step reads the words.
    Queued,
    /// The issue is held for the sprint review: the words are kept with it.
    Held,
    /// The author of work the issue has, behind its current stage: a document's, or a small
    /// issue's implementation. It starts over with the words, and what follows runs again.
    Author { step: Step },
}

impl Assignment {
    /// What the lead names the assignment by.
    fn reference(&self) -> &str {
        match self {
            Assignment::Item { name, .. } => name,
            Assignment::Judgment { reference, .. } => reference,
            Assignment::Queued => "queued",
            Assignment::Held => "held",
            Assignment::Author { step } => step.as_str(),
        }
    }
}

impl Exposed {
    /// The file the lead reads: each assignment with the reference it is named by.
    pub(crate) fn shown(&self) -> serde_json::Value {
        let issues: Vec<serde_json::Value> = self
            .issues
            .iter()
            .map(|v| {
                let assignments: Vec<serde_json::Value> = v
                    .assignments
                    .iter()
                    .map(|a| {
                        let mut shown = json!(a);
                        if let Some(fields) = shown.as_object_mut() {
                            fields.insert("reference".into(), json!(a.reference()));
                        }
                        shown
                    })
                    .collect();
                json!({
                    "issue": v.issue, "title": v.title, "stage": v.stage, "head": v.head,
                    "record": v.record, "assignments": assignments, "revisions": v.revisions,
                })
            })
            .collect();
        json!({"decisions": self.decisions, "issues": issues})
    }
}

/// What a judged message acts on, resolved from what the turn was shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "target", rename_all = "kebab-case")]
pub enum Target {
    Decision {
        id: String,
    },
    Item(ItemRef),
    Judgment {
        issue: String,
        begun_at: String,
        reference: String,
    },
    /// The words are kept with the issue, which has not started or is held.
    Kept {
        issue: String,
        begun_at: String,
    },
    /// The issue goes back to `author`, which starts over.
    Rework {
        issue: String,
        begun_at: String,
        author: Step,
    },
}

/// An issue's item on the board, replaced by one that runs its step again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemRef {
    pub issue: String,
    /// When the run the item belongs to began.
    pub begun_at: String,
    pub name: String,
    pub step: Step,
    pub unit: Option<usize>,
}

impl Target {
    fn issue(&self) -> Option<&str> {
        self.run().map(|(issue, _)| issue)
    }

    /// The issue the action reaches and when the run it was shown began.
    fn run(&self) -> Option<(&str, &str)> {
        match self {
            Target::Decision { .. } => None,
            Target::Item(ItemRef {
                issue, begun_at, ..
            })
            | Target::Judgment {
                issue, begun_at, ..
            }
            | Target::Kept { issue, begun_at }
            | Target::Rework {
                issue, begun_at, ..
            } => Some((issue, begun_at)),
        }
    }
}

/// The action chosen for the owner's message `message` (its Slack ts), kept from before it
/// changes anything until it has been carried out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effect {
    pub message: String,
    pub target: Target,
}

/// What `action` acts on, when the turn was shown it; otherwise why nothing was done.
fn resolve(exposed: &Exposed, action: &ConversationAction) -> Result<Target, String> {
    match action {
        ConversationAction::Answer { decision } => exposed
            .decisions
            .iter()
            .any(|d| d.decision == *decision)
            .then(|| Target::Decision {
                id: decision.clone(),
            })
            .ok_or_else(|| {
                format!("Nothing was done: {decision} is not a question waiting on your answer.")
            }),
        ConversationAction::Correct { issue, target } => {
            let Some(view) = exposed.issues.iter().find(|v| v.issue == *issue) else {
                return Err(format!(
                    "Nothing was done: {issue} is not an issue this thread can change."
                ));
            };
            if view.stage.has_ended() {
                return Err(format!("{issue} has ended, so nothing was changed."));
            }
            let begun_at = view.begun_at.clone();
            let resolved = match target {
                CorrectionTarget::Assignment(reference) => view
                    .assignments
                    .iter()
                    .find(|a| a.reference() == reference)
                    .map(|a| match a {
                        Assignment::Item {
                            name, step, unit, ..
                        } => Target::Item(ItemRef {
                            issue: issue.clone(),
                            begun_at: begun_at.clone(),
                            name: name.clone(),
                            step: *step,
                            unit: *unit,
                        }),
                        Assignment::Judgment { reference, .. } => Target::Judgment {
                            issue: issue.clone(),
                            begun_at: begun_at.clone(),
                            reference: reference.clone(),
                        },
                        Assignment::Queued | Assignment::Held => Target::Kept {
                            issue: issue.clone(),
                            begun_at: begun_at.clone(),
                        },
                        Assignment::Author { step } => Target::Rework {
                            issue: issue.clone(),
                            begun_at: begun_at.clone(),
                            author: *step,
                        },
                    }),
                CorrectionTarget::Work(revision) => {
                    view.revisions.contains(revision).then(|| Target::Rework {
                        issue: issue.clone(),
                        begun_at: begun_at.clone(),
                        author: match revision {
                            Revision::Replan => Step::WorkPlan,
                            Revision::Redesign => Step::Design,
                        },
                    })
                }
            };
            resolved.ok_or_else(|| {
                format!("Nothing was done: {issue} has no such work to take your words now.")
            })
        }
    }
}

/// The owner's message and the thread it was said in, as the source the work reads. Only the
/// message is the owner's word; the rest is context, attributed to whoever wrote it.
fn owner_words(c: &Conversation, message: &Turn) -> String {
    let mut text = format!(
        "# The owner's words in Slack\n\n{}\n\nThe owner <@{}> wrote this in Slack at {}. Only these words are the owner's; what follows is the context they wrote them in.\n",
        message.text, message.who, message.at
    );
    if let Some(root) = &c.root {
        let _ = write!(
            text,
            "\n## The factory's message they replied under\n\n{}\n",
            root.text
        );
    }
    let before: Vec<String> = c
        .turns
        .iter()
        .take_while(|t| t.ts != message.ts)
        .map(turn_text)
        .collect();
    if !before.is_empty() {
        let _ = write!(
            text,
            "\n## The thread before it\n\n{}\n",
            before.join("\n\n")
        );
    }
    text
}

/// The batch's own reviews, including those whose findings the executor declined.
fn judgment_reviews(record: &IssueRecord) -> BTreeSet<ovenspring_core::output::Review> {
    if record.flow.stage == Stage::running(Step::ReviewResponse) {
        return record
            .flow
            .round
            .findings
            .union(&record.flow.round.maintained)
            .copied()
            .collect();
    }
    record
        .output(Step::ReviewResponse)
        .map(|o| o.dispositions().iter().filter_map(|d| d.review).collect())
        .unwrap_or_default()
}

fn review_judgment(record: &IssueRecord, items: &[(String, Item)]) -> Option<Assignment> {
    let flow = &record.flow;
    if !flow.can_revise_round_judgment() {
        return None;
    }
    let (reference, findings) = if flow.stage == Stage::running(Step::ReviewResponse) {
        if flow.corrected() != Some(flow::Corrected::Round) {
            return None;
        }
        let (name, _) = items.iter().find(|(_, i)| {
            i.front.issue.as_deref() == Some(record.key()) && i.front.step == Step::ReviewResponse
        })?;
        let findings = crate::handoff::handed(record)
            .into_iter()
            .filter_map(|(key, f)| Some(format!("{key} {}", f.get("id")?.as_str()?)))
            .collect::<Vec<_>>();
        (name.clone(), findings)
    } else {
        // Only offer an accepted judgment while its issuing reviews still describe the same findings.
        let path = record.outputs.get(Step::ReviewResponse.as_str())?;
        let sources = record.answered.get(path)?;
        let output = record.output(Step::ReviewResponse)?;
        let dispositions = output.dispositions();
        if dispositions.len() != sources.len() {
            return None;
        }
        let findings = dispositions
            .iter()
            .zip(sources)
            .map(|(d, source)| {
                let key = String::from(d.review?);
                (source.as_ref()? == record.outputs.get(&key)?).then(|| format!("{key} {}", d.id))
            })
            .collect::<Option<Vec<_>>>()?;
        (
            std::path::Path::new(path).file_stem()?.to_str()?.to_owned(),
            findings,
        )
    };
    (!findings.is_empty()).then_some(Assignment::Judgment {
        reference,
        findings,
    })
}

impl Daemon {
    /// An owner can refer to any active issue or open text question that existed at message
    /// time. For the thread's own issue, use the run its root referred to, even if it ended.
    pub(crate) fn expose(
        &self,
        subject: Option<&Subject>,
        root_ts: &str,
        said_ts: &str,
    ) -> Result<Exposed, DaemonError> {
        let own = match subject {
            Some(Subject::Issue(key)) => {
                let posted = crate::owner::delivered_at(root_ts);
                Some((key, crate::records::run_at(&self.store, key, posted)?))
            }
            _ => None,
        };
        let said = crate::owner::delivered_at(said_ts);
        let items = self.issue_items()?;
        // The keys whose working run this turn does not reach: it began after the words.
        let mut later_runs: Vec<String> = Vec::new();
        let mut issues = Vec::new();
        for r in self.issues()? {
            if r.flow.stage.has_ended() || own.as_ref().is_some_and(|(key, _)| r.key() == *key) {
                continue;
            }
            if let (Some(said), Some(began)) = (said, r.began()?)
                && began > said
            {
                later_runs.push(r.key().to_owned());
                continue;
            }
            issues.push(self.view_of(&r, &record_path(r.key()), &items));
        }
        if let Some((key, run)) = &own {
            match run {
                Some((path, record)) => {
                    if *path != record_path(key) {
                        later_runs.push((*key).clone());
                    }
                    issues.push(self.view_of(record, path, &items));
                }
                None => later_runs.push((*key).clone()),
            }
        }
        let decisions = self
            .decisions()?
            .into_iter()
            .filter(|d| reply_reaches(d).is_some())
            .filter(|d| d.issue.as_ref().is_none_or(|key| !later_runs.contains(key)))
            .map(|d| ShownDecision {
                decision: d.id,
                issue: d.issue,
                title: d.title,
                question: d.text,
            })
            .collect();
        Ok(Exposed { decisions, issues })
    }

    /// The board's issue items, by name, oldest first.
    fn issue_items(&self) -> Result<Vec<(String, Item)>, DaemonError> {
        let mut items = Vec::new();
        for path in self.store.active_items()? {
            let item = self.store.read_item(&path)?;
            if item.front.issue.is_some() {
                items.push((item_name(&path), item));
            }
        }
        Ok(items)
    }

    /// `record` as a turn is shown it, read from `file` under the state directory.
    fn view_of(&self, record: &IssueRecord, file: &str, items: &[(String, Item)]) -> IssueView {
        let key = record.key();
        let stage = &record.flow.stage;
        let mut assignments = Vec::new();
        if !stage.has_ended() {
            if *stage == Stage::Queued {
                assignments.push(Assignment::Queued);
            } else if *stage == Stage::Held {
                assignments.push(Assignment::Held);
            }
            let judgment = review_judgment(record, items);
            for (name, item) in items
                .iter()
                .filter(|(_, i)| i.front.issue.as_deref() == Some(key))
            {
                if judgment.as_ref().is_some_and(|j| j.reference() == name) {
                    continue;
                }
                assignments.push(Assignment::Item {
                    name: name.clone(),
                    step: item.front.step,
                    unit: item.front.unit,
                    item: self
                        .store
                        .active_dir()
                        .join(format!("{name}.md"))
                        .display()
                        .to_string(),
                });
            }
            assignments.extend(judgment);
            // The plan and the design are revisions; a running author is its item. A small issue's
            // implementation owns the change behind its wait: it has no document to revise.
            for step in [Step::Prd, Step::UiSpec, Step::Adr, Step::Implement] {
                let authored = record.outputs.contains_key(step.as_str())
                    && (step != Step::Implement || record.flow.scale == Some(Scale::Small));
                if authored && stage.is_revisable() && *stage != Stage::running(step) {
                    assignments.push(Assignment::Author { step });
                }
            }
        }
        let mut revisions = Vec::new();
        if stage.is_revisable() {
            if record.outputs.contains_key(Step::WorkPlan.as_str()) {
                revisions.push(Revision::Replan);
            }
            if record.outputs.contains_key(Step::Design.as_str()) {
                revisions.push(Revision::Redesign);
            }
        }
        IssueView {
            issue: key.to_owned(),
            begun_at: record.begun_at.clone(),
            title: record.title.clone(),
            stage: stage.clone(),
            head: record.pushed_sha.clone(),
            record: self.store.root().join(file).display().to_string(),
            assignments,
            revisions,
        }
    }

    /// Whether the issue `target` acts on is as the turn was shown it. A decision is not judged
    /// again: once it closed, the answer meant for it goes to no other question.
    fn still_as_shown(&self, target: &Target, exposed: &Exposed) -> Result<bool, DaemonError> {
        let Some(key) = target.issue() else {
            return Ok(true);
        };
        let shown = exposed.issues.iter().find(|v| v.issue == key);
        let now = match crate::records::run_at(&self.store, key, None)? {
            Some((file, record)) => Some(self.view_of(&record, &file, &self.issue_items()?)),
            None => None,
        };
        if let Target::Judgment {
            begun_at,
            reference,
            ..
        } = target
        {
            return Ok(now.is_some_and(|view| view.begun_at == *begun_at &&
                view.assignments.iter().any(|a| matches!(a, Assignment::Judgment { reference: current, .. } if current == reference))));
        }
        Ok(shown.is_some() && shown == now.as_ref())
    }

    /// Takes the lead's chosen action on the message just taken. An action on something the turn
    /// was not shown is refused and reported; one on an issue whose work moved since is judged
    /// again against the work as it is now; any other is kept, then carried out.
    pub(crate) fn judged(
        &mut self,
        c: &mut Conversation,
        action: &ConversationAction,
        exposed: Option<&Exposed>,
    ) -> Result<(), DaemonError> {
        let Some(message) = c
            .asked
            .checked_sub(1)
            .and_then(|i| c.turns.get(i))
            .and_then(|t| t.ts.clone())
        else {
            c.report("Nothing was done: the message could not be told apart.");
            return Ok(());
        };
        let resolved = match exposed {
            Some(exposed) => resolve(exposed, action),
            None => Err("Nothing was done: this turn was shown nothing to act on.".to_owned()),
        };
        let target = match resolved {
            Ok(target) => target,
            Err(why) => {
                c.report(&why);
                return Ok(());
            }
        };
        if let Some(exposed) = exposed
            && !self.still_as_shown(&target, exposed)?
        {
            c.asked -= 1;
            return self.file_turn(c);
        }
        c.effect = Some(Effect { message, target });
        // Kept before anything changes, so a stop between the changes finishes them.
        self.save_conversation(c)?;
        self.carry_out(c)
    }

    /// Carries out the kept action and records the report of what happened. Each change is made
    /// only when it has not been made, so carrying out an action again after a stop makes it
    /// once. A failure is the issue's, or the sprint's, through its ordinary error handling; the
    /// action stays kept, holding the issue's work, and is carried out again on a later pass.
    pub(crate) fn carry_out(&mut self, c: &mut Conversation) -> Result<(), DaemonError> {
        let Some(effect) = c.effect.clone() else {
            return Ok(());
        };
        let Some(message) = c
            .turns
            .iter()
            .find(|t| t.ts.as_deref() == Some(effect.message.as_str()))
            .cloned()
        else {
            c.effect = None;
            return Ok(());
        };
        // Checked when it was judged, and again each time it is carried out: a retry can come
        // after the run it was shown ended, before or after another run of the key began.
        if let Some((key, begun_at)) = effect.target.run()
            && crate::records::live_issue(&self.store, key)?.is_none_or(|r| r.begun_at != begun_at)
        {
            c.effect = None;
            c.report(&format!("{key} has ended, so nothing was changed."));
            return Ok(());
        }
        let outcome = match &effect.target {
            Target::Decision { id } => self.answer_with(id, &message),
            Target::Item(item) => self
                .owner_source(c, &item.issue, &message)
                .and_then(|source| self.replace_item(item, &source, &message.text)),
            Target::Kept { issue, .. } => self
                .owner_source(c, issue, &message)
                .and_then(|source| self.keep_words(issue, &source)),
            Target::Judgment {
                issue, reference, ..
            } => self
                .owner_source(c, issue, &message)
                .and_then(|source| {
                    if !self.judgment_is_current(issue, reference, &source)? {
                        return Ok(format!("{issue}'s review judgment changed before the correction could be delivered."));
                    }
                    self.rework(issue, &source, Correction { step: Step::ReviewResponse, unit: None, words: message.text.clone() })
                }),
            Target::Rework { issue, author, .. } => {
                self.owner_source(c, issue, &message).and_then(|source| {
                    let correction = Correction {
                        step: *author,
                        unit: None,
                        words: message.text.clone(),
                    };
                    self.rework(issue, &source, correction)
                })
            }
        };
        let owner = match &effect.target {
            Target::Decision { id } => self
                .store
                .read_isolated::<crate::owner::DecisionRecord>(&decision_path(id))?
                .and_then(|d| d.issue),
            Target::Item(_)
            | Target::Judgment { .. }
            | Target::Kept { .. }
            | Target::Rework { .. } => effect.target.issue().map(str::to_owned),
        };
        let settled = match (owner, outcome) {
            (Some(key), outcome) => self.settle(&key, OPERATION, outcome)?,
            (None, Ok(report)) => Some(report),
            (None, Err(e)) => {
                self.settle_sprint(OPERATION, Err(e))?;
                None
            }
        };
        if let Some(report) = settled {
            c.effect = None;
            c.report(&report);
        }
        Ok(())
    }

    /// Writes the owner's words for `issue`'s work; its path names the message, so the issue's
    /// answers holding it tells the words were given.
    fn owner_source(
        &self,
        c: &Conversation,
        issue: &str,
        message: &Turn,
    ) -> Result<String, DaemonError> {
        let ts = message.ts.as_deref().unwrap_or_default();
        self.write_source(
            &format!(
                "answers/{issue}-owner-{}-{}.md",
                c.thread.replace('.', "-"),
                ts.replace('.', "-")
            ),
            &owner_words(c, message),
        )
    }

    fn answer_with(&mut self, id: &str, message: &Turn) -> Result<String, DaemonError> {
        let Some(d) = self
            .store
            .read_isolated::<crate::owner::DecisionRecord>(&decision_path(id))?
        else {
            return Ok(format!("Nothing was done: {id} is no longer recorded."));
        };
        let title = d.title.clone();
        if d.answer.as_ref().and_then(|a| a.message.as_deref()) == message.ts.as_deref() {
            return Ok(format!("Your message answered “{title}”."));
        }
        let Some(to) = reply_reaches(&d) else {
            return Ok(format!(
                "“{title}” was settled before your message reached it, so nothing changed."
            ));
        };
        self.answer_by_reply(
            d,
            to,
            &TextAnswer {
                text: &message.text,
                by: &By::Slack(message.who.clone()),
                message: message.ts.as_deref(),
            },
        )?;
        Ok(format!("Your message answered “{title}”."))
    }

    /// Replaces item `name` with one that runs its step again with the words among its sources
    /// and in its request. A work turn after its preparation goes on as a work turn, in its
    /// session. What the stopped attempt left in the worktree stays for the next one to look at.
    fn replace_item(
        &mut self,
        target: &ItemRef,
        source: &str,
        words: &str,
    ) -> Result<String, DaemonError> {
        let ItemRef {
            issue: key,
            name,
            step,
            unit,
            ..
        } = target;
        let (step, unit) = (*step, *unit);
        let file = self.store.active_dir().join(format!("{name}.md"));
        let old = if file.exists() {
            Some(self.store.read_item(&file)?)
        } else {
            None
        };
        let record = self.record_of(key)?;
        if !record.answers.iter().any(|a| a == source) {
            let resume = match &old {
                Some(item) if !item.front.prepare && record.in_dialogue(step) => Some(Resume {
                    step,
                    session: self.session_of(name)?.or_else(|| item.front.resume.clone()),
                    question: None,
                }),
                _ => None,
            };
            self.update_issue(key, |r| {
                r.answers.push(source.to_owned());
                r.correction = Some(Correction {
                    step,
                    unit,
                    words: words.to_owned(),
                });
                if resume.is_some() {
                    r.resume = resume;
                }
            })?;
        }
        if old.is_some() {
            self.stop_launch(name)?;
            self.store.archive_item(&file)?;
            self.event(&json!({"event": "item-replaced", "issue": key, "item": name}))?;
        }
        let present = self.issue_items()?.iter().any(|(_, i)| {
            i.front.issue.as_deref() == Some(key) && (i.front.step, i.front.unit) == (step, unit)
        });
        let filing = flow::calls_for(&self.record_of(key)?.flow)
            .into_iter()
            .find(|f| (f.step, f.unit) == (step, unit));
        match (present, filing) {
            (true, _) => {}
            (false, Some(filing)) => {
                self.file_step(key, &filing)?;
            }
            (false, None) => {
                return Ok(format!(
                    "{key}'s {step} was stopped, and its flow no longer calls for it, so nothing reruns it with your words."
                ));
            }
        }
        Ok(format!(
            "{key}'s {step} starts again with your words; the run that was under way was stopped."
        ))
    }

    /// Keeps the words with an issue that has not started or is held: whatever runs for it next
    /// reads them.
    fn keep_words(&mut self, key: &str, source: &str) -> Result<String, DaemonError> {
        let record = self.record_of(key)?;
        if !record.answers.iter().any(|a| a == source) {
            self.update_issue(key, |r| r.answers.push(source.to_owned()))?;
        }
        Ok(if record.flow.stage == Stage::Queued {
            format!("{key} has not started; its first step will read your words.")
        } else {
            format!(
                "{key} stays held for the sprint review; your words are kept with it, and any step it runs again reads them."
            )
        })
    }

    fn judgment_is_current(
        &self,
        issue: &str,
        reference: &str,
        source: &str,
    ) -> Result<bool, DaemonError> {
        let record = self.record_of(issue)?;
        if record.answers.iter().any(|a| a == source) {
            return Ok(true);
        }
        let items = self.issue_items()?;
        let current = review_judgment(&record, &items);
        // A stop between archiving the original and saving the revised stage leaves its
        // round in place. The kept action still owns that archived item.
        let interrupted = current.is_none()
            && record.flow.stage == Stage::running(Step::ReviewResponse)
            && record.flow.corrected() == Some(flow::Corrected::Round)
            && !items
                .iter()
                .any(|(_, i)| i.front.issue.as_deref() == Some(issue))
            && self
                .store
                .archive_dir()
                .join(format!("{reference}.md"))
                .is_file();
        Ok(interrupted || current.is_some_and(|j| j.reference() == reference))
    }

    /// Sends the issue back to the correction's step, its author, with the words: what was under
    /// way or waiting for it is retired, and its open questions and requests are superseded,
    /// before the revision runs. The words join the issue's answers, and the author's next
    /// request, in the same save as the change of stage.
    fn rework(
        &mut self,
        key: &str,
        source: &str,
        correction: Correction,
    ) -> Result<String, DaemonError> {
        let author = correction.step;
        let record = self.record_of(key)?;
        if !record.answers.iter().any(|a| a == source) {
            for (name, _) in self
                .issue_items()?
                .into_iter()
                .filter(|(_, i)| i.front.issue.as_deref() == Some(key))
            {
                self.stop_launch(&name)?;
                self.store
                    .archive_item(&self.store.active_dir().join(format!("{name}.md")))?;
                self.event(&json!({"event": "item-replaced", "issue": key, "item": name}))?;
            }
            for mut d in self.decisions()? {
                let open = matches!(d.status, DecisionStatus::Pending | DecisionStatus::Unsent);
                if open && d.issue.as_deref() == Some(key) {
                    self.supersede(&mut d)?;
                }
            }
            let source = source.to_owned();
            let fact = if author == Step::ReviewResponse {
                let reviews = judgment_reviews(&record);
                Fact::ReviseJudgment { reviews }
            } else {
                Fact::OwnerRevised { author }
            };
            self.apply_with(key, fact, move |r| {
                r.answers.push(source);
                r.correction = Some(correction);
            })?;
        }
        // The work as the owner reads it: a document's name, or a small issue's implementation.
        let work = if author == Step::ReviewResponse {
            "review judgment"
        } else {
            author
                .document()
                .map_or("implementation", ovenspring_core::step::Document::name)
        };
        let stage = self.record_of(key)?.flow.stage;
        if stage != Stage::running(author) {
            return Ok(format!(
                "{key} could not go back to its {work} from where it is now ({}), so nothing changed.",
                serde_json::to_string(&stage).unwrap_or_default()
            ));
        }
        Ok(format!(
            "{key} goes back to its {work} with your words; the work after it runs again, through its checks and the merge gate."
        ))
    }

    /// The issues whose threads have a turn under way: their finished work waits for it.
    pub(crate) fn issues_held_by_turns(&self) -> Result<BTreeSet<String>, DaemonError> {
        let mut held = BTreeSet::new();
        for c in self.conversations()? {
            if let (Some(Subject::Issue(key)), true) = (&c.subject, c.taking_a_turn()) {
                held.insert(key.clone());
            }
            if let Some(key) = c.effect.as_ref().and_then(|e| e.target.issue()) {
                held.insert(key.to_owned());
            }
        }
        Ok(held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEGUN: &str = "2026-11-29T09:00:00Z";

    fn view(
        issue: &str,
        stage: Stage,
        assignments: Vec<Assignment>,
        revisions: Vec<Revision>,
    ) -> IssueView {
        IssueView {
            issue: issue.into(),
            begun_at: BEGUN.into(),
            title: "Export order history".into(),
            stage,
            head: None,
            record: format!("/state/issues/{issue}.json"),
            assignments,
            revisions,
        }
    }

    /// ACME-1 runs its design; ACME-2 has not started; ACME-3 is held; ACME-4, a small issue,
    /// waits for CI; ACME-5 is merged. ACME-1-spec-3 waits on the owner's answer.
    fn exposed() -> Exposed {
        Exposed {
            decisions: vec![ShownDecision {
                decision: "ACME-1-spec-3".into(),
                issue: Some("ACME-1".into()),
                title: "ACME-1: Export order history".into(),
                question: "Should archived orders be exported?".into(),
            }],
            issues: vec![
                view(
                    "ACME-1",
                    Stage::running(Step::Design),
                    vec![Assignment::Item {
                        name: "20261129-101500-design-ACME-1".into(),
                        step: Step::Design,
                        unit: None,
                        item: "/state/board/active/20261129-101500-design-ACME-1.md".into(),
                    }],
                    vec![],
                ),
                view("ACME-2", Stage::Queued, vec![Assignment::Queued], vec![]),
                view("ACME-3", Stage::Held, vec![Assignment::Held], vec![]),
                view(
                    "ACME-4",
                    Stage::Ci,
                    vec![Assignment::Author {
                        step: Step::Implement,
                    }],
                    vec![Revision::Replan],
                ),
                view("ACME-5", Stage::Merged, vec![], vec![]),
            ],
        }
    }

    fn correct(issue: &str, target: CorrectionTarget) -> ConversationAction {
        ConversationAction::Correct {
            issue: issue.into(),
            target,
        }
    }

    fn assignment(reference: &str) -> CorrectionTarget {
        CorrectionTarget::Assignment(reference.into())
    }

    #[test]
    fn an_action_resolves_only_to_what_its_turn_was_shown() {
        let cases = [
            (
                ConversationAction::Answer {
                    decision: "ACME-1-spec-3".into(),
                },
                Ok(Target::Decision {
                    id: "ACME-1-spec-3".into(),
                }),
            ),
            (
                correct("ACME-1", assignment("20261129-101500-design-ACME-1")),
                Ok(Target::Item(ItemRef {
                    issue: "ACME-1".into(),
                    begun_at: BEGUN.into(),
                    name: "20261129-101500-design-ACME-1".into(),
                    step: Step::Design,
                    unit: None,
                })),
            ),
            (
                correct("ACME-2", assignment("queued")),
                Ok(Target::Kept {
                    issue: "ACME-2".into(),
                    begun_at: BEGUN.into(),
                }),
            ),
            (
                correct("ACME-3", assignment("held")),
                Ok(Target::Kept {
                    issue: "ACME-3".into(),
                    begun_at: BEGUN.into(),
                }),
            ),
            (
                correct("ACME-4", assignment("implement")),
                Ok(Target::Rework {
                    issue: "ACME-4".into(),
                    begun_at: BEGUN.into(),
                    author: Step::Implement,
                }),
            ),
            (
                correct("ACME-4", CorrectionTarget::Work(Revision::Replan)),
                Ok(Target::Rework {
                    issue: "ACME-4".into(),
                    begun_at: BEGUN.into(),
                    author: Step::WorkPlan,
                }),
            ),
        ];
        for (action, expected) in cases {
            assert_eq!(resolve(&exposed(), &action), expected, "{action:?}");
        }
    }

    #[test]
    fn an_action_on_what_its_turn_was_not_shown_is_refused_with_why() {
        let cases = [
            (
                ConversationAction::Answer {
                    decision: "ACME-2-spec-1".into(),
                },
                "Nothing was done: ACME-2-spec-1 is not a question waiting on your answer.",
            ),
            (
                correct("ACME-9", CorrectionTarget::Work(Revision::Replan)),
                "Nothing was done: ACME-9 is not an issue this thread can change.",
            ),
            (
                correct("ACME-5", assignment("implement")),
                "ACME-5 has ended, so nothing was changed.",
            ),
            (
                correct("ACME-1", assignment("20261129-090000-requirements-ACME-1")),
                "Nothing was done: ACME-1 has no such work to take your words now.",
            ),
            (
                correct("ACME-4", CorrectionTarget::Work(Revision::Redesign)),
                "Nothing was done: ACME-4 has no such work to take your words now.",
            ),
        ];
        for (action, why) in cases {
            assert_eq!(
                resolve(&exposed(), &action),
                Err(why.to_owned()),
                "{action:?}"
            );
        }
    }
}
