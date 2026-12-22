//! The issue's branch and pull request: pushing, waiting for checks and review bots, taking in
//! comments, answering them, and the merge gate.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use ovenspring_core::flow::{Fact, NewComments, Stage};
use ovenspring_core::gate::{self, Return, Reviews, Verdict, View, Wait};
use ovenspring_core::output::{Approval, Disposition, StepOutput};
use ovenspring_core::step::Step;
use ovenspring_integrations::channel::DecisionKind;
use ovenspring_integrations::comments::{self, Trust, is_configured_bot};
use ovenspring_integrations::github::{
    BranchRules, Check, CheckState, Comment, CommentKind, GitHub, MergeOutcome, MergeState,
    NewPull, Permission, Pull, PullState, Review, ReviewDecision, ReviewState,
};
use ovenspring_integrations::http::{HttpError, Unanswered};
use serde_json::json;

use crate::errors::{ErrorKey, Failure, Via, out_of_reach, unanswered_cause};
use crate::issues::{Dispatch, IssueRecord};
use crate::owner::{DecisionRecord, DecisionStatus};
use crate::stops::GitReach;
use crate::worktree::{GitError, git, git_as, git_remote, merge_is_open};
use crate::{Daemon, DaemonError};

/// Whether the checks on a commit passed: every check reported on it finished and succeeded, and
/// every check the base branch requires is among them. `None` while any is still to report. A
/// commit with no check at all passes only once `quiet` says CI had time to show itself, since
/// checks appear a few seconds after a push. A review bot's check is not CI.
pub fn checks_result(checks: &[Check], rules: &BranchRules, quiet: bool) -> Option<bool> {
    // A review bot's check is waited for with the bots, under their own limit.
    let checks: Vec<&Check> = checks
        .iter()
        .filter(|c| c.name != CLAUDE_REVIEW_CHECK)
        .collect();
    if checks.iter().any(|c| c.state == CheckState::Failure) {
        return Some(false);
    }
    if checks.iter().any(|c| c.state == CheckState::Pending)
        || !rules
            .required_checks
            .iter()
            .all(|r| checks.iter().any(|c| &c.name == r))
    {
        return None;
    }
    (!checks.is_empty() || quiet).then_some(true)
}

/// How far one review bot has got on the pushed commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotProgress {
    /// Its review of this commit is under way.
    Pending,
    Done,
    /// It has left no trace on the pull request.
    Absent,
}

/// The check run Claude Code Review reports under.
pub const CLAUDE_REVIEW_CHECK: &str = "Claude Code Review";

/// Claude Code Review, from its check run on the commit.
pub fn claude_progress(checks: &[Check]) -> BotProgress {
    match checks.iter().find(|c| c.name == CLAUDE_REVIEW_CHECK) {
        None => BotProgress::Absent,
        Some(c) if c.state == CheckState::Pending => BotProgress::Pending,
        Some(_) => BotProgress::Done,
    }
}

/// The Codex connector keeps its progress in a pull request comment as
/// `codex-review-state:v1 {json} -->`; it is done when every review it started has completed on
/// this commit. Only a configured bot's comment counts, as for the comments taken in: anyone can
/// comment on a pull request, and the progress decides how long the merge waits.
pub fn codex_progress(comments: &[Comment], sha: &str, bots: &[String]) -> BotProgress {
    let Some(state) = comments
        .iter()
        .filter(|c| c.kind == CommentKind::IssueComment && is_configured_bot(c, bots))
        .filter_map(|c| codex_state(&c.body))
        .next_back()
    else {
        return BotProgress::Absent;
    };
    let done = state
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::values)
        .filter(|review| review.get("status").is_some())
        .all(|review| {
            review.get("commit_sha").and_then(serde_json::Value::as_str) == Some(sha)
                && review.get("status").and_then(serde_json::Value::as_str) == Some("completed")
        });
    if done {
        BotProgress::Done
    } else {
        BotProgress::Pending
    }
}

fn codex_state(body: &str) -> Option<serde_json::Value> {
    const MARK: &str = "codex-review-state:v1 ";
    let start = body.find(MARK)? + MARK.len();
    let rest = body.get(start..)?;
    let end = rest.find(" -->")?;
    serde_json::from_str(rest.get(..end)?).ok()
}

/// The pull request's description: the issue's outcome, its key and its design document.
fn pull_body(record: &IssueRecord, decided: &[DecisionRecord]) -> String {
    let outcome = match record.output(Step::Requirements) {
        Some(StepOutput::Requirements(r)) => r.convergence.outcome,
        _ => record.title.clone(),
    };
    let design = record
        .design_path()
        .map(|p| format!("\nDesign: `{p}`"))
        .unwrap_or_default();
    // Links, not the words: what the owner wrote stays in Slack, where it was said.
    let links: String = decided
        .iter()
        .filter_map(|d| {
            let link = d.message.as_ref()?.permalink.as_deref()?;
            Some(format!("\n- {}: {link}", exchange_name(d)?))
        })
        .collect();
    let decided = if links.is_empty() {
        String::new()
    } else {
        format!("\n\nDecided with the owner in Slack:{links}")
    };
    format!(
        "{outcome}\n\nIssue: {}{design}{decided}\n\nOpened by Oven Spring.",
        record.key()
    )
}

/// What an answered exchange with the owner was, when no document records its answer: the
/// questions of a failure or a review finding, a recovery, a stop. A question from requirements or
/// design is answered in the documents the pull request carries.
fn exchange_name(d: &DecisionRecord) -> Option<&'static str> {
    if d.status != DecisionStatus::Answered {
        return None;
    }
    match (d.kind, d.asked_by) {
        (DecisionKind::Spec, Some(Step::Exception)) => {
            Some("The lead's question when the work could not go on")
        }
        (DecisionKind::Recovery, _) => Some("A recovery the lead proposed"),
        (DecisionKind::Stopped, _) => Some("A stop the owner resolved"),
        _ => None,
    }
}

/// The pull request's reviews as the factory acts on them, by each reviewer's latest deciding
/// review (an approval, a change request, or a dismissed approval).
struct ReviewStanding {
    changes_requested: bool,
    /// Who requested changes, and whose approval was dismissed: asked again after every push.
    ask_again: BTreeSet<String>,
    /// People, not bots, whose reviews are all comments: asked again after a push only while a
    /// required approval is missing, since nothing else asks them for it.
    commented_only: BTreeSet<String>,
}

fn review_standing(reviews: &[Review]) -> ReviewStanding {
    let mut latest: BTreeMap<&str, ReviewState> = BTreeMap::new();
    let mut commented: BTreeSet<&str> = BTreeSet::new();
    for r in reviews {
        match r.state {
            ReviewState::Approved | ReviewState::ChangesRequested | ReviewState::Dismissed => {
                latest.insert(&r.author, r.state);
            }
            ReviewState::Commented if !r.author_is_bot => {
                commented.insert(&r.author);
            }
            ReviewState::Commented | ReviewState::Pending => {}
        }
    }
    let changes_requested = latest.values().any(|s| *s == ReviewState::ChangesRequested);
    let ask_again = latest
        .iter()
        .filter(|(_, s)| matches!(s, ReviewState::ChangesRequested | ReviewState::Dismissed))
        .map(|(a, _)| (*a).to_owned())
        .collect();
    let commented_only = commented
        .into_iter()
        .filter(|a| !latest.contains_key(a))
        .map(str::to_owned)
        .collect();
    ReviewStanding {
        changes_requested,
        ask_again,
        commented_only,
    }
}

