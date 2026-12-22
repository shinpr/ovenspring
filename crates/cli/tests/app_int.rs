//! `ovenspring app run` (an agent's command in its worktree -> the issue's app on its port ->
//! the command's result).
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

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ovenspring_core::config::Config;
use ovenspring_core::flow::Stage;
use ovenspring_core::item::Status;
use ovenspring_core::step::Step;
use ovenspring_store::Store;
use support::Env;
use support::dashboard::Dashboard;

fn app() -> String {
    let start = support::serve("\"$OVENSPRING_DATA_DIR\"");
    format!(
        "\n[app]\nstart = {}\nready = \"http://127.0.0.1:$PORT/\"\n",
        serde_json::to_string(&start).unwrap()
    )
}

/// Fetches `/` from the app on `$PORT` and prints the status and the ports it was given.
const PROBE: &str = "import os, urllib.request; print(urllib.request.urlopen('http://127.0.0.1:' + os.environ['PORT'] + '/').status, os.environ['PORT'], os.environ['OVENSPRING_PORTS'])";

fn file_item(store: &Store, name: &str, issue: &str) {
    let mut item = support::item(store, name, Step::Implement, Some(issue));
    item.front.status = Status::Doing;
    store.file_item(name, &item).unwrap();
}

fn in_worktree(
    env: &Env,
    worktree: &Path,
    launch: Option<&str>,
    args: &[&str],
) -> std::process::Output {
    let mut cmd = env.ovenspring(args);
    cmd.current_dir(worktree.join("src"));
    match launch {
        Some(l) => cmd.env(ovenspring_store::LAUNCH_ENV, l),
        None => cmd.env_remove(ovenspring_store::LAUNCH_ENV),
    };
    cmd.output().unwrap()
}

#[test]
fn an_agent_runs_its_check_against_its_own_issues_app() {
    let env = Env::new();
    env.configure(&app());
    begun(&env, &["ACME-1"]);
    let (worktree, launch) = agent_of(&env, "ACME-1");
    let recorded = env.ports("ACME-1");
    assert_eq!(recorded.len(), 1, "one port without a `port_count`");

    let out = in_worktree(
        &env,
        &worktree,
        Some(&launch),
        &["app", "run", "--", "python3", "-c", PROBE],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("200 {0} {0}", recorded[0])
    );

    let out = in_worktree(
        &env,
        &worktree,
        Some(&launch),
        &["app", "run", "--", "sh", "-c", "exit 7"],
    );
    assert_eq!(out.status.code(), Some(7), "the command's own exit status");
    let pid = app_pid(&env);
    assert!(ovenspring_daemon::app::alive(pid));

    drop(env);

    assert!(
        support::wait_until(|| !ovenspring_daemon::app::alive(pid)),
        "the app outlived its test"
    );
}

#[test]
fn only_a_launch_of_the_issue_runs_its_app() {
    let env = Env::new();
    env.configure(&app());
    let state = env.state();
    let store = Store::open(&state).unwrap();
    let worktree =
        ovenspring_daemon::worktree::ensure(&env.repo, &store, "ACME-1", "main").unwrap();
    std::fs::create_dir_all(worktree.join("src")).unwrap();
    file_item(&store, "20261121-120000-implement-ACME-2", "ACME-2");

    for (launch, says) in [
        (None, "is for factory launches"),
        (
            Some("20261121-120000-implement-ACME-2"),
            "is not an item of ACME-1",
        ),
        (
            Some("20261121-120000-implement-ACME-9"),
            "not an active item",
        ),
    ] {
        let out = in_worktree(&env, &worktree, launch, &["app", "run", "--", "true"]);
        assert!(!out.status.success());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(says), "{err}");
    }
    assert!(
        !state.join("apps/ACME-1/app.pid").exists(),
        "no app was started"
    );
}

