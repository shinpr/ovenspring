//! The per-repository state directory: the board, step outputs, logs and runtime records.
//!
//! It lives outside the repository, so worktrees, `git clean` and people's sessions
//! never see it.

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

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use ovenspring_core::item::{Item, Status};
use ovenspring_core::output::StepOutput;
use ovenspring_core::step::Step;
use sha2::{Digest, Sha256};

pub mod credentials;

/// The environment variable that names the item a launch owns.
pub const LAUNCH_ENV: &str = "OVENSPRING_LAUNCH";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
    #[error("{0}")]
    Refused(String),
    #[error("{path}: {message}")]
    Corrupt { path: String, message: String },
}

impl StoreError {
    /// The error of an I/O operation on `path`, for `map_err`.
    pub fn io(path: &Path) -> impl FnOnce(std::io::Error) -> StoreError + '_ {
        move |e| StoreError::Io(path.display().to_string(), e)
    }
}

/// The state directory for a repository: `<base>/ovenspring/repos/<name>-<hash>/state`, the part
/// every agent launch is given.
///
/// `<base>` is `$OVENSPRING_STATE_HOME` when set, else the platform's data or state directory.
pub fn state_dir_for(repo: &Path) -> PathBuf {
    state_dir_in(&state_base(), repo)
}

/// The state directory for `repo` under an explicit base.
pub fn state_dir_in(base: &Path, repo: &Path) -> PathBuf {
    repo_dir_in(base, repo).join("state")
}

/// The isolated directory for a repository, beside its state directory: what the factory trusts
/// or runs on the owner's word, given to no launch and denied by the launch hook.
pub fn isolated_dir_for(repo: &Path) -> PathBuf {
    isolated_of(&state_dir_for(repo))
}

/// The isolated directory beside the state directory `state`.
pub fn isolated_of(state: &Path) -> PathBuf {
    state.parent().unwrap_or(state).join("isolated")
}

fn repo_dir_in(base: &Path, repo: &Path) -> PathBuf {
    base.join("ovenspring").join("repos").join(repo_key(repo))
}

/// `<name>-<hash>`: the repository's directory name and a short hash of its canonical path, so
/// two checkouts of the same name keep apart.
pub fn repo_key(repo: &Path) -> String {
    let canonical = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    let name = canonical
        .file_name()
        .map_or_else(|| "repo".into(), |n| n.to_string_lossy().into_owned());
    let hash = Sha256::digest(canonical.to_string_lossy().as_bytes());
    format!("{name}-{}", hex(hash.iter().take(6)))
}

fn state_base() -> PathBuf {
    if let Some(dir) = std::env::var_os("OVENSPRING_STATE_HOME") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        std::env::var_os("XDG_STATE_HOME").map_or_else(|| home.join(".local/state"), PathBuf::from)
    }
}

/// Lower-case hexadecimal of the bytes.
pub fn hex<'a>(bytes: impl IntoIterator<Item = &'a u8>) -> String {
    use std::fmt::Write as _;
    bytes.into_iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[derive(Clone)]
pub struct Store {
    root: PathBuf,
    isolated: PathBuf,
}

/// An agent's `ovenspring item set` call.
#[derive(Clone, Copy)]
pub struct SetRequest<'a> {
    pub path: &'a Path,
    pub assignments: &'a [(String, String)],
    /// The item name in the caller's `OVENSPRING_LAUNCH`.
    pub launch: Option<&'a str>,
}

