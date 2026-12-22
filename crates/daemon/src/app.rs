//! The product running from an issue's worktree: its own port and data directory, started on
//! demand with the repository's `[app]` commands, so issues in parallel never share a server.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, TryLockError};
use std::net::{TcpListener, TcpStream};
use std::ops::RangeInclusive;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, symlink};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use ovenspring_core::config::AppConfig;
use ovenspring_integrations::http::{Method, Request, Transport as _, Ureq};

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
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// How long a start waits for a running app to answer after its setup: Playwright's default wait
/// for a web server. An app that exits ends the wait at once.
pub const READY_WAIT: Duration = Duration::from_secs(60);

/// How long a stopped app has to end before it is killed: `docker stop`'s default.
const STOP_GRACE: Duration = Duration::from_secs(10);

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
        self.dir().join("app.lock")
    }

    /// The issue's port, chosen from the ports free at that moment and kept until a start finds
    /// something other than this app answering on it.
    pub fn port(&self) -> std::io::Result<u16> {
        let file = self.dir().join("port");
        if let Some(port) = fs::read_to_string(&file)
            .ok()
            .and_then(|s| s.trim().parse().ok())
        {
            return Ok(port);
        }
        fs::create_dir_all(self.dir())?;
        let port = free_port(&HashSet::new())?;
        fs::write(&file, format!("{port}\n"))?;
        Ok(port)
    }

    /// `PORT` and `OVENSPRING_DATA_DIR` for the app and for commands run against it.
    pub fn env(&self) -> std::io::Result<Vec<(String, String)>> {
        let data = self.data_dir();
        fs::create_dir_all(&data)?;
        Ok(vec![
            ("PORT".into(), self.port()?.to_string()),
            ("OVENSPRING_DATA_DIR".into(), data.display().to_string()),
        ])
    }

    fn shell(&self, script: &str) -> std::io::Result<Command> {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(script)
            .current_dir(self.worktree)
            .envs(self.env()?);
        Ok(cmd)
    }

    /// Whether the app still runs: it holds the lock on `app.lock`, its standard input, until its
    /// last process ends. Not read from the pid, because an agent's sandbox refuses `ps` and signals.
    fn running(&self) -> std::io::Result<bool> {
        lock_held(&self.lock_path())
    }

    /// The lock a new start hands to the app, or `None` while something holds it.
    fn claim(&self) -> std::io::Result<Option<File>> {
        fs::create_dir_all(self.dir())?;
        let lock = File::create(self.lock_path())?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// Starts the app unless it already runs and answers, and waits until it does. Returns its
    /// port, which is another one when something other than this app answers on the kept port.
    ///
    /// It launches only after taking the lock, not after probing it: a child forked while a probe
    /// holds the lock keeps it until that child execs.
    pub fn start(&self, wait: Duration) -> Result<u16, AppError> {
        let start = self
            .config
            .start
            .as_deref()
            .ok_or(AppError::NotConfigured("start"))?;
        let deadline = Instant::now() + wait;
        let port = loop {
            let claims = PortClaims::lock()?;
            if let Some(lock) = self.claim()? {
                let port = claims.assign(self)?;
                drop(claims);
                self.launch(start, lock)?;
                break port;
            }
            let port = self.port()?;
            drop(claims);
            if self.ready(port) {
                return Ok(port);
            }
            if Instant::now() >= deadline {
                return Err(self.not_ready(port, wait));
            }
            std::thread::sleep(Duration::from_millis(200));
        };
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
            std::thread::sleep(Duration::from_millis(200));
        }
        Err(self.not_ready(port, wait))
    }

    fn launch(&self, start: &str, lock: File) -> Result<(), AppError> {
        self.setup()?;
        let log = File::create(self.log_path())?;
        let spawned = self
            .shell(start)?
            .stdin(lock)
            .stdout(log.try_clone()?)
            .stderr(log)
            .process_group(0)
            .spawn()?;
        fs::write(self.pid_path(), format!("{}\n", spawned.id()))?;
        Ok(())
    }

    fn not_ready(&self, port: u16, wait: Duration) -> AppError {
        AppError::NotReady {
            probe: self.probe(port),
            seconds: wait.as_secs(),
            tail: tail(&self.log_path()),
        }
    }

    fn setup(&self) -> Result<(), AppError> {
        let Some(setup) = self.config.setup.as_deref() else {
            return Ok(());
        };
        let out = self.shell(setup)?.stdin(Stdio::null()).output()?;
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

    /// Stops the app and everything it started. Returns whether one was running.
    pub fn stop(&self) -> Result<bool, AppError> {
        if !self.running()? {
            let _ = fs::remove_file(self.pid_path());
            return Ok(false);
        }
        let pid = fs::read_to_string(self.pid_path())?;
        let pid = pid
            .trim()
            .parse()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        stop_group(pid);
        fs::remove_file(self.pid_path())?;
        Ok(true)
    }

    /// Runs `command` in the worktree with the app's environment, starting the app first when
    /// `app.start` is set.
    pub fn run(&self, command: &[String], wait: Duration) -> Result<ExitStatus, AppError> {
        if self.config.start.is_some() {
            self.start(wait)?;
        }
        let (program, args) = command
            .split_first()
            .ok_or_else(|| std::io::Error::other("no command given after `--`"))?;
        Ok(Command::new(program)
            .args(args)
            .current_dir(self.worktree)
            .envs(self.env()?)
            .status()?)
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

/// All state directories of the same user share loopback. Each port claim points at the
/// existing app lock, held during setup and then by the app itself, even if its caller exits.
struct PortClaims {
    dir: PathBuf,
    _lock: File,
}

impl PortClaims {
    fn lock() -> std::io::Result<Self> {
        let uid = rustix::process::geteuid().as_raw();
        let dir = Path::new("/tmp").join(format!("ovenspring-ports-{uid}"));
        match fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let meta = fs::symlink_metadata(&dir)?;
        if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
            return Err(std::io::Error::other(
                "port claim directory must be private",
            ));
        }
        let lock = File::open(&dir)?;
        lock.lock()?;
        Ok(Self { dir, _lock: lock })
    }

    fn assign(&self, app: &App<'_>) -> std::io::Result<u16> {
        let owner = app.lock_path().canonicalize()?;
        let mut occupied = HashSet::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let other = fs::read_link(entry.path())?;
            // Another sandbox may own a claim whose state we cannot read.
            if other != owner && lock_held(&other).unwrap_or(true) {
                occupied.insert(entry.file_name());
            } else {
                fs::remove_file(entry.path())?;
            }
        }
        let kept = app.port()?;
        let port = if kept != 0 && !claimed(&occupied, kept) && is_free(kept) {
            kept
        } else {
            free_port(&occupied)?
        };
        fs::write(app.dir().join("port"), format!("{port}\n"))?;
        symlink(owner, self.dir.join(port.to_string()))?;
        Ok(port)
    }
}

