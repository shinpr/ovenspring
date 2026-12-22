//! The product and the tests running from an issue's worktree: the ports reserved for the issue and
//! its own data directory, with the product started on demand by the repository's `[app]` commands,
//! so issues in parallel never share a server.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, TryLockError};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::ops::RangeInclusive;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, symlink};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

pub use ovenspring_core::config::APP_PORTS;
use ovenspring_core::config::AppConfig;
use ovenspring_integrations::http::{Method, Request, Transport as _, Ureq};
use ovenspring_store::Store;
use serde::Deserialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("`app.{0}` is not set in .ovenspring/config.toml")]
    NotConfigured(&'static str),
    #[error("`app.setup` failed ({status}); its output ends with:\n{tail}")]
    Setup { status: ExitStatus, tail: String },
    #[error("the app exited before it was ready; its log ends with:\n{tail}")]
    Exited { tail: String },
    #[error("the app did not answer {probe} within {seconds}s; its log ends with:\n{tail}")]
    NotReady {
        probe: String,
        seconds: u64,
        tail: String,
    },
    #[error("{0} has no usable ports reserved; issues get theirs when they start")]
    NoPorts(String),
    #[error("another program is using port {0}, which is reserved for this app; stop it and retry")]
    Occupied(u16),
    #[error("reading the issue's record: {0}")]
    Record(String),
    #[error("the product still runs after it was told to stop")]
    StillRuns,
    #[error("stopping the product of {issue}: {source}")]
    Retire {
        issue: String,
        source: Box<AppError>,
    },
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// How long a start waits for a running app to answer after its setup: Playwright's default wait
/// for a web server. An app that exits ends the wait at once.
pub const READY_WAIT: Duration = Duration::from_secs(60);

/// How long a stopped app has to end before it is killed: `docker stop`'s default.
const STOP_GRACE: Duration = Duration::from_secs(10);

const APP_LOCK: &str = "app.lock";

/// How long a port may still look taken after it was let go of. Assumed: far longer than a fork
/// takes to exec.
const LET_GO: Duration = Duration::from_secs(1);

/// How long a server on loopback may take to accept a connection before its port counts as taken.
/// Assumed: far longer than loopback takes to accept or refuse one.
const PROBE_WAIT: Duration = Duration::from_millis(250);

/// How long a start waits before it looks again.
const POLL: Duration = Duration::from_millis(200);

/// Records its own pid, `$$`, and becomes the product: `$1` is `app.pid`, `$2` is `app.start`. The
/// product never runs unrecorded, and a start whose record fails leaves no process to kill, which
/// an agent's sandbox would refuse.
const RECORDED_START: &str = r#"echo "$$" > "$1" && exec sh -c "$2""#;

pub struct App<'a> {
    pub state: &'a Path,
    pub issue: &'a str,
    pub worktree: &'a Path,
    pub config: &'a AppConfig,
}

