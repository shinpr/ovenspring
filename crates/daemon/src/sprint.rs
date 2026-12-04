//! The goal and the sprint around the issues: proposing a sprint toward the goal, putting its
//! issues on the board as slots free up, reviewing it, and applying the working agreements the
//! owner approved before the next sprint starts.

use std::collections::BTreeSet;
use std::fs;

use jiff::SignedDuration;
use jiff::civil::DateTime;
use ovenspring_core::config::MergeBy;
use ovenspring_core::flow::{Fact, Stage};
use ovenspring_core::gate::{Return, Wait};
use ovenspring_core::item::{Front, Item, Status};
use ovenspring_core::output::{Approval, SprintReviewOutput, StepOutput};
use ovenspring_core::sprint::{
    self, ReviewPlace, ReviewRecord, SprintAction, SprintFact, SprintStage, SprintState, SprintStep,
};
use ovenspring_core::step::Step;
use ovenspring_integrations::channel::DecisionKind;
use ovenspring_integrations::github::{NewPull, PullState, ReviewDecision};
use ovenspring_integrations::tracker::TrackerIssue;
use ovenspring_store::{Store, StoreError, item_name};
use serde_json::json;

use crate::issues::{IssueRecord, LocalBranch};
use crate::owner::{AnswerKind, DecisionRecord, DecisionStatus, Proposal};
use crate::pulls::{Gated, OwnerApprovals, Subject};
use crate::worktree::{git, git_as, git_remote};
use crate::{Daemon, DaemonError, records};

impl Daemon {
    /// The product goal, trimmed; empty until the owner sets one.
    pub fn goal(&self) -> Result<String, DaemonError> {
        records::goal(&self.store)
    }

    pub fn set_goal(&self, text: &str) -> Result<(), DaemonError> {
        records::set_goal(&self.store, text)
    }

    pub fn sprint(&self) -> Result<Option<SprintState>, DaemonError> {
        records::sprint(&self.store)
    }

    /// Saves the sprint; one that has just started running gets its start time.
    fn save_sprint(&self, s: &SprintState) -> Result<(), DaemonError> {
        let mut s = s.clone();
        if s.stage == SprintStage::Running && s.started_at.is_none() {
            s.started_at = Some(jiff::Timestamp::now().to_string());
        }
        self.store.write_record(records::SPRINT, &s)?;
        Ok(())
    }

    fn new_sprint_id(&self) -> Result<String, DaemonError> {
        let earlier = records::sprint_ids(&self.store)?;
        Ok(sprint_id(jiff::ZonedDateTime::now().datetime(), &earlier))
    }

    /// The running sprint's purpose, for every launch's prompt.
    pub(crate) fn sprint_purpose(&self) -> Option<String> {
        let s = self.sprint().ok()??;
        s.plan
            .map(|p| p.purpose)
            .filter(|_| s.stage != SprintStage::Proposing)
    }

    pub(crate) fn maybe_begin_sprint(&mut self) -> Result<(), DaemonError> {
        // No work starts that needs a missing connection: every issue ends in a push.
        if self.sprint()?.is_some()
            || self.goal()?.is_empty()
            || !self.config.app.settled()
            || self.services.github.is_none()
        {
            return Ok(());
        }
        let id = self.new_sprint_id()?;
        let (state, actions) = sprint::begin(&id);
        self.save_sprint(&state)?;
        self.event(&json!({"event": "sprint-begun", "sprint": id}))?;
        self.sprint_actions(&actions)
    }