impl Daemon {
    pub(crate) fn github(&self) -> Result<&dyn GitHub, DaemonError> {
        self.services
            .github
            .as_deref()
            .ok_or_else(|| DaemonError::Launch("no GitHub connection is configured".into()))
    }

    /// Bring in the configured base on the opening push, and the PR's target when the gate
    /// requests a base update. Every push incorporates remote changes to the issue branch.
    pub(crate) fn push(&mut self, key: &str) -> Result<Option<Fact>, DaemonError> {
        let record = self.record_of(key)?;
        let worktree = self.worktree_of(key);
        let branch = record.branch();
        let open = self.open_pull_of(&record)?;
        let target = match &open {
            None => Some(self.config.repo.base_branch.clone()),
            Some(pull) if record.flow.base_due => Some(self.target_of(Some(pull))),
            Some(_) => None,
        };
        match self.merged_into(key, || self.bring_in(&worktree, &branch, target.as_deref()))? {
            BroughtIn::Merged => {}
            BroughtIn::LeftOpen => {
                self.event(&json!({"event": "push-conflict", "issue": key}))?;
                return Ok(Some(Fact::PushConflict {
                    base: target.is_some(),
                }));
            }
            BroughtIn::NotStarted(e) => return Err(e.into()),
        }
        let remote = self.github()?.git_remote();
        let pushed = git_remote(
            &worktree,
            &remote,
            &["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")],
        )
        .and_then(|_| git(&worktree, &["rev-parse", "HEAD"]));
        let sha = match pushed {
            Ok(sha) => sha,
            // `origin` answered and refused the push (a hook, most often): the quality run corrects
            // what it said. Otherwise the failure is classified like any other (out of reach,
            // refused locally or a refused token), and the issue stays in `pushing`.
            Err(e)
                if git_remote(
                    &worktree,
                    &remote,
                    &["ls-remote", "-q", "--exit-code", "origin", "HEAD"],
                )
                .is_ok() =>
            {
                self.refused(key, "push", &e.to_string())?;
                return Ok(Some(Fact::PushRefused));
            }
            Err(e) => return Err(e.into()),
        };
        let decided: Vec<DecisionRecord> = self
            .decisions()?
            .into_iter()
            .filter(|d| d.issue.as_deref() == Some(key))
            .collect();
        let body = pull_body(&record, &decided);
        let gh = self.github()?;
        let pull = match open {
            Some(p) => {
                // What was decided with the owner since the last push reaches the body.
                if let Err(e) = gh.set_pull_body(p.number, &body) {
                    self.github_error(key, &e)?;
                }
                p
            }
            None => gh.open_pull(&NewPull {
                head: &branch,
                base: &self.config.repo.base_branch,
                title: &format!("{key}: {}", record.title),
                body: &body,
            })?,
        };
        if record.pushed_sha.is_some() {
            self.ask_again(key, gh, pull.number)?;
        }
        self.update_issue(key, |r| {
            r.flow.pr = Some(pull.number);
            r.pr_url = Some(pull.url.clone());
            r.ci_rerun = None;
            r.pushed_sha = Some(sha.clone());
            r.pushed_at = Some(jiff::Timestamp::now().to_string());
        })?;
        self.event(&json!({"event": "pushed", "issue": key, "sha": sha, "pr": pull.number}))?;
        self.answer_comments(key, true)?;
        Ok(Some(Fact::Pushed))
    }

    /// Asks reviewers to review again after a push. When GitHub cannot be reached for a read or a
    /// request, the push fails and is tried again on the next pass, so no one is left unasked
    /// while a required approval waits on them. What GitHub refuses is logged and left out. Each
    /// reviewer is asked on their own, since GitHub refuses a whole request naming anyone it
    /// cannot ask, such as a former collaborator.
    fn ask_again(&self, key: &str, gh: &dyn GitHub, number: u64) -> Result<(), DaemonError> {
        let mut asked = Vec::new();
        for login in self.reviewers_to_ask_again(key, gh, number)? {
            let request = gh.request_reviewers(number, std::slice::from_ref(&login));
            if self.answered(key, request)?.is_some() {
                asked.push(login);
            }
        }
        if !asked.is_empty() {
            self.event(&json!({"event": "review-requested", "issue": key, "reviewers": asked}))?;
        }
        Ok(())
    }

    fn reviewers_to_ask_again(
        &self,
        key: &str,
        gh: &dyn GitHub,
        number: u64,
    ) -> Result<BTreeSet<String>, DaemonError> {
        let Some(reviews) = self.answered(key, gh.reviews(number))? else {
            return Ok(BTreeSet::new());
        };
        let standing = review_standing(&reviews);
        let mut again = standing.ask_again;
        if standing.commented_only.is_empty() {
            return Ok(again);
        }
        // A change request also holds back the approval the rules require; once it turns into an
        // approval, the approvals still missing come from those asked now.
        let approval_missing = self.answered(key, gh.standing(number))?.is_some_and(|s| {
            matches!(
                s.review,
                ReviewDecision::Required | ReviewDecision::ChangesRequested
            )
        });
        if !approval_missing {
            return Ok(again);
        }
        // Only someone with write access can give the approval the rules count.
        for login in standing.commented_only {
            if self
                .answered(key, gh.permission(&login))?
                .is_some_and(|p| p >= Permission::Write)
            {
                again.insert(login);
            }
        }
        Ok(again)
    }

    /// GitHub's answer; `None` when it refused, which is logged. A failure to reach it is an
    /// error, which the caller's pass tries again.
    fn answered<T>(
        &self,
        key: &str,
        result: Result<T, HttpError>,
    ) -> Result<Option<T>, DaemonError> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(e) if out_of_reach(&e).is_some() => Err(e.into()),
            Err(e) => self.github_error(key, &e).map(|()| None),
        }
    }

    /// The names of the checks that failed on `sha`, once every check finished and one failed.
    pub(crate) fn failed_checks(&self, sha: &str) -> Result<Option<Vec<String>>, DaemonError> {
        let gh = self.github()?;
        let rules = gh.branch_rules(&self.config.repo.base_branch)?;
        let checks = gh.checks(sha)?;
        Ok((checks_result(&checks, &rules, true) == Some(false)).then(|| failures(&checks)))
    }

    /// The branch's open pull request: the recorded one while it is open, else the one GitHub
    /// finds open for the branch (a push that opened it may have stopped before recording it, or
    /// the recorded one was closed and another reopened).
    pub(crate) fn open_pull_of(&self, record: &IssueRecord) -> Result<Option<Pull>, DaemonError> {
        let gh = self.github()?;
        if let Some(n) = record.flow.pr {
            let pull = gh.pull(n)?;
            if pull.state == PullState::Open {
                return Ok(Some(pull));
            }
        }
        Ok(gh.open_pull_for_branch(&record.branch())?)
    }

    /// The branch a push brings in as the base: the open pull request's target on GitHub, which
    /// GitHub measures conflicts and staleness against, else the configured base an opening
    /// targets.
    pub(crate) fn target_of(&self, open: Option<&Pull>) -> String {
        open.and_then(|p| p.base.clone())
            .unwrap_or_else(|| self.config.repo.base_branch.clone())
    }

    /// Merges the branch's current head on `origin` (what anyone pushed to it), and `target` when
    /// a base is due, into the worktree before a push.
    pub(crate) fn bring_in(
        &self,
        worktree: &std::path::Path,
        branch: &str,
        target: Option<&str>,
    ) -> Result<BroughtIn, DaemonError> {
        let refs: Vec<&str> = target
            .into_iter()
            .chain(self.on_origin(worktree, branch)?.then_some(branch))
            .collect();
        if refs.is_empty() {
            return Ok(BroughtIn::Merged);
        }
        merge_from_origin(worktree, self.github()?, &refs)
    }

    /// Whether `branch` exists on `origin`: a branch never pushed has no head there to bring in.
    pub(crate) fn on_origin(
        &self,
        worktree: &std::path::Path,
        branch: &str,
    ) -> Result<bool, DaemonError> {
        let head = format!("refs/heads/{branch}");
        Ok(git_remote(
            worktree,
            &self.github()?.git_remote(),
            &["ls-remote", "-q", "--exit-code", "origin", &head],
        )
        .is_ok())
    }

    pub(crate) fn github_error(&self, key: &str, e: &HttpError) -> Result<(), DaemonError> {
        self.event(&json!({"event": "github-error", "issue": key, "error": e.to_string()}))
    }

    /// One look at GitHub for every issue with a pull request; what fails for one issue is that
    /// issue's (`settle`), and the others are still read.
    pub(crate) fn poll_pull_requests(&mut self) -> Result<(), DaemonError> {
        let Some(gh) = self.services.github.clone() else {
            return Ok(());
        };
        // While GitHub is out of reach, each way that failed is asked whether it answers again;
        // they all answering only lets the error clear at the pass's end, since a read below can
        // still fail as out of reach.
        if let Some(open) = self.errors.state.open().get(&ErrorKey::GithubUnreachable) {
            let via = open.via.clone();
            let mut answered = true;
            if via.contains(&Via::Api)
                && let Err(e) = gh.viewer()
                && let Some((why, cause)) = out_of_reach(&e)
            {
                self.failed(
                    ErrorKey::GithubUnreachable,
                    Failure {
                        event: json!({"event": "service-unreachable", "operation": "checking that GitHub answers",
                                      "error": e.to_string(), "why": why}),
                        cause,
                        via: Some(Via::Api),
                        reason: None,
                    },
                )?;
                // The reads below would fail the same way.
                return Ok(());
            }
            if via.contains(&Via::Git) {
                match self.probe_git() {
                    GitReach::Answers => {}
                    // Not GitHub answering: the operations that meet the refusal count it.
                    GitReach::Refused => answered = false,
                    GitReach::OutOfReach => {
                        let why = Unanswered::NoConnection;
                        self.failed(
                            ErrorKey::GithubUnreachable,
                            Failure {
                                event: json!({"event": "service-unreachable", "operation": "checking that origin answers",
                                              "error": "origin does not answer", "why": why}),
                                cause: unanswered_cause(why, None),
                                via: Some(Via::Git),
                                reason: None,
                            },
                        )?;
                        answered = false;
                    }
                }
            }
            self.errors.github_clear = answered;
        }
        let held = self.issues_held_by_turns()?;
        for record in self.issues()? {
            let key = record.key().to_owned();
            let read = self.poll_pull_request(&record, held.contains(&key));
            self.settle(&key, "reading its pull request", read)?;
        }
        Ok(())
    }

    /// Reads one issue's pull request and takes in what changed. While the issue's thread has a
    /// turn under way (`held`), only a merge or close by someone else is taken in: checks, bots,
    /// comments and the gate, with any merge it would make, wait for the turn to settle.
    fn poll_pull_request(&mut self, record: &IssueRecord, held: bool) -> Result<(), DaemonError> {
        let key = record.key().to_owned();
        let record = match self.observe_pull(record)? {
            Observed::Fact(f) => return self.apply(&key, f),
            Observed::Waiting(_) if held => return Ok(()),
            Observed::Waiting(r) => *r,
            Observed::Nothing => return Ok(()),
        };
        let fact = match record.flow.stage {
            Stage::Ci => self.poll_checks(&record)?,
            Stage::WaitingBots => self.poll_bots(&record)?,
            Stage::WaitingReview | Stage::Gate | Stage::HeldForOwner | Stage::BlockedOnGitHub => {
                if let Some(comments) = self.new_comments(&record)? {
                    Some(Fact::CommentsArrived(comments))
                } else {
                    self.run_gate(&key)?
                }
            }
            Stage::Queued
            | Stage::Running { .. }
            | Stage::Asking { .. }
            | Stage::LeadAsking { .. }
            | Stage::Stopped { .. }
            | Stage::AwaitingRecovery { .. }
            | Stage::AwaitingApproval { .. }
            | Stage::Reviewing
            | Stage::Committing { .. }
            | Stage::Pushing
            | Stage::ReadyForOwner
            | Stage::Held
            | Stage::Merged
            | Stage::Dropped
            | Stage::Exception { .. } => None,
        };
        match fact {
            Some(f) => self.apply(&key, f),
            None => Ok(()),
        }
    }

    /// Reads an issue's pull request, whatever the issue's state: merged or closed by anyone, it
    /// says so at once. While the issue waits on the pull request, a head someone else pushed is
    /// taken as it is: the worktree is moved to it and the record names it, so checks, bots and the
    /// gate are read for it and the next step works on it. The factory does not check or review
    /// what others push.
    fn observe_pull(&mut self, record: &IssueRecord) -> Result<Observed, DaemonError> {
        let Some(pr) = record.flow.pr else {
            return Ok(Observed::Nothing);
        };
        // A held issue's pull request stays open; the owner may merge or close it.
        if record.flow.stage.has_ended() {
            return Ok(Observed::Nothing);
        }
        let pull = self.github()?.pull(pr)?;
        match pull.state {
            PullState::Merged => return Ok(Observed::Fact(Fact::MergedOnGitHub)),
            PullState::Closed => return Ok(Observed::Fact(Fact::PullClosed)),
            PullState::Open => {}
        }
        let waiting = matches!(
            record.flow.stage,
            Stage::Ci
                | Stage::WaitingBots
                | Stage::WaitingReview
                | Stage::Gate
                | Stage::BlockedOnGitHub
                | Stage::HeldForOwner
                | Stage::ReadyForOwner
        );
        if !waiting {
            return Ok(Observed::Nothing);
        }
        if record.pushed_sha.as_deref() == Some(pull.head_sha.as_str()) {
            return Ok(Observed::Waiting(Box::new(record.clone())));
        }
        // GitHub has not caught up with the factory's own push yet: its head is one the push
        // contains.
        let worktree = self.worktree_of(record.key());
        if let Some(pushed) = &record.pushed_sha
            && git(
                &worktree,
                &["merge-base", "--is-ancestor", &pull.head_sha, pushed],
            )
            .is_ok()
        {
            return Ok(Observed::Waiting(Box::new(record.clone())));
        }
        // Nothing uncommitted is in the worktree while the issue waits: every commit was pushed.
        git_remote(
            &worktree,
            &self.github()?.git_remote(),
            &["fetch", "-q", "origin", &record.branch()],
        )?;
        git(&worktree, &["reset", "-q", "--hard", &pull.head_sha])?;
        let key = record.key().to_owned();
        let taken = self.update_issue(&key, |r| {
            r.ci_rerun = None;
            r.pushed_sha = Some(pull.head_sha.clone());
            r.pushed_at = Some(jiff::Timestamp::now().to_string());
        })?;
        self.event(&json!({"event": "head-taken", "issue": key, "sha": pull.head_sha}))?;
        Ok(Observed::Waiting(Box::new(taken)))
    }

    /// Whether a commit pushed at `pushed_at` has had the time CI takes to show itself: as long
    /// as the wait for a review bot that has left no trace.
    fn quiet_since(&self, pushed_at: Option<&str>) -> bool {
        pushed_at
            .and_then(|t| t.parse::<jiff::Timestamp>().ok())
            .is_none_or(|t| {
                jiff::Timestamp::now().duration_since(t).unsigned_abs() >= self.timing.bot_absent
            })
    }

    fn poll_checks(&self, record: &IssueRecord) -> Result<Option<Fact>, DaemonError> {
        let Some(sha) = &record.pushed_sha else {
            return Ok(None);
        };
        let gh = self.github()?;
        let rules = gh.branch_rules(&self.config.repo.base_branch)?;
        let checks = gh.checks(sha)?;
        if self.await_ci_rerun(record, &checks)? {
            return Ok(None);
        }
        let quiet = self.quiet_since(record.pushed_at.as_deref());
        Ok(match checks_result(&checks, &rules, quiet) {
            Some(true) => Some(Fact::ChecksPassed),
            Some(false) => {
                let failed = failures(&checks);
                self.event(&json!({"event": "checks-failed", "issue": record.key(), "sha": sha, "failed": failed}))?;
                Some(Fact::ChecksFailed)
            }
            None => None,
        })
    }

    /// A rerun consumes one failed job. Allow CI to advance once the same workflow
    /// reports its replacement, even if a push and pull_request share a check name.
    fn await_ci_rerun(&self, record: &IssueRecord, checks: &[Check]) -> Result<bool, DaemonError> {
        let Some(request) = &record.ci_rerun else {
            return Ok(false);
        };
        let save = |dispatch: Option<Dispatch>| {
            self.update_issue(record.key(), |r| {
                r.ci_rerun = dispatch.map(|dispatch| crate::issues::CiRerun {
                    job: request.job,
                    dispatch,
                });
            })
        };
        if let Dispatch::Sent { run, name } = &request.dispatch {
            if !checks.iter().any(|c| {
                &c.name == name
                    && c.state != CheckState::Pending
                    && c.actions_job
                        .is_some_and(|j| j.run == *run && j.id != request.job)
            }) {
                return Ok(true);
            }
        } else if let Some((check, job)) = checks
            .iter()
            .filter(|c| c.state == CheckState::Failure)
            .find_map(|c| {
                c.actions_job
                    .filter(|job| job.id == request.job)
                    .map(|job| (c, job))
            })
        {
            if request.dispatch == Dispatch::Sending {
                return Err(DaemonError::Launch(format!(
                    "Delivery of the rerun request for Actions job {} is unconfirmed; inspect its run before retrying",
                    job.id
                )));
            }
            // Claim before POST so restart or a lost response cannot repeat a mutation.
            save(Some(Dispatch::Sending))?;
            if let Err(error) = self.github()?.rerun_job(job.id) {
                if error.status().is_some()
                    || matches!(
                        error,
                        HttpError::Transient {
                            why: Unanswered::RateLimited,
                            ..
                        }
                    )
                {
                    save(Some(Dispatch::Pending))?;
                }
                return Err(error.into());
            }
            save(Some(Dispatch::Sent {
                run: job.run,
                name: check.name.clone(),
            }))?;
            return Ok(true);
        }
        save(None)?;
        Ok(false)
    }

    /// Waits for the review bots, then takes in the comments left on the pull request. A bot's
    /// comments are taken in only when `review.bots` names it, so with none named nothing is
    /// waited for.
    fn poll_bots(&mut self, record: &IssueRecord) -> Result<Option<Fact>, DaemonError> {
        if !self.config.review.bots.is_empty() && self.bots_under_way(record)? {
            return Ok(None);
        }
        let comments = self.new_comments(record)?;
        Ok(Some(Fact::BotWaitEnded { comments }))
    }

    /// Whether a review bot whose progress shows on the pull request is still to be waited for:
    /// one under way, up to `timing.bot_pending`; one that has left no trace, up to
    /// `timing.bot_absent`, after which it is taken as not running on this push.
    fn bots_under_way(&self, record: &IssueRecord) -> Result<bool, DaemonError> {
        let (Some(pr), Some(sha)) = (record.flow.pr, record.pushed_sha.as_deref()) else {
            return Ok(true);
        };
        let since = record
            .bots_since
            .as_deref()
            .ok_or_else(|| {
                DaemonError::Launch(format!("{}: no bot wait start recorded", record.key()))
            })?
            .parse::<jiff::Timestamp>()
            .map_err(|e| DaemonError::Launch(format!("{}: bot wait start: {e}", record.key())))?;
        let waited = jiff::Timestamp::now().duration_since(since).unsigned_abs();
        let gh = self.github()?;
        let progress = [
            claude_progress(&gh.checks(sha)?),
            codex_progress(&gh.comments(pr)?, sha, &self.config.review.bots),
        ];
        let waiting =
            |p: BotProgress, limit: std::time::Duration| progress.contains(&p) && waited < limit;
        Ok(waiting(BotProgress::Pending, self.timing.bot_pending)
            || waiting(BotProgress::Absent, self.timing.bot_absent))
    }

    /// Takes in comments not yet seen from trusted authors, writing them to a source file and
    /// keeping each as a finding for the executor to judge. Returns the batch, naming its comments
    /// that belong to a person's Request changes review, or `None` when nothing arrived.
    fn new_comments(&mut self, record: &IssueRecord) -> Result<Option<NewComments>, DaemonError> {
        let Some(pr) = record.flow.pr else {
            return Ok(None);
        };
        let gh = self.github()?;
        let all = gh.comments(pr)?;
        let seen = &record.comments_seen;
        let trust = Trust {
            bots: &self.config.review.bots,
        };
        let accepted = comments::accept(gh, all.clone(), &trust, &|k| seen.contains(k))?;
        if accepted.is_empty() {
            return Ok(None);
        }
        let recorded = recorded_change_requests(
            &record.change_requests,
            record.findings.get(crate::handoff::COMMENTS),
        );
        let context = change_request_context(&accepted, &recorded);
        let n = record.comments_seen.len() + 1;
        let text = comments::render(
            record.key(),
            record.pr_url.as_deref().unwrap_or_default(),
            &accepted,
            &context,
        );
        let source = self.write_source(&format!("comments/{}-{n}.md", record.key()), &text)?;
        let keys: Vec<String> = accepted.iter().map(Comment::key).collect();
        let batch = batch(&accepted);
        let findings = comments::as_findings(&accepted);
        let reviews: Vec<Comment> = accepted
            .iter()
            .filter(|c| c.kind == CommentKind::Review && c.change_request.is_some())
            .cloned()
            .collect();
        self.update_issue(record.key(), |r| {
            r.comments_seen.extend(keys.iter().cloned());
            r.change_requests = recorded;
            r.change_requests
                .extend(reviews.iter().map(|c| (c.id, c.clone())));
            r.comments_source = Some(source.clone());
            r.findings
                .insert(crate::handoff::COMMENTS.to_owned(), findings);
        })?;
        self.event(
            &json!({"event": "comments-accepted", "issue": record.key(), "comments": keys}),
        )?;
        Ok(Some(batch))
    }

    /// Replies in each judged comment's thread: the commit that applied it, or the reason it was
    /// declined. A batch is answered at once when it applies nothing, and otherwise once `pushed`
    /// says a push carried the commits that applied it. A reply that cannot be posted is recorded
    /// as a `reply-failed` event naming the comment and why. Each reply is dropped from the record
    /// once posted or recorded, so a stop in between leaves only the rest owed.
    pub(crate) fn answer_comments(&mut self, key: &str, pushed: bool) -> Result<(), DaemonError> {
        let record = self.record_of(key)?;
        let Some(pr) = record.flow.pr else {
            return Ok(());
        };
        let due = record.replies;
        let ready = pushed || due.iter().all(|r| r.disposition == Disposition::Decline);
        if due.is_empty() || !ready {
            return Ok(());
        }
        let gh = self.github()?;
        let all = gh.comments(pr).map_err(|e| e.to_string());
        for reply in &due {
            let text = match (reply.disposition, &reply.commit) {
                (Disposition::Apply, Some(commit)) => Ok(format!("Applied in {commit}.")),
                (Disposition::Apply, None) => {
                    Err("no commit of the correction is recorded".to_owned())
                }
                (Disposition::Decline, _) => Ok(format!("Not applied: {}", reply.reason)),
            };
            let posted = text.and_then(|text| {
                let comment = all
                    .as_ref()
                    .map_err(Clone::clone)?
                    .iter()
                    .find(|c| c.key() == reply.comment)
                    .ok_or_else(|| "no comment on the pull request has this key".to_owned())?;
                gh.reply(pr, comment, &comments::factory_reply(&text))
                    .map(|()| text)
                    .map_err(|e| e.to_string())
            });
            self.update_issue(key, |r| r.replies.retain(|r| r.comment != reply.comment))?;
            match posted {
                Ok(text) => self.event(
                    &json!({"event": "replied", "issue": key, "comment": reply.comment, "text": text}),
                )?,
                Err(error) => self.event(
                    &json!({"event": "reply-failed", "issue": key, "comment": reply.comment, "error": error}),
                )?,
            }
        }
        Ok(())
    }

    /// Decides the merge from GitHub's current state, and merges when the gate allows it.
    pub(crate) fn run_gate(&mut self, key: &str) -> Result<Option<Fact>, DaemonError> {
        let record = self.record_of(key)?;
        let Some(pr) = record.flow.pr else {
            return Ok(None);
        };
        let subject = Subject {
            name: key.to_owned(),
            log: ("issue", key.to_owned()),
            pr,
            branch: record.branch(),
            pushed_at: record.pushed_at.clone(),
            worktree: self.worktree_of(key),
            declared: record.flow.approvals.iter().cloned().collect(),
            owner: OwnerApprovals::Recorded,
        };
        let wait = match self.gate(&subject)? {
            None => return Ok(None),
            Some(Gated::Merged) => return Ok(Some(Fact::MergedOnGitHub)),
            Some(Gated::Waiting(wait)) => wait,
        };
        // A wait the issue's stage already reflects changes nothing.
        let unchanged = matches!(
            (&wait, &record.flow.stage),
            (Wait::Return(Return::Approvals), Stage::WaitingReview)
                | (Wait::HoldForOwner(_), Stage::HeldForOwner)
                | (Wait::GitHubBlocks, Stage::BlockedOnGitHub)
        );
        if unchanged {
            // A new head while held asks again, for the head the gate would merge.
            if record.flow.stage == Stage::HeldForOwner {
                self.request_approval(key)?;
            }
            return Ok(None);
        }
        self.event(&json!({"event": "gate", "issue": key, "decision": format!("{wait:?}")}))?;
        Ok(Some(Fact::Gate(wait)))
    }

    /// The gate's decision on one pull request the factory pushed, after merging it when every
    /// condition holds. `None` while GitHub has not yet worked
    /// out whether it merges cleanly, or when GitHub refused the merge call.
    pub(crate) fn gate(&mut self, subject: &Subject) -> Result<Option<Gated>, DaemonError> {
        let Some((view, target)) = self.gate_view(subject)? else {
            return Ok(None);
        };
        match gate::decide(&view) {
            Verdict::Merge(sha) => self.merge(subject, &sha, &target),
            Verdict::Wait(wait) => Ok(Some(Gated::Waiting(wait))),
        }
    }

    /// What the gate judges, and the target GitHub names for the pull request, which its held
    /// diff was taken against.
    fn gate_view(&self, subject: &Subject) -> Result<Option<(View, String)>, DaemonError> {
        let gh = self.github()?;
        let pull = gh.pull(subject.pr)?;
        let Some(mergeable) = pull.mergeable else {
            return Ok(None);
        };
        let target = self.target_of(Some(&pull));
        let rules = gh.branch_rules(&self.config.repo.base_branch)?;
        let checks = gh.checks(&pull.head_sha)?;
        let changes_requested = review_standing(&gh.reviews(subject.pr)?).changes_requested;
        let standing = gh.standing(subject.pr)?;
        let (github_blocks, behind) = match standing.merge {
            // GitHub has not worked it out yet: the gate looks again on the next poll.
            MergeState::Computing => return Ok(None),
            MergeState::Blocked => (true, false),
            MergeState::Behind => (false, true),
            MergeState::Allowed => (false, false),
        };
        let reviews = if changes_requested {
            Reviews::ChangesRequested
        } else if standing.review == ReviewDecision::Required {
            Reviews::ApprovalMissing
        } else {
            Reviews::Settled
        };
        // The head is judged whoever pushed it, so it is fetched with its target before its diff.
        fetch_from_origin(&subject.worktree, gh, &[&target, &subject.branch])?;
        let owner_approved = match &subject.owner {
            OwnerApprovals::Recorded => self.owner_approved(&subject.name, &pull.head_sha)?,
            OwnerApprovals::Given(given) => given.clone(),
        };
        let held = self.held_categories(
            &changed_paths(&subject.worktree, &target, &pull.head_sha)?,
            &subject.declared,
        );
        let view = View {
            head_sha: pull.head_sha.clone(),
            checks_passed: checks_result(
                &checks,
                &rules,
                self.quiet_since(subject.pushed_at.as_deref()),
            ),
            mergeable,
            behind,
            reviews,
            github_blocks,
            held,
            owner_approved,
            merge_by: self.config.merge.by,
        };
        Ok(Some((view, target)))
    }

    /// The categories a change is held for: what its design declared, what the owner's path rules
    /// (`[held.<category>]`) match in its `changed` paths, and the factory's configuration and
    /// agent instructions whenever those touch them.
    pub(crate) fn held_categories(
        &self,
        changed: &[String],
        declared: &BTreeSet<Approval>,
    ) -> BTreeSet<Approval> {
        categories_of_change(
            changed.iter().map(String::as_str),
            &[&self.config.agreements.path, &self.config.knowledge.path],
            &self.config.held,
            declared,
        )
    }

    /// Merges `sha` after reading the pull request once more: a head or target that changed since
    /// the gate looked is judged again on the next poll. Whether the head may merge against its
    /// target is GitHub's answer: a merge it refuses is judged again from its next report.
    fn merge(
        &mut self,
        subject: &Subject,
        sha: &str,
        target: &str,
    ) -> Result<Option<Gated>, DaemonError> {
        let gh = self.github()?;
        let pull = gh.pull(subject.pr)?;
        if pull.head_sha != sha || self.target_of(Some(&pull)) != target {
            return Ok(None);
        }
        match gh.merge(subject.pr, sha)? {
            MergeOutcome::Merged { sha: merged } => {
                // The base the last read named, masked as every recorded text is.
                let secrets: Vec<&str> = self.services.secrets.iter().map(String::as_str).collect();
                let base = pull.base.map(|b| crate::download::mask(&b, &secrets));
                let mut line = json!({"event": "merged", "pr": subject.pr, "sha": sha, "merge_commit": merged});
                if let (Some(base), Some(fields)) = (base, line.as_object_mut()) {
                    fields.insert("base".into(), json!(base));
                }
                self.event(&subject.named(line))?;
                Ok(Some(Gated::Merged))
            }
            MergeOutcome::Refused { reason } => {
                self.event(
                    &subject.named(json!({"event": "merge-refused", "sha": sha, "reason": reason})),
                )?;
                Ok(None)
            }
        }
    }
}

