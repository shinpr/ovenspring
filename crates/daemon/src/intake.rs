//! The tracker read, filter judgment and publication of issue snapshots.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{BufRead as _, Read, Write as _};
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ovenspring_core::sprint::SprintStage;
use ovenspring_integrations::tracker::{TrackerComment, TrackerImage, TrackerIssue};
use ovenspring_store::StoreError;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest as _, Sha256};

use crate::app::stop_group;
use crate::errors::{ErrorKey, Failure, cut, out_of_reach, refused_cause};
use crate::{Daemon, DaemonError};
use crate::{images, records};

/// How a run of the filter command ended, as the command said it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    Admitted,
    Dropped(String),
    /// `output` is the first line the command wrote to stderr, empty when it wrote none.
    Failed {
        error: String,
        output: String,
    },
}

impl Outcome {
    fn failed(error: impl Into<String>) -> Outcome {
        Outcome::Failed {
            error: error.into(),
            output: String::new(),
        }
    }
}

/// A judgment as the daemon keeps it until it is published: every text the command or its
/// setting supplied already masked with the credentials held during the run, so a credential
/// replaced before the verdict is logged never reaches a line.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    Admitted,
    Dropped(String),
    Failed(FilterFailure),
}

/// What a failed judgment records, each text masked and cut.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FilterFailure {
    error: String,
    /// Stderr's first line, empty when it printed none.
    output: String,
    command: String,
}

impl FilterFailure {
    /// The failure of the filter's error that a failed judgment of `key` is.
    fn of_issue(&self, key: &str) -> Failure {
        let mut event = json!({"event": "filter-failed", "issue": key, "error": self.error,
                               "command": self.command});
        let cause = if self.output.is_empty() {
            self.error.clone()
        } else {
            if let Some(event) = event.as_object_mut() {
                event.insert("output".into(), json!(self.output));
            }
            format!("{} ({})", self.error, self.output)
        };
        Failure {
            event,
            cause,
            via: None,
            reason: None,
        }
    }
}

pub(crate) struct Judged {
    hash: [u8; 32],
    verdict: Verdict,
    logged: bool,
}

/// When each image link not downloaded was last requested, counted in successful tracker reads.
/// A link never requested goes first; a requested one is requested again only after a successful
/// read that came after its last request, the one waiting longest first. So a failed link is
/// requested once after each read, and one that keeps failing never keeps another from its turn.
#[derive(Default)]
pub(crate) struct ImageRequests {
    /// The successful tracker reads so far.
    reads: u64,
    /// For each link requested, as `(key, link)`, the value of `reads` at its last request.
    requested_at: HashMap<(String, String), u64>,
}

impl ImageRequests {
    pub(crate) fn tracker_read(&mut self) {
        self.reads += 1;
    }

    /// The link to request next among `pending`, the links not downloaded in read order; links
    /// no longer pending are forgotten.
    fn next(&mut self, pending: Vec<(String, String)>) -> Option<(String, String)> {
        self.requested_at
            .retain(|requested, _| pending.contains(requested));
        let mut retry: Option<(u64, (String, String))> = None;
        for link in pending {
            match self.requested_at.get(&link) {
                None => return Some(link),
                Some(&at)
                    if at < self.reads && retry.as_ref().is_none_or(|(oldest, _)| at < *oldest) =>
                {
                    retry = Some((at, link));
                }
                Some(_) => {}
            }
        }
        retry.map(|(_, link)| link)
    }

    fn request(&mut self, key: &str, link: &str) {
        self.requested_at
            .insert((key.to_owned(), link.to_owned()), self.reads);
    }
}

pub(crate) struct FilterRun {
    key: String,
    hash: [u8; 32],
    /// The command that runs; a changed setting voids the run.
    command: String,
    pid: Option<u32>,
    void: bool,
    pub(crate) secrets: Vec<String>,
    handle: JoinHandle<Outcome>,
}

#[derive(Serialize)]
struct FilterInput {
    key: String,
    title: String,
    body: String,
    url: String,
    labels: Vec<String>,
    author: String,
    comments: Vec<FilterComment>,
}

#[derive(Serialize)]
struct FilterComment {
    author: String,
    body: String,
}

impl From<&TrackerIssue> for FilterInput {
    fn from(issue: &TrackerIssue) -> Self {
        FilterInput {
            key: issue.key.clone(),
            title: issue.title.clone(),
            body: issue.body.clone(),
            url: issue.url.clone(),
            labels: issue.labels.clone(),
            author: issue.author.clone(),
            comments: issue
                .comments
                .iter()
                .map(|comment: &TrackerComment| FilterComment {
                    author: comment.author.clone(),
                    body: comment.body.clone(),
                })
                .collect(),
        }
    }
}

