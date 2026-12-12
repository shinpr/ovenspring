//! Recovery procedures: when the way
//! forward needs what agents may not do, the lead writes the commands, the owner approves them in
//! Slack, and only the factory runs them, exactly as the owner was shown them, from the
//! isolated directory no agent reaches. The owner may instead fix it and press Resolved. A recovery
//! is for an issue (its key) or for the sprint (`None`).

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use ovenspring_core::flow::Fact;
use ovenspring_core::output::{ExceptionOutput, StepOutput};
use ovenspring_core::sprint::SprintFact;
use ovenspring_core::step::Step;
use ovenspring_integrations::channel::DecisionKind;
use serde_json::json;

use crate::owner::{Answer, AnswerKind, By, DecisionRecord};
use crate::{Daemon, DaemonError, app};
use ovenspring_store::StoreError;

/// Where a recovery decision's text turns from the lead's summary to the procedure it runs.
const PROCEDURE_FOLLOWS: &str = "\n\nApprove runs exactly this, in ";

/// A recovery decision's summary, without the procedure it shows.
pub(crate) fn summary(text: &str) -> &str {
    text.split_once(PROCEDURE_FOLLOWS)
        .map_or(text, |(summary, _)| summary)
        .trim()
}

/// What a resolved recovery or stop's note says was done.
pub(crate) const RESOLVED: &str = "Resolved";

/// A procedure under way, kept in `<isolated>/running-recoveries/<decision>.json` until its result
/// is taken in: one still there when the factory starts was running when it stopped. While it is
/// there, its issue's checkout is kept.
#[derive(serde::Serialize, serde::Deserialize)]
struct Running {
    /// The issue, or `None` for the sprint.
    issue: Option<String>,
    /// The procedure's process, saved before the procedure may run: `None` means nothing of it
    /// ran.
    #[serde(default, flatten)]
    process: Option<Process>,
    /// Taken in, as failed with an unknown result, by a run after the one that started it, while
    /// its process still ran: kept only to hold its issue's release until the process ends.
    #[serde(default)]
    reported: bool,
}

/// One process: its pid, and its start time, which a reused pid does not share.
#[derive(serde::Serialize, serde::Deserialize)]
struct Process {
    pid: u32,
    started: String,
}

impl Process {
    /// Whether it may still run: it does, or `ps` could not say. Only a process known to have
    /// ended, or a pid now naming another one, gives up what it holds.
    fn may_run(&self) -> bool {
        match app::started(self.pid) {
            app::Started::At(started) => started == self.started,
            app::Started::Ended => false,
            app::Started::Unknown => true,
        }
    }
}

/// Holds the procedure until the daemon writes a line, so it runs only once its process is saved
/// in its marker; a daemon that stops first closes the pipe and the gate exits, running nothing.
/// `exec` keeps the pid, however the procedure then redirects its streams.
const GATE: &str = r#"read _ || exit 125; exec "$0""#;

const RUNNING: &str = "running-recoveries";

/// A procedure that finished: what the next pass does with it.
pub(crate) struct Recovered {
    /// The issue, or `None` for the sprint.
    pub key: Option<String>,
    pub decision: String,
    pub succeeded: bool,
    /// Its process may still run (one an earlier run left): once reported, its marker stays,
    /// marked reported, to hold its issue's checkout until it ends.
    pub may_run: bool,
}

