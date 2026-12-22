//! `ovenspring start | stop`, and `ovenspring daemon`, the resident process itself.

use std::fs::{self, File};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use ovenspring_agents::backend;
use ovenspring_core::config::{CONFIG_FILE, Config, TrackerKind};
use ovenspring_daemon::config_tracking::ConfigTracking;
use ovenspring_daemon::{ConnectedTracker, Daemon, Parts, Paths, Services, Timing, slack_place};
use ovenspring_integrations::channel::slack::Slack;
use ovenspring_integrations::channel::{Channel, Place, Unconnected};
use ovenspring_integrations::github::{GitHub, GitHubApi};
use ovenspring_integrations::http::Ureq;
use ovenspring_integrations::tracker::Tracker;
use ovenspring_integrations::tracker::linear::Linear;
use ovenspring_server::settings::{PendingConnections, pending_connections};
use ovenspring_store::credentials::{Credentials, credentials_path};
use ovenspring_store::{Store, isolated_dir_for, state_dir_for};

fn pid_file(repo: &Path) -> PathBuf {
    state_dir_for(repo).join("daemon.pid")
}

/// The lock a running daemon holds for as long as it runs; the operating system releases it when
/// the process ends, however it ends.
fn lock_file(repo: &Path) -> PathBuf {
    state_dir_for(repo).join("daemon.lock")
}

/// The running daemon's pid: there is one while its lock is held. A pid file left by a daemon
/// that ended (a crash, a reboot) names no daemon, whatever process now has that pid.
fn running_pid(repo: &Path) -> Option<u32> {
    if !lock_held(repo) {
        return None;
    }
    fs::read_to_string(pid_file(repo)).ok()?.trim().parse().ok()
}

/// Whether a daemon holds this repository's lock. A daemon that is ending removes its pid file
/// before it lets the lock go, so only the lock says it has ended. The probe takes the lock
/// shared, so probes running together, as status lines polling every second do, never take one
/// another for a daemon.
pub(crate) fn lock_held(repo: &Path) -> bool {
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_file(repo))
        .is_ok_and(|lock| lock.try_lock_shared().is_err())
}

/// How long a starting daemon keeps trying for its lock. A probe ([`lock_held`]) holds it only
/// for the instant it takes to check it, so the lock still taken after this belongs to a daemon.
/// Assumed value: far above a probe's hold, short enough that a second start reports at once.
const LOCK_PATIENCE: Duration = Duration::from_secs(1);

/// Takes the daemon lock at `path`, trying for `patience`, or gives up when another daemon holds
/// it.
fn take_lock(path: &Path, patience: Duration, mut wait: impl FnMut()) -> Result<Option<File>> {
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    let deadline = std::time::Instant::now() + patience;
    while lock.try_lock().is_err() {
        if std::time::Instant::now() >= deadline {
            return Ok(None);
        }
        wait();
    }
    Ok(Some(lock))
}

/// Where a daemon records how to open its dashboard: `{pid, url}`, in the isolated directory. It
/// outlives the daemon, so the next one serves on the same port and the owner's address keeps
/// working.
const DASHBOARD_RECORD: &str = "dashboard.json";

fn dashboard_file(repo: &Path) -> PathBuf {
    isolated_dir_for(repo).join(DASHBOARD_RECORD)
}

/// The port the last dashboard of this repository served on, or 0 for none.
fn last_port(repo: &Path) -> u16 {
    fs::read_to_string(dashboard_file(repo))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|v| {
            let host = v
                .get("url")?
                .as_str()?
                .strip_prefix("http://")?
                .split('/')
                .next()?;
            host.parse::<std::net::SocketAddr>().ok().map(|a| a.port())
        })
        .unwrap_or(0)
}

