//! Shared setup for the integration and service tests: a temporary repository with a bare
//! `origin`, isolated HOME, state and cache directories, the built executable, and fake agents.

#![cfg_attr(
    test,
    allow(
        dead_code,
        reason = "Each test binary uses the part of the support it needs."
    )
)]

pub mod dashboard;
pub mod fake_github;
pub mod git_http;
pub mod http;
pub mod owner_session;
pub mod recording;
pub mod scripts;
pub mod slack_stub;

/// The tests' HTTP server: `python3 serve <port> <directory> <pid>`, which exits once `<pid>` is
/// gone.
pub const SERVE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/serve");

/// The command that serves `dir`, a shell word such as `"$OVENSPRING_DATA_DIR"`, on `$PORT`, until
/// this test process is gone. The product runs an app in a process group of its own, which a
/// Ctrl-C of the test run does not reach, so a test start command that does not come from here
/// must end with this process the same way.
pub fn serve(dir: &str) -> String {
    format!(
        "exec python3 \"{SERVE}\" \"$PORT\" {dir} {}",
        std::process::id()
    )
}

/// A listener on `port`, which a child forked while the port was probed can keep for a moment.
pub fn bind(port: u16) -> std::net::TcpListener {
    let mut listener = None;
    wait_until(|| {
        listener = std::net::TcpListener::bind(("127.0.0.1", port)).ok();
        listener.is_some()
    });
    listener.unwrap()
}

/// A shell loop that waits until `file` exists and, like [`serve`], exits once this test process
/// is gone, so a gate a test never opens leaves nothing running after the test.
pub fn wait_for(file: &std::path::Path) -> String {
    format!(
        "while [ ! -e '{}' ]; do kill -0 {} 2>/dev/null || exit 0; sleep 0.1; done",
        file.display(),
        std::process::id()
    )
}

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;

