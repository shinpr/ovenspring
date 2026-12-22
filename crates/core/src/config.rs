//! The repository's factory configuration, `.ovenspring/config.toml`.
//!
//! Every field has a default except `tracker`, `owner.ways` and each role's `cli`: no agent and no
//! way to talk with the owner is assumed. `[slack]` is required while Slack is chosen. A file
//! without `[owner]`, written before the choice existed, means Slack, plus the session when its
//! `[owner_session] mcp` is true; it is read so, and its next save writes `[owner]` instead.
//! Unknown keys are errors, so a misspelled setting is reported instead of silently ignored.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::output::Approval;

pub const CONFIG_FILE: &str = ".ovenspring/config.toml";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub repo: RepoConfig,
    #[serde(default)]
    pub merge: MergeConfig,
    /// Categories held for the owner by path; only the approval categories are valid names.
    #[serde(default)]
    pub held: BTreeMap<Approval, HeldCategory>,
    /// Kinds of change a person reviews before they merge, by the owner's name for each, described
    /// in the owner's words; the design and the code review judge which a change falls under.
    #[serde(default)]
    pub person_reviews: BTreeMap<String, String>,
    #[serde(default)]
    pub agents: AgentsConfig,
    pub roles: Roles,
    pub tracker: TrackerConfig,
    /// Kept while Slack is not chosen, so choosing it again reuses the connection; in force only
    /// while Slack is chosen (`Config::chosen_slack`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slack: Option<SlackConfig>,
    #[serde(default)]
    pub app: AppConfig,
    #[serde(default)]
    pub guard: GuardConfig,
    #[serde(default)]
    pub review: ReviewConfig,
    #[serde(default)]
    pub limits: Limits,
    #[serde(default)]
    pub agreements: AgreementsConfig,
    #[serde(default)]
    pub knowledge: KnowledgeConfig,
    #[serde(default)]
    pub notices: NoticesConfig,
    /// Always set once read: a file written before the choice existed is read with the ways it
    /// meant.
    #[serde(default)]
    pub owner: OwnerConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AgreementsConfig {
    /// Relative to the repository's root.
    #[serde(default = "default_agreements_path")]
    pub path: String,
    /// Whether both the working agreements and the knowledge are kept in the repository, at
    /// `path` and `[knowledge] path`; when false, only on this machine, under the isolated
    /// directory.
    #[serde(default = "default_in_repository")]
    pub in_repository: bool,
}

fn default_agreements_path() -> String {
    ".ovenspring/agreements".into()
}

fn default_in_repository() -> bool {
    true
}

impl Default for AgreementsConfig {
    fn default() -> Self {
        AgreementsConfig {
            path: default_agreements_path(),
            in_repository: default_in_repository(),
        }
    }
}

/// Where the factory keeps its knowledge in the repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeConfig {
    /// A folder relative to the repository's root, as the repository's own layout puts such notes.
    #[serde(default = "default_knowledge_path")]
    pub path: String,
}

fn default_knowledge_path() -> String {
    ".ovenspring/knowledge".into()
}