fn encoded_input(issue: &TrackerIssue) -> Result<(Vec<u8>, [u8; 32]), DaemonError> {
    let bytes = serde_json::to_vec(&FilterInput::from(issue)).map_err(|error| {
        DaemonError::Invalid(format!("serializing tracker issue for filter: {error}"))
    })?;
    let hash = Sha256::digest(&bytes).into();
    Ok((bytes, hash))
}

/// The issues of one tracker read that intake takes in from their trees, in read order: an issue
/// with no unread ancestor that sits at `depth` (an issue with no parent is at 1), or above it with
/// no sub-issue. An issue has a sub-issue when the tracker says so or when a read issue names it as
/// its parent. Nothing under a parent the read does not hold is taken in, and a parent chain that
/// loops (which no tracker allows) is taken as such a parent rather than followed forever.
fn taken_in(issues: Vec<TrackerIssue>, depth: u32) -> Vec<TrackerIssue> {
    let read: HashMap<&str, &TrackerIssue> = issues
        .iter()
        .map(|issue| (issue.key.as_str(), issue))
        .collect();
    let parents: HashSet<&str> = issues
        .iter()
        .filter_map(|issue| issue.parent.as_deref())
        .collect();
    let level = |issue: &TrackerIssue| -> Option<u64> {
        let mut level = 1;
        let mut ancestors = 0;
        let mut at = issue;
        while let Some(parent) = at.parent.as_deref() {
            if ancestors == issues.len() {
                return None;
            }
            at = read.get(parent)?;
            ancestors += 1;
            level += 1;
        }
        Some(level)
    };
    let kept: Vec<bool> = issues
        .iter()
        .map(|issue| match level(issue) {
            Some(level) => {
                let leaf = !issue.has_sub_issues && !parents.contains(issue.key.as_str());
                level == u64::from(depth) || (level < u64::from(depth) && leaf)
            }
            None => false,
        })
        .collect();
    issues
        .into_iter()
        .zip(kept)
        .filter_map(|(issue, kept)| kept.then_some(issue))
        .collect()
}

fn spawn_filter(command: &str, repo: &Path) -> std::io::Result<Child> {
    Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
}

/// The most of stderr's first line kept, in bytes: the failure's text is cut far shorter.
const STDERR_LINE_MAX: u64 = 4 * 1024;

/// The entry names in `dir`, none when it does not exist.
fn names_in(dir: &Path) -> Result<Vec<String>, DaemonError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(StoreError::io(dir)(e).into()),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(StoreError::io(dir))?;
        if let Some(name) = entry.file_name().to_str() {
            names.push(name.to_owned());
        }
    }
    Ok(names)
}

/// Runs the command's child without blocking the daemon's polling thread.
fn judge(mut child: Child, input: Vec<u8>, limit: Duration) -> Outcome {
    let deadline = Instant::now() + limit;
    let pid = child.id();
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        stop_group(pid);
        return Outcome::failed("could not connect to the filter's input and output");
    };
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let reader = std::thread::spawn(move || read_first_line(stdout, u64::MAX));
    let errors = std::thread::spawn(move || read_first_line(stderr, STDERR_LINE_MAX));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) if reader.is_finished() && errors.is_finished() => break status,
            Ok(_) => {}
            Err(error) => {
                stop_group(pid);
                let _ = child.wait();
                let _ = reader.join();
                let _ = errors.join();
                return Outcome::failed(format!("could not wait for filter: {error}"));
            }
        }
        if Instant::now() >= deadline {
            stop_group(pid);
            let _ = child.wait();
            let _ = reader.join();
            let _ = errors.join();
            return Outcome::failed(format!("ran longer than {} seconds", limit.as_secs_f64()));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    if !writer.is_finished() {
        // A descendant can keep the input pipe open without draining it after the shell has
        // exited. Stop that leftover process group so the completed verdict cannot strand a writer.
        stop_group(pid);
    }
    let _ = writer.join();
    let first_line = match reader.join() {
        Ok(Ok(line)) => line,
        Ok(Err(error)) => return Outcome::failed(format!("could not read filter output: {error}")),
        Err(_) => return Outcome::failed("filter output reader stopped unexpectedly"),
    };
    // What stderr said only explains a failure, so one that cannot be read leaves it unexplained.
    let error_line = errors.join().ok().and_then(Result::ok).unwrap_or_default();
    classify(status, first_line, error_line)
}

/// The first line of `stream`, up to `limit` bytes, with the rest drained so the command never
/// blocks on a full pipe.
fn read_first_line(stream: impl Read, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut stream = std::io::BufReader::new(stream);
    let mut first_line = Vec::new();
    (&mut stream)
        .take(limit)
        .read_until(b'\n', &mut first_line)?;
    std::io::copy(&mut stream, &mut std::io::sink())?;
    Ok(first_line)
}

/// A line's text without the line ending that closed it.
fn line_text(mut line: Vec<u8>) -> String {
    if line.last() == Some(&b'\n') {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    }
    String::from_utf8_lossy(&line).into_owned()
}

