#![cfg_attr(
    test,
    allow(
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "Integration tests use concise assertions; production paths remain strict."
    )
)]

mod support;

use std::path::Path;
use std::sync::Arc;

use ovenspring_core::flow::Fact;
use ovenspring_core::item::Status;
use ovenspring_core::output::{PlannedIssue, SprintPlanOutput};
use ovenspring_core::sprint::SprintStage;
use ovenspring_core::step::Step;
use ovenspring_daemon::owner::DecisionStatus;
use ovenspring_integrations::channel::{Button, ChannelEvent, DecisionKind};
use ovenspring_integrations::github::BranchRules;
use ovenspring_integrations::tracker::{TrackerComment, TrackerImage, TrackerIssue};
use serde_json::json;
use support::recording::{ImageAnswer, RecordingChannel, RecordingTracker};
use support::scripts::always_passing;
use support::{Env, daemon, daemon_timed, item as new_item};

#[test]
fn credentials_remain_masked_when_a_drop_waits_for_the_sprint_proposal_to_end() {
    let env = Env::new();
    let secret_a = format!(
        "held-a-{}",
        env.dir.path().file_name().unwrap().to_string_lossy()
    );
    let secret_b = format!(
        "held-b-{}",
        env.dir.path().file_name().unwrap().to_string_lossy()
    );
    let script = &format!(
        "input=$(cat)\nn=$(cat .ovenspring/count 2>/dev/null || echo 0)\nn=$((n + 1))\nprintf '%s' \"$input\" > .ovenspring/input-$n.json\nprintf '%s\\n' \"$n\" > .ovenspring/count\nprintf '%s\\n' \"$n\" >> .ovenspring/calls\nif [ \"$n\" -eq 1 ]; then {gate_1}; cat .ovenspring/reason; exit 2; fi\nexit 0\n",
        gate_1 = wait_for_gate("gate-1")
    );
    let (mut daemon, tracker, channel) = filtered_daemon(
        &env,
        script,
        vec![issue("ACME-131")],
        vec![secret_a.clone()],
    );
    std::fs::write(
        env.filter_file("reason"),
        format!("before {secret_a} after\n"),
    )
    .unwrap();
    let proposal = set_proposing(&daemon, None);

    daemon.tick().unwrap();
    assert!(support::wait_until(|| invocation_count(&env, "calls") == 1));
    *tracker.issues.lock().unwrap() = vec![issue("ACME-131"), issue("ACME-132")];
    std::fs::write(env.filter_file("gate-1"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |daemon| {
            assert_unpublished(&env, daemon, "ACME-131");
            assert_no_filter_events(&env, "filter-dropped");
        },
        |_| invocation_count(&env, "calls") == 2,
    );
    let second_input: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(env.filter_file("input-2.json")).unwrap())
            .unwrap();
    assert_eq!(second_input["key"], "ACME-132");
    assert_eq!(invocation_count(&env, "calls"), 2);
    assert_no_filter_events(&env, "filter-dropped");
    daemon.replace_services(services(tracker, channel, vec![secret_b]));
    assert_no_filter_events(&env, "filter-dropped");

    complete_sprint_plan(&mut daemon, &proposal, &plan(&[]));

    let dropped = filter_events(&env, "filter-dropped");
    assert_eq!(dropped.len(), 1);
    assert_eq!(dropped[0]["reason"], "before [masked] after");
    let raw_events = std::fs::read_to_string(env.state().join("events.jsonl")).unwrap();
    assert!(!raw_events.contains(&secret_a));
}

#[test]
fn selection_while_a_filter_run_is_in_flight_discards_the_result() {
    let env = Env::new();
    env.configure("");
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![issue("ACME-131")];
    let channel = Arc::new(RecordingChannel::default());
    let mut daemon = daemon(&env, services(tracker.clone(), channel.clone(), Vec::new()));

    daemon.tick().unwrap();
    let snapshot_path = env.state().join("sources/issues/ACME-131.md");
    let selected_snapshot = std::fs::read_to_string(&snapshot_path).unwrap();
    let command = named_filter_command(
        &env,
        "filter.sh",
        &format!(
            "input=$(cat)\nn=$(cat .ovenspring/count 2>/dev/null || echo 0)\nn=$((n + 1))\nprintf '%s' \"$input\" > .ovenspring/input-$n.json\nprintf '%s\\n' \"$n\" > .ovenspring/count\nprintf '%s\\n' \"$n\" >> .ovenspring/calls\ncase \"$n\" in\n1) {gate_1}; printf 'selected issue denied\\n'; exit 2;;\n2) {gate_2}; printf 'other candidate denied\\n'; exit 2;;\nesac\n",
            gate_1 = wait_for_gate("gate-1"),
            gate_2 = wait_for_gate("gate-2")
        ),
    );
    env.set_tracker_filter(Some(&command));
    support::run_until(
        &mut daemon,
        |_| {},
        |_| invocation_count(&env, "calls") == 1,
    );
    set_proposing(&daemon, Some(plan(&["ACME-131"])));
    *tracker.issues.lock().unwrap() = vec![issue("ACME-131"), issue("ACME-132")];
    std::fs::write(env.filter_file("gate-1"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |daemon| assert_candidate_retained(&env, daemon, "ACME-131", &selected_snapshot),
        |_| invocation_count(&env, "calls") == 2,
    );
    let first_input: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(env.filter_file("input-1.json")).unwrap())
            .unwrap();
    let second_input: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(env.filter_file("input-2.json")).unwrap())
            .unwrap();
    assert_eq!(first_input["key"], "ACME-131");
    assert_eq!(second_input["key"], "ACME-132");
    assert_eq!(invocation_count(&env, "calls"), 2);
    assert_eq!(
        std::fs::read_to_string(&snapshot_path).unwrap(),
        selected_snapshot
    );
    assert!(has_open_issue(&daemon, "ACME-131"));
    assert_no_filter_events(&env, "filter-dropped");
    assert_no_filter_events(&env, "filter-failed");
}

#[test]
fn a_selected_issue_left_out_of_a_revised_proposal_becomes_a_candidate_again() {
    let env = Env::new();
    let script = "input=$(cat)\nprintf '%s\\n' \"$input\" >> .ovenspring/calls\nexit 0\n";
    let (mut daemon, tracker, channel) =
        filtered_daemon(&env, script, vec![issue("ACME-131")], Vec::new());
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-131"),
    );
    let first_proposal = set_proposing(&daemon, None);
    complete_sprint_plan(&mut daemon, &first_proposal, &plan(&["ACME-131"]));
    let mut edited = issue("ACME-131");
    edited.body = "Edited while selected".into();
    tracker.issues.lock().unwrap()[0].body = edited.body.clone();

    reply_to_sprint_proposal(&mut daemon, &channel);
    complete_active_sprint_plan(&mut daemon, &plan(&[]));
    support::run_until(
        &mut daemon,
        |_| {},
        |_| {
            std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md"))
                .is_ok_and(|snapshot| snapshot == edited.render())
        },
    );

    let bodies: Vec<String> = std::fs::read_to_string(env.filter_file("calls"))
        .unwrap()
        .lines()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["body"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(bodies, ["Body of ACME-131", "Edited while selected"]);
    assert!(has_open_issue(&daemon, "ACME-131"));
}

#[test]
fn a_proposal_freezes_its_selected_snapshot_and_saved_title_and_url() {
    let env = Env::new();
    env.configure("");
    let tracker = Arc::new(RecordingTracker::default());
    let mut selected = issue("ACME-131");
    selected.title = "Selected title: from the proposal".into();
    selected.url = "https://tracker.test/issues/selected-title".into();
    let mut selected_closed = issue("ACME-133");
    selected_closed.title = "Selected title closed before approval".into();
    selected_closed.url = "https://tracker.test/issues/selected-closed".into();
    let mut revised = issue("ACME-132");
    *tracker.issues.lock().unwrap() =
        vec![selected.clone(), selected_closed.clone(), revised.clone()];
    let channel = Arc::new(RecordingChannel::default());
    let mut daemon = daemon(&env, services(tracker.clone(), channel.clone(), Vec::new()));

    daemon.tick().unwrap();
    let sources = env.state().join("sources/issues");
    let selected_snapshot = std::fs::read_to_string(sources.join("ACME-131.md")).unwrap();
    let closed_snapshot = std::fs::read_to_string(sources.join("ACME-133.md")).unwrap();
    let revised_snapshot = std::fs::read_to_string(sources.join("ACME-132.md")).unwrap();
    set_proposing(&daemon, None);

    selected.title = "Latest tracker title".into();
    selected.url = "https://tracker.test/issues/latest-title".into();
    revised.title = "Latest candidate title".into();
    revised.body = "Latest candidate body".into();
    revised.url = "https://tracker.test/issues/latest-candidate".into();
    *tracker.issues.lock().unwrap() = vec![selected.clone(), revised.clone()];
    daemon.tick().unwrap();
    daemon.tick().unwrap();

    assert_eq!(
        std::fs::read_to_string(sources.join("ACME-131.md")).unwrap(),
        selected_snapshot
    );
    assert_eq!(
        std::fs::read_to_string(sources.join("ACME-133.md")).unwrap(),
        closed_snapshot
    );
    assert_eq!(
        std::fs::read_to_string(sources.join("ACME-132.md")).unwrap(),
        revised_snapshot
    );

    complete_active_sprint_plan(&mut daemon, &plan(&["ACME-131", "ACME-133"]));
    assert_eq!(
        std::fs::read_to_string(sources.join("ACME-131.md")).unwrap(),
        selected_snapshot
    );
    assert_eq!(
        std::fs::read_to_string(sources.join("ACME-133.md")).unwrap(),
        closed_snapshot
    );
    assert_eq!(
        std::fs::read_to_string(sources.join("ACME-132.md")).unwrap(),
        "# ACME-132: Latest candidate title\n\n- URL: https://tracker.test/issues/latest-candidate\n- State: Todo\n\n## Description\n\nLatest candidate body\n"
    );

    approve_sprint_proposal(&mut daemon, &channel);
    let record = daemon.issue("ACME-131").unwrap().unwrap();
    assert_eq!(record.title, "Selected title: from the proposal");
    assert_eq!(
        record.url.as_deref(),
        Some("https://tracker.test/issues/selected-title")
    );
    let closed_record = daemon.issue("ACME-133").unwrap().unwrap();
    assert_eq!(closed_record.title, "Selected title closed before approval");
    assert_eq!(
        closed_record.url.as_deref(),
        Some("https://tracker.test/issues/selected-closed")
    );

    daemon.apply("ACME-131", Fact::DependenciesMerged).unwrap();
    let requirements = daemon
        .store()
        .active_items()
        .unwrap()
        .into_iter()
        .map(|path| daemon.store().read_item(&path).unwrap())
        .find(|item| {
            item.front.issue.as_deref() == Some("ACME-131") && item.front.step == Step::Requirements
        })
        .expect("the selected issue reaches requirements");
    assert!(
        requirements
            .body
            .contains("Settle the requirements of ACME-131: Selected title: from the proposal.")
    );
}