impl Default for KnowledgeConfig {
    fn default() -> Self {
        KnowledgeConfig {
            path: default_knowledge_path(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct RepoConfig {
    #[serde(default = "default_base_branch")]
    pub base_branch: String,
}

impl Default for RepoConfig {
    fn default() -> Self {
        Self {
            base_branch: default_base_branch(),
        }
    }
}

fn default_base_branch() -> String {
    "main".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum MergeBy {
    #[default]
    Factory,
    Owner,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, TS)]
#[serde(deny_unknown_fields)]
pub struct MergeConfig {
    #[serde(default)]
    pub by: MergeBy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct HeldCategory {
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Roles {
    pub lead: RoleConfig,
    pub executor: RoleConfig,
    pub reviewer: RoleConfig,
    pub analyzer: RoleConfig,
}

impl Roles {
    /// Every role on `cli`, with the CLI's own model and effort: what setup writes.
    pub fn all_on(cli: Cli) -> Roles {
        let role = || RoleConfig {
            cli,
            model: None,
            effort: None,
            skills: Vec::new(),
            append: String::new(),
        };
        Roles {
            lead: role(),
            executor: role(),
            reviewer: role(),
            analyzer: role(),
        }
    }

    pub fn get(&self, role: Role) -> &RoleConfig {
        match role {
            Role::Lead => &self.lead,
            Role::Executor => &self.executor,
            Role::Reviewer => &self.reviewer,
            Role::Analyzer => &self.analyzer,
        }
    }

    pub fn get_mut(&mut self, role: Role) -> &mut RoleConfig {
        match role {
            Role::Lead => &mut self.lead,
            Role::Executor => &mut self.executor,
            Role::Reviewer => &mut self.reviewer,
            Role::Analyzer => &mut self.analyzer,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Lead,
    Executor,
    Reviewer,
    Analyzer,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Lead, Role::Executor, Role::Reviewer, Role::Analyzer];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Lead => "lead",
            Role::Executor => "executor",
            Role::Reviewer => "reviewer",
            Role::Analyzer => "analyzer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Cli {
    Claude,
    Codex,
    Opencode,
    Agy,
}

impl Cli {
    /// The CLI's name as the owner reads it.
    pub fn name(self) -> &'static str {
        match self {
            Cli::Claude => "Claude Code",
            Cli::Codex => "Codex",
            Cli::Opencode => "OpenCode",
            Cli::Agy => "Antigravity",
        }
    }

    /// Where the CLI loads a repository's own skills from, relative to the working directory.
    pub fn skill_dirs(self) -> &'static [&'static str] {
        match self {
            Cli::Claude => &[".claude/skills"],
            Cli::Codex | Cli::Agy => &[".agents/skills"],
            Cli::Opencode => &[".agents/skills", ".claude/skills"],
        }
    }

    /// Whether the repository in `repo` keeps its skill `name` of [`Cli::skill_dirs`] from every
    /// session of this CLI. Antigravity does so when the repository's `.agents/skills.json`
    /// has a top-level `exclude` naming the skill's directory name, its path from `repo`, or its
    /// absolute path; nothing a launch adds brings it back. The other CLIs load what is there.
    pub fn omits_skill(self, repo: &Path, name: &str) -> bool {
        match self {
            Cli::Agy => agy_manifest_excludes(repo, name),
            Cli::Claude | Cli::Codex | Cli::Opencode => false,
        }
    }
}

fn agy_manifest_excludes(repo: &Path, name: &str) -> bool {
    let Some(manifest) = std::fs::read_to_string(repo.join(".agents/skills.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return false;
    };
    let relative = Path::new(".agents/skills").join(name);
    let absolute = lexical(&repo.join(&relative));
    manifest
        .get("exclude")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .any(|excluded| {
            excluded == name
                || Path::new(excluded) == relative
                || lexical(Path::new(excluded)) == absolute
        })
}

/// `path` with `.` and `..` components removed without consulting the file system, as
/// Antigravity resolves the paths in its manifests.
pub fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                out.push(component);
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum Permissions {
    #[default]
    Auto,
    Bypass,
}

/// What every launch gets, whatever its role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, TS)]
#[serde(deny_unknown_fields)]
pub struct AgentsConfig {
    #[serde(default)]
    pub permissions: Permissions,
    /// Names of the MCP servers launches may use, defined in the repository's `.mcp.json` or the
    /// owner's own Claude Code or Codex configuration.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct RoleConfig {
    pub cli: Cli,
    /// The CLI's own default when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The CLI's own default when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Names of the repository's own skills this role loads, in the directory its CLI reads
    /// (`.claude/skills` for Claude Code, `.agents/skills` for Codex, either for OpenCode).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// Appended verbatim to the end of every prompt of this role.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub append: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum TrackerKind {
    Linear,
    Github,
}

impl TrackerKind {
    /// The tracker's name as the owner reads it.
    pub fn name(self) -> &'static str {
        match self {
            TrackerKind::Linear => "Linear",
            TrackerKind::Github => "GitHub Issues",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct TrackerConfig {
    pub kind: TrackerKind,
    /// Linear team key; unused for GitHub Issues, which reads the repository's own issues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// How deep intake follows a tree of sub-issues, counting an issue with no parent as 1.
    #[serde(default = "default_depth")]
    pub depth: u32,
}

fn default_depth() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SlackConfig {
    /// Absent in a file written before the choice existed, which talked in a channel.
    #[serde(default)]
    pub place: SlackPlace,
    /// Required with a channel; not read with a direct message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// The Slack users the factory responds to and whose approvals count. With a direct message,
    /// exactly one: the member the factory talks with.
    pub owners: Vec<String>,
}

/// Where in Slack the factory talks with the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum SlackPlace {
    #[default]
    Channel,
    /// The direct message between the app and the one owner.
    DirectMessage,
}

/// What the factory tells the owner in Slack without being asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct NoticesConfig {
    /// One message when an error starts and one when it clears.
    #[serde(default = "default_error_notices")]
    pub errors: bool,
}

fn default_error_notices() -> bool {
    true
}

impl Default for NoticesConfig {
    fn default() -> Self {
        NoticesConfig {
            errors: default_error_notices(),
        }
    }
}

/// A way the owner talks with the factory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    Slack,
    /// The owner's own coding agent session, through `ovenspring mcp` and `ovenspring
    /// status-line`. Choosing it is what makes an approval given there count.
    Session,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, TS)]
#[serde(deny_unknown_fields)]
pub struct OwnerConfig {
    /// One or both; empty only in a file the check refuses.
    #[serde(default)]
    pub ways: BTreeSet<Way>,
}

/// How a file written before `[owner]` existed recorded the session.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyOwnerSession {
    #[serde(default)]
    mcp: bool,
}

/// The ports issues are given. Below the ones the system hands out for port 0 (from 32768 on Linux,
/// 49152 on macOS), so no other server is given an issue's port by chance. The start, 20000, is
/// assumed.
pub const APP_PORTS: RangeInclusive<u16> = 20000..=32767;

/// The key a refused port count is reported under.
pub const PORT_COUNT_KEY: &str = "app.port_count";

/// How many ports there are to give.
const PORT_CAPACITY: u32 = (*APP_PORTS.end() - *APP_PORTS.start()) as u32 + 1;

/// The port count wherever none is given: one server.
pub fn default_port_count() -> u32 {
    1
}

/// Why `count` ports cannot be given to an issue, if they cannot.
pub fn check_port_count(count: u32) -> Result<(), String> {
    if (1..=PORT_CAPACITY).contains(&count) {
        Ok(())
    } else {
        Err(format!("Enter a whole number from 1 to {PORT_CAPACITY}."))
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
fn is_default_port_count(count: &u32) -> bool {
    *count == default_port_count()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<String>,
    /// The product has nothing to start (a library, a CLI): agents check with tests only and no
    /// preview is offered.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nothing_to_run: bool,
    /// How many ports each issue gets when it starts: one for each server its product and its
    /// tests run at the same time.
    #[serde(
        default = "default_port_count",
        skip_serializing_if = "is_default_port_count"
    )]
    pub port_count: u32,
}

impl Default for AppConfig {
    fn default() -> Self {
        AppConfig {
            setup: None,
            start: None,
            ready: None,
            nothing_to_run: false,
            port_count: default_port_count(),
        }
    }
}

impl AppConfig {
    /// Whether setup has settled how the product runs: with commands, or with nothing to run.
    pub fn settled(&self) -> bool {
        self.start.is_some() || self.nothing_to_run
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, TS)]
#[serde(deny_unknown_fields)]
pub struct GuardConfig {
    /// Command patterns agents must not run, such as production access.
    #[serde(default)]
    pub deny: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, TS)]
#[serde(deny_unknown_fields)]
pub struct ReviewConfig {
    /// Review bots whose comments are judged like a write-access reviewer's.
    #[serde(default)]
    pub bots: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    #[serde(default = "default_issues_at_once")]
    pub issues_at_once: u32,
    /// No limit when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_rounds: Option<u32>,
    /// No limit when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix_ci_rounds: Option<u32>,
    /// How many times the same work is sent back before the lead asks the owner, the last one
    /// held for the answer. Off when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalation: Option<u32>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            issues_at_once: default_issues_at_once(),
            review_rounds: None,
            fix_ci_rounds: None,
            escalation: None,
        }
    }
}