impl App<'_> {
    fn dir(&self) -> PathBuf {
        self.state.join("apps").join(self.issue)
    }

    pub fn data_dir(&self) -> PathBuf {
        self.dir().join("data")
    }

    pub fn log_path(&self) -> PathBuf {
        self.dir().join("app.log")
    }

    fn pid_path(&self) -> PathBuf {
        self.dir().join("app.pid")
    }

    fn lock_path(&self) -> PathBuf {
        self.dir().join(APP_LOCK)
    }

    /// The ports reserved for the issue when it started.
    fn ports(&self) -> Result<Vec<u16>, AppError> {
        let record = Store::open(self.state)
            .map_err(crate::DaemonError::from)
            .and_then(|store| crate::records::live_issue(&store, self.issue))
            .map_err(|e| AppError::Record(e.to_string()))?;
        record
            .map(|r| r.ports)
            .filter(|ports| {
                ports.is_sorted_by(|a, b| a < b) && ports.iter().all(|p| APP_PORTS.contains(p))
            })
            .filter(|ports| !ports.is_empty())
            .ok_or_else(|| AppError::NoPorts(self.issue.to_owned()))
    }

    /// The first port, which is the product's.
    fn primary(&self, ports: &[u16]) -> Result<u16, AppError> {
        ports
            .first()
            .copied()
            .ok_or_else(|| AppError::NoPorts(self.issue.to_owned()))
    }

    /// `PORT`, `OVENSPRING_PORTS` and `OVENSPRING_DATA_DIR` for the app and for commands run
    /// against it.
    fn env(&self, ports: &[u16]) -> Result<[(&'static str, String); 3], AppError> {
        let data = self.data_dir();
        fs::create_dir_all(&data)?;
        let list: Vec<String> = ports.iter().map(u16::to_string).collect();
        Ok([
            ("PORT", self.primary(ports)?.to_string()),
            ("OVENSPRING_PORTS", list.join(",")),
            ("OVENSPRING_DATA_DIR", data.display().to_string()),
        ])
    }

    fn shell(&self, script: &str, ports: &[u16]) -> Result<Command, AppError> {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(script)
            .current_dir(self.worktree)
            .envs(self.env(ports)?);
        Ok(cmd)
    }

    /// Whether the app still runs: it holds the lock on `app.lock`, its standard input, until its
    /// last process ends. Not read from the pid, because an agent's sandbox refuses `ps` and signals.
    fn running(&self) -> std::io::Result<bool> {
        lock_held(&self.lock_path())
    }

    /// The lock a new start hands to the app, or `None` while something holds it. The pid an app
    /// that ended left behind goes with it, so while the lock is held a pid is that of its holder.
    fn claim(&self) -> std::io::Result<Option<File>> {
        fs::create_dir_all(self.dir())?;
        let lock = locked(File::create(self.lock_path())?)?;
        if lock.is_some() {
            match fs::remove_file(self.pid_path()) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                Ok(()) | Err(_) => {}
            }
        }
        Ok(lock)
    }

    /// Starts the app unless it already runs and answers, and waits until it does. Returns its
    /// port, the first of the issue's.
    pub fn start(&self, wait: Duration) -> Result<u16, AppError> {
        self.start_on(&self.ports()?, wait)
    }

    /// It launches only after taking the lock, not after probing it: a child forked while a probe
    /// holds the lock keeps it until that child execs.
    fn start_on(&self, ports: &[u16], wait: Duration) -> Result<u16, AppError> {
        let port = self.primary(ports)?;
        let deadline = Instant::now() + wait;
        loop {
            if let Some(lock) = self.claim()? {
                return self.launch(ports, lock, wait);
            }
            // Something else may answer on the port. A probe's lock fails the claim too, with no app
            // running, and another start has the lock before it has launched the app.
            if self.ready(port) && self.running()? && self.pid_path().exists() {
                return Ok(port);
            }
            if Instant::now() >= deadline {
                return Err(self.not_ready(port, wait));
            }
            std::thread::sleep(POLL);
        }
    }

    /// Starts the app once outside any issue, on ports of its own for as long as it runs, waits
    /// until it answers, and stops it.
    pub(crate) fn check(&self, wait: Duration) -> Result<u16, AppError> {
        self.check_in(&PortPool::account()?, wait)
    }

    fn check_in(&self, pool: &PortPool, wait: Duration) -> Result<u16, AppError> {
        let _ = self.stop();
        let result = self
            .claim_with_ports(pool, wait)
            .and_then(|(lock, ports)| self.launch(&ports, lock, wait));
        let _ = self.stop();
        result
    }

    /// The app's lock, with ports from `pool` that stay claimed while the lock is held.
    fn claim_with_ports(
        &self,
        pool: &PortPool,
        wait: Duration,
    ) -> Result<(File, Vec<u16>), AppError> {
        let deadline = Instant::now() + wait;
        loop {
            let claims = pool.lock()?;
            if let Some(lock) = self.claim()? {
                let owner = self.lock_path().canonicalize()?;
                let ports = claims.reserve(&owner, self.config.port_count)?;
                return Ok((lock, ports));
            }
            // Not held while waiting, which would keep every issue from starting.
            drop(claims);
            if Instant::now() >= deadline {
                return Err(std::io::Error::other("another start of the app has not ended").into());
            }
            std::thread::sleep(POLL);
        }
    }

    /// Launches the app, handing it `lock`, and waits until it answers.
    fn launch(&self, ports: &[u16], lock: File, wait: Duration) -> Result<u16, AppError> {
        let start = self
            .config
            .start
            .as_deref()
            .ok_or(AppError::NotConfigured("start"))?;
        let port = self.primary(ports)?;
        unoccupied(port)?;
        if let Some(setup) = self.config.setup.as_deref() {
            self.setup(setup, ports)?;
            unoccupied(port)?;
        }
        let log = File::create(self.log_path())?;
        self.shell(RECORDED_START, ports)?
            .arg("sh")
            .arg(self.pid_path())
            .arg(start)
            .stdin(lock)
            .stdout(log.try_clone()?)
            .stderr(log)
            .process_group(0)
            .spawn()?;
        // Liveness first: once the app has ended, whatever answers on the port is not this app.
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            if !self.running()? {
                return Err(AppError::Exited {
                    tail: tail(&self.log_path()),
                });
            }
            if self.ready(port) {
                return Ok(port);
            }
            std::thread::sleep(POLL);
        }
        Err(self.not_ready(port, wait))
    }

    fn not_ready(&self, port: u16, wait: Duration) -> AppError {
        AppError::NotReady {
            probe: self.probe(port),
            seconds: wait.as_secs(),
            tail: tail(&self.log_path()),
        }
    }

    fn setup(&self, setup: &str, ports: &[u16]) -> Result<(), AppError> {
        let out = self.shell(setup, ports)?.stdin(Stdio::null()).output()?;
        if out.status.success() {
            return Ok(());
        }
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        Err(AppError::Setup {
            status: out.status,
            tail: last_lines(&text, 30),
        })
    }

    /// Stops the app and everything it started. Returns whether one was running. The pid stays for
    /// the next start to remove: by now it may be that of an app started since.
    pub fn stop(&self) -> Result<bool, AppError> {
        if !self.running()? {
            return Ok(false);
        }
        stop_group(self.recorded_group()?);
        Ok(true)
    }

    /// The process group `app.pid` names. 0 and 1 are refused: a signal to those groups reaches
    /// the caller's own processes or every process.
    fn recorded_group(&self) -> std::io::Result<u32> {
        let pid = fs::read_to_string(self.pid_path())?;
        pid.trim()
            .parse::<i32>()
            .ok()
            .filter(|pid| *pid > 1)
            .and_then(|pid| u32::try_from(pid).ok())
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "app.pid does not name a process group",
                )
            })
    }

    /// Stops the app when it runs, and fails unless its last process has ended and its port is
    /// free. Both are needed: a process left could bind the port again, and the lock says nothing
    /// of the port.
    fn retire(&self) -> Result<(), AppError> {
        if !self.running()? {
            return Ok(());
        }
        let port = self.primary(&self.ports()?)?;
        match self.recorded_group() {
            Ok(group) => stop_group(group),
            Err(e) if self.running()? => return Err(e.into()),
            // It ended by itself meanwhile.
            Err(_) => return Ok(()),
        }
        if !let_go(|| Ok(!self.running()?))? {
            return Err(AppError::StillRuns);
        }
        unoccupied(port)
    }

    /// `command`, to run in the worktree with the app's environment, once the app answers when
    /// `app.start` is set.
    pub fn prepare_command(&self, command: &[String], wait: Duration) -> Result<Command, AppError> {
        let ports = self.ports()?;
        if self.config.start.is_some() {
            self.start_on(&ports, wait)?;
        }
        let (program, args) = command
            .split_first()
            .ok_or_else(|| std::io::Error::other("no command given after `--`"))?;
        let mut prepared = Command::new(program);
        prepared
            .args(args)
            .current_dir(self.worktree)
            .envs(self.env(&ports)?);
        Ok(prepared)
    }

    fn probe(&self, port: u16) -> String {
        self.config.ready.as_deref().map_or_else(
            || format!("127.0.0.1:{port}"),
            |r| r.replace("$PORT", &port.to_string()),
        )
    }

    fn ready(&self, port: u16) -> bool {
        match self.config.ready.as_deref() {
            Some(url) => http_ok(&url.replace("$PORT", &port.to_string())),
            None => TcpStream::connect(("127.0.0.1", port)).is_ok(),
        }
    }
}