#[test]
fn the_daemons_stop_ends_the_apps_it_started() {
    let env = Env::new();
    let pid = started_app(&env);
    assert!(ovenspring_daemon::app::alive(pid));
    let mut d = support::daemon(
        &env,
        support::services(
            std::sync::Arc::new(support::scripts::always_passing(
                &env,
                support::scripts::requiring_test(),
            )),
            std::sync::Arc::new(support::recording::RecordingChannel::default()),
            std::sync::Arc::new(support::recording::RecordingTracker::default()),
        ),
    );

    d.stop_launches();

    assert!(support::wait_until(|| !ovenspring_daemon::app::alive(pid)));
}

/// Where the interrupted run of the test below keeps its environment.
const ROOT: &str = "APP_INT_ROOT";

#[test]
fn an_app_started_by_an_interrupted_test_ends_once_that_test_is_gone() {
    const TEST: &str = "an_app_started_by_an_interrupted_test_ends_once_that_test_is_gone";
    if let Ok(root) = std::env::var(ROOT) {
        let env = Env::reopen(Path::new(&root));
        started_app(&env);
        std::fs::write(env.dir.path().join("app-up"), "").unwrap();
        // The outer run interrupts this one long before the sleep ends.
        std::thread::sleep(std::time::Duration::from_secs(120));
        return;
    }
    let env = Env::new();
    let run = support::Rerun::start(
        TEST,
        &[(ROOT, env.dir.path())],
        &env.dir.path().join("app-up"),
    );
    let pid = app_pid(&env);
    assert!(ovenspring_daemon::app::alive(pid));

    run.interrupt();

    assert!(
        support::wait_until(|| !ovenspring_daemon::app::alive(pid)),
        "the app outlived its interrupted test"
    );
}

/// A daemon that has started `keys`, each held in its first step by an agent that hangs.
fn begun(env: &Env, keys: &[&str]) -> ovenspring_daemon::Daemon {
    env.script_agents(&serde_json::json!({"requirements": [{"hang": true}]}));
    let mut d = support::daemon(
        env,
        support::services(
            std::sync::Arc::new(support::scripts::always_passing(
                env,
                support::scripts::requiring_test(),
            )),
            std::sync::Arc::new(support::recording::RecordingChannel::default()),
            std::sync::Arc::new(support::recording::RecordingTracker::default()),
        ),
    );
    begin(&mut d, keys);
    d
}

fn begin(d: &mut ovenspring_daemon::Daemon, keys: &[&str]) {
    for key in keys {
        d.begin_issue(&support::new_issue(key, "Export", vec![]))
            .unwrap();
    }
    support::run_until(
        d,
        |_| {},
        |d| {
            keys.iter()
                .all(|key| d.issue(key).unwrap().unwrap().flow.stage != Stage::Queued)
        },
    );
}

/// The worktree of `key` and a launch working in it, for `ovenspring app run`.
fn agent_of(env: &Env, key: &str) -> (PathBuf, String) {
    let store = Store::open(env.state()).unwrap();
    let worktree = ovenspring_daemon::worktree::ensure(&env.repo, &store, key, "main").unwrap();
    std::fs::create_dir_all(worktree.join("src")).unwrap();
    let launch = format!("20261121-120000-implement-{key}");
    file_item(&store, &launch, key);
    (worktree, launch)
}

/// `servers <key> <first slot> <gates>`: a test run that starts a server on each supplied port
/// from `<first slot>` on, each answering `<key>:<slot>`, and prints what every slot answers. It
/// writes the ports it was given to `<gates>/<key>.env`, binds none before `<gates>/open` exists,
/// and fetches and closes only while the servers of both ACME-1 and ACME-2 are up.
const SERVERS: &str = r#"
import http.server, os, sys, threading, time, urllib.request
key, first, gates = sys.argv[1], int(sys.argv[2]), sys.argv[3]
ports = os.environ["OVENSPRING_PORTS"].split(",")
def tell(name, text=""):
    with open(os.path.join(gates, name + ".new"), "w") as f:
        f.write(text)
    os.rename(f.name, os.path.join(gates, name))
def wait(*names):
    deadline = time.time() + 90
    while not all(os.path.exists(os.path.join(gates, n)) for n in names):
        if time.time() > deadline:
            sys.exit(f"{key} waited too long for {names}")
        time.sleep(0.05)