fn classify(status: ExitStatus, first_line: Vec<u8>, error_line: Vec<u8>) -> Outcome {
    let error = match status.code() {
        Some(0) => return Outcome::Admitted,
        Some(2) => return Outcome::Dropped(line_text(first_line)),
        Some(code) => format!("exited with status {code}"),
        None => format!(
            "ended by signal {}",
            status
                .signal()
                .map_or_else(|| "unknown".into(), |signal| signal.to_string())
        ),
    };
    Outcome::Failed {
        error,
        output: line_text(error_line),
    }
}

impl Daemon {
    /// Invalidates judgments after a live filter change without doing intake work before the halt check.
    pub(crate) fn filter_changed(&mut self) {
        self.verdicts.clear();
        if let Some(run) = self.filter_run.as_mut() {
            run.void = true;
        }
        self.provisional = if self.config.tracker.filter.is_some() {
            self.tracker_issues
                .iter()
                .map(|(issue, _)| issue.key.clone())
                .collect()
        } else {
            HashSet::new()
        };
        self.last_tracker_poll = None;
    }

    /// Reads the tracker, remembers the exact filter inputs, and reconciles visible snapshots.
    pub(crate) fn poll_tracker(&mut self) -> Result<(), DaemonError> {
        let Some(tracker) = self.services.tracker.clone() else {
            return Ok(());
        };
        let kind = tracker.kind;
        match tracker.client.open_issues() {
            Ok(issues) => {
                // The tree rule reads the whole list: an issue a person holds still places the
                // issues under it.
                let mut issues = taken_in(issues, self.config.tracker.depth);
                // An issue a person holds is theirs: not a candidate. One the factory already
                // works on keeps its snapshot (`forget_closed_sources`), so its work goes on.
                issues.retain(|issue| !issue.held);
                let keys: HashSet<String> = issues.iter().map(|issue| issue.key.clone()).collect();
                self.verdicts.retain(|key, _| keys.contains(key));
                self.provisional.retain(|key| keys.contains(key));
                let tracker_issues: Vec<(TrackerIssue, [u8; 32])> = issues
                    .iter()
                    .map(|issue| encoded_input(issue).map(|(_, hash)| (issue.clone(), hash)))
                    .collect::<Result<_, _>>()?;
                if let Some(run) = self.filter_run.as_mut()
                    && !keys.contains(&run.key)
                {
                    run.void = true;
                }
                self.tracker_issues = tracker_issues;
                self.tracker_read = true;
                // Each successful read lets every image not downloaded be requested once more,
                // after the links never requested yet.
                self.image_requests.tracker_read();
                self.tracker_error = None;
                self.succeeded(ErrorKey::TrackerUnreachable, &json!({"tracker": kind}))?;
                self.succeeded(ErrorKey::TrackerRefused, &json!({"tracker": kind}))?;
            }
            // Not answering is the service's or the network's: shown as out of reach, not as a
            // connection to fix.
            Err(error) => {
                if let Some((why, cause)) = out_of_reach(&error) {
                    self.failed(
                        ErrorKey::TrackerUnreachable,
                        Failure {
                            event: json!({"event": "service-unreachable", "operation": "reading the tracker",
                                          "error": error.to_string(), "why": why, "tracker": kind}),
                            cause,
                            via: None,
                            reason: None,
                        },
                    )?;
                } else {
                    // A refusal is an answer. Now shows it while this connection is the one in
                    // use; the error stays open until the tracker is read, whatever connection
                    // reads it.
                    self.tracker_error = Some(error.to_string());
                    self.succeeded(ErrorKey::TrackerUnreachable, &json!({"tracker": kind}))?;
                    self.failed(
                        ErrorKey::TrackerRefused,
                        Failure {
                            event: json!({"event": "tracker-error", "error": error.to_string(),
                                          "tracker": kind}),
                            cause: refused_cause(&error),
                            via: None,
                            reason: None,
                        },
                    )?;
                }
            }
        }
        self.intake_pass()
    }