impl Store {
    /// Opens the state directory, creating its layout on first use. `root` is a repository
    /// directory's `state`; the isolated directory is its sibling (`isolated_of`), created when
    /// its first record is written, so an agent's own `ovenspring` call never writes there.
    pub fn open(root: impl Into<PathBuf>) -> Result<Store, StoreError> {
        let root = root.into();
        let isolated = isolated_of(&root);
        for dir in [
            "board/active",
            "board/archive",
            "outputs",
            "launches",
            "worktrees",
            "apps",
            "removing",
            "issues",
            "sprints",
            "sources/issues",
            "sources/comments",
        ] {
            let p = root.join(dir);
            fs::create_dir_all(&p).map_err(StoreError::io(&p))?;
        }
        Ok(Store { root, isolated })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The isolated directory: decisions, approvals, recovery procedures, the dashboard's address.
    pub fn isolated(&self) -> &Path {
        &self.isolated
    }

    /// The approved working agreements while they are kept only on this machine.
    pub fn agreements(&self) -> PathBuf {
        self.isolated.join("agreements")
    }

    /// The approved knowledge while it is kept only on this machine.
    pub fn knowledge(&self) -> PathBuf {
        self.isolated.join("knowledge")
    }

    /// Writes `value` as JSON to `<isolated>/<rel>`, atomically.
    pub fn write_isolated(
        &self,
        rel: &str,
        value: &impl serde::Serialize,
    ) -> Result<PathBuf, StoreError> {
        write_json(&self.isolated.join(rel), value)
    }

    /// Reads `<isolated>/<rel>` as JSON; `None` when it does not exist.
    pub fn read_isolated<T: serde::de::DeserializeOwned>(
        &self,
        rel: &str,
    ) -> Result<Option<T>, StoreError> {
        read_json(&self.isolated.join(rel))
    }

    /// The names (without `.json`) of the records in `<isolated>/<dir>`, sorted; none before the
    /// first is written.
    pub fn isolated_names(&self, dir: &str) -> Result<Vec<String>, StoreError> {
        json_names(&self.isolated.join(dir))
    }

    pub fn active_dir(&self) -> PathBuf {
        self.root.join("board/active")
    }

    /// Where finished items are kept.
    pub fn archive_dir(&self) -> PathBuf {
        self.root.join("board/archive")
    }

    /// The items on the board, sorted by name.
    pub fn active_items(&self) -> Result<Vec<PathBuf>, StoreError> {
        item_files(&self.active_dir())
    }

    /// The finished items, sorted by name.
    pub fn archived_items(&self) -> Result<Vec<PathBuf>, StoreError> {
        item_files(&self.archive_dir())
    }

    /// The file whose presence means the factory is paused; it holds the reason.
    pub fn halt_file(&self) -> PathBuf {
        self.root.join("HALT")
    }

    /// The checkout named `name` (an issue's key, or another of the factory's own).
    pub fn worktree(&self, name: &str) -> PathBuf {
        self.root.join("worktrees").join(name)
    }

    /// Open a PRD beneath the worktree's literal docs/prd directory.
    pub fn open_prd(&self, issue: &str, path: &str) -> Result<File, StoreError> {
        self.open_under(issue, path, Path::new("docs/prd"))
    }

    /// Open a document anywhere in the worktree, such as the Design Doc an approval asks about.
    pub fn open_document(&self, issue: &str, path: &str) -> Result<File, StoreError> {
        self.open_under(issue, path, Path::new(""))
    }

    /// Open the regular file `path` names beneath `folder` of the issue's worktree, as the
    /// owner is shown it: a link leading out of `folder` is refused, so an agent's worktree
    /// cannot hand the owner another of their files. After resolving links, open without
    /// following any: an agent can swap a path component between validation and open.
    fn open_under(&self, issue: &str, path: &str, folder: &Path) -> Result<File, StoreError> {
        let refused = || {
            let under = folder.join("");
            StoreError::Refused(format!(
                "{path} is not an existing file under {}the worktree of {issue}",
                if under.as_os_str().is_empty() {
                    String::new()
                } else {
                    format!("{} in ", under.display())
                }
            ))
        };
        let worktree = self.worktree(issue);
        let root = fs::canonicalize(&worktree).map_err(|_| refused())?;
        let file = fs::canonicalize(worktree.join(path)).map_err(|_| refused())?;
        let inside = file.strip_prefix(&root).map_err(|_| refused())?;
        if !inside.starts_with(folder) {
            return Err(refused());
        }
        open_without_links(&root, inside).map_err(|_| refused())
    }

    /// Refuses an output of `step` that names a PRD [`Store::open_prd`] refuses.
    pub fn check_prds(
        &self,
        issue: Option<&str>,
        step: Step,
        output: &StepOutput,
    ) -> Result<(), StoreError> {
        for prd in output.prd_paths(step) {
            let issue = issue.ok_or_else(|| {
                StoreError::Refused(format!("a {step} output names PRDs but has no issue"))
            })?;
            self.open_prd(issue, prd)?;
        }
        Ok(())
    }

    /// Where folders the factory no longer uses wait while their files are deleted.
    pub fn removing(&self) -> PathBuf {
        self.root.join("removing")
    }

    /// `<state>/sources/<rel>`: what the factory gives agents to read.
    pub fn source(&self, rel: &str) -> PathBuf {
        self.root.join("sources").join(rel)
    }

    /// The item named `name`, on the board or in the archive.
    pub fn find_item(&self, name: &str) -> Option<PathBuf> {
        [self.archive_dir(), self.active_dir()]
            .into_iter()
            .map(|dir| dir.join(format!("{name}.md")))
            .find(|p| p.exists())
    }

    /// `base`, or `base` with `-2`, `-3` and on: a name no item on the board or in the archive has.
    pub fn unused_item_name(&self, base: &str) -> String {
        let taken = |n: &str| {
            [self.active_dir(), self.archive_dir()]
                .iter()
                .any(|dir| dir.join(format!("{n}.md")).exists())
        };
        let mut name = base.to_owned();
        let mut n = 1;
        while taken(&name) {
            n += 1;
            name = format!("{base}-{n}");
        }
        name
    }

    pub fn output_path(&self, item_name: &str) -> PathBuf {
        self.root.join("outputs").join(format!("{item_name}.json"))
    }

    /// Where an ended sprint's record is kept, relative to the state directory.
    pub fn sprint_record(id: &str) -> String {
        format!("sprints/{id}.json")
    }

    /// Writes `value` as JSON to `<state>/<rel>`, atomically.
    pub fn write_record(
        &self,
        rel: &str,
        value: &impl serde::Serialize,
    ) -> Result<PathBuf, StoreError> {
        write_json(&self.root.join(rel), value)
    }

    /// Replaces `<state>/<rel>` with `text`, atomically.
    pub fn write_text(&self, rel: &str, text: &str) -> Result<PathBuf, StoreError> {
        let path = self.root.join(rel);
        write_atomic(&path, text)?;
        Ok(path)
    }

    /// Reads `<state>/<rel>` as JSON; `None` when it does not exist.
    pub fn read_record<T: serde::de::DeserializeOwned>(
        &self,
        rel: &str,
    ) -> Result<Option<T>, StoreError> {
        read_json(&self.root.join(rel))
    }

    /// Removes `<state>/<rel>`; a record that does not exist is already removed.
    pub fn remove_record(&self, rel: &str) -> Result<(), StoreError> {
        let path = self.root.join(rel);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(StoreError::io(&path)(e)),
            _ => Ok(()),
        }
    }