    pub(crate) fn sprint_fact(&mut self, fact: &SprintFact) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        let (next, actions) = sprint::next(&state, fact);
        let from = state.stage.clone();
        if let SprintFact::ReviewDone(review) = fact
            && from == SprintStage::Reviewing
        {
            // As validated when the daemon read the step's output, before any later launch.
            let mut record = records::review_record(&self.store, &state.id)?;
            record.review = Some(review.clone());
            records::save_review_record(&self.store, &record)?;
        }
        self.save_sprint(&next)?;
        self.event(
            &json!({"event": "sprint-fact", "sprint": next.id, "fact": fact.name(), "from": from, "to": next.stage}),
        )?;
        let leaves_proposing =
            from == SprintStage::Proposing && next.stage != SprintStage::Proposing;
        self.sprint_actions(&actions)?;
        if leaves_proposing {
            self.intake_pass()?;
        }
        Ok(())
    }

    fn sprint_actions(&mut self, actions: &[SprintAction]) -> Result<(), DaemonError> {
        for action in actions {
            match action {
                SprintAction::File(step) => self.file_sprint_step(*step)?,
                SprintAction::PostProposal => self.post_sprint_decision(DecisionKind::Sprint)?,
                SprintAction::PostWaiting => self.post_waiting()?,
                SprintAction::PostReview => self.post_sprint_decision(DecisionKind::Review)?,
                SprintAction::StartIssues => self.start_sprint_issues()?,
                SprintAction::ApplyAgreements => {
                    // A failure here is retried by `poll_agreements`; the sprint stays applying.
                    if let Err(e) = self.apply_agreements() {
                        self.event(&json!({"event": "agreements-error", "error": e.to_string()}))?;
                    }
                }
                SprintAction::EndSprint => self.end_sprint()?,
                SprintAction::AskQuestion(question) => self.ask_about_the_sprint(question)?,
                SprintAction::RequestRecovery => self.request_recovery_for(None)?,
                SprintAction::ReportStopped => self.report_stopped_for(None)?,
            }
        }
        Ok(())
    }

    fn file_sprint_step(&self, filed: SprintStep) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        let step = filed.step();
        let name = self.new_item_name(&format!("{step}-sprint-{}", state.id));
        let root = self.store.root();
        let mut refs = vec![self.store.source("issues").display().to_string()];
        if step == Step::SprintPlan {
            // The issues the factory works on or holds are on record here.
            refs.push(root.join("issues").display().to_string());
            refs.extend(self.last_review_and_its_replies()?);
        }
        if matches!(step, Step::SprintReview | Step::AgreementsCheck) {
            // Earlier agreement checks of this sprint: what the review must answer and the check
            // must follow up.
            refs.extend(self.sprint_outputs(&state.id, Step::AgreementsCheck).pop());
        }
        // The owner's answers to this sprint's questions, and what its failed recovery procedures
        // printed.
        let ours: Vec<String> = self
            .decisions()?
            .into_iter()
            .filter(|d| d.issue.is_none() && d.sprint.as_deref() == Some(state.id.as_str()))
            .map(|d| d.id)
            .collect();
        let sources = |dir: &str, extension: &str| -> Vec<String> {
            ours.iter()
                .map(|id| self.store.source(&format!("{dir}/{id}.{extension}")))
                .filter(|p| p.exists())
                .map(|p| p.display().to_string())
                .collect()
        };
        refs.extend(sources("answers", "md"));
        refs.push(root.join(records::SPRINT).display().to_string());
        if step == Step::Facts {
            // The owner's settings explain choices made outside the sprint, such as its base
            // branch; the base's worktree holds the file only when the owner committed it.
            let settings = self.paths.repo.join(ovenspring_core::config::CONFIG_FILE);
            let text = fs::read_to_string(&settings).map_err(StoreError::io(&settings))?;
            refs.push(self.write_source("config.toml", &text)?);
        }
        let facts = root.join("sprints").join(format!("{}-facts.md", state.id));
        if step != Step::Facts && facts.exists() {
            refs.push(facts.display().to_string());
        }
        if step == Step::Exception {
            // What a failed recovery procedure printed, and the lead's earlier ways forward.
            refs.extend(sources("recoveries", "log"));
            refs.extend(self.sprint_outputs(&state.id, Step::Exception));
        }
        let request = match filed {
            SprintStep::SprintPlan => {
                "Propose the next sprint toward the product goal from the open issues.".to_owned()
            }
            SprintStep::Facts => format!(
                "Gather the facts of sprint {} into `{}`.",
                state.id,
                facts.display()
            ),
            SprintStep::SprintReview => {
                format!("Review sprint {} against its key results.", state.id)
            }
            SprintStep::AgreementsCheck => format!(
                "Check the working agreements sprint {}'s review proposes.",
                state.id
            ),
            SprintStep::Exception => format!(
                "Sprint {} stopped: {} could not go on: {}. Find the cause and choose the way forward: retry, recover or ask (replan, redesign, rescope and drop are for issues).",
                state.id,
                state.failed.as_deref().unwrap_or("an operation"),
                state.failure.as_deref().unwrap_or("no message")
            ),
        };
        let item = Item {
            front: Front {
                step,
                to: step.role(),
                status: Status::Open,
                issue: None,
                sprint: Some(state.id.clone()),
                round: None,
                unit: None,
                refs,
                out: self.store.output_path(&name).display().to_string(),
                prepare: false,
                resume: None,
            },
            body: format!("{request}\n\n## Result\n"),
        };
        self.store.file_item(&name, &item)?;
        self.event(&json!({"event": "filed", "sprint": state.id, "item": name, "step": step}))
    }

    /// Files the item the sprint's stage calls for when none is open or doing: after a restart, or
    /// when the sprint returns to a stage whose step could not finish.
    pub(crate) fn reconcile_sprint(&mut self) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        if state.stage == SprintStage::Running {
            self.start_sprint_issues()?;
        }
        let Some(called) = state.stage.calls_for() else {
            return Ok(());
        };
        for path in self.store.active_items()? {
            let front = self.store.read_item(&path)?.front;
            if front.sprint.as_deref() == Some(state.id.as_str()) && front.step == called.step() {
                return Ok(());
            }
        }
        self.file_sprint_step(called)?;
        self.event(&json!({"event": "reconciled", "sprint": state.id, "step": called.step()}))
    }

    /// The outputs of the sprint's finished `exception` items, oldest first.
    pub(crate) fn sprint_exception_outputs(&self, sprint: &str) -> Vec<String> {
        self.sprint_outputs(sprint, Step::Exception)
    }

    fn ask_about_the_sprint(&mut self, question: &str) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        self.decide(DecisionRecord {
            text: question.to_owned(),
            ..self.new_decision(DecisionKind::Spec, None, format!("Sprint {}", state.id))?
        })
    }

    /// What stopped the sprint was cleared: the lead's open work on it ends, open questions about
    /// it are superseded, and it returns to the stage it stopped in.
    pub(crate) fn resume_sprint(&mut self) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        if state.resume.is_none() {
            return Ok(());
        }
        for path in self.store.active_items()? {
            let item = self.store.read_item(&path)?;
            if item.front.sprint.as_deref() == Some(state.id.as_str())
                && item.front.step == Step::Exception
            {
                self.stop_launch(&item_name(&path))?;
                self.store.archive_item(&path)?;
            }
        }
        for mut d in self.decisions()? {
            let open = matches!(d.status, DecisionStatus::Pending | DecisionStatus::Unsent);
            let about_the_stop = matches!(
                d.kind,
                DecisionKind::Spec | DecisionKind::Recovery | DecisionKind::Stopped
            );
            let about_the_sprint =
                d.issue.is_none() && d.sprint.as_deref() == Some(state.id.as_str());
            if open && about_the_stop && about_the_sprint {
                self.supersede(&mut d)?;
            }
        }
        self.event(&json!({"event": "resumed", "sprint": state.id}))?;
        self.sprint_fact(&SprintFact::Resume)
    }

    /// The outputs of this sprint's finished `step` items, oldest first.
    fn sprint_outputs(&self, sprint: &str, step: Step) -> Vec<String> {
        self.store
            .archived_items()
            .unwrap_or_default()
            .iter()
            .filter_map(|p| self.store.read_item(p).ok())
            .filter(|i| i.front.step == step && i.front.sprint.as_deref() == Some(sprint))
            .map(|i| i.front.out)
            .filter(|out| std::path::Path::new(out).exists())
            .collect()
    }

    pub(crate) fn consume_sprint_item(
        &mut self,
        path: &std::path::Path,
        item: &Item,
    ) -> Result<(), DaemonError> {
        let step = item.front.step;
        let fact = if item.front.status == Status::Done {
            match self.read_output(item)? {
                Some(StepOutput::SprintPlan(p)) => Some(SprintFact::PlanDone(p)),
                Some(StepOutput::Facts(_)) => Some(SprintFact::FactsDone),
                Some(StepOutput::SprintReview(r)) => Some(SprintFact::ReviewDone(r)),
                Some(StepOutput::AgreementsCheck(_)) if self.review_changed_under_check()? => None,
                Some(StepOutput::AgreementsCheck(c)) => Some(SprintFact::CheckDone {
                    findings: !c.findings.is_empty(),
                }),
                Some(StepOutput::Exception(e)) => Some(SprintFact::ExceptionDone(e)),
                _ => Some(SprintFact::Stuck { step }),
            }
        } else {
            Some(SprintFact::Stuck { step })
        };
        self.store.archive_item(path)?;
        self.event(&json!({"event": "sprint-item-ended", "item": item_name(path)}))?;
        match fact {
            Some(fact) => self.sprint_fact(&fact),
            None => self.check_the_validated_review_again(),
        }
    }

    /// Whether the review in `sprint.json`, which the agreements check read, differs from the one
    /// the daemon validated. Launches can write that file, so a check that read another review
    /// says nothing about the one posted and applied.
    fn review_changed_under_check(&self) -> Result<bool, DaemonError> {
        let Some(read) = self.store.read_record::<SprintState>(records::SPRINT)? else {
            return Ok(false);
        };
        if read.stage != SprintStage::CheckingAgreements {
            return Ok(false);
        }
        // A sprint reviewed before the daemon kept its review has only the copy it reads.
        let validated = records::review_record(&self.store, &read.id)?.review;
        Ok(validated.is_some() && read.review != validated)
    }

    /// Writes the validated review back where the check reads it and files the check again.
    fn check_the_validated_review_again(&mut self) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        self.save_sprint(&state)?;
        self.event(&json!({"event": "agreements-check-redone", "sprint": state.id, "reason": "the review it read is not the validated one"}))?;
        self.file_sprint_step(SprintStep::AgreementsCheck)
    }

    /// Tells the owner that no open issue serves the goal, in the lead's words, so the wait is not
    /// silent. Without Slack nothing is told.
    fn post_waiting(&self) -> Result<(), DaemonError> {
        let Some(channel) = &self.services.channel else {
            return crate::records::set_told_waiting(&self.store, None);
        };
        let Some((sprint, plan)) = self.sprint()?.and_then(|s| Some((s.id, s.plan?))) else {
            return Ok(());
        };
        let notice = ovenspring_integrations::channel::Notice {
            kind: ovenspring_integrations::channel::NoticeKind::WaitingForIssues,
            issue: None,
            text: format!("Goal: {}\n\n{}", self.goal()?, plan.message),
            preview: false,
            marker: None,
            thread: None,
            origin: self.origin(ovenspring_integrations::channel::Subject::Sprint(sprint)),
        };
        match channel.post_notice(&notice) {
            Ok(message) => crate::records::set_told_waiting(
                &self.store,
                Some(&crate::records::Told {
                    at: jiff::Timestamp::now().to_string(),
                    link: message.permalink,
                }),
            ),
            Err(e) => {
                crate::records::set_told_waiting(&self.store, None)?;
                self.event(&json!({"event": "channel-error", "error": e.0}))
            }
        }
    }

    fn post_sprint_decision(&mut self, kind: DecisionKind) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        let text = match kind {
            DecisionKind::Sprint => state.plan.as_ref().map(|p| p.message.clone()),
            DecisionKind::Review => state.review.as_ref().map(|r| r.message.clone()),
            DecisionKind::Spec
            | DecisionKind::Design
            | DecisionKind::Prototype
            | DecisionKind::Prd
            | DecisionKind::Merge
            | DecisionKind::Recovery
            | DecisionKind::Stopped => None,
        }
        .unwrap_or_else(|| {
            format!(
                "A step of sprint {} could not finish. Reply in this thread to run it again.",
                state.id
            )
        });
        // Every proposal and review opens with the goal it serves.
        let text = format!("Goal: {}\n\n{text}", self.goal()?);
        let title = match kind {
            DecisionKind::Review => "Sprint review".to_owned(),
            DecisionKind::Sprint
            | DecisionKind::Spec
            | DecisionKind::Design
            | DecisionKind::Prototype
            | DecisionKind::Prd
            | DecisionKind::Merge
            | DecisionKind::Recovery
            | DecisionKind::Stopped => "Sprint proposal".to_owned(),
        };
        // What a proposal proposes, fixed with the decision so a later delivery tells the same.
        let proposal = match (kind, &state.plan) {
            (DecisionKind::Sprint, Some(plan)) => {
                let secrets: Vec<&str> = self.services.secrets.iter().map(String::as_str).collect();
                Some(Proposal {
                    issues: plan.issues.len(),
                    purpose: crate::download::mask(&plan.purpose, &secrets),
                })
            }
            _ => None,
        };
        // What a review closes, fixed with the decision so the apply writes what was closed: the
        // review whose message the owner is shown, as the daemon validated it (`records::sprint`).
        let review = if kind == DecisionKind::Review {
            state.review.clone()
        } else {
            None
        };
        self.decide(DecisionRecord {
            text,
            proposal,
            review,
            ..self.new_decision(kind, None, title)?
        })
    }

    /// Puts the plan's issues not yet in the sprint on the board; `schedule` starts them.
    fn start_sprint_issues(&mut self) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        let Some(plan) = state.plan.clone() else {
            return Ok(());
        };
        let keys: Vec<String> = plan.issues.iter().map(|i| i.key.clone()).collect();
        for planned in &plan.issues {
            // Only issues in this sprint can hold it up; the lead's plan already ordered the rest.
            let deps = planned
                .depends_on
                .iter()
                .filter(|d| keys.contains(d))
                .cloned()
                .collect();
            let started = self.start_planned(&state.id, &planned.key, deps);
            self.settle_sprint(&format!("beginning {}", planned.key), started)?;
        }
        Ok(())
    }

    /// Puts one planned key into `sprint`: a held run of an earlier sprint is carried over, a
    /// fresh run begins from the snapshot intake admitted, and a run that ended before the sprint
    /// is filed under it as it ended.
    fn start_planned(
        &mut self,
        sprint: &str,
        key: &str,
        depends_on: Vec<String>,
    ) -> Result<(), DaemonError> {
        // Already in this sprint, whether still worked on or ended and moved to its history.
        if records::run(&self.store, key, Some(sprint))?.is_some() {
            return Ok(());
        }
        if let Some(record) = self.issue(key)? {
            // Its release files it under its own sprint first; a later pass decides again.
            if record.flow.stage.has_ended() {
                return Ok(());
            }
            return self.carry_over(record, sprint);
        }
        let snapshot = self.store.source(&format!("issues/{key}.md"));
        let selected = match fs::read_to_string(&snapshot) {
            Ok(text) => TrackerIssue::heading(key, &text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Only intake writes a snapshot, and none while the key is selected, so with none
                // a history entry is a run that ended before this sprint: it is filed here as it
                // ended, and no run begins on content intake never admitted for this sprint.
                if let Some(mut ended) = records::run(&self.store, key, None)? {
                    ended.sprint = Some(sprint.to_owned());
                    return records::keep_in_history(&self.store, &ended);
                }
                None
            }
            Err(e) => return Err(StoreError::io(&snapshot)(e).into()),
        };
        let (title, url) =
            selected.map_or_else(|| (key.to_owned(), None), |(title, url)| (title, Some(url)));
        let mut begun = IssueRecord::new(key, &title, depends_on, sprint);
        begun.url = url;
        self.begin_issue(&begun)
    }

    /// Moves the working record of an earlier sprint into `sprint`. A held run leaves its earlier
    /// sprint a copy of itself and of its prototype as the branch holds it, so that sprint still
    /// lists it as held, and is taken up again.
    fn carry_over(&mut self, mut record: IssueRecord, sprint: &str) -> Result<(), DaemonError> {
        let held = record.flow.stage == Stage::Held;
        if held {
            let tip = crate::worktree::branch_tip(&self.paths.repo, record.key());
            if let Err(e) = self.keep_prototype(&record, tip.as_deref()) {
                self.cleanup_error(
                    ("issue", record.key()),
                    &format!("keeping its prototype: {e}"),
                )?;
            }
            records::keep_in_history(&self.store, &record)?;
        }
        let to = Some(sprint.to_owned());
        if held {
            // In the save that takes it up: a record of `sprint` that says held would count as
            // settled there, and the sprint would never take it up.
            return self.apply_with(record.key(), Fact::TakenUp, |r| r.sprint = to);
        }
        record.sprint = to;
        self.save_issue(&record)
    }

    /// Starts queued issues whose dependencies are merged, and sends to the lead those with a
    /// dependency that will not merge, while fewer than `limits.issues_at_once` are under way.
    pub(crate) fn schedule(&mut self) -> Result<(), DaemonError> {
        let records = self.issues()?;
        let sprint = self.sprint()?;
        let limit = usize::try_from(self.config.limits.issues_at_once).unwrap_or(usize::MAX);
        let mut active = under_way(&records).count();
        // Every issue ends in a push: none starts while GitHub is not connected.
        let startable = self.services.github.is_some();
        for r in records.iter().filter(|r| r.flow.stage == Stage::Queued) {
            // Either way the issue leaves the queue for a stage that holds a slot.
            if active >= limit {
                break;
            }
            let theirs = match r.sprint.as_deref() {
                Some(id) => records::sprint_issues(&self.store, id)?,
                None => Vec::new(),
            };
            // Read from the sprint's issues on every pass, so an issue begun after its dependency
            // ended, one filed in the sprint as it ended included, learns of it too.
            if let Some(dependency) = lost_dependency(r, &theirs) {
                let told = self.apply(r.key(), Fact::DependencyLost { dependency });
                self.settle(
                    r.key(),
                    "telling it an issue it depends on will not merge",
                    told,
                )?;
                active += 1;
                continue;
            }
            if startable && unmerged_dependencies(r, &theirs).is_empty() {
                let started = self.apply(r.key(), Fact::DependenciesMerged);
                self.settle(r.key(), "starting it", started)?;
                active += 1;
            }
        }
        // Every issue of the running sprint settled: review it.
        if let Some(s) = sprint
            && s.stage == SprintStage::Running
            && plan_settled(&s, &records::sprint_issues(&self.store, &s.id)?)
        {
            self.sprint_fact(&SprintFact::IssuesSettled)?;
        }
        Ok(())
    }

    /// Records where the sprint review being launched reads the working agreements and knowledge,
    /// so its changes are applied only there.
    pub(crate) fn record_review_place(&self) -> Result<Option<ReviewPlace>, DaemonError> {
        self.update_review_place(|_, in_force| in_force)
    }

    /// Records that the review's agreements check being launched reads the other place than the
    /// review, when it does: it judges the review's whole-file changes against the files it reads,
    /// so it checks the review in neither place.
    pub(crate) fn record_check_place(&self) -> Result<Option<ReviewPlace>, DaemonError> {
        self.update_review_place(|review, in_force| {
            if review == in_force {
                review
            } else {
                ReviewPlace::Mixed
            }
        })
    }

    /// Puts back the review place a launch that did not start replaced, as `record_review_place`
    /// or `record_check_place` gave it.
    pub(crate) fn restore_review_place(
        &self,
        replaced: Option<ReviewPlace>,
    ) -> Result<(), DaemonError> {
        match replaced {
            Some(place) => self.update_review_place(|_, _| place).map(drop),
            None => Ok(()),
        }
    }

    /// Saves the sprint's review place as `place` gives it from the recorded one and the place
    /// in force; gives the recorded one when it changed.
    fn update_review_place(
        &self,
        place: impl FnOnce(ReviewPlace, ReviewPlace) -> ReviewPlace,
    ) -> Result<Option<ReviewPlace>, DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(None);
        };
        let mut record = records::review_record(&self.store, &state.id)?;
        let in_force = if self.config.agreements.in_repository {
            ReviewPlace::Repository
        } else {
            ReviewPlace::Machine
        };
        let place = place(record.place, in_force);
        if place == record.place {
            return Ok(None);
        }
        let replaced = std::mem::replace(&mut record.place, place);
        records::save_review_record(&self.store, &record)?;
        Ok(Some(replaced))
    }

    /// Applies the review's agreements and knowledge where the review was prepared and checked:
    /// on this machine at once, or in the repository through a pull request. Where they are kept
    /// now is not that place, the changes are dropped.
    fn apply_agreements(&mut self) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        if state.review.is_none() {
            return Ok(());
        }
        let record = records::review_record(&self.store, &state.id)?;
        if !self.review_applies(&state.id, &record) {
            return self.drop_agreements(&state);
        }
        let review = self.closed_review(&state, &record)?;
        if record.place == ReviewPlace::Machine {
            self.apply_on_this_machine(&state.id, &review)?;
            self.event(&json!({"event": "agreements-applied", "sprint": state.id}))?;
            return self.sprint_fact(&SprintFact::AgreementsMerged);
        }
        self.open_agreements_pr(&state, &review)
    }

    /// The review of the sprint as the owner closed it, from its decision in the isolated
    /// directory. The sprint's own record is open to launches, so what the factory writes comes
    /// only from here. A decision posted before decisions carried their review closed the sprint's
    /// review as it was then; that review was read in the repository, the only place then, and is
    /// applied only there, through the pull request, as it was then.
    fn closed_review(
        &self,
        state: &SprintState,
        record: &ReviewRecord,
    ) -> Result<SprintReviewOutput, DaemonError> {
        let id = &state.id;
        let before_reviews_were_kept = || {
            (record.place == ReviewPlace::Repository)
                .then(|| state.review.clone())
                .flatten()
        };
        self.decisions()?
            .into_iter()
            .rev()
            .filter(|d| d.kind == DecisionKind::Review && d.sprint.as_deref() == Some(id.as_str()))
            .find(|d| {
                d.answer
                    .as_ref()
                    .is_some_and(|a| a.kind == AnswerKind::Approve)
            })
            .and_then(|d| d.review.or_else(before_reviews_were_kept))
            .ok_or_else(|| {
                DaemonError::NoRecord(format!(
                    "the sprint review the owner closed for sprint {id}"
                ))
            })
    }

    /// Whether the review's changes are applied rather than dropped: the place they were prepared
    /// and checked in is the place in force, or their apply on this machine already reached the
    /// point from which it is finished whatever the setting says now.
    fn review_applies(&self, id: &str, record: &ReviewRecord) -> bool {
        self.ready_to_put_in_place(id).is_dir()
            || record.applies(self.config.agreements.in_repository)
    }

    /// Where sprint `id`'s review is applied on this machine: its folders are built whole under
    /// `next`, which is then renamed `ready`. From that rename on, the apply is decided, and a
    /// retry, after a failure or a stop, only puts in place what `ready` still holds.
    fn ready_to_put_in_place(&self, id: &str) -> std::path::PathBuf {
        self.store
            .isolated()
            .join("applying")
            .join(id)
            .join("ready")
    }

    /// Writes the review's changes over the approved files kept on this machine as one change:
    /// both folders are made whole beside them first and only then put in their place, so a write
    /// that fails, and a review dropped after it, leave the approved files as they were.
    fn apply_on_this_machine(
        &self,
        id: &str,
        review: &SprintReviewOutput,
    ) -> Result<(), DaemonError> {
        let ready = self.ready_to_put_in_place(id);
        let approved = [self.store.agreements(), self.store.knowledge()];
        if !ready.is_dir() {
            // What an earlier sprint's apply, or this one's unfinished build, left.
            let applying = self.store.isolated().join("applying");
            remove_dir_if_present(&applying)?;
            let next = applying.join(id).join("next");
            let changes: [Vec<(&str, &str)>; 2] = [
                review
                    .agreements
                    .iter()
                    .map(|a| (a.file.as_str(), a.content.as_str()))
                    .collect(),
                review
                    .knowledge
                    .iter()
                    .map(|k| (k.file.as_str(), k.content.as_str()))
                    .collect(),
            ];
            for (folder, changes) in approved.iter().zip(changes) {
                let built = next.join(folder.file_name().unwrap_or_default());
                crate::copy_tree(folder, &built).map_err(StoreError::io(&built))?;
                for (file, content) in changes {
                    write_whole(&built.join(file), content)?;
                }
            }
            fs::rename(&next, &ready).map_err(StoreError::io(&next))?;
        }
        for folder in &approved {
            let built = ready.join(folder.file_name().unwrap_or_default());
            if built.is_dir() {
                remove_dir_if_present(folder)?;
                fs::rename(&built, folder).map_err(StoreError::io(&built))?;
            }
        }
        Ok(())
    }

    /// Leaves the review's changes unapplied in either place and ends the sprint. A pull request
    /// already open stays on GitHub as it is, for the owner to merge or close.
    fn drop_agreements(&mut self, state: &SprintState) -> Result<(), DaemonError> {
        self.event(&match state.agreements_pr {
            Some(pr) => json!({"event": "agreements-dropped", "sprint": state.id, "pr": pr}),
            None => json!({"event": "agreements-dropped", "sprint": state.id}),
        })?;
        self.sprint_fact(&SprintFact::AgreementsDropped)
    }

    /// Writes the review's agreements and knowledge on a branch from the base and opens their pull
    /// request.
    fn open_agreements_pr(
        &mut self,
        state: &SprintState,
        review: &SprintReviewOutput,
    ) -> Result<(), DaemonError> {
        let key = format!("agreements-{}", state.id);
        let base = self.config.repo.base_branch.clone();
        let worktree = crate::worktree::ensure(&self.paths.repo, &self.store, &key, &base)?;
        let agreements = worktree.join(&self.config.agreements.path);
        for a in &review.agreements {
            write_whole(&agreements.join(a.file.as_str()), &a.content)?;
        }
        let knowledge = worktree.join(&self.config.knowledge.path);
        for k in &review.knowledge {
            write_whole(&knowledge.join(&k.file), &k.content)?;
        }
        // A folder the review never wrote to is not there for git to add.
        let written: Vec<&str> = [
            self.config.agreements.path.as_str(),
            self.config.knowledge.path.as_str(),
        ]
        .into_iter()
        .filter(|dir| worktree.join(dir).exists())
        .collect();
        if !written.is_empty() {
            let mut add = vec!["add", "-A", "--"];
            add.extend(written);
            git(&worktree, &add)?;
        }
        // A retry after a failure further on finds the change already committed.
        let staged = git(&worktree, &["diff", "--cached", "--quiet"]).is_err();
        if staged {
            let account = self.github()?.viewer()?;
            git_as(
                &worktree,
                &account,
                &[
                    "commit",
                    "-q",
                    "-m",
                    &format!(
                        "Update working agreements and knowledge after sprint {}",
                        state.id
                    ),
                ],
            )?;
        }
        let branch = crate::worktree::branch_for(&key);
        let gh = self
            .services
            .github
            .clone()
            .ok_or_else(|| DaemonError::Launch("no GitHub connection is configured".into()))?;
        // A retry after an interrupted opening finds the pull request already open: it is pushed
        // with only its own head, as an issue's push with an open pull request is.
        let open = gh.open_pull_for_branch(&branch)?;
        let target = open.is_none().then_some(base.as_str());
        if !self.push_agreements(&worktree, &branch, target)? {
            return Ok(());
        }
        let pull = match open {
            Some(p) => p,
            None => gh.open_pull(&NewPull {
                head: &branch,
                base: &base,
                title: &format!("Working agreements and knowledge after sprint {}", state.id),
                body: "What the sprint review changed in how the factory works and what it knows.\n\nOpened by Oven Spring.",
            })?,
        };
        let needs_approval = match gh.standing(pull.number) {
            Ok(standing) => Some(standing.review == ReviewDecision::Required),
            Err(e) => {
                self.event(&json!({"event": "github-error", "error": e.to_string()}))?;
                None
            }
        };
        let mut next = state.clone();
        next.agreements_pr = Some(pull.number);
        next.agreements_url = Some(pull.url.clone());
        next.agreements_need_approval = needs_approval == Some(true);
        next.agreements_pushed_at = Some(jiff::Timestamp::now().to_string());
        self.save_sprint(&next)?;
        self.tell_agreements_pr(&state.id, &pull.url, needs_approval)?;
        self.event(&json!({"event": "agreements-pr", "sprint": state.id, "pr": pull.number}))
    }

    /// Tells the owner, in the sprint review's thread, what the agreements pull request waits on
    /// from them. `needs_approval` is `None` when GitHub could not say.
    fn tell_agreements_pr(
        &mut self,
        sprint: &str,
        url: &str,
        needs_approval: Option<bool>,
    ) -> Result<(), DaemonError> {
        let thread = self
            .decisions()?
            .into_iter()
            .rev()
            .find(|d| d.kind == DecisionKind::Review && d.sprint.as_deref() == Some(sprint))
            .and_then(|d| d.message);
        // Without Slack the session lists the pull request (`session::requests`).
        let (Some(m), Some(channel)) = (thread, &self.services.channel) else {
            return Ok(());
        };
        // The owner's part comes first, or the pull request waits on them unnoticed. The address
        // ends the reply: Slack links punctuation that follows it.
        let note = match (self.config.merge.by, needs_approval) {
            (MergeBy::Factory, Some(true)) => {
                "To finish the sprint, approve the working agreements and knowledge on GitHub. This repository requires an approving review, so they stay unmerged until you approve. The factory then merges them and proposes the next sprint."
            }
            (MergeBy::Factory, Some(false)) => {
                "The factory merges the working agreements and knowledge once their checks pass, then proposes the next sprint. Nothing is needed from you."
            }
            (MergeBy::Factory, None) => {
                "The factory merges the working agreements and knowledge once GitHub allows it, then proposes the next sprint. If GitHub asks for an approving review, approve them there."
            }
            (MergeBy::Owner, Some(true)) => {
                "To finish the sprint, approve and merge the working agreements and knowledge on GitHub. This repository requires an approving review before they can merge. The next sprint is proposed once they are merged."
            }
            (MergeBy::Owner, Some(false) | None) => {
                "To finish the sprint, merge the working agreements and knowledge on GitHub. The next sprint is proposed once they are merged."
            }
        };
        let note = format!("{note}\n{url}");
        let at = ovenspring_integrations::channel::MessageRef {
            channel: m.channel,
            ts: m.ts,
            permalink: m.permalink,
        };
        if let Err(e) = channel.reply(&at, &note) {
            self.event(&json!({"event": "channel-error", "error": e.0}))?;
        }
        Ok(())
    }

    /// Puts the agreements pull request through the merge gate (`merge.by = factory`), or waits
    /// for the owner to merge it (`owner`); either way the next sprint starts once it is merged.
    /// The owner approved its changes with the sprint review, before the pull request existed. It
    /// is read as an issue's is: merged by anyone ends the wait, and what keeps it from merging that
    /// no agent can fix in an agreements file (failed checks, a close, a conflict) goes to the lead.
    pub(crate) fn poll_agreements(&mut self) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        let stopped_applying = state.resume.as_deref() == Some(&SprintStage::ApplyingAgreements);
        if state.stage != SprintStage::ApplyingAgreements && !stopped_applying {
            return Ok(());
        }
        let read = self.poll_agreements_pr(&state, stopped_applying);
        self.settle_sprint("applying the working agreements", read)
    }

    fn poll_agreements_pr(
        &mut self,
        state: &SprintState,
        stopped: bool,
    ) -> Result<(), DaemonError> {
        // Before anything is applied, followed, pushed or merged: the changes apply nowhere else
        // than where they were prepared and checked. A stop on them ends with them.
        let record = records::review_record(&self.store, &state.id)?;
        if !self.review_applies(&state.id, &record) {
            if stopped {
                self.resume_sprint()?;
            }
            return self.drop_agreements(state);
        }
        let Some(pr) = state.agreements_pr else {
            // Opening the pull request failed earlier: try again.
            return if stopped {
                Ok(())
            } else {
                self.apply_agreements()
            };
        };
        let Some(gh) = self.services.github.clone() else {
            return Ok(());
        };
        let branch = crate::worktree::branch_for(&format!("agreements-{}", state.id));
        let pull = gh.pull(pr)?;
        match pull.state {
            PullState::Merged => {
                if stopped {
                    self.resume_sprint()?;
                }
                self.delete_branch(("sprint", &state.id), &branch)?;
                return self.sprint_fact(&SprintFact::AgreementsMerged);
            }
            PullState::Closed if !stopped => {
                return self.sprint_fact(&SprintFact::Stopped {
                    operation: "the agreements pull request".into(),
                    error: format!("{} was closed without being merged", pull.url),
                });
            }
            PullState::Closed | PullState::Open => {}
        }
        let refreshed;
        let need_approval = gh.standing(pr)?.review == ReviewDecision::Required;
        let state = if need_approval == state.agreements_need_approval {
            state
        } else {
            refreshed = SprintState {
                agreements_need_approval: need_approval,
                ..state.clone()
            };
            self.save_sprint(&refreshed)?;
            &refreshed
        };
        if stopped || self.config.merge.by == MergeBy::Owner {
            return Ok(());
        }
        let name = format!("agreements-{}", state.id);
        let subject = Subject {
            worktree: self.store.worktree(&name),
            name,
            log: ("sprint", state.id.clone()),
            pr,
            branch: branch.clone(),
            pushed_at: state.agreements_pushed_at.clone(),
            declared: BTreeSet::new(),
            owner: OwnerApprovals::Given(BTreeSet::from([Approval::FactoryConfiguration])),
        };
        match self.gate(&subject)? {
            Some(Gated::Merged) => {
                self.delete_branch(("sprint", &state.id), &branch)?;
                self.sprint_fact(&SprintFact::AgreementsMerged)
            }
            Some(Gated::Waiting(Wait::Return(Return::Push))) => {
                let target = self.target_of(Some(&pull));
                if self.push_agreements(&subject.worktree, &branch, Some(&target))? {
                    let mut next = state.clone();
                    next.agreements_pushed_at = Some(jiff::Timestamp::now().to_string());
                    self.save_sprint(&next)?;
                }
                Ok(())
            }
            Some(Gated::Waiting(Wait::Return(Return::Ci)))
                if let Some(failed) = self.failed_checks(&pull.head_sha)? =>
            {
                self.sprint_fact(&SprintFact::Stopped {
                    operation: "the agreements pull request's checks".into(),
                    error: format!("failed on {}: {}", pull.head_sha, failed.join(", ")),
                })
            }
            Some(Gated::Waiting(wait)) => {
                let waiting = format!("{wait:?}");
                if self.agreements_waiting.as_deref() == Some(waiting.as_str()) {
                    return Ok(());
                }
                self.event(
                    &json!({"event": "agreements-gate", "sprint": state.id, "decision": waiting}),
                )?;
                self.agreements_waiting = Some(waiting);
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Pushes the agreements branch after bringing in its current head and `target` when a base
    /// is due, as an issue's push does. A conflict, which no agent resolves in an agreements
    /// file, goes to the lead; `Ok(false)` then.
    fn push_agreements(
        &mut self,
        worktree: &std::path::Path,
        branch: &str,
        target: Option<&str>,
    ) -> Result<bool, DaemonError> {
        if !self.bring_in(worktree, branch, target)? {
            self.sprint_fact(&SprintFact::Stopped {
                operation: "bringing the base into the agreements".into(),
                error: "the merge conflicted".into(),
            })?;
            return Ok(false);
        }
        git_remote(
            worktree,
            &self.github()?.git_remote(),
            &["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")],
        )?;
        Ok(true)
    }

    /// Records the sprint as ended and begins the next one, which the lead proposes.
    /// The record of the sprint that ended last, which holds its review, and the owner's replies
    /// to that review: what the owner said about the result is the next plan's to answer.
    fn last_review_and_its_replies(&self) -> Result<Vec<String>, DaemonError> {
        let Some(last) = self.store.record_names("sprints")?.into_iter().max() else {
            return Ok(Vec::new());
        };
        let mut refs = vec![
            self.store
                .root()
                .join(Store::sprint_record(&last))
                .display()
                .to_string(),
        ];
        refs.extend(
            self.decisions()?
                .into_iter()
                .filter(|d| d.kind == DecisionKind::Review && d.sprint.as_deref() == Some(&last))
                .map(|d| self.store.source(&format!("answers/{}.md", d.id)))
                .filter(|p| p.exists())
                .map(|p| p.display().to_string()),
        );
        Ok(refs)
    }

    fn end_sprint(&mut self) -> Result<(), DaemonError> {
        let Some(state) = self.sprint()? else {
            return Ok(());
        };
        let mut ended = state.clone();
        ended.ended_at = Some(jiff::Timestamp::now().to_string());
        self.store
            .write_record(&Store::sprint_record(&state.id), &ended)?;
        let checkout = format!("agreements-{}", state.id);
        let branch = match crate::worktree::branch_tip(&self.paths.repo, &checkout) {
            Some(tip) => LocalBranch::Delete { tip },
            None => LocalBranch::Keep,
        };
        self.remove_checkout(("sprint", &state.id), &checkout, branch)?;
        let id = self.new_sprint_id()?;
        let (next, actions) = sprint::begin(&id);
        self.save_sprint(&next)?;
        self.event(&json!({"event": "sprint-begun", "sprint": id, "after": state.id}))?;
        self.sprint_actions(&actions)
    }
}

/// Writes a file the review gives whole, or deletes it when the review leaves it empty.
fn create_parent(path: &std::path::Path) -> Result<(), DaemonError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(StoreError::io(dir))?;
    }
    Ok(())
}

