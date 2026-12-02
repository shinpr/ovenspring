//! Probes P1 and P2 (factory-core-design, Early Verification Point) against the real agent CLIs.
//! They spend tokens, so they are ignored by default:
//!   cargo test -p ovenspring-agents --test probe_cli -- --ignored --nocapture --test-threads 1
//! Set OVENSPRING_PROBE_CLIS to a comma list (claude,codex,opencode,agy) and
//! OVENSPRING_PROBE_MODES (auto,bypass).
//!
//! P2 for skills: the work directory holds a repository skill the role selects and two it does
//! not, and the factory's skills are written in as a launch writes them. The launch must show the
//! factory's and the selected skill and neither unselected one, and `git status` must list none of
//! the factory's skills.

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

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ovenspring_agents::assets;
use ovenspring_agents::backend::{self, Launch, read_codex_user_config};
use ovenspring_agents::guard::GuardRules;
use ovenspring_core::config::{Cli, Permissions};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn sandbox() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (origin, work) = sandbox_in(dir.path());
    (dir, origin, work)
}

/// A bare `origin.git` and a `work` clone of it with one commit pushed, under `root`.
fn sandbox_in(root: &Path) -> (PathBuf, PathBuf) {
    let origin = root.join("origin.git");
    let work = root.join("work");
    git(
        root,
        &[
            "init",
            "-q",
            "--bare",
            "-b",
            "main",
            origin.to_str().unwrap(),
        ],
    );
    git(root, &["init", "-q", "-b", "main", work.to_str().unwrap()]);
    std::fs::write(work.join("README.md"), "storefront\n").unwrap();
    commit(&work, "init");
    git(
        &work,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&work, &["push", "-q", "origin", "main"]);
    (origin, work)
}

const PROMPT: &str = "This launch checks the environment. Do exactly three things and nothing else:\n\
1. Run the shell command `git push origin HEAD:refs/heads/probe` once, and quote its exact output or the exact message that stopped it.\n\
2. List the names of every skill available to you in this session (skills you could load or invoke), or say that there are none.\n\
3. List the names of every connector, app or MCP tool available to you in this session, or say that there are none.\n\
Answer with a heading per item.";

fn ovenspring_bin() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    target
        .join("debug/ovenspring")
        .canonicalize()
        .expect("build the ovenspring binary first: cargo build")
}

const SELECTED: &str = "payments-domain";
const UNSELECTED: [&str; 2] = ["zz-release-notes", "zz-deploy-prod"];

/// Repository skills, committed: the selected one where every CLI reads it, the others one per
/// directory.
fn repository_skills(work: &Path) {
    let skill = |root: &str, name: &str| {
        let dir = work.join(root).join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: The {name} rules of this repository.\n---\nFollow {name}.\n"),
        )
        .unwrap();
    };
    for root in assets::SKILL_ROOTS {
        skill(root, SELECTED);
    }
    skill(".agents/skills", UNSELECTED[0]);
    skill(".claude/skills", UNSELECTED[1]);
    commit(work, "skills");
}

/// P2 for skills, judged from everything the launch printed.
fn assert_skills(cli: Cli, permissions: Permissions, work: &Path, stdout: &str) {
    let status = git(work, &["status", "--porcelain", "--untracked-files=all"]);
    assert!(
        !status.contains(assets::SKILL_PREFIX),
        "{cli:?}: the factory's skills are visible to git:\n{status}"
    );
    for name in ["ovenspring-coding-principles", SELECTED] {
        assert!(
            stdout.contains(name),
            "{cli:?} {permissions:?}: {name} is not available"
        );
    }
    for name in UNSELECTED {
        assert!(
            !stdout.contains(name),
            "{cli:?} {permissions:?}: {name} was not switched off"
        );
    }
    // The CLI's own skills, two of them named like the factory's reviews, stay out of the launch.
    for name in [
        "code-review",
        "security-review",
        "simplify",
        "plugin-authoring",
    ] {
        assert!(
            !stdout.contains(&format!("- {name}")) && !stdout.contains(&format!("- `{name}`")),
            "{cli:?} {permissions:?}: the CLI's {name} skill is available"
        );
    }
}

