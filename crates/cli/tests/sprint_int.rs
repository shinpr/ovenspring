//! The sprint loop (proposal, approval, scheduling, review, agreements, next sprint) and the
//! product goal's reach into launches.

#![cfg_attr(
    test,
    allow(
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "Test helpers use concise assertions; production paths remain strict."
    )
)]

mod support;

use ovenspring_core::sprint::Asked;
use ovenspring_core::step::Step;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use ovenspring_core::flow::Stage;
use ovenspring_core::sprint::{ReviewPlace, SprintStage};
use ovenspring_daemon::Daemon;
use ovenspring_daemon::owner::{DecisionRecord, DecisionStatus};
use ovenspring_integrations::channel::slack::Slack;
use ovenspring_integrations::channel::{Button, Channel, ChannelEvent, DecisionKind};
use ovenspring_integrations::tracker::TrackerIssue;
use serde_json::{Map, Value, json};
use support::dashboard::Dashboard;
use support::fake_github::FakeGitHub;
use support::git_http::GitHttp;
use support::recording::RecordingTracker;
use support::recording::{RecordingChannel, Sent};
use support::scripts::{
    always_passing, history_entry, implement_run, requiring_test, stage, straight,
};
use support::slack_stub::{SlackStub, deliver, message, press_on};
use support::{Env, daemon, git, run_until};

const GOAL: &str = "Make checkout reliable for returning customers";
const PURPOSE: &str = "Returning customers check out without retyping their address";
const OWNER: &str = "U0123456789";

const CONFIG: &str = r#"
[repo]
base_branch = "develop"
[review]
[limits]
issues_at_once = 3
[held.schema]
paths = ["db/migrations/**"]
"#;

fn issue(key: &str, depends_on: &[&str]) -> TrackerIssue {
    TrackerIssue {
        key: key.into(),
        title: format!("Title of {key}"),
        body: format!("What {key} asks for."),
        url: format!("https://linear.app/acme/issue/{key}"),
        state: "Todo".into(),
        depends_on: depends_on.iter().map(|d| (*d).to_owned()).collect(),
        ..TrackerIssue::default()
    }
}

fn plan(issues: &[(&str, &[&str])]) -> Value {
    let issues: Vec<Value> = issues
        .iter()
        .map(|(k, deps)| json!({"key": k, "depends_on": deps}))
        .collect();
    json!({"purpose": PURPOSE, "key_results": ["Saved addresses fill in at checkout"], "issues": issues,
           "message": format!("Sprint: {PURPOSE}")})
}

fn review(agreements: bool) -> Value {
    let agreements = if agreements {
        json!([{"file": "common.md", "content": "# Working agreements\n- Name the precedent a design follows.\n- Run migrations in the e2e lane.\n"}])
    } else {
        json!([])
    };
    json!({"output": {
        "key_results": [{"text": "Saved addresses fill in at checkout", "met": true, "evidence": "ACME-123 merged"}],
        "agreements": agreements, "message": "Review: the key result is met."
    }})
}

/// Sprint steps that pass: facts, a review, an agreements check that passes, and `next` as the lead's
/// proposal for the sprint that follows (call after the sprint's own `sprint-plan` runs are set).
fn sprint_steps(script: &mut Map<String, Value>, agreements: bool, next: &Value) {
    script.insert(
        "facts".into(),
        json!([{"output": {"facts_path": "facts.md"}}]),
    );
    script.insert("sprint-review".into(), json!([review(agreements)]));
    script
        .entry("sprint-plan")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .unwrap()
        .push(json!({"output": next}));
    script.insert(
        "agreements-check".into(),
        json!([{"output": {"findings": []}, "verdict": "pass"}]),
    );
}

/// Plays the owner: answers each newly pending decision with `answer(decision)`, once.
fn owner(
    channel: Arc<RecordingChannel>,
    answer: impl Fn(&DecisionRecord) -> ChannelEvent,
) -> impl FnMut(&Daemon) {
    let seen = Mutex::new(BTreeSet::new());
    move |d: &Daemon| {
        for decision in d.decisions().unwrap() {
            if decision.status == DecisionStatus::Pending
                && seen.lock().unwrap().insert(decision.id.clone())
            {
                channel.push_event(answer(&decision));
            }
        }
    }
}

fn approve(d: &DecisionRecord) -> ChannelEvent {
    ChannelEvent::Action {
        decision: d.id.clone(),
        button: Button::Approve,
        user: OWNER.into(),
    }
}

fn sprint_filed(env: &Env) -> Vec<String> {
    env.events()
        .iter()
        .filter(|e| e["event"] == "filed" && e["issue"].is_null() && e.get("sprint").is_some())
        .map(|e| e["step"].as_str().unwrap().to_owned())
        .collect()
}

fn event_index(env: &Env, pred: impl Fn(&Value) -> bool) -> Option<usize> {
    env.events().iter().position(pred)
}

/// A first sprint that settles at once: its one issue, ACME-120, is closed at requirements as
/// already delivered. A proposal with no issue would start no sprint.
fn settling_sprint(script: &mut Map<String, Value>) {
    script.insert(
        "sprint-plan".into(),
        json!([{"output": plan(&[("ACME-120", &[])])}]),
    );
    script.insert(
        "requirements@ACME-120".into(),
        json!([{"output": {"decision": "close", "structuralScale": "small",
                           "convergence": {"outcome": "o"}, "evidence": "src/a.rs:1 already does it"}}]),
    );
}

fn setup(
    env: &Env,
    extra: &str,
    script: &Map<String, Value>,
    issues: Vec<TrackerIssue>,
) -> (
    Daemon,
    Arc<FakeGitHub>,
    Arc<RecordingChannel>,
    Arc<RecordingTracker>,
) {
    prepare(env, extra, script);
    let channel = Arc::new(RecordingChannel::default());
    let (d, gh, tracker) = start(env, issues, channel.clone());
    (d, gh, channel, tracker)
}

/// The repository configured with `extra` on `develop`, and the agents following `script`.
fn prepare(env: &Env, extra: &str, script: &Map<String, Value>) {
    env.configure(&format!("{CONFIG}{extra}"));
    env.add_branch("develop");
    env.script_agents(&Value::Object(script.clone()));
}

/// The daemon over the tracker's open `issues`, talking to the owner through `channel`, with the
/// goal set.
fn start(
    env: &Env,
    issues: Vec<TrackerIssue>,
    channel: Arc<dyn Channel>,
) -> (Daemon, Arc<FakeGitHub>, Arc<RecordingTracker>) {
    start_with(env, always_passing(env, requiring_test()), issues, channel)
}

/// `start` with `gh` as GitHub.
fn start_with(
    env: &Env,
    gh: FakeGitHub,
    issues: Vec<TrackerIssue>,
    channel: Arc<dyn Channel>,
) -> (Daemon, Arc<FakeGitHub>, Arc<RecordingTracker>) {
    let gh = Arc::new(gh);
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = issues;
    let d = daemon(
        env,
        ovenspring_daemon::Services {
            github: Some(gh.clone()),
            channel: Some(channel),
            tracker: Some(support::linear(tracker.clone())),
            secrets: Vec::new(),
        },
    );
    d.set_goal(GOAL).unwrap();
    (d, gh, tracker)
}

fn whole_sprint_script() -> Map<String, Value> {
    let mut script = straight("ACME-123");
    script.extend(straight("ACME-124"));
    script.extend(straight("ACME-125"));
    script.insert(
        "implement@ACME-125".into(),
        json!([implement_run("db/migrations/0002_add_index.sql")]),
    );
    script.insert(
        "sprint-plan".into(),
        json!([
            {"output": plan(&[("ACME-123", &[]), ("ACME-124", &["ACME-123"]), ("ACME-125", &[]), ("ACME-126", &[])])},
            {"output": plan(&[("ACME-123", &[]), ("ACME-124", &["ACME-123"]), ("ACME-125", &[])])}
        ]),
    );
    sprint_steps(&mut script, true, &plan(&[("ACME-126", &[])]));
    script.insert("requirements@ACME-126".into(), json!([{"hang": true}]));
    script
}

/// The owner, in Slack: replies in the first proposal's thread, then presses Approve on every
/// other decision's message, once each.
fn replies_once_then_approves_in_slack(
    stub: SlackStub,
    slack: Arc<Slack<SlackStub>>,
) -> impl FnMut(&Daemon) {
    let seen = Mutex::new(BTreeSet::new());
    move |d: &Daemon| {
        for decision in d.decisions().unwrap() {
            if decision.status != DecisionStatus::Pending
                || !seen.lock().unwrap().insert(decision.id.clone())
            {
                continue;
            }
            let posted = stub.message_of(&decision.id);
            let first_proposal =
                decision.kind == DecisionKind::Sprint && decision.id.ends_with("-sprint-1");
            let answer = if first_proposal {
                message(
                    OWNER,
                    "Leave ACME-126 for the next sprint.",
                    "1800000100.000001",
                    posted["ts"].as_str(),
                )
            } else {
                press_on(&posted, "approve", OWNER)
            };
            deliver(&slack, &[answer]);
        }
    }
}