#[test]
fn a_selected_candidate_is_not_rejudged_while_awaiting_approval() {
    let env = Env::new();
    let script = "input=$(cat)\nn=$(cat .ovenspring/count 2>/dev/null || echo 0)\nn=$((n + 1))\nprintf '%s' \"$input\" > .ovenspring/input-$n.json\nprintf '%s\\n' \"$n\" > .ovenspring/count\nprintf '%s\\n' \"$n\" >> .ovenspring/calls\ncase \"$n\" in\n1) exit 0;;\n2) printf 'other candidate denied\\n'; exit 2;;\nesac\n";
    let (mut daemon, tracker, _) =
        filtered_daemon(&env, script, vec![issue("ACME-131")], Vec::new());

    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-131"),
    );
    let snapshot_path = env.state().join("sources/issues/ACME-131.md");
    let selected_snapshot = std::fs::read_to_string(&snapshot_path).unwrap();
    assert_eq!(invocation_count(&env, "calls"), 1);

    let first_proposal = set_proposing(&daemon, Some(plan(&["ACME-131"])));
    complete_sprint_plan(&mut daemon, &first_proposal, &plan(&["ACME-131"]));
    let pending_state = daemon.sprint().unwrap().unwrap();
    assert_eq!(pending_state.stage, SprintStage::AwaitingApproval);
    assert_eq!(pending_state.plan.unwrap().issues[0].key, "ACME-131");
    assert_candidate_retained(&env, &daemon, "ACME-131", &selected_snapshot);
    assert!(daemon.decisions().unwrap().iter().any(|decision| {
        decision.kind == DecisionKind::Sprint && decision.status == DecisionStatus::Pending
    }));

    tracker.issues.lock().unwrap()[0].body = "edited requirement after proposal".into();
    tracker.issues.lock().unwrap().push(issue("ACME-132"));
    support::run_until(
        &mut daemon,
        |daemon| assert_candidate_retained(&env, daemon, "ACME-131", &selected_snapshot),
        |_| issue_filter_events(&env, "filter-dropped", "ACME-132").len() == 1,
    );

    let second_input: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(env.filter_file("input-2.json")).unwrap())
            .unwrap();
    assert_eq!(second_input["key"], "ACME-132");
    assert_eq!(invocation_count(&env, "calls"), 2);
    assert_candidate_retained(&env, &daemon, "ACME-131", &selected_snapshot);
}

#[test]
fn an_issue_admitted_during_proposing_is_published_afterward_and_triggers_one_proposal() {
    let env = Env::new();
    env.script_agents(&json!({"sprint-plan": [{"hang": true}]}));
    let script = &format!(
        "input=$(cat)\nn=$(cat .ovenspring/count 2>/dev/null || echo 0)\nn=$((n + 1))\nprintf '%s' \"$input\" > .ovenspring/input-$n.json\nprintf '%s\\n' \"$n\" > .ovenspring/count\nprintf '%s\\n' \"$n\" >> .ovenspring/calls\nif [ \"$n\" -eq 1 ]; then {gate_1}; exit 0; fi\n{gate_2}\nexit 2\n",
        gate_1 = wait_for_gate("gate-1"),
        gate_2 = wait_for_gate("gate-2")
    );
    let command = env.write_filter_script(script);
    env.configure_filter(&command);
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![issue("ACME-131"), issue("ACME-132")];
    let channel = Arc::new(RecordingChannel::default());
    let mut timing = support::QUICK;
    timing.tracker_poll = std::time::Duration::from_secs(60);
    let mut services = services(tracker, channel, Vec::new());
    // The sprint plan launches in the base checkout, which is fetched with the GitHub connection.
    services.github = Some(Arc::new(always_passing(&env, BranchRules::default())));
    let mut daemon = daemon_timed(&env, services, timing);
    let proposal = set_proposing(&daemon, None);

    daemon.tick().unwrap();
    assert!(support::wait_until(|| invocation_count(&env, "calls") == 1));
    assert_unpublished(&env, &daemon, "ACME-131");
    std::fs::write(env.filter_file("gate-1"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |daemon| assert_unpublished(&env, daemon, "ACME-131"),
        |_| invocation_count(&env, "calls") == 2,
    );
    let second_input: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(env.filter_file("input-2.json")).unwrap())
            .unwrap();
    assert_eq!(second_input["key"], "ACME-132");
    assert_eq!(invocation_count(&env, "calls"), 2);

    complete_sprint_plan(&mut daemon, &proposal, &plan(&[]));
    assert!(env.state().join("sources/issues/ACME-131.md").exists());
    assert!(
        daemon
            .open_issues()
            .iter()
            .any(|candidate| candidate.key == "ACME-131")
    );
    let issue_opened = env
        .events()
        .iter()
        .filter(|event| event["event"] == "sprint-fact" && event["fact"] == "IssueOpened")
        .count();
    assert_eq!(issue_opened, 1);
    assert_eq!(sprint_plan_filed(&env), 1);
    assert!(support::wait_until(|| env
        .dir
        .path()
        .join("pids-none-sprint-plan.json")
        .exists()));

    daemon.stop_launches();
    complete_active_sprint_plan(&mut daemon, &plan(&[]));

    assert_eq!(
        env.events()
            .iter()
            .filter(|event| event["event"] == "sprint-fact" && event["fact"] == "IssueOpened")
            .count(),
        1
    );
    assert_eq!(sprint_plan_filed(&env), 1);
}

#[test]
fn the_filter_is_never_run_on_an_issue_a_person_holds() {
    let env = Env::new();
    let script = "input=$(cat)\nprintf '%s\\n' \"$input\" >> .ovenspring/calls\nexit 0\n";
    let held = TrackerIssue {
        held: true,
        ..issue("ACME-130")
    };
    let (mut daemon, _, _) =
        filtered_daemon(&env, script, vec![held, issue("ACME-131")], Vec::new());

    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-131"),
    );

    let judged: Vec<String> = std::fs::read_to_string(env.filter_file("calls"))
        .unwrap()
        .lines()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["key"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(judged, ["ACME-131"]);
    assert_not_published(&env, &daemon, "ACME-130");
}

#[test]
fn no_filter_poll_preserves_tracker_snapshots_and_publication_event() {
    let env = Env::new();
    env.configure("");
    let issues = vec![
        TrackerIssue {
            key: "ACME-131".into(),
            title: "Title of ACME-131".into(),
            body: "What ACME-131 asks for.".into(),
            url: "https://linear.app/acme/issue/ACME-131".into(),
            state: "Todo".into(),
            labels: vec!["checkout".into(), "urgent".into()],
            comments: vec![TrackerComment {
                author: "Reviewer".into(),
                body: "Keep the current route.".into(),
            }],
            ..TrackerIssue::default()
        },
        TrackerIssue {
            key: "ACME-132".into(),
            title: "Title of ACME-132".into(),
            body: "What ACME-132 asks for.".into(),
            url: "https://linear.app/acme/issue/ACME-132".into(),
            state: "Todo".into(),
            ..TrackerIssue::default()
        },
    ];
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = issues;
    let mut daemon = daemon(
        &env,
        ovenspring_daemon::Services {
            github: None,
            channel: Some(Arc::new(RecordingChannel::default())),
            tracker: Some(support::linear(tracker)),
            secrets: Vec::new(),
        },
    );

    daemon.tick().unwrap();

    let sources = env.state().join("sources/issues");
    assert_eq!(
        std::fs::read_to_string(sources.join("ACME-131.md")).unwrap(),
        "# ACME-131: Title of ACME-131\n\n- URL: https://linear.app/acme/issue/ACME-131\n- State: Todo\n- Labels: checkout, urgent\n\n## Description\n\nWhat ACME-131 asks for.\n\n## Comments\n\n### Reviewer\n\nKeep the current route.\n"
    );
    assert_eq!(
        std::fs::read_to_string(sources.join("ACME-132.md")).unwrap(),
        "# ACME-132: Title of ACME-132\n\n- URL: https://linear.app/acme/issue/ACME-132\n- State: Todo\n\n## Description\n\nWhat ACME-132 asks for.\n"
    );
    let keys: Vec<&str> = daemon
        .open_issues()
        .iter()
        .map(|issue| issue.key.as_str())
        .collect();
    assert_eq!(keys, ["ACME-131", "ACME-132"]);
    let tracker_events: Vec<_> = env
        .events()
        .into_iter()
        .filter(|event| event["event"] == "tracker-issues")
        .collect();
    assert_eq!(tracker_events.len(), 1);
    assert_eq!(tracker_events[0]["open"], json!(["ACME-131", "ACME-132"]));
}

#[test]
fn at_the_default_depth_only_the_top_issue_of_a_tree_is_taken_in() {
    let env = Env::new();
    let (mut daemon, _, _) = filtered_daemon(&env, RECORDING_FILTER, tree_140(), Vec::new());

    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-140"),
    );

    assert_eq!(judged_keys(&env), ["ACME-140"]);
    assert_eq!(open_keys(&daemon), ["ACME-140"]);
    assert_not_published(&env, &daemon, "ACME-141");
    assert_eq!(last_open_event(&env), json!(["ACME-140"]));
}

#[test]
fn a_saved_depth_applies_from_the_next_tracker_read_without_a_restart() {
    let env = Env::new();
    let (mut daemon, _, _) = filtered_daemon(&env, RECORDING_FILTER, tree_140(), Vec::new());
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-140"),
    );

    env.set_tracker_depth(2);
    // The first pass after the save reads the tracker at depth 2: ACME-140 leaves at that read,
    // while the command on ACME-141 is still running.
    daemon.tick().unwrap();
    assert_eq!(open_keys(&daemon), Vec::<String>::new());
    assert_eq!(last_open_event(&env), json!([]));
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-141"),
    );

    assert_eq!(judged_keys(&env), ["ACME-140", "ACME-141"]);
    assert_eq!(open_keys(&daemon), ["ACME-141"]);
    assert!(env.state().join("sources/issues/ACME-141.md").exists());
    assert_not_published(&env, &daemon, "ACME-140");
    assert_eq!(last_open_event(&env), json!(["ACME-141"]));
}

#[test]
fn a_held_parent_still_places_its_sub_issue_in_the_tree() {
    let env = Env::new();
    let command = env.write_filter_script(RECORDING_FILTER);
    env.configure_filter(&command);
    env.set_tracker_depth(2);
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![
        TrackerIssue {
            held: true,
            has_sub_issues: true,
            ..issue("ACME-150")
        },
        TrackerIssue {
            parent: Some("ACME-150".into()),
            ..issue("ACME-151")
        },
    ];
    let mut daemon = daemon(
        &env,
        services(tracker, Arc::new(RecordingChannel::default()), Vec::new()),
    );

    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-151"),
    );

    assert_eq!(judged_keys(&env), ["ACME-151"]);
    assert_eq!(open_keys(&daemon), ["ACME-151"]);
    assert!(env.state().join("sources/issues/ACME-151.md").exists());
    assert_not_published(&env, &daemon, "ACME-150");
}

/// Admits every issue and appends the issue it was given to `.ovenspring/calls`.
const RECORDING_FILTER: &str =
    "input=$(cat)\nprintf '%s\\n' \"$input\" >> .ovenspring/calls\nexit 0\n";

/// ACME-140 and its one sub-issue ACME-141, listed child first: the command runs on one issue at a
/// time in list order, so a sub-issue wrongly passed on is judged, and recorded, before its parent
/// can be published.
fn tree_140() -> Vec<TrackerIssue> {
    vec![
        TrackerIssue {
            parent: Some("ACME-140".into()),
            ..issue("ACME-141")
        },
        TrackerIssue {
            has_sub_issues: true,
            ..issue("ACME-140")
        },
    ]
}