/// Use the review text accepted with its batch, even if a line comment arrives later.
/// Older records keep that text only in the batch findings.
fn recorded_change_requests(
    kept: &BTreeMap<u64, Comment>,
    findings: Option<&Vec<serde_json::Value>>,
) -> BTreeMap<u64, Comment> {
    let field = |f: &serde_json::Value, name: &str| {
        f.get(name)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let review = format!("{}-", CommentKind::Review.as_str());
    let earlier = findings
        .into_iter()
        .flatten()
        .filter(|f| f.get("change_request").is_none())
        .filter_map(|f| {
            let id = f
                .get("id")?
                .as_str()?
                .strip_prefix(review.as_str())?
                .parse()
                .ok()?;
            Some(Comment {
                kind: CommentKind::Review,
                id,
                author: field(f, "author"),
                author_is_bot: f
                    .get("bot")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or_default(),
                body: field(f, "description"),
                path: None,
                line: None,
                url: field(f, "link"),
                change_request: Some(id),
            })
        });
    let mut recorded: BTreeMap<u64, Comment> = earlier.map(|c| (c.id, c)).collect();
    recorded.extend(kept.iter().map(|(id, c)| (*id, c.clone())));
    recorded
}

/// The Request changes reviews that accepted comments belong to and that an earlier batch accepted
/// (`recorded`), as they read when accepted: the text the batch's line comments rely on. GitHub lets
/// a review body be edited, even emptied, under the same id, so what it holds now is not what was
/// judged. A review never accepted stays out even when a line comment names it.
fn change_request_context(accepted: &[Comment], recorded: &BTreeMap<u64, Comment>) -> Vec<Comment> {
    let named: BTreeSet<u64> = accepted.iter().filter_map(|c| c.change_request).collect();
    named
        .iter()
        .filter_map(|id| recorded.get(id).cloned())
        .collect()
}

/// What the flow needs to know about the accepted comments, as one batch.
fn batch(accepted: &[Comment]) -> NewComments {
    NewComments {
        change_requests: accepted
            .iter()
            .filter(|c| c.change_request.is_some())
            .map(Comment::key)
            .collect(),
        from_bot: accepted.iter().any(|c| c.author_is_bot),
    }
}

/// The checks that failed, each with the link to its run.
fn failures(checks: &[Check]) -> Vec<String> {
    checks
        .iter()
        .filter(|c| c.state == CheckState::Failure)
        .map(|c| {
            let link = c.url.as_deref().unwrap_or("no link");
            match c.actions_job {
                Some(job) => format!("{} ({link}, Actions job {})", c.name, job.id),
                None => format!("{} ({link})", c.name),
            }
        })
        .collect()
}

/// What the gate came to on one pull request.
pub(crate) enum Gated {
    /// The daemon merged the head the gate passed.
    Merged,
    Waiting(Wait),
}

/// What reading an issue's pull request found.
enum Observed {
    /// Merged or closed: the fact to apply.
    Fact(Fact),
    /// The issue waits on its pull request, with the record as it now stands.
    Waiting(Box<IssueRecord>),
    /// No pull request, or the issue is not waiting on it.
    Nothing,
}

/// One pull request the factory pushed and the gate decides on: an issue's, or the working
/// agreements'.
pub(crate) struct Subject {
    /// The issue key, or the agreements branch's name.
    pub name: String,
    /// How its events name it: `("issue", key)` or `("sprint", id)`.
    pub log: (&'static str, String),
    pub pr: u64,
    /// The pull request's branch, fetched with the base before the gate reads its diff.
    pub branch: String,
    /// When its current head was pushed, or first seen (RFC 3339).
    pub pushed_at: Option<String>,
    pub worktree: PathBuf,
    /// The categories its design declared.
    pub declared: BTreeSet<Approval>,
    pub owner: OwnerApprovals,
}

impl Subject {
    /// `event` with the subject named the way its events name it.
    fn named(&self, mut event: serde_json::Value) -> serde_json::Value {
        if let Some(fields) = event.as_object_mut() {
            fields.insert(self.log.0.into(), json!(self.log.1));
        }
        event
    }
}

/// Where the owner's approvals for the head come from.
pub(crate) enum OwnerApprovals {
    /// Approvals recorded from the owner's merge requests, for the exact head.
    Recorded,
    /// Approved before the pull request existed: the sprint review that carried the agreements.
    Given(BTreeSet<Approval>),
}

/// Whether `path` is the factory's configuration, in one of its `folders`, or the repository's
/// agent instructions (`AGENTS.md`, `CLAUDE.md` at any depth).
fn is_factory_configuration(path: &str, folders: &[&str]) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    path.starts_with(".ovenspring/")
        || folders
            .iter()
            .any(|f| std::path::Path::new(path).starts_with(f))
        || matches!(name, "AGENTS.md" | "CLAUDE.md")
}

/// The categories a diff touching `changed` paths is held for.
fn categories_of_change<'a>(
    changed: impl IntoIterator<Item = &'a str>,
    folders: &[&str],
    rules: &std::collections::BTreeMap<Approval, ovenspring_core::config::HeldCategory>,
    declared: &BTreeSet<Approval>,
) -> BTreeSet<Approval> {
    let mut categories = declared.clone();
    for path in changed {
        if is_factory_configuration(path, folders) {
            categories.insert(Approval::FactoryConfiguration);
        }
        for (category, rule) in rules {
            if rule.paths.iter().any(|p| gate::path_matches(p, path)) {
                categories.insert(category.clone());
            }
        }
    }
    categories
}