/// The directory whose lock orders the starts of issues' products against a change to nothing to
/// run.
fn apps_dir(state: &Path) -> std::io::Result<File> {
    let dir = state.join("apps");
    fs::create_dir_all(&dir)?;
    File::open(dir)
}

/// Taken before reading whether the product starts and held until it answers, so
/// [`retire_products`] never misses a product about to start. Starts share it.
pub fn share_starts(state: &Path) -> std::io::Result<File> {
    let starts = apps_dir(state)?;
    starts.lock_shared()?;
    Ok(starts)
}

/// Stops the product of every issue in progress, started with `config`, and returns the lock that
/// keeps any from starting: hold it until the configuration says there is nothing to run.
pub fn retire_products(store: &Store, config: &AppConfig) -> Result<File, AppError> {
    let deadline = Instant::now() + READY_WAIT;
    let starts = loop {
        if let Some(starts) = locked(apps_dir(store.root())?)? {
            break starts;
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::other("a start of a product has not ended").into());
        }
        std::thread::sleep(POLL);
    };
    let issues = crate::records::issues(store).map_err(|e| AppError::Record(e.to_string()))?;
    for record in issues {
        // An issue not yet started has no ports, and so no product.
        if record.flow.stage.has_ended() || record.ports.is_empty() {
            continue;
        }
        let issue = record.key();
        App {
            state: store.root(),
            issue,
            worktree: &store.worktree(issue),
            config,
        }
        .retire()
        .map_err(|e| AppError::Retire {
            issue: issue.to_owned(),
            source: Box::new(e),
        })?;
    }
    Ok(starts)
}