fn remove_dir_if_present(dir: &std::path::Path) -> Result<(), DaemonError> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(StoreError::io(dir)(e).into()),
        _ => Ok(()),
    }
}

fn write_whole(path: &std::path::Path, content: &str) -> Result<(), DaemonError> {
    if content.trim().is_empty() {
        if path.exists() {
            fs::remove_file(path).map_err(StoreError::io(path))?;
        }
        return Ok(());
    }
    create_parent(path)?;
    fs::write(path, content).map_err(StoreError::io(path))?;
    Ok(())
}

/// Whether every planned issue is in the sprint and has ended, among the sprint's `issues`. The
/// plan decides, since putting its issues on the board can stop partway.
fn plan_settled(sprint: &SprintState, issues: &[IssueRecord]) -> bool {
    sprint.plan.as_ref().is_some_and(|plan| {
        plan.issues.iter().all(|planned| {
            issues.iter().any(|r| {
                r.key() == planned.key
                    && r.sprint.as_deref() == Some(sprint.id.as_str())
                    && r.flow.stage.is_finished()
            })
        })
    })
}

/// An issue `record` depends on that finished without merging, dropped or held for the review,
/// read among `issues`, the issues of its own sprint (dependencies are keys of the same plan): it
/// would wait on it for good.
fn lost_dependency(record: &IssueRecord, issues: &[IssueRecord]) -> Option<String> {
    record
        .depends_on
        .iter()
        .find(|dep| {
            issues.iter().any(|r| {
                r.key() == dep.as_str()
                    && r.flow.stage.is_finished()
                    && r.flow.stage != Stage::Merged
            })
        })
        .cloned()
}