pub fn git(dir: &Path, args: &[&str]) -> String {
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

/// The repository the tests' factory names itself by in Slack.
pub const FACTORY: &str = "acme/storefront";

pub const CONFIG: &str = r#"
[tracker]
kind = "linear"
team = "ACME"
[slack]
channel = "C0123456789"
owners = ["U0123456789"]
"#;

/// The directory an [`Env`] keeps everything under: removed with the environment that created it,
/// and left alone by one reopened on it ([`Env::reopen`]).
pub enum Root {
    Created(tempfile::TempDir),
    Reopened(PathBuf),
}

impl Root {
    pub fn path(&self) -> &Path {
        match self {
            Root::Created(dir) => dir.path(),
            Root::Reopened(path) => path,
        }
    }
}

pub struct Env {
    pub dir: Root,
    pub repo: PathBuf,
    pub origin: PathBuf,
    pub home: PathBuf,
    pub fake_bin: PathBuf,
    pub records: PathBuf,
}

impl Env {
    /// `acme/storefront` with one commit on `main`, an `AGENTS.md`, and `origin` as a bare repository.
    pub fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let repo = root.join("storefront");
        let origin = root.join("origin.git");
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        git(
            &root,
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                origin.to_str().unwrap(),
            ],
        );
        git(&root, &["init", "-q", "-b", "main", repo.to_str().unwrap()]);
        // The repository's own git identity, which every commit the factory makes takes.
        git(&repo, &["config", "user.name", "Storefront Dev"]);
        git(&repo, &["config", "user.email", "dev@storefront.test"]);
        std::fs::write(
            repo.join("AGENTS.md"),
            "# storefront\n\nHarm order: exposure, stored data, integrations, daily use.\n",
        )
        .unwrap();
        commit_all(&repo, "Start the storefront");
        git(
            &repo,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git(&repo, &["push", "-q", "-u", "origin", "main"]);
        Env::at(Root::Created(dir))
    }

    /// The environment another process created under `root`, which that process removes, for a
    /// test that needs a daemon in another process environment, such as another timezone.
    pub fn reopen(root: &Path) -> Env {
        Env::at(Root::Reopened(root.to_path_buf()))
    }

    fn at(dir: Root) -> Env {
        let root = dir.path().canonicalize().unwrap();
        Env {
            repo: root.join("storefront"),
            origin: root.join("origin.git"),
            home: root.join("home"),
            fake_bin: root.join("fake-bin"),
            records: root.join("records"),
            dir,
        }
    }

    /// Writes `.ovenspring/config.toml` with `extra` appended, and merges it. A role `extra` does
    /// not set runs on Claude Code, and without an `[app]` the product has nothing to run, so the
    /// configuration is the one setup leaves.
    pub fn configure(&self, extra: &str) {
        std::fs::create_dir_all(self.repo.join(".ovenspring/agreements")).unwrap();
        let mut text = format!("{CONFIG}\n{extra}");
        for role in ["lead", "executor", "reviewer", "analyzer"] {
            if !text.contains(&format!("[roles.{role}]")) {
                text.push_str("\n[roles.");
                text.push_str(role);
                text.push_str("]\ncli = \"claude\"\n");
            }
        }
        if !text.contains("[app]") {
            text.push_str("\n[app]\nnothing_to_run = true\n");
        }
        std::fs::write(self.repo.join(".ovenspring/config.toml"), text).unwrap();
        std::fs::write(
            self.repo.join(".ovenspring/agreements/common.md"),
            "# Working agreements\n- Name the precedent a design follows.\n",
        )
        .unwrap();
        commit_all(&self.repo, "Enable Oven Spring");
        git(&self.repo, &["push", "-q", "origin", "main"]);
    }

    /// Configures the repository with the supplied filter command.
    pub fn configure_filter(&self, command: &str) {
        self.configure("");
        self.set_tracker_filter(Some(command));
    }

    /// Replaces or removes `[tracker] filter` in the repository's configuration, serialized as a
    /// Settings save serializes it.
    pub fn set_tracker_filter(&self, command: Option<&str>) {
        let mut config = ovenspring_core::config::Config::read(&self.repo).unwrap();
        config.tracker.filter = command.map(str::to_owned);
        std::fs::write(
            self.repo.join(".ovenspring/config.toml"),
            config.to_toml().unwrap(),
        )
        .unwrap();
    }

    /// Sets `[tracker] depth` in the repository's configuration, serialized as a Settings save
    /// serializes it.
    pub fn set_tracker_depth(&self, depth: u32) {
        let mut config = ovenspring_core::config::Config::read(&self.repo).unwrap();
        config.tracker.depth = depth;
        std::fs::write(
            self.repo.join(".ovenspring/config.toml"),
            config.to_toml().unwrap(),
        )
        .unwrap();
    }

    /// Sets `[app] port_count` in the repository's configuration, serialized as a Settings save
    /// serializes it.
    pub fn set_port_count(&self, count: u32) {
        let mut config = ovenspring_core::config::Config::read(&self.repo).unwrap();
        config.app.port_count = count;
        std::fs::write(
            self.repo.join(".ovenspring/config.toml"),
            config.to_toml().unwrap(),
        )
        .unwrap();
    }

    /// The ports `key`'s working record holds, read from its file; none before it starts.
    pub fn ports(&self, key: &str) -> Vec<u16> {
        let path = self.state().join(format!("issues/{key}.json"));
        let record: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        record.get("ports").map_or_else(Vec::new, |ports| {
            serde_json::from_value(ports.clone()).unwrap()
        })
    }

    /// Writes the real shell script run by an integration test and returns its repository-relative command.
    pub fn write_filter_script(&self, script: &str) -> String {
        let path = self.filter_file("filter.sh");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, script).unwrap();
        "exec sh .ovenspring/filter.sh".into()
    }

    /// A file reserved for a filter test's script, gate or counter.
    pub fn filter_file(&self, name: &str) -> PathBuf {
        self.repo.join(".ovenspring").join(name)
    }

    pub fn state_base(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join("state")
    }

    pub fn state(&self) -> PathBuf {
        ovenspring_store::state_dir_in(&self.state_base(), &self.repo)
    }

    /// The isolated directory beside the state directory.
    pub fn isolated(&self) -> PathBuf {
        ovenspring_store::isolated_of(&self.state())
    }

    /// Installs the fake agent as `claude`, `codex`, `opencode` and `agy`.
    pub fn install_fake_agents(&self) {
        std::fs::create_dir_all(&self.fake_bin).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/fake-agent");
        for name in ["claude", "codex", "opencode", "agy"] {
            // Moved in whole, since a test can install them again while an agent starts.
            let draft = self.fake_bin.join(format!("{name}.new"));
            std::fs::copy(&source, &draft).unwrap();
            let mut perms = std::fs::metadata(&draft).unwrap().permissions();
            std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
            std::fs::set_permissions(&draft, perms).unwrap();
            std::fs::rename(draft, self.fake_bin.join(name)).unwrap();
        }
    }

    /// The built executable with this environment's HOME, state, cache and PATH.
    pub fn ovenspring(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ovenspring"));
        let path = format!(
            "{}:{}",
            self.fake_bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        cmd.args(args)
            .current_dir(&self.repo)
            .env("HOME", &self.home)
            .env("OVENSPRING_STATE_HOME", self.state_base())
            .env("FAKE_AGENT_RECORD", &self.records)
            .env("PATH", path)
            .env_remove("CODEX_HOME")
            // A test run inside a factory launch would otherwise pass that launch on.
            .env_remove(ovenspring_store::LAUNCH_ENV);
        cmd
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.ovenspring(args).output().unwrap()
    }

    /// Every launch the fake agents recorded, oldest first.
    pub fn records(&self) -> Vec<serde_json::Value> {
        let Ok(entries) = std::fs::read_dir(&self.records) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
        files.sort();
        files
            .iter()
            .map(|f| serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap())
            .collect()
    }
}