fn lock_held(path: &Path) -> std::io::Result<bool> {
    let lock = match File::open(path) {
        Ok(lock) => lock,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    match lock.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// `file` once this takes its exclusive lock, or `None` while something else has it.
fn locked(file: File) -> std::io::Result<Option<File>> {
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// The ports the state directories of one user share, since they share loopback. Each claimed port
/// is a link, named by its number, to what holds it: the working record of an issue, for as long as
/// the record lists the port, or the lock of an app started outside any issue, while it is held.
pub struct PortPool {
    dir: PathBuf,
    range: RangeInclusive<u16>,
}

impl PortPool {
    /// The user's one pool. It is found from the account, not the environment, so daemons run with
    /// different homes or state directories still share it, and it outlasts a restart.
    pub fn account() -> std::io::Result<Self> {
        let user = nix::unistd::User::from_uid(nix::unistd::Uid::effective())?;
        let home = user
            .map(|u| u.dir)
            .filter(|dir| dir.is_absolute())
            .ok_or_else(|| std::io::Error::other("this user's account has no home directory"))?;
        Ok(Self::under(&home))
    }

    fn under(home: &Path) -> Self {
        let state = if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".local/state"
        };
        Self {
            dir: home.join(state).join("ovenspring/ports"),
            range: APP_PORTS,
        }
    }

    /// Keeps every other selection out until the claims are dropped.
    pub fn lock(&self) -> std::io::Result<PortClaims<'_>> {
        if let Some(parent) = self.dir.parent() {
            fs::create_dir_all(parent)?;
        }
        match fs::DirBuilder::new().mode(0o700).create(&self.dir) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
            Ok(()) | Err(_) => {}
        }
        let meta = fs::symlink_metadata(&self.dir)?;
        let uid = rustix::process::geteuid().as_raw();
        if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
            return Err(std::io::Error::other(format!(
                "{} must be a folder only its user can open",
                self.dir.display()
            )));
        }
        let lock = File::open(&self.dir)?;
        lock.lock()?;
        Ok(PortClaims {
            pool: self,
            _lock: lock,
        })
    }
}

pub struct PortClaims<'a> {
    pool: &'a PortPool,
    _lock: File,
}