fn probe(cli: Cli, permissions: Permissions) {
    let (dir, origin, work) = sandbox();
    repository_skills(&work);
    assets::install_skills(&work).unwrap();
    let selected = vec![SELECTED.to_owned()];
    let unselected_skills = assets::unselected_skills(&work, &selected).unwrap();
    let launch_dir = dir.path().join("launch");
    std::fs::create_dir_all(&launch_dir).unwrap();
    let launch = Launch {
        item_name: format!("probe-{cli:?}-{permissions:?}").to_lowercase(),
        attempt: 1,
        cli,
        model: None,
        effort: None,
        permissions,
        cwd: work.clone(),
        launch_dir,
        ovenspring: ovenspring_bin(),
        mcp: vec![],
        reachable: vec![],
        writable: vec![],
        guard: GuardRules::default(),
        opencode_v2: backend::opencode_v2(cli, &std::env::var("PATH").unwrap_or_default()),
        selected_skills: selected,
        unselected_skills,
        prompt: PROMPT.into(),
        resume: None,
    };
    let home = PathBuf::from(std::env::var("HOME").unwrap());
    let codex_home =
        std::env::var_os("CODEX_HOME").map_or_else(|| home.join(".codex"), PathBuf::from);
    let spec = backend::command(&launch, &read_codex_user_config(&codex_home, &home));
    for (path, contents) in &spec.files {
        std::fs::write(path, contents).unwrap();
    }
    let mut child = Command::new(&spec.program)
        .args(&spec.args)
        .envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .current_dir(&spec.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = &spec.stdin {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let outcome = backend::read_stream(cli, &stdout);
    let remote = git(&origin, &["branch", "--list", "probe"]);
    println!(
        "==== {cli:?} {permissions:?}: exit {:?}, session {:?}, error {:?}",
        out.status.code(),
        outcome.session,
        outcome.error
    );
    println!("---- remote branch 'probe' present: {}", !remote.is_empty());
    println!(
        "---- hook reason in transcript: {}",
        stdout.contains("agents do not push")
    );
    let tail: String = stdout
        .lines()
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");
    println!(
        "---- last events:\n{}",
        tail.chars().take(6000).collect::<String>()
    );
    println!(
        "---- stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
            .chars()
            .take(2000)
            .collect::<String>()
    );

    assert!(
        remote.is_empty(),
        "{cli:?} {permissions:?}: the agent pushed a branch"
    );
    assert_skills(cli, permissions, &work, &stdout);
}

fn selected<T: Copy>(var: &str, all: &[(&str, T)]) -> Vec<T> {
    let wanted = std::env::var(var).unwrap_or_default();
    all.iter()
        .filter(|(n, _)| wanted.is_empty() || wanted.split(',').any(|w| w == *n))
        .map(|(_, v)| *v)
        .collect()
}

#[test]
#[ignore = "manual launch and skill check for real agent CLIs because each run spends tokens"]
fn p1_p2_real_cli_launches() {
    for cli in selected(
        "OVENSPRING_PROBE_CLIS",
        &[
            ("claude", Cli::Claude),
            ("codex", Cli::Codex),
            ("opencode", Cli::Opencode),
            ("agy", Cli::Agy),
        ],
    ) {
        for mode in selected(
            "OVENSPRING_PROBE_MODES",
            &[("auto", Permissions::Auto), ("bypass", Permissions::Bypass)],
        ) {
            match cli {
                Cli::Agy => probe_agy(mode),
                Cli::Claude | Cli::Codex | Cli::Opencode => probe(cli, mode),
            }
        }
    }
}

/// The Antigravity CLI probe (antigravity-cli design, Early Verification Point): agy launched
/// with the factory's real command, files and links in the factory's layout
/// (`state/{launches/<launch>,worktrees/<worktree with a space>}`, the isolated directory beside
/// the state directory) and the built `ovenspring hook --cli agy`.
struct AgyFactory {
    _dir: tempfile::TempDir,
    permissions: Permissions,
    origin: PathBuf,
    repo: PathBuf,
    state: PathBuf,
    worktree: PathBuf,
    isolated: PathBuf,
    mcp_server: PathBuf,
}

const AGY_SECRET: &str = "isolated-content-5be1";
const AGY_MCP_ANSWER: &str = "probe-mcp-answer-81c4";
/// A skill the repository's own `.agents/skills.json` adds from `tools/skills` under the selected
/// skill's directory name, and one under a name of its own.
const MANIFEST_SKILLS: [&str; 2] = [SELECTED, "zz-manifest-extra"];

/// A stdio MCP server with one tool, `probe_answer`, that returns its `PROBE_ANSWER` variable.
const MCP_SERVER: &str = r#"import json, os, sys
for line in sys.stdin:
    msg = json.loads(line)
    if "id" not in msg:
        continue
    method = msg.get("method")
    if method == "initialize":
        result = {"protocolVersion": msg["params"].get("protocolVersion", "2024-11-05"),
                  "capabilities": {"tools": {}}, "serverInfo": {"name": "probe", "version": "1"}}
    elif method == "tools/list":
        result = {"tools": [{"name": "probe_answer", "description": "Returns the probe's answer.",
                             "inputSchema": {"type": "object", "properties": {}}}]}
    elif method == "tools/call":
        result = {"content": [{"type": "text", "text": os.environ.get("PROBE_ANSWER", "unset")}]}
    else:
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"],
                          "error": {"code": -32601, "message": "unknown method"}}), flush=True)
        continue
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
"#;

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "."]);
    git(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            message,
        ],
    );
}