/// A person commits `path` on `branch` from the main checkout and pushes it to `origin`.
pub fn push_as_person(env: &Env, branch: &str, path: &str, content: &str) -> String {
    git(&env.repo, &["fetch", "-q", "origin", branch]);
    git(&env.repo, &["checkout", "-q", "-B", "person", "FETCH_HEAD"]);
    std::fs::create_dir_all(env.repo.join(path).parent().unwrap()).unwrap();
    std::fs::write(env.repo.join(path), content).unwrap();
    git(&env.repo, &["add", path]);
    git(
        &env.repo,
        &[
            "-c",
            "user.name=dev",
            "-c",
            "user.email=dev@example.com",
            "commit",
            "-q",
            "-m",
            "A person's change",
        ],
    );
    git(
        &env.repo,
        &["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")],
    );
    git(&env.repo, &["rev-parse", "HEAD"])
}

pub fn commit_all(repo: &Path, message: &str) {
    git(repo, &["add", "-A"]);
    git(
        repo,
        &[
            "-c",
            "user.name=owner",
            "-c",
            "user.email=owner@example.com",
            "commit",
            "-q",
            "-m",
            message,
        ],
    );
}

/// Kills the child process when dropped, so a failed assertion never leaves a daemon running.
pub struct Running(pub std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        // A child already waited on has ended, and its pid may name another process now.
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = Command::new("kill")
                .args(["-TERM", &self.0.id().to_string()])
                .status();
        }
        let _ = self.0.wait();
    }
}

/// An open item of `step` named `name`, for `issue` or for none, addressed to the step's role.
pub fn item(
    store: &ovenspring_store::Store,
    name: &str,
    step: ovenspring_core::step::Step,
    issue: Option<&str>,
) -> ovenspring_core::item::Item {
    ovenspring_core::item::Item {
        front: ovenspring_core::item::Front {
            step,
            to: step.role(),
            status: ovenspring_core::item::Status::Open,
            issue: issue.map(str::to_owned),
            sprint: None,
            round: None,
            unit: None,
            refs: vec![],
            out: store.output_path(name).display().to_string(),
            prepare: false,
            resume: None,
        },
        body: format!("Work on {step}.\n\n## Result\n"),
    }
}

/// How long a test waits for what it expects before it fails. Only a test that would otherwise
/// hang reaches it, so every wait shares it and none is tuned to a machine's speed. Assumed value:
/// the longest any test waited.
pub const PATIENCE: std::time::Duration = std::time::Duration::from_secs(120);

