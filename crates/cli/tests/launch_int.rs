//! @lane: integration
//! Area: agent launching (configuration -> launcher -> agent child process -> `ovenspring item set`
//! -> store).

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

use ovenspring_core::step::Step;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use std::sync::Arc;

use ovenspring_core::flow::Stage;
use ovenspring_core::item::Status;
use ovenspring_integrations::github::CheckState;
use ovenspring_server::Context;
use ovenspring_server::setup::{GitHubConnection, SetupChecks, SlackSetup, TrackerSetup};
use ovenspring_store::Store;
use serde_json::json;
use support::fake_github::FakeGitHub;
use support::http::request;
use support::recording::RecordingChannel;
use support::recording::RecordingTracker;
use support::scripts::{requirements, requiring_test};
use support::{Env, Running, git, run_until, wait_until};

// AC: "Each launch shall run on the role's configured CLI, model and effort with the same rules,
//     role and step files (AC-007, AC-051)"; "Each launch shall run in its role's permission mode,
//     `auto` unless the owner set `bypass` (AC-058)" — docs/design/factory-core-design.md
//     § Acceptance Criteria > Issue, Launching and guard.
//     PRD AC-054 (part): "people's own sessions in the same repository are unaffected."
// Behavior: an `implement` item for ACME-123 is on the board with `roles.executor.cli` set to the
//     case's CLI -> the daemon launches that CLI (fake agent) in the issue worktree with the prompt
//     on stdin -> the fake agent commits, writes its output and runs `ovenspring item set <item>
//     status=done` -> the item is `done` with a valid output and the launch is logged.
// Cases (reported distinctly): claude, codex, opencode, agy (agy's own checks: `check_agy_launch`).
// @lane: integration
// @dependency: daemon, launcher, backend adapters, prompt assembly, store, built `ovenspring` executable, fake agent
#[test]
fn implement_item_runs_on_each_configured_cli_and_reaches_done_through_item_set() {
    let mut prompts = Vec::new();
    for cli in ["claude", "codex", "opencode", "agy"] {
        prompts.push(run_implement_item_on(cli));
    }
    assert!(
        prompts.windows(2).all(|w| w[0] == w[1]),
        "rules, role and step text differ between CLIs"
    );
}