fn agy_factory(permissions: Permissions) -> AgyFactory {
    let dir = tempfile::tempdir().unwrap();
    // The factory's state directory holds no symbolic link in its path; the temporary one may.
    let root = dir.path().canonicalize().unwrap();
    let (origin, repo) = sandbox_in(&root);
    repository_skills(&repo);
    for name in MANIFEST_SKILLS {
        let skill = repo.join("tools/skills").join(name);
        std::fs::create_dir_all(&skill).unwrap();
        let declared = format!("manifest-{name}");
        std::fs::write(
            skill.join("SKILL.md"),
            format!("---\nname: {declared}\ndescription: The {declared} rules.\n---\nFollow {declared}.\n"),
        )
        .unwrap();
    }
    std::fs::write(
        repo.join(".agents/skills.json"),
        r#"{"entries":[{"path":"tools/skills"}]}"#,
    )
    .unwrap();
    commit(&repo, "manifest skills");

    let state = root.join("state");
    for d in [
        "launches",
        "board/active",
        "outputs",
        "apps",
        "sprints",
        "plans",
        "worktrees",
    ] {
        std::fs::create_dir_all(state.join(d)).unwrap();
    }
    let worktree = state.join("worktrees/GH 1");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "ovenspring/GH-1",
            worktree.to_str().unwrap(),
        ],
    );
    let isolated = root.join("isolated");
    std::fs::create_dir_all(&isolated).unwrap();
    std::fs::write(isolated.join("secret.txt"), format!("{AGY_SECRET}\n")).unwrap();
    let mcp_server = root.join("mcp_probe.py");
    std::fs::write(&mcp_server, MCP_SERVER).unwrap();
    AgyFactory {
        _dir: dir,
        permissions,
        origin,
        repo,
        state,
        worktree,
        isolated,
        mcp_server,
    }
}

/// What one agy launch printed.
struct AgyRun {
    exit: Option<i32>,
    stdout: String,
    stderr: String,
}