/// The keys the recording filter was given, in the order it was run.
fn judged_keys(env: &Env) -> Vec<String> {
    std::fs::read_to_string(env.filter_file("calls"))
        .unwrap()
        .lines()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["key"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

fn open_keys(daemon: &ovenspring_daemon::Daemon) -> Vec<String> {
    daemon
        .open_issues()
        .iter()
        .map(|issue| issue.key.clone())
        .collect()
}

fn last_open_event(env: &Env) -> serde_json::Value {
    filter_events(env, "tracker-issues").last().unwrap()["open"].clone()
}

fn issue(key: &str) -> TrackerIssue {
    TrackerIssue {
        key: key.into(),
        title: format!("Title of {key}"),
        author: format!("Author of {key}"),
        body: format!("Body of {key}"),
        url: format!("https://linear.app/acme/issue/{key}"),
        state: "Todo".into(),
        ..TrackerIssue::default()
    }
}

fn services(
    tracker: Arc<RecordingTracker>,
    channel: Arc<RecordingChannel>,
    secrets: Vec<String>,
) -> ovenspring_daemon::Services {
    ovenspring_daemon::Services {
        github: None,
        channel: Some(channel),
        tracker: Some(support::linear(tracker)),
        secrets,
    }
}

fn filtered_daemon(
    env: &Env,
    script: &str,
    issues: Vec<TrackerIssue>,
    secrets: Vec<String>,
) -> (
    ovenspring_daemon::Daemon,
    Arc<RecordingTracker>,
    Arc<RecordingChannel>,
) {
    let command = env.write_filter_script(script);
    env.configure_filter(&command);
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = issues;
    let channel = Arc::new(RecordingChannel::default());
    let daemon = daemon(env, services(tracker.clone(), channel.clone(), secrets));
    (daemon, tracker, channel)
}

/// A shell loop that waits until the test creates `.ovenspring/<name>`.
fn wait_for_gate(name: &str) -> String {
    support::wait_for(Path::new(&format!(".ovenspring/{name}")))
}

fn named_filter_command(env: &Env, name: &str, script: &str) -> String {
    std::fs::write(env.filter_file(name), script).unwrap();
    format!("exec sh .ovenspring/{name}")
}

fn filter_events(env: &Env, kind: &str) -> Vec<serde_json::Value> {
    env.events()
        .into_iter()
        .filter(|event| event["event"] == kind)
        .collect()
}

fn issue_filter_events(env: &Env, kind: &str, issue: &str) -> Vec<serde_json::Value> {
    filter_events(env, kind)
        .into_iter()
        .filter(|event| event["issue"] == issue)
        .collect()
}

fn has_open_issue(daemon: &ovenspring_daemon::Daemon, key: &str) -> bool {
    daemon.open_issues().iter().any(|issue| issue.key == key)
}

fn assert_no_filter_events(env: &Env, kind: &str) {
    assert_eq!(filter_events(env, kind), Vec::<serde_json::Value>::new());
}

fn invocation_count(env: &Env, file: &str) -> usize {
    let path = env.filter_file(file);
    if !path.exists() {
        return 0;
    }
    std::fs::read_to_string(path).unwrap().lines().count()
}

fn assert_not_published(env: &Env, daemon: &ovenspring_daemon::Daemon, key: &str) {
    assert!(
        !env.state()
            .join(format!("sources/issues/{key}.md"))
            .exists()
    );
    assert!(!daemon.open_issues().iter().any(|issue| issue.key == key));
}

fn assert_unpublished(env: &Env, daemon: &ovenspring_daemon::Daemon, key: &str) {
    assert_not_published(env, daemon, key);
    assert!(
        !env.events()
            .iter()
            .any(|event| { event["event"] == "sprint-fact" && event["fact"] == "IssueOpened" }),
        "an unpublished candidate must not fire IssueOpened"
    );
}

fn assert_candidate_retained(
    env: &Env,
    daemon: &ovenspring_daemon::Daemon,
    key: &str,
    snapshot: &str,
) {
    assert_eq!(
        std::fs::read_to_string(env.state().join(format!("sources/issues/{key}.md"))).unwrap(),
        snapshot
    );
    assert!(has_open_issue(daemon, key));
    assert_eq!(
        issue_filter_events(env, "filter-dropped", key),
        Vec::<serde_json::Value>::new()
    );
}

fn set_waiting_for_issues(daemon: &ovenspring_daemon::Daemon) {
    let (mut sprint, _) = ovenspring_core::sprint::begin("filter-test");
    sprint.stage = ovenspring_core::sprint::SprintStage::WaitingForIssues;
    sprint.plan = Some(ovenspring_core::output::SprintPlanOutput {
        purpose: "Wait for admitted work".into(),
        key_results: vec![],
        issues: vec![],
        message: "No work is admitted yet.".into(),
    });
    daemon.store().write_record("sprint.json", &sprint).unwrap();
}

fn plan(issues: &[&str]) -> SprintPlanOutput {
    SprintPlanOutput {
        purpose: "Keep the selected issue's request intact".into(),
        key_results: vec!["The selected request reaches requirements unchanged".into()],
        issues: issues
            .iter()
            .map(|key| PlannedIssue {
                key: (*key).into(),
                depends_on: Vec::new(),
            })
            .collect(),
        message: "This proposal keeps the selected issue's request intact.".into(),
    }
}

fn set_proposing(
    daemon: &ovenspring_daemon::Daemon,
    current_plan: Option<SprintPlanOutput>,
) -> std::path::PathBuf {
    let (mut sprint, _) = ovenspring_core::sprint::begin("intake-test");
    sprint.stage = SprintStage::Proposing;
    sprint.plan = current_plan;
    daemon.store().write_record("sprint.json", &sprint).unwrap();

    let name = format!("sprint-plan-{}", sprint.id);
    let mut item = new_item(daemon.store(), &name, Step::SprintPlan, None);
    item.front.sprint = Some(sprint.id);
    item.front.status = Status::Doing;
    daemon.store().file_item(&name, &item).unwrap()
}

fn complete_sprint_plan(
    daemon: &mut ovenspring_daemon::Daemon,
    path: &std::path::Path,
    output: &SprintPlanOutput,
) {
    let item = daemon.store().read_item(path).unwrap();
    std::fs::write(&item.front.out, serde_json::to_vec(output).unwrap()).unwrap();
    daemon
        .store()
        .update_item(path, |item| item.front.status = Status::Done)
        .unwrap();
    daemon.tick().unwrap();
}

fn complete_active_sprint_plan(daemon: &mut ovenspring_daemon::Daemon, output: &SprintPlanOutput) {
    let path = daemon
        .store()
        .active_items()
        .unwrap()
        .into_iter()
        .find(|path| {
            daemon
                .store()
                .read_item(path)
                .is_ok_and(|item| item.front.step == Step::SprintPlan)
        })
        .expect("an active sprint-plan item exists");
    complete_sprint_plan(daemon, &path, output);
}

fn reply_to_sprint_proposal(daemon: &mut ovenspring_daemon::Daemon, channel: &RecordingChannel) {
    let decision = daemon
        .decisions()
        .unwrap()
        .into_iter()
        .find(|decision| {
            decision.kind == DecisionKind::Sprint && decision.status == DecisionStatus::Pending
        })
        .expect("the sprint proposal waits for the owner");
    let halt = daemon.halt_file();
    std::fs::write(&halt, "hold this pass while the reply is taken").unwrap();
    channel.push_event(channel.reply_to(
        &decision.id,
        "Revise the proposal without this issue.",
        "U0123456789",
    ));
    daemon.tick().unwrap();
    std::fs::remove_file(halt).unwrap();
}

fn approve_sprint_proposal(daemon: &mut ovenspring_daemon::Daemon, channel: &RecordingChannel) {
    let decision = daemon
        .decisions()
        .unwrap()
        .into_iter()
        .find(|decision| {
            decision.kind == DecisionKind::Sprint && decision.status == DecisionStatus::Pending
        })
        .expect("the sprint proposal waits for the owner");
    channel.push_event(ChannelEvent::Action {
        decision: decision.id,
        button: Button::Approve,
        user: "U0123456789".into(),
    });
    daemon.tick().unwrap();
}

fn sprint_plan_filed(env: &Env) -> usize {
    env.events()
        .iter()
        .filter(|event| event["event"] == "filed" && event["step"] == "sprint-plan")
        .count()
}

#[test]
fn changing_the_filter_command_rechecks_every_candidate_and_publishes_provisionally() {
    let env = Env::new();
    env.configure("");
    let command_a = named_filter_command(
        &env,
        "filter-a.sh",
        r#"input=$(cat)
case "$input" in
  *ACME-131*) printf 'denied by command A\n'; exit 2;;
esac
exit 0
"#,
    );
    env.set_tracker_filter(Some(&command_a));
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![issue("ACME-131"), issue("ACME-132")];
    let channel = Arc::new(RecordingChannel::default());
    let mut daemon = daemon(&env, services(tracker, channel, Vec::new()));
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-132"),
    );
    assert_not_published(&env, &daemon, "ACME-131");
    let snapshot_131 = issue("ACME-131").render();
    let snapshot_132 =
        std::fs::read_to_string(env.state().join("sources/issues/ACME-132.md")).unwrap();

    let command_b = named_filter_command(
        &env,
        "filter-b.sh",
        &format!(
            r#"input=$(cat)
case "$input" in
  *ACME-131*) printf 'x\n' >> .ovenspring/b-131; {b_gate_131}; exit 0;;
  *ACME-132*) printf 'x\n' >> .ovenspring/b-132; {b_gate_132}; printf 'denied by command B\n'; exit 2;;
esac
exit 1
"#,
            b_gate_131 = wait_for_gate("b-gate-131"),
            b_gate_132 = wait_for_gate("b-gate-132")
        ),
    );
    env.set_tracker_filter(Some(&command_b));
    support::run_until(
        &mut daemon,
        |_| {},
        |_| invocation_count(&env, "b-131") == 1,
    );
    assert_eq!(
        std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md")).unwrap(),
        snapshot_131,
        "the issue command A dropped is republished until command B judges it"
    );
    assert!(has_open_issue(&daemon, "ACME-131"));
    assert_candidate_retained(&env, &daemon, "ACME-132", &snapshot_132);
    std::fs::write(env.filter_file("b-gate-131"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |_| invocation_count(&env, "b-132") == 1,
    );
    assert_eq!(
        std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md")).unwrap(),
        snapshot_131,
        "command B's admission keeps the issue command A dropped"
    );
    assert!(has_open_issue(&daemon, "ACME-131"));
    std::fs::write(env.filter_file("b-gate-132"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |_| !issue_filter_events(&env, "filter-dropped", "ACME-132").is_empty(),
    );

    assert_eq!(invocation_count(&env, "b-131"), 1);
    assert_eq!(invocation_count(&env, "b-132"), 1);
    assert_not_published(&env, &daemon, "ACME-132");
    assert_eq!(
        std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md")).unwrap(),
        snapshot_131
    );
    assert!(has_open_issue(&daemon, "ACME-131"));
    assert_eq!(
        filter_events(&env, "filter-dropped")
            .iter()
            .map(|event| (
                event["issue"].as_str().unwrap(),
                event["reason"].as_str().unwrap()
            ))
            .collect::<Vec<_>>(),
        [
            ("ACME-131", "denied by command A"),
            ("ACME-132", "denied by command B")
        ]
    );
    assert_no_filter_events(&env, "filter-failed");
}

#[test]
fn removing_a_filter_publishes_every_current_candidate() {
    let env = Env::new();
    env.configure("");
    let command = named_filter_command(
        &env,
        "filter.sh",
        "printf 'x\\n' >> .ovenspring/calls\nprintf 'not admitted\\n'\nexit 2\n",
    );
    env.set_tracker_filter(Some(&command));
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![issue("ACME-131")];
    let mut daemon = daemon(
        &env,
        services(tracker, Arc::new(RecordingChannel::default()), Vec::new()),
    );

    daemon.tick().unwrap();
    support::run_until(
        &mut daemon,
        |daemon| assert_unpublished(&env, daemon, "ACME-131"),
        |_| filter_events(&env, "filter-dropped").len() == 1,
    );

    env.set_tracker_filter(None);
    daemon.tick().unwrap();

    assert_eq!(
        std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md")).unwrap(),
        "# ACME-131: Title of ACME-131\n\n- URL: https://linear.app/acme/issue/ACME-131\n- State: Todo\n\n## Description\n\nBody of ACME-131\n"
    );
    assert!(
        daemon
            .open_issues()
            .iter()
            .any(|issue| issue.key == "ACME-131")
    );
    assert_eq!(invocation_count(&env, "calls"), 1);
    assert_eq!(filter_events(&env, "filter-dropped").len(), 1);
    assert_no_filter_events(&env, "filter-failed");
}

#[test]
fn a_result_from_a_command_changed_while_it_ran_is_discarded() {
    let env = Env::new();
    env.configure("");
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![issue("ACME-131")];
    let mut daemon = daemon(
        &env,
        services(tracker, Arc::new(RecordingChannel::default()), Vec::new()),
    );
    daemon.tick().unwrap();

    let command_a = named_filter_command(
        &env,
        "filter-a.sh",
        &format!(
            "touch .ovenspring/a-started\n{}\nprintf 'stale rejection\\n'\nexit 2\n",
            wait_for_gate("a-gate")
        ),
    );
    env.set_tracker_filter(Some(&command_a));
    daemon.tick().unwrap();
    assert!(support::wait_until(|| env
        .filter_file("a-started")
        .exists()));
    let command_b = named_filter_command(
        &env,
        "filter-b.sh",
        "printf 'x\\n' >> .ovenspring/b-calls\nprintf 'fresh rejection\\n'\nexit 2\n",
    );
    env.set_tracker_filter(Some(&command_b));
    daemon.tick().unwrap();

    std::fs::write(env.filter_file("a-gate"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |_| filter_events(&env, "filter-dropped").len() == 1,
    );
    assert_eq!(
        filter_events(&env, "filter-dropped")[0]["reason"],
        "fresh rejection"
    );
    assert_eq!(invocation_count(&env, "b-calls"), 1);
    assert_not_published(&env, &daemon, "ACME-131");
    assert_no_filter_events(&env, "filter-failed");
}

#[test]
fn a_dropped_candidate_is_removed_before_any_agent_can_read_it() {
    let env = Env::new();
    let script = "printf 'rejected by owner policy\\n'\nexit 2\n";
    let (mut daemon, tracker, channel) =
        filtered_daemon(&env, script, vec![issue("ACME-131")], Vec::new());
    set_waiting_for_issues(&daemon);

    support::run_until(
        &mut daemon,
        |daemon| assert_unpublished(&env, daemon, "ACME-131"),
        |_| filter_events(&env, "filter-dropped").len() == 1,
    );

    let dropped = filter_events(&env, "filter-dropped");
    assert_eq!(dropped.len(), 1);
    assert_eq!(dropped[0]["issue"], "ACME-131");
    assert_eq!(dropped[0]["url"], "https://linear.app/acme/issue/ACME-131");
    assert_eq!(dropped[0]["reason"], "rejected by owner policy");
    assert_eq!(tracker.calls(), Vec::new());
    assert_eq!(channel.sent(), Vec::new());
}

#[test]
fn exit_zero_admits_and_receives_the_documented_json_from_the_repository_root() {
    let env = Env::new();
    let script = "cat > .ovenspring/filter-input.json\npwd -P > .ovenspring/filter-pwd\nexit 0\n";
    let mut candidate = issue("ACME-131");
    candidate.title = "Check the selected route".into();
    candidate.author = "owner-login".into();
    candidate.body = "Use the selected route.".into();
    candidate.labels = vec!["checkout".into(), "filter".into()];
    candidate.comments = vec![TrackerComment {
        author: "reviewer-login".into(),
        body: "Keep this route.".into(),
    }];
    let (mut daemon, _, _) = filtered_daemon(&env, script, vec![candidate], Vec::new());
    set_waiting_for_issues(&daemon);

    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| {
            daemon
                .open_issues()
                .iter()
                .any(|issue| issue.key == "ACME-131")
                && env
                    .events()
                    .iter()
                    .any(|event| event["event"] == "filed" && event["step"] == "sprint-plan")
        },
    );

    let input: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(env.filter_file("filter-input.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        input,
        json!({
            "key": "ACME-131",
            "title": "Check the selected route",
            "body": "Use the selected route.",
            "url": "https://linear.app/acme/issue/ACME-131",
            "labels": ["checkout", "filter"],
            "author": "owner-login",
            "comments": [{"author": "reviewer-login", "body": "Keep this route."}]
        })
    );
    let pwd = std::fs::read_to_string(env.filter_file("filter-pwd")).unwrap();
    assert_eq!(
        pwd.trim(),
        env.repo.canonicalize().unwrap().display().to_string()
    );
    assert!(env.state().join("sources/issues/ACME-131.md").exists());
    let issue_opened: Vec<_> = env
        .events()
        .into_iter()
        .filter(|event| event["event"] == "sprint-fact" && event["fact"] == "IssueOpened")
        .collect();
    assert_eq!(issue_opened.len(), 1);
    let sprint_plans: Vec<_> = env
        .events()
        .into_iter()
        .filter(|event| event["event"] == "filed" && event["step"] == "sprint-plan")
        .collect();
    assert_eq!(sprint_plans.len(), 1);
    assert_no_filter_events(&env, "filter-dropped");
    assert_no_filter_events(&env, "filter-failed");
}

#[test]
fn a_drop_reason_containing_a_held_credential_is_masked_without_changing_surrounding_text() {
    let env = Env::new();
    let secret = format!(
        "held-secret-{}-{}",
        std::process::id(),
        env.dir.path().file_name().unwrap().to_string_lossy()
    );
    let (mut daemon, _, _) = filtered_daemon(
        &env,
        "cat .ovenspring/reason\nexit 2\n",
        vec![issue("ACME-131")],
        vec![secret.clone()],
    );
    std::fs::write(
        env.filter_file("reason"),
        format!("before {secret} after\n"),
    )
    .unwrap();

    daemon.tick().unwrap();
    support::run_until(
        &mut daemon,
        |daemon| assert_unpublished(&env, daemon, "ACME-131"),
        |_| filter_events(&env, "filter-dropped").len() == 1,
    );

    let dropped = filter_events(&env, "filter-dropped");
    assert_eq!(dropped.len(), 1);
    assert_eq!(dropped[0]["reason"], "before [masked] after");
    let raw_events = std::fs::read_to_string(env.state().join("events.jsonl")).unwrap();
    assert!(!raw_events.contains(&secret));
}

#[test]
fn credentials_replaced_while_a_filter_run_is_held_remain_masked() {
    let env = Env::new();
    let secret_a = format!(
        "held-a-{}",
        env.dir.path().file_name().unwrap().to_string_lossy()
    );
    let secret_b = format!(
        "held-b-{}",
        env.dir.path().file_name().unwrap().to_string_lossy()
    );
    let secret_c = format!(
        "held-c-{}",
        env.dir.path().file_name().unwrap().to_string_lossy()
    );
    let script = &format!(
        "{gate}\ncat .ovenspring/reason\nexit 2\n",
        gate = wait_for_gate("gate")
    );
    let (mut daemon, tracker, channel) = filtered_daemon(
        &env,
        script,
        vec![issue("ACME-131")],
        vec![secret_a.clone()],
    );
    std::fs::write(
        env.filter_file("reason"),
        format!("before {secret_a} between {secret_b} after\n"),
    )
    .unwrap();

    daemon.tick().unwrap();
    daemon.replace_services(services(
        tracker.clone(),
        channel.clone(),
        vec![secret_b.clone()],
    ));
    daemon.replace_services(services(tracker, channel, vec![secret_c]));
    std::fs::write(env.filter_file("gate"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |daemon| assert_unpublished(&env, daemon, "ACME-131"),
        |_| filter_events(&env, "filter-dropped").len() == 1,
    );

    let dropped = filter_events(&env, "filter-dropped");
    assert_eq!(dropped.len(), 1);
    assert_eq!(
        dropped[0]["reason"],
        "before [masked] between [masked] after"
    );
    let raw_events = std::fs::read_to_string(env.state().join("events.jsonl")).unwrap();
    assert!(!raw_events.contains(&secret_a));
    assert!(!raw_events.contains(&secret_b));
}

#[test]
fn a_failed_command_publishes_the_candidate_and_records_one_failure() {
    let env = Env::new();
    let (mut daemon, _, _) = filtered_daemon(&env, "exit 1\n", vec![issue("ACME-131")], Vec::new());

    daemon.tick().unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |_| filter_events(&env, "filter-failed").len() == 1,
    );

    assert_eq!(
        std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md")).unwrap(),
        "# ACME-131: Title of ACME-131\n\n- URL: https://linear.app/acme/issue/ACME-131\n- State: Todo\n\n## Description\n\nBody of ACME-131\n"
    );
    assert!(
        daemon
            .open_issues()
            .iter()
            .any(|issue| issue.key == "ACME-131")
    );
    let failed = filter_events(&env, "filter-failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["issue"], "ACME-131");
    assert_eq!(failed[0]["error"], "exited with status 1");
}

#[test]
fn unchanged_admitted_and_dropped_inputs_run_once_and_changed_content_runs_again() {
    let env = Env::new();
    let script = &format!(
        "input=$(cat)\ncase \"$input\" in\n  *ACME-131*)\n    printf 'x\\n' >> .ovenspring/calls-131\n    case \"$input\" in\n      *updated*) {rejudge_gate}; printf 'updated candidate denied\\n'; exit 2;;\n      *) exit 0;;\n    esac;;\n  *ACME-132*) printf 'x\\n' >> .ovenspring/calls-132; printf 'second candidate denied\\n'; exit 2;;\nesac\nexit 1\n",
        rejudge_gate = wait_for_gate("rejudge-gate")
    );
    let (mut daemon, tracker, _) = filtered_daemon(
        &env,
        script,
        vec![issue("ACME-131"), issue("ACME-132")],
        Vec::new(),
    );

    daemon.tick().unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| {
            daemon
                .open_issues()
                .iter()
                .any(|issue| issue.key == "ACME-131")
                && filter_events(&env, "filter-dropped").len() == 1
        },
    );
    assert_eq!(invocation_count(&env, "calls-131"), 1);
    assert_eq!(invocation_count(&env, "calls-132"), 1);
    for _ in 0..3 {
        daemon.tick().unwrap();
    }
    assert_eq!(invocation_count(&env, "calls-131"), 1);
    assert_eq!(invocation_count(&env, "calls-132"), 1);

    let old_snapshot =
        std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md")).unwrap();
    tracker.issues.lock().unwrap()[0].body = "updated requirement".into();
    daemon.tick().unwrap();
    assert_eq!(
        std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md")).unwrap(),
        old_snapshot
    );
    assert!(support::wait_until(
        || invocation_count(&env, "calls-131") == 2
    ));
    for _ in 0..4 {
        daemon.tick().unwrap();
        assert_eq!(
            std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md")).unwrap(),
            old_snapshot
        );
        assert!(
            daemon
                .open_issues()
                .iter()
                .any(|issue| issue.key == "ACME-131")
        );
    }
    std::fs::write(env.filter_file("rejudge-gate"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| {
            filter_events(&env, "filter-dropped").len() == 2
                && !daemon
                    .open_issues()
                    .iter()
                    .any(|issue| issue.key == "ACME-131")
        },
    );
    assert_eq!(invocation_count(&env, "calls-131"), 2);
    assert_eq!(invocation_count(&env, "calls-132"), 1);
}

#[test]
fn a_result_for_changed_content_is_discarded_and_the_current_content_is_judged() {
    let env = Env::new();
    let script = &format!(
        r#"input=$(cat)
printf '%s\n' "$input" >> .ovenspring/calls
case $(( $(wc -l < .ovenspring/calls) )) in
  1) {gate_1}; printf 'stale rejection\n'; exit 2;;
  2) {gate_2}; exit 0;;
esac
exit 0
"#,
        gate_1 = wait_for_gate("gate-1"),
        gate_2 = wait_for_gate("gate-2")
    );
    let original = issue("ACME-131");
    let (mut daemon, tracker, _) =
        filtered_daemon(&env, script, vec![original.clone()], Vec::new());

    support::run_until(
        &mut daemon,
        |_| {},
        |_| invocation_count(&env, "calls") == 1,
    );
    tracker.issues.lock().unwrap()[0].body = "edited requirement".into();
    daemon.tick().unwrap();
    std::fs::write(env.filter_file("gate-1"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |_| invocation_count(&env, "calls") == 2,
    );
    tracker.issues.lock().unwrap()[0].body = original.body.clone();
    daemon.tick().unwrap();
    assert_no_filter_events(&env, "filter-dropped");
    assert_unpublished(&env, &daemon, "ACME-131");

    std::fs::write(env.filter_file("gate-2"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-131"),
    );
    let inputs: Vec<serde_json::Value> = std::fs::read_to_string(env.filter_file("calls"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        inputs
            .iter()
            .map(|input| input["body"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            original.body.as_str(),
            "edited requirement",
            original.body.as_str()
        ]
    );
    assert_eq!(
        std::fs::read_to_string(env.state().join("sources/issues/ACME-131.md")).unwrap(),
        original.render()
    );
    assert_no_filter_events(&env, "filter-dropped");
}

#[test]
fn a_new_steady_state_candidate_stays_unpublished_until_its_first_verdict() {
    let env = Env::new();
    let script = &format!("{gate}\nexit 0\n", gate = wait_for_gate("gate"));
    let (mut daemon, _, _) = filtered_daemon(&env, script, vec![issue("ACME-131")], Vec::new());

    daemon.tick().unwrap();
    assert_unpublished(&env, &daemon, "ACME-131");
    for _ in 0..5 {
        daemon.tick().unwrap();
        assert_unpublished(&env, &daemon, "ACME-131");
    }
    std::fs::write(env.filter_file("gate"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| {
            daemon
                .open_issues()
                .iter()
                .any(|issue| issue.key == "ACME-131")
        },
    );
    assert!(env.state().join("sources/issues/ACME-131.md").exists());
    assert_no_filter_events(&env, "filter-dropped");
}

#[test]
fn a_closed_and_reopened_candidate_is_judged_again() {
    let env = Env::new();
    let script = "printf 'x\\n' >> .ovenspring/calls\nexit 0\n";
    let candidate = issue("ACME-131");
    let (mut daemon, tracker, _) =
        filtered_daemon(&env, script, vec![candidate.clone()], Vec::new());
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-131"),
    );

    tracker.issues.lock().unwrap().clear();
    daemon.tick().unwrap();
    assert_not_published(&env, &daemon, "ACME-131");
    tracker.issues.lock().unwrap().push(candidate);
    support::run_until(
        &mut daemon,
        |_| {},
        |daemon| has_open_issue(daemon, "ACME-131"),
    );

    assert_eq!(invocation_count(&env, "calls"), 2);
}

#[test]
fn a_restart_rechecks_a_dropped_candidate_before_publishing_it() {
    let env = Env::new();
    let script = format!(
        "printf 'x\\n' >> .ovenspring/calls\nif [ -f .ovenspring/restarted ]; then {}; fi\nprintf 'still rejected\\n'\nexit 2\n",
        wait_for_gate("gate")
    );
    let (mut first, tracker, channel) =
        filtered_daemon(&env, &script, vec![issue("ACME-131")], Vec::new());
    support::run_until(
        &mut first,
        |daemon| assert_not_published(&env, daemon, "ACME-131"),
        |_| filter_events(&env, "filter-dropped").len() == 1,
    );
    drop(first);

    std::fs::write(env.filter_file("restarted"), "").unwrap();
    let mut restarted = daemon(&env, services(tracker, channel, Vec::new()));
    restarted.tick().unwrap();
    assert!(support::wait_until(|| invocation_count(&env, "calls") == 2));
    for _ in 0..4 {
        restarted.tick().unwrap();
        assert_not_published(&env, &restarted, "ACME-131");
    }
    std::fs::write(env.filter_file("gate"), "go").unwrap();
    support::run_until(
        &mut restarted,
        |daemon| assert_not_published(&env, daemon, "ACME-131"),
        |_| filter_events(&env, "filter-dropped").len() == 2,
    );

    assert_eq!(invocation_count(&env, "calls"), 2);
}

fn process_exists(pid: &str) -> bool {
    pid.parse::<u32>().is_ok_and(ovenspring_daemon::app::alive)
}

#[test]
fn normal_daemon_stop_terminates_the_filter_process_group() {
    assert_filter_group_stops(|mut daemon| daemon.stop_launches());
}

#[test]
fn dropping_the_daemon_terminates_the_filter_process_group() {
    assert_filter_group_stops(drop);
}

/// Starts a gated filter that leaves a child running, ends the daemon with `end`, and asserts the
/// filter and its child are gone. Neither ends by itself: their gates never open.
fn assert_filter_group_stops(end: impl FnOnce(ovenspring_daemon::Daemon)) {
    let env = Env::new();
    let script = &format!(
        "echo $$ > .ovenspring/filter-pid\n({never}) &\nchild=$!\necho $child > .ovenspring/child-pid\ntouch .ovenspring/pids-ready\n{gate}\nwait $child\n",
        never = wait_for_gate("never"),
        gate = wait_for_gate("gate")
    );
    let (mut daemon, _, _) = filtered_daemon(&env, script, vec![issue("ACME-131")], Vec::new());

    daemon.tick().unwrap();
    let pids_ready = env.filter_file("pids-ready");
    assert!(support::wait_until(|| pids_ready.exists()));
    let filter_pid = std::fs::read_to_string(env.filter_file("filter-pid")).unwrap();
    let child_pid = std::fs::read_to_string(env.filter_file("child-pid")).unwrap();
    assert!(process_exists(filter_pid.trim()));
    assert!(process_exists(child_pid.trim()));

    end(daemon);

    let stopped = support::wait_until(|| {
        !process_exists(filter_pid.trim()) && !process_exists(child_pid.trim())
    });
    if !stopped {
        let process_group = format!("-{}", filter_pid.trim());
        let _ = std::process::Command::new("kill")
            .args(["-KILL", "--", process_group.as_str()])
            .status();
    }
    assert!(stopped, "the command process group stops with the daemon");
}

// GH-162: images in a tracker issue reach the agents.
// Governing design: docs/design/tracker-issue-images-design.md (Acceptance Criteria; Test Boundaries,
// Integration Verification Points; Verification Strategy, Output Comparison).
// Entry: the real `Daemon` driven by `tick()`, so `poll_tracker`, `intake_pass`, `start_image_run` and
// `take_image_run` run as composed in production, with the worker on its own thread.
// Substitutes: `RecordingTracker` only. The file system, the image worker thread, the PNG conversion
// and the filter command stay real.
// Owned elsewhere: naming, index parsing, the binding check and the conversion pixels in
// `crates/daemon/src/images.rs` unit tests; redirect authorization and byte bodies in the
// `crates/integrations/src/http.rs` test; GitHub/Linear parsing and requests in
// `crates/integrations/tests/tracker_contract.rs`; run end and I005 in `issue_cleanup_int.rs`.

const IMAGE_A: &str =
    "https://github.com/user-attachments/assets/0a0a0a0a-1111-4222-8333-944455556666";
const IMAGE_B: &str = "https://uploads.linear.app/acme/b/screenshot.png";
const IMAGE_C: &str = "https://uploads.linear.app/acme/c/sign-in";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot a real picture";

/// The first 16 hex characters of the SHA-256 of `bytes`.
fn h16(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .take(8)
        .fold(String::new(), |hex, byte| hex + &format!("{byte:02x}"))
}

fn with_images(mut issue: TrackerIssue, links: &[&str]) -> TrackerIssue {
    issue.images = links
        .iter()
        .map(|link| TrackerImage {
            link: (*link).into(),
            signed: None,
        })
        .collect();
    issue
}

fn image_folder(env: &Env, key: &str) -> std::path::PathBuf {
    env.state().join(format!("sources/issue-images/{key}"))
}

fn snapshot_of(env: &Env, key: &str) -> String {
    std::fs::read_to_string(env.state().join(format!("sources/issues/{key}.md"))).unwrap()
}

/// The index `issue`'s snapshot names: `index-<h16>.md` for its `render()`.
fn index_of(env: &Env, issue: &TrackerIssue) -> std::path::PathBuf {
    image_folder(env, &issue.key).join(format!("index-{}.md", h16(issue.render().as_bytes())))
}

/// The snapshot of an issue with images: `render()`, a blank line and the pointer line.
fn pointed_snapshot(env: &Env, issue: &TrackerIssue) -> String {
    format!(
        "{}\n\nThe images in this issue are listed as local files in {}.\n",
        issue.render(),
        index_of(env, issue).display()
    )
}

/// Where the image at `link` is stored for `key`, with `extension`.
fn stored(env: &Env, key: &str, link: &str, extension: &str) -> std::path::PathBuf {
    image_folder(env, key).join(format!("{}.{extension}", h16(link.as_bytes())))
}

/// What the index at `index` says for `link`: a path, `not downloaded`, or none without a line.
fn index_line(index: &Path, link: &str) -> Option<String> {
    std::fs::read_to_string(index)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(&format!("- {link}: ")).map(str::to_owned))
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn assert_only_snapshots(env: &Env) {
    let names = names_in(&env.state().join("sources/issues"));
    assert!(
        names
            .iter()
            .all(|name| Path::new(name).extension().is_some_and(|ext| ext == "md")),
        "sources/issues/ holds only snapshots: {names:?}"
    );
}

fn served_png(tracker: &RecordingTracker, link: &str) {
    tracker.answer_image(
        link,
        ImageAnswer::Served {
            content_type: "image/png".into(),
            bytes: PNG.to_vec(),
        },
    );
}

fn image_calls_for(tracker: &RecordingTracker, link: &str) -> usize {
    tracker
        .image_calls()
        .iter()
        .filter(|image| image.link == link)
        .count()
}

/// A daemon with no filter whose tracker lists `issues`.
fn image_daemon(
    env: &Env,
    issues: Vec<TrackerIssue>,
) -> (
    ovenspring_daemon::Daemon,
    Arc<RecordingTracker>,
    Arc<RecordingChannel>,
) {
    env.configure("");
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = issues;
    let channel = Arc::new(RecordingChannel::default());
    let daemon = daemon(env, services(tracker.clone(), channel.clone(), Vec::new()));
    (daemon, tracker, channel)
}

/// Ticks until the index `issue`'s snapshot names gives a file for `link`.
fn run_until_stored(
    daemon: &mut ovenspring_daemon::Daemon,
    env: &Env,
    issue: &TrackerIssue,
    link: &str,
) {
    let index = index_of(env, issue);
    support::run_until(
        daemon,
        |_| {},
        |_| index_line(&index, link).is_some_and(|line| line != "not downloaded"),
    );
}

/// The lead selects `key`: a proposal naming it waits for the owner's approval.
fn select(daemon: &mut ovenspring_daemon::Daemon, key: &str) {
    let proposal = set_proposing(daemon, None);
    complete_sprint_plan(daemon, &proposal, &plan(&[key]));
    assert_eq!(
        daemon.sprint().unwrap().unwrap().stage,
        SprintStage::AwaitingApproval
    );
}

/// Clears write permission on a folder until dropped, so a rename into it fails.
struct ReadOnly(std::path::PathBuf);

impl ReadOnly {
    fn new(dir: std::path::PathBuf) -> ReadOnly {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        ReadOnly(dir)
    }
}

impl Drop for ReadOnly {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

/// The content of every file in `dir`, by name.
fn contents(dir: &Path) -> Vec<(String, Vec<u8>)> {
    names_in(dir)
        .into_iter()
        .map(|name| {
            let content = std::fs::read(dir.join(&name)).unwrap();
            (name, content)
        })
        .collect()
}

#[test]
fn images_in_an_issue_are_stored_and_its_snapshot_names_the_index_that_lists_them() {
    let env = Env::new().with_spaced_state();
    assert!(env.state().to_str().unwrap().contains("state dir/"));
    let mut with = issue("ACME-1");
    with.body = format!(
        "See ![shot][upload] and [open original][upload].\n\n`![shot][upload]`\n\n```\n![shot][upload]\n```\n\n    ![shot][upload]\n\n[upload]: {IMAGE_A}"
    );
    with.comments = vec![
        TrackerComment {
            author: "Designer".into(),
            body: format!("The diagram: ![diagram]({IMAGE_B})"),
        },
        TrackerComment {
            author: "Reviewer".into(),
            body: format!("![login]({IMAGE_C})"),
        },
    ];
    let with = with_images(with, &[IMAGE_A, IMAGE_B, IMAGE_C]);
    let without = issue("ACME-2");
    let (mut daemon, tracker, _) = image_daemon(&env, vec![with.clone(), without.clone()]);
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><text x="2" y="30" font-size="30">Hi</text></svg>"#;
    served_png(&tracker, IMAGE_A);
    tracker.answer_image(
        IMAGE_B,
        ImageAnswer::Served {
            content_type: "image/svg+xml".into(),
            bytes: svg.to_vec(),
        },
    );
    tracker.answer_image(
        IMAGE_C,
        ImageAnswer::Served {
            content_type: "text/html; charset=utf-8".into(),
            bytes: b"<html>Sign in</html>".to_vec(),
        },
    );

    run_until_stored(&mut daemon, &env, &with, IMAGE_B);
    run_until_stored(&mut daemon, &env, &with, IMAGE_A);

    assert_eq!(snapshot_of(&env, "ACME-1"), pointed_snapshot(&env, &with));
    let index = std::fs::read_to_string(index_of(&env, &with)).unwrap();
    let lines: Vec<&str> = index
        .lines()
        .filter(|line| line.starts_with("- "))
        .collect();
    assert_eq!(
        lines,
        [
            format!(
                "- {IMAGE_A}: {}",
                stored(&env, "ACME-1", IMAGE_A, "png").display()
            ),
            format!(
                "- {IMAGE_B}: {}",
                stored(&env, "ACME-1", IMAGE_B, "png").display()
            ),
            format!("- {IMAGE_C}: not downloaded"),
        ]
    );
    assert_eq!(
        std::fs::read(stored(&env, "ACME-1", IMAGE_A, "png")).unwrap(),
        PNG
    );
    assert_eq!(
        std::fs::read(stored(&env, "ACME-1", IMAGE_B, "svg")).unwrap(),
        svg
    );
    let copy = std::fs::read(stored(&env, "ACME-1", IMAGE_B, "png")).unwrap();
    let decoded = image::load_from_memory_with_format(&copy, image::ImageFormat::Png)
        .expect("the SVG's copy decodes as a PNG");
    assert!(decoded.width() > 0 && decoded.height() > 0);
    assert_eq!(snapshot_of(&env, "ACME-2"), without.render());
    assert!(!image_folder(&env, "ACME-2").exists());
    assert_only_snapshots(&env);
}

/// Linux applies the converter's data limit to every allocation; elsewhere the drawing runs
/// unlimited in its own process.
#[cfg(target_os = "linux")]
#[test]
fn a_drawing_over_the_converters_memory_budget_ends_it_and_the_daemon_stores_the_next_image() {
    let env = Env::new();
    let with = with_images(issue("ACME-1"), &[IMAGE_B, IMAGE_A]);
    let (mut daemon, tracker, _) = image_daemon(&env, vec![with.clone()]);
    // Each group with opacity is drawn on a canvas-sized layer (16 MiB at 2048 × 2048) kept until
    // its children are drawn, so 80 nested groups need more than the 1 GiB budget at once.
    let depth = 80;
    let layers = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="2048" height="2048">{}<rect width="2048" height="2048" fill="red"/>{}</svg>"#,
        r#"<g opacity="0.99">"#.repeat(depth),
        "</g>".repeat(depth)
    );
    tracker.answer_image(
        IMAGE_B,
        ImageAnswer::Served {
            content_type: "image/svg+xml".into(),
            bytes: layers.into_bytes(),
        },
    );
    served_png(&tracker, IMAGE_A);

    run_until_stored(&mut daemon, &env, &with, IMAGE_A);

    assert!(
        image_calls_for(&tracker, IMAGE_B) >= 1,
        "B was requested first"
    );
    assert_eq!(
        index_line(&index_of(&env, &with), IMAGE_B).as_deref(),
        Some("not downloaded")
    );
    assert!(!stored(&env, "ACME-1", IMAGE_B, "svg").exists());
    assert_eq!(
        std::fs::read(stored(&env, "ACME-1", IMAGE_A, "png")).unwrap(),
        PNG
    );
}

/// The key and body of each filter input in `inputs`, one JSON input per line.
fn keys_and_bodies(inputs: &str) -> Vec<(String, String)> {
    inputs
        .lines()
        .map(|line| {
            let input: serde_json::Value = serde_json::from_str(line).unwrap();
            (
                input["key"].as_str().unwrap().to_owned(),
                input["body"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_filter_verdict_publishes_an_issue_with_an_image_as_today_and_a_later_pass_stores_the_image() {
    let env = Env::new();
    env.script_agents(&json!({"sprint-plan": [{"hang": true}]}));
    let script = &format!(
        "input=$(cat)\nprintf '%s\\n' \"$input\" >> .ovenspring/calls\ncase \"$input\" in *ACME-2*) {gate}; printf 'x\\n' > .ovenspring/judged-2; exit 2;; esac\nexit 0\n",
        gate = wait_for_gate("gate-2")
    );
    // Each read carries a new signed URL for the same link, as GitHub's does.
    let read = |n: usize| -> Vec<TrackerIssue> {
        ["ACME-1", "ACME-2"]
            .iter()
            .map(|key| {
                let mut listed = with_images(issue(key), &[IMAGE_A]);
                listed.body = format!("Body of {key}: ![shot]({IMAGE_A})");
                listed.images[0].signed = Some(format!(
                    "https://private-user-images.githubusercontent.com/1/a.png?jwt={key}-{n}"
                ));
                listed
            })
            .collect()
    };
    let (mut daemon, tracker, channel) = filtered_daemon(&env, script, read(0), Vec::new());
    let mut with_github = services(tracker.clone(), channel, Vec::new());
    // The proposal an opened issue starts launches in the base checkout, fetched with GitHub.
    with_github.github = Some(Arc::new(always_passing(&env, BranchRules::default())));
    daemon.replace_services(with_github);
    served_png(&tracker, IMAGE_A);
    let mut first = with_images(issue("ACME-1"), &[IMAGE_A]);
    first.body = format!("Body of ACME-1: ![shot]({IMAGE_A})");
    let no_image_for_acme_2 = |tracker: &RecordingTracker| {
        assert!(!image_folder(&env, "ACME-2").exists());
        assert!(tracker.image_calls().iter().all(|image| {
            !image
                .signed
                .as_deref()
                .unwrap_or_default()
                .contains("ACME-2")
        }));
    };
    let proposal = set_proposing(&daemon, None);
    let mut reads = 0;
    support::run_until(
        &mut daemon,
        |daemon| {
            reads += 1;
            *tracker.issues.lock().unwrap() = read(reads);
            assert_unpublished(&env, daemon, "ACME-1");
            no_image_for_acme_2(&tracker);
        },
        |_| invocation_count(&env, "calls") == 2,
    );
    assert!(
        tracker.image_calls().is_empty(),
        "nothing unpublished is downloaded"
    );

    complete_sprint_plan(&mut daemon, &proposal, &plan(&[]));

    assert_eq!(snapshot_of(&env, "ACME-1"), pointed_snapshot(&env, &first));
    assert_eq!(
        index_line(&index_of(&env, &first), IMAGE_A).as_deref(),
        Some("not downloaded")
    );
    assert!(has_open_issue(&daemon, "ACME-1"));
    let issue_opened = env
        .events()
        .iter()
        .filter(|event| event["event"] == "sprint-fact" && event["fact"] == "IssueOpened")
        .count();
    assert_eq!(issue_opened, 1);
    assert!(
        env.events()
            .iter()
            .any(|event| event["event"] == "tracker-issues" && event["open"] == json!(["ACME-1"])),
        "the published issue is announced as today"
    );
    run_until_stored(&mut daemon, &env, &first, IMAGE_A);
    std::fs::write(env.filter_file("gate-2"), "go").unwrap();
    assert!(support::wait_until(|| env.filter_file("judged-2").exists()));
    for _ in 0..5 {
        reads += 1;
        *tracker.issues.lock().unwrap() = read(reads);
        daemon.tick().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    daemon.stop_launches();

    let inputs = std::fs::read_to_string(env.filter_file("calls")).unwrap();
    let bodies = keys_and_bodies(&inputs);
    assert_eq!(
        bodies,
        ["ACME-1", "ACME-2"]
            .map(|key| (key.to_owned(), format!("Body of {key}: ![shot]({IMAGE_A})"))),
        "the filter ran once per issue on its tracker text, image included"
    );
    assert!(!inputs.contains("jwt"));
    no_image_for_acme_2(&tracker);
    assert_not_published(&env, &daemon, "ACME-2");
}

#[test]
fn a_failed_image_is_requested_once_after_each_successful_tracker_read_and_not_before() {
    let env = Env::new();
    env.configure("");
    let listed = with_images(issue("ACME-1"), &[IMAGE_A]);
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![listed.clone()];
    tracker.answer_image(IMAGE_A, ImageAnswer::Refused(500));
    let channel = Arc::new(RecordingChannel::default());
    let mut timing = support::QUICK;
    timing.tracker_poll = std::time::Duration::from_secs(60);
    let mut daemon = daemon_timed(
        &env,
        services(tracker.clone(), channel.clone(), Vec::new()),
        timing,
    );

    daemon.tick().unwrap();
    assert!(support::wait_until(
        || image_calls_for(&tracker, IMAGE_A) == 1
    ));
    for _ in 0..5 {
        daemon.tick().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(image_calls_for(&tracker, IMAGE_A), 1);
    assert!(
        !env.events()
            .iter()
            .any(|event| event["event"] == "tracker-error"
                || event["event"] == "service-unreachable")
    );

    tracker
        .unreachable
        .store(true, std::sync::atomic::Ordering::SeqCst);
    daemon.replace_services(services(tracker.clone(), channel.clone(), Vec::new()));
    for _ in 0..3 {
        daemon.tick().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        image_calls_for(&tracker, IMAGE_A),
        1,
        "a failed read retries nothing"
    );

    // The successful read comes from another tracker that serves the image, so the first
    // request stays refused however late it reads its answer.
    let later = Arc::new(RecordingTracker::default());
    *later.issues.lock().unwrap() = vec![listed.clone()];
    served_png(&later, IMAGE_A);
    daemon.replace_services(services(later.clone(), channel, Vec::new()));
    run_until_stored(&mut daemon, &env, &listed, IMAGE_A);
    for _ in 0..3 {
        daemon.tick().unwrap();
    }

    assert_eq!(image_calls_for(&tracker, IMAGE_A), 1);
    assert_eq!(image_calls_for(&later, IMAGE_A), 1);
    assert_eq!(
        std::fs::read(stored(&env, "ACME-1", IMAGE_A, "png")).unwrap(),
        PNG
    );
}

#[test]
fn a_failing_image_whose_request_spans_a_tracker_read_waits_behind_a_link_not_yet_requested() {
    let env = Env::new();
    let failing = with_images(issue("ACME-1"), &[IMAGE_A]);
    let waiting = with_images(issue("ACME-2"), &[IMAGE_B]);
    let (mut daemon, tracker, _) = image_daemon(&env, vec![failing, waiting.clone()]);
    tracker.answer_image(IMAGE_A, ImageAnswer::Refused(500));
    tracker.answer_image(IMAGE_B, ImageAnswer::Refused(500));
    tracker.hold_image(IMAGE_A);
    tracker.hold_image(IMAGE_B);
    daemon.tick().unwrap();
    assert!(support::wait_until(
        || image_calls_for(&tracker, IMAGE_A) == 1
    ));
    // Successful reads while A's request is held.
    for _ in 0..3 {
        daemon.tick().unwrap();
    }

    // No successful read from here on, so none comes after B's request.
    tracker
        .unreachable
        .store(true, std::sync::atomic::Ordering::SeqCst);

    tracker.release_image(IMAGE_A);
    support::run_until(
        &mut daemon,
        |_| {},
        |_| image_calls_for(&tracker, IMAGE_B) == 1,
    );
    assert_eq!(
        image_calls_for(&tracker, IMAGE_A),
        1,
        "B has its first turn before A's second"
    );

    // B's failure is taken in, A has the retry the reads during its request earned, and B
    // waits for a newer read.
    tracker.release_image(IMAGE_B);
    support::run_until(
        &mut daemon,
        |_| {},
        |_| image_calls_for(&tracker, IMAGE_A) == 2,
    );
    for _ in 0..5 {
        daemon.tick().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        image_calls_for(&tracker, IMAGE_B),
        1,
        "B is not requested again before a read that came after its request"
    );
    assert_eq!(image_calls_for(&tracker, IMAGE_A), 2);

    served_png(&tracker, IMAGE_B);
    tracker
        .unreachable
        .store(false, std::sync::atomic::Ordering::SeqCst);
    run_until_stored(&mut daemon, &env, &waiting, IMAGE_B);
    assert_eq!(image_calls_for(&tracker, IMAGE_B), 2);
}

#[test]
fn a_pending_image_request_holds_neither_the_pass_nor_another_issues_publication() {
    let env = Env::new();
    env.script_agents(&json!({"sprint-plan": [{"hang": true}]}));
    env.configure("");
    let first = with_images(issue("ACME-1"), &[IMAGE_A]);
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![first.clone()];
    served_png(&tracker, IMAGE_A);
    tracker.hold_image(IMAGE_A);
    let channel = Arc::new(RecordingChannel::default());
    let mut services = services(tracker.clone(), channel.clone(), Vec::new());
    // The sprint plan launches in the base checkout, which is fetched with the GitHub connection.
    services.github = Some(Arc::new(always_passing(&env, BranchRules::default())));
    let mut daemon = daemon(&env, services);
    daemon.tick().unwrap();
    assert!(support::wait_until(
        || image_calls_for(&tracker, IMAGE_A) == 1
    ));
    let proposal = set_proposing(&daemon, None);
    tracker.issues.lock().unwrap().push(issue("ACME-2"));

    let started = std::time::Instant::now();
    complete_sprint_plan(&mut daemon, &proposal, &plan(&[]));
    let took = started.elapsed();

    assert!(
        took < std::time::Duration::from_secs(5),
        "the pass took {took:?}"
    );
    assert!(
        !daemon.store().active_items().unwrap().contains(&proposal),
        "the finished sprint-plan item is taken in"
    );
    assert_eq!(
        sprint_plan_filed(&env),
        1,
        "ACME-2's opening proposes again"
    );
    assert_eq!(snapshot_of(&env, "ACME-2"), issue("ACME-2").render());
    assert!(has_open_issue(&daemon, "ACME-2"));
    assert_eq!(
        index_line(&index_of(&env, &first), IMAGE_A).as_deref(),
        Some("not downloaded")
    );
    // The owner's message is taken in while the request is still held.
    channel.push_event(ChannelEvent::Command {
        name: "pause".into(),
        args: String::new(),
        user: "U0123456789".into(),
        at: Some(ovenspring_integrations::channel::MessageRef {
            channel: "C0123456789".into(),
            ts: "1.0".into(),
            permalink: None,
            place: ovenspring_integrations::channel::Place::Channel("C0123456789".into()),
        }),
    });
    let started = std::time::Instant::now();
    daemon.tick().unwrap();
    let took = started.elapsed();
    assert!(
        took < std::time::Duration::from_secs(5),
        "the pass took {took:?}"
    );
    assert!(
        daemon.halt_file().exists(),
        "the owner's !pause is taken in"
    );
    assert_eq!(
        image_calls_for(&tracker, IMAGE_A),
        1,
        "still the one held request"
    );
    std::fs::remove_file(daemon.halt_file()).unwrap();
    tracker.release_image(IMAGE_A);
    run_until_stored(&mut daemon, &env, &first, IMAGE_A);
    daemon.stop_launches();
    assert_eq!(
        std::fs::read(stored(&env, "ACME-1", IMAGE_A, "png")).unwrap(),
        PNG
    );
}

#[test]
fn a_selected_issue_held_after_its_image_failed_still_gets_the_image_and_keeps_its_snapshot() {
    for image_removed in [false, true] {
        let env = Env::new();
        let mut first = with_images(issue("ACME-1"), &[IMAGE_A]);
        first.images[0].signed =
            Some("https://private-user-images.githubusercontent.com/1/a.png?jwt=first".into());
        env.configure("");
        let tracker = Arc::new(RecordingTracker::default());
        *tracker.issues.lock().unwrap() = vec![first.clone()];
        // The tracker is read once at the start and again only when the test asks, so no request
        // carrying the first read's URL is made after the read in which the issue is held.
        let mut timing = support::QUICK;
        timing.tracker_poll = std::time::Duration::from_secs(60);
        let channel = Arc::new(RecordingChannel::default());
        let mut daemon = daemon_timed(
            &env,
            services(tracker.clone(), channel.clone(), Vec::new()),
            timing,
        );
        tracker.answer_image(IMAGE_A, ImageAnswer::Refused(500));
        daemon.tick().unwrap();
        assert!(support::wait_until(
            || image_calls_for(&tracker, IMAGE_A) == 1
        ));
        daemon.tick().unwrap();
        let snapshot = snapshot_of(&env, "ACME-1");
        let index_before = std::fs::read_to_string(index_of(&env, &first)).unwrap();
        select(&mut daemon, "ACME-1");
        // The later read comes from another tracker that serves the image, so the first request
        // stays refused however late it reads its answer.
        let later = Arc::new(RecordingTracker::default());
        {
            let mut issue = first.clone();
            issue.held = true;
            if image_removed {
                issue.images.clear();
                issue.body = "The image is gone.".into();
            }
            *later.issues.lock().unwrap() = vec![issue];
        }
        served_png(&later, IMAGE_A);
        daemon.replace_services(services(later.clone(), channel, Vec::new()));

        run_until_stored(&mut daemon, &env, &first, IMAGE_A);

        assert_eq!(image_calls_for(&tracker, IMAGE_A), 1);
        assert_eq!(image_calls_for(&later, IMAGE_A), 1);
        assert_eq!(
            snapshot_of(&env, "ACME-1"),
            snapshot,
            "removed: {image_removed}"
        );
        let last = later.image_calls().last().cloned().unwrap();
        assert_eq!(last.link, IMAGE_A);
        assert_eq!(last.signed, None, "removed: {image_removed}");
        let expected = index_before.replace(
            &format!("- {IMAGE_A}: not downloaded"),
            &format!(
                "- {IMAGE_A}: {}",
                stored(&env, "ACME-1", IMAGE_A, "png").display()
            ),
        );
        assert_eq!(
            std::fs::read_to_string(index_of(&env, &first)).unwrap(),
            expected
        );
        assert_eq!(
            std::fs::read(stored(&env, "ACME-1", IMAGE_A, "png")).unwrap(),
            PNG
        );
    }
}

#[test]
fn an_image_result_whose_link_left_the_current_snapshot_writes_nothing() {
    // Case 1: the text changes so only B remains; C, listed behind the held request for A, is
    // removed before that request ends, so it is never requested.
    let env = Env::new();
    let all = with_images(issue("ACME-1"), &[IMAGE_A, IMAGE_C, IMAGE_B]);
    let (mut daemon, tracker, _) = image_daemon(&env, vec![all]);
    served_png(&tracker, IMAGE_A);
    served_png(&tracker, IMAGE_B);
    tracker.hold_image(IMAGE_A);
    daemon.tick().unwrap();
    assert!(support::wait_until(
        || image_calls_for(&tracker, IMAGE_A) == 1
    ));
    let mut only_b = with_images(issue("ACME-1"), &[IMAGE_B]);
    only_b.body = "Only B now".into();
    *tracker.issues.lock().unwrap() = vec![only_b.clone()];
    daemon.tick().unwrap();
    assert_eq!(snapshot_of(&env, "ACME-1"), pointed_snapshot(&env, &only_b));
    tracker.release_image(IMAGE_A);
    run_until_stored(&mut daemon, &env, &only_b, IMAGE_B);
    assert!(!stored(&env, "ACME-1", IMAGE_A, "png").exists());
    assert_eq!(index_line(&index_of(&env, &only_b), IMAGE_A), None);
    assert_eq!(image_calls_for(&tracker, IMAGE_C), 0);

    // Case 2: the filter drops the issue while A is held. ACME-2's image B is requested only
    // once the run holding A has been taken in, so B stored shows that result was handled.
    let env = Env::new();
    let script =
        "input=$(cat)\ncase \"$input\" in *drop-me*) printf 'dropped\\n'; exit 2;; esac\nexit 0\n";
    let listed = with_images(issue("ACME-1"), &[IMAGE_A]);
    let other = with_images(issue("ACME-2"), &[IMAGE_B]);
    let (mut daemon, tracker, _) =
        filtered_daemon(&env, script, vec![listed, other.clone()], Vec::new());
    served_png(&tracker, IMAGE_A);
    served_png(&tracker, IMAGE_B);
    tracker.hold_image(IMAGE_A);
    support::run_until(
        &mut daemon,
        |_| {},
        |_| {
            image_calls_for(&tracker, IMAGE_A) == 1
                && env.state().join("sources/issues/ACME-2.md").exists()
        },
    );
    tracker.issues.lock().unwrap()[0].body = "drop-me".into();
    support::run_until(
        &mut daemon,
        |_| {},
        |_| issue_filter_events(&env, "filter-dropped", "ACME-1").len() == 1,
    );
    assert!(!image_folder(&env, "ACME-1").exists());
    // While Proposing, no pass removes the dropped issue's files again, so a write the result
    // made would stay.
    set_proposing(&daemon, None);
    tracker.release_image(IMAGE_A);
    support::run_until(
        &mut daemon,
        |_| assert!(!image_folder(&env, "ACME-1").exists()),
        |_| {
            index_line(&index_of(&env, &other), IMAGE_B)
                .is_some_and(|line| line != "not downloaded")
        },
    );
    assert_eq!(image_calls_for(&tracker, IMAGE_A), 1);
    assert!(!env.state().join("sources/issues/ACME-1.md").exists());
}

#[test]
fn a_failed_snapshot_write_after_the_new_index_never_lets_that_index_act_once_selected() {
    let env = Env::new();
    let with_a = with_images(issue("ACME-1"), &[IMAGE_A]);
    let (mut daemon, tracker, _) = image_daemon(&env, vec![with_a.clone()]);
    tracker.answer_image(IMAGE_A, ImageAnswer::Refused(500));
    daemon.tick().unwrap();
    assert!(support::wait_until(
        || image_calls_for(&tracker, IMAGE_A) == 1
    ));
    let snapshot = snapshot_of(&env, "ACME-1");
    let mut with_b = with_images(issue("ACME-1"), &[IMAGE_B]);
    with_b.body = "Now with B".into();
    *tracker.issues.lock().unwrap() = vec![with_b.clone()];
    let index_b = {
        let _read_only = ReadOnly::new(env.state().join("sources/issues"));
        let _ = daemon.tick();
        assert_eq!(snapshot_of(&env, "ACME-1"), snapshot);
        assert_only_snapshots(&env);
        std::fs::read_to_string(index_of(&env, &with_b)).unwrap()
    };
    assert_eq!(
        index_line(&index_of(&env, &with_b), IMAGE_B).as_deref(),
        Some("not downloaded")
    );
    select(&mut daemon, "ACME-1");
    served_png(&tracker, IMAGE_A);
    served_png(&tracker, IMAGE_B);

    run_until_stored(&mut daemon, &env, &with_a, IMAGE_A);
    for _ in 0..3 {
        daemon.tick().unwrap();
    }

    assert_eq!(image_calls_for(&tracker, IMAGE_B), 0);
    assert_eq!(snapshot_of(&env, "ACME-1"), snapshot);
    assert_eq!(snapshot, pointed_snapshot(&env, &with_a));
    assert_eq!(
        std::fs::read_to_string(index_of(&env, &with_b)).unwrap(),
        index_b
    );
}

#[test]
fn a_selected_snapshot_whose_text_copies_a_pointer_line_requests_no_image() {
    let env = Env::new();
    let mut forged = issue("ACME-1");
    forged.body = format!(
        "Body\n\nThe images in this issue are listed as local files in {}.\n\n- {IMAGE_A}: not downloaded",
        image_folder(&env, "ACME-1")
            .join(format!("index-{}.md", "0".repeat(16)))
            .display()
    );
    let (mut daemon, tracker, _) = image_daemon(&env, vec![forged.clone()]);
    daemon.tick().unwrap();
    select(&mut daemon, "ACME-1");
    let snapshot = snapshot_of(&env, "ACME-1");
    assert_eq!(snapshot, forged.render(), "the old form: render() alone");
    // A later read lists the image, as a tracker would for the same text.
    *tracker.issues.lock().unwrap() = vec![with_images(forged, &[IMAGE_A])];
    served_png(&tracker, IMAGE_A);

    for _ in 0..5 {
        daemon.tick().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    assert_eq!(tracker.image_calls(), Vec::new());
    assert_eq!(snapshot_of(&env, "ACME-1"), snapshot);
}

#[test]
fn a_failed_image_free_write_moves_nothing_and_the_selected_index_still_receives_its_image() {
    let env = Env::new();
    let with_images_listed = with_images(issue("ACME-1"), &[IMAGE_B, IMAGE_A]);
    let (mut daemon, tracker, _) = image_daemon(&env, vec![with_images_listed.clone()]);
    served_png(&tracker, IMAGE_B);
    tracker.answer_image(IMAGE_A, ImageAnswer::Refused(500));
    run_until_stored(&mut daemon, &env, &with_images_listed, IMAGE_B);
    let snapshot = snapshot_of(&env, "ACME-1");
    let folder = contents(&image_folder(&env, "ACME-1"));
    let mut image_free = issue("ACME-1");
    image_free.body = "Both images removed".into();
    *tracker.issues.lock().unwrap() = vec![image_free];
    {
        let _read_only = ReadOnly::new(env.state().join("sources/issues"));
        let _ = daemon.tick();
        assert_eq!(snapshot_of(&env, "ACME-1"), snapshot);
        assert_eq!(contents(&image_folder(&env, "ACME-1")), folder);
        assert_only_snapshots(&env);
    }
    select(&mut daemon, "ACME-1");
    let calls_before = tracker.image_calls().len();
    served_png(&tracker, IMAGE_A);

    run_until_stored(&mut daemon, &env, &with_images_listed, IMAGE_A);

    assert!(
        tracker.image_calls()[calls_before..]
            .iter()
            .all(|image| image.link == IMAGE_A)
    );
    assert_eq!(snapshot_of(&env, "ACME-1"), snapshot);
    assert_eq!(
        std::fs::read(stored(&env, "ACME-1", IMAGE_A, "png")).unwrap(),
        PNG
    );
}

#[test]
fn an_image_free_rewrite_moves_the_image_folder_aside_after_the_snapshot_is_written() {
    let env = Env::new();
    let listed = with_images(issue("ACME-1"), &[IMAGE_A]);
    let (mut daemon, tracker, _) = image_daemon(&env, vec![listed.clone()]);
    served_png(&tracker, IMAGE_A);
    run_until_stored(&mut daemon, &env, &listed, IMAGE_A);
    let mut image_free = issue("ACME-1");
    image_free.body = "No image any more".into();
    *tracker.issues.lock().unwrap() = vec![image_free.clone()];

    daemon.tick().unwrap();

    assert_eq!(snapshot_of(&env, "ACME-1"), image_free.render());
    assert!(!image_folder(&env, "ACME-1").exists());
}

#[test]
fn a_failed_snapshot_write_keeps_the_previous_pair_and_the_next_write_prunes_what_is_unnamed() {
    let env = Env::new();
    let with_a = with_images(issue("ACME-1"), &[IMAGE_A]);
    let (mut daemon, tracker, _) = image_daemon(&env, vec![with_a.clone()]);
    served_png(&tracker, IMAGE_A);
    run_until_stored(&mut daemon, &env, &with_a, IMAGE_A);
    let folder = image_folder(&env, "ACME-1");
    std::fs::write(folder.join("x.part"), "partial").unwrap();
    let snapshot = snapshot_of(&env, "ACME-1");
    let held = contents(&folder);
    let mut with_both = with_images(issue("ACME-1"), &[IMAGE_A, IMAGE_B]);
    with_both.body = "Now with B too".into();
    *tracker.issues.lock().unwrap() = vec![with_both.clone()];
    tracker.answer_image(IMAGE_B, ImageAnswer::Refused(500));
    {
        let _read_only = ReadOnly::new(env.state().join("sources/issues"));
        let _ = daemon.tick();
        assert_eq!(snapshot_of(&env, "ACME-1"), snapshot);
        let now = contents(&folder);
        assert!(held.iter().all(|file| now.contains(file)), "{now:?}");
        assert_only_snapshots(&env);
    }

    daemon.tick().unwrap();

    assert_eq!(
        snapshot_of(&env, "ACME-1"),
        pointed_snapshot(&env, &with_both)
    );
    let index_name = index_of(&env, &with_both)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut expected = vec![format!("{}.png", h16(IMAGE_A.as_bytes())), index_name];
    expected.sort();
    assert_eq!(names_in(&folder), expected);
    assert_eq!(
        index_line(&index_of(&env, &with_both), IMAGE_A),
        Some(stored(&env, "ACME-1", IMAGE_A, "png").display().to_string())
    );
}

#[test]
fn a_drop_during_proposing_keeps_the_snapshot_and_images_until_proposing_ends() {
    let env = Env::new();
    // ACME-2 is judged only once ACME-1's verdict has been taken in: one judgment runs at a time.
    let script = &format!(
        "input=$(cat)\nprintf 'x\\n' >> .ovenspring/calls\ncase \"$input\" in *drop-me*) {gate}; printf 'dropped\\n'; exit 2;; *ACME-2*) printf 'dropped\\n'; exit 2;; esac\nexit 0\n",
        gate = wait_for_gate("gate")
    );
    let listed = with_images(issue("ACME-1"), &[IMAGE_A]);
    let (mut daemon, tracker, _) = filtered_daemon(&env, script, vec![listed.clone()], Vec::new());
    served_png(&tracker, IMAGE_A);
    run_until_stored(&mut daemon, &env, &listed, IMAGE_A);
    tracker.issues.lock().unwrap()[0].body = "drop-me".into();
    support::run_until(
        &mut daemon,
        |_| {},
        |_| invocation_count(&env, "calls") == 2,
    );
    let proposal = set_proposing(&daemon, None);
    tracker.issues.lock().unwrap().push(issue("ACME-2"));
    std::fs::write(env.filter_file("gate"), "go").unwrap();
    support::run_until(
        &mut daemon,
        |_| {},
        |_| invocation_count(&env, "calls") == 3,
    );
    assert!(env.state().join("sources/issues/ACME-1.md").exists());
    assert!(image_folder(&env, "ACME-1").exists());
    assert!(stored(&env, "ACME-1", IMAGE_A, "png").exists());

    complete_sprint_plan(&mut daemon, &proposal, &plan(&[]));

    assert!(!env.state().join("sources/issues/ACME-1.md").exists());
    assert!(!image_folder(&env, "ACME-1").exists());
}

#[test]
fn an_issue_closed_outside_a_run_takes_its_images_and_a_folder_left_without_a_snapshot_goes_too() {
    let env = Env::new();
    let listed = with_images(issue("ACME-1"), &[IMAGE_A]);
    let (mut daemon, tracker, _) = image_daemon(&env, vec![listed.clone()]);
    served_png(&tracker, IMAGE_A);
    run_until_stored(&mut daemon, &env, &listed, IMAGE_A);
    let orphan = image_folder(&env, "ACME-9");
    std::fs::create_dir_all(&orphan).unwrap();
    std::fs::write(orphan.join("0000000000000000.png"), PNG).unwrap();
    tracker.issues.lock().unwrap().clear();

    daemon.tick().unwrap();

    assert!(!env.state().join("sources/issues/ACME-1.md").exists());
    assert!(!image_folder(&env, "ACME-1").exists());
    assert!(!orphan.exists());
}