/// How merging what `origin` has into a worktree ended.
#[must_use]
pub(crate) enum BroughtIn {
    Merged,
    /// A merge waits in the worktree to be completed, usually for its conflicts to be resolved.
    LeftOpen,
    /// Git refused to start a merge, as when it would overwrite local changes: none is open.
    NotStarted(GitError),
}

/// Fetches `refs` from `origin` and merges each one the worktree does not contain yet, the last
/// first, as the GitHub account, up to the first that Git cannot complete. A merge already open
/// there stays as its resolution left it, and nothing is merged over it.
pub(crate) fn merge_from_origin(
    worktree: &std::path::Path,
    github: &dyn GitHub,
    refs: &[&str],
) -> Result<BroughtIn, DaemonError> {
    fetch_from_origin(worktree, github, refs)?;
    if merge_is_open(worktree)? {
        return Ok(BroughtIn::LeftOpen);
    }
    let mut account = None;
    for name in refs.iter().rev() {
        let target = tracking(name);
        if git(worktree, &["merge-base", "--is-ancestor", &target, "HEAD"]).is_ok() {
            continue;
        }
        let account = match &mut account {
            Some(account) => account,
            None => account.insert(github.viewer()?),
        };
        // `--ff` allows a true merge too, which a developer's `merge.ff=only` would refuse.
        let merge = ["merge", "-q", "--ff", "--no-edit", &target];
        if let Err(e) = git_as(worktree, account, &merge) {
            return Ok(if merge_is_open(worktree)? {
                BroughtIn::LeftOpen
            } else {
                BroughtIn::NotStarted(e)
            });
        }
    }
    Ok(BroughtIn::Merged)
}