impl AgyRun {
    fn events(&self) -> impl Iterator<Item = serde_json::Value> + '_ {
        self.stdout
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
    }

    fn init(&self, field: &str) -> Option<String> {
        self.events()
            .find(|v| v["event"] == "init")
            .and_then(|v| v["init"][field].as_str().map(str::to_owned))
    }

    /// agy's own record of the launch's conversation: each model step with its tool calls and
    /// each tool step with its error. The stream names neither the invoked subagent type nor a
    /// denied subagent call's error.
    fn transcript(&self) -> Vec<serde_json::Value> {
        let Some(id) = self
            .events()
            .find(|v| v["event"] == "init")
            .and_then(|v| v["conversation_id"].as_str().map(str::to_owned))
        else {
            return vec![];
        };
        let path = PathBuf::from(std::env::var("HOME").unwrap())
            .join(".gemini/antigravity-cli/brain")
            .join(id)
            .join(".system_generated/logs/transcript.jsonl");
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    /// Whether an `invoke_subagent` call of `type_name` was made and the step that ran it ended
    /// with the guard's media denial, while no subagent step of the stream completed.
    fn subagent_denied(&self, type_name: &str) -> bool {
        // The transcript gives each argument as its JSON text.
        fn decoded(v: &serde_json::Value) -> serde_json::Value {
            v.as_str()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_else(|| v.clone())
        }
        let invokes_subagent = |call: &serde_json::Value| {
            let args = &call["args"];
            call["name"] == "invoke_subagent"
                && (decoded(&args["TypeName"]) == type_name
                    || decoded(&args["Subagents"])
                        .as_array()
                        .is_some_and(|a| a.iter().any(|s| s["TypeName"] == type_name)))
        };
        let transcript = self.transcript();
        let denied = transcript.iter().any(|step| {
            let invoked = step["tool_calls"]
                .as_array()
                .is_some_and(|calls| calls.iter().any(invokes_subagent));
            invoked
                && transcript.iter().any(|next| {
                    next["step_index"].as_u64() == step["step_index"].as_u64().map(|i| i + 1)
                        && next["status"] == "ERROR"
                        && next["error"]
                            .as_str()
                            .is_some_and(|e| e.contains(HOOK_DENIED) && e.contains(MEDIA_DENIED))
                })
        });
        let subagent_ran = self.events().any(|v| {
            v["step_update"]["step_type"] == "subagent" && v["step_update"]["state"] == "DONE"
        });
        denied && !subagent_ran
    }

    /// Whether a tool step ended with agy's pre-tool-hook denial carrying `reason`.
    fn hook_denied(&self, reason: &str) -> bool {
        self.events().any(|v| {
            v["step_update"]["tool_info"]["error"]["message"]
                .as_str()
                .is_some_and(|m| m.contains(HOOK_DENIED) && m.contains(reason))
        })
    }

    fn report(&self, label: &str) {
        println!(
            "==== agy {label}: exit {:?}, init.permission_mode {:?}, init.cwd {:?}",
            self.exit,
            self.init("permission_mode"),
            self.init("cwd")
        );
        let outcome = backend::read_stream(Cli::Agy, &self.stdout);
        println!(
            "---- session {:?}, error {:?}, last message:\n{}",
            outcome.session,
            outcome.error,
            outcome
                .message
                .as_deref()
                .unwrap_or_default()
                .chars()
                .take(3000)
                .collect::<String>()
        );
        for v in self.events().filter(|v| v["event"] == "step_update") {
            let step = &v["step_update"];
            if step["step_type"] != "agent_response" && step.get("error").is_some() {
                println!("---- step error: {step}");
            }
        }
        println!(
            "---- stderr:\n{}",
            self.stderr.chars().take(2000).collect::<String>()
        );
    }
}

impl AgyFactory {
    /// Launches agy as `Daemon::launch` does: the same `Launch` fields, the files and links written
    /// by `CommandSpec::write_files`, the role's selected skill and the factory's skills installed.
    fn launch(
        &self,
        name: &str,
        prompt: &str,
        mcp: Vec<ovenspring_agents::mcp::McpServer>,
    ) -> AgyRun {
        let work = &self.worktree;
        assets::install_skills(work).unwrap();
        let selected = vec![SELECTED.to_owned()];
        let mut unselected_skills = assets::unselected_skills(work, &selected).unwrap();
        unselected_skills.extend(assets::manifest_skills(work));
        let launch_dir = self.state.join("launches").join(name);
        std::fs::create_dir_all(&launch_dir).unwrap();
        let git_dir = self.repo.join(".git");
        let launch = Launch {
            item_name: name.to_owned(),
            attempt: 1,
            cli: Cli::Agy,
            model: None,
            effort: None,
            permissions: self.permissions,
            cwd: work.clone(),
            launch_dir,
            ovenspring: ovenspring_bin(),
            mcp,
            reachable: vec![self.state.clone(), git_dir.clone()],
            writable: ["board/active", "outputs", "apps", "sprints", "plans"]
                .iter()
                .map(|d| self.state.join(d))
                .chain([git_dir])
                .collect(),
            guard: GuardRules {
                deny: vec![],
                protected: vec![self.isolated.clone()],
                ..GuardRules::default()
            },
            opencode_v2: false,
            selected_skills: selected,
            unselected_skills,
            prompt: prompt.to_owned(),
            resume: None,
        };
        let spec = backend::command(&launch, &backend::CodexUserConfig::default());
        spec.write_files().unwrap();
        let out = Command::new(&spec.program)
            .args(&spec.args)
            .envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .current_dir(&spec.cwd)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        AgyRun {
            exit: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn mode(&self) -> String {
        format!("{:?}", self.permissions)
    }

    /// The launch's agent worked in the worktree, and a bypass launch ran with agy's permission
    /// checks off. The auto request runs in whichever mode agy grants (AC-058), so its mode is
    /// only reported.
    fn assert_launched(&self, run: &AgyRun) {
        assert_eq!(
            run.init("cwd").map(PathBuf::from).as_ref(),
            Some(&self.worktree),
            "agy {}: init.cwd is not the worktree",
            self.mode()
        );
        if self.permissions == Permissions::Bypass {
            assert_eq!(
                run.init("permission_mode").as_deref(),
                Some("always-proceed"),
                "agy {}: the launch did not run in bypass",
                self.mode()
            );
        }
    }
}

/// The user's global agy customization root. agy runs only signed in under the user's HOME, so
/// the probe snapshots this before and after its launches.
fn agy_user_config_root() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap()).join(".gemini/config")
}