/// The dashboard address the daemon with `pid` recorded, once it has.
fn dashboard_url(repo: &Path, pid: u32) -> Option<String> {
    let text = fs::read_to_string(dashboard_file(repo)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    (v.get("pid")?.as_u64()? == u64::from(pid))
        .then(|| v.get("url")?.as_str().map(str::to_owned))
        .flatten()
}

/// Opens `url` in the owner's browser; where none can be opened (a remote shell), the message
/// gives the address instead.
fn open_dashboard(url: &str) -> String {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let opened = Command::new(program)
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if opened {
        "The dashboard is open in your browser.".into()
    } else {
        format!("Open the dashboard at {url}")
    }
}

pub fn start(repo: &Path) -> Result<String> {
    if let Some(pid) = running_pid(repo) {
        let url = dashboard_url(repo, pid).with_context(|| {
            format!("Oven Spring runs (pid {pid}) but has no dashboard address")
        })?;
        return Ok(format!(
            "Oven Spring is already running (pid {pid}). {}",
            open_dashboard(&url)
        ));
    }
    let state = state_dir_for(repo);
    fs::create_dir_all(&state).with_context(|| format!("creating {}", state.display()))?;
    let log_path = state.join("daemon.log");
    let log = File::options().create(true).append(true).open(&log_path)?;
    // Earlier daemons appended to the same log; this one's output starts here.
    let output_start = log.metadata()?.len();
    let exe = std::env::current_exe()?;
    let mut child = Command::new(exe)
        .arg("daemon")
        .current_dir(repo)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .process_group(0)
        .spawn()
        .context("starting the daemon")?;
    let pid = child.id();
    // The daemon either serves its dashboard or exits.
    let url = loop {
        if let Some(url) = dashboard_url(repo, pid) {
            break url;
        }
        if let Some(status) = child.try_wait()? {
            bail!(
                "Oven Spring did not start ({status}); its log, {}, ends with:\n{}",
                log_path.display(),
                written_since(&log_path, output_start)
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    Ok(format!(
        "Oven Spring started (pid {pid}). {}",
        open_dashboard(&url)
    ))
}

/// What `path` holds after its first `offset` bytes, or why it could not be read.
fn written_since(path: &Path, offset: u64) -> String {
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|mut file| {
        file.seek(SeekFrom::Start(offset))?;
        file.read_to_end(&mut bytes)
    });
    match read {
        Ok(_) => String::from_utf8_lossy(&bytes).trim_end().to_owned(),
        Err(e) => format!("(the log could not be read: {e})"),
    }
}

pub fn stop(repo: &Path) -> Result<String> {
    let Some(pid) = running_pid(repo) else {
        return Ok("Oven Spring is not running".into());
    };
    let ok = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()?
        .success();
    if !ok {
        bail!("could not stop pid {pid}");
    }
    // The daemon finishes its current pass first; wait for it so `start` can follow at once.
    while lock_held(repo) {
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(format!("Oven Spring stopped (pid {pid})"))
}

/// The resident loop, in the foreground: the dashboard at once, and the factory once the
/// repository has a valid configuration (until then the dashboard opens on setup).
pub fn run(repo: &Path) -> Result<()> {
    let state = state_dir_for(repo);
    let store = Store::open(&state)?;
    let Some(lock) = take_lock(&lock_file(repo), LOCK_PATIENCE, || {
        std::thread::sleep(Duration::from_millis(10));
    })?
    else {
        bail!("Oven Spring already runs in {}", repo.display());
    };
    fs::write(pid_file(repo), format!("{}\n", std::process::id()))?;
    let credentials = credentials_path(repo);
    let (home, codex_home) = homes()?;
    // Read once, at start: on Linux, once the install script has put a new file at this path, the
    // running executable's own path reads as deleted.
    let executable = std::env::current_exe()?;
    let config_tracking = ConfigTracking::default();
    let server = ovenspring_server::start(
        ovenspring_server::Context {
            repo: repo.to_path_buf(),
            store: Store::open(&state)?,
            credentials: credentials.clone(),
            checks: Arc::new(crate::setup_checks::Checks),
            home: home.clone(),
            codex_home: codex_home.clone(),
            version: ovenspring_server::version::Sources {
                executable: executable.clone(),
                latest_release: ovenspring_server::version::LATEST_RELEASE.to_owned(),
                transport: Arc::new(Ureq::new()),
            },
            config_tracking: config_tracking.clone(),
        },
        last_port(repo),
    )
    .context("starting the dashboard")?;
    let record = serde_json::json!({"pid": std::process::id(), "url": server.url()});
    store
        .write_isolated(DASHBOARD_RECORD, &record)
        .context("recording the dashboard address")?;
    eprintln!("ovenspring: dashboard on http://{}", server.addr);
    let paths = Paths {
        repo: repo.to_path_buf(),
        ovenspring: executable,
        agent_path: Vec::new(),
        home,
        codex_home,
        dashboard: Some(format!("http://{}", server.addr)),
    };

    let stop = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&stop))?;
    signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&stop))?;
    let mut resident = Resident {
        repo,
        paths,
        store,
        credentials,
        factory: None,
        refused: String::new(),
        config_tracking,
    };
    while !stop.load(Ordering::Relaxed) {
        resident.turn(&server);
        std::thread::sleep(Duration::from_millis(500));
    }
    if let Some(running) = &mut resident.factory {
        running.daemon.stop_launches();
    }
    // The port is free before the lock says this daemon ended, so a `start` that follows `stop` at
    // once serves at the same address.
    drop(server);
    let _ = fs::remove_file(pid_file(repo));
    drop(lock);
    Ok(())
}