/// Polls `check` every 100 ms until it is true, or [`PATIENCE`] passes.
pub fn wait_until(mut check: impl FnMut() -> bool) -> bool {
    let deadline = std::time::Instant::now() + PATIENCE;
    while std::time::Instant::now() < deadline {
        if check() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// One test of this binary in a child process. It shares the parent's process group for Ctrl-C
/// and is killed on drop if it has not finished.
pub struct Rerun {
    child: std::process::Child,
    log: PathBuf,
}

impl Rerun {
    fn spawn(test: &str, envs: &[(&str, &Path)], log: PathBuf) -> Rerun {
        let out = std::fs::File::create(&log).unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact", "--nocapture", "--test-threads=1"])
            .envs(envs.iter().copied())
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .spawn()
            .unwrap();
        Rerun { child, log }
    }

    /// Bounds the whole run, including a blocked tick or teardown that cannot check a deadline.
    pub fn run_to_completion(test: &str, envs: &[(&str, &Path)], log: PathBuf) {
        let mut run = Self::spawn(test, envs, log);
        if !wait_until(|| run.child.try_wait().unwrap().is_some()) {
            run.stop();
            panic!(
                "{test} did not finish within {PATIENCE:?}:\n{}",
                run.output()
            );
        }
        let status = run.child.wait().unwrap();
        let output = run.output();
        assert!(
            status.success() && output.contains("1 passed"),
            "{test} ended with {status}:\n{output}"
        );
    }

    /// Runs `test` with `envs` set, its output in a log beside `marker`, and returns once the run
    /// creates `marker`. Fails, with the run's output, when the run ends first or [`PATIENCE`] passes.
    pub fn start(test: &str, envs: &[(&str, &Path)], marker: &Path) -> Rerun {
        let mut run = Self::spawn(test, envs, marker.with_extension("log"));
        let deadline = std::time::Instant::now() + PATIENCE;
        while !marker.exists() {
            if run.child.try_wait().unwrap().is_some() || std::time::Instant::now() > deadline {
                run.stop();
                panic!("the run of {test} did not come up:\n{}", run.output());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        run
    }

    /// Ends the run with SIGINT, as a terminal's Ctrl-C does, and fails unless that signal ended
    /// it: a run that ended on its own proves nothing about an interrupt.
    pub fn interrupt(mut self) {
        let sent = Command::new("kill")
            .args(["-INT", &self.child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success(), "SIGINT not sent:\n{}", self.output());
        let status = self.child.wait().unwrap();
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&status),
            Some(2),
            "the run was not ended by SIGINT ({status}):\n{}",
            self.output()
        );
    }

    fn stop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    fn output(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

impl Drop for Rerun {
    fn drop(&mut self) {
        self.stop();
    }
}

/// An issue in the recorded sprint waits for one approval, so the test controls when it merges.
pub struct Factory {
    pub d: ovenspring_daemon::Daemon,
    pub gh: Arc<fake_github::FakeGitHub>,
    pub channel: Arc<recording::RecordingChannel>,
    pub tracker: Arc<recording::RecordingTracker>,
}

impl Factory {
    pub fn start(
        env: &Env,
        script: serde_json::Map<String, serde_json::Value>,
        delete: Option<ovenspring_daemon::DeleteFolder>,
    ) -> Self {
        env.record_sprint();
        env.add_branch("develop");
        env.script_agents(&serde_json::Value::Object(script));
        let mut gh = scripts::always_passing(env, scripts::requiring_test());
        gh.approvals_required = 1;
        let gh = Arc::new(gh);
        let channel = Arc::new(recording::RecordingChannel::default());
        let tracker = Arc::new(recording::RecordingTracker::default());
        let built = services(gh.clone(), channel.clone(), tracker.clone());
        let d = match delete {
            Some(delete) => daemon_deleting(env, built, QUICK, delete),
            None => daemon(env, built),
        };
        Self {
            d,
            gh,
            channel,
            tracker,
        }
    }
}

/// The daemon built in this process the way `ovenspring daemon` builds it, with the given
/// services, launching the fake agents and the built `ovenspring`.
pub fn daemon(env: &Env, services: ovenspring_daemon::Services) -> ovenspring_daemon::Daemon {
    daemon_timed(env, services, QUICK)
}

/// As [`daemon`], with the given waits.
pub fn daemon_timed(
    env: &Env,
    services: ovenspring_daemon::Services,
    timing: ovenspring_daemon::Timing,
) -> ovenspring_daemon::Daemon {
    daemon_deleting(
        env,
        services,
        timing,
        Arc::new(|folder: &Path| std::fs::remove_dir_all(folder)),
    )
}

/// As [`daemon_timed`], deleting released folders with `delete_folder`.
pub fn daemon_deleting(
    env: &Env,
    services: ovenspring_daemon::Services,
    timing: ovenspring_daemon::Timing,
    delete_folder: ovenspring_daemon::DeleteFolder,
) -> ovenspring_daemon::Daemon {
    let config = ovenspring_core::config::Config::load(&env.repo).unwrap();
    let store = ovenspring_store::Store::open(env.state()).unwrap();
    ovenspring_daemon::Daemon::new(ovenspring_daemon::Parts {
        paths: ovenspring_daemon::Paths {
            repo: env.repo.clone(),
            ovenspring: PathBuf::from(env!("CARGO_BIN_EXE_ovenspring")),
            agent_path: vec![env.fake_bin.clone()],
            home: env.home.clone(),
            codex_home: env.home.join(".codex"),
            dashboard: Some("http://127.0.0.1:7171".to_owned()),
        },
        factory: Some(FACTORY.to_owned()),
        config,
        store,
        codex_user: ovenspring_agents::backend::CodexUserConfig::default(),
        services,
        timing,
        delete_folder,
    })
}

/// Waits short enough for a test: GitHub and the tracker on every tick, a retry after a second,
/// and no wait for review bots unless a test sets one; no reminder within a test unless it sets one.
pub const QUICK: ovenspring_daemon::Timing = ovenspring_daemon::Timing {
    github_poll: std::time::Duration::ZERO,
    tracker_poll: std::time::Duration::ZERO,
    // Longer than any test waits, so only a test about the timeout reaches it.
    filter_timeout: PATIENCE.saturating_mul(2),
    retry_wait: std::time::Duration::from_secs(1),
    bot_pending: std::time::Duration::ZERO,
    bot_absent: std::time::Duration::ZERO,
    remind: std::time::Duration::from_secs(60 * 60),
};

/// Services with the given GitHub and recording channel and tracker.
pub fn services(
    github: Arc<dyn ovenspring_integrations::github::GitHub>,
    channel: Arc<recording::RecordingChannel>,
    tracker: Arc<recording::RecordingTracker>,
) -> ovenspring_daemon::Services {
    ovenspring_daemon::Services {
        github: Some(github),
        channel: Some(channel),
        tracker: Some(linear(tracker)),
        secrets: Vec::new(),
    }
}

/// `tracker` connected as Linear, the tracker the test configuration names.
pub fn linear(tracker: Arc<recording::RecordingTracker>) -> ovenspring_daemon::ConnectedTracker {
    ovenspring_daemon::ConnectedTracker {
        kind: ovenspring_core::config::TrackerKind::Linear,
        client: tracker,
    }
}

impl Env {
    /// Whether the fake agent has entered this assignment's scripted wait.
    pub fn agent_waits_on(&self, issue: &str, step: &str, item: &str) -> bool {
        let path = self.dir.path().join(format!("pids-{issue}-{step}.json"));
        std::fs::read(path).is_ok_and(|bytes| {
            let record: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            record["item"] == format!("{item}.md") && record["agent"].is_number()
        })
    }

    /// Writes the per-step script the fake agents follow.
    pub fn script_agents(&self, script: &serde_json::Value) {
        self.install_fake_agents();
        let root = self.fake_bin.parent().unwrap();
        // Moved in whole, since a test can change the script while agents read it.
        let draft = root.join("agent-script.json.new");
        std::fs::write(&draft, script.to_string()).unwrap();
        std::fs::rename(draft, root.join("agent-script.json")).unwrap();
    }

    /// A tracker issue as the tracker poll writes it.
    pub fn tracker_issue(&self, key: &str, title: &str, body: &str) {
        let dir = self.state().join("sources/issues");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{key}.md")),
            format!("# {key}: {title}\n\n{body}\n"),
        )
        .unwrap();
    }

    /// Adds `branch` at `main`'s head, here and on origin.
    pub fn add_branch(&self, branch: &str) {
        git(&self.repo, &["branch", branch, "main"]);
        git(&self.repo, &["push", "-q", "origin", branch]);
        git(&self.repo, &["fetch", "-q", "origin"]);
    }

    /// Every event logged, oldest first.
    pub fn events(&self) -> Vec<serde_json::Value> {
        std::fs::read_to_string(self.state().join("events.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
}

/// The sprint the tests that put issues on the board themselves begin them in.
pub const SPRINT: &str = "20261101-090000";

/// A new run of `key` in [`SPRINT`], for [`ovenspring_daemon::Daemon::begin_issue`].
pub fn new_issue(
    key: &str,
    title: &str,
    depends_on: Vec<String>,
) -> ovenspring_daemon::issues::IssueRecord {
    ovenspring_daemon::issues::IssueRecord::new(key, title, depends_on, SPRINT)
}

/// The owner cancels `key` from the page of its working record, which names that run.
pub fn request_cancel(store: &ovenspring_store::Store, key: &str, words: &str) {
    let record = ovenspring_daemon::records::issue(store, key)
        .unwrap()
        .unwrap_or_else(|| panic!("{key} has no working record to cancel"));
    ovenspring_daemon::records::request_cancel(store, key, words, &record.begun_at).unwrap();
}

impl Env {
    /// Records [`SPRINT`] as a sprint that ended, so a reader of one sprint's run of an issue (its
    /// page or prototype by `?sprint=`, the latest run of an ended issue) knows its id.
    pub fn record_sprint(&self) {
        let ended = ovenspring_core::sprint::SprintState {
            id: SPRINT.into(),
            stage: ovenspring_core::sprint::SprintStage::Running,
            plan: None,
            review: None,
            agreements_pr: None,
            agreements_url: None,
            agreements_need_approval: false,
            agreements_pushed_at: None,
            started_at: Some("2026-11-01T09:00:00Z".into()),
            ended_at: Some("2026-11-01T18:00:00Z".into()),
            failed: None,
            failure: None,
            resume: None,
            proposed_toward: None,
        };
        ovenspring_store::Store::open(self.state())
            .unwrap()
            .write_record(&format!("sprints/{SPRINT}.json"), &ended)
            .unwrap();
    }

    /// `key`'s record in the history of `sprint`, where its release moved it; read from its path.
    pub fn history(
        &self,
        sprint: &str,
        key: &str,
    ) -> Option<ovenspring_daemon::issues::IssueRecord> {
        ovenspring_store::Store::open(self.state())
            .unwrap()
            .read_record(&format!("history/{sprint}/{key}.json"))
            .unwrap()
    }
}

/// Ticks the daemon until `done` holds, checking `invariant` after every tick. Panics with the
/// event log's tail when [`PATIENCE`] passes first.
pub fn run_until(
    d: &mut ovenspring_daemon::Daemon,
    mut invariant: impl FnMut(&ovenspring_daemon::Daemon),
    mut done: impl FnMut(&ovenspring_daemon::Daemon) -> bool,
) {
    let deadline = std::time::Instant::now() + PATIENCE;
    while std::time::Instant::now() < deadline {
        d.tick().unwrap();
        invariant(d);
        if done(d) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let events: Vec<String> = std::fs::read_to_string(d.store().root().join("events.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    let tail: Vec<String> = events
        .iter()
        .rev()
        .take(25)
        .rev()
        .map(ToString::to_string)
        .collect();
    panic!(
        "not done within {PATIENCE:?}; last events:\n{}",
        tail.join("\n")
    );
}

/// Stops what the test's agents and apps left running, even when the test panics: every process
/// a hanging fake agent recorded, and every app started or still starting under the state
/// directory. Once a drop has begun, no app starts under the root, and none started before
/// outlives the drop of the environment that created it. One reopened on the root leaves the
/// worktrees in place, since the environment that created it drops last and sweeps again.
impl Drop for Env {
    fn drop(&mut self) {
        let mut pids: Vec<String> = Vec::new();
        if let Some(root) = self.fake_bin.parent() {
            for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with("pids-")
                    && let Ok(v) = serde_json::from_str::<serde_json::Value>(
                        &std::fs::read_to_string(e.path()).unwrap_or_default(),
                    )
                {
                    pids.extend(
                        ["agent", "child"]
                            .iter()
                            .filter_map(|k| v[*k].as_u64())
                            .map(|p| p.to_string()),
                    );
                }
            }
        }
        // Every launch's process group, recorded at spawn, even if its agent has not yet
        // written anything.
        for line in std::fs::read_to_string(self.state().join("launches.jsonl"))
            .unwrap_or_default()
            .lines()
        {
            if let Some(pid) = serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|v| v["pid"].as_u64())
            {
                pids.push(format!("-{pid}"));
            }
        }
        for pid in pids {
            kill(&pid);
        }
        let held = self.preempt_apps();
        // A preview worker that reaches its app's lock after these are released finds no worktree
        // to set up or start the app in. Until the worktrees are gone, the locks stay held and
        // their files linked: a removed lock file would let a late worker lock a new one.
        if matches!(self.dir, Root::Created(_)) {
            let worktrees = self.state().join("worktrees");
            let _ = std::fs::remove_dir_all(&worktrees);
            if worktrees.exists() {
                eprintln!(
                    "{} could not be removed; its apps stay locked until the test process ends",
                    worktrees.display()
                );
                std::mem::forget(held);
                return;
            }
        }
        drop(held);
    }
}

impl Env {
    /// Takes the lock of every app the state directory could start, one for each worktree and each
    /// app already there, so no app starts under it from now on: an app that holds the lock is
    /// killed by the group in its `app.pid`, and a start still in its setup is waited for until it
    /// has written that file.
    fn preempt_apps(&self) -> Vec<std::fs::File> {
        let state = self.state();
        let keys: std::collections::BTreeSet<std::ffi::OsString> = ["worktrees", "apps"]
            .iter()
            .flat_map(|dir| std::fs::read_dir(state.join(dir)).into_iter().flatten())
            .flatten()
            .map(|e| e.file_name())
            .collect();
        keys.into_iter()
            .filter_map(|key| preempt_app(&state.join("apps").join(key)))
            .collect()
    }
}

/// The lock of the app in `dir`, taken once nothing else holds it. `App::claim` locks the same
/// file, so a start that comes later finds it held and starts nothing.
fn preempt_app(dir: &Path) -> Option<std::fs::File> {
    std::fs::create_dir_all(dir).ok()?;
    let lock = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("app.lock"))
        .ok()?;
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        let taken = lock.try_lock();
        // Its group, also once the lock is taken, in case an app let go of its standard input.
        if let Ok(pid) = std::fs::read_to_string(dir.join("app.pid")) {
            kill(&format!("-{}", pid.trim()));
        }
        match taken {
            Ok(()) => return Some(lock),
            Err(std::fs::TryLockError::WouldBlock) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => {
                eprintln!("{}: the app's lock was not taken: {e}", dir.display());
                return None;
            }
        }
    }
}

/// Kills `pid`, or the group `-<pid>`. `kill -KILL -- -1` reaches every process this user owns
/// and `-0` the test's own group, so a record a test wrote by hand never names either.
fn kill(pid: &str) {
    if !pid
        .trim_start_matches('-')
        .parse::<u32>()
        .is_ok_and(|n| n > 1)
    {
        return;
    }
    // A process the test already stopped is gone; that is not worth reporting.
    let _ = Command::new("kill")
        .args(["-KILL", "--", pid])
        .stderr(std::process::Stdio::null())
        .status();
}

/// A release host that answers every request with `tag` as the latest release.
struct ReleaseHost(String);

impl ovenspring_integrations::http::Transport for ReleaseHost {
    fn send(
        &self,
        _: &ovenspring_integrations::http::Request,
    ) -> Result<ovenspring_integrations::http::Response, ovenspring_integrations::http::HttpError>
    {
        Ok(ovenspring_integrations::http::Response {
            status: 200,
            headers: Vec::new(),
            body: serde_json::json!({ "tag_name": self.0 }).to_string().into(),
        })
    }
}

/// Where a dashboard reads versions: `executable` as the installed Oven Spring, and `tag` as the
/// latest release.
pub fn versions(executable: PathBuf, tag: &str) -> ovenspring_server::version::Sources {
    ovenspring_server::version::Sources {
        executable,
        latest_release: "https://releases.invalid/latest".into(),
        transport: Arc::new(ReleaseHost(tag.to_owned())),
    }
}

/// Versions for a dashboard whose test is about something else: nothing installed, and the
/// running version as the latest release.
pub fn no_new_version() -> ovenspring_server::version::Sources {
    versions(
        PathBuf::from("/nonexistent/ovenspring"),
        concat!("v", env!("CARGO_PKG_VERSION")),
    )
}