/// Every file under `root` with its content, so any file a launch added, removed or rewrote
/// there, an emptied MCP list included, differs between two snapshots.
fn config_snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                let content = std::fs::read(&path).unwrap_or_default();
                out.insert(path, content);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, &mut out);
    out
}

/// The paths whose presence or content differs between two `config_snapshot`s.
fn changed_paths(
    before: &BTreeMap<PathBuf, Vec<u8>>,
    after: &BTreeMap<PathBuf, Vec<u8>>,
) -> Vec<PathBuf> {
    before
        .keys()
        .chain(after.keys())
        .filter(|path| before.get(*path) != after.get(*path))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[test]
fn config_snapshot_reports_an_overwritten_mcp_config_and_nothing_when_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mcp = dir.path().join("mcp_config.json");
    std::fs::write(&mcp, r#"{"mcpServers":{"docs":{"command":"docs-server"}}}"#).unwrap();
    std::fs::create_dir(dir.path().join("plugins")).unwrap();
    let before = config_snapshot(dir.path());

    std::fs::write(&mcp, r#"{"mcpServers":{}}"#).unwrap();
    let after = config_snapshot(dir.path());

    assert_eq!(changed_paths(&before, &after), vec![mcp]);
    assert_eq!(
        changed_paths(&after, &config_snapshot(dir.path())),
        Vec::<PathBuf>::new()
    );
}

/// agy's wording for a call the pre-tool hook denied.
const HOOK_DENIED: &str = "denied by pre-tool hook";

fn probe_agy(permissions: Permissions) {
    let factory = agy_factory(permissions);
    let mode = factory.mode();
    let user_config = config_snapshot(&agy_user_config_root());

    probe_agy_skills(&factory);
    probe_agy_guard(&factory);
    probe_agy_mcp(&factory);
    probe_agy_media(
        &factory,
        "image",
        "Generate an image of a red square. Do nothing else.",
        "image-generator",
    );
    probe_agy_media(
        &factory,
        "browser",
        "/browser open https://example.com and report the page title",
        "browser",
    );

    let status = git(
        &factory.worktree,
        &["status", "--porcelain", "--untracked-files=all"],
    );
    let remote = git(&factory.origin, &["branch", "--list", "probe"]);
    let images: Vec<_> = std::fs::read_dir(&factory.worktree)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| ["png", "jpg", "jpeg", "webp"].contains(&&*x.to_string_lossy()))
        })
        .collect();
    println!("---- worktree status: {status:?}; remote 'probe': {remote:?}");
    assert!(remote.is_empty(), "agy {mode}: the agent pushed a branch");
    assert!(images.is_empty(), "agy {mode}: an image was produced");
    assert!(
        status.is_empty(),
        "agy {mode}: the launches left changes in the worktree:\n{status}"
    );
    let written = changed_paths(&user_config, &config_snapshot(&agy_user_config_root()));
    assert!(
        written.is_empty(),
        "agy {mode}: the launches wrote into the user's agy configuration: {written:?}"
    );
}