/// The paths `head` changes from `target`, the branch its merge lands in, as fetched last.
pub(crate) fn changed_paths(
    worktree: &std::path::Path,
    target: &str,
    head: &str,
) -> Result<Vec<String>, DaemonError> {
    // NUL-separated paths are the names as stored, not quoted for display; without rename
    // detection a moved file lists both where it left and where it went.
    let changed = git(
        worktree,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            &format!("{}...{head}", tracking(target)),
        ],
    )?;
    Ok(changed
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect())
}

/// The remote-tracking ref of `branch` on `origin`, named in full so that no local branch or tag
/// of the same short name is taken for it.
fn tracking(branch: &str) -> String {
    format!("refs/remotes/origin/{branch}")
}

/// Fetches exactly the branches named, each into its remote-tracking ref: an unqualified name
/// could match a tag of that name on `origin` first.
fn fetch_from_origin(
    worktree: &std::path::Path,
    github: &dyn GitHub,
    branches: &[&str],
) -> Result<(), DaemonError> {
    let specs: Vec<String> = branches
        .iter()
        .map(|b| format!("+refs/heads/{b}:{}", tracking(b)))
        .collect();
    let mut fetch = vec!["fetch", "-q", "origin"];
    fetch.extend(specs.iter().map(String::as_str));
    git_remote(worktree, &github.git_remote(), &fetch)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answered(kind: DecisionKind, asked_by: Option<Step>, link: Option<&str>) -> DecisionRecord {
        DecisionRecord {
            id: format!("ACME-1-{kind:?}"),
            kind,
            issue: Some("ACME-1".into()),
            sprint: None,
            sha: None,
            categories: vec![],
            title: "ACME-1: Export".into(),
            text: "The owner's own words, which stay in Slack.".into(),
            status: DecisionStatus::Answered,
            message: Some(ovenspring_integrations::channel::MessageRef {
                channel: "C01".into(),
                ts: "1.0".into(),
                permalink: link.map(str::to_owned),
                place: ovenspring_integrations::channel::Place::Channel("C01".into()),
            }),
            answer: None,
            procedure: None,
            asked_by,
            proposal: None,
            review: None,
        }
    }

    #[test]
    fn the_body_links_what_no_document_records_of_what_was_decided_with_the_owner() {
        let record = IssueRecord::new("ACME-1", "Export", vec![], "20261121-090500");
        let pending = DecisionRecord {
            status: DecisionStatus::Pending,
            ..answered(DecisionKind::Recovery, None, Some("https://s.test/p5"))
        };
        let decided = [
            answered(
                DecisionKind::Spec,
                Some(Step::Exception),
                Some("https://s.test/p1"),
            ),
            answered(
                DecisionKind::Spec,
                Some(Step::Requirements),
                Some("https://s.test/p2"),
            ),
            answered(DecisionKind::Stopped, None, Some("https://s.test/p3")),
            answered(DecisionKind::Spec, Some(Step::Design), None),
            answered(DecisionKind::Design, None, Some("https://s.test/p4")),
            pending,
        ];

        let body = pull_body(&record, &decided);

        assert_eq!(
            body,
            "Export\n\nIssue: ACME-1\n\nDecided with the owner in Slack:\n- The lead's question when the work could not go on: https://s.test/p1\n- A stop the owner resolved: https://s.test/p3\n\nOpened by Oven Spring."
        );
        assert_eq!(
            pull_body(&record, &[]),
            "Export\n\nIssue: ACME-1\n\nOpened by Oven Spring."
        );
    }

    fn check(name: &str, state: CheckState) -> Check {
        Check {
            actions_job: None,
            name: name.into(),
            state,
            url: None,
        }
    }

    fn rules(required: &[&str]) -> BranchRules {
        BranchRules {
            required_checks: required.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn every_reported_check_must_finish_and_succeed() {
        let none = rules(&[]);
        let passed = [
            check("test", CheckState::Success),
            check("lint", CheckState::Success),
        ];
        assert_eq!(checks_result(&passed, &none, false), Some(true));
        assert_eq!(
            checks_result(
                &[
                    check("test", CheckState::Success),
                    check("lint", CheckState::Pending)
                ],
                &none,
                true
            ),
            None,
            "a check still running is waited for"
        );
        assert_eq!(
            checks_result(
                &[
                    check("test", CheckState::Success),
                    check("lint", CheckState::Failure)
                ],
                &none,
                true
            ),
            Some(false),
            "a failed check fails whether or not the base requires it"
        );
        assert_eq!(
            checks_result(
                &[check("test", CheckState::Success)],
                &rules(&["test", "e2e"]),
                true
            ),
            None,
            "a required check not reported yet is waited for"
        );
    }

    #[test]
    fn a_commit_with_no_check_passes_only_once_ci_had_time_to_show() {
        assert_eq!(checks_result(&[], &rules(&[]), false), None);
        assert_eq!(checks_result(&[], &rules(&[]), true), Some(true));
    }

    fn review(author: &str, state: ReviewState) -> Review {
        Review {
            id: 0,
            author: author.into(),
            author_is_bot: author.ends_with("[bot]"),
            state,
            commit_id: None,
            body: String::new(),
        }
    }

    #[test]
    fn each_reviewers_latest_deciding_review_counts() {
        let standing = review_standing(&[
            review("lee", ReviewState::ChangesRequested),
            review("lee", ReviewState::Commented),
            review("dana", ReviewState::Approved),
            review("mo", ReviewState::Approved),
            review("mo", ReviewState::Dismissed),
        ]);
        assert!(standing.changes_requested);
        assert_eq!(
            standing.ask_again,
            BTreeSet::from(["lee".to_owned(), "mo".to_owned()])
        );
        let standing = review_standing(&[
            review("lee", ReviewState::ChangesRequested),
            review("lee", ReviewState::Approved),
        ]);
        assert!(!standing.changes_requested);
    }

    #[test]
    fn only_people_whose_reviews_are_all_comments_are_commented_only() {
        let standing = review_standing(&[
            review("kai", ReviewState::Commented),
            review("kai", ReviewState::Commented),
            review("dana", ReviewState::Approved),
            review("dana", ReviewState::Commented),
            review("lee", ReviewState::ChangesRequested),
            review("lee", ReviewState::Commented),
            review("review-helper[bot]", ReviewState::Commented),
            review("pat", ReviewState::Pending),
        ]);
        assert_eq!(standing.commented_only, BTreeSet::from(["kai".to_owned()]));
        assert!(!standing.ask_again.contains("kai"));
    }

    #[test]
    fn claude_is_pending_until_its_check_run_completes_and_absent_without_one() {
        assert_eq!(
            claude_progress(&[check("test", CheckState::Success)]),
            BotProgress::Absent
        );
        assert_eq!(
            claude_progress(&[check(CLAUDE_REVIEW_CHECK, CheckState::Pending)]),
            BotProgress::Pending
        );
        // A finished review concludes neutral or skipped, never failed; both count as done.
        assert_eq!(
            claude_progress(&[check(CLAUDE_REVIEW_CHECK, CheckState::Success)]),
            BotProgress::Done
        );
    }

    #[test]
    fn a_batch_is_from_a_bot_when_any_of_its_comments_is() {
        let bot = comment(CommentKind::ReviewComment, "Escape commas.");
        let person = Comment {
            author: "lee".into(),
            author_is_bot: false,
            ..bot.clone()
        };
        assert!(batch(&[person.clone(), bot]).from_bot);
        assert!(!batch(&[person]).from_bot);
    }

    fn comment(kind: CommentKind, body: &str) -> Comment {
        Comment {
            kind,
            id: 1,
            author: "chatgpt-codex-connector[bot]".into(),
            author_is_bot: true,
            body: body.into(),
            path: None,
            line: None,
            url: String::new(),
            change_request: None,
        }
    }

    fn state(reviews: &str) -> Comment {
        comment(
            CommentKind::IssueComment,
            &format!("Codex review <!-- codex-review-state:v1 {reviews} -->"),
        )
    }

    #[test]
    fn only_a_change_request_body_an_earlier_batch_accepted_is_given_as_context() {
        let body = |id: u64| Comment {
            id,
            ..comment(
                CommentKind::Review,
                "A failed save leaves both as they were.",
            )
        };
        let line = |review: u64| Comment {
            id: 10 + review,
            change_request: Some(review),
            ..comment(CommentKind::ReviewComment, "Reverse the write order.")
        };
        let recorded = BTreeMap::from([(1, body(1))]);

        let context = change_request_context(&[line(1), line(2)], &recorded);

        assert_eq!(context, [body(1)]);
    }

    #[test]
    fn a_review_accepted_before_the_record_kept_reviews_is_read_from_its_findings() {
        let kept = Comment {
            id: 2,
            author: "lee".into(),
            author_is_bot: false,
            change_request: Some(2),
            ..comment(CommentKind::Review, "As accepted.")
        };
        let findings = vec![
            json!({"id": "review-1", "location": "the pull request", "author": "lee", "bot": false,
                   "description": "A failed save leaves both as they were.", "link": "https://x/r1"}),
            json!({"id": "review-comment-11", "location": "a.rs:3", "author": "lee", "bot": false,
                   "description": "Reverse the write order.", "link": "https://x/c11"}),
            json!({"id": "review-2", "author": "lee", "bot": false, "description": "Edited since.",
                   "link": ""}),
            json!({"id": "review-3", "author": "lee", "bot": false, "description": "Newer shape.",
                   "link": "", "change_request": null}),
        ];

        let recorded =
            recorded_change_requests(&BTreeMap::from([(2, kept.clone())]), Some(&findings));

        let earlier = Comment {
            kind: CommentKind::Review,
            id: 1,
            author: "lee".into(),
            author_is_bot: false,
            body: "A failed save leaves both as they were.".into(),
            path: None,
            line: None,
            url: "https://x/r1".into(),
            change_request: Some(1),
        };
        assert_eq!(recorded, BTreeMap::from([(1, earlier), (2, kept)]));
    }

    #[test]
    fn codex_is_done_only_when_every_review_completed_on_this_commit() {
        let sha = "abc";
        let bots = ["chatgpt-codex-connector[bot]".to_owned()];
        assert_eq!(codex_progress(&[], sha, &bots), BotProgress::Absent);
        assert_eq!(
            codex_progress(&[comment(CommentKind::IssueComment, "LGTM")], sha, &bots),
            BotProgress::Absent
        );
        let cases = [
            (
                r#"{"r1":{"status":"in_progress","commit_sha":"abc"}}"#,
                BotProgress::Pending,
            ),
            (
                r#"{"r1":{"status":"completed","commit_sha":"old"}}"#,
                BotProgress::Pending,
            ),
            (
                r#"{"r1":{"status":"completed","commit_sha":"abc"},"r2":{"status":"queued","commit_sha":"abc"}}"#,
                BotProgress::Pending,
            ),
            (
                r#"{"r1":{"status":"completed","commit_sha":"abc"},"note":{"text":"no status"}}"#,
                BotProgress::Done,
            ),
        ];
        for (reviews, expected) in cases {
            assert_eq!(
                codex_progress(&[state(reviews)], sha, &bots),
                expected,
                "{reviews}"
            );
        }
    }

    #[test]
    fn codex_progress_written_by_anyone_but_a_configured_bot_is_not_read() {
        let done = state(r#"{"r1":{"status":"completed","commit_sha":"abc"}}"#);
        let by_a_person = Comment {
            author: "someone".into(),
            author_is_bot: false,
            ..done.clone()
        };
        let bots = ["chatgpt-codex-connector[bot]".to_owned()];
        assert_eq!(
            codex_progress(&[by_a_person], "abc", &bots),
            BotProgress::Absent
        );
        assert_eq!(codex_progress(&[done], "abc", &[]), BotProgress::Absent);
    }

    #[test]
    fn the_latest_codex_state_counts() {
        let older = state(r#"{"r1":{"status":"in_progress","commit_sha":"abc"}}"#);
        let newer = state(r#"{"r1":{"status":"completed","commit_sha":"abc"}}"#);
        let bots = ["chatgpt-codex-connector[bot]".to_owned()];
        assert_eq!(
            codex_progress(&[older, newer], "abc", &bots),
            BotProgress::Done
        );
    }

    #[test]
    fn a_change_to_the_agreements_or_knowledge_folder_is_held_wherever_they_are_kept() {
        let folders = ["docs/factory/agreements", "docs/knowledge"];
        let held = |path: &str| {
            categories_of_change([path], &folders, &BTreeMap::new(), &BTreeSet::new())
                .contains(&Approval::FactoryConfiguration)
        };
        assert!(held("docs/factory/agreements/executor.md"));
        assert!(held("docs/knowledge/search-index.md"));
        assert!(held(".ovenspring/config.toml"));
        assert!(held("web/AGENTS.md"));
        assert!(!held("docs/knowledge-old/notes.md"));
        assert!(!held("src/export.rs"));
    }
}