/// The content of each sprint proposal and review as posted in Slack.
fn posted_proposals_and_reviews(d: &Daemon, stub: &SlackStub) -> Vec<String> {
    d.decisions()
        .unwrap()
        .into_iter()
        .filter(|r| matches!(r.kind, DecisionKind::Sprint | DecisionKind::Review))
        .map(|r| {
            stub.message_of(&r.id)["blocks"][1]["text"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

fn assert_the_goal_and_purpose_reach_the_owner_and_every_launch(env: &Env, posted: &[String]) {
    assert_eq!(
        posted.len(),
        4,
        "two proposals, one review, and the next sprint's own proposal"
    );
    assert!(
        posted
            .iter()
            .all(|t| t.starts_with(&format!("Goal: {GOAL}")))
    );
    let prompts: Vec<String> = env
        .records()
        .iter()
        .map(|r| r["prompt"].as_str().unwrap().to_owned())
        .collect();
    // A resumed session's next turn names only its item; the session holds the rest.
    assert!(
        prompts
            .iter()
            .filter(|p| !p.starts_with("# Your work turn"))
            .all(|p| p.contains(GOAL))
    );
    let issue_prompts: Vec<&String> = prompts
        .iter()
        .filter(|p| p.contains("- Issue: ACME-"))
        .collect();
    assert_ne!(issue_prompts.len(), 0);
    assert!(
        issue_prompts.iter().all(|p| p.contains(PURPOSE)),
        "issue launches carry the sprint's purpose"
    );
}

fn assert_dependencies_and_the_held_merge(env: &Env, d: &Daemon, gh: &FakeGitHub) {
    let merged_123 =
        event_index(env, |e| e["event"] == "merged" && e["issue"] == "ACME-123").unwrap();
    let begun_124 =
        event_index(env, |e| e["event"] == "filed" && e["issue"] == "ACME-124").unwrap();
    let begun_125 =
        event_index(env, |e| e["event"] == "filed" && e["issue"] == "ACME-125").unwrap();
    assert!(
        begun_124 > merged_123,
        "ACME-124 starts after ACME-123 merges"
    );
    assert!(begun_125 < merged_123, "ACME-125 runs alongside ACME-123");
    // ACME-125's head changes when ACME-123 merges while it waits, which asks for approval again.
    let approved: Vec<String> = d
        .decisions()
        .unwrap()
        .into_iter()
        .filter(|x| {
            x.kind == DecisionKind::Merge
                && x.issue.as_deref() == Some("ACME-125")
                && x.status == DecisionStatus::Answered
        })
        .filter_map(|x| x.sha)
        .collect();
    let pr = history_entry(d, "ACME-125").unwrap().flow.pr.unwrap();
    let merges: Vec<String> = gh
        .calls()
        .into_iter()
        .filter(|c| c.starts_with(&format!("merge {pr} ")))
        .collect();
    let [merge] = merges.as_slice() else {
        panic!("ACME-125 merges once: {merges:?}");
    };
    assert!(
        approved
            .iter()
            .any(|sha| *merge == format!("merge {pr} {sha}")),
        "{merge} is a commit the owner approved: {approved:?}"
    );
}

fn assert_the_facts_read_the_owners_settings(env: &Env) {
    // The facts step reads the owner's settings, which the base's worktree need not hold.
    let settings = env.state().join("sources/config.toml");
    let facts_item = std::fs::read_dir(env.state().join("board/archive"))
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .find(|t| t.contains("step: facts"))
        .unwrap();
    assert!(facts_item.contains(&settings.display().to_string()));
    assert_eq!(
        std::fs::read_to_string(&settings).unwrap(),
        std::fs::read_to_string(env.repo.join(".ovenspring/config.toml")).unwrap()
    );
}

fn assert_the_next_plan_reads_the_last_review(env: &Env, d: &Daemon, next: &str) {
    // The next plan reads the review it follows and the owner's answer to it.
    let ended = std::fs::read_dir(env.state().join("sprints"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|x| x == "json"))
        .unwrap();
    let review_answer = d
        .decisions()
        .unwrap()
        .into_iter()
        .find(|r| r.kind == DecisionKind::Review)
        .map(|r| env.state().join(format!("sources/answers/{}.md", r.id)))
        .unwrap();
    let next_plan = std::fs::read_dir(env.state().join("board/archive"))
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .find(|t| t.contains("step: sprint-plan") && t.contains(&format!("sprint: {next}")))
        .expect("the next sprint's proposal");
    assert!(
        next_plan.contains(&ended.display().to_string()),
        "{next_plan}"
    );
    assert!(
        next_plan.contains(&review_answer.display().to_string()),
        "{next_plan}"
    );
}

fn assert_events_read_each_proposal_once(env: &Env, d: &Daemon, next: &str) {
    let page = Dashboard::start(env).get("/api/v1/events?from=0").json();
    let proposals: Vec<&Value> = page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .filter(|l| l["kind"] == "decision" && l["fields"]["kind"] == "sprint")
        .collect();
    let proposed: Vec<(Value, Value, Value)> = proposals
        .iter()
        .map(|l| {
            (
                l["fields"]["posted"].clone(),
                l["fields"]["proposal"].clone(),
                l["sprint"]["id"].clone(),
            )
        })
        .collect();
    let first = proposals[0]["sprint"]["id"].clone();
    assert_ne!(first, json!(next));
    assert_eq!(
        proposed,
        [
            (
                json!(true),
                json!({"issues": 4, "purpose": PURPOSE}),
                first.clone()
            ),
            (json!(true), json!({"issues": 3, "purpose": PURPOSE}), first),
            (
                json!(true),
                json!({"issues": 1, "purpose": PURPOSE}),
                json!(next)
            ),
        ]
    );
    let mut ids: Vec<String> = d
        .decisions()
        .unwrap()
        .into_iter()
        .filter(|r| r.kind == DecisionKind::Sprint)
        .map(|r| r.id)
        .collect();
    ids.sort();
    let mut listed: Vec<String> = proposals
        .iter()
        .map(|l| l["fields"]["id"].as_str().unwrap().to_owned())
        .collect();
    listed.sort();
    assert_eq!(listed, ids, "one line for each proposal posted");
}

/// Exports the fact names stored by both state machines.
fn assert_exported_fact_names(store: &ovenspring_store::Store, sprint: &str) {
    use ovenspring_daemon::download::{Scope, download};
    let text = download(store, &Scope::Sprint(sprint.to_owned()), &[]).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for (kind, name) in [("sprint-fact", "PlanDone"), ("fact", "DependenciesMerged")] {
        assert!(
            lines
                .iter()
                .any(|line| line["event"] == kind && line["fact"] == name),
            "{name}"
        );
    }
}

/// Whether the agreements checkout of `sprint` and its local branch exist on the owner's machine.
fn agreements_checkout(env: &Env, sprint: &str) -> (bool, bool) {
    let checkout = env
        .state()
        .join(format!("worktrees/agreements-{sprint}"))
        .exists();
    let branch = !git(
        &env.repo,
        &[
            "for-each-ref",
            &format!("refs/heads/ovenspring/agreements-{sprint}"),
        ],
    )
    .is_empty();
    (checkout, branch)
}

#[test]
fn whole_sprint_runs_from_proposal_to_the_start_of_the_next_sprint() {
    let env = Env::new();
    let issues = vec![
        issue("ACME-123", &[]),
        issue("ACME-124", &["ACME-123"]),
        issue("ACME-125", &[]),
        issue("ACME-126", &[]),
    ];
    let stub = SlackStub::default();
    let slack = stub.channel();
    prepare(&env, "", &whole_sprint_script());
    let (mut d, gh, _) = start(&env, issues, slack.clone());
    run_until(
        &mut d,
        replies_once_then_approves_in_slack(stub.clone(), slack),
        |_| {
            env.events()
                .iter()
                .any(|e| e["event"] == "filed" && e["issue"] == "ACME-126")
        },
    );

    assert_eq!(
        sprint_filed(&env),
        [
            "sprint-plan",
            "sprint-plan",
            "facts",
            "sprint-review",
            "agreements-check",
            "sprint-plan"
        ]
    );
    let second_plan = std::fs::read_dir(env.state().join("board/archive"))
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .filter(|t| t.contains("step: sprint-plan"))
        .find(|t| t.contains("/sources/answers/"))
        .expect("the second proposal names the owner's reply");
    assert!(second_plan.contains("sprint-"));
    assert_the_facts_read_the_owners_settings(&env);
    // The sprint settled with its issues released: each record left `issues/` for the history of
    // the sprint it merged in.
    let [first] = d
        .store()
        .record_names("sprints")
        .unwrap()
        .try_into()
        .unwrap();
    assert_exported_fact_names(d.store(), &first);
    for key in ["ACME-123", "ACME-124", "ACME-125"] {
        assert!(
            !env.state().join(format!("issues/{key}.json")).exists(),
            "{key}"
        );
        let kept = env.history(&first, key).expect(key);
        assert_eq!(kept.flow.stage, Stage::Merged, "{key}");
        assert!(!kept.release_due, "{key}");
    }
    assert_the_goal_and_purpose_reach_the_owner_and_every_launch(
        &env,
        &posted_proposals_and_reviews(&d, &stub),
    );
    assert_dependencies_and_the_held_merge(&env, &d, &gh);
    // The issue's page links to the issue on the tracker it came from.
    let detail = ovenspring_daemon::history::issue_detail(d.store(), "ACME-125", None, None)
        .unwrap()
        .unwrap();
    assert_eq!(
        detail.tracker.as_deref(),
        Some("https://linear.app/acme/issue/ACME-125")
    );
    assert!(
        git(
            &env.origin,
            &["show", "develop:.ovenspring/agreements/common.md"]
        )
        .contains("Run migrations in the e2e lane.")
    );
    let next = d.sprint().unwrap().unwrap();
    assert_events_read_each_proposal_once(&env, &d, &next.id);
    assert_the_next_plan_reads_the_last_review(&env, &d, &next.id);
    assert_eq!(next.stage, SprintStage::Running);
    assert_eq!(next.plan.unwrap().issues[0].key, "ACME-126");
    let next_proposal_approved = event_index(&env, |e| {
        e["event"] == "decision-answered"
            && e["id"]
                .as_str()
                .is_some_and(|id| id.starts_with(&format!("sprint-{}-", next.id)))
    })
    .expect("the next sprint's proposal is answered");
    let begun_126 =
        event_index(&env, |e| e["event"] == "filed" && e["issue"] == "ACME-126").unwrap();
    assert!(
        next_proposal_approved < begun_126,
        "the next sprint's issues start only after its own proposal is approved"
    );
}

#[test]
fn dependency_closed_as_already_delivered_files_exception_for_its_queued_dependent() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "sprint-plan".into(),
        json!([{"output": plan(&[("ACME-123", &[]), ("ACME-124", &["ACME-123"])])}]),
    );
    script.insert(
        "requirements@ACME-123".into(),
        json!([{"output": {"decision": "close", "structuralScale": "small",
                           "convergence": {"outcome": "Checkout retries a failed payment"},
                           "evidence": "Already delivered by src/checkout/retry.rs"}}]),
    );
    script.insert("exception@ACME-124".into(), json!([{"hang": true}]));
    let (mut d, _, channel, tracker) = setup(
        &env,
        "",
        &script,
        vec![issue("ACME-123", &[]), issue("ACME-124", &["ACME-123"])],
    );
    run_until(&mut d, owner(channel, approve), |d| {
        matches!(stage(d, "ACME-124"), Stage::Exception { .. })
    });

    let calls = tracker.calls();
    let comment = calls
        .iter()
        .position(|(k, c)| {
            k == "ACME-123" && c.contains("Already delivered by src/checkout/retry.rs")
        })
        .unwrap();
    let closed = calls
        .iter()
        .position(|(k, c)| k == "ACME-123" && c == "state: Canceled")
        .unwrap();
    assert!(comment < closed);
    assert_eq!(stage(&d, "ACME-123"), Stage::Dropped);
    let filed: Vec<String> = support::scripts::filed_steps(&env, "ACME-124");
    assert_eq!(
        filed,
        ["exception"],
        "the lead decides; ACME-124 does not start on its own"
    );
    assert_eq!(env.ports("ACME-124").len(), 1, "the lead can take it up");
}

#[test]
fn an_issue_gets_its_ports_when_it_starts_and_keeps_them_across_a_daemon_restart() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert("requirements".into(), json!([{"hang": true}]));
    env.configure(&CONFIG.replace("issues_at_once = 3", "issues_at_once = 1"));
    env.add_branch("develop");
    env.script_agents(&Value::Object(script));
    let (mut d, _, _) = start(&env, vec![], Arc::new(RecordingChannel::default()));
    for key in ["ACME-1", "ACME-2"] {
        d.begin_issue(&support::new_issue(key, "Export", vec![]))
            .unwrap();
    }
    d.tick().unwrap();
    assert_eq!(stage(&d, "ACME-2"), Stage::Queued);
    let first = env.ports("ACME-1");
    assert_eq!((first.len(), env.ports("ACME-2").len()), (1, 0));

    env.set_port_count(2);
    drop(d);
    let (mut d, _, _) = start(&env, vec![], Arc::new(RecordingChannel::default()));
    d.recover().unwrap();
    d.tick().unwrap();
    assert_eq!(env.ports("ACME-1"), first);
    assert_eq!(env.ports("ACME-2"), [] as [u16; 0], "still queued");
    support::request_cancel(d.store(), "ACME-1", "Not needed.");
    let started = |d: &Daemon| stage(d, "ACME-2") != Stage::Queued;
    run_until(
        &mut d,
        |d| assert_eq!(env.ports("ACME-2").len(), if started(d) { 2 } else { 0 }),
        started,
    );
}

#[test]
fn an_issue_whose_ports_cannot_all_be_supplied_does_not_start_and_says_why() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "exception".into(),
        json!([{"output": {"action": "rescope", "note": "Try it again."}}]),
    );
    prepare(&env, "", &script);
    env.set_port_count(12_768);
    // Bound while the pool is locked, so it is no port a test beside this one was given.
    let _taken = {
        let pool = ovenspring_daemon::app::PortPool::account().unwrap();
        let claims = pool.lock().unwrap();
        let port = claims.reserve(&env.state().join("taken"), 1).unwrap()[0];
        support::bind(port)
    };
    let (mut d, _, _) = start(&env, vec![], Arc::new(RecordingChannel::default()));
    d.begin_issue(&support::new_issue("ACME-1", "Export", vec![]))
        .unwrap();

    run_until(
        &mut d,
        |_| {},
        |d| d.issue("ACME-1").unwrap().unwrap().stopped.is_some(),
    );

    let stopped = d.issue("ACME-1").unwrap().unwrap().stopped.unwrap();
    assert_eq!(stopped.operation, "starting it");
    assert!(
        stopped.error.contains("12768 ports are needed")
            && stopped.error.contains("from 20000 to 32767"),
        "{}",
        stopped.error
    );
    // Nor does the lead's answer start it without them.
    let only_the_lead_has_it = |_: &Daemon| {
        let filed = support::scripts::filed_steps(&env, "ACME-1");
        assert!(
            filed.iter().all(|step| step == "exception"),
            "a step of its work was filed: {filed:?}"
        );
    };
    run_until(&mut d, only_the_lead_has_it, |_| {
        env.events().iter().any(|e| {
            e["event"] == "operation-failed"
                && e["issue"] == "ACME-1"
                && e["operation"] != "starting it"
        })
    });
    assert_eq!(env.ports("ACME-1"), [] as [u16; 0]);
}