def serve(slot, port):
    class Answer(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.end_headers()
            self.wfile.write(f"{key}:{slot}".encode())
        def log_message(self, *args):
            pass
    server = http.server.ThreadingHTTPServer(("127.0.0.1", port), Answer)
    threading.Thread(target=server.serve_forever, daemon=True).start()
tell(key + ".env", os.environ["PORT"] + " " + os.environ["OVENSPRING_PORTS"])
wait("open")
for slot, port in enumerate(ports):
    if slot >= first:
        serve(slot, int(port))
tell(key + ".up")
wait("ACME-1.up", "ACME-2.up")
print(*[urllib.request.urlopen(f"http://127.0.0.1:{p}/", timeout=30).read().decode() for p in ports])
tell(key + ".done")
wait("ACME-1.done", "ACME-2.done")
"#;

/// What a child given `ports` sees as `PORT` and `OVENSPRING_PORTS`.
fn supplied(ports: &[u16]) -> String {
    let list: Vec<String> = ports.iter().map(u16::to_string).collect();
    format!("{} {}", ports[0], list.join(","))
}

/// Runs [`SERVERS`] for ACME-1 and ACME-2 at once, each through its own `ovenspring app run`, and
/// checks that each got its recorded ports and reached its own server on every one.
fn assert_each_reaches_its_own_servers(env: &Env, first_slot: &str) {
    let gates = env.dir.path().join("gates");
    std::fs::create_dir_all(&gates).unwrap();
    std::thread::scope(|scope| {
        let runs = ["ACME-1", "ACME-2"].map(|key| {
            let (worktree, launch) = agent_of(env, key);
            let gates = gates.display().to_string();
            let run = scope.spawn(move || {
                let servers = [
                    "app", "run", "--", "python3", "-c", SERVERS, key, first_slot, &gates,
                ];
                in_worktree(env, &worktree, Some(&launch), &servers)
            });
            (key, run)
        });
        let given = |key: &str| std::fs::read_to_string(gates.join(format!("{key}.env")));
        let both = support::wait_until(|| {
            runs.iter().all(|(key, _)| given(key).is_ok())
                || runs.iter().any(|(_, run)| run.is_finished())
        });
        std::fs::write(gates.join("open"), "").unwrap();
        for (key, run) in runs {
            let out = run.join().unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{key}: {err}");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).trim(),
                format!("{key}:0 {key}:1")
            );
            assert_eq!(given(key).unwrap(), supplied(&env.ports(key)));
        }
        assert!(both, "both commands ran before either bound a port");
    });
}

#[test]
fn tests_of_two_issues_run_at_once_each_reach_their_own_servers_on_every_port() {
    let env = Env::new();
    env.configure("\n[app]\nnothing_to_run = true\nport_count = 2\n");
    let mut d = begun(&env, &["ACME-1", "ACME-2"]);
    let first_two = ["ACME-1", "ACME-2"].map(|key| env.ports(key));
    assert_eq!(first_two.each_ref().map(Vec::len), [2, 2]);

    env.set_port_count(1);
    begin(&mut d, &["ACME-3"]);

    let third = env.ports("ACME-3");
    assert_eq!(third.len(), 1, "the count in force when it started");
    let distinct: BTreeSet<u16> = first_two.iter().flatten().chain(&third).copied().collect();
    assert_eq!(distinct.len(), 5, "{first_two:?} {third:?}");

    assert_each_reaches_its_own_servers(&env, "0");

    assert_eq!(["ACME-1", "ACME-2"].map(|key| env.ports(key)), first_two);
}