fn default_issues_at_once() -> u32 {
    3
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("{path}: {message}")]
    Parse { path: String, message: String },
    #[error("{path}: {key}: {message}")]
    Invalid {
        path: String,
        key: String,
        message: String,
    },
}

impl Config {
    pub fn parse(text: &str, path: &str) -> Result<Config, ConfigError> {
        let config = Config::from_text(text, path)?;
        config.check_shape(path)?;
        Ok(config)
    }

    /// The configuration `text` holds. A file without `[owner]` chooses Slack, plus the session
    /// when `[owner_session] mcp` is true; that table is read only then, and a file with both is
    /// refused as having an unknown key.
    fn from_text(text: &str, path: &str) -> Result<Config, ConfigError> {
        let refused = |mut e: toml::de::Error| {
            // Errors keep their place in `text`, also for the table the legacy reading removes.
            e.set_input(Some(text));
            ConfigError::Parse {
                path: path.into(),
                message: e.to_string(),
            }
        };
        let mut document = toml::de::DeTable::parse(text).map_err(refused)?;
        let legacy = !document.get_ref().contains_key("owner");
        let session = match legacy
            .then(|| document.get_mut().remove("owner_session"))
            .flatten()
        {
            Some(table) => {
                LegacyOwnerSession::deserialize(toml::de::ValueDeserializer::from(table))
                    .map_err(refused)?
                    .mcp
            }
            None => false,
        };
        let mut config =
            Config::deserialize(toml::de::Deserializer::from(document)).map_err(refused)?;
        if legacy {
            config.owner.ways = BTreeSet::from([Way::Slack]);
            if session {
                config.owner.ways.insert(Way::Session);
            }
        }
        Ok(config)
    }

    /// Whether the owner talks with the factory through `way`.
    pub fn chooses(&self, way: Way) -> bool {
        self.owner.ways.contains(&way)
    }

    /// The Slack details, while Slack is chosen: the only way Slack details are read, so kept
    /// details are never used after Slack is removed.
    pub fn chosen_slack(&self) -> Option<&SlackConfig> {
        self.slack.as_ref().filter(|_| self.chooses(Way::Slack))
    }

    /// Reads `.ovenspring/config.toml` under `repo` and checks it against the repository.
    pub fn load(repo: &Path) -> Result<Config, ConfigError> {
        let config = Config::read(repo)?;
        let shown = repo.join(CONFIG_FILE).display().to_string();
        config.check_shape(&shown)?;
        config.check_repository(repo, &shown)?;
        Ok(config)
    }

    /// Reads `.ovenspring/config.toml` under `repo` as it is, unchecked: for the dashboard to show
    /// and correct a file whose values `load` refuses.
    pub fn read(repo: &Path) -> Result<Config, ConfigError> {
        let path = repo.join(CONFIG_FILE);
        let shown = path.display().to_string();
        let text = std::fs::read_to_string(&path).map_err(|source| ConfigError::Read {
            path: shown.clone(),
            source,
        })?;
        Config::from_text(&text, &shown)
    }