#[test]
fn a_dependent_sent_to_the_lead_holds_the_one_slot_and_no_other_issue_starts_beside_it() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "sprint-plan".into(),
        json!([{"output": plan(&[("ACME-123", &[]), ("ACME-124", &["ACME-123"]), ("ACME-125", &[])])}]),
    );
    script.insert(
        "requirements@ACME-123".into(),
        json!([{"output": {"decision": "close", "structuralScale": "small",
                           "convergence": {"outcome": "Checkout retries a failed payment"},
                           "evidence": "Already delivered by src/checkout/retry.rs"}}]),
    );
    script.insert("exception@ACME-124".into(), json!([{"hang": true}]));
    env.configure(&CONFIG.replace("issues_at_once = 3", "issues_at_once = 1"));
    env.add_branch("develop");
    env.script_agents(&Value::Object(script));
    let channel = Arc::new(RecordingChannel::default());
    let (mut d, _, _) = start(
        &env,
        vec![
            issue("ACME-123", &[]),
            issue("ACME-124", &["ACME-123"]),
            issue("ACME-125", &[]),
        ],
        channel.clone(),
    );
    run_until(&mut d, owner(channel, approve), |d| {
        matches!(stage(d, "ACME-124"), Stage::Exception { .. })
    });
    for _ in 0..5 {
        d.tick().unwrap();
    }

    assert_eq!(stage(&d, "ACME-125"), Stage::Queued);
    assert_eq!(
        support::scripts::filed_steps(&env, "ACME-125"),
        [] as [String; 0]
    );
}

#[test]
fn goal_rewritten_mid_sprint_reaches_later_launches_without_stopping_the_sprint() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "sprint-plan".into(),
        json!([{"output": plan(&[("ACME-123", &[])])}]),
    );
    script.insert(
        "requirements@ACME-123".into(),
        json!([{"wait": true, "output": {"convergence": {"outcome": "o"}, "structuralScale": "medium", "decision": "proceed"}}]),
    );
    script.insert("codebase-analysis@ACME-123".into(), json!([{"hang": true}]));
    let (mut d, _, channel, _) = setup(&env, "", &script, vec![issue("ACME-123", &[])]);
    let root = env.fake_bin.parent().unwrap().to_path_buf();
    run_until(&mut d, owner(channel.clone(), approve), |_| {
        root.join("pids-ACME-123-requirements.json").exists()
    });

    let new_goal = "Make checkout fast on mobile";
    d.set_goal(new_goal).unwrap();
    assert!(d.set_goal("  ").is_err());
    for _ in 0..5 {
        d.tick().unwrap();
    }
    assert_eq!(
        d.goal().unwrap(),
        new_goal,
        "the empty goal changed nothing"
    );
    let changes: Vec<Value> = env
        .events()
        .into_iter()
        .filter(|e| e["event"] == "goal-set")
        .collect();
    assert_eq!(changes.len(), 2, "the first goal and the change");
    assert_eq!(
        (changes[1]["old"].as_str(), changes[1]["new"].as_str()),
        (Some(GOAL), Some(new_goal))
    );
    assert_eq!(
        d.sprint().unwrap().unwrap().stage,
        SprintStage::Running,
        "the sprint goes on"
    );
    assert_eq!(
        stage(&d, "ACME-123"),
        Stage::running(Step::Requirements),
        "the running launch goes on"
    );

    std::fs::write(root.join("release-ACME-123-requirements"), "").unwrap();
    run_until(
        &mut d,
        |_| {},
        |_| root.join("pids-ACME-123-codebase-analysis.json").exists(),
    );
    let prompts: Vec<String> = env
        .records()
        .iter()
        .map(|r| r["prompt"].as_str().unwrap().to_owned())
        .collect();
    let requirements = prompts
        .iter()
        .find(|p| p.contains("requirements-ACME-123"))
        .unwrap();
    let analysis = prompts
        .iter()
        .find(|p| p.contains("codebase-analysis-ACME-123"))
        .unwrap();
    assert!(requirements.contains(GOAL) && !requirements.contains(new_goal));
    assert!(analysis.contains(new_goal) && analysis.contains(PURPOSE));
}

#[test]
fn owner_merge_setting_starts_the_next_sprint_only_after_github_reports_the_agreements_pr_merged() {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[("ACME-126", &[])]));
    script.insert("requirements@ACME-126".into(), json!([{"hang": true}]));
    let (mut d, gh, channel, _) = setup(
        &env,
        "[merge]\nby = \"owner\"\n",
        &script,
        vec![issue("ACME-120", &[]), issue("ACME-126", &[])],
    );
    run_until(&mut d, owner(channel.clone(), approve), |d| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.agreements_pr.is_some())
    });
    for _ in 0..10 {
        d.tick().unwrap();
    }
    let pr = d.sprint().unwrap().unwrap().agreements_pr.unwrap();
    assert!(
        d.sprint()
            .unwrap()
            .unwrap()
            .agreements_url
            .is_some_and(|u| u.ends_with(&format!("/pull/{pr}"))),
        "the sprint keeps the pull request's address for the owner"
    );
    assert!(
        !gh.calls().iter().any(|c| c.starts_with("merge ")),
        "the factory never merges under `owner`"
    );
    assert!(
        support::scripts::filed_steps(&env, "ACME-126").is_empty(),
        "no item of the next sprint yet"
    );
    let branch = git(
        &env.origin,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/ovenspring/agreements-*",
        ],
    );
    let touched = git(
        &env.origin,
        &["diff", "--name-only", &format!("develop...{branch}")],
    );
    assert_eq!(touched, ".ovenspring/agreements/common.md");
    assert!(
        channel.sent().iter().any(
            |m| matches!(m, Sent::Reply { text, .. } if text.ends_with(&format!("/pull/{pr}")))
        )
    );

    let ended = d.sprint().unwrap().unwrap().id;
    assert_eq!(
        agreements_checkout(&env, &ended),
        (true, true),
        "the checkout and local branch stay while the pull request is open"
    );

    gh.merge_as_owner(pr);
    // The next sprint is proposed on its own; the owner approves that proposal.
    run_until(&mut d, owner(channel, approve), |_| {
        support::scripts::filed_steps(&env, "ACME-126")
            .first()
            .map(String::as_str)
            == Some("requirements")
    });
    assert!(
        env.events()
            .iter()
            .any(|e| e["event"] == "sprint-begun" && e["after"] == ended.as_str()),
        "the sprint ended and the next one began after it"
    );
    assert_eq!(
        agreements_checkout(&env, &ended),
        (false, false),
        "the ended sprint's checkout and local branch are removed"
    );
}

#[test]
fn the_agreements_reply_asks_the_owner_to_approve_only_when_github_requires_it() {
    for (approvals_required, expected) in [
        (
            1,
            "To finish the sprint, approve the working agreements and knowledge on GitHub.",
        ),
        (
            0,
            "The factory merges the working agreements and knowledge once their checks pass, then proposes the next sprint. Nothing is needed from you.",
        ),
    ] {
        let env = Env::new();
        let mut script = Map::new();
        settling_sprint(&mut script);
        sprint_steps(&mut script, true, &plan(&[("ACME-126", &[])]));
        script.insert("requirements@ACME-126".into(), json!([{"hang": true}]));
        prepare(&env, "", &script);
        let mut gh = always_passing(&env, requiring_test());
        gh.approvals_required = approvals_required;
        let gh = Arc::new(gh);
        let channel = Arc::new(RecordingChannel::default());
        let tracker = Arc::new(RecordingTracker::default());
        *tracker.issues.lock().unwrap() = vec![issue("ACME-120", &[]), issue("ACME-126", &[])];
        let mut d = daemon(
            &env,
            ovenspring_daemon::Services {
                github: Some(gh.clone()),
                channel: Some(channel.clone()),
                tracker: Some(support::linear(tracker)),
                secrets: Vec::new(),
            },
        );
        d.set_goal(GOAL).unwrap();

        let agreements_reply = |channel: &RecordingChannel| {
            channel.sent().into_iter().find_map(|m| {
                if let Sent::Reply { text, .. } = m
                    && text.contains("working agreements and knowledge")
                {
                    Some(text)
                } else {
                    None
                }
            })
        };
        let watched = channel.clone();
        run_until(&mut d, owner(channel.clone(), approve), move |_| {
            agreements_reply(&watched).is_some()
        });

        let reply = agreements_reply(&channel).unwrap_or_default();
        assert!(
            reply.starts_with(expected),
            "{approvals_required} approvals required: {reply}"
        );
        if approvals_required > 0 {
            assert!(
                d.sprint().unwrap().unwrap().agreements_need_approval,
                "the dashboard shows it waiting for the owner's approval"
            );
        }
    }
}

#[test]
fn an_agreements_file_the_review_leaves_empty_is_deleted() {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, false, &plan(&[]));
    let mut emptied = review(false);
    emptied["output"]["agreements"] = json!([{"file": "common.md", "content": ""}]);
    script.insert("sprint-review".into(), json!([emptied]));
    let (mut d, _, channel, _) = setup(
        &env,
        "[merge]\nby = \"owner\"\n",
        &script,
        vec![issue("ACME-120", &[])],
    );
    run_until(&mut d, owner(channel.clone(), approve), |d| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.agreements_pr.is_some())
    });
    let branch = git(
        &env.origin,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/ovenspring/agreements-*",
        ],
    );
    assert_eq!(
        git(
            &env.origin,
            &["diff", "--name-status", &format!("develop...{branch}")]
        ),
        "D\t.ovenspring/agreements/common.md"
    );
}

#[test]
fn a_sprint_ending_without_an_agreements_pull_request_reports_no_cleanup_error() {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, false, &plan(&[]));
    let (mut d, _, channel, _) = setup(&env, "", &script, vec![issue("ACME-120", &[])]);
    let ended_sprint = |env: &Env| {
        env.events()
            .into_iter()
            .find(|e| e["event"] == "sprint-begun" && e.get("after").is_some())
            .map(|e| e["after"].as_str().unwrap().to_owned())
    };
    run_until(&mut d, owner(channel, approve), |_| {
        ended_sprint(&env).is_some()
    });

    let ended = ended_sprint(&env).unwrap();
    assert!(
        !env.events().iter().any(|e| e["event"] == "agreements-pr"),
        "the sprint had no agreements pull request"
    );
    assert!(
        !env.events().iter().any(|e| e["event"] == "cleanup-error"),
        "{:?}",
        env.events()
    );
    assert!(
        !env.state()
            .join(format!("worktrees/agreements-{ended}"))
            .exists()
    );
}

#[test]
fn agreements_and_knowledge_are_read_and_written_in_the_folders_the_owner_set() {
    let env = Env::new();
    std::fs::create_dir_all(env.repo.join("docs/factory/agreements")).unwrap();
    std::fs::write(
        env.repo.join("docs/factory/agreements/lead.md"),
        "- Plan the smallest sprint that reaches the purpose.\n",
    )
    .unwrap();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    let mut learned = review(true);
    learned["output"]["knowledge"] = json!([{
        "file": "checkout/saved-addresses.md",
        "content": "# Saved addresses come from the account service\n"
    }]);
    script.insert("sprint-review".into(), json!([learned]));
    let (mut d, _, channel, _) = setup(
        &env,
        "[merge]\nby = \"owner\"\n[agreements]\npath = \"docs/factory/agreements\"\n[knowledge]\npath = \"docs/knowledge\"\n",
        &script,
        vec![issue("ACME-120", &[])],
    );
    run_until(&mut d, owner(channel.clone(), approve), |d| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.agreements_pr.is_some())
    });
    let branch = git(
        &env.origin,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/ovenspring/agreements-*",
        ],
    );
    assert_eq!(
        git(
            &env.origin,
            &["diff", "--name-status", &format!("develop...{branch}")]
        ),
        "A\tdocs/factory/agreements/common.md\nA\tdocs/knowledge/checkout/saved-addresses.md"
    );
    let plan_prompt = env
        .records()
        .into_iter()
        .find_map(|r| {
            let prompt = r["prompt"].as_str()?.to_owned();
            prompt.contains("# Step: sprint-plan").then_some(prompt)
        })
        .unwrap();
    assert!(
        plan_prompt.contains("- Plan the smallest sprint that reaches the purpose."),
        "{plan_prompt}"
    );
}