struct Resident<'a> {
    repo: &'a Path,
    paths: Paths,
    store: Store,
    credentials: PathBuf,
    factory: Option<RunningFactory>,
    /// The last reason the factory could not open, printed once.
    refused: String,
    /// The one the dashboard's saves use.
    config_tracking: ConfigTracking,
}

impl Resident<'_> {
    fn turn(&mut self, server: &ovenspring_server::Server) {
        if let Some(running) = &mut self.factory {
            // The settings are applied and the pass runs under one hold of the writer lock, so
            // no pass runs with settings a dashboard save is replacing: while a save holds it,
            // this turn waits, and the next one applies what the save wrote.
            server.try_with_connection_writes(|| {
                if let Err(error) = running.refresh(self.repo, &self.credentials) {
                    eprintln!("ovenspring: {error}");
                }
                if let Err(error) = running.daemon.tick_after_config_reload() {
                    eprintln!("ovenspring: {error}");
                }
            });
        } else if self.repo.join(CONFIG_FILE).exists()
            && let Some(result) = server.try_with_connection_writes(|| {
                RunningFactory::open(
                    &self.paths,
                    &self.store,
                    &self.credentials,
                    self.config_tracking.clone(),
                )
            })
        {
            match result {
                Ok(running) => self.factory = Some(running),
                // The setup screen already shows this reason.
                Err(e) if e.to_string() != self.refused => {
                    self.refused = e.to_string();
                    eprintln!("ovenspring: no work starts: {}", self.refused);
                }
                Err(_) => {}
            }
        }
    }
}

/// The owner's home and Codex home.
fn homes() -> Result<(PathBuf, PathBuf)> {
    let home = PathBuf::from(std::env::var("HOME").context("HOME is not set")?);
    let codex_home =
        std::env::var_os("CODEX_HOME").map_or_else(|| home.join(".codex"), PathBuf::from);
    Ok((home, codex_home))
}

/// The daemon and the connection state that its clients actually use.
struct RunningFactory {
    daemon: Daemon,
    inputs: ConnectionInputs,
    pending: PendingConnections,
    active: ActiveServices,
}

impl RunningFactory {
    fn open(
        paths: &Paths,
        store: &Store,
        credentials: &Path,
        config_tracking: ConfigTracking,
    ) -> Result<Self> {
        let config = Config::load(&paths.repo)?;
        let held = ovenspring_store::credentials::read(credentials)?;
        let connections = connection_inputs(&config, &held);
        let pending = pending_or_withheld(store);
        let codex_user = backend::read_codex_user_config(&paths.codex_home, &paths.home);
        let (services, channel) = services_for(
            &paths.repo,
            store,
            ServiceSnapshot {
                connections: &connections,
                pending,
                previous: None,
            },
        );
        let active_services = ActiveServices::from(&services, channel.clone());
        let mut daemon = Daemon::new(Parts {
            paths: paths.clone(),
            factory: crate::setup_checks::repo_id(&paths.repo)
                .map(|r| format!("{}/{}", r.owner, r.name)),
            config,
            store: Store::open(store.root())?,
            codex_user,
            services,
            timing: Timing::default(),
            delete_folder: Arc::new(|folder: &Path| fs::remove_dir_all(folder)),
        })
        .with_services_place(channel)
        .with_config_tracking(config_tracking);
        daemon.recover()?;
        Ok(Self {
            daemon,
            inputs: connections,
            pending,
            active: active_services,
        })
    }

    fn refresh(&mut self, repo: &Path, credentials: &Path) -> Result<()> {
        let held = ovenspring_store::credentials::read(credentials)?;
        self.daemon.reload_settings()?;
        let connections = connection_inputs(self.daemon.config(), &held);
        let pending = pending_or_withheld(self.daemon.store());
        if self.inputs != connections || self.pending != pending {
            let (services, channel) = services_for(
                repo,
                self.daemon.store(),
                ServiceSnapshot {
                    connections: &connections,
                    pending,
                    previous: Some(&self.active),
                },
            );
            self.active = ActiveServices::from(&services, channel.clone());
            self.daemon.replace_services_for_place(services, channel);
            self.inputs = connections;
            self.pending = pending;
        }
        Ok(())
    }
}

fn pending_or_withheld(store: &Store) -> PendingConnections {
    pending_connections(store).unwrap_or_else(|e| {
        eprintln!("ovenspring: {e}");
        PendingConnections::all()
    })
}

struct ActiveServices {
    channel: Option<Arc<dyn Channel>>,
    channel_target: Option<Place>,
    tracker: Option<ConnectedTracker>,
    secrets: Vec<String>,
}