    /// Applies any current verdicts, updates the open list and starts the next eligible judgment.
    pub(crate) fn intake_pass(&mut self) -> Result<(), DaemonError> {
        let configured = self.config.tracker.filter.is_some();
        let proposing = self
            .sprint()?
            .is_some_and(|sprint| sprint.stage == SprintStage::Proposing);
        let issues = self.tracker_issues.clone();
        // The image folders to move aside once the snapshots and the open list are settled.
        let mut aside = Vec::new();
        if !proposing {
            for (issue, hash) in &issues {
                if self.selected(&issue.key)? {
                    continue;
                }
                let verdict = if configured {
                    self.verdicts
                        .get(&issue.key)
                        .filter(|judged| judged.hash == *hash)
                        .map(|judged| judged.verdict.clone())
                } else {
                    Some(Verdict::Admitted)
                };
                match verdict {
                    Some(Verdict::Admitted) => {
                        self.publish_snapshot(issue, &mut aside)?;
                    }
                    Some(Verdict::Failed(failure)) => {
                        self.publish_snapshot(issue, &mut aside)?;
                        if self.unlogged(&issue.key) {
                            self.failed(ErrorKey::Filter, failure.of_issue(&issue.key))?;
                            self.mark_logged(&issue.key);
                        }
                    }
                    Some(Verdict::Dropped(reason)) => {
                        self.remove_snapshot(&issue.key)?;
                        aside.push(issue.key.clone());
                        if self.unlogged(&issue.key) {
                            self.event(&json!({"event": "filter-dropped", "issue": issue.key,
                                               "url": issue.url, "reason": reason}))?;
                            self.mark_logged(&issue.key);
                        }
                    }
                    None if self.provisional.contains(&issue.key) => {
                        self.publish_snapshot(issue, &mut aside)?;
                    }
                    None => {}
                }
            }
            if self.tracker_read {
                let open: Vec<&str> = issues.iter().map(|(issue, _)| issue.key.as_str()).collect();
                self.forget_closed_sources(&open, &mut aside)?;
            }
        }
        let published: Vec<TrackerIssue> = issues
            .into_iter()
            .filter_map(|(issue, _)| {
                self.store
                    .source(&format!("issues/{}.md", issue.key))
                    .exists()
                    .then_some(issue)
            })
            .collect();
        let known: Vec<&str> = self
            .open_issues
            .iter()
            .map(|issue| issue.key.as_str())
            .collect();
        let open: Vec<&str> = published.iter().map(|issue| issue.key.as_str()).collect();
        let opened = open.iter().any(|key| !known.contains(key));
        if open != known {
            self.event(&json!({"event": "tracker-issues", "open": open}))?;
        }
        self.open_issues = published;
        // A sprint that found no issue to propose proposes again once one opens.
        if opened {
            self.sprint_fact(&ovenspring_core::sprint::SprintFact::IssueOpened)?;
        }
        self.move_aside(&aside)?;
        self.start_next_filter_run()?;
        self.start_image_run()
    }

    /// Moves the image folder of each key aside, when it exists. A failed move is a
    /// `cleanup-error`, not a failure of the pass: the folder binds no snapshot, so its files
    /// count as nothing, and the next pass that removes or writes the key's snapshot tries again.
    fn move_aside(&self, keys: &[String]) -> Result<(), DaemonError> {
        for key in keys {
            let folder = self.store.source(&images::folder_rel(key));
            if let Err(e) = self.discard(("issue", key), &folder) {
                self.cleanup_error(
                    ("issue", key),
                    &format!("moving {} aside: {e}", folder.display()),
                )?;
            }
        }
        Ok(())
    }

    /// Writes the snapshot of an unselected issue. With images, the index for its text is written
    /// first, the snapshot names it, and the folder is pruned to what that index names; a failure
    /// at any step leaves the previous snapshot bound to its own index with every file it names.
    /// Without images, the snapshot is `render()` alone, and its key joins `aside`, so the image
    /// folder is moved aside after the write.
    fn publish_snapshot(
        &self,
        issue: &TrackerIssue,
        aside: &mut Vec<String>,
    ) -> Result<(), DaemonError> {
        let snapshot = format!("issues/{}.md", issue.key);
        let folder_rel = images::folder_rel(&issue.key);
        let folder = self.store.source(&folder_rel);
        let render = issue.render();
        if issue.images.is_empty() {
            self.write_source(&snapshot, &render)?;
            aside.push(issue.key.clone());
            return Ok(());
        }
        // Only the index the current snapshot binds counts as stored: a folder that outlived its
        // snapshot counts as nothing.
        let previous = images::bound_index(&self.store.source(&snapshot), &folder)
            .map_err(StoreError::io(&folder))?;
        let entries: Vec<images::Entry> = issue
            .images
            .iter()
            .map(|image| images::Entry {
                link: image.link.clone(),
                file: previous
                    .as_ref()
                    .and_then(|index| index.file_of(&image.link))
                    .map(Path::to_path_buf),
            })
            .collect();
        let (text, name) = images::snapshot_with_pointer(&render, &folder);
        let index = images::Index { name, entries };
        let listing = images::render_index(&index.entries);
        if fs::read_to_string(folder.join(&index.name)).ok().as_deref() != Some(listing.as_str()) {
            self.write_source(&format!("{folder_rel}/{}", index.name), &listing)?;
        }
        self.write_source(&snapshot, &text)?;
        images::prune(&folder, &index).map_err(StoreError::io(&folder))?;
        Ok(())
    }