#[test]
fn no_sprint_is_proposed_while_no_tracker_is_connected() {
    let env = Env::new();
    env.configure(CONFIG);
    env.script_agents(&json!({"sprint-plan": [{"output": plan(&[])}]}));
    let gh: Arc<dyn ovenspring_integrations::github::GitHub> =
        Arc::new(always_passing(&env, requiring_test()));
    let mut d = daemon(
        &env,
        ovenspring_daemon::Services {
            github: Some(gh),
            channel: Some(Arc::new(RecordingChannel::default())),
            tracker: None,
            secrets: Vec::new(),
        },
    );
    d.set_goal(GOAL).unwrap();
    for _ in 0..10 {
        d.tick().unwrap();
    }
    assert_eq!(d.sprint().unwrap(), None);
    assert!(env.records().is_empty(), "no launch");
}

#[test]
fn no_sprint_is_proposed_while_github_is_not_connected() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&json!({"sprint-plan": [{"output": plan(&[("ACME-1", &[])])}]}));
    let tracker = Arc::new(RecordingTracker::default());
    tracker.issues.lock().unwrap().push(issue("ACME-1", &[]));
    let mut d = daemon(
        &env,
        ovenspring_daemon::Services {
            github: None,
            channel: Some(Arc::new(RecordingChannel::default())),
            tracker: Some(support::linear(tracker)),
            secrets: Vec::new(),
        },
    );
    d.set_goal(GOAL).unwrap();
    for _ in 0..10 {
        d.tick().unwrap();
    }
    assert_eq!(d.sprint().unwrap(), None);
    assert!(env.records().is_empty(), "no launch");
}

#[test]
fn a_proposal_with_no_issue_tells_the_owner_what_is_missing_and_proposes_again_when_one_opens() {
    let env = Env::new();
    let mut empty = plan(&[]);
    empty["message"] = json!("No open issue serves the goal yet: saved addresses need an issue.");
    let mut script = Map::new();
    script.insert(
        "sprint-plan".into(),
        json!([{"output": empty}, {"output": plan(&[("ACME-126", &[])])}]),
    );
    script.insert("requirements@ACME-126".into(), json!([{"hang": true}]));
    let (mut d, _, channel, tracker) = setup(&env, "", &script, vec![]);
    run_until(
        &mut d,
        |_| {},
        |d| {
            d.sprint()
                .unwrap()
                .is_some_and(|s| s.stage == SprintStage::WaitingForIssues)
        },
    );
    assert!(channel.sent().iter().any(|m| matches!(m, Sent::Notice(n)
        if n.kind == ovenspring_integrations::channel::NoticeKind::WaitingForIssues
            && n.text.starts_with(&format!("Goal: {GOAL}"))
            && n.text.contains("saved addresses need an issue"))));
    assert!(d.decisions().unwrap().is_empty(), "nothing to approve");
    let told = ovenspring_daemon::overview::overview(d.store(), None, None)
        .unwrap()
        .told_waiting
        .unwrap();
    assert!(
        told.link.is_some_and(|l| l.starts_with(&format!(
            "https://slack.test/archives/{}/",
            support::slack_stub::CHANNEL
        ))),
        "the overview links to the lead's message"
    );

    *tracker.issues.lock().unwrap() = vec![issue("ACME-126", &[])];
    run_until(
        &mut d,
        |_| {},
        |_| {
            sprint_filed(&env)
                .iter()
                .filter(|s| *s == "sprint-plan")
                .count()
                == 2
        },
    );
}

#[test]
fn a_goal_rewritten_while_waiting_for_an_issue_proposes_toward_it_from_the_issues_already_open() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "sprint-plan".into(),
        json!([{"output": plan(&[])}, {"output": plan(&[("ACME-126", &[])])}]),
    );
    let (mut d, _, _, _) = setup(&env, "", &script, vec![issue("ACME-126", &[])]);
    let waiting = |d: &Daemon| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.stage == SprintStage::WaitingForIssues)
    };
    run_until(&mut d, |_| {}, waiting);
    for _ in 0..3 {
        d.tick().unwrap();
    }
    assert!(waiting(&d), "the unchanged goal proposes nothing new");

    let new_goal = "Let returning customers save several addresses";
    d.set_goal(new_goal).unwrap();
    run_until(
        &mut d,
        |_| {},
        |d| {
            d.sprint()
                .unwrap()
                .is_some_and(|s| s.stage == SprintStage::AwaitingApproval)
        },
    );
    let proposals = prompts_of(&env, "sprint-plan");
    assert_eq!(proposals.len(), 2);
    assert!(proposals[1].contains(new_goal) && !proposals[1].contains(GOAL));
    // The issue already open reaches the second proposal through the issues its item names.
    let item = std::path::Path::new(
        proposals[1]
            .lines()
            .find_map(|l| l.strip_prefix("- Your item: "))
            .unwrap(),
    );
    let archived = env
        .state()
        .join("board/archive")
        .join(item.file_name().unwrap());
    let text = std::fs::read_to_string(item)
        .or_else(|_| std::fs::read_to_string(&archived))
        .unwrap();
    let issues = env.state().join("sources/issues");
    let refs = text.lines().find_map(|l| l.strip_prefix("refs: ")).unwrap();
    let named = refs
        .split(", ")
        .find(|r| std::fs::canonicalize(r).ok() == std::fs::canonicalize(&issues).ok())
        .unwrap_or_else(|| panic!("{refs}"));
    assert!(std::path::Path::new(named).join("ACME-126.md").exists());
}

#[test]
fn a_proposal_relaunched_after_a_rewrite_waits_on_the_goal_it_was_given() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "sprint-plan".into(),
        json!([{"fail": "overloaded"}, {"output": plan(&[])}, {"output": plan(&[])}]),
    );
    let (mut d, _, _, _) = setup(&env, "[roles.lead]\ncli = \"codex\"\n", &script, vec![]);
    run_until(
        &mut d,
        |_| {},
        |_| prompts_of(&env, "sprint-plan").len() == 1,
    );
    let new_goal = "Let returning customers save several addresses";
    d.set_goal(new_goal).unwrap();
    let waiting = |d: &Daemon| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.stage == SprintStage::WaitingForIssues)
    };
    run_until(&mut d, |_| {}, waiting);
    for _ in 0..3 {
        d.tick().unwrap();
    }

    let proposals = prompts_of(&env, "sprint-plan");
    assert_eq!(
        proposals.len(),
        2,
        "the lead already proposed toward the goal as it stands"
    );
    assert!(proposals[1].contains(new_goal));
    assert!(waiting(&d));
}

#[test]
fn an_issue_a_person_holds_is_left_to_them_and_the_factorys_own_work_goes_on() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "sprint-plan".into(),
        json!([{"output": plan(&[("ACME-131", &[])])}]),
    );
    script.insert(
        "requirements@ACME-131".into(),
        json!([{"wait": true, "output": support::scripts::requirements("ACME-131", "medium")["output"]}]),
    );
    script.insert("codebase-analysis@ACME-131".into(), json!([{"hang": true}]));
    let theirs = TrackerIssue {
        held: true,
        ..issue("ACME-130", &[])
    };
    let (mut d, _, channel, tracker) =
        setup(&env, "", &script, vec![theirs, issue("ACME-131", &[])]);
    run_until(&mut d, owner(channel, approve), |_| {
        support::scripts::filed_steps(&env, "ACME-131")
            .first()
            .map(String::as_str)
            == Some("requirements")
    });
    assert!(!env.state().join("sources/issues/ACME-130.md").exists());

    for i in tracker.issues.lock().unwrap().iter_mut() {
        i.held = i.key == "ACME-131";
    }
    d.tick().unwrap();
    let root = env.fake_bin.parent().unwrap().to_path_buf();
    std::fs::write(root.join("release-ACME-131-requirements"), "").unwrap();
    run_until(
        &mut d,
        |_| {},
        |_| support::scripts::filed_steps(&env, "ACME-131").len() == 2,
    );
    assert!(env.state().join("sources/issues/ACME-131.md").exists());
    assert!(env.state().join("sources/issues/ACME-130.md").exists());
    assert!(
        !tracker
            .calls()
            .iter()
            .any(|(key, what)| key == "ACME-131" && what.starts_with("state:")),
        "the factory's work on ACME-131 is not ended: {:?}",
        tracker.calls()
    );
    assert_eq!(
        support::scripts::filed_steps(&env, "ACME-131"),
        ["requirements", "codebase-analysis"]
    );
}

#[test]
fn an_issue_the_tracker_no_longer_reports_open_leaves_the_sources_unless_the_factory_holds_it() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "sprint-plan".into(),
        json!([{"output": plan(&[("ACME-131", &[])])}]),
    );
    script.insert("requirements@ACME-131".into(), json!([{"hang": true}]));
    let (mut d, _, channel, tracker) = setup(
        &env,
        "",
        &script,
        vec![issue("ACME-131", &[]), issue("ACME-132", &[])],
    );
    run_until(&mut d, owner(channel, approve), |_| {
        support::scripts::filed_steps(&env, "ACME-131")
            .first()
            .map(String::as_str)
            == Some("requirements")
    });
    let sources = env.state().join("sources/issues");
    assert!(sources.join("ACME-132.md").exists());

    tracker.issues.lock().unwrap().clear();
    d.tick().unwrap();
    assert!(!sources.join("ACME-132.md").exists());
    assert!(sources.join("ACME-131.md").exists());
}

#[test]
fn a_running_sprint_puts_the_plans_issues_on_the_board_that_are_not_there() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "requirements".into(),
        json!([{"hang": true}, {"hang": true}]),
    );
    let (mut d, _, _, _) = setup(
        &env,
        "",
        &script,
        vec![issue("ACME-131", &[]), issue("ACME-132", &[])],
    );
    let (mut state, _) = ovenspring_core::sprint::begin("s1");
    state.stage = SprintStage::Running;
    state.plan = Some(ovenspring_core::output::SprintPlanOutput {
        purpose: "Shoppers find products by what they do.".into(),
        key_results: vec!["A search by attribute returns the product.".into()],
        issues: ["ACME-131", "ACME-132"]
            .map(|key| ovenspring_core::output::PlannedIssue {
                key: key.into(),
                depends_on: vec![],
            })
            .into(),
        message: "The sprint.".into(),
    });
    d.store().write_record("sprint.json", &state).unwrap();

    d.tick().unwrap();

    for key in ["ACME-131", "ACME-132"] {
        let record = d.issue(key).unwrap().unwrap();
        assert_eq!(record.sprint.as_deref(), Some("s1"), "{key}");
    }
    assert_eq!(d.sprint().unwrap().unwrap().stage, SprintStage::Running);
}

#[test]
fn unreadable_sprint_output_is_logged_and_the_lead_runs_the_step_again() {
    use ovenspring_core::item::Status;

    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "exception".into(),
        json!([{"output": {"action": "retry", "note": "The output was lost; write it again."}}]),
    );
    let (mut d, _, _, _) = setup(&env, "", &script, vec![]);
    let (state, _) = ovenspring_core::sprint::begin("s1");
    d.store().write_record("sprint.json", &state).unwrap();
    let name = "20260101-000000-sprint-plan-sprint-s1";
    let mut item = support::item(d.store(), name, Step::SprintPlan, None);
    item.front.status = Status::Done;
    item.front.sprint = Some("s1".into());
    d.store().file_item(name, &item).unwrap();

    d.tick().unwrap();

    assert!(
        event_index(&env, |e| e["event"] == "unreadable-output"
            && e["step"] == "sprint-plan")
        .is_some(),
        "the unreadable output is logged"
    );
    let stopped = d.sprint().unwrap().unwrap();
    assert_eq!(
        (stopped.stage, stopped.failed.as_deref()),
        (SprintStage::Exception, Some("its sprint-plan step"))
    );

    // The lead chooses to run the step again: the sprint returns to proposing and files it.
    run_until(
        &mut d,
        |_| {},
        |d| d.sprint().unwrap().unwrap().stage == SprintStage::Proposing,
    );
    assert_eq!(
        sprint_filed(&env).last().map(String::as_str),
        Some("sprint-plan")
    );
}

#[test]
fn an_agreements_pull_request_that_failed_to_open_is_opened_on_a_later_poll() {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[("ACME-126", &[])]));
    script.insert("requirements@ACME-126".into(), json!([{"hang": true}]));
    let (mut d, gh, channel, _) = setup(
        &env,
        "",
        &script,
        vec![issue("ACME-120", &[]), issue("ACME-126", &[])],
    );
    gh.fail_next_open
        .store(true, std::sync::atomic::Ordering::SeqCst);
    run_until(&mut d, owner(channel, approve), |_| {
        support::scripts::filed_steps(&env, "ACME-126")
            .first()
            .map(String::as_str)
            == Some("requirements")
    });
    assert!(event_index(&env, |e| e["event"] == "agreements-error").is_some());
    assert_eq!(
        gh.calls()
            .iter()
            .filter(|c| c.starts_with("open_pull ovenspring/agreements-"))
            .count(),
        2
    );
}