#[test]
fn a_product_and_its_tests_share_the_issues_ports_and_keep_them_when_the_product_restarts() {
    let env = Env::new();
    let record =
        |by: &str| format!(r#"echo "$PORT $OVENSPRING_PORTS" >> "$OVENSPRING_DATA_DIR/{by}""#);
    let start = format!(
        r#"{}; printf "%s:0" "$(basename "$PWD")" > "$OVENSPRING_DATA_DIR/index.html"; {}"#,
        record("start"),
        support::serve("\"$OVENSPRING_DATA_DIR\"")
    );
    env.configure(&format!(
        "\n[app]\nsetup = {}\nstart = {}\nready = \"http://127.0.0.1:$PORT/\"\nport_count = 2\n",
        serde_json::to_string(&record("setup")).unwrap(),
        serde_json::to_string(&start).unwrap()
    ));
    let d = begun(&env, &["ACME-1", "ACME-2"]);
    let ports = env.ports("ACME-1");

    assert_each_reaches_its_own_servers(&env, "1");

    env.set_port_count(3);
    let first = app_pid(&env);
    let app = ovenspring_daemon::app::App {
        state: d.store().root(),
        issue: "ACME-1",
        worktree: &d.store().worktree("ACME-1"),
        config: &ovenspring_core::config::AppConfig::default(),
    };
    assert!(app.stop().unwrap());
    let out = in_worktree(
        &env,
        &d.store().worktree("ACME-1"),
        Some("20261121-120000-implement-ACME-1"),
        &[
            "app",
            "run",
            "--",
            "sh",
            "-c",
            "echo $PORT $OVENSPRING_PORTS",
        ],
    );

    assert!(out.status.success(), "{out:?}");
    assert_ne!(app_pid(&env), first, "the product started again");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        supplied(&ports)
    );
    for by in ["setup", "start"] {
        let given = std::fs::read_to_string(app.data_dir().join(by)).unwrap();
        assert_eq!(
            given.lines().collect::<Vec<_>>(),
            [supplied(&ports), supplied(&ports)],
            "{by}, at the first start and after the restart"
        );
    }
}