impl Daemon {
    /// Copies the lead's procedure to `<isolated>/recoveries/` and asks the owner to approve that
    /// copy. The message shows the copy's text, which is what runs.
    pub(crate) fn request_recovery_for(&mut self, key: Option<&str>) -> Result<(), DaemonError> {
        let (out, title, place) = if let Some(key) = key {
            let record = self.record_of(key)?;
            let Some(StepOutput::Exception(e)) = record.output(Step::Exception) else {
                return Err(DaemonError::Launch(format!(
                    "{key}: the lead's recovery has no output to read"
                )));
            };
            self.update_issue(key, |r| r.recovery_log = None)?;
            (
                e,
                format!("{key}: {}", record.title),
                format!("{key}'s worktree"),
            )
        } else {
            let state = self
                .sprint()?
                .ok_or_else(|| DaemonError::Launch("no sprint to recover".into()))?;
            (
                self.latest_sprint_exception(&state.id)?,
                format!("Sprint {}", state.id),
                "a checkout of the base branch".to_owned(),
            )
        };
        let (Some(procedure), Some(summary)) = (out.procedure, out.summary) else {
            return Err(DaemonError::Launch(
                "the lead's recovery names no procedure".into(),
            ));
        };
        let mut d = self.new_decision(DecisionKind::Recovery, key, title)?;
        let file = format!("{}.sh", d.id);
        let path = self.store.isolated().join("recoveries").join(&file);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(StoreError::io(dir))?;
        }
        fs::write(&path, &procedure).map_err(StoreError::io(&path))?;
        // The procedure names its own interpreter on its first line and runs as it is written.
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .map_err(StoreError::io(&path))?;
        let shown = fs::read_to_string(&path).map_err(StoreError::io(&path))?;
        d.text = format!(
            "{summary}{PROCEDURE_FOLLOWS}{place}:\n\n```sh\n{}\n```\n\nResolved tells the factory you fixed it yourself; a reply goes back to the lead.",
            shown.trim_end()
        );
        d.procedure = Some(file);
        self.decide(d)
    }

    fn latest_sprint_exception(&self, sprint: &str) -> Result<ExceptionOutput, DaemonError> {
        self.sprint_exception_outputs(sprint)
            .last()
            .and_then(|out| fs::read_to_string(out).ok())
            // `item set` validated it as the step's output before the item could end.
            .and_then(|text| serde_json::from_str::<ExceptionOutput>(&text).ok())
            .ok_or_else(|| {
                DaemonError::Launch(format!(
                    "sprint {sprint}: the lead's recovery has no output to read"
                ))
            })
    }

    /// What stopped and the lead could not be launched to take it: the owner learns what failed
    /// and marks it resolved once fixed.
    pub(crate) fn report_stopped_for(&mut self, key: Option<&str>) -> Result<(), DaemonError> {
        let (who, title, what) = if let Some(key) = key {
            let record = self.record_of(key)?;
            let what = record.stopped.as_ref().map_or_else(
                || "an operation".to_owned(),
                |s| format!("{}, which answered: {}", s.operation, s.error),
            );
            (key.to_owned(), format!("{key}: {}", record.title), what)
        } else {
            let state = self
                .sprint()?
                .ok_or_else(|| DaemonError::Launch("no sprint stopped".into()))?;
            let what = format!(
                "{}, which answered: {}",
                state.failed.as_deref().unwrap_or("an operation"),
                state.failure.as_deref().unwrap_or("no message")
            );
            let who = format!("Sprint {}", state.id);
            (who.clone(), who, what)
        };
        let text = format!(
            "{who} stopped, and the lead could not be started to find the way forward. What failed: {what}.\n\nPress Resolved once it is fixed, and {who} continues from where it stopped."
        );
        self.decide(DecisionRecord {
            text,
            ..self.new_decision(DecisionKind::Stopped, key, title)?
        })
    }

    /// Runs the procedure the owner approved, off the loop so the factory keeps working; the next
    /// pass takes its result (`take_recoveries`).
    pub(crate) fn run_recovery(
        &mut self,
        d: &DecisionRecord,
        key: Option<&str>,
    ) -> Result<(), DaemonError> {
        let Some(file) = d.procedure.clone() else {
            return Ok(());
        };
        let script = self.store.isolated().join("recoveries").join(&file);
        let log = script.with_extension("log");
        let place = if let Some(key) = key {
            self.worktree_of(key)
        } else {
            // Never the owner's own checkout. The base worktree the sprint's steps run in is used
            // as it is: the owner's approval is already recorded, so nothing that can fail on the
            // network stands between it and the procedure.
            let base = self.store.worktree(crate::worktree::BASE);
            if base.exists() {
                base
            } else {
                self.checkout_for(None)?
            }
        };
        let marker = format!("{RUNNING}/{}.json", d.id);
        let mut running = Running {
            issue: key.map(str::to_owned),
            process: None,
            reported: false,
        };
        self.store.write_isolated(&marker, &running)?;
        self.event(&json!({"event": "recovery-started", "issue": key, "decision": d.id}))?;
        let done = self.recoveries.0.clone();
        let failed = Recovered {
            key: key.map(str::to_owned),
            decision: d.id.clone(),
            succeeded: false,
            may_run: false,
        };
        let Some(mut child) = start(&script, &place, &log)? else {
            let _ = done.send(failed);
            return Ok(());
        };
        let pid = child.id();
        let app::Started::At(started) = app::started(pid) else {
            close_gate(&mut child);
            let reason = format!("cannot read when its process {pid} started");
            fs::write(&log, format!("{}: {reason}\n", script.display()))
                .map_err(StoreError::io(&log))?;
            let _ = done.send(failed);
            return Ok(());
        };
        running.process = Some(Process { pid, started });
        if let Err(e) = self.store.write_isolated(&marker, &running) {
            close_gate(&mut child);
            return Err(e.into());
        }
        if let Some(mut gate) = child.stdin.take() {
            // A line that cannot be written leaves the gate at the end of its input: it exits
            // without running the procedure, and the procedure is taken as failed.
            let _ = gate.write_all(b"\n");
        }
        std::thread::spawn(move || {
            let succeeded = match child.wait() {
                Ok(status) => status.success(),
                Err(e) => {
                    let _ = fs::write(&log, format!("{}: {e}\n", script.display()));
                    false
                }
            };
            let _ = done.send(Recovered {
                succeeded,
                ..failed
            });
        });
        Ok(())
    }

    /// Whether a procedure under way names `key`, including one an earlier run left running: the
    /// issue's checkout is in use.
    pub(crate) fn recovery_names(&self, key: &str) -> Result<bool, DaemonError> {
        for decision in self.store.isolated_names(RUNNING)? {
            let running = self
                .store
                .read_isolated::<Running>(&format!("{RUNNING}/{decision}.json"))?;
            if running.is_some_and(|r| r.issue.as_deref() == Some(key)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Takes in the procedures that finished: a success resumes what stopped; a failure goes back
    /// to the lead with what the procedure printed, copied where the lead can read it.
    pub(crate) fn take_recoveries(&mut self) -> Result<(), DaemonError> {
        if !self.unfinished_recoveries_taken {
            self.take_unfinished_recoveries()?;
            self.unfinished_recoveries_taken = true;
        }
        self.forget_ended_reported()?;
        while let Ok(r) = self.recoveries.1.try_recv() {
            let marker = format!("{RUNNING}/{}.json", r.decision);
            match self.store.read_isolated::<Running>(&marker)? {
                Some(mut running) if r.may_run => {
                    running.reported = true;
                    self.store.write_isolated(&marker, &running)?;
                }
                Some(_) => {
                    let running = self.store.isolated().join(&marker);
                    fs::remove_file(&running).map_err(StoreError::io(&running))?;
                }
                None => {}
            }
            self.event(&json!({"event": "recovery-ended", "issue": r.key, "decision": r.decision, "succeeded": r.succeeded}))?;
            if r.key.is_none() && !self.about_the_current_sprint(&r.decision)? {
                continue;
            }
            if r.succeeded {
                match &r.key {
                    Some(key) => self.resume_issue(key)?,
                    None => self.resume_sprint()?,
                }
                continue;
            }
            let log = self
                .store
                .isolated()
                .join("recoveries")
                .join(format!("{}.log", r.decision));
            let printed = fs::read_to_string(&log).unwrap_or_default();
            let source = self.write_source(
                &format!("recoveries/{}.log", r.decision),
                format!("# What the recovery procedure printed\n\n```\n{printed}\n```\n"),
            )?;
            match &r.key {
                Some(key) => {
                    self.update_issue(key, |rec| rec.recovery_log = Some(source.clone()))?;
                    self.apply(key, Fact::RecoveryFailed)?;
                }
                None => self.sprint_fact(&SprintFact::RecoveryFailed)?,
            }
        }
        Ok(())
    }

    /// Whether the sprint `decision` was about is the one in progress. A sprint can end while its
    /// procedure runs (its review dropped, or its pull request merged): the result then moves no
    /// other sprint.
    fn about_the_current_sprint(&self, decision: &str) -> Result<bool, DaemonError> {
        let about = self
            .decisions()?
            .into_iter()
            .find(|d| d.id == decision)
            .and_then(|d| d.sprint);
        Ok(about.is_some() && about == self.sprint()?.map(|s| s.id))
    }

    /// Takes in, as failed, each procedure an earlier run left without a result. It is not run
    /// again: some procedures cannot run twice. One whose process may still run keeps its marker
    /// once reported, so its issue's checkout is kept until it ends.
    fn take_unfinished_recoveries(&mut self) -> Result<(), DaemonError> {
        for decision in self.store.isolated_names(RUNNING)? {
            let marker = format!("{RUNNING}/{decision}.json");
            let Some(running) = self.store.read_isolated::<Running>(&marker)? else {
                continue;
            };
            if running.reported {
                continue;
            }
            let log = self
                .store
                .isolated()
                .join("recoveries")
                .join(format!("{decision}.log"));
            let mut printed = fs::read_to_string(&log).unwrap_or_default();
            printed.push_str(
                "\n[The factory stopped while this procedure ran, so its result is unknown: it may have finished, failed partway, or still be running.]\n",
            );
            fs::write(&log, printed).map_err(StoreError::io(&log))?;
            let _ = self.recoveries.0.send(Recovered {
                may_run: running.process.as_ref().is_some_and(Process::may_run),
                key: running.issue,
                decision,
                succeeded: false,
            });
        }
        Ok(())
    }

    /// Deletes the marker of each procedure already reported whose process has ended: it no longer
    /// holds its issue's checkout, and nothing more is reported.
    fn forget_ended_reported(&self) -> Result<(), DaemonError> {
        for decision in self.store.isolated_names(RUNNING)? {
            let marker = format!("{RUNNING}/{decision}.json");
            let Some(running) = self.store.read_isolated::<Running>(&marker)? else {
                continue;
            };
            if running.reported && !running.process.as_ref().is_some_and(Process::may_run) {
                let path = self.store.isolated().join(&marker);
                fs::remove_file(&path).map_err(StoreError::io(&path))?;
            }
        }
        Ok(())
    }

    /// The owner fixed it and pressed Resolved: what stopped continues from where it stopped.
    pub(crate) fn resolved(
        &mut self,
        d: DecisionRecord,
        key: Option<&str>,
        by: &By,
    ) -> Result<(), DaemonError> {
        self.resolve(
            d,
            Answer {
                kind: AnswerKind::Resolved,
                text: None,
                by: by.clone(),
                at: jiff::Timestamp::now().to_string(),
                message: None,
            },
            &format!("{RESOLVED} {}.", by.said()),
        )?;
        match key {
            Some(key) => self.resume_issue(key),
            None => self.resume_sprint(),
        }
    }
}

/// Starts the procedure at `script` in `place`, its output going to `log`, held at the gate: it
/// runs nothing until a line is written to the child's stdin. When it cannot start, the reason is
/// written to `log` and `None` is returned. A file whose first line names no interpreter is not
/// started at all, since the gate's shell would run it as a shell script.
fn start(script: &Path, place: &Path, log: &Path) -> Result<Option<Child>, StoreError> {
    let out = fs::File::create(log).map_err(StoreError::io(log))?;
    let err = out.try_clone().map_err(StoreError::io(log))?;
    let spawned = match names_its_interpreter(script) {
        Ok(true) => Command::new("sh")
            .args(["-c", GATE])
            .arg(script)
            .current_dir(place)
            .stdin(Stdio::piped())
            .stdout(out)
            .stderr(err)
            .spawn()
            .map_err(|e| e.to_string()),
        Ok(false) => Err("its first line does not name an interpreter".to_owned()),
        Err(e) => Err(e.to_string()),
    };
    match spawned {
        Ok(child) => Ok(Some(child)),
        Err(reason) => {
            fs::write(
                log,
                format!("{}: cannot start: {reason}\n", script.display()),
            )
            .map_err(StoreError::io(log))?;
            Ok(None)
        }
    }
}

/// Whether the file begins with `#!`.
fn names_its_interpreter(script: &Path) -> std::io::Result<bool> {
    let mut head = Vec::with_capacity(2);
    fs::File::open(script)?.take(2).read_to_end(&mut head)?;
    Ok(head == b"#!")
}

/// Lets the gate read the end of its input, so it exits running nothing, and waits for it.
fn close_gate(child: &mut Child) {
    drop(child.stdin.take());
    // The gate exits on its own; its status says nothing more.
    let _ = child.wait();
}