/// A sprint whose agreements pull request's required check fails until `fixed` is set, with the
/// lead's `exception` proposing a recovery; run until that recovery reaches the owner, the owner
/// approving the proposal and the review but leaving the recovery.
fn agreements_failing_their_check() -> (
    Env,
    Daemon,
    Arc<FakeGitHub>,
    GitHttp,
    Arc<RecordingChannel>,
    Arc<std::sync::atomic::AtomicBool>,
) {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[("ACME-126", &[])]));
    script.insert("requirements@ACME-126".into(), json!([{"hang": true}]));
    script.insert(
        "exception".into(),
        json!([{"output": {"action": "recover", "note": "The deploy check refuses the commit's author",
            "procedure": "#!/bin/sh\necho rerun the deploy check\n", "summary": "The deploy check failed for a reason outside the code."}}]),
    );
    prepare(&env, "", &script);
    let fixed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let passing = fixed.clone();
    let fixture = GitHttp::serve(&env.origin);
    git(&env.repo, &["remote", "set-url", "origin", &fixture.url]);
    let mut gh = FakeGitHub::new(
        env.origin.clone(),
        requiring_test(),
        Box::new(move |_| {
            let state = if passing.load(std::sync::atomic::Ordering::SeqCst) {
                ovenspring_integrations::github::CheckState::Success
            } else {
                ovenspring_integrations::github::CheckState::Failure
            };
            vec![("test".to_owned(), state)]
        }),
    );
    fixture.url.clone_into(&mut gh.remote);
    let gh = Arc::new(gh);
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![issue("ACME-120", &[]), issue("ACME-126", &[])];
    let channel = Arc::new(RecordingChannel::default());
    let mut d = daemon(
        &env,
        ovenspring_daemon::Services {
            github: Some(gh.clone()),
            channel: Some(channel.clone()),
            tracker: Some(support::linear(tracker)),
            secrets: Vec::new(),
        },
    );
    d.set_goal(GOAL).unwrap();
    // The owner approves the proposal and the review, and leaves the recovery for later.
    let seen = Mutex::new(BTreeSet::new());
    let presses = channel.clone();
    let owner_approves = move |d: &Daemon| {
        for x in d.decisions().unwrap() {
            if x.status == DecisionStatus::Pending
                && x.kind != DecisionKind::Recovery
                && seen.lock().unwrap().insert(x.id.clone())
            {
                presses.push_event(approve(&x));
            }
        }
    };
    run_until(&mut d, owner_approves, |d| {
        d.decisions()
            .unwrap()
            .iter()
            .any(|x| x.kind == DecisionKind::Recovery && x.issue.is_none())
    });
    (env, d, gh, fixture, channel, fixed)
}

#[test]
fn a_failed_check_on_the_agreements_reaches_the_lead_and_the_next_sprint_starts_once_resolved() {
    let (env, mut d, gh, fixture, channel, fixed) = agreements_failing_their_check();
    assert_eq!(
        d.sprint().unwrap().unwrap().stage,
        SprintStage::Asking {
            what: Asked::Recovery
        }
    );
    assert_eq!(
        d.sprint().unwrap().unwrap().failed.as_deref(),
        Some("the agreements pull request's checks")
    );
    assert!(sprint_filed(&env).contains(&"exception".to_owned()));
    assert_eq!(
        support::scripts::filed_steps(&env, "ACME-126"),
        Vec::<String>::new()
    );
    let branch = git(
        &env.origin,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/ovenspring/agreements-*",
        ],
    );
    assert_eq!(
        git(
            &env.origin,
            &["log", "-1", "--format=%an <%ae> | %cn <%ce>", &branch]
        ),
        "factory-bot <12345678+factory-bot@users.noreply.github.com> | \
         factory-bot <12345678+factory-bot@users.noreply.github.com>"
    );
    assert!(
        fixture.accepted().iter().any(|s| s == "git-receive-pack"),
        "{:?}",
        fixture.accepted()
    );

    fixed.store(true, std::sync::atomic::Ordering::SeqCst);
    let recovery = d
        .decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.kind == DecisionKind::Recovery)
        .unwrap();
    channel.push_event(ChannelEvent::Action {
        decision: recovery.id,
        button: Button::Resolved,
        user: OWNER.into(),
    });
    // The next sprint is proposed on its own; the owner approves that proposal.
    run_until(&mut d, owner(channel.clone(), approve), |_| {
        support::scripts::filed_steps(&env, "ACME-126")
            .first()
            .map(String::as_str)
            == Some("requirements")
    });
    let merged = d
        .store()
        .read_record::<ovenspring_core::sprint::SprintState>(&format!(
            "sprints/{}.json",
            recovery_sprint(&env)
        ))
        .unwrap()
        .unwrap();
    let pr = merged.agreements_pr.unwrap();
    assert!(
        gh.calls()
            .iter()
            .any(|c| c.starts_with(&format!("merge {pr} "))),
        "the factory merged the agreements"
    );
}

#[test]
fn an_approved_sprint_recovery_runs_even_when_origin_cannot_be_fetched() {
    let (env, mut d, _gh, _fixture, channel, _fixed) = agreements_failing_their_check();
    let origin = git(&env.repo, &["remote", "get-url", "origin"]);
    git(
        &env.repo,
        &["remote", "set-url", "origin", "/nonexistent/origin.git"],
    );
    let recovery = d
        .decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.kind == DecisionKind::Recovery)
        .unwrap();
    let log = d
        .store()
        .isolated()
        .join("recoveries")
        .join(recovery.procedure.clone().unwrap())
        .with_extension("log");
    channel.push_event(approve(&recovery));
    run_until(
        &mut d,
        |_| {},
        |_| std::fs::read_to_string(&log).is_ok_and(|t| t.contains("rerun the deploy check")),
    );
    git(&env.repo, &["remote", "set-url", "origin", &origin]);
}

/// The id of the sprint whose agreements stopped, from its `exception` filing.
fn recovery_sprint(env: &Env) -> String {
    env.events()
        .into_iter()
        .find(|e| e["event"] == "filed" && e["step"] == "exception" && e["issue"].is_null())
        .and_then(|e| e["sprint"].as_str().map(str::to_owned))
        .unwrap()
}

#[test]
fn how_the_product_runs_is_found_and_started_once_before_any_sprint() {
    let env = Env::new();
    let starts = env.dir.path().join("starts");
    let start = format!(
        "echo \"$OVENSPRING_PORTS\" >> '{}'; {}",
        starts.display(),
        support::serve("\"$OVENSPRING_DATA_DIR/www\"")
    );
    let script = json!({"run-commands": [{"output": {
        "runs": "commands",
        "setup": "mkdir -p \"$OVENSPRING_DATA_DIR/www\" && touch \"$OVENSPRING_DATA_DIR/www/ready\"",
        "start": start,
        "ready": "http://127.0.0.1:$PORT/ready",
        "port_count": 2,
        "reason": "README.md says the shop runs with its dev server."
    }}]});
    let Value::Object(script) = script else {
        unreachable!()
    };
    let (mut d, _, _, _) = setup(&env, "[app]\n", &script, vec![issue("ACME-1", &[])]);

    run_until(
        &mut d,
        |d| {
            assert!(
                ovenspring_daemon::records::sprint(d.store())
                    .unwrap()
                    .is_none(),
                "no sprint while how the product runs is unsettled"
            );
        },
        |d| {
            ovenspring_daemon::product_run::read(d.store())
                .unwrap()
                .check
                .is_some()
        },
    );
    let run = ovenspring_daemon::product_run::read(d.store()).unwrap();
    assert_eq!(
        run.found.map(|f| (f.runs, f.port_count)),
        Some((ovenspring_core::output::Runs::Commands, 2))
    );
    let started = std::fs::read_to_string(&starts).unwrap();
    let ports: Vec<Vec<&str>> = started.lines().map(|l| l.split(',').collect()).collect();
    assert_eq!(
        ports.iter().map(Vec::len).collect::<Vec<_>>(),
        [2],
        "one start, with the ports the lead found: {started}"
    );
    let request = d
        .store()
        .archived_items()
        .unwrap()
        .iter()
        .map(|path| d.store().read_item(path).unwrap())
        .find(|item| item.front.step == ovenspring_core::step::Step::RunCommands)
        .unwrap()
        .body;
    for asked in [
        "`OVENSPRING_PORTS`",
        "the largest number of servers that listen on a port at the same time",
        "omit `port_count`",
    ] {
        assert!(request.contains(asked), "{asked}: {request}");
    }
    assert!(
        matches!(
            run.check,
            Some(ovenspring_daemon::product_run::RunCheck::Started { .. })
        ),
        "{:?}",
        run.check
    );
    assert!(
        !ovenspring_core::config::Config::load(&env.repo)
            .unwrap()
            .app
            .settled(),
        "the owner settles `[app]`"
    );
}

#[test]
fn a_port_count_found_for_a_product_with_nothing_to_run_is_kept_without_a_start() {
    let env = Env::new();
    let script = json!({"run-commands": [{"output": {
        "runs": "nothing",
        "port_count": 2,
        "reason": "The package is a library; its tests start an API and a mail stub together."
    }}]});
    let Value::Object(script) = script else {
        unreachable!()
    };
    let (mut d, _, _, _) = setup(&env, "[app]\n", &script, vec![]);

    run_until(
        &mut d,
        |_| {},
        |d| {
            ovenspring_daemon::product_run::read(d.store())
                .unwrap()
                .found
                .is_some()
        },
    );
    d.tick().unwrap();

    let run = ovenspring_daemon::product_run::read(d.store()).unwrap();
    let found = run.found.clone().unwrap();
    assert_eq!(
        (found.runs, found.port_count),
        (ovenspring_core::output::Runs::Nothing, 2)
    );
    assert!(run.check.is_none() && run.to_check().is_none(), "{run:?}");
}

#[test]
fn a_start_check_the_daemon_stopped_during_runs_again_on_the_next_start() {
    let env = Env::new();
    let (mut d, _, _, _) = setup(&env, "[app]\n", &Map::new(), vec![]);
    let found: ovenspring_core::output::RunCommandsOutput = serde_json::from_value(json!({
        "runs": "commands",
        "setup": "mkdir -p \"$OVENSPRING_DATA_DIR/www\"",
        "start": format!(
            "[ \"$OVENSPRING_PORTS\" != \"$PORT\" ] && {}",
            support::serve("\"$OVENSPRING_DATA_DIR/www\"")
        ),
        "ready": null,
        "port_count": 2,
        "reason": "README.md says the shop runs with its dev server."
    }))
    .unwrap();
    d.store()
        .write_record(
            "product-run.json",
            &ovenspring_daemon::product_run::ProductRun {
                item: None,
                found: Some(found),
                check: None,
            },
        )
        .unwrap();
    run_until(
        &mut d,
        |_| {},
        |d| {
            ovenspring_daemon::product_run::read(d.store())
                .unwrap()
                .check
                .is_some()
        },
    );
    let check = ovenspring_daemon::product_run::read(d.store())
        .unwrap()
        .check;
    assert!(
        matches!(
            check,
            Some(ovenspring_daemon::product_run::RunCheck::Started { .. })
        ),
        "{check:?}"
    );
}

/// The `- Knowledge:` folder a prompt names.
fn knowledge_in(prompt: &str) -> std::path::PathBuf {
    let line = prompt
        .lines()
        .find_map(|l| l.strip_prefix("- Knowledge: "))
        .unwrap();
    std::path::PathBuf::from(line.trim_matches('`'))
}

/// The records of the launches whose step is `step`, oldest first.
fn records_of(env: &Env, step: &str) -> Vec<serde_json::Value> {
    env.records()
        .into_iter()
        .filter(|r| {
            r["prompt"]
                .as_str()
                .is_some_and(|p| p.contains(&format!("# Step: {step}\n")))
        })
        .collect()
}