    /// Removes the snapshot of `key`; one already gone counts as removed.
    fn remove_snapshot(&self, key: &str) -> Result<(), DaemonError> {
        let path = self.store.source(&format!("issues/{key}.md"));
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(StoreError::io(&path)(e).into())
            }
            Ok(()) | Err(_) => Ok(()),
        }
    }

    /// Starts the image worker, when none runs, for the link [`ImageRequests`] picks among those
    /// not downloaded in the indexes current snapshots bind, selected issues' included. Each
    /// request is chosen from the indexes as they are when it starts, so a link a later write or
    /// removal took away is never requested. A link the latest read lists comes with that read's
    /// credential-free URL, when it has one.
    fn start_image_run(&mut self) -> Result<(), DaemonError> {
        if self.image_run.is_some() {
            return Ok(());
        }
        let Some(tracker) = self
            .services
            .tracker
            .as_ref()
            .map(|tracker| Arc::clone(&tracker.client))
        else {
            return Ok(());
        };
        let pending = self.pending_images()?;
        let Some((key, link)) = self.image_requests.next(pending) else {
            return Ok(());
        };
        self.image_requests.request(&key, &link);
        let signed = self
            .tracker_issues
            .iter()
            .filter(|(issue, _)| issue.key == key)
            .flat_map(|(issue, _)| &issue.images)
            .find(|image| image.link == link)
            .and_then(|image| image.signed.clone());
        let image = TrackerImage { link, signed };
        let ovenspring = self.paths.ovenspring.clone();
        self.image_run = Some(std::thread::spawn(move || {
            images::fetch(tracker.as_ref(), &ovenspring, key, image)
        }));
        Ok(())
    }

    /// Every `(key, link)` a current snapshot's bound index lists as not downloaded, in key order.
    fn pending_images(&self) -> Result<Vec<(String, String)>, DaemonError> {
        let mut pending = Vec::new();
        for key in self.snapshot_keys()? {
            let snapshot = self.store.source(&format!("issues/{key}.md"));
            let folder = self.store.source(&images::folder_rel(&key));
            let Some(index) =
                images::bound_index(&snapshot, &folder).map_err(StoreError::io(&snapshot))?
            else {
                continue;
            };
            pending.extend(
                index
                    .entries
                    .into_iter()
                    .filter(|entry| entry.file.is_none())
                    .map(|entry| (key.clone(), entry.link)),
            );
        }
        Ok(pending)
    }

    /// Stores what a finished image worker downloaded, then starts the next request.
    pub(crate) fn take_image_run(&mut self) -> Result<(), DaemonError> {
        if !self.image_run.as_ref().is_some_and(JoinHandle::is_finished) {
            return Ok(());
        }
        let Some(run) = self.image_run.take() else {
            return Ok(());
        };
        // A worker that panicked stored nothing: its link is requested after the next read.
        if let Ok(fetched) = run.join() {
            self.store_image(fetched)?;
        }
        self.start_image_run()
    }

    /// Writes a downloaded image and fills its line, only while the index the key's current
    /// snapshot binds still lists the link as not downloaded; otherwise the bytes are discarded.
    fn store_image(&self, fetched: images::Fetched) -> Result<(), DaemonError> {
        let Some(download) = fetched.download else {
            return Ok(());
        };
        let snapshot = self.store.source(&format!("issues/{}.md", fetched.key));
        let folder_rel = images::folder_rel(&fetched.key);
        let Some(mut index) = images::bound_index(&snapshot, &self.store.source(&folder_rel))
            .map_err(StoreError::io(&snapshot))?
        else {
            return Ok(());
        };
        if !index.awaits(&fetched.link) {
            return Ok(());
        }
        let mut stored = Vec::new();
        for (name, bytes) in download.files(&fetched.link) {
            stored.push(self.write_source(&format!("{folder_rel}/{name}"), bytes)?);
        }
        // The last file is the one agents open: the PNG copy when there is one.
        let Some(shown) = stored.pop() else {
            return Ok(());
        };
        index.fill(&fetched.link, &PathBuf::from(shown));
        self.write_source(
            &format!("{folder_rel}/{}", index.name),
            images::render_index(&index.entries),
        )?;
        Ok(())
    }

    /// The keys of the snapshots under `sources/issues/`.
    fn snapshot_keys(&self) -> Result<Vec<String>, DaemonError> {
        let mut keys = names_in(&self.store.source("issues"))?
            .into_iter()
            .filter_map(|name| name.strip_suffix(".md").map(str::to_owned))
            .collect::<Vec<_>>();
        keys.sort();
        Ok(keys)
    }

    /// Whether the verdict for `key` is still to be recorded: each judgment is logged once.
    fn unlogged(&self, key: &str) -> bool {
        self.verdicts.get(key).is_some_and(|judged| !judged.logged)
    }

    fn mark_logged(&mut self, key: &str) {
        if let Some(judged) = self.verdicts.get_mut(key) {
            judged.logged = true;
        }
    }

    /// Ends the filter's error once a judgment shows the filter works, or once no filter is
    /// configured. Runs every pass, so a clear whose line could not be appended is recorded by a
    /// later pass even though the cached verdict never runs the command again.
    pub(crate) fn clear_filter(&mut self) -> Result<(), DaemonError> {
        if let Some(issue) = self.filter_worked.clone() {
            self.succeeded(ErrorKey::Filter, &json!({"issue": issue}))?;
            self.filter_worked = None;
        }
        if self.config.tracker.filter.is_none() {
            self.succeeded(ErrorKey::Filter, &json!({"removed": true}))?;
        }
        Ok(())
    }

    fn start_next_filter_run(&mut self) -> Result<(), DaemonError> {
        if self.filter_run.is_some() {
            return Ok(());
        }
        let Some(command) = self.config.tracker.filter.clone() else {
            return Ok(());
        };
        let proposing = self
            .sprint()?
            .is_some_and(|sprint| sprint.stage == SprintStage::Proposing);
        let mut candidate = None;
        for (issue, hash) in &self.tracker_issues {
            if self.selected(&issue.key)? {
                continue;
            }
            let current = self
                .verdicts
                .get(&issue.key)
                .is_some_and(|judged| judged.hash == *hash);
            if current {
                continue;
            }
            let snapshot = self.store.source(&format!("issues/{}.md", issue.key));
            if proposing && snapshot.exists() {
                continue;
            }
            candidate = Some((issue.clone(), *hash));
            break;
        }
        let Some((issue, hash)) = candidate else {
            return Ok(());
        };
        let (input, _) = encoded_input(&issue)?;
        let result = spawn_filter(&command, &self.paths.repo);
        let pid = result.as_ref().ok().map(Child::id);
        let timeout = self.timing.filter_timeout;
        let handle = match result {
            Ok(child) => std::thread::spawn(move || judge(child, input, timeout)),
            Err(error) => {
                std::thread::spawn(move || Outcome::failed(format!("could not start: {error}")))
            }
        };
        self.filter_run = Some(FilterRun {
            key: issue.key,
            hash,
            command,
            pid,
            void: false,
            secrets: self.services.secrets.clone(),
            handle,
        });
        Ok(())
    }

    pub(crate) fn take_filter_run(&mut self) -> Result<(), DaemonError> {
        if !self
            .filter_run
            .as_ref()
            .is_some_and(|run| run.handle.is_finished())
        {
            return Ok(());
        }
        let Some(run) = self.filter_run.take() else {
            return Ok(());
        };
        let outcome = run.handle.join().ok();
        let current = self
            .tracker_issues
            .iter()
            .any(|(issue, hash)| issue.key == run.key && *hash == run.hash);
        if !run.void
            && current
            && !self.selected(&run.key)?
            && let Some(outcome) = outcome
        {
            self.provisional.remove(&run.key);
            let secrets: Vec<&str> = run.secrets.iter().map(String::as_str).collect();
            let mask = |text: &str| crate::download::mask(text, &secrets);
            // A failure's texts are cut only after masking, so a cut never leaves part of a
            // credential.
            let verdict = match outcome {
                Outcome::Admitted => Verdict::Admitted,
                Outcome::Dropped(reason) => Verdict::Dropped(mask(&reason)),
                Outcome::Failed { error, output } => Verdict::Failed(FilterFailure {
                    error: cut(&mask(&error)),
                    output: cut(&mask(&output)),
                    command: cut(&mask(&run.command)),
                }),
            };
            // A fresh judgment that admits or drops shows the filter works; one reapplied from
            // the cache is an earlier judgment and shows nothing.
            if matches!(verdict, Verdict::Admitted | Verdict::Dropped(_)) {
                self.filter_worked = Some(run.key.clone());
            }
            self.verdicts.insert(
                run.key,
                Judged {
                    hash: run.hash,
                    verdict,
                    logged: false,
                },
            );
            self.clear_filter()?;
        }
        self.intake_pass()
    }

    pub(crate) fn stop_filter(&mut self) {
        let Some(run) = self.filter_run.take() else {
            return;
        };
        if !run.handle.is_finished()
            && let Some(pid) = run.pid
        {
            stop_group(pid);
        }
        let _ = run.handle.join();
    }

    /// Removes the snapshot of each issue the tracker no longer reports open, and adds its image
    /// folder to `aside`, so a reader never takes an old state for the current one. An issue with
    /// a working record keeps both, a held one included: its steps read the requester's words and
    /// images from them when it resumes, and the run's ending save and release remove them. So
    /// does an issue in the current proposal not yet begun in this sprint: approving it takes the
    /// title and URL from that snapshot.
    fn forget_closed_sources(
        &self,
        open: &[&str],
        aside: &mut Vec<String>,
    ) -> Result<(), DaemonError> {
        // An image folder left without a snapshot (a failed move) goes with the snapshots.
        let mut keys: BTreeSet<String> = self.snapshot_keys()?.into_iter().collect();
        keys.extend(names_in(&self.store.source(images::FOLDER))?);
        for key in keys {
            if open.contains(&key.as_str()) {
                continue;
            }
            if !self.selected(&key)? {
                self.remove_snapshot(&key)?;
                aside.push(key);
            }
        }
        Ok(())
    }

    /// Whether the factory holds `key`, so intake leaves its snapshot as it is: the key has a
    /// working record, or is proposed in the current sprint and not yet begun in it. Once a run's
    /// record leaves `issues/`, the tracker alone decides whether the key is a candidate.
    fn selected(&self, key: &str) -> Result<bool, DaemonError> {
        Ok(self.issue(key)?.is_some() || records::proposed_unbegun(&self.store, key)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_issue(key: &str, parent: Option<&str>, has_sub_issues: bool) -> TrackerIssue {
        TrackerIssue {
            key: key.into(),
            parent: parent.map(str::to_owned),
            has_sub_issues,
            ..TrackerIssue::default()
        }
    }

    fn taken_keys(issues: &[TrackerIssue], depth: u32) -> Vec<String> {
        taken_in(issues.to_vec(), depth)
            .into_iter()
            .map(|issue| issue.key)
            .collect()
    }

    #[test]
    fn taken_in_keeps_the_issues_with_no_sub_issues_above_the_depth_and_drops_their_parents() {
        let tree = [
            tree_issue("ACME-1", None, true),
            tree_issue("ACME-2", Some("ACME-1"), false),
            tree_issue("ACME-3", Some("ACME-1"), true),
            tree_issue("ACME-4", Some("ACME-3"), false),
        ];
        assert_eq!(taken_keys(&tree, 3), ["ACME-2", "ACME-4"]);
    }

    #[test]
    fn taken_in_keeps_the_issue_at_the_depth_and_drops_the_issues_below_it() {
        let tree = [
            tree_issue("ACME-1", None, true),
            tree_issue("ACME-2", Some("ACME-1"), true),
            tree_issue("ACME-3", Some("ACME-2"), false),
        ];
        assert_eq!(taken_keys(&tree, 1), ["ACME-1"]);
        assert_eq!(taken_keys(&tree, 2), ["ACME-2"]);
    }

    #[test]
    fn taken_in_drops_a_top_issue_whose_sub_issues_are_all_unread() {
        let tree = [tree_issue("ACME-1", None, true)];
        assert_eq!(taken_keys(&tree, 2), Vec::<String>::new());
    }

    #[test]
    fn taken_in_counts_a_read_child_naming_its_parent_as_a_sub_issue() {
        let tree = [
            tree_issue("ACME-1", None, false),
            tree_issue("ACME-2", Some("ACME-1"), false),
        ];
        assert_eq!(taken_keys(&tree, 2), ["ACME-2"]);
    }

    #[test]
    fn taken_in_drops_every_issue_under_an_unread_parent_at_every_depth() {
        let tree = [
            tree_issue("ACME-1", Some("ACME-9"), true),
            tree_issue("ACME-2", Some("ACME-1"), false),
            tree_issue("ACME-3", Some(""), false),
            tree_issue(
                "ACME-4",
                Some("https://api.test/repos/acme/other/issues/7"),
                false,
            ),
        ];
        for depth in [1, 2, 5] {
            assert_eq!(
                taken_keys(&tree, depth),
                Vec::<String>::new(),
                "depth {depth}"
            );
        }
    }

    #[test]
    fn taken_in_returns_a_read_with_no_trees_unchanged() {
        let read = [
            TrackerIssue {
                title: "Title of ACME-2".into(),
                depends_on: vec!["ACME-1".into()],
                ..tree_issue("ACME-2", None, false)
            },
            tree_issue("ACME-1", None, false),
        ];
        assert_eq!(taken_in(read.to_vec(), 1), read);
        assert_eq!(taken_in(read.to_vec(), 3), read);
    }

    #[test]
    fn taken_in_drops_the_issues_on_a_parent_cycle() {
        let tree = [
            tree_issue("ACME-1", Some("ACME-2"), true),
            tree_issue("ACME-2", Some("ACME-1"), true),
            tree_issue("ACME-3", Some("ACME-2"), false),
            tree_issue("ACME-4", None, false),
        ];
        assert_eq!(taken_keys(&tree, 2), ["ACME-4"]);
    }

    // Bounds a stuck fixture when the filter deadline is not under test.
    const PATIENCE: Duration = Duration::from_secs(120);

    fn child(script: &str, repo: &Path) -> Child {
        spawn_filter(script, repo).unwrap()
    }

    #[test]
    fn intake_judge_classifies_exit_zero_and_other_statuses() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            judge(child("exit 0", dir.path()), vec![], PATIENCE),
            Outcome::Admitted
        );
        assert_eq!(
            judge(child("exit 1", dir.path()), vec![], PATIENCE),
            Outcome::failed("exited with status 1")
        );
        assert!(matches!(
            judge(
                child("__missing_filter_interpreter__", dir.path()),
                vec![],
                PATIENCE,
            ),
            Outcome::Failed { error, output }
                if error == "exited with status 127" && output.contains("__missing_filter_interpreter__")
        ));
        assert_eq!(
            judge(child("exit 2", dir.path()), vec![], PATIENCE),
            Outcome::Dropped(String::new())
        );
        assert_eq!(
            judge(child("kill -TERM $$", dir.path()), vec![], PATIENCE),
            Outcome::failed("ended by signal 15")
        );
    }

    #[test]
    fn intake_judge_keeps_the_first_stderr_line_of_a_failure_up_to_its_limit() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            judge(
                child(
                    "printf 'token expired\\r\\nsecond\\n' >&2; exit 1",
                    dir.path()
                ),
                vec![],
                PATIENCE,
            ),
            Outcome::Failed {
                error: "exited with status 1".into(),
                output: "token expired".into()
            }
        );
        let long = "e".repeat(10_000);
        assert_eq!(
            judge(
                child(&format!("printf '{long}\\n' >&2; exit 1"), dir.path()),
                vec![],
                PATIENCE,
            ),
            Outcome::Failed {
                error: "exited with status 1".into(),
                output: "e".repeat(4 * 1024)
            }
        );
    }

    #[test]
    fn intake_judge_keeps_the_first_stdout_line_and_its_whitespace() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            judge(
                child(
                    "printf '  keep these spaces  \\r\\nsecond'; exit 2",
                    dir.path()
                ),
                vec![],
                PATIENCE,
            ),
            Outcome::Dropped("  keep these spaces  ".into())
        );
        assert_eq!(
            judge(
                child("printf 'reason\\r'; exit 2", dir.path()),
                vec![],
                PATIENCE,
            ),
            Outcome::Dropped("reason\r".into())
        );
    }

    #[test]
    fn intake_judge_keeps_a_long_first_line_whole() {
        let dir = tempfile::tempdir().unwrap();
        let line = "r".repeat(5_000);
        let command = format!("printf '{line}\\nsecond'; exit 2");
        assert_eq!(
            judge(child(&command, dir.path()), vec![], PATIENCE),
            Outcome::Dropped(line)
        );
    }

    #[test]
    fn intake_judge_treats_a_missing_working_directory_as_a_start_failure() {
        let dir = tempfile::tempdir().unwrap();
        let absent = dir.path().join("missing");
        let outcome = spawn_filter("exit 0", &absent).map_or_else(
            |error| Outcome::failed(format!("could not start: {error}")),
            |child| judge(child, vec![], PATIENCE),
        );
        assert!(
            matches!(outcome, Outcome::Failed { error, .. } if error.starts_with("could not start: "))
        );
    }

    #[test]
    fn intake_judge_times_out_and_stops_the_process_group() {
        let dir = tempfile::tempdir().unwrap();
        // Read the descendant's pid before starting the timeout. Leave the pipe open for judge.
        let mut process = child("sleep 30 & echo $!; wait", dir.path());
        let mut child_pid = String::new();
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(process.stdout.as_mut().unwrap()),
            &mut child_pid,
        )
        .unwrap();
        assert!(process_exists(child_pid.trim()));
        let pid = process.id();
        assert_eq!(
            judge(process, vec![], Duration::from_secs(2)),
            Outcome::failed("ran longer than 2 seconds")
        );
        assert!(!process_exists(child_pid.trim()));
        assert!(!process_exists(&pid.to_string()));
    }

    #[test]
    fn intake_judge_returns_when_a_descendant_holds_stdin_without_draining_it() {
        let dir = tempfile::tempdir().unwrap();
        // The descendant inherits stdin and cannot leave on its own before judge returns.
        let command = "exec 3<&0\nhead -c 20 >/dev/null\nwhile [ -d gate ]; do sleep 0.1; done <&3 >/dev/null 2>&1 &\nprintf 'large issue denied\\n'\nexit 2";
        let gate = dir.path().join("gate");
        std::fs::create_dir(&gate).unwrap();
        let process = child(command, dir.path());
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(move || send.send(judge(process, vec![b'x'; 1024 * 1024], PATIENCE)));
            let outcome = receive.recv_timeout(PATIENCE);
            std::fs::remove_dir(gate).unwrap();
            assert_eq!(
                outcome.unwrap(),
                Outcome::Dropped("large issue denied".into())
            );
        });
    }

    fn process_exists(pid: &str) -> bool {
        pid.parse::<u32>().is_ok_and(crate::app::alive)
    }
}