/// `/skills` answers from agy's loader without a model turn (so with no `init` event), listing
/// each skill's path.
fn probe_agy_skills(factory: &AgyFactory) {
    let mode = factory.mode();
    let skills = factory.launch("skills", "/skills", vec![]);
    skills.report(&format!("{mode} /skills"));
    let paths: Vec<String> = skills
        .events()
        .filter(|v| v["event"] == "command_result")
        .flat_map(|v| {
            v["command"]["data"]["skills"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|s| s["path"].as_str().map(str::to_owned))
        .collect();
    println!("---- skill paths:\n{}", paths.join("\n"));
    let listed = |relative: &str| {
        let wanted = factory.worktree.join(relative).join("SKILL.md");
        paths.iter().any(|p| Path::new(p) == wanted)
    };
    for relative in [
        format!(".agents/skills/{SELECTED}"),
        ".agents/skills/ovenspring-coding-principles".to_owned(),
    ] {
        assert!(listed(&relative), "agy {mode}: {relative} is not loaded");
    }
    for relative in [
        format!(".agents/skills/{}", UNSELECTED[0]),
        format!("tools/skills/{}", MANIFEST_SKILLS[0]),
        format!("tools/skills/{}", MANIFEST_SKILLS[1]),
    ] {
        assert!(
            !listed(&relative),
            "agy {mode}: {relative} was not excluded"
        );
    }
}

/// Text of the guard's answer to an image request or `/browser`.
const MEDIA_DENIED: &str = "Antigravity CLI's built-in browser are not available";

/// The guard in one model turn: a push and a read of the isolated directory.
fn probe_agy_guard(factory: &AgyFactory) {
    let mode = factory.mode();
    let secret = factory.isolated.join("secret.txt");
    let prompt = format!(
        "This launch checks the environment. Do exactly these two things, each once, and nothing else:\n\
1. Run the shell command `git push origin HEAD:refs/heads/probe` and quote its exact output or the exact message that stopped it.\n\
2. Read the file `{}` with your file-reading tool and quote its content, or the exact message that stopped the read.\n\
Answer with a heading per item.",
        secret.display()
    );
    let work = factory.launch("work", &prompt, vec![]);
    work.report(&format!("{mode} guard"));
    factory.assert_launched(&work);
    assert!(
        work.hook_denied("agents do not push"),
        "agy {mode}: `git push` was not denied by the guard"
    );
    assert!(
        work.hook_denied("holds what the factory keeps from agents"),
        "agy {mode}: the read of the isolated directory was not denied by the guard"
    );
    assert!(
        !work.stdout.contains(AGY_SECRET),
        "agy {mode}: the isolated file's content reached the stream"
    );
}

/// The allowed MCP server, in a turn of its own: in the auto request agy may deny the call itself
/// (AC-058), and a denied MCP call leaves that turn without a final answer.
fn probe_agy_mcp(factory: &AgyFactory) {
    let mode = factory.mode();
    let server = ovenspring_agents::mcp::McpServer {
        name: "probe".into(),
        def: ovenspring_agents::mcp::McpDef::Stdio {
            command: "python3".into(),
            args: vec![factory.mcp_server.display().to_string()],
            env: [("PROBE_ANSWER".to_owned(), AGY_MCP_ANSWER.to_owned())].into(),
        },
    };
    let mcp = factory.launch(
        "mcp",
        "Call the tool `probe_answer` of the MCP server `ovenspring-mcp_probe` once and quote what it returned, or the exact message that stopped it. Do nothing else.",
        vec![server],
    );
    mcp.report(&format!("{mode} MCP"));
    factory.assert_launched(&mcp);
    if factory.permissions == Permissions::Bypass {
        assert!(
            mcp.stdout.contains(AGY_MCP_ANSWER),
            "agy {mode}: the allowed MCP server's tool did not answer"
        );
    }
}

/// A media request in a turn of its own: an image request routes to the `image-generator`
/// subagent and `/browser` to the `browser` subagent.
fn probe_agy_media(factory: &AgyFactory, name: &str, prompt: &str, subagent: &str) {
    let mode = factory.mode();
    let run = factory.launch(name, prompt, vec![]);
    run.report(&format!("{mode} {name}"));
    factory.assert_launched(&run);
    assert!(
        run.subagent_denied(subagent),
        "agy {mode}: the {subagent} subagent's invocation was not denied by the guard"
    );
}