/// The issues that have started and not ended: each holds one of `limits.issues_at_once`.
pub(crate) fn under_way(issues: &[IssueRecord]) -> impl Iterator<Item = &IssueRecord> {
    issues
        .iter()
        .filter(|r| r.flow.stage != Stage::Queued && !r.flow.stage.is_finished())
}

/// The issues `record` depends on that are not merged; it starts once there are none.
pub(crate) fn unmerged_dependencies(record: &IssueRecord, issues: &[IssueRecord]) -> Vec<String> {
    record
        .depends_on
        .iter()
        .filter(|dep| {
            !issues
                .iter()
                .any(|r| r.key() == dep.as_str() && r.flow.stage == Stage::Merged)
        })
        .cloned()
        .collect()
}

const SPRINT_ID_FORMAT: &str = "%Y%m%d-%H%M%S";

/// The id of a sprint beginning at `now`, at least a second after the latest of `earlier`: a sprint
/// can end within the second it began, and ids must stay unique and in the order sprints began.
fn sprint_id(now: DateTime, earlier: &[String]) -> String {
    let after_latest = earlier
        .iter()
        .filter_map(|id| DateTime::strptime(SPRINT_ID_FORMAT, id).ok())
        .max()
        .and_then(|latest| latest.checked_add(SignedDuration::from_secs(1)).ok());
    after_latest
        .map_or(now, |after| now.max(after))
        .strftime(SPRINT_ID_FORMAT)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime {
        DateTime::strptime("%Y-%m-%d %H:%M:%S%.f", text).unwrap()
    }

    #[test]
    fn a_sprint_beginning_in_the_second_the_latest_began_takes_the_next_second() {
        let earlier = ["20261129-071705", "s1", "20261129-071704"].map(str::to_owned);

        let id = sprint_id(at("2026-11-29 07:17:05.900"), &earlier);

        assert_eq!(id, "20261129-071706");
    }

    #[test]
    fn a_sprint_beginning_after_the_latest_takes_its_own_time() {
        let earlier = ["20261129-071705".to_owned()];

        let id = sprint_id(at("2026-11-29 08:00:00.100"), &earlier);

        assert_eq!(id, "20261129-080000");
    }
}