/// Starts ACME-1's app, the `support::serve` one, through `ovenspring app run` as an agent of the
/// issue does, and returns its pid.
fn started_app(env: &Env) -> u32 {
    env.configure(&app());
    begun(env, &["ACME-1"]);
    let (worktree, launch) = agent_of(env, "ACME-1");
    let out = in_worktree(env, &worktree, Some(&launch), &["app", "run", "--", "true"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    app_pid(env)
}

/// The pid ACME-1's app was recorded with when it started.
fn app_pid(env: &Env) -> u32 {
    std::fs::read_to_string(env.state().join("apps/ACME-1/app.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

/// Serves its own marker on `$PORT` and prints what that port then answers and what it was given.
const OWN_SERVER: &str = r#"
import http.server, os, threading, urllib.request
class Answer(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"the-tests-own-server")
    def log_message(self, *args):
        pass
server = http.server.HTTPServer(("127.0.0.1", int(os.environ["PORT"])), Answer)
threading.Thread(target=server.serve_forever, daemon=True).start()
print(urllib.request.urlopen("http://127.0.0.1:" + os.environ["PORT"] + "/", timeout=30).read().decode())
for name in ["PORT", "OVENSPRING_PORTS", "OVENSPRING_DATA_DIR"]:
    print(os.environ[name])
"#;

const PRODUCT: &str = "the-running-product";

/// ACME-1 with its product up through `ovenspring app run`, answering [`PRODUCT`].
fn serving_product(env: &Env) -> (ovenspring_daemon::Daemon, PathBuf, String) {
    let start = format!(
        r#"printf {PRODUCT} > "$OVENSPRING_DATA_DIR/index.html"; {}"#,
        support::serve("\"$OVENSPRING_DATA_DIR\"")
    );
    env.configure(&format!(
        "\n[app]\nstart = {}\nready = \"http://127.0.0.1:$PORT/\"\n",
        serde_json::to_string(&start).unwrap()
    ));
    let d = begun(env, &["ACME-1"]);
    let (worktree, launch) = agent_of(env, "ACME-1");
    let up = in_worktree(env, &worktree, Some(&launch), &["app", "run", "--", "true"]);
    assert!(up.status.success(), "{up:?}");
    assert_eq!(product_body(env), PRODUCT);
    (d, worktree, launch)
}

fn product_body(env: &Env) -> String {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], env.ports("ACME-1")[0]));
    support::http::request(addr, "GET /", None).body
}

#[test]
fn the_first_command_after_saving_nothing_to_run_serves_its_own_tests_on_the_issues_port() {
    let env = Env::new();
    let (_d, worktree, launch) = serving_product(&env);
    let ports = env.ports("ACME-1");
    assert_eq!(ports.len(), 1);
    let product = app_pid(&env);
    let dash = Dashboard::start(&env);

    let saved = dash.put(
        "/api/v1/settings/app",
        &serde_json::json!({"runs": "nothing", "port_count": 4}),
    );
    // Before the command starts: an agent's sandbox can refuse it the signal that stops a product.
    let product_left = ovenspring_daemon::app::alive(product);
    let out = in_worktree(
        &env,
        &worktree,
        Some(&launch),
        &["app", "run", "--", "python3", "-c", OWN_SERVER],
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    assert!(
        !product_left,
        "the product was still running after the save"
    );
    assert!(out.status.success(), "{out:?}");
    let data = env.state().join("apps/ACME-1/data");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .collect::<Vec<_>>(),
        [
            "the-tests-own-server",
            &ports[0].to_string(),
            &ports[0].to_string(),
            data.to_str().unwrap(),
        ]
    );
    assert_eq!(env.ports("ACME-1"), ports);
    let app = Config::load(&env.repo).unwrap().app;
    assert!(app.nothing_to_run && app.start.is_none(), "{app:?}");
    assert_eq!(app.port_count, 4);
}

#[test]
fn nothing_to_run_is_not_saved_while_a_running_product_cannot_be_stopped() {
    let env = Env::new();
    let (d, worktree, _launch) = serving_product(&env);
    let file = env.repo.join(".ovenspring/config.toml");
    let configured = std::fs::read_to_string(&file).unwrap();
    // The product keeps its lock and its port with no recorded process to stop.
    let pid = env.state().join("apps/ACME-1/app.pid");
    let aside = pid.with_extension("aside");
    std::fs::rename(&pid, &aside).unwrap();
    let dash = Dashboard::start(&env);

    let refused = dash.put(
        "/api/v1/settings/app",
        &serde_json::json!({"runs": "nothing", "port_count": 4}),
    );
    let answers = product_body(&env);

    std::fs::rename(&aside, &pid).unwrap();
    let app = ovenspring_daemon::app::App {
        state: d.store().root(),
        issue: "ACME-1",
        worktree: &worktree,
        config: &ovenspring_core::config::AppConfig::default(),
    };
    assert!(app.stop().unwrap());
    assert_eq!(refused.status, 500, "{}", refused.body);
    assert!(
        refused.json()["errors"]["request"].is_string(),
        "{}",
        refused.body
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), configured);
    assert_eq!(answers, PRODUCT);
}

#[test]
fn saving_nothing_to_run_while_a_command_is_starting_the_product_waits_and_then_stops_it() {
    let env = Env::new();
    let go = env.dir.path().join("setup-may-end");
    let setup = format!(
        r#"touch "$OVENSPRING_DATA_DIR/setting-up"; {}"#,
        support::wait_for(&go)
    );
    env.configure(&format!(
        "{}setup = {}\n",
        app(),
        serde_json::to_string(&setup).unwrap()
    ));
    let _d = begun(&env, &["ACME-1"]);
    let (worktree, launch) = agent_of(&env, "ACME-1");
    let dash = Dashboard::start(&env);

    let (command, saved, waited) = std::thread::scope(|scope| {
        let command = scope.spawn(|| {
            in_worktree(
                &env,
                &worktree,
                Some(&launch),
                &["app", "run", "--", "true"],
            )
        });
        let data = env.state().join("apps/ACME-1/data");
        let starting = support::wait_until(|| data.join("setting-up").exists());
        let save = scope.spawn(|| {
            dash.put(
                "/api/v1/settings/app",
                &serde_json::json!({"runs": "nothing", "port_count": 1}),
            )
        });
        std::thread::sleep(std::time::Duration::from_millis(500));
        let waited = starting && !save.is_finished();
        std::fs::write(&go, "").unwrap();
        (command.join().unwrap(), save.join().unwrap(), waited)
    });

    assert!(waited, "the save met the start under way: {}", saved.body);
    assert!(command.status.success(), "{command:?}");
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert!(!ovenspring_daemon::app::alive(app_pid(&env)));
}