    /// The names (without `.json`) of the records in `<state>/<dir>`, sorted.
    pub fn record_names(&self, dir: &str) -> Result<Vec<String>, StoreError> {
        json_names(&self.root.join(dir))
    }

    /// Writes a new item into `board/active/<name>.md`.
    pub fn file_item(&self, name: &str, item: &Item) -> Result<PathBuf, StoreError> {
        let path = self.active_dir().join(format!("{name}.md"));
        if path.exists() {
            return Err(StoreError::Refused(format!(
                "{} already exists",
                path.display()
            )));
        }
        write_atomic(&path, &item.render())?;
        Ok(path)
    }

    pub fn read_item(&self, path: &Path) -> Result<Item, StoreError> {
        let text = fs::read_to_string(path).map_err(StoreError::io(path))?;
        Item::parse(&text).map_err(|e| StoreError::Corrupt {
            path: path.display().to_string(),
            message: e.0,
        })
    }

    /// Rewrites an item's front matter, keeping its body as it is on disk.
    pub fn update_item(
        &self,
        path: &Path,
        change: impl FnOnce(&mut Item),
    ) -> Result<Item, StoreError> {
        let mut item = self.read_item(path)?;
        change(&mut item);
        write_atomic(path, &item.render())?;
        Ok(item)
    }