/// The prompts of the launches whose step is `step`, oldest first.
fn prompts_of(env: &Env, step: &str) -> Vec<String> {
    records_of(env, step)
        .into_iter()
        .map(|r| r["prompt"].as_str().unwrap().to_owned())
        .collect()
}

/// The directory of the first attempt of the launch `record` was made by, from the launch name
/// the agent was started with.
fn launch_dir_of(env: &Env, record: &serde_json::Value) -> std::path::PathBuf {
    let name = record["env"]["OVENSPRING_LAUNCH"].as_str().unwrap();
    env.state().join("launches").join(format!("{name}.1"))
}

/// The sprint the last `sprint-begun` followed.
fn ended_sprint(env: &Env) -> Option<String> {
    env.events()
        .into_iter()
        .rev()
        .find(|e| e["event"] == "sprint-begun" && e.get("after").is_some())
        .map(|e| e["after"].as_str().unwrap().to_owned())
}

/// No agreements branch on origin, and no agreements pull request opened or any pull request
/// merged.
fn assert_no_agreements_pull_request(env: &Env, gh: &FakeGitHub) {
    assert_eq!(
        git(
            &env.origin,
            &[
                "for-each-ref",
                "--format=%(refname:short)",
                "refs/heads/ovenspring/agreements-*"
            ],
        ),
        ""
    );
    let calls = gh.calls();
    assert!(
        !calls
            .iter()
            .any(|c| c.starts_with("open_pull ovenspring/agreements-") || c.starts_with("merge ")),
        "{calls:?}"
    );
}

/// What `Env::configure` committed stays as it was, in the checkout and on both branches of
/// origin, and no knowledge the review wrote reached any of them.
fn assert_repository_as_configured(env: &Env) {
    let configured = "# Working agreements\n- Name the precedent a design follows.\n";
    assert_eq!(
        std::fs::read_to_string(env.repo.join(".ovenspring/agreements/common.md")).unwrap(),
        configured
    );
    for branch in ["main", "develop"] {
        assert_eq!(
            git(
                &env.origin,
                &[
                    "show",
                    &format!("{branch}:.ovenspring/agreements/common.md")
                ]
            ),
            configured.trim_end(),
            "{branch}"
        );
        assert_eq!(
            git(
                &env.origin,
                &[
                    "ls-tree",
                    "-r",
                    "--name-only",
                    branch,
                    ".ovenspring/knowledge/checkout"
                ]
            ),
            "",
            "{branch}"
        );
    }
    assert!(!env.repo.join(".ovenspring/knowledge/checkout").exists());
}

/// The owner is shown no agreements pull request to merge: none recorded for `sprint`, no reply
/// pointing to one, and none waiting in the overview.
fn assert_no_owner_wait(env: &Env, d: &Daemon, channel: &RecordingChannel, sprint: &str) {
    let ended: ovenspring_core::sprint::SprintState = d
        .store()
        .read_record(&ovenspring_store::Store::sprint_record(sprint))
        .unwrap()
        .unwrap();
    assert_eq!(ended.agreements_pr, None);
    assert_eq!(ended.agreements_url, None);
    assert!(!env.events().iter().any(|e| e["event"] == "agreements-pr"));
    assert!(!channel.sent().iter().any(|s| matches!(s,
        Sent::Reply { text, .. } if text.contains("working agreements and knowledge") && text.contains("/pull/"))));
    assert_no_pull_request_waits(env, d);
}

/// Neither the overview nor the owner's session shows an agreements pull request waiting on the
/// owner.
fn assert_no_pull_request_waits(env: &Env, d: &Daemon) {
    let overview = ovenspring_daemon::overview::of_repo(d.store(), &env.repo).unwrap();
    assert_eq!(overview.agreements, None);
    assert!(
        !overview
            .decisions
            .iter()
            .any(|w| w.waiting.ask == ovenspring_daemon::overview::Ask::MergeOnGithub)
    );
    let config = ovenspring_core::config::Config::load(&env.repo).unwrap();
    let requests = ovenspring_daemon::session::requests(d.store(), &config).unwrap();
    assert!(
        !requests
            .iter()
            .any(|w| w.link.as_deref().is_some_and(|l| l.contains("/pull/"))),
        "{requests:?}"
    );
}

/// Closing a sprint while the files are kept only on this machine writes the
/// review there, reaches neither the repository nor GitHub, and the next launch reads it through
/// its own copy.
#[test]
fn a_sprint_closed_while_kept_only_on_this_machine_applies_its_review_there_and_the_next_launch_reads_it()
 {
    let env = Env::new();
    let seeded = "- Plan the smallest sprint that reaches the purpose.\n";
    let approved = env.isolated().join("agreements");
    std::fs::create_dir_all(&approved).unwrap();
    std::fs::write(approved.join("lead.md"), seeded).unwrap();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    script["sprint-plan"].as_array_mut().unwrap()[1] = json!({"hang": true});
    let mut learned = review(true);
    learned["output"]["agreements"]
        .as_array_mut()
        .unwrap()
        .push(json!({"file": "lead.md", "content": ""}));
    let saved = "# Saved addresses come from the account service\n";
    learned["output"]["knowledge"] =
        json!([{"file": "checkout/saved-addresses.md", "content": saved}]);
    script.insert("sprint-review".into(), json!([learned]));
    let (mut d, gh, channel, _) = setup(
        &env,
        "[agreements]\nin_repository = false\n",
        &script,
        vec![issue("ACME-120", &[])],
    );

    run_until(&mut d, owner(channel.clone(), approve), |_| {
        prompts_of(&env, "sprint-plan").len() == 2
    });

    let plans = prompts_of(&env, "sprint-plan");
    assert!(
        plans[0].contains(&format!(
            "What the team learned about its own work, as applied on this machine.\n\n{seeded}"
        )),
        "{}",
        plans[0]
    );
    // Applied on this machine, deleting the file the review emptied.
    assert_eq!(
        std::fs::read_to_string(approved.join("common.md")).unwrap(),
        review(true)["output"]["agreements"][0]["content"]
    );
    let knowledge = env.isolated().join("knowledge");
    assert_eq!(
        std::fs::read_to_string(knowledge.join("checkout/saved-addresses.md")).unwrap(),
        saved
    );
    assert!(!approved.join("lead.md").exists());
    // Nothing reached the repository: what `Env::configure` committed stays as it was.
    assert_no_agreements_pull_request(&env, &gh);
    assert_repository_as_configured(&env);
    let ended = ended_sprint(&env).unwrap();
    assert_no_owner_wait(&env, &d, &channel, &ended);
    assert!(
        env.events()
            .iter()
            .any(|e| e["event"] == "agreements-applied" && e["sprint"] == ended.as_str())
    );
    // The next sprint's launch reads the review through its own copy.
    assert!(plans[1].contains("- Run migrations in the e2e lane."));
    assert!(!plans[1].contains(seeded.trim_end()));
    let own = launch_dir_of(&env, &records_of(&env, "sprint-plan")[1]);
    assert_eq!(
        knowledge_in(&plans[1]),
        own.join("knowledge"),
        "{}",
        plans[1]
    );
    assert_eq!(
        std::fs::read_to_string(own.join("knowledge/checkout/saved-addresses.md")).unwrap(),
        saved
    );
    assert_eq!(
        std::fs::read_to_string(own.join("agreements/common.md")).unwrap(),
        review(true)["output"]["agreements"][0]["content"]
    );
    assert!(!own.join("agreements/lead.md").exists());
    d.stop_launches();
}

/// Rewrites the settings file so the files are kept in the repository or only on this machine,
/// as a save from Settings does; the next pass reloads it.
fn keep_in_repository(env: &Env, in_repository: bool) {
    let path = env.repo.join(".ovenspring/config.toml");
    let only_here = "\n[agreements]\nin_repository = false\n";
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace(only_here, "");
    let text = if in_repository {
        text
    } else {
        format!("{text}{only_here}")
    };
    std::fs::write(path, text).unwrap();
}

/// The index of the first event `pred` holds for, which a pass made after the daemon reloaded
/// the settings switched to keep the files in the repository or not, as `in_repository` says.
fn after_the_switch(env: &Env, in_repository: bool, pred: impl Fn(&Value) -> bool) -> usize {
    let at = event_index(env, pred).unwrap();
    let switch = json!({"setting": "agreements.in_repository", "value": in_repository});
    let reloaded = env
        .events()
        .iter()
        .rposition(|e| {
            e["event"] == "config-reloaded"
                && e["changes"].as_array().is_some_and(|c| c.contains(&switch))
        })
        .unwrap_or_else(|| panic!("no reload of {switch}: {:?}", env.events()));
    assert!(reloaded < at, "{:?}", env.events());
    at
}

/// Nothing was written where the files are kept on this machine.
fn assert_nothing_kept_on_this_machine(env: &Env) {
    for folder in ["agreements", "knowledge"] {
        let dir = env.isolated().join(folder);
        assert!(
            std::fs::read_dir(&dir).map_or(true, |mut entries| entries.next().is_none()),
            "{}",
            dir.display()
        );
    }
}

/// The owner pauses the factory with Slack's `!pause`, taken in on the next pass.
fn pause_from_slack(d: &mut Daemon, channel: &RecordingChannel) {
    channel.push_event(ChannelEvent::Command {
        name: "pause".into(),
        args: String::new(),
        user: OWNER.into(),
        at: Some(ovenspring_integrations::channel::MessageRef {
            channel: "C0123456789".into(),
            ts: "1.0".into(),
            permalink: None,
            place: ovenspring_integrations::channel::Place::Channel("C0123456789".into()),
        }),
    });
    d.tick().unwrap();
    assert!(d.halt_file().exists());
}

/// Plays the owner who approves every decision but the sprint review.
fn approve_all_but_the_review(channel: Arc<RecordingChannel>) -> impl FnMut(&Daemon) {
    let seen = Mutex::new(BTreeSet::new());
    move |d: &Daemon| {
        for x in d.decisions().unwrap() {
            if x.status == DecisionStatus::Pending
                && x.kind != DecisionKind::Review
                && seen.lock().unwrap().insert(x.id.clone())
            {
                channel.push_event(approve(&x));
            }
        }
    }
}

/// A review that changes the common agreement and one knowledge file.
/// Where the daemon recorded the current sprint's review and its checks as launched to read.
fn review_place(d: &Daemon) -> ReviewPlace {
    let id = d.sprint().unwrap().unwrap().id;
    let kept = d.store().read_isolated("sprint-review.json").unwrap();
    ovenspring_core::sprint::ReviewRecord::of(&id, kept).place
}

fn learned_review() -> Value {
    let mut learned = review(true);
    learned["output"]["knowledge"] = json!([{"file": "checkout/saved-addresses.md",
        "content": "# Saved addresses come from the account service\n"}]);
    learned
}