impl ActiveServices {
    fn from(services: &Services, channel_target: Option<Place>) -> Self {
        Self {
            channel: services.channel.clone(),
            channel_target,
            tracker: services.tracker.clone(),
            secrets: services.secrets.clone(),
        }
    }
}

/// The services for `snapshot`, with the Slack place their listener uses: none while Slack is
/// not chosen, whatever a pending Slack save says, since an unchosen channel is never used; and
/// none while a Slack save of another place than the listener's is pending, so nothing is
/// written in Slack until the services for the new place are built.
fn services_for(
    repo: &Path,
    store: &Store,
    snapshot: ServiceSnapshot<'_>,
) -> (Services, Option<Place>) {
    let connections = snapshot.connections;
    let pending = snapshot.pending;
    let previous = snapshot.previous;
    let (github, gh_token) = github_api(repo, connections.github.as_deref());
    let mut secrets: Vec<_> = [
        &connections.slack_tokens.bot,
        &connections.slack_tokens.app,
        &connections.tracker.api_key,
        &connections.github,
        &gh_token,
    ]
    .into_iter()
    .flatten()
    .cloned()
    .collect();
    if (pending.slack() || pending.tracker())
        && let Some(previous) = previous
    {
        for secret in &previous.secrets {
            if !secrets.contains(secret) {
                secrets.push(secret.clone());
            }
        }
    }
    let (channel, channel_target): (Option<Arc<dyn Channel>>, _) =
        match (&connections.slack_place, previous) {
            // The kept tokens build no client for a Slack the owner did not choose.
            (None, _) => {
                note_slack_unchosen(store);
                (None, None)
            }
            (Some(configured), Some(active))
                if pending.slack() && active.channel_target.as_ref() == Some(configured) =>
            {
                (active.channel.clone(), active.channel_target.clone())
            }
            (Some(_), _) if pending.slack() => (Some(Arc::new(Unconnected)), None),
            (Some(configured), _) => {
                let channel = channel_for(configured, &connections.slack_tokens, store);
                (Some(channel), Some(configured.clone()))
            }
        };
    (
        Services {
            github: github.clone().map(|g| g as Arc<dyn GitHub>),
            channel,
            tracker: if pending.tracker() {
                previous.and_then(|active| active.tracker.clone())
            } else {
                tracker_client(&connections.tracker, github)
            },
            secrets,
        },
        channel_target,
    )
}

#[derive(Clone, Copy)]
struct ServiceSnapshot<'a> {
    connections: &'a ConnectionInputs,
    pending: PendingConnections,
    previous: Option<&'a ActiveServices>,
}