    pub fn archive_item(&self, path: &Path) -> Result<PathBuf, StoreError> {
        let to = self
            .archive_dir()
            .join(path.file_name().unwrap_or_default());
        fs::rename(path, &to).map_err(StoreError::io(path))?;
        Ok(to)
    }

    /// `ovenspring item set`: the only way an agent changes an item's front matter.
    ///
    /// Accepts `status=done|blocked`, only from the launch that owns the item, only while the item
    /// is `doing`. `done` requires an output that parses as its step's (`StepOutput::parse`).
    pub fn agent_set(&self, request: &SetRequest<'_>) -> Result<Item, StoreError> {
        let SetRequest {
            path,
            assignments,
            launch,
        } = *request;
        let refuse = |m: String| Err(StoreError::Refused(m));
        let name = item_name(path);
        if !path.starts_with(self.active_dir()) {
            return refuse(format!("{} is not an active item", path.display()));
        }
        if launch != Some(name.as_str()) {
            return refuse(format!(
                "{LAUNCH_ENV} does not name {name}; only the launch that owns an item may change it"
            ));
        }

        let current = self.read_item(path)?;
        if current.front.status != Status::Doing {
            return refuse(format!(
                "{name} is {}, not doing",
                current.front.status.as_str()
            ));
        }

        let mut status = None;
        for (key, value) in assignments {
            match key.as_str() {
                "status" => match value.parse::<Status>() {
                    Ok(s @ (Status::Done | Status::Blocked)) => status = Some(s),
                    _ => {
                        return refuse(format!(
                            "status may be set to done or blocked, not {value:?}"
                        ));
                    }
                },
                other => {
                    return refuse(format!("{other:?} cannot be set; only status"));
                }
            }
        }

        if status == Some(Status::Done) {
            let out = Path::new(&current.front.out);
            let text = fs::read_to_string(out).map_err(|_| {
                StoreError::Refused(format!(
                    "write the step's output to {} before setting done",
                    out.display()
                ))
            })?;
            let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
                StoreError::Refused(format!("{} is not valid JSON: {e}", out.display()))
            })?;
            let invalid = |e: String| {
                StoreError::Refused(format!("{} is not a valid output: {e}", out.display()))
            };
            if current.front.prepare {
                ovenspring_core::output::PrepareOutput::parse(value).map_err(invalid)?;
            } else {
                let output = StepOutput::parse(current.front.step, value).map_err(invalid)?;
                self.check_prds(current.front.issue.as_deref(), current.front.step, &output)?;
            }
        }

        self.update_item(path, |item| {
            if let Some(s) = status {
                item.front.status = s;
            }
        })
    }

    pub fn append_event(&self, event: &serde_json::Value) -> Result<(), StoreError> {
        self.append_line("events.jsonl", event)
    }

    pub fn append_launch(&self, line: &serde_json::Value) -> Result<(), StoreError> {
        self.append_line("launches.jsonl", line)
    }

    /// Appends `value` as one JSON line to `<state>/<file>`, creating the file when missing. The
    /// line always starts a line of its own, so `Ok` means it reads back as a whole line.
    pub fn append_line(&self, file: &str, value: &serde_json::Value) -> Result<(), StoreError> {
        let path = self.root.join(file);
        let mut f = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(&path)
            .map_err(StoreError::io(&path))?;
        let json = serde_json::to_string(value)
            .map_err(|e| StoreError::Io(path.display().to_string(), std::io::Error::other(e)))?;
        // A write cut short leaves a last line with no newline; ending it first keeps that part
        // one unparsed line of its own instead of joining it to this one.
        let mut line = if ends_unterminated(&mut f).map_err(StoreError::io(&path))? {
            String::from("\n")
        } else {
            String::new()
        };
        line.push_str(&json);
        line.push('\n');
        f.write_all(line.as_bytes()).map_err(StoreError::io(&path))
    }
}

