//! Recovery of a Committing issue across the Git, issue-record and event writes.
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use ovenspring_core::flow::{CommitPoint, Correction, Stage};
use ovenspring_core::output::Disposition;
use ovenspring_core::step::Step;
use ovenspring_daemon::Daemon;
use ovenspring_daemon::issues::{DueReply, IssueRecord, PendingCommit};
use ovenspring_integrations::github::CommentKind;

use super::support::fake_github::{FakeGitHub, Planned};
use super::support::recording::RecordingChannel;
use super::support::{Env, commit_all, git};
use super::{passing_github, recovery_daemon, write_record};

const KEY: &str = "ACME-161";
const SUMMARY: &str = "Restore the interrupted output";

struct CommitCase {
    env: Env,
    worktree: PathBuf,
    github: Arc<FakeGitHub>,
    record: IssueRecord,
}

impl CommitCase {
    fn new() -> Self {
        let env = Env::new();
        env.configure("");
        let store = ovenspring_store::Store::open(env.state()).unwrap();
        let worktree = ovenspring_daemon::worktree::ensure(&env.repo, &store, KEY, "main").unwrap();
        git(
            &worktree,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "Earlier issue commit",
            ],
        );
        let branch = ovenspring_daemon::worktree::branch_for(KEY);
        git(
            &worktree,
            &["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")],
        );
        let github = passing_github(&env);
        let pull = github.add_pull(&branch, "main");
        let comment = github.add_comment(
            pull,
            &Planned {
                kind: CommentKind::IssueComment,
                author: "person".into(),
                bot: false,
                body: "Apply the accepted change.".into(),
                branch: None,
            },
            None,
        );
        let mut record = super::support::new_issue(KEY, "Export", vec![]);
        record.flow.stage = Stage::Committing {
            after: CommitPoint::Quality,
        };
        record.flow.pr = Some(pull);
        record.flow.correction = Some(Correction::PrComments);
        record.flow.refused = Some((CommitPoint::Quality, 1));
        record.last_commit = Some(git(&worktree, &["rev-parse", "HEAD"]));
        record.summaries = vec![SUMMARY.into()];
        record.refusal = Some("Previous commit refused".into());
        record.replies.push(DueReply {
            comment: format!("issue-comment-{comment}"),
            disposition: Disposition::Apply,
            reason: "the requested change is present".into(),
            commit: None,
        });
        Self {
            env,
            worktree,
            github,
            record,
        }
    }

    fn edit(&self) {
        std::fs::write(self.worktree.join("export.txt"), "recovered\n").unwrap();
    }

    /// Leave Git and the persisted operation marker as they stand immediately after Git succeeds.
    fn commit_before_record_write(&mut self) -> String {
        self.edit();
        let action = "ovenspring recovery test".to_owned();
        self.record.pending_commit = Some(PendingCommit {
            after: CommitPoint::Quality,
            reflog_action: action.clone(),
        });
        git(&self.worktree, &["add", "-A"]);
        assert!(
            Command::new("git")
                .current_dir(&self.worktree)
                .env("GIT_REFLOG_ACTION", action)
                .args(["commit", "-q", "-m", SUMMARY])
                .status()
                .unwrap()
                .success()
        );
        self.head()
    }

    fn head(&self) -> String {
        git(&self.worktree, &["rev-parse", "HEAD"])
    }

    fn count(&self) -> usize {
        git(&self.worktree, &["rev-list", "--count", "HEAD"])
            .parse()
            .unwrap()
    }

    fn restart(&self) -> Daemon {
        write_record(&self.env, &self.record);
        let mut daemon = recovery_daemon(
            &self.env,
            self.github.clone(),
            Arc::new(RecordingChannel::default()),
        );
        daemon.recover().unwrap();
        daemon.tick().unwrap();
        daemon
    }

    fn assert_committed(&self, daemon: &Daemon, sha: &str) -> IssueRecord {
        let record = daemon.issue(KEY).unwrap().unwrap();
        assert_eq!(record.flow.stage, Stage::Ci);
        assert_eq!(record.last_commit.as_deref(), Some(sha));
        assert_eq!(record.pushed_sha.as_deref(), Some(sha));
        assert_eq!(record.summaries.len(), 0);
        assert!(record.refusal.is_none() && record.flow.refused.is_none());
        assert!(record.pending_commit.is_none());
        let events = self.env.events();
        assert_eq!(
            events
                .iter()
                .filter(|e| e["event"] == "committed" && e["issue"] == KEY && e["sha"] == sha)
                .count(),
            1
        );
        self.assert_reply(sha);
        record
    }

    fn assert_reply(&self, sha: &str) {
        let replies = self.github.replies();
        assert!(
            replies
                .iter()
                .any(|reply| reply.contains(&format!("Applied in {sha}."))),
            "{replies:?}"
        );
    }
}