impl PortClaims<'_> {
    /// Claims `count` free ports for `owner`, an absolute path to its record or lock, replacing any
    /// claim it has. The claims of a record hold once it is saved with the ports.
    pub fn reserve(&self, owner: &Path, count: u32) -> std::io::Result<Vec<u16>> {
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        let range = &self.pool.range;
        let too_few = || {
            std::io::Error::other(format!(
                "{count} ports are needed, and fewer are free from {} to {}",
                range.start(),
                range.end()
            ))
        };
        let claimed = self.claimed_by_others(owner)?;
        // Counted down so that a refusal comes as soon as it is certain: every other start waits
        // while the ports are probed.
        let mut spare = range.len().checked_sub(count).ok_or_else(too_few)?;
        let mut ports = Vec::new();
        for port in range.clone() {
            if ports.len() == count {
                break;
            }
            if !claimed.contains(&port) && is_free(port) {
                ports.push(port);
            } else {
                spare = spare.checked_sub(1).ok_or_else(too_few)?;
            }
        }
        for port in &ports {
            symlink(owner, self.pool.dir.join(port.to_string()))?;
        }
        Ok(ports)
    }

    /// The ports something other than `owner` holds; the links of every other claim are removed.
    fn claimed_by_others(&self, owner: &Path) -> std::io::Result<HashSet<u16>> {
        let mut claimed = HashSet::new();
        let mut records = HashMap::new();
        for entry in fs::read_dir(&self.pool.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(port) = name.to_str().and_then(|n| n.parse::<u16>().ok()) else {
                continue;
            };
            let holder = fs::read_link(entry.path())?;
            let held = if holder == owner {
                false
            } else if holder.file_name() == Some(APP_LOCK.as_ref()) {
                // Another sandbox may own a claim whose state we cannot read.
                lock_held(&holder).unwrap_or(true)
            } else {
                records
                    .entry(holder)
                    .or_insert_with_key(|record| recorded_ports(record))
                    .as_ref()
                    .is_none_or(|ports: &Vec<u16>| ports.contains(&port))
            };
            if held {
                claimed.insert(port);
            } else {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(claimed)
    }
}

/// The ports the working record at `path` lists, none when it is gone; `None` when it cannot be
/// read, so what it holds is not known.
fn recorded_ports(path: &Path) -> Option<Vec<u16>> {
    #[derive(Deserialize)]
    struct Recorded {
        #[serde(default)]
        ports: Vec<u16>,
    }
    match fs::read(path) {
        Ok(text) => serde_json::from_slice(&text)
            .ok()
            .map(|r: Recorded| r.ports),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
        Err(_) => None,
    }
}

/// Whether no server has `port`. Binding alone does not tell: macOS lets 127.0.0.1 be bound beside
/// a server listening on every address, which would then answer the app's readiness probe. It comes
/// second, since a child forked meanwhile keeps what is bound here for a moment, and a connection
/// that meets it as it closes fails as if there were no server. A server too busy to accept leaves
/// a connection unanswered, so one that times out means the port is taken.
fn is_free(port: u16) -> bool {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let unserved = TcpStream::connect_timeout(&addr, PROBE_WAIT)
        .is_err_and(|e| e.kind() != std::io::ErrorKind::TimedOut);
    unserved && TcpListener::bind(addr).is_ok()
}

/// Fails when a server has `port` and keeps it. A port just let go of can still look taken: a child
/// forked while a probe or an ended app had it open keeps it until that child execs or ends.
fn unoccupied(port: u16) -> Result<(), AppError> {
    if let_go(|| Ok(is_free(port)))? {
        Ok(())
    } else {
        Err(AppError::Occupied(port))
    }
}

/// Whether `free` comes to hold within [`LET_GO`].
fn let_go(free: impl Fn() -> std::io::Result<bool>) -> std::io::Result<bool> {
    let deadline = Instant::now() + LET_GO;
    while !free()? {
        if Instant::now() >= deadline {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(true)
}

/// Whether a GET of `url` answers 2xx or 3xx.
fn http_ok(url: &str) -> bool {
    let request = Request {
        method: Method::Get,
        url: url.to_owned(),
        headers: vec![],
        body: None,
        raw: None,
        limit: None,
    };
    Ureq::new()
        .send(&request)
        .is_ok_and(|r| (200..400).contains(&r.status))
}

/// Whether `pid` runs. An exited child its parent has not reaped yet (a zombie) does not.
pub fn alive(pid: u32) -> bool {
    Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| {
            let stat = String::from_utf8_lossy(&o.stdout);
            o.status.success() && !stat.trim().is_empty() && !stat.trim_start().starts_with('Z')
        })
}

/// What `ps` says of a pid: the process's start time while it runs, which a reused pid does not
/// share. `ps` prints it in the caller's timezone and locale, so it runs in UTC and the C locale:
/// a daemon restarted under another environment reads the same string for the same process.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Started {
    At(String),
    /// No process has the pid, or only an exited one its parent has not reaped (a zombie).
    Ended,
    /// `ps` could not be run or failed otherwise: whether the process runs is not known.
    Unknown,
}

pub(crate) fn started(pid: u32) -> Started {
    let Ok(o) = Command::new("ps")
        .args(["-o", "stat=", "-o", "lstart=", "-p", &pid.to_string()])
        .env("TZ", "UTC0")
        .env("LC_ALL", "C")
        .output()
    else {
        return Started::Unknown;
    };
    let out = String::from_utf8_lossy(&o.stdout);
    let out = out.trim();
    // `ps` exits with 1 and prints nothing when no process matches. It also exits with 1 and no
    // output when it fails, even after finding the process, but then it names the failure on
    // stderr: only a silent exit says the process is gone.
    if out.is_empty() {
        return if o.status.code() == Some(1) && o.stderr.is_empty() {
            Started::Ended
        } else {
            Started::Unknown
        };
    }
    if !o.status.success() {
        return Started::Unknown;
    }
    match out.split_once(char::is_whitespace) {
        Some((stat, _)) if stat.starts_with('Z') => Started::Ended,
        Some((_, lstart)) => Started::At(lstart.trim().to_owned()),
        None => Started::Unknown,
    }
}

/// Sends TERM to the process group led by `pid`, then KILL if it is still there after
/// [`STOP_GRACE`].
pub(crate) fn stop_group(pid: u32) {
    let group = format!("-{pid}");
    let _ = Command::new("kill")
        .args(["-TERM", "--", &group])
        .stderr(Stdio::null())
        .status();
    let deadline = Instant::now() + STOP_GRACE;
    while Instant::now() < deadline && alive(pid) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = Command::new("kill")
        .args(["-KILL", "--", &group])
        .stderr(Stdio::null())
        .status();
}

fn tail(path: &Path) -> String {
    last_lines(&fs::read_to_string(path).unwrap_or_default(), 30)
}

fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .get(lines.len().saturating_sub(n)..)
        .unwrap_or_default()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exited_child_not_yet_reaped_has_ended_and_a_running_one_has_its_start_time() {
        let mut running = Command::new("sleep").arg("30").spawn().unwrap();
        let mut exited = Command::new("true").spawn().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while started(exited.id()) != Started::Ended && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }

        let of_exited = started(exited.id());
        let of_running = started(running.id());

        assert_eq!(of_exited, Started::Ended, "a zombie does not run");
        assert!(
            matches!(of_running, Started::At(ref at) if !at.is_empty()),
            "{of_running:?}"
        );
        running.kill().unwrap();
        running.wait().unwrap();
        exited.wait().unwrap();
    }

    #[test]
    fn a_ps_that_fails_without_output_leaves_whether_the_process_runs_unknown() {
        // `ps` refuses a pid beyond the system's range with exit status 1, no output and an
        // error on stderr, the same shape as a lookup that fails after finding the process.
        let refused = started(u32::MAX);

        assert_eq!(refused, Started::Unknown);
    }

    const SERVE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../cli/tests/support/serve");

    const PATIENCE: Duration = Duration::from_secs(120);

    fn wait_until(mut check: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + PATIENCE;
        while Instant::now() < deadline {
            if check() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    /// What `attempt` gives once it succeeds. A child another test forks while a port is probed
    /// keeps that port for a moment, which a pool with none to spare cannot pass over.
    fn soon<T, E: std::fmt::Debug>(mut attempt: impl FnMut() -> Result<T, E>) -> T {
        let mut last = attempt();
        wait_until(|| {
            if last.is_err() {
                last = attempt();
            }
            last.is_ok()
        });
        last.unwrap()
    }

    fn record_of(state: &Path) -> PathBuf {
        state.canonicalize().unwrap().join("issues/ACME-1.json")
    }

    /// Starts ACME-1 under `state` as the daemon does: its record is saved with ports from `pool`
    /// while the pool is locked.
    fn begin(state: &Path, pool: &PortPool, count: u32) -> Vec<u16> {
        let claims = pool.lock().unwrap();
        let mut record =
            crate::issues::IssueRecord::new("ACME-1", "Export", vec![], "20261101-090000");
        record.ports = soon(|| claims.reserve(&record_of(state), count));
        let store = Store::open(state).unwrap();
        store.write_record("issues/ACME-1.json", &record).unwrap();
        record.ports
    }

    fn recorded(state: &Path) -> Vec<u16> {
        recorded_ports(&record_of(state)).unwrap()
    }

    fn overlap(some: &[u16], others: &[u16]) -> usize {
        some.iter().filter(|port| others.contains(port)).count()
    }

    /// An `app.setup` that waits for `during_setup` to let it go on.
    fn held_setup() -> String {
        let test = std::process::id();
        format!(
            "touch reserved; while [ ! -e go ]; do kill -0 {test} 2>/dev/null || exit 1; sleep 0.1; done"
        )
    }

    /// The port `check` answered on, and what `act` gave while its `held_setup` ran: its ports are
    /// claimed then, and none is bound. The setup is let go even when `act` does not end, since
    /// `act` may be waiting for a lock the check holds.
    fn during_setup<T: Send>(
        check: &App<'_>,
        pool: &PortPool,
        act: impl FnOnce() -> T + Send,
    ) -> (u16, T) {
        std::thread::scope(|scope| {
            let checked = scope.spawn(|| soon(|| check.check_in(pool, PATIENCE)));
            let reached = wait_until(|| check.worktree.join("reserved").exists());
            let acting = scope.spawn(act);
            let acted_meanwhile = wait_until(|| acting.is_finished());
            fs::write(check.worktree.join("go"), "").unwrap();
            let acted = acting.join().unwrap();
            let checked = checked.join().unwrap();
            assert!(reached, "the check reached its setup");
            assert!(acted_meanwhile, "the check's setup kept `act` from ending");
            (checked, acted)
        })
    }

    #[test]
    fn a_start_while_another_process_briefly_holds_the_lock_starts_the_app_once_it_is_free() {
        let state = tempfile::tempdir().unwrap();
        begin(state.path(), &PortPool::account().unwrap(), 1);
        let config = AppConfig {
            start: Some(format!(
                r#"echo up > "$OVENSPRING_DATA_DIR/up"; exec python3 "{SERVE}" "$PORT" "$OVENSPRING_DATA_DIR" {}"#,
                std::process::id()
            )),
            ready: Some("http://127.0.0.1:$PORT/up".into()),
            ..AppConfig::default()
        };
        let app = App {
            state: state.path(),
            issue: "ACME-1",
            worktree: state.path(),
            config: &config,
        };
        fs::create_dir_all(app.dir()).unwrap();
        // Stands in for a probe's lock that a forked child inherited.
        let inherited = File::create(app.lock_path()).unwrap();
        inherited.try_lock_shared().unwrap();
        let started = std::thread::scope(|scope| {
            let start = scope.spawn(|| app.start(PATIENCE));
            std::thread::sleep(2 * POLL);
            let waits = !start.is_finished();
            drop(inherited);
            let started = start.join().unwrap();
            assert!(waits, "the start met the held lock: {started:?}");
            started
        });

        let answered = started
            .as_ref()
            .is_ok_and(|&port| TcpStream::connect(("127.0.0.1", port)).is_ok());
        app.stop().unwrap();
        assert!(answered, "{started:?}");
    }

    #[test]
    fn ports_reserved_but_not_yet_bound_stay_reserved_for_another_state_root_until_the_issue_ends()
    {
        const POOL: u16 = 8;
        let dirs = tempfile::tempdir().unwrap();
        let [home, a, b, checkout] = ["home", "a", "b", "checkout"].map(|name| {
            let dir = dirs.path().join(name);
            fs::create_dir(&dir).unwrap();
            dir
        });
        // Outside APP_PORTS, where tests running beside this one probe for ports of their own.
        // Begun at a place of this process's own, since another run of this test does the same.
        let own = usize::try_from(std::process::id()).unwrap() % 1000;
        let first = (10_000..APP_PORTS.start() - POOL)
            .step_by(usize::from(POOL))
            .cycle()
            .skip(own)
            .take(1000)
            .find(|&first| (first..first + POOL).all(is_free))
            .unwrap();
        // Opened again for each use, as by another daemon: only what is on disk is shared.
        let pool = || PortPool {
            range: first..=first + POOL - 1,
            ..PortPool::under(&home)
        };
        let links = || fs::read_dir(pool().dir).unwrap().count();

        let of_a = begin(&a, &pool(), 2);
        let of_b = begin(&b, &pool(), 2);

        assert_eq!((of_a.len(), of_b.len()), (2, 2));
        assert_eq!(overlap(&of_a, &of_b), 0, "{of_a:?} {of_b:?}");
        assert_eq!(recorded(&a), of_a);
        let state = if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".local/state"
        };
        for port in &of_a {
            let link = home.join(state).join(format!("ovenspring/ports/{port}"));
            assert_eq!(fs::read_link(link).unwrap(), record_of(&a));
        }

        let test = std::process::id();
        let config = AppConfig {
            setup: Some(held_setup()),
            start: Some(format!(
                r#"echo "$OVENSPRING_PORTS" > given; exec python3 "{SERVE}" "$PORT" . {test}"#
            )),
            port_count: 3,
            ..AppConfig::default()
        };
        let check = App {
            state: &b,
            issue: "setup",
            worktree: &checkout,
            config: &config,
        };
        // This owner never saves a record.
        let unsaved = dirs.path().join("issues/unsaved.json");
        let (checked, competing) = during_setup(&check, &pool(), || {
            pool().lock().and_then(|claims| claims.reserve(&unsaved, 2))
        });
        let refused = competing.unwrap_err().to_string();
        assert!(refused.contains("2 ports are needed"), "{refused}");
        let of_check: Vec<u16> = fs::read_to_string(checkout.join("given"))
            .unwrap()
            .trim()
            .split(',')
            .map(|port| port.parse().unwrap())
            .collect();
        assert_eq!((of_check.len(), of_check[0]), (3, checked));
        assert_eq!(
            overlap(&of_check, &[of_a.clone(), of_b.clone()].concat()),
            0
        );

        // Four are left, the check's three among them.
        let again = soon(|| pool().lock().unwrap().reserve(&unsaved, 3));
        assert!(overlap(&again, &of_check) >= 2, "{again:?} {of_check:?}");

        let refused = pool().lock().unwrap().reserve(&record_of(&b), 7);
        let refused = refused.unwrap_err().to_string();
        assert!(refused.contains("7 ports are needed"), "{refused}");
        begin(&b, &pool(), 2);
        assert_eq!(
            links(),
            4,
            "no link of a refused, unsaved or ended owner is left"
        );

        fs::remove_file(record_of(&a)).unwrap();
        let after = soon(|| pool().lock().unwrap().reserve(&unsaved, 5));
        assert!(overlap(&after, &of_a) >= 1, "{after:?} {of_a:?}");
        assert_eq!(overlap(&after, &recorded(&b)), 0);
    }

    #[test]
    fn a_port_whose_server_has_stopped_accepting_is_passed_over_without_a_long_wait() {
        const MOST_QUEUED: usize = 1000;
        let dirs = tempfile::tempdir().unwrap();
        // On every address, where macOS lets 127.0.0.1 be bound beside it.
        let stalled = TcpListener::bind(("0.0.0.0", 0)).unwrap();
        let port = stalled.local_addr().unwrap().port();
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let mut queued = Vec::new();
        while let Ok(waiting) = TcpStream::connect_timeout(&addr, Duration::from_secs(1)) {
            queued.push(waiting);
            assert!(queued.len() < MOST_QUEUED, "the accept queue never filled");
        }
        let pool = PortPool {
            range: port..=port,
            ..PortPool::under(dirs.path())
        };
        let claims = pool.lock().unwrap();

        let began = Instant::now();
        let refused = claims.reserve(&dirs.path().join("ACME-1.json"), 1);
        let took = began.elapsed();

        assert!(refused.is_err(), "{refused:?}");
        // The system's own limit on an unanswered connection is longer.
        assert!(took < Duration::from_secs(5), "{took:?}");
    }

    #[test]
    fn a_record_that_cannot_be_read_keeps_its_ports() {
        let dirs = tempfile::tempdir().unwrap();
        let pool = PortPool::under(dirs.path());
        let port = 10_000;
        let record = dirs.path().join("ACME-1.json");
        fs::write(&record, "{ cut sh").unwrap();
        let claims = pool.lock().unwrap();
        symlink(&record, pool.dir.join(port.to_string())).unwrap();

        let claimed = claims
            .claimed_by_others(&dirs.path().join("other"))
            .unwrap();

        assert_eq!(claimed, HashSet::from([port]));
    }

    #[test]
    fn every_daemon_of_a_user_finds_the_same_pool_whatever_its_environment_says() {
        const NAME: &str =
            "app::tests::every_daemon_of_a_user_finds_the_same_pool_whatever_its_environment_says";
        const CHILD: &str = "OVENSPRING_TEST_POOL";
        if std::env::var_os(CHILD).is_some() {
            println!("pool={}", PortPool::account().unwrap().dir.display());
            return;
        }
        let account = Command::new("python3")
            .args([
                "-c",
                "import os, pwd; print(pwd.getpwuid(os.geteuid()).pw_dir)",
            ])
            .output()
            .unwrap();
        let home = String::from_utf8(account.stdout).unwrap();
        let elsewhere = tempfile::tempdir().unwrap();

        let child = Command::new(std::env::current_exe().unwrap())
            .args([NAME, "--exact", "--nocapture"])
            .env(CHILD, "1")
            .env("HOME", elsewhere.path())
            .env("XDG_STATE_HOME", elsewhere.path())
            .env("OVENSPRING_STATE_HOME", elsewhere.path())
            .env("TMPDIR", elsewhere.path())
            .output()
            .unwrap();

        let expected = PortPool::under(Path::new(home.trim())).dir;
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(
            said.contains(&format!("pool={}\n", expected.display())),
            "{said}"
        );
    }

    /// ACME-1 with a server of someone else's on its port, on every address.
    fn beside_another_server(state: &Path) -> (AppConfig, Vec<u16>, TcpListener) {
        let ports = begin(state, &PortPool::account().unwrap(), 1);
        let other = soon(|| TcpListener::bind(("0.0.0.0", ports[0])));
        let config = AppConfig {
            setup: Some("touch setup-ran".into()),
            start: Some("touch start-ran; sleep 1".into()),
            ..AppConfig::default()
        };
        (config, ports, other)
    }

    fn assert_nothing_ran(state: &Path) {
        for ran in ["setup-ran", "start-ran", "command-ran"] {
            assert!(!state.join(ran).exists(), "{ran}");
        }
    }

    #[test]
    fn a_start_refuses_a_port_another_server_has_and_runs_nothing() {
        let state = tempfile::tempdir().unwrap();
        let (config, ports, _other) = beside_another_server(state.path());
        let app = App {
            state: state.path(),
            issue: "ACME-1",
            worktree: state.path(),
            config: &config,
        };
        let command = ["touch".to_owned(), "command-ran".to_owned()];

        let refused = app.prepare_command(&command, PATIENCE);

        assert!(
            matches!(refused, Err(AppError::Occupied(port)) if port == ports[0]),
            "{refused:?}"
        );
        assert_nothing_ran(state.path());
        assert_eq!(recorded(state.path()), ports);
    }

    #[test]
    fn a_start_that_has_not_launched_the_product_yet_is_not_taken_for_it() {
        let state = tempfile::tempdir().unwrap();
        let (config, _ports, _other) = beside_another_server(state.path());
        let app = App {
            state: state.path(),
            issue: "ACME-1",
            worktree: state.path(),
            config: &config,
        };
        fs::create_dir_all(app.dir()).unwrap();
        // Left by an app that ended by itself.
        fs::write(app.pid_path(), "1\n").unwrap();
        let _held = app.claim().unwrap().unwrap();
        let command = ["touch".to_owned(), "command-ran".to_owned()];

        let ended = app.prepare_command(&command, Duration::from_millis(500));

        assert!(matches!(ended, Err(AppError::NotReady { .. })), "{ended:?}");
        assert_nothing_ran(state.path());
    }

    #[test]
    fn a_probe_of_an_ended_products_lock_is_not_taken_for_the_product() {
        let state = tempfile::tempdir().unwrap();
        let (config, ports, _other) = beside_another_server(state.path());
        let app = App {
            state: state.path(),
            issue: "ACME-1",
            worktree: state.path(),
            config: &config,
        };
        fs::create_dir_all(app.dir()).unwrap();
        fs::write(app.pid_path(), "1\n").unwrap();
        let probe = File::create(app.lock_path()).unwrap();
        probe.try_lock_shared().unwrap();
        let command = ["touch".to_owned(), "command-ran".to_owned()];

        let ended = app.prepare_command(&command, Duration::from_millis(500));

        assert!(matches!(ended, Err(AppError::NotReady { .. })), "{ended:?}");
        assert_nothing_ran(state.path());
        assert_eq!(recorded(state.path()), ports);
    }
}