    /// Checks a configuration built in code (setup) the way `load` checks the file.
    pub fn check(&self, repo: &Path) -> Result<(), ConfigError> {
        self.check_shape(CONFIG_FILE)?;
        self.check_repository(repo, CONFIG_FILE)
    }

    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string(self)
    }

    fn check_folders(&self, path: &str) -> Result<(), ConfigError> {
        for (key, folder, example) in [
            (
                "agreements.path",
                &self.agreements.path,
                "docs/factory/agreements",
            ),
            ("knowledge.path", &self.knowledge.path, "docs/knowledge"),
        ] {
            let inside = !folder.trim().is_empty()
                && Path::new(folder)
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)));
            if !inside {
                return Err(ConfigError::Invalid {
                    path: path.into(),
                    key: key.into(),
                    message: format!("Give a folder inside the repository, such as {example}."),
                });
            }
        }
        Ok(())
    }

    fn check_shape(&self, path: &str) -> Result<(), ConfigError> {
        let invalid = |key: &str, message: String| ConfigError::Invalid {
            path: path.into(),
            key: key.into(),
            message,
        };
        if self.repo.base_branch.trim().is_empty() {
            return Err(invalid("repo.base_branch", "Enter the base branch.".into()));
        }
        if self.tracker.kind == TrackerKind::Linear
            && self.tracker.team.as_deref().unwrap_or("").is_empty()
        {
            return Err(invalid("tracker.team", "Enter the Linear team key.".into()));
        }
        if self.owner.ways.is_empty() {
            return Err(invalid(
                "owner.ways",
                "Choose Slack, your coding agent session, or both.".into(),
            ));
        }
        if self.chooses(Way::Slack) {
            let Some(slack) = &self.slack else {
                return Err(invalid(
                    "slack.channel",
                    "Enter the Slack channel ID.".into(),
                ));
            };
            check_slack(slack, &invalid)?;
        }
        for (category, held) in &self.held {
            if let Approval::Named(name) = category {
                return Err(invalid(
                    &format!("held.{name}"),
                    "Hold by path only schema, external-connection, infrastructure, ci or external-contract; describe other kinds of change under [person_reviews].".into(),
                ));
            }
            if *category == Approval::FactoryConfiguration {
                return Err(invalid(
                    "held.factory-configuration",
                    "The factory's own configuration is always held; remove this entry.".into(),
                ));
            }
            if held.paths.is_empty() {
                return Err(invalid(
                    &format!("held.{}.paths", category.as_str()),
                    "Enter at least one path pattern.".into(),
                ));
            }
        }
        for (name, description) in &self.person_reviews {
            if Approval::of(name).is_approved_with_the_design() || name.trim().is_empty() {
                return Err(invalid(
                    "person_reviews",
                    format!(
                        "`{name}`: give it a name of your own; the factory's own categories are held by path."
                    ),
                ));
            }
            if description.trim().is_empty() {
                return Err(invalid(
                    "person_reviews",
                    format!("`{name}`: describe which changes it covers."),
                ));
            }
        }
        self.check_folders(path)?;
        if self.app.nothing_to_run && self.app.start.is_some() {
            return Err(invalid(
                "app.nothing_to_run",
                "Remove `start`, or `nothing_to_run`: the product either starts or has nothing to run."
                    .into(),
            ));
        }
        check_port_count(self.app.port_count).map_err(|why| invalid(PORT_COUNT_KEY, why))?;
        if self.tracker.depth == 0 {
            return Err(invalid("tracker.depth", "Enter 1 or more.".into()));
        }
        if self.limits.issues_at_once == 0 {
            return Err(invalid("limits.issues_at_once", "Enter 1 or more.".into()));
        }
        if self.limits.escalation == Some(0) {
            return Err(invalid(
                "limits.escalation",
                "Enter 1 or more, or leave it empty to turn it off.".into(),
            ));
        }
        Ok(())
    }

    fn check_repository(&self, repo: &Path, path: &str) -> Result<(), ConfigError> {
        for role in Role::ALL {
            let settings = self.roles.get(role);
            let dirs = settings.cli.skill_dirs();
            for skill in &settings.skills {
                if !dirs
                    .iter()
                    .any(|d| repo.join(d).join(skill).join("SKILL.md").is_file())
                {
                    return Err(ConfigError::Invalid {
                        path: path.into(),
                        key: format!("roles.{}.skills", role.as_str()),
                        message: format!(
                            "{skill} is not in {}, where this role's agent loads skills. Put it there, or uncheck it.",
                            dirs.join(" or ")
                        ),
                    });
                }
                if settings.cli.omits_skill(repo, skill) {
                    return Err(ConfigError::Invalid {
                        path: path.into(),
                        key: format!("roles.{}.skills", role.as_str()),
                        message: format!(
                            "{skill} is excluded by the repository's .agents/skills.json, so {} does not load it. Uncheck it, or remove it from that file's exclude.",
                            settings.cli.name()
                        ),
                    });
                }
            }
        }
        Ok(())
    }
}

/// The Slack details' shape; checked only while Slack is chosen.
fn check_slack(
    slack: &SlackConfig,
    invalid: &dyn Fn(&str, String) -> ConfigError,
) -> Result<(), ConfigError> {
    match slack.place {
        SlackPlace::Channel => {
            let Some(channel) = &slack.channel else {
                return Err(invalid(
                    "slack.channel",
                    "Enter the Slack channel ID.".into(),
                ));
            };
            if !is_slack_id(channel, &['C', 'G']) {
                return Err(invalid(
                    "slack.channel",
                    format!(
                        "{channel} is not a channel ID; channel IDs start with C, such as C0123456789."
                    ),
                ));
            }
            if slack.owners.is_empty() {
                return Err(invalid(
                    "slack.owners",
                    "Enter at least one Slack member ID.".into(),
                ));
            }
        }
        SlackPlace::DirectMessage => match slack.owners.len() {
            0 => {
                return Err(invalid("slack.owners", "Enter a Slack member ID.".into()));
            }
            1 => {}
            _ => {
                return Err(invalid(
                    "slack.owners",
                    "A direct message is with one Slack member; keep only one.".into(),
                ));
            }
        },
    }
    if let Some(bad) = slack.owners.iter().find(|id| !is_slack_id(id, &['U', 'W'])) {
        return Err(invalid(
            "slack.owners",
            format!("{bad} is not a member ID; member IDs start with U, such as U0123456789."),
        ));
    }
    Ok(())
}