// AC: PRD AC-044, AC-045: the owner sees each launch's cost, and an issue's.
// Behavior: an `implement` item runs on Codex with no model set -> Codex records the model it ran
//     in its session and reports tokens with cached input inside its input -> the launch is
//     recorded with that model and its cost at that model's price.
// @lane: integration
// @dependency: daemon, launcher, backend adapters, price table, store, fake agent
#[test]
fn a_codex_run_is_priced_by_the_model_its_session_records() {
    let env = Env::new();
    env.install_fake_agents();
    env.configure("[roles.executor]\ncli = \"codex\"\n");
    let store = Store::open(env.state()).unwrap();
    file_implement_item(&store, "20261121-120400-implement-ACME-123");

    run_daemon_until_the_launch_ends(&env, "codex");

    let end: serde_json::Value = std::fs::read_to_string(env.state().join("launches.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .find(|l| l["ended"] == true)
        .unwrap();
    assert_eq!(end["model"], "gpt-6.2-sol", "{end}");
    // gpt-6.2-sol: 600,000 uncached input x 2.00 + 400,000 cached x 0.10 + 100,000 output x 10.00
    // per million.
    let cost = end["cost_usd"].as_f64().unwrap();
    assert!((cost - 2.24).abs() < 1e-9, "{end}");
}

/// Runs one `implement` item for ACME-123 on `cli` through the daemon, checks the case's
/// verification items, and returns the prompt up to the working agreements (rules, role, step).
fn run_implement_item_on(cli: &str) -> String {
    let env = Env::new();
    env.install_fake_agents();
    env.configure(&format!(
        "[roles.executor]\ncli = \"{cli}\"\nmodel = \"model-a\"\neffort = \"high\"\n"
    ));

    let store = Store::open(env.state()).unwrap();
    let name = "20261121-120400-implement-ACME-123";
    let path = file_implement_item(&store, name);
    run_daemon_until_the_launch_ends(&env, cli);

    let prompt = check_launch_record(&env, cli, name);
    check_item_done_and_logged(&env, &store, &path, cli);
    check_repository_untouched(&env, cli);
    if cli == "agy" {
        check_agy_launch(&env, name);
    }
    prompt
}

fn file_implement_item(store: &Store, name: &str) -> PathBuf {
    let item = support::item(store, name, Step::Implement, Some("ACME-123"));
    store.file_item(name, &item).unwrap()
}

fn run_daemon_until_the_launch_ends(env: &Env, cli: &str) {
    run_daemon_until_launches_end(env, cli, 1);
}

/// Runs the daemon until `launches` launches have ended.
fn run_daemon_until_launches_end(env: &Env, cli: &str, launches: usize) {
    let log = env.dir.path().join("daemon.log");
    let daemon = Running(
        env.ovenspring(&["daemon"])
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let ended = || {
        std::fs::read_to_string(env.state().join("launches.jsonl"))
            .unwrap_or_default()
            .matches("\"ended\":true")
            .count()
            >= launches
    };
    assert!(
        wait_until(60, ended),
        "{cli}: the launch did not end; daemon log:\n{}\nstate: {}\nstates: {:?}",
        std::fs::read_to_string(&log).unwrap_or_default(),
        env.state().display(),
        std::fs::read_dir(env.state_base().join("ovenspring/repos"))
            .map(|d| d.map(|e| e.unwrap().path()).collect::<Vec<_>>())
    );
    drop(daemon);
}

/// Checks the fake agent's record of the launch and returns the prompt up to the working
/// agreements.
fn check_launch_record(env: &Env, cli: &str, name: &str) -> String {
    let records = env.records();
    assert_eq!(records.len(), 1, "{cli}: one launch");
    let record = &records[0];
    let argv: Vec<String> = record["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_string())
        .collect();
    let joined = argv.join(" ");
    assert!(
        joined.contains("model-a") && joined.contains("high"),
        "{cli}: {joined}"
    );
    let isolated = env.isolated();
    assert!(
        !joined.contains(isolated.to_str().unwrap()),
        "{cli}: {joined}"
    );
    if cli == "opencode" {
        // OpenCode has no hook: its permissions deny a command that names the isolated directory.
        let config: serde_json::Value =
            serde_json::from_str(record["env"]["OPENCODE_CONFIG_CONTENT"].as_str().unwrap())
                .unwrap();
        let named = format!("*{}*", isolated.display());
        let denied = config["permission"]["bash"][&named] == "deny"
            || config["permissions"].as_array().is_some_and(|rules| {
                rules.iter().any(|r| {
                    r["action"] == "shell"
                        && r["resource"] == named.as_str()
                        && r["effect"] == "deny"
                })
            });
        assert!(denied, "{config}");
    } else {
        let rules: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(env.state().join(format!("launches/{name}.1/guard.json")))
                .unwrap(),
        )
        .unwrap();
        let protected: Vec<&str> = rules["protected"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        // The daemon runs with the test's home, so the credentials file is named by its key.
        let credentials = format!(
            "/ovenspring/credentials/{}.toml",
            ovenspring_store::repo_key(&env.repo)
        );
        assert!(
            protected.len() == 2
                && protected[0] == isolated.to_str().unwrap()
                && protected[1].ends_with(&credentials),
            "{cli}: {protected:?}"
        );
    }
    let worktree = env.state().join("worktrees/ACME-123");
    assert_eq!(
        record["cwd"].as_str().unwrap(),
        worktree.to_str().unwrap(),
        "{cli}"
    );
    assert_eq!(record["env"]["OVENSPRING_LAUNCH"], name, "{cli}");

    let prompt = record["prompt"].as_str().unwrap();
    prompt
        .split("# Working agreements")
        .next()
        .unwrap()
        .to_string()
}

fn check_item_done_and_logged(env: &Env, store: &Store, path: &Path, cli: &str) {
    let name = ovenspring_store::item_name(path);
    let done = store.read_item(path).unwrap();
    assert_eq!(done.front.status, Status::Done, "{cli}");
    let output: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(store.output_path(&name)).unwrap()).unwrap();
    assert_eq!(output["status"], "completed");
    let lines: Vec<serde_json::Value> = std::fs::read_to_string(env.state().join("launches.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "{cli}: one start and one end line");
    assert_eq!(
        (
            lines[0]["cli"].as_str(),
            lines[0]["model"].as_str(),
            lines[0]["effort"].as_str()
        ),
        (Some(cli), Some("model-a"), Some("high"))
    );
    assert_eq!(lines[1]["failure"], serde_json::Value::Null, "{cli}");
}

fn check_repository_untouched(env: &Env, cli: &str) {
    assert_eq!(
        git(
            &env.repo,
            &["status", "--porcelain", "--untracked-files=all"]
        ),
        "",
        "{cli}: main checkout changed"
    );
    for dir in [".claude", ".codex", ".agents"] {
        assert!(
            !env.repo.join(dir).exists(),
            "{cli}: {dir} created in the main checkout"
        );
    }
    // The worktree holds the factory's skills where each CLI loads them, and nothing a CLI wrote
    // of its own; git sees none of it.
    let worktree = env.state().join("worktrees/ACME-123");
    for root in [".agents/skills", ".claude/skills"] {
        assert!(
            worktree
                .join(root)
                .join("ovenspring-coding-principles/SKILL.md")
                .is_file(),
            "{cli}: no factory skills under {root}"
        );
    }
    let claude: Vec<String> = std::fs::read_dir(worktree.join(".claude"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(claude, ["skills"], "{cli}");
    assert!(
        !worktree.join(".codex").exists(),
        "{cli}: .codex created in the worktree"
    );
    let status = git(
        &worktree,
        &["status", "--porcelain", "--untracked-files=all"],
    );
    assert_eq!(
        status, "?? CHANGES.md",
        "{cli}: the worktree holds only the agent's change and what git ignores"
    );
}

// AC: "When the owner saves a role's settings, the system shall write `.ovenspring/config.toml` and
//     the next launch of that role shall use them (AC-007 to AC-009)" —
//     docs/design/owner-interface-design.md § Acceptance Criteria > Dashboard.
//     "Each launch's prompt shall end with the role's additional instructions when set (AC-009)";
//     "Each launch shall have the factory's skills and the role's selected repository skills
//     available as skills through its CLI, and no other repository skill (AC-008)" —
//     docs/design/factory-core-design.md § Launching and guard.
// Behavior: while the daemon runs, `PUT /api/v1/settings/roles` saves the lead as cli `codex`,
//     model `model-b`, effort `high`, skills `["payments-domain"]`, append `Prefer small pull
//     requests.`, and `PUT /api/v1/settings/agents` sets permissions `bypass` ->
//     `.ovenspring/config.toml` is rewritten -> the next lead item launches on the `codex` shim with
//     those values.
// @lane: integration
// @dependency: dashboard server, configuration, daemon, launcher, prompt assembly, store, fake agent
#[test]
fn saved_role_settings_apply_from_that_roles_next_launch() {
    let env = env_with_skills(&["payments-domain", "migrations"]);
    env.configure("[roles.executor]\ncli = \"claude\"\nmodel = \"model-a\"\neffort = \"low\"\n");
    let mut daemon = in_process_daemon(&env);
    daemon.tick().unwrap();
    let server = settings_server(&env);
    let put = |section: &str, body: &serde_json::Value| {
        request(
            server.addr,
            &format!("PUT /api/v1/settings/{section}"),
            Some(body),
        )
    };
    let lead = json!({"role": "lead", "cli": "codex", "model": "model-b", "effort": "high",
                      "skills": ["payments-domain"], "append": "Prefer small pull requests."});
    let config_file = env.repo.join(".ovenspring/config.toml");
    let before = std::fs::read_to_string(&config_file).unwrap();
    let mut absent = lead.clone();
    absent["skills"] = json!(["absent-skill"]);

    let refused = put("roles", &absent);
    assert_eq!(refused.status, 400, "{}", refused.body);
    assert!(
        refused.json()["errors"]["roles.lead.skills"].is_string(),
        "{}",
        refused.body
    );
    assert_eq!(std::fs::read_to_string(&config_file).unwrap(), before);

    assert_eq!(put("roles", &lead).status, 200);
    let agents = put("agents", &json!({"permissions": "bypass", "mcp": []}));
    assert_eq!(agents.status, 200, "{}", agents.body);
    env.tracker_issue("ACME-124", "Order history", "Customers see past orders.");
    file(daemon.store(), Step::Requirements, "ACME-124");
    file(daemon.store(), Step::Implement, "ACME-123");
    support::run_until(&mut daemon, 60, |_| {}, |_| env.records().len() >= 2);

    let saved = std::fs::read_to_string(&config_file).unwrap();
    assert!(
        saved.contains("model-b") && saved.contains("Prefer small pull requests."),
        "{saved}"
    );
    let records = env.records();
    let launched = |cli: &str| {
        records
            .iter()
            .find(|r| r["cli"] == cli)
            .unwrap_or_else(|| panic!("no {cli} launch in {records:?}"))
    };
    check_lead_launch(launched("codex"));
    let executor = launched("claude")["argv"].to_string();
    assert!(
        executor.contains("model-a") && executor.contains("low"),
        "{executor}"
    );
}

// AC: "When the owner saves a role with Antigravity CLI, the system shall store `cli = "agy"` for
//     that role, and the role's next launch shall run `agy` (AC-007, AC-051)"; "When the owner
//     opens a role's skill choices with Antigravity CLI selected, the system shall list the
//     repository's skills in `.agents/skills` (AC-008)" — docs/design/antigravity-cli-design.md
//     § Acceptance Criteria > Selecting agy.
// Behavior: the lead is configured on Codex -> `PUT /api/v1/settings/roles` with cli `agy` and a
//     skill only in `.claude/skills` is refused under `roles.lead.skills`; with `payments-domain`
//     from `.agents/skills` it is saved -> the next lead launch runs `agy`, its launch directory's
//     `skills.json` excludes the unselected `migrations` and keeps `payments-domain`.
// @lane: integration
// @dependency: dashboard server, configuration, daemon, launcher, agy adapter, store, fake agent as `agy`
#[test]
fn a_role_saved_on_agy_runs_its_next_launch_on_agy_with_skills_from_agents_skills() {
    let env = env_with_skills(&["payments-domain", "migrations"]);
    let claude_only = env.repo.join(".claude/skills/claude-only");
    std::fs::create_dir_all(&claude_only).unwrap();
    std::fs::write(
        claude_only.join("SKILL.md"),
        "---\nname: claude-only\n---\n",
    )
    .unwrap();
    write_repository_agy_config(&env);
    env.configure("[roles.lead]\ncli = \"codex\"\n");
    let mut daemon = in_process_daemon(&env);
    daemon.tick().unwrap();
    let server = settings_server(&env);
    check_agy_skill_choices(&server);
    let save = |skills: serde_json::Value| {
        request(
            server.addr,
            "PUT /api/v1/settings/roles",
            Some(
                &json!({"role": "lead", "cli": "agy", "model": "model-g", "effort": "high",
                         "skills": skills, "append": ""}),
            ),
        )
    };

    let refused = save(json!(["claude-only"]));
    assert_eq!(refused.status, 400, "{}", refused.body);
    assert!(
        refused.json()["errors"]["roles.lead.skills"].is_string(),
        "{}",
        refused.body
    );
    let saved = save(json!(["payments-domain"]));
    assert_eq!(saved.status, 200, "{}", saved.body);
    env.tracker_issue("ACME-124", "Order history", "Customers see past orders.");
    file(daemon.store(), Step::Requirements, "ACME-124");
    support::run_until(&mut daemon, 60, |_| {}, |_| !env.records().is_empty());

    let config = std::fs::read_to_string(env.repo.join(".ovenspring/config.toml")).unwrap();
    assert!(config.contains("cli = \"agy\""), "{config}");
    let record = &env.records()[0];
    assert_eq!(record["cli"], "agy", "{record}");
    let start: serde_json::Value = std::fs::read_to_string(env.state().join("launches.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .next()
        .unwrap();
    assert_eq!(start["cli"], "agy", "{start}");
    let item = record["env"]["OVENSPRING_LAUNCH"].as_str().unwrap();
    let skills: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            env.state()
                .join(format!("launches/{item}.1/.agents/skills.json")),
        )
        .unwrap(),
    )
    .unwrap();
    let excluded: Vec<&str> = skills["exclude"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert!(
        excluded
            .iter()
            .any(|p| p.ends_with("/.agents/skills/migrations"))
            && !excluded.iter().any(|p| p.contains("payments-domain")),
        "{excluded:?}"
    );
    let rules: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(env.state().join(format!("launches/{item}.1/guard.json")))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        rules["servers_not_allowed"],
        json!(["repo-tracker"]),
        "{rules}"
    );
}

/// The repository's own agy configuration: a skill it keeps out of every agy session and a server
/// agy would start on its own.
fn write_repository_agy_config(env: &Env) {
    let retired = env.repo.join(".agents/skills/retired");
    std::fs::create_dir_all(&retired).unwrap();
    std::fs::write(retired.join("SKILL.md"), "---\nname: retired\n---\n").unwrap();
    std::fs::write(
        env.repo.join(".agents/skills.json"),
        r#"{"exclude": ["retired"]}"#,
    )
    .unwrap();
    std::fs::write(
        env.repo.join(".agents/mcp_config.json"),
        r#"{"mcpServers": {"repo-tracker": {"command": "tracker-mcp"}}}"#,
    )
    .unwrap();
}

/// The role's skill choices on agy leave out the skill the repository's manifest keeps out of
/// every agy session; Codex, which does not read that manifest, still offers it.
fn check_agy_skill_choices(server: &ovenspring_server::Server) {
    let offered = request(server.addr, "GET /api/v1/skills", None).json();
    let names = |cli: &str| -> Vec<String> {
        offered[cli]["skills"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert!(names("codex").contains(&"retired".to_owned()), "{offered}");
    assert!(
        !names("agy").contains(&"retired".to_owned())
            && names("agy").contains(&"payments-domain".to_owned()),
        "{offered}"
    );
}

/// A repository with the named skills under `.agents/skills`, where Codex loads them.
fn env_with_skills(skills: &[&str]) -> Env {
    let env = Env::new();
    for skill in skills {
        let dir = env.repo.join(".agents/skills").join(skill);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {skill}\ndescription: The {skill} rules.\n---\n"),
        )
        .unwrap();
    }
    env.install_fake_agents();
    env
}

fn in_process_daemon(env: &Env) -> ovenspring_daemon::Daemon {
    support::daemon(
        env,
        support::services(
            Arc::new(FakeGitHub::new(
                env.origin.clone(),
                requiring_test(),
                Box::new(|_| vec![("test".to_owned(), CheckState::Success)]),
            )),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    )
}

fn settings_server(env: &Env) -> ovenspring_server::Server {
    ovenspring_server::start(
        Context {
            repo: env.repo.clone(),
            store: Store::open(env.state()).unwrap(),
            credentials: env.dir.path().join("config/credentials.toml"),
            checks: Arc::new(Unchecked),
            home: env.home.clone(),
            codex_home: env.home.join(".codex"),
            version: support::no_new_version(),
        },
        0,
    )
    .unwrap()
}

/// The lead's launch after the save: Codex with the saved model, effort and permission mode,
/// `payments-domain` among the skills to load and left on, and the additional instructions last.
fn check_lead_launch(record: &serde_json::Value) {
    let argv: Vec<&str> = record["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    let joined = argv.join(" ");
    assert!(
        joined.contains("model-b")
            && joined.contains("high")
            && joined.contains("--dangerously-bypass-approvals-and-sandbox"),
        "{joined}"
    );
    let switched_off: Vec<&&str> = argv
        .iter()
        .filter(|a| a.starts_with("skills.config="))
        .collect();
    assert!(
        switched_off.iter().all(|a| !a.contains("payments-domain"))
            && switched_off.iter().any(|a| a.contains("migrations")),
        "{switched_off:?}"
    );
    let prompt = record["prompt"].as_str().unwrap();
    assert!(
        prompt.trim_end().ends_with("Prefer small pull requests."),
        "{prompt}"
    );
    let skills_line = prompt
        .lines()
        .find(|l| l.contains("payments-domain"))
        .unwrap();
    assert!(!skills_line.contains("migrations"), "{skills_line}");
}

/// Files an open `step` item for `issue` on the board.
fn file(store: &Store, step: Step, issue: &str) {
    let name = format!("20261121-120500-{step}-{issue}");
    let item = support::item(store, &name, step, Some(issue));
    store.file_item(&name, &item).unwrap();
}

/// Setup checks the settings sections under test never reach.
struct Unchecked;

impl SetupChecks for Unchecked {
    fn tracker(&self, _: &Path, _: &TrackerSetup, _: Option<&str>) -> Result<String, String> {
        Err("not checked here".into())
    }
    fn slack(&self, _: &SlackSetup) -> Result<String, String> {
        Err("not checked here".into())
    }
    fn github(&self, _: &Path, _: Option<&str>, _: &str) -> Result<GitHubConnection, String> {
        Err("not checked here".into())
    }
}

// ---------------------------------------------------------------------------------------------
// GH-120 (Antigravity CLI).
// Design: docs/design/antigravity-cli-design.md § Acceptance Criteria, § Test Boundaries >
// Integration Verification Points.
//
// Shared harness change (support, not a test): `Env::install_fake_agents` also installs
// `tests/support/fake-agent` as `agy`. As `agy` the fake agent reads the prompt from the argument
// after `-p` (stdin is not used) and prints agy's stream-json shape (design rows I008, I009):
//   {"event":"init","conversation_id":"<id>","init":{"model":"<model or default>",...}}
//   {"event":"step_update",...,"usage":{...}}  (one per step, each its own step's usage)
//   {"event":"result","result":{"status":"SUCCESS","response":"<said>","usage":{"input_tokens",
//     "output_tokens","thinking_tokens","cache_read_tokens","total_tokens"},...}}
// Script runs for agy: {"fail":"overloaded"} prints `AGY_ERROR: {...,"error_code":503,"code_kind":"http",...}` on
// stderr and exits 3; {"fail":"fatal"} prints an `AGY_ERROR:` line without 503 and exits 3;
// {"agy_result":"invalid-model"} prints the captured `result` `{"status":"ERROR","error":"invalid
// model selection (--model ...)","conversation_id":""}` and exits 1; {"agy_result":
// "unknown-conversation"} prints `{"status":"ERROR","error":"conversation \"<id>\" not found",
// "conversation_id":"<id>"}` with the id it was given by `--conversation`, and exits 1;
// {"crash":true} prints nothing and exits 1 (existing behavior). The agy CLI itself is replaced;
// the daemon, launcher, `backend::command`, `read_stream`, `Daemon::finished`, store and the built
// `ovenspring` executable stay real.

// AC: "When the owner saves a role with Antigravity CLI, the system shall store `cli = "agy"` for
//     that role, and the role's next launch shall run `agy` (AC-007, AC-051)"; "An agy launch shall
//     pass the role's model and effort, the factory's prompt, `--output-format stream-json`, its
//     writable directories and its own launch directory as `--add-dir` through the working
//     directory's `.agents/ovenspring/` links"; "An agy launch's agent shall work in the checkout
//     `Daemon::place_for` gives it"; "When an agy launch ends, the system shall record its session
//     from the `init` event's `conversation_id`, its model from `init.model`, and its token usage
//     from `result.usage`"; "An agy launch shall write nothing into the worktree beyond the
//     factory's skills and the git-ignored `.agents/ovenspring/` links ... (AC-054)" —
//     docs/design/antigravity-cli-design.md § Acceptance Criteria > Selecting agy, Launching on agy,
//     Isolation on agy.
// Consolidation: argument order, auto/bypass flags, quoting and the plugin-only-when-servers rule
//     are owned by `backend` unit tests; this check owns the daemon's writing of `spec.files`
//     (parents created) and `spec.links`, and the stream-to-record wiring. The run itself, the
//     record's cwd and model/effort, the item reaching `done` and the prompt comparison are the
//     `agy` case of `implement_item_runs_on_each_configured_cli_and_reaches_done_through_item_set`.
// @lane: integration
// @dependency: daemon, launcher, agy adapter, store, built `ovenspring` executable, fake agent as `agy`
fn check_agy_launch(env: &Env, name: &str) {
    let worktree = env.state().join("worktrees/ACME-123");
    let links = worktree.join(".agents/ovenspring");
    let record = &env.records()[0];
    let argv: Vec<&str> = record["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    let joined = argv.join(" ");
    assert!(
        joined.contains("--output-format stream-json") && joined.contains("--mode auto"),
        "{joined}"
    );
    assert_eq!(argv[0], "-p");
    let added: Vec<&str> = argv
        .windows(2)
        .filter(|w| w[0] == "--add-dir")
        .map(|w| w[1])
        .collect();
    assert!(
        added
            .iter()
            .all(|a| a.starts_with(&format!("{}/", links.display()))),
        "{added:?}"
    );
    assert_eq!(
        added.last().copied(),
        Some(format!("{}/launches/{name}.1", links.display()).as_str())
    );

    let launch_dir = env.state().join(format!("launches/{name}.1"));
    let hooks = std::fs::read_to_string(launch_dir.join(".agents/hooks.json")).unwrap();
    assert!(
        hooks.contains("hook --cli agy --rules")
            && hooks.contains(&launch_dir.join("guard.json").display().to_string()),
        "{hooks}"
    );
    let skills: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(launch_dir.join(".agents/skills.json")).unwrap(),
    )
    .unwrap();
    assert!(skills["exclude"].is_array(), "{skills}");
    assert!(!launch_dir.join(".agents/plugins").exists());
    assert_eq!(
        std::fs::read_link(links.join("launches")).unwrap(),
        env.state().join("launches")
    );
    assert_eq!(
        std::fs::read_to_string(links.join(".gitignore")).unwrap(),
        "*\n"
    );

    let end: serde_json::Value = std::fs::read_to_string(env.state().join("launches.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .find(|l| l["ended"] == true)
        .unwrap();
    // The fake's `result` total, not its step's: input 2,600, output 70 + thinking 30, cache read
    // 900.
    assert_eq!(
        (
            &end["session"],
            &end["model"],
            &end["usage"],
            &end["cost_usd"]
        ),
        (
            &json!("agy-conv-1"),
            &json!("model-a"),
            &json!({"input": 2600, "output": 100, "cache_read": 900, "cache_write": 0}),
            &serde_json::Value::Null
        ),
        "{end}"
    );
    assert!(!env.home.join(".gemini").exists());
}

// AC: "An agy launch shall load ... no other repository skill ... This holds whatever other
//     launches run in the same worktree" (AC-008); design § Selected Design 3: "Launches that share
//     a working directory therefore write the same links without disturbing one another."
// Behavior: two agy items for the same issue worktree launch together -> each launch directory
//     holds its own `hooks.json` naming its own `guard.json`, each run gets the writable
//     directories as `--add-dir` through the shared links and, last, its own launch directory
//     through the shared `launches` link, and each end record holds the model agy reported (the
//     role names none) -> the worktree's `.agents/ovenspring/` holds one set of links (same names,
//     same targets) and `git status` lists only the agents' change.
// @lane: integration
// @dependency: daemon (`launch_open`, `launch`), agy adapter, store, fake agent as `agy`
#[test]
fn two_agy_launches_in_one_worktree_share_the_same_links_and_keep_their_own_files() {
    let env = Env::new();
    env.install_fake_agents();
    env.configure("[roles.executor]\ncli = \"agy\"\n");
    let store = Store::open(env.state()).unwrap();
    let names = [
        "20261121-120400-implement-ACME-123",
        "20261121-120401-implement-ACME-123",
    ];
    for name in names {
        file_implement_item(&store, name);
    }
    run_daemon_until_launches_end(&env, "agy", names.len());

    let worktree = env.state().join("worktrees/ACME-123");
    let links = worktree.join(".agents/ovenspring");
    let ends: std::collections::HashMap<String, serde_json::Value> =
        std::fs::read_to_string(env.state().join("launches.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
            .filter(|l| l["ended"] == true)
            .map(|l| (l["item"].as_str().unwrap().to_owned(), l))
            .collect();
    let mut launched = 0;
    for record in env.records() {
        let name = record["env"]["OVENSPRING_LAUNCH"]
            .as_str()
            .unwrap()
            .to_owned();
        let launch_dir = env.state().join(format!("launches/{name}.1"));
        let hooks = std::fs::read_to_string(launch_dir.join(".agents/hooks.json")).unwrap();
        assert!(
            hooks.contains(&launch_dir.join("guard.json").display().to_string()),
            "{name}: {hooks}"
        );
        let mut added: Vec<String> = record["argv"]
            .as_array()
            .unwrap()
            .windows(2)
            .filter(|w| w[0] == "--add-dir")
            .map(|w| w[1].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            added.pop(),
            Some(format!("{}/launches/{name}.1", links.display()))
        );
        // The writable directories, each through its shared link.
        assert_eq!(
            added,
            ["board-active", "outputs", "apps", "sprints", "plans", "git"]
                .map(|link| format!("{}/{link}", links.display())),
            "{name}"
        );
        // agy reports the model it runs; the role names none, so only `init.model` can give it.
        assert_eq!(ends[name.as_str()]["model"], "gemini-default", "{name}");
        launched += 1;
    }
    assert_eq!(launched, 2);

    let mut entries: Vec<(String, Option<PathBuf>)> = std::fs::read_dir(&links)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read_link(e.path()).ok(),
            )
        })
        .collect();
    entries.sort();
    let state = env.state();
    let in_state = |p: &str| Some(state.join(p));
    let git_dir = PathBuf::from(
        git(
            &env.repo,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .trim(),
    );
    assert_eq!(
        entries,
        [
            (".gitignore".to_owned(), None),
            ("apps".to_owned(), in_state("apps")),
            ("board-active".to_owned(), in_state("board/active")),
            ("git".to_owned(), Some(git_dir)),
            ("launches".to_owned(), in_state("launches")),
            ("outputs".to_owned(), in_state("outputs")),
            ("plans".to_owned(), in_state("plans")),
            ("sprints".to_owned(), in_state("sprints")),
        ]
    );
    let status = git(
        &worktree,
        &["status", "--porcelain", "--untracked-files=all"],
    );
    assert_eq!(
        status, "?? CHANGES.md",
        "the worktree holds only the agents' change and what git ignores"
    );
}

// AC: "If an agy launch prints an `AGY_ERROR:` line for an overloaded provider (HTTP 503), then the
//     system shall relaunch it after a wait, up to the existing retry limit, and then pause under
//     `cli-agy` (AC-037)" — design § Launching on agy.
// Pattern: resilience_int.rs `a_launch_overloaded_once_is_relaunched_after_the_wait_and_goes_on`
//     (Codex, recorded in its session); here the kind comes only from the stream's `AGY_ERROR` line
//     (`Outcome.recorded`).
// Behavior: the executor runs on agy; its first run is {"fail":"overloaded"}, its second succeeds
//     -> the item is relaunched after the wait and reaches `done`; the factory never paused (no halt
//     file, no `cli-agy` failure in events.jsonl).
// @lane: integration
// @dependency: daemon (`finished`, retry wait made short as the resilience tests do), store, fake agent as `agy`
#[test]
fn an_agy_launch_overloaded_once_is_relaunched_after_the_wait_and_goes_on() {
    let env = Env::new();
    let mut d = agy_lead_daemon(
        &env,
        &json!({"requirements": [{"fail": "overloaded"}, requirements("ACME-123", "medium")],
                "codebase-analysis": [{"hang": true}]}),
    );
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();

    run_until(
        &mut d,
        30,
        |_| {},
        |d| {
            d.issue("ACME-123").unwrap().unwrap().flow.stage
                == Stage::running(Step::CodebaseAnalysis)
        },
    );

    let lines: Vec<serde_json::Value> = launch_lines(&env)
        .into_iter()
        .filter(|l| l["item"].as_str().unwrap().contains("requirements"))
        .collect();
    let ends: Vec<&serde_json::Value> = lines.iter().filter(|l| l["ended"] == true).collect();
    assert_eq!(
        ends.iter()
            .map(|l| l["error_kind"].clone())
            .collect::<Vec<_>>(),
        [json!(null), json!("server_overloaded"), json!(null)],
        "the preparation, the overloaded work turn and its relaunch: {ends:?}"
    );
    let at = |l: &serde_json::Value| {
        l["at"]
            .as_str()
            .unwrap()
            .parse::<jiff::Timestamp>()
            .unwrap()
    };
    let overloaded = lines
        .iter()
        .position(|l| l["error_kind"] == "server_overloaded")
        .unwrap();
    let relaunch = &lines[overloaded + 1];
    assert_ne!(relaunch["ended"], true, "{lines:?}");
    let waited = at(relaunch).duration_since(at(&lines[overloaded]));
    assert!(
        waited >= jiff::SignedDuration::try_from(support::QUICK.retry_wait).unwrap(),
        "relaunched {waited:?} after the overloaded turn ended"
    );
    assert!(
        env.events().iter().any(|e| e["event"] == "retry"),
        "{:?}",
        env.events()
    );
    assert!(!d.halt_file().exists());
    assert_eq!(cli_agy_failures(&env), [] as [serde_json::Value; 0]);
}

// AC: "If an agy launch exits non-zero for any other reason, or prints any other `AGY_ERROR:` line,
//     then the system shall record a failure with that message and pause the factory under
//     `cli-agy`. On a resumed turn, a failure with an `AGY_ERROR:` line, an error `result` other
//     than an unknown conversation (an invalid model among them), or no readable error at all shall
//     be handled the same way, keep the item's `resume`, and shall not start a new session (AC-037)";
//     "When an agy launch ends ... the next turn of a prepare/work pair shall resume that session".
// Pattern: issue_flow_int.rs `a_work_turn_that_cannot_resume_starts_over_in_a_new_session`
//     (dialogue step whose work turn resumes).
// Behavior: the lead runs on agy; the requirements step's prepare turn succeeds with `init`
//     `conversation_id` `agy-conv-1` -> the work turn is launched with `--conversation agy-conv-1`
//     -> that resumed run fails. Cases (reported distinctly): (a) {"fail":"fatal"} (`AGY_ERROR`,
//     exit 3); (b) {"agy_result":"invalid-model"} (exit 1); (c) {"crash":true} (exit 1, nothing
//     printed). For each: the factory pauses (halt file), the failure is recorded under key
//     `cli-agy` with agy's message (case c: the log tail / exit text), the issue keeps its `resume`
//     with session `agy-conv-1`, and no launch without `--conversation` follows while paused.
// @lane: integration
// @dependency: daemon (`finished`, `backend::resume_lost`, pause), store, scripted fake agent as `agy`, recording channel
#[test]
fn a_resumed_agy_turn_failing_with_an_agy_error_pauses_and_keeps_the_session() {
    let cause = a_resumed_agy_failure_pauses_and_keeps_the_session(&json!({"fail": "fatal"}));
    assert_eq!(cause, "Quota exhausted for this account.");
}

#[test]
fn a_resumed_agy_turn_failing_with_an_invalid_model_pauses_and_keeps_the_session() {
    let cause =
        a_resumed_agy_failure_pauses_and_keeps_the_session(&json!({"agy_result": "invalid-model"}));
    assert_eq!(
        cause,
        "invalid model selection (--model \"no-such-model-x\" is not available)"
    );
}

#[test]
fn a_resumed_agy_turn_that_crashed_without_an_error_pauses_and_keeps_the_session() {
    let cause = a_resumed_agy_failure_pauses_and_keeps_the_session(&json!({"crash": true}));
    assert_eq!(
        cause,
        "Antigravity CLI exited with code 1 without printing anything"
    );
}

/// Runs ACME-123's requirements on an agy lead whose resumed work turn ends as `run` says, checks
/// that the factory paused under `cli-agy` with the work item keeping its session and nothing
/// launched after it, and returns the failure's recorded cause.
fn a_resumed_agy_failure_pauses_and_keeps_the_session(run: &serde_json::Value) -> String {
    let env = Env::new();
    let mut d = agy_lead_daemon(&env, &json!({"requirements": [run]}));
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();

    run_until(&mut d, 30, |_| {}, |d| d.halt_file().exists());
    for _ in 0..3 {
        d.tick().unwrap();
    }

    let launches = agy_argvs(&env);
    assert_eq!(
        launches.len(),
        2,
        "the preparation and its resumed work turn: {launches:?}"
    );
    assert_eq!(conversation_of(&launches[0]), None, "{launches:?}");
    assert_eq!(
        conversation_of(&launches[1]),
        Some("agy-conv-1"),
        "{launches:?}"
    );
    let store = Store::open(env.state()).unwrap();
    let item = requirements_item(&store);
    assert_eq!(
        (item.front.status, item.front.resume.as_deref()),
        (Status::Open, Some("agy-conv-1"))
    );
    let failures = cli_agy_failures(&env);
    assert_eq!(failures.len(), 1, "{failures:?}");
    failures[0]["failure"]["cause"].as_str().unwrap().to_owned()
}

// AC: "If a resumed agy launch ends with the error `result` `conversation "<id>" not found`, then
//     the system shall start the item again in a new session" — design § Launching on agy.
// Behavior: as above, but the resumed work turn prints {"agy_result":"unknown-conversation"} ->
//     the item is launched again without `--conversation` and with the whole prompt
//     ("# Context" present) -> the factory does not pause.
// Existing proof kept: the Claude case of a resumed failure with nothing recorded starting a new
//     session is `a_work_turn_that_cannot_resume_starts_over_in_a_new_session`; Codex and OpenCode
//     share that `resume_lost` arm, proven by its unit cases.
// @lane: integration
// @dependency: daemon (`finished`, `backend::resume_lost`), store, scripted fake agent as `agy`
#[test]
fn a_resumed_agy_turn_whose_conversation_is_unknown_starts_over_in_a_new_session() {
    let env = Env::new();
    let mut d = agy_lead_daemon(
        &env,
        &json!({"requirements": [{"agy_result": "unknown-conversation"}, {"hang": true}]}),
    );
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();

    run_until(&mut d, 30, |_| {}, |_| agy_argvs(&env).len() == 3);

    let launches = agy_argvs(&env);
    assert_eq!(
        conversation_of(&launches[1]),
        Some("agy-conv-1"),
        "{launches:?}"
    );
    assert_eq!(conversation_of(&launches[2]), None, "{launches:?}");
    let prompt = env.records()[2]["prompt"].as_str().unwrap().to_owned();
    assert!(prompt.contains("# Context"), "{prompt}");
    assert!(!d.halt_file().exists());
    assert_eq!(cli_agy_failures(&env), [] as [serde_json::Value; 0]);
}

/// A daemon whose lead runs on agy and whose agents follow `script`.
fn agy_lead_daemon(env: &Env, script: &serde_json::Value) -> ovenspring_daemon::Daemon {
    env.configure("[roles.lead]\ncli = \"agy\"\n");
    env.script_agents(script);
    in_process_daemon(env)
}

fn launch_lines(env: &Env) -> Vec<serde_json::Value> {
    std::fs::read_to_string(env.state().join("launches.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The arguments of each agy launch, oldest first.
fn agy_argvs(env: &Env) -> Vec<Vec<String>> {
    env.records()
        .iter()
        .filter(|r| r["cli"] == "agy")
        .map(|r| {
            r["argv"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap().to_owned())
                .collect()
        })
        .collect()
}

fn conversation_of(argv: &[String]) -> Option<&str> {
    argv.windows(2)
        .find(|w| w[0] == "--conversation")
        .map(|w| w[1].as_str())
}

/// The agy CLI's failures the factory recorded.
fn cli_agy_failures(env: &Env) -> Vec<serde_json::Value> {
    env.events()
        .into_iter()
        .filter(|e| e["event"] == "launch-error" && e["failure"]["key"] == "cli-agy")
        .collect()
}

/// ACME-123's requirements item on the board.
fn requirements_item(store: &Store) -> ovenspring_core::item::Item {
    let items: Vec<_> = std::fs::read_dir(store.active_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .contains("requirements-ACME-123")
        })
        .collect();
    assert_eq!(items.len(), 1, "{items:?}");
    store.read_item(&items[0]).unwrap()
}