/// An agreements pull request open, waiting on the owner's merge, when the owner turns keeping the
/// files in the repository off: it waits on nobody from then on, also while paused, and once the
/// factory runs the review is dropped and the next sprint proposed, the pull request left as it is.
#[test]
fn an_agreements_pull_request_open_when_the_files_move_to_this_machine_is_left_unmerged_and_the_next_sprint_is_proposed()
 {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    prepare(&env, "[merge]\nby = \"owner\"\n", &script);
    let fixture = GitHttp::serve(&env.origin);
    git(&env.repo, &["remote", "set-url", "origin", &fixture.url]);
    let mut gh = always_passing(&env, requiring_test());
    fixture.url.clone_into(&mut gh.remote);
    let channel = Arc::new(RecordingChannel::default());
    let (mut d, gh, _) = start_with(&env, gh, vec![issue("ACME-120", &[])], channel.clone());
    run_until(&mut d, owner(channel.clone(), approve), |d| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.agreements_pr.is_some())
    });
    let receive_packs = || {
        fixture
            .accepted()
            .iter()
            .filter(|s| *s == "git-receive-pack")
            .count()
    };
    let sprint = d.sprint().unwrap().unwrap();
    let pr = sprint.agreements_pr.unwrap();
    let branch = git(
        &env.origin,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/ovenspring/agreements-*",
        ],
    );
    let head = git(&env.origin, &["rev-parse", &branch]);
    let pull_replies = || {
        channel
            .sent()
            .iter()
            .filter(|s| matches!(s, Sent::Reply { text, .. } if text.contains("/pull/")))
            .count()
    };
    let replied = pull_replies();
    let opened = |env: &Env| {
        env.events()
            .iter()
            .filter(|e| e["event"] == "agreements-pr")
            .count()
    };
    assert_eq!(opened(&env), 1);
    pause_from_slack(&mut d, &channel);
    let before_switch = receive_packs();
    assert!(before_switch > 0, "{:?}", fixture.accepted());

    keep_in_repository(&env, false);
    d.tick().unwrap();

    // While paused, before the drop runs, nothing about the pull request waits on the owner.
    let paused = d.sprint().unwrap().unwrap();
    assert_eq!(paused.stage, SprintStage::ApplyingAgreements);
    assert_eq!(paused.agreements_pr, Some(pr));
    assert_no_pull_request_waits(&env, &d);

    d.resume(None).unwrap();
    run_until(
        &mut d,
        |_| {},
        |_| ended_sprint(&env).as_deref() == Some(sprint.id.as_str()),
    );

    let dropped = after_the_switch(&env, false, |e| e["event"] == "agreements-dropped");
    assert_eq!(
        env.events()[dropped]["pr"],
        pr,
        "{:?}",
        env.events()[dropped]
    );
    assert_eq!(env.events()[dropped]["sprint"], sprint.id.as_str());
    let calls = gh.calls();
    assert!(
        !calls
            .iter()
            .any(|c| c.starts_with(&format!("merge {pr} ")) || c.starts_with("close_pull ")),
        "{calls:?}"
    );
    assert_eq!(git(&env.origin, &["rev-parse", &branch]), head);
    assert_eq!(receive_packs(), before_switch, "{:?}", fixture.accepted());
    assert_nothing_kept_on_this_machine(&env);
    assert_eq!(opened(&env), 1);
    assert_eq!(pull_replies(), replied);
    let ended: ovenspring_core::sprint::SprintState = d
        .store()
        .read_record(&ovenspring_store::Store::sprint_record(&sprint.id))
        .unwrap()
        .unwrap();
    assert_eq!(ended.agreements_pr, Some(pr));
    d.stop_launches();
}

/// A review prepared and checked while the files are kept only on this machine, closed after the
/// owner turns keeping them in the repository back on, is applied in neither place.
#[test]
fn a_review_prepared_on_this_machine_and_closed_after_switching_to_the_repository_is_applied_nowhere()
 {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    script.insert("sprint-review".into(), json!([learned_review()]));
    let (mut d, gh, channel, _) = setup(
        &env,
        "[agreements]\nin_repository = false\n",
        &script,
        vec![issue("ACME-120", &[])],
    );
    run_until(&mut d, approve_all_but_the_review(channel.clone()), |d| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.stage == SprintStage::AwaitingReviewApproval)
    });
    let sprint = d.sprint().unwrap().unwrap();
    assert_eq!(review_place(&d), ReviewPlace::Machine);

    keep_in_repository(&env, true);
    run_until(&mut d, owner(channel.clone(), approve), |_| {
        ended_sprint(&env).as_deref() == Some(sprint.id.as_str())
    });

    let dropped = after_the_switch(&env, true, |e| e["event"] == "agreements-dropped");
    assert_eq!(env.events()[dropped]["sprint"], sprint.id.as_str());
    assert_eq!(env.events()[dropped].get("pr"), None);
    assert_nothing_kept_on_this_machine(&env);
    assert_no_agreements_pull_request(&env, &gh);
    assert_no_owner_wait(&env, &d, &channel, &sprint.id);
    d.stop_launches();
}

/// A review launched while the files are kept in the repository whose agreements check read them
/// on this machine is checked nowhere: switching back before the owner closes the sprint does not
/// make it apply.
#[test]
fn a_review_whose_check_read_the_other_place_is_dropped_even_after_switching_back() {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    let mut waiting = review(true);
    waiting["wait"] = json!(true);
    script.insert("sprint-review".into(), json!([waiting]));
    let (mut d, gh, channel, _) = setup(&env, "", &script, vec![issue("ACME-120", &[])]);
    run_until(&mut d, approve_all_but_the_review(channel.clone()), |_| {
        !records_of(&env, "sprint-review").is_empty()
    });
    let sprint = d.sprint().unwrap().unwrap();
    assert_eq!(review_place(&d), ReviewPlace::Repository);

    // The review runs on, launched in the repository; its check launches on this machine.
    keep_in_repository(&env, false);
    d.tick().unwrap();
    std::fs::write(
        env.fake_bin
            .parent()
            .unwrap()
            .join("release-none-sprint-review"),
        "",
    )
    .unwrap();
    run_until(&mut d, approve_all_but_the_review(channel.clone()), |d| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.stage == SprintStage::AwaitingReviewApproval)
    });
    let checks = records_of(&env, "agreements-check");
    assert_eq!(checks.len(), 1);
    let check_copy = knowledge_in(checks[0]["prompt"].as_str().unwrap());
    assert_eq!(
        check_copy,
        launch_dir_of(&env, &checks[0]).join("knowledge")
    );
    assert!(check_copy.starts_with(env.state().join("launches")));
    assert_eq!(review_place(&d), ReviewPlace::Mixed);

    keep_in_repository(&env, true);
    run_until(&mut d, owner(channel.clone(), approve), |_| {
        ended_sprint(&env).as_deref() == Some(sprint.id.as_str())
    });

    let dropped = after_the_switch(&env, true, |e| e["event"] == "agreements-dropped");
    assert_eq!(env.events()[dropped]["sprint"], sprint.id.as_str());
    assert_no_agreements_pull_request(&env, &gh);
    assert_nothing_kept_on_this_machine(&env);
    assert_no_owner_wait(&env, &d, &channel, &sprint.id);
    d.stop_launches();
}

/// A sprint stopped on its agreements pull request's failed checks, its recovery waiting on the
/// owner, is released and ends when the owner turns keeping the files in the repository off: the
/// recovery is no longer asked, the pull request is not merged, and the next sprint is proposed.
#[test]
fn a_sprint_stopped_on_its_agreements_pull_request_is_released_and_ends_when_the_files_move_to_this_machine()
 {
    let (env, mut d, gh, _fixture, _channel, _fixed) = agreements_failing_their_check();
    let stopped = d.sprint().unwrap().unwrap();
    assert_eq!(
        stopped.stage,
        SprintStage::Asking {
            what: Asked::Recovery
        }
    );
    let pr = stopped.agreements_pr.unwrap();
    let recovery = d
        .decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.kind == DecisionKind::Recovery && x.issue.is_none())
        .unwrap();
    assert!(
        matches!(
            recovery.status,
            DecisionStatus::Unsent | DecisionStatus::Pending
        ),
        "{:?}",
        recovery.status
    );

    keep_in_repository(&env, false);
    run_until(
        &mut d,
        |_| {},
        |_| {
            ended_sprint(&env).as_deref() == Some(stopped.id.as_str())
                && prompts_of(&env, "sprint-plan").len() == 2
        },
    );

    let resumed = after_the_switch(&env, false, |e| {
        e["event"] == "resumed" && e["sprint"] == stopped.id.as_str()
    });
    let dropped = event_index(&env, |e| e["event"] == "agreements-dropped").unwrap();
    assert!(resumed < dropped, "{:?}", env.events());
    assert_eq!(env.events()[dropped]["pr"], pr);
    let decision = d
        .decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.id == recovery.id)
        .unwrap();
    assert_eq!(decision.status, DecisionStatus::Superseded);
    let store = d.store();
    assert!(
        !store
            .active_items()
            .unwrap()
            .iter()
            .map(|p| store.read_item(p).unwrap())
            .any(|i| i.front.step == Step::Exception
                && i.front.sprint.as_deref() == Some(stopped.id.as_str())),
        "the stop's exception item is archived"
    );
    assert!(
        !gh.calls()
            .iter()
            .any(|c| c.starts_with(&format!("merge {pr} "))),
        "{:?}",
        gh.calls()
    );
    assert_nothing_kept_on_this_machine(&env);
    d.stop_launches();
}

/// A review applied on this machine whose second write fails leaves the approved files as they
/// were: the first write is not in effect, and once the owner turns keeping the files in the
/// repository back on before the retry, the dropped review has changed nothing on this machine.
#[test]
fn a_failed_apply_on_this_machine_dropped_after_a_switch_leaves_the_approved_files_as_they_were() {
    let env = Env::new();
    let seeded = "- Plan the smallest sprint that reaches the purpose.\n";
    let approved = env.isolated().join("agreements");
    std::fs::create_dir_all(&approved).unwrap();
    std::fs::write(approved.join("lead.md"), seeded).unwrap();
    // A file where the review's knowledge needs a folder: its write fails after the agreements'.
    let knowledge = env.isolated().join("knowledge");
    std::fs::create_dir_all(&knowledge).unwrap();
    std::fs::write(knowledge.join("checkout"), "kept\n").unwrap();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    let mut learned = learned_review();
    learned["output"]["agreements"]
        .as_array_mut()
        .unwrap()
        .push(json!({"file": "lead.md", "content": ""}));
    script.insert("sprint-review".into(), json!([learned]));
    let (mut d, gh, channel, _) = setup(
        &env,
        "[agreements]\nin_repository = false\n",
        &script,
        vec![issue("ACME-120", &[])],
    );
    run_until(&mut d, owner(channel.clone(), approve), |_| {
        event_index(&env, |e| e["event"] == "agreements-error").is_some()
    });
    let sprint = d.sprint().unwrap().unwrap();
    assert!(!approved.join("common.md").exists());
    assert_eq!(
        std::fs::read_to_string(approved.join("lead.md")).unwrap(),
        seeded
    );

    keep_in_repository(&env, true);
    run_until(
        &mut d,
        |_| {},
        |_| ended_sprint(&env).as_deref() == Some(sprint.id.as_str()),
    );

    let dropped = after_the_switch(&env, true, |e| e["event"] == "agreements-dropped");
    assert_eq!(env.events()[dropped]["sprint"], sprint.id.as_str());
    let mut kept: Vec<_> = std::fs::read_dir(&approved)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    kept.sort();
    assert_eq!(kept, ["lead.md"]);
    assert_eq!(
        std::fs::read_to_string(approved.join("lead.md")).unwrap(),
        seeded
    );
    assert_eq!(
        std::fs::read_to_string(knowledge.join("checkout")).unwrap(),
        "kept\n"
    );
    assert_no_agreements_pull_request(&env, &gh);
    d.stop_launches();
}