#[derive(Clone, PartialEq, Eq)]
struct SlackTokens {
    bot: Option<String>,
    app: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct TrackerConnection {
    kind: TrackerKind,
    team: Option<String>,
    api_key: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct ConnectionInputs {
    /// The chosen Slack place; none while Slack is not chosen.
    slack_place: Option<Place>,
    /// Read whether or not Slack is chosen, so the daemon keeps masking held tokens.
    slack_tokens: SlackTokens,
    tracker: TrackerConnection,
    github: Option<String>,
}

fn connection_inputs(config: &Config, held: &Credentials) -> ConnectionInputs {
    ConnectionInputs {
        slack_place: slack_place(config),
        slack_tokens: SlackTokens {
            bot: held.slack.bot_token.clone(),
            app: held.slack.app_token.clone(),
        },
        tracker: TrackerConnection {
            kind: config.tracker.kind,
            team: config.tracker.team.clone(),
            api_key: held.linear.api_key.clone(),
        },
        github: held.github.token.clone(),
    }
}

/// The GitHub API for `origin`, with the token setup stored or, when none was entered, the token
/// of the signed-in `gh`.
fn github_api(
    repo: &Path,
    configured: Option<&str>,
) -> (Option<Arc<GitHubApi<Ureq>>>, Option<String>) {
    let Some(id) = crate::setup_checks::repo_id(repo) else {
        return (None, None);
    };
    let Some(token) =
        ovenspring_integrations::github::selected_token(configured.map(str::to_owned))
    else {
        return (None, None);
    };
    let secret = configured.is_none().then(|| token.clone());
    (
        Some(Arc::new(GitHubApi::new(Ureq::new(), id, token))),
        secret,
    )
}

/// The configured tracker: Linear with its stored key, or the repository's GitHub Issues through
/// the GitHub token.
fn tracker_client(
    connection: &TrackerConnection,
    github: Option<Arc<GitHubApi<Ureq>>>,
) -> Option<ConnectedTracker> {
    let kind = connection.kind;
    let client: Arc<dyn Tracker> = match kind {
        TrackerKind::Linear => {
            let token = connection.api_key.clone()?;
            let team = connection.team.clone()?;
            Arc::new(Linear::new(Ureq::new(), token, team))
        }
        TrackerKind::Github => github?,
    };
    Some(ConnectedTracker { kind, client })
}

/// Slack with the stored tokens; without them, decisions wait, recorded as unsent, and the
/// dashboard names the missing connection.
/// Where a Slack listener's reading starts when Slack was not chosen at some point: `{"unchosen":
/// true}` while it is not chosen, then the time it was chosen again, which every later listener
/// keeps as its earliest start, across restarts.
const SLACK_CATCH_UP: &str = "slack-catch-up.json";
const CHOSEN_AGAIN: &str = "chosen_again_unix_microseconds";

/// Records that Slack is not chosen, so no later listener reads what was sent meanwhile.
fn note_slack_unchosen(store: &Store) {
    if let Err(e) = store.write_record(SLACK_CATCH_UP, &serde_json::json!({"unchosen": true})) {
        eprintln!("ovenspring: {e}");
    }
}

/// Where a new Slack listener starts reading what the channel received before it connected: after
/// the factory's last record, and never before Slack was last chosen again, since a message sent
/// while Slack was not chosen answers and commands nothing.
fn catch_up_start(store: &Store) -> Option<i64> {
    let last_record = ovenspring_daemon::records::last_activity(store);
    let chosen_again = match store.read_record::<serde_json::Value>(SLACK_CATCH_UP) {
        Ok(None) => return last_record,
        Ok(Some(record)) => record.get(CHOSEN_AGAIN).and_then(serde_json::Value::as_i64),
        Err(e) => {
            eprintln!("ovenspring: {e}");
            None
        }
    };
    let Some(chosen_again) = chosen_again else {
        // Unchosen until now, or unreadable: this listener is the first since Slack was chosen.
        let now = unix_now_microseconds();
        if let Err(e) = store.write_record(SLACK_CATCH_UP, &serde_json::json!({CHOSEN_AGAIN: now}))
        {
            eprintln!("ovenspring: {e}");
        }
        return Some(now);
    };
    Some(last_record.map_or(chosen_again, |last| last.max(chosen_again)))
}

fn unix_now_microseconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_micros()).unwrap_or(i64::MAX)
        })
}