fn is_slack_id(id: &str, prefixes: &[char]) -> bool {
    let mut chars = id.chars();
    matches!(chars.next(), Some(c) if prefixes.contains(&c))
        && id.len() >= 9
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"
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
"#;

    #[test]
    fn minimal_configuration_takes_the_documented_defaults() {
        let c = Config::parse(MINIMAL, "config.toml").unwrap();
        assert_eq!(c.repo.base_branch, "main");
        assert_eq!(c.tracker.filter, None);
        assert_eq!(c.tracker.depth, 1);
        assert_eq!(c.merge.by, MergeBy::Factory);
        assert_eq!(c.agents.permissions, Permissions::Auto);
        assert_eq!(c.agents.mcp, Vec::<String>::new());
        assert_eq!(c.limits.issues_at_once, 3);
        assert_eq!(c.limits.review_rounds, None);
        assert_eq!(c.limits.fix_ci_rounds, None);
        assert_eq!(c.limits.escalation, None);
        assert!(!c.app.settled());
        assert!(c.notices.errors, "error notices are on without [notices]");
    }

    #[test]
    fn a_tracker_filter_is_read_from_configuration() {
        let text = MINIMAL.replace(
            "team = \"ACME\"",
            "team = \"ACME\"\nfilter = \"scripts/issue-filter\"",
        );
        let config = Config::parse(&text, "config.toml").unwrap();
        assert_eq!(
            config.tracker.filter.as_deref(),
            Some("scripts/issue-filter")
        );
    }

    #[test]
    fn a_role_without_its_agent_is_rejected_by_name() {
        let text = MINIMAL.replace(
            "[roles.reviewer]\ncli = \"codex\"\n",
            "[roles.reviewer]\nmodel = \"m\"\n",
        );
        let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
        assert!(err.contains("cli"), "{err}");
        let text = MINIMAL.replace("[roles.analyzer]\ncli = \"codex\"\n", "");
        let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
        assert!(err.contains("analyzer"), "{err}");
    }

    #[test]
    fn a_port_count_is_one_unless_set_and_stays_within_the_ports_there_are() {
        let with =
            |count: &str| Config::parse(&format!("{MINIMAL}\n[app]\nport_count = {count}\n"), "c");
        let absent = Config::parse(MINIMAL, "c").unwrap();
        assert_eq!(absent.app.port_count, 1);
        assert_eq!(AppConfig::default().port_count, 1);
        assert!(!absent.to_toml().unwrap().contains("port_count"));

        for count in [1, 3, 12768] {
            assert_eq!(with(&count.to_string()).unwrap().app.port_count, count);
        }
        let saved = with("3").unwrap().to_toml().unwrap();
        assert_eq!(Config::parse(&saved, "c").unwrap().app.port_count, 3);
        for count in ["0", "12769"] {
            let err = with(count).unwrap_err().to_string();
            assert!(err.contains("app.port_count"), "{count}: {err}");
        }
        assert!(with("1.5").is_err() && with("-1").is_err());
    }

    #[test]
    fn the_product_runs_with_commands_or_has_nothing_to_run_not_both() {
        let commands = format!("{MINIMAL}\n[app]\nstart = \"pnpm dev\"\n");
        assert!(
            Config::parse(&commands, "config.toml")
                .unwrap()
                .app
                .settled()
        );
        let nothing = format!("{MINIMAL}\n[app]\nnothing_to_run = true\n");
        assert!(
            Config::parse(&nothing, "config.toml")
                .unwrap()
                .app
                .settled()
        );
        let both = format!("{MINIMAL}\n[app]\nstart = \"pnpm dev\"\nnothing_to_run = true\n");
        let err = Config::parse(&both, "config.toml").unwrap_err().to_string();
        assert!(err.contains("app.nothing_to_run"), "{err}");
    }

    #[test]
    fn an_unknown_key_is_reported_with_its_name() {
        let text = MINIMAL.replace("[slack]", "[limits]\nreview_round = 2\n[slack]");
        let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
        assert!(err.contains("review_round"), "{err}");
    }

    #[test]
    fn escalation_is_one_or_more_when_set() {
        let set = |n: u32| {
            Config::parse(
                &format!("{MINIMAL}\n[limits]\nescalation = {n}\n"),
                "config.toml",
            )
        };
        assert_eq!(set(1).unwrap().limits.escalation, Some(1));
        let err = set(0).unwrap_err().to_string();
        assert!(err.contains("limits.escalation"), "{err}");
        assert!(
            err.contains("Enter 1 or more, or leave it empty to turn it off."),
            "{err}"
        );
    }

    #[test]
    fn the_tracker_depth_is_one_or_more() {
        let set = |n: u32| {
            Config::parse(
                &MINIMAL.replace("team = \"ACME\"", &format!("team = \"ACME\"\ndepth = {n}")),
                "config.toml",
            )
        };
        assert_eq!(set(2).unwrap().tracker.depth, 2);
        let err = set(0).unwrap_err().to_string();
        assert!(err.contains("tracker.depth"), "{err}");
        assert!(err.contains("Enter 1 or more."), "{err}");
    }

    #[test]
    fn a_linear_tracker_without_a_team_is_rejected() {
        let text = MINIMAL.replace("team = \"ACME\"\n", "");
        let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
        assert!(err.contains("tracker.team"), "{err}");
    }

    #[test]
    fn a_slack_user_id_in_the_channel_field_is_rejected() {
        let text = MINIMAL.replace("channel = \"C0123456789\"", "channel = \"U0123456789\"");
        let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
        assert!(err.contains("slack.channel"), "{err}");
    }

    #[test]
    fn an_empty_owner_list_is_rejected() {
        let text = MINIMAL.replace("owners = [\"U0123456789\"]", "owners = []");
        let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
        assert!(err.contains("slack.owners"), "{err}");
    }

    #[test]
    fn a_held_category_must_be_one_the_gate_knows() {
        let ok = format!("{MINIMAL}\n[held]\nschema = {{ paths = [\"db/**\"] }}\n");
        let held = Config::parse(&ok, "config.toml").unwrap().held;
        assert_eq!(held.keys().cloned().collect::<Vec<_>>(), [Approval::Schema]);

        let unknown = format!("{MINIMAL}\n[held]\nsecrets = {{ paths = [\"vault/**\"] }}\n");
        let err = Config::parse(&unknown, "config.toml")
            .unwrap_err()
            .to_string();
        assert!(err.contains("secrets"), "{err}");

        let always = format!(
            "{MINIMAL}\n[held]\nfactory-configuration = {{ paths = [\".ovenspring/**\"] }}\n"
        );
        let err = Config::parse(&always, "config.toml")
            .unwrap_err()
            .to_string();
        assert!(err.contains("held.factory-configuration"), "{err}");
    }

    #[test]
    fn agreements_and_knowledge_live_in_folders_inside_the_repository() {
        let default = Config::parse(MINIMAL, "config.toml").unwrap();
        assert_eq!(default.agreements.path, ".ovenspring/agreements");
        assert_eq!(default.knowledge.path, ".ovenspring/knowledge");
        assert!(default.agreements.in_repository);
        let ok = format!(
            "{MINIMAL}\n[agreements]\npath = \"docs/factory/agreements\"\n[knowledge]\npath = \"docs/knowledge\"\n"
        );
        let ok = Config::parse(&ok, "config.toml").unwrap();
        assert_eq!(ok.agreements.path, "docs/factory/agreements");
        assert_eq!(ok.knowledge.path, "docs/knowledge");
        assert!(ok.agreements.in_repository, "a file without the key");
        let machine = format!("{MINIMAL}\n[agreements]\nin_repository = false\n");
        let machine = Config::parse(&machine, "config.toml").unwrap();
        assert!(!machine.agreements.in_repository);
        assert_eq!(machine.agreements.path, ".ovenspring/agreements");
        for section in ["agreements", "knowledge"] {
            for bad in ["/tmp/notes", "../notes", "docs/../../x", ""] {
                let text = format!("{MINIMAL}\n[{section}]\npath = \"{bad}\"\n");
                let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
                assert!(err.contains(&format!("{section}.path")), "{bad}: {err}");
            }
        }
    }

    #[test]
    fn a_kind_of_change_a_person_reviews_has_the_owners_name_and_words() {
        let ok = format!(
            "{MINIMAL}\n[person_reviews]\npayments = \"How customers are charged or refunded, src/billing/** included.\"\n"
        );
        let config = Config::parse(&ok, "config.toml").unwrap();
        assert_eq!(
            config.person_reviews.keys().collect::<Vec<_>>(),
            ["payments"]
        );

        for (bad, why) in [
            ("schema = \"Migrations\"", "`schema`"),
            ("payments = \" \"", "`payments`"),
        ] {
            let text = format!("{MINIMAL}\n[person_reviews]\n{bad}\n");
            let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
            assert!(err.contains(why), "{err}");
        }
    }

    #[test]
    fn a_selected_skill_must_exist_in_the_repository() {
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".ovenspring")).unwrap();
        let text = MINIMAL.replace(
            "[roles.lead]\ncli = \"codex\"",
            "[roles.lead]\ncli = \"claude\"\nskills = [\"payments-domain\"]",
        );
        std::fs::write(repo.path().join(CONFIG_FILE), &text).unwrap();
        let err = Config::load(repo.path()).unwrap_err().to_string();
        assert!(err.contains("roles.lead.skills"), "{err}");

        // Claude Code does not read `.agents/skills`.
        let skill = |dir: &str| {
            let skill = repo.path().join(dir).join("payments-domain");
            std::fs::create_dir_all(&skill).unwrap();
            std::fs::write(skill.join("SKILL.md"), "---\nname: payments-domain\n---\n").unwrap();
        };
        skill(".agents/skills");
        let err = Config::load(repo.path()).unwrap_err().to_string();
        assert!(err.contains(".claude/skills"), "{err}");
        skill(".claude/skills");
        assert!(Config::load(repo.path()).is_ok());
    }

    #[test]
    fn agy_omits_a_skill_the_repository_manifest_excludes_at_its_top_level() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        std::fs::create_dir_all(dir.join(".agents")).unwrap();
        let absolute = dir.join(".agents/skills/gamma").display().to_string();
        std::fs::write(
            dir.join(".agents/skills.json"),
            serde_json::json!({
                "exclude": ["alpha", ".agents/skills/beta", absolute],
                "entries": [{"path": "tools", "exclude": ["delta"]}],
            })
            .to_string(),
        )
        .unwrap();

        for name in ["alpha", "beta", "gamma"] {
            assert!(Cli::Agy.omits_skill(dir, name), "{name}");
            assert!(
                !Cli::Codex.omits_skill(dir, name),
                "Codex ignores agy's manifest"
            );
        }
        assert!(
            !Cli::Agy.omits_skill(dir, "delta"),
            "an entry's own exclude scans only its path"
        );
        assert!(!Cli::Agy.omits_skill(dir, "alph"));
        assert!(!Cli::Agy.omits_skill(&dir.join("none"), "alpha"));
    }

    #[test]
    fn an_agy_role_cannot_keep_a_skill_the_repository_manifest_excludes() {
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".ovenspring")).unwrap();
        let skill = repo.path().join(".agents/skills/payments-domain");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(skill.join("SKILL.md"), "---\nname: payments-domain\n---\n").unwrap();
        let text = MINIMAL.replace(
            "[roles.lead]\ncli = \"codex\"",
            "[roles.lead]\ncli = \"agy\"\nskills = [\"payments-domain\"]",
        );
        std::fs::write(repo.path().join(CONFIG_FILE), &text).unwrap();
        assert!(Config::load(repo.path()).is_ok());

        std::fs::write(
            repo.path().join(".agents/skills.json"),
            r#"{"exclude": ["payments-domain"]}"#,
        )
        .unwrap();
        let err = Config::load(repo.path()).unwrap_err().to_string();

        assert!(err.contains("roles.lead.skills"), "{err}");
        assert!(err.contains(".agents/skills.json"), "{err}");
    }

    #[test]
    fn every_cli_reads_back_from_its_name_with_its_skill_folders() {
        for (cli, name, label, dirs) in [
            (
                Cli::Claude,
                "claude",
                "Claude Code",
                &[".claude/skills"][..],
            ),
            (Cli::Codex, "codex", "Codex", &[".agents/skills"]),
            (
                Cli::Opencode,
                "opencode",
                "OpenCode",
                &[".agents/skills", ".claude/skills"],
            ),
            (Cli::Agy, "agy", "Antigravity", &[".agents/skills"]),
        ] {
            let text = MINIMAL.replace(
                "[roles.lead]\ncli = \"codex\"",
                &format!("[roles.lead]\ncli = \"{name}\""),
            );
            let config = Config::parse(&text, "config.toml").unwrap();
            assert_eq!(config.roles.lead.cli, cli);
            assert!(
                config
                    .to_toml()
                    .unwrap()
                    .contains(&format!("cli = \"{name}\""))
            );
            assert_eq!((cli.name(), cli.skill_dirs()), (label, dirs));
        }
    }

    /// `MINIMAL` without `[slack]`, choosing `ways`.
    fn choosing(ways: &str) -> String {
        let without_slack = MINIMAL.replace(
            "[slack]\nchannel = \"C0123456789\"\nowners = [\"U0123456789\"]\n",
            "",
        );
        format!("{without_slack}[owner]\nways = {ways}\n")
    }

    #[test]
    fn a_file_written_before_the_choice_existed_chooses_slack_and_the_session_it_had_on() {
        let slack = BTreeSet::from([Way::Slack]);
        let both = BTreeSet::from([Way::Slack, Way::Session]);
        for (text, ways) in [
            (MINIMAL.to_owned(), &slack),
            (format!("{MINIMAL}[owner_session]\nmcp = false\n"), &slack),
            (format!("{MINIMAL}[owner_session]\nmcp = true\n"), &both),
        ] {
            let config = Config::parse(&text, "config.toml").unwrap();

            assert_eq!(&config.owner.ways, ways, "{text}");
            assert_eq!(
                config.chosen_slack().and_then(|s| s.channel.as_deref()),
                Some("C0123456789"),
                "{text}"
            );
        }
    }

    #[test]
    fn an_old_files_session_table_is_still_checked_and_a_file_with_both_tables_is_refused() {
        let misspelled = format!("{MINIMAL}[owner_session]\nmpc = true\n");
        let err = Config::parse(&misspelled, "config.toml")
            .unwrap_err()
            .to_string();
        assert!(err.contains("mpc"), "{err}");
        assert!(err.contains("line"), "the place in the file is kept: {err}");

        let both = format!("{}[owner_session]\nmcp = true\n", choosing("[\"session\"]"));
        let err = Config::parse(&both, "config.toml").unwrap_err().to_string();
        assert!(err.contains("owner_session"), "{err}");
    }

    #[test]
    fn a_session_only_file_needs_no_slack_details() {
        let config = Config::parse(&choosing("[\"session\"]"), "config.toml").unwrap();

        assert_eq!(config.owner.ways, BTreeSet::from([Way::Session]));
        assert!(config.chooses(Way::Session) && !config.chooses(Way::Slack));
        assert_eq!(config.slack, None);
        assert_eq!(config.chosen_slack(), None);
    }

    #[test]
    fn slack_details_kept_while_slack_is_not_chosen_are_not_checked_or_chosen() {
        let text = MINIMAL.replace("channel = \"C0123456789\"", "channel = \"not-a-channel\"")
            + "[owner]\nways = [\"session\"]\n";

        let config = Config::parse(&text, "config.toml").unwrap();

        assert_eq!(
            config.slack.as_ref().and_then(|s| s.channel.as_deref()),
            Some("not-a-channel")
        );
        assert_eq!(config.chosen_slack(), None);
    }

    #[test]
    fn choosing_no_way_is_refused() {
        for ways in ["ways = []", ""] {
            let text = format!("{MINIMAL}[owner]\n{ways}\n");
            let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
            assert!(err.contains("owner.ways"), "{err}");
            assert!(
                err.contains("Choose Slack, your coding agent session, or both."),
                "{err}"
            );
        }
    }

    #[test]
    fn slack_chosen_without_its_details_is_refused_and_with_them_is_checked() {
        let err = Config::parse(&choosing("[\"slack\", \"session\"]"), "config.toml")
            .unwrap_err()
            .to_string();
        assert!(err.contains("slack.channel"), "{err}");
        assert!(err.contains("Enter the Slack channel ID."), "{err}");

        let text = MINIMAL.replace("owners = [\"U0123456789\"]", "owners = []")
            + "[owner]\nways = [\"slack\"]\n";
        let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
        assert!(err.contains("slack.owners"), "{err}");
    }

    /// `MINIMAL`'s `[slack]` replaced by `slack`.
    fn with_slack(slack: &str) -> String {
        MINIMAL.replace(
            "[slack]\nchannel = \"C0123456789\"\nowners = [\"U0123456789\"]\n",
            slack,
        )
    }

    #[test]
    fn a_slack_section_without_a_place_is_a_channel_and_is_written_back_unchanged_in_value() {
        let config = Config::parse(MINIMAL, "config.toml").unwrap();

        assert_eq!(
            config.chosen_slack(),
            Some(&SlackConfig {
                place: SlackPlace::Channel,
                channel: Some("C0123456789".into()),
                owners: vec!["U0123456789".into()],
            })
        );
        let written = config.to_toml().unwrap();
        assert!(written.contains("place = \"channel\""), "{written}");
        assert_eq!(Config::parse(&written, "config.toml").unwrap(), config);
    }

    #[test]
    fn a_direct_message_needs_exactly_one_owner_and_no_channel() {
        let direct =
            with_slack("[slack]\nplace = \"direct-message\"\nowners = [\"U0123456789\"]\n");
        let config = Config::parse(&direct, "config.toml").unwrap();
        assert_eq!(
            config.chosen_slack(),
            Some(&SlackConfig {
                place: SlackPlace::DirectMessage,
                channel: None,
                owners: vec!["U0123456789".into()],
            })
        );
        assert_eq!(
            Config::parse(&config.to_toml().unwrap(), "config.toml").unwrap(),
            config
        );

        for (owners, message) in [
            ("[]", "Enter a Slack member ID."),
            (
                "[\"U0123456789\", \"U0987654321\"]",
                "A direct message is with one Slack member; keep only one.",
            ),
        ] {
            let text = with_slack(&format!(
                "[slack]\nplace = \"direct-message\"\nowners = {owners}\n"
            ));
            let err = Config::parse(&text, "config.toml").unwrap_err().to_string();
            assert!(err.contains("slack.owners"), "{err}");
            assert!(err.contains(message), "{err}");
        }
    }

    #[test]
    fn a_channel_without_its_id_is_refused_under_the_channel() {
        let text = with_slack("[slack]\nplace = \"channel\"\nowners = [\"U0123456789\"]\n");

        let err = Config::parse(&text, "config.toml").unwrap_err().to_string();

        assert!(err.contains("slack.channel"), "{err}");
        assert!(err.contains("Enter the Slack channel ID."), "{err}");
    }

    #[test]
    fn an_old_file_is_written_back_in_the_new_form() {
        let old = Config::parse(
            &format!("{MINIMAL}[owner_session]\nmcp = true\n"),
            "config.toml",
        )
        .unwrap();

        let written = old.to_toml().unwrap();

        assert!(!written.contains("owner_session"), "{written}");
        assert!(
            written.contains("[owner]\nways = [\"slack\", \"session\"]"),
            "{written}"
        );
        assert_eq!(Config::parse(&written, "config.toml").unwrap(), old);
        let session_only = Config::parse(&choosing("[\"session\"]"), "config.toml").unwrap();
        let written = session_only.to_toml().unwrap();
        assert!(!written.contains("[slack]"), "{written}");
        assert_eq!(
            Config::parse(&written, "config.toml").unwrap(),
            session_only
        );
    }

    #[test]
    fn serialization_round_trips() {
        let c = Config::parse(MINIMAL, "config.toml").unwrap();
        assert_eq!(
            Config::parse(&c.to_toml().unwrap(), "config.toml").unwrap(),
            c
        );
    }
}