/// An agreements check that fails to launch while the files are kept only on this machine read
/// nothing there: once the owner switches back to the repository, the check launched there
/// checks the review prepared there, and closing the sprint opens its pull request.
#[test]
fn an_agreements_check_that_failed_to_launch_on_this_machine_leaves_the_review_to_apply_after_switching_back()
 {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    let knowledge = env.isolated().join("knowledge");
    std::fs::create_dir_all(&knowledge).unwrap();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    let mut waiting = review(true);
    waiting["wait"] = json!(true);
    script.insert("sprint-review".into(), json!([waiting]));
    let (mut d, _gh, channel, _) = setup(&env, "", &script, vec![issue("ACME-120", &[])]);
    run_until(&mut d, approve_all_but_the_review(channel.clone()), |_| {
        !records_of(&env, "sprint-review").is_empty()
    });
    let sprint = d.sprint().unwrap().unwrap();

    // The check launches on this machine, where copying the knowledge fails.
    keep_in_repository(&env, false);
    d.tick().unwrap();
    std::fs::set_permissions(&knowledge, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::write(
        env.fake_bin
            .parent()
            .unwrap()
            .join("release-none-sprint-review"),
        "",
    )
    .unwrap();
    run_until(
        &mut d,
        |_| {},
        |_| {
            event_index(&env, |e| {
                e["event"] == "operation-failed"
                    && e.to_string().contains(&knowledge.display().to_string())
            })
            .is_some()
        },
    );
    std::fs::set_permissions(&knowledge, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(records_of(&env, "agreements-check").len(), 0);
    assert_eq!(review_place(&d), ReviewPlace::Repository);

    keep_in_repository(&env, true);
    run_until(&mut d, owner(channel.clone(), approve), |_| {
        event_index(&env, |e| {
            e["event"] == "agreements-pr" && e["sprint"] == sprint.id.as_str()
        })
        .is_some()
    });

    let checks = records_of(&env, "agreements-check");
    assert_eq!(checks.len(), 1);
    assert!(
        checks[0]["prompt"]
            .as_str()
            .unwrap()
            .contains("- Knowledge: `.ovenspring/knowledge` in the worktree")
    );
    assert!(
        !env.events()
            .iter()
            .any(|e| e["event"] == "agreements-dropped")
    );
    d.stop_launches();
}

/// A review whose apply on this machine stops after its agreements are in place, before its
/// knowledge is, is finished there when the factory runs again, even after the owner turns
/// keeping the files in the repository back on: the approved files never hold half a review
/// that is then reported as not applied.
#[test]
fn an_apply_on_this_machine_stopped_halfway_is_finished_after_switching_to_the_repository() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    // A folder in the approved knowledge that cannot be emptied stops putting the knowledge in
    // place once the agreements are.
    let locked = env.isolated().join("knowledge/locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("note.md"), "kept\n").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    script.insert("sprint-review".into(), json!([learned_review()]));
    let (mut d, gh, channel, _) = setup(
        &env,
        "[agreements]\nin_repository = false\n",
        &script,
        vec![issue("ACME-120", &[])],
    );
    run_until(&mut d, owner(channel.clone(), approve), |_| {
        event_index(&env, |e| e["event"] == "agreements-error").is_some()
    });
    let sprint = d.sprint().unwrap().unwrap();
    let common = env.isolated().join("agreements/common.md");
    let saved = env.isolated().join("knowledge/checkout/saved-addresses.md");
    let applied = review(true)["output"]["agreements"][0]["content"].clone();
    assert_eq!(std::fs::read_to_string(&common).unwrap(), applied);
    assert!(!saved.exists());

    keep_in_repository(&env, true);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    run_until(
        &mut d,
        |_| {},
        |_| ended_sprint(&env).as_deref() == Some(sprint.id.as_str()),
    );

    let finished = after_the_switch(&env, true, |e| e["event"] == "agreements-applied");
    assert_eq!(env.events()[finished]["sprint"], sprint.id.as_str());
    assert!(
        !env.events()
            .iter()
            .any(|e| e["event"] == "agreements-dropped")
    );
    assert_eq!(std::fs::read_to_string(&common).unwrap(), applied);
    assert_eq!(
        std::fs::read_to_string(&saved).unwrap(),
        learned_review()["output"]["knowledge"][0]["content"]
    );
    assert_eq!(
        std::fs::read_to_string(locked.join("note.md")).unwrap(),
        "kept\n"
    );
    assert_no_agreements_pull_request(&env, &gh);
    d.stop_launches();
}

/// The sprint's record is open to launches. One edited to apply a review the owner never closed
/// writes nothing where the files are kept on this machine: the apply fails, as any other does.
#[test]
fn a_sprint_record_edited_to_apply_a_review_the_owner_never_closed_writes_nothing_on_this_machine()
{
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    script.insert("sprint-review".into(), json!([learned_review()]));
    let (mut d, gh, channel, _) = setup(
        &env,
        "[agreements]\nin_repository = false\n",
        &script,
        vec![issue("ACME-120", &[])],
    );
    let seen = Mutex::new(BTreeSet::new());
    let approve_proposals = |d: &Daemon| {
        for decision in d.decisions().unwrap() {
            if decision.kind == DecisionKind::Sprint
                && decision.status == DecisionStatus::Pending
                && seen.lock().unwrap().insert(decision.id.clone())
            {
                channel.push_event(approve(&decision));
            }
        }
    };
    run_until(&mut d, approve_proposals, |d| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.stage == SprintStage::AwaitingReviewApproval)
    });
    let mut edited: ovenspring_core::sprint::SprintState =
        d.store().read_record("sprint.json").unwrap().unwrap();
    edited.stage = SprintStage::ApplyingAgreements;
    d.store().write_record("sprint.json", &edited).unwrap();

    run_until(
        &mut d,
        |_| {},
        |_| {
            event_index(&env, |e| {
                e["event"] == "operation-failed"
                    && e["operation"] == "applying the working agreements"
            })
            .is_some()
        },
    );

    assert_nothing_kept_on_this_machine(&env);
    assert!(
        !env.events()
            .iter()
            .any(|e| e["event"] == "agreements-applied")
    );
    assert_no_agreements_pull_request(&env, &gh);
    d.stop_launches();
}

/// The sprint's record is open to launches. A review edited there while its agreements check runs,
/// to write knowledge outside its folder and an agreement no check saw, is not what the owner
/// closes: closing the sprint applies the review as its output was validated, and nothing is
/// written outside the folders kept on this machine.
#[test]
fn a_review_edited_in_the_sprint_record_during_its_check_is_not_what_closing_applies_on_this_machine()
 {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    script.insert("sprint-review".into(), json!([learned_review()]));
    script.insert(
        "agreements-check".into(),
        json!([{"output": {"findings": []}, "verdict": "pass", "wait": true}]),
    );
    let (mut d, gh, channel, _) = setup(
        &env,
        "[agreements]\nin_repository = false\n",
        &script,
        vec![issue("ACME-120", &[])],
    );
    run_until(&mut d, approve_all_but_the_review(channel.clone()), |_| {
        !records_of(&env, "agreements-check").is_empty()
    });
    let sprint = d.sprint().unwrap().unwrap();
    // From the built knowledge folder, five levels up leaves the isolated directory.
    let outside = env.isolated().parent().unwrap().join("escaped.md");
    let mut edited: Value = d.store().read_record("sprint.json").unwrap().unwrap();
    edited["review"]["knowledge"] =
        json!([{"file": "../../../../../escaped.md", "content": "escaped\n"}]);
    edited["review"]["agreements"] = json!([{"file": "common.md", "content": "- Unchecked.\n"}]);
    edited["review"]["message"] = json!("Review: nothing changes.");
    d.store().write_record("sprint.json", &edited).unwrap();
    std::fs::write(
        env.fake_bin
            .parent()
            .unwrap()
            .join("release-none-agreements-check"),
        "",
    )
    .unwrap();

    run_until(&mut d, owner(channel.clone(), approve), |_| {
        ended_sprint(&env).as_deref() == Some(sprint.id.as_str())
    });

    // The owner was shown the review that was applied, not the edited one.
    let shown: Vec<String> = d
        .decisions()
        .unwrap()
        .into_iter()
        .filter(|r| r.kind == DecisionKind::Review)
        .map(|r| r.text)
        .collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(
        shown[0].ends_with("\n\nReview: the key result is met."),
        "{shown:?}"
    );
    assert!(!outside.exists(), "{}", outside.display());
    assert_eq!(
        std::fs::read_to_string(env.isolated().join("agreements/common.md")).unwrap(),
        learned_review()["output"]["agreements"][0]["content"]
    );
    assert_eq!(
        std::fs::read_to_string(env.isolated().join("knowledge/checkout/saved-addresses.md"))
            .unwrap(),
        learned_review()["output"]["knowledge"][0]["content"]
    );
    assert_no_agreements_pull_request(&env, &gh);
    d.stop_launches();
}

/// The sprint's record is open to launches. A review prepared and checked in the repository,
/// whose record is edited to say it was reviewed on this machine before the owner turns keeping
/// the files in the repository off and closes the sprint, is applied in neither place.
#[test]
fn a_repository_review_whose_sprint_record_claims_this_machine_writes_nothing_there() {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    script.insert("sprint-review".into(), json!([learned_review()]));
    let (mut d, gh, channel, _) = setup(&env, "", &script, vec![issue("ACME-120", &[])]);
    run_until(&mut d, approve_all_but_the_review(channel.clone()), |d| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.stage == SprintStage::AwaitingReviewApproval)
    });
    let sprint = d.sprint().unwrap().unwrap();
    let mut edited: Value = d.store().read_record("sprint.json").unwrap().unwrap();
    edited["review_place"] = json!("machine");
    d.store().write_record("sprint.json", &edited).unwrap();

    keep_in_repository(&env, false);
    run_until(&mut d, owner(channel.clone(), approve), |_| {
        ended_sprint(&env).as_deref() == Some(sprint.id.as_str())
    });

    let dropped = after_the_switch(&env, false, |e| e["event"] == "agreements-dropped");
    assert_eq!(env.events()[dropped]["sprint"], sprint.id.as_str());
    assert_nothing_kept_on_this_machine(&env);
    assert_no_agreements_pull_request(&env, &gh);
    d.stop_launches();
}

/// A sprint whose review was validated and posted for closing before the upgrade kept the review
/// in the isolated directory: neither its record there nor its decision holds the review. Kept in
/// the repository, closing it opens the agreements pull request with that review, as before.
#[test]
fn a_review_posted_for_closing_before_the_upgrade_merges_its_agreements_when_closed() {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    let (mut d, _gh, channel, _) = setup(&env, "", &script, vec![issue("ACME-120", &[])]);
    run_until(&mut d, approve_all_but_the_review(channel.clone()), |d| {
        d.sprint()
            .unwrap()
            .is_some_and(|s| s.stage == SprintStage::AwaitingReviewApproval)
    });
    let sprint = d.sprint().unwrap().unwrap();
    std::fs::remove_file(env.isolated().join("sprint-review.json")).unwrap();
    for decision in d.decisions().unwrap() {
        let path = env
            .isolated()
            .join(format!("decisions/{}.json", decision.id));
        let mut kept: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        kept.as_object_mut().unwrap().remove("review");
        std::fs::write(&path, kept.to_string()).unwrap();
    }

    run_until(&mut d, owner(channel.clone(), approve), |_| {
        ended_sprint(&env).as_deref() == Some(sprint.id.as_str())
    });

    assert_the_review_merged(&env);
    d.stop_launches();
}

/// A sprint whose review was validated before the upgrade, and whose agreements check passes
/// after it, has no review kept in the isolated directory. Kept in the repository, the owner is
/// asked to close that review, and closing it merges it through the agreements pull request.
#[test]
fn a_review_checked_across_the_upgrade_is_posted_and_merges_its_agreements_when_closed() {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    script.insert(
        "agreements-check".into(),
        json!([{"output": {"findings": []}, "verdict": "pass", "wait": true}]),
    );
    let (mut d, _gh, channel, _) = setup(&env, "", &script, vec![issue("ACME-120", &[])]);
    run_until(&mut d, approve_all_but_the_review(channel.clone()), |_| {
        !records_of(&env, "agreements-check").is_empty()
    });
    let sprint = d.sprint().unwrap().unwrap();
    std::fs::remove_file(env.isolated().join("sprint-review.json")).unwrap();
    std::fs::write(
        env.fake_bin
            .parent()
            .unwrap()
            .join("release-none-agreements-check"),
        "",
    )
    .unwrap();

    run_until(&mut d, owner(channel.clone(), approve), |_| {
        ended_sprint(&env).as_deref() == Some(sprint.id.as_str())
    });

    let shown: Vec<String> = d
        .decisions()
        .unwrap()
        .into_iter()
        .filter(|r| r.kind == DecisionKind::Review)
        .map(|r| r.text)
        .collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(
        shown[0].ends_with("\n\nReview: the key result is met."),
        "{shown:?}"
    );
    assert_the_review_merged(&env);
    d.stop_launches();
}

/// The base on origin holds the agreements `review(true)` proposes: their pull request merged.
fn assert_the_review_merged(env: &Env) {
    assert_eq!(
        git(
            &env.origin,
            &["show", "develop:.ovenspring/agreements/common.md"]
        ),
        review(true)["output"]["agreements"][0]["content"]
            .as_str()
            .unwrap()
            .trim_end()
    );
}

/// A sprint record whose id is not one plain name is corrupt: the daemon does not act on it, so
/// no file named after it can lie outside the sprint's own folders.
#[test]
fn a_sprint_record_whose_id_leaves_its_folder_is_read_as_corrupt() {
    let env = Env::new();
    let mut script = Map::new();
    settling_sprint(&mut script);
    sprint_steps(&mut script, true, &plan(&[]));
    let (mut d, _gh, _channel, _) = setup(
        &env,
        "[agreements]\nin_repository = false\n",
        &script,
        vec![issue("ACME-120", &[])],
    );
    run_until(&mut d, |_| {}, |d| d.sprint().unwrap().is_some());
    let mut edited: ovenspring_core::sprint::SprintState =
        d.store().read_record("sprint.json").unwrap().unwrap();

    for id in ["../escaped", "/tmp/escaped", "a/b", ".", ""] {
        edited.id = id.to_owned();
        d.store().write_record("sprint.json", &edited).unwrap();

        let read = d.sprint();

        assert!(read.is_err(), "{id:?}: {read:?}");
    }
    d.stop_launches();
}