fn channel_for(place: &Place, tokens: &SlackTokens, store: &Store) -> Arc<dyn Channel> {
    let (Some(bot), Some(app)) = (tokens.bot.clone(), tokens.app.clone()) else {
        return Arc::new(Unconnected);
    };
    let slack = Slack::new(Ureq::new(), bot, place.clone());
    if let Some(start) = catch_up_start(store) {
        slack.catch_up_from(start);
    }
    slack.listen(Arc::new(Ureq::new()), app);
    Arc::new(slack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovenspring_core::config::SlackPlace;

    fn held(path: &Path, shared: bool) -> File {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .unwrap();
        if shared {
            lock.try_lock_shared().unwrap();
        } else {
            lock.try_lock().unwrap();
        }
        lock
    }

    /// How long a test waits before it fails. Only a test that would otherwise hang reaches it.
    /// Assumed value.
    const PATIENCE: Duration = Duration::from_secs(120);

    #[test]
    fn a_daemon_starting_during_a_readers_probe_takes_the_lock_once_the_probe_lets_go() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.lock");
        let mut probe = Some(held(&path, true));

        let taken = take_lock(&path, PATIENCE, || drop(probe.take())).unwrap();

        assert!(probe.is_none(), "the start encountered the held lock");
        assert!(taken.is_some(), "the daemon took the lock");
    }

    #[test]
    fn a_daemon_starting_while_another_daemon_runs_gives_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.lock");
        let _running = held(&path, false);

        let taken = take_lock(&path, Duration::ZERO, || unreachable!()).unwrap();

        assert!(taken.is_none(), "the lock stays with the running daemon");
    }

    #[test]
    fn a_turn_opens_no_factory_while_the_repository_has_no_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        let credentials = dir.path().join("credentials/held.toml");
        let server = ovenspring_server::start(
            ovenspring_server::Context {
                repo: repo.clone(),
                store: Store::open(dir.path().join("state")).unwrap(),
                credentials: credentials.clone(),
                checks: Arc::new(crate::setup_checks::Checks),
                home: dir.path().to_owned(),
                codex_home: dir.path().join("codex"),
                version: ovenspring_server::version::Sources {
                    executable: dir.path().join("ovenspring"),
                    latest_release: String::new(),
                    transport: Arc::new(Ureq::new()),
                },
                config_tracking: ConfigTracking::default(),
            },
            0,
        )
        .unwrap();
        let mut resident = Resident {
            repo: &repo,
            paths: Paths {
                repo: repo.clone(),
                home: dir.path().to_owned(),
                codex_home: dir.path().join("codex"),
                ovenspring: dir.path().join("ovenspring"),
                agent_path: vec![],
                dashboard: None,
            },
            store: Store::open(dir.path().join("state")).unwrap(),
            credentials,
            factory: None,
            refused: String::new(),
            config_tracking: ConfigTracking::default(),
        };

        resident.turn(&server);

        assert!(resident.factory.is_none());
    }

    fn config() -> Config {
        Config::parse(
            r#"
[roles.lead]
cli = "codex"
[roles.executor]
cli = "codex"
[roles.reviewer]
cli = "codex"
[roles.analyzer]
cli = "codex"
[tracker]
kind = "linear"
team = "ACME"
[slack]
channel = "C0123456789"
owners = ["U0123456789"]
[owner]
ways = ["slack"]
"#,
            "config.toml",
        )
        .unwrap()
    }

    fn slack_channel(config: &Config) -> Option<&str> {
        config
            .chosen_slack()
            .and_then(|slack| slack.channel.as_deref())
    }

    fn channel(id: &str) -> Place {
        Place::Channel(id.into())
    }

    #[test]
    fn with_only_the_session_chosen_the_services_have_no_slack_channel_and_still_mask_its_tokens() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let store = Store::open(temp.path().join("state")).unwrap();
        let mut config = config();
        config.owner.ways = [ovenspring_core::config::Way::Session].into();
        let mut held = Credentials::default();
        held.slack.bot_token = Some("xoxb-kept-value".into());
        held.slack.app_token = Some("xapp-kept-value".into());
        let inputs = connection_inputs(&config, &held);
        let previous = ActiveServices {
            channel: Some(Arc::new(Unconnected)),
            channel_target: Some(channel("C0123456789")),
            tracker: None,
            secrets: vec![],
        };
        let pending_slack = PendingConnections::all();

        for (pending, previous) in [
            (PendingConnections::default(), None),
            (pending_slack, Some(&previous)),
        ] {
            let (services, channel_target) = services_for(
                &repo,
                &store,
                ServiceSnapshot {
                    connections: &inputs,
                    pending,
                    previous,
                },
            );

            assert!(
                services.channel.is_none(),
                "no channel (pending Slack: {})",
                pending.slack()
            );
            assert_eq!(channel_target, None, "pending Slack: {}", pending.slack());
            for token in ["xoxb-kept-value", "xapp-kept-value"] {
                assert!(
                    services.secrets.iter().any(|s| s == token),
                    "{token} stays masked (pending Slack: {})",
                    pending.slack()
                );
            }
        }
    }

    #[test]
    fn a_slack_listener_after_slack_is_chosen_again_reads_only_what_came_after() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let store = Store::open(temp.path().join("state")).unwrap();
        ovenspring_daemon::records::event(&store, &serde_json::json!({"event": "resumed"}))
            .unwrap();
        let mut config = config();
        config.owner.ways = [ovenspring_core::config::Way::Session].into();
        let inputs = connection_inputs(&config, &Credentials::default());
        services_for(
            &repo,
            &store,
            ServiceSnapshot {
                connections: &inputs,
                pending: PendingConnections::default(),
                previous: None,
            },
        );
        let chosen_again = unix_now_microseconds();

        let first = catch_up_start(&store).unwrap();
        let after_restart = catch_up_start(&store).unwrap();
        ovenspring_daemon::records::event(&store, &serde_json::json!({"event": "resumed"}))
            .unwrap();
        let newer_record = ovenspring_daemon::records::last_activity(&store).unwrap();
        let later = catch_up_start(&store).unwrap();

        assert!(
            first >= chosen_again,
            "the first listener reads nothing sent while Slack was not chosen"
        );
        assert_eq!(
            after_restart, first,
            "a listener started before any newer record still reads nothing sent while Slack was not chosen"
        );
        assert_eq!(
            later, newer_record,
            "once the factory records something newer, a listener reads from that record"
        );
    }

    #[test]
    fn filter_changes_do_not_rebuild_tracker_or_slack_connections() {
        let mut config = config();
        let held = Credentials::default();
        let original = connection_inputs(&config, &held);

        config.tracker.filter = Some("./filter.sh".into());
        assert!(connection_inputs(&config, &held) == original);

        config.tracker.team = Some("OTHER".into());
        assert!(connection_inputs(&config, &held) != original);
    }

    #[test]
    fn a_change_of_only_the_slack_place_or_its_member_rebuilds_the_slack_connection() {
        let mut config = config();
        let held = Credentials::default();
        let in_the_channel = connection_inputs(&config, &held);

        config.slack.as_mut().unwrap().place = SlackPlace::DirectMessage;
        let with_the_first_member = connection_inputs(&config, &held);
        config.slack.as_mut().unwrap().owners = vec!["U0987654321".into()];
        let with_another_member = connection_inputs(&config, &held);

        assert!(with_the_first_member != in_the_channel);
        assert!(with_another_member != with_the_first_member);
        assert_eq!(
            with_the_first_member.slack_place,
            Some(Place::DirectMessage("U0123456789".into()))
        );
        assert_eq!(
            with_another_member.slack_place,
            Some(Place::DirectMessage("U0987654321".into()))
        );
    }

    #[test]
    fn a_pending_slack_save_of_another_place_gives_unconnected_services_for_no_place() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let store = Store::open(temp.path().join("state")).unwrap();
        let previous_channel: Arc<dyn Channel> = Arc::new(Unconnected);
        let previous = ActiveServices {
            channel: Some(Arc::clone(&previous_channel)),
            channel_target: Some(channel("C0123456789")),
            tracker: None,
            secrets: vec![],
        };
        let mut config = config();
        config.slack.as_mut().unwrap().place = SlackPlace::DirectMessage;
        let mut held = Credentials::default();
        held.slack.bot_token = Some("xoxb-new-value".into());
        held.slack.app_token = Some("xapp-new-value".into());
        let inputs = connection_inputs(&config, &held);

        for previous in [Some(&previous), None] {
            let (services, channel_target) = services_for(
                &repo,
                &store,
                ServiceSnapshot {
                    connections: &inputs,
                    pending: PendingConnections::all(),
                    previous,
                },
            );

            let built = services.channel.unwrap();
            assert!(!Arc::ptr_eq(&built, &previous_channel));
            assert!(!built.connected());
            assert_eq!(channel_target, None);
        }
    }

    #[test]
    fn refresh_applies_new_settings_only_after_credentials_can_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        let file = repo.join(CONFIG_FILE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut settings = config();
        fs::write(&file, settings.to_toml().unwrap()).unwrap();
        let credentials = dir.path().join("credentials/held.toml");
        let mut held = Credentials::default();
        held.linear.api_key = Some("old-linear".into());
        held.slack.bot_token = Some("old-slack".into());
        ovenspring_store::credentials::write(&credentials, &held).unwrap();
        let store = Store::open(dir.path().join("state")).unwrap();
        let paths = Paths {
            repo: repo.clone(),
            home: dir.path().to_owned(),
            codex_home: dir.path().join("codex"),
            ovenspring: dir.path().join("ovenspring"),
            agent_path: vec![],
            dashboard: None,
        };
        let mut factory =
            RunningFactory::open(&paths, &store, &credentials, ConfigTracking::default()).unwrap();
        let tracker_before = factory.active.tracker.as_ref().unwrap().client.clone();

        held.linear.api_key = Some("new-linear".into());
        held.slack.bot_token = Some("new-slack".into());
        settings.slack.as_mut().unwrap().channel = Some("C9999999999".into());
        settings.tracker.team = Some("NEW".into());
        fs::write(file, settings.to_toml().unwrap()).unwrap();
        fs::write(&credentials, "[slack").unwrap();
        assert!(factory.refresh(&repo, &credentials).is_err());
        assert_eq!(slack_channel(factory.daemon.config()), Some("C0123456789"));

        ovenspring_store::credentials::write(&credentials, &held).unwrap();
        factory.refresh(&repo, &credentials).unwrap();

        assert_eq!(slack_channel(factory.daemon.config()), Some("C9999999999"));
        assert!(!Arc::ptr_eq(
            &tracker_before,
            &factory.active.tracker.unwrap().client
        ));
        assert_eq!(factory.active.channel_target, Some(channel("C9999999999")));
        let applied = factory.inputs;
        assert!(
            applied.slack_place == Some(channel("C9999999999"))
                && applied.slack_tokens.bot.as_deref() == Some("new-slack")
        );
        assert!(
            applied.tracker.team.as_deref() == Some("NEW")
                && applied.tracker.api_key.as_deref() == Some("new-linear")
        );
    }

    #[test]
    fn refresh_puts_no_place_in_force_while_the_saved_slack_marker_is_set() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        let file = repo.join(CONFIG_FILE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut settings = config();
        fs::write(&file, settings.to_toml().unwrap()).unwrap();
        let credentials = dir.path().join("credentials/held.toml");
        let mut held = Credentials::default();
        held.slack.bot_token = Some("xoxb-kept".into());
        ovenspring_store::credentials::write(&credentials, &held).unwrap();
        let store = Store::open(dir.path().join("state")).unwrap();
        let paths = Paths {
            repo: repo.clone(),
            home: dir.path().to_owned(),
            codex_home: dir.path().join("codex"),
            ovenspring: dir.path().join("ovenspring"),
            agent_path: vec![],
            dashboard: None,
        };
        let mut factory =
            RunningFactory::open(&paths, &store, &credentials, ConfigTracking::default()).unwrap();
        assert_eq!(
            factory.daemon.place_in_force(),
            Some(&channel("C0123456789"))
        );

        // A Settings save of the direct message: the configuration is written and its pending
        // marker, as the server persists it, is still set.
        let slack = settings.slack.as_mut().unwrap();
        slack.place = SlackPlace::DirectMessage;
        slack.channel = None;
        fs::write(&file, settings.to_toml().unwrap()).unwrap();
        store
            .write_record(
                "connection-save-state.json",
                &serde_json::json!({"slack": true}),
            )
            .unwrap();
        factory.refresh(&repo, &credentials).unwrap();

        assert_eq!(factory.daemon.place_in_force(), None);
        assert_eq!(factory.active.channel_target, None);
        assert!(!factory.active.channel.as_ref().unwrap().connected());

        store.remove_record("connection-save-state.json").unwrap();
        factory.refresh(&repo, &credentials).unwrap();

        let direct = Place::DirectMessage("U0123456789".into());
        assert_eq!(factory.daemon.place_in_force(), Some(&direct));
        assert_eq!(factory.active.channel_target, Some(direct));
    }

    #[test]
    fn interrupted_connection_pairs_keep_the_live_service_instances() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let store = Store::open(temp.path().join("state")).unwrap();
        let previous_channel: Arc<dyn Channel> = Arc::new(Unconnected);
        let previous_tracker = ConnectedTracker {
            kind: TrackerKind::Linear,
            client: Arc::new(Linear::new(
                Ureq::new(),
                "lin_api-old-value".into(),
                "TEAM-OLD".into(),
            )),
        };
        let previous = ActiveServices {
            channel: Some(Arc::clone(&previous_channel)),
            channel_target: Some(channel("C0123456789")),
            tracker: Some(previous_tracker.clone()),
            secrets: vec![
                "xoxb-old-value".into(),
                "xapp-old-value".into(),
                "lin_api-old-value".into(),
            ],
        };
        let mut config = config();
        config.tracker.team = Some("TEAM-NEW".into());
        let mut held = Credentials::default();
        held.slack.bot_token = Some("xoxb-new-value".into());
        held.slack.app_token = Some("xapp-new-value".into());
        held.linear.api_key = Some("lin_api-new-value".into());

        let inputs = connection_inputs(&config, &held);
        let (services, channel_target) = services_for(
            &repo,
            &store,
            ServiceSnapshot {
                connections: &inputs,
                pending: PendingConnections::all(),
                previous: Some(&previous),
            },
        );

        assert!(Arc::ptr_eq(
            services.channel.as_ref().unwrap(),
            &previous_channel
        ));
        assert_eq!(channel_target, Some(channel("C0123456789")));
        let current_tracker = services.tracker.unwrap();
        assert!(Arc::ptr_eq(
            &current_tracker.client,
            &previous_tracker.client
        ));
        for secret in [
            "xoxb-old-value",
            "xapp-old-value",
            "lin_api-old-value",
            "xoxb-new-value",
            "xapp-new-value",
            "lin_api-new-value",
        ] {
            assert_eq!(
                services
                    .secrets
                    .iter()
                    .filter(|candidate| candidate.as_str() == secret)
                    .count(),
                1,
                "the mask set retains each active or pending secret once"
            );
        }

        let (restart_services, _) = services_for(
            &repo,
            &store,
            ServiceSnapshot {
                connections: &inputs,
                pending: PendingConnections::all(),
                previous: None,
            },
        );
        assert!(!restart_services.channel.unwrap().connected());
        assert!(restart_services.tracker.is_none());
    }

    #[test]
    fn github_client_is_built_from_available_credentials_and_the_current_origin() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q", "-b", "main"])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        assert!(
            std::process::Command::new("git")
                .args([
                    "remote",
                    "add",
                    "origin",
                    "https://github.com/acme/storefront.git",
                ])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let mut held = Credentials::default();
        held.github.token = Some("test-token-value".into());
        let inputs = connection_inputs(&config(), &held);

        let (api, secret) = github_api(&repo, inputs.github.as_deref());

        assert!(
            api.is_some(),
            "the configured token and valid origin build a client"
        );
        assert!(
            secret.is_none(),
            "a stored token is already included in held credentials"
        );
    }
}