/// Below the ports the system hands out for port 0 (from 32768 on Linux, 49152 on macOS), so no
/// other server can take an app's port before its readiness probe. The start, 20000, is assumed.
pub const APP_PORTS: RangeInclusive<u16> = 20000..=32767;

fn free_port(occupied: &HashSet<OsString>) -> std::io::Result<u16> {
    let mut ports = APP_PORTS;
    ports
        .find(|&port| !claimed(occupied, port) && is_free(port))
        .ok_or_else(|| {
            std::io::Error::other(format!(
                "no port from {} to {} is free for the app",
                APP_PORTS.start(),
                APP_PORTS.end()
            ))
        })
}

fn claimed(occupied: &HashSet<OsString>, port: u16) -> bool {
    occupied.contains(OsStr::new(&port.to_string()))
}

/// Whether no server has `port`. Binding alone does not tell: macOS lets 127.0.0.1 be bound beside
/// a server listening on every address, which would then answer the app's readiness probe.
fn is_free(port: u16) -> bool {
    let addr = ("127.0.0.1", port);
    TcpListener::bind(addr).is_ok() && TcpStream::connect(addr).is_err()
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

    #[test]
    fn a_start_while_another_process_briefly_holds_the_lock_starts_the_app_once_it_is_free() {
        let state = tempfile::tempdir().unwrap();
        let worktree = state.path().join("worktree");
        fs::create_dir_all(&worktree).unwrap();
        let config = AppConfig {
            setup: None,
            start: Some(format!(
                r#"echo up > "$OVENSPRING_DATA_DIR/up"; exec python3 "{SERVE}" "$PORT" "$OVENSPRING_DATA_DIR" {}"#,
                std::process::id()
            )),
            ready: Some("http://127.0.0.1:$PORT/up".into()),
            nothing_to_run: false,
        };
        let app = App {
            state: state.path(),
            issue: "ACME-1",
            worktree: &worktree,
            config: &config,
        };
        fs::create_dir_all(app.dir()).unwrap();
        // Stands in for a probe's lock that a forked child inherited.
        let inherited = File::create(app.lock_path()).unwrap();
        inherited.try_lock_shared().unwrap();
        // A start that meets a held lock looks up the app's port to probe it.
        let started = std::thread::scope(|scope| {
            let start = scope.spawn(|| app.start(Duration::from_secs(120)));
            let deadline = Instant::now() + Duration::from_secs(120);
            while !app.dir().join("port").exists()
                && Instant::now() < deadline
                && !start.is_finished()
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            let probed = app.dir().join("port").exists();
            drop(inherited);
            let started = start.join().unwrap();
            assert!(
                probed,
                "the start looked up the port while the lock was held"
            );
            started
        });

        let answered = started
            .as_ref()
            .is_ok_and(|&port| TcpStream::connect(("127.0.0.1", port)).is_ok());
        app.stop().unwrap();
        assert!(answered, "{started:?}");
    }

    #[test]
    fn a_start_leaves_a_kept_port_where_a_server_on_every_address_answers() {
        let other = TcpListener::bind(("0.0.0.0", 0)).unwrap();
        let taken = other.local_addr().unwrap().port();
        let state = tempfile::tempdir().unwrap();
        let config = AppConfig {
            setup: None,
            start: Some(format!(
                r#"exec python3 "{SERVE}" "$PORT" "$OVENSPRING_DATA_DIR" {}"#,
                std::process::id()
            )),
            ready: None,
            nothing_to_run: false,
        };
        let app = App {
            state: state.path(),
            issue: "ACME-1",
            worktree: state.path(),
            config: &config,
        };
        fs::create_dir_all(app.dir()).unwrap();
        fs::write(app.dir().join("port"), format!("{taken}\n")).unwrap();

        let started = app.start(Duration::from_secs(120));

        app.stop().unwrap();
        assert!(
            started.as_ref().is_ok_and(|&port| port != taken),
            "{started:?} beside a server on {taken}"
        );
    }
}