#[test]
fn a_restart_committing_before_git_commits_the_saved_work_once() {
    let case = CommitCase::new();
    case.edit();
    let before = case.count();
    let restarted = case.restart();
    assert_eq!(case.count(), before + 1);
    assert_eq!(
        git(&case.worktree, &["show", "HEAD:export.txt"]),
        "recovered"
    );
    assert!(git(&case.worktree, &["show", "-s", "--format=%B", "HEAD"]).contains(SUMMARY));
    assert!(
        git(&case.worktree, &["reflog", "--format=%gs", "-1", "HEAD"])
            .starts_with(&format!("ovenspring commit {KEY} quality "))
    );
    case.assert_committed(&restarted, &case.head());
}

#[test]
fn a_restart_recovers_a_factory_commit_before_the_issue_record_update() {
    let mut case = CommitCase::new();
    let sha = case.commit_before_record_write();
    let count = case.count();
    let mut restarted = case.restart();
    assert_eq!(case.count(), count);
    let mut recovered = case.assert_committed(&restarted, &sha);

    // A subsequent test review with no executor trees uses the restored SHA as its diff base.
    recovered.flow.stage = Stage::running(Step::TestReview);
    write_record(&case.env, &recovered);
    restarted.tick().unwrap();
    let store = restarted.store();
    let review = store
        .active_items()
        .unwrap()
        .into_iter()
        .map(|path| store.read_item(&path).unwrap())
        .find(|item| {
            item.front.issue.as_deref() == Some(KEY) && item.front.step == Step::TestReview
        })
        .unwrap();
    assert!(
        review
            .body
            .lines()
            .any(|line| line == format!("diffBase: {sha}"))
    );
    restarted.stop_launches();
}

#[test]
fn a_restart_completes_the_commit_event_after_the_issue_record_write() {
    let mut case = CommitCase::new();
    let sha = case.commit_before_record_write();
    case.record.summaries.clear();
    case.record.last_commit = Some(sha.clone());
    case.record.refusal = None;
    case.record.replies[0].commit = Some(sha.clone());
    case.assert_committed(&case.restart(), &sha);
    // Reinstall the same Committing record with the event already on disk: this restart
    // exercises the interruption after the event but before the flow transition was saved.
    case.assert_committed(&case.restart(), &sha);
}

#[test]
fn a_clean_merge_head_stays_nothing_to_commit_during_recovery() {
    let case = CommitCase::new();
    std::fs::write(case.env.repo.join("person.txt"), "independent change").unwrap();
    commit_all(&case.env.repo, "A person's change");
    git(
        &case.worktree,
        &["merge", "--no-ff", "-m", "Merge a person's change", "main"],
    );
    let head = case.head();
    let count = case.count();
    assert_ne!(case.record.last_commit.as_deref(), Some(head.as_str()));
    assert_eq!(git(&case.worktree, &["status", "--porcelain"]), "");
    let daemon = case.restart();
    let record = daemon.issue(KEY).unwrap().unwrap();
    assert_eq!(case.count(), count);
    assert_eq!(record.last_commit, case.record.last_commit);
    assert_eq!(record.summaries, case.record.summaries);
    assert_eq!(record.refusal, case.record.refusal);
    assert_eq!(record.pushed_sha.as_deref(), Some(head.as_str()));
    let events = case.env.events();
    assert!(
        !events
            .iter()
            .any(|e| e["issue"] == KEY && e["event"] == "committed")
    );
    assert!(
        events
            .iter()
            .any(|e| e["issue"] == KEY && e["event"] == "nothing-to-commit")
    );
    case.assert_reply(&head);
}