/// Opens the regular file `path` names under the folder `root`, following no link on the way.
/// Each folder is opened through the one before it, so no later swap can lead the open elsewhere.
fn open_without_links(root: &Path, path: &Path) -> std::io::Result<File> {
    use rustix::fs::{CWD, Mode, OFlags, openat};
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let folder = flags | OFlags::DIRECTORY;
    let mut at = openat(CWD, root, folder, Mode::empty())?;
    for part in path.parent().into_iter().flat_map(Path::components) {
        at = openat(&at, part.as_os_str(), folder, Mode::empty())?;
    }
    let name = path.file_name().ok_or(std::io::ErrorKind::InvalidInput)?;
    // A named pipe put at the path would otherwise hold the open until something writes to it.
    let file = File::from(openat(&at, name, flags | OFlags::NONBLOCK, Mode::empty())?);
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(std::io::ErrorKind::InvalidInput.into())
    }
}

/// Whether `f` holds something and its last byte is not a newline.
fn ends_unterminated(f: &mut fs::File) -> std::io::Result<bool> {
    if f.metadata()?.len() == 0 {
        return Ok(false);
    }
    f.seek(SeekFrom::End(-1))?;
    let mut last = [0u8; 1];
    f.read_exact(&mut last)?;
    Ok(last != *b"\n")
}

pub fn item_name(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<PathBuf, StoreError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(StoreError::io(dir))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| StoreError::Corrupt {
        path: path.display().to_string(),
        message: e.to_string(),
    })?;
    write_atomic(path, &text)?;
    Ok(path.to_path_buf())
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, StoreError> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| StoreError::Corrupt {
                path: path.display().to_string(),
                message: e.to_string(),
            }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(StoreError::Io(path.display().to_string(), e)),
    }
}

fn json_names(path: &Path) -> Result<Vec<String>, StoreError> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(StoreError::io(path)(e)),
    };
    let mut names: Vec<_> = files_with_extension(path, entries, "json")?
        .iter()
        .map(|p| item_name(p))
        .collect();
    names.sort();
    Ok(names)
}

/// The `.md` files in `dir`, sorted: an item another process is rewriting has its `.tmp` beside it.
fn item_files(dir: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let entries = fs::read_dir(dir).map_err(StoreError::io(dir))?;
    let mut items = files_with_extension(dir, entries, "md")?;
    items.sort();
    Ok(items)
}

fn files_with_extension(
    dir: &Path,
    entries: impl IntoIterator<Item = std::io::Result<fs::DirEntry>>,
    extension: &str,
) -> Result<Vec<PathBuf>, StoreError> {
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.map_err(StoreError::io(dir))?.path();
        if path.extension().is_some_and(|ext| ext == extension) {
            files.push(path);
        }
    }
    Ok(files)
}

fn write_atomic(path: &Path, text: &str) -> Result<(), StoreError> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).map_err(StoreError::io(&tmp))?;
    fs::rename(&tmp, path).map_err(StoreError::io(path))
}

#[cfg(test)]
mod tests {
    use super::open_without_links;

    #[test]
    fn an_entry_error_cannot_leave_a_partial_list() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("decision.json"), "{}").unwrap();
        let first = std::fs::read_dir(dir.path()).unwrap().next().unwrap();
        let entries = [first, Err(std::io::ErrorKind::PermissionDenied.into())];
        let result = super::files_with_extension(dir.path(), entries, "json");
        assert!(matches!(result, Err(super::StoreError::Io(path, e))
            if std::path::Path::new(&path) == dir.path() && e.kind() == std::io::ErrorKind::PermissionDenied));
    }

    // A file or folder can be swapped for a link after its path was resolved.
    #[cfg(unix)]
    #[test]
    fn a_link_put_on_a_resolved_path_is_not_followed() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("prd.md"), "secret").unwrap();
        let root = dir.path().join("worktree");
        std::fs::create_dir_all(root.join("docs/prd")).unwrap();
        std::fs::write(root.join("docs/prd/prd.md"), "# PRD\n").unwrap();
        symlink(outside.join("prd.md"), root.join("docs/prd/swapped.md")).unwrap();
        symlink(&outside, root.join("docs/prd/folder")).unwrap();

        let open = |path: &str| open_without_links(&root, path.as_ref());

        assert!(open("docs/prd/swapped.md").is_err());
        assert!(open("docs/prd/folder/prd.md").is_err());
        let file = open("docs/prd/prd.md").unwrap();
        assert_eq!(std::io::read_to_string(file).unwrap(), "# PRD\n");
    }
}
